//! Self-update from GitHub Releases.
//!
//! A background check (60 s after start, then daily; `[general] check_updates`) and the tray's
//! "Check for updates…" ask GitHub for the latest release. If it is newer, a chip on the pill
//! offers Update / Later (no window, no focus change); on Update the release's `hytte.exe`
//! asset is downloaded next to this exe, checked (`--version` must name the release), swapped in by renaming (a running exe can be renamed, not overwritten), started,
//! and this process quits. The leftover `hytte.exe.old` is removed on the next start. Later
//! remembers that version (`update-skip`) so the daily check stays quiet.
//!
//! Downloads use Windows' own curl.exe (System32, by absolute path), so no HTTP stack is linked,
//! over HTTPS only. Debug builds (testing) read `HYTTE_UPDATE_API` and accept `file://`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const API: &str = "https://api.github.com/repos/PrathamPai-2007/hytte/releases/latest";
/// The release asset for this build: the x64 exe keeps its old name (so every older install
/// still finds it); an ARM64 build takes the ARM64 one.
const ASSET: &str = if cfg!(target_arch = "aarch64") {
    "hytte-arm64.exe"
} else {
    "hytte.exe"
};
const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// One check at a time.
static BUSY: AtomicBool = AtomicBool::new(false);

/// Where the pill hears about an update, and the release on offer.
static UI: std::sync::OnceLock<crossbeam_channel::Sender<crate::ui_state::UiEvent>> =
    std::sync::OnceLock::new();
static OFFER: std::sync::Mutex<Option<Release>> = std::sync::Mutex::new(None);

fn tell(e: crate::ui_state::UiEvent) {
    if let Some(tx) = UI.get() {
        let _ = tx.send(e);
    }
}

fn notice(text: String, tone: crate::ui_state::Tone) {
    crate::logging::line(&format!("update: {}", text.replace('\n', " ")));
    tell(crate::ui_state::UiEvent::Notice(text, tone));
}

/// "v2.0.1" / "2.0.1" / "2.0.1-rc1" → (2, 0, 1). Anything else is not a version.
pub(crate) fn parse(tag: &str) -> Option<(u32, u32, u32)> {
    let core = tag.trim().trim_start_matches('v');
    let core = core.split(['-', '+']).next()?;
    let mut it = core.split('.').map(|p| p.parse::<u32>().ok());
    let v = (it.next()??, it.next()??, it.next()??);
    it.next().is_none().then_some(v)
}

#[derive(Debug, PartialEq)]
struct Release {
    tag: String,
    url: String,
    /// The first line of the release notes ("what changed"), empty when there are none.
    note: String,
}

/// The first real line of a release body: not a heading or the "Full Changelog" footer, with
/// its list bullet and GitHub's " by @user in <link>" tail removed, and short enough for a box.
fn first_note(body: &str) -> String {
    let line = body
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with("**"))
        .unwrap_or("");
    let line = line.trim_start_matches(['*', '-', ' ']);
    let line = line.split(" by @").next().unwrap_or(line).trim();
    if line.chars().count() > 140 {
        format!("{}…", line.chars().take(139).collect::<String>().trim_end())
    } else {
        line.to_string()
    }
}

/// The release's tag and the download named `asset`, from the GitHub API's JSON.
fn release_from_json(body: &[u8], asset_name: &str) -> Result<Release, String> {
    let v: serde_json::Value =
        serde_json::from_slice(body).map_err(|e| format!("unexpected reply from GitHub: {e}"))?;
    let tag = v["tag_name"].as_str().ok_or("the release has no tag")?;
    let asset = |name: &str| {
        v["assets"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|a| a["name"] == name)
            .and_then(|a| a["browser_download_url"].as_str())
    };
    let url = asset(asset_name)
        .ok_or_else(|| format!("release {tag} has no {asset_name} to download"))?;
    Ok(Release {
        tag: tag.into(),
        url: url.into(),
        note: first_note(v["body"].as_str().unwrap_or("")),
    })
}

/// Downloads with `net::fetch`. `out` = save to this file, else return the body.
fn curl(url: &str, out: Option<&Path>) -> Result<Vec<u8>, String> {
    crate::net::fetch(url, out, 120, 67_108_864)
}

fn latest() -> Result<Release, String> {
    // Only a debug build lets the environment point updates somewhere else.
    let api = if cfg!(debug_assertions) {
        std::env::var("HYTTE_UPDATE_API").unwrap_or_else(|_| API.into())
    } else {
        API.into()
    };
    release_from_json(&curl(&api, None)?, ASSET)
}

