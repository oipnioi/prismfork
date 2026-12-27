// SPDX-License-Identifier: GPL-3.0-only
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! PrismFork Native — pure-Rust single-process GUI built on `iced 0.13` + `prismfork-core`.

mod app_state;
mod builtin_icons;
mod icons;
mod n2_views;
mod theme;
mod ui_icons;
mod views;

use app_state::{
    cf_class_id_for_tab, modrinth_project_type_for_tab, ActiveModal, App, AppCore, BedrockEditTab,
    BedrockPackTab, CreateProgressState, CreateSource, CurseForgeSortOption, EditTab,
    EditionFilter, IconCategory, Message, ModProvider, ModrinthSortOption, NavTab,
    RunningServerHandle, SettingsTab, SortMode,
};
use iced::event::{self, Event, Status};
use iced::keyboard;
use iced::widget::{image, text_editor};
use iced::window;
use iced::{Element, Subscription, Task, Theme};
use icons::IconCache;
use prismfork_core::archive_path;
use prismfork_core::auth_msa::{self, DevicePollResult};
use prismfork_core::bedrock_runtime::{self, BedrockInstanceMeta};
use prismfork_core::curseforge;
use prismfork_core::db::{self, InstanceUpdateParams, NewInstanceParams};
use prismfork_core::instance_ops;
use prismfork_core::java;
use prismfork_core::launch::{self, ExtraLaunchOptions, QuickPlayTarget};
use prismfork_core::loaders;
use prismfork_core::mc_runtime::{self, LaunchAuthContext};
use prismfork_core::meta;
use prismfork_core::modpacks;
use prismfork_core::modrinth::{self, ModrinthSearchFilters};
use prismfork_core::news;
use prismfork_core::play_hub;
use prismfork_core::secrets;
use prismfork_core::server_jar;
use prismfork_core::servers::{self, CreateServerParams};
use prismfork_core::skins;
use prismfork_core::thirdparty_packs;
use prismfork_core::updater;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use theme::{Palette, UiMode};
use tokio::sync::{mpsc, oneshot};

const CURSEFORGE_KEYRING_NAME: &str = "curseforge_api_key";
const PROXY_PASSWORD_KEYRING_NAME: &str = "proxy_password";
const PAGE_LIMIT: u32 = 24;
const APP_ICON_PNG: &[u8] = include_bytes!("../../desktop/src-tauri/icons/64x64.png");

fn main() -> iced::Result {
    let data_dir = dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("PrismFork");
    let instances_root = data_dir.join("instances");
    let servers_root = data_dir.join("servers");
    let meta_root = data_dir.join("meta");
    let java_root = data_dir.join("java");
    let icons_dir = data_dir.join("icons");
    let db_path = data_dir.join("prismfork.db");

    for dir in [&data_dir, &instances_root, &servers_root, &meta_root, &java_root, &icons_dir] {
        let _ = std::fs::create_dir_all(dir);
    }

    let rt = tokio::runtime::Runtime::new().expect("failed to create tokio runtime");
    let pool = rt
        .block_on(db::init_pool(&db_path))
        .expect("failed to initialize PrismFork SQLite database");

    let core = Arc::new(AppCore {
        pool,
        data_dir,
        instances_root,
        servers_root,
        meta_root,
        java_root,
        icons_dir,
        running_games: Arc::new(Mutex::new(HashMap::new())),
        game_logs: Arc::new(Mutex::new(HashMap::new())),
        game_exits: Arc::new(Mutex::new(Vec::new())),
        running_servers: Arc::new(Mutex::new(HashMap::new())),
        server_logs: Arc::new(Mutex::new(HashMap::new())),
        server_exits: Arc::new(Mutex::new(Vec::new())),
        create_progress: Arc::new(Mutex::new(CreateProgressState::default())),
        create_cancel: Arc::new(std::sync::atomic::AtomicBool::new(false)),
    });

    iced::application("PrismFork — Unified Edition", update, view)
        .theme(theme_of)
        .subscription(subscription)
        .window(window::Settings {
            size: iced::Size::new(1280.0, 800.0),
            min_size: Some(iced::Size::new(980.0, 620.0)),
            icon: window::icon::from_file_data(APP_ICON_PNG, None).ok(),
            ..Default::default()
        })
        .run_with(move || init_app(core))
}

fn init_app(core: Arc<AppCore>) -> (App, Task<Message>) {
    let mut icons = IconCache::new();
    icons.load_custom_dir(&core.icons_dir);
    let accent_hex = "#10B981".to_string();
    let palette = Palette::build(UiMode::Dark, &accent_hex, 12.0);

    let app = App {
        core: core.clone(),
        icons,
        palette,
        ui_mode: UiMode::Dark,
        accent_hex: accent_hex.clone(),
        accent_hex_draft: accent_hex,
        radius: 12.0,
        lang_vi: false,
        active_nav: NavTab::Instances,
        status_banner: None,
        status_banner_at: None,
        modal: ActiveModal::None,
        instances: Vec::new(),
        accounts: Vec::new(),
        java_installs: Vec::new(),
        settings: BTreeMap::new(),
        stats: db::PlaytimeStats {
            total_secs: 0,
            java_secs: 0,
            bedrock_secs: 0,
            instance_count: 0,
            most_played_name: None,
        },
        running_ids: HashSet::new(),
        play_hub: play_hub::PlayHubSnapshot {
            worlds: Vec::new(),
            servers: Vec::new(),
        },
        servers: Vec::new(),
        cf_key_configured: false,
        selected_instance_id: None,
        edition_filter: EditionFilter::All,
        sort_mode: SortMode::NameAsc,
        search_query: String::new(),
        create_source: CreateSource::Custom,
        create_name: String::new(),
        create_group: String::new(),
        create_memory: "2048".to_string(),
        create_loader: "vanilla".to_string(),
        create_version: String::new(),
        create_loader_version: String::new(),
        create_icon_key: "grass".to_string(),
        create_snapshots: false,
        mojang_versions: Vec::new(),
        loader_versions: Vec::new(),
        creating: false,
        create_progress: CreateProgressState::default(),
        bedrock_versions: Vec::new(),
        bedrock_loading: false,
        bedrock_channel: "All".to_string(),
        bedrock_status: "All".to_string(),
        bedrock_search: String::new(),
        pack_query: String::new(),
        pack_show_filters: false,
        pack_filter_loader: "All".to_string(),
        pack_filter_version: "All".to_string(),
        pack_filter_category: "All".to_string(),
        pack_mr_cats: Vec::new(),
        pack_cf_cats: Vec::new(),
        pack_mr_sort: ModrinthSortOption::Relevance,
        pack_cf_sort: CurseForgeSortOption::Popularity,
        pack_mr_hits: Vec::new(),
        pack_cf_hits: Vec::new(),
        pack_loading: false,
        pack_has_more: true,
        pack_selected_mr_id: None,
        pack_selected_cf_id: None,
        pack_selected_details: None,
        pack_mr_versions: Vec::new(),
        pack_cf_files: Vec::new(),
        pack_versions_loading: false,
        pack_selected_version_id: None,
        pack_type_release: true,
        pack_type_beta: true,
        pack_type_alpha: true,
        import_path: String::new(),
        editing_instance_id: None,
        edit_tab: EditTab::Mods,
        edit_name: String::new(),
        edit_group: String::new(),
        edit_memory: "2048".to_string(),
        edit_java_path: String::new(),
        edit_game_version: String::new(),
        edit_loader: "vanilla".to_string(),
        edit_loader_version: String::new(),
        edit_loader_versions: Vec::new(),
        edit_loader_loading: false,
        edit_notes_content: text_editor::Content::new(),
        edit_icon_key: "grass".to_string(),
        edit_content: Vec::new(),
        edit_content_icons: HashMap::new(),
        edit_selected_file: None,
        edit_log_text: String::new(),
        icon_filter: IconCategory::All,
        icon_search: String::new(),
        dl_provider: ModProvider::Modrinth,
        dl_query: String::new(),
        dl_mr_sort: ModrinthSortOption::Relevance,
        dl_cf_sort: CurseForgeSortOption::Popularity,
        dl_category: String::new(),
        dl_mr_cats: Vec::new(),
        dl_cf_cats: Vec::new(),
        dl_mr_hits: Vec::new(),
        dl_cf_hits: Vec::new(),
        dl_loading: false,
        dl_has_more: true,
        dl_selected_mr: None,
        dl_selected_cf: None,
        dl_mr_versions: Vec::new(),
        dl_cf_files: Vec::new(),
        dl_selected_version: None,
        dl_installing: false,
        play_hub_servers: false,
        play_hub_search: String::new(),
        srv_name: String::new(),
        srv_type: "vanilla".to_string(),
        srv_version: "1.21.4".to_string(),
        srv_memory: "2048".to_string(),
        srv_port: "25565".to_string(),
        srv_eula: false,
        srv_creating: false,
        settings_tab: SettingsTab::General,
        settings_search: String::new(),
        offline_username: String::new(),
        cf_key_draft: String::new(),
        proxy_password_draft: String::new(),
        proxy_password_configured: false,
        export_opts: instance_ops::ExportOptions::default(),
        msa_device: None,
        msa_polling: false,
        msa_next_poll_at: None,
        msa_interval_secs: 5,
        wallpaper_path: String::new(),
        wallpaper_handle: None,
        wallpaper_opacity: 0.75,
        edit_has_rollback: false,
        edit_mod_updates: Vec::new(),
        edit_checking_updates: false,
        bisect_state: None,
        edit_worlds: Vec::new(),
        edit_screenshots: Vec::new(),
        edit_servers: Vec::new(),
        other_logs: Vec::new(),
        selected_other_log: None,
        selected_server_id: None,
        running_server_ids: HashSet::new(),
        server_cmd_draft: String::new(),
        server_log_text: String::new(),
        update_status: String::new(),
        news_entries: Vec::new(),
        news_loading: false,
        server_props_content: text_editor::Content::new(),
        skin_slim: false,
        skin_capes: Vec::new(),
        skin_loading: false,
        cf_identifying: false,
        collapsed_groups: HashSet::new(),
        create_releases: true,
        create_betas: false,
        create_alphas: false,
        create_version_search: String::new(),
        create_loader_search: String::new(),
        ext_pack_hits: Vec::new(),
        remote_icons: HashMap::new(),
        remote_icons_inflight: HashSet::new(),
        srv_tab_props: false,
        srv_join_instance_id: None,
        icon_picker_instance_id: None,
        bedrock_edit_tab: BedrockEditTab::BedrockSettings,
        bedrock_pack_tab: BedrockPackTab::Worlds,
        bedrock_family: bedrock_runtime::BEDROCK_RELEASE_FAMILY.to_string(),
        bedrock_is_uwp: true,
        bedrock_is_gdk: false,
        bedrock_install_path: String::new(),
        bedrock_editor_mode: false,
        bedrock_enable_console: false,
        bedrock_pack_items: Vec::new(),
        bedrock_log_search: String::new(),
    };

    let init_task = Task::perform(
        async move {
            let instances = db::list_instances(&core.pool).await.unwrap_or_default();
            let accounts = db::list_accounts(&core.pool).await.unwrap_or_default();
            let java_installs = db::list_java_installs(&core.pool).await.unwrap_or_default();
            let settings = db::get_all_settings(&core.pool).await.unwrap_or_default();
            let stats = db::get_playtime_stats(&core.pool).await.unwrap_or(db::PlaytimeStats {
                total_secs: 0,
                java_secs: 0,
                bedrock_secs: 0,
                instance_count: 0,
                most_played_name: None,
            });
            let servers = servers::list_servers(&core.servers_root);
            let stored_cf = secrets::load_named_secret(CURSEFORGE_KEYRING_NAME)
                .await
                .ok()
                .flatten();
            let cf_key_configured = curseforge::resolve_api_key(stored_cf.as_deref()).is_some();
            let proxy_password = secrets::load_named_secret(PROXY_PASSWORD_KEYRING_NAME)
                .await
                .ok()
                .flatten();
            let proxy_password_configured =
                proxy_password.as_deref().is_some_and(|s| !s.is_empty());
            Message::InitialLoaded {
                instances,
                accounts,
                java_installs,
                settings,
                stats,
                servers,
                cf_key_configured,
                proxy_password,
                proxy_password_configured,
            }
        },
        std::convert::identity,
    );

    (app, init_task)
}

fn theme_of(app: &App) -> Theme {
    app.palette.to_iced_theme()
}

fn subscription(app: &App) -> Subscription<Message> {
    let timer = if app.creating {
        iced::time::every(Duration::from_millis(100)).map(|_| Message::Tick)
    } else if !app.running_ids.is_empty()
        || !app.running_server_ids.is_empty()
        || app.msa_polling
        || app.status_banner.is_some()
    {
        iced::time::every(Duration::from_millis(400)).map(|_| Message::Tick)
    } else {
        Subscription::none()
    };
    let keys = event::listen_with(|ev, status, _id| {
        if status != Status::Ignored {
            return None;
        }
        let Event::Keyboard(keyboard::Event::KeyPressed {
            key,
            modifiers,
            ..
        }) = ev
        else {
            return None;
        };
        let ctrl = modifiers.control() || modifiers.command();
        match key {
            keyboard::Key::Character(c) if ctrl && !modifiers.alt() => {
                if c.as_str().eq_ignore_ascii_case("k") {
                    Some(Message::ShortcutKillSelected)
                } else if c.as_str().eq_ignore_ascii_case("i") {
                    Some(Message::ShortcutEditSelected)
                } else if c.as_str().eq_ignore_ascii_case("g") {
                    Some(Message::ShortcutGroupSelected)
                } else if c.as_str().eq_ignore_ascii_case("d") {
                    Some(Message::ShortcutCopySelected)
                } else {
                    None
                }
            }
            keyboard::Key::Named(keyboard::key::Named::Delete | keyboard::key::Named::Backspace)
                if !ctrl && !modifiers.alt() && !modifiers.shift() =>
            {
                Some(Message::ShortcutDeleteSelected)
            }
            _ => None,
        }
    });
    Subscription::batch([timer, keys])
}

#[allow(clippy::too_many_arguments)]
fn update_create_progress(
    core: &AppCore,
    stage_label: impl Into<String>,
    overall_pct: f32,
    sub_label: impl Into<String>,
    sub_pct: f32,
    bytes_done: u64,
    bytes_total: u64,
    speed_bps: u64,
    eta_secs: Option<u64>,
) {
    if let Ok(mut p) = core.create_progress.lock() {
        p.active = true;
        p.stage_label = stage_label.into();
        p.overall_pct = overall_pct.clamp(0.0, 1.0);
        p.sub_label = sub_label.into();
        p.sub_pct = sub_pct.clamp(0.0, 1.0);
        p.bytes_done = bytes_done;
        p.bytes_total = bytes_total;
        p.speed_bps = speed_bps;
        p.eta_secs = eta_secs;
    }
}

fn begin_create_progress(
    app: &mut App,
    stage_label: impl Into<String>,
    sub_label: impl Into<String>,
) {
    let stage = stage_label.into();
    let sub = sub_label.into();
    app.creating = true;
    app.core
        .create_cancel
        .store(false, std::sync::atomic::Ordering::Relaxed);
    let init = CreateProgressState {
        active: true,
        stage_label: stage.clone(),
        overall_pct: 0.0,
        sub_label: sub.clone(),
        sub_pct: 0.0,
        bytes_done: 0,
        bytes_total: 0,
        speed_bps: 0,
        eta_secs: None,
    };
    app.create_progress = init.clone();
    if let Ok(mut p) = app.core.create_progress.lock() {
        *p = init;
    }
}

fn finish_create_progress(app: &mut App) {
    app.creating = false;
    app.create_progress = CreateProgressState::default();
    if let Ok(mut p) = app.core.create_progress.lock() {
        *p = CreateProgressState::default();
    }
}

fn load_wallpaper_handle(path: &str) -> Option<image::Handle> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return None;
    }
    let p = PathBuf::from(trimmed);
    let ext = p.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase)?;
    if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp") {
        return None;
    }
    let meta = std::fs::metadata(&p).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > 10 * 1024 * 1024 {
        return None;
    }
    let bytes = std::fs::read(&p).ok()?;
    Some(image::Handle::from_bytes(bytes))
}

fn view(app: &App) -> Element<'_, Message> {
    views::view_root(app)
}

fn rebuild_palette(app: &mut App) {
    app.palette = Palette::build(app.ui_mode, &app.accent_hex, app.radius);
}

fn com_mojang_dir(family: &str, instance_dir: &str) -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(local) = dirs::data_local_dir() {
            let trimmed = family.trim();
            let fam = if trimmed.is_empty() {
                bedrock_runtime::BEDROCK_RELEASE_FAMILY
            } else {
                trimmed
            };
            return local
                .join("Packages")
                .join(fam)
                .join("LocalState")
                .join("games")
                .join("com.mojang");
        }
    }
    let _ = family;
    PathBuf::from(instance_dir).join("com.mojang")
}

fn load_bedrock_packs_task(family: String, instance_dir: String, tab: BedrockPackTab) -> Task<Message> {
    let dir = com_mojang_dir(&family, &instance_dir).join(tab.subfolder());
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || {
                let mut out = Vec::new();
                if let Ok(entries) = std::fs::read_dir(dir) {
                    for e in entries.flatten() {
                        if let Some(name) = e.file_name().to_str() {
                            out.push(name.to_string());
                        }
                    }
                }
                out.sort();
                out
            })
            .await
            .unwrap_or_default()
        },
        Message::BedrockPacksLoaded,
    )
}

fn reload_instances_task(core: Arc<AppCore>) -> Task<Message> {
    Task::perform(
        async move {
            db::list_instances(&core.pool)
                .await
                .map_err(|e| e.to_string())
        },
        Message::InstancesReloaded,
    )
}

fn reload_accounts_task(core: Arc<AppCore>) -> Task<Message> {
    Task::perform(
        async move {
            db::list_accounts(&core.pool)
                .await
                .map_err(|e| e.to_string())
        },
        Message::AccountsReloaded,
    )
}

fn reload_java_task(core: Arc<AppCore>) -> Task<Message> {
    Task::perform(
        async move {
            db::list_java_installs(&core.pool)
                .await
                .map_err(|e| e.to_string())
        },
        Message::JavaReloaded,
    )
}

fn load_play_hub_task(instances: &[db::InstanceRecord]) -> Task<Message> {
    let entries: Vec<(String, String, PathBuf)> = instances
        .iter()
        .filter(|i| i.edition == "java")
        .filter_map(|i| {
            i.instance_dir
                .as_deref()
                .map(|d| (i.id.clone(), i.name.clone(), PathBuf::from(d)))
        })
        .collect();
    Task::perform(
        async move { play_hub::scan_all_instances(&entries).await },
        Message::PlayHubLoaded,
    )
}

fn load_mojang_versions_task(core: Arc<AppCore>, include_snapshots: bool) -> Task<Message> {
    Task::perform(
        async move {
            meta::fetch_mojang_versions_cached(&core.meta_root, include_snapshots, false).await
        },
        Message::MojangVersionsLoaded,
    )
}

fn load_loader_versions_task(loader: String, mc_version: String) -> Task<Message> {
    if loader == "vanilla" || mc_version.is_empty() {
        return Task::none();
    }
    Task::perform(
        async move {
            loaders::fetch_loader_versions(&loader, &mc_version)
                .await
                .map_err(|e| e.to_string())
        },
        Message::LoaderVersionsLoaded,
    )
}

fn load_edit_loader_versions_task(loader: String, mc_version: String) -> Task<Message> {
    if loader == "vanilla" || mc_version.is_empty() {
        return Task::none();
    }
    Task::perform(
        async move {
            loaders::fetch_loader_versions(&loader, &mc_version)
                .await
                .map_err(|e| e.to_string())
        },
        Message::EditLoaderVersionsLoaded,
    )
}

fn default_memory_mb(settings: &BTreeMap<String, String>) -> i64 {
    settings
        .get("default_memory_mb")
        .and_then(|s| s.trim().parse::<i64>().ok())
        .unwrap_or(2048)
        .clamp(512, 32768)
}

fn extra_launch_options_from_settings(settings: &BTreeMap<String, String>) -> ExtraLaunchOptions {
    let window_width = settings
        .get("window_width")
        .and_then(|s| s.trim().parse::<u32>().ok())
        .filter(|&w| w > 0);
    let window_height = settings
        .get("window_height")
        .and_then(|s| s.trim().parse::<u32>().ok())
        .filter(|&h| h > 0);
    let extra_jvm_args = settings
        .get("extra_jvm_args")
        .map(|s| s.split_whitespace().map(ToString::to_string).collect())
        .unwrap_or_default();
    ExtraLaunchOptions {
        window_width,
        window_height,
        extra_jvm_args,
    }
}

fn build_proxy_config(
    settings: &BTreeMap<String, String>,
    password: Option<String>,
) -> Option<meta::ProxyConfig> {
    let kind = settings
        .get("proxy_type")
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    if kind.is_empty() || kind == "none" {
        return None;
    }
    let host = settings
        .get("proxy_host")
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let port = settings
        .get("proxy_port")
        .and_then(|s| s.trim().parse::<u16>().ok())
        .unwrap_or(0);
    let username = settings
        .get("proxy_user")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    Some(meta::ProxyConfig {
        kind,
        host,
        port,
        username,
        password: password.filter(|p| !p.is_empty()),
    })
}

fn normalize_pack_loader(raw: Option<&str>) -> &'static str {
    match raw.unwrap_or("").trim().to_ascii_lowercase().as_str() {
        "fabric" => "fabric",
        "quilt" => "quilt",
        "neoforge" => "neoforge",
        "forge" => "forge",
        _ => "vanilla",
    }
}

fn shortcut_target(app: &App) -> Option<String> {
    if app.active_nav == NavTab::Instances
        && app.editing_instance_id.is_none()
        && !app.creating
        && matches!(app.modal, ActiveModal::None | ActiveModal::ContextMenu { .. })
    {
        app.selected_instance_id.clone()
    } else {
        None
    }
}

