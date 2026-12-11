// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Bohdan Mart
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.

//! The details window shown on a left click: a plain GDI popup next to the tray icon.
//! It closes when it loses focus, on Esc, or on a click.

use crate::wide;
use std::cell::{Cell, RefCell};
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Default)]
pub struct Content {
    /// "Kyiv"
    pub title: String,
    /// "4°  Overcast"
    pub big: String,
    pub lines: Vec<String>,
    /// time, temperature, conditions, chance of precipitation
    pub hours: Vec<[String; 4]>,
    /// dimmed lines at the bottom
    pub footer: Vec<String>,
}

thread_local! {
    static HWND_: Cell<HWND> = const { Cell::new(null_mut()) };
    static CONTENT: RefCell<Content> = RefCell::new(Content::default());
    static ANCHOR: Cell<RECT> = const { Cell::new(RECT { left: 0, top: 0, right: 0, bottom: 0 }) };
    static HIDDEN_AT: Cell<u32> = const { Cell::new(0) };
}

const CLASS: &str = "TrayWeatherPopup";

pub fn is_visible() -> bool {
    let h = HWND_.get();
    !h.is_null() && unsafe { IsWindowVisible(h) } != 0
}

/// True right after the popup closed: a click on the tray icon first takes the focus away
/// from the popup (closing it), and must not open it again.
pub fn just_hidden() -> bool {
    unsafe { GetTickCount() }.wrapping_sub(HIDDEN_AT.get()) < 400
}

pub fn hide() {
    let h = HWND_.get();
    if !h.is_null() && unsafe { IsWindowVisible(h) } != 0 {
        unsafe { ShowWindow(h, SW_HIDE) };
        HIDDEN_AT.set(unsafe { GetTickCount() });
    }
}

/// Shows the popup next to `anchor` (the tray icon's screen rectangle).
pub fn show(content: Content, anchor: RECT) {
    CONTENT.with_borrow_mut(|c| *c = content);
    ANCHOR.set(anchor);
    let h = ensure_window();
    place(h);
    unsafe {
        ShowWindow(h, SW_SHOW);
        SetForegroundWindow(h);
        InvalidateRect(h, std::ptr::null(), 1);
    }
}

/// Replaces the content if the popup is open (after a refresh).
pub fn update(content: Content) {
    if is_visible() {
        CONTENT.with_borrow_mut(|c| *c = content);
        let h = HWND_.get();
        place(h);
        unsafe { InvalidateRect(h, std::ptr::null(), 1) };
    }
}

fn ensure_window() -> HWND {
    let h = HWND_.get();
    if !h.is_null() {
        return h;
    }
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let class = wide(CLASS);
        let wc = WNDCLASSW {
            style: CS_DROPSHADOW,
            lpfnWndProc: Some(wndproc),
            hInstance: inst,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&wc);
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class.as_ptr(),
            class.as_ptr(),
            WS_POPUP,
            0,
            0,
            10,
            10,
            null_mut(),
            null_mut(),
            inst,
            std::ptr::null(),
        );
        // Windows 11: small rounded corners (ignored on Windows 10).
        let pref: u32 = 3; // DWMWCP_ROUNDSMALL
        DwmSetWindowAttribute(
            h,
            33, /* DWMWA_WINDOW_CORNER_PREFERENCE */
            (&pref as *const u32).cast(),
            4,
        );
        HWND_.set(h);
        h
    }
}

