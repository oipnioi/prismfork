// SPDX-License-Identifier: GPL-3.0-only
//! Shared application state, enums, messages, and formatting helpers for `prismfork-native`.

use crate::icons::IconCache;
use crate::theme::{Palette, UiMode};
use iced::widget::{image, scrollable, text_editor};
use prismfork_core::auth_msa::DeviceCodeResponse;
use prismfork_core::bedrock_runtime::BedrockCatalogEntry;
use prismfork_core::curseforge::{CurseForgeCategory, CurseForgeFileEntry, CurseForgeModHit};
use prismfork_core::db::{AccountRecord, InstanceRecord, JavaInstallRecord, PlaytimeStats};
use prismfork_core::instance_ops::{ContentItem, ExportOptions};
use prismfork_core::loaders::LoaderVersionEntry;
use prismfork_core::meta::MojangVersionSummary;
use prismfork_core::mod_bisect::ModBisectState;
use prismfork_core::modrinth::{
    ModUpdateCandidate, ModrinthCategoryTag, ModrinthProjectDetails, ModrinthProjectHit,
    ModrinthVersion,
};
use prismfork_core::news::NewsEntry;
use prismfork_core::play_hub::PlayHubSnapshot;
use prismfork_core::servers::LocalServerRecord;
use prismfork_core::skins::CapeEntry;
use prismfork_core::thirdparty_packs::ExternalPackHit;
use sqlx::SqlitePool;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::sync::{mpsc, oneshot};

pub struct RunningServerHandle {
    pub cmd_tx: mpsc::Sender<String>,
    pub stop_tx: Option<oneshot::Sender<()>>,
    pub kill_tx: Option<oneshot::Sender<()>>,
}

#[derive(Debug, Clone, Default)]
pub struct CreateProgressState {
    pub active: bool,
    pub stage_label: String,
    pub overall_pct: f32,
    pub sub_label: String,
    pub sub_pct: f32,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub speed_bps: u64,
    pub eta_secs: Option<u64>,
}

