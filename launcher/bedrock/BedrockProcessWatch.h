// SPDX-License-Identifier: GPL-3.0-only

#pragma once

#include <QElapsedTimer>
#include <QString>
#include <QTimer>

#include "launch/LaunchStep.h"

class BedrockLaunchTask;

class BedrockProcessWatch : public LaunchStep {
    Q_OBJECT

   public:
    explicit BedrockProcessWatch(BedrockLaunchTask* parent, int startupGraceMs = 30000);
    ~BedrockProcessWatch() override;

    void executeTask() override;
    bool canAbort() const override { return true; }
    bool abort() override;

   private slots:
    void onPollTimer();

   private:
    bool attachToPid(qint64 pid);
    void closeHandle();
    void failWithLog(const QString& reason);
    void finishGame(quint32 exitCode);

    BedrockLaunchTask* m_bedrockTask = nullptr;
    QString m_installLocation;
    QTimer m_pollTimer;
    QElapsedTimer m_startupElapsed;
    qint64 m_watchedPid = -1;
    void* m_processHandle = nullptr;
    int m_startupGraceMs = 30000;
    bool m_attachedToGameProcess = false;
};
