//! Direct Inspector: context-sensitive property editing wired straight into
//! `PatchOp` transactions (undo/redo) with zero AI calls.

use crate::state::{
    all_icon_names, icon_or_default, key_id, ColorTarget, ForgeApp, IconTarget, MultilineField,
    TextField, TokenPickerState, IconPickerState, COMMON_ICONS,
};
use crate::theme::{color_to_hsla, resolve_hsla, studio_input, studio_textarea, StudioTheme, STUDIO_MONO};
use forge_core::icons::is_known_icon;
use forge_core::patch::PatchOp;
use forge_core::registry::{spec, FieldControl, FieldDef};
use forge_core::util::to_snake_case;
use forge_core::{
    AlignItems, Color, ComponentDoc, DesignTokens, Dimension, Edges4, FlexDirection, FontFamily,
    JustifyContent, Node, NodeKind, OptionItem, Overflow, Props, ShadowLevel, StateBinding,
    StateOverride, StateVarType, TextAlign, ThemeMode, UiState,
};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::component::label::Label;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{h_flex, v_flex, Disableable as _, Icon, Sizable as _};
use gpui_kit::*;
use serde_json::{json, Map, Value as JsonValue};
use uuid::Uuid;

const EDIT_STATES: [UiState; 7] = [
    UiState::Default,
    UiState::Hover,
    UiState::Active,
    UiState::Disabled,
    UiState::Loading,
    UiState::Empty,
    UiState::Error,
];

pub(crate) fn obj1(key: &str, value: JsonValue) -> JsonValue {
    let mut map = Map::new();
    map.insert(key.to_string(), value);
    JsonValue::Object(map)
}

pub(crate) fn obj2(k1: &str, v1: JsonValue, k2: &str, v2: JsonValue) -> JsonValue {
    let mut map = Map::new();
    map.insert(k1.to_string(), v1);
    map.insert(k2.to_string(), v2);
    JsonValue::Object(map)
}

pub(crate) fn fmt_f32(value: f32) -> String {
    if !value.is_finite() {
        return "0".to_string();
    }
    if (value.fract()).abs() < 1e-4 {
        format!("{}", value.round() as i64)
    } else {
        let text = format!("{value:.3}");
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn json_value_text(value: &JsonValue) -> String {
    if let Some(s) = value.as_str() {
        s.to_string()
    } else if value.is_null() {
        String::new()
    } else if let Some(b) = value.as_bool() {
        b.to_string()
    } else if let Some(i) = value.as_i64() {
        i.to_string()
    } else if let Some(f) = value.as_f64() {
        fmt_f32(f as f32)
    } else {
        String::new()
    }
}

fn prop_uses_multiline(prop: &str) -> bool {
    matches!(
        prop,
        "options"
            | "sections"
            | "tree"
            | "items"
            | "rows"
            | "chart_values"
            | "chart_labels"
            | "prop_overrides"
    )
}

fn format_prop_editor(prop: &str, props: &Props) -> String {
    match prop {
        "options" => props
            .options
            .iter()
            .map(|option| {
                let label = if option.label.is_empty() {
                    option.value.clone()
                } else {
                    option.label.clone()
                };
                if option.value.is_empty() || option.value == label {
                    label
                } else {
                    format!("{label}={}", option.value)
                }
            })
            .collect::<Vec<_>>()
            .join("\n"),
        "sections" => serde_json::to_string_pretty(&props.sections).unwrap_or_default(),
        "tree" => serde_json::to_string_pretty(&props.tree).unwrap_or_default(),
        "items" => props.items.join("\n"),
        "rows" => serde_json::to_string_pretty(&props.rows).unwrap_or_default(),
        "chart_values" => props
            .chart_values
            .iter()
            .map(|v| fmt_f32(*v))
            .collect::<Vec<_>>()
            .join(", "),
        "chart_labels" => props.chart_labels.join("\n"),
        "prop_overrides" => props
            .prop_overrides
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn control_placeholder(prop: &str) -> &'static str {
    match prop {
        "options" => "One per line: Label  or  Label=value",
        "sections" => "JSON: [{\"title\":\"…\",\"content\":\"…\",\"open\":true}]",
        "tree" => "JSON: [{\"label\":\"src\",\"depth\":0,\"expanded\":true,\"selected\":false}]",
        "items" => "One item per line",
        "rows" => "JSON: [[\"Ada\",\"Active\"],[\"Grace\",\"Paused\"]]",
        "chart_values" => "Comma-separated numbers: 12, 34, 20",
        "chart_labels" => "One label per line",
        "prop_overrides" => "One per line: key=value",
        _ => "",
    }
}

fn align_str(value: AlignItems) -> &'static str {
    match value {
        AlignItems::Start => "start",
        AlignItems::Center => "center",
        AlignItems::End => "end",
        AlignItems::Stretch => "stretch",
    }
}

fn justify_str(value: JustifyContent) -> &'static str {
    match value {
        JustifyContent::Start => "start",
        JustifyContent::Center => "center",
        JustifyContent::End => "end",
        JustifyContent::Between => "between",
        JustifyContent::Around => "around",
        JustifyContent::Evenly => "evenly",
    }
}

#[allow(dead_code)]
fn direction_str(value: FlexDirection) -> &'static str {
    match value {
        FlexDirection::Row => "row",
        FlexDirection::Column => "column",
    }
}

#[allow(dead_code)]
fn overflow_str(value: Overflow) -> &'static str {
    match value {
        Overflow::Visible => "visible",
        Overflow::Hidden => "hidden",
        Overflow::Scroll => "scroll",
    }
}

fn shadow_str(value: ShadowLevel) -> &'static str {
    match value {
        ShadowLevel::None => "none",
        ShadowLevel::Sm => "sm",
        ShadowLevel::Md => "md",
        ShadowLevel::Lg => "lg",
    }
}

fn family_str(value: FontFamily) -> &'static str {
    match value {
        FontFamily::Inherit => "inherit",
        FontFamily::Sans => "sans",
        FontFamily::Mono => "mono",
    }
}

fn text_align_str(value: TextAlign) -> &'static str {
    match value {
        TextAlign::Left => "left",
        TextAlign::Center => "center",
        TextAlign::Right => "right",
    }
}

struct BindingPreset {
    prop: &'static str,
    variable: &'static str,
    var_type: StateVarType,
    initial: &'static str,
    label: &'static str,
}

fn binding_preset(kind: NodeKind) -> Option<BindingPreset> {
    match kind {
        NodeKind::Button | NodeKind::IconButton => Some(BindingPreset {
            prop: "loading",
            variable: "is_loading",
            var_type: StateVarType::Bool,
            initial: "false",
            label: "+ loading ← is_loading",
        }),
        NodeKind::Checkbox | NodeKind::Switch => Some(BindingPreset {
            prop: "checked",
            variable: "is_checked",
            var_type: StateVarType::Bool,
            initial: "false",
            label: "+ checked ← is_checked",
        }),
        NodeKind::Input | NodeKind::Textarea => Some(BindingPreset {
            prop: "value",
            variable: "text_value",
            var_type: StateVarType::String,
            initial: "",
            label: "+ value ← text_value",
        }),
        NodeKind::Progress => Some(BindingPreset {
            prop: "loading",
            variable: "is_loading",
            var_type: StateVarType::Bool,
            initial: "false",
            label: "+ loading ← is_loading",
        }),
        NodeKind::Select | NodeKind::Slider | NodeKind::RadioGroup => Some(BindingPreset {
            prop: "disabled",
            variable: "is_disabled",
            var_type: StateVarType::Bool,
            initial: "false",
            label: "+ disabled ← is_disabled",
        }),
        _ => None,
    }
}

fn event_presets(kind: NodeKind) -> &'static [&'static str] {
    match kind {
        NodeKind::Button
        | NodeKind::IconButton
        | NodeKind::Checkbox
        | NodeKind::Switch
        | NodeKind::RadioGroup
        | NodeKind::TabBar => &["on_click"],
        NodeKind::Input | NodeKind::Textarea | NodeKind::NumberInput | NodeKind::DatePicker => {
            &["on_change", "on_submit"]
        }
        NodeKind::Select | NodeKind::Slider => &["on_change"],
        NodeKind::Table => &["on_row_click"],
        _ => &[],
    }
}

fn sanitize_handler(node_name: &str, event: &str, existing: &[String]) -> String {
    let base = format!("{}_{}", to_snake_case(node_name), event);
    let mut candidate: String = base
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
        .collect();
    while candidate.starts_with(|c: char| c.is_ascii_digit()) || candidate.is_empty() {
        candidate.insert(0, 'h');
    }
    if existing.iter().any(|h| h == &candidate) {
        let mut suffix = 2usize;
        loop {
            let next = format!("{candidate}_{suffix}");
            if !existing.iter().any(|h| h == &next) {
                return next;
            }
            suffix += 1;
        }
    }
    candidate
}

fn field_row(label: &str, child: AnyElement, th: &StudioTheme) -> AnyElement {
    v_flex()
        .w_full()
        .gap(px(3.0))
        .child(
            div()
                .text_size(px(12.0))
                .text_color(th.fg_muted)
                .child(label.to_string()),
        )
        .child(child)
        .into_any_element()
}

pub(crate) fn chip_button<F>(
    key: usize,
    text: impl Into<SharedString>,
    selected: bool,
    enabled: bool,
    th: &StudioTheme,
    cx: &mut Context<ForgeApp>,
    on_click: F,
) -> AnyElement
where
    F: Fn(&mut ForgeApp, &mut Window, &mut Context<ForgeApp>) + 'static,
{
    let fg = if selected {
        th.fg_on_accent
    } else if enabled {
        th.fg_secondary
    } else {
        th.fg_muted
    };
    let mut chip = div()
        .id(("chip", key))
        .px(px(9.0))
        .py(px(4.0))
        .rounded(th.radius_sm)
        .bg(if selected {
            th.accent
        } else {
            StudioTheme::transparent()
        })
        .text_color(fg)
        .text_size(px(11.5))
        .font_weight(if selected {
            FontWeight(600.0)
        } else {
            FontWeight(450.0)
        })
        .child(text.into());
    if enabled {
        chip = chip
            .cursor_pointer()
            .hover(move |style| {
                if selected {
                    style.bg(th.accent_hover)
                } else {
                    style.bg(th.bg_muted).text_color(th.fg_primary)
                }
            })
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                on_click(this, window, cx);
                cx.notify();
            }));
    } else {
        chip = chip.opacity(0.45);
    }
    chip.into_any_element()
}

pub(crate) fn icon_chip_button<F>(
    key: usize,
    icon: IconName,
    selected: bool,
    enabled: bool,
    th: &StudioTheme,
    cx: &mut Context<ForgeApp>,
    on_click: F,
) -> AnyElement
where
    F: Fn(&mut ForgeApp, &mut Window, &mut Context<ForgeApp>) + 'static,
{
    let fg = if selected {
        th.fg_on_accent
    } else if enabled {
        th.fg_secondary
    } else {
        th.fg_muted
    };
    let mut chip = h_flex()
        .id(("icon_chip", key))
        .items_center()
        .justify_center()
        .size(px(26.0))
        .rounded(th.radius_sm)
        .bg(if selected {
            th.accent
        } else {
            StudioTheme::transparent()
        })
        .child(Icon::new(icon).size(px(14.0)).text_color(fg));
    if enabled {
        chip = chip
            .cursor_pointer()
            .hover(move |style| {
                if selected {
                    style.bg(th.accent_hover)
                } else {
                    style.bg(th.bg_muted)
                }
            })
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                on_click(this, window, cx);
                cx.notify();
            }));
    } else {
        chip = chip.opacity(0.45);
    }
    chip.into_any_element()
}

