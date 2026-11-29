// SPDX-License-Identifier: GPL-3.0-only

#pragma once

#include <QList>
#include <QString>
#include <functional>

#include "bedrock/BedrockVersionList.h"
#include "launch/LaunchStep.h"

class BedrockLaunchTask;

class BedrockLaunch : public LaunchStep {
    Q_OBJECT

   public:
    using PackageScannerFn = std::function<QList<BedrockVersionPtr>()>;
    using ActivateFn = std::function<bool(const QString& aumid, qint64* pidOut, QString* errorOut)>;

    explicit BedrockLaunch(BedrockLaunchTask* parent, PackageScannerFn scanner = {}, ActivateFn activator = {});
    ~BedrockLaunch() override = default;

    void executeTask() override;
    bool canAbort() const override { return false; }

    static bool isMinecraftExecutable(const QString& exeName);
    static QString parseApplicationIdFromManifestXml(const QString& xmlContent, QString* errorOut = nullptr);
    static QString resolveAumid(const QString& packageFamilyName, const QString& installLocation, QString* errorOut = nullptr);
    static QList<qint64> findRunningGamePids(const QString& installLocation);
    static bool activateByAumid(const QString& aumid, qint64* pidOut, QString* errorOut, const QString& arguments = {});

   private:
    BedrockLaunchTask* m_bedrockTask = nullptr;
    PackageScannerFn m_scanner;
    ActivateFn m_activator;
};
