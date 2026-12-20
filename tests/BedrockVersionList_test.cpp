// SPDX-License-Identifier: GPL-3.0-only

#include <QDir>
#include <QEventLoop>
#include <QFile>
#include <QTemporaryDir>
#include <QTest>
#include <QTimer>

#include <bedrock/BedrockVersionList.h>

namespace {

BedrockVersionPtr makePkg(const QString& family, const QString& fullName, const QString& ver, const QString& path, bool devMode = false)
{
    auto pkg = std::make_shared<BedrockVersion>();
    pkg->packageFamilyName = family;
    pkg->packageFullName = fullName;
    pkg->version = Version(ver);
    pkg->installLocation = path;
    pkg->isDevelopmentMode = devMode;
    pkg->channel = BedrockVersionList::channelForFamily(family);
    return pkg;
}

bool runLoadTask(BedrockVersionList& list, int timeoutMs = 4000, bool forceReload = true)
{
    auto task = list.getLoadTask(forceReload);
    if (!task)
        return false;

    QEventLoop loop;
    bool finished = false;
    QObject::connect(task.get(), &Task::finished, &loop, [&] {
        finished = true;
        loop.quit();
    });

    QTimer timer;
    timer.setSingleShot(true);
    QObject::connect(&timer, &QTimer::timeout, &loop, &QEventLoop::quit);
    timer.start(timeoutMs);

    if (!task->isRunning())
        task->start();

    if (!finished)
        loop.exec();

    return finished && task->wasSuccessful();
}

}  // namespace

class BedrockVersionListTest : public QObject {
    Q_OBJECT

   private slots:
    void test_isSupportedPackageFamily()
    {
        QVERIFY(BedrockVersionList::isSupportedPackageFamily("Microsoft.MinecraftUWP_8wekyb3d8bbwe"));
        QVERIFY(BedrockVersionList::isSupportedPackageFamily("microsoft.minecraftuwp_8wekyb3d8bbwe"));
        QVERIFY(BedrockVersionList::isSupportedPackageFamily("Microsoft.MinecraftWindowsBeta_8wekyb3d8bbwe"));
        QVERIFY(BedrockVersionList::isSupportedPackageFamily("Microsoft.MinecraftWindowsStore_8wekyb3d8bbwe"));
        QVERIFY(!BedrockVersionList::isSupportedPackageFamily("Microsoft.MinecraftEducationEdition_8wekyb3d8bbwe"));
        QVERIFY(!BedrockVersionList::isSupportedPackageFamily("Microsoft.WindowsCalculator_8wekyb3d8bbwe"));
    }

    void test_filtersAndSortsInstalledPackages()
    {
        auto scanner = []() -> QList<BedrockVersionPtr> {
            return {
                makePkg("Microsoft.WindowsCalculator_8wekyb3d8bbwe", "Microsoft.WindowsCalculator_11.0.0.0_x64__8wekyb3d8bbwe",
                        "11.0.0.0", "C:/WindowsApps/Calc"),
                makePkg("Microsoft.MinecraftUWP_8wekyb3d8bbwe", "Microsoft.MinecraftUWP_1.21.5007.0_x64__8wekyb3d8bbwe",
                        "1.21.5007.0", "C:/WindowsApps/MC_1_21_50"),
                makePkg("Microsoft.MinecraftWindowsBeta_8wekyb3d8bbwe", "Microsoft.MinecraftWindowsBeta_1.21.6020.0_x64__8wekyb3d8bbwe",
                        "1.21.6020.0", "D:/Games/MCPreview", true),
                makePkg("Microsoft.MinecraftWindowsStore_8wekyb3d8bbwe", "Microsoft.MinecraftWindowsStore_1.21.5100.0_x64__8wekyb3d8bbwe",
                        "1.21.5100.0", "D:/Games/MCStore"),
            };
        };

        BedrockVersionList list(nullptr, scanner);
        QVERIFY(!list.isLoaded());
        QVERIFY(runLoadTask(list));
        QVERIFY(list.isLoaded());
        QCOMPARE(list.count(), 3);

        // Sorted newest version first
        QCOMPARE(list.at(0)->name(), QStringLiteral("1.21.6020.0"));
        QCOMPARE(list.at(1)->name(), QStringLiteral("1.21.5100.0"));
        QCOMPARE(list.at(2)->name(), QStringLiteral("1.21.5007.0"));

        const QModelIndex firstIdx = list.index(0, 0);
        QCOMPARE(list.data(firstIdx, BaseVersionList::VersionRole).toString(), QStringLiteral("1.21.6020.0"));
        QCOMPARE(list.data(firstIdx, BaseVersionList::PathRole).toString(), QStringLiteral("D:/Games/MCPreview"));
        QCOMPARE(list.data(firstIdx, BaseVersionList::BranchRole).toString(), QStringLiteral("Microsoft.MinecraftWindowsBeta_8wekyb3d8bbwe"));
        QCOMPARE(list.data(firstIdx, BaseVersionList::TypeRole).toString(), QStringLiteral("Preview"));

        auto found = list.findVersion(QStringLiteral("Microsoft.MinecraftUWP_1.21.5007.0_x64__8wekyb3d8bbwe"));
        QVERIFY(found != nullptr);
        QCOMPARE(found->typeString(), QStringLiteral("Release"));
    }

