//! Zero-compile live renderer: walks a `ComponentDoc` AST and materializes real
//! `gpui-kit` widgets with token-resolved layout, style, simulation states,
//! interactive behavior and design-mode hit-test overlays.

use crate::state::{
    icon_or_default, short_node_hash, ForgeApp, InsertDrag, InteractiveWidget, LayerDrag,
    PreviewMode,
};
use crate::theme::{resolve_hsla, StudioTheme};
use forge_core::markdown::{markdown_lines, MarkdownKind};
use forge_core::registry::spec;
use forge_core::{
    AlignItems, DesignTokens, Dimension, FlexDirection, FontFamily, JustifyContent, Node,
    NodeKind, Overflow, PositionMode, Props, ShadowLevel, Size, StateOverride, Style, TextAlign,
    ThemeMode, UiState,
};
use gpui_kit::assets::IconName;
use gpui_kit::component::accordion::Accordion;
use gpui_kit::component::alert::Alert;
use gpui_kit::component::avatar::Avatar;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::date_picker::DatePicker;
use gpui_kit::component::empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle};
use gpui_kit::component::input::{Input, NumberInput, Textarea};
use gpui_kit::component::label::Label;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::progress::Progress;
use gpui_kit::component::radio::{Radio, RadioGroup};
use gpui_kit::component::select::Select;
use gpui_kit::component::separator::Separator;
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::slider::Slider;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::table::{Table, TableBody, TableCell, TableHead, TableHeader, TableRow};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{h_flex, v_flex, Disableable as _, Icon, Sizable as _, WindowExt as _};
use gpui_kit::*;
use serde_json::Value as JsonValue;
use uuid::Uuid;

#[derive(Clone)]
pub struct RenderCtx {
    pub is_root: bool,
    pub parent_dir: FlexDirection,
    pub zoom: f32,
    pub mode: PreviewMode,
    pub simulate: UiState,
    pub selectable: bool,
    pub inline_stack: Vec<Uuid>,
    pub salt: usize,
}

impl RenderCtx {
    pub fn root(mode: PreviewMode, simulate: UiState, selectable: bool, zoom: f32) -> Self {
        Self {
            is_root: true,
            parent_dir: FlexDirection::Column,
            zoom,
            mode,
            simulate,
            selectable,
            inline_stack: Vec::new(),
            salt: 0,
        }
    }

    fn child(&self, parent_dir: FlexDirection, is_root: bool) -> Self {
        Self {
            is_root,
            parent_dir,
            ..self.clone()
        }
    }
}

fn resolve_len(tokens: &DesignTokens, value: &str, fallback: f32) -> f32 {
    tokens.resolve_len(value).unwrap_or(fallback)
}

fn size_font_token(size: Size) -> &'static str {
    match size {
        Size::Xs => "xs",
        Size::Sm => "sm",
        Size::Md => "md",
        Size::Lg => "lg",
    }
}

fn heading_font_token(level: u8) -> &'static str {
    match level {
        1 => "2xl",
        2 => "xl",
        3 => "lg",
        _ => "md",
    }
}

fn heading_weight(level: u8) -> f32 {
    match level {
        1 => 700.0,
        2 => 600.0,
        3 => 600.0,
        _ => 500.0,
    }
}

fn effective_font_px(tokens: &DesignTokens, node: &Node) -> Option<f32> {
    if let Some(font_size) = &node.style.font_size {
        return Some(resolve_len(tokens, font_size, 14.0));
    }
    match node.kind {
        NodeKind::Heading => {
            let key = format!("font.{}", heading_font_token(node.props.heading_level));
            Some(tokens.resolve_len(&key).unwrap_or(20.0))
        }
        NodeKind::Label | NodeKind::Text => {
            let key = format!("font.{}", size_font_token(node.props.size));
            Some(tokens.resolve_len(&key).unwrap_or(14.0))
        }
        _ => None,
    }
}

fn effective_style(node: &Node, state: UiState) -> (Style, Option<&StateOverride>) {
    let over = node.state_overrides.get(&state);
    let mut style = node.style.clone();
    if let Some(over) = over {
        if let Some(value) = &over.background {
            style.background = Some(value.clone());
        }
        if let Some(value) = &over.foreground {
            style.foreground = Some(value.clone());
        }
        if let Some(value) = &over.border_color {
            style.border_color = Some(value.clone());
        }
        if let Some(value) = over.opacity {
            style.opacity = Some(value);
        }
    }
    (style, over)
}

fn apply_prop_overrides(props: &mut Props, overrides: &std::collections::BTreeMap<String, String>) {
    if overrides.is_empty() {
        return;
    }
    for (key, raw) in overrides {
        let Ok(mut value) = serde_json::to_value(&*props) else {
            return;
        };
        let Some(object) = value.as_object_mut() else {
            return;
        };
        if !object.contains_key(key) {
            continue;
        }
        let candidate =
            serde_json::from_str::<JsonValue>(raw).unwrap_or_else(|_| JsonValue::String(raw.clone()));
        object.insert(key.clone(), candidate);
        if let Ok(parsed) = serde_json::from_value::<Props>(value) {
            *props = parsed;
        }
    }
}

impl ForgeApp {
    /// Render a component tree with real gpui-kit widgets.
    pub fn render_tree(
        &mut self,
        root: &Node,
        tokens: &DesignTokens,
        mode: ThemeMode,
        ctx: &RenderCtx,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.render_node(root, tokens, mode, ctx, cx)
    }

