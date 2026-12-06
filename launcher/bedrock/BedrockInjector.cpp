// SPDX-License-Identifier: GPL-3.0-only

#include "BedrockInjector.h"

#include <QDir>
#include <QFile>
#include <QFileInfo>

#ifdef Q_OS_WIN
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <aclapi.h>
#include <sddl.h>
#include <tlhelp32.h>
#include <vector>

#include "bedrock/BedrockLaunch.h"

namespace {

quint16 readPeMachine(const QString& dllPath, QString* errorOut)
{
    QFile f(dllPath);
    if (!f.open(QIODevice::ReadOnly)) {
        if (errorOut)
            *errorOut = QObject::tr("Cannot open DLL file: %1").arg(dllPath);
        return 0;
    }
    const QByteArray head = f.read(4096);
    if (head.size() < static_cast<qsizetype>(sizeof(IMAGE_DOS_HEADER))) {
        if (errorOut)
            *errorOut = QObject::tr("File is too small to be a valid DLL.");
        return 0;
    }
    const auto* dos = reinterpret_cast<const IMAGE_DOS_HEADER*>(head.constData());
    if (dos->e_magic != IMAGE_DOS_SIGNATURE || dos->e_lfanew < 0 ||
        dos->e_lfanew + static_cast<LONG>(sizeof(IMAGE_NT_HEADERS)) > head.size()) {
        if (errorOut)
            *errorOut = QObject::tr("Invalid PE/DLL header.");
        return 0;
    }
    const auto* nt = reinterpret_cast<const IMAGE_NT_HEADERS*>(head.constData() + dos->e_lfanew);
    if (nt->Signature != IMAGE_NT_SIGNATURE) {
        if (errorOut)
            *errorOut = QObject::tr("Invalid NT PE signature.");
        return 0;
    }
    return nt->FileHeader.Machine;
}

DWORD findPidByProcessName(const QString& processName)
{
    const QString target = processName.trimmed().isEmpty() ? QStringLiteral("Minecraft.Windows.exe") : processName.trimmed();
    if (target.compare(QLatin1String("Minecraft.Windows.exe"), Qt::CaseInsensitive) == 0) {
        const auto pids = BedrockLaunch::findRunningGamePids({});
        if (!pids.isEmpty())
            return static_cast<DWORD>(pids.first());
    }

    HANDLE snap = ::CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    if (snap == INVALID_HANDLE_VALUE)
        return 0;

    PROCESSENTRY32W entry{};
    entry.dwSize = sizeof(entry);
    const std::wstring targetW = target.toStdWString();
    DWORD found = 0;
    if (::Process32FirstW(snap, &entry)) {
        do {
            if (::_wcsicmp(entry.szExeFile, targetW.c_str()) == 0) {
                found = entry.th32ProcessID;
                break;
            }
        } while (::Process32NextW(snap, &entry));
    }
    ::CloseHandle(snap);
    return found;
}

}  // namespace
#endif

