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

//! Embeds the Windows resources into the exe:
//! - the application icon (assets/icon/tray-weather.ico), so Explorer, Task Manager and the
//!   Startup apps list show it; the icon itself is built by assets/icon/build_ico.sh and
//!   committed;
//! - the About dialog's large icon (assets/icon/taskbar.ico, icon 2), which its taskbar
//!   button shows; built by the same script;
//! - a version resource (`VERSIONINFO`): version, author, license and description from
//!   Cargo.toml, the display name from `DISPLAY_NAME`;
//! - the application manifest (assets/tray-weather.manifest);
//! - the About dialog (assets/about.rc). src/about.rs fills in its texts; the display name
//!   and copyright line reach it as the TRAY_WEATHER_DISPLAY_NAME and TRAY_WEATHER_COPYRIGHT
//!   compile-time environment variables, so the dialog matches the version resource.
//!
//! A missing resource compiler fails the build: an exe without its icon and version info is
//! not one to ship.

use std::env;
use winresource::{VersionInfo, WindowsResource};

/// Human-readable name for FileDescription, which Task Manager shows as the process name,
/// and ProductName. Explorer's Properties → Details shows both.
const DISPLAY_NAME: &str = "Tray Weather";

/// Publisher of the exe, for CompanyName, which Settings → Apps → Startup lists as the
/// publisher. The one who publishes the builds, not the `authors` list in Cargo.toml, which may
/// also name other maintainers.
const COMPANY_NAME: &str = "Bohdan Mart";

/// Years for LegalCopyright, matching the `Copyright (C)` line atop every source file.
// Kept by hand, e.g. "2026-2027" once the code changes in 2027, together with those lines:
// the build date would claim a year for unchanged code, and the copyright year is when the
// work was written or changed.
const COPYRIGHT_YEARS: &str = "2026";

fn main() {
    // Listing any file here replaces Cargo's default of rerunning on every change in the
    // package, so list everything the resource depends on. Cargo.toml supplies the version,
    // author and description.
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=assets/icon/tray-weather.ico");
    println!("cargo:rerun-if-changed=assets/icon/taskbar.ico");
    println!("cargo:rerun-if-changed=assets/tray-weather.manifest");
    println!("cargo:rerun-if-changed=assets/about.rc");
    println!("cargo:rustc-env=TRAY_WEATHER_DISPLAY_NAME={DISPLAY_NAME}");

    // `new()` fills the numeric FILEVERSION/PRODUCTVERSION with MAJOR.MINOR.PATCH.0.
    let mut res = WindowsResource::new();

    // The version strings keep the full package version, suffix included (`0.2.0-dev`). Set
    // here rather than left to `new()`'s defaults, which
    // <https://github.com/BenjaminRi/winresource/pull/50> would turn into the four-part
    // `0.2.0.0`.
    let version = env::var("CARGO_PKG_VERSION").unwrap_or_default();
    set_text(&mut res, "FileVersion", &version);
    set_text(&mut res, "ProductVersion", &version);

    // Absolute, so the icon doesn't rely on winresource passing the crate root to rc.exe as an
    // include path.
    let manifest_dir = env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
    // The lowest icon ID is the one Explorer shows for the exe; set_icon uses ID 1.
    res.set_icon(&format!("{manifest_dir}/assets/icon/tray-weather.ico"));
    res.set_manifest_file(&format!("{manifest_dir}/assets/tray-weather.manifest"));
    // about.rc includes <windows.h>, which rc.exe finds only in the Windows SDK's include
    // directories.
    res.add_toolkit_include(true);
    // rc.exe takes the forward slashes in both paths as they are.
    let rc_dir = manifest_dir.replace('\\', "/");
    // The taskbar icon is written here rather than through winresource's own setters, which
    // write `'` in paths as `\'` (winresource issue 19, see set_text). src/about.rs loads it as
    // TASKBAR_ICON.
    res.append_rc_content(&format!("2 ICON \"{rc_dir}/assets/icon/taskbar.ico\""));
    res.append_rc_content(&format!("#include \"{rc_dir}/assets/about.rc\""));

    set_text(&mut res, "FileDescription", DISPLAY_NAME);
    set_text(&mut res, "ProductName", DISPLAY_NAME);
    // The exe is named after the package.
    let name = env::var("CARGO_PKG_NAME").unwrap_or_default();
    set_text(&mut res, "InternalName", &name);
    set_text(&mut res, "OriginalFilename", &format!("{name}.exe"));

    // Cargo joins several authors with ':'. An entry may carry an email, "Name <email>", which
    // stays out of the exe.
    let authors = env::var("CARGO_PKG_AUTHORS")
        .unwrap_or_default()
        .split(':')
        .map(|author| author.split('<').next().unwrap_or_default().trim())
        .filter(|author| !author.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    let holders = if authors.is_empty() {
        String::new()
    } else {
        format!("Copyright (C) {COPYRIGHT_YEARS} {authors}")
    };
    // The About dialog states the license in its own words.
    println!("cargo:rustc-env=TRAY_WEATHER_COPYRIGHT={holders}");
    let license = env::var("CARGO_PKG_LICENSE").unwrap_or_default();
    let copyright = [holders.as_str(), license.as_str()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(". ");
    set_text(&mut res, "CompanyName", COMPANY_NAME);
    if !copyright.is_empty() {
        set_text(&mut res, "LegalCopyright", &copyright);
    }
    if let Ok(description) = env::var("CARGO_PKG_DESCRIPTION")
        && !description.is_empty()
    {
        set_text(&mut res, "Comments", &description);
    }

    // The numeric version carries only MAJOR.MINOR.PATCH; the string fields keep the full
    // version verbatim. A pre-release part (`-…`) means this is not a release: alpha, beta,
    // preview or rc, alone or numbered (`-rc.1`, `-beta2`), is a pre-release; anything else
    // (such as `-dev`) is a private build. Build metadata (`+…`) alone is still a release.
    let pre = env::var("CARGO_PKG_VERSION_PRE")
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !pre.is_empty() {
        let is_prerelease = pre.split(['.', '-']).any(|identifier| {
            matches!(
                identifier.trim_end_matches(|c: char| c.is_ascii_digit()),
                "alpha" | "beta" | "preview" | "rc"
            )
        });
        if is_prerelease {
            res.set_version_info(VersionInfo::FILEFLAGS, VersionInfo::VS_FF_PRERELEASE);
        } else {
            // VS_FF_PRIVATEBUILD requires the PrivateBuild string to be set.
            set_text(&mut res, "PrivateBuild", &version);
            res.set_version_info(VersionInfo::FILEFLAGS, VersionInfo::VS_FF_PRIVATEBUILD);
        }
    }

    // compile() links the resource into every binary of the package.
    // about::tests::render_about creates the About dialog from its test executable's own
    // resources; compile_for("tray-weather") would provide them too, since Cargo passes a
    // bin's link arguments to that bin's unit tests as well. It would leave out only
    // integration tests, examples and benches, which this package has none of.
    res.compile().expect("compiling the Windows resources");
}

/// Sets a version-info string. winresource writes `'` as `\'`, and rc.exe keeps the
/// backslash, so an apostrophe becomes the typographic `’`
/// (<https://github.com/BenjaminRi/winresource/issues/19>).
fn set_text(res: &mut WindowsResource, name: &str, value: &str) {
    res.set(name, &value.replace('\'', "\u{2019}"));
}