    pub(crate) fn render_node(
        &mut self,
        node: &Node,
        tokens: &DesignTokens,
        mode: ThemeMode,
        ctx: &RenderCtx,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let th = StudioTheme::from_tokens(tokens, mode);
        let zoom = ctx.zoom.clamp(0.25, 2.5);
        let node_id = node.id;
        let node_hash = short_node_hash(node_id) ^ ctx.salt.wrapping_mul(0x9e37_79b9);
        let (style, state_over) = effective_style(node, ctx.simulate);
        let state = ctx.simulate;
        let override_text: Option<String> = state_over.and_then(|over| over.text_override.clone());
        let override_icon: Option<String> = state_over.and_then(|over| over.icon.clone());
        let hidden = !node.visible || state_over.and_then(|over| over.visible) == Some(false);
        let simulated_disabled =
            state == UiState::Disabled || state_over.and_then(|over| over.disabled) == Some(true);
        let simulated_loading = state == UiState::Loading;
        let layout = &node.layout;
        let is_grid = layout.grid_columns.is_some_and(|cols| cols > 0);
        let inline_container = node.kind == NodeKind::ComponentRef;

        // ---- Wrapper -----------------------------------------------------
        let base = if let Some(cols) = layout.grid_columns.filter(|c| *c > 0) {
            div().grid().grid_cols(cols as u16)
        } else if layout.direction == FlexDirection::Row {
            h_flex()
        } else {
            v_flex()
        };
        let mut el = base.id(("fnode", node_hash));

        let gap = resolve_len(tokens, &layout.gap, 0.0) * zoom;
        if gap > 0.05 {
            el = el.gap(px(gap));
        }

        let pad_t = resolve_len(tokens, &layout.padding.top, 0.0) * zoom;
        let pad_r = resolve_len(tokens, &layout.padding.right, 0.0) * zoom;
        let pad_b = resolve_len(tokens, &layout.padding.bottom, 0.0) * zoom;
        let pad_l = resolve_len(tokens, &layout.padding.left, 0.0) * zoom;
        if pad_t > 0.05 && (pad_t - pad_r).abs() < 0.01 && (pad_t - pad_b).abs() < 0.01 && (pad_t - pad_l).abs() < 0.01 {
            el = el.p(px(pad_t));
        } else {
            if pad_t > 0.05 {
                el = el.pt(px(pad_t));
            }
            if pad_r > 0.05 {
                el = el.pr(px(pad_r));
            }
            if pad_b > 0.05 {
                el = el.pb(px(pad_b));
            }
            if pad_l > 0.05 {
                el = el.pl(px(pad_l));
            }
        }

        let mar_t = resolve_len(tokens, &layout.margin.top, 0.0) * zoom;
        let mar_r = resolve_len(tokens, &layout.margin.right, 0.0) * zoom;
        let mar_b = resolve_len(tokens, &layout.margin.bottom, 0.0) * zoom;
        let mar_l = resolve_len(tokens, &layout.margin.left, 0.0) * zoom;
        if mar_t != 0.0 && (mar_t - mar_r).abs() < 0.01 && (mar_t - mar_b).abs() < 0.01 && (mar_t - mar_l).abs() < 0.01 {
            el = el.m(px(mar_t));
        } else {
            if mar_t != 0.0 {
                el = el.mt(px(mar_t));
            }
            if mar_r != 0.0 {
                el = el.mr(px(mar_r));
            }
            if mar_b != 0.0 {
                el = el.mb(px(mar_b));
            }
            if mar_l != 0.0 {
                el = el.ml(px(mar_l));
            }
        }

        let parent_row = ctx.parent_dir == FlexDirection::Row;
        if ctx.is_root {
            match (&layout.width, &layout.height) {
                (Dimension::Fill, Dimension::Fill) => {
                    el = el.size_full();
                }
                _ => {
                    el = match layout.width {
                        Dimension::Fill => el.w_full(),
                        Dimension::Fixed(w) => el.w(px((w * zoom).max(0.0))),
                        Dimension::Hug => el,
                    };
                    el = match layout.height {
                        Dimension::Fill => el.h_full(),
                        Dimension::Fixed(h) => el.h(px((h * zoom).max(0.0))),
                        Dimension::Hug => el,
                    };
                }
            }
        } else {
            el = match layout.width {
                Dimension::Fill => {
                    if parent_row {
                        el.flex_1().min_w_0()
                    } else {
                        el.w_full()
                    }
                }
                Dimension::Fixed(w) => el.w(px((w * zoom).max(0.0))),
                Dimension::Hug => el,
            };
            el = match layout.height {
                Dimension::Fill => {
                    if parent_row {
                        el.h_full()
                    } else {
                        el.flex_1().min_h_0()
                    }
                }
                Dimension::Fixed(h) => el.h(px((h * zoom).max(0.0))),
                Dimension::Hug => el,
            };
        }
        if node.kind == NodeKind::Skeleton && layout.height == Dimension::Hug && ctx.is_root {
            el = el.min_h(px(16.0 * zoom));
        }
        if let Some(value) = &layout.min_width {
            el = el.min_w(px(resolve_len(tokens, value, 0.0) * zoom));
        }
        if let Some(value) = &layout.max_width {
            el = el.max_w(px(resolve_len(tokens, value, 0.0) * zoom));
        }
        if let Some(value) = &layout.min_height {
            el = el.min_h(px(resolve_len(tokens, value, 0.0) * zoom));
        }
        if let Some(value) = &layout.max_height {
            el = el.max_h(px(resolve_len(tokens, value, 0.0) * zoom));
        }
        if layout.flex_grow > 0.0 {
            el = el.flex_grow(layout.flex_grow);
        }
        if layout.flex_shrink > 0.0 {
            el = el.flex_shrink(layout.flex_shrink);
        }
        el = match layout.align_items {
            AlignItems::Start => el.items_start(),
            AlignItems::Center => el.items_center(),
            AlignItems::End => el.items_end(),
            AlignItems::Stretch => el.items_stretch(),
        };
        el = match layout.justify_content {
            JustifyContent::Start => el,
            JustifyContent::Center => el.justify_center(),
            JustifyContent::End => el.justify_end(),
            JustifyContent::Between => el.justify_between(),
            JustifyContent::Around => el.justify_around(),
            JustifyContent::Evenly => el.justify_evenly(),
        };
        el = match layout.overflow {
            Overflow::Visible => el,
            Overflow::Hidden => el.overflow_hidden(),
            Overflow::Scroll => el.overflow_y_scroll(),
        };
        if layout.wrap {
            el = el.flex_wrap();
        }
        if layout.position == PositionMode::Absolute {
            el = el.absolute();
            el = el
                .top(px(resolve_len(tokens, &layout.inset.top, 0.0) * zoom))
                .right(px(resolve_len(tokens, &layout.inset.right, 0.0) * zoom))
                .bottom(px(resolve_len(tokens, &layout.inset.bottom, 0.0) * zoom))
                .left(px(resolve_len(tokens, &layout.inset.left, 0.0) * zoom));
        }

        // ---- Style ---------------------------------------------------------
        let resolve_c = |value: &str, fallback: Hsla| resolve_hsla(tokens, mode, value, fallback);
        if let Some(background) = &style.background {
            el = el.bg(resolve_c(background, th.bg_surface));
        }
        if let Some(foreground) = &style.foreground {
            el = el.text_color(resolve_c(foreground, th.fg_primary));
        }
        if style.border_width > 0.0 {
            el = el.border(px(style.border_width * zoom));
            let color = style
                .border_color
                .as_deref()
                .map(|value| resolve_c(value, th.border))
                .unwrap_or(th.border);
            el = el.border_color(color);
        }
        let radius_px = style
            .radius
            .as_deref()
            .map(|value| resolve_len(tokens, value, 0.0) * zoom);
        if let Some(radius) = radius_px {
            el = el.rounded(px(radius));
        }
        match style.shadow {
            ShadowLevel::None => {}
            ShadowLevel::Sm => el = el.shadow_sm(),
            ShadowLevel::Md => el = el.shadow_md(),
            ShadowLevel::Lg => el = el.shadow_lg(),
        }
        if let Some(opacity) = style.opacity {
            el = el.opacity(opacity.clamp(0.0, 1.0));
        }
        let font_px = effective_font_px(tokens, node).map(|value| value * zoom);
        if let Some(font_px) = font_px {
            el = el.text_size(px(font_px));
        }
        let weight = style.font_weight.map(|w| w as f32).or_else(|| {
            if node.kind == NodeKind::Heading {
                Some(heading_weight(node.props.heading_level))
            } else {
                None
            }
        });
        if let Some(weight) = weight {
            el = el.font_weight(FontWeight(weight.clamp(100.0, 900.0)));
        }
        match style.font_family {
            FontFamily::Inherit => {}
            FontFamily::Sans => {
                el = el.font_family(tokens.typography.sans_family.clone());
            }
            FontFamily::Mono => {
                el = el.font_family(tokens.typography.mono_family.clone());
            }
        }
        if let Some(line_height) = style.line_height {
            let base = font_px.unwrap_or(14.0 * zoom);
            el = el.line_height(px((base * line_height).max(1.0)));
        }
        match style.text_align {
            Some(TextAlign::Left) => el = el.text_left(),
            Some(TextAlign::Center) => el = el.text_center(),
            Some(TextAlign::Right) => el = el.text_right(),
            None => {}
        }
        if style.truncate {
            el = el.truncate();
        }
        if hidden {
            el = el.opacity(0.0);
        }

        // ---- Design-mode chrome --------------------------------------------
        let chrome = ctx.selectable && ctx.mode == PreviewMode::Design;
        let is_selected = chrome && self.selected == Some(node_id);
        let is_hovered = chrome && !is_selected && self.hovered == Some(node_id);
        let is_drop_target =
            chrome && self.drag_hover_node == Some(node_id) && spec(node.kind).accepts_children;

        // ---- Children --------------------------------------------------------
        let mut children: Vec<AnyElement> = Vec::new();
        let is_container = spec(node.kind).accepts_children;
        let child_parent_dir = if is_grid { FlexDirection::Row } else { layout.direction };
        let state_replaces_children = override_text.is_some()
            && matches!(state, UiState::Empty | UiState::Error | UiState::Loading)
            && (is_container || inline_container);

        if is_container {
            if chrome {
                children.push(self.render_design_overlay(node, node_hash, true, cx));
            }
            if state_replaces_children {
                let text = override_text.clone().unwrap_or_default();
                children.push(
                    v_flex()
                        .w_full()
                        .py(px(24.0 * zoom))
                        .items_center()
                        .justify_center()
                        .text_color(th.fg_muted)
                        .text_size(px(13.0 * zoom))
                        .child(text)
                        .into_any_element(),
                );
            } else {
                if node.kind == NodeKind::Card {
                    if !node.props.title.trim().is_empty() {
                        children.push(
                            div()
                                .text_size(px(resolve_len(tokens, "font.lg", 16.0) * zoom))
                                .font_weight(FontWeight(600.0))
                                .text_color(th.fg_primary)
                                .child(node.props.title.clone())
                                .into_any_element(),
                        );
                    }
                    if !node.props.description.trim().is_empty() {
                        children.push(
                            div()
                                .text_size(px(resolve_len(tokens, "font.sm", 12.0) * zoom))
                                .text_color(th.fg_muted)
                                .child(node.props.description.clone())
                                .into_any_element(),
                        );
                    }
                }
                let child_ctx = ctx.child(child_parent_dir, false);
                let show_separators = node.kind == NodeKind::ResizableSplit;
                for (index, child) in node.children.iter().enumerate() {
                    if show_separators && index > 0 {
                        children.push(
                            div()
                                .w(px(1.0))
                                .h_full()
                                .bg(th.border)
                                .into_any_element(),
                        );
                    }
                    children.push(self.render_node(child, tokens, mode, &child_ctx, cx));
                }
            }
        } else if inline_container {
            // ComponentRef: inline-expand the referenced component.
            let target = node.props.target_id.and_then(|target_id| {
                if target_id == self.active_doc().id || ctx.inline_stack.contains(&target_id) {
                    return None;
                }
                self.project
                    .components
                    .iter()
                    .find(|component| component.id == target_id)
                    .map(|component| (component.root.clone(), component.id))
            });
            match target {
                Some((mut expanded_root, target_id)) => {
                    apply_prop_overrides(&mut expanded_root.props, &node.props.prop_overrides);
                    let mut inline_stack = ctx.inline_stack.clone();
                    inline_stack.push(target_id);
                    let child_ctx = RenderCtx {
                        is_root: false,
                        parent_dir: layout.direction,
                        inline_stack,
                        ..ctx.child(layout.direction, false)
                    };
                    children.push(self.render_node(&expanded_root, tokens, mode, &child_ctx, cx));
                }
                None => {
                    children.push(
                        div()
                            .px(px(10.0 * zoom))
                            .py(px(6.0 * zoom))
                            .rounded(th.radius_sm)
                            .border_1()
                            .border_color(th.warning)
                            .text_color(th.warning)
                            .text_size(px(12.0 * zoom))
                            .child("Component reference not resolved")
                            .into_any_element(),
                    );
                }
            }
            if chrome {
                children.push(self.render_design_overlay(node, node_hash, false, cx));
            }
        } else {
            let extra = self.widget_children(
                node,
                tokens,
                mode,
                ctx,
                &th,
                &style,
                state,
                override_text.as_deref(),
                override_icon.as_deref(),
                simulated_disabled,
                simulated_loading,
                zoom,
                node_hash,
                cx,
            );
            children.extend(extra);
            if chrome {
                children.push(self.render_design_overlay(node, node_hash, false, cx));
            }
        }

        // Selection / hover / drop rings drawn as overlays (no layout shift).
        if is_selected || is_hovered || is_drop_target {
            let ring_color = if is_selected || is_drop_target {
                th.ring
            } else {
                th.ring.opacity(0.55)
            };
            let ring_width = if is_selected || is_drop_target { 2.0 } else { 1.0 };
            let ring_radius = radius_px.unwrap_or(0.0);
            children.push(
                div()
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .right(px(0.0))
                    .bottom(px(0.0))
                    .border(px(ring_width))
                    .border_color(ring_color)
                    .rounded(px(ring_radius))
                    .into_any_element(),
            );
        }

        el.children(children).into_any_element()
    }

