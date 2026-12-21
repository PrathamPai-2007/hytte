//! Self-update from GitHub Releases. Verify the digest and Windows signature before
//! loading the release, then keep a boot supervisor and the previous executable until
//! the candidate reaches its Windows message loop.

use std::path::{Path, PathBuf};
#[cfg(windows)]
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
    digest: Option<String>,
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
    };
    let asset = asset(asset_name)
        .ok_or_else(|| format!("release {tag} has no {asset_name} to download"))?;
    let url = asset["browser_download_url"]
        .as_str()
        .ok_or("release asset has no download URL")?;
    let digest = asset["digest"]
        .as_str()
        .and_then(|value| value.strip_prefix("sha256:"))
        .filter(|value| value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(str::to_ascii_lowercase);
    Ok(Release {
        tag: tag.into(),
        url: url.into(),
        digest,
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

fn verify_digest(path: &Path, expected: &str) -> Result<(), String> {
    let data = std::fs::read(path).map_err(|err| err.to_string())?;
    if crate::registry::sha256_hex(&data) != expected {
        return Err("download does not match the release digest".into());
    }
    Ok(())
}

#[cfg(windows)]
fn verify_signature(path: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::Stdio;
    let system = crate::net::system_tool("WindowsPowerShell\\v1.0\\powershell.exe");
    let verify = r#"
        $ErrorActionPreference = 'Stop'
        $signature = Get-AuthenticodeSignature -LiteralPath $env:HYTTE_UPDATE_FILE
        if ($signature.Status -ne 'Valid') { exit 1 }
        if ($env:HYTTE_UPDATE_SIGNER) {
            $sha = [System.Security.Cryptography.SHA256]::Create()
            $actual = [BitConverter]::ToString($sha.ComputeHash($signature.SignerCertificate.RawData)).Replace('-', '')
            if ($actual -ne $env:HYTTE_UPDATE_SIGNER) { exit 2 }
        }
        exit 0
    "#;
    let mut child = Command::new(system)
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            verify,
        ])
        .env("HYTTE_UPDATE_FILE", path)
        .env(
            "HYTTE_UPDATE_SIGNER",
            option_env!("HYTTE_SIGNER_SHA256").unwrap_or(""),
        )
        .creation_flags(0x0800_0000)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|err| format!("could not verify the Windows signature: {err}"))?;
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while std::time::Instant::now() < deadline {
        if let Some(status) = child.try_wait().map_err(|err| err.to_string())? {
            return if status.success() {
                Ok(())
            } else {
                Err("release has no trusted Hytte signature. Download it manually from GitHub Releases".into())
            };
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    let _ = child.wait();
    Err("Windows signature verification timed out".into())
}

#[cfg(not(windows))]
fn verify_signature(_path: &Path) -> Result<(), String> {
    Err("signature verification requires Windows".into())
}

fn skip_file() -> PathBuf {
    crate::config::config_path().with_file_name("update-skip")
}

fn install(r: &Release) -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|err| err.to_string())?;
    let old = exe.with_extension("previous.exe");
    let stage = exe.with_extension("downloading.exe");
    let pending = exe.with_extension("update-pending");
    if old.exists() || pending.exists() {
        return Err(
            "a previous update is still pending. Keep the previous executable for recovery".into(),
        );
    }
    let digest = r.digest.as_deref().ok_or("release has no SHA-256 digest")?;
    let expected_url = format!(
        "https://github.com/PrathamPai-2007/hytte/releases/download/{}/{ASSET}",
        r.tag
    );
    if r.url != expected_url {
        return Err("the release asset URL does not match the Hytte repository".into());
    }
    // Reserve the staging name before downloading.
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&stage)
        .map_err(|err| format!("could not stage the update in the install folder: {err}"))?;
    let result = (|| {
        curl(&r.url, Some(&stage))?;
        verify_digest(&stage, digest)?;
        verify_signature(&stage)?;
        crate::config::write_atomic(&pending, r.tag.trim_start_matches('v'))
            .map_err(|err| err.to_string())?;
        std::fs::rename(&exe, &old).map_err(|err| err.to_string())?;
        if let Err(err) = std::fs::rename(&stage, &exe) {
            if let Err(restore) = std::fs::rename(&old, &exe) {
                return Err(format!(
                    "could not replace Hytte ({err}) or restore {} ({restore})",
                    old.display()
                ));
            }
            return Err(format!("could not replace Hytte: {err}"));
        }
        Ok(exe.clone())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&stage);
        if !old.exists() {
            let _ = std::fs::remove_file(&pending);
        }
    }
    result
}

