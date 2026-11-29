// SPDX-License-Identifier: GPL-3.0-only

#pragma once

#include <QList>
#include <QObject>
#include <QString>
#include <functional>
#include <memory>

#include "BaseVersion.h"
#include "BaseVersionList.h"
#include "QObjectPtr.h"
#include "Version.h"
#include "tasks/Task.h"

struct BedrockVersion : public BaseVersion {
    QString descriptor() const override
    {
        if (!packageFullName.isEmpty())
            return packageFullName;
        if (!installLocation.isEmpty())
            return QStringLiteral("%1:%2:%3").arg(packageFamilyName, version.toString(), installLocation);
        return QStringLiteral("%1:%2").arg(packageFamilyName, version.toString());
    }

    QString name() const override { return version.toString(); }
    QString typeString() const override { return channel; }

    Version version;
    QString packageFamilyName;
    QString packageFullName;
    QString installLocation;
    QString channel;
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

    explicit BedrockVersionList(QObject* parent = nullptr, ScannerFn scanner = {});

    Task::Ptr getLoadTask(bool forceReload = false) override;
    bool isLoaded() override;
    const BaseVersion::Ptr at(int i) const override;
    int count() const override;
    void sortVersions() override;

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
    static QList<BedrockVersionPtr> scanInstalledPackages();

   public slots:
    void updateListData(QList<BaseVersion::Ptr> versions) override;

   private:
    enum class Status { NotDone, InProgress, Done };

    Status m_status = Status::NotDone;
    shared_qobject_ptr<BedrockListLoadTask> m_load_task;
    QList<BaseVersion::Ptr> m_vlist;
    ScannerFn m_scanner;
};

class BedrockListLoadTask : public Task {
    Q_OBJECT

   public:
    explicit BedrockListLoadTask(BedrockVersionList* list, BedrockVersionList::ScannerFn scanner = {});
    ~BedrockListLoadTask() override = default;

   protected:
    void executeTask() override;

   private:
    BedrockVersionList* m_list = nullptr;
    BedrockVersionList::ScannerFn m_scanner;
};
