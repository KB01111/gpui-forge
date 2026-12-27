//! Schema validation, token reference checks and accessibility audits.

use crate::model::*;
use crate::registry;
use crate::tokens::{Color, DesignTokens, ThemeMode, TokenError};
use crate::util::is_valid_rust_ident;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

impl Severity {
    pub fn label(&self) -> &'static str {
        match self {
            Severity::Error => "Error",
            Severity::Warning => "Warning",
            Severity::Info => "Info",
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "info",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ValidationIssue {
    pub severity: Severity,
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component: Option<String>,
}

impl ValidationIssue {
    pub fn new(severity: Severity, code: &str, message: impl Into<String>) -> Self {
        Self {
            severity,
            code: code.to_string(),
            message: message.into(),
            node_id: None,
            component: None,
        }
    }

    pub fn on_node(mut self, node_id: Uuid) -> Self {
        self.node_id = Some(node_id);
        self
    }

    pub fn in_component(mut self, component: &str) -> Self {
        self.component = Some(component.to_string());
        self
    }
}

impl std::fmt::Display for ValidationIssue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}", self.severity.label(), self.message)
    }
}

pub fn error_count(issues: &[ValidationIssue]) -> usize {
    issues
        .iter()
        .filter(|i| i.severity == Severity::Error)
        .count()
}

pub fn warning_count(issues: &[ValidationIssue]) -> usize {
    issues
        .iter()
        .filter(|i| i.severity == Severity::Warning)
        .count()
}

fn push_node_issue(
    issues: &mut Vec<ValidationIssue>,
    component: &str,
    node_id: Uuid,
    severity: Severity,
    code: &str,
    message: impl Into<String>,
) {
    issues.push(
        ValidationIssue::new(severity, code, message)
            .on_node(node_id)
            .in_component(component),
    );
}

fn push_component_issue(
    issues: &mut Vec<ValidationIssue>,
    component: &str,
    severity: Severity,
    code: &str,
    message: impl Into<String>,
) {
    issues.push(ValidationIssue::new(severity, code, message).in_component(component));
}

/// Validate the design tokens themselves (colour formats and scales).
pub fn validate_tokens(tokens: &DesignTokens) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    for (mode, palette) in [
        (ThemeMode::Light, &tokens.light),
        (ThemeMode::Dark, &tokens.dark),
    ] {
        for (key, value) in palette.entries() {
            if value.eq_ignore_ascii_case("transparent") {
                continue;
            }
            if let Err(err) = Color::parse_hex(value) {
                issues.push(ValidationIssue::new(
                    Severity::Error,
                    "tokens.invalid_color",
                    format!(
                        "{} palette: {key} has invalid colour `{value}` ({err})",
                        mode.as_str()
                    ),
                ));
            }
        }
    }
    for (key, value) in &tokens.spacing {
        if *value < 0.0 {
            issues.push(ValidationIssue::new(
                Severity::Error,
                "tokens.negative_spacing",
                format!("spacing token `space.{key}` is negative ({value})"),
            ));
        }
    }
    for (key, value) in &tokens.radius {
        if *value < 0.0 {
            issues.push(ValidationIssue::new(
                Severity::Error,
                "tokens.negative_radius",
                format!("radius token `radius.{key}` is negative ({value})"),
            ));
        }
    }
    for (key, value) in &tokens.typography.sizes {
        if *value <= 0.0 {
            issues.push(ValidationIssue::new(
                Severity::Error,
                "tokens.invalid_font_size",
                format!("font token `font.{key}` must be positive (got {value})"),
            ));
        }
    }
    if tokens.typography.sans_family.trim().is_empty() {
        issues.push(ValidationIssue::new(
            Severity::Warning,
            "tokens.empty_font_family",
            "Typography sans font family is empty",
        ));
    }
    if tokens.typography.mono_family.trim().is_empty() {
        issues.push(ValidationIssue::new(
            Severity::Warning,
            "tokens.empty_font_family",
            "Typography mono font family is empty",
        ));
    }

    // Contrast audit on the primary text/surface pairings.
    let pairs = [
        ("fg.primary", "bg.surface", 4.5, "primary text on surfaces"),
        ("fg.primary", "bg.canvas", 4.5, "primary text on the canvas"),
        ("fg.muted", "bg.surface", 3.0, "muted text on surfaces"),
        ("fg.on_accent", "accent.default", 3.0, "text on accent buttons"),
    ];
    for (mode, palette) in [
        (ThemeMode::Light, &tokens.light),
        (ThemeMode::Dark, &tokens.dark),
    ] {
        for (fg_token, bg_token, minimum, description) in pairs {
            let (Some(fg_hex), Some(bg_hex)) = (palette.get(fg_token), palette.get(bg_token)) else {
                continue;
            };
            let (Ok(fg), Ok(bg)) = (Color::parse_hex(fg_hex), Color::parse_hex(bg_hex)) else {
                continue;
            };
            let ratio = Color::contrast_ratio(fg, bg);
            if ratio < minimum {
                issues.push(ValidationIssue::new(
                    Severity::Warning,
                    "tokens.low_contrast",
                    format!(
                        "{} palette: {} has low contrast ({ratio:.2}:1, want >= {minimum}:1 for {description})",
                        mode.as_str(),
                        fg_token
                    ),
                ));
            }
        }
    }
    issues
}

