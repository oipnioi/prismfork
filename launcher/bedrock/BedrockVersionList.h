// SPDX-License-Identifier: GPL-3.0-only

#pragma once

#include <QList>
#include <QObject>
#include <QPointer>
#include <QString>
#include <QStringList>
#include <functional>
#include <memory>

#include "BaseVersion.h"
#include "BaseVersionList.h"
#include "QObjectPtr.h"
#include "Version.h"
#include "net/Download.h"
#include "tasks/Task.h"

class QNetworkAccessManager;

struct BedrockVersion : public BaseVersion {
    QString descriptor() const override
    {
        if (!packageFullName.isEmpty())
            return packageFullName;
        if (!installLocation.isEmpty())
            return QStringLiteral("%1:%2:%3").arg(packageFamilyName, version.toString(), installLocation);
        return QStringLiteral("%1:%2:%3:%4")
            .arg(packageFamilyName, isGDK ? QStringLiteral("gdk") : QStringLiteral("uwp"), channel, version.toString());
    }

    QString name() const override { return version.toString(); }
    QString typeString() const override { return channel; }

    Version version;
    QString packageFamilyName;
    QString packageFullName;
    QString installLocation;
    QString channel;
    QStringList downloadUrls;
    QString md5;
    QString updateId;
    qint64 timestamp = 0;
    bool isInstalled = false;
    bool isDevelopmentMode = false;
    bool isGDK = false;
    bool isUWP = false;
    bool isRegistered = false;
};

using BedrockVersionPtr = std::shared_ptr<BedrockVersion>;

class BedrockListLoadTask;

class BedrockVersionList : public BaseVersionList {
    Q_OBJECT

   public:
    using ScannerFn = std::function<QList<BedrockVersionPtr>()>;
    using CatalogFetcherFn = std::function<QList<BedrockVersionPtr>()>;

    explicit BedrockVersionList(QObject* parent = nullptr, ScannerFn scanner = {});

    void setIncludeOnlineCatalog(bool include, CatalogFetcherFn catalogFetcher = {});
    void setNetwork(QNetworkAccessManager* network);
    void setDataRoot(const QString& dataRoot);

    Task::Ptr getLoadTask(bool forceReload = false) override;
    bool isLoaded() override;
    const BaseVersion::Ptr at(int i) const override;
    int count() const override;
    void sortVersions() override;
    BaseVersion::Ptr getRecommended() const override;

    QVariant data(const QModelIndex& index, int role) const override;
    RoleList providesRoles() const override;

    static bool isSupportedPackageFamily(const QString& familyName);
    static QString channelForFamily(const QString& familyName);
    static QString releaseFamilyName();
    static QString previewFamilyName();
    static QString findExecutableInDir(const QString& dir);
    static bool isValidInstallDirectory(const QString& dir, bool allowProtectedStore = false);
    static BedrockVersionPtr inspectInstallDirectory(const QString& dir);
    static BedrockVersionPtr selectBestPackage(const QList<BedrockVersionPtr>& candidates,
                                               const QString& packageFamilyName,
                                               const QString& preferredInstallLocation = {},
                                               bool preferGDK = false,
                                               bool preferUWP = false);
    static QList<BedrockVersionPtr> scanInstalledPackages(const QStringList& extraRoots = {});

    static QString canonicalVersionKey(const QString& version, const QString& channel);
    static QList<BedrockVersionPtr> parseGdkCatalogJson(const QByteArray& json);
    static QList<BedrockVersionPtr> parseUwpCatalogJson(const QByteArray& json);
    static QList<BedrockVersionPtr> loadEmbeddedUwpCatalog();
    static QList<BedrockVersionPtr> mergeInstalledAndCatalog(const QList<BedrockVersionPtr>& installed,
                                                             const QList<BedrockVersionPtr>& catalog);

   public slots:
    void updateListData(QList<BaseVersion::Ptr> versions) override;

   private:
    friend class BedrockListLoadTask;
    void setPartialListData(QList<BaseVersion::Ptr> versions);
    void refreshOnlineCatalogInBackground(QList<BedrockVersionPtr> installed, QList<BedrockVersionPtr> uwpCatalog);

    enum class Status { NotDone, InProgress, Done };

    Status m_status = Status::NotDone;
    shared_qobject_ptr<BedrockListLoadTask> m_load_task;
    shared_qobject_ptr<BedrockListLoadTask> m_bg_refresh_task;
    QList<BaseVersion::Ptr> m_vlist;
    int m_recommendedRow = -1;
    ScannerFn m_scanner;
    CatalogFetcherFn m_catalogFetcher;
    bool m_includeOnlineCatalog = false;
    QNetworkAccessManager* m_network = nullptr;
    QString m_dataRoot;
};

class BedrockListLoadTask : public Task {
    Q_OBJECT

   public:
    explicit BedrockListLoadTask(BedrockVersionList* list,
                                 BedrockVersionList::ScannerFn scanner = {},
                                 bool includeOnlineCatalog = false,
                                 BedrockVersionList::CatalogFetcherFn catalogFetcher = {},
                                 QNetworkAccessManager* network = nullptr,
                                 QString dataRoot = {},
                                 bool forceReload = false);
    ~BedrockListLoadTask() override;

    void setPreloadedData(QList<BedrockVersionPtr> installed, QList<BedrockVersionPtr> uwpCatalog);

    bool canAbort() const override { return true; }
    bool abort() override;

   protected:
    void executeTask() override;

   private:
    void onInstalledScanFinished(QList<BedrockVersionPtr> installed);
    void tryNextGdkMirror(int index);
    void finalizeWithCatalog(QList<BedrockVersionPtr> catalogEntries);

    QPointer<BedrockVersionList> m_list;
    BedrockVersionList::ScannerFn m_scanner;
    bool m_includeOnlineCatalog = false;
    bool m_forceReload = false;
    bool m_onlineOnly = false;
    BedrockVersionList::CatalogFetcherFn m_catalogFetcher;
    QNetworkAccessManager* m_network = nullptr;
    QNetworkAccessManager* m_ownedNetwork = nullptr;
    QString m_dataRoot;

    QList<BedrockVersionPtr> m_installed;
    QList<BedrockVersionPtr> m_uwpCatalog;
    Net::Download::Ptr m_activeDownload;
    QByteArray* m_downloadBuffer = nullptr;
};
