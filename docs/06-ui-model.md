# 6. The UI model

`crates/hytte/src/ui_state/` decides *what* the pill shows. It is plain Rust with no Win32 calls, so almost all of it is unit-tested. The window layer ([section 7](07-window-and-input.md)) feeds it events and ticks; the renderer ([section 8](08-rendering-and-animation.md)) reads it to draw.

Parts: **`UiEvent`** (worker → UI messages), **`Model`** (what the pill knows), **`Anim`** (animation state).

The module is split by what each file owns. `Model` and `UiEvent` are in `mod.rs`; every other file adds an `impl Model` block and its own types, and `mod.rs` re-exports them, so `crate::ui_state::X` paths didn't change.

| File | Holds |
|---|---|
| `mod.rs` | `UiEvent`, the `Model` struct, shared constants, `Awake`, `Nudge`; `expire`, `set_idle`, `set_power`, `peek`, `apply_panes`. |
| `actions.rs` | Named actions (`[[action]]`): `split_action` (a card button `Label:name`), `action_key`, `Press` and `press_action` (the confirm step), `action_card` (the result card). |
| `agents.rs`, `day.rs` | The Agents pane's layout and details; the "Today" line's `DayStats`. |
| `scene.rs` | `Scene`, `Panel`, `Bubble`; which pane shows (`panels`, `panel`, `scene`, `forced`), `size`, `glow`, `ambient`. |
| `cards.rs` | `Chip`, `Card`, `ChipAction`, `Tone`, `Held`; `card`, `show_card`, `dismiss_chip`, the ask click guard. |
| `tasks.rs` | `TaskView`; `apply_task`, `upsert`, `rows`, `set_ports`, server rows, `AGENT_CLIS`. |
| `media.rs` | `MediaInfo`, `ArtBitmap`, `LyricState`; media, lyrics, sleep timer. |
| `notes.rs` | `Field`; the Notes and To-do lists and their text fields. |
| `weather.rs` | the forecast and the place chooser. |
| `ask.rs` | `Reply` (streamed text and its scroll), `AskView`, `AiCard`, `AiKind`, `AiSource`, `AiJob`, `Warm`, `Tight`; the Ask pane and the AI card: `begin_ask`, `begin_ai`, `ai_text`, `ai_done`, the load, unload and memory check (`begin_warm`, `begin_unload`, `fits`, `run_anyway`), `plain` (markdown marks removed). The wrapped height of the text comes from the renderer; the window layer stores it in `Reply::text_h` before the pill's size is worked out. |
| `script.rs` | `ScriptView`; custom panes: `apply_scripts`, `script_text`, `script_done`, `scripts_due`, the row and footer geometry, `scope_actions` / `scope_buttons` ([section 17](17-writing-panes.md)). |
| `shelf.rs`, `timer.rs` | shelf paging; the timer and calendar heads-up. |
| `anim.rs` | `Anim` (springs), `Swipe`. |
| `tests/` | the tests, by topic, with shared builders in `tests/mod.rs`. |

Private helpers are `pub(super)`, visible across these files and nowhere else.

## `UiEvent`

