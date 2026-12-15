//! The overlay: a small always-on-top, click-through window with the two
//! motor speeds and the last few seconds of rumble.

use std::sync::atomic::{AtomicUsize, Ordering};

use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen,
    CreateSolidBrush, DeleteDC, DeleteObject, EndPaint, FillRect, FrameRect, GetMonitorInfoW,
    GetStockObject, GetTextExtentPoint32W, InvalidateRect, MonitorFromWindow, Polyline, RoundRect,
    SelectObject, SetBkMode, SetTextColor, TextOutW, UpdateWindow, FW_BOLD, HBRUSH, HDC, HFONT, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, NULL_PEN, SRCCOPY, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS,
    DEFAULT_CHARSET, DEFAULT_PITCH, FF_DONTCARE, OUT_TT_PRECIS, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetForegroundWindow, GetSystemMetrics,
    GetWindowThreadProcessId, LoadCursorW, MSG, PeekMessageW, PostQuitMessage, RegisterClassExW,
    IsWindowVisible,
    SetLayeredWindowAttributes, SetWindowPos, ShowWindow, TranslateMessage, WNDCLASSEXW, HWND_TOPMOST,
    LWA_ALPHA, PM_REMOVE, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE,
    SW_SHOWNOACTIVATE,
    WM_DESTROY, WM_ERASEBKGND, WM_PAINT, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::config::Config;
use crate::util;
use crate::{HIGH, LOW};

const HIST: usize = 192;

const fn rgb(r: u32, g: u32, b: u32) -> COLORREF {
    r | (g << 8) | (b << 16)
}

const C_BG: COLORREF = rgb(16, 18, 23);
const C_TRACK: COLORREF = rgb(38, 42, 50);
const C_LOW: COLORREF = rgb(64, 198, 255);
const C_HIGH: COLORREF = rgb(255, 150, 64);
const C_BORDER: COLORREF = rgb(56, 62, 74);
const C_TEXT: COLORREF = rgb(236, 240, 248);
const C_DIM: COLORREF = rgb(140, 148, 162);

static STATE: AtomicUsize = AtomicUsize::new(0);

struct State {
    cfg: Config,
    hwnd: HWND,
    width: i32,
    height: i32,
    scale: f32,
    visible: bool,
    /// Toggle state (toggle mode) or master switch (auto mode).
    on: bool,
    last_key: bool,
    force_until: u64,
    last_active: u64,
    last_raise: u64,
    hook_at: u64,
    debug_at: u64,
    disp: [f32; 2],
    peak: [f32; 2],
    peak_ms: [u64; 2],
    hist: [f32; HIST],
    hist_at: usize,
    font_bold: HFONT,
    font_normal: HFONT,
    brush: [HBRUSH; 6],
    pen_hist: windows_sys::Win32::Graphics::Gdi::HPEN,
}

