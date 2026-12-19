// SPDX-License-Identifier: GPL-3.0-only

#include "LinuxBedrockRuntime.h"

#include <QCryptographicHash>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QNetworkAccessManager>
#include <QProcess>
#include <QStandardPaths>
#include <QSysInfo>
#include <QUrl>

#include "FileSystem.h"
#include "net/Download.h"
#include "net/NetJob.h"
#include "tasks/SequentialTask.h"

namespace LinuxBedrockRuntime {

namespace {

inline constexpr auto kFilesBase = "https://github.com/Wyze3306/BedrockOnLinux/releases/download/files/";
inline constexpr auto kUmuUrl = "https://github.com/Open-Wine-Components/umu-launcher/releases/download/1.4.3/umu-launcher-1.4.3-zipapp.tar";
inline constexpr auto kUmuSha256 = "3f8fdc033f547afdb3408ea48ad07194769405148dcfa2b2f945b7fb368a33bb";
inline constexpr auto kGdkDepsBase = "https://github.com/minecraft-linux/mcpelauncher-gdk-dependencies/releases/download/v0.0.0/";
inline constexpr auto kCacertUrl = "https://curl.se/ca/cacert.pem";

QString effectiveRoot(const QString& dataRoot)
{
    return dataRoot.isEmpty() ? QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation) : dataRoot;
}

bool isArm64Host()
{
    return QSysInfo::currentCpuArchitecture().contains(QLatin1String("arm64"), Qt::CaseInsensitive) ||
           QSysInfo::currentCpuArchitecture().contains(QLatin1String("aarch64"), Qt::CaseInsensitive);
}

class ExtractTarTask : public Task {
    Q_OBJECT
   public:
    ExtractTarTask(QString archivePath, QString destDir, QString expectedSha256)
        : m_archivePath(std::move(archivePath)), m_destDir(std::move(destDir)), m_expectedSha256(std::move(expectedSha256))
    {}

   protected:
    void executeTask() override
    {
        if (!m_expectedSha256.isEmpty() && !verifyFileSha256(m_archivePath, m_expectedSha256)) {
            emitFailed(tr("SHA-256 verification failed for %1").arg(QFileInfo(m_archivePath).fileName()));
            return;
        }
        QDir().mkpath(m_destDir);
        auto* proc = new QProcess(this);
        m_proc = proc;
        connect(proc, &QProcess::errorOccurred, this, [this, proc](QProcess::ProcessError) {
            if (m_proc != proc)
                return;
            m_proc = nullptr;
            const QString err = proc->errorString();
            proc->deleteLater();
            emitFailed(tr("Failed to extract %1: %2").arg(QFileInfo(m_archivePath).fileName(), err));
        });
        connect(proc, QOverload<int, QProcess::ExitStatus>::of(&QProcess::finished), this,
                [this, proc](int exitCode, QProcess::ExitStatus exitStatus) {
                    if (m_proc != proc)
                        return;
                    m_proc = nullptr;
                    const QString stdErr = QString::fromUtf8(proc->readAllStandardError());
                    proc->deleteLater();
                    if (exitStatus != QProcess::NormalExit || exitCode != 0) {
                        emitFailed(tr("Failed to extract %1: %2").arg(QFileInfo(m_archivePath).fileName(), stdErr));
                        return;
                    }
                    QFile::remove(m_archivePath);
                    emitSucceeded();
                });
        proc->start(QStringLiteral("tar"), { QStringLiteral("-xf"), m_archivePath, QStringLiteral("-C"), m_destDir });
    }

    bool abort() override
    {
        if (m_proc) {
            auto* proc = m_proc;
            m_proc = nullptr;
            disconnect(proc, nullptr, this, nullptr);
            proc->kill();
            proc->deleteLater();
            emitAborted();
            return true;
        }
        return false;
    }

   private:
    QString m_archivePath;
    QString m_destDir;
    QString m_expectedSha256;
    QProcess* m_proc = nullptr;
};

}  // namespace

QString protonDir(const QString& dataRoot)
{
    return QDir(effectiveRoot(dataRoot)).filePath(QStringLiteral("bedrock/proton"));
}

QString umuDir(const QString& dataRoot)
{
    return QDir(effectiveRoot(dataRoot)).filePath(QStringLiteral("bedrock/umu"));
}

QString xodusDir(const QString& dataRoot)
{
    return QDir(effectiveRoot(dataRoot)).filePath(QStringLiteral("bedrock/xodus"));
}

QString xodusHomeDir(const QString& dataRoot)
{
    const QString path = QDir(effectiveRoot(dataRoot)).filePath(QStringLiteral("bedrock/xodus-home"));
    QDir().mkpath(path);
    return path;
}

QString compatDataDir(const QString& dataRoot)
{
    return QDir(effectiveRoot(dataRoot)).filePath(QStringLiteral("bedrock/compatdata"));
}

QString depsDir(const QString& dataRoot)
{
    return QDir(effectiveRoot(dataRoot)).filePath(QStringLiteral("bedrock/deps"));
}

QString findProtonDir(const QString& dataRoot)
{
    const QDir dir(protonDir(dataRoot));
    for (const QFileInfo& fi : dir.entryInfoList(QDir::Dirs | QDir::NoDotAndDotDot)) {
        const QFileInfo protonBin(QDir(fi.absoluteFilePath()).filePath(QStringLiteral("proton")));
        if (protonBin.exists() && protonBin.isExecutable())
            return fi.absoluteFilePath();
    }
    return {};
}

QString findUmuRun(const QString& dataRoot)
{
    const QFileInfo direct(QDir(umuDir(dataRoot)).filePath(QStringLiteral("umu-run")));
    if (direct.exists() && direct.isExecutable())
        return direct.absoluteFilePath();
    const QFileInfo nested(QDir(umuDir(dataRoot)).filePath(QStringLiteral("umu/umu-run")));
    if (nested.exists() && nested.isExecutable())
        return nested.absoluteFilePath();
    return {};
}

