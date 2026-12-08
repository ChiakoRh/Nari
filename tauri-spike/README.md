# Tauri spike

Throwaway measurement, not part of the player. It exists to answer one
question with numbers from this machine: can a WebView2 frontend hold an
acceptable frame rate and memory footprint on an i3-2310M with 3.9 GB of RAM?

It renders a virtualized 5000-row list with React 18 and Vite, drives its own
scroll at three speeds, records frame deltas and posts the result back over a
Tauri command, which writes `%TEMP%\tauri-spike.json` and exits.

```sh
npm install
npx tauri build --debug --no-bundle
pwsh ../tools/tauri-spike.ps1
```

`tools/tauri-spike.ps1` also measures the process tree (app plus every
`msedgewebview2` child) for idle CPU and working set, because those are the
numbers that decide whether the port is worth it.

The spike workspace is deliberately standalone: it has its own `[workspace]`
table, so `cargo build --workspace` and the main `Cargo.lock` never see Tauri.
