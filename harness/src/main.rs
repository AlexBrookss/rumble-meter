// Test host: imports XInputSetState from xinput1_4.dll like MiniXS does, loads
// the mod, and feeds it a rumble pattern so the hook and the overlay can be
// checked without starting the game.
//
// Pass "burst" as the second argument to rumble for 2 s and go quiet for 3 s,
// which is how the "auto" mode of the meter can be tried out.

use std::ffi::{c_void, OsStr};
use std::os::windows::ffi::OsStrExt;

#[repr(C)]
struct Vibration {
    left: u16,
    right: u16,
}

#[link(name = "xinput")]
extern "system" {
    fn XInputSetState(slot: u32, vibration: *const Vibration) -> u32;
}

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(path: *const u16) -> *mut c_void;
}

fn main() {
    let mut args = std::env::args().skip(1);
    let dll = args.next().expect("usage: vm-harness <path to rumble-meter.dll> [burst]");
    let burst = args.next().as_deref() == Some("burst");

    let wide: Vec<u16> = OsStr::new(&dll).encode_wide().chain(Some(0)).collect();
    let module = unsafe { LoadLibraryW(wide.as_ptr()) };
    if module.is_null() {
        eprintln!("could not load {dll}");
        std::process::exit(1);
    }
    println!("loaded {dll}");

    let mut t = 0.0f32;
    let mut elapsed = 0u64;
    loop {
        t += 0.02;
        let quiet = burst && (elapsed % 5000) >= 2000;
        let (left, right) = if quiet {
            (0, 0)
        } else {
            (
                ((t.sin() * 0.5 + 0.5) * 60000.0) as u16,
                (((t * 2.3).sin() * 0.5 + 0.5) * 30000.0) as u16,
            )
        };
        let vibration = Vibration { left, right };
        let rc = unsafe { XInputSetState(0, &vibration) };
        println!("XInputSetState -> {rc} (left {left}, right {right})");
        elapsed += 40;
        std::thread::sleep(std::time::Duration::from_millis(40));
    }
}
