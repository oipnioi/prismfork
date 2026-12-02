// SPDX-License-Identifier: GPL-3.0-only

#include <QDir>
#include <QFile>
#include <QList>
#include <QPair>
#include <QTemporaryDir>
#include <QTest>
#include <memory>

#include <MessageLevel.h>
#include <bedrock/BedrockInstance.h>
#include <bedrock/BedrockLaunch.h>
#include <bedrock/BedrockLaunchTask.h>
#include <bedrock/BedrockProcessWatch.h>
#include <settings/INISettingsObject.h>

namespace {

void registerBaseGlobalSettings(INISettingsObject& global)
{
    global.registerSetting("ShowGameTime", true);
    global.registerSetting("RecordGameTime", true);
    global.registerSetting("PreLoadCommand", QString());
    global.registerSetting("PreLaunchCommand", QString());
    global.registerSetting("WrapperCommand", QString());
    global.registerSetting("PostExitCommand", QString());
    global.registerSetting("ShowConsole", false);
    global.registerSetting("AutoCloseConsole", false);
    global.registerSetting("ShowConsoleOnError", true);
    global.registerSetting("LogPrePostOutput", true);
    global.registerSetting("ConsoleMaxLines", 100000);
    global.registerSetting("ConsoleOverflowStop", true);
}

struct TestBedrockEnv {
    QTemporaryDir rootDir;
    std::unique_ptr<INISettingsObject> globalSettings;
    std::unique_ptr<BedrockInstance> instance;
    std::unique_ptr<BedrockLaunchTask> task;
    BedrockVersionPtr pkg;

    bool init(bool writeManifest = true)
    {
        if (!rootDir.isValid())
            return false;
        if (writeManifest) {
            QFile manifest(QDir(rootDir.path()).filePath(QStringLiteral("AppxManifest.xml")));
            if (!manifest.open(QIODevice::WriteOnly | QIODevice::Text))
                return false;
            manifest.write(
                "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n"
                "<Package><Identity Name=\"Microsoft.MinecraftUWP\" Version=\"1.26.1301.0\" />\n"
                "<Applications><Application Id=\"Game\" Executable=\"Minecraft.Windows.exe\" /></Applications></Package>");
            manifest.close();
        }
        globalSettings = std::make_unique<INISettingsObject>(QDir(rootDir.path()).filePath(QStringLiteral("global.cfg")));
        registerBaseGlobalSettings(*globalSettings);

        auto instSettings = std::make_unique<INISettingsObject>(QDir(rootDir.path()).filePath(QStringLiteral("instance.cfg")));
        instance = std::make_unique<BedrockInstance>(globalSettings.get(), std::move(instSettings), rootDir.path());
        instance->setPackageFamilyName(QStringLiteral("MICROSOFT.MINECRAFTUWP_8wekyb3d8bbwe"));

        task = BedrockLaunchTask::create(instance.get());
        pkg = std::make_shared<BedrockVersion>();
        pkg->packageFamilyName = QStringLiteral("MICROSOFT.MINECRAFTUWP_8wekyb3d8bbwe");
        pkg->packageFullName = QStringLiteral("MICROSOFT.MINECRAFTUWP_1.26.1301.0_x64__8wekyb3d8bbwe");
        pkg->installLocation = rootDir.path();
        pkg->version = Version(QStringLiteral("1.26.1301.0"));
        return task != nullptr;
    }
};

}  // namespace

class BedrockLaunchTest : public QObject {
    Q_OBJECT

   private slots:
    void test_isMinecraftExecutable()
    {
        QVERIFY(BedrockLaunch::isMinecraftExecutable("Minecraft.Windows.exe"));
        QVERIFY(BedrockLaunch::isMinecraftExecutable("minecraft.win10.dx11.EXE"));
        QVERIFY(BedrockLaunch::isMinecraftExecutable("C:/Games/Bedrock/Minecraft.Windows.exe"));
        QVERIFY(!BedrockLaunch::isMinecraftExecutable("Minecraft.Windows.exe.bak"));
        QVERIFY(!BedrockLaunch::isMinecraftExecutable("javaw.exe"));
    }

    void test_parseApplicationIdFromManifestXml()
    {
        const QString validXml = QStringLiteral(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n"
            "<Package xmlns=\"http://schemas.microsoft.com/appx/manifest/foundation/windows10\">\n"
            "  <Identity Name=\"Microsoft.MinecraftUWP\" Version=\"1.21.5007.0\" />\n"
            "  <Applications>\n"
            "    <Application Id=\"Helper\" Executable=\"Helper.exe\" />\n"
            "    <Application Id=\"App\" Executable=\"Minecraft.Windows.exe\" />\n"
            "  </Applications>\n"
            "</Package>");

        QString err;
        QCOMPARE(BedrockLaunch::parseApplicationIdFromManifestXml(validXml, &err), QStringLiteral("App"));
        QVERIFY(err.isEmpty());

        const QString invalidIdXml = QStringLiteral(
            "<?xml version=\"1.0\"?>\n"
            "<Package><Applications><Application Id=\"Bad!Id\" Executable=\"Minecraft.Windows.exe\" /></Applications></Package>");
        QCOMPARE(BedrockLaunch::parseApplicationIdFromManifestXml(invalidIdXml, &err), QString());
        QVERIFY(!err.isEmpty());

        QCOMPARE(BedrockLaunch::parseApplicationIdFromManifestXml(QStringLiteral("<Package><"), &err), QString());
        QVERIFY(!err.isEmpty());
    }

