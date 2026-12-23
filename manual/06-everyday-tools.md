# 6. Everyday tools

## Quick controls

<img src="../docs/img/home.png" alt="The Home pane" width="300">

The Home pane has three compact quick controls: **Mic**, **Awake** and **Search**. Volume and brightness sit below, with **Inbox** and **Settings** along the bottom. Inbox opens when there is activity to review. Use [Search](12-search.md) to find a project by name or choose **Open projects**. Search returns to the pane you opened it from.

| Control | Does |
|---|---|
| **Mic** | Mutes every microphone. A red lock stays on the pill. |
| Speaker icon | Mutes your speakers. Scroll over it to change the volume. |
| **Awake** | Keeps the PC awake. Click to cycle: off, one hour, on. |
| **Timer** | Opens the timer card. |
| Volume bar | Drag or scroll to change the volume. |
| **Brightness** | Changes the display the pill is on. Drag and release, scroll, or focus the slider with Tab and press an arrow key. Hytte shows when the display does not expose a brightness control. |
| ▾ on the volume bar | Shows a volume bar for each app making sound. |

## Music

<img src="../docs/img/media.png" alt="The Media pane" width="300">

The Music pane controls whatever is playing, as long as the player reports itself to Windows (most browsers and players do). Drag the timeline to seek, and click the album art to raise the player. The **Lyrics** button and the moon (a sleep timer) are described just below.

## Timer and focus sessions

<img src="../docs/img/timer.png" alt="The Timer pane" width="300">

1. Select **Timer** in pane navigation, choose **Open timer** in Search, or right-click the pill.
2. Open **Countdown** for one or more timers, or **Focus** for a focus session with breaks.
3. Pick the minutes and choose **Start timer** or **Start focus**. You can also scroll to adjust the minutes.

While the pill is closed, the nearest timer appears as a thin progress line. Amber indicates a paused timer or low time remaining. The last minute of a running timer appears in red. Use **Pause** or **Resume** in the Timer pane. A timer survives a restart.

When it ends, an alarm rings for up to two minutes. Choose **Stop alarm** or **+5 min**. After a focus session, Hytte offers your break: 5 minutes, with a 15-minute long break every second round. You can change these in [Settings](07-settings.md).

To save a named focus preset, set the minutes in Timer and choose **Save as preset**. Enter a name and choose **Save preset**. Find it later by name in Search, where you can also pin it.

## Stopwatch

Open **Stopwatch** from the Timer pane. Start or pause elapsed time, record laps, and choose **Copy** to copy the elapsed time and all laps. You can switch panes while it runs. The stopwatch resets when Hytte exits.

## Multiple countdowns

Open **Countdown** to run up to six countdowns alongside a focus session. Set the minutes and choose **Start timer**. Each countdown has its own pause, extend and stop controls. Running and paused countdowns are saved across restarts. If several finish together, dismiss each alarm to see the next one.

## Lyrics and the sleep timer

<img src="../docs/img/lyrics.png" alt="The lyrics page" width="300"> <img src="../docs/img/sleep.png" alt="The sleep timer" width="300">

