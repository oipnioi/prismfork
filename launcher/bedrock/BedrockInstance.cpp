// SPDX-License-Identifier: GPL-3.0-only

#include "BedrockInstance.h"

#include <QAction>
#include <QDir>
#include <QMenu>
#include <QStandardPaths>

#include "Application.h"
#include "DesktopServices.h"
#include "InstanceList.h"
#include "bedrock/BedrockLaunchTask.h"
#include "settings/SettingsObject.h"

BedrockInstance::BedrockInstance(SettingsObject* globalSettings, std::unique_ptr<SettingsObject> settings, const QString& rootDir)
    : BaseInstance(globalSettings, std::move(settings), rootDir)
{
    BedrockInstance::loadSpecificSettings();
}

void BedrockInstance::saveNow()
{
    SettingsObject::Lock lock(m_settings.get());
    m_settings->set("InstanceType", QStringLiteral("Bedrock"));
    m_settings->set("BedrockPackageFamilyName", m_packageFamilyName);
    m_settings->set("BedrockInstallPath", m_installPath);
    m_settings->set("BedrockIsUWP", m_isUWP);
    m_settings->set("BedrockIsGDK", m_isGDK);
    m_settings->set("BedrockLaunchArgs", m_launchArgs);
    m_settings->set("BedrockEnvVars", m_envVars);
    m_settings->set("BedrockEnableEditorMode", m_enableEditorMode);
    m_settings->set("BedrockEnableConsole", m_enableConsole);
    m_settings->set("BedrockInjectorDllPath", m_injectorDllPath);
    m_settings->set("BedrockInjectorAutoEnable", m_injectorAutoEnable);
    m_settings->set("BedrockInjectorDelaySec", m_injectorDelaySec);
    m_settings->set("BedrockInjectorCustomTarget", m_injectorCustomTarget);
    m_settings->set("BedrockInjectorTargetProcess", m_injectorTargetProcess);
}

void BedrockInstance::loadSpecificSettings()
{
    if (isSpecificSettingsLoaded())
        return;

    m_settings->registerSetting("BedrockPackageFamilyName", QString());
    m_settings->registerSetting("BedrockInstallPath", QString());
    m_settings->registerSetting("BedrockIsUWP", false);
    m_settings->registerSetting("BedrockIsGDK", false);
    m_settings->registerSetting("BedrockLaunchArgs", QString());
    m_settings->registerSetting("BedrockEnvVars", QString());
    m_settings->registerSetting("BedrockEnableEditorMode", false);
    m_settings->registerSetting("BedrockEnableConsole", false);
    m_settings->registerSetting("BedrockInjectorDllPath", QString());
    m_settings->registerSetting("BedrockInjectorAutoEnable", false);
    m_settings->registerSetting("BedrockInjectorDelaySec", 5);
    m_settings->registerSetting("BedrockInjectorCustomTarget", false);
    m_settings->registerSetting("BedrockInjectorTargetProcess", QStringLiteral("Minecraft.Windows.exe"));

    m_packageFamilyName = m_settings->get("BedrockPackageFamilyName").toString();
    m_installPath = m_settings->get("BedrockInstallPath").toString();
    m_isUWP = m_settings->get("BedrockIsUWP").toBool();
    m_isGDK = m_settings->get("BedrockIsGDK").toBool();
    m_launchArgs = m_settings->get("BedrockLaunchArgs").toString();
    m_envVars = m_settings->get("BedrockEnvVars").toString();
    m_enableEditorMode = m_settings->get("BedrockEnableEditorMode").toBool();
    m_enableConsole = m_settings->get("BedrockEnableConsole").toBool();
    m_injectorDllPath = m_settings->get("BedrockInjectorDllPath").toString();
    m_injectorAutoEnable = m_settings->get("BedrockInjectorAutoEnable").toBool();
    m_injectorDelaySec = qBound(0, m_settings->get("BedrockInjectorDelaySec").toInt(), 60);
    m_injectorCustomTarget = m_settings->get("BedrockInjectorCustomTarget").toBool();
    m_injectorTargetProcess = m_settings->get("BedrockInjectorTargetProcess").toString();

    if (m_settings->get("InstanceType").toString() != QStringLiteral("Bedrock")) {
        m_settings->set("InstanceType", QStringLiteral("Bedrock"));
    }

    setSpecificSettingsLoaded(true);
}

QString BedrockInstance::typeName() const
{
    return QStringLiteral("Bedrock");
}

QString BedrockInstance::windowTitle() const
{
    return BaseInstance::windowTitle() + QStringLiteral(" (Bedrock)");
}

QString BedrockInstance::iconKey() const
{
    const QString key = BaseInstance::iconKey();
    if (key.isEmpty() || key == QStringLiteral("default"))
        return QStringLiteral("bedrock");
    return key;
}

