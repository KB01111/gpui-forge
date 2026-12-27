//! Project folder format & I/O.
//!
//! ```text
//! my-gpui-project/
//! ├── forge.json                 # metadata, viewport defaults, component index
//! ├── tokens/default.tokens.json # light & dark semantic design tokens
//! ├── components/*.json          # ComponentDoc IR (human-diffable pretty JSON)
//! ├── src/generated/             # exported Rust modules (written by forge-app)
//! └── .gpui-forge/
//!     ├── history/               # snapshots for AI revert
//!     └── sandbox/               # minimal Cargo app for on-demand compile
//! ```

use crate::model::ComponentDoc;
use crate::tokens::{DesignTokens, ThemeMode};
use crate::util::to_snake_case;
use anyhow::{bail, Context, Result};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MANIFEST_FILE: &str = "forge.json";
pub const TOKENS_FILE: &str = "tokens/default.tokens.json";
pub const COMPONENTS_DIR: &str = "components";
pub const GENERATED_DIR: &str = "src/generated";
pub const FORGE_DIR: &str = ".gpui-forge";
pub const HISTORY_DIR: &str = ".gpui-forge/history";
pub const SANDBOX_DIR: &str = ".gpui-forge/sandbox";
pub const APP_NAME: &str = "GPUI Forge";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewportSize {
    pub width: f32,
    pub height: f32,
}

impl Default for ViewportSize {
    fn default() -> Self {
        Self {
            width: 1440.0,
            height: 900.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ComponentEntry {
    /// Path relative to the project root, e.g. `components/settings_panel.json`.
    pub file: String,
    pub name: String,
    pub description: String,
}

/// Contents of `forge.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectManifest {
    pub schema_version: u32,
    pub name: String,
    pub description: String,
    pub created_with: String,
    pub viewport: ViewportSize,
    pub theme_mode: ThemeMode,
    pub tokens_file: String,
    pub components: Vec<ComponentEntry>,
}

impl Default for ProjectManifest {
    fn default() -> Self {
        Self {
            schema_version: 1,
            name: "Untitled Project".into(),
            description: String::new(),
            created_with: format!("{APP_NAME} {}", env!("CARGO_PKG_VERSION")),
            viewport: ViewportSize::default(),
            theme_mode: ThemeMode::Light,
            tokens_file: TOKENS_FILE.into(),
            components: Vec::new(),
        }
    }
}

/// A loaded project: manifest, design tokens and every component document.
#[derive(Debug, Clone, PartialEq)]
pub struct Project {
    pub root: PathBuf,
    pub manifest: ProjectManifest,
    pub tokens: DesignTokens,
    pub components: Vec<ComponentDoc>,
}

/// Component file name (relative) for a given component name.
pub fn component_file_for_name(name: &str) -> String {
    format!("{COMPONENTS_DIR}/{}.json", to_snake_case(name))
}

/// Write pretty JSON atomically (temp sibling + rename).
pub fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create folder {}", parent.display()))?;
    }
    let mut body = serde_json::to_string_pretty(value).context("failed to serialize JSON")?;
    body.push('\n');
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file.json");
    let tmp = path.with_file_name(format!(".{file_name}.tmp"));
    fs::write(&tmp, body).with_context(|| format!("failed to write {}", tmp.display()))?;
    fs::rename(&tmp, path)
        .with_context(|| format!("failed to replace {}", path.display()))?;
    Ok(())
}

/// Read and deserialize a JSON file with helpful context.
pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let text = fs::read_to_string(path)
        .with_context(|| format!("failed to read {}", path.display()))?;
    serde_json::from_str(&text)
        .with_context(|| format!("failed to parse JSON in {}", path.display()))
}

