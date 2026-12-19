// SPDX-License-Identifier: GPL-3.0-only

#include "BedrockInstanceCreationTask.h"

#include <QCryptographicHash>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QFutureWatcher>
#include <QtConcurrent>
#include <QNetworkAccessManager>
#include <QProcess>
#include <QRegularExpression>
#include <QStandardPaths>
#include <QUuid>
#include <QXmlStreamReader>
#include <memory>
#include <utility>

#include "FileSystem.h"
#include "archive/ExtractZipTask.h"
#include "bedrock/BedrockInstance.h"
#include "net/ChecksumValidator.h"
#include "net/Download.h"
#include "net/RawHeaderProxy.h"
#include "net/Upload.h"
#include "settings/INISettingsObject.h"

namespace {

inline constexpr auto kWindowsUpdateEndpoint = "https://fe3.delivery.mp.microsoft.com/ClientWebService/client.asmx";

QString escapePowerShellSingleQuoted(QString value)
{
    return value.replace(QLatin1Char('\''), QStringLiteral("''"));
}

bool fileMatchesDigest(const QString& path, QCryptographicHash::Algorithm algo, const QByteArray& expectedDigest)
{
    if (expectedDigest.isEmpty())
        return false;
    QFile f(path);
    if (!f.exists() || f.size() <= 0 || !f.open(QIODevice::ReadOnly))
        return false;
    QCryptographicHash hasher(algo);
    if (!hasher.addData(&f))
        return false;
    return hasher.result() == expectedDigest;
}

bool findFileCaseInsensitive(const QString& dirPath, const QString& fileName, QString* outPath = nullptr)
{
    const QDir dir(dirPath);
    if (!dir.exists())
        return false;
    const QFileInfo direct(dir.filePath(fileName));
    if (direct.exists() && direct.isFile()) {
        if (outPath)
            *outPath = direct.filePath();
        return true;
    }
    for (const QFileInfo& fi : dir.entryInfoList(QDir::Files | QDir::NoDotAndDotDot)) {
        if (fi.fileName().compare(fileName, Qt::CaseInsensitive) == 0) {
            if (outPath)
                *outPath = fi.filePath();
            return true;
        }
    }
    return false;
}

void removeAppxPackagingMetadata(const QString& dirPath)
{
    static constexpr const char* kMetadataFiles[] = {
        "AppxSignature.p7x",
        "AppxBlockMap.xml",
        "[Content_Types].xml",
        "AppxMetadata/CodeIntegrity.cat",
    };
    const QDir dir(dirPath);
    for (const char* rel : kMetadataFiles) {
        const QString full = dir.filePath(QString::fromLatin1(rel));
        if (QFileInfo::exists(full))
            QFile::remove(full);
    }
}

QString sanitizeFolderSegment(QString raw)
{
    static const QRegularExpression kInvalid(QStringLiteral("[<>:\"/\\\\|?*\\s]+"));
    raw = raw.trimmed().replace(kInvalid, QStringLiteral("-"));
    while (raw.endsWith(QLatin1Char('.')))
        raw.chop(1);
    return raw.isEmpty() ? QStringLiteral("unknown") : raw;
}

}  // namespace

BedrockInstanceCreationTask::BedrockInstanceCreationTask(QString packageFamilyName, bool isUWP, bool isGDK, QString installPath)
    : InstanceTask()
    , m_packageFamilyName(std::move(packageFamilyName))
    , m_isUWP(isUWP)
    , m_isGDK(isGDK)
    , m_installPath(std::move(installPath))
{}

BedrockInstanceCreationTask::~BedrockInstanceCreationTask()
{
    if (m_activeSubTask) {
        disconnect(m_activeSubTask.get(), nullptr, this, nullptr);
        m_activeSubTask->abort();
        m_activeSubTask.reset();
    }
    if (m_activeProcess) {
        disconnect(m_activeProcess, nullptr, this, nullptr);
        m_activeProcess->kill();
        m_activeProcess->deleteLater();
    }
}

void BedrockInstanceCreationTask::setPackageToInstall(BedrockVersionPtr package)
{
    m_installPackage = std::move(package);
    setAbortable(canAbort());
}

