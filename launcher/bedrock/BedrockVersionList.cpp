// SPDX-License-Identifier: GPL-3.0-only

#include "BedrockVersionList.h"

#include <QDateTime>
#include <QDebug>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QFutureWatcher>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QNetworkAccessManager>
#include <QRegularExpression>
#include <QSaveFile>
#include <QSet>
#include <QStandardPaths>
#include <QStorageInfo>
#include <QTimer>
#include <QUrl>
#include <QUuid>
#include <QXmlStreamReader>
#include <QtConcurrent>
#include <algorithm>
#include <array>
#include <tuple>

#include "FileSystem.h"
#include "net/Download.h"

#ifdef Q_OS_WIN
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#if __has_include(<winrt/Windows.Management.Deployment.h>)
#include <winrt/Windows.ApplicationModel.h>
#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.Management.Deployment.h>
#include <winrt/Windows.Storage.h>
#include <winrt/base.h>
#endif
#endif

static void ensureBedrockResourcesInitialized()
{
    static bool initialized = false;
    if (!initialized) {
        Q_INIT_RESOURCE(bedrock);
        initialized = true;
    }
}

namespace {

inline constexpr auto kReleasePackageName = "Microsoft.MinecraftUWP";
inline constexpr auto kPreviewPackageName = "Microsoft.MinecraftWindowsBeta";
inline constexpr auto kReleaseFamilyName = "Microsoft.MinecraftUWP_8wekyb3d8bbwe";
inline constexpr auto kPreviewFamilyName = "Microsoft.MinecraftWindowsBeta_8wekyb3d8bbwe";
// shortcut: keep prompt's WindowsStore alias alongside LeviLauncher's Preview family name until confirmed unused
inline constexpr auto kStoreFamilyAlias = "Microsoft.MinecraftWindowsStore_8wekyb3d8bbwe";

// Source: LeviLauncher-1.1.0/internal/gdkversions/client.go
constexpr std::array<const char*, 3> kGdkCatalogUrls = {
    "https://raw.githubusercontent.com/LiteLDev/minecraft-windows-gdk-version-db/refs/heads/main/historical_versions.json",
    "https://gh-proxy.org/https://raw.githubusercontent.com/LiteLDev/minecraft-windows-gdk-version-db/refs/heads/main/historical_versions.json",
    "https://gh.bibk.top/https://raw.githubusercontent.com/LiteLDev/minecraft-windows-gdk-version-db/refs/heads/main/historical_versions.json",
};
inline constexpr int kGdkFetchTimeoutMs = 7000;
inline constexpr qint64 kGdkCacheTtlSecs = 6 * 3600;

struct NumericVersion {
    int major = 0;
    int minor = 0;
    int patch = 0;
    int rev = 0;
    bool valid = false;
};

NumericVersion parseNumericVersion(const QString& raw, int unpackThreshold)
{
    const QStringList parts = raw.trimmed().split(QLatin1Char('.'), Qt::SkipEmptyParts);
    if (parts.size() < 3 || parts.size() > 4)
        return {};

    bool ok0 = false, ok1 = false, ok2 = false, ok3 = true;
    const int major = parts[0].toInt(&ok0);
    const int minor = parts[1].toInt(&ok1);
    int patch = parts[2].toInt(&ok2);
    int rev = (parts.size() == 4) ? parts[3].toInt(&ok3) : 0;
    if (!ok0 || !ok1 || !ok2 || !ok3 || major < 0 || minor < 0 || patch < 0 || rev < 0)
        return {};

    // Windows AppX/MSIXVC packages encode <patch>.<rev> into the 3rd component (e.g. 1.26.1301.0 -> 1.26.13.01).
    if (unpackThreshold >= 0 && rev == 0 && patch >= unpackThreshold) {
        rev = patch % 100;
        patch = patch / 100;
    }
    return { major, minor, patch, rev, true };
}

QString formatCanonicalTuple(const NumericVersion& v)
{
    return QStringLiteral("%1.%2.%3.%4").arg(v.major).arg(v.minor).arg(v.patch).arg(v.rev);
}

QString stripChannelPrefix(QString raw)
{
    raw = raw.trimmed();
    static const QRegularExpression kPrefixRe(QStringLiteral("^(?:Release|Preview|Beta)\\s+"), QRegularExpression::CaseInsensitiveOption);
    raw.remove(kPrefixRe);
    return raw.trimmed();
}

int channelSortRank(const QString& channel)
{
    if (channel.compare(QLatin1String("Release"), Qt::CaseInsensitive) == 0)
        return 0;
    if (channel.compare(QLatin1String("Preview"), Qt::CaseInsensitive) == 0)
        return 1;
    if (channel.compare(QLatin1String("Beta"), Qt::CaseInsensitive) == 0)
        return 2;
    return 3;
}

QStringList normalizeDownloadUrls(const QJsonValue& urlsVal, const QJsonValue& singleUrlVal)
{
    QStringList raw;
    if (urlsVal.isArray()) {
        for (const QJsonValue& item : urlsVal.toArray())
            raw.append(item.toString());
    }
    if (singleUrlVal.isString())
        raw.append(singleUrlVal.toString());

    QStringList globalUrls;
    QStringList cnUrls;
    QSet<QString> seen;
    for (QString candidate : raw) {
        candidate = candidate.trimmed();
        if (candidate.startsWith(QLatin1Char('`')) && candidate.endsWith(QLatin1Char('`')) && candidate.size() >= 2)
            candidate = candidate.mid(1, candidate.size() - 2).trimmed();
        if (candidate.isEmpty())
            continue;
        const QUrl parsed(candidate, QUrl::StrictMode);
        if (!parsed.isValid() || parsed.host().isEmpty() ||
            (parsed.scheme() != QLatin1String("http") && parsed.scheme() != QLatin1String("https")))
            continue;
        if (seen.contains(candidate))
            continue;
        seen.insert(candidate);
        if (parsed.host().endsWith(QLatin1String(".cn"), Qt::CaseInsensitive))
            cnUrls.append(candidate);
        else
            globalUrls.append(candidate);
    }
    globalUrls.append(cnUrls);
    return globalUrls;
}

QString gdkCacheFilePath(const QString& dataRoot)
{
    QString base = dataRoot.trimmed();
    if (base.isEmpty())
        base = QStandardPaths::writableLocation(QStandardPaths::CacheLocation);
    if (base.isEmpty())
        return {};
    return QDir(base).filePath(QStringLiteral("bedrock/gdk_historical_versions.json"));
}

#if defined(Q_OS_WIN) && __has_include(<winrt/Windows.Management.Deployment.h>)
QString toQString(const winrt::hstring& value)
{
    return QString::fromWCharArray(value.c_str(), static_cast<qsizetype>(value.size()));
}
#endif

QString canonicalPathKey(QString path)
{
    path = path.trimmed();
    if (path.startsWith(QLatin1String("\\\\?\\")))
        path = path.mid(4);
    else if (path.startsWith(QLatin1String("\\??\\")))
        path = path.mid(4);
    path = QDir::cleanPath(path);
    while (path.endsWith(QLatin1Char('/')))
        path.chop(1);
    return path.toLower();
}

enum class DirDiskState {
    Empty,
    ValidWithExe,
    ExistsNoExe,
    ProtectedAccessDenied,
    Missing,
};

QString findCaseInsensitiveFile(const QString& dirPath, const QString& fileName)
{
    if (dirPath.trimmed().isEmpty())
        return {};

    const QDir dir(dirPath);
    const QFileInfo direct(dir.filePath(fileName));
    if (direct.exists() && direct.isFile())
        return direct.filePath();

    for (const QFileInfo& fi : dir.entryInfoList(QDir::Files | QDir::NoDotAndDotDot)) {
        if (fi.fileName().compare(fileName, Qt::CaseInsensitive) == 0)
            return fi.filePath();
    }
    return {};
}

DirDiskState probeInstallDirectory(const QString& rawDir)
{
    const QString dir = rawDir.trimmed();
    if (dir.isEmpty())
        return DirDiskState::Empty;

#ifdef Q_OS_WIN
    const QString nativeDir = QDir::toNativeSeparators(QDir::cleanPath(dir));
    const DWORD attrs = ::GetFileAttributesW(reinterpret_cast<const wchar_t*>(nativeDir.utf16()));
    if (attrs == INVALID_FILE_ATTRIBUTES) {
        const DWORD err = ::GetLastError();
        if (err == ERROR_ACCESS_DENIED)
            return DirDiskState::ProtectedAccessDenied;
        return DirDiskState::Missing;
    }
    if ((attrs & FILE_ATTRIBUTE_DIRECTORY) == 0)
        return DirDiskState::Missing;

    if (!BedrockVersionList::findExecutableInDir(dir).isEmpty())
        return DirDiskState::ValidWithExe;

    // Protected Store folders can permit directory stat while denying child access.
    const QString probeExe = QDir::toNativeSeparators(QDir(dir).filePath(QStringLiteral("Minecraft.Windows.exe")));
    if (::GetFileAttributesW(reinterpret_cast<const wchar_t*>(probeExe.utf16())) == INVALID_FILE_ATTRIBUTES &&
        ::GetLastError() == ERROR_ACCESS_DENIED) {
        return DirDiskState::ProtectedAccessDenied;
    }
    return DirDiskState::ExistsNoExe;
#else
    const QFileInfo fi(dir);
    if (!fi.exists() || !fi.isDir())
        return DirDiskState::Missing;
    return BedrockVersionList::findExecutableInDir(dir).isEmpty() ? DirDiskState::ExistsNoExe : DirDiskState::ValidWithExe;
#endif
}

QString familyForIdentityName(const QString& identityName)
{
    if (identityName.compare(QLatin1String(kReleasePackageName), Qt::CaseInsensitive) == 0)
        return QString::fromLatin1(kReleaseFamilyName);
    if (identityName.compare(QLatin1String(kPreviewPackageName), Qt::CaseInsensitive) == 0)
        return QString::fromLatin1(kPreviewFamilyName);
    return {};
}

struct ParsedManifestMeta {
    QString identityName;
    QString version;
    QString executable;
};

bool parseIdentityXmlFile(const QString& filePath, bool isGdkConfig, ParsedManifestMeta* out)
{
    QFile file(filePath);
    if (!file.open(QIODevice::ReadOnly | QIODevice::Text))
        return false;

    QXmlStreamReader xml(&file);
    ParsedManifestMeta meta;
    while (!xml.atEnd()) {
        xml.readNext();
        if (!xml.isStartElement())
            continue;

        if (xml.name() == QLatin1String("Identity")) {
            if (meta.identityName.isEmpty())
                meta.identityName = xml.attributes().value(QLatin1String("Name")).toString().trimmed();
            if (meta.version.isEmpty())
                meta.version = xml.attributes().value(QLatin1String("Version")).toString().trimmed();
        } else if (isGdkConfig && xml.name() == QLatin1String("Executable")) {
            const QString target = xml.attributes().value(QLatin1String("TargetDeviceFamily")).toString().trimmed();
            const QString name = xml.attributes().value(QLatin1String("Name")).toString().trimmed();
            if (!name.isEmpty() && (target.isEmpty() || target.compare(QLatin1String("PC"), Qt::CaseInsensitive) == 0))
                meta.executable = name;
        } else if (!isGdkConfig && xml.name() == QLatin1String("Application")) {
            const QString exe = xml.attributes().value(QLatin1String("Executable")).toString().trimmed();
            if (!exe.isEmpty() && meta.executable.isEmpty())
                meta.executable = exe;
        }
    }

    if (xml.hasError())
        return false;

    if (out)
        *out = std::move(meta);
    return true;
}

QStringList collectLocalCandidateDirs(const QStringList& extraRoots)
{
    QStringList candidates;
    auto addSubdirs = [&candidates](const QString& parentDir) {
        if (parentDir.trimmed().isEmpty())
            return;
        const QDir parent(parentDir);
        if (!parent.exists())
            return;
        for (const QFileInfo& sub : parent.entryInfoList(QDir::Dirs | QDir::NoDotAndDotDot)) {
            candidates.append(sub.filePath());
        }
    };

    for (const QString& root : extraRoots) {
        addSubdirs(root);
    }

    const QString appLocal = QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation);
    if (!appLocal.isEmpty()) {
        addSubdirs(QDir(appLocal).filePath(QStringLiteral("bedrock/versions")));
    }

#ifdef Q_OS_MACOS
    const QString macAppSupport = QStandardPaths::writableLocation(QStandardPaths::GenericDataLocation);
    if (!macAppSupport.isEmpty()) {
        addSubdirs(QDir(macAppSupport).filePath(QStringLiteral("LeviLauncher/versions")));
        addSubdirs(QDir(macAppSupport).filePath(QStringLiteral("LeviLauncher/minecraft/versions")));
    }
#endif

#ifdef Q_OS_WIN
    // Microsoft Store / Xbox App GDK installs (<Drive>:\XboxGames\<Game>\Content)
    for (const QStorageInfo& vol : QStorageInfo::mountedVolumes()) {
        if (!vol.isValid() || !vol.isReady())
            continue;
        const QDir xboxDir(QDir(vol.rootPath()).filePath(QStringLiteral("XboxGames")));
        if (!xboxDir.exists())
            continue;
        for (const QFileInfo& gameDir : xboxDir.entryInfoList(QDir::Dirs | QDir::NoDotAndDotDot)) {
            const QString contentDir = QDir(gameDir.filePath()).filePath(QStringLiteral("Content"));
            if (QFileInfo::exists(contentDir))
                candidates.append(contentDir);
            candidates.append(gameDir.filePath());
        }
    }
#endif

