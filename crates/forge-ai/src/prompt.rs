use crate::provider::{AiConfig, AiError, AiProvider, ChatMessage, ChatRequest, ProviderKind};
use forge_core::icons::is_known_icon;
use forge_core::patch::validate_ops;
use forge_core::registry::{all_specs, FieldControl, RegistryCategory};
use forge_core::validate::{validate_document, Severity, ValidationIssue};
use forge_core::{ComponentDoc, DesignTokens, PatchOp, ThemeMode, UiState};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

pub const DEFAULT_MAX_REPAIRS: u32 = 2;

pub const IR_SCHEMA_HELP: &str = r##"## ComponentDoc JSON schema

Top level:
{
  "schema_version": 1,
  "id": "<uuid v4>",
  "name": "PascalCaseRustName",
  "description": "one sentence describing the component",
  "state_vars": [ { "name": "is_loading", "var_type": "bool", "initial": "false" } ],
  "root": Node
}

Node:
{
  "id": "<unique uuid v4>",
  "name": "unique_snake_case_name",
  "kind": "<kind from the catalog below>",
  "layout": {
    "direction": "row" | "column",
    "gap": "space.md",
    "padding": { "top": "space.lg", "right": "space.lg", "bottom": "space.lg", "left": "space.lg" },
    "margin": { "top": "0", "right": "0", "bottom": "0", "left": "0" },
    "width": "hug" | "fill" | { "fixed": 320.0 },
    "height": "hug" | "fill" | { "fixed": 180.0 },
    "min_width": null | "160px",
    "max_width": null | "space.3xl",
    "min_height": null | "40px",
    "max_height": null | "space.3xl",
    "flex_grow": 0.0,
    "flex_shrink": 0.0,
    "align_items": "start" | "center" | "end" | "stretch",
    "justify_content": "start" | "center" | "end" | "between" | "around" | "evenly",
    "overflow": "visible" | "hidden" | "scroll",
    "wrap": false,
    "position": "relative" | "absolute",
    "inset": { "top": "0", "right": "0", "bottom": "0", "left": "0" },
    "grid_columns": null | 3
  },
  "style": {
    "background": null | "bg.surface" | "#112233",
    "foreground": null | "fg.primary" | "#112233",
    "border_color": null | "border.default",
    "border_width": 0.0,
    "radius": null | "radius.lg" | "8px",
    "shadow": "none" | "sm" | "md" | "lg",
    "opacity": null | 1.0,
    "font_size": null | "font.md",
    "font_weight": null | 600,
    "font_family": "inherit" | "sans" | "mono",
    "line_height": null | 1.5,
    "text_align": null | "left" | "center" | "right",
    "truncate": false
  },
  "props": { ...only the prop keys listed for this kind in the catalog... },
  "state_bindings": [ { "prop": "loading", "variable": "is_loading", "var_type": "bool", "initial": "false" } ],
  "events": [ { "event": "on_click", "handler": "on_submit" } ],
  "state_overrides": {
    "hover": { "background": "bg.accent", "foreground": null, "border_color": null, "opacity": null, "visible": null, "text_override": null, "icon": null, "disabled": null }
  },
  "visible": true,
  "locked": false,
  "children": [ Node, ... ]
}

Every field is optional when deserializing (schema defaults apply), but new documents should
include layout and style explicitly. Unknown prop keys and invalid enum values are REJECTED.

### Value syntax
- Colors: semantic token names from the design tokens (`bg.surface`, `fg.primary`, `accent.default`,
  `border.default`, …) or raw hex strings (`#rrggbb` / `#rrggbbaa`). Prefer semantic tokens.
- Lengths: spacing tokens (`space.xs`, `space.sm`, `space.md`, `space.lg`, `space.xl`, `space.2xl`),
  radius tokens (`radius.sm`, `radius.md`, `radius.lg`, `radius.full`), font tokens (`font.sm`,
  `font.md`, `font.lg`, `font.xl`, …) or pixel strings (`"12px"`, `"0"`).
- `var_type`: "bool" | "string" | "i32" | "u64" | "f32".
- `state_overrides` keys: "default" | "hover" | "active" | "disabled" | "loading" | "empty" | "error".
- `icon` fields take a Lucide icon name in PascalCase (e.g. "Search", "Plus", "Settings", "Check",
  "Mail", "User", "Bell", "Info", "ChartColumn", "FileCode").
- `events[].handler` is a snake_case Rust function name (e.g. "on_submit", "on_row_click").
- Layout rules: `h_stack`, `v_stack`, `box`, `card`, `scroll_area`, `resizable_split` accept children.
  Every other kind is a leaf and MUST NOT have children. The root should be a container
  (`v_stack`, `h_stack` or `box`) with width "fill" and height "fill" and a `bg.canvas` background.
- `table` props: `columns` (array of strings) and `rows` (array of arrays of strings, same length).
  `list` uses `items` (array of strings). `chart` uses `chart_kind` ("bar"|"line"|"area"),
  `chart_values` (numbers) and `chart_labels` (strings). `select`/`radio_group`/`tab_bar` use
  `options` ([{ "label": "…", "value": "…", "disabled": false, "description": "" }]).
  `accordion` uses `sections` ([{ "title": "…", "content": "…", "open": true }]).
  `tree` uses `tree` ([{ "label": "…", "depth": 0, "expanded": true, "selected": false }]).
"##;

fn field_control_summary(control: FieldControl) -> String {
    match control {
        FieldControl::Text => "string".to_string(),
        FieldControl::Multiline => "multiline string".to_string(),
        FieldControl::IconPicker => "icon name (PascalCase Lucide)".to_string(),
        FieldControl::Select(options) => format!("one of: {}", options.join(" | ")),
        FieldControl::Bool => "boolean".to_string(),
        FieldControl::Number { min, max, step } => {
            format!("number ({min}..{max}, step {step})")
        }
        FieldControl::Options => {
            "array of { label, value, disabled, description }".to_string()
        }
        FieldControl::Sections => "array of { title, content, open }".to_string(),
        FieldControl::TreeItems => {
            "array of { label, depth, expanded, selected }".to_string()
        }
        FieldControl::StringList => "array of strings".to_string(),
        FieldControl::TableColumns => "array of column header strings".to_string(),
        FieldControl::TableRows => "array of rows; each row is an array of cell strings".to_string(),
        FieldControl::ChartValues => "array of numbers".to_string(),
        FieldControl::ComponentTarget => "uuid of another reusable component".to_string(),
        FieldControl::KeyValue => "object mapping prop name → string override".to_string(),
    }
}

