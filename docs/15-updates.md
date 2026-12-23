# 15. Updates

Portable installs of Hytte 1.13.2 and newer update from the signed Windows feed. The updater verifies the manifest with the public key pinned in the app and checks the downloaded executable against its architecture's SHA-256 digest before replacing the installed copy.

## When it checks

| Trigger | Behavior |
|---|---|
| Daily background check | Starts 60 seconds after Hytte, then runs every 24 hours. **Check for updates automatically** controls polling. Up-to-date results and connection errors stay in the log. |
| Tray **Check for updates** | Checks immediately, reports errors and up-to-date results, and offers a release again after **Later**. |
| Automatic installation | **Install updates automatically** controls installation. Hytte waits for five minutes without Windows input and defers while Hytte is paused, a game is in front, or a task, timer, stopwatch session, or alarm is active. It checks again before replacing the executable. |
| **Update** on the pill | Installs and restarts on request. **Later** skips that version for background checks. |

## What the updater verifies

1. Hytte downloads the [Windows manifest](https://raw.githubusercontent.com/PrathamPai-2007/hytte/update-feed/windows.json) using HTTPS with a 15-second time limit and a 16 KB size limit.
2. The versioned JSON envelope contains a Base64-encoded payload and a P-256 ECDSA signature in IEEE P1363 format. The app verifies the exact payload bytes before parsing them. The payload contains the version, issue and expiry times, a release note, and separate x64 and ARM64 SHA-256 digests.
3. Hytte offers only versions newer than the installed build. It derives the executable URL from the signed tag and the compiled architecture. The encrypted transfer uses the GitHub release URL and has a 120-second time limit and a 64 MB size limit. The executable is staged beside the installed copy and checked against the authenticated digest.
4. The previous executable supervises the startup of the candidate. When Hytte reaches its message loop, the supervisor clears the pending marker and the candidate retires the backup. If the candidate never starts, the supervisor restores the old executable, keeps the failed file as `.failed.exe`, and skips that version. The install path, shortcuts, and profile carry over.

The app logs update results in `hytte.log`. The download uses Windows' System32 `curl.exe`. Release builds require HTTPS throughout redirects.

## Legacy updates and publishing

Hytte 1.13.0 and earlier use GitHub's latest-release endpoint. An older updater that requires a Windows signature can show the new release but will reject the unsigned executable. Install 1.13.2 or newer once using the [manual upgrade instructions](../manual/08-updates-and-troubleshooting.md#updating).

The [release workflow](13-testing-and-release.md#how-a-release-is-built) builds unsigned executables. The release operator signs the separate feed using the local Windows signing key after comparing the published executables against the verified build. Expired manifests need renewal before apps can accept them again.

## Package manager installs

Scoop and WinGet own their installed files. A detected package-manager installation offers the corresponding update command. Scoop setup uses its stable `current` junction for autostart, shortcuts, and agent hooks and leaves PATH setup to Scoop.

## Testing an update

In a debug build, `hytte __update` downloads and verifies the feed and executable without swapping binaries. Set `HYTTE_UPDATE_MANIFEST` to a local signed manifest to check it before promoting the feed. The diagnostic uses the same pinned key and fixed release download URL.

For startup rollback, test in an isolated Windows installation. A candidate that reaches the message loop should retire the backup. A candidate that exits before acknowledging startup should restore the previous executable. An `.update-pending` marker preserves the backup for recovery.

Back to the [index](README.md).
