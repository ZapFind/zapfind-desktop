// ZapFind — desktop entry point (eframe / egui).
// SPDX-License-Identifier: Apache-2.0

use zapfind_desktop::ui::ZapFindApp;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([720.0, 480.0])
            .with_title("ZapFind — Find it, fast."),
        ..Default::default()
    };
    eframe::run_native(
        "ZapFind — Find it, fast.",
        options,
        Box::new(|cc| Ok(Box::new(ZapFindApp::new(cc)))),
    )
}
