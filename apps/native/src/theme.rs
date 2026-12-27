// SPDX-License-Identifier: GPL-3.0-only
//! Pure-Rust iced theme & style tokens matching `apps/desktop/src/style.css`
//! and `App.vue` pixel-for-pixel across Dark and Light modes.

use iced::gradient::Linear;
use iced::widget::{button, container, pick_list, text_input};
use iced::{Background, Border, Color, Gradient, Radians, Theme};

pub const PRESET_ACCENTS: &[(&str, &str)] = &[
    ("Emerald", "#10B981"),
    ("Blue", "#3B82F6"),
    ("Violet", "#8B5CF6"),
    ("Amber", "#F59E0B"),
    ("Pink", "#EC4899"),
    ("Cyan", "#06B6D4"),
    ("Red", "#EF4444"),
    ("Indigo", "#6366F1"),
    ("Teal", "#14B8A6"),
    ("Orange", "#F97316"),
    ("Rose", "#F43F5E"),
    ("Slate", "#64748B"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiMode {
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub mode: UiMode,
    pub bg: Color,
    pub rail: Color,
    pub rail_border: Color,
    pub surface: Color,
    pub surface_alt: Color,
    pub surface_hover: Color,
    pub hero_a: Color,
    pub hero_b: Color,
    pub hero_c: Color,
    pub hero_border: Color,
    pub border: Color,
    pub text: Color,
    pub text_soft: Color,
    pub text_muted: Color,
    pub accent: Color,
    pub accent_text: Color,
    pub accent_soft: Color,
    pub accent_border: Color,
    pub danger: Color,
    pub danger_soft: Color,
    pub warning: Color,
    pub info: Color,
    pub info_soft: Color,
    pub info_border: Color,
    pub pill_raised: Color,
    pub radius: f32,
}

pub fn parse_hex_color(hex: &str) -> Color {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() == 6
        && let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&clean[0..2], 16),
            u8::from_str_radix(&clean[2..4], 16),
            u8::from_str_radix(&clean[4..6], 16),
        )
    {
        return Color::from_rgb8(r, g, b);
    }
    Color::from_rgb8(16, 185, 129)
}

fn with_alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

fn lighten(c: Color, ratio: f32) -> Color {
    Color::from_rgb(
        c.r + (1.0 - c.r) * ratio,
        c.g + (1.0 - c.g) * ratio,
        c.b + (1.0 - c.b) * ratio,
    )
}

fn darken(c: Color, ratio: f32) -> Color {
    Color::from_rgb(c.r * (1.0 - ratio), c.g * (1.0 - ratio), c.b * (1.0 - ratio))
}

