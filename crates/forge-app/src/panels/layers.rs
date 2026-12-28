//! Layers panel: virtualized-style tree with drag reorder, visibility, lock,
//! rename (Inspector), duplicate and delete.

use crate::inspector::chip_button;
use crate::state::{icon_or_default, key_id, short_node_hash, DragGhost, ForgeApp, InsertDrag, LayerDrag};
use crate::theme::{studio_input, StudioTheme};
use forge_core::patch::PatchOp;
use forge_core::registry::spec;
use forge_core::Node;
use gpui_kit::assets::IconName;
use gpui_kit::component::label::Label;
use gpui_kit::component::{h_flex, v_flex, Icon};
use gpui_kit::*;
use uuid::Uuid;

fn collect_layer_rows(node: &Node, depth: usize, filter: &str, out: &mut Vec<(Node, usize)>) -> bool {
    let mut child_rows: Vec<(Node, usize)> = Vec::new();
    let mut child_matched = false;
    for child in &node.children {
        if collect_layer_rows(child, depth + 1, filter, &mut child_rows) {
            child_matched = true;
        }
    }
    let self_match = filter.is_empty()
        || node.name.to_lowercase().contains(filter)
        || node.kind.as_str().contains(filter)
        || node.props.label.to_lowercase().contains(filter);
    if self_match || child_matched {
        out.push((node.clone(), depth));
        out.extend(child_rows);
        true
    } else {
        false
    }
}

impl ForgeApp {
    pub(crate) fn render_layers_panel(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let th = self.theme();
        let doc = self.active_doc().clone();
        let root_id = doc.root.id;
        let filter = self.layers_filter_text.trim().to_lowercase();
        let mut rows_data: Vec<(Node, usize)> = Vec::new();
        collect_layer_rows(&doc.root, 0, &filter, &mut rows_data);
        let total_count = doc.node_count();
        let selected = self.selected;
        let filter_entity = self.layers_filter.clone();

        let mut rows: Vec<AnyElement> = Vec::new();
        for (node, depth) in rows_data {
            let node_id = node.id;
            let row_hash = short_node_hash(node_id);
            let is_selected = selected == Some(node_id);
            let is_root = node_id == root_id;
            let visible = node.visible;
            let locked = node.locked;
            let row_bg = if is_selected {
                th.bg_accent
            } else {
                StudioTheme::transparent()
            };
            let name_color = if !visible {
                th.fg_muted
            } else if is_selected {
                th.fg_primary
            } else {
                th.fg_secondary
            };
            let icon_name = icon_or_default(Some(spec(node.kind).icon));
            let ghost_label = format!("Move {}", node.name);
            let visible_next = !visible;
            let locked_next = !locked;
            let eye_icon = if visible { IconName::Eye } else { IconName::EyeOff };
            let eye_color = if visible { th.fg_muted } else { th.warning };
            let lock_color = if locked { th.fg_primary } else { th.fg_muted };

            let row = h_flex()
                .id(("layer", row_hash))
                .w_full()
                .pl(px(8.0 + 13.0 * depth as f32))
                .pr(px(4.0))
                .py(px(4.0))
                .gap(px(6.0))
                .items_center()
                .rounded(th.radius_sm)
                .bg(row_bg)
                .cursor_pointer()
                .hover(move |style| style.bg(th.bg_muted))
                .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                    this.select_node(Some(node_id), cx);
                }))
                .on_drag(
                    LayerDrag { node_id },
                    move |_drag: &LayerDrag, _offset, _window, cx| {
                        let label = ghost_label.clone();
                        cx.new(|_| DragGhost { label })
                    },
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
                .child(
                    Icon::new(icon_name)
                        .size(px(13.0))
                        .text_color(if is_selected {
                            th.fg_primary
                        } else {
                            th.fg_muted
                        }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(if is_selected {
                                    FontWeight(500.0)
                                } else {
                                    FontWeight(400.0)
                                })
                                .text_color(name_color)
                                .truncate()
                                .child(node.name.clone()),
                        ),
                )
                .child(
                    div()
                        .id(("eye", row_hash ^ 0x1111))
                        .px(px(4.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .hover(move |style| style.bg(th.bg_muted))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                            cx.stop_propagation();
                            this.edit_active_soft(
                                vec![PatchOp::UpdateNodeMeta {
                                    node_id,
                                    name: None,
                                    visible: Some(visible_next),
                                    locked: None,
                                }],
                                "Toggle visibility",
                                cx,
                            );
                        }))
                        .child(Icon::new(eye_icon).size(px(12.0)).text_color(eye_color)),
                )
                .child(
                    div()
                        .id(("lock", row_hash ^ 0x2222))
                        .px(px(4.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .hover(move |style| style.bg(th.bg_muted))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                            cx.stop_propagation();
                            this.edit_active_soft(
                                vec![PatchOp::UpdateNodeMeta {
                                    node_id,
                                    name: None,
                                    visible: None,
                                    locked: Some(locked_next),
                                }],
                                "Toggle lock",
                                cx,
                            );
                        }))
                        .child(
                            Icon::new(IconName::Lock)
                                .size(px(12.0))
                                .text_color(lock_color),
                        ),
                );
            let _ = is_root;
            rows.push(row.into_any_element());
        }

        if rows.is_empty() {
            rows.push(
                div()
                    .px(px(6.0))
                    .py(px(8.0))
                    .text_size(px(11.5))
                    .text_color(th.fg_muted)
                    .child("No layers match the filter")
                    .into_any_element(),
            );
        }

        let _ = window;
        v_flex()
            .size_full()
            .min_h_0()
            .w_full()
            .p(px(10.0))
            .gap(px(8.0))
            .child(div().w_full().child(studio_input(&filter_entity, &th)))
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(
                        Label::new(format!("{} nodes", total_count))
                            .text_size(px(11.0))
                            .text_color(th.fg_muted),
                    )
                    .child(
                        h_flex()
                            .gap(px(3.0))
                            .child(chip_button(
                                key_id("layers_root"),
                                "Root",
                                false,
                                true,
                                &th,
                                cx,
                                move |this, _w, cx| this.select_root(cx),
                            ))
                            .child(chip_button(
                                key_id("layers_dup"),
                                "Duplicate",
                                false,
                                self.selected.is_some(),
                                &th,
                                cx,
                                move |this, _w, cx| this.duplicate_selected(cx),
                            ))
                            .child(chip_button(
                                key_id("layers_del"),
                                "Delete",
                                false,
                                self.selected.is_some(),
                                &th,
                                cx,
                                move |this, _w, cx| this.delete_selected(cx),
                            )),
                    ),
            )
            .child(
                div()
                    .id("layers_scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .child(v_flex().w_full().gap(px(1.0)).children(rows)),
            )
            .child(
                Label::new("Drag a row onto a container to nest it, or onto a sibling to reorder. Drag from Insert to add new widgets.")
                    .text_size(px(11.0))
                    .text_color(th.fg_muted),
            )
            .into_any_element()
    }

    /// Helper used by panels to locate a node's parent (kept for future panels).
    #[allow(dead_code)]
    pub(crate) fn parent_of_active(&self, node_id: Uuid) -> Option<Uuid> {
        self.active_doc()
            .root
            .parent_of(node_id)
            .map(|(parent, _)| parent)
    }
}