pub struct AppCore {
    pub pool: SqlitePool,
    pub data_dir: PathBuf,
    pub instances_root: PathBuf,
    pub servers_root: PathBuf,
    pub meta_root: PathBuf,
    pub java_root: PathBuf,
    pub icons_dir: PathBuf,
    pub running_games: Arc<Mutex<HashMap<String, oneshot::Sender<()>>>>,
    pub game_logs: Arc<Mutex<HashMap<String, Vec<String>>>>,
    pub game_exits: Arc<Mutex<Vec<(String, String)>>>, // (instance_id, message)
    pub running_servers: Arc<Mutex<HashMap<String, RunningServerHandle>>>,
    pub server_logs: Arc<Mutex<HashMap<String, Vec<String>>>>,
    pub server_exits: Arc<Mutex<Vec<(String, String)>>>,
    pub create_progress: Arc<Mutex<CreateProgressState>>,
    pub create_cancel: Arc<std::sync::atomic::AtomicBool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    Instances,
    PlayHub,
    Servers,
    Create,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditionFilter {
    All,
    Java,
    Bedrock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortMode {
    NameAsc,
    LastPlayed,
    Playtime,
    CreatedDesc,
}

impl SortMode {
    pub const ALL: &'static [SortMode] = &[
        SortMode::NameAsc,
        SortMode::LastPlayed,
        SortMode::Playtime,
        SortMode::CreatedDesc,
    ];
}

impl std::fmt::Display for SortMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SortMode::NameAsc => write!(f, "Name (A–Z)"),
            SortMode::LastPlayed => write!(f, "Last Played"),
            SortMode::Playtime => write!(f, "Most Played"),
            SortMode::CreatedDesc => write!(f, "Newest"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreateSource {
    Custom,
    Bedrock,
    Import,
    ATLauncher,
    CurseForge,
    Ftb,
    Modrinth,
    Technic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditTab {
    Version,
    Mods,
    ResourcePacks,
    ShaderPacks,
    DataPacks,
    Worlds,
    Servers,
    Screenshots,
    Notes,
    Settings,
    Logs,
    OtherLogs,
}

impl EditTab {
    pub fn content_category(self) -> Option<&'static str> {
        match self {
            EditTab::Mods => Some("mods"),
            EditTab::ResourcePacks => Some("resourcepacks"),
            EditTab::ShaderPacks => Some("shaderpacks"),
            EditTab::DataPacks => Some("datapacks"),
            _ => None,
        }
    }

    pub fn label(self, vi: bool) -> &'static str {
        match (self, vi) {
            (EditTab::Version, false) => "Version",
            (EditTab::Version, true) => "Phiên bản",
            (EditTab::Mods, _) => "Mods",
            (EditTab::ResourcePacks, false) => "Resource Packs",
            (EditTab::ResourcePacks, true) => "Gói tài nguyên",
            (EditTab::ShaderPacks, false) => "Shader Packs",
            (EditTab::ShaderPacks, true) => "Gói Shader",
            (EditTab::DataPacks, false) => "Data Packs",
            (EditTab::DataPacks, true) => "Gói dữ liệu",
            (EditTab::Worlds, false) => "Worlds",
            (EditTab::Worlds, true) => "Thế giới",
            (EditTab::Servers, false) => "Servers",
            (EditTab::Servers, true) => "Máy chủ",
            (EditTab::Screenshots, false) => "Screenshots",
            (EditTab::Screenshots, true) => "Ảnh chụp",
            (EditTab::Notes, false) => "Notes",
            (EditTab::Notes, true) => "Ghi chú",
            (EditTab::Settings, false) => "Settings",
            (EditTab::Settings, true) => "Cài đặt",
            (EditTab::Logs, false) => "Logs",
            (EditTab::Logs, true) => "Nhật ký",
            (EditTab::OtherLogs, false) => "Other Logs",
            (EditTab::OtherLogs, true) => "Log khác",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Language,
    Appearance,
    Minecraft,
    Java,
    Accounts,
    Services,
    Tools,
    Proxy,
    About,
}

impl SettingsTab {
    pub const ALL: &'static [SettingsTab] = &[
        SettingsTab::General,
        SettingsTab::Language,
        SettingsTab::Appearance,
        SettingsTab::Minecraft,
        SettingsTab::Java,
        SettingsTab::Accounts,
        SettingsTab::Services,
        SettingsTab::Tools,
        SettingsTab::Proxy,
        SettingsTab::About,
    ];

    pub fn label(self, vi: bool) -> &'static str {
        match (self, vi) {
            (SettingsTab::General, false) => "General",
            (SettingsTab::General, true) => "Chung",
            (SettingsTab::Language, false) => "Language",
            (SettingsTab::Language, true) => "Ngôn ngữ",
            (SettingsTab::Appearance, false) => "Appearance",
            (SettingsTab::Appearance, true) => "Giao diện",
            (SettingsTab::Minecraft, _) => "Minecraft",
            (SettingsTab::Java, _) => "Java",
            (SettingsTab::Accounts, false) => "Accounts",
            (SettingsTab::Accounts, true) => "Tài khoản",
            (SettingsTab::Services, false) => "Services",
            (SettingsTab::Services, true) => "Dịch vụ",
            (SettingsTab::Tools, false) => "Tools",
            (SettingsTab::Tools, true) => "Công cụ",
            (SettingsTab::Proxy, _) => "Proxy",
            (SettingsTab::About, false) => "About & News",
            (SettingsTab::About, true) => "Tin & Phiên bản",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModProvider {
    Modrinth,
    CurseForge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconCategory {
    All,
    Modern,
    Legacy,
    Modpacks,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModrinthSortOption {
    Relevance,
    Downloads,
    Follows,
    Newest,
    Updated,
}

impl ModrinthSortOption {
    pub const ALL: &'static [ModrinthSortOption] = &[
        ModrinthSortOption::Relevance,
        ModrinthSortOption::Downloads,
        ModrinthSortOption::Follows,
        ModrinthSortOption::Newest,
        ModrinthSortOption::Updated,
    ];

    pub fn api_index(self) -> &'static str {
        match self {
            ModrinthSortOption::Relevance => "relevance",
            ModrinthSortOption::Downloads => "downloads",
            ModrinthSortOption::Follows => "follows",
            ModrinthSortOption::Newest => "newest",
            ModrinthSortOption::Updated => "updated",
        }
    }
}

impl std::fmt::Display for ModrinthSortOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ModrinthSortOption::Relevance => write!(f, "Relevance"),
            ModrinthSortOption::Downloads => write!(f, "Downloads"),
            ModrinthSortOption::Follows => write!(f, "Follows"),
            ModrinthSortOption::Newest => write!(f, "Newest"),
            ModrinthSortOption::Updated => write!(f, "Updated"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurseForgeSortOption {
    Popularity,
    TotalDownloads,
    LastUpdated,
    Name,
    Featured,
    Rating,
}

impl CurseForgeSortOption {
    pub const ALL: &'static [CurseForgeSortOption] = &[
        CurseForgeSortOption::Popularity,
        CurseForgeSortOption::TotalDownloads,
        CurseForgeSortOption::LastUpdated,
        CurseForgeSortOption::Name,
        CurseForgeSortOption::Featured,
        CurseForgeSortOption::Rating,
    ];

    pub fn field_id(self) -> u32 {
        match self {
            CurseForgeSortOption::Featured => 1,
            CurseForgeSortOption::Popularity => 2,
            CurseForgeSortOption::LastUpdated => 3,
            CurseForgeSortOption::Name => 4,
            CurseForgeSortOption::TotalDownloads => 6,
            CurseForgeSortOption::Rating => 12,
        }
    }
}

impl std::fmt::Display for CurseForgeSortOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CurseForgeSortOption::Popularity => write!(f, "Popularity"),
            CurseForgeSortOption::TotalDownloads => write!(f, "Downloads"),
            CurseForgeSortOption::LastUpdated => write!(f, "Last Updated"),
            CurseForgeSortOption::Name => write!(f, "Name"),
            CurseForgeSortOption::Featured => write!(f, "Featured"),
            CurseForgeSortOption::Rating => write!(f, "Rating"),
        }
    }
}

#[derive(Debug, Clone)]
pub enum ActiveModal {
    None,
    PickIcon {
        target_create: bool,
        selected_key: String,
    },
    DownloadMods,
    ChangeGroup {
        instance_id: String,
        draft: String,
    },
    ConfirmDelete {
        instance_id: String,
        name: String,
    },
    ContextMenu {
        instance_id: String,
    },
    ModBisect,
    ServerProps {
        server_id: String,
        server_name: String,
    },
    SkinsCapes {
        account_id: String,
        username: String,
    },
    FoldersMenu,
    CoopInfo,
    NewServer,
    RenameInstance {
        instance_id: String,
        draft: String,
    },
    ExportOptions {
        instance_id: String,
        name: String,
    },
    CfBlockedSummary {
        pack_name: String,
        downloaded: usize,
        blocked_files: Vec<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BedrockEditTab {
    MinecraftLog,
    BedrockSettings,
    WorldsAndPacks,
    Notes,
    OtherLogs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BedrockPackTab {
    Worlds,
    ResourcePacks,
    BehaviorPacks,
}

impl BedrockPackTab {
    pub fn subfolder(self) -> &'static str {
        match self {
            BedrockPackTab::Worlds => "minecraftWorlds",
            BedrockPackTab::ResourcePacks => "resource_packs",
            BedrockPackTab::BehaviorPacks => "behavior_packs",
        }
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    Tick,
    DismissBanner,
    NavTo(NavTab),
    ToggleLanguage,
    OpenDataFolder,
    OpenInstancesFolder,
    OpenServersFolder,
    OpenIconsFolder,

    // Data refresh
    InitialLoaded {
        instances: Vec<InstanceRecord>,
        accounts: Vec<AccountRecord>,
        java_installs: Vec<JavaInstallRecord>,
        settings: BTreeMap<String, String>,
        stats: PlaytimeStats,
        servers: Vec<LocalServerRecord>,
        cf_key_configured: bool,
        proxy_password: Option<String>,
        proxy_password_configured: bool,
    },
    InstancesReloaded(Result<Vec<InstanceRecord>, String>),
    AccountsReloaded(Result<Vec<AccountRecord>, String>),
    JavaReloaded(Result<Vec<JavaInstallRecord>, String>),
    PlayHubLoaded(PlayHubSnapshot),
    ServersReloaded(Vec<LocalServerRecord>),
    RefreshPlayHub,

    // Instances view
    SelectInstance(String),
    EditionFilterChanged(EditionFilter),
    SortModeChanged(SortMode),
    SearchChanged(String),
    OpenContextMenu(String),
    CloseModal,
    LaunchInstance {
        id: String,
        quick_play_world: Option<String>,
        quick_play_server: Option<String>,
    },
    LaunchResult {
        id: String,
        result: Result<String, String>,
    },
    KillInstance(String),
    OpenInstanceFolder(String),
    CopyInstance(String),
    CopyResult(Result<InstanceRecord, String>),
    ExportInstance(String),
    ExportOptModsToggled(bool),
    ExportOptConfigToggled(bool),
    ExportOptPacksToggled(bool),
    ExportOptSavesToggled(bool),
    ExportOptScreenshotsToggled(bool),
    ExportOptOptionsTxtToggled(bool),
    ConfirmExportInstance,
    ExportResult(Result<String, String>),
    PromptChangeGroup(String),
    ChangeGroupDraft(String),
    PickGroupChip(String),
    ConfirmChangeGroup,
    ChangeGroupResult(Result<(), String>),
    PromptDeleteInstance(String),
    ConfirmDeleteInstance,
    DeleteResult(Result<String, String>),

    // Create view
    CreateSourceChanged(CreateSource),
    CreateNameChanged(String),
    CreateGroupChanged(String),
    CreateLoaderChanged(String),
    CreateVersionChanged(String),
    CreateLoaderVersionChanged(String),
    CreateSnapshotsToggled(bool),
    MojangVersionsLoaded(Result<Vec<MojangVersionSummary>, String>),
    LoaderVersionsLoaded(Result<Vec<LoaderVersionEntry>, String>),
    CreateJavaInstance,
    AbortCreate,
    CreateInstanceFinished(Result<InstanceRecord, String>),

    // Bedrock create
    RefreshBedrockCatalog(bool),
    BedrockCatalogLoaded(Vec<BedrockCatalogEntry>),
    BedrockChannelChanged(String),
    BedrockStatusChanged(String),
    BedrockSearchChanged(String),
    CreateBedrockInstance(usize),
    BedrockCreateFinished(Result<InstanceRecord, String>),

    // Modpack search (Modrinth + CurseForge) with filters, split pane, and version types
    PackQueryChanged(String),
    PackToggleFilters,
    PackFilterLoaderChanged(String),
    PackFilterVersionChanged(String),
    PackFilterCategoryChanged(String),
    PackResetFilters,
    PackMrCatsLoaded(Vec<ModrinthCategoryTag>),
    PackCfCatsLoaded(Vec<CurseForgeCategory>),
    PackSortMrChanged(ModrinthSortOption),
    PackSortCfChanged(CurseForgeSortOption),
    PackSearchSubmit,
    PackScrolled(scrollable::Viewport),
    PackMrLoaded {
        append: bool,
        result: Result<Vec<ModrinthProjectHit>, String>,
    },
    PackCfLoaded {
        append: bool,
        result: Result<Vec<CurseForgeModHit>, String>,
    },
    SelectMrModpack(String),
    SelectCfModpack(u64),
    PackMrDetailsLoaded {
        project_id: String,
        details: Option<ModrinthProjectDetails>,
        versions: Result<Vec<ModrinthVersion>, String>,
    },
    PackCfFilesLoaded {
        mod_id: u64,
        files: Result<Vec<CurseForgeFileEntry>, String>,
    },
    PackSelectVersion(String),
    PackTypeReleaseToggled(bool),
    PackTypeBetaToggled(bool),
    PackTypeAlphaToggled(bool),
    InstallSelectedModpack,
    CfModpackFinished(Result<(InstanceRecord, usize, Vec<String>), String>),
    InstallExternalPack {
        source: CreateSource,
        pack_id: String,
        name: String,
    },

    // Import modpack
    ImportPathChanged(String),
    BrowseImportFile,
    ImportFilePicked(Result<Option<String>, String>),
    RunImportModpack,

    // Edit instance
    OpenEditInstance(String),
    CloseEditInstance,
    EditTabChanged(EditTab),
    EditNameChanged(String),
    EditGroupChanged(String),
    EditMemoryChanged(String),
    EditJavaPathChanged(String),
    EditGameVersionChanged(String),
    EditLoaderChanged(String),
    EditLoaderVersionChanged(String),
    RefreshEditVersions,
    EditLoaderVersionsLoaded(Result<Vec<LoaderVersionEntry>, String>),
    AddLocalModJar,
    LocalModJarPicked(Result<Option<String>, String>),
    EditNotesAction(text_editor::Action),
    SaveEditInstance,
    SaveEditFinished(Result<InstanceRecord, String>),
    ContentLoaded {
        category: String,
        items: Result<Vec<ContentItem>, String>,
    },
    ToggleContentItem(String),
    DeleteContentItem(String),
    ContentOpFinished(Result<String, String>),
    AddLocalContentFile,
    LocalContentPicked(Result<Option<String>, String>),
    OpenEditCategoryFolder,
    LoadEditLog,
    EditLogLoaded(Result<String, String>),

    // Icon picker
    OpenIconPicker {
        target_create: bool,
    },
    IconFilterChanged(IconCategory),
    IconSearchChanged(String),
    SelectPickerIcon(String),
    ApplyPickerIcon,
    AddCustomIcon,
    CustomIconPicked(Result<Option<String>, String>),
    CustomIconInstalled(Result<String, String>),
    DeleteSelectedCustomIcon,
    CustomIconDeleted(Result<String, String>),

    // Download mods modal
    OpenDownloadMods,
    DownloadProviderChanged(ModProvider),
    DownloadQueryChanged(String),
    DownloadMrSortChanged(ModrinthSortOption),
    DownloadCfSortChanged(CurseForgeSortOption),
    DownloadCategoryChanged(String),
    DownloadSearchSubmit,
    DownloadScrolled(scrollable::Viewport),
    DownloadMrCatsLoaded(Vec<ModrinthCategoryTag>),
    DownloadCfCatsLoaded(Vec<CurseForgeCategory>),
    DownloadMrLoaded {
        append: bool,
        result: Result<Vec<ModrinthProjectHit>, String>,
    },
    DownloadCfLoaded {
        append: bool,
        result: Result<Vec<CurseForgeModHit>, String>,
    },
    SelectMrProject(String),
    SelectCfProject(u64),
    MrVersionsLoaded(Result<Vec<ModrinthVersion>, String>),
    CfFilesLoaded(Result<Vec<CurseForgeFileEntry>, String>),
    DownloadMrVersionPicked(String),
    DownloadCfFilePicked(String),
    InstallSelectedDownload,
    DownloadInstallFinished(Result<String, String>),

    // Play Hub
    PlayHubShowServers(bool),
    PlayHubSearchChanged(String),

    // Servers Hub
    ServerNameChanged(String),
    ServerTypeChanged(String),
    ServerVersionChanged(String),
    ServerMemoryChanged(String),
    ServerPortChanged(String),
    ServerEulaToggled(bool),
    CreateServer,
    CreateServerFinished(Result<LocalServerRecord, String>),
    OpenServerFolder(String),
    DeleteServer(String),
    DeleteServerFinished(Result<String, String>),

    // Settings (LeviLauncher pill bar + Personalization)
    SettingsTabChanged(SettingsTab),
    SettingsSearchChanged(String),
    SetUiMode(UiMode),
    SetAccentHex(String),
    AccentHexDraftChanged(String),
    ApplyAccentHexDraft,
    SetRadius(f32),
    SettingDraftChanged(String, String),
    SaveAllSettings,
    SettingsSaved(Result<bool, String>),
    ProxyPasswordDraftChanged(String),
    ClearProxyPassword,
    ProxyPasswordCleared(Result<(), String>),
    ResetAppearance,

    // Java
    ScanJava,
    InstallTemurin(u32),
    JavaActionFinished(Result<String, String>),

    // Accounts
    OfflineUsernameChanged(String),
    AddOfflineAccount,
    SetDefaultAccount(String),
    DeleteAccount(String),
    StartMsaLogin,
    MsaDeviceCodeReady(Result<DeviceCodeResponse, String>),
    MsaPollResult {
        result: Result<Option<AccountRecord>, String>,
        slow_down: bool,
    },
    CancelMsaLogin,
    AccountActionFinished(Result<String, String>),

    // Services
    CfKeyDraftChanged(String),
    SaveCfKey,
    ClearCfKey,
    CfKeyUpdated(Result<bool, String>),

    // Slice N2: Wallpaper & Shortcuts
    PickWallpaper,
    WallpaperPicked(Result<Option<String>, String>),
    ClearWallpaper,
    SetWallpaperOpacity(f32),
    CreateShortcut(String),
    ShortcutResult(Result<String, String>),

    // Slice N2: Mod Lock, Updates, Rollback & Bisect
    ToggleModLock {
        file_name: String,
        locked: bool,
    },
    HasRollbackLoaded(bool),
    SnapshotMods,
    RestoreModsRollback,
    CheckModUpdates,
    ModUpdatesLoaded(Result<Vec<ModUpdateCandidate>, String>),
    ApplyModUpdate {
        old_file_name: String,
        version_id: String,
    },
    OpenModHomepage(String),
    OpenModBisect,
    BisectLoaded(Result<Option<ModBisectState>, String>),
    BisectStart,
    BisectStep(bool),
    BisectRestore,

    // Slice N2: Extra Edit tabs (Worlds, Servers, Screenshots, Other Logs)
    EditWorldsLoaded(Result<Vec<ContentItem>, String>),
    EditScreenshotsLoaded(Result<Vec<ContentItem>, String>),
    EditServersLoaded(Vec<(String, String)>),
    OtherLogsLoaded(Vec<String>),
    SelectOtherLog(String),
    OpenScreenshot(String),

    // Slice N2: Local Server Console, JAR download, Backup & properties
    SelectServer(String),
    StartServer(String),
    ServerStarted {
        id: String,
        result: Result<String, String>,
    },
    StopServer(String),
    KillServer(String),
    ServerCmdDraftChanged(String),
    SendServerCmd,
    BackupServer(String),
    ServerPropsLoaded {
        server_id: String,
        server_name: String,
        result: Result<String, String>,
    },
    ServerPropsDraftChanged(text_editor::Action),
    SaveServerProps,
    ServerOpFinished(Result<String, String>),

    // Slice N2: Updater & Releases News
    CheckUpdates,
    UpdateCheckFinished(Result<String, String>),
    LoadNews,
    NewsLoaded(Result<Vec<NewsEntry>, String>),
    OpenExternalUrl(String),

    // Slice N3: Identify Mods (CF) & Skins/Capes
    IdentifyCfMods,
    OpenSkinsCapes {
        account_id: String,
        username: String,
    },
    CapesLoaded(Result<Vec<CapeEntry>, String>),
    SkinVariantChanged(bool),
    UploadSkin,
    SkinFilePicked(Result<Option<String>, String>),
    ApplyCape(String),
    SkinOpFinished(Result<String, String>),

    // Web-parity shell helpers
    ToggleGroup(String),
    OpenFoldersMenu,
    OpenCoopModal,
    OpenMetaFolder,
    OpenJavaFolder,

    // N4: PrismFork 1.0.2 Create Instance parity, remote modpack icons, Servers Hub parity
    CreateReleasesToggled(bool),
    CreateBetasToggled(bool),
    CreateAlphasToggled(bool),
    CreateVersionSearchChanged(String),
    CreateLoaderSearchChanged(String),
    RefreshMojangVersions,
    RefreshLoaderVersions,
    ExtPackLoaded(Result<Vec<ExternalPackHit>, String>),
    RemoteIconLoaded {
        url: String,
        bytes: Option<Vec<u8>>,
    },
    OpenNewServerModal,
    RefreshServers,
    ServerTabProps(bool),
    ServerJoinInstancePicked(String),
    JoinLocalServer,
    CopyLanAddress,

    // Context menu parity (Rename & Change Icon directly)
    PromptRenameInstance(String),
    RenameDraftChanged(String),
    ConfirmRenameInstance,
    OpenIconPickerForInstance(String),

    // Dedicated Bedrock Edit Window tabs
    BedrockEditTabChanged(BedrockEditTab),
    BedrockPackTabChanged(BedrockPackTab),
    BedrockFamilyChanged(String),
    BedrockUwpToggled(bool),
    BedrockGdkToggled(bool),
    BedrockEditorToggled(bool),
    BedrockConsoleToggled(bool),
    ScanInstalledBedrock,
    OpenComMojang,
    ImportBedrockContent,
    BedrockContentPicked(Result<Option<String>, String>),
    RefreshBedrockPacks,
    BedrockPacksLoaded(Vec<String>),
    OpenBedrockPackFolder,
    ClearEditLog,
    CopyEditLog,
    EditLogSearchChanged(String),

    // Keyboard shortcuts matching context menu hints
    ShortcutKillSelected,
    ShortcutEditSelected,
    ShortcutGroupSelected,
    ShortcutCopySelected,
    ShortcutDeleteSelected,
}

pub struct App {
    pub core: Arc<AppCore>,
    pub icons: IconCache,
    pub palette: Palette,
    pub ui_mode: UiMode,
    pub accent_hex: String,
    pub accent_hex_draft: String,
    pub radius: f32,
    pub lang_vi: bool,

    pub active_nav: NavTab,
    pub status_banner: Option<(String, bool)>, // (message, is_error)
    pub status_banner_at: Option<std::time::Instant>,
    pub modal: ActiveModal,

    // Core data
    pub instances: Vec<InstanceRecord>,
    pub accounts: Vec<AccountRecord>,
    pub java_installs: Vec<JavaInstallRecord>,
    pub settings: BTreeMap<String, String>,
    pub stats: PlaytimeStats,
    pub running_ids: HashSet<String>,
    pub play_hub: PlayHubSnapshot,
    pub servers: Vec<LocalServerRecord>,
    pub cf_key_configured: bool,

    // Instances filters
    pub selected_instance_id: Option<String>,
    pub edition_filter: EditionFilter,
    pub sort_mode: SortMode,
    pub search_query: String,

    // Create view
    pub create_source: CreateSource,
    pub create_name: String,
    pub create_group: String,
    pub create_memory: String,
    pub create_loader: String,
    pub create_version: String,
    pub create_loader_version: String,
    pub create_icon_key: String,
    pub create_snapshots: bool,
    pub mojang_versions: Vec<MojangVersionSummary>,
    pub loader_versions: Vec<LoaderVersionEntry>,
    pub creating: bool,
    pub create_progress: CreateProgressState,

    // Bedrock catalog
    pub bedrock_versions: Vec<BedrockCatalogEntry>,
    pub bedrock_loading: bool,
    pub bedrock_channel: String,
    pub bedrock_status: String,
    pub bedrock_search: String,

    // Modpack search (Create view)
    pub pack_query: String,
    pub pack_show_filters: bool,
    pub pack_filter_loader: String,
    pub pack_filter_version: String,
    pub pack_filter_category: String,
    pub pack_mr_cats: Vec<ModrinthCategoryTag>,
    pub pack_cf_cats: Vec<CurseForgeCategory>,
    pub pack_mr_sort: ModrinthSortOption,
    pub pack_cf_sort: CurseForgeSortOption,
    pub pack_mr_hits: Vec<ModrinthProjectHit>,
    pub pack_cf_hits: Vec<CurseForgeModHit>,
    pub pack_loading: bool,
    pub pack_has_more: bool,
    pub pack_selected_mr_id: Option<String>,
    pub pack_selected_cf_id: Option<u64>,
    pub pack_selected_details: Option<ModrinthProjectDetails>,
    pub pack_mr_versions: Vec<ModrinthVersion>,
    pub pack_cf_files: Vec<CurseForgeFileEntry>,
    pub pack_versions_loading: bool,
    pub pack_selected_version_id: Option<String>,
    pub pack_type_release: bool,
    pub pack_type_beta: bool,
    pub pack_type_alpha: bool,

    // Import
    pub import_path: String,

    // Edit instance
    pub editing_instance_id: Option<String>,
    pub edit_tab: EditTab,
    pub edit_name: String,
    pub edit_group: String,
    pub edit_memory: String,
    pub edit_java_path: String,
    pub edit_game_version: String,
    pub edit_loader: String,
    pub edit_loader_version: String,
    pub edit_loader_versions: Vec<LoaderVersionEntry>,
    pub edit_loader_loading: bool,
    pub edit_notes_content: text_editor::Content,
    pub edit_icon_key: String,
    pub edit_content: Vec<ContentItem>,
    pub edit_content_icons: HashMap<String, image::Handle>,
    pub edit_selected_file: Option<String>,
    pub edit_log_text: String,

    // Icon picker
    pub icon_filter: IconCategory,
    pub icon_search: String,

    // Download mods modal
    pub dl_provider: ModProvider,
    pub dl_query: String,
    pub dl_mr_sort: ModrinthSortOption,
    pub dl_cf_sort: CurseForgeSortOption,
    pub dl_category: String,
    pub dl_mr_cats: Vec<ModrinthCategoryTag>,
    pub dl_cf_cats: Vec<CurseForgeCategory>,
    pub dl_mr_hits: Vec<ModrinthProjectHit>,
    pub dl_cf_hits: Vec<CurseForgeModHit>,
    pub dl_loading: bool,
    pub dl_has_more: bool,
    pub dl_selected_mr: Option<String>,
    pub dl_selected_cf: Option<u64>,
    pub dl_mr_versions: Vec<ModrinthVersion>,
    pub dl_cf_files: Vec<CurseForgeFileEntry>,
    pub dl_selected_version: Option<String>,
    pub dl_installing: bool,

    // Play Hub
    pub play_hub_servers: bool,
    pub play_hub_search: String,

    // Servers Hub
    pub srv_name: String,
    pub srv_type: String,
    pub srv_version: String,
    pub srv_memory: String,
    pub srv_port: String,
    pub srv_eula: bool,
    pub srv_creating: bool,

    // Settings
    pub settings_tab: SettingsTab,
    pub settings_search: String,
    pub offline_username: String,
    pub cf_key_draft: String,
    pub proxy_password_draft: String,
    pub proxy_password_configured: bool,
    pub export_opts: ExportOptions,
    pub msa_device: Option<DeviceCodeResponse>,
    pub msa_polling: bool,
    pub msa_next_poll_at: Option<std::time::Instant>,
    pub msa_interval_secs: u64,

    // Slice N2 state
    pub wallpaper_path: String,
    pub wallpaper_handle: Option<image::Handle>,
    pub wallpaper_opacity: f32,
    pub edit_has_rollback: bool,
    pub edit_mod_updates: Vec<ModUpdateCandidate>,
    pub edit_checking_updates: bool,
    pub bisect_state: Option<ModBisectState>,
    pub edit_worlds: Vec<ContentItem>,
    pub edit_screenshots: Vec<ContentItem>,
    pub edit_servers: Vec<(String, String)>,
    pub other_logs: Vec<String>,
    pub selected_other_log: Option<String>,
    pub selected_server_id: Option<String>,
    pub running_server_ids: HashSet<String>,
    pub server_cmd_draft: String,
    pub server_log_text: String,
    pub update_status: String,
    pub news_entries: Vec<NewsEntry>,
    pub news_loading: bool,

    // Slice N3 state
    pub server_props_content: text_editor::Content,
    pub skin_slim: bool,
    pub skin_capes: Vec<CapeEntry>,
    pub skin_loading: bool,
    pub cf_identifying: bool,
    pub collapsed_groups: HashSet<String>,

    // N4 state
    pub create_releases: bool,
    pub create_betas: bool,
    pub create_alphas: bool,
    pub create_version_search: String,
    pub create_loader_search: String,
    pub ext_pack_hits: Vec<ExternalPackHit>,
    pub remote_icons: HashMap<String, image::Handle>,
    pub remote_icons_inflight: HashSet<String>,
    pub srv_tab_props: bool,
    pub srv_join_instance_id: Option<String>,

    // Context menu direct icon pick + Bedrock Edit state
    pub icon_picker_instance_id: Option<String>,
    pub bedrock_edit_tab: BedrockEditTab,
    pub bedrock_pack_tab: BedrockPackTab,
    pub bedrock_family: String,
    pub bedrock_is_uwp: bool,
    pub bedrock_is_gdk: bool,
    pub bedrock_install_path: String,
    pub bedrock_editor_mode: bool,
    pub bedrock_enable_console: bool,
    pub bedrock_pack_items: Vec<String>,
    pub bedrock_log_search: String,
}

impl App {
    pub fn tr<'a>(&self, en: &'a str, vi: &'a str) -> &'a str {
        if self.lang_vi { vi } else { en }
    }

    pub fn set_status(&mut self, msg: impl Into<String>, is_err: bool) {
        self.status_banner = Some((msg.into(), is_err));
        self.status_banner_at = Some(std::time::Instant::now());
    }

    pub fn selected_instance(&self) -> Option<&InstanceRecord> {
        let id = self.selected_instance_id.as_deref()?;
        self.instances.iter().find(|i| i.id == id)
    }

    pub fn editing_instance(&self) -> Option<&InstanceRecord> {
        let id = self.editing_instance_id.as_deref()?;
        self.instances.iter().find(|i| i.id == id)
    }

    pub fn default_account(&self) -> Option<&AccountRecord> {
        self.accounts
            .iter()
            .find(|a| a.is_default)
            .or_else(|| self.accounts.first())
    }

    pub fn unique_groups(&self) -> Vec<String> {
        let mut set: Vec<String> = Vec::new();
        for inst in &self.instances {
            let g = inst.group_name.trim();
            if !g.is_empty() && !set.iter().any(|x| x == g) {
                set.push(g.to_string());
            }
        }
        set.sort();
        set
    }

    pub fn filtered_instances(&self) -> Vec<&InstanceRecord> {
        let q = self.search_query.trim().to_ascii_lowercase();
        let mut list: Vec<&InstanceRecord> = self
            .instances
            .iter()
            .filter(|inst| match self.edition_filter {
                EditionFilter::All => true,
                EditionFilter::Java => inst.edition == "java",
                EditionFilter::Bedrock => inst.edition == "bedrock",
            })
            .filter(|inst| {
                q.is_empty()
                    || inst.name.to_ascii_lowercase().contains(&q)
                    || inst.game_version.to_ascii_lowercase().contains(&q)
                    || inst.loader.to_ascii_lowercase().contains(&q)
                    || inst.group_name.to_ascii_lowercase().contains(&q)
            })
            .collect();
        match self.sort_mode {
            SortMode::NameAsc => {
                list.sort_by_key(|i| i.name.to_ascii_lowercase());
            }
            SortMode::LastPlayed => {
                list.sort_by_key(|a| std::cmp::Reverse(a.last_played.unwrap_or(0)));
            }
            SortMode::Playtime => {
                list.sort_by_key(|a| std::cmp::Reverse(a.total_playtime_secs));
            }
            SortMode::CreatedDesc => {
                list.sort_by_key(|a| std::cmp::Reverse(a.created_at));
            }
        }
        list
    }

    pub fn grouped_instances(&self) -> Vec<(String, Vec<&InstanceRecord>)> {
        let filtered = self.filtered_instances();
        let mut map: BTreeMap<String, Vec<&InstanceRecord>> = BTreeMap::new();
        for inst in filtered {
            let g = inst.group_name.trim();
            let key = if g.is_empty() {
                if self.lang_vi {
                    "Chưa phân nhóm".to_string()
                } else {
                    "Ungrouped".to_string()
                }
            } else {
                g.to_string()
            };
            map.entry(key).or_default().push(inst);
        }
        map.into_iter().collect()
    }

    pub fn pack_active_filter_count(&self) -> usize {
        usize::from(self.pack_filter_loader != "All")
            + usize::from(self.pack_filter_version != "All")
            + usize::from(self.pack_filter_category != "All")
    }

    pub fn selected_pack_icon_url(&self) -> Option<&str> {
        match self.create_source {
            CreateSource::Modrinth => {
                let id = self.pack_selected_mr_id.as_deref()?;
                self.pack_mr_hits
                    .iter()
                    .find(|h| h.project_id == id)
                    .and_then(|h| h.icon_url.as_deref())
            }
            CreateSource::CurseForge => {
                let id = self.pack_selected_cf_id?;
                self.pack_cf_hits
                    .iter()
                    .find(|h| h.id == id)
                    .and_then(|h| h.logo_url.as_deref())
            }
            _ => None,
        }
    }

    pub fn filtered_mr_pack_versions(&self) -> Vec<&ModrinthVersion> {
        self.pack_mr_versions
            .iter()
            .filter(|v| match v.version_type.to_ascii_lowercase().as_str() {
                "release" => self.pack_type_release,
                "beta" => self.pack_type_beta,
                "alpha" => self.pack_type_alpha,
                _ => self.pack_type_release,
            })
            .collect()
    }

    pub fn filtered_cf_pack_files(&self) -> Vec<&CurseForgeFileEntry> {
        self.pack_cf_files
            .iter()
            .filter(|f| match f.release_type {
                1 => self.pack_type_release,
                2 => self.pack_type_beta,
                3 => self.pack_type_alpha,
                _ => self.pack_type_release,
            })
            .collect()
    }
}

pub fn fmt_playtime(secs: i64) -> String {
    if secs <= 0 {
        return "0s".to_string();
    }
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h}h {m}m")
    } else if m > 0 {
        format!("{m}m {s}s")
    } else {
        format!("{s}s")
    }
}

pub fn fmt_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

pub fn fmt_mib(bytes: u64) -> String {
    format!("{:.2} MiB", bytes as f64 / (1024.0 * 1024.0))
}

pub fn fmt_downloads(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}K", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

pub fn modrinth_project_type_for_tab(tab: EditTab) -> &'static str {
    match tab {
        EditTab::ResourcePacks => "resourcepack",
        EditTab::ShaderPacks => "shader",
        EditTab::DataPacks => "datapack",
        _ => "mod",
    }
}

pub fn cf_class_id_for_tab(tab: EditTab) -> u32 {
    match tab {
        EditTab::ResourcePacks => 12,
        EditTab::ShaderPacks => 6552,
        EditTab::DataPacks => 6945,
        _ => 6,
    }
}

pub fn truncate(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let out: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{out}...")
    } else {
        out
    }
}
