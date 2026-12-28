//! Semantic design tokens, built-in presets and resolution helpers.
//!
//! Component nodes reference tokens by name (`bg.surface`, `fg.primary`,
//! `accent.default`, `space.md`, `radius.md`, `font.body`) so a single edit here
//! updates every node on the canvas and every exported `theme.rs`.

use crate::util::json_merge_patch;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    Light,
    Dark,
}

impl ThemeMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            ThemeMode::Light => "light",
            ThemeMode::Dark => "dark",
        }
    }

    pub fn is_dark(&self) -> bool {
        matches!(self, ThemeMode::Dark)
    }

    pub fn toggled(&self) -> Self {
        match self {
            ThemeMode::Light => ThemeMode::Dark,
            ThemeMode::Dark => ThemeMode::Light,
        }
    }
}

/// A tiny RGBA colour value that is independent of GPUI so the core stays
/// headless-testable. The app converts it to `gpui::Rgba`/`Hsla`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const TRANSPARENT: Color = Color { r: 0, g: 0, b: 0, a: 0 };
    pub const WHITE: Color = Color { r: 255, g: 255, b: 255, a: 255 };
    pub const BLACK: Color = Color { r: 0, g: 0, b: 0, a: 255 };

    pub fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub fn parse_hex(input: &str) -> Result<Self, TokenError> {
        let raw = input.trim();
        let hex = raw
            .strip_prefix('#')
            .ok_or_else(|| TokenError::InvalidColor(raw.to_string()))?;
        let digit = |c: u8| -> Result<u8, TokenError> {
            match c {
                b'0'..=b'9' => Ok(c - b'0'),
                b'a'..=b'f' => Ok(c - b'a' + 10),
                b'A'..=b'F' => Ok(c - b'A' + 10),
                _ => Err(TokenError::InvalidColor(raw.to_string())),
            }
        };
        let bytes = hex.as_bytes();
        let pair = |hi: u8, lo: u8| -> Result<u8, TokenError> { Ok(digit(hi)? * 16 + digit(lo)?) };
        match bytes.len() {
            3 => Ok(Self::new(
                digit(bytes[0])? * 17,
                digit(bytes[1])? * 17,
                digit(bytes[2])? * 17,
            )),
            4 => Ok(Self::rgba(
                digit(bytes[0])? * 17,
                digit(bytes[1])? * 17,
                digit(bytes[2])? * 17,
                digit(bytes[3])? * 17,
            )),
            6 => Ok(Self::new(
                pair(bytes[0], bytes[1])?,
                pair(bytes[2], bytes[3])?,
                pair(bytes[4], bytes[5])?,
            )),
            8 => Ok(Self::rgba(
                pair(bytes[0], bytes[1])?,
                pair(bytes[2], bytes[3])?,
                pair(bytes[4], bytes[5])?,
                pair(bytes[6], bytes[7])?,
            )),
            _ => Err(TokenError::InvalidColor(raw.to_string())),
        }
    }

    pub fn to_hex(&self) -> String {
        if self.a == 255 {
            format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
        } else {
            format!("#{:02x}{:02x}{:02x}{:02x}", self.r, self.g, self.b, self.a)
        }
    }

    pub fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    pub fn mix(a: Color, b: Color, t: f32) -> Color {
        let t = t.clamp(0.0, 1.0);
        let lerp = |x: u8, y: u8| -> u8 { (x as f32 + (y as f32 - x as f32) * t).round() as u8 };
        Color::rgba(lerp(a.r, b.r), lerp(a.g, b.g), lerp(a.b, b.b), lerp(a.a, b.a))
    }

    /// WCAG relative luminance (alpha composited over opaque black).
    pub fn relative_luminance(&self) -> f32 {
        fn channel(v: u8) -> f32 {
            let c = v as f32 / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        }
        let a = self.a as f32 / 255.0;
        let r = channel(self.r) * a;
        let g = channel(self.g) * a;
        let b = channel(self.b) * a;
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    pub fn contrast_ratio(a: Color, b: Color) -> f32 {
        let la = a.relative_luminance();
        let lb = b.relative_luminance();
        let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum TokenError {
    #[error("unknown color token `{0}` (expected a semantic token like `bg.surface` or a hex color like `#1e293b`)")]
    UnknownColorToken(String),
    #[error("invalid color `{0}` (expected `#rgb`, `#rrggbb`, `#rrggbbaa` or `transparent`)")]
    InvalidColor(String),
    #[error("unknown design token `{0}` (expected e.g. `space.md`, `radius.md`, `font.md` or pixels like `12px`)")]
    UnknownToken(String),
    #[error("invalid length `{0}` (expected a token like `space.md` or pixels like `12px`)")]
    InvalidLength(String),
}

macro_rules! define_semantic_colors {
    ($( $field:ident => $key:literal ),* $(,)?) => {
        /// Light/dark semantic colour palette. JSON keys are the token names
        /// used by node styles (`bg.surface`, `fg.primary`, …).
        #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct SemanticColors {
            $( #[serde(rename = $key)] pub $field: String, )*
        }

        impl SemanticColors {
            pub const KEYS: &'static [&'static str] = &[ $( $key ),* ];

            pub fn get(&self, key: &str) -> Option<&str> {
                match key {
                    $( $key => Some(self.$field.as_str()), )*
                    _ => None,
                }
            }

            pub fn get_mut(&mut self, key: &str) -> Option<&mut String> {
                match key {
                    $( $key => Some(&mut self.$field), )*
                    _ => None,
                }
            }

            pub fn set(&mut self, key: &str, value: impl Into<String>) -> Result<(), TokenError> {
                match key {
                    $( $key => { self.$field = value.into(); Ok(()) } )*
                    _ => Err(TokenError::UnknownColorToken(key.to_string())),
                }
            }

            pub fn entries(&self) -> Vec<(&'static str, &str)> {
                vec![ $( ($key, self.$field.as_str()) ),* ]
            }

            pub fn validate(&self) -> Result<(), TokenError> {
                for (key, value) in self.entries() {
                    if value.eq_ignore_ascii_case("transparent") {
                        continue;
                    }
                    Color::parse_hex(value).map_err(|_| {
                        TokenError::InvalidColor(format!("{key}: {value}"))
                    })?;
                }
                Ok(())
            }

            /// All-empty palette used as a scratch base while building presets.
            pub fn zeroed() -> Self {
                Self { $( $field: String::new(), )* }
            }
        }
    };
}

define_semantic_colors! {
    bg_canvas => "bg.canvas",
    bg_surface => "bg.surface",
    bg_elevated => "bg.elevated",
    bg_muted => "bg.muted",
    bg_accent => "bg.accent",
    fg_primary => "fg.primary",
    fg_secondary => "fg.secondary",
    fg_muted => "fg.muted",
    fg_on_accent => "fg.on_accent",
    accent_default => "accent.default",
    accent_hover => "accent.hover",
    accent_active => "accent.active",
    danger_default => "danger.default",
    danger_hover => "danger.hover",
    danger_fg => "danger.fg",
    success_default => "success.default",
    success_fg => "success.fg",
    warning_default => "warning.default",
    warning_fg => "warning.fg",
    info_default => "info.default",
    info_fg => "info.fg",
    border_default => "border.default",
    border_strong => "border.strong",
    ring_default => "ring.default",
    chart_1 => "chart.1",
    chart_2 => "chart.2",
    chart_3 => "chart.3",
    chart_4 => "chart.4",
    chart_5 => "chart.5",
}

impl Default for SemanticColors {
    fn default() -> Self {
        shadcn_slate().light
    }
}

/// Maps a semantic token name to the struct field accessor used by GPUI code.
pub fn semantic_rust_field(key: &str) -> Option<&'static str> {
    Some(match key {
        "bg.canvas" => "bg_canvas",
        "bg.surface" => "bg_surface",
        "bg.elevated" => "bg_elevated",
        "bg.muted" => "bg_muted",
        "bg.accent" => "bg_accent",
        "fg.primary" => "fg_primary",
        "fg.secondary" => "fg_secondary",
        "fg.muted" => "fg_muted",
        "fg.on_accent" => "fg_on_accent",
        "accent.default" => "accent_default",
        "accent.hover" => "accent_hover",
        "accent.active" => "accent_active",
        "danger.default" => "danger_default",
        "danger.hover" => "danger_hover",
        "danger.fg" => "danger_fg",
        "success.default" => "success_default",
        "success.fg" => "success_fg",
        "warning.default" => "warning_default",
        "warning.fg" => "warning_fg",
        "info.default" => "info_default",
        "info.fg" => "info_fg",
        "border.default" => "border_default",
        "border.strong" => "border_strong",
        "ring.default" => "ring_default",
        "chart.1" => "chart_1",
        "chart.2" => "chart_2",
        "chart.3" => "chart_3",
        "chart.4" => "chart_4",
        "chart.5" => "chart_5",
        _ => return None,
    })
}