/// Compact catalog of every widget kind plus its supported prop keys.
pub fn registry_catalog() -> String {
    let mut out = String::new();
    let mut current_category: Option<RegistryCategory> = None;
    for spec in all_specs() {
        if current_category != Some(spec.category) {
            current_category = Some(spec.category);
            out.push_str(&format!("\n### {}\n", spec.category.label()));
        }
        let children = if spec.accepts_children {
            "accepts children"
        } else {
            "leaf — no children"
        };
        out.push_str(&format!(
            "- `{}` ({}) — {}. {children}.",
            spec.kind.as_str(),
            spec.display_name,
            spec.description
        ));
        let fields = spec.fields;
        if fields.is_empty() {
            out.push_str(" No props.\n");
        } else {
            let parts: Vec<String> = fields
                .iter()
                .map(|field| {
                    format!("`{}`: {}", field.key, field_control_summary(field.control))
                })
                .collect();
            out.push_str(&format!(" Props: {}.\n", parts.join("; ")));
        }
    }
    out
}

const EXAMPLE_ICONS: &[&str] = &[
    "Search", "Plus", "Check", "X", "Settings", "User", "Mail", "Lock", "Trash", "Copy",
    "Download", "Upload", "Bell", "Info", "CircleAlert", "CircleCheck", "TriangleAlert",
    "Calendar", "Clock", "Folder", "FileCode", "Table", "List", "ChartColumn", "Sparkles",
    "RefreshCw", "ArrowRight", "ChevronDown", "ChevronRight", "Eye", "Star", "House",
    "SlidersHorizontal", "LayoutGrid", "PanelLeft", "Menu", "Sun", "Moon", "Globe", "Shield",
    "Package", "Link", "Filter", "UserPlus", "Save", "Play", "Rocket", "Timer", "Command",
    "ClipboardCheck", "Inbox", "Square", "Minus", "Type", "Hash", "Badge", "Component",
];

/// Human-readable summary of the active design tokens for prompts.
pub fn tokens_summary(tokens: &DesignTokens) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "Preset: {} ({})\n",
        tokens.preset, tokens.preset
    ));
    out.push_str("Semantic colors (token name → light value / dark value):\n");
    let light = &tokens.light;
    let dark = &tokens.dark;
    for (key, light_value) in light.entries() {
        let dark_value = dark.get(key).unwrap_or("");
        out.push_str(&format!("  {key}: {light_value} / {dark_value}\n"));
    }
    let spacing: Vec<String> = tokens
        .spacing
        .iter()
        .map(|(key, px)| format!("space.{key}={px}px"))
        .collect();
    out.push_str(&format!("Spacing tokens: {}\n", spacing.join(", ")));
    let radii: Vec<String> = tokens
        .radius
        .iter()
        .map(|(key, px)| format!("radius.{key}={px}px"))
        .collect();
    out.push_str(&format!("Radius tokens: {}\n", radii.join(", ")));
    let fonts: Vec<String> = tokens
        .typography
        .sizes
        .iter()
        .map(|(key, px)| format!("font.{key}={px}px"))
        .collect();
    out.push_str(&format!("Typography tokens: {}\n", fonts.join(", ")));
    out.push_str(&format!(
        "Fonts: sans={:?}, mono={:?}\n",
        tokens.typography.sans_family, tokens.typography.mono_family
    ));
    out
}

fn icon_hint() -> String {
    let icons: Vec<&str> = EXAMPLE_ICONS
        .iter()
        .copied()
        .filter(|name| is_known_icon(name))
        .collect();
    icons.join(", ")
}

pub fn create_system_prompt() -> String {
    format!(
        r##"You are GPUI Forge's native component designer for gpui-kit (Rust/GPUI on Windows).
You translate plain-language UI requests into a complete, valid ComponentDoc JSON IR that is
rendered as REAL gpui-kit widgets and exported as Rust code. You never produce HTML, CSS or
JavaScript.

{IR_SCHEMA_HELP}

## Component catalog (kinds and prop keys)
{catalog}

## Rules
1. Output MUST be a single JSON object: {{"summary": "<one sentence>", "component": <ComponentDoc>}}.
   No markdown fences, no prose outside the JSON.
2. Use ONLY kinds and prop keys from the catalog. Never invent prop keys; unknown keys fail validation.
3. Every node `id` must be a fresh, unique UUID v4 string.
4. Use semantic design tokens from the provided token summary for colors, spacing, radii and font
   sizes. Avoid raw hex unless the user explicitly asks for a specific color.
5. Build realistic, polished layouts: a root v_stack/h_stack/box with width "fill", height "fill",
   padding "space.lg"/"space.xl", a gap, background "bg.canvas" and foreground "fg.primary".
   Group content in `card` containers (title/description props + children) and use `h_stack` rows
   with width "fill" for toolbars and stat rows. Cards in an h_stack should use width "fill" and
   flex_grow 1.0 to share space evenly.
6. Provide realistic mock data for table/list/chart/tree/accordion/select/radio_group/tab_bar nodes.
7. Wire state and events when useful: `state_vars` plus `state_bindings` (e.g. button `loading`
   bound to `is_loading`, checkbox/switch `checked` bound to a bool), and `events` for buttons
   (event "on_click", handler "on_…") or inputs. Keep handler names snake_case.
8. Accessibility: give every interactive control either a non-empty `label` or `accessibility_label`.
9. Prefer 15–60 well-structured nodes. Do not include markdown, comments or trailing commas.
10. For icons use Lucide PascalCase names such as: {icons}.
"##,
        catalog = registry_catalog(),
        icons = icon_hint(),
    )
}

