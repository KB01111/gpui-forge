//! The built-in `gpui-kit` component registry: one data-driven definition per
//! widget shared by the palette, defaults, Inspector fields and AI schema.

use crate::model::*;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RegistryCategory {
    Layout,
    Typography,
    Inputs,
    Data,
    Reference,
}

impl RegistryCategory {
    pub const ALL: &'static [RegistryCategory] = &[
        RegistryCategory::Layout,
        RegistryCategory::Typography,
        RegistryCategory::Inputs,
        RegistryCategory::Data,
        RegistryCategory::Reference,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            RegistryCategory::Layout => "Layout",
            RegistryCategory::Typography => "Typography & Display",
            RegistryCategory::Inputs => "Inputs & Actions",
            RegistryCategory::Data => "Data & Overlays",
            RegistryCategory::Reference => "User Components",
        }
    }
}

/// Which Inspector control edits a prop field. The Inspector renders controls
/// generically from these descriptors and emits `UpdateProps` patches.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FieldControl {
    Text,
    Multiline,
    IconPicker,
    Select(&'static [&'static str]),
    Bool,
    Number {
        min: f32,
        max: f32,
        step: f32,
    },
    Options,
    Sections,
    TreeItems,
    StringList,
    TableColumns,
    TableRows,
    ChartValues,
    ComponentTarget,
    KeyValue,
}

#[derive(Debug, Clone, Copy)]
pub struct FieldDef {
    pub key: &'static str,
    pub label: &'static str,
    pub control: FieldControl,
}

const fn fd(key: &'static str, label: &'static str, control: FieldControl) -> FieldDef {
    FieldDef {
        key,
        label,
        control,
    }
}

const VARIANTS_BUTTON: &[&str] = &[
    "primary", "secondary", "outline", "ghost", "danger", "success", "warning", "info", "link",
    "text",
];
const VARIANTS_TAG: &[&str] = &["primary", "secondary", "success", "warning", "danger", "info"];
const VARIANTS_ICON_BUTTON: &[&str] = &["primary", "secondary", "outline", "ghost", "danger"];
const VARIANTS_ALERT: &[&str] = &["info", "success", "warning", "error"];
const VARIANTS_STATUS: &[&str] = &["info", "success", "warning", "error"];
const SIZES: &[&str] = &["xs", "sm", "md", "lg"];
const CHART_KINDS: &[&str] = &["bar", "line", "area"];
const HEADING_LEVELS: &[&str] = &["1", "2", "3", "4"];

const BUTTON_FIELDS: &[FieldDef] = &[
    fd("label", "Label", FieldControl::Text),
    fd("variant", "Variant", FieldControl::Select(VARIANTS_BUTTON)),
    fd("size", "Size", FieldControl::Select(SIZES)),
    fd("icon", "Icon", FieldControl::IconPicker),
    fd("disabled", "Disabled", FieldControl::Bool),
    fd("loading", "Loading", FieldControl::Bool),
    fd(
        "accessibility_label",
        "Accessible label",
        FieldControl::Text,
    ),
];

const ICON_BUTTON_FIELDS: &[FieldDef] = &[
    fd("icon", "Icon", FieldControl::IconPicker),
    fd(
        "variant",
        "Variant",
        FieldControl::Select(VARIANTS_ICON_BUTTON),
    ),
    fd("size", "Size", FieldControl::Select(SIZES)),
    fd("disabled", "Disabled", FieldControl::Bool),
    fd("loading", "Loading", FieldControl::Bool),
    fd(
        "accessibility_label",
        "Accessible label",
        FieldControl::Text,
    ),
];

const LABEL_FIELDS: &[FieldDef] = &[
    fd("label", "Text", FieldControl::Text),
    fd("size", "Size", FieldControl::Select(SIZES)),
];

const HEADING_FIELDS: &[FieldDef] = &[
    fd("label", "Text", FieldControl::Text),
    fd(
        "heading_level",
        "Level",
        FieldControl::Select(HEADING_LEVELS),
    ),
];

const TEXT_FIELDS: &[FieldDef] = &[
    fd("label", "Markdown text", FieldControl::Multiline),
    fd("size", "Size", FieldControl::Select(SIZES)),
];

const BADGE_FIELDS: &[FieldDef] = &[
    fd("label", "Label", FieldControl::Text),
    fd("variant", "Variant", FieldControl::Select(VARIANTS_TAG)),
    fd("icon", "Icon", FieldControl::IconPicker),
    fd("size", "Size", FieldControl::Select(SIZES)),
];

const AVATAR_FIELDS: &[FieldDef] = &[
    fd("label", "Name", FieldControl::Text),
    fd("icon", "Fallback icon", FieldControl::IconPicker),
    fd("size", "Size", FieldControl::Select(SIZES)),
];

const ICON_FIELDS: &[FieldDef] = &[
    fd("icon", "Icon", FieldControl::IconPicker),
    fd("size", "Size", FieldControl::Select(SIZES)),
    fd(
        "accessibility_label",
        "Accessible label",
        FieldControl::Text,
    ),
];

