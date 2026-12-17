# Rumble Meter

**See your controller's rumble on screen.**

Rumble Meter is a tiny overlay mod for **MiniXS (larp)** and **Vodka** that draws the game's controller vibration in the corner of the screen: two motor bars, live percentages, a peak marker and the last couple of seconds of history.

It works with any game the host sends to a controller.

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

- Windows 10 or 11, 64-bit, or Vodka on Linux through Proton/Wine.
- **Host:** MiniXS (larp) 2.2.x or Vodka.
- The game set to **borderless or windowed** mode. The overlay is a normal window and cannot draw over exclusive fullscreen.
- An Xbox-compatible controller is optional. The meter reads the title's GameInput rumble requests before the host sends or drops them, so it works without a connected controller.

## Installation

1. Download `rumble-meter.dll` from the [Releases](../../releases) page.
2. Copy `rumble-meter.dll` into your host's mods folder:
   - **MiniXS:** `%LOCALAPPDATA%\larp\mods` (create it if it does not exist). `<MiniXS folder>\mods` and the mods folder next to the launcher also work.
   - **Vodka:** the `mods` folder beside `vodka.exe` (or the folder set in `LARP_MODS_DIR`).
   - **Vodka on Linux (Proton/Wine):** the same `mods` folder beside `vodka.exe` inside the extracted Linux package. Use the same Windows `rumble-meter.dll`; no separate Linux build is needed.
3. Start the host and the game.

The meter appears in the bottom-right corner of the game window. Press **F9** to hide or show it.

On first start the mod writes `rumble-meter.ini` next to the DLL. The log is written to `rumble-meter.log` in the same folder.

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

## Linux (Vodka with Proton/Wine)

Vodka's Linux package runs the Windows `vodka.exe` through Proton (umu-launcher) or Wine, so Rumble Meter remains a Windows DLL loaded by the same mod loader. Copy `rumble-meter.dll` into the `mods` folder beside `vodka.exe` in the extracted `vodka` directory (or set `LARP_MODS_DIR` to that folder). The ini and log are written next to the DLL in the same folder.

The GameInput vtable hook, overlay drawing, click-through and F9 toggle were verified under Wine 11.0. Rendering over Proton/XWayland and Steam Deck/gamescope depends on the desktop compositor and window manager; keep the game in borderless/windowed mode. If the meter stays hidden while the game is focused, set `any_window = on` in `rumble-meter.ini`. The log records the Wine version (`wine: ...`) when running under Wine or Proton.

## Configuration

Edit `rumble-meter.ini` next to the DLL (for MiniXS: `%LOCALAPPDATA%\larp\mods\rumble-meter.ini`; for Vodka: the `mods` folder beside `vodka.exe`) and restart the game. Every option is optional; unknown lines are ignored.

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

MiniXS (larp) and Vodka expose Xbox GameInput through their built-in `gameinput.dll` layer. The title sends every rumble request to the GameInput device's `SetRumbleState` method (the device COM vtable's `0x50` slot, `set_rumble` in the host source).

Rumble Meter loads inside the host process (like any other native mod) and finds the GameInput input/device vtable pair in the host image at runtime — no fixed host version, address or offset is assumed. It replaces the device vtable's `SetRumbleState` slot with its own wrapper, notes the two motor values (and trigger levels), then forwards the call unchanged. The host still decides whether and how to vibrate a real pad.

Because the wrapper runs before the host filters or forwards the request, the bars work with **no controller connected** (keyboard/mouse play with the host's stand-in gamepad) and for pads the host drives directly over HID. If the GameInput vtable pair cannot be found, the mod falls back to the previous `XInputSetState` IAT hook.

- No game files are modified.
- The game keeps vibrating exactly as before; the hook only observes.
- The host is not patched on disk; everything is found and applied in memory at startup.

## Limitations

- **Exclusive fullscreen:** the overlay cannot appear there. Use borderless/windowed.
- **GameInput only on the main path:** the mod reads the title's GameInput rumble requests. A host path that bypasses GameInput can only be seen by the fallback `XInputSetState` hook, which needs a connected pad.
- **Grip motors only:** the two bars are the left and right grip motors. Trigger levels are seen in the log, but trigger/impulse-trigger motors are not part of this signal.
- **Requested values, not measured values:** the meter shows what the game asks the pad to do. Actual pad strength can differ slightly.
- **Host specific:** expects the MiniXS/larp/Vodka native mod loader and their GameInput layer.

## Troubleshooting

Open `rumble-meter.log` in the mods folder after starting the game.

| Log line | Meaning |
| --- | --- |
| `gameinput hook installed: device vtable ...` | Working. The meter should be visible and works without a controller. |
| `wine: ...` | Running under Wine/Proton (normal on Vodka Linux). |
| `first rumble call (GameInput): ...` | The title's rumble requests are being seen. |
| `gameinput hook not installed: ...` | The GameInput vtable was not found; the mod falls back to the `XInputSetState` hook. |
| `hook installed: XInputSetState IAT slot ...` | Fallback working (needs a connected controller). |
| `hook not installed: xinput1_4.dll is not loaded` | Neither hook is active; the host is using a different controller path. |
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
  lib.rs        DllMain, worker thread, start-up
  config.rs     ini parsing and key names
  gameinput.rs  runtime GameInput device vtable hook (works without a pad)
  hook.rs       XInputSetState IAT fallback hook
  overlay.rs    layered window and GDI drawing
  util.rs       paths, logging, timing
harness/        test host for development
docs/           screenshot
```

## License

MIT. See [LICENSE](LICENSE).

Not affiliated with the MiniXS/larp project. For single-player use.