pub fn refine_system_prompt() -> String {
    format!(
        r##"You are GPUI Forge's patch-first refinement engine for a native gpui-kit component designer.
You receive an existing ComponentDoc (or a selected node subtree) and a user instruction.
You MUST reply with a minimal list of typed PatchOps — NEVER regenerate the full component.

{IR_SCHEMA_HELP}

## Component catalog (kinds and prop keys)
{catalog}

## PatchOp JSON shapes (serde tag = "op")
- {{"op": "insert_node", "parent_id": "<uuid>", "node": Node, "index": null | 0}}
- {{"op": "update_props", "node_id": "<uuid>", "props": {{ "label": "Save changes", "variant": "primary" }}}}
- {{"op": "update_layout", "node_id": "<uuid>", "layout": {{ "gap": "space.sm", "padding": {{ "top": "space.md", "right": "space.md", "bottom": "space.md", "left": "space.md" }} }}}}
- {{"op": "update_style", "node_id": "<uuid>", "style": {{ "background": "accent.default", "foreground": "fg.on_accent", "radius": "radius.md" }}}}
- {{"op": "replace_subtree", "node_id": "<uuid>", "node": Node}}   // node.id is coerced to node_id
- {{"op": "move_node", "node_id": "<uuid>", "new_parent_id": "<uuid>", "index": null | 0}}
- {{"op": "remove_node", "node_id": "<uuid>"}}
- {{"op": "update_token", "patch": {{ "light": {{ "accent.default": "#2563eb" }}, "dark": {{ "accent.default": "#60a5fa" }} }}}}
- {{"op": "add_state_var", "name": "is_busy", "var_type": "bool", "initial": "false"}}
- {{"op": "remove_state_var", "name": "is_busy"}}
- {{"op": "update_node_meta", "node_id": "<uuid>", "name": "new_name", "visible": true, "locked": false}}
- {{"op": "set_state_override", "node_id": "<uuid>", "state": "hover", "value": {{ "background": "bg.accent", "foreground": "fg.primary", "border_color": null, "opacity": null, "visible": null, "text_override": null, "icon": null, "disabled": null }}}}
- {{"op": "set_state_bindings", "node_id": "<uuid>", "bindings": [{{ "prop": "loading", "variable": "is_loading", "var_type": "bool", "initial": "false" }}]}}
- {{"op": "set_events", "node_id": "<uuid>", "events": [{{ "event": "on_click", "handler": "on_submit" }}]}}

`update_props`, `update_layout` and `update_style` are partial merges: include only the keys you
change. Valid `state_overrides` keys: "default", "hover", "active", "disabled", "loading", "empty",
"error". For hover state overrides, also wrap the node's target inside `set_state_override`.

## Rules
1. Output MUST be one JSON object: {{"summary": "<one short sentence>", "ops": [PatchOp, ...]}}.
   No markdown fences and no prose outside JSON.
2. Reference ONLY node ids that exist in the provided JSON. Use fresh unique UUID v4 ids for nodes
   created by insert_node or replace_subtree.
3. Only emit the ops needed for the instruction. Do not restyle or restructure unrelated nodes.
4. When the selection scope is provided, keep ops inside that subtree unless the instruction
   clearly requires a sibling/parent change (in which case target the parent id explicitly).
5. Use only prop keys and kinds from the catalog; unknown keys fail validation.
6. Prefer semantic tokens (`bg.surface`, `fg.primary`, `accent.default`, `space.md`, `space.sm`,
   `radius.md`, `font.sm`, …) rather than raw hex colors.
7. Wire state/events as needed: e.g. to "generate loading and error states", add
   `set_state_override` ops plus `state_overrides` on the node via `update_props`? No — state
   overrides use `set_state_override`; use `set_state_bindings` and `add_state_var` for loading
   logic, and `set_events` for onClick handlers.
8. If the instruction cannot be satisfied, return `{{"summary": "…", "ops": []}}`.
9. Icons use Lucide PascalCase names such as: {icons}.
"##,
        catalog = registry_catalog(),
        icons = icon_hint(),
    )
}

#[derive(Debug, Clone)]
pub struct CreatePromptInput<'a> {
    pub instruction: &'a str,
    pub tokens: &'a DesignTokens,
    pub existing_components: &'a [ComponentDoc],
    pub reference_description: Option<&'a str>,
}

#[derive(Debug, Clone)]
pub struct RefinePromptInput<'a> {
    pub instruction: &'a str,
    pub doc: &'a ComponentDoc,
    pub tokens: &'a DesignTokens,
    pub scope_node: Option<Uuid>,
    pub all_components: &'a [ComponentDoc],
}

pub fn build_create_request(config: &AiConfig, input: &CreatePromptInput<'_>) -> ChatRequest {
    let mut user = String::new();
    user.push_str("Create ONE reusable component for this request.\n\n### Request\n");
    user.push_str(input.instruction.trim());
    user.push_str("\n\n");
    if let Some(reference) = input.reference_description {
        let reference = reference.trim();
        if !reference.is_empty() {
            user.push_str("### Reference notes (from an attached mockup description)\n");
            user.push_str(reference);
            user.push_str("\n\n");
        }
    }
    user.push_str("### Project design tokens\n");
    user.push_str(&tokens_summary(input.tokens));
    user.push('\n');
    if !input.existing_components.is_empty() {
        user.push_str("### Existing reusable components (ComponentRef targets)\n");
        for component in input.existing_components {
            user.push_str(&format!(
                "- {} (id: {}) — {}\n",
                component.name, component.id, component.description
            ));
        }
        user.push('\n');
    }
    user.push_str(
        "### Output format\nReturn ONLY a JSON object:\n{\"summary\": \"...\", \"component\": ComponentDoc}\n",
    );
    ChatRequest::from_config(config, vec![ChatMessage::user(user)])
        .system(create_system_prompt())
}