pub unsafe fn run(cfg: Config) {
    let scale = ((GetSystemMetrics(SM_CYSCREEN) as f32 / 1080.0).clamp(1.0, 2.0) * 100.0).round() / 100.0;
    let width = (340.0 * scale).round() as i32;
    let height = (124.0 * scale).round() as i32;
    let on = if cfg.auto { true } else { cfg.start_visible };

    let mut st = Box::new(State {
        cfg,
        hwnd: std::ptr::null_mut(),
        width,
        height,
        scale,
        visible: false,
        on,
        last_key: false,
        force_until: 0,
        last_active: 0,
        last_raise: 0,
        hook_at: 0,
        debug_at: 0,
        disp: [0.0; 2],
        peak: [0.0; 2],
        peak_ms: [0; 2],
        hist: [0.0; HIST],
        hist_at: 0,
        font_bold: std::ptr::null_mut(),
        font_normal: std::ptr::null_mut(),
        brush: [std::ptr::null_mut(); 6],
        pen_hist: std::ptr::null_mut(),
    });

    let instance = GetModuleHandleW(std::ptr::null());
    let class = wide("RumbleMeterOverlay");
    let mut wc: WNDCLASSEXW = std::mem::zeroed();
    wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
    wc.lpfnWndProc = Some(wndproc);
    wc.hInstance = instance;
    wc.hCursor = LoadCursorW(std::ptr::null_mut(), 32512usize as *const u16); // IDC_ARROW
    wc.lpszClassName = class.as_ptr();
    // 0 is fine when the class is already registered by a second copy of the DLL.
    RegisterClassExW(&wc);

    let title = wide("Rumble Meter");
    let hwnd = CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        class.as_ptr(),
        title.as_ptr(),
        WS_POPUP,
        0,
        0,
        width,
        height,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        instance,
        std::ptr::null(),
    );
    if hwnd.is_null() {
        util::log("overlay: CreateWindowExW failed");
        return;
    }

    st.hwnd = hwnd;
    st.font_bold = make_font(12.0 * scale, true);
    st.font_normal = make_font(11.0 * scale, false);
    st.brush = [
        CreateSolidBrush(C_BG),
        CreateSolidBrush(C_TRACK),
        CreateSolidBrush(C_LOW),
        CreateSolidBrush(C_HIGH),
        CreateSolidBrush(C_BORDER),
        CreateSolidBrush(C_TEXT),
    ];
    st.pen_hist = CreatePen(0, (1.5 * scale).round() as i32, C_LOW);

    let raw = Box::into_raw(st);
    STATE.store(raw as usize, Ordering::SeqCst);
    let st = &mut *raw;

    SetLayeredWindowAttributes(hwnd, 0, st.cfg.alpha, LWA_ALPHA);
    place(st);
    if st.on && !st.cfg.auto {
        show(st, true);
    }
    util::log("overlay ready");

    loop {
        let mut msg: MSG = std::mem::zeroed();
        while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        frame(st);
        util::sleep_ms(10);
    }
}

