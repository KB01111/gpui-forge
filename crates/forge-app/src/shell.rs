//! Studio shell: custom Windows titlebar, toolbar, resizable dock workspace,
//! command palette, settings modal, toasts, keyboard actions and shortcuts.

use crate::inspector::{chip_button, cta_button, icon_chip_button};
use crate::sandbox::SandboxMode;
use crate::state::{
    key_id, ForgeApp, PaletteCommand, PreviewMode, ToastKind, ViewportPreset, PALETTE_COMMANDS,
};
use crate::theme::{studio_input, StudioTheme, STUDIO_MONO, STUDIO_SANS};
use forge_ai::ProviderKind;
use forge_core::tokens::preset_label;
use forge_core::{NodeKind, UiState};
use gpui_kit::assets::IconName;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::label::Label;
use gpui_kit::component::TitleBar;
use gpui_kit::component::{
    h_flex, h_resizable, resizable_panel, v_flex, v_resizable, Icon, Sizable as _,
};
use gpui_kit::*;

actions!(
    forge,
    [
        SaveProject,
        ExportRustAction,
        UndoEdit,
        RedoEdit,
        DuplicateSelection,
        DeleteSelection,
        OpenCommandPaletteAction,
        TogglePreviewModeAction,
        SendAiPromptAction,
        EscapeAction,
        DrillIntoChild,
        ToggleStateMatrixAction,
        ToggleThemeAction,
        RunSandboxCheckAction,
        ToggleLeftDockAction,
        ToggleBottomDockAction
    ]
);

const PREVIEW_STATES: [UiState; 7] = [
    UiState::Default,
    UiState::Hover,
    UiState::Active,
    UiState::Disabled,
    UiState::Loading,
    UiState::Empty,
    UiState::Error,
];

impl ForgeApp {
    pub(crate) fn bind_shortcuts(&mut self, cx: &mut Context<Self>) {
        cx.bind_keys([
            KeyBinding::new("ctrl-s", SaveProject, None),
            KeyBinding::new("ctrl-z", UndoEdit, None),
            KeyBinding::new("ctrl-y", RedoEdit, None),
            KeyBinding::new("ctrl-shift-z", RedoEdit, None),
            KeyBinding::new("ctrl-d", DuplicateSelection, None),
            KeyBinding::new("delete", DeleteSelection, None),
            KeyBinding::new("ctrl-k", OpenCommandPaletteAction, None),
            KeyBinding::new("ctrl-p", TogglePreviewModeAction, None),
            KeyBinding::new("ctrl-enter", SendAiPromptAction, None),
            KeyBinding::new("escape", EscapeAction, Some("ForgeStudio")),
            KeyBinding::new("enter", DrillIntoChild, Some("ForgeStudio")),
            KeyBinding::new("ctrl-shift-e", ExportRustAction, None),
            KeyBinding::new("ctrl-shift-m", ToggleStateMatrixAction, None),
            KeyBinding::new("ctrl-shift-t", ToggleThemeAction, None),
            KeyBinding::new("ctrl-shift-b", RunSandboxCheckAction, None),
            KeyBinding::new("ctrl-alt-b", ToggleLeftDockAction, None),
            KeyBinding::new("ctrl-alt-j", ToggleBottomDockAction, None),
        ]);
    }

    pub(crate) fn open_settings(&mut self, cx: &mut Context<Self>) {
        self.settings_open = true;
        self.command_palette = None;
        self.recent_menu_open = false;
        self.token_picker = None;
        self.icon_picker = None;
        self.refresh_key_status();
        cx.notify();
    }

    // ---- Action handlers -------------------------------------------------

    fn on_save_project(&mut self, _: &SaveProject, _window: &mut Window, cx: &mut Context<Self>) {
        self.save_project(cx);
    }

    fn on_export_rust(&mut self, _: &ExportRustAction, _window: &mut Window, cx: &mut Context<Self>) {
        self.export_rust(cx);
    }

    fn on_undo(&mut self, _: &UndoEdit, _window: &mut Window, cx: &mut Context<Self>) {
        self.undo(cx);
    }

    fn on_redo(&mut self, _: &RedoEdit, _window: &mut Window, cx: &mut Context<Self>) {
        self.redo(cx);
    }

    fn on_duplicate(&mut self, _: &DuplicateSelection, _window: &mut Window, cx: &mut Context<Self>) {
        self.duplicate_selected(cx);
    }

    fn on_delete(&mut self, _: &DeleteSelection, _window: &mut Window, cx: &mut Context<Self>) {
        self.delete_selected(cx);
    }

    fn on_open_palette(
        &mut self,
        _: &OpenCommandPaletteAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_command_palette(window, cx);
    }

    fn on_toggle_preview_mode(
        &mut self,
        _: &TogglePreviewModeAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let next = match self.mode {
            PreviewMode::Design => PreviewMode::Interactive,
            PreviewMode::Interactive => PreviewMode::Design,
        };
        self.set_preview_mode(next, window, cx);
    }

    fn on_send_ai_prompt(
        &mut self,
        _: &SendAiPromptAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.bottom_tab = crate::state::BottomTab::Ai;
        self.bottom_collapsed = false;
        self.submit_ai_prompt(window, cx);
    }