/// Friendly labels for palette editors.
pub fn semantic_color_label(key: &str) -> &'static str {
    match key {
        "bg.canvas" => "Canvas background",
        "bg.surface" => "Surface",
        "bg.elevated" => "Elevated surface",
        "bg.muted" => "Muted background",
        "bg.accent" => "Subtle accent",
        "fg.primary" => "Primary text",
        "fg.secondary" => "Secondary text",
        "fg.muted" => "Muted text",
        "fg.on_accent" => "Text on accent",
        "accent.default" => "Accent",
        "accent.hover" => "Accent hover",
        "accent.active" => "Accent active",
        "danger.default" => "Danger",
        "danger.hover" => "Danger hover",
        "danger.fg" => "On danger",
        "success.default" => "Success",
        "success.fg" => "On success",
        "warning.default" => "Warning",
        "warning.fg" => "On warning",
        "info.default" => "Info",
        "info.fg" => "On info",
        "border.default" => "Border",
        "border.strong" => "Strong border",
        "ring.default" => "Focus ring",
        "chart.1" => "Chart 1",
        "chart.2" => "Chart 2",
        "chart.3" => "Chart 3",
        "chart.4" => "Chart 4",
        "chart.5" => "Chart 5",
        _ => "Color",
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TypographyScale {
    pub sans_family: String,
    pub mono_family: String,
    /// Font size tokens, referenced as `font.<key>` (xs, sm, md, lg, xl, 2xl, 3xl).
    pub sizes: BTreeMap<String, f32>,
}

impl Default for TypographyScale {
    fn default() -> Self {
        shadcn_slate().typography
    }
}

/// The full design system for a project: light/dark semantic colours plus
/// spacing, radius and typography scales.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DesignTokens {
    pub schema_version: u32,
    /// The preset this token set originated from (informational).
    pub preset: String,
    pub light: SemanticColors,
    pub dark: SemanticColors,
    /// Spacing scale, referenced as `space.<key>` (values are pixels).
    pub spacing: BTreeMap<String, f32>,
    /// Corner radius scale, referenced as `radius.<key>` (values are pixels).
    pub radius: BTreeMap<String, f32>,
    pub typography: TypographyScale,
}

