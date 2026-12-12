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
    /// How often (seconds) the watcher falls back to a full rescan when it
    /// cannot watch every folder (inotify limit, plan §4.3). 0 disables it.
    #[serde(default = "default_rescan_interval")]
    pub rescan_interval_secs: u64,
    /// Inotify watch budget on Linux. When the folder tree needs more
    /// watches than this, ZapFind watches only the roots and rescans
    /// periodically instead of failing (plan §4.3).
    #[serde(default = "default_max_watches")]
    pub max_watches: usize,
}

fn default_roots() -> Vec<PathBuf> {
    crate::indexer::default_roots()
}

fn default_hotkey() -> String {
    "Ctrl+Alt+Space".to_string()
}

fn default_rescan_interval() -> u64 {
    60
}

fn default_max_watches() -> usize {
    8_192
}

impl Default for Config {
    fn default() -> Self {
        Self {
            roots: default_roots(),
            exclude_patterns: Vec::new(),
            theme: Theme::default(),
            search_mode: SearchMode::default(),
            hotkey: default_hotkey(),
            rescan_interval_secs: default_rescan_interval(),
            max_watches: default_max_watches(),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_save_load() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("config.toml");
        let cfg = Config {
            roots: vec![PathBuf::from("/tmp/zapfind-test-root")],
            exclude_patterns: vec!["target".to_string()],
            theme: Theme::Light,
            search_mode: SearchMode::Fuzzy,
            hotkey: "Ctrl+Shift+Z".to_string(),
            rescan_interval_secs: 120,
            max_watches: 4_096,
        };
        cfg.save(&path).expect("save config");
        let loaded = Config::load(&path);
        assert_eq!(loaded.roots, cfg.roots);
        assert_eq!(loaded.exclude_patterns, cfg.exclude_patterns);
        assert_eq!(loaded.theme, Theme::Light);
        assert_eq!(loaded.search_mode, SearchMode::Fuzzy);
        assert_eq!(loaded.hotkey, "Ctrl+Shift+Z");
        assert_eq!(loaded.rescan_interval_secs, 120);
        assert_eq!(loaded.max_watches, 4_096);
    }

    #[test]
    fn missing_or_bad_config_falls_back_to_defaults() {
        let dir = tempfile::tempdir().expect("tempdir");
        let missing = dir.path().join("nope.toml");
        assert_eq!(Config::load(&missing).hotkey, "Ctrl+Alt+Space");
        let bad = dir.path().join("bad.toml");
        std::fs::write(&bad, "this is [not valid toml").unwrap();
        let loaded = Config::load(&bad);
        assert_eq!(loaded.theme, Theme::Dark);
        assert_eq!(loaded.max_watches, 8_192);
    }

    #[test]
    fn old_config_without_new_fields_still_loads() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("old.toml");
        std::fs::write(&path, "theme = \"light\"\nhotkey = \"Ctrl+Alt+Space\"\n").unwrap();
        let loaded = Config::load(&path);
        assert_eq!(loaded.theme, Theme::Light);
        assert_eq!(loaded.rescan_interval_secs, 60);
        assert_eq!(loaded.max_watches, 8_192);
    }

    #[test]
    fn config_with_removed_language_field_still_loads() {
        // Fase 1 configs may contain `language = "id"`; the UI is
        // English-only since Fase 2, but old configs must keep loading
        // (serde ignores unknown fields).
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("old-lang.toml");
        std::fs::write(&path, "theme = \"dark\"\nlanguage = \"id\"\n").unwrap();
        let loaded = Config::load(&path);
        assert_eq!(loaded.theme, Theme::Dark);
        assert_eq!(loaded.hotkey, "Ctrl+Alt+Space");
    }
}