void BedrockInstanceCreationTask::setNetwork(QNetworkAccessManager* network)
{
    m_network = network;
}

void BedrockInstanceCreationTask::setDataRoot(const QString& dataRoot)
{
    m_dataRoot = dataRoot.trimmed();
}

bool BedrockInstanceCreationTask::canAbort() const
{
    return m_installPackage && !m_installPackage->isInstalled;
}

bool BedrockInstanceCreationTask::abort()
{
    if (!canAbort())
        return false;
    emitAborted();
    if (m_activeSubTask) {
        m_activeSubTask->abort();
    }
    if (m_activeProcess && m_activeProcess->state() != QProcess::NotRunning) {
        m_activeProcess->kill();
    }
    return true;
}

QByteArray BedrockInstanceCreationTask::buildWindowsUpdateSoapRequest(const QString& updateId, const QDateTime& utcNow)
{
    // Wire contract ported from LeviLauncher-1.1.0/internal/uwpdownload/resolve.go
    const QString created = utcNow.toUTC().toString(Qt::ISODate);
    const QString expires = utcNow.toUTC().addSecs(300).toString(Qt::ISODate);
    const QString messageId = QUuid::createUuid().toString(QUuid::WithoutBraces);
    const QString escapedId = updateId.trimmed().toHtmlEscaped();

    return QStringLiteral(
               "<s:Envelope xmlns:s=\"http://www.w3.org/2003/05/soap-envelope\" "
               "xmlns:a=\"http://www.w3.org/2005/08/addressing\" "
               "xmlns:u=\"http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-wssecurity-utility-1.0.xsd\">"
               "<s:Header>"
               "<a:Action s:mustUnderstand=\"1\">http://www.microsoft.com/SoftwareDistribution/Server/ClientWebService/GetExtendedUpdateInfo2</a:Action>"
               "<a:MessageID>urn:uuid:%1</a:MessageID>"
               "<a:To>%2</a:To>"
               "<o:Security s:mustUnderstand=\"1\" xmlns:o=\"http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-wssecurity-secext-1.0.xsd\">"
               "<u:Timestamp><u:Created>%3</u:Created><u:Expires>%4</u:Expires></u:Timestamp>"
               "<t:WindowsUpdateTicketsToken xmlns:t=\"http://schemas.microsoft.com/msus/2014/10/WindowsUpdateAuthorization\" u:id=\"ClientMSA\">"
               "<t:TicketType Name=\"AAD\" Version=\"1.0\" Policy=\"MBI_SSL\"/>"
               "</t:WindowsUpdateTicketsToken>"
               "</o:Security>"
               "</s:Header>"
               "<s:Body><GetExtendedUpdateInfo2 xmlns=\"http://www.microsoft.com/SoftwareDistribution/Server/ClientWebService\">"
               "<protocolVersion>1.81</protocolVersion>"
               "<updateIDs><UpdateIdentity><UpdateID>%5</UpdateID><RevisionNumber>1</RevisionNumber></UpdateIdentity></updateIDs>"
               "<infoTypes><XmlUpdateFragmentType>FileUrl</XmlUpdateFragmentType></infoTypes>"
               "</GetExtendedUpdateInfo2></s:Body>"
               "</s:Envelope>")
        .arg(messageId, QLatin1String(kWindowsUpdateEndpoint), created, expires, escapedId)
        .toUtf8();
}

BedrockInstanceCreationTask::UwpResolvedPackage BedrockInstanceCreationTask::parseWindowsUpdateLocation(const QByteArray& xml)
{
    QXmlStreamReader reader(xml);
    bool inFileLocation = false;
    QString currentUrl;
    QString currentDigest;

    while (!reader.atEnd()) {
        const auto token = reader.readNext();
        if (token == QXmlStreamReader::StartElement) {
            if (reader.name() == QLatin1String("FileLocation")) {
                inFileLocation = true;
                currentUrl.clear();
                currentDigest.clear();
            } else if (inFileLocation && reader.name() == QLatin1String("Url")) {
                currentUrl = reader.readElementText().trimmed();
            } else if (inFileLocation && reader.name() == QLatin1String("FileDigest")) {
                currentDigest = reader.readElementText().trimmed();
            }
        } else if (token == QXmlStreamReader::EndElement && reader.name() == QLatin1String("FileLocation")) {
            inFileLocation = false;
            const QUrl url(currentUrl);
            const QByteArray digest = QByteArray::fromBase64(currentDigest.toLatin1());
            if (url.isValid() && (url.scheme() == QLatin1String("http") || url.scheme() == QLatin1String("https")) &&
                url.port() == -1 && url.userInfo().isEmpty() &&
                url.host().compare(QLatin1String("tlu.dl.delivery.mp.microsoft.com"), Qt::CaseInsensitive) == 0 &&
                (digest.size() == 20 || digest.size() == 32)) {
                return { url, digest };
            }
        }
    }
    return {};
}

