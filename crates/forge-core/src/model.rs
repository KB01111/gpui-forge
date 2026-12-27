//! Core intermediate representation (IR) for GPUI Forge components.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use uuid::Uuid;

pub const SCHEMA_VERSION: u32 = 1;

macro_rules! node_kinds {
    ($( $(#[$meta:meta])* $variant:ident => $str:literal ),* $(,)?) => {
        /// Every widget kind understood by the registry, renderer and codegen.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Default)]
        #[serde(rename_all = "snake_case")]
        pub enum NodeKind {
            $( $(#[$meta])* $variant, )*
        }

        impl NodeKind {
            pub const ALL: &'static [NodeKind] = &[ $( NodeKind::$variant, )* ];

            pub fn as_str(&self) -> &'static str {
                match self { $( NodeKind::$variant => $str, )* }
            }

            pub fn parse(value: &str) -> Option<NodeKind> {
                match value { $( $str => Some(NodeKind::$variant), )* _ => None }
            }
        }
    };
}

node_kinds! {
    // Layout
    #[default] Box => "box",
    VStack => "v_stack",
    HStack => "h_stack",
    ScrollArea => "scroll_area",
    Divider => "divider",
    Card => "card",
    ResizableSplit => "resizable_split",
    TabBar => "tab_bar",
    // Typography & display
    Label => "label",
    Heading => "heading",
    Text => "text",
    Badge => "badge",
    Avatar => "avatar",
    Icon => "icon",
    Progress => "progress",
    Skeleton => "skeleton",
    EmptyState => "empty_state",
    // Inputs & actions
    Button => "button",
    IconButton => "icon_button",
    Input => "input",
    Textarea => "textarea",
    Checkbox => "checkbox",
    Switch => "switch",
    RadioGroup => "radio_group",
    Select => "select",
    Slider => "slider",
    NumberInput => "number_input",
    DatePicker => "date_picker",
    Tooltip => "tooltip",
    // Data & overlays
    Table => "table",
    List => "list",
    Tree => "tree",
    Accordion => "accordion",
    Alert => "alert",
    Dialog => "dialog",
    Notification => "notification",
    Popover => "popover",
    Chart => "chart",
    // User component reference
    ComponentRef => "component_ref",
}

impl std::fmt::Display for NodeKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Visual size tier shared by most interactive widgets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Size {
    Xs,
    Sm,
    #[default]
    Md,
    Lg,
}

impl Size {
    pub const ALL: &'static [&'static str] = &["xs", "sm", "md", "lg"];

    pub fn as_str(&self) -> &'static str {
        match self {
            Size::Xs => "xs",
            Size::Sm => "sm",
            Size::Md => "md",
            Size::Lg => "lg",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FlexDirection {
    Row,
    #[default]
    Column,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AlignItems {
    #[default]
    Start,
    Center,
    End,
    Stretch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum JustifyContent {
    #[default]
    Start,
    Center,
    End,
    Between,
    Around,
    Evenly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Overflow {
    #[default]
    Visible,
    Hidden,
    Scroll,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PositionMode {
    #[default]
    Relative,
    Absolute,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ShadowLevel {
    #[default]
    None,
    Sm,
    Md,
    Lg,
}

impl ShadowLevel {
    pub const ALL: &'static [&'static str] = &["none", "sm", "md", "lg"];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FontFamily {
    #[default]
    Inherit,
    Sans,
    Mono,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

/// Sizing mode for width/height. JSON is `"hug"`, `"fill"` or `{"fixed": 240.0}`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Dimension {
    #[default]
    Hug,
    Fill,
    Fixed(f32),
}

impl Dimension {
    pub fn fixed(px: f32) -> Self {
        Dimension::Fixed(px)
    }
}

/// Box-model edges. Each edge is a token reference (`space.md`) or raw pixels
/// (`12px` / `12`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Edges4 {
    pub top: String,
    pub right: String,
    pub bottom: String,
    pub left: String,
}

impl Default for Edges4 {
    fn default() -> Self {
        Self {
            top: "0".into(),
            right: "0".into(),
            bottom: "0".into(),
            left: "0".into(),
        }
    }
}

impl Edges4 {
    pub fn all(value: impl Into<String>) -> Self {
        let value = value.into();
        Self {
            top: value.clone(),
            right: value.clone(),
            bottom: value.clone(),
            left: value,
        }
    }

    pub fn linked(&self) -> bool {
        self.top == self.right && self.right == self.bottom && self.bottom == self.left
    }

    pub fn set_all(&mut self, value: &str) {
        *self = Self::all(value);
    }

    pub fn is_zero(&self) -> bool {
        ["0", "0px", ""].contains(&self.top.as_str())
            && ["0", "0px", ""].contains(&self.right.as_str())
            && ["0", "0px", ""].contains(&self.bottom.as_str())
            && ["0", "0px", ""].contains(&self.left.as_str())
    }
}

/// Flex / grid layout properties for a node, stored as token-aware strings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Layout {
    pub direction: FlexDirection,
    /// Gap token (`space.sm`) or pixels (`8px`).
    pub gap: String,
    pub padding: Edges4,
    pub margin: Edges4,
    pub width: Dimension,
    pub height: Dimension,
    pub min_width: Option<String>,
    pub max_width: Option<String>,
    pub min_height: Option<String>,
    pub max_height: Option<String>,
    pub flex_grow: f32,
    pub flex_shrink: f32,
    pub align_items: AlignItems,
    pub justify_content: JustifyContent,
    pub overflow: Overflow,
    pub wrap: bool,
    pub position: PositionMode,
    /// Offsets used when `position` is `absolute`.
    pub inset: Edges4,
    /// Hint for grid layout: when set, children flow in a grid with N columns.
    pub grid_columns: Option<u8>,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            direction: FlexDirection::Column,
            gap: "0".into(),
            padding: Edges4::default(),
            margin: Edges4::default(),
            width: Dimension::Hug,
            height: Dimension::Hug,
            min_width: None,
            max_width: None,
            min_height: None,
            max_height: None,
            flex_grow: 0.0,
            flex_shrink: 0.0,
            align_items: AlignItems::Start,
            justify_content: JustifyContent::Start,
            overflow: Overflow::Visible,
            wrap: false,
            position: PositionMode::Relative,
            inset: Edges4::default(),
            grid_columns: None,
        }
    }
}

/// Token-bound appearance and typography for a node. Color values are semantic
/// token names (`bg.surface`, `fg.primary`, `accent.default`) or raw hex.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Style {
    pub background: Option<String>,
    pub foreground: Option<String>,
    pub border_color: Option<String>,
    pub border_width: f32,
    /// `radius.md`, `radius.full` or raw pixels (`8px`).
    pub radius: Option<String>,
    pub shadow: ShadowLevel,
    pub opacity: Option<f32>,
    /// `font.sm`, `font.xl` or raw pixels.
    pub font_size: Option<String>,
    pub font_weight: Option<u16>,
    pub font_family: FontFamily,
    pub line_height: Option<f32>,
    pub text_align: Option<TextAlign>,
    pub truncate: bool,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            background: None,
            foreground: None,
            border_color: None,
            border_width: 0.0,
            radius: None,
            shadow: ShadowLevel::None,
            opacity: None,
            font_size: None,
            font_weight: None,
            font_family: FontFamily::Inherit,
            line_height: None,
            text_align: None,
            truncate: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct OptionItem {
    pub label: String,
    pub value: String,
    pub disabled: bool,
    pub description: String,
}

impl OptionItem {
    pub fn new(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
            disabled: false,
            description: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SectionItem {
    pub title: String,
    pub content: String,
    pub open: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct TreeItem {
    pub label: String,
    pub depth: u8,
    pub expanded: bool,
    pub selected: bool,
}

/// Typed per-widget properties. The registry declares which fields are relevant
/// to which kind; unknown fields are rejected so invalid AI patches fail loudly.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Props {
    /// Primary display text (Label, Heading, Button, Checkbox, …).
    pub label: String,
    /// Card / Dialog / Notification / Chart title.
    pub title: String,
    /// Secondary supporting text.
    pub description: String,
    /// Input placeholder text.
    pub placeholder: String,
    /// Label of the trigger button for overlay widgets.
    pub trigger_label: String,
    /// Lucide icon variant name (e.g. `"Search"`).
    pub icon: Option<String>,
    /// Visual variant (primary, secondary, ghost, danger, outline, info, success, warning…).
    pub variant: String,
    pub size: Size,
    /// Heading level 1..=4.
    pub heading_level: u8,
    pub disabled: bool,
    pub loading: bool,
    pub checked: bool,
    /// Text value for inputs and date fields.
    pub value: String,
    pub password: bool,
    pub clearable: bool,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    /// Progress or slider fill percentage (0..=100).
    pub progress: f32,
    pub options: Vec<OptionItem>,
    pub selected_index: usize,
    pub sections: Vec<SectionItem>,
    pub items: Vec<String>,
    pub tree: Vec<TreeItem>,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub sortable: bool,
    pub multi_select: bool,
    pub striped: bool,
    pub chart_kind: String,
    pub chart_values: Vec<f32>,
    pub chart_labels: Vec<String>,
    pub open: bool,
    /// Target component for `ComponentRef`.
    pub target_id: Option<Uuid>,
    /// Overrides applied to the referenced component instance.
    pub prop_overrides: BTreeMap<String, String>,
    /// Optional accessibility label for icon-only controls.
    pub accessibility_label: String,
}

impl Default for Props {
    fn default() -> Self {
        Self {
            label: String::new(),
            title: String::new(),
            description: String::new(),
            placeholder: String::new(),
            trigger_label: String::new(),
            icon: None,
            variant: "primary".into(),
            size: Size::Md,
            heading_level: 2,
            disabled: false,
            loading: false,
            checked: false,
            value: String::new(),
            password: false,
            clearable: false,
            min: 0.0,
            max: 100.0,
            step: 1.0,
            progress: 60.0,
            options: Vec::new(),
            selected_index: 0,
            sections: Vec::new(),
            items: Vec::new(),
            tree: Vec::new(),
            columns: Vec::new(),
            rows: Vec::new(),
            sortable: false,
            multi_select: false,
            striped: false,
            chart_kind: "bar".into(),
            chart_values: Vec::new(),
            chart_labels: Vec::new(),
            open: false,
            target_id: None,
            prop_overrides: BTreeMap::new(),
            accessibility_label: String::new(),
        }
    }
}

/// Interaction states that can be simulated and overridden per node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum UiState {
    #[default]
    Default,
    Hover,
    Active,
    Disabled,
    Loading,
    Empty,
    Error,
}

impl UiState {
    pub const ALL: &'static [UiState] = &[
        UiState::Default,
        UiState::Hover,
        UiState::Active,
        UiState::Disabled,
        UiState::Loading,
        UiState::Empty,
        UiState::Error,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            UiState::Default => "default",
            UiState::Hover => "hover",
            UiState::Active => "active",
            UiState::Disabled => "disabled",
            UiState::Loading => "loading",
            UiState::Empty => "empty",
            UiState::Error => "error",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            UiState::Default => "Default",
            UiState::Hover => "Hover",
            UiState::Active => "Active",
            UiState::Disabled => "Disabled",
            UiState::Loading => "Loading",
            UiState::Empty => "Empty",
            UiState::Error => "Error",
        }
    }

    pub fn parse(value: &str) -> Option<UiState> {
        UiState::ALL
            .iter()
            .copied()
            .find(|state| state.as_str() == value || state.label().eq_ignore_ascii_case(value))
    }
}

/// Visual overrides applied when a node is rendered under a simulated state.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StateOverride {
    pub background: Option<String>,
    pub foreground: Option<String>,
    pub border_color: Option<String>,
    pub opacity: Option<f32>,
    pub visible: Option<bool>,
    pub text_override: Option<String>,
    pub icon: Option<String>,
    pub disabled: Option<bool>,
}

impl StateOverride {
    pub fn is_empty(&self) -> bool {
        self == &StateOverride::default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum StateVarType {
    #[default]
    Bool,
    String,
    I32,
    U64,
    F32,
}

impl StateVarType {
    pub const ALL: &'static [&'static str] = &["bool", "string", "i32", "u64", "f32"];

    pub fn as_str(&self) -> &'static str {
        match self {
            StateVarType::Bool => "bool",
            StateVarType::String => "string",
            StateVarType::I32 => "i32",
            StateVarType::U64 => "u64",
            StateVarType::F32 => "f32",
        }
    }

    pub fn rust_type(&self) -> &'static str {
        match self {
            StateVarType::Bool => "bool",
            StateVarType::String => "String",
            StateVarType::I32 => "i32",
            StateVarType::U64 => "u64",
            StateVarType::F32 => "f32",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "bool" => Some(StateVarType::Bool),
            "string" | "String" => Some(StateVarType::String),
            "i32" => Some(StateVarType::I32),
            "u64" => Some(StateVarType::U64),
            "f32" => Some(StateVarType::F32),
            _ => None,
        }
    }

    /// Validate a raw initial value string for this type.
    pub fn validate_initial(&self, initial: &str) -> Result<(), String> {
        match self {
            StateVarType::Bool => match initial {
                "true" | "false" => Ok(()),
                other => Err(format!("`{other}` is not a bool (`true` or `false`)")),
            },
            StateVarType::I32 => initial
                .parse::<i32>()
                .map(|_| ())
                .map_err(|_| format!("`{initial}` is not an i32")),
            StateVarType::U64 => initial
                .parse::<u64>()
                .map(|_| ())
                .map_err(|_| format!("`{initial}` is not a u64")),
            StateVarType::F32 => initial
                .parse::<f32>()
                .map(|_| ())
                .map_err(|_| format!("`{initial}` is not an f32")),
            StateVarType::String => Ok(()),
        }
    }

    /// Render the initial value as a Rust expression.
    pub fn initial_expr(&self, initial: &str) -> String {
        match self {
            StateVarType::Bool | StateVarType::I32 | StateVarType::U64 | StateVarType::F32 => {
                initial.to_string()
            }
            StateVarType::String => crate::util::rust_string_literal(initial),
        }
    }
}

/// Component-level state variable declaration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StateVar {
    pub name: String,
    pub var_type: StateVarType,
    pub initial: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct StateBinding {
    /// Which prop (or `__state__`) the variable drives: `checked`, `value`, `disabled`, `visible`.
    pub prop: String,
    pub variable: String,
    pub var_type: StateVarType,
    pub initial: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct EventBinding {
    /// Event name, e.g. `on_click`, `on_submit`, `on_row_click`.
    pub event: String,
    /// Handler stub name in generated Rust, e.g. `on_submit`.
    pub handler: String,
}

/// A node in the component IR tree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Node {
    pub id: Uuid,
    /// Human name, also used for Rust struct/field naming.
    pub name: String,
    pub kind: NodeKind,
    pub layout: Layout,
    pub style: Style,
    pub props: Props,
    pub state_bindings: Vec<StateBinding>,
    pub events: Vec<EventBinding>,
    pub state_overrides: BTreeMap<UiState, StateOverride>,
    pub visible: bool,
    pub locked: bool,
    pub children: Vec<Node>,
}

impl Default for Node {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4(),
            name: "node".into(),
            kind: NodeKind::Box,
            layout: Layout::default(),
            style: Style::default(),
            props: Props::default(),
            state_bindings: Vec::new(),
            events: Vec::new(),
            state_overrides: BTreeMap::new(),
            visible: true,
            locked: false,
            children: Vec::new(),
        }
    }
}

