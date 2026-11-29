// SPDX-License-Identifier: GPL-3.0-only

#include "BedrockLaunch.h"

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QXmlStreamReader>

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

#ifdef Q_OS_WIN
QString queryAumidViaWinRT(const QString& packageFamilyName)
{
#if __has_include(<winrt/Windows.ApplicationModel.Core.h>)
    bool didInit = false;
    try {
        winrt::init_apartment(winrt::apartment_type::multi_threaded);
        didInit = true;
    } catch (const winrt::hresult_error&) {
        // RPC_E_CHANGED_MODE: thread already initialized COM/WinRT; reuse existing apartment.
    }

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

    if (didInit)
        winrt::uninit_apartment();
    return aumid;
#else
    Q_UNUSED(packageFamilyName);
    return {};
#endif
}
#endif

}  // namespace

BedrockLaunch::BedrockLaunch(BedrockLaunchTask* parent, PackageScannerFn scanner, ActivateFn activator)
    : LaunchStep(parent), m_bedrockTask(parent), m_scanner(std::move(scanner)), m_activator(std::move(activator))
{}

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
            *errorOut = QObject::tr("CoInitializeEx failed: HRESULT 0x%1").arg(static_cast<quint32>(hrInit), 8, 16, QLatin1Char('0'));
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
            *errorOut = QObject::tr("CoCreateInstance(ApplicationActivationManager) failed: HRESULT 0x%1")
                            .arg(static_cast<quint32>(hr), 8, 16, QLatin1Char('0'));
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
            *errorOut = QObject::tr("ActivateApplication(%1) failed: HRESULT 0x%2")
                            .arg(aumid)
                            .arg(static_cast<quint32>(hr), 8, 16, QLatin1Char('0'));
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

void BedrockLaunch::executeTask()
{
    auto* instance = m_bedrockTask ? m_bedrockTask->bedrockInstance() : nullptr;
    if (!instance) {
        emitFailed(tr("No Bedrock instance attached to launch task."));
        return;
    }

    const QString family = instance->packageFamilyName().trimmed();
    if (family.isEmpty()) {
        emitFailed(tr("Bedrock instance does not have a PackageFamilyName configured."));
        return;
    }

    setStatus(tr("Checking installed Bedrock package..."));
    const QList<BedrockVersionPtr> installed = m_scanner ? m_scanner() : BedrockVersionList::scanInstalledPackages();
    BedrockVersionPtr matchedPkg;
    for (const auto& pkg : installed) {
        if (pkg && pkg->packageFamilyName.compare(family, Qt::CaseInsensitive) == 0) {
            matchedPkg = pkg;
            break;
        }
    }

    if (!matchedPkg) {
        emitFailed(tr("Minecraft Bedrock package (%1) is not installed or registered.").arg(family));
        return;
    }

    const QList<qint64> existingPids = findRunningGamePids(matchedPkg->installLocation);
    if (!existingPids.isEmpty()) {
        emitFailed(tr("Minecraft Bedrock is already running (PID %1).").arg(existingPids.first()));
        return;
    }

    QString error;
    const QString aumid = resolveAumid(matchedPkg->packageFamilyName, matchedPkg->installLocation, &error);
    if (aumid.isEmpty()) {
        emitFailed(error);
        return;
    }

    m_bedrockTask->setInstallLocation(matchedPkg->installLocation);
    emit logLine(QStringLiteral("Activating Minecraft Bedrock (%1)...\n").arg(aumid), MessageLevel::Launcher);
    setStatus(tr("Launching Minecraft Bedrock..."));

    qint64 pid = 0;
    const bool ok = m_activator ? m_activator(aumid, &pid, &error) : activateByAumid(aumid, &pid, &error);
    if (!ok) {
        emitFailed(error);
        return;
    }

    if (pid <= 0) {
        const QList<qint64> spawned = findRunningGamePids(matchedPkg->installLocation);
        if (!spawned.isEmpty())
            pid = spawned.first();
    }

    m_parent->setPid(pid > 0 ? pid : -1);
    instance->setMinecraftRunning(true);
    emit logLine(QStringLiteral("Bedrock activated (PID: %1)\n").arg(m_parent->pid()), MessageLevel::Launcher);

    emitSucceeded();
}
