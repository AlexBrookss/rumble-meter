//! Hooks the host's `xinput1_4.dll!XInputSetState` import.
//!
//! The host (MiniXS / larp) hands every rumble the title asks for to
//! `XInputSetState`, connected pad or not, so the values can be read here
//! before they are passed on.
//!
//! The import table slot is found by its resolved address, not by name, so an
//! import by ordinal works as well as one by name.

use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};

use windows_sys::Win32::Foundation::{FARPROC, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Memory::VirtualProtect;

use crate::{CALLS, HIGH, LAST_CALL, LOW, ORIGINAL};

#[repr(C)]
pub struct XInputVibration {
    pub left: u16,
    pub right: u16,
}

#[repr(C)]
struct ImportDescriptor {
    original_first_thunk: u32,
    timestamp: u32,
    forwarder_chain: u32,
    name: u32,
    first_thunk: u32,
}

type RtlImageDirectoryEntryToData =
    unsafe extern "system" fn(*const c_void, u8, u32, *mut u32) -> *mut c_void;

const PAGE_READWRITE: u32 = 0x04;
const IMAGE_DIRECTORY_ENTRY_IMPORT: u32 = 1;

/// Where the host's `XInputSetState` import was patched, 0 while unpatched.
pub static SLOT: AtomicUsize = AtomicUsize::new(0);

/// Replaces the host's import-table entry and returns where it was patched.
pub unsafe fn install(host: HMODULE) -> Result<usize, &'static str> {
    if host.is_null() {
        return Err("no host module");
    }

    let xinput = GetModuleHandleW(wide("xinput1_4.dll").as_ptr());
    if xinput.is_null() {
        return Err("xinput1_4.dll is not loaded (SDL path?)");
    }
    let target: FARPROC = GetProcAddress(xinput, c"XInputSetState".as_ptr().cast());
    let Some(target) = target else {
        return Err("xinput1_4.dll has no XInputSetState export");
    };
    let target = target as usize;

    let ntdll = GetModuleHandleW(wide("ntdll.dll").as_ptr());
    if ntdll.is_null() {
        return Err("ntdll.dll not loaded");
    }
    let proc: FARPROC = GetProcAddress(ntdll, c"RtlImageDirectoryEntryToData".as_ptr().cast());
    let Some(proc) = proc else {
        return Err("ntdll!RtlImageDirectoryEntryToData missing");
    };
    let rtl: RtlImageDirectoryEntryToData = std::mem::transmute(proc);

    let base = host as *const u8;
    let mut size = 0u32;
    let directory = rtl(
        base as *const c_void,
        1, // mapped as an image
        IMAGE_DIRECTORY_ENTRY_IMPORT,
        &mut size,
    ) as *const ImportDescriptor;
    if directory.is_null() || size == 0 {
        return Err("host has no import directory");
    }

    let count = (size as usize / std::mem::size_of::<ImportDescriptor>()).min(4096);
    for i in 0..count {
        let descriptor = &*directory.add(i);
        if descriptor.name == 0 {
            break;
        }
        if descriptor.first_thunk == 0 {
            continue;
        }

        // The original thunk table says how many entries this import has; the
        // IAT next to it holds the addresses.
        let mut entries = 512usize;
        if descriptor.original_first_thunk != 0 {
            let names = base.add(descriptor.original_first_thunk as usize) as *const usize;
            let mut n = 0;
            while n < 512 && *names.add(n) != 0 {
                n += 1;
            }
            entries = n.max(1);
        }

        let iat = base.add(descriptor.first_thunk as usize) as *mut usize;
        for k in 0..entries {
            if *iat.add(k) != target {
                continue;
            }

            let slot = iat.add(k);
            let mut old = 0u32;
            if VirtualProtect(slot as *const c_void, std::mem::size_of::<usize>(), PAGE_READWRITE, &mut old) == 0 {
                return Err("VirtualProtect failed on the IAT slot");
            }
            ORIGINAL.store(*slot, Ordering::SeqCst);
            *slot = hooked as *const () as usize;
            let mut restored = 0u32;
            VirtualProtect(slot as *const c_void, std::mem::size_of::<usize>(), old, &mut restored);
            SLOT.store(slot as usize, Ordering::SeqCst);
            return Ok(slot as usize);
        }
    }

    Err("no IAT slot points at XInputSetState")
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// True while the patched slot still points at us.
pub unsafe fn intact() -> bool {
    let slot = SLOT.load(Ordering::Relaxed) as *const usize;
    !slot.is_null() && *slot == hooked as *const () as usize
}

/// Writes our function back into the slot, for hosts that rebuild the import
/// table after the mods are loaded. Returns false when there was nothing to do.
pub unsafe fn repatch() -> bool {
    let slot = SLOT.load(Ordering::Relaxed) as *mut usize;
    if slot.is_null() {
        return false;
    }
    let mut old = 0u32;
    if VirtualProtect(
        slot as *const c_void,
        std::mem::size_of::<usize>(),
        PAGE_READWRITE,
        &mut old,
    ) == 0
    {
        return false;
    }
    *slot = hooked as *const () as usize;
    let mut restored = 0u32;
    VirtualProtect(slot as *const c_void, std::mem::size_of::<usize>(), old, &mut restored);
    true
}

/// The host's `XInputSetState`, with the values noted down first.
unsafe extern "system" fn hooked(index: u32, vibration: *const XInputVibration) -> u32 {
    if !vibration.is_null() {
        let left = (*vibration).left;
        let right = (*vibration).right;
        LOW.store(left, Ordering::Relaxed);
        HIGH.store(right, Ordering::Relaxed);
        LAST_CALL.store(crate::util::ticks(), Ordering::Relaxed);
        let count = CALLS.fetch_add(1, Ordering::Relaxed) + 1;
        if count == 1 {
            crate::util::log(&format!("first rumble call: left={left} right={right} slot={index}"));
        }
    }

    let original = ORIGINAL.load(Ordering::Relaxed);
    if original == 0 {
        return 1167; // ERROR_DEVICE_NOT_CONNECTED
    }
    let call: unsafe extern "system" fn(u32, *const XInputVibration) -> u32 =
        std::mem::transmute(original);
    call(index, vibration)
}
