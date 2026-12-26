# 9. Background workers

Each worker watches one part of the system and reports changes to the UI thread as a `UiEvent`. All follow one pattern:

1. Prefer an **OS notification** to polling. Where polling is unavoidable, use a slow interval and a `ponytail:` comment naming the upgrade path.
2. Keep the **last value sent** and send only on change, so an unchanged world never wakes the UI thread.
3. **Never exit** on failure: fall back, retry later, or go quiet.

| Worker | File | Mechanism | Event |
|---|---|---|---|
| Media | `media.rs` | WinRT events and 250 ms status checks (350 ms without a session) | `Media`, `MediaArt` |
| Privacy | `privacy.rs` | Registry change notifications + 10 s timeout | `Privacy` |
| Mic and speaker | `mic.rs` | Endpoint-volume callbacks and device notifications (60 s timeout) | `MicMute`, `Speaker` |
| Battery | `power.rs` | Power broadcasts plus a power-mode callback (5 min timeout) | `Power` |
| Ports | `ports.rs` | `poll_secs` poll, woken early on demand | `Ports` |
| Resource hogs | `hog.rs` | Rides the port watcher's tick | `Hog` |
| Downloads | `downloads.rs` | `ReadDirectoryChangesW` | `Task`, `DownloadDone`, `TaskGone` |
| Calendar | `calendar.rs` | Store-changed event or the next event's due time (opt-in) | `Calendar` |
| Config | `config.rs` | Directory change notification | `Config`, `ConfigProblem` ([section 11](11-configuration-and-files.md#live-reload)) |
| Pane packs | `packs.rs` | Directory change notification on `panes\` (with subfolders) | `Packs` ([below](#pane-packs-packsrs)) |
| Bluetooth | `bluetooth.rs` | Two WinRT `DeviceWatcher`s; started the first time `[moments] bluetooth` is on | `Bluetooth` |
| Script pane commands | `window/win/scripts.rs`, `scriptpane.rs` | One short-lived thread per run, only while the pane is on screen (plus once at start) | `Script` ([below](#script-panes-and-actions)) |
| Action commands | `window/win/actions.rs`, `scriptpane.rs` | One short-lived thread per click | `ActionDone` |
| Update check | `update.rs` | A 60 s sleep, then once a day | `UpdateOffer`, `Notice` ([section 15](15-updates.md)) |
| Terminal tabs | `tabs.rs` | Command channel | none (answers commands) |
| Thumbnails | `shelf.rs` | One short-lived thread per tile | `Thumb` |
| Place search, forecast | `weather.rs` | One short-lived thread per request, only while the Weather pane is showing | `Places`, `WidePlaces`, `Forecast` |
| Lyrics | `lyrics.rs` | One short-lived thread per song, only with the lyrics page open | `Lyrics` |
| Sleep fade | `sleep.rs` | One thread from the fade's start to the pause (≤ 20 s) | none |

Drop Vault workers and shelf staging are in [section 10](10-shelf-and-drop-vault.md). Also event-driven: the window listens for clipboard changes (`AddClipboardFormatListener` → `WM_CLIPBOARDUPDATE`) to shelve Snipping Tool screenshots, whose short stay and delete-after-paste run on `T_SHOT` ([section 7](07-window-and-input.md#timers)).

## Waiting on WinRT: `winrt::block_on`

Several Windows features (media sessions, OCR, `StorageFile`) are async-only WinRT APIs, and Hytte has no async runtime. `winrt::block_on(future, timeout)` polls the future with a waker that **unparks this thread** when the operation's `Completed` handler fires, then parks (no busy-waiting). On timeout it returns `None`, so a wedged service can't hang a worker. Worker threads only, never the UI thread.

## Media (`media.rs`)

Reads Windows' **System Media Transport Controls** (GSMTC), the data the volume flyout shows.

1. Get the `GlobalSystemMediaTransportControlsSessionManager`, retrying every 5 s until available.
2. Watch both the session list and current session. Subscribe to metadata, playback and timeline changes on the active session.
3. A single-slot channel merges duplicate notifications. Events wake the watcher immediately. Check playback status every 250 ms and look for new sessions every 350 ms when none exists. Unchanged polls skip metadata until the 30 s refresh, or 500 ms when details are missing.
4. On known sessions play and pause go directly to the UI. New sessions allow 90 ms for metadata before showing a temporary playing state. The log records the trigger and milliseconds from the start of the check to UI receipt and first frame submission. It does not measure player or Windows notification delay.
5. A separate worker decodes the cover into a 64 × 64 premultiplied bitmap. Only the latest pending request is retained. The UI checks the app, title, artist and album before accepting a cover.

Transport buttons call `media::control` on a short-lived thread. While a media scene shows, the renderer extrapolates the timeline from `media_stamp` so the bar moves smoothly between the app's infrequent updates.

## Privacy dots (`privacy.rs`)

Windows records camera and microphone use under `HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\{webcam,microphone}`. Each app has a subkey (classic desktop apps one level deeper, under `NonPackaged`). A device is **in use** when an app's `LastUsedTimeStart` is non-zero and `LastUsedTimeStop` is zero.

Windows never writes the stop time for a classic app that crashed or was killed mid-capture, leaving it "in use" for weeks (a badly exited game kept the mic dot lit). So a `NonPackaged` entry counts only while a process with that exe name runs (`privacy::running`, one snapshot per scan).

The worker opens both keys with `KEY_NOTIFY`, arms `RegNotifyChangeKeyValue` (subtree, value changes) on an event per key, and waits on both with a 10 s timeout. On a trigger it re-arms that key, rescans both devices and sends `UiEvent::Privacy(cam, mic, app)` if anything changed. `friendly_name` makes app names (`Microsoft.WindowsCamera_8wekyb3d8bbwe` → `WindowsCamera`, `C:#Program Files#Zoom#bin#Zoom.exe` → `Zoom`). Without the keys it polls every 10 s.

## Microphone mute and speaker volume (`mic.rs`)

"Muted" means **every active capture endpoint** is muted (`IAudioEndpointVolume::GetMute`); toggling mutes all, or unmutes all if all are muted.

The watcher (MTA) creates one `IMMDeviceEnumerator` with an `IMMNotificationClient` (`DeviceChanges`) that wakes it when a device is added, removed or changes state, or the default speaker changes; keeps the activated capture endpoints and the **default render endpoint** (`eRender`, `eConsole`), each subscribed with an `IAudioEndpointVolumeCallback` (`MuteChanges`) so a change made anywhere (hardware key, flyout, Settings, another app) wakes it at once; and blocks on a channel both callbacks feed. On a wake it re-enumerates only if a device changed, reads the cached endpoints, and sends `UiEvent::MicMute` and `UiEvent::Speaker((volume, muted))` (`None` without an output) on change. One toggle notifies every endpoint; the burst folds into one recheck. A 60 s timeout is a safety net, and without device notifications it falls back to re-enumerating every 2 s.

The **Mic** tile calls `mic::toggle`, **Sound** `mic::toggle_speaker`, the bar and wheel `mic::set_volume` (which unmutes above 0). Each returns the new state so the model updates at once; while the bar is dragged `Speaker` events are ignored until release. The ignored test `mic::tests::mute_change_wakes_the_watcher` flips the real mute and checks the callback, not the timeout, reports it (`cargo test -p hytte mic -- --ignored`).

## Battery and power mode (`power.rs`)

`power::read` returns `Option<Battery>` at startup and whenever `power::poke()` is called:

- **Percentage and AC state** from `GetSystemPowerStatus`. No battery (flag 128) or unknown (255) → `None` and no Power pane. On battery, `BatteryLifeTime` gives "3 h 10 min left", rounded to 5 minutes so it doesn't wake the UI every tick.
- **Charge rate (W)** from the battery driver: `IOCTL_BATTERY_QUERY_TAG`, then `IOCTL_BATTERY_QUERY_STATUS`. The device path is found once with SetupDi and cached; a failed query forgets it (battery swapped, driver reloaded); an unknown rate keeps the path and shows no wattage.
- **Power mode** (Saver / Balanced / Performance) from the current user's configured AC or DC mode. Hytte resolves the documented `PowerGetUserConfiguredACPowerMode`, `PowerGetUserConfiguredDCPowerMode`, `PowerSetUserConfiguredACPowerMode` and `PowerSetUserConfiguredDCPowerMode` exports from `powrprof.dll` at runtime, chooses the API for the current power source, and falls back to the older overlay exports on Windows builds that lack them. A failed change is shown as a warning instead of silently ignored.

`poke` comes from the window procedure on `WM_POWERBROADCAST` (`RegisterPowerSettingNotification` for AC/DC source and battery percentage, plus resume) and from a `PowerRegisterForEffectivePowerModeNotifications` callback the worker registers. The 5 min timeout is only a safety net. The charge rate has no notification, so selecting or hover-opening the Power panel calls `power::read` immediately. A battery ↔ AC move makes `Model::set_power` start the plug-in / unplug card ([section 6](06-ui-model.md)).

## Ports (`ports.rs` + `crates/proto/src/ports.rs`)

Windows has no cheap "a socket started listening" event (ETW would be the upgrade), so this polls:

1. `listeners()` calls `GetExtendedTcpTable` for IPv4 and IPv6 listening sockets with pids, keeping only sockets bound to "any" (`0.0.0.0` / `::`) or loopback.
2. `filter()` drops pid 0 / 4, keeps only watched ports (or all with `show_all`), looks up exe names for the **remaining** rows last (it opens the process), drops known system hosts (`svchost.exe`, `lsass.exe`, `msedgewebview2.exe`, ...), removes IPv4/IPv6 duplicates and sorts by port.
3. If the list changed, it walks each port's process up its ancestors (`hytte_proto::sys::ancestors`, one Toolhelp snapshot, ≤ 8 levels) and sends `UiEvent::Ports(ports, ancestors)`. `Model::task_for_port` ties a server to the running task whose pid is the server's own or an ancestor's, so the row shows the task's label and focuses its terminal.
4. It waits on a condvar for `poll_secs` (5 s) while either port or resource monitoring is active. During game mode or with both monitors disabled, the wait has no timeout. Opening the pill, selecting Tasks, completing a kill, editing either monitor's settings, and leaving game mode can wake it on demand.

Before **Open** or **Kill**, the UI re-checks the same pid still listens on that port (`port_alive`), so a stale row is removed instead of killing the wrong process; `hytte_proto::ports::kill` refuses pids 0–4 and its own. The same module powers `hytte ports` and `hytte kill`.

### Resource hogs (`hog.rs`, `[hog]`)

On every port-watcher tick the thread samples every process: a `CreateToolhelp32Snapshot` walk, then `GetProcessTimes` and `K32GetProcessMemoryInfo` (working set). CPU is time used since the last sample over elapsed wall time and core count (100 % = the whole machine); a sample under a second after the previous one (the pill opened and woke the thread) skips CPU as noise. The idle process, System (pid 4), `hytte.exe` and ourselves are exempt.

`Tracker::update` is the pure part: a process must exceed `cpu_pct` for `secs` (defaults 70 % / 30 s) to alert, while memory (`mem_mb`, 4096) alerts at once (a level, not a burst). Each process alerts once; dropping below the limits or exiting forgets it, so a new burst alerts again. The thread sends `UiEvent::Hog`; the window shows the card unless the exe is in `hog_ignore` or another card is up. Set `[hog] enabled = false` to turn it off. A config edit wakes the worker to apply the change.

## Downloads (`downloads.rs`, `[downloads]`)

Browsers write a partial file and rename it when done, so the worker turns folder changes into tasks. It opens the Downloads folder (`FOLDERID_Downloads` or `[downloads] folder`) and blocks in `ReadDirectoryChangesW` (name and size changes): nothing polls. `Machine::feed` follows the renames:

| Browser | Sequence | Result |
|---|---|---|
| Chrome / Edge | `Unconfirmed 123.crdownload` → `name.zip.crdownload` → `name.zip` | A task for the first name that moves to the real name, then **finished** |
| Firefox | `name.mp4.part` → `name.mp4` | A task, then finished |
| Either, cancelled | the partial file is deleted | The task leaves quietly (`TaskGone`) |

Partial suffixes: `.crdownload`, `.part`, `.partial`, `.opdownload`, `.download`. A running download is a task (`source = "download"`) labelled with name and current size (`foo.zip · 12.3 MB`), updated at most every 0.9 s and hidden for its first 1.5 s so a tiny file doesn't flicker. Finishing marks it done and sends `DownloadDone` (card with **Open** and **Shelve**). A partial file whose size hasn't changed for 5 minutes (`DOWNLOAD_STALE`) leaves the list, and returns if it changes again.

## Calendar (`calendar.rs`, `[calendar]`)

Off by default (event titles are private and the pill is on screen). Enabled, the worker asks for the appointment store (`AppointmentManager::RequestStoreAsync`, all calendars, read-only; unpackaged apps get it without a prompt) and reads the next 24 hours. It sleeps on a channel fed by `StoreChanged` and wakes at the latest a minute after the next event starts; a 30 min cap catches a changed clock.

`pick_next` takes the earliest event that is timed (not all-day), not cancelled, titled, and ≤ 2 minutes past its start. `meeting_url` looks in the online-meeting field, the location, then the details; only `https://` links to Teams, Meet, Zoom, Webex or Whereby (host or subdomain) qualify, so lookalike hosts and other schemes never reach the shell. The worker sends `UiEvent::Calendar(Some(event))` only when the next event changes. `Model::set_calendar` arms the heads-up `lead_min` (10) before the start, or at once if past; `Model::expire` includes that deadline in the single timer and `calendar_due` hands the event out once, remembering `(subject, start)`. The card says "starts in N min" / "is starting" / "started N min ago" and offers **Join** with a link.

Two ignored manual tests (`calendar_manual_create`, `calendar_manual_delete`) create and remove a throw-away app calendar: `cargo test -p hytte calendar_manual -- --ignored --nocapture`.

## Windows Terminal tabs (`tabs.rs`)

Focusing a window can't pick a tab, so Hytte remembers tabs with **UI Automation**:

- **`Cmd::Snap(task_id, pid)`**, sent when a task with an owner pid is first seen: the worker finds the terminal window (`proc::terminal_window_for`); if it is Windows Terminal (`CASCADIA_HOSTING_WINDOW_CLASS`) it stores the **selected** `TabItem` under the task id (the user just pressed Enter there).
- **`Cmd::Select(task_id)`**, sent after a click focuses the terminal: selects the stored tab via `SelectionItemPattern`.

UIA calls are cross-process and slow, so they run on this dedicated thread. At most 128 tabs are remembered (cleared when full). Other terminals, or any failure, just focus the window.

## Shelf thumbnails

For each visible shelf tile without one, `Ui::request_thumbs` starts a short-lived thread calling `shelf::thumbnail(path)`: the shell's `IShellItemImageFactory` (Explorer's thumbnails or the file-type icon) at 64 × 64, fixing bitmaps with no alpha and centring in the tile, then `UiEvent::Thumb`. Each item is requested at most once.

## Weather, lyrics and fetching (`net.rs`)

`net::fetch(url, out, secs, max_bytes)` runs System32's `curl.exe` by absolute path (no HTTP stack is linked), HTTPS only in release builds, with a User-Agent of `hytte/<version>`; the updater, the weather and the lyrics all use it. `net::encode` percent-encodes query values as UTF-8.

**Weather** uses Open-Meteo's geocoding and forecast endpoints (free for non-commercial use, CC BY 4.0, which is why the pane credits it). Nothing runs while the pane is closed. **The wider place search** uses OpenStreetMap's Nominatim (`weather::fetch_wide`, ODbL, credited under its results). Its usage policy forbids search-as-you-type, so it runs only when the user clicks or presses Enter on the "search more widely" row, which appears two seconds after Open-Meteo found nothing; answers are cached for the session, and the User-Agent names the app. **Lyrics** use lrclib.net: `/api/get` with title, artist, album and length, then with title and artist alone, then `/api/search`. A 404 is "no such song"; any other failure is "can't reach".

## Ask (`ollama.rs`, `[ai]`)

Talks to the user's own Ollama, only when `[ai] enabled`. `ollama::host_ok` accepts only loopback (`127.0.0.1`, `localhost`, `[::1]`, optional port), checked before every request. Requests go through System32's `curl.exe` like `net.rs`, but with `--proto =http` (it is loopback), `--noproxy *` (a proxy must never see the text) and the body on stdin (`--data-binary @-`), so a question never appears in a process list. `ollama::ask` streams `/api/chat` (`think: false`, `num_predict`, `keep_alive`): curl's stdout is read on a small thread and sent down a channel; the caller polls it with a 50 ms timeout, so a cancel flag kills curl within that. Each piece becomes `UiEvent::AiText`, the end `UiEvent::AiDone`. `ollama::check` (version, then tags) gives the pane's status when it opens; `ollama::pull` streams `/api/pull`, and `PullBar` follows the biggest layer. Each request is one thread (`eco_thread`); only one answer runs at a time (a new one cancels the old). Nothing runs while Ask is off.

**Start Ollama.** When a look finds nothing listening, the same thread sends `UiEvent::OllamaInstalled(ollama::launch().is_some())`. `find_launch` looks in `%LOCALAPPDATA%\Programs\Ollama` (the installer's folder) and then the absolute folders of `PATH`: the tray app (`ollama app.exe`) wins over the bare command (`ollama.exe`, run as `ollama serve` with no window). The pane's button (`Action::AskStart`, `Ui::ask_start`) sets `Status::Starting` and starts one thread that launches it, calls `wait_up` (a `version` look every 0.5 s, 60 at most: a cold start took 12 s when measured) and then probes as usual, or reports "Ollama didn't start". The thread ends either way; nothing polls afterwards. It is started through the shell (`ShellExecuteW`), not `Command`: a child process inherits Hytte's open handles and would keep them after Hytte exits (the live test hung on exactly that). Ollama's tray app opens its own window when started; it ignores a hidden start. Hytte never stops Ollama and never starts it without the click. Not installed: the button opens `ollama.com/download`.

## The sleep fade (`sleep.rs`)

The thread initialises COM, finds the player's audio session (`pick_exe` over `mic::apps`), reads its volume with `mic::app_volume`, writes `sleep-restore.txt`, steps the volume down once a second, pauses the player (`media::Cmd::Pause`, `TryPauseAsync`: it never starts playback), waits a moment and puts the volume back. `sleep::cancel` stops it and restores the volume at once. The ignored tests `manual_sessions` and `manual_fade` try it on a real player.

## Do Not Disturb (`dnd.rs`)

A Focus session writes `NOC_GLOBAL_SETTING_TOASTS_ENABLED = 0` under `HKCU\Software\Microsoft\Windows\CurrentVersion\Notifications\Settings` and reads it back. Microsoft's own `FocusSessionManager.TryStartFocusSession` needs a Limited Access Feature token, so it isn't used. The value is undocumented; tested on Windows 11 26H2, where it writes, reads back and restores, but a screenshot test could not show a toast banner being suppressed (the control run with the switch off showed none either), so the visible effect is confirmed by hand. `dnd-restore.txt` holds the earlier value while a session runs.

## Pane packs (`packs.rs`)

A pack is `%APPDATA%\Hytte\panes\<folder>\pane.toml`: a custom pane and its actions, shared as a folder ([section 17](17-writing-panes.md)). The watcher thread is `packs::spawn_watcher`:

1. It creates the `panes` folder if it is missing and scans it once on the calling thread, sending the first `UiEvent::Packs(Vec<Pack>)` before the window exists.
2. A second thread blocks in `WaitForSingleObject` on a `FindFirstChangeNotificationW` handle for the folder **and its subfolders**, watching file names, last-write times and, since 1.9.3, **directory names**: deleting a pack's folder (to the Recycle Bin it is a rename) touches no file, and used to leave the pane until a restart.
3. On a notification it sleeps 300 ms (editors and copies arrive in bursts), re-arms with `FindNextChangeNotification`, scans again and sends `Packs` only if the result differs from the last one. No change, no wake-up.

`scan()` reads every direct subfolder that has a `pane.toml`, sorted by folder name (lower case). For each it takes the stored answer from `pack-answers\` (`<folder>.approved` or `<folder>.ignored`, holding the FNV-1a hash of the file) and `parse` gives the pack a `State`: `Approved` (the answer is a Run for this hash), `Ignored`, `Pending` (no answer, or the file changed) or `Bad(reason)`. Answers live outside the pack on purpose: a downloaded pack cannot arrive approved.

On `UiEvent::Packs` the window layer (`Ui::refresh_panes`) turns the approved packs into panes with `packs::effective`: the `[[script_pane]]`s first, then approved packs in folder order while there are fewer than 12 panes and the tab name is free; and every action: `[[action]]`s plus each approved pack's, named `<prefix>-<name>`. It applies them to the model, tells the Settings window the new names, and calls `carry_slot_settings`. That compares the names in the slots with those saved in `pane-slots.json` and, when they differ, moves each pane's switch (`[panes] scriptN`) and place in `[panes] order` with its name (`packs::remap_slots`), writing the changed keys with `config::set` and `set_text`. `ask_packs` then puts a card (Run / Ignore / Open) up for each Pending pack, or an error card for a Bad one, once per session for each version of the file. `ChipAction::PackAnswer` stores the answer through `packs::answer` and rescans.

## Script panes and actions

`window/win/scripts.rs` (`Ui::script_refresh`) starts a pane's command when it is due, but only for the pane on screen, plus every pane once at start; the `T_SCRIPT` timer is armed for the next run of the shown pane, and nothing runs while paused or in game mode. Each run is a short-lived thread (at EcoQoS) that calls `scriptpane::run_in` and sends `UiEvent::Script(name, Run)`. The thread catches a panic and still sends an error result (`Hytte hit an error running it`), because only `script_done` clears the pane's `busy` flag; before 1.9.3 a crash there left the pane unable to run until restart.

`scriptpane::run_with` is the runner for both panes and actions: `cmd /d /s /c "<command>"`, hidden, stdin null, in the pack's folder or the home folder, `HYTTE_ARG` always set. The child goes into a Job object with `KILL_ON_JOB_CLOSE`; two reader threads take up to 64 KB of stdout and stderr so a chatty script cannot stall; a 50 ms loop watches `try_wait` until the limit (10 s for panes, the action's `timeout` for actions), then `TerminateJobObject` ends the whole tree. The output shown is stdout, or stderr when stdout is empty, parsed as `{"rows": ...}` JSON or cleaned as text. A known limit, marked `ponytail:` in the code: the child is put in the job just after it starts, so a grandchild spawned in that first instant escapes the time limit.

An action click (`Ui::run_named`) goes through the confirm step and the busy check in the model (`press_action`), runs the same way on its own thread, and comes back as `UiEvent::ActionDone(key, Run)`, which clears the busy flag and shows the result card.

## Adding a worker

See [section 14](14-how-to-recipes.md#add-a-background-worker): spawn it in `main.rs`, give it a `Sender<UiEvent>`, send only on change, prefer notifications, handle the event in `Ui::handle_events`.

Next: [10. Shelf and Drop Vault](10-shelf-and-drop-vault.md)
