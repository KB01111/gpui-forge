//! Center stage: pannable/zoomable workspace with live native artboards,
//! design-mode selection affordances, the state matrix strip and overlays.

use crate::inspector::{chip_button, cta_button};
use crate::renderer::{inline_text_prop, RenderCtx};
use crate::state::{key_id, ForgeApp, InlineEditState, PreviewMode, ViewportPreset};
use crate::theme::{studio_input, StudioTheme};
use forge_core::patch::PatchOp;
use forge_core::{Node, NodeKind, UiState};
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::label::Label;
use gpui_kit::component::{h_flex, v_flex, Sizable as _};
use gpui_kit::*;
use uuid::Uuid;

fn cancel_button(id: &'static str, th: &StudioTheme, cx: &App) -> Button {
    Button::new(id)
        .custom(
            ButtonCustomVariant::new(cx)
                .foreground(th.fg_secondary)
                .hover_foreground(th.fg_primary)
                .hover(th.bg_muted)
                .active(th.bg_muted),
        )
        .small()
        .rounded(th.radius_sm)
        .label("Cancel")
}

pub fn state_label(state: UiState) -> &'static str {
    match state {
        UiState::Default => "Default",
        UiState::Hover => "Hover",
        UiState::Active => "Active",
        UiState::Disabled => "Disabled",
        UiState::Loading => "Loading",
        UiState::Empty => "Empty",
        UiState::Error => "Error",
    }
}

impl ForgeApp {
    pub(crate) fn artboard_size(&self, window: &Window) -> (f32, f32) {
        if let Some((width, height)) = self.viewport.fixed_size() {
            return (width, height);
        }
        if self.viewport == ViewportPreset::Custom {
            return (self.custom_size.0.clamp(200.0, 2400.0), self.custom_size.1.clamp(160.0, 1800.0));
        }
        let vs = window.viewport_size();
        let vw = vs.width.as_f32();
        let vh = vs.height.as_f32();
        let left = if self.left_collapsed { 0.0 } else { 296.0 };
        let right = if self.right_collapsed { 0.0 } else { 340.0 };
        let bottom = if self.bottom_collapsed { 34.0 } else { 252.0 };
        let avail_w = (vw - left - right - 72.0).clamp(420.0, 1440.0);
        let selection = if self.mode == PreviewMode::Design { 32.0 } else { 0.0 };
        let matrix = if self.show_state_matrix { 236.0 } else { 0.0 };
        let avail_h = (vh - 34.0 - 36.0 - 28.0 - bottom - 56.0 - selection - matrix).clamp(220.0, 960.0);
        (avail_w, avail_h)
    }

    pub(crate) fn render_center_canvas(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let th = self.theme();
        let mut col = v_flex().flex_1().min_w_0().min_h_0().size_full();
        if self.mode == PreviewMode::Design {
            let toolbar = self.render_selection_toolbar(&th, cx);
            col = col.child(toolbar);
        }
        col = col.child(self.render_canvas_stage(window, cx));
        if self.show_state_matrix {
            col = col.child(self.render_state_matrix(cx));
        }
        col.into_any_element()
    }

    fn render_canvas_stage(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme();
        let tokens = self.project.tokens.clone();
        let mode = self.theme_mode;
        let doc = self.active_doc().clone();
        let active_component = self.active_component;
        let component_count = self.project.components.len();
        let zoom = self.zoom;
        let (logical_w, logical_h) = self.artboard_size(window);
        let frame_w = (logical_w * zoom).max(180.0);
        let frame_h = (logical_h * zoom).max(120.0);
        let viewport_ctx = RenderCtx::root(self.mode, self.preview_state, true, zoom);
        let tree = self.render_tree(&doc.root, &tokens, mode, &viewport_ctx, cx);
        let _ = active_component;
        let _ = component_count;

        let dot_color = th.border;
        let dot_step = (24.0 * zoom.clamp(0.6, 1.6)).clamp(14.0, 40.0);
        let grid = canvas(
            |bounds, _, _| bounds,
            move |bounds, _, window, _cx| {
                let w = bounds.size.width.as_f32();
                let h = bounds.size.height.as_f32();
                if w <= 0.0 || h <= 0.0 {
                    return;
                }
                let mut path = PathBuilder::fill();
                let mut y = dot_step * 0.5;
                while y < h {
                    let mut x = dot_step * 0.5;
                    while x < w {
                        let ox = bounds.origin.x + px(x);
                        let oy = bounds.origin.y + px(y);
                        path.move_to(point(ox, oy));
                        path.line_to(point(ox + px(2.0), oy));
                        path.line_to(point(ox + px(2.0), oy + px(2.0)));
                        path.line_to(point(ox, oy + px(2.0)));
                        path.close();
                        x += dot_step;
                    }
                    y += dot_step;
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, dot_color.opacity(0.5));
                }
            },
        )
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full();

