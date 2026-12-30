//! Runs another program that must not hold Devisio up.

use std::io::{self, Read, Write};
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// Gives the program `input` and returns what it wrote. It is ended when it takes longer than `patience`.
pub fn run(command: &mut Command, input: Vec<u8>, patience: Duration) -> io::Result<Output> {
    let until = Instant::now() + patience;
    // Else a black window opens over the game
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(command, 0x0800_0000);
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let mut stdin = child.stdin.take().expect("it was asked for");
    // Fails when the program ends early, which its exit code tells
    thread::spawn(move || stdin.write_all(&input));
    let (stdout, stderr) = (all_of(child.stdout.take()), all_of(child.stderr.take()));
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() > until {
            child.kill()?;
            child.wait()?;
            return Err(io::Error::new(io::ErrorKind::TimedOut, format!("no answer within {patience:?}")));
        }
        thread::sleep(Duration::from_millis(5));
    };
    let read = |part: thread::JoinHandle<Vec<u8>>| part.join().unwrap_or_default();
    Ok(Output { status, stdout: read(stdout), stderr: read(stderr) })
}

/// Reads at the same time, because a program with a full output waits.
fn all_of(output: Option<impl Read + Send + 'static>) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut all = Vec::new();
        let _ = output.map(|mut o| o.read_to_end(&mut all));
        all
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn passes_everything_through() {
        let input = vec![b'x'; 300_000];
        let out = run(&mut Command::new("cat"), input.clone(), Duration::from_secs(10)).unwrap();
        assert!(out.status.success() && out.stdout == input);
    }

    #[test]
    fn ends_a_program_that_hangs() {
        let start = Instant::now();
        let error = run(Command::new("sleep").arg("20"), vec![0; 300_000], Duration::from_millis(200)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(start.elapsed() < Duration::from_secs(5));
    }
}