fn load_edit_content_task(app: &App, tab: EditTab) -> Task<Message> {
    let Some(cat) = tab.content_category() else {
        return Task::none();
    };
    let Some(dir) = app.editing_instance().and_then(|i| i.instance_dir.clone()) else {
        return Task::none();
    };
    let cat_str = cat.to_string();
    let cat_clone = cat_str.clone();
    Task::perform(
        async move {
            let items = tokio::task::spawn_blocking(move || {
                instance_ops::list_content_items(&PathBuf::from(dir), &cat_clone)
            })
            .await
            .map_err(|e| e.to_string())
            .and_then(|r| r);
            (cat_str, items)
        },
        |(category, items)| Message::ContentLoaded { category, items },
    )
}

async fn fetch_curseforge_key_opt() -> Option<String> {
    let stored = secrets::load_named_secret(CURSEFORGE_KEYRING_NAME)
        .await
        .ok()
        .flatten();
    curseforge::resolve_api_key(stored.as_deref())
}

fn queue_remote_icons(app: &mut App, urls: Vec<Option<String>>) -> Task<Message> {
    let mut tasks = Vec::new();
    for url in urls.into_iter().flatten() {
        let trimmed = url.trim();
        if !trimmed.starts_with("https://")
            || app.remote_icons.contains_key(trimmed)
            || app.remote_icons_inflight.contains(trimmed)
            || app.remote_icons.len() >= 250
        {
            continue;
        }
        let owned = trimmed.to_string();
        app.remote_icons_inflight.insert(owned.clone());
        tasks.push(Task::perform(
            async move {
                let bytes = fetch_remote_icon_bytes(&owned).await;
                (owned, bytes)
            },
            |(url, bytes)| Message::RemoteIconLoaded { url, bytes },
        ));
    }
    if tasks.is_empty() {
        Task::none()
    } else {
        Task::batch(tasks)
    }
}

async fn fetch_remote_icon_bytes(url: &str) -> Option<Vec<u8>> {
    if !url.trim().starts_with("https://") {
        return None;
    }
    let client = meta::http_client().ok()?;
    let resp = client
        .get(url)
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    if !resp.url().scheme().eq_ignore_ascii_case("https") {
        return None;
    }
    let bytes = resp.bytes().await.ok()?;
    if bytes.is_empty() || bytes.len() > 1024 * 1024 {
        return None;
    }
    Some(bytes.to_vec())
}

fn detect_icon_ext(bytes: &[u8], url: &str) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("gif")
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else if bytes.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
        Some("ico")
    } else {
        let head = bytes
            .iter()
            .copied()
            .skip_while(|b| b.is_ascii_whitespace())
            .take(5)
            .collect::<Vec<_>>();
        let url_path = url.split('?').next().unwrap_or(url).to_ascii_lowercase();
        if head.starts_with(b"<svg")
            || head.starts_with(b"<?xml")
            || (url_path.ends_with(".svg") && head.starts_with(b"<"))
        {
            Some("svg")
        } else {
            None
        }
    }
}