        let mode_badge = if self.mode == PreviewMode::Design {
            "Design mode · click to select · Shift+click selects parent · double-click edits text"
        } else {
            "Interactive mode · widgets are live · press Ctrl+P or Reset to return"
        };

        let artboard = v_flex()
            .relative()
            .left(self.pan.x)
            .top(self.pan.y)
            .gap(px(8.0))
            .child(
                h_flex()
                    .w(px(frame_w))
                    .justify_between()
                    .items_center()
                    .child(
                        Label::new(format!(
                            "{}  ·  {:.0}×{:.0}  ·  {}%",
                            doc.name,
                            logical_w,
                            logical_h,
                            (zoom * 100.0).round() as i32
                        ))
                        .text_size(px(12.0))
                        .font_weight(FontWeight(500.0))
                        .text_color(th.fg_secondary),
                    )
                    .child(
                        Label::new(if self.preview_state == UiState::Default {
                            mode_badge.to_string()
                        } else {
                            format!("Simulating {} state", state_label(self.preview_state))
                        })
                        .text_size(px(11.0))
                        .text_color(th.fg_muted),
                    ),
            )
            .child(
                div()
                    .w(px(frame_w))
                    .h(px(frame_h))
                    .rounded(th.radius_lg)
                    .border_1()
                    .border_color(th.border)
                    .bg(th.bg_elevated)
                    .shadow_md()
                    .overflow_hidden()
                    .font_family(tokens.typography.sans_family.clone())
                    .child(tree),
            );

        let mut overlays: Vec<AnyElement> = Vec::new();
        if let Some(edit) = self.render_inline_edit(&th, cx) {
            overlays.push(edit);
        }
        if let Some(dialog) = self.render_interactive_dialog(&th, cx) {
            overlays.push(dialog);
        }

