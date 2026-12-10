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

//! tray-weather: the current temperature in the Windows system tray.
//!
//! Everything is drawn with GDI by this process or by Explorer (the tray icon), so it never
//! loads a Direct3D/OpenGL driver and can't wake a laptop's discrete GPU.

// Not in tests: a GUI-subsystem test binary isn't attached to the console, so its output is
// lost.
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod about;
mod autostart;
mod cache;
mod icon;
mod popup;
mod settings;
mod weather;

use cache::Saved;
use settings::Settings;
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use weather::{Weather, compass, deg, describe, unit_label};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

const WM_TRAY: u32 = WM_APP + 1;
const WM_FETCHED: u32 = WM_APP + 2;
const ICON_ID: u32 = 1;
const NIN_KEYSELECT: u32 = NIN_SELECT | NINF_KEY; // Enter or Space on the focused icon
const TIMER_REFRESH: usize = 1;
const TIMER_ADD_ICON: usize = 2;

const CMD_REFRESH: usize = 1;
const CMD_SETTINGS: usize = 2;
const CMD_AUTOSTART: usize = 3;
const CMD_EXIT: usize = 4;
const CMD_ABOUT: usize = 5;
const CMD_CITY: usize = 10; // + index into settings::PRESETS

struct App {
    hwnd: HWND,
    settings: Settings,
    settings_error: Option<String>,
    /// The last good forecast (also in cache.json); `weather` is derived from it.
    saved: Option<Saved>,
    weather: Option<Weather>,
    /// (time, message) of the last failed refresh, cleared by a successful one.
    error: Option<(String, String)>,
    /// The last refresh in this run succeeded; until then, and after a failure, `weather`
    /// comes from the cache.
    live: bool,
    fails: u32,
    fetching: bool,
    refetch: bool,
    icon: HICON,
    icon_added: bool,
    taskbar_created: u32,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Runs `f` on the app state. Never call anything inside `f` that can dispatch window
/// messages (menus, message boxes, showing windows): the handler would find the state borrowed.
fn app<R>(f: impl FnOnce(&mut App) -> R) -> R {
    APP.with_borrow_mut(|a| f(a.as_mut().expect("app state")))
}

fn now_hhmm() -> String {
    let mut t: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    format!("{:02}:{:02}", t.wHour, t.wMinute)
}

/// A cache this old gets a red dot instead of a gray one.
const OLD_CACHE_SECS: i64 = 2 * 3600;

/// The icon's dot: the data on show comes from the cache (no refresh has succeeded yet, or the
/// last one failed); red once that cache is over two hours old.
fn cache_dot(a: &App) -> Option<icon::Dot> {
    if a.weather.is_none() || a.live {
        return None;
    }
    let age = a.saved.as_ref().map_or(0, |sv| cache::unix_now() - sv.fetched_at);
    Some(if age > OLD_CACHE_SECS {
        icon::Dot::Red
    } else {
        icon::Dot::Gray
    })
}

/// Derives what to show now from the saved forecast, if it is for the current settings.
fn refresh_weather(a: &mut App) {
    a.weather = a
        .saved
        .as_ref()
        .filter(|sv| sv.matches(&a.settings))
        .and_then(|sv| weather::weather_at(sv, &a.settings.city, cache::unix_now()).ok());
}

fn main() {
    unsafe {
        if std::env::args().any(|a| a == "--exit") {
            // Ask the running copy to quit cleanly (it removes its tray icon); used by install.ps1.
            let h = FindWindowW(wide("TrayWeatherHidden").as_ptr(), null());
            if !h.is_null() {
                PostMessageW(h, WM_CLOSE, 0, 0);
            }
            return;
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let name = wide(r"Local\tray-weather-single-instance");
        let _mutex = CreateMutexW(null(), 0, name.as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return; // already running
        }

        let (settings, settings_error) = match settings::load() {
            Ok(Some(s)) => (s, None),
            Ok(None) => {
                // First run: write the defaults and start with Windows (it can be unticked).
                let s = Settings::default();
                let mut err = settings::save(&s).err();
                if let Err(e) = autostart::enable() {
                    err = Some(e);
                }
                (s, err)
            }
            Err(e) => (Settings::default(), Some(e)),
        };
        // Keep the startup entry pointing at this exe if it was moved.
        if autostart::current().is_some_and(|c| c != autostart::command()) {
            let _ = autostart::enable();
        }

        let inst = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(null());
        let class = wide("TrayWeatherHidden");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: inst,
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&wc);
        // A hidden top-level window (not message-only) so it receives the TaskbarCreated
        // broadcast and power notifications.
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            class.as_ptr(),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            inst,
            null(),
        );
        let tc = wide("TaskbarCreated");
        APP.with_borrow_mut(|a| {
            *a = Some(App {
                hwnd,
                settings,
                settings_error,
                saved: cache::load(), // shown until the first refresh, which may fail
                weather: None,
                error: None,
                live: false,
                fails: 0,
                fetching: false,
                refetch: false,
                icon: null_mut(),
                icon_added: false,
                taskbar_created: RegisterWindowMessageW(tc.as_ptr()),
            })
        });
        app(refresh_weather);
        add_icon();
        start_fetch();

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn base_nid(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = ICON_ID;
    nid
}

fn set_tip(nid: &mut NOTIFYICONDATAW, tip: &str) {
    let mut n = 0;
    for (i, u) in tip.encode_utf16().take(nid.szTip.len() - 1).enumerate() {
        nid.szTip[i] = u;
        n = i + 1;
    }
    nid.szTip[n] = 0;
}

/// Tray icon edge in pixels at the taskbar's DPI.
fn icon_size() -> i32 {
    unsafe {
        let tray = FindWindowW(wide("Shell_TrayWnd").as_ptr(), null());
        let mut dpi = if tray.is_null() { 0 } else { GetDpiForWindow(tray) };
        if dpi == 0 {
            dpi = GetDpiForSystem();
        }
        GetSystemMetricsForDpi(SM_CXSMICON, dpi)
    }
}

fn taskbar_is_light() -> bool {
    autostart::hkcu_dword(
        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        "SystemUsesLightTheme",
    )
    .unwrap_or(0)
        != 0
}

/// Redraws the icon and tooltip from the current state and hands them to the shell.
fn update_icon() {
    let (text, dot, tip, hwnd, added) = app(|a| (icon_text(a), cache_dot(a), tooltip(a), a.hwnd, a.icon_added));
    let new = icon::render(&text, icon_size(), taskbar_is_light(), dot);
    let mut nid = base_nid(hwnd);
    nid.uFlags = NIF_ICON | NIF_TIP | NIF_SHOWTIP;
    nid.hIcon = new;
    set_tip(&mut nid, &tip);
    if added {
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) };
    }
    let old = app(|a| std::mem::replace(&mut a.icon, new));
    if !old.is_null() {
        unsafe { DestroyIcon(old) };
    }
}

