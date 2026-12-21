//! `hytte doctor`: checks that everything Hytte needs is in place and says how to fix what
//! isn't. Exit code 0 when nothing failed (warnings are suggestions), 1 otherwise.

use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Level {
    Ok,
    Warn,
    Fail,
}

#[derive(Debug)]
pub struct Line {
    pub level: Level,
    pub what: String,
    /// How to fix it; only on a warning or a failure.
    pub fix: Option<String>,
}

impl Line {
    fn ok(what: impl Into<String>) -> Self {
        Self {
            level: Level::Ok,
            what: what.into(),
            fix: None,
        }
    }
    fn warn(what: impl Into<String>, fix: impl Into<String>) -> Self {
        Self {
            level: Level::Warn,
            what: what.into(),
            fix: Some(fix.into()),
        }
    }
    fn fail(what: impl Into<String>, fix: impl Into<String>) -> Self {
        Self {
            level: Level::Fail,
            what: what.into(),
            fix: Some(fix.into()),
        }
    }
}

/// The report as text, one block per check.
pub fn render(lines: &[Line]) -> String {
    let mut out = String::from("Hytte doctor\n");
    for l in lines {
        let tag = match l.level {
            Level::Ok => "ok  ",
            Level::Warn => "warn",
            Level::Fail => "FAIL",
        };
        out.push_str(&format!("  {tag}  {}\n", l.what));
        if let Some(fix) = &l.fix {
            for (i, f) in fix.lines().enumerate() {
                out.push_str(&format!(
                    "        {}{f}\n",
                    if i == 0 { "fix: " } else { "     " }
                ));
            }
        }
    }
    let failed = lines.iter().filter(|l| l.level == Level::Fail).count();
    let warned = lines.iter().filter(|l| l.level == Level::Warn).count();
    out.push_str(&match (failed, warned) {
        (0, 0) => "\nAll good.\n".to_string(),
        (0, w) => format!("\nNo problems; {w} suggestion(s) above.\n"),
        (f, _) => format!("\n{f} problem(s) found.\n"),
    });
    out
}

/// 1 when any check failed.
pub fn exit_code(lines: &[Line]) -> i32 {
    i32::from(lines.iter().any(|l| l.level == Level::Fail))
}

/// An agent's hook state as `agents::status` reports it.
pub fn agent_line(name: &str, state: crate::agents::State) -> Line {
    use crate::agents::State::*;
    match state {
        Connected if name == "Codex" => {
            Line::ok("Codex: connected (type /hooks in Codex once to approve them, if you haven't)")
        }
        Connected => Line::ok(format!("{name}: connected")),
        Unreadable => Line::warn(
            format!("{name}: its settings file isn't plain JSON, so Hytte left it alone"),
            "remove the comments or trailing commas in it, then run `hytte setup agents`",
        ),
        NotConnected => Line::warn(
            format!("{name}: installed but not connected"),
            "run `hytte setup agents`",
        ),
        Stale => Line::fail(
            format!("{name}: its hooks point at a hytte.exe that is gone"),
            "run `hytte setup agents` (Hytte also repairs this when it starts)",
        ),
    }
}

/// An agent's MCP registration. Not registering is fine (it is opt-in), so it is never a warning.
pub fn mcp_line(name: &str, m: crate::agents::Mcp) -> Line {
    use crate::agents::Mcp::*;
    match m {
        Registered => Line::ok(format!("{name}: the hytte MCP tools are registered")),
        NotRegistered => Line::ok(format!(
            "{name}: MCP tools not registered (optional: `hytte setup mcp`)"
        )),
        Stale => Line::warn(
            format!("{name}: its hytte MCP entry points at a hytte.exe that is gone"),
            "run `hytte setup mcp` again",
        ),
    }
}

/// The daemon: is something answering on this user's pipe, and is it ours.
fn daemon_line() -> Line {
    match super::open_pipe(false) {
        Ok(_) => Line::ok("the pill is running"),
        Err(e) if super::is_absent(&e) => Line::fail(
            "the pill isn't running",
            "start it by running `hytte` (it also starts with Windows if autostart is on)",
        ),
        Err(e) => Line::fail(
            format!("can't use Hytte's pipe: {e}"),
            "another user's program may hold it; close Hytte there, or restart this one",
        ),
    }
}

#[cfg(windows)]
pub(crate) fn setup_health() -> Vec<Line> {
    let mut lines = integration_checks();
    pack_checks(&mut lines);
    lines
}

