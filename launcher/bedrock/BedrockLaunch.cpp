// SPDX-License-Identifier: GPL-3.0-only

#include "BedrockLaunch.h"

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QProcess>
#include <QProcessEnvironment>
#include <QStandardPaths>
#include <QXmlStreamReader>
#include <memory>
#include <thread>

#include "bedrock/BedrockInstance.h"
#include "bedrock/BedrockLaunchTask.h"

#ifdef Q_OS_WIN
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <objbase.h>
#include <shobjidl_core.h>
#include <tlhelp32.h>
#include <unknwn.h>
#if __has_include(<winrt/Windows.ApplicationModel.Core.h>)
#include <winrt/Windows.ApplicationModel.Core.h>
#include <winrt/Windows.ApplicationModel.h>
#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.Management.Deployment.h>
#include <winrt/base.h>
#endif
#endif

namespace {

#ifdef Q_OS_WIN
QString canonicalWinPath(QString path)
{
    path = path.trimmed();
    if (path.startsWith(QLatin1String("\\\\?\\")))
        path = path.mid(4);
    else if (path.startsWith(QLatin1String("\\??\\")))
        path = path.mid(4);
    path = QDir::cleanPath(path);
    while (path.endsWith('/'))
        path.chop(1);
    return path.toLower();
}

QString formatHResultMessage(HRESULT hr)
{
    wchar_t* msgBuf = nullptr;
    // Microsoft Learn: FormatMessageW system lookup for Win32/HRESULT diagnostics
    // https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-formatmessagew
    const DWORD flags = FORMAT_MESSAGE_ALLOCATE_BUFFER | FORMAT_MESSAGE_FROM_SYSTEM | FORMAT_MESSAGE_IGNORE_INSERTS;
    const DWORD len = ::FormatMessageW(flags, nullptr, static_cast<DWORD>(hr), MAKELANGID(LANG_NEUTRAL, SUBLANG_DEFAULT),
                                       reinterpret_cast<LPWSTR>(&msgBuf), 0, nullptr);
    if (len == 0 || !msgBuf)
        return {};
    const QString msg = QString::fromWCharArray(msgBuf, static_cast<qsizetype>(len)).trimmed();
    ::LocalFree(msgBuf);
    return msg;
}

QString formatHResultError(const QString& prefix, HRESULT hr)
{
    const QString hex = QString::number(static_cast<quint32>(hr), 16).rightJustified(8, QLatin1Char('0')).toUpper();
    const QString winMsg = formatHResultMessage(hr);
    if (winMsg.isEmpty())
        return QObject::tr("%1: HRESULT 0x%2").arg(prefix, hex);
    return QObject::tr("%1: HRESULT 0x%2 (%3)").arg(prefix, hex, winMsg);
}

#if __has_include(<winrt/Windows.ApplicationModel.Core.h>)
QString queryAumidBody(const QString& packageFamilyName)
{
    QString aumid;
    try {
        // Microsoft Learn: Package.GetAppListEntriesAsync + AppListEntry.AppUserModelId
        // https://learn.microsoft.com/en-us/uwp/api/windows.applicationmodel.package.getapplistentriesasync
        winrt::Windows::Management::Deployment::PackageManager pm;
        for (const auto& pkg : pm.FindPackagesForUser(L"")) {
            const auto id = pkg.Id();
            const QString family = QString::fromWCharArray(id.FamilyName().c_str(), static_cast<qsizetype>(id.FamilyName().size()));
            if (family.compare(packageFamilyName, Qt::CaseInsensitive) != 0)
                continue;

            const auto entries = pkg.GetAppListEntriesAsync().get();
            for (const auto& entry : entries) {
                const auto val = entry.AppUserModelId();
                aumid = QString::fromWCharArray(val.c_str(), static_cast<qsizetype>(val.size()));
                if (!aumid.isEmpty())
                    break;
            }
            if (!aumid.isEmpty())
                break;
        }
    } catch (const winrt::hresult_error&) {
    }
    return aumid;
}
#endif

QString queryAumidViaWinRT(const QString& packageFamilyName)
{
#if __has_include(<winrt/Windows.ApplicationModel.Core.h>)
    bool didInit = false;
    bool needMtaThread = false;
    try {
        winrt::init_apartment(winrt::apartment_type::multi_threaded);
        didInit = true;
    } catch (const winrt::hresult_error& err) {
        // RPC_E_CHANGED_MODE (0x80010106): thread is STA (e.g. Qt GUI thread); C++/WinRT forbids blocking .get() on STA.
        if (err.code() == winrt::hresult{ static_cast<int32_t>(0x80010106) })
            needMtaThread = true;
    }

    if (needMtaThread) {
        QString aumid;
        std::thread worker([&packageFamilyName, &aumid]() {
            bool workerInit = false;
            try {
                winrt::init_apartment(winrt::apartment_type::multi_threaded);
                workerInit = true;
            } catch (const winrt::hresult_error&) {
                return;
            }
            aumid = queryAumidBody(packageFamilyName);
            if (workerInit)
                winrt::uninit_apartment();
        });
        worker.join();
        return aumid;
    }

    const QString aumid = queryAumidBody(packageFamilyName);
    if (didInit)
        winrt::uninit_apartment();
    return aumid;
#else
    Q_UNUSED(packageFamilyName);
    return {};
#endif
}
#endif

#ifdef Q_OS_MACOS
// Discovers Wine/MetalSharp/CrossOver runtimes on macOS matching LeviLauncher internal/gameruntime/discovery_unix.go.
QString findMacOsWineRuntime(QString* prefixOut)
{
    auto isExec = [](const QString& path) {
        const QFileInfo fi(path);
        return fi.exists() && fi.isFile() && fi.isExecutable();
    };

    const QString home = QDir::homePath();
    const QString defaultPrefix = QDir(home).filePath(QStringLiteral(".wine"));
    if (prefixOut)
        *prefixOut = defaultPrefix;

    const QString appSupport = QStandardPaths::writableLocation(QStandardPaths::GenericDataLocation);
    const QStringList appRoots{
        QDir(appSupport).filePath(QStringLiteral("LeviLauncher/runtime")),
        QStringLiteral("/Applications"),
        QDir(home).filePath(QStringLiteral("Applications")),
    };
    const QStringList innerLayouts{
        QStringLiteral("Contents/SharedSupport/wine/bin/wine"),
        QStringLiteral("Contents/SharedSupport/CrossOver/bin/wine"),
        QStringLiteral("Contents/Resources/wine/bin/wine"),
    };

    for (const QString& root : appRoots) {
        const QDir dir(root);
        if (!dir.exists())
            continue;
        for (const QFileInfo& app : dir.entryInfoList(QStringList{ QStringLiteral("*.app") }, QDir::Dirs | QDir::NoDotAndDotDot)) {
            for (const QString& rel : innerLayouts) {
                const QString candidate = QDir(app.filePath()).filePath(rel);
                if (isExec(candidate)) {
                    if (rel.contains(QLatin1String("CrossOver")) && prefixOut) {
                        const QDir bottlesDir(QDir(home).filePath(QStringLiteral("Library/Application Support/CrossOver/Bottles")));
                        const QFileInfoList bottles = bottlesDir.entryInfoList(QDir::Dirs | QDir::NoDotAndDotDot);
                        if (!bottles.isEmpty())
                            *prefixOut = bottles.first().filePath();
                    }
                    return candidate;
                }
            }
        }
    }

    for (const QString& candidate : { QStringLiteral("/opt/homebrew/bin/wine"), QStringLiteral("/usr/local/bin/wine"),
                                      QStringLiteral("/usr/bin/wine"), QStandardPaths::findExecutable(QStringLiteral("wine")),
                                      QStandardPaths::findExecutable(QStringLiteral("wine64")) }) {
        if (!candidate.isEmpty() && isExec(candidate))
            return candidate;
    }
    return {};
}
#endif

}  // namespace