fn place(h: HWND) {
    unsafe {
        let anchor = ANCHOR.get();
        let mon = MonitorFromRect(&anchor, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(mon, &mut mi);
        let (mut dx, mut dy) = (96u32, 96u32);
        if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) != 0 {
            dx = 96;
        }
        let dc = GetDC(h);
        let (w, ht) = CONTENT.with_borrow(|c| paint(dc, dx, c, None));
        ReleaseDC(h, dc);
        let work = mi.rcWork;
        let m = (8 * dx / 96) as i32;
        let cx = (anchor.left + anchor.right) / 2;
        let cy = (anchor.top + anchor.bottom) / 2;
        // Put it on the work-area side facing the taskbar, as close to the icon as fits.
        let x = if anchor.left >= work.right {
            work.right - w - m
        } else if anchor.right <= work.left {
            work.left + m
        } else {
            (cx - w / 2).clamp(work.left + m, work.right - w - m)
        };
        let y = if anchor.top >= work.bottom {
            work.bottom - ht - m
        } else if anchor.bottom <= work.top {
            work.top + m
        } else {
            (cy - ht / 2).clamp(work.top + m, work.bottom - ht - m)
        };
        SetWindowPos(h, HWND_TOPMOST, x, y, w, ht, SWP_NOACTIVATE);
    }
}

struct Colors {
    bg: u32,
    fg: u32,
    dim: u32,
}

fn colors() -> Colors {
    let light = crate::autostart::hkcu_dword(
        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        "AppsUseLightTheme",
    )
    .unwrap_or(1)
        != 0;
    // COLORREF is 0x00BBGGRR.
    if light {
        Colors {
            bg: 0xF9F9F9,
            fg: 0x1A1A1A,
            dim: 0x5F5F5F,
        }
    } else {
        Colors {
            bg: 0x2C2C2C,
            fg: 0xFFFFFF,
            dim: 0xB4B4B4,
        }
    }
}

fn font(pt10: i32, weight: i32, dpi: u32) -> HFONT {
    // pt10: tenths of a point
    let px = (pt10 as i64 * dpi as i64 / 720) as i32;
    let face = wide("Segoe UI");
    unsafe {
        CreateFontW(
            -px,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_TT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            CLEARTYPE_QUALITY as u32,
            0,
            face.as_ptr(),
        )
    }
}

fn extent(dc: HDC, s: &str) -> (i32, i32) {
    let t: Vec<u16> = s.encode_utf16().collect();
    let mut sz = SIZE { cx: 0, cy: 0 };
    unsafe { GetTextExtentPoint32W(dc, t.as_ptr(), t.len() as i32, &mut sz) };
    (sz.cx, sz.cy)
}

fn text(dc: HDC, x: i32, y: i32, s: &str) {
    let t: Vec<u16> = s.encode_utf16().collect();
    unsafe { TextOutW(dc, x, y, t.as_ptr(), t.len() as i32) };
}