/// Validate one component document in the context of all project components
/// (needed for resolving `ComponentRef` targets and cycles).
pub fn validate_document(
    doc: &ComponentDoc,
    tokens: &DesignTokens,
    components: &[ComponentDoc],
) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    let component_name = doc.name.as_str();

    if doc.name.trim().is_empty() {
        push_component_issue(
            &mut issues,
            component_name,
            Severity::Error,
            "component.name.empty",
            "Component name is empty",
        );
    } else if !is_valid_rust_ident(&doc.name)
        || !doc
            .name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_uppercase())
    {
        push_component_issue(
            &mut issues,
            component_name,
            Severity::Warning,
            "component.name.style",
            format!(
                "Component name `{}` is not PascalCase; exported struct will be `{}`",
                doc.name,
                crate::util::rust_struct_name(&doc.name)
            ),
        );
    }
    if doc.schema_version != SCHEMA_VERSION {
        push_component_issue(
            &mut issues,
            component_name,
            Severity::Warning,
            "component.schema_version",
            format!(
                "Component schema version {} differs from supported version {SCHEMA_VERSION}",
                doc.schema_version
            ),
        );
    }

    // Duplicate ids and names.
    let mut id_counts: BTreeMap<Uuid, usize> = BTreeMap::new();
    let mut name_counts: BTreeMap<String, usize> = BTreeMap::new();
    doc.root.walk(&mut |node, _| {
        *id_counts.entry(node.id).or_insert(0) += 1;
        *name_counts.entry(node.name.clone()).or_insert(0) += 1;
    });
    for (id, count) in &id_counts {
        if *count > 1 {
            push_component_issue(
                &mut issues,
                component_name,
                Severity::Error,
                "node.duplicate_id",
                format!("Node id {id} appears {count} times"),
            );
        }
    }
    for (name, count) in &name_counts {
        if *count > 1 {
            push_component_issue(
                &mut issues,
                component_name,
                Severity::Warning,
                "node.duplicate_name",
                format!(
                    "Node name `{name}` is used by {count} nodes; exported helpers get unique suffixes"
                ),
            );
        }
    }

    // Parent/child acceptance checks.
    doc.root.walk(&mut |node, _| {
        if !node.children.is_empty() && !registry::spec(node.kind).accepts_children {
            push_node_issue(
                &mut issues,
                component_name,
                node.id,
                Severity::Warning,
                "node.leaf_with_children",
                format!(
                    "`{}` ({}) does not accept children; {} child node(s) will be ignored",
                    node.name,
                    node.kind.as_str(),
                    node.children.len()
                ),
            );
        }
    });

    // Per-node checks.
    let mut node_issues = Vec::new();
    doc.root.walk(&mut |node, _| {
        validate_node(node, doc, tokens, components, component_name, &mut node_issues);
    });
    issues.extend(node_issues);

    if let Some(cycle) = find_ref_cycle(doc, components) {
        push_component_issue(
            &mut issues,
            component_name,
            Severity::Error,
            "component_ref.cycle",
            format!(
                "ComponentRef cycle detected: {}",
                cycle
                    .iter()
                    .map(|id| {
                        components
                            .iter()
                            .find(|c| c.id == *id)
                            .map(|c| c.name.clone())
                            .unwrap_or_else(|| id.to_string())
                    })
                    .collect::<Vec<_>>()
                    .join(" -> ")
            ),
        );
    }

    issues
}

fn check_color(
    issues: &mut Vec<ValidationIssue>,
    component: &str,
    node: &Node,
    field: &str,
    value: &str,
    tokens: &DesignTokens,
) {
    let label = format!("`{}` ({})", node.name, node.kind.as_str());
    match tokens.resolve_color(value, ThemeMode::Light) {
        Ok(_) => {}
        Err(TokenError::UnknownColorToken(_)) => push_node_issue(
            issues,
            component,
            node.id,
            Severity::Error,
            "tokens.unknown_color",
            format!("{label}: {field} references unknown colour token `{value}`"),
        ),
        Err(err) => push_node_issue(
            issues,
            component,
            node.id,
            Severity::Error,
            "tokens.invalid_color",
            format!("{label}: {field} is invalid: {err}"),
        ),
    }
}

