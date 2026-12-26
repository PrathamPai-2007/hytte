//! Offscreen pictures of the scenes, for eyeballing UI changes (`HYTTE_SNAP_DIR`).

use super::*;
use crate::ui_state::MediaInfo;
use hytte_proto::ports::PortInfo;

fn bitmap_props(opts: D2D1_BITMAP_OPTIONS) -> D2D1_BITMAP_PROPERTIES1 {
    D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: opts,
        ..Default::default()
    }
}

impl Renderer {
    /// A renderer drawing into an offscreen canvas-sized bitmap (no window).
    pub(super) fn offscreen(scale: f32) -> windows::core::Result<Self> {
        let factory1: ID2D1Factory1 =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        let dc = crate::gpu::offscreen(&factory1)?;
        let mut r = Self::build(factory1, dc.cast()?, None)?;
        r.set_scale(scale);
        let size = D2D_SIZE_U {
            width: r.px.0 as u32,
            height: r.px.1 as u32,
        };
        unsafe {
            let target =
                dc.CreateBitmap(size, None, 0, &bitmap_props(D2D1_BITMAP_OPTIONS_TARGET))?;
            dc.SetTarget(&target);
        }
        Ok(r)
    }

    /// An offscreen renderer of an arbitrary size (the settings window).
    fn offscreen_sized(w: i32, h: i32, scale: f32) -> windows::core::Result<Self> {
        let factory1: ID2D1Factory1 =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        let dc = crate::gpu::offscreen(&factory1)?;
        let mut r = Self::build(factory1, dc.cast()?, None)?;
        r.px = (w, h);
        r.scale = scale;
        let size = D2D_SIZE_U {
            width: w as u32,
            height: h as u32,
        };
        unsafe {
            let target =
                dc.CreateBitmap(size, None, 0, &bitmap_props(D2D1_BITMAP_OPTIONS_TARGET))?;
            dc.SetTarget(&target);
        }
        Ok(r)
    }

    /// The canvas as premultiplied BGRA rows.
    pub(super) fn read_back(&self) -> Vec<u8> {
        let dc: ID2D1DeviceContext = self.rt.cast().unwrap();
        let (w, h) = (self.px.0 as u32, self.px.1 as u32);
        unsafe {
            let target: ID2D1Bitmap = dc.GetTarget().unwrap().cast().unwrap();
            let cpu = dc
                .CreateBitmap(
                    D2D_SIZE_U {
                        width: w,
                        height: h,
                    },
                    None,
                    0,
                    &bitmap_props(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW),
                )
                .unwrap();
            cpu.CopyFromBitmap(None, &target, None).unwrap();
            let map = cpu.Map(D2D1_MAP_OPTIONS_READ).unwrap();
            let mut out = Vec::with_capacity((w * h * 4) as usize);
            for y in 0..h {
                let row = map.bits.add((y * map.pitch) as usize);
                out.extend_from_slice(std::slice::from_raw_parts(row, (w * 4) as usize));
            }
            cpu.Unmap().unwrap();
            out
        }
    }
}

#[test]
fn floating_reference_flattens_visible_redactions() {
    use crate::ui_state::{ArtBitmap, ShelfPreviewImage, ShelfPreviewView};
    let renderer = Renderer::offscreen_sized(200, 150, 1.0).unwrap();
    let source = [12, 34, 56, 255];
    let image = std::sync::Arc::new(ShelfPreviewImage {
        bitmap: ArtBitmap {
            w: 64,
            h: 64,
            bgra: source.repeat(64 * 64),
        },
        dimensions: (64, 64),
        version: None,
    });
    let mark = crate::convert::CropPixels {
        source: image.dimensions,
        left: 0,
        top: 0,
        right: 32,
        bottom: 64,
    };
    renderer.draw_reference(&image, &ShelfPreviewView::default(), &[mark]);
    let pixels = renderer.read_back();
    let pixel = |x: usize, y: usize| &pixels[(200 * y + x) * 4..(200 * y + x) * 4 + 4];
    assert_eq!(pixel(75, 40), [0, 0, 0, 255]);
    assert_eq!(pixel(105, 40), source);
    assert_eq!(&image.bitmap.bgra[..4], &source);
}

fn shoot(
    r: &mut Renderer,
    dir: &std::path::Path,
    name: &str,
    m: &Model,
    scene: Scene,
    light: bool,
) {
    shoot_at(r, dir, name, m, scene, light, None);
}

/// `shoot` with the pointer at a pill-relative point.
fn shoot_at(
    r: &mut Renderer,
    dir: &std::path::Path,
    name: &str,
    m: &Model,
    scene: Scene,
    light: bool,
    at: Option<(f32, f32)>,
) {
    let (w, h, px) = render_crop(r, m, scene, light, at, 1);
    // `HYTTE_SNAP_ALPHA=1`: transparent frames for the landing page instead of pictures on
    // the wallpaper.
    if std::env::var_os("HYTTE_SNAP_ALPHA").is_some() {
        save_alpha(dir, name, w, h, &px);
        SHOT.with(|v| v.borrow_mut().push(name.to_string()));
        return;
    }
    // Premultiplied BGRA over the wallpaper, as an RGB PNG.
    let bg = if light {
        [226.0, 230.0, 236.0]
    } else {
        [46.0, 52.0, 58.0]
    };
    let img = image::RgbImage::from_fn(w as u32, h as u32, |x, y| {
        let i = ((y * w as u32 + x) * 4) as usize;
        let a = px[i + 3] as f32 / 255.0;
        // BGRA -> RGB
        let ch = |c: usize, b: f32| (px[i + c] as f32 + b * (1.0 - a)).min(255.0) as u8;
        image::Rgb([ch(2, bg[0]), ch(1, bg[1]), ch(0, bg[2])])
    });
    img.save(dir.join(format!("{name}.png"))).unwrap();
    SHOT.with(|v| v.borrow_mut().push(name.to_string()));
}

/// Draw one settled scene (`draws` times over, the same frame) and read back the pill's box
/// (with its margin and glow) as premultiplied BGRA rows: (width, height, pixels).
fn render_crop(
    r: &mut Renderer,
    m: &Model,
    scene: Scene,
    light: bool,
    at: Option<(f32, f32)>,
    draws: usize,
) -> (i32, i32, Vec<u8>) {
    let mut an = Anim::new(120.0, 24.0);
    an.set_scene(scene, r.measured_size(m, scene), m.glow(scene));
    for _ in 0..240 {
        an.step(1.0 / 60.0);
    }
    let fr = Frame {
        model: m,
        anim: &an,
        now: Instant::now(),
        dt: 1.0 / 60.0,
        mouse: at.map(|(x, y)| (x + (CANVAS_W - an.rect.w.pos as f32) / 2.0, y)),
        pressed: false,
        light,
        accent: BLUE,
        focus: None,
        armed: false,
        ringing: true,
        caret_on: true,
    };
    let crop = r.plan(an.rect.w.pos as f32, an.rect.h.pos as f32, false, 0.0, true);
    let mut hits = vec![];
    // A picture shows each value where it settles, not mid-ease from the shot before.
    r.reset_tweens();
    for _ in 0..draws {
        r.draw(&fr, crop, &mut hits);
    }
    // Only the pill's box, read back from the canvas-sized target.
    let (x0, w, h) = (crop.clip.0, crop.clip.2 - crop.clip.0, crop.clip.3);
    let all = r.read_back();
    let cw = crop.w_px;
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let i = ((y * cw + x0) * 4) as usize;
        px.extend_from_slice(&all[i..i + (w * 4) as usize]);
    }
    (w, h, px)
}

/// A steady background copied from its bitmaps is the picture that painting it gives, at a
/// whole and at a fractional scale (where the pill sits between device pixels): no more than
/// one channel in 2,000 off by more than 2 levels.
#[test]
fn the_cached_background_matches_the_painted_one() {
    for scale in [1.0, 1.5, 2.0] {
        // No software Direct3D device (a stripped CI image): nothing to compare.
        let Ok(mut r) = Renderer::offscreen(scale) else {
            return;
        };
        let m = model();
        for (scene, light) in [
            (Scene::ExpHome, false),
            (Scene::ExpTasks, false),
            (Scene::CompactTask, true),
            (Scene::Idle, false),
        ] {
            r.drop_background();
            let (_, _, painted) = render_crop(&mut r, &m, scene, light, None, 1);
            assert!(!r.background_cached(), "one frame is never cached");
            let (_, _, copied) = render_crop(&mut r, &m, scene, light, None, 3);
            assert!(r.background_cached(), "{scene:?}: a steady pill is");
            let worst = painted
                .iter()
                .zip(&copied)
                .map(|(a, b)| a.abs_diff(*b))
                .max()
                .unwrap();
            let off = painted
                .iter()
                .zip(&copied)
                .filter(|(a, b)| a.abs_diff(**b) > 2)
                .count();
            // Curves are flattened a hair differently at another sub-pixel phase: a pixel or two
            // on an edge may differ, never the picture.
            assert!(
                off * 2000 <= painted.len(),
                "{scene:?} at {scale}x: {off} channels differ (worst by {worst} levels)"
            );
        }
    }
}