QString BedrockInstance::getStatusbarDescription()
{
    QStringList parts;
    parts.append(tr("Bedrock"));

    if (m_isUWP && m_isGDK)
        parts.append(tr("UWP/GDK"));
    else if (m_isUWP)
        parts.append(tr("UWP"));
    else if (m_isGDK)
        parts.append(tr("GDK"));

    if (!m_packageFamilyName.isEmpty())
        parts.append(m_packageFamilyName);
    if (hasVersionBroken())
        parts.append(tr("broken"));
    if (hasCrashed())
        parts.append(tr("has crashed"));

    return parts.join(QStringLiteral(" · "));
}

void BedrockInstance::setPackageFamilyName(const QString& familyName)
{
    if (m_packageFamilyName == familyName)
        return;
    m_packageFamilyName = familyName;
    m_settings->set("BedrockPackageFamilyName", m_packageFamilyName);
    emit propertiesChanged(this);
}

void BedrockInstance::setInstallPath(const QString& path)
{
    if (m_installPath == path)
        return;
    m_installPath = path;
    m_settings->set("BedrockInstallPath", m_installPath);
    emit propertiesChanged(this);
}

void BedrockInstance::setIsUWP(bool uwp)
{
    if (m_isUWP == uwp)
        return;
    m_isUWP = uwp;
    m_settings->set("BedrockIsUWP", m_isUWP);
    emit propertiesChanged(this);
}

void BedrockInstance::setIsGDK(bool gdk)
{
    if (m_isGDK == gdk)
        return;
    m_isGDK = gdk;
    m_settings->set("BedrockIsGDK", m_isGDK);
    emit propertiesChanged(this);
}

void BedrockInstance::setLaunchArgs(const QString& args)
{
    if (m_launchArgs == args)
        return;
    m_launchArgs = args;
    m_settings->set("BedrockLaunchArgs", m_launchArgs);
    emit propertiesChanged(this);
}

void BedrockInstance::setEnvVars(const QString& envVars)
{
    if (m_envVars == envVars)
        return;
    m_envVars = envVars;
    m_settings->set("BedrockEnvVars", m_envVars);
    emit propertiesChanged(this);
}

void BedrockInstance::setEnableEditorMode(bool enabled)
{
    if (m_enableEditorMode == enabled)
        return;
    m_enableEditorMode = enabled;
    m_settings->set("BedrockEnableEditorMode", m_enableEditorMode);
    emit propertiesChanged(this);
}

void BedrockInstance::setEnableConsole(bool enabled)
{
    if (m_enableConsole == enabled)
        return;
    m_enableConsole = enabled;
    m_settings->set("BedrockEnableConsole", m_enableConsole);
    emit propertiesChanged(this);
}

void BedrockInstance::setInjectorDllPath(const QString& path)
{
    if (m_injectorDllPath == path)
        return;
    m_injectorDllPath = path;
    m_settings->set("BedrockInjectorDllPath", m_injectorDllPath);
    emit propertiesChanged(this);
}

void BedrockInstance::setInjectorAutoEnable(bool enabled)
{
    if (m_injectorAutoEnable == enabled)
        return;
    m_injectorAutoEnable = enabled;
    m_settings->set("BedrockInjectorAutoEnable", m_injectorAutoEnable);
    emit propertiesChanged(this);
}

void BedrockInstance::setInjectorDelaySec(int sec)
{
    const int clamped = qBound(0, sec, 60);
    if (m_injectorDelaySec == clamped)
        return;
    m_injectorDelaySec = clamped;
    m_settings->set("BedrockInjectorDelaySec", m_injectorDelaySec);
    emit propertiesChanged(this);
}

void BedrockInstance::setInjectorCustomTarget(bool custom)
{
    if (m_injectorCustomTarget == custom)
        return;
    m_injectorCustomTarget = custom;
    m_settings->set("BedrockInjectorCustomTarget", m_injectorCustomTarget);
    emit propertiesChanged(this);
}

void BedrockInstance::setInjectorTargetProcess(const QString& process)
{
    const QString clean = process.trimmed().isEmpty() ? QStringLiteral("Minecraft.Windows.exe") : process.trimmed();
    if (m_injectorTargetProcess == clean)
        return;
    m_injectorTargetProcess = clean;
    m_settings->set("BedrockInjectorTargetProcess", m_injectorTargetProcess);
    emit propertiesChanged(this);
}