fn validate_node(
    node: &Node,
    doc: &ComponentDoc,
    tokens: &DesignTokens,
    components: &[ComponentDoc],
    component_name: &str,
    issues: &mut Vec<ValidationIssue>,
) {
    let label = format!("`{}` ({})", node.name, node.kind.as_str());
    macro_rules! report {
        ($severity:expr, $code:expr, $message:expr $(,)?) => {
            push_node_issue(issues, component_name, node.id, $severity, $code, $message)
        };
    }

    // ---- layout lengths ----
    {
        let mut check_len = |field: &str, value: &str| {
            match tokens.resolve_len(value) {
                Ok(px) if px < 0.0 && field == "gap" => report!(
                    Severity::Warning,
                    "layout.negative_gap",
                    format!("{label}: layout.{field} is negative ({value})")
                ),
                Ok(_) => {}
                Err(TokenError::UnknownToken(_)) => report!(
                    Severity::Error,
                    "tokens.unknown_length",
                    format!("{label}: layout.{field} references unknown token `{value}`")
                ),
                Err(err) => report!(
                    Severity::Error,
                    "tokens.invalid_length",
                    format!("{label}: layout.{field} is invalid: {err}")
                ),
            }
        };
        check_len("gap", &node.layout.gap);
        for (edge, value) in [
            ("padding.top", &node.layout.padding.top),
            ("padding.right", &node.layout.padding.right),
            ("padding.bottom", &node.layout.padding.bottom),
            ("padding.left", &node.layout.padding.left),
            ("margin.top", &node.layout.margin.top),
            ("margin.right", &node.layout.margin.right),
            ("margin.bottom", &node.layout.margin.bottom),
            ("margin.left", &node.layout.margin.left),
            ("inset.top", &node.layout.inset.top),
            ("inset.right", &node.layout.inset.right),
            ("inset.bottom", &node.layout.inset.bottom),
            ("inset.left", &node.layout.inset.left),
        ] {
            check_len(edge, value);
        }
        for (field, value) in [
            ("min_width", &node.layout.min_width),
            ("max_width", &node.layout.max_width),
            ("min_height", &node.layout.min_height),
            ("max_height", &node.layout.max_height),
        ] {
            if let Some(value) = value {
                check_len(field, value);
            }
        }
    }
    if let Dimension::Fixed(width) = node.layout.width {
        if width < 0.0 {
            report!(
                Severity::Warning,
                "layout.negative_size",
                format!("{label}: fixed width is negative ({width}px)"),
            );
        }
    }
    if let Dimension::Fixed(height) = node.layout.height {
        if height < 0.0 {
            report!(
                Severity::Warning,
                "layout.negative_size",
                format!("{label}: fixed height is negative ({height}px)"),
            );
        }
    }

    // ---- style colors & tokens ----
    for (field, value) in [
        ("style.background", &node.style.background),
        ("style.foreground", &node.style.foreground),
        ("style.border_color", &node.style.border_color),
    ] {
        if let Some(value) = value {
            check_color(issues, component_name, node, field, value, tokens);
        }
    }
    if node.style.border_width < 0.0 {
        report!(
            Severity::Warning,
            "style.negative_border",
            format!("{label}: border_width is negative"),
        );
    }
    if let Some(opacity) = node.style.opacity {
        if !(0.0..=1.0).contains(&opacity) {
            report!(
                Severity::Warning,
                "style.opacity_range",
                format!("{label}: opacity {opacity} is outside 0.0..=1.0"),
            );
        }
    }
    if let Some(value) = &node.style.radius {
        if let Err(err) = tokens.resolve_len(value) {
            report!(
                Severity::Error,
                "tokens.unknown_length",
                format!("{label}: style.radius is invalid: {err}"),
            );
        }
    }
    if let Some(value) = &node.style.font_size {
        if let Err(err) = tokens.resolve_len(value) {
            report!(
                Severity::Error,
                "tokens.unknown_length",
                format!("{label}: style.font_size is invalid: {err}"),
            );
        }
    }
    if let Some(weight) = node.style.font_weight {
        if !(100..=900).contains(&weight) {
            report!(
                Severity::Warning,
                "style.font_weight_range",
                format!("{label}: font_weight {weight} is outside 100..=900"),
            );
        }
    }
    if let Some(icon) = &node.props.icon {
        if !crate::icons::is_known_icon(icon) {
            report!(
                Severity::Warning,
                "icon.unknown",
                format!("{label}: unknown icon `{icon}`; export falls back to Square"),
            );
        }
    }

    // ---- state overrides ----
    for (state, over) in &node.state_overrides {
        for (field, value) in [
            ("background", &over.background),
            ("foreground", &over.foreground),
            ("border_color", &over.border_color),
        ] {
            if let Some(value) = value {
                check_color(
                    issues,
                    component_name,
                    node,
                    &format!("state_overrides.{}.{field}", state.as_str()),
                    value,
                    tokens,
                );
            }
        }
        if let Some(icon) = &over.icon {
            if !crate::icons::is_known_icon(icon) {
                report!(
                    Severity::Warning,
                    "icon.unknown",
                    format!(
                        "{label}: {} override uses unknown icon `{icon}`",
                        state.as_str()
                    ),
                );
            }
        }
        if let Some(opacity) = over.opacity {
            if !(0.0..=1.0).contains(&opacity) {
                report!(
                    Severity::Warning,
                    "style.opacity_range",
                    format!(
                        "{label}: {} override opacity {opacity} is outside 0.0..=1.0",
                        state.as_str()
                    ),
                );
            }
        }
    }

    // ---- state bindings & handlers ----
    for binding in &node.state_bindings {
        if !crate::util::valid_var_name(&binding.variable) {
            report!(
                Severity::Error,
                "state.invalid_variable",
                format!(
                    "{label}: `{}` is not a valid snake_case state variable",
                    binding.variable
                ),
            );
        }
        if let Err(err) = binding.var_type.validate_initial(&binding.initial) {
            report!(
                Severity::Error,
                "state.invalid_initial",
                format!(
                    "{label}: state variable `{}` has invalid initial value: {err}",
                    binding.variable
                ),
            );
        }
    }
    for event in &node.events {
        if !crate::util::valid_var_name(&event.handler) {
            report!(
                Severity::Error,
                "events.invalid_handler",
                format!(
                    "{label}: handler `{}` is not a valid snake_case identifier",
                    event.handler
                ),
            );
        }
        let known = matches!(
            event.event.as_str(),
            "on_click"
                | "on_change"
                | "on_submit"
                | "on_row_click"
                | "on_select"
                | "on_toggle"
                | "on_close"
                | "on_input"
        );
        if !known {
            report!(
                Severity::Warning,
                "events.unknown_event",
                format!("{label}: `{}` is not a known event kind", event.event),
            );
        }
    }

    // ---- unsupported props ----
    let spec = registry::spec(node.kind);
    let props_value = serde_json::to_value(&node.props).unwrap_or(Value::Null);
    let defaults_value = serde_json::to_value(Props::default()).unwrap_or(Value::Null);
    if let (Some(props), Some(defaults)) = (props_value.as_object(), defaults_value.as_object()) {
        let declared: BTreeSet<&str> = spec.fields.iter().map(|f| f.key).collect();
        for (key, value) in props {
            if !declared.contains(key.as_str()) && defaults.get(key) != Some(value) {
                report!(
                    Severity::Warning,
                    "props.unused_prop",
                    format!("{label}: prop `{key}` is not used by {}", spec.display_name),
                );
            }
        }
    }

    // ---- kind specific validation ----
    let p = &node.props;
    match node.kind {
        NodeKind::Button => {
            let allowed = [
                "primary", "secondary", "outline", "ghost", "danger", "success", "warning",
                "info", "link", "text",
            ];
            if !allowed.contains(&p.variant.as_str()) {
                report!(
                    Severity::Warning,
                    "props.unsupported_variant",
                    format!("{label}: unsupported Button variant `{}`", p.variant),
                );
            }
            if p.label.trim().is_empty()
                && p.icon.is_none()
                && p.accessibility_label.trim().is_empty()
            {
                report!(
                    Severity::Warning,
                    "button.empty_label",
                    format!("{label}: button has no label, icon or accessible label"),
                );
            }
        }
        NodeKind::IconButton => {
            let allowed = ["primary", "secondary", "outline", "ghost", "danger"];
            if !allowed.contains(&p.variant.as_str()) {
                report!(
                    Severity::Warning,
                    "props.unsupported_variant",
                    format!("{label}: unsupported IconButton variant `{}`", p.variant),
                );
            }
            if p.icon.is_none() {
                report!(
                    Severity::Warning,
                    "icon_button.missing_icon",
                    format!("{label}: IconButton has no icon"),
                );
            }
            if p.accessibility_label.trim().is_empty() {
                report!(
                    Severity::Warning,
                    "a11y.missing_label",
                    format!("{label}: IconButton needs an accessibility_label"),
                );
            }
        }
        NodeKind::Badge => {
            let allowed = ["primary", "secondary", "success", "warning", "danger", "info"];
            if !allowed.contains(&p.variant.as_str()) {
                report!(
                    Severity::Warning,
                    "props.unsupported_variant",
                    format!("{label}: unsupported Badge variant `{}`", p.variant),
                );
            }
            if p.label.trim().is_empty() {
                report!(
                    Severity::Warning,
                    "badge.empty_label",
                    format!("{label}: badge has no text"),
                );
            }
        }
        NodeKind::Alert => {
            let allowed = ["info", "success", "warning", "error"];
            if !allowed.contains(&p.variant.as_str()) {
                report!(
                    Severity::Warning,
                    "props.unsupported_variant",
                    format!("{label}: unsupported Alert variant `{}`", p.variant),
                );
            }
            if p.label.trim().is_empty() && p.title.trim().is_empty() {
                report!(
                    Severity::Warning,
                    "alert.empty",
                    format!("{label}: alert has no title or message"),
                );
            }
        }
        NodeKind::Notification => {
            let allowed = ["info", "success", "warning", "error"];
            if !allowed.contains(&p.variant.as_str()) {
                report!(
                    Severity::Warning,
                    "props.unsupported_variant",
                    format!("{label}: unsupported Notification variant `{}`", p.variant),
                );
            }
            if p.label.trim().is_empty() {
                report!(
                    Severity::Warning,
                    "notification.empty",
                    format!("{label}: notification has no message"),
                );
            }
        }
        NodeKind::Icon => {
            if p.icon.is_none() {
                report!(
                    Severity::Warning,
                    "icon.missing",
                    format!("{label}: no icon selected"),
                );
            } else if p.accessibility_label.trim().is_empty() {
                report!(
                    Severity::Info,
                    "a11y.icon_label",
                    format!(
                        "{label}: icon has no accessibility_label (decorative icons are skipped by screen readers)"
                    ),
                );
            }
        }
        NodeKind::Avatar => {
            if p.label.trim().is_empty() {
                report!(
                    Severity::Warning,
                    "a11y.missing_label",
                    format!("{label}: Avatar needs a name"),
                );
            }
        }
        NodeKind::Input
        | NodeKind::Textarea
        | NodeKind::Select
        | NodeKind::Slider
        | NodeKind::NumberInput
        | NodeKind::DatePicker => {
            let has_label = !p.label.trim().is_empty()
                || !p.accessibility_label.trim().is_empty()
                || !p.placeholder.trim().is_empty();
            if !has_label {
                report!(
                    Severity::Warning,
                    "a11y.missing_label",
                    format!(
                        "{label}: field needs a label, placeholder or accessibility_label for screen readers"
                    ),
                );
            }
        }
        NodeKind::Checkbox | NodeKind::Switch | NodeKind::RadioGroup
            if p.label.trim().is_empty() && p.accessibility_label.trim().is_empty() =>
        {
            report!(
                Severity::Warning,
                "a11y.missing_label",
                format!("{label}: control needs a label or accessibility_label"),
            );
        }
        NodeKind::Checkbox | NodeKind::Switch | NodeKind::RadioGroup => {}
        _ => {}
    }

    if matches!(
        node.kind,
        NodeKind::RadioGroup | NodeKind::Select | NodeKind::TabBar
    ) {
        if p.options.is_empty() {
            report!(
                Severity::Warning,
                "props.empty_options",
                format!("{label}: has no options"),
            );
        } else if p.selected_index >= p.options.len() {
            report!(
                Severity::Warning,
                "props.selected_index_out_of_range",
                format!(
                    "{label}: selected_index {} is out of range ({} options)",
                    p.selected_index,
                    p.options.len()
                ),
            );
        }
    }

    match node.kind {
        NodeKind::Slider => {
            if p.min >= p.max {
                report!(
                    Severity::Error,
                    "slider.range",
                    format!(
                        "{label}: min ({}) must be less than max ({})",
                        p.min, p.max
                    ),
                );
            }
            if !(0.0..=100.0).contains(&p.progress) {
                report!(
                    Severity::Warning,
                    "slider.value_range",
                    format!("{label}: value {} is outside 0..=100", p.progress),
                );
            }
            if p.step <= 0.0 {
                report!(
                    Severity::Warning,
                    "slider.step",
                    format!("{label}: step must be positive (got {})", p.step),
                );
            }
        }
        NodeKind::Progress => {
            if !(0.0..=100.0).contains(&p.progress) {
                report!(
                    Severity::Warning,
                    "progress.value_range",
                    format!("{label}: value {} is outside 0..=100", p.progress),
                );
            }
        }
        NodeKind::NumberInput => {
            if p.min > p.max {
                report!(
                    Severity::Error,
                    "number_input.range",
                    format!("{label}: min ({}) is greater than max ({})", p.min, p.max),
                );
            }
            if !p.value.trim().is_empty() && p.value.trim().parse::<f32>().is_err() {
                report!(
                    Severity::Warning,
                    "number_input.value",
                    format!("{label}: value `{}` is not a number", p.value),
                );
            }
            if p.step <= 0.0 {
                report!(
                    Severity::Warning,
                    "number_input.step",
                    format!("{label}: step must be positive (got {})", p.step),
                );
            }
        }
        NodeKind::DatePicker => {
            if !p.value.trim().is_empty() && !is_iso_date(p.value.trim()) {
                report!(
                    Severity::Warning,
                    "date_picker.value",
                    format!(
                        "{label}: value `{}` is not an ISO date (YYYY-MM-DD)",
                        p.value
                    ),
                );
            }
        }
        NodeKind::Table => {
            if p.label.trim().is_empty() {
                report!(
                    Severity::Warning,
                    "a11y.missing_label",
                    format!("{label}: Table should set a caption/label for screen readers"),
                );
            }
            if p.columns.is_empty() {
                report!(
                    Severity::Warning,
                    "table.no_columns",
                    format!("{label}: table has no columns"),
                );
            }
            for (row_index, row) in p.rows.iter().enumerate() {
                if !p.columns.is_empty() && row.len() != p.columns.len() {
                    report!(
                        Severity::Warning,
                        "table.row_width",
                        format!(
                            "{label}: row {} has {} cells but the table has {} columns",
                            row_index + 1,
                            row.len(),
                            p.columns.len()
                        ),
                    );
                }
            }
            if p.rows.is_empty() {
                report!(
                    Severity::Info,
                    "table.no_rows",
                    format!("{label}: table has no mock rows"),
                );
            }
        }
        NodeKind::List => {
            if p.items.is_empty() {
                report!(
                    Severity::Warning,
                    "list.empty",
                    format!("{label}: list has no items"),
                );
            }
            if !p.items.is_empty() && p.selected_index >= p.items.len() {
                report!(
                    Severity::Warning,
                    "props.selected_index_out_of_range",
                    format!("{label}: selected_index {} is out of range", p.selected_index),
                );
            }
        }
        NodeKind::Tree => {
            if p.tree.is_empty() {
                report!(
                    Severity::Warning,
                    "tree.empty",
                    format!("{label}: tree has no nodes"),
                );
            }
        }
        NodeKind::Accordion => {
            if p.sections.is_empty() {
                report!(
                    Severity::Warning,
                    "accordion.empty",
                    format!("{label}: accordion has no sections"),
                );
            }
        }
        NodeKind::Chart => {
            let allowed = ["bar", "line", "area"];
            if !allowed.contains(&p.chart_kind.as_str()) {
                report!(
                    Severity::Warning,
                    "props.unsupported_variant",
                    format!(
                        "{label}: unsupported chart kind `{}` (expected bar, line or area)",
                        p.chart_kind
                    ),
                );
            }
            if p.chart_values.is_empty() {
                report!(
                    Severity::Warning,
                    "chart.no_values",
                    format!("{label}: chart has no values"),
                );
            }
            if !p.chart_labels.is_empty() && p.chart_labels.len() != p.chart_values.len() {
                report!(
                    Severity::Warning,
                    "chart.label_mismatch",
                    format!(
                        "{label}: {} labels for {} values",
                        p.chart_labels.len(),
                        p.chart_values.len()
                    ),
                );
            }
            if p.chart_values.iter().any(|v| !v.is_finite()) {
                report!(
                    Severity::Error,
                    "chart.non_finite",
                    format!("{label}: chart values must be finite numbers"),
                );
            }
        }
        NodeKind::Dialog | NodeKind::Popover => {
            if p.title.trim().is_empty() {
                report!(
                    Severity::Warning,
                    "overlay.missing_title",
                    format!("{label}: has no title"),
                );
            }
            if p.trigger_label.trim().is_empty() {
                report!(
                    Severity::Warning,
                    "overlay.missing_trigger",
                    format!("{label}: has no trigger button label"),
                );
            }
        }
        NodeKind::EmptyState => {
            if p.title.trim().is_empty() {
                report!(
                    Severity::Warning,
                    "empty_state.missing_title",
                    format!("{label}: empty state has no title"),
                );
            }
        }
        NodeKind::Tooltip => {
            if p.label.trim().is_empty() {
                report!(
                    Severity::Warning,
                    "tooltip.empty",
                    format!("{label}: tooltip has no text"),
                );
            }
        }
        NodeKind::Heading | NodeKind::Label | NodeKind::Text => {
            if p.label.trim().is_empty() {
                report!(
                    Severity::Info,
                    "text.empty",
                    format!("{label}: text content is empty"),
                );
            }
            if node.kind == NodeKind::Heading && !(1..=4).contains(&p.heading_level) {
                report!(
                    Severity::Warning,
                    "heading.level",
                    format!(
                        "{label}: heading level {} is outside 1..=4",
                        p.heading_level
                    ),
                );
            }
        }
        NodeKind::ComponentRef => match p.target_id {
            None => report!(
                Severity::Error,
                "component_ref.missing_target",
                format!("{label}: ComponentRef has no target component"),
            ),
            Some(target_id) => {
                if target_id == doc.id {
                    report!(
                        Severity::Error,
                        "component_ref.self",
                        format!("{label}: ComponentRef cannot reference its own component"),
                    );
                } else if !components.iter().any(|c| c.id == target_id) {
                    report!(
                        Severity::Error,
                        "component_ref.dangling",
                        format!(
                            "{label}: ComponentRef target {target_id} does not exist in this project"
                        ),
                    );
                }
            }
        },
        _ => {}
    }
}