    fn on_escape(&mut self, _: &EscapeAction, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_open {
            self.settings_open = false;
            cx.notify();
        } else if self.command_palette.is_some() {
            self.command_palette = None;
            self.focus_handle.focus(window, cx);
            cx.notify();
        } else if self.token_picker.is_some() {
            self.token_picker = None;
            cx.notify();
        } else if self.icon_picker.is_some() {
            self.icon_picker = None;
            cx.notify();
        } else if self.inline_edit.is_some() {
            self.inline_edit = None;
            cx.notify();
        } else if self.interactive_dialog.is_some() {
            self.interactive_dialog = None;
            cx.notify();
        } else if self.recent_menu_open {
            self.recent_menu_open = false;
            cx.notify();
        } else if self.mode == PreviewMode::Design {
            if !self.step_selection_up(cx) && self.selected.is_some() {
                self.selected = None;
                cx.notify();
            }
        } else {
            self.set_preview_mode(PreviewMode::Design, window, cx);
        }
    }

    fn on_drill_child(&mut self, _: &DrillIntoChild, _window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_open
            || self.command_palette.is_some()
            || self.token_picker.is_some()
            || self.icon_picker.is_some()
            || self.inline_edit.is_some()
        {
            return;
        }
        if self.mode != PreviewMode::Design {
            return;
        }
        match self.selected {
            Some(_) => {
                self.step_selection_down(cx);
            }
            None => {
                self.select_root(cx);
            }
        }
    }

    fn on_toggle_state_matrix(
        &mut self,
        _: &ToggleStateMatrixAction,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_state_matrix = !self.show_state_matrix;
        self.settings.show_state_matrix = self.show_state_matrix;
        self.settings.save();
        cx.notify();
    }

    fn on_toggle_theme(&mut self, _: &ToggleThemeAction, _window: &mut Window, cx: &mut Context<Self>) {
        self.toggle_theme_mode(cx);
    }

    fn on_run_sandbox_check(
        &mut self,
        _: &RunSandboxCheckAction,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.run_sandbox(SandboxMode::Check, cx);
    }

    fn on_toggle_left_dock(
        &mut self,
        _: &ToggleLeftDockAction,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.left_collapsed = !self.left_collapsed;
        cx.notify();
    }

    fn on_toggle_bottom_dock(
        &mut self,
        _: &ToggleBottomDockAction,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.bottom_collapsed = !self.bottom_collapsed;
        cx.notify();
    }

    // ---- Command palette --------------------------------------------------