impl Project {
    /// Create a brand new project folder from prepared documents.
    pub fn create(
        root: &Path,
        name: &str,
        description: &str,
        tokens: DesignTokens,
        viewport: ViewportSize,
        components: Vec<ComponentDoc>,
    ) -> Result<Project> {
        fs::create_dir_all(root)
            .with_context(|| format!("failed to create project folder {}", root.display()))?;
        fs::create_dir_all(root.join(GENERATED_DIR))
            .with_context(|| format!("failed to create {}", root.join(GENERATED_DIR).display()))?;
        fs::create_dir_all(root.join(HISTORY_DIR))
            .with_context(|| format!("failed to create {}", root.join(HISTORY_DIR).display()))?;

        let mut manifest = ProjectManifest {
            name: name.to_string(),
            description: description.to_string(),
            viewport,
            tokens_file: TOKENS_FILE.to_string(),
            ..Default::default()
        };
        for doc in &components {
            manifest.components.push(ComponentEntry {
                file: component_file_for_name(&doc.name),
                name: doc.name.clone(),
                description: doc.description.clone(),
            });
        }
        let project = Project {
            root: root.to_path_buf(),
            manifest,
            tokens,
            components,
        };
        project.save_all()?;
        Ok(project)
    }

    /// Open an existing project folder.
    pub fn open(root: &Path) -> Result<Project> {
        let root = root.to_path_buf();
        if !root.is_dir() {
            bail!("project folder {} does not exist", root.display());
        }
        let manifest_path = root.join(MANIFEST_FILE);
        if !manifest_path.is_file() {
            bail!(
                "{} is not a GPUI Forge project (missing {MANIFEST_FILE}). Create a new project or open a folder that contains {MANIFEST_FILE}.",
                root.display()
            );
        }
        let manifest: ProjectManifest = read_json(&manifest_path)
            .with_context(|| format!("failed to read {}", manifest_path.display()))?;
        let tokens_path = root.join(if manifest.tokens_file.trim().is_empty() {
            TOKENS_FILE
        } else {
            &manifest.tokens_file
        });
        let tokens: DesignTokens = read_json(&tokens_path)
            .with_context(|| format!("failed to read design tokens at {}", tokens_path.display()))?;
        let mut components = Vec::new();
        for entry in &manifest.components {
            let path = root.join(&entry.file);
            let doc: ComponentDoc = read_json(&path).with_context(|| {
                format!(
                    "failed to read component `{}` from {}",
                    entry.name,
                    path.display()
                )
            })?;
            components.push(doc);
        }
        Ok(Project {
            root,
            manifest,
            tokens,
            components,
        })
    }

    /// Persist manifest, tokens and every component document.
    pub fn save_all(&self) -> Result<()> {
        self.save_manifest()?;
        self.save_tokens()?;
        self.save_components()?;
        for doc in &self.components {
            self.save_history_snapshot(doc, "save")?;
        }
        Ok(())
    }

    pub fn save_manifest(&self) -> Result<()> {
        write_json_atomic(&self.root.join(MANIFEST_FILE), &self.manifest)
    }

    pub fn save_tokens(&self) -> Result<()> {
        let relative = if self.manifest.tokens_file.trim().is_empty() {
            TOKENS_FILE.to_string()
        } else {
            self.manifest.tokens_file.clone()
        };
        write_json_atomic(&self.root.join(relative), &self.tokens)
    }

    pub fn save_components(&self) -> Result<()> {
        fs::create_dir_all(self.root.join(COMPONENTS_DIR)).with_context(|| {
            format!(
                "failed to create {}",
                self.root.join(COMPONENTS_DIR).display()
            )
        })?;
        for doc in &self.components {
            let entry = self
                .manifest
                .components
                .iter()
                .find(|entry| entry.name == doc.name)
                .or_else(|| {
                    self.manifest
                        .components
                        .iter()
                        .find(|entry| Path::new(&entry.file).file_stem().and_then(|s| s.to_str()) == Some(to_snake_case(&doc.name).as_str()))
                });
            let relative = entry
                .map(|entry| entry.file.clone())
                .unwrap_or_else(|| component_file_for_name(&doc.name));
            write_json_atomic(&self.root.join(&relative), doc)?;
        }
        Ok(())
    }