/// Adds the tray icon; at logon Explorer may not be ready, so it retries every 5 s.
fn add_icon() {
    let hwnd = app(|a| {
        a.icon_added = false;
        a.hwnd
    });
    update_icon();
    let (icon, tip) = app(|a| (a.icon, tooltip(a)));
    let mut nid = base_nid(hwnd);
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
    nid.uCallbackMessage = WM_TRAY;
    nid.hIcon = icon;
    set_tip(&mut nid, &tip);
    unsafe {
        Shell_NotifyIconW(NIM_DELETE, &nid); // in case Explorer kept an old one
        if Shell_NotifyIconW(NIM_ADD, &nid) != 0 {
            nid.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            Shell_NotifyIconW(NIM_SETVERSION, &nid);
            app(|a| a.icon_added = true);
            KillTimer(hwnd, TIMER_ADD_ICON);
        } else {
            SetTimer(hwnd, TIMER_ADD_ICON, 5_000, None);
        }
    }
}

fn icon_text(a: &App) -> String {
    match &a.weather {
        Some(w) => deg(w.temp),
        None => "--".into(),
    }
}

/// The hover text; Windows shows at most 127 characters, so the error message is left out
/// (it stays in the details window) when it doesn't fit.
fn tooltip(a: &App) -> String {
    let status = match (&a.weather, &a.error) {
        (Some(w), _) if a.live => format!("Updated {}", w.updated),
        (Some(w), Some((t, _))) => format!("Refresh failed {t}, using cache from {}", w.updated),
        (Some(w), None) => format!("Using cache from {}", w.updated),
        (None, Some((t, _))) => format!("Refresh failed {t}, no cached data"),
        (None, None) => "Loading the weather".into(),
    };
    let base = match &a.weather {
        Some(w) => format!(
            "{} {} {}\nFeels {}, wind {:.0} {} {}\nToday {} / {}\n{status}",
            w.place,
            deg(w.temp),
            describe(w.code),
            deg(w.feels),
            w.wind,
            unit_label(&w.wind_unit),
            compass(w.wind_dir),
            deg(w.high),
            deg(w.low),
        ),
        None => format!("{}\n{status}", a.settings.city),
    };
    let settings = if a.settings_error.is_some() {
        "\nsettings.ini has an error (click for details)"
    } else {
        ""
    };
    let short = format!("{base}{settings}");
    let Some((_, e)) = &a.error else {
        return short;
    };
    let full = format!("{base}\n{e}{settings}");
    if full.encode_utf16().count() <= 127 {
        full
    } else {
        short
    }
}