QString BedrockInstanceCreationTask::selectBundlePayloadAppx(const QString& bundleManifestPath)
{
    QFile file(bundleManifestPath);
    if (!file.open(QIODevice::ReadOnly))
        return {};

    QXmlStreamReader reader(&file);
    QString x64Candidate;
    QString x86Candidate;
    QString fallbackCandidate;

    while (!reader.atEnd()) {
        if (reader.readNext() == QXmlStreamReader::StartElement && reader.name() == QLatin1String("Package")) {
            const auto attrs = reader.attributes();
            const QString type = attrs.value(QLatin1String("Type")).toString().trimmed();
            const QString arch = attrs.value(QLatin1String("Architecture")).toString().trimmed();
            const QString fileName = QDir::fromNativeSeparators(attrs.value(QLatin1String("FileName")).toString().trimmed());
            if (type.compare(QLatin1String("application"), Qt::CaseInsensitive) != 0 || fileName.isEmpty())
                continue;
            if (fileName.startsWith(QLatin1Char('/')) || fileName.contains(QLatin1String("..")))
                continue;

            if (arch.compare(QLatin1String("x64"), Qt::CaseInsensitive) == 0 && x64Candidate.isEmpty())
                x64Candidate = fileName;
            else if (arch.compare(QLatin1String("x86"), Qt::CaseInsensitive) == 0 && x86Candidate.isEmpty())
                x86Candidate = fileName;
            else if (fallbackCandidate.isEmpty())
                fallbackCandidate = fileName;
        }
    }

    if (!x64Candidate.isEmpty())
        return x64Candidate;
    if (!x86Candidate.isEmpty())
        return x86Candidate;
    return fallbackCandidate;
}

bool BedrockInstanceCreationTask::finishWritingInstance()
{
    setStatus(tr("Creating Bedrock instance..."));

    if (m_stagingPath.isEmpty()) {
        emitFailed(tr("Staging path is empty."));
        return false;
    }

    const QString family = m_packageFamilyName.trimmed();
    if (family.isEmpty()) {
        emitFailed(tr("PackageFamilyName cannot be empty."));
        return false;
    }

    if (!FS::ensureFolderPathExists(m_stagingPath)) {
        emitFailed(tr("Failed to create staging directory."));
        return false;
    }

    auto settings = std::make_unique<INISettingsObject>(FS::PathCombine(m_stagingPath, QStringLiteral("instance.cfg")));
    BedrockInstance instance(m_globalSettings, std::move(settings), m_stagingPath);
    instance.setName(name());
    instance.setIconKey(m_instIcon.isEmpty() ? QStringLiteral("bedrock") : m_instIcon);
    instance.setPackageFamilyName(family);
    instance.setInstallPath(m_installPath.trimmed());
    instance.setIsUWP(m_isUWP);
    instance.setIsGDK(m_isGDK);
    instance.saveNow();
    return true;
}