impl Default for DesignTokens {
    fn default() -> Self {
        shadcn_slate()
    }
}

impl DesignTokens {
    /// Build tokens from one of the built-in presets.
    pub fn from_preset(id: &str) -> Option<Self> {
        let mut tokens = match id {
            "neutral_mono" => neutral_mono(),
            "shadcn_slate" => shadcn_slate(),
            "high_contrast_dev" => high_contrast_dev(),
            "warm_editorial" => warm_editorial(),
            "compact_windows_utility" => compact_windows_utility(),
            _ => return None,
        };
        tokens.preset = id.to_string();
        Some(tokens)
    }

    /// Replace this token set with the given preset (keeping the preset id).
    pub fn apply_preset(&mut self, id: &str) -> bool {
        if let Some(preset) = DesignTokens::from_preset(id) {
            *self = preset;
            true
        } else {
            false
        }
    }

    pub fn palette(&self, mode: ThemeMode) -> &SemanticColors {
        match mode {
            ThemeMode::Light => &self.light,
            ThemeMode::Dark => &self.dark,
        }
    }

    pub fn palette_mut(&mut self, mode: ThemeMode) -> &mut SemanticColors {
        match mode {
            ThemeMode::Light => &mut self.light,
            ThemeMode::Dark => &mut self.dark,
        }
    }

    /// Validate all colour values in both modes.
    pub fn validate(&self) -> Result<(), TokenError> {
        self.light.validate()?;
        self.dark.validate()?;
        Ok(())
    }

    /// Resolve a semantic colour token or raw hex value for the active mode.
    pub fn resolve_color(&self, value: &str, mode: ThemeMode) -> Result<Color, TokenError> {
        let value = value.trim();
        if value.eq_ignore_ascii_case("transparent") {
            return Ok(Color::TRANSPARENT);
        }
        if value.starts_with('#') {
            return Color::parse_hex(value);
        }
        match self.palette(mode).get(value) {
            Some(hex) => Color::parse_hex(hex),
            None => Err(TokenError::UnknownColorToken(value.to_string())),
        }
    }

    /// Resolve a length-like value: `space.md`, `radius.lg`, `font.sm`, `12px`
    /// or a bare number. Returns pixels.
    pub fn resolve_len(&self, value: &str) -> Result<f32, TokenError> {
        let raw = value.trim();
        if raw.is_empty() {
            return Err(TokenError::InvalidLength(raw.to_string()));
        }
        if let Some(number) = raw.strip_suffix("px").or_else(|| raw.strip_suffix("PX")) {
            return number
                .trim()
                .parse::<f32>()
                .map_err(|_| TokenError::InvalidLength(raw.to_string()));
        }
        if let Ok(px) = raw.parse::<f32>() {
            return Ok(px);
        }
        if let Some((prefix, key)) = raw.split_once('.') {
            let map = match prefix {
                "space" => Some(&self.spacing),
                "radius" | "radii" => Some(&self.radius),
                "font" | "text" => Some(&self.typography.sizes),
                _ => None,
            };
            if let Some(map) = map {
                if let Some(found) = map.get(key) {
                    return Ok(*found);
                }
            }
        }
        Err(TokenError::UnknownToken(raw.to_string()))
    }

    /// Whether `value` is a recognised token/length.
    pub fn is_valid_len(&self, value: &str) -> bool {
        self.resolve_len(value).is_ok()
    }

    /// Whether `value` is a recognised colour token or raw colour.
    pub fn is_valid_color(&self, value: &str, mode: ThemeMode) -> bool {
        self.resolve_color(value, mode).is_ok()
    }

    /// True when the value references a semantic token (not raw hex/pixels).
    pub fn is_color_token(value: &str) -> bool {
        let v = value.trim();
        !v.starts_with('#') && !v.eq_ignore_ascii_case("transparent") && !v.is_empty()
    }

    pub fn is_len_token(value: &str) -> bool {
        let v = value.trim();
        if v.ends_with("px") || v.parse::<f32>().is_ok() {
            return false;
        }
        v.contains('.')
    }

    /// Apply an RFC 7386 merge patch to the tokens, returning the inverse patch
    /// that restores the previous state exactly.
    pub fn apply_patch(&mut self, patch: &Value) -> Result<Value, String> {
        if !patch.is_object() {
            return Err("token patch must be a JSON object".to_string());
        }
        let old_value = serde_json::to_value(&*self).map_err(|e| e.to_string())?;
        let new_value = json_merge_patch(&old_value, patch);
        let new_tokens: DesignTokens =
            serde_json::from_value(new_value).map_err(|e| format!("invalid design tokens: {e}"))?;
        new_tokens
            .validate()
            .map_err(|e| format!("invalid design tokens: {e}"))?;
        let inverse = crate::util::inverse_merge_patch(&old_value, patch);
        *self = new_tokens;
        Ok(inverse)
    }

