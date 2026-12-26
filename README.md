<p align="center">
  <img src="crates/hytte/assets/logo.png" alt="Hytte logo" width="96">
</p>

# Hytte

**A smart little notch for the top of your Windows 11 screen.**

Hytte puts a small pill at the top-centre of your screen. It stays quiet until something worth knowing happens: a build finishes, an AI agent needs your answer, music plays, a timer ends, or you drag a file toward the top. Then it opens, shows what matters, and tucks itself away.

It keeps keyboard focus in your current app until you choose to type in the pill. Both the pill and terminal command come in one `hytte.exe`.

<p align="center">
  <img src="docs/img/home.png" alt="Home with aligned volume and brightness controls" width="420"><br>
  <img src="docs/img/inbox.png" alt="Inbox with activity filters and Clear all" width="420">
</p>

## Highlights for v1.14.0

- **Personalize Home.** Save different layouts for Personal, Work and Gaming. [Explore profiles and flows](docs/profiles-and-flows.md).
- **Adjust the pill.** Choose black Obsidian or translucent Aurora, and match idle opacity to the open pill or set it separately.
- **Faster Spotify feedback.** The idle pill can show play and pause changes while Windows catches up.

## Highlights for v1.13.0

- **Search and capture.** Press **Win + Shift + Q** to calculate or convert units inline. Convert currencies using rates fetched online, or save a note, to-do or scheduled reminder.
- **A dedicated Timer pane.** Run multiple countdowns alongside Focus, and record laps in Stopwatch.
- **Organize files and edit screenshots.** Pin Shelf items and group them into collections. Zoom, rotate, crop and redact screenshots before copying or saving.
- **Install and remove pane packs from Settings.** Install from the included offline catalog and archive older local panes.
- **Catch up in Inbox.** Pin completed activity, expand repeat groups, or snooze items for 15 minutes.

## What it does

- **Watches long commands.** Spinner, timer, then a tick or a cross, with **Copy error** and **Rerun** when one fails.
- **Follows AI agents** (Claude Code, Codex, OpenCode, Gemini CLI, Antigravity, Cursor, Copilot CLI). The pill turns amber when one needs you, and permission requests get **Allow** and **Deny** buttons.
- **Shows dev servers** on common ports, with **Open**, **Stop** and **Restart**.
- **Holds files** while you switch windows (the shelf), with one-click image, PDF, text and QR tools. Win+Shift+S screenshots land there too.
- **Plays music for you:** controls, a timeline, lyrics that follow the song, and a sleep timer.
- **Quick controls:** mute microphones and speakers, keep the PC awake, per-app volume.
- **Timer and focus sessions** that switch on Windows Do Not Disturb and tell you what you missed.
- **Live cards from your scripts:** progress, icons and buttons, and `--wait` to ask a question and get the answer back.
- **Your own panes,** filled by a command Hytte runs while the pane is open, or by your scripts. Sixteen ready-made packs are in `examples/panes`, and `hytte pack install <name>` fetches them with a checksum.
- **Agents can talk back.** `hytte setup mcp` gives Claude Code and Codex tools to show a card, ask you with buttons, add a note, and (only with your Run or Allow) add a pane or run one of your actions. Agents inside WSL work too (`hytte setup agents --wsl`).
- **Move it.** Drag the pill's top edge sideways; each monitor remembers its place.
- **Notes, a to-do list and the weather**, typed straight into the pill.
- **Asks a small AI model on your own PC** (through Ollama, which you install yourself): one question, one answer, plus Explain, Summarise and Shorten on a clip, a file or a failed command. Nothing leaves your machine.
- **Break reminders** for your eyes, your back and your water bottle.
- **Alerts** for downloads, runaway CPU or memory, your next meeting, camera and microphone use, and battery.
- **Gets out of the way** of games and fullscreen apps, and can stay out of screenshots and screen shares.
- **Updates itself.** Six colour skins (one following your Windows accent colour) or one of your own, and every pane can be switched off or reordered.

## Install

You need **Windows 11 (22H2 or newer, 64-bit)**.

1. Download `hytte.exe` for x64 or `hytte-arm64.exe` for ARM64 from the [manual release on GitHub](https://github.com/PrathamPai-2007/hytte/releases). The Windows executable is unsigned. Install 1.13.2 once to enable automatic updates for future releases. See [Updating](manual/08-updates-and-troubleshooting.md#updating).
2. Put it in a permanent folder you can write to, such as `C:\Tools\Hytte`.
3. Run it. The pill appears and a tray icon is added.
   To install 1.12.2 with Scoop, run `scoop bucket add hytte https://github.com/PrathamPai-2007/hytte`, then `scoop install hytte`.
4. Tray icon → **Set up terminal integration** (tracks your commands) and **Connect AI agents** (if you use them).

Unsigned downloads may trigger SmartScreen. Get executables from the official release page. In-app updates require a trusted Windows signature.

<details>
<summary>Build it yourself instead</summary>

Install [Rust](https://rustup.rs) and the Visual Studio Build Tools ("Desktop development with C++"), then:

```powershell
git clone https://github.com/PrathamPai-2007/hytte.git
cd hytte
cargo build --release     # hytte.exe ends up in target\release\
```
</details>

## Try it

```powershell
hytte run -- npm run build        # watch one command on the pill
hytte notify "Backup finished"    # a card from your own script
hytte card --title "Deploy" --progress 40 --id deploy   # a live card you can update
hytte doctor                      # check your setup and how to fix it
```

Point at the pill to open it. Drop a file on it to park it, or open the **Timer** pane for countdowns, Focus and Stopwatch.

## Learn more

- **[Hytte home page](https://hytte-windows.vercel.app)**
- **[The manual](manual/README.md)**: every feature, setting and fix, in plain language.
- **[Developer docs](docs/README.md)**: how Hytte works inside, and how to change it.
- **[What's new in v1.14.0](docs/16-whats-new.md#1140)**
- **[Issues](https://github.com/PrathamPai-2007/hytte/issues)**: something wrong or missing?

## License

MIT. See [LICENSE](LICENSE).