void BedrockInstanceCreationTask::executeTask()
{
    if (m_stagingPath.isEmpty()) {
        emitFailed(tr("Staging path is empty."));
        return;
    }
    if (m_packageFamilyName.trimmed().isEmpty()) {
        emitFailed(tr("PackageFamilyName cannot be empty."));
        return;
    }

    if (!m_installPackage || m_installPackage->isInstalled) {
        if (finishWritingInstance())
            emitSucceeded();
        return;
    }

#if !defined(Q_OS_WIN) && !defined(Q_OS_MACOS) && !defined(Q_OS_LINUX)
    emitFailed(tr("Downloading and installing Minecraft Bedrock packages is not supported on this platform."));
    return;
#endif
#ifdef Q_OS_LINUX
    if (m_installPackage->isUWP) {
        emitFailed(tr("UWP .appx installation is only supported on Windows/macOS; select a GDK version on Linux."));
        return;
    }
#endif

    if (!m_network) {
        m_ownedNetwork = new QNetworkAccessManager(this);
        m_network = m_ownedNetwork;
    }

    if (m_installPackage->isUWP) {
        startUwpDownloadAndInstall();
    } else if (m_installPackage->isGDK) {
        startGdkDownloadAndInstall();
    } else {
        emitFailed(tr("Unsupported Bedrock package type."));
    }
}

void BedrockInstanceCreationTask::startUwpDownloadAndInstall()
{
    if (m_installPackage->updateId.trimmed().isEmpty()) {
        emitFailed(tr("Selected UWP version has no Microsoft Update package ID."));
        return;
    }

    const QString verStr = m_installPackage->name();
    const QString channel = m_installPackage->channel.isEmpty() ? QStringLiteral("Release") : m_installPackage->channel;
    setStatus(tr("Resolving download URL for Minecraft Bedrock %1 (%2)...").arg(verStr, channel));
    setProgress(5, 100);

    const QByteArray soapBody = buildWindowsUpdateSoapRequest(m_installPackage->updateId);
    auto [upload, responseBuf] = Net::Upload::makeByteArray(QUrl(QLatin1String(kWindowsUpdateEndpoint)), soapBody);
    upload->setNetwork(m_network);
    upload->addHeaderProxy(std::make_unique<Net::RawHeaderProxy>(QList<Net::HeaderPair>{
        { "Content-Type", "application/soap+xml; charset=utf-8" },
        { "User-Agent", "Windows-Update-Agent/10.0.19041.2546 Client-Protocol/1.81" },
    }));

    m_activeSubTask = upload;
    connect(upload.get(), &Task::finished, this, [this, rawUpload = upload.get(), responseBuf, verStr, channel]() {
        m_activeSubTask.reset();
        if (getState() == State::AbortedByUser)
            return;

        if (!rawUpload->wasSuccessful() || !responseBuf || responseBuf->isEmpty()) {
            emitFailed(tr("Failed to query Microsoft Update for Bedrock %1: %2").arg(verStr, rawUpload->failReason()));
            return;
        }

        const UwpResolvedPackage resolved = parseWindowsUpdateLocation(*responseBuf);
        if (!resolved.url.isValid()) {
            emitFailed(tr("Microsoft Update returned no usable CDN package URL for Bedrock %1.").arg(verStr));
            return;
        }

        const QString baseData =
            m_dataRoot.isEmpty() ? QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation) : m_dataRoot;
        const QString installersDir = QDir(baseData).filePath(QStringLiteral("bedrock/installers"));
        if (!FS::ensureFolderPathExists(installersDir)) {
            emitFailed(tr("Failed to create Bedrock installers directory."));
            return;
        }

        const QString fileName = QStringLiteral("Minecraft-UWP-%1-%2.appx")
                                     .arg(sanitizeFolderSegment(channel), sanitizeFolderSegment(verStr));
        const QString appxPath = QDir(installersDir).filePath(fileName);
        const QCryptographicHash::Algorithm hashAlgo =
            (resolved.digest.size() == 32) ? QCryptographicHash::Sha256 : QCryptographicHash::Sha1;

        downloadFileWithChecksum(
            resolved.url,
            appxPath,
            hashAlgo,
            resolved.digest,
            tr("Downloading Minecraft Bedrock %1 (%2)...").arg(verStr, channel),
            [this, appxPath]() { extractAndRegisterUwp(appxPath); },
            [this](const QString& err) { emitFailed(err); });
    });
    upload->start();
}

