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

//! The last good forecast, in %LOCALAPPDATA%\tray-weather\cache.json: shown at startup and
//! while the network or Open-Meteo is down. It also remembers the coordinates the geocoder
//! found for a city name, so that name isn't looked up again.

use crate::settings::Settings;
use serde_json::{Value, json};
use std::path::PathBuf;

const VERSION: i64 = 1;

/// One saved place: the raw Open-Meteo forecast and what it was fetched for.
#[derive(Clone, Debug)]
pub struct Saved {
    /// Unix seconds (UTC), like every time in the file.
    pub fetched_at: i64,
    pub city: String,
    pub lat: f64,
    pub lon: f64,
    /// The coordinates came from the geocoder for `city` (not from settings.ini).
    pub geocoded: bool,
    pub wind_unit: String,
    pub forecast: Value,
}

/// Coordinates closer than this (about 1 cm) are the same place: what settings.ini says and
/// what cache.json reads back can differ in the last digit of a long decimal.
const SAME_PLACE_DEG: f64 = 1e-7;

impl Saved {
    /// The coordinates to fetch for `s`: its own, or the ones looked up earlier for its city name.
    pub fn coords_for(&self, s: &Settings) -> Option<(f64, f64)> {
        match s.coords {
            Some(c) => Some(c),
            // Full Unicode lowercase, so "київ" matches "Київ".
            None => {
                (self.geocoded && self.city.to_lowercase() == s.city.to_lowercase()).then_some((self.lat, self.lon))
            }
        }
    }

    /// This forecast is for the place and wind unit `s` asks for.
    pub fn matches(&self, s: &Settings) -> bool {
        self.wind_unit == s.wind_unit
            && self.coords_for(s).is_some_and(|(lat, lon)| {
                (lat - self.lat).abs() < SAME_PLACE_DEG && (lon - self.lon).abs() < SAME_PLACE_DEG
            })
    }

    fn to_json(&self) -> Value {
        json!({
            "version": VERSION,
            "fetched_at": self.fetched_at,
            "city": self.city,
            "lat": self.lat,
            "lon": self.lon,
            "geocoded": self.geocoded,
            "wind_unit": self.wind_unit,
            "forecast": self.forecast,
        })
    }

    fn from_json(v: &Value) -> Option<Saved> {
        if v["version"].as_i64() != Some(VERSION) {
            return None;
        }
        Some(Saved {
            fetched_at: v["fetched_at"].as_i64()?,
            city: v["city"].as_str()?.to_string(),
            lat: v["lat"].as_f64()?,
            lon: v["lon"].as_f64()?,
            geocoded: v["geocoded"].as_bool()?,
            wind_unit: v["wind_unit"].as_str()?.to_string(),
            forecast: v["forecast"].clone(),
        })
    }
}

pub fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("tray-weather")
}

/// The saved forecast; `None` if there is none or the file can't be read.
pub fn load() -> Option<Saved> {
    let bytes = std::fs::read(dir().join("cache.json")).ok()?;
    Saved::from_json(&serde_json::from_slice(&bytes).ok()?)
}

/// Replaces the saved forecast. Written to a temporary file first, so a crash mid-write
/// leaves the old cache intact.
pub fn save(s: &Saved) -> Result<(), String> {
    let d = dir();
    std::fs::create_dir_all(&d).map_err(|e| format!("can't create {}: {e}", d.display()))?;
    let tmp = d.join("cache.json.tmp");
    std::fs::write(&tmp, s.to_json().to_string()).map_err(|e| format!("can't write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, d.join("cache.json")).map_err(|e| format!("can't replace cache.json: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved(city: &str, geocoded: bool) -> Saved {
        Saved {
            fetched_at: 0,
            city: city.into(),
            lat: 46.48,
            lon: 30.72,
            geocoded,
            wind_unit: "ms".into(),
            forecast: json!({}),
        }
    }

    fn settings(city: &str, coords: Option<(f64, f64)>) -> Settings {
        Settings {
            city: city.into(),
            coords,
            ..Settings::default()
        }
    }

    #[test]
    fn geocoded_coords_reused_for_the_same_name_only() {
        let sv = saved("Odesa", true);
        assert_eq!(sv.coords_for(&settings("odesa", None)), Some((46.48, 30.72)));
        assert!(sv.matches(&settings("Odesa", None)));
        assert_eq!(sv.coords_for(&settings("Dnipro", None)), None);
        assert!(!sv.matches(&settings("Dnipro", None)));
        assert!(saved("Київ", true).matches(&settings("київ", None)));
    }

    #[test]
    fn coords_match_despite_last_digit_noise() {
        let sv = Saved {
            lat: 46.482_500_000_000_01,
            ..saved("Odesa", false)
        };
        assert!(sv.matches(&settings("Odesa", Some((46.4825, 30.72)))));
        assert!(!sv.matches(&settings("Odesa", Some((46.4826, 30.72)))));
    }

    #[test]
    fn explicit_coords_are_not_reused_for_a_bare_name() {
        let sv = saved("Odesa", false);
        assert_eq!(sv.coords_for(&settings("Odesa", None)), None);
        assert!(sv.matches(&settings("Home", Some((46.48, 30.72)))));
        assert!(!sv.matches(&settings("Odesa", Some((50.0, 30.0)))));
    }

    #[test]
    fn wind_unit_must_match() {
        let sv = saved("Odesa", true);
        let s = Settings {
            wind_unit: "kmh".into(),
            ..settings("Odesa", None)
        };
        assert!(!sv.matches(&s));
    }

    #[test]
    fn json_round_trip() {
        let sv = saved("Odesa", true);
        let back = Saved::from_json(&sv.to_json()).unwrap();
        assert_eq!(
            (back.city, back.lat, back.lon, back.geocoded),
            ("Odesa".into(), 46.48, 30.72, true)
        );
    }
}
