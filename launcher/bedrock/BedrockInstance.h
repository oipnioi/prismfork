// SPDX-License-Identifier: GPL-3.0-only

#pragma once

#include <QMap>
#include <QProcessEnvironment>
#include <QSet>
#include <QString>
#include <QStringList>

#include "BaseInstance.h"

class BedrockInstance : public BaseInstance {
    Q_OBJECT

   public:
    BedrockInstance(SettingsObject* globalSettings, std::unique_ptr<SettingsObject> settings, const QString& rootDir);
    ~BedrockInstance() override = default;

    void saveNow() override;
    void loadSpecificSettings() override;

    QString typeName() const override;
    QString windowTitle() const override;
    QString iconKey() const override;
    QString getStatusbarDescription() override;

    QString packageFamilyName() const { return m_packageFamilyName; }
    void setPackageFamilyName(const QString& familyName);

    QString installPath() const { return m_installPath; }
    void setInstallPath(const QString& path);

    bool isUWP() const { return m_isUWP; }
    void setIsUWP(bool uwp);

    bool isGDK() const { return m_isGDK; }
    void setIsGDK(bool gdk);

    QString launchArgs() const { return m_launchArgs; }
    void setLaunchArgs(const QString& args);

    QString envVars() const { return m_envVars; }
    void setEnvVars(const QString& envVars);

    bool enableEditorMode() const { return m_enableEditorMode; }
    void setEnableEditorMode(bool enabled);

    bool enableConsole() const { return m_enableConsole; }
    void setEnableConsole(bool enabled);

    QString injectorDllPath() const { return m_injectorDllPath; }
    void setInjectorDllPath(const QString& path);

    bool injectorAutoEnable() const { return m_injectorAutoEnable; }
    void setInjectorAutoEnable(bool enabled);

    int injectorDelaySec() const { return m_injectorDelaySec; }
    void setInjectorDelaySec(int sec);

    bool injectorCustomTarget() const { return m_injectorCustomTarget; }
    void setInjectorCustomTarget(bool custom);

    QString injectorTargetProcess() const { return m_injectorTargetProcess; }
    void setInjectorTargetProcess(const QString& process);

    QString comMojangPath() const;

    QString modsRoot() const override { return {}; }
    QSet<QString> traits() const override { return {}; }
    QString instanceConfigFolder() const override { return instanceRoot(); }

    QList<Task::Ptr> createUpdateTask() override { return {}; }
    LaunchTask* createLaunchTask(AuthSessionPtr account, MinecraftTarget::Ptr targetToJoin) override;

    QProcessEnvironment createEnvironment() override { return createLaunchEnvironment(); }
    QProcessEnvironment createLaunchEnvironment() override;
    QStringList getLogFileSearchPaths() override { return { instanceRoot() }; }
    QMap<QString, QString> getVariables() override;

    bool canEdit() const override { return true; }
    bool canExport() const override { return false; }
    void populateLaunchMenu(QMenu* menu) override;

    QStringList verboseDescription(AuthSessionPtr session, MinecraftTarget::Ptr targetToJoin) override;

    void setSkipAutoInjectOnce(bool skip) { m_skipAutoInjectOnce = skip; }
    bool consumeSkipAutoInjectOnce()
    {
        const bool v = m_skipAutoInjectOnce;
        m_skipAutoInjectOnce = false;
        return v;
    }
    void setForceEditorOnce(bool force) { m_forceEditorOnce = force; }
    bool consumeForceEditorOnce()
    {
        const bool v = m_forceEditorOnce;
        m_forceEditorOnce = false;
        return v;
    }

   private:
    QString m_packageFamilyName;
    bool m_skipAutoInjectOnce = false;
    bool m_forceEditorOnce = false;
    QString m_installPath;
    QString m_launchArgs;
    QString m_envVars;
    bool m_isUWP = false;
    bool m_isGDK = false;
    bool m_enableEditorMode = false;
    bool m_enableConsole = false;
    QString m_injectorDllPath;
    bool m_injectorAutoEnable = false;
    int m_injectorDelaySec = 5;
    bool m_injectorCustomTarget = false;
    QString m_injectorTargetProcess = QStringLiteral("Minecraft.Windows.exe");
};
