use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use windows_sys::Win32::Foundation::HMODULE;
use windows_sys::Win32::System::LibraryLoader::{
    GetModuleFileNameW, GetModuleHandleExW, GetModuleHandleW, GetProcAddress,
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
};
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::System::Threading::Sleep;

static LOG: OnceLock<Mutex<Option<File>>> = OnceLock::new();
static START: OnceLock<u64> = OnceLock::new();

pub fn ticks() -> u64 {
    unsafe { GetTickCount64() }
}

pub fn sleep_ms(ms: u32) {
    unsafe { Sleep(ms) }
}

pub fn init_log(path: &Path) {
    let _ = START.set(ticks());
    let file = OpenOptions::new().create(true).append(true).open(path).ok();
    let _ = LOG.set(Mutex::new(file));
}

pub fn log(line: &str) {
    let elapsed = START.get().map(|start| ticks().saturating_sub(*start)).unwrap_or(0);
    if let Some(lock) = LOG.get() {
        if let Ok(mut slot) = lock.lock() {
            if let Some(file) = slot.as_mut() {
                let _ = writeln!(
                    file,
                    "[{:>6}.{:03}] {}",
                    elapsed / 1000,
                    elapsed % 1000,
                    line
                );
                let _ = file.flush();
            }
        }
    }
}

/// Version reported by Wine's `ntdll!wine_get_version`, if this process is
/// running under Wine or Proton. Used only for the startup log.
pub fn wine_version() -> Option<String> {
    unsafe {
        let name: Vec<u16> = "ntdll.dll".encode_utf16().chain(std::iter::once(0)).collect();
        let ntdll = GetModuleHandleW(name.as_ptr());
        if ntdll.is_null() {
            return None;
        }
        let proc = GetProcAddress(ntdll, c"wine_get_version".as_ptr().cast())?;
        let version: unsafe extern "C" fn() -> *const u8 = std::mem::transmute(proc);
        let ptr = version();
        if ptr.is_null() {
            return None;
        }
        let mut len = 0usize;
        while len < 128 && *ptr.add(len) != 0 {
            len += 1;
        }
        Some(String::from_utf8_lossy(std::slice::from_raw_parts(ptr, len)).into_owned())
    }
}

/// Directory this DLL sits in: the ini and the log live there.
pub fn module_dir() -> PathBuf {
    unsafe {
        let mut module: HMODULE = std::ptr::null_mut();
        let addr = module_dir as *const () as usize as *const u16;
        if GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            addr,
            &mut module,
        ) == 0
        {
            return std::env::current_dir().unwrap_or_default();
        }

        let mut buf = [0u16; 1024];
        let n = GetModuleFileNameW(module, buf.as_mut_ptr(), buf.len() as u32);
        if n == 0 {
            return std::env::current_dir().unwrap_or_default();
        }
        let path = PathBuf::from(OsString::from_wide(&buf[..n as usize]));
        path.parent().map(Path::to_path_buf).unwrap_or_default()
    }
}
