<div align="center">

<img src="screenshots/nari-banner.png" alt="Nari">

# Nari

### A native music player for Windows

![Platform](https://img.shields.io/badge/platform-Windows-2b2b31?style=for-the-badge)
![Status](https://img.shields.io/badge/status-beta-e8a33d?style=for-the-badge)
![License](https://img.shields.io/badge/license-GPL--3.0--or--later-ec6076?style=for-the-badge)
![Built with Rust](https://img.shields.io/badge/built%20with-Rust-f0f0f2?style=for-the-badge)

[Download](https://github.com/ChiakoRh/Nari/releases/latest) &nbsp;·&nbsp;
[Features](#features) &nbsp;·&nbsp;
[Screenshots](#screenshots) &nbsp;·&nbsp;
[Build from source](#build-from-source)

</div>

---

## Why Nari

> **Nari is in early beta.** The player works and the library survives updates,
> but expect rough edges, missing corners and the occasional crash. Bug reports
> are welcome; back up your tags before editing them in bulk.

Most desktop players either run a whole browser to draw a list of songs, or ask
you to manage a media server. Nari does neither. It is a single native window
drawn by `CUI`, it decodes with `libmpv`, and it keeps your library in one
SQLite file that never leaves your machine.

It starts in about a second, idles below one percent CPU, and stays usable on
a 2011 laptop with no GPU driver worth the name. Everything on screen is
virtualized, so a library of fifty thousand songs scrolls as smoothly as a
library of fifty.

![Home](screenshots/home.png?v=2)

## Features

**Library**

- Scan any folder into a local library, with covers, artist and album artwork
- Songs, albums, artists, genres, folders and playlists, each sortable and
  searchable
- Favorites, play history and skip tracking
- Edit a song's tags and write them back to the file
- Smart playlists that update themselves from a rule list
- Merge two artists, split one apart, or ignore a folder without rescanning
- Per-playlist covers, saved alongside the rest of your artwork

**Lyrics**

- A synced `.lrc` beside the file, or fetched from LRCLIB
- A timing editor that stamps the line playing right now
- A translation or romanization shown under each line, never saved

**Playback**

- `libmpv` under the hood, so FLAC, ALAC, M4A, MP3, Opus, Vorbis, WAV and
  anything else ffmpeg reads will play
- Gapless queue with repeat, shuffle and a reorderable up-next list
- Seek, volume, mute, and a hardware media-key handler

**Integrations**

- Last.fm scrobbling, with an offline queue
- Discord Rich Presence
- A tray icon that keeps the player running when the window is closed
- Online metadata and cover lookup through the iTunes Search API, shown
  before anything is written
- An update check, an offline badge and a notification history

**Looks**

- Dark and light themes, or a palette built from the artwork of the song
  playing right now, at two depths
- Twelve derived accents to pick from, or set your own
- Bundled Poppins and Noto Sans JP, so text looks the same on every machine

## Screenshots

Every shot below was taken while a different song was playing, so each page
shows the palette that song's artwork produces.

| | |
| --- | --- |
| ![Home](screenshots/home.png?v=2) | ![Songs](screenshots/songs.png?v=2) |
| **Home**, a banner for the last song played | **Songs**, with covers, sort and a heart per row |
| ![Albums](screenshots/albums.png?v=2) | ![Album](screenshots/album-12.png?v=2) |
| **Albums**, art first | **An album**, ready to play or queue |
| ![Queue](screenshots/queue.png?v=2) | ![Now playing](screenshots/fullscreen.png?v=2) |
| **Up next**, reorderable and clearable | **Now playing**, full page with lyrics |
| ![Settings](screenshots/settings.png?v=2) | ![Settings, interface](screenshots/settings-interface.png?v=2) |
| **Settings**, palette depth and accents | **Settings, interface**, scale and corners |

## Download

Go to the [releases page](https://github.com/ChiakoRh/Nari/releases) and pick
the installer, or [grab the latest one
directly](https://github.com/ChiakoRh/Nari/releases/latest).

The installer is per user: it lands in `%LOCALAPPDATA%\Programs\Nari`, needs no
administrator prompt, and registers itself in *Apps & features*. The release
page also carries a portable zip if you would rather not install anything.

Your library, covers and settings live in `%APPDATA%\Nari`. They survive an
uninstall unless you explicitly answer yes to deleting them.

## Build from source

You need a Rust toolchain and an MSVC C compiler.

```sh
cargo build --workspace
cargo test --workspace
cargo run -p nari
```

The audio backend needs `libmpv-2.dll` next to the executable. To fetch it from
the official `mpv-player/mpv` release, with a SHA-256 check against the digest
published by GitHub:

```powershell
.\tools\setup-libmpv.ps1
```

The script accepts `-ZipPath` if you have already downloaded the archive.
Without libmpv the interface still builds, but playback reports a clear error
instead of starting.

To build the installer you will also want `NSIS` (`winget install NSIS.NSIS`):

```powershell
powershell -ExecutionPolicy Bypass -File .\tools\package.ps1
```

That produces a portable folder and zip in `dist\`, and `Nari-<version>-setup.exe`
next to them. Add `-SkipBuild` to reuse an existing release binary, or
`-PortableOnly` to stop after the zip.

## How it is put together

| Part | Crate |
| --- | --- |
| Interface | [`ryuko`](https://github.com/yappologistic/ryuko), the Rust binding for `CUI` |
| Audio | `libmpv2`, WASAPI output, gapless |
| Tags | `lofty`, pure Rust |
| Library | `rusqlite`, one file, bundled SQLite |

Three crates: `nari-ipc` for shared types, `nari-core` for scanning, the
database and playback, `nari-app` for the window.

## License

GPL-3.0-or-later. The full text is in [LICENSE](LICENSE).

The shipped `libmpv-2.dll` is an unmodified official LGPL build, licensed
LGPL-2.1-or-later; see
[resources/libmpv/LICENSE.txt](resources/libmpv/LICENSE.txt) for its source and
checksum. The bundled fonts are SIL OFL 1.1, with their licence texts in
`resources/fonts`.