    void test_emptyHostReturnsZeroVersions()
    {
        BedrockVersionList list(nullptr, []() -> QList<BedrockVersionPtr> { return {}; });
        QVERIFY(runLoadTask(list));
        QVERIFY(list.isLoaded());
        QCOMPARE(list.count(), 0);
        QVERIFY(list.getRecommended() == nullptr);
    }

    void test_realPackageManagerScanCompletesSafely()
    {
        BedrockVersionList list;
        QVERIFY(runLoadTask(list));
        QVERIFY(list.isLoaded());
        for (int i = 0; i < list.count(); ++i) {
            auto pkg = std::dynamic_pointer_cast<BedrockVersion>(list.at(i));
            QVERIFY(pkg != nullptr);
            QVERIFY(BedrockVersionList::isSupportedPackageFamily(pkg->packageFamilyName));
        }
    }

    void test_inspectInstallDirectoryDetectsGdkAndUwpAndRejectsMissingExe()
    {
        auto writeFile = [](const QString& path, const QByteArray& content) {
            QFile f(path);
            if (!f.open(QIODevice::WriteOnly | QIODevice::Truncate))
                return false;
            return f.write(content) == content.size();
        };

        // GDK folder containing both MicrosoftGame.Config and appxmanifest.xml (MicrosoftGame.Config must win)
        QTemporaryDir gdkDir;
        QVERIFY(gdkDir.isValid());
        QVERIFY(writeFile(QDir(gdkDir.path()).filePath(QStringLiteral("Minecraft.Windows.exe")), "exe"));
        QVERIFY(writeFile(QDir(gdkDir.path()).filePath(QStringLiteral("MicrosoftGame.Config")),
                          "<Game configVersion=\"1\"><Identity Name=\"MICROSOFT.MINECRAFTUWP\" Version=\"1.26.1301.0\" /></Game>"));
        QVERIFY(writeFile(QDir(gdkDir.path()).filePath(QStringLiteral("appxmanifest.xml")),
                          "<Package><Identity Name=\"Microsoft.MinecraftUWP\" Version=\"1.26.1301.0\" /></Package>"));

        auto gdk = BedrockVersionList::inspectInstallDirectory(gdkDir.path());
        QVERIFY(gdk != nullptr);
        QVERIFY(gdk->isGDK);
        QVERIFY(!gdk->isUWP);
        QVERIFY(!gdk->isRegistered);
        QCOMPARE(gdk->version.toString(), QStringLiteral("1.26.1301.0"));
        QCOMPARE(gdk->channel, QStringLiteral("Release"));
        QCOMPARE(gdk->packageFamilyName.toLower(), BedrockVersionList::releaseFamilyName().toLower());

        // UWP preview folder
        QTemporaryDir uwpDir;
        QVERIFY(uwpDir.isValid());
        QVERIFY(writeFile(QDir(uwpDir.path()).filePath(QStringLiteral("Minecraft.Windows.exe")), "exe"));
        QVERIFY(writeFile(QDir(uwpDir.path()).filePath(QStringLiteral("AppxManifest.xml")),
                          "<Package><Identity Name=\"Microsoft.MinecraftWindowsBeta\" Version=\"1.26.2001.0\" /></Package>"));

        auto uwp = BedrockVersionList::inspectInstallDirectory(uwpDir.path());
        QVERIFY(uwp != nullptr);
        QVERIFY(uwp->isUWP);
        QVERIFY(!uwp->isGDK);
        QCOMPARE(uwp->channel, QStringLiteral("Preview"));
        QCOMPARE(uwp->packageFamilyName.toLower(), BedrockVersionList::previewFamilyName().toLower());

        // Folder without executable must be rejected
        QTemporaryDir incompleteDir;
        QVERIFY(incompleteDir.isValid());
        QVERIFY(writeFile(QDir(incompleteDir.path()).filePath(QStringLiteral("MicrosoftGame.Config")),
                          "<Game configVersion=\"1\"><Identity Name=\"MICROSOFT.MINECRAFTUWP\" Version=\"1.26.1301.0\" /></Game>"));
        QVERIFY(BedrockVersionList::inspectInstallDirectory(incompleteDir.path()) == nullptr);
        QVERIFY(BedrockVersionList::inspectInstallDirectory(QDir(incompleteDir.path()).filePath(QStringLiteral("does-not-exist"))) == nullptr);
    }

