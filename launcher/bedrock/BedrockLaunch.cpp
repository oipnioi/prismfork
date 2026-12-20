// SPDX-License-Identifier: GPL-3.0-only

#include "BedrockLaunch.h"
#include "Application.h"
#include "prismfork_rust.h"

#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QProcess>
#include <QProcessEnvironment>
#include <QStandardPaths>
#include <QTemporaryDir>
#include <QTimer>
#include <memory>

#include "MMCZip.h"
#include "bedrock/BedrockInjector.h"
#include "bedrock/BedrockInstance.h"
#include "bedrock/BedrockLaunchTask.h"
#ifdef Q_OS_LINUX
#include "bedrock/LinuxBedrockRuntime.h"
#endif

namespace {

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
        QDir(appSupport).filePath(QStringLiteral("LeviLauncher/Runtimes/MetalSharp")),
        QDir(appSupport).filePath(QStringLiteral("LeviLauncher/runtime")),
        QStringLiteral("/Applications"),
        QDir(home).filePath(QStringLiteral("Applications")),
    };
    const QStringList innerLayouts{
        QStringLiteral("Contents/MacOS/wine"),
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
                    if (app.filePath().contains(QLatin1String("MetalSharp")) && prefixOut) {
                        const QString siblingPrefix = QDir(app.absolutePath()).filePath(QStringLiteral("prefix"));
                        const QString defaultMetalSharpPrefix = QDir(appSupport).filePath(QStringLiteral("LeviLauncher/Runtimes/MetalSharp/prefix"));
                        if (QDir(siblingPrefix).exists() && QFileInfo(siblingPrefix).isWritable()) {
                            *prefixOut = siblingPrefix;
                        } else {
                            *prefixOut = defaultMetalSharpPrefix;
                        }
                    } else if (rel.contains(QLatin1String("CrossOver")) && prefixOut) {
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
    const QByteArray xmlUtf8 = xmlContent.toUtf8();
    PfByteBuffer out{};
    PfByteBuffer errOut{};
    if (pf_bedrock_parse_manifest_app_id(reinterpret_cast<const uint8_t*>(xmlUtf8.constData()), static_cast<size_t>(xmlUtf8.size()), &out,
                                         &errOut)) {
        QString id = QString::fromUtf8(reinterpret_cast<const char*>(out.ptr), static_cast<qsizetype>(out.len));
        pf_free_buffer(out);
        return id;
    }
    if (errorOut && errOut.ptr) {
        *errorOut = QString::fromUtf8(reinterpret_cast<const char*>(errOut.ptr), static_cast<qsizetype>(errOut.len));
    }
    pf_free_buffer(errOut);
    return {};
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
    const QByteArray famUtf8 = packageFamilyName.toUtf8();
    PfByteBuffer aumidOut{};
    QString winrtAumid;
    if (pf_bedrock_query_aumid_by_family(reinterpret_cast<const uint8_t*>(famUtf8.constData()), static_cast<size_t>(famUtf8.size()), &aumidOut)) {
        winrtAumid = QString::fromUtf8(reinterpret_cast<const char*>(aumidOut.ptr), static_cast<qsizetype>(aumidOut.len));
        pf_free_buffer(aumidOut);
    }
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
    const QByteArray dirUtf8 = installLocation.toUtf8();
    PfByteBuffer out{};
    if (pf_bedrock_find_running_pids(reinterpret_cast<const uint8_t*>(dirUtf8.constData()), static_cast<size_t>(dirUtf8.size()), &out)) {
        const QByteArray json(reinterpret_cast<const char*>(out.ptr), static_cast<qsizetype>(out.len));
        pf_free_buffer(out);
        const QJsonDocument doc = QJsonDocument::fromJson(json);
        for (const QJsonValue& val : doc.array()) {
            pids.append(static_cast<qint64>(val.toInteger()));
        }
    }
    return pids;
}

bool BedrockLaunch::activateByAumid(const QString& aumid, qint64* pidOut, QString* errorOut, const QString& arguments)
{
    const QByteArray aumidUtf8 = aumid.toUtf8();
    const QByteArray argsUtf8 = arguments.toUtf8();
    uint32_t pid = 0;
    PfByteBuffer errOut{};
    if (pf_bedrock_activate_application(reinterpret_cast<const uint8_t*>(aumidUtf8.constData()), static_cast<size_t>(aumidUtf8.size()),
                                        reinterpret_cast<const uint8_t*>(argsUtf8.constData()), static_cast<size_t>(argsUtf8.size()),
                                        &pid, &errOut)) {
        if (pidOut)
            *pidOut = static_cast<qint64>(pid);
        return true;
    }
    if (errorOut && errOut.ptr) {
        *errorOut = QString::fromUtf8(reinterpret_cast<const char*>(errOut.ptr), static_cast<qsizetype>(errOut.len));
    }
    pf_free_buffer(errOut);
    return false;
}

void BedrockLaunch::failWithLog(const QString& reason)
{
    emit logLine(reason + QLatin1Char('\n'), MessageLevel::Error);
    emitFailed(reason);
}

bool BedrockLaunch::launchExecutableDirect(const QString& exePath, const QString& workingDir, qint64* pidOut, QString* errorOut, BedrockInstance* instance)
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
    QProcessEnvironment env = instance ? instance->createLaunchEnvironment() : QProcessEnvironment::systemEnvironment();
    env.insert(QStringLiteral("WINEPREFIX"), winePrefix);
    env.insert(QStringLiteral("LEVI_WINE_INPUT_FIX"), QStringLiteral("1"));
    env.insert(QStringLiteral("WINEDLLOVERRIDES"), QStringLiteral("xgameruntime,mcwinrt=n"));
    const QString sys32 = QDir(winePrefix).filePath(QStringLiteral("drive_c/windows/system32"));
    QDir().mkpath(sys32);
    for (const char* name : { "xgameruntime.dll", "mcwinrt.dll" }) {
        const QString src = QStringLiteral(":/bedrock/compat/%1").arg(QLatin1String(name));
        const QString dst = QDir(sys32).filePath(QLatin1String(name));
        if (QFileInfo::exists(src) && (!QFileInfo::exists(dst) || QFileInfo(src).size() != QFileInfo(dst).size())) {
            QFile::remove(dst);
            QFile::copy(src, dst);
        }
    }

    const QString regMarker = QDir(winePrefix).filePath(QStringLiteral(".prismfork_winrt_reg_v1"));
    if (!QFileInfo::exists(regMarker)) {
        const QString tmpReg = QDir(winePrefix).filePath(QStringLiteral("winrt.reg"));
        bool regImported = false;
        if (QFile::copy(QStringLiteral(":/bedrock/compat/winrt.reg"), tmpReg) || QFileInfo::exists(tmpReg)) {
            QProcess regProc;
            regProc.setWorkingDirectory(winePrefix);
            regProc.setProcessEnvironment(env);
            regProc.start(wineExe, { QStringLiteral("reg.exe"), QStringLiteral("import"), QStringLiteral("winrt.reg") });
            if (regProc.waitForFinished(15000)) {
                regImported = (regProc.exitStatus() == QProcess::NormalExit && regProc.exitCode() == 0);
            }
            QFile::remove(tmpReg);
        }
        QProcess svcProc;
        svcProc.setWorkingDirectory(winePrefix);
        svcProc.setProcessEnvironment(env);
        svcProc.start(wineExe,
                      { QStringLiteral("reg.exe"), QStringLiteral("add"),
                        QStringLiteral("HKLM\\System\\CurrentControlSet\\Services\\GameInputRedistService"),
                        QStringLiteral("/v"), QStringLiteral("Start"), QStringLiteral("/t"), QStringLiteral("REG_DWORD"),
                        QStringLiteral("/d"), QStringLiteral("4"), QStringLiteral("/f") });
        svcProc.waitForFinished(10000);
        if (regImported) {
            QFile markerFile(regMarker);
            if (markerFile.open(QIODevice::WriteOnly))
                markerFile.write("1");
        }
    }

    QStringList args{ exePath };
    if (instance) {
        if (instance->consumeForceEditorOnce() || instance->enableEditorMode())
            args << QStringLiteral("-Editor") << QStringLiteral("true");
        const QString extraArgs = instance->launchArgs().trimmed();
        if (!extraArgs.isEmpty())
            args << QProcess::splitCommand(extraArgs);
    }

    QProcess proc;
    proc.setProgram(wineExe);
    proc.setArguments(args);
    proc.setWorkingDirectory(workingDir);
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
    const QString dataRoot = APPLICATION ? APPLICATION->dataRoot() : QString();
    const QString protonDir = LinuxBedrockRuntime::findProtonDir(dataRoot);
    const QString umuRun = LinuxBedrockRuntime::findUmuRun(dataRoot);
    if (!protonDir.isEmpty() && !umuRun.isEmpty() && exePath.endsWith(QLatin1String(".exe"), Qt::CaseInsensitive)) {
        const QString compatData = LinuxBedrockRuntime::compatDataDir(dataRoot);
        QDir().mkpath(QDir(compatData).filePath(QStringLiteral("pfx")));
        const QString deps = LinuxBedrockRuntime::depsDir(dataRoot);
        const QString gameDir = QFileInfo(exePath).absolutePath();
        for (const char* dll : { "XCurl.dll", "libHttpClient.GDK.dll" }) {
            const QString src = QDir(deps).filePath(QLatin1String(dll));
            const QString dst = QDir(gameDir).filePath(QLatin1String(dll));
            if (QFileInfo::exists(src) && !QFileInfo::exists(dst))
                QFile::copy(src, dst);
        }
        QProcessEnvironment env = instance ? instance->createLaunchEnvironment() : QProcessEnvironment::systemEnvironment();
        env.insert(QStringLiteral("WINEPREFIX"), QDir(compatData).filePath(QStringLiteral("pfx")));
        env.insert(QStringLiteral("PROTONPATH"), protonDir);
        env.insert(QStringLiteral("GAMEID"), QStringLiteral("umu-default"));
        env.insert(QStringLiteral("WINEDLLOVERRIDES"), QStringLiteral("XCurl=n;libHttpClient.GDK=n;cryptbase=n,b"));
        env.insert(QStringLiteral("XODUS_HOME"), LinuxBedrockRuntime::xodusHomeDir(dataRoot));
        if (qEnvironmentVariableIsEmpty("DISPLAY") && !qEnvironmentVariableIsEmpty("WAYLAND_DISPLAY"))
            env.insert(QStringLiteral("PROTON_ENABLE_WAYLAND"), QStringLiteral("1"));
        QProcess proc;
        proc.setProgram(umuRun);
        proc.setArguments({ exePath });
        proc.setWorkingDirectory(workingDir);
        proc.setProcessEnvironment(env);
        qint64 pid = 0;
        if (!proc.startDetached(&pid)) {
            if (errorOut)
                *errorOut = QObject::tr("Failed to launch Bedrock via umu-run (%1).").arg(umuRun);
            return false;
        }
        if (pidOut)
            *pidOut = pid;
        return true;
    }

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

    QProcess proc;
    proc.setProgram(exePath);
    QStringList args;
    if (instance) {
        if (instance->consumeForceEditorOnce() || instance->enableEditorMode())
            args << QStringLiteral("-Editor") << QStringLiteral("true");
        const QString extraArgs = instance->launchArgs().trimmed();
        if (!extraArgs.isEmpty())
            args << QProcess::splitCommand(extraArgs);
        proc.setProcessEnvironment(instance->createLaunchEnvironment());
    }
    if (!args.isEmpty())
        proc.setArguments(args);
    proc.setWorkingDirectory(workingDir);
    qint64 pid = 0;
    if (!proc.startDetached(&pid)) {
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

#ifdef Q_OS_WIN
    if (!instance->consumeSkipAutoInjectOnce() && instance->injectorAutoEnable() && !instance->injectorDllPath().trimmed().isEmpty()) {
        QCoreApplication* app = QCoreApplication::instance();
        if (app) {
            const QString dllPath = instance->injectorDllPath().trimmed();
            const bool isCustomTarget = instance->injectorCustomTarget();
            const bool isUwpTarget = instance->isUWP() && !isCustomTarget;
            const QString targetProc = isCustomTarget ? instance->injectorTargetProcess() : QStringLiteral("Minecraft.Windows.exe");
            const int delayMs = qBound(0, instance->injectorDelaySec(), 60) * 1000;
            const quint32 explicitPid = (!isCustomTarget && pid > 0) ? static_cast<quint32>(pid) : 0;
            QPointer<LaunchTask> launchTask(m_parent);
            QPointer<QCoreApplication> appPtr(app);
            QTimer::singleShot(delayMs, app, [appPtr, launchTask, dllPath, targetProc, explicitPid, isUwpTarget]() {
                auto* worker = QThread::create([appPtr, launchTask, dllPath, targetProc, explicitPid, isUwpTarget]() {
                    QString aclWarn;
                    if (isUwpTarget) {
                        QString aclErr;
                        if (!BedrockInjector::grantUwpDllAccess(dllPath, &aclErr))
                            aclWarn = aclErr;
                    }

                    QString err;
                    quint32 injPid = 0;
                    bool injected = false;
                    const int maxAttempts = (explicitPid == 0) ? 32 : 1;
                    for (int attempt = 0; attempt < maxAttempts; ++attempt) {
                        if (BedrockInjector::injectDll(targetProc, explicitPid, dllPath, &injPid, &err)) {
                            injected = true;
                            break;
                        }
                        if (attempt + 1 < maxAttempts)
                            QThread::msleep(250);
                    }

                    if (!appPtr)
                        return;
                    if (!injected) {
                        if (!aclWarn.isEmpty())
                            err += QStringLiteral(" (UWP ACL warning: %1)").arg(aclWarn);
                        QMetaObject::invokeMethod(
                            appPtr,
                            [launchTask, err]() {
                                if (launchTask)
                                    launchTask->onLogLine(QStringLiteral("Auto-inject failed: %1\n").arg(err), MessageLevel::Warning);
                            },
                            Qt::QueuedConnection);
                        return;
                    }
                    QMetaObject::invokeMethod(
                        appPtr,
                        [launchTask, injPid, dllPath]() {
                            if (launchTask) {
                                launchTask->onLogLine(
                                    QStringLiteral("Auto-injected %1 into PID %2\n").arg(QFileInfo(dllPath).fileName()).arg(injPid),
                                    MessageLevel::Launcher);
                            }
                        },
                        Qt::QueuedConnection);
                });
                QObject::connect(worker, &QThread::finished, worker, &QObject::deleteLater);
                worker->start();
            });
        }
    }
#endif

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
                                         : launchExecutableDirect(exePath, installLoc, &pid, &error, instance);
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
    QString launchArgs = instance->launchArgs();
    if (instance->consumeForceEditorOnce() || instance->enableEditorMode()) {
        const QString uri = instance->packageFamilyName().contains(QLatin1String("Beta"), Qt::CaseInsensitive)
                                ? QStringLiteral("minecraft-preview://editor")
                                : QStringLiteral("minecraft://editor");
        launchArgs = launchArgs.isEmpty() ? uri : (launchArgs + QLatin1Char(' ') + uri);
    }
    auto* worker = QThread::create([aumid, launchArgs, result]() {
        result->ok = BedrockLaunch::activateByAumid(aumid, &result->pid, &result->error, launchArgs);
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

bool BedrockLaunch::importContentPackage(BedrockInstance* instance, const QString& filePath, QString* targetDirOut, QString* errorOut)
{
    if (!instance) {
        if (errorOut)
            *errorOut = QObject::tr("No Bedrock instance selected.");
        return false;
    }

    const QFileInfo fi(filePath);
    const QString ext = fi.suffix().toLower();
    if (ext != QLatin1String("mcworld") && ext != QLatin1String("mcpack") && ext != QLatin1String("mcaddon")
        && ext != QLatin1String("mctemplate")) {
        if (errorOut)
            *errorOut = QObject::tr("Unsupported Bedrock package type: %1").arg(fi.fileName());
        return false;
    }

    const QString base = instance->comMojangPath();
    QDir().mkpath(base);
    QTemporaryDir tempDir(QDir(base).filePath(QStringLiteral(".import-tmp-XXXXXX")));
    if (!tempDir.isValid()) {
        if (errorOut)
            *errorOut = QObject::tr("Failed to create temporary staging folder for '%1'.").arg(fi.fileName());
        return false;
    }

    if (!MMCZip::extractDir(filePath, tempDir.path()).has_value()) {
        if (errorOut)
            *errorOut = QObject::tr("Failed to extract '%1'.").arg(fi.fileName());
        return false;
    }

    QString subFolder;
    if (ext == QLatin1String("mcworld") || ext == QLatin1String("mctemplate")) {
        subFolder = QStringLiteral("minecraftWorlds");
    } else {
        auto detectFromManifest = [](const QString& manifestPath) -> QString {
            QFile mf(manifestPath);
            if (!mf.open(QIODevice::ReadOnly))
                return {};
            const QByteArray json = mf.readAll();
            PfByteBuffer out{};
            if (!pf_bedrock_parse_pack_manifest_kind(reinterpret_cast<const uint8_t*>(json.constData()), static_cast<size_t>(json.size()), &out))
                return {};
            const QString kind = QString::fromUtf8(reinterpret_cast<const char*>(out.ptr), static_cast<qsizetype>(out.len));
            pf_free_buffer(out);
            return kind;
        };

        subFolder = detectFromManifest(QDir(tempDir.path()).filePath(QStringLiteral("manifest.json")));
        if (subFolder.isEmpty()) {
            const QDir stageDir(tempDir.path());
            for (const QString& entry : stageDir.entryList(QDir::Dirs | QDir::NoDotAndDotDot, QDir::Name)) {
                subFolder = detectFromManifest(stageDir.filePath(entry + QStringLiteral("/manifest.json")));
                if (!subFolder.isEmpty())
                    break;
            }
        }
        if (subFolder.isEmpty()) {
            subFolder = (ext == QLatin1String("mcaddon")) ? QStringLiteral("behavior_packs") : QStringLiteral("resource_packs");
        }
    }

    const QString fileName = fi.fileName();
    const QString rawFolderName = ext.isEmpty() ? fileName : fileName.left(fileName.size() - ext.size() - 1);
    const QByteArray nameUtf8 = rawFolderName.toUtf8();
    QString folderName = QStringLiteral("imported-pack");
    PfByteBuffer nameOut{};
    if (pf_bedrock_sanitize_folder_segment(reinterpret_cast<const uint8_t*>(nameUtf8.constData()), static_cast<size_t>(nameUtf8.size()), &nameOut)) {
        folderName = QString::fromUtf8(reinterpret_cast<const char*>(nameOut.ptr), static_cast<qsizetype>(nameOut.len));
        pf_free_buffer(nameOut);
    }

    const QString parentDir = QDir(base).filePath(subFolder);
    QDir().mkpath(parentDir);
    const QString dest = QDir(parentDir).filePath(folderName);
    if (QFileInfo::exists(dest)) {
        if (errorOut)
            *errorOut = QObject::tr("Destination already exists: %1").arg(dest);
        return false;
    }

    tempDir.setAutoRemove(false);
    if (!QDir().rename(tempDir.path(), dest)) {
        tempDir.setAutoRemove(true);
        if (errorOut)
            *errorOut = QObject::tr("Failed to move '%1' into '%2'.").arg(fi.fileName(), dest);
        return false;
    }

    if (targetDirOut)
        *targetDirOut = dest;
    return true;
}
