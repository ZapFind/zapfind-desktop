// ZapFind — tray icon + menu (tray-icon crate).
// SPDX-License-Identifier: Apache-2.0
//
//! The tray icon lets ZapFind run in the background with its window hidden
//! (plan §5.1): Open, Pause indexing, Quit. On Linux this needs a system
//! tray (e.g. libappindicator); when no tray is available, building the
//! icon fails and the caller runs without a tray icon instead of crashing.

use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

/// A simple 32x32 blue "Z" icon generated in code (the real artwork lives
/// in `artwork/`). The icon is generated instead of decoding the PNG so the
/// binary stays small — no image-decoding crate is bundled for one icon.
/// The design matches the logo: Swift Blue (#2563EB) "Z" on Deep Charcoal.
fn fallback_icon_rgba() -> (Vec<u8>, u32, u32) {
    const W: usize = 32;
    const H: usize = 32;
    let mut rgba = vec![0u8; W * H * 4];
    // Deep-charcoal background, Swift Blue (#2563EB) "Z" band.
    for y in 0..H {
        for x in 0..W {
            let i = (y * W + x) * 4;
            rgba[i] = 0x0F;
            rgba[i + 1] = 0x11;
            rgba[i + 2] = 0x15;
            rgba[i + 3] = 255;
            // Diagonal "Z" stroke: top bar, diagonal, bottom bar.
            let in_x = (6..26).contains(&x);
            let on_z = (y < 8 && in_x)
                || (y >= 24 && in_x)
                || ((x as i32 - y as i32).abs() < 4 && in_x && (8..24).contains(&y));
            if on_z {
                rgba[i] = 0x25;
                rgba[i + 1] = 0x63;
                rgba[i + 2] = 0xEB;
                rgba[i + 3] = 255;
            }
        }
    }
    (rgba, W as u32, H as u32)
}

/// Build the tray icon with Open / Pause indexing / Quit menu items.
/// Returns an error string (not a panic) when no system tray is available.
pub fn build_tray() -> Result<TrayIcon, String> {
    let (rgba, w, h) = fallback_icon_rgba();
    let icon = Icon::from_rgba(rgba, w, h).map_err(|e| e.to_string())?;

    let menu = Menu::new();
    let open_item = MenuItem::with_id("open", "Open ZapFind", true, None);
    let pause_item = MenuItem::with_id("pause", "Pause indexing", true, None);
    let quit_item = MenuItem::with_id("quit", "Quit", true, None);
    menu.append(&open_item).map_err(|e| e.to_string())?;
    menu.append(&pause_item).map_err(|e| e.to_string())?;
    menu.append(&quit_item).map_err(|e| e.to_string())?;

    TrayIconBuilder::new()
        .with_icon(icon)
        .with_tooltip("ZapFind — Find it, fast.")
        .with_menu(Box::new(menu))
        .build()
        .map_err(|e| e.to_string())
}

/// Non-blocking check for tray menu clicks. Returns the clicked item id.
pub fn menu_event() -> Option<String> {
    MenuEvent::receiver()
        .try_recv()
        .ok()
        .map(|e| e.id.0.clone())
}
