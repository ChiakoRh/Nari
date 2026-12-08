// SPDX-License-Identifier: GPL-3.0-or-later

// `libmpv2-sys` asks for `mpv.lib` without a search path, and the Tauri shell
// has its own workspace, so the main workspace's `.cargo/config.toml` cannot
// help with a relative path. The binary's own build script supplies an absolute
// one, whatever directory cargo was started from.

fn main() {
    let manifest = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR is set");
    let lib_dir = std::path::Path::new(&manifest).join("../../resources/libmpv");
    println!("cargo:rustc-link-search=native={}", lib_dir.display());
    println!("cargo:rerun-if-changed={}", lib_dir.display());

    tauri_build::build()
}
