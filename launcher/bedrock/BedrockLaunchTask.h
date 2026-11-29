// SPDX-License-Identifier: GPL-3.0-only

#pragma once

#include <QString>
#include <memory>

#include "launch/LaunchTask.h"

class BedrockInstance;

class BedrockLaunchTask : public LaunchTask {
    Q_OBJECT

   public:
    static std::unique_ptr<BedrockLaunchTask> create(BedrockInstance* inst);
    ~BedrockLaunchTask() override = default;

    BedrockInstance* bedrockInstance() const { return m_bedrockInstance; }

    QString installLocation() const { return m_installLocation; }
    void setInstallLocation(const QString& path) { m_installLocation = path; }

    int stepCount() const { return m_steps.size(); }

   protected:
    explicit BedrockLaunchTask(BedrockInstance* instance);

   private:
    BedrockInstance* m_bedrockInstance = nullptr;
    QString m_installLocation;
};
