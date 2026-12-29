//! Starter templates and the default sample project, built from registry
//! defaults with deterministic node ids so tests and `ComponentRef` targets are
//! stable.

use crate::model::*;
use crate::project::ViewportSize;
use crate::registry;
use crate::tokens::{self, DesignTokens};
use crate::util::det_uuid;
use uuid::Uuid;

#[derive(Debug, Clone, Copy)]
pub struct TemplateInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub icon: &'static str,
}

pub const TEMPLATES: &[TemplateInfo] = &[
    TemplateInfo {
        id: "data_table_dashboard",
        name: "Data Table Dashboard",
        description: "Project dashboard with metric cards, filterable table, alerts and reusable status badge.",
        icon: "LayoutDashboard",
    },
    TemplateInfo {
        id: "settings_page",
        name: "Settings Page",
        description: "Tabbed settings screen with profile form, preference switches and security notice.",
        icon: "Settings",
    },
    TemplateInfo {
        id: "command_palette_modal",
        name: "Command Palette / Modal",
        description: "Spotlight search card with command list, keyboard hints, dialog, toast and popover triggers.",
        icon: "Command",
    },
    TemplateInfo {
        id: "form_validation",
        name: "Form + Validation",
        description: "Focused sign-up form with labelled inputs, agreement checkbox and loading submit state.",
        icon: "ClipboardCheck",
    },
    TemplateInfo {
        id: "sidebar_workspace",
        name: "Sidebar + Main Workspace",
        description: "App shell with navigation sidebar, metric cards, recent list and activity chart.",
        icon: "PanelLeft",
    },
    TemplateInfo {
        id: "card_grid",
        name: "Card Grid",
        description: "Responsive three-column template gallery using a grid layout hint.",
        icon: "LayoutGrid",
    },
];

/// A complete project blueprint produced by a starter template.
#[derive(Debug, Clone)]
pub struct TemplateProject {
    pub id: String,
    pub name: String,
    pub description: String,
    pub tokens: DesignTokens,
    pub viewport: ViewportSize,
    pub components: Vec<ComponentDoc>,
}

struct Builder {
    scope: u128,
    next: u128,
}

impl Builder {
    fn new(scope: u128) -> Self {
        Self { scope, next: 100 }
    }

    fn node(&mut self, kind: NodeKind, name: &str) -> Fx {
        let mut node = registry::default_node(kind, name);
        node.id = det_uuid(self.scope, self.next);
        self.next += 1;
        Fx { node }
    }

    fn component_id(&self, slot: u128) -> Uuid {
        det_uuid(self.scope, slot)
    }
}

struct Fx {
    node: Node,
}

impl From<Node> for Fx {
    fn from(node: Node) -> Self {
        Fx { node }
    }
}

impl Fx {
    fn props(&mut self, f: impl FnOnce(&mut Props)) -> &mut Self {
        f(&mut self.node.props);
        self
    }

    fn layout(&mut self, f: impl FnOnce(&mut Layout)) -> &mut Self {
        f(&mut self.node.layout);
        self
    }

    fn style(&mut self, f: impl FnOnce(&mut Style)) -> &mut Self {
        f(&mut self.node.style);
        self
    }

    fn child(&mut self, child: impl Into<Fx>) -> &mut Self {
        self.node.children.push(child.into().node);
        self
    }

    fn state(&mut self, state: UiState, value: StateOverride) -> &mut Self {
        self.node.state_overrides.insert(state, value);
        self
    }

    fn event(&mut self, event: &str, handler: &str) -> &mut Self {
        self.node.events.push(EventBinding {
            event: event.into(),
            handler: handler.into(),
        });
        self
    }

    fn binding(&mut self, prop: &str, variable: &str, var_type: StateVarType, initial: &str) -> &mut Self {
        self.node.state_bindings.push(StateBinding {
            prop: prop.into(),
            variable: variable.into(),
            var_type,
            initial: initial.into(),
        });
        self
    }

    fn into_node(self) -> Node {
        self.node
    }
}

fn screen_root(b: &mut Builder, direction: FlexDirection) -> Fx {
    let mut root = b.node(NodeKind::VStack, "root");
    root.layout(|l| {
        l.direction = direction;
        l.width = Dimension::Fill;
        l.height = Dimension::Fill;
        l.padding = Edges4::all("space.xl");
        l.gap = "space.lg".into();
        l.align_items = AlignItems::Start;
        if direction == FlexDirection::Row {
            l.padding = Edges4::all("0");
            l.gap = "0".into();
            l.align_items = AlignItems::Stretch;
        }
    });
    root.style(|s| {
        s.background = Some("bg.canvas".into());
        s.foreground = Some("fg.primary".into());
    });
    root
}

fn fill_width(fx: &mut Fx) -> &mut Fx {
    fx.layout(|l| l.width = Dimension::Fill)
}

fn row_between(b: &mut Builder, name: &str) -> Fx {
    let mut row = b.node(NodeKind::HStack, name);
    row.layout(|l| {
        l.justify_content = JustifyContent::Between;
        l.align_items = AlignItems::Center;
        l.width = Dimension::Fill;
    });
    row
}

fn stat_card(
    b: &mut Builder,
    name: &str,
    title: &str,
    value: &str,
    progress: f32,
    note: &str,
    icon: &str,
) -> Fx {
    let mut card = b.node(NodeKind::Card, name);
    card.props(|p| {
        p.title.clear();
        p.description.clear();
    });
    card.layout(|l| {
        l.padding = Edges4::all("space.md");
        l.gap = "space.sm".into();
        l.width = Dimension::Fill;
        l.flex_grow = 1.0;
        l.min_width = Some("160px".into());
    });
    let mut header = b.node(NodeKind::HStack, &format!("{name}_header"));
    header.layout(|l| {
        l.justify_content = JustifyContent::Between;
        l.align_items = AlignItems::Center;
        l.width = Dimension::Fill;
    });
    let mut title_node = b.node(NodeKind::Label, &format!("{name}_title"));
    title_node
        .props(|p| p.label = title.into())
        .style(|s| {
            s.foreground = Some("fg.muted".into());
            s.font_size = Some("font.sm".into());
        });
    header.child(title_node.into_node());
    let mut icon_node = b.node(NodeKind::Icon, &format!("{name}_icon"));
    icon_node.props(|p| {
        p.icon = Some(icon.into());
        p.size = Size::Sm;
        p.accessibility_label = title.into();
    });
    icon_node.style(|s| s.foreground = Some("accent.default".into()));
    header.child(icon_node.into_node());
    card.child(header.into_node());

    let mut value_node = b.node(NodeKind::Heading, &format!("{name}_value"));
    value_node.props(|p| {
        p.label = value.into();
        p.heading_level = 2;
    });
    card.child(value_node.into_node());

    let mut progress_node = b.node(NodeKind::Progress, &format!("{name}_progress"));
    progress_node.props(|p| p.progress = progress);
    progress_node.layout(|l| l.width = Dimension::Fill);
    card.child(progress_node.into_node());

    let mut note_node = b.node(NodeKind::Label, &format!("{name}_note"));
    note_node
        .props(|p| p.label = note.into())
        .style(|s| {
            s.foreground = Some("fg.muted".into());
            s.font_size = Some("font.xs".into());
        });
    card.child(note_node.into_node());
    card
}