BedrockLaunch::BedrockLaunch(BedrockLaunchTask* parent, PackageScannerFn scanner, ActivateFn activator, DirectLaunchFn directLauncher)
    : LaunchStep(parent)
    , m_bedrockTask(parent)
    , m_scanner(std::move(scanner))
    , m_activator(std::move(activator))
    , m_directLauncher(std::move(directLauncher))
{}

BedrockLaunch::~BedrockLaunch()
{
    if (m_activationThread) {
        disconnect(m_activationThread.data(), nullptr, this, nullptr);
        m_activationThread->wait();
    }
}

bool BedrockLaunch::isMinecraftExecutable(const QString& exeName)
{
    const QString base = QFileInfo(exeName.trimmed()).fileName();
    return base.compare(QLatin1String("Minecraft.Windows.exe"), Qt::CaseInsensitive) == 0 ||
           base.compare(QLatin1String("Minecraft.Win10.DX11.exe"), Qt::CaseInsensitive) == 0;
}

QString BedrockLaunch::parseApplicationIdFromManifestXml(const QString& xmlContent, QString* errorOut)
{
    if (xmlContent.trimmed().isEmpty()) {
        if (errorOut)
            *errorOut = QObject::tr("AppxManifest.xml is empty.");
        return {};
    }

    QXmlStreamReader xml(xmlContent);
    QString fallbackId;

    while (!xml.atEnd()) {
        xml.readNext();
        if (!xml.isStartElement() || xml.name() != QLatin1String("Application"))
            continue;

        const QString id = xml.attributes().value(QLatin1String("Id")).toString().trimmed();
        if (id.isEmpty() || id.contains('!') || id.contains('\\') || id.contains('/'))
            continue;

        const QString executable = xml.attributes().value(QLatin1String("Executable")).toString().trimmed();
        if (!executable.isEmpty() && isMinecraftExecutable(executable))
            return id;

        if (fallbackId.isEmpty())
            fallbackId = id;
    }

    if (xml.hasError()) {
        if (errorOut)
            *errorOut = QObject::tr("Failed to parse AppxManifest.xml: %1").arg(xml.errorString());
        return {};
    }

    if (fallbackId.isEmpty() && errorOut)
        *errorOut = QObject::tr("AppxManifest.xml does not declare a valid Application Id.");

    return fallbackId;
}

