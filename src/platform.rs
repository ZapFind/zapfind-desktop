// ZapFind — per-OS helpers (open file / open folder).
// SPDX-License-Identifier: Apache-2.0
//
//! Thin wrappers around the OS's standard "open" command. ZapFind never
//! implements file opening itself and never modifies the file being opened
//! — it just asks the OS to open it with the default application.

use std::path::Path;
use std::process::Command;

/// Short OS name for the status bar / diagnostics.
pub fn os_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "Windows"
    } else if cfg!(target_os = "macos") {
        "macOS"
    } else if cfg!(target_os = "linux") {
        "Linux"
    } else {
        "Unknown OS"
    }
}

fn open_command() -> (&'static str, Vec<&'static str>) {
    if cfg!(target_os = "windows") {
        ("cmd", vec!["/C", "start", ""])
    } else if cfg!(target_os = "macos") {
        ("open", vec![])
    } else {
        ("xdg-open", vec![])
    }
}

/// Open a file with the OS default application. Read-only from ZapFind's
/// side: the OS and the target app decide what happens next.
pub fn open_file(path: &Path) -> std::io::Result<()> {
    let (cmd, args) = open_command();
    Command::new(cmd).args(args).arg(path).spawn().map(|_| ())
}

/// Open the folder containing `path` in the OS file manager.
pub fn open_containing_folder(path: &Path) -> std::io::Result<()> {
    let folder = path.parent().unwrap_or(Path::new("."));
    let (cmd, args) = open_command();
    Command::new(cmd).args(args).arg(folder).spawn().map(|_| ())
}

/// Copy text to the system clipboard (Fase 1 will use a clipboard crate;
/// Fase 0 documents the intent — this stub returns an error so callers do
/// not silently believe the copy succeeded).
pub fn copy_to_clipboard(_text: &str) -> Result<(), String> {
    Err("clipboard support lands in Fase 1 (arboard crate)".to_string())
}
