//! Studio chrome theme tokens plus the bridge between `forge-core` design
//! tokens and GPUI's runtime theme.
//!
//! The studio shell, docks and overlays use the fixed monochrome
//! [`StudioTheme::studio`] palette so the app chrome stays calm and legible no
//! matter which project or token preset is open. Canvas previews keep deriving
//! their colors from the project's design tokens via
//! [`StudioTheme::from_tokens`].

use forge_core::{Color, DesignTokens, ThemeMode};
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::component::{Sizable as _, Theme, ThemeMode as KitThemeMode};
use gpui_kit::*;

pub const STUDIO_SANS: &str = "Segoe UI";
pub const STUDIO_MONO: &str = "Cascadia Mono";

pub fn color_to_hsla(color: Color) -> Hsla {
    let hex = u32::from_be_bytes([color.r, color.g, color.b, color.a]);
    Hsla::from(rgba(hex))
}

pub fn semantic_hsla(tokens: &DesignTokens, mode: ThemeMode, key: &str, fallback: Hsla) -> Hsla {
    tokens
        .palette(mode)
        .get(key)
        .and_then(|value| Color::parse_hex(value).ok())
        .map(color_to_hsla)
        .unwrap_or(fallback)
}

/// Resolve a node style value: semantic token name (e.g. `bg.surface`) or raw hex.
pub fn resolve_hsla(tokens: &DesignTokens, mode: ThemeMode, value: &str, fallback: Hsla) -> Hsla {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return fallback;
    }
    if trimmed.eq_ignore_ascii_case("transparent") {
        return StudioTheme::transparent();
    }
    if let Ok(color) = Color::parse_hex(trimmed) {
        return color_to_hsla(color);
    }
    semantic_hsla(tokens, mode, trimmed, fallback)
}

#[derive(Clone, Copy, Debug)]
pub struct StudioTheme {
    pub bg_canvas: Hsla,
    pub bg_surface: Hsla,
    pub bg_elevated: Hsla,
    pub bg_muted: Hsla,
    pub bg_accent: Hsla,
    pub fg_primary: Hsla,
    pub fg_secondary: Hsla,
    pub fg_muted: Hsla,
    pub fg_on_accent: Hsla,
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub accent_active: Hsla,
    pub danger: Hsla,
    pub danger_hover: Hsla,
    pub success: Hsla,
    pub warning: Hsla,
    pub info: Hsla,
    pub border: Hsla,
    pub border_strong: Hsla,
    pub ring: Hsla,
    pub charts: [Hsla; 5],
    pub radius_sm: Pixels,
    pub radius_md: Pixels,
    pub radius_lg: Pixels,
    pub font_sm: Pixels,
    pub font_md: Pixels,
    pub is_dark: bool,
}

impl StudioTheme {
    pub fn transparent() -> Hsla {
        Hsla::from(rgba(0x0000_0000))
    }

    /// Fixed monochrome chrome palette for the studio shell and docks: warm
    /// charcoal surfaces with an inverted ink accent in dark mode, clean paper
    /// white with a black ink accent in light mode.
    pub fn studio(mode: ThemeMode) -> Self {
        let c = |hex: u32| Hsla::from(rgba(hex));
        if mode.is_dark() {
            Self {
                bg_canvas: c(0x2121_21ff),
                bg_surface: c(0x1717_17ff),
                bg_elevated: c(0x2f2f_2fff),
                bg_muted: c(0x2a2a_2aff),
                bg_accent: c(0x3434_34ff),
                fg_primary: c(0xecec_ecff),
                fg_secondary: c(0xcccc_ccff),
                fg_muted: c(0xbaba_baff),
                fg_on_accent: c(0x1414_14ff),
                accent: c(0xecec_ecff),
                accent_hover: c(0xffff_ffff),
                accent_active: c(0xd4d4_d4ff),
                danger: c(0xfca5_a5ff),
                danger_hover: c(0xfeca_caff),
                success: c(0x34d3_99ff),
                warning: c(0xfbbf_24ff),
                info: c(0x8fc7_ffff),
                border: c(0x2e2e_2eff),
                border_strong: c(0x4545_45ff),
                ring: c(0xb4b4_b4ff),
                charts: [
                    c(0x60a5_faff),
                    c(0x34d3_99ff),
                    c(0xfbbf_24ff),
                    c(0xf871_71ff),
                    c(0xa78b_faff),
                ],
                radius_sm: px(8.0),
                radius_md: px(12.0),
                radius_lg: px(16.0),
                font_sm: px(12.0),
                font_md: px(14.0),
                is_dark: true,
            }
        } else {
            Self {
                bg_canvas: c(0xffff_ffff),
                bg_surface: c(0xf9f9_f9ff),
                bg_elevated: c(0xffff_ffff),
                bg_muted: c(0xf0f0_f0ff),
                bg_accent: c(0xe9e9_e9ff),
                fg_primary: c(0x0d0d_0dff),
                fg_secondary: c(0x3d3d_3dff),
                fg_muted: c(0x6666_66ff),
                fg_on_accent: c(0xffff_ffff),
                accent: c(0x0d0d_0dff),
                accent_hover: c(0x2a2a_2aff),
                accent_active: c(0x0000_00ff),
                danger: c(0xcf22_2eff),
                danger_hover: c(0xa61b_1bff),
                success: c(0x0f6e_4dff),
                warning: c(0x8a5a_00ff),
                info: c(0x1d4e_d8ff),
                border: c(0xe5e5_e5ff),
                border_strong: c(0xd4d4_d4ff),
                ring: c(0x0d0d_0dff),
                charts: [
                    c(0x2563_ebff),
                    c(0x16a3_4aff),
                    c(0xd977_06ff),
                    c(0xdc26_26ff),
                    c(0x7c3a_edff),
                ],
                radius_sm: px(8.0),
                radius_md: px(12.0),
                radius_lg: px(16.0),
                font_sm: px(12.0),
                font_md: px(14.0),
                is_dark: false,
            }
        }
    }

