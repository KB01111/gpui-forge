//! Bottom dock: AI Studio, Generated Rust viewer (real gpui-kit Editor with
//! syntax highlighting), and Problems / Compiler panel.

use crate::inspector::{chip_button, cta_button, cta_icon_button, icon_chip_button};
use crate::sandbox::{SandboxMode, SandboxStatus};
use crate::state::{key_id, AiKind, AiLogTone, AiScope, BottomTab, CodeTab, ForgeApp};
use crate::theme::{studio_input, StudioTheme, STUDIO_MONO};
use forge_core::util::to_snake_case;
use forge_core::validate::Severity;
use gpui_kit::assets::IconName;
use gpui_kit::component::input::Editor;
use gpui_kit::component::label::Label;
use gpui_kit::component::{h_flex, v_flex, Icon};
use gpui_kit::*;

impl ForgeApp {
    pub(crate) fn render_bottom_dock(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let th = self.theme();
        let (errors, warnings) = self.problem_counts();
        type TabSpec = (BottomTab, &'static str, IconName, Option<(usize, usize)>);
        let tabs: [TabSpec; 3] = [
            (BottomTab::Ai, "AI Studio", IconName::Sparkles, None),
            (BottomTab::Code, "Generated Rust", IconName::FileCode, None),
            (
                BottomTab::Problems,
                "Problems",
                IconName::TriangleAlert,
                Some((errors, warnings)),
            ),
        ];
        let mut tab_row = h_flex()
            .w_full()
            .items_center()
            .justify_between()
            .px(px(10.0))
            .py(px(4.0))
            .border_t_1()
            .border_color(th.border)
            .bg(th.bg_surface);
        let mut tabs_left = h_flex().gap(px(2.0)).items_center();
        for (tab, label, icon, counts) in tabs {
            let selected = self.bottom_tab == tab && !self.bottom_collapsed;
            let bg = if selected {
                th.bg_accent
            } else {
                StudioTheme::transparent()
            };
            let fg = if selected { th.fg_primary } else { th.fg_muted };
            let label_text = match counts {
                Some((e, w)) if e > 0 || w > 0 => format!("{label}  ({e} err · {w} warn)"),
                _ => label.to_string(),
            };
            tabs_left = tabs_left.child(
                div()
                    .id(("docktab", key_id(label)))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(5.0))
                    .px(px(9.0))
                    .py(px(4.0))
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
                    .text_size(px(12.0))
                    .font_weight(if selected {
                        FontWeight(600.0)
                    } else {
                        FontWeight(450.0)
                    })
                    .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        if this.bottom_tab == tab && !this.bottom_collapsed {
                            this.bottom_collapsed = true;
                        } else {
                            this.bottom_tab = tab;
                            this.bottom_collapsed = false;
                        }
                        cx.notify();
                    }))
                    .child(Icon::new(icon).size(px(13.0)).text_color(fg))
                    .child(label_text),
            );
        }
        tab_row = tab_row.child(tabs_left).child(icon_chip_button(
            key_id("dock_toggle"),
            if self.bottom_collapsed {
                IconName::ChevronUp
            } else {
                IconName::ChevronDown
            },
            false,
            true,
            &th,
            cx,
            move |this, _w, cx| {
                this.bottom_collapsed = !this.bottom_collapsed;
                cx.notify();
            },
        ));

        let mut dock = v_flex()
            .size_full()
            .min_h_0()
            .w_full()
            .bg(th.bg_surface)
            .child(tab_row);
        if !self.bottom_collapsed {
            let body = match self.bottom_tab {
                BottomTab::Ai => self.render_ai_panel(window, cx),
                BottomTab::Code => self.render_code_panel(window, cx),
                BottomTab::Problems => self.render_problems_panel(window, cx),
            };
            dock = dock.child(div().flex_1().min_h_0().w_full().child(body));
        }
        dock.into_any_element()
    }

    fn render_ai_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme();
        let provider = self.settings.ai.provider;
        let provider_label = provider.label();
        let model = self.settings.ai.model.clone();
        let key_present = self.key_present || !provider.requires_api_key();

        // Top bar: mode + scope + provider/status
        let mut top = h_flex().w_full().gap(px(4.0)).items_center().flex_wrap();
        top = top
            .child(chip_button(
                key_id("ai_mode_refine"),
                "Refine in place",
                self.ai.kind == AiKind::Refine,
                true,
                &th,
                cx,
                move |this, _w, cx| {
                    this.ai.kind = AiKind::Refine;
                    cx.notify();
                },
            ))
            .child(chip_button(
                key_id("ai_mode_create"),
                "Create new",
                self.ai.kind == AiKind::Create,
                true,
                &th,
                cx,
                move |this, _w, cx| {
                    this.ai.kind = AiKind::Create;
                    cx.notify();
                },
            ))
            .child(div().w(px(6.0)))
            .child(chip_button(
                key_id("ai_scope_whole"),
                "Whole component",
                self.ai.scope == AiScope::Whole,
                true,
                &th,
                cx,
                move |this, _w, cx| {
                    this.ai.scope = AiScope::Whole;
                    cx.notify();
                },
            ))
            .child(chip_button(
                key_id("ai_scope_selection"),
                "Selected node",
                self.ai.scope == AiScope::Selection,
                true,
                &th,
                cx,
                move |this, _w, cx| {
                    this.ai.scope = AiScope::Selection;
                    cx.notify();
                },
            ));
        let status_text = if self.ai.streaming {
            self.ai
                .in_flight
                .as_ref()
                .map(|task| task.status.clone())
                .unwrap_or_else(|| "Working…".to_string())
        } else {
            format!("{provider_label} · {model}")
        };
        top = top
            .child(div().flex_1())
            .child(
                Label::new(status_text)
                    .text_size(px(11.5))
                    .text_color(if self.ai.streaming { th.fg_primary } else { th.fg_muted }),
            )
            .child(chip_button(
                key_id("ai_open_settings"),
                "Configure",
                false,
                true,
                &th,
                cx,
                move |this, _w, cx| {
                    this.open_settings(cx);
                },
            ));

        let mut content: Vec<AnyElement> = Vec::new();

        if !key_present {
            content.push(
                h_flex()
                    .w_full()
                    .gap(px(12.0))
                    .items_center()
                    .px(px(14.0))
                    .py(px(12.0))
                    .rounded(th.radius_lg)
                    .bg(th.bg_elevated)
                    .border_1()
                    .border_color(th.border)
                    .child(Icon::new(IconName::Sparkles).size(px(18.0)).text_color(th.fg_secondary))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(3.0))
                            .child(
                                Label::new(format!("No API key configured for {provider_label}"))
                                    .text_size(px(13.0))
                                    .font_weight(FontWeight(600.0))
                                    .text_color(th.fg_primary),
                            )
                            .child(
                                Label::new("Bring your own key: Anthropic, OpenAI, Gemini or any OpenAI-compatible endpoint (Ollama, LM Studio, vLLM, OpenRouter). Keys are stored in Windows Credential Manager, never in project files.")
                                    .text_size(px(11.5))
                                    .text_color(th.fg_secondary),
                            ),
                    )
                    .child(cta_button(
                        key_id("ai_onboard_settings"),
                        Some(IconName::Settings),
                        "Open Settings",
                        true,
                        &th,
                        cx,
                        move |this, _w, cx| {
                            this.open_settings(cx);
                        },
                    ))
                    .into_any_element(),
            );
        }

        if let Some(pending) = self.ai.pending.clone() {
            let kind_label = match pending.kind {
                AiKind::Create => "Generated",
                AiKind::Refine => "Refined",
            };
            let summary = if pending.summary.trim().is_empty() {
                "AI changes applied to the live preview".to_string()
            } else {
                pending.summary.clone()
            };
            content.push(
                h_flex()
                    .w_full()
                    .gap(px(10.0))
                    .items_center()
                    .justify_between()
                    .px(px(14.0))
                    .py(px(10.0))
                    .rounded(th.radius_lg)
                    .bg(th.bg_elevated)
                    .border_1()
                    .border_color(th.border)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.0))
                            .child(
                                Label::new(format!(
                                    "{kind_label} · {summary} ({} attempt{})",
                                    pending.attempts,
                                    if pending.attempts == 1 { "" } else { "s" }
                                ))
                                .text_size(px(12.0))
                                .font_weight(FontWeight(600.0))
                                .text_color(th.fg_primary),
                            )
                            .child(
                                Label::new("Live preview updated. Keep to save, or Revert to restore the previous state.")
                                    .text_size(px(11.0))
                                    .text_color(th.fg_muted),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap(px(4.0))
                            .items_center()
                            .child(chip_button(
                                key_id("ai_view_diff"),
                                "View diff",
                                false,
                                true,
                                &th,
                                cx,
                                move |this, _w, cx| {
                                    this.bottom_tab = BottomTab::Code;
                                    this.code_tab = CodeTab::Diff;
                                    cx.notify();
                                },
                            ))
                            .child(cta_button(
                                key_id("ai_keep"),
                                None,
                                "Keep",
                                true,
                                &th,
                                cx,
                                move |this, _w, cx| this.keep_ai_pending(cx),
                            ))
                            .child(chip_button(
                                key_id("ai_revert"),
                                "Revert",
                                false,
                                true,
                                &th,
                                cx,
                                move |this, _w, cx| this.revert_ai_pending(cx),
                            )),
                    )
                    .into_any_element(),
            );
        }

        // Transcript
        let mut transcript: Vec<AnyElement> = Vec::new();
        if self.ai.log.is_empty() && !self.ai.streaming {
            transcript.push(
                v_flex()
                    .w_full()
                    .items_center()
                    .py(px(18.0))
                    .gap(px(8.0))
                    .child(Icon::new(IconName::Sparkles).size(px(22.0)).text_color(th.fg_muted))
                    .child(
                        div()
                            .max_w(px(520.0))
                            .text_center()
                            .text_size(px(12.5))
                            .text_color(th.fg_muted)
                            .child("Describe a screen to generate, or select a node and ask for a refinement. Refinements are sent as typed PatchOps over the current ComponentDoc — never a full regeneration."),
                    )
                    .into_any_element(),
            );
        }
        for entry in &self.ai.log {
            let text = entry.text.clone();
            if entry.user {
                transcript.push(
                    h_flex().w_full().justify_end().child(
                        div()
                            .max_w(px(600.0))
                            .px(px(14.0))
                            .py(px(8.0))
                            .rounded(th.radius_lg)
                            .bg(th.bg_accent)
                            .text_size(px(12.5))
                            .text_color(th.fg_primary)
                            .child(text),
                    )
                    .into_any_element(),
                );
            } else {
                let color = match entry.tone {
                    AiLogTone::Error => th.danger,
                    AiLogTone::Success => th.success,
                    AiLogTone::Info => th.fg_muted,
                    AiLogTone::Normal => th.fg_secondary,
                };
                transcript.push(
                    div()
                        .w_full()
                        .px(px(4.0))
                        .py(px(3.0))
                        .text_size(px(12.5))
                        .text_color(color)
                        .child(text)
                        .into_any_element(),
                );
            }
        }
        if self.ai.streaming {
            let stream = if self.ai.stream_text.trim().is_empty() {
                "Thinking…".to_string()
            } else {
                self.ai.stream_text.clone()
            };
            transcript.push(
                div()
                    .w_full()
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(th.radius_md)
                    .bg(th.bg_muted)
                    .border_1()
                    .border_color(th.border)
                    .text_size(px(12.0))
                    .text_color(th.fg_secondary)
                    .child(stream)
                    .into_any_element(),
            );
        }
        if let Some(failure) = self.ai.failure.clone() {
            let mut fail_box = v_flex()
                .w_full()
                .gap(px(6.0))
                .px(px(12.0))
                .py(px(10.0))
                .rounded(th.radius_md)
                .border_1()
                .border_color(th.danger)
                .bg(th.bg_muted)
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .child(
                            Label::new(failure.message.clone())
                                .text_size(px(12.0))
                                .text_color(th.danger),
                        ),
                );
            if let Some(raw) = failure.raw.clone() {
                let mono = STUDIO_MONO;
                let raw_preview: String = raw.chars().take(6000).collect();
                fail_box = fail_box
                    .child(
                        div()
                            .id("ai_raw_scroll")
                            .w_full()
                            .max_h(px(96.0))
                            .overflow_y_scroll()
                            .rounded(th.radius_sm)
                            .bg(th.bg_canvas)
                            .border_1()
                            .border_color(th.border)
                            .p(px(8.0))
                            .text_size(px(11.0))
                            .font_family(mono)
                            .text_color(th.fg_secondary)
                            .child(raw_preview),
                    )
                    .child(
                        h_flex()
                            .gap(px(4.0))
                            .child(chip_button(
                                key_id("ai_copy_raw"),
                                "Copy raw JSON",
                                false,
                                true,
                                &th,
                                cx,
                                move |this, _w, cx| {
                                    this.copy_to_clipboard(raw.clone(), "Copied raw AI response", cx);
                                },
                            ))
                            .child(chip_button(
                                key_id("ai_clear_failure"),
                                "Dismiss",
                                false,
                                true,
                                &th,
                                cx,
                                move |this, _w, cx| {
                                    this.ai.failure = None;
                                    cx.notify();
                                },
                            )),
                    );
            }
            transcript.push(fail_box.into_any_element());
        }

        // Quick actions
        let quick_actions: [(&'static str, &'static str); 5] = [
            ("generate_states", "Empty / Loading / Error states"),
            ("tighten_spacing", "Tighten spacing"),
            ("convert_colors_to_tokens", "Convert colors to tokens"),
            ("add_accessibility", "Add a11y labels"),
            ("split_reusable", "Split into reusable"),
        ];
        let mut quick_row = h_flex().w_full().flex_wrap().gap(px(4.0)).items_center();
        quick_row = quick_row.child(
            Label::new("Quick actions")
                .text_size(px(11.0))
                .text_color(th.fg_muted),
        );
        for (id, label) in quick_actions {
            quick_row = quick_row.child(chip_button(
                key_id(&format!("quick_{id}")),
                label,
                false,
                !self.ai.streaming,
                &th,
                cx,
                move |this, window, cx| this.run_quick_action(id, window, cx),
            ));
        }

        // Prompt composer: rounded field with a circular send button.
        let prompt_entity = self.ai_prompt.clone();
        let send_disabled = self.ai.streaming;
        let input_row = h_flex()
            .w_full()
            .gap(px(8.0))
            .items_center()
            .px(px(12.0))
            .py(px(6.0))
            .rounded(th.radius_lg)
            .bg(th.bg_elevated)
            .border_1()
            .border_color(if self.ai.streaming { th.border } else { th.border_strong })
            .child(
                div().flex_1().min_w_0().child(
                    studio_input(&prompt_entity, &th).appearance(false),
                ),
            )
            .child(
                Label::new(if self.ai.streaming { "Running…" } else { "Ctrl+Enter" })
                    .text_size(px(11.0))
                    .text_color(th.fg_muted),
            )
            .child(cta_icon_button(
                key_id("ai_send"),
                IconName::ArrowUp,
                !send_disabled,
                &th,
                cx,
                move |this, window, cx| {
                    this.submit_ai_prompt(window, cx);
                },
            ));

        let _ = window;
        v_flex()
            .size_full()
            .min_h_0()
            .w_full()
            .p(px(12.0))
            .gap(px(8.0))
            .child(top)
            .child(
                div()
                    .id("ai_panel_scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .child(v_flex().w_full().gap(px(8.0)).children(content).children(transcript)),
            )
            .child(quick_row)
            .child(input_row)
            .into_any_element()
    }

    fn render_code_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme();
        let tabs: [(CodeTab, &'static str); 4] = [
            (CodeTab::Rust, "generated.rs"),
            (CodeTab::Json, "ComponentDoc JSON"),
            (CodeTab::Theme, "Theme Tokens RS"),
            (CodeTab::Diff, "Unified Diff"),
        ];
        let header = h_flex().w_full().items_center().justify_between().gap(px(4.0));
        let mut tabs_left = h_flex().gap(px(2.0)).items_center();
        for (tab, label) in tabs {
            let selected = self.code_tab == tab;
            let bg = if selected {
                th.bg_accent
            } else {
                StudioTheme::transparent()
            };
            let fg = if selected { th.fg_primary } else { th.fg_muted };
            tabs_left = tabs_left.child(
                div()
                    .id(("codetab", key_id(label)))
                    .px(px(9.0))
                    .py(px(4.0))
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
                    .text_size(px(12.0))
                    .font_weight(if selected {
                        FontWeight(600.0)
                    } else {
                        FontWeight(450.0)
                    })
                    .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        this.code_tab = tab;
                        cx.notify();
                    }))
                    .child(label),
            );
        }
        let stem = to_snake_case(&self.active_doc().name);
        let (cache_key, file_label, code, entity) = match self.code_tab {
            CodeTab::Rust => {
                let code = self.generated_rust();
                (
                    "rust",
                    format!("src/generated/{stem}.rs"),
                    code,
                    self.editor_rust.clone(),
                )
            }
            CodeTab::Json => {
                let code = self.generated_json();
                (
                    "json",
                    format!("components/{stem}.json"),
                    code,
                    self.editor_json.clone(),
                )
            }
            CodeTab::Theme => {
                let code = self.generated_theme();
                ("theme", "src/generated/theme.rs".to_string(), code, self.editor_rust.clone())
            }
            CodeTab::Diff => {
                let code = if self.ai.last_diff.trim().is_empty() {
                    "// No AI refinement yet. Ask AI Studio to refine a node; the unified diff of the last change appears here.".to_string()
                } else {
                    self.ai.last_diff.clone()
                };
                (
                    "diff",
                    "last AI refinement · unified diff".to_string(),
                    code,
                    self.editor_diff.clone(),
                )
            }
        };
        let line_count = code.lines().count();
        let code_for_copy = code.clone();
        if self.synced_code.get(cache_key).map(|s| s.as_str()) != Some(code.as_str()) {
            let code_for_editor = code.clone();
            entity.update(cx, |state, cx| {
                state.set_value(code_for_editor, window, cx);
            });
            self.synced_code.insert(cache_key, code.clone());
        }
        let active_name = self.active_doc().name.clone();

        let export_button = cta_button(
            key_id("write_to_project"),
            Some(IconName::Save),
            "Write to Project",
            true,
            &th,
            cx,
            move |this, _w, cx| {
                this.export_rust(cx);
            },
        );

        let read_only_note = match self.code_tab {
            CodeTab::Diff => self
                .ai
                .pending
                .as_ref()
                .map(|p| format!("Last refinement: {}", p.summary))
                .unwrap_or_else(|| "Diff appears after an AI refinement".to_string()),
            _ => "Deterministic output — zero studio runtime dependencies".to_string(),
        };

        v_flex()
            .size_full()
            .min_h_0()
            .w_full()
            .px(px(12.0))
            .pb(px(12.0))
            .pt(px(6.0))
            .gap(px(8.0))
            .child(header.child(tabs_left).child(
                h_flex()
                    .gap(px(3.0))
                    .items_center()
                    .child(chip_button(
                        key_id("code_copy"),
                        "Copy",
                        false,
                        true,
                        &th,
                        cx,
                        move |this, _w, cx| {
                            this.copy_to_clipboard(code_for_copy.clone(), "Copied generated output", cx);
                        },
                    ))
                    .child(chip_button(
                        key_id("code_copy_cargo"),
                        "Copy Cargo.toml",
                        false,
                        true,
                        &th,
                        cx,
                        move |this, _w, cx| this.copy_cargo_toml_snippet(cx),
                    ))
                    .child(chip_button(
                        key_id("code_starter"),
                        "Export Starter App",
                        false,
                        true,
                        &th,
                        cx,
                        move |this, _w, cx| this.export_starter_app_dialog(cx),
                    ))
                    .child(export_button),
            ))
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(
                        Label::new(format!("{file_label}  ·  {line_count} lines"))
                            .text_size(px(11.5))
                            .text_color(th.fg_muted),
                    )
                    .child(
                        Label::new(format!("{read_only_note}  ·  {active_name}"))
                            .text_size(px(11.0))
                            .text_color(th.fg_muted),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .rounded(th.radius_md)
                    .border_1()
                    .border_color(th.border)
                    .bg(th.bg_canvas)
                    .overflow_hidden()
                    .child(
                        Editor::new(&entity)
                            .readonly(true)
                            .bordered(false)
                            .appearance(false)
                            .bg(th.bg_canvas)
                            .text_color(th.fg_primary)
                            .size_full(),
                    ),
            )
            .into_any_element()
    }

    fn render_problems_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme();
        let (errors, warnings) = self.problem_counts();
        let sandbox_status = self.sandbox.status_label();
        let running = self.sandbox.status == SandboxStatus::Running;
        let sandbox_mode = self.sandbox.mode;
        let logs: Vec<String> = self.sandbox.logs.clone();
        let issues = self.problems.clone();
        let mono = STUDIO_MONO;
        let active_name = self.active_doc().name.clone();
        let log_count = logs.len();

        let mut header = h_flex().w_full().items_center().gap(px(4.0)).flex_wrap();
        header = header
            .child(
                Label::new(format!("{errors} errors · {warnings} warnings"))
                    .text_size(px(12.0))
                    .font_weight(FontWeight(600.0))
                    .text_color(if errors > 0 { th.danger } else { th.success }),
            )
            .child(div().w(px(6.0)))
            .child(chip_button(
                key_id("sb_check"),
                "Check",
                sandbox_mode == Some(SandboxMode::Check) && running,
                !running,
                &th,
                cx,
                move |this, _w, cx| this.run_sandbox(SandboxMode::Check, cx),
            ))
            .child(chip_button(
                key_id("sb_run"),
                "Run",
                sandbox_mode == Some(SandboxMode::Run) && running,
                !running,
                &th,
                cx,
                move |this, _w, cx| this.run_sandbox(SandboxMode::Run, cx),
            ))
            .child(chip_button(
                key_id("sb_clear"),
                "Clear log",
                false,
                !running && log_count > 0,
                &th,
                cx,
                move |this, _w, cx| {
                    this.sandbox.logs.clear();
                    cx.notify();
                },
            ))
            .child(
                Label::new(sandbox_status)
                    .text_size(px(11.5))
                    .text_color(if running {
                        th.fg_primary
                    } else if self.sandbox.status == SandboxStatus::Failed {
                        th.danger
                    } else {
                        th.fg_muted
                    }),
            );

        let mut issue_rows: Vec<AnyElement> = Vec::new();
        for issue in issues.iter().take(80) {
            let severity_color = match issue.severity {
                Severity::Error => th.danger,
                Severity::Warning => th.warning,
                Severity::Info => th.fg_muted,
            };
            let severity_label = match issue.severity {
                Severity::Error => "error",
                Severity::Warning => "warn",
                Severity::Info => "info",
            };
            let component_name = issue.component.clone();
            let node_id = issue.node_id;
            let row_hash = key_id(&format!("issue_{}_{}", issue.code, issue.message));
            let mut row = h_flex()
                .id(("issue", row_hash))
                .w_full()
                .gap(px(8.0))
                .items_start()
                .px(px(8.0))
                .py(px(4.0))
                .rounded(th.radius_sm)
                .hover(move |style| style.bg(th.bg_muted))
                .child(
                    div()
                        .w(px(36.0))
                        .flex_none()
                        .text_size(px(11.0))
                        .font_weight(FontWeight(600.0))
                        .text_color(severity_color)
                        .child(severity_label),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(th.fg_muted)
                        .child(issue.code.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .text_size(px(12.0))
                        .text_color(th.fg_secondary)
                        .child(issue.message.clone()),
                );
            if let Some(component) = component_name {
                let component_label = if component == active_name {
                    String::new()
                } else {
                    format!("  ·  {component}")
                };
                if component != active_name || node_id.is_some() {
                    if let Some(index) = self
                        .project
                        .components
                        .iter()
                        .position(|doc| doc.name == component)
                    {
                        row = row
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                if this.active_component != index {
                                    this.switch_component(index, window, cx);
                                }
                                if let Some(node_id) = node_id {
                                    this.select_node(Some(node_id), cx);
                                }
                                this.focus_handle.focus(window, cx);
                                cx.notify();
                            }));
                    }
                }
                if !component_label.is_empty() {
                    row = row.child(
                        div()
                            .text_size(px(11.0))
                            .text_color(th.fg_muted)
                            .child(component_label),
                    );
                }
            }
            issue_rows.push(row.into_any_element());
        }
        if issue_rows.is_empty() {
            issue_rows.push(
                div()
                    .px(px(8.0))
                    .py(px(6.0))
                    .text_size(px(12.0))
                    .text_color(th.fg_muted)
                    .child("No validation issues — the IR is clean.")
                    .into_any_element(),
            );
        }

        let mut log_lines: Vec<AnyElement> = Vec::new();
        let start = logs.len().saturating_sub(420);
        for line in &logs[start..] {
            let trimmed = line.trim_start();
            let color = if line.starts_with('$') {
                th.fg_primary
            } else if trimmed.starts_with("error") || line.contains(": error") || line.contains("error[") {
                th.danger
            } else if trimmed.starts_with("warning") || line.contains(": warning") || line.contains("warning[") {
                th.warning
            } else if trimmed.starts_with("Compiling") || trimmed.starts_with("Finished") || trimmed.starts_with("Checking") {
                th.fg_primary
            } else {
                th.fg_secondary
            };
            let text = if line.is_empty() {
                "\u{00A0}".to_string()
            } else {
                line.clone()
            };
            log_lines.push(
                div()
                    .text_size(px(11.0))
                    .font_family(mono)
                    .text_color(color)
                    .child(text)
                    .into_any_element(),
            );
        }
        if log_lines.is_empty() {
            log_lines.push(
                div()
                    .text_size(px(11.5))
                    .text_color(th.fg_muted)
                    .child("Run Check to compile the exported gpui-kit code with `cargo check` inside .gpui-forge/sandbox. The first run builds gpui-kit in a shared cache under %LOCALAPPDATA%\\GPUIForge\\sandbox-target; later runs are incremental.")
                    .into_any_element(),
            );
        }

        let _ = window;
        v_flex()
            .size_full()
            .min_h_0()
            .w_full()
            .p(px(12.0))
            .gap(px(8.0))
            .child(header)
            .child(
                h_flex()
                    .w_full()
                    .gap(px(12.0))
                    .items_start()
                    .child(
                        v_flex()
                            .w(px(320.0))
                            .flex_none()
                            .gap(px(4.0))
                            .child(
                                Label::new(format!("Validation & accessibility ({})", issues.len()))
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight(600.0))
                                    .text_color(th.fg_secondary),
                            )
                            .child(
                                div()
                                    .id("issues_scroll")
                                    .w_full()
                                    .max_h(px(168.0))
                                    .overflow_y_scroll()
                                    .child(v_flex().w_full().gap(px(1.0)).children(issue_rows)),
                            ),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(4.0))
                            .child(
                                Label::new(format!("Sandbox compiler output ({log_count} lines)"))
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight(600.0))
                                    .text_color(th.fg_secondary),
                            )
                            .child(
                                div()
                                    .id("sandbox_log_scroll")
                                    .w_full()
                                    .h(px(168.0))
                                    .overflow_y_scroll()
                                    .rounded(th.radius_md)
                                    .bg(th.bg_canvas)
                                    .border_1()
                                    .border_color(th.border)
                                    .p(px(8.0))
                                    .child(v_flex().w_full().gap(px(1.0)).children(log_lines)),
                            ),
                    ),
            )
            .into_any_element()
    }
}
