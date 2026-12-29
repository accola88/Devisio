//! Devisio, an overlay for Path of Exile 2.

mod ai;
mod bridge;
mod engine;
mod icons;
mod instance;
mod journal;
mod mcp;
mod ocr;
mod plugins;
mod quotes;
mod run;
mod stash;
mod texts;
mod update;
mod wealth;

const USAGE: &str = "Usage: devisio [settings|companion|toggle|preview|quit]
       devisio run -- %command%
       devisio mcp
       devisio --version

Starts Devisio in the background. If it already runs, the command goes to the running program.
`devisio run` is for the launch options of the game in Steam. Devisio then starts and ends with the game.
`devisio mcp` is for AI programs: it speaks the Model Context Protocol over its input and output.";

fn main() {
    let command = std::env::args().nth(1);
    // Before anything else, since an update asks a new version this way whether it can start
    if command.as_deref() == Some("--version") {
        return println!("devisio {}", update::VERSION);
    }
    let log = |level| {
        let mut builder = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(level));
        // It would log all bytes it sends, and with them the keys of AI providers
        builder.filter_module("ureq_proto", log::LevelFilter::Info).init();
    };
    if command.as_deref() == Some("mcp") {
        log("warn");
        std::process::exit(mcp::run());
    }
    if command.as_deref() == Some("run") {
        std::process::exit(run::run(&std::env::args().skip(2).collect::<Vec<_>>()));
    }
    if let Some(unknown) = command.as_deref().filter(|c| !instance::COMMANDS.contains(c)) {
        let is_help = ["-h", "--help"].contains(&unknown);
        println!("{USAGE}");
        std::process::exit(if is_help { 0 } else { 2 });
    }
    log("info");
    if instance::send(command.as_deref().unwrap_or("settings")) {
        return;
    }
    if command.as_deref() == Some("quit") {
        return;
    }

    let overlay = devisio_platform::overlay();
    log::info!("overlay: {overlay:?}");
    // Has to be known before Qt starts, and must win over what the user set for all programs
    #[cfg(target_os = "linux")]
    std::env::set_var("QT_QPA_PLATFORM", if overlay == devisio_platform::Overlay::X11 { "xcb" } else { "wayland" });
    std::env::set_var("DEVISIO_OVERLAY", if overlay == devisio_platform::Overlay::Layer { "layer" } else if overlay == devisio_platform::Overlay::X11 { "x11" } else { "window" });
    let code = bridge::qobject::run_interface();
    plugins::end_all();
    update::restart();
    std::process::exit(code);
}
