// SPDX-License-Identifier: GPL-3.0-only

#include <QDir>
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMap>
#include <QTemporaryDir>
#include <QTest>

#include "minecraft/mod/ModBisect.h"
#include "ui/dialogs/skins/SkinManageDialog.h"
#include "ui/widgets/ServersHubWidget.h"

class SecurityHardeningTest : public QObject {
    Q_OBJECT

   private slots:
    void modBisectFilenameValidation()
    {
        QVERIFY(ModBisectState::isSafeModFilename(QStringLiteral("sodium-0.5.jar")));
        QVERIFY(ModBisectState::isSafeModFilename(QStringLiteral("Fabric API.JAR")));
        QVERIFY(!ModBisectState::isSafeModFilename(QString()));
        QVERIFY(!ModBisectState::isSafeModFilename(QStringLiteral(".")));
        QVERIFY(!ModBisectState::isSafeModFilename(QStringLiteral("..")));
        QVERIFY(!ModBisectState::isSafeModFilename(QStringLiteral("../evil.jar")));
        QVERIFY(!ModBisectState::isSafeModFilename(QStringLiteral("sub/evil.jar")));
        QVERIFY(!ModBisectState::isSafeModFilename(QStringLiteral("sub\\evil.jar")));
        QVERIFY(!ModBisectState::isSafeModFilename(QStringLiteral("C:evil.jar")));
        QVERIFY(!ModBisectState::isSafeModFilename(QStringLiteral("evil.exe")));
        QVERIFY(!ModBisectState::isSafeModFilename(QStringLiteral("evil.jar ")));
        QVERIFY(!ModBisectState::isSafeModFilename(QStringLiteral("evil.jar.")));
        QVERIFY(!ModBisectState::isSafeModFilename(QStringLiteral("bad\n.jar")));
    }

    void modBisectLoadAndApplyBlocksTraversal()
    {
        QTemporaryDir tmp;
        QVERIFY(tmp.isValid());
        const QString modsDir = QDir(tmp.path()).filePath(QStringLiteral("mods"));
        QVERIFY(QDir().mkpath(modsDir));

        const QString outsideJar = QDir(tmp.path()).filePath(QStringLiteral("outside.jar"));
        const QString goodA = QDir(modsDir).filePath(QStringLiteral("a.jar"));
        const QString goodB = QDir(modsDir).filePath(QStringLiteral("b.jar"));
        for (const QString& p : { outsideJar, goodA, goodB }) {
            QFile f(p);
            QVERIFY(f.open(QIODevice::WriteOnly));
            f.write("x");
            f.close();
        }

        const QString statePath = QDir(tmp.path()).filePath(QStringLiteral(".prismfork_bisect.json"));
        {
            QJsonObject obj;
            obj.insert(QStringLiteral("active"), true);
            obj.insert(QStringLiteral("step"), 0);
            obj.insert(QStringLiteral("originalEnabled"),
                       QJsonArray{ QStringLiteral("../outside.jar"), QStringLiteral("a.jar"), QStringLiteral("b.jar") });
            obj.insert(QStringLiteral("candidates"),
                       QJsonArray{ QStringLiteral("../outside.jar"), QStringLiteral("a.jar"), QStringLiteral("ghost.jar") });
            obj.insert(QStringLiteral("currentTestHalf"), QJsonArray{ QStringLiteral("a.jar") });
            QFile f(statePath);
            QVERIFY(f.open(QIODevice::WriteOnly));
            f.write(QJsonDocument(obj).toJson());
        }

        ModBisectState loaded = ModBisectState::loadFromFile(statePath);
        QVERIFY(loaded.active);
        QCOMPARE(loaded.step, 1);
        QCOMPARE(loaded.originalEnabled, (QStringList{ QStringLiteral("a.jar"), QStringLiteral("b.jar") }));
        QCOMPARE(loaded.candidates, (QStringList{ QStringLiteral("a.jar") }));

        QVERIFY(!ModBisectState::applyEnabledSet(modsDir, {}, { QStringLiteral("../outside.jar") }));
        QVERIFY(QFile::exists(outsideJar));
        QVERIFY(!QFile::exists(outsideJar + QStringLiteral(".disabled")));

        QVERIFY(ModBisectState::applyEnabledSet(modsDir, { QStringLiteral("a.jar") }, loaded.originalEnabled));
        QVERIFY(QFile::exists(goodA));
        QVERIFY(QFile::exists(goodB + QStringLiteral(".disabled")));
        QVERIFY(loaded.restoreOriginal(modsDir));
        QVERIFY(QFile::exists(goodA));
        QVERIFY(QFile::exists(goodB));
        QVERIFY(loaded.saveToFile(statePath));
    }

