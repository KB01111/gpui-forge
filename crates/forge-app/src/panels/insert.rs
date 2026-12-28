//! Insert Palette: categorized native gpui-kit widgets, drag or click to insert.

use crate::state::{icon_or_default, key_id, DragGhost, ForgeApp, InsertDrag};
use gpui_kit::component::label::Label;
use gpui_kit::component::{h_flex, v_flex, Icon};
use gpui_kit::*;
use forge_core::registry::{specs_in, RegistryCategory};

impl ForgeApp {
    pub(crate) fn render_insert_palette(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let th = self.theme();
        let mut sections: Vec<AnyElement> = Vec::new();
        for category in RegistryCategory::ALL {
            let mut items: Vec<AnyElement> = Vec::new();
            for spec in specs_in(*category) {
                let kind = spec.kind;
                let name = spec.display_name;
                let icon = icon_or_default(Some(spec.icon));
                let ghost_label = format!("+ {}", spec.display_name);
                let item = v_flex()
                    .id(("pal_item", key_id(kind.as_str())))
                    .w(px(82.0))
                    .h(px(62.0))
                    .gap(px(4.0))
                    .items_center()
                    .justify_center()
                    .rounded(th.radius_sm)
                    .border_1()
                    .border_color(th.border)
                    .cursor_pointer()
                    .hover(move |style| style.bg(th.bg_muted).border_color(th.border_strong))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        this.insert_node(kind, None, cx);
                    }))
                    .on_drag(
                        InsertDrag { kind },
                        move |_drag: &InsertDrag, _offset, _window, cx| {
                            let label = ghost_label.clone();
                            cx.new(|_| DragGhost { label })
                        },
                    )
                    .child(Icon::new(icon).size(px(18.0)).text_color(th.fg_secondary))
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(th.fg_secondary)
                            .child(name),
                    );
                items.push(item.into_any_element());
            }
            sections.push(
                v_flex()
                    .w_full()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_weight(FontWeight(600.0))
                            .text_color(th.fg_muted)
                            .child(category.label().to_string()),
                    )
                    .child(h_flex().flex_wrap().gap(px(5.0)).children(items))
                    .into_any_element(),
            );
        }
        let count = forge_core::NodeKind::ALL.len();
        div()
            .id("insert_scroll")
            .size_full()
            .overflow_y_scroll()
            .child(
                v_flex()
                    .w_full()
                    .p(px(10.0))
                    .gap(px(12.0))
                    .child(
                        Label::new(format!("Click to insert or drag onto the canvas · {count} widgets"))
                            .text_size(px(11.0))
                            .text_color(th.fg_muted),
                    )
                    .children(sections),
            )
            .into_any_element()
    }
}