/// Lays out the content; draws it when `colors` is given. Returns the window size.
fn paint(dc: HDC, dpi: u32, c: &Content, colors: Option<&Colors>) -> (i32, i32) {
    let s = |v: i32| v * dpi as i32 / 96;
    let pad = s(14);
    let f_title = font(100, 600, dpi);
    let f_big = font(200, 600, dpi);
    let f_text = font(95, 400, dpi);
    let f_small = font(85, 400, dpi);
    let draw = colors.is_some();
    let col = |dc: HDC, v: u32| {
        if draw {
            unsafe { SetTextColor(dc, v) };
        }
    };
    let (fg, dim) = colors.map(|c| (c.fg, c.dim)).unwrap_or((0, 0));
    unsafe { SetBkMode(dc, TRANSPARENT as i32) };
    let old = unsafe { SelectObject(dc, f_title) };
    let mut y = pad;
    let w = Cell::new(s(220));
    let put = |dc: HDC, f: HFONT, colr: u32, x: i32, y: &mut i32, line: &str, gap: i32| {
        unsafe { SelectObject(dc, f) };
        let (lw, lh) = extent(dc, line);
        if draw {
            col(dc, colr);
            text(dc, x, *y, line);
        }
        w.set(w.get().max(x + lw + pad));
        *y += lh + gap;
    };
    put(dc, f_title, dim, pad, &mut y, &c.title, 0);
    put(dc, f_big, fg, pad, &mut y, &c.big, s(4));
    for l in &c.lines {
        put(dc, f_text, fg, pad, &mut y, l, s(1));
    }
    if !c.hours.is_empty() {
        y += s(8);
        unsafe { SelectObject(dc, f_text) };
        let gap = s(14);
        let mut cols = [0i32; 4];
        for row in &c.hours {
            for (i, cell) in row.iter().enumerate() {
                cols[i] = cols[i].max(extent(dc, cell).0);
            }
        }
        for row in &c.hours {
            let mut x = pad;
            let mut lh = 0;
            for (i, cell) in row.iter().enumerate() {
                let (cw, ch) = extent(dc, cell);
                lh = lh.max(ch);
                if draw {
                    col(dc, if i == 0 || i == 3 { dim } else { fg });
                    // Right-align the temperature and the percentage.
                    let cx = if i == 1 || i == 3 { x + cols[i] - cw } else { x };
                    text(dc, cx, y, cell);
                }
                x += cols[i] + gap;
            }
            w.set(w.get().max(x - gap + pad));
            y += lh + s(1);
        }
    }
    if !c.footer.is_empty() {
        y += s(8);
        for l in &c.footer {
            put(dc, f_small, dim, pad, &mut y, l, 0);
        }
    }
    unsafe {
        SelectObject(dc, old);
        DeleteObject(f_title);
        DeleteObject(f_big);
        DeleteObject(f_text);
        DeleteObject(f_small);
    }
    (w.get(), y + pad)
}

/// Test helper: draws `c` off-screen and writes it as a PPM image.
#[cfg(test)]
pub fn render_to_file(c: &Content, dpi: u32, light: bool, path: &std::path::Path) {
    unsafe {
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        ReleaseDC(null_mut(), screen);
        let (w, h) = paint(dc, dpi, c, None);
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = w;
        bi.bmiHeader.biHeight = -h;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        let mut bits = null_mut();
        let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let old = SelectObject(dc, bmp);
        let colors = if light {
            Colors {
                bg: 0xF9F9F9,
                fg: 0x1A1A1A,
                dim: 0x5F5F5F,
            }
        } else {
            Colors {
                bg: 0x2C2C2C,
                fg: 0xFFFFFF,
                dim: 0xB4B4B4,
            }
        };
        let brush = CreateSolidBrush(colors.bg);
        FillRect(
            dc,
            &RECT {
                left: 0,
                top: 0,
                right: w,
                bottom: h,
            },
            brush,
        );
        DeleteObject(brush);
        paint(dc, dpi, c, Some(&colors));
        GdiFlush();
        let px = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
        let mut out = format!("P6 {w} {h} 255\n").into_bytes();
        for p in px.as_chunks::<4>().0 {
            out.extend_from_slice(&[p[2], p[1], p[0]]);
        }
        std::fs::write(path, out).unwrap();
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
    }
}

unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_PAINT => {
                let mut ps: PAINTSTRUCT = std::mem::zeroed();
                let dc = BeginPaint(h, &mut ps);
                let c = colors();
                let mut rc = RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                };
                GetClientRect(h, &mut rc);
                let brush = CreateSolidBrush(c.bg);
                FillRect(dc, &rc, brush);
                DeleteObject(brush);
                let dpi = GetDpiForWindow(h);
                CONTENT.with_borrow(|content| paint(dc, if dpi == 0 { 96 } else { dpi }, content, Some(&c)));
                EndPaint(h, &ps);
                0
            }
            WM_ACTIVATE if (wp & 0xFFFF) as u32 == WA_INACTIVE => {
                hide();
                0
            }
            WM_KEYDOWN if wp == VK_ESCAPE as usize => {
                hide();
                0
            }
            WM_LBUTTONUP => {
                hide();
                0
            }
            _ => DefWindowProcW(h, msg, wp, lp),
        }
    }
}