pub fn build_refine_request(config: &AiConfig, input: &RefinePromptInput<'_>) -> ChatRequest {
    let mut user = String::new();
    user.push_str("Refine the existing component with typed PatchOps.\n\n### Instruction\n");
    user.push_str(input.instruction.trim());
    user.push_str("\n\n");

    let scope_node = input.scope_node.and_then(|id| input.doc.find_node(id));
    if let Some(node) = scope_node {
        user.push_str("### Selection scope\n");
        user.push_str(&format!(
            "The user selected node `{}` ({}) with id `{}`. Only modify nodes inside this subtree unless the instruction explicitly requires adding siblings.\n",
            node.name,
            node.kind.as_str(),
            node.id
        ));
        match input.doc.root.parent_of(node.id) {
            Some((parent_id, _)) => {
                user.push_str(&format!(
                    "The selected node's parent is `{parent_id}` (use it as parent_id for insert_node of siblings).\n"
                ));
            }
            None => {
                user.push_str("The selected node is the component's root node.\n");
            }
        }
        user.push_str("\n### Selected subtree (JSON)\n");
        user.push_str(&pretty_json(node));
        user.push('\n');
        if node.id != input.doc.root.id {
            user.push_str("\n### Component context\n");
            user.push_str(&format!(
                "Component name: {} (id: {}). Total nodes: {}. Root node id: {}.\n",
                input.doc.name,
                input.doc.id,
                input.doc.node_count(),
                input.doc.root.id
            ));
        }
        user.push('\n');
    } else {
        if let Some(missing) = input.scope_node {
            user.push_str(&format!(
                "Note: the requested scope node {missing} does not exist; operate on the full component.\n\n"
            ));
        }
        user.push_str("### Current component (JSON)\n");
        user.push_str(&pretty_json(input.doc));
        user.push_str("\n\n");
    }

    user.push_str("### Project design tokens\n");
    user.push_str(&tokens_summary(input.tokens));
    user.push('\n');
    if !input.all_components.is_empty() {
        user.push_str("### Components available for ComponentRef\n");
        for component in input.all_components {
            user.push_str(&format!(
                "- {} (id: {}) — {}\n",
                component.name, component.id, component.description
            ));
        }
        user.push('\n');
    }
    user.push_str("### Output format\nReturn ONLY a JSON object:\n{\"summary\": \"...\", \"ops\": [PatchOp, ...]}");
    ChatRequest::from_config(config, vec![ChatMessage::user(user)])
        .system(refine_system_prompt())
}

fn pretty_json<T: Serialize>(value: &T) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| "null".to_string())
}

/// Extract the first JSON value from model output, tolerating markdown fences
/// and leading/trailing prose.
pub fn extract_json(text: &str) -> Result<Value, AiError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(AiError::InvalidOutput(
            "the model returned an empty response".to_string(),
        ));
    }
    if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
        return Ok(value);
    }
    for block in fenced_blocks(trimmed) {
        if let Ok(value) = serde_json::from_str::<Value>(block.trim()) {
            return Ok(value);
        }
        if let Some(candidate) = balanced_json(&block)
            && let Ok(value) = serde_json::from_str::<Value>(&candidate)
        {
            return Ok(value);
        }
    }
    if let Some(candidate) = balanced_json(trimmed)
        && let Ok(value) = serde_json::from_str::<Value>(&candidate)
    {
        return Ok(value);
    }
    Err(AiError::InvalidOutput(
        "could not find a valid JSON object or array in the model output".to_string(),
    ))
}

fn fenced_blocks(text: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") {
            match current.take() {
                Some(block) => blocks.push(block),
                None => current = Some(String::new()),
            }
            continue;
        }
        if let Some(block) = current.as_mut() {
            block.push_str(line);
            block.push('\n');
        }
    }
    if let Some(block) = current {
        blocks.push(block);
    }
    blocks
}

fn balanced_json(text: &str) -> Option<String> {
    let first_obj = text.find('{');
    let first_arr = text.find('[');
    let mut candidates = Vec::new();
    match (first_obj, first_arr) {
        (Some(a), Some(b)) => {
            candidates.push(a);
            candidates.push(b);
        }
        (Some(a), None) => candidates.push(a),
        (None, Some(b)) => candidates.push(b),
        (None, None) => return None,
    }
    for start in candidates {
        if let Some(candidate) = scan_balanced_from(text, start) {
            return Some(candidate);
        }
    }
    None
}