#[cfg(windows)]
static STARTING_UPDATE: AtomicBool = AtomicBool::new(false);

#[cfg(windows)]
pub fn starting_update() -> bool {
    STARTING_UPDATE.load(Ordering::Acquire)
}

#[cfg(windows)]
pub fn prepare_candidate() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let valid = exe.with_extension("previous.exe").is_file()
        && std::fs::read_to_string(exe.with_extension("update-pending"))
            .is_ok_and(|version| version == CURRENT);
    STARTING_UPDATE.store(valid, Ordering::Release);
    valid
}

#[cfg(windows)]
fn mark_ready() {
    if starting_update() {
        if let Ok(exe) = std::env::current_exe() {
            if crate::config::write_atomic(&exe.with_extension("update-ready"), CURRENT).is_ok() {
                STARTING_UPDATE.store(false, Ordering::Release);
            }
        }
    }
}

#[cfg(windows)]
fn detached(exe: &Path, arg: &str) -> std::io::Result<std::process::Child> {
    use std::os::windows::process::CommandExt;
    use std::process::Stdio;
    Command::new(exe)
        .arg(arg)
        .creation_flags(0x0000_0208)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
}

#[cfg(windows)]
fn rollback(exe: &Path) -> std::io::Result<()> {
    let rejected = exe.with_extension("failed.exe");
    if rejected.exists() {
        std::fs::remove_file(&rejected)?;
    }
    std::fs::rename(exe, &rejected)?;
    if let Err(err) = std::fs::rename(exe.with_extension("previous.exe"), exe) {
        let _ = std::fs::rename(rejected, exe);
        return Err(err);
    }
    let _ = std::fs::remove_file(exe.with_extension("update-ready"));
    let _ = std::fs::remove_file(exe.with_extension("update-pending"));
    Ok(())
}

