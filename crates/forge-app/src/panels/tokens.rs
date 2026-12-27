//! Tokens panel: visual Design System editor for colors, typography,
//! spacing and radii, with presets and JSON import/export.

use crate::inspector::chip_button;
use crate::state::{key_id, ForgeApp};
use crate::theme::color_to_hsla;
use forge_core::tokens::{preset_description, preset_label, semantic_color_label, PRESET_IDS};
use forge_core::tokens::SemanticColors;
use forge_core::Color;
use gpui_kit::component::input::Input;
use gpui_kit::component::label::Label;
use gpui_kit::component::{h_flex, v_flex, Icon, Sizable as _};
use gpui_kit::assets::IconName;
use gpui_kit::*;

impl ForgeApp {
    pub(crate) fn render_tokens_panel(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let th = self.theme();
        let tokens = self.project.tokens.clone();
        let mode = self.theme_mode;
        let mode_name = if mode.is_dark() { "dark" } else { "light" };
        let mode_label = if mode.is_dark() { "Dark" } else { "Light" };

        let mut body: Vec<AnyElement> = Vec::new();

        // Presets
        body.push(
            Label::new("PRESETS")
                .text_size(px(9.5))
                .font_weight(FontWeight(600.0))
                .text_color(th.fg_muted)
                .into_any_element(),
        );
        let mut preset_row = h_flex().flex_wrap().gap(px(3.0));
        for preset_id in PRESET_IDS {
            let selected = tokens.preset == *preset_id;
            preset_row = preset_row.child(chip_button(
                key_id(&format!("preset_{preset_id}")),
                preset_label(preset_id),
                selected,
                true,
                &th,
                cx,
                move |this, _w, cx| this.apply_preset(preset_id, cx),
            ));
        }
        body.push(preset_row.into_any_element());
        body.push(
            Label::new(preset_description(&tokens.preset))
                .text_size(px(9.5))
                .text_color(th.fg_muted)
                .into_any_element(),
        );
        body.push(
            h_flex()
                .gap(px(4.0))
                .child(chip_button(
                    key_id("tokens_import"),
                    "Import JSON",
                    false,
                    true,
                    &th,
                    cx,
                    move |this, _w, cx| this.import_tokens_json(cx),
                ))
                .child(chip_button(
                    key_id("tokens_export"),
                    "Export JSON",
                    false,
                    true,
                    &th,
                    cx,
                    move |this, _w, cx| this.export_tokens_json(cx),
                ))
                .into_any_element(),
        );
        body.push(div().w_full().h(px(1.0)).bg(th.border).into_any_element());

        // Semantic colors for active mode
        body.push(
            Label::new(format!(
                "SEMANTIC COLORS · {} PALETTE",
                mode_label.to_uppercase()
            ))
            .text_size(px(9.5))
            .font_weight(FontWeight(600.0))
            .text_color(th.fg_muted)
            .into_any_element(),
        );
        body.push(
            Label::new(format!(
                "Editing {} tokens updates every component on the canvas and the exported theme.rs instantly. Switch preview theme in the toolbar to edit the other palette.",
                mode_name
            ))
            .text_size(px(9.5))
            .text_color(th.fg_muted)
            .into_any_element(),
        );
        let entries: Vec<(&'static str, String)> = tokens
            .palette(mode)
            .entries()
            .into_iter()
            .map(|(key, value)| (key, value.to_string()))
            .collect();
        for (key, value) in entries {
            let field_key = format!("token.{mode_name}.{key}");
            let swatch = Color::parse_hex(&value)
                .map(color_to_hsla)
                .unwrap_or_else(|_| th.border);
            let entity = self.text_field(&field_key, &value, "#rrggbb", window, cx);
            let label = semantic_color_label(key);
            body.push(
                h_flex()
                    .w_full()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .size(px(14.0))
                            .flex_none()
                            .rounded(px(3.0))
                            .bg(swatch)
                            .border_1()
                            .border_color(th.border_strong),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(0.0))
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .font_weight(FontWeight(600.0))
                                    .text_color(th.fg_primary)
                                    .child(key.to_string()),
                            )
                            .child(
                                div()
                                    .text_size(px(9.0))
                                    .text_color(th.fg_muted)
                                    .child(label.to_string()),
                            ),
                    )
                    .child(div().w(px(84.0)).flex_none().child(Input::new(&entity).small()))
                    .into_any_element(),
            );
        }

        body.push(div().w_full().h(px(1.0)).bg(th.border).into_any_element());

        // Typography
        body.push(
            Label::new("TYPOGRAPHY")
                .text_size(px(9.5))
                .font_weight(FontWeight(600.0))
                .text_color(th.fg_muted)
                .into_any_element(),
        );
        for (label, key, placeholder) in [
            ("Sans family", "token.sans_family", "Segoe UI"),
            ("Mono family", "token.mono_family", "Cascadia Mono"),
        ] {
            let value = self.model_value_for_key(key).unwrap_or_default();
            let entity = self.text_field(key, &value, placeholder, window, cx);
            body.push(
                h_flex()
                    .w_full()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .w(px(84.0))
                            .flex_none()
                            .text_size(px(10.0))
                            .text_color(th.fg_secondary)
                            .child(label),
                    )
                    .child(div().flex_1().child(Input::new(&entity).small()))
                    .into_any_element(),
            );
        }
        let font_sizes: Vec<(String, f32)> = tokens
            .typography
            .sizes
            .iter()
            .map(|(k, v)| (k.clone(), *v))
            .collect();
        for (key, value) in font_sizes {
            let field_key = format!("token.font.{key}");
            let entity = self.text_field(&field_key, &format!("{}", value), "px", window, cx);
            body.push(
                h_flex()
                    .w_full()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .w(px(84.0))
                            .flex_none()
                            .text_size(px(10.0))
                            .text_color(th.fg_secondary)
                            .child(format!("font.{key}")),
                    )
                    .child(div().w(px(68.0)).child(Input::new(&entity).small()))
                    .child(
                        div()
                            .text_size(px(9.0))
                            .text_color(th.fg_muted)
                            .child(format!("{value}px")),
                    )
                    .into_any_element(),
            );
        }

        body.push(div().w_full().h(px(1.0)).bg(th.border).into_any_element());

        // Spacing
        body.push(
            Label::new("SPACING SCALE")
                .text_size(px(9.5))
                .font_weight(FontWeight(600.0))
                .text_color(th.fg_muted)
                .into_any_element(),
        );
        let spacing: Vec<(String, f32)> = tokens.spacing.iter().map(|(k, v)| (k.clone(), *v)).collect();
        for (key, value) in spacing {
            let field_key = format!("token.spacing.{key}");
            let entity = self.text_field(&field_key, &format!("{}", value), "px", window, cx);
            body.push(
                h_flex()
                    .w_full()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .w(px(84.0))
                            .flex_none()
                            .text_size(px(10.0))
                            .text_color(th.fg_secondary)
                            .child(format!("space.{key}")),
                    )
                    .child(div().w(px(68.0)).child(Input::new(&entity).small()))
                    .child(
                        div()
                            .h(px(6.0))
                            .w(px((value * 1.4).clamp(2.0, 96.0)))
                            .rounded(px(3.0))
                            .bg(th.accent),
                    )
                    .into_any_element(),
            );
        }

        body.push(div().w_full().h(px(1.0)).bg(th.border).into_any_element());

        // Radius
        body.push(
            Label::new("BORDER RADIUS SCALE")
                .text_size(px(9.5))
                .font_weight(FontWeight(600.0))
                .text_color(th.fg_muted)
                .into_any_element(),
        );
        let radii: Vec<(String, f32)> = tokens.radius.iter().map(|(k, v)| (k.clone(), *v)).collect();
        for (key, value) in radii {
            let field_key = format!("token.radius.{key}");
            let entity = self.text_field(&field_key, &format!("{}", value), "px", window, cx);
            body.push(
                h_flex()
                    .w_full()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .w(px(84.0))
                            .flex_none()
                            .text_size(px(10.0))
                            .text_color(th.fg_secondary)
                            .child(format!("radius.{key}")),
                    )
                    .child(div().w(px(68.0)).child(Input::new(&entity).small()))
                    .child(
                        div()
                            .size(px(14.0))
                            .rounded(px(value.min(14.0)))
                            .border_1()
                            .border_color(th.accent),
                    )
                    .into_any_element(),
            );
        }

        body.push(
            h_flex()
                .w_full()
                .gap(px(4.0))
                .items_center()
                .child(Icon::new(IconName::Info).small().text_color(th.fg_muted))
                .child(
                    Label::new(format!("{} semantic color tokens · {} spacing · {} radius · {} font sizes", SemanticColors::KEYS.len(), tokens.spacing.len(), tokens.radius.len(), tokens.typography.sizes.len()))
                        .text_size(px(9.5))
                        .text_color(th.fg_muted),
                )
                .into_any_element(),
        );

        div()
            .id("tokens_scroll")
            .size_full()
            .overflow_y_scroll()
            .child(v_flex().w_full().p(px(8.0)).gap(px(5.0)).children(body))
            .into_any_element()
    }
}