impl Palette {
    pub fn build(mode: UiMode, accent_hex: &str, radius: f32) -> Self {
        let accent = parse_hex_color(accent_hex);
        let is_emerald = accent_hex.trim().eq_ignore_ascii_case("#10B981");
        match mode {
            UiMode::Dark => Self {
                mode,
                bg: Color::from_rgb8(0x0B, 0x0B, 0x0F),
                rail: Color::from_rgb8(0x0F, 0x0F, 0x14),
                rail_border: Color::from_rgb8(0x22, 0x22, 0x2B),
                surface: Color::from_rgb8(0x11, 0x11, 0x16),
                surface_alt: Color::from_rgb8(0x16, 0x16, 0x1D),
                surface_hover: Color::from_rgb8(0x1E, 0x1E, 0x28),
                // Exact `.pf-hero-card` dark gradient: #14141C -> #161A22 -> #11221D
                hero_a: Color::from_rgb8(0x14, 0x14, 0x1C),
                hero_b: Color::from_rgb8(0x16, 0x1A, 0x22),
                hero_c: Color::from_rgb8(0x11, 0x22, 0x1D),
                hero_border: Color::from_rgb8(0x26, 0x26, 0x34),
                border: Color::from_rgb8(0x24, 0x24, 0x2F),
                text: Color::from_rgb8(0xFA, 0xFA, 0xFA),
                text_soft: Color::from_rgb8(0xD4, 0xD4, 0xD8),
                text_muted: Color::from_rgb8(0x9C, 0xA3, 0xAF),
                accent,
                accent_text: if is_emerald {
                    Color::from_rgb8(0x34, 0xD3, 0x99)
                } else {
                    lighten(accent, 0.25)
                },
                accent_soft: with_alpha(accent, 0.10),
                accent_border: with_alpha(lighten(accent, 0.18), 0.30),
                danger: Color::from_rgb8(0xF8, 0x71, 0x71),
                danger_soft: Color::from_rgba8(0xEF, 0x44, 0x44, 0.12),
                warning: Color::from_rgb8(0xF5, 0x9E, 0x0B),
                info: Color::from_rgb8(0x38, 0xBD, 0xF8),
                info_soft: Color::from_rgba8(0x38, 0xBD, 0xF8, 0.15),
                info_border: Color::from_rgba8(0x38, 0xBD, 0xF8, 0.35),
                pill_raised: Color::from_rgb8(0x2A, 0x2A, 0x37),
                radius,
            },
            UiMode::Light => Self {
                mode,
                bg: Color::from_rgb8(0xF4, 0xF5, 0xF8),
                rail: Color::from_rgb8(0xEC, 0xEF, 0xF4),
                rail_border: Color::from_rgb8(0xD7, 0xDC, 0xE6),
                surface: Color::WHITE,
                surface_alt: Color::from_rgb8(0xF8, 0xFA, 0xFC),
                surface_hover: Color::from_rgb8(0xE8, 0xED, 0xF5),
                // Exact `.pf-hero-card` light gradient: #FFFFFF -> #F4F7FB -> #E7F7F0
                hero_a: Color::WHITE,
                hero_b: Color::from_rgb8(0xF4, 0xF7, 0xFB),
                hero_c: Color::from_rgb8(0xE7, 0xF7, 0xF0),
                hero_border: Color::from_rgb8(0xD2, 0xDA, 0xE6),
                border: Color::from_rgb8(0xD7, 0xDC, 0xE6),
                text: Color::from_rgb8(0x0F, 0x17, 0x2A),
                text_soft: Color::from_rgb8(0x33, 0x41, 0x55),
                text_muted: Color::from_rgb8(0x64, 0x74, 0x8B),
                accent,
                accent_text: if is_emerald {
                    Color::from_rgb8(0x05, 0x96, 0x69)
                } else {
                    darken(accent, 0.12)
                },
                accent_soft: with_alpha(accent, 0.10),
                accent_border: with_alpha(accent, 0.34),
                danger: Color::from_rgb8(0xDC, 0x26, 0x26),
                danger_soft: Color::from_rgba8(0xDC, 0x26, 0x26, 0.10),
                warning: Color::from_rgb8(0xB4, 0x53, 0x09),
                info: Color::from_rgb8(0x02, 0x84, 0xC7),
                info_soft: Color::from_rgba8(0x02, 0x84, 0xC7, 0.12),
                info_border: Color::from_rgba8(0x02, 0x84, 0xC7, 0.32),
                pill_raised: Color::WHITE,
                radius,
            },
        }
    }

    pub fn to_iced_theme(self) -> Theme {
        let name = if self.mode == UiMode::Light {
            "PrismFork Light"
        } else {
            "PrismFork Dark"
        };
        Theme::custom(
            name.to_string(),
            iced::theme::Palette {
                background: self.bg,
                text: self.text,
                primary: self.accent,
                success: self.accent,
                danger: self.danger,
            },
        )
    }
}

pub fn panel_style(p: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(p.surface)),
        border: Border {
            color: p.border,
            width: 1.0,
            radius: p.radius.into(),
        },
        text_color: Some(p.text),
        ..Default::default()
    }
}

pub fn card_style(p: Palette, selected: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(if selected {
            if p.mode == UiMode::Dark {
                Color::from_rgb8(0x12, 0x1B, 0x18)
            } else {
                p.accent_soft
            }
        } else {
            p.surface
        })),
        border: Border {
            color: if selected { p.accent } else { p.border },
            width: if selected { 1.5 } else { 1.0 },
            radius: p.radius.into(),
        },
        text_color: Some(p.text),
        ..Default::default()
    }
}

pub fn hero_style(p: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let grad = Linear::new(Radians(std::f32::consts::FRAC_PI_4 * 3.0))
            .add_stop(0.0, p.hero_a)
            .add_stop(0.65, p.hero_b)
            .add_stop(1.0, p.hero_c);
        container::Style {
            background: Some(Background::Gradient(Gradient::Linear(grad))),
            border: Border {
                color: p.hero_border,
                width: 1.0,
                radius: 16.0.into(),
            },
            text_color: Some(p.text),
            ..Default::default()
        }
    }
}

pub fn header_style(p: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(p.surface)),
        border: Border {
            color: p.rail_border,
            width: 1.0,
            radius: 0.0.into(),
        },
        text_color: Some(p.text),
        ..Default::default()
    }
}

pub fn rail_style(p: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(p.rail)),
        border: Border {
            color: p.rail_border,
            width: 1.0,
            radius: 0.0.into(),
        },
        text_color: Some(p.text),
        ..Default::default()
    }
}

pub fn dock_style(p: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(p.surface)),
        border: Border {
            color: p.rail_border,
            width: 1.0,
            radius: 0.0.into(),
        },
        text_color: Some(p.text),
        ..Default::default()
    }
}

pub fn badge_style(bg: Color, border: Color, text_color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: border,
            width: 1.0,
            radius: 9.0.into(),
        },
        text_color: Some(text_color),
        ..Default::default()
    }
}