unsafe fn state<'a>() -> Option<&'a mut State> {
    let ptr = STATE.load(Ordering::Relaxed) as *mut State;
    ptr.as_mut()
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            paint(hwnd);
            0
        }
        WM_ERASEBKGND => 1,
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn frame(st: &mut State) {
    let now = util::ticks();

    let down = GetAsyncKeyState(st.cfg.key) as u16 & 0x8000 != 0;
    if down && !st.last_key {
        st.on = !st.on;
        st.force_until = now + 1500;
        util::log(if st.on { "meter on" } else { "meter off" });
    }
    st.last_key = down;

    // A host that rebuilds its import table after the mods are loaded would
    // silently unhook us; put the hook back when that happens.
    if now.saturating_sub(st.hook_at) >= 1000 {
        st.hook_at = now;
        if crate::hook::SLOT.load(Ordering::Relaxed) != 0 && !crate::hook::intact() {
            if crate::hook::repatch() {
                util::log("hook: import slot was rewritten, patched it again");
            }
        }
    }

    let raw = [LOW.load(Ordering::Relaxed), HIGH.load(Ordering::Relaxed)];
    for i in 0..2 {
        let target = raw[i] as f32 / 65535.0;
        let current = st.disp[i];
        let next = if target > current {
            current + (target - current) * 0.45
        } else {
            current + (target - current) * 0.22
        };
        st.disp[i] = if next < 0.004 { 0.0 } else { next };

        if st.disp[i] >= st.peak[i] {
            st.peak[i] = st.disp[i];
            st.peak_ms[i] = now;
        } else if now.saturating_sub(st.peak_ms[i]) > 900 {
            st.peak[i] = (st.peak[i] - 0.02).max(st.disp[i]);
        }
    }

    let level = st.disp[0].max(st.disp[1]);
    if level > 0.02 {
        st.last_active = now;
    }
    st.hist[st.hist_at] = level;
    st.hist_at = (st.hist_at + 1) % HIST;

    let active = now.saturating_sub(st.last_active) < 1200;
    let forced = now < st.force_until;

    if st.cfg.debug && now.saturating_sub(st.debug_at) >= 1000 {
        st.debug_at = now;
        util::log(&format!(
            "rumble: low {} high {} (shown {:.0}% / {:.0}%)",
            raw[0],
            raw[1],
            st.disp[0] * 100.0,
            st.disp[1] * 100.0
        ));
    }

    let want = st.on
        && (st.cfg.any_window || foreground_is_ours())
        && if st.cfg.auto { active || forced } else { true };

    if want != st.visible {
        show(st, want);
    } else if st.visible {
        // Other always-on-top windows (Lossless Scaling's output, for one) can
        // be raised above ours; put the meter back on top once a second.
        if now.saturating_sub(st.last_raise) >= 1000 {
            st.last_raise = now;
            SetWindowPos(
                st.hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
        InvalidateRect(st.hwnd, std::ptr::null(), 0);
    }
}

unsafe fn foreground_is_ours() -> bool {
    let foreground = GetForegroundWindow();
    if foreground.is_null() {
        return false;
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(foreground, &mut pid);
    pid == std::process::id()
}

unsafe fn show(st: &mut State, on: bool) {
    if on {
        let (x, y) = place(st);
        ShowWindow(st.hwnd, SW_SHOWNOACTIVATE);
        st.visible = on;
        UpdateWindow(st.hwnd);
        util::log(&format!(
            "show {on} at {x},{y} {}x{} visible={}",
            st.width,
            st.height,
            IsWindowVisible(st.hwnd)
        ));
    } else {
        ShowWindow(st.hwnd, SW_HIDE);
        st.visible = false;
        util::log("hidden");
    }
}

unsafe fn place(st: &mut State) -> (i32, i32) {
    let monitor = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTONEAREST);
    let mut info: MONITORINFO = std::mem::zeroed();
    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    let (right, bottom) = if !monitor.is_null() && GetMonitorInfoW(monitor, &mut info) != 0 {
        (info.rcWork.right, info.rcWork.bottom)
    } else {
        (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN))
    };
    let margin = (st.cfg.margin as f32 * st.scale) as i32;
    let x = (right - st.width - margin).max(0);
    let y = (bottom - st.height - margin).max(0);
    SetWindowPos(st.hwnd, HWND_TOPMOST, x, y, st.width, st.height, SWP_NOACTIVATE);
    (x, y)
}

unsafe fn paint(hwnd: HWND) {
    let mut ps = std::mem::zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    if hdc.is_null() {
        return;
    }
    let Some(st) = state() else {
        EndPaint(hwnd, &ps);
        return;
    };
    let mem = CreateCompatibleDC(hdc);
    let bitmap = CreateCompatibleBitmap(hdc, st.width, st.height);
    let old_bitmap = SelectObject(mem, bitmap);
    let old_pen = SelectObject(mem, GetStockObject(NULL_PEN));
    SetBkMode(mem, TRANSPARENT as i32);

    fill(mem, 0, 0, st.width, st.height, st.brush[0]);
    let outline = RECT {
        left: 0,
        top: 0,
        right: st.width,
        bottom: st.height,
    };
    FrameRect(mem, &outline, st.brush[4]);

    let s = st.scale;
    let px = |value: f32| (value * s).round() as i32;
    let pad = px(14.0);

    text(mem, st.font_bold, C_TEXT, pad, px(9.0), "RUMBLE");
    let hint = if st.cfg.auto {
        format!("{}  AUTO", st.cfg.key_name)
    } else {
        format!("{}  {}", st.cfg.key_name, if st.on { "on" } else { "off" })
    };
    let hint_width = text_width(mem, st.font_normal, &hint);
    text(mem, st.font_normal, C_DIM, st.width - pad - hint_width, px(11.0), &hint);

    let bar_h = px(14.0);
    let label_w = px(36.0);
    let value_w = px(44.0);
    let track_x = pad + label_w;
    let track_w = st.width - track_x - pad - value_w;
    let rows = [px(36.0), px(60.0)];
    let labels = ["LOW", "HIGH"];
    let colors = [2usize, 3usize];
    let values = [st.disp[0], st.disp[1]];
    let peaks = [st.peak[0], st.peak[1]];

    for row in 0..2 {
        let y = rows[row];
        text(mem, st.font_normal, C_DIM, pad, y + px(1.0), labels[row]);

        let old_brush = SelectObject(mem, st.brush[1]);
        RoundRect(mem, track_x, y, track_x + track_w, y + bar_h, px(6.0), px(6.0));

        let value = values[row].clamp(0.0, 1.0);
        let fill_w = (value * track_w as f32).round() as i32;
        if fill_w >= px(3.0) {
            SelectObject(mem, st.brush[colors[row]]);
            RoundRect(mem, track_x, y, track_x + fill_w, y + bar_h, px(6.0), px(6.0));
        }

        let peak = peaks[row].clamp(0.0, 1.0);
        if peak > 0.01 {
            let peak_x = track_x + (peak * track_w as f32).round() as i32;
            let marker = RECT {
                left: peak_x - px(1.0),
                top: y - px(1.0),
                right: peak_x + px(1.0),
                bottom: y + bar_h + px(1.0),
            };
            FillRect(mem, &marker, st.brush[5]);
        }
        SelectObject(mem, old_brush);

        let percent = format!("{:>3}%", (value * 100.0).round() as i32);
        text(
            mem,
            st.font_bold,
            C_TEXT,
            st.width - pad - px(40.0),
            y + px(1.0),
            &percent,
        );
    }

    let hist_x = pad;
    let hist_w = st.width - 2 * pad;
    let hist_top = px(86.0);
    let hist_h = px(22.0);
    fill(mem, hist_x, hist_top + hist_h, hist_w, 1, st.brush[1]);

    let mut points: Vec<POINT> = Vec::with_capacity(HIST);
    for i in 0..HIST {
        let value = st.hist[(st.hist_at + i) % HIST].clamp(0.0, 1.0);
        let x = hist_x + (i as i32 * (hist_w - 1)) / (HIST as i32 - 1);
        let y = hist_top + hist_h - (value * hist_h as f32).round() as i32;
        points.push(POINT { x, y });
    }
    let old_line = SelectObject(mem, st.pen_hist);
    Polyline(mem, points.as_ptr(), points.len() as i32);
    SelectObject(mem, old_line);

    BitBlt(hdc, 0, 0, st.width, st.height, mem, 0, 0, SRCCOPY);

    SelectObject(mem, old_pen);
    SelectObject(mem, old_bitmap);
    DeleteObject(bitmap);
    DeleteDC(mem);
    EndPaint(hwnd, &ps);
}

unsafe fn fill(hdc: HDC, x: i32, y: i32, w: i32, h: i32, brush: HBRUSH) {
    let rect = RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    };
    FillRect(hdc, &rect, brush);
}

unsafe fn text(hdc: HDC, font: HFONT, color: COLORREF, x: i32, y: i32, value: &str) {
    let old = SelectObject(hdc, font);
    SetTextColor(hdc, color);
    let wide = wide(value);
    TextOutW(hdc, x, y, wide.as_ptr(), wide.len() as i32 - 1);
    SelectObject(hdc, old);
}

unsafe fn text_width(hdc: HDC, font: HFONT, value: &str) -> i32 {
    let old = SelectObject(hdc, font);
    let wide = wide(value);
    let mut size: SIZE = std::mem::zeroed();
    GetTextExtentPoint32W(hdc, wide.as_ptr(), wide.len() as i32 - 1, &mut size);
    SelectObject(hdc, old);
    size.cx
}

unsafe fn make_font(height: f32, bold: bool) -> HFONT {
    CreateFontW(
        -(height.round() as i32),
        0,
        0,
        0,
        if bold { FW_BOLD as i32 } else { 400 },
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        OUT_TT_PRECIS as u32,
        CLIP_DEFAULT_PRECIS as u32,
        CLEARTYPE_QUALITY as u32,
        (DEFAULT_PITCH | FF_DONTCARE) as u32,
        wide("Segoe UI").as_ptr(),
    )
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}