#[cfg(windows)]
pub fn supervise() {
    let Ok(previous) = std::env::current_exe() else {
        return;
    };
    let Some(name) = previous
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_suffix(".previous.exe"))
    else {
        return;
    };
    let exe = previous.with_file_name(format!("{name}.exe"));
    let pending = exe.with_extension("update-pending");
    let ready = exe.with_extension("update-ready");
    let Ok(version) = std::fs::read_to_string(&pending) else {
        return;
    };
    let _ = std::fs::remove_file(&ready);
    if let Ok(mut candidate) = detached(&exe, "--update-candidate") {
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        while std::time::Instant::now() < deadline {
            match candidate.try_wait() {
                Ok(None) => {}
                _ => break,
            }
            if std::fs::read_to_string(&ready).is_ok_and(|value| value == version) {
                let _ = std::fs::remove_file(&pending);
                let _ = std::fs::remove_file(&ready);
                // The supervisor is also running from the previous file. The candidate
                // cleans it up after this process exits.
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = candidate.kill();
        let _ = candidate.wait();
    }
    match rollback(&exe) {
        Ok(()) => {
            skip(&format!("v{version}"));
            crate::logging::line(&format!(
                "update {version} did not start; restored the previous version"
            ));
            if let Err(err) = crate::spawn_detached(&exe) {
                crate::logging::line(&format!("could not restart restored Hytte: {err}"));
            }
        }
        Err(err) => crate::logging::line(&format!(
            "update rollback failed: {err}; previous exe is at {}",
            previous.display()
        )),
    }
}

#[cfg(windows)]
pub fn cleanup_after_start() {
    mark_ready();
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    if crate::setup::is_scoop_path(&exe.to_string_lossy()) {
        return;
    }
    std::thread::spawn(move || {
        let pending = exe.with_extension("update-pending");
        let previous = exe.with_extension("previous.exe");
        let legacy = exe.with_file_name("hytte.exe.old");
        let mut backups = [Some(previous.as_path()), Some(legacy.as_path())];
        for attempt in 0..=120 {
            for backup in &mut backups {
                let Some(path) = *backup else { continue };
                match remove_retired_backup(path, &pending) {
                    Ok(true) => *backup = None,
                    Err(err) if attempt == 120 => crate::logging::line(&format!(
                        "update: could not remove backup {}: {err}",
                        path.display()
                    )),
                    _ => {}
                }
            }
            if backups.iter().all(Option::is_none) || attempt == 120 {
                return;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    });
}

/// Returns false while a supervisor may still need its rollback copy.
#[cfg(windows)]
fn remove_retired_backup(backup: &Path, pending: &Path) -> std::io::Result<bool> {
    // Check the backup first. An install creates its pending marker before moving the exe.
    if !backup.try_exists()? {
        return Ok(true);
    }
    if pending.try_exists()? {
        return Ok(false);
    }
    match std::fs::remove_file(backup) {
        Ok(()) => Ok(true),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(true),
        Err(err) => Err(err),
    }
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
    if !manual && std::fs::read_to_string(skip_file()).is_ok_and(|tag| tag == r.tag) {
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

/// Debug builds only: download and verify a published release without swapping executables.
#[cfg(debug_assertions)]
pub fn debug_install() {
    match latest().and_then(|release| {
        let temp = std::env::temp_dir().join(format!("hytte-review-{}.exe", std::process::id()));
        let result = (|| {
            let digest = release
                .digest
                .as_deref()
                .ok_or("release has no SHA-256 digest")?;
            curl(&release.url, Some(&temp))?;
            verify_digest(&temp, digest)?;
            verify_signature(&temp)?;
            Ok::<_, String>(release.tag)
        })();
        let _ = std::fs::remove_file(temp);
        result
    }) {
        Ok(tag) => println!("verified {tag}"),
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
                #[cfg(windows)]
                if let Err(err) =
                    detached(&exe.with_extension("previous.exe"), "--update-supervise")
                {
                    let recovery = rollback(&exe).err().map_or(String::new(), |error| {
                        format!(". Restore the previous executable manually ({error})")
                    });
                    notice(
                        format!("Couldn't start the update supervisor: {err}{recovery}"),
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
    fn release_checksums_are_bound_to_the_selected_asset() {
        let digest = "Aa".repeat(32);
        let json = serde_json::json!({
            "tag_name": "v2.0.1",
            "assets": [
                {"name": "hytte.exe", "browser_download_url": "x64", "digest": format!("sha256:{digest}") },
                {"name": "hytte-arm64.exe", "browser_download_url": "arm64", "digest": "sha256:short" },
            ]
        });
        let data = serde_json::to_vec(&json).unwrap();
        assert_eq!(
            release_from_json(&data, "hytte.exe").unwrap().digest,
            Some(digest.to_lowercase())
        );
        assert_eq!(
            release_from_json(&data, "hytte-arm64.exe").unwrap().digest,
            None
        );
    }

    #[cfg(windows)]
    #[test]
    fn rollback_restores_original_and_keeps_the_failed_candidate() {
        let folder =
            std::env::temp_dir().join(format!("hytte-rollback-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let exe = folder.join("custom.exe");
        std::fs::write(&exe, b"candidate").unwrap();
        std::fs::write(exe.with_extension("previous.exe"), b"original").unwrap();
        std::fs::write(exe.with_extension("update-pending"), b"2.0.1").unwrap();
        rollback(&exe).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"original");
        assert_eq!(
            std::fs::read(exe.with_extension("failed.exe")).unwrap(),
            b"candidate"
        );
        assert!(!exe.with_extension("update-pending").exists());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn backup_cleanup_preserves_pending_and_retries_after_a_lock() {
        use std::os::windows::fs::OpenOptionsExt;

        let folder =
            std::env::temp_dir().join(format!("hytte-cleanup-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let pending = folder.join("hytte.update-pending");
        let previous = folder.join("hytte.previous.exe");
        let legacy = folder.join("hytte.exe.old");
        for path in [&pending, &previous, &legacy] {
            std::fs::write(path, b"test").unwrap();
        }
        for backup in [&previous, &legacy] {
            assert!(!remove_retired_backup(backup, &pending).unwrap());
            assert!(backup.is_file());
        }
        std::fs::remove_file(&pending).unwrap();
        let lock = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&legacy)
            .unwrap();
        assert!(remove_retired_backup(&legacy, &pending).is_err());
        assert!(remove_retired_backup(&previous, &pending).unwrap());
        drop(lock);
        assert!(remove_retired_backup(&legacy, &pending).unwrap());
        assert!(remove_retired_backup(&legacy, &pending).unwrap());
        std::fs::remove_dir(folder).unwrap();
    }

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
                digest: None,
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
