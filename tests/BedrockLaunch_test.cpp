// SPDX-License-Identifier: GPL-3.0-only

#include <QDir>
#include <QFile>
#include <QTemporaryDir>
#include <QTest>
#include <memory>

#include <bedrock/BedrockInstance.h>
#include <bedrock/BedrockLaunch.h>
#include <bedrock/BedrockLaunchTask.h>
#include <settings/INISettingsObject.h>

namespace {

void registerBaseGlobalSettings(INISettingsObject& global)
{
    global.registerSetting("ShowGameTime", true);
    global.registerSetting("RecordGameTime", true);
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
};

QTEST_GUILESS_MAIN(BedrockLaunchTest)

#include "BedrockLaunch_test.moc"
