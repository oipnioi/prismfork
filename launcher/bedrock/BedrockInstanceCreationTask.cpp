// SPDX-License-Identifier: GPL-3.0-only

#include "BedrockInstanceCreationTask.h"

#include <memory>
#include <utility>

#include "FileSystem.h"
#include "bedrock/BedrockInstance.h"
#include "settings/INISettingsObject.h"

BedrockInstanceCreationTask::BedrockInstanceCreationTask(QString packageFamilyName, bool isUWP, bool isGDK, QString installPath)
    : InstanceTask()
    , m_packageFamilyName(std::move(packageFamilyName))
    , m_isUWP(isUWP)
    , m_isGDK(isGDK)
    , m_installPath(std::move(installPath))
{}

void BedrockInstanceCreationTask::executeTask()
{
    setStatus(tr("Creating Bedrock instance..."));

    if (m_stagingPath.isEmpty()) {
        emitFailed(tr("Staging path is empty."));
        return;
    }

    const QString family = m_packageFamilyName.trimmed();
    if (family.isEmpty()) {
        emitFailed(tr("PackageFamilyName cannot be empty."));
        return;
    }

    if (!FS::ensureFolderPathExists(m_stagingPath)) {
        emitFailed(tr("Failed to create staging directory."));
        return;
    }

    auto settings = std::make_unique<INISettingsObject>(FS::PathCombine(m_stagingPath, QStringLiteral("instance.cfg")));
    BedrockInstance instance(m_globalSettings, std::move(settings), m_stagingPath);
    instance.setName(name());
    instance.setIconKey(m_instIcon.isEmpty() ? QStringLiteral("bedrock") : m_instIcon);
    instance.setPackageFamilyName(family);
    instance.setInstallPath(m_installPath.trimmed());
    instance.setIsUWP(m_isUWP);
    instance.setIsGDK(m_isGDK);
    instance.saveNow();

    emitSucceeded();
}