void BedrockInstanceCreationTask::downloadFileWithChecksum(const QUrl& url,
                                                           const QString& finalPath,
                                                           QCryptographicHash::Algorithm algo,
                                                           const QByteArray& expectedDigest,
                                                           const QString& label,
                                                           std::function<void()> onSuccess,
                                                           std::function<void(const QString&)> onError)
{
    if (!expectedDigest.isEmpty() && fileMatchesDigest(finalPath, algo, expectedDigest)) {
        setStatus(tr("Using already downloaded package: %1").arg(QFileInfo(finalPath).fileName()));
        onSuccess();
        return;
    }

    const QString partPath = finalPath + QStringLiteral(".part");
    QFile::remove(partPath);

    setStatus(label);
    auto dl = Net::Download::makeFile(url, partPath);
    dl->setNetwork(m_network);
    if (!expectedDigest.isEmpty())
        dl->addValidator(new Net::ChecksumValidator(algo, expectedDigest));

    m_activeSubTask = dl;
    connect(dl.get(), &Task::progress, this, [this](qint64 current, qint64 total) {
        if (total > 0)
            setProgress(current, total);
    });
    connect(dl.get(), &Task::finished, this, [this, rawDl = dl.get(), partPath, finalPath, onSuccess, onError]() {
        m_activeSubTask.reset();
        if (getState() == State::AbortedByUser) {
            QFile::remove(partPath);
            return;
        }
        if (!rawDl->wasSuccessful()) {
            QFile::remove(partPath);
            onError(tr("Package download failed: %1").arg(rawDl->failReason()));
            return;
        }
        QFile::remove(finalPath);
        if (!QFile::rename(partPath, finalPath)) {
            QFile::remove(partPath);
            onError(tr("Failed to finalize downloaded package at %1").arg(finalPath));
            return;
        }
        onSuccess();
    });
    dl->start();
}

void BedrockInstanceCreationTask::extractUwpArchive(const QString& archivePath,
                                                    const QString& destDir,
                                                    std::function<void()> onExtracted)
{
    if (!FS::ensureFolderPathExists(destDir)) {
        emitFailed(tr("Failed to create target directory: %1").arg(destDir));
        return;
    }

    setStatus(tr("Extracting %1...").arg(QFileInfo(archivePath).fileName()));
    auto extractTask = makeShared<MMCZip::ExtractZipTask>(archivePath, QDir(destDir));
    m_activeSubTask = extractTask;
    connect(extractTask.get(), &Task::progress, this, [this](qint64 current, qint64 total) {
        if (total > 0)
            setProgress(current, total);
    });
    connect(extractTask.get(), &Task::finished, this, [this, rawTask = extractTask.get(), onExtracted]() {
        m_activeSubTask.reset();
        if (getState() == State::AbortedByUser)
            return;
        if (!rawTask->wasSuccessful()) {
            emitFailed(tr("Failed to extract UWP package: %1").arg(rawTask->failReason()));
            return;
        }
        onExtracted();
    });
    extractTask->start();
}

