// ZapFind — in-memory fuzzy search (nucleo).
// SPDX-License-Identifier: Apache-2.0
//
//! Live search runs entirely in memory over the paths loaded from SQLite
//! (plan §4.4, §4.5). No disk I/O happens while typing — that is what makes
//! results instant (<50 ms target for 1M files, plan §7.1).
//!
//! Fase 1 matches per item with nucleo's `Pattern::score` (index-based
//! so duplicate file names in different folders are handled) and ranks
//! file-name matches above parent-folder matches. Lower-cased paths and
//! file names are cached when the index is loaded, so a keystroke never
//! allocates 250,000 lowercase copies — that is what keeps substring
//! search under the 50 ms target at 250k files.

use nucleo::pattern::{CaseMatching, Normalization, Pattern};
use nucleo::{Config, Matcher, Utf32Str};

/// One search hit: the matched path and its fuzzy score (higher = better).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub path: String,
    pub score: u32,
}

/// In-memory search engine. Holds all indexed paths as plain strings,
/// plus cached lower-cased paths and file names (built once when the
/// index is loaded, so searching allocates nothing per keystroke).
#[derive(Debug, Default)]
pub struct SearchEngine {
    items: Vec<String>,
    lower: Vec<String>,
    names: Vec<String>,
    lower_names: Vec<String>,
}

fn derive_caches(items: &[String]) -> (Vec<String>, Vec<String>, Vec<String>) {
    let lower = items.iter().map(|p| p.to_lowercase()).collect();
    let names: Vec<String> = items
        .iter()
        .map(|p| SearchEngine::basename(p).to_string())
        .collect();
    let lower_names = names.iter().map(|n| n.to_lowercase()).collect();
    (lower, names, lower_names)
}

impl SearchEngine {
    pub fn new(items: Vec<String>) -> Self {
        let (lower, names, lower_names) = derive_caches(&items);
        Self {
            items,
            lower,
            names,
            lower_names,
        }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Replace the whole in-memory index (used when the background indexer
    /// finishes a full run and hands over a fresh snapshot).
    pub fn set_items(&mut self, items: Vec<String>) {
        let (lower, names, lower_names) = derive_caches(&items);
        self.items = items;
        self.lower = lower;
        self.names = names;
        self.lower_names = lower_names;
    }

    /// Add one path (live watcher event). No-op when already present.
    pub fn add_path(&mut self, path: String) {
        if !self.items.contains(&path) {
            self.lower.push(path.to_lowercase());
            let name = Self::basename(&path).to_string();
            self.lower_names.push(name.to_lowercase());
            self.names.push(name);
            self.items.push(path);
        }
    }

    /// Remove one path and every path below it (live watcher delete).
    pub fn remove_path(&mut self, path: &str) {
        let prefix = format!("{path}/");
        let mut keep = vec![true; self.items.len()];
        for (i, p) in self.items.iter().enumerate() {
            if p == path || p.starts_with(&prefix) {
                keep[i] = false;
            }
        }
        let mut idx = 0;
        self.items.retain(|_| {
            let k = keep[idx];
            idx += 1;
            k
        });
        let mut idx = 0;
        self.lower.retain(|_| {
            let k = keep[idx];
            idx += 1;
            k
        });
        let mut idx = 0;
        self.names.retain(|_| {
            let k = keep[idx];
            idx += 1;
            k
        });
        let mut idx = 0;
        self.lower_names.retain(|_| {
            let k = keep[idx];
            idx += 1;
            k
        });
    }

    fn basename(path: &str) -> &str {
        path.rsplit('/').next().unwrap_or(path)
    }

    /// Shared ranking: best score first; ties broken by shorter path,
    /// then alphabetical. A hit whose *file name* matches outranks a hit
    /// that only matches somewhere in a parent directory — users search
    /// for file names, not folder names.
    fn rank(mut hits: Vec<SearchHit>) -> Vec<SearchHit> {
        hits.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then(a.path.len().cmp(&b.path.len()))
                .then(a.path.cmp(&b.path))
        });
        hits
    }