fn button(b: &mut Builder, name: &str, label: &str, variant: &str, icon: Option<&str>) -> Fx {
    let mut fx = b.node(NodeKind::Button, name);
    fx.props(|p| {
        p.label = label.into();
        p.variant = variant.into();
        p.icon = icon.map(|s| s.to_string());
    });
    fx
}

// ---------------------------------------------------------------------------
// Template 1 — Data Table Dashboard (scope 2, includes reusable StatusBadge)
// ---------------------------------------------------------------------------

fn data_table_dashboard(scope: u128) -> Vec<ComponentDoc> {
    let mut b = Builder::new(scope);
    let badge_id = b.component_id(2);

    // Reusable StatusBadge component referenced from the dashboard header.
    let mut badge_root = b.node(NodeKind::Badge, "root");
    badge_root.props(|p| {
        p.label = "Status".into();
        p.variant = "success".into();
        p.icon = Some("CircleCheck".into());
        p.size = Size::Sm;
    });
    let mut badge_doc = ComponentDoc::new("StatusBadge", badge_root.into_node());
    badge_doc.id = badge_id;
    badge_doc.description = "Reusable status pill referenced by other components.".into();

    let mut root = screen_root(&mut b, FlexDirection::Column);

    // Header
    let mut header = row_between(&mut b, "dashboard_header");
    let mut titles = b.node(NodeKind::VStack, "header_titles");
    titles.layout(|l| l.gap = "space.xs".into());
    let mut title_row = b.node(NodeKind::HStack, "title_row");
    let mut heading = b.node(NodeKind::Heading, "dashboard_heading");
    heading.props(|p| {
        p.label = "Project dashboard".into();
        p.heading_level = 1;
    });
    title_row.child(heading.into_node());
    let mut live = b.node(NodeKind::Badge, "live_badge");
    live.props(|p| {
        p.label = "Live".into();
        p.variant = "success".into();
        p.size = Size::Sm;
    });
    title_row.child(live.into_node());
    titles.child(title_row.into_node());
    let mut subtitle = b.node(NodeKind::Label, "dashboard_subtitle");
    subtitle
        .props(|p| p.label = "Monitor deployments, owners and delivery progress across your workspace.".into())
        .style(|s| {
            s.foreground = Some("fg.muted".into());
            s.font_size = Some("font.sm".into());
        });
    titles.child(subtitle.into_node());
    header.child(titles.into_node());

    let mut actions = b.node(NodeKind::HStack, "header_actions");
    let mut badge_ref = b.node(NodeKind::ComponentRef, "status_badge_ref");
    badge_ref.props(|p| {
        p.label = "Workspace health".into();
        p.target_id = Some(badge_id);
        p.prop_overrides.insert("label".into(), "Operational".into());
    });
    actions.child(badge_ref.into_node());
    let mut refresh = button(&mut b, "refresh_button", "Refresh", "secondary", Some("RefreshCw"));
    refresh.binding("loading", "is_loading", StateVarType::Bool, "false");
    refresh.event("on_click", "on_refresh");
    actions.child(refresh.into_node());
    let mut new_project = button(&mut b, "new_project_button", "New project", "primary", Some("Plus"));
    new_project.event("on_click", "on_new_project");
    actions.child(new_project.into_node());
    header.child(actions.into_node());
    root.child(header.into_node());

    // Stats row
    let mut stats = b.node(NodeKind::HStack, "stats_row");
    stats.layout(|l| {
        l.width = Dimension::Fill;
        l.gap = "space.lg".into();
        l.align_items = AlignItems::Stretch;
    });
    for (name, title, value, progress, note, icon) in [
        ("active_projects_card", "Active projects", "12", 72.0, "3 added this month", "FolderKanban"),
        ("deployments_card", "Deployments", "48", 86.0, "Healthy across 4 regions", "Rocket"),
        ("review_time_card", "Avg. review time", "2.4h", 45.0, "18% faster than last sprint", "Timer"),
    ] {
        stats.child(stat_card(&mut b, name, title, value, progress, note, icon).into_node());
    }
    root.child(stats.into_node());

    // Projects table card
    let mut projects_card = b.node(NodeKind::Card, "projects_card");
    projects_card.props(|p| {
        p.title = "Projects".into();
        p.description = "Everything your team is shipping right now.".into();
    });
    projects_card.layout(|l| l.gap = "space.md".into());
    let mut toolbar = b.node(NodeKind::HStack, "table_toolbar");
    toolbar.layout(|l| {
        l.gap = "space.sm".into();
        l.align_items = AlignItems::Center;
        l.width = Dimension::Fill;
    });
    let mut search = b.node(NodeKind::Input, "project_search_input");
    search.props(|p| {
        p.label = "Search projects".into();
        p.placeholder = "Search by name or owner…".into();
        p.icon = Some("Search".into());
        p.clearable = true;
    });
    search.binding("value", "search_query", StateVarType::String, "");
    search.layout(|l| l.width = Dimension::Fixed(300.0));
    toolbar.child(search.into_node());
    let mut status_select = b.node(NodeKind::Select, "status_filter_select");
    status_select.props(|p| {
        p.label = "Status".into();
        p.options = vec![
            OptionItem::new("All statuses", "all"),
            OptionItem::new("Active", "active"),
            OptionItem::new("Paused", "paused"),
            OptionItem::new("Archived", "archived"),
        ];
        p.size = Size::Sm;
    });
    status_select.layout(|l| l.width = Dimension::Fixed(170.0));
    toolbar.child(status_select.into_node());
    let mut filter_button = b.node(NodeKind::IconButton, "filter_button");
    filter_button.props(|p| {
        p.icon = Some("ListFilter".into());
        p.variant = "outline".into();
        p.accessibility_label = "Advanced filters".into();
    });
    toolbar.child(filter_button.into_node());
    projects_card.child(toolbar.into_node());

    let mut table = b.node(NodeKind::Table, "projects_table");
    table.props(|p| {
        p.label = "Projects".into();
        p.columns = vec!["Project".into(), "Status".into(), "Owner".into(), "Progress".into()];
        p.rows = vec![
            vec!["Atlas UI".into(), "Active".into(), "Ada Lovelace".into(), "82%".into()],
            vec!["Forge Studio".into(), "Active".into(), "Grace Hopper".into(), "64%".into()],
            vec!["Token Bridge".into(), "Paused".into(), "Alan Turing".into(), "38%".into()],
            vec!["Preview Sandbox".into(), "Active".into(), "Katherine Johnson".into(), "91%".into()],
            vec!["Docs Site".into(), "Archived".into(), "Margaret Hamilton".into(), "100%".into()],
            vec!["Design Lint".into(), "Active".into(), "Barbara Liskov".into(), "57%".into()],
        ];
        p.sortable = true;
        p.striped = true;
        p.multi_select = true;
    });
    table.layout(|l| l.width = Dimension::Fill);
    projects_card.child(table.into_node());
    root.child(projects_card.into_node());

    // Status alerts
    let mut status_row = b.node(NodeKind::HStack, "status_row");
    status_row.layout(|l| {
        l.width = Dimension::Fill;
        l.gap = "space.lg".into();
        l.align_items = AlignItems::Stretch;
    });
    let mut alert_ok = b.node(NodeKind::Alert, "systems_alert");
    alert_ok.props(|p| {
        p.variant = "success".into();
        p.title = "All systems operational".into();
        p.label = "The latest gpui-kit 1.1.0 preview passed every check.".into();
        p.icon = Some("CircleCheck".into());
    });
    alert_ok.layout(|l| l.width = Dimension::Fill);
    status_row.child(alert_ok.into_node());
    let mut alert_review = b.node(NodeKind::Alert, "reviews_alert");
    alert_review.props(|p| {
        p.variant = "warning".into();
        p.title = "2 reviews waiting".into();
        p.label = "Two pull requests are ready for your feedback.".into();
        p.icon = Some("Clock".into());
    });
    alert_review.layout(|l| l.width = Dimension::Fill);
    status_row.child(alert_review.into_node());
    root.child(status_row.into_node());

    // Footer
    let mut footer = row_between(&mut b, "dashboard_footer");
    let mut tip = b.node(NodeKind::Label, "footer_tip");
    tip.props(|p| {
        p.label = "Tip: switch to Interactive mode to search, sort and select table rows.".into();
    })
    .style(|s| {
        s.foreground = Some("fg.muted".into());
        s.font_size = Some("font.sm".into());
    });
    footer.child(tip.into_node());
    let mut export = button(&mut b, "export_button", "Export Rust", "outline", Some("FileCode"));
    export.event("on_click", "on_export");
    footer.child(export.into_node());
    root.child(footer.into_node());

    let mut dashboard = ComponentDoc::new("Dashboard", root.into_node());
    dashboard.id = b.component_id(1);
    dashboard.description = "Project dashboard with metrics, data table and reusable status badge.".into();
    dashboard.state_vars = vec![
        StateVar {
            name: "is_loading".into(),
            var_type: StateVarType::Bool,
            initial: "false".into(),
        },
        StateVar {
            name: "search_query".into(),
            var_type: StateVarType::String,
            initial: String::new(),
        },
    ];
    vec![dashboard, badge_doc]
}

