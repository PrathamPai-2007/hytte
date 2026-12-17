# 2. The pill

Hytte takes keyboard focus when you open it with a keyboard shortcut or click a text field. **Esc** takes you back to your previous window. While you work in an open pane, ordinary results go to the Inbox and leave your pane in place. Live approvals and timer alarms can still appear.

## Opening and closing

Point at the pill and it opens. Move away and it closes. If you'd rather click, set **How the pill opens** to **Click** in [Settings](07-settings.md).

The pin in the row of icons keeps it open until you click the pin again. (Remove the pin with **Show a pin button on the open pill** in [Settings](07-settings.md).)

## Panes

The icons along the bottom switch between panes. Only panes with something to show appear. You can switch any pane off and put them in your own order in [Settings](07-settings.md#choosing-and-ordering-panes).

| Pane | Shows |
|---|---|
| **Shelf** | Files you've parked. |
| **Music** | What's playing. |
| **Quick controls** | The home pane. Always there. |
| **Notes**, **To-do**, **Weather** | Things you type, and the forecast. See [Everyday tools](06-everyday-tools.md). You can hide any of them in [Settings](07-settings.md). |
| **Terminal tasks** | Running commands and dev servers (and agents too, if **Coding agents** is off). |
| **Coding agents** | Claude Code, Codex and other agents, in their own pane. See [AI agents](04-ai-agents.md). |
| **Timer** | A running timer. |
| **Battery** | Battery and power mode, on laptops. |
| Your own panes | Whatever your scripts show, under the names you give them. See [Custom panes](10-custom-panes.md). |

To switch panes, click an icon, swipe sideways on a touchpad, or turn the mouse wheel over the pill. A sideways swipe on the closed pill peeks at the next pane for three seconds.

Right-clicking the pill opens the timer card.

## Inbox, Projects and Search

- **Inbox** on Home shows waiting agents, failed and finished tasks, and finished downloads from this session. Use the row buttons to return to the terminal, copy an error, rerun a task, or open or shelve a download when the action is available. The focus recap opens the same view filtered to that session.
- **Projects** on Home groups tasks and agents with a known working folder and shows dev servers linked to those tasks. Choose **New project** to keep any folder here, or run a command from it with `hytte run -- <command>`; configured coding-agent hooks are grouped automatically. When no projects exist, type **Create project** in Search Hytte to start. Use **Attach** to link a kept note or a file on the Shelf.
- **Search Hytte** opens a keyboard palette. Try `25m focus`, `mute mic`, `open 3000`, or `last error`. Use Up and Down to select a result and Enter to open it. Pinned shortcuts appear when the search box is empty. Set a global shortcut in **Settings → Hotkeys → Search Hytte**.

## What the pill is telling you

| You see | It means |
|---|---|
| Small dark capsule | Nothing is happening. |
| Spinner and timer | A task is running. |
| Green tick | A task finished. |
| Red cross | A task failed. It stays until you dismiss it. |
| A bell (and an amber glow, with the [glow](07-settings.md#skin-and-glow) on) | Something, usually an AI agent, is waiting for you. Click it. |
| `● :3000` | A dev server is running on that port. |
| Stacked tiles and a number | Files are on your shelf. |
| Album art and moving bars | Music is playing. |
| Red lock | Microphones are muted. |
| Green / orange dot | An app is using your camera / microphone. |
| Small second pill | A running timer, or music while a task runs. |
| Amber `!` card | An app is using a lot of CPU or memory. |
| Blue `i` card | Your next meeting. |
| Battery that fills / drains | You plugged in / unplugged the charger. |
| Green bell card | A timer finished. |
| Small card with a ring, drop or figure | A break reminder: look away, drink, stretch. |
| Thin pale line along the pill | A focus session is running. |
| Thin grey line | A window is covering the pill's spot. Point at the line to bring it back. |

| Idle | Quick controls | Music | Timer |
|---|---|---|---|
| <img src="../docs/img/idle.png" width="200"> | <img src="../docs/img/home.png" width="200"> | <img src="../docs/img/media.png" width="200"> | <img src="../docs/img/timer.png" width="200"> |

## Moving the pill sideways

Set **Show the pill on screen** to **With app** in Settings to follow your work between displays. The pill stays put while you use it, keep it pinned or drag a file onto it. Its placement on each display is remembered.

By default the pill hangs in the middle of the top of your screen. To put it somewhere else, **press on its top edge** (the first few pixels, above anything you can click) and **drag left or right**. Once you've moved a few pixels the pill's contents give way to a card that says what to do:

- **Let go** to place it there. It stays put, and Hytte remembers it after a restart.
- **Esc** cancels and puts it back where it was.
- **Double-click the top edge** to put it back in the middle.

Each screen remembers its own spot, so the pill on your laptop and on a second monitor can sit in different places (see **Move to next monitor** in the tray menu). A wide pane near a screen edge slides inwards to stay on screen, and the pill returns to your spot when the pane closes. **Reset pill position** in the tray menu puts every screen's pill back in the middle; it only shows once you have moved one. The positions are kept in `%APPDATA%\Hytte\position.json`.

It doesn't start while Hytte is paused, in game mode, or hidden over a fullscreen window.

## How it moves

Everything in the pill moves rather than jumps: panes build from the top as they open, buttons press in and spring back, numbers roll, lists slide when something is added or removed. If you change your mind halfway through (open a pane and leave at once), the pill simply turns back.

- **Faster or calmer:** **Animation speed** in [Settings](07-settings.md) (Slow, Normal, Fast).
- **No motion at all:** switch off **Animation effects** in Windows (Settings → Accessibility → Visual effects). Hytte follows it: everything changes at once.
- On a fast display (120 Hz and up) transitions run at the full refresh rate. Spinners and other small motion run at about 60 frames a second while the pill is open and about 30 while it is closed, to save power.

## When the pill gets out of the way

| What's on screen | What Hytte does |
|---|---|
| A game, or any app that's truly fullscreen | Disappears completely and stops watching the mouse, so it costs no frames. It comes back when you leave, and notifications wait for you. |
| A maximised or snapped window | Shrinks to the thin line. |
| Fullscreen video | Shrinks to the thin line, so the controls around it stay clickable. |

New installs show the pill in screenshots. If you'd rather keep it out of screenshots, recordings and screen shares, switch on `hide_from_capture` ([Settings](07-settings.md#editing-configtoml)); installs from before 1.7 already have it on. Tokens or passwords in a command show as `•••` either way.

If a game isn't detected, or an app makes Hytte back off when it shouldn't, see [Settings](07-settings.md#fullscreen-apps-and-games).

## Using the keyboard

Set **Open the pill** in [Settings → Hotkeys](07-settings.md#hotkeys) (click the field, then press for example **Win + Alt + N**), then press it to open the pill.

| Key | Does |
|---|---|
| Left / Right | Previous / next pane. |
| 1 to 9 | Jump to that pane. |
| Tab / Shift+Tab | Move between buttons. |
| Enter or Space | Press the highlighted button. |
| Esc or the hotkey | Close the pill and go back to your window. |

While you use the keyboard, a faint line at the bottom of the pill reminds you of these keys. With a hotkey set, the tray menu also has **Open with keyboard**, showing the chord.

Next: [3. Your terminal](03-terminal.md)