pub(crate) fn cta_button<F>(
    key: usize,
    icon: Option<IconName>,
    text: impl Into<SharedString>,
    enabled: bool,
    th: &StudioTheme,
    cx: &mut Context<ForgeApp>,
    on_click: F,
) -> AnyElement
where
    F: Fn(&mut ForgeApp, &mut Window, &mut Context<ForgeApp>) + 'static,
{
    let mut button = Button::new(("cta", key))
        .custom(
            ButtonCustomVariant::new(cx)
                .color(th.accent)
                .foreground(th.fg_on_accent)
                .hover_foreground(th.fg_on_accent)
                .hover(th.accent_hover)
                .active(th.accent_active),
        )
        .small()
        .rounded(th.radius_sm)
        .bg(th.accent)
        .text_color(th.fg_on_accent)
        .label(text.into());
    if let Some(icon) = icon {
        button = button.icon(icon);
    }
    if enabled {
        button = button.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            on_click(this, window, cx);
            cx.notify();
        }));
    } else {
        button = button.disabled(true);
    }
    button.into_any_element()
}

pub(crate) fn cta_icon_button<F>(
    key: usize,
    icon: IconName,
    enabled: bool,
    th: &StudioTheme,
    cx: &mut Context<ForgeApp>,
    on_click: F,
) -> AnyElement
where
    F: Fn(&mut ForgeApp, &mut Window, &mut Context<ForgeApp>) + 'static,
{
    let mut button = Button::new(("cta_icon", key))
        .custom(
            ButtonCustomVariant::new(cx)
                .color(th.accent)
                .foreground(th.fg_on_accent)
                .hover_foreground(th.fg_on_accent)
                .hover(th.accent_hover)
                .active(th.accent_active),
        )
        .icon(icon)
        .rounded(px(999.0))
        .bg(th.accent)
        .text_color(th.fg_on_accent);
    if enabled {
        button = button.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            on_click(this, window, cx);
            cx.notify();
        }));
    } else {
        button = button.disabled(true);
    }
    button.into_any_element()
}

fn rust_code_box(code: &str, th: &StudioTheme) -> AnyElement {
    let mono = STUDIO_MONO;
    let mut lines: Vec<AnyElement> = Vec::new();
    for line in code.lines() {
        let trimmed = line.trim_start();
        let color = if trimmed.starts_with("//") {
            th.fg_muted
        } else if trimmed.starts_with("#[") || trimmed.starts_with("#![") {
            th.accent
        } else if trimmed.starts_with("use ") || trimmed.starts_with("pub ") || trimmed.starts_with("impl ") || trimmed.starts_with("fn ") || trimmed.starts_with("let ") {
            th.fg_primary
        } else {
            th.fg_secondary
        };
        let indent_len = line.len() - trimmed.len();
        let display = if line.is_empty() {
            "\u{00A0}".to_string()
        } else {
            format!("{}{}", "\u{00A0}".repeat(indent_len), trimmed)
        };
        lines.push(
            div()
                .text_size(px(12.0))
                .font_family(mono)
                .text_color(color)
                .child(display)
                .into_any_element(),
        );
    }
    if lines.is_empty() {
        lines.push(
            div()
                .text_color(th.fg_muted)
                .text_size(px(11.0))
                .child("// Nothing generated for this node yet")
                .into_any_element(),
        );
    }
    div()
        .id("snippet_scroll")
        .w_full()
        .max_h(px(170.0))
        .overflow_y_scroll()
        .rounded(th.radius_sm)
        .bg(th.bg_muted)
        .border_1()
        .border_color(th.border)
        .p(px(8.0))
        .child(v_flex().w_full().gap(px(1.0)).children(lines))
        .into_any_element()
}

impl ForgeApp {
    // ---------------------------------------------------------------------
    // Text field plumbing
    // ---------------------------------------------------------------------

