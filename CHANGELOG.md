# Changelog

All notable changes to tray-weather. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- Offline cache: each successful refresh saves the next 24 hours of forecast to
  `%LOCALAPPDATA%\tray-weather\cache.json`. At startup, and while a refresh fails (no
  network, Open-Meteo down), the icon keeps showing that saved forecast, moving on to the
  current hour's numbers; it shows `--` only once the saved forecast has run out.
- A dot in the icon's bottom-right corner when its data comes from the cache: gray, or red
  once the saved forecast is more than 2 hours old.
- The coordinates the geocoder finds for a city name are remembered, so a city given in
  `settings.ini` without coordinates is looked up once instead of at every refresh, and
  works offline too.
- The exe has its own icon (a cloud with the sun behind it), shown in Explorer, Task Manager
  and the Startup apps list.
- The exe carries version info: Task Manager lists it as "Tray Weather", the Startup apps
  list shows Bohdan Mart as its publisher, and Explorer's Properties → Details shows its
  version and copyright. A version such as `-rc.1`, `-beta` or `-alpha` is marked as a
  pre-release, and any other pre-release suffix, such as `-dev`, as a private build.
- An About dialog, from "About" in the tray menu: name, version, copyright, description,
  links to the GitHub repository and to Open-Meteo, and the GPL's no-warranty notice.

### Changed

- The tooltip says where the data comes from: `Updated 16:46`, or
  `Refresh failed 16:48, using cache from 16:46`. The error message moved to the details
  window when it doesn't fit in the tooltip's 127 characters.
- The details window marks cached data with "From cache:".
- The README and the comments in a newly written `settings.ini` recommend giving a city's
  coordinates, since the geocoder may pick another place of the same name.
- Hourly forecasts now include feels-like temperature, wind, gusts and humidity, so every
  line of the details window can be filled from the cache.
- Times (hours, sunrise/sunset, "Updated") are shown in the PC's time zone, correct across a
  change between summer and winter time. Open-Meteo applies one UTC offset to a whole
  response, so its offset is no longer used. All times are kept in UTC, including in
  `cache.json`. Adds the `chrono` dependency.

### Fixed

- After `settings.ini` is changed to another city or wind unit, the icon and tooltip no longer
  show the old city's numbers while the next refresh runs.

## [0.1.0] - 2026-11-14

First release.

- The current temperature in the tray icon, drawn with GDI only, so the app never wakes a
  discrete GPU.
- Tooltip with conditions, feels-like temperature, wind and today's high/low; details window
  with humidity, precipitation, sunrise/sunset and the next six hours.
- Tray menu: Refresh now, City (Kyiv, Lviv, or any place through `settings.ini`), Edit
  settings, Start with Windows, Exit.
- Data from Open-Meteo, refreshed every 20 minutes (configurable), with retries after a
  failure and a refresh after waking from sleep.
- `install.ps1` builds, installs and starts the app through Explorer.
- Licensed under GPL-3.0-or-later.