fn decode_image_data_url(url: &str) -> Option<Vec<u8>> {
    let rest = url.strip_prefix("data:image/")?;
    let (_, b64) = rest.split_once(";base64,")?;
    let mut out = Vec::with_capacity(b64.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u8;
    for &ch in b64.as_bytes() {
        let val = match ch {
            b'A'..=b'Z' => ch - b'A',
            b'a'..=b'z' => ch - b'a' + 26,
            b'0'..=b'9' => ch - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\r' | b'\n' | b' ' => continue,
            _ => return None,
        };
        buf = (buf << 6) | u32::from(val);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    if out.is_empty() { None } else { Some(out) }
}

async fn save_modpack_icon(
    icons_dir: &std::path::Path,
    prefix: &str,
    id_seed: &str,
    icon_url: Option<&str>,
) -> Option<String> {
    let url = icon_url?.trim();
    let bytes = fetch_remote_icon_bytes(url).await?;
    let ext = detect_icon_ext(&bytes, url)?;
    let safe = db::safe_instance_slug(id_seed).to_ascii_lowercase();
    let stem = format!("{prefix}_{safe}");
    tokio::fs::create_dir_all(icons_dir).await.ok()?;
    let target = icons_dir.join(format!("{stem}.{ext}"));
    tokio::fs::write(&target, &bytes).await.ok()?;
    Some(stem)
}

fn sync_selected_pack_version(app: &mut App) {
    match app.create_source {
        CreateSource::Modrinth => {
            let valid = app
                .pack_selected_version_id
                .as_deref()
                .is_some_and(|id| app.filtered_mr_pack_versions().iter().any(|v| v.id == id));
            if !valid {
                app.pack_selected_version_id = app
                    .filtered_mr_pack_versions()
                    .first()
                    .map(|v| v.id.clone());
            }
        }
        CreateSource::CurseForge => {
            let valid = app
                .pack_selected_version_id
                .as_deref()
                .is_some_and(|id| {
                    app.filtered_cf_pack_files()
                        .iter()
                        .any(|f| f.id.to_string() == id)
                });
            if !valid {
                app.pack_selected_version_id = app
                    .filtered_cf_pack_files()
                    .first()
                    .map(|f| f.id.to_string());
            }
        }
        _ => {}
    }
}

fn load_pack_categories(app: &App) -> Task<Message> {
    match app.create_source {
        CreateSource::Modrinth if app.pack_mr_cats.is_empty() => Task::perform(
            async { modrinth::fetch_categories("modpack").await.unwrap_or_default() },
            Message::PackMrCatsLoaded,
        ),
        CreateSource::CurseForge if app.pack_cf_cats.is_empty() => Task::perform(
            async {
                let Some(key) = fetch_curseforge_key_opt().await else {
                    return Vec::new();
                };
                curseforge::fetch_categories(&key, 4471)
                    .await
                    .unwrap_or_default()
            },
            Message::PackCfCatsLoaded,
        ),
        _ => Task::none(),
    }
}

fn select_mr_modpack_task(app: &mut App, project_id: String, set_name: bool) -> Task<Message> {
    if set_name
        && let Some(hit) = app.pack_mr_hits.iter().find(|h| h.project_id == project_id)
    {
        app.create_name = hit.title.clone();
    }
    app.pack_selected_mr_id = Some(project_id.clone());
    app.pack_selected_cf_id = None;
    app.pack_selected_details = None;
    app.pack_mr_versions.clear();
    app.pack_selected_version_id = None;
    app.pack_versions_loading = true;
    Task::perform(
        async move {
            let (details_res, versions_res) = tokio::join!(
                modrinth::fetch_project(&project_id),
                modrinth::list_project_versions(&project_id, None, None),
            );
            Message::PackMrDetailsLoaded {
                project_id,
                details: details_res.ok(),
                versions: versions_res.map_err(|e| e.to_string()),
            }
        },
        std::convert::identity,
    )
}

fn select_cf_modpack_task(app: &mut App, mod_id: u64, set_name: bool) -> Task<Message> {
    if set_name && let Some(hit) = app.pack_cf_hits.iter().find(|h| h.id == mod_id) {
        app.create_name = hit.name.clone();
    }
    app.pack_selected_cf_id = Some(mod_id);
    app.pack_selected_mr_id = None;
    app.pack_selected_details = None;
    app.pack_cf_files.clear();
    app.pack_selected_version_id = None;
    app.pack_versions_loading = true;
    Task::perform(
        async move {
            let files = async {
                let key = fetch_curseforge_key_opt()
                    .await
                    .ok_or_else(|| "Missing CurseForge API key.".to_string())?;
                curseforge::list_mod_files(&key, mod_id, None)
                    .await
                    .map_err(|e| e.to_string())
            }
            .await;
            Message::PackCfFilesLoaded { mod_id, files }
        },
        std::convert::identity,
    )
}

fn start_pack_search(app: &mut App, append: bool) -> Task<Message> {
    if app.pack_loading || (append && !app.pack_has_more) {
        return Task::none();
    }
    app.pack_loading = true;
    let query = app.pack_query.trim().to_string();
    let loader_filter = if app.pack_filter_loader == "All" {
        Vec::new()
    } else {
        vec![app.pack_filter_loader.clone()]
    };
    let version_filter = if app.pack_filter_version == "All" {
        Vec::new()
    } else {
        vec![app.pack_filter_version.clone()]
    };
    let cat_raw = app.pack_filter_category.clone();
    match app.create_source {
        CreateSource::Modrinth => {
            let offset = if append { app.pack_mr_hits.len() as u32 } else { 0 };
            let index = app.pack_mr_sort.api_index().to_string();
            let categories = if cat_raw == "All" || cat_raw.is_empty() {
                Vec::new()
            } else {
                vec![cat_raw]
            };
            Task::perform(
                async move {
                    let filters = ModrinthSearchFilters {
                        query,
                        project_type: Some("modpack".to_string()),
                        loaders: loader_filter,
                        game_versions: version_filter,
                        categories,
                        index,
                        limit: PAGE_LIMIT,
                        offset,
                        ..Default::default()
                    };
                    let res = modrinth::search_projects_with_filters(&filters)
                        .await
                        .map_err(|e| e.to_string());
                    (append, res)
                },
                |(append, result)| Message::PackMrLoaded { append, result },
            )
        }
        CreateSource::CurseForge => {
            let offset = if append { app.pack_cf_hits.len() as u32 } else { 0 };
            let sort_field = app.pack_cf_sort.field_id();
            let game_version = version_filter.into_iter().next();
            let category_ids: Vec<u32> = if cat_raw == "All" || cat_raw.is_empty() {
                Vec::new()
            } else {
                parse_paren_id(&cat_raw)
                    .and_then(|s| s.parse::<u32>().ok())
                    .into_iter()
                    .collect()
            };
            Task::perform(
                async move {
                    let Some(key) = fetch_curseforge_key_opt().await else {
                        return (append, Err("Missing CurseForge API key.".to_string()));
                    };
                    let res = curseforge::search_mods_advanced(
                        &key,
                        &query,
                        Some(4471), // modpacks
                        game_version.as_deref(),
                        &loader_filter,
                        &category_ids,
                        sort_field,
                        PAGE_LIMIT,
                        offset,
                    )
                    .await
                    .map_err(|e| e.to_string());
                    (append, res)
                },
                |(append, result)| Message::PackCfLoaded { append, result },
            )
        }
        _ => {
            app.pack_loading = false;
            Task::none()
        }
    }
}

fn start_download_search(app: &mut App, append: bool) -> Task<Message> {
    if app.dl_loading || (append && !app.dl_has_more) {
        return Task::none();
    }
    let Some(inst) = app.editing_instance().cloned() else {
        return Task::none();
    };
    app.dl_loading = true;
    let query = app.dl_query.trim().to_string();
    let cat = app.dl_category.trim().to_string();

    match app.dl_provider {
        ModProvider::Modrinth => {
            let offset = if append { app.dl_mr_hits.len() as u32 } else { 0 };
            let ptype = modrinth_project_type_for_tab(app.edit_tab).to_string();
            let index = app.dl_mr_sort.api_index().to_string();
            let loaders = if ptype == "mod" && inst.loader != "vanilla" {
                vec![inst.loader.clone()]
            } else {
                Vec::new()
            };
            let game_versions = if inst.game_version.is_empty() {
                Vec::new()
            } else {
                vec![inst.game_version.clone()]
            };
            let categories = if cat.is_empty() || cat == "All Categories" {
                Vec::new()
            } else {
                vec![cat]
            };
            Task::perform(
                async move {
                    let filters = ModrinthSearchFilters {
                        query,
                        project_type: Some(ptype),
                        loaders,
                        game_versions,
                        categories,
                        index,
                        limit: PAGE_LIMIT,
                        offset,
                        ..Default::default()
                    };
                    let res = modrinth::search_projects_with_filters(&filters)
                        .await
                        .map_err(|e| e.to_string());
                    (append, res)
                },
                |(append, result)| Message::DownloadMrLoaded { append, result },
            )
        }
        ModProvider::CurseForge => {
            let offset = if append { app.dl_cf_hits.len() as u32 } else { 0 };
            let class_id = cf_class_id_for_tab(app.edit_tab);
            let sort_field = app.dl_cf_sort.field_id();
            let cat_ids: Vec<u32> = app
                .dl_cf_cats
                .iter()
                .find(|c| c.name == cat)
                .map(|c| vec![c.id])
                .unwrap_or_default();
            let loaders = if class_id == 6 && inst.loader != "vanilla" {
                vec![inst.loader.clone()]
            } else {
                Vec::new()
            };
            let gv = (!inst.game_version.is_empty()).then_some(inst.game_version.clone());
            Task::perform(
                async move {
                    let Some(key) = fetch_curseforge_key_opt().await else {
                        return (append, Err("Missing CurseForge API key.".to_string()));
                    };
                    let res = curseforge::search_mods_advanced(
                        &key,
                        &query,
                        Some(class_id),
                        gv.as_deref(),
                        &loaders,
                        &cat_ids,
                        sort_field,
                        PAGE_LIMIT,
                        offset,
                    )
                    .await
                    .map_err(|e| e.to_string());
                    (append, res)
                },
                |(append, result)| Message::DownloadCfLoaded { append, result },
            )
        }
    }
}

fn load_download_categories(app: &App) -> Task<Message> {
    let tab = app.edit_tab;
    match app.dl_provider {
        ModProvider::Modrinth => {
            let ptype = modrinth_project_type_for_tab(tab).to_string();
            Task::perform(
                async move { modrinth::fetch_categories(&ptype).await.unwrap_or_default() },
                Message::DownloadMrCatsLoaded,
            )
        }
        ModProvider::CurseForge => {
            let class_id = cf_class_id_for_tab(tab);
            Task::perform(
                async move {
                    let Some(key) = fetch_curseforge_key_opt().await else {
                        return Vec::new();
                    };
                    curseforge::fetch_categories(&key, class_id)
                        .await
                        .unwrap_or_default()
                },
                Message::DownloadCfCatsLoaded,
            )
        }
    }
}

fn parse_paren_id(label: &str) -> Option<String> {
    let start = label.rfind('(')?;
    let end = label.rfind(')')?;
    if end > start + 1 {
        Some(label[start + 1..end].to_string())
    } else {
        None
    }
}

fn update(app: &mut App, msg: Message) -> Task<Message> {
    match msg {
        Message::Tick => {
            let exits: Vec<(String, String)> = app
                .core
                .game_exits
                .lock()
                .map(|mut q| std::mem::take(&mut *q))
                .unwrap_or_default();
            let mut tasks: Vec<Task<Message>> = Vec::new();
            for (id, note) in exits {
                app.running_ids.remove(&id);
                app.set_status(note, false);
                tasks.push(reload_instances_task(app.core.clone()));
            }
            if app.editing_instance_id.is_some()
                && app.edit_tab == EditTab::Logs
                && let Some(id) = app.editing_instance_id.clone()
                && let Ok(logs) = app.core.game_logs.lock()
                && let Some(lines) = logs.get(&id)
                && !lines.is_empty()
            {
                app.edit_log_text = lines.join("\n");
            }
            let srv_exits: Vec<(String, String)> = app
                .core
                .server_exits
                .lock()
                .map(|mut q| std::mem::take(&mut *q))
                .unwrap_or_default();
            for (id, note) in srv_exits {
                app.running_server_ids.remove(&id);
                app.set_status(note, false);
            }
            if app.active_nav == NavTab::Servers
                && let Some(sid) = app.selected_server_id.clone()
                && let Ok(logs) = app.core.server_logs.lock()
                && let Some(lines) = logs.get(&sid)
                && !lines.is_empty()
            {
                app.server_log_text = lines.join("\n");
            }
            if app.msa_polling
                && let Some(dev) = app.msa_device.clone()
            {
                let now = std::time::Instant::now();
                if app.msa_next_poll_at.is_none_or(|t| now >= t) {
                    let interval = app.msa_interval_secs.max(dev.interval.max(5));
                    app.msa_next_poll_at = Some(now + Duration::from_secs(interval));
                    let core = app.core.clone();
                    let client_id = auth_msa::resolve_client_id(
                        app.settings.get("msa_client_id").map(String::as_str),
                    )
                    .unwrap_or_default();
                    let device_code = dev.device_code.clone();
                    tasks.push(Task::perform(
                        async move {
                            if client_id.is_empty() {
                                return (
                                    Err("Missing Microsoft OAuth Client ID.".to_string()),
                                    false,
                                );
                            }
                            let poll =
                                match auth_msa::poll_device_code_token(&client_id, &device_code)
                                    .await
                                {
                                    Ok(p) => p,
                                    Err(e) => return (Err(e.to_string()), false),
                                };
                            match poll {
                                DevicePollResult::Pending => (Ok(None), false),
                                DevicePollResult::SlowDown => (Ok(None), true),
                                DevicePollResult::Declined => {
                                    (Err("Microsoft login declined.".to_string()), false)
                                }
                                DevicePollResult::Expired => {
                                    (Err("Device code expired.".to_string()), false)
                                }
                                DevicePollResult::Failed(e) => (Err(e), false),
                                DevicePollResult::Authorized(tok) => {
                                    let res = async {
                                        let (secs, auth) =
                                            auth_msa::complete_msa_login(&client_id, tok)
                                                .await
                                                .map_err(|e| e.to_string())?;
                                        let acc = db::upsert_msa_account(
                                            &core.pool,
                                            &auth.username,
                                            auth.uuid.as_deref(),
                                            auth.skin_url.as_deref(),
                                            auth.cape_url.as_deref(),
                                            auth.owns_minecraft,
                                        )
                                        .await
                                        .map_err(|e| e.to_string())?;
                                        let _ = secrets::store_msa_secrets(&acc.id, &secs).await;
                                        let _ =
                                            db::set_default_account(&core.pool, &acc.id).await;
                                        Ok(Some(acc))
                                    }
                                    .await;
                                    (res, false)
                                }
                            }
                        },
                        |(result, slow_down)| Message::MsaPollResult { result, slow_down },
                    ));
                }
            }
            if app.creating
                && let Ok(snap) = app.core.create_progress.lock()
            {
                app.create_progress = snap.clone();
            }
            if app
                .status_banner_at
                .is_some_and(|t| t.elapsed() >= Duration::from_secs(3))
            {
                app.status_banner = None;
                app.status_banner_at = None;
            }
            Task::batch(tasks)
        }
        Message::DismissBanner => {
            app.status_banner = None;
            app.status_banner_at = None;
            Task::none()
        }
        Message::NavTo(tab) => {
            app.modal = ActiveModal::None;
            app.editing_instance_id = None;
            app.active_nav = tab;
            match tab {
                NavTab::PlayHub => load_play_hub_task(&app.instances),
                NavTab::Create if app.mojang_versions.is_empty() => {
                    load_mojang_versions_task(app.core.clone(), true)
                }
                NavTab::Servers => {
                    let root = app.core.servers_root.clone();
                    let srv_task = Task::perform(
                        async move { servers::list_servers(&root) },
                        Message::ServersReloaded,
                    );
                    if app.mojang_versions.is_empty() {
                        Task::batch([srv_task, load_mojang_versions_task(app.core.clone(), true)])
                    } else {
                        srv_task
                    }
                }
                _ => Task::none(),
            }
        }
        Message::ToggleLanguage => {
            app.lang_vi = !app.lang_vi;
            let val = if app.lang_vi { "vi" } else { "en" }.to_string();
            app.settings.insert("language".to_string(), val.clone());
            let pool = app.core.pool.clone();
            Task::perform(
                async move {
                    let _ = db::set_setting(&pool, "language", &val).await;
                },
                |()| Message::DismissBanner,
            )
        }
        Message::OpenDataFolder => {
            app.modal = ActiveModal::None;
            let _ = instance_ops::open_folder_native(&app.core.data_dir);
            Task::none()
        }
        Message::OpenInstancesFolder => {
            app.modal = ActiveModal::None;
            let _ = instance_ops::open_folder_native(&app.core.instances_root);
            Task::none()
        }
        Message::OpenServersFolder => {
            app.modal = ActiveModal::None;
            let _ = instance_ops::open_folder_native(&app.core.servers_root);
            Task::none()
        }
        Message::OpenIconsFolder => {
            app.modal = ActiveModal::None;
            let _ = instance_ops::open_folder_native(&app.core.icons_dir);
            Task::none()
        }
        Message::InitialLoaded {
            instances,
            accounts,
            java_installs,
            mut settings,
            stats,
            servers,
            cf_key_configured,
            proxy_password,
            proxy_password_configured,
        } => {
            settings.remove("proxy_password");
            if let Some(m) = settings.get("ui_mode")
                && m == "light"
            {
                app.ui_mode = UiMode::Light;
            }
            if let Some(hex) = settings.get("accent_color")
                && hex.trim().starts_with('#')
            {
                app.accent_hex = hex.trim().to_string();
                app.accent_hex_draft = app.accent_hex.clone();
            }
            if let Some(r) = settings.get("ui_radius").and_then(|s| s.parse::<f32>().ok()) {
                app.radius = r.clamp(0.0, 24.0);
            }
            if let Some(lang) = settings.get("language") {
                app.lang_vi = lang == "vi";
            }
            if let Some(wp) = settings.get("wallpaper_path") {
                app.wallpaper_path = wp.clone();
                app.wallpaper_handle = load_wallpaper_handle(wp);
            }
            if let Some(op) = settings.get("wallpaper_opacity").and_then(|s| s.parse::<f32>().ok()) {
                app.wallpaper_opacity = op.clamp(0.15, 0.95);
            }
            app.create_memory = default_memory_mb(&settings).to_string();
            let proxy_cfg = build_proxy_config(&settings, proxy_password);
            if let Err(e) = meta::set_global_proxy(proxy_cfg) {
                app.set_status(format!("Proxy not applied: {e}"), true);
            }
            rebuild_palette(app);
            app.selected_instance_id = instances.first().map(|i| i.id.clone());
            app.selected_server_id = servers.first().map(|s| s.id.clone());
            app.instances = instances;
            app.accounts = accounts;
            app.java_installs = java_installs;
            app.settings = settings;
            app.stats = stats;
            app.servers = servers;
            app.cf_key_configured = cf_key_configured;
            app.proxy_password_configured = proxy_password_configured;
            Task::none()
        }
        Message::InstancesReloaded(res) => {
            match res {
                Ok(list) => {
                    if app
                        .selected_instance_id
                        .as_deref()
                        .is_none_or(|id| !list.iter().any(|i| i.id == id))
                    {
                        app.selected_instance_id = list.first().map(|i| i.id.clone());
                    }
                    app.instances = list;
                }
                Err(e) => app.set_status(e, true),
            }
            Task::none()
        }
        Message::AccountsReloaded(res) => {
            match res {
                Ok(list) => app.accounts = list,
                Err(e) => app.set_status(e, true),
            }
            Task::none()
        }
        Message::JavaReloaded(res) => {
            match res {
                Ok(list) => app.java_installs = list,
                Err(e) => app.set_status(e, true),
            }
            Task::none()
        }
        Message::PlayHubLoaded(snap) => {
            app.play_hub = snap;
            Task::none()
        }
        Message::ServersReloaded(list) => {
            app.servers = list;
            Task::none()
        }
        Message::RefreshPlayHub => load_play_hub_task(&app.instances),
        Message::SelectInstance(id) => {
            app.selected_instance_id = Some(id);
            Task::none()
        }
        Message::EditionFilterChanged(f) => {
            app.edition_filter = f;
            Task::none()
        }
        Message::SortModeChanged(s) => {
            app.sort_mode = s;
            Task::none()
        }
        Message::SearchChanged(q) => {
            app.search_query = q;
            Task::none()
        }
        Message::OpenContextMenu(id) => {
            app.selected_instance_id = Some(id.clone());
            app.modal = ActiveModal::ContextMenu { instance_id: id };
            Task::none()
        }
        Message::CloseModal => {
            app.modal = ActiveModal::None;
            Task::none()
        }
        Message::LaunchInstance {
            id,
            quick_play_world,
            quick_play_server,
        } => {
            app.modal = ActiveModal::None;
            if app.running_ids.contains(&id) || app.creating {
                return Task::none();
            }
            let Some(inst) = app.instances.iter().find(|i| i.id == id).cloned() else {
                return Task::none();
            };
            let core = app.core.clone();
            let account = app.default_account().cloned();
            if inst.edition == "bedrock" {
                let dir = PathBuf::from(inst.instance_dir.unwrap_or_default());
                let ch = inst.loader.clone();
                app.set_status(format!("Launching {}...", inst.name), false);
                return Task::perform(
                    async move {
                        let res = tokio::task::spawn_blocking(move || {
                            bedrock_runtime::launch_bedrock(&ch, &dir)
                        })
                        .await
                        .map_err(|e| e.to_string())
                        .and_then(|r| r);
                        (id, res)
                    },
                    |(id, result)| Message::LaunchResult { id, result },
                );
            }

            app.running_ids.insert(id.clone());
            begin_create_progress(
                app,
                format!("Preparing {}", inst.name),
                "Checking Java & runtime metadata...",
            );
            let quick_play = if let Some(w) = quick_play_world {
                Some(QuickPlayTarget::Singleplayer(w))
            } else {
                quick_play_server.map(QuickPlayTarget::Multiplayer)
            };
            let extra_opts = extra_launch_options_from_settings(&app.settings);
            let msa_client_id = app.settings.get("msa_client_id").cloned();

            Task::perform(
                async move {
                    let result = launch_java_instance(
                        core,
                        inst,
                        account,
                        quick_play,
                        extra_opts,
                        msa_client_id,
                    )
                    .await;
                    (id, result)
                },
                |(id, result)| Message::LaunchResult { id, result },
            )
        }
        Message::LaunchResult { id, result } => {
            if app.running_ids.contains(&id) {
                finish_create_progress(app);
            }
            match result {
                Ok(msg) => app.set_status(msg, false),
                Err(e) => {
                    app.running_ids.remove(&id);
                    let is_abort = e.contains("Aborted");
                    app.set_status(
                        if is_abort {
                            "Launch aborted.".to_string()
                        } else {
                            e
                        },
                        !is_abort,
                    );
                }
            }
            Task::none()
        }
        Message::KillInstance(id) => {
            app.modal = ActiveModal::None;
            if let Ok(mut map) = app.core.running_games.lock()
                && let Some(tx) = map.remove(&id)
            {
                let _ = tx.send(());
            }
            app.running_ids.remove(&id);
            app.set_status("Stop signal sent to game.", false);
            Task::none()
        }
        Message::OpenInstanceFolder(id) => {
            app.modal = ActiveModal::None;
            if let Some(dir) = app
                .instances
                .iter()
                .find(|i| i.id == id)
                .and_then(|i| i.instance_dir.as_deref())
            {
                let _ = instance_ops::open_folder_native(&PathBuf::from(dir));
            }
            Task::none()
        }
        Message::CopyInstance(id) => {
            app.modal = ActiveModal::None;
            let Some(src) = app.instances.iter().find(|i| i.id == id).cloned() else {
                return Task::none();
            };
            let core = app.core.clone();
            Task::perform(
                async move {
                    let src_dir = PathBuf::from(
                        src.instance_dir
                            .clone()
                            .ok_or_else(|| "Instance directory missing.".to_string())?,
                    );
                    let new_id = uuid::Uuid::new_v4().to_string();
                    let new_name = format!("{} (Copy)", src.name);
                    let new_dir = instance_ops::copy_instance_dir(
                        &src_dir,
                        &core.instances_root,
                        &new_id,
                        &new_name,
                    )
                    .await?;
                    db::insert_copied_instance(&core.pool, &src, &new_id, &new_name, &new_dir)
                        .await
                        .map_err(|e| e.to_string())
                },
                Message::CopyResult,
            )
        }
        Message::CopyResult(res) => match res {
            Ok(inst) => {
                app.set_status(format!("Copied as '{}'.", inst.name), false);
                reload_instances_task(app.core.clone())
            }
            Err(e) => {
                app.set_status(e, true);
                Task::none()
            }
        },
        Message::ExportInstance(id) => {
            if let Some(inst) = app.instances.iter().find(|i| i.id == id) {
                app.modal = ActiveModal::ExportOptions {
                    instance_id: inst.id.clone(),
                    name: inst.name.clone(),
                };
            }
            Task::none()
        }
        Message::ExportOptModsToggled(on) => {
            app.export_opts.include_mods = on;
            Task::none()
        }
        Message::ExportOptConfigToggled(on) => {
            app.export_opts.include_config = on;
            Task::none()
        }
        Message::ExportOptPacksToggled(on) => {
            app.export_opts.include_packs = on;
            Task::none()
        }
        Message::ExportOptSavesToggled(on) => {
            app.export_opts.include_saves = on;
            Task::none()
        }
        Message::ExportOptScreenshotsToggled(on) => {
            app.export_opts.include_screenshots = on;
            Task::none()
        }
        Message::ExportOptOptionsTxtToggled(on) => {
            app.export_opts.include_options_txt = on;
            Task::none()
        }
        Message::ConfirmExportInstance => {
            let ActiveModal::ExportOptions { instance_id, .. } = app.modal.clone() else {
                return Task::none();
            };
            app.modal = ActiveModal::None;
            let Some(inst) = app.instances.iter().find(|i| i.id == instance_id).cloned() else {
                return Task::none();
            };
            let opts = app.export_opts.clone();
            let out_dir = app.core.data_dir.join("exports");
            Task::perform(
                async move {
                    let src_dir = PathBuf::from(
                        inst.instance_dir
                            .ok_or_else(|| "Instance directory missing.".to_string())?,
                    );
                    let _ = tokio::fs::create_dir_all(&out_dir).await;
                    let slug = db::safe_instance_slug(&inst.name);
                    let out_zip = out_dir.join(format!("{slug}.zip"));
                    let saved = tokio::task::spawn_blocking(move || {
                        instance_ops::export_instance_zip_with_options(&src_dir, &out_zip, &opts)
                    })
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r)?;
                    let _ = instance_ops::open_folder_native(&out_dir);
                    Ok(format!("Exported to {}", saved.display()))
                },
                Message::ExportResult,
            )
        }
        Message::ExportResult(res) => {
            match res {
                Ok(m) => app.set_status(m, false),
                Err(e) => app.set_status(e, true),
            }
            Task::none()
        }
        Message::PromptChangeGroup(id) => {
            let draft = app
                .instances
                .iter()
                .find(|i| i.id == id)
                .map(|i| i.group_name.clone())
                .unwrap_or_default();
            app.modal = ActiveModal::ChangeGroup {
                instance_id: id,
                draft,
            };
            Task::none()
        }
        Message::ChangeGroupDraft(v) => {
            if let ActiveModal::ChangeGroup { draft, .. } = &mut app.modal {
                *draft = v;
            }
            Task::none()
        }
        Message::PickGroupChip(g) => {
            if let ActiveModal::ChangeGroup { draft, .. } = &mut app.modal {
                *draft = g;
            }
            Task::none()
        }
        Message::ConfirmChangeGroup => {
            let ActiveModal::ChangeGroup { instance_id, draft } = app.modal.clone() else {
                return Task::none();
            };
            app.modal = ActiveModal::None;
            let pool = app.core.pool.clone();
            Task::perform(
                async move {
                    db::set_instance_group(&pool, &instance_id, &draft)
                        .await
                        .map_err(|e| e.to_string())?;
                    Ok(())
                },
                Message::ChangeGroupResult,
            )
        }
        Message::ChangeGroupResult(res) => match res {
            Ok(()) => reload_instances_task(app.core.clone()),
            Err(e) => {
                app.set_status(e, true);
                Task::none()
            }
        },
        Message::PromptDeleteInstance(id) => {
            if let Some(inst) = app.instances.iter().find(|i| i.id == id) {
                app.modal = ActiveModal::ConfirmDelete {
                    instance_id: inst.id.clone(),
                    name: inst.name.clone(),
                };
            }
            Task::none()
        }
        Message::ConfirmDeleteInstance => {
            let ActiveModal::ConfirmDelete { instance_id, name } = app.modal.clone() else {
                return Task::none();
            };
            app.modal = ActiveModal::None;
            let target_dir = app
                .instances
                .iter()
                .find(|i| i.id == instance_id)
                .and_then(|i| i.instance_dir.clone());
            let core = app.core.clone();
            Task::perform(
                async move {
                    if let Some(d) = target_dir {
                        let _ = db::remove_instance_dir_safe(
                            &core.instances_root,
                            &PathBuf::from(d),
                            &instance_id,
                        )
                        .await;
                    }
                    db::delete_instance(&core.pool, &instance_id)
                        .await
                        .map_err(|e| e.to_string())?;
                    Ok(format!("Deleted '{name}'."))
                },
                Message::DeleteResult,
            )
        }
        Message::DeleteResult(res) => match res {
            Ok(m) => {
                app.set_status(m, false);
                reload_instances_task(app.core.clone())
            }
            Err(e) => {
                app.set_status(e, true);
                Task::none()
            }
        },
        Message::CreateSourceChanged(src) => {
            app.create_source = src;
            match src {
                CreateSource::Custom if app.mojang_versions.is_empty() => {
                    load_mojang_versions_task(app.core.clone(), true)
                }
                CreateSource::Bedrock if app.bedrock_versions.is_empty() => {
                    update(app, Message::RefreshBedrockCatalog(false))
                }
                CreateSource::Modrinth => {
                    app.pack_mr_hits.clear();
                    app.pack_has_more = true;
                    app.pack_filter_category = "All".to_string();
                    app.pack_selected_mr_id = None;
                    app.pack_selected_details = None;
                    app.pack_mr_versions.clear();
                    app.pack_selected_version_id = None;
                    let mut tasks = vec![start_pack_search(app, false), load_pack_categories(app)];
                    if app.mojang_versions.is_empty() {
                        tasks.push(load_mojang_versions_task(app.core.clone(), false));
                    }
                    Task::batch(tasks)
                }
                CreateSource::CurseForge => {
                    app.pack_cf_hits.clear();
                    app.pack_has_more = true;
                    app.pack_filter_category = "All".to_string();
                    app.pack_selected_cf_id = None;
                    app.pack_selected_details = None;
                    app.pack_cf_files.clear();
                    app.pack_selected_version_id = None;
                    let mut tasks = vec![start_pack_search(app, false), load_pack_categories(app)];
                    if app.mojang_versions.is_empty() {
                        tasks.push(load_mojang_versions_task(app.core.clone(), false));
                    }
                    Task::batch(tasks)
                }
                CreateSource::ATLauncher | CreateSource::Ftb | CreateSource::Technic => {
                    app.ext_pack_hits.clear();
                    app.pack_loading = true;
                    let q = app.pack_query.trim().to_string();
                    Task::perform(
                        async move {
                            match src {
                                CreateSource::ATLauncher => thirdparty_packs::search_atlauncher(&q)
                                    .await
                                    .map_err(|e| e.to_string()),
                                CreateSource::Ftb => thirdparty_packs::search_ftb(&q)
                                    .await
                                    .map_err(|e| e.to_string()),
                                _ => thirdparty_packs::search_technic(&q)
                                    .await
                                    .map_err(|e| e.to_string()),
                            }
                        },
                        Message::ExtPackLoaded,
                    )
                }
                _ => Task::none(),
            }
        }
        Message::CreateNameChanged(v) => {
            app.create_name = v;
            Task::none()
        }
        Message::CreateGroupChanged(v) => {
            app.create_group = v;
            Task::none()
        }
        Message::CreateLoaderChanged(l) => {
            app.create_loader = l.clone();
            app.create_loader_version.clear();
            app.loader_versions.clear();
            load_loader_versions_task(l, app.create_version.clone())
        }
        Message::CreateVersionChanged(v) => {
            app.create_version = v.clone();
            app.create_loader_version.clear();
            load_loader_versions_task(app.create_loader.clone(), v)
        }
        Message::CreateLoaderVersionChanged(v) => {
            app.create_loader_version = v;
            Task::none()
        }
        Message::CreateSnapshotsToggled(on) => {
            app.create_snapshots = on;
            Task::none()
        }
        Message::MojangVersionsLoaded(res) => match res {
            Ok(list) => {
                if app.create_version.is_empty()
                    && let Some(first) = list.iter().find(|v| v.version_type == "release")
                {
                    app.create_version = first.id.clone();
                }
                app.mojang_versions = list;
                Task::none()
            }
            Err(e) => {
                app.set_status(e, true);
                Task::none()
            }
        },
        Message::LoaderVersionsLoaded(res) => match res {
            Ok(list) => {
                if let Some(first) = list.iter().find(|v| v.stable).or_else(|| list.first()) {
                    app.create_loader_version = first.version.clone();
                }
                app.loader_versions = list;
                Task::none()
            }
            Err(e) => {
                app.set_status(e, true);
                Task::none()
            }
        },
        Message::CreateJavaInstance => {
            if app.create_version.is_empty() {
                app.set_status("Select a Minecraft version first.", true);
                return Task::none();
            }
            let name = if app.create_name.trim().is_empty() {
                format!("Minecraft {}", app.create_version)
            } else {
                app.create_name.trim().to_string()
            };
            begin_create_progress(
                app,
                format!("Creating Java instance: {name}"),
                "Writing instance metadata...",
            );
            let version = app.create_version.clone();
            let loader = app.create_loader.clone();
            let loader_version = (!app.create_loader_version.is_empty())
                .then_some(app.create_loader_version.clone());
            let memory_mb = app
                .create_memory
                .parse::<i64>()
                .unwrap_or_else(|_| default_memory_mb(&app.settings))
                .clamp(512, 32768);
            let group_name = app.create_group.clone();
            let icon_key = app.create_icon_key.clone();
            let core = app.core.clone();
            Task::perform(
                async move {
                    update_create_progress(
                        &core,
                        format!("Creating Java instance: {name}"),
                        0.45,
                        format!("Setting up Minecraft {version} ({loader})..."),
                        0.5,
                        0,
                        0,
                        0,
                        None,
                    );
                    let inst = db::create_instance_with_dir(
                        &core.pool,
                        &core.instances_root,
                        NewInstanceParams {
                            name: &name,
                            edition: "java",
                            game_version: &version,
                            loader: &loader,
                            loader_version: loader_version.as_deref(),
                            memory_mb,
                            group_name: &group_name,
                            icon_key: Some(&icon_key),
                        },
                    )
                    .await?;
                    update_create_progress(
                        &core,
                        format!("Created '{name}'"),
                        1.0,
                        "Done",
                        1.0,
                        0,
                        0,
                        0,
                        None,
                    );
                    Ok(inst)
                },
                Message::CreateInstanceFinished,
            )
        }
        Message::AbortCreate => {
            app.core
                .create_cancel
                .store(true, std::sync::atomic::Ordering::Relaxed);
            app.create_progress.sub_label = "Aborting...".to_string();
            if let Ok(mut p) = app.core.create_progress.lock() {
                p.sub_label = "Aborting...".to_string();
            }
            Task::none()
        }
        Message::CreateInstanceFinished(res) => {
            finish_create_progress(app);
            match res {
                Ok(inst) => {
                    app.icons.load_custom_dir(&app.core.icons_dir);
                    app.selected_instance_id = Some(inst.id.clone());
                    app.active_nav = NavTab::Instances;
                    app.create_name.clear();
                    app.set_status(format!("Created instance '{}'.", inst.name), false);
                    reload_instances_task(app.core.clone())
                }
                Err(e) => {
                    let is_abort = e.contains("Aborted");
                    app.set_status(
                        if is_abort {
                            "Download aborted.".to_string()
                        } else {
                            e
                        },
                        !is_abort,
                    );
                    Task::none()
                }
            }
        }
        Message::RefreshBedrockCatalog(force) => {
            app.bedrock_loading = true;
            let data_dir = app.core.data_dir.clone();
            Task::perform(
                async move { bedrock_runtime::list_bedrock_versions(&data_dir, force).await },
                Message::BedrockCatalogLoaded,
            )
        }
        Message::BedrockCatalogLoaded(list) => {
            app.bedrock_loading = false;
            app.bedrock_versions = list;
            Task::none()
        }
        Message::BedrockChannelChanged(v) => {
            app.bedrock_channel = v;
            Task::none()
        }
        Message::BedrockStatusChanged(v) => {
            app.bedrock_status = v;
            Task::none()
        }
        Message::BedrockSearchChanged(v) => {
            app.bedrock_search = v;
            Task::none()
        }
        Message::CreateBedrockInstance(idx) => {
            let Some(entry) = app.bedrock_versions.get(idx).cloned() else {
                return Task::none();
            };
            begin_create_progress(
                app,
                format!("Preparing Bedrock {}", entry.version),
                "Checking installed packages...",
            );
            let default_mem = default_memory_mb(&app.settings);
            let core = app.core.clone();
            Task::perform(
                async move {
                    let started = std::time::Instant::now();
                    let install_location = if entry.is_installed {
                        entry.install_location.clone()
                    } else {
                        let core_cb = core.clone();
                        let ver_label = entry.version.clone();
                        bedrock_runtime::install_bedrock_package_cancellable(
                            &core.data_dir,
                            &entry,
                            Some(&core.create_cancel),
                            move |stage, msg, cur, total| {
                                let frac = if total > 0 {
                                    cur as f32 / total as f32
                                } else {
                                    0.0
                                };
                                let elapsed = started.elapsed().as_secs_f64().max(0.05);
                                let speed = (cur as f64 / elapsed) as u64;
                                let eta = (total > cur && speed > 0)
                                    .then_some((total - cur) / speed);
                                update_create_progress(
                                    &core_cb,
                                    format!("Preparing Bedrock {ver_label}\n{stage}"),
                                    frac * 0.9,
                                    msg.to_string(),
                                    frac,
                                    cur,
                                    total,
                                    speed,
                                    eta,
                                );
                            },
                        )
                        .await?
                    };
                    if core
                        .create_cancel
                        .load(std::sync::atomic::Ordering::Relaxed)
                    {
                        return Err("Aborted by user.".to_string());
                    }
                    update_create_progress(
                        &core,
                        format!("Creating Bedrock {}", entry.version),
                        0.95,
                        "Saving instance configuration...",
                        0.95,
                        0,
                        0,
                        0,
                        None,
                    );
                    let name = format!("Minecraft Bedrock {}", entry.version);
                    let loader = if entry.channel.eq_ignore_ascii_case("preview") {
                        "preview"
                    } else {
                        "release"
                    };
                    let inst = db::create_instance_with_dir(
                        &core.pool,
                        &core.instances_root,
                        NewInstanceParams {
                            name: &name,
                            edition: "bedrock",
                            game_version: &entry.version,
                            loader,
                            loader_version: None,
                            memory_mb: default_mem,
                            group_name: "",
                            icon_key: Some("bedrock"),
                        },
                    )
                    .await?;
                    if let Some(dir) = inst.instance_dir.as_deref() {
                        let meta = BedrockInstanceMeta {
                            package_family_name: entry.package_family_name,
                            channel: entry.channel,
                            version: entry.version,
                            is_uwp: entry.is_uwp,
                            is_gdk: entry.is_gdk,
                            install_location,
                        };
                        let _ = bedrock_runtime::save_bedrock_instance_meta(
                            &PathBuf::from(dir),
                            &meta,
                        );
                    }
                    Ok(inst)
                },
                Message::BedrockCreateFinished,
            )
        }
        Message::BedrockCreateFinished(res) => {
            finish_create_progress(app);
            match res {
                Ok(inst) => {
                    app.icons.load_custom_dir(&app.core.icons_dir);
                    app.selected_instance_id = Some(inst.id.clone());
                    app.active_nav = NavTab::Instances;
                    app.set_status(format!("Created '{}'.", inst.name), false);
                    reload_instances_task(app.core.clone())
                }
                Err(e) => {
                    let is_abort = e.contains("Aborted");
                    app.set_status(
                        if is_abort {
                            "Operation aborted.".to_string()
                        } else {
                            e
                        },
                        !is_abort,
                    );
                    Task::none()
                }
            }
        }
        Message::PackQueryChanged(q) => {
            app.pack_query = q;
            Task::none()
        }
        Message::PackToggleFilters => {
            app.pack_show_filters = !app.pack_show_filters;
            Task::none()
        }
        Message::PackFilterLoaderChanged(v) => {
            app.pack_filter_loader = v;
            app.pack_has_more = true;
            start_pack_search(app, false)
        }
        Message::PackFilterVersionChanged(v) => {
            app.pack_filter_version = v;
            app.pack_has_more = true;
            start_pack_search(app, false)
        }
        Message::PackFilterCategoryChanged(v) => {
            app.pack_filter_category = v;
            app.pack_has_more = true;
            start_pack_search(app, false)
        }
        Message::PackResetFilters => {
            app.pack_filter_loader = "All".to_string();
            app.pack_filter_version = "All".to_string();
            app.pack_filter_category = "All".to_string();
            app.pack_has_more = true;
            start_pack_search(app, false)
        }
        Message::PackMrCatsLoaded(cats) => {
            app.pack_mr_cats = cats;
            Task::none()
        }
        Message::PackCfCatsLoaded(cats) => {
            app.pack_cf_cats = cats;
            Task::none()
        }
        Message::PackSortMrChanged(s) => {
            app.pack_mr_sort = s;
            app.pack_has_more = true;
            start_pack_search(app, false)
        }
        Message::PackSortCfChanged(s) => {
            app.pack_cf_sort = s;
            app.pack_has_more = true;
            start_pack_search(app, false)
        }
        Message::PackSearchSubmit => {
            if matches!(
                app.create_source,
                CreateSource::ATLauncher | CreateSource::Ftb | CreateSource::Technic
            ) {
                let src = app.create_source;
                update(app, Message::CreateSourceChanged(src))
            } else {
                app.pack_has_more = true;
                start_pack_search(app, false)
            }
        }
        Message::PackScrolled(vp) => {
            if vp.relative_offset().y >= 0.88 && !app.pack_loading && app.pack_has_more {
                start_pack_search(app, true)
            } else {
                Task::none()
            }
        }
        Message::PackMrLoaded { append, result } => {
            app.pack_loading = false;
            match result {
                Ok(hits) => {
                    app.pack_has_more = hits.len() as u32 >= PAGE_LIMIT;
                    let urls: Vec<Option<String>> =
                        hits.iter().map(|h| h.icon_url.clone()).collect();
                    if append {
                        app.pack_mr_hits.extend(hits);
                    } else {
                        app.pack_mr_hits = hits;
                    }
                    let mut tasks = vec![queue_remote_icons(app, urls)];
                    if !append {
                        let keep_sel = app.pack_selected_mr_id.as_deref().is_some_and(|id| {
                            app.pack_mr_hits.iter().any(|h| h.project_id == id)
                        });
                        if !keep_sel && let Some(first) = app.pack_mr_hits.first() {
                            let fid = first.project_id.clone();
                            let set_name = app.create_name.trim().is_empty();
                            tasks.push(select_mr_modpack_task(app, fid, set_name));
                        }
                    }
                    Task::batch(tasks)
                }
                Err(e) => {
                    app.set_status(e, true);
                    Task::none()
                }
            }
        }
        Message::PackCfLoaded { append, result } => {
            app.pack_loading = false;
            match result {
                Ok(hits) => {
                    app.pack_has_more = hits.len() as u32 >= PAGE_LIMIT;
                    let urls: Vec<Option<String>> =
                        hits.iter().map(|h| h.logo_url.clone()).collect();
                    if append {
                        app.pack_cf_hits.extend(hits);
                    } else {
                        app.pack_cf_hits = hits;
                    }
                    let mut tasks = vec![queue_remote_icons(app, urls)];
                    if !append {
                        let keep_sel = app
                            .pack_selected_cf_id
                            .is_some_and(|id| app.pack_cf_hits.iter().any(|h| h.id == id));
                        if !keep_sel && let Some(first) = app.pack_cf_hits.first() {
                            let fid = first.id;
                            let set_name = app.create_name.trim().is_empty();
                            tasks.push(select_cf_modpack_task(app, fid, set_name));
                        }
                    }
                    Task::batch(tasks)
                }
                Err(e) => {
                    app.set_status(e, true);
                    Task::none()
                }
            }
        }
        Message::SelectMrModpack(project_id) => select_mr_modpack_task(app, project_id, true),
        Message::SelectCfModpack(mod_id) => select_cf_modpack_task(app, mod_id, true),
        Message::PackMrDetailsLoaded {
            project_id,
            details,
            versions,
        } => {
            if app.pack_selected_mr_id.as_deref() != Some(project_id.as_str()) {
                return Task::none();
            }
            app.pack_versions_loading = false;
            app.pack_selected_details = details;
            match versions {
                Ok(list) => {
                    app.pack_mr_versions = list;
                    sync_selected_pack_version(app);
                }
                Err(e) => app.set_status(e, true),
            }
            Task::none()
        }
        Message::PackCfFilesLoaded { mod_id, files } => {
            if app.pack_selected_cf_id != Some(mod_id) {
                return Task::none();
            }
            app.pack_versions_loading = false;
            match files {
                Ok(list) => {
                    app.pack_cf_files = list;
                    sync_selected_pack_version(app);
                }
                Err(e) => app.set_status(e, true),
            }
            Task::none()
        }
        Message::PackSelectVersion(vid) => {
            app.pack_selected_version_id = Some(vid);
            Task::none()
        }
        Message::PackTypeReleaseToggled(on) => {
            app.pack_type_release = on;
            sync_selected_pack_version(app);
            Task::none()
        }
        Message::PackTypeBetaToggled(on) => {
            app.pack_type_beta = on;
            sync_selected_pack_version(app);
            Task::none()
        }
        Message::PackTypeAlphaToggled(on) => {
            app.pack_type_alpha = on;
            sync_selected_pack_version(app);
            Task::none()
        }
        Message::InstallSelectedModpack => {
            if app.creating {
                return Task::none();
            }
            let group_name = app.create_group.trim().to_string();
            let chosen_ver = app.pack_selected_version_id.clone();
            let default_mem = default_memory_mb(&app.settings);
            match app.create_source {
                CreateSource::Modrinth => {
                    let Some(project_id) = app.pack_selected_mr_id.clone() else {
                        return Task::none();
                    };
                    let hit = app.pack_mr_hits.iter().find(|h| h.project_id == project_id);
                    let default_title = hit
                        .map(|h| h.title.clone())
                        .unwrap_or_else(|| project_id.clone());
                    let title = if app.create_name.trim().is_empty() {
                        default_title
                    } else {
                        app.create_name.trim().to_string()
                    };
                    let icon_url = hit.and_then(|h| h.icon_url.clone());
                    begin_create_progress(
                        app,
                        format!("Resolving Modrinth modpack:\n{title}"),
                        "Fetching version metadata...",
                    );
                    let core = app.core.clone();
                    Task::perform(
                        async move {
                            let ver = if let Some(vid) = chosen_ver {
                                modrinth::fetch_version(&vid)
                                    .await
                                    .map_err(|e| e.to_string())?
                            } else {
                                let versions =
                                    modrinth::list_project_versions(&project_id, None, None)
                                        .await
                                        .map_err(|e| e.to_string())?;
                                versions.into_iter().next().ok_or_else(|| {
                                    "No versions found for this modpack.".to_string()
                                })?
                            };
                            if core
                                .create_cancel
                                .load(std::sync::atomic::Ordering::Relaxed)
                            {
                                return Err("Aborted by user.".to_string());
                            }
                            let file = modrinth::pick_primary_file(&ver)
                                .ok_or_else(|| "Modpack version has no primary file.".to_string())?;
                            if !instance_ops::is_safe_single_segment_name(&file.filename) {
                                return Err(format!("Unsafe modpack filename: {}", file.filename));
                            }
                            let tmp_path = core.data_dir.join("cache").join(&file.filename);
                            if let Some(parent) = tmp_path.parent() {
                                let _ = tokio::fs::create_dir_all(parent).await;
                            }
                            let res: Result<db::InstanceRecord, String> = async {
                                let client = meta::http_client().map_err(|e| e.to_string())?;
                                let dl_url = file.url.clone();
                                let dl_name = file.filename.clone();
                                let dl_started = std::time::Instant::now();
                                let core_cb = core.clone();
                                update_create_progress(
                                    &core,
                                    format!("Downloading modpack:\n{dl_url}"),
                                    0.02,
                                    format!("Requesting {dl_name}"),
                                    0.0,
                                    0,
                                    0,
                                    0,
                                    None,
                                );
                                mc_runtime::download_file_verified_with_progress(
                                    &client,
                                    &file.url,
                                    &tmp_path,
                                    file.hashes.sha1.as_deref(),
                                    Some(&core.create_cancel),
                                    move |done, total| {
                                        let frac = if total > 0 {
                                            done as f32 / total as f32
                                        } else {
                                            0.0
                                        };
                                        let elapsed = dl_started.elapsed().as_secs_f64().max(0.05);
                                        let speed = (done as f64 / elapsed) as u64;
                                        let eta = (total > done && speed > 0)
                                            .then_some((total - done) / speed);
                                        update_create_progress(
                                            &core_cb,
                                            format!("Downloading modpack:\n{dl_url}"),
                                            0.02 + frac * 0.50,
                                            format!("Requesting {dl_name}"),
                                            frac,
                                            done,
                                            total,
                                            speed,
                                            eta,
                                        );
                                    },
                                )
                                .await
                                .map_err(|e| e.to_string())?;
                                if core
                                    .create_cancel
                                    .load(std::sync::atomic::Ordering::Relaxed)
                                {
                                    return Err("Aborted by user.".to_string());
                                }
                                update_create_progress(
                                    &core,
                                    format!("Extracting modpack:\n{title}"),
                                    0.55,
                                    "Reading modpack index & icon...",
                                    0.5,
                                    0,
                                    0,
                                    0,
                                    None,
                                );
                                let summary = modpacks::inspect_mrpack(&tmp_path)
                                    .map_err(|e| e.to_string())?;
                                let icon_key = save_modpack_icon(
                                    &core.icons_dir,
                                    "modrinth",
                                    &project_id,
                                    icon_url.as_deref(),
                                )
                                .await
                                .unwrap_or_else(|| "modrinth".to_string());
                                let inst = db::create_instance_with_dir(
                                    &core.pool,
                                    &core.instances_root,
                                    NewInstanceParams {
                                        name: &title,
                                        edition: "java",
                                        game_version: &summary.game_version,
                                        loader: &summary.loader,
                                        loader_version: summary.loader_version.as_deref(),
                                        memory_mb: default_mem,
                                        group_name: &group_name,
                                        icon_key: Some(&icon_key),
                                    },
                                )
                                .await?;
                                let dir =
                                    PathBuf::from(inst.instance_dir.clone().unwrap_or_default());
                                let core_mod = core.clone();
                                let title_mod = title.clone();
                                modpacks::install_mrpack_into_instance_cancellable(
                                    &tmp_path,
                                    &dir,
                                    Some(&core.create_cancel),
                                    move |prog| {
                                        let frac = if prog.total > 0 {
                                            prog.current as f32 / prog.total as f32
                                        } else {
                                            0.0
                                        };
                                        update_create_progress(
                                            &core_mod,
                                            format!("Installing modpack:\n{title_mod}"),
                                            0.58 + frac * 0.42,
                                            prog.message,
                                            frac,
                                            0,
                                            0,
                                            0,
                                            None,
                                        );
                                    },
                                )
                                .await
                                .map_err(|e| e.to_string())?;
                                Ok(inst)
                            }
                            .await;
                            let _ = tokio::fs::remove_file(&tmp_path).await;
                            res
                        },
                        Message::CreateInstanceFinished,
                    )
                }
                CreateSource::CurseForge => {
                    let Some(mod_id) = app.pack_selected_cf_id else {
                        return Task::none();
                    };
                    let hit = app.pack_cf_hits.iter().find(|h| h.id == mod_id);
                    let default_title = hit
                        .map(|h| h.name.clone())
                        .unwrap_or_else(|| format!("CF-{mod_id}"));
                    let title = if app.create_name.trim().is_empty() {
                        default_title
                    } else {
                        app.create_name.trim().to_string()
                    };
                    let icon_url = hit.and_then(|h| h.logo_url.clone());
                    let target_file_id = chosen_ver.and_then(|s| s.parse::<u64>().ok());
                    begin_create_progress(
                        app,
                        format!("Fetching CurseForge modpack:\n{title}"),
                        "Resolving project files...",
                    );
                    let core = app.core.clone();
                    Task::perform(
                        async move {
                            let key = fetch_curseforge_key_opt()
                                .await
                                .ok_or_else(|| "Missing CurseForge API key.".to_string())?;
                            let files = curseforge::list_mod_files(&key, mod_id, None)
                                .await
                                .map_err(|e| e.to_string())?;
                            if core.create_cancel.load(Ordering::Relaxed) {
                                return Err("Aborted by user.".to_string());
                            }
                            let file = target_file_id
                                .and_then(|fid| files.iter().find(|f| f.id == fid))
                                .or_else(|| files.first())
                                .ok_or_else(|| {
                                    "No files available for this modpack.".to_string()
                                })?;
                            if !instance_ops::is_safe_single_segment_name(&file.file_name) {
                                return Err(format!(
                                    "Unsafe CurseForge modpack file name: {}",
                                    file.file_name
                                ));
                            }
                            let dl_url = file.download_url.clone().ok_or_else(|| {
                                format!(
                                    "CurseForge blocked direct download for '{}' (third-party downloads disabled).",
                                    file.file_name
                                )
                            })?;
                            let tmp_path = core.data_dir.join("cache").join(&file.file_name);
                            if let Some(parent) = tmp_path.parent() {
                                let _ = tokio::fs::create_dir_all(parent).await;
                            }
                            let client = meta::http_client().map_err(|e| e.to_string())?;
                            let dl_name = file.file_name.clone();
                            let dl_disp = file.display_name.clone();
                            let dl_started = std::time::Instant::now();
                            let core_cb = core.clone();
                            update_create_progress(
                                &core,
                                format!("Downloading modpack:\n{dl_disp}"),
                                0.04,
                                format!("Requesting {dl_name}"),
                                0.0,
                                0,
                                0,
                                0,
                                None,
                            );
                            mc_runtime::download_file_verified_with_progress(
                                &client,
                                &dl_url,
                                &tmp_path,
                                file.sha1.as_deref(),
                                Some(&core.create_cancel),
                                move |done, total| {
                                    let frac = if total > 0 {
                                        done as f32 / total as f32
                                    } else {
                                        0.0
                                    };
                                    let elapsed = dl_started.elapsed().as_secs_f64().max(0.05);
                                    let speed = (done as f64 / elapsed) as u64;
                                    let eta = (total > done && speed > 0)
                                        .then_some((total - done) / speed);
                                    update_create_progress(
                                        &core_cb,
                                        format!("Downloading modpack:\n{dl_disp}"),
                                        0.04 + frac * 0.40,
                                        format!("Downloading {dl_name}"),
                                        frac,
                                        done,
                                        total,
                                        speed,
                                        eta,
                                    );
                                },
                            )
                            .await
                            .map_err(|e| e.to_string())?;
                            if core.create_cancel.load(Ordering::Relaxed) {
                                return Err("Aborted by user.".to_string());
                            }
                            update_create_progress(
                                &core,
                                format!("Inspecting modpack:\n{title}"),
                                0.46,
                                "Reading manifest.json & icon...",
                                0.5,
                                0,
                                0,
                                0,
                                None,
                            );
                            let summary = modpacks::inspect_cf_modpack_zip(&tmp_path)
                                .map_err(|e| e.to_string())?;
                            let icon_key = save_modpack_icon(
                                &core.icons_dir,
                                "curseforge",
                                &mod_id.to_string(),
                                icon_url.as_deref(),
                            )
                            .await
                            .unwrap_or_else(|| "flame".to_string());
                            if core.create_cancel.load(Ordering::Relaxed) {
                                return Err("Aborted by user.".to_string());
                            }
                            let inst = db::create_instance_with_dir(
                                &core.pool,
                                &core.instances_root,
                                NewInstanceParams {
                                    name: &title,
                                    edition: "java",
                                    game_version: &summary.game_version,
                                    loader: &summary.loader,
                                    loader_version: summary.loader_version.as_deref(),
                                    memory_mb: default_mem,
                                    group_name: &group_name,
                                    icon_key: Some(&icon_key),
                                },
                            )
                            .await?;
                            let dir = PathBuf::from(inst.instance_dir.clone().unwrap_or_default());
                            let core_mod = core.clone();
                            let title_mod = title.clone();
                            let install_res = modpacks::install_cf_modpack_into_instance(
                                &key,
                                &tmp_path,
                                &dir,
                                Some(&core.create_cancel),
                                move |prog| {
                                    let frac = if prog.total > 0 {
                                        prog.current as f32 / prog.total as f32
                                    } else {
                                        0.0
                                    };
                                    update_create_progress(
                                        &core_mod,
                                        format!("Installing modpack:\n{title_mod}"),
                                        0.50 + frac * 0.50,
                                        prog.message,
                                        frac,
                                        0,
                                        0,
                                        0,
                                        None,
                                    );
                                },
                            )
                            .await
                            .map_err(|e| e.to_string())?;
                            Ok((inst, install_res.downloaded, install_res.blocked_files))
                        },
                        Message::CfModpackFinished,
                    )
                }
                _ => Task::none(),
            }
        }
        Message::CfModpackFinished(res) => {
            finish_create_progress(app);
            match res {
                Ok((inst, downloaded, blocked_files)) => {
                    app.icons.load_custom_dir(&app.core.icons_dir);
                    app.selected_instance_id = Some(inst.id.clone());
                    app.active_nav = NavTab::Instances;
                    app.create_name.clear();
                    if blocked_files.is_empty() {
                        app.set_status(
                            format!("Installed '{}' ({downloaded} mod(s)).", inst.name),
                            false,
                        );
                    } else {
                        let count = blocked_files.len();
                        app.set_status(
                            format!(
                                "Installed '{}' ({downloaded} mod(s); {count} blocked).",
                                inst.name
                            ),
                            true,
                        );
                        app.modal = ActiveModal::CfBlockedSummary {
                            pack_name: inst.name.clone(),
                            downloaded,
                            blocked_files,
                        };
                    }
                    reload_instances_task(app.core.clone())
                }
                Err(e) => {
                    let is_abort = e.contains("Aborted");
                    app.set_status(
                        if is_abort {
                            "Download aborted.".to_string()
                        } else {
                            e
                        },
                        !is_abort,
                    );
                    Task::none()
                }
            }
        }
        Message::InstallExternalPack {
            source,
            pack_id,
            name,
        } => {
            if app.creating {
                return Task::none();
            }
            let title = if app.create_name.trim().is_empty() {
                name
            } else {
                app.create_name.trim().to_string()
            };
            let group_name = app.create_group.trim().to_string();
            let default_mem = default_memory_mb(&app.settings);
            let icon_key = match source {
                CreateSource::ATLauncher => "atlauncher",
                CreateSource::Ftb => "ftb",
                _ => "technic",
            }
            .to_string();
            begin_create_progress(
                app,
                format!("Resolving modpack:\n{title}"),
                "Fetching version manifest...",
            );
            let core = app.core.clone();
            Task::perform(
                async move {
                    let versions = match source {
                        CreateSource::ATLauncher => {
                            thirdparty_packs::list_atlauncher_versions(&pack_id).await?
                        }
                        CreateSource::Ftb => thirdparty_packs::list_ftb_versions(&pack_id).await?,
                        _ => thirdparty_packs::list_technic_versions(&pack_id).await?,
                    };
                    if core.create_cancel.load(Ordering::Relaxed) {
                        return Err("Aborted by user.".to_string());
                    }
                    let ver = if matches!(source, CreateSource::Ftb) {
                        versions
                            .into_iter()
                            .find(|v| !v.files.is_empty())
                            .ok_or_else(|| {
                                "No downloadable file list returned by FTB. Use Open Page.".to_string()
                            })?
                    } else {
                        versions
                            .into_iter()
                            .find(|v| v.download_url.is_some())
                            .ok_or_else(|| {
                                "No direct download URL provided by this catalog. Use Open Page."
                                    .to_string()
                            })?
                    };
                    let mc_ver = ver
                        .mc_version
                        .clone()
                        .unwrap_or_else(|| "1.20.1".to_string());
                    let loader = normalize_pack_loader(ver.loader.as_deref());
                    let client = meta::http_client().map_err(|e| e.to_string())?;
                    let inst = db::create_instance_with_dir(
                        &core.pool,
                        &core.instances_root,
                        NewInstanceParams {
                            name: &title,
                            edition: "java",
                            game_version: &mc_ver,
                            loader,
                            loader_version: None,
                            memory_mb: default_mem,
                            group_name: &group_name,
                            icon_key: Some(&icon_key),
                        },
                    )
                    .await?;
                    let dir = PathBuf::from(inst.instance_dir.clone().unwrap_or_default());
                    if let Some(dl_url) = ver.download_url.clone() {
                        let cache_name = format!(
                            "{}-{}.zip",
                            db::safe_instance_slug(&pack_id),
                            db::safe_instance_slug(&ver.id)
                        );
                        let tmp_path = core.data_dir.join("cache").join(cache_name);
                        if let Some(parent) = tmp_path.parent() {
                            let _ = tokio::fs::create_dir_all(parent).await;
                        }
                        let started = std::time::Instant::now();
                        let core_cb = core.clone();
                        let title_cb = title.clone();
                        mc_runtime::download_file_verified_with_progress(
                            &client,
                            &dl_url,
                            &tmp_path,
                            None,
                            Some(&core.create_cancel),
                            move |done, total| {
                                let frac = if total > 0 {
                                    done as f32 / total as f32
                                } else {
                                    0.0
                                };
                                let elapsed = started.elapsed().as_secs_f64().max(0.05);
                                let speed = (done as f64 / elapsed) as u64;
                                let eta = (total > done && speed > 0)
                                    .then_some((total - done) / speed);
                                update_create_progress(
                                    &core_cb,
                                    format!("Downloading modpack:\n{title_cb}"),
                                    frac * 0.85,
                                    format!("Downloading {title_cb}"),
                                    frac,
                                    done,
                                    total,
                                    speed,
                                    eta,
                                );
                            },
                        )
                        .await
                        .map_err(|e| e.to_string())?;
                        if core.create_cancel.load(Ordering::Relaxed) {
                            return Err("Aborted by user.".to_string());
                        }
                        update_create_progress(
                            &core,
                            format!("Extracting modpack:\n{title}"),
                            0.9,
                            "Unpacking archive...",
                            0.9,
                            0,
                            0,
                            0,
                            None,
                        );
                        tokio::task::spawn_blocking(move || {
                            modpacks::import_generic_zip(&tmp_path, &dir)
                                .map_err(|e| e.to_string())
                        })
                        .await
                        .map_err(|e| e.to_string())
                        .and_then(|r| r)?;
                    } else {
                        let total = ver.files.len();
                        for (idx, f) in ver.files.iter().enumerate() {
                            if core.create_cancel.load(Ordering::Relaxed) {
                                return Err("Aborted by user.".to_string());
                            }
                            if !archive_path::is_safe_relative_archive_path(&f.path) {
                                continue;
                            }
                            let dest = dir.join(&f.path);
                            let frac = idx as f32 / total.max(1) as f32;
                            update_create_progress(
                                &core,
                                format!("Installing FTB modpack:\n{title}"),
                                frac,
                                format!("Downloading {}/{} ({})", idx + 1, total, f.path),
                                frac,
                                0,
                                0,
                                0,
                                None,
                            );
                            mc_runtime::download_file_verified_with_progress(
                                &client,
                                &f.url,
                                &dest,
                                f.sha1.as_deref(),
                                Some(&core.create_cancel),
                                |_, _| {},
                            )
                            .await
                            .map_err(|e| e.to_string())?;
                        }
                    }
                    Ok(inst)
                },
                Message::CreateInstanceFinished,
            )
        }
        Message::ImportPathChanged(p) => {
            app.import_path = p;
            Task::none()
        }
        Message::BrowseImportFile => Task::perform(
            async {
                tokio::task::spawn_blocking(|| instance_ops::pick_local_file_native("mrpack"))
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r)
            },
            Message::ImportFilePicked,
        ),
        Message::ImportFilePicked(res) => {
            match res {
                Ok(Some(p)) => app.import_path = p,
                Ok(None) => {}
                Err(e) => app.set_status(e, true),
            }
            Task::none()
        }
        Message::RunImportModpack => {
            let path = PathBuf::from(app.import_path.trim());
            if !path.is_file() {
                app.set_status("File does not exist.", true);
                return Task::none();
            }
            begin_create_progress(
                app,
                format!("Importing modpack:\n{}", path.display()),
                "Inspecting archive...",
            );
            let default_mem = default_memory_mb(&app.settings);
            let core = app.core.clone();
            Task::perform(
                async move {
                    let is_mrpack = path
                        .extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("mrpack"));
                    if is_mrpack {
                        let summary = modpacks::inspect_mrpack(&path).map_err(|e| e.to_string())?;
                        if core.create_cancel.load(Ordering::Relaxed) {
                            return Err("Aborted by user.".to_string());
                        }
                        let inst = db::create_instance_with_dir(
                            &core.pool,
                            &core.instances_root,
                            NewInstanceParams {
                                name: &summary.name,
                                edition: "java",
                                game_version: &summary.game_version,
                                loader: &summary.loader,
                                loader_version: summary.loader_version.as_deref(),
                                memory_mb: default_mem,
                                group_name: "",
                                icon_key: Some("modrinth"),
                            },
                        )
                        .await?;
                        let dir = PathBuf::from(inst.instance_dir.clone().unwrap_or_default());
                        let core_mod = core.clone();
                        let pack_name = summary.name.clone();
                        modpacks::install_mrpack_into_instance_cancellable(
                            &path,
                            &dir,
                            Some(&core.create_cancel),
                            move |prog| {
                                let frac = if prog.total > 0 {
                                    prog.current as f32 / prog.total as f32
                                } else {
                                    0.0
                                };
                                update_create_progress(
                                    &core_mod,
                                    format!("Importing modpack:\n{pack_name}"),
                                    0.1 + frac * 0.9,
                                    prog.message,
                                    frac,
                                    0,
                                    0,
                                    0,
                                    None,
                                );
                            },
                        )
                        .await
                        .map_err(|e| e.to_string())?;
                        Ok(inst)
                    } else {
                        let name = path
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("Imported Instance")
                            .to_string();
                        let inst = db::create_instance_with_dir(
                            &core.pool,
                            &core.instances_root,
                            NewInstanceParams {
                                name: &name,
                                edition: "java",
                                game_version: "1.21.4",
                                loader: "vanilla",
                                loader_version: None,
                                memory_mb: default_mem,
                                group_name: "",
                                icon_key: Some("grass"),
                            },
                        )
                        .await?;
                        let dir = PathBuf::from(inst.instance_dir.clone().unwrap_or_default());
                        tokio::task::spawn_blocking(move || {
                            modpacks::import_generic_zip(&path, &dir).map_err(|e| e.to_string())
                        })
                        .await
                        .map_err(|e| e.to_string())
                        .and_then(|r| r)?;
                        Ok(inst)
                    }
                },
                Message::CreateInstanceFinished,
            )
        }
        Message::OpenEditInstance(id) => {
            app.modal = ActiveModal::None;
            if let Some(inst) = app.instances.iter().find(|i| i.id == id).cloned() {
                app.editing_instance_id = Some(inst.id);
                app.edit_name = inst.name;
                app.edit_group = inst.group_name;
                app.edit_memory = inst.memory_mb.to_string();
                app.edit_java_path = inst.java_path.unwrap_or_default();
                app.edit_game_version = inst.game_version.clone();
                app.edit_loader = inst.loader.clone();
                app.edit_loader_version = inst.loader_version.clone().unwrap_or_default();
                app.edit_loader_versions.clear();
                app.edit_loader_loading = false;
                app.edit_notes_content = text_editor::Content::with_text(&inst.notes);
                app.edit_icon_key = inst.icon_key;
                app.edit_tab = EditTab::Mods;
                app.edit_content.clear();
                app.edit_content_icons.clear();
                app.edit_mod_updates.clear();
                app.edit_selected_file = None;
                let dir = inst.instance_dir.clone().unwrap_or_default();
                if inst.edition == "bedrock" {
                    app.bedrock_edit_tab = BedrockEditTab::BedrockSettings;
                    app.bedrock_pack_tab = BedrockPackTab::Worlds;
                    if let Some(meta) = bedrock_runtime::load_bedrock_instance_meta(&PathBuf::from(&dir)) {
                        app.bedrock_family = meta.package_family_name;
                        app.bedrock_is_uwp = meta.is_uwp;
                        app.bedrock_is_gdk = meta.is_gdk;
                        app.bedrock_install_path = meta.install_location;
                    } else {
                        app.bedrock_family = if inst.loader.eq_ignore_ascii_case("preview") {
                            bedrock_runtime::BEDROCK_PREVIEW_FAMILY
                        } else {
                            bedrock_runtime::BEDROCK_RELEASE_FAMILY
                        }
                        .to_string();
                        app.bedrock_is_uwp = true;
                        app.bedrock_is_gdk = false;
                        app.bedrock_install_path.clear();
                    }
                    return load_bedrock_packs_task(
                        app.bedrock_family.clone(),
                        dir,
                        app.bedrock_pack_tab,
                    );
                }
                let rollback_task = Task::perform(
                    async move {
                        let d = PathBuf::from(dir);
                        tokio::task::spawn_blocking(move || instance_ops::has_mods_rollback(&d))
                            .await
                            .unwrap_or(false)
                    },
                    Message::HasRollbackLoaded,
                );
                return Task::batch([load_edit_content_task(app, EditTab::Mods), rollback_task]);
            }
            Task::none()
        }
        Message::CloseEditInstance => {
            app.editing_instance_id = None;
            Task::none()
        }
        Message::EditTabChanged(tab) => {
            app.edit_tab = tab;
            app.edit_selected_file = None;
            let Some(dir_str) = app.editing_instance().and_then(|i| i.instance_dir.clone()) else {
                return Task::none();
            };
            match tab {
                EditTab::Logs => update(app, Message::LoadEditLog),
                EditTab::Worlds => Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            instance_ops::list_content_items(&PathBuf::from(dir_str), "saves")
                        })
                        .await
                        .map_err(|e| e.to_string())
                        .and_then(|r| r)
                    },
                    Message::EditWorldsLoaded,
                ),
                EditTab::Screenshots => Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            instance_ops::list_content_items(&PathBuf::from(dir_str), "screenshots")
                        })
                        .await
                        .map_err(|e| e.to_string())
                        .and_then(|r| r)
                    },
                    Message::EditScreenshotsLoaded,
                ),
                EditTab::Servers => Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let path = PathBuf::from(dir_str).join("servers.dat");
                            std::fs::read(path)
                                .ok()
                                .map(|b| play_hub::parse_servers_dat(&b))
                                .unwrap_or_default()
                        })
                        .await
                        .unwrap_or_default()
                    },
                    Message::EditServersLoaded,
                ),
                EditTab::OtherLogs => Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let logs_dir = PathBuf::from(dir_str).join("logs");
                            let mut out = Vec::new();
                            if let Ok(entries) = std::fs::read_dir(logs_dir) {
                                for e in entries.flatten() {
                                    if e.path().is_file()
                                        && let Some(name) = e.file_name().to_str()
                                    {
                                        out.push(name.to_string());
                                    }
                                }
                            }
                            out.sort();
                            out
                        })
                        .await
                        .unwrap_or_default()
                    },
                    Message::OtherLogsLoaded,
                ),
                EditTab::Version => {
                    let mut tasks = Vec::new();
                    if app.mojang_versions.is_empty() {
                        tasks.push(load_mojang_versions_task(app.core.clone(), true));
                    }
                    if app.edit_loader != "vanilla" && app.edit_loader_versions.is_empty() {
                        app.edit_loader_loading = true;
                        tasks.push(load_edit_loader_versions_task(
                            app.edit_loader.clone(),
                            app.edit_game_version.clone(),
                        ));
                    }
                    Task::batch(tasks)
                }
                _ => load_edit_content_task(app, tab),
            }
        }
        Message::EditNameChanged(v) => {
            app.edit_name = v;
            Task::none()
        }
        Message::EditGroupChanged(v) => {
            app.edit_group = v;
            Task::none()
        }
        Message::EditMemoryChanged(v) => {
            app.edit_memory = v;
            Task::none()
        }
        Message::EditJavaPathChanged(v) => {
            app.edit_java_path = v;
            Task::none()
        }
        Message::EditGameVersionChanged(v) => {
            app.edit_game_version = v.clone();
            app.edit_loader_version.clear();
            app.edit_loader_versions.clear();
            if app.edit_loader != "vanilla" && !v.is_empty() {
                app.edit_loader_loading = true;
                load_edit_loader_versions_task(app.edit_loader.clone(), v)
            } else {
                app.edit_loader_loading = false;
                Task::none()
            }
        }
        Message::EditLoaderChanged(l) => {
            app.edit_loader = l.clone();
            app.edit_loader_version.clear();
            app.edit_loader_versions.clear();
            if l != "vanilla" && !app.edit_game_version.is_empty() {
                app.edit_loader_loading = true;
                load_edit_loader_versions_task(l, app.edit_game_version.clone())
            } else {
                app.edit_loader_loading = false;
                Task::none()
            }
        }
        Message::EditLoaderVersionChanged(v) => {
            app.edit_loader_version = v;
            Task::none()
        }
        Message::RefreshEditVersions => {
            let mut tasks = vec![load_mojang_versions_task(app.core.clone(), true)];
            if app.edit_loader != "vanilla" && !app.edit_game_version.is_empty() {
                app.edit_loader_loading = true;
                tasks.push(load_edit_loader_versions_task(
                    app.edit_loader.clone(),
                    app.edit_game_version.clone(),
                ));
            }
            Task::batch(tasks)
        }
        Message::EditLoaderVersionsLoaded(res) => {
            app.edit_loader_loading = false;
            match res {
                Ok(list) => {
                    if app.edit_loader_version.is_empty()
                        && let Some(first) =
                            list.iter().find(|v| v.stable).or_else(|| list.first())
                    {
                        app.edit_loader_version = first.version.clone();
                    }
                    app.edit_loader_versions = list;
                }
                Err(e) => app.set_status(e, true),
            }
            Task::none()
        }
        Message::AddLocalModJar => Task::perform(
            async {
                tokio::task::spawn_blocking(|| instance_ops::pick_local_file_native("jar"))
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r)
            },
            Message::LocalModJarPicked,
        ),
        Message::LocalModJarPicked(res) => match res {
            Ok(Some(path_str)) => {
                let Some(dir) = app.editing_instance().and_then(|i| i.instance_dir.clone()) else {
                    return Task::none();
                };
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            instance_ops::copy_local_content_file(
                                &PathBuf::from(dir),
                                "mods",
                                &PathBuf::from(path_str),
                            )
                        })
                        .await
                        .map_err(|e| e.to_string())
                        .and_then(|r| r)
                    },
                    Message::ContentOpFinished,
                )
            }
            Ok(None) => Task::none(),
            Err(e) => {
                app.set_status(e, true);
                Task::none()
            }
        },
        Message::EditNotesAction(action) => {
            app.edit_notes_content.perform(action);
            Task::none()
        }
        Message::SaveEditInstance => {
            let Some(inst) = app.editing_instance().cloned() else {
                return Task::none();
            };
            let pool = app.core.pool.clone();
            let name = app.edit_name.trim().to_string();
            let group = app.edit_group.clone();
            let memory_mb = app
                .edit_memory
                .parse::<i64>()
                .unwrap_or(inst.memory_mb)
                .clamp(512, 32768);
            let java_path = (!app.edit_java_path.trim().is_empty())
                .then_some(app.edit_java_path.trim().to_string());
            let (game_version, loader, loader_version) = if inst.edition == "java" {
                let gv = if app.edit_game_version.trim().is_empty() {
                    inst.game_version.clone()
                } else {
                    app.edit_game_version.trim().to_string()
                };
                let ld = if app.edit_loader.trim().is_empty() {
                    inst.loader.clone()
                } else {
                    app.edit_loader.trim().to_string()
                };
                let lv = if ld == "vanilla" {
                    None
                } else {
                    (!app.edit_loader_version.trim().is_empty())
                        .then_some(app.edit_loader_version.trim().to_string())
                };
                (gv, ld, lv)
            } else {
                (
                    inst.game_version.clone(),
                    inst.loader.clone(),
                    inst.loader_version.clone(),
                )
            };
            let notes = app.edit_notes_content.text();
            let icon_key = app.edit_icon_key.clone();
            if inst.edition == "bedrock"
                && let Some(dir) = inst.instance_dir.as_deref()
            {
                let meta = BedrockInstanceMeta {
                    package_family_name: app.bedrock_family.trim().to_string(),
                    channel: bedrock_runtime::channel_for_family(&app.bedrock_family).to_string(),
                    version: inst.game_version.clone(),
                    is_uwp: app.bedrock_is_uwp,
                    is_gdk: app.bedrock_is_gdk,
                    install_location: app.bedrock_install_path.clone(),
                };
                let _ = bedrock_runtime::save_bedrock_instance_meta(&PathBuf::from(dir), &meta);
            }
            Task::perform(
                async move {
                    db::update_instance(
                        &pool,
                        InstanceUpdateParams {
                            id: &inst.id,
                            name: &name,
                            game_version: &game_version,
                            loader: &loader,
                            loader_version: loader_version.as_deref(),
                            java_path: java_path.as_deref(),
                            memory_mb,
                            group_name: &group,
                            notes: &notes,
                            icon_key: Some(&icon_key),
                        },
                    )
                    .await?
                    .ok_or_else(|| "Instance no longer exists.".to_string())
                },
                Message::SaveEditFinished,
            )
        }
        Message::SaveEditFinished(res) => match res {
            Ok(inst) => {
                app.edit_game_version = inst.game_version.clone();
                app.edit_loader = inst.loader.clone();
                app.edit_loader_version = inst.loader_version.clone().unwrap_or_default();
                app.set_status(format!("Saved '{}'.", inst.name), false);
                reload_instances_task(app.core.clone())
            }
            Err(e) => {
                app.set_status(e, true);
                Task::none()
            }
        },
        Message::ContentLoaded { category, items } => {
            if app.edit_tab.content_category() == Some(category.as_str()) {
                match items {
                    Ok(list) => {
                        app.edit_content_icons.clear();
                        for item in &list {
                            if let Some(url) = item.icon_data_url.as_deref()
                                && let Some(bytes) = decode_image_data_url(url)
                            {
                                app.edit_content_icons
                                    .insert(item.file_name.clone(), image::Handle::from_bytes(bytes));
                            }
                        }
                        app.edit_content = list;
                    }
                    Err(e) => app.set_status(e, true),
                }
            }
            Task::none()
        }
        Message::ToggleContentItem(file_name) => {
            let Some(cat) = app.edit_tab.content_category().map(ToString::to_string) else {
                return Task::none();
            };
            let Some(dir) = app.editing_instance().and_then(|i| i.instance_dir.clone()) else {
                return Task::none();
            };
            Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        instance_ops::toggle_content_item(&PathBuf::from(dir), &cat, &file_name)
                    })
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r)
                },
                Message::ContentOpFinished,
            )
        }
        Message::DeleteContentItem(file_name) => {
            let Some(cat) = app.edit_tab.content_category().map(ToString::to_string) else {
                return Task::none();
            };
            let Some(dir) = app.editing_instance().and_then(|i| i.instance_dir.clone()) else {
                return Task::none();
            };
            Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        instance_ops::delete_content_item(&PathBuf::from(dir), &cat, &file_name)
                            .map(|()| "Removed item.".to_string())
                    })
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r)
                },
                Message::ContentOpFinished,
            )
        }
        Message::ContentOpFinished(res) => {
            app.cf_identifying = false;
            match res {
                Ok(msg) => {
                    app.set_status(msg, false);
                    load_edit_content_task(app, app.edit_tab)
                }
                Err(e) => {
                    app.set_status(e, true);
                    Task::none()
                }
            }
        }
        Message::AddLocalContentFile => Task::perform(
            async {
                tokio::task::spawn_blocking(|| instance_ops::pick_local_file_native("jar"))
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r)
            },
            Message::LocalContentPicked,
        ),
        Message::LocalContentPicked(res) => match res {
            Ok(Some(path_str)) => {
                let Some(cat) = app.edit_tab.content_category().map(ToString::to_string) else {
                    return Task::none();
                };
                let Some(dir) = app.editing_instance().and_then(|i| i.instance_dir.clone()) else {
                    return Task::none();
                };
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            instance_ops::copy_local_content_file(
                                &PathBuf::from(dir),
                                &cat,
                                &PathBuf::from(path_str),
                            )
                        })
                        .await
                        .map_err(|e| e.to_string())
                        .and_then(|r| r)
                    },
                    Message::ContentOpFinished,
                )
            }
            Ok(None) => Task::none(),
            Err(e) => {
                app.set_status(e, true);
                Task::none()
            }
        },
        Message::OpenEditCategoryFolder => {
            if let Some(dir) = app.editing_instance().and_then(|i| i.instance_dir.as_deref())
                && let Some(cat) = app.edit_tab.content_category()
            {
                let p = PathBuf::from(dir).join(cat);
                let _ = std::fs::create_dir_all(&p);
                let _ = instance_ops::open_folder_native(&p);
            }
            Task::none()
        }
        Message::LoadEditLog => {
            let Some(inst) = app.editing_instance().cloned() else {
                return Task::none();
            };
            if let Ok(logs) = app.core.game_logs.lock()
                && let Some(lines) = logs.get(&inst.id)
                && !lines.is_empty()
            {
                app.edit_log_text = lines.join("\n");
                return Task::none();
            }
            let dir = inst.instance_dir.unwrap_or_default();
            Task::perform(
                async move {
                    let latest = PathBuf::from(dir).join("logs").join("latest.log");
                    tokio::task::spawn_blocking(move || instance_ops::read_log_tail(&latest))
                        .await
                        .map_err(|e| e.to_string())
                        .and_then(|r| r)
                },
                Message::EditLogLoaded,
            )
        }
        Message::EditLogLoaded(res) => {
            app.edit_log_text = match res {
                Ok(t) if !t.trim().is_empty() => t,
                Ok(_) => "No log output yet.".to_string(),
                Err(e) => e,
            };
            Task::none()
        }
        Message::OpenIconPicker { target_create } => {
            app.icon_picker_instance_id = None;
            app.icons.load_custom_dir(&app.core.icons_dir);
            let selected_key = if target_create {
                app.create_icon_key.clone()
            } else {
                app.edit_icon_key.clone()
            };
            app.modal = ActiveModal::PickIcon {
                target_create,
                selected_key,
            };
            Task::none()
        }
        Message::IconFilterChanged(cat) => {
            app.icon_filter = cat;
            Task::none()
        }
        Message::IconSearchChanged(q) => {
            app.icon_search = q;
            Task::none()
        }
        Message::SelectPickerIcon(k) => {
            if let ActiveModal::PickIcon { selected_key, .. } = &mut app.modal {
                *selected_key = k;
            }
            Task::none()
        }
        Message::ApplyPickerIcon => {
            let ActiveModal::PickIcon {
                target_create,
                selected_key,
            } = app.modal.clone()
            else {
                return Task::none();
            };
            app.modal = ActiveModal::None;
            if let Some(target_id) = app.icon_picker_instance_id.take() {
                if let Some(inst) = app.instances.iter().find(|i| i.id == target_id).cloned() {
                    let pool = app.core.pool.clone();
                    return Task::perform(
                        async move {
                            db::update_instance(
                                &pool,
                                InstanceUpdateParams {
                                    id: &inst.id,
                                    name: &inst.name,
                                    game_version: &inst.game_version,
                                    loader: &inst.loader,
                                    loader_version: inst.loader_version.as_deref(),
                                    java_path: inst.java_path.as_deref(),
                                    memory_mb: inst.memory_mb,
                                    group_name: &inst.group_name,
                                    notes: &inst.notes,
                                    icon_key: Some(&selected_key),
                                },
                            )
                            .await?
                            .ok_or_else(|| "Instance not found.".to_string())
                        },
                        Message::SaveEditFinished,
                    );
                }
                return Task::none();
            }
            if target_create {
                app.create_icon_key = selected_key;
                Task::none()
            } else {
                app.edit_icon_key = selected_key;
                update(app, Message::SaveEditInstance)
            }
        }
        Message::AddCustomIcon => Task::perform(
            async {
                tokio::task::spawn_blocking(|| instance_ops::pick_local_file_native("icon"))
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r)
            },
            Message::CustomIconPicked,
        ),
        Message::CustomIconPicked(res) => match res {
            Ok(Some(path_str)) => {
                let icons_dir = app.core.icons_dir.clone();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            instance_ops::install_custom_icon(&icons_dir, &PathBuf::from(path_str))
                                .map(|entry| entry.key)
                        })
                        .await
                        .map_err(|e| e.to_string())
                        .and_then(|r| r)
                    },
                    Message::CustomIconInstalled,
                )
            }
            Ok(None) => Task::none(),
            Err(e) => {
                app.set_status(e, true);
                Task::none()
            }
        },
        Message::CustomIconInstalled(res) => {
            match res {
                Ok(new_key) => {
                    app.icons.load_custom_dir(&app.core.icons_dir);
                    if let ActiveModal::PickIcon { selected_key, .. } = &mut app.modal {
                        *selected_key = new_key;
                    }
                    app.set_status("Custom icon added.", false);
                }
                Err(e) => app.set_status(e, true),
            }
            Task::none()
        }
        Message::DeleteSelectedCustomIcon => {
            let ActiveModal::PickIcon { selected_key, .. } = app.modal.clone() else {
                return Task::none();
            };
            let icons_dir = app.core.icons_dir.clone();
            Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        instance_ops::delete_custom_icon(&icons_dir, &selected_key)
                            .map(|()| "Custom icon removed.".to_string())
                    })
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r)
                },
                Message::CustomIconDeleted,
            )
        }
        Message::CustomIconDeleted(res) => {
            match res {
                Ok(msg) => {
                    app.icons.load_custom_dir(&app.core.icons_dir);
                    if let ActiveModal::PickIcon { selected_key, .. } = &mut app.modal {
                        *selected_key = "grass".to_string();
                    }
                    app.set_status(msg, false);
                }
                Err(e) => app.set_status(e, true),
            }
            Task::none()
        }
        Message::OpenDownloadMods => {
            app.modal = ActiveModal::DownloadMods;
            app.dl_mr_hits.clear();
            app.dl_cf_hits.clear();
            app.dl_selected_mr = None;
            app.dl_selected_cf = None;
            app.dl_mr_versions.clear();
            app.dl_cf_files.clear();
            app.dl_selected_version = None;
            app.dl_category.clear();
            app.dl_has_more = true;
            let cats_task = load_download_categories(app);
            let search_task = start_download_search(app, false);
            Task::batch([cats_task, search_task])
        }
        Message::DownloadProviderChanged(p) => {
            app.dl_provider = p;
            app.dl_category.clear();
            app.dl_selected_mr = None;
            app.dl_selected_cf = None;
            app.dl_mr_versions.clear();
            app.dl_cf_files.clear();
            app.dl_selected_version = None;
            app.dl_has_more = true;
            let cats_task = load_download_categories(app);
            let search_task = start_download_search(app, false);
            Task::batch([cats_task, search_task])
        }
        Message::DownloadQueryChanged(q) => {
            app.dl_query = q;
            Task::none()
        }
        Message::DownloadMrSortChanged(s) => {
            app.dl_mr_sort = s;
            app.dl_has_more = true;
            start_download_search(app, false)
        }
        Message::DownloadCfSortChanged(s) => {
            app.dl_cf_sort = s;
            app.dl_has_more = true;
            start_download_search(app, false)
        }
        Message::DownloadCategoryChanged(c) => {
            app.dl_category = if c == "All Categories" {
                String::new()
            } else {
                c
            };
            app.dl_has_more = true;
            start_download_search(app, false)
        }
        Message::DownloadSearchSubmit => {
            app.dl_has_more = true;
            start_download_search(app, false)
        }
        Message::DownloadScrolled(vp) => {
            if vp.relative_offset().y >= 0.88 && !app.dl_loading && app.dl_has_more {
                start_download_search(app, true)
            } else {
                Task::none()
            }
        }
        Message::DownloadMrCatsLoaded(cats) => {
            app.dl_mr_cats = cats;
            Task::none()
        }
        Message::DownloadCfCatsLoaded(cats) => {
            app.dl_cf_cats = cats;
            Task::none()
        }
        Message::DownloadMrLoaded { append, result } => {
            app.dl_loading = false;
            match result {
                Ok(hits) => {
                    app.dl_has_more = hits.len() as u32 >= PAGE_LIMIT;
                    let urls: Vec<Option<String>> =
                        hits.iter().map(|h| h.icon_url.clone()).collect();
                    if append {
                        app.dl_mr_hits.extend(hits);
                    } else {
                        app.dl_mr_hits = hits;
                    }
                    queue_remote_icons(app, urls)
                }
                Err(e) => {
                    app.set_status(e, true);
                    Task::none()
                }
            }
        }
        Message::DownloadCfLoaded { append, result } => {
            app.dl_loading = false;
            match result {
                Ok(hits) => {
                    app.dl_has_more = hits.len() as u32 >= PAGE_LIMIT;
                    let urls: Vec<Option<String>> =
                        hits.iter().map(|h| h.logo_url.clone()).collect();
                    if append {
                        app.dl_cf_hits.extend(hits);
                    } else {
                        app.dl_cf_hits = hits;
                    }
                    queue_remote_icons(app, urls)
                }
                Err(e) => {
                    app.set_status(e, true);
                    Task::none()
                }
            }
        }
        Message::SelectMrProject(pid) => {
            app.dl_selected_mr = Some(pid.clone());
            app.dl_mr_versions.clear();
            app.dl_selected_version = None;
            let Some(inst) = app.editing_instance().cloned() else {
                return Task::none();
            };
            let loader = (app.edit_tab == EditTab::Mods && inst.loader != "vanilla")
                .then_some(inst.loader);
            let gv = (!inst.game_version.is_empty()).then_some(inst.game_version);
            Task::perform(
                async move {
                    modrinth::list_project_versions(&pid, loader.as_deref(), gv.as_deref())
                        .await
                        .map_err(|e| e.to_string())
                },
                Message::MrVersionsLoaded,
            )
        }
        Message::SelectCfProject(mid) => {
            app.dl_selected_cf = Some(mid);
            app.dl_cf_files.clear();
            app.dl_selected_version = None;
            let gv = app
                .editing_instance()
                .map(|i| i.game_version.clone())
                .filter(|s| !s.is_empty());
            Task::perform(
                async move {
                    let key = fetch_curseforge_key_opt()
                        .await
                        .ok_or_else(|| "Missing CurseForge API key.".to_string())?;
                    curseforge::list_mod_files(&key, mid, gv.as_deref())
                        .await
                        .map_err(|e| e.to_string())
                },
                Message::CfFilesLoaded,
            )
        }
        Message::MrVersionsLoaded(res) => match res {
            Ok(list) => {
                app.dl_selected_version = list
                    .first()
                    .map(|v| format!("{} ({})", v.version_number, v.id));
                app.dl_mr_versions = list;
                Task::none()
            }
            Err(e) => {
                app.set_status(e, true);
                Task::none()
            }
        },
        Message::CfFilesLoaded(res) => match res {
            Ok(list) => {
                app.dl_selected_version = list
                    .first()
                    .map(|f| format!("{} ({})", f.display_name, f.id));
                app.dl_cf_files = list;
                Task::none()
            }
            Err(e) => {
                app.set_status(e, true);
                Task::none()
            }
        },
        Message::DownloadMrVersionPicked(v) => {
            app.dl_selected_version = Some(v);
            Task::none()
        }
        Message::DownloadCfFilePicked(v) => {
            app.dl_selected_version = Some(v);
            Task::none()
        }
        Message::InstallSelectedDownload => {
            let Some(inst) = app.editing_instance().cloned() else {
                return Task::none();
            };
            let Some(dir_str) = inst.instance_dir.clone() else {
                return Task::none();
            };
            let Some(cat) = app.edit_tab.content_category().map(ToString::to_string) else {
                return Task::none();
            };
            let Some(sel) = app.dl_selected_version.clone() else {
                return Task::none();
            };
            let Some(id_str) = parse_paren_id(&sel) else {
                return Task::none();
            };
            app.dl_installing = true;
            let dir = PathBuf::from(dir_str);
            match app.dl_provider {
                ModProvider::Modrinth => {
                    let loader = (cat == "mods" && inst.loader != "vanilla")
                        .then_some(inst.loader);
                    let gv = (!inst.game_version.is_empty()).then_some(inst.game_version);
                    Task::perform(
                        async move {
                            let files = modrinth::install_version_into_instance(
                                &dir,
                                &cat,
                                &id_str,
                                loader.as_deref(),
                                gv.as_deref(),
                                true,
                            )
                            .await
                            .map_err(|e| e.to_string())?;
                            Ok(format!("Installed {} file(s).", files.len()))
                        },
                        Message::DownloadInstallFinished,
                    )
                }
                ModProvider::CurseForge => {
                    let Some(mod_id) = app.dl_selected_cf else {
                        app.dl_installing = false;
                        return Task::none();
                    };
                    let Ok(file_id) = id_str.parse::<u64>() else {
                        app.dl_installing = false;
                        return Task::none();
                    };
                    Task::perform(
                        async move {
                            let key = fetch_curseforge_key_opt()
                                .await
                                .ok_or_else(|| "Missing CurseForge API key.".to_string())?;
                            let fname = curseforge::install_mod_file_into_instance(
                                &key, mod_id, file_id, &dir, &cat,
                            )
                            .await
                            .map_err(|e| e.to_string())?;
                            Ok(format!("Installed {fname}."))
                        },
                        Message::DownloadInstallFinished,
                    )
                }
            }
        }
        Message::DownloadInstallFinished(res) => {
            app.dl_installing = false;
            match res {
                Ok(m) => {
                    app.set_status(m, false);
                    load_edit_content_task(app, app.edit_tab)
                }
                Err(e) => {
                    app.set_status(e, true);
                    Task::none()
                }
            }
        }
        Message::PlayHubShowServers(show) => {
            app.play_hub_servers = show;
            Task::none()
        }
        Message::PlayHubSearchChanged(q) => {
            app.play_hub_search = q;
            Task::none()
        }
        Message::ServerNameChanged(v) => {
            app.srv_name = v;
            Task::none()
        }
        Message::ServerTypeChanged(v) => {
            app.srv_type = v;
            Task::none()
        }
        Message::ServerVersionChanged(v) => {
            app.srv_version = v;
            Task::none()
        }
        Message::ServerMemoryChanged(v) => {
            app.srv_memory = v;
            Task::none()
        }
        Message::ServerPortChanged(v) => {
            app.srv_port = v;
            Task::none()
        }
        Message::ServerEulaToggled(on) => {
            app.srv_eula = on;
            Task::none()
        }
        Message::CreateServer => {
            let name = app.srv_name.trim().to_string();
            let stype = app.srv_type.clone();
            let ver = app.srv_version.trim().to_string();
            let mem = app.srv_memory.parse::<i64>().unwrap_or(2048).clamp(512, 32768);
            let port = app.srv_port.parse::<u16>().unwrap_or(25565);
            let eula = app.srv_eula;
            let root = app.core.servers_root.clone();
            app.srv_creating = true;
            Task::perform(
                async move {
                    servers::create_server(
                        &root,
                        CreateServerParams {
                            name: &name,
                            server_type: &stype,
                            mc_version: &ver,
                            memory_mb: mem,
                            port,
                            eula_accepted: eula,
                        },
                    )
                    .await
                },
                Message::CreateServerFinished,
            )
        }
        Message::CreateServerFinished(res) => {
            app.srv_creating = false;
            match res {
                Ok(s) => {
                    app.modal = ActiveModal::None;
                    app.srv_name.clear();
                    app.selected_server_id = Some(s.id);
                    app.set_status(format!("Created server '{}'.", s.name), false);
                    let root = app.core.servers_root.clone();
                    Task::perform(async move { servers::list_servers(&root) }, Message::ServersReloaded)
                }
                Err(e) => {
                    app.set_status(e, true);
                    Task::none()
                }
            }
        }
        Message::OpenServerFolder(dir) => {
            let _ = instance_ops::open_folder_native(&PathBuf::from(dir));
            Task::none()
        }
        Message::DeleteServer(id) => {
            let root = app.core.servers_root.clone();
            Task::perform(
                async move {
                    servers::delete_server_safe(&root, &id)
                        .await
                        .map(|()| "Server deleted.".to_string())
                },
                Message::DeleteServerFinished,
            )
        }
        Message::DeleteServerFinished(res) => match res {
            Ok(m) => {
                app.set_status(m, false);
                let root = app.core.servers_root.clone();
                Task::perform(async move { servers::list_servers(&root) }, Message::ServersReloaded)
            }
            Err(e) => {
                app.set_status(e, true);
                Task::none()
            }
        },
        Message::SettingsTabChanged(tab) => {
            app.editing_instance_id = None;
            app.active_nav = NavTab::Settings;
            app.settings_tab = tab;
            Task::none()
        }
        Message::SettingsSearchChanged(q) => {
            app.settings_search = q;
            Task::none()
        }
        Message::SetUiMode(mode) => {
            app.ui_mode = mode;
            app.settings.insert(
                "ui_mode".to_string(),
                if mode == UiMode::Light {
                    "light"
                } else {
                    "dark"
                }
                .to_string(),
            );
            rebuild_palette(app);
            Task::none()
        }
        Message::SetAccentHex(hex) => {
            app.accent_hex = hex.clone();
            app.accent_hex_draft = hex.clone();
            app.settings.insert("accent_color".to_string(), hex);
            rebuild_palette(app);
            Task::none()
        }
        Message::AccentHexDraftChanged(d) => {
            app.accent_hex_draft = d;
            Task::none()
        }
        Message::ApplyAccentHexDraft => {
            let clean = app.accent_hex_draft.trim().to_string();
            if clean.starts_with('#') && clean.len() == 7 {
                app.accent_hex = clean.clone();
                app.settings.insert("accent_color".to_string(), clean);
                rebuild_palette(app);
            } else {
                app.set_status("Use #RRGGBB format (e.g. #10B981).", true);
            }
            Task::none()
        }
        Message::SetRadius(r) => {
            app.radius = r;
            app.settings
                .insert("ui_radius".to_string(), format!("{r:.0}"));
            rebuild_palette(app);
            Task::none()
        }
        Message::SettingDraftChanged(k, v) => {
            if k != "proxy_password" {
                app.settings.insert(k, v);
            }
            Task::none()
        }
        Message::ProxyPasswordDraftChanged(v) => {
            app.proxy_password_draft = v;
            Task::none()
        }
        Message::ClearProxyPassword => {
            let settings_snap = app.settings.clone();
            Task::perform(
                async move {
                    secrets::delete_named_secret(PROXY_PASSWORD_KEYRING_NAME)
                        .await
                        .map_err(|e| e.to_string())?;
                    meta::set_global_proxy(build_proxy_config(&settings_snap, None))?;
                    Ok(())
                },
                Message::ProxyPasswordCleared,
            )
        }
        Message::ProxyPasswordCleared(res) => {
            match res {
                Ok(()) => {
                    app.proxy_password_draft.clear();
                    app.proxy_password_configured = false;
                    app.set_status("Proxy password removed from OS keyring.", false);
                }
                Err(e) => app.set_status(e, true),
            }
            Task::none()
        }
        Message::SaveAllSettings => {
            let pool = app.core.pool.clone();
            let pw_draft = app.proxy_password_draft.clone();
            let mut settings_snap = app.settings.clone();
            settings_snap.remove("proxy_password");
            let items: Vec<(String, String)> = settings_snap
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            Task::perform(
                async move {
                    let trimmed_pw = pw_draft.trim();
                    let effective_pw = if !trimmed_pw.is_empty() {
                        secrets::store_named_secret(PROXY_PASSWORD_KEYRING_NAME, trimmed_pw)
                            .await
                            .map_err(|e| e.to_string())?;
                        Some(trimmed_pw.to_string())
                    } else {
                        secrets::load_named_secret(PROXY_PASSWORD_KEYRING_NAME)
                            .await
                            .ok()
                            .flatten()
                    };
                    let pw_configured = effective_pw.as_deref().is_some_and(|s| !s.is_empty());
                    meta::set_global_proxy(build_proxy_config(&settings_snap, effective_pw))?;
                    for (k, v) in items {
                        db::set_setting(&pool, &k, &v)
                            .await
                            .map_err(|e| e.to_string())?;
                    }
                    Ok(pw_configured)
                },
                Message::SettingsSaved,
            )
        }
        Message::SettingsSaved(res) => {
            match res {
                Ok(pw_configured) => {
                    app.proxy_password_draft.clear();
                    app.proxy_password_configured = pw_configured;
                    app.create_memory = default_memory_mb(&app.settings).to_string();
                    app.set_status("Settings saved.", false);
                }
                Err(e) => app.set_status(e, true),
            }
            Task::none()
        }
        Message::ResetAppearance => {
            app.ui_mode = UiMode::Dark;
            app.accent_hex = "#10B981".to_string();
            app.accent_hex_draft = "#10B981".to_string();
            app.radius = 12.0;
            app.settings.insert("ui_mode".to_string(), "dark".to_string());
            app.settings
                .insert("accent_color".to_string(), "#10B981".to_string());
            app.settings.insert("ui_radius".to_string(), "12".to_string());
            rebuild_palette(app);
            app.set_status("Appearance reset to defaults.", false);
            Task::none()
        }
        Message::ScanJava => {
            let core = app.core.clone();
            app.set_status("Scanning Java installations...", false);
            Task::perform(
                async move {
                    let found =
                        java::discover_java_installs_with_root(Some(&core.java_root)).await;
                    db::persist_java_installs(&core.pool, &found)
                        .await
                        .map_err(|e| e.to_string())?;
                    Ok(format!("Found {} Java runtime(s).", found.len()))
                },
                Message::JavaActionFinished,
            )
        }
        Message::InstallTemurin(major) => {
            let core = app.core.clone();
            app.set_status(format!("Downloading Adoptium Temurin {major}..."), false);
            Task::perform(
                async move {
                    let path = mc_runtime::download_temurin_java(major, &core.java_root)
                        .await
                        .map_err(|e| e.to_string())?;
                    let found =
                        java::discover_java_installs_with_root(Some(&core.java_root)).await;
                    db::persist_java_installs(&core.pool, &found)
                        .await
                        .map_err(|e| e.to_string())?;
                    Ok(format!("Installed Temurin {major} at {}", path.display()))
                },
                Message::JavaActionFinished,
            )
        }
        Message::JavaActionFinished(res) => match res {
            Ok(m) => {
                app.set_status(m, false);
                reload_java_task(app.core.clone())
            }
            Err(e) => {
                app.set_status(e, true);
                Task::none()
            }
        },
        Message::OfflineUsernameChanged(u) => {
            app.offline_username = u;
            Task::none()
        }
        Message::AddOfflineAccount => {
            let name = app.offline_username.trim().to_string();
            if !db::is_valid_minecraft_username(&name) {
                app.set_status("Username must be 3–16 letters, numbers, or _.", true);
                return Task::none();
            }
            let pool = app.core.pool.clone();
            app.offline_username.clear();
            Task::perform(
                async move {
                    let acc = db::add_offline_account(&pool, &name)
                        .await
                        .map_err(|e| e.to_string())?;
                    let _ = db::set_default_account(&pool, &acc.id).await;
                    Ok(format!("Added offline account '{}'.", acc.username))
                },
                Message::AccountActionFinished,
            )
        }
        Message::SetDefaultAccount(id) => {
            let pool = app.core.pool.clone();
            Task::perform(
                async move {
                    db::set_default_account(&pool, &id)
                        .await
                        .map_err(|e| e.to_string())?;
                    Ok("Default account updated.".to_string())
                },
                Message::AccountActionFinished,
            )
        }
        Message::DeleteAccount(id) => {
            let pool = app.core.pool.clone();
            Task::perform(
                async move {
                    let _ = secrets::delete_msa_secrets(&id).await;
                    db::delete_account(&pool, &id)
                        .await
                        .map_err(|e| e.to_string())?;
                    Ok("Account removed.".to_string())
                },
                Message::AccountActionFinished,
            )
        }
        Message::StartMsaLogin => {
            let client_id =
                auth_msa::resolve_client_id(app.settings.get("msa_client_id").map(String::as_str));
            let Some(cid) = client_id else {
                app.set_status(
                    "Set msa_client_id in build env or settings to enable Microsoft OAuth.",
                    true,
                );
                return Task::none();
            };
            Task::perform(
                async move { auth_msa::request_device_code(&cid).await.map_err(|e| e.to_string()) },
                Message::MsaDeviceCodeReady,
            )
        }
        Message::MsaDeviceCodeReady(res) => match res {
            Ok(dev) => {
                let interval = dev.interval.max(5);
                let _ = instance_ops::open_https_url_native(&dev.verification_uri);
                app.msa_device = Some(dev);
                app.msa_polling = true;
                app.msa_interval_secs = interval;
                app.msa_next_poll_at =
                    Some(std::time::Instant::now() + Duration::from_secs(interval));
                Task::none()
            }
            Err(e) => {
                app.set_status(e, true);
                Task::none()
            }
        },
        Message::MsaPollResult { result, slow_down } => match result {
            Ok(Some(acc)) => {
                app.msa_polling = false;
                app.msa_device = None;
                app.msa_next_poll_at = None;
                app.set_status(format!("Signed in as '{}'.", acc.username), false);
                reload_accounts_task(app.core.clone())
            }
            Ok(None) => {
                if slow_down {
                    app.msa_interval_secs = app.msa_interval_secs.max(5).saturating_add(5);
                    app.msa_next_poll_at = Some(
                        std::time::Instant::now() + Duration::from_secs(app.msa_interval_secs),
                    );
                }
                Task::none()
            }
            Err(e) => {
                app.msa_polling = false;
                app.msa_device = None;
                app.msa_next_poll_at = None;
                app.set_status(e, true);
                Task::none()
            }
        },
        Message::CancelMsaLogin => {
            app.msa_polling = false;
            app.msa_device = None;
            app.msa_next_poll_at = None;
            Task::none()
        }
        Message::AccountActionFinished(res) => match res {
            Ok(m) => {
                app.set_status(m, false);
                reload_accounts_task(app.core.clone())
            }
            Err(e) => {
                app.set_status(e, true);
                Task::none()
            }
        },
        Message::CfKeyDraftChanged(v) => {
            app.cf_key_draft = v;
            Task::none()
        }
        Message::SaveCfKey => {
            let trimmed = app.cf_key_draft.trim().to_string();
            if trimmed.is_empty() {
                app.set_status("CurseForge API key cannot be empty.", true);
                return Task::none();
            }
            app.cf_key_draft.clear();
            Task::perform(
                async move {
                    secrets::store_named_secret(CURSEFORGE_KEYRING_NAME, &trimmed)
                        .await
                        .map_err(|e| e.to_string())?;
                    Ok(true)
                },
                Message::CfKeyUpdated,
            )
        }
        Message::ClearCfKey => Task::perform(
            async move {
                secrets::delete_named_secret(CURSEFORGE_KEYRING_NAME)
                    .await
                    .map_err(|e| e.to_string())?;
                Ok(curseforge::resolve_api_key(None).is_some())
            },
            Message::CfKeyUpdated,
        ),
        Message::CfKeyUpdated(res) => {
            match res {
                Ok(configured) => {
                    app.cf_key_configured = configured;
                    app.set_status(
                        if configured {
                            "CurseForge API key saved securely."
                        } else {
                            "CurseForge API key cleared."
                        },
                        false,
                    );
                }
                Err(e) => app.set_status(e, true),
            }
            Task::none()
        }
        Message::PickWallpaper => Task::perform(
            async {
                tokio::task::spawn_blocking(|| instance_ops::pick_local_file_native("icon"))
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r)
            },
            Message::WallpaperPicked,
        ),
        Message::WallpaperPicked(res) => {
            match res {
                Ok(Some(path)) => match load_wallpaper_handle(&path) {
                    Some(h) => {
                        app.wallpaper_path = path.clone();
                        app.wallpaper_handle = Some(h);
                        app.settings.insert("wallpaper_path".to_string(), path);
                        app.set_status("Wallpaper updated. Click Apply to persist.", false);
                    }
                    None => app.set_status("Use a valid PNG/JPG/WEBP image under 10 MB.", true),
                },
                Ok(None) => {}
                Err(e) => app.set_status(e, true),
            }
            Task::none()
        }
        Message::ClearWallpaper => {
            app.wallpaper_path.clear();
            app.wallpaper_handle = None;
            app.settings.insert("wallpaper_path".to_string(), String::new());
            Task::none()
        }
        Message::SetWallpaperOpacity(op) => {
            app.wallpaper_opacity = op.clamp(0.15, 0.95);
            app.settings
                .insert("wallpaper_opacity".to_string(), format!("{:.2}", app.wallpaper_opacity));
            Task::none()
        }
        Message::CreateShortcut(id) => {
            let Some(inst) = app.instances.iter().find(|i| i.id == id).cloned() else {
                return Task::none();
            };
            Task::perform(
                async move {
                    let desktop = dirs::desktop_dir()
                        .ok_or_else(|| "Desktop folder not found.".to_string())?;
                    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                    let path = tokio::task::spawn_blocking(move || {
                        instance_ops::create_desktop_shortcut(&desktop, &inst.id, &inst.name, &exe)
                    })
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r)?;
                    Ok(format!("Shortcut created at {}", path.display()))
                },
                Message::ShortcutResult,
            )
        }
        Message::ShortcutResult(res) => {
            match res {
                Ok(m) => app.set_status(m, false),
                Err(e) => app.set_status(e, true),
            }
            Task::none()
        }
        Message::ToggleModLock { file_name, locked } => {
            let Some(dir) = app.editing_instance().and_then(|i| i.instance_dir.clone()) else {
                return Task::none();
            };
            Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        instance_ops::set_mod_lock(&PathBuf::from(dir), &file_name, locked)
                            .map(|is_l| if is_l { "Mod locked." } else { "Mod unlocked." }.to_string())
                    })
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r)
                },
                Message::ContentOpFinished,
            )
        }
        Message::HasRollbackLoaded(has) => {
            app.edit_has_rollback = has;
            Task::none()
        }
        Message::SnapshotMods => {
            let Some(dir) = app.editing_instance().and_then(|i| i.instance_dir.clone()) else {
                return Task::none();
            };
            Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        instance_ops::snapshot_mods_for_rollback(&PathBuf::from(dir))
                            .map(|()| "Mods snapshot saved for rollback.".to_string())
                    })
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r)
                },
                |r| match r {
                    Ok(_) => Message::HasRollbackLoaded(true),
                    Err(e) => Message::ContentOpFinished(Err(e)),
                },
            )
        }
        Message::RestoreModsRollback => {
            let Some(dir) = app.editing_instance().and_then(|i| i.instance_dir.clone()) else {
                return Task::none();
            };
            Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        instance_ops::restore_mods_rollback(&PathBuf::from(dir))
                            .map(|()| "Mods restored from rollback snapshot.".to_string())
                    })
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r)
                },
                Message::ContentOpFinished,
            )
        }
        Message::CheckModUpdates => {
            let Some(inst) = app.editing_instance().cloned() else {
                return Task::none();
            };
            let Some(dir) = inst.instance_dir.clone() else {
                return Task::none();
            };
            app.edit_checking_updates = true;
            app.edit_mod_updates.clear();
            Task::perform(
                async move {
                    modrinth::check_mod_updates(
                        &PathBuf::from(dir),
                        &inst.loader,
                        &inst.game_version,
                    )
                    .await
                    .map_err(|e| e.to_string())
                },
                Message::ModUpdatesLoaded,
            )
        }
        Message::ModUpdatesLoaded(res) => {
            app.edit_checking_updates = false;
            match res {
                Ok(list) => {
                    let count = list.len();
                    app.edit_mod_updates = list;
                    app.set_status(
                        if count == 0 {
                            "All Modrinth mods are up to date.".to_string()
                        } else {
                            format!("Found {count} mod update(s).")
                        },
                        false,
                    );
                }
                Err(e) => app.set_status(e, true),
            }
            Task::none()
        }
        Message::ApplyModUpdate {
            old_file_name,
            version_id,
        } => {
            let Some(inst) = app.editing_instance().cloned() else {
                return Task::none();
            };
            let Some(dir_str) = inst.instance_dir.clone() else {
                return Task::none();
            };
            app.edit_mod_updates
                .retain(|c| c.version_id != version_id || c.file_name != old_file_name);
            Task::perform(
                async move {
                    let dir = PathBuf::from(dir_str);
                    let dir_snap = dir.clone();
                    let _ = tokio::task::spawn_blocking(move || {
                        instance_ops::snapshot_mods_for_rollback(&dir_snap)
                    })
                    .await;
                    let loader = (inst.loader != "vanilla").then_some(inst.loader);
                    let gv = (!inst.game_version.is_empty()).then_some(inst.game_version);
                    let installed = modrinth::install_version_into_instance(
                        &dir,
                        "mods",
                        &version_id,
                        loader.as_deref(),
                        gv.as_deref(),
                        true,
                    )
                    .await
                    .map_err(|e| e.to_string())?;
                    if instance_ops::is_safe_single_segment_name(&old_file_name)
                        && !installed.iter().any(|f| f == &old_file_name)
                    {
                        let old_path = dir.join("mods").join(&old_file_name);
                        if old_path.is_file() {
                            let _ = tokio::fs::remove_file(&old_path).await;
                        }
                    }
                    Ok(format!("Updated ({} file(s)).", installed.len()))
                },
                Message::ContentOpFinished,
            )
        }
        Message::OpenModHomepage(url) | Message::OpenExternalUrl(url) => {
            let _ = instance_ops::open_https_url_native(&url);
            Task::none()
        }
        Message::OpenModBisect => {
            app.modal = ActiveModal::ModBisect;
            let Some(dir) = app.editing_instance().and_then(|i| i.instance_dir.clone()) else {
                return Task::none();
            };
            Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        instance_ops::bisect_status(&PathBuf::from(dir))
                    })
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r)
                },
                Message::BisectLoaded,
            )
        }
        Message::BisectLoaded(res) => {
            match res {
                Ok(st) => app.bisect_state = st,
                Err(e) => app.set_status(e, true),
            }
            Task::none()
        }
        Message::BisectStart => {
            let Some(dir) = app.editing_instance().and_then(|i| i.instance_dir.clone()) else {
                return Task::none();
            };
            Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        instance_ops::bisect_start(&PathBuf::from(dir), Vec::new()).map(Some)
                    })
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r)
                },
                Message::BisectLoaded,
            )
        }
        Message::BisectStep(crashed) => {
            let Some(dir) = app.editing_instance().and_then(|i| i.instance_dir.clone()) else {
                return Task::none();
            };
            Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        instance_ops::bisect_step(&PathBuf::from(dir), crashed).map(Some)
                    })
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r)
                },
                Message::BisectLoaded,
            )
        }
        Message::BisectRestore => {
            let Some(dir) = app.editing_instance().and_then(|i| i.instance_dir.clone()) else {
                return Task::none();
            };
            app.modal = ActiveModal::None;
            app.bisect_state = None;
            Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        instance_ops::bisect_restore(&PathBuf::from(dir))
                            .map(|()| "All mods restored from bisect.".to_string())
                    })
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r)
                },
                Message::ContentOpFinished,
            )
        }
        Message::EditWorldsLoaded(res) => {
            match res {
                Ok(list) => app.edit_worlds = list,
                Err(e) => app.set_status(e, true),
            }
            Task::none()
        }
        Message::EditScreenshotsLoaded(res) => {
            match res {
                Ok(list) => app.edit_screenshots = list,
                Err(e) => app.set_status(e, true),
            }
            Task::none()
        }
        Message::EditServersLoaded(list) => {
            app.edit_servers = list;
            Task::none()
        }
        Message::OtherLogsLoaded(list) => {
            app.other_logs = list;
            Task::none()
        }
        Message::SelectOtherLog(name) => {
            app.selected_other_log = Some(name.clone());
            let Some(dir) = app.editing_instance().and_then(|i| i.instance_dir.clone()) else {
                return Task::none();
            };
            Task::perform(
                async move {
                    let path = PathBuf::from(dir).join("logs").join(name);
                    tokio::task::spawn_blocking(move || instance_ops::read_log_tail(&path))
                        .await
                        .map_err(|e| e.to_string())
                        .and_then(|r| r)
                },
                Message::EditLogLoaded,
            )
        }
        Message::OpenScreenshot(name) => {
            if let Some(dir) = app.editing_instance().and_then(|i| i.instance_dir.as_deref()) {
                let p = PathBuf::from(dir).join("screenshots").join(name);
                if let Err(e) = instance_ops::open_file_native(&p) {
                    app.set_status(e, true);
                }
            }
            Task::none()
        }
        Message::SelectServer(id) => {
            app.selected_server_id = Some(id.clone());
            app.server_log_text = app
                .core
                .server_logs
                .lock()
                .ok()
                .and_then(|m| m.get(&id).cloned())
                .map(|l| l.join("\n"))
                .unwrap_or_default();
            Task::none()
        }
        Message::StartServer(id) => {
            if app.running_server_ids.contains(&id) {
                return Task::none();
            }
            let Some(srv) = app.servers.iter().find(|s| s.id == id).cloned() else {
                return Task::none();
            };
            app.running_server_ids.insert(id.clone());
            app.set_status(format!("Starting server '{}'...", srv.name), false);
            let core = app.core.clone();
            Task::perform(
                async move {
                    let res = start_local_server(core, srv).await;
                    (id, res)
                },
                |(id, result)| Message::ServerStarted { id, result },
            )
        }
        Message::ServerStarted { id, result } => {
            match result {
                Ok(m) => app.set_status(m, false),
                Err(e) => {
                    app.running_server_ids.remove(&id);
                    app.set_status(e, true);
                }
            }
            Task::none()
        }
        Message::StopServer(id) => {
            if let Ok(mut map) = app.core.running_servers.lock()
                && let Some(h) = map.get_mut(&id)
                && let Some(tx) = h.stop_tx.take()
            {
                let _ = tx.send(());
            }
            app.set_status("Graceful stop sent to server.", false);
            Task::none()
        }
        Message::KillServer(id) => {
            if let Ok(mut map) = app.core.running_servers.lock()
                && let Some(h) = map.remove(&id)
                && let Some(tx) = h.kill_tx
            {
                let _ = tx.send(());
            }
            app.running_server_ids.remove(&id);
            app.set_status("Force kill sent to server.", false);
            Task::none()
        }
        Message::ServerCmdDraftChanged(v) => {
            app.server_cmd_draft = v;
            Task::none()
        }
        Message::SendServerCmd => {
            let Some(id) = app.selected_server_id.clone() else {
                return Task::none();
            };
            let cmd = app.server_cmd_draft.trim().to_string();
            if cmd.is_empty() {
                return Task::none();
            }
            app.server_cmd_draft.clear();
            if let Ok(map) = app.core.running_servers.lock()
                && let Some(h) = map.get(&id)
            {
                let _ = h.cmd_tx.try_send(cmd);
            }
            Task::none()
        }
        Message::BackupServer(id) => {
            let Some(srv) = app.servers.iter().find(|s| s.id == id).cloned() else {
                return Task::none();
            };
            Task::perform(
                async move {
                    let ts = chrono::Utc::now().timestamp();
                    let p = tokio::task::spawn_blocking(move || {
                        servers::backup_server_worlds(&PathBuf::from(srv.dir), ts)
                    })
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r)?;
                    Ok(format!("Backup created: {}", p.display()))
                },
                Message::ServerOpFinished,
            )
        }
        Message::ServerPropsLoaded {
            server_id,
            server_name,
            result,
        } => {
            match result {
                Ok(draft) => {
                    app.server_props_content = text_editor::Content::with_text(&draft);
                    if !app.srv_tab_props {
                        app.modal = ActiveModal::ServerProps {
                            server_id,
                            server_name,
                        };
                    }
                }
                Err(e) => app.set_status(e, true),
            }
            Task::none()
        }
        Message::ServerPropsDraftChanged(action) => {
            app.server_props_content.perform(action);
            Task::none()
        }
        Message::SaveServerProps => {
            let server_id = match app.modal.clone() {
                ActiveModal::ServerProps { server_id, .. } => {
                    app.modal = ActiveModal::None;
                    server_id
                }
                _ if app.srv_tab_props => match app.selected_server_id.clone() {
                    Some(id) => id,
                    None => return Task::none(),
                },
                _ => return Task::none(),
            };
            let draft = app.server_props_content.text();
            let Some(srv) = app.servers.iter().find(|s| s.id == server_id).cloned() else {
                return Task::none();
            };
            Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        servers::save_server_properties(&PathBuf::from(srv.dir), &draft)
                            .map(|()| "Saved server.properties.".to_string())
                    })
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r)
                },
                Message::ServerOpFinished,
            )
        }
        Message::ServerOpFinished(res) => {
            match res {
                Ok(m) => app.set_status(m, false),
                Err(e) => app.set_status(e, true),
            }
            Task::none()
        }
        Message::CheckUpdates => {
            app.update_status = "Checking GitHub Releases...".to_string();
            Task::perform(
                async {
                    match updater::check_github_update(env!("CARGO_PKG_VERSION"))
                        .await
                        .map_err(|e| e.to_string())?
                    {
                        Some(info) if info.is_newer => {
                            Ok(format!("Update available: {} — {}", info.tag, info.name))
                        }
                        _ => Ok("You are running the latest version.".to_string()),
                    }
                },
                Message::UpdateCheckFinished,
            )
        }
        Message::UpdateCheckFinished(res) => {
            app.update_status = match res {
                Ok(m) => m,
                Err(e) => format!("Update check failed: {e}"),
            };
            Task::none()
        }
        Message::LoadNews => {
            app.news_loading = true;
            Task::perform(
                async { news::fetch_releases_news().await.map_err(|e| e.to_string()) },
                Message::NewsLoaded,
            )
        }
        Message::NewsLoaded(res) => {
            app.news_loading = false;
            match res {
                Ok(list) => app.news_entries = list,
                Err(e) => app.set_status(e, true),
            }
            Task::none()
        }
        Message::IdentifyCfMods => {
            let Some(dir_str) = app.editing_instance().and_then(|i| i.instance_dir.clone()) else {
                return Task::none();
            };
            app.cf_identifying = true;
            Task::perform(
                async move {
                    let key = fetch_curseforge_key_opt()
                        .await
                        .ok_or_else(|| "Missing CurseForge API key.".to_string())?;
                    let dir = PathBuf::from(dir_str);
                    let mods_dir = dir.join("mods");
                    let matches = curseforge::identify_mods_in_dir(&key, &mods_dir)
                        .await
                        .map_err(|e| e.to_string())?;
                    let count = matches.len();
                    tokio::task::spawn_blocking(move || {
                        for m in matches {
                            instance_ops::record_mod_origin(
                                &dir,
                                &m.file_name,
                                "curseforge",
                                Some(&m.mod_id.to_string()),
                                None,
                            );
                        }
                    })
                    .await
                    .map_err(|e| e.to_string())?;
                    Ok(format!("Identified {count} mod(s) via CurseForge."))
                },
                Message::ContentOpFinished,
            )
        }
        Message::OpenSkinsCapes {
            account_id,
            username,
        } => {
            app.modal = ActiveModal::SkinsCapes {
                account_id: account_id.clone(),
                username,
            };
            app.skin_capes.clear();
            app.skin_loading = true;
            Task::perform(
                async move {
                    let secs = secrets::load_msa_secrets(&account_id)
                        .await
                        .map_err(|e| e.to_string())?
                        .ok_or_else(|| "No Microsoft session found. Re-sign in.".to_string())?;
                    skins::fetch_capes(&secs.mc_access_token)
                        .await
                        .map_err(|e| e.to_string())
                },
                Message::CapesLoaded,
            )
        }
        Message::CapesLoaded(res) => {
            app.skin_loading = false;
            match res {
                Ok(list) => app.skin_capes = list,
                Err(e) => app.set_status(e, true),
            }
            Task::none()
        }
        Message::SkinVariantChanged(slim) => {
            app.skin_slim = slim;
            Task::none()
        }
        Message::UploadSkin => Task::perform(
            async {
                tokio::task::spawn_blocking(|| instance_ops::pick_local_file_native("png"))
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r)
            },
            Message::SkinFilePicked,
        ),
        Message::SkinFilePicked(res) => {
            let ActiveModal::SkinsCapes { account_id, .. } = app.modal.clone() else {
                return Task::none();
            };
            match res {
                Ok(Some(path_str)) => {
                    let variant = if app.skin_slim { "slim" } else { "classic" }.to_string();
                    let pool = app.core.pool.clone();
                    Task::perform(
                        async move {
                            let secs = secrets::load_msa_secrets(&account_id)
                                .await
                                .map_err(|e| e.to_string())?
                                .ok_or_else(|| "No Microsoft session found.".to_string())?;
                            let skin_url = skins::upload_skin_file(
                                &secs.mc_access_token,
                                &PathBuf::from(path_str),
                                &variant,
                            )
                            .await
                            .map_err(|e| e.to_string())?;
                            if let Ok(Some(acc)) = db::get_account(&pool, &account_id).await {
                                let _ = db::update_account_profile(
                                    &pool,
                                    &acc.id,
                                    &acc.username,
                                    acc.uuid.as_deref(),
                                    skin_url.as_deref().or(acc.skin_url.as_deref()),
                                    acc.cape_url.as_deref(),
                                    acc.owns_minecraft,
                                )
                                .await;
                            }
                            Ok("Skin uploaded successfully.".to_string())
                        },
                        Message::SkinOpFinished,
                    )
                }
                Ok(None) => Task::none(),
                Err(e) => {
                    app.set_status(e, true);
                    Task::none()
                }
            }
        }
        Message::ApplyCape(cape_id) => {
            let ActiveModal::SkinsCapes { account_id, .. } = app.modal.clone() else {
                return Task::none();
            };
            Task::perform(
                async move {
                    let secs = secrets::load_msa_secrets(&account_id)
                        .await
                        .map_err(|e| e.to_string())?
                        .ok_or_else(|| "No Microsoft session found.".to_string())?;
                    skins::set_active_cape(&secs.mc_access_token, &cape_id)
                        .await
                        .map_err(|e| e.to_string())?;
                    Ok("Cape updated.".to_string())
                },
                Message::SkinOpFinished,
            )
        }
        Message::SkinOpFinished(res) => {
            match res {
                Ok(m) => {
                    app.set_status(m, false);
                    if let ActiveModal::SkinsCapes {
                        account_id,
                        username,
                    } = app.modal.clone()
                    {
                        return Task::batch([
                            reload_accounts_task(app.core.clone()),
                            update(
                                app,
                                Message::OpenSkinsCapes {
                                    account_id,
                                    username,
                                },
                            ),
                        ]);
                    }
                }
                Err(e) => app.set_status(e, true),
            }
            Task::none()
        }
        Message::ToggleGroup(name) => {
            if !app.collapsed_groups.remove(&name) {
                app.collapsed_groups.insert(name);
            }
            Task::none()
        }
        Message::OpenFoldersMenu => {
            app.modal = ActiveModal::FoldersMenu;
            Task::none()
        }
        Message::OpenCoopModal => {
            app.modal = ActiveModal::CoopInfo;
            Task::none()
        }
        Message::OpenMetaFolder => {
            app.modal = ActiveModal::None;
            let _ = instance_ops::open_folder_native(&app.core.meta_root);
            Task::none()
        }
        Message::OpenJavaFolder => {
            app.modal = ActiveModal::None;
            let _ = instance_ops::open_folder_native(&app.core.java_root);
            Task::none()
        }
        Message::CreateReleasesToggled(on) => {
            app.create_releases = on;
            Task::none()
        }
        Message::CreateBetasToggled(on) => {
            app.create_betas = on;
            Task::none()
        }
        Message::CreateAlphasToggled(on) => {
            app.create_alphas = on;
            Task::none()
        }
        Message::CreateVersionSearchChanged(v) => {
            app.create_version_search = v;
            Task::none()
        }
        Message::CreateLoaderSearchChanged(v) => {
            app.create_loader_search = v;
            Task::none()
        }
        Message::RefreshMojangVersions => {
            load_mojang_versions_task(app.core.clone(), true)
        }
        Message::RefreshLoaderVersions => {
            load_loader_versions_task(app.create_loader.clone(), app.create_version.clone())
        }
        Message::ExtPackLoaded(res) => {
            app.pack_loading = false;
            match res {
                Ok(hits) => app.ext_pack_hits = hits,
                Err(e) => app.set_status(e, true),
            }
            Task::none()
        }
        Message::RemoteIconLoaded { url, bytes } => {
            app.remote_icons_inflight.remove(&url);
            if let Some(b) = bytes {
                app.remote_icons.insert(url, image::Handle::from_bytes(b));
            }
            Task::none()
        }
        Message::OpenNewServerModal => {
            app.modal = ActiveModal::NewServer;
            if app.mojang_versions.is_empty() {
                load_mojang_versions_task(app.core.clone(), true)
            } else {
                Task::none()
            }
        }
        Message::RefreshServers => {
            let root = app.core.servers_root.clone();
            Task::perform(async move { servers::list_servers(&root) }, Message::ServersReloaded)
        }
        Message::ServerTabProps(show_props) => {
            app.srv_tab_props = show_props;
            if show_props
                && let Some(id) = app.selected_server_id.clone()
                && let Some(srv) = app.servers.iter().find(|s| s.id == id).cloned()
            {
                return Task::perform(
                    async move {
                        let res = tokio::task::spawn_blocking(move || {
                            servers::read_server_properties(&PathBuf::from(srv.dir))
                        })
                        .await
                        .map_err(|e| e.to_string())
                        .and_then(|r| r);
                        (srv.id, srv.name, res)
                    },
                    |(server_id, server_name, result)| Message::ServerPropsLoaded {
                        server_id,
                        server_name,
                        result,
                    },
                );
            }
            Task::none()
        }
        Message::ServerJoinInstancePicked(name) => {
            app.srv_join_instance_id = app
                .instances
                .iter()
                .find(|i| i.edition == "java" && i.name == name)
                .map(|i| i.id.clone());
            Task::none()
        }
        Message::JoinLocalServer => {
            let Some(srv) = app
                .selected_server_id
                .as_deref()
                .and_then(|id| app.servers.iter().find(|s| s.id == id))
            else {
                return Task::none();
            };
            let target_id = app
                .srv_join_instance_id
                .clone()
                .or_else(|| {
                    app.instances
                        .iter()
                        .find(|i| i.edition == "java")
                        .map(|i| i.id.clone())
                });
            let Some(id) = target_id else {
                app.set_status("Create a Java instance first to join the local server.", true);
                return Task::none();
            };
            let addr = format!("127.0.0.1:{}", srv.port);
            update(
                app,
                Message::LaunchInstance {
                    id,
                    quick_play_world: None,
                    quick_play_server: Some(addr),
                },
            )
        }
        Message::CopyLanAddress => {
            let port = app
                .selected_server_id
                .as_deref()
                .and_then(|id| app.servers.iter().find(|s| s.id == id))
                .map(|s| s.port)
                .unwrap_or(25565);
            let addr = format!("{}:{port}", servers::local_lan_ip());
            app.set_status(format!("Copied LAN address: {addr}"), false);
            iced::clipboard::write(addr)
        }
        Message::PromptRenameInstance(id) => {
            let draft = app
                .instances
                .iter()
                .find(|i| i.id == id)
                .map(|i| i.name.clone())
                .unwrap_or_default();
            app.modal = ActiveModal::RenameInstance {
                instance_id: id,
                draft,
            };
            Task::none()
        }
        Message::RenameDraftChanged(v) => {
            if let ActiveModal::RenameInstance { draft, .. } = &mut app.modal {
                *draft = v;
            }
            Task::none()
        }
        Message::ConfirmRenameInstance => {
            let ActiveModal::RenameInstance { instance_id, draft } = app.modal.clone() else {
                return Task::none();
            };
            let new_name = draft.trim().to_string();
            if new_name.is_empty() {
                app.set_status("Name cannot be empty.", true);
                return Task::none();
            }
            app.modal = ActiveModal::None;
            let Some(inst) = app.instances.iter().find(|i| i.id == instance_id).cloned() else {
                return Task::none();
            };
            let pool = app.core.pool.clone();
            Task::perform(
                async move {
                    db::update_instance(
                        &pool,
                        InstanceUpdateParams {
                            id: &inst.id,
                            name: &new_name,
                            game_version: &inst.game_version,
                            loader: &inst.loader,
                            loader_version: inst.loader_version.as_deref(),
                            java_path: inst.java_path.as_deref(),
                            memory_mb: inst.memory_mb,
                            group_name: &inst.group_name,
                            notes: &inst.notes,
                            icon_key: Some(&inst.icon_key),
                        },
                    )
                    .await?
                    .ok_or_else(|| "Instance not found.".to_string())
                },
                Message::SaveEditFinished,
            )
        }
        Message::OpenIconPickerForInstance(id) => {
            app.icons.load_custom_dir(&app.core.icons_dir);
            let selected_key = app
                .instances
                .iter()
                .find(|i| i.id == id)
                .map(|i| i.icon_key.clone())
                .unwrap_or_else(|| "grass".to_string());
            app.icon_picker_instance_id = Some(id);
            app.modal = ActiveModal::PickIcon {
                target_create: false,
                selected_key,
            };
            Task::none()
        }
        Message::BedrockEditTabChanged(tab) => {
            app.bedrock_edit_tab = tab;
            let dir = app
                .editing_instance()
                .and_then(|i| i.instance_dir.clone())
                .unwrap_or_default();
            match tab {
                BedrockEditTab::WorldsAndPacks => {
                    load_bedrock_packs_task(app.bedrock_family.clone(), dir, app.bedrock_pack_tab)
                }
                BedrockEditTab::OtherLogs => Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let logs_dir = PathBuf::from(dir).join("logs");
                            let mut out = Vec::new();
                            if let Ok(entries) = std::fs::read_dir(logs_dir) {
                                for e in entries.flatten() {
                                    if e.path().is_file()
                                        && let Some(name) = e.file_name().to_str()
                                    {
                                        out.push(name.to_string());
                                    }
                                }
                            }
                            out.sort();
                            out
                        })
                        .await
                        .unwrap_or_default()
                    },
                    Message::OtherLogsLoaded,
                ),
                BedrockEditTab::MinecraftLog => update(app, Message::LoadEditLog),
                _ => Task::none(),
            }
        }
        Message::BedrockPackTabChanged(pt) => {
            app.bedrock_pack_tab = pt;
            let dir = app
                .editing_instance()
                .and_then(|i| i.instance_dir.clone())
                .unwrap_or_default();
            load_bedrock_packs_task(app.bedrock_family.clone(), dir, pt)
        }
        Message::BedrockFamilyChanged(v) => {
            app.bedrock_family = v;
            Task::none()
        }
        Message::BedrockUwpToggled(on) => {
            app.bedrock_is_uwp = on;
            if on {
                app.bedrock_is_gdk = false;
            }
            Task::none()
        }
        Message::BedrockGdkToggled(on) => {
            app.bedrock_is_gdk = on;
            if on {
                app.bedrock_is_uwp = false;
            }
            Task::none()
        }
        Message::BedrockEditorToggled(on) => {
            app.bedrock_editor_mode = on;
            Task::none()
        }
        Message::BedrockConsoleToggled(on) => {
            app.bedrock_enable_console = on;
            Task::none()
        }
        Message::ScanInstalledBedrock => {
            let pkgs = bedrock_runtime::scan_installed_packages(&app.core.data_dir);
            if let Some(first) = pkgs.first() {
                app.bedrock_family = first.package_family_name.clone();
                app.bedrock_is_uwp = first.is_uwp;
                app.bedrock_is_gdk = first.is_gdk;
                app.bedrock_install_path = first.install_location.clone();
                app.set_status(format!("Found Bedrock {} ({}).", first.version, first.channel), false);
            } else {
                app.set_status("No installed Bedrock packages detected on this machine.", true);
            }
            Task::none()
        }
        Message::OpenComMojang => {
            let dir = app
                .editing_instance()
                .and_then(|i| i.instance_dir.as_deref())
                .unwrap_or("");
            let p = com_mojang_dir(&app.bedrock_family, dir);
            let _ = std::fs::create_dir_all(&p);
            let _ = instance_ops::open_folder_native(&p);
            Task::none()
        }
        Message::ImportBedrockContent => Task::perform(
            async {
                tokio::task::spawn_blocking(|| instance_ops::pick_local_file_native("all"))
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r)
            },
            Message::BedrockContentPicked,
        ),
        Message::BedrockContentPicked(res) => {
            match res {
                Ok(Some(path_str)) => match instance_ops::open_file_native(&PathBuf::from(&path_str))
                {
                    Ok(()) => {
                        app.set_status("Opened Bedrock package with Minecraft handler.", false);
                    }
                    Err(e) => app.set_status(e, true),
                },
                Ok(None) => {}
                Err(e) => app.set_status(e, true),
            }
            Task::none()
        }
        Message::RefreshBedrockPacks => {
            let dir = app
                .editing_instance()
                .and_then(|i| i.instance_dir.clone())
                .unwrap_or_default();
            load_bedrock_packs_task(app.bedrock_family.clone(), dir, app.bedrock_pack_tab)
        }
        Message::BedrockPacksLoaded(items) => {
            app.bedrock_pack_items = items;
            Task::none()
        }
        Message::OpenBedrockPackFolder => {
            let dir = app
                .editing_instance()
                .and_then(|i| i.instance_dir.as_deref())
                .unwrap_or("");
            let p = com_mojang_dir(&app.bedrock_family, dir).join(app.bedrock_pack_tab.subfolder());
            let _ = std::fs::create_dir_all(&p);
            let _ = instance_ops::open_folder_native(&p);
            Task::none()
        }
        Message::ClearEditLog => {
            app.edit_log_text.clear();
            Task::none()
        }
        Message::CopyEditLog => {
            app.set_status("Copied log to clipboard.", false);
            iced::clipboard::write(app.edit_log_text.clone())
        }
        Message::EditLogSearchChanged(v) => {
            app.bedrock_log_search = v;
            Task::none()
        }
        Message::ShortcutKillSelected => {
            if let Some(id) = shortcut_target(app)
                && app.running_ids.contains(&id)
            {
                return update(app, Message::KillInstance(id));
            }
            Task::none()
        }
        Message::ShortcutEditSelected => {
            if let Some(id) = shortcut_target(app) {
                return update(app, Message::OpenEditInstance(id));
            }
            Task::none()
        }
        Message::ShortcutGroupSelected => {
            if let Some(id) = shortcut_target(app) {
                return update(app, Message::PromptChangeGroup(id));
            }
            Task::none()
        }
        Message::ShortcutCopySelected => {
            if let Some(id) = shortcut_target(app) {
                return update(app, Message::CopyInstance(id));
            }
            Task::none()
        }
        Message::ShortcutDeleteSelected => {
            if let Some(id) = shortcut_target(app) {
                return update(app, Message::PromptDeleteInstance(id));
            }
            Task::none()
        }
    }
}

