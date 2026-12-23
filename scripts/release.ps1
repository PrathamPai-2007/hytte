# Prepare a manual release: bump the source version, run checks, commit and tag.
# A tag push builds artifacts. Dispatch release.yml separately to upload a draft.
#
#   scripts/release.ps1 1.4.0            prepare it locally, then say what to push
#   scripts/release.ps1 1.4.0 -Push      ...and push main and the tag
#   scripts/release.ps1 1.4.0 -SkipChecks  skip fmt / clippy / test / release build (CI repeats them)
#
param(
    [Parameter(Mandatory, Position = 0)][string]$Version,
    [switch]$SkipChecks,
    [switch]$Push
)
$ErrorActionPreference = "Stop"
Set-Location (Split-Path $PSScriptRoot -Parent)
$Version = $Version.TrimStart("v")

# Runs a native command and stops if it fails. (A script block, so `--` reaches the program.)
function Run([scriptblock]$cmd) {
    & $cmd
    if ($LASTEXITCODE -ne 0) { throw "failed: $cmd" }
}

if (git status --porcelain) { throw "the working tree isn't clean; commit or stash first" }
if ((git branch --show-current) -ne "main") { throw "release from main" }
Run { git fetch origin main --quiet }
if ((git rev-parse HEAD) -ne (git rev-parse origin/main)) { throw "main isn't level with origin/main; pull (or push) first" }
if (git tag -l "v$Version") { throw "tag v$Version already exists" }

& "$PSScriptRoot/version.ps1" set-source $Version
if (-not $SkipChecks) {
    Run { cargo fmt --all --check }
    Run { cargo clippy --workspace --all-targets -- -D warnings }
    Run { cargo test --workspace }
    Run { cargo build --release --workspace }
    $got = & target\release\hytte.exe --version
    if ($got -ne "hytte $Version") { throw "the built exe says '$got', not 'hytte $Version'" }
}
& "$PSScriptRoot/version.ps1" check-source "v$Version"

Run { git add -- Cargo.lock crates/hytte/Cargo.toml crates/proto/Cargo.toml }
Run { git commit -m "Release $Version" }
Run { git tag "v$Version" }
if ($Push) {
    Run { git push origin main "v$Version" }
    Write-Host "Pushed. Review the tag build, then dispatch release.yml from main with tag=v$Version and draft=true."
} else {
    Write-Host "Ready to build: git push origin main v$Version"
}
