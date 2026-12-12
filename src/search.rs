// ZapFind — in-memory fuzzy search (nucleo).
// SPDX-License-Identifier: Apache-2.0
//
//! Live search runs entirely in memory over the paths loaded from SQLite
//! (plan §4.4, §4.5). No disk I/O happens while typing — that is what makes
//! results instant (<50 ms target for 1M files, plan §7.1).
//!
//! Fase 0 uses nucleo's `Pattern::match_list` (simple, testable).
//! Fase 1 will switch to the streaming `Nucleo` injector for incremental
//! results while typing.

use nucleo::pattern::{CaseMatching, Normalization, Pattern};
use nucleo::{Config, Matcher};

/// One search hit: the matched path and its fuzzy score (higher = better).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub path: String,
    pub score: u32,
}

/// In-memory search engine. Holds all indexed paths as plain strings.
#[derive(Debug, Default)]
pub struct SearchEngine {
    items: Vec<String>,
}

impl SearchEngine {
    pub fn new(items: Vec<String>) -> Self {
        Self { items }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Fuzzy search: letters need not be adjacent, e.g. `rpf` matches
    /// `report.pdf`. Results are sorted by score, best first.
    pub fn search(&self, query: &str, limit: usize) -> Vec<SearchHit> {
        if query.is_empty() {
            return Vec::new();
        }
        let pattern = Pattern::parse(query, CaseMatching::Smart, Normalization::Smart);
        let mut matcher = Matcher::new(Config::DEFAULT);
        let mut hits: Vec<SearchHit> = pattern
            .match_list(self.items.iter(), &mut matcher)
            .into_iter()
            .map(|(path, score)| SearchHit {
                path: path.clone(),
                score,
            })
            .collect();
        // Best score first; ties broken by shorter path, then alphabetical.
        hits.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then(a.path.len().cmp(&b.path.len()))
                .then(a.path.cmp(&b.path))
        });
        hits.truncate(limit);
        hits
    }

    /// Substring search (default mode, like Everything): the query must
    /// appear as a contiguous substring, case-insensitive.
    pub fn search_substring(&self, query: &str, limit: usize) -> Vec<SearchHit> {
        if query.is_empty() {
            return Vec::new();
        }
        let needle = query.to_lowercase();
        let mut hits: Vec<SearchHit> = self
            .items
            .iter()
            .filter_map(|path| {
                let lower = path.to_lowercase();
                lower.find(&needle).map(|pos| SearchHit {
                    path: path.clone(),
                    // Earlier match + shorter path = better.
                    score: (1_000_000u32).saturating_sub(pos as u32 * 100),
                })
            })
            .collect();
        hits.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then(a.path.len().cmp(&b.path.len()))
                .then(a.path.cmp(&b.path))
        });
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
}
