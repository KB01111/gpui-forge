//! Emits a standalone `gpui-kit` Rust module for a `ComponentDoc`.

use crate::theme::color_expr;
use forge_core::icons::is_known_icon;
use forge_core::util::{rust_ident, rust_string_literal as lit, rust_struct_name};
use forge_core::{
    markdown_lines, ComponentDoc, DesignTokens, Dimension, FontFamily, JustifyContent,
    MarkdownKind, Node, NodeKind, Props, Size, StateVarType, Style, AlignItems, FlexDirection,
    Overflow, PositionMode, ShadowLevel, TextAlign, UiState,
};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

fn sp(n: usize) -> String {
    "    ".repeat(n)
}

fn px_lit(value: f32) -> String {
    if value.fract() == 0.0 {
        format!("px({:.1})", value)
    } else {
        format!("px({:.3})", value)
    }
}

struct Chain {
    lines: Vec<String>,
    indent: usize,
}

impl Chain {
    fn new(indent: usize, head: impl AsRef<str>) -> Self {
        Self {
            lines: vec![format!("{}{}", sp(indent), head.as_ref())],
            indent,
        }
    }

    fn m(&mut self, method: impl AsRef<str>) -> &mut Self {
        self.lines
            .push(format!("{}.{}", sp(self.indent + 1), method.as_ref()));
        self
    }

    fn m_if(&mut self, condition: bool, method: impl AsRef<str>) -> &mut Self {
        if condition {
            self.m(method);
        }
        self
    }

    fn into_lines(self) -> Vec<String> {
        self.lines
    }
}

#[derive(Debug, Clone)]
enum EntityKind {
    Input,
    Textarea,
    Slider,
    DatePicker,
    Select,
}

#[derive(Debug, Clone)]
struct EntitySpec {
    kind: EntityKind,
    placeholder: String,
    default_value: String,
    masked: bool,
    min: f32,
    max: f32,
    step: f32,
    progress: f32,
    date: Option<(i16, i8, i8)>,
    options: Vec<String>,
    selected_index: usize,
}

struct EntityField {
    name: String,
    spec: EntitySpec,
}

struct EmitCtx<'a> {
    doc: &'a ComponentDoc,
    tokens: &'a DesignTokens,
    components: &'a [ComponentDoc],
    counter: usize,
    imports: BTreeSet<&'static str>,
    state_fields: Vec<(String, StateVarType, String)>,
    state_types: BTreeMap<String, StateVarType>,
    state_initials: BTreeMap<String, String>,
    entity_fields: Vec<EntityField>,
    int_fields: Vec<(String, usize)>,
    handlers: Vec<String>,
    uses_fluent: bool,
    uses_disableable: bool,
    uses_sizable: bool,
}

impl<'a> EmitCtx<'a> {
    fn new(doc: &'a ComponentDoc, tokens: &'a DesignTokens, components: &'a [ComponentDoc]) -> Self {
        Self {
            doc,
            tokens,
            components,
            counter: 0,
            imports: BTreeSet::new(),
            state_fields: Vec::new(),
            state_types: BTreeMap::new(),
            state_initials: BTreeMap::new(),
            entity_fields: Vec::new(),
            int_fields: Vec::new(),
            handlers: Vec::new(),
            uses_fluent: false,
            uses_disableable: false,
            uses_sizable: false,
        }
    }

    fn next_id(&mut self) -> usize {
        self.counter += 1;
        self.counter
    }

    fn import(&mut self, key: &'static str) {
        self.imports.insert(key);
    }

    fn add_state_field(&mut self, name: &str, var_type: StateVarType, initial: &str) {
        if !forge_core::util::valid_var_name(name) || self.state_types.contains_key(name) {
            return;
        }
        self.state_types.insert(name.to_string(), var_type);
        self.state_initials
            .insert(name.to_string(), initial.to_string());
        self.state_fields
            .push((name.to_string(), var_type, initial.to_string()));
    }

    fn collect_bindings(&mut self, node: &Node) {
        for binding in &node.state_bindings {
            self.add_state_field(&binding.variable, binding.var_type, &binding.initial);
        }
    }

    fn add_entity_field(&mut self, spec: EntitySpec) -> String {
        let id = self.next_id();
        let name = format!(
            "{}_state_{}",
            match spec.kind {
                EntityKind::Input => "input",
                EntityKind::Textarea => "textarea",
                EntityKind::Slider => "slider",
                EntityKind::DatePicker => "date_picker",
                EntityKind::Select => "select",
            },
            id
        );
        self.entity_fields.push(EntityField {
            name: name.clone(),
            spec,
        });
        name
    }

    fn add_int_field(&mut self, initial: usize) -> String {
        let id = self.next_id();
        let name = format!("selection_state_{id}");
        self.int_fields.push((name.clone(), initial));
        name
    }

    fn register_handler(&mut self, raw: &str) -> String {
        let mut ident = rust_ident(raw);
        if ident == "new" || ident == "render" {
            ident.push_str("_handler");
        }
        if !self.handlers.contains(&ident) {
            self.handlers.push(ident.clone());
        }
        ident
    }

    /// `Some(var)` when a node binds a boolean prop (`checked`, `loading`, `disabled`)
    /// to a state variable of type bool that exists on the generated struct.
    fn bool_binding(&self, node: &Node, prop: &str) -> Option<String> {
        node.state_bindings
            .iter()
            .find(|b| {
                b.prop == prop
                    && b.var_type == StateVarType::Bool
                    && self.state_types.get(&b.variable) == Some(&StateVarType::Bool)
            })
            .map(|b| b.variable.clone())
    }

    fn string_binding(&self, node: &Node, prop: &str) -> Option<String> {
        node.state_bindings
            .iter()
            .find(|b| {
                b.prop == prop
                    && b.var_type == StateVarType::String
                    && self.state_types.get(&b.variable) == Some(&StateVarType::String)
            })
            .map(|b| b.variable.clone())
    }
}

fn apply_prop_overrides(props: &mut Props, overrides: &BTreeMap<String, String>) {
    if overrides.is_empty() {
        return;
    }
    for (key, raw) in overrides {
        let Ok(mut value) = serde_json::to_value(&*props) else {
            return;
        };
        let Some(obj) = value.as_object_mut() else {
            return;
        };
        if !obj.contains_key(key) {
            continue;
        }
        let candidate = serde_json::from_str::<serde_json::Value>(raw)
            .unwrap_or_else(|_| serde_json::Value::String(raw.clone()));
        obj.insert(key.clone(), candidate);
        if let Ok(parsed) = serde_json::from_value::<Props>(value) {
            *props = parsed;
        }
    }
}

fn resolve_ref_root(ctx: &EmitCtx, node: &Node, inline_stack: &[Uuid]) -> Option<Node> {
    let target_id = node.props.target_id?;
    if target_id == ctx.doc.id || inline_stack.contains(&target_id) || inline_stack.len() >= 6 {
        return None;
    }
    let target = ctx.components.iter().find(|c| c.id == target_id)?;
    let mut root = target.root.clone();
    apply_prop_overrides(&mut root.props, &node.props.prop_overrides);
    Some(root)
}

fn collect_nodes(ctx: &mut EmitCtx, node: &Node, inline_stack: &mut Vec<Uuid>) {
    ctx.collect_bindings(node);
    if node.kind == NodeKind::ComponentRef {
        if let Some(target_id) = node.props.target_id {
            if let Some(root) = resolve_ref_root(ctx, node, inline_stack) {
                inline_stack.push(target_id);
                collect_nodes(ctx, &root, inline_stack);
                inline_stack.pop();
            }
        }
        return;
    }
    for child in &node.children {
        collect_nodes(ctx, child, inline_stack);
    }
}

#[derive(Clone)]
struct RenderEnv {
    is_root: bool,
    parent_dir: FlexDirection,
    inline_stack: Vec<Uuid>,
}

fn size_method(size: Size) -> Option<&'static str> {
    match size {
        Size::Xs => Some("xsmall()"),
        Size::Sm => Some("small()"),
        Size::Md => None,
        Size::Lg => Some("large()"),
    }
}

fn push_size(ctx: &mut EmitCtx, chain: &mut Chain, size: Size) {
    if let Some(method) = size_method(size) {
        ctx.uses_sizable = true;
        chain.m(method);
    }
}

fn button_variant_method(variant: &str) -> &'static str {
    match variant {
        "secondary" => "secondary()",
        "outline" => "outline()",
        "ghost" => "ghost()",
        "danger" => "danger()",
        "success" => "success()",
        "warning" => "warning()",
        "info" => "info()",
        "link" => "link()",
        "text" => "text()",
        _ => "primary()",
    }
}

fn token_len(ctx: &EmitCtx, value: &str) -> Option<f32> {
    ctx.tokens.resolve_len(value).ok()
}

fn font_token_px(ctx: &EmitCtx, key: &str, fallback: f32) -> f32 {
    ctx.tokens
        .typography
        .sizes
        .get(key)
        .copied()
        .unwrap_or(fallback)
}

fn effective_font_px(ctx: &EmitCtx, node: &Node) -> Option<f32> {
    if let Some(value) = &node.style.font_size {
        return Some(token_len(ctx, value).unwrap_or(14.0));
    }
    match node.kind {
        NodeKind::Heading => {
            let key = match node.props.heading_level {
                1 => "2xl",
                2 => "xl",
                3 => "lg",
                _ => "md",
            };
            let fallback = match node.props.heading_level {
                1 => 26.0,
                2 => 20.0,
                3 => 16.0,
                _ => 14.0,
            };
            Some(font_token_px(ctx, key, fallback))
        }
        NodeKind::Label | NodeKind::Text => {
            let key = match node.props.size {
                Size::Xs => "xs",
                Size::Sm => "sm",
                Size::Md => "md",
                Size::Lg => "lg",
            };
            let fallback = match node.props.size {
                Size::Xs => 11.0,
                Size::Sm => 12.0,
                Size::Md => 14.0,
                Size::Lg => 16.0,
            };
            Some(font_token_px(ctx, key, fallback))
        }
        _ => None,
    }
}

