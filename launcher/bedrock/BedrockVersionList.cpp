// SPDX-License-Identifier: GPL-3.0-only

#include "BedrockVersionList.h"

#include <QDebug>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSet>
#include <QStorageInfo>
#include <QXmlStreamReader>
#include <algorithm>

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

namespace {

inline constexpr auto kReleasePackageName = "Microsoft.MinecraftUWP";
inline constexpr auto kPreviewPackageName = "Microsoft.MinecraftWindowsBeta";
inline constexpr auto kReleaseFamilyName = "Microsoft.MinecraftUWP_8wekyb3d8bbwe";
inline constexpr auto kPreviewFamilyName = "Microsoft.MinecraftWindowsBeta_8wekyb3d8bbwe";
// shortcut: keep prompt's WindowsStore alias alongside LeviLauncher's Preview family name until confirmed unused
inline constexpr auto kStoreFamilyAlias = "Microsoft.MinecraftWindowsStore_8wekyb3d8bbwe";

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

QStringList collectLocalCandidateDirs()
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
    entry->isGDK = isGdk;
    entry->isUWP = isUwp;
    return entry;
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

QList<BedrockVersionPtr> BedrockVersionList::scanInstalledPackages()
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

    for (const QString& candidateDir : collectLocalCandidateDirs()) {
        const QString key = canonicalPathKey(candidateDir);
        if (key.isEmpty() || seenPaths.contains(key))
            continue;
        if (auto entry = inspectInstallDirectory(candidateDir)) {
            seenPaths.insert(key);
            packages.append(std::move(entry));
        }
    }

    return packages;
}

Task::Ptr BedrockVersionList::getLoadTask(bool forceReload)
{
    if (m_status == Status::InProgress && m_load_task && !forceReload) {
        return m_load_task;
    }

    m_status = Status::InProgress;
    auto task = makeShared<BedrockListLoadTask>(this, m_scanner);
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

void BedrockVersionList::sortVersions()
{
    beginResetModel();
    std::sort(m_vlist.begin(), m_vlist.end(), [](const BaseVersion::Ptr& lhs, const BaseVersion::Ptr& rhs) {
        auto a = std::dynamic_pointer_cast<BedrockVersion>(lhs);
        auto b = std::dynamic_pointer_cast<BedrockVersion>(rhs);
        if (!a || !b)
            return static_cast<bool>(a);
        if (a->version != b->version)
            return a->version > b->version;
        return a->packageFullName < b->packageFullName;
    });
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
        case BranchRole:
            return version->packageFamilyName;
        case PathRole:
            return version->installLocation;
        case RecommendedRole:
            return index.row() == 0;
        case LatestRole:
            return index.row() == 0;
        default:
            return QVariant();
    }
}

BaseVersionList::RoleList BedrockVersionList::providesRoles() const
{
    return { VersionPointerRole, VersionIdRole, VersionRole, TypeRole, BranchRole, PathRole, RecommendedRole, LatestRole };
}

void BedrockVersionList::updateListData(QList<BaseVersion::Ptr> versions)
{
    m_vlist = std::move(versions);
    sortVersions();
    m_status = Status::Done;
    m_load_task.reset();
}

BedrockListLoadTask::BedrockListLoadTask(BedrockVersionList* list, BedrockVersionList::ScannerFn scanner)
    : Task(), m_list(list), m_scanner(std::move(scanner))
{}

void BedrockListLoadTask::executeTask()
{
    setStatus(tr("Scanning installed Minecraft Bedrock packages..."));

    const QList<BedrockVersionPtr> scanned = m_scanner ? m_scanner() : BedrockVersionList::scanInstalledPackages();
    QList<BaseVersion::Ptr> filtered;
    filtered.reserve(scanned.size());

    for (const auto& pkg : scanned) {
        if (!pkg || !BedrockVersionList::isSupportedPackageFamily(pkg->packageFamilyName))
            continue;
        if (pkg->channel.isEmpty())
            pkg->channel = BedrockVersionList::channelForFamily(pkg->packageFamilyName);
        filtered.append(std::static_pointer_cast<BaseVersion>(pkg));
    }

    if (m_list) {
        m_list->updateListData(std::move(filtered));
    }

    emitSucceeded();
}
