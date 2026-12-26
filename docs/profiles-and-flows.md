# Home profiles and flows

[Home](img/home-obsidian.png) · [Tools](img/panes/workflow-tools.png) · [Profiles](img/panes/workflow-profile.png) · [Flows](img/panes/workflow-flow.png)

## Navigate

The tab strip shows available panes and disappears when only Home is available. Click a tab or use the mouse wheel to switch panes. Open Inbox from the Home header. Press **Win + Shift + Q** and type **tools** for the searchable pane list.

## Set up your Home

Click the profile name in the Home header and choose Personal, Work or Gaming. Each profile remembers its own three slots. Personal starts with your existing layout. Work starts with Timer, Awake and Search. Gaming starts with Mic, Timer and Awake.

Drag a tile onto another tile to exchange their positions. A click still runs the tile action. In **Settings → Look and feel**, select a profile and change the left, middle and right slots. Duplicate tiles appear once. Hiding every slot leaves Search available.

## Run a flow

Press **Win + Shift + Q** and type **flow**.

| Flow | Layout | Focus | Keep Awake |
| --- | --- | --- | --- |
| Deep work | Work | 50 minutes | 50 minutes |
| Quick focus | Work | 25 minutes | 25 minutes |
| Take a break | Personal | Leaves the timer alone | Off |

Focus flows respect the existing Do Not Disturb preference. They cannot replace a running or paused timer. Keep Awake uses elapsed time, so pausing or stopping Focus does not change its deadline. Layout changes persist.

To run the break flow when a focus timer finishes, set **Settings → Look and feel → After focus** to **Take a break**. By default no flow runs automatically.

## Add a custom flow

Add a table to the end of %APPDATA%\Hytte\config.toml. Each table name becomes a searchable flow. A matching name replaces a starter flow.

```toml
[flows."Writing session"]
profile = "work"
focus_minutes = 35
awake = true
```

All fields are optional. Supply at least one action. Valid profiles are personal, work and gaming. Focus accepts 1–180 minutes. Omit it or use zero to leave the timer alone. With no duration, awake = true stays on until changed. Omit awake to preserve its current state.

For a custom completion flow, set after_focus in the existing [general] section to its exact name. Completion flows cannot start a new focus timer. Flows only change Hytte controls and do not execute shell commands.