    // LeviLauncher instance roots (current LocalAppData layout + config base_root + legacy AppData layout)
    const QString localAppData = qEnvironmentVariable("LOCALAPPDATA");
    if (!localAppData.isEmpty()) {
        addSubdirs(QDir(localAppData).filePath(QStringLiteral("LeviLauncher/Instances")));
    }

    const QString appData = qEnvironmentVariable("APPDATA");
    if (!appData.isEmpty()) {
        addSubdirs(QDir(appData).filePath(QStringLiteral("LeviLauncher/versions")));
        addSubdirs(QDir(appData).filePath(QStringLiteral(".minecraft_bedrock/versions")));

        QFile cfgFile(QDir(appData).filePath(QStringLiteral("LeviLauncher/config.json")));
        if (cfgFile.open(QIODevice::ReadOnly)) {
            const QJsonDocument doc = QJsonDocument::fromJson(cfgFile.readAll());
            const QString baseRoot = doc.object().value(QStringLiteral("base_root")).toString().trimmed();
            if (!baseRoot.isEmpty()) {
                addSubdirs(QDir(baseRoot).filePath(QStringLiteral("Instances")));
                addSubdirs(QDir(baseRoot).filePath(QStringLiteral("versions")));
            }
        }
    }

    return candidates;
}

