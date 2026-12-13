# ZapFind Windows portable package.
# Run on Windows (or in CI on windows-latest) after `cargo build --release`.
# Produces ZapFind-<version>-windows-x86_64.zip next to the exe.
# SPDX-License-Identifier: Apache-2.0
param(
    [string]$Version = "0.1.0",
    [string]$OutDir = "dist"
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$exe = Join-Path $root "target\release\zapfind.exe"
if (-not (Test-Path $exe)) {
    throw "zapfind.exe not found at $exe - run 'cargo build --release' first"
}

$stage = Join-Path $env:TEMP "zapfind-portable-$Version"
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Path $stage | Out-Null
Copy-Item $exe (Join-Path $stage "zapfind.exe")
@"
ZapFind $Version - instant file search. Find it, fast.

Run zapfind.exe. No installer needed. ZapFind is free, offline,
open-source (Apache-2.0) software: https://github.com/ZapFind/zapfind-desktop

ZapFind indexes file names only, never file contents, and never
modifies, deletes, or moves your files. Its only writes are its own
index database (zapfind.db) and its own config file.
"@ | Out-File -Encoding utf8 (Join-Path $stage "README.txt")

New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
$zip = Join-Path (Resolve-Path $OutDir) "ZapFind-$Version-windows-x86_64.zip"
if (Test-Path $zip) { Remove-Item $zip -Force }
Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $zip
Remove-Item $stage -Recurse -Force
Write-Host "Built: $zip"
Get-FileHash $zip -Algorithm SHA256 | Format-List
