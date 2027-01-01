//! Plays songs from the site without a window and says what happens. `listen <volume> <address> [next address]`
#![allow(dead_code)]
#[path = "../cache.rs"]
mod cache;
#[path = "../site.rs"]
mod site;
#[path = "../master/mod.rs"]
mod master;
#[path = "../sound.rs"]
mod sound;
use std::{sync::Arc, thread::sleep, time::{Duration, Instant}};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = std::env::temp_dir().join("tracker-player-listen");
    let cache = Arc::new(cache::Cache::new(dir, |_| {}));
    let start = Instant::now();
    let sound = sound::Sound::new(cache.clone(), move |e| println!("{:>6} ms {e:?}", start.elapsed().as_millis()));
    sound.set_volume(args[1].parse().unwrap());
    sound.play(&args[2], 0.0);
    while sound.position() < 0.05 { sleep(Duration::from_millis(1)); if start.elapsed().as_secs() > 60 { return println!("no sound within a minute"); } }
    println!("{:>6} ms first sound", start.elapsed().as_millis());
    let say = |what: &str, wait: u64| { sleep(Duration::from_millis(wait)); println!("{:>6} ms {what}: at {:.2} of {:.2}{}", start.elapsed().as_millis(), sound.position(), sound.length(), if sound.waiting() { ", waiting" } else { "" }); };
    say("playing", 1500);
    sound.pause(); say("paused", 300); say("paused", 500);
    sound.resume(); say("resumed", 1000);
    while sound.length() == 0.0 { sleep(Duration::from_millis(10)); }
    if let Some(next) = args.get(3) { sound.follow(Some(next)); }
    sound.seek(sound.length() - 4.0); say("sought to 4 s before the end", 1000);
    say("later", 5000);
}