int packageCandidateScore(const BedrockVersionPtr& pkg, const QString& preferredKey, bool preferGDK, bool preferUWP)
{
    const DirDiskState state = probeInstallDirectory(pkg->installLocation);
    if (state == DirDiskState::Missing)
        return -1;

    int score = 0;
    switch (state) {
        case DirDiskState::ValidWithExe:
            score += 4000;
            break;
        case DirDiskState::ExistsNoExe:
            score += 3000;
            break;
        case DirDiskState::ProtectedAccessDenied:
            score += 2000;
            break;
        case DirDiskState::Empty:
            score += 1000;
            break;
        case DirDiskState::Missing:
            return -1;
    }

    if (!preferredKey.isEmpty() && canonicalPathKey(pkg->installLocation) == preferredKey)
        score += 500;
    if (preferGDK && pkg->isGDK)
        score += 200;
    else if (preferUWP && (pkg->isUWP || pkg->isRegistered))
        score += 200;
    if (pkg->isRegistered)
        score += 100;

    return score;
}

}  // namespace

BedrockVersionList::BedrockVersionList(QObject* parent, ScannerFn scanner)
    : BaseVersionList(parent), m_scanner(std::move(scanner))
{}

void BedrockVersionList::setIncludeOnlineCatalog(bool include, CatalogFetcherFn catalogFetcher)
{
    m_includeOnlineCatalog = include;
    m_catalogFetcher = std::move(catalogFetcher);
}

void BedrockVersionList::setNetwork(QNetworkAccessManager* network)
{
    m_network = network;
}

void BedrockVersionList::setDataRoot(const QString& dataRoot)
{
    m_dataRoot = dataRoot.trimmed();
}

bool BedrockVersionList::isSupportedPackageFamily(const QString& familyName)
{
    return familyName.compare(QLatin1String(kReleaseFamilyName), Qt::CaseInsensitive) == 0 ||
           familyName.compare(QLatin1String(kPreviewFamilyName), Qt::CaseInsensitive) == 0 ||
           familyName.compare(QLatin1String(kStoreFamilyAlias), Qt::CaseInsensitive) == 0;
}

QString BedrockVersionList::channelForFamily(const QString& familyName)
{
    if (familyName.compare(QLatin1String(kPreviewFamilyName), Qt::CaseInsensitive) == 0 ||
        familyName.compare(QLatin1String(kStoreFamilyAlias), Qt::CaseInsensitive) == 0) {
        return tr("Preview");
    }
    return tr("Release");
}

QString BedrockVersionList::releaseFamilyName()
{
    return QString::fromLatin1(kReleaseFamilyName);
}

QString BedrockVersionList::previewFamilyName()
{
    return QString::fromLatin1(kPreviewFamilyName);
}

QString BedrockVersionList::findExecutableInDir(const QString& dir)
{
    if (dir.trimmed().isEmpty())
        return {};

    const QString mainExe = findCaseInsensitiveFile(dir, QStringLiteral("Minecraft.Windows.exe"));
    if (!mainExe.isEmpty())
        return mainExe;

    return findCaseInsensitiveFile(dir, QStringLiteral("Minecraft.Win10.DX11.exe"));
}

bool BedrockVersionList::isValidInstallDirectory(const QString& dir, bool allowProtectedStore)
{
    const DirDiskState state = probeInstallDirectory(dir);
    if (state == DirDiskState::ValidWithExe)
        return true;
    if (allowProtectedStore && state == DirDiskState::ProtectedAccessDenied)
        return true;
    return false;
}

