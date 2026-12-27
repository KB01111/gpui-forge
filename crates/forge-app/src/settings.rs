//! App-level preferences stored in `%APPDATA%\GPUIForge\settings.json`.
//! API keys are never stored here — they live in Windows Credential Manager.

use directories::BaseDirs;
use forge_ai::AiConfig;
use forge_core::project::write_json_atomic;
use forge_core::ThemeMode;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const CONFIG_DIR: &str = "GPUIForge";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub ai: AiConfig,
    pub recent_projects: Vec<PathBuf>,
    pub last_project: Option<PathBuf>,
    pub theme_mode: ThemeMode,
    pub show_state_matrix: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            ai: AiConfig::default(),
            recent_projects: Vec::new(),
            last_project: None,
            theme_mode: ThemeMode::Dark,
            show_state_matrix: false,
        }
    }
}

pub fn app_config_dir() -> PathBuf {
    BaseDirs::new()
        .map(|dirs| dirs.config_dir().join(CONFIG_DIR))
        .unwrap_or_else(|| PathBuf::from(".gpui-forge-config"))
}

pub fn app_local_data_dir() -> PathBuf {
    BaseDirs::new()
        .map(|dirs| dirs.data_local_dir().join(CONFIG_DIR))
        .unwrap_or_else(|| PathBuf::from(".gpui-forge-data"))
}

pub fn settings_file() -> PathBuf {
    app_config_dir().join("settings.json")
}

impl AppSettings {
    pub fn load() -> Self {
        let path = settings_file();
        match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|err| {
                tracing::warn!("failed to parse {}: {err}", path.display());
                Self::default()
            }),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) {
        if let Err(err) = write_json_atomic(&settings_file(), self) {
            tracing::warn!("could not write settings: {err:#}");
        }
    }

    pub fn add_recent(&mut self, root: &Path) {
        let path = root.to_path_buf();
        self.recent_projects.retain(|existing| existing != &path);
        self.recent_projects.insert(0, path.clone());
        self.recent_projects.truncate(10);
        self.last_project = Some(path);
    }

    #[allow(dead_code)]
    pub fn remove_recent(&mut self, root: &Path) {
        self.recent_projects.retain(|existing| existing != root);
        if self.last_project.as_deref() == Some(root) {
            self.last_project = None;
        }
    }
}

/// MCP configuration snippet for external coding agents (Claude Code, Codex,
/// Cursor, Gemini CLI, …) pointing at the given project folder.
pub fn mcp_config_json(project_root: &Path) -> String {
    let exe = std::env::current_exe()
        .map(|path| path.to_string_lossy().to_string())
        .unwrap_or_else(|_| "gpui-forge".to_string());
    let project = project_root.to_string_lossy().to_string();
    let value = serde_json::json!({
        "mcpServers": {
            "gpui-forge": {
                "command": exe,
                "args": ["--mcp", "--project", project]
            }
        }
    });
    serde_json::to_string_pretty(&value).unwrap_or_default()
}

/// Default location for the auto-created starter project.
pub fn starter_project_dir() -> PathBuf {
    app_config_dir().join("projects").join("starter-project")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_projects_are_deduplicated_and_capped() {
        let mut settings = AppSettings::default();
        for index in 0..14 {
            settings.add_recent(Path::new(&format!("/tmp/project-{index}")));
        }
        assert_eq!(settings.recent_projects.len(), 10);
        assert_eq!(
            settings.last_project.as_deref(),
            Some(Path::new("/tmp/project-13"))
        );
        settings.add_recent(Path::new("/tmp/project-5"));
        assert_eq!(settings.recent_projects.len(), 10);
        assert_eq!(settings.recent_projects[0], PathBuf::from("/tmp/project-5"));
        settings.remove_recent(Path::new("/tmp/project-5"));
        assert_eq!(settings.last_project, None);
        assert!(!settings.recent_projects.contains(&PathBuf::from("/tmp/project-5")));
    }

    #[test]
    fn mcp_config_contains_project_and_mcp_flag() {
        let json = mcp_config_json(Path::new("C:/work/my-project"));
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        let server = &value["mcpServers"]["gpui-forge"];
        assert_eq!(server["args"][0], "--mcp");
        assert_eq!(server["args"][1], "--project");
        assert_eq!(server["args"][2], "C:/work/my-project");
        assert!(server["command"].as_str().unwrap().len() > 3);
    }

    #[test]
    fn settings_round_trip_json() {
        let mut settings = AppSettings::default();
        assert_eq!(settings.theme_mode, ThemeMode::Dark);
        settings.show_state_matrix = true;
        settings.add_recent(Path::new("/tmp/demo"));
        let text = serde_json::to_string(&settings).unwrap();
        let parsed: AppSettings = serde_json::from_str(&text).unwrap();
        assert!(parsed.show_state_matrix);
        assert_eq!(parsed.recent_projects.len(), 1);
        assert_eq!(parsed.ai.model, settings.ai.model);
    }
}
