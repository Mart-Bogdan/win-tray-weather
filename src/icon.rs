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

//! Draws a short text such as "7°" into a tray icon with GDI.
//!
//! GDI's text has no alpha, so the text is drawn white on black, the brightness of each pixel
//! becomes its alpha, and the color is then set to the taskbar's text color.

use crate::wide;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO};

/// `size`: icon edge in pixels; `light`: the taskbar is light, so draw dark text.
pub fn render(text: &str, size: i32, light: bool) -> HICON {
    make_icon(&choose(text, size), size, if light { 0x00_00_00 } else { 0xFF_FF_FF })
}

fn choose(text: &str, size: i32) -> Vec<u8> {
    let candidates: Vec<String> = {
        let mut v = vec![text.to_string()];
        if let Some(t) = text.strip_suffix('\u{b0}') {
            v.push(t.to_string()); // "-12" when "-12°" would be too small to read
        }
        v
    };
    // Pick the text and font height that fill the icon best. Drop the degree sign only if
    // keeping it would shrink the digits below ~70% of the icon height.
    let mut best: Option<(Vec<u8>, i32)> = None;
    for (i, t) in candidates.iter().enumerate() {
        if let Some((px, ink_h)) = fit(t, size) {
            let good_enough = ink_h * 10 >= size * 7;
            if best.as_ref().is_none_or(|b| ink_h > b.1) {
                best = Some((px, ink_h));
            }
            if good_enough && i == 0 {
                break;
            }
        }
    }
    best.map(|b| b.0).unwrap_or_else(|| vec![0; (size * size) as usize])
}

/// Largest rendering of `text` that fits in `size`×`size`; returns the centered coverage
/// map (one byte per pixel) and the height of the ink.
fn fit(text: &str, size: i32) -> Option<(Vec<u8>, i32)> {
    let mut h = size * 3 / 2;
    while h >= 6 {
        let (cov, w, ch) = draw_text(text, h, size * 3, size * 2);
        if let Some((x0, y0, x1, y1)) = ink_box(&cov, w, ch) {
            let (iw, ih) = (x1 - x0 + 1, y1 - y0 + 1);
            if iw <= size && ih <= size {
                let mut out = vec![0u8; (size * size) as usize];
                let (dx, dy) = ((size - iw) / 2 - x0, (size - ih) / 2 - y0);
                for y in y0..=y1 {
                    for x in x0..=x1 {
                        out[((y + dy) * size + x + dx) as usize] = cov[(y * w + x) as usize];
                    }
                }
                return Some((out, ih));
            }
        }
        h -= 1;
    }
    None
}

/// Draws white text on black into a `w`×`h` DIB, returns per-pixel coverage.
fn draw_text(text: &str, font_h: i32, w: i32, h: i32) -> (Vec<u8>, i32, i32) {
    unsafe {
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        ReleaseDC(null_mut(), screen);
        let (bmp, bits) = dib(dc, w, h);
        let old_bmp = SelectObject(dc, bmp);
        let face = wide("Segoe UI");
        let font = CreateFontW(
            -font_h, 0, 0, 0, 700, 0, 0, 0, DEFAULT_CHARSET as u32, OUT_TT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32, ANTIALIASED_QUALITY as u32, 0, face.as_ptr(),
        );
        let old_font = SelectObject(dc, font);
        SetTextColor(dc, 0xFF_FF_FF);
        SetBkMode(dc, TRANSPARENT as i32);
        let t: Vec<u16> = text.encode_utf16().collect();
        let mut rc = RECT { left: 0, top: 0, right: w, bottom: h };
        DrawTextW(dc, t.as_ptr(), t.len() as i32, &mut rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        GdiFlush();
        let px = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
        let cov = px.chunks_exact(4).map(|p| p[0].max(p[1]).max(p[2])).collect();
        SelectObject(dc, old_font);
        DeleteObject(font);
        SelectObject(dc, old_bmp);
        DeleteObject(bmp);
        DeleteDC(dc);
        (cov, w, h)
    }
}

fn ink_box(cov: &[u8], w: i32, h: i32) -> Option<(i32, i32, i32, i32)> {
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, -1, -1);
    for y in 0..h {
        for x in 0..w {
            if cov[(y * w + x) as usize] > 24 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    (x1 >= 0).then_some((x0, y0, x1, y1))
}

/// Top-down 32-bit DIB section.
unsafe fn dib(dc: HDC, w: i32, h: i32) -> (HBITMAP, *mut core::ffi::c_void) {
    let mut bi: BITMAPINFO = unsafe { std::mem::zeroed() };
    bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth = w;
    bi.bmiHeader.biHeight = -h;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    bi.bmiHeader.biCompression = BI_RGB;
    let mut bits = null_mut();
    let bmp = unsafe { CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0) };
    (bmp, bits)
}

#[cfg(test)]
mod tests {
    /// Writes the coverage maps as PGM images to target/icon-preview for a visual check.
    #[test]
    fn preview() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/icon-preview");
        std::fs::create_dir_all(&dir).unwrap();
        for size in [16, 20, 24, 32] {
            for t in ["7\u{b0}", "-3\u{b0}", "23\u{b0}", "-12\u{b0}", "--"] {
                let cov = super::choose(t, size);
                let mut f = format!("P5 {size} {size} 255\n").into_bytes();
                f.extend(cov);
                let name = t.replace('\u{b0}', "deg");
                std::fs::write(dir.join(format!("{size}_{name}.pgm")), f).unwrap();
            }
        }
    }
}

fn make_icon(alpha: &[u8], size: i32, rgb: u32) -> HICON {
    unsafe {
        let screen = GetDC(null_mut());
        let (color, bits) = dib(screen, size, size);
        ReleaseDC(null_mut(), screen);
        let px = std::slice::from_raw_parts_mut(bits as *mut u8, (size * size * 4) as usize);
        let (r, g, b) = ((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8);
        for (p, &a) in px.chunks_exact_mut(4).zip(alpha) {
            // BGRA, straight (not premultiplied) alpha, as in icon files.
            p.copy_from_slice(&[b, g, r, a]);
        }
        // Monochrome rows are padded to 16 bits. The alpha channel decides transparency; the
        // all-zero mask just has to be defined.
        let mask_bits = vec![0u8; (((size + 15) / 16) * 2 * size) as usize];
        let mask = CreateBitmap(size, size, 1, 1, mask_bits.as_ptr().cast());
        let info = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
        let icon = CreateIconIndirect(&info);
        DeleteObject(mask);
        DeleteObject(color);
        icon
    }
}
