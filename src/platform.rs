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

/// Copy text to the system clipboard. Copying is done through egui's
/// context (`ctx.copy_text(...)`) in the UI — there is no separate
/// clipboard crate, so no extra dependency is needed. This helper exists
/// only so non-UI code has one documented place to look; it always
/// reports that the UI path must be used.
pub fn copy_to_clipboard(_text: &str) -> Result<(), String> {
    Err("use egui ctx.copy_text(...) from the UI thread".to_string())
}

/// Human-readable file size, e.g. `512 B`, `1.5 KB`, `2.0 MB`.
pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut size = bytes as f64;
    let mut unit = 0usize;
    while size >= 1024.0 && unit < UNITS.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{size:.1} {}", UNITS[unit])
    }
}

/// Format a Unix timestamp (seconds) as `YYYY-MM-DD HH:MM` in UTC.
/// Implemented without an extra date crate (civil-from-days algorithm).
pub fn format_timestamp(unix_secs: i64) -> String {
    let days = unix_secs.div_euclid(86_400);
    let secs = unix_secs.rem_euclid(86_400);
    let hour = secs / 3_600;
    let minute = (secs % 3_600) / 60;
    // Howard Hinnant's civil-from-days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_formats() {
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(512), "512 B");
        assert_eq!(format_size(1_536), "1.5 KB");
        assert_eq!(format_size(2_097_152), "2.0 MB");
    }

    #[test]
    fn timestamp_formats() {
        // 2026-12-12 00:00:00 UTC.
        assert_eq!(format_timestamp(1_797_033_600), "2026-12-12 00:00");
        assert_eq!(format_timestamp(0), "1970-01-01 00:00");
    }
}
