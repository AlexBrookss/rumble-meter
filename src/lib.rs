//! rumble-meter: Rumble Meter: shows your controller's rumble on screen.
//!
//! MiniXS (larp) hands the title's rumble to the host by calling
//! `XInputSetState`; this DLL hooks that import in the host module and draws a
//! small overlay with the two motor speeds and a short history, so the rumble
//! can be read without holding the pad.
//!
//! Loaded from `<larp-root>\mods`, `<exe-dir>\mods` or
//! `%LOCALAPPDATA%\larp\mods` like any other mod.

#![allow(non_snake_case, non_upper_case_globals)]

mod config;
mod gameinput;
mod hook;
mod overlay;
mod util;

use core::ffi::c_void;
use std::sync::atomic::{AtomicU16, AtomicU64, AtomicUsize, Ordering};

use windows_sys::Win32::Foundation::{HMODULE, TRUE};
use windows_sys::Win32::System::LibraryLoader::{DisableThreadLibraryCalls, GetModuleHandleW};
use windows_sys::Win32::System::Threading::CreateThread;
use windows_sys::core::BOOL;

/// Left (low frequency) motor, 0..=65535, as the host last set it.
pub static LOW: AtomicU16 = AtomicU16::new(0);
/// Right (high frequency) motor, 0..=65535.
pub static HIGH: AtomicU16 = AtomicU16::new(0);
/// `GetTickCount64` of the last rumble call.
pub static LAST_CALL: AtomicU64 = AtomicU64::new(0);
/// How many rumble calls were seen.
pub static CALLS: AtomicU64 = AtomicU64::new(0);
/// The host's own `XInputSetState`.
pub static ORIGINAL: AtomicUsize = AtomicUsize::new(0);

/// Notes the latest rumble request seen by either hook and logs the first one.
pub fn record_rumble(left: u16, right: u16, source: &str, triggers: Option<(f32, f32)>) {
    LOW.store(left, Ordering::Relaxed);
    HIGH.store(right, Ordering::Relaxed);
    LAST_CALL.store(util::ticks(), Ordering::Relaxed);
    let count = CALLS.fetch_add(1, Ordering::Relaxed) + 1;
    if count == 1 {
        match triggers {
            Some((left_trigger, right_trigger)) => util::log(&format!(
                "first rumble call ({source}): low={left} high={right} triggers={left_trigger:.2}/{right_trigger:.2}"
            )),
            None => util::log(&format!(
                "first rumble call ({source}): low={left} high={right}"
            )),
        }
    }
}

#[no_mangle]
pub unsafe extern "system" fn DllMain(module: HMODULE, reason: u32, _reserved: *mut c_void) -> BOOL {
    if reason == 1 /* DLL_PROCESS_ATTACH */ {
        DisableThreadLibraryCalls(module);
        // The worker starts once the loader lock is released (see start()).
        CreateThread(
            std::ptr::null(),
            0,
            Some(worker),
            std::ptr::null(),
            0,
            std::ptr::null_mut(),
        );
    }
    TRUE
}

unsafe extern "system" fn worker(_: *mut c_void) -> u32 {
    // Never let a fault in here reach the host: unwinding out of a thread that
    // Windows started, or aborting on a panic, would end the game instead.
    std::panic::set_hook(Box::new(|info| {
        util::log(&format!("panic: {info}"));
    }));
    let _ = std::panic::catch_unwind(|| start());
    0
}

fn start() {
    // Let the loader lock go before touching the file system or the host's
    // import table.
    util::sleep_ms(400);

    let dir = util::module_dir();
    let cfg = config::load(&dir);
    util::init_log(&dir.join("rumble-meter.log"));
    util::log(&format!(
        "rumble-meter {} starting (pid {}, dir {})",
        env!("CARGO_PKG_VERSION"),
        std::process::id(),
        dir.display()
    ));
    if let Some(version) = util::wine_version() {
        util::log(&format!("wine: {version}"));
    }

    if !cfg.enabled {
        util::log("disabled: enabled = off in rumble-meter.ini");
        return;
    }

    let host = unsafe { GetModuleHandleW(std::ptr::null()) };
    if host.is_null() {
        util::log("hook not installed: no host module");
        return;
    }

    // The title's rumble always reaches the host's GameInput device vtable,
    // connected pad or not; hook that first so it works with no controller.
    match unsafe { gameinput::install(host) } {
        Ok(info) => util::log(&format!(
            "gameinput hook installed: device vtable {:#x}, set_rumble {:#x} ({} candidates scanned)",
            info.vtable, info.original, info.candidates
        )),
        Err(why) => util::log(&format!("gameinput hook not installed: {why}")),
    }

    // Keep the XInput IAT hook as a fallback for hosts whose GameInput table
    // is not found; once a GameInput call is seen the fallback stays quiet.
    // `xinput1_4.dll` may not be loaded yet while the host is still mapping the
    // title, so try again for a while instead of giving up on the first miss.
    let mut installed = Err("not tried");
    for attempt in 0..40 {
        if attempt > 0 {
            util::sleep_ms(250);
        }
        installed = unsafe { hook::install(host) };
        if installed.is_ok() {
            break;
        }
    }
    match installed {
        Ok(slot) => util::log(&format!("hook installed: XInputSetState IAT slot {slot:#x}")),
        Err(why) => {
            util::log(&format!("hook not installed: {why}"));
        }
    }

    util::log(&format!(
        "overlay: key {} mode {}",
        cfg.key_name,
        if cfg.auto { "auto" } else { "toggle" }
    ));

    unsafe { overlay::run(cfg) };
}
