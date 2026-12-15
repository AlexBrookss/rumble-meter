Rumble Meter 1.0.1 hardens start-up. The overlay is unchanged.

- A fault inside the mod's own worker thread is now caught and written to
  `rumble-meter.log`; it can no longer end the game process.
- If the game has not loaded `xinput1_4.dll` yet when the mod starts, the rumble
  hook is retried for a few seconds instead of giving up at once.
- If the game rebuilds its import table after loading mods, the hook is written
  back instead of silently going quiet.

Rumble Meter shows the game's controller rumble in a small click-through overlay while you play:

- **LOW** (blue) — left / large motor, the deep rumble
- **HIGH** (orange) — right / small motor, the fine buzz
- live percentages, a recent-peak tick and about 2 seconds of history
- **F9** shows and hides it; toggle mode by default

**Install:** download `rumble-meter.dll`, copy it into `%LOCALAPPDATA%\larp\mods` and start MiniXS. On first launch the mod writes `rumble-meter.ini` next to the DLL.

See the README for configuration, `auto` mode and limitations.
