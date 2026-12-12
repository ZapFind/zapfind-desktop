// ZapFind — egui UI (search box + virtualised results + settings).
// SPDX-License-Identifier: Apache-2.0
//
//! Fase 1 UI (plan §5.1, §6 Fase 1):
//! * Search box; results appear as you type (substring default / fuzzy).
//! * Virtualised results list (`ScrollArea::show_rows`) — only visible
//!   rows are rendered, so 10,000+ hits stay fast. Each row shows the
//!   file name, path, size, and modified time; double-click / Enter opens
//!   it, Ctrl+Enter opens its folder, Ctrl+C / Copy button copies the
//!   path (via egui's clipboard — no extra crate).
//! * Status bar: indexed count, last-indexed time, indexing status,
//!   watch mode, OS. Pause/Resume and Reindex buttons.
//! * Settings panel: indexed folders (add/remove), exclude patterns,
//!   theme (dark/light), search mode, hotkey, rescan interval. Saved to
//!   the local TOML config. The UI is English only.
//! * The index lives in a background worker thread: it loads the saved
//!   SQLite index at startup (search works immediately), re-walks the
//!   roots, then watches for live changes. The UI thread never does disk
//!   I/O while typing.
//!
//! Repaints happen on demand (egui only redraws when state changes) so the
//! app does not burn CPU while idle (plan §4.2).

use crate::config::{default_config_path, Config, SearchMode, Theme};
use crate::hotkey;
use crate::indexer;
use crate::platform;
use crate::search::{SearchEngine, SearchHit};
use crate::store::{default_db_path, FileEntry, Store};
use crate::tray;
use crate::watcher;
use eframe::egui;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Messages from the background index worker to the UI thread.
enum IndexMsg {
    /// Full snapshot after a (re-)index run: paths + metadata.
    Snapshot {
        paths: Vec<String>,
        entries: Vec<FileEntry>,
    },
    /// One file/folder created or changed (watcher event).
    Upsert(FileEntry),
    /// One path (and everything below it) deleted (watcher event).
    Removed(String),
    /// Free-form status line, e.g. "Indexing…" / "Ready".
    Status(String),
    /// Unix timestamp of the last completed index run.
    LastIndexed(i64),
    /// Watch mode chosen for this run ("recursive" / "root-only + rescan").
    WatchMode(String),
}