/// What `exe --version` prints, e.g. "hytte 2.0.1". A download that hangs is killed after 10 s.
fn version_of(exe: &Path) -> Option<String> {
    use std::process::Stdio;
    let mut cmd = Command::new(exe);
    cmd.arg("--version")
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().ok()?;
    let t0 = std::time::Instant::now();
    loop {
        match child.try_wait().ok()? {
            Some(_) => break,
            None if t0.elapsed() > Duration::from_secs(10) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    let mut out = String::new();
    std::io::Read::read_to_string(&mut child.stdout.take()?, &mut out).ok()?;
    Some(out.trim().to_string())
}

/// Downloads and swaps in the new exe; returns the path to start.
fn install(r: &Release) -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().ok_or("no install folder")?;
    let new = dir.join("hytte.exe.new");
    let old = dir.join("hytte.exe.old");
    let _ = std::fs::remove_file(&new);
    if let Err(e) = std::fs::write(&new, b"") {
        return Err(format!(
            "can't write to {} ({e}). Download the new version from GitHub and replace hytte.exe by hand.",
            dir.display()
        ));
    }
    if let Err(e) = curl(&r.url, Some(&new)) {
        let _ = std::fs::remove_file(&new);
        return Err(e);
    }
    // The file must be a working hytte of exactly the advertised version.
    let want = format!("hytte {}", r.tag.trim_start_matches('v'));
    let got = version_of(&new).unwrap_or_else(|| "a file that doesn't run".into());
    if got != want {
        let _ = std::fs::remove_file(&new);
        return Err(format!(
            "the download doesn't look right (expected \"{want}\", got \"{got}\"); nothing was changed"
        ));
    }
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&exe, &old).map_err(|e| format!("couldn't move the current exe aside: {e}"))?;
    if let Err(e) = std::fs::rename(&new, &exe) {
        let _ = std::fs::rename(&old, &exe);
        return Err(format!("couldn't put the new exe in place: {e}"));
    }
    Ok(exe)
}

fn skip_file() -> PathBuf {
    crate::config::config_path().with_file_name("update-skip")
}

/// Removes the exe an update left behind (it was still running when it was renamed).
pub fn cleanup() {
    let Some(old) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|dir| dir.join("hytte.exe.old")))
    else {
        return;
    };

    // The old process can still have its executable open when the replacement starts. Windows
    // then rejects the first delete attempt, so keep trying in the background instead of leaving
    // hytte.exe.old behind until a later restart.
    std::thread::spawn(move || {
        for _ in 0..120 {
            match std::fs::remove_file(&old) {
                Ok(()) => return,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
                Err(_) => std::thread::sleep(Duration::from_millis(250)),
            }
        }
    });
}

/// `manual`: from the tray, so also report "up to date" and errors, and ignore a skipped version.
fn check(manual: bool) {
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    run_check(manual);
    BUSY.store(false, Ordering::Release);
}

fn run_check(manual: bool) {
    use crate::ui_state::Tone;
    let r = match latest() {
        Ok(r) => r,
        Err(e) => {
            if manual {
                notice(format!("Couldn't check for updates: {e}"), Tone::Warn);
            } else {
                crate::logging::line(&format!("update: check failed: {e}"));
            }
            return;
        }
    };
    let (Some(new), Some(cur)) = (parse(&r.tag), parse(CURRENT)) else {
        return;
    };
    if new <= cur {
        if manual {
            notice(format!("You're up to date (Hytte {CURRENT})."), Tone::Info);
        }
        return;
    }
    if crate::setup::is_scoop() {
        // Scoop owns the files: say how to update, once per version.
        let shown = r.tag.trim_start_matches('v');
        skip(&r.tag);
        notice(
            format!("Hytte {shown} is out. Run: scoop update hytte"),
            Tone::Info,
        );
        return;
    }
    let (tag, note) = (r.tag.clone(), r.note.clone());
    *OFFER.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
    tell(crate::ui_state::UiEvent::UpdateOffer { tag, note });
}

/// Debug builds only (`hytte __update`): check, verify and install without the pill, for
/// testing the whole path against a local fake release. Prints what happened.
#[cfg(debug_assertions)]
pub fn debug_install() {
    match latest().and_then(|r| install(&r).map(|_| r.tag)) {
        Ok(tag) => println!("installed {tag}"),
        Err(e) => println!("refused: {e}"),
    }
}

/// "Later": remember this version so the daily check stays quiet about it.
pub fn skip(tag: &str) {
    let _ = std::fs::write(skip_file(), tag);
}

