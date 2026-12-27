//! `forge-codegen` — deterministic `ComponentDoc` IR → Rust (`gpui-kit`) codegen.
//!
//! Three outputs share one source of truth:
//! - [`generate_component`]: one standalone `gpui-kit` module per component
//! - [`generate_theme`]: `theme.rs` with palettes, scales and `Theme::update`
//! - [`unified_diff`]: live diff between generated versions

pub mod component;
pub mod diff;
pub mod sandbox;
pub mod theme;

use forge_core::util::{rust_struct_name, to_snake_case};
use forge_core::{ComponentDoc, DesignTokens};
use std::path::PathBuf;

pub use component::{generate_component, generate_node_snippet, generated_state_preview};
pub use diff::{diff_summary, unified_diff, DiffSummary};
pub use sandbox::{
    cargo_toml_snippet, generate_generated_dir, generate_generated_files, generate_main_rs,
    generate_sandbox_files, generate_starter_app_files, start_cargo_toml, write_generated_files,
    GeneratedFile,
};
pub use theme::{color_expr, generate_theme, semantic_field_for, SEMANTIC_FIELDS};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Generate the `src/generated/` file list for a project: `theme.rs`, `mod.rs`
/// and one module per component.
pub fn generate_project(components: &[ComponentDoc], tokens: &DesignTokens) -> Vec<GeneratedFile> {
    let mut files = Vec::new();
    let module_names: Vec<String> = {
        let mut names = Vec::new();
        for doc in components {
            let module = to_snake_case(&rust_struct_name(&doc.name));
            if !names.contains(&module) {
                names.push(module);
            }
        }
        names
    };
    let mut mod_rs = String::from(
        "//! Generated component modules for GPUI Forge. Regenerate from the studio.\n\npub mod theme;\n",
    );
    for name in &module_names {
        mod_rs.push_str(&format!("pub mod {name};\n"));
    }
    files.push(GeneratedFile {
        path: "theme.rs".into(),
        contents: generate_theme(tokens),
    });
    files.push(GeneratedFile {
        path: "mod.rs".into(),
        contents: mod_rs,
    });
    for doc in components {
        let module = to_snake_case(&rust_struct_name(&doc.name));
        files.push(GeneratedFile {
            path: format!("{module}.rs"),
            contents: generate_component(doc, tokens, components),
        });
    }
    files
}

/// Write generated component files into `src/generated/` below a project root.
pub fn export_to_project(
    project_root: &std::path::Path,
    components: &[ComponentDoc],
    tokens: &DesignTokens,
) -> std::io::Result<Vec<PathBuf>> {
    let files = generate_generated_files(components, tokens);
    write_generated_files(&project_root.join("src").join("generated"), &files)
}

