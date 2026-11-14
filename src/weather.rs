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

//! Fetches the forecast from Open-Meteo (open-meteo.com, free, no key) over WinHTTP.

use crate::settings::Settings;
use crate::wide;
use serde_json::Value;
use std::ptr::null;
use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::Networking::WinHttp::*;

#[derive(Clone, Debug)]
pub struct Hour {
    pub time: String, // "14:00"
    pub temp: f64,
    pub code: i64,
    pub precip: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct Weather {
    pub place: String,
    pub temp: f64,
    pub feels: f64,
    pub code: i64,
    pub wind: f64,
    pub wind_dir: f64,
    pub gusts: f64,
    pub humidity: f64,
    pub wind_unit: String,
    pub high: f64,
    pub low: f64,
    pub precip_max: Option<f64>,
    pub sunrise: String,
    pub sunset: String,
    pub hours: Vec<Hour>,
}

/// Everything the network thread needs; it runs off the UI thread.
pub fn fetch(s: &Settings) -> Result<Weather, String> {
    let (lat, lon) = match s.coords {
        Some(c) => c,
        None => geocode(&s.city)?,
    };
    let path = format!(
        "/v1/forecast?latitude={lat}&longitude={lon}\
         &current=temperature_2m,apparent_temperature,weather_code,wind_speed_10m,wind_direction_10m,wind_gusts_10m,relative_humidity_2m\
         &hourly=temperature_2m,weather_code,precipitation_probability\
         &daily=temperature_2m_max,temperature_2m_min,precipitation_probability_max,sunrise,sunset\
         &wind_speed_unit={}&timezone=auto&forecast_days=2&forecast_hours=7",
        s.wind_unit
    );
    let body = http_get("api.open-meteo.com", &path)?;
    let v: Value = serde_json::from_slice(&body).map_err(|e| format!("bad forecast JSON: {e}"))?;
    parse(&v, s)
}

fn geocode(city: &str) -> Result<(f64, f64), String> {
    let path = format!("/v1/search?name={}&count=1&language=en&format=json", percent_encode(city));
    let body = http_get("geocoding-api.open-meteo.com", &path)?;
    let v: Value = serde_json::from_slice(&body).map_err(|e| format!("bad geocoding JSON: {e}"))?;
    let r = &v["results"][0];
    match (r["latitude"].as_f64(), r["longitude"].as_f64()) {
        (Some(a), Some(b)) => Ok((a, b)),
        _ => Err(format!("no place called \"{city}\" found")),
    }
}

fn parse(v: &Value, s: &Settings) -> Result<Weather, String> {
    if v["error"].as_bool() == Some(true) {
        return Err(format!("Open-Meteo: {}", v["reason"].as_str().unwrap_or("error")));
    }
    let c = &v["current"];
    let d = &v["daily"];
    let h = &v["hourly"];
    let num = |x: &Value, what: &str| x.as_f64().ok_or_else(|| format!("forecast has no {what}"));
    let hhmm = |x: &Value| x.as_str().and_then(|t| t.split('T').nth(1)).unwrap_or("?").to_string();
    let mut hours = Vec::new();
    if let Some(times) = h["time"].as_array() {
        // Index 0 is the current hour; show the ones after it.
        for i in 1..times.len() {
            hours.push(Hour {
                time: hhmm(&times[i]),
                temp: num(&h["temperature_2m"][i], "hourly temperature")?,
                code: h["weather_code"][i].as_i64().unwrap_or(-1),
                precip: h["precipitation_probability"][i].as_f64(),
            });
        }
    }
    Ok(Weather {
        place: s.city.clone(),
        temp: num(&c["temperature_2m"], "temperature")?,
        feels: num(&c["apparent_temperature"], "feels-like temperature")?,
        code: c["weather_code"].as_i64().unwrap_or(-1),
        wind: num(&c["wind_speed_10m"], "wind speed")?,
        wind_dir: c["wind_direction_10m"].as_f64().unwrap_or(0.0),
        gusts: c["wind_gusts_10m"].as_f64().unwrap_or(0.0),
        humidity: c["relative_humidity_2m"].as_f64().unwrap_or(0.0),
        wind_unit: s.wind_unit.clone(),
        high: num(&d["temperature_2m_max"][0], "daily high")?,
        low: num(&d["temperature_2m_min"][0], "daily low")?,
        precip_max: d["precipitation_probability_max"][0].as_f64(),
        sunrise: hhmm(&d["sunrise"][0]),
        sunset: hhmm(&d["sunset"][0]),
        hours,
    })
}

fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

struct Handle(*mut core::ffi::c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

fn check(ok: bool, what: &str) -> Result<(), String> {
    if ok { Ok(()) } else { Err(format!("{what} failed (WinHTTP error {})", unsafe { GetLastError() })) }
}

/// HTTPS GET with WinHTTP: the system's TLS and proxy settings, no extra dependencies.
fn http_get(host: &str, path: &str) -> Result<Vec<u8>, String> {
    unsafe {
        let agent = wide(concat!("tray-weather/", env!("CARGO_PKG_VERSION")));
        let session = Handle(WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0));
        check(!session.0.is_null(), "WinHttpOpen")?;
        // resolve, connect, send, receive (ms)
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 10_000, 15_000);
        let host_w = wide(host);
        let conn = Handle(WinHttpConnect(session.0, host_w.as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0));
        check(!conn.0.is_null(), "connecting")?;
        let verb = wide("GET");
        let path_w = wide(path);
        let req = Handle(WinHttpOpenRequest(conn.0, verb.as_ptr(), path_w.as_ptr(), null(), null(), null(), WINHTTP_FLAG_SECURE));
        check(!req.0.is_null(), "WinHttpOpenRequest")?;
        check(WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0) != 0, &format!("request to {host}"))?;
        check(WinHttpReceiveResponse(req.0, std::ptr::null_mut()) != 0, &format!("response from {host}"))?;
        let mut status: u32 = 0;
        let mut len = 4u32;
        check(
            WinHttpQueryHeaders(
                req.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&mut status as *mut u32).cast(),
                &mut len,
                std::ptr::null_mut(),
            ) != 0,
            "reading the status code",
        )?;
        let mut body = Vec::new();
        let mut buf = vec![0u8; 16 * 1024];
        loop {
            let mut got = 0u32;
            check(WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut got) != 0, "reading the response")?;
            if got == 0 {
                break;
            }
            body.extend_from_slice(&buf[..got as usize]);
            if body.len() > 4 << 20 {
                return Err("response too large".into());
            }
        }
        if status != 200 {
            let text = String::from_utf8_lossy(&body);
            return Err(format!("{host} answered HTTP {status}: {}", text.chars().take(120).collect::<String>()));
        }
        Ok(body)
    }
}