void BedrockInstanceCreationTask::extractAndRegisterUwp(const QString& installerPath)
{
    const QString verStr = m_installPackage->name();
    const QString channel = m_installPackage->channel.isEmpty() ? QStringLiteral("Release") : m_installPackage->channel;
    const QString baseData =
        m_dataRoot.isEmpty() ? QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation) : m_dataRoot;
    const QString installDir = QDir(baseData).filePath(
        QStringLiteral("bedrock/versions/%1-%2-uwp").arg(sanitizeFolderSegment(channel), sanitizeFolderSegment(verStr)));

    auto registerExtractedDir = [this, installDir]() {
        removeAppxPackagingMetadata(installDir);

        QString exePath;
        QString manifestPath;
        if (!findFileCaseInsensitive(installDir, QStringLiteral("Minecraft.Windows.exe"), &exePath) ||
            !findFileCaseInsensitive(installDir, QStringLiteral("AppxManifest.xml"), &manifestPath)) {
            emitFailed(tr("Extracted package at %1 is missing Minecraft.Windows.exe or AppxManifest.xml.").arg(installDir));
            return;
        }

#ifdef Q_OS_MACOS
        m_installPath = installDir;
        m_isUWP = false;
        m_isGDK = true;
        if (finishWritingInstance())
            emitSucceeded();
        return;
#endif
        const QString pkgName = escapePowerShellSingleQuoted(
            m_packageFamilyName.contains(QLatin1Char('_'))
                ? m_packageFamilyName.left(m_packageFamilyName.indexOf(QLatin1Char('_'))).trimmed()
                : (m_packageFamilyName.trimmed().isEmpty() ? QStringLiteral("Microsoft.MinecraftUWP") : m_packageFamilyName.trimmed()));
        const QString escapedManifest = escapePowerShellSingleQuoted(QDir::toNativeSeparators(manifestPath));
        const QString psScript = QStringLiteral(
            "$ErrorActionPreference = 'Stop'; "
            "try { Add-AppxPackage -ForceApplicationShutdown -ForceUpdateFromAnyVersion -Register '%1' } "
            "catch { "
            "  $msg = $_.Exception.Message; "
            "  if ($msg -match '0x80073CFB|0x80073D06') { "
            "    $devPkg = Get-AppxPackage -Name '%2' -ErrorAction SilentlyContinue | Where-Object { $_.IsDevelopmentMode } | Select-Object -First 1; "
            "    if ($devPkg) { "
            "      $oldManifest = if ($devPkg.InstallLocation) { Join-Path $devPkg.InstallLocation 'AppxManifest.xml' } else { $null }; "
            "      Remove-AppxPackage -Package $devPkg.PackageFullName -PreserveApplicationData -ErrorAction Stop; "
            "      try { Add-AppxPackage -ForceApplicationShutdown -ForceUpdateFromAnyVersion -Register '%1' } "
            "      catch { "
            "        if ($oldManifest -and (Test-Path -LiteralPath $oldManifest)) { "
            "          Add-AppxPackage -ForceApplicationShutdown -ForceUpdateFromAnyVersion -Register $oldManifest -ErrorAction SilentlyContinue "
            "        } "
            "        throw "
            "      } "
            "    } else { throw } "
            "  } else { throw } "
            "}")
            .arg(escapedManifest, pkgName);

        runPowerShellAppxCommand(
            psScript,
            tr("Registering Minecraft Bedrock package with Windows..."),
            [this, installDir]() {
                m_installPath = installDir;
                m_isUWP = true;
                m_isGDK = false;
                if (finishWritingInstance())
                    emitSucceeded();
            },
            [this](const QString& err) { emitFailed(err); });
    };

    if (findFileCaseInsensitive(installDir, QStringLiteral("Minecraft.Windows.exe")) &&
        findFileCaseInsensitive(installDir, QStringLiteral("AppxManifest.xml"))) {
        registerExtractedDir();
        return;
    }

    const QString stageDir = installDir + QStringLiteral(".staging");
    QDir(stageDir).removeRecursively();

    extractUwpArchive(installerPath, stageDir, [this, stageDir, installDir, registerExtractedDir]() {
        const QString bundleManifest = QDir(stageDir).filePath(QStringLiteral("AppxMetadata/AppxBundleManifest.xml"));
        if (!QFileInfo::exists(bundleManifest)) {
            QDir(installDir).removeRecursively();
            if (!QDir().rename(stageDir, installDir)) {
                emitFailed(tr("Failed to finalize extracted package folder at %1").arg(installDir));
                return;
            }
            registerExtractedDir();
            return;
        }

        const QString relAppx = selectBundlePayloadAppx(bundleManifest);
        if (relAppx.isEmpty()) {
            QDir(stageDir).removeRecursively();
            emitFailed(tr("AppxBundle does not contain an x64 or x86 application payload."));
            return;
        }
        const QString nestedAppx = QDir(stageDir).filePath(relAppx);
        if (!QFileInfo::exists(nestedAppx)) {
            QDir(stageDir).removeRecursively();
            emitFailed(tr("AppxBundle payload missing: %1").arg(relAppx));
            return;
        }

        const QString innerStageDir = installDir + QStringLiteral(".inner");
        QDir(innerStageDir).removeRecursively();
        extractUwpArchive(nestedAppx, innerStageDir, [this, stageDir, innerStageDir, installDir, registerExtractedDir]() {
            QDir(stageDir).removeRecursively();
            QDir(installDir).removeRecursively();
            if (!QDir().rename(innerStageDir, installDir)) {
                QDir(innerStageDir).removeRecursively();
                emitFailed(tr("Failed to finalize extracted UWP folder at %1").arg(installDir));
                return;
            }
            registerExtractedDir();
        });
    });
}