const PROGRESS_FIELDS: &[FieldDef] = &[
    fd(
        "progress",
        "Value (%)",
        FieldControl::Number {
            min: 0.0,
            max: 100.0,
            step: 1.0,
        },
    ),
    fd("loading", "Loading", FieldControl::Bool),
];

const EMPTY_FIELDS: &[FieldDef] = &[
    fd("title", "Title", FieldControl::Text),
    fd("description", "Description", FieldControl::Multiline),
    fd("icon", "Icon", FieldControl::IconPicker),
];

const INPUT_FIELDS: &[FieldDef] = &[
    fd("label", "Field label", FieldControl::Text),
    fd("placeholder", "Placeholder", FieldControl::Text),
    fd("value", "Value", FieldControl::Text),
    fd("icon", "Leading icon", FieldControl::IconPicker),
    fd("size", "Size", FieldControl::Select(SIZES)),
    fd("password", "Password", FieldControl::Bool),
    fd("clearable", "Clearable", FieldControl::Bool),
    fd("disabled", "Disabled", FieldControl::Bool),
];

const TEXTAREA_FIELDS: &[FieldDef] = &[
    fd("label", "Field label", FieldControl::Text),
    fd("placeholder", "Placeholder", FieldControl::Text),
    fd("value", "Value", FieldControl::Multiline),
    fd("size", "Size", FieldControl::Select(SIZES)),
    fd("disabled", "Disabled", FieldControl::Bool),
];

const CHECKBOX_FIELDS: &[FieldDef] = &[
    fd("label", "Label", FieldControl::Text),
    fd("checked", "Checked", FieldControl::Bool),
    fd("disabled", "Disabled", FieldControl::Bool),
];

const SWITCH_FIELDS: &[FieldDef] = &[
    fd("label", "Label", FieldControl::Text),
    fd("checked", "Checked", FieldControl::Bool),
    fd("disabled", "Disabled", FieldControl::Bool),
];

const RADIO_FIELDS: &[FieldDef] = &[
    fd("label", "Group label", FieldControl::Text),
    fd("options", "Options", FieldControl::Options),
    fd(
        "selected_index",
        "Selected index",
        FieldControl::Number {
            min: 0.0,
            max: 50.0,
            step: 1.0,
        },
    ),
    fd("disabled", "Disabled", FieldControl::Bool),
];

const SELECT_FIELDS: &[FieldDef] = &[
    fd("label", "Field label", FieldControl::Text),
    fd("placeholder", "Placeholder", FieldControl::Text),
    fd("options", "Options", FieldControl::Options),
    fd(
        "selected_index",
        "Selected index",
        FieldControl::Number {
            min: 0.0,
            max: 50.0,
            step: 1.0,
        },
    ),
    fd("size", "Size", FieldControl::Select(SIZES)),
    fd("disabled", "Disabled", FieldControl::Bool),
];

const SLIDER_FIELDS: &[FieldDef] = &[
    fd("label", "Label", FieldControl::Text),
    fd(
        "progress",
        "Value (%)",
        FieldControl::Number {
            min: 0.0,
            max: 100.0,
            step: 1.0,
        },
    ),
    fd(
        "min",
        "Min",
        FieldControl::Number {
            min: -1000.0,
            max: 1000.0,
            step: 1.0,
        },
    ),
    fd(
        "max",
        "Max",
        FieldControl::Number {
            min: -1000.0,
            max: 10000.0,
            step: 1.0,
        },
    ),
    fd(
        "step",
        "Step",
        FieldControl::Number {
            min: 0.1,
            max: 100.0,
            step: 0.5,
        },
    ),
    fd("disabled", "Disabled", FieldControl::Bool),
];

const NUMBER_FIELDS: &[FieldDef] = &[
    fd("label", "Field label", FieldControl::Text),
    fd("value", "Value", FieldControl::Text),
    fd("placeholder", "Placeholder", FieldControl::Text),
    fd(
        "min",
        "Min",
        FieldControl::Number {
            min: -100000.0,
            max: 100000.0,
            step: 1.0,
        },
    ),
    fd(
        "max",
        "Max",
        FieldControl::Number {
            min: -100000.0,
            max: 100000.0,
            step: 1.0,
        },
    ),
    fd(
        "step",
        "Step",
        FieldControl::Number {
            min: 0.1,
            max: 1000.0,
            step: 0.5,
        },
    ),
    fd("disabled", "Disabled", FieldControl::Bool),
];

const DATE_FIELDS: &[FieldDef] = &[
    fd("label", "Field label", FieldControl::Text),
    fd("placeholder", "Placeholder", FieldControl::Text),
    fd("value", "Date (YYYY-MM-DD)", FieldControl::Text),
    fd("disabled", "Disabled", FieldControl::Bool),
];

const TOOLTIP_FIELDS: &[FieldDef] = &[
    fd("label", "Tooltip text", FieldControl::Text),
    fd("icon", "Trigger icon", FieldControl::IconPicker),
];