pub fn checks() -> Vec<Line> {
    let mut v = vec![];
    let exe: Option<PathBuf> = std::env::current_exe().ok();
    v.push(Line::ok(format!(
        "hytte {} at {}",
        env!("CARGO_PKG_VERSION"),
        exe.as_ref()
            .map_or("(unknown path)".into(), |p| p.display().to_string())
    )));
    if crate::setup::is_scoop() {
        v.push(Line::ok(
            "installed with Scoop (update with `scoop update hytte`; Hytte doesn't self-update)",
        ));
    }
    v.push(daemon_line());

    // PATH: shell hooks and scripts call `hytte` by name.
    let on_path = std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join("hytte.exe").is_file()));
    v.push(if on_path {
        Line::ok("`hytte` is on PATH")
    } else {
        Line::fail(
            "`hytte` isn't on PATH (in this terminal)",
            "run `hytte setup`, then open a new terminal",
        )
    });

    v.extend(integration_checks());
    let cfg = crate::config::config_path();
    match std::fs::read_to_string(&cfg) {
        Ok(text) => match crate::config::problem(&text, true) {
            Some(p) => v.push(Line::fail(
                format!("config.toml: {p}"),
                format!("edit {}", cfg.display()),
            )),
            None => v.push(Line::ok("config.toml is fine")),
        },
        Err(_) => v.push(Line::ok("no config.toml (defaults in use)")),
    }
    pack_checks(&mut v);
    v
}

fn integration_checks() -> Vec<Line> {
    let mut v = Vec::new();
    #[cfg(windows)]
    {
        let shells = crate::setup::shell_status();
        for (name, set_up, path) in &shells {
            v.push(if *set_up {
                Line::ok(format!("{name}: command tracking is set up"))
            } else {
                Line::warn(
                    format!("{name}: command tracking isn't set up ({})", path.display()),
                    "run `hytte setup`, then open a new terminal",
                )
            });
        }
        let ps_hooked = shells
            .iter()
            .any(|(n, s, _)| *s && *n == "Windows PowerShell");
        if let Some(policy) = crate::setup::ps51_blocked().filter(|_| ps_hooked) {
            v.push(Line::fail(
                format!("Windows PowerShell won't load profiles (policy: {policy})"),
                "Set-ExecutionPolicy -Scope CurrentUser RemoteSigned",
            ));
        }
    }

    let agents = crate::agents::status();
    if agents.is_empty() {
        v.push(Line::ok(
            "no supported coding agent found (nothing to connect)",
        ));
    }
    for (name, state) in agents {
        v.push(agent_line(name, state));
    }

    for (name, m) in crate::agents::mcp_status() {
        v.push(mcp_line(name, m));
    }

    v
}

fn pack_checks(lines: &mut Vec<Line>) {
    let packs = crate::packs::scan();
    for pack in &packs {
        check_pack(pack, lines);
    }
}

fn check_pack(pack: &crate::packs::Pack, lines: &mut Vec<Line>) {
    use crate::packs::State;
    let name = &pack.folder;
    match &pack.state {
        State::Bad(reason) => {
            lines.push(Line::fail(
                format!("pane pack {name}: Bad ({reason})"),
                format!("edit {}", pack.path.join("pane.toml").display()),
            ));
            return;
        }
        State::Pending => lines.push(Line::warn(
            format!("pane pack {name}: waiting for Run"),
            "review the command on the pill and choose Run to enable the pane",
        )),
        State::Ignored => lines.push(Line::ok(format!("pane pack {name}: ignored"))),
        State::Approved => {}
    }
    if let Some(command) = missing_pack_command(pack) {
        lines.push(Line::fail(
            format!("pane pack {name}: command missing ({command})"),
            format!(
                "install the command on PATH or correct {}",
                pack.path.join("pane.toml").display()
            ),
        ));
    } else if pack.state == State::Approved {
        lines.push(Line::ok(format!("pane pack {name}: approved")));
    }
}