QString BedrockLaunch::resolveAumid(const QString& packageFamilyName, const QString& installLocation, QString* errorOut)
{
    if (packageFamilyName.trimmed().isEmpty()) {
        if (errorOut)
            *errorOut = QObject::tr("Missing PackageFamilyName for Bedrock instance.");
        return {};
    }

    // Microsoft Learn: AUMID = PackageFamilyName + "!" + Application/@Id
    // https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/package-identity-overview
    QString manifestErr;
    if (!installLocation.isEmpty()) {
        QFile manifestFile(QDir(installLocation).filePath(QStringLiteral("AppxManifest.xml")));
        if (manifestFile.open(QIODevice::ReadOnly | QIODevice::Text)) {
            const QString appId = parseApplicationIdFromManifestXml(QString::fromUtf8(manifestFile.readAll()), &manifestErr);
            if (!appId.isEmpty())
                return packageFamilyName + QLatin1Char('!') + appId;
        }
    }

#ifdef Q_OS_WIN
    const QString winrtAumid = queryAumidViaWinRT(packageFamilyName);
    if (!winrtAumid.isEmpty())
        return winrtAumid;
#endif

    if (errorOut) {
        *errorOut = manifestErr.isEmpty()
                        ? QObject::tr("Could not resolve AUMID for Bedrock package %1.").arg(packageFamilyName)
                        : manifestErr;
    }
    return {};
}