/// Background worker: own the SQLite store, load the saved index, index
/// the roots, then watch for live changes. Runs until `stop` is set.
/// `paused` pauses indexing and live updates (a full re-index runs on
/// resume, so nothing is missed). `reindex` requests a full re-walk.
fn spawn_index_worker(
    config: Config,
    db_path: PathBuf,
    tx: Sender<IndexMsg>,
    paused: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    reindex: Arc<AtomicBool>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut store = match Store::open_with_rebuild(&db_path) {
            Ok((store, rebuilt)) => {
                if rebuilt {
                    let _ = tx.send(IndexMsg::Status(
                        "Index was rebuilt — the previous index file was unreadable.".to_string(),
                    ));
                }
                store
            }
            Err(e) => {
                let _ = tx.send(IndexMsg::Status(format!("Cannot open index: {e}")));
                return;
            }
        };
        // 1. Start watching BEFORE the first index. Events that happen
        // while the first walk is running queue up in the notify channel
        // and are applied afterwards — so no file created during the
        // gap between "index finished" and "watcher started" is missed.
        // (Starting the watcher only after indexing left exactly that
        // gap; the worker test caught it.)
        let plan = watcher::plan_watches(&config.roots, config.max_watches);
        let watch_mode_text = match plan.mode {
            watcher::WatchMode::Recursive => "recursive".to_string(),
            watcher::WatchMode::RootOnlyRescan => {
                format!("root-only + rescan every {}s", config.rescan_interval_secs)
            }
        };
        let _ = tx.send(IndexMsg::WatchMode(watch_mode_text.clone()));
        let (mut _watcher, rx) = match watcher::start_watching_planned(&config.roots, &plan) {
            Ok(pair) => pair,
            Err(e) => {
                let _ = tx.send(IndexMsg::Status(format!("Watcher failed: {e}")));
                return;
            }
        };

        // 2. Saved index first — search works immediately at startup.
        if let Ok(entries) = store.all_entries() {
            let paths = entries.iter().map(|e| e.path.clone()).collect();
            let _ = tx.send(IndexMsg::Snapshot { paths, entries });
        }
        if let Ok(Some(ts)) = store.last_indexed() {
            let _ = tx.send(IndexMsg::LastIndexed(ts));
        }

        let mut last_rescan = Instant::now();
        let mut first_run = true;

        while !stop.load(Ordering::Relaxed) {
            // 3. Full (re-)index when due: first run, explicit request, or
            // periodic rescan in root-only watch mode.
            let want_index = first_run
                || reindex.swap(false, Ordering::Relaxed)
                || (watch_mode_text.starts_with("root-only")
                    && config.rescan_interval_secs > 0
                    && last_rescan.elapsed() >= Duration::from_secs(config.rescan_interval_secs));
            if want_index && !paused.load(Ordering::Relaxed) {
                first_run = false;
                last_rescan = Instant::now();
                let _ = tx.send(IndexMsg::Status("Indexing…".to_string()));
                match indexer::index_roots(
                    &config.roots,
                    &config.exclude_patterns,
                    &mut store,
                    &paused,
                ) {
                    Ok(stats) => {
                        if let Ok(entries) = store.all_entries() {
                            let paths = entries.iter().map(|e| e.path.clone()).collect();
                            let _ = tx.send(IndexMsg::Snapshot { paths, entries });
                        }
                        if let Ok(Some(ts)) = store.last_indexed() {
                            let _ = tx.send(IndexMsg::LastIndexed(ts));
                        }
                        let _ = tx.send(IndexMsg::Status(format!(
                            "Ready — {} files, {} dirs, {} errors, {} pruned",
                            stats.files, stats.dirs, stats.errors, stats.pruned
                        )));
                    }
                    Err(e) => {
                        let _ = tx.send(IndexMsg::Status(format!("Index error: {e}")));
                    }
                }
            }

            // 4. Drain watcher events (including ones queued during the
            // index run) until stop / pause / reindex is requested.
            while !stop.load(Ordering::Relaxed)
                && !reindex.load(Ordering::Relaxed)
                && !paused.load(Ordering::Relaxed)
            {
                match rx.recv_timeout(Duration::from_millis(500)) {
                    Ok(Ok(event)) => {
                        if let Ok(outcome) = watcher::apply_event(&mut store, &event) {
                            match outcome {
                                watcher::WatchOutcome::Upserted(entry) => {
                                    let _ = tx.send(IndexMsg::Upsert(entry));
                                }
                                watcher::WatchOutcome::Removed(path) => {
                                    let _ = tx.send(IndexMsg::Removed(path));
                                }
                                watcher::WatchOutcome::Ignored => {}
                            }
                        }
                    }
                    Ok(Err(e)) => {
                        let _ = tx.send(IndexMsg::Status(format!("Watch error: {e}")));
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                        // Periodic rescan check (root-only mode) / loop exit.
                        if watch_mode_text.starts_with("root-only")
                            && config.rescan_interval_secs > 0
                            && last_rescan.elapsed()
                                >= Duration::from_secs(config.rescan_interval_secs)
                        {
                            break;
                        }
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
            if paused.load(Ordering::Relaxed) {
                let _ = tx.send(IndexMsg::Status("Paused".to_string()));
                while paused.load(Ordering::Relaxed) && !stop.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(200));
                }
                // Resume: force a full re-index so changes made while
                // paused are picked up.
                reindex.store(true, Ordering::Relaxed);
            }
        }
    })
}

