# 12. Performance

Hytte runs all day beside everything else, so idle cost matters more than peak speed. This section lists the targets, everything that can wake the process while idle, and the rules that keep it cheap.

## Budgets

| Budget | Target | Last measured |
|---|---|---|
| Idle CPU, collapsed, nothing playing | about 0.2 % (limit < 1 %) | 0.52–0.57 % of one core at 120 Hz. Below the CI limit and above the product target. |
| Private memory, collapsed | under 25 MB (ceiling 100 MB) | 14.0–14.6 MiB idle and 19.6 MiB with one running task, at 120 Hz. |
| Animation | Refresh rate during transitions only | vsync-paced; parks when settled |
| UI-thread frame time (`cost_us`) | p99 under 40 % of a refresh period | At 120 Hz with one collapsed task, p50 1.17 ms and p99 1.46–1.75 ms. Historical spring transitions at 60 Hz measured p50 ≈ 1.2 ms and p99 ≈ 1.7 ms. |
| CPU with a running task, collapsed | low single digits | 7.8–10.3 % of one core at 120 Hz with 30 fps ambient motion. The previous 60 Hz measurement was about 5.5 % at 30 fps. |
| CPU with a running task, open | | Historical 60 Hz measurement of about 18 % of one core. |
| Missed frames while a spring moves | at most 2 per 240 | Historical 60 Hz measurement of 0 after switching to vblank pacing. |

The 120 Hz values were measured on December 15, 2026, using a 1.11.1 development release build on Windows with a Ryzen 9 8945HS and Radeon 780M driving the display. Hytte used WARP and a fresh data folder with autostart, PATH setup, update checks and fullscreen hiding disabled. The test sampled the daemon's user plus kernel time over 30 s windows after 45 s of settling. One idle window with a burst of rendering was excluded and repeated. For the running-task samples, the pill stayed collapsed while `hytte run -- ping.exe -n 75 127.0.0.1` reported one task. CPU and private memory are for the daemon PID, excluding the wrapped command and CLI. Frame timings came from a separate `HYTTE_PERF=1` run. The historical spring and expanded-task rows predate the later motion and shadow work.

Skipping the TCP table size query did not improve end-to-end idle CPU in these samples, so the experiment was reverted. Windows Performance Recorder could not start a CPU profile under the system's profiling policy. The cause of the idle overrun remains open.

Set `HYTTE_WORKER_PERF=1` on an isolated Hytte instance to log wake counts and thread CPU time for ports and resource scanning, media, privacy, battery and calendar. Each instrumented worker emits a line at its next wake after a 15-second interval. A worker with no wake in the measurement window can have no line. Use a sufficiently long sample for workers with infrequent safety polls.

The 1.13.0 same-build test used two 15-second runs per scene at 120 Hz. Collapsed task CPU went from 4.786% and 5.622% of one core at 30 Hz to 2.290% and 2.810% at 15 Hz, with zero missed frames in these samples. Hover, transitions and waiting requests retain their existing cadence. Repeat this comparison with `scripts/ui-perf.ps1 -ComparePacing` and the same executable for both paths.

