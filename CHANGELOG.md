# Changelog

All notable changes to tray-weather. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Changed

- The exe's icon has more sizes (40, 64, 72 and 96 px), so the About dialog's logo and title
  bar icon are drawn from a picture of the right size at every scaling. The About dialog's
  taskbar button has a 72 px icon of its own, which shrinks cleanly to the button.

### Fixed

- The About dialog's icons follow the scaling of the display it is on: on a display scaled
  differently from the main one, its title bar showed the small icon enlarged and its logo
  was stretched (issue #1).

## [0.2.0] - 2026-12-05

### Added

- Offline cache: the forecast is saved to `%LOCALAPPDATA%\tray-weather\cache.json` and shown
  at startup and while a refresh fails, for up to 24 hours. A dot in the icon's corner marks
  cached data: gray, or red once it is more than 2 hours old.
- The coordinates the geocoder returns for a city name are saved too, so the name is looked
  up once and works offline.
- The exe has its own icon, shown in Explorer, Task Manager and the Startup apps list, and
  version info (name, publisher, version, copyright).
- An About dialog, from "About" in the tray menu.

### Changed

- The tooltip and the details window show whether the data is fresh or from the cache, and
  when a refresh failed.
- Hourly forecasts now include feels-like temperature, wind, gusts and humidity, so every
  line of the details window can be filled from the cache.
- Times are shown in the PC's time zone, correct across a change between summer and winter
  time. Open-Meteo applies one UTC offset to a whole response, so its offset is no longer
  used. All times are kept in UTC, including in `cache.json`. Adds the `chrono` dependency.
- The README and a newly written `settings.ini` recommend giving a city's coordinates.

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
