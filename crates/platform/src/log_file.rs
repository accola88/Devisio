//! Follows the log that the game writes.

use std::fs::File;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::Duration;

const LOOK_EVERY: Duration = Duration::from_secs(1);
/// Enough of the past to know the character and the current area.
const PAST: u64 = 4 << 20;

/// Ends the following when it is dropped.
pub struct Follower {
    _end: Sender<()>,
}

/// Calls `on_lines` with the last lines of the log, and then with each group of new ones. The second argument tells
/// whether they are new.
pub fn follow(log: PathBuf, on_lines: impl Fn(Vec<String>, bool) + Send + 'static) -> Follower {
    let (end, ended) = channel::<()>();
    let work = move || {
        let mut place = None;
        loop {
            match read(&log, &mut place) {
                Ok((lines, is_new)) if !lines.is_empty() => on_lines(lines, is_new),
                Ok(_) => {}
                Err(e) => log::debug!("{}: {e}", log.display()),
            }
            if ended.recv_timeout(LOOK_EVERY) == Err(RecvTimeoutError::Disconnected) {
                return;
            }
        }
    };
    std::thread::Builder::new().name("log".into()).spawn(work).expect("the system can start a thread");
    Follower { _end: end }
}

fn read(path: &PathBuf, place: &mut Option<u64>) -> std::io::Result<(Vec<String>, bool)> {
    let size = path.metadata()?.len();
    let is_new = place.is_some();
    // A smaller file is a new one
    let start = place.filter(|p| *p <= size).unwrap_or(if is_new { 0 } else { size.saturating_sub(PAST) });
    if is_new && start == size {
        return Ok((Vec::new(), true));
    }
    let mut file = BufReader::new(File::open(path)?);
    file.seek(SeekFrom::Start(start))?;
    let (mut lines, mut at, mut bytes) = (Vec::new(), start, Vec::new());
    while file.read_until(b'\n', &mut bytes)? > 0 {
        // The game is still writing this one
        if bytes.last() != Some(&b'\n') {
            break;
        }
        at += bytes.len() as u64;
        lines.push(String::from_utf8_lossy(&bytes).trim_end().to_owned());
        bytes.clear();
    }
    *place = Some(at);
    Ok((lines, is_new))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn reads_only_whole_new_lines() {
        let path = std::env::temp_dir().join(format!("devisio-log-{}", std::process::id()));
        std::fs::write(&path, "one\ntwo\nthr").unwrap();
        let mut place = None;
        assert_eq!(read(&path, &mut place).unwrap(), (vec!["one".into(), "two".into()], false));
        assert_eq!(read(&path, &mut place).unwrap(), (vec![], true));
        std::fs::OpenOptions::new().append(true).open(&path).unwrap().write_all(b"ee\r\n").unwrap();
        assert_eq!(read(&path, &mut place).unwrap(), (vec!["three".into()], true));
        std::fs::write(&path, "new\n").unwrap();
        assert_eq!(read(&path, &mut place).unwrap(), (vec!["new".into()], true));
        std::fs::remove_file(path).unwrap();
    }
}