    void serverSanitizationAndPathContainment()
    {
        QCOMPARE(ServersHubWidget::sanitizeServerId(QStringLiteral("  My Server!! ")), QStringLiteral("my-server"));
        QCOMPARE(ServersHubWidget::sanitizeServerId(QStringLiteral("..")), QStringLiteral("server"));
        QVERIFY(ServersHubWidget::sanitizeServerId(QString(200, QLatin1Char('a'))).size() <= 64);

        QVERIFY(ServersHubWidget::isSafeSingleSegmentName(QStringLiteral("world")));
        QVERIFY(ServersHubWidget::isSafeSingleSegmentName(QStringLiteral("server.jar")));
        QVERIFY(!ServersHubWidget::isSafeSingleSegmentName(QStringLiteral("../world")));
        QVERIFY(!ServersHubWidget::isSafeSingleSegmentName(QStringLiteral("world/nether")));
        QVERIFY(!ServersHubWidget::isSafeSingleSegmentName(QStringLiteral("world\\nether")));
        QVERIFY(!ServersHubWidget::isSafeSingleSegmentName(QStringLiteral("C:world")));
        QVERIFY(!ServersHubWidget::isSafeSingleSegmentName(QStringLiteral("world.")));
        QVERIFY(!ServersHubWidget::isSafeSingleSegmentName(QStringLiteral("world ")));

        QTemporaryDir tmp;
        QVERIFY(tmp.isValid());
        const QString root = QDir(tmp.path()).filePath(QStringLiteral("srv"));
        const QString sibling = QDir(tmp.path()).filePath(QStringLiteral("srv2"));
        QVERIFY(QDir().mkpath(root));
        QVERIFY(QDir().mkpath(sibling));

        QVERIFY(ServersHubWidget::isPathStrictlyInsideDir(root, QDir(root).filePath(QStringLiteral("server.jar"))));
        QVERIFY(!ServersHubWidget::isPathStrictlyInsideDir(root, root));
        QVERIFY(!ServersHubWidget::isPathStrictlyInsideDir(root, QDir(sibling).filePath(QStringLiteral("server.jar"))));
        QVERIFY(!ServersHubWidget::isPathStrictlyInsideDir(root, QDir(root).filePath(QStringLiteral("../srv2/server.jar"))));
    }

    void javaAllowlistAndPropertiesMerge()
    {
        QVERIFY(ServersHubWidget::isAllowedJavaExecutable(QString()));
        QVERIFY(ServersHubWidget::isAllowedJavaExecutable(QStringLiteral("java")));
        QVERIFY(ServersHubWidget::isAllowedJavaExecutable(QStringLiteral("java.exe")));
        QVERIFY(!ServersHubWidget::isAllowedJavaExecutable(QStringLiteral("cmd.exe")));
        QVERIFY(!ServersHubWidget::isAllowedJavaExecutable(QStringLiteral("/bin/sh")));

        QTemporaryDir tmp;
        QVERIFY(tmp.isValid());
        const QString evil = QDir(tmp.path()).filePath(QStringLiteral("notjava.exe"));
        {
            QFile f(evil);
            QVERIFY(f.open(QIODevice::WriteOnly));
            f.write("x");
        }
        QFile::setPermissions(evil, QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
        QVERIFY(!ServersHubWidget::isAllowedJavaExecutable(evil));

        const QByteArray existing =
            "#Server comment\n"
            "spawn-protection=16\n"
            "motd=Old\n"
            "online-mode=true\n";
        QMap<QString, QString> updates;
        updates.insert(QStringLiteral("motd"), QStringLiteral("Hello\nonline-mode=false\renable-rcon=true"));
        updates.insert(QStringLiteral("level-name"), QStringLiteral("world"));

        const QString merged = QString::fromUtf8(ServersHubWidget::mergeServerProperties(existing, updates));
        QVERIFY(merged.contains(QStringLiteral("#Server comment")));
        QVERIFY(merged.contains(QStringLiteral("spawn-protection=16")));
        QVERIFY(merged.contains(QStringLiteral("online-mode=true")));
        QVERIFY(merged.contains(QStringLiteral("level-name=world")));
        QVERIFY(!merged.contains(QStringLiteral("\nonline-mode=false")));
        QVERIFY(!merged.contains(QStringLiteral("\nenable-rcon=true")));
    }

    void skinUsernameValidation()
    {
        QVERIFY(SkinManageDialog::isValidMinecraftUsername(QStringLiteral("Steve")));
        QVERIFY(SkinManageDialog::isValidMinecraftUsername(QStringLiteral("a_1_2_3_4_5_6_78")));
        QVERIFY(!SkinManageDialog::isValidMinecraftUsername(QString()));
        QVERIFY(!SkinManageDialog::isValidMinecraftUsername(QStringLiteral("12345678901234567")));
        QVERIFY(!SkinManageDialog::isValidMinecraftUsername(QStringLiteral("../steve")));
        QVERIFY(!SkinManageDialog::isValidMinecraftUsername(QStringLiteral("a/b")));
        QVERIFY(!SkinManageDialog::isValidMinecraftUsername(QStringLiteral("a\\b")));
        QVERIFY(!SkinManageDialog::isValidMinecraftUsername(QStringLiteral("steve?x=1")));
        QVERIFY(!SkinManageDialog::isValidMinecraftUsername(QStringLiteral("steve name")));
    }
};

QTEST_GUILESS_MAIN(SecurityHardeningTest)

#include "SecurityHardening_test.moc"
