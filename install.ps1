# Builds tray-weather, copies it to %LOCALAPPDATA%\Programs\tray-weather and starts it there.
# Usage: powershell -ExecutionPolicy Bypass -File install.ps1
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

$dest = Join-Path $env:LOCALAPPDATA 'Programs\tray-weather'
$exe = Join-Path $dest 'tray-weather.exe'

# Close a running copy cleanly first: its tray icon goes away, and the exe it runs from (the
# installed one or target\release) can be replaced.
$running = @(Get-Process tray-weather -ErrorAction SilentlyContinue)
if ($running.Count) {
    $any = $running[0].Path
    & $any --exit
    $deadline = (Get-Date).AddSeconds(5)
    while ((Get-Process tray-weather -ErrorAction SilentlyContinue) -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 200 }
    if (Get-Process tray-weather -ErrorAction SilentlyContinue) { throw 'tray-weather is still running; quit it from its tray menu and run this again.' }
}

cargo build --release
if ($LASTEXITCODE -ne 0) { throw "cargo build failed with exit code $LASTEXITCODE" }

New-Item -ItemType Directory -Force $dest | Out-Null
Copy-Item .\target\release\tray-weather.exe $exe -Force
# Symbols for crash and memory dumps; a debugger looks for the PDB next to the exe.
Copy-Item .\target\release\tray_weather.pdb $dest -Force
# When "Start with Windows" is on, the app points the startup entry at the exe it runs from.
# Start it through Explorer rather than as a child of this shell: a shell inside a packaged
# (MSIX) app such as Claude Desktop passes on its file and registry redirection, and the app's
# settings.ini and startup entry would then land in that package's private storage, where
# Notepad and Windows' own startup can't see them (2026-11-14).
explorer.exe $exe
Write-Host "Installed and started $exe"
