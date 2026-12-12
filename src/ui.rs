// ZapFind — egui UI (search box + results list).
// SPDX-License-Identifier: Apache-2.0
//
//! Fase 0 UI: a search box and a results list. Type → results appear as
//! you type (substring mode by default). Enter opens the first result,
//! Esc clears the query. Indexing status is shown at the bottom.
//!
//! Repaints happen on demand (egui only redraws when state changes) so the
//! app does not burn CPU while idle (plan §4.2).

use crate::config::SearchMode;
use crate::platform;
use crate::search::{SearchEngine, SearchHit};
use eframe::egui;

/// The ZapFind application window.
pub struct ZapFindApp {
    query: String,
    results: Vec<SearchHit>,
    engine: SearchEngine,
    mode: SearchMode,
    indexed_count: usize,
    status: String,
}

impl ZapFindApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        Self {
            query: String::new(),
            results: Vec::new(),
            // Fase 0: empty index. Fase 1 loads the SQLite index here and
            // starts the background indexer + watcher.
            engine: SearchEngine::new(Vec::new()),
            mode: SearchMode::Substring,
            indexed_count: 0,
            status: "Index empty — first index lands in Fase 1.".to_string(),
        }
    }

    fn run_search(&mut self) {
        if self.query.is_empty() {
            self.results.clear();
            return;
        }
        self.results = match self.mode {
            SearchMode::Substring => self.engine.search_substring(&self.query, 100),
            SearchMode::Fuzzy => self.engine.search(&self.query, 100),
        };
    }
}

impl eframe::App for ZapFindApp {
    // eframe 0.38 calls `ui` (not `update`) with the root `Ui`.
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("ZapFind");
            ui.label("Find it, fast.");
            ui.add_space(8.0);

            // Search box — takes keyboard focus on launch.
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Type a file name…")
                    .desired_width(f32::INFINITY),
            );
            if response.changed() {
                self.run_search();
            }
            response.request_focus();

            // Enter opens the first result; Esc clears the query.
            if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                if let Some(hit) = self.results.first() {
                    if let Err(e) = platform::open_file(std::path::Path::new(&hit.path)) {
                        self.status = format!("Could not open {}: {e}", hit.path);
                    }
                }
            }
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.query.clear();
                self.results.clear();
            }

            ui.add_space(8.0);

            // Results list (virtualised in Fase 1 — Fase 0 lists up to 100).
            egui::ScrollArea::vertical().show(ui, |ui| {
                if self.query.is_empty() {
                    ui.weak("Type to search your files. No account, no cloud, no telemetry.");
                } else if self.results.is_empty() {
                    ui.weak("No matches.");
                } else {
                    for hit in &self.results {
                        ui.horizontal(|ui| {
                            ui.label(&hit.path);
                        });
                    }
                }
            });

            ui.add_space(8.0);
            ui.separator();
            ui.horizontal(|ui| {
                ui.weak(format!("Indexed: {} files", self.indexed_count));
                ui.weak(&self.status);
            });
        });
    }
}