fn heading_weight(level: u8) -> f32 {
    match level {
        1 => 700.0,
        2 => 600.0,
        3 => 600.0,
        _ => 500.0,
    }
}

fn align_method(align: AlignItems) -> &'static str {
    match align {
        AlignItems::Start => "items_start()",
        AlignItems::Center => "items_center()",
        AlignItems::End => "items_end()",
        AlignItems::Stretch => "items_stretch()",
    }
}

fn justify_method(justify: JustifyContent) -> Option<&'static str> {
    match justify {
        JustifyContent::Start => None,
        JustifyContent::Center => Some("justify_center()"),
        JustifyContent::End => Some("justify_end()"),
        JustifyContent::Between => Some("justify_between()"),
        JustifyContent::Around => Some("justify_around()"),
        JustifyContent::Evenly => Some("justify_evenly()"),
    }
}

fn push_edge_methods(
    methods: &mut Vec<String>,
    prefix: &str,
    edges: &forge_core::Edges4,
    ctx: &EmitCtx,
) {
    let values = [
        ("t", token_len(ctx, &edges.top)),
        ("r", token_len(ctx, &edges.right)),
        ("b", token_len(ctx, &edges.bottom)),
        ("l", token_len(ctx, &edges.left)),
    ];
    let resolved: Vec<Option<f32>> = values.iter().map(|(_, v)| *v).collect();
    let first = resolved[0].unwrap_or(0.0);
    let all_equal = resolved
        .iter()
        .all(|v| (*v).map(|x| (x - first).abs() < 0.001).unwrap_or(false));
    if all_equal && first.abs() > 0.001 {
        methods.push(format!("{prefix}({})", px_lit(first)));
        return;
    }
    for ((suffix, _), value) in values.iter().zip(resolved.iter()) {
        if let Some(value) = value {
            if value.abs() > 0.001 {
                methods.push(format!("{prefix}_{suffix}({})", px_lit(*value)));
            }
        }
    }
}

fn push_sizing(methods: &mut Vec<String>, ctx: &EmitCtx, node: &Node, env: &RenderEnv) {
    let l = &node.layout;
    let parent_row = env.parent_dir == FlexDirection::Row;
    let root_fill_both = env.is_root
        && matches!(l.width, Dimension::Fill)
        && matches!(l.height, Dimension::Fill);
    if root_fill_both {
        methods.push("size_full()".into());
    } else {
        match l.width {
            Dimension::Hug => {
                if env.is_root {
                    // No explicit width: let content hug inside the parent layout.
                }
            }
            Dimension::Fill => {
                if !env.is_root && parent_row {
                    methods.push("flex_1()".into());
                    methods.push("min_w_0()".into());
                } else {
                    methods.push("w_full()".into());
                }
            }
            Dimension::Fixed(w) => methods.push(format!("w({})", px_lit(w.max(0.0)))),
        }
        match l.height {
            Dimension::Hug => {
                if node.kind == NodeKind::Skeleton {
                    methods.push("min_h(px(14.0))".into());
                }
            }
            Dimension::Fill => {
                if !env.is_root && parent_row {
                    methods.push("h_full()".into());
                } else if !env.is_root {
                    methods.push("flex_1()".into());
                    methods.push("min_h_0()".into());
                } else {
                    methods.push("h_full()".into());
                }
            }
            Dimension::Fixed(h) => methods.push(format!("h({})", px_lit(h.max(0.0)))),
        }
    }
    for (field, value) in [
        ("min_w", &l.min_width),
        ("max_w", &l.max_width),
        ("min_h", &l.min_height),
        ("max_h", &l.max_height),
    ] {
        if let Some(value) = value {
            if let Some(px) = token_len(ctx, value) {
                methods.push(format!("{field}({})", px_lit(px.max(0.0))));
            }
        }
    }
    if l.flex_grow > 0.0 {
        methods.push(format!("flex_grow({:.2})", l.flex_grow));
    }
    if l.flex_shrink > 0.0 {
        methods.push(format!("flex_shrink({:.2})", l.flex_shrink));
    }
}

fn push_text_size(methods: &mut Vec<String>, ctx: &EmitCtx, node: &Node) -> Option<f32> {
    let effective_font = effective_font_px(ctx, node);
    let should_size = matches!(
        node.kind,
        NodeKind::Label | NodeKind::Heading | NodeKind::Text
    ) || node.style.font_size.is_some();
    if should_size {
        if let Some(px) = effective_font {
            methods.push(format!("text_size({})", px_lit(px.max(1.0))));
        }
    }
    effective_font
}

fn push_style_methods(methods: &mut Vec<String>, ctx: &EmitCtx, node: &Node) {
    let s: &Style = &node.style;
    if let Some(bg) = &s.background {
        methods.push(format!("bg({})", color_expr(bg, ctx.tokens, "bg_surface")));
    }
    if let Some(fg) = &s.foreground {
        methods.push(format!(
            "text_color({})",
            color_expr(fg, ctx.tokens, "fg_primary")
        ));
    }
    if s.border_width > 0.0 {
        methods.push(format!("border({})", px_lit(s.border_width.max(0.0))));
        let color = s
            .border_color
            .as_deref()
            .map(|c| color_expr(c, ctx.tokens, "border_default"))
            .unwrap_or_else(|| "p.border_default".to_string());
        methods.push(format!("border_color({color})"));
    } else if let Some(color) = &s.border_color {
        // Border colour without width: keep it meaningful for widgets that draw their own border.
        let _ = color;
    }
    if let Some(radius) = &s.radius {
        if let Some(px) = token_len(ctx, radius) {
            methods.push(format!("rounded({})", px_lit(px.max(0.0))));
        }
    }
    match s.shadow {
        ShadowLevel::None => {}
        ShadowLevel::Sm => methods.push("shadow_sm()".into()),
        ShadowLevel::Md => methods.push("shadow_md()".into()),
        ShadowLevel::Lg => methods.push("shadow_lg()".into()),
    }
    if let Some(opacity) = s.opacity {
        methods.push(format!("opacity({:.3})", opacity.clamp(0.0, 1.0)));
    }
    let effective_font = push_text_size(methods, ctx, node);
    let weight = s.font_weight.map(|w| w as f32).or_else(|| {
        if node.kind == NodeKind::Heading {
            Some(heading_weight(node.props.heading_level))
        } else {
            None
        }
    });
    if let Some(weight) = weight {
        methods.push(format!("font_weight(FontWeight({:.1}))", weight.clamp(100.0, 900.0)));
    }
    match s.font_family {
        FontFamily::Inherit => {}
        FontFamily::Sans => {
            methods.push(format!("font_family({})", lit(&ctx.tokens.typography.sans_family)));
        }
        FontFamily::Mono => {
            methods.push(format!("font_family({})", lit(&ctx.tokens.typography.mono_family)));
        }
    }
    if let Some(lh) = s.line_height {
        let base = effective_font.unwrap_or_else(|| font_token_px(ctx, "md", 14.0));
        methods.push(format!("line_height({})", px_lit((base * lh).max(1.0))));
    }
    match s.text_align {
        Some(TextAlign::Left) => methods.push("text_left()".into()),
        Some(TextAlign::Center) => methods.push("text_center()".into()),
        Some(TextAlign::Right) => methods.push("text_right()".into()),
        None => {}
    }
    if s.truncate {
        methods.push("truncate()".into());
    }
    if !node.visible {
        methods.push("opacity(0.0)".into());
    }
}

fn wrapper_chain(ctx: &mut EmitCtx, node: &Node, env: &RenderEnv, indent: usize) -> Vec<String> {
    let is_grid = node.layout.grid_columns.is_some_and(|cols| cols > 0);
    let base = if is_grid {
        "div()"
    } else if node.layout.direction == FlexDirection::Row {
        ctx.import("flex_h");
        "h_flex()"
    } else {
        ctx.import("flex_v");
        "v_flex()"
    };
    let mut methods: Vec<String> = Vec::new();

    if let Some(cols) = node.layout.grid_columns {
        if cols > 0 {
            methods.push("grid()".into());
            methods.push(format!("grid_cols({}u16)", cols));
        }
    }
    if let Some(gap) = token_len(ctx, &node.layout.gap) {
        if gap.abs() > 0.001 {
            methods.push(format!("gap({})", px_lit(gap)));
        }
    }
    push_edge_methods(&mut methods, "p", &node.layout.padding, ctx);
    push_edge_methods(&mut methods, "m", &node.layout.margin, ctx);
    push_sizing(&mut methods, ctx, node, env);
    methods.push(align_method(node.layout.align_items).into());
    if let Some(justify) = justify_method(node.layout.justify_content) {
        methods.push(justify.into());
    }
    match node.layout.overflow {
        Overflow::Visible => {}
        Overflow::Hidden => methods.push("overflow_hidden()".into()),
        Overflow::Scroll => {
            let id = ctx.next_id();
            methods.push(format!("id((\"forge\", {id}usize))"));
            methods.push("overflow_y_scroll()".into());
        }
    }
    if node.layout.wrap {
        methods.push("flex_wrap()".into());
    }
    if node.layout.position == PositionMode::Absolute {
        methods.push("absolute()".into());
        let insets = [
            ("top", &node.layout.inset.top),
            ("right", &node.layout.inset.right),
            ("bottom", &node.layout.inset.bottom),
            ("left", &node.layout.inset.left),
        ];
        for (edge, value) in insets {
            if let Some(px) = token_len(ctx, value) {
                methods.push(format!("{edge}({})", px_lit(px)));
            }
        }
    }
    push_style_methods(&mut methods, ctx, node);

    let mut lines = vec![format!("{}{}", sp(indent), base)];
    for method in methods {
        lines.push(format!("{}.{}", sp(indent + 1), method));
    }
    lines
}

