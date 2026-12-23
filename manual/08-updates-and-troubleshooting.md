# 8. Updates and troubleshooting

## Updating

**Install Hytte 1.13.2 once to get automatic updates.** Hytte 1.13.0 and earlier need this manual upgrade. The Windows executables remain unsigned.

If the old updater reports that the release has no trusted Hytte signature, use the manual steps below.

From 1.13.2, portable installations check for updates and install verified releases automatically by default. Hytte waits until your PC has been idle for at least five minutes and no Hytte task or timer is active before restarting. Turn off **Install updates automatically** to keep receiving update offers. **Check for updates automatically** controls the background check. Both switches are in [Settings](07-settings.md). The tray's **Check for updates** works with either setting.

If you installed through Scoop or WinGet, use that package manager when it carries the new version. To switch to a portable copy, quit Hytte and use the download instructions below in a folder you own.

1. Open [GitHub Releases](https://github.com/PrathamPai-2007/hytte/releases) and choose 1.13.2 or a newer release. Download `hytte.exe` for x64 or `hytte-arm64.exe` for ARM64.
2. Quit Hytte from the system tray. Replace the old executable in its install folder and keep the old filename, including on ARM64.
3. Start Hytte again. The app reads your existing settings, Shelf, and setup from `%APPDATA%\Hytte`.

Hytte checks a signed update manifest and matches the downloaded file to the SHA-256 digest for your architecture. If a new build fails to start, Hytte tries to restore the previous executable.

## Start here

Run this in a new terminal:

```powershell
hytte doctor
```

It checks the pill, `PATH`, your terminals, agents and `config.toml`, and says how to fix each problem. The log is `%APPDATA%\Hytte\hytte.log`.

## Common problems

| Problem | Try this |
|---|---|
| Nothing happens on start | It's probably already running. Check the tray. Only one copy runs. |
| I can't see the pill | A game or fullscreen app is in front, a window shrank it to a thin line (point at the line), or Hytte is paused in the tray. |
| `hytte: daemon not running` | Run `hytte`. Your command still ran. |
| `hytte` isn't recognised | Open a **new** terminal, or run `.\hytte.exe setup` from Hytte's folder. |
| Commands don't show up | Set up terminal integration and open a new terminal. Commands under 3 seconds are hidden on purpose. |
| Agents or terminal tasks show nowhere | **Coding agents** and **Terminal tasks** are both off under Settings → **Panes**. Switch one on ([details](04-ai-agents.md#day-to-day)). |
| An agent never shows up | Tray → **Connect AI agents**, restart the agent, and in Codex trust the hooks with `/hooks`. If the agent runs inside WSL, run `hytte setup agents --wsl` too. |
| I want to see what an agent changed or ran | Open `%APPDATA%\Hytte\mcp.log`: one line per pane change or action attempt ([page 11](11-pane-store.md)). |
| `hytte pack install` fails | See the table at the end of [page 11](11-pane-store.md#if-something-goes-wrong). Nothing is installed when a check fails. |
| An agent can't use the hytte tools | Run `hytte setup mcp`, then start a new agent session. `hytte doctor` says whether Claude Code and Codex have it registered. |
| I moved the pill and want it back | Double-click its top edge, or tray → **Reset pill position**. |
| Old terminals show no tasks after an update | Open a new terminal. |
| A task failed after Ctrl+C | Open a new terminal to get the current hook. |
| The update didn't install | The folder is probably read-only. Move `hytte.exe` under your user folder, or update by hand. |
| `config.toml` warning card | Click it to open the file at the mistake. Your previous settings stay in force. |
| A custom pane is missing, or shows nothing | See [Custom panes](10-custom-panes.md#when-something-is-wrong). A pack has to be approved with **Run** first. |
| A port isn't listed | Add it to `[ports] watch`, or set `show_all = true`. |
| The hotkey does nothing | Another app may own it: Settings → **Hotkeys** says **Taken by another app** in amber. Click the field and press a different combination. |
| A resource warning I don't want | **Ignore** it, raise `[hog] cpu_pct` / `mem_mb`, or set `[hog] enabled = false`. |
| "OCR unavailable" | Install a language pack in *Settings → Time & language → Language & region*. |
| No music controls | The player must report itself to Windows. Most browsers and players do. |
| A console window flashes at start | This happens on Windows 11 before 24H2, and it closes by itself. |
| The pill flickers on hover | [Open an issue](https://github.com/PrathamPai-2007/hytte/issues) with your Windows version and graphics driver. |

## Uninstalling

1. Run `hytte setup --undo` and `hytte setup agents --undo`. If you used them, also `hytte setup agents --wsl --undo` and `hytte setup mcp --undo`.
2. Untick **Launch at startup** in the tray menu, then choose **Quit**.
3. Delete `hytte.exe` and the `%APPDATA%\Hytte` folder.
4. Delete the Hytte shortcut from `%APPDATA%\Microsoft\Windows\Start Menu\Programs`.
5. Optional: remove Hytte's folder from your user `PATH` in *Edit environment variables for your account*.

Back to the [manual](README.md).
