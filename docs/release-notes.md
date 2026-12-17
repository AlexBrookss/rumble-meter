Rumble Meter 1.0.4 adds Linux support for Vodka running through Proton/Wine.

Vodka on Linux launches the same Windows `vodka.exe` under Proton
(umu-launcher) or Wine, so Rumble Meter remains the same Windows DLL loaded by
Vodka's native mod loader — there is no separate Linux build to install:

- copy `rumble-meter.dll` into the `mods` folder beside `vodka.exe` in the
  extracted Linux package (or point `LARP_MODS_DIR` at that folder);
- the GameInput runtime vtable hook, overlay rendering, click-through and F9
  toggle were verified under Wine 11.0;
- `rumble-meter.log` now records the detected Wine version (`wine: ...`) to
  help diagnose Proton/Wine setups;
- the README has a Linux section with install and troubleshooting notes
  (including `any_window = on` if a compositor hides the overlay).

Also included from 1.0.3:

- runtime GameInput device `SetRumbleState` hook, so the meter works with no
  controller connected and with pads driven directly over HID;
- support for both MiniXS (larp) and Vodka on Windows;
- the old `XInputSetState` IAT hook kept as a fallback.

**Install:** copy `rumble-meter.dll` into `%LOCALAPPDATA%\larp\mods` for
MiniXS, or into the `mods` folder beside `vodka.exe` for Vodka on Windows or
Linux, then start the game. On first launch the mod writes `rumble-meter.ini`
next to the DLL.

See the README for configuration, `auto` mode and limitations.