    pub fn from_tokens(tokens: &DesignTokens, mode: ThemeMode) -> Self {
        let dark = mode.is_dark();
        let fb_canvas = if dark {
            Hsla::from(rgba(0x0b10_20ff))
        } else {
            Hsla::from(rgba(0xf8fa_fcff))
        };
        let fb_surface = if dark {
            Hsla::from(rgba(0x111827ff))
        } else {
            Hsla::from(rgba(0xffff_ffff))
        };
        let fb_elevated = if dark {
            Hsla::from(rgba(0x1f29_3bff))
        } else {
            Hsla::from(rgba(0xffff_ffff))
        };
        let fb_muted = if dark {
            Hsla::from(rgba(0x1f29_3bff))
        } else {
            Hsla::from(rgba(0xf1f5_f9ff))
        };
        let fb_accent_bg = if dark {
            Hsla::from(rgba(0x1f29_3bff))
        } else {
            Hsla::from(rgba(0xf1f5_f9ff))
        };
        let fb_fg = if dark {
            Hsla::from(rgba(0xf8fa_fcff))
        } else {
            Hsla::from(rgba(0x0f17_2aff))
        };
        let fb_fg_secondary = if dark {
            Hsla::from(rgba(0xcbd5_e1ff))
        } else {
            Hsla::from(rgba(0x4755_69ff))
        };
        let fb_fg_muted = if dark {
            Hsla::from(rgba(0x94a3_b8ff))
        } else {
            Hsla::from(rgba(0x6474_8bff))
        };
        let fb_on_accent = if dark {
            Hsla::from(rgba(0x0f17_2aff))
        } else {
            Hsla::from(rgba(0xffff_ffff))
        };
        let fb_accent = if dark {
            Hsla::from(rgba(0xe2e8_f0ff))
        } else {
            Hsla::from(rgba(0x0f17_2aff))
        };
        let fb_border = if dark {
            Hsla::from(rgba(0x3341_55ff))
        } else {
            Hsla::from(rgba(0xe2e8_f0ff))
        };
        let g = |key: &str, fallback: Hsla| semantic_hsla(tokens, mode, key, fallback);
        let spacing_font = |key: &str, fallback: f32| {
            tokens
                .typography
                .sizes
                .get(key)
                .copied()
                .or_else(|| tokens.resolve_len(&format!("font.{key}")).ok())
                .unwrap_or(fallback)
        };
        let radius = |key: &str, fallback: f32| {
            tokens
                .radius
                .get(key)
                .copied()
                .or_else(|| tokens.resolve_len(&format!("radius.{key}")).ok())
                .unwrap_or(fallback)
        };
        Self {
            bg_canvas: g("bg.canvas", fb_canvas),
            bg_surface: g("bg.surface", fb_surface),
            bg_elevated: g("bg.elevated", fb_elevated),
            bg_muted: g("bg.muted", fb_muted),
            bg_accent: g("bg.accent", fb_accent_bg),
            fg_primary: g("fg.primary", fb_fg),
            fg_secondary: g("fg.secondary", fb_fg_secondary),
            fg_muted: g("fg.muted", fb_fg_muted),
            fg_on_accent: g("fg.on_accent", fb_on_accent),
            accent: g("accent.default", fb_accent),
            accent_hover: g("accent.hover", fb_accent),
            accent_active: g("accent.active", fb_accent),
            danger: g("danger.default", Hsla::from(rgba(0xdc26_26ff))),
            danger_hover: g("danger.hover", Hsla::from(rgba(0xb91c_1cff))),
            success: g("success.default", Hsla::from(rgba(0x16a3_4aff))),
            warning: g("warning.default", Hsla::from(rgba(0xd977_06ff))),
            info: g("info.default", Hsla::from(rgba(0x2563_ebff))),
            border: g("border.default", fb_border),
            border_strong: g("border.strong", fb_border),
            ring: g("ring.default", fb_accent),
            charts: [
                g("chart.1", Hsla::from(rgba(0x6366_f1ff))),
                g("chart.2", Hsla::from(rgba(0x06b6_d4ff))),
                g("chart.3", Hsla::from(rgba(0x22c5_5eff))),
                g("chart.4", Hsla::from(rgba(0xf59e_0bff))),
                g("chart.5", Hsla::from(rgba(0xef44_44ff))),
            ],
            radius_sm: px(radius("sm", 4.0)),
            radius_md: px(radius("md", 8.0)),
            radius_lg: px(radius("lg", 12.0)),
            font_sm: px(spacing_font("sm", 12.0)),
            font_md: px(spacing_font("md", 14.0)),
            is_dark: dark,
        }
    }
}

