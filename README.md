# Nari

Nari is a desktop music player written in Rust. It is a rewrite of the
Electron app Nora, which played audio through Chromium's media stack and
failed on real FLAC and m4a libraries with `CODE 3/4` and
`PIPELINE_ERROR_DECODE`. Nari gives decoding to `libmpv`.

## Status

Nari does not play music yet. The project is in milestone M0, where the
architecture is checked with measurements. The three probes are written but
their numbers are not recorded yet. See `PROGRESS.md` for the current state
and `PLAN.md` for the milestones.

Performance and memory claims are deliberately absent until they are measured
on the target machine.

## Design

- Interface: `ryuko` 0.4, the Rust binding for CUI. It renders in software on
  machines without Vulkan and provides a virtualized `data_grid`.
- Audio: `libmpv2` 7.0.1, with WASAPI output and gapless playback.
- Metadata: `lofty`, which reads tags without a native dependency.
- Database: `rusqlite` with a bundled SQLite, stored in one local file.
- Code: three crates, `nari-ipc` for shared types, `nari-core` for scanning and
  playback, `nari-app` for the interface.

The interface is English only. The machine this targets is an i3-2310M with
2 cores, 4 threads and 3.9 GB of RAM.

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

Nari is written from scratch. The Nora repository is MIT and is not
relicensed here. The shipped `libmpv-2.dll` is LGPL-3.0-or-later.
