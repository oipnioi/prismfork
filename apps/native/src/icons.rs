// SPDX-License-Identifier: GPL-3.0-only
//! Cached icon handles (all 60 embedded PrismFork icons + 8 source SVGs + user custom icons).

use crate::builtin_icons::{builtin_instance_icon, builtin_source_icon, BUILTIN_INSTANCE_KEYS};
use iced::widget::{image, svg};
use iced::{ContentFit, Element};
use std::collections::HashMap;
use std::path::Path;

const SOURCE_KEYS: &[&str] = &[
    "atlauncher",
    "bedrock",
    "curseforge",
    "custom",
    "ftb",
    "import",
    "modrinth",
    "technic",
];

#[derive(Clone)]
pub enum IconHandle {
    Svg(svg::Handle),
    Raster(image::Handle),
}

pub struct IconCache {
    builtin: HashMap<String, IconHandle>,
    sources: HashMap<String, svg::Handle>,
    custom: HashMap<String, (IconHandle, String)>, // key -> (handle, category)
}

impl IconCache {
    pub fn new() -> Self {
        let mut builtin = HashMap::with_capacity(BUILTIN_INSTANCE_KEYS.len());
        for &key in BUILTIN_INSTANCE_KEYS {
            if let Some((ext, bytes)) = builtin_instance_icon(key) {
                let handle = if ext == "svg" {
                    IconHandle::Svg(svg::Handle::from_memory(bytes))
                } else {
                    IconHandle::Raster(image::Handle::from_bytes(bytes))
                };
                builtin.insert(key.to_string(), handle);
            }
        }
        let mut sources = HashMap::with_capacity(SOURCE_KEYS.len());
        for &key in SOURCE_KEYS {
            if let Some(bytes) = builtin_source_icon(key) {
                sources.insert(key.to_string(), svg::Handle::from_memory(bytes));
            }
        }
        Self {
            builtin,
            sources,
            custom: HashMap::new(),
        }
    }

    pub fn load_custom_dir(&mut self, icons_dir: &Path) {
        self.custom.clear();
        if !icons_dir.is_dir() {
            return;
        }
        let Ok(entries) = std::fs::read_dir(icons_dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Ok(meta) = path.metadata() else {
                continue;
            };
            if meta.len() == 0 || meta.len() > 2 * 1024 * 1024 {
                continue;
            }
            let Some(ext) = path
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase)
            else {
                continue;
            };
            let Some(key) = path.file_stem().and_then(|s| s.to_str()).map(str::to_string) else {
                continue;
            };
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            let handle = if ext == "svg" {
                IconHandle::Svg(svg::Handle::from_memory(bytes))
            } else if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif" | "ico") {
                IconHandle::Raster(image::Handle::from_bytes(bytes))
            } else {
                continue;
            };
            let lower = key.to_ascii_lowercase();
            let cat = if lower.starts_with("curseforge_")
                || lower.starts_with("modrinth_")
                || lower.starts_with("ftb_")
                || lower.starts_with("technic_")
                || lower.starts_with("atl_")
            {
                "modpacks"
            } else {
                "custom"
            };
            self.custom.insert(lower, (handle, cat.to_string()));
        }
    }

    pub fn custom_keys(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = self
            .custom
            .iter()
            .map(|(k, (_, cat))| (k.clone(), cat.clone()))
            .collect();
        out.sort_by_key(|(k, _)| k.clone());
        out
    }

    pub fn is_custom(&self, key: &str) -> bool {
        self.custom.contains_key(&key.trim().to_ascii_lowercase())
    }

    pub fn render_icon<'a, M: 'a>(&self, key: &str, size: f32) -> Element<'a, M> {
        let k = key.trim().to_ascii_lowercase();
        let target = if k.is_empty() || k == "default" {
            "grass"
        } else {
            k.as_str()
        };
        let handle = self
            .custom
            .get(target)
            .map(|(h, _)| h)
            .or_else(|| self.builtin.get(target))
            .or_else(|| self.builtin.get("grass"));
        match handle {
            Some(IconHandle::Svg(h)) => svg(h.clone())
                .width(size)
                .height(size)
                .content_fit(ContentFit::Contain)
                .into(),
            Some(IconHandle::Raster(h)) => image(h.clone())
                .width(size)
                .height(size)
                .content_fit(ContentFit::Contain)
                .into(),
            None => iced::widget::Space::new(size, size).into(),
        }
    }

    pub fn render_source<'a, M: 'a>(&self, key: &str, size: f32) -> Element<'a, M> {
        let k = key.trim().to_ascii_lowercase();
        if let Some(h) = self.sources.get(&k) {
            svg(h.clone())
                .width(size)
                .height(size)
                .content_fit(ContentFit::Contain)
                .into()
        } else {
            iced::widget::Space::new(size, size).into()
        }
    }
}

pub fn builtin_icon_category(key: &str) -> &'static str {
    let k = key.trim().to_ascii_lowercase();
    if k.ends_with("_legacy") {
        "legacy"
    } else if matches!(
        k.as_str(),
        "fabricmc" | "forge" | "quiltmc" | "neoforged" | "liteloader" | "modrinth" | "ftb_logo" | "ftb_glow"
    ) {
        "modpacks"
    } else {
        "modern"
    }
}
