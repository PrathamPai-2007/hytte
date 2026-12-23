# 18. Agent control and the pack registry

Two features let things outside Hytte change what runs on your machine: **agents** (through `hytte mcp`) and **downloaded packs** (through `hytte pack`). This section is the security model for both, and the specification of the registry. Read it before changing `cli/mcp.rs`, `cli/mcp_panes.rs`, `cli/pack.rs`, `registry.rs`, `agent_guard.rs` or the `action_run` branch of `pipe_server.rs`.

## The one rule

**Nothing new runs because a program asked. It runs because a person pressed a button on the pill.** Everything below is a way of arranging that.

## Who is on the other end of the pipe

`hytte mcp` is a separate process that an agent starts. It reads `config.toml` and the pack folders itself and writes one-way messages (`hytte_proto::Cmd`) to the daemon's pipe. The pipe is restricted to the current Windows user (DACL, SID in its name), and **the daemon cannot tell which program is on the other end**: every process of yours looks the same. The `clientInfo.name` an MCP client sends is self-declared, so it proves nothing.

So permissions are **not per agent**. They are per **capability**, enforced where a person can see and answer, in the daemon:

| Capability | Tools | What stands in the way |
|---|---|---|
| Read | `pane_list`, `action_list`, `pane_get`, `agent_status`, `events` | Nothing: it shows what the pill already shows. `action_list` gives names and whether they ask "Sure?", never commands. `pane_get` is one pane's text or rows, `agent_status` the agents the pill tracks and whether any waits for you, `events` what happened lately (see below). |
| Show things | `notify`, `card`, `note_add`, `todo_add`, `pane_set` | Unchanged since 1.9.2: they show or store text, and run nothing. |
| Make panes | `pane_create`, `pane_update`, `pane_remove` | The pane is written as a **pack**, so it arrives unanswered: the pill shows its command with **Run** / **Ignore**, and nothing runs until Run. Any edit changes the file's hash and asks again. At most four agent-made panes; only folders the agent made (a `.hytte-agent` marker) can be changed or removed; your own panes are refused. |
| Run an action | `action_run` | The pill shows **"agent: run the action X?"** with Allow / Deny, every time, unless you allowed that action in advance (below). Only a *name* defined in your `config.toml` or an approved pack runs, never a command string. No answer in 30 s is a no. |

<img src="img/agent-action-ask.png" alt="The Allow / Deny card for an agent's action_run" width="480">

