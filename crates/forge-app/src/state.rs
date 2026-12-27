//! Application state and non-visual operations for GPUI Forge.

use crate::sandbox::SandboxState;
use crate::settings::{mcp_config_json, starter_project_dir, AppSettings};
use crate::theme::{apply_tokens_to_theme, StudioTheme};
use forge_ai::{
    build_provider, generate_component, load_api_key, refine_component, AiConfig, AiError,
    CreatePromptInput, RefinePromptInput,
};
use forge_codegen::{
    generate_component as codegen_component, generate_generated_files, generate_theme, unified_diff,
    write_generated_files,
};
use forge_core::patch::{apply_and_record, History, PatchOp};
use forge_core::project::{Project, GENERATED_DIR};
use forge_core::registry::{default_node, spec};
use forge_core::templates::{build_template, default_project, TemplateProject};
use forge_core::validate::{error_count, validate_project, warning_count, ValidationIssue};
use forge_core::{ComponentDoc, DesignTokens, Dimension, Edges4, Node, NodeKind, ThemeMode, UiState};
use gpui_kit::component::calendar::Date;
use gpui_kit::component::date_picker::DatePickerState;
use gpui_kit::component::input::{EditorState, InputEvent, InputState, TextareaState};
use gpui_kit::component::select::{SearchableVec, SelectState};
use gpui_kit::component::slider::SliderState;
use gpui_kit::component::IndexPath;
use gpui_kit::assets::IconName;
use gpui_kit::*;
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PreviewMode {
    Design,
    Interactive,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LeftTab {
    Components,
    Layers,
    Tokens,
    Insert,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BottomTab {
    Ai,
    Code,
    Problems,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CodeTab {
    Rust,
    Json,
    Theme,
    Diff,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ViewportPreset {
    Auto,
    Desktop,
    Compact,
    Panel,
    Modal,
    Custom,
}

impl ViewportPreset {
    pub const ALL: [ViewportPreset; 6] = [
        ViewportPreset::Auto,
        ViewportPreset::Desktop,
        ViewportPreset::Compact,
        ViewportPreset::Panel,
        ViewportPreset::Modal,
        ViewportPreset::Custom,
    ];

    #[allow(dead_code)]
    pub fn label(&self) -> &'static str {
        match self {
            ViewportPreset::Auto => "Auto",
            ViewportPreset::Desktop => "Desktop 1440×900",
            ViewportPreset::Compact => "Compact 1024×720",
            ViewportPreset::Panel => "Panel 420×680",
            ViewportPreset::Modal => "Modal 520×400",
            ViewportPreset::Custom => "Custom",
        }
    }

    pub fn short_label(&self) -> &'static str {
        match self {
            ViewportPreset::Auto => "Auto",
            ViewportPreset::Desktop => "1440×900",
            ViewportPreset::Compact => "1024×720",
            ViewportPreset::Panel => "420×680",
            ViewportPreset::Modal => "520×400",
            ViewportPreset::Custom => "Custom",
        }
    }

    /// Fixed logical size, or `None` for Auto.
    pub fn fixed_size(&self) -> Option<(f32, f32)> {
        match self {
            ViewportPreset::Auto => None,
            ViewportPreset::Desktop => Some((1440.0, 900.0)),
            ViewportPreset::Compact => Some((1024.0, 720.0)),
            ViewportPreset::Panel => Some((420.0, 680.0)),
            ViewportPreset::Modal => Some((520.0, 400.0)),
            ViewportPreset::Custom => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

#[derive(Clone)]
pub struct Toast {
    pub id: u64,
    pub kind: ToastKind,
    pub message: String,
    pub created: Instant,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AiKind {
    Create,
    Refine,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AiScope {
    Whole,
    Selection,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AiLogTone {
    Normal,
    Error,
    Success,
    Info,
}

#[derive(Clone)]
pub struct AiLogEntry {
    pub user: bool,
    pub text: String,
    pub tone: AiLogTone,
}

#[derive(Clone)]
pub struct AiPending {
    pub component_id: Uuid,
    pub kind: AiKind,
    pub summary: String,
    #[allow(dead_code)]
    pub raw: String,
    pub attempts: u32,
    #[allow(dead_code)]
    pub scope: Option<Uuid>,
}

pub struct AiInFlight {
    #[allow(dead_code)]
    pub kind: AiKind,
    pub component_id: Uuid,
    pub base_code: String,
    #[allow(dead_code)]
    pub instruction: String,
    pub scope: Option<Uuid>,
    pub status: String,
}

#[derive(Clone)]
pub struct AiFailure {
    pub message: String,
    pub raw: Option<String>,
}

#[allow(clippy::large_enum_variant)]
pub enum AiResultPayload {
    Created(ComponentDoc),
    Refined(Vec<PatchOp>),
}

pub struct AiCompletion {
    pub summary: String,
    pub raw: String,
    pub attempts: u32,
    pub result: AiResultPayload,
}

#[allow(clippy::large_enum_variant)]
pub enum AiEvent {
    Delta(String),
    Finished(Result<AiCompletion, AiError>),
}

pub struct AiState {
    pub log: Vec<AiLogEntry>,
    pub streaming: bool,
    pub stream_text: String,
    pub kind: AiKind,
    pub scope: AiScope,
    pub in_flight: Option<AiInFlight>,
    pub failure: Option<AiFailure>,
    pub pending: Option<AiPending>,
    pub last_diff: String,
    pub rx: Option<Receiver<AiEvent>>,
    pub last_summary: String,
}

impl Default for AiState {
    fn default() -> Self {
        Self {
            log: Vec::new(),
            streaming: false,
            stream_text: String::new(),
            kind: AiKind::Refine,
            scope: AiScope::Whole,
            in_flight: None,
            failure: None,
            pending: None,
            last_diff: String::new(),
            rx: None,
            last_summary: String::new(),
        }
    }
}

#[derive(Clone)]
pub struct TextField {
    pub entity: Entity<InputState>,
    pub last_value: String,
}

#[derive(Clone)]
pub struct MultilineField {
    pub entity: Entity<TextareaState>,
    pub last_value: String,
}

#[derive(Clone)]
pub enum InteractiveWidget {
    Input(Entity<InputState>),
    Textarea(Entity<TextareaState>),
    Slider(Entity<SliderState>),
    Select(Entity<SelectState<SearchableVec<String>>>),
    DatePicker(Entity<DatePickerState>),
}

#[derive(Clone, Default)]
pub struct InteractiveState {
    pub checked: Option<bool>,
    pub selected_index: Option<usize>,
    pub list_selected: Option<usize>,
    pub radio_selected: Option<usize>,
    #[allow(dead_code)]
    pub open: Option<bool>,
    pub table_selected: BTreeSet<usize>,
    pub table_sort: Option<(usize, bool)>,
}

#[derive(Clone, Copy)]
pub enum ColorTarget {
    StyleBackground(Uuid),
    StyleForeground(Uuid),
    StyleBorder(Uuid),
    OverrideBackground(Uuid, UiState),
    OverrideForeground(Uuid, UiState),
    OverrideBorder(Uuid, UiState),
}

pub struct TokenPickerState {
    pub target: ColorTarget,
    pub raw_input: Entity<InputState>,
    pub raw: String,
    pub _subscription: Subscription,
}

#[derive(Clone, Copy)]
pub enum IconTarget {
    NodeProp(Uuid),
    Override(Uuid, UiState),
}

pub struct IconPickerState {
    pub target: IconTarget,
    pub search: Entity<InputState>,
    pub filter: String,
    pub _subscription: Subscription,
}

pub struct CommandPaletteState {
    pub input: Entity<InputState>,
    pub query: String,
    pub selected: usize,
    pub _subscription: Subscription,
}

pub struct InlineEditState {
    pub node_id: Uuid,
    pub prop: &'static str,
    pub input: Entity<InputState>,
    pub _subscription: Subscription,
}

/// Palette drag payload.
#[derive(Clone, Copy, Debug)]
pub struct InsertDrag {
    pub kind: NodeKind,
}

/// Layers tree drag payload.
#[derive(Clone, Copy, Debug)]
pub struct LayerDrag {
    pub node_id: Uuid,
}

/// Lightweight drag ghost rendered while dragging a palette item or layer.
pub struct DragGhost {
    pub label: String,
}

impl Render for DragGhost {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(10.0))
            .py(px(6.0))
            .rounded(px(6.0))
            .bg(rgba(0x2563ebee))
            .text_color(rgb(0xffffffff))
            .text_size(px(12.0))
            .font_weight(FontWeight(600.0))
            .shadow_md()
            .child(self.label.clone())
    }
}

pub struct ForgeApp {
    pub project: Project,
    pub settings: AppSettings,
    pub key_store: Box<dyn forge_ai::KeyStore>,
    pub theme_mode: ThemeMode,
    pub active_component: usize,
    pub selected: Option<Uuid>,
    pub hovered: Option<Uuid>,
    pub mode: PreviewMode,
    pub preview_state: UiState,
    pub show_state_matrix: bool,
    pub viewport: ViewportPreset,
    pub custom_size: (f32, f32),
    pub zoom: f32,
    pub pan: Point<Pixels>,
    pub panning: Option<(Point<Pixels>, Point<Pixels>)>,
    pub left_tab: LeftTab,
    pub left_collapsed: bool,
    pub right_collapsed: bool,
    pub bottom_collapsed: bool,
    pub bottom_tab: BottomTab,
    pub code_tab: CodeTab,
    pub layers_filter: Entity<InputState>,
    pub layers_filter_text: String,
    pub collapsed_sections: HashSet<&'static str>,
    pub padding_linked: bool,
    pub margin_linked: bool,
    pub histories: HashMap<Uuid, History>,
    pub problems: Vec<ValidationIssue>,
    pub toasts: Vec<Toast>,
    pub next_toast_id: u64,
    pub ai_prompt: Entity<InputState>,
    pub ai: AiState,
    pub sandbox: SandboxState,
    pub inspector_inputs: HashMap<String, TextField>,
    pub inspector_multiline: HashMap<String, MultilineField>,
    pub override_edit_state: UiState,
    pub token_picker: Option<TokenPickerState>,
    pub icon_picker: Option<IconPickerState>,
    pub command_palette: Option<CommandPaletteState>,
    pub inline_edit: Option<InlineEditState>,
    pub settings_open: bool,
    pub api_key_input: Entity<InputState>,
    pub api_key_status: String,
    pub key_present: bool,
    pub interactive_states: HashMap<Uuid, InteractiveState>,
    pub interactive_widgets: HashMap<Uuid, InteractiveWidget>,
    pub interactive_dialog: Option<Uuid>,
    pub editor_rust: Entity<EditorState>,
    pub editor_json: Entity<EditorState>,
    pub editor_diff: Entity<EditorState>,
    pub synced_code: HashMap<&'static str, String>,
    pub watcher: Option<RecommendedWatcher>,
    pub watcher_rx: Receiver<notify::Result<notify::Event>>,
    pub watcher_dirty_at: Option<Instant>,
    pub focus_handle: FocusHandle,
    pub subscriptions: Vec<Subscription>,
    pub recent_menu_open: bool,
    pub drag_hover_node: Option<Uuid>,
    pub canvas_hover_tag: Option<(String, String)>,
}

const MAX_AI_LOG: usize = 80;
const MAX_TOASTS: usize = 6;

static ICON_INDEX: OnceLock<HashMap<String, IconName>> = OnceLock::new();

pub fn icon_by_name(name: &str) -> Option<IconName> {
    let map = ICON_INDEX.get_or_init(|| {
        let mut map = HashMap::new();
        for icon in IconName::ALL.iter() {
            map.insert(format!("{icon:?}"), *icon);
        }
        map
    });
    map.get(name).cloned()
}

pub fn icon_or_default(name: Option<&str>) -> IconName {
    name.and_then(icon_by_name).unwrap_or(IconName::Square)
}

/// Sorted list of every valid icon name (PascalCase variant name) in the bundle.
pub fn all_icon_names() -> Vec<String> {
    let _ = icon_by_name("Square");
    ICON_INDEX
        .get()
        .map(|map| {
            let mut names: Vec<String> = map.keys().cloned().collect();
            names.sort();
            names
        })
        .unwrap_or_default()
}

pub const COMMON_ICONS: &[&str] = &[
    "Search", "Plus", "Check", "X", "Settings", "User", "Mail", "Lock", "Trash", "Copy",
    "Download", "Upload", "Bell", "Info", "CircleCheck", "TriangleAlert", "Calendar", "Clock",
    "Folder", "FileCode", "Table", "List", "ChartColumn", "Sparkles", "RefreshCw", "ArrowRight",
    "ChevronDown", "ChevronRight", "Eye", "Star", "House", "SlidersHorizontal", "LayoutGrid",
    "PanelLeft", "Menu", "Sun", "Moon", "Globe", "Shield", "Package", "Link", "Funnel",
    "UserPlus", "Save", "Play", "Rocket", "Timer", "Command", "ClipboardCheck", "Inbox", "Square",
    "Minus", "Type", "Hash", "Badge", "Component", "SquareCheck", "SquarePen", "CircleUser",
    "CircleAlert", "CircleX", "ArrowLeft", "ArrowUp", "ArrowDown", "ExternalLink", "Ellipsis",
];

pub fn key_id(key: &str) -> usize {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hasher);
    hasher.finish() as usize
}

pub fn short_node_hash(id: Uuid) -> usize {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    id.as_u128().hash(&mut hasher);
    hasher.finish() as usize
}

fn parse_iso_date(value: &str) -> Option<(i16, i8, i8)> {
    let mut parts = value.trim().split('-');
    let year: i16 = parts.next()?.parse().ok()?;
    let month: i8 = parts.next()?.parse().ok()?;
    let day: i8 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some((year, month, day))
}

impl ForgeApp {
    pub fn new(initial_project: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = AppSettings::load();
        let key_store: Box<dyn forge_ai::KeyStore> = Box::new(forge_ai::KeyringStore::new());
        let (project, boot_error) = Self::load_or_create_project(initial_project, &settings);
        let theme_mode = settings.theme_mode;
        let ai_prompt = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Describe a new component or ask to refine the current design…")
        });
        let layers_filter = cx.new(|cx| InputState::new(window, cx).placeholder("Filter layers…"));
        let api_key_input = cx.new(|cx| InputState::new(window, cx).placeholder("Paste API key…"));
        let editor_rust = cx.new(|cx| EditorState::new(window, cx).language("rust"));
        let editor_json = cx.new(|cx| EditorState::new(window, cx).language("json"));
        let editor_diff = cx.new(|cx| EditorState::new(window, cx));
        let (watcher_tx, watcher_rx) = std::sync::mpsc::channel();
        let sandbox = SandboxState::new();

        let mut app = Self {
            project,
            settings,
            key_store,
            theme_mode,
            active_component: 0,
            selected: None,
            hovered: None,
            mode: PreviewMode::Design,
            preview_state: UiState::Default,
            show_state_matrix: false,
            viewport: ViewportPreset::Auto,
            custom_size: (960.0, 640.0),
            zoom: 1.0,
            pan: point(px(0.0), px(0.0)),
            panning: None,
            left_tab: LeftTab::Layers,
            left_collapsed: false,
            right_collapsed: false,
            bottom_collapsed: false,
            bottom_tab: BottomTab::Ai,
            code_tab: CodeTab::Rust,
            layers_filter,
            layers_filter_text: String::new(),
            collapsed_sections: {
                let mut set = HashSet::new();
                set.insert("layout_extra");
                set.insert("state_overrides");
                set.insert("state_bindings");
                set
            },
            padding_linked: true,
            margin_linked: true,
            histories: HashMap::new(),
            problems: Vec::new(),
            toasts: Vec::new(),
            next_toast_id: 1,
            ai_prompt,
            ai: AiState::default(),
            sandbox,
            inspector_inputs: HashMap::new(),
            inspector_multiline: HashMap::new(),
            override_edit_state: UiState::Hover,
            token_picker: None,
            icon_picker: None,
            command_palette: None,
            inline_edit: None,
            settings_open: false,
            api_key_input,
            api_key_status: String::new(),
            key_present: false,
            interactive_states: HashMap::new(),
            interactive_widgets: HashMap::new(),
            interactive_dialog: None,
            editor_rust,
            editor_json,
            editor_diff,
            synced_code: HashMap::new(),
            watcher: None,
            watcher_rx,
            watcher_dirty_at: None,
            focus_handle: cx.focus_handle(),
            subscriptions: Vec::new(),
            recent_menu_open: false,
            drag_hover_node: None,
            canvas_hover_tag: None,
        };
        app.show_state_matrix = app.settings.show_state_matrix;
        if let Some(doc) = app.project.components.get(app.active_component) {
            app.selected = Some(doc.root.id);
        }
        if let Some(error) = boot_error {
            app.toast_error(error, cx);
        }

        // Apply project tokens to the global gpui-kit theme.
        apply_tokens_to_theme(&app.project.tokens, app.theme_mode, cx);
        app.revalidate();

        // Subscriptions for persistent inputs.
        let app_entity = cx.entity().downgrade();
        let sub_layers = cx.subscribe_in(&app.layers_filter, window, move |this, entity, event: &InputEvent, _window, _cx| {
            if matches!(event, InputEvent::Change) {
                let value = entity.read(_cx).value().to_string();
                if this.layers_filter_text != value {
                    this.layers_filter_text = value;
                    _cx.notify();
                }
            }
            let _ = &app_entity;
        });
        app.subscriptions.push(sub_layers);

        let sub_ai = cx.subscribe_in(&app.ai_prompt, window, move |this, _entity, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.submit_ai_prompt(window, cx);
            }
        });
        app.subscriptions.push(sub_ai);

        // Keybindings (workspace-wide, context-scoped).
        app.bind_shortcuts(cx);

        // Apply gpui theme once the view is created.
        apply_tokens_to_theme(&app.project.tokens, app.theme_mode, cx);

        // Watcher
        let root = app.project.root.clone();
        app.install_watcher(&root, watcher_tx);

        // Background polling task (file watcher + sandbox + AI stream).
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(70)).await;
                if this
                    .update(cx, |app, cx| {
                        app.poll_background(cx);
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();

        app.focus_handle.focus(window, cx);
        app
    }

    fn load_or_create_project(initial: Option<PathBuf>, settings: &AppSettings) -> (Project, Option<String>) {
        let candidate = initial
            .or_else(|| settings.last_project.clone())
            .unwrap_or_else(starter_project_dir);
        match Project::open(&candidate) {
            Ok(project) => (project, None),
            Err(open_err) => {
                let looks_missing = !candidate.join(forge_core::project::MANIFEST_FILE).exists();
                if looks_missing {
                    let template = default_project();
                    match Project::create(
                        &candidate,
                        &template.name,
                        &template.description,
                        template.tokens.clone(),
                        template.viewport,
                        template.components.clone(),
                    ) {
                        Ok(project) => (project, None),
                        Err(create_err) => {
                            let fallback_dir = std::env::temp_dir().join("gpui-forge-project");
                            let template = default_project();
                            let project = match Project::create(
                                &fallback_dir,
                                &template.name,
                                &template.description,
                                template.tokens.clone(),
                                template.viewport,
                                template.components.clone(),
                            ) {
                                Ok(project) => project,
                                Err(_) => {
                                    // In-memory only fallback.
                                    let mut project = Project {
                                        root: fallback_dir,
                                        manifest: Default::default(),
                                        tokens: template.tokens.clone(),
                                        components: template.components.clone(),
                                    };
                                    project.manifest.name = template.name.clone();
                                    project.manifest.description = template.description.clone();
                                    project.manifest.tokens_file = forge_core::project::TOKENS_FILE.to_string();
                                    project
                                }
                            };
                            (
                                project,
                                Some(format!(
                                    "Could not open `{}` ({open_err:#}); created a starter project instead ({create_err:#}).",
                                    candidate.display()
                                )),
                            )
                        }
                    }
                } else {
                    let fallback_dir = std::env::temp_dir().join("gpui-forge-recovered");
                    let template = default_project();
                    match Project::create(
                        &fallback_dir,
                        &template.name,
                        &template.description,
                        template.tokens.clone(),
                        template.viewport,
                        template.components.clone(),
                    ) {
                        Ok(project) => (
                            project,
                            Some(format!(
                                "Could not read project at `{}` ({open_err:#}). Opened a fresh starter project.",
                                candidate.display()
                            )),
                        ),
                        Err(_) => {
                            let mut project = Project {
                                root: fallback_dir,
                                manifest: Default::default(),
                                tokens: template.tokens.clone(),
                                components: template.components.clone(),
                            };
                            project.manifest.name = template.name.clone();
                            (
                                project,
                                Some(format!(
                                    "Could not read project at `{}` ({open_err:#}). Using an in-memory starter project.",
                                    candidate.display()
                                )),
                            )
                        }
                    }
                }
            }
        }
    }

    fn install_watcher(&mut self, root: &Path, tx: Sender<notify::Result<notify::Event>>) {
        let watcher = notify::recommended_watcher(move |event| {
            let _ = tx.send(event);
        });
        match watcher {
            Ok(mut watcher) => {
                if let Err(err) = watcher.watch(root, RecursiveMode::Recursive) {
                    tracing::warn!("could not watch {}: {err}", root.display());
                    self.watcher = None;
                } else {
                    self.watcher = Some(watcher);
                }
            }
            Err(err) => {
                tracing::warn!("could not create file watcher: {err}");
                self.watcher = None;
            }
        }
    }

    pub fn active_doc(&self) -> &ComponentDoc {
        let index = self.active_index();
        &self.project.components[index]
    }

    pub fn active_index(&self) -> usize {
        if self.project.components.is_empty() {
            0
        } else {
            self.active_component.min(self.project.components.len() - 1)
        }
    }

    #[allow(dead_code)]
    pub fn active_doc_mut(&mut self) -> &mut ComponentDoc {
        let index = self.active_index();
        &mut self.project.components[index]
    }

    pub fn selected_node(&self) -> Option<&Node> {
        let id = self.selected?;
        self.project
            .components
            .get(self.active_index())
            .and_then(|doc| doc.find_node(id))
    }

    pub fn theme(&self) -> StudioTheme {
        StudioTheme::from_tokens(&self.project.tokens, self.theme_mode)
    }

    pub fn generated_rust(&self) -> String {
        codegen_component(self.active_doc(), &self.project.tokens, &self.project.components)
    }

    pub fn generated_theme(&self) -> String {
        generate_theme(&self.project.tokens)
    }

    pub fn generated_json(&self) -> String {
        serde_json::to_string_pretty(self.active_doc()).unwrap_or_default()
    }

    pub fn push_ai_log(&mut self, user: bool, text: impl Into<String>, tone: AiLogTone) {
        self.ai.log.push(AiLogEntry {
            user,
            text: text.into(),
            tone,
        });
        if self.ai.log.len() > MAX_AI_LOG {
            let overflow = self.ai.log.len() - MAX_AI_LOG;
            self.ai.log.drain(0..overflow);
        }
    }

    pub fn toast(&mut self, kind: ToastKind, message: impl Into<String>, cx: &mut Context<Self>) {
        let toast = Toast {
            id: self.next_toast_id,
            kind,
            message: message.into(),
            created: Instant::now(),
        };
        self.next_toast_id += 1;
        self.toasts.push(toast);
        if self.toasts.len() > MAX_TOASTS {
            let overflow = self.toasts.len() - MAX_TOASTS;
            self.toasts.drain(0..overflow);
        }
        cx.notify();
    }

    pub fn toast_info(&mut self, message: impl Into<String>, cx: &mut Context<Self>) {
        self.toast(ToastKind::Info, message, cx);
    }

    pub fn toast_success(&mut self, message: impl Into<String>, cx: &mut Context<Self>) {
        self.toast(ToastKind::Success, message, cx);
    }

    pub fn toast_error(&mut self, message: impl Into<String>, cx: &mut Context<Self>) {
        let message = message.into();
        self.push_ai_log(false, message.clone(), AiLogTone::Error);
        self.toast(ToastKind::Error, message, cx);
    }

    pub fn revalidate(&mut self) {
        self.problems = validate_project(&self.project.components, &self.project.tokens);
    }

    pub fn problem_counts(&self) -> (usize, usize) {
        (error_count(&self.problems), warning_count(&self.problems))
    }

    fn normalize_selection(&mut self) {
        let (interactive_missing, selection_missing, component_missing) = {
            let doc = self.active_doc();
            (
                self.interactive_dialog
                    .is_some_and(|id| doc.find_node(id).is_none()),
                self.selected.is_some_and(|id| doc.find_node(id).is_none()),
                self.active_component >= self.project.components.len(),
            )
        };
        if interactive_missing {
            self.interactive_dialog = None;
        }
        if selection_missing {
            self.selected = None;
        }
        if component_missing {
            self.active_component = self.active_index();
        }
    }

    fn after_document_change(&mut self, cx: &mut Context<Self>) {
        self.normalize_selection();
        self.revalidate();
        cx.notify();
    }

    /// Apply a transaction to a component by index with undo support.
    pub fn apply_ops_in_component(
        &mut self,
        index: usize,
        ops: Vec<PatchOp>,
        summary: Option<String>,
        cx: &mut Context<Self>,
    ) -> Result<(), forge_core::patch::PatchError> {
        if index >= self.project.components.len() {
            return Ok(());
        }
        let old_tokens = self.project.tokens.clone();
        let doc_id = self.project.components[index].id;
        let history = self.histories.entry(doc_id).or_default();
        let result = apply_and_record(
            &mut self.project.components[index],
            &mut self.project.tokens,
            history,
            ops,
            summary,
        );
        match result {
            Ok(_) => {
                if self.project.tokens != old_tokens {
                    apply_tokens_to_theme(&self.project.tokens, self.theme_mode, cx);
                }
                self.after_document_change(cx);
                Ok(())
            }
            Err(err) => Err(err),
        }
    }

    /// Apply ops to the active component; rejected patches surface as a toast.
    pub fn edit_active(&mut self, ops: Vec<PatchOp>, summary: &str, cx: &mut Context<Self>) {
        let index = self.active_index();
        if let Err(err) = self.apply_ops_in_component(index, ops, Some(summary.to_string()), cx) {
            self.toast_error(format!("Edit rejected: {err}"), cx);
        }
    }

    /// Apply ops quietly: invalid intermediate values (e.g. half-typed numbers)
    /// are ignored without disturbing the user.
    pub fn edit_active_soft(&mut self, ops: Vec<PatchOp>, summary: &str, cx: &mut Context<Self>) {
        let index = self.active_index();
        if let Err(err) = self.apply_ops_in_component(index, ops, Some(summary.to_string()), cx) {
            tracing::debug!("soft edit skipped: {err}");
        }
    }

    pub fn edit_node_prop(&mut self, node_id: Uuid, key: &str, value: serde_json::Value, cx: &mut Context<Self>, quiet: bool) {
        let op = PatchOp::UpdateProps {
            node_id,
            props: serde_json::json!({ key: value }),
        };
        if quiet {
            self.edit_active_soft(vec![op], "Update props", cx);
        } else {
            self.edit_active(vec![op], "Update props", cx);
        }
    }

    pub fn undo(&mut self, cx: &mut Context<Self>) {
        let index = self.active_index();
        let doc_id = self.project.components[index].id;
        let old_tokens = self.project.tokens.clone();
        let history = self.histories.entry(doc_id).or_default();
        match history.undo(&mut self.project.components[index], &mut self.project.tokens) {
            Ok(Some(tx)) => {
                if self.project.tokens != old_tokens {
                    apply_tokens_to_theme(&self.project.tokens, self.theme_mode, cx);
                }
                self.after_document_change(cx);
                if let Some(summary) = tx.summary {
                    self.toast_info(format!("Undid: {summary}"), cx);
                }
            }
            Ok(None) => self.toast_info("Nothing to undo", cx),
            Err(err) => self.toast_error(format!("Undo failed: {err}"), cx),
        }
    }

    pub fn redo(&mut self, cx: &mut Context<Self>) {
        let index = self.active_index();
        let doc_id = self.project.components[index].id;
        let old_tokens = self.project.tokens.clone();
        let history = self.histories.entry(doc_id).or_default();
        match history.redo(&mut self.project.components[index], &mut self.project.tokens) {
            Ok(Some(tx)) => {
                if self.project.tokens != old_tokens {
                    apply_tokens_to_theme(&self.project.tokens, self.theme_mode, cx);
                }
                self.after_document_change(cx);
                if let Some(summary) = tx.summary {
                    self.toast_info(format!("Redid: {summary}"), cx);
                }
            }
            Ok(None) => self.toast_info("Nothing to redo", cx),
            Err(err) => self.toast_error(format!("Redo failed: {err}"), cx),
        }
    }

    pub fn can_undo(&self) -> bool {
        let doc_id = self.project.components.get(self.active_index()).map(|d| d.id);
        doc_id
            .and_then(|id| self.histories.get(&id))
            .map(|h| h.can_undo())
            .unwrap_or(false)
    }

    pub fn can_redo(&self) -> bool {
        let doc_id = self.project.components.get(self.active_index()).map(|d| d.id);
        doc_id
            .and_then(|id| self.histories.get(&id))
            .map(|h| h.can_redo())
            .unwrap_or(false)
    }

    pub fn select_node(&mut self, id: Option<Uuid>, cx: &mut Context<Self>) {
        if self.selected != id {
            self.selected = id;
            self.canvas_hover_tag = None;
            cx.notify();
        }
    }

    pub fn select_root(&mut self, cx: &mut Context<Self>) {
        let id = self.active_doc().root.id;
        self.selected = Some(id);
        cx.notify();
    }

    /// Step selection to the parent node (Esc).
    pub fn step_selection_up(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(selected) = self.selected else {
            return false;
        };
        let parent = self.active_doc().root.parent_of(selected).map(|(pid, _)| pid);
        match parent {
            Some(parent_id) => {
                self.selected = Some(parent_id);
                cx.notify();
                true
            }
            None => false,
        }
    }

    /// Step selection into the first child node (Enter).
    pub fn step_selection_down(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(selected) = self.selected else {
            return false;
        };
        let child = self
            .active_doc()
            .find_node(selected)
            .and_then(|node| node.children.first().map(|child| child.id));
        match child {
            Some(child_id) => {
                self.selected = Some(child_id);
                cx.notify();
                true
            }
            None => false,
        }
    }

    pub fn duplicate_selected(&mut self, cx: &mut Context<Self>) {
        let Some(selected) = self.selected else {
            self.toast_info("Select a node to duplicate", cx);
            return;
        };
        let doc = self.active_doc().clone();
        let Some(node) = doc.find_node(selected) else {
            return;
        };
        if selected == doc.root.id {
            self.toast_info("Duplicate a child node rather than the root", cx);
            return;
        }
        let Some((parent_id, index)) = doc.root.parent_of(selected) else {
            return;
        };
        let mut copy = node.clone();
        copy.rekey();
        copy.name = doc.unique_node_name(&format!("{}_copy", node.name));
        let new_id = copy.id;
        self.edit_active(
            vec![PatchOp::InsertNode {
                parent_id,
                node: copy,
                index: Some(index + 1),
            }],
            "Duplicate node",
            cx,
        );
        self.selected = Some(new_id);
        cx.notify();
    }

    pub fn delete_selected(&mut self, cx: &mut Context<Self>) {
        let Some(selected) = self.selected else {
            self.toast_info("Select a node to delete", cx);
            return;
        };
        let doc = self.active_doc().clone();
        if selected == doc.root.id {
            self.toast_info("The root node cannot be deleted", cx);
            return;
        }
        let parent = doc.root.parent_of(selected).map(|(pid, _)| pid);
        self.edit_active(vec![PatchOp::RemoveNode { node_id: selected }], "Delete node", cx);
        self.selected = parent;
        cx.notify();
    }

    pub fn wrap_selected(&mut self, kind: NodeKind, cx: &mut Context<Self>) {
        let Some(selected) = self.selected else {
            self.toast_info("Select a node to wrap", cx);
            return;
        };
        let doc = self.active_doc().clone();
        let Some(node) = doc.find_node(selected) else {
            return;
        };
        let wrapper_name = doc.unique_node_name(if kind == NodeKind::HStack {
            "h_stack_wrap"
        } else {
            "v_stack_wrap"
        });
        if selected == doc.root.id {
            let mut wrapper = default_node(kind, wrapper_name);
            let mut rekeyed = node.clone();
            rekeyed.rekey();
            wrapper.id = doc.root.id;
            wrapper.layout.width = doc.root.layout.width;
            wrapper.layout.height = doc.root.layout.height;
            wrapper.children = vec![rekeyed];
            let new_selected = wrapper.children[0].id;
            self.edit_active(
                vec![PatchOp::ReplaceSubtree {
                    node_id: doc.root.id,
                    node: wrapper,
                }],
                "Wrap root in stack",
                cx,
            );
            self.selected = Some(new_selected);
            cx.notify();
            return;
        }
        let Some((parent_id, index)) = doc.root.parent_of(selected) else {
            return;
        };
        let wrapper = default_node(kind, wrapper_name);
        let wrapper_id = wrapper.id;
        let ops = vec![
            PatchOp::InsertNode {
                parent_id,
                node: wrapper,
                index: Some(index),
            },
            PatchOp::MoveNode {
                node_id: selected,
                new_parent_id: wrapper_id,
                index: None,
            },
        ];
        self.edit_active(ops, "Wrap node", cx);
        self.selected = Some(wrapper_id);
        cx.notify();
    }

    #[allow(dead_code)]
    pub fn move_selected_relative(&mut self, up: bool, cx: &mut Context<Self>) {
        let Some(selected) = self.selected else {
            return;
        };
        let doc = self.active_doc().clone();
        let Some((parent_id, index)) = doc.root.parent_of(selected) else {
            return;
        };
        let sibling_count = doc
            .find_node(parent_id)
            .map(|parent| parent.children.len())
            .unwrap_or(0);
        let new_index = if up {
            index.saturating_sub(1)
        } else {
            (index + 1).min(sibling_count.saturating_sub(1))
        };
        if new_index == index {
            return;
        }
        self.edit_active(
            vec![PatchOp::MoveNode {
                node_id: selected,
                new_parent_id: parent_id,
                index: Some(new_index),
            }],
            "Reorder node",
            cx,
        );
    }

    pub fn insert_node(&mut self, kind: NodeKind, parent_hint: Option<Uuid>, cx: &mut Context<Self>) {
        let doc = self.active_doc().clone();
        let parent_id = parent_hint
            .or_else(|| {
                self.selected.and_then(|selected| {
                    let node = doc.find_node(selected)?;
                    if spec(node.kind).accepts_children {
                        Some(node.id)
                    } else {
                        doc.root.parent_of(selected).map(|(pid, _)| pid)
                    }
                })
            })
            .unwrap_or(doc.root.id);
        let parent = doc.find_node(parent_id).cloned().unwrap_or_else(|| doc.root.clone());
        let name = doc.unique_node_name(kind.as_str());
        let mut node = default_node(kind, name);
        if kind == NodeKind::ComponentRef && node.props.target_id.is_none() {
            node.props.target_id = self
                .project
                .components
                .iter()
                .find(|component| component.id != doc.id)
                .map(|component| component.id);
        }
        if kind == NodeKind::Card {
            node.props.title = "Card".to_string();
            node.props.description = String::new();
        }
        let new_id = node.id;
        let index = Some(parent.children.len());
        self.edit_active(
            vec![PatchOp::InsertNode {
                parent_id,
                node,
                index,
            }],
            "Insert component",
            cx,
        );
        if doc.find_node(new_id).is_none() {
            self.selected = Some(new_id);
        }
        cx.notify();
    }

    /// Drop payload from palette onto a container (or append to selection/root).
    pub fn drop_insert(&mut self, payload: InsertDrag, target: Option<Uuid>, cx: &mut Context<Self>) {
        self.drag_hover_node = None;
        let doc = self.active_doc().clone();
        let parent_id = target
            .filter(|id| {
                doc.find_node(*id)
                    .map(|node| spec(node.kind).accepts_children)
                    .unwrap_or(false)
            })
            .unwrap_or_else(|| {
                self.selected
                    .and_then(|selected| {
                        let node = doc.find_node(selected)?;
                        if spec(node.kind).accepts_children {
                            Some(node.id)
                        } else {
                            doc.root.parent_of(selected).map(|(pid, _)| pid)
                        }
                    })
                    .unwrap_or(doc.root.id)
            });
        let name = doc.unique_node_name(payload.kind.as_str());
        let mut node = default_node(payload.kind, name);
        if payload.kind == NodeKind::ComponentRef && node.props.target_id.is_none() {
            node.props.target_id = self
                .project
                .components
                .iter()
                .find(|component| component.id != doc.id)
                .map(|component| component.id);
        }
        let new_id = node.id;
        self.edit_active(
            vec![PatchOp::InsertNode {
                parent_id,
                node,
                index: None,
            }],
            "Drop component",
            cx,
        );
        if self.active_doc().find_node(new_id).is_some() {
            self.selected = Some(new_id);
        }
        cx.notify();
    }

    /// Drop a layer row onto a target: into a container, or as a sibling after it.
    pub fn drop_layer(&mut self, payload: LayerDrag, target: Option<Uuid>, cx: &mut Context<Self>) {
        self.drag_hover_node = None;
        let node_id = payload.node_id;
        let doc = self.active_doc().clone();
        if node_id == doc.root.id || doc.find_node(node_id).is_none() {
            self.toast_info("The root node cannot be moved", cx);
            return;
        }
        let Some(target_id) = target else {
            return;
        };
        if target_id == node_id || doc.root.is_ancestor(node_id, target_id) {
            return;
        }
        let Some(target_node) = doc.find_node(target_id) else {
            return;
        };
        if spec(target_node.kind).accepts_children {
            self.edit_active(
                vec![PatchOp::MoveNode {
                    node_id,
                    new_parent_id: target_id,
                    index: None,
                }],
                "Move into container",
                cx,
            );
        } else if let Some((parent_id, index)) = doc.root.parent_of(target_id) {
            self.edit_active(
                vec![PatchOp::MoveNode {
                    node_id,
                    new_parent_id: parent_id,
                    index: Some(index + 1),
                }],
                "Reorder layer",
                cx,
            );
        }
        cx.notify();
    }

    pub fn unique_component_name(&self, base: &str) -> String {
        let base = base.trim();
        let base = if base.is_empty() { "Untitled" } else { base };
        if !self
            .project
            .components
            .iter()
            .any(|component| component.name.eq_ignore_ascii_case(base))
        {
            return base.to_string();
        }
        for suffix in 2..1000 {
            let candidate = format!("{base}{suffix}");
            if !self
                .project
                .components
                .iter()
                .any(|component| component.name.eq_ignore_ascii_case(&candidate))
            {
                return candidate;
            }
        }
        format!("{base}_{}", Uuid::new_v4().simple())
    }

    pub fn add_template(&mut self, template_id: &str, cx: &mut Context<Self>) {
        let Some(template) = build_template(template_id) else {
            self.toast_error(format!("Unknown template `{template_id}`"), cx);
            return;
        };
        self.add_template_project(template, cx);
    }

    fn add_template_project(&mut self, template: TemplateProject, cx: &mut Context<Self>) {
        let before = self.project.components.len();
        for mut doc in template.components {
            let existing_ids: BTreeSet<Uuid> = self.project.components.iter().map(|c| c.id).collect();
            if existing_ids.contains(&doc.id) || doc.id.is_nil() {
                doc.id = Uuid::new_v4();
            }
            doc.name = self.unique_component_name(&doc.name);
            self.project.components.push(doc);
        }
        if self.project.components.len() == before {
            self.toast_error("Template contained no components", cx);
            return;
        }
        self.active_component = before;
        self.selected = Some(self.active_doc().root.id);
        self.interactive_widgets.clear();
        self.interactive_states.clear();
        self.normalize_selection();
        self.revalidate();
        self.persist_project_files(cx);
        self.toast_success(
            format!("Added template — {} component(s) added", self.project.components.len() - before),
            cx,
        );
        cx.notify();
    }

    pub fn new_empty_component(&mut self, cx: &mut Context<Self>) {
        let name = self.unique_component_name("NewComponent");
        let mut root = default_node(NodeKind::VStack, "root");
        root.layout.width = Dimension::Fill;
        root.layout.height = Dimension::Fill;
        root.layout.padding = Edges4::all("space.xl");
        root.layout.gap = "space.md".to_string();
        root.style.background = Some("bg.canvas".to_string());
        root.style.foreground = Some("fg.primary".to_string());
        let doc = ComponentDoc::new(name, root);
        let root_id = doc.root.id;
        self.project.components.push(doc);
        self.active_component = self.project.components.len() - 1;
        self.selected = Some(root_id);
        self.interactive_widgets.clear();
        self.interactive_states.clear();
        self.revalidate();
        self.persist_project_files(cx);
        self.toast_success("Created a new empty component", cx);
        cx.notify();
    }

    pub fn switch_component(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index >= self.project.components.len() {
            return;
        }
        self.active_component = index;
        self.selected = Some(self.active_doc().root.id);
        self.interactive_dialog = None;
        self.override_edit_state = UiState::Hover;
        self.interactive_widgets.clear();
        self.interactive_states.clear();
        if self.mode == PreviewMode::Interactive {
            self.ensure_interactive_widgets(window, cx);
        }
        cx.notify();
    }

    pub fn set_preview_mode(&mut self, mode: PreviewMode, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode == mode {
            return;
        }
        self.mode = mode;
        self.panning = None;
        self.hovered = None;
        self.drag_hover_node = None;
        if mode == PreviewMode::Interactive {
            self.ensure_interactive_widgets(window, cx);
        } else {
            self.interactive_dialog = None;
        }
        cx.notify();
    }

    pub fn reset_interactive_state(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.interactive_widgets.clear();
        self.interactive_states.clear();
        self.interactive_dialog = None;
        if self.mode == PreviewMode::Interactive {
            self.ensure_interactive_widgets(window, cx);
        }
        cx.notify();
    }

    /// Materialize real `gpui-kit` input entities for the active component so
    /// Interactive mode renders actual editable widgets.
    pub fn ensure_interactive_widgets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let doc = self.active_doc().clone();
        let mut nodes: Vec<Node> = Vec::new();
        doc.root.walk(&mut |node, _| nodes.push(node.clone()));
        for node in nodes {
            if self.interactive_widgets.contains_key(&node.id) {
                continue;
            }
            let widget = match node.kind {
                NodeKind::Input | NodeKind::NumberInput => {
                    let placeholder = node.props.placeholder.clone();
                    let value = node.props.value.clone();
                    let masked = node.kind == NodeKind::Input && node.props.password;
                    let entity = cx.new(|cx| {
                        let mut state = InputState::new(window, cx).placeholder(placeholder);
                        if !value.is_empty() {
                            state = state.default_value(value);
                        }
                        if masked {
                            state = state.masked(true);
                        }
                        state
                    });
                    Some(InteractiveWidget::Input(entity))
                }
                NodeKind::Textarea => {
                    let placeholder = node.props.placeholder.clone();
                    let value = node.props.value.clone();
                    let entity = cx.new(|cx| {
                        let mut state = TextareaState::new(window, cx).placeholder(placeholder);
                        if !value.is_empty() {
                            state = state.default_value(value);
                        }
                        state
                    });
                    Some(InteractiveWidget::Textarea(entity))
                }
                NodeKind::Slider => {
                    let min = node.props.min;
                    let max = if node.props.max > min { node.props.max } else { min + 100.0 };
                    let step = if node.props.step > 0.0 { node.props.step } else { 1.0 };
                    let value = min + (max - min) * (node.props.progress.clamp(0.0, 100.0) / 100.0);
                    let entity = cx.new(|_| {
                        SliderState::new()
                            .min(min)
                            .max(max)
                            .step(step)
                            .default_value(value)
                    });
                    Some(InteractiveWidget::Slider(entity))
                }
                NodeKind::Select => {
                    let labels: Vec<String> = node
                        .props
                        .options
                        .iter()
                        .map(|option| {
                            if option.label.is_empty() {
                                option.value.clone()
                            } else {
                                option.label.clone()
                            }
                        })
                        .collect();
                    let selected = if labels.is_empty() {
                        None
                    } else {
                        Some(IndexPath::default().row(node.props.selected_index.min(labels.len() - 1)))
                    };
                    let entity = cx.new(|cx| {
                        SelectState::new(SearchableVec::new(labels), selected, window, cx)
                    });
                    Some(InteractiveWidget::Select(entity))
                }
                NodeKind::DatePicker => {
                    let date = parse_iso_date(&node.props.value);
                    let entity = cx.new(|cx| {
                        let mut state = DatePickerState::new(window, cx);
                        if let Some((year, month, day)) = date {
                            state.set_date(
                                Date::Single(Some(jiff::civil::date(year, month, day))),
                                window,
                                cx,
                            );
                        }
                        state
                    });
                    Some(InteractiveWidget::DatePicker(entity))
                }
                _ => None,
            };
            if let Some(widget) = widget {
                self.interactive_widgets.insert(node.id, widget);
            }
        }
    }

    pub fn set_theme_mode(&mut self, mode: ThemeMode, cx: &mut Context<Self>) {
        if self.theme_mode == mode {
            return;
        }
        self.theme_mode = mode;
        self.settings.theme_mode = mode;
        self.settings.save();
        apply_tokens_to_theme(&self.project.tokens, self.theme_mode, cx);
        cx.notify();
    }

    pub fn toggle_theme_mode(&mut self, cx: &mut Context<Self>) {
        let next = if self.theme_mode == ThemeMode::Dark {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        };
        self.set_theme_mode(next, cx);
    }

    pub fn apply_preset(&mut self, preset_id: &str, cx: &mut Context<Self>) {
        let Some(preset) = DesignTokens::from_preset(preset_id) else {
            self.toast_error(format!("Unknown token preset `{preset_id}`"), cx);
            return;
        };
        let patch = serde_json::to_value(&preset).unwrap_or_default();
        self.edit_active(vec![PatchOp::UpdateToken { patch }], "Apply token preset", cx);
        self.toast_success(format!("Applied token preset: {}", preset.preset), cx);
    }

    pub fn export_rust(&mut self, cx: &mut Context<Self>) {
        if let Err(err) = self.save_project_to_disk(cx) {
            self.toast_error(format!("Export failed while saving JSON: {err:#}"), cx);
            return;
        }
        let files = generate_generated_files(&self.project.components, &self.project.tokens);
        let target = self.project.root.join(GENERATED_DIR);
        match write_generated_files(&target, &files) {
            Ok(written) => {
                self.toast_success(
                    format!("Exported {} Rust files to {}/", written.len(), GENERATED_DIR),
                    cx,
                );
            }
            Err(err) => self.toast_error(format!("Could not write generated Rust: {err}"), cx),
        }
    }

    pub fn copy_to_clipboard(&mut self, text: String, message: &str, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.toast_success(message.to_string(), cx);
    }

    pub fn copy_mcp_config(&mut self, cx: &mut Context<Self>) {
        let text = mcp_config_json(&self.project.root);
        self.copy_to_clipboard(text, "MCP config copied to clipboard", cx);
    }

    pub fn copy_cargo_toml_snippet(&mut self, cx: &mut Context<Self>) {
        let text = forge_codegen::cargo_toml_snippet();
        self.copy_to_clipboard(text, "Cargo.toml snippet copied to clipboard", cx);
    }

    pub fn save_project(&mut self, cx: &mut Context<Self>) {
        match self.save_project_to_disk(cx) {
            Ok(()) => self.toast_success("Project saved", cx),
            Err(err) => self.toast_error(format!("Could not save project: {err:#}"), cx),
        }
    }

    fn save_project_to_disk(&mut self, _cx: &mut Context<Self>) -> anyhow::Result<()> {
        self.project.save_manifest()?;
        self.project.save_tokens()?;
        let docs: Vec<ComponentDoc> = self.project.components.clone();
        for doc in &docs {
            self.project.save_component(doc)?;
        }
        self.project.save_manifest()?;
        self.settings.add_recent(&self.project.root);
        self.settings.save();
        Ok(())
    }

    pub fn persist_project_files(&mut self, cx: &mut Context<Self>) {
        if let Err(err) = self.save_project_to_disk(cx) {
            self.toast_error(format!("Could not write project files: {err:#}"), cx);
        }
    }

    fn reload_from_disk(&mut self, cx: &mut Context<Self>) {
        let Ok(fresh) = Project::open(&self.project.root) else {
            return;
        };
        if fresh.components == self.project.components && fresh.tokens == self.project.tokens {
            return;
        }
        let previous_tree = self.active_doc().root.clone();
        let active_id = self.active_doc().id;
        let selected_name = self
            .selected
            .and_then(|id| self.active_doc().find_node(id).map(|n| n.name.clone()));
        self.project.components = fresh.components;
        self.project.tokens = fresh.tokens;
        self.project.manifest = fresh.manifest;
        if let Some(index) = self.project.components.iter().position(|c| c.id == active_id) {
            self.active_component = index;
        } else {
            self.active_component = self.active_index();
        }
        self.selected = self.selected.filter(|&id| {
            self.project
                .components
                .iter()
                .any(|c| c.find_node(id).is_some())
        });
        if self.selected.is_none() {
            self.selected = selected_name.and_then(|name| {
                let doc = self.active_doc().clone();
                let mut found = None;
                doc.root.walk(&mut |node, _| {
                    if node.name == name && found.is_none() {
                        found = Some(node.id);
                    }
                });
                found
            });
        }
        self.interactive_widgets.clear();
        self.interactive_states.clear();
        apply_tokens_to_theme(&self.project.tokens, self.theme_mode, cx);
        self.normalize_selection();
        self.revalidate();
        let changed = previous_tree != self.active_doc().root;
        if changed {
            self.toast_info("Project reloaded from disk (external change)", cx);
        }
        cx.notify();
    }

    pub fn poll_background(&mut self, cx: &mut Context<Self>) {
        // File watcher events (debounced).
        let mut any_fs_event = false;
        while let Ok(event) = self.watcher_rx.try_recv() {
            if let Ok(event) = event {
                let relevant = event.paths.is_empty()
                    || event.paths.iter().any(|path| {
                        let normalized = path.to_string_lossy().replace('\\', "/");
                        !normalized.contains("/.gpui-forge/")
                            && !normalized.contains("/src/generated/")
                            && !normalized.ends_with(".tmp")
                    });
                if relevant {
                    any_fs_event = true;
                }
            }
        }
        if any_fs_event {
            self.watcher_dirty_at = Some(Instant::now() + Duration::from_millis(220));
        }
        if let Some(deadline) = self.watcher_dirty_at {
            if Instant::now() >= deadline {
                self.watcher_dirty_at = None;
                self.reload_from_disk(cx);
            }
        }

        // Sandbox output.
        self.poll_sandbox(cx);

        // AI stream.
        let mut ai_changed = false;
        if let Some(rx) = &self.ai.rx {
            let mut events = Vec::new();
            while let Ok(event) = rx.try_recv() {
                events.push(event);
            }
            for event in events {
                match event {
                    AiEvent::Delta(chunk) => {
                        self.ai.stream_text.push_str(&chunk);
                        ai_changed = true;
                    }
                    AiEvent::Finished(result) => {
                        self.ai.streaming = false;
                        self.ai.rx = None;
                        self.handle_ai_finished(result, cx);
                        ai_changed = true;
                        break;
                    }
                }
            }
        }
        if ai_changed {
            cx.notify();
        }

        // Expire old toasts.
        let before = self.toasts.len();
        self.toasts
            .retain(|toast| toast.created.elapsed() < Duration::from_secs(6));
        if self.toasts.len() != before {
            cx.notify();
        }

        // Reconcile key presence for the currently selected AI provider periodically.
        let key_present = load_api_key(self.key_store.as_ref(), self.settings.ai.provider)
            .ok()
            .flatten()
            .map(|key| !key.trim().is_empty())
            .unwrap_or(false);
        if key_present != self.key_present {
            self.key_present = key_present;
            self.refresh_key_status();
            cx.notify();
        }
    }

    pub fn refresh_key_status(&mut self) {
        let provider = self.settings.ai.provider;
        match load_api_key(self.key_store.as_ref(), provider) {
            Ok(Some(key)) if !key.trim().is_empty() => {
                self.key_present = true;
                self.api_key_status = format!(
                    "Stored in Windows Credential Manager · {}",
                    forge_ai::mask_secret(&key)
                );
            }
            Ok(_) => {
                self.key_present = false;
                self.api_key_status = "No API key configured".to_string();
            }
            Err(err) => {
                self.key_present = false;
                self.api_key_status = err;
            }
        }
    }

    pub fn save_api_key_from_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let provider = self.settings.ai.provider;
        let secret = self.api_key_input.read(cx).value().trim().to_string();
        if secret.is_empty() {
            self.toast_info("Type an API key first", cx);
            return;
        }
        match forge_ai::save_api_key(self.key_store.as_ref(), provider, &secret) {
            Ok(()) => {
                self.api_key_input.update(cx, |state, cx| state.set_value("", window, cx));
                self.refresh_key_status();
                self.toast_success(format!("{} API key saved securely", provider.label()), cx);
            }
            Err(err) => self.toast_error(err, cx),
        }
    }

    pub fn remove_api_key(&mut self, cx: &mut Context<Self>) {
        let provider = self.settings.ai.provider;
        match forge_ai::delete_api_key(self.key_store.as_ref(), provider) {
            Ok(()) => {
                self.refresh_key_status();
                self.toast_info(format!("{} API key removed", provider.label()), cx);
            }
            Err(err) => self.toast_error(err, cx),
        }
    }

    pub fn set_ai_provider(&mut self, provider: forge_ai::ProviderKind, cx: &mut Context<Self>) {
        if self.settings.ai.provider == provider {
            return;
        }
        self.settings.ai = AiConfig::for_provider(provider);
        self.settings.save();
        self.inspector_inputs.remove("ai.model");
        self.inspector_inputs.remove("ai.base_url");
        self.inspector_inputs.remove("ai.max_tokens");
        self.inspector_inputs.remove("ai.temperature");
        self.refresh_key_status();
        cx.notify();
    }

    // ------------------------------------------------------------------
    // AI orchestration
    // ------------------------------------------------------------------

    pub fn submit_ai_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.ai.streaming {
            self.toast_info("An AI request is already running", cx);
            return;
        }
        let instruction = self.ai_prompt.read(cx).value().trim().to_string();
        if instruction.is_empty() {
            self.toast_info("Describe what you want to generate or refine", cx);
            return;
        }
        self.ai_prompt.update(cx, |state, cx| state.set_value("", window, cx));
        self.start_ai_task(instruction, cx);
    }

    pub fn start_ai_task(&mut self, instruction: String, cx: &mut Context<Self>) {
        if self.ai.streaming {
            self.toast_info("An AI request is already running", cx);
            return;
        }
        let config = self.settings.ai.clone();
        if let Err(err) = config.validate() {
            self.ai.failure = Some(AiFailure {
                message: err.to_string(),
                raw: None,
            });
            self.push_ai_log(false, err.to_string(), AiLogTone::Error);
            self.toast_error(err.to_string(), cx);
            return;
        }
        let api_key = match load_api_key(self.key_store.as_ref(), config.provider) {
            Ok(key) => key,
            Err(err) => {
                self.ai.failure = Some(AiFailure {
                    message: err.clone(),
                    raw: None,
                });
                self.push_ai_log(false, err.clone(), AiLogTone::Error);
                self.toast_error(err, cx);
                return;
            }
        };
        if config.provider.requires_api_key()
            && api_key.as_deref().map(str::trim).unwrap_or("").is_empty()
        {
            let message = format!(
                "No API key configured for {}. Add one in Settings → AI Providers.",
                config.provider.label()
            );
            self.ai.failure = Some(AiFailure {
                message: message.clone(),
                raw: None,
            });
            self.push_ai_log(false, message.clone(), AiLogTone::Error);
            self.toast_error(message, cx);
            return;
        }

        let kind = self.ai.kind;
        let doc = self.active_doc().clone();
        let doc_id = doc.id;
        let tokens = self.project.tokens.clone();
        let components = self.project.components.clone();
        let effective_scope = if kind == AiKind::Refine && self.ai.scope == AiScope::Selection {
            self.selected
                .filter(|id| doc.find_node(*id).is_some())
                .or(Some(doc.root.id))
        } else {
            None
        };
        let scope_label = effective_scope
            .and_then(|id| doc.find_node(id))
            .map(|node| node.name.clone());
        let base_code = codegen_component(&doc, &tokens, &components);
        let user_entry = match kind {
            AiKind::Create => format!("Create: {instruction}"),
            AiKind::Refine => match &scope_label {
                Some(label) => format!("Refine `{label}`: {instruction}"),
                None => format!("Refine: {instruction}"),
            },
        };
        self.push_ai_log(true, user_entry, AiLogTone::Normal);

        let (tx, rx) = std::sync::mpsc::channel::<AiEvent>();
        let tx_delta = tx.clone();
        let instruction_thread = instruction.clone();
        let config_thread = config.clone();
        std::thread::spawn(move || {
            let mut on_delta = |chunk: &str| {
                let _ = tx_delta.send(AiEvent::Delta(chunk.to_string()));
            };
            let provider = match build_provider(&config_thread, api_key.as_deref()) {
                Ok(provider) => provider,
                Err(err) => {
                    let _ = tx.send(AiEvent::Finished(Err(err)));
                    return;
                }
            };
            let outcome: Result<AiCompletion, AiError> = match kind {
                AiKind::Create => {
                    let input = CreatePromptInput {
                        instruction: &instruction_thread,
                        tokens: &tokens,
                        existing_components: &components,
                        reference_description: None,
                    };
                    generate_component(provider.as_ref(), &config_thread, &input, &mut on_delta).map(
                        |outcome| AiCompletion {
                            summary: outcome.summary,
                            raw: outcome.raw,
                            attempts: outcome.attempts,
                            result: AiResultPayload::Created(outcome.doc),
                        },
                    )
                }
                AiKind::Refine => {
                    let input = RefinePromptInput {
                        instruction: &instruction_thread,
                        doc: &doc,
                        tokens: &tokens,
                        scope_node: effective_scope,
                        all_components: &components,
                    };
                    refine_component(provider.as_ref(), &config_thread, &input, &mut on_delta).map(
                        |outcome| AiCompletion {
                            summary: outcome.summary,
                            raw: outcome.raw,
                            attempts: outcome.attempts,
                            result: AiResultPayload::Refined(outcome.ops),
                        },
                    )
                }
            };
            let _ = tx.send(AiEvent::Finished(outcome));
        });

        let status = match kind {
            AiKind::Create => "Generating a new component…".to_string(),
            AiKind::Refine => match &scope_label {
                Some(label) => format!("Refining `{label}` with typed patches…"),
                None => "Refining component with typed patches…".to_string(),
            },
        };
        self.ai.rx = Some(rx);
        self.ai.streaming = true;
        self.ai.stream_text.clear();
        self.ai.failure = None;
        self.ai.in_flight = Some(AiInFlight {
            kind,
            component_id: doc_id,
            base_code,
            instruction,
            scope: effective_scope,
            status,
        });
        self.bottom_tab = BottomTab::Ai;
        self.bottom_collapsed = false;
        cx.notify();
    }

    fn handle_ai_finished(&mut self, result: Result<AiCompletion, AiError>, cx: &mut Context<Self>) {
        let in_flight = self.ai.in_flight.take();
        match result {
            Err(err) => {
                let message = err.to_string();
                let raw = err.raw().map(str::to_string);
                self.ai.failure = Some(AiFailure {
                    message: message.clone(),
                    raw,
                });
                self.push_ai_log(false, message.clone(), AiLogTone::Error);
                self.toast(ToastKind::Error, "AI request failed — see AI Studio for details", cx);
            }
            Ok(completion) => {
                self.ai.failure = None;
                self.ai.last_summary = completion.summary.clone();
                let Some(in_flight) = in_flight else {
                    return;
                };
                match completion.result {
                    AiResultPayload::Created(mut doc) => {
                        let name = self.unique_component_name(&doc.name);
                        doc.name = name.clone();
                        if doc.id.is_nil()
                            || self.project.components.iter().any(|c| c.id == doc.id)
                        {
                            doc.id = Uuid::new_v4();
                        }
                        let component_id = doc.id;
                        let root_id = doc.root.id;
                        self.project.components.push(doc);
                        let index = self.project.components.len() - 1;
                        self.active_component = index;
                        self.selected = Some(root_id);
                        self.interactive_widgets.clear();
                        self.interactive_states.clear();
                        let new_code = codegen_component(
                            &self.project.components[index],
                            &self.project.tokens,
                            &self.project.components,
                        );
                        self.ai.last_diff = unified_diff(&in_flight.base_code, &new_code, 3);
                        let summary = if completion.summary.trim().is_empty() {
                            format!("Generated component `{name}`")
                        } else {
                            completion.summary.clone()
                        };
                        self.push_ai_log(
                            false,
                            format!("{summary} ({name}, attempt {}/{})", completion.attempts, forge_ai::DEFAULT_MAX_REPAIRS + 1),
                            AiLogTone::Success,
                        );
                        self.ai.pending = Some(AiPending {
                            component_id,
                            kind: AiKind::Create,
                            summary,
                            raw: completion.raw,
                            attempts: completion.attempts,
                            scope: None,
                        });
                        self.normalize_selection();
                        self.revalidate();
                        self.toast_success("Component generated — Keep or Revert below", cx);
                        cx.notify();
                    }
                    AiResultPayload::Refined(ops) => {
                        let component_id = in_flight.component_id;
                        let Some(index) = self
                            .project
                            .components
                            .iter()
                            .position(|component| component.id == component_id)
                        else {
                            self.push_ai_log(false, "Target component no longer exists.", AiLogTone::Error);
                            return;
                        };
                        if ops.is_empty() {
                            let message = if completion.summary.trim().is_empty() {
                                "No changes were needed.".to_string()
                            } else {
                                completion.summary.clone()
                            };
                            self.push_ai_log(false, message.clone(), AiLogTone::Info);
                            self.toast_info(message, cx);
                            return;
                        }
                        let summary = if completion.summary.trim().is_empty() {
                            "AI refinement".to_string()
                        } else {
                            completion.summary.clone()
                        };
                        let old_tokens = self.project.tokens.clone();
                        let doc_id = self.project.components[index].id;
                        let history = self.histories.entry(doc_id).or_default();
                        let applied = apply_and_record(
                            &mut self.project.components[index],
                            &mut self.project.tokens,
                            history,
                            ops,
                            Some(summary.clone()),
                        );
                        match applied {
                            Ok(_) => {
                                if self.project.tokens != old_tokens {
                                    apply_tokens_to_theme(&self.project.tokens, self.theme_mode, cx);
                                }
                                let new_code = codegen_component(
                                    &self.project.components[index],
                                    &self.project.tokens,
                                    &self.project.components,
                                );
                                self.ai.last_diff = unified_diff(&in_flight.base_code, &new_code, 3);
                                self.ai.pending = Some(AiPending {
                                    component_id,
                                    kind: AiKind::Refine,
                                    summary: summary.clone(),
                                    raw: completion.raw,
                                    attempts: completion.attempts,
                                    scope: in_flight.scope,
                                });
                                self.push_ai_log(
                                    false,
                                    format!("{summary} (attempt {}/{})", completion.attempts, forge_ai::DEFAULT_MAX_REPAIRS + 1),
                                    AiLogTone::Success,
                                );
                                self.after_document_change(cx);
                                self.bottom_tab = BottomTab::Ai;
                                self.toast_success("Refinement applied — Keep or Revert below", cx);
                            }
                            Err(err) => {
                                let message = format!("AI patch could not be applied: {err}");
                                self.ai.failure = Some(AiFailure {
                                    message: message.clone(),
                                    raw: Some(completion.raw),
                                });
                                self.push_ai_log(false, message, AiLogTone::Error);
                                self.toast(ToastKind::Error, "AI patch rejected — see AI Studio", cx);
                            }
                        }
                    }
                }
            }
        }
        cx.notify();
    }

    pub fn keep_ai_pending(&mut self, cx: &mut Context<Self>) {
        let Some(pending) = self.ai.pending.take() else {
            return;
        };
        match self.save_project_to_disk(cx) {
            Ok(()) => {
                self.push_ai_log(false, format!("Kept: {}", pending.summary), AiLogTone::Info);
                self.toast_success("Kept AI changes and saved project", cx);
            }
            Err(err) => {
                self.toast_error(format!("Could not save after Keep: {err:#}"), cx);
            }
        }
        cx.notify();
    }

    pub fn revert_ai_pending(&mut self, cx: &mut Context<Self>) {
        let Some(pending) = self.ai.pending.take() else {
            return;
        };
        match pending.kind {
            AiKind::Refine => {
                let Some(index) = self
                    .project
                    .components
                    .iter()
                    .position(|component| component.id == pending.component_id)
                else {
                    return;
                };
                let old_tokens = self.project.tokens.clone();
                let history = self.histories.entry(pending.component_id).or_default();
                match history.undo(&mut self.project.components[index], &mut self.project.tokens) {
                    Ok(Some(_)) => {
                        if self.project.tokens != old_tokens {
                            apply_tokens_to_theme(&self.project.tokens, self.theme_mode, cx);
                        }
                        self.push_ai_log(false, format!("Reverted: {}", pending.summary), AiLogTone::Info);
                        self.after_document_change(cx);
                        self.toast_info("Reverted AI refinement", cx);
                    }
                    Ok(None) => self.toast_info("Nothing to revert", cx),
                    Err(err) => self.toast_error(format!("Revert failed: {err}"), cx),
                }
            }
            AiKind::Create => {
                if let Some(index) = self
                    .project
                    .components
                    .iter()
                    .position(|component| component.id == pending.component_id)
                {
                    self.project.components.remove(index);
                    if self.project.components.is_empty() {
                        self.toast_error("Cannot remove the last component", cx);
                    }
                    self.active_component = self.active_index();
                    self.selected = self.project.components.get(self.active_component).map(|d| d.root.id);
                    self.interactive_widgets.clear();
                    self.interactive_states.clear();
                    self.ai.last_diff.clear();
                    self.push_ai_log(
                        false,
                        format!("Reverted generated component: {}", pending.summary),
                        AiLogTone::Info,
                    );
                    self.after_document_change(cx);
                    self.toast_info("Reverted generated component", cx);
                }
            }
        }
        cx.notify();
    }

    pub fn run_quick_action(&mut self, action: &str, _window: &mut Window, cx: &mut Context<Self>) {
        let instruction = forge_ai::quick_action_instruction(action);
        self.ai.kind = AiKind::Refine;
        self.ai.scope = if self.selected.is_some() {
            AiScope::Selection
        } else {
            AiScope::Whole
        };
        if !self.key_present && self.settings.ai.provider.requires_api_key() {
            self.settings_open = true;
            self.refresh_key_status();
            self.toast_info("Configure an AI provider to use quick actions", cx);
            return;
        }
        self.start_ai_task(instruction, cx);
    }

    pub fn focus_ai_for_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.bottom_tab = BottomTab::Ai;
        self.bottom_collapsed = false;
        self.ai.kind = AiKind::Refine;
        self.ai.scope = if self.selected.is_some() {
            AiScope::Selection
        } else {
            AiScope::Whole
        };
        self.ai_prompt.update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }

    // ------------------------------------------------------------------
    // Project switching / dialogs
    // ------------------------------------------------------------------

    pub fn open_project_folder(&mut self, root: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        match Project::open(&root) {
            Ok(project) => {
                self.install_project(project, window, cx);
            }
            Err(err) => {
                self.toast_error(format!("Could not open `{}`: {err:#}", root.display()), cx);
            }
        }
    }

    pub fn open_project_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = rfd::FileDialog::new().set_title("Open GPUI Forge Project").pick_folder()
        else {
            return;
        };
        self.open_project_folder(folder, window, cx);
    }

    pub fn new_project_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = rfd::FileDialog::new()
            .set_title("Choose a folder for the new GPUI Forge project")
            .pick_folder()
        else {
            return;
        };
        let template = default_project();
        match Project::create(
            &folder,
            &template.name,
            &template.description,
            template.tokens.clone(),
            template.viewport,
            template.components.clone(),
        ) {
            Ok(project) => {
                self.install_project(project, window, cx);
                self.toast_success(format!("Created project at {}", folder.display()), cx);
            }
            Err(err) => self.toast_error(format!("Could not create project: {err:#}"), cx),
        }
    }

    fn install_project(&mut self, project: Project, window: &mut Window, cx: &mut Context<Self>) {
        self.project = project;
        self.active_component = 0;
        self.selected = self.project.components.first().map(|d| d.root.id);
        self.histories.clear();
        self.ai = AiState::default();
        self.sandbox = SandboxState::new();
        self.interactive_widgets.clear();
        self.interactive_states.clear();
        self.interactive_dialog = None;
        self.inline_edit = None;
        self.token_picker = None;
        self.icon_picker = None;
        self.command_palette = None;
        self.inspector_inputs.clear();
        self.inspector_multiline.clear();
        self.synced_code.clear();
        self.pan = point(px(0.0), px(0.0));
        self.zoom = 1.0;
        self.selected = self.project.components.first().map(|d| d.root.id);
        self.settings.add_recent(&self.project.root);
        self.settings.save();
        apply_tokens_to_theme(&self.project.tokens, self.theme_mode, cx);
        self.revalidate();
        let (tx, rx) = std::sync::mpsc::channel();
        self.watcher_rx = rx;
        let root = self.project.root.clone();
        self.install_watcher(&root, tx);
        if self.mode == PreviewMode::Interactive {
            self.ensure_interactive_widgets(window, cx);
        }
        cx.notify();
    }

    pub fn export_starter_app_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = rfd::FileDialog::new()
            .set_title("Choose a folder for the standalone starter app")
            .pick_folder()
        else {
            return;
        };
        let files = forge_codegen::generate_starter_app_files(
            &self.project.components,
            &self.project.tokens,
        );
        match write_generated_files(&folder, &files) {
            Ok(written) => self.toast_success(
                format!("Exported standalone starter app ({} files) to {}", written.len(), folder.display()),
                cx,
            ),
            Err(err) => self.toast_error(format!("Starter app export failed: {err}"), cx),
        }
    }

    /// A simple snapshot helper stored in `.gpui-forge/history/`.
    pub fn snapshot_active(&mut self, label: &str, cx: &mut Context<Self>) {
        let doc = self.active_doc().clone();
        match self.project.save_history_snapshot(&doc, label) {
            Ok(path) => self.toast_success(format!("Snapshot saved: {}", path.display()), cx),
            Err(err) => self.toast_error(format!("Snapshot failed: {err:#}"), cx),
        }
    }

    // ------------------------------------------------------------------
    // Token JSON import / export (clipboard helpers)
    // ------------------------------------------------------------------

    pub fn export_tokens_json(&mut self, cx: &mut Context<Self>) {
        let text = serde_json::to_string_pretty(&self.project.tokens).unwrap_or_default();
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Export design tokens")
            .set_file_name("default.tokens.json")
            .save_file()
        {
            match std::fs::write(&path, format!("{text}\n")) {
                Ok(()) => self.toast_success(format!("Tokens written to {}", path.display()), cx),
                Err(err) => self.toast_error(format!("Could not write tokens: {err}"), cx),
            }
        }
    }

    pub fn import_tokens_json(&mut self, cx: &mut Context<Self>) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Import design tokens JSON")
            .add_filter("JSON", &["json"])
            .pick_file()
        else {
            return;
        };
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) => {
                self.toast_error(format!("Could not read {}: {err}", path.display()), cx);
                return;
            }
        };
        match serde_json::from_str::<serde_json::Value>(&text) {
            Ok(value) => {
                self.edit_active(vec![PatchOp::UpdateToken { patch: value }], "Import tokens", cx);
                self.toast_success("Design tokens imported", cx);
            }
            Err(err) => self.toast_error(format!("Invalid tokens JSON: {err}"), cx),
        }
    }
}