BedrockVersionPtr BedrockVersionList::inspectInstallDirectory(const QString& rawDir)
{
    const QString dir = QDir::cleanPath(rawDir.trimmed());
    if (dir.isEmpty() || !isValidInstallDirectory(dir, false))
        return nullptr;

    // Matches LeviLauncher versions.DetectPackageType: MicrosoftGame.Config takes precedence over AppxManifest.xml
    const QString gdkConfigPath = findCaseInsensitiveFile(dir, QStringLiteral("MicrosoftGame.Config"));
    const QString appxManifestPath = findCaseInsensitiveFile(dir, QStringLiteral("AppxManifest.xml"));

    ParsedManifestMeta meta;
    bool isGdk = false;
    bool isUwp = false;
    if (!gdkConfigPath.isEmpty() && parseIdentityXmlFile(gdkConfigPath, true, &meta)) {
        isGdk = true;
    } else if (!appxManifestPath.isEmpty() && parseIdentityXmlFile(appxManifestPath, false, &meta)) {
        isUwp = true;
    } else {
        return nullptr;
    }

    const QString family = familyForIdentityName(meta.identityName);
    if (family.isEmpty() || meta.version.isEmpty())
        return nullptr;

    auto entry = std::make_shared<BedrockVersion>();
    entry->packageFamilyName = family;
    entry->channel = channelForFamily(family);
    entry->version = Version(meta.version);
    entry->installLocation = dir;
    entry->isInstalled = true;
    entry->isGDK = isGdk;
    entry->isUWP = isUwp;
    return entry;
}

QString BedrockVersionList::canonicalVersionKey(const QString& version, const QString& channel)
{
    const NumericVersion num = parseNumericVersion(stripChannelPrefix(version), 1000);
    const QString verKey = num.valid ? formatCanonicalTuple(num) : stripChannelPrefix(version).toLower();
    return QStringLiteral("%1:%2").arg(channel.trimmed().toLower(), verKey);
}

QList<BedrockVersionPtr> BedrockVersionList::parseGdkCatalogJson(const QByteArray& json)
{
    QJsonParseError err;
    const QJsonDocument doc = QJsonDocument::fromJson(json, &err);
    if (err.error != QJsonParseError::NoError || !doc.isObject())
        return {};

    const QJsonObject root = doc.object();
    QList<BedrockVersionPtr> result;

    auto parseChannel = [&result](const QJsonArray& arr, const QString& channel, const QString& family) {
        for (const QJsonValue& val : arr) {
            if (!val.isObject())
                continue;
            const QJsonObject obj = val.toObject();
            const QString verStr = stripChannelPrefix(obj.value(QStringLiteral("version")).toString());
            if (verStr.isEmpty())
                continue;
            const QStringList urls = normalizeDownloadUrls(obj.value(QStringLiteral("urls")), obj.value(QStringLiteral("url")));
            if (urls.isEmpty())
                continue;

            auto entry = std::make_shared<BedrockVersion>();
            entry->version = Version(verStr);
            entry->channel = channel;
            entry->packageFamilyName = family;
            entry->downloadUrls = urls;
            entry->md5 = obj.value(QStringLiteral("md5")).toString().trimmed().toLower();
            entry->timestamp = obj.value(QStringLiteral("timestamp")).toInteger();
            entry->isGDK = true;
            entry->isUWP = false;
            entry->isInstalled = false;
            result.append(std::move(entry));
        }
    };

    parseChannel(root.value(QStringLiteral("releaseVersions")).toArray(), QStringLiteral("Release"), releaseFamilyName());
    parseChannel(root.value(QStringLiteral("previewVersions")).toArray(), QStringLiteral("Preview"), previewFamilyName());
    return result;
}

QList<BedrockVersionPtr> BedrockVersionList::parseUwpCatalogJson(const QByteArray& json)
{
    QJsonParseError err;
    const QJsonDocument doc = QJsonDocument::fromJson(json, &err);
    if (err.error != QJsonParseError::NoError || !doc.isArray())
        return {};

    static const QRegularExpression kVersionRe(QStringLiteral("^\\d{1,5}(?:\\.\\d{1,5}){2,3}$"));
    const QJsonArray rows = doc.array();
    QList<BedrockVersionPtr> result;
    result.reserve(rows.size());
    QSet<QString> seen;

    for (const QJsonValue& rowVal : rows) {
        const QJsonArray row = rowVal.toArray();
        if (row.size() != 3 || !row[0].isString() || !row[1].isString() || !row[2].isDouble())
            continue;

        const QString verStr = row[0].toString().trimmed();
        const QString rawId = row[1].toString().trimmed();
        const int kind = row[2].toInt(-1);
        const QUuid uuid = QUuid::fromString(rawId);
        if (!kVersionRe.match(verStr).hasMatch() || uuid.isNull() || kind < 0 || kind > 2)
            continue;

        QString channel = QStringLiteral("Release");
        if (kind == 1)
            channel = QStringLiteral("Beta");
        else if (kind == 2)
            channel = QStringLiteral("Preview");

        const QString dedupKey = channel.toLower() + QLatin1Char(':') + verStr;
        if (seen.contains(dedupKey))
            continue;
        seen.insert(dedupKey);

        auto entry = std::make_shared<BedrockVersion>();
        entry->version = Version(verStr);
        entry->channel = channel;
        // Beta preserves the retail package family identity, matching LeviLauncher uwpdownload/catalog.go
        entry->packageFamilyName = (kind == 2) ? previewFamilyName() : releaseFamilyName();
        entry->updateId = uuid.toString(QUuid::WithoutBraces).toLower();
        entry->isUWP = true;
        entry->isGDK = false;
        entry->isInstalled = false;
        result.append(std::move(entry));
    }

    return result;
}

QList<BedrockVersionPtr> BedrockVersionList::loadEmbeddedUwpCatalog()
{
    ensureBedrockResourcesInitialized();
    QFile file(QStringLiteral(":/bedrock/uwp_versions.json"));
    if (!file.open(QIODevice::ReadOnly))
        return {};
    return parseUwpCatalogJson(file.readAll());
}

