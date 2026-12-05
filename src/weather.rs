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

use crate::cache::{Saved, unix_now};
use crate::settings::Settings;
use crate::wide;
use chrono::{Local, TimeZone, Timelike};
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
    /// Local "HH:MM" when the forecast was downloaded.
    pub updated: String,
    /// The numbers are the forecast for this hour from an older download, not current
    /// conditions.
    pub cached: bool,
}

/// How long after a download its "current" block is shown; after that, the hourly forecast.
const LIVE_SECS: i64 = 30 * 60;

/// Downloads the forecast; runs off the UI thread. `known`: coordinates for `s` remembered
/// from an earlier geocoder lookup, so the name isn't looked up again.
pub fn fetch(s: &Settings, known: Option<(f64, f64)>) -> Result<Saved, String> {
    let ((lat, lon), geocoded) = match (s.coords, known) {
        (Some(c), _) => (c, false),
        (None, Some(c)) => (c, true),
        (None, None) => (geocode(&s.city)?, true),
    };
    // timezone=auto sets where the daily entries (high/low, sunrise) start and end. Open-Meteo
    // uses the city's UTC offset at request time for the whole response, so near a change
    // between summer and winter time its offset is an hour wrong for part of the forecast.
    // So times are requested as Unix seconds and converted locally; see `weather_in`.
    let path = format!(
        "/v1/forecast?latitude={lat}&longitude={lon}\
         &current=temperature_2m,apparent_temperature,weather_code,wind_speed_10m,wind_direction_10m,wind_gusts_10m,relative_humidity_2m\
         &hourly=temperature_2m,apparent_temperature,weather_code,wind_speed_10m,wind_direction_10m,wind_gusts_10m,relative_humidity_2m,precipitation_probability\
         &daily=temperature_2m_max,temperature_2m_min,precipitation_probability_max,sunrise,sunset\
         &wind_speed_unit={}&timezone=auto&timeformat=unixtime&forecast_days=2&forecast_hours=24",
        s.wind_unit
    );
    let body = http_get("api.open-meteo.com", &path)?;
    let forecast: Value = serde_json::from_slice(&body).map_err(|e| format!("bad forecast JSON: {e}"))?;
    if forecast["error"].as_bool() == Some(true) {
        return Err(format!(
            "Open-Meteo: {}",
            forecast["reason"].as_str().unwrap_or("error")
        ));
    }
    let saved = Saved {
        fetched_at: unix_now(),
        city: s.city.clone(),
        lat,
        lon,
        geocoded,
        wind_unit: s.wind_unit.clone(),
        forecast,
    };
    weather_at(&saved, &s.city, saved.fetched_at)?; // don't keep a forecast that can't be shown
    Ok(saved)
}

fn geocode(city: &str) -> Result<(f64, f64), String> {
    let path = format!(
        "/v1/search?name={}&count=1&language=en&format=json",
        percent_encode(city)
    );
    let body = http_get("geocoding-api.open-meteo.com", &path)?;
    let v: Value = serde_json::from_slice(&body).map_err(|e| format!("bad geocoding JSON: {e}"))?;
    let r = &v["results"][0];
    match (r["latitude"].as_f64(), r["longitude"].as_f64()) {
        (Some(a), Some(b)) => Ok((a, b)),
        _ => Err(format!("no place called \"{city}\" found")),
    }
}

/// The weather to show at `now` (Unix seconds) from a downloaded forecast: its "current"
/// block while the download is fresh, then the hourly forecast for the hour containing `now`.
/// Fails once the forecast no longer covers `now`. Times are shown in the PC's time zone.
pub fn weather_at(sv: &Saved, place: &str, now: i64) -> Result<Weather, String> {
    weather_in(sv, place, now, &Local)
}

