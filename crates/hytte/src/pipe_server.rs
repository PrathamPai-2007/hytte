//! ACL'd named-pipe server: `\\.\pipe\hytte`.
//! DACL restricted to current user SID, REJECT_REMOTE_CLIENTS, message-mode,
//! length-bounded reads. Blocking listener thread — no tokio.

use crate::ui_state::UiEvent;
use crossbeam_channel::Sender;
use hytte_proto::{HytteMessage, MAX_MESSAGE_BYTES};

pub fn spawn_listener(
    tx: Sender<HytteMessage>,
    ui_tx: Sender<UiEvent>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        #[cfg(windows)]
        run_windows_loop(tx, ui_tx);
        #[cfg(not(windows))]
        {
            let _ = (tx, ui_tx);
            loop {
                std::thread::park();
            }
        }
    })
}

#[cfg(windows)]
fn run_windows_loop(tx: Sender<HytteMessage>, ui_tx: Sender<UiEvent>) {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
    use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
    use windows::Win32::System::Pipes::*;

    let sddl: Vec<u16> = "D:(A;;GA;;;OW)\0".encode_utf16().collect();

    let mut first = true;
    loop {
        let mut sd: PSECURITY_DESCRIPTOR = PSECURITY_DESCRIPTOR::default();
        let mut sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: std::ptr::null_mut(),
            bInheritHandle: false.into(),
        };
        let mut use_sa = false;
        unsafe {
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(sddl.as_ptr()),
                SDDL_REVISION_1,
                &mut sd,
                None,
            )
            .is_ok()
            {
                sa.lpSecurityDescriptor = sd.0;
                use_sa = true;
            }
        }

        let h = unsafe {
            CreateNamedPipeW(
                &HSTRING::from(hytte_proto::pipe_name()),
                if first {
                    PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE
                } else {
                    PIPE_ACCESS_DUPLEX
                },
                PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                4096,
                MAX_MESSAGE_BYTES as u32,
                0,
                use_sa.then_some(&sa),
            )
        };
        unsafe {
            if !h.is_invalid() {
                first = false;
            }
            if h.is_invalid() {
                if !sd.0.is_null() {
                    let _ = windows::Win32::Foundation::LocalFree(Some(
                        windows::Win32::Foundation::HLOCAL(sd.0 as _),
                    ));
                }
                std::thread::sleep(std::time::Duration::from_millis(500));
                continue;
            }
            let connected = ConnectNamedPipe(h, None).is_ok()
                || windows::Win32::Foundation::GetLastError().0 == 535; // ERROR_PIPE_CONNECTED
            if connected {
                // One thread per client so a slow/long-lived client can't
                // starve the others; the next pipe instance is created at once.
                let tx = tx.clone();
                let ui_tx = ui_tx.clone();
                let addr = h.0 as usize;
                std::thread::spawn(move || {
                    let h = windows::Win32::Foundation::HANDLE(addr as *mut _);
                    serve_connection(h, &tx, &ui_tx);
                    // An ask's answer must reach the client before the hang-up discards it.
                    let _ = windows::Win32::Storage::FileSystem::FlushFileBuffers(h);
                    let _ = DisconnectNamedPipe(h);
                    let _ = windows::Win32::Foundation::CloseHandle(h);
                });
            } else {
                let _ = windows::Win32::Foundation::CloseHandle(h);
            }
            if !sd.0.is_null() {
                let _ = windows::Win32::Foundation::LocalFree(Some(
                    windows::Win32::Foundation::HLOCAL(sd.0 as _),
                ));
            }
        }
    }
}

#[cfg(windows)]
fn serve_connection(
    h: windows::Win32::Foundation::HANDLE,
    tx: &Sender<HytteMessage>,
    ui_tx: &Sender<UiEvent>,
) {
    use windows::Win32::Storage::FileSystem::ReadFile;
    let mut buf = vec![0u8; 8192];
    let mut acc: Vec<u8> = Vec::new();
    loop {
        let mut read: u32 = 0;
        let ok = unsafe { ReadFile(h, Some(&mut buf), Some(&mut read as *mut u32), None) };
        if ok.is_err() || read == 0 {
            break;
        }
        acc.extend_from_slice(&buf[..read as usize]);
        if acc.len() > MAX_MESSAGE_BYTES {
            break;
        }
        while let Some(pos) = acc.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = acc.drain(..=pos).collect();
            let trimmed = String::from_utf8_lossy(&line);
            let trimmed = trimmed.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Ok(msg) = serde_json::from_str::<HytteMessage>(trimmed) {
                if msg.validate() {
                    let _ = tx.send(msg);
                } else {
                    crate::logging::line(&format!(
                        "pipe: rejected {:?} message for {:?} (version or size limits)",
                        msg.event, msg.task_id
                    ));
                }
            } else if let Ok(cmd) = serde_json::from_str::<hytte_proto::Cmd>(trimmed) {
                if cmd.validate() && cmd.is_query() {
                    return answer_query(h, cmd, ui_tx);
                } else if cmd.validate() && cmd.cmd == "action_run" {
                    // One per connection: it waits for the human, then answers one line.
                    return run_action_request(h, cmd, ui_tx);
                } else if cmd.validate() && cmd.ack {
                    return answer_write(h, cmd, ui_tx);
                } else if cmd.validate() && cmd.wait {
                    // Like an ask: one per connection, held open for the answer.
                    return wait_for_press(h, cmd, ui_tx);
                } else if cmd.validate() {
                    let _ = ui_tx.send(UiEvent::Cmd(cmd, None));
                } else {
                    crate::logging::line(&format!("pipe: rejected {:?} command", cmd.cmd));
                }
            } else if let Ok(ask) = serde_json::from_str::<hytte_proto::Ask>(trimmed) {
                if ask.validate() {
                    answer(h, ask, tx, ui_tx);
                }
                // One ask per connection. Hanging up lets an unanswered asker fall back at once
                // instead of waiting out its own timeout.
                return;
            }
        }
    }
}