    pub(crate) fn toggle_command_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.command_palette.is_some() {
            self.command_palette = None;
            self.focus_handle.focus(window, cx);
            cx.notify();
            return;
        }
        self.recent_menu_open = false;
        self.token_picker = None;
        self.icon_picker = None;
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Type a command or search…"));
        let entity_for_sub = input.clone();
        let sub = cx.subscribe_in(
            &input,
            window,
            move |this: &mut ForgeApp, _entity, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    let query = entity_for_sub.read(cx).value().to_string();
                    if let Some(palette) = this.command_palette.as_mut() {
                        palette.query = query;
                        palette.selected = 0;
                    }
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    this.execute_palette_selected(window, cx);
                }
                _ => {}
            },
        );
        input.update(cx, |state, cx| {
            state.focus(window, cx);
        });
        self.command_palette = Some(crate::state::CommandPaletteState {
            input,
            query: String::new(),
            selected: 0,
            _subscription: sub,
        });
        cx.notify();
    }

    fn filtered_commands(query: &str) -> Vec<&'static PaletteCommand> {
        let q = query.trim().to_lowercase();
        PALETTE_COMMANDS
            .iter()
            .filter(|command| {
                q.is_empty()
                    || command.label.to_lowercase().contains(&q)
                    || command.id.contains(&q)
                    || command.hint.to_lowercase().contains(&q)
            })
            .collect()
    }

    pub(crate) fn execute_palette_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = {
            let Some(palette) = self.command_palette.as_ref() else {
                return;
            };
            let filtered = Self::filtered_commands(&palette.query);
            if filtered.is_empty() {
                None
            } else {
                let index = palette.selected.min(filtered.len() - 1);
                Some(filtered[index].id)
            }
        };
        self.command_palette = None;
        if let Some(id) = id {
            self.execute_palette_command(id, window, cx);
        }
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    pub(crate) fn execute_palette_command(
        &mut self,
        id: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match id {
            "save" => self.save_project(cx),
            "export_rust" => self.export_rust(cx),
            "check_rust" => self.run_sandbox(SandboxMode::Check, cx),
            "run_sandbox" => self.run_sandbox(SandboxMode::Run, cx),
            "undo" => self.undo(cx),
            "redo" => self.redo(cx),
            "duplicate" => self.duplicate_selected(cx),
            "delete" => self.delete_selected(cx),
            "wrap_vstack" => self.wrap_selected(NodeKind::VStack, cx),
            "wrap_hstack" => self.wrap_selected(NodeKind::HStack, cx),
            "insert_button" => self.insert_node(NodeKind::Button, None, cx),
            "insert_input" => self.insert_node(NodeKind::Input, None, cx),
            "insert_table" => self.insert_node(NodeKind::Table, None, cx),
            "insert_card" => self.insert_node(NodeKind::Card, None, cx),
            "insert_heading" => self.insert_node(NodeKind::Heading, None, cx),
            "insert_chart" => self.insert_node(NodeKind::Chart, None, cx),
            "new_component" => self.new_empty_component(cx),
            "toggle_mode" => {
                let next = match self.mode {
                    PreviewMode::Design => PreviewMode::Interactive,
                    PreviewMode::Interactive => PreviewMode::Design,
                };
                self.set_preview_mode(next, window, cx);
            }
            "toggle_matrix" => {
                self.show_state_matrix = !self.show_state_matrix;
                self.settings.show_state_matrix = self.show_state_matrix;
                self.settings.save();
                cx.notify();
            }
            "toggle_theme" => self.toggle_theme_mode(cx),
            "toggle_left" => {
                self.left_collapsed = !self.left_collapsed;
                cx.notify();
            }
            "toggle_bottom" => {
                self.bottom_collapsed = !self.bottom_collapsed;
                cx.notify();
            }
            "open_settings" => self.open_settings(cx),
            "copy_mcp" => self.copy_mcp_config(cx),
            "export_starter" => self.export_starter_app_dialog(cx),
            "snapshot" => self.snapshot_active("manual", cx),
            "template_settings" => self.add_template("settings_page", cx),
            "template_dashboard" => self.add_template("data_table_dashboard", cx),
            "template_palette" => self.add_template("command_palette_modal", cx),
            "template_form" => self.add_template("form_validation", cx),
            "template_sidebar" => self.add_template("sidebar_workspace", cx),
            "template_grid" => self.add_template("card_grid", cx),
            other => self.toast_info(format!("Unknown command `{other}`"), cx),
        }
    }

    // ---- Titlebar / toolbar / workspace ---------------------------------

    fn render_titlebar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme();
        let project_name = self.project.manifest.name.clone();
        let root_label = self
            .project
            .root
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| self.project.root.display().to_string());
        let doc_name = self.active_doc().name.clone();
        let node_count = self.active_doc().node_count();
        let can_undo = self.can_undo();
        let can_redo = self.can_redo();

        let left = h_flex()
            .gap(px(6.0))
            .items_center()
            .child(
                h_flex()
                    .gap(px(8.0))
                    .items_center()
                    .child(
                        div()
                            .size(px(22.0))
                            .rounded(th.radius_sm)
                            .bg(th.bg_accent)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(Icon::new(IconName::Box).size(px(13.0)).text_color(th.fg_primary)),
                    )
                    .child(
                        Label::new("GPUI Forge")
                            .text_size(px(13.0))
                            .font_weight(FontWeight(600.0))
                            .text_color(th.fg_primary),
                    ),
            )
            .child(div().w(px(1.0)).h(px(16.0)).bg(th.border))
            .child(
                div()
                    .id(("titlebar", key_id("project_switch")))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .px(px(8.0))
                    .py(px(4.0))
                    .rounded(th.radius_sm)
                    .cursor_pointer()
                    .hover(move |style| style.bg(th.bg_muted))
                    .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                        this.recent_menu_open = !this.recent_menu_open;
                        cx.notify();
                    }))
                    .child(Icon::new(IconName::Folder).size(px(13.0)).text_color(th.fg_muted))
                    .child(
                        Label::new(project_name.clone())
                            .text_size(px(12.0))
                            .font_weight(FontWeight(500.0))
                            .text_color(th.fg_primary),
                    )
                    .child(Icon::new(IconName::ChevronDown).size(px(12.0)).text_color(th.fg_muted)),
            )
            .child(chip_button(
                key_id("tb_new_project"),
                "New",
                false,
                true,
                &th,
                cx,
                move |this, window, cx| this.new_project_dialog(window, cx),
            ))
            .child(chip_button(
                key_id("tb_open_project"),
                "Open",
                false,
                true,
                &th,
                cx,
                move |this, window, cx| this.open_project_dialog(window, cx),
            ))
            .child(div().w(px(1.0)).h(px(16.0)).bg(th.border))
            .child(
                Label::new(doc_name)
                    .text_size(px(12.0))
                    .font_weight(FontWeight(500.0))
                    .text_color(th.fg_secondary),
            )
            .child(
                Label::new(format!(
                    "{node_count} nodes · {root_label} · {}",
                    self.project.tokens.preset
                ))
                .text_size(px(11.0))
                .text_color(th.fg_muted),
            );

        let right = h_flex()
            .gap(px(2.0))
            .items_center()
            .child(chip_button(
                key_id("tb_undo"),
                "Undo",
                false,
                can_undo,
                &th,
                cx,
                move |this, _w, cx| this.undo(cx),
            ))
            .child(chip_button(
                key_id("tb_redo"),
                "Redo",
                false,
                can_redo,
                &th,
                cx,
                move |this, _w, cx| this.redo(cx),
            ))
            .child(chip_button(
                key_id("tb_save"),
                "Save",
                false,
                true,
                &th,
                cx,
                move |this, _w, cx| this.save_project(cx),
            ))
            .child(cta_button(
                key_id("tb_export_rust"),
                Some(IconName::FileCode),
                "Export Rust",
                true,
                &th,
                cx,
                move |this, _w, cx| this.export_rust(cx),
            ))
            .child(chip_button(
                key_id("tb_settings"),
                "Settings",
                self.settings_open,
                true,
                &th,
                cx,
                move |this, _w, cx| this.open_settings(cx),
            ));

        let row = h_flex()
            .w_full()
            .flex_1()
            .px(px(10.0))
            .gap(px(4.0))
            .items_center()
            .justify_between()
            .child(left)
            .child(right);

        let _ = window;
        TitleBar::new()
            .bg(th.bg_surface)
            .border_color(th.border)
            .child(row)
            .into_any_element()
    }

    fn render_toolbar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme();
        let tokens = self.project.tokens.clone();
        let mut bar = h_flex()
            .w_full()
            .flex_wrap()
            .gap(px(3.0))
            .items_center()
            .px(px(12.0))
            .py(px(6.0))
            .bg(th.bg_canvas);

        // Viewport presets
        for preset in ViewportPreset::ALL {
            let selected = self.viewport == preset;
            bar = bar.child(chip_button(
                key_id(&format!("vp_{:?}", preset)),
                preset.short_label(),
                selected,
                true,
                &th,
                cx,
                move |this, _w, cx| {
                    this.viewport = preset;
                    this.pan = point(px(0.0), px(0.0));
                    cx.notify();
                },
            ));
        }
        if self.viewport == ViewportPreset::Custom {
            let width_value = self.model_value_for_key("viewport.width").unwrap_or_default();
            let height_value = self.model_value_for_key("viewport.height").unwrap_or_default();
            let width_entity = self.text_field("viewport.width", &width_value, "W", window, cx);
            let height_entity = self.text_field("viewport.height", &height_value, "H", window, cx);
            bar = bar
                .child(div().w(px(54.0)).child(studio_input(&width_entity, &th).xsmall()))
                .child(
                    Label::new("×")
                        .text_size(px(11.0))
                        .text_color(th.fg_muted),
                )
                .child(div().w(px(54.0)).child(studio_input(&height_entity, &th).xsmall()));
        }
        bar = bar.child(div().w(px(1.0)).h(px(16.0)).bg(th.border));

        // Zoom
        bar = bar
            .child(icon_chip_button(
                key_id("zoom_out"),
                IconName::Minus,
                false,
                true,
                &th,
                cx,
                move |this, _w, cx| {
                    this.zoom = (this.zoom * 0.9).clamp(0.5, 2.0);
                    cx.notify();
                },
            ))
            .child(icon_chip_button(
                key_id("zoom_in"),
                IconName::Plus,
                false,
                true,
                &th,
                cx,
                move |this, _w, cx| {
                    this.zoom = (this.zoom * 1.1).clamp(0.5, 2.0);
                    cx.notify();
                },
            ))
            .child(chip_button(
                key_id("zoom_fit"),
                "Fit",
                false,
                true,
                &th,
                cx,
                move |this, window, cx| {
                    let vs = window.viewport_size();
                    let vw = vs.width.as_f32();
                    let vh = vs.height.as_f32();
                    let left = if this.left_collapsed { 0.0 } else { 296.0 };
                    let right = if this.right_collapsed { 0.0 } else { 340.0 };
                    let bottom = if this.bottom_collapsed { 34.0 } else { 252.0 };
                    let matrix = if this.show_state_matrix { 236.0 } else { 0.0 };
                    let selection = if this.mode == PreviewMode::Design { 32.0 } else { 0.0 };
                    let avail_w = (vw - left - right - 72.0).max(200.0);
                    let avail_h = (vh - 34.0 - 36.0 - 28.0 - bottom - 56.0 - selection - matrix).max(160.0);
                    let (lw, lh) = this.artboard_size(window);
                    let fit = (avail_w / lw).min(avail_h / lh).clamp(0.5, 2.0);
                    this.zoom = (fit * 100.0).round() / 100.0;
                    this.pan = point(px(0.0), px(0.0));
                    cx.notify();
                },
            ))
            .child(
                Label::new(format!("{}%", (self.zoom * 100.0).round() as i32))
                    .text_size(px(11.0))
                    .text_color(th.fg_secondary),
            )
            .child(div().w(px(1.0)).h(px(16.0)).bg(th.border));

        // Design / Interactive
        for (mode, label) in [
            (PreviewMode::Design, "Design"),
            (PreviewMode::Interactive, "Interactive"),
        ] {
            let selected = self.mode == mode;
            bar = bar.child(chip_button(
                key_id(&format!("mode_{label}")),
                label,
                selected,
                true,
                &th,
                cx,
                move |this, window, cx| this.set_preview_mode(mode, window, cx),
            ));
        }
        if self.mode == PreviewMode::Interactive {
            bar = bar.child(chip_button(
                key_id("reset_interactive"),
                "Reset state",
                false,
                true,
                &th,
                cx,
                move |this, window, cx| this.reset_interactive_state(window, cx),
            ));
        }
        bar = bar.child(div().w(px(1.0)).h(px(18.0)).bg(th.border));

        // State simulator pill bar
        for state in PREVIEW_STATES {
            let selected = self.preview_state == state;
            let label = crate::canvas::state_label(state);
            bar = bar.child(chip_button(
                key_id(&format!("sim_{label}")),
                label,
                selected,
                true,
                &th,
                cx,
                move |this, _w, cx| {
                    this.preview_state = state;
                    cx.notify();
                },
            ));
        }
        let matrix_on = self.show_state_matrix;
        bar = bar.child(chip_button(
            key_id("toolbar_matrix"),
            "Matrix",
            matrix_on,
            true,
            &th,
            cx,
            move |this, _w, cx| {
                this.show_state_matrix = !matrix_on;
                this.settings.show_state_matrix = this.show_state_matrix;
                this.settings.save();
                cx.notify();
            },
        ));

        bar = bar.child(div().flex_1());

        // Theme + preset
        bar = bar.child(icon_chip_button(
            key_id("toolbar_theme"),
            if th.is_dark { IconName::Sun } else { IconName::Moon },
            false,
            true,
            &th,
            cx,
            move |this, _w, cx| this.toggle_theme_mode(cx),
        ));
        bar = bar.child(chip_button(
            key_id("toolbar_preset"),
            preset_label(&tokens.preset),
            false,
            true,
            &th,
            cx,
            move |this, _w, cx| {
                this.left_tab = crate::state::LeftTab::Tokens;
                this.left_collapsed = false;
                cx.notify();
            },
        ));
        bar = bar.child(div().w(px(1.0)).h(px(16.0)).bg(th.border));

        // Sandbox build + dock toggles
        bar = bar
            .child(chip_button(
                key_id("toolbar_check"),
                "Check",
                false,
                !self.sandbox.is_running(),
                &th,
                cx,
                move |this, _w, cx| this.run_sandbox(SandboxMode::Check, cx),
            ))
            .child(chip_button(
                key_id("toolbar_run"),
                "Run",
                false,
                !self.sandbox.is_running(),
                &th,
                cx,
                move |this, _w, cx| this.run_sandbox(SandboxMode::Run, cx),
            ))
            .child(div().w(px(1.0)).h(px(16.0)).bg(th.border))
            .child(icon_chip_button(
                key_id("toolbar_left"),
                IconName::PanelLeft,
                !self.left_collapsed,
                true,
                &th,
                cx,
                move |this, _w, cx| {
                    this.left_collapsed = !this.left_collapsed;
                    cx.notify();
                },
            ))
            .child(icon_chip_button(
                key_id("toolbar_right"),
                IconName::PanelRight,
                !self.right_collapsed,
                true,
                &th,
                cx,
                move |this, _w, cx| {
                    this.right_collapsed = !this.right_collapsed;
                    cx.notify();
                },
            ))
            .child(icon_chip_button(
                key_id("toolbar_bottom"),
                IconName::PanelBottom,
                !self.bottom_collapsed,
                true,
                &th,
                cx,
                move |this, _w, cx| {
                    this.bottom_collapsed = !this.bottom_collapsed;
                    cx.notify();
                },
            ));

        bar.into_any_element()
    }

    fn render_middle(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme();
        let mut group = h_resizable("forge-main-layout");
        if !self.left_collapsed {
            let left = self.render_left_dock(window, cx);
            group = group.child(
                resizable_panel()
                    .size(px(296.0))
                    .size_range(px(220.0)..px(460.0))
                    .child(left),
            );
        }
        let bottom_collapsed = self.bottom_collapsed;
        let center = if bottom_collapsed {
            v_flex()
                .size_full()
                .min_h_0()
                .child(self.render_center_canvas(window, cx))
                .child(
                    div()
                        .w_full()
                        .h(px(34.0))
                        .flex_none()
                        .child(self.render_bottom_dock(window, cx)),
                )
                .into_any_element()
        } else {
            let canvas = self.render_center_canvas(window, cx);
            let dock = self.render_bottom_dock(window, cx);
            v_resizable("forge-center-split")
                .child(resizable_panel().child(canvas))
                .child(
                    resizable_panel()
                        .size(px(252.0))
                        .size_range(px(130.0)..px(460.0))
                        .child(dock),
                )
                .into_any_element()
        };
        group = group.child(resizable_panel().child(center));
        if !self.right_collapsed {
            let inspector = self.render_inspector(window, cx);
            group = group.child(
                resizable_panel()
                    .size(px(340.0))
                    .size_range(px(280.0)..px(540.0))
                    .child(inspector),
            );
        }
        let _ = th;
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(group)
            .into_any_element()
    }

    fn render_status_bar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme();
        let (errors, warnings) = self.problem_counts();
        let doc_name = self.active_doc().name.clone();
        let root = self.project.root.display().to_string();
        let selected_hint = match self.selected.and_then(|id| self.active_doc().find_node(id)) {
            Some(node) => format!("{} · {}", node.kind.as_str(), node.name),
            None => "no selection".to_string(),
        };
        let _ = cx;
        h_flex()
            .w_full()
            .h(px(28.0))
            .flex_none()
            .px(px(12.0))
            .items_center()
            .justify_between()
            .bg(th.bg_surface)
            .border_t_1()
            .border_color(th.border)
            .child(
                h_flex()
                    .gap(px(10.0))
                    .items_center()
                    .min_w_0()
                    .child(
                        Label::new(root)
                            .text_size(px(11.0))
                            .text_color(th.fg_muted)
                            .truncate(),
                    )
                    .child(
                        Label::new(format!("{doc_name} · {selected_hint}"))
                            .text_size(px(11.0))
                            .text_color(th.fg_secondary),
                    ),
            )
            .child(
                h_flex()
                    .gap(px(12.0))
                    .items_center()
                    .child(
                        Label::new(format!("{errors} errors · {warnings} warnings"))
                            .text_size(px(11.0))
                            .text_color(if errors > 0 { th.danger } else { th.fg_muted }),
                    )
                    .child(
                        Label::new("Ctrl+K commands")
                            .text_size(px(11.0))
                            .text_color(th.fg_muted),
                    ),
            )
            .into_any_element()
    }

    // ---- Overlays --------------------------------------------------------

    fn render_overlays(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let th = self.theme();
        let mut overlays: Vec<AnyElement> = Vec::new();

        if self.recent_menu_open {
            overlays.push(self.render_recent_menu(window, cx));
        }
        if self.command_palette.is_some() {
            overlays.push(self.render_command_palette(cx));
        }
        if self.settings_open {
            overlays.push(self.render_settings_modal(window, cx));
        }
        if let Some(picker) = self.render_token_picker_overlay(cx) {
            overlays.push(picker);
        }
        if let Some(picker) = self.render_icon_picker_overlay(cx) {
            overlays.push(picker);
        }
        if !self.toasts.is_empty() {
            overlays.push(self.render_toasts(&th, cx));
        }
        overlays
    }

    fn render_recent_menu(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme();
        let recents = self.settings.recent_projects.clone();
        let mut rows: Vec<AnyElement> = Vec::new();
        if recents.is_empty() {
            rows.push(
                Label::new("No recent projects yet")
                    .text_size(px(11.0))
                    .text_color(th.fg_muted)
                    .into_any_element(),
            );
        }
        for path in recents.iter().take(10) {
            let path_clone = path.clone();
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path.display().to_string());
            let display = path.display().to_string();
            rows.push(
                div()
                    .id(("recent", key_id(&display)))
                    .w_full()
                    .px(px(10.0))
                    .py(px(6.0))
                    .rounded(th.radius_sm)
                    .cursor_pointer()
                    .hover(move |style| style.bg(th.bg_muted))
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.recent_menu_open = false;
                        this.open_project_folder(path_clone.clone(), window, cx);
                    }))
                    .child(
                        v_flex()
                            .w_full()
                            .gap(px(1.0))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight(500.0))
                                    .text_color(th.fg_primary)
                                    .child(name),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(th.fg_muted)
                                    .child(display),
                            ),
                    )
                    .into_any_element(),
            );
        }
        v_flex()
            .absolute()
            .top(px(40.0))
            .left(px(136.0))
            .w(px(380.0))
            .max_h(px(440.0))
            .gap(px(8.0))
            .p(px(12.0))
            .rounded(th.radius_lg)
            .bg(th.bg_elevated)
            .border_1()
            .border_color(th.border_strong)
            .shadow_lg()
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .child(
                        Label::new("Recent projects")
                            .text_size(px(12.5))
                            .font_weight(FontWeight(600.0))
                            .text_color(th.fg_primary),
                    )
                    .child(icon_chip_button(
                        key_id("recent_close"),
                        IconName::X,
                        false,
                        true,
                        &th,
                        cx,
                        move |this, _w, cx| {
                            this.recent_menu_open = false;
                            cx.notify();
                        },
                    )),
            )
            .child(
                div()
                    .id("recent_scroll")
                    .w_full()
                    .max_h(px(280.0))
                    .overflow_y_scroll()
                    .child(v_flex().w_full().gap(px(2.0)).children(rows)),
            )
            .child(
                h_flex()
                    .gap(px(4.0))
                    .child(chip_button(
                        key_id("recent_new"),
                        "New Project…",
                        false,
                        true,
                        &th,
                        cx,
                        move |this, window, cx| {
                            this.recent_menu_open = false;
                            this.new_project_dialog(window, cx);
                        },
                    ))
                    .child(chip_button(
                        key_id("recent_open"),
                        "Open Folder…",
                        false,
                        true,
                        &th,
                        cx,
                        move |this, window, cx| {
                            this.recent_menu_open = false;
                            this.open_project_dialog(window, cx);
                        },
                    )),
            )
            .into_any_element()
    }

    fn render_command_palette(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme();
        let (input_entity, query, selected) = {
            let Some(palette) = self.command_palette.as_ref() else {
                return div().into_any_element();
            };
            (
                palette.input.clone(),
                palette.query.clone(),
                palette.selected,
            )
        };
        let filtered = Self::filtered_commands(&query);
        let mut rows: Vec<AnyElement> = Vec::new();
        for (index, command) in filtered.iter().enumerate() {
            let is_selected = index == selected;
            let id = command.id;
            let label = command.label;
            let hint = command.hint;
            let bg = if is_selected {
                th.bg_accent
            } else {
                StudioTheme::transparent()
            };
            rows.push(
                div()
                    .id(("pal_cmd", index))
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .px(px(10.0))
                    .py(px(7.0))
                    .rounded(th.radius_sm)
                    .bg(bg)
                    .cursor_pointer()
                    .hover(move |style| style.bg(th.bg_muted))
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.command_palette = None;
                        this.execute_palette_command(id, window, cx);
                        this.focus_handle.focus(window, cx);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(if is_selected {
                                FontWeight(600.0)
                            } else {
                                FontWeight(400.0)
                            })
                            .text_color(th.fg_primary)
                            .child(label),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(th.fg_muted)
                            .child(hint),
                    )
                    .into_any_element(),
            );
        }
        if rows.is_empty() {
            rows.push(
                div()
                    .px(px(10.0))
                    .py(px(8.0))
                    .text_size(px(12.0))
                    .text_color(th.fg_muted)
                    .child("No matching commands")
                    .into_any_element(),
            );
        }
        div()
            .id("palette_scrim")
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .right(px(0.0))
            .bottom(px(0.0))
            .bg(rgba(0x0000_0073))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, window, cx| {
                    this.command_palette = None;
                    this.focus_handle.focus(window, cx);
                    cx.notify();
                }),
            )
            .child(
                v_flex()
                    .absolute()
                    .top(px(110.0))
                    .left(px(0.0))
                    .right(px(0.0))
                    .items_center()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_this, _: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                        }),
                    )
                    .child(
                        v_flex()
                            .w(px(620.0))
                            .gap(px(4.0))
                            .p(px(8.0))
                            .rounded(th.radius_lg)
                            .bg(th.bg_elevated)
                            .border_1()
                            .border_color(th.border_strong)
                            .shadow_lg()
                            .child(
                                h_flex()
                                    .gap(px(8.0))
                                    .px(px(8.0))
                                    .items_center()
                                    .child(Icon::new(IconName::Search).size(px(15.0)).text_color(th.fg_muted))
                                    .child(div().flex_1().child(studio_input(&input_entity, &th).appearance(false)))
                                    .child(
                                        Label::new("Esc to close · Enter to run")
                                            .text_size(px(11.0))
                                            .text_color(th.fg_muted),
                                    ),
                            )
                            .child(
                                div()
                                    .id("palette_scroll")
                                    .w_full()
                                    .max_h(px(360.0))
                                    .overflow_y_scroll()
                                    .child(v_flex().w_full().gap(px(1.0)).children(rows)),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn render_settings_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme();
        let provider = self.settings.ai.provider;
        let key_present = self.key_present;
        let key_status = self.api_key_status.clone();
        let key_input = self.api_key_input.clone();
        let mcp_json = crate::settings::mcp_config_json(&self.project.root);
        let root = self.project.root.display().to_string();
        let project_name = self.project.manifest.name.clone();

        let mut content: Vec<AnyElement> = Vec::new();
        content.push(
            Label::new("AI providers")
                .text_size(px(12.5))
                .font_weight(FontWeight(600.0))
                .text_color(th.fg_secondary)
                .into_any_element(),
        );
        let mut provider_row = h_flex().flex_wrap().gap(px(3.0));
        for kind in ProviderKind::ALL {
            let selected = provider == *kind;
            let kind_copy = *kind;
            provider_row = provider_row.child(chip_button(
                key_id(&format!("prov_{}", kind.id())),
                kind.label(),
                selected,
                true,
                &th,
                cx,
                move |this, window, cx| {
                    this.set_ai_provider(kind_copy, cx);
                    let input = this.api_key_input.clone();
                    input.update(cx, |state, cx| {
                        state.set_value("", window, cx);
                    });
                    this.refresh_key_status();
                    cx.notify();
                },
            ));
        }
        content.push(provider_row.into_any_element());
        content.push(
            Label::new(provider_description(provider))
                .text_size(px(12.0))
                .text_color(th.fg_secondary)
                .into_any_element(),
        );
        content.push(
            h_flex()
                .w_full()
                .gap(px(6.0))
                .items_center()
                .child(
                    Label::new(if key_present {
                        format!("● {key_status}")
                    } else {
                        format!("○ {key_status}")
                    })
                    .text_size(px(12.0))
                    .font_weight(FontWeight(500.0))
                    .text_color(if key_present { th.success } else { th.warning }),
                )
                .child(div().flex_1())
                .into_any_element(),
        );
        content.push(
            h_flex()
                .w_full()
                .gap(px(6.0))
                .items_center()
                .child(div().flex_1().child(studio_input(&key_input, &th)))
                .child(cta_button(
                    key_id("settings_save_key"),
                    None,
                    "Save key",
                    true,
                    &th,
                    cx,
                    move |this, window, cx| this.save_api_key_from_input(window, cx),
                ))
                .child(chip_button(
                    key_id("settings_remove_key"),
                    "Remove key",
                    false,
                    true,
                    &th,
                    cx,
                    move |this, _w, cx| this.remove_api_key(cx),
                ))
                .into_any_element(),
        );
        content.push(
            Label::new("API keys are stored in Windows Credential Manager (service “GPUIForge”), never in project folders or settings.json.")
                .text_size(px(11.0))
                .text_color(th.fg_muted)
                .into_any_element(),
        );

        for (label, key, placeholder) in [
            ("Model", "ai.model", "e.g. claude-sonnet-4-5"),
            ("Base URL", "ai.base_url", provider.default_base_url()),
            ("Max tokens", "ai.max_tokens", "4096"),
            ("Temperature", "ai.temperature", "0.2"),
        ] {
            let value = self.model_value_for_key(key).unwrap_or_default();
            let entity = self.text_field(key, &value, placeholder, window, cx);
            content.push(
                v_flex()
                    .w_full()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(th.fg_muted)
                            .child(label),
                    )
                    .child(studio_input(&entity, &th))
                    .into_any_element(),
            );
        }

        content.push(div().w_full().h(px(1.0)).bg(th.border).into_any_element());

        content.push(
            Label::new("MCP bridge")
                .text_size(px(12.5))
                .font_weight(FontWeight(600.0))
                .text_color(th.fg_secondary)
                .into_any_element(),
        );
        content.push(
            Label::new("Run the headless MCP server next to the studio: `gpui-forge --mcp --project <folder>` (or `forge-mcp <folder>`). Tools: list_components, get_component, get_tokens, apply_patch, export_rust, validate_project over stdio JSON-RPC 2.0. The studio watches this project folder, so external edits to components/*.json, tokens, or apply_patch calls reload the live canvas automatically.")
                .text_size(px(12.0))
                .text_color(th.fg_secondary)
                .into_any_element(),
        );
        let mono = STUDIO_MONO;
        content.push(
            div()
                .id("mcp_scroll")
                .w_full()
                .max_h(px(120.0))
                .overflow_y_scroll()
                .rounded(th.radius_sm)
                .bg(th.bg_muted)
                .border_1()
                .border_color(th.border)
                .p(px(10.0))
                .text_size(px(11.0))
                .font_family(mono)
                .text_color(th.fg_secondary)
                .child(mcp_json.clone())
                .into_any_element(),
        );
        content.push(
            h_flex()
                .gap(px(4.0))
                .child(cta_button(
                    key_id("settings_copy_mcp"),
                    None,
                    "Copy MCP Config",
                    true,
                    &th,
                    cx,
                    move |this, _w, cx| this.copy_mcp_config(cx),
                ))
                .child(chip_button(
                    key_id("settings_copy_cargo"),
                    "Copy Cargo.toml snippet",
                    false,
                    true,
                    &th,
                    cx,
                    move |this, _w, cx| this.copy_cargo_toml_snippet(cx),
                ))
                .into_any_element(),
        );

        content.push(div().w_full().h(px(1.0)).bg(th.border).into_any_element());
        content.push(
            Label::new("Project & export")
                .text_size(px(12.5))
                .font_weight(FontWeight(600.0))
                .text_color(th.fg_secondary)
                .into_any_element(),
        );
        content.push(
            Label::new(format!(
                "Project “{project_name}” at {root}\nforge.json · tokens/default.tokens.json · components/*.json · src/generated/*.rs · .gpui-forge/history & sandbox\nSettings file: %APPDATA%\\GPUIForge\\settings.json"
            ))
            .text_size(px(12.0))
            .text_color(th.fg_secondary)
            .into_any_element(),
        );
        content.push(
            h_flex()
                .gap(px(4.0))
                .flex_wrap()
                .child(chip_button(
                    key_id("settings_save"),
                    "Save Project",
                    false,
                    true,
                    &th,
                    cx,
                    move |this, _w, cx| this.save_project(cx),
                ))
                .child(chip_button(
                    key_id("settings_export"),
                    "Export Rust to src/generated",
                    false,
                    true,
                    &th,
                    cx,
                    move |this, _w, cx| this.export_rust(cx),
                ))
                .child(chip_button(
                    key_id("settings_starter"),
                    "Export Standalone Starter App…",
                    false,
                    true,
                    &th,
                    cx,
                    move |this, _w, cx| this.export_starter_app_dialog(cx),
                ))
                .into_any_element(),
        );

        let _ = (key_status, project_name);
        div()
            .id("settings_scrim")
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .right(px(0.0))
            .bottom(px(0.0))
            .bg(rgba(0x0000_0080))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, _window, cx| {
                    this.settings_open = false;
                    cx.notify();
                }),
            )
            .child(
                v_flex()
                    .absolute()
                    .top(px(70.0))
                    .left(px(0.0))
                    .right(px(0.0))
                    .items_center()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_this, _: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                        }),
                    )
                    .child(
                        v_flex()
                            .w(px(680.0))
                            .max_h(px(720.0))
                            .gap(px(10.0))
                            .p(px(20.0))
                            .rounded(th.radius_lg)
                            .bg(th.bg_elevated)
                            .border_1()
                            .border_color(th.border_strong)
                            .shadow_lg()
                            .child(
                                h_flex()
                                    .w_full()
                                    .justify_between()
                                    .items_center()
                                    .child(
                                        Label::new("Settings")
                                            .text_size(px(17.0))
                                            .font_weight(FontWeight(600.0))
                                            .text_color(th.fg_primary),
                                    )
                                    .child(icon_chip_button(
                                        key_id("settings_close"),
                                        IconName::X,
                                        false,
                                        true,
                                        &th,
                                        cx,
                                        move |this, _w, cx| {
                                            this.settings_open = false;
                                            cx.notify();
                                        },
                                    )),
                            )
                            .child(
                                div()
                                    .id("settings_scroll")
                                    .w_full()
                                    .flex_1()
                                    .min_h_0()
                                    .overflow_y_scroll()
                                    .child(v_flex().w_full().gap(px(8.0)).children(content)),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn render_toasts(&mut self, th: &StudioTheme, cx: &mut Context<Self>) -> AnyElement {
        let mut stack = v_flex()
            .absolute()
            .bottom(px(42.0))
            .right(px(16.0))
            .gap(px(8.0))
            .items_end();
        for toast in self.toasts.iter().rev().take(5) {
            let toast_id = toast.id;
            let color = match toast.kind {
                ToastKind::Info => th.info,
                ToastKind::Success => th.success,
                ToastKind::Error => th.danger,
            };
            stack = stack.child(
                h_flex()
                    .id(("toast", key_id(&format!("toast_{toast_id}"))))
                    .max_w(px(520.0))
                    .gap(px(10.0))
                    .items_center()
                    .px(px(14.0))
                    .py(px(10.0))
                    .rounded(th.radius_md)
                    .bg(th.bg_elevated)
                    .border_1()
                    .border_color(th.border_strong)
                    .shadow_md()
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        this.toasts.retain(|toast| toast.id != toast_id);
                        cx.notify();
                    }))
                    .child(div().size(px(8.0)).flex_none().rounded_full().bg(color))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(th.fg_primary)
                            .child(toast.message.clone()),
                    ),
            );
        }
        stack.into_any_element()
    }
}

