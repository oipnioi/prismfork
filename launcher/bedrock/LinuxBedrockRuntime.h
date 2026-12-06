// SPDX-License-Identifier: GPL-3.0-only
#pragma once

#include <QString>

#include "tasks/Task.h"

class QNetworkAccessManager;

namespace LinuxBedrockRuntime {

QString protonDir(const QString& dataRoot);
QString umuDir(const QString& dataRoot);
QString xodusDir(const QString& dataRoot);
QString xodusHomeDir(const QString& dataRoot);
QString compatDataDir(const QString& dataRoot);
QString depsDir(const QString& dataRoot);

QString findProtonDir(const QString& dataRoot);
QString findUmuRun(const QString& dataRoot);
QString findXodusCli(const QString& dataRoot);

bool isRuntimeReady(const QString& dataRoot);
bool verifyFileSha256(const QString& filePath, const QString& expectedHex);

Task::Ptr createSetupTask(QNetworkAccessManager* network, const QString& dataRoot);

}  // namespace LinuxBedrockRuntime