/// UI strings (English only — public-facing text is professional,
/// full English, global). Keys not listed here stay English.
fn tr(key: &str) -> &str {
    match key {
        "hint" => "Type a file name…",
        "settings" => "Settings",
        "indexed" => "Indexed",
        "files" => "files",
        "last_indexed" => "Last indexed",
        "never" => "never",
        "ready" => "Ready",
        "indexing" => "Indexing…",
        "paused" => "Paused",
        "pause" => "Pause",
        "resume" => "Resume",
        "reindex" => "Reindex",
        "open" => "Open",
        "folder" => "Folder",
        "copy" => "Copy",
        "no_matches" => "No matches for",
        "type_to_search" => "Type to search your files. No account, no cloud, no telemetry.",
        "type_tip" => {
            "Enter opens the selected file, Ctrl+Enter opens its folder, Ctrl+C copies its path."
        }
        "roots" => "Folders to index",
        "excludes" => "Exclude patterns (exact folder/file names)",
        "theme" => "Theme",
        "mode" => "Search mode",
        "hotkey" => "Global hotkey",
        "rescan" => "Rescan interval (seconds, root-only watch mode)",
        "save" => "Save settings",
        "add" => "Add",
        "dark" => "Dark",
        "light" => "Light",
        "substring" => "Substring",
        "fuzzy" => "Fuzzy",
        "saved" => "Settings saved.",
        "watch" => "Watch",
        _ => key,
    }
}

/// Short file-type label shown before each result name (plan §5.1:
/// "icon based on file type"). Plain text labels — they render in any
/// font, including the bundled egui font, with no image assets.
fn file_icon(path: &str, is_dir: bool) -> &'static str {
    if is_dir {
        return "DIR";
    }
    match path
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "pdf" => "PDF",
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "svg" | "ico" => "IMG",
        "txt" | "md" | "rst" | "log" => "TXT",
        "doc" | "docx" | "odt" | "rtf" => "DOC",
        "xls" | "xlsx" | "ods" | "csv" => "SHEET",
        "ppt" | "pptx" | "odp" => "SLIDES",
        "mp3" | "wav" | "flac" | "ogg" | "m4a" => "AUDIO",
        "mp4" | "mkv" | "avi" | "mov" | "webm" => "VIDEO",
        "zip" | "tar" | "gz" | "7z" | "rar" => "ARCHIVE",
        "rs" | "py" | "js" | "ts" | "c" | "cpp" | "h" | "java" | "go" | "html" | "css" | "json"
        | "toml" | "yaml" | "yml" | "sh" => "CODE",
        _ => "FILE",
    }
}

/// The ZapFind application window.
pub struct ZapFindApp {
    query: String,
    results: Vec<SearchHit>,
    engine: SearchEngine,
    /// Metadata for display (size, modified, is_dir) by path.
    meta: HashMap<String, (u64, i64, bool)>,
    config: Config,
    config_path: PathBuf,
    indexed_count: usize,
    last_indexed: Option<i64>,
    status: String,
    watch_mode: String,
    selected: usize,
    show_settings: bool,
    visible: bool,
    // Settings drafts (edited in the panel, applied on Save).
    root_input: String,
    exclude_input: String,
    hotkey_input: String,
    rescan_input: String,
    // Background worker plumbing.
    rx: Receiver<IndexMsg>,
    paused: Arc<AtomicBool>,
    stop_worker: Arc<AtomicBool>,
    reindex: Arc<AtomicBool>,
    _hotkey_manager: Option<global_hotkey::GlobalHotKeyManager>,
    _tray: Option<tray_icon::TrayIcon>,
    _worker: Option<std::thread::JoinHandle<()>>,
}