#[cfg(windows)]
fn answer_write(
    h: windows::Win32::Foundation::HANDLE,
    cmd: hytte_proto::Cmd,
    ui_tx: &Sender<UiEvent>,
) {
    use windows::Win32::Storage::FileSystem::WriteFile;
    let (reply, rx) = crossbeam_channel::bounded(1);
    if ui_tx.send(UiEvent::Cmd(cmd, Some(reply))).is_err() {
        return;
    }
    if let Ok(result) = rx.recv_timeout(std::time::Duration::from_secs(120)) {
        let line = format!("{result}\n");
        let _ = unsafe { WriteFile(h, Some(line.as_bytes()), None, None) };
    }
}

/// Put a `card --wait` on the pill and block this connection until one of its buttons is
/// pressed (written back as one [`hytte_proto::Pressed`] line) or the card goes away (nothing
/// written: the hang-up tells the script there was no press).
#[cfg(windows)]
fn wait_for_press(
    h: windows::Win32::Foundation::HANDLE,
    cmd: hytte_proto::Cmd,
    ui_tx: &Sender<UiEvent>,
) {
    use windows::Win32::Storage::FileSystem::WriteFile;
    let (reply, rx) = crossbeam_channel::bounded::<String>(1);
    if ui_tx.send(UiEvent::Cmd(cmd, Some(reply))).is_err() {
        return;
    }
    // The card's own end (expired, dismissed) drops the sender and ends the wait at once.
    let Ok(pressed) = rx.recv() else {
        return;
    };
    let Ok(mut line) = serde_json::to_string(&hytte_proto::Pressed { pressed }) else {
        return;
    };
    line.push('\n');
    let _ = unsafe { WriteFile(h, Some(line.as_bytes()), None, None) };
}

/// Put an [`hytte_proto::Ask`] on the pill and block this connection until the human answers.
/// No answer (timeout, dismissed) writes nothing: the asker falls back.
#[cfg(windows)]
fn answer(
    h: windows::Win32::Foundation::HANDLE,
    ask: hytte_proto::Ask,
    tx: &Sender<HytteMessage>,
    ui_tx: &Sender<UiEvent>,
) {
    use std::sync::atomic::{AtomicU64, Ordering};
    use windows::Win32::Storage::FileSystem::WriteFile;
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let (reply, rx) = crossbeam_channel::bounded::<bool>(1);
    let ev = UiEvent::Ask {
        id: NEXT.fetch_add(1, Ordering::Relaxed),
        summary: format!("{}: {}", ask.name, ask.text),
        pid: ask.pid,
        reply,
    };
    if ui_tx.send(ev).is_err() {
        return;
    }
    let wait = std::time::Duration::from_secs(hytte_proto::ASK_WAIT_SECS);
    let Ok(allow) = rx.recv_timeout(wait) else {
        return;
    };
    let Ok(mut line) = serde_json::to_string(&hytte_proto::Answer { allow }) else {
        return;
    };
    line.push('\n');
    let _ = unsafe { WriteFile(h, Some(line.as_bytes()), None, None) };
    // The agent goes on working: clear its amber "waiting" row.
    if let (true, Some(pid)) = (allow, ask.pid) {
        let mut m = HytteMessage::start(format!("agent:{}:{}", ask.name, pid), ask.name.clone());
        m.event = hytte_proto::TaskEvent::Resumed;
        m.source = Some("agent".into());
        m.pid = Some(pid);
        let _ = tx.send(m);
    }
}

/// The actions Hytte knows now, read like `hytte mcp` does: `config.toml`'s and approved packs'.
#[cfg(windows)]
fn known_actions() -> Vec<crate::config::NamedAction> {
    let text = std::fs::read_to_string(crate::config::config_path()).unwrap_or_default();
    let cfg = crate::config::parse(&text).unwrap_or_default();
    crate::packs::effective(
        cfg.script_panes(),
        cfg.named_actions(),
        &crate::packs::scan(),
    )
    .1
}