    fn render_design_overlay(
        &mut self,
        node: &Node,
        node_hash: usize,
        _is_container: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let node_id = node.id;
        let kind = node.kind;
        let locked = node.locked;
        let hit_hash = node_hash ^ 0x5bd1_e995;
        let mut overlay = div()
            .id(("fhit", hit_hash))
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .right(px(0.0))
            .bottom(px(0.0))
            .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                if *hovered {
                    if this.hovered != Some(node_id) {
                        this.hovered = Some(node_id);
                        cx.notify();
                    }
                } else if this.hovered == Some(node_id) {
                    this.hovered = None;
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.focus_handle.focus(window, cx);
                    if !locked {
                        if event.click_count >= 2 && is_text_editable_kind(kind) {
                            this.open_inline_edit(node_id, window, cx);
                        }
                        if event.modifiers.shift {
                            let parent = this
                                .active_doc()
                                .root
                                .parent_of(node_id)
                                .map(|(parent_id, _)| parent_id);
                            if let Some(parent_id) = parent {
                                this.selected = Some(parent_id);
                                cx.notify();
                            }
                        } else {
                            this.selected = Some(node_id);
                            cx.notify();
                        }
                    }
                    cx.stop_propagation();
                }),
            )
            .can_drop(|payload, _, _| {
                payload.is::<InsertDrag>() || payload.is::<LayerDrag>()
            })
            .on_drop::<InsertDrag>(cx.listener(move |this, payload: &InsertDrag, _window, cx| {
                this.drop_insert(*payload, Some(node_id), cx);
            }))
            .on_drop::<LayerDrag>(cx.listener(move |this, payload: &LayerDrag, _window, cx| {
                this.drop_layer(*payload, Some(node_id), cx);
            }))
            .on_drag_move::<InsertDrag>(
                cx.listener(move |this, _event: &DragMoveEvent<InsertDrag>, _window, cx| {
                    this.set_drag_hover(Some(node_id), cx);
                }),
            )
            .on_drag_move::<LayerDrag>(
                cx.listener(move |this, _event: &DragMoveEvent<LayerDrag>, _window, cx| {
                    this.set_drag_hover(Some(node_id), cx);
                }),
            );
        if locked {
            overlay = overlay.border_1().border_color(rgba(0x94a3b866));
        }
        overlay.into_any_element()
    }

    pub(crate) fn set_drag_hover(&mut self, node_id: Option<Uuid>, cx: &mut Context<Self>) {
        if self.drag_hover_node != node_id {
            self.drag_hover_node = node_id;
            cx.notify();
        }
    }

    pub(crate) fn on_interactive_trigger(
        &mut self,
        node_id: Uuid,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(node) = self.active_doc().find_node(node_id).cloned() else {
            return;
        };
        match node.kind {
            NodeKind::Dialog | NodeKind::Popover => {
                self.interactive_dialog = Some(node_id);
                cx.notify();
            }
            NodeKind::Notification => {
                let message = if node.props.label.trim().is_empty() {
                    "Notification".to_string()
                } else {
                    node.props.label.clone()
                };
                let variant = node.props.variant.as_str();
                let notification = match variant {
                    "success" => Notification::success(message),
                    "warning" => Notification::warning(message),
                    "error" => Notification::error(message),
                    _ => Notification::info(message),
                };
                let notification = if node.props.title.trim().is_empty() {
                    notification
                } else {
                    notification.title(node.props.title.clone())
                };
                window.push_notification(notification, cx);
                cx.notify();
            }
            _ => {
                if !node.events.is_empty() {
                    let handlers: Vec<String> = node
                        .events
                        .iter()
                        .map(|binding| format!("{} → `{}`", binding.event, binding.handler))
                        .collect();
                    self.toast_info(
                        format!("Interactive preview: `{}` fired {}", node.name, handlers.join(", ")),
                        cx,
                    );
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn widget_children(
        &mut self,
        node: &Node,
        tokens: &DesignTokens,
        mode: ThemeMode,
        ctx: &RenderCtx,
        th: &StudioTheme,
        style: &Style,
        state: UiState,
        override_text: Option<&str>,
        override_icon: Option<&str>,
        simulated_disabled: bool,
        simulated_loading: bool,
        zoom: f32,
        elem_hash: usize,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let node_id = node.id;
        let props = &node.props;
        let interactive = ctx.mode == PreviewMode::Interactive;
        let mut out: Vec<AnyElement> = Vec::new();
        let label_override = override_text;
        let icon_override = override_icon;

        match node.kind {
            NodeKind::Button | NodeKind::IconButton => {
                let icon_only = node.kind == NodeKind::IconButton;
                let variant = props.variant.as_str();
                let mut button = Button::new(("btn", elem_hash));
                button = match variant {
                    "secondary" => button.secondary(),
                    "outline" => button.outline(),
                    "ghost" => button.ghost(),
                    "danger" => button.danger(),
                    "success" => button.success(),
                    "warning" => button.warning(),
                    "info" => button.info(),
                    "link" => button.link(),
                    "text" => button.text(),
                    _ => button.primary(),
                };
                let label = label_override.unwrap_or(props.label.as_str());
                if !icon_only && !label.trim().is_empty() {
                    button = button.label(label.to_string());
                }
                let icon_name = icon_override.or(props.icon.as_deref()).unwrap_or(if icon_only {
                    "Square"
                } else {
                    ""
                });
                if !icon_name.is_empty() {
                    button = button.icon(icon_or_default(Some(icon_name)));
                }
                button = match props.size {
                    Size::Xs => button.xsmall(),
                    Size::Sm => button.small(),
                    Size::Lg => button.large(),
                    Size::Md => button,
                };
                let loading = props.loading || (simulated_loading && !icon_only);
                if loading {
                    button = button.loading(true);
                }
                let disabled = props.disabled || simulated_disabled || loading;
                if disabled {
                    button = button.disabled(true);
                }
                if icon_only {
                    let acc = if !props.accessibility_label.trim().is_empty() {
                        props.accessibility_label.clone()
                    } else {
                        format!("{} button", spec(node.kind).display_name)
                    };
                    button = button
                        .accessibility_label(acc.clone())
                        .tooltip(acc.clone());
                    button = button.accessibility_label(if label_override.is_some() {
                        acc
                    } else {
                        props.accessibility_label.clone()
                    });
                } else if !props.accessibility_label.trim().is_empty() {
                    button = button.accessibility_label(props.accessibility_label.clone());
                }
                if interactive && !disabled {
                    button = button.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.on_interactive_trigger(node_id, window, cx);
                    }));
                }
                out.push(button.into_any_element());
            }
            NodeKind::Label | NodeKind::Heading => {
                let text = label_override.unwrap_or(props.label.as_str()).to_string();
                out.push(Label::new(text).id(("nlbl", elem_hash)).into_any_element());
            }
            NodeKind::Text => {
                let text = label_override.unwrap_or(props.label.as_str());
                let lines = markdown_lines(text);
                if lines.is_empty() {
                    out.push(Label::new("").id(("nlbl", elem_hash)).into_any_element());
                }
                for (line_index, line) in lines.into_iter().enumerate() {
                    match line.kind {
                        MarkdownKind::Heading => {
                            out.push(
                                div()
                                    .text_size(px(resolve_len(tokens, "font.xl", 20.0) * zoom))
                                    .font_weight(FontWeight(700.0))
                                    .text_color(th.fg_primary)
                                    .child(line.text)
                                    .into_any_element(),
                            );
                        }
                        MarkdownKind::Bullet => {
                            out.push(
                                div()
                                    .pl(px(10.0 * zoom))
                                    .child(format!("• {}", line.text))
                                    .into_any_element(),
                            );
                        }
                        MarkdownKind::Paragraph => {
                            out.push(
                                Label::new(line.text)
                                    .id(("mdlbl", elem_hash ^ line_index.wrapping_mul(53)))
                                    .into_any_element(),
                            );
                        }
                    }
                }
            }
            NodeKind::Badge => {
                let text = label_override.unwrap_or(props.label.as_str()).to_string();
                let mut tag = match props.variant.as_str() {
                    "secondary" => Tag::secondary(),
                    "success" => Tag::success(),
                    "warning" => Tag::warning(),
                    "danger" => Tag::danger(),
                    "info" => Tag::info(),
                    _ => Tag::primary(),
                };
                tag = match props.size {
                    Size::Xs => tag.xsmall(),
                    Size::Sm => tag.small(),
                    Size::Lg => tag.large(),
                    Size::Md => tag,
                };
                out.push(tag.child(text).into_any_element());
            }
            NodeKind::Avatar => {
                let mut avatar = Avatar::new();
                let name = label_override.unwrap_or(props.label.as_str());
                if !name.trim().is_empty() {
                    avatar = avatar.name(name.to_string());
                }
                if let Some(icon) = icon_override.or(props.icon.as_deref()) {
                    avatar = avatar.placeholder(icon_or_default(Some(icon)));
                }
                avatar = match props.size {
                    Size::Xs => avatar.xsmall(),
                    Size::Sm => avatar.small(),
                    Size::Lg => avatar.large(),
                    Size::Md => avatar,
                };
                out.push(avatar.into_any_element());
            }
            NodeKind::Icon => {
                let icon_name = icon_override.or(props.icon.as_deref());
                let mut icon = Icon::new(icon_or_default(icon_name));
                icon = match props.size {
                    Size::Xs => icon.xsmall(),
                    Size::Sm => icon.small(),
                    Size::Lg => icon.large(),
                    Size::Md => icon,
                };
                if let Some(color) = style.foreground.as_deref() {
                    icon = icon.text_color(resolve_hsla(tokens, mode, color, th.fg_primary));
                }
                out.push(icon.into_any_element());
            }
            NodeKind::Progress => {
                let value = props.progress.clamp(0.0, 100.0);
                let loading = props.loading || simulated_loading;
                out.push(
                    Progress::new(("prog", elem_hash))
                        .value(value)
                        .loading(loading)
                        .into_any_element(),
                );
            }
            NodeKind::Skeleton => {
                out.push(Skeleton::new().into_any_element());
            }
            NodeKind::EmptyState => {
                let title = label_override
                    .filter(|_t| !matches!(state, UiState::Empty | UiState::Error | UiState::Loading))
                    .unwrap_or(props.title.as_str())
                    .to_string();
                let description = props.description.clone();
                let mut header = EmptyHeader::new();
                if let Some(icon) = icon_override.or(props.icon.as_deref()) {
                    header = header.media(
                        EmptyMedia::new()
                            .child(Icon::new(icon_or_default(Some(icon))).size(px(26.0 * zoom))),
                    );
                }
                header = header.title(EmptyTitle::new().child(title));
                if !description.trim().is_empty() {
                    header = header.description(EmptyDescription::new().child(description));
                }
                out.push(Empty::new().header(header).into_any_element());
            }
            NodeKind::Input => {
                if !props.label.trim().is_empty() {
                    out.push(caption_element(&props.label, th, zoom));
                }
                let widget = self.interactive_widgets.get(&node_id).cloned();
                if interactive {
                    if let Some(InteractiveWidget::Input(entity)) = widget {
                        let mut input = Input::new(&entity)
                            .cleanable(props.clearable)
                            .disabled(props.disabled || simulated_disabled);
                        input = match props.size {
                            Size::Xs => input.xsmall(),
                            Size::Sm => input.small(),
                            Size::Lg => input.large(),
                            Size::Md => input,
                        };
                        if props.password {
                            input = input.mask_toggle();
                        }
                        if let Some(icon) = props.icon.as_deref() {
                            input = input.prefix(Icon::new(icon_or_default(Some(icon))));
                        }
                        let aria = if !props.accessibility_label.trim().is_empty() {
                            props.accessibility_label.clone()
                        } else {
                            props.label.clone()
                        };
                        if !aria.trim().is_empty() {
                            input = input.aria_label(aria);
                        }
                        out.push(input.into_any_element());
                    } else {
                        out.push(static_input_box(props, th, zoom, elem_hash));
                    }
                } else {
                    out.push(static_input_box(props, th, zoom, elem_hash));
                }
            }
            NodeKind::Textarea => {
                if !props.label.trim().is_empty() {
                    out.push(caption_element(&props.label, th, zoom));
                }
                if interactive {
                    if let Some(InteractiveWidget::Textarea(entity)) =
                        self.interactive_widgets.get(&node_id).cloned()
                    {
                        let mut area = Textarea::new(&entity);
                        if props.disabled || simulated_disabled {
                            area = area.disabled(true);
                        }
                        if !props.label.trim().is_empty() {
                            area = area.aria_label(props.label.clone());
                        }
                        out.push(area.into_any_element());
                    } else {
                        out.push(static_textarea_box(props, th, zoom));
                    }
                } else {
                    out.push(static_textarea_box(props, th, zoom));
                }
            }
            NodeKind::NumberInput => {
                if !props.label.trim().is_empty() {
                    out.push(caption_element(&props.label, th, zoom));
                }
                if interactive {
                    if let Some(InteractiveWidget::Input(entity)) =
                        self.interactive_widgets.get(&node_id).cloned()
                    {
                        let mut input = NumberInput::new(&entity)
                            .placeholder(props.placeholder.clone());
                        if props.disabled || simulated_disabled {
                            input = input.disabled(true);
                        }
                        input = match props.size {
                            Size::Xs => input.xsmall(),
                            Size::Sm => input.small(),
                            Size::Lg => input.large(),
                            Size::Md => input,
                        };
                        out.push(input.into_any_element());
                    } else {
                        out.push(static_input_box(props, th, zoom, elem_hash));
                    }
                } else {
                    out.push(static_input_box(props, th, zoom, elem_hash));
                }
            }
            NodeKind::Checkbox => {
                let current = self
                    .interactive_states
                    .get(&node_id)
                    .and_then(|s| s.checked)
                    .unwrap_or(props.checked);
                let mut checkbox = Checkbox::new(("chk", elem_hash))
                    .label(label_override.unwrap_or(props.label.as_str()).to_string())
                    .checked(current)
                    .disabled(props.disabled || simulated_disabled);
                if interactive && !(props.disabled || simulated_disabled) {
                    checkbox = checkbox.on_click(cx.listener(move |this, checked: &bool, _window, cx| {
                        this.interactive_states.entry(node_id).or_default().checked = Some(*checked);
                        cx.notify();
                    }));
                }
                out.push(checkbox.into_any_element());
            }
            NodeKind::Switch => {
                let current = self
                    .interactive_states
                    .get(&node_id)
                    .and_then(|s| s.checked)
                    .unwrap_or(props.checked);
                let mut switch = Switch::new(("sw", elem_hash))
                    .label(label_override.unwrap_or(props.label.as_str()).to_string())
                    .checked(current)
                    .disabled(props.disabled || simulated_disabled);
                if interactive && !(props.disabled || simulated_disabled) {
                    switch = switch.on_click(cx.listener(move |this, checked: &bool, _window, cx| {
                        this.interactive_states.entry(node_id).or_default().checked = Some(*checked);
                        cx.notify();
                    }));
                }
                out.push(switch.into_any_element());
            }
            NodeKind::RadioGroup => {
                if !props.label.trim().is_empty() {
                    out.push(caption_element(&props.label, th, zoom));
                }
                let count = props.options.len();
                let fallback = if count == 0 {
                    0
                } else {
                    props.selected_index.min(count - 1)
                };
                let current = self
                    .interactive_states
                    .get(&node_id)
                    .and_then(|s| s.radio_selected)
                    .unwrap_or(fallback);
                let disabled = props.disabled || simulated_disabled;
                let mut group = RadioGroup::new(("radio", elem_hash))
                    .selected_index(Some(current))
                    .disabled(disabled);
                let mut radios: Vec<Radio> = Vec::new();
                for (index, option) in props.options.iter().enumerate() {
                    let text = if option.label.is_empty() {
                        option.value.clone()
                    } else {
                        option.label.clone()
                    };
                    let mut radio = Radio::new(("radio_item", elem_hash ^ (index << 4)))
                        .label(text)
                        .checked(index == current)
                        .disabled(disabled || option.disabled);
                    if interactive && !(disabled || option.disabled) {
                        radio = radio.on_click(cx.listener(move |this, _checked: &bool, _window, cx| {
                            this.interactive_states.entry(node_id).or_default().radio_selected =
                                Some(index);
                            cx.notify();
                        }));
                    }
                    radios.push(radio);
                }
                group = group.children(radios);
                if interactive && !disabled {
                    group = group.on_click(cx.listener(move |this, index: &usize, _window, cx| {
                        this.interactive_states.entry(node_id).or_default().radio_selected =
                            Some(*index);
                        cx.notify();
                    }));
                }
                out.push(group.into_any_element());
            }
            NodeKind::Select => {
                if !props.label.trim().is_empty() {
                    out.push(caption_element(&props.label, th, zoom));
                }
                let disabled = props.disabled || simulated_disabled;
                if interactive {
                    if let Some(InteractiveWidget::Select(entity)) =
                        self.interactive_widgets.get(&node_id).cloned()
                    {
                        let mut select = Select::new(&entity)
                            .placeholder(props.placeholder.clone())
                            .disabled(disabled);
                        if !props.label.trim().is_empty() {
                            select = select.accessibility_label(props.label.clone());
                        }
                        out.push(select.into_any_element());
                    } else {
                        out.push(static_select_box(props, th, zoom));
                    }
                } else {
                    out.push(static_select_box(props, th, zoom));
                }
            }
            NodeKind::Slider => {
                if !props.label.trim().is_empty() {
                    out.push(caption_element(&props.label, th, zoom));
                }
                let disabled = props.disabled || simulated_disabled;
                if interactive {
                    if let Some(InteractiveWidget::Slider(entity)) =
                        self.interactive_widgets.get(&node_id).cloned()
                    {
                        let slider = Slider::new(&entity).disabled(disabled);
                        out.push(slider.into_any_element());
                    } else {
                        out.push(
                            Progress::new(("slider_fb", elem_hash))
                                .value(props.progress.clamp(0.0, 100.0))
                                .into_any_element(),
                        );
                    }
                } else {
                    out.push(
                        Progress::new(("slider_fb", elem_hash))
                            .value(props.progress.clamp(0.0, 100.0))
                            .into_any_element(),
                    );
                }
            }
            NodeKind::DatePicker => {
                if !props.label.trim().is_empty() {
                    out.push(caption_element(&props.label, th, zoom));
                }
                if interactive {
                    if let Some(InteractiveWidget::DatePicker(entity)) =
                        self.interactive_widgets.get(&node_id).cloned()
                    {
                        let picker = DatePicker::new(&entity).placeholder(props.placeholder.clone());
                        out.push(picker.into_any_element());
                    } else {
                        out.push(static_date_box(props, th, zoom));
                    }
                } else {
                    out.push(static_date_box(props, th, zoom));
                }
            }
            NodeKind::Tooltip => {
                let text = label_override.unwrap_or(props.label.as_str());
                let icon = icon_or_default(Some(icon_override.or(props.icon.as_deref()).unwrap_or("Info")));
                let mut button = Button::new(("tip", elem_hash))
                    .ghost()
                    .icon(icon)
                    .tooltip(text.to_string())
                    .accessibility_label(text.to_string());
                button = match props.size {
                    Size::Xs => button.xsmall(),
                    Size::Sm => button.small(),
                    Size::Lg => button.large(),
                    Size::Md => button,
                };
                out.push(button.into_any_element());
            }
            NodeKind::TabBar => {
                if !props.label.trim().is_empty() {
                    // Accessible label is carried by the TabBar's elements; no caption.
                }
                let count = props.options.len();
                let fallback = if count == 0 {
                    0
                } else {
                    props.selected_index.min(count - 1)
                };
                let current = self
                    .interactive_states
                    .get(&node_id)
                    .and_then(|s| s.selected_index)
                    .unwrap_or(fallback);
                let mut tabs: Vec<Tab> = Vec::new();
                for option in &props.options {
                    let text = if option.label.is_empty() {
                        option.value.clone()
                    } else {
                        option.label.clone()
                    };
                    tabs.push(Tab::new().label(text));
                }
                let mut tab_bar = TabBar::new(("tabs", elem_hash))
                    .selected_index(current)
                    .children(tabs);
                if interactive {
                    tab_bar = tab_bar.on_click(cx.listener(move |this, index: &usize, _window, cx| {
                        this.interactive_states.entry(node_id).or_default().selected_index =
                            Some(*index);
                        cx.notify();
                    }));
                }
                out.push(tab_bar.into_any_element());
            }
            NodeKind::Table => {
                let widget = self.render_table_content(
                    node, th, zoom, elem_hash, interactive, cx,
                );
                out.push(widget);
            }
            NodeKind::List => {
                let items = &props.items;
                let count = items.len();
                let fallback = if count == 0 {
                    0
                } else {
                    props.selected_index.min(count - 1)
                };
                let current = self
                    .interactive_states
                    .get(&node_id)
                    .and_then(|s| s.list_selected)
                    .unwrap_or(fallback);
                let mut rows: Vec<AnyElement> = Vec::new();
                if let Some(empty) = label_override.filter(|_| {
                    matches!(state, UiState::Empty | UiState::Error | UiState::Loading)
                }) {
                    rows.push(
                        div()
                            .w_full()
                            .py(px(16.0 * zoom))
                            .text_color(th.fg_muted)
                            .text_size(px(13.0 * zoom))
                            .child(empty.to_string())
                            .into_any_element(),
                    );
                } else if items.is_empty() {
                    rows.push(
                        div()
                            .w_full()
                            .py(px(12.0 * zoom))
                            .text_color(th.fg_muted)
                            .text_size(px(12.0 * zoom))
                            .child("No items")
                            .into_any_element(),
                    );
                } else {
                    for (index, item) in items.iter().enumerate() {
                        let selected = index == current;
                        let bg = if selected {
                            th.bg_accent
                        } else {
                            StudioTheme::transparent()
                        };
                        let mut row = div()
                            .id(("listrow", elem_hash ^ index.wrapping_mul(131)))
                            .w_full()
                            .px(px(10.0 * zoom))
                            .py(px(7.0 * zoom))
                            .rounded(th.radius_sm)
                            .bg(bg)
                            .hover(move |style| style.bg(th.bg_muted))
                            .text_color(if selected { th.fg_primary } else { th.fg_secondary })
                            .text_size(px(13.0 * zoom))
                            .child(Label::new(item.clone()).id(("listlbl", elem_hash ^ index.wrapping_mul(131))));
                        if interactive {
                            row = row.on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                                this.interactive_states.entry(node_id).or_default().list_selected =
                                    Some(index);
                                cx.notify();
                            }));
                        }
                        rows.push(row.into_any_element());
                    }
                }
                out.push(v_flex().w_full().gap(px(2.0 * zoom)).children(rows).into_any_element());
            }
            NodeKind::Tree => {
                let mut rows: Vec<AnyElement> = Vec::new();
                for (index, item) in props.tree.iter().enumerate() {
                    let prefix = if item.expanded { "▾" } else { "▸" };
                    let text = format!("{prefix} {}", item.label);
                    let mut row = div()
                        .id(("treerow", elem_hash ^ index.wrapping_mul(131)))
                        .w_full()
                        .pl(px((8.0 + 14.0 * item.depth as f32) * zoom))
                        .py(px(4.0 * zoom))
                        .rounded(th.radius_sm)
                        .bg(if item.selected {
                            th.bg_accent
                        } else {
                            StudioTheme::transparent()
                        })
                        .hover(move |style| style.bg(th.bg_muted))
                        .text_size(px(13.0 * zoom))
                        .text_color(if item.selected {
                            th.fg_primary
                        } else {
                            th.fg_secondary
                        })
                        .child(Label::new(text).id(("treelbl", elem_hash ^ index.wrapping_mul(131))));
                    if interactive {
                        let selected_flag = item.selected;
                        row = row.on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                            this.interactive_states.entry(node_id).or_default().list_selected =
                                Some(index);
                            if !selected_flag {
                                this.toast_info("Select tree node (preview)", cx);
                            }
                        }));
                    }
                    rows.push(row.into_any_element());
                }
                out.push(v_flex().w_full().gap(px(2.0 * zoom)).children(rows).into_any_element());
            }
            NodeKind::Accordion => {
                let mut accordion = Accordion::new(("acc", elem_hash)).multiple(true);
                if !props.sections.is_empty() {
                    for section in &props.sections {
                        let title = section.title.clone();
                        let content = section.content.clone();
                        let open = section.open;
                        accordion = accordion.item(move |item| {
                            item.title(title.clone())
                                .open(open)
                                .child(content.clone())
                        });
                    }
                }
                out.push(accordion.into_any_element());
            }
            NodeKind::Alert => {
                let message = label_override.unwrap_or(props.label.as_str()).to_string();
                let variant = props.variant.as_str();
                let mut alert = match variant {
                    "success" => Alert::success(("alert", elem_hash), message),
                    "warning" => Alert::warning(("alert", elem_hash), message),
                    "error" => Alert::error(("alert", elem_hash), message),
                    _ => Alert::info(("alert", elem_hash), message),
                };
                if !props.title.trim().is_empty() {
                    alert = alert.title(props.title.clone());
                }
                if let Some(icon) = icon_override.or(props.icon.as_deref()) {
                    alert = alert.icon(icon_or_default(Some(icon)));
                }
                out.push(alert.into_any_element());
            }
            NodeKind::Dialog | NodeKind::Popover | NodeKind::Notification => {
                let trigger_label = if props.trigger_label.trim().is_empty() {
                    match node.kind {
                        NodeKind::Dialog => "Open dialog".to_string(),
                        NodeKind::Popover => "Open popover".to_string(),
                        _ => "Show notification".to_string(),
                    }
                } else {
                    props.trigger_label.clone()
                };
                let mut button = Button::new(("trigger", elem_hash))
                    .outline()
                    .label(trigger_label);
                if let Some(icon) = icon_override.or(props.icon.as_deref()) {
                    button = button.icon(icon_or_default(Some(icon)));
                }
                if interactive {
                    button = button.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.on_interactive_trigger(node_id, window, cx);
                    }));
                }
                out.push(button.into_any_element());
            }
            NodeKind::Chart => {
                out.push(self.render_chart(node, th, tokens, zoom, label_override));
            }
            NodeKind::Divider => {
                let separator = if props.label.trim().is_empty() {
                    Separator::horizontal()
                } else {
                    Separator::horizontal().label(props.label.clone())
                };
                out.push(separator.into_any_element());
            }
            NodeKind::Box | NodeKind::VStack | NodeKind::HStack | NodeKind::ScrollArea | NodeKind::Card | NodeKind::ResizableSplit => {}
            NodeKind::ComponentRef => {}
        }
        out
    }

    fn render_table_content(
        &mut self,
        node: &Node,
        th: &StudioTheme,
        zoom: f32,
        elem_hash: usize,
        interactive: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let node_id = node.id;
        let props = &node.props;
        let columns = props.columns.clone();
        let rows: Vec<Vec<String>> = props.rows.clone();
        let multi = props.multi_select;
        let sortable = props.sortable;
        let (selected_rows, sort) = self
            .interactive_states
            .get(&node_id)
            .map(|s| (s.table_selected.clone(), s.table_sort))
            .unwrap_or_default();

        let mut order: Vec<usize> = (0..rows.len()).collect();
        if let Some((column, ascending)) = sort {
            if column < columns.len() || multi {
                order.sort_by(|a, b| {
                    let av = rows
                        .get(*a)
                        .and_then(|row| row.get(column))
                        .cloned()
                        .unwrap_or_default();
                    let bv = rows
                        .get(*b)
                        .and_then(|row| row.get(column))
                        .cloned()
                        .unwrap_or_default();
                    let ord = match (av.trim_end_matches('%').parse::<f32>(), bv.trim_end_matches('%').parse::<f32>()) {
                        (Ok(x), Ok(y)) => x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal),
                        _ => av.to_lowercase().cmp(&bv.to_lowercase()),
                    };
                    if ascending {
                        ord
                    } else {
                        ord.reverse()
                    }
                });
            }
        }

        let total_rows = rows.len();
        let mut header_cells: Vec<TableHead> = Vec::new();
        if multi {
            let all_selected = total_rows > 0 && selected_rows.len() == total_rows;
            let mut check = Checkbox::new(("thead_chk", elem_hash)).checked(all_selected);
            if interactive {
                check = check.on_click(cx.listener(move |this, _checked: &bool, _window, cx| {
                    let state = this.interactive_states.entry(node_id).or_default();
                    if state.table_selected.len() == total_rows && total_rows > 0 {
                        state.table_selected.clear();
                    } else {
                        state.table_selected = (0..total_rows).collect();
                    }
                    cx.notify();
                }));
            }
            header_cells.push(TableHead::new().child(check.into_any_element()));
        }
        for (column, header) in columns.iter().enumerate() {
            let arrow = sort.and_then(|(sc, asc)| {
                if sc == column && interactive && sortable {
                    Some(if asc { " ↑" } else { " ↓" })
                } else {
                    None
                }
            });
            let label = format!("{}{}", header, arrow.unwrap_or(""));
            let mut inner = div()
                .id(("th", elem_hash ^ column.wrapping_mul(97)))
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(Label::new(label).id(("thlbl", elem_hash ^ column.wrapping_mul(97))));
            if interactive && sortable {
                let column_index = column;
                inner = inner.on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                    let state = this.interactive_states.entry(node_id).or_default();
                    state.table_sort = Some(match state.table_sort {
                        Some((current, ascending)) if current == column_index => {
                            (column_index, !ascending)
                        }
                        _ => (column_index, true),
                    });
                    cx.notify();
                }));
            }
            header_cells.push(TableHead::new().child(inner.into_any_element()));
        }

        let mut body_rows: Vec<TableRow> = Vec::new();
        for (display_index, actual_index) in order.iter().enumerate() {
            let row = &rows[*actual_index];
            let row_selected = selected_rows.contains(actual_index);
            let mut cells: Vec<TableCell> = Vec::new();
            if multi {
                let mut check = Checkbox::new(("trow_chk", elem_hash ^ actual_index.wrapping_mul(71)))
                    .checked(row_selected);
                if interactive {
                    let row_index = *actual_index;
                    check = check.on_click(cx.listener(move |this, _checked: &bool, _window, cx| {
                        let state = this.interactive_states.entry(node_id).or_default();
                        if !state.table_selected.remove(&row_index) {
                            state.table_selected.insert(row_index);
                        }
                        cx.notify();
                    }));
                }
                cells.push(TableCell::new().child(check.into_any_element()));
            }
            for (column, cell) in row.iter().enumerate() {
                let mut cell_div = div()
                    .id(("td", elem_hash ^ display_index.wrapping_mul(131) ^ column.wrapping_mul(17)))
                    .child(
                        Label::new(cell.clone()).id((
                            "tdlbl",
                            elem_hash ^ display_index.wrapping_mul(131) ^ column.wrapping_mul(17),
                        )),
                    );
                if interactive {
                    let row_index = *actual_index;
                    cell_div = cell_div.on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        let state = this.interactive_states.entry(node_id).or_default();
                        if state.table_selected.contains(&row_index) && !multi {
                            state.table_selected.clear();
                        } else if multi {
                            if !state.table_selected.remove(&row_index) {
                                state.table_selected.insert(row_index);
                            }
                        } else {
                            state.table_selected.clear();
                            state.table_selected.insert(row_index);
                        }
                        cx.notify();
                    }));
                }
                cells.push(TableCell::new().child(cell_div.into_any_element()));
            }
            body_rows.push(TableRow::new().children(cells));
        }

        let table = Table::new()
            .child(TableHeader::new().child(TableRow::new().children(header_cells)))
            .child(TableBody::new().children(body_rows));
        let _ = zoom;
        let _ = th;
        table.into_any_element()
    }

    fn render_chart(
        &mut self,
        node: &Node,
        th: &StudioTheme,
        tokens: &DesignTokens,
        zoom: f32,
        override_text: Option<&str>,
    ) -> AnyElement {
        let props = &node.props;
        let title = override_text.unwrap_or(props.title.as_str()).to_string();
        let description = props.description.clone();
        let values: Vec<f32> = props.chart_values.clone();
        let labels: Vec<String> = props.chart_labels.clone();
        let kind = props.chart_kind.as_str();

        let mut chart = v_flex().w_full().size_full().gap(px(6.0 * zoom));
        if !title.trim().is_empty() {
            chart = chart.child(
                div()
                    .text_size(px(resolve_len(tokens, "font.md", 14.0) * zoom))
                    .font_weight(FontWeight(600.0))
                    .text_color(th.fg_primary)
                    .child(title),
            );
        }
        if !description.trim().is_empty() {
            chart = chart.child(
                div()
                    .text_size(px(resolve_len(tokens, "font.sm", 12.0) * zoom))
                    .text_color(th.fg_muted)
                    .child(description),
            );
        }
        if values.is_empty() {
            chart = chart.child(
                div()
                    .py(px(24.0 * zoom))
                    .text_color(th.fg_muted)
                    .text_size(px(12.0 * zoom))
                    .child("No chart data"),
            );
        } else {
            let max_value = values
                .iter()
                .copied()
                .fold(0.0_f32, f32::max)
                .max(1.0);
            if kind == "bar" {
                let mut bars: Vec<AnyElement> = Vec::new();
                for (index, value) in values.iter().enumerate() {
                    let height = (10.0 + (value.max(0.0) / max_value) * 88.0).clamp(6.0, 120.0) * zoom;
                    bars.push(
                        div()
                            .flex_1()
                            .h(px(height))
                            .rounded(px(4.0 * zoom))
                            .bg(th.charts[index % 5])
                            .into_any_element(),
                    );
                }
                chart = chart.child(
                    h_flex()
                        .w_full()
                        .flex_1()
                        .min_h(px(60.0 * zoom))
                        .items_end()
                        .gap(px(6.0 * zoom))
                        .children(bars),
                );
            } else {
                let color = th.charts[0];
                let area = kind == "area";
                let series = values.clone();
                let canvas_el = canvas(
                    |bounds, _, _| bounds,
                    move |bounds, _, window, _cx| {
                        let w = bounds.size.width.as_f32();
                        let h = bounds.size.height.as_f32();
                        if series.is_empty() || w <= 1.0 || h <= 1.0 {
                            return;
                        }
                        let max = series
                            .iter()
                            .copied()
                            .fold(0.0_f32, f32::max)
                            .max(1.0);
                        let step_x = if series.len() > 1 {
                            w / (series.len() - 1) as f32
                        } else {
                            0.0
                        };
                        let x_at = |i: usize| bounds.origin.x + px(step_x * i as f32);
                        let y_at = |v: f32| {
                            bounds.origin.y + px(h - 6.0 - (v.max(0.0) / max) * (h - 16.0))
                        };
                        if area {
                            let mut fill = PathBuilder::fill();
                            fill.move_to(point(bounds.origin.x, bounds.origin.y + px(h)));
                            for (i, v) in series.iter().enumerate() {
                                fill.line_to(point(x_at(i), y_at(*v)));
                            }
                            fill.line_to(point(bounds.origin.x + px(w), bounds.origin.y + px(h)));
                            fill.close();
                            if let Ok(path) = fill.build() {
                                window.paint_path(path, color.opacity(0.2));
                            }
                        }
                        let mut line = PathBuilder::stroke(px(2.0));
                        for (i, v) in series.iter().enumerate() {
                            if i == 0 {
                                line.move_to(point(x_at(i), y_at(*v)));
                            } else {
                                line.line_to(point(x_at(i), y_at(*v)));
                            }
                        }
                        if let Ok(path) = line.build() {
                            window.paint_path(path, color);
                        }
                    },
                )
                .size_full()
                .min_h(px(90.0 * zoom));
                chart = chart.child(
                    div()
                        .w_full()
                        .flex_1()
                        .min_h(px(90.0 * zoom))
                        .child(canvas_el),
                );
            }
            if !labels.is_empty() {
                let mut label_els: Vec<AnyElement> = Vec::new();
                for (index, label) in labels.iter().enumerate() {
                    label_els.push(
                        div()
                            .flex_1()
                            .text_size(px(10.0 * zoom))
                            .text_color(if index % 2 == 0 { th.fg_muted } else { th.fg_secondary })
                            .child(label.clone())
                            .into_any_element(),
                    );
                }
                chart = chart.child(h_flex().w_full().gap(px(4.0 * zoom)).children(label_els));
            }
        }
        chart.into_any_element()
    }
}

