use forge_codegen::{generate_component, generate_theme};
use forge_core::templates;

fn main() {
    let out = std::path::PathBuf::from(
        std::env::args()
            .nth(1)
            .expect("usage: dump <output-dir>"),
    );
    std::fs::create_dir_all(&out).unwrap();
    let project = templates::default_project();
    std::fs::write(out.join("theme.rs"), generate_theme(&project.tokens)).unwrap();
    std::fs::write(
        out.join("dashboard.rs"),
        generate_component(&project.components[0], &project.tokens, &project.components),
    )
    .unwrap();
    for info in templates::TEMPLATES {
        let tp = templates::build_template(info.id).unwrap();
        for doc in &tp.components {
            std::fs::write(
                out.join(format!("{}_{}.rs", info.id, forge_core::to_snake_case(&doc.name))),
                generate_component(doc, &tp.tokens, &tp.components),
            )
            .unwrap();
        }
    }
    // Kitchen sink covering every registry kind.
    use forge_core::{registry, ComponentDoc, EventBinding, NodeKind, StateBinding, StateVar, StateVarType};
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
    let mut doc = ComponentDoc::new("KitchenSink", root);
    doc.state_vars.push(StateVar { name: "is_open".into(), var_type: StateVarType::Bool, initial: "false".into() });
    if let Some(button) = doc.root.children.iter_mut().find(|n| n.kind == NodeKind::Button) {
        button.state_bindings.push(StateBinding { prop: "disabled".into(), variable: "is_open".into(), var_type: StateVarType::Bool, initial: "false".into() });
        button.events.push(EventBinding { event: "on_click".into(), handler: "on_submit".into() });
    }
    std::fs::write(
        out.join("kitchen_sink.rs"),
        generate_component(&doc, &project.tokens, std::slice::from_ref(&doc)),
    )
    .unwrap();
    println!("dumped to {}", out.display());
}
