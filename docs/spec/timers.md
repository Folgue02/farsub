# Clock, pomodoro and alarm

Decided 2026-11-16. Three widgets sit at the right end of the tab strip (the rightmost
strip when there are columns), left to right: **alarm, pomodoro, clock**. They're slanted
segments; one not in use (no alarm set, pomodoro not started) is a thin empty stripe and
widens to show its time when used. They're hidden when the strip is too narrow
(< 320 points).

- When tabs overflow, they slide under the widgets along a diagonal edge matching the
  segments' slant (not a straight cut). The middle of that slant is the one boundary
  between them: left of it the mouse goes to the tabs, right of it to the widgets
  (no dead band), and a tab scrolled into view stops there.
- **Hover** highlights a segment (like sidebar rows) and shows a tooltip with its state;
  **click** opens its setup dialog (a middle click on the pomodoro opens its tab, below). A segment that's **flashing** after an alert stops
  on a click instead (the next click opens the dialog).
- Commands (palette, Tools menu): Timers: Pomodoro…, Timers: Start / Pause Pomodoro,
  Timers: Open Pomodoro Tab, Timers: Alarm…, Timers: Clock….
- **Pomodoro tab** (decided 2026-11-27): a **middle click** on the pomodoro segment, or
  Timers: Open Pomodoro Tab, opens it at the end of the focused group's tabs, or switches
  to it when it's open (there's one at most). It shows a ring that empties clockwise
  from the top as the phase runs, the time left in the middle with the phase under it
  ("Work", "Short break · paused", "Work · not started"), and a dot per work session of
  the cycle (done ones filled, the current one ringed). Under them: Start / Pause /
  Resume (filled in the phase color), Skip, Reset and a gear that opens the Pomodoro
  dialog; lengths are only edited there (decided: not on the tab). Keys while it's
  focused: Space starts or pauses, S skips, R resets. Work and break use the widget's
  colors, dimmed while paused or waiting; after an alert the ring flashes until the tab
  is clicked or a key is pressed (that key does nothing else). The tab's title is
  "Pomodoro", plus the time left once started; its icon is a small ring and its bar the
  pomodoro color. Like a terminal tab it drags, pins and splits, and file and editing
  commands do nothing there. Closing it doesn't stop the pomodoro, and it isn't kept in
  the workspace.
- **Clock**: local time; 24-hour (default) or 12-hour, seconds optional.
- **Pomodoro**: the classic cycle: work, short break, and a long break after every N
  work sessions (defaults 25 / 5 / 15 minutes, every 4). The segment shows the time left,
  in the work or break color; dimmed while paused or waiting. "Start the next phase
  automatically" (default off): otherwise when a phase ends the next one waits at full
  length until started. Buttons: Start / Pause / Resume, Skip to the next phase, Reset.
  New lengths apply to a phase that hasn't started; a started one keeps its time.
- **Alarm**: one alarm, a local time (HH:MM) with an optional label, once or every day.
  The segment shows its time while set. Ringing clears a one-time alarm (its time stays
  in the dialog for next time); a daily one is set for the next day.
- **Alerts** when a phase ends or the alarm rings: the segment flashes (until clicked),
  plus a system notification and a sound, sent from a background thread so they arrive
  while the window is minimized. Native notifications through the `notify-rust` crate
  (decided 2026-12-05, replacing `osascript`, PowerShell and `notify-send`):
  - macOS: the system notification center, with the Glass sound, posted as Script Editor
    (as `osascript` did). Posting as Terminal was tried and dropped: macOS often keeps
    Terminal's notifications muted, so alerts silently vanished. Showing FarSub as the
    sender needs the newer notification API from a signed, registered FarSub.app.
  - Windows: a toast with the Alarm sound, called directly (no PowerShell process). It
    still shows "Windows PowerShell" as the sender, because FarSub ships as a zip with no
    registered app id; an installer that registers one would let it show FarSub.
  - Linux: the freedesktop notification service over D-Bus (app name FarSub); the sound
    is `canberra-gtk-play` / `paplay`, else the terminal bell.
- **Persistence**: `timers.toml` in the data folder holds the settings, a running
  pomodoro (its end time) and the alarm, so they survive restarts and keep going by the
  wall clock. A phase that ended or an alarm that rang while FarSub was closed alerts on
  the next start ("rang while FarSub was closed"). The file is shared by every FarSub
  window (decided 2026-11-18): each window checks it about once a second and takes
  another window's change (starting a pomodoro, setting the alarm). A due alert's
  notification and sound come from one window only: the first to claim it, by creating
  a marker file for that alert in `timer-alerts/` in the data folder (creating a file that
  exists fails, so the others skip it; markers older than a day are removed). Every
  window still flashes its widget.
- **Dialog keys**: Up/Down (Tab/Shift+Tab) move between rows, typing edits a field,
  Space flips a toggle or presses a button, Enter presses a button or applies the dialog
  and closes it, Esc closes without applying. A bad value (work length 0, time 25:00) is
  refused with a message and the dialog stays.
- **Theme colors** (`[editor]` keys, all optional): `timer_background` (segments),
  `clock`, `pomodoro` (work), `pomodoro_break`, `alarm`, `timer_alert` (the flash).