fn append_child(lines: &mut Vec<String>, chain_indent: usize, child: Vec<String>) {
    lines.push(format!("{}.child(", sp(chain_indent)));
    lines.extend(child);
    lines.push(format!("{})", sp(chain_indent)));
}

fn label_expr(indent: usize, text: &str) -> Vec<String> {
    vec![format!("{}Label::new({})", sp(indent), lit(text))]
}

fn styled_label_expr(indent: usize, text: &str, extra: &[String]) -> Vec<String> {
    let mut c = Chain::new(indent, format!("Label::new({})", lit(text)));
    for method in extra {
        c.m(method);
    }
    c.into_lines()
}

fn render_node(ctx: &mut EmitCtx, node: &Node, env: &RenderEnv, indent: usize) -> Vec<String> {
    let mut lines = wrapper_chain(ctx, node, env, indent);
    let child_indent = indent + 2;
    let chain_indent = indent + 1;
    let child_env = RenderEnv {
        is_root: false,
        parent_dir: node.layout.direction,
        inline_stack: env.inline_stack.clone(),
    };
    let mut children: Vec<Vec<String>> = Vec::new();

    let accepts_children = forge_core::registry::spec(node.kind).accepts_children;
    if accepts_children {
        if node.kind == NodeKind::Card {
            if !node.props.title.trim().is_empty() {
                ctx.import("label");
                children.push(styled_label_expr(
                    child_indent,
                    &node.props.title,
                    &[
                        "font_weight(FontWeight(600.0))".into(),
                        format!("text_size({})", px_lit(font_token_px(ctx, "lg", 16.0))),
                    ],
                ));
            }
            if !node.props.description.trim().is_empty() {
                ctx.import("label");
                children.push(styled_label_expr(
                    child_indent,
                    &node.props.description,
                    &[
                        format!("text_size({})", px_lit(font_token_px(ctx, "sm", 12.0))),
                        "text_color(p.fg_muted)".into(),
                    ],
                ));
            }
        }
        if node.kind == NodeKind::ResizableSplit {
            for (index, child) in node.children.iter().enumerate() {
                if index > 0 {
                    children.push(vec![
                        format!("{}div()", sp(child_indent)),
                        format!("{}.w(px(1.0))", sp(child_indent + 1)),
                        format!("{}.h_full()", sp(child_indent + 1)),
                        format!("{}.min_h(px(24.0))", sp(child_indent + 1)),
                        format!("{}.bg(p.border_default)", sp(child_indent + 1)),
                    ]);
                }
                children.push(render_node(ctx, child, &child_env, child_indent));
            }
        } else {
            for child in &node.children {
                children.push(render_node(ctx, child, &child_env, child_indent));
            }
        }
    } else if node.kind == NodeKind::ComponentRef {
        ctx.import("label");
        if let Some(root) = resolve_ref_root(ctx, node, &env.inline_stack) {
            let target_id = node.props.target_id.unwrap_or_default();
            let mut inner_env = child_env.clone();
            inner_env.parent_dir = node.layout.direction;
            inner_env.inline_stack.push(target_id);
            children.push(render_node(ctx, &root, &inner_env, child_indent));
        } else {
            children.push(label_expr(
                child_indent,
                &format!(
                    "[Unresolved component reference: {}]",
                    node.props.label.trim()
                ),
            ));
        }
    } else {
        children.extend(widget_for(ctx, node, child_indent));
    }

    for child in children {
        append_child(&mut lines, chain_indent, child);
    }
    lines
}

fn widget_for(ctx: &mut EmitCtx, node: &Node, indent: usize) -> Vec<Vec<String>> {
    match node.kind {
        NodeKind::Label | NodeKind::Heading => {
            ctx.import("label");
            vec![label_expr(indent, &node.props.label)]
        }
        NodeKind::Text => {
            ctx.import("label");
            let lines = markdown_lines(&node.props.label);
            if lines.is_empty() {
                return vec![label_expr(indent, "")];
            }
            let heading_px = font_token_px(ctx, "xl", 20.0);
            lines
                .into_iter()
                .map(|line| match line.kind {
                    MarkdownKind::Heading => styled_label_expr(
                        indent,
                        &line.text,
                        &[
                            format!("text_size({})", px_lit(heading_px)),
                            "font_weight(FontWeight(700.0))".into(),
                        ],
                    ),
                    MarkdownKind::Bullet => label_expr(indent, &format!("• {}", line.text)),
                    MarkdownKind::Paragraph => label_expr(indent, &line.text),
                })
                .collect()
        }
        NodeKind::Button => vec![button_chain(ctx, node, indent, false)],
        NodeKind::IconButton => vec![button_chain(ctx, node, indent, true)],
        NodeKind::Tooltip => vec![tooltip_chain(ctx, node, indent)],
        NodeKind::Badge => vec![badge_chain(ctx, node, indent)],
        NodeKind::Avatar => vec![avatar_chain(ctx, node, indent)],
        NodeKind::Icon => vec![icon_chain(ctx, node, indent)],
        NodeKind::Progress => vec![progress_chain(ctx, node, indent)],
        NodeKind::Skeleton => {
            ctx.import("skeleton");
            vec![Chain::new(indent, "Skeleton::new()").into_lines()]
        }
        NodeKind::EmptyState => vec![empty_state_chain(ctx, node, indent)],
        NodeKind::Input => vec![input_chain(ctx, node, indent)],
        NodeKind::Textarea => vec![textarea_chain(ctx, node, indent)],
        NodeKind::Checkbox => vec![toggle_chain(ctx, node, indent, false)],
        NodeKind::Switch => vec![toggle_chain(ctx, node, indent, true)],
        NodeKind::RadioGroup => vec![radio_group_chain(ctx, node, indent)],
        NodeKind::Select => vec![select_chain(ctx, node, indent)],
        NodeKind::Slider => vec![slider_chain(ctx, node, indent)],
        NodeKind::NumberInput => vec![number_input_chain(ctx, node, indent)],
        NodeKind::DatePicker => vec![date_picker_chain(ctx, node, indent)],
        NodeKind::Table => vec![table_lines(ctx, node, indent)],
        NodeKind::List => vec![list_lines(ctx, node, indent)],
        NodeKind::Tree => vec![tree_lines(ctx, node, indent)],
        NodeKind::Accordion => vec![accordion_chain(ctx, node, indent)],
        NodeKind::Alert => vec![alert_chain(ctx, node, indent)],
        NodeKind::Dialog => vec![dialog_lines(ctx, node, indent)],
        NodeKind::Notification => vec![notification_chain(ctx, node, indent)],
        NodeKind::Popover => vec![popover_lines(ctx, node, indent)],
        NodeKind::Chart => vec![chart_lines(ctx, node, indent)],
        NodeKind::Divider => {
            ctx.import("separator");
            let mut c = Chain::new(indent, "Separator::horizontal()");
            if !node.props.label.trim().is_empty() {
                c.m(format!("label({})", lit(&node.props.label)));
            }
            vec![c.into_lines()]
        }
        NodeKind::TabBar => vec![tab_bar_chain(ctx, node, indent)],
        _ => Vec::new(),
    }
}

fn button_chain(ctx: &mut EmitCtx, node: &Node, indent: usize, icon_only: bool) -> Vec<String> {
    ctx.import("button");
    let p = &node.props;
    let id = ctx.next_id();
    let mut c = Chain::new(indent, format!("Button::new((\"forge\", {id}usize))"));
    let variant = if icon_only && p.variant == "primary" {
        "secondary"
    } else {
        p.variant.as_str()
    };
    let method = button_variant_method(variant);
    if method != "outline()" {
        ctx.import("button_trait");
    }
    c.m(method);
    if icon_only {
        let icon = p
            .icon
            .as_deref()
            .filter(|i| is_known_icon(i))
            .unwrap_or("Square");
        ctx.import("icon_name");
        c.m(format!("icon(IconName::{icon})"));
    } else {
        if !p.label.trim().is_empty() {
            c.m(format!("label({})", lit(&p.label)));
        }
        if let Some(icon) = p.icon.as_deref().filter(|i| is_known_icon(i)) {
            ctx.import("icon_name");
            c.m(format!("icon(IconName::{icon})"));
        }
    }
    push_size(ctx, &mut c, p.size);
    let loading_var = ctx.bool_binding(node, "loading");
    if let Some(var) = &loading_var {
        c.m(format!("loading(self.{var})"));
    } else if p.loading {
        c.m("loading(true)");
    }
    let disabled_var = ctx.bool_binding(node, "disabled");
    let disabled_expr = if let Some(var) = disabled_var {
        Some(format!("self.{var}"))
    } else if let Some(var) = &loading_var {
        Some(format!("self.{var}"))
    } else if p.disabled || p.loading {
        Some("true".to_string())
    } else {
        None
    };
    if let Some(expr) = disabled_expr {
        ctx.uses_disableable = true;
        c.m(format!("disabled({expr})"));
    }
    let mut accessible = p.accessibility_label.clone();
    if accessible.trim().is_empty() && icon_only {
        if let Some(icon) = &p.icon {
            accessible = split_icon_label(icon);
        }
    }
    if !accessible.trim().is_empty() {
        c.m(format!("accessibility_label({})", lit(&accessible)));
        if icon_only {
            c.m(format!("tooltip({})", lit(&accessible)));
        }
    }
    attach_click_event(ctx, node, &mut c);
    c.into_lines()
}