impl Node {
    /// Create a bare node with default props/layout/style.
    pub fn new(kind: NodeKind, name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            kind,
            ..Default::default()
        }
    }

    pub fn with_id(mut self, id: Uuid) -> Self {
        self.id = id;
        self
    }

    pub fn with_props(mut self, props: Props) -> Self {
        self.props = props;
        self
    }

    pub fn with_layout(mut self, layout: Layout) -> Self {
        self.layout = layout;
        self
    }

    pub fn with_style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    pub fn with_children(mut self, children: Vec<Node>) -> Self {
        self.children = children;
        self
    }

    pub fn find(&self, id: Uuid) -> Option<&Node> {
        if self.id == id {
            return Some(self);
        }
        for child in &self.children {
            if let Some(found) = child.find(id) {
                return Some(found);
            }
        }
        None
    }

    pub fn find_mut(&mut self, id: Uuid) -> Option<&mut Node> {
        if self.id == id {
            return Some(self);
        }
        for child in &mut self.children {
            if let Some(found) = child.find_mut(id) {
                return Some(found);
            }
        }
        None
    }

    pub fn contains(&self, id: Uuid) -> bool {
        self.find(id).is_some()
    }

    /// Returns `(parent_id, child_index)` for `id`, or `None` when `id` is the
    /// root or missing.
    pub fn parent_of(&self, id: Uuid) -> Option<(Uuid, usize)> {
        for (index, child) in self.children.iter().enumerate() {
            if child.id == id {
                return Some((self.id, index));
            }
            if let Some(found) = child.parent_of(id) {
                return Some(found);
            }
        }
        None
    }

    /// True when `descendant` is inside `ancestor` (or is `ancestor` itself).
    pub fn is_ancestor(&self, ancestor: Uuid, descendant: Uuid) -> bool {
        self.find(ancestor)
            .is_some_and(|node| node.contains(descendant))
    }

    /// Path of node ids from root to `id` inclusive.
    pub fn path_to(&self, id: Uuid) -> Option<Vec<Uuid>> {
        if self.id == id {
            return Some(vec![self.id]);
        }
        for child in &self.children {
            if let Some(mut path) = child.path_to(id) {
                path.insert(0, self.id);
                return Some(path);
            }
        }
        None
    }

    /// Detach and return `(parent_id, index, subtree)` for a non-root node.
    pub fn remove_subtree(&mut self, id: Uuid) -> Option<(Uuid, usize, Node)> {
        for (index, child) in self.children.iter().enumerate() {
            if child.id == id {
                let removed = self.children.remove(index);
                return Some((self.id, index, removed));
            }
        }
        for child in &mut self.children {
            if let Some(found) = child.remove_subtree(id) {
                return Some(found);
            }
        }
        None
    }

    /// Insert a child subtree under `parent_id`. Returns the index it landed at.
    pub fn insert_child(
        &mut self,
        parent_id: Uuid,
        child: Node,
        index: Option<usize>,
    ) -> Result<usize, (Uuid, usize)> {
        if self.id == parent_id {
            let at = index.unwrap_or(self.children.len()).min(self.children.len());
            self.children.insert(at, child);
            return Ok(at);
        }
        for node in &mut self.children {
            if let Ok(at) = node.insert_child(parent_id, child.clone(), index) {
                return Ok(at);
            }
        }
        Err((parent_id, 0))
    }

    /// Pre-order walk over every node.
    pub fn walk(&self, f: &mut dyn FnMut(&Node, usize)) {
        self.walk_depth(0, f);
    }

    fn walk_depth(&self, depth: usize, f: &mut dyn FnMut(&Node, usize)) {
        f(self, depth);
        for child in &self.children {
            child.walk_depth(depth + 1, f);
        }
    }

    pub fn walk_mut(&mut self, f: &mut dyn FnMut(&mut Node, usize)) {
        self.walk_mut_depth(0, f);
    }

    fn walk_mut_depth(&mut self, depth: usize, f: &mut dyn FnMut(&mut Node, usize)) {
        f(self, depth);
        for child in &mut self.children {
            child.walk_mut_depth(depth + 1, f);
        }
    }

    pub fn collect_ids(&self) -> Vec<Uuid> {
        let mut ids = Vec::new();
        self.walk(&mut |node, _| ids.push(node.id));
        ids
    }

    pub fn node_count(&self) -> usize {
        let mut count = 0;
        self.walk(&mut |_, _| count += 1);
        count
    }

    /// Reassign fresh UUIDs to every node in the subtree (used by duplicate).
    pub fn rekey(&mut self) {
        self.walk_mut(&mut |node, _| node.id = Uuid::new_v4());
    }

    pub fn is_interactive(&self) -> bool {
        matches!(
            self.kind,
            NodeKind::Button
                | NodeKind::IconButton
                | NodeKind::Input
                | NodeKind::Textarea
                | NodeKind::Checkbox
                | NodeKind::Switch
                | NodeKind::RadioGroup
                | NodeKind::Select
                | NodeKind::Slider
                | NodeKind::NumberInput
                | NodeKind::DatePicker
                | NodeKind::TabBar
                | NodeKind::Dialog
                | NodeKind::Notification
                | NodeKind::Popover
        )
    }
}

