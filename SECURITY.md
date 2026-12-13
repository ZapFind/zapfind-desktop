# Security Policy

ZapFind is licensed under the Apache License 2.0.

## Reporting a vulnerability

Please report security issues privately via a GitHub Security Advisory on the
`ZapHive/zapfind-desktop` repository (Security → Report a vulnerability).
Do not open a public issue for a vulnerability.

Include: what the issue is, how to reproduce it, and what you think the
impact is. We will acknowledge the report and work on a fix before any
public disclosure.

## Scope

ZapFind is a local, offline desktop app. It makes no network calls, has no
account system, and stores only file names and paths — never file contents.

The most important security property of ZapFind is its read-only rule:
**ZapFind never modifies, deletes, or moves a user file.** The only files
ZapFind writes are its own index database (`zapfind.db`) and its own config
file. Any bug that violates this rule is treated as a critical security
issue — please report it immediately.

## Supported versions

Only the latest release is supported with security fixes. Fase 0 / pre-1.0
releases are development snapshots.