    /// Compact textual summary handed to AI prompt builders.
    pub fn summary_text(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "Preset: {} | Active surfaces: bg.canvas={} bg.surface={} bg.elevated={} bg.muted={} bg.accent={}\n",
            self.preset,
            self.light.bg_canvas,
            self.light.bg_surface,
            self.light.bg_elevated,
            self.light.bg_muted,
            self.light.bg_accent,
        ));
        out.push_str(&format!(
            "Light palette: {}\nDark palette: {}\n",
            self.light
                .entries()
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join(" "),
            self.dark
                .entries()
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join(" ")
        ));
        out.push_str(&format!(
            "Spacing tokens: {}\nRadius tokens: {}\nFont sizes: {}\nFamilies: sans={} mono={}\n",
            fmt_scale(&self.spacing, "space"),
            fmt_scale(&self.radius, "radius"),
            fmt_scale(&self.typography.sizes, "font"),
            self.typography.sans_family,
            self.typography.mono_family,
        ));
        out
    }
}

fn fmt_scale(scale: &BTreeMap<String, f32>, prefix: &str) -> String {
    scale
        .iter()
        .map(|(k, v)| format!("{prefix}.{k}={v}px"))
        .collect::<Vec<_>>()
        .join(" ")
}

impl fmt::Display for ThemeMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

pub const PRESET_IDS: &[&str] = &[
    "neutral_mono",
    "shadcn_slate",
    "high_contrast_dev",
    "warm_editorial",
    "compact_windows_utility",
];

pub fn preset_label(id: &str) -> &'static str {
    match id {
        "neutral_mono" => "Monochrome",
        "shadcn_slate" => "Shadcn Slate",
        "high_contrast_dev" => "High-Contrast Dev",
        "warm_editorial" => "Warm Editorial",
        "compact_windows_utility" => "Compact Windows Utility",
        _ => "Custom",
    }
}

pub fn preset_description(id: &str) -> &'static str {
    match id {
        "neutral_mono" => "Warm charcoal and paper surfaces with an inverted ink accent, soft radii and crisp status colors.",
        "shadcn_slate" => "Neutral slate surfaces with a crisp ink accent — the classic shadcn look.",
        "high_contrast_dev" => "Maximum legibility, sharp corners and a vivid yellow focus accent for dark terminals.",
        "warm_editorial" => "Cream paper surfaces, burnt-orange accents and generous spacing.",
        "compact_windows_utility" => "Dense Windows 11 utility sizing with Fluent blue accents.",
        _ => "Custom token set.",
    }
}

fn semantic(entries: &[(&str, &str)]) -> SemanticColors {
    let mut colors = SemanticColors::zeroed();
    for (key, value) in entries {
        let _ = colors.set(key, *value);
    }
    colors
}

fn spacing(pairs: &[(&str, f32)]) -> BTreeMap<String, f32> {
    pairs.iter().map(|(k, v)| (k.to_string(), *v)).collect()
}

pub fn neutral_mono() -> DesignTokens {
    let light = semantic(&[
        ("bg.canvas", "#ffffff"),
        ("bg.surface", "#f9f9f9"),
        ("bg.elevated", "#ffffff"),
        ("bg.muted", "#f0f0f0"),
        ("bg.accent", "#e9e9e9"),
        ("fg.primary", "#0d0d0d"),
        ("fg.secondary", "#3d3d3d"),
        ("fg.muted", "#666666"),
        ("fg.on_accent", "#ffffff"),
        ("accent.default", "#0d0d0d"),
        ("accent.hover", "#2a2a2a"),
        ("accent.active", "#000000"),
        ("danger.default", "#cf222e"),
        ("danger.hover", "#a61b1b"),
        ("danger.fg", "#ffffff"),
        ("success.default", "#0f6e4d"),
        ("success.fg", "#ffffff"),
        ("warning.default", "#8a5a00"),
        ("warning.fg", "#ffffff"),
        ("info.default", "#1d4ed8"),
        ("info.fg", "#ffffff"),
        ("border.default", "#e5e5e5"),
        ("border.strong", "#d4d4d4"),
        ("ring.default", "#0d0d0d"),
        ("chart.1", "#2563eb"),
        ("chart.2", "#16a34a"),
        ("chart.3", "#d97706"),
        ("chart.4", "#dc2626"),
        ("chart.5", "#7c3aed"),
    ]);
    let dark = semantic(&[
        ("bg.canvas", "#212121"),
        ("bg.surface", "#171717"),
        ("bg.elevated", "#2f2f2f"),
        ("bg.muted", "#2a2a2a"),
        ("bg.accent", "#343434"),
        ("fg.primary", "#ececec"),
        ("fg.secondary", "#cccccc"),
        ("fg.muted", "#bababa"),
        ("fg.on_accent", "#141414"),
        ("accent.default", "#ececec"),
        ("accent.hover", "#ffffff"),
        ("accent.active", "#d4d4d4"),
        ("danger.default", "#fca5a5"),
        ("danger.hover", "#fecaca"),
        ("danger.fg", "#3b1111"),
        ("success.default", "#34d399"),
        ("success.fg", "#06281d"),
        ("warning.default", "#fbbf24"),
        ("warning.fg", "#3a2a00"),
        ("info.default", "#8fc7ff"),
        ("info.fg", "#0b2a45"),
        ("border.default", "#2e2e2e"),
        ("border.strong", "#454545"),
        ("ring.default", "#b4b4b4"),
        ("chart.1", "#60a5fa"),
        ("chart.2", "#34d399"),
        ("chart.3", "#fbbf24"),
        ("chart.4", "#f87171"),
        ("chart.5", "#a78bfa"),
    ]);
    DesignTokens {
        schema_version: 1,
        preset: "neutral_mono".into(),
        light,
        dark,
        spacing: spacing(&[
            ("xs", 4.0),
            ("sm", 8.0),
            ("md", 12.0),
            ("lg", 16.0),
            ("xl", 24.0),
            ("2xl", 32.0),
            ("3xl", 48.0),
        ]),
        radius: spacing(&[
            ("none", 0.0),
            ("sm", 6.0),
            ("md", 10.0),
            ("lg", 14.0),
            ("xl", 20.0),
            ("full", 9999.0),
        ]),
        typography: TypographyScale {
            sans_family: "Segoe UI".into(),
            mono_family: "Cascadia Mono".into(),
            sizes: spacing(&[
                ("xs", 11.0),
                ("sm", 12.0),
                ("md", 14.0),
                ("lg", 16.0),
                ("xl", 20.0),
                ("2xl", 26.0),
                ("3xl", 32.0),
            ]),
        },
    }
}

