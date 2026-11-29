// SPDX-License-Identifier: GPL-3.0-only

#include <QDir>
#include <QFile>
#include <QTemporaryDir>
#include <QTest>

#include <InstanceList.h>
#include <bedrock/BedrockInstance.h>
#include <bedrock/BedrockInstanceCreationTask.h>
#include <bedrock/BedrockVersionList.h>
#include <minecraft/MinecraftInstance.h>
#include <settings/INISettingsObject.h>
#include <ui/instanceview/InstanceProxyModel.h>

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

bool writeTextFile(const QString& path, const QByteArray& content)
{
    QFile file(path);
    if (!file.open(QIODevice::WriteOnly | QIODevice::Truncate))
        return false;
    return file.write(content) == content.size();
}

}  // namespace

class BedrockIntegrationTest : public QObject {
    Q_OBJECT

   private slots:
    void test_creationTaskValidationRejectsEmptyInputs()
    {
        QTemporaryDir rootDir;
        QVERIFY(rootDir.isValid());

        INISettingsObject globalSettings(QDir(rootDir.path()).filePath(QStringLiteral("global.cfg")));
        registerBaseGlobalSettings(globalSettings);

        BedrockInstanceCreationTask emptyStaging(BedrockVersionList::releaseFamilyName(), true, false);
        emptyStaging.setParentSettings(&globalSettings);
        emptyStaging.setName(QStringLiteral("Empty Staging"));
        emptyStaging.start();
        QVERIFY(emptyStaging.isFinished());
        QVERIFY(!emptyStaging.wasSuccessful());

        BedrockInstanceCreationTask emptyFamily(QStringLiteral("   "), true, false);
        emptyFamily.setParentSettings(&globalSettings);
        emptyFamily.setStagingPath(QDir(rootDir.path()).filePath(QStringLiteral("staged")));
        emptyFamily.setName(QStringLiteral("Empty Family"));
        emptyFamily.start();
        QVERIFY(emptyFamily.isFinished());
        QVERIFY(!emptyFamily.wasSuccessful());
    }

    void test_creationTaskInstanceReloadAndProxyEditionFilter()
    {
        QTemporaryDir rootDir;
        QVERIFY(rootDir.isValid());

        INISettingsObject globalSettings(QDir(rootDir.path()).filePath(QStringLiteral("global.cfg")));
        registerBaseGlobalSettings(globalSettings);

        const QString instancesDir = QDir(rootDir.path()).filePath(QStringLiteral("instances"));
        QVERIFY(QDir().mkpath(instancesDir));

        const QString bedrockDir = QDir(instancesDir).filePath(QStringLiteral("bedrock-preview"));
        const QString customInstallPath = QStringLiteral("C:/Games/BedrockPreview");
        BedrockInstanceCreationTask creationTask(BedrockVersionList::previewFamilyName(), true, false, customInstallPath);
        creationTask.setParentSettings(&globalSettings);
        creationTask.setStagingPath(bedrockDir);
        creationTask.setName(QStringLiteral("Bedrock Preview"));
        creationTask.setIcon(QStringLiteral("bedrock"));
        creationTask.start();
        QVERIFY(creationTask.isFinished());
        QVERIFY2(creationTask.wasSuccessful(), qPrintable(creationTask.failReason()));

        const QString javaDir = QDir(instancesDir).filePath(QStringLiteral("java-inst"));
        QVERIFY(QDir().mkpath(javaDir));
        QVERIFY(writeTextFile(QDir(javaDir).filePath(QStringLiteral("instance.cfg")), "InstanceType=OneSix\nname=Java Test\n"));

        InstanceList list(&globalSettings, instancesDir);
        QCOMPARE(list.loadList(), InstanceList::NoError);
        QCOMPARE(list.count(), 2);

        auto* loadedBedrock = dynamic_cast<BedrockInstance*>(list.getInstanceById(QStringLiteral("bedrock-preview")));
        QVERIFY(loadedBedrock != nullptr);
        QCOMPARE(loadedBedrock->name(), QStringLiteral("Bedrock Preview"));
        QCOMPARE(loadedBedrock->packageFamilyName(), BedrockVersionList::previewFamilyName());
        QCOMPARE(loadedBedrock->installPath(), customInstallPath);
        QVERIFY(loadedBedrock->isUWP());
        QVERIFY(!loadedBedrock->isGDK());
        QVERIFY(loadedBedrock->canEdit());

        auto* loadedJava = dynamic_cast<MinecraftInstance*>(list.getInstanceById(QStringLiteral("java-inst")));
        QVERIFY(loadedJava != nullptr);

        InstanceProxyModel proxy;
        proxy.setSourceModel(&list);

        QCOMPARE(proxy.editionFilter(), InstanceProxyModel::EditionFilter::All);
        QCOMPARE(proxy.rowCount(), 2);

        proxy.setEditionFilter(InstanceProxyModel::EditionFilter::Java);
        QCOMPARE(proxy.rowCount(), 1);
        auto* javaFiltered = static_cast<BaseInstance*>(proxy.index(0, 0).data(InstanceList::InstancePointerRole).value<void*>());
        QVERIFY(dynamic_cast<MinecraftInstance*>(javaFiltered) != nullptr);
        QVERIFY(dynamic_cast<BedrockInstance*>(javaFiltered) == nullptr);

        proxy.setEditionFilter(InstanceProxyModel::EditionFilter::Bedrock);
        QCOMPARE(proxy.rowCount(), 1);
        auto* bedrockFiltered = static_cast<BaseInstance*>(proxy.index(0, 0).data(InstanceList::InstancePointerRole).value<void*>());
        QVERIFY(dynamic_cast<BedrockInstance*>(bedrockFiltered) != nullptr);
        QVERIFY(dynamic_cast<MinecraftInstance*>(bedrockFiltered) == nullptr);

        proxy.setEditionFilter(InstanceProxyModel::EditionFilter::All);
        QCOMPARE(proxy.rowCount(), 2);
    }
};

QTEST_GUILESS_MAIN(BedrockIntegrationTest)

#include "BedrockIntegration_test.moc"
