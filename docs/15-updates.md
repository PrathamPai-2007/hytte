# 15. Updates

Hytte can update itself: it asks GitHub for the latest release, offers it on the pill, downloads the new `hytte.exe`, verifies the release digest and Windows signature, and replaces the executable in the same folder. Code: `crates/hytte/src/update.rs`.

## When it checks

| Trigger | Code | Behaviour |
|---|---|---|
| Daily background check | `update::spawn_checker` | Starts 60 s after the daemon, then every 24 h. Each check is skipped while `[general] check_updates` is false (`update::ENABLED`, live from config). Quiet when up to date or offline, and skips a version put off with **Later**. |
| Tray → **Check for updates…** | `update::check_now` (menu id 15) | Always runs. Reports "You're up to date" and errors as a card, and re-offers a version that was put off. |

One check at a time (`BUSY`).

## What a check does

1. **Ask GitHub.** `curl.exe` fetches `https://api.github.com/repos/PrathamPai-2007/hytte/releases/latest` (latest published, non-draft release). `release_from_json` takes `tag_name` and the URL of this build's asset: `hytte.exe` on x64, `hytte-arm64.exe` on ARM64 (`ASSET`, picked by `cfg!(target_arch)`). A release without it is an error, so an ARM64 install is offered nothing from a release that predates ARM64 builds.
2. **Compare.** `parse` turns `v1.2.3` (optional `v`, optional ignored `-suffix`) into `(1, 2, 3)`, compared numerically; `v1.2` or `latest` is not a version. Not newer than `CARGO_PKG_VERSION` ends the check.
3. **Offer it.** The release goes into `OFFER` and the pill gets `UiEvent::UpdateOffer { tag, note }`. `Ui::show_update` shows a chip, "Hytte X is available", with the first real line of the release notes (no heading, bullet or "by @user" tail, ≤ 140 chars; `first_note`), and **Update** / **Later**. No message box, no focus change. It waits if another card is up or Hytte is paused or a game is in front, and folds away after 45 s (the next daily check offers again). **Later** (`ChipAction::UpdateLater`) writes the tag to `%APPDATA%\Hytte\update-skip`.
4. **Verify before execution.** Download the architecture-specific GitHub asset into a staging executable. Match it against the release entry's SHA-256 digest and verify its Authenticode signature. Official builds configured with a signer fingerprint also require that certificate.
5. **Try the update.** The current executable becomes `.previous.exe` and supervises the new process. The new build acknowledges the expected version after its window and message loop are ready. When the supervisor clears the pending marker, Hytte retries deleting the backup for up to 30 seconds while Windows releases it. On later starts Hytte also cleans up backups from completed updates, including `hytte.exe.old` from older versions.
6. **Recover.** If the candidate fails to start in 30 seconds, the supervisor restores the previous build. It keeps the unsuccessful binary as `.failed.exe` and skips that version on automatic checks. If interrupted during installation, the previous executable remains beside the install for manual recovery.

The executable keeps its install path, so autostart, shortcuts, and PATH entries keep working. Update results are logged in `hytte.log`.

## Why curl.exe

Windows 10 1803+ ships `curl.exe` in `System32`. Using it by absolute path from `%SystemRoot%` (so another `curl` on `PATH` can't be picked up) means Hytte links no HTTP or TLS library. It runs with `CREATE_NO_WINDOW`, a 120 s limit, a 64 MB size limit, and in release builds `--proto =https --proto-redir =https` (plain HTTP refused, also after a redirect). HTTPS to `api.github.com` and `github.com`, only for this feature, is Hytte's only network traffic.

## Signing

The release workflow signs both architectures before packaging when `HYTTE_SIGNER_SHA256` is configured. Set it to the SHA-256 fingerprint of the publisher certificate. The signing step also needs the base64 PFX and password in the `HYTTE_SIGNING_PFX` and `HYTTE_SIGNING_PASSWORD` secrets, and a timestamp service URL in the `HYTTE_SIGNING_TIMESTAMP` variable. Unsigned releases can still be installed manually from GitHub Releases.

## Scoop installs

Under Scoop (`...\scoop\apps\hytte\<version>\`, `setup::is_scoop`) Hytte never replaces its own exe: Scoop owns the files. A newer release becomes a plain card, "Hytte X is out. Run: scoop update hytte", shown once per version (the same `update-skip` file). Two more differences: PATH setup is skipped (Scoop's shim is already on PATH), and autostart, the Start Menu shortcut and agent hooks are written with `setup::stable_exe`, which swaps the version folder for `current` so they survive an update. The bucket manifest is `bucket/hytte.json`; its `pre_install` stops Hytte so `scoop update` can replace the exe. `hytte doctor` says when it is a Scoop install.

## Releasing so the updater can see it

The release workflow ([section 13](13-testing-and-release.md#how-a-release-is-built)) uploads `hytte.exe` and `hytte-arm64.exe` as their own assets next to the two zips and refuses to publish if the exe's `--version` doesn't match the tag. A release tagged `v1.2.0` must be built from a commit whose `crates/hytte/Cargo.toml` says `1.2.0`. Drafts and pre-releases are never returned by `releases/latest`, so never offered.

## Testing an update

In a debug build, `hytte __update` downloads and verifies a candidate without swapping executables. `HYTTE_UPDATE_API` can point this diagnostic at a fixture with a valid asset digest. The normal install path requires the official release asset URL.

For a startup rollback check, test in an isolated install on Windows. Confirm that a candidate that reaches the window loop retires the backup, and a candidate that exits before acknowledging startup restores the previous exe. To check cleanup after a restart, place a copy at `hytte.exe.old`, start Hytte normally, and confirm the copy disappears. An `.update-pending` marker should preserve the backup for recovery.

Back to the [index](README.md).
