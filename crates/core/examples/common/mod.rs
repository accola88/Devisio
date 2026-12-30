//! What the examples about prices share. None of them uses all of it.
#![allow(dead_code)]

use devisio_core::{exchange::Exchange, trade::*};
use serde_json::Value;
use std::io::Write;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const HOUR: u64 = 3600;
/// Longer than a block of the site, which it can wait out.
const BLOCK: u64 = 700;

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

pub fn game_runs() -> bool {
    std::process::Command::new("pgrep").args(["-f", "PathOfExileSteam"]).output().is_ok_and(|o| o.status.success())
}

/// Waits as long as the site asks for, and while the user plays. Ends the program at a long block.
pub fn patient<T>(mut ask: impl FnMut() -> Result<T, TradeError>) -> Option<T> {
    loop {
        while game_runs() {
            std::thread::sleep(Duration::from_secs(30));
        }
        match ask() {
            Ok(answer) => return Some(answer),
            Err(TradeError::Limited(seconds)) if seconds > BLOCK => {
                eprintln!("blocked for {seconds} s, so it ends here");
                std::process::exit(1);
            }
            Err(TradeError::Limited(seconds)) => std::thread::sleep(Duration::from_secs(seconds + 1)),
            Err(e) => {
                eprintln!("  {e}");
                return None;
            }
        }
    }
}

pub fn write(file: &str, line: &Value) {
    let mut out = std::fs::OpenOptions::new().create(true).append(true).open(file).expect("a file");
    writeln!(out, "{line}").expect("a writable file");
}

/// The lines of a file, without one that was cut off when the computer went down.
pub fn lines(file: &str) -> Vec<Value> {
    std::fs::read_to_string(file).expect("a file").lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

pub fn exchange() -> Exchange {
    let path = std::env::var("EXCHANGE").expect("EXCHANGE is the file with the cached exchange");
    serde_json::from_str(&std::fs::read_to_string(path).expect("a readable file")).expect("the cache of the exchange")
}