fn split_icon_label(icon: &str) -> String {
    icon.chars()
        .enumerate()
        .fold(String::new(), |mut out, (i, ch)| {
            if i > 0 && ch.is_ascii_uppercase() {
                out.push(' ');
            }
            out.push(ch);
            out
        })
}

fn attach_click_event(ctx: &mut EmitCtx, node: &Node, c: &mut Chain) {
    for event in &node.events {
        if event.event == "on_click" || event.event.is_empty() {
            let handler = ctx.register_handler(&event.handler);
            c.m(format!(
                "on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.{handler}(window, cx)))"
            ));
        }
    }
}

fn tooltip_chain(ctx: &mut EmitCtx, node: &Node, indent: usize) -> Vec<String> {
    ctx.import("button");
    ctx.import("button_trait");
    ctx.import("icon_name");
    let p = &node.props;
    let icon = p
        .icon
        .as_deref()
        .filter(|i| is_known_icon(i))
        .unwrap_or("Info");
    let id = ctx.next_id();
    let mut c = Chain::new(indent, format!("Button::new((\"forge\", {id}usize))"));
    c.m("ghost()");
    c.m(format!("icon(IconName::{icon})"));
    push_size(ctx, &mut c, p.size);
    if !p.label.trim().is_empty() {
        c.m(format!("tooltip({})", lit(&p.label)));
        c.m(format!("accessibility_label({})", lit(&p.label)));
    }
    attach_click_event(ctx, node, &mut c);
    c.into_lines()
}

fn badge_chain(ctx: &mut EmitCtx, node: &Node, indent: usize) -> Vec<String> {
    ctx.import("tag");
    let p = &node.props;
    let ctor = match p.variant.as_str() {
        "secondary" => "Tag::secondary()",
        "success" => "Tag::success()",
        "warning" => "Tag::warning()",
        "danger" => "Tag::danger()",
        "info" => "Tag::info()",
        _ => "Tag::primary()",
    };
    let mut c = Chain::new(indent, ctor);
    if !p.label.trim().is_empty() {
        c.m(format!("child({})", lit(&p.label)));
    }
    push_size(ctx, &mut c, p.size);
    c.into_lines()
}

fn avatar_chain(ctx: &mut EmitCtx, node: &Node, indent: usize) -> Vec<String> {
    ctx.import("avatar");
    let p = &node.props;
    let mut c = Chain::new(indent, "Avatar::new()");
    if !p.label.trim().is_empty() {
        c.m(format!("name({})", lit(&p.label)));
    } else if let Some(icon) = p.icon.as_deref().filter(|i| is_known_icon(i)) {
        ctx.import("icon_name");
        c.m(format!("placeholder(IconName::{icon})"));
    }
    push_size(ctx, &mut c, p.size);
    c.into_lines()
}

fn icon_chain(ctx: &mut EmitCtx, node: &Node, indent: usize) -> Vec<String> {
    ctx.import("icon");
    ctx.import("icon_name");
    let icon = node
        .props
        .icon
        .as_deref()
        .filter(|i| is_known_icon(i))
        .unwrap_or("Square");
    let mut c = Chain::new(indent, format!("Icon::new(IconName::{icon})"));
    push_size(ctx, &mut c, node.props.size);
    c.into_lines()
}

fn progress_chain(ctx: &mut EmitCtx, node: &Node, indent: usize) -> Vec<String> {
    ctx.import("progress");
    let id = ctx.next_id();
    let value = node.props.progress.clamp(0.0, 100.0);
    let mut c = Chain::new(
        indent,
        format!("Progress::new((\"forge\", {id}usize)).value({value:.1})"),
    );
    if node.props.loading || ctx.bool_binding(node, "loading").is_some() {
        let loading = ctx
            .bool_binding(node, "loading")
            .map(|v| format!("self.{v}"))
            .unwrap_or_else(|| "true".to_string());
        c.m(format!("loading({loading})"));
    }
    c.into_lines()
}

fn empty_state_chain(ctx: &mut EmitCtx, node: &Node, indent: usize) -> Vec<String> {
    ctx.import("empty");
    let p = &node.props;
    let mut header = String::from("EmptyHeader::new()");
    if let Some(icon) = p.icon.as_deref().filter(|i| is_known_icon(i)) {
        ctx.import("icon");
        ctx.import("icon_name");
        header.push_str(&format!(
            ".media(EmptyMedia::new().child(Icon::new(IconName::{icon})))"
        ));
    }
    if !p.title.trim().is_empty() {
        header.push_str(&format!(".title(EmptyTitle::new().child({}))", lit(&p.title)));
    }
    if !p.description.trim().is_empty() {
        header.push_str(&format!(
            ".description(EmptyDescription::new().child({}))",
            lit(&p.description)
        ));
    }
    let mut c = Chain::new(indent, "Empty::new()");
    c.m(format!("header({header})"));
    c.into_lines()
}

fn parse_iso_date(value: &str) -> Option<(i16, i8, i8)> {
    let mut parts = value.trim().split('-');
    let (Some(y), Some(m), Some(d), None) = (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return None;
    };
    let (Ok(y), Ok(m), Ok(d)) = (y.parse::<i16>(), m.parse::<i8>(), d.parse::<i8>()) else {
        return None;
    };
    if (1..=9999).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d) {
        Some((y, m, d))
    } else {
        None
    }
}

fn input_value_initial(ctx: &EmitCtx, node: &Node) -> String {
    if let Some(var) = ctx.string_binding(node, "value") {
        if let Some(initial) = ctx.state_initials.get(&var) {
            return initial.clone();
        }
    }
    node.props.value.clone()
}

fn input_chain(ctx: &mut EmitCtx, node: &Node, indent: usize) -> Vec<String> {
    ctx.import("input");
    let p = &node.props;
    let field = ctx.add_entity_field(EntitySpec {
        kind: EntityKind::Input,
        placeholder: p.placeholder.clone(),
        default_value: input_value_initial(ctx, node),
        masked: p.password,
        min: 0.0,
        max: 0.0,
        step: 1.0,
        progress: 0.0,
        date: None,
        options: Vec::new(),
        selected_index: 0,
    });
    let mut c = Chain::new(indent, format!("Input::new(&self.{field})"));
    push_size(ctx, &mut c, p.size);
    c.m_if(p.clearable, "cleanable(true)");
    c.m_if(p.password, "mask_toggle()");
    if let Some(icon) = p.icon.as_deref().filter(|i| is_known_icon(i)) {
        ctx.import("icon");
        ctx.import("icon_name");
        c.m(format!("prefix(Icon::new(IconName::{icon}))"));
    }
    if let Some(var) = ctx.bool_binding(node, "disabled") {
        c.m(format!("disabled(self.{var})"));
    } else if p.disabled {
        c.m("disabled(true)");
    }
    let label = if !p.label.trim().is_empty() {
        p.label.clone()
    } else {
        p.accessibility_label.clone()
    };
    if !label.trim().is_empty() {
        c.m(format!("aria_label({})", lit(&label)));
    }
    c.into_lines()
}

fn textarea_chain(ctx: &mut EmitCtx, node: &Node, indent: usize) -> Vec<String> {
    ctx.import("textarea");
    let p = &node.props;
    let field = ctx.add_entity_field(EntitySpec {
        kind: EntityKind::Textarea,
        placeholder: p.placeholder.clone(),
        default_value: input_value_initial(ctx, node),
        masked: false,
        min: 0.0,
        max: 0.0,
        step: 1.0,
        progress: 0.0,
        date: None,
        options: Vec::new(),
        selected_index: 0,
    });
    let mut c = Chain::new(indent, format!("Textarea::new(&self.{field})"));
    push_size(ctx, &mut c, p.size);
    if let Some(var) = ctx.bool_binding(node, "disabled") {
        c.m(format!("disabled(self.{var})"));
    } else if p.disabled {
        c.m("disabled(true)");
    }
    let label = if !p.label.trim().is_empty() {
        p.label.clone()
    } else {
        p.accessibility_label.clone()
    };
    if !label.trim().is_empty() {
        c.m(format!("aria_label({})", lit(&label)));
    }
    c.into_lines()
}

fn toggle_chain(ctx: &mut EmitCtx, node: &Node, indent: usize, is_switch: bool) -> Vec<String> {
    ctx.import(if is_switch { "switch" } else { "checkbox" });
    let p = &node.props;
    let id = ctx.next_id();
    let ctor = if is_switch { "Switch" } else { "Checkbox" };
    let mut c = Chain::new(indent, format!("{ctor}::new((\"forge\", {id}usize))"));
    if !p.label.trim().is_empty() {
        c.m(format!("label({})", lit(&p.label)));
    }
    let checked_var = ctx.bool_binding(node, "checked");
    if let Some(var) = &checked_var {
        c.m(format!("checked(self.{var})"));
    } else {
        c.m(format!("checked({})", p.checked));
    }
    let disabled_static = if let Some(var) = ctx.bool_binding(node, "disabled") {
        ctx.uses_disableable = true;
        c.m(format!("disabled(self.{var})"));
        true
    } else if p.disabled {
        ctx.uses_disableable = true;
        c.m("disabled(true)");
        true
    } else {
        false
    };
    if !disabled_static && (checked_var.is_some() || node.events.iter().any(|e| e.event == "on_click")) {
        let mut body = String::new();
        if let Some(var) = &checked_var {
            body.push_str(&format!("this.{var} = *checked; "));
        }
        for event in &node.events {
            if event.event == "on_click" || event.event.is_empty() {
                let handler = ctx.register_handler(&event.handler);
                body.push_str(&format!("this.{handler}(window, cx); "));
            }
        }
        body.push_str("cx.notify();");
        c.m(format!(
            "on_click(cx.listener(|this, checked: &bool, window, cx| {{ {body} }}))"
        ));
    }
    c.into_lines()
}

