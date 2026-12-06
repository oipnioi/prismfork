// SPDX-License-Identifier: GPL-3.0-only
#pragma once

#include <QString>
#include <QtGlobal>

namespace BedrockInjector {

bool grantUwpDllAccess(const QString& dllPath, QString* errorOut = nullptr);

bool injectDll(const QString& targetProcess,
               quint32 explicitPid,
               const QString& dllPath,
               quint32* injectedPidOut = nullptr,
               QString* errorOut = nullptr);

}  // namespace BedrockInjector
