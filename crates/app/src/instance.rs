//! Lets a second start control the program that already runs, for example from a shortcut of the desktop.

use std::io::{Read, Write};
use std::time::{Duration, Instant};
#[cfg(unix)]
use unix::{connect, listener, path};
#[cfg(windows)]
use windows::{connect, listener, path};

/// The answer to whoever knows the word.
const TAKEN: &[u8] = b"taken";
/// After this long a start that does not answer is stuck.
const SLOWEST_START: Duration = Duration::from_secs(15);
pub const COMMANDS: &[&str] = &["settings", "toggle", "companion", "preview", "widgets", "quit"];

#[cfg(unix)]
mod unix {
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::PathBuf;

    pub fn path() -> Option<PathBuf> {
        // Without a private folder of the user, other users could send commands
        Some(devisio_platform::runtime_folder()?.join("devisio.sock"))
    }

    pub fn connect() -> Option<UnixStream> {
        UnixStream::connect(path()?).ok()
    }

    pub fn listener() -> Option<std::io::Result<(UnixListener, String)>> {
        let path = path()?;
        // No one answered on it, so it is left over from a program that crashed
        let _ = std::fs::remove_file(&path);
        Some(UnixListener::bind(path).map(|listener| (listener, String::new())))
    }
}

/// Other programs can reach a port, so each command starts with a word from a file that only the user can read.
#[cfg(windows)]
mod windows {
    use std::hash::{BuildHasher, RandomState};
    use std::io::Write;
    use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
    use std::path::PathBuf;
    use std::time::Duration;

    pub fn path() -> Option<PathBuf> {
        Some(devisio_platform::runtime_folder()?.join("devisio.port"))
    }

    pub fn connect() -> Option<TcpStream> {
        let text = std::fs::read_to_string(path()?).ok()?;
        let (port, word) = text.split_once(' ')?;
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port.parse().ok()?));
        let mut stream = TcpStream::connect_timeout(&address, Duration::from_millis(300)).ok()?;
        stream.write_all(word.as_bytes()).ok()?;
        Some(stream)
    }

    pub fn listener() -> Option<std::io::Result<(TcpListener, String)>> {
        let path = path()?;
        let start = || {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
            // The keys of the hasher are random
            let word = format!("{:016x}{:016x}", RandomState::new().hash_one(1), RandomState::new().hash_one(2));
            std::fs::write(path, format!("{} {word}", listener.local_addr()?.port()))?;
            Ok((listener, word))
        };
        Some(start())
    }
}

pub fn is_running() -> bool {
    connect().is_some_and(answers)
}

/// Whether Devisio took the command. The port in the file can belong to another program after a crash.
#[cfg(windows)]
fn answers(mut stream: std::net::TcpStream) -> bool {
    let mut answer = [0; TAKEN.len()];
    stream.shutdown(std::net::Shutdown::Write).is_ok()
        && stream.set_read_timeout(Some(Duration::from_secs(2))).is_ok()
        && stream.read_exact(&mut answer).is_ok()
        && answer == *TAKEN
}

/// Only Devisio has this socket.
#[cfg(unix)]
fn answers(_: std::os::unix::net::UnixStream) -> bool {
    true
}

/// Gives the command to the running program. Returns false when there is none.
pub fn send(command: &str) -> bool {
    let Some(mut stream) = connect() else { return false };
    #[cfg(windows)]
    devisio_platform::let_others_to_front();
    stream.write_all(command.as_bytes()).is_ok() && answers(stream)
}

/// Makes this the only running Devisio, or gives the command to the one that runs or just starts. False when that one took
/// it. The command alone is not enough: until the interface is there, a start does not listen yet.
pub fn become_the_only_one(command: &str) -> bool {
    use std::sync::OnceLock;
    /// Stays open until the program ends, and with it the lock.
    static LOCK: OnceLock<std::fs::File> = OnceLock::new();
    let file = devisio_platform::runtime_folder().and_then(|folder| std::fs::File::create(folder.join("devisio.lock")).ok());
    let end = Instant::now() + SLOWEST_START;
    loop {
        if send(command) {
            return false;
        }
        match file.as_ref().map(std::fs::File::try_lock) {
            Some(Err(std::fs::TryLockError::WouldBlock)) if Instant::now() < end => std::thread::sleep(Duration::from_millis(100)),
            _ => break,
        }
    }
    if let Some(file) = file {
        let _ = LOCK.set(file);
    }
    true
}

/// Other starts can no longer reach this one, and wait for its end instead.
pub fn stop_listening() {
    if let Some(path) = path() {
        let _ = std::fs::remove_file(path);
    }
}

/// Calls `on_command` for each command that another start sends.
pub fn listen(on_command: impl Fn(String) + Send + 'static) {
    let (listener, word) = match listener() {
        Some(Ok(found)) => found,
        Some(Err(e)) => return log::warn!("no control: {e}"),
        None => return,
    };
    let serve = move || {
        for mut stream in listener.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
            let mut command = String::new();
            let read = (&mut stream).take(64).read_to_string(&mut command);
            let Some(command) = command.strip_prefix(&word).filter(|_| read.is_ok()) else { continue };
            let _ = stream.write_all(TAKEN);
            if COMMANDS.contains(&command) {
                on_command(command.to_owned());
            }
        }
    };
    if let Err(e) = std::thread::Builder::new().name("control".into()).spawn(serve) {
        log::warn!("no control: {e}");
    }
}
