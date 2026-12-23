# 7. Settings

## The settings window

Click the **gear** on the Home pane or choose **Settings…** from the tray. To see the introduction again, go to **General → Replay welcome tour**. If a settings write fails, the **Retry** button saves your pending changes after you fix the file or folder.

- **Type** to search.
- **Rest the pointer** on a setting for an explanation.
- **Custom** opens `config.toml` at that setting, for a value the presets don't have.
- **↺** puts a changed setting back to its default.

### What the sections hold

The window has five sections, listed on the left. Each shows its everyday switches first. Settings that only tune things (delays, sizes, thresholds, lengths) sit behind **Show N more settings** at the bottom of the section: click it to open them, click **Show fewer settings** to fold them away. A small dot beside that line means one of the hidden settings is not at its default. Searching shows everything that matches, folded or not.

| Section | Always shown | Behind "more settings" |
|---|---|---|
| **Look and feel** | Color theme, Pill skin, Pill size, Glow around the pill. | Wait before opening on hover, How the pill opens, Wait before closing, Pill opacity when open, Opacity when idle, Animation speed, Glow strength, Tint glow from album art. |
| **General** | Start Hytte with Windows, Panel shown on launch, When an app is fullscreen, Run hytte from any terminal (PATH), Check for updates automatically, Install updates automatically. | Remember last panel after restart, Show a pin button on the open pill, Mute sounds during quiet hours, Show the pill on screen, Open the pill when a task ends, Hide pill from screenshots and recordings. |
| **Hotkeys** | Open the pill, Move to the next screen, Open Notes, Open Ask. | |
| **Panes** | The list of panes with a switch and **▲ ▼** each (below), then each pane's own settings under a small heading: **Music** (Show lyrics), **Clipboard** (Keep a short clipboard history), **Ask (local AI)** (Ask a model on this PC, Model), **Timer** (Play a chime, Do Not Disturb during focus), **Coding agents** (Sound when an AI agent needs you), **Shelf** (Shelf stores files as, Keep the shelf after restart, Add new screenshots to the shelf, Put files I copy with Ctrl+C on the shelf), **Ports and terminal** (List every listening port). | Follow the song live, Forget a clip after, Forget them when the clipboard is emptied, Keep the model in memory, Short and Long break length, Focus rounds before a long break, Task rows shown before scrolling, Say a working agent is quiet after, Most items on the shelf, Remove screenshots after, Remove an item after dragging it out, Refresh the ports list every, Show terminal commands slower than. |
| **Alerts and reminders** | **Alerts** (Notify when a download finishes, Warn before calendar events, Alert on CPU or memory hogs), **Devices** (Bluetooth device connects, Camera or microphone starts), **Reminders** (Eye break, Stretch reminder, Water reminder). | Warn this long before an event, CPU level that counts as heavy, Memory level that counts as heavy, Only if it lasts at least. |

At the bottom of the left list are two buttons. **Manual** opens this manual on GitHub in your browser. **Open config.toml** opens the settings file, for everything the window doesn't have. In a narrow window they sit side by side at the top.

### Choosing and ordering panes

The top of the **Panes** section lists every pane: Quick controls, Music, Shelf, Terminal tasks, Coding agents, Timer, Battery, Notes, To-do, Weather and Ask (local AI), then your own [custom panes](10-custom-panes.md) under their own names. Each has a switch (Quick controls are the home pane and always show), and the **▲ ▼** buttons set its position in pane navigation. Notes, To-do and Ask (local AI) start switched off. The other panes start on. The selected pane expands into a named tab; other available panes appear as icons, with a hover label. The **Inbox history** controls in this section turn on local history and optionally retain masked command errors.