pub fn shadcn_slate() -> DesignTokens {
    let light = semantic(&[
        ("bg.canvas", "#f8fafc"),
        ("bg.surface", "#ffffff"),
        ("bg.elevated", "#ffffff"),
        ("bg.muted", "#f1f5f9"),
        ("bg.accent", "#f1f5f9"),
        ("fg.primary", "#0f172a"),
        ("fg.secondary", "#475569"),
        ("fg.muted", "#64748b"),
        ("fg.on_accent", "#ffffff"),
        ("accent.default", "#0f172a"),
        ("accent.hover", "#1e293b"),
        ("accent.active", "#020617"),
        ("danger.default", "#dc2626"),
        ("danger.hover", "#b91c1c"),
        ("danger.fg", "#ffffff"),
        ("success.default", "#16a34a"),
        ("success.fg", "#ffffff"),
        ("warning.default", "#d97706"),
        ("warning.fg", "#ffffff"),
        ("info.default", "#2563eb"),
        ("info.fg", "#ffffff"),
        ("border.default", "#e2e8f0"),
        ("border.strong", "#cbd5e1"),
        ("ring.default", "#0f172a"),
        ("chart.1", "#6366f1"),
        ("chart.2", "#06b6d4"),
        ("chart.3", "#22c55e"),
        ("chart.4", "#f59e0b"),
        ("chart.5", "#ef4444"),
    ]);
    let dark = semantic(&[
        ("bg.canvas", "#020617"),
        ("bg.surface", "#0f172a"),
        ("bg.elevated", "#1e293b"),
        ("bg.muted", "#1e293b"),
        ("bg.accent", "#1e293b"),
        ("fg.primary", "#f8fafc"),
        ("fg.secondary", "#cbd5e1"),
        ("fg.muted", "#94a3b8"),
        ("fg.on_accent", "#0f172a"),
        ("accent.default", "#e2e8f0"),
        ("accent.hover", "#f8fafc"),
        ("accent.active", "#cbd5e1"),
        ("danger.default", "#ef4444"),
        ("danger.hover", "#dc2626"),
        ("danger.fg", "#ffffff"),
        ("success.default", "#22c55e"),
        ("success.fg", "#052e16"),
        ("warning.default", "#f59e0b"),
        ("warning.fg", "#451a03"),
        ("info.default", "#60a5fa"),
        ("info.fg", "#082f49"),
        ("border.default", "#1e293b"),
        ("border.strong", "#334155"),
        ("ring.default", "#cbd5e1"),
        ("chart.1", "#818cf8"),
        ("chart.2", "#22d3ee"),
        ("chart.3", "#4ade80"),
        ("chart.4", "#fbbf24"),
        ("chart.5", "#f87171"),
    ]);
    DesignTokens {
        schema_version: 1,
        preset: "shadcn_slate".into(),
        light,
        dark,
        spacing: spacing(&[
            ("xs", 4.0),
            ("sm", 8.0),
            ("md", 12.0),
            ("lg", 16.0),
            ("xl", 24.0),
            ("2xl", 32.0),
            ("3xl", 48.0),
        ]),
        radius: spacing(&[
            ("none", 0.0),
            ("sm", 4.0),
            ("md", 8.0),
            ("lg", 12.0),
            ("xl", 16.0),
            ("full", 9999.0),
        ]),
        typography: TypographyScale {
            sans_family: "Segoe UI".into(),
            mono_family: "Cascadia Mono".into(),
            sizes: spacing(&[
                ("xs", 11.0),
                ("sm", 12.0),
                ("md", 14.0),
                ("lg", 16.0),
                ("xl", 20.0),
                ("2xl", 26.0),
                ("3xl", 32.0),
            ]),
        },
    }
}

