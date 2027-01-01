//! Devisio, an overlay for Path of Exile 2.
// Without this a black window stays open beside it
#![cfg_attr(windows, windows_subsystem = "windows")]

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

/// Windows shows nothing of what a program without a window writes. The file holds the last start only.
#[cfg(windows)]
fn log_file() -> Option<std::fs::File> {
    std::fs::File::create(devisio_platform::runtime_folder()?.join("devisio.log")).ok()
}

/// Takes the messages of Qt into the log file, since nothing else shows them on Windows.
///
/// # Safety
/// `text` is a text that ends with a zero, and lives until this returns.
#[cfg(windows)]
#[no_mangle]
unsafe extern "C" fn devisio_log(level: i32, text: *const std::ffi::c_char) {
    // SAFETY: the caller keeps the promise above
    let text = unsafe { std::ffi::CStr::from_ptr(text) }.to_string_lossy();
    log::log!(target: "qt", [log::Level::Debug, log::Level::Info, log::Level::Warn][level.clamp(0, 2) as usize], "{text}");
}

/// The window of the game for the C++ part, or null.
#[cfg(windows)]
#[no_mangle]
extern "C" fn devisio_game_window() -> *mut std::ffi::c_void {
    devisio_platform::game_window()
}

fn main() {
    let command = std::env::args().nth(1);
    // Before anything else, since an update asks a new version this way whether it can start
    if command.as_deref() == Some("--version") {
        return println!("devisio {}", update::VERSION);
    }
    let log = |level, _is_overlay: bool| {
        let mut builder = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(level));
        // It would log all bytes it sends, and with them the keys of AI providers
        builder.filter_module("ureq_proto", log::LevelFilter::Info);
        #[cfg(windows)]
        if let Some(file) = _is_overlay.then(log_file).flatten() {
            builder.target(env_logger::Target::Pipe(Box::new(file)));
        }
        builder.init();
    };
    if command.as_deref() == Some("mcp") {
        log("warn", false);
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
    // Before the log, whose file belongs to the running program
    if !instance::become_the_only_one(command.as_deref().unwrap_or("settings")) {
        return;
    }
    log("info", true);
    // Where the first start finds the language of the user, as on Linux
    #[cfg(windows)]
    if let Some(language) = devisio_platform::language().filter(|_| std::env::var_os("LANG").is_none()) {
        std::env::set_var("LANG", language);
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
