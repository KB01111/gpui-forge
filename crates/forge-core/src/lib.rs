//! `forge-core` — headless domain logic for GPUI Forge: component IR, design
//! tokens, the invertible patch engine, undo/redo history, the data-driven
//! component registry, schema validation and project folder I/O.

pub mod icons;
pub mod markdown;
pub mod model;
pub mod patch;
pub mod project;
pub mod registry;
pub mod templates;
pub mod tokens;
pub mod util;
pub mod validate;

pub use icons::{icon_name_or_default, is_known_icon, COMMON_ICONS, ICON_NAMES};
pub use markdown::{markdown_lines, strip_inline_markdown, MarkdownKind, MarkdownLine};
pub use model::*;
pub use patch::{
    apply_and_record, apply_ops, validate_ops, History, PatchError, PatchOp, Transaction,
};
pub use project::{
    component_file_for_name, read_json, write_json_atomic, ComponentEntry, Project, ProjectManifest,
    RecentProjects, ViewportSize, APP_NAME, COMPONENTS_DIR, FORGE_DIR, GENERATED_DIR, HISTORY_DIR,
    MANIFEST_FILE, SANDBOX_DIR, TOKENS_FILE,
};
pub use registry::{
    all_specs, default_node, spec, ComponentSpec, FieldControl, FieldDef, RegistryCategory,
};
pub use templates::{build_template, default_project, reusable_badge_component, TemplateInfo, TemplateProject, TEMPLATES};
pub use tokens::{
    preset_description, preset_label, Color, DesignTokens, SemanticColors, ThemeMode, TokenError,
    TypographyScale, PRESET_IDS,
};
pub use util::{det_uuid, is_rust_keyword, is_valid_rust_ident, rust_ident, rust_string_literal, rust_struct_name, to_pascal_case, to_snake_case, valid_var_name};
pub use validate::{
    accessibility_audit, error_count, validate_document, validate_project, validate_tokens,
    warning_count, Severity, ValidationIssue,
};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
