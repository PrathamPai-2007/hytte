//! Fetching over HTTPS with Windows' own `curl.exe` (System32, by absolute path), so no HTTP
//! stack is linked into Hytte. Used by the updater, the weather and the lyrics. Always run on a
//! worker thread: it blocks until the reply (or the timeout).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Percent-encode a query value (UTF-8 bytes; only unreserved characters stay as they are).
pub fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn system_tool(name: &str) -> PathBuf {
    std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
        .join("System32")
        .join(name)
}

/// GET `url`. `out` = save the body to this file, else return it. `secs` and `max_bytes` bound
/// the transfer. HTTPS only (including after a redirect) in release builds; debug builds also
/// take `file://` so an update can be tried against a local fake release.
pub fn fetch(url: &str, out: Option<&Path>, secs: u32, max_bytes: u64) -> Result<Vec<u8>, String> {
    let mut cmd = curl(url, secs, max_bytes);
    cmd.arg("--fail");
    if let Some(p) = out {
        cmd.arg("-o").arg(p);
    }
    let o = cmd
        .output()
        .map_err(|e| format!("couldn't run curl.exe: {e}"))?;
    if !o.status.success() {
        let err = String::from_utf8_lossy(&o.stderr);
        return Err(format!("download failed: {}", err.trim()));
    }
    Ok(o.stdout)
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum HttpError {
    Connection,
    Timeout,
    Other,
}

/// Keep the response status and body so callers can distinguish input and service errors.
pub(crate) fn fetch_http(
    url: &str,
    secs: u32,
    max_bytes: u64,
) -> Result<(u16, Vec<u8>), HttpError> {
    let o = curl(url, secs, max_bytes)
        .args(["--write-out", "\n%{http_code}"])
        .output()
        .map_err(|_| HttpError::Other)?;
    http_response(o)
}

fn http_response(o: Output) -> Result<(u16, Vec<u8>), HttpError> {
    if !o.status.success() {
        return Err(match o.status.code() {
            Some(5..=7) => HttpError::Connection,
            Some(28) => HttpError::Timeout,
            _ => HttpError::Other,
        });
    }
    let mut body = o.stdout;
    let split = body
        .iter()
        .rposition(|&byte| byte == b'\n')
        .ok_or(HttpError::Other)?;
    let status = std::str::from_utf8(&body[split + 1..])
        .ok()
        .and_then(|code| code.parse().ok())
        .ok_or(HttpError::Other)?;
    body.truncate(split);
    Ok((status, body))
}

fn curl(url: &str, secs: u32, max_bytes: u64) -> Command {
    let mut cmd = Command::new(system_tool("curl.exe"));
    cmd.args([
        "-q",
        "-sSL",
        "--max-time",
        &secs.to_string(),
        "--max-filesize",
        &max_bytes.to_string(),
    ]);
    if !cfg!(debug_assertions) {
        cmd.args(["--proto", "=https", "--proto-redir", "=https"]);
    }
    cmd.arg("-H")
        .arg(format!("User-Agent: hytte/{}", env!("CARGO_PKG_VERSION")))
        .arg(url);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_values_are_percent_encoded_as_utf8() {
        assert_eq!(encode("Bergen"), "Bergen");
        assert_eq!(encode("Tromsø"), "Troms%C3%B8");
        assert_eq!(encode("São Paulo"), "S%C3%A3o%20Paulo");
        assert_eq!(encode("a&b=c?d#e"), "a%26b%3Dc%3Fd%23e");
        assert_eq!(encode("東京"), "%E6%9D%B1%E4%BA%AC");
        assert_eq!(encode(""), "");
    }
}
