// SPDX-License-Identifier: GPL-3.0-or-later

use lofty::config::{ParseOptions, ParsingMode};
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::probe::Probe;

fn main() {
    for path in std::env::args().skip(1) {
        for (label, options) in [
            ("best", ParseOptions::new()),
            (
                "relaxed",
                ParseOptions::new().parsing_mode(ParsingMode::Relaxed),
            ),
            (
                "relaxed+implicit",
                ParseOptions::new()
                    .parsing_mode(ParsingMode::Relaxed)
                    .implicit_conversions(true),
            ),
        ] {
            let result = match Probe::open(&path) {
                Ok(probe) => match probe.guess_file_type() {
                    Ok(probe) => probe.options(options).read().map_err(|e| e.to_string()),
                    Err(error) => Err(error.to_string()),
                },
                Err(error) => Err(error.to_string()),
            };
            match result {
                Ok(file) => println!(
                    "{label:16} ok dur={:?} pictures={}",
                    file.properties().duration(),
                    file.primary_tag()
                        .map(|tag| tag.pictures().len())
                        .unwrap_or(0)
                ),
                Err(error) => println!("{label:16} ERR {error}"),
            }
        }
        println!("-- {path}");
    }
}