QList<qint64> BedrockLaunch::findRunningGamePids(const QString& installLocation)
{
    QList<qint64> pids;
#ifdef Q_OS_WIN
    const QString cleanDir = canonicalWinPath(installLocation);

    // Microsoft Learn: CreateToolhelp32Snapshot + Process32FirstW + QueryFullProcessImageNameW
    // https://learn.microsoft.com/en-us/windows/win32/api/tlhelp32/nf-tlhelp32-createtoolhelp32snapshot
    HANDLE snapshot = ::CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    if (snapshot == INVALID_HANDLE_VALUE)
        return pids;

    PROCESSENTRY32W entry{};
    entry.dwSize = sizeof(entry);
    if (::Process32FirstW(snapshot, &entry)) {
        do {
            const QString exeName = QString::fromWCharArray(entry.szExeFile);
            if (!isMinecraftExecutable(exeName))
                continue;

            if (cleanDir.isEmpty()) {
                pids.append(static_cast<qint64>(entry.th32ProcessID));
                continue;
            }

            HANDLE proc = ::OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, entry.th32ProcessID);
            if (!proc)
                continue;

            wchar_t pathBuf[1024]{};
            DWORD size = static_cast<DWORD>(std::size(pathBuf));
            if (::QueryFullProcessImageNameW(proc, 0, pathBuf, &size) && size > 0) {
                const QString exePath = canonicalWinPath(QString::fromWCharArray(pathBuf, static_cast<qsizetype>(size)));
                if (exePath.startsWith(cleanDir + QLatin1Char('/')))
                    pids.append(static_cast<qint64>(entry.th32ProcessID));
            }
            ::CloseHandle(proc);
        } while (::Process32NextW(snapshot, &entry));
    }

    ::CloseHandle(snapshot);
#else
    Q_UNUSED(installLocation);
#endif
    return pids;
}

bool BedrockLaunch::activateByAumid(const QString& aumid, qint64* pidOut, QString* errorOut, const QString& arguments)
{
#ifdef Q_OS_WIN
    if (aumid.trimmed().isEmpty()) {
        if (errorOut)
            *errorOut = QObject::tr("Cannot activate Bedrock with an empty AUMID.");
        return false;
    }

    // Matches LeviLauncher internal/uwp/activate_windows.go CoInitializeEx STA handling:
    // S_OK / S_FALSE need matching CoUninitialize; RPC_E_CHANGED_MODE reuses existing COM apartment.
    const HRESULT hrInit = ::CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    const bool shouldUninit = (hrInit == S_OK || hrInit == S_FALSE);
    if (FAILED(hrInit) && hrInit != RPC_E_CHANGED_MODE) {
        if (errorOut)
            *errorOut = formatHResultError(QObject::tr("CoInitializeEx failed"), hrInit);
        return false;
    }

    auto uninitCom = [shouldUninit]() {
        if (shouldUninit)
            ::CoUninitialize();
    };

    // Microsoft Learn: IApplicationActivationManager::ActivateApplication + CoAllowSetForegroundWindow
    // https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-iapplicationactivationmanager-activateapplication
    // https://learn.microsoft.com/en-us/windows/win32/api/objbase/nf-objbase-coallowsetforegroundwindow
    IApplicationActivationManager* manager = nullptr;
    HRESULT hr = ::CoCreateInstance(CLSID_ApplicationActivationManager, nullptr, CLSCTX_LOCAL_SERVER, IID_PPV_ARGS(&manager));
    if (FAILED(hr) || !manager) {
        if (errorOut)
            *errorOut = formatHResultError(QObject::tr("CoCreateInstance(ApplicationActivationManager) failed"), hr);
        uninitCom();
        return false;
    }

    ::CoAllowSetForegroundWindow(manager, nullptr);

    DWORD pid = 0;
    const LPCWSTR argsPtr = arguments.isEmpty() ? nullptr : reinterpret_cast<LPCWSTR>(arguments.utf16());
    hr = manager->ActivateApplication(reinterpret_cast<LPCWSTR>(aumid.utf16()), argsPtr, AO_NONE, &pid);
    manager->Release();
    uninitCom();

    if (FAILED(hr)) {
        if (errorOut)
            *errorOut = formatHResultError(QObject::tr("ActivateApplication(%1) failed").arg(aumid), hr);
        return false;
    }

    if (pidOut)
        *pidOut = static_cast<qint64>(pid);
    return true;
#else
    Q_UNUSED(aumid);
    Q_UNUSED(pidOut);
    Q_UNUSED(arguments);
    if (errorOut)
        *errorOut = QObject::tr("Bedrock COM activation is only supported on Windows.");
    return false;
#endif
}

