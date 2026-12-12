// ZapFind — instant file search for Windows, Linux, and macOS.
// SPDX-License-Identifier: Apache-2.0
//
//! Library crate for the ZapFind desktop app.
//!
//! # Safety rule (hard rule, plan §4.6)
//! ZapFind NEVER modifies, deletes, or moves a user file. The only files
//! ZapFind writes are its own index database (`zapfind.db`) and its own
//! config file. Indexing only *reads* file names and metadata.

pub mod config;
pub mod hotkey;
pub mod indexer;
pub mod platform;
pub mod search;
pub mod store;
pub mod tray;
pub mod ui;
pub mod watcher;