- Panes that only appear when they have something to show (Music, Shelf, Timer, Battery, Terminal tasks, Coding agents) keep their place in the order for when they do.
- **Coding agents** lists your agent sessions in their own pane, apart from **Terminal tasks**. See [AI agents](04-ai-agents.md#day-to-day) for how the two switches work together.
- **Ask (local AI)** appears on the pill only while **Ask a model on this PC (Ollama)** is on in the **Ask (local AI)** group of **Panes** (it is on by default).
- Custom panes: a pane from `config.toml` first, then approved packs, up to twelve in all. A pane keeps its switch and its place when another pane is deleted or a pack is approved ahead of it.

### Skin and glow

The **Accent** skin, the sixth colour disc, follows your Windows accent colour (Settings → Personalisation → Colours). With the accent on **Automatic**, Windows picks it from your wallpaper, and the pill changes with it.

The last disc, **Custom** (the one with the rainbow rim), is a colour you choose. Two sliders appear under the discs: **Skin colour** (a rainbow) and **Vividness** (from nearly grey to the full colour). The colour is saved when you let go. Hytte keeps the pill dark (or light, in light mode) whatever you pick, so text stays readable: a bright yellow becomes a deep yellow-tinted pill, not a yellow one. You can also type a colour into `config.toml` as `skin = "#3a6ea5"`.

The glow around the pill is off at first. Switch on **Glow around the pill** to have it; **Glow strength** starts at 70 %, and dragging it also switches the glow on.

Under **Look and feel**, turn on **Minimal collapsed pill** to keep task, media, server, and Shelf counts out of the closed pill. Timers, privacy indicators, and urgent alerts remain visible. **Idle pill width** sets how wide the empty pill sits.

### Hotkeys

The **Hotkeys** section sets four key combinations that work from any app: **Open the pill** (to use it with the keyboard), **Move to the next screen**, **Open Notes** and **Open Ask** (those two need their pane switched on). Click a row's field, then press the keys, for example **Win + Alt + J**. A hotkey needs Ctrl, Alt, Shift or Win plus a letter, a digit or F1 to F24. **Esc** cancels, **Backspace** turns the hotkey off. If another app already uses the combination, it shows in amber with **Taken by another app**: pick a different one.

<img src="../docs/img/settings-window.png" alt="The settings window" width="560">

## Setup health

Open **General → Setup health**, or search Settings for it. Hytte checks terminal hooks, supported coding agents, and installed pane packs. The report gives a next step for each problem. Choose **Recheck setup health** after making changes.

## Notification rules

Under **Alerts and reminders → Notification rules**, choose **Interrupt**, **Inbox**, or **Mute** for task results, downloads, resource warnings, meetings, and to-do reminders. **Presentation mode** routes ordinary interruptions to Inbox. Coding-agent approvals and running timer alarms still appear. You can also toggle Presentation mode from the tray or Search Hytte.

## Backup and restore

Under **General → Backup and restore**, choose **Export backup** or **Export with Shelf files**. The second option includes up to 32 MB of Shelf files and keeps folders as links. The backup is a local JSON file that can contain private notes and command definitions.

Choose **Restore backup** and select a trusted file. Hytte restarts after restoring the saved settings, notes, and project lists and merging any included Shelf items. It keeps the previous settings and lists in a dated backup and reports unavailable links. From a terminal, use `hytte backup export FILE [--shelf]` or quit the pill and run `hytte backup restore FILE --yes`.

## Editing config.toml

To configure a sound in the window, search for **notification sounds** and choose **Choose WAV**, **Preview**, **Silent** or **Reset** for the event. When editing the file directly, set `sound_file` under `[timer]` or `[agent]`, or `task_sound_file` under `[notifications]`. These fields accept absolute WAV paths, an empty value for the default, or `silent`. A terminal result plays its configured WAV when its notification rule allows an interruption.

Lists and folders are only in the file. Tray → **Open settings folder**, then open `config.toml`.

Every setting is optional and most apply as soon as you save. If you make a mistake, Hytte keeps your previous settings and shows a card with the line and column.

```toml
[general]
theme = "auto"            # "dark", "light" or "auto"
monitor = "primary"       # "primary", "active", "cursor" or a number
hotkey = ""               # e.g. "Win+Alt+N": opens the pill for keyboard use (or Settings → Hotkeys)
monitor_hotkey = ""       # e.g. "Win+Alt+M": moves the pill to the next monitor
open_on = "hover"         # or "click"
fullscreen = "line"       # "line", "hide" or "off" (games always hide unless "off")
hide_from_capture = false # true keeps the pill out of screenshots and screen share
quiet_hours = ""          # no sounds, e.g. "22:00-07:00"
note_hotkey = ""          # e.g. "Win+Alt+J": opens Notes with the cursor ready
skin = "graphite"         # "graphite", "aurora", "ember", "moss", "dusk", "accent" or a colour like "#3a6ea5"
output_folder = 'C:\Users\you\Hytte output'  # where file actions save; leave out to save next to the file
allow_list = []           # apps that never make Hytte back off
deny_list = []            # apps that always count as a game

[shell]
threshold_ms = 3000       # how long a command must run before it shows

[shelf]
mode = "reference"        # or "copy": keep a copy in Hytte's own folder

[ports]
watch = [3000, 3001, 4200, 5000, 5173, 5432, 8000, 8080, 8888]
show_all = false

[calendar]
enabled = false           # off by default: event titles are private

[panes]
media = true               # switch any pane's tab off here
shelf = true
tasks = true
agents = true             # coding agents in their own pane
timer = true
power = true
notes = false             # Notes, To-do and Ask start switched off
todo = false
weather = true
ask = false
order = ""                # tab order, set by the arrows in the settings window

[weather]
units = "auto"            # "auto" (follow Windows), "metric" or "imperial"

[media]
lyrics = true             # looks songs up on lrclib.net (sends title and artist)
lyrics_live = true        # follow the song line by line when the lyrics are timed

[breaks]
eyes_min = 0              # minutes between reminders; 0 = off
stretch_min = 0
water_min = 0

[timer]
focus_dnd = true          # a focus session turns on Windows Do Not Disturb
```

A hotkey needs at least one of `Win`, `Ctrl`, `Alt` or `Shift`, plus one key.

## Fullscreen apps and games

Use exe names in the two lists:

```toml
deny_list = ["MyGame.exe"]   # a game Hytte didn't detect
allow_list = ["Code.exe"]    # never hide or shrink for this app
```

`hytte.log` records what Hytte decided, if you need to find out why it hid.

For the complete list of settings, see the [configuration guide](../docs/11-configuration-and-files.md#every-setting).

Next: [8. Updates and troubleshooting](08-updates-and-troubleshooting.md)