pub fn high_contrast_dev() -> DesignTokens {
    let light = semantic(&[
        ("bg.canvas", "#ffffff"),
        ("bg.surface", "#ffffff"),
        ("bg.elevated", "#ffffff"),
        ("bg.muted", "#f4f4f5"),
        ("bg.accent", "#e0f2fe"),
        ("fg.primary", "#000000"),
        ("fg.secondary", "#1f2937"),
        ("fg.muted", "#374151"),
        ("fg.on_accent", "#ffffff"),
        ("accent.default", "#1d4ed8"),
        ("accent.hover", "#1e40af"),
        ("accent.active", "#1e3a8a"),
        ("danger.default", "#b91c1c"),
        ("danger.hover", "#991b1b"),
        ("danger.fg", "#ffffff"),
        ("success.default", "#15803d"),
        ("success.fg", "#ffffff"),
        ("warning.default", "#a16207"),
        ("warning.fg", "#ffffff"),
        ("info.default", "#1d4ed8"),
        ("info.fg", "#ffffff"),
        ("border.default", "#71717a"),
        ("border.strong", "#000000"),
        ("ring.default", "#1d4ed8"),
        ("chart.1", "#1d4ed8"),
        ("chart.2", "#0e7490"),
        ("chart.3", "#15803d"),
        ("chart.4", "#b45309"),
        ("chart.5", "#b91c1c"),
    ]);
    let dark = semantic(&[
        ("bg.canvas", "#000000"),
        ("bg.surface", "#0b0b0c"),
        ("bg.elevated", "#161618"),
        ("bg.muted", "#1f1f22"),
        ("bg.accent", "#27272a"),
        ("fg.primary", "#ffffff"),
        ("fg.secondary", "#f4f4f5"),
        ("fg.muted", "#d4d4d8"),
        ("fg.on_accent", "#000000"),
        ("accent.default", "#facc15"),
        ("accent.hover", "#fde047"),
        ("accent.active", "#eab308"),
        ("danger.default", "#f87171"),
        ("danger.hover", "#fca5a5"),
        ("danger.fg", "#000000"),
        ("success.default", "#4ade80"),
        ("success.fg", "#000000"),
        ("warning.default", "#fbbf24"),
        ("warning.fg", "#000000"),
        ("info.default", "#60a5fa"),
        ("info.fg", "#000000"),
        ("border.default", "#52525b"),
        ("border.strong", "#a1a1aa"),
        ("ring.default", "#facc15"),
        ("chart.1", "#facc15"),
        ("chart.2", "#38bdf8"),
        ("chart.3", "#4ade80"),
        ("chart.4", "#f472b6"),
        ("chart.5", "#fb923c"),
    ]);
    DesignTokens {
        schema_version: 1,
        preset: "high_contrast_dev".into(),
        light,
        dark,
        spacing: spacing(&[
            ("xs", 4.0),
            ("sm", 8.0),
            ("md", 12.0),
            ("lg", 16.0),
            ("xl", 24.0),
            ("2xl", 32.0),
            ("3xl", 48.0),
        ]),
        radius: spacing(&[
            ("none", 0.0),
            ("sm", 2.0),
            ("md", 4.0),
            ("lg", 6.0),
            ("xl", 8.0),
            ("full", 9999.0),
        ]),
        typography: TypographyScale {
            sans_family: "Segoe UI".into(),
            mono_family: "Consolas".into(),
            sizes: spacing(&[
                ("xs", 12.0),
                ("sm", 13.0),
                ("md", 15.0),
                ("lg", 17.0),
                ("xl", 22.0),
                ("2xl", 28.0),
                ("3xl", 36.0),
            ]),
        },
    }
}