    void test_resolveAumidFromManifestDir()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());

        QFile f(QDir(dir.path()).filePath(QStringLiteral("AppxManifest.xml")));
        QVERIFY(f.open(QIODevice::WriteOnly | QIODevice::Text));
        f.write(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n"
            "<Package><Identity Name=\"Microsoft.MinecraftWindowsBeta\" Version=\"1.21.6020.0\" />\n"
            "<Applications><Application Id=\"App\" Executable=\"Minecraft.Windows.exe\" /></Applications></Package>");
        f.close();

        QString err;
        const QString aumid =
            BedrockLaunch::resolveAumid(QStringLiteral("Microsoft.MinecraftWindowsBeta_8wekyb3d8bbwe"), dir.path(), &err);
        QCOMPARE(aumid, QStringLiteral("Microsoft.MinecraftWindowsBeta_8wekyb3d8bbwe!App"));
    }

    void test_launchTaskPipelineAndMissingPackageFailure()
    {
        QTemporaryDir rootDir;
        QVERIFY(rootDir.isValid());

        INISettingsObject globalSettings(QDir(rootDir.path()).filePath(QStringLiteral("global.cfg")));
        registerBaseGlobalSettings(globalSettings);

        auto instSettings = std::make_unique<INISettingsObject>(QDir(rootDir.path()).filePath(QStringLiteral("instance.cfg")));
        BedrockInstance instance(&globalSettings, std::move(instSettings), rootDir.path());
        instance.setPackageFamilyName(QStringLiteral("Microsoft.MinecraftUWP_8wekyb3d8bbwe"));

        auto task = BedrockLaunchTask::create(&instance);
        QVERIFY(task != nullptr);
        QCOMPARE(task->stepCount(), 2);

        BedrockLaunch missingPkgStep(
            task.get(), []() -> QList<BedrockVersionPtr> { return {}; }, [](const QString&, qint64*, QString*) { return true; });
        // Prevent an unqueued test step's finished() signal from starting task->m_steps[0] on an unstarted task.
        QVERIFY(disconnect(&missingPkgStep, &LaunchStep::finished, task.get(), &LaunchTask::onStepFinished));
        missingPkgStep.start();
        QVERIFY(missingPkgStep.isFinished());
        QVERIFY(!missingPkgStep.wasSuccessful());
        QVERIFY(missingPkgStep.failReason().contains(QStringLiteral("not installed")));
        QVERIFY(!task->isFinished());
    }

    void test_activationFailureLogsErrorToConsole()
    {
        TestBedrockEnv env;
        QVERIFY(env.init());

        BedrockLaunch step(
            env.task.get(), [pkg = env.pkg]() -> QList<BedrockVersionPtr> { return { pkg }; },
            [](const QString& aumid, qint64*, QString* errOut) {
                if (errOut)
                    *errOut = QStringLiteral("ActivateApplication(%1) failed: HRESULT 0x80070002").arg(aumid);
                return false;
            });
        QVERIFY(disconnect(&step, &LaunchStep::finished, env.task.get(), &LaunchTask::onStepFinished));

        QList<QPair<QString, MessageLevel>> logs;
        connect(&step, &LaunchStep::logLine, &step, [&logs](const QString& line, MessageLevel level) { logs.append({ line, level }); });

        step.start();
        QVERIFY(step.isFinished());
        QVERIFY(!step.wasSuccessful());

        bool hasErrorLog = false;
        for (const auto& entry : logs) {
            if (entry.second == MessageLevel::Error && entry.first.contains(QStringLiteral("0x80070002"))) {
                hasErrorLog = true;
                break;
            }
        }
        QVERIFY(hasErrorLog);
    }

    void test_activationSuccessLogsPid()
    {
        TestBedrockEnv env;
        QVERIFY(env.init());

        BedrockLaunch step(
            env.task.get(), [pkg = env.pkg]() -> QList<BedrockVersionPtr> { return { pkg }; },
            [](const QString&, qint64* pidOut, QString*) {
                if (pidOut)
                    *pidOut = 4242;
                return true;
            });
        QVERIFY(disconnect(&step, &LaunchStep::finished, env.task.get(), &LaunchTask::onStepFinished));

        QList<QPair<QString, MessageLevel>> logs;
        connect(&step, &LaunchStep::logLine, &step, [&logs](const QString& line, MessageLevel level) { logs.append({ line, level }); });

        step.start();
        QVERIFY(step.isFinished());
        QVERIFY(step.wasSuccessful());
        QCOMPARE(env.task->pid(), 4242);
        QVERIFY(env.instance->isRunning());
        QVERIFY(env.instance->lastLaunch() > 0);

        bool hasPidLog = false;
        for (const auto& entry : logs) {
            if (entry.second == MessageLevel::Launcher && entry.first.contains(QStringLiteral("PID: 4242"))) {
                hasPidLog = true;
                break;
            }
        }
        QVERIFY(hasPidLog);
    }

    void test_processWatchPollsWithoutInstallLocationAndLogsTimeout()
    {
        TestBedrockEnv env;
        QVERIFY(env.init(false));

        env.task->setPid(-1);
        env.task->setInstallLocation(QString());

        BedrockProcessWatch watch(env.task.get(), 40);
        QVERIFY(disconnect(&watch, &LaunchStep::finished, env.task.get(), &LaunchTask::onStepFinished));

        QList<QPair<QString, MessageLevel>> logs;
        connect(&watch, &LaunchStep::logLine, &watch, [&logs](const QString& line, MessageLevel level) { logs.append({ line, level }); });

        watch.start();
#ifdef Q_OS_WIN
        // Must enter polling mode rather than failing synchronously when installLocation is empty and pid <= 0.
        QVERIFY(watch.isRunning());
        QVERIFY(!watch.isFinished());
        QTRY_VERIFY_WITH_TIMEOUT(watch.isFinished(), 3000);
#endif
        QVERIFY(watch.isFinished());
        QVERIFY(!watch.wasSuccessful());

        bool hasErrorLog = false;
        for (const auto& entry : logs) {
            if (entry.second == MessageLevel::Error && !entry.first.trimmed().isEmpty()) {
                hasErrorLog = true;
                break;
            }
        }
        QVERIFY(hasErrorLog);
    }

    void test_launchSkipsGhostAndRunsDirectGdkExecutable()
    {
        TestBedrockEnv env;
        QVERIFY(env.init(false));

        QFile exeFile(QDir(env.rootDir.path()).filePath(QStringLiteral("Minecraft.Windows.exe")));
        QVERIFY(exeFile.open(QIODevice::WriteOnly));
        exeFile.write("exe");
        exeFile.close();

        QFile cfgFile(QDir(env.rootDir.path()).filePath(QStringLiteral("MicrosoftGame.Config")));
        QVERIFY(cfgFile.open(QIODevice::WriteOnly | QIODevice::Text));
        cfgFile.write("<Game configVersion=\"1\"><Identity Name=\"MICROSOFT.MINECRAFTUWP\" Version=\"1.26.1301.0\" /></Game>");
        cfgFile.close();

        const QString ghostPath = env.rootDir.filePath(QStringLiteral("ghost-missing-subdir"));

        auto ghostPkg = std::make_shared<BedrockVersion>();
        ghostPkg->packageFamilyName = QStringLiteral("MICROSOFT.MINECRAFTUWP_8wekyb3d8bbwe");
        ghostPkg->installLocation = ghostPath;
        ghostPkg->version = Version(QStringLiteral("1.99.0.0"));
        ghostPkg->isRegistered = true;
        ghostPkg->isUWP = true;

        auto gdkPkg = std::make_shared<BedrockVersion>();
        gdkPkg->packageFamilyName = QStringLiteral("Microsoft.MinecraftUWP_8wekyb3d8bbwe");
        gdkPkg->installLocation = env.rootDir.path();
        gdkPkg->version = Version(QStringLiteral("1.26.1301.0"));
        gdkPkg->isGDK = true;
        gdkPkg->isUWP = false;
        gdkPkg->isRegistered = false;

        bool comCalled = false;
        bool directCalled = false;
        QString launchedExe;
        QString launchedDir;

        BedrockLaunch step(
            env.task.get(), [ghostPkg, gdkPkg]() -> QList<BedrockVersionPtr> { return { ghostPkg, gdkPkg }; },
            [&comCalled](const QString&, qint64*, QString*) {
                comCalled = true;
                return false;
            },
            [&directCalled, &launchedExe, &launchedDir](const QString& exe, const QString& workDir, qint64* pidOut, QString*) {
                directCalled = true;
                launchedExe = exe;
                launchedDir = workDir;
                if (pidOut)
                    *pidOut = 7777;
                return true;
            });
        QVERIFY(disconnect(&step, &LaunchStep::finished, env.task.get(), &LaunchTask::onStepFinished));

        step.start();
        QVERIFY(step.isFinished());
        QVERIFY2(step.wasSuccessful(), qPrintable(step.failReason()));
        QVERIFY(!comCalled);
        QVERIFY(directCalled);
        QVERIFY(BedrockLaunch::isMinecraftExecutable(launchedExe));
        QCOMPARE(QDir::cleanPath(launchedDir), QDir::cleanPath(env.rootDir.path()));
        QCOMPARE(env.task->pid(), 7777);
    }
};

QTEST_GUILESS_MAIN(BedrockLaunchTest)

#include "BedrockLaunch_test.moc"
