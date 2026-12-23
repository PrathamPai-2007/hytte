//! Self-update from the signed Hytte feed. Check the architecture-specific digest before
//! replacing the executable, and keep a boot supervisor and backup until startup succeeds.

mod manifest;

use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const FEED: &str =
    "https://raw.githubusercontent.com/PrathamPai-2007/hytte/update-feed/windows.json";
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
static INSTALLING: AtomicBool = AtomicBool::new(false);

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
    digest: String,
    expires: u64,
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

fn latest() -> Result<Release, String> {
    #[cfg(debug_assertions)]
    if let Some(path) = std::env::var_os("HYTTE_UPDATE_MANIFEST") {
        let body = std::fs::read(path).map_err(|err| err.to_string())?;
        return manifest::verify(&body, ASSET);
    }
    let body = crate::net::fetch(FEED, None, 15, manifest::MAX_BYTES)?;
    manifest::verify(&body, ASSET)
}

fn download(release: &Release, path: &Path) -> Result<(), String> {
    let check_expiry = || {
        if std::time::UNIX_EPOCH
            .elapsed()
            .map_or(true, |elapsed| elapsed.as_secs() >= release.expires)
        {
            Err("the update manifest expired; check for updates again".to_string())
        } else {
            Ok(())
        }
    };
    check_expiry()?;
    let url = format!(
        "https://github.com/PrathamPai-2007/hytte/releases/download/{}/{ASSET}",
        release.tag
    );
    crate::net::fetch(&url, Some(path), 120, 67_108_864)?;
    check_expiry()?;
    verify_digest(path, &release.digest)
}

fn verify_digest(path: &Path, expected: &str) -> Result<(), String> {
    let data = std::fs::read(path).map_err(|err| err.to_string())?;
    if crate::registry::sha256_hex(&data) != expected {
        return Err("download does not match the release digest".into());
    }
    Ok(())
}

fn skip_file() -> PathBuf {
    crate::config::config_path().with_file_name("update-skip")
}

fn install(r: &Release, automatic: bool) -> Result<Option<PathBuf>, String> {
    let exe = std::env::current_exe().map_err(|err| err.to_string())?;
    let old = exe.with_extension("previous.exe");
    let stage = exe.with_extension("downloading.exe");
    let pending = exe.with_extension("update-pending");
    if old.exists() || pending.exists() {
        return Err(
            "a previous update is still pending. Keep the previous executable for recovery".into(),
        );
    }
    // Reserve the staging name before downloading.
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&stage)
        .map_err(|err| format!("could not stage the update in the install folder: {err}"))?;
    let result = (|| {
        download(r, &stage)?;
        if automatic && (!auto_enabled_for(r) || !can_restart_automatically()) {
            return Ok(None);
        }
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
        Ok(Some(exe.clone()))
    })();
    if !matches!(result, Ok(Some(_))) {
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
    if let Some(command) = package_update_command() {
        // The package manager owns the files: say how to update, once per version.
        let shown = r.tag.trim_start_matches('v');
        skip(&r.tag);
        notice(format!("Hytte {shown} is out. Run: {command}"), Tone::Info);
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
        let result = download(&release, &temp).map(|()| release.tag);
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

fn package_update_command() -> Option<&'static str> {
    if crate::setup::is_scoop() {
        return Some("scoop update hytte");
    }
    let exe = std::env::current_exe().ok()?;
    exe.to_string_lossy()
        .to_ascii_lowercase()
        .contains(r"\winget\packages\hytte.hytte_")
        .then_some("winget upgrade --id Hytte.Hytte")
}

#[cfg(windows)]
fn can_restart_automatically() -> bool {
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

    let mut input = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        ..Default::default()
    };
    let idle_ms = unsafe {
        if !GetLastInputInfo(&mut input).as_bool() {
            return false;
        }
        GetTickCount().wrapping_sub(input.dwTime)
    };
    if !(300_000..i32::MAX as u32).contains(&idle_ms) {
        return false;
    }
    let (reply, answer) = crossbeam_channel::bounded(1);
    tell(crate::ui_state::UiEvent::CanAutoUpdate(reply));
    answer.recv_timeout(Duration::from_secs(3)).unwrap_or(false)
}