fn popup_content(a: &App) -> popup::Content {
    let mut c = popup::Content::default();
    match &a.weather {
        Some(w) => {
            c.title = w.place.clone();
            c.big = format!("{}  {}", deg(w.temp), describe(w.code));
            let u = unit_label(&w.wind_unit);
            c.lines.push(format!("Feels like {}", deg(w.feels)));
            c.lines.push(format!(
                "Wind {:.0} {u} {}, gusts {:.0} {u}",
                w.wind,
                compass(w.wind_dir),
                w.gusts
            ));
            c.lines.push(format!("Humidity {:.0}%", w.humidity));
            let precip = w
                .precip_max
                .map(|p| format!(", precipitation {p:.0}%"))
                .unwrap_or_default();
            c.lines.push(format!("Today {} / {}{precip}", deg(w.high), deg(w.low)));
            c.lines.push(format!("Sunrise {}, sunset {}", w.sunrise, w.sunset));
            for h in &w.hours {
                c.hours.push([
                    h.time.clone(),
                    deg(h.temp),
                    describe(h.code).to_string(),
                    h.precip.map(|p| format!("{p:.0}%")).unwrap_or_default(),
                ]);
            }
            c.footer.push(if a.live {
                format!("Updated {}", w.updated)
            } else if w.cached {
                format!("From cache: the forecast for this hour, downloaded at {}", w.updated)
            } else {
                format!("From cache: downloaded at {}", w.updated)
            });
        }
        None => {
            c.title = a.settings.city.clone();
            c.big = if a.fetching {
                "Loading\u{2026}".into()
            } else {
                "No data".into()
            };
        }
    }
    if let Some((t, e)) = &a.error {
        c.footer.push(format!("Refresh failed at {t}: {e}"));
        c.footer.push("Retrying automatically.".into());
    }
    if let Some(e) = &a.settings_error {
        c.footer.push(format!("Settings: {e}"));
    }
    c.footer.push("Weather data by Open-Meteo.com".into());
    c
}