void BedrockInstanceCreationTask::startGdkDownloadAndInstall()
{
    if (m_installPackage->downloadUrls.isEmpty()) {
        emitFailed(tr("Selected GDK version has no download mirrors available."));
        return;
    }

    const QString verStr = m_installPackage->name();
    const QString channel = m_installPackage->channel.isEmpty() ? QStringLiteral("Release") : m_installPackage->channel;
    const QString baseData =
        m_dataRoot.isEmpty() ? QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation) : m_dataRoot;
    const QString installersDir = QDir(baseData).filePath(QStringLiteral("bedrock/installers"));
    if (!FS::ensureFolderPathExists(installersDir)) {
        emitFailed(tr("Failed to create Bedrock installers directory."));
        return;
    }

    const QString msixvcPath = QDir(installersDir)
                                   .filePath(QStringLiteral("%1 %2.msixvc")
                                                 .arg(sanitizeFolderSegment(channel), sanitizeFolderSegment(verStr)));
    downloadGdkMirror(0, msixvcPath);
}

void BedrockInstanceCreationTask::downloadGdkMirror(int index, const QString& finalMsixvcPath)
{
    if (getState() == State::AbortedByUser)
        return;

    if (index >= m_installPackage->downloadUrls.size()) {
        emitFailed(tr("All GDK download mirrors failed for Minecraft Bedrock %1.").arg(m_installPackage->name()));
        return;
    }

    const QString& md5Hex = m_installPackage->md5;
    const QByteArray expectedMd5 = md5Hex.isEmpty() ? QByteArray() : QByteArray::fromHex(md5Hex.toLatin1());
    const QString label = tr("Downloading Bedrock %1 GDK (mirror %2/%3)...")
                              .arg(m_installPackage->name())
                              .arg(index + 1)
                              .arg(m_installPackage->downloadUrls.size());

    downloadFileWithChecksum(
        QUrl(m_installPackage->downloadUrls.at(index)),
        finalMsixvcPath,
        QCryptographicHash::Md5,
        expectedMd5,
        label,
        [this, finalMsixvcPath]() { registerGdkPackage(finalMsixvcPath); },
        [this, index, finalMsixvcPath](const QString&) {
            if (getState() == State::AbortedByUser)
                return;
            downloadGdkMirror(index + 1, finalMsixvcPath);
        });
}

void BedrockInstanceCreationTask::registerGdkPackage(const QString& msixvcPath)
{
#ifdef Q_OS_LINUX
    const QString verStr = m_installPackage ? m_installPackage->name() : QStringLiteral("custom");
    const QString baseData =
        m_dataRoot.isEmpty() ? QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation) : m_dataRoot;
    const QString installDir = QDir(baseData).filePath(QStringLiteral("bedrock/versions/%1-gdk").arg(sanitizeFolderSegment(verStr)));
    QDir().mkpath(installDir);
    m_installPath = installDir;
    m_isGDK = true;
    m_isUWP = false;
    if (finishWritingInstance())
        emitSucceeded();
    return;