impl ZapFindApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let config_path = default_config_path();
        let config = Config::load(&config_path);
        let db_path = default_db_path();

        match config.theme {
            Theme::Dark => cc.egui_ctx.set_visuals(egui::Visuals::dark()),
            Theme::Light => cc.egui_ctx.set_visuals(egui::Visuals::light()),
        }

        let (tx, rx) = channel();
        let paused = Arc::new(AtomicBool::new(false));
        let stop_worker = Arc::new(AtomicBool::new(false));
        let reindex = Arc::new(AtomicBool::new(false));
        let worker = spawn_index_worker(
            config.clone(),
            db_path,
            tx,
            Arc::clone(&paused),
            Arc::clone(&stop_worker),
            Arc::clone(&reindex),
        );

        let mut status = "Loading saved index…".to_string();
        let hotkey_manager = match hotkey::register_hotkey(&config.hotkey) {
            Ok(manager) => Some(manager),
            Err(e) => {
                status = format!("Hotkey '{}' failed: {e}", config.hotkey);
                None
            }
        };
        let tray_icon = match tray::build_tray() {
            Ok(icon) => Some(icon),
            Err(e) => {
                status = format!("Tray unavailable: {e}");
                None
            }
        };

        Self {
            query: String::new(),
            results: Vec::new(),
            engine: SearchEngine::new(Vec::new()),
            meta: HashMap::new(),
            config: config.clone(),
            config_path,
            indexed_count: 0,
            last_indexed: None,
            status,
            watch_mode: "recursive".to_string(),
            selected: 0,
            show_settings: false,
            visible: true,
            root_input: String::new(),
            exclude_input: String::new(),
            hotkey_input: config.hotkey.clone(),
            rescan_input: config.rescan_interval_secs.to_string(),
            rx,
            paused,
            stop_worker,
            reindex,
            _hotkey_manager: hotkey_manager,
            _tray: tray_icon,
            _worker: Some(worker),
        }
    }

    fn run_search(&mut self) {
        if self.query.is_empty() {
            self.results.clear();
            return;
        }
        // Virtualised list shows up to 200 hits; the engine ranks them.
        // Fuzzy search is a synchronous parallel scan (~10 ms at 250k
        // files), so it runs directly on the keystroke.
        self.results = match self.config.search_mode {
            SearchMode::Substring => self.engine.search_substring(&self.query, 200),
            SearchMode::Fuzzy => self.engine.search(&self.query, 200),
        };
        if self.selected >= self.results.len() {
            self.selected = 0;
        }
    }

    fn drain_worker(&mut self) {
        for _ in 0..200 {
            match self.rx.try_recv() {
                Ok(IndexMsg::Snapshot { paths, entries }) => {
                    self.meta = entries
                        .iter()
                        .map(|e| (e.path.clone(), (e.size, e.modified, e.is_dir)))
                        .collect();
                    self.indexed_count = paths.len();
                    self.engine.set_items(paths);
                    if !self.query.is_empty() {
                        self.run_search();
                    }
                }
                Ok(IndexMsg::Upsert(entry)) => {
                    self.meta.insert(
                        entry.path.clone(),
                        (entry.size, entry.modified, entry.is_dir),
                    );
                    self.engine.add_path(entry.path);
                    self.indexed_count = self.engine.len();
                    if !self.query.is_empty() {
                        self.run_search();
                    }
                }
                Ok(IndexMsg::Removed(path)) => {
                    // Component-wise prefix check: on Windows paths use
                    // `\`, so a string "{path}/" prefix never matches
                    // children of a deleted folder.
                    let removed = Path::new(&path);
                    self.meta
                        .retain(|p, _| p != &path && !Path::new(p).starts_with(removed));
                    self.engine.remove_path(&path);
                    self.indexed_count = self.engine.len();
                    if !self.query.is_empty() {
                        self.run_search();
                    }
                }
                Ok(IndexMsg::Status(text)) => self.status = text,
                Ok(IndexMsg::LastIndexed(ts)) => self.last_indexed = Some(ts),
                Ok(IndexMsg::WatchMode(mode)) => self.watch_mode = mode,
                Err(_) => break,
            }
        }
    }

    fn open_selected(&mut self) {
        if let Some(hit) = self.results.get(self.selected) {
            if let Err(e) = platform::open_file(std::path::Path::new(&hit.path)) {
                self.status = format!("Could not open {}: {e}", hit.path);
            }
        }
    }

    fn open_selected_folder(&mut self) {
        if let Some(hit) = self.results.get(self.selected) {
            if let Err(e) = platform::open_containing_folder(std::path::Path::new(&hit.path)) {
                self.status = format!("Could not open folder for {}: {e}", hit.path);
            }
        }
    }

    fn save_settings(&mut self) {
        self.config.hotkey = self.hotkey_input.trim().to_string();
        self.config.rescan_interval_secs = self.rescan_input.trim().parse().unwrap_or(60);
        if let Err(e) = self.config.save(&self.config_path) {
            self.status = format!("Could not save settings: {e}");
            return;
        }
        // Apply theme immediately.
        // (The egui context is available in `ui()`; theme is applied there
        // via `apply_theme` on the next frame — see `ui()`.)
        // Re-register the hotkey with the new spec.
        self._hotkey_manager = hotkey::register_hotkey(&self.config.hotkey).ok();
        // Restart the index worker with the new roots / excludes.
        self.stop_worker.store(true, Ordering::Relaxed);
        let (tx, rx) = channel();
        self.rx = rx;
        self.stop_worker = Arc::new(AtomicBool::new(false));
        self.reindex = Arc::new(AtomicBool::new(false));
        self._worker = Some(spawn_index_worker(
            self.config.clone(),
            default_db_path(),
            tx,
            Arc::clone(&self.paused),
            Arc::clone(&self.stop_worker),
            Arc::clone(&self.reindex),
        ));
        self.status = tr("saved").to_string();
    }

    fn render_settings(&mut self, ui: &mut egui::Ui) {
        ui.heading(tr("settings"));
        ui.add_space(4.0);

        // Indexed folders.
        ui.label(tr("roots"));
        let mut remove_root: Option<usize> = None;
        for (i, root) in self.config.roots.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(root.display().to_string());
                if ui.small_button("✕").clicked() {
                    remove_root = Some(i);
                }
            });
        }
        if let Some(i) = remove_root {
            self.config.roots.remove(i);
        }
        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut self.root_input)
                .on_hover_text("/home/user/Documents");
            if ui.small_button(tr("add")).clicked() && !self.root_input.trim().is_empty() {
                self.config
                    .roots
                    .push(PathBuf::from(self.root_input.trim()));
                self.root_input.clear();
            }
        });

        // Exclude patterns.
        ui.label(tr("excludes"));
        let mut remove_ex: Option<usize> = None;
        for (i, pat) in self.config.exclude_patterns.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(pat);
                if ui.small_button("✕").clicked() {
                    remove_ex = Some(i);
                }
            });
        }
        if let Some(i) = remove_ex {
            self.config.exclude_patterns.remove(i);
        }
        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut self.exclude_input);
            if ui.small_button(tr("add")).clicked() && !self.exclude_input.trim().is_empty() {
                self.config
                    .exclude_patterns
                    .push(self.exclude_input.trim().to_string());
                self.exclude_input.clear();
            }
        });

        // Theme.
        ui.horizontal(|ui| {
            ui.label(tr("theme"));
            ui.radio_value(&mut self.config.theme, Theme::Dark, tr("dark"));
            ui.radio_value(&mut self.config.theme, Theme::Light, tr("light"));
        });
        // Search mode.
        ui.horizontal(|ui| {
            ui.label(tr("mode"));
            ui.radio_value(
                &mut self.config.search_mode,
                SearchMode::Substring,
                tr("substring"),
            );
            ui.radio_value(&mut self.config.search_mode, SearchMode::Fuzzy, tr("fuzzy"));
        });
        // Hotkey.
        ui.horizontal(|ui| {
            ui.label(tr("hotkey"));
            ui.text_edit_singleline(&mut self.hotkey_input);
        });
        // Rescan interval.
        ui.horizontal(|ui| {
            ui.label(tr("rescan"));
            ui.text_edit_singleline(&mut self.rescan_input);
        });

        if ui.button(tr("save")).clicked() {
            self.save_settings();
        }
        ui.add_space(4.0);
        ui.separator();
    }
}