fn scan_balanced_from(text: &str, start: usize) -> Option<String> {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for (offset, &byte) in bytes[start..].iter().enumerate() {
        let index = start + offset;
        if in_string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }
            continue;
        }
        match byte {
            b'"' => in_string = true,
            b'{' | b'[' => depth += 1,
            b'}' | b']' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(text[start..=index].to_string());
                }
            }
            _ => {}
        }
    }
    None
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateResponse {
    #[serde(default)]
    pub summary: String,
    pub component: ComponentDoc,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RefineResponse {
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub ops: Vec<PatchOp>,
}

pub fn parse_create_output(text: &str) -> Result<CreateResponse, AiError> {
    let value = extract_json(text)?;
    let summary = value
        .get("summary")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let component_value = match value.get("component") {
        Some(component) => component.clone(),
        None => value.clone(),
    };
    let component: ComponentDoc = serde_json::from_value(component_value).map_err(|err| {
        AiError::InvalidOutput(format!("component does not match the ComponentDoc schema: {err}"))
    })?;
    Ok(CreateResponse {
        summary,
        component,
    })
}

pub fn parse_refine_output(text: &str) -> Result<RefineResponse, AiError> {
    let value = extract_json(text)?;
    if let Some(array) = value.as_array() {
        let ops: Vec<PatchOp> = serde_json::from_value(Value::Array(array.clone())).map_err(
            |err| AiError::InvalidOutput(format!("ops array does not match PatchOp schema: {err}")),
        )?;
        return Ok(RefineResponse {
            summary: String::new(),
            ops,
        });
    }
    let summary = value
        .get("summary")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let ops_value = value.get("ops").cloned().ok_or_else(|| {
        AiError::InvalidOutput("expected a JSON object with an `ops` array".to_string())
    })?;
    let ops: Vec<PatchOp> = serde_json::from_value(ops_value).map_err(|err| {
        AiError::InvalidOutput(format!("ops array does not match PatchOp schema: {err}"))
    })?;
    Ok(RefineResponse { summary, ops })
}

#[derive(Debug, Clone)]
pub struct GenerationOutcome {
    pub summary: String,
    pub doc: ComponentDoc,
    pub raw: String,
    pub attempts: u32,
}

#[derive(Debug, Clone)]
pub struct RefinementOutcome {
    pub summary: String,
    pub ops: Vec<PatchOp>,
    pub raw: String,
    pub attempts: u32,
}

fn format_issue(issue: &ValidationIssue) -> String {
    let target = match (&issue.component, issue.node_id) {
        (_, Some(node)) => format!("node {node}"),
        (Some(component), None) => format!("component {component}"),
        (None, None) => "project".to_string(),
    };
    format!(
        "[{}] {} ({}): {}",
        issue.severity.as_str(),
        target,
        issue.code,
        issue.message
    )
}

fn append_repair_turn(request: &mut ChatRequest, raw: &str, feedback: &str) {
    request.push_message(ChatMessage::assistant(truncate_for_context(raw, 8000)));
    request.push_message(ChatMessage::user(format!(
        "{feedback}\n\nFix every problem listed above and return ONLY the corrected JSON object.\nDo not wrap the JSON in prose or markdown fences."
    )));
}

fn truncate_for_context(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut truncated: String = text.chars().take(max_chars).collect();
    truncated.push_str("\n…[truncated]");
    truncated
}

/// Generate a full `ComponentDoc`, validating against the registry and project
/// tokens. Invalid JSON or validation errors trigger up to
/// [`DEFAULT_MAX_REPAIRS`] self-repair turns before failing loudly.
pub fn generate_component(
    provider: &dyn AiProvider,
    config: &AiConfig,
    input: &CreatePromptInput<'_>,
    on_delta: &mut dyn FnMut(&str),
) -> Result<GenerationOutcome, AiError> {
    let mut request = build_create_request(config, input);
    let max_attempts = DEFAULT_MAX_REPAIRS + 1;
    let mut last_raw = String::new();
    let mut last_errors = String::new();
    for attempt in 1..=max_attempts {
        let response = provider.complete(&request, on_delta)?;
        last_raw = response.text.clone();
        let parsed = match parse_create_output(&response.text) {
            Ok(parsed) => parsed,
            Err(err) => {
                last_errors = err.to_string();
                if attempt == max_attempts {
                    break;
                }
                append_repair_turn(
                    &mut request,
                    &response.text,
                    &format!("The previous response could not be parsed:\n{last_errors}"),
                );
                continue;
            }
        };
        let mut candidate = parsed.component;
        if candidate.id.is_nil()
            || input
                .existing_components
                .iter()
                .any(|existing| existing.id == candidate.id)
        {
            candidate.id = Uuid::new_v4();
        }
        let mut all_components: Vec<ComponentDoc> = input.existing_components.to_vec();
        all_components.push(candidate.clone());
        let issues = validate_document(&candidate, input.tokens, &all_components);
        let errors: Vec<&ValidationIssue> = issues
            .iter()
            .filter(|issue| issue.severity == Severity::Error)
            .collect();
        if errors.is_empty() {
            return Ok(GenerationOutcome {
                summary: parsed.summary,
                doc: candidate,
                raw: response.text,
                attempts: attempt,
            });
        }
        last_errors = errors
            .iter()
            .map(|issue| format_issue(issue))
            .collect::<Vec<_>>()
            .join("\n");
        if attempt == max_attempts {
            break;
        }
        append_repair_turn(
            &mut request,
            &response.text,
            &format!("The generated component failed validation:\n{last_errors}"),
        );
    }
    Err(AiError::ValidationFailed {
        attempts: max_attempts,
        errors: last_errors,
        raw: last_raw,
    })
}

/// Refine an existing component by applying typed `PatchOp`s. Ops are validated
/// against a scratch copy so invalid patches are repaired or rejected before
/// anything mutates the live document.
pub fn refine_component(
    provider: &dyn AiProvider,
    config: &AiConfig,
    input: &RefinePromptInput<'_>,
    on_delta: &mut dyn FnMut(&str),
) -> Result<RefinementOutcome, AiError> {
    let mut request = build_refine_request(config, input);
    let max_attempts = DEFAULT_MAX_REPAIRS + 1;
    let mut last_raw = String::new();
    let mut last_errors = String::new();
    for attempt in 1..=max_attempts {
        let response = provider.complete(&request, on_delta)?;
        last_raw = response.text.clone();
        let parsed = match parse_refine_output(&response.text) {
            Ok(parsed) => parsed,
            Err(err) => {
                last_errors = err.to_string();
                if attempt == max_attempts {
                    break;
                }
                append_repair_turn(
                    &mut request,
                    &response.text,
                    &format!("The previous response could not be parsed:\n{last_errors}"),
                );
                continue;
            }
        };
        if parsed.ops.is_empty() {
            return Ok(RefinementOutcome {
                summary: parsed.summary,
                ops: Vec::new(),
                raw: response.text,
                attempts: attempt,
            });
        }
        match validate_ops(input.doc, input.tokens, &parsed.ops) {
            Ok(()) => {
                return Ok(RefinementOutcome {
                    summary: parsed.summary,
                    ops: parsed.ops,
                    raw: response.text,
                    attempts: attempt,
                });
            }
            Err(err) => {
                last_errors = err.to_string();
                if attempt == max_attempts {
                    break;
                }
                append_repair_turn(
                    &mut request,
                    &response.text,
                    &format!("The patch ops failed validation:\n{last_errors}"),
                );
            }
        }
    }
    Err(AiError::ValidationFailed {
        attempts: max_attempts,
        errors: last_errors,
        raw: last_raw,
    })
}

/// Formats the active token values for a given mode as a compact `key=value`
/// list. Handy for error messages and tooling.
pub fn token_values_for_mode(tokens: &DesignTokens, mode: ThemeMode) -> Vec<(String, String)> {
    let palette = tokens.palette(mode);
    palette
        .entries()
        .into_iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect()
}

/// Look up a UI state by its serialized name (used by prompts/tools).
pub fn parse_ui_state(value: &str) -> Option<UiState> {
    UiState::parse(value)
}

pub fn config_provider_label(kind: ProviderKind) -> &'static str {
    kind.label()
}

/// API key requirement check used before making a request.
pub fn ensure_ready(config: &AiConfig, has_key: bool) -> Result<(), AiError> {
    config.validate()?;
    if config.provider.requires_api_key() && !has_key {
        return Err(AiError::MissingApiKey {
            provider: config.provider.label().to_string(),
        });
    }
    Ok(())
}

