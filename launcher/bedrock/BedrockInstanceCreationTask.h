// SPDX-License-Identifier: GPL-3.0-only
#pragma once

#include <QString>

#include "InstanceTask.h"

class BedrockInstanceCreationTask : public InstanceTask {
    Q_OBJECT

   public:
    explicit BedrockInstanceCreationTask(QString packageFamilyName,
                                         bool isUWP = true,
                                         bool isGDK = false,
                                         QString installPath = {});
    ~BedrockInstanceCreationTask() override = default;

    QString packageFamilyName() const { return m_packageFamilyName; }
    bool isUWP() const { return m_isUWP; }
    bool isGDK() const { return m_isGDK; }
    QString installPath() const { return m_installPath; }

   protected:
    void executeTask() override;

   private:
    QString m_packageFamilyName;
    bool m_isUWP = true;
    bool m_isGDK = false;
    QString m_installPath;
};