QList<BedrockVersionPtr> BedrockVersionList::mergeInstalledAndCatalog(const QList<BedrockVersionPtr>& installed,
                                                                      const QList<BedrockVersionPtr>& catalog)
{
    QList<BedrockVersionPtr> merged;
    merged.reserve(catalog.size() + installed.size());

    QHash<QString, int> byKeyAndType;
    QHash<QString, int> byKeyAnyType;
    for (const auto& cat : catalog) {
        if (!cat || !isSupportedPackageFamily(cat->packageFamilyName))
            continue;
        auto copy = std::make_shared<BedrockVersion>(*cat);
        if (copy->channel.isEmpty())
            copy->channel = channelForFamily(copy->packageFamilyName);

        const int idx = merged.size();
        merged.append(copy);

        const QString baseKey = canonicalVersionKey(copy->version.toString(), copy->channel);
        const QString platform = copy->isGDK ? QStringLiteral(":gdk") : QStringLiteral(":uwp");
        if (!byKeyAndType.contains(baseKey + platform))
            byKeyAndType.insert(baseKey + platform, idx);
        if (!byKeyAnyType.contains(baseKey))
            byKeyAnyType.insert(baseKey, idx);
    }

    QSet<int> matchedCatalogIndices;
    for (const auto& inst : installed) {
        if (!inst || !isSupportedPackageFamily(inst->packageFamilyName))
            continue;

        auto instCopy = std::make_shared<BedrockVersion>(*inst);
        instCopy->isInstalled = true;
        if (instCopy->channel.isEmpty())
            instCopy->channel = channelForFamily(instCopy->packageFamilyName);

        QStringList lookupKeys = { canonicalVersionKey(instCopy->version.toString(), instCopy->channel) };
        const NumericVersion relaxed = parseNumericVersion(instCopy->version.toString(), 100);
        if (relaxed.valid) {
            const QString relaxedKey = QStringLiteral("%1:%2").arg(instCopy->channel.toLower(), formatCanonicalTuple(relaxed));
            if (!lookupKeys.contains(relaxedKey))
                lookupKeys.append(relaxedKey);
        }
        if (instCopy->channel.compare(QLatin1String("Release"), Qt::CaseInsensitive) == 0) {
            const QString numPart = canonicalVersionKey(instCopy->version.toString(), QStringLiteral("Beta"));
            lookupKeys.append(numPart);
        }

        const QString platform = instCopy->isGDK ? QStringLiteral(":gdk") : (instCopy->isUWP ? QStringLiteral(":uwp") : QString());
        int matchIdx = -1;
        for (const QString& key : lookupKeys) {
            if (!platform.isEmpty() && byKeyAndType.contains(key + platform)) {
                matchIdx = byKeyAndType.value(key + platform);
                break;
            }
            if (byKeyAnyType.contains(key)) {
                matchIdx = byKeyAnyType.value(key);
                break;
            }
        }

        if (matchIdx >= 0 && !matchedCatalogIndices.contains(matchIdx)) {
            matchedCatalogIndices.insert(matchIdx);
            const auto& cat = merged[matchIdx];
            cat->isInstalled = true;
            cat->installLocation = instCopy->installLocation;
            cat->packageFullName = instCopy->packageFullName;
            cat->isRegistered = instCopy->isRegistered;
            cat->isDevelopmentMode = instCopy->isDevelopmentMode;
            if (instCopy->isGDK) {
                cat->isGDK = true;
                cat->isUWP = false;
            } else if (instCopy->isUWP) {
                cat->isUWP = true;
            }
        } else {
            merged.append(std::move(instCopy));
        }
    }

    return merged;
}

BedrockVersionPtr BedrockVersionList::selectBestPackage(const QList<BedrockVersionPtr>& candidates,
                                                          const QString& packageFamilyName,
                                                          const QString& preferredInstallLocation,
                                                          bool preferGDK,
                                                          bool preferUWP)
{
    const QString family = packageFamilyName.trimmed();
    if (family.isEmpty())
        return nullptr;

    const QString preferredKey = preferredInstallLocation.trimmed().isEmpty() ? QString() : canonicalPathKey(preferredInstallLocation);
    BedrockVersionPtr best;
    int bestScore = -1;

    for (const auto& pkg : candidates) {
        if (!pkg || pkg->packageFamilyName.compare(family, Qt::CaseInsensitive) != 0)
            continue;

        const int score = packageCandidateScore(pkg, preferredKey, preferGDK, preferUWP);
        if (score < 0)
            continue;

        bool better = false;
        if (!best || score > bestScore) {
            better = true;
        } else if (score == bestScore) {
            if (pkg->version != best->version)
                better = pkg->version > best->version;
            else if (pkg->isRegistered != best->isRegistered)
                better = pkg->isRegistered;
            else
                better = pkg->packageFullName < best->packageFullName;
        }

        if (better) {
            best = pkg;
            bestScore = score;
        }
    }

    return best;
}

