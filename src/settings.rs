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

//! settings.ini in %APPDATA%\tray-weather: a few `key = value` lines.

use std::path::PathBuf;

/// Cities offered in the tray menu, with their coordinates so no lookup is needed.
pub const PRESETS: &[(&str, f64, f64)] = &[("Kyiv", 50.4501, 30.5234), ("Lviv", 49.8397, 24.0297)];

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub city: String,
    /// Exact coordinates; when absent the city name is looked up through Open-Meteo's geocoder.
    pub coords: Option<(f64, f64)>,
    pub refresh_minutes: u32,
    /// Open-Meteo's `wind_speed_unit`: ms, kmh, mph or kn.
    pub wind_unit: String,
}

impl Default for Settings {
    fn default() -> Self {
        let (city, lat, lon) = PRESETS[0];
        Settings {
            city: city.into(),
            coords: Some((lat, lon)),
            refresh_minutes: 20,
            wind_unit: "ms".into(),
        }
    }
}

pub fn dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("tray-weather")
}

pub fn path() -> PathBuf {
    dir().join("settings.ini")
}

/// Reads the file; `Ok(None)` when it doesn't exist (first run).
pub fn load() -> Result<Option<Settings>, String> {
    let p = path();
    let bytes = match std::fs::read(&p) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("can't read {}: {e}", p.display())),
    };
    let text = String::from_utf8_lossy(&bytes);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let mut s = Settings {
        coords: None,
        ..Settings::default()
    };
    let (mut lat, mut lon) = (None, None);
    for (n, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            return Err(format!("settings.ini line {}: expected key = value", n + 1));
        };
        let (k, v) = (k.trim().to_ascii_lowercase(), v.trim());
        let num = |v: &str| {
            v.parse::<f64>()
                .map_err(|_| format!("settings.ini line {}: {k} is not a number", n + 1))
        };
        match k.as_str() {
            "city" => s.city = v.to_string(),
            "latitude" => lat = Some(num(v)?),
            "longitude" => lon = Some(num(v)?),
            "refresh_minutes" => s.refresh_minutes = (num(v)? as u32).clamp(5, 240),
            "wind_unit" => {
                let u = v.to_ascii_lowercase();
                if !["ms", "kmh", "mph", "kn"].contains(&u.as_str()) {
                    return Err(format!(
                        "settings.ini line {}: wind_unit must be ms, kmh, mph or kn",
                        n + 1
                    ));
                }
                s.wind_unit = u;
            }
            _ => {} // unknown keys are ignored
        }
    }
    if s.city.is_empty() {
        return Err("settings.ini: city is empty".into());
    }
    s.coords = match (lat, lon) {
        (Some(a), Some(b)) => Some((a, b)),
        (None, None) => None,
        _ => return Err("settings.ini: give both latitude and longitude, or neither".into()),
    };
    Ok(Some(s))
}

pub fn save(s: &Settings) -> Result<(), String> {
    let coords = match s.coords {
        Some((lat, lon)) => format!("latitude = {lat}\nlongitude = {lon}\n"),
        None => "# latitude = 50.4501\n# longitude = 30.5234\n".into(),
    };
    let text = format!(
        "# tray-weather settings. Save this file, then choose \"Refresh now\" in the tray menu.\n\
         #\n\
         # city: any place name; it is looked up with Open-Meteo's geocoder unless\n\
         # latitude and longitude are given (then the name is only a label).\n\
         # Giving them is recommended: the geocoder may pick another place of the same name.\n\
         # Picking a city in the tray menu rewrites this file.\n\
         city = {}\n\
         {coords}\
         # How often to fetch, in minutes (5-240).\n\
         refresh_minutes = {}\n\
         # Wind speed unit: ms, kmh, mph or kn.\n\
         wind_unit = {}\n",
        s.city, s.refresh_minutes, s.wind_unit
    );
    std::fs::create_dir_all(dir()).map_err(|e| format!("can't create {}: {e}", dir().display()))?;
    std::fs::write(path(), text).map_err(|e| format!("can't write {}: {e}", path().display()))
}
