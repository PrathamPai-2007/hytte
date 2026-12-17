//! Drop Vault job queue + worker pool.
//! The COM `IDropTarget` lives in `window.rs` (UI-thread STA) and feeds
//! `DropJob`s here; short-lived workers run transforms and report back.

use crate::transforms::Conv;
use crate::ui_state::UiEvent;
use crossbeam_channel::{Receiver, Sender};
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct DropJob {
    pub paths: Vec<PathBuf>,
    pub text: Option<String>,
    /// Explicit shelf action for `paths`; `None` = per-type default.
    pub op: Option<crate::transforms::Conv>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DropKind {
    #[default]
    Keep,
    Image,
    Text {
        qr: bool,
        decode: bool,
    },
}

impl DropJob {
    pub fn kind(&self) -> DropKind {
        if let [path] = self.paths.as_slice() {
            if path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|ext| {
                    ["png", "jpg", "jpeg", "webp", "bmp"]
                        .iter()
                        .any(|e| ext.eq_ignore_ascii_case(e))
                })
            {
                return DropKind::Image;
            }
        }
        if let Some(text) = self
            .text
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 2300)
        {
            return DropKind::Text {
                qr: true,
                decode: crate::transforms::decode(text).is_some(),
            };
        }
        DropKind::Keep
    }
}

impl DropKind {
    pub fn actions(self) -> [Option<(&'static str, Conv)>; 2] {
        match self {
            Self::Keep => [None, None],
            Self::Image => [
                Some(("Read text", Conv::Ocr)),
                Some(("Copy as Markdown", Conv::Markdown)),
            ],
            Self::Text { qr, decode } => [
                qr.then_some(("QR code", Conv::Qr)),
                decode.then_some(("Decode", Conv::Decode)),
            ],
        }
    }
}

#[derive(Debug, Clone)]
pub struct DropResult {
    pub summary: String,
    pub open: Option<PathBuf>,
    pub copy: Option<String>,
}

pub fn spawn_workers(rx: Receiver<DropJob>, ui_tx: Sender<UiEvent>) {
    // Tiny pool of 2 workers; jobs are short-lived.
    for _ in 0..2 {
        let rx = rx.clone();
        let ui_tx = ui_tx.clone();
        std::thread::spawn(move || {
            #[cfg(windows)]
            crate::proc::eco_thread();
            while let Ok(job) = rx.recv() {
                if let (Some(text), Some(Conv::Qr)) = (&job.text, job.op) {
                    let result =
                        crate::transforms::qr_png(text.trim()).and_then(crate::shelf::stage_qr);
                    let event = match result {
                        Ok(item) => UiEvent::DropQr(item),
                        Err(summary) => UiEvent::DropDone(DropResult {
                            summary,
                            open: None,
                            copy: None,
                        }),
                    };
                    let _ = ui_tx.send(event);
                    continue;
                }
                let res = handle_job(&job);
                if let Some(c) = &res.copy {
                    let _ = ui_tx.send(UiEvent::SetClipboard(c.clone()));
                }
                let _ = ui_tx.send(UiEvent::DropDone(res));
            }
        });
    }
}

fn handle_job(job: &DropJob) -> DropResult {
    let mut summaries = vec![];
    let mut open = None;
    let mut copy = None;
    if let Some(t) = &job.text {
        let o = if job.op == Some(Conv::Decode) {
            match crate::transforms::decode(t.trim()) {
                Some((_, text, summary)) => crate::transforms::Outcome {
                    summary,
                    open: None,
                    copy: Some(text),
                },
                None => crate::transforms::Outcome {
                    summary: "Nothing to decode".into(),
                    ..Default::default()
                },
            }
        } else {
            handle_text(t)
        };
        summaries.push(o.summary);
        copy = o.copy.or(copy);
    }
    for p in &job.paths {
        let o = crate::transforms::run(job.op.unwrap_or(crate::transforms::Conv::Auto), p);
        summaries.push(o.summary);
        open = o.open.or(open);
        copy = o.copy.or(copy);
    }
    DropResult {
        summary: summaries.join(" | "),
        open,
        copy,
    }
}

fn handle_text(t: &str) -> crate::transforms::Outcome {
    let trimmed = t.trim();
    if trimmed.is_empty() {
        return crate::transforms::Outcome {
            summary: "Empty text".into(),
            ..Default::default()
        };
    }
    if let Ok(out) = crate::transforms::toggle_json(trimmed) {
        let kind = if trimmed.contains('\n') {
            "minified"
        } else {
            "prettified"
        };
        return crate::transforms::Outcome {
            summary: format!("JSON {kind} · copied"),
            open: None,
            copy: Some(out),
        };
    }
    crate::transforms::Outcome {
        summary: format!("Text copied · {} chars", trimmed.chars().count()),
        open: None,
        copy: Some(trimmed.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_files_keep_the_existing_shelf_drop() {
        let mut job = DropJob {
            paths: vec!["pic.PNG".into()],
            text: None,
            op: None,
        };
        assert_eq!(job.kind(), DropKind::Image);
        job.paths.push("notes.md".into());
        assert_eq!(job.kind(), DropKind::Keep);
    }

    #[test]
    fn short_text_exposes_only_eligible_transforms() {
        let mut job = DropJob {
            paths: vec![],
            text: Some("a sentence".into()),
            op: None,
        };
        assert_eq!(job.kind().actions(), [Some(("QR code", Conv::Qr)), None]);
        job.text = Some("#ff8800".into());
        assert_eq!(job.kind().actions()[1], Some(("Decode", Conv::Decode)));
        job.text = Some("a".repeat(2301));
        assert_eq!(job.kind(), DropKind::Keep);
    }
}