/// Render scale for the snapshot tests: 2x unless `HYTTE_SNAP_SCALE` says otherwise (the
/// landing page wants 3).
fn snap_scale() -> f32 {
    std::env::var("HYTTE_SNAP_SCALE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(2.0)
}

/// One frame as straight-alpha RGBA, as the landing page's `FramePill` expects, and its
/// `[width, height, last painted row]` line for the `FRAMES` table.
fn save_alpha(dir: &std::path::Path, name: &str, w: i32, h: i32, px: &[u8]) {
    let img = image::RgbaImage::from_fn(w as u32, h as u32, |x, y| {
        let i = ((y * w as u32 + x) * 4) as usize;
        let a = px[i + 3];
        let un = |c: u8| {
            if a == 0 {
                0
            } else {
                (c as u32 * 255 / a as u32).min(255) as u8
            }
        };
        image::Rgba([un(px[i + 2]), un(px[i + 1]), un(px[i]), a])
    });
    // One past the last row painted at all down the middle (the glow's end), as the
    // frames already on the site count it.
    let mid = (w / 2) as u32;
    let last = (0..h as u32)
        .rev()
        .find(|y| img.get_pixel(mid, *y)[3] > 0)
        .map_or(0, |y| y + 1);
    img.save(dir.join(format!("{name}.png"))).unwrap();
    println!("\"{name}\": [{w}, {h}, {last}],");
}

/// Frames for the landing page (`landing-page/public/frames`): the scene at 3x on a
/// transparent canvas, straight-alpha RGBA, as its `FramePill` expects. Prints each frame's
/// `[width, height, last painted row]` for the `FRAMES` table.
#[test]
#[ignore]
fn landing_frames() {
    use crate::config::ScriptPane;
    use crate::ollama::Status;
    use crate::ui_state::{AiKind, REPLY_W};
    let dir = std::path::PathBuf::from(std::env::var("HYTTE_SNAP_DIR").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let mut r = Renderer::offscreen(3.0).unwrap();
    let now = Instant::now();
    let save = |r: &mut Renderer, name: &str, m: &Model, scene: Scene| {
        let (w, h, px) = render_crop(r, m, scene, false, None, 1);
        save_alpha(&dir, name, w, h, &px);
    };
    // The chips the site shows: a meeting, an agent's ask, an update, a hog, a download.
    use crate::ui_state::{Chip, ChipAction, Prio, Tone};
    let chip = |r: &mut Renderer,
                name: &str,
                text: &str,
                tone: Tone,
                prio: Prio,
                extra: Vec<(&str, ChipAction)>| {
        let mut m = model();
        m.now = Some(now);
        let mut c = Chip::new(text, now);
        c.tone = tone;
        c.prio = prio;
        c.extra = extra.into_iter().map(|(l, a)| (l.to_string(), a)).collect();
        m.chip = Some(c);
        save(r, name, &m, Scene::ExpChip);
    };
    chip(
        &mut r,
        "meeting",
        "Design review starts in 5 min",
        Tone::Info,
        Prio::Alert,
        vec![("Join", ChipAction::OpenUrl("https://example.com".into()))],
    );
    chip(
        &mut r,
        "ask",
        "Running: git push origin main",
        Tone::Warn,
        Prio::Ask,
        vec![
            ("Allow", ChipAction::Answer(1, true)),
            ("Deny", ChipAction::Answer(1, false)),
        ],
    );
    chip(
        &mut r,
        "update",
        concat!(
            "Hytte ",
            env!("CARGO_PKG_VERSION"),
            " is available\nNotification rules, batch Shelf tools and backups."
        ),
        Tone::Info,
        Prio::Update,
        vec![
            ("Update", ChipAction::InstallUpdate),
            (
                "Later",
                ChipAction::UpdateLater(concat!("v", env!("CARGO_PKG_VERSION")).into()),
            ),
        ],
    );
    chip(
        &mut r,
        "hog",
        "chrome.exe has used 87% CPU for 60 s",
        Tone::Warn,
        Prio::Alert,
        vec![
            ("Kill", ChipAction::KillPid(1, "chrome.exe".into())),
            ("Ignore", ChipAction::IgnoreExe("chrome.exe".into())),
        ],
    );
    {
        let mut m = model();
        m.now = Some(now);
        let mut c = Chip::new("holiday-photos.zip finished downloading", now);
        c.prio = Prio::Alert;
        c.open = Some(r"C:\x".into());
        c.extra = vec![("Shelve".into(), ChipAction::Shelve(r"C:\x".into()))];
        m.chip = Some(c);
        save(&mut r, "download", &m, Scene::ExpChip);
    }
    let mut m = model();
    let c = hytte_proto::Cmd {
        id: Some("deploy".into()),
        title: Some("Deploy".into()),
        text: Some("Uploading assets…".into()),
        progress: Some(62),
        ..hytte_proto::Cmd::card()
    };
    m.card(&c, now);
    m.show_card(now);
    save(&mut r, "card", &m, Scene::ExpChip);
    let mut m = model();
    m.panes = Config::default().panes;
    m.apply_scripts(&[ScriptPane {
        name: "Server".into(),
        command: "curl -s localhost:3000/health".into(),
        every: 300,
        ..Default::default()
    }]);
    m.script_text(
        "Server",
        "● up  ·  v2.0.0\n3 users online\np95 142 ms",
        None,
        now,
    );
    m.selected = Some(Panel::Script(0));
    save(&mut r, "script-pane", &m, Scene::ExpScript(0));
    // The Ask pane with an answer, and the card an Explain on a clip comes in.
    let mut m = model();
    m.panes = Config::default().panes;
    m.apply_ai(&crate::config::Ai {
        enabled: true,
        ..Default::default()
    });
    m.ask.status = Status::Ready;
    let fit = |r: &Renderer, m: &mut Model| {
        let h = r.wrapped_h(&m.ask.reply.shown, REPLY_W);
        m.ask.reply.measured_h(h);
        let b = m.ask_box_h();
        m.ask.reply.settle(b);
        if let Some(c) = m.ai_card.as_mut() {
            let h = r.wrapped_h(&c.reply.shown, REPLY_W);
            c.reply.measured_h(h);
        }
        let b = m.ai_box_h();
        if let Some(c) = m.ai_card.as_mut() {
            c.reply.settle(b);
        }
    };
    m.ask_edit
        .set("why does cargo say the borrow checker hates me");
    let job = m.begin_ask().unwrap();
    m.ai_text(
        job.seq,
        false,
        "The borrow checker allows one mutable reference or many shared ones, never both at once. Look for a reference you still hold while you change the value, and shorten how long the first one lives.",
    );
    m.ai_done(job.seq, false, Ok(()), Instant::now());
    m.selected = Some(Panel::Ask);
    fit(&r, &mut m);
    save(&mut r, "ask-pane", &m, Scene::ExpAsk);
    let job = m.begin_ai(
        AiKind::Explain,
        "this clip",
        "cargo test --workspace -- --test-threads=1",
    );
    m.ai_text(
        job.seq,
        true,
        "It builds every crate in the workspace and runs all the tests, one at a time instead of in parallel, which is slower but keeps the output in order.",
    );
    m.ai_done(job.seq, true, Ok(()), Instant::now());
    fit(&r, &mut m);
    save(&mut r, "ask-card", &m, Scene::ExpAi);

    // 1.9.2: the Agents pane with its day line, an agent asking you, and drag mode.
    {
        use crate::tasks::{AgentInfo, TaskState, TaskUpdate};
        let agent = |id: &str,
                     label: &str,
                     project: &str,
                     ev: TaskEvent,
                     line: Option<&str>,
                     msg: Option<&str>,
                     info: AgentInfo| {
            TaskUpdate::Upsert(TaskState {
                task_id: id.into(),
                label: label.into(),
                progress: None,
                event: ev,
                duration_ms: None,
                stderr_tail: None,
                source: "agent".into(),
                pid: Some(4242),
                delay_ms: 0,
                message: msg.map(Into::into),
                exit_code: None,
                line: line.map(Into::into),
                cwd: Some(format!(r"C:\src\{project}")),
                agent: info,
                updated: now,
            })
        };
        let busy = |file: &str, subagents: u32, context: u64| AgentInfo {
            file: Some(file.to_string()),
            subagent: subagents > 0,
            context: Some(context),
        };
        let mut m = model();
        m.now = Some(now);
        m.tasks.clear();
        m.panes.agents = true;
        let t0 = now - std::time::Duration::from_secs(8 * 60);
        m.apply_task(
            agent(
                "a",
                "Claude Code",
                "hytte",
                TaskEvent::Progress,
                Some("Editing render/agents.rs"),
                None,
                busy("render/agents.rs", 1, 84_000),
            ),
            t0,
        );
        m.apply_task(
            agent(
                "b",
                "Codex",
                "billing-service",
                TaskEvent::NeedsInput,
                None,
                Some("Allow: git push origin main?"),
                Default::default(),
            ),
            now,
        );
        m.apply_task(
            agent(
                "c",
                "Copilot CLI",
                "docs",
                TaskEvent::Progress,
                Some("Running: cargo test"),
                None,
                busy("README.md", 0, 41_000),
            ),
            t0,
        );
        // A day's worth, as the pane adds it up (the live turns above count on top).
        let day = crate::timer::local_day(crate::timer::now_ms());
        let at = |mins: u64| now.checked_sub(std::time::Duration::from_secs(mins * 60));
        if let (Some(a), Some(b), Some(c), Some(d)) = (at(240), at(120), at(100), at(30)) {
            m.day.note("past1", TaskEvent::Start, a, day);
            m.day.note("past1", TaskEvent::NeedsInput, b, day);
            m.day.note("past1", TaskEvent::Resumed, c, day);
            m.day.note("past1", TaskEvent::Done, d, day);
            for i in 0..6 {
                m.day.note(&format!("t{i}"), TaskEvent::Done, now, day);
            }
        }
        m.expire(now);
        save(&mut r, "agents", &m, Scene::ExpAgents);
    }
    {
        // What an agent's `card` tool call looks like: a question with two buttons.
        let mut m = model();
        let c = hytte_proto::Cmd {
            title: Some("Claude Code asks".into()),
            text: Some("Run the migration on staging?".into()),
            buttons: vec!["Run it".into(), "Not yet".into()],
            icon: Some("warn".into()),
            ..hytte_proto::Cmd::card()
        };
        m.card(&c, now);
        m.show_card(now);
        save(&mut r, "agent-card", &m, Scene::ExpChip);
        // Drag mode: the pill says how to place it.
        let mut m = model();
        m.placing = true;
        save(&mut r, "place", &m, Scene::Place);
    }
}

thread_local! {
    /// Every picture taken this run, in order, for the contact sheet.
    static SHOT: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// `index.html` beside the pictures: all of them on one page, named, for review.
fn contact_sheet(dir: &std::path::Path) {
    let cells: String = SHOT.with(|v| {
        v.borrow()
            .iter()
            .map(|n| {
                format!("<figure><img src=\"{n}.png\"><figcaption>{n}</figcaption></figure>\n")
            })
            .collect()
    });
    let page = format!(
        "<!doctype html><meta charset=utf-8><title>Hytte snapshots</title>\n\
         <style>body{{background:#1d2026;color:#cfd5de;font:13px system-ui;margin:24px}}\
         main{{display:grid;grid-template-columns:repeat(auto-fill,minmax(420px,1fr));gap:20px}}\
         figure{{margin:0}}img{{width:100%;border-radius:6px}}</style>\n<main>\n{cells}</main>\n"
    );
    std::fs::write(dir.join("index.html"), page).unwrap();
}

/// A model with the shipped glow strength (`Model::default` has none).
fn model() -> Model {
    Model {
        glow_gain: 1.2,
        body_alpha: 1.0,
        ai: crate::config::Ai {
            enabled: false,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Every row of the settings table writes a key that `config.toml` accepts, and the file
/// still parses afterwards (a typo in a key would silently write nothing useful).
#[test]
fn settings_rows_write_valid_config() {
    let cfg = Config::default();
    let mut keys = std::collections::HashSet::new();
    // One table for the loop and the count: another test sets script names meanwhile.
    let table = settings_table(&cfg);
    let rows: usize = table.iter().map(|s| s.rows.len()).sum();
    for sec in table {
        for row in sec.rows {
            let writes: Vec<(&str, Val)> = match row {
                Row::Switch(_, k, _) => vec![(k, Val::B(true)), (k, Val::B(false))],
                Row::Pick(_, k, opts, ..) | Row::PickCustom(_, k, opts, ..) => {
                    opts.into_iter().map(|(_, v)| (k, v)).collect()
                }
                Row::Opacity(_) => vec![("general.pill_opacity", Val::F(0.7))],
                Row::Glow(..) => vec![("general.glow_strength", Val::F(1.0))],
                Row::Hue(..) | Row::Vivid(..) => vec![],
                Row::Hotkey(_, k, ..) => vec![(k, Val::S("Win+Alt+J")), (k, Val::S(""))],
            };
            for (k, v) in writes {
                keys.insert(k);
                let text = crate::config::with_value("", k, v).expect(k);
                assert!(crate::config::parse(&text).is_some(), "{k} broke the file");
                let leaf = k.rsplit('.').next().unwrap();
                assert!(text.contains(leaf), "{k} wrote nothing: {text}");
            }
        }
    }
    // No key twice in the table (a row would fight another).
    assert_eq!(keys.len(), rows);
}

/// The reset of every row writes its default back as a valid file, and rows at their
/// defaults compare equal to themselves (so no reset is offered for them).
#[test]
fn resets_write_the_default() {
    let cfg = Config::default();
    for sec in settings_table(&cfg) {
        for row in sec.rows {
            let Some(Action::Set(k, v)) = row.set_action() else {
                continue;
            };
            assert_eq!(k, row.key());
            let text = crate::config::with_value("", k, v).expect(k);
            let back = crate::config::parse(&text).expect(k);
            // A script pane's row exists only while its name is registered (shared state other
            // tests set), so a missing row is not a failure.
            let Some(again) = settings_table(&back)
                .into_iter()
                .flat_map(|s| s.rows)
                .find(|r| r.key() == k)
            else {
                continue;
            };
            assert!((again.at() - row.at()).abs() < 0.004, "{k}");
        }
    }
}

/// The settings window, light and dark, at the top, scrolled, and with the pointer on a row.
#[test]
#[ignore]
fn settings_window_snapshots() {
    let dir = std::path::PathBuf::from(std::env::var("HYTTE_SNAP_DIR").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let (w, h, sc) = (1720, 1400, 2.0);
    let cfg = Config::default();
    type Shot = (&'static str, bool, f32, Option<(f32, f32)>);
    let packs = PackBrowser {
        installed: [("time-zones".into(), "1.0.0".into())]
            .into_iter()
            .collect(),
        confirm_remove: Some("time-zones".into()),
        ..Default::default()
    };
    let legacy_packs = PackBrowser {
        index: Some(std::sync::Arc::new(
            crate::registry::load_index(&crate::registry::Bundled).unwrap(),
        )),
        installed: [("legacy-clock".into(), String::new())]
            .into_iter()
            .collect(),
        confirm_remove: Some("legacy-clock".into()),
        ..Default::default()
    };
    let shots: [Shot; 8] = [
        ("settings-dark", false, 0.0, None),
        ("settings-dark-hover", false, 0.0, Some((420.0, 150.0))),
        ("settings-dark-scrolled", false, 640.0, None),
        ("settings-light", true, 0.0, Some((560.0, 118.0))),
        ("settings-narrow-light", true, 0.0, None),
        ("settings-dark-more", false, 0.0, None),
        ("settings-uninstall-pane-pack", false, 0.0, None),
        ("settings-install-and-archive-panes", true, 0.0, None),
    ];
    for (name, light, scroll, mouse) in shots {
        let narrow = name.contains("narrow");
        let uninstall = name.contains("uninstall");
        let archive = name.contains("archive");
        // A fresh renderer each: eased values must not carry over from the last shot.
        let mut r = Renderer::offscreen_sized(if narrow { 1120 } else { w }, h, sc).unwrap();
        if name.ends_with("-more") {
            // The "Show N more settings" rows unfolded on the first card.
            r.toggle_more("Look and feel");
        }
        let view = SettingsView {
            unsaved: false,
            mouse,
            pressed: false,
            light,
            accent: BLUE,
            scroll,
            scrolling: scroll > 0.0,
            dt: 0.016,
            open: 1.0,
            toast: None,
            query: if archive {
                "pane packs"
            } else if uninstall {
                "uninstall"
            } else {
                ""
            },
            packs: if archive {
                Some(&legacy_packs)
            } else {
                uninstall.then_some(&packs)
            },
            health: None,
            health_busy: false,
            capture: None,
        };
        let mut hits = vec![];
        // Twice: the first frame seeds the eased values, the second settles them.
        r.draw_settings_window(&cfg, &view, &mut hits);
        r.draw_settings_window(&cfg, &view, &mut hits);
        if uninstall {
            assert!(hits
                .iter()
                .any(|hit| hit.action == Action::UninstallPack("time-zones".into())));
            assert!(hits
                .iter()
                .any(|hit| hit.action == Action::CancelUninstallPack));
        }
        if archive {
            assert!(hits
                .iter()
                .any(|hit| hit.action == Action::UninstallPack("legacy-clock".into())));
            assert!(hits
                .iter()
                .any(|hit| hit.action == Action::InstallPack("battery".into())));
        }
        let (pw, ph) = r.px;
        let px = r.read_back();
        let img = image::RgbImage::from_fn(pw as u32, ph as u32, |x, y| {
            let i = ((y as i32 * pw + x as i32) * 4) as usize;
            image::Rgb([px[i + 2], px[i + 1], px[i]])
        });
        img.save(dir.join(format!("{name}.png"))).unwrap();
        SHOT.with(|v| v.borrow_mut().push(name.to_string()));
    }
    // A custom quiet-hours value in the file, and the note "Custom" shows.
    let mut custom = Config::default();
    custom.general.quiet_hours = "22:30-06:00".into();
    let mut r = Renderer::offscreen_sized(w, h, sc).unwrap();
    let view = SettingsView {
        unsaved: false,
        mouse: None,
        pressed: false,
        light: false,
        accent: BLUE,
        scroll: 330.0,
        scrolling: false,
        dt: 0.016,
        open: 1.0,
        toast: Some(("In config.toml, under [general], set quiet_hours to your times as \"HH:MM-HH:MM\" (24-hour clock, may wrap past midnight), for example \"22:30-06:00\". Save the file and it applies.", 1.0)),
        query: "",
            packs: None,
            health: None,
            health_busy: false,
        capture: None,
    };
    let mut hits = vec![];
    r.draw_settings_window(&custom, &view, &mut hits);
    r.draw_settings_window(&custom, &view, &mut hits);
    let (pw, ph) = r.px;
    let px = r.read_back();
    image::RgbImage::from_fn(pw as u32, ph as u32, |x, y| {
        let i = ((y as i32 * pw + x as i32) * 4) as usize;
        image::Rgb([px[i + 2], px[i + 1], px[i]])
    })
    .save(dir.join("settings-custom.png"))
    .unwrap();
    // A skin of your own colour: the Custom disc lit, its colour and vividness under it; and
    // the glow switched on.
    let mut own = Config::default();
    own.general.skin = "#e0559a".into();
    own.general.glow = true;
    let mut r = Renderer::offscreen_sized(w, h, sc).unwrap();
    let view = SettingsView {
        unsaved: false,
        scroll: 0.0,
        toast: None,
        ..view
    };
    r.draw_settings_window(&own, &view, &mut hits);
    r.draw_settings_window(&own, &view, &mut hits);
    let (pw, ph) = r.px;
    let px = r.read_back();
    image::RgbImage::from_fn(pw as u32, ph as u32, |x, y| {
        let i = ((y as i32 * pw + x as i32) * 4) as usize;
        image::Rgb([px[i + 2], px[i + 1], px[i]])
    })
    .save(dir.join("settings-own-skin.png"))
    .unwrap();
    // The hotkeys: one another app has, one set, one waiting for its keys, one off.
    let mut keys = Config::default();
    keys.general.hotkey = "Win+Alt+M".into();
    keys.general.note_hotkey = "Win+Alt+J".into();
    crate::config::HOTKEYS_TAKEN.store(1, std::sync::atomic::Ordering::Relaxed);
    let mut r = Renderer::offscreen_sized(w, h, sc).unwrap();
    let view = SettingsView {
        unsaved: false,
        query: "hotkey",
        packs: None,
        health: None,
        health_busy: false,
        capture: Some("general.monitor_hotkey"),
        ..view
    };
    r.draw_settings_window(&keys, &view, &mut hits);
    r.draw_settings_window(&keys, &view, &mut hits);
    crate::config::HOTKEYS_TAKEN.store(0, std::sync::atomic::Ordering::Relaxed);
    let (pw, ph) = r.px;
    let px = r.read_back();
    image::RgbImage::from_fn(pw as u32, ph as u32, |x, y| {
        let i = ((y as i32 * pw + x as i32) * 4) as usize;
        image::Rgb([px[i + 2], px[i + 1], px[i]])
    })
    .save(dir.join("settings-hotkeys.png"))
    .unwrap();
    SHOT.with(|v| v.borrow_mut().push("settings-custom".to_string()));
    // Searching, with a few values off their defaults (so resets show).
    let mut dirty = Config::default();
    dirty.general.hover_delay_ms = 500;
    dirty.general.pill_opacity = 0.7;
    dirty.general.theme = "auto".into();
    dirty.general.collapse_delay_ms = 450;
    let scenes = [
        ("settings-search", "hover", (690.0, 150.0), 0.016),
        (
            "settings-changed",
            "changed settings",
            (690.0, 150.0),
            0.016,
        ),
        (
            "settings-sounds",
            "notification sounds",
            (690.0, 150.0),
            0.016,
        ),
        ("settings-nomatch", "zzz", (690.0, 150.0), 0.016),
        // Resting on a label: its note appears after a moment.
        ("settings-tip", "", (330.0, 154.0), 1.0),
    ];
    for (name, query, mouse, dt) in scenes {
        let mut r = Renderer::offscreen_sized(w, h, sc).unwrap();
        let view = SettingsView {
            unsaved: false,
            mouse: Some(mouse),
            pressed: false,
            light: false,
            accent: BLUE,
            scroll: 0.0,
            scrolling: false,
            dt,
            open: 1.0,
            toast: None,
            query,
            packs: None,
            health: None,
            health_busy: false,
            capture: None,
        };
        let mut hits = vec![];
        r.draw_settings_window(&dirty, &view, &mut hits);
        r.draw_settings_window(&dirty, &view, &mut hits);
        let (pw, ph) = r.px;
        let px = r.read_back();
        image::RgbImage::from_fn(pw as u32, ph as u32, |x, y| {
            let i = ((y as i32 * pw + x as i32) * 4) as usize;
            image::Rgb([px[i + 2], px[i + 1], px[i]])
        })
        .save(dir.join(format!("{name}.png")))
        .unwrap();
        SHOT.with(|v| v.borrow_mut().push(name.to_string()));
    }
    contact_sheet(&dir);
}

#[test]
#[ignore]
fn snapshots() {
    let dir = std::path::PathBuf::from(std::env::var("HYTTE_SNAP_DIR").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let mut r = Renderer::offscreen(snap_scale()).unwrap();
    let now = Instant::now();
    let wall = crate::timer::now_ms();

    let mut m = model();
    m.now = Some(now);
    shoot(
        &mut r,
        &dir,
        "search-suggestions",
        &m,
        Scene::ExpSearch,
        false,
    );
    m.search_edit = crate::textedit::TextEdit::with_text("125 * 1.08", 96);
    shoot(
        &mut r,
        &dir,
        "search-calculator",
        &m,
        Scene::ExpSearch,
        false,
    );
    m.search_edit.clear();
    m.search_edit = crate::textedit::TextEdit::with_text("1 usd to inr", 96);
    m.currency_lookup
        .update(crate::render::search::currency_query(&m), now);
    let (request, _) = m
        .currency_lookup
        .start(now + std::time::Duration::from_secs(1))
        .unwrap();
    m.currency_lookup.finish(
        request,
        Ok(("92.39 INR".into(), "Frankfurter · 2026-12-22".into())),
    );
    shoot(&mut r, &dir, "search-currency", &m, Scene::ExpSearch, false);
    m.currency_lookup.finish(
        request,
        Err(crate::render::search::CurrencyError::Connection),
    );
    shoot(
        &mut r,
        &dir,
        "search-currency-offline",
        &m,
        Scene::ExpSearch,
        false,
    );
    m.search_edit.clear();
    m.currency_lookup.update(None, now);
    m.timer_min = 25;
    m.rounds = 4;
    m.timer_break = 5;
    m.timer_view = crate::ui_state::TimerView::Stopwatch;
    m.stopwatch.toggle(now - std::time::Duration::from_secs(12));
    m.stopwatch.lap(now - std::time::Duration::from_secs(4));
    shoot(&mut r, &dir, "stopwatch", &m, Scene::ExpTimer, false);
    shoot(&mut r, &dir, "stopwatch-light", &m, Scene::ExpTimer, true);
    m.timer_view = crate::ui_state::TimerView::Countdowns;
    shoot(&mut r, &dir, "countdown-setup", &m, Scene::ExpTimer, false);
    for id in 1..=6 {
        let mut timer =
            crate::timer::Timer::start(crate::timer::TimerKind::Plain, 4 + id as u32, wall);
        if id == 1 {
            timer.label = Some("Check the oven".into());
            timer.toggle_pause(wall);
        }
        m.countdowns.push(crate::timer::Countdown { id, timer });
    }
    shoot(&mut r, &dir, "countdowns", &m, Scene::ExpTimer, false);
    shoot(&mut r, &dir, "countdowns-light", &m, Scene::ExpTimer, true);
    m.countdowns.truncate(3);
    if let Some(entry) = m.countdowns.get_mut(1) {
        entry.timer.label = Some("Tea".into());
    }
    if let Some(entry) = m.countdowns.get_mut(2) {
        entry.timer.label = Some("Take a break".into());
    }
    shoot(&mut r, &dir, "countdown-demo", &m, Scene::ExpTimer, false);
    m.countdowns.clear();
    m.timer_view = crate::ui_state::TimerView::Focus;
    m.preset_edit = Some(crate::textedit::TextEdit::with_text("Deep work", 40));
    m.typing = Some(Field::Preset);
    shoot(&mut r, &dir, "timer-preset", &m, Scene::ExpTimer, false);
    m.preset_edit = None;
    m.typing = None;
    for light in [false, true] {
        let sfx = if light { "-light" } else { "" };
        shoot(
            &mut r,
            &dir,
            &format!("timer-setup{sfx}"),
            &m,
            Scene::ExpTimer,
            light,
        );
    }
    let mut t = crate::timer::Timer::start(crate::timer::TimerKind::Focus, 25, wall - 9 * 60_000);
    m.timer = Some(t.clone());
    m.focus_done = 1;
    shoot(&mut r, &dir, "timer-running", &m, Scene::ExpTimer, false);
    t.toggle_pause(wall);
    m.timer = Some(t);
    shoot(&mut r, &dir, "timer-paused", &m, Scene::ExpTimer, false);
    m.timer = None;
    m.timer_last = Some(crate::timer::Timer::start(
        crate::timer::TimerKind::Focus,
        25,
        wall - 25 * 60_000,
    ));
    for k in [
        crate::timer::TimerKind::Focus,
        crate::timer::TimerKind::Plain,
    ] {
        m.timer_done = Some((k, now));
        shoot(
            &mut r,
            &dir,
            &format!("timer-done-{k:?}"),
            &m,
            Scene::ExpTimerDone,
            false,
        );
    }
    m.timer_done = None;

    m.media = Some(MediaInfo {
        album: String::new(),
        title: "Midnight City".into(),
        artist: "M83".into(),
        playing: true,
        app: "Spotify.exe".into(),
        pos_ms: 95_000,
        dur_ms: 243_000,
    });
    m.media_stamp = Some(now);
    for light in [false, true] {
        let sfx = if light { "-light" } else { "" };
        shoot(
            &mut r,
            &dir,
            &format!("media{sfx}"),
            &m,
            Scene::ExpMedia,
            light,
        );
    }
    shoot(
        &mut r,
        &dir,
        "media-compact",
        &m,
        Scene::CompactMedia,
        false,
    );
    // The pointer on the timeline: it thickens and shows its knob (seekable).
    shoot_at(
        &mut r,
        &dir,
        "media-seek-hover",
        &m,
        Scene::ExpMedia,
        false,
        Some((240.0, 67.0)),
    );
    // A title too long for the pill fades out at its end.
    if let Some(i) = m.media.as_mut() {
        i.title = "Midnight City (Official Video, Remastered 2021 Extended Cut)".into();
    }
    shoot(&mut r, &dir, "media-long", &m, Scene::ExpMedia, false);
    m.media = None;

    m.power = Some(crate::power::Battery {
        pct: 64,
        plugged: false,
        watts: Some(-7.4),
        mode: Mode::Balanced,
        mins_left: Some(190),
        mins_to_full: None,
    });
    shoot(&mut r, &dir, "power", &m, Scene::ExpPower, false);
    shoot(&mut r, &dir, "power-light", &m, Scene::ExpPower, true);
    m.power.as_mut().unwrap().plugged = true;
    m.power.as_mut().unwrap().watts = Some(24.5);
    m.power.as_mut().unwrap().mins_left = None;
    shoot(&mut r, &dir, "power-charging", &m, Scene::ExpPower, false);
    m.speaker = Some((0.64, false));
    shoot(&mut r, &dir, "home", &m, Scene::ExpHome, false);
    let old_alpha = m.body_alpha;
    m.body_alpha = 0.4;
    m.home_tiles = ["timer", "hide", "mic"].map(String::from);
    shoot(&mut r, &dir, "home-glass", &m, Scene::ExpHome, false);
    m.home_tiles = ["hide"; 3].map(String::from);
    shoot(&mut r, &dir, "home-hidden", &m, Scene::ExpHome, false);
    m.home_tiles = Default::default();
    m.body_alpha = old_alpha;
    shoot(&mut r, &dir, "home-light", &m, Scene::ExpHome, true);
    m.mic_muted = true;
    m.speaker = Some((0.92, false));
    m.awake = crate::ui_state::Awake::Until(now + std::time::Duration::from_secs(52 * 60));
    m.timer = Some(crate::timer::Timer::start(
        crate::timer::TimerKind::Plain,
        10,
        wall,
    ));
    shoot(&mut r, &dir, "home-active", &m, Scene::ExpHome, false);
    m.timer = None;
    shoot(&mut r, &dir, "sentinel", &m, Scene::Sentinel, false);

    let mut m = model();
    m.now = Some(now);
    shoot(&mut r, &dir, "idle", &m, Scene::Idle, false);
    let task = |id: &str, label: &str, ev, progress, line: Option<&str>, err: Option<&str>| {
        crate::tasks::TaskUpdate::Upsert(crate::tasks::TaskState {
            task_id: id.into(),
            label: label.into(),
            progress,
            event: ev,
            duration_ms: Some(83_000),
            stderr_tail: err.map(Into::into),
            source: "run".into(),
            pid: None,
            delay_ms: 0,
            message: None,
            exit_code: None,
            line: line.map(Into::into),
            cwd: Some(r"C:\src\app".into()),
            agent: Default::default(),
            updated: now,
        })
    };
    let t0 = now - std::time::Duration::from_secs(90);
    m.apply_task(
        task(
            "a",
            "cargo build --release",
            TaskEvent::Progress,
            Some(62),
            Some("Compiling hytte v1.1.0"),
            None,
        ),
        t0,
    );
    shoot(&mut r, &dir, "task-compact", &m, Scene::CompactTask, false);
    m.apply_task(
        task(
            "b",
            "npm test",
            TaskEvent::Start,
            None,
            Some("PASS src/app.test.ts"),
            None,
        ),
        t0,
    );
    m.apply_task(
        task(
            "c",
            "pytest -q",
            TaskEvent::Failed,
            None,
            None,
            Some("E   AssertionError: 3 != 4\nFAILED tests/test_math.py::test_add"),
        ),
        t0,
    );
    m.now = Some(now);
    shoot(&mut r, &dir, "tasks", &m, Scene::ExpTasks, false);
    shoot(&mut r, &dir, "tasks-light", &m, Scene::ExpTasks, true);
    // Every pane at once, the pointer resting on a tab (its name shows above it).
    let all = &mut m;
    all.media = Some(MediaInfo {
        album: String::new(),
        title: "A very long song title that will never fit in the pill".into(),
        artist: "Someone".into(),
        playing: true,
        app: String::new(),
        pos_ms: 1_000,
        dur_ms: 200_000,
    });
    all.shelf = vec![crate::shelf::ShelfItem {
        id: 9,
        path: "a.txt".into(),
        name: "a.txt".into(),
        is_dir: false,
        owned: false,
        pinned: false,
        collection: None,
    }];
    all.timer = Some(crate::timer::Timer::start(
        crate::timer::TimerKind::Plain,
        10,
        wall,
    ));
    all.power = Some(crate::power::Battery {
        pct: 80,
        plugged: true,
        watts: None,
        mode: Mode::Balanced,
        mins_left: None,
        mins_to_full: None,
    });
    all.selected = Some(Panel::Media);
    let h = all.size(Scene::ExpMedia).1 as f32;
    shoot_at(
        &mut r,
        &dir,
        "tabs-hover",
        all,
        Scene::ExpMedia,
        false,
        Some((236.0, h - 14.0)),
    );
    // The optional pin, off and then on.
    all.pin_button = true;
    shoot(&mut r, &dir, "tabs-pin", all, Scene::ExpMedia, false);
    all.pinned = true;
    shoot(&mut r, &dir, "tabs-pinned", all, Scene::ExpMedia, false);
    all.pin_button = false;
    all.pinned = false;
    // One pane: a dev server started from a terminal task sits under it, linked.
    let mut m = model();
    m.now = Some(now);
    let mut dev = task(
        "d",
        "npm run dev",
        TaskEvent::Start,
        None,
        Some("ready in 412 ms"),
        None,
    );
    if let crate::tasks::TaskUpdate::Upsert(st) = &mut dev {
        st.pid = Some(700);
    }
    m.apply_task(dev, t0);
    m.ports = vec![
        PortInfo {
            port: 5173,
            pid: 4388,
            exe: "node.exe".into(),
        },
        PortInfo {
            port: 8000,
            pid: 9012,
            exe: "python.exe".into(),
        },
    ];
    m.port_parents = [(4388, vec![4300, 700, 12]), (9012, vec![1])]
        .into_iter()
        .collect();
    m.now = Some(now);
    shoot(&mut r, &dir, "dev", &m, Scene::ExpTasks, false);
    m.tasks.clear();
    shoot(&mut r, &dir, "dev-servers-only", &m, Scene::ExpTasks, false);
    m.ports.clear();
    m.shelf = [
        "report-final.pdf",
        "screenshot 2026-10-19.png",
        "notes.txt",
        "build",
    ]
    .iter()
    .enumerate()
    .map(|(i, n)| crate::shelf::ShelfItem {
        id: i as u64 + 1,
        path: n.into(),
        name: (*n).into(),
        is_dir: *n == "build",
        owned: false,
        pinned: false,
        collection: None,
    })
    .collect();
    shoot(&mut r, &dir, "shelf", &m, Scene::ExpShelf, false);
    m.shelf[0].pinned = true;
    m.shelf[0].collection = Some("Release assets".into());
    m.shelf[2].collection = Some("Release assets".into());
    m.choose_shelf_filter(crate::ui_state::ShelfFilter::Collection(
        "Release assets".into(),
    ));
    shoot(&mut r, &dir, "shelf-collection", &m, Scene::ExpShelf, false);
    m.shelf[0].pinned = false;
    m.shelf[0].collection = None;
    m.shelf[2].collection = None;
    m.choose_shelf_filter(crate::ui_state::ShelfFilter::All);
    m.shelf_sel = Some(2);
    shoot(&mut r, &dir, "shelf-selected", &m, Scene::ExpShelf, false);
    m.shelf[1].owned = true;
    m.screenshot_lifetime = std::time::Duration::from_secs(90);
    m.expiring_shots.insert(2, now);
    shoot(
        &mut r,
        &dir,
        "shelf-screenshot-expiry-dark",
        &m,
        Scene::ExpShelf,
        false,
    );
    shoot(
        &mut r,
        &dir,
        "shelf-screenshot-expiry-light",
        &m,
        Scene::ExpShelf,
        true,
    );
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/img/inbox.png");
    let preview = crate::convert::shelf_preview(&source).unwrap();
    m.shelf_preview = Some(crate::ui_state::ShelfPreview {
        id: 2,
        request: now,
        image: Some(Ok(std::sync::Arc::new(preview))),
        crop: None,
        turns: 0,
        exporting: false,
        view: Default::default(),
        redacting: false,
        redactions: Vec::new(),
    });
    shoot(
        &mut r,
        &dir,
        "shelf-preview-dark",
        &m,
        Scene::ExpShelf,
        false,
    );
    shoot(
        &mut r,
        &dir,
        "shelf-preview-light",
        &m,
        Scene::ExpShelf,
        true,
    );
    m.shelf_preview.as_mut().unwrap().crop = Some(crate::ui_state::ShelfCrop {
        selection: Some((0.12, 0.16, 0.75, 0.78)),
        ..Default::default()
    });
    shoot(&mut r, &dir, "shelf-crop-dark", &m, Scene::ExpShelf, false);
    shoot(&mut r, &dir, "shelf-crop-light", &m, Scene::ExpShelf, true);
    m.shelf_preview.as_mut().unwrap().view.zoom(1);
    shoot(&mut r, &dir, "shelf-zoom-dark", &m, Scene::ExpShelf, false);
    shoot(&mut r, &dir, "shelf-zoom-light", &m, Scene::ExpShelf, true);
    m.shelf_preview.as_mut().unwrap().view.zoom(0);
    {
        let preview = m.shelf_preview.as_mut().unwrap();
        preview.redacting = true;
        let (sw, sh) = preview.image.as_ref().unwrap().as_ref().unwrap().dimensions;
        preview.redactions.push(crate::convert::CropPixels {
            source: (sw, sh),
            left: sw / 6,
            top: sh / 6,
            right: sw / 3,
            bottom: sh / 3,
        });
        preview.crop.as_mut().unwrap().selection = Some((0.5, 0.45, 0.85, 0.65));
    }
    shoot(
        &mut r,
        &dir,
        "shelf-redact-dark",
        &m,
        Scene::ExpShelf,
        false,
    );
    shoot(
        &mut r,
        &dir,
        "shelf-redact-light",
        &m,
        Scene::ExpShelf,
        true,
    );
    m.shelf_preview.as_mut().unwrap().redacting = false;
    m.shelf_preview.as_mut().unwrap().redactions.clear();
    m.shelf_preview.as_mut().unwrap().crop = None;
    m.shelf_preview.as_mut().unwrap().rotate_clockwise();
    shoot(
        &mut r,
        &dir,
        "shelf-rotate-dark",
        &m,
        Scene::ExpShelf,
        false,
    );
    shoot(
        &mut r,
        &dir,
        "shelf-rotate-light",
        &m,
        Scene::ExpShelf,
        true,
    );
    m.shelf_preview.as_mut().unwrap().turns = 0;
    m.shelf_preview.as_mut().unwrap().image = Some(Err("fixture".into()));
    shoot(
        &mut r,
        &dir,
        "shelf-preview-error",
        &m,
        Scene::ExpShelf,
        false,
    );
    m.shelf_preview = None;
    m.expiring_shots.clear();
    // More than fit: scrolled two along, chevrons on both sides.
    let more = m.shelf.len() as u64;
    m.shelf.extend((0..4).map(|i| crate::shelf::ShelfItem {
        id: more + i + 1,
        path: format!("extra-{i}.txt").into(),
        name: format!("extra-{i}.txt"),
        is_dir: false,
        owned: false,
        pinned: false,
        collection: None,
    }));
    m.shelf_sel = None;
    m.shelf_off = 2;
    shoot(&mut r, &dir, "shelf-scrolled", &m, Scene::ExpShelf, false);
    m.shelf_off = 0;
    let mut m = model();
    m.now = Some(now);
    let mut c = crate::ui_state::Chip::new("Saved invoice.pdf to Downloads", now);
    c.open = Some("C:\\x".into());
    m.chip = Some(c);
    shoot(&mut r, &dir, "chip", &m, Scene::ExpChip, false);
    m.chip = None;
    m.drop_over = true;
    shoot(&mut r, &dir, "drop", &m, Scene::ExpDrop, false);
    m.placing = true;
    shoot(&mut r, &dir, "place-drag", &m, Scene::Place, false);
    m.placing = false;
    m.drop_over = false;
    m.power = Some(crate::power::Battery {
        pct: 41,
        plugged: true,
        watts: Some(31.0),
        mode: Mode::Balanced,
        mins_left: None,
        mins_to_full: None,
    });
    m.charge_in = true;
    shoot(&mut r, &dir, "charge", &m, Scene::ExpCharge, false);
    contact_sheet(&dir);
}

/// Notes and To-do: empty, full, editing, long text, undo, both themes. A mock "now" keeps the
/// ring and time-left text stable.
#[test]
#[ignore]
fn jot_snapshots() {
    use crate::jot::Kind;
    use crate::ui_state::Field;
    let dir = std::path::PathBuf::from(std::env::var("HYTTE_SNAP_DIR").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let mut r = Renderer::offscreen(snap_scale()).unwrap();
    let wall = crate::timer::now_ms();
    let mut m = model();
    m.now = Some(Instant::now());
    m.init_jot(&std::path::PathBuf::from("Z:\\none\\jot.json"));
    m.panes = Config::default().panes;
    for light in [false, true] {
        let sfx = if light { "-light" } else { "" };
        let mut m2 = model();
        m2.now = m.now;
        m2.init_jot(&std::path::PathBuf::from("Z:\\none\\jot.json"));
        m2.panes = Config::default().panes;
        shoot(
            &mut r,
            &dir,
            &format!("notes-empty{sfx}"),
            &m2,
            Scene::ExpNotes,
            light,
        );
        shoot(
            &mut r,
            &dir,
            &format!("todo-empty{sfx}"),
            &m2,
            Scene::ExpTodo,
            light,
        );
        m2.jot.add(
            Kind::Note,
            "Wi-Fi code at the studio: 4471",
            false,
            wall - 7 * 3_600_000,
        );
        m2.jot.add(
            Kind::Note,
            "Call the dentist back after two",
            false,
            wall - 18 * 3_600_000,
        );
        m2.jot.add(
            Kind::Note,
            "Passport renewal needs two photos and the old passport",
            true,
            wall,
        );
        m2.jot.add(
            Kind::Note,
            "A much longer note that cannot possibly fit on one line of the pill and so gets trimmed",
            true,
            wall - 1000,
        );
        shoot(
            &mut r,
            &dir,
            &format!("notes-full{sfx}"),
            &m2,
            Scene::ExpNotes,
            light,
        );
        m2.note_edit.set("Ask Mina about the invoice");
        m2.typing = Some(Field::Note);
        shoot(
            &mut r,
            &dir,
            &format!("notes-typing{sfx}"),
            &m2,
            Scene::ExpNotes,
            light,
        );
        m2.note_edit.set("A very long draft that runs well past the end of the field so that it scrolls sideways");
        shoot(
            &mut r,
            &dir,
            &format!("notes-scrolled{sfx}"),
            &m2,
            Scene::ExpNotes,
            light,
        );
        m2.note_edit.clear();
        m2.typing = None;
        m2.note_keep = true;
        let at = Some((130.0, 72.0));
        shoot_at(
            &mut r,
            &dir,
            &format!("notes-hover{sfx}"),
            &m2,
            Scene::ExpNotes,
            light,
            at,
        );
        let id = m2.jot.notes()[0].id;
        m2.delete_jot(id, Instant::now());
        shoot(
            &mut r,
            &dir,
            &format!("notes-undo{sfx}"),
            &m2,
            Scene::ExpNotes,
            light,
        );
        for t in [
            "Send the April invoice",
            "Book the car service",
            "Reply to the landlord",
            "Renew the domain",
        ] {
            m2.jot.add(Kind::Todo, t, false, wall);
        }
        let done = m2.jot.todos()[2].id;
        m2.jot.toggle(done, wall);
        shoot(
            &mut r,
            &dir,
            &format!("todo-full{sfx}"),
            &m2,
            Scene::ExpTodo,
            light,
        );
        for t in ["Water the plants", "Pay the council tax"] {
            m2.jot.add(Kind::Todo, t, false, wall);
        }
        shoot(
            &mut r,
            &dir,
            &format!("todo-six{sfx}"),
            &m2,
            Scene::ExpTodo,
            light,
        );
    }
    contact_sheet(&dir);
}

/// Weather: the place chooser in each state, then every sky, loading, offline and stale.
#[test]
#[ignore]
fn weather_snapshots() {
    use crate::ui_state::Field;
    use crate::weather::{Forecast, Hour, Place};
    let dir = std::path::PathBuf::from(std::env::var("HYTTE_SNAP_DIR").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let mut r = Renderer::offscreen(snap_scale()).unwrap();
    let wall = crate::timer::now_ms();
    let place = |n: &str, reg: &str| Place {
        name: n.into(),
        region: reg.into(),
        lat: 0.0,
        lon: 0.0,
    };
    let bergen = place("Bergen", "Vestland, Norway");
    let fc = |code: u8, day: bool, codes: [u8; 5], age_min: u64| Forecast {
        place: bergen.clone(),
        fetched_ms: wall - age_min * 60_000,
        now: Hour {
            hour: 14,
            temp: 11.4,
            code,
            day,
        },
        hi: 14.2,
        lo: 7.6,
        next: (0..5)
            .map(|i| Hour {
                hour: 15 + i as u8,
                temp: 12.0 + (i as f32) * 0.4 - if i > 3 { 2.5 } else { 0.0 },
                code: codes[i],
                day: i < 3,
            })
            .collect(),
    };
    for light in [false, true] {
        let sfx = if light { "-light" } else { "" };
        let mut m = model();
        m.now = Some(Instant::now());
        m.init_jot(&std::path::PathBuf::from("Z:\\none\\jot.json"));
        let s = |r: &mut Renderer, n: &str, m: &Model| {
            shoot(r, &dir, &format!("{n}{sfx}"), m, Scene::ExpWeather, light)
        };
        // Place chooser: nothing typed, typing, matches, no match, searching, offline.
        s(&mut r, "weather-ask", &m);
        m.typing = Some(Field::Place);
        m.place_edit.set("b");
        s(&mut r, "weather-ask-short", &m);
        m.place_edit.set("ber");
        m.places = vec![
            place("Berlin", "State of Berlin, Germany"),
            place("Bergen", "Vestland, Norway"),
            place("Bern", "Switzerland"),
            place("Bergamo", "Lombardy, Italy"),
        ];
        m.places_for = "ber".into();
        m.place_sel = 1;
        s(&mut r, "weather-ask-matches", &m);
        m.places.clear();
        m.place_edit.set("zzzz");
        m.places_for = "zzzz".into();
        s(&mut r, "weather-ask-none", &m);
        m.places_busy = true;
        s(&mut r, "weather-ask-searching", &m);
        m.places_busy = false;
        m.places_err = true;
        s(&mut r, "weather-ask-offline", &m);
        // Nothing found for two seconds: the wider search is offered, then answers.
        m.places_err = false;
        m.place_edit.set("sri city");
        m.places_for = "sri city".into();
        m.wide_offer = true;
        s(&mut r, "weather-ask-wide-offer", &m);
        m.wide_offer = false;
        m.wide_busy = true;
        s(&mut r, "weather-ask-wide-busy", &m);
        m.wide_busy = false;
        m.places = vec![place("Sri City", "Andhra Pradesh, India")];
        m.places_wide = true;
        s(&mut r, "weather-ask-wide-found", &m);
        m.places.clear();
        m.places_wide = false;
        m.wide_for = "sri city".into();
        s(&mut r, "weather-ask-wide-none", &m);
        m.wide_for.clear();
        // A place is chosen.
        let mut m = model();
        m.now = Some(Instant::now());
        m.weather_place = Some(bergen.clone());
        s(&mut r, "weather-loading", &m);
        m.weather_err = true;
        s(&mut r, "weather-failed", &m);
        m.weather_err = false;
        for (name, code, day, codes) in [
            ("rain", 61u8, true, [61, 3, 3, 2, 1]),
            ("sunny", 0, true, [0, 0, 1, 2, 1]),
            ("night", 0, false, [0, 0, 1, 2, 3]),
            ("partly-night", 2, false, [2, 2, 3, 3, 0]),
            ("cloud", 3, true, [3, 3, 45, 3, 3]),
            ("snow", 73, true, [73, 71, 3, 3, 0]),
            ("thunder", 95, true, [95, 80, 61, 3, 2]),
            ("fog", 45, true, [45, 45, 3, 2, 0]),
        ] {
            m.forecast = Some(fc(code, day, codes, 5));
            s(&mut r, &format!("weather-{name}"), &m);
        }
        m.forecast = Some(fc(61, true, [61, 3, 3, 2, 1], 95));
        s(&mut r, "weather-stale", &m);
        m.weather_err = true;
        s(&mut r, "weather-stale-offline", &m);
        m.weather_err = false;
        m.imperial = true;
        m.forecast = Some(fc(61, true, [61, 3, 3, 2, 1], 5));
        s(&mut r, "weather-fahrenheit", &m);
        // Changing the place keeps the old one to fall back on.
        m.choosing = true;
        s(&mut r, "weather-change", &m);
    }
    contact_sheet(&dir);
}

/// Focus and breaks: the three nudges, the finished-focus card with its summary, and the quiet
/// hairline on a bare pill (and the plain timer's fuse beside it for comparison).
#[test]
#[ignore]
fn focus_snapshots() {
    use crate::breaks::Kind;
    use crate::timer::{Timer, TimerKind};
    use crate::ui_state::Nudge;
    let dir = std::path::PathBuf::from(std::env::var("HYTTE_SNAP_DIR").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let mut r = Renderer::offscreen(snap_scale()).unwrap();
    let wall = crate::timer::now_ms();
    let now = Instant::now();
    for light in [false, true] {
        let sfx = if light { "-light" } else { "" };
        let mut m = model();
        m.now = Some(now);
        for (name, kind, ago) in [
            ("nudge-eyes", Kind::Eyes, 6),
            ("nudge-eyes-late", Kind::Eyes, 17),
            ("nudge-water", Kind::Water, 1),
            ("nudge-stretch", Kind::Stretch, 1),
        ] {
            m.nudge = Some(Nudge {
                kind,
                since: now - std::time::Duration::from_secs(ago),
            });
            shoot(
                &mut r,
                &dir,
                &format!("{name}{sfx}"),
                &m,
                Scene::ExpNudge,
                light,
            );
        }
        m.nudge = None;
        // Focus finished, with and without what was held back.
        let mut t = Timer::start(TimerKind::Focus, 25, wall - 25 * 60_000);
        t.ends_ms = wall - 9 * 60_000;
        m.timer_last = Some(t);
        m.timer_done = Some((TimerKind::Focus, now));
        m.timer_break = 5;
        shoot(
            &mut r,
            &dir,
            &format!("focus-done{sfx}"),
            &m,
            Scene::ExpTimerDone,
            light,
        );
        m.focus_summary = Some("While you focused: 2 downloads, 1 task failed".into());
        shoot(
            &mut r,
            &dir,
            &format!("focus-done-summary{sfx}"),
            &m,
            Scene::ExpTimerDone,
            light,
        );
        m.timer_done = None;
        m.focus_summary = None;
        // The line on a bare pill: a focus session (quiet) and a plain timer (the fuse).
        m.timer = Some(Timer::start(TimerKind::Focus, 25, wall - 10 * 60_000));
        shoot(
            &mut r,
            &dir,
            &format!("line-focus{sfx}"),
            &m,
            Scene::Idle,
            light,
        );
        m.timer = Some(Timer::start(TimerKind::Focus, 25, wall - 24 * 60_000));
        shoot(
            &mut r,
            &dir,
            &format!("line-focus-last-minute{sfx}"),
            &m,
            Scene::Idle,
            light,
        );
        m.timer = Some(Timer::start(TimerKind::Plain, 25, wall - 10 * 60_000));
        shoot(
            &mut r,
            &dir,
            &format!("line-plain{sfx}"),
            &m,
            Scene::Idle,
            light,
        );
    }
    contact_sheet(&dir);
}

/// The Media pane with the sleep timer and the lyrics page in every state. The song and its
/// lines are invented.
#[test]
#[ignore]
fn media_snapshots() {
    use crate::lyrics::{Line, Lyrics};
    use crate::sleep::{Kind, Sleep};
    use crate::ui_state::LyricState;
    let dir = std::path::PathBuf::from(std::env::var("HYTTE_SNAP_DIR").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let mut r = Renderer::offscreen(snap_scale()).unwrap();
    let now = Instant::now();
    let synced = Lyrics::Synced(
        [
            (0u64, "We left the boats to find their way"),
            (6_000, "The harbour lights are coming on"),
            (
                12_000,
                "And nobody is counting the hours we have been gone, nobody is counting at all",
            ),
            (20_000, ""),
        ]
        .into_iter()
        .map(|(at_ms, t)| Line {
            at_ms,
            text: t.into(),
        })
        .collect(),
    );
    for light in [false, true] {
        let sfx = if light { "-light" } else { "" };
        let mut m = model();
        m.now = Some(now);
        m.media_stamp = Some(now);
        m.media = Some(MediaInfo {
            album: "Harbour".into(),
            title: "Low Tide".into(),
            artist: "The Lamplighters".into(),
            playing: true,
            app: "Spotify.exe".into(),
            pos_ms: 6_900,
            dur_ms: 214_000,
        });
        let s = |r: &mut Renderer, n: &str, m: &Model| {
            shoot(r, &dir, &format!("{n}{sfx}"), m, Scene::ExpMedia, light)
        };
        s(&mut r, "media", &m);
        m.sleep = Some(Sleep::new(
            Kind::Minutes(28),
            m.media.as_ref(),
            m.media_stamp,
            now,
        ));
        s(&mut r, "media-sleep-on", &m);
        m.sleep_open = true;
        s(&mut r, "media-sleep-menu-set", &m);
        m.sleep = None;
        s(&mut r, "media-sleep-menu", &m);
        m.sleep_open = false;
        m.sleep = Some(Sleep::new(
            Kind::EndOfTrack,
            m.media.as_ref(),
            m.media_stamp,
            now,
        ));
        s(&mut r, "media-sleep-end", &m);
        m.sleep = None;
        m.lyrics_open = true;
        s(&mut r, "lyrics-off", &m);
        m.lyrics_on = true;
        s(&mut r, "lyrics-idle", &m);
        m.lyric_state = LyricState::Loading;
        s(&mut r, "lyrics-loading", &m);
        m.lyric_state = LyricState::Failed;
        s(&mut r, "lyrics-failed", &m);
        m.lyric_state = LyricState::Ready(Lyrics::NotFound);
        s(&mut r, "lyrics-none", &m);
        m.lyric_state = LyricState::Ready(Lyrics::Instrumental);
        s(&mut r, "lyrics-instrumental", &m);
        m.lyric_state = LyricState::Ready(synced.clone());
        s(&mut r, "lyrics-synced", &m);
        m.media.as_mut().unwrap().pos_ms = 13_000;
        s(&mut r, "lyrics-long-line", &m);
        m.media.as_mut().unwrap().pos_ms = 21_000;
        s(&mut r, "lyrics-pause", &m);
        // Gliding to the next line (a quarter second after it starts), and "Live" unticked.
        m.media.as_mut().unwrap().pos_ms = 6_250;
        s(&mut r, "lyrics-slide", &m);
        m.lyrics_still = true;
        s(&mut r, "lyrics-not-live", &m);
        m.lyrics_still = false;
        m.media.as_mut().unwrap().pos_ms = 1_000;
        m.lyric_state = LyricState::Ready(Lyrics::Plain(
            [
                "First made-up line",
                "Second made-up line",
                "Third made-up line",
                "Fourth",
            ]
            .map(String::from)
            .to_vec(),
        ));
        s(&mut r, "lyrics-plain", &m);
        m.sleep = Some(Sleep::new(
            Kind::Minutes(15),
            m.media.as_ref(),
            m.media_stamp,
            now,
        ));
        s(&mut r, "lyrics-sleep-on", &m);
    }
    contact_sheet(&dir);
}

/// Every skin on Home, Media, Notes and a bare pill, dark and light.
#[test]
#[ignore]
fn skin_snapshots() {
    use crate::jot::Kind;
    use crate::skin::Skin;
    let dir = std::path::PathBuf::from(std::env::var("HYTTE_SNAP_DIR").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let mut r = Renderer::offscreen(snap_scale()).unwrap();
    let wall = crate::timer::now_ms();
    for light in [false, true] {
        for skin in Skin::ALL {
            let mut m = model();
            m.now = Some(Instant::now());
            m.skin = skin;
            m.media_stamp = m.now;
            m.media = Some(MediaInfo {
                album: String::new(),
                title: "Low Tide".into(),
                artist: "The Lamplighters".into(),
                playing: true,
                app: "x".into(),
                pos_ms: 70_000,
                dur_ms: 214_000,
            });
            m.init_jot(&std::path::PathBuf::from("Z:\\none\\jot.json"));
            m.jot.add(
                Kind::Note,
                "Wi-Fi code at the studio: 4471",
                false,
                wall - 7 * 3_600_000,
            );
            m.jot
                .add(Kind::Note, "Passport renewal needs two photos", true, wall);
            let n = format!("{}{}", skin.name(), if light { "-light" } else { "" });
            shoot(
                &mut r,
                &dir,
                &format!("skin-home-{n}"),
                &m,
                Scene::ExpHome,
                light,
            );
            shoot(
                &mut r,
                &dir,
                &format!("skin-media-{n}"),
                &m,
                Scene::ExpMedia,
                light,
            );
            shoot(
                &mut r,
                &dir,
                &format!("skin-notes-{n}"),
                &m,
                Scene::ExpNotes,
                light,
            );
            m.timer = Some(crate::timer::Timer::start(
                crate::timer::TimerKind::Focus,
                25,
                wall - 10 * 60_000,
            ));
            m.media = None;
            shoot(
                &mut r,
                &dir,
                &format!("skin-idle-{n}"),
                &m,
                Scene::Idle,
                light,
            );
        }
    }
    contact_sheet(&dir);
}

#[test]
#[ignore]
fn workflow_snapshots() {
    let dir = std::path::PathBuf::from(std::env::var("HYTTE_SNAP_DIR").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let mut r = Renderer::offscreen(snap_scale()).unwrap();
    let now = Instant::now();
    let mut m = model();
    m.now = Some(now);
    m.flows = crate::config::Flow::choices(&Config::default());
    m.profile = "personal".to_owned();
    for query in ["tools", "profile", "flow"] {
        m.selected = Some(Panel::Search);
        m.search_edit = crate::textedit::TextEdit::new(96);
        m.search_edit.insert(query);
        shoot(
            &mut r,
            &dir,
            &format!("workflow-{query}"),
            &m,
            Scene::ExpSearch,
            false,
        );
    }
    m.search_edit = crate::textedit::TextEdit::new(96);
    m.selected = Some(Panel::Home);
    m.speaker = Some((0.64, false));
    m.brightness = Some(46);
    shoot(
        &mut r,
        &dir,
        "workflow-home-empty-shortcuts",
        &m,
        Scene::ExpHome,
        false,
    );
    m.selected = Some(Panel::Projects);
    shoot(
        &mut r,
        &dir,
        "workflow-projects-empty",
        &m,
        Scene::ExpProjects,
        false,
    );
    let project = r"C:\work\Example workspace";
    m.project_store.create_project(project);
    m.project_selected = Some(project.into());
    assert_eq!(m.panel(), Panel::Projects);
    assert!(!m.panels().contains(&Panel::Projects));
    shoot(
        &mut r,
        &dir,
        "workflow-project-detail",
        &m,
        Scene::ExpProjects,
        false,
    );
    m.project_selected = None;
    m.selected = Some(Panel::Home);
    m.download_outcome(
        "screenshots.zip",
        std::path::Path::new("screenshots.zip"),
        now,
    );
    m.project_store.toggle_project(r"C:\work\Hytte");
    for light in [false, true] {
        let variant = if light { "light" } else { "dark" };
        m.selected = Some(Panel::Home);
        m.speaker = Some((0.64, false));
        m.brightness = Some(46);
        shoot(
            &mut r,
            &dir,
            &format!("workflow-home-audio-{variant}"),
            &m,
            Scene::ExpHome,
            light,
        );
        m.apps_open = true;
        m.keyboard = true;
        m.speaker = Some((0.64, true));
        m.apps = ["Firefox", "Spotify", "Windows Terminal", "System sounds"]
            .into_iter()
            .map(|name| crate::mic::AppVol {
                exe: name.into(),
                name: name.into(),
                vol: 0.64,
                muted: false,
                active: true,
            })
            .collect();
        shoot(
            &mut r,
            &dir,
            &format!("workflow-home-mixer-{variant}"),
            &m,
            Scene::ExpHome,
            light,
        );
        m.apps.clear();
        m.apps_open = false;
        m.keyboard = false;
        m.speaker = None;
        m.brightness = None;
        for (name, panel, scene) in [
            ("home", Panel::Home, Scene::ExpHome),
            ("inbox", Panel::Inbox, Scene::ExpInbox),
            ("search", Panel::Search, Scene::ExpSearch),
            ("projects", Panel::Projects, Scene::ExpProjects),
            ("drop", Panel::Home, Scene::ExpDrop),
        ] {
            m.selected = Some(panel);
            m.drop_kind = crate::drop::DropKind::Image;
            shoot(
                &mut r,
                &dir,
                &format!("workflow-{name}-{variant}"),
                &m,
                scene,
                light,
            );
        }
        m.selected = Some(Panel::Inbox);
        m.inbox.focus_only = true;
        m.inbox.last_focus = Some((now, now));
        m.inbox.filter = crate::ui_state::InboxFilter::Downloads;
        shoot(
            &mut r,
            &dir,
            &format!("workflow-inbox-focus-{variant}"),
            &m,
            Scene::ExpInbox,
            light,
        );
        m.inbox.focus_only = false;
        m.inbox.filter = crate::ui_state::InboxFilter::All;
        m.selected = Some(Panel::Search);
        m.typing = Some(crate::ui_state::Field::Search);
        for (name, query) in [
            ("filtered", "projects: htyte"),
            ("no-matches", "notes: zzzzzz"),
        ] {
            m.search_edit = crate::textedit::TextEdit::with_text(query, 96);
            shoot(
                &mut r,
                &dir,
                &format!("workflow-search-{name}-{variant}"),
                &m,
                Scene::ExpSearch,
                light,
            );
        }
        m.typing = None;
        m.search_edit = crate::textedit::TextEdit::new(96);
    }
}

/// Live cards (`hytte card`): plain, progress, done, buttons, error, long text.
#[test]
#[ignore]
fn card_snapshots() {
    use hytte_proto::Cmd;
    let dir = std::path::PathBuf::from(std::env::var("HYTTE_SNAP_DIR").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let mut r = Renderer::offscreen(snap_scale()).unwrap();
    let now = Instant::now();
    let s = |v: &str| Some(v.to_string());
    let cases: Vec<(&str, Cmd)> = vec![
        ("card-plain", Cmd { title: s("Backup finished"), ..Cmd::card() }),
        (
            "card-progress",
            Cmd {
                title: s("Deploy"),
                text: s("Uploading assets…"),
                progress: Some(40),
                ..Cmd::card()
            },
        ),
        (
            "card-done",
            Cmd {
                title: s("Deploy"),
                text: s("Live at hytte.app"),
                progress: Some(40),
                done: true,
                open: s("https://example.com"),
                ..Cmd::card()
            },
        ),
        (
            "card-buttons",
            Cmd {
                title: s("Restart the dev server?"),
                text: s("package.json changed"),
                buttons: vec!["Restart".into(), "Later".into()],
                ..Cmd::card()
            },
        ),
        (
            "card-error",
            Cmd {
                title: s("CI failed"),
                text: s("3 tests failed on main"),
                icon: s("error"),
                open: s("https://example.com"),
                ..Cmd::card()
            },
        ),
        (
            "card-long",
            Cmd {
                title: s("Nightly report"),
                text: s("All 1,204 checks passed, the bundle grew by 3 KB and the slowest page now loads in 1.4 s on a cold cache"),
                progress: Some(75),
                ..Cmd::card()
            },
        ),
    ];
    for light in [false, true] {
        let sfx = if light { "-light" } else { "" };
        for (name, c) in &cases {
            let mut m = model();
            m.card(c, now);
            m.show_card(now);
            shoot(
                &mut r,
                &dir,
                &format!("{name}{sfx}"),
                &m,
                Scene::ExpChip,
                light,
            );
        }
    }
    contact_sheet(&dir);
}

/// Script panes: output with the tab strip, a failure, push-only and running empties, a long
/// output, and the settings window's rows for them.
#[test]
#[ignore]
fn script_snapshots() {
    use crate::config::ScriptPane;
    use crate::scriptpane::Run;
    let dir = std::path::PathBuf::from(std::env::var("HYTTE_SNAP_DIR").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let mut r = Renderer::offscreen(snap_scale()).unwrap();
    let now = Instant::now();
    let panes = [
        ScriptPane {
            name: "Server".into(),
            command: "curl -s localhost:3000/health".into(),
            every: 300,
            ..Default::default()
        },
        ScriptPane {
            name: "Deploys".into(),
            command: String::new(),
            every: 300,
            ..Default::default()
        },
    ];
    let fresh = || {
        let mut m = model();
        m.panes = Config::default().panes;
        m.apply_scripts(&panes);
        m
    };
    let ok = Run {
        text: "\x1b[32m● up\x1b[0m  ·  v2.0.0\n3 users online\np95 142 ms".into(),
        code: Some(0),
        ..Default::default()
    };
    for light in [false, true] {
        let sfx = if light { "-light" } else { "" };
        let mut m = fresh();
        m.script_done(
            "Server",
            ok.clone(),
            now - std::time::Duration::from_secs(190),
        );
        m.selected = Some(Panel::Script(0));
        shoot(
            &mut r,
            &dir,
            &format!("script-output{sfx}"),
            &m,
            Scene::ExpScript(0),
            light,
        );
        m.script_done(
            "Server",
            Run {
                text: "curl: (7) Failed to connect to localhost port 3000".into(),
                code: Some(7),
                ..Default::default()
            },
            now,
        );
        shoot(
            &mut r,
            &dir,
            &format!("script-failed{sfx}"),
            &m,
            Scene::ExpScript(0),
            light,
        );
        let mut m = fresh();
        m.selected = Some(Panel::Script(1));
        shoot(
            &mut r,
            &dir,
            &format!("script-push-empty{sfx}"),
            &m,
            Scene::ExpScript(1),
            light,
        );
        m.script_text(
            "Deploys",
            "web  v2.0.0  live\napi  v1.9.3  rolling 60%",
            None,
            now,
        );
        shoot(
            &mut r,
            &dir,
            &format!("script-pushed{sfx}"),
            &m,
            Scene::ExpScript(1),
            light,
        );
        let mut m = fresh();
        m.scripts[0].busy = true;
        m.selected = Some(Panel::Script(0));
        shoot(
            &mut r,
            &dir,
            &format!("script-running{sfx}"),
            &m,
            Scene::ExpScript(0),
            light,
        );
        let long: String = (1..=12)
            .map(|i| {
                format!(
                    "job {i:02}  passed in {} s, a long line that runs past the edge\n",
                    i * 3
                )
            })
            .collect();
        m.script_done(
            "Server",
            Run {
                text: long,
                code: Some(0),
                ..Default::default()
            },
            now,
        );
        shoot(
            &mut r,
            &dir,
            &format!("script-long{sfx}"),
            &m,
            Scene::ExpScript(0),
            light,
        );
    }
    // The settings window's rows for the two panes (search narrows the list to them).
    let mut cfg = Config::default();
    cfg.script_pane = panes.to_vec();
    cfg.panes.set_script(1, false);
    let mut r = Renderer::offscreen_sized(1720, 900, 2.0).unwrap();
    let view = SettingsView {
        unsaved: false,
        mouse: None,
        pressed: false,
        light: false,
        accent: BLUE,
        scroll: 0.0,
        scrolling: false,
        dt: 0.016,
        open: 1.0,
        toast: None,
        query: "script",
        packs: None,
        health: None,
        health_busy: false,
        capture: None,
    };
    let mut hits = vec![];
    r.draw_settings_window(&cfg, &view, &mut hits);
    r.draw_settings_window(&cfg, &view, &mut hits);
    let (pw, ph) = r.px;
    let px = r.read_back();
    image::RgbImage::from_fn(pw as u32, ph as u32, |x, y| {
        let i = ((y as i32 * pw + x as i32) * 4) as usize;
        image::Rgb([px[i + 2], px[i + 1], px[i]])
    })
    .save(dir.join("script-settings.png"))
    .unwrap();
    SHOT.with(|v| v.borrow_mut().push("script-settings".to_string()));
    contact_sheet(&dir);
}

/// The accent skin under several Windows accents, the skin discs, and the key hints.
#[test]
#[ignore]
fn accent_and_hint_snapshots() {
    use crate::skin::{set_accent, Skin};
    use crate::ui_state::Field;
    let dir = std::path::PathBuf::from(std::env::var("HYTTE_SNAP_DIR").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let mut r = Renderer::offscreen(snap_scale()).unwrap();
    let base = || {
        let mut m = model();
        m.now = Some(Instant::now());
        m.panes = Config::default().panes;
        m.init_jot(&std::path::PathBuf::from(r"Z:\none\jot.json"));
        m
    };
    let accents = [
        ("blue", [0.0, 0.47, 0.84]),
        ("yellow", [1.0, 0.73, 0.0]),
        ("red", [0.91, 0.07, 0.14]),
        ("green", [0.06, 0.49, 0.06]),
        ("purple", [0.53, 0.09, 0.6]),
    ];
    for (name, a) in accents {
        set_accent(Some(a));
        for light in [false, true] {
            let sfx = if light { "-light" } else { "" };
            let mut m = base();
            m.skin = Skin::Accent;
            shoot(
                &mut r,
                &dir,
                &format!("accent-{name}-home{sfx}"),
                &m,
                Scene::ExpHome,
                light,
            );
            shoot(
                &mut r,
                &dir,
                &format!("accent-{name}-idle{sfx}"),
                &m,
                Scene::Idle,
                light,
            );
        }
    }
    set_accent(None);
    // Key hints: keyboard mode on Home, on Notes while typing, and over a card.
    for light in [false, true] {
        let sfx = if light { "-light" } else { "" };
        let mut m = base();
        m.keyboard = true;
        shoot(
            &mut r,
            &dir,
            &format!("hint-home{sfx}"),
            &m,
            Scene::ExpHome,
            light,
        );
        m.note_edit.set("Call the plumber");
        m.typing = Some(Field::Note);
        shoot(
            &mut r,
            &dir,
            &format!("hint-typing{sfx}"),
            &m,
            Scene::ExpNotes,
            light,
        );
        m.typing = None;
        let c = hytte_proto::Cmd {
            title: Some("Restart the dev server?".into()),
            buttons: vec!["Restart".into(), "Later".into()],
            ..hytte_proto::Cmd::card()
        };
        m.card(&c, Instant::now());
        m.show_card(Instant::now());
        shoot(
            &mut r,
            &dir,
            &format!("hint-card{sfx}"),
            &m,
            Scene::ExpChip,
            light,
        );
    }
    contact_sheet(&dir);
}

/// Layouts whose buttons and paging must fit within the pill.
#[test]
#[ignore]
fn quality_of_life_snapshots() {
    let dir = std::path::PathBuf::from(std::env::var("HYTTE_SNAP_DIR").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let mut renderer = Renderer::offscreen(snap_scale()).unwrap();
    let now = Instant::now();
    let mut m = model();
    m.timer_view = crate::ui_state::TimerView::Focus;
    m.timer_min = 25;
    shoot(
        &mut renderer,
        &dir,
        "qol-timer-setup",
        &m,
        Scene::ExpTimer,
        false,
    );
    m.preset_edit = Some(crate::textedit::TextEdit::with_text("Writing", 40));
    m.preset_replace = Some("Writing".into());
    m.preset_problem = Some("A preset with this name already exists");
    shoot(
        &mut renderer,
        &dir,
        "qol-preset-replace",
        &m,
        Scene::ExpTimer,
        false,
    );

    m.keyboard = true;
    for key in ["current", "site", "notes", "tools"] {
        m.project_store.create_project(key);
        m.project_store.touch_recent(key);
    }
    shoot(
        &mut renderer,
        &dir,
        "qol-search",
        &m,
        Scene::ExpSearch,
        false,
    );

    for i in 0..5 {
        let name = format!("download-{i}.png");
        m.download_outcome(&name, std::path::Path::new(&name), now);
    }
    let scale = snap_scale();
    let mut renderer =
        Renderer::offscreen_sized((600.0 * scale) as i32, (390.0 * scale) as i32, scale).unwrap();
    m.panes.inbox = true;
    m.selected = Some(Panel::Inbox);
    shoot(
        &mut renderer,
        &dir,
        "qol-inbox-paging",
        &m,
        Scene::ExpInbox,
        false,
    );
    m.inbox.clear(None, now);
    shoot(
        &mut renderer,
        &dir,
        "qol-inbox-undo",
        &m,
        Scene::ExpInbox,
        true,
    );
}

/// First-run actions and the Search shortcut offer, in both themes.
#[test]
#[ignore]
fn welcome_snapshots() {
    use crate::welcome::{chip, Tour, STEPS};
    let dir = std::path::PathBuf::from(std::env::var("HYTTE_SNAP_DIR").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let mut r = Renderer::offscreen(snap_scale()).unwrap();
    let now = Instant::now();
    for light in [false, true] {
        let sfx = if light { "-light" } else { "" };
        for (tour, tag) in [(Tour::Intro, "intro")] {
            for step in 0..STEPS {
                let mut m = model();
                m.chip = Some(chip(tour, step, "", now));
                let name = format!("welcome-{tag}-{}{sfx}", step + 1);
                shoot(&mut r, &dir, &name, &m, Scene::ExpChip, light);
            }
        }
        let mut m = model();
        m.chip = Some(chip(Tour::Intro, STEPS - 1, "Ctrl+Alt+F9", now));
        let name = format!("welcome-intro-4-hotkey{sfx}");
        shoot(&mut r, &dir, &name, &m, Scene::ExpChip, light);
    }
    contact_sheet(&dir);
}

/// The two cards that put a person in charge of what an agent or a downloaded pack may run:
/// a pack waiting for Run, and an agent asking to run one of your actions. `docs/img`'s
/// `pack-run-card` and `agent-action-ask` come from here.
#[test]
#[ignore]
fn agent_control_snapshots() {
    use crate::ui_state::{Chip, ChipAction, Prio, Tone};
    let dir = std::path::PathBuf::from(std::env::var("HYTTE_SNAP_DIR").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let mut r = Renderer::offscreen(snap_scale()).unwrap();
    let now = Instant::now();
    for light in [false, true] {
        let sfx = if light { "-light" } else { "" };
        let mut m = model();
        m.now = Some(now);
        let mut c = Chip::new("Run the pane \"Docker\"?", now);
        let command = "powershell -NoProfile -ExecutionPolicy Bypass -File containers.ps1";
        c.note = Some(crate::ui_state::pack_run_note(command, 2));
        c.tone = Tone::Warn;
        c.prio = Prio::Alert;
        c.extra = vec![
            (
                "Run".into(),
                ChipAction::PackAnswer("docker".into(), "x".into(), true),
            ),
            (
                "Ignore".into(),
                ChipAction::PackAnswer("docker".into(), "x".into(), false),
            ),
        ];
        m.chip = Some(c);
        shoot(
            &mut r,
            &dir,
            &format!("pack-run-card{sfx}"),
            &m,
            Scene::ExpChip,
            light,
        );

        let mut m = model();
        m.now = Some(now);
        let mut c = Chip::new(
            "agent: run the action \"docker-restart\" with \"web-1\"?",
            now,
        );
        c.tone = Tone::Warn;
        c.prio = Prio::Ask;
        c.extra = vec![
            ("Allow".into(), ChipAction::Answer(1, true)),
            ("Deny".into(), ChipAction::Answer(1, false)),
        ];
        m.chip = Some(c);
        shoot(
            &mut r,
            &dir,
            &format!("agent-action-ask{sfx}"),
            &m,
            Scene::ExpChip,
            light,
        );
    }
}

/// The Agents pane: one agent working, one waiting beside two working, long names.
#[test]
#[ignore]
fn agent_snapshots() {
    use crate::tasks::{AgentInfo, TaskState, TaskUpdate};
    let dir = std::path::PathBuf::from(std::env::var("HYTTE_SNAP_DIR").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let mut r = Renderer::offscreen(snap_scale()).unwrap();
    let now = Instant::now();
    let agent = |id: &str,
                 label: &str,
                 project: &str,
                 ev: TaskEvent,
                 line: Option<&str>,
                 msg: Option<&str>,
                 info: AgentInfo| {
        TaskUpdate::Upsert(TaskState {
            task_id: id.into(),
            label: label.into(),
            progress: None,
            event: ev,
            duration_ms: Some(83_000),
            stderr_tail: None,
            source: "agent".into(),
            pid: Some(4242),
            delay_ms: 0,
            message: msg.map(Into::into),
            exit_code: None,
            line: line.map(Into::into),
            cwd: Some(format!(r"C:\src\{project}")),
            agent: info,
            updated: now,
        })
    };
    let busy = |files: &[&str], subagents: u32, context: u64| AgentInfo {
        file: files.first().map(|f| f.to_string()),
        subagent: subagents > 0,
        context: Some(context),
    };
    let t0 = now - std::time::Duration::from_secs(120);

    let mut m = model();
    m.now = Some(now);
    m.tasks.clear();
    m.panes.agents = true;
    m.apply_task(
        agent(
            "a",
            "Claude Code",
            "hytte",
            TaskEvent::Progress,
            Some("Editing render/agents.rs"),
            None,
            busy(&["render/agents.rs"], 0, 84_000),
        ),
        t0,
    );
    m.expire(now);
    shoot(&mut r, &dir, "agents-one", &m, Scene::ExpAgents, false);

    m.apply_task(
        agent(
            "b",
            "Codex",
            "billing-service",
            TaskEvent::NeedsInput,
            None,
            Some("Allow: git push origin main?"),
            Default::default(),
        ),
        now,
    );
    m.apply_task(
        agent(
            "c",
            "Gemini CLI",
            "docs",
            TaskEvent::Progress,
            Some("Running: cargo test"),
            None,
            busy(&[], 2, 1_250_000),
        ),
        t0,
    );
    m.expire(now);
    shoot(&mut r, &dir, "agents-three", &m, Scene::ExpAgents, false);
    shoot(
        &mut r,
        &dir,
        "agents-three-light",
        &m,
        Scene::ExpAgents,
        true,
    );

    let mut m = model();
    m.now = Some(now);
    m.tasks.clear();
    m.apply_task(
        agent(
            "d",
            "Claude Code",
            "a-very-long-project-folder-name-that-will-not-fit",
            TaskEvent::NeedsInput,
            None,
            Some("Allow: rm -rf node_modules && npm install --legacy-peer-deps --force"),
            busy(&["a.rs", "b.rs"], 1, 190_000),
        ),
        t0,
    );
    m.expire(now);
    shoot(&mut r, &dir, "agents-long", &m, Scene::ExpAgents, false);

    // The reply card of a finished turn, with what the agent did.
    let mut m = model();
    m.now = Some(now);
    m.finish_peek = std::time::Duration::from_secs(8);
    m.apply_task(
        agent(
            "e",
            "Claude Code",
            "hytte",
            TaskEvent::Progress,
            Some("Editing cards.rs"),
            None,
            busy(&["cards.rs"], 0, 60_000),
        ),
        t0,
    );
    m.apply_task(
        agent(
            "e",
            "Claude Code",
            "hytte",
            TaskEvent::Done,
            None,
            Some("The card queue is in; alerts wait their turn now."),
            busy(&[], 0, 84_000),
        ),
        now,
    );
    shoot(&mut r, &dir, "agent-done-card", &m, Scene::ExpChip, false);
    shoot(
        &mut r,
        &dir,
        "agent-done-card-light",
        &m,
        Scene::ExpChip,
        true,
    );
}

/// Script panes that show rows: values, progress, tones, a clickable row, an armed one.
#[test]
#[ignore]
fn script_row_snapshots() {
    let dir = std::path::PathBuf::from(std::env::var("HYTTE_SNAP_DIR").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let mut r = Renderer::offscreen(snap_scale()).unwrap();
    let now = Instant::now();
    let mut m = model();
    m.now = Some(now);
    m.apply_scripts(&[crate::config::ScriptPane {
        name: "Stack".into(),
        command: String::new(),
        every: 300,
        ..Default::default()
    }]);
    m.panes.set_script(0, true);
    let json = r#"{"rows":[
        {"text":"api","value":"up 3d","tone":"good","action":"restart-api"},
        {"text":"worker","value":"2 failed","tone":"bad","progress":35},
        {"text":"db","value":"82% disk","tone":"warn","progress":82},
        {"text":"cache","value":"ok"},
        {"text":"Deploy to production with a very long name that gets cut off","value":"idle"}
    ]}"#;
    m.script_text("Stack", json, None, now);
    shoot(&mut r, &dir, "script-rows", &m, Scene::ExpScript(0), false);
    shoot(
        &mut r,
        &dir,
        "script-rows-light",
        &m,
        Scene::ExpScript(0),
        true,
    );
    m.armed_action = Some((
        "restart-api".into(),
        now + std::time::Duration::from_secs(3),
    ));
    shoot(
        &mut r,
        &dir,
        "script-rows-armed",
        &m,
        Scene::ExpScript(0),
        false,
    );

    // A pane with its own command (a refresh button) and buttons under the rows.
    m.apply_scripts(&[crate::config::ScriptPane {
        name: "Stack".into(),
        command: "echo".into(),
        every: 300,
        ..Default::default()
    }]);
    let with_buttons = r#"{"rows":[
        {"text":"api","value":"up 3d","tone":"good","action":"restart-api","arg":"api"},
        {"text":"worker","value":"2 failed","tone":"bad","action":"restart-api","arg":"worker"}
    ],"buttons":[
        {"label":"Restart all","action":"restart-api","arg":"all"},
        {"label":"Logs","action":"logs"}
    ]}"#;
    m.armed_action = None;
    m.script_text("Stack", with_buttons, None, now);
    shoot(
        &mut r,
        &dir,
        "script-buttons",
        &m,
        Scene::ExpScript(0),
        false,
    );
    m.armed_action = Some((
        crate::ui_state::action_key("restart-api", Some("all")),
        now + std::time::Duration::from_secs(3),
    ));
    shoot(
        &mut r,
        &dir,
        "script-buttons-armed",
        &m,
        Scene::ExpScript(0),
        true,
    );

    // A card whose button runs an action.
    let mut m = model();
    m.now = Some(now);
    m.apply_actions(&[crate::config::NamedAction {
        name: "restart-api".into(),
        command: "x".into(),
        confirm: true,
        timeout: 60,
        ..Default::default()
    }]);
    let c = hytte_proto::Cmd {
        title: Some("api is down".into()),
        text: Some("health check failed 3 times".into()),
        buttons: vec!["Restart:restart-api".into(), "Later".into()],
        icon: Some("error".into()),
        ..hytte_proto::Cmd::card()
    };
    m.card(&c, now);
    m.show_card(now);
    shoot(&mut r, &dir, "card-action", &m, Scene::ExpChip, false);
    m.armed_action = Some((
        "restart-api".into(),
        now + std::time::Duration::from_secs(3),
    ));
    shoot(&mut r, &dir, "card-action-armed", &m, Scene::ExpChip, false);
}

/// The Shelf pane with the clipboard history: tiles and clips, clips only, a long list.
#[test]
#[ignore]
fn clip_snapshots() {
    let dir = std::path::PathBuf::from(std::env::var("HYTTE_SNAP_DIR").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let mut r = Renderer::offscreen(snap_scale()).unwrap();
    let now = Instant::now();
    let mut m = model();
    m.now = Some(now);
    m.panes.shelf = true;
    m.apply_clipboard(true, 0);
    for t in [
        "cargo test --workspace -- --nocapture",
        "https://github.com/PrathamPai-2007/hytte/releases/tag/v1.7.0",
        "multi line\ntext that\nspans lines",
        r"C:\Users\prath\Desktop\projects\Hytte\crates\hytte\src\clipboard.rs",
    ] {
        m.add_clip(t);
    }
    shoot(&mut r, &dir, "clips-only", &m, Scene::ExpShelf, false);
    shoot(&mut r, &dir, "clips-only-light", &m, Scene::ExpShelf, true);
    for (i, name) in ["notes.txt", "photo.png", "report.pdf"].iter().enumerate() {
        m.shelf.push(crate::shelf::ShelfItem {
            id: i as u64 + 1,
            path: format!(r"C:\x\{name}").into(),
            name: (*name).into(),
            is_dir: false,
            owned: false,
            pinned: false,
            collection: None,
        });
    }
    shoot(&mut r, &dir, "clips-and-tiles", &m, Scene::ExpShelf, false);
    for i in 0..14 {
        m.add_clip(&format!("clip number {i}"));
    }
    m.scroll_clips(2);
    shoot(&mut r, &dir, "clips-scrolled", &m, Scene::ExpShelf, false);
}

/// The Ask pane (every state Ollama can be in, an answer coming in, a long answer scrolled) and
/// the AI card (streaming, short, long at its cap, an error).
#[test]
#[ignore]
fn ask_snapshots() {
    use crate::ollama::{Pull, PullBar, Status};
    use crate::ui_state::{AiKind, REPLY_W};
    let dir = std::path::PathBuf::from(std::env::var("HYTTE_SNAP_DIR").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let mut r = Renderer::offscreen(snap_scale()).unwrap();
    for light in [false, true] {
        let sfx = if light { "-light" } else { "" };
        let mut m = model();
        m.now = Some(Instant::now());
        m.init_jot(&std::path::PathBuf::from(r"Z:\none\jot.json"));
        let ai = crate::config::Ai {
            enabled: true,
            ..Default::default()
        };
        m.apply_ai(&ai);
        // Fit the reply's measured height the way the window does.
        let fit = |r: &Renderer, m: &mut Model| {
            let rp = &mut m.ask.reply;
            let h = r.wrapped_h(&rp.shown, REPLY_W);
            rp.measured_h(h);
            let b = m.ask_box_h();
            m.ask.reply.settle(b);
            if let Some(c) = m.ai_card.as_mut() {
                let h = r.wrapped_h(&c.reply.shown, REPLY_W);
                c.reply.measured_h(h);
            }
            let b = m.ai_box_h();
            if let Some(c) = m.ai_card.as_mut() {
                c.reply.settle(b);
            }
        };
        let s = |r: &mut Renderer, n: &str, m: &Model| {
            shoot(r, &dir, &format!("{n}{sfx}"), m, Scene::ExpAsk, light)
        };
        for (name, st) in [
            ("ask-looking", Status::Checking),
            ("ask-not-running", Status::NotRunning),
            ("ask-starting", Status::Starting),
            (
                "ask-problem",
                Status::Problem("Ollama's address must be this PC".into()),
            ),
            ("ask-no-model", Status::NoModel),
        ] {
            m.ask.status = st;
            s(&mut r, name, &m);
        }
        m.ask.status = Status::NotRunning;
        m.ask.installed = true;
        s(&mut r, "ask-start-ollama", &m);
        m.ask.status = Status::NoModel;
        let mut bar = PullBar::default();
        m.ask.pull = Some(bar.clone());
        s(&mut r, "ask-pull-start", &m);
        bar.update(&Pull::Progress {
            done: 590_000_000,
            total: 1_400_000_000,
        });
        m.ask.pull = Some(bar);
        s(&mut r, "ask-pull", &m);
        m.ask.pull = None;
        m.ask.status = Status::Ready;
        s(&mut r, "ask-ready", &m);
        m.ask.warm = crate::ui_state::Warm::Loading;
        s(&mut r, "ask-loading", &m);
        m.ask.warm = crate::ui_state::Warm::Loaded;
        s(&mut r, "ask-loaded", &m);
        m.ask.warm = crate::ui_state::Warm::Unloading;
        s(&mut r, "ask-unloading", &m);
        m.ask.warm = crate::ui_state::Warm::Failed("model requires more system memory".into());
        s(&mut r, "ask-load-failed", &m);
        m.ask.warm = crate::ui_state::Warm::Idle;
        m.ask.tight = Some(crate::ui_state::Tight {
            need: 2_500_000_000,
            free: 1_100_000_000,
            then_ask: false,
        });
        s(&mut r, "ask-tight", &m);
        m.ask.tight = None;
        m.typing = Some(Field::Ask);
        m.ask_edit
            .set("why does cargo say the borrow checker hates me");
        s(&mut r, "ask-typed", &m);
        // Streaming: dots, then text.
        let job = m.begin_ask().unwrap();
        s(&mut r, "ask-thinking", &m);
        m.ai_text(
            job.seq,
            false,
            "The borrow checker enforces that a value has either one mutable",
        );
        fit(&r, &mut m);
        s(&mut r, "ask-streaming", &m);
        m.ai_text(job.seq, false, " reference or many shared ones, never both at once. Check where you hold a reference while you also try to change the value, and shorten how long the first one lives.");
        m.ai_done(job.seq, false, Ok(()), Instant::now());
        fit(&r, &mut m);
        s(&mut r, "ask-answer", &m);
        // A long answer at the cap, scrolled to the end and to the start.
        let long = (1..=14)
            .map(|i| format!("Step {i}: look at the compiler message and follow the arrow to the line it names."))
            .collect::<Vec<_>>()
            .join("\n");
        m.clear_ask();
        m.ask_edit.set("how do I fix it?");
        let job = m.begin_ask().unwrap();
        m.ai_text(job.seq, false, &long);
        m.ai_done(job.seq, false, Ok(()), Instant::now());
        fit(&r, &mut m);
        s(&mut r, "ask-long-end", &m);
        m.ask.reply.follow = false;
        m.ask.reply.scroll = 0.0;
        s(&mut r, "ask-long-top", &m);
        // An error after some text.
        m.clear_ask();
        m.ask_edit.set("hello?");
        let job = m.begin_ask().unwrap();
        m.ai_text(job.seq, false, "Hel");
        m.ai_done(
            job.seq,
            false,
            Err("Ollama isn't running".into()),
            Instant::now(),
        );
        fit(&r, &mut m);
        s(&mut r, "ask-error", &m);
        // The card.
        let c = |r: &mut Renderer, n: &str, m: &Model| {
            shoot(r, &dir, &format!("{n}{sfx}"), m, Scene::ExpAi, light)
        };
        m.typing = None;
        let job = m.begin_ai(AiKind::Summarise, "this clip", "text");
        fit(&r, &mut m);
        c(&mut r, "ai-card-thinking", &m);
        m.ai_text(job.seq, true, "It is a short command that builds the workspace and runs every test, printing output as it goes.");
        fit(&r, &mut m);
        c(&mut r, "ai-card-streaming", &m);
        m.ai_done(job.seq, true, Ok(()), Instant::now());
        fit(&r, &mut m);
        c(&mut r, "ai-card-done", &m);
        let job = m.begin_ai_failed(
            "cargo build",
            Some(101),
            "error[E0382]: borrow of moved value",
        );
        m.ai_text(job.seq, true, &long);
        m.ai_done(job.seq, true, Ok(()), Instant::now());
        fit(&r, &mut m);
        c(&mut r, "ai-card-long", &m);
        let job = m.begin_ai(AiKind::Shorten, "this clip", "x");
        m.ai_done(
            job.seq,
            true,
            Err("model 'qwen3:1.7b' not found".into()),
            Instant::now(),
        );
        fit(&r, &mut m);
        c(&mut r, "ai-card-error", &m);
    }
    // The clipboard row with the ✦ and its chips open.
    let mut m = model();
    m.now = Some(Instant::now());
    m.apply_clipboard(true, 0);
    m.apply_ai(&crate::config::Ai {
        enabled: true,
        ..Default::default()
    });
    for t in [
        "cargo test --workspace",
        "error[E0382]: borrow of moved value: `x`",
        "a third clip",
    ] {
        m.add_clip(t);
    }
    shoot(&mut r, &dir, "clips-ai-closed", &m, Scene::ExpShelf, false);
    m.toggle_clip_ai(1);
    shoot(&mut r, &dir, "clips-ai-open", &m, Scene::ExpShelf, false);
    shoot_at(
        &mut r,
        &dir,
        "clips-ai-hover",
        &m,
        Scene::ExpShelf,
        false,
        Some((200.0, 62.0)),
    );
}

/// The compact pill with several agents: the count, and "N waiting" when more than one asks.
#[test]
#[ignore]
fn badge_snapshots() {
    use crate::tasks::{TaskState, TaskUpdate};
    let dir = std::path::PathBuf::from(std::env::var("HYTTE_SNAP_DIR").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let mut r = Renderer::offscreen(snap_scale()).unwrap();
    let now = Instant::now();
    let agent = |id: &str, label: &str, ev: TaskEvent, msg: Option<&str>| {
        TaskUpdate::Upsert(TaskState {
            task_id: id.into(),
            label: label.into(),
            progress: None,
            event: ev,
            duration_ms: None,
            stderr_tail: None,
            source: "agent".into(),
            pid: Some(4242),
            delay_ms: 0,
            message: msg.map(Into::into),
            exit_code: None,
            line: None,
            cwd: Some(r"C:\src\hytte".into()),
            agent: Default::default(),
            updated: now,
        })
    };
    for light in [false, true] {
        let sfx = if light { "-light" } else { "" };
        let mut m = model();
        m.now = Some(now);
        m.agent_quiet = std::time::Duration::from_secs(300);
        let t0 = now - std::time::Duration::from_secs(400);
        m.apply_task(agent("a", "Claude Code", TaskEvent::Progress, None), t0);
        m.expire(now);
        shoot(
            &mut r,
            &dir,
            &format!("badge-one{sfx}"),
            &m,
            Scene::CompactTask,
            light,
        );
        m.apply_task(agent("b", "Codex", TaskEvent::Progress, None), now);
        m.apply_task(agent("c", "Gemini CLI", TaskEvent::Progress, None), now);
        m.expire(now);
        shoot(
            &mut r,
            &dir,
            &format!("badge-three{sfx}"),
            &m,
            Scene::CompactTask,
            light,
        );
        m.apply_task(
            agent(
                "b",
                "Codex",
                TaskEvent::NeedsInput,
                Some("Allow: git push?"),
            ),
            now,
        );
        m.expire(now);
        shoot(
            &mut r,
            &dir,
            &format!("badge-one-waiting{sfx}"),
            &m,
            Scene::CompactTask,
            light,
        );
        m.apply_task(
            agent(
                "c",
                "Gemini CLI",
                TaskEvent::NeedsInput,
                Some("Allow: rm -rf?"),
            ),
            now,
        );
        m.expire(now);
        shoot(
            &mut r,
            &dir,
            &format!("badge-two-waiting{sfx}"),
            &m,
            Scene::CompactTask,
            light,
        );
        // The pane: Claude Code has been quiet for six minutes.
        shoot(
            &mut r,
            &dir,
            &format!("agents-quiet{sfx}"),
            &m,
            Scene::ExpAgents,
            light,
        );
    }
}