/// Validate every component in a project plus the tokens.
pub fn validate_project(components: &[ComponentDoc], tokens: &DesignTokens) -> Vec<ValidationIssue> {
    let mut issues = validate_tokens(tokens);
    for doc in components {
        issues.extend(validate_document(doc, tokens, components));
    }
    let mut seen_ids = BTreeSet::new();
    for doc in components {
        if !seen_ids.insert(doc.id) {
            issues.push(
                ValidationIssue::new(
                    Severity::Error,
                    "component.duplicate_id",
                    format!("Component `{}` has a duplicate component id", doc.name),
                )
                .in_component(&doc.name),
            );
        }
    }
    issues
}

fn is_iso_date(value: &str) -> bool {
    let mut parts = value.split('-');
    let (Some(year), Some(month), Some(day), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    let (Ok(y), Ok(m), Ok(d)) = (
        year.parse::<i32>(),
        month.parse::<u32>(),
        day.parse::<u32>(),
    ) else {
        return false;
    };
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if leap {
                29
            } else {
                28
            }
        }
        _ => return false,
    };
    (1..=days).contains(&d)
}

/// Returns the cycle of component ids when `doc` participates in one.
fn find_ref_cycle(doc: &ComponentDoc, components: &[ComponentDoc]) -> Option<Vec<Uuid>> {
    let mut stack = vec![(doc.id, vec![doc.id])];
    while let Some((current, path)) = stack.pop() {
        let Some(component) = components.iter().find(|c| c.id == current) else {
            continue;
        };
        let mut targets = Vec::new();
        component.root.walk(&mut |node, _| {
            if let (NodeKind::ComponentRef, Some(target)) = (node.kind, node.props.target_id) {
                targets.push(target);
            }
        });
        for target in targets {
            if target == doc.id {
                let mut cycle = path.clone();
                cycle.push(target);
                return Some(cycle);
            }
            if !path.contains(&target) && path.len() < 32 {
                let mut next = path.clone();
                next.push(target);
                stack.push((target, next));
            }
        }
    }
    None
}