impl eframe::App for ZapFindApp {
    // eframe 0.38 calls `ui` (not `update`) with the root `Ui`.
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Apply the configured theme (cheap; egui deduplicates visuals).
        match self.config.theme {
            Theme::Dark => ui.ctx().set_visuals(egui::Visuals::dark()),
            Theme::Light => ui.ctx().set_visuals(egui::Visuals::light()),
        }

        self.drain_worker();

        // Global hotkey toggles window visibility.
        if hotkey::hotkey_pressed() {
            self.visible = !self.visible;
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Visible(self.visible));
        }
        // Tray menu.
        if let Some(id) = tray::menu_event() {
            match id.as_str() {
                "open" => {
                    self.visible = true;
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Visible(true));
                }
                "pause" => {
                    let now_paused = !self.paused.load(Ordering::Relaxed);
                    self.paused.store(now_paused, Ordering::Relaxed);
                    if !now_paused {
                        self.reindex.store(true, Ordering::Relaxed);
                    }
                }
                "quit" => {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
                _ => {}
            }
        }

        let paused_now = self.paused.load(Ordering::Relaxed);
        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("ZapFind");
                ui.label("Find it, fast.");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button(tr("settings")).clicked() {
                        self.show_settings = !self.show_settings;
                    }
                });
            });

            if self.show_settings {
                self.render_settings(ui);
            }

            // Search box.
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text(tr("hint"))
                    .desired_width(f32::INFINITY),
            );
            if response.changed() {
                self.selected = 0;
                self.run_search();
            }
            // Take focus on launch, but never steal it from a settings field.
            if !self.show_settings && !ui.memory(|m| m.focused().is_some()) {
                response.request_focus();
            }

            // Keyboard navigation.
            let mut open_requested = false;
            let mut open_folder_requested = false;
            let mut copy_requested = false;
            ui.input(|i| {
                if i.key_pressed(egui::Key::ArrowDown) && !self.results.is_empty() {
                    self.selected = (self.selected + 1).min(self.results.len() - 1);
                }
                if i.key_pressed(egui::Key::ArrowUp) && !self.results.is_empty() {
                    self.selected = self.selected.saturating_sub(1);
                }
                if i.key_pressed(egui::Key::Enter) {
                    if i.modifiers.command {
                        open_folder_requested = true;
                    } else {
                        open_requested = true;
                    }
                }
                if i.modifiers.command && i.key_pressed(egui::Key::C) {
                    copy_requested = true;
                }
                if i.key_pressed(egui::Key::Escape) {
                    if self.query.is_empty() {
                        self.visible = false;
                        ui.ctx()
                            .send_viewport_cmd(egui::ViewportCommand::Visible(false));
                    } else {
                        self.query.clear();
                        self.results.clear();
                    }
                }
            });
            if open_requested {
                self.open_selected();
            }
            if open_folder_requested {
                self.open_selected_folder();
            }
            if copy_requested {
                if let Some(hit) = self.results.get(self.selected) {
                    ui.ctx().copy_text(hit.path.clone());
                    self.status = format!("Copied: {}", hit.path);
                }
            }

            ui.add_space(8.0);

            // Results list — virtualised: only visible rows are rendered.
            // A single `show_rows` scroll area (not nested in another
            // ScrollArea) so scrolling actually works.
            if self.query.is_empty() {
                ui.weak(tr("type_to_search"));
                ui.add_space(4.0);
                ui.weak(tr("type_tip"));
            } else if self.results.is_empty() {
                ui.weak(format!("{} “{}”", tr("no_matches"), self.query));
                ui.add_space(4.0);
                ui.weak("Try a shorter query, or check the spelling.");
            } else {
                let total = self.results.len();
                ui.label(format!("{} {} — {}", total, tr("files"), self.status));
                egui::ScrollArea::vertical().show_rows(ui, 44.0, total, |ui, row_range| {
                    for idx in row_range {
                        let hit = &self.results[idx];
                        // Path::file_name is separator-aware: on Windows
                        // it splits on `\`, where rsplit('/') would show
                        // the whole path as the name.
                        let name = Path::new(&hit.path)
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| hit.path.clone());
                        let (size, modified, is_dir) =
                            self.meta.get(&hit.path).copied().unwrap_or((0, 0, false));
                        let detail = if is_dir {
                            format!("{} · {}", tr("folder"), hit.path)
                        } else {
                            format!(
                                "{} · {} · {}",
                                platform::format_size(size),
                                platform::format_timestamp(modified),
                                hit.path
                            )
                        };
                        // Own the path before any `&mut self` use below.
                        let path = hit.path.clone();
                        let icon = file_icon(&hit.path, is_dir);
                        let selected = idx == self.selected;
                        ui.horizontal(|ui| {
                            ui.weak(icon);
                            let resp = ui.selectable_label(selected, &name);
                            if resp.clicked() {
                                self.selected = idx;
                            }
                            if resp.double_clicked() {
                                self.selected = idx;
                                self.open_selected();
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button(tr("copy")).clicked() {
                                        ui.ctx().copy_text(path.clone());
                                        self.status = format!("Copied: {path}");
                                    }
                                    if ui.small_button(tr("folder")).clicked() {
                                        self.selected = idx;
                                        self.open_selected_folder();
                                    }
                                    if ui.small_button(tr("open")).clicked() {
                                        self.selected = idx;
                                        self.open_selected();
                                    }
                                },
                            );
                        });
                        ui.weak(detail);
                    }
                });
            }

            ui.add_space(8.0);
            ui.separator();
            ui.horizontal(|ui| {
                let last = match self.last_indexed {
                    Some(ts) => platform::format_timestamp(ts),
                    None => tr("never").to_string(),
                };
                ui.weak(format!(
                    "{}: {} {} · {}: {last} · {} · {}: {} · {}",
                    tr("indexed"),
                    self.indexed_count,
                    tr("files"),
                    tr("last_indexed"),
                    self.status,
                    tr("watch"),
                    self.watch_mode,
                    platform::os_name()
                ));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button(tr("reindex")).clicked() {
                        self.reindex.store(true, Ordering::Relaxed);
                    }
                    let label = if paused_now {
                        tr("resume")
                    } else {
                        tr("pause")
                    };
                    if ui.small_button(label).clicked() {
                        let now = !paused_now;
                        self.paused.store(now, Ordering::Relaxed);
                        if !now {
                            self.reindex.store(true, Ordering::Relaxed);
                        }
                    }
                });
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn file_icon_by_type() {
        assert_eq!(file_icon("/x/photo.jpg", false), "IMG");
        assert_eq!(file_icon("/x/report.pdf", false), "PDF");
        assert_eq!(file_icon("/x/notes.txt", false), "TXT");
        assert_eq!(file_icon("/x/sheet.xlsx", false), "SHEET");
        assert_eq!(file_icon("/x/main.rs", false), "CODE");
        assert_eq!(file_icon("/x/archive.zip", false), "ARCHIVE");
        assert_eq!(file_icon("/x/folder", true), "DIR");
        assert_eq!(file_icon("/x/unknown.xyz", false), "FILE");
    }

    /// End-to-end worker test (headless, no window): the background worker
    /// loads the saved index, indexes a temp root, and reports a file
    /// created afterwards through the live watcher — all without touching
    /// any user file outside the temp dir.
    #[test]
    fn worker_indexes_and_watches_live() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path().to_path_buf();
        std::fs::write(root.join("first.txt"), b"one").unwrap();

        let config = Config {
            roots: vec![root.clone()],
            rescan_interval_secs: 3_600, // no periodic rescan in test
            ..Config::default()
        };
        let db_path = dir.path().join("zapfind.db");

        let (tx, rx) = channel();
        let paused = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let reindex = Arc::new(AtomicBool::new(false));
        let handle = spawn_index_worker(
            config,
            db_path,
            tx,
            Arc::clone(&paused),
            Arc::clone(&stop),
            Arc::clone(&reindex),
        );

        // Wait for a snapshot that contains first.txt (initial empty
        // snapshot comes first, then the post-index one).
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut saw_first = false;
        while Instant::now() < deadline {
            match rx.recv_timeout(Duration::from_secs(1)) {
                Ok(IndexMsg::Snapshot { paths, .. }) => {
                    if paths.iter().any(|p| p.ends_with("first.txt")) {
                        saw_first = true;
                        break;
                    }
                }
                Ok(_) => {}
                Err(_) => {}
            }
        }
        assert!(saw_first, "worker never indexed first.txt");

        // Create a second file — the live watcher must report it.
        std::fs::write(root.join("second.txt"), b"two").unwrap();
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut saw_second = false;
        while Instant::now() < deadline {
            match rx.recv_timeout(Duration::from_secs(1)) {
                Ok(IndexMsg::Upsert(entry)) => {
                    if entry.path.ends_with("second.txt") {
                        saw_second = true;
                        break;
                    }
                }
                Ok(IndexMsg::Snapshot { paths, .. }) => {
                    if paths.iter().any(|p| p.ends_with("second.txt")) {
                        saw_second = true;
                        break;
                    }
                }
                Ok(_) => {}
                Err(_) => {}
            }
        }
        assert!(saw_second, "watcher never reported second.txt");

        // Rename it — the old name must disappear and the new one appear.
        std::fs::rename(root.join("second.txt"), root.join("third.txt")).unwrap();
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut saw_third = false;
        let mut saw_second_removed = false;
        while Instant::now() < deadline {
            match rx.recv_timeout(Duration::from_secs(1)) {
                Ok(IndexMsg::Upsert(entry)) => {
                    if entry.path.ends_with("third.txt") {
                        saw_third = true;
                    }
                }
                Ok(IndexMsg::Removed(path)) => {
                    if path.ends_with("second.txt") {
                        saw_second_removed = true;
                    }
                }
                Ok(IndexMsg::Snapshot { paths, .. }) => {
                    if paths.iter().any(|p| p.ends_with("third.txt"))
                        && !paths.iter().any(|p| p.ends_with("second.txt"))
                    {
                        saw_third = true;
                        saw_second_removed = true;
                    }
                }
                Ok(_) => {}
                Err(_) => {}
            }
            if saw_third && saw_second_removed {
                break;
            }
        }
        assert!(saw_third, "watcher never reported third.txt after rename");
        assert!(
            saw_second_removed,
            "old name second.txt still in the index after rename"
        );

        // Delete it — the watcher must report the removal.
        std::fs::remove_file(root.join("third.txt")).unwrap();
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut saw_removed = false;
        while Instant::now() < deadline {
            match rx.recv_timeout(Duration::from_secs(1)) {
                Ok(IndexMsg::Removed(path)) => {
                    if path.ends_with("third.txt") {
                        saw_removed = true;
                        break;
                    }
                }
                Ok(IndexMsg::Snapshot { paths, .. }) => {
                    if !paths.iter().any(|p| p.ends_with("third.txt")) {
                        saw_removed = true;
                        break;
                    }
                }
                Ok(_) => {}
                Err(_) => {}
            }
        }
        stop.store(true, Ordering::Relaxed);
        let _ = handle.join();
        assert!(saw_removed, "watcher never reported third.txt as removed");
    }
}
