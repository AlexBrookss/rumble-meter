Rumble Meter 1.0.2 fixes a start-up race that could leave the game in a small
box in the corner of the screen.

The host chooses the window it draws the game into by taking the first visible
top-level window of its own process. If the meter was already on screen at that
moment, the host took the meter instead: the game was then drawn into the
meter's 360x130 window in the bottom right corner, and the rest of the screen
stayed blank. The meter now

- waits for the game's own window before it creates its window, and
- stays hidden until the host has clearly taken that window (it writes its
  frame counter into the window title), with a 15 second safety net so the meter
  always shows up on hosts that never touch the title.

If a host still ends up using the meter's window, `rumble-meter.log` now says
so instead of leaving you with a blank screen and no clue.

Rumble Meter shows the game's controller rumble in a small click-through overlay while you play:

- **LOW** (blue) — left / large motor, the deep rumble
- **HIGH** (orange) — right / small motor, the fine buzz
- live percentages, a recent-peak tick and about 2 seconds of history
- **F9** shows and hides it; toggle mode by default

**Install:** download `rumble-meter.dll`, copy it into `%LOCALAPPDATA%\larp\mods` and start MiniXS. On first launch the mod writes `rumble-meter.ini` next to the DLL.

See the README for configuration, `auto` mode and limitations.