    /// Update (or insert) a component in memory and on disk, returning its file path.
    pub fn save_component(&mut self, doc: &ComponentDoc) -> Result<PathBuf> {
        let entry_index = self
            .manifest
            .components
            .iter()
            .position(|entry| entry.name == doc.name || entry.name == doc.name.replace(' ', "_"))
            .or_else(|| {
                self.components
                    .iter()
                    .position(|existing| existing.id == doc.id)
                    .map(|component_index| {
                        let name = self.components[component_index].name.clone();
                        self.manifest
                            .components
                            .iter()
                            .position(|entry| entry.name == name)
                            .unwrap_or(usize::MAX)
                    })
                    .filter(|index| *index != usize::MAX)
            });

        let relative = match entry_index {
            Some(index) => {
                // Rename file if the component was renamed.
                let existing_file = self.manifest.components[index].file.clone();
                let existing_is_default = existing_file
                    == component_file_for_name(&self.manifest.components[index].name);
                let desired = if existing_is_default || existing_file.is_empty() {
                    component_file_for_name(&doc.name)
                } else {
                    existing_file
                };
                self.manifest.components[index].name = doc.name.clone();
                self.manifest.components[index].description = doc.description.clone();
                self.manifest.components[index].file = desired.clone();
                desired
            }
            None => {
                let relative = component_file_for_name(&doc.name);
                self.manifest.components.push(ComponentEntry {
                    file: relative.clone(),
                    name: doc.name.clone(),
                    description: doc.description.clone(),
                });
                relative
            }
        };

        if let Some(existing) = self.components.iter_mut().find(|c| c.id == doc.id) {
            *existing = doc.clone();
        } else if let Some(existing) = self.components.iter_mut().find(|c| c.name == doc.name) {
            *existing = doc.clone();
        } else {
            self.components.push(doc.clone());
        }

        let path = self.root.join(&relative);
        write_json_atomic(&path, doc)?;
        self.save_manifest()?;
        Ok(path)
    }

    /// Remove a component from the index, memory and disk.
    pub fn remove_component(&mut self, name: &str) -> Result<()> {
        if let Some(index) = self.components.iter().position(|c| c.name == name) {
            self.components.remove(index);
        }
        if let Some(index) = self.manifest.components.iter().position(|c| c.name == name) {
            let entry = self.manifest.components.remove(index);
            let path = self.root.join(&entry.file);
            if path.is_file() {
                let _ = fs::remove_file(path);
            }
        }
        self.save_manifest()
    }

    /// Save a timestamped snapshot of a component under `.gpui-forge/history/`.
    pub fn save_history_snapshot(&self, doc: &ComponentDoc, label: &str) -> Result<PathBuf> {
        let dir = self
            .root
            .join(HISTORY_DIR)
            .join(to_snake_case(&doc.name));
        fs::create_dir_all(&dir)
            .with_context(|| format!("failed to create history folder {}", dir.display()))?;
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let safe_label: String = label
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .take(32)
            .collect();
        let path = dir.join(format!(
            "{millis:013}-{}.json",
            if safe_label.is_empty() {
                "snapshot"
            } else {
                &safe_label
            }
        ));
        write_json_atomic(&path, doc)?;
        prune_history(&dir, 30);
        Ok(path)
    }
}

fn prune_history(dir: &Path, keep: usize) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.extension().and_then(|e| e.to_str()) == Some("json"))
        .collect();
    if files.len() <= keep {
        return;
    }
    files.sort();
    let remove_count = files.len() - keep;
    for path in files.into_iter().take(remove_count) {
        let _ = fs::remove_file(path);
    }
}

/// List recent project folders recorded in app settings (kept here for reuse).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RecentProjects {
    pub paths: Vec<PathBuf>,
}

