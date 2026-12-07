// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::Path;
use std::thread;
use std::time::Duration;

use nari_core::player::Player;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let file = std::env::args()
        .nth(1)
        .expect("usage: player <audio file>");
    let mut player = Player::new()?;
    player.play(Path::new(&file))?;
    println!("playing   {}", file);

    for tick in 0..10 {
        thread::sleep(Duration::from_millis(200));
        let _ = player.poll();
        if tick % 2 == 0 {
            println!("tick {tick}  {:?}", player.status());
        }
    }

    player.pause()?;
    println!("paused    {:?}", player.status());
    thread::sleep(Duration::from_millis(300));

    player.resume()?;
    player.seek(10.0)?;
    for _ in 0..5 {
        thread::sleep(Duration::from_millis(100));
        let _ = player.poll();
    }
    println!("seeked    {:?}", player.status());

    player.set_volume(42.0)?;
    println!("volume    {}", player.volume());

    for event in player.poll() {
        println!("event     {event:?}");
    }

    player.stop()?;
    println!("stopped   {:?}", player.status());
    Ok(())
}