**Lyrics.** Click **Lyrics** on the Music pane. The page shows the line being sung with the line before and after. They are on for new installs (older installs keep their setting; the page has a **Turn on** button, and there is a **Show lyrics** switch in [Settings](07-settings.md)). Looking a song up sends its title and artist to [lrclib.net](https://lrclib.net), a free lyrics database, so switch lyrics off if you would rather not. Nothing is looked up unless the page is open, and Hytte keeps lyrics only in memory, for the last 20 songs.

Lyrics are not looked up for video and photo apps (Photos, Movies & TV, Windows Media Player, VLC, mpv, PotPlayer, Netflix and similar): the page says so and nothing is sent. Browsers are not skipped, so a video tab may find nothing.

With timed lyrics the lines glide smoothly from one to the next. The **Live** tick box at the bottom left turns that off, so you see the words to scroll through instead (the choice is kept; it is **Follow the song live** in [Settings](07-settings.md), or `[media] lyrics_live`). **Live** is greyed out and does nothing for songs that have no timed lyrics.

If the database has the words but for a different recording of the song, you see them without timing, scrolling with the mouse wheel. A touchpad moves one line per long stretch of two-finger scroll, so the page doesn't fly past.

**Sleep timer.** Click the moon, then pick 15, 30, 45 or 60 minutes, or **End of track**. In the last 20 seconds the volume of that player fades out, then it pauses, then its volume is put back, so tomorrow's first song isn't silent. Pausing yourself doesn't cancel it. Click the moon again to cancel. Closing Hytte forgets the timer.

## Focus mode

Choose **Start focus** on the timer card.

<img src="../docs/img/focus-done.png" alt="The card when a focus session ends" width="300">

During a session:

- **Windows Do Not Disturb is on**, and goes back to how it was when the session ends. If Hytte closes unexpectedly, it is put back the next time Hytte starts. Hytte uses a Windows setting Microsoft doesn't document, so a Windows update could stop this working. Hytte then still does the next two things. Turn it off with **Do Not Disturb during focus** in [Settings](07-settings.md).
- **Hytte keeps quiet too.** Finished downloads, finished tasks, agent reply cards and CPU warnings wait. When the session ends, one line tells you what you missed ("While you focused: 2 downloads, 1 task failed"). Things that need you still come through: an agent asking permission, the timer itself, and your next meeting.
- **The pill shows a progress line** for the nearest timer, including the focus session.

## Notes

<img src="../docs/img/notes.png" alt="The Notes pane" width="300">

Notes and To-do are **off at first**: switch them on in [Settings](07-settings.md) → **Panes**.

Click the field, type, press **Enter**. The **24 h / Keep** switch decides how long the note stays: a ring shows the time left, and **Keep** (a pin button when you point at a note) keeps it for good. Point at a note for **Copy**, **Keep** and **Delete** (Delete offers **Undo** for a few seconds). Click a note's text to change it.

From a terminal or a script, `hytte note "text"` adds a note (`--keep` makes it stay past 24 hours) and `hytte todo "text"` adds a to-do; with no text they take whatever is piped in, for example `git log -1 --oneline | hytte note`. Nothing sets a hotkey for you.

Set **Open Notes** in [Settings → Hotkeys](07-settings.md#hotkeys) (for example **Win + Alt + J**; the Notes pane has to be on) to open Notes with the cursor ready, from any app. **Esc** takes you straight back. Notes live in `%APPDATA%\Hytte\jot.json` on your PC and nowhere else.

## To-do

<img src="../docs/img/todo.png" alt="The To-do pane" width="300">

The same field adds a to-do. Click the box to tick it: it moves to the bottom and leaves after 24 hours. Click the text to change it; point at a row to delete it.

Use the bell on an unfinished to-do to set a reminder for **15 min**, **1 hour**, or **1 day**. Use **Off** to cancel. Hytte remembers reminders after a restart and delivers overdue reminders the next time it is running. Completing a to-do cancels its reminder.

To save a named focus preset, open Search and enter `save focus 25 Writing`. Search for **Writing** to start it. Use `remove focus Writing` to remove it. Presets can run for 1 to 180 minutes.

## Weather

<img src="../docs/img/weather.png" alt="The Weather pane" width="300"> <img src="../docs/img/weather-ask.png" alt="Choosing a place" width="300">

The first time, the pane asks where to check. Type a town and suggestions appear as you type; use the arrow keys and **Enter**, or click one. You then see the temperature now, today's high and low, and the next five hours. Click the town's name to choose another place.

Not finding your town? If nothing matches for about two seconds, a row appears: **Search more widely for "your town"**. Click it (or press **Enter**) and Hytte asks [OpenStreetMap](https://www.openstreetmap.org) once, which knows many smaller places. Its answers are listed with a credit line, and the same search isn't repeated in a session. Nothing is sent to OpenStreetMap unless you click.

<img src="../docs/img/weather-wide.png" alt="The search more widely row" width="300">

Weather is fetched only when you open the pane and what Hytte has is over 30 minutes old, so a closed pill makes no requests. It comes from [Open-Meteo](https://open-meteo.com) (free for non-commercial use, which is why the pane credits it). Searching sends what you type to Open-Meteo; the forecast sends the town's coordinates. Hytte keeps your place in `place.json` and asks Windows for nothing. Temperatures follow your Windows measurement setting, or `[weather] units`.

## Break reminders

<img src="../docs/img/nudge.png" alt="A break reminder card" width="300">

Off until you choose how often, under **Reminders** in the **Alerts and reminders** section of the settings window: an **eye break** (the 20-20-20 rule: look 20 feet away for 20 seconds, with a countdown), a **stretch** reminder and a **water** reminder. Each shows as a small card on the pill, with **Snooze** (ten minutes) and **Skip**. There is no sound and no popup.

Reminders wait during a focus session, a camera or microphone call, quiet hours, fullscreen and games, while a card is up, and while you are using the pill (pointing at it or typing in it). A reminder that waited shows once, when the way is clear. Five minutes away from the PC counts as a break and restarts the clocks. Two reminders never come back to back.

## Dev servers

Anything listening on a common port (`3000`, `5173`, `8080` and others) appears under **SERVERS** in the Terminal tasks pane. Servers are named after their project folder.

- **Open** opens it in your browser.
- **Stop** stops it, and asks twice.
- **Restart** appears for a server you started from a tracked command.

To list another port, add it to `watch`, or set `show_all = true` ([Settings](07-settings.md#editing-configtoml)).

## Alerts

| Alert | Buttons | Turn it off |
|---|---|---|
| **Browser downloads** show as tasks, then a finished card. | **Open**, **Shelve** | **Notify when a download finishes** in [Settings](07-settings.md) |
| **Resource hogs:** an app using over 70 % of the CPU for 30 seconds, or over 4 GB of memory. | **Kill** (asks twice), **Ignore** | **Alert on CPU or memory hogs** in [Settings](07-settings.md) |
| **Next meeting**, 10 minutes before it starts. Off by default, because titles are private. | **Join**, when there's a link | Turn on with **Warn before calendar events** in [Settings](07-settings.md) |
| **Camera and mic dots** while an app uses them. | | Always on |
| **Camera or microphone starts:** a 3-second card naming the app (not when it stops; not during Focus or quiet hours). | | **Camera or microphone starts** in [Settings](07-settings.md) |
| **A Bluetooth device connects:** "Pixel Buds connected", with its battery when it reports one. | | **Bluetooth device connects** in [Settings](07-settings.md) |

If another card is showing when an alert arrives, it waits its turn instead of being lost. A card that has waited over 30 seconds is dropped.

## Battery

On laptops, the Battery pane shows your charge and time left, and lets you switch between **Saver**, **Balanced** and **Performance**.

Next: [7. Settings](07-settings.md)