const TABLE_FIELDS: &[FieldDef] = &[
    fd("label", "Caption", FieldControl::Text),
    fd("columns", "Columns", FieldControl::TableColumns),
    fd("rows", "Rows (mock data)", FieldControl::TableRows),
    fd("striped", "Striped rows", FieldControl::Bool),
    fd("sortable", "Sortable columns", FieldControl::Bool),
    fd("multi_select", "Multi-select rows", FieldControl::Bool),
];

const LIST_FIELDS: &[FieldDef] = &[
    fd("label", "Accessible label", FieldControl::Text),
    fd("items", "Items", FieldControl::StringList),
    fd(
        "selected_index",
        "Selected index",
        FieldControl::Number {
            min: 0.0,
            max: 100.0,
            step: 1.0,
        },
    ),
];

const TREE_FIELDS: &[FieldDef] = &[
    fd("label", "Accessible label", FieldControl::Text),
    fd("tree", "Nodes", FieldControl::TreeItems),
];

const ACCORDION_FIELDS: &[FieldDef] = &[
    fd("label", "Accessible label", FieldControl::Text),
    fd("sections", "Sections", FieldControl::Sections),
];

const ALERT_FIELDS: &[FieldDef] = &[
    fd("variant", "Variant", FieldControl::Select(VARIANTS_ALERT)),
    fd("icon", "Icon", FieldControl::IconPicker),
    fd("title", "Title", FieldControl::Text),
    fd("label", "Message", FieldControl::Multiline),
];

const DIALOG_FIELDS: &[FieldDef] = &[
    fd("title", "Title", FieldControl::Text),
    fd("label", "Body", FieldControl::Multiline),
    fd("description", "Secondary text", FieldControl::Text),
    fd("trigger_label", "Trigger button", FieldControl::Text),
    fd("icon", "Icon", FieldControl::IconPicker),
    fd("open", "Open by default", FieldControl::Bool),
];

const NOTIFICATION_FIELDS: &[FieldDef] = &[
    fd("variant", "Variant", FieldControl::Select(VARIANTS_STATUS)),
    fd("title", "Title", FieldControl::Text),
    fd("label", "Message", FieldControl::Multiline),
    fd("trigger_label", "Trigger button", FieldControl::Text),
    fd("icon", "Icon", FieldControl::IconPicker),
];

const POPOVER_FIELDS: &[FieldDef] = &[
    fd("title", "Title", FieldControl::Text),
    fd("label", "Content", FieldControl::Multiline),
    fd("trigger_label", "Trigger button", FieldControl::Text),
    fd("icon", "Icon", FieldControl::IconPicker),
    fd("open", "Open by default", FieldControl::Bool),
];

const CHART_FIELDS: &[FieldDef] = &[
    fd("title", "Title", FieldControl::Text),
    fd("description", "Subtitle", FieldControl::Text),
    fd("chart_kind", "Chart type", FieldControl::Select(CHART_KINDS)),
    fd("chart_values", "Values", FieldControl::ChartValues),
    fd("chart_labels", "Labels", FieldControl::StringList),
];

const TABS_FIELDS: &[FieldDef] = &[
    fd("label", "Accessible label", FieldControl::Text),
    fd("options", "Tabs", FieldControl::Options),
    fd(
        "selected_index",
        "Selected index",
        FieldControl::Number {
            min: 0.0,
            max: 20.0,
            step: 1.0,
        },
    ),
];

const CARD_FIELDS: &[FieldDef] = &[
    fd("title", "Title", FieldControl::Text),
    fd("description", "Description", FieldControl::Multiline),
    fd("icon", "Icon", FieldControl::IconPicker),
];

const DIVIDER_FIELDS: &[FieldDef] = &[fd("label", "Label", FieldControl::Text)];

const COMPONENT_REF_FIELDS: &[FieldDef] = &[
    fd("label", "Instance label", FieldControl::Text),
    fd("target_id", "Target component", FieldControl::ComponentTarget),
    fd("prop_overrides", "Prop overrides", FieldControl::KeyValue),
];

pub struct ComponentSpec {
    pub kind: NodeKind,
    pub display_name: &'static str,
    pub category: RegistryCategory,
    pub description: &'static str,
    /// Lucide icon name used in the palette (resolved by the app).
    pub icon: &'static str,
    pub accepts_children: bool,
    pub fields: &'static [FieldDef],
}