fn is_text_editable_kind(kind: NodeKind) -> bool {
    matches!(
        kind,
        NodeKind::Label | NodeKind::Heading | NodeKind::Text | NodeKind::Button | NodeKind::IconButton
    )
}

pub fn inline_text_prop(kind: NodeKind) -> &'static str {
    match kind {
        NodeKind::Label | NodeKind::Heading | NodeKind::Text | NodeKind::Button | NodeKind::IconButton => {
            "label"
        }
        NodeKind::Card | NodeKind::Alert | NodeKind::Dialog | NodeKind::Notification | NodeKind::Popover | NodeKind::Chart => {
            "title"
        }
        NodeKind::Badge | NodeKind::Checkbox | NodeKind::Switch | NodeKind::Select => "label",
        _ => "label",
    }
}

pub(crate) fn node_widget_meta(node: &Node) -> String {
    let p = &node.props;
    let mut parts: Vec<String> = Vec::new();
    match node.kind {
        NodeKind::Button | NodeKind::IconButton => {
            parts.push(p.size.as_str().to_string());
            if !p.variant.is_empty() {
                parts.push(p.variant.clone());
            }
        }
        NodeKind::Badge => parts.push(p.variant.clone()),
        NodeKind::Icon => parts.push(p.icon.clone().unwrap_or_else(|| "none".to_string())),
        NodeKind::Input | NodeKind::Textarea | NodeKind::Select | NodeKind::NumberInput | NodeKind::DatePicker => {
            parts.push(p.size.as_str().to_string());
        }
        _ => {}
    }
    if parts.is_empty() {
        node.name.clone()
    } else {
        parts.join(" · ")
    }
}