// ---------------------------------------------------------------------------
// Template 2 — Settings Page
// ---------------------------------------------------------------------------

fn settings_page(scope: u128) -> Vec<ComponentDoc> {
    let mut b = Builder::new(scope);
    let mut root = screen_root(&mut b, FlexDirection::Column);

    let mut header = row_between(&mut b, "page_header");
    let mut titles = b.node(NodeKind::VStack, "page_titles");
    titles.layout(|l| l.gap = "space.xs".into());
    let mut heading = b.node(NodeKind::Heading, "page_heading");
    heading.props(|p| {
        p.label = "Settings".into();
        p.heading_level = 1;
    });
    titles.child(heading.into_node());
    let mut subtitle = b.node(NodeKind::Label, "page_subtitle");
    subtitle
        .props(|p| p.label = "Manage workspace preferences, appearance and notifications.".into())
        .style(|s| {
            s.foreground = Some("fg.muted".into());
            s.font_size = Some("font.sm".into());
        });
    titles.child(subtitle.into_node());
    header.child(titles.into_node());

    let mut actions = b.node(NodeKind::HStack, "page_actions");
    actions.child(button(&mut b, "cancel_button", "Cancel", "ghost", None).into_node());
    let mut save = button(&mut b, "save_button", "Save changes", "primary", Some("Check"));
    save.event("on_click", "on_save_click");
    actions.child(save.into_node());
    header.child(actions.into_node());
    root.child(header.into_node());

    let mut tabs = b.node(NodeKind::TabBar, "settings_tabs");
    tabs.props(|p| {
        p.label = "Settings sections".into();
        p.options = vec![
            OptionItem::new("General", "general"),
            OptionItem::new("Appearance", "appearance"),
            OptionItem::new("Notifications", "notifications"),
            OptionItem::new("Billing", "billing"),
        ];
    });
    tabs.layout(|l| l.width = Dimension::Fill);
    root.child(tabs.into_node());

    // Profile card
    let mut profile = b.node(NodeKind::Card, "profile_card");
    profile.props(|p| {
        p.title = "Profile".into();
        p.description = "This information appears on your public workspace profile.".into();
    });
    let mut identity = b.node(NodeKind::HStack, "identity_row");
    identity.layout(|l| {
        l.gap = "space.md".into();
        l.align_items = AlignItems::Center;
    });
    let mut avatar = b.node(NodeKind::Avatar, "avatar_user");
    avatar.props(|p| p.label = "Ada Lovelace".into());
    identity.child(avatar.into_node());
    let mut identity_text = b.node(NodeKind::VStack, "identity_text");
    identity_text.layout(|l| l.gap = "space.xs".into());
    let mut full_name = b.node(NodeKind::Label, "identity_name");
    full_name
        .props(|p| p.label = "Ada Lovelace".into())
        .style(|s| s.font_weight = Some(600));
    identity_text.child(full_name.into_node());
    let mut email = b.node(NodeKind::Label, "identity_email");
    email
        .props(|p| p.label = "ada@example.com".into())
        .style(|s| {
            s.foreground = Some("fg.muted".into());
            s.font_size = Some("font.sm".into());
        });
    identity_text.child(email.into_node());
    identity.child(identity_text.into_node());
    profile.child(identity.into_node());

    let mut fields_row = b.node(NodeKind::HStack, "fields_row");
    fields_row.layout(|l| {
        l.gap = "space.md".into();
        l.align_items = AlignItems::Start;
        l.width = Dimension::Fill;
    });
    let mut name_input = b.node(NodeKind::Input, "display_name_input");
    name_input.props(|p| {
        p.label = "Display name".into();
        p.value = "Ada Lovelace".into();
        p.placeholder = "Your display name".into();
        p.icon = Some("User".into());
        p.clearable = true;
    });
    fill_width(&mut name_input);
    fields_row.child(name_input.into_node());
    let mut email_input = b.node(NodeKind::Input, "email_input");
    email_input.props(|p| {
        p.label = "Work email".into();
        p.value = "ada@example.com".into();
        p.placeholder = "you@company.com".into();
        p.icon = Some("Mail".into());
        p.clearable = true;
    });
    fill_width(&mut email_input);
    fields_row.child(email_input.into_node());
    profile.child(fields_row.into_node());

    let mut bio = b.node(NodeKind::Textarea, "bio_textarea");
    bio.props(|p| {
        p.label = "Bio".into();
        p.value = "Mathematician, programmer, and writer of the first algorithm intended for a computing machine.".into();
        p.placeholder = "Tell us about yourself".into();
    });
    bio.layout(|l| {
        l.width = Dimension::Fill;
        l.height = Dimension::Fixed(88.0);
    });
    profile.child(bio.into_node());
    root.child(profile.into_node());

    // Preferences card
    let mut prefs = b.node(NodeKind::Card, "preferences_card");
    prefs.props(|p| {
        p.title = "Preferences".into();
        p.description = "Control how GPUI Forge notifies you and how the editor behaves.".into();
    });
    let mut switch_email = b.node(NodeKind::Switch, "email_notifications_switch");
    switch_email.props(|p| {
        p.label = "Email notifications".into();
        p.checked = true;
    });
    prefs.child(switch_email.into_node());
    let mut switch_digest = b.node(NodeKind::Switch, "weekly_digest_switch");
    switch_digest.props(|p| p.label = "Weekly digest".into());
    prefs.child(switch_digest.into_node());
    let mut checkbox_beta = b.node(NodeKind::Checkbox, "experimental_checkbox");
    checkbox_beta.props(|p| p.label = "Enable experimental features".into());
    prefs.child(checkbox_beta.into_node());
    let mut divider = b.node(NodeKind::Divider, "preferences_divider");
    divider.layout(|l| {
        l.width = Dimension::Fill;
        l.height = Dimension::Fixed(16.0);
    });
    prefs.child(divider.into_node());

    let mut selects = b.node(NodeKind::HStack, "selects_row");
    selects.layout(|l| {
        l.gap = "space.md".into();
        l.align_items = AlignItems::Start;
        l.width = Dimension::Fill;
    });
    let mut language = b.node(NodeKind::Select, "language_select");
    language.props(|p| {
        p.label = "Language".into();
        p.options = vec![
            OptionItem::new("English", "en"),
            OptionItem::new("Français", "fr"),
            OptionItem::new("Deutsch", "de"),
            OptionItem::new("Español", "es"),
        ];
    });
    fill_width(&mut language);
    selects.child(language.into_node());
    let mut timezone = b.node(NodeKind::Select, "timezone_select");
    timezone.props(|p| {
        p.label = "Time zone".into();
        p.options = vec![
            OptionItem::new("UTC", "utc"),
            OptionItem::new("Europe / London", "london"),
            OptionItem::new("America / New York", "ny"),
            OptionItem::new("Asia / Tokyo", "tokyo"),
        ];
        p.selected_index = 1;
    });
    fill_width(&mut timezone);
    selects.child(timezone.into_node());
    let mut density = b.node(NodeKind::Select, "density_select");
    density.props(|p| {
        p.label = "Density".into();
        p.options = vec![
            OptionItem::new("Comfortable", "comfortable"),
            OptionItem::new("Compact", "compact"),
        ];
    });
    fill_width(&mut density);
    selects.child(density.into_node());
    prefs.child(selects.into_node());
    root.child(prefs.into_node());

    let mut alert = b.node(NodeKind::Alert, "security_alert");
    alert.props(|p| {
        p.variant = "warning".into();
        p.title = "Two-factor authentication is off".into();
        p.label = "Add a second factor to keep your workspace secure.".into();
        p.icon = Some("ShieldAlert".into());
    });
    alert.layout(|l| l.width = Dimension::Fill);
    root.child(alert.into_node());

    let mut footer = row_between(&mut b, "footer_row");
    footer.child(button(&mut b, "delete_account_button", "Delete account", "outline", Some("Trash")).into_node());
    let mut note = b.node(NodeKind::Label, "footer_note");
    note.props(|p| p.label = "Last saved just now".into())
        .style(|s| {
            s.foreground = Some("fg.muted".into());
            s.font_size = Some("font.sm".into());
        });
    footer.child(note.into_node());
    root.child(footer.into_node());

    let mut doc = ComponentDoc::new("SettingsPanel", root.into_node());
    doc.id = b.component_id(1);
    doc.description = "Workspace settings screen with profile, preferences and security sections.".into();
    vec![doc]
}