/// Build an accessibility audit report for one component.
pub fn accessibility_audit(doc: &ComponentDoc) -> Vec<ValidationIssue> {
    let tokens = DesignTokens::default();
    validate_document(doc, &tokens, std::slice::from_ref(doc))
        .into_iter()
        .filter(|issue| issue.code.starts_with("a11y"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry;
    use crate::tokens::shadcn_slate;
    use uuid::Uuid;

    fn base_doc() -> ComponentDoc {
        let mut root = registry::default_node(NodeKind::VStack, "root");
        root.id = Uuid::from_u128(1);
        ComponentDoc::new("DemoScreen", root)
    }

    #[test]
    fn clean_document_has_no_errors() {
        let mut doc = base_doc();
        let mut card = registry::default_node(NodeKind::Card, "card");
        card.id = Uuid::from_u128(2);
        let mut button = registry::default_node(NodeKind::Button, "save");
        button.id = Uuid::from_u128(3);
        card.children.push(button);
        doc.root.children.push(card);
        let issues = validate_document(&doc, &shadcn_slate(), std::slice::from_ref(&doc));
        assert_eq!(error_count(&issues), 0, "{issues:#?}");
        assert_eq!(warning_count(&issues), 0, "{issues:#?}");
    }

    #[test]
    fn unknown_tokens_and_bad_layout_are_errors() {
        let mut doc = base_doc();
        let mut label = registry::default_node(NodeKind::Label, "title");
        label.id = Uuid::from_u128(5);
        label.style.background = Some("bg.missing".into());
        label.style.foreground = Some("#zzzzzz".into());
        label.layout.gap = "space.giant".into();
        label.layout.padding.left = "abc".into();
        doc.root.children.push(label);
        let issues = validate_document(&doc, &shadcn_slate(), std::slice::from_ref(&doc));
        let messages: Vec<_> = issues.iter().map(|i| i.message.clone()).collect();
        assert!(messages.iter().any(|m| m.contains("bg.missing")), "{messages:?}");
        assert!(messages.iter().any(|m| m.contains("#zzzzzz")), "{messages:?}");
        assert!(messages.iter().any(|m| m.contains("space.giant")), "{messages:?}");
        assert!(messages.iter().any(|m| m.contains("padding.left")), "{messages:?}");
        assert!(error_count(&issues) >= 4, "{issues:#?}");
    }

    #[test]
    fn accessibility_audit_checks_interactive_labels() {
        let mut doc = base_doc();
        let mut input = registry::default_node(NodeKind::Input, "email");
        input.id = Uuid::from_u128(20);
        input.props.label.clear();
        input.props.placeholder.clear();
        input.props.accessibility_label.clear();
        let mut icon_button = registry::default_node(NodeKind::IconButton, "delete");
        icon_button.id = Uuid::from_u128(21);
        icon_button.props.accessibility_label.clear();
        let mut table = registry::default_node(NodeKind::Table, "members");
        table.id = Uuid::from_u128(22);
        table.props.label.clear();
        doc.root.children.extend([input, icon_button, table]);
        let issues = accessibility_audit(&doc);
        assert_eq!(issues.len(), 3, "{issues:#?}");
        assert!(issues.iter().all(|i| i.code == "a11y.missing_label"));
        assert!(issues.iter().all(|i| i.node_id.is_some()));
    }

    #[test]
    fn table_and_slider_rules_are_reported() {
        let mut doc = base_doc();
        let mut table = registry::default_node(NodeKind::Table, "table");
        table.id = Uuid::from_u128(30);
        table.props.rows.push(vec!["Only one cell".into()]);
        let mut slider = registry::default_node(NodeKind::Slider, "slider");
        slider.id = Uuid::from_u128(31);
        slider.props.min = 90.0;
        slider.props.max = 10.0;
        doc.root.children.extend([table, slider]);
        let issues = validate_document(&doc, &shadcn_slate(), std::slice::from_ref(&doc));
        assert!(issues.iter().any(|i| i.code == "table.row_width"));
        assert!(issues
            .iter()
            .any(|i| i.code == "slider.range" && i.severity == Severity::Error));
    }

    #[test]
    fn unused_props_on_a_kind_are_flagged() {
        let mut doc = base_doc();
        let mut button = registry::default_node(NodeKind::Button, "button");
        button.id = Uuid::from_u128(33);
        button.props.columns = vec!["A".into(), "B".into()];
        doc.root.children.push(button);
        let issues = validate_document(&doc, &shadcn_slate(), std::slice::from_ref(&doc));
        assert!(issues.iter().any(|i| i.code == "props.unused_prop"));
    }

    #[test]
    fn component_ref_must_resolve_and_must_not_form_cycles() {
        let mut a = base_doc();
        let mut ref_node = registry::default_node(NodeKind::ComponentRef, "badge_ref");
        ref_node.id = Uuid::from_u128(41);
        ref_node.props.target_id = Some(Uuid::from_u128(999));
        a.root.children.push(ref_node);
        let mut b = ComponentDoc::new("Other", registry::default_node(NodeKind::VStack, "root"));
        b.id = Uuid::from_u128(100);
        b.root.id = Uuid::from_u128(101);
        let issues = validate_document(&a, &shadcn_slate(), &[a.clone(), b.clone()]);
        assert!(issues.iter().any(|i| i.code == "component_ref.dangling"));

        // Cycle a -> b -> a
        let mut a2 = base_doc();
        a2.id = Uuid::from_u128(200);
        a2.root.id = Uuid::from_u128(201);
        let mut ref_b = registry::default_node(NodeKind::ComponentRef, "to_b");
        ref_b.id = Uuid::from_u128(202);
        ref_b.props.target_id = Some(Uuid::from_u128(300));
        a2.root.children.push(ref_b);

        let mut b2 = ComponentDoc::new("B", registry::default_node(NodeKind::VStack, "root"));
        b2.id = Uuid::from_u128(300);
        b2.root.id = Uuid::from_u128(301);
        let mut ref_a = registry::default_node(NodeKind::ComponentRef, "to_a");
        ref_a.id = Uuid::from_u128(302);
        ref_a.props.target_id = Some(Uuid::from_u128(200));
        b2.root.children.push(ref_a);

        let issues = validate_document(&a2, &shadcn_slate(), &[a2.clone(), b2.clone()]);
        assert!(
            issues.iter().any(|i| i.code == "component_ref.cycle"),
            "{issues:#?}"
        );
    }

    #[test]
    fn token_audit_flags_contrast_and_bad_values() {
        let mut tokens = shadcn_slate();
        tokens.light.fg_primary = "#cccccc".into();
        tokens.dark.bg_canvas = "nope".into();
        tokens.spacing.insert("bad".into(), -4.0);
        let issues = validate_tokens(&tokens);
        assert!(issues.iter().any(|i| i.code == "tokens.invalid_color"));
        assert!(issues.iter().any(|i| i.code == "tokens.low_contrast"));
        assert!(issues.iter().any(|i| i.code == "tokens.negative_spacing"));
    }

    #[test]
    fn iso_date_validation() {
        assert!(is_iso_date("2026-01-15"));
        assert!(is_iso_date("2024-02-29"));
        assert!(!is_iso_date("2025-02-29"));
        assert!(!is_iso_date("2026-13-01"));
        assert!(!is_iso_date("tomorrow"));
    }

    #[test]
    fn project_validation_combines_everything() {
        let doc = base_doc();
        let issues = validate_project(std::slice::from_ref(&doc), &shadcn_slate());
        assert!(!issues.iter().any(|i| i.severity == Severity::Error));
    }
}