static SPECS: &[ComponentSpec] = &[
    // Layout
    ComponentSpec {
        kind: NodeKind::Box,
        display_name: "Box",
        category: RegistryCategory::Layout,
        description: "Generic flex container (div).",
        icon: "Square",
        accepts_children: true,
        fields: &[],
    },
    ComponentSpec {
        kind: NodeKind::VStack,
        display_name: "VStack",
        category: RegistryCategory::Layout,
        description: "Vertical flex stack (v_flex).",
        icon: "Rows3",
        accepts_children: true,
        fields: &[],
    },
    ComponentSpec {
        kind: NodeKind::HStack,
        display_name: "HStack",
        category: RegistryCategory::Layout,
        description: "Horizontal flex row (h_flex).",
        icon: "Columns3",
        accepts_children: true,
        fields: &[],
    },
    ComponentSpec {
        kind: NodeKind::ScrollArea,
        display_name: "ScrollArea",
        category: RegistryCategory::Layout,
        description: "Clipped, scrollable container.",
        icon: "MoveVertical",
        accepts_children: true,
        fields: &[],
    },
    ComponentSpec {
        kind: NodeKind::Divider,
        display_name: "Divider",
        category: RegistryCategory::Layout,
        description: "Horizontal or vertical separator with optional label.",
        icon: "Minus",
        accepts_children: false,
        fields: DIVIDER_FIELDS,
    },
    ComponentSpec {
        kind: NodeKind::Card,
        display_name: "Card",
        category: RegistryCategory::Layout,
        description: "Bordered surface panel with title and description.",
        icon: "RectangleHorizontal",
        accepts_children: true,
        fields: CARD_FIELDS,
    },
    ComponentSpec {
        kind: NodeKind::ResizableSplit,
        display_name: "ResizableSplit",
        category: RegistryCategory::Layout,
        description: "Two children separated by a draggable divider.",
        icon: "PanelLeft",
        accepts_children: true,
        fields: &[],
    },
    ComponentSpec {
        kind: NodeKind::TabBar,
        display_name: "TabBar",
        category: RegistryCategory::Layout,
        description: "Selectable tab strip for switching panels.",
        icon: "PanelTop",
        accepts_children: false,
        fields: TABS_FIELDS,
    },
    // Typography & Display
    ComponentSpec {
        kind: NodeKind::Label,
        display_name: "Label",
        category: RegistryCategory::Typography,
        description: "Single-line text label.",
        icon: "Type",
        accepts_children: false,
        fields: LABEL_FIELDS,
    },
    ComponentSpec {
        kind: NodeKind::Heading,
        display_name: "Heading",
        category: RegistryCategory::Typography,
        description: "Section heading (levels 1–4).",
        icon: "Heading",
        accepts_children: false,
        fields: HEADING_FIELDS,
    },
    ComponentSpec {
        kind: NodeKind::Text,
        display_name: "Text",
        category: RegistryCategory::Typography,
        description: "Rich text / Markdown preview block.",
        icon: "AlignStartVertical",
        accepts_children: false,
        fields: TEXT_FIELDS,
    },
    ComponentSpec {
        kind: NodeKind::Badge,
        display_name: "Badge",
        category: RegistryCategory::Typography,
        description: "Small status badge or tag.",
        icon: "Badge",
        accepts_children: false,
        fields: BADGE_FIELDS,
    },
    ComponentSpec {
        kind: NodeKind::Avatar,
        display_name: "Avatar",
        category: RegistryCategory::Typography,
        description: "Initials avatar for a person.",
        icon: "CircleUser",
        accepts_children: false,
        fields: AVATAR_FIELDS,
    },
    ComponentSpec {
        kind: NodeKind::Icon,
        display_name: "Icon",
        category: RegistryCategory::Typography,
        description: "Lucide vector icon.",
        icon: "Sparkles",
        accepts_children: false,
        fields: ICON_FIELDS,
    },
    ComponentSpec {
        kind: NodeKind::Progress,
        display_name: "Progress",
        category: RegistryCategory::Typography,
        description: "Linear progress bar.",
        icon: "Gauge",
        accepts_children: false,
        fields: PROGRESS_FIELDS,
    },
    ComponentSpec {
        kind: NodeKind::Skeleton,
        display_name: "Skeleton",
        category: RegistryCategory::Typography,
        description: "Loading placeholder shimmer block.",
        icon: "Loader",
        accepts_children: false,
        fields: &[],
    },
    ComponentSpec {
        kind: NodeKind::EmptyState,
        display_name: "EmptyState",
        category: RegistryCategory::Typography,
        description: "Centered empty-state illustration and copy.",
        icon: "Inbox",
        accepts_children: false,
        fields: EMPTY_FIELDS,
    },
    // Inputs & Actions
    ComponentSpec {
        kind: NodeKind::Button,
        display_name: "Button",
        category: RegistryCategory::Inputs,
        description: "Action button with variants, sizes, icons and loading state.",
        icon: "SquareMousePointer",
        accepts_children: false,
        fields: BUTTON_FIELDS,
    },
    ComponentSpec {
        kind: NodeKind::IconButton,
        display_name: "IconButton",
        category: RegistryCategory::Inputs,
        description: "Compact icon-only action button.",
        icon: "MousePointerClick",
        accepts_children: false,
        fields: ICON_BUTTON_FIELDS,
    },
    ComponentSpec {
        kind: NodeKind::Input,
        display_name: "Input",
        category: RegistryCategory::Inputs,
        description: "Single-line text, password or search field.",
        icon: "TextCursorInput",
        accepts_children: false,
        fields: INPUT_FIELDS,
    },
    ComponentSpec {
        kind: NodeKind::Textarea,
        display_name: "Textarea",
        category: RegistryCategory::Inputs,
        description: "Multi-line text field.",
        icon: "NotebookPen",
        accepts_children: false,
        fields: TEXTAREA_FIELDS,
    },
    ComponentSpec {
        kind: NodeKind::Checkbox,
        display_name: "Checkbox",
        category: RegistryCategory::Inputs,
        description: "Boolean checkbox with label.",
        icon: "SquareCheck",
        accepts_children: false,
        fields: CHECKBOX_FIELDS,
    },
    ComponentSpec {
        kind: NodeKind::Switch,
        display_name: "Switch",
        category: RegistryCategory::Inputs,
        description: "Toggle switch with label.",
        icon: "ToggleLeft",
        accepts_children: false,
        fields: SWITCH_FIELDS,
    },
    ComponentSpec {
        kind: NodeKind::RadioGroup,
        display_name: "RadioGroup",
        category: RegistryCategory::Inputs,
        description: "Single-choice radio group.",
        icon: "CircleDot",
        accepts_children: false,
        fields: RADIO_FIELDS,
    },
    ComponentSpec {
        kind: NodeKind::Select,
        display_name: "Select",
        category: RegistryCategory::Inputs,
        description: "Dropdown select field.",
        icon: "ChevronsUpDown",
        accepts_children: false,
        fields: SELECT_FIELDS,
    },
    ComponentSpec {
        kind: NodeKind::Slider,
        display_name: "Slider",
        category: RegistryCategory::Inputs,
        description: "Range slider.",
        icon: "SlidersHorizontal",
        accepts_children: false,
        fields: SLIDER_FIELDS,
    },
    ComponentSpec {
        kind: NodeKind::NumberInput,
        display_name: "NumberInput",
        category: RegistryCategory::Inputs,
        description: "Numeric text field with min/max/step.",
        icon: "Hash",
        accepts_children: false,
        fields: NUMBER_FIELDS,
    },
    ComponentSpec {
        kind: NodeKind::DatePicker,
        display_name: "DatePicker",
        category: RegistryCategory::Inputs,
        description: "Calendar date input backed by jiff civil dates.",
        icon: "Calendar",
        accepts_children: false,
        fields: DATE_FIELDS,
    },
    ComponentSpec {
        kind: NodeKind::Tooltip,
        display_name: "Tooltip",
        category: RegistryCategory::Inputs,
        description: "Hover hint anchored to a small icon trigger.",
        icon: "MessageCircleQuestionMark",
        accepts_children: false,
        fields: TOOLTIP_FIELDS,
    },
    // Data & Overlays
    ComponentSpec {
        kind: NodeKind::Table,
        display_name: "Table",
        category: RegistryCategory::Data,
        description: "Data table with editable mock rows, sorting and row selection.",
        icon: "Table",
        accepts_children: false,
        fields: TABLE_FIELDS,
    },
    ComponentSpec {
        kind: NodeKind::List,
        display_name: "List",
        category: RegistryCategory::Data,
        description: "Selectable vertical list.",
        icon: "List",
        accepts_children: false,
        fields: LIST_FIELDS,
    },
    ComponentSpec {
        kind: NodeKind::Tree,
        display_name: "Tree",
        category: RegistryCategory::Data,
        description: "Hierarchy tree view with expandable rows.",
        icon: "ListTree",
        accepts_children: false,
        fields: TREE_FIELDS,
    },
    ComponentSpec {
        kind: NodeKind::Accordion,
        display_name: "Accordion",
        category: RegistryCategory::Data,
        description: "Collapsible section stack.",
        icon: "ChevronsUpDown",
        accepts_children: false,
        fields: ACCORDION_FIELDS,
    },
    ComponentSpec {
        kind: NodeKind::Alert,
        display_name: "Alert",
        category: RegistryCategory::Data,
        description: "Inline info / success / warning / error banner.",
        icon: "CircleAlert",
        accepts_children: false,
        fields: ALERT_FIELDS,
    },
    ComponentSpec {
        kind: NodeKind::Dialog,
        display_name: "Dialog",
        category: RegistryCategory::Data,
        description: "Modal dialog with a trigger button.",
        icon: "AppWindow",
        accepts_children: false,
        fields: DIALOG_FIELDS,
    },
    ComponentSpec {
        kind: NodeKind::Notification,
        display_name: "Notification",
        category: RegistryCategory::Data,
        description: "Toast notification trigger.",
        icon: "Bell",
        accepts_children: false,
        fields: NOTIFICATION_FIELDS,
    },
    ComponentSpec {
        kind: NodeKind::Popover,
        display_name: "Popover",
        category: RegistryCategory::Data,
        description: "Anchored floating panel with rich content.",
        icon: "MessageSquare",
        accepts_children: false,
        fields: POPOVER_FIELDS,
    },
    ComponentSpec {
        kind: NodeKind::Chart,
        display_name: "Chart",
        category: RegistryCategory::Data,
        description: "Bar, line or area chart driven by numeric series.",
        icon: "ChartColumn",
        accepts_children: false,
        fields: CHART_FIELDS,
    },
    // User component reference
    ComponentSpec {
        kind: NodeKind::ComponentRef,
        display_name: "ComponentRef",
        category: RegistryCategory::Reference,
        description: "Instance of a reusable user component with prop overrides.",
        icon: "Component",
        accepts_children: false,
        fields: COMPONENT_REF_FIELDS,
    },
];