(Both cards are drawn by the ignored test `agent_control_snapshots` in `render/snap.rs`; the pack card's twin is `pack-run-card.png`. Each card also has the usual **Dismiss**; on the action card it drops the reply, which the agent reads as "no answer".)

### `action_run`, step by step (`pipe_server.rs`, `run_action_request`)

1. The MCP process checks the name against its own list and sends `Cmd::action_run(name, arg)`.
2. The pipe thread (**not** the MCP process, so a client that skips MCP gets the same treatment) validates the message (`valid_action_id`, arg at most 40 bytes: what the card can show in full), looks the name up in `config.toml` plus approved packs, and refuses an unknown one. The arg then gets the cleaning a pane row's `arg` gets (`scriptpane::clean_arg`); one that would change is refused, so what the Allow card shows is exactly what `HYTTE_ARG` holds.
3. It applies a daemon-wide rate limit (10 a minute), then sends `UiEvent::Ask` and blocks for the answer, like an agent's permission prompt.
4. Only a yes sends **`UiEvent::ActionApproved(name, arg)`**. Nothing that arrives on the pipe can construct that event, and `run_cmd` ignores an `action_run` that reaches it. The UI thread runs it through the usual `run_named_with(.., approved = true)`, which skips the action's own "Sure?" arming (a person just said yes) but keeps the busy check, the timeout and the result card.
5. Every outcome (unknown, rate limited, allowed, denied, no answer) is written to `mcp.log` and sent back as one `Pressed` line, which the agent reads as the tool result.

### Allowing an action in advance

`hytte mcp grant <action>` (in a terminal you typed into) writes `%APPDATA%\Hytte\mcp-grants\<action>.grant`, next to `pack-answers`. `hytte mcp revoke <action>` removes it, `hytte mcp grants` lists them. It is set from the CLI, **not** by a click and never by a tool call, so an agent cannot grant itself anything through MCP. The file holds `agent_guard::grant_hash`: a SHA-256 over the action's name, command and the folder it runs in, each length-prefixed so no value can be split differently to collide. Edit the command, or approve a pack that redefines the name, and the hash no longer matches, so the card comes back. A granted run still goes through the rate limit and is still logged (`started (you allowed this action in advance ...)`).

### Reading back: `pane_get`, `agent_status`, `events`

These three are `Cmd`s with `cmd` = `pane_get` (name in `id`), `agent_status` or `events` (the last number seen in `text`). `pipe_server::answer_query` sends `UiEvent::Query(cmd, reply)` to the UI thread, which owns the model, waits up to 3 s, and writes the JSON string back as one `Pressed` line (the same reply shape as `card --wait` and `action_run`). `ui_state/query.rs` builds the answers (`pane_json`, `agents_json`, `events_json`) and nothing in it mutates the model, except `log_event`, which the `ActionDone` handler calls.

`events` is a ring of the last 100 things that happened, each numbered (`seq`), with a time, `type`, a name and a one-line detail cut to 120 characters. The types: `action_started`, `action_done` (finished, failed or stopped), `agent_ask` (an agent asked for something, with the ask's text), `ask_answered` (`allowed`, `denied` or `dismissed`, then the ask's text), `pack_waiting` (a pane's Run card went up) and `pack_answered` (`run` or `ignore`), and `card_pressed` (the card's id, the button's label). MCP is request and reply, so there are no pushed notifications: a caller passes the `next` number from its previous answer as `since` and gets only what is new. With `wait` (0 to 25 seconds) `hytte mcp` asks the pill again every 500 ms until something new arrives or the time is up, then answers; the daemon stays stateless and each round is an ordinary query. A waiting call holds up the next tool call, since requests are served one at a time. Numbers keep counting after old events fall out of the ring, and the first one after a restart is seeded from the clock (seconds times 1000), so a caller holding a cursor from before a restart still gets everything new.

### What this does and does not protect against

Protects against: an agent that only has the MCP tools (a sandboxed one), a prompt-injected tool call, a runaway loop, a malicious or buggy pack arriving by `hytte pack`.

Does **not** protect against software already running as you with shell or file access. It can edit `config.toml`, write a pack folder with an `.approved` answer into the right place, or call the pipe itself. That is the same threat level the pack approval has always accepted (it keeps the *answer* outside the pack folder so a **downloaded** pack cannot approve itself, not so local malware cannot). Say so plainly in anything user-facing.

`mcp.log` is `%APPDATA%\Hytte\mcp.log`: `unix-seconds <TAB> tool <TAB> target <TAB> result`, fields cut to 200 characters with control characters turned into spaces (so a payload cannot forge a line), about 256 KB and then one old copy (`agent_guard::audit_line`, `audit_to`).

### Step 5 reports the truth

`UiEvent::ActionApproved(name, arg, reply)` carries a reply channel: the UI thread answers `true` only if `run_named_with` really started the action (not paused, not in game mode, not already running, still defined). The tool result says "allowed and started" or "allowed, but it did not start (it is already running, or the pill is paused)", and `mcp.log` records the same.

### A pack that asks again

Pack cards are asked once a session, keyed by folder, `pane.toml` hash and the installed version (`registry::version_of`). An update that changes only a script still asks. Rescans drop keys for packs that are no longer waiting. Install and update clear any old answer before writing the new files. Uninstall clears the answer after successful removal.

### Limits worth knowing

- Events are polled (with an optional `wait`), not pushed; a client that wants a callback has none. `Model::log_event` is where a new kind goes. Changes an agent makes to its own pane files are not events (the Run card, `pack_waiting`, is the sign).
- "Always allow" is a terminal command, not a button on the card: the card's reply is a plain yes or no, shared with agents' permission prompts.
- The rate limits (10 a minute) are per MCP process for the pane tools (`McpIo.limit`) and daemon-wide for `action_run`.
- `pane_create`'s `command` is a command line the *agent* chose, run by `cmd /c` after you press Run. The card shows the first 60 characters, so `mcp_panes::check_command` allows **at most 60 characters** (`MAX_COMMAND`) and collapses runs of whitespace: the whole command is on the card, and padding cannot push the real command off it. A longer one is refused with that reason.

## The pack registry

`hytte pack search | info | install | update | remove | list [name] [--source <https-url|folder>]`.

### Where packs come from

By default `https://raw.githubusercontent.com/PrathamPai-2007/hytte/main/examples/panes`: an `index.json` and one folder per pack, in the Hytte repository itself. `--source` takes another `https://` base or a local folder with the same layout (your own collection, or offline use). Release builds fetch over HTTPS only (`net::fetch`, curl's `--proto =https`); a `--source` folder is read from disk.

### `index.json` (version 1)

```json
{ "version": 1,
  "packs": [
    { "name": "docker",
      "description": "Containers with their status, unhealthy and stopped ones first.",
      "version": "1.0.0",
      "min_hytte": "1.9.3",
      "files": [ { "path": "pane.toml", "sha256": "<64 lower-case hex>", "size": 196 } ] } ] }
```

`registry::parse_index` rejects, with a message naming the pack: a version other than 1; a name that is not its own `packs::prefix` (lower-case letters, digits, `-`, `_`, 20 at most); a duplicate pack; no `pane.toml`; more than 20 files; a file name that is not plain (`safe_file`: letters, digits, `.`, `_`, `-`; no leading dot, no `..`, no separators, 64 at most); a size of 0 or over 64 KB; a hash that is not 64 lower-case hex digits; a repeated file. A leading byte-order mark is tolerated.

### Trust chain

1. HTTPS from the source you chose.
2. Every file must match the **size and SHA-256** the index lists; any mismatch writes **nothing** (all files are fetched and checked in memory before the first write, so there is no half-installed folder).
3. What arrives is still an unanswered pack: the card shows the command and waits for Run.
4. An install or update **forgets any earlier answer** for that folder (`packs::forget_answer`). An answer covers `pane.toml` only, so without this an update could swap a script under an old approval.

The SHA-256 is implemented in `registry.rs` (about 50 lines, tested against the FIPS vectors including a million `a`s), so no hashing crate is linked for one use. The index is trusted only as far as its source: it lists the hashes, so a source that is compromised can list the hashes of bad files. The defence is step 3.

### What each command does

| Command | Behaviour |
|---|---|
| `search [word]` | Lists name, version, description; matches name or description. |
| `info <name>` | Downloads and verifies the files, then prints the pane's command, `every`, each action and its command, the file list and a reminder to read the scripts. Nothing is written. |
| `install <name>` | Refuses packs that need a newer Hytte and detects conflicts with existing files. Verifies the payload, creates the pack files and writes `.hytte-pack.json`. A retained folder can be reused when its files do not conflict. |
| `update [name]` | One pack or all installed. Same version: "up to date". Otherwise fetches and verifies, overwrites the listed files, deletes files the old version had and the new one lacks, and **never touches other files** (your `repo.txt`). |
| `remove <name>` | Only for a folder with the marker; deletes the files the marker lists; if you added files the folder stays and says so. |
| `list` | Installed names and versions. |

An agent-made pane (`.hytte-agent`) and a registry pack (`.hytte-pack.json`) are separate: each tool refuses the other's folders.

Settings uses the catalog bundled from `examples/panes` at build time. Its pack list combines install records with local folders that contain a pane manifest. For a local pane without a usable install record, Settings moves the whole folder outside `panes` after confirmation. The regular pack verifier still runs on bundled files, and Hytte still asks for approval before running the pack.

### Publishing a pack

1. Add a folder under `examples/panes/` with a `pane.toml` (a pack is flat: no sub-folders) and a `README.md` whose first line of prose is its description.
2. Run `./scripts/pack-index.ps1`. It writes the index, hashing the bytes with CR removed (`.gitattributes` keeps `examples/panes/**` LF, which is what GitHub serves) and giving a pack whose files changed a patch bump.
3. Commit the folder and `index.json` together. CI's `./scripts/pack-index.ps1 -Check` fails when they disagree.

To check by hand: `hytte pack info <name> --source examples/panes`, then `install` into a throwaway `%APPDATA%`.

## Testing

- `cli/mcp.rs` (fake `Backend`): the read tools list names only; `action_run` reports the answer, refuses unknown names and bad arguments *before* asking; pane tools produce a pack that waits for Run and are logged; a flood is stopped.
- `ui_state/query.rs`: a pane reads back as the user sees it (text, then rows); events are numbered, polled by cursor and bounded; `agent_status` lists only agents.
- `agent_guard.rs` also covers grants: only for the granted command, case-insensitive names, no name that climbs out of the folder.
- `cli/mcp_panes.rs`: a created pane parses as `State::Pending`; an update changes the hash; bad names, commands and `every`; your panes and unmarked folders are never changed; the four-pane cap; a folder with foreign files is not removed.
- `agent_guard.rs`: the limiter, a log line that cannot be forged, rotation.
- `registry.rs`: the SHA-256 vectors, install, tamper (same size, different bytes), refusing foreign folders and too-new Hytte, update keeping your files, remove, index rejection, `info`.
- `proto`: `action_run` validation.
- `scripts/smoke.ps1` drives the built exe through `hytte mcp` (tools, `pane_list`, `pane_create`, unknown `action_run`, refusing to remove your pane) and through `hytte pack` (install, list, update, remove) against `examples/panes`.
- Not automated: pressing **Allow** on the card (it needs a person). Check by hand: put an `[[action]]` in `config.toml`, call `action_run` from an agent, press Allow, then Deny, then wait 30 s, and read `mcp.log`.