| Variant | Sent by | Effect |
|---|---|---|
| `Task(TaskUpdate)` | task registry (via bridge) | `Model::apply_task` ([section 4](04-ipc-protocol.md)) |
| `Media(Option<MediaInfo>)`, `MediaArt(Option<Arc<ArtBitmap>>)` | media watcher | Set or clear `media`; art bumps `art_gen` so the renderer re-uploads. |
| `Privacy(cam, mic, app)`, `MicMute(bool)` | privacy / mic watchers | Camera and mic dots; the red lock. |
| `Speaker(Option<(f32, bool)>)` | mic watcher | Default speaker volume and mute; `None` without an output. Ignored while the volume bar is dragged. |
| `Power(Option<Battery>)` | power watcher | `set_power`: Power pane, plug-in / unplug card. |
| `Ports(Vec<PortInfo>, HashMap<pid, ancestors>)` | port watcher | `set_ports`; ancestors let `task_for_port` tie a server to the task that started it. Cancels an armed **Kill?** if the port is gone. |
| `ShelfAdd(DropJob)`, `ShelfStaged(Vec<ShelfItem>)`, `Screenshot(ShelfItem)`, `Thumb(id, bitmap)` | OLE drop target and shelf workers | Staging, inserting, saving and peeking the Shelf for 5 s; screenshots also get their short stay ([section 10](10-shelf-and-drop-vault.md#screenshots)). |
| `DropDone(DropResult)`, `SetClipboard(String)` | Drop Vault worker | Result chip; clipboard text (only the UI thread owns the clipboard window). |
| `Hog(Alert)` | port watcher tick | Warning card, unless the exe is muted or another card shows. |
| `DownloadDone { name, path }`, `TaskGone(id)` | downloads watcher | "Finished downloading" card with Open / Shelve; `remove_task` for a cancelled download. |
| `Calendar(Option<NextEvent>)` | calendar watcher | `set_calendar`: arms the heads-up. |
| `DragEnter` / `DragLeave` | OLE drop target | `drop_over`: the purple drop zone. |
| `AiText(seq, card, text)`, `AiDone(seq, card, result)` | Ask worker (`ollama::ask`) | A piece of an answer, and its end. A piece for a request that was replaced (`ai_seq`) is dropped. |
| `Ollama(Status)`, `ModelSize(Size)`, `Pull(Pull)`, `PullDone(result)` | Ask workers | What a look at Ollama found, the model's size and whether it is loaded (for the memory check); progress and end of a model download. |
| `Warm(result)`, `Unload(result)` | Ask workers | The model was loaded or freed ahead of a question. |
| `Places(seq, query, result)`, `Forecast(result)` | weather workers | `places_result` (dropped if the field no longer holds `query`, or `seq` is old), `forecast_result` (dropped for a place since changed). |
| `WidePlaces(seq, query, result)` | wider place search | `wide_result`: kept in a small session cache; dropped if the field changed. |
| `Lyrics(key, result)` | lyrics worker | `lyrics_result`: cached; shown only if `key` is still the song on screen. |
| `Config(Box<Config>)`, `ConfigProblem(String)` | config watcher, startup | `Ui::apply_config` ([section 11](11-configuration-and-files.md#live-reload)); a warning card that opens the file. |
| `Ask { id, summary, reply }` | pipe listener | An agent's permission question: queued, answered through `reply` ([section 4](04-ipc-protocol.md#asking-the-human-ask-and-answer)). Dropped while paused or in game mode. |
| `Cmd(Cmd, Option<Sender<String>>)` | pipe listener | A script's request: `notify`, `card`, `shelf_add`, `pane_set`, `note_add`, `todo_add` (`Ui::run_cmd`). The sender is for a waited-on card's pressed label. |
| `Script(name, Run)` | a script pane's command thread | `Model::script_done`: the pane's text or rows, and its footer problem. |
| `ActionDone(key, Run)` | an action's thread | `action_finished`, then the result card. `key` is the action name plus its arg. |
| `Packs(Vec<Pack>)` | the pack watcher | `Ui::refresh_panes` (the effective panes and actions), then a card for each pack waiting for an answer. |
| `ShelfCopied(Vec<PathBuf>)` | clipboard listener | Files copied in Explorer, shelved by reference (`[shelf] shelve_copied`). |
| `Bluetooth { name, battery }` | Bluetooth watcher | A "connected" card. |
| `UpdateOffer { tag, note }`, `Notice(text, tone)` | update checker and installer | The update card; a one-line news card. |
| `Ollama`, `OllamaInstalled`, `ModelSize`, `Pull`, `PullDone`, `Warm`, `Unload` | Ask workers | The Ask pane's state ([section 9](09-workers.md#ask-ollamars-ai)). |

## `Model`: the state

| Group | Fields |
|---|---|
| Tasks | `tasks: Vec<TaskView>`, `ignore`, `task_first` and `task_rows` (`[general] task_rows`, 0 = 4): `rows()` shows that many, the wheel scrolls (`scroll_tasks`), `rows_hidden()` counts those above and below |
| Media | `media`, `media_stamp` (extrapolates the timeline), `art`, `art_gen` |
| System | `cam`, `mic`, `privacy_app`, `mic_muted`, `speaker`, `awake` (`Off`, `Until(instant)`, `On`), `power`, `charge_since` |
| Servers | `ports`, `port_parents`, `kill_armed: Option<(port, until)>` |
| Shelf | `shelf`, `shelf_sel`, `shelf_off`; `shelf_page()` returns the `SHELF_VISIBLE` (5) in view, clamped so removals leave no gap |
| Navigation | `selected: Option<Panel>`, `peek_until`, `force_until`, `drop_over` |
| Results | `chip`, `chip_armed`, `hog_ignore` (exes muted this session) |
| Calendar / Timer | `calendar`, `calendar_seen`; `timer`, `timer_panel`, `timer_min`, `timer_done`, `timer_last`, `timer_break`, `focus_done`, `rounds` |
| Look | `art_accent`, `adaptive_glow`, `glow_gain`, `body_alpha` |
| Clock | `now`: last time the model advanced; visibility rules compare against it |
| Notes and to-do | `jot` (the `jot::Store`), `jot_dirty` (the window layer saves), `typing: Option<Field>`, `note_edit` / `todo_edit` / `place_edit` (`textedit::TextEdit`), `note_keep`, `jot_edit` (an existing item being edited), `jot_undo`, `jot_first` |
| Weather | `weather_place`, `forecast`, `weather_busy` / `weather_err` / `weather_retry`, `choosing`, `places`, `place_sel`, `places_busy` / `places_err` / `places_for`, `imperial` |
| Focus and breaks | `held` (`Held` counts), `focus_summary`, `nudge` (`Nudge { kind, since }`); `holding()` is true while a Focus timer exists (paused too) |
| Media extras | `sleep`, `sleep_open`, `lyrics_open`, `lyrics_on`, `lyrics_still` (`[media] lyrics_live` off), `lyric_key`, `lyric_state`, `lyric_cache` (last 20), `lyric_first` |
| Look | `skin` (`skin::Skin`), `panes` (`[panes]`) |
| Custom panes and actions | `scripts: Vec<ScriptView>` (by slot), `action_names`, `armed_action` (the one action waiting for its second click, with its deadline), `running_actions` |
| Cards | `chip`, `cards` (the waiting queue), `card_seq`, `chip_armed` |

`TaskView` is a task's display form: label, event, progress, stderr lines, pid, `attention` message, `source`, `cwd` (a `run` / `shell` task with a folder is `rerunnable()`), and instants `started`, `changed`, `visible_after`.

## Panels

`Model::panels()` lists panels with content, then sorts them by `[panes] order`:

| Panel | Shown when |
|---|---|
| **Shelf** | `[panes] shelf` and the shelf holds an item, or the clipboard history has clips |
| **Media** | `[panes] media` and a media session exists |
| **Home** | always (quick controls for mic, sound, keep-awake, volume and brightness, plus entry points for Search, Projects and Inbox) |
| **Notes**, **To-do**, **Weather** | their switch (`notes` and `todo` default off) |
| **Ask** | `[ai] enabled` and `[panes] ask` |
| **Tasks** | `[panes] tasks` and a visible terminal task or a listening server (servers show as **SERVERS**) |
| **Agents** | at least one agent row is visible (`agent_count() > 0`); the switch `[panes] agents` decides which pane the agent rows live in (below) |
| **Timer** | `[panes] timer` and a timer exists |
| **Power** | `[panes] power` and a battery |
| **Script(i)** | custom pane `i` exists (`scripts.len()`) and its switch `[panes] script<i+1>` is on |

The switches are `media`, `shelf`, `tasks`, `agents`, `timer`, `power`, `notes`, `todo`, `weather`, `ask` and `script1` to `script12`. `Panel::arranged` applies `[panes] order` (panes the list does not name keep their usual place after those it does: the order of `Panel::ALL`). `move_pane` rewrites the order for the arrows in the settings window. `Panel::key()` is the name used in `[panes]` and `order` (`script3` for `Script(2)`); `Panel::saved_name` is what `panel.txt` stores.

**Which rows show where** (`Model::visible`): a task is visible only where its pane is on. An agent task (`source = "agent"`) shows when `[panes] agents` **or** `[panes] tasks` is on (in the Agents pane, or in Tasks when Agents is off); a `run` or `shell` task needs `[panes] tasks`; downloads and other sources always (they have their own switch). With Terminal tasks and Coding agents both off, an agent shows nowhere: not in a pane, the compact pill or its count (this was a bug before 1.9.3). `rows()` (Tasks) leaves out the rows `in_agents` claims, `visible_count()` counts every visible row.

- `panel()` is the selected panel if it still exists, else what the collapsed pill shows (Tasks if a task is visible, Media if music plays), else Home, else the first panel left when those are switched off. Attention wins: a task that needs input or finishes `peek`s its pane, which selects it.
- `tabs()` is true with more than one panel. The selected panel expands into a named tab and its neighbours stay as icons; hovering an icon reveals its name. `step_panel(dir)` moves with wrap-around (sideways scroll, mouse wheel).

## Choosing the scene

The window sets `Model::browsing` during an explicit pill interaction. Ordinary cards stay out of the way while browsing. The Inbox gets the task and download outcomes independently of whether a peek or a card was shown. Live approvals and timer alarms keep their existing priority and deadlines.

Home opens Inbox, Projects and Search directly. Inbox keeps a bounded queue of summaries and resolves actions against live model state. Projects derives its rows from tracked working directories and server ownership. Search matches fixed actions and available panes, then validates the displayed selection before dispatch.

`Model::scene(hover, suppressed)` returns one `Scene`; the **first match** wins:

| # | Condition | Scene |
|---|---|---|
| 1 | Fullscreen suppression on, pointer off the pill, nothing forcing visibility | `Sentinel` |
| 2 | The pill is being placed along the top edge (`placing`) | `Place` (the drag card) |
| 3 | Dragging over the pill (`drop_over`) | `ExpDrop` |
| 4 | A card (chip) exists | `ExpChip` |
| 5 | An Explain / Summarise / Shorten answer exists and `[ai]` is on | `ExpAi` |
| 6 | Timer just finished (`timer_done`) | `ExpTimerDone` |
| 7 | Timer setup card open (`timer_panel`) | `ExpTimer` |
| 8 | A break reminder is up (`nudge`), hovered or not | `ExpNudge` |
| 9 | Hovered, or peeking (`now < peek_until`) | the expanded scene for `panel()` (`ExpTasks`, `ExpAgents`, `ExpMedia`, `ExpShelf`, `ExpHome`, `ExpTimer`, `ExpPower`, `ExpNotes`, `ExpTodo`, `ExpWeather`, `ExpAsk`, `ExpScript(slot)`) |
| 10 | Charger plugged / unplugged < 3 s ago (`charge_since`, `charge_in`) | `ExpCharge` |
| 11 | A visible task | `CompactTask` |
| 12 | Media **playing** | `CompactMedia` |
| 13 | otherwise | `Idle` |

**Forced visibility.** `Model::forced()` is true during a drag over the pill, while the timer-finished card or an Allow / Deny chip is up, or until `force_until` (5 s after a drop; `[agent] peek_secs` after `NeedsInput`). These stay visible over fullscreen (thin line or hide mode); game mode still hides everything ([section 7](07-window-and-input.md#fullscreen-suppression)).

**Peeking.** `Model::peek(panel, until)` selects a panel and opens the pill until `until`. Used for agent `NeedsInput` (6 s), items landing on the shelf (5 s), a tracked task finishing or failing (`[general] finish_peek_secs`, 3 s, 0 = off; Tasks opens unless a shell command was too short to show) and a sideways scroll on a collapsed pill (3 s).

## Size and glow

`Model::size(scene)` gives the target size in logical px; springs animate to it.

| Scene | Width × height |
|---|---|
| `Sentinel` | 96 × 2.5 |
| `Idle` | 120 × 24; 150 with privacy dots; 64 + 58 per chip (+34 with dots) for port / shelf chips; +26 with the mic lock |
| `CompactTask` / `CompactMedia` | 292 × 32 / 240 × 32 |
| `ExpTasks` | 380 × (22 + 34 per row shown (≤ `task_rows`, 4), +16 for the "N more · scroll" line, +20 per waiting row, +14 per output line, + stderr box for the first failure, + servers: 26 + 36 per server, ≤ 5), capped at 290 plus 34 per row beyond 4 |
| `ExpAgents` | 380 × `agents_layout().height`, capped at 290 plus 50 per row beyond 4 |
| `ExpMedia` / `ExpHome` / `ExpPower` | 380 × 136 / 130 / 112 (Home +4 + 28 per app row while the per-app list is open; one row says "no apps") |
| `ExpShelf` | 380 × (`shelf_tiles_h()`: 118, or 136 and more with a tile selected; plus `clips_h()` for the clipboard history; 10 more when the shelf is empty) |
| `ExpTimer` | 380 × 85 running, 150 setup card |
| `ExpDrop` / `ExpChip` / `ExpTimerDone` | 380 × 116 / 96 (80 for a one-line card, +16 with a `note`) / 114 (134 with a focus summary) |
| `ExpCharge` / `ExpNudge` / `Place` | 300 × 52 / 360 × 56 / 340 × 78 (none of them has the tab strip) |
| `ExpNotes` / `ExpTodo` | 380 × `jot_h()`: 12 + 34 field + 8 + 30 per row shown (1 to 4, plus one for the Undo row) + 8; the wheel scrolls longer lists (`JOT_ROWS` = 4) |
| `ExpWeather` | 380 × `weather_h()`: 148 with a forecast, 120 while loading, `38 + 34 + 4 + 28 × suggestions + 8` for the place chooser (one more row while "search more widely" is offered, 16 more under OpenStreetMap results) |
| `ExpAsk` / `ExpAi` | 380 × `ask_h()` (field, answer box, footer) / `ai_card_h()` (the card grows with the answer, then scrolls) |
| `ExpScript(slot)` | 380 × `script_h(slot)`: the footer's position (`script_footer_y`: text lines at 18 px or rows at 26 px, +5 with a progress bar, +30 with buttons) + 28 |

The panes that show the tab strip (every `Exp*` pane except the cards, charge and nudge scenes) get `TAB_H` (24 px) more when there is more than one panel. In keyboard mode `KB_HINT_H` (20 px) is added to every scene that shows the hint line.

`Model::glow(scene)`:

| Situation | Glow |
|---|---|
| Mic muted (Idle / CompactMedia / Home / Media) | red, strong |
| Task waiting for input | amber, full |
| Task failed / done / running / lost | red / green / blue / grey |
| Drop zone | purple, full |
| Shelf, result chip | purple, half |
| Timer panel / timer finished | blue, faint / green |
| Charger plugged in / unplugged | green / amber |
| Power | green plugged in, red ≤ 20 %, else white faint |
| Media, Home, Tasks with only servers | white, faint (or the skin's glow colour: any scene whose colour would be white takes `Skin::glow`) |
| Weather with a forecast | follows the sky (`sky_glow`): warm for a sunny day, indigo for a clear night, blue for rain, white-blue for snow, purple for thunder |
| Break reminder | blue (eyes), cyan (water), green (stretch) |
| Idle, Sentinel | none |

## Timed behaviour: `expire`

Instead of periodic checks, `Model::expire(now)` removes everything due and returns the **earliest future deadline** (including tasks still hidden by `visible_after`):

| What | Hold |
|---|---|
| `Done` task / `Lost` task | 3 s (`SUCCESS_HOLD`) / 5 s (`LOST_HOLD`); while the user is away, until they're back, then the hold from their first input |
| Card (chip) | its own `hold`: 10 s (`CHIP_HOLD`), 20 s resource-hog, 60 s calendar and pane-pack approval |
| Armed **Kill?** (chip or port), armed **Sure?** (a script pane row, button or card action) | 3 s (`KILL_CONFIRM`) |
| Timer-finished card and alarm | 2 min (`TIMER_DONE_HOLD`) |
| Keep-awake for an hour | `Awake::Until` its end (`AWAKE_FOR`) |
| Plug-in / unplug card | 3 s (`CHARGE_HOLD`) |
| Peek, forced visibility | their own deadline |
| Break reminder | its kind's hold: 10 s, eyes 20 s (`breaks::Kind::hold`) |
| Undo after a delete | 6 s (`UNDO_HOLD`) |
| A temporary note, a ticked to-do | their wall-clock deadline (`jot::Store::next_deadline`, converted to an `Instant`) |
| Sleep timer | the start of its fade, its stop, and the next minute of its label (`Sleep::deadlines`) |

"Away" is no input anywhere for 60 s (`AWAY_AFTER`); the window layer feeds `GetLastInputInfo` through `Model::set_idle` before each `expire`. While a finished row is held and the user is away, the deadline is a 5 s poll (`AWAY_POLL`), the only way to notice their return without a hook.

The window layer arms one Win32 timer (`T_EXPIRE`) for exactly that instant and calls `expire` again when it fires, so the UI thread wakes only when something is due.

`Model::finish_timer` handles the countdown reaching zero: it moves to `timer_done` (and `timer_last`, for "25 min focus · ended 14:35") and the window layer picks the next break length. The finished card is forced visible over fullscreen (not game mode) for `TIMER_DONE_HOLD`, and with `[timer] sound` the alarm loops that long: `Ui::after_model_change` starts and stops it (`timer::ring`) whenever `timer_done` appears or goes (**Stop alarm**, a new timer, **+5 min**, or the hold ending).

## Rows, the primary task, and ambient motion

- `rows()` lists visible tasks: waiting, failed, running, then the rest; newest first within a group; truncated to 4. The Tasks panel draws exactly these.
- `primary()` is the first row (computed without building the list: it runs several times per frame); the compact pill shows it. `visible_count()` drives the count badge.
- `ambient(scene, now)` answers "does anything need continuous frames?": true for a running or waiting task, a failed task whose red pulse is fading (8 s, `FAIL_PULSE`), breathing privacy dots in an expanded scene, a drag over the pill, the plug-in card, the timer-finished card (its bell swings while the alarm rings), an eye-break card (its ring counts 20 s down), or playing media in a media scene (the lyrics page fades each new line in by the same frames). Always false for `Sentinel`. See [section 8](08-rendering-and-animation.md).

## `Anim`: animation state

| Field | Animates |
|---|---|
| `rect` (`RectSpring`) | Pill size. Expanding: lively with slight overshoot (`motion::GROW`); collapsing: slower, critically damped (`SHRINK`). |
| `glow` + `glow_rgb` | Glow strength, and its colour, which blends to a new one with the same feel (it snaps while the glow is unseen). |
| `layers` | Every scene on screen, oldest first: each a `Layer` with its own opacity and x / y offset springs. |
| `scene`, `prev` | The scene showing, and the one shown before it. |
| `hover` | Slight brightening under the pointer. |
| `vis` | Whole-window opacity, for hide and pause fades. |
| `t` | Animation seconds for spinners and pulses. |
| `reduce` | Windows "Animation effects" off: springs snap. |

`Anim::set_scene(scene, size, glow)` runs on every layout. On a scene change the current scene's layer is pointed at gone (opacity 0, drifting 4 px up, or 16 px away from the page being turned to, `motion::EXIT`), and the new scene's layer at shown (`ENTER`). If the new scene still has a layer on its way out, that layer is reused from where it is, so going back mid-change continues instead of popping; otherwise a fresh layer starts transparent, 6 px low or 16 px to the side it was paged from. At most `MAX_LAYERS` (3) are kept; a fourth change drops the faintest. A layer that has finished leaving is removed in `step`. `content()` and `out()` read the current and previous scene's opacity (the tab strip uses them); `shown()` lists what to draw, back to front, and is what the renderer draws and the continuity test measures. `Anim::step(dt)` advances every spring and reports whether anything still moves.

Every spring's feel comes from `animation::motion`: `GROW`, `SHRINK`, `ENTER`, `EXIT`, `QUICK` (pointer responses), `FADE` (the whole pill), `GLIDE` (values, scrolling, the glow), `DIM` (the idle dim) and `POP` (the bubble, a released press).

## Cards (chips)

`Chip` is the single card scene (`ExpChip`, 380 × 96, or 80 for a one-line summary) that every "something happened" feature reuses, so a new alert needs no new scene.

| Field | Meaning |
|---|---|
| `summary` | The sentence (≤ two lines). |
| `open`, `copy` | The classic **Open** / **Copy** buttons (Drop Vault results). |
| `extra` | More `(label, ChipAction)` buttons, before **Dismiss**. |
| `hold` | How long it stays (default 10 s). |
| `tone` | Icon: `Done` (purple tick), `Warn` (amber `!`), `Info` (blue `i`), `Error` (red, a live card's `error` icon). |
| `prio`, `key`, `note` | Urgency in the queue, a key that replaces a card already showing or waiting, and a quiet line under the text. |

`ChipAction` values: `OpenUrl` (only `http` / `https` reach the shell), `Shelve(path)` (normal `ShelfAdd` path), `KillPid(pid, exe)` (first click arms it: label **Kill?**, button red 3 s; the second terminates via `hytte_proto::ports::kill`, which refuses pid 0, 4, itself, and a pid that no longer belongs to `exe`), `IgnoreExe(name)` (adds to `hog_ignore`), `InstallUpdate` / `UpdateLater(tag)` ([section 15](15-updates.md)), `Answer(id, allow)` (agent ask; clicks within 400 ms of appearing are ignored, `ask_click_ready`), `Card(id, label)` (a live card's button, sent to a waiting script), `Action(name)` (a card button `Label:name` runs an `[[action]]`), `PackAnswer(folder, hash, run)` (Run / Ignore for a pane pack: the answer is for the hash that was shown), and `Welcome(step)` / `WelcomeSkip`.

| Feature | Card | Buttons |
|---|---|---|
| Drop Vault, server **Stop** | Result | Open, Copy, Dismiss |
| Resource hog (`hog.rs`, `[hog]`) | Warn: "`node.exe` has used 92% CPU for 30 s" / "is using 5.2 GB of memory" | Kill (confirmed), Ignore, Dismiss |
| Downloads (`downloads.rs`) | "`file.zip` finished downloading" | Open, Shelve, Dismiss |
| Calendar (`calendar.rs`) | Info: "Design review starts in 9 min" | Join (with a link), Dismiss |

A new card never replaces one that is showing: an alert arriving meanwhile is dropped (its watcher has already counted it as reported).

## Bubbles

`Model::bubble(scene)` decides whether a second activity splits off beside a **compact** scene as a small pill:

| Beside | Bubble | Shows |
|---|---|---|
| `CompactTask` or `CompactMedia`, timer running | `Bubble::Timer` | Remaining time as a clock (red under a minute) |
| `CompactTask`, music playing, no timer | `Bubble::Media` | The album art |

Expanded scenes show these as panels, so no bubble. The bubble is part of the hover area (`pill_contains`, `bubble_hit`; position from `Bubble::x`, shared with the renderer): hovering it opens the pill on **its** pane (`Bubble::panel`). While the pane is up both the compact pill's and the bubble's spots are kept (`BubbleZone`); otherwise leaving the bubble's spot would close the pane, bring the bubble back under the pointer, and reopen it. Gliding along the top strip between bubble and pill switches panes (`follow_spot`; entering from below changes nothing, so the pane's buttons are safe). The previous panel is restored when the pane closes. Layout passes the answer to `Anim::set_bubble`, which springs `bubble` (0.72 / 0.34 s, a little overshoot) to 1 or 0; `bubble_kind` remembers the last kind so a retracting bubble still draws; `bubble_room()` is the extra width (`BUBBLE_ROOM`, 72 px) the crop and window region need while any is out.

## Paging, squash and other motion

- `Anim::nav` is the paging direction (+1 / -1), set by sideways scroll, tab strip and keyboard just before layout. `set_scene` moves it to `slide` and picks the layers' offsets from it: the new scene slides in from that side, the old one out the other, instead of the vertical drift; a change nobody paged for (a peek) keeps the drift. `after_model_change` clears `nav`.
- `Anim::squash` kicks the size springs (width +160, height −110 px/s) when items land on the shelf or a Drop Vault result arrives; nothing under reduced motion.
- `glow_gain` is `General::glow_gain()` (`glow_strength` while `[general] glow` is on, else 0), applied to the border glow in `render.rs`; `TaskView::line` / `shows_line` carry a running task's output ticker, and `LINE_H` (14 px) is the row height it adds in `size(ExpTasks)`.

## Per-app volume

The ▾ on the Home volume bar (`Action::ToggleApps`) sets `apps_open` and fills `Model::apps` from `mic::apps()`: the default speaker's audio sessions (`IAudioSessionManager2`), without system sounds, expired sessions, or apps that neither play nor have a visible window (audio consoles, wallpaper engines holding a session; `proc::has_window` ignores a suspended app's cloaked window). One row per exe (Chrome's sessions merge), playing first, at most `APPS_MAX` (4), named by the exe's file description (`proc::file_description`, cached per path) or the exe name. The pane grows by `apps_h()`. The list is re-read when the pane opens with it open, not while shown, so a drag isn't fighting a refresh. An app's bar (`Action::AppVolume(exe)`) drags like the master (`scrub`), scrolls 2 % a notch, toggles silent/full from the keyboard; `mic::set_app_volume` sets every session of that exe and unmutes when turned up.

## Typing, notes and to-dos

The pill never takes focus by itself, so typing is built on **keyboard mode** ([section 7](07-window-and-input.md#typing)): `Action::Field(f)` (a click) or the `note_hotkey` calls `Ui::begin_typing`, which sets `Model::typing`, remembers the foreground window in `kb`, and takes focus. `Model::end_typing` runs when typing stops (Esc, a click elsewhere, leaving the pane): an edit of an existing item is dropped, a draft for a new one stays.

`textedit::TextEdit` is the one-line editor: byte offsets that never split a character, an accent, an emoji modifier or a joined emoji; selection; word jumps; paste cleaned to one line and cut at the limit. `Renderer::text_field` draws it and `field_byte_at` turns a click into a caret using DirectWrite hit testing. The caret blinks on the one-shot `T_CARET` timer and only while a field has focus.

`jot::Store` holds notes and to-dos in `jot.json`: a temporary note's `expires_ms`, a ticked to-do's `done_ms` + 24 h. `Model::submit_jot` adds or saves an edit; `delete_jot` keeps the item for `undo_jot`. Every change sets `jot_dirty`, and `after_model_change` writes the file (temp file and rename; a damaged file is set aside as `jot.json.bad`, never overwritten).

## Weather

`weather.rs` has the pure parts (URLs, `parse_places`, `parse_forecast`, WMO code to `Sky`, units) and two blocking fetches that run on worker threads through `net::fetch`. `Ui::place_typed` debounces the search with `T_PLACE` (250 ms) and counts edits in `place_seq`; a reply for an older count is ignored. `Ui::weather_refresh` runs from `after_model_change` and fetches the forecast only when the Weather scene is showing and `Model::want_forecast` says the data is missing or over 30 minutes old; a failure waits `WEATHER_RETRY` (60 s). The chosen place is kept in `place.json`.

## Focus: held alerts and Do Not Disturb

While `Model::holding()`, background alerts are counted in `Held` instead of shown: `UiEvent::DownloadDone`, `UiEvent::Hog`, the finished-task peek (`events.rs`) and an agent's reply card (`apply_task`). An agent's permission ask, `NeedsInput`, the timer itself and calendar heads-ups still show. `finish_timer` turns the counts into `focus_summary`, drawn on the finished card; stopping early shows them on an ordinary card.

`Ui::focus_dnd` (`after_model_change`) calls `dnd::enter` when a Focus timer exists and `[timer] focus_dnd` is on, and `dnd::leave` when it ends or Hytte quits. `dnd.rs` writes `NOC_GLOBAL_SETTING_TOASTS_ENABLED` and reads it back; the earlier value is kept in `dnd-restore.txt` so `dnd::recover` (at startup) can undo a crashed session. The key is undocumented: if the write doesn't take, the session just holds Hytte's alerts.

## Break nudges

`breaks::Breaks` is the pure schedule: a due time per kind, `tick(now, idle, clear)` returns the kind to show, `next_deadline` feeds the one expiry timer, and `away_deadline` adds a wake for the moment five idle minutes would be reached, so a break is noticed even when nothing else wakes the UI thread. `after_model_change` computes `clear` (not holding, not quiet hours, not hidden or in a game, no camera or microphone use, no card or drop up, and the pill not in use: no typing, no keyboard mode, no hover) and sets `Model::nudge`. A due nudge that is blocked waits; five idle minutes (`breaks::AWAY`) restart every clock; nudges are at least two minutes apart.

## Sleep timer and lyrics

`sleep::Sleep` is the pure timer (minutes, or end of track following the player's reports and firing when the song changes). `Ui::sleep_tick` starts `sleep::start_fade` in the last 20 seconds: a thread that lowers the player's own audio session volume once a second, pauses it with `media::Cmd::Pause`, and puts the volume back. `pick_exe` matches the media app id to an audio session by exe name. The original volume is written to `sleep-restore.txt` for the fade, so `sleep::recover` can restore it after a crash (it initialises COM itself, and keeps the file if the player isn't running yet). Fade and restore use `mic::set_app_volume_quiet`, which leaves the session's mute switch alone. Each `start_fade` and `cancel` bumps a generation counter, so a cancel can't be undone by the next fade, which also trusts the saved volume over the half-faded one it finds.

`lyrics.rs` parses LRC text and judges lrclib's answers against the song's length (timed lyrics within 3 s, words only within 10 s). With timed lyrics the page glides: the renderer takes the play position, eases the list from the previous line to the current one over 520 ms after the line starts, and cross-fades each line between the small and the large font by distance from the middle. It is computed from the position alone, so it needs no state and no frames beyond the Media pane's existing clock. `lyrics::skips_app` (a list of photo, movie and video players matched against the media app id) makes `lyrics_request` answer `LyricState::Skipped` with no request. `lyrics_still` (or no timed lyrics) shows the words as a plain list; `lyric_rows` says how many lines the wheel can scroll. `Model::lyrics_request` decides when to look up (page open, `[media] lyrics` on, a song, nothing known yet); `Ui::lyrics_tick` runs `lyrics::lookup` on a worker and `lyrics_result` caches the answer in memory.

## Skins

`skin::Skin` gives the body gradient, the glow colour for scenes with none of their own, and the rim tint. The renderer reads `Model::skin` each frame and keys its cached gradient brushes by it, so a skin costs nothing at idle.

`Skin::Accent` derives all three from the Windows accent (`accent_body`, `accent_glow`), which `windows_accent()` reads from `AccentPalette` at start and on `WM_SETTINGCHANGE` and hands to `skin::set_accent` (one atomic, since `Skin` stays plain data). `Skin::cache_key` puts the colour into the body brush's cache key, so a new accent builds a new brush. A test checks text contrast of at least 4.5:1 for accents from black to white.

## Custom panes in the model

`Panel::Script(i)` and `Scene::ExpScript(i)` are one of up to 12 custom panes, by slot (`i` is 0 to 11). `Model::scripts` holds a `ScriptView` per slot: name, command, `every`, what it shows (`text`, or `rows` and `buttons` when the output was JSON rows), the footer `problem`, `updated`, `ran`, `busy`, and for a pack its prefix and folder.

| Piece | What it does |
|---|---|
| `apply_scripts(list)` | Called from `Ui::refresh_panes` with the effective panes (`[[script_pane]]`s, then approved packs). A pane that keeps its name keeps what it showed; a changed command clears `ran` so it runs again. |
| `scripts_due(only, now)` | The slots whose command should run: `only` limits it to the pane on screen. Marks them busy and started; skips panes without a command or already busy. |
| `script_done(name, run, now)` | A run finished (`UiEvent::Script`): sets the text or rows, the problem (`Exited with code N`, `Stopped after 10 s`) and clears `busy`. |
| `script_text(name, text, problem, now)` | Pushed text (`pane_set`) or a finished run's text: JSON rows or cleaned text. False when no pane has the name. |
| `scope_actions` / `scope_buttons` | For a pack, prefix each row's and button's action name with the pack's prefix, and drop any that become invalid. |
| `script_footer(s, now)` | The quiet line: the problem, or "Updated ... · every ...". |
| `press_action`, `action_key` (`actions.rs`) | The confirm step and the busy flag, keyed by action name plus arg. |

Running the command, the timer and the click handling are in the window layer: `window/win/scripts.rs` (`script_refresh`, the `T_SCRIPT` timer) and `window/win/actions.rs` (`run_named`, `refresh_panes`, `carry_slot_settings`, `ask_packs`). The authoring contract is [section 17](17-writing-panes.md).

## Tests

`ui_state/tests/` is the project's largest test suite (scene priority, expiry, thresholds, ignored commands, peeking, panels, fullscreen break-through, timer, mic lock, ambient rules, cross-fade, plug-in card, output line, bubbles, paging, squash, album-art colour). Change or add a test beside any rule you change. They need no Windows APIs.

Next: [7. Window, input and timers](07-window-and-input.md)

### The card queue

One chip shows at a time (`Model::chip`). Anything else waits in `Model::cards`, most urgent first: an agent's **ask**, an **update** offer, a script's **live card**, an **alert** (download finished, a hog, a heads-up, a Bluetooth or camera card), then plain **news** (`Prio` in `ui_state/cards.rs`). `Model::push_chip` shows a chip at once when the slot is free and nothing more urgent waits, else queues it; a chip whose `key` matches the one on screen or waiting replaces it. `Model::interrupt` is for the result of something you just did (a drop, a copied clip, an action's result): it takes the slot unless a waited-on card, ask or update is on it, and what it displaced goes back to the front. An ask can take the slot when the current card has no waiter. At most eight chips are admitted to the queue (`MAX_WAITING`). Admitted waited-on cards keep their places when the queue is full, and the least urgent, newest other chip goes first. A chip that is not a live card and has waited 30 s (`WAIT_STALE`, or its own hold if longer) is dropped unseen. `after_model_change` shows the next waiting chip when the slot is free and the pill isn't paused or in a game.

### The Agents pane

`Panel::Agents` / `Scene::ExpAgents` (`ui_state/agents.rs`, `render/agents.rs`). `Model::agents_layout` is the pane's one description: it returns each row's box (`y`, `h`), its detail line (`AgentDetail::Asking` / `Step`) and its meta line ("1 file · 1 subagent · 84k context"), and `size` takes the pane's height from the same value the renderer draws. Rows are the tasks with `source == "agent"` while `[panes] agents` is on; `rows()` (the Tasks pane) leaves them out then. `TaskView::agent` (`AgentStats`) counts distinct files, subagent launches and the latest context for the current turn and starts over on a new prompt. Under the rows `AgentLayout::day` is the "Today" line (`ui_state/day.rs`): `DayStats::note` is called from `upsert` for every agent report and keeps, per live turn, which phase it is in (working, or waiting for you) and since when; a phase's time is added when it ends, and `totals` adds the phases still running, so nothing needs a tick. It resets when the local date changes (`timer::local_day`), is never written to disk and adds `AGENT_DAY_H` to the pane's height only when there is something to say.

`Scene::Place` (`ui_state/scene.rs`) is the drag card shown while the pill is being placed (`Model::placing`). It wins over every other scene, has a fixed size so whatever pane was open doesn't resize it, and is not hinted.