/// `weather_at` with times shown in `tz`. All times in the forecast and the cache are Unix
/// seconds (UTC); the offset Open-Meteo sends is ignored, because it applies one offset to the
/// whole response, even across a change between summer and winter time.
fn weather_in<Tz: TimeZone>(sv: &Saved, place: &str, now: i64, tz: &Tz) -> Result<Weather, String> {
    let v = &sv.forecast;
    let c = &v["current"];
    let d = &v["daily"];
    let h = &v["hourly"];
    let num = |x: &Value, what: &str| x.as_f64().ok_or_else(|| format!("forecast has no {what}"));
    let local = |t: i64| tz.timestamp_opt(t, 0).single();
    let hhmm = |t: Option<i64>| {
        t.and_then(local)
            .map_or("?".into(), |l| format!("{:02}:{:02}", l.hour(), l.minute()))
    };

    // Hourly entries are one per UTC hour, unaffected by clock changes.
    let times = h["time"].as_array().ok_or("forecast has no hours")?;
    let i = times
        .iter()
        .rposition(|t| t.as_i64().is_some_and(|t| t <= now))
        .filter(|&i| times[i].as_i64().is_some_and(|t| now < t + 3600))
        .ok_or("the saved forecast has run out")?;
    // Today's daily entry: the one whose midday falls on today's local date. Its start is a
    // midnight at Open-Meteo's fixed offset, which can be an hour off local midnight.
    let today = local(now).ok_or("can't convert the time")?.date_naive();
    let day = d["time"]
        .as_array()
        .and_then(|days| {
            days.iter().position(|t| {
                t.as_i64()
                    .and_then(|t| local(t + 12 * 3600))
                    .is_some_and(|l| l.date_naive() == today)
            })
        })
        .ok_or("the saved forecast has run out")?;

    let cached = !(now - sv.fetched_at < LIVE_SECS && c.is_object());
    let at = |name: &str| if cached { &h[name][i] } else { &c[name] };

    let mut hours = Vec::new();
    for j in i + 1..times.len().min(i + 7) {
        hours.push(Hour {
            time: hhmm(times[j].as_i64()),
            temp: num(&h["temperature_2m"][j], "hourly temperature")?,
            code: h["weather_code"][j].as_i64().unwrap_or(-1),
            precip: h["precipitation_probability"][j].as_f64(),
        });
    }
    Ok(Weather {
        place: place.to_string(),
        temp: num(at("temperature_2m"), "temperature")?,
        feels: num(at("apparent_temperature"), "feels-like temperature")?,
        code: at("weather_code").as_i64().unwrap_or(-1),
        wind: num(at("wind_speed_10m"), "wind speed")?,
        wind_dir: at("wind_direction_10m").as_f64().unwrap_or(0.0),
        gusts: at("wind_gusts_10m").as_f64().unwrap_or(0.0),
        humidity: at("relative_humidity_2m").as_f64().unwrap_or(0.0),
        wind_unit: sv.wind_unit.clone(),
        high: num(&d["temperature_2m_max"][day], "daily high")?,
        low: num(&d["temperature_2m_min"][day], "daily low")?,
        precip_max: d["precipitation_probability_max"][day].as_f64(),
        sunrise: hhmm(d["sunrise"][day].as_i64()),
        sunset: hhmm(d["sunset"][day].as_i64()),
        hours,
        updated: hhmm(Some(sv.fetched_at)),
        cached,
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
    if ok {
        Ok(())
    } else {
        Err(format!("{what} failed (WinHTTP error {})", unsafe { GetLastError() }))
    }
}

/// HTTPS GET with WinHTTP: the system's TLS and proxy settings, no extra dependencies.
fn http_get(host: &str, path: &str) -> Result<Vec<u8>, String> {
    unsafe {
        let agent = wide(concat!("tray-weather/", env!("CARGO_PKG_VERSION")));
        let session = Handle(WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ));
        check(!session.0.is_null(), "WinHttpOpen")?;
        // resolve, connect, send, receive (ms)
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 10_000, 15_000);
        let host_w = wide(host);
        let conn = Handle(WinHttpConnect(
            session.0,
            host_w.as_ptr(),
            INTERNET_DEFAULT_HTTPS_PORT,
            0,
        ));
        check(!conn.0.is_null(), "connecting")?;
        let verb = wide("GET");
        let path_w = wide(path);
        let req = Handle(WinHttpOpenRequest(
            conn.0,
            verb.as_ptr(),
            path_w.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ));
        check(!req.0.is_null(), "WinHttpOpenRequest")?;
        check(
            WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0) != 0,
            &format!("request to {host}"),
        )?;
        check(
            WinHttpReceiveResponse(req.0, std::ptr::null_mut()) != 0,
            &format!("response from {host}"),
        )?;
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
            check(
                WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut got) != 0,
                "reading the response",
            )?;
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
            return Err(format!(
                "{host} answered HTTP {status}: {}",
                text.chars().take(120).collect::<String>()
            ));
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

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;
    use serde_json::json;

    /// 16:00 local time (UTC+2), as Open-Meteo sends it with timeformat=unixtime.
    const BASE: i64 = 1_796_479_200;
    const MIDNIGHT: i64 = 1_796_421_600; // 00:00 local of the same day

    /// The tests' local time zone, so they don't depend on the PC's.
    fn plus(hours: i32) -> FixedOffset {
        FixedOffset::east_opt(hours * 3600).unwrap()
    }

    fn weather_at(sv: &Saved, place: &str, now: i64) -> Result<Weather, String> {
        weather_in(sv, place, now, &plus(2))
    }

    /// 24 hours from 16:00, the temperature at hour k being k; "current" reads 99.
    fn saved(fetched_at: i64) -> Saved {
        let k: Vec<i64> = (0..24).collect();
        let forecast = json!({
            "utc_offset_seconds": 0, // not the real 7200: the label asserts fail if it is used
            "current": {
                "time": BASE + 1800, "temperature_2m": 99.0, "apparent_temperature": 95.0,
                "weather_code": 0, "wind_speed_10m": 9.0, "wind_direction_10m": 90.0,
                "wind_gusts_10m": 12.0, "relative_humidity_2m": 50.0,
            },
            "hourly": {
                "time": k.iter().map(|k| BASE + k * 3600).collect::<Vec<_>>(),
                "temperature_2m": k.iter().map(|&k| k as f64).collect::<Vec<_>>(),
                "apparent_temperature": k.iter().map(|&k| k as f64 - 4.0).collect::<Vec<_>>(),
                "weather_code": vec![3; 24],
                "wind_speed_10m": vec![2.0; 24],
                "wind_direction_10m": vec![180.0; 24],
                "wind_gusts_10m": vec![4.0; 24],
                "relative_humidity_2m": vec![80.0; 24],
                "precipitation_probability": vec![10.0; 24],
            },
            "daily": {
                "time": [MIDNIGHT, MIDNIGHT + 86_400],
                "temperature_2m_max": [1.0, 2.0],
                "temperature_2m_min": [-1.0, -2.0],
                "precipitation_probability_max": [10.0, 20.0],
                "sunrise": [MIDNIGHT + 7 * 3600 + 30 * 60, MIDNIGHT + 86_400 + 7 * 3600 + 31 * 60],
                "sunset": [MIDNIGHT + 16 * 3600 + 15 * 60, MIDNIGHT + 86_400 + 16 * 3600 + 14 * 60],
            },
        });
        Saved {
            fetched_at,
            city: "Kyiv".into(),
            lat: 50.45,
            lon: 30.52,
            geocoded: false,
            wind_unit: "ms".into(),
            forecast,
        }
    }

    #[test]
    fn fresh_download_shows_current_conditions() {
        let w = weather_at(&saved(BASE + 1800), "Kyiv", BASE + 1800).unwrap();
        assert!(!w.cached);
        assert_eq!((w.temp, w.feels, w.humidity), (99.0, 95.0, 50.0));
        assert_eq!(w.hours.len(), 6);
        assert_eq!(w.hours[0].time, "17:00");
        assert_eq!((w.sunrise.as_str(), w.sunset.as_str()), ("07:30", "16:15"));
        assert_eq!(w.updated, "16:30");
    }

    /// Fails if the labels or the choice of today's daily entry use the forecast's offset
    /// instead of the local zone: at UTC+3 (summer time), 23:30 at the forecast's +2 is
    /// already 00:30 the next day.
    #[test]
    fn local_zone_not_forecast_offset() {
        let now = MIDNIGHT + 86_400 - 1800;
        let w = weather_in(&saved(BASE), "Kyiv", now, &plus(3)).unwrap();
        assert_eq!((w.high, w.updated.as_str()), (2.0, "17:00"));
        assert_eq!(w.hours[0].time, "01:00");
        let w = weather_in(&saved(BASE), "Kyiv", now, &plus(2)).unwrap();
        assert_eq!(w.high, 1.0);
    }

    #[test]
    fn old_download_shows_the_forecast_for_this_hour() {
        let w = weather_at(&saved(BASE + 1800), "Kyiv", BASE + 5 * 3600 + 10).unwrap();
        assert!(w.cached);
        assert_eq!(
            (w.temp, w.feels, w.wind, w.gusts, w.humidity),
            (5.0, 1.0, 2.0, 4.0, 80.0)
        );
        assert_eq!(w.hours[0].time, "22:00");
        assert_eq!(w.high, 1.0);
    }

    #[test]
    fn after_midnight_the_next_day_is_used() {
        let w = weather_at(&saved(BASE), "Kyiv", BASE + 9 * 3600).unwrap(); // 01:00
        assert_eq!((w.temp, w.high, w.low), (9.0, 2.0, -2.0));
        assert_eq!(w.sunrise, "07:31");
    }

    #[test]
    fn fewer_hours_near_the_end_then_nothing() {
        let w = weather_at(&saved(BASE), "Kyiv", BASE + 20 * 3600).unwrap();
        assert_eq!(w.hours.len(), 3);
        assert!(weather_at(&saved(BASE), "Kyiv", BASE + 24 * 3600).is_err());
        assert!(weather_at(&saved(BASE), "Kyiv", BASE - 1).is_err());
    }
}
