// SPDX-License-Identifier: GPL-3.0-only
//! Embedded monochrome UI SVGs matching `apps/desktop` (`App.vue` + `public/icons/ui/`).

use iced::widget::svg;
use iced::{Color, ContentFit, Element};

pub const UI_COPY: &[u8] = include_bytes!("../../desktop/public/icons/ui/copy.svg");
pub const UI_DATAPACKS: &[u8] = include_bytes!("../../desktop/public/icons/ui/datapacks.svg");
pub const UI_DELETE: &[u8] = include_bytes!("../../desktop/public/icons/ui/delete.svg");
pub const UI_EXPORT: &[u8] = include_bytes!("../../desktop/public/icons/ui/export.svg");
pub const UI_EDIT: &[u8] = include_bytes!("../../desktop/public/icons/ui/instance-settings.svg");
pub const UI_MODS: &[u8] = include_bytes!("../../desktop/public/icons/ui/loadermods.svg");
pub const UI_LOG: &[u8] = include_bytes!("../../desktop/public/icons/ui/log.svg");
pub const UI_NOTES: &[u8] = include_bytes!("../../desktop/public/icons/ui/notes.svg");
pub const UI_RESOURCEPACKS: &[u8] =
    include_bytes!("../../desktop/public/icons/ui/resourcepacks.svg");
pub const UI_SCREENSHOTS: &[u8] = include_bytes!("../../desktop/public/icons/ui/screenshots.svg");
pub const UI_SERVER: &[u8] = include_bytes!("../../desktop/public/icons/ui/server.svg");
pub const UI_SHADERPACKS: &[u8] = include_bytes!("../../desktop/public/icons/ui/shaderpacks.svg");
pub const UI_SHORTCUT: &[u8] = include_bytes!("../../desktop/public/icons/ui/shortcut.svg");
pub const UI_TAG: &[u8] = include_bytes!("../../desktop/public/icons/ui/tag.svg");
pub const UI_FOLDER: &[u8] = include_bytes!("../../desktop/public/icons/ui/viewfolder.svg");
pub const UI_WORLDS: &[u8] = include_bytes!("../../desktop/public/icons/ui/worlds.svg");

pub const BRAND_PRISM: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" fill="none"><path d="M16 3L29 27H3L16 3Z" fill="#10B981" fill-opacity="0.18" stroke="#34D399" stroke-width="2.2"/><path d="M16 11L22.5 23H9.5L16 11Z" fill="#34D399" fill-opacity="0.78"/></svg>"##;

pub const NAV_GRID: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2"><rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/></svg>"##;
pub const NAV_PLAY: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#FFFFFF"><path d="M8 5v14l11-7z"/></svg>"##;
pub const NAV_FOLDER: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>"##;
pub const NAV_PLUS: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2.2"><path d="M12 5v14M5 12h14"/></svg>"##;
pub const NAV_GEAR: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33h.01a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51h.01a1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82v.01a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>"##;
pub const NAV_HELP: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2"><circle cx="12" cy="12" r="9"/><path d="M9.5 9a2.5 2.5 0 1 1 3.5 2.3c-.7.3-1 .8-1 1.7"/><circle cx="12" cy="17" r="0.9" fill="#FFFFFF"/></svg>"##;
pub const NAV_ACCOUNT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2"><circle cx="12" cy="8" r="4"/><path d="M5 20a7 7 0 0 1 14 0"/></svg>"##;
pub const UI_CLOSE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2.2" stroke-linecap="round"><path d="M6 6l12 12M18 6L6 18"/></svg>"##;
pub const UI_CHEVRON_DOWN: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9l6 6 6-6"/></svg>"##;
pub const UI_CHEVRON_RIGHT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 6l6 6-6 6"/></svg>"##;
pub const UI_STAR: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#FFFFFF"><path d="M12 2.5l2.9 5.88 6.5.94-4.7 4.58 1.1 6.47L12 17.3l-5.8 3.07 1.1-6.47-4.7-4.58 6.5-.94z"/></svg>"##;
pub const UI_GRIP: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 12" fill="#FFFFFF"><circle cx="5" cy="3" r="1.5"/><circle cx="12" cy="3" r="1.5"/><circle cx="19" cy="3" r="1.5"/><circle cx="5" cy="9" r="1.5"/><circle cx="12" cy="9" r="1.5"/><circle cx="19" cy="9" r="1.5"/></svg>"##;
pub const UI_STOP_CIRCLE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2"><circle cx="12" cy="12" r="9"/><path d="M9 9l6 6M15 9l-6 6" stroke-linecap="round"/></svg>"##;

pub fn ui_icon<'a, M: 'a>(bytes: &'static [u8], size: f32, color: Color) -> Element<'a, M> {
    svg(svg::Handle::from_memory(bytes))
        .width(size)
        .height(size)
        .content_fit(ContentFit::Contain)
        .style(move |_, _| svg::Style { color: Some(color) })
        .into()
}

pub fn brand_logo<'a, M: 'a>(size: f32) -> Element<'a, M> {
    svg(svg::Handle::from_memory(BRAND_PRISM))
        .width(size)
        .height(size)
        .content_fit(ContentFit::Contain)
        .into()
}