// ---------------------------------------------------------------------------
// Template 3 — Command Palette / Modal
// ---------------------------------------------------------------------------

fn command_palette_modal(scope: u128) -> Vec<ComponentDoc> {
    let mut b = Builder::new(scope);
    let mut root = screen_root(&mut b, FlexDirection::Column);
    root.layout(|l| {
        l.align_items = AlignItems::Center;
        l.justify_content = JustifyContent::Center;
        l.gap = "space.lg".into();
    });

    let mut card = b.node(NodeKind::Card, "palette_card");
    card.props(|p| {
        p.title.clear();
        p.description.clear();
    });
    card.layout(|l| {
        l.width = Dimension::Fixed(560.0);
        l.padding = Edges4::all("space.lg");
        l.gap = "space.md".into();
    });
    let mut search = b.node(NodeKind::Input, "command_search_input");
    search.props(|p| {
        p.label = "Command search".into();
        p.placeholder = "Type a command or search…".into();
        p.icon = Some("Search".into());
        p.clearable = true;
    });
    fill_width(&mut search);
    card.child(search.into_node());

    let mut section_label = b.node(NodeKind::Label, "commands_label");
    section_label
        .props(|p| p.label = "SUGGESTIONS".into())
        .style(|s| {
            s.font_size = Some("font.xs".into());
            s.font_weight = Some(600);
            s.foreground = Some("fg.muted".into());
        });
    card.child(section_label.into_node());

    let mut list = b.node(NodeKind::List, "command_list");
    list.props(|p| {
        p.label = "Commands".into();
        p.items = vec![
            "Open Settings".into(),
            "Toggle Theme".into(),
            "Export Component".into(),
            "New Component".into(),
            "Insert Table".into(),
            "Run Sandbox Check".into(),
        ];
    });
    fill_width(&mut list);
    card.child(list.into_node());

    let mut divider = b.node(NodeKind::Divider, "palette_divider");
    divider.layout(|l| {
        l.width = Dimension::Fill;
        l.height = Dimension::Fixed(12.0);
    });
    card.child(divider.into_node());

    let mut footer = row_between(&mut b, "palette_footer");
    let mut hints = b.node(NodeKind::HStack, "palette_hints");
    hints.layout(|l| l.gap = "space.xs".into());
    for (name, label) in [("hint_enter", "Enter"), ("hint_esc", "Esc")] {
        let mut badge = b.node(NodeKind::Badge, name);
        badge.props(|p| {
            p.label = label.into();
            p.variant = "secondary".into();
            p.size = Size::Xs;
        });
        hints.child(badge.into_node());
        let text = if label == "Enter" { "to run" } else { "to close" };
        let mut hint_label = b.node(NodeKind::Label, &format!("{name}_label"));
        hint_label
            .props(|p| p.label = text.into())
            .style(|s| {
                s.font_size = Some("font.xs".into());
                s.foreground = Some("fg.muted".into());
            });
        hints.child(hint_label.into_node());
    }
    footer.child(hints.into_node());

    let mut footer_actions = b.node(NodeKind::HStack, "palette_actions");
    footer_actions.layout(|l| l.gap = "space.sm".into());
    let mut settings_button = button(&mut b, "open_settings_button", "Open settings", "ghost", Some("Settings"));
    settings_button.props(|p| p.size = Size::Sm);
    footer_actions.child(settings_button.into_node());
    let mut run_button = button(&mut b, "run_command_button", "Run command", "primary", Some("CornerDownLeft"));
    run_button.props(|p| p.size = Size::Sm);
    run_button.event("on_click", "on_run_command");
    footer_actions.child(run_button.into_node());
    footer.child(footer_actions.into_node());
    card.child(footer.into_node());
    root.child(card.into_node());

    let mut dialog = b.node(NodeKind::Dialog, "delete_dialog");
    dialog.props(|p| {
        p.title = "Delete component?".into();
        p.label = "SettingsPanel and its generated files will be moved to the project history.".into();
        p.description = "You can restore an earlier snapshot from .gpui-forge/history.".into();
        p.trigger_label = "Open dialog".into();
        p.icon = Some("TriangleAlert".into());
    });
    root.child(dialog.into_node());

    let mut notification = b.node(NodeKind::Notification, "export_notification");
    notification.props(|p| {
        p.variant = "success".into();
        p.title = "Export complete".into();
        p.label = "The Rust module was written to src/generated/command_palette_modal.rs.".into();
        p.trigger_label = "Show notification".into();
        p.icon = Some("Bell".into());
    });
    root.child(notification.into_node());

    let mut popover = b.node(NodeKind::Popover, "quick_popover");
    popover.props(|p| {
        p.title = "Quick tips".into();
        p.label = "Use Ctrl+K anywhere in the studio to jump to a command or component.".into();
        p.trigger_label = "Open popover".into();
        p.icon = Some("Info".into());
    });
    root.child(popover.into_node());

    let mut doc = ComponentDoc::new("CommandPaletteModal", root.into_node());
    doc.id = b.component_id(1);
    doc.description = "Command palette overlay with dialog, notification and popover triggers.".into();
    vec![doc]
}