pub fn primary_btn(p: Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered => darken(p.accent, 0.12),
            button::Status::Pressed => darken(p.accent, 0.20),
            button::Status::Disabled => p.surface_alt,
            button::Status::Active => p.accent,
        };
        let text_color = if matches!(status, button::Status::Disabled) {
            p.text_muted
        } else {
            Color::WHITE
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color,
            border: Border {
                color: if matches!(status, button::Status::Disabled) {
                    p.border
                } else {
                    Color::TRANSPARENT
                },
                width: 1.0,
                radius: 12.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn split_accent_btn(p: Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered => p.accent,
            button::Status::Pressed => darken(p.accent, 0.22),
            button::Status::Disabled => p.surface_alt,
            button::Status::Active => darken(p.accent, 0.14),
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if matches!(status, button::Status::Disabled) {
                p.text_muted
            } else {
                Color::WHITE
            },
            border: Border {
                radius: 12.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn danger_btn(p: Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, txt) = match status {
            button::Status::Hovered => (Color::from_rgb8(0xEF, 0x44, 0x44), Color::WHITE),
            button::Status::Pressed => (Color::from_rgb8(0xDC, 0x26, 0x26), Color::WHITE),
            button::Status::Disabled => (p.surface_alt, p.text_muted),
            button::Status::Active => (p.danger_soft, p.danger),
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: txt,
            border: Border {
                color: with_alpha(p.danger, 0.32),
                width: 1.0,
                radius: 9.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn ghost_btn(p: Palette, active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered => {
                if active {
                    with_alpha(p.accent, 0.14)
                } else {
                    p.surface_hover
                }
            }
            button::Status::Pressed => p.surface_hover,
            button::Status::Disabled => p.surface,
            button::Status::Active => {
                if active {
                    p.accent_soft
                } else {
                    p.surface_alt
                }
            }
        };
        let text_color = match status {
            button::Status::Disabled => p.text_muted,
            _ if active => p.accent_text,
            _ => p.text_soft,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color,
            border: Border {
                color: if active { p.accent_border } else { p.border },
                width: 1.0,
                radius: 10.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn dock_action_btn(p: Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered => p.surface_hover,
            button::Status::Pressed => p.surface_hover,
            button::Status::Disabled => p.surface,
            button::Status::Active => p.surface_alt,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if matches!(status, button::Status::Disabled) {
                p.text_muted
            } else {
                p.text_soft
            },
            border: Border {
                color: p.border,
                width: 1.0,
                radius: 8.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn rail_icon_btn(p: Palette, active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered => {
                if active {
                    with_alpha(p.accent, 0.14)
                } else {
                    p.surface_hover
                }
            }
            _ if active => p.accent_soft,
            _ => Color::TRANSPARENT,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if active { p.accent_text } else { p.text_muted },
            border: Border {
                color: if active {
                    p.accent_border
                } else {
                    Color::TRANSPARENT
                },
                width: 1.0,
                radius: 12.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn pill_track_style(p: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(p.surface_alt)),
        border: Border {
            color: p.border,
            width: 1.0,
            radius: 14.0.into(),
        },
        text_color: Some(p.text),
        ..Default::default()
    }
}

pub fn pill_tab_btn(p: Palette, active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered if !active => p.surface_hover,
            _ if active => p.pill_raised,
            _ => Color::TRANSPARENT,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if active { p.text } else { p.text_muted },
            border: Border {
                color: if active { p.border } else { Color::TRANSPARENT },
                width: if active { 1.0 } else { 0.0 },
                radius: 10.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn nav_btn(p: Palette, active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered => {
                if active {
                    with_alpha(p.accent, 0.14)
                } else {
                    p.surface_hover
                }
            }
            _ if active => p.accent_soft,
            _ => Color::TRANSPARENT,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if active { p.accent_text } else { p.text_muted },
            border: Border {
                color: if active {
                    p.accent_border
                } else {
                    Color::TRANSPARENT
                },
                width: 1.0,
                radius: 10.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn input_style(p: Palette) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |theme, status| {
        let mut s = text_input::default(theme, status);
        s.background = Background::Color(p.surface_alt);
        s.border = Border {
            color: if matches!(status, text_input::Status::Focused) {
                p.accent
            } else {
                p.border
            },
            width: 1.0,
            radius: 9.0.into(),
        };
        s.placeholder = p.text_muted;
        s.value = p.text;
        s.selection = with_alpha(p.accent, 0.35);
        s
    }
}

pub fn pick_style(p: Palette) -> impl Fn(&Theme, pick_list::Status) -> pick_list::Style {
    move |theme, status| {
        let mut s = pick_list::default(theme, status);
        s.background = Background::Color(p.surface_alt);
        s.text_color = p.text;
        s.placeholder_color = p.text_muted;
        s.handle_color = p.text_muted;
        s.border = Border {
            color: p.border,
            width: 1.0,
            radius: 9.0.into(),
        };
        s
    }
}
