# Contributing to ZapFind

ZapFind is licensed under the Apache License 2.0. Contributions are accepted
under the same licence.

## Getting started

```sh
cargo test            # run all tests first — they must pass
cargo fmt --check     # formatting
cargo clippy -- -D warnings
cargo run --release   # launch the app
```

## The one hard rule

**ZapFind never modifies, deletes, or moves a user file.** Indexing only
reads file names and metadata. The only files ZapFind writes are its own
index database (`zapfind.db`) and its own config file. If your change touches
any file operation, add or extend a test in `tests/safety.rs` that checksums
a fixture tree before and after the operation.

## Guidelines

- Keep it Full Rust and lightweight: every new dependency must be justified
  (size + benefit). No Electron, no webview, no JavaScript.
- Benchmark before optimising: use `cargo run --release --bin zapfind-bench`
  and publish honest numbers, including slow ones (see plan §7.1).
- One focused change per pull request. Describe what you tested, on which OS.
- English for code, commit messages, and issues.
- Be honest about limitations — especially the first-index speed vs
  Everything (see README). Never claim ZapFind is as fast as Everything on
  the first index.

## Release process (maintainers)

Fase-gated: plan → approval → execute → verify, one phase at a time.
No release is cut from an unverified phase.

Packaging scripts live in `packaging/` (see `packaging/README.md`).
The release workflow (`.github/workflows/release.yml`) builds the
Windows and Linux packages and creates the GitHub Release when a `v*`
tag is pushed. Workflow files reach `main` via pull request, not
through the GitHub App. macOS is roadmap-only — there is no macOS
package in v0.1.0.
