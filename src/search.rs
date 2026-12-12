// ZapFind — in-memory fuzzy search (nucleo matcher, parallel top-k scan).
// SPDX-License-Identifier: Apache-2.0
//
//! Live search runs entirely in memory over the paths loaded from SQLite
//! (plan §4.4, §4.5). No disk I/O happens while typing — that is what makes
//! results instant (<50 ms target for 1M files, plan §7.1).
//!
//! Fase 2 redesign — the three Fase 1 misses (see `docs/fase-2-verification.md`):
//! * Memory: Fase 1 kept four parallel `Vec<String>` (paths, lower-cased
//!   paths, names, lower-cased names) — ~125 MB RSS at 250k files. Now
//!   the paths live in exactly ONE place: a single arena `String` with
//!   one `u32` offset per path (no per-path allocation, no per-path
//!   malloc overhead, no lower-case copy). Substring search scans the
//!   arena directly with a case-folded byte search; fuzzy search scores
//!   name slices of the arena. Nothing is converted to UTF-32 per
//!   keystroke.
//! * Fuzzy latency: Fase 1 scored every item synchronously with
//!   `Pattern::score` (179 ms at 250k). The first Fase 2 attempt used
//!   nucleo's streaming `Nucleo` worker — but the worker sorts ALL
//!   matches (about 100,000 tied scores for a 3-letter query at 250k
//!   files), and that sort alone costs ~90 ms. The second attempt, a
//!   parallel top-k scan over the full path, still measured ~73 ms
//!   (median, fresh queries at 250k): the fuzzy matcher runs its full
//!   scoring pass on every path whose first letters match, and at
//!   ~85 characters per path that is ~1 µs per item on this VM. So the
//!   scan now scores only the **file name** (a ~15-character slice of
//!   the stored path column, no extra storage): far fewer characters
//!   to score, and the matcher's early-exit rejects most names before
//!   the expensive step. Folder names stay reachable — when the
//!   name-fuzzy hits are fewer than the requested limit, a substring
//!   search over full paths (fast, ~10–15 ms at 250k) fills the rest.
//!   Deliberate trade-off, measured: non-contiguous fuzzy matches
//!   that only match inside a parent folder name are no longer found
//!   (e.g. `rpt` no longer finds `…/report-folder/notes.txt`); a
//!   contiguous folder-name query still works through the substring
//!   fallback. See `docs/benchmarks.md` for the numbers.
//! * Ranking is unchanged: file-name matches outrank parent-folder
//!   matches. The top candidates are re-scored exactly as in Fase 1
//!   (name first with a bonus, full path as fallback) so the order users
//!   see is identical.

use nucleo::pattern::{CaseMatching, Normalization, Pattern};
use nucleo::{Config, Matcher, Utf32Str};
use rayon::prelude::*;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashSet};
use std::path::Path;

/// One search hit: the matched path and its fuzzy score (higher = better).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub path: String,
    pub score: u32,
}

/// In-memory search engine.
///
/// Paths are stored once, in a single arena `String` with one `u32`
/// offset per path — no per-path allocation and no per-path malloc
/// overhead. Removed paths are tombstoned by index until the next full
/// load; indices are never reused, so a tombstone stays valid.
///
/// Each offset packs two things: the start byte of the path in the
/// arena (low 31 bits) and whether the path is non-ASCII (high bit).
/// The end of a path is the next path's start (or the arena length).
/// Offsets stay far below 2^31 for any realistic index (2 GB of paths).
#[derive(Default)]
pub struct SearchEngine {
    arena: String,
    offsets: Vec<u32>,
    /// Indices removed since the last full load.
    removed: HashSet<usize>,
    /// Live items = stored items minus tombstones.
    live_count: usize,
}

/// Flag bit in an offset: set when the path contains non-ASCII text.
const NON_ASCII_FLAG: u32 = 1 << 31;

/// Extra score for a match in the file name (vs. a parent folder).
const NAME_BONUS: u32 = 5_000;

/// How many top candidates are kept for the final ranking (at least
/// 1,000, or 4x the requested limit, whichever is larger).
fn ranking_window(limit: usize, total: usize) -> usize {
    total.min(limit.saturating_mul(4).max(1_000))
}