#else
    const QString pkgName = escapePowerShellSingleQuoted(
        m_packageFamilyName.contains(QLatin1Char('_'))
            ? m_packageFamilyName.left(m_packageFamilyName.indexOf(QLatin1Char('_'))).trimmed()
            : (m_packageFamilyName.trimmed().isEmpty() ? QStringLiteral("Microsoft.MinecraftUWP") : m_packageFamilyName.trimmed()));
    const QString psScript = QStringLiteral(
        "$ErrorActionPreference = 'Stop'; "
        "$existing = Get-AppxPackage -Name '%1' -ErrorAction SilentlyContinue; "
        "foreach ($pkg in @($existing)) { "
        "  if ($pkg -and $pkg.IsDevelopmentMode) { "
        "    Remove-AppxPackage -Package $pkg.PackageFullName -PreserveApplicationData -ErrorAction Stop "
        "  } "
        "} "
        "Add-AppxPackage -ForceApplicationShutdown -ForceUpdateFromAnyVersion -Path '%2'")
                                 .arg(pkgName, escapePowerShellSingleQuoted(QDir::toNativeSeparators(msixvcPath)));

    runPowerShellAppxCommand(
        psScript,
        tr("Installing GDK package (%1)...").arg(QFileInfo(msixvcPath).fileName()),
        [this, msixvcPath]() {
            QFile::remove(msixvcPath);
            auto* watcher = new QFutureWatcher<QList<BedrockVersionPtr>>(this);
            connect(watcher, &QFutureWatcher<QList<BedrockVersionPtr>>::finished, this, [this, watcher]() {
                watcher->deleteLater();
                if (getState() == State::AbortedByUser)
                    return;
                const auto installed = watcher->result();
                if (auto best = BedrockVersionList::selectBestPackage(installed, m_packageFamilyName, {}, true, false))
                    m_installPath = best->installLocation;
                m_isGDK = true;
                m_isUWP = false;
                if (finishWritingInstance())
                    emitSucceeded();
            });
            watcher->setFuture(QtConcurrent::run([]() { return BedrockVersionList::scanInstalledPackages(); }));
        },
        [this, msixvcPath](const QString& err) {
            emitFailed(tr("%1\nDownloaded installer saved at: %2\nIf Windows rejected the retail .msixvc license, install "
                          "via Xbox App / Microsoft Store or enable Windows Developer Mode.")
                           .arg(err, msixvcPath));
        });
#endif
}

void BedrockInstanceCreationTask::runPowerShellAppxCommand(const QString& script,
                                                           const QString& statusText,
                                                           std::function<void()> onSuccess,
                                                           std::function<void(const QString&)> onError)
{
#ifdef Q_OS_WIN
    setStatus(statusText);
    auto* proc = new QProcess(this);
    m_activeProcess = proc;

    connect(proc, &QProcess::errorOccurred, this, [this, proc, onError](QProcess::ProcessError) {
        if (m_activeProcess != proc)
            return;
        m_activeProcess.clear();
        proc->deleteLater();
        if (getState() == State::AbortedByUser)
            return;
        onError(tr("Failed to invoke PowerShell to register Bedrock package: %1").arg(proc->errorString()));
    });

    connect(proc, QOverload<int, QProcess::ExitStatus>::of(&QProcess::finished), this,
            [this, proc, onSuccess, onError](int exitCode, QProcess::ExitStatus exitStatus) {
                if (m_activeProcess != proc)
                    return;
                m_activeProcess.clear();
                const QString stdOut = QString::fromLocal8Bit(proc->readAllStandardOutput()).trimmed();
                const QString stdErr = QString::fromLocal8Bit(proc->readAllStandardError()).trimmed();
                proc->deleteLater();

                if (getState() == State::AbortedByUser)
                    return;

                if (exitStatus == QProcess::NormalExit && exitCode == 0) {
                    onSuccess();
                    return;
                }

                QString detail = !stdErr.isEmpty() ? stdErr : stdOut;
                if (detail.contains(QLatin1String("0x80073CFF"), Qt::CaseInsensitive)) {
                    detail.append(tr("\nEnable Windows Developer Mode (Settings > Privacy & security > For developers) and retry."));
                }
                if (detail.contains(QLatin1String("0x80073CFB"), Qt::CaseInsensitive) ||
                    detail.contains(QLatin1String("0x80073D06"), Qt::CaseInsensitive)) {
                    detail.append(tr("\nA conflicting packaged or unpackaged Microsoft.MinecraftUWP / Microsoft.MinecraftWindowsBeta "
                                     "installation is already registered. Uninstall or unregister the conflicting package "
                                     "(back up LocalState\\games\\com.mojang first) and retry."));
                }
                onError(detail.isEmpty() ? tr("Windows package registration failed with exit code %1.").arg(exitCode) : detail);
            });

    proc->start(QStringLiteral("powershell.exe"),
                { QStringLiteral("-NoProfile"), QStringLiteral("-NonInteractive"), QStringLiteral("-ExecutionPolicy"),
                  QStringLiteral("Bypass"), QStringLiteral("-Command"), script });
#else
    Q_UNUSED(script)
    Q_UNUSED(statusText)
    Q_UNUSED(onSuccess)
    onError(tr("Installing or registering Minecraft Bedrock packages requires Windows."));
#endif
}
