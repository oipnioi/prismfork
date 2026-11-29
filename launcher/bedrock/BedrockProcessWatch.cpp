// SPDX-License-Identifier: GPL-3.0-only

#include "BedrockProcessWatch.h"

#include "BaseInstance.h"
#include "bedrock/BedrockLaunch.h"
#include "bedrock/BedrockLaunchTask.h"

#ifdef Q_OS_WIN
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#endif

namespace {

constexpr int kPollIntervalMs = 250;
constexpr qint64 kStartupGraceMs = 15000;

}  // namespace

BedrockProcessWatch::BedrockProcessWatch(BedrockLaunchTask* parent) : LaunchStep(parent), m_bedrockTask(parent)
{
    m_pollTimer.setInterval(kPollIntervalMs);
    connect(&m_pollTimer, &QTimer::timeout, this, &BedrockProcessWatch::onPollTimer);
}

BedrockProcessWatch::~BedrockProcessWatch()
{
    m_pollTimer.stop();
    closeHandle();
}

void BedrockProcessWatch::closeHandle()
{
#ifdef Q_OS_WIN
    if (m_processHandle) {
        ::CloseHandle(static_cast<HANDLE>(m_processHandle));
        m_processHandle = nullptr;
    }
#else
    m_processHandle = nullptr;
#endif
    m_watchedPid = -1;
}

bool BedrockProcessWatch::attachToPid(qint64 pid)
{
    closeHandle();
#ifdef Q_OS_WIN
    if (pid <= 0)
        return false;

    // Microsoft Learn: SYNCHRONIZE for WaitForSingleObject + PROCESS_QUERY_LIMITED_INFORMATION for GetExitCodeProcess
    // (works across UWP/AppContainer boundaries where PROCESS_QUERY_INFORMATION can fail with ERROR_ACCESS_DENIED).
    // https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-openprocess
    HANDLE handle = ::OpenProcess(SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, FALSE, static_cast<DWORD>(pid));
    if (!handle)
        return false;

    m_processHandle = static_cast<void*>(handle);
    m_watchedPid = pid;
    return true;
#else
    Q_UNUSED(pid);
    return false;
#endif
}

void BedrockProcessWatch::executeTask()
{
#ifdef Q_OS_WIN
    if (!m_parent || !m_parent->baseInstance()) {
        emitFailed(tr("No Bedrock instance available for process monitoring."));
        return;
    }

    m_installLocation = m_bedrockTask ? m_bedrockTask->installLocation() : QString();
    const qint64 initialPid = m_parent->pid();

    if (!attachToPid(initialPid)) {
        const QList<qint64> running = BedrockLaunch::findRunningGamePids(m_installLocation);
        if (!running.isEmpty() && attachToPid(running.first())) {
            m_parent->setPid(m_watchedPid);
        }
    }

    if (!m_processHandle && m_installLocation.trimmed().isEmpty()) {
        m_parent->setPid(-1);
        m_parent->baseInstance()->setMinecraftRunning(false);
        emitFailed(tr("Unable to open Bedrock process handle (PID %1).").arg(initialPid));
        return;
    }

    if (m_processHandle) {
        setStatus(tr("Monitoring Minecraft Bedrock (PID %1)...").arg(m_watchedPid));
    } else {
        setStatus(tr("Waiting for Minecraft Bedrock process..."));
    }

    m_startupElapsed.start();
    m_pollTimer.start();
#else
    emitFailed(tr("Bedrock process monitoring is only supported on Windows."));
#endif
}

void BedrockProcessWatch::onPollTimer()
{
#ifdef Q_OS_WIN
    if (m_processHandle) {
        // Microsoft Learn: WaitForSingleObject(handle, 0) avoids STILL_ACTIVE (259) ambiguity;
        // only read GetExitCodeProcess after WAIT_OBJECT_0.
        // https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-waitforsingleobject
        // https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-getexitcodeprocess
        const DWORD wait = ::WaitForSingleObject(static_cast<HANDLE>(m_processHandle), 0);
        if (wait == WAIT_TIMEOUT)
            return;

        DWORD exitCode = 0;
        if (wait == WAIT_OBJECT_0) {
            if (!::GetExitCodeProcess(static_cast<HANDLE>(m_processHandle), &exitCode))
                exitCode = 0;
        } else {
            exitCode = 1;
        }

        closeHandle();

        // UWP activation broker/splash PID may exit while the main Minecraft.Windows.exe process continues.
        const QList<qint64> surviving = BedrockLaunch::findRunningGamePids(m_installLocation);
        if (!surviving.isEmpty() && attachToPid(surviving.first())) {
            m_parent->setPid(m_watchedPid);
            setStatus(tr("Monitoring Minecraft Bedrock (PID %1)...").arg(m_watchedPid));
            return;
        }

        m_pollTimer.stop();
        finishGame(static_cast<quint32>(exitCode));
        return;
    }

    const QList<qint64> pids = BedrockLaunch::findRunningGamePids(m_installLocation);
    if (!pids.isEmpty() && attachToPid(pids.first())) {
        m_parent->setPid(m_watchedPid);
        setStatus(tr("Monitoring Minecraft Bedrock (PID %1)...").arg(m_watchedPid));
        return;
    }

    if (m_startupElapsed.elapsed() >= kStartupGraceMs) {
        m_pollTimer.stop();
        m_parent->setPid(-1);
        if (auto* inst = m_parent->baseInstance())
            inst->setMinecraftRunning(false);
        emitFailed(tr("Timed out waiting for Minecraft Bedrock process."));
    }
#endif
}

void BedrockProcessWatch::finishGame(quint32 exitCode)
{
    m_parent->setPid(-1);
    if (auto* inst = m_parent->baseInstance())
        inst->setMinecraftRunning(false);

    emit logLine(QStringLiteral("Minecraft Bedrock exited with code %1.\n").arg(exitCode), MessageLevel::Launcher);

    if (exitCode == 0) {
        emitSucceeded();
    } else {
        emitFailed(tr("Minecraft Bedrock exited with code %1 (0x%2).").arg(exitCode).arg(QString::number(exitCode, 16)));
    }
}

bool BedrockProcessWatch::abort()
{
    if (!isRunning())
        return false;

    m_pollTimer.stop();

#ifdef Q_OS_WIN
    QList<qint64> targets = BedrockLaunch::findRunningGamePids(m_installLocation);
    if (m_watchedPid > 0 && !targets.contains(m_watchedPid))
        targets.prepend(m_watchedPid);

    for (const qint64 pid : targets) {
        if (pid <= 0)
            continue;
        HANDLE termHandle = ::OpenProcess(PROCESS_TERMINATE, FALSE, static_cast<DWORD>(pid));
        if (termHandle) {
            ::TerminateProcess(termHandle, 1);
            ::CloseHandle(termHandle);
        }
    }
#endif

    closeHandle();
    m_parent->setPid(-1);
    if (auto* inst = m_parent->baseInstance())
        inst->setMinecraftRunning(false);

    emitAborted();
    return true;
}