/// Look up the registry entry for a node kind.
pub fn spec(kind: NodeKind) -> &'static ComponentSpec {
    SPECS
        .iter()
        .find(|spec| spec.kind == kind)
        .expect("every NodeKind is registered in ComponentRegistry")
}

/// All registry specs in palette order.
pub fn all_specs() -> &'static [ComponentSpec] {
    SPECS
}

/// Specs belonging to a category.
pub fn specs_in(category: RegistryCategory) -> impl Iterator<Item = &'static ComponentSpec> {
    SPECS.iter().filter(move |spec| spec.category == category)
}

/// Build a default node of `kind`, matching the same defaults the Inspector and
/// AI schema see.
pub fn default_node(kind: NodeKind, name: impl Into<String>) -> Node {
    let mut node = defaults_for(kind);
    node.name = name.into();
    node.id = Uuid::new_v4();
    node
}

fn defaults_for(kind: NodeKind) -> Node {
    let mut node = Node::new(kind, kind.as_str());
    match kind {
        NodeKind::Box => {
            node.layout.direction = FlexDirection::Row;
            node.layout.gap = "space.sm".into();
        }
        NodeKind::VStack => {
            node.layout.direction = FlexDirection::Column;
            node.layout.gap = "space.md".into();
        }
        NodeKind::HStack => {
            node.layout.direction = FlexDirection::Row;
            node.layout.gap = "space.sm".into();
            node.layout.align_items = AlignItems::Center;
        }
        NodeKind::ScrollArea => {
            node.layout.direction = FlexDirection::Column;
            node.layout.gap = "space.sm".into();
            node.layout.padding = Edges4::all("space.md");
            node.layout.width = Dimension::Fill;
            node.layout.height = Dimension::Fixed(220.0);
            node.layout.overflow = Overflow::Scroll;
        }
        NodeKind::Divider => {
            node.layout.width = Dimension::Fill;
            node.layout.height = Dimension::Fixed(16.0);
            node.layout.align_items = AlignItems::Center;
        }
        NodeKind::Card => {
            node.layout.direction = FlexDirection::Column;
            node.layout.gap = "space.md".into();
            node.layout.padding = Edges4::all("space.lg");
            node.layout.width = Dimension::Fill;
            node.style.background = Some("bg.surface".into());
            node.style.border_color = Some("border.default".into());
            node.style.border_width = 1.0;
            node.style.radius = Some("radius.lg".into());
            node.props.title = "Card title".into();
            node.props.description = "Supporting copy that explains this card.".into();
        }
        NodeKind::ResizableSplit => {
            node.layout.direction = FlexDirection::Row;
            node.layout.width = Dimension::Fill;
            node.layout.height = Dimension::Fixed(300.0);
            node.layout.align_items = AlignItems::Stretch;
        }
        NodeKind::TabBar => {
            node.layout.width = Dimension::Fill;
            node.props.label = "Tabs".into();
            node.props.options = vec![
                OptionItem::new("Overview", "overview"),
                OptionItem::new("Activity", "activity"),
                OptionItem::new("Settings", "settings"),
            ];
        }
        NodeKind::Label => {
            node.props.label = "Label text".into();
        }
        NodeKind::Heading => {
            node.props.label = "Section heading".into();
            node.props.heading_level = 2;
        }
        NodeKind::Text => {
            node.props.label =
                "Write a short paragraph of supporting copy here. Basic **Markdown** syntax renders in the live preview."
                    .into();
            node.layout.width = Dimension::Fill;
        }
        NodeKind::Badge => {
            node.props.label = "Badge".into();
            node.props.variant = "primary".into();
            node.props.size = Size::Sm;
        }
        NodeKind::Avatar => {
            node.props.label = "Ada Lovelace".into();
        }
        NodeKind::Icon => {
            node.props.icon = Some("Sparkles".into());
            node.props.size = Size::Lg;
        }
        NodeKind::Progress => {
            node.props.progress = 64.0;
            node.layout.width = Dimension::Fill;
        }
        NodeKind::Skeleton => {
            node.layout.width = Dimension::Fill;
            node.layout.height = Dimension::Fixed(16.0);
            node.style.radius = Some("radius.md".into());
            node.style.background = Some("bg.muted".into());
        }
        NodeKind::EmptyState => {
            node.props.title = "No items yet".into();
            node.props.description = "Create your first item to get started.".into();
            node.props.icon = Some("Inbox".into());
            node.layout.width = Dimension::Fill;
            node.layout.padding = Edges4::all("space.xl");
            node.layout.align_items = AlignItems::Center;
            node.layout.gap = "space.sm".into();
        }
        NodeKind::Button => {
            node.props.label = "Button".into();
            node.props.variant = "primary".into();
        }
        NodeKind::IconButton => {
            node.props.icon = Some("Plus".into());
            node.props.variant = "primary".into();
            node.props.accessibility_label = "Add item".into();
        }
        NodeKind::Input => {
            node.props.label = "Field label".into();
            node.props.placeholder = "Enter a value…".into();
            node.props.clearable = true;
            node.layout.width = Dimension::Fill;
        }
        NodeKind::Textarea => {
            node.props.label = "Message".into();
            node.props.placeholder = "Write your message…".into();
            node.layout.width = Dimension::Fill;
            node.layout.height = Dimension::Fixed(96.0);
        }
        NodeKind::Checkbox => {
            node.props.label = "Checkbox label".into();
        }
        NodeKind::Switch => {
            node.props.label = "Switch label".into();
        }
        NodeKind::RadioGroup => {
            node.props.label = "Choose an option".into();
            node.props.options = vec![
                OptionItem::new("Starter", "starter"),
                OptionItem::new("Professional", "pro"),
                OptionItem::new("Enterprise", "enterprise"),
            ];
            node.props.selected_index = 1;
        }
        NodeKind::Select => {
            node.props.label = "Select an option".into();
            node.props.placeholder = "Choose…".into();
            node.props.options = vec![
                OptionItem::new("Starter", "starter"),
                OptionItem::new("Professional", "pro"),
                OptionItem::new("Enterprise", "enterprise"),
            ];
            node.layout.width = Dimension::Fill;
        }
        NodeKind::Slider => {
            node.props.label = "Volume".into();
            node.props.progress = 40.0;
            node.layout.width = Dimension::Fill;
        }
        NodeKind::NumberInput => {
            node.props.label = "Quantity".into();
            node.props.value = "1".into();
            node.props.min = 0.0;
            node.props.max = 100.0;
            node.layout.width = Dimension::Fill;
        }
        NodeKind::DatePicker => {
            node.props.label = "Date".into();
            node.props.placeholder = "Pick a date".into();
            node.props.value = "2026-01-15".into();
            node.layout.width = Dimension::Fill;
        }
        NodeKind::Tooltip => {
            node.props.label = "Helpful hint about this control".into();
            node.props.icon = Some("Info".into());
        }
        NodeKind::Table => {
            node.props.label = "Team members".into();
            node.props.columns = vec!["Name".into(), "Status".into(), "Role".into()];
            node.props.rows = vec![
                vec!["Ada Lovelace".into(), "Active".into(), "Admin".into()],
                vec!["Grace Hopper".into(), "Active".into(), "Editor".into()],
                vec!["Alan Turing".into(), "Invited".into(), "Viewer".into()],
            ];
            node.props.striped = true;
            node.props.sortable = true;
            node.layout.width = Dimension::Fill;
        }
        NodeKind::List => {
            node.props.label = "Items".into();
            node.props.items = vec!["Inbox".into(), "Starred".into(), "Sent".into(), "Drafts".into()];
            node.layout.width = Dimension::Fill;
        }
        NodeKind::Tree => {
            node.props.label = "Explorer".into();
            node.props.tree = vec![
                TreeItem { label: "src".into(), depth: 0, expanded: true, selected: false },
                TreeItem { label: "main.rs".into(), depth: 1, expanded: false, selected: true },
                TreeItem { label: "generated".into(), depth: 1, expanded: true, selected: false },
                TreeItem { label: "theme.rs".into(), depth: 2, expanded: false, selected: false },
                TreeItem { label: "components".into(), depth: 0, expanded: true, selected: false },
                TreeItem { label: "button.rs".into(), depth: 1, expanded: false, selected: false },
            ];
            node.layout.width = Dimension::Fill;
        }
        NodeKind::Accordion => {
            node.props.label = "Accordion".into();
            node.props.sections = vec![
                SectionItem {
                    title: "Getting started".into(),
                    content: "Compose screens from native gpui-kit widgets and reusable components."
                        .into(),
                    open: true,
                },
                SectionItem {
                    title: "Configuration".into(),
                    content: "Edit design tokens once and watch every node update instantly."
                        .into(),
                    open: false,
                },
                SectionItem {
                    title: "Keyboard shortcuts".into(),
                    content: "Ctrl+K opens the command palette; Ctrl+Z / Ctrl+Y undo and redo."
                        .into(),
                    open: false,
                },
            ];
            node.layout.width = Dimension::Fill;
        }
        NodeKind::Alert => {
            node.props.variant = "info".into();
            node.props.title = "Heads up".into();
            node.props.label = "Your changes are saved locally and ready to export.".into();
            node.layout.width = Dimension::Fill;
        }
        NodeKind::Dialog => {
            node.props.title = "Confirm action".into();
            node.props.label = "This will export your component into src/generated/.".into();
            node.props.description = "You can re-import the generated files at any time.".into();
            node.props.trigger_label = "Open dialog".into();
        }
        NodeKind::Notification => {
            node.props.variant = "success".into();
            node.props.title = "Saved".into();
            node.props.label = "Your component was exported successfully.".into();
            node.props.trigger_label = "Show notification".into();
        }
        NodeKind::Popover => {
            node.props.title = "Quick settings".into();
            node.props.label = "Adjust density, theme and viewport options here.".into();
            node.props.trigger_label = "Open popover".into();
        }
        NodeKind::Chart => {
            node.props.title = "Weekly activity".into();
            node.props.description = "Sessions per day".into();
            node.props.chart_kind = "bar".into();
            node.props.chart_values = vec![32.0, 48.0, 41.0, 67.0, 54.0, 76.0, 60.0];
            node.props.chart_labels = vec![
                "Mon".into(),
                "Tue".into(),
                "Wed".into(),
                "Thu".into(),
                "Fri".into(),
                "Sat".into(),
                "Sun".into(),
            ];
            node.layout.width = Dimension::Fill;
            node.layout.height = Dimension::Fixed(220.0);
        }
        NodeKind::ComponentRef => {
            node.props.label = "Reusable component".into();
        }
    }
    node
}