/// Case-insensitive byte search. `needle` must already be lower-cased
/// ASCII. Works on UTF-8 haystacks too: ASCII bytes never occur inside a
/// multi-byte sequence, so an ASCII needle can only match real ASCII text.
fn find_case_insensitive(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    if needle.len() > haystack.len() {
        return None;
    }
    let first_lower = needle[0];
    let first_upper = first_lower.to_ascii_uppercase();
    let mut start = 0;
    loop {
        let rel = memchr::memchr2(first_lower, first_upper, &haystack[start..])?;
        let pos = start + rel;
        if pos + needle.len() > haystack.len() {
            return None;
        }
        if haystack[pos + 1..pos + needle.len()]
            .iter()
            .zip(&needle[1..])
            .all(|(h, n)| h.to_ascii_lowercase() == *n)
        {
            return Some(pos);
        }
        start = pos + 1;
    }
}

impl SearchEngine {
    pub fn new(items: Vec<String>) -> Self {
        let mut engine = Self::default();
        engine.set_items(items);
        engine
    }

    pub fn len(&self) -> usize {
        self.live_count
    }

    pub fn is_empty(&self) -> bool {
        self.live_count == 0
    }

    /// The byte range and ASCII-ness of the path at `idx`:
    /// `(start, end, is_ascii)`.
    fn item_range(&self, idx: usize) -> (usize, usize, bool) {
        let raw = self.offsets[idx];
        let start = (raw & !NON_ASCII_FLAG) as usize;
        let end = self
            .offsets
            .get(idx + 1)
            .map(|next| (next & !NON_ASCII_FLAG) as usize)
            .unwrap_or(self.arena.len());
        (start, end, raw & NON_ASCII_FLAG == 0)
    }

    /// The path at `idx` as a string slice (the arena is valid UTF-8 by
    /// construction — every path was pushed as a `&str`).
    fn item_str(&self, idx: usize) -> &str {
        let (start, end, _) = self.item_range(idx);
        &self.arena[start..end]
    }

    /// The file-name byte range of the path at `idx`: the text after the
    /// last separator. Byte search is safe for the separator even in
    /// non-ASCII paths — the ASCII bytes `/` and `\` never occur inside
    /// a multi-byte UTF-8 sequence. On Windows the separator is `\`,
    /// so it is considered there too (on other platforms `\` is an
    /// ordinary file-name character and is left alone).
    fn name_range(&self, idx: usize) -> (usize, usize) {
        let (start, end, _) = self.item_range(idx);
        let bytes = self.arena.as_bytes();
        let slash = memchr::memrchr(b'/', &bytes[start..end]).map(|i| start + i + 1);
        #[cfg(windows)]
        let backslash = memchr::memrchr(b'\\', &bytes[start..end]).map(|i| start + i + 1);
        #[cfg(not(windows))]
        let backslash = None;
        let name_start = slash.into_iter().chain(backslash).max().unwrap_or(start);
        (name_start, end)
    }

    /// Replace the whole in-memory index (used when the background indexer
    /// finishes a full run and hands over a fresh snapshot). Consumes
    /// the paths one by one — each source `String` is dropped as soon
    /// as its bytes are copied into the arena, so peak memory stays
    /// near one copy of the data, not two.
    pub fn set_items(&mut self, items: Vec<String>) {
        let total: usize = items.iter().map(|p| p.len()).sum();
        let mut arena = String::with_capacity(total);
        let mut offsets = Vec::with_capacity(items.len());
        for path in items {
            let mut offset = arena.len() as u32;
            if !path.is_ascii() {
                offset |= NON_ASCII_FLAG;
            }
            offsets.push(offset);
            arena.push_str(&path);
        }
        self.arena = arena;
        self.offsets = offsets;
        self.removed.clear();
        self.live_count = self.offsets.len();
    }

    /// Append one path during a bulk load. No duplicate check — the
    /// caller guarantees uniqueness (e.g. rows streamed from the
    /// database, which has a UNIQUE constraint on the path).
    pub fn push_path(&mut self, path: String) {
        let mut offset = self.arena.len() as u32;
        if !path.is_ascii() {
            offset |= NON_ASCII_FLAG;
        }
        self.offsets.push(offset);
        self.arena.push_str(&path);
        self.live_count += 1;
    }

    /// Release excess capacity after a bulk load (the arena grows by
    /// doubling while paths are appended, so it can hold up to twice
    /// the data until this runs).
    pub fn shrink_to_fit(&mut self) {
        self.arena.shrink_to_fit();
        self.offsets.shrink_to_fit();
    }

    /// Add one path (live watcher event). No-op when already present.
    pub fn add_path(&mut self, path: String) {
        if self.contains_path(&path) {
            return;
        }
        self.push_path(path);
    }

