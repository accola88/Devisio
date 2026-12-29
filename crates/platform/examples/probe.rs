//! Prints what the link to the game reports: `cargo run -p devisio-platform --example probe -- Ctrl+D`.

use devisio_platform::{start, Action};

fn main() {
    env_logger::init();
    let chord = std::env::args().nth(1).unwrap_or_else(|| "Ctrl+D".into()).parse().expect("a hotkey such as Ctrl+D");
    let _link = start(vec![(Action::PriceCheck, chord)], |event| println!("{event:?}"));
    loop {
        std::thread::park();
    }
}