/// Re-reads settings.ini and starts a refresh on a worker thread.
fn start_fetch() {
    let started = app(|a| {
        if a.fetching {
            a.refetch = true;
            return None;
        }
        let before = a.settings.clone();
        match settings::load() {
            Ok(Some(s)) => {
                a.settings = s;
                a.settings_error = None;
            }
            Ok(None) => a.settings_error = None,
            Err(e) => a.settings_error = Some(e), // keep the last good settings
        }
        a.fetching = true;
        a.refetch = false;
        let changed = a.settings != before;
        if changed {
            // Another place or wind unit: stop showing the old one's numbers while this runs.
            refresh_weather(a);
        }
        Some(changed)
    });
    let Some(changed) = started else {
        return;
    };
    if changed {
        update_icon();
        popup::update(app(|a| popup_content(a)));
    }
    let (s, known, hwnd) = app(|a| {
        let known = a.saved.as_ref().and_then(|sv| sv.coords_for(&a.settings));
        (a.settings.clone(), known, a.hwnd as usize)
    });
    unsafe { KillTimer(hwnd as HWND, TIMER_REFRESH) };
    std::thread::spawn(move || {
        let r = weather::fetch(&s, known);
        if let Ok(sv) = &r {
            let _ = cache::save(sv); // without the file, only a restart loses the forecast
        }
        let boxed = Box::into_raw(Box::new((s, r)));
        unsafe { PostMessageW(hwnd as HWND, WM_FETCHED, 0, boxed as LPARAM) };
    });
}

fn schedule(hwnd: HWND, minutes: f64) {
    let ms = (minutes * 60_000.0) as u32;
    // Let Windows batch the wake-up with others (up to 10% late, at most 1 min).
    unsafe { SetCoalescableTimer(hwnd, TIMER_REFRESH, ms, None, (ms / 10).min(60_000)) };
}

fn on_fetched(s: Settings, r: Result<Saved, String>) {
    let (hwnd, again, delay) = app(|a| {
        a.fetching = false;
        let stale = s != a.settings; // the city changed while this request ran
        if !stale {
            match r {
                Ok(sv) => {
                    a.saved = Some(sv);
                    a.error = None;
                    a.live = true;
                    a.fails = 0;
                }
                Err(e) => {
                    a.error = Some((now_hhmm(), e));
                    a.live = false;
                    a.fails += 1;
                }
            }
        }
        // After a failure this moves the cached forecast on to the current hour, or clears
        // it once it has run out.
        refresh_weather(a);
        let every = a.settings.refresh_minutes as f64;
        let delay = if a.fails == 0 {
            every
        } else {
            [1.0f64, 2.0, 5.0, 10.0][(a.fails as usize - 1).min(3)].min(every)
        };
        (a.hwnd, a.refetch || stale, delay)
    });
    update_icon();
    popup::update(app(|a| popup_content(a)));
    if again {
        start_fetch();
    } else {
        schedule(hwnd, delay);
    }
}

fn icon_rect(hwnd: HWND) -> RECT {
    let id = NOTIFYICONIDENTIFIER {
        cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
        hWnd: hwnd,
        uID: ICON_ID,
        guidItem: unsafe { std::mem::zeroed() },
    };
    let mut rc = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    if unsafe { Shell_NotifyIconGetRect(&id, &mut rc) } != 0 {
        // Overflow area closed, or no answer: use the mouse position.
        let mut p = POINT { x: 0, y: 0 };
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut p) };
        rc = RECT {
            left: p.x,
            top: p.y,
            right: p.x + 1,
            bottom: p.y + 1,
        };
    }
    rc
}

fn toggle_popup(hwnd: HWND) {
    if popup::is_visible() {
        popup::hide();
    } else if !popup::just_hidden() {
        let c = app(|a| popup_content(a));
        popup::show(c, icon_rect(hwnd));
    }
}

