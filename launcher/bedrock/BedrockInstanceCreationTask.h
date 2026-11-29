// SPDX-License-Identifier: GPL-3.0-only
#pragma once

#include <QString>

#include "InstanceTask.h"

class BedrockInstanceCreationTask : public InstanceTask {
    Q_OBJECT

   public:
    explicit BedrockInstanceCreationTask(QString packageFamilyName, bool isUWP = true, bool isGDK = false);
    ~BedrockInstanceCreationTask() override = default;

    QString packageFamilyName() const { return m_packageFamilyName; }
    bool isUWP() const { return m_isUWP; }
    bool isGDK() const { return m_isGDK; }

   protected:
    void executeTask() override;

   private:
    QString m_packageFamilyName;
    bool m_isUWP = true;
    bool m_isGDK = false;
};