fn caption_element(label: &str, th: &StudioTheme, zoom: f32) -> AnyElement {
    div()
        .text_size(px(12.0 * zoom))
        .font_weight(FontWeight(500.0))
        .text_color(th.fg_secondary)
        .child(label.to_string())
        .into_any_element()
}

fn field_box(th: &StudioTheme) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .px(px(12.0))
        .h(px(34.0))
        .w_full()
        .rounded(th.radius_md)
        .bg(th.bg_surface)
        .border_1()
        .border_color(th.border)
}

fn static_input_box(props: &Props, th: &StudioTheme, zoom: f32, _elem_hash: usize) -> AnyElement {
    let mut row = field_box(th)
        .h(px(34.0 * zoom))
        .px(px(12.0 * zoom))
        .text_size(px(13.0 * zoom));
    if let Some(icon) = props.icon.as_deref() {
        row = row.child(
            Icon::new(icon_or_default(Some(icon)))
                .small()
                .text_color(th.fg_muted),
        );
    }
    if props.value.trim().is_empty() {
        row = row.child(div().text_color(th.fg_muted).child(props.placeholder.clone()));
    } else if props.password {
        row = row
            .text_color(th.fg_primary)
            .child("•".repeat(props.value.chars().count().min(18)));
    } else {
        row = row.text_color(th.fg_primary).child(props.value.clone());
    }
    row.into_any_element()
}