    void test_selectBestPackageSkipsGhostAndPrefersValid()
    {
        QTemporaryDir validDir;
        QVERIFY(validDir.isValid());
        const QString ghostPath = validDir.filePath(QStringLiteral("ghost-missing-subdir"));
        QFile exeFile(QDir(validDir.path()).filePath(QStringLiteral("Minecraft.Windows.exe")));
        QVERIFY(exeFile.open(QIODevice::WriteOnly));
        exeFile.write("exe");
        exeFile.close();

        auto ghost = makePkg(QStringLiteral("MICROSOFT.MINECRAFTUWP_8wekyb3d8bbwe"),
                             QStringLiteral("MICROSOFT.MINECRAFTUWP_1.99.0.0_x64__8wekyb3d8bbwe"), QStringLiteral("1.99.0.0"), ghostPath, true);
        ghost->isRegistered = true;
        ghost->isUWP = true;

        auto valid = makePkg(QStringLiteral("Microsoft.MinecraftUWP_8wekyb3d8bbwe"),
                             QString(), QStringLiteral("1.26.1301.0"), validDir.path(), false);
        valid->isGDK = true;

        QList<BedrockVersionPtr> onlyGhost{ ghost };
        QVERIFY(BedrockVersionList::selectBestPackage(onlyGhost, QStringLiteral("Microsoft.MinecraftUWP_8wekyb3d8bbwe")) == nullptr);

        QList<BedrockVersionPtr> mixed{ ghost, valid };
        auto picked = BedrockVersionList::selectBestPackage(mixed, QStringLiteral("MICROSOFT.MINECRAFTUWP_8wekyb3d8bbwe"), QString(), false, true);
        QVERIFY(picked == valid);
    }