// ---------------------------------------------------------------------------
// Template 4 — Form + Validation
// ---------------------------------------------------------------------------

fn form_validation(scope: u128) -> Vec<ComponentDoc> {
    let mut b = Builder::new(scope);
    let mut root = screen_root(&mut b, FlexDirection::Column);
    root.layout(|l| {
        l.align_items = AlignItems::Center;
        l.justify_content = JustifyContent::Center;
    });

    let mut card = b.node(NodeKind::Card, "signup_card");
    card.props(|p| {
        p.title = "Create your account".into();
        p.description = "Start designing native GPUI components in minutes.".into();
    });
    card.layout(|l| {
        l.width = Dimension::Fixed(480.0);
        l.padding = Edges4::all("space.xl");
        l.gap = "space.md".into();
    });

    let mut fields = b.node(NodeKind::VStack, "form_fields");
    fill_width(&mut fields);
    fields.layout(|l| l.gap = "space.md".into());

    for (name, label, placeholder, icon, password) in [
        ("full_name_input", "Full name", "Ada Lovelace", Some("User"), false),
        ("work_email_input", "Work email", "ada@example.com", Some("Mail"), false),
        ("password_input", "Password", "At least 12 characters", None, true),
        ("confirm_password_input", "Confirm password", "Repeat your password", None, true),
    ] {
        let mut input = b.node(NodeKind::Input, name);
        input.props(|p| {
            p.label = label.into();
            p.placeholder = placeholder.into();
            p.icon = icon.map(|s| s.to_string());
            p.password = password;
            p.clearable = !password;
        });
        fill_width(&mut input);
        fields.child(input.into_node());
    }

    let mut terms = b.node(NodeKind::Checkbox, "terms_checkbox");
    terms.props(|p| {
        p.label = "I agree to the Terms of Service and Privacy Policy".into();
        p.checked = true;
    });
    fields.child(terms.into_node());

    let mut hint = b.node(NodeKind::Alert, "password_alert");
    hint.props(|p| {
        p.variant = "info".into();
        p.title = "Password requirements".into();
        p.label = "Use 12+ characters with a mix of letters, numbers and symbols.".into();
        p.icon = Some("Info".into());
    });
    fill_width(&mut hint);
    fields.child(hint.into_node());

    let mut buttons = row_between(&mut b, "form_buttons");
    buttons.layout(|l| l.gap = "space.sm".into());
    buttons.child(button(&mut b, "signin_button", "Sign in instead", "ghost", None).into_node());
    let mut submit = button(&mut b, "submit_button", "Create account", "primary", Some("ArrowRight"));
    submit.binding("loading", "is_submitting", StateVarType::Bool, "false");
    submit.event("on_click", "on_submit");
    submit.state(
        UiState::Loading,
        StateOverride {
            text_override: Some("Creating account…".into()),
            ..Default::default()
        },
    );
    submit.state(
        UiState::Disabled,
        StateOverride {
            opacity: Some(0.5),
            ..Default::default()
        },
    );
    buttons.child(submit.into_node());
    fields.child(buttons.into_node());

    let mut footnote = b.node(NodeKind::Label, "form_footnote");
    footnote
        .props(|p| {
            p.label = "Already have an account? Sign in".into();
            p.size = Size::Sm;
        })
        .style(|s| {
            s.foreground = Some("fg.muted".into());
            s.text_align = Some(TextAlign::Center);
        });
    fill_width(&mut footnote);
    fields.child(footnote.into_node());
    card.child(fields.into_node());
    root.child(card.into_node());

    let mut doc = ComponentDoc::new("SignUpForm", root.into_node());
    doc.id = b.component_id(1);
    doc.description = "Focused sign-up form with validation hint and loading submit state.".into();
    doc.state_vars = vec![
        StateVar {
            name: "is_submitting".into(),
            var_type: StateVarType::Bool,
            initial: "false".into(),
        },
        StateVar {
            name: "email".into(),
            var_type: StateVarType::String,
            initial: String::new(),
        },
    ];
    vec![doc]
}

// ---------------------------------------------------------------------------
// Template 5 — Sidebar + Main Workspace
// ---------------------------------------------------------------------------

