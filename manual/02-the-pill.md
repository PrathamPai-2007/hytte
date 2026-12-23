# 2. The pill

Hytte takes keyboard focus when you open it with a keyboard shortcut or click a text field. **Esc** takes you back to your previous window. While you work in an open pane, ordinary results go to the Inbox and leave your pane in place. Live approvals and timer alarms can still appear.

## Opening and closing

Point at the pill and it opens. Move away and it closes. If you'd rather click, set **How the pill opens** to **Click** in [Settings](07-settings.md).

The pin in the row of icons keeps it open until you click the pin again. (Remove the pin with **Show a pin button on the open pill** in [Settings](07-settings.md).)

## Panes

The selected pane expands into a named tab along the bottom. Other active panes stay as icons; hover an icon to see its name. Use [Settings](07-settings.md#choosing-and-ordering-panes) to choose which panes are enabled and set their order.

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

Click a pane icon to switch directly. You can also swipe sideways on a touchpad or turn the mouse wheel over the pill to move through active panes. A sideways swipe on the closed pill peeks at the next pane for three seconds.

Right-clicking the pill opens the timer card.

## Inbox, Projects and Search

Use **Mark as read** in Inbox to clear the unread dot and keep all activity. Opening Inbox leaves the dot in place until you mark it as read or clear the history.

Hover a completed row or move through Inbox with the keyboard to **Pin** it. Pinned rows appear above dated history and stay when you clear a view. Choose the event count to show every row in a repeat group. **Snooze** hides eligible completed rows for 15 minutes. Open **Snoozed** to restore one before then. Live agent requests stay under **Needs you**.

- **Inbox** on Home puts live agent requests under **Needs you**, above recent activity. Filter by **Attention**, **Failed**, or **Downloads**. Hover a row or move to it with the keyboard for **Clear**. The clear button at the top clears completed activity in the current view, including the focus recap. Live requests stay available. **Undo** restores the last clear for ten seconds. In **Settings → Panes → Inbox history**, you can keep up to seven days of recent activity on this PC and choose whether to include masked error output.
- **Projects** are accessible through Search Hytte. Search for a project by name or type **Open projects** to see the list. Projects group tasks, coding agents, and linked dev servers by working folder. Type **Create project** in Search to add a folder, or run a command from that folder with `hytte run -- <command>`. Use **Attach** to link a kept note or a Shelf file. Unpinning leaves those links on the saved project. **Remove…** removes the saved project and its links after confirmation.
- **Search Hytte** finds actions, projects, kept notes, Shelf files, Inbox activity, and settings. Use the category filters to narrow results or pin entries for quick access. See [Search Hytte](12-search.md) for example queries, keyboard controls, and shortcut setup.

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
| Thin colored line along the pill | Shows progress for the nearest countdown or focus session. |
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
| 1 to 9 | Jump to one of the first nine active panes, in strip order. |
| Tab / Shift+Tab | Move between buttons. |
| Enter or Space | Press the highlighted button. |
| Esc or the hotkey | Close the pill and go back to your window. |

While you use the keyboard, a faint line at the bottom of the pill reminds you of these keys. With a hotkey set, the tray menu also has **Open with keyboard**, showing the chord.

Next: [3. Your terminal](03-terminal.md)
