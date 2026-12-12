# ZapFind Index Format (v1)

Specification of the local index. Implements plan §4.5.

## Overview

ZapFind keeps its index in two layers:

| Layer | Technology | Purpose |
|---|---|---|
| Persistence (disk) | SQLite via `rusqlite` (`zapfind.db`) | Survives restarts — startup loads it instead of re-walking. |
| Live search (memory) | `Vec<String>` + `nucleo` fuzzy matcher | Search runs in memory; no disk I/O while typing. |

## Locations

| OS | Index database |
|---|---|
| Windows | `%APPDATA%/ZapFind/zapfind.db` |
| macOS | `~/Library/Application Support/ZapFind/zapfind.db` |
| Linux | `~/.local/share/zapfind/zapfind.db` (XDG data dir) |

## Schema (version 1)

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

CREATE INDEX idx_files_name ON files(name);
CREATE INDEX idx_files_path ON files(path);
```

`meta` holds `schema_version` (currently `1`). When the schema changes,
bump the version and rebuild the database from scratch (re-walk) — never
migrate user data silently.

## What is stored — and what is NOT

Stored per entry: full path, file/folder name, size, modification time,
is-directory flag. **File contents are never read and never stored.**
The index contains names only.

## Size estimate

Roughly 100–200 bytes per entry in SQLite, plus ~50–100 bytes per path in
memory. For 1,000,000 files: ~100–200 MB on disk, ~50–100 MB in memory.
These are targets to benchmark (plan §7.1), not measured numbers yet.

## Corruption / loss

The index is a cache, not user data. If `zapfind.db` is deleted or corrupt,
ZapFind rebuilds it by re-walking (first index) and shows a clear message.
Losing the index never loses user files.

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
