// SPDX-License-Identifier: GPL-3.0-only

#include "BedrockVersionList.h"

#include <QDebug>
#include <algorithm>

#if defined(Q_OS_WIN) && __has_include(<winrt/Windows.Management.Deployment.h>)
#include <winrt/Windows.ApplicationModel.h>
#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.Management.Deployment.h>
#include <winrt/Windows.Storage.h>
#include <winrt/base.h>
#endif

namespace {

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

QList<BedrockVersionPtr> BedrockVersionList::scanInstalledPackages()
{
    QList<BedrockVersionPtr> packages;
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

            auto entry = std::make_shared<BedrockVersion>();
            entry->packageFamilyName = familyName;
            entry->packageFullName = toQString(id.FullName());
            entry->channel = channelForFamily(familyName);
            entry->isDevelopmentMode = pkg.IsDevelopmentMode();

            const auto ver = id.Version();
            entry->version = Version(QStringLiteral("%1.%2.%3.%4")
                                         .arg(ver.Major)
                                         .arg(ver.Minor)
                                         .arg(ver.Build)
                                         .arg(ver.Revision));

            if constexpr (requires { pkg.InstalledPath(); }) {
                try {
                    entry->installLocation = toQString(pkg.InstalledPath());
                } catch (const winrt::hresult_error&) {
                }
            }
            if (entry->installLocation.isEmpty()) {
                if constexpr (requires { pkg.EffectivePath(); }) {
                    try {
                        entry->installLocation = toQString(pkg.EffectivePath());
                    } catch (const winrt::hresult_error&) {
                    }
                }
            }
            if (entry->installLocation.isEmpty()) {
                try {
                    if (auto loc = pkg.InstalledLocation())
                        entry->installLocation = toQString(loc.Path());
                } catch (const winrt::hresult_error&) {
                    // Staged or broken registrations may lack an accessible folder path.
                }
            }

            packages.append(std::move(entry));
        }
    } catch (const winrt::hresult_error& err) {
        qWarning() << "BedrockVersionList WinRT scan failed:" << static_cast<uint32_t>(err.code()) << toQString(err.message());
    }

    if (didInit)
        winrt::uninit_apartment();
#endif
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
