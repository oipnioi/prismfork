// SPDX-License-Identifier: GPL-3.0-only

#include "BedrockProcessWatch.h"

#include <iterator>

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
#elif defined(Q_OS_MACOS) || defined(Q_OS_LINUX)
#include <cerrno>
#include <signal.h>
#include <sys/wait.h>
#endif

namespace {

constexpr int kPollIntervalMs = 250;

}  // namespace

BedrockProcessWatch::BedrockProcessWatch(BedrockLaunchTask* parent, int startupGraceMs)
    : LaunchStep(parent), m_bedrockTask(parent), m_startupGraceMs(startupGraceMs > 0 ? startupGraceMs : 30000)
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
    m_attachedToGameProcess = false;
}

void BedrockProcessWatch::failWithLog(const QString& reason)
{
    emit logLine(reason + QLatin1Char('\n'), MessageLevel::Error);
    emitFailed(reason);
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

    wchar_t pathBuf[1024]{};
    DWORD size = static_cast<DWORD>(std::size(pathBuf));
    if (::QueryFullProcessImageNameW(handle, 0, pathBuf, &size) && size > 0) {
        const QString exePath = QString::fromWCharArray(pathBuf, static_cast<qsizetype>(size));
        m_attachedToGameProcess = BedrockLaunch::isMinecraftExecutable(exePath);
    }

    m_processHandle = static_cast<void*>(handle);
    m_watchedPid = pid;
    return true;
#elif defined(Q_OS_MACOS) || defined(Q_OS_LINUX)
    if (pid <= 0)
        return false;
    m_watchedPid = pid;
    m_attachedToGameProcess = true;
    return true;
#else
    Q_UNUSED(pid);
    return false;
#endif
}

void BedrockProcessWatch::executeTask()
{
#if defined(Q_OS_WIN) || defined(Q_OS_MACOS) || defined(Q_OS_LINUX)
    if (!m_parent || !m_parent->baseInstance()) {
        failWithLog(tr("No Bedrock instance available for process monitoring."));
        return;
    }

    m_installLocation = m_bedrockTask ? m_bedrockTask->installLocation() : QString();
    const qint64 initialPid = m_parent->pid();

#ifdef Q_OS_WIN
    if (!attachToPid(initialPid)) {
        const QList<qint64> running = BedrockLaunch::findRunningGamePids(m_installLocation);
        if (!running.isEmpty() && attachToPid(running.first())) {
            m_parent->setPid(m_watchedPid);
        }
    }
#else
    if (!attachToPid(initialPid)) {
        failWithLog(tr("No running Bedrock process PID available to monitor."));
        return;
    }
#endif

    if (m_watchedPid > 0) {
        setStatus(tr("Monitoring Minecraft Bedrock (PID %1)...").arg(m_watchedPid));
        emit logLine(QStringLiteral("Monitoring Minecraft Bedrock process (PID: %1).\n").arg(m_watchedPid), MessageLevel::Launcher);
    } else {
        setStatus(tr("Waiting for Minecraft Bedrock process..."));
    }

    m_startupElapsed.start();
    m_pollTimer.start();
#else
    failWithLog(tr("Bedrock process monitoring is not supported on this platform."));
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

        const bool wasGameProcess = m_attachedToGameProcess;
        closeHandle();

        // UWP activation broker/splash PID may exit while the main Minecraft.Windows.exe process continues.
        const QList<qint64> surviving = BedrockLaunch::findRunningGamePids(m_installLocation);
        if (!surviving.isEmpty() && attachToPid(surviving.first())) {
            m_parent->setPid(m_watchedPid);
            m_attachedToGameProcess = true;
            setStatus(tr("Monitoring Minecraft Bedrock (PID %1)...").arg(m_watchedPid));
            return;
        }

        if (!wasGameProcess && exitCode == 0 && m_startupElapsed.elapsed() < m_startupGraceMs) {
            // Transient UWP/GDK activation helper exited before Minecraft.Windows.exe spawned; keep polling.
            m_parent->setPid(-1);
            setStatus(tr("Waiting for Minecraft Bedrock process..."));
            return;
        }

        m_pollTimer.stop();
        finishGame(static_cast<quint32>(exitCode));
        return;
    }

    const QList<qint64> pids = BedrockLaunch::findRunningGamePids(m_installLocation);
    if (!pids.isEmpty() && attachToPid(pids.first())) {
        m_parent->setPid(m_watchedPid);
        m_attachedToGameProcess = true;
        setStatus(tr("Monitoring Minecraft Bedrock (PID %1)...").arg(m_watchedPid));
        emit logLine(QStringLiteral("Monitoring Minecraft Bedrock process (PID: %1).\n").arg(m_watchedPid), MessageLevel::Launcher);
        return;
    }

    if (m_startupElapsed.elapsed() >= m_startupGraceMs) {
        m_pollTimer.stop();
        m_parent->setPid(-1);
        if (auto* inst = m_parent->baseInstance())
            inst->setMinecraftRunning(false);
        failWithLog(tr("Timed out waiting for Minecraft Bedrock process."));
    }
#elif defined(Q_OS_MACOS) || defined(Q_OS_LINUX)
    if (m_watchedPid <= 0) {
        m_pollTimer.stop();
        finishGame(0);
        return;
    }
    int status = 0;
    const pid_t res = ::waitpid(static_cast<pid_t>(m_watchedPid), &status, WNOHANG);
    if (res == 0)
        return;
    if (res < 0) {
        const int killRes = ::kill(static_cast<pid_t>(m_watchedPid), 0);
        if (killRes == 0 || errno == EPERM)
            return;
    }

    m_pollTimer.stop();
    quint32 code = 0;
    if (res > 0) {
        if (WIFEXITED(status))
            code = static_cast<quint32>(WEXITSTATUS(status));
        else if (WIFSIGNALED(status))
            code = static_cast<quint32>(128 + WTERMSIG(status));
    }
    closeHandle();
    finishGame(code);
#endif
}

void BedrockProcessWatch::finishGame(quint32 exitCode)
{
    m_parent->setPid(-1);
    if (auto* inst = m_parent->baseInstance())
        inst->setMinecraftRunning(false);

    if (exitCode == 0) {
        emit logLine(QStringLiteral("Minecraft Bedrock exited with code %1.\n").arg(exitCode), MessageLevel::Launcher);
        emitSucceeded();
    } else {
        failWithLog(tr("Minecraft Bedrock exited with code %1 (0x%2).").arg(exitCode).arg(QString::number(exitCode, 16)));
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
#elif defined(Q_OS_MACOS) || defined(Q_OS_LINUX)
    if (m_watchedPid > 0) {
        if (::kill(-static_cast<pid_t>(m_watchedPid), SIGTERM) != 0)
            ::kill(static_cast<pid_t>(m_watchedPid), SIGTERM);
    }
#endif

    closeHandle();
    m_parent->setPid(-1);
    if (auto* inst = m_parent->baseInstance())
        inst->setMinecraftRunning(false);

    emitAborted();
    return true;
}