async fn launch_java_instance(
    core: Arc<AppCore>,
    inst: db::InstanceRecord,
    account: Option<db::AccountRecord>,
    quick_play: Option<QuickPlayTarget>,
    extra_opts: ExtraLaunchOptions,
    msa_client_id: Option<String>,
) -> Result<String, String> {
    let dir_str = inst
        .instance_dir
        .clone()
        .ok_or_else(|| "Instance directory missing.".to_string())?;
    let instance_dir = PathBuf::from(dir_str);

    let auth = if let Some(acc) = account {
        if acc.account_type == "msa" {
            let stored = secrets::load_msa_secrets(&acc.id)
                .await
                .map_err(|e| format!("Failed to read Microsoft session: {e}"))?
                .ok_or_else(|| {
                    "Microsoft session not found in OS keyring. Please sign in again.".to_string()
                })?;
            let (valid_secs, refreshed_opt) =
                auth_msa::ensure_valid_msa_session(&stored, msa_client_id.as_deref(), false)
                    .await
                    .map_err(|e| format!("Microsoft session refresh failed: {e}"))?;
            if let Some(refreshed) = refreshed_opt {
                let _ = secrets::store_msa_secrets(&acc.id, &valid_secs).await;
                let _ = db::update_account_profile(
                    &core.pool,
                    &acc.id,
                    &refreshed.username,
                    refreshed.uuid.as_deref(),
                    refreshed.skin_url.as_deref(),
                    refreshed.cape_url.as_deref(),
                    refreshed.owns_minecraft,
                )
                .await;
                LaunchAuthContext {
                    uuid: refreshed
                        .uuid
                        .unwrap_or_else(|| mc_runtime::offline_player_uuid(&refreshed.username)),
                    username: refreshed.username,
                    access_token: valid_secs.mc_access_token,
                    user_type: "msa",
                }
            } else {
                LaunchAuthContext {
                    uuid: acc
                        .uuid
                        .unwrap_or_else(|| mc_runtime::offline_player_uuid(&acc.username)),
                    username: acc.username,
                    access_token: valid_secs.mc_access_token,
                    user_type: "msa",
                }
            }
        } else {
            LaunchAuthContext {
                username: acc.username.clone(),
                uuid: acc
                    .uuid
                    .unwrap_or_else(|| mc_runtime::offline_player_uuid(&acc.username)),
                access_token: "0".to_string(),
                user_type: "legacy",
            }
        }
    } else {
        LaunchAuthContext {
            username: "Player".to_string(),
            uuid: mc_runtime::offline_player_uuid("Player"),
            access_token: "0".to_string(),
            user_type: "legacy",
        }
    };

    let java_installs = java::discover_java_installs_with_root(Some(&core.java_root)).await;
    let _ = db::persist_java_installs(&core.pool, &java_installs).await;

    let core_cb = core.clone();
    let inst_name_cb = inst.name.clone();
    let mut prepared = mc_runtime::prepare_java_launch(
        &core.meta_root,
        &instance_dir,
        &inst.game_version,
        &inst.loader,
        inst.loader_version.as_deref(),
        inst.memory_mb,
        &java_installs,
        inst.java_path.as_deref(),
        &auth,
        quick_play.as_ref(),
        move |prog| {
            let frac = if prog.total > 0 {
                prog.current as f32 / prog.total as f32
            } else {
                0.0
            };
            update_create_progress(
                &core_cb,
                format!("Preparing {inst_name_cb}\n{}", prog.stage),
                frac,
                prog.message,
                frac,
                0,
                0,
                0,
                None,
            );
        },
    )
    .await
    .map_err(|e| e.to_string())?;
    if core.create_cancel.load(Ordering::Relaxed) {
        return Err("Aborted by user.".to_string());
    }
    launch::apply_extra_launch_options(&mut prepared.jvm_args, &mut prepared.game_args, &extra_opts);

    let (kill_tx, kill_rx) = oneshot::channel::<()>();
    if let Ok(mut map) = core.running_games.lock() {
        map.insert(inst.id.clone(), kill_tx);
    }
    if let Ok(mut logs) = core.game_logs.lock() {
        logs.insert(inst.id.clone(), Vec::new());
    }

    let inst_id = inst.id.clone();
    let inst_name = inst.name.clone();
    let core_bg = core.clone();
    let started_at = chrono::Utc::now().timestamp();

    tokio::spawn(async move {
        let log_id = inst_id.clone();
        let logs_ref = core_bg.game_logs.clone();
        let exit_res = launch::spawn_java_managed(
            &prepared.java_path,
            &prepared.working_dir,
            &prepared.jvm_args,
            &prepared.main_class,
            &prepared.game_args,
            kill_rx,
            move |line| {
                if let Ok(mut map) = logs_ref.lock()
                    && let Some(buf) = map.get_mut(&log_id)
                {
                    if buf.len() >= 1500 {
                        buf.remove(0);
                    }
                    buf.push(line);
                }
            },
        )
        .await;
        if let Ok(mut map) = core_bg.running_games.lock() {
            map.remove(&inst_id);
        }
        let ended_at = chrono::Utc::now().timestamp();
        let _ = db::record_playtime(&core_bg.pool, &inst_id, started_at, ended_at).await;
        let msg = match exit_res {
            Ok(Some(code)) => format!("'{inst_name}' exited with code {code}."),
            Ok(None) => format!("'{inst_name}' stopped."),
            Err(e) => format!("'{inst_name}' failed: {e}"),
        };
        if let Ok(mut q) = core_bg.game_exits.lock() {
            q.push((inst_id, msg));
        }
    });

    Ok(format!("Launched '{}'.", inst.name))
}