QList<BedrockVersionPtr> BedrockVersionList::scanInstalledPackages(const QStringList& extraRoots)
{
    QList<BedrockVersionPtr> packages;
    QSet<QString> seenPaths;
#if defined(Q_OS_WIN) && __has_include(<winrt/Windows.Management.Deployment.h>)
    bool didInit = false;
    try {
        winrt::init_apartment(winrt::apartment_type::multi_threaded);
        didInit = true;
    } catch (const winrt::hresult_error& err) {
        // RPC_E_CHANGED_MODE (0x80010106): thread already initialized COM/WinRT (e.g. Qt GUI STA); reuse existing apartment.
        if (err.code() != winrt::hresult{ static_cast<int32_t>(0x80010106) })
            qWarning() << "BedrockVersionList init_apartment failed:" << static_cast<uint32_t>(err.code()) << toQString(err.message());
    }

    try {
        winrt::Windows::Management::Deployment::PackageManager pm;
        for (const auto& pkg : pm.FindPackagesForUser(L"")) {
            const auto id = pkg.Id();
            const QString familyName = toQString(id.FamilyName());
            if (!isSupportedPackageFamily(familyName))
                continue;

            QString installLocation;
            if constexpr (requires { pkg.InstalledPath(); }) {
                try {
                    installLocation = toQString(pkg.InstalledPath());
                } catch (const winrt::hresult_error&) {
                }
            }
            if (installLocation.isEmpty()) {
                if constexpr (requires { pkg.EffectivePath(); }) {
                    try {
                        installLocation = toQString(pkg.EffectivePath());
                    } catch (const winrt::hresult_error&) {
                    }
                }
            }
            if (installLocation.isEmpty()) {
                try {
                    if (auto loc = pkg.InstalledLocation())
                        installLocation = toQString(loc.Path());
                } catch (const winrt::hresult_error&) {
                    // Staged or broken registrations may lack an accessible folder path.
                }
            }

            const bool devMode = pkg.IsDevelopmentMode();
            // Reject ghost registrations whose install directory does not exist on disk (e.g. deleted DevMode folder).
            if (!isValidInstallDirectory(installLocation, !devMode))
                continue;

            auto entry = std::make_shared<BedrockVersion>();
            entry->packageFamilyName = familyName;
            entry->packageFullName = toQString(id.FullName());
            entry->channel = channelForFamily(familyName);
            entry->isDevelopmentMode = devMode;
            entry->installLocation = QDir::cleanPath(installLocation);
            entry->isInstalled = true;
            entry->isRegistered = true;

            const auto ver = id.Version();
            entry->version = Version(QStringLiteral("%1.%2.%3.%4")
                                         .arg(ver.Major)
                                         .arg(ver.Minor)
                                         .arg(ver.Build)
                                         .arg(ver.Revision));

            const bool hasGdkConfig = !findCaseInsensitiveFile(entry->installLocation, QStringLiteral("MicrosoftGame.Config")).isEmpty();
            entry->isGDK = hasGdkConfig;
            entry->isUWP = !hasGdkConfig;

            seenPaths.insert(canonicalPathKey(entry->installLocation));
            packages.append(std::move(entry));
        }
    } catch (const winrt::hresult_error& err) {
        qWarning() << "BedrockVersionList WinRT scan failed:" << static_cast<uint32_t>(err.code()) << toQString(err.message());
    }

    if (didInit)
        winrt::uninit_apartment();
#endif

    for (const QString& candidateDir : collectLocalCandidateDirs(extraRoots)) {
        const QString key = canonicalPathKey(candidateDir);
        if (key.isEmpty() || seenPaths.contains(key))
            continue;
        if (auto entry = inspectInstallDirectory(candidateDir)) {
            seenPaths.insert(key);
            packages.append(std::move(entry));
        }
    }

#ifdef Q_OS_LINUX
    if (packages.isEmpty()) {
        QString linuxRunner = QStandardPaths::findExecutable(QStringLiteral("mcpelauncher-client"));
        if (linuxRunner.isEmpty() && !QStandardPaths::findExecutable(QStringLiteral("flatpak")).isEmpty()) {
            const QString homeDir = QDir::homePath();
            if (QFileInfo::exists(homeDir + QStringLiteral("/.var/app/io.mrarm.mcpelauncher")) ||
                QFileInfo::exists(QStringLiteral("/var/lib/flatpak/app/io.mrarm.mcpelauncher"))) {
                linuxRunner = QStringLiteral("flatpak:io.mrarm.mcpelauncher");
            } else if (QFileInfo::exists(homeDir + QStringLiteral("/.var/app/com.mojang.Minecraft")) ||
                       QFileInfo::exists(QStringLiteral("/var/lib/flatpak/app/com.mojang.Minecraft"))) {
                linuxRunner = QStringLiteral("flatpak:com.mojang.Minecraft");
            }
        }
        if (!linuxRunner.isEmpty()) {
            auto entry = std::make_shared<BedrockVersion>();
            entry->version = Version(QStringLiteral("1.0.0"));
            entry->channel = QStringLiteral("Release");
            entry->packageFamilyName = releaseFamilyName();
            entry->installLocation = linuxRunner;
            entry->isGDK = true;
            entry->isUWP = false;
            entry->isRegistered = false;
            entry->isInstalled = true;
            packages.append(std::move(entry));
        }
    }
#endif

    return packages;
}

Task::Ptr BedrockVersionList::getLoadTask(bool forceReload)
{
    if (m_status == Status::InProgress && m_load_task && !forceReload) {
        return m_load_task;
    }
    if (m_load_task && m_load_task->isRunning()) {
        m_load_task->abort();
    }

    m_status = Status::InProgress;
    auto task = makeShared<BedrockListLoadTask>(
        this, m_scanner, m_includeOnlineCatalog, m_catalogFetcher, m_network, m_dataRoot, forceReload);
    m_load_task = task;

    auto* rawTask = task.get();
    connect(rawTask, &Task::finished, this, [this, rawTask]() {
        if (m_load_task.get() == rawTask && m_status == Status::InProgress) {
            m_status = Status::NotDone;
            m_load_task.reset();
        }
    });

    return task;
}

bool BedrockVersionList::isLoaded()
{
    return m_status == Status::Done;
}

const BaseVersion::Ptr BedrockVersionList::at(int i) const
{
    return m_vlist.at(i);
}

int BedrockVersionList::count() const
{
    return m_vlist.count();
}

BaseVersion::Ptr BedrockVersionList::getRecommended() const
{
    if (m_recommendedRow >= 0 && m_recommendedRow < count())
        return at(m_recommendedRow);
    return BaseVersionList::getRecommended();
}