void BedrockLaunch::failWithLog(const QString& reason)
{
    emit logLine(reason + QLatin1Char('\n'), MessageLevel::Error);
    emitFailed(reason);
}

bool BedrockLaunch::launchExecutableDirect(const QString& exePath, const QString& workingDir, qint64* pidOut, QString* errorOut)
{
#ifdef Q_OS_MACOS
    if (exePath.trimmed().isEmpty() || !QFileInfo::exists(exePath)) {
        if (errorOut)
            *errorOut = QObject::tr("Minecraft Bedrock executable not found: %1").arg(exePath);
        return false;
    }

    QString winePrefix;
    const QString wineExe = findMacOsWineRuntime(&winePrefix);
    if (wineExe.isEmpty()) {
        if (errorOut) {
            *errorOut = QObject::tr("No Wine runtime found on macOS. Install Wine (Homebrew), CrossOver, Whisky, or LeviLauncher MetalSharp runtime.");
        }
        return false;
    }

    QDir().mkpath(winePrefix);
    QProcess proc;
    proc.setProgram(wineExe);
    proc.setArguments({ exePath });
    proc.setWorkingDirectory(workingDir);
    QProcessEnvironment env = QProcessEnvironment::systemEnvironment();
    env.insert(QStringLiteral("WINEPREFIX"), winePrefix);
    env.insert(QStringLiteral("LEVI_WINE_INPUT_FIX"), QStringLiteral("1"));
    proc.setProcessEnvironment(env);

    qint64 pid = 0;
    if (!proc.startDetached(&pid)) {
        if (errorOut)
            *errorOut = QObject::tr("Failed to launch Bedrock via Wine (%1).").arg(wineExe);
        return false;
    }
    if (pidOut)
        *pidOut = pid;
    return true;
#elif defined(Q_OS_LINUX)
    qint64 pid = 0;
    if (exePath.startsWith(QLatin1String("flatpak:"))) {
        const QString appId = exePath.mid(8);
        if (!QProcess::startDetached(QStringLiteral("flatpak"), { QStringLiteral("run"), appId }, workingDir, &pid)) {
            if (errorOut)
                *errorOut = QObject::tr("Failed to launch Flatpak Bedrock runner (%1).").arg(appId);
            return false;
        }
    } else if (!exePath.trimmed().isEmpty() && QFileInfo::exists(exePath)) {
        if (!QProcess::startDetached(exePath, {}, workingDir, &pid)) {
            if (errorOut)
                *errorOut = QObject::tr("Failed to start Linux Bedrock runner: %1").arg(exePath);
            return false;
        }
    } else {
        if (errorOut) {
            *errorOut = QObject::tr("Minecraft Bedrock on Linux requires mcpelauncher-client or Flatpak (io.mrarm.mcpelauncher).");
        }
        return false;
    }
    if (pidOut)
        *pidOut = pid;
    return true;
#else
    if (exePath.trimmed().isEmpty() || !QFileInfo::exists(exePath)) {
        if (errorOut)
            *errorOut = QObject::tr("Minecraft Bedrock executable not found: %1").arg(QDir::toNativeSeparators(exePath));
        return false;
    }

    qint64 pid = 0;
    if (!QProcess::startDetached(exePath, {}, workingDir, &pid)) {
        if (errorOut)
            *errorOut = QObject::tr("Failed to start Minecraft Bedrock executable: %1").arg(QDir::toNativeSeparators(exePath));
        return false;
    }

    if (pidOut)
        *pidOut = pid;
    return true;
#endif
}

