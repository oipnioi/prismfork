// SPDX-License-Identifier: GPL-3.0-only
#pragma once

#include <QByteArray>
#include <QCryptographicHash>
#include <QDateTime>
#include <QPointer>
#include <QString>
#include <QUrl>
#include <functional>

#include "InstanceTask.h"
#include "bedrock/BedrockVersionList.h"

class QNetworkAccessManager;
class QProcess;

class BedrockInstanceCreationTask : public InstanceTask {
    Q_OBJECT

   public:
    struct UwpResolvedPackage {
        QUrl url;
        QByteArray digest;
    };

    explicit BedrockInstanceCreationTask(QString packageFamilyName,
                                         bool isUWP = true,
                                         bool isGDK = false,
                                         QString installPath = {});
    ~BedrockInstanceCreationTask() override;

    void setPackageToInstall(BedrockVersionPtr package);
    void setNetwork(QNetworkAccessManager* network);
    void setDataRoot(const QString& dataRoot);

    QString packageFamilyName() const { return m_packageFamilyName; }
    bool isUWP() const { return m_isUWP; }
    bool isGDK() const { return m_isGDK; }
    QString installPath() const { return m_installPath; }

    bool canAbort() const override;
    bool abort() override;
    bool supportsTemplateDir() const override { return false; }

    static QByteArray buildWindowsUpdateSoapRequest(const QString& updateId,
                                                    const QDateTime& utcNow = QDateTime::currentDateTimeUtc());
    static UwpResolvedPackage parseWindowsUpdateLocation(const QByteArray& xml);
    static QString selectBundlePayloadAppx(const QString& bundleManifestPath);

   protected:
    void executeTask() override;

   private:
    bool finishWritingInstance();
    void startUwpDownloadAndInstall();
    void downloadFileWithChecksum(const QUrl& url,
                                  const QString& finalPath,
                                  QCryptographicHash::Algorithm hashAlgo,
                                  const QByteArray& expectedDigest,
                                  const QString& label,
                                  std::function<void()> onSuccess,
                                  std::function<void(const QString&)> onError);
    void extractAndRegisterUwp(const QString& installerPath);
    void extractUwpArchive(const QString& archivePath, const QString& destDir, std::function<void()> onExtracted);
    void runPowerShellAppxCommand(const QString& script,
                                  const QString& statusText,
                                  std::function<void()> onSuccess,
                                  std::function<void(const QString&)> onError);

    void startGdkDownloadAndInstall();
    void downloadGdkMirror(int index, const QString& finalMsixvcPath);
    void registerGdkPackage(const QString& msixvcPath);

    QString m_packageFamilyName;
    bool m_isUWP = true;
    bool m_isGDK = false;
    QString m_installPath;

    BedrockVersionPtr m_installPackage;
    QNetworkAccessManager* m_network = nullptr;
    QNetworkAccessManager* m_ownedNetwork = nullptr;
    QString m_dataRoot;
    Task::Ptr m_activeSubTask;
    QPointer<QProcess> m_activeProcess;
};