        div()
            .id("forge_canvas")
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .bg(th.bg_canvas)
            .child(grid)
            .child(artboard)
            .children(overlays)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    if this.mode != PreviewMode::Design {
                        return;
                    }
                    this.focus_handle.focus(window, cx);
                    this.panning = Some((event.position, this.pan));
                    this.drag_hover_node = None;
                    if this.selected.is_some() {
                        this.selected = None;
                        this.hovered = None;
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _window, cx| {
                if let Some((start, start_pan)) = this.panning {
                    if event.pressed_button == Some(MouseButton::Left) {
                        let dx = event.position.x - start.x;
                        let dy = event.position.y - start.y;
                        this.pan = start_pan + point(dx, dy);
                        cx.notify();
                    } else {
                        this.panning = None;
                    }
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _event: &MouseUpEvent, _window, cx| {
                if this.panning.take().is_some() {
                    cx.notify();
                }
            }))
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _window, cx| {
                if event.modifiers.control || event.modifiers.platform {
                    let lines = match event.delta {
                        ScrollDelta::Lines(delta) => delta.y,
                        ScrollDelta::Pixels(delta) => delta.y.as_f32() / 40.0,
                    };
                    let factor = (1.0 + lines * 0.08).clamp(0.82, 1.22);
                    this.zoom = (this.zoom * factor).clamp(0.5, 2.0);
                } else {
                    let (dx, dy) = match event.delta {
                        ScrollDelta::Lines(delta) => (px(delta.x * 32.0), px(delta.y * 32.0)),
                        ScrollDelta::Pixels(delta) => (delta.x, delta.y),
                    };
                    this.pan += point(dx, dy);
                }
                cx.notify();
            }))
            .into_any_element()
    }

    fn render_state_matrix(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme();
        let tokens = self.project.tokens.clone();
        let mode = self.theme_mode;
        let doc = self.active_doc().clone();
        let states = [
            UiState::Default,
            UiState::Hover,
            UiState::Disabled,
            UiState::Loading,
            UiState::Error,
        ];
        let mut cards: Vec<AnyElement> = Vec::new();
        for (index, state) in states.iter().enumerate() {
            let ctx = RenderCtx {
                is_root: true,
                parent_dir: forge_core::FlexDirection::Column,
                zoom: 0.52,
                mode: PreviewMode::Design,
                simulate: *state,
                selectable: false,
                inline_stack: Vec::new(),
                salt: 101 + index,
            };
            let tree = self.render_tree(&doc.root, &tokens, mode, &ctx, cx);
            cards.push(
                v_flex()
                    .gap(px(6.0))
                    .child(
                        Label::new(state_label(*state))
                            .id(("matrix_state", index))
                            .text_size(px(12.0))
                            .font_weight(FontWeight(500.0))
                            .text_color(th.fg_secondary),
                    )
                    .child(
                        div()
                            .w(px(300.0))
                            .h(px(186.0))
                            .rounded(th.radius_md)
                            .overflow_hidden()
                            .border_1()
                            .border_color(th.border)
                            .bg(th.bg_elevated)
                            .font_family(tokens.typography.sans_family.clone())
                            .child(tree),
                    )
                    .into_any_element(),
            );
        }
        v_flex()
            .flex_none()
            .w_full()
            .h(px(236.0))
            .bg(th.bg_surface)
            .border_t_1()
            .border_color(th.border)
            .child(
                h_flex()
                    .px(px(12.0))
                    .py(px(8.0))
                    .items_center()
                    .justify_between()
                    .child(
                        Label::new(format!("State matrix · {}", doc.name))
                            .text_size(px(12.5))
                            .font_weight(FontWeight(600.0))
                            .text_color(th.fg_secondary),
                    )
                    .child(
                        Label::new("Side-by-side native artboards for the selected component")
                            .text_size(px(11.0))
                            .text_color(th.fg_muted),
                    ),
            )
            .child(
                div()
                    .id("state_matrix_scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_x_scroll()
                    .px(px(12.0))
                    .pb(px(10.0))
                    .child(h_flex().gap(px(12.0)).items_start().children(cards)),
            )
            .into_any_element()
    }

    fn render_inline_edit(&mut self, th: &StudioTheme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let edit = self.inline_edit.as_ref()?;
        let entity = edit.input.clone();
        Some(
            div()
                .absolute()
                .top(px(14.0))
                .left(px(0.0))
                .right(px(0.0))
                .flex()
                .justify_center()
                .child(
                    h_flex()
                        .gap(px(10.0))
                        .items_center()
                        .px(px(14.0))
                        .py(px(10.0))
                        .rounded(th.radius_lg)
                        .bg(th.bg_elevated)
                        .border_1()
                        .border_color(th.border_strong)
                        .shadow_lg()
                        .child(
                            Label::new("Edit text")
                                .text_size(px(12.0))
                                .text_color(th.fg_muted),
                        )
                        .child(div().w(px(340.0)).child(studio_input(&entity, th)))
                        .child(cta_button(
                            key_id("inline_apply"),
                            None,
                            "Apply",
                            true,
                            th,
                            cx,
                            move |this, _w, cx| {
                                this.commit_inline_edit(cx);
                            },
                        ))
                        .child(
                            cancel_button("inline_cancel", th, cx).on_click(cx.listener(
                                |this, _: &ClickEvent, _window, cx| {
                                    this.inline_edit = None;
                                    cx.notify();
                                },
                            )),
                        ),
                )
                .into_any_element(),
        )
    }

    fn render_interactive_dialog(&mut self, th: &StudioTheme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let dialog_id = self.interactive_dialog?;
        let node = self.active_doc().find_node(dialog_id).cloned()?;
        let is_popover = node.kind == NodeKind::Popover;
        let title = if node.props.title.trim().is_empty() {
            if is_popover {
                "Popover".to_string()
            } else {
                "Dialog".to_string()
            }
        } else {
            node.props.title.clone()
        };
        let body = node.props.label.clone();
        let description = node.props.description.clone();
        let mut card = v_flex()
            .w(px(if is_popover { 340.0 } else { 440.0 }))
            .gap(px(12.0))
            .p(px(20.0))
            .rounded(th.radius_lg)
            .bg(th.bg_elevated)
            .border_1()
            .border_color(th.border_strong)
            .shadow_lg()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_this, _event: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                }),
            )
            .child(
                Label::new(title)
                    .text_size(px(17.0))
                    .font_weight(FontWeight(600.0))
                    .text_color(th.fg_primary),
            );
        if !body.trim().is_empty() {
            card = card.child(
                div()
                    .text_size(px(13.0))
                    .text_color(th.fg_secondary)
                    .child(body),
            );
        }
        if !description.trim().is_empty() {
            card = card.child(
                div()
                    .text_size(px(12.0))
                    .text_color(th.fg_muted)
                    .child(description),
            );
        }
        card = card.child(
            h_flex()
                .justify_end()
                .gap(px(8.0))
                .child(
                    cancel_button("dialog_secondary", th, cx).on_click(cx.listener(
                        |this, _: &ClickEvent, _window, cx| {
                            this.interactive_dialog = None;
                            cx.notify();
                        },
                    )),
                )
                .child(cta_button(
                    key_id("dialog_primary"),
                    None,
                    if is_popover { "Got it" } else { "Confirm" },
                    true,
                    th,
                    cx,
                    move |this, _window, cx| {
                        this.interactive_dialog = None;
                        this.toast_success("Dialog action confirmed (wire on_click in exported Rust)", cx);
                    },
                )),
        );
        Some(
            div()
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .right(px(0.0))
                .bottom(px(0.0))
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x0000_0080))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _event: &MouseDownEvent, window, cx| {
                        this.interactive_dialog = None;
                        this.focus_handle.focus(window, cx);
                        cx.notify();
                        cx.stop_propagation();
                    }),
                )
                .child(card)
                .into_any_element(),
        )
    }

    pub(crate) fn open_inline_edit(&mut self, node_id: Uuid, window: &mut Window, cx: &mut Context<Self>) {
        let Some(node) = self.active_doc().find_node(node_id).cloned() else {
            return;
        };
        let prop = inline_text_prop(node.kind);
        let current = match prop {
            "title" => node.props.title.clone(),
            "trigger_label" => node.props.trigger_label.clone(),
            _ => node.props.label.clone(),
        };
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Edit text…")
                .default_value(current)
        });
        let sub = cx.subscribe_in(
            &input,
            window,
            |this: &mut ForgeApp, _entity, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.commit_inline_edit(cx);
                }
            },
        );
        input.update(cx, |state, cx| {
            state.focus(window, cx);
        });
        self.inline_edit = Some(InlineEditState {
            node_id,
            prop,
            input,
            _subscription: sub,
        });
        cx.notify();
    }

    pub(crate) fn commit_inline_edit(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.inline_edit.take() else {
            return;
        };
        let value = edit.input.read(cx).value().to_string();
        let prop_key = edit.prop;
        self.edit_active(
            vec![PatchOp::UpdateProps {
                node_id: edit.node_id,
                props: serde_json::json!({ prop_key: value }),
            }],
            "Edit text",
            cx,
        );
        cx.notify();
    }

    /// Helper used by the Inspector & canvas to look up the current text field
    /// path for inline editing of common nodes.
    #[allow(dead_code)]
    pub(crate) fn node_inline_value(node: &Node) -> String {
        node.props.label.clone()
    }
}