fn sidebar_workspace(scope: u128) -> Vec<ComponentDoc> {
    let mut b = Builder::new(scope);
    let mut root = screen_root(&mut b, FlexDirection::Row);

    let mut sidebar = b.node(NodeKind::VStack, "sidebar");
    sidebar.layout(|l| {
        l.width = Dimension::Fixed(240.0);
        l.height = Dimension::Fill;
        l.padding = Edges4::all("space.lg");
        l.gap = "space.sm".into();
        l.direction = FlexDirection::Column;
    });
    sidebar.style(|s| {
        s.background = Some("bg.surface".into());
        s.border_color = Some("border.default".into());
        s.border_width = 1.0;
    });

    let mut brand = b.node(NodeKind::HStack, "sidebar_brand");
    fill_width(&mut brand);
    let mut brand_icon = b.node(NodeKind::Icon, "brand_icon");
    brand_icon.props(|p| {
        p.icon = Some("Box".into());
        p.size = Size::Lg;
        p.accessibility_label = "GPUI Forge".into();
    });
    brand_icon.style(|s| s.foreground = Some("accent.default".into()));
    brand.child(brand_icon.into_node());
    let mut brand_title = b.node(NodeKind::Heading, "brand_title");
    brand_title.props(|p| {
        p.label = "Forge Workspace".into();
        p.heading_level = 3;
    });
    brand.child(brand_title.into_node());
    sidebar.child(brand.into_node());

    let mut divider = b.node(NodeKind::Divider, "sidebar_divider");
    divider.layout(|l| {
        l.width = Dimension::Fill;
        l.height = Dimension::Fixed(12.0);
    });
    sidebar.child(divider.into_node());

    let mut nav = b.node(NodeKind::List, "sidebar_nav");
    nav.props(|p| {
        p.label = "Workspace navigation".into();
        p.items = vec![
            "Overview".into(),
            "Components".into(),
            "Design tokens".into(),
            "Templates".into(),
            "Deployments".into(),
            "Settings".into(),
        ];
    });
    fill_width(&mut nav);
    sidebar.child(nav.into_node());

    let mut spacer = b.node(NodeKind::Box, "sidebar_spacer");
    spacer.layout(|l| {
        l.width = Dimension::Fill;
        l.height = Dimension::Fill;
    });
    sidebar.child(spacer.into_node());

    let mut storage = b.node(NodeKind::Card, "storage_card");
    storage.props(|p| {
        p.title.clear();
        p.description.clear();
    });
    storage.layout(|l| {
        l.padding = Edges4::all("space.md");
        l.gap = "space.sm".into();
        l.width = Dimension::Fill;
    });
    let mut storage_heading = b.node(NodeKind::Label, "storage_heading");
    storage_heading
        .props(|p| p.label = "Workspace storage".into())
        .style(|s| s.font_weight = Some(600));
    storage.child(storage_heading.into_node());
    let mut storage_progress = b.node(NodeKind::Progress, "storage_progress");
    storage_progress.props(|p| p.progress = 68.0);
    fill_width(&mut storage_progress);
    storage.child(storage_progress.into_node());
    let mut storage_note = b.node(NodeKind::Label, "storage_note");
    storage_note
        .props(|p| {
            p.label = "6.8 GB of 10 GB used".into();
            p.size = Size::Xs;
        })
        .style(|s| s.foreground = Some("fg.muted".into()));
    storage.child(storage_note.into_node());
    sidebar.child(storage.into_node());

    let mut user_row = b.node(NodeKind::HStack, "user_row");
    fill_width(&mut user_row);
    let mut user_avatar = b.node(NodeKind::Avatar, "user_avatar");
    user_avatar.props(|p| {
        p.label = "Ada Lovelace".into();
        p.size = Size::Sm;
    });
    user_row.child(user_avatar.into_node());
    let mut user_meta = b.node(NodeKind::VStack, "user_meta");
    user_meta.layout(|l| l.gap = "0".into());
    let mut user_name = b.node(NodeKind::Label, "user_name");
    user_name
        .props(|p| {
            p.label = "Ada Lovelace".into();
            p.size = Size::Sm;
        })
        .style(|s| s.font_weight = Some(600));
    user_meta.child(user_name.into_node());
    let mut user_plan = b.node(NodeKind::Label, "user_plan");
    user_plan
        .props(|p| {
            p.label = "Pro workspace".into();
            p.size = Size::Xs;
        })
        .style(|s| s.foreground = Some("fg.muted".into()));
    user_meta.child(user_plan.into_node());
    user_row.child(user_meta.into_node());
    sidebar.child(user_row.into_node());
    root.child(sidebar.into_node());

    // Main content
    let mut main = b.node(NodeKind::VStack, "main_content");
    main.layout(|l| {
        l.width = Dimension::Fill;
        l.height = Dimension::Fill;
        l.flex_grow = 1.0;
        l.min_width = Some("0".into());
        l.padding = Edges4::all("space.xl");
        l.gap = "space.lg".into();
        l.direction = FlexDirection::Column;
    });

    let mut main_header = row_between(&mut b, "main_header");
    let mut main_titles = b.node(NodeKind::VStack, "main_titles");
    main_titles.layout(|l| l.gap = "space.xs".into());
    let mut main_heading = b.node(NodeKind::Heading, "main_heading");
    main_heading.props(|p| {
        p.label = "Overview".into();
        p.heading_level = 1;
    });
    main_titles.child(main_heading.into_node());
    let mut main_subtitle = b.node(NodeKind::Label, "main_subtitle");
    main_subtitle
        .props(|p| p.label = "Build reusable native UI with live gpui-kit previews.".into())
        .style(|s| {
            s.foreground = Some("fg.muted".into());
            s.font_size = Some("font.sm".into());
        });
    main_titles.child(main_subtitle.into_node());
    main_header.child(main_titles.into_node());

    let mut main_actions = b.node(NodeKind::HStack, "main_actions");
    let mut new_button = button(&mut b, "new_component_button", "New component", "primary", Some("Plus"));
    new_button.event("on_click", "on_new_component");
    main_actions.child(new_button.into_node());
    main_actions.child(button(&mut b, "invite_button", "Invite", "outline", Some("UserPlus")).into_node());
    main_header.child(main_actions.into_node());
    main.child(main_header.into_node());

    let mut stats = b.node(NodeKind::HStack, "workspace_stats");
    stats.layout(|l| {
        l.width = Dimension::Fill;
        l.gap = "space.lg".into();
        l.align_items = AlignItems::Stretch;
    });
    for (name, title, value, progress, note, icon) in [
        ("components_stat_card", "Components", "24", 80.0, "4 reusable", "Component"),
        ("presets_stat_card", "Token presets", "4", 100.0, "Light & dark", "Palette"),
        ("exports_stat_card", "Rust exports", "18", 62.0, "All compiling", "FileCode"),
    ] {
        stats.child(stat_card(&mut b, name, title, value, progress, note, icon).into_node());
    }
    main.child(stats.into_node());

    let mut recent_card = b.node(NodeKind::Card, "recent_card");
    recent_card.props(|p| {
        p.title = "Recent components".into();
        p.description = "Pick up where you left off.".into();
    });
    recent_card.layout(|l| l.gap = "space.md".into());
    let mut recent_list = b.node(NodeKind::List, "recent_list");
    recent_list.props(|p| {
        p.label = "Recent components".into();
        p.items = vec![
            "SettingsPanel".into(),
            "Dashboard".into(),
            "SignUpForm".into(),
            "CommandPaletteModal".into(),
        ];
    });
    fill_width(&mut recent_list);
    recent_card.child(recent_list.into_node());
    let mut recent_actions = b.node(NodeKind::HStack, "recent_actions");
    recent_actions.layout(|l| l.justify_content = JustifyContent::End);
    let mut open_selected = button(&mut b, "open_selected_button", "Open selected", "secondary", Some("ArrowRight"));
    open_selected.props(|p| p.size = Size::Sm);
    recent_actions.child(open_selected.into_node());
    recent_card.child(recent_actions.into_node());
    main.child(recent_card.into_node());

    let mut chart = b.node(NodeKind::Chart, "preview_sessions_chart");
    chart.props(|p| {
        p.title = "Preview sessions".into();
        p.description = "Last 7 days".into();
        p.chart_kind = "area".into();
        p.chart_values = vec![18.0, 26.0, 22.0, 34.0, 31.0, 44.0, 39.0];
        p.chart_labels = vec![
            "Mon".into(),
            "Tue".into(),
            "Wed".into(),
            "Thu".into(),
            "Fri".into(),
            "Sat".into(),
            "Sun".into(),
        ];
    });
    chart.layout(|l| {
        l.width = Dimension::Fill;
        l.height = Dimension::Fixed(200.0);
    });
    main.child(chart.into_node());
    root.child(main.into_node());

    let mut doc = ComponentDoc::new("SidebarWorkspace", root.into_node());
    doc.id = b.component_id(1);
    doc.description = "App shell with navigation sidebar, metrics, recent list and activity chart.".into();
    vec![doc]
}

