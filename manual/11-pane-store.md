# 11. The pane store

Install ready-made panes from Settings or the CLI, and review panes an agent creates for you.

## Installing a ready-made pane

Open **Settings → Panes → Browse pane packs** to see the catalog included with Hytte. You can install these packs offline. Use the Settings search field to filter by name or description. Choose **Install** beside a pack, or select the name to read its details first. Review the Run card on the pill and choose **Run** to enable the pack.

You can also browse and install from a terminal.

```powershell
hytte pack search            # see what is available
hytte pack info docker       # see exactly what a pane will run
hytte pack install docker    # download it
```

Hytte then shows a card on the pill with the pane's command and two buttons, **Run** and **Ignore**. **Nothing runs until you press Run.** A new tab appears once you do. (**Dismiss** just hides the card for now; it asks again the next time Hytte starts.)

If a pane is blank, run `hytte doctor` to check for a problem in its manifest, a pending Run card, or a missing command or PowerShell script.

<img src="../docs/img/pack-run-card.png" alt="The card Hytte shows for a new pane: its command, with Run, Ignore and Dismiss" width="520">

The card shows the start of the command, after a note such as "+2 action(s)" when the pane has extra buttons. A long command from the store is cut off, so use `hytte pack info <name>` to read all of it.

Before you press Run, take a minute to read what it does: `hytte pack info <name>` prints the commands. Your Run covers the pane's settings file. It does not cover the scripts next to it, so open the pack's folder (`%APPDATA%\Hytte\panes\<name>`) if you want to read those too.

## What is in the store

| Pane | Shows | You need |
|---|---|---|
| `battery` | charge, charging or not, time left | nothing (it says so on a desktop PC) |
| `resources` | time since boot, CPU, memory | nothing |
| `top-cpu`, `top-memory` | the programs using the most CPU or RAM | nothing |
| `disk-space` | each drive's used space | nothing |
| `wifi` | network name, signal, speed | a Wi-Fi adapter, Windows in English |
| `gpu` | NVIDIA GPU load, memory, temperature | an NVIDIA GPU and its driver |
| `time-zones` | the time in up to six places | nothing (`zones.txt` to choose your own) |
| `net-check` | internet up, latency, DNS | nothing |
| `recycle-bin` | what is in it; a click empties it (asks "Sure?") | nothing |
| `git-repos` | uncommitted and unpushed work in the repos you list | `git`, and a `repos.txt` |
| `docker` | containers, unhealthy first; click one to restart it | Docker Desktop |
| `github-prs`, `github-notifications`, `ci-status` | your pull requests, unread notifications, latest CI runs | the GitHub CLI (`gh`), signed in |
| `ssl-expiry` | days left on the certificate of each host you list | a `hosts.txt` |

Some panes read a small list from a file next to them (`repos.txt`, `hosts.txt`, `zones.txt`). The pack folder holds a `.example` copy: copy it to the name without `.example` and edit it. `hytte pack info <name>` says what a pane needs.

## Keeping them up to date, or removing them

In **Settings → Panes → Pane packs**, choose **Uninstall** beside a pane and confirm. You can also search Settings for `uninstall`. For a catalog pack, Hytte removes the installed files and approval and keeps files you added yourself. You can reinstall the pack in the same folder. For local panes without an install record, Hytte moves the entire folder to `%APPDATA%\Hytte\removed-pane-packs` so you can recover it.

```powershell
hytte pack list              # what you installed
hytte pack update            # bring them all up to date
hytte pack update docker     # just one
hytte pack remove docker     # take it away
```

- An update **asks you again** (you get the Run / Ignore card again), because an update can change what runs.
- Files you added yourself to a pack's folder (for example a `repo.txt`) are never touched by update or remove.
- `hytte pack remove` removes catalog packs. Use Settings to archive a pane you copied by hand.

## Is it safe?

Hytte checks every downloaded file against a fingerprint (SHA-256) listed in the index. If a single byte is different, nothing is installed. After that, the Run button is your safeguard, the same as for any pane. Only press Run on things you understand or trust.

## Using another collection

`--source` points at a different list: a web address (`https://...`) or a folder on your PC that contains an `index.json`.

```powershell
hytte pack search --source C:\my-panes
```

## When an agent wants to add a pane or run something

If you used `hytte setup mcp`, an agent can do more than show cards. Here is what it can do, and what it has to ask you first.

| The agent can... | What you see |
|---|---|
| List your panes and the names of your actions | Nothing. It only reads names, never commands. |
| Read what a pane shows, whether an agent is waiting for you, or what happened lately | Nothing. It only looks at what the pill already shows. |
| Show a card, a note or a to-do, or fill one of your panes | The card, note or to-do, as before. |
| Make a pane (up to four) | The **Run / Ignore** card with the command it chose. The command can be at most 60 characters, so you see all of it. Nothing runs until you press Run. |
| Change or remove a pane **it made** | The same card again after a change. It can never change or remove your own panes. |
| Run one of your actions | **"agent: run the action X?"** with **Allow** and **Deny**, every time. No answer in 30 seconds counts as no. |

<img src="../docs/img/agent-action-ask.png" alt="The card Hytte shows when an agent asks to run one of your actions: Allow, Deny and Dismiss" width="520">

**Dismiss** counts as no, the same as waiting 30 seconds. An agent cannot run any command it makes up: only an action that already exists in your `config.toml` or in an approved pane. It can ask at most ten times a minute.

### Letting one action run without asking

If an agent runs the same safe action all day, you can allow just that one in advance, from a terminal:

```powershell
hytte mcp grant docker-restart    # shows the command you are allowing
hytte mcp grants                  # what is allowed in advance
hytte mcp revoke docker-restart   # ask every time again
```

If the action's command ever changes, you are asked again. An agent cannot do this for itself: it only works from a terminal you typed into.

Everything an agent changes or tries to run is written to `%APPDATA%\Hytte\mcp.log`, one line each, so you can look afterwards.

One honest limit: these checks stop an agent that only has Hytte's tools. A program that already runs on your PC as you could do those things without Hytte, so keep your usual care about what you let run.

## If something goes wrong

| Problem | Fix |
|---|---|
| `download failed ... 404` | The online list is not available (yet). Try again later, or use `--source` with a folder. |
| `... needs Hytte 1.x or newer` | Update Hytte first ([page 8](08-updates-and-troubleshooting.md)). |
| `does not match the index` | The download was changed or damaged. Nothing was installed. Try again; if it keeps happening, do not install it. |
| `already exists and was not installed by hytte pack` | You have a folder of that name. Hytte leaves it alone. Rename or delete it if you want the downloaded one. |
| The Run card never appeared | Check Settings → Panes (there is room for 12 custom panes), and that Hytte is running. |

Back to the start: [Hytte manual](README.md)