void BedrockVersionList::sortVersions()
{
    beginResetModel();
    std::sort(m_vlist.begin(), m_vlist.end(), [](const BaseVersion::Ptr& lhs, const BaseVersion::Ptr& rhs) {
        auto a = std::dynamic_pointer_cast<BedrockVersion>(lhs);
        auto b = std::dynamic_pointer_cast<BedrockVersion>(rhs);
        if (!a || !b)
            return static_cast<bool>(a);

        const NumericVersion na = parseNumericVersion(stripChannelPrefix(a->version.toString()), 1000);
        const NumericVersion nb = parseNumericVersion(stripChannelPrefix(b->version.toString()), 1000);
        if (na.valid && nb.valid) {
            const auto ta = std::tie(na.major, na.minor, na.patch, na.rev);
            const auto tb = std::tie(nb.major, nb.minor, nb.patch, nb.rev);
            if (ta != tb)
                return ta > tb;
        } else if (a->version != b->version) {
            return a->version > b->version;
        }

        if (a->isInstalled != b->isInstalled)
            return a->isInstalled;
        const int ca = channelSortRank(a->channel);
        const int cb = channelSortRank(b->channel);
        if (ca != cb)
            return ca < cb;
        if (a->isGDK != b->isGDK)
            return a->isGDK;
        return a->descriptor() < b->descriptor();
    });

    m_recommendedRow = m_vlist.isEmpty() ? -1 : 0;
    int firstInstalled = -1;
    for (int i = 0; i < m_vlist.size(); ++i) {
        auto v = std::dynamic_pointer_cast<BedrockVersion>(m_vlist.at(i));
        if (v && v->isInstalled) {
            if (firstInstalled < 0)
                firstInstalled = i;
            if (v->channel.compare(QLatin1String("Release"), Qt::CaseInsensitive) == 0) {
                firstInstalled = i;
                break;
            }
        }
    }
    if (firstInstalled >= 0)
        m_recommendedRow = firstInstalled;

    endResetModel();
}

QVariant BedrockVersionList::data(const QModelIndex& index, int role) const
{
    if (!index.isValid() || index.row() < 0 || index.row() >= count() || index.parent().isValid())
        return QVariant();

    auto version = std::dynamic_pointer_cast<BedrockVersion>(m_vlist.at(index.row()));
    if (!version)
        return QVariant();

    switch (role) {
        case SortRole:
            return -index.row();
        case VersionPointerRole:
            return QVariant::fromValue(m_vlist.at(index.row()));
        case VersionIdRole:
            return version->descriptor();
        case VersionRole:
            return version->name();
        case TypeRole:
            return version->typeString();
        case StatusRole: {
            const QString mode = version->isGDK ? QStringLiteral("GDK") : QStringLiteral("UWP");
            return version->isInstalled ? tr("Installed (%1)").arg(mode) : tr("Not installed (%1)").arg(mode);
        }
        case BranchRole:
            return version->packageFamilyName;
        case PathRole:
            return version->installLocation;
        case RecommendedRole:
            return index.row() == m_recommendedRow;
        case LatestRole:
            return index.row() == 0;
        default:
            return QVariant();
    }
}

BaseVersionList::RoleList BedrockVersionList::providesRoles() const
{
    return { VersionPointerRole, VersionIdRole, VersionRole, TypeRole, StatusRole, BranchRole, PathRole, RecommendedRole, LatestRole };
}

void BedrockVersionList::setPartialListData(QList<BaseVersion::Ptr> versions)
{
    m_vlist = std::move(versions);
    sortVersions();
}

void BedrockVersionList::updateListData(QList<BaseVersion::Ptr> versions)
{
    m_vlist = std::move(versions);
    sortVersions();
    m_status = Status::Done;
    m_load_task.reset();
}

void BedrockVersionList::refreshOnlineCatalogInBackground(QList<BedrockVersionPtr> installed, QList<BedrockVersionPtr> uwpCatalog)
{
    if (!m_includeOnlineCatalog || (m_bg_refresh_task && m_bg_refresh_task->isRunning()))
        return;

    auto task = makeShared<BedrockListLoadTask>(
        this, m_scanner, true, m_catalogFetcher, m_network, m_dataRoot, true);
    task->setPreloadedData(std::move(installed), std::move(uwpCatalog));
    m_bg_refresh_task = task;

    auto* rawTask = task.get();
    connect(rawTask, &Task::finished, this, [this, rawTask]() {
        if (m_bg_refresh_task.get() == rawTask)
            m_bg_refresh_task.reset();
    });
    task->start();
}

BedrockListLoadTask::BedrockListLoadTask(BedrockVersionList* list,
                                         BedrockVersionList::ScannerFn scanner,
                                         bool includeOnlineCatalog,
                                         BedrockVersionList::CatalogFetcherFn catalogFetcher,
                                         QNetworkAccessManager* network,
                                         QString dataRoot,
                                         bool forceReload)
    : Task()
    , m_list(list)
    , m_scanner(std::move(scanner))
    , m_includeOnlineCatalog(includeOnlineCatalog)
    , m_forceReload(forceReload)
    , m_catalogFetcher(std::move(catalogFetcher))
    , m_network(network)
    , m_dataRoot(std::move(dataRoot))
{}

void BedrockListLoadTask::setPreloadedData(QList<BedrockVersionPtr> installed, QList<BedrockVersionPtr> uwpCatalog)
{
    m_onlineOnly = true;
    m_installed = std::move(installed);
    m_uwpCatalog = std::move(uwpCatalog);
}

BedrockListLoadTask::~BedrockListLoadTask()
{
    if (m_activeDownload) {
        disconnect(m_activeDownload.get(), nullptr, this, nullptr);
        m_activeDownload->abort();
        m_activeDownload.reset();
    }
}

bool BedrockListLoadTask::abort()
{
    emitAborted();
    if (m_activeDownload) {
        m_activeDownload->abort();
    }
    return true;
}

void BedrockListLoadTask::executeTask()
{
    if (m_onlineOnly) {
        setStatus(tr("Fetching online Minecraft Bedrock version catalog..."));
        setProgress(25, 100);
        tryNextGdkMirror(0);
        return;
    }

    setStatus(tr("Scanning installed Minecraft Bedrock packages..."));

    QStringList extraRoots;
    if (!m_dataRoot.isEmpty()) {
        extraRoots.append(QDir(m_dataRoot).filePath(QStringLiteral("bedrock/versions")));
    }

    auto scanner = m_scanner;
    auto* watcher = new QFutureWatcher<QList<BedrockVersionPtr>>(this);
    connect(watcher, &QFutureWatcher<QList<BedrockVersionPtr>>::finished, this, [this, watcher]() {
        watcher->deleteLater();
        if (getState() == State::AbortedByUser)
            return;
        onInstalledScanFinished(watcher->result());
    });
    watcher->setFuture(QtConcurrent::run([scanner, extraRoots]() {
        return scanner ? scanner() : BedrockVersionList::scanInstalledPackages(extraRoots);
    }));
}

