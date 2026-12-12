// ZapFind — global hotkey (show/hide the search window).
// SPDX-License-Identifier: Apache-2.0
//
//! Default hotkey: Ctrl+Alt+Space (Windows/Linux). The hotkey only shows or
//! hides ZapFind's own window — it never intercepts or modifies other apps'
//! input.

use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager};

/// Register the default global hotkey and return the manager (keep it alive
/// — dropping it unregisters the hotkey).
pub fn register_default_hotkey() -> Result<GlobalHotKeyManager, global_hotkey::Error> {
    let manager = GlobalHotKeyManager::new()?;
    let hotkey = HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::Space);
    manager.register(hotkey)?;
    Ok(manager)
}

/// Non-blocking check: did the user press the global hotkey?
pub fn hotkey_pressed() -> bool {
    GlobalHotKeyEvent::receiver().try_recv().is_ok()
}