    void test_parseGdkAndEmbeddedUwpCatalogs()
    {
        const QByteArray sampleGdk =
            "{"
            "\"file_version\":1,"
            "\"releaseVersions\":["
            "  {\"version\":\"Release 1.26.13.01\",\"urls\":[\"http://assets1.xboxlive.cn/test.msixvc\",\"https://assets1.xboxlive.com/test.msixvc\"],\"md5\":\"deadbeef\",\"timestamp\":1700},"
            "  {\"version\":\"Release 1.26.0.0\",\"urls\":[\"ftp://invalid.example/bad.msixvc\"]}"
            "],"
            "\"previewVersions\":["
            "  {\"version\":\"Preview 1.26.20.20\",\"urls\":[\"https://assets1.xboxlive.com/preview.msixvc\"]}"
            "]"
            "}";
        const auto gdk = BedrockVersionList::parseGdkCatalogJson(sampleGdk);
        QCOMPARE(gdk.size(), 2);
        QCOMPARE(gdk[0]->version.toString(), QStringLiteral("1.26.13.01"));
        QCOMPARE(gdk[0]->channel, QStringLiteral("Release"));
        QCOMPARE(gdk[0]->packageFamilyName, BedrockVersionList::releaseFamilyName());
        QVERIFY(gdk[0]->isGDK);
        QVERIFY(!gdk[0]->isInstalled);
        QCOMPARE(gdk[0]->downloadUrls.size(), 1);
        QCOMPARE(gdk[0]->downloadUrls.first(), QStringLiteral("https://assets1.xboxlive.com/test.msixvc"));
        QCOMPARE(gdk[0]->md5, QStringLiteral("deadbeef"));
        QVERIFY(BedrockVersionList::canonicalVersionKey(QStringLiteral("1.21.100.0"), QStringLiteral("Release"))
                != BedrockVersionList::canonicalVersionKey(QStringLiteral("1.21.1.0"), QStringLiteral("Release")));
        QCOMPARE(gdk[1]->version.toString(), QStringLiteral("1.26.20.20"));
        QCOMPARE(gdk[1]->channel, QStringLiteral("Preview"));
        QCOMPARE(gdk[1]->packageFamilyName, BedrockVersionList::previewFamilyName());

        const auto uwp = BedrockVersionList::loadEmbeddedUwpCatalog();
        QVERIFY(uwp.size() > 100);
        bool sawRelease = false;
        bool sawPreview = false;
        bool sawBetaWithRetailFamily = false;
        for (const auto& entry : uwp) {
            QVERIFY(entry->isUWP);
            QVERIFY(!entry->updateId.isEmpty());
            if (entry->channel == QLatin1String("Release"))
                sawRelease = true;
            else if (entry->channel == QLatin1String("Preview")) {
                QCOMPARE(entry->packageFamilyName, BedrockVersionList::previewFamilyName());
                sawPreview = true;
            } else if (entry->channel == QLatin1String("Beta")) {
                QCOMPARE(entry->packageFamilyName, BedrockVersionList::releaseFamilyName());
                sawBetaWithRetailFamily = true;
            }
        }
        QVERIFY(sawRelease);
        QVERIFY(sawPreview);
        QVERIFY(sawBetaWithRetailFamily);
    }

    void test_mergeInstalledAndOnlineCatalogAndRoles()
    {
        auto installedGdk = std::make_shared<BedrockVersion>();
        installedGdk->packageFamilyName = QStringLiteral("MICROSOFT.MINECRAFTUWP_8wekyb3d8bbwe");
        installedGdk->channel = QStringLiteral("Release");
        installedGdk->version = Version(QStringLiteral("1.26.1301.0"));
        installedGdk->installLocation = QStringLiteral("C:/XboxGames/Minecraft/Content");
        installedGdk->isGDK = true;
        installedGdk->isInstalled = true;

        auto onlineGdkInstalled = std::make_shared<BedrockVersion>();
        onlineGdkInstalled->packageFamilyName = BedrockVersionList::releaseFamilyName();
        onlineGdkInstalled->channel = QStringLiteral("Release");
        onlineGdkInstalled->version = Version(QStringLiteral("1.26.13.01"));
        onlineGdkInstalled->downloadUrls = { QStringLiteral("https://example.invalid/rel.msixvc") };
        onlineGdkInstalled->isGDK = true;

        auto onlinePreview = std::make_shared<BedrockVersion>();
        onlinePreview->packageFamilyName = BedrockVersionList::previewFamilyName();
        onlinePreview->channel = QStringLiteral("Preview");
        onlinePreview->version = Version(QStringLiteral("1.26.20.20"));
        onlinePreview->downloadUrls = { QStringLiteral("https://example.invalid/prev.msixvc") };
        onlinePreview->isGDK = true;

        BedrockVersionList list(nullptr, [installedGdk]() { return QList<BedrockVersionPtr>{ installedGdk }; });
        list.setIncludeOnlineCatalog(
            true, [onlineGdkInstalled, onlinePreview]() { return QList<BedrockVersionPtr>{ onlineGdkInstalled, onlinePreview }; });
        QVERIFY(runLoadTask(list));
        QVERIFY(list.count() > 100);

        auto first = std::dynamic_pointer_cast<BedrockVersion>(list.at(0));
        auto second = std::dynamic_pointer_cast<BedrockVersion>(list.at(1));
        QVERIFY(first != nullptr && second != nullptr);
        QCOMPARE(first->version.toString(), QStringLiteral("1.26.20.20"));
        QVERIFY(!first->isInstalled);
        QVERIFY(list.data(list.index(0, 0), BaseVersionList::StatusRole).toString().contains(QLatin1String("Not installed")));

        QCOMPARE(second->version.toString(), QStringLiteral("1.26.13.01"));
        QVERIFY(second->isInstalled);
        QCOMPARE(second->installLocation, QStringLiteral("C:/XboxGames/Minecraft/Content"));
        QVERIFY(list.data(list.index(1, 0), BaseVersionList::StatusRole).toString().contains(QLatin1String("Installed")));
        QCOMPARE(list.getRecommended(), list.at(1));
        QVERIFY(list.data(list.index(1, 0), BaseVersionList::RecommendedRole).toBool());
    }