pub fn warm_editorial() -> DesignTokens {
    let light = semantic(&[
        ("bg.canvas", "#faf7f2"),
        ("bg.surface", "#fffdf8"),
        ("bg.elevated", "#fffdf8"),
        ("bg.muted", "#f1eae0"),
        ("bg.accent", "#f3e8d7"),
        ("fg.primary", "#2b2118"),
        ("fg.secondary", "#5c4b3b"),
        ("fg.muted", "#7d6b59"),
        ("fg.on_accent", "#fffdf8"),
        ("accent.default", "#9a3412"),
        ("accent.hover", "#7c2d12"),
        ("accent.active", "#6b250e"),
        ("danger.default", "#b91c1c"),
        ("danger.hover", "#991b1b"),
        ("danger.fg", "#fffdf8"),
        ("success.default", "#4d7c0f"),
        ("success.fg", "#fffdf8"),
        ("warning.default", "#b45309"),
        ("warning.fg", "#fffdf8"),
        ("info.default", "#1d4ed8"),
        ("info.fg", "#fffdf8"),
        ("border.default", "#e4d8c8"),
        ("border.strong", "#cbb9a3"),
        ("ring.default", "#9a3412"),
        ("chart.1", "#c2410c"),
        ("chart.2", "#0f766e"),
        ("chart.3", "#a16207"),
        ("chart.4", "#7c3aed"),
        ("chart.5", "#be123c"),
    ]);
    let dark = semantic(&[
        ("bg.canvas", "#17120e"),
        ("bg.surface", "#211a15"),
        ("bg.elevated", "#2a211b"),
        ("bg.muted", "#2e241c"),
        ("bg.accent", "#3a2c21"),
        ("fg.primary", "#f5ede3"),
        ("fg.secondary", "#d9cbbd"),
        ("fg.muted", "#ac9b89"),
        ("fg.on_accent", "#1c1208"),
        ("accent.default", "#fb923c"),
        ("accent.hover", "#fdba74"),
        ("accent.active", "#f97316"),
        ("danger.default", "#f87171"),
        ("danger.hover", "#fca5a5"),
        ("danger.fg", "#1a0d0d"),
        ("success.default", "#a3e635"),
        ("success.fg", "#1a2e05"),
        ("warning.default", "#fbbf24"),
        ("warning.fg", "#451a03"),
        ("info.default", "#93c5fd"),
        ("info.fg", "#172554"),
        ("border.default", "#3a2e25"),
        ("border.strong", "#574636"),
        ("ring.default", "#fb923c"),
        ("chart.1", "#fb923c"),
        ("chart.2", "#2dd4bf"),
        ("chart.3", "#facc15"),
        ("chart.4", "#c084fc"),
        ("chart.5", "#fb7185"),
    ]);
    DesignTokens {
        schema_version: 1,
        preset: "warm_editorial".into(),
        light,
        dark,
        spacing: spacing(&[
            ("xs", 4.0),
            ("sm", 8.0),
            ("md", 12.0),
            ("lg", 20.0),
            ("xl", 28.0),
            ("2xl", 36.0),
            ("3xl", 56.0),
        ]),
        radius: spacing(&[
            ("none", 0.0),
            ("sm", 6.0),
            ("md", 10.0),
            ("lg", 16.0),
            ("xl", 22.0),
            ("full", 9999.0),
        ]),
        typography: TypographyScale {
            sans_family: "Georgia".into(),
            mono_family: "Cascadia Mono".into(),
            sizes: spacing(&[
                ("xs", 12.0),
                ("sm", 13.0),
                ("md", 15.0),
                ("lg", 18.0),
                ("xl", 22.0),
                ("2xl", 28.0),
                ("3xl", 38.0),
            ]),
        },
    }
}