impl RecentProjects {
    pub fn add(&mut self, path: &Path) {
        let path = path.to_path_buf();
        self.paths.retain(|p| p != &path);
        self.paths.insert(0, path);
        self.paths.truncate(12);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::NodeKind;
    use crate::registry;
    use crate::tokens::shadcn_slate;
    use uuid::Uuid;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "gpui-forge-test-{}-{}",
            tag,
            Uuid::new_v4()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample_components() -> Vec<ComponentDoc> {
        let mut root = registry::default_node(NodeKind::VStack, "root");
        root.id = Uuid::from_u128(1);
        let mut button = registry::default_node(NodeKind::Button, "save_button");
        button.id = Uuid::from_u128(2);
        button.props.label = "Save".into();
        root.children.push(button);
        let mut doc = ComponentDoc::new("SettingsPanel", root);
        doc.id = Uuid::from_u128(100);
        doc.description = "A settings screen".into();
        vec![doc]
    }

    #[test]
    fn create_open_round_trip() {
        let dir = temp_dir("roundtrip");
        let components = sample_components();
        let project = Project::create(
            &dir,
            "My Project",
            "Demo",
            shadcn_slate(),
            ViewportSize::default(),
            components.clone(),
        )
        .unwrap();
        assert!(dir.join(MANIFEST_FILE).is_file());
        assert!(dir.join(TOKENS_FILE).is_file());
        assert!(dir.join("components/settings_panel.json").is_file());
        assert!(dir.join("src/generated").is_dir());
        assert!(dir.join(HISTORY_DIR).is_dir());

        let reopened = Project::open(&dir).unwrap();
        assert_eq!(reopened.manifest.name, "My Project");
        assert_eq!(reopened.components, components);
        assert_eq!(reopened.tokens, project.tokens);
        assert_eq!(reopened.manifest.components[0].file, "components/settings_panel.json");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn open_missing_manifest_gives_helpful_error() {
        let dir = temp_dir("missing");
        let err = Project::open(&dir).unwrap_err();
        let text = format!("{err:#}");
        assert!(text.contains("forge.json"), "{text}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_component_updates_disk_and_manifest() {
        let dir = temp_dir("update");
        let mut project = Project::create(
            &dir,
            "My Project",
            "",
            shadcn_slate(),
            ViewportSize::default(),
            sample_components(),
        )
        .unwrap();
        let mut doc = project.components[0].clone();
        doc.find_node_mut(Uuid::from_u128(2)).unwrap().props.label = "Save all".into();
        project.save_component(&doc).unwrap();
        let on_disk: ComponentDoc = read_json(&dir.join("components/settings_panel.json")).unwrap();
        assert_eq!(on_disk.find_node(Uuid::from_u128(2)).unwrap().props.label, "Save all");

        let mut extra = doc.clone();
        extra.id = Uuid::from_u128(101);
        extra.name = "StatusBadge".into();
        let path = project.save_component(&extra).unwrap();
        assert!(path.ends_with("status_badge.json"));
        assert!(project.manifest.components.iter().any(|e| e.name == "StatusBadge"));
        let reopened = Project::open(&dir).unwrap();
        assert_eq!(reopened.components.len(), 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn snapshots_are_written_and_pruned() {
        let dir = temp_dir("history");
        let project = Project::create(
            &dir,
            "Snap",
            "",
            shadcn_slate(),
            ViewportSize::default(),
            sample_components(),
        )
        .unwrap();
        for i in 0..35 {
            project
                .save_history_snapshot(&project.components[0], &format!("edit{i}"))
                .unwrap();
        }
        let history_dir = dir.join(HISTORY_DIR).join("settings_panel");
        let count = fs::read_dir(&history_dir).unwrap().count();
        assert!(count <= 30, "history should be pruned, got {count}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn recent_projects_dedupe_and_limit() {
        let mut recent = RecentProjects::default();
        for i in 0..15 {
            recent.add(Path::new(&format!("C:/projects/p{i}")));
        }
        recent.add(Path::new("C:/projects/p10"));
        assert_eq!(recent.paths.len(), 12);
        assert_eq!(recent.paths[0], PathBuf::from("C:/projects/p10"));
    }

    #[test]
    fn remove_component_deletes_file() {
        let dir = temp_dir("remove");
        let mut project = Project::create(
            &dir,
            "Remove",
            "",
            shadcn_slate(),
            ViewportSize::default(),
            sample_components(),
        )
        .unwrap();
        project.remove_component("SettingsPanel").unwrap();
        assert!(project.components.is_empty());
        assert!(!dir.join("components/settings_panel.json").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
