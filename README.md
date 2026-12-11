# <img src="assets/icon/tray-weather.ico" width="48"> tray-weather


The current temperature in the Windows system tray, as a replacement for the taskbar weather
that goes away with Widgets (the Windows Web Experience Pack).

<!-- Taken at 150% display scaling (778×601 px); shown at 1/1.5 of that, so it's the size it
     appears on a 100% screen and stays sharp on high-DPI ones. -->
<img src="docs/details-popup.png" width="519" alt="The details window open above the taskbar, showing Kyiv at 6° and partly cloudy, with the next six hours below; the tray icon reads 6°">

- The tray icon shows the temperature (`7°`, or `-12` when the degree sign doesn't fit).
- Hover it to see conditions, feels-like temperature, wind and today's high/low.
- Left-click it for a details window: humidity, chance of precipitation, sunrise/sunset and the next six hours.
  Click it, press Esc or click elsewhere to close it.
- Right-click it for the menu: **Refresh now**, **City** (Kyiv, Lviv, or another city through the settings file), **Edit settings…**, **Start with Windows**, **Exit**.

Weather data comes from [Open-Meteo](https://open-meteo.com/), which is free and needs no API key.

## Why it's built this way

On a laptop with a discrete NVIDIA GPU, any program that opens Direct3D while the NVIDIA chip
drives a screen (an HDMI monitor, for example) can keep that chip awake, which roughly doubles
idle power draw on battery. That includes Electron, WebView2 and Chromium apps, and Widgets.
tray-weather draws everything with plain GDI: the tray icon is a GDI bitmap that Explorer
shows, and the details window is drawn with GDI text calls. It never loads `dxgi.dll`,
`d3d*.dll`, OpenGL or any NVIDIA DLL.

It's also frugal: one ~360 KB exe with no runtime, ~3 MB private memory, and no CPU use
between refreshes. It fetches every 20 minutes (configurable) on a short-lived thread,
through Windows' own HTTP stack (WinHTTP), and lets Windows batch the timer with other
wake-ups.

## Installation

Requires 64-bit Windows 10 version 1703 (Creators Update, 2017) or later.

### Install from a release

No installer and no Rust needed: the app is a single exe.

1. Download `tray-weather.exe` from the
   [latest release](https://github.com/Mart-Bogdan/win-tray-weather/releases/latest).
2. Move it to a folder where it can stay. The app starts with Windows from wherever the exe
   is, so don't leave it in Downloads. For example, paste `%LOCALAPPDATA%\Programs` into
   Explorer's address bar (if Explorer can't find it, paste `%LOCALAPPDATA%` and create a
   `Programs` folder there), create a `tray-weather` folder in it and move the exe there.
3. Double-click it. The temperature appears in the system tray.

The exe isn't code-signed, so on the first start Windows may show
**Windows protected your PC**. Click **More info**, then **Run anyway**. Your browser may
also ask whether to keep the download.

To update, choose **Exit** in the tray menu, replace the exe with the new one and start it
again.

### Build and install

Requires Rust (the MSVC toolchain).

```powershell
powershell -ExecutionPolicy Bypass -File install.ps1
```

This closes a running copy, builds the release exe, copies it to
`%LOCALAPPDATA%\Programs\tray-weather\tray-weather.exe` and starts it. Run it again after
changing the code.

To build only: `cargo build --release`, which makes `target\release\tray-weather.exe`.

### First run

On its first run the app writes `%APPDATA%\tray-weather\settings.ini` and turns on
**Start with Windows**: an entry named `tray-weather` under
`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`. Untick it in the menu to remove the entry.
While the entry exists, the app keeps it pointing at the exe it was started from.

If Windows hides the icon under the `^` arrow, drag it onto the taskbar, or turn it on in
Settings → Personalization → Taskbar → Other system tray icons.

## Settings

`%APPDATA%\tray-weather\settings.ini` (**Edit settings…** opens it in Notepad):

```ini
city = Kyiv
latitude = 50.4501
longitude = 30.5234
refresh_minutes = 20
wind_unit = ms
```

- **city**: picking Kyiv or Lviv in the **City** menu writes the name and coordinates.
  For any other place, set `city` and either give its `latitude`/`longitude` or delete those
  lines. With coordinates, the name is only a label. Without them, the name is looked up with
  Open-Meteo's geocoder, which takes the best-known place of that name; the coordinates it finds
  are remembered, so the lookup happens once per name.

  **Giving the coordinates is recommended:** many names are shared (there are dozens of
  villages called Kamianka in Ukraine alone), and the geocoder can pick the wrong one
  without telling you. Copy them from any map (in Google Maps, right-click the place) and
  check the result with **Refresh now**.
- **refresh_minutes**: 5–240.
- **wind_unit**: `ms`, `kmh`, `mph` or `kn`. Temperatures are always °C.

After saving, choose **Refresh now**: every refresh re-reads the file. If the file has a
mistake, the app keeps the last good settings and shows the error in the details window.

## Behavior

- Each successful refresh saves the forecast for the next 24 hours to
  `%LOCALAPPDATA%\tray-weather\cache.json`. When a refresh fails (no network during an
  outage, say), the icon keeps showing the saved forecast, moving on to the current hour's
  numbers, with a gray dot in its bottom-right corner, red once the saved forecast is more
  than 2 hours old. The tooltip says "using cache from"
  and when it was downloaded; the details window also says why the refresh failed. It
  retries after 1, 2, 5 and then every 10 minutes. Once the saved forecast has run out, the
  icon shows `--`.
- At startup the icon shows the saved forecast straight away, with the gray dot, until the
  first refresh succeeds.
- All times (the hourly forecast, sunrise/sunset, "Updated") are shown in this PC's time
  zone, not the chosen city's. For a city in another time zone, its sunrise at 07:00 local
  time appears as the corresponding time on your clock.
- After the laptop wakes from sleep, it refreshes within ~30 s.
- If Explorer restarts, the icon comes back by itself. At sign-in it keeps retrying until the
  taskbar is ready.
- Only one copy runs at a time. `tray-weather.exe --exit` closes the running copy.

## Checking it stays off the NVIDIA GPU

With the app running (ideally with the HDMI monitor attached, which is when other apps load the driver):

```powershell
tasklist /m nv* /fi "IMAGENAME eq tray-weather.exe"
```

The expected answer is `INFO: No tasks are running which match the specified criteria.`
`Check-NvidiaPower.ps1` shouldn't list `tray-weather.exe` either.

## Development

Format with `cargo fmt` before committing; `rustfmt.toml` sets the line width. Formatting-only commits are
listed in `.git-blame-ignore-revs`, which GitHub's blame view skips. For `git blame` to skip them in your
clone too, run once:

```powershell
git config blame.ignoreRevsFile .git-blame-ignore-revs
```

Don't start the exe directly from a terminal inside a packaged (Store/MSIX) app, such as
Claude Desktop's: it would inherit that app's file and registry redirection, so its
`settings.ini` and startup entry would land in the package's private storage. Notepad then
can't open the settings, and the startup entry does nothing. `install.ps1` avoids this by
starting the app through Explorer. Double-clicking the exe, the Start menu and Windows'
startup all work too.

## Tests

- `cargo test` checks the cache and forecast-hour logic, renders the tray icon text at
  16–32 px into `target\icon-preview\*.pgm`, and the icon without the cache dot, with the gray one and with the red one into
  `target\icon-preview\dot_*.ppm`.
- `cargo test -- --ignored` fetches live data for Kyiv and, through the geocoder, Lviv,
  prints the tooltip and renders the details window, online and as if offline, into
  `target\popup-preview\*.ppm`.

## Uninstall

Untick **Start with Windows**, choose **Exit**, then delete
`%LOCALAPPDATA%\Programs\tray-weather`, `%LOCALAPPDATA%\tray-weather` and
`%APPDATA%\tray-weather`.

## License

Copyright (C) 2026 Bohdan Mart. tray-weather is free software, licensed under the
GNU General Public License, version 3 or (at your option) any later version
(`GPL-3.0-or-later`). See [LICENSE](LICENSE).