    void test_cacheFirstUsesFreshGdkCacheWithoutNetwork()
    {
        QTemporaryDir tempRoot;
        QVERIFY(tempRoot.isValid());
        const QString cachePath = QDir(tempRoot.path()).filePath(QStringLiteral("bedrock/gdk_historical_versions.json"));
        QVERIFY(QDir().mkpath(QFileInfo(cachePath).absolutePath()));

        QFile cacheFile(cachePath);
        QVERIFY(cacheFile.open(QIODevice::WriteOnly | QIODevice::Truncate));
        cacheFile.write(
            "{\"file_version\":1,\"releaseVersions\":[{\"version\":\"Release 1.99.88.77\","
            "\"urls\":[\"https://example.invalid/cached.msixvc\"]}],\"previewVersions\":[]}");
        cacheFile.close();

        BedrockVersionList list(nullptr, []() -> QList<BedrockVersionPtr> { return {}; });
        list.setIncludeOnlineCatalog(true);
        list.setDataRoot(tempRoot.path());

        QVERIFY(runLoadTask(list, 4000, false));
        QVERIFY(list.isLoaded());
        QVERIFY(list.count() > 100);
        auto top = std::dynamic_pointer_cast<BedrockVersion>(list.at(0));
        QVERIFY(top != nullptr);
        QCOMPARE(top->version.toString(), QStringLiteral("1.99.88.77"));
        QVERIFY(top->isGDK);
        QVERIFY(!top->isInstalled);
    }

#ifndef Q_OS_WIN
    void test_selectBestPackageAcceptsLinuxRunners()
    {
        QTemporaryDir tempDir;
        QVERIFY(tempDir.isValid());
        const QString runnerPath = tempDir.filePath(QStringLiteral("mcpelauncher-client"));
        QFile runnerFile(runnerPath);
        QVERIFY(runnerFile.open(QIODevice::WriteOnly));
        runnerFile.write("#!/bin/sh\nexit 0\n");
        runnerFile.close();
        QVERIFY(runnerFile.setPermissions(QFileDevice::ReadOwner | QFileDevice::WriteOwner | QFileDevice::ExeOwner));

        auto pkg = makePkg(BedrockVersionList::releaseFamilyName(), QString(), QStringLiteral("1.0.0"), runnerPath, false);
        pkg->isGDK = true;
        pkg->isInstalled = true;

        auto picked = BedrockVersionList::selectBestPackage({ pkg }, BedrockVersionList::releaseFamilyName(), runnerPath, true, false);
        QVERIFY(picked == pkg);
    }
#endif
};

QTEST_GUILESS_MAIN(BedrockVersionListTest)

#include "BedrockVersionList_test.moc"
