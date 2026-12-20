// SPDX-License-Identifier: GPL-3.0-only

#pragma once

#include <QList>
#include <QPointer>
#include <QString>
#include <QThread>
#include <functional>

#include "bedrock/BedrockVersionList.h"
#include "launch/LaunchStep.h"

class BedrockLaunchTask;

class BedrockInstance;

class BedrockLaunch : public LaunchStep {
    Q_OBJECT

   public:
    using PackageScannerFn = std::function<QList<BedrockVersionPtr>()>;
    using ActivateFn = std::function<bool(const QString& aumid, qint64* pidOut, QString* errorOut)>;
    using DirectLaunchFn = std::function<bool(const QString& exePath, const QString& workingDir, qint64* pidOut, QString* errorOut)>;

    explicit BedrockLaunch(BedrockLaunchTask* parent,
                           PackageScannerFn scanner = {},
                           ActivateFn activator = {},
                           DirectLaunchFn directLauncher = {});
    ~BedrockLaunch() override;

    void executeTask() override;
    bool canAbort() const override { return false; }

    static bool isMinecraftExecutable(const QString& exeName);
    static QString parseApplicationIdFromManifestXml(const QString& xmlContent, QString* errorOut = nullptr);
    static QString resolveAumid(const QString& packageFamilyName, const QString& installLocation, QString* errorOut = nullptr);
    static QList<qint64> findRunningGamePids(const QString& installLocation);
    static bool activateByAumid(const QString& aumid, qint64* pidOut, QString* errorOut, const QString& arguments = {});
    static bool launchExecutableDirect(const QString& exePath, const QString& workingDir, qint64* pidOut, QString* errorOut, BedrockInstance* instance = nullptr);
    static bool importContentPackage(BedrockInstance* instance, const QString& filePath, QString* targetDirOut = nullptr, QString* errorOut = nullptr);

   private:
    void failWithLog(const QString& reason);
    void finishActivation(bool ok, qint64 pid, const QString& error, const QString& installLocation);

    BedrockLaunchTask* m_bedrockTask = nullptr;
    PackageScannerFn m_scanner;
    ActivateFn m_activator;
    DirectLaunchFn m_directLauncher;
    QPointer<QThread> m_activationThread;
};