fn radio_group_chain(ctx: &mut EmitCtx, node: &Node, indent: usize) -> Vec<String> {
    ctx.import("radio");
    let p = &node.props;
    let id = ctx.next_id();
    let selected = if p.options.is_empty() {
        0
    } else {
        p.selected_index.min(p.options.len() - 1)
    };
    let field = ctx.add_int_field(selected);
    let mut c = Chain::new(indent, format!("RadioGroup::new((\"forge\", {id}usize))"));
    c.m(format!("selected_index(Some(self.{field}))"));
    if let Some(var) = ctx.bool_binding(node, "disabled") {
        c.m(format!("disabled(self.{var})"));
    } else if p.disabled {
        c.m("disabled(true)");
    }
    if !p.options.is_empty() {
        c.m("children([");
        for (index, option) in p.options.iter().enumerate() {
            let radio_id = ctx.next_id();
            let mut line = format!(
                "{sp}Radio::new((\"forge\", {radio_id}usize)).label({label}).checked(self.{field} == {index}usize)",
                sp = sp(indent + 2),
                label = lit(if option.label.is_empty() {
                    option.value.as_str()
                } else {
                    option.label.as_str()
                }),
            );
            if option.disabled {
                line.push_str(".disabled(true)");
            }
            line.push(',');
            c.lines.push(line);
        }
        c.lines.push(format!("{}])", sp(indent + 1)));
        c.m(format!(
            "on_click(cx.listener(|this, index: &usize, _, cx| {{ this.{field} = *index; cx.notify(); }}))"
        ));
    }
    c.into_lines()
}

fn select_chain(ctx: &mut EmitCtx, node: &Node, indent: usize) -> Vec<String> {
    ctx.import("select");
    let p = &node.props;
    let labels: Vec<String> = p
        .options
        .iter()
        .map(|o| {
            if o.label.is_empty() {
                o.value.clone()
            } else {
                o.label.clone()
            }
        })
        .collect();
    let selected = if labels.is_empty() {
        0
    } else {
        p.selected_index.min(labels.len() - 1)
    };
    let field = ctx.add_entity_field(EntitySpec {
        kind: EntityKind::Select,
        placeholder: p.placeholder.clone(),
        default_value: String::new(),
        masked: false,
        min: 0.0,
        max: 0.0,
        step: 1.0,
        progress: 0.0,
        date: None,
        options: labels,
        selected_index: selected,
    });
    let mut c = Chain::new(indent, format!("Select::new(&self.{field})"));
    c.m_if(!p.placeholder.trim().is_empty(), format!("placeholder({})", lit(&p.placeholder)));
    let label = if !p.label.trim().is_empty() {
        p.label.clone()
    } else {
        p.accessibility_label.clone()
    };
    if !label.trim().is_empty() {
        c.m(format!("accessibility_label({})", lit(&label)));
    }
    if let Some(var) = ctx.bool_binding(node, "disabled") {
        c.m(format!("disabled(self.{var})"));
    } else if p.disabled {
        c.m("disabled(true)");
    }
    c.into_lines()
}

fn slider_chain(ctx: &mut EmitCtx, node: &Node, indent: usize) -> Vec<String> {
    ctx.import("slider");
    let p = &node.props;
    let min = p.min.min(p.max);
    let max = p.max.max(p.min);
    let span = (max - min).max(0.0);
    let field = ctx.add_entity_field(EntitySpec {
        kind: EntityKind::Slider,
        placeholder: String::new(),
        default_value: String::new(),
        masked: false,
        min: if span > 0.0 { min } else { 0.0 },
        max: if span > 0.0 { max } else { 100.0 },
        step: if p.step > 0.0 { p.step } else { 1.0 },
        progress: p.progress.clamp(0.0, 100.0),
        date: None,
        options: Vec::new(),
        selected_index: 0,
    });
    let mut c = Chain::new(indent, format!("Slider::new(&self.{field})"));
    if let Some(var) = ctx.bool_binding(node, "disabled") {
        c.m(format!("disabled(self.{var})"));
    } else if p.disabled {
        c.m("disabled(true)");
    }
    c.into_lines()
}

fn number_input_chain(ctx: &mut EmitCtx, node: &Node, indent: usize) -> Vec<String> {
    ctx.import("number_input");
    let p = &node.props;
    let field = ctx.add_entity_field(EntitySpec {
        kind: EntityKind::Input,
        placeholder: p.placeholder.clone(),
        default_value: input_value_initial(ctx, node),
        masked: false,
        min: 0.0,
        max: 0.0,
        step: 1.0,
        progress: 0.0,
        date: None,
        options: Vec::new(),
        selected_index: 0,
    });
    let mut c = Chain::new(indent, format!("NumberInput::new(&self.{field})"));
    c.m_if(
        !p.placeholder.trim().is_empty(),
        format!("placeholder({})", lit(&p.placeholder)),
    );
    push_size(ctx, &mut c, p.size);
    if let Some(var) = ctx.bool_binding(node, "disabled") {
        ctx.uses_disableable = true;
        c.m(format!("disabled(self.{var})"));
    } else if p.disabled {
        ctx.uses_disableable = true;
        c.m("disabled(true)");
    }
    c.into_lines()
}

fn date_picker_chain(ctx: &mut EmitCtx, node: &Node, indent: usize) -> Vec<String> {
    ctx.import("date_picker");
    let p = &node.props;
    let date = parse_iso_date(&p.value);
    if date.is_some() {
        ctx.import("calendar_date");
    }
    let field = ctx.add_entity_field(EntitySpec {
        kind: EntityKind::DatePicker,
        placeholder: p.placeholder.clone(),
        default_value: String::new(),
        masked: false,
        min: 0.0,
        max: 0.0,
        step: 1.0,
        progress: 0.0,
        date,
        options: Vec::new(),
        selected_index: 0,
    });
    let mut c = Chain::new(indent, format!("DatePicker::new(&self.{field})"));
    c.m_if(
        !p.placeholder.trim().is_empty(),
        format!("placeholder({})", lit(&p.placeholder)),
    );
    c.into_lines()
}

fn table_lines(ctx: &mut EmitCtx, node: &Node, indent: usize) -> Vec<String> {
    ctx.import("table");
    let p = &node.props;
    let ci = indent + 1;
    let mut lines = vec![format!("{}Table::new()", sp(indent))];
    // Header
    lines.push(format!("{}.child(", sp(ci)));
    lines.push(format!("{}TableHeader::new()", sp(ci + 1)));
    if !p.columns.is_empty() {
        lines.push(format!("{}.child(", sp(ci + 2)));
        lines.push(format!("{}TableRow::new().children([", sp(ci + 3)));
        for column in &p.columns {
            lines.push(format!("{}TableHead::new().child({}),", sp(ci + 4), lit(column)));
        }
        lines.push(format!("{}])", sp(ci + 3)));
        lines.push(format!("{})", sp(ci + 2)));
    }
    lines.push(format!("{})", sp(ci)));
    // Body
    lines.push(format!("{}.child(", sp(ci)));
    lines.push(format!("{}TableBody::new()", sp(ci + 1)));
    if !p.rows.is_empty() {
        lines.push(format!("{}.children([", sp(ci + 2)));
        for row in &p.rows {
            if row.is_empty() {
                lines.push(format!("{}TableRow::new(),", sp(ci + 3)));
            } else {
                lines.push(format!("{}TableRow::new().children([", sp(ci + 3)));
                for cell in row {
                    lines.push(format!("{}TableCell::new().child({}),", sp(ci + 4), lit(cell)));
                }
                lines.push(format!("{}]),", sp(ci + 3)));
            }
        }
        lines.push(format!("{}])", sp(ci + 2)));
    }
    lines.push(format!("{})", sp(ci)));
    lines
}

fn list_lines(ctx: &mut EmitCtx, node: &Node, indent: usize) -> Vec<String> {
    ctx.import("flex_v");
    ctx.import("label");
    let p = &node.props;
    let selected = if p.items.is_empty() {
        0
    } else {
        p.selected_index.min(p.items.len() - 1)
    };
    let field = ctx.add_int_field(selected);
    if !p.items.is_empty() {
        ctx.uses_fluent = true;
    }
    let ci = indent + 1;
    let mut lines = vec![format!("{}v_flex()", sp(indent)), format!("{}.w_full()", sp(ci))];
    if p.items.is_empty() {
        if !p.label.trim().is_empty() {
            lines.push(format!("{}.child(Label::new({}))", sp(ci), lit(&p.label)));
        }
        return lines;
    }
    lines.push(format!("{}.gap(px(2.0))", sp(ci)));
    for (index, item) in p.items.iter().enumerate() {
        let row_id = ctx.next_id();
        lines.push(format!("{}.child(", sp(ci)));
        lines.push(format!("{}div()", sp(ci + 1)));
        lines.push(format!("{}.id((\"forge\", {row_id}usize))", sp(ci + 2)));
        lines.push(format!("{}.w_full()", sp(ci + 2)));
        lines.push(format!("{}.px(px(12.0))", sp(ci + 2)));
        lines.push(format!("{}.py(px(8.0))", sp(ci + 2)));
        lines.push(format!("{}.rounded(px(6.0))", sp(ci + 2)));
        lines.push(format!(
            "{}.when(self.{field} == {index}usize, |el| el.bg(p.bg_accent))",
            sp(ci + 2)
        ));
        lines.push(format!(
            "{}.hover(|style| style.bg(p.bg_muted))",
            sp(ci + 2)
        ));
        lines.push(format!(
            "{}.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {{ this.{field} = {index}usize; cx.notify(); }}))",
            sp(ci + 2)
        ));
        lines.push(format!("{}.child(Label::new({}))", sp(ci + 2), lit(item)));
        lines.push(format!("{})", sp(ci + 1)));
    }
    lines
}