#[cfg(not(windows))]
fn can_restart_automatically() -> bool {
    false
}

/// "Update": install the release on offer, restart into it, or say why not.
pub fn install_pending() {
    std::thread::spawn(|| run_install(false));
}

fn run_install(automatic: bool) {
    if INSTALLING.swap(true, Ordering::AcqRel) {
        return;
    }
    let offer = OFFER.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(release) = offer {
        if automatic && !auto_enabled_for(&release) {
            restore_offer(release);
        } else {
            finish_install(release, automatic);
        }
    }
    INSTALLING.store(false, Ordering::Release);
}

fn finish_install(release: Release, automatic: bool) {
    use crate::ui_state::Tone;

    let shown = release.tag.trim_start_matches('v');
    if !automatic {
        notice(format!("Updating to {shown}?"), Tone::Info);
    }
    match install(&release, automatic) {
        Ok(Some(exe)) => {
            #[cfg(windows)]
            if let Err(err) = detached(&exe.with_extension("previous.exe"), "--update-supervise") {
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
            crate::logging::line(&format!("update: restarting into Hytte {shown}"));
            crate::window::quit();
        }
        Ok(None) => restore_offer(release),
        Err(e) => notice(format!("The update didn't install: {e}"), Tone::Warn),
    }
}

fn restore_offer(release: Release) {
    OFFER
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert(release);
}

static ENABLED: AtomicBool = AtomicBool::new(false);
static AUTO_INSTALL: AtomicBool = AtomicBool::new(false);

pub fn configure(general: &crate::config::General) {
    ENABLED.store(general.check_updates, Ordering::Relaxed);
    AUTO_INSTALL.store(general.auto_install_updates, Ordering::Relaxed);
}

fn auto_enabled_for(release: &Release) -> bool {
    ENABLED.load(Ordering::Relaxed)
        && AUTO_INSTALL.load(Ordering::Relaxed)
        && !std::fs::read_to_string(skip_file()).is_ok_and(|tag| tag == release.tag)
}

fn auto_offer_pending() -> bool {
    OFFER
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .is_some_and(auto_enabled_for)
}

/// Check daily. Only retry idle installation between checks when a verified offer is pending.
pub fn spawn_checker(
    general: &crate::config::General,
    ui: crossbeam_channel::Sender<crate::ui_state::UiEvent>,
) {
    let _ = UI.set(ui);
    configure(general);
    std::thread::spawn(|| {
        const DAILY: Duration = Duration::from_secs(24 * 60 * 60);
        const RETRY: Duration = Duration::from_secs(5 * 60);
        let mut next_check = std::time::Instant::now() + Duration::from_secs(60);
        loop {
            let until_check = next_check.saturating_duration_since(std::time::Instant::now());
            if !until_check.is_zero() {
                let sleep = if auto_offer_pending() {
                    until_check.min(RETRY)
                } else {
                    until_check
                };
                std::thread::sleep(sleep);
            }
            if std::time::Instant::now() >= next_check {
                if ENABLED.load(Ordering::Relaxed) {
                    check(false);
                }
                next_check = std::time::Instant::now() + DAILY;
            }
            if auto_offer_pending() && can_restart_automatically() {
                run_install(true);
            }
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
    fn the_download_must_match_the_authenticated_digest() {
        let file = std::env::temp_dir().join(format!("hytte-update-digest-{}", std::process::id()));
        std::fs::write(&file, b"candidate").unwrap();
        assert!(verify_digest(&file, &crate::registry::sha256_hex(b"candidate")).is_ok());
        assert!(verify_digest(&file, &crate::registry::sha256_hex(b"modified")).is_err());
        std::fs::remove_file(file).unwrap();
    }
}
