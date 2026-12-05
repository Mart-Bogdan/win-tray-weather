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

//! The About dialog: name, version, copyright, description and links to the repository and
//! to Open-Meteo. The template is assets/about.rc; the texts that come from Cargo.toml are
//! filled in here, so they stay in step with the exe's version info.
//!
//! Opened from the tray menu. It has no owner window, so it gets its own taskbar button and
//! can't get lost behind other windows; asking for it while it is open brings it to the front.

use crate::wide;
use std::cell::Cell;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::PCWSTR;

// The IDs of assets/about.rc's #defines.
// TODO: generate one side from the other in build.rs (for example, these constants from the
//       #defines), so the two lists can't drift apart; nothing checks that they match now.
const IDD_ABOUT: usize = 100;
const IDC_NAME: i32 = 1001;
const IDC_VERSION: i32 = 1002;
const IDC_COPYRIGHT: i32 = 1003;
const IDC_DESCRIPTION: i32 = 1004;
const IDC_REPOSITORY: i32 = 1005;
const IDC_DATA_SOURCE: i32 = 1006;
const IDC_ICON: i32 = 1007;

/// The icon resource ID that build.rs gives the exe's icon.
const APP_ICON: usize = 1;

/// Edge of the icon beside the texts at 100% scaling.
const ABOUT_ICON_PX: i32 = 48;

const NAME: &str = env!("TRAY_WEATHER_DISPLAY_NAME");
const COPYRIGHT: &str = env!("TRAY_WEATHER_COPYRIGHT");
const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

thread_local! {
    /// The open dialog, null while none is.
    static OPEN: Cell<HWND> = const { Cell::new(null_mut()) };
}

/// Shows the About dialog and returns once it is closed, or brings it to the front if it is
/// already open. Runs its own message loop meanwhile, which keeps the tray icon working.
pub fn show() {
    let open = OPEN.get();
    unsafe {
        if !open.is_null() {
            SetForegroundWindow(open);
            return;
        }
        init_controls();
        DialogBoxParamW(
            GetModuleHandleW(null()),
            IDD_ABOUT as PCWSTR,
            null_mut(),
            Some(dlgproc),
            0,
        );
    }
}

/// Registers the SysLink class the template uses for its links.
fn init_controls() {
    let icc = INITCOMMONCONTROLSEX {
        dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_STANDARD_CLASSES | ICC_LINK_CLASS,
    };
    unsafe { InitCommonControlsEx(&icc) };
}

unsafe fn set_text(dialog: HWND, id: i32, text: &str) {
    unsafe { SetDlgItemTextW(dialog, id, wide(text).as_ptr()) };
}

unsafe fn init(dialog: HWND) {
    unsafe {
        SetWindowTextW(dialog, wide(&format!("About {NAME}")).as_ptr());
        let inst = GetModuleHandleW(null());
        // Title bar and taskbar button. Destroyed in WM_DESTROY.
        for (metric, kind) in [(LIM_LARGE, ICON_BIG), (LIM_SMALL, ICON_SMALL)] {
            let mut icon = null_mut();
            if LoadIconMetric(inst, APP_ICON as PCWSTR, metric, &mut icon) >= 0 {
                SendMessageW(dialog, WM_SETICON, kind as WPARAM, icon as LPARAM);
            }
        }
        // Beside the texts: 48 px at 100% scaling, the .ico's own 48 px image there and its
        // 256 px one shrunk at higher scaling. Destroyed in WM_DESTROY.
        let dpi = match GetDpiForWindow(dialog) {
            0 => 96,
            dpi => dpi as i32,
        };
        let size = ABOUT_ICON_PX * dpi / 96;
        let mut icon = null_mut();
        if LoadIconWithScaleDown(inst, APP_ICON as PCWSTR, size, size, &mut icon) >= 0 {
            SendDlgItemMessageW(dialog, IDC_ICON, STM_SETICON, icon as WPARAM, 0);
        }
        set_text(dialog, IDC_NAME, NAME);
        set_text(dialog, IDC_VERSION, &format!("Version {}", env!("CARGO_PKG_VERSION")));
        set_text(dialog, IDC_COPYRIGHT, COPYRIGHT);
        set_text(dialog, IDC_DESCRIPTION, env!("CARGO_PKG_DESCRIPTION"));
        let shown = REPOSITORY.trim_start_matches("https://");
        set_text(dialog, IDC_REPOSITORY, &format!("<a href=\"{REPOSITORY}\">{shown}</a>"));
    }
}