fn static_textarea_box(props: &Props, th: &StudioTheme, zoom: f32) -> AnyElement {
    let has_value = !props.value.trim().is_empty();
    let text = if has_value {
        props.value.clone()
    } else {
        props.placeholder.clone()
    };
    v_flex()
        .w_full()
        .min_h(px(64.0 * zoom))
        .flex_1()
        .p(px(10.0 * zoom))
        .rounded(th.radius_md)
        .bg(th.bg_surface)
        .border_1()
        .border_color(th.border)
        .text_size(px(13.0 * zoom))
        .text_color(if has_value { th.fg_primary } else { th.fg_muted })
        .child(text)
        .into_any_element()
}

fn static_select_box(props: &Props, th: &StudioTheme, zoom: f32) -> AnyElement {
    let selected = if props.options.is_empty() {
        None
    } else {
        props.options.get(props.selected_index.min(props.options.len() - 1))
    };
    let text = match selected {
        Some(option) if !option.label.is_empty() => option.label.clone(),
        Some(option) => option.value.clone(),
        None => props.placeholder.clone(),
    };
    let color = if selected.is_some() { th.fg_primary } else { th.fg_muted };
    field_box(th)
        .h(px(34.0 * zoom))
        .px(px(12.0 * zoom))
        .justify_between()
        .text_size(px(13.0 * zoom))
        .text_color(color)
        .child(text)
        .child(Icon::new(IconName::ChevronDown).small().text_color(th.fg_muted))
        .into_any_element()
}

fn static_date_box(props: &Props, th: &StudioTheme, zoom: f32) -> AnyElement {
    let has_value = !props.value.trim().is_empty();
    let text = if has_value {
        props.value.clone()
    } else {
        props.placeholder.clone()
    };
    field_box(th)
        .h(px(34.0 * zoom))
        .px(px(12.0 * zoom))
        .text_size(px(13.0 * zoom))
        .text_color(if has_value { th.fg_primary } else { th.fg_muted })
        .child(Icon::new(IconName::Calendar).small().text_color(th.fg_muted))
        .child(text)
        .into_any_element()
}