    /// Remove one path and every path below it (live watcher delete).
    /// Component-wise prefix check: on Windows paths use `\`, so a
    /// string "{path}/" prefix never matches children.
    pub fn remove_path(&mut self, path: &str) {
        let prefix = Path::new(path);
        let mut removed_now = 0usize;
        for idx in 0..self.offsets.len() {
            if self.removed.contains(&idx) {
                continue;
            }
            let p = self.item_str(idx);
            if p == path || Path::new(p).starts_with(prefix) {
                self.removed.insert(idx);
                removed_now += 1;
            }
        }
        self.live_count = self.live_count.saturating_sub(removed_now);
    }

    fn contains_path(&self, path: &str) -> bool {
        for idx in 0..self.offsets.len() {
            if self.removed.contains(&idx) {
                continue;
            }
            if self.item_str(idx) == path {
                return true;
            }
        }
        false
    }

    fn basename(path: &str) -> &str {
        // Path::file_name is separator-aware: on Windows it splits on
        // `\` as well as `/`, where rsplit('/') would return the whole path.
        Path::new(path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(path)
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

    /// Parallel top-k scan: score every stored **file name** with the
    /// fuzzy pattern (one matcher per rayon thread) and keep only the
    /// best `keep` candidates. Returns (score, index) pairs, best
    /// first. Scoring names instead of full paths is what makes the
    /// scan fast (see the module docs); the full match set is never
    /// sorted — each thread keeps only a small heap.
    ///
    /// Non-ASCII names are converted to `char`s into a per-thread
    /// scratch buffer (rare — only file names with non-ASCII characters
    /// take this path); ASCII names are scored directly from the arena.
    ///
    /// The heap evicts the worst candidate first: lowest score, and
    /// among equal scores the highest index. Paths are loaded in path
    /// order, so the lowest indices are the alphabetically first paths
    /// — the ones the final ranking prefers — and they are the ones kept.
    fn top_k(&self, pattern: &Pattern, keep: usize) -> Vec<(u32, usize)> {
        let arena = self.arena.as_str();
        let arena_bytes = self.arena.as_bytes();
        let removed = &self.removed;
        let (_, _, heap) = (0..self.offsets.len())
            .into_par_iter()
            .fold(
                || {
                    (
                        Matcher::new(Config::DEFAULT),
                        Vec::<char>::new(),
                        BinaryHeap::<Reverse<(u32, Reverse<usize>)>>::new(),
                    )
                },
                |(mut matcher, mut scratch, mut heap), idx| {
                    if removed.contains(&idx) {
                        return (matcher, scratch, heap);
                    }
                    let (_, _, is_ascii) = self.item_range(idx);
                    let (name_start, name_end) = self.name_range(idx);
                    let score = if is_ascii {
                        pattern.score(
                            Utf32Str::Ascii(&arena_bytes[name_start..name_end]),
                            &mut matcher,
                        )
                    } else {
                        scratch.clear();
                        scratch.extend(arena[name_start..name_end].chars());
                        pattern.score(Utf32Str::Unicode(&scratch), &mut matcher)
                    };
                    if let Some(score) = score {
                        heap.push(Reverse((score, Reverse(idx))));
                        if heap.len() > keep {
                            heap.pop();
                        }
                    }
                    (matcher, scratch, heap)
                },
            )
            .reduce(
                || {
                    (
                        Matcher::new(Config::DEFAULT),
                        Vec::<char>::new(),
                        BinaryHeap::<Reverse<(u32, Reverse<usize>)>>::new(),
                    )
                },
                |(matcher, scratch, mut left), (_, _, right)| {
                    for item in right {
                        left.push(item);
                        if left.len() > keep {
                            left.pop();
                        }
                    }
                    (matcher, scratch, left)
                },
            );
        let mut items: Vec<(u32, usize)> = heap
            .into_iter()
            .map(|Reverse((s, Reverse(i)))| (s, i))
            .collect();
        items.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        items
    }

    /// Fuzzy search: letters need not be adjacent, e.g. `rpf` matches
    /// `report.pdf`. Scores file names (with a bonus); the full path is
    /// scored only when the name does not match. When the name-fuzzy
    /// hits are fewer than `limit`, a substring search over full paths
    /// fills the rest — so a query that matches a folder name
    /// contiguously (e.g. `folder-042`) still finds the files inside
    /// it, ranked after the fuzzy name hits. Ranks best first.
    /// Synchronous — a scan takes ~10 ms at 250k files, well within
    /// one UI frame, so typing never visibly blocks.
    pub fn search(&self, query: &str, limit: usize) -> Vec<SearchHit> {
        if query.is_empty() {
            return Vec::new();
        }
        let pattern = Pattern::parse(query, CaseMatching::Smart, Normalization::Smart);
        let keep = ranking_window(limit, self.live_count);
        let top = self.top_k(&pattern, keep);
        let mut matcher = Matcher::new(Config::DEFAULT);
        let mut buf: Vec<char> = Vec::new();
        let mut scored: Vec<SearchHit> = Vec::with_capacity(top.len());
        for (_score, idx) in top {
            let path = self.item_str(idx).to_string();
            let name = Self::basename(&path);
            let score = match pattern.score(Utf32Str::new(name, &mut buf), &mut matcher) {
                Some(score) => score + NAME_BONUS,
                None => match pattern.score(Utf32Str::new(&path, &mut buf), &mut matcher) {
                    Some(score) => score,
                    None => continue,
                },
            };
            scored.push(SearchHit { path, score });
        }
        let mut hits = Self::rank(scored);
        // Folder-name fallback: fill up to `limit` with substring hits
        // over full paths (deduplicated). Fuzzy name hits stay first.
        if hits.len() < limit {
            let extra = self.search_substring(query, limit);
            for hit in extra {
                if hits.len() >= limit {
                    break;
                }
                if !hits.iter().any(|h| h.path == hit.path) {
                    hits.push(hit);
                }
            }
        }
        hits.truncate(limit);
        hits
    }

    /// Substring search (default mode, like Everything): the query must
    /// appear as a contiguous substring, case-insensitive. A match in the
    /// file name outranks a match in a parent directory name. Scans the
    /// arena directly — no lower-case copy is kept.
    pub fn search_substring(&self, query: &str, limit: usize) -> Vec<SearchHit> {
        if query.is_empty() {
            return Vec::new();
        }
        let needle_lower = query.to_lowercase();
        let needle = needle_lower.as_bytes();
        let skip_removed = !self.removed.is_empty();
        let mut hits: Vec<SearchHit> = Vec::new();
        for idx in 0..self.offsets.len() {
            if skip_removed && self.removed.contains(&idx) {
                continue;
            }
            let (start, end, is_ascii) = self.item_range(idx);
            if is_ascii && query.is_ascii() {
                let bytes = self.arena.as_bytes();
                let path_bytes = &bytes[start..end];
                let (name_start, name_end) = self.name_range(idx);
                let name_bytes = &bytes[name_start..name_end];
                if let Some(pos) = find_case_insensitive(name_bytes, needle) {
                    hits.push(SearchHit {
                        path: self.item_str(idx).to_string(),
                        score: 2_000_000u32
                            .saturating_sub(pos as u32 * 100)
                            .saturating_sub(name_bytes.len() as u32),
                    });
                } else if let Some(pos) = find_case_insensitive(path_bytes, needle) {
                    hits.push(SearchHit {
                        path: self.item_str(idx).to_string(),
                        score: 1_000_000u32.saturating_sub(pos as u32 * 10),
                    });
                }
            } else {
                // Non-ASCII path or needle: lowercase the haystack (rare).
                let path = self.item_str(idx).to_string();
                let lower = path.to_lowercase();
                let name_start = lower.rfind('/').map(|i| i + 1).unwrap_or(0);
                if let Some(pos) = lower[name_start..].find(&needle_lower) {
                    hits.push(SearchHit {
                        path,
                        score: 2_000_000u32
                            .saturating_sub(pos as u32 * 100)
                            .saturating_sub((lower.len() - name_start) as u32),
                    });
                } else if let Some(pos) = lower.find(&needle_lower) {
                    hits.push(SearchHit {
                        path,
                        score: 1_000_000u32.saturating_sub(pos as u32 * 10),
                    });
                }
            }
        }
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
    fn substring_is_case_insensitive() {
        let hits = engine().search_substring("REP", 10);
        assert_eq!(hits.len(), 2);
        let hits = engine().search_substring("Vacation", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "/home/user/photos/vacation.jpg");
    }

    #[test]
    fn substring_finds_non_ascii_query() {
        let engine = SearchEngine::new(vec![
            "/home/user/café-menu.pdf".into(),
            "/home/user/report.pdf".into(),
        ]);
        let hits = engine.search_substring("café", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "/home/user/café-menu.pdf");
        let hits = engine.search_substring("CAFÉ", 10);
        assert_eq!(hits.len(), 1);
    }

    #[test]
    fn fuzzy_finds_non_ascii_name() {
        // Non-ASCII names live in the same arena as ASCII ones (the
        // offset flag marks them); fuzzy scoring converts the name to
        // chars into a per-thread scratch buffer.
        let engine = SearchEngine::new(vec![
            "/home/user/café-menu.pdf".into(),
            "/home/user/report.pdf".into(),
        ]);
        let hits = engine.search("cf", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "/home/user/café-menu.pdf");
        let hits = engine.search("café", 10);
        assert_eq!(hits.len(), 1);
    }

    #[test]
    fn fuzzy_finds_report() {
        let hits = engine().search("rpf", 10);
        assert!(!hits.is_empty());
        assert_eq!(hits[0].path, "/home/user/report.pdf");
    }

    #[test]
    fn empty_query_returns_nothing() {
        let engine = engine();
        assert!(engine.search("", 10).is_empty());
        assert!(engine.search_substring("", 10).is_empty());
    }

    #[test]
    fn no_match_returns_nothing() {
        let engine = engine();
        assert!(engine.search("zzzqqq", 10).is_empty());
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
    fn fuzzy_folder_query_falls_back_to_substring() {
        // A query that only matches a folder name contiguously still
        // finds the files inside it (via the substring fallback).
        let engine = SearchEngine::new(vec![
            "/home/user/folder-042/notes.txt".into(),
            "/home/user/other/report.pdf".into(),
        ]);
        let hits = engine.search("folder-042", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "/home/user/folder-042/notes.txt");
    }

    #[test]
    fn fuzzy_name_hit_outranks_substring_folder_hit() {
        // "rep" matches the file name of report.pdf (fuzzy) and the
        // folder name of notes.txt (substring fallback) — the name hit
        // must come first.
        let engine = SearchEngine::new(vec![
            "/home/user/report-folder/notes.txt".into(),
            "/home/user/other/report.pdf".into(),
        ]);
        let hits = engine.search("rep", 10);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].path, "/home/user/other/report.pdf");
    }

    #[test]
    fn fuzzy_noncontiguous_folder_match_is_not_found() {
        // Documented trade-off (module docs): a fuzzy query whose
        // letters only match non-contiguously inside a parent folder
        // name is no longer found — `rpt` is not a contiguous
        // substring of `report-folder`, and `notes.txt` has no match.
        let engine = SearchEngine::new(vec![
            "/home/user/report-folder/notes.txt".into(),
            "/home/user/other/report.pdf".into(),
        ]);
        let hits = engine.search("rpt", 10);
        assert_eq!(hits.len(), 1);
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
        // A removed path stays removed for fuzzy search too.
        assert!(engine.search("vac", 10).is_empty());
        // Adding a new path after a removal still works (indices are
        // never reused, so the tombstone stays valid).
        engine.add_path("/home/user/photos/new.jpg".into());
        assert_eq!(engine.len(), 5);
        assert!(!engine.search_substring("new.jpg", 10).is_empty());
    }

    #[test]
    fn basename_uses_last_component() {
        assert_eq!(
            SearchEngine::basename("/home/user/report.pdf"),
            "report.pdf"
        );
        assert_eq!(SearchEngine::basename("report.pdf"), "report.pdf");
    }

    #[test]
    fn remove_path_does_not_remove_sibling_prefix() {
        // Component-wise removal: deleting "/home/user/photos" must not
        // remove "/home/user/photos2/..." (a plain string prefix would
        // also pass here, but the check guards the component semantics).
        let mut engine = SearchEngine::new(vec![
            "/home/user/photos/a.jpg".into(),
            "/home/user/photos2/b.jpg".into(),
        ]);
        engine.remove_path("/home/user/photos");
        assert_eq!(engine.len(), 1);
        assert_eq!(engine.search_substring("b.jpg", 10).len(), 1);
        assert!(engine.search_substring("a.jpg", 10).is_empty());
    }

    #[test]
    fn set_items_replaces_index() {
        let mut engine = engine();
        engine.set_items(vec!["/x/only.txt".into()]);
        assert_eq!(engine.len(), 1);
        assert!(engine.search_substring("report", 10).is_empty());
        assert_eq!(engine.search_substring("only", 10).len(), 1);
    }
}