fn provider_description(kind: ProviderKind) -> &'static str {
    match kind {
        ProviderKind::Anthropic => "Anthropic Messages API · streaming SSE · key stored as api-key:anthropic in Windows Credential Manager.",
        ProviderKind::OpenAi => "OpenAI Chat Completions · streaming SSE · key stored as api-key:openai. Base URL defaults to https://api.openai.com/v1.",
        ProviderKind::Gemini => "Google Gemini streamGenerateContent · streaming SSE · key stored as api-key:gemini. Set the model name (e.g. gemini-2.5-flash).",
        ProviderKind::OpenAiCompatible => "Any OpenAI-compatible endpoint: Ollama, LM Studio, vLLM, OpenRouter. API key is optional. Point Base URL at the /v1 root (default http://localhost:11434/v1).",
    }
}

impl Render for ForgeApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let th = self.theme();
        let sans_family = STUDIO_SANS;
        v_flex()
            .size_full()
            .bg(th.bg_canvas)
            .text_color(th.fg_primary)
            .font_family(sans_family)
            .track_focus(&self.focus_handle)
            .key_context("ForgeStudio")
            .on_action(cx.listener(Self::on_save_project))
            .on_action(cx.listener(Self::on_export_rust))
            .on_action(cx.listener(Self::on_undo))
            .on_action(cx.listener(Self::on_redo))
            .on_action(cx.listener(Self::on_duplicate))
            .on_action(cx.listener(Self::on_delete))
            .on_action(cx.listener(Self::on_open_palette))
            .on_action(cx.listener(Self::on_toggle_preview_mode))
            .on_action(cx.listener(Self::on_send_ai_prompt))
            .on_action(cx.listener(Self::on_escape))
            .on_action(cx.listener(Self::on_drill_child))
            .on_action(cx.listener(Self::on_toggle_state_matrix))
            .on_action(cx.listener(Self::on_toggle_theme))
            .on_action(cx.listener(Self::on_run_sandbox_check))
            .on_action(cx.listener(Self::on_toggle_left_dock))
            .on_action(cx.listener(Self::on_toggle_bottom_dock))
            .child(self.render_titlebar(window, cx))
            .child(self.render_toolbar(window, cx))
            .child(self.render_middle(window, cx))
            .child(self.render_status_bar(cx))
            .children(self.render_overlays(window, cx))
    }
}
