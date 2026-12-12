// ZapFind — global hotkey (show/hide the search window).
// SPDX-License-Identifier: Apache-2.0
//
//! Default hotkey: Ctrl+Alt+Space (Windows/Linux), Cmd+Space (macOS) —
//! changeable in Settings (plan §5.1). The hotkey only shows or hides
//! ZapFind's own window — it never intercepts or modifies other apps'
//! input. The configured string is parsed by [`parse_hotkey`]; an invalid
//! string falls back to the default instead of crashing.

use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager};

/// Parse a hotkey string such as `"Ctrl+Alt+Space"` or `"Cmd+Space"` into
/// a [`HotKey`]. Modifiers (case-insensitive): Ctrl/Control, Alt/Option,
/// Shift, Super/Cmd/Meta/Win. Final token is the key: Space, Enter, Tab,
/// Escape, a letter (A–Z), a digit (0–9), or F1–F12. Returns `None` for
/// an empty or unrecognised string.
pub fn parse_hotkey(spec: &str) -> Option<HotKey> {
    let mut parts: Vec<&str> = spec.split('+').map(str::trim).collect();
    if parts.is_empty() {
        return None;
    }
    let key_token = parts.pop()?;
    let mut modifiers = Modifiers::empty();
    for token in parts {
        match token.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => modifiers |= Modifiers::CONTROL,
            "alt" | "option" => modifiers |= Modifiers::ALT,
            "shift" => modifiers |= Modifiers::SHIFT,
            "super" | "cmd" | "meta" | "win" | "command" => modifiers |= Modifiers::META,
            "" => {}
            _ => return None,
        }
    }
    let code = match key_token.to_ascii_lowercase().as_str() {
        "space" => Code::Space,
        "enter" | "return" => Code::Enter,
        "tab" => Code::Tab,
        "escape" | "esc" => Code::Escape,
        "backspace" => Code::Backspace,
        "delete" => Code::Delete,
        "up" => Code::ArrowUp,
        "down" => Code::ArrowDown,
        "left" => Code::ArrowLeft,
        "right" => Code::ArrowRight,
        "f1" => Code::F1,
        "f2" => Code::F2,
        "f3" => Code::F3,
        "f4" => Code::F4,
        "f5" => Code::F5,
        "f6" => Code::F6,
        "f7" => Code::F7,
        "f8" => Code::F8,
        "f9" => Code::F9,
        "f10" => Code::F10,
        "f11" => Code::F11,
        "f12" => Code::F12,
        s if s.len() == 1 => {
            let c = s.chars().next()?;
            match c {
                'a'..='z' => match c {
                    'a' => Code::KeyA,
                    'b' => Code::KeyB,
                    'c' => Code::KeyC,
                    'd' => Code::KeyD,
                    'e' => Code::KeyE,
                    'f' => Code::KeyF,
                    'g' => Code::KeyG,
                    'h' => Code::KeyH,
                    'i' => Code::KeyI,
                    'j' => Code::KeyJ,
                    'k' => Code::KeyK,
                    'l' => Code::KeyL,
                    'm' => Code::KeyM,
                    'n' => Code::KeyN,
                    'o' => Code::KeyO,
                    'p' => Code::KeyP,
                    'q' => Code::KeyQ,
                    'r' => Code::KeyR,
                    's' => Code::KeyS,
                    't' => Code::KeyT,
                    'u' => Code::KeyU,
                    'v' => Code::KeyV,
                    'w' => Code::KeyW,
                    'x' => Code::KeyX,
                    'y' => Code::KeyY,
                    'z' => Code::KeyZ,
                    _ => return None,
                },
                '0' => Code::Digit0,
                '1' => Code::Digit1,
                '2' => Code::Digit2,
                '3' => Code::Digit3,
                '4' => Code::Digit4,
                '5' => Code::Digit5,
                '6' => Code::Digit6,
                '7' => Code::Digit7,
                '8' => Code::Digit8,
                '9' => Code::Digit9,
                _ => return None,
            }
        }
        _ => return None,
    };
    Some(HotKey::new(Some(modifiers), code))
}

/// Default hotkey for this OS (plan §5.1).
pub fn default_hotkey_spec() -> &'static str {
    if cfg!(target_os = "macos") {
        "Cmd+Space"
    } else {
        "Ctrl+Alt+Space"
    }
}

/// Register the hotkey from `spec` (falling back to the default when the
/// spec is invalid) and return the manager (keep it alive — dropping it
/// unregisters the hotkey).
pub fn register_hotkey(spec: &str) -> Result<GlobalHotKeyManager, global_hotkey::Error> {
    let manager = GlobalHotKeyManager::new()?;
    let hotkey = parse_hotkey(spec).unwrap_or_else(|| {
        parse_hotkey(default_hotkey_spec()).expect("built-in default hotkey parses")
    });
    manager.register(hotkey)?;
    Ok(manager)
}

/// Register the default global hotkey and return the manager (keep it alive
/// — dropping it unregisters the hotkey).
pub fn register_default_hotkey() -> Result<GlobalHotKeyManager, global_hotkey::Error> {
    register_hotkey(default_hotkey_spec())
}

/// Non-blocking check: did the user press the global hotkey?
pub fn hotkey_pressed() -> bool {
    GlobalHotKeyEvent::receiver().try_recv().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_default_and_variants() {
        assert!(parse_hotkey("Ctrl+Alt+Space").is_some());
        assert!(parse_hotkey("Cmd+Space").is_some());
        assert!(parse_hotkey("ctrl+shift+z").is_some());
        assert!(parse_hotkey("Alt+F4").is_some());
        assert!(parse_hotkey("Ctrl+1").is_some());
    }

    #[test]
    fn rejects_invalid_specs() {
        assert!(parse_hotkey("").is_none());
        assert!(parse_hotkey("Ctrl+Banana").is_none());
        assert!(parse_hotkey("Ctrl+").is_none());
        assert!(parse_hotkey("JustAWord").is_none());
    }
}
