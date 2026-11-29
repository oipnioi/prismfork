// SPDX-License-Identifier: GPL-3.0-only

#include "BedrockInstance.h"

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
}

void BedrockInstance::loadSpecificSettings()
{
    if (isSpecificSettingsLoaded())
        return;

    m_settings->registerSetting("BedrockPackageFamilyName", QString());
    m_settings->registerSetting("BedrockInstallPath", QString());
    m_settings->registerSetting("BedrockIsUWP", false);
    m_settings->registerSetting("BedrockIsGDK", false);

    m_packageFamilyName = m_settings->get("BedrockPackageFamilyName").toString();
    m_installPath = m_settings->get("BedrockInstallPath").toString();
    m_isUWP = m_settings->get("BedrockIsUWP").toBool();
    m_isGDK = m_settings->get("BedrockIsGDK").toBool();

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
