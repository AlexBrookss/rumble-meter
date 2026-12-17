Rumble Meter 1.0.3 makes the meter work without a controller connected and adds
Vodka compatibility alongside MiniXS (larp).

The previous release hooked `XInputSetState`, which the host does not call when
no controller is connected (or when a pad is driven directly over HID). Rumble
Meter now hooks the host's GameInput device `SetRumbleState` method instead:

- finds the GameInput input/device vtable pair in the host image at runtime —
  no fixed offset, host version or hard-coded address;
- records the title's low/high motor (and trigger) values before the host
  filters or drops the request, then forwards the call unchanged;
- works with MiniXS (larp) and Vodka, with or without a controller;
- keeps the old `XInputSetState` IAT hook as a fallback if the GameInput
  vtable pair is not found.

Also in this release:

- `rumble-meter.log` now names the active hook and the first rumble call's
  source (`GameInput` or `XInput`);
- the README documents installation for both hosts, the new hook and its
  troubleshooting log lines.

**Install:** copy `rumble-meter.dll` into `%LOCALAPPDATA%\larp\mods` for
MiniXS, or into the `mods` folder beside `vodka.exe` for Vodka, then start the
game. On first launch the mod writes `rumble-meter.ini` next to the DLL.

See the README for configuration, `auto` mode and limitations.
