// SPDX-License-Identifier: GPL-3.0-only

#include <QEventLoop>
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

bool runLoadTask(BedrockVersionList& list, int timeoutMs = 4000)
{
    auto task = list.getLoadTask(true);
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
};

QTEST_GUILESS_MAIN(BedrockVersionListTest)

#include "BedrockVersionList_test.moc"
