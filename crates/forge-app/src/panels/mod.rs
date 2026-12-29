pub mod components;
pub mod insert;
pub mod layers;
pub mod tokens;

use crate::state::{key_id, ForgeApp, LeftTab};
use crate::theme::StudioTheme;
use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex, Icon};
use gpui_kit::*;

impl ForgeApp {
    pub(crate) fn render_left_dock(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme();
        let tabs: [(LeftTab, &'static str, IconName); 4] = [
            (LeftTab::Components, "Components", IconName::Component),
            (LeftTab::Layers, "Layers", IconName::ListTree),
            (LeftTab::Tokens, "Tokens", IconName::SlidersHorizontal),
            (LeftTab::Insert, "Insert", IconName::Plus),
        ];
        let mut tab_row = h_flex()
            .w_full()
            .items_center()
            .flex_wrap()
            .gap(px(1.0))
            .px(px(4.0))
            .py(px(8.0));
        for (tab, label, icon) in tabs {
            let selected = self.left_tab == tab;
            let bg = if selected {
                th.bg_accent
            } else {
                StudioTheme::transparent()
            };
            let fg = if selected { th.fg_primary } else { th.fg_muted };
            tab_row = tab_row.child(
                div()
                    .id(("ltab", key_id(label)))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(3.0))
                    .px(px(5.0))
                    .py(px(5.0))
                    .rounded(th.radius_sm)
                    .bg(bg)
                    .cursor_pointer()
                    .hover(move |style| {
                        if selected {
                            style
                        } else {
                            style.bg(th.bg_muted).text_color(th.fg_secondary)
                        }
                    })
                    .text_color(fg)
                    .text_size(px(11.5))
                    .font_weight(if selected {
                        FontWeight(600.0)
                    } else {
                        FontWeight(450.0)
                    })
                    .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        this.left_tab = tab;
                        cx.notify();
                    }))
                    .child(Icon::new(icon).size(px(12.0)).text_color(fg))
                    .child(label),
            );
        }
        let body = match self.left_tab {
            LeftTab::Components => self.render_components_panel(window, cx),
            LeftTab::Layers => self.render_layers_panel(window, cx),
            LeftTab::Tokens => self.render_tokens_panel(window, cx),
            LeftTab::Insert => self.render_insert_palette(window, cx),
        };
        v_flex()
            .h_full()
            .w_full()
            .min_w_0()
            .bg(th.bg_surface)
            .child(tab_row)
            .child(div().flex_1().min_h_0().w_full().child(body))
            .into_any_element()
    }
}