/// Content for the command palette. Each entry has a stable id and a label.
pub struct PaletteCommand {
    pub id: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
}

pub const PALETTE_COMMANDS: &[PaletteCommand] = &[
    PaletteCommand { id: "save", label: "Save Project", hint: "Ctrl+S" },
    PaletteCommand { id: "export_rust", label: "Export Rust (Write to Project)", hint: "src/generated/" },
    PaletteCommand { id: "check_rust", label: "Check Rust (Sandbox cargo check)", hint: "Problems" },
    PaletteCommand { id: "run_sandbox", label: "Run Sandbox App (cargo run)", hint: "native window" },
    PaletteCommand { id: "undo", label: "Undo", hint: "Ctrl+Z" },
    PaletteCommand { id: "redo", label: "Redo", hint: "Ctrl+Y" },
    PaletteCommand { id: "duplicate", label: "Duplicate Selected Node", hint: "Ctrl+D" },
    PaletteCommand { id: "delete", label: "Delete Selected Node", hint: "Delete" },
    PaletteCommand { id: "wrap_vstack", label: "Wrap Selection in VStack", hint: "layout" },
    PaletteCommand { id: "wrap_hstack", label: "Wrap Selection in HStack", hint: "layout" },
    PaletteCommand { id: "insert_button", label: "Insert Button", hint: "component" },
    PaletteCommand { id: "insert_input", label: "Insert Input", hint: "component" },
    PaletteCommand { id: "insert_table", label: "Insert Table", hint: "component" },
    PaletteCommand { id: "insert_card", label: "Insert Card", hint: "component" },
    PaletteCommand { id: "insert_heading", label: "Insert Heading", hint: "component" },
    PaletteCommand { id: "insert_chart", label: "Insert Chart", hint: "component" },
    PaletteCommand { id: "new_component", label: "New Empty Component", hint: "component" },
    PaletteCommand { id: "toggle_mode", label: "Toggle Design / Interactive Preview", hint: "Ctrl+P" },
    PaletteCommand { id: "toggle_matrix", label: "Toggle State Matrix Strip", hint: "preview" },
    PaletteCommand { id: "toggle_theme", label: "Toggle Light / Dark Theme", hint: "theme" },
    PaletteCommand { id: "toggle_left", label: "Toggle Left Dock", hint: "layout" },
    PaletteCommand { id: "toggle_bottom", label: "Toggle Bottom Dock", hint: "layout" },
    PaletteCommand { id: "open_settings", label: "Open Settings (AI Providers, MCP)", hint: "settings" },
    PaletteCommand { id: "copy_mcp", label: "Copy MCP Config", hint: "coding agents" },
    PaletteCommand { id: "export_starter", label: "Export Standalone Starter App…", hint: "folder" },
    PaletteCommand { id: "snapshot", label: "Save History Snapshot", hint: ".gpui-forge/history" },
    PaletteCommand { id: "template_settings", label: "Add Template: Settings Page", hint: "template" },
    PaletteCommand { id: "template_dashboard", label: "Add Template: Data Table Dashboard", hint: "template" },
    PaletteCommand { id: "template_palette", label: "Add Template: Command Palette / Modal", hint: "template" },
    PaletteCommand { id: "template_form", label: "Add Template: Form + Validation", hint: "template" },
    PaletteCommand { id: "template_sidebar", label: "Add Template: Sidebar + Main Workspace", hint: "template" },
    PaletteCommand { id: "template_grid", label: "Add Template: Card Grid", hint: "template" },
];