namespace {
QList<BaseVersion::Ptr> toBaseVersionList(const QList<BedrockVersionPtr>& entries)
{
    QList<BaseVersion::Ptr> out;
    out.reserve(entries.size());
    for (const auto& item : entries)
        out.append(std::static_pointer_cast<BaseVersion>(item));
    return out;
}
}  // namespace

void BedrockListLoadTask::onInstalledScanFinished(QList<BedrockVersionPtr> installed)
{
    m_installed = std::move(installed);

    if (!m_includeOnlineCatalog) {
        QList<BaseVersion::Ptr> filtered;
        filtered.reserve(m_installed.size());
        for (const auto& pkg : m_installed) {
            if (!pkg || !BedrockVersionList::isSupportedPackageFamily(pkg->packageFamilyName))
                continue;
            if (pkg->channel.isEmpty())
                pkg->channel = BedrockVersionList::channelForFamily(pkg->packageFamilyName);
            filtered.append(std::static_pointer_cast<BaseVersion>(pkg));
        }
        if (m_list)
            m_list->updateListData(std::move(filtered));
        emitSucceeded();
        return;
    }

    m_uwpCatalog = BedrockVersionList::loadEmbeddedUwpCatalog();
    if (m_catalogFetcher) {
        QList<BedrockVersionPtr> customCatalog = m_catalogFetcher();
        customCatalog.append(m_uwpCatalog);
        finalizeWithCatalog(std::move(customCatalog));
        return;
    }

    QList<BedrockVersionPtr> cachedGdk;
    bool cacheExpired = true;
    const QString cachePath = gdkCacheFilePath(m_dataRoot);
    if (!cachePath.isEmpty()) {
        QFile cacheFile(cachePath);
        if (cacheFile.open(QIODevice::ReadOnly)) {
            cachedGdk = BedrockVersionList::parseGdkCatalogJson(cacheFile.readAll());
            if (!cachedGdk.isEmpty()) {
                const QDateTime modified = QFileInfo(cachePath).lastModified().toUTC();
                cacheExpired = !modified.isValid() || modified.secsTo(QDateTime::currentDateTimeUtc()) > kGdkCacheTtlSecs;
            }
        }
    }

    if (!cachedGdk.isEmpty()) {
        cachedGdk.append(m_uwpCatalog);
        auto merged = toBaseVersionList(BedrockVersionList::mergeInstalledAndCatalog(m_installed, cachedGdk));
        if (!m_forceReload) {
            if (m_list) {
                m_list->updateListData(std::move(merged));
                if (cacheExpired)
                    m_list->refreshOnlineCatalogInBackground(m_installed, m_uwpCatalog);
            }
            setProgress(100, 100);
            emitSucceeded();
            return;
        }
        if (m_list)
            m_list->setPartialListData(std::move(merged));
    } else if (m_list) {
        m_list->setPartialListData(toBaseVersionList(BedrockVersionList::mergeInstalledAndCatalog(m_installed, m_uwpCatalog)));
    }

    setStatus(tr("Fetching online Minecraft Bedrock version catalog..."));
    setProgress(25, 100);
    tryNextGdkMirror(0);
}

void BedrockListLoadTask::tryNextGdkMirror(int index)
{
    if (getState() == State::AbortedByUser)
        return;

    if (index >= static_cast<int>(kGdkCatalogUrls.size())) {
        QList<BedrockVersionPtr> fallbackCatalog;
        const QString cachePath = gdkCacheFilePath(m_dataRoot);
        if (!cachePath.isEmpty()) {
            QFile cacheFile(cachePath);
            if (cacheFile.open(QIODevice::ReadOnly))
                fallbackCatalog = BedrockVersionList::parseGdkCatalogJson(cacheFile.readAll());
        }
        fallbackCatalog.append(m_uwpCatalog);
        finalizeWithCatalog(std::move(fallbackCatalog));
        return;
    }

    if (!m_network) {
        if (!m_ownedNetwork)
            m_ownedNetwork = new QNetworkAccessManager(this);
        m_network = m_ownedNetwork;
    }

    const QUrl url(QString::fromLatin1(kGdkCatalogUrls[index]));
    auto [req, buf] = Net::Download::makeByteArray(url);
    req->setNetwork(m_network);
    m_activeDownload = req;
    m_downloadBuffer = buf;

    auto* timeout = new QTimer(req.get());
    timeout->setSingleShot(true);
    connect(timeout, &QTimer::timeout, req.get(), [reqPtr = req.get()]() { reqPtr->abort(); });
    timeout->start(kGdkFetchTimeoutMs);

    connect(req.get(), &Task::finished, this, [this, index, rawReq = req.get(), timeout]() {
        timeout->stop();
        if (getState() == State::AbortedByUser)
            return;

        QList<BedrockVersionPtr> gdkVersions;
        if (rawReq->wasSuccessful() && m_downloadBuffer && !m_downloadBuffer->isEmpty()) {
            gdkVersions = BedrockVersionList::parseGdkCatalogJson(*m_downloadBuffer);
            if (!gdkVersions.isEmpty()) {
                const QString cachePath = gdkCacheFilePath(m_dataRoot);
                if (!cachePath.isEmpty() && FS::ensureFilePathExists(cachePath)) {
                    QSaveFile out(cachePath);
                    if (out.open(QIODevice::WriteOnly)) {
                        out.write(*m_downloadBuffer);
                        out.commit();
                    }
                }
            }
        }

        m_activeDownload.reset();
        m_downloadBuffer = nullptr;

        if (!gdkVersions.isEmpty()) {
            gdkVersions.append(m_uwpCatalog);
            finalizeWithCatalog(std::move(gdkVersions));
            return;
        }
        tryNextGdkMirror(index + 1);
    });

    req->start();
}

void BedrockListLoadTask::finalizeWithCatalog(QList<BedrockVersionPtr> catalogEntries)
{
    setProgress(90, 100);
    auto out = toBaseVersionList(BedrockVersionList::mergeInstalledAndCatalog(m_installed, catalogEntries));

    if (m_list)
        m_list->updateListData(std::move(out));

    setProgress(100, 100);
    emitSucceeded();
}