fn tree_lines(ctx: &mut EmitCtx, node: &Node, indent: usize) -> Vec<String> {
    ctx.import("flex_v");
    ctx.import("label");
    let p = &node.props;
    let ci = indent + 1;
    let mut lines = vec![
        format!("{}v_flex()", sp(indent)),
        format!("{}.w_full()", sp(ci)),
        format!("{}.gap(px(2.0))", sp(ci)),
    ];
    for item in &p.tree {
        let row_id = ctx.next_id();
        let glyph = if item.expanded { "▾" } else { "▸" };
        let text = format!("{glyph} {}", item.label);
        let pad = 6.0 + 14.0 * item.depth as f32;
        lines.push(format!("{}.child(", sp(ci)));
        lines.push(format!("{}div()", sp(ci + 1)));
        lines.push(format!("{}.id((\"forge\", {row_id}usize))", sp(ci + 2)));
        lines.push(format!("{}.w_full()", sp(ci + 2)));
        lines.push(format!("{}.pl({})", sp(ci + 2), px_lit(pad)));
        lines.push(format!("{}.py(px(4.0))", sp(ci + 2)));
        if item.selected {
            lines.push(format!("{}.rounded(px(4.0))", sp(ci + 2)));
            lines.push(format!("{}.bg(p.bg_accent)", sp(ci + 2)));
        }
        lines.push(format!("{}.child(Label::new({}))", sp(ci + 2), lit(&text)));
        lines.push(format!("{})", sp(ci + 1)));
    }
    lines
}

fn accordion_chain(ctx: &mut EmitCtx, node: &Node, indent: usize) -> Vec<String> {
    ctx.import("accordion");
    let p = &node.props;
    let id = ctx.next_id();
    let mut c = Chain::new(indent, format!("Accordion::new((\"forge\", {id}usize))"));
    c.m("multiple(true)");
    for section in &p.sections {
        c.m(format!(
            "item(|item| item.title({}).open({}).child({}))",
            lit(&section.title),
            section.open,
            lit(&section.content)
        ));
    }
    c.into_lines()
}

fn alert_chain(ctx: &mut EmitCtx, node: &Node, indent: usize) -> Vec<String> {
    ctx.import("alert");
    let p = &node.props;
    let id = ctx.next_id();
    let ctor = match p.variant.as_str() {
        "success" => "Alert::success",
        "warning" => "Alert::warning",
        "error" => "Alert::error",
        _ => "Alert::info",
    };
    let mut c = Chain::new(
        indent,
        format!("{ctor}((\"forge\", {id}usize), {})", lit(&p.label)),
    );
    if !p.title.trim().is_empty() {
        c.m(format!("title({})", lit(&p.title)));
    }
    if let Some(icon) = p.icon.as_deref().filter(|i| is_known_icon(i)) {
        ctx.import("icon_name");
        c.m(format!("icon(IconName::{icon})"));
    }
    c.into_lines()
}

fn dialog_lines(ctx: &mut EmitCtx, node: &Node, indent: usize) -> Vec<String> {
    ctx.import("dialog");
    ctx.import("button");
    ctx.import("label");
    ctx.import("flex_v");
    let p = &node.props;
    let trigger_id = ctx.next_id();
    let ci = indent + 1;
    let trigger_label = if p.trigger_label.trim().is_empty() {
        "Open dialog"
    } else {
        p.trigger_label.as_str()
    };
    let mut lines = vec![format!("{}Dialog::new(cx)", sp(indent))];
    if !p.title.trim().is_empty() {
        lines.push(format!("{}.title({})", sp(ci), lit(&p.title)));
    }
    lines.push(format!(
        "{}.trigger(Button::new((\"forge\", {trigger_id}usize)).outline().label({}))",
        sp(ci),
        lit(trigger_label)
    ));
    lines.push(format!("{}.content(move |content, _window, _cx| {{", sp(ci)));
    let body_indent = ci + 1;
    lines.push(format!("{}content.child(", sp(body_indent)));
    lines.push(format!("{}v_flex()", sp(body_indent + 1)));
    lines.push(format!("{}.gap(px(8.0))", sp(body_indent + 2)));
    if !p.label.trim().is_empty() {
        lines.push(format!(
            "{}.child(Label::new({}))",
            sp(body_indent + 2),
            lit(&p.label)
        ));
    }
    if !p.description.trim().is_empty() {
        lines.push(format!(
            "{}.child(Label::new({}).text_color(p.fg_muted))",
            sp(body_indent + 2),
            lit(&p.description)
        ));
    }
    lines.push(format!("{})", sp(body_indent)));
    lines.push(format!("{}}})", sp(ci)));
    lines
}

fn notification_chain(ctx: &mut EmitCtx, node: &Node, indent: usize) -> Vec<String> {
    ctx.import("button");
    ctx.import("notification");
    ctx.import("window_ext");
    let p = &node.props;
    let id = ctx.next_id();
    let ctor = match p.variant.as_str() {
        "info" => "Notification::info",
        "warning" => "Notification::warning",
        "error" => "Notification::error",
        _ => "Notification::success",
    };
    let trigger_label = if p.trigger_label.trim().is_empty() {
        "Show notification"
    } else {
        p.trigger_label.as_str()
    };
    let mut note = format!("{ctor}({})", lit(&p.label));
    if !p.title.trim().is_empty() {
        note.push_str(&format!(".title({})", lit(&p.title)));
    }
    if let Some(icon) = p.icon.as_deref().filter(|i| is_known_icon(i)) {
        ctx.import("icon_name");
        note.push_str(&format!(".icon(IconName::{icon})"));
    }
    let mut c = Chain::new(indent, format!("Button::new((\"forge\", {id}usize))"));
    c.m("outline()");
    c.m(format!("label({})", lit(trigger_label)));
    c.m(format!(
        "on_click(cx.listener(move |_this, _: &ClickEvent, window, cx| {{ window.push_notification({note}, cx); }}))"
    ));
    c.into_lines()
}

fn popover_lines(ctx: &mut EmitCtx, node: &Node, indent: usize) -> Vec<String> {
    ctx.import("popover");
    ctx.import("button");
    ctx.import("label");
    ctx.import("flex_v");
    let p = &node.props;
    let id = ctx.next_id();
    let trigger_id = ctx.next_id();
    let ci = indent + 1;
    let trigger_label = if p.trigger_label.trim().is_empty() {
        "Open popover"
    } else {
        p.trigger_label.as_str()
    };
    let mut lines = vec![format!("{}Popover::new((\"forge\", {id}usize))", sp(indent))];
    lines.push(format!(
        "{}.trigger(Button::new((\"forge\", {trigger_id}usize)).outline().label({}))",
        sp(ci),
        lit(trigger_label)
    ));
    lines.push(format!("{}.content(move |_state, _window, _cx| {{", sp(ci)));
    let body_indent = ci + 1;
    lines.push(format!("{}v_flex()", sp(body_indent)));
    lines.push(format!("{}.w(px(280.0))", sp(body_indent + 1)));
    lines.push(format!("{}.p(px(12.0))", sp(body_indent + 1)));
    lines.push(format!("{}.gap(px(6.0))", sp(body_indent + 1)));
    lines.push(format!("{}.bg(p.bg_surface)", sp(body_indent + 1)));
    lines.push(format!("{}.rounded(px(8.0))", sp(body_indent + 1)));
    if !p.title.trim().is_empty() {
        lines.push(format!(
            "{}.child(Label::new({}).font_weight(FontWeight(600.0)))",
            sp(body_indent + 1),
            lit(&p.title)
        ));
    }
    if !p.label.trim().is_empty() {
        lines.push(format!(
            "{}.child(Label::new({}).text_color(p.fg_muted))",
            sp(body_indent + 1),
            lit(&p.label)
        ));
    }
    lines.push(format!("{}}})", sp(ci)));
    lines
}

fn tab_bar_chain(ctx: &mut EmitCtx, node: &Node, indent: usize) -> Vec<String> {
    ctx.import("tab");
    let p = &node.props;
    let id = ctx.next_id();
    let selected = if p.options.is_empty() {
        0
    } else {
        p.selected_index.min(p.options.len() - 1)
    };
    if p.options.is_empty() {
        let mut c = Chain::new(indent, format!("TabBar::new((\"forge\", {id}usize))"));
        c.m("selected_index(0)");
        return c.into_lines();
    }
    let field = ctx.add_int_field(selected);
    let mut c = Chain::new(indent, format!("TabBar::new((\"forge\", {id}usize))"));
    c.m(format!("selected_index(self.{field})"));
    c.m("children([");
    for option in &p.options {
        let label = if option.label.is_empty() {
            option.value.as_str()
        } else {
            option.label.as_str()
        };
        c.lines.push(format!("{}Tab::new().label({}),", sp(indent + 2), lit(label)));
    }
    c.lines.push(format!("{}])", sp(indent + 1)));
    c.m(format!(
        "on_click(cx.listener(|this, index: &usize, _, cx| {{ this.{field} = *index; cx.notify(); }}))"
    ));
    c.into_lines()
}