/// WMO weather interpretation codes, as Open-Meteo documents them.
pub fn describe(code: i64) -> &'static str {
    match code {
        0 => "Clear",
        1 => "Mainly clear",
        2 => "Partly cloudy",
        3 => "Overcast",
        45 | 48 => "Fog",
        51 => "Light drizzle",
        53 => "Drizzle",
        55 => "Heavy drizzle",
        56 | 57 => "Freezing drizzle",
        61 => "Light rain",
        63 => "Rain",
        65 => "Heavy rain",
        66 | 67 => "Freezing rain",
        71 => "Light snow",
        73 => "Snow",
        75 => "Heavy snow",
        77 => "Snow grains",
        80 => "Light showers",
        81 => "Showers",
        82 => "Heavy showers",
        85 => "Snow showers",
        86 => "Heavy snow showers",
        95 => "Thunderstorm",
        96 | 99 => "Thunderstorm, hail",
        _ => "Unknown",
    }
}

pub fn compass(deg: f64) -> &'static str {
    const P: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
    P[(((deg % 360.0 + 360.0) % 360.0 + 22.5) / 45.0) as usize % 8]
}

pub fn unit_label(u: &str) -> &'static str {
    match u {
        "kmh" => "km/h",
        "mph" => "mph",
        "kn" => "kn",
        _ => "m/s",
    }
}

/// Whole degrees, without "-0".
pub fn deg(t: f64) -> String {
    format!("{}\u{b0}", t.round() as i64)
}
