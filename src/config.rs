// ZapFind — user configuration (local TOML file).
// SPDX-License-Identifier: Apache-2.0
//
//! Settings live in a plain TOML file next to the index (plan §4.6).
//! ZapFind writes only this file and its own index database — never user
//! files.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Theme for the egui UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

/// Search mode: substring (default, like Everything) or fuzzy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchMode {
    #[default]
    Substring,
    Fuzzy,
}

/// All user settings. Defaults are chosen so a first run just works.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// Folders to index. Default: the user's home directory.
    #[serde(default = "default_roots")]
    pub roots: Vec<PathBuf>,
    /// Extra directory/file names to exclude, on top of the built-in list
    /// (`DEFAULT_EXCLUDES` in `indexer`).
    #[serde(default)]
    pub exclude_patterns: Vec<String>,
    #[serde(default)]
    pub theme: Theme,
    #[serde(default)]
    pub search_mode: SearchMode,
    /// Global hotkey to show/hide the window, e.g. "Ctrl+Alt+Space".
    #[serde(default = "default_hotkey")]
    pub hotkey: String,
    /// UI language: "en" or "id".
    #[serde(default = "default_language")]
    pub language: String,
}

fn default_roots() -> Vec<PathBuf> {
    crate::indexer::default_roots()
}

fn default_hotkey() -> String {
    "Ctrl+Alt+Space".to_string()
}

fn default_language() -> String {
    "en".to_string()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            roots: default_roots(),
            exclude_patterns: Vec::new(),
            theme: Theme::default(),
            search_mode: SearchMode::default(),
            hotkey: default_hotkey(),
            language: default_language(),
        }
    }
}

impl Config {
    /// Load from `path`, or return defaults when the file is missing or
    /// invalid (never crash on a bad config — Fase 1 will surface a warning).
    pub fn load(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    /// Save to `path` (creates parent directories). This writes ZapFind's
    /// own config file only.
    pub fn save(&self, path: &Path) -> Result<(), std::io::Error> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = toml::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(path, text)
    }
}

/// Default config location, per OS:
/// Windows `%APPDATA%/ZapFind/config.toml`,
/// macOS `~/Library/Application Support/ZapFind/config.toml`,
/// Linux `~/.config/zapfind/config.toml`.
pub fn default_config_path() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("ZapFind").join("config.toml")
}
