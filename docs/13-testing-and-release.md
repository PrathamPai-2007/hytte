# 13. Testing and releasing

## Running the tests

```powershell
cargo test --workspace
```

Off Windows see [section 2](02-getting-started.md#working-from-macos-or-linux): you can type-check, lint and run `hytte-proto`'s tests, but not the `hytte` crate's. Tests are `#[cfg(test)] mod tests` blocks at the bottom of each file (the UI model's are in `ui_state/tests/`); there is no top-level `tests/` folder.

The workspace has several hundred unit tests. The ignored manual and snapshot tests below are intentionally excluded from a normal `cargo test --workspace` run; run them explicitly when changing the UI or their covered behavior.

## What is covered

| File | Tests cover |
|---|---|
| `proto/src/lib.rs`, `sys.rs`, `ports.rs` | Message round trip, validation, old messages still parsing, an `Ask` or `Cmd` never mistaken for a task, text trimmed on a character boundary, per-user pipe name; ancestor chains stop at pid 0, a loop or the depth limit; a reused pid isn't the listed process (`same_exe`), port filtering, no self-kill. |
| `hytte/src/ui_state/tests/` | Scene priority, expiry, shell thresholds, ignored commands, peeking, panels and paging, fullscreen break-through, agent CLIs left to hooks, timer card, mic lock, ambient rules, cross-fades, reduced motion, Ctrl+C not shown as an error, failed rows leaving with their terminal, task list scrolling; `panes.rs`: pane switches, order and the custom-pane slots; `scripts.rs`: script pane text and rows, footers, due times, action arming and busy per (action, arg), pack-scoped action names, a failed run's footer. |
| `scriptpane.rs`, `packs.rs` | Output cleaning (colour codes, `
` bars, six lines, 2048 bytes), JSON rows (limits, tones, progress clamp, valid action names, non-rows output staying text), buttons and `arg` cleaning, `HYTTE_ARG` reaching the command and nothing stale, a timed-out command leaving no process behind, `due`; pack loading (prefixed actions, defaults, every kind of mistake), an answer holding only for the file you saw, answers kept outside the pack, packs sharing the 12-pane limit behind config panes, and `remap_slots` carrying a switch and place to the new slot. |
| `animation.rs`, `timer.rs`, `perf.rs` | Springs converge, are frame-rate independent, keep velocity on retarget; timer sleep gaps, pause, rounds, persistence, alarm WAV; percentile maths and the perf line. |
| `ui_state/tests/scene.rs`, `render/tween.rs`, `render/film.rs`, `render/tokens.rs` | Scene layers (a reversal continues, quick changes keep fading, a fourth drops the faintest, reduced motion leaves one), the glow colour blend; tweens start at their target, forget what isn't drawn, settle, snap under reduced motion, spring back from a kick; every scripted transition is continuous; radii nest. |
| `render/snap.rs` | The cached background matches the painted one at 1x, 1.5x and 2x. |
| `window/win.rs` | Ambient strides for 60, 120, 144 and 240 Hz; a quick click shows pressed for 80 ms. |
| `ollama.rs` | Start Ollama: the tray app wins over the bare command, relative `PATH` entries are skipped, the wait ends on an answer and on a timeout. `live_start_ollama` (ignored) starts the real one. |
| `convert.rs`, `transforms.rs`, `shelf.rs` | Compress limits, PDF structure and xref offsets, JPEG pass-through; never overwriting, JSON / YAML, image clean, QR, base64, Markdown, chip wrapping; shelf add / dedupe / remove / copy staging. |
| `config.rs`, `setup.rs` | Editing a key keeps comments, hotkey parsing, quiet hours across midnight, `config::problem` naming lines and typos (including `script_pane.comand`); script panes and actions read with their limits, script switches stored by slot and only when off; PATH edits, idempotent profile blocks (above Starship), `notch` migration, encodings. |
| `update.rs` | Version tags compare numerically, junk tags rejected, release JSON yields the `hytte.exe` asset (none is an error), the release-notes first line. |
| `fullscreen.rs` | Allow / deny precedence, shell windows never fullscreen, maximised hides while borderless or shell-reported fullscreen is a game, browsers and players get the thin line, overlays keep state, snapping geometry. |
| `position.rs`, `ui_state/day.rs` | The offset clamp (centred default, never off-screen, a bubble costs room on the right only, never an empty range), fraction round trip across resolutions, the drag threshold; the day totals (phases add up, a finished turn stops counting, midnight starts over, a running turn carries on) and the line's wording. |
| `cli/mcp_panes.rs`, `agent_guard.rs`, `registry.rs` | Agent-made panes are valid unanswered packs, edits change the hash, your panes are never touched, the four-pane cap; the rate limit and an unforgeable log line; SHA-256 vectors, install / tamper / update / remove / index rejection ([section 18](18-agent-control-and-registry.md#testing)). |
| `cli/mcp.rs` | The handshake and tool list, a waited-on card returning the pressed label (and "no answer"), bad input as a tool error with nothing sent, notes, to-dos and panes reaching the pill, through a fake `Backend`. |
| `cli/*`, `agents.rs`, `secrets.rs`, `logging.rs` | Agent message shape, `--ack`, tool phrases, ask text and decision schema; hook merging that keeps user hooks and is idempotent, `--undo` restoring exactly, Copilot's own hooks file, a Windows exe path seen from WSL, MCP registration read from each agent's file; progress scanning (OSC 9;4, `\r`, bounded buffers); exit codes, embedded scripts call `hytte`; `PATH`/`PATHEXT` lookup, quoting, cut labels; doctor report; secret masking and a fuzz run; at most three relaunches in ten minutes. |
| `hog.rs`, `downloads.rs`, `calendar.rs`, `power.rs`, `proc.rs`, `media.rs`, `privacy.rs` | CPU-over-time and once-only alerts; Chrome and Firefox partial-file sequences and cancels; meeting links (lookalike hosts refused), next-event choice; safe reads and text; app ids; art decoding; key → app name. |
| `window/win.rs` | `paste_step`, the decision behind delete-screenshot-after-paste (grace period, cancel on other copy, held Ctrl+V, none in game mode, ten-minute limit). |

New in 1.7.0 (the panes release): `textedit` (caret, selection, joined emoji), `jot` (expiry, undo, a damaged file), `weather` (parsers on sample replies, every weather code), `net` (encoding), `lyrics` (LRC, replies, a different master), `sleep` (the timer, finding the player, the fade curve), `breaks` (every reminder rule), `skin`, `dnd` (the marker text) and the new `ui_state` tests (holds, nudges, lyrics requests, panes, pane order, the wider place search). The ignored test `weather::wide_finds_sri_city` asks OpenStreetMap for a place Open-Meteo lacks. The ignored tests `dnd::real_switch_round_trips`, `sleep::manual_sessions` and `sleep::manual_fade` use the real Windows setting, audio sessions and a real player (`HYTTE_SLEEP_APP=Spotify.exe`). Snapshot tests `jot_snapshots`, `weather_snapshots`, `focus_snapshots`, `media_snapshots` and `skin_snapshots` draw the new panes in every state.

Motion review (ignored): `HYTTE_SNAP_DIR=<dir> cargo test filmstrips -- --ignored` writes frame-by-frame strips of scripted transitions and `motion.html` to play them ([section 8](08-rendering-and-animation.md#springs)); `play_pause_morph_picture` and `glow_cost_spike` are one-off pictures and measurements.

Ignored tests (run with `-- --ignored`): `render/snap.rs` draws the scenes offscreen (WARP, 200 %, both themes where it matters) into PNGs plus an `index.html` contact sheet, for checking UI changes without running the pill: `HYTTE_SNAP_DIR=<dir> cargo test -p hytte snapshots -- --ignored` (also runs `settings_window_snapshots`; the screenshots in `docs/img` come from these). Normal tests there check every settings-table row writes a key `config.toml` accepts, no key appears twice, and every reset reads back as the default. Manual tests: `mic` (`lists_live_apps`, and `mute_change_wakes_the_watcher`, which flips the real mute and restores it), `calendar_manual_create` / `_dump` / `_delete` (a throw-away calendar), `tabs` (`HYTTE_WT_PID=<pid> cargo test -p hytte selects_other_tab -- --ignored`, needs Windows Terminal with two tabs).

### The smoke test and the perf gate

`scripts/smoke.ps1` starts a built `hytte.exe` for real and checks it from outside:

```powershell
cargo build --release -p hytte
./scripts/smoke.ps1                 # smoke + idle budgets, about 100 s
./scripts/smoke.ps1 -SkipPerf       # smoke only, a few seconds
./scripts/smoke.ps1 -Out smoke.json # also write the numbers
```

It runs an isolated second copy: its own `%APPDATA%` in a temp folder (autostart, PATH edits and update checks switched off) and its own pipe and single-instance mutex through the `HYTTE_INSTANCE` environment variable (letters and digits, 16 at most). So it is safe beside your own running Hytte, and it never touches your files, PATH or autostart. It checks that the daemon opens its pipe, that `--version`, `doctor`, `notify`, `card`, `pane set` and `note` reach it, that a note really reaches `jot.json`, that it is still running afterwards and that the log holds no panic. Before any of those commands (a pack waiting for Run leaves a card on the pill, which keeps it drawing and is not idle), it waits 45 s, samples CPU for 30 s and reads private memory, and compares startup time, idle CPU and private memory with the `limit` block of `scripts/perf-baseline.json`. Exit code 1 on any failure.

CI runs it as the `smoke` job (with the numbers uploaded as an artifact, and one retry because a shared runner can have a noisy minute) and as a smoke-only step in the `arm64` job. The limits are loose on purpose (1.5 s, 1 % of a core, 40 MB) so only a real regression trips them; the `baseline` block records what the last measurement saw (about 0.1 s, 0.3 %, 17 MB). When you change what is normal, measure again and edit the file in the same commit.

**On a dev PC, pause the music first.** While a song plays, the pill draws its equaliser and idle CPU reads anywhere from 0.5 % to 6 %, and it jumps between runs (the released 1.10.1 does the same). CI runners play nothing, so the gate is meaningful there; for a number you can trust locally, pause Spotify or any video and run the smoke test again.

### Not covered automatically

Anything needing a real desktop beyond the smoke test above: drawing, hover timing, drag and drop, focus, fullscreen detection, the tray, virtual desktops, media sessions, OCR, shell scripts in real shells, `hytte.exe`'s console behaviour, quitting cleanly, and the update flow ([section 15](15-updates.md#testing-an-update)). Check by hand before a release using [section 2](02-getting-started.md#putting-the-pill-into-every-state).

### Writing tests

- **Put logic where it can be tested:** pure functions or `Model` (no Win32), like `fullscreen::decide` and `ports::filter`, with OS inputs as parameters and a thin OS wrapper around them.
- **Inject time:** model methods take `now: Instant` so tests can jump forward.
- **Use temp directories** (`std::env::temp_dir().join("hytte-…")`) and clean up.

## Pre-release checklist

1. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`
2. A manual pass over every scene, on a high-DPI monitor if you have one (the snapshot test is a quick first look).
3. Run `cargo build --release -p hytte` and `./scripts/smoke.ps1 -Out target/smoke.json`. Keep the result with the candidate and record any intermittent failures alongside reruns. See the [smoke test](#the-smoke-test-and-the-perf-gate) and [performance measurements](12-performance.md#measuring).
4. `./scripts/pack-index.ps1 -Check` if you touched `examples/panes` ([section 18](18-agent-control-and-registry.md#publishing-a-pack)).
5. `scripts/release.ps1 <version>` (below) bumps the source version, runs checks and a release build, commits and tags. The release workflow requires both executables to report that version.

## How a release is built

Windows executables remain unsigned. Publish them as GitHub pre-releases so older updaters keep seeing 1.12.2. Starting with 1.13.1, Hytte reads a separate signed update feed. The Scoop and WinGet manifests are managed independently.

- **`ci.yml`** checks the Cargo source version and the published package manifests independently, then runs formatting, linting, tests, platform smoke tests and the dependency audit.
- **`release.yml`** builds the existing tag on native x64 and ARM64 runners. It checks the executable versions, runs the tests and smoke tests, and creates a ZIP per architecture containing the tested binary as `hytte.exe`. A tag push uploads CI artifacts.
- Dispatch **release** from `main` with the existing tag and the published previous tag. Both runners test replacing the previous executable in an isolated portable installation. With **draft** enabled, the workflow uploads the four assets to a pre-release draft and downloads them again to compare their SHA-256 hashes.

### Cutting a release

```powershell
scripts/release.ps1 1.4.0          # bump, check, commit "Release 1.4.0", tag v1.4.0: nothing pushed
git push origin main v1.4.0        # starts the tag build
gh workflow run release.yml --ref main -f tag=v1.4.0 -f previous_tag=v1.12.2 -f draft=true
```

`release.ps1` expects a clean `main` synchronized with the remote. Use the dispatch command alone for an existing tag. Review the successful workflow and attach the manual installation instructions and changelog to the draft. Publish it as a pre-release with `gh release edit v1.4.0 --draft=false --prerelease --latest=false`. Check that GitHub's latest release is still 1.12.2. On the Windows release account, promote the published tag with `./scripts/update-feed.ps1 v1.4.0 -RunId <successful-dispatch-run-id> -Publish`. The script compares both public executables to the corresponding build artifacts before signing the manifest. Smoke-test the published feed with `hytte __update` from a debug build.

The release account's non-exportable CNG key signs manifests locally. The public key is pinned in `crates/hytte/src/update-key.b64`. Run `./scripts/update-feed.ps1 -InitializeKey` to initialize a release account and print its public key. Losing access to the pinned private key requires a new manual migration to a build that pins a replacement. If no release goes out for 180 days, renew the current feed with `./scripts/update-feed.ps1 <current-tag> -Refresh -Publish` before expiry. Refresh checks that both executables still match the existing signature.

Keep the README, [changelog](16-whats-new.md), and [manual](../manual/README.md) current. Run `npm run verify` in the separate landing-page checkout. After publication, deploy the site with both manual download buttons pinned to the new tag. Verify both URLs, the changelog, and both 1.12.2 package URLs. Resolve failed checks before promoting the release to the signed feed.

Releases before the single-exe version were renumbered `v0.1.0`–`v0.4.0`; `v1.0.0` is the first merged `hytte.exe`.

## winget

`manifests/winget/Hytte.Hytte.yaml` is a single-file reference manifest for the 1.12.2 **portable zip** install. It exposes `hytte` as the command alias and requires Windows 11 22H2 (`10.0.22621.0`). Before submitting to `winget-pkgs`, split it into the version, installer, and locale files it expects.

## Scoop

`bucket/hytte.json` is a Scoop manifest for both architectures, with `checkver` and `autoupdate` so the community tooling can bump it too. Use it straight from a checkout:

```powershell
scoop bucket add hytte C:\path\to\Hytte
scoop install hytte/hytte
```

Version, urls and hashes are kept by the release tooling like the winget manifest's. How Hytte behaves when installed this way is in [section 15](15-updates.md#package-manager-installs).

## ARM64

Releases carry a native ARM64 build (`hytte-arm64.exe`, `hytte-<v>-arm64.zip`). The x64 asset names don't change, so every older install keeps updating. It is built and tested on GitHub's `windows-11-arm` runner and compiles from the same code; no ARM-only code exists. It has not been run on physical hardware by the maintainer.

## Code signing

Binaries are unsigned, so SmartScreen may warn on first run. Signing would be a release-workflow step between building and zipping.