void BedrockLaunch::finishActivation(bool ok, qint64 pid, const QString& error, const QString& installLocation)
{
    auto* instance = m_bedrockTask ? m_bedrockTask->bedrockInstance() : nullptr;
    if (!instance) {
        failWithLog(tr("No Bedrock instance attached to launch task."));
        return;
    }

    if (!ok) {
        QString detailed = error.isEmpty() ? tr("Failed to activate Minecraft Bedrock.") : error;
        if (installLocation.trimmed().isEmpty()) {
            detailed += QLatin1Char('\n') +
                        tr("Hint: Package InstallLocation is empty; the Windows AppX registration may be broken or incomplete.");
        }
        failWithLog(detailed);
        return;
    }

    if (pid <= 0) {
        const QList<qint64> spawned = findRunningGamePids(installLocation);
        if (!spawned.isEmpty())
            pid = spawned.first();
    }

    m_parent->setPid(pid > 0 ? pid : -1);
    instance->setMinecraftRunning(true);
    if (pid > 0) {
        emit logLine(QStringLiteral("Bedrock activated (PID: %1)\n").arg(pid), MessageLevel::Launcher);
    } else {
        emit logLine(QStringLiteral("Bedrock activated; waiting for game process...\n"), MessageLevel::Launcher);
    }

    emitSucceeded();
}