fn required_java_major_for_mc_version(mc_version: &str) -> u32 {
    let mut parts = mc_version.trim().split('.');
    let first = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
    let second = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
    let third = parts
        .next()
        .and_then(|s| s.split(['-', '+']).next()?.parse::<u32>().ok())
        .unwrap_or(0);
    if first >= 26 {
        25
    } else if first == 1 && (second > 20 || (second == 20 && third >= 5)) {
        21
    } else if first == 1 && second >= 17 {
        17
    } else if first == 1 {
        8
    } else {
        21
    }
}

async fn start_local_server(
    core: Arc<AppCore>,
    srv: servers::LocalServerRecord,
) -> Result<String, String> {
    let dir = PathBuf::from(&srv.dir);
    let jar_path = dir.join("server.jar");
    if !jar_path.is_file() {
        server_jar::download_server_jar(&srv.server_type, &srv.mc_version, &jar_path)
            .await
            .map_err(|e| e.to_string())?;
    }

    let java_installs = java::discover_java_installs_with_root(Some(&core.java_root)).await;
    let req_major = required_java_major_for_mc_version(&srv.mc_version);
    let picked = mc_runtime::pick_java_for_major(&java_installs, req_major)
        .or_else(|| {
            (req_major == 25)
                .then(|| mc_runtime::pick_java_for_major(&java_installs, 21))
                .flatten()
        })
        .or_else(|| java_installs.first())
        .ok_or_else(|| {
            format!(
                "No compatible Java runtime found (requires Java {req_major}). Scan or install in Settings -> Java."
            )
        })?;
    let java_path = PathBuf::from(&picked.path);

    let (cmd_tx, cmd_rx) = mpsc::channel::<String>(32);
    let (stop_tx, stop_rx) = oneshot::channel::<()>();
    let (kill_tx, kill_rx) = oneshot::channel::<()>();

    if let Ok(mut map) = core.running_servers.lock() {
        map.insert(
            srv.id.clone(),
            RunningServerHandle {
                cmd_tx,
                stop_tx: Some(stop_tx),
                kill_tx: Some(kill_tx),
            },
        );
    }
    if let Ok(mut logs) = core.server_logs.lock() {
        logs.insert(srv.id.clone(), Vec::new());
    }

    let sid = srv.id.clone();
    let sname = srv.name.clone();
    let core_bg = core.clone();
    let memory_mb = srv.memory_mb;

    tokio::spawn(async move {
        let log_id = sid.clone();
        let logs_ref = core_bg.server_logs.clone();
        let exit_res = servers::spawn_server_managed(
            &java_path,
            &dir,
            memory_mb,
            cmd_rx,
            stop_rx,
            kill_rx,
            move |line| {
                if let Ok(mut map) = logs_ref.lock()
                    && let Some(buf) = map.get_mut(&log_id)
                {
                    if buf.len() >= 1500 {
                        buf.remove(0);
                    }
                    buf.push(line);
                }
            },
        )
        .await;
        if let Ok(mut map) = core_bg.running_servers.lock() {
            map.remove(&sid);
        }
        let msg = match exit_res {
            Ok(Some(code)) => format!("Server '{sname}' exited with code {code}."),
            Ok(None) => format!("Server '{sname}' stopped."),
            Err(e) => format!("Server '{sname}' failed: {e}"),
        };
        if let Ok(mut q) = core_bg.server_exits.lock() {
            q.push((sid, msg));
        }
    });

    Ok(format!("Server '{}' started on port {}.", srv.name, srv.port))
}