fn chart_lines(ctx: &mut EmitCtx, node: &Node, indent: usize) -> Vec<String> {
    ctx.import("flex_v");
    ctx.import("flex_h");
    ctx.import("label");
    let p = &node.props;
    let ci = indent + 1;
    let mut lines = vec![
        format!("{}v_flex()", sp(indent)),
        format!("{}.size_full()", sp(ci)),
        format!("{}.gap(px(6.0))", sp(ci)),
    ];
    if !p.title.trim().is_empty() {
        lines.push(format!(
            "{}.child(Label::new({}).font_weight(FontWeight(600.0)))",
            sp(ci),
            lit(&p.title)
        ));
    }
    if !p.description.trim().is_empty() {
        lines.push(format!(
            "{}.child(Label::new({}).text_color(p.fg_muted).text_size({}))",
            sp(ci),
            lit(&p.description),
            px_lit(font_token_px(ctx, "sm", 12.0))
        ));
    }
    let values: Vec<f32> = p
        .chart_values
        .iter()
        .map(|v| if v.is_finite() { (*v).max(0.0) } else { 0.0 })
        .collect();
    if values.is_empty() {
        ctx.import("empty");
        lines.push(format!(
            "{}.child(Empty::new().header(EmptyHeader::new().title(EmptyTitle::new().child(\"No chart data\"))))",
            sp(ci)
        ));
        return lines;
    }
    let kind = p.chart_kind.as_str();
    if kind == "line" || kind == "area" {
        // Canvas-painted line/area primitive.
        let area = kind == "area";
        lines.push(format!("{}.child(", sp(ci)));
        let b = ci + 1;
        lines.push(format!("{}canvas(", sp(b)));
        lines.push(format!(
            "{}|bounds, _, _| bounds,",
            sp(b + 1)
        ));
        lines.push(format!("{}move |bounds, _, window, _cx| {{", sp(b + 1)));
        let d = b + 2;
        lines.push(format!("{}let w = bounds.size.width.as_f32();", sp(d)));
        lines.push(format!("{}let h = bounds.size.height.as_f32();", sp(d)));
        let values_lit: Vec<String> = values.iter().map(|v| format!("{v:.3}")).collect();
        lines.push(format!(
            "{}let values: [f32; {}] = [{}];",
            sp(d),
            values.len(),
            values_lit.join(", ")
        ));
        lines.push(format!(
            "{}let max = values.iter().copied().fold(0.0_f32, f32::max).max(1.0);",
            sp(d)
        ));
        lines.push(format!(
            "{}let step_x = if values.len() > 1 {{ w / (values.len() - 1) as f32 }} else {{ 0.0 }};",
            sp(d)
        ));
        lines.push(format!("{}let color = p.chart_1;", sp(d)));
        lines.push(format!(
            "{}let px_at = |i: usize| bounds.origin.x + px(step_x * i as f32);",
            sp(d)
        ));
        lines.push(format!(
            "{}let py_at = |v: f32| bounds.origin.y + px(h - 6.0 - (v / max) * (h - 16.0));",
            sp(d)
        ));
        if area {
            lines.push(format!("{}let mut area = PathBuilder::fill();", sp(d)));
            lines.push(format!(
                "{}area.move_to(point(bounds.origin.x, bounds.origin.y + px(h)));",
                sp(d)
            ));
            lines.push(format!(
                "{}for (i, v) in values.iter().enumerate() {{ area.line_to(point(px_at(i), py_at(*v))); }}",
                sp(d)
            ));
            lines.push(format!(
                "{}area.line_to(point(bounds.origin.x + px(w), bounds.origin.y + px(h)));",
                sp(d)
            ));
            lines.push(format!("{}area.close();", sp(d)));
            lines.push(format!(
                "{}if let Ok(path) = area.build() {{ window.paint_path(path, color.opacity(0.18)); }}",
                sp(d)
            ));
        }
        lines.push(format!("{}let mut line = PathBuilder::stroke(px(2.0));", sp(d)));
        lines.push(format!(
            "{}for (i, v) in values.iter().enumerate() {{",
            sp(d)
        ));
        lines.push(format!(
            "{}    if i == 0 {{ line.move_to(point(px_at(i), py_at(*v))); }} else {{ line.line_to(point(px_at(i), py_at(*v))); }}",
            sp(d)
        ));
        lines.push(format!("{}}}", sp(d)));
        lines.push(format!(
            "{}if let Ok(path) = line.build() {{ window.paint_path(path, color); }}",
            sp(d)
        ));
        lines.push(format!("{}}},", sp(b + 1)));
        lines.push(format!("{})", sp(b)));
        lines.push(format!("{}.size_full()", sp(b)));
        lines.push(format!("{}.min_h(px(90.0))", sp(b)));
        lines.push(format!("{})", sp(ci)));
    } else {
        // Bar primitive built from native flex divs.
        let max = values.iter().copied().fold(0.0_f32, f32::max).max(1.0);
        lines.push(format!("{}.child(", sp(ci)));
        let b = ci + 1;
        lines.push(format!("{}h_flex()", sp(b)));
        lines.push(format!("{}.w_full()", sp(b + 1)));
        lines.push(format!("{}.flex_1()", sp(b + 1)));
        lines.push(format!("{}.min_h(px(90.0))", sp(b + 1)));
        lines.push(format!("{}.items_end()", sp(b + 1)));
        lines.push(format!("{}.gap(px(6.0))", sp(b + 1)));
        lines.push(format!("{}.children([", sp(b + 1)));
        for (index, value) in values.iter().enumerate() {
            let height = 10.0 + 110.0 * (*value / max).clamp(0.0, 1.0);
            let color_index = index % 5 + 1;
            lines.push(format!(
                "{}div().flex_1().h({}).rounded(px(3.0)).bg(p.chart_{color_index}),",
                sp(b + 2),
                px_lit(height)
            ));
        }
        lines.push(format!("{}])", sp(b + 1)));
        lines.push(format!("{})", sp(ci)));
    }
    if !p.chart_labels.is_empty() {
        lines.push(format!("{}.child(", sp(ci)));
        let b = ci + 1;
        lines.push(format!("{}h_flex()", sp(b)));
        lines.push(format!("{}.w_full()", sp(b + 1)));
        lines.push(format!("{}.justify_between()", sp(b + 1)));
        lines.push(format!("{}.children([", sp(b + 1)));
        for label in &p.chart_labels {
            lines.push(format!(
                "{}Label::new({}).text_size({}),",
                sp(b + 2),
                lit(label),
                px_lit(font_token_px(ctx, "xs", 11.0))
            ));
        }
        lines.push(format!("{}])", sp(b + 1)));
        lines.push(format!("{})", sp(ci)));
    }
    lines
}

fn entity_initializer(field: &EntityField) -> String {
    let s = &field.spec;
    match s.kind {
        EntityKind::Input => {
            let mut init = format!(
                "cx.new(|cx| InputState::new(window, cx).placeholder({}).default_value({})",
                lit(&s.placeholder),
                lit(&s.default_value)
            );
            if s.masked {
                init.push_str(".masked(true)");
            }
            init.push(')');
            init
        }
        EntityKind::Textarea => format!(
            "cx.new(|cx| TextareaState::new(window, cx).placeholder({}).default_value({}))",
            lit(&s.placeholder),
            lit(&s.default_value)
        ),
        EntityKind::Slider => {
            let min = s.min;
            let max = s.max;
            let value = min + (max - min) * (s.progress / 100.0);
            format!(
                "cx.new(|_| SliderState::new().min({min:.3}).max({max:.3}).step({:.3}).default_value({value:.3}))",
                s.step
            )
        }
        EntityKind::DatePicker => match s.date {
            Some((y, m, d)) => format!(
                "cx.new(|cx| {{ let mut state = DatePickerState::new(window, cx); state.set_date(Date::Single(Some(jiff::civil::date({y}, {m}, {d}))), window, cx); state }})"
            ),
            None => "cx.new(|cx| DatePickerState::new(window, cx))".to_string(),
        },
        EntityKind::Select => {
            let selected = if s.options.is_empty() {
                "None".to_string()
            } else {
                format!(
                    "Some(IndexPath::default().row({}usize))",
                    s.selected_index.min(s.options.len() - 1)
                )
            };
            let items = if s.options.is_empty() {
                "Vec::<String>::new()".to_string()
            } else {
                let labels: Vec<String> = s
                    .options
                    .iter()
                    .map(|label| format!("String::from({})", lit(label)))
                    .collect();
                format!("vec![{}]", labels.join(", "))
            };
            format!(
                "cx.new(|cx| SelectState::new(SearchableVec::new({items}), {selected}, window, cx))"
            )
        }
    }
}

fn state_init_expr(var_type: StateVarType, initial: &str) -> String {
    match var_type {
        StateVarType::String => format!("String::from({})", lit(initial)),
        StateVarType::Bool => {
            if initial == "true" { "true".into() } else { "false".into() }
        }
        StateVarType::I32 => format!("{}_i32", initial.trim().parse::<i32>().unwrap_or(0)),
        StateVarType::U64 => format!("{}_u64", initial.trim().parse::<u64>().unwrap_or(0)),
        StateVarType::F32 => format!("{:.3}_f32", initial.trim().parse::<f32>().unwrap_or(0.0)),
    }
}

