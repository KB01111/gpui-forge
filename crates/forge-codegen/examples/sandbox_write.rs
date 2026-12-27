use forge_codegen::write_sandbox;
use forge_core::templates;

fn main() {
    let dir = std::path::PathBuf::from(
        std::env::args()
            .nth(1)
            .expect("usage: sandbox_write <dir> [template-id]"),
    );
    let template = std::env::args().nth(2);
    let project = match template.as_deref() {
        Some("kitchen_sink") => kitchen_sink_project(),
        Some(id) => templates::build_template(id).expect("known template"),
        None => templates::default_project(),
    };
    let _ = std::fs::remove_dir_all(&dir);
    let written = write_sandbox(&dir, &project.components, &project.tokens).unwrap();
    println!("wrote {} files to {}", written.len(), dir.display());
    for path in written {
        println!("  {}", path.display());
    }
}

fn kitchen_sink_project() -> forge_core::TemplateProject {
    use forge_core::{
        registry, ComponentDoc, DesignTokens, EventBinding, NodeKind, StateBinding, StateVar,
        StateVarType, TemplateProject, ViewportSize,
    };
    let tokens = DesignTokens::default();
    let mut root = registry::default_node(NodeKind::VStack, "root");
    let mut children = Vec::new();
    for (index, kind) in NodeKind::ALL.iter().copied().enumerate() {
        let mut node = registry::default_node(kind, format!("node_{}", kind.as_str()));
        if kind == NodeKind::ComponentRef {
            node.props.target_id = None;
        }
        if kind == NodeKind::Chart {
            node.props.chart_kind = "area".into();
        }
        if kind == NodeKind::ResizableSplit {
            node.children.push(registry::default_node(NodeKind::Card, "split_left"));
            node.children.push(registry::default_node(NodeKind::Card, "split_right"));
        }
        if registry::spec(kind).accepts_children
            && !matches!(
                kind,
                NodeKind::ScrollArea | NodeKind::ResizableSplit | NodeKind::Card
            )
        {
            node.children.push(registry::default_node(NodeKind::Label, format!("label_{index}")));
        }
        children.push(node);
    }
    root.children = children;
    let mut doc = ComponentDoc::new("KitchenSink", root);
    doc.state_vars.push(StateVar {
        name: "is_open".into(),
        var_type: StateVarType::Bool,
        initial: "false".into(),
    });
    for node in doc.root.children.iter_mut() {
        match node.kind {
            NodeKind::Button => {
                node.state_bindings.push(StateBinding {
                    prop: "disabled".into(),
                    variable: "is_open".into(),
                    var_type: StateVarType::Bool,
                    initial: "false".into(),
                });
                node.events.push(EventBinding {
                    event: "on_click".into(),
                    handler: "on_submit".into(),
                });
            }
            NodeKind::Checkbox | NodeKind::Switch => {
                node.state_bindings.push(StateBinding {
                    prop: "checked".into(),
                    variable: "is_open".into(),
                    var_type: StateVarType::Bool,
                    initial: "false".into(),
                });
                node.events.push(EventBinding {
                    event: "on_click".into(),
                    handler: "on_toggle".into(),
                });
            }
            NodeKind::ComponentRef => {
                node.props.target_id = Some(doc.id);
            }
            _ => {}
        }
    }
    // Valid self-reference target for the ref in the kitchen sink.
    let mut badge = registry::default_node(NodeKind::Badge, "root");
    badge.id = forge_core::det_uuid(777, 1);
    let mut badge_doc = ComponentDoc::new("KitchenBadge", badge);
    badge_doc.id = forge_core::det_uuid(777, 2);
    if let Some(comp_ref) = doc.root.children.iter_mut().find(|n| n.kind == NodeKind::ComponentRef) {
        comp_ref.props.target_id = Some(badge_doc.id);
    }
    TemplateProject {
        id: "kitchen_sink".into(),
        name: "Kitchen Sink".into(),
        description: String::new(),
        tokens,
        viewport: ViewportSize::default(),
        components: vec![doc, badge_doc],
    }
}