impl ForgeApp {
    pub(crate) fn render_selection_toolbar(
        &mut self,
        th: &StudioTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut left = h_flex().gap(px(4.0)).items_center();
        let mut right_text: Option<String> = None;
        let selected = self.selected;
        let selected_node = selected.and_then(|id| self.active_doc().find_node(id).cloned());
        if let Some(node) = selected_node {
            let meta = crate::renderer::node_widget_meta(&node);
            let tag = format!(
                "{} · {}",
                forge_core::registry::spec(node.kind).display_name,
                meta
            );
            left = left.child(
                div()
                    .px(px(8.0))
                    .py(px(3.0))
                    .rounded(th.radius_sm)
                    .bg(th.accent)
                    .text_color(th.fg_on_accent)
                    .text_size(px(11.0))
                    .font_weight(FontWeight(600.0))
                    .child(tag),
            );
            let node_id = node.id;
            let actions: [(&'static str, &'static str); 5] = [
                ("AI refine", "ai"),
                ("Duplicate", "dup"),
                ("Wrap in VStack", "wrapv"),
                ("Wrap in HStack", "wraph"),
                ("Delete", "del"),
            ];
            for (label, action) in actions {
                let key = key_id(&format!("sel_tool_{node_id}_{action}"));
                left = left.child(chip_button(
                    key,
                    label,
                    false,
                    true,
                    th,
                    cx,
                    move |this, window, cx| {
                        this.selected = Some(node_id);
                        match action {
                            "ai" => this.focus_ai_for_selection(window, cx),
                            "dup" => this.duplicate_selected(cx),
                            "wrapv" => this.wrap_selected(NodeKind::VStack, cx),
                            "wraph" => this.wrap_selected(NodeKind::HStack, cx),
                            "del" => this.delete_selected(cx),
                            _ => {}
                        }
                    },
                ));
            }
        } else {
            left = left.child(
                div()
                    .text_size(px(11.5))
                    .text_color(th.fg_muted)
                    .child("No selection · click a widget on the canvas"),
            );
        }
        if let Some(hovered) = self.hovered {
            if self.selected != Some(hovered) {
                if let Some(node) = self.active_doc().find_node(hovered).cloned() {
                    let meta = crate::renderer::node_widget_meta(&node);
                    right_text = Some(format!(
                        "Hover · {} · {}",
                        forge_core::registry::spec(node.kind).display_name,
                        meta
                    ));
                }
            }
        }
        let right = match right_text {
            Some(text) => div()
                .text_size(px(11.0))
                .text_color(th.fg_secondary)
                .child(text)
                .into_any_element(),
            None => div().child("").into_any_element(),
        };
        h_flex()
            .w_full()
            .flex_none()
            .min_h(px(32.0))
            .px(px(12.0))
            .py(px(4.0))
            .gap(px(10.0))
            .items_center()
            .justify_between()
            .bg(th.bg_canvas)
            .child(left)
            .child(right)
            .into_any_element()
    }
}
