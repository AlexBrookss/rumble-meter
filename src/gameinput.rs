//! Hooks the host's GameInput `IDevice::SetRumbleState` (the device COM
//! vtable's `0x50` slot, named `set_rumble` in larp/MiniXS and Vodka).
//!
//! The title always sends its rumble requests to this method, connected pad
//! or not. The hosts' own `set_rumble` may drop them before calling
//! `XInputSetState` (larp drops the keyboard stand-in's requests when no pad
//! took it over; Vodka skips XInput for empty slots), so hooking the GameInput
//! device table is the reliable place to see every request.
//!
//! The host's GameInput implementation keeps two static COM vtables in its
//! image: the input object (`Table<22>`) and the device (`Table<21>`). Both
//! share the same `no_interface` and `add_ref` pointers; the input table also
//! has `register_other` twice at `0x50`/`0x58`, while the device table has
//! `set_rumble` at `0x50` and a distinct unsupported stub at `0x58`. That pair
//! is found by scanning the host image at runtime, so no host version or
//! fixed RVA is assumed.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use windows_sys::Win32::Foundation::HMODULE;
use windows_sys::Win32::System::Memory::{
    VirtualProtect, VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT, PAGE_EXECUTE,
    PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_NOACCESS,
    PAGE_READONLY, PAGE_READWRITE, PAGE_WRITECOPY,
};

/// Number of pointers in the GameInput device COM vtable.
const TABLE_WORDS: usize = 21;
/// `IDevice::SetRumbleState` at byte offset `0x50` (index 10).
const SET_RUMBLE_SLOT: usize = 10;
/// `IGameInput`'s `RegisterGuideButtonCallback` and
/// `RegisterKeyboardLayoutCallback` share `register_other` at `0x50`/`0x58`.
const DUPLICATE_SLOT_LO: usize = 10;
const DUPLICATE_SLOT_HI: usize = 11;

type SetRumble = unsafe extern "system" fn(*const c_void, *const [f32; 4]);

static SLOT: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static SEEN: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy)]
struct Region {
    start: usize,
    end: usize,
}

struct Candidate {
    at: usize,
    words: [usize; TABLE_WORDS],
}

pub struct Installed {
    pub vtable: usize,
    pub original: usize,
    pub candidates: usize,
}

/// Whether a request came through the hooked GameInput method. Once true, the
/// `XInputSetState` fallback stays quiet so the two hooks cannot fight over
/// the displayed values.
pub fn seen() -> bool {
    SEEN.load(Ordering::Acquire)
}

fn protection_base(protect: u32) -> u32 {
    protect & 0xff
}

fn is_readable(protect: u32) -> bool {
    if protect & PAGE_GUARD != 0 {
        return false;
    }
    matches!(
        protection_base(protect),
        PAGE_READONLY
            | PAGE_READWRITE
            | PAGE_WRITECOPY
            | PAGE_EXECUTE_READ
            | PAGE_EXECUTE_READWRITE
            | PAGE_EXECUTE_WRITECOPY
    )
}

fn is_executable(protect: u32) -> bool {
    if protect & PAGE_GUARD != 0 || protection_base(protect) == PAGE_NOACCESS {
        return false;
    }
    matches!(
        protection_base(protect),
        PAGE_EXECUTE | PAGE_EXECUTE_READ | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY
    )
}

/// `SizeOfImage` from the main module's PE headers, or 0 if the headers are
/// not readable/valid. Keeping the walk inside the image avoids stopping at
/// an uncommitted gap or wandering into the next allocation.
unsafe fn image_size(base: usize) -> usize {
    let bytes = base as *const u8;
    if std::ptr::read_unaligned(bytes as *const u16) != 0x5A4D {
        return 0;
    }
    let e_lfanew = std::ptr::read_unaligned(bytes.add(0x3c) as *const u32) as usize;
    if e_lfanew == 0 || e_lfanew > 0x1000 {
        return 0;
    }
    let nt = bytes.add(e_lfanew);
    if std::ptr::read_unaligned(nt as *const u32) != 0x0000_4550 {
        return 0;
    }
    // SizeOfImage is at offset 56 in both the PE32 and PE32+ optional header.
    std::ptr::read_unaligned(nt.add(24 + 56) as *const u32) as usize
}