fn build_imports(ctx: &EmitCtx) -> String {
    let mut out = String::from("use gpui_kit::*;\n");
    if ctx.imports.contains("icon_name") {
        out.push_str("use gpui_kit::assets::IconName;\n");
    }
    if ctx.uses_fluent {
        out.push_str("use gpui_kit::prelude::FluentBuilder as _;\n");
    }
    let mut root_items: Vec<String> = vec!["ActiveTheme as _".into()];
    if ctx.imports.contains("flex_h") {
        root_items.push("h_flex".into());
    }
    if ctx.imports.contains("flex_v") {
        root_items.push("v_flex".into());
    }
    if ctx.uses_disableable {
        root_items.push("Disableable as _".into());
    }
    if ctx.uses_sizable {
        root_items.push("Sizable as _".into());
    }
    if ctx.imports.contains("window_ext") {
        root_items.push("WindowExt as _".into());
    }
    if ctx.imports.contains("index_path") || ctx.imports.contains("select") {
        root_items.push("IndexPath".into());
    }
    out.push_str(&format!(
        "use gpui_kit::component::{{{}}};\n",
        root_items.join(", ")
    ));
    let table_imports: &[(&str, &str)] = &[
        ("accordion", "use gpui_kit::component::accordion::Accordion;\n"),
        ("alert", "use gpui_kit::component::alert::Alert;\n"),
        ("avatar", "use gpui_kit::component::avatar::Avatar;\n"),
        ("button", "use gpui_kit::component::button::Button;\n"),
        ("button_trait", "use gpui_kit::component::button::ButtonVariants as _;\n"),
        ("calendar_date", "use gpui_kit::component::calendar::Date;\n"),
        ("checkbox", "use gpui_kit::component::checkbox::Checkbox;\n"),
        ("date_picker", "use gpui_kit::component::date_picker::{DatePicker, DatePickerState};\n"),
        ("dialog", "use gpui_kit::component::dialog::Dialog;\n"),
        ("empty", "use gpui_kit::component::empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle};\n"),
        ("icon", "use gpui_kit::component::Icon;\n"),
        ("input", "use gpui_kit::component::input::{Input, InputState};\n"),
        ("label", "use gpui_kit::component::label::Label;\n"),
        ("notification", "use gpui_kit::component::notification::Notification;\n"),
        ("number_input", "use gpui_kit::component::input::{InputState, NumberInput};\n"),
        ("popover", "use gpui_kit::component::popover::Popover;\n"),
        ("progress", "use gpui_kit::component::progress::Progress;\n"),
        ("radio", "use gpui_kit::component::radio::{Radio, RadioGroup};\n"),
        ("select", "use gpui_kit::component::select::{Select, SelectState, SearchableVec};\n"),
        ("separator", "use gpui_kit::component::separator::Separator;\n"),
        ("skeleton", "use gpui_kit::component::skeleton::Skeleton;\n"),
        ("slider", "use gpui_kit::component::slider::{Slider, SliderState};\n"),
        ("switch", "use gpui_kit::component::switch::Switch;\n"),
        ("tab", "use gpui_kit::component::tab::{Tab, TabBar};\n"),
        ("table", "use gpui_kit::component::table::{Table, TableBody, TableCell, TableHead, TableHeader, TableRow};\n"),
        ("tag", "use gpui_kit::component::tag::Tag;\n"),
        ("textarea", "use gpui_kit::component::input::{Textarea, TextareaState};\n"),
    ];
    let mut emitted_input_types = false;
    for (key, line) in table_imports {
        if !ctx.imports.contains(key) {
            continue;
        }
        // `input`, `number_input` and `textarea` all import from the input module;
        // merge them so `InputState` is never imported twice.
        if matches!(*key, "input" | "number_input" | "textarea") {
            if emitted_input_types {
                continue;
            }
            emitted_input_types = true;
            let mut names: Vec<&str> = Vec::new();
            if ctx.imports.contains("input") {
                names.extend(["Input", "InputState"]);
            }
            if ctx.imports.contains("number_input") {
                if !names.contains(&"InputState") {
                    names.push("InputState");
                }
                names.push("NumberInput");
            }
            if ctx.imports.contains("textarea") {
                names.extend(["Textarea", "TextareaState"]);
            }
            out.push_str(&format!(
                "use gpui_kit::component::input::{{{}}};\n",
                names.join(", ")
            ));
            continue;
        }
        out.push_str(line);
    }
    out.push_str("use super::theme::Palette;\n");
    out
}

/// Generate the complete Rust module for one component document.
pub fn generate_component(
    doc: &ComponentDoc,
    tokens: &DesignTokens,
    components: &[ComponentDoc],
) -> String {
    let struct_name = rust_struct_name(&doc.name);
    let mut ctx = EmitCtx::new(doc, tokens, components);
    for var in &doc.state_vars {
        ctx.add_state_field(&var.name, var.var_type, &var.initial);
    }
    let mut stack = Vec::new();
    collect_nodes(&mut ctx, &doc.root, &mut stack);

    let env = RenderEnv {
        is_root: true,
        parent_dir: FlexDirection::Column,
        inline_stack: Vec::new(),
    };
    let render_lines = render_node(&mut ctx, &doc.root, &env, 2);

    let mut out = String::new();
    out.push_str(&format!(
        "//! `{struct_name}` — generated by GPUI Forge from `components/{file}.json`.\n",
        file = forge_core::to_snake_case(&doc.name)
    ));
    if !doc.description.trim().is_empty() {
        let safe: String = doc
            .description
            .replace('\n', " ")
            .replace("//!", "")
            .chars()
            .take(160)
            .collect();
        out.push_str(&format!("//!\n//! {safe}\n"));
    }
    out.push_str("//!\n//! Uses the project's exported `theme::Palette`; keep `theme.rs` next to this file.\n\n");
    out.push_str(&build_imports(&ctx));
    out.push('\n');

    out.push_str("#[allow(dead_code)]\n");
    out.push_str(&format!("pub struct {struct_name} {{\n"));
    for (name, var_type, _) in &ctx.state_fields {
        out.push_str(&format!("    {name}: {},\n", var_type.rust_type()));
    }
    for field in &ctx.entity_fields {
        let ty = match field.spec.kind {
            EntityKind::Input => "Entity<InputState>",
            EntityKind::Textarea => "Entity<TextareaState>",
            EntityKind::Slider => "Entity<SliderState>",
            EntityKind::DatePicker => "Entity<DatePickerState>",
            EntityKind::Select => "Entity<SelectState<SearchableVec<String>>>",
        };
        out.push_str(&format!("    {}: {ty},\n", field.name));
    }
    for (name, _) in &ctx.int_fields {
        out.push_str(&format!("    {name}: usize,\n"));
    }
    out.push_str("}\n\n");

    let has_any_fields =
        !ctx.state_fields.is_empty() || !ctx.entity_fields.is_empty() || !ctx.int_fields.is_empty();
    let (window_param, cx_param) = if ctx.entity_fields.is_empty() {
        ("_window", "_cx")
    } else {
        ("window", "cx")
    };
    out.push_str(&format!("#[allow(dead_code)]\nimpl {struct_name} {{\n"));
    out.push_str(&format!(
        "    /// Create the component with its initial state and input entities.\n    pub fn new({window_param}: &mut Window, {cx_param}: &mut Context<Self>) -> Self {{\n"
    ));
    if !has_any_fields {
        out.push_str("        Self {}\n");
    } else {
        out.push_str("        Self {\n");
        for (name, var_type, initial) in &ctx.state_fields {
            out.push_str(&format!(
                "            {name}: {},\n",
                state_init_expr(*var_type, initial)
            ));
        }
        for field in &ctx.entity_fields {
            out.push_str(&format!("            {}: {},\n", field.name, entity_initializer(field)));
        }
        for (name, initial) in &ctx.int_fields {
            out.push_str(&format!("            {name}: {initial}usize,\n"));
        }
        out.push_str("        }\n");
    }
    out.push_str("    }\n");

    for handler in &ctx.handlers {
        out.push_str(&format!(
            "\n    /// Event handler for `{handler}`.\n    fn {handler}(&mut self, _window: &mut Window, cx: &mut Context<Self>) {{\n        // TODO: wire handler `{handler}` to your application logic.\n        cx.notify();\n    }}\n"
        ));
    }
    out.push_str("}\n\n");

    out.push_str(&format!("impl Render for {struct_name} {{\n"));
    out.push_str(
        "    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {\n",
    );
    out.push_str("        let p = Palette::for_mode(cx.theme().mode);\n");
    let uses_palette = render_lines.iter().any(|line| line.contains("p."));
    if !uses_palette {
        out.push_str("        let _ = &p;\n");
    }
    for line in render_lines {
        out.push_str(&line);
        out.push('\n');
    }
    out.push_str("    }\n");
    out.push_str("}\n");
    out
}

/// A compact read-only snippet for just one node, shown in the Inspector.
/// Returns `None` when the node id does not exist in `doc`.
pub fn generate_node_snippet(
    doc: &ComponentDoc,
    tokens: &DesignTokens,
    components: &[ComponentDoc],
    node_id: Uuid,
) -> Option<String> {
    let node = doc.find_node(node_id)?;
    let mut ctx = EmitCtx::new(doc, tokens, components);
    for var in &doc.state_vars {
        ctx.add_state_field(&var.name, var.var_type, &var.initial);
    }
    let mut stack = Vec::new();
    collect_nodes(&mut ctx, &doc.root, &mut stack);
    let env = RenderEnv {
        is_root: node.id == doc.root.id,
        parent_dir: if node.id == doc.root.id {
            FlexDirection::Column
        } else {
            doc.root
                .parent_of(node.id)
                .and_then(|(parent, _)| doc.find_node(parent))
                .map(|parent| parent.layout.direction)
                .unwrap_or(FlexDirection::Column)
        },
        inline_stack: Vec::new(),
    };
    let lines = render_node(&mut ctx, node, &env, 0);
    Some(format!(
        "// {} · {} · {}\n{}",
        node.name,
        node.kind.as_str(),
        node.props.size.as_str(),
        lines.join("\n")
    ))
}

/// Names used by the Tests and Inspector for theming/codegen status.
pub fn generated_state_preview(doc: &ComponentDoc) -> Vec<(String, String, String)> {
    doc.state_vars
        .iter()
        .map(|v| (v.name.clone(), v.var_type.rust_type().to_string(), v.var_type.initial_expr(&v.initial)))
        .collect()
}

/// Keep unused enums referenced for downstream code.
pub fn ui_state_hint(state: UiState) -> &'static str {
    state.as_str()
}