// ---------------------------------------------------------------------------
// Template 6 — Card Grid
// ---------------------------------------------------------------------------

fn card_grid(scope: u128) -> Vec<ComponentDoc> {
    let mut b = Builder::new(scope);
    let mut root = screen_root(&mut b, FlexDirection::Column);

    let mut header = row_between(&mut b, "templates_header");
    let mut titles = b.node(NodeKind::VStack, "templates_titles");
    titles.layout(|l| l.gap = "space.xs".into());
    let mut heading = b.node(NodeKind::Heading, "templates_heading");
    heading.props(|p| {
        p.label = "Starter templates".into();
        p.heading_level = 1;
    });
    titles.child(heading.into_node());
    let mut subtitle = b.node(NodeKind::Label, "templates_subtitle");
    subtitle
        .props(|p| p.label = "Six production-ready layouts to kick off your next screen.".into())
        .style(|s| {
            s.foreground = Some("fg.muted".into());
            s.font_size = Some("font.sm".into());
        });
    titles.child(subtitle.into_node());
    header.child(titles.into_node());

    let mut actions = b.node(NodeKind::HStack, "templates_actions");
    let mut category = b.node(NodeKind::Select, "category_select");
    category.props(|p| {
        p.label = "Category".into();
        p.size = Size::Sm;
        p.options = vec![
            OptionItem::new("All templates", "all"),
            OptionItem::new("Dashboards", "dashboards"),
            OptionItem::new("Forms", "forms"),
            OptionItem::new("Overlays", "overlays"),
        ];
    });
    category.layout(|l| l.width = Dimension::Fixed(180.0));
    actions.child(category.into_node());
    actions.child(button(&mut b, "browse_button", "Browse all", "outline", Some("LayoutGrid")).into_node());
    header.child(actions.into_node());
    root.child(header.into_node());

    let mut grid = b.node(NodeKind::Box, "template_grid");
    grid.layout(|l| {
        l.direction = FlexDirection::Row;
        l.grid_columns = Some(3);
        l.gap = "space.lg".into();
        l.width = Dimension::Fill;
        l.wrap = true;
    });

    let entries = [
        ("template_settings_card", "Settings Page", "Tabbed settings with profile fields, switches and security notice.", "Settings", "Free"),
        ("template_dashboard_card", "Data Table Dashboard", "Metric cards, filterable table and system status alerts.", "ChartColumn", "Free"),
        ("template_palette_card", "Command Palette / Modal", "Spotlight command search with dialog, toast and popover.", "Command", "Pro"),
        ("template_form_card", "Form + Validation", "Focused sign-up form with inline validation hints.", "ClipboardCheck", "Free"),
        ("template_workspace_card", "Sidebar Workspace", "Navigation sidebar with metrics, list and activity chart.", "PanelLeft", "Pro"),
        ("template_grid_card", "Card Grid", "Responsive three-column gallery using a grid layout hint.", "LayoutGrid", "Free"),
    ];
    for (name, title, desc, icon, tier) in entries {
        let mut card = b.node(NodeKind::Card, name);
        card.props(|p| {
            p.title.clear();
            p.description.clear();
        });
        card.layout(|l| {
            l.padding = Edges4::all("space.lg");
            l.gap = "space.md".into();
            l.width = Dimension::Fill;
            l.direction = FlexDirection::Column;
        });
        let mut top = row_between(&mut b, &format!("{name}_top"));
        let mut icon_node = b.node(NodeKind::Icon, &format!("{name}_icon"));
        icon_node.props(|p| {
            p.icon = Some(icon.into());
            p.size = Size::Lg;
            p.accessibility_label = title.into();
        });
        icon_node.style(|s| s.foreground = Some("accent.default".into()));
        top.child(icon_node.into_node());
        let mut tier_badge = b.node(NodeKind::Badge, &format!("{name}_tier"));
        tier_badge.props(|p| {
            p.label = tier.into();
            p.variant = if tier == "Pro" { "warning".into() } else { "success".into() };
            p.size = Size::Sm;
        });
        top.child(tier_badge.into_node());
        card.child(top.into_node());

        let mut card_title = b.node(NodeKind::Heading, &format!("{name}_title"));
        card_title.props(|p| {
            p.label = title.into();
            p.heading_level = 3;
        });
        card.child(card_title.into_node());
        let mut card_desc = b.node(NodeKind::Label, &format!("{name}_description"));
        card_desc
            .props(|p| p.label = desc.into())
            .style(|s| {
                s.foreground = Some("fg.muted".into());
                s.font_size = Some("font.sm".into());
            });
        card.child(card_desc.into_node());
        let mut use_template = button(&mut b, &format!("{name}_action"), "Use template", "outline", Some("ArrowRight"));
        use_template.props(|p| p.size = Size::Sm);
        use_template.event("on_click", "on_use_template");
        card.child(use_template.into_node());
        grid.child(card.into_node());
    }
    root.child(grid.into_node());

    let mut doc = ComponentDoc::new("CardGrid", root.into_node());
    doc.id = b.component_id(1);
    doc.description = "Responsive three-column template gallery using a grid layout hint.".into();
    vec![doc]
}