fn show_menu(hwnd: HWND) {
    popup::hide();
    let city = app(|a| a.settings.city.clone());
    let auto = autostart::current().is_some();
    unsafe {
        let m = CreatePopupMenu();
        let cities = CreatePopupMenu();
        let mut known = false;
        for (i, (name, _, _)) in settings::PRESETS.iter().enumerate() {
            let on = name.eq_ignore_ascii_case(&city);
            known |= on;
            AppendMenuW(
                cities,
                MF_STRING | if on { MF_CHECKED } else { 0 },
                CMD_CITY + i,
                wide(name).as_ptr(),
            );
        }
        if !known {
            AppendMenuW(
                cities,
                MF_STRING | MF_CHECKED | MF_GRAYED,
                0,
                wide(&format!("{city} (from settings.ini)")).as_ptr(),
            );
        }
        AppendMenuW(cities, MF_SEPARATOR, 0, null());
        AppendMenuW(
            cities,
            MF_STRING,
            CMD_SETTINGS,
            wide("Other city: edit settings\u{2026}").as_ptr(),
        );
        AppendMenuW(m, MF_STRING, CMD_REFRESH, wide("Refresh now").as_ptr());
        AppendMenuW(m, MF_POPUP, cities as usize, wide("City").as_ptr());
        AppendMenuW(m, MF_STRING, CMD_SETTINGS, wide("Edit settings\u{2026}").as_ptr());
        AppendMenuW(
            m,
            MF_STRING | if auto { MF_CHECKED } else { 0 },
            CMD_AUTOSTART,
            wide("Start with Windows").as_ptr(),
        );
        AppendMenuW(m, MF_SEPARATOR, 0, null());
        AppendMenuW(m, MF_STRING, CMD_ABOUT, wide("About").as_ptr());
        AppendMenuW(m, MF_STRING, CMD_EXIT, wide("Exit").as_ptr());
        let mut p = POINT { x: 0, y: 0 };
        GetCursorPos(&mut p);
        SetForegroundWindow(hwnd); // so the menu closes when clicking elsewhere
        let cmd = TrackPopupMenu(
            m,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            p.x,
            p.y,
            0,
            hwnd,
            null(),
        ) as usize;
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(m); // also destroys the submenu
        run_command(hwnd, cmd);
    }
}

fn run_command(hwnd: HWND, cmd: usize) {
    match cmd {
        CMD_REFRESH => start_fetch(),
        CMD_SETTINGS => open_settings(),
        CMD_AUTOSTART => {
            let r = if autostart::current().is_some() {
                autostart::disable()
            } else {
                autostart::enable()
            };
            if let Err(e) = r {
                app(|a| a.settings_error = Some(e));
                update_icon();
            }
        }
        CMD_ABOUT => about::show(),
        CMD_EXIT => unsafe {
            DestroyWindow(hwnd);
        },
        c if (CMD_CITY..CMD_CITY + settings::PRESETS.len()).contains(&c) => {
            let (name, lat, lon) = settings::PRESETS[c - CMD_CITY];
            let s = app(|a| {
                a.settings.city = name.into();
                a.settings.coords = Some((lat, lon));
                refresh_weather(a); // the old city's forecast doesn't match: shows "--"
                a.error = None;
                a.fails = 0;
                a.settings.clone()
            });
            if let Err(e) = settings::save(&s) {
                app(|a| a.settings_error = Some(e));
            }
            update_icon();
            start_fetch();
        }
        _ => {}
    }
}

