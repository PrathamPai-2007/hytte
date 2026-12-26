# 16. What's new

What changed in each version, newest first. Each version ends with a short note for people who change Hytte.

## 1.14.0

- **Home adapts to your routine.** Save layouts for Personal, Work and Gaming. Hide all three slots to collapse the row. Inbox stays disabled while empty.
- **Start a flow from search.** Press **Win + Shift + Q** to find Deep work, Quick focus or Take a break. [Home profiles and flows](profiles-and-flows.md)
- **Preview changes in Settings.** Try black Obsidian or translucent Aurora and choose separate open and idle opacity. New installs default to 95% for both.
- **Faster media feedback.** Hytte can pick up Spotify play and pause changes from its window title while Windows updates playback status. Album art loads independently.

For contributors, the Spotify fallback is in `media.rs`. It uses a temporary override after a window title change.

## 1.13.2

- **Automatic updates are back.** Install this version manually once. Future releases can install automatically while your PC is idle. Hytte verifies a signed update manifest and the downloaded executable's SHA-256 digest before restarting. [Updating Hytte](../manual/08-updates-and-troubleshooting.md#updating)

## 1.13.0

- **Countdown, Focus and Stopwatch.** Timer has its own pane. Run up to six countdowns alongside a focus session, pause or extend them individually, and record and copy stopwatch laps. [Timer and stopwatch](../manual/06-everyday-tools.md#timer-and-focus-sessions)
- **Search tools and quick capture.** Open Search with **Win + Shift + Q** by default. Empty Search suggests everyday tools. Type arithmetic, unit conversions, or a currency pair such as `1 USD to INR` to see the answer inline. Currency conversion requires a live lookup from Frankfurter. Search shows invalid currency codes, connection errors and unavailable rates inline. Capture a note or to-do, or preview a one-off, daily or weekly reminder before saving. [Search manual](../manual/12-search.md)
- **Screenshot editing and Shelf organization.** Zoom, pan, rotate, crop and apply opaque redactions before copying or saving a new PNG. Float a preview above other apps or read text from an unedited image. Pin Shelf items or assign them to named collections. Select multiple items to drag them together, copy files to a folder, or export a ZIP. [Shelf manual](../manual/05-shelf.md)
- **Pane packs in Settings.** Install from the included catalog offline and uninstall from the same list. Hytte archives older local panes that have no install record. Reinstalling a catalog pack can reuse the folder and keep files you added. [Pane store manual](../manual/11-pane-store.md)
- **Inbox and Settings.** Inbox has a narrower layout, expandable repeat groups, pins, 15-minute snoozes, and a Clear action that applies to the current view. Settings can show changed values, flag duplicate Hytte hotkeys and use local WAV sounds for supported events. You can choose a minimal collapsed pill and adjust its idle width. Battery shows an estimated time to full when Windows reports a usable charging rate. [Settings manual](../manual/07-settings.md)

- **Animation and background polling.** Hytte draws quiet collapsed animations less often. The dev server worker sleeps when both port and resource monitoring are disabled, and resumes when either is enabled. [Performance notes](12-performance.md)

For contributors, `ui_state/timer.rs` owns the timer pane mode and alarm ordering, `jot/reminder.rs` converts local reminder schedules, and `registry.rs` shares pack installation and removal logic between Settings and the CLI.

## 1.12.2

- **Search is easier to browse and use from the keyboard.** Filter by category, use typed prefixes such as `notes:`, and press **Ctrl + P** to pin a result. Exact matches appear ahead of approximate matches. Open Search with an empty query to see waiting agents, pins, and recent projects. [Search manual](../manual/12-search.md)
- **First run lets you try Hytte.** Preview a sample build result, try the Shelf, or start a timer. You can opt in to **Win + Alt + H** for Search. **Setup health** in Settings and Search checks terminal hooks, supported coding agents, and installed pane packs. [Getting started](../manual/01-install.md)
- **Shelf shortcuts.** Drop supported images from Edge or Chrome when the page supplies the image data. Choose **Keep** on a screenshot to stop its expiry, or **Open folder** on a completed batch export. [Shelf manual](../manual/05-shelf.md)
- **Less clutter in everyday controls.** Inbox places live requests under **Needs you**, and Presentation mode is available from Search and the tray. Timer can save presets directly. Find Projects through Search, and use the adjusted volume and brightness controls on Home. [The pill](../manual/02-the-pill.md)
- **Update cleanup.** Hytte removes legacy `hytte.exe.old` backups and retries deletion of completed update backups on startup. An update awaiting startup confirmation keeps its rollback copy. [Updates](15-updates.md)

For contributors, `render/search.rs` owns matching and ranking, `window/win/dnd.rs` handles browser drops, and `update.rs` retires backups after the startup handoff.

## 1.12.1

- **Notification rules.** Choose **Interrupt**, **Inbox**, or **Mute** by event. Presentation mode sends ordinary interruptions to Inbox. Approvals and timer alarms stay available.
- **Batch Shelf exports.** Pick images, choose a combined PDF, resize preset, or compression limit, then pick a destination. Review or copy the per-file report from the result card.
- **To-do reminders and named focus presets.** Schedule reminders from a to-do's bell. Type `save focus 25 Writing` in Search to save a 25-minute preset, then search for its name.
- **Backup and restore.** Export settings, notes, to-dos, and projects from Settings or the CLI. Include Shelf files when you want a portable copy. Restore keeps a local copy of the previous settings and lists.
- **Inbox and navigation.** Clear one item or the entire Inbox, undo a clear, filter outcomes, and opt into local history. The selected pane expands into a named tab; other panes with content stay as icons, while empty panes stay hidden. Search finds enabled panes, projects, kept notes, Shelf items, Inbox activity, and settings.
- **Quick controls and first run.** Volume and brightness now share aligned tracks and icons. The volume dropdown sits beside the percentage. Replay the welcome tour from Settings.
- **Reliability.** Note and Shelf CLI writes receive acknowledgements. Save failures offer Retry, Shelf copies are recoverable, screenshot retention follows its timer, unpinning preserves project attachments, and download watcher settings apply live. The updater verifies a release digest and Windows signature before launch and can restore the previous executable.

## 1.12.0

- **Home is a quick-control hub.** Adjust volume, mute speakers, manage per-app audio, change the current monitor's brightness, and open Search, Inbox or Projects from one place.
- **Inbox brings activity together.** Review session outcomes and agent requests, then open a ready file, copy an error, rerun a failed command or return to its terminal.
- **Projects group work by folder.** Create a project from any workspace folder, see related tasks and dev servers together, and attach kept notes or Shelf files for quick access.
- **Search Hytte finds actions and panes.** Search for a command or pane, launch it, and pin frequently used actions. Its Back button returns to the pane you came from; Inbox and Projects have a clear Back button too.
- **Battery mode changes target the right Windows profile.** Saver, Balanced and Performance update the current AC or battery profile, and Hytte warns if Windows rejects a change.
- **For people who change Hytte:** Inbox is session-only; project pins, attachments and Search shortcuts are stored in `projects.json`. Brightness uses the current monitor when it exposes a supported Windows control.

## 1.11.2

- **Browse pane packs in Settings.** Go to **Panes**, open the store, and use Settings search to find a pack. Review its details and install it, then choose **Run** on the pill to enable it.
- **Diagnose a blank pane.** `hytte doctor` reports invalid pack manifests, packs waiting for Run, and missing commands.
- **Reply cards stay visible.** Downloads and notices wait behind a card that needs your answer. A queued card's timeout starts when it reaches the pill.
- **Update cleanup retries.** Hytte can remove the previous executable after Windows releases it.
- **Dependency fixes.** The release includes `serde_json` 1.0.157 with the RustSec fixes identified by CI.

The [120 Hz measurements](12-performance.md#budgets) confirm that private memory stayed below 25 MB. Idle CPU stayed below the CI limit and above the product target.

## 1.11.1

- **Patch release.** Shelf staging tests now use isolated temporary stores, and task updates avoid a redundant agent-state clone. No user-facing configuration or protocol changes.

## 1.11.0

- **`events` can wait.** The MCP `events` tool takes `wait` (0 to 25 seconds): the call holds until something new happens instead of coming back empty, so an agent does not have to poll in a loop. It is still a cursor (`since`, `next`).
- **More is recorded.** Besides `action_done`: `action_started`, `agent_ask` (an agent asked you something), `ask_answered` (allowed, denied or dismissed), `pack_waiting` and `pack_answered` (a pane is waiting for Run, or you answered), and `card_pressed`.
- **The Run card keeps its hint.** "+2 action(s)" now comes first, so a long command can no longer cut it off.
- **A simpler Settings window.** Five sections instead of fourteen (Look and feel, General, Hotkeys, Panes, Alerts and reminders); each pane's own settings now sit under a heading in Panes. Tuning rows (delays, sizes, thresholds, lengths) fold behind **Show N more settings**, with a dot when a hidden one is changed, and search still finds them. A **Manual** button above **Open config.toml** opens the manual on GitHub. No config key changed, so nothing moves in your `config.toml`.
- **More panes in the store.** Eight new packs: `battery`, `resources`, `top-cpu`, `wifi`, `gpu`, `time-zones`, `github-notifications` and `ssl-expiry` (16 in all; the table is in `examples/panes/README.md`). They need no release: `hytte pack search` reads the index from GitHub.

For people who change Hytte: `settings_table` is now `raw_table` plus `regroup` (`CARDS`, `RARE`, `Section::groups`); `Backend::nap` is the pause the tests fake; `Model::log_event` is where a new event kind goes; `pack_run_note` builds the Run card's line.

## 1.10.x

1.10.0 added the test and perf gate; 1.10.1 added agent control, the pack registry and this documentation.

- **A real test of the built app.** `scripts/smoke.ps1` starts the exe as an isolated second copy, drives it over its pipe and through `hytte mcp` and `hytte pack`, and measures startup, idle CPU and memory against budgets in `scripts/perf-baseline.json`. CI runs it as the `smoke` job (and smoke-only on ARM64). `HYTTE_INSTANCE=<name>` gives a copy its own pipe and mutex, so it runs beside your own Hytte. See [section 13](13-testing-and-release.md#the-smoke-test-and-the-perf-gate).
- **Agents can do more, and you stay in charge.** `hytte mcp` gains `pane_list`, `action_list`, `pane_create`, `pane_update`, `pane_remove` and `action_run`. A pane an agent makes waits for your **Run**; `action_run` shows **Allow / Deny** every time and runs only actions you defined. Changes are rate-limited and logged in `mcp.log`. See [section 18](18-agent-control-and-registry.md) and [manual 11](../manual/11-pane-store.md).
- **Agents can read back, and you can allow an action in advance.** `pane_get` (what a pane shows), `agent_status` (which agents the pill tracks and whether one waits for you) and `events` (what happened lately, polled with a cursor) answer from the pill's own state. `hytte mcp grant <action>` lets an agent run that one action without the Allow card until its command changes; `revoke` and `grants` undo and list.
- **A pane store.** `hytte pack search | info | install | update | remove | list` installs the example packs (and any collection you point `--source` at), verified by SHA-256, and still waits for **Run**. An install or update asks again, since an old answer covered only `pane.toml`.
- **The docs.** New section 18, new manual page 11; the CLI, files, tests and overview pages describe the new commands and files.

For people who change Hytte: `Cmd` gains `action_run` (name in `id`, argument in `text`; `valid_action_id`, `MAX_ACTION_ARG_BYTES` = 40), `UiEvent::ActionApproved` is the only way an action runs for an agent (`Ui::run_named_with(.., approved)`), `Cmd::query` / `is_query` and `UiEvent::Query` carry the reads (`ui_state/query.rs`: `EventLog`, `Model::log_event`, `answer_query`), `agent_guard::grant_*` and `cli/grants.rs` the advance grants, `hytte_proto::instance_suffix` reads `HYTTE_INSTANCE`, `packs::forget_answer`, `update::parse` is `pub(crate)`, and `agent_guard`, `registry`, `cli/mcp_panes` and `cli/pack` are new modules.

## 1.9.3

- **Deleting a pane takes its row with it.** Removing a pack's folder (including to the Recycle Bin) now drops the pane at once, and an open Settings window drops its row too; before, both stayed until a restart.
- **Pack approvals moved out of the pack.** Your Run / Ignore answer is now kept in `%APPDATA%\Hytte\pack-answers\`. A pack can no longer arrive with an `.approved` file already in its folder. Packs you approved before ask once more.
- **Panes keep their switch and place.** The four script-pane slots used to own the switch and the place in the tab order, so deleting one pane (or approving a pack ahead of another) handed its switch to the next pane. Hytte now remembers which name sat in which slot (`pane-slots.json`) and moves each pane's switch and place with it.
- **Both switches off now means off.** With Terminal tasks and Coding agents both switched off, a running Claude Code session still showed in the compact pill and its count. Rows now show only where their pane is on: an agent in Coding agents (or Terminal tasks when that is off), a command in Terminal tasks. Downloads keep their own switch.
- **A script pane can't get stuck.** If the thread running a pane's command crashed, the pane never ran again until restart; it now shows an error and keeps going.
- **Up to 12 custom panes** (was 4). `[[script_pane]]`s come first, then approved packs, while there is room; the switches are `[panes] script1` to `script12` and the same names in `[panes] order`. The selected custom pane shows its name on the tab; hovering its icon reveals the name.
- **A general icon for custom panes.** Every custom pane's tab uses an apps-grid glyph, not the code glyph it had.
- **Rows and buttons can pass an `arg`.** A row's (or button's) `"arg": "web-1"` reaches the action it names as the environment variable `HYTTE_ARG`, so one action serves many rows ("restart this container"). Hytte strips `&`, `|`, `<`, `>`, `^`, `"`, `%`, the backtick and control characters and cuts it at 200 characters; an action should still read it as `$env:HYTTE_ARG` and validate it, never paste it into a command line. Two rows of one action with different args arm ("Sure?") and run separately.
- **Buttons under the rows.** `{"rows": [...], "buttons": [{"label": "Restart all", "action": "restart-all", "arg": "..."}]}`: up to three, 16-character labels, shown only with rows. A button with `confirm` asks "Sure?" like a row.
- **A refresh button** at the end of the footer of every pane that has a command: run it now instead of waiting for `every`.
- **`hytte pane set` finds approved pack panes**, not only `[[script_pane]]`s: a pack's pane can be fed by a script like any other.
- **A new developer section, [17. Writing custom panes](17-writing-panes.md)**: the whole authoring contract in one place (formats, limits, approval, actions, `HYTTE_ARG`, push mode, debugging, four worked examples). The example packs in `examples/panes` have an index, and `docker` shows `arg` and a button.

For people who change Hytte: `config::MAX_SCRIPT_PANES` is 12 and `Panel::ALL` / `SCRIPT_KEYS` / `SCRIPT_SWITCH_KEYS` follow it; `scriptpane::Row` gains `arg`, `Button` and `Parsed` are new (`parse_pane`; `parse_rows` stays as a wrapper), `Run` carries `buttons`, `clean_arg` and `valid_action_name` do the cleaning, and `run_with(command, limit, dir, arg)` sets `HYTTE_ARG` (always, so nothing stale is inherited; `run_in` calls it with none). `Action::Named(name, arg)` and `Action::ScriptRefresh(slot)` are new; `ui_state::action_key` / `split_action_key` key arming and busy by name plus arg. `packs::answer` writes to `pack-answers\` (`answers_dir`); `packs::remap_slots` with `pane-slots.json` (`load_slot_names`, `save_slot_names`) moves a pane's switch and place when slots shift (`Ui::carry_slot_settings`); the pack watcher also listens for directory-name changes. `Model::visible` is the one rule for which task rows show where. The command thread in `window/win/scripts.rs` catches a panic and still sends `UiEvent::Script`.

## 1.9.2

- **Move the pill.** Press on its top edge and drag sideways; the pill shows a card with the keys (let go places it, Esc cancels, double-click the edge resets). Each monitor remembers its own spot. See [manual 2](../manual/02-the-pill.md#moving-the-pill-sideways).
- **`hytte note` and `hytte todo`** add to Notes and To-do from a terminal or script. No hotkey is set for you.
- **Agents can talk to the pill.** `hytte mcp` is an MCP server with `notify`, `card` (ask you with buttons and get the answer), `note_add`, `todo_add` and `pane_set`; `hytte setup mcp` registers it with Claude Code and Codex when you ask. See [manual 4](../manual/04-ai-agents.md#let-an-agent-talk-to-the-pill-optional).
- **A "Today" line in the Agents pane**: time working, time waiting for you, turns finished. Memory only, resets at midnight.
- **Agents inside WSL**: `hytte setup agents --wsl` connects the agents in your WSL distros (opt-in). See [manual 4](../manual/04-ai-agents.md#agents-inside-wsl).
- **Copilot CLI** joins the agents `hytte setup agents` connects (working, done).
- **Five more example packs**: disks, memory, network, git repos, recycle bin (`examples/panes`).
- **Settings lists packs by name**: approved packs now have a row in Settings → Panes (switch and move arrows), and script panes show their own names instead of "Script pane N".

For people who change Hytte: `position.rs` holds the per-monitor offsets (pure clamp functions, `position.json`) and `Drag`; the window keeps `positions`, `place` and `live` and offsets `origin_for`; `Scene::Place` is the drag card; `hytte_proto::Cmd` gains `note_add`, `todo_add` and `keep`; `cli/mcp.rs` is the MCP server; `ui_state/day.rs` holds `DayStats`; `agents::Kind::Copilot` writes its own hooks file.

## 1.9.1

The motion and look release. Nothing moves in a new place: what was already there moves better.

**Motion**

- **Changes you take back don't pop.** Open a pane and leave it before it has finished, or flick between two, and each scene carries on from where it was instead of jumping.
- **Panes build from the top.** Rows and tiles come in one after another, rising a few pixels into place.
- **More travels between the small pill and the open one**: the equaliser, and a task's percentage or time, along with the album art, icon and label.
- **Controls answer the pointer.** Buttons and tiles ease their hover, press in a little while held and spring back when let go; tiles fade their colour in and out; a ticked to-do fills and draws its tick; the tab highlight slides.
- **Values glide.** Progress, the song's position and the volume move smoothly to a new value and follow a drag exactly; play and pause morph into each other; numbers no longer shift sideways as they count, and in open panes a changed digit rolls in.
- **Lists slide.** Remove a note or a to-do and it fades out while the rest slide up; a new one fades in; the notes and to-do lists glide a row when scrolled. Answers and the settings page scroll smoothly and give a little at their ends.
- **The glow changes colour smoothly**, from amber to red, say, instead of jumping.
- **Smoother on fast displays.** Spinners, the equaliser and other ambient motion are timed to the display: about 60 frames a second in an open pill, about 30 when it is collapsed, every frame on a refresh. Transitions run at the full refresh rate.

**Look**

- **Softer corners**: the pill's bottom corners and every large rounded shape ease out of their straight edges instead of meeting a circle.
- **A soft shadow** under an open pill.
- **A tighter type scale** (five sizes, small text in Segoe UI Variable's cut for small sizes) and an even 12 px between every pane and its tabs.
- **One slider** for the song's position and the settings window, and two button heights.

**Lighter.** The pill's background is drawn once and reused while it doesn't change: measured part-way through this release, a collapsed pill with a running task used about a third of the processor time it did (5.5 % of a core instead of 14.6 %, at 60 Hz).

**Your own skin colour.** A seventh disc, **Custom**, with a colour slider and a vividness slider under it; or type `skin = "#3a6ea5"` in `config.toml`. The pill stays dark (or light) enough for text whatever you pick. See [manual 7](../manual/07-settings.md).

**Glow is off by default**, with a **Glow around the pill** switch above the strength slider. Switched on, it starts at 70 %; the slider now goes further (to 2.5× the original glow). If you upgrade and want the glow back, flip the switch.

**Hotkeys in Settings.** A **Hotkeys** section: click a field and press the keys. A combination another app already owns shows in amber, **Taken by another app**, instead of silently doing nothing.

**New defaults**: pill opacity 90 %; the Notes, To-do and Ask tabs start switched off (Settings → Panes; a file that sets them keeps its choice).

**Releases are no longer signed.** `hytte.exe.minisig` is gone; only 1.6.0 checked it, so a 1.6.0 install has to be updated by hand once ([section 15](15-updates.md#signing)).

**Ask**: a **Start Ollama** button when Ollama isn't running (or **Get Ollama** when it isn't installed). See [manual 9](../manual/09-ask.md).

For people who change Hytte: `Anim` keeps scene layers (`Layer`, `shown()`, `content()`, `out()`) instead of `content` / `out` springs; every spring feel is in `animation::motion`; the renderer eases with keyed springs (`render/tween.rs`, `Renderer::tw`), staggers with `group`, places rows with `row`, draws numbers with `digits`, sliders with `track`, the custom skin's sliders with `colour_slider` (`Skin::Custom`, `skin::set_custom`, `Action::SkinColor` / `Hue` / `Vivid`), and large rounded shapes with continuous-curvature corners (`smooth_rr`, `smooth_corner`); look tokens are in `render/tokens.rs`; the steady background is cached (`BgCache`). The frame clock counts vblanks (`Shared::stride`) instead of sleeping 33 ms. The perf line names its pace, the refresh rate and `cpu_us`; `HYTTE_HOLD`, `HYTTE_GPU` and `HYTTE_SLOWMO` help measuring; `render/film.rs` has the filmstrips and the continuity test ([section 8](08-rendering-and-animation.md)).

## 1.9.0

The local AI and honest cockpit release.

**Ask** (`[ai]`, on, and quiet until you open its tab)

- **An Ask pane.** One question, one answer, from a small model running in your own [Ollama](https://ollama.com). The answer streams into a box that wraps and scrolls inside the pill; there is no chat and no history, and nothing is written to disk. The default model is `qwen3:1.7b` (1.4 GB); **Get it** has your Ollama download it, with a progress bar. Settings offers `qwen3:0.6b` too, and `[ai] model` takes anything else you have pulled (`gemma3:1b`, `llama3.2`).
- **Load model now, Unload now, and a memory warning.** Load the model before the first question, or free it at once; Ollama frees it by itself after `[ai] keep_alive`. If the model is bigger than the free RAM, the pane says so and offers **Run anyway** or **Cancel** before loading it.
- **Explain, Summarise and Shorten** on what Hytte already holds, answered in a card that grows to fit (it scrolls inside once it is about half the screen tall): a clipboard clip (the **✦** on a hovered clip), a text file on the shelf, and a failed command that ran through `hytte run`. An agent's question still comes first.
- **Private by construction.** Only Ollama on this PC is contacted: `[ai] host` must be loopback or the request is refused. It goes through `curl.exe` with proxies off and the question on stdin. See [manual 9](../manual/09-ask.md).

**Cockpit**

- **Each agent turn is timed from its prompt** and starts over with the next one, even when the row was still on screen. The finished-reply card says "Ran 8 min" (turns of ten seconds or more).
- **A quiet label** (`[agent] quiet_after_secs`, 300; 0 = never): a working agent that has said nothing for that long shows a grey "quiet 6m". A label only, no sound or alert.
- **The compact pill says how many agents wait**: its count turns amber and the row reads "2 waiting".
- **`hytte doctor` explains more**: a settings file that isn't plain JSON (comments, a trailing comma) is its own warning with the fix, and Codex's line reminds you to approve its hooks with `/hooks`. The earlier "stale hook" check and repair at startup are unchanged.

For people who change Hytte: new `ollama.rs` (loopback client: `host_ok`, `ask`, `pull`, `check`; fake-server tests drive the real `curl.exe` path), `ui_state/ask.rs`, `render/ask.rs` and `window/win/ask.rs`; `Panel::Ask`, `Scene::ExpAsk` and `Scene::ExpAi`; `Field::Ask`; `Conv::Ai` for the shelf chips. The answer box's wrapped height is measured by the renderer (`Renderer::wrapped_h`) and stored by `Ui::measure_replies` inside `layout()`, before `Model::size`, so the pill's size and the drawing use the same number with no frame of lag. `TaskView` has no new field: the turn clock is `started`, reset on a fresh agent turn.

## 1.8.0

The agents, platform and moments release, with the first native ARM64 build.

**Agents**

- **An Agents pane** (`[panes] agents`, on by default). Each coding agent has a row: its name, the project folder, what it is doing (or what it asked, in amber), how long it has waited, and a line of what it has done this turn: files edited, subagents started, context size in tokens. Click a row to jump to its terminal. Agents leave the Tasks pane, which keeps commands, downloads and dev servers; switch the pane off and they list in Tasks again. The compact pill, the peek and the wait glow are unchanged.
- **The finished-reply card gets a quiet second line**, "Edited 4 files · 84k context", when Hytte knows it.
- **The hooks are the same.** The CLI adds optional `file`, `subagent`, `context` and project (`cwd`) fields to a tool or done report (an older daemon ignores them); the pill counts per turn, starting over with each prompt. Context is the last turn's input from Claude Code's transcript.
- **Allow / Deny for Gemini CLI, Cursor and Antigravity: not built.** Their hooks run on every tool call (not only when a prompt would show), and Cursor ignores an "allow" answer. The findings are in `tasks/agent-hooks-research.md`.

**Panes as a platform**

- **Rows.** A script pane whose output (or `hytte pane set --json`) is `{"rows": [...]}` shows up to six rows: `text`, `value`, `progress` (0 to 100), `tone` (`good`, `warn`, `bad`) and `action`.
- **Named actions** (`[[action]]`: `name`, `command`, `confirm`, `timeout`). A row's `action`, or a card button written `Label:name` (`hytte card --button "Restart:restart-api"`), runs that command hidden in a Job object, stopped with its children at the timeout (60 s by default, 600 at most), and says how it went on a card. `confirm = true` makes the first click say "Sure?". Nothing on the pipe can carry a command, only a name from your file.
- **Pane packs.** A folder in `%APPDATA%\Hytte\panes\<name>\` with a `pane.toml` is a pane and its actions. A card shows its command with **Run** and **Ignore** before anything runs; the answer is tied to a hash of the file, so an edit asks again. Packs take the slots `[[script_pane]]`s leave (four in all); their actions are called `<folder>-<name>`. Three examples are in `examples/panes/`.

**System moments** (`[moments]`)

- **Bluetooth.** A card, "Pixel Buds connected", with the battery when the device reports one. Two WinRT device watchers; devices already connected at start stay quiet and a device that flaps within 15 s is one card. No thread starts while it is off.
- **Camera and microphone.** A three-second card naming the app when one starts using them (not when it stops), quiet during Focus and quiet hours.

**Clipboard** (both off by default)

- **Files you copy** (`[shelf] shelve_copied`). Explorer's Ctrl+C (Preferred DropEffect says copy, not cut) puts the files on the shelf by reference.
- **A text history** (`[clipboard] history`) under the shelf tiles: 20 clips of at most 4 KB, in memory only, cleared on lock, sleep and switch-off, and each clip after `expire_secs` (2 minutes). Hover a clip for **×**; **Clear** forgets all; `clear_when_emptied` (off) follows an emptied clipboard. Skipped: what Hytte copied itself, anything an app marked private (password managers), programs in `ignore_apps` (KeePass, KeePassXC, 1Password, Bitwarden), and text `secrets::mask` would change.

**Reach**

- **ARM64.** Releases carry `hytte-arm64.exe` and `hytte-<v>-arm64.zip`; the in-app updater picks its own architecture, and the x64 asset names did not change. Built and tested on GitHub's ARM runner; not tried on real ARM hardware.
- **Scoop.** `bucket/hytte.json` in this repository. Under Scoop Hytte doesn't update itself (the card says `scoop update hytte`), skips PATH setup, and autostart and agent hooks point at `current`.
- **Signing continues.** `hytte.exe.minisig` still ships, so a 1.6.0 install can still update ([section 15](15-updates.md#signing)).

**Changes you will notice**

- **The welcome tour is for fresh installs only.** Updating from an older version shows no "what's new" cards; this page is where changes are listed.
- **The in-pill settings pane is gone.** The gear on Home opens the settings window.
- **Cards that arrive while another shows now wait their turn** (most urgent first: an agent's ask, an update, a live card, an alert, news), instead of being dropped. A same-keyed card (a second "download finished" for the same file) replaces its older one; at most eight wait, and one that waited over 30 s is dropped.

For people who change Hytte: `ui_state.rs` is split into `ui_state/` (`scene`, `cards`, `tasks`, `agents`, `media`, `notes`, `weather`, `script`, `shelf`, `timer`, `actions`, `anim` and `tests/`; [section 6](06-ui-model.md)); new crate files `clipboard`, `bluetooth` and `packs`; `Chip` gains `prio`, `key` and `note`; `HytteMessage` gains optional `context`, `file` and `subagent`; `Run` gains `rows`; `Config` gains `[moments]`, `[clipboard]`, `[[action]]` and `[shelf] shelve_copied`; `windows-collections` is a direct dependency. The agent pane's layout (`Model::agents_layout`) is read by both `size` and the renderer: the model for new panes. The release workflow has an `arm64` job and a `manifests` job that fills both the winget and the Scoop hashes.

## 1.7.0

This is the panes and cards release. It includes the 1.6.1 change that releases are no longer signed.

**Live cards and your own panes**

- **Live cards** (`hytte card`). Any script, CI job or app can put a card on the pill with a title, a line of text, a progress bar, an icon (info, ok, warn, error), an **Open** link and up to two buttons. Sending the same `--id` again updates it in place, on the pill or while it waits its turn; a progress card stays until `--done` or 30 s without an update. With `--wait` the command prints the label of the button you press (exit 0), or exits 1 when the card expires, is dismissed or cleared. Buttons only report back; they never run anything. An agent's permission question still wins and puts the card back first in line.
- **Script panes** (`[[script_pane]]` in `config.toml`, up to four). A tab with your own name, showing what a command prints (Hytte runs it hidden, at most every 30 s, only while that pane is open, plus once at start; stopped with everything it started after 10 s) and/or what scripts send it with `hytte pane set <name>`. Colour codes are stripped, six lines are kept, secrets are masked, and a failed command shows in amber with its exit code. Each has a switch (`[panes] script1`…`script4`) and a place in `[panes] order`.

**Look and keys**

- **Accent skin.** A sixth disc that follows the Windows accent colour (which Windows picks from your wallpaper when Colours is on Automatic), kept as dark or light as the other skins so text reads, and changing with the accent while Hytte runs.
- **Key hints.** In keyboard mode a faint line under the tabs says which keys do what (and, while typing, Enter and Esc). With a `hotkey` set, the tray has **Open with keyboard** showing the chord.

**Welcome**

- **A three-card tour, once.** Updaters see what's new in 1.7, fresh installs what Hytte does, the next time they point at the pill (never over games, fullscreen apps, calls, focus or typing). **Done** or **Skip** writes `welcome`, so later 1.7.x releases show nothing.

**Choosing and ordering panes**

- **Every pane but the quick controls has a switch and a place.** `[panes]` now has `media`, `shelf`, `tasks`, `timer` and `power` besides `notes`, `todo` and `weather`, and the settings window's **Panes** section lists all nine with **▲ ▼** to put them in your order (`[panes] order`). The quick controls (Home) are the starting point and cannot be switched off, but can be moved.
- **Pill skin** moved to Look and feel (it was hidden under Behaviour), is in the pill's own settings pane in place of Open delay, and shows colour discs instead of names that did not fit (graphite is called Slate there).
- **New defaults** for fresh installs: pill opacity when open 80 % (was 70 %) and lyrics on. Existing installs keep what their `config.toml` says.
- **Tray → Settings…** opens the settings window, so hiding the Home pane never hides the settings.
- **The settings pane has a clear blue "More settings" button** that opens the settings window, instead of an icon nobody read as that. The window's search box now shows that it has focus (border and caret).

**Weather and lyrics, refined**

- **Search more widely.** If Open-Meteo finds nothing for two seconds, a row offers an OpenStreetMap search, run once when you click it, credited, and cached for the session. It finds places such as Sri City that Open-Meteo lacks.
- **Lyrics skip video and photo apps** (Photos, Movies & TV, Windows Media Player, VLC, mpv, PotPlayer, streaming-video apps): nothing is looked up or sent for them.
- **Live lyrics glide** from line to line instead of switching. A **Live** tick box (`[media] lyrics_live`) turns that off for a scrolling list, and it is greyed out for songs without timed lyrics. Touchpad scrolling on the lyrics page is slower and steadier.

**Fixed**

- **Typing in Notes or To-do over a fullscreen or maximised app no longer collapses the pill.** Hytte taking focus made the fullscreen check think no app was fullscreen; the check now waits until focus is handed back.

**The first panes build**

**New panes**

- **Notes.** Type in the pill (the first time it takes text input): click the field, type, **Enter**. A note lasts 24 hours or is kept (**24 h / Keep**), shows a ring with the time left, and can be copied, kept, edited or deleted with **Undo**. An optional `note_hotkey` opens Notes with the cursor ready from any app.
- **To-do.** The same field; ticked items sink and leave after a day.
- **Weather.** Pick a place with suggestions as you type, then the temperature now, the day's range and the next five hours, with the pill's glow following the sky. Open-Meteo; nothing is fetched while the pane is closed. `[weather] units`.
- All three have switches in `[panes]` and Settings, and show from the start.

**Focus and breaks**

- **A focus session now does something.** It turns on Windows Do Not Disturb (put back afterwards, and after a crash at the next start; `[timer] focus_dnd`), holds Hytte's downloads, finished tasks, agent reply cards and CPU warnings and tells you what you missed in one line, and shows a thin pale line instead of the bright fuse.
- **Break reminders.** Eye (20-20-20, with a countdown ring), stretch and water, as a small card with **Snooze** and **Skip**. Off until `[breaks]` sets an interval. They wait for focus, calls, quiet hours, fullscreen and games, and five minutes away restarts the clocks.

**Music**

- **Sleep timer**: the moon on the Media pane. 15, 30, 45, 60 minutes or the end of the song; the player's volume fades out over the last 20 seconds, it pauses, and the volume comes back.
- **Lyrics** from lrclib.net, on by default (`[media] lyrics`): the line being sung with its neighbours, or the plain words when only a different recording is known.

**Look**

- **Skins**: `graphite` (as before), `aurora`, `ember`, `moss`, `dusk`.
- **`hide_from_capture` is now off for new installs**, so the pill shows in screenshots. Installs from before 1.7 keep what their `config.toml` says.

**Also**

- A user manual, in [`manual/`](../manual/README.md); the tray's **Help** item opens it.
- **The last signed release.** 1.7.0 still carries `hytte.exe.minisig` so 1.6.0 installs can update to it; later releases drop it ([section 15](15-updates.md#signing)).

For people who change Hytte: the cards-and-panes work adds `scriptpane` (runner and output cleaning), `welcome`, `render/script.rs` and `window/win/scripts.rs`; `hytte_proto::Cmd` gains optional `card` fields, a `pane_set` kind and the `Pressed` reply ([section 4](04-ipc-protocol.md#live-cards-card)); `Panel::Script(u8)` and `Scene::ExpScript(u8)` give script panes four fixed slots. The panes work before it added `textedit`, `jot`, `weather`, `net` (the updater's `curl` moved there), `lyrics`, `sleep`, `breaks`, `skin` and `dnd`, and `render/{jot,weather,nudge}.rs`, `window/win/{typing,forecast,mediactl}.rs`. See [typing, notes and weather in section 6](06-ui-model.md#typing-notes-and-to-dos) and the new recipe in [section 14](14-how-to-recipes.md#add-a-text-field).

## 1.6.1

- **Updater no longer verifies a signature.** It still uses HTTPS and checks the download reports the expected version ([section 15](15-updates.md#signing)). Releases still carry `hytte.exe.minisig` so 1.6.0 installs can update to this version.

## 1.6.0

**Updates**

- **The update offer is a card on the pill** with **Update** and **Later**, instead of a message box that stole focus. It waits while you are in a game or Hytte is paused. The tray's **Check for updates…** answers on the pill too.
- **Updates are checked against a signature.** Each release carried `hytte.exe.minisig` (minisign), and Hytte refused a download that didn't match the public key built into it. Downloads are HTTPS-only and the version check can't hang. Hytte itself is not Authenticode-signed, so Windows may warn about a freshly downloaded `hytte.exe`.

**New**

- **`hytte doctor`** checks the pill, `PATH`, terminal hooks, PowerShell's execution policy, each agent's hooks and `config.toml`, and says how to fix what's wrong.
- **`hytte notify "text"`**, **`hytte shelf add <file>`** (or piped text) and **`hytte set --done` / `--fail`** for your own scripts.
- **Real build progress from step counts:** `[12/345]` and `(3/25)` fill the bar. No numbers keeps the spinner; there are no time estimates.
- **Ports:** a dev server is named after its project folder, Docker and WSL listeners are named as such, and a server started from a tracked terminal command has **Restart**.
- **Shelf:** a text snippet has **QR code**; an image has **Copy as base64** (files up to 2 MB) and **Copy as Markdown**.
- **Next monitor:** the tray's **Move to next monitor** and an optional `monitor_hotkey`; the choice is kept. `monitor` also takes a number.

**Safer**

- **One pipe per Windows user**, and `hytte` refuses a pipe served by another user, so nobody else can answer an agent's permission request. Reopen terminals after updating.
- **Secrets are hidden on the pill:** bearer tokens, `password=` / `token=` values, `--token x`, URL credentials, `mysql -pSECRET` and well-known token formats show as `•••` (Rerun and Copy keep the real text).
- **Allow shows what it approves** (first real line, file with folder, MCP server and input), clicks within 400 ms of an ask appearing are ignored, and an agent's question shows as waiting.
- **Stop / Kill checks the process is still the one listed**, shelf copies skip junctions and symlinks and stop at 500 MB, and `shelf.json` / `timer.json` are written safely.
- **A crash relaunches Hytte** (at most three times in ten minutes); panics are logged with their thread.

**Fixes**

- Long agent replies, error tails or non-English commands no longer make the daemon drop the message: text is trimmed first.
- `hytte run -- npm ...` (any `.cmd` / `.bat`) works; Rerun keeps quoting and isn't offered for a cut-off command.
- A burst of shell hooks no longer loses messages when the pipe is busy, and a pending ask can't use up every pipe instance.
- PowerShell: a multi-line command is one row, not a stuck one per line.
- A download stalled for five minutes leaves the list; leftover shelf files from a crash are cleaned at startup; `hytte.log` rolls over at 1 MB; a failed update leaves no `hytte.exe.new`.

**For people who change Hytte:** new files `secrets.rs` and `cli/doctor.rs`; new protocol message `proto::Cmd`; `proto::pipe_name()` replaces `PIPE_NAME`; release builds ignore `HYTTE_UPDATE_API` and debug builds have `hytte __update` ([section 15](15-updates.md)); CI pins actions by commit SHA and runs `cargo audit`; dependency added: `qrcodegen`.

## 1.5.0

- **New defaults** (fresh `config.toml` only): starts with Windows, theme follows Windows, open pill 70 % opaque and idle 75 %, closes after 0.1 s, pin button on, 3 s peek when a task finishes, agents beep when they need you, resource alerts at 70 % CPU, 2 rounds before a long break.
- **Settings window:** glow strength is a slider; every setting has a clearer name and a hover explanation; every number has a **Custom** step that opens `config.toml` at it; a **↺** beside any non-default value restores it; typing searches the settings.
- **Two new settings:** `pin_button` (keep the pill open until clicked again) and `remember_panel`.
- **Per-app volume** lists only apps you can see or hear, named as they name themselves. The settings window follows Windows theme and accent changes.
- **Looks:** a too-long title fades out instead of "…" (hover still scrolls); failed or waiting tasks get a faint wash and bar; the pill opens with less bounce.
- **Fixes:** hovering the second small pill opens its own pane; Ctrl+C in PowerShell no longer shows a failed task (open a new terminal after updating); screenshot delete-after-paste is on by default (an explicit `false` is respected); a second Snipping Tool clipboard update no longer cancels the paste watch.
- **Timer and updates:** a softer end-of-timer chime; the update prompt shows what is new in the release.
- **Startup:** a mistake in `config.toml` is reported with line and column in a clickable card; unknown settings are named and ignored.
- **For people who change Hytte:** `scripts/release.ps1` cuts a release, `scripts/version.ps1` keeps the version (and winget manifest) in step, and a post-release job commits the zip's SHA-256 to the winget manifest ([section 13](13-testing-and-release.md#how-a-release-is-built)); the paste decision and snapping geometry are plain tested functions; settings rows are described in one place (`render::help`).

## 1.3.0

- **A big settings window** with every switch and slider in sections, a section list, smooth scrolling, light and dark.
- **Nine new settings:** close delay, hover or click to open, size, idle opacity, motion speed, start panel, quiet hours, task rows; plus a pill-opacity slider and a hover delay (0.2 s).
- **Snapped windows** give the thin line like a maximised one.
- **Screenshots** leave the shelf after a minute, and `delete_after_paste` can delete one on paste.
- **Terminals:** a closed terminal's row no longer lingers as an error; a Ctrl+C-stopped command doesn't show as failed; the task list scrolls.

Older versions: see the [releases page](https://github.com/PrathamPai-2007/hytte/releases).

Next: [documentation index](README.md)
