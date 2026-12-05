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

//! Embeds the application icon (assets/icon/tray-weather.ico) into the exe, so Explorer,
//! Task Manager and the Startup apps list show it. The icon itself is built by
//! assets/icon/build_ico.sh and committed; this only compiles the resource script with the
//! Windows SDK's rc.exe.

fn main() {
    // Listing any file here replaces Cargo's default of rerunning on every change in the
    // package, so list everything the resource depends on.
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon/tray-weather.rc");
    println!("cargo:rerun-if-changed=assets/icon/tray-weather.ico");

    embed_resource::compile("assets/icon/tray-weather.rc", embed_resource::NONE)
        .manifest_optional()
        .expect("compiling assets/icon/tray-weather.rc");
}