/// An agent asks to run a named action. Never a command string: only a name the user's own
/// config or an approved pack defines. Unknown names and a flood are refused here; the rest goes
/// to the human as an Allow / Deny card, and only a yes reaches the UI thread (as
/// `UiEvent::ActionApproved`, which nothing on the pipe can send). Every outcome is logged and
/// answered with one [`hytte_proto::Pressed`] line.
#[cfg(windows)]
fn run_action_request(
    h: windows::Win32::Foundation::HANDLE,
    cmd: hytte_proto::Cmd,
    ui_tx: &Sender<UiEvent>,
) {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Mutex;
    use windows::Win32::Storage::FileSystem::WriteFile;
    static NEXT: AtomicU64 = AtomicU64::new(1_000_000);
    static LIMIT: Mutex<Option<crate::agent_guard::Limiter>> = Mutex::new(None);
    let name = cmd.id.clone().unwrap_or_default();
    let raw_arg = cmd.text.clone();
    let say = |what: &str| {
        crate::agent_guard::audit("action_run", &name, what);
        if let Ok(mut line) = serde_json::to_string(&hytte_proto::Pressed {
            pressed: what.to_string(),
        }) {
            line.push('\n');
            let _ = unsafe { WriteFile(h, Some(line.as_bytes()), None, None) };
        }
    };
    let Some(action) = known_actions()
        .into_iter()
        .find(|a| a.name.eq_ignore_ascii_case(&name))
    else {
        return say("no such action (see action_list)");
    };
    // The argument becomes HYTTE_ARG, so it gets the same cleaning a pane row's does; one that
    // would change is refused, so what the Allow card shows is exactly what the action gets.
    let arg = match raw_arg.as_deref() {
        None => None,
        Some(a) => match crate::scriptpane::clean_arg(a) {
            Some(c) if c == a => Some(c),
            _ => return say("refused: the argument has characters that are not allowed"),
        },
    };
    let fits = LIMIT
        .lock()
        .map(|mut l| {
            l.get_or_insert_with(Default::default)
                .allow(std::time::Instant::now())
        })
        .unwrap_or(false);
    if !fits {
        return say("rate limited: at most 10 action runs a minute");
    }
    // Granted from a terminal with `hytte mcp grant`, and only for this exact command.
    let hash = crate::agent_guard::grant_hash(&action.name, &action.command, action.dir.as_deref());
    if crate::agent_guard::is_granted_in(&crate::agent_guard::grants_dir(), &action.name, &hash) {
        return say(&if start_action(ui_tx, &action.name, arg) {
            "started (you allowed this action in advance with `hytte mcp grant`)".to_string()
        } else {
            NOT_STARTED.to_string()
        });
    }
    let (reply, rx) = crossbeam_channel::bounded::<bool>(1);
    let shown_arg = arg
        .as_deref()
        .map(|a| format!(" with \"{}\"", a.chars().take(40).collect::<String>()))
        .unwrap_or_default();
    let ev = UiEvent::Ask {
        id: NEXT.fetch_add(1, Ordering::Relaxed),
        summary: format!("agent: run the action \"{}\"{shown_arg}?", action.name),
        pid: None,
        reply,
    };
    if ui_tx.send(ev).is_err() {
        return;
    }
    match rx.recv_timeout(std::time::Duration::from_secs(hytte_proto::ASK_WAIT_SECS)) {
        Ok(true) => say(&if start_action(ui_tx, &action.name, arg) {
            "allowed and started; its result appears on the pill".to_string()
        } else {
            NOT_STARTED.to_string()
        }),
        Ok(false) => say("denied by the user"),
        Err(_) => say("no answer: nobody allowed it (or the pill is paused)"),
    }
}

/// A read from an agent: ask the UI thread, which owns the model, and write the one JSON
/// string it returns as a [`hytte_proto::Pressed`] line. No answer in 3 s writes nothing.
#[cfg(windows)]
fn answer_query(
    h: windows::Win32::Foundation::HANDLE,
    cmd: hytte_proto::Cmd,
    ui_tx: &Sender<UiEvent>,
) {
    use windows::Win32::Storage::FileSystem::WriteFile;
    let (reply, rx) = crossbeam_channel::bounded::<String>(1);
    if ui_tx.send(UiEvent::Query(cmd, reply)).is_err() {
        return;
    }
    let Ok(pressed) = rx.recv_timeout(std::time::Duration::from_secs(3)) else {
        return;
    };
    if let Ok(mut line) = serde_json::to_string(&hytte_proto::Pressed { pressed }) {
        line.push('\n');
        let _ = unsafe { WriteFile(h, Some(line.as_bytes()), None, None) };
    }
}

const NOT_STARTED: &str =
    "allowed, but it did not start (it is already running, or the pill is paused)";

/// Hand an approved action to the UI thread and learn whether it really started.
#[cfg(windows)]
fn start_action(ui_tx: &Sender<UiEvent>, name: &str, arg: Option<String>) -> bool {
    let (tx, rx) = crossbeam_channel::bounded::<bool>(1);
    if ui_tx
        .send(UiEvent::ActionApproved(name.to_string(), arg, tx))
        .is_err()
    {
        return false;
    }
    rx.recv_timeout(std::time::Duration::from_secs(3))
        .unwrap_or(false)
}
