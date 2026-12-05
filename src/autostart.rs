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

//! "Start with Windows": a value under HKCU\Software\Microsoft\Windows\CurrentVersion\Run.

use crate::wide;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::Registry::*;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "tray-weather";

/// The command the Run entry should hold: this exe, quoted.
pub fn command() -> String {
    let mut buf = vec![0u16; 32768];
    let n = unsafe { GetModuleFileNameW(null_mut(), buf.as_mut_ptr(), buf.len() as u32) } as usize;
    format!("\"{}\"", String::from_utf16_lossy(&buf[..n]))
}

/// The current Run entry, if any.
pub fn current() -> Option<String> {
    let (key, name) = (wide(RUN), wide(NAME));
    let mut buf = vec![0u16; 32768];
    let mut len = (buf.len() * 2) as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut len,
        )
    };
    if r != ERROR_SUCCESS {
        return None;
    }
    let chars = (len as usize / 2).saturating_sub(1); // without the terminating NUL
    Some(String::from_utf16_lossy(&buf[..chars]))
}

pub fn enable() -> Result<(), String> {
    let (key, name) = (wide(RUN), wide(NAME));
    let cmd = wide(&command());
    let r = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            REG_SZ,
            cmd.as_ptr().cast(),
            (cmd.len() * 2) as u32,
        )
    };
    if r == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(format!("couldn't add the startup entry (error {r})"))
    }
}

pub fn disable() -> Result<(), String> {
    let (key, name) = (wide(RUN), wide(NAME));
    let r = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) };
    if r == ERROR_SUCCESS || r == windows_sys::Win32::Foundation::ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        Err(format!("couldn't remove the startup entry (error {r})"))
    }
}

/// Reads a DWORD under HKCU (used for the light/dark theme flags).
pub fn hkcu_dword(subkey: &str, value: &str) -> Option<u32> {
    let (k, v) = (wide(subkey), wide(value));
    let mut data = 0u32;
    let mut len = 4u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            k.as_ptr(),
            v.as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut data as *mut u32).cast(),
            &mut len,
        )
    };
    (r == ERROR_SUCCESS).then_some(data)
}