    pub(crate) fn text_field(
        &mut self,
        key: &str,
        value: &str,
        placeholder: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        if let Some(field) = self.inspector_inputs.get_mut(key) {
            if field.last_value != value {
                field.last_value = value.to_string();
                let entity = field.entity.clone();
                let value_owned = value.to_string();
                entity.update(cx, |state, cx| {
                    state.set_value(value_owned, window, cx);
                });
            }
            if let Some(field) = self.inspector_inputs.get(key) {
                return field.entity.clone();
            }
        }
        let entity = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(placeholder.to_string())
                .default_value(value.to_string())
        });
        let key_owned = key.to_string();
        let entity_for_sub = entity.clone();
        let sub = cx.subscribe_in(
            &entity,
            window,
            move |this: &mut ForgeApp, _entity, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    let text = entity_for_sub.read(cx).value().to_string();
                    this.on_text_field_changed(&key_owned, text, cx);
                }
            },
        );
        self.subscriptions.push(sub);
        self.inspector_inputs.insert(
            key.to_string(),
            TextField {
                entity: entity.clone(),
                last_value: value.to_string(),
            },
        );
        entity
    }

    pub(crate) fn multiline_field(
        &mut self,
        key: &str,
        value: &str,
        placeholder: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TextareaState> {
        if let Some(field) = self.inspector_multiline.get_mut(key) {
            if field.last_value != value {
                field.last_value = value.to_string();
                let entity = field.entity.clone();
                let value_owned = value.to_string();
                entity.update(cx, |state, cx| {
                    state.set_value(value_owned, window, cx);
                });
            }
            if let Some(field) = self.inspector_multiline.get(key) {
                return field.entity.clone();
            }
        }
        let entity = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder(placeholder.to_string())
                .default_value(value.to_string())
        });
        let key_owned = key.to_string();
        let entity_for_sub = entity.clone();
        let sub = cx.subscribe_in(
            &entity,
            window,
            move |this: &mut ForgeApp, _entity, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    let text = entity_for_sub.read(cx).value().to_string();
                    this.on_text_field_changed(&key_owned, text, cx);
                }
            },
        );
        self.subscriptions.push(sub);
        self.inspector_multiline.insert(
            key.to_string(),
            MultilineField {
                entity: entity.clone(),
                last_value: value.to_string(),
            },
        );
        entity
    }

    fn on_text_field_changed(&mut self, key: &str, value: String, cx: &mut Context<Self>) {
        if let Some(model) = self.model_value_for_key(key) {
            if model == value {
                return;
            }
        }
        self.apply_text_field_change(key, &value, cx);
        if let Some(model) = self.model_value_for_key(key) {
            if let Some(field) = self.inspector_inputs.get_mut(key) {
                field.last_value = model.clone();
            }
            if let Some(field) = self.inspector_multiline.get_mut(key) {
                field.last_value = model;
            }
        }
        cx.notify();
    }

    pub(crate) fn model_value_for_key(&self, key: &str) -> Option<String> {
        let doc = self.active_doc();
        let node_opt = self.selected_node();
        match key {
            "component.name" => return Some(doc.name.clone()),
            "node.name" => return node_opt.map(|n| n.name.clone()),
            "viewport.width" => return Some(fmt_f32(self.custom_size.0)),
            "viewport.height" => return Some(fmt_f32(self.custom_size.1)),
            "ai.model" => return Some(self.settings.ai.model.clone()),
            "ai.base_url" => return Some(self.settings.ai.base_url.clone()),
            "ai.max_tokens" => return Some(self.settings.ai.max_tokens.to_string()),
            "ai.temperature" => return Some(fmt_f32(self.settings.ai.temperature)),
            "token.sans_family" => return Some(self.project.tokens.typography.sans_family.clone()),
            "token.mono_family" => return Some(self.project.tokens.typography.mono_family.clone()),
            _ => {}
        }
        if let Some(rest) = key.strip_prefix("token.light.") {
            return self.project.tokens.light.get(rest).map(str::to_string);
        }
        if let Some(rest) = key.strip_prefix("token.dark.") {
            return self.project.tokens.dark.get(rest).map(str::to_string);
        }
        if let Some(rest) = key.strip_prefix("token.spacing.") {
            return self.project.tokens.spacing.get(rest).map(|v| fmt_f32(*v));
        }
        if let Some(rest) = key.strip_prefix("token.radius.") {
            return self.project.tokens.radius.get(rest).map(|v| fmt_f32(*v));
        }
        if let Some(rest) = key.strip_prefix("token.font.") {
            return self
                .project
                .tokens
                .typography
                .sizes
                .get(rest)
                .map(|v| fmt_f32(*v));
        }
        let node = node_opt?;
        match key {
            "layout.gap" => return Some(node.layout.gap.clone()),
            "layout.padding.all" => return Some(node.layout.padding.top.clone()),
            "layout.margin.all" => return Some(node.layout.margin.top.clone()),
            "layout.padding.top" => return Some(node.layout.padding.top.clone()),
            "layout.padding.right" => return Some(node.layout.padding.right.clone()),
            "layout.padding.bottom" => return Some(node.layout.padding.bottom.clone()),
            "layout.padding.left" => return Some(node.layout.padding.left.clone()),
            "layout.margin.top" => return Some(node.layout.margin.top.clone()),
            "layout.margin.right" => return Some(node.layout.margin.right.clone()),
            "layout.margin.bottom" => return Some(node.layout.margin.bottom.clone()),
            "layout.margin.left" => return Some(node.layout.margin.left.clone()),
            "layout.width_px" => {
                return Some(match node.layout.width {
                    Dimension::Fixed(v) => fmt_f32(v),
                    _ => String::new(),
                })
            }
            "layout.height_px" => {
                return Some(match node.layout.height {
                    Dimension::Fixed(v) => fmt_f32(v),
                    _ => String::new(),
                })
            }
            "layout.flex_grow" => return Some(fmt_f32(node.layout.flex_grow)),
            "layout.flex_shrink" => return Some(fmt_f32(node.layout.flex_shrink)),
            "layout.min_width" => {
                return Some(node.layout.min_width.clone().unwrap_or_default())
            }
            "layout.max_width" => {
                return Some(node.layout.max_width.clone().unwrap_or_default())
            }
            "layout.min_height" => {
                return Some(node.layout.min_height.clone().unwrap_or_default())
            }
            "layout.max_height" => {
                return Some(node.layout.max_height.clone().unwrap_or_default())
            }
            "style.border_width" => return Some(fmt_f32(node.style.border_width)),
            "style.opacity" => {
                return Some(
                    node.style
                        .opacity
                        .map(fmt_f32)
                        .unwrap_or_default(),
                )
            }
            "style.font_size" => {
                return Some(node.style.font_size.clone().unwrap_or_default())
            }
            "style.radius" => return Some(node.style.radius.clone().unwrap_or_default()),
            "style.font_weight" => {
                return Some(
                    node.style
                        .font_weight
                        .map(|w| w.to_string())
                        .unwrap_or_default(),
                )
            }
            "style.line_height" => {
                return Some(
                    node.style
                        .line_height
                        .map(fmt_f32)
                        .unwrap_or_default(),
                )
            }
            "override.text" => {
                return Some(
                    node.state_overrides
                        .get(&self.override_edit_state)
                        .and_then(|o| o.text_override.clone())
                        .unwrap_or_default(),
                )
            }
            "override.opacity" => {
                return Some(
                    node.state_overrides
                        .get(&self.override_edit_state)
                        .and_then(|o| o.opacity)
                        .map(fmt_f32)
                        .unwrap_or_default(),
                )
            }
            _ => {}
        }
        if let Some(prop) = key.strip_prefix("props.") {
            if prop == "columns" {
                return Some(node.props.columns.join(", "));
            }
            if prop_uses_multiline(prop) {
                return Some(format_prop_editor(prop, &node.props));
            }
            let json = serde_json::to_value(&node.props).ok()?;
            let value = json.get(prop)?;
            return Some(json_value_text(value));
        }
        None
    }

    fn edit_layout_value(&mut self, node_id: Uuid, patch: JsonValue, cx: &mut Context<Self>) {
        self.edit_active_soft(
            vec![PatchOp::UpdateLayout {
                node_id,
                layout: patch,
            }],
            "Edit layout",
            cx,
        );
    }

    fn edit_style_value(&mut self, node_id: Uuid, patch: JsonValue, cx: &mut Context<Self>) {
        self.edit_active_soft(
            vec![PatchOp::UpdateStyle {
                node_id,
                style: patch,
            }],
            "Edit style",
            cx,
        );
    }

    fn update_override_field(
        &mut self,
        node_id: Uuid,
        state: UiState,
        cx: &mut Context<Self>,
        mutate: impl FnOnce(&mut StateOverride),
    ) {
        let Some(node) = self.active_doc().find_node(node_id).cloned() else {
            return;
        };
        let current = node.state_overrides.get(&state).cloned();
        let mut next = current.clone().unwrap_or_default();
        mutate(&mut next);
        if next == StateOverride::default() {
            next = StateOverride::default();
        }
        let value = if next.is_empty() { None } else { Some(next) };
        if value == current {
            return;
        }
        self.edit_active_soft(
            vec![PatchOp::SetStateOverride {
                node_id,
                state,
                value,
            }],
            "Update state override",
            cx,
        );
    }

    fn apply_text_field_change(&mut self, key: &str, value: &str, cx: &mut Context<Self>) -> bool {
        let trimmed = value.trim();
        if key == "component.name" {
            if trimmed.is_empty() || trimmed == self.active_doc().name {
                return false;
            }
            self.edit_active_soft(
                vec![PatchOp::RenameComponent {
                    name: trimmed.to_string(),
                }],
                "Rename component",
                cx,
            );
            return true;
        }
        if let Some(rest) = key.strip_prefix("ai.") {
            match rest {
                "model" => self.settings.ai.model = trimmed.to_string(),
                "base_url" => self.settings.ai.base_url = trimmed.to_string(),
                "max_tokens" => match trimmed.parse::<u32>() {
                    Ok(v) => self.settings.ai.max_tokens = v.clamp(64, 32768),
                    Err(_) => return false,
                },
                "temperature" => match trimmed.parse::<f32>() {
                    Ok(v) => self.settings.ai.temperature = v.clamp(0.0, 2.0),
                    Err(_) => return false,
                },
                _ => return false,
            }
            self.settings.save();
            return true;
        }
        if let Some((mode, token_key)) = key
            .strip_prefix("token.light.")
            .map(|k| (ThemeMode::Light, k))
            .or_else(|| key.strip_prefix("token.dark.").map(|k| (ThemeMode::Dark, k)))
        {
            let hex = trimmed.to_string();
            if Color::parse_hex(&hex).is_err() {
                return false;
            }
            let mode_name = if mode == ThemeMode::Dark { "dark" } else { "light" };
            let mut root = Map::new();
            root.insert(mode_name.to_string(), obj1(token_key, json!(hex)));
            self.edit_active_soft(
                vec![PatchOp::UpdateToken {
                    patch: JsonValue::Object(root),
                }],
                "Edit color token",
                cx,
            );
            return true;
        }
        if let Some(rest) = key.strip_prefix("token.spacing.") {
            return match trimmed.parse::<f32>() {
                Ok(v) => {
                    self.edit_active_soft(
                        vec![PatchOp::UpdateToken {
                            patch: obj1("spacing", obj1(rest, json!(v.max(0.0)))),
                        }],
                        "Edit spacing token",
                        cx,
                    );
                    true
                }
                Err(_) => false,
            };
        }
        if let Some(rest) = key.strip_prefix("token.radius.") {
            return match trimmed.parse::<f32>() {
                Ok(v) => {
                    self.edit_active_soft(
                        vec![PatchOp::UpdateToken {
                            patch: obj1("radius", obj1(rest, json!(v.max(0.0)))),
                        }],
                        "Edit radius token",
                        cx,
                    );
                    true
                }
                Err(_) => false,
            };
        }
        if let Some(rest) = key.strip_prefix("token.font.") {
            return match trimmed.parse::<f32>() {
                Ok(v) if v > 0.0 => {
                    self.edit_active_soft(
                        vec![PatchOp::UpdateToken {
                            patch: obj1("typography", obj1("sizes", obj1(rest, json!(v)))),
                        }],
                        "Edit font token",
                        cx,
                    );
                    true
                }
                _ => false,
            };
        }
        if key == "token.sans_family" || key == "token.mono_family" {
            if trimmed.is_empty() {
                return false;
            }
            let field = if key == "token.sans_family" {
                "sans_family"
            } else {
                "mono_family"
            };
            self.edit_active_soft(
                vec![PatchOp::UpdateToken {
                    patch: obj1("typography", obj1(field, json!(trimmed))),
                }],
                "Edit font family",
                cx,
            );
            return true;
        }
        if key == "viewport.width" || key == "viewport.height" {
            if let Ok(v) = trimmed.parse::<f32>() {
                if key == "viewport.width" {
                    self.custom_size.0 = v.clamp(200.0, 2400.0);
                } else {
                    self.custom_size.1 = v.clamp(160.0, 1800.0);
                }
                self.viewport = crate::state::ViewportPreset::Custom;
                cx.notify();
                return true;
            }
            return false;
        }

        let Some(node) = self.selected_node().cloned() else {
            return false;
        };
        let node_id = node.id;
        if key == "node.name" {
            if trimmed.is_empty() || trimmed == node.name {
                return false;
            }
            self.edit_active_soft(
                vec![PatchOp::UpdateNodeMeta {
                    node_id,
                    name: Some(trimmed.to_string()),
                    visible: None,
                    locked: None,
                }],
                "Rename node",
                cx,
            );
            return true;
        }
        if let Some(prop) = key.strip_prefix("props.") {
            let control = spec(node.kind)
                .fields
                .iter()
                .find(|field| field.key == prop)
                .map(|field| field.control);
            let json_value = match (prop, control) {
                ("options", _) => {
                    let items: Vec<OptionItem> = value
                        .lines()
                        .map(str::trim)
                        .filter(|line| !line.is_empty())
                        .map(|line| match line.split_once('=') {
                            Some((label, val)) => OptionItem::new(label.trim(), val.trim()),
                            None => OptionItem::new(line, line),
                        })
                        .collect();
                    json!(items)
                }
                ("sections", _) => match serde_json::from_str::<Vec<forge_core::SectionItem>>(value) {
                    Ok(items) => json!(items),
                    Err(_) => return false,
                },
                ("tree", _) => match serde_json::from_str::<Vec<forge_core::TreeItem>>(value) {
                    Ok(items) => json!(items),
                    Err(_) => return false,
                },
                ("items", _) => {
                    let items: Vec<String> = value
                        .lines()
                        .map(str::trim)
                        .filter(|line| !line.is_empty())
                        .map(str::to_string)
                        .collect();
                    json!(items)
                }
                ("rows", _) => match serde_json::from_str::<Vec<Vec<String>>>(value) {
                    Ok(rows) => json!(rows),
                    Err(_) => return false,
                },
                ("chart_values", _) => {
                    let mut values: Vec<f32> = Vec::new();
                    for part in value.split(',') {
                        let part = part.trim();
                        if part.is_empty() {
                            continue;
                        }
                        match part.parse::<f32>() {
                            Ok(v) => values.push(v),
                            Err(_) => return false,
                        }
                    }
                    json!(values)
                }
                ("chart_labels", _) => {
                    let labels: Vec<String> = value
                        .lines()
                        .map(str::trim)
                        .filter(|line| !line.is_empty())
                        .map(str::to_string)
                        .collect();
                    json!(labels)
                }
                ("prop_overrides", _) => {
                    let mut map = std::collections::BTreeMap::new();
                    for line in value.lines() {
                        let line = line.trim();
                        if line.is_empty() {
                            continue;
                        }
                        if let Some((k, v)) = line.split_once('=') {
                            map.insert(k.trim().to_string(), v.trim().to_string());
                        }
                    }
                    json!(map)
                }
                (_, Some(FieldControl::TableColumns)) => {
                    let columns: Vec<String> = value
                        .split(',')
                        .map(str::trim)
                        .filter(|part| !part.is_empty())
                        .map(str::to_string)
                        .collect();
                    json!(columns)
                }
                (_, Some(FieldControl::Number { .. })) => {
                    if prop == "selected_index" {
                        match trimmed.parse::<usize>() {
                            Ok(v) => json!(v),
                            Err(_) => return false,
                        }
                    } else if prop == "heading_level" {
                        match trimmed.parse::<u8>() {
                            Ok(v) => json!(v.clamp(1, 4)),
                            Err(_) => return false,
                        }
                    } else {
                        match trimmed.parse::<f32>() {
                            Ok(v) => json!(v),
                            Err(_) => return false,
                        }
                    }
                }
                (_, Some(FieldControl::Text))
                | (_, Some(FieldControl::Multiline))
                | (_, None) => json!(value),
                (_, Some(_)) => return false,
            };
            self.edit_node_prop(node_id, prop, json_value, cx, true);
            return true;
        }
        match key {
            "layout.gap" => {
                self.edit_layout_value(node_id, obj1("gap", json!(trimmed)), cx);
                true
            }
            "layout.padding.all" => {
                let edges = Edges4 {
                    top: trimmed.to_string(),
                    right: trimmed.to_string(),
                    bottom: trimmed.to_string(),
                    left: trimmed.to_string(),
                };
                if let Ok(v) = serde_json::to_value(&edges) {
                    self.edit_layout_value(node_id, obj1("padding", v), cx);
                    true
                } else {
                    false
                }
            }
            "layout.margin.all" => {
                let edges = Edges4 {
                    top: trimmed.to_string(),
                    right: trimmed.to_string(),
                    bottom: trimmed.to_string(),
                    left: trimmed.to_string(),
                };
                if let Ok(v) = serde_json::to_value(&edges) {
                    self.edit_layout_value(node_id, obj1("margin", v), cx);
                    true
                } else {
                    false
                }
            }
            "layout.padding.top" | "layout.padding.right" | "layout.padding.bottom" | "layout.padding.left" => {
                let mut edges = node.layout.padding.clone();
                let mut all = false;
                match key.rsplit('.').next() {
                    Some("top") => edges.top = trimmed.to_string(),
                    Some("right") => edges.right = trimmed.to_string(),
                    Some("bottom") => edges.bottom = trimmed.to_string(),
                    Some("left") => edges.left = trimmed.to_string(),
                    _ => {}
                }
                if self.padding_linked {
                    edges = Edges4 {
                        top: trimmed.to_string(),
                        right: trimmed.to_string(),
                        bottom: trimmed.to_string(),
                        left: trimmed.to_string(),
                    };
                    all = true;
                }
                let _ = all;
                if let Ok(v) = serde_json::to_value(&edges) {
                    self.edit_layout_value(node_id, obj1("padding", v), cx);
                    true
                } else {
                    false
                }
            }
            "layout.margin.top" | "layout.margin.right" | "layout.margin.bottom" | "layout.margin.left" => {
                let mut edges = node.layout.margin.clone();
                match key.rsplit('.').next() {
                    Some("top") => edges.top = trimmed.to_string(),
                    Some("right") => edges.right = trimmed.to_string(),
                    Some("bottom") => edges.bottom = trimmed.to_string(),
                    Some("left") => edges.left = trimmed.to_string(),
                    _ => {}
                }
                if self.margin_linked {
                    edges = Edges4 {
                        top: trimmed.to_string(),
                        right: trimmed.to_string(),
                        bottom: trimmed.to_string(),
                        left: trimmed.to_string(),
                    };
                }
                if let Ok(v) = serde_json::to_value(&edges) {
                    self.edit_layout_value(node_id, obj1("margin", v), cx);
                    true
                } else {
                    false
                }
            }
            "layout.flex_grow" => match trimmed.parse::<f32>() {
                Ok(v) => {
                    self.edit_layout_value(node_id, obj1("flex_grow", json!(v.max(0.0))), cx);
                    true
                }
                Err(_) => false,
            },
            "layout.flex_shrink" => match trimmed.parse::<f32>() {
                Ok(v) => {
                    self.edit_layout_value(node_id, obj1("flex_shrink", json!(v.max(0.0))), cx);
                    true
                }
                Err(_) => false,
            },
            "layout.min_width" | "layout.max_width" | "layout.min_height" | "layout.max_height" => {
                let field = key.trim_start_matches("layout.");
                let value = if trimmed.is_empty() {
                    JsonValue::Null
                } else {
                    json!(trimmed)
                };
                self.edit_layout_value(node_id, obj1(field, value), cx);
                true
            }
            "layout.width_px" | "layout.height_px" => match trimmed.parse::<f32>() {
                Ok(v) if v > 0.0 => {
                    let field = if key == "layout.width_px" { "width" } else { "height" };
                    self.edit_layout_value(node_id, obj1(field, json!({ "fixed": v })), cx);
                    true
                }
                _ => false,
            },
            "style.border_width" => match trimmed.parse::<f32>() {
                Ok(v) => {
                    self.edit_style_value(node_id, obj1("border_width", json!(v.max(0.0))), cx);
                    true
                }
                Err(_) => false,
            },
            "style.opacity" => match trimmed.parse::<f32>() {
                Ok(v) => {
                    self.edit_style_value(node_id, obj1("opacity", json!(v.clamp(0.0, 1.0))), cx);
                    true
                }
                Err(_) => false,
            },
            "style.font_size" | "style.radius" => {
                let field = if key == "style.font_size" { "font_size" } else { "radius" };
                let value = if trimmed.is_empty() {
                    JsonValue::Null
                } else {
                    json!(trimmed)
                };
                self.edit_style_value(node_id, obj1(field, value), cx);
                true
            }
            "style.font_weight" => match trimmed.parse::<u16>() {
                Ok(v) => {
                    self.edit_style_value(node_id, obj1("font_weight", json!(v.clamp(100, 900))), cx);
                    true
                }
                Err(_) => false,
            },
            "style.line_height" => match trimmed.parse::<f32>() {
                Ok(v) if v > 0.0 => {
                    self.edit_style_value(node_id, obj1("line_height", json!(v)), cx);
                    true
                }
                _ => false,
            },
            "override.text" => {
                let state = self.override_edit_state;
                let text = value.to_string();
                self.update_override_field(node_id, state, cx, move |over| {
                    over.text_override = if text.trim().is_empty() { None } else { Some(text) };
                });
                true
            }
            "override.opacity" => match trimmed.parse::<f32>() {
                Ok(v) => {
                    let state = self.override_edit_state;
                    self.update_override_field(node_id, state, cx, move |over| {
                        over.opacity = Some(v.clamp(0.0, 1.0));
                    });
                    true
                }
                Err(_) => false,
            },
            _ => false,
        }
    }

    // ---------------------------------------------------------------------
    // Token & icon pickers
    // ---------------------------------------------------------------------

    pub(crate) fn open_color_picker(&mut self, target: ColorTarget, window: &mut Window, cx: &mut Context<Self>) {
        let raw_input = cx.new(|cx| InputState::new(window, cx).placeholder("#rrggbb or token name"));
        let entity_for_sub = raw_input.clone();
        let sub = cx.subscribe_in(
            &raw_input,
            window,
            move |this: &mut ForgeApp, _entity, event: &InputEvent, _window, cx| match event {
                InputEvent::Change => {
                    let text = entity_for_sub.read(cx).value().to_string();
                    if let Some(picker) = this.token_picker.as_mut() {
                        picker.raw = text;
                    }
                }
                InputEvent::PressEnter { .. } => {
                    let text = entity_for_sub.read(cx).value().trim().to_string();
                    if let Some(target) = this.token_picker.as_ref().map(|p| p.target) {
                        if !text.is_empty() {
                            this.apply_color_choice(target, Some(text), cx);
                        }
                    }
                }
                _ => {}
            },
        );
        self.token_picker = Some(TokenPickerState {
            target,
            raw_input,
            raw: String::new(),
            _subscription: sub,
        });
        cx.notify();
    }

    pub(crate) fn apply_color_choice(&mut self, target: ColorTarget, value: Option<String>, cx: &mut Context<Self>) {
        match target {
            ColorTarget::StyleBackground(node_id) => {
                let json_value = value.map(JsonValue::String).unwrap_or(JsonValue::Null);
                self.edit_style_value(node_id, obj1("background", json_value), cx);
            }
            ColorTarget::StyleForeground(node_id) => {
                let json_value = value.map(JsonValue::String).unwrap_or(JsonValue::Null);
                self.edit_style_value(node_id, obj1("foreground", json_value), cx);
            }
            ColorTarget::StyleBorder(node_id) => {
                let json_value = value.map(JsonValue::String).unwrap_or(JsonValue::Null);
                self.edit_style_value(node_id, obj1("border_color", json_value), cx);
            }
            ColorTarget::OverrideBackground(node_id, state) => {
                self.update_override_field(node_id, state, cx, move |over| over.background = value);
            }
            ColorTarget::OverrideForeground(node_id, state) => {
                self.update_override_field(node_id, state, cx, move |over| over.foreground = value);
            }
            ColorTarget::OverrideBorder(node_id, state) => {
                self.update_override_field(node_id, state, cx, move |over| over.border_color = value);
            }
        }
        self.token_picker = None;
        cx.notify();
    }

    pub(crate) fn open_icon_picker(&mut self, target: IconTarget, window: &mut Window, cx: &mut Context<Self>) {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search Lucide icons…"));
        let entity_for_sub = search.clone();
        let sub = cx.subscribe_in(
            &search,
            window,
            move |this: &mut ForgeApp, _entity, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    let text = entity_for_sub.read(cx).value().to_string();
                    if let Some(picker) = this.icon_picker.as_mut() {
                        picker.filter = text;
                    }
                    cx.notify();
                }
            },
        );
        search.update(cx, |state, cx| {
            state.focus(window, cx);
        });
        self.icon_picker = Some(IconPickerState {
            target,
            search,
            filter: String::new(),
            _subscription: sub,
        });
        cx.notify();
    }

    pub(crate) fn apply_icon_choice(&mut self, target: IconTarget, value: Option<String>, cx: &mut Context<Self>) {
        match target {
            IconTarget::NodeProp(node_id) => {
                let json_value = value.map(JsonValue::String).unwrap_or(JsonValue::Null);
                self.edit_node_prop(node_id, "icon", json_value, cx, true);
            }
            IconTarget::Override(node_id, state) => {
                self.update_override_field(node_id, state, cx, move |over| over.icon = value);
            }
        }
        self.icon_picker = None;
        cx.notify();
    }

    pub(crate) fn render_token_picker_overlay(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let picker = self.token_picker.as_ref()?;
        let th = self.theme();
        let tokens = self.project.tokens.clone();
        let mode = self.theme_mode;
        let target = picker.target;
        let raw_entity = picker.raw_input.clone();
        let raw_for_apply = picker.raw_input.clone();

        let mut rows: Vec<AnyElement> = Vec::new();
        for (key, value) in tokens.palette(mode).entries() {
            let swatch = Color::parse_hex(value)
                .map(color_to_hsla)
                .unwrap_or_else(|_| StudioTheme::transparent());
            let key_owned = key.to_string();
            let key_hash = key_id(key);
            rows.push(
                div()
                    .id(("tpick", key_hash))
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(10.0))
                    .py(px(6.0))
                    .rounded(th.radius_sm)
                    .cursor_pointer()
                    .hover(move |style| style.bg(th.bg_muted))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        this.apply_color_choice(target, Some(key_owned.clone()), cx);
                    }))
                    .child(
                        div()
                            .size(px(14.0))
                            .flex_none()
                            .rounded(px(4.0))
                            .bg(swatch)
                            .border_1()
                            .border_color(th.border_strong),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(12.0))
                            .text_color(th.fg_primary)
                            .child(key.to_string()),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(th.fg_muted)
                            .child(value.to_string()),
                    )
                    .into_any_element(),
            );
        }

        Some(
            v_flex()
                .absolute()
                .top(px(96.0))
                .right(px(352.0))
                .w(px(324.0))
                .gap(px(8.0))
                .p(px(12.0))
                .rounded(th.radius_lg)
                .bg(th.bg_elevated)
                .border_1()
                .border_color(th.border_strong)
                .shadow_lg()
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .child(
                            Label::new("Semantic color token")
                                .text_size(px(12.5))
                                .font_weight(FontWeight(600.0))
                                .text_color(th.fg_primary),
                        )
                        .child(icon_chip_button(
                            key_id("token_pick_close"),
                            IconName::X,
                            false,
                            true,
                            &th,
                            cx,
                            move |this, _w, cx| {
                                this.token_picker = None;
                                cx.notify();
                            },
                        )),
                )
                .child(
                    h_flex()
                        .gap(px(4.0))
                        .items_center()
                        .child(div().flex_1().child(studio_input(&raw_entity, &th)))
                        .child(chip_button(
                            key_id("raw_apply"),
                            "Apply",
                            false,
                            true,
                            &th,
                            cx,
                            move |this, _w, cx| {
                                let value = raw_for_apply.read(cx).value().trim().to_string();
                                if !value.is_empty() {
                                    this.apply_color_choice(target, Some(value), cx);
                                }
                            },
                        ))
                        .child(chip_button(
                            key_id("raw_clear"),
                            "Clear",
                            false,
                            true,
                            &th,
                            cx,
                            move |this, _w, cx| this.apply_color_choice(target, None, cx),
                        )),
                )
                .child(
                    Label::new("Or pick a token (updates live on the artboard)")
                        .text_size(px(11.5))
                        .text_color(th.fg_muted),
                )
                .child(
                    div()
                        .id("token_picker_scroll")
                        .w_full()
                        .max_h(px(300.0))
                        .overflow_y_scroll()
                        .child(v_flex().w_full().gap(px(1.0)).children(rows)),
                )
                .into_any_element(),
        )
    }

    pub(crate) fn render_icon_picker_overlay(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let picker = self.icon_picker.as_ref()?;
        let th = self.theme();
        let target = picker.target;
        let filter = picker.filter.trim().to_lowercase();
        let search_entity = picker.search.clone();
        let names: Vec<String> = if filter.is_empty() {
            COMMON_ICONS
                .iter()
                .filter(|name| is_known_icon(name))
                .map(|name| name.to_string())
                .collect()
        } else {
            let mut list: Vec<String> = all_icon_names()
                .into_iter()
                .filter(|name| name.to_lowercase().contains(&filter))
                .collect();
            list.truncate(96);
            list
        };
        let mut cells: Vec<AnyElement> = Vec::new();
        for (index, name) in names.iter().enumerate() {
            let icon = icon_or_default(Some(name));
            let name_owned = name.clone();
            let display: String = if name.chars().count() > 10 {
                format!("{}…", name.chars().take(9).collect::<String>())
            } else {
                name.clone()
            };
            cells.push(
                div()
                    .id(("iconpick", key_id(name) ^ index))
                    .w(px(68.0))
                    .h(px(60.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(3.0))
                    .rounded(th.radius_sm)
                    .cursor_pointer()
                    .hover(move |style| style.bg(th.bg_muted))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        this.apply_icon_choice(target, Some(name_owned.clone()), cx);
                    }))
                    .child(Icon::new(icon).size(px(20.0)).text_color(th.fg_primary))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(th.fg_muted)
                            .child(display),
                    )
                    .into_any_element(),
            );
        }
        if cells.is_empty() {
            cells.push(
                Label::new("No icons match that search")
                    .text_size(px(12.0))
                    .text_color(th.fg_muted)
                    .into_any_element(),
            );
        }
        Some(
            v_flex()
                .absolute()
                .top(px(96.0))
                .right(px(352.0))
                .w(px(384.0))
                .gap(px(8.0))
                .p(px(12.0))
                .rounded(th.radius_lg)
                .bg(th.bg_elevated)
                .border_1()
                .border_color(th.border_strong)
                .shadow_lg()
                .child(
                    h_flex()
                        .gap(px(4.0))
                        .items_center()
                        .child(div().flex_1().child(studio_input(&search_entity, &th)))
                        .child(chip_button(
                            key_id("icon_clear"),
                            "Clear",
                            false,
                            true,
                            &th,
                            cx,
                            move |this, _w, cx| this.apply_icon_choice(target, None, cx),
                        ))
                        .child(chip_button(
                            key_id("icon_close"),
                            "Close",
                            false,
                            true,
                            &th,
                            cx,
                            move |this, _w, cx| {
                                this.icon_picker = None;
                                cx.notify();
                            },
                        )),
                )
                .child(
                    Label::new(if filter.is_empty() {
                        "Common picks · type to search 1,800+ icons".to_string()
                    } else {
                        format!("{} matches (showing up to 96)", names.len())
                    })
                    .text_size(px(11.5))
                    .text_color(th.fg_muted),
                )
                .child(
                    div()
                        .id("icon_picker_scroll")
                        .w_full()
                        .max_h(px(320.0))
                        .overflow_y_scroll()
                        .child(h_flex().flex_wrap().gap(px(3.0)).children(cells)),
                )
                .into_any_element(),
        )
    }

    // ---------------------------------------------------------------------
    // Inspector rendering
    // ---------------------------------------------------------------------

    pub(crate) fn render_inspector(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme();
        let doc = self.active_doc().clone();
        let tokens = self.project.tokens.clone();
        let selected = self.selected.and_then(|id| doc.find_node(id).cloned());

        let header_badge = match &selected {
            Some(node) => format!("{} · {}", spec(node.kind).display_name, node.name),
            None => "No selection".to_string(),
        };

        let mut content: Vec<AnyElement> = Vec::new();
        content.push(self.render_component_section(&doc, &th, window, cx));
        if let Some(node) = selected.clone() {
            content.extend(self.render_node_sections(&node, &doc, &tokens, &th, window, cx));
        } else {
            content.push(
                v_flex()
                    .w_full()
                    .p(px(14.0))
                    .rounded(th.radius_md)
                    .bg(th.bg_muted)
                    .gap(px(6.0))
                    .child(
                        Label::new("Select a node")
                            .text_size(px(13.0))
                            .font_weight(FontWeight(600.0))
                            .text_color(th.fg_primary),
                    )
                    .child(
                        Label::new("Click any widget on the canvas to inspect and edit it directly. Shift+click selects its parent, Enter drills into children, Esc steps up.")
                            .text_size(px(12.0))
                            .text_color(th.fg_muted),
                    )
                    .into_any_element(),
            );
        }

        v_flex()
            .size_full()
            .min_h_0()
            .bg(th.bg_surface)
            .child(
                h_flex()
                    .w_full()
                    .px(px(12.0))
                    .py(px(10.0))
                    .items_center()
                    .justify_between()
                    .child(
                        Label::new("Inspector")
                            .text_size(px(13.0))
                            .font_weight(FontWeight(600.0))
                            .text_color(th.fg_primary),
                    )
                    .child(
                        Label::new(header_badge)
                            .text_size(px(11.0))
                            .text_color(th.fg_muted),
                    ),
            )
            .child(
                div()
                    .id("inspector_scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .child(
                        v_flex()
                            .w_full()
                            .p(px(12.0))
                            .gap(px(14.0))
                            .children(content),
                    ),
            )
            .into_any_element()
    }

    fn collapsible_section(
        &mut self,
        id: &'static str,
        title: String,
        th: &StudioTheme,
        cx: &mut Context<Self>,
        body: Vec<AnyElement>,
    ) -> AnyElement {
        let collapsed = self.collapsed_sections.contains(id);
        let header_hash = key_id(id);
        let mut section = v_flex()
            .w_full()
            .gap(px(8.0))
            .child(
                h_flex()
                    .id(("sechdr", header_hash))
                    .w_full()
                    .items_center()
                    .gap(px(6.0))
                    .py(px(3.0))
                    .cursor_pointer()
                    .hover(move |style| style.text_color(th.fg_primary))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        if !this.collapsed_sections.remove(id) {
                            this.collapsed_sections.insert(id);
                        }
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(FontWeight(600.0))
                            .text_color(th.fg_secondary)
                            .child(format!("{}  {}", if collapsed { "▸" } else { "▾" }, title)),
                    ),
            );
        if !collapsed {
            section = section.children(body);
        }
        section.into_any_element()
    }

    fn render_component_section(
        &mut self,
        doc: &ComponentDoc,
        th: &StudioTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name_entity = self.text_field("component.name", &doc.name, "Component name", window, cx);
        let mut body: Vec<AnyElement> = Vec::new();
        body.push(field_row(
            "Component name (Rust type)",
            div()
                .w_full()
                .child(studio_input(&name_entity, th))
                .into_any_element(),
            th,
        ));
        body.push(
            Label::new(format!(
                "{} nodes · id {} · schema v{}",
                doc.node_count(),
                &doc.id.to_string()[..8],
                doc.schema_version
            ))
            .text_size(px(11.5))
            .text_color(th.fg_muted)
            .into_any_element(),
        );
        if !doc.state_vars.is_empty() {
            body.push(
                Label::new("Component state variables")
                    .text_size(px(12.0))
                    .text_color(th.fg_muted)
                    .into_any_element(),
            );
            for var in &doc.state_vars {
                let var_name = var.name.clone();
                let remove_name = var.name.clone();
                body.push(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded(th.radius_sm)
                        .bg(th.bg_muted)
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(th.fg_secondary)
                                .child(format!(
                                    "{}: {} = {}",
                                    var.name,
                                    var.var_type.as_str(),
                                    if var.initial.is_empty() { "\"\"" } else { var.initial.as_str() }
                                )),
                        )
                        .child(chip_button(
                            key_id(&format!("rmvar_{var_name}")),
                            "×",
                            false,
                            true,
                            th,
                            cx,
                            move |this, _w, cx| {
                                this.edit_active(
                                    vec![PatchOp::RemoveStateVar {
                                        name: remove_name.clone(),
                                    }],
                                    "Remove state variable",
                                    cx,
                                );
                            },
                        ))
                        .into_any_element(),
                );
            }
        }
        let existing_names: Vec<String> = doc.state_vars.iter().map(|v| v.name.clone()).collect();
        body.push(
            h_flex()
                .gap(px(4.0))
                .child(chip_button(
                    key_id("add_state_var"),
                    "+ Add state variable",
                    false,
                    true,
                    th,
                    cx,
                    move |this, _w, cx| {
                        let doc = this.active_doc().clone();
                        let mut n = 1usize;
                        let name = loop {
                            let candidate = format!("state_var_{n}");
                            if !doc.state_vars.iter().any(|v| v.name == candidate) {
                                break candidate;
                            }
                            n += 1;
                        };
                        this.edit_active(
                            vec![PatchOp::AddStateVar {
                                name,
                                var_type: StateVarType::Bool,
                                initial: "false".to_string(),
                            }],
                            "Add state variable",
                            cx,
                        );
                    },
                ))
                .child(
                    Label::new(format!("{} declared", existing_names.len()))
                        .text_size(px(11.5))
                        .text_color(th.fg_muted),
                )
                .into_any_element(),
        );
        self.collapsible_section("component", "Component".to_string(), th, cx, body)
    }

    fn render_node_sections(
        &mut self,
        node: &Node,
        doc: &ComponentDoc,
        tokens: &DesignTokens,
        th: &StudioTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut sections: Vec<AnyElement> = Vec::new();

        // ---- Node header ---------------------------------------------------
        let name_entity = self.text_field("node.name", &node.name, "Node name", window, cx);
        let mut head_body: Vec<AnyElement> = vec![field_row(
            "Node name (used for Rust helpers / accessibility_id)",
            div()
                .w_full()
                .child(studio_input(&name_entity, th))
                .into_any_element(),
            th,
        )];
        let head = v_flex()
            .w_full()
            .gap(px(4.0))
            .child(
                h_flex()
                    .gap(px(6.0))
                    .items_center()
                    .child(
                        Label::new(format!("{}  ·  {}", spec(node.kind).display_name, node.kind.as_str()))
                            .text_size(px(12.0))
                            .font_weight(FontWeight(600.0))
                            .text_color(th.fg_primary),
                    )
                    .child(
                        Label::new(truncate_mid(&node.id.to_string(), 8))
                            .text_size(px(11.0))
                            .text_color(th.fg_muted),
                    ),
            )
            .children(head_body.drain(..))
            .into_any_element();
        sections.push(head);

        // ---- Props -----------------------------------------------------------
        let fields = spec(node.kind).fields;
        if !fields.is_empty() {
            let mut body: Vec<AnyElement> = Vec::new();
            for field in fields {
                body.push(self.render_prop_field(node, *field, th, window, cx));
            }
            sections.push(self.collapsible_section("props", "Component & Props".to_string(), th, cx, body));
        }

        // ---- Layout ----------------------------------------------------------
        let layout_body = self.render_layout_section(node, th, window, cx);
        sections.push(self.collapsible_section("layout", "Layout".to_string(), th, cx, layout_body));

        // ---- Appearance ------------------------------------------------------
        let appear_body = self.render_appearance_section(node, th, window, cx);
        sections.push(self.collapsible_section("appearance", "Appearance".to_string(), th, cx, appear_body));

        // ---- Typography ------------------------------------------------------
        let typo_body = self.render_typography_section(node, th, window, cx);
        sections.push(self.collapsible_section("typography", "Typography".to_string(), th, cx, typo_body));

        // ---- State & Events --------------------------------------------------
        let state_body = self.render_state_section(node, doc, th, window, cx);
        sections.push(self.collapsible_section("state", "State & Events".to_string(), th, cx, state_body));

        // ---- Rust snippet ----------------------------------------------------
        let snippet = forge_codegen::generate_node_snippet(
            doc,
            tokens,
            &self.project.components,
            node.id,
        )
        .unwrap_or_else(|| format!("// {} ({}) — no snippet available", node.name, node.kind));
        let snippet_body = vec![
            rust_code_box(&snippet, th),
            Label::new("Exact gpui-kit snippet generated for this node")
                .text_size(px(11.5))
                .text_color(th.fg_muted)
                .into_any_element(),
        ];
        sections.push(self.collapsible_section("rust", "Rust Preview Snippet".to_string(), th, cx, snippet_body));

        sections
    }

    fn render_prop_field(
        &mut self,
        node: &Node,
        field: FieldDef,
        th: &StudioTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let node_id = node.id;
        let key = field.key;
        match field.control {
            FieldControl::Text => {
                let text_key = format!("props.{key}");
                let value = self.model_value_for_key(&text_key).unwrap_or_default();
                let entity = self.text_field(&text_key, &value, "", window, cx);
                field_row(
                    field.label,
                    div()
                        .w_full()
                        .child(studio_input(&entity, th))
                        .into_any_element(),
                    th,
                )
            }
            FieldControl::Multiline => {
                let text_key = format!("props.{key}");
                let value = self.model_value_for_key(&text_key).unwrap_or_default();
                let entity = self.multiline_field(&text_key, &value, "Markdown supported", window, cx);
                field_row(
                    field.label,
                    div()
                        .w_full()
                        .child(studio_textarea(&entity, th))
                        .into_any_element(),
                    th,
                )
            }
            FieldControl::Number { .. } => {
                let text_key = format!("props.{key}");
                let value = self.model_value_for_key(&text_key).unwrap_or_default();
                let entity = self.text_field(&text_key, &value, "number", window, cx);
                field_row(
                    field.label,
                    div()
                        .w_full()
                        .child(studio_input(&entity, th))
                        .into_any_element(),
                    th,
                )
            }
            FieldControl::Bool => {
                let current = match key {
                    "disabled" => node.props.disabled,
                    "loading" => node.props.loading,
                    "checked" => node.props.checked,
                    "password" => node.props.password,
                    "clearable" => node.props.clearable,
                    "sortable" => node.props.sortable,
                    "multi_select" => node.props.multi_select,
                    "striped" => node.props.striped,
                    "open" => node.props.open,
                    _ => false,
                };
                let switch = Switch::new(("pbool", key_id(key)))
                    .checked(current)
                    .on_click(cx.listener(move |this, checked: &bool, _window, cx| {
                        this.edit_node_prop(node_id, key, json!(*checked), cx, true);
                    }));
                h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(th.fg_secondary)
                            .child(field.label),
                    )
                    .child(switch)
                    .into_any_element()
            }
            FieldControl::Select(options) => {
                let current = match key {
                    "variant" => node.props.variant.clone(),
                    "size" => node.props.size.as_str().to_string(),
                    "chart_kind" => node.props.chart_kind.clone(),
                    _ => String::new(),
                };
                let mut row = h_flex().flex_wrap().gap(px(3.0));
                for (index, option) in options.iter().enumerate() {
                    let selected = current == *option;
                    let option_owned = option.to_string();
                    row = row.child(chip_button(
                        key_id(&format!("sel_{key}_{index}")),
                        *option,
                        selected,
                        true,
                        th,
                        cx,
                        move |this, _w, cx| {
                            this.edit_node_prop(node_id, key, json!(option_owned), cx, true);
                        },
                    ));
                }
                field_row(field.label, row.into_any_element(), th)
            }
            FieldControl::IconPicker => {
                let current = node.props.icon.clone();
                let label_text = current.clone().unwrap_or_else(|| "Pick icon…".to_string());
                let icon_element = match &current {
                    Some(name) => Icon::new(icon_or_default(Some(name)))
                        .size(px(16.0))
                        .text_color(th.fg_primary)
                        .into_any_element(),
                    None => Icon::new(IconName::Square)
                        .size(px(16.0))
                        .text_color(th.fg_muted)
                        .into_any_element(),
                };
                let pill = div()
                    .id(("iconpill", key_id(&format!("iconpill_{node_id}"))))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .px(px(8.0))
                    .py(px(4.0))
                    .rounded(th.radius_sm)
                    .bg(th.bg_muted)
                    .hover(move |style| style.bg(th.bg_accent))
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.open_icon_picker(IconTarget::NodeProp(node_id), window, cx);
                    }))
                    .child(icon_element)
                    .child(
                        Label::new(label_text)
                            .text_size(px(11.0))
                            .text_color(th.fg_primary),
                    );
                let mut row = h_flex().gap(px(4.0)).items_center().child(pill);
                if current.is_some() {
                    row = row.child(chip_button(
                        key_id(&format!("iconclear_{node_id}")),
                        "×",
                        false,
                        true,
                        th,
                        cx,
                        move |this, _w, cx| {
                            this.apply_icon_choice(IconTarget::NodeProp(node_id), None, cx);
                        },
                    ));
                }
                field_row(field.label, row.into_any_element(), th)
            }
            FieldControl::TableColumns => {
                let text_key = "props.columns".to_string();
                let value = self.model_value_for_key(&text_key).unwrap_or_default();
                let entity = self.text_field(&text_key, &value, "Comma-separated column names", window, cx);
                field_row(
                    field.label,
                    div()
                        .w_full()
                        .child(studio_input(&entity, th))
                        .into_any_element(),
                    th,
                )
            }
            FieldControl::Options
            | FieldControl::Sections
            | FieldControl::TreeItems
            | FieldControl::StringList
            | FieldControl::TableRows
            | FieldControl::ChartValues
            | FieldControl::KeyValue => {
                let text_key = format!("props.{key}");
                let value = self.model_value_for_key(&text_key).unwrap_or_default();
                let entity = self.multiline_field(&text_key, &value, control_placeholder(key), window, cx);
                field_row(
                    field.label,
                    div()
                        .w_full()
                        .child(studio_textarea(&entity, th))
                        .into_any_element(),
                    th,
                )
            }
            FieldControl::ComponentTarget => {
                let current = node.props.target_id;
                let targets: Vec<(String, Uuid)> = self
                    .project
                    .components
                    .iter()
                    .filter(|component| component.id != self.active_doc().id)
                    .map(|component| (component.name.clone(), component.id))
                    .collect();
                let mut row = h_flex().flex_wrap().gap(px(3.0));
                row = row.child(chip_button(
                    key_id("target_none"),
                    "None",
                    current.is_none(),
                    true,
                    th,
                    cx,
                    move |this, _w, cx| {
                        this.edit_node_prop(node_id, "target_id", JsonValue::Null, cx, true);
                    },
                ));
                if targets.is_empty() {
                    row = row.child(
                        Label::new("Create another component to reference it here")
                            .text_size(px(11.5))
                            .text_color(th.fg_muted),
                    );
                }
                for (name, id) in targets {
                    let id_text = id.to_string();
                    let selected = current == Some(id);
                    row = row.child(chip_button(
                        key_id(&format!("target_{name}")),
                        name,
                        selected,
                        true,
                        th,
                        cx,
                        move |this, _w, cx| {
                            this.edit_node_prop(node_id, "target_id", json!(id_text), cx, true);
                        },
                    ));
                }
                field_row(field.label, row.into_any_element(), th)
            }
        }
    }

    fn color_pill_row(
        &mut self,
        label: &str,
        current: Option<&str>,
        target: ColorTarget,
        th: &StudioTheme,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tokens = self.project.tokens.clone();
        let mode = self.theme_mode;
        let swatch = match current {
            Some(value) => resolve_hsla(&tokens, mode, value, th.border_strong),
            None => StudioTheme::transparent(),
        };
        let pill_text = current.unwrap_or("none").to_string();
        let target_copy = target;
        let pill = div()
            .id(("colorpill", key_id(&format!("{label}_{pill_text}"))))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .px(px(8.0))
            .py(px(4.0))
            .rounded(th.radius_sm)
            .bg(th.bg_muted)
            .border_1()
            .border_color(th.border)
            .hover(move |style| style.bg(th.bg_accent))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.open_color_picker(target_copy, window, cx);
            }))
            .child(
                div()
                    .size(px(14.0))
                    .rounded(px(3.0))
                    .bg(swatch)
                    .border_1()
                    .border_color(th.border_strong),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(if current.is_some() {
                        th.fg_primary
                    } else {
                        th.fg_muted
                    })
                    .child(pill_text.clone()),
            );
        let mut row = h_flex().gap(px(4.0)).items_center().child(pill);
        if current.is_some() {
            row = row.child(chip_button(
                key_id(&format!("colorclear_{label}")),
                "×",
                false,
                true,
                th,
                cx,
                move |this, _w, cx| this.apply_color_choice(target, None, cx),
            ));
        }
        field_row(label, row.into_any_element(), th)
    }

    fn render_layout_section(
        &mut self,
        node: &Node,
        th: &StudioTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let node_id = node.id;
        let mut body: Vec<AnyElement> = Vec::new();
        let layout = &node.layout;

        // Direction chips
        let mut dir_row = h_flex().gap(px(3.0));
        for (label, value, dir) in [
            ("Row →", "row", FlexDirection::Row),
            ("Column ↓", "column", FlexDirection::Column),
        ] {
            let selected = layout.direction == dir;
            dir_row = dir_row.child(chip_button(
                key_id(&format!("dir_{value}")),
                label,
                selected,
                true,
                th,
                cx,
                move |this, _w, cx| {
                    this.edit_layout_value(node_id, obj1("direction", json!(value)), cx);
                },
            ));
        }
        body.push(field_row("Direction", dir_row.into_any_element(), th));

        // 3x3 align/justify visual picker
        let align_list = [AlignItems::Start, AlignItems::Center, AlignItems::End];
        let justify_list = [JustifyContent::Start, JustifyContent::Center, JustifyContent::End];
        let mut grid = v_flex().gap(px(2.0));
        for align in align_list {
            let mut row = h_flex().gap(px(2.0));
            for justify in justify_list {
                let selected = layout.align_items == align && layout.justify_content == justify;
                let mut cell = div()
                    .id(("pin", key_id(&format!("pin_{:?}_{:?}", align, justify))))
                    .size(px(22.0))
                    .flex()
                    .flex_row()
                    .border_1()
                    .border_color(if selected { th.accent } else { th.border })
                    .rounded(px(3.0))
                    .bg(if selected { th.bg_accent } else { th.bg_surface });
                cell = match align {
                    AlignItems::Start => cell.items_start(),
                    AlignItems::Center => cell.items_center(),
                    _ => cell.items_end(),
                };
                cell = match justify {
                    JustifyContent::Start => cell.justify_start(),
                    JustifyContent::Center => cell.justify_center(),
                    _ => cell.justify_end(),
                };
                let dot = div()
                    .size(px(5.0))
                    .rounded(px(1.5))
                    .bg(if selected { th.accent } else { th.fg_muted });
                let a = align;
                let j = justify;
                let cell = cell
                    .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        this.edit_layout_value(
                            node_id,
                            obj2(
                                "align_items",
                                json!(align_str(a)),
                                "justify_content",
                                json!(justify_str(j)),
                            ),
                            cx,
                        );
                    }))
                    .child(dot);
                row = row.child(cell);
            }
            grid = grid.child(row);
        }
        let mut pin_row = h_flex().gap(px(8.0)).items_start().child(grid);
        let mut extra = h_flex().flex_wrap().gap(px(3.0)).w(px(150.0));
        for justify in [
            JustifyContent::Between,
            JustifyContent::Around,
            JustifyContent::Evenly,
        ] {
            let selected = layout.justify_content == justify;
            let value = justify;
            extra = extra.child(chip_button(
                key_id(&format!("justify_{}", justify_str(justify))),
                justify_str(justify),
                selected,
                true,
                th,
                cx,
                move |this, _w, cx| {
                    this.edit_layout_value(
                        node_id,
                        obj1("justify_content", json!(justify_str(value))),
                        cx,
                    );
                },
            ));
        }
        let selected_stretch = layout.align_items == AlignItems::Stretch;
        extra = extra.child(chip_button(
            key_id("align_stretch"),
            "stretch",
            selected_stretch,
            true,
            th,
            cx,
            move |this, _w, cx| {
                let next = if selected_stretch {
                    AlignItems::Start
                } else {
                    AlignItems::Stretch
                };
                this.edit_layout_value(
                    node_id,
                    obj1("align_items", json!(align_str(next))),
                    cx,
                );
            },
        ));
        pin_row = pin_row.child(extra);
        body.push(field_row("Align / Justify (3×3)", pin_row.into_any_element(), th));

        // Gap field
        {
            let value = self.model_value_for_key("layout.gap").unwrap_or_default();
            let entity = self.text_field("layout.gap", &value, "space.md or 12px", window, cx);
            body.push(field_row(
                "Gap (spacing token or px)",
                div()
                    .w_full()
                    .child(studio_input(&entity, th))
                    .into_any_element(),
                th,
            ));
        }

        // Padding box model
        let linked_chip = chip_button(
            key_id("padding_link"),
            if self.padding_linked { "linked" } else { "unlinked" },
            self.padding_linked,
            true,
            th,
            cx,
            move |this, _w, cx| {
                this.padding_linked = !this.padding_linked;
                cx.notify();
            },
        );
        if self.padding_linked {
            let value = self.model_value_for_key("layout.padding.all").unwrap_or_default();
            let entity = self.text_field("layout.padding.all", &value, "space.lg", window, cx);
            body.push(field_row(
                "Padding (all edges)",
                h_flex()
                    .gap(px(4.0))
                    .items_center()
                    .child(div().flex_1().child(studio_input(&entity, th)))
                    .child(linked_chip)
                    .into_any_element(),
                th,
            ));
        } else {
            let mut row = h_flex().gap(px(4.0)).items_center();
            for edge in ["top", "right", "bottom", "left"] {
                let key = format!("layout.padding.{edge}");
                let value = self.model_value_for_key(&key).unwrap_or_default();
                let entity = self.text_field(&key, &value, edge, window, cx);
                row = row.child(
                    v_flex()
                        .flex_1()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(th.fg_muted)
                                .child(edge),
                        )
                        .child(studio_input(&entity, th)),
                );
            }
            body.push(field_row(
                "Padding (top / right / bottom / left)",
                h_flex()
                    .w_full()
                    .gap(px(4.0))
                    .items_end()
                    .child(row.flex_1())
                    .child(linked_chip)
                    .into_any_element(),
                th,
            ));
        }

        // Margin box model
        let margin_link_chip = chip_button(
            key_id("margin_link"),
            if self.margin_linked { "linked" } else { "unlinked" },
            self.margin_linked,
            true,
            th,
            cx,
            move |this, _w, cx| {
                this.margin_linked = !this.margin_linked;
                cx.notify();
            },
        );
        if self.margin_linked {
            let value = self.model_value_for_key("layout.margin.all").unwrap_or_default();
            let entity = self.text_field("layout.margin.all", &value, "0", window, cx);
            body.push(field_row(
                "Margin (all edges)",
                h_flex()
                    .gap(px(4.0))
                    .items_center()
                    .child(div().flex_1().child(studio_input(&entity, th)))
                    .child(margin_link_chip)
                    .into_any_element(),
                th,
            ));
        } else {
            let mut row = h_flex().gap(px(4.0)).items_end();
            for edge in ["top", "right", "bottom", "left"] {
                let key = format!("layout.margin.{edge}");
                let value = self.model_value_for_key(&key).unwrap_or_default();
                let entity = self.text_field(&key, &value, edge, window, cx);
                row = row.child(
                    v_flex()
                        .flex_1()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(th.fg_muted)
                                .child(edge),
                        )
                        .child(studio_input(&entity, th)),
                );
            }
            body.push(field_row(
                "Margin (top / right / bottom / left)",
                h_flex()
                    .w_full()
                    .gap(px(4.0))
                    .items_end()
                    .child(row.flex_1())
                    .child(margin_link_chip)
                    .into_any_element(),
                th,
            ));
        }

        // Sizing modes
        for (label, field, dim, fallback) in [
            ("Width", "width", &layout.width, 240.0_f32),
            ("Height", "height", &layout.height, 160.0_f32),
        ] {
            let mode = match dim {
                Dimension::Hug => "hug",
                Dimension::Fill => "fill",
                Dimension::Fixed(_) => "fixed",
            };
            let mut row = h_flex().gap(px(3.0)).items_center();
            for (text, value) in [("Hug", "hug"), ("Fill", "fill"), ("Fixed px", "fixed")] {
                let selected = mode == value;
                let current_dim = *dim;
                let dim_field: &'static str = if field == "width" { "width" } else { "height" };
                row = row.child(chip_button(
                    key_id(&format!("dim_{field}_{value}")),
                    text,
                    selected,
                    true,
                    th,
                    cx,
                    move |this, _w, cx| {
                        let json_value = match value {
                            "fill" => json!("fill"),
                            "hug" => json!("hug"),
                            _ => match current_dim {
                                Dimension::Fixed(v) => json!({ "fixed": v }),
                                _ => json!({ "fixed": fallback }),
                            },
                        };
                        this.edit_layout_value(node_id, obj1(dim_field, json_value), cx);
                    },
                ));
            }
            if mode == "fixed" {
                let px_key = format!("layout.{field}_px");
                let value = self.model_value_for_key(&px_key).unwrap_or_default();
                let entity = self.text_field(&px_key, &value, "px", window, cx);
                row = row.child(div().w(px(72.0)).child(studio_input(&entity, th)));
            }
            body.push(field_row(label, row.into_any_element(), th));
        }

        // Overflow, wrap
        let mut overflow_row = h_flex().gap(px(3.0)).items_center();
        for (value, text) in [("visible", "Visible"), ("hidden", "Hidden"), ("scroll", "Scroll")] {
            let selected = match layout.overflow {
                Overflow::Visible => value == "visible",
                Overflow::Hidden => value == "hidden",
                Overflow::Scroll => value == "scroll",
            };
            let value_str: &'static str = match value {
                "hidden" => "hidden",
                "scroll" => "scroll",
                _ => "visible",
            };
            overflow_row = overflow_row.child(chip_button(
                key_id(&format!("ovf_{value}")),
                text,
                selected,
                true,
                th,
                cx,
                move |this, _w, cx| {
                    this.edit_layout_value(node_id, obj1("overflow", json!(value_str)), cx);
                },
            ));
        }
        let wrap_selected = layout.wrap;
        overflow_row = overflow_row.child(chip_button(
            key_id("layout_wrap"),
            "Wrap",
            wrap_selected,
            true,
            th,
            cx,
            move |this, _w, cx| {
                this.edit_layout_value(node_id, obj1("wrap", json!(!wrap_selected)), cx);
            },
        ));
        body.push(field_row("Overflow / Wrap", overflow_row.into_any_element(), th));

        // Extra layout fields (collapsible sub-block)
        let extra_collapsed = self.collapsed_sections.contains("layout_extra");
        let extra_head = h_flex()
            .id(("subhdr", key_id("layout_extra")))
            .gap(px(4.0))
            .items_center()
            .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                if !this.collapsed_sections.remove("layout_extra") {
                    this.collapsed_sections.insert("layout_extra");
                }
                cx.notify();
            }))
            .child(
                Label::new(format!(
                    "{}  Constraints & flex",
                    if extra_collapsed { "▸" } else { "▾" }
                ))
                .text_size(px(12.0))
                .text_color(th.fg_muted),
            );
        body.push(extra_head.into_any_element());
        if !extra_collapsed {
            for (label, key, placeholder) in [
                ("Min width", "layout.min_width", "none"),
                ("Max width", "layout.max_width", "none"),
                ("Min height", "layout.min_height", "none"),
                ("Max height", "layout.max_height", "none"),
                ("Flex grow", "layout.flex_grow", "0"),
                ("Flex shrink", "layout.flex_shrink", "0"),
            ] {
                let value = self.model_value_for_key(key).unwrap_or_default();
                let entity = self.text_field(key, &value, placeholder, window, cx);
                body.push(field_row(
                    label,
                    div()
                        .w_full()
                        .child(studio_input(&entity, th))
                        .into_any_element(),
                    th,
                ));
            }
        }
        body
    }

    fn render_appearance_section(
        &mut self,
        node: &Node,
        th: &StudioTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let node_id = node.id;
        let mut body: Vec<AnyElement> = Vec::new();
        body.push(self.color_pill_row(
            "Fill",
            node.style.background.as_deref(),
            ColorTarget::StyleBackground(node_id),
            th,
            window,
            cx,
        ));
        body.push(self.color_pill_row(
            "Text color",
            node.style.foreground.as_deref(),
            ColorTarget::StyleForeground(node_id),
            th,
            window,
            cx,
        ));
        body.push(self.color_pill_row(
            "Border color",
            node.style.border_color.as_deref(),
            ColorTarget::StyleBorder(node_id),
            th,
            window,
            cx,
        ));
        for (label, key, placeholder) in [
            ("Border width (px)", "style.border_width", "0"),
            ("Corner radius (token or px)", "style.radius", "radius.md"),
            ("Opacity (0–1)", "style.opacity", "1"),
        ] {
            let value = self.model_value_for_key(key).unwrap_or_default();
            let entity = self.text_field(key, &value, placeholder, window, cx);
            body.push(field_row(
                label,
                div()
                    .w_full()
                    .child(studio_input(&entity, th))
                    .into_any_element(),
                th,
            ));
        }
        let mut shadow_row = h_flex().gap(px(3.0));
        for (text, level) in [
            ("none", ShadowLevel::None),
            ("sm", ShadowLevel::Sm),
            ("md", ShadowLevel::Md),
            ("lg", ShadowLevel::Lg),
        ] {
            let selected = node.style.shadow == level;
            shadow_row = shadow_row.child(chip_button(
                key_id(&format!("shadow_{}", shadow_str(level))),
                text,
                selected,
                true,
                th,
                cx,
                move |this, _w, cx| {
                    this.edit_style_value(node_id, obj1("shadow", json!(shadow_str(level))), cx);
                },
            ));
        }
        body.push(field_row("Shadow", shadow_row.into_any_element(), th));
        body
    }

    fn render_typography_section(
        &mut self,
        node: &Node,
        th: &StudioTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let node_id = node.id;
        let mut body: Vec<AnyElement> = Vec::new();
        let mut family_row = h_flex().gap(px(3.0));
        for (text, family) in [
            ("Inherit", FontFamily::Inherit),
            ("Sans", FontFamily::Sans),
            ("Mono", FontFamily::Mono),
        ] {
            let selected = node.style.font_family == family;
            family_row = family_row.child(chip_button(
                key_id(&format!("family_{}", family_str(family))),
                text,
                selected,
                true,
                th,
                cx,
                move |this, _w, cx| {
                    this.edit_style_value(node_id, obj1("font_family", json!(family_str(family))), cx);
                },
            ));
        }
        body.push(field_row("Font family", family_row.into_any_element(), th));

        for (label, key, placeholder) in [
            ("Font size (token or px)", "style.font_size", "font.md"),
            ("Font weight (100–900)", "style.font_weight", "400"),
            ("Line height (multiplier)", "style.line_height", "1.5"),
        ] {
            let value = self.model_value_for_key(key).unwrap_or_default();
            let entity = self.text_field(key, &value, placeholder, window, cx);
            body.push(field_row(
                label,
                div()
                    .w_full()
                    .child(studio_input(&entity, th))
                    .into_any_element(),
                th,
            ));
        }

        let mut align_row = h_flex().gap(px(3.0));
        let align_options: [Option<TextAlign>; 4] = [
            None,
            Some(TextAlign::Left),
            Some(TextAlign::Center),
            Some(TextAlign::Right),
        ];
        for option in align_options {
            let selected = node.style.text_align == option;
            let text = match option {
                None => "Default",
                Some(TextAlign::Left) => "Left",
                Some(TextAlign::Center) => "Center",
                Some(TextAlign::Right) => "Right",
            };
            align_row = align_row.child(chip_button(
                key_id(&format!("align_{text}")),
                text,
                selected,
                true,
                th,
                cx,
                move |this, _w, cx| {
                    let json_value = match option {
                        None => JsonValue::Null,
                        Some(value) => json!(text_align_str(value)),
                    };
                    this.edit_style_value(node_id, obj1("text_align", json_value), cx);
                },
            ));
        }
        let truncate = node.style.truncate;
        align_row = align_row.child(chip_button(
            key_id("style_truncate"),
            "Truncate",
            truncate,
            true,
            th,
            cx,
            move |this, _w, cx| {
                this.edit_style_value(node_id, obj1("truncate", json!(!truncate)), cx);
            },
        ));
        body.push(field_row("Alignment / Overflow", align_row.into_any_element(), th));
        body
    }

    fn render_state_section(
        &mut self,
        node: &Node,
        doc: &ComponentDoc,
        th: &StudioTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let node_id = node.id;
        let mut body: Vec<AnyElement> = Vec::new();

        // State simulator / overrides editor
        let mut state_row = h_flex().flex_wrap().gap(px(3.0));
        for state in EDIT_STATES {
            let selected = self.override_edit_state == state;
            let has_override = node.state_overrides.contains_key(&state);
            let label = format!(
                "{}{}",
                crate::canvas::state_label(state),
                if has_override { " ●" } else { "" }
            );
            state_row = state_row.child(chip_button(
                key_id(&format!("ovstate_{}", state.as_str())),
                label,
                selected,
                true,
                th,
                cx,
                move |this, _w, cx| {
                    this.override_edit_state = state;
                    cx.notify();
                },
            ));
        }
        body.push(field_row("Interaction state", state_row.into_any_element(), th));

        let edit_state = self.override_edit_state;
        let current_override = node.state_overrides.get(&edit_state).cloned();
        if let Some(over) = &current_override {
            body.push(
                Label::new(format!("Override present for {}", crate::canvas::state_label(edit_state)))
                    .text_size(px(11.5))
                    .text_color(th.accent)
                    .into_any_element(),
            );
            body.push(self.color_pill_row(
                "State fill",
                over.background.as_deref(),
                ColorTarget::OverrideBackground(node_id, edit_state),
                th,
                window,
                cx,
            ));
            body.push(self.color_pill_row(
                "State text color",
                over.foreground.as_deref(),
                ColorTarget::OverrideForeground(node_id, edit_state),
                th,
                window,
                cx,
            ));
            body.push(self.color_pill_row(
                "State border color",
                over.border_color.as_deref(),
                ColorTarget::OverrideBorder(node_id, edit_state),
                th,
                window,
                cx,
            ));
        } else {
            body.push(
                Label::new("No override yet — setting any field below creates one.")
                    .text_size(px(11.5))
                    .text_color(th.fg_muted)
                    .into_any_element(),
            );
        }
        for (label, key, placeholder) in [
            ("Text shown in this state", "override.text", "e.g. Saving…"),
            ("Opacity in this state (0–1)", "override.opacity", "0.5"),
        ] {
            let value = self.model_value_for_key(key).unwrap_or_default();
            let entity = self.text_field(key, &value, placeholder, window, cx);
            body.push(field_row(
                label,
                div()
                    .w_full()
                    .child(studio_input(&entity, th))
                    .into_any_element(),
                th,
            ));
        }
        // Override icon pill
        {
            let current_icon = current_override.as_ref().and_then(|o| o.icon.clone());
            let pill_text = current_icon.clone().unwrap_or_else(|| "inherit".to_string());
            let icon_el = match &current_icon {
                Some(name) => Icon::new(icon_or_default(Some(name)))
                    .size(px(15.0))
                    .text_color(th.fg_primary)
                    .into_any_element(),
                None => Icon::new(IconName::Square)
                    .size(px(15.0))
                    .text_color(th.fg_muted)
                    .into_any_element(),
            };
            let pill_id = key_id(&format!("ovicon_{node_id}_{}", edit_state.as_str()));
            let mut row = h_flex().gap(px(4.0)).items_center().child(
                div()
                    .id(("oviconpill", pill_id))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .px(px(8.0))
                    .py(px(4.0))
                    .rounded(th.radius_sm)
                    .bg(th.bg_muted)
                    .border_1()
                    .border_color(th.border)
                    .hover(move |style| style.bg(th.bg_accent))
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.open_icon_picker(IconTarget::Override(node_id, edit_state), window, cx);
                    }))
                    .child(icon_el)
                    .child(
                        Label::new(pill_text)
                            .text_size(px(11.0))
                            .text_color(th.fg_primary),
                    ),
            );
            let hidden_flag = current_override.as_ref().and_then(|o| o.visible) == Some(false);
            row = row.child(chip_button(
                key_id(&format!("ovhide_{node_id}")),
                "Hidden",
                hidden_flag,
                true,
                th,
                cx,
                move |this, _w, cx| {
                    this.update_override_field(node_id, edit_state, cx, move |over| {
                        over.visible = if hidden_flag { None } else { Some(false) };
                    });
                },
            ));
            let disabled_flag = current_override.as_ref().and_then(|o| o.disabled) == Some(true);
            row = row.child(chip_button(
                key_id(&format!("ovdisable_{node_id}")),
                "Disabled",
                disabled_flag,
                true,
                th,
                cx,
                move |this, _w, cx| {
                    this.update_override_field(node_id, edit_state, cx, move |over| {
                        over.disabled = if disabled_flag { None } else { Some(true) };
                    });
                },
            ));
            if current_override.is_some() {
                row = row.child(chip_button(
                    key_id(&format!("ovclear_{node_id}")),
                    "Clear override",
                    false,
                    true,
                    th,
                    cx,
                    move |this, _w, cx| {
                        this.edit_active_soft(
                            vec![PatchOp::SetStateOverride {
                                node_id,
                                state: edit_state,
                                value: None,
                            }],
                            "Clear state override",
                            cx,
                        );
                    },
                ));
            }
            body.push(field_row("State icon / flags", row.into_any_element(), th));
        }

        body.push(
            div()
                .w_full()
                .h(px(1.0))
                .bg(th.border)
                .into_any_element(),
        );

        // State bindings
        body.push(
            Label::new("State bindings (wire props to named state variables)")
                .text_size(px(12.0))
                .font_weight(FontWeight(600.0))
                .text_color(th.fg_secondary)
                .into_any_element(),
        );
        if node.state_bindings.is_empty() {
            body.push(
                Label::new("No bindings on this node yet.")
                    .text_size(px(11.5))
                    .text_color(th.fg_muted)
                    .into_any_element(),
            );
        }
        for (index, binding) in node.state_bindings.iter().enumerate() {
            let mut next = node.state_bindings.clone();
            next.remove(index);
            let summary = format!(
                "{} ← {} : {}",
                binding.prop,
                binding.variable,
                binding.var_type.as_str()
            );
            body.push(
                h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded(th.radius_sm)
                    .bg(th.bg_muted)
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(th.fg_secondary)
                            .child(summary),
                    )
                    .child(chip_button(
                        key_id(&format!("rmbind_{node_id}_{index}")),
                        "×",
                        false,
                        true,
                        th,
                        cx,
                        move |this, _w, cx| {
                            this.edit_active(
                                vec![PatchOp::SetStateBindings {
                                    node_id,
                                    bindings: next.clone(),
                                }],
                                "Remove state binding",
                                cx,
                            );
                        },
                    ))
                    .into_any_element(),
            );
        }
        if let Some(preset) = binding_preset(node.kind) {
            let exists = node.state_bindings.iter().any(|b| b.prop == preset.prop);
            if !exists {
                let has_var = doc.state_vars.iter().any(|v| v.name == preset.variable);
                let base_bindings = node.state_bindings.clone();
                body.push(
                    h_flex()
                        .gap(px(4.0))
                        .child(chip_button(
                            key_id(&format!("addbind_{node_id}_{}", preset.prop)),
                            preset.label,
                            false,
                            true,
                            th,
                            cx,
                            move |this, _w, cx| {
                                let mut ops: Vec<PatchOp> = Vec::new();
                                if !has_var {
                                    ops.push(PatchOp::AddStateVar {
                                        name: preset.variable.to_string(),
                                        var_type: preset.var_type,
                                        initial: preset.initial.to_string(),
                                    });
                                }
                                let mut bindings = base_bindings.clone();
                                bindings.push(StateBinding {
                                    prop: preset.prop.to_string(),
                                    variable: preset.variable.to_string(),
                                    var_type: preset.var_type,
                                    initial: preset.initial.to_string(),
                                });
                                ops.push(PatchOp::SetStateBindings { node_id, bindings });
                                this.edit_active(ops, "Add state binding", cx);
                            },
                        ))
                        .into_any_element(),
                );
            }
        }

        body.push(
            div()
                .w_full()
                .h(px(1.0))
                .bg(th.border)
                .into_any_element(),
        );

        // Events
        body.push(
            Label::new("Events (handler stubs wired into exported Rust)")
                .text_size(px(12.0))
                .font_weight(FontWeight(600.0))
                .text_color(th.fg_secondary)
                .into_any_element(),
        );
        if node.events.is_empty() {
            body.push(
                Label::new("No event handlers yet.")
                    .text_size(px(11.5))
                    .text_color(th.fg_muted)
                    .into_any_element(),
            );
        }
        for (index, event) in node.events.iter().enumerate() {
            let mut next = node.events.clone();
            next.remove(index);
            body.push(
                h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded(th.radius_sm)
                    .bg(th.bg_muted)
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(th.fg_secondary)
                            .child(format!("{} → {}()", event.event, event.handler)),
                    )
                    .child(chip_button(
                        key_id(&format!("rmevent_{node_id}_{index}")),
                        "×",
                        false,
                        true,
                        th,
                        cx,
                        move |this, _w, cx| {
                            this.edit_active(
                                vec![PatchOp::SetEvents {
                                    node_id,
                                    events: next.clone(),
                                }],
                                "Remove event handler",
                                cx,
                            );
                        },
                    ))
                    .into_any_element(),
            );
        }
        let existing_handlers: Vec<String> = node.events.iter().map(|e| e.handler.clone()).collect();
        let mut add_row = h_flex().flex_wrap().gap(px(3.0));
        for event in event_presets(node.kind) {
            if node.events.iter().any(|binding| binding.event == *event) {
                continue;
            }
            let handler = sanitize_handler(&node.name, event, &existing_handlers);
            let base_events = node.events.clone();
            let event_static: &'static str = match *event {
                "on_click" => "on_click",
                "on_change" => "on_change",
                "on_submit" => "on_submit",
                "on_row_click" => "on_row_click",
                _ => "on_click",
            };
            add_row = add_row.child(chip_button(
                key_id(&format!("addevent_{node_id}_{event}")),
                format!("+ {event}"),
                false,
                true,
                th,
                cx,
                move |this, _w, cx| {
                    let mut events = base_events.clone();
                    events.push(forge_core::EventBinding {
                        event: event_static.to_string(),
                        handler: handler.clone(),
                    });
                    this.edit_active(
                        vec![PatchOp::SetEvents { node_id, events }],
                        "Add event handler",
                        cx,
                    );
                },
            ));
        }
        if event_presets(node.kind).is_empty() {
            add_row = add_row.child(
                Label::new("This widget has no preset events")
                    .text_size(px(11.5))
                    .text_color(th.fg_muted),
            );
        }
        body.push(add_row.into_any_element());
        body
    }
}

fn truncate_mid(text: &str, take: usize) -> String {
    if text.len() <= take {
        text.to_string()
    } else {
        format!("{}…", &text[..take])
    }
}