/// Opens settings.ini in Notepad (a separate process; this one stays GDI-only).
fn open_settings() {
    if !settings::path().exists() {
        let s = app(|a| a.settings.clone());
        if let Err(e) = settings::save(&s) {
            app(|a| a.settings_error = Some(e));
            update_icon();
            return;
        }
    }
    let mut cmd = wide(&format!("notepad.exe \"{}\"", settings::path().display()));
    unsafe {
        let si = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            ..std::mem::zeroed()
        };
        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
        if CreateProcessW(
            null(),
            cmd.as_mut_ptr(),
            null(),
            null(),
            0,
            0,
            null(),
            null(),
            &si,
            &mut pi,
        ) != 0
        {
            CloseHandle(pi.hThread);
            CloseHandle(pi.hProcess);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Live check against Open-Meteo: `cargo test -- --ignored`. Prints the tooltip and writes
    /// the popup as target/popup-preview/*.ppm.
    #[test]
    #[ignore]
    fn live_popup() {
        let s = Settings::default();
        let sv = weather::fetch(&s, None).expect("fetch");
        let lviv = Settings {
            city: "Lviv".into(),
            coords: None,
            ..Settings::default()
        };
        let geo = weather::fetch(&lviv, None).expect("fetch with geocoding");
        assert!(geo.geocoded && geo.matches(&lviv));
        let gw = weather::weather_at(&geo, "Lviv", geo.fetched_at).unwrap();
        println!(
            "geocoded Lviv ({}, {}): {} {}",
            geo.lat,
            geo.lon,
            deg(gw.temp),
            describe(gw.code)
        );
        // As if the network went down three hours later.
        let later = weather::weather_at(&sv, &s.city, sv.fetched_at + 3 * 3600).expect("cached hour");
        println!("from cache 3 h later: {} {}", deg(later.temp), describe(later.code));
        let mut a = App {
            hwnd: null_mut(),
            settings: s,
            settings_error: None,
            saved: Some(sv),
            weather: None,
            error: None,
            live: true,
            fails: 0,
            fetching: false,
            refetch: false,
            icon: null_mut(),
            icon_added: false,
            taskbar_created: 0,
        };
        refresh_weather(&mut a);
        let tip = tooltip(&a);
        println!("tooltip ({} UTF-16 units):\n{tip}", tip.encode_utf16().count());
        assert!(tip.encode_utf16().count() < 128);
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/popup-preview");
        std::fs::create_dir_all(&dir).unwrap();
        let c = popup_content(&a);
        popup::render_to_file(&c, 144, true, &dir.join("light.ppm"));
        popup::render_to_file(&c, 144, false, &dir.join("dark.ppm"));

        // Offline with the cached forecast: the tooltip must still fit.
        a.weather = Some(later);
        a.live = false;
        a.error = Some((
            now_hhmm(),
            "request to api.open-meteo.com failed (WinHTTP error 12007)".into(),
        ));
        let tip = tooltip(&a);
        println!("offline tooltip ({} UTF-16 units):\n{tip}", tip.encode_utf16().count());
        assert!(tip.encode_utf16().count() < 128);
        let c = popup_content(&a);
        popup::render_to_file(&c, 144, true, &dir.join("offline-light.ppm"));
        popup::render_to_file(&c, 144, false, &dir.join("offline-dark.ppm"));
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let ready = APP.with_borrow(|a| a.is_some());
        if !ready {
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        if msg == app(|a| a.taskbar_created) {
            add_icon(); // Explorer restarted
            return 0;
        }
        match msg {
            WM_TRAY => {
                match (lp & 0xFFFF) as u32 {
                    NIN_SELECT | NIN_KEYSELECT => toggle_popup(hwnd),
                    WM_CONTEXTMENU => show_menu(hwnd),
                    _ => {}
                }
                0
            }
            WM_FETCHED => {
                let b = Box::from_raw(lp as *mut (Settings, Result<Saved, String>));
                let (s, r) = *b;
                on_fetched(s, r);
                0
            }
            WM_TIMER => {
                match wp {
                    TIMER_REFRESH => start_fetch(),
                    TIMER_ADD_ICON => add_icon(),
                    _ => {}
                }
                0
            }
            WM_POWERBROADCAST => {
                if wp == PBT_APMRESUMEAUTOMATIC as usize && !app(|a| a.fetching) {
                    schedule(hwnd, 0.5); // after sleep: refresh once the network is back
                }
                1
            }
            WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_DPICHANGED => {
                update_icon(); // light/dark taskbar or scaling changed
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_DESTROY => {
                let mut nid = base_nid(hwnd);
                nid.uFlags = 0;
                Shell_NotifyIconW(NIM_DELETE, &nid);
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}
