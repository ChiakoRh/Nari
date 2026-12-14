// SPDX-License-Identifier: GPL-3.0-or-later

//! The one-shot command-line actions. They run before the window exists and
//! hand back an exit code, so a script can tell a success from a failure.

use std::path::Path;

use nari_core::{scan, Database, DEFAULT_MUSIC_EXTENSIONS};

/// Runs the command named in `args`, or returns `None` when there is none and
/// the window should open. A failure is a message and exit code 1, never a
/// panic.
pub fn run(args: &[String]) -> Option<i32> {
    match args.get(1).map(String::as_str) {
        Some("--register") => Some(match nari_core::associate::register() {
            Ok(()) => {
                println!("registered");
                0
            }
            Err(error) => {
                eprintln!("could not register the file types: {error}");
                1
            }
        }),
        Some("--scan") => Some(match args.get(2) {
            Some(folder) => {
                let run = Database::open().and_then(|db| {
                    scan::scan_folder(&db, Path::new(folder), DEFAULT_MUSIC_EXTENSIONS)
                });
                match run {
                    Ok(summary) => {
                        println!("{summary:?}");
                        0
                    }
                    Err(error) => {
                        eprintln!("scan failed: {error}");
                        1
                    }
                }
            }
            // Without a folder the old code fell through to opening the
            // window, so a script saw a GUI instead of an error.
            None => {
                eprintln!("usage: nari --scan <folder>");
                2
            }
        }),
        _ => None,
    }
}