// Inspect literal commands only. Evaluating cmd expansions or shell expressions here could
// run an unapproved pack. The runner uses cmd.exe with the pack folder as its working directory.
fn missing_pack_command(pack: &crate::packs::Pack) -> Option<String> {
    #[cfg(not(windows))]
    {
        let _ = pack;
        None
    }
    #[cfg(windows)]
    {
        let command = pack.command.trim_start_matches('@').trim_start();
        if command.contains(['%', '!', '^', '&', '|', '<', '>', '(', ')']) {
            return None;
        }
        let words: Vec<_> = command
            .split('"')
            .enumerate()
            .flat_map(|(i, part)| {
                if i % 2 == 0 {
                    part.split_whitespace().collect::<Vec<_>>()
                } else {
                    vec![part]
                }
            })
            .collect();
        let exe = *words.first()?;
        let plain = exe.to_ascii_lowercase();
        if [
            "assoc", "break", "call", "cd", "chdir", "cls", "color", "copy", "date", "del", "dir",
            "echo", "endlocal", "erase", "exit", "for", "ftype", "goto", "if", "md", "mkdir",
            "mklink", "move", "path", "pause", "popd", "prompt", "pushd", "rd", "rem", "ren",
            "rename", "rmdir", "set", "setlocal", "shift", "start", "time", "title", "type", "ver",
            "verify", "vol",
        ]
        .contains(&plain.as_str())
            || (plain.len() == 2 && plain.ends_with(':'))
        {
            return None;
        }
        let process_path = std::env::var_os("PATH").unwrap_or_default();
        let extensions = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
        let found_at = |path: PathBuf| {
            path.is_file()
                || (path.extension().is_none()
                    && extensions
                        .split(';')
                        .any(|ext| path.with_extension(ext.trim_start_matches('.')).is_file()))
        };
        let explicit = exe.contains(['/', '\\', ':']);
        if !found_at(pack.path.join(exe))
            && (explicit
                || !std::env::split_paths(&process_path)
                    .any(|dir| found_at(pack.path.join(dir).join(exe))))
        {
            return Some(exe.into());
        }
        if matches!(plain.trim_end_matches(".exe"), "powershell" | "pwsh") {
            for args in words[1..].windows(2) {
                if args[0].eq_ignore_ascii_case("-command") {
                    break;
                }
                if args[0].eq_ignore_ascii_case("-file") {
                    let file = args[1];
                    return (file != "-" && !pack.path.join(file).is_file()).then(|| file.into());
                }
            }
        }
        None
    }
}

pub fn run() {
    let lines = checks();
    print!("{}", render(&lines));
    std::process::exit(exit_code(&lines));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::State;

    #[test]
    fn failures_say_how_to_fix_and_set_the_exit_code() {
        let lines = vec![
            Line::ok("fine"),
            Line::warn("meh", "do this"),
            Line::fail("broken", "do that\nthen this"),
        ];
        let text = render(&lines);
        assert!(text.contains("  ok    fine"), "{text}");
        assert!(text.contains("  warn  meh\n        fix: do this"), "{text}");
        assert!(
            text.contains("  FAIL  broken\n        fix: do that\n             then this"),
            "{text}"
        );
        assert!(text.contains("1 problem(s) found."));
        assert_eq!(exit_code(&lines), 1);
        // Warnings alone are not a failure.
        assert_eq!(exit_code(&lines[..2]), 0);
        assert!(render(&lines[..1]).contains("All good."));
    }

    #[test]
    fn mcp_registration_is_optional_but_a_dead_path_is_flagged() {
        use crate::agents::Mcp;
        assert_eq!(mcp_line("Codex", Mcp::Registered).level, Level::Ok);
        let off = mcp_line("Codex", Mcp::NotRegistered);
        assert_eq!(off.level, Level::Ok);
        assert!(off.what.contains("hytte setup mcp"));
        let stale = mcp_line("Claude Code", Mcp::Stale);
        assert_eq!(stale.level, Level::Warn);
        assert!(stale.fix.unwrap().contains("hytte setup mcp"));
    }

    #[test]
    fn agent_states_map_to_levels() {
        assert_eq!(agent_line("Claude Code", State::Connected).level, Level::Ok);
        assert_eq!(agent_line("Codex", State::NotConnected).level, Level::Warn);
        let stale = agent_line("Cursor", State::Stale);
        assert_eq!(stale.level, Level::Fail);
        assert!(stale.fix.unwrap().contains("hytte setup agents"));
    }
}

#[cfg(test)]
mod agent_health_tests {
    use super::*;
    use crate::agents::State;

    #[test]
    fn an_unreadable_settings_file_is_a_warning_with_the_fix() {
        let l = agent_line("Gemini CLI", State::Unreadable);
        assert_eq!(l.level, Level::Warn);
        assert!(l.what.contains("isn't plain JSON"));
        assert!(l.fix.unwrap().contains("hytte setup agents"));
    }

    #[test]
    fn codex_is_reminded_to_approve_its_hooks() {
        let l = agent_line("Codex", State::Connected);
        assert_eq!(l.level, Level::Ok);
        assert!(l.what.contains("/hooks"));
        assert!(!agent_line("Claude Code", State::Connected)
            .what
            .contains("/hooks"));
    }
}