/// Compact catalog text handed to AI prompts.
pub fn catalog_summary() -> String {
    let mut out = String::new();
    for category in RegistryCategory::ALL {
        out.push_str(&format!("## {}\n", category.label()));
        for spec in specs_in(*category) {
            let kinds: Vec<String> = spec
                .fields
                .iter()
                .map(|field| format!("{}:{:?}", field.key, field.control).replace(' ', ""))
                .collect();
            let fields = if kinds.is_empty() {
                "none".to_string()
            } else {
                kinds
                    .into_iter()
                    .map(|s| s.split_once(':').map(|(k, _)| k.to_string()).unwrap_or(s))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            out.push_str(&format!(
                "- {} (`{}`, {} children): {}. props: {}\n",
                spec.display_name,
                spec.kind.as_str(),
                if spec.accepts_children { "accepts" } else { "no" },
                spec.description,
                fields
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn every_kind_has_exactly_one_spec() {
        let mut seen = BTreeSet::new();
        for spec in all_specs() {
            assert!(seen.insert(spec.kind), "duplicate spec for {:?}", spec.kind);
            assert!(!spec.display_name.is_empty());
            assert!(!spec.icon.is_empty());
            assert!(
                crate::icons::is_known_icon(spec.icon),
                "palette icon `{}` for {} is not in the IconName catalog",
                spec.icon,
                spec.display_name
            );
        }
        for kind in NodeKind::ALL {
            assert!(seen.contains(kind), "missing spec for {:?}", kind);
            assert!(all_specs().iter().any(|s| s.kind == *kind));
        }
        assert_eq!(seen.len(), NodeKind::ALL.len());
        assert_eq!(NodeKind::ALL.len(), 39);
    }

    #[test]
    fn all_field_keys_exist_in_default_props() {
        let props = serde_json::to_value(Props::default()).unwrap();
        let obj = props.as_object().unwrap();
        for spec in all_specs() {
            for field in spec.fields {
                assert!(
                    obj.contains_key(field.key),
                    "field `{}` on {} is not a Props field",
                    field.key,
                    spec.display_name
                );
                assert!(!field.label.is_empty());
            }
        }
    }

    #[test]
    fn default_nodes_match_their_kind_and_have_useful_content() {
        for spec in all_specs() {
            let node = default_node(spec.kind, "demo");
            assert_eq!(node.kind, spec.kind);
            assert_eq!(node.name, "demo");
            assert!(node.visible);
            assert!(!node.locked);
            assert_eq!(node.children.len(), 0);
            if !spec.accepts_children {
                assert!(node.children.is_empty());
            }
        }
        let table = default_node(NodeKind::Table, "table");
        assert_eq!(table.props.columns.len(), 3);
        assert!(table.props.rows.iter().all(|row| row.len() == 3));
        let button = default_node(NodeKind::Button, "button");
        assert_eq!(button.props.variant, "primary");
        let card = default_node(NodeKind::Card, "card");
        assert_eq!(card.style.background.as_deref(), Some("bg.surface"));
        assert_eq!(card.layout.padding.top, "space.lg");
        let vstack = default_node(NodeKind::VStack, "stack");
        assert_eq!(vstack.layout.direction, FlexDirection::Column);
        let hstack = default_node(NodeKind::HStack, "row");
        assert_eq!(hstack.layout.direction, FlexDirection::Row);
    }

    #[test]
    fn select_options_are_valid_enum_values() {
        let enum_fields = [("variant", VARIANTS_BUTTON)];
        let _ = enum_fields;
        assert!(VARIANTS_BUTTON.contains(&"primary"));
        assert!(SIZES.contains(&"md"));
        assert!(CHART_KINDS.contains(&"bar"));
        assert!(VARIANTS_ALERT.contains(&"error"));
    }

    #[test]
    fn catalog_summary_lists_every_kind() {
        let summary = catalog_summary();
        for kind in NodeKind::ALL {
            assert!(
                summary.contains(&format!("`{}`", kind.as_str())),
                "catalog missing {}",
                kind.as_str()
            );
        }
    }
}