QProcessEnvironment BedrockInstance::createLaunchEnvironment()
{
    QProcessEnvironment env = QProcessEnvironment::systemEnvironment();
    const QStringList lines = m_envVars.split(QLatin1Char('\n'), Qt::SkipEmptyParts);
    for (const QString& rawLine : lines) {
        const QString line = rawLine.trimmed();
        if (line.isEmpty() || line.startsWith(QLatin1Char('#')))
            continue;
        const int eq = line.indexOf(QLatin1Char('='));
        if (eq <= 0)
            continue;
        env.insert(line.left(eq).trimmed(), line.mid(eq + 1));
    }
    return env;
}

QString BedrockInstance::comMojangPath() const
{
    const QString isolated = QDir(instanceRoot()).filePath(QStringLiteral("games/com.mojang"));
    if (QDir(isolated).exists())
        return isolated;
#ifdef Q_OS_WIN
    if (m_isGDK) {
        const QString appData = QStandardPaths::writableLocation(QStandardPaths::GenericDataLocation);
        if (!appData.isEmpty())
            return QDir(appData).filePath(QStringLiteral("Minecraft Bedrock/Users/Shared/games/com.mojang"));
    }
    if (!m_packageFamilyName.isEmpty()) {
        const QString localAppData = QStandardPaths::writableLocation(QStandardPaths::GenericDataLocation);
        if (!localAppData.isEmpty())
            return QDir(localAppData).filePath(QStringLiteral("Packages/%1/LocalState/games/com.mojang").arg(m_packageFamilyName));
    }
#elif defined(Q_OS_MACOS)
    const QString appSupport = QStandardPaths::writableLocation(QStandardPaths::GenericDataLocation);
    const QString metalSharpPrefix = QDir(appSupport).filePath(QStringLiteral("LeviLauncher/Runtimes/MetalSharp/prefix"));
    const QString winePrefix = QDir(metalSharpPrefix).exists() ? metalSharpPrefix : QDir(QDir::homePath()).filePath(QStringLiteral(".wine"));
    const QString userName = qEnvironmentVariable("USER", QStringLiteral("crossover"));
    return QDir(winePrefix).filePath(QStringLiteral("drive_c/users/%1/AppData/Roaming/Minecraft Bedrock/Users/Shared/games/com.mojang").arg(userName));
#endif
    return isolated;
}

LaunchTask* BedrockInstance::createLaunchTask(AuthSessionPtr /*account*/, MinecraftTarget::Ptr /*targetToJoin*/)
{
    auto process = BedrockLaunchTask::create(this);
    m_launchProcess = std::move(process);
    emit launchTaskChanged(m_launchProcess.get());
    return m_launchProcess.get();
}

QMap<QString, QString> BedrockInstance::getVariables()
{
    QMap<QString, QString> vars;
    if (!m_packageFamilyName.isEmpty())
        vars.insert(QStringLiteral("BEDROCK_PACKAGE_FAMILY"), m_packageFamilyName);
    return vars;
}

QStringList BedrockInstance::verboseDescription(AuthSessionPtr /*session*/, MinecraftTarget::Ptr /*targetToJoin*/)
{
    QStringList out;
    out << QStringLiteral("Type: ") + typeName();
    out << QStringLiteral("Package Family: ") + (m_packageFamilyName.isEmpty() ? QStringLiteral("<unset>") : m_packageFamilyName);
    if (!m_installPath.isEmpty())
        out << QStringLiteral("Install Path: ") + m_installPath;
    out << QStringLiteral("UWP: ") + (m_isUWP ? QStringLiteral("yes") : QStringLiteral("no"));
    out << QStringLiteral("GDK: ") + (m_isGDK ? QStringLiteral("yes") : QStringLiteral("no"));
    return out;
}

void BedrockInstance::populateLaunchMenu(QMenu* menu)
{
    if (!menu)
        return;

    auto* cleanAct = menu->addAction(tr("Launch Clean (Skip Auto-Inject)"));
    QObject::connect(cleanAct, &QAction::triggered, menu, [this]() {
        const bool prevAuto = injectorAutoEnable();
        setInjectorAutoEnable(false);
        APPLICATION->launch(APPLICATION->instances()->getInstanceById(id()));
        setInjectorAutoEnable(prevAuto);
    });

    auto* editorAct = menu->addAction(tr("Launch Editor Mode"));
    QObject::connect(editorAct, &QAction::triggered, menu, [this]() {
        const bool prevEditor = enableEditorMode();
        setEnableEditorMode(true);
        APPLICATION->launch(APPLICATION->instances()->getInstanceById(id()));
        setEnableEditorMode(prevEditor);
    });

    menu->addSeparator();
    auto* openDataAct = menu->addAction(tr("Open com.mojang"));
    QObject::connect(openDataAct, &QAction::triggered, menu, [this]() {
        const QString path = comMojangPath();
        QDir().mkpath(path);
        DesktopServices::openPath(path, true);
    });
}