#[cfg(test)]
mod tests {
    use super::{icon_by_name, parse_iso_date, ViewportPreset, COMMON_ICONS, PALETTE_COMMANDS};

    #[test]
    fn fixed_viewport_sizes() {
        assert_eq!(ViewportPreset::Desktop.fixed_size(), Some((1440.0, 900.0)));
        assert_eq!(ViewportPreset::Compact.fixed_size(), Some((1024.0, 720.0)));
        assert_eq!(ViewportPreset::Panel.fixed_size(), Some((420.0, 680.0)));
        assert_eq!(ViewportPreset::Modal.fixed_size(), Some((520.0, 400.0)));
        assert_eq!(ViewportPreset::Auto.fixed_size(), None);
        assert_eq!(ViewportPreset::Custom.fixed_size(), None);
    }

    #[test]
    fn date_parsing_works() {
        assert_eq!(parse_iso_date("2026-01-15"), Some((2026, 1, 15)));
        assert_eq!(parse_iso_date("2026-13-15"), None);
        assert_eq!(parse_iso_date(""), None);
    }

    #[test]
    fn palette_commands_are_unique() {
        let mut ids: Vec<&str> = PALETTE_COMMANDS.iter().map(|c| c.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), PALETTE_COMMANDS.len());
    }

    #[test]
    fn common_icons_are_valid() {
        let index = icon_by_name("Square");
        assert!(index.is_some());
        for icon in COMMON_ICONS {
            assert!(icon_by_name(icon).is_some(), "icon {icon} missing");
        }
    }
}