/// Write a minimal standalone Cargo app to `folder` for compile/run checks.
pub fn write_sandbox(
    folder: &std::path::Path,
    components: &[ComponentDoc],
    tokens: &DesignTokens,
) -> std::io::Result<Vec<PathBuf>> {
    let files = generate_sandbox_files(components, tokens);
    write_generated_files(folder, &files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::templates;

    fn assert_clean_rust(code: &str, label: &str) {
        assert!(!code.trim().is_empty(), "{label}: empty codegen");
        assert!(!code.contains("todo!("), "{label}: contains todo!()");
        assert!(!code.contains("unimplemented!("), "{label}: contains unimplemented!()");
        assert_eq!(
            code.matches('{').count(),
            code.matches('}').count(),
            "{label}: unbalanced braces"
        );
        assert_eq!(
            code.matches('(').count(),
            code.matches(')').count(),
            "{label}: unbalanced parentheses"
        );
    }

    #[test]
    fn generates_clean_code_for_every_template_component() {
        for info in templates::TEMPLATES {
            let project = templates::build_template(info.id).unwrap();
            let files = generate_project(&project.components, &project.tokens);
            assert_eq!(files.len(), project.components.len() + 2);
            let theme_file = files.iter().find(|f| f.path == "theme.rs").unwrap();
            assert_clean_rust(&theme_file.contents, &format!("{}/theme.rs", info.id));
            for doc in &project.components {
                let module = to_snake_case(&rust_struct_name(&doc.name));
                let file = files
                    .iter()
                    .find(|f| f.path == format!("{module}.rs"))
                    .unwrap_or_else(|| panic!("missing module for {}", doc.name));
                assert_clean_rust(&file.contents, &format!("{}/{}", info.id, module));
                assert!(file.contents.contains(&format!("pub struct {}", rust_struct_name(&doc.name))));
                assert!(file.contents.contains("impl Render for"));
                assert!(file.contents.contains("fn render("));
                assert!(file.contents.contains("use super::theme::Palette;"));
                assert!(file.contents.contains("Palette::for_mode(cx.theme().mode)"));
            }
        }
    }

    #[test]
    fn dashboard_codegen_is_deterministic_and_wires_states_and_events() {
        let project = templates::default_project();
        let files = generate_project(&project.components, &project.tokens);
        let dashboard = files.iter().find(|f| f.path == "dashboard.rs").unwrap();
        let code = &dashboard.contents;
        assert!(code.contains("pub struct Dashboard"));
        assert!(code.contains("is_loading: bool,"));
        assert!(code.contains("search_query: String,"));
        assert!(code.contains("loading(self.is_loading)"));
        assert!(code.contains("disabled(self.is_loading)"));
        assert!(code.contains("fn on_refresh(&mut self, _window: &mut Window, cx: &mut Context<Self>)"));
        assert!(code.contains("// TODO: wire handler `on_refresh`"));
        assert!(code.contains("on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.on_refresh(window, cx)))"));
        assert!(code.contains("InputState::new(window, cx)"));
        assert!(code.contains("Table::new()"));
        assert!(code.contains("TableBody::new()"));
        assert!(code.contains("Alert::success"));
        assert!(code.contains("Tag::success()"));
        assert!(code.contains(".child(\"Operational\")"), "override label should be inlined:\n{code}");
        assert!(code.contains("IconName::RefreshCw"));
        assert!(!code.contains("todo!()"));

        let again = generate_component(&project.components[0], &project.tokens, &project.components);
        assert_eq!(&again, code);

        let badge = files.iter().find(|f| f.path == "status_badge.rs").unwrap();
        assert!(badge.contents.contains("Tag::success()"));
        assert!(badge.contents.contains("Label") || badge.contents.contains("\"Status\""));
    }

    #[test]
    fn all_supported_controls_emit_their_gpui_kit_widgets() {
        use forge_core::registry;
        use forge_core::NodeKind;
        let mut root = registry::default_node(NodeKind::VStack, "root");
        let mut children = Vec::new();
        for (index, kind) in NodeKind::ALL.iter().copied().enumerate() {
            let mut node = registry::default_node(kind, format!("node_{}", kind.as_str()));
            if kind == NodeKind::ComponentRef {
                node.props.target_id = None;
            }
            if kind == NodeKind::ResizableSplit {
                node.children.push(registry::default_node(NodeKind::Card, "split_left"));
                node.children.push(registry::default_node(NodeKind::Card, "split_right"));
            }
            if registry::spec(kind).accepts_children
                && !matches!(kind, NodeKind::ScrollArea | NodeKind::ResizableSplit | NodeKind::Card)
            {
                node.children.push(registry::default_node(NodeKind::Label, format!("label_{index}")));
            }
            children.push(node);
        }
        root.children = children;
        let mut doc = forge_core::ComponentDoc::new("KitchenSink", root);
        doc.state_vars.push(forge_core::StateVar {
            name: "is_open".into(),
            var_type: forge_core::StateVarType::Bool,
            initial: "false".into(),
        });
        if let Some(chart) = doc.root.children.iter_mut().find(|n| n.kind == NodeKind::Chart) {
            chart.props.chart_kind = "line".into();
        }
        if let Some(button) = doc.root.children.iter_mut().find(|n| n.kind == NodeKind::Button) {
            button.state_bindings.push(forge_core::StateBinding {
                prop: "disabled".into(),
                variable: "is_open".into(),
                var_type: forge_core::StateVarType::Bool,
                initial: "false".into(),
            });
            button.events.push(forge_core::EventBinding {
                event: "on_click".into(),
                handler: "on_submit".into(),
            });
        }
        let tokens = DesignTokens::default();
        let code = generate_component(&doc, &tokens, std::slice::from_ref(&doc));
        assert_clean_rust(&code, "kitchen_sink");
        let expected = [
            "Separator::horizontal()",
            "Dialog::new(cx)",
            "Notification::success",
            "Popover::new((",
            "canvas(",
            "Accordion::new((",
            "DatePicker::new(&self.",
            "NumberInput::new(&self.",
            "Slider::new(&self.",
            "Select::new(&self.",
            "RadioGroup::new((",
            "Switch::new((",
            "Checkbox::new((",
            "Textarea::new(&self.",
            "Input::new(&self.",
            "Empty::new()",
            "Skeleton::new()",
            "Progress::new((",
            "Icon::new(IconName::",
            "Avatar::new()",
            "Tag::",
            "Label::new(",
            "Button::new((",
            "TabBar::new((",
            "Table::new()",
            "v_flex()",
            "h_flex()",
            "on_submit",
        ];
        for needle in expected {
            assert!(code.contains(needle), "missing `{needle}` in kitchen sink output:\n{code}");
        }
    }

    #[test]
    fn node_snippet_is_scoped_and_unknown_ids_return_none() {
        let project = templates::default_project();
        let doc = &project.components[0];
        let table = doc
            .root
            .find(doc.root_id())
            .and_then(|root| {
                let mut found = None;
                root.walk(&mut |node, _| {
                    if node.kind == forge_core::NodeKind::Table {
                        found = Some(node.id);
                    }
                });
                found
            })
            .unwrap();
        let snippet = generate_node_snippet(doc, &project.tokens, &project.components, table).unwrap();
        assert!(snippet.contains("projects_table"));
        assert!(snippet.contains("Table::new()"));
        assert!(!snippet.contains("pub struct Dashboard"));
        assert!(
            generate_node_snippet(doc, &project.tokens, &project.components, uuid::Uuid::new_v4())
                .is_none()
        );
    }

    #[test]
    fn component_ref_overrides_are_applied_in_codegen() {
        let project = templates::default_project();
        let dashboard_code = generate_component(&project.components[0], &project.tokens, &project.components);
        assert!(
            dashboard_code.contains("Label::new(\"Operational\")") || dashboard_code.contains("\"Operational\""),
            "override label should be inlined:\n{dashboard_code}"
        );
        assert!(!dashboard_code.contains("Unresolved component reference"));
    }
}
