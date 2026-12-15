# Rumble Meter

**See your controller's rumble on screen.**

Rumble Meter is a tiny overlay mod for **MiniXS (larp)** that draws the game's controller vibration in the corner of the screen: two motor bars, live percentages, a peak marker and the last couple of seconds of history.

It was built for **MiniXS 2.2.1** and works with any game that MiniXS sends to an Xbox controller.

![The Rumble Meter overlay](docs/screenshot.png)

---

## Why would I want this?

A controller tells you things through vibration that a keyboard and mouse cannot. The fishing minigame, lock-on feedback, weapon handling, a car engine at the limit — all of it is easy to miss when the pad is just sitting on the desk.

Rumble Meter turns those cues into something you can see:

- Play with **keyboard and mouse** and still get the game's rumble feedback.
- Check what a pad is actually being asked to do while you tune a setup.
- Keep the feedback visible on stream or in a recording.
- Notice subtle cues you would otherwise miss.

## What the two bars mean

Xbox controllers have **two separate rumble motors**, one in each grip, and games drive them independently. Rumble Meter shows both, one bar each.

| Bar | Motor | What it feels like | Typical in-game cues |
| --- | --- | --- | --- |
| **LOW** (blue) | Left / large motor | A deep, heavy, slow shake | Engines, crashes, explosions, heavy landings, big impacts, bass-heavy weapons |
| **HIGH** (orange) | Right / small motor | A fast, buzzy, tickly vibration | Fine feedback: fishing line tension, clicks, lock-on ticks, light weapon recoil, surface texture |

A few details:

- **The percentage** next to each bar is the current strength of that motor, from 0% (off) to 100% (full).
- **The thin white tick** on each bar is the recent peak. It marks the strongest point of the last second or so and then slowly slides back down, so a short burst is still visible after the bar itself drops.
- **The line at the bottom** is the combined history of the last ~2 seconds (whichever motor was stronger at that moment). A flat line means no rumble; spikes mean bursts.
- **`F9 on`** in the top-right corner is the current hotkey and whether the meter is enabled.

The names **LOW** and **HIGH** come from the XInput/Xbox documentation: "low frequency" (left) and "high frequency" (right) motors. Rumble Meter shows the values the game asks the host to send to the pad, so the bars move even when **no controller is connected** — which is exactly what makes it useful with a keyboard.

## Requirements

- Windows 10 or 11, 64-bit.
- MiniXS (larp) 2.2.x.
- The game set to **borderless or windowed** mode. The overlay is a normal window and cannot draw over exclusive fullscreen.
- An Xbox-compatible controller is optional. The meter reads what the game requests, so it works without one.

## Installation

1. Download `rumble-meter.dll` from the [Releases](../../releases) page.
2. Create the folder `%LOCALAPPDATA%\larp\mods` if it does not exist.
3. Copy `rumble-meter.dll` into that folder.
4. Start MiniXS and the game.

The meter appears in the bottom-right corner of the game window. Press **F9** to hide or show it.

On first start the mod writes `rumble-meter.ini` next to the DLL. The log is written to `rumble-meter.log` in the same folder.

MiniXS loads mods from several places, so the DLL also works from `<MiniXS folder>\mods` or the mods folder next to the launcher. `%LOCALAPPDATA%\larp\mods` is the recommended one.

### Updating or uninstalling

- Close the game, replace or delete the DLL, start the game again. Windows locks a DLL while it is loaded, so a restart is required.
- Deleting `rumble-meter.ini` restores the defaults.
- The log and the ini are optional; only the DLL is needed.

## Usage

| Key | Action |
| --- | --- |
| **F9** | Show / hide the meter (default) |

The hotkey is configurable. In the default `toggle` mode the meter stays on screen until you press the key again. In `auto` mode it only appears while the pad is rumbling and disappears about a second after the rumble stops; the key then switches the whole meter on and off.

The meter is click-through, never steals focus, and hides itself when you switch to another program (unless `any_window = on`).

## Configuration

Edit `%LOCALAPPDATA%\larp\mods\rumble-meter.ini` and restart the game. Every option is optional; unknown lines are ignored.

```ini
; off disables the mod without removing the DLL
enabled = on

; F1..F24, A..Z, 0..9, Numpad0..9, Insert, Delete,
; Home, End, PageUp, PageDown, Tab, Space, Enter,
; Backspace, CapsLock, ScrollLock, Pause
key = F9

; toggle = key shows/hides; auto = only while rumbling
mode = toggle

; window opacity, 80..255
alpha = 235

; distance from the screen corner, 1080p pixels
margin = 36

; toggle mode: show the meter at start
start_visible = on

; on = stay visible when another program is focused
any_window = off

; on = log one rumble sample per second
debug = off
```

## How it works

MiniXS receives the game's rumble requests and passes them to Windows with `XInputSetState`. Rumble Meter loads inside the MiniXS process (like any other MiniXS mod) and replaces that one import with its own tiny wrapper. The wrapper notes the two motor values, forwards the call unchanged, and the overlay paints them on screen.

- No game files are modified.
- The game keeps vibrating exactly as before; the hook only observes.
- If the host does not use the XInput path, the mod logs why and stays out of the way.

## Limitations

- **Exclusive fullscreen:** the overlay cannot appear there. Use borderless/windowed.
- **XInput only:** DualSense pads that MiniXS drives directly over HID (adaptive triggers, HID rumble) bypass `XInputSetState` and are not shown.
- **Grip motors only:** the two bars are the left and right grip motors. Trigger/impulse-trigger motors are not part of this signal.
- **Requested values, not measured values:** the meter shows what the game asks the pad to do. Actual pad strength can differ slightly.
- **MiniXS specific:** the DLL expects the MiniXS mod loader and its XInput path.

## Troubleshooting

Open `rumble-meter.log` in the mods folder after starting the game.

| Log line | Meaning |
| --- | --- |
| `hook installed: XInputSetState IAT slot ...` | Working. The meter should be visible. |
| `hook not installed: xinput1_4.dll is not loaded` | MiniXS is using a different controller path (e.g. SDL/DualSense). |
| `hook not installed: no IAT slot points at XInputSetState` | The host does not import that function the expected way. |
| `overlay: the host took the meter's window instead of its own; restart the game` | The host drew the game into the meter's window. Restart the game. |
| `disabled: enabled = off` | Set `enabled = on` in the ini. |

The meter needs a game restart after any DLL or ini change.

## Building from source

Requires Rust stable with the MSVC toolchain and the Windows SDK.

```powershell
cargo build --release
```

The DLL is written to `target\release\rumble_meter.dll` (Rust replaces the dash in the crate name). Copy it into `%LOCALAPPDATA%\larp\mods` as `rumble-meter.dll`.

A small test host lives in `harness\`. It imports `XInputSetState` the same way MiniXS does, loads the DLL and feeds it a pattern, so the hook and overlay can be checked without launching the game:

```powershell
cd harness
cargo build --release
target\release\vm-harness.exe ..\target\release\rumble_meter.dll burst
```

`burst` rumbles for two seconds, goes quiet for three, and repeats — handy for trying `mode = auto`.

## Repository layout

```
src/
  lib.rs      DllMain, worker thread, start-up
  config.rs   ini parsing and key names
  hook.rs     IAT hook for XInputSetState
  overlay.rs  layered window and GDI drawing
  util.rs     paths, logging, timing
harness/      test host for development
docs/         screenshot
```

## License

MIT. See [LICENSE](LICENSE).

Not affiliated with the MiniXS/larp project. For single-player use.