namespace BedrockInjector {

bool grantUwpDllAccess(const QString& dllPath, QString* errorOut)
{
#ifdef Q_OS_WIN
    const QString nativePath = QDir::toNativeSeparators(dllPath.trimmed());
    std::wstring pathW = nativePath.toStdWString();

    PACL oldDacl = nullptr;
    PSECURITY_DESCRIPTOR secDesc = nullptr;
    DWORD rc = ::GetNamedSecurityInfoW(pathW.data(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, nullptr, nullptr, &oldDacl, nullptr, &secDesc);
    if (rc != ERROR_SUCCESS) {
        if (errorOut)
            *errorOut = QObject::tr("GetNamedSecurityInfoW failed (error %1).").arg(rc);
        return false;
    }

    PSID sid = nullptr;
    if (!::ConvertStringSidToSidW(L"S-1-15-2-1", &sid)) {
        const DWORD err = ::GetLastError();
        if (secDesc)
            ::LocalFree(secDesc);
        if (errorOut)
            *errorOut = QObject::tr("ConvertStringSidToSidW(S-1-15-2-1) failed (error %1).").arg(err);
        return false;
    }

    EXPLICIT_ACCESSW ea{};
    ea.grfAccessPermissions = GENERIC_READ | GENERIC_EXECUTE;
    ea.grfAccessMode = GRANT_ACCESS;
    ea.grfInheritance = NO_INHERITANCE;
    ea.Trustee.TrusteeForm = TRUSTEE_IS_SID;
    ea.Trustee.TrusteeType = TRUSTEE_IS_WELL_KNOWN_GROUP;
    ea.Trustee.ptstrName = static_cast<LPWSTR>(sid);

    PACL newDacl = nullptr;
    rc = ::SetEntriesInAclW(1, &ea, oldDacl, &newDacl);
    if (rc == ERROR_SUCCESS) {
        rc = ::SetNamedSecurityInfoW(pathW.data(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, nullptr, nullptr, newDacl, nullptr);
    }

    if (newDacl)
        ::LocalFree(newDacl);
    if (sid)
        ::LocalFree(sid);
    if (secDesc)
        ::LocalFree(secDesc);

    if (rc != ERROR_SUCCESS) {
        if (errorOut)
            *errorOut = QObject::tr("Failed to apply UWP ACL to DLL (error %1).").arg(rc);
        return false;
    }
    return true;
#else
    Q_UNUSED(dllPath);
    if (errorOut)
        *errorOut = QObject::tr("Windows DLL injection is only supported on Windows.");
    return false;
#endif
}

bool injectDll(const QString& targetProcess,
               quint32 explicitPid,
               const QString& dllPath,
               quint32* injectedPidOut,
               QString* errorOut)
{
#ifdef Q_OS_WIN
    const QFileInfo fi(dllPath.trimmed());
    if (!fi.exists() || !fi.isFile() || fi.suffix().compare(QLatin1String("dll"), Qt::CaseInsensitive) != 0) {
        if (errorOut)
            *errorOut = QObject::tr("Invalid DLL path: %1").arg(dllPath);
        return false;
    }

    const quint16 machine = readPeMachine(fi.absoluteFilePath(), errorOut);
    if (machine == 0)
        return false;
    if (machine == IMAGE_FILE_MACHINE_I386) {
        if (errorOut)
            *errorOut = QObject::tr("32-bit (x86) DLLs cannot be injected into 64-bit Minecraft.Windows.exe.");
        return false;
    }

    const DWORD pid = explicitPid != 0 ? static_cast<DWORD>(explicitPid) : findPidByProcessName(targetProcess);
    if (pid == 0) {
        if (errorOut)
            *errorOut = QObject::tr("Target process '%1' is not running.")
                            .arg(targetProcess.trimmed().isEmpty() ? QStringLiteral("Minecraft.Windows.exe") : targetProcess.trimmed());
        return false;
    }

    HANDLE hProc = ::OpenProcess(
        PROCESS_CREATE_THREAD | PROCESS_VM_OPERATION | PROCESS_VM_WRITE | PROCESS_VM_READ | PROCESS_QUERY_INFORMATION, FALSE, pid);
    if (!hProc) {
        if (errorOut)
            *errorOut = QObject::tr("OpenProcess(PID %1) failed (error %2).").arg(pid).arg(::GetLastError());
        return false;
    }

    const std::wstring nativeDllW = QDir::toNativeSeparators(fi.absoluteFilePath()).toStdWString();
    const SIZE_T byteSize = (nativeDllW.size() + 1) * sizeof(wchar_t);
    LPVOID remoteMem = ::VirtualAllocEx(hProc, nullptr, byteSize, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
    if (!remoteMem) {
        const DWORD err = ::GetLastError();
        ::CloseHandle(hProc);
        if (errorOut)
            *errorOut = QObject::tr("VirtualAllocEx failed (error %1).").arg(err);
        return false;
    }

    if (!::WriteProcessMemory(hProc, remoteMem, nativeDllW.c_str(), byteSize, nullptr)) {
        const DWORD err = ::GetLastError();
        ::VirtualFreeEx(hProc, remoteMem, 0, MEM_RELEASE);
        ::CloseHandle(hProc);
        if (errorOut)
            *errorOut = QObject::tr("WriteProcessMemory failed (error %1).").arg(err);
        return false;
    }

    auto loadLibAddr = reinterpret_cast<LPTHREAD_START_ROUTINE>(
        ::GetProcAddress(::GetModuleHandleW(L"kernel32.dll"), "LoadLibraryW"));
    if (!loadLibAddr) {
        ::VirtualFreeEx(hProc, remoteMem, 0, MEM_RELEASE);
        ::CloseHandle(hProc);
        if (errorOut)
            *errorOut = QObject::tr("Failed to resolve kernel32!LoadLibraryW.");
        return false;
    }

    HANDLE hThread = ::CreateRemoteThread(hProc, nullptr, 0, loadLibAddr, remoteMem, 0, nullptr);
    if (!hThread) {
        const DWORD err = ::GetLastError();
        ::VirtualFreeEx(hProc, remoteMem, 0, MEM_RELEASE);
        ::CloseHandle(hProc);
        if (errorOut)
            *errorOut = QObject::tr("CreateRemoteThread failed (error %1).").arg(err);
        return false;
    }

    const DWORD waitRc = ::WaitForSingleObject(hThread, 15000);
    if (waitRc == WAIT_TIMEOUT) {
        ::CloseHandle(hThread);
        ::CloseHandle(hProc);
        if (errorOut)
            *errorOut = QObject::tr("Timed out waiting 15s for LoadLibraryW in PID %1.").arg(pid);
        return false;
    }

    DWORD exitCode = 0;
    const BOOL gotExit = ::GetExitCodeThread(hThread, &exitCode);
    ::CloseHandle(hThread);
    ::VirtualFreeEx(hProc, remoteMem, 0, MEM_RELEASE);
    ::CloseHandle(hProc);

    if (waitRc != WAIT_OBJECT_0 || !gotExit || exitCode == 0) {
        if (errorOut)
            *errorOut = QObject::tr("LoadLibraryW failed in PID %1 (wait=%2, exit=%3).").arg(pid).arg(waitRc).arg(exitCode);
        return false;
    }

    if (injectedPidOut)
        *injectedPidOut = static_cast<quint32>(pid);
    return true;
#else
    Q_UNUSED(targetProcess);
    Q_UNUSED(explicitPid);
    Q_UNUSED(dllPath);
    Q_UNUSED(injectedPidOut);
    if (errorOut)
        *errorOut = QObject::tr("Windows DLL injection is only supported on Windows.");
    return false;
#endif
}

}  // namespace BedrockInjector