void BedrockLaunch::executeTask()
{
    auto* instance = m_bedrockTask ? m_bedrockTask->bedrockInstance() : nullptr;
    if (!instance) {
        failWithLog(tr("No Bedrock instance attached to launch task."));
        return;
    }

    const QString family = instance->packageFamilyName().trimmed();
    const QString configuredPath = instance->installPath().trimmed();
    if (family.isEmpty() && configuredPath.isEmpty()) {
        failWithLog(tr("Bedrock instance does not have a PackageFamilyName configured."));
        return;
    }

    setStatus(tr("Checking installed Bedrock package..."));
    const QList<BedrockVersionPtr> installed = m_scanner ? m_scanner() : BedrockVersionList::scanInstalledPackages();

    const bool preferGDK = instance->isGDK() && !instance->isUWP();
    const bool preferUWP = instance->isUWP() && !instance->isGDK();

    BedrockVersionPtr matchedPkg;
    if (!configuredPath.isEmpty()) {
        BedrockVersionPtr fromConfigured =
            family.isEmpty() ? nullptr : BedrockVersionList::selectBestPackage(installed, family, configuredPath, preferGDK, preferUWP);
        if (fromConfigured &&
            QDir::cleanPath(fromConfigured->installLocation).compare(QDir::cleanPath(configuredPath), Qt::CaseInsensitive) == 0) {
            matchedPkg = fromConfigured;
        } else {
            matchedPkg = BedrockVersionList::inspectInstallDirectory(configuredPath);
        }
    }
    if (!matchedPkg && !family.isEmpty()) {
        matchedPkg = BedrockVersionList::selectBestPackage(installed, family, configuredPath, preferGDK, preferUWP);
    }

    if (!matchedPkg) {
        for (const auto& candidate : installed) {
            if (candidate && candidate->packageFamilyName.compare(family, Qt::CaseInsensitive) == 0 &&
                !candidate->installLocation.trimmed().isEmpty()) {
                failWithLog(tr("Minecraft Bedrock install folder does not exist: %1\n"
                               "No valid fallback GDK/UWP package was found for %2.")
                                .arg(QDir::toNativeSeparators(candidate->installLocation), family));
                return;
            }
        }
        failWithLog(tr("Minecraft Bedrock package (%1) is not installed or registered.").arg(family.isEmpty() ? configuredPath : family));
        return;
    }

    const QString installLoc = matchedPkg->installLocation.trimmed();
#ifdef Q_OS_WIN
    if (!m_activator && !m_directLauncher && !installLoc.isEmpty() &&
        !BedrockVersionList::isValidInstallDirectory(installLoc, !matchedPkg->isDevelopmentMode)) {
        failWithLog(tr("Minecraft Bedrock install folder is invalid or missing executable: %1")
                        .arg(QDir::toNativeSeparators(installLoc)));
        return;
    }
#endif

    const QList<qint64> existingPids = findRunningGamePids(installLoc);
    if (!existingPids.isEmpty()) {
        failWithLog(tr("Minecraft Bedrock is already running (PID %1).").arg(existingPids.first()));
        return;
    }

    m_bedrockTask->setInstallLocation(installLoc);
    setStatus(tr("Launching Minecraft Bedrock..."));

    // Matches LeviLauncher versionlaunch: unregistered GDK instances run Minecraft.Windows.exe directly;
    // registered Store/UWP packages activate via Windows AppModel (IApplicationActivationManager).
#ifdef Q_OS_MACOS
    if (matchedPkg->isUWP && !matchedPkg->isGDK && !m_activator && !m_directLauncher) {
        failWithLog(tr("UWP Bedrock packages are only supported on Windows; select a GDK Bedrock build for macOS."));
        return;
    }
    const bool useDirectGdkLaunch = (matchedPkg->isGDK && !matchedPkg->isRegistered) || !m_activator;
#elif defined(Q_OS_LINUX)
    const bool useDirectGdkLaunch = (matchedPkg->isGDK && !matchedPkg->isRegistered) || !m_activator;
#else
    const bool useDirectGdkLaunch = matchedPkg->isGDK && !matchedPkg->isRegistered;
#endif
    if (useDirectGdkLaunch) {
#ifdef Q_OS_LINUX
        const QString exePath =
            (installLoc.startsWith(QLatin1String("flatpak:")) || QFileInfo(installLoc).fileName() == QLatin1String("mcpelauncher-client"))
                ? installLoc
                : BedrockVersionList::findExecutableInDir(installLoc);
        if (exePath.isEmpty()) {
            failWithLog(tr("Minecraft Bedrock on Linux requires mcpelauncher-client or Flatpak (io.mrarm.mcpelauncher)."));
            return;
        }
#else
        const QString exePath = BedrockVersionList::findExecutableInDir(installLoc);
        if (exePath.isEmpty()) {
            failWithLog(tr("Minecraft Bedrock executable not found in: %1").arg(QDir::toNativeSeparators(installLoc)));
            return;
        }
#endif
        emit logLine(QStringLiteral("Launching Minecraft Bedrock GDK (%1)...\n").arg(QDir::toNativeSeparators(exePath)),
                     MessageLevel::Launcher);
        qint64 pid = 0;
        QString error;
        const bool ok = m_directLauncher ? m_directLauncher(exePath, installLoc, &pid, &error)
                                         : launchExecutableDirect(exePath, installLoc, &pid, &error);
        finishActivation(ok, pid, error, installLoc);
        return;
    }

    if (!matchedPkg->isRegistered && !m_activator) {
        failWithLog(tr("Minecraft Bedrock UWP package at %1 is not registered in Windows.")
                        .arg(QDir::toNativeSeparators(installLoc)));
        return;
    }

    QString error;
    const QString aumid = resolveAumid(matchedPkg->packageFamilyName, installLoc, &error);
    if (aumid.isEmpty()) {
        failWithLog(error);
        return;
    }

    emit logLine(QStringLiteral("Activating Minecraft Bedrock (%1)...\n").arg(aumid), MessageLevel::Launcher);

    if (m_activator) {
        qint64 pid = 0;
        const bool ok = m_activator(aumid, &pid, &error);
        finishActivation(ok, pid, error, installLoc);
        return;
    }

    struct ActivationResult {
        bool ok = false;
        qint64 pid = 0;
        QString error;
    };
    auto result = std::make_shared<ActivationResult>();
    auto* worker = QThread::create([aumid, result]() {
        result->ok = BedrockLaunch::activateByAumid(aumid, &result->pid, &result->error);
    });
    m_activationThread = worker;
    connect(worker, &QThread::finished, worker, &QObject::deleteLater);
    connect(worker, &QThread::finished, this, [this, worker, result, installLoc]() {
        if (m_activationThread == worker)
            m_activationThread.clear();
        finishActivation(result->ok, result->pid, result->error, installLoc);
    });
    worker->start();
}