pub fn compact_windows_utility() -> DesignTokens {
    let light = semantic(&[
        ("bg.canvas", "#f3f3f3"),
        ("bg.surface", "#ffffff"),
        ("bg.elevated", "#ffffff"),
        ("bg.muted", "#eaeaea"),
        ("bg.accent", "#e5f1fb"),
        ("fg.primary", "#1a1a1a"),
        ("fg.secondary", "#3d3d3d"),
        ("fg.muted", "#616161"),
        ("fg.on_accent", "#ffffff"),
        ("accent.default", "#005fb8"),
        ("accent.hover", "#1a6fc4"),
        ("accent.active", "#004c99"),
        ("danger.default", "#c42b1c"),
        ("danger.hover", "#a82216"),
        ("danger.fg", "#ffffff"),
        ("success.default", "#107c10"),
        ("success.fg", "#ffffff"),
        ("warning.default", "#9d5d00"),
        ("warning.fg", "#ffffff"),
        ("info.default", "#0067c0"),
        ("info.fg", "#ffffff"),
        ("border.default", "#d6d6d6"),
        ("border.strong", "#b0b0b0"),
        ("ring.default", "#005fb8"),
        ("chart.1", "#005fb8"),
        ("chart.2", "#0099bc"),
        ("chart.3", "#107c10"),
        ("chart.4", "#ca5010"),
        ("chart.5", "#8764b8"),
    ]);
    let dark = semantic(&[
        ("bg.canvas", "#202020"),
        ("bg.surface", "#2b2b2b"),
        ("bg.elevated", "#323232"),
        ("bg.muted", "#2f2f2f"),
        ("bg.accent", "#1f3548"),
        ("fg.primary", "#ffffff"),
        ("fg.secondary", "#e0e0e0"),
        ("fg.muted", "#a0a0a0"),
        ("fg.on_accent", "#00152a"),
        ("accent.default", "#4cc2ff"),
        ("accent.hover", "#76d3ff"),
        ("accent.active", "#37b3ef"),
        ("danger.default", "#ff6b6b"),
        ("danger.hover", "#ff8a8a"),
        ("danger.fg", "#2b0a0a"),
        ("success.default", "#6ccb5f"),
        ("success.fg", "#0b2b06"),
        ("warning.default", "#ffd54f"),
        ("warning.fg", "#3a2a00"),
        ("info.default", "#60a5fa"),
        ("info.fg", "#0a1c33"),
        ("border.default", "#3d3d3d"),
        ("border.strong", "#5a5a5a"),
        ("ring.default", "#4cc2ff"),
        ("chart.1", "#4cc2ff"),
        ("chart.2", "#44c8b0"),
        ("chart.3", "#6ccb5f"),
        ("chart.4", "#f5a623"),
        ("chart.5", "#c586c0"),
    ]);
    DesignTokens {
        schema_version: 1,
        preset: "compact_windows_utility".into(),
        light,
        dark,
        spacing: spacing(&[
            ("xs", 2.0),
            ("sm", 4.0),
            ("md", 8.0),
            ("lg", 12.0),
            ("xl", 16.0),
            ("2xl", 24.0),
            ("3xl", 32.0),
        ]),
        radius: spacing(&[
            ("none", 0.0),
            ("sm", 2.0),
            ("md", 4.0),
            ("lg", 6.0),
            ("xl", 8.0),
            ("full", 9999.0),
        ]),
        typography: TypographyScale {
            sans_family: "Segoe UI".into(),
            mono_family: "Cascadia Mono".into(),
            sizes: spacing(&[
                ("xs", 10.0),
                ("sm", 11.0),
                ("md", 12.0),
                ("lg", 14.0),
                ("xl", 17.0),
                ("2xl", 20.0),
                ("3xl", 24.0),
            ]),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_presets_are_valid_and_round_trip() {
        assert_eq!(PRESET_IDS.len(), 5);
        for id in PRESET_IDS {
            let tokens = DesignTokens::from_preset(id).expect("preset exists");
            assert_eq!(&tokens.preset, id);
            tokens.validate().unwrap();
            let json = serde_json::to_string_pretty(&tokens).unwrap();
            let back: DesignTokens = serde_json::from_str(&json).unwrap();
            assert_eq!(back, tokens);
            assert!(tokens.light.validate().is_ok());
            assert!(tokens.dark.validate().is_ok());
        }
        assert!(DesignTokens::from_preset("missing").is_none());
    }

    #[test]
    fn color_resolution_handles_tokens_hex_and_errors() {
        let tokens = shadcn_slate();
        assert_eq!(
            tokens.resolve_color("bg.surface", ThemeMode::Light).unwrap(),
            Color::new(255, 255, 255)
        );
        assert_eq!(
            tokens.resolve_color("bg.canvas", ThemeMode::Dark).unwrap(),
            Color::parse_hex("#020617").unwrap()
        );
        assert_eq!(
            tokens.resolve_color("#abc", ThemeMode::Light).unwrap(),
            Color::new(0xaa, 0xbb, 0xcc)
        );
        assert_eq!(
            tokens.resolve_color("transparent", ThemeMode::Light).unwrap(),
            Color::TRANSPARENT
        );
        assert!(matches!(
            tokens.resolve_color("bg.nope", ThemeMode::Light),
            Err(TokenError::UnknownColorToken(_))
        ));
        assert!(matches!(
            tokens.resolve_color("#12", ThemeMode::Light),
            Err(TokenError::InvalidColor(_))
        ));
    }

    #[test]
    fn length_resolution_supports_scales_and_pixels() {
        let tokens = shadcn_slate();
        assert_eq!(tokens.resolve_len("space.md").unwrap(), 12.0);
        assert_eq!(tokens.resolve_len("radius.lg").unwrap(), 12.0);
        assert_eq!(tokens.resolve_len("font.xl").unwrap(), 20.0);
        assert_eq!(tokens.resolve_len("18px").unwrap(), 18.0);
        assert_eq!(tokens.resolve_len("-8px").unwrap(), -8.0);
        assert_eq!(tokens.resolve_len("0").unwrap(), 0.0);
        assert!(matches!(
            tokens.resolve_len("space.huge"),
            Err(TokenError::UnknownToken(_))
        ));
        assert!(matches!(
            tokens.resolve_len("ten"),
            Err(TokenError::UnknownToken(_))
        ));
    }

    #[test]
    fn token_patch_round_trips_and_rejects_bad_colors() {
        let mut tokens = shadcn_slate();
        let before = tokens.clone();
        let inverse = tokens
            .apply_patch(&serde_json::json!({
                "light": { "bg.surface": "#fefce8", "fg.muted": "#334155" },
                "spacing": { "xl": 28.0 },
                "radius": { "md": 10.0 }
            }))
            .unwrap();
        assert_eq!(tokens.light.bg_surface, "#fefce8");
        assert_eq!(tokens.spacing["xl"], 28.0);
        tokens.apply_patch(&inverse).unwrap();
        assert_eq!(tokens, before);

        let err = tokens
            .apply_patch(&serde_json::json!({ "light": { "bg.surface": "not-a-color" } }))
            .unwrap_err();
        assert!(err.contains("invalid design tokens"));
        assert_eq!(tokens.light.bg_surface, "#ffffff");

        assert!(tokens
            .apply_patch(&serde_json::json!({ "bogus": true }))
            .is_err());
    }

    #[test]
    fn contrast_math_matches_wcag_basics() {
        assert_eq!(Color::contrast_ratio(Color::WHITE, Color::BLACK).round(), 21.0);
        assert_eq!(Color::contrast_ratio(Color::WHITE, Color::WHITE), 1.0);
        let tokens = shadcn_slate();
        let fg = tokens.resolve_color("fg.primary", ThemeMode::Light).unwrap();
        let bg = tokens.resolve_color("bg.surface", ThemeMode::Light).unwrap();
        assert!(Color::contrast_ratio(fg, bg) > 15.0);
    }

    #[test]
    fn token_summary_mentions_scales() {
        let summary = shadcn_slate().summary_text();
        assert!(summary.contains("bg.surface"));
        assert!(summary.contains("space.md=12px"));
        assert!(summary.contains("radius.md=8px"));
        assert!(summary.contains("font.md=14px"));
    }

    #[test]
    fn apply_preset_swaps_scales() {
        let mut tokens = shadcn_slate();
        assert!(tokens.apply_preset("compact_windows_utility"));
        assert_eq!(tokens.spacing["md"], 8.0);
        assert!(!tokens.apply_preset("nope"));
        assert_eq!(tokens.preset, "compact_windows_utility");
    }
}