`scripts/smoke.ps1` measures startup, idle CPU and private memory on the built exe. CI uses the limits in `scripts/perf-baseline.json` ([section 13](13-testing-and-release.md#the-smoke-test-and-the-perf-gate)). The 1.9.3 smoke run measured about 0.1 s to open the pipe, 0.2–0.5 % of one core at idle, and 17 MiB of private memory. The historical 1.7.0 figure was 10.1 MiB of private memory after the working-set trim.

Release builds use `lto = true` and `codegen-units = 1` (root `Cargo.toml`).

### Why the GPU renderer uses WARP

The pill is a few hundred pixels, so a real GPU gains nothing, but loading its user-mode driver is expensive. Measured once when WARP was introduced (AMD machine, idle, release; historical):

| Device | Private bytes | Threads | Handles | Frame cost p50 / p99 |
|---|---|---|---|---|
| Hardware driver (before) | 55 MB | 48 | 1,660 | 0.88 / 1.5 ms |
| WARP (now) | 10 MB | 34 | 400 | 0.45 / 1.0 ms |

The driver (`amdxx64.dll`) alone is ≈ 62 MB of mapped image plus its own thread pool. WARP draws the same frames in about half the time through the same DirectComposition path; pacing is unchanged.

To measure yourself: start the exe with an isolated `%APPDATA%`, wait 45 s, read `PrivateMemorySize64` (the working set is small only because of the trim). Nothing may be playing or the pill keeps drawing and never trims. For frame cost set `fullscreen = "off"` in that folder's `config.toml` (a maximised window in front would hide the pill), use `HYTTE_PERF=1`, and loop `hytte run -- ping -n 3 127.0.0.1` so the pill expands and collapses.

## The rules

1. **Render only on change.** A settled, static pill draws no frames; the frame clock parks ([section 8](08-rendering-and-animation.md)). A steady background is copied from bitmaps, not painted (the background cache).
2. **Every animation has a stop condition**, encoded in `Model::ambient`. None means 30 fps forever.
3. **Prefer OS notifications to polling.** If polling is unavoidable use a long interval, a `ponytail:` comment, and send a `UiEvent` only when the value changes.
4. **Wake the UI thread once per burst.** Events are queued and drained together; at most one `WM_TICK` is in flight.
5. **One timer for all deadlines.** `Model::expire` returns the next deadline and one Win32 timer fires then. No periodic sweeps.
6. **Heavy work off the UI thread:** file copies, conversion, OCR, UI Automation, WinRT, thumbnails.
7. **Allocate nothing per frame where avoidable.** Brushes, text formats, gradients, the hit list, text buffer and the pill silhouette (while its size is unchanged) are reused.
8. **Background workers run at EcoQoS.** Media, mic, power, privacy, ports, downloads, calendar, Bluetooth, Drop Vault, terminal-tab, Ask, weather, script pane and action threads call `proc::eco_thread()` first. The UI thread, frame clock, pipe listener and task registry stay normal, because a user is waiting on them.
9. **Hand memory back when idle.** After 30 s without a frame the window trims the working set (`T_TRIM`); cold pages fault back in on use.

## Everything that can wake Hytte while idle

When adding a feature, don't add a row here without good reason.

| Source | Interval | Notes |
|---|---|---|
| Port watcher | every `poll_secs` (5 s), skipped in game mode | One `GetExtendedTcpTable` per address family; processes opened only for watched ports; a snapshot finds ancestors only when the list changes. |
| Resource-hog sampler | with the port tick, skipped in game mode | One snapshot, two cheap calls per process. `[hog] enabled = false` turns it off. |
| Downloads watcher | on a Downloads folder change | Blocks in `ReadDirectoryChangesW`. |
| Calendar watcher (opt-in) | on a store change or when the next event starts (≤ every 30 min) | Reads the next 24 hours. |
| Mic watcher | on a mute or device callback; 60 s safety timeout | Reads cached endpoints; re-enumerates only after a device change. |
| Power watcher | on a power broadcast or mode callback; 5 min safety timeout | `GetSystemPowerStatus`; on laptops two IOCTLs on the cached battery device. |
| Privacy / media watchers | on registry change / WinRT event; 10 s privacy timeout, 250 ms media checks (350 ms without a session) | |
| Config watcher | on a file change in `%APPDATA%\Hytte` | Reads `config.toml`; `shelf.json` / `timer.json` writes also wake it. |
| Pane packs watcher | on a change under `%APPDATA%\Hytte\panes` | Blocks on a directory notification; after one, a 300 ms settle and a rescan of the pack folders; the UI hears of it only if a pack changed. |
| Script pane commands (`T_SCRIPT`) | the shown pane's `every` (30 s at least), **only while that pane is open**; plus once at start | One short-lived EcoQoS thread per run, 10 s at most. A pane you are not looking at never runs again. Nothing runs paused or in game mode. |
| Bluetooth watcher (opt-in) | on a device connecting | Two WinRT `DeviceWatcher`s; the thread parks. |
| Task registry | every 5 s **only while tasks exist** | Checks owner liveness. |
| Clipboard listener | on a clipboard change | Looks at the owner first, so other apps' copies cost at most a process-name lookup. |
| Ask (`[ai]`) | only while a question is being answered or a model downloads | One worker thread and one `curl.exe` per request; the pill draws at the frame rate while the dots show and text streams in, and idles when the answer ends. The model's memory is Ollama's, freed `keep_alive` after the last question. |
| Screenshot timer (`T_SHOT`) | 1 s while a screenshot is on the Shelf with `screenshot_secs` set | Stops when there are no screenshots to expire. |
| Settings window | 60 Hz **only while something eases** | Nothing runs while closed. |
| Text caret (`T_CARET`) | 530 ms, **only while a text field has focus** | One small redraw per blink; stops when typing ends. |
| Place search (`T_PLACE`) | once, 250 ms after the last keystroke | Then one request. |
| Break reminders | once, at the next due time (or a minute later while one waits) | Part of the single expiry timer. |
| Notes and to-dos | once, at the next expiry | Part of the single expiry timer; none when nothing expires. |
| Sleep timer | at its fade, its stop and each minute of its label | Only while a timer is set. |
| Focus line | every `total / 100` seconds (1 to 30 s) | Only while a Focus session runs on a bare pill; with a bubble or an open pane it is the 1 Hz timer. |
| Forecast, lyrics | one request per open of the pane (data over 30 min old) / per song | Never while the pane or page is closed. |
| Countdown timer | 1 Hz **only while a timer runs unpaused** | Redraws the fuse. |
| Expiry timer | once, at the next deadline | Also ends a one-hour keep-awake. |
| Memory trim | once, 30 s after the last frame | `SetProcessWorkingSetSize`. |
| GPU rebuild retry | 1 s doubling to 30 s, **only after a failed rebuild** | |
| Foreground change / move | per event, debounced to one check per 150 ms | |
| Low-level mouse hook | every system mouse event, **removed in game mode** | O(1): atomics only; posts only when a drag enters or leaves the top-edge zone. |

**Game mode:** both system-wide hooks are removed, the window hides, the hotkey is released, priority drops to background and the port and hog scans stop. What remains is a few blocked threads and the foreground hook ([section 7](07-window-and-input.md#fullscreen-suppression)). None of the sources above draws a frame unless the model changes.

## Frames: when they run

| Situation | Frames |
|---|---|
| Collapsed, nothing happening | none |
| Pointer moving over the pill | one per mouse move |
| A spring settling | one per vblank, until settled |
| Running task, waiting agent, playing media in a media scene, drag over the pill, expanded privacy dots | every few vblanks: about 60 fps in an open or pointed-at pill, about 30 fps collapsed |
| A rolling digit, a row sliding, a press, a scroll gliding | one per vblank, until settled |
| Failed task | ~30 fps for 8 s (the pulse fades), then none |

A background task keeps its own scene moving. Other panes only redraw when their own content or controls change. To compare release builds, run `./scripts/ui-perf.ps1 -Before <baseline.exe> -After <candidate.exe>`. The script measures both a collapsed pill and pinned Home with a task running, using fresh isolated profiles and the display's current refresh rate.

In three 10-second samples at 120 Hz, pinned Home with a background task used a median of 17.17% of one CPU core before the redraw change and 0.16% after. Each baseline run logged animation frames and the updated build settled in all three runs. The collapsed-task medians were 5.62% and 5.31%, with overlapping ranges across runs.
| Timer-finished card | ~30 fps while up (≤ 2 min) |
| Eye-break card | ~30 fps for its 20 s (the ring) |
| Text field with focus | one frame per blink (about 2 per second) |
| Sentinel, hidden, paused, game mode | none |

## Measuring

### Bounded performance ledger

| Change | Baseline | Result | Verdict |
|---|---|---|---|
| Move incoming `AgentInfo` into the task accumulator instead of cloning it during every task update | Smoke: 121 ms startup, 0.26% idle CPU, 15 MB private memory; 427 passed / 2 pre-existing shelf failures | Smoke: 99 ms startup, 0.104% idle CPU, 15.2 MB private memory; 427 passed / 2 same shelf failures | Keep: exact ownership-preserving simplification removes the redundant hot-path clone; idle metrics remain within noise and all budgets pass |

```powershell
$env:HYTTE_PERF = "1"; .\target\release\hytte.exe
```

Every 240 animated frames a line like this (illustrative numbers) goes to `%APPDATA%\Hytte\hytte.log`:

```text
perf every=1 n=240 hz=60 cpu_us=3906 cost_us p50=1211 p99=1662 max=1892 | draw_us p50=1068 p99=1515 | gap_us p50=16683 p99=17296 max=17488 | missed=0
```

Frames that come every vblank (`every=1`) and every few (`every=N`, slower ambient motion) are logged apart. `hz` is the refresh rate. `cpu_us` is the whole process's CPU time per frame: the CPU renderer (WARP) rasterises on a pool of threads, so this is several times `cost_us` and is the number to budget. `cost_us` is draw + present as the UI thread waits for it (keep it well under a refresh period); `draw_us` is painting alone, so `cost_us − draw_us` is the compositor hand-off; `gap_us` is the time between frames; `missed` counts frames whose gap exceeded 1.5× the median. The first frame after idle is excluded.

Other switches for measuring: `HYTTE_HOLD=1` starts the pill pinned open; `HYTTE_GPU=hardware` uses the graphics driver instead of WARP (about half the CPU for about 50 MB more memory; measured, not used); `HYTTE_SLOWMO=<n>` slows every animation `n` times.

For CPU and memory use Task Manager's *Details* tab, Process Explorer or Windows Performance Recorder, on **release** builds (debug is many times slower). A quick idle check: collapsed, nothing playing, watch it for a minute: CPU mostly 0 and a small "Context Switch Delta".

## Memory notes

- The canvas (two swap-chain buffers) is 460 × 310 logical px × 4 bytes, scaled by DPI (≈ 2.3 MB per buffer at 200 %).
- Album art and thumbnails are 64 × 64 BGRA (16 KB each); only visible shelf tiles have thumbnails and removed ones are freed.
- Drop Vault conversions are the only memory-heavy code: images over 60 megapixels are refused before decoding, the decoded original is freed before JPEG encoding, and JPEG → PDF reads only the header.
- Terminal tab handles are capped at 128.

Next: [13. Testing and releasing](13-testing-and-release.md)
