// SPDX-License-Identifier: GPL-3.0-or-later

//! WebView performance probe: a virtualized 5000-row list plus a frame-time
//! report, so the Tauri decision is based on numbers from this machine.

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![spike_mode, report])
        .setup(|app| {
            if let Ok(ms) = std::env::var("SPIKE_IDLE_MS") {
                if let Ok(ms) = ms.parse::<u64>() {
                    let handle = app.handle().clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_millis(ms));
                        handle.exit(0);
                    });
                }
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("tauri runtime");
}

#[tauri::command]
fn spike_mode() -> String {
    std::env::var("SPIKE_MODE").unwrap_or_default()
}

#[tauri::command]
fn report(payload: String, app: tauri::AppHandle) {
    let path = std::env::temp_dir().join("tauri-spike.json");
    let _ = std::fs::write(&path, payload);
    app.exit(0);
}