/// Convenience used by the UI to describe a quick action in telemetry/logs.
pub fn quick_action_instruction(action: &str) -> String {
    match action {
        "generate_states" => {
            "Generate sensible Empty, Loading and Error visual states for the selected component (or the whole component if nothing is selected) using state_overrides and state bindings.".to_string()
        }
        "tighten_spacing" => {
            "Tighten spacing: reduce oversized gaps and paddings by one step on the spacing scale while keeping the layout readable and aligned.".to_string()
        }
        "convert_colors_to_tokens" => {
            "Convert every hardcoded hex color to the closest semantic design token from the project token summary. Do not change the visual intent.".to_string()
        }
        "add_accessibility" => {
            "Add accessibility labels, labels or placeholders to every interactive or icon-only node that is missing them, and ensure buttons/inputs have clear accessible names.".to_string()
        }
        "split_reusable" => {
            "Suggest splitting the selected subtree into a reusable component: describe the new component in the summary; return ops that only add missing labels/names if needed.".to_string()
        }
        other => other.to_string(),
    }
}

/// Build a JSON snippet describing an issue for logs/debugging.
pub fn issue_to_json(issue: &ValidationIssue) -> Value {
    json!({
        "severity": issue.severity.as_str(),
        "code": issue.code,
        "message": issue.message,
        "node_id": issue.node_id,
        "component": issue.component,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::{ChatResponse, ProviderKind, Role};
    use forge_core::patch::{apply_ops, PatchOp};
    use forge_core::registry::default_node;
    use forge_core::{NodeKind, Node, StateOverride};
    use std::sync::Mutex;

    struct MockProvider {
        kind: ProviderKind,
        replies: Mutex<Vec<String>>,
        seen: Mutex<Vec<ChatRequest>>,
    }

    impl MockProvider {
        fn new(replies: Vec<String>) -> Self {
            Self {
                kind: ProviderKind::Anthropic,
                replies: Mutex::new(replies),
                seen: Mutex::new(Vec::new()),
            }
        }

        fn requests(&self) -> Vec<ChatRequest> {
            self.seen.lock().unwrap().clone()
        }
    }

    impl AiProvider for MockProvider {
        fn kind(&self) -> ProviderKind {
            self.kind
        }

        fn complete(
            &self,
            request: &ChatRequest,
            on_delta: &mut dyn FnMut(&str),
        ) -> Result<ChatResponse, AiError> {
            self.seen.lock().unwrap().push(request.clone());
            let mut replies = self.replies.lock().unwrap();
            if replies.is_empty() {
                return Err(AiError::Response {
                    provider: "mock".into(),
                    message: "no scripted replies left".into(),
                });
            }
            let text = replies.remove(0);
            on_delta(&text);
            Ok(ChatResponse {
                text,
                model: Some("mock-model".into()),
            })
        }
    }

    fn sample_doc() -> ComponentDoc {
        let mut root = default_node(NodeKind::VStack, "root");
        root.layout.width = forge_core::Dimension::Fill;
        let mut button = default_node(NodeKind::Button, "save_button");
        button.props.label = "Save".into();
        let button_id = button.id;
        root.children.push(button);
        let doc = ComponentDoc::new("SamplePanel", root);
        // make sure the button id is easy to find for tests
        let _ = button_id;
        doc
    }

    fn valid_doc_json() -> String {
        let doc = sample_doc();
        serde_json::to_string(&doc).unwrap()
    }

    #[test]
    fn extract_json_handles_plain_fenced_and_prose() {
        let plain = extract_json(r#"{"a": 1}"#).unwrap();
        assert_eq!(plain["a"], 1);

        let fenced = format!("Here is the result:\n```json\n{}\n```\nHope that helps!", valid_doc_json());
        let value = extract_json(&fenced).unwrap();
        assert!(value.get("root").is_some());

        let prose = format!("Sure! {{\"summary\":\"ok\",\"component\":{}}} trailing text", valid_doc_json());
        let value = extract_json(&prose).unwrap();
        assert_eq!(value["summary"], "ok");
    }

    #[test]
    fn extract_json_rejects_garbage() {
        assert!(matches!(extract_json("not json at all"), Err(AiError::InvalidOutput(_))));
        assert!(matches!(extract_json(""), Err(AiError::InvalidOutput(_))));
    }

    #[test]
    fn extract_json_ignores_braces_inside_strings() {
        let text = r#"prefix {"text": "a } brace { inside", "n": 2} suffix"#;
        let value = extract_json(text).unwrap();
        assert_eq!(value["n"], 2);
    }

    #[test]
    fn parse_create_output_accepts_wrapper_and_raw_doc() {
        let wrapped = format!(r#"{{"summary": "Made a panel", "component": {}}}"#, valid_doc_json());
        let parsed = parse_create_output(&wrapped).unwrap();
        assert_eq!(parsed.summary, "Made a panel");
        assert_eq!(parsed.component.name, "SamplePanel");

        let parsed_raw = parse_create_output(&valid_doc_json()).unwrap();
        assert_eq!(parsed_raw.component.name, "SamplePanel");
        assert!(parsed_raw.summary.is_empty());
    }

    #[test]
    fn parse_create_output_reports_invalid_schema() {
        let bad = r#"{"summary":"x","component":{"name":"Bad","root":{"kind":"button","props":{"bogus":1}}}}"#;
        let err = parse_create_output(bad).unwrap_err();
        let message = err.to_string();
        assert!(message.contains("bogus"), "unexpected error: {message}");
    }

    #[test]
    fn parse_refine_output_accepts_object_and_array() {
        let button_id = Uuid::new_v4();
        let op = json!({
            "op": "update_props",
            "node_id": button_id,
            "props": { "label": "Save now" }
        });
        let wrapped = json!({"summary": "Renamed the button", "ops": [op.clone()]}).to_string();
        let parsed = parse_refine_output(&wrapped).unwrap();
        assert_eq!(parsed.summary, "Renamed the button");
        assert_eq!(parsed.ops.len(), 1);

        let array = json!([op]).to_string();
        let parsed_array = parse_refine_output(&array).unwrap();
        assert_eq!(parsed_array.ops.len(), 1);
        assert!(parsed_array.summary.is_empty());
    }

    #[test]
    fn parse_refine_output_rejects_unknown_op() {
        let bad = r#"{"summary":"x","ops":[{"op":"teleport_node","node_id":"00000000-0000-0000-0000-000000000000"}]}"#;
        let err = parse_refine_output(bad).unwrap_err();
        assert!(err.to_string().to_lowercase().contains("teleport_node") || err.to_string().contains("unknown variant"));
    }

    #[test]
    fn create_prompt_contains_catalog_tokens_and_instruction() {
        let tokens = DesignTokens::default();
        let input = CreatePromptInput {
            instruction: "Build a pricing card with three tiers",
            tokens: &tokens,
            existing_components: &[],
            reference_description: Some("Three columns inside a card"),
        };
        let request = build_create_request(&AiConfig::default(), &input);
        assert!(request.system.as_deref().unwrap().contains("`button`"));
        assert!(request.system.as_deref().unwrap().contains("`table`"));
        let user = &request.messages[0].content;
        assert!(user.contains("pricing card with three tiers"));
        assert!(user.contains("bg.surface"));
        assert!(user.contains("space.md"));
        assert!(user.contains("Three columns inside a card"));
    }

    #[test]
    fn refine_prompt_scopes_to_selected_subtree() {
        let tokens = DesignTokens::default();
        let doc = sample_doc();
        let button_id = doc.root.children[0].id;
        let scoped_input = RefinePromptInput {
            instruction: "Make it destructive",
            doc: &doc,
            tokens: &tokens,
            scope_node: Some(button_id),
            all_components: &[],
        };
        let scoped = build_refine_request(&AiConfig::default(), &scoped_input);
        let user = &scoped.messages[0].content;
        assert!(user.contains("save_button"), "missing scoped node name");
        assert!(user.contains(&button_id.to_string()), "missing scoped null id");
        assert!(user.contains("Selection scope"));
        assert!(scoped.system.as_deref().unwrap().contains("update_props"));

        let full_input = RefinePromptInput {
            instruction: "Make it destructive",
            doc: &doc,
            tokens: &tokens,
            scope_node: None,
            all_components: &[],
        };
        let full = build_refine_request(&AiConfig::default(), &full_input);
        let full_user = &full.messages[0].content;
        assert!(full_user.contains("Current component"));
        assert!(full_user.contains("SamplePanel"));
    }

    #[test]
    fn generate_component_self_repairs_invalid_json_then_succeeds() {
        let tokens = DesignTokens::default();
        let config = AiConfig::default();
        let bad_reply = "I cannot output JSON right now".to_string();
        let good_reply = format!(r#"{{"summary": "Generated sample", "component": {}}}"#, valid_doc_json());
        let provider = MockProvider::new(vec![bad_reply, good_reply]);
        let input = CreatePromptInput {
            instruction: "Make a sample panel",
            tokens: &tokens,
            existing_components: &[],
            reference_description: None,
        };
        let mut deltas = String::new();
        let outcome = generate_component(&provider, &config, &input, &mut |chunk| deltas.push_str(chunk)).unwrap();
        assert_eq!(outcome.attempts, 2);
        assert_eq!(outcome.summary, "Generated sample");
        assert!(!deltas.is_empty());

        let requests = provider.requests();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[1].messages.len(), 3);
        assert_eq!(requests[1].messages[1].role, Role::Assistant);
        assert_eq!(requests[1].messages[2].role, Role::User);
        assert!(requests[1].messages[2].content.contains("could not be parsed"));
    }

    #[test]
    fn generate_component_self_repairs_semantic_validation_errors() {
        let tokens = DesignTokens::default();
        let config = AiConfig::default();
        // Unknown color token in style + unused prop would be rejected.
        let mut invalid = sample_doc();
        invalid.name = "RepairMe".into();
        invalid.root.style.background = Some("bg.does_not_exist".into());
        let invalid_reply = serde_json::to_string(&invalid).unwrap();
        let good_reply = format!(r#"{{"summary": "Fixed", "component": {}}}"#, valid_doc_json());
        let provider = MockProvider::new(vec![invalid_reply, good_reply]);
        let input = CreatePromptInput {
            instruction: "Make a sample panel",
            tokens: &tokens,
            existing_components: &[],
            reference_description: None,
        };
        let outcome = generate_component(&provider, &config, &input, &mut |_| {}).unwrap();
        assert_eq!(outcome.attempts, 2);
        let requests = provider.requests();
        assert!(requests[1].messages[2].content.contains("bg.does_not_exist"));
        assert!(requests[1].messages[2].content.contains("failed validation"));
    }

    #[test]
    fn generate_component_fails_loudly_after_repairs() {
        let tokens = DesignTokens::default();
        let config = AiConfig::default();
        let provider = MockProvider::new(vec![
            "garbage one".into(),
            "garbage two".into(),
            "garbage three".into(),
        ]);
        let input = CreatePromptInput {
            instruction: "Make a sample panel",
            tokens: &tokens,
            existing_components: &[],
            reference_description: None,
        };
        let err = generate_component(&provider, &config, &input, &mut |_| {}).unwrap_err();
        match err {
            AiError::ValidationFailed { attempts, raw, .. } => {
                assert_eq!(attempts, 3);
                assert_eq!(raw, "garbage three");
            }
            other => panic!("expected ValidationFailed, got {other:?}"),
        }
        assert_eq!(provider.requests().len(), 3);
    }

    #[test]
    fn refine_component_repairs_invalid_patch_and_returns_ops() {
        let tokens = DesignTokens::default();
        let config = AiConfig::default();
        let doc = sample_doc();
        let button_id = doc.root.children[0].id;
        let bad_reply = json!({
            "summary": "oops",
            "ops": [ { "op": "update_props", "node_id": button_id, "props": { "teleport": true } } ]
        })
        .to_string();
        let good_reply = json!({
            "summary": "Made the button destructive",
            "ops": [ { "op": "update_props", "node_id": button_id, "props": { "variant": "danger" } } ]
        })
        .to_string();
        let provider = MockProvider::new(vec![bad_reply, good_reply]);
        let input = RefinePromptInput {
            instruction: "Make it destructive",
            doc: &doc,
            tokens: &tokens,
            scope_node: Some(button_id),
            all_components: &[],
        };
        let outcome = refine_component(&provider, &config, &input, &mut |_| {}).unwrap();
        assert_eq!(outcome.attempts, 2);
        assert_eq!(outcome.summary, "Made the button destructive");
        assert_eq!(outcome.ops.len(), 1);

        // Applying the validated ops mutates a scratch copy as intended.
        let mut doc_copy = doc.clone();
        let mut tokens_copy = tokens.clone();
        apply_ops(&mut doc_copy, &mut tokens_copy, &outcome.ops).unwrap();
        assert_eq!(doc_copy.root.children[0].props.variant, "danger");
        // Original doc untouched.
        assert_eq!(doc.root.children[0].props.variant, "primary");

        let requests = provider.requests();
        assert!(requests[1].messages[2].content.contains("teleport"));
    }

    #[test]
    fn refine_component_rejects_invalid_node_reference() {
        let tokens = DesignTokens::default();
        let config = AiConfig::default();
        let doc = sample_doc();
        let missing = Uuid::new_v4();
        let bad = json!({
            "summary": "bad",
            "ops": [ { "op": "update_style", "node_id": missing, "style": { "opacity": 0.5 } } ]
        })
        .to_string();
        let provider = MockProvider::new(vec![bad.clone(), bad.clone(), bad]);
        let input = RefinePromptInput {
            instruction: "Fade something",
            doc: &doc,
            tokens: &tokens,
            scope_node: None,
            all_components: &[],
        };
        let err = refine_component(&provider, &config, &input, &mut |_| {}).unwrap_err();
        match err {
            AiError::ValidationFailed { attempts, errors, .. } => {
                assert_eq!(attempts, 3);
                assert!(errors.contains(&missing.to_string()), "errors: {errors}");
            }
            other => panic!("expected ValidationFailed, got {other:?}"),
        }
    }

    #[test]
    fn refine_component_allows_empty_ops_noop() {
        let tokens = DesignTokens::default();
        let doc = sample_doc();
        let provider = MockProvider::new(vec![r#"{"summary":"No change needed","ops":[]}"#.to_string()]);
        let input = RefinePromptInput {
            instruction: "Do nothing",
            doc: &doc,
            tokens: &tokens,
            scope_node: None,
            all_components: &[],
        };
        let outcome = refine_component(&provider, &AiConfig::default(), &input, &mut |_| {}).unwrap();
        assert!(outcome.ops.is_empty());
        assert_eq!(outcome.attempts, 1);
    }

    #[test]
    fn refine_ops_support_every_patch_variant_in_json() {
        let doc = sample_doc();
        let button_id = doc.root.children[0].id;
        let root_id = doc.root.id;
        let new_node = Node::new(NodeKind::Label, "caption");
        let ops = vec![
            json!({"op":"update_props","node_id":button_id,"props":{"label":"Go"}}),
            json!({"op":"update_layout","node_id":button_id,"layout":{"gap":"space.sm"}}),
            json!({"op":"update_style","node_id":button_id,"style":{"opacity":0.5}}),
            json!({"op":"insert_node","parent_id":root_id,"node":new_node,"index":0}),
            json!({"op":"move_node","node_id":button_id,"new_parent_id":root_id,"index":0}),
            json!({"op":"remove_node","node_id":button_id}),
            json!({"op":"update_token","patch":{"light":{"accent.default":"#123456"}}}),
            json!({"op":"add_state_var","name":"is_busy","var_type":"bool","initial":"false"}),
            json!({"op":"remove_state_var","name":"is_busy"}),
            json!({"op":"update_node_meta","node_id":root_id,"name":"renamed_root","visible":false,"locked":true}),
            json!({"op":"set_state_override","node_id":root_id,"state":"hover","value":{"background":"bg.accent"}}),
            json!({"op":"set_state_bindings","node_id":button_id,"bindings":[{"prop":"loading","variable":"is_busy","var_type":"bool","initial":"false"}]}),
            json!({"op":"set_events","node_id":button_id,"events":[{"event":"on_click","handler":"on_submit"}]}),
            json!({"op":"replace_subtree","node_id":button_id,"node":Node::new(NodeKind::Button, "save_button")}),
        ];
        let text = json!({"summary": "everything", "ops": ops}).to_string();
        let parsed = parse_refine_output(&text).unwrap();
        assert_eq!(parsed.ops.len(), 14);
    }

    #[test]
    fn validation_issue_json_is_structured() {
        let issue = ValidationIssue::new(Severity::Warning, "a11y.missing_label", "Button lacks a label")
            .in_component("X");
        let value = issue_to_json(&issue);
        assert_eq!(value["severity"], "warning");
        assert_eq!(value["code"], "a11y.missing_label");
        assert_eq!(value["component"], "X");
    }

    #[test]
    fn ui_state_parsing_and_token_values() {
        assert_eq!(parse_ui_state("hover"), Some(UiState::Hover));
        assert_eq!(parse_ui_state("nope"), None);
        let tokens = DesignTokens::default();
        let values = token_values_for_mode(&tokens, ThemeMode::Light);
        assert!(values.iter().any(|(key, value)| key == "bg.surface" && value.starts_with('#')));
    }

    #[test]
    fn ensure_ready_checks_key_and_config() {
        let mut config = AiConfig::default();
        assert!(matches!(
            ensure_ready(&config, false),
            Err(AiError::MissingApiKey { .. })
        ));
        assert!(ensure_ready(&config, true).is_ok());
        let compat = AiConfig::for_provider(ProviderKind::OpenAiCompatible);
        assert!(ensure_ready(&compat, false).is_ok());
        config.model.clear();
        assert!(matches!(ensure_ready(&config, true), Err(AiError::Config(_))));
    }

    #[test]
    fn config_validation_covers_bad_values() {
        let mut config = AiConfig {
            base_url: "ftp://example.com".into(),
            ..AiConfig::default()
        };
        assert!(config.validate().is_err());
        config.base_url = "https://api.example.com/".into();
        config.max_tokens = 0;
        assert!(config.validate().is_err());
        config.max_tokens = 2048;
        config.temperature = 5.0;
        assert!(config.validate().is_err());
        config.temperature = 0.2;
        assert_eq!(config.normalized_base_url().unwrap(), "https://api.example.com");
        assert!(config.validate().is_ok());
    }

    #[test]
    fn state_override_json_shape_is_documented() {
        let value = json!({"op":"set_state_override","node_id":Uuid::new_v4(),"state":"disabled","value": StateOverride { opacity: Some(0.4), ..Default::default() }});
        let parsed: PatchOp = serde_json::from_value(value).unwrap();
        match parsed {
            PatchOp::SetStateOverride { value: Some(over), .. } => assert_eq!(over.opacity, Some(0.4)),
            _ => panic!("wrong op"),
        }
    }
}