    /// Fuzzy search: letters need not be adjacent, e.g. `rpf` matches
    /// `report.pdf`. Scores the file name first (with a bonus); the full
    /// path is scored only when the name does not match — one nucleo
    /// score call per item in the common case, which keeps fuzzy search
    /// fast at 250k files. Ranks best first.
    pub fn search(&self, query: &str, limit: usize) -> Vec<SearchHit> {
        if query.is_empty() {
            return Vec::new();
        }
        const NAME_BONUS: u32 = 5_000;
        let pattern = Pattern::parse(query, CaseMatching::Smart, Normalization::Smart);
        let mut matcher = Matcher::new(Config::DEFAULT);
        // Match by index: file names are not unique across folders, so a
        // position-based loop (not `match_list`) is required.
        let mut scored: Vec<(usize, u32)> = Vec::new();
        let mut buf: Vec<char> = Vec::new();
        for (i, name) in self.names.iter().enumerate() {
            let score = match pattern.score(Utf32Str::new(name, &mut buf), &mut matcher) {
                Some(score) => score + NAME_BONUS,
                None => {
                    match pattern.score(Utf32Str::new(&self.items[i], &mut buf), &mut matcher) {
                        Some(score) => score,
                        None => continue,
                    }
                }
            };
            scored.push((i, score));
        }
        scored.sort_by_key(|a| std::cmp::Reverse(a.1));
        let hits: Vec<SearchHit> = scored
            .into_iter()
            .map(|(i, score)| SearchHit {
                path: self.items[i].clone(),
                score,
            })
            .collect();
        let mut hits = Self::rank(hits);
        hits.truncate(limit);
        hits
    }

    /// Substring search (default mode, like Everything): the query must
    /// appear as a contiguous substring, case-insensitive. A match in the
    /// file name outranks a match in a parent directory name.
    pub fn search_substring(&self, query: &str, limit: usize) -> Vec<SearchHit> {
        if query.is_empty() {
            return Vec::new();
        }
        let needle = query.to_lowercase();
        let hits: Vec<SearchHit> = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(i, path)| {
                // Cached lower-cased name/path — no allocation per query.
                if let Some(pos) = self.lower_names[i].find(&needle) {
                    // Name match: earliest position + shorter name = better.
                    Some(SearchHit {
                        path: path.clone(),
                        score: 2_000_000u32
                            .saturating_sub(pos as u32 * 100)
                            .saturating_sub(self.lower_names[i].len() as u32),
                    })
                } else {
                    self.lower[i].find(&needle).map(|pos| SearchHit {
                        path: path.clone(),
                        // Path-only match ranks below any name match.
                        score: 1_000_000u32.saturating_sub(pos as u32 * 10),
                    })
                }
            })
            .collect();
        let mut hits = Self::rank(hits);
        hits.truncate(limit);
        hits
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> SearchEngine {
        SearchEngine::new(vec![
            "/home/user/report.pdf".into(),
            "/home/user/my-report-final.docx".into(),
            "/home/user/photos/vacation.jpg".into(),
            "/home/user/notes.txt".into(),
        ])
    }

    #[test]
    fn substring_finds_report() {
        let hits = engine().search_substring("rep", 10);
        assert_eq!(hits.len(), 2);
        assert!(hits
            .iter()
            .all(|h| h.path.contains("report") || h.path.contains("Report")));
    }

    #[test]
    fn fuzzy_finds_report() {
        let hits = engine().search("rpf", 10);
        assert!(!hits.is_empty());
        assert_eq!(hits[0].path, "/home/user/report.pdf");
    }

    #[test]
    fn empty_query_returns_nothing() {
        assert!(engine().search("", 10).is_empty());
        assert!(engine().search_substring("", 10).is_empty());
    }

    #[test]
    fn no_match_returns_nothing() {
        assert!(engine().search("zzzqqq", 10).is_empty());
    }

    #[test]
    fn name_match_outranks_folder_match() {
        // "rep" appears in the folder name of the first path and in the
        // file name of the second — the file-name hit must come first.
        let engine = SearchEngine::new(vec![
            "/home/user/report-folder/notes.txt".into(),
            "/home/user/other/report.pdf".into(),
        ]);
        let hits = engine.search_substring("rep", 10);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].path, "/home/user/other/report.pdf");
    }

    #[test]
    fn limit_is_respected() {
        let engine = SearchEngine::new(vec![
            "/a/report-1.txt".into(),
            "/a/report-2.txt".into(),
            "/a/report-3.txt".into(),
        ]);
        assert_eq!(engine.search_substring("report", 2).len(), 2);
        assert_eq!(engine.search("rpt", 1).len(), 1);
    }

    #[test]
    fn add_and_remove_path() {
        let mut engine = engine();
        engine.add_path("/home/user/new-file.txt".into());
        assert_eq!(engine.len(), 5);
        assert!(!engine.search_substring("new-file", 10).is_empty());
        engine.add_path("/home/user/new-file.txt".into());
        assert_eq!(engine.len(), 5, "duplicate add must be a no-op");
        engine.remove_path("/home/user/photos");
        assert_eq!(engine.len(), 4);
        assert!(engine.search_substring("vacation", 10).is_empty());
    }
}