/// A complete reusable component document — the unit stored as one JSON file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ComponentDoc {
    pub schema_version: u32,
    pub id: Uuid,
    /// PascalCase Rust struct name, e.g. `SettingsPanel`.
    pub name: String,
    pub description: String,
    pub root: Node,
    pub state_vars: Vec<StateVar>,
}

impl Default for ComponentDoc {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            id: Uuid::new_v4(),
            name: "Component".into(),
            description: String::new(),
            root: Node::new(NodeKind::VStack, "root"),
            state_vars: Vec::new(),
        }
    }
}

impl ComponentDoc {
    pub fn new(name: impl Into<String>, root: Node) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            id: Uuid::new_v4(),
            name: name.into(),
            description: String::new(),
            root,
            state_vars: Vec::new(),
        }
    }

    pub fn root_id(&self) -> Uuid {
        self.root.id
    }

    pub fn find_node(&self, id: Uuid) -> Option<&Node> {
        self.root.find(id)
    }

    pub fn find_node_mut(&mut self, id: Uuid) -> Option<&mut Node> {
        self.root.find_mut(id)
    }

    pub fn node_count(&self) -> usize {
        self.root.node_count()
    }

    /// Create a new node of `kind` whose `name` is unique within this document.
    pub fn unique_node_name(&self, base: &str) -> String {
        let mut used = std::collections::BTreeSet::new();
        self.root.walk(&mut |node, _| {
            used.insert(node.name.clone());
        });
        if !used.contains(base) {
            return base.to_string();
        }
        for index in 2.. {
            let candidate = format!("{base}_{index}");
            if !used.contains(&candidate) {
                return candidate;
            }
        }
        base.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_tree() -> Node {
        let leaf_a = Node::new(NodeKind::Button, "save").with_id(Uuid::from_u128(1));
        let leaf_b = Node::new(NodeKind::Button, "cancel").with_id(Uuid::from_u128(2));
        let row = Node::new(NodeKind::HStack, "actions")
            .with_id(Uuid::from_u128(3))
            .with_children(vec![leaf_a, leaf_b]);
        Node::new(NodeKind::VStack, "root")
            .with_id(Uuid::from_u128(4))
            .with_children(vec![row])
    }

    #[test]
    fn tree_helpers_find_and_relate_nodes() {
        let root = sample_tree();
        assert_eq!(root.parent_of(Uuid::from_u128(2)), Some((Uuid::from_u128(3), 1)));
        assert_eq!(root.parent_of(Uuid::from_u128(4)), None);
        assert_eq!(
            root.path_to(Uuid::from_u128(2)),
            Some(vec![
                Uuid::from_u128(4),
                Uuid::from_u128(3),
                Uuid::from_u128(2)
            ])
        );
        assert!(root.is_ancestor(Uuid::from_u128(3), Uuid::from_u128(2)));
        assert!(!root.is_ancestor(Uuid::from_u128(1), Uuid::from_u128(2)));
        assert_eq!(root.node_count(), 4);
    }

    #[test]
    fn remove_and_insert_round_trip() {
        let mut root = sample_tree();
        let (parent, index, removed) = root.remove_subtree(Uuid::from_u128(2)).unwrap();
        assert_eq!((parent, index), (Uuid::from_u128(3), 1));
        assert_eq!(root.node_count(), 3);
        let at = root.insert_child(parent, removed, Some(index)).unwrap();
        assert_eq!(at, 1);
        assert_eq!(root.collect_ids().len(), 4);
    }

    #[test]
    fn doc_names_are_unique() {
        let doc = ComponentDoc::new("Demo", sample_tree());
        assert_eq!(doc.unique_node_name("save"), "save_2");
        assert_eq!(doc.unique_node_name("primary"), "primary");
    }

    #[test]
    fn node_kind_round_trips_through_strings() {
        for kind in NodeKind::ALL {
            assert_eq!(NodeKind::parse(kind.as_str()), Some(*kind));
            let json = serde_json::to_string(kind).unwrap();
            let back: NodeKind = serde_json::from_str(&json).unwrap();
            assert_eq!(back, *kind);
        }
    }
}