QString findXodusCli(const QString& dataRoot)
{
    const QFileInfo bin(QDir(xodusDir(dataRoot)).filePath(QStringLiteral("xodus-cli")));
    return (bin.exists() && bin.isExecutable()) ? bin.absoluteFilePath() : QString();
}

bool isRuntimeReady(const QString& dataRoot)
{
    return !findProtonDir(dataRoot).isEmpty() && !findUmuRun(dataRoot).isEmpty();
}

bool verifyFileSha256(const QString& filePath, const QString& expectedHex)
{
    QFile f(filePath);
    if (!f.open(QIODevice::ReadOnly))
        return false;
    QCryptographicHash hash(QCryptographicHash::Sha256);
    if (!hash.addData(&f))
        return false;
    return QString::fromLatin1(hash.result().toHex()).compare(expectedHex.trimmed(), Qt::CaseInsensitive) == 0;
}

Task::Ptr createSetupTask(QNetworkAccessManager* network, const QString& dataRoot)
{
    auto seq = makeShared<SequentialTask>(QObject::tr("Setup Linux Bedrock Runtime"));
    const QString cacheDir = QDir(effectiveRoot(dataRoot)).filePath(QStringLiteral("bedrock/cache"));
    QDir().mkpath(cacheDir);

    const bool arm64 = isArm64Host();
    const QString protonArchiveName =
        arm64 ? QStringLiteral("GDK-Proton-xuser-arm64ec-native1.tar.gz") : QStringLiteral("GDK-Proton-xuser-wow64-archs-native30.tar.gz");
    const QString protonSha = arm64 ? QStringLiteral("cafdfed7fab5ca0dff7d7e00cfc5e7bbb9aec25656a50dc92acdc4fcd499a118")
                                    : QStringLiteral("eb0c53d4722858f811c653cc5eff7f3c3aa23405566381fab6a7411a1fd701fa");
    const QString xodusArchiveName =
        arm64 ? QStringLiteral("xodus-cli-64d39eb87a56-p15-aarch64.tar.gz") : QStringLiteral("xodus-cli-64d39eb87a56-p15.tar.gz");
    const QString xodusSha = arm64 ? QStringLiteral("9720e533f3e464be4c58a92695a91f173f2515091f030cf2fdbfd07d7c02d4fe")
                                   : QStringLiteral("438a4b7189043b1a82a062ebd059fffedcc30741352ad8ddcb43ed1a03f5c42b");

    auto dlJob = makeShared<NetJob>(QObject::tr("Download Linux Bedrock Runtime"), network);

    if (findProtonDir(dataRoot).isEmpty()) {
        const QString dst = QDir(cacheDir).filePath(protonArchiveName);
        dlJob->addNetAction(Net::Download::makeFile(QUrl(QString::fromLatin1(kFilesBase) + protonArchiveName), dst));
        seq->addTask(dlJob);
        seq->addTask(makeShared<ExtractTarTask>(dst, protonDir(dataRoot), protonSha));
    }

    if (findUmuRun(dataRoot).isEmpty()) {
        auto umuDl = makeShared<NetJob>(QObject::tr("Download umu-launcher"), network);
        const QString dst = QDir(cacheDir).filePath(QStringLiteral("umu-launcher.tar"));
        umuDl->addNetAction(Net::Download::makeFile(QUrl(QString::fromLatin1(kUmuUrl)), dst));
        seq->addTask(umuDl);
        seq->addTask(makeShared<ExtractTarTask>(dst, umuDir(dataRoot), QString::fromLatin1(kUmuSha256)));
    }

    if (findXodusCli(dataRoot).isEmpty()) {
        auto xodusDl = makeShared<NetJob>(QObject::tr("Download xodus-cli"), network);
        const QString dst = QDir(cacheDir).filePath(xodusArchiveName);
        xodusDl->addNetAction(Net::Download::makeFile(QUrl(QString::fromLatin1(kFilesBase) + xodusArchiveName), dst));
        seq->addTask(xodusDl);
        seq->addTask(makeShared<ExtractTarTask>(dst, xodusDir(dataRoot), xodusSha));
    }

    const QString deps = depsDir(dataRoot);
    QDir().mkpath(deps);
    if (!QFileInfo::exists(QDir(deps).filePath(QStringLiteral("XCurl.dll"))) ||
        !QFileInfo::exists(QDir(deps).filePath(QStringLiteral("libHttpClient.GDK.dll"))) ||
        !QFileInfo::exists(QDir(deps).filePath(QStringLiteral("cacert.pem")))) {
        auto depsDl = makeShared<NetJob>(QObject::tr("Download GDK TLS dependencies"), network);
        depsDl->addNetAction(Net::Download::makeFile(QUrl(QString::fromLatin1(kGdkDepsBase) + QStringLiteral("XCurl.dll")),
                                                     QDir(deps).filePath(QStringLiteral("XCurl.dll"))));
        depsDl->addNetAction(Net::Download::makeFile(QUrl(QString::fromLatin1(kGdkDepsBase) + QStringLiteral("libHttpClient.GDK.dll")),
                                                     QDir(deps).filePath(QStringLiteral("libHttpClient.GDK.dll"))));
        depsDl->addNetAction(Net::Download::makeFile(QUrl(QString::fromLatin1(kCacertUrl)), QDir(deps).filePath(QStringLiteral("cacert.pem"))));
        seq->addTask(depsDl);
    }

    return seq;
}

}  // namespace LinuxBedrockRuntime

#include "LinuxBedrockRuntime.moc"