/// Push the design tokens into the global `gpui-kit` theme so every native
/// widget on the canvas (buttons, inputs, tabs, tables...) repaints instantly.
pub fn apply_tokens_to_theme(tokens: &DesignTokens, mode: ThemeMode, cx: &mut App) {
    let th = StudioTheme::from_tokens(tokens, mode);
    let kit_mode = if mode.is_dark() {
        KitThemeMode::Dark
    } else {
        KitThemeMode::Light
    };
    let white = Hsla::from(rgba(0xffff_ffff));
    let black = Hsla::from(rgba(0x0000_00ff));
    let danger_fg = semantic_hsla(tokens, mode, "danger.fg", white);
    let success_fg = semantic_hsla(tokens, mode, "success.fg", white);
    let warning_fg = semantic_hsla(tokens, mode, "warning.fg", black);
    let info_fg = semantic_hsla(tokens, mode, "info.fg", white);
    let sans_family: SharedString = tokens.typography.sans_family.clone().into();
    let mono_family: SharedString = tokens.typography.mono_family.clone().into();
    Theme::update(cx, |theme| {
        theme.mode = kit_mode;
        theme.background = th.bg_canvas;
        theme.foreground = th.fg_primary;
        theme.primary = th.accent;
        theme.primary_foreground = th.fg_on_accent;
        theme.primary_hover = th.accent_hover;
        theme.primary_active = th.accent_active;
        theme.secondary = th.bg_muted;
        theme.secondary_foreground = th.fg_primary;
        theme.muted = th.bg_muted;
        theme.muted_foreground = th.fg_muted;
        theme.accent = th.bg_accent;
        theme.accent_foreground = th.fg_primary;
        theme.danger = th.danger;
        theme.danger_foreground = danger_fg;
        theme.danger_hover = th.danger_hover;
        theme.border = th.border;
        theme.input = th.border;
        theme.ring = th.ring;
        theme.popover = th.bg_surface;
        theme.popover_foreground = th.fg_primary;
        theme.sidebar = th.bg_surface;
        theme.sidebar_foreground = th.fg_primary;
        theme.sidebar_accent = th.bg_accent;
        theme.sidebar_border = th.border;
        theme.success = th.success;
        theme.success_foreground = success_fg;
        theme.warning = th.warning;
        theme.warning_foreground = warning_fg;
        theme.info = th.info;
        theme.info_foreground = info_fg;
        theme.chart_1 = th.charts[0];
        theme.chart_2 = th.charts[1];
        theme.chart_3 = th.charts[2];
        theme.chart_4 = th.charts[3];
        theme.chart_5 = th.charts[4];
        theme.radius = th.radius_md;
        theme.radius_lg = th.radius_lg;
        theme.font_size = th.font_md;
        theme.font_family = sans_family;
        theme.mono_font_family = mono_family;
        theme.mono_font_size = th.font_sm;
    });
}

/// Small chrome text field styled with the studio palette.
pub fn studio_input(entity: &Entity<InputState>, th: &StudioTheme) -> Input {
    Input::new(entity)
        .small()
        .bg(th.bg_muted)
        .border_color(th.border)
        .text_color(th.fg_primary)
        .rounded(th.radius_sm)
}

/// Multi-line chrome text field styled with the studio palette.
pub fn studio_textarea(entity: &Entity<TextareaState>, th: &StudioTheme) -> Textarea {
    Textarea::new(entity)
        .bg(th.bg_muted)
        .border_color(th.border)
        .text_color(th.fg_primary)
        .rounded(th.radius_sm)
}