unsafe extern "system" fn dlgproc(dialog: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    unsafe {
        match msg {
            WM_INITDIALOG => {
                OPEN.set(dialog);
                init(dialog);
                // Focus OK; returning 1 would focus the first tab stop, the repository link.
                SendMessageW(dialog, WM_NEXTDLGCTL, GetDlgItem(dialog, IDOK) as WPARAM, 1);
                0
            }
            WM_COMMAND => {
                let id = (wp & 0xFFFF) as i32;
                if id == IDOK || id == IDCANCEL {
                    EndDialog(dialog, 0);
                }
                1
            }
            WM_NOTIFY => {
                let hdr = &*(lp as *const NMHDR);
                let link = hdr.idFrom == IDC_REPOSITORY as usize || hdr.idFrom == IDC_DATA_SOURCE as usize;
                if link && (hdr.code == NM_CLICK || hdr.code == NM_RETURN) {
                    // Opens the link in the default browser, a separate process.
                    let item = &(*(lp as *const NMLINK)).item;
                    ShellExecuteW(
                        dialog,
                        wide("open").as_ptr(),
                        item.szUrl.as_ptr(),
                        null(),
                        null(),
                        SW_SHOWNORMAL,
                    );
                }
                1
            }
            WM_DESTROY => {
                OPEN.set(null_mut());
                let icons = [
                    SendMessageW(dialog, WM_GETICON, ICON_BIG as WPARAM, 0),
                    SendMessageW(dialog, WM_GETICON, ICON_SMALL as WPARAM, 0),
                    SendDlgItemMessageW(dialog, IDC_ICON, STM_GETICON, 0, 0),
                ];
                for icon in icons.into_iter().filter(|&icon| icon != 0) {
                    DestroyIcon(icon as HICON);
                }
                0
            }
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::Storage::Xps::PrintWindow;
    use windows_sys::Win32::System::ProcessStatus::{K32EnumProcessModules, K32GetModuleBaseNameW};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    /// Writes the dialog as target/about-preview/about.ppm to look at, and fails if Common
    /// Controls 6 pulled in a GPU driver library.
    #[test]
    fn render_about() {
        unsafe {
            init_controls();
            // A never-shown window renders blank, so the dialog is shown off-screen. The hidden
            // owner keeps it off the taskbar.
            let owner = CreateWindowExW(
                0,
                wide("STATIC").as_ptr(),
                null(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            );
            let dialog = CreateDialogParamW(GetModuleHandleW(null()), IDD_ABOUT as PCWSTR, owner, Some(dlgproc), 0);
            assert!(!dialog.is_null(), "CreateDialogParamW failed: error {}", GetLastError());
            SetWindowPos(
                dialog,
                null_mut(),
                -32000,
                -32000,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            UpdateWindow(dialog);

            let mut rc = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            GetWindowRect(dialog, &mut rc);
            let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
            let screen = GetDC(null_mut());
            let dc = CreateCompatibleDC(screen);
            ReleaseDC(null_mut(), screen);
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = w;
            bi.bmiHeader.biHeight = -h;
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 32;
            let mut bits = null_mut();
            let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            let old = SelectObject(dc, bmp);
            assert!(PrintWindow(dialog, dc, PW_RENDERFULLCONTENT) != 0, "PrintWindow failed");
            GdiFlush();
            let px = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
            let mut out = format!("P6 {w} {h} 255\n").into_bytes();
            for p in px.as_chunks::<4>().0 {
                out.extend_from_slice(&[p[2], p[1], p[0]]);
            }
            let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/about-preview");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("about.ppm"), out).unwrap();
            SelectObject(dc, old);
            DeleteObject(bmp);
            DeleteDC(dc);
            DestroyWindow(dialog);
            DestroyWindow(owner);
            assert!(OPEN.get().is_null());

            let mut modules = [null_mut(); 1024];
            let mut needed = 0;
            K32EnumProcessModules(
                GetCurrentProcess(),
                modules.as_mut_ptr(),
                size_of_val(&modules) as u32,
                &mut needed,
            );
            let count = needed as usize / size_of::<HMODULE>();
            let gpu: Vec<String> = modules[..count.min(modules.len())]
                .iter()
                .map(|&m| {
                    let mut name = [0u16; 260];
                    let n = K32GetModuleBaseNameW(GetCurrentProcess(), m, name.as_mut_ptr(), name.len() as u32);
                    String::from_utf16_lossy(&name[..n as usize]).to_ascii_lowercase()
                })
                .filter(|n| ["nv", "d3d", "dxgi", "opengl"].iter().any(|p| n.starts_with(p)))
                .collect();
            assert!(gpu.is_empty(), "GPU libraries loaded: {gpu:?}");
        }
    }
}