/// The host image's readable and executable regions. Walking the main module
/// with `VirtualQuery` avoids parsing every section header and copes with
/// image protection changes after the loader has relocated the static tables.
unsafe fn host_image(base: usize) -> (Vec<Region>, Vec<Region>) {
    let mut readable = Vec::new();
    let mut executable = Vec::new();
    let image = image_size(base);
    if image == 0 {
        return (readable, executable);
    }
    let limit = base.saturating_add(image);
    let mut addr = base;
    while addr < limit {
        let mut info: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
        let got = VirtualQuery(
            addr as *const c_void,
            &mut info,
            std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
        );
        if got == 0 {
            break;
        }
        let start = info.BaseAddress as usize;
        let end = start.saturating_add(info.RegionSize).min(limit);
        if end <= addr {
            break;
        }
        if info.State == MEM_COMMIT && info.AllocationBase as usize == base {
            if is_readable(info.Protect) {
                readable.push(Region { start, end });
            }
            if is_executable(info.Protect) {
                executable.push(Region { start, end });
            }
        }
        addr = end;
    }
    (readable, executable)
}

fn in_regions(regions: &[Region], addr: usize) -> bool {
    regions
        .iter()
        .any(|region| addr >= region.start && addr < region.end)
}

unsafe fn read_word(at: usize) -> usize {
    std::ptr::read_unaligned(at as *const usize)
}

/// Finds every static table in the host image that looks like a COM vtable
/// whose `AddRef` and `Release` share one function (`slot[1] == slot[2]`).
unsafe fn scan_candidates(readable: &[Region], executable: &[Region]) -> Vec<Candidate> {
    let stride = std::mem::size_of::<usize>();
    let table_bytes = TABLE_WORDS * stride;
    let mut found = Vec::new();
    for region in readable {
        let mut at = region.start;
        while at.saturating_add(table_bytes) <= region.end {
            let p1 = read_word(at + stride);
            let p2 = read_word(at + 2 * stride);
            if p1 != p2 || p1 == 0 {
                at += stride;
                continue;
            }
            let p0 = read_word(at);
            if p0 == 0 || p0 == p1 || !in_regions(executable, p0) || !in_regions(executable, p1) {
                at += stride;
                continue;
            }
            let mut words = [0usize; TABLE_WORDS];
            words[0] = p0;
            words[1] = p1;
            words[2] = p2;
            let mut all_code = true;
            for (index, entry) in words.iter_mut().enumerate().skip(3) {
                let value = read_word(at + index * stride);
                if !in_regions(executable, value) {
                    all_code = false;
                    break;
                }
                *entry = value;
            }
            if all_code {
                found.push(Candidate { at, words });
                if found.len() >= 256 {
                    return found;
                }
            }
            at += stride;
        }
    }
    found
}