/// "Update": install the release on offer, restart into it, or say why not.
pub fn install_pending() {
    std::thread::spawn(|| {
        use crate::ui_state::Tone;
        let Some(r) = OFFER.lock().unwrap_or_else(|e| e.into_inner()).take() else {
            return;
        };
        let shown = r.tag.trim_start_matches('v').to_string();
        notice(format!("Updating to {shown}…"), Tone::Info);
        match install(&r) {
            Ok(exe) => {
                crate::logging::line(&format!("update: installed {}, restarting", r.tag));
                #[cfg(windows)]
                if let Err(e) = crate::spawn_detached(&exe) {
                    notice(
                        format!(
                            "Updated to {shown}, but couldn't restart ({e}). Start Hytte again."
                        ),
                        Tone::Warn,
                    );
                    return;
                }
                #[cfg(not(windows))]
                let _ = exe;
                crate::window::quit();
            }
            Err(e) => notice(format!("The update didn't install: {e}"), Tone::Warn),
        }
    });
}

/// The daily background check.
/// `[general] check_updates`, live: the daily check skips while it's off.
pub static ENABLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn spawn_checker(enabled: bool, ui: crossbeam_channel::Sender<crate::ui_state::UiEvent>) {
    let _ = UI.set(ui);
    ENABLED.store(enabled, std::sync::atomic::Ordering::Relaxed);
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(60));
        loop {
            if ENABLED.load(std::sync::atomic::Ordering::Relaxed) {
                check(false);
            }
            std::thread::sleep(Duration::from_secs(24 * 60 * 60));
        }
    });
}

/// The tray item.
pub fn check_now() {
    std::thread::spawn(|| check(true));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_numerically() {
        assert_eq!(parse("v2.0.0"), Some((2, 0, 0)));
        assert_eq!(parse("2.0.10-rc1"), Some((2, 0, 10)));
        assert!(parse("v2.0.10") > parse("v2.0.9"));
        assert!(parse("v10.0.0") > parse("v9.9.9"));
        for bad in ["", "v", "latest", "1.2", "1.2.3.4", "v1.x.0"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
        assert!(parse(CURRENT).is_some());
    }

    #[test]
    fn the_first_note_is_the_first_real_line() {
        let body = "## What's Changed\n* Soften the timer chime by @someone in https://x/pull/9\n* Another\n\n**Full Changelog**: https://x";
        assert_eq!(first_note(body), "Soften the timer chime");
        assert_eq!(first_note(""), "");
        assert_eq!(first_note("## Only a heading\n\n**Full Changelog**: x"), "");
        let long = "a".repeat(300);
        assert_eq!(first_note(&long).chars().count(), 140);
    }

    #[test]
    fn each_architecture_takes_its_own_asset() {
        let body = br#"{"tag_name":"v1.8.0","assets":[
            {"name":"hytte.exe","browser_download_url":"https://x/x64"},
            {"name":"hytte-arm64.exe","browser_download_url":"https://x/arm"}]}"#;
        assert_eq!(
            release_from_json(body, "hytte.exe").unwrap().url,
            "https://x/x64"
        );
        assert_eq!(
            release_from_json(body, "hytte-arm64.exe").unwrap().url,
            "https://x/arm"
        );
        // A release from before ARM64 builds offers an ARM64 install nothing.
        let old =
            br#"{"tag_name":"v1.7.0","assets":[{"name":"hytte.exe","browser_download_url":"u"}]}"#;
        assert!(release_from_json(old, "hytte-arm64.exe")
            .unwrap_err()
            .contains("no hytte-arm64.exe"));
        assert_eq!(
            ASSET,
            if cfg!(target_arch = "aarch64") {
                "hytte-arm64.exe"
            } else {
                "hytte.exe"
            }
        );
    }

    #[test]
    fn release_json_finds_the_exe_asset() {
        let body = br#"{"tag_name":"v2.1.0","assets":[
            {"name":"hytte-2.1.0-x64.zip","browser_download_url":"https://x/zip"},
            {"name":"hytte.exe","browser_download_url":"https://x/exe"}]}"#;
        assert_eq!(
            release_from_json(body, "hytte.exe"),
            Ok(Release {
                tag: "v2.1.0".into(),
                url: "https://x/exe".into(),
                note: String::new(),
            })
        );
        // Pre-1.0 releases only had the zip.
        let old = br#"{"tag_name":"v1.3.0","assets":[{"name":"hytte-1.3.0-x64.zip","browser_download_url":"u"}]}"#;
        assert!(release_from_json(old, "hytte.exe")
            .unwrap_err()
            .contains("no hytte.exe"));
        assert!(release_from_json(b"<html>", "hytte.exe").is_err());
    }
}
