# ZapFind Index Format (v2)

Specification of the local index. Implements plan §4.5.

## Overview

ZapFind keeps its index in two layers:

| Layer | Technology | Purpose |
|---|---|---|
| Persistence (disk) | SQLite via `rusqlite` (`zapfind.db`) | Survives restarts — startup loads it instead of re-walking. |
| Live search (memory) | nucleo injector columns (one copy of each path) | Search runs in memory; no disk I/O while typing. |

## Locations

| OS | Index database |
|---|---|
| Windows | `%APPDATA%/ZapFind/zapfind.db` |
| macOS | `~/Library/Application Support/ZapFind/zapfind.db` |
| Linux | `~/.local/share/zapfind/zapfind.db` (XDG data dir) |

## Schema (version 2)

```sql
CREATE TABLE meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE files (
    id       INTEGER PRIMARY KEY,
    path     TEXT UNIQUE NOT NULL,
    name     TEXT NOT NULL,
    size     INTEGER NOT NULL,   -- bytes; 0 when unknown
    modified INTEGER NOT NULL,   -- Unix timestamp (seconds); 0 when unknown
    is_dir   INTEGER NOT NULL    -- 0 = file, 1 = folder
);
-- No explicit indexes: `path` is UNIQUE (SQLite indexes it
-- automatically) and no query filters by `name` — search runs in memory.
```

`meta` holds `schema_version` (currently `2`) and `last_indexed` (Unix
timestamp of the last completed index run).

Version history:

| Version | Change |
|---|---|
| 1 (Fase 1) | Initial schema, with `idx_files_name` and `idx_files_path`. |
| 2 (Fase 2) | Both indexes removed — neither was ever used by a query, and they only made the database bigger and indexing slower. |

When the schema changes, the version is bumped and old databases are
rebuilt from scratch (re-walk) — never migrated silently. The rebuild is
automatic: opening a database whose stored version differs from the
current one drops the old tables and recreates them.

## In-memory layer (Fase 2)

The live search index holds each path exactly **once**, as a nucleo
injector column (column 0 = full path). ASCII paths are stored as 1
byte/char; only non-ASCII paths use a UTF-32 representation.

- **Fuzzy search** is nucleo's parallel streaming matcher over those
  columns: matching runs on a worker thread pool (one thread per CPU),
  the UI ticks it once per frame, and results stream in without
  blocking typing. The top candidates are re-scored with the file name
  first (name matches outrank parent-folder matches).
- **Substring search** scans the same columns directly with a
  case-folded byte search. No lower-case copy of the index is kept.
- **Live updates:** nucleo's item store is append-only, so a deleted
  path is tombstoned by index until the next full load. Indices are
  never reused, so a tombstone stays valid.

Fase 1 kept four parallel `Vec<String>` (paths, lower-cased paths,
names, lower-cased names) — about 125 MB RSS at 250,000 files. The
single-copy design is what brings memory under the 50 MB target; see
`docs/benchmarks.md` for the measured numbers.

## What is stored — and what is NOT

Stored per entry: full path, file/folder name, size, modification time,
is-directory flag. **File contents are never read and never stored.**
The index contains names only. This is enforced by a test
(`tests/safety.rs`: `index_contains_names_only_no_file_contents`) that
reads the raw database bytes and asserts no fixture file's content
appears in them.

## Size

Measured, not estimated — see `docs/benchmarks.md` for the current
numbers (database size and process RSS at 10k / 250k / 1M files).

## Corruption / loss

The index is a cache, not user data. If `zapfind.db` is deleted or
corrupt, ZapFind rebuilds it by re-walking (first index) and shows a
clear message in the status bar ("Index was rebuilt — the previous
index file was unreadable."). Losing the index never loses user files.

Rebuild is handled by `Store::open_with_rebuild`: opening validates
the database with a `count()` query (a corrupt file can open fine and
only fail on first use); on any failure ZapFind deletes its own
database files (`zapfind.db`, `-wal`, `-shm`, `-journal`) and opens a
fresh one. Only ZapFind's own files are ever deleted.

## Live watching (Fase 1)

Changes while ZapFind runs are applied incrementally by the watcher
(`src/watcher.rs`): create/modify upserts one entry, delete removes the
entry (and everything below a deleted folder), rename moves it. No full
rescan is needed in the normal case.

On Linux, inotify has a watch budget (default ~8,192 on many distros;
64,256 on this dev VM — read from
`/proc/sys/fs/inotify/max_user_watches`). ZapFind counts the folders
under each indexed root first: if they fit the budget it watches
recursively; if not, it watches only the roots and re-walks them every
`rescan_interval_secs` seconds (default 60), so changes are still picked
up, just with a delay. The chosen mode is shown in the UI status bar.
The limit can be raised with
`sudo sysctl -w fs.inotify.max_user_watches=524288`, but ZapFind never
requires it.

## Privacy

The database lives only on the user's computer and is never uploaded,
synced, or shared. It contains file names and paths only.
