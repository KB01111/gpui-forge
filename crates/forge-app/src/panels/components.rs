//! Components panel: project component library + starter templates.

use crate::inspector::chip_button;
use crate::state::{icon_or_default, key_id, ForgeApp};
use crate::theme::StudioTheme;
use forge_core::registry::spec;
use forge_core::templates::TEMPLATES;
use gpui_kit::component::label::Label;
use gpui_kit::component::{h_flex, v_flex, Icon};
use gpui_kit::*;

impl ForgeApp {
    pub(crate) fn render_components_panel(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let th = self.theme();
        let components = self.project.components.clone();
        let active = self.active_component;

        let mut rows: Vec<AnyElement> = Vec::new();
        for (index, component) in components.iter().enumerate() {
            let is_active = index == active;
            let name = component.name.clone();
            let description = component.description.clone();
            let node_count = component.node_count();
            let state_count = component.state_vars.len();
            let bg = if is_active {
                th.bg_accent
            } else {
                StudioTheme::transparent()
            };
            let fg = if is_active {
                th.fg_primary
            } else {
                th.fg_secondary
            };
            rows.push(
                div()
                    .id(("comp_row", key_id(&format!("comp_{name}_{index}"))))
                    .w_full()
                    .px(px(10.0))
                    .py(px(7.0))
                    .rounded(th.radius_sm)
                    .bg(bg)
                    .cursor_pointer()
                    .hover(move |style| style.bg(th.bg_muted))
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.switch_component(index, window, cx);
                    }))
                    .child(
                        v_flex()
                            .w_full()
                            .gap(px(2.0))
                            .child(
                                h_flex()
                                    .w_full()
                                    .justify_between()
                                    .items_center()
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight(500.0))
                                            .text_color(fg)
                                            .child(name),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(th.fg_muted)
                                            .child(format!("{node_count} nodes")),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(th.fg_muted)
                                    .child(if description.trim().is_empty() {
                                        format!("{} state vars · reusable component", state_count)
                                    } else {
                                        description
                                    }),
                            ),
                    )
                    .into_any_element(),
            );
        }

        let mut templates: Vec<AnyElement> = Vec::new();
        for info in TEMPLATES {
            let template_id = info.id;
            let icon = icon_or_default(Some(info.icon));
            let name = info.name.to_string();
            let description = info.description.to_string();
            templates.push(
                h_flex()
                    .w_full()
                    .gap(px(8.0))
                    .items_start()
                    .px(px(6.0))
                    .py(px(6.0))
                    .rounded(th.radius_sm)
                    .hover(move |style| style.bg(th.bg_muted))
                    .child(
                        div()
                            .size(px(28.0))
                            .flex_none()
                            .rounded(th.radius_sm)
                            .bg(th.bg_muted)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(Icon::new(icon).size(px(14.0)).text_color(th.fg_secondary)),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight(500.0))
                                    .text_color(th.fg_primary)
                                    .child(name),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(th.fg_muted)
                                    .child(description),
                            ),
                    )
                    .child(chip_button(
                        key_id(&format!("tpl_add_{template_id}")),
                        "Add",
                        false,
                        true,
                        &th,
                        cx,
                        move |this, _w, cx| {
                            this.add_template(template_id, cx);
                        },
                    ))
                    .into_any_element(),
            );
        }

        let _ = window;
        div()
            .id("components_scroll")
            .size_full()
            .overflow_y_scroll()
            .child(
                v_flex()
                    .w_full()
                    .p(px(10.0))
                    .gap(px(10.0))
                    .child(
                        h_flex()
                            .w_full()
                            .justify_between()
                            .items_center()
                            .child(
                                Label::new(format!("Project components ({})", components.len()))
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight(600.0))
                                    .text_color(th.fg_muted),
                            )
                            .child(chip_button(
                                key_id("new_component"),
                                "+ New",
                                false,
                                true,
                                &th,
                                cx,
                                move |this, _w, cx| {
                                    this.new_empty_component(cx);
                                },
                            )),
                    )
                    .children(rows)
                    .child(div().w_full().h(px(1.0)).bg(th.border))
                    .child(
                        Label::new("Starter templates")
                            .text_size(px(11.5))
                            .font_weight(FontWeight(600.0))
                            .text_color(th.fg_muted),
                    )
                    .child(
                        Label::new("Drop in a production-ready layout, then refine it with AI or the Inspector.")
                            .text_size(px(11.0))
                            .text_color(th.fg_muted),
                    )
                    .children(templates)
                    .child(div().w_full().h(px(1.0)).bg(th.border))
                    .child(
                        Label::new("Registry")
                            .text_size(px(11.5))
                            .font_weight(FontWeight(600.0))
                            .text_color(th.fg_muted),
                    )
                    .child(
                        Label::new(format!(
                            "{} native gpui-kit widgets are available in the Insert palette and can be nested freely. Use ComponentRef to compose your own components inside others.",
                            forge_core::NodeKind::ALL.len()
                        ))
                        .text_size(px(11.0))
                        .text_color(th.fg_muted),
                    )
                    .child(
                        Label::new(format!(
                            "Active: {} ({})",
                            self.active_doc().name,
                            spec(self.active_doc().root.kind).display_name
                        ))
                        .text_size(px(11.0))
                        .text_color(th.fg_muted),
                    ),
            )
            .into_any_element()
    }
}