/// Picks the device vtable by pairing it with the input object's vtable.
fn find_device(candidates: &[Candidate]) -> Result<usize, String> {
    let input_like: Vec<&Candidate> = candidates
        .iter()
        .filter(|c| c.words[DUPLICATE_SLOT_LO] == c.words[DUPLICATE_SLOT_HI])
        .collect();
    let device_like: Vec<&Candidate> = candidates
        .iter()
        .filter(|c| c.words[DUPLICATE_SLOT_LO] != c.words[DUPLICATE_SLOT_HI])
        .collect();

    let mut matches: Vec<usize> = Vec::new();
    for input in &input_like {
        for device in &device_like {
            if device.at == input.at {
                continue;
            }
            if device.words[0] == input.words[0]
                && device.words[1] == input.words[1]
                && device.words[2] == input.words[2]
                && !matches.contains(&device.at)
            {
                matches.push(device.at);
            }
        }
    }

    if matches.len() == 1 {
        return Ok(matches[0]);
    }
    if matches.len() > 1 {
        return Err(format!(
            "found {} candidate device vtables at {}",
            matches.len(),
            matches
                .iter()
                .map(|at| format!("{at:#x}"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if device_like.len() == 1 && input_like.is_empty() {
        return Ok(device_like[0].at);
    }
    Err(format!(
        "no matching GameInput input/device vtable pair ({} candidates: {} input-shaped, {} device-shaped)",
        candidates.len(),
        input_like.len(),
        device_like.len()
    ))
}

/// Patches the device vtable's `SetRumbleState` slot. Safe to call from the
/// worker thread only after the loader lock is released.
pub unsafe fn install(host: HMODULE) -> Result<Installed, String> {
    if host.is_null() {
        return Err("no host module".into());
    }
    let base = host as usize;
    let (readable, executable) = host_image(base);
    if readable.is_empty() || executable.is_empty() {
        return Err("host image has no readable or executable regions".into());
    }
    let candidates = scan_candidates(&readable, &executable);
    let vtable = find_device(&candidates)?;
    let slot = (vtable + SET_RUMBLE_SLOT * std::mem::size_of::<usize>()) as *mut usize;
    let original = *slot;
    if original == 0 {
        return Err("device vtable set_rumble slot is null".into());
    }
    let hook = hooked_set_rumble as *const () as usize;
    if original == hook {
        return Err("device vtable already points at our hook".into());
    }

    let mut old = 0u32;
    if VirtualProtect(
        slot as *const c_void,
        std::mem::size_of::<usize>(),
        PAGE_READWRITE,
        &mut old,
    ) == 0
    {
        return Err("VirtualProtect failed on the GameInput device vtable".into());
    }
    ORIGINAL.store(original, Ordering::SeqCst);
    *slot = hook;
    let mut restored = 0u32;
    VirtualProtect(
        slot as *const c_void,
        std::mem::size_of::<usize>(),
        old,
        &mut restored,
    );
    SLOT.store(slot as usize, Ordering::SeqCst);
    Ok(Installed {
        vtable,
        original,
        candidates: candidates.len(),
    })
}

/// Re-writes the vtable slot if the host rebuilt its table. Returns true when
/// the slot was patched again.
pub unsafe fn repatch() -> bool {
    let slot = SLOT.load(Ordering::Relaxed) as *mut usize;
    if slot.is_null() {
        return false;
    }
    let hook = hooked_set_rumble as *const () as usize;
    if std::ptr::read_volatile(slot) == hook {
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
    *slot = hook;
    let mut restored = 0u32;
    VirtualProtect(
        slot as *const c_void,
        std::mem::size_of::<usize>(),
        old,
        &mut restored,
    );
    true
}

fn speed(level: f32) -> u16 {
    if level.is_nan() {
        0
    } else {
        (level.clamp(0.0, 1.0) * f32::from(u16::MAX)) as u16
    }
}

/// The host's `set_rumble(this, params)` where `params` is
/// `[low, high, left_trigger, right_trigger]` in 0.0..=1.0.
unsafe extern "system" fn hooked_set_rumble(this: *const c_void, params: *const [f32; 4]) {
    let values = if params.is_null() {
        [0.0; 4]
    } else {
        *params
    };
    SEEN.store(true, Ordering::Release);
    crate::record_rumble(
        speed(values[0]),
        speed(values[1]),
        "GameInput",
        Some((values[2], values[3])),
    );

    let original = ORIGINAL.load(Ordering::Relaxed);
    if original != 0 {
        let call: SetRumble = std::mem::transmute(original);
        call(this, params);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(at: usize, words: [usize; TABLE_WORDS]) -> Candidate {
        Candidate { at, words }
    }

    #[test]
    fn pairs_input_and_device_vtables_by_shared_entries() {
        let mut input = [0usize; TABLE_WORDS];
        for (i, word) in input.iter_mut().enumerate() {
            *word = 0x1000 + i;
        }
        input[0] = 0x10;
        input[1] = 0x20;
        input[2] = 0x20;
        input[10] = 0x40;
        input[11] = 0x40;

        let mut device = input;
        device[3] = 0x31;
        device[10] = 0x50;
        device[11] = 0x51;

        let candidates = [candidate(0x100, input), candidate(0x200, device)];
        assert_eq!(find_device(&candidates).unwrap(), 0x200);
    }
}
