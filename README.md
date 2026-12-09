# Nari

Nari is a desktop music player written in Rust, with a native interface and
`libmpv` for decoding. It scans a folder into a local SQLite library, plays
every format ffmpeg supports, and keeps itself out of the way: no server, no
browser engine, one window.

## Design

- Interface: `ryuko` 0.4, the Rust binding for CUI. It renders in software on
  machines without Vulkan and provides a virtualized `data_grid`.
- Audio: `libmpv2` 7.0.1, with WASAPI output and gapless playback.
- Metadata: `lofty`, which reads tags without a native dependency.
- Database: `rusqlite` with a bundled SQLite, stored in one local file.
- Code: three crates, `nari-ipc` for shared types, `nari-core` for scanning and
  playback, `nari-app` for the interface.

The interface is English only. It renders in software, so it runs on machines
without a working Vulkan driver, and memory use is a design constraint rather
than an afterthought.

## Installing

Download the [latest release](https://github.com/ChiakoRh/Nari/releases/latest)
and run its installer. It installs for the current user in
`%LOCALAPPDATA%\Programs\Nari`, so there is no administrator prompt, and it
registers itself in *Apps & features*. The library, covers and settings live in
`%APPDATA%\Nari` and survive an uninstall unless you answer yes to deleting
them.

The release page also carries a portable zip with the same files, which runs
from any folder.

## Building

You need a Rust toolchain and an MSVC C compiler.

```sh
cargo build --workspace
cargo test --workspace
cargo run -p nari
```

The audio backend needs `libmpv-2.dll` next to the executable. To install it
from the official `mpv-player/mpv` release, with a SHA-256 check against the
digest published by GitHub:

```powershell
.\tools\setup-libmpv.ps1
```

The script accepts `-ZipPath` if you have already downloaded the archive.
Without libmpv, the interface still builds, but playback reports a clear error.

## Packaging

```powershell
powershell -ExecutionPolicy Bypass -File .\tools\package.ps1
```

Builds `nari` in release, copies the executable, `libmpv-2.dll`, the fonts and
the tray icon into `dist\Nari-<version>-win64`, zips that folder, and then runs
`makensis` on `tools\nari.nsi` to produce `dist\Nari-<version>-setup.exe`.
`-SkipBuild` reuses an existing release binary, `-PortableOnly` stops after the
zip. NSIS comes from `winget install NSIS.NSIS`; without it the script still
produces the portable zip.

## Measuring

```sh
cargo run -p spikes --bin spike_idle
cargo run -p spikes --bin spike_grid
cargo run -p spikes --bin spike_mpv -- "path/to/file.flac"
```

The first counts frames while the window is idle. The second measures frame
time on 50,000 virtualized rows. The third checks that audio reaches WASAPI.
Each prints a `VERDICT` line.

For a windowed screenshot, use `CUI_SCREENSHOT=out.png CUI_SCREENSHOT_FRAMES=90
cargo run`. Add `CUI_RENDERER=software` when the GPU path does not work.

## License

GPL-3.0-or-later. The full text is in `LICENSE`.

The shipped `libmpv-2.dll` is an unmodified official LGPL build, licensed
LGPL-2.1-or-later; see `resources/libmpv/LICENSE.txt` for its source and
checksum. The bundled fonts are SIL OFL 1.1, with their licence texts in
`resources/fonts`.