/// Build the component documents and tokens for a starter template id.
pub fn build_template(id: &str) -> Option<TemplateProject> {
    let (tokens, name, description, components) = match id {
        "data_table_dashboard" => (
            tokens::neutral_mono(),
            "GPUI Forge Starter",
            "Sample dashboard with metrics, data table, alerts and a reusable status badge.",
            data_table_dashboard(2),
        ),
        "settings_page" => (
            tokens::shadcn_slate(),
            "Settings Panel",
            "Tabbed settings screen starter.",
            settings_page(1),
        ),
        "command_palette_modal" => (
            tokens::high_contrast_dev(),
            "Command Palette",
            "Spotlight command palette starter.",
            command_palette_modal(3),
        ),
        "form_validation" => (
            tokens::warm_editorial(),
            "Sign Up Form",
            "Focused sign-up form starter.",
            form_validation(4),
        ),
        "sidebar_workspace" => (
            tokens::compact_windows_utility(),
            "Sidebar Workspace",
            "Sidebar plus main workspace starter.",
            sidebar_workspace(5),
        ),
        "card_grid" => (
            tokens::warm_editorial(),
            "Card Grid",
            "Template gallery grid starter.",
            card_grid(6),
        ),
        _ => return None,
    };
    Some(TemplateProject {
        id: id.to_string(),
        name: name.to_string(),
        description: description.to_string(),
        tokens,
        viewport: ViewportSize::default(),
        components,
    })
}

/// The project loaded when the app starts or when "New sample project" is chosen.
pub fn default_project() -> TemplateProject {
    build_template("data_table_dashboard").expect("default template exists")
}

/// Build a reusable StatusBadge component with the given scope (for adding to an
/// existing project).
pub fn reusable_badge_component(scope: u128) -> ComponentDoc {
    let mut b = Builder::new(scope);
    let mut root = b.node(NodeKind::Badge, "root");
    root.props(|p| {
        p.label = "Status".into();
        p.variant = "success".into();
        p.icon = Some("CircleCheck".into());
        p.size = Size::Sm;
    });
    let mut doc = ComponentDoc::new("StatusBadge", root.into_node());
    doc.id = b.component_id(1);
    doc.description = "Reusable status pill referenced by other components.".into();
    doc
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validate::{error_count, validate_project, warning_count};

    fn all_icon_refs(doc: &ComponentDoc) -> Vec<String> {
        let mut icons = Vec::new();
        doc.root.walk(&mut |node, _| {
            if let Some(icon) = &node.props.icon {
                icons.push(icon.clone());
            }
            for over in node.state_overrides.values() {
                if let Some(icon) = &over.icon {
                    icons.push(icon.clone());
                }
            }
        });
        icons
    }

    #[test]
    fn every_template_builds_valid_components() {
        assert_eq!(TEMPLATES.len(), 6);
        for info in TEMPLATES {
            let project = build_template(info.id).expect("template builds");
            assert_eq!(project.id, info.id);
            assert!(!project.components.is_empty());
            assert!(
                crate::icons::is_known_icon(info.icon),
                "template icon {} not known",
                info.icon
            );
            let issues = validate_project(&project.components, &project.tokens);
            assert_eq!(
                error_count(&issues),
                0,
                "template {} has errors: {issues:#?}",
                info.id
            );
            assert_eq!(
                warning_count(&issues),
                0,
                "template {} has warnings: {issues:#?}",
                info.id
            );

            // Unique component ids across the template.
            let mut component_ids = std::collections::BTreeSet::new();
            for doc in &project.components {
                assert!(component_ids.insert(doc.id), "duplicate component id in {}", info.id);
                // Unique node ids within a component.
                let ids = doc.root.collect_ids();
                let unique: std::collections::BTreeSet<_> = ids.iter().copied().collect();
                assert_eq!(ids.len(), unique.len(), "duplicate node ids in {}", doc.name);
                assert!(
                    doc.node_count() >= 8 || doc.name == "StatusBadge",
                    "{} is too sparse",
                    doc.name
                );
                for icon in all_icon_refs(doc) {
                    assert!(
                        crate::icons::is_known_icon(&icon),
                        "{} uses unknown icon `{icon}`",
                        doc.name
                    );
                }
                // JSON round trip preserves the document.
                let json = serde_json::to_string_pretty(doc).unwrap();
                let back: ComponentDoc = serde_json::from_str(&json).unwrap();
                assert_eq!(&back, doc);
            }
        }
        assert!(build_template("missing").is_none());
    }

    #[test]
    fn default_project_is_the_flagship_dashboard() {
        let project = default_project();
        assert_eq!(project.components.len(), 2);
        let dashboard = &project.components[0];
        let badge = &project.components[1];
        assert_eq!(dashboard.name, "Dashboard");
        assert_eq!(badge.name, "StatusBadge");
        assert!(dashboard.node_count() >= 45, "got {}", dashboard.node_count());
        let mut refs = 0;
        dashboard.root.walk(&mut |node, _| {
            if node.kind == NodeKind::ComponentRef {
                refs += 1;
                assert_eq!(node.props.target_id, Some(badge.id));
                assert_eq!(
                    node.props.prop_overrides.get("label").map(String::as_str),
                    Some("Operational")
                );
            }
        });
        assert_eq!(refs, 1);
        // Deterministic ids: building twice yields identical documents.
        assert_eq!(default_project().components, project.components);
        let issues = validate_project(&project.components, &project.tokens);
        assert_eq!(error_count(&issues), 0, "{issues:#?}");
        assert_eq!(warning_count(&issues), 0, "{issues:#?}");
    }

    #[test]
    fn templates_cover_different_presets_and_layout_hints() {
        let ids: Vec<String> = TEMPLATES
            .iter()
            .map(|t| build_template(t.id).unwrap().tokens.preset.clone())
            .collect();
        assert!(ids.contains(&"shadcn_slate".to_string()));
        assert!(ids.contains(&"high_contrast_dev".to_string()));
        assert!(ids.contains(&"warm_editorial".to_string()));
        assert!(ids.contains(&"compact_windows_utility".to_string()));
        let grid = build_template("card_grid").unwrap();
        let mut has_grid = false;
        grid.components[0].root.walk(&mut |node, _| {
            if node.layout.grid_columns == Some(3) {
                has_grid = true;
            }
        });
        assert!(has_grid);
    }

    #[test]
    fn reusable_badge_component_is_valid() {
        let badge = reusable_badge_component(9);
        assert_eq!(badge.name, "StatusBadge");
        let issues = validate_project(std::slice::from_ref(&badge), &tokens::shadcn_slate());
        assert_eq!(error_count(&issues), 0);
        assert_eq!(warning_count(&issues), 0);
    }
}
