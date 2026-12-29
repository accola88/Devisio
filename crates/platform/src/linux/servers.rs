//! Which X servers answer.
//!
//! GNOME opens a second socket for its own services and never answers there. A program that connects to it waits forever.

use rustix::event::{poll, PollFd, PollFlags};
use rustix::io::Errno;
use rustix::net::{connect, socket_with, AddressFamily, SocketAddrUnix, SocketFlags, SocketType};
use std::collections::HashMap;
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::time::Duration;

/// A server that is busy starting needs longer, and is then heard in a later round.
const PATIENCE: Duration = Duration::from_millis(500);

/// The start of every X connection: least significant byte first, version 11, without a key. A server answers this even
/// when it wants a key.
const HELLO: [u8; 12] = [b'l', 0, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0];

/// Keeps one open question for each server that did not answer, instead of asking again and filling its queue.
#[derive(Default)]
pub struct Servers {
    silent: HashMap<u32, UnixStream>,
}

impl Servers {
    /// Whether the server with this number talks to programs.
    pub fn answers(&mut self, number: u32) -> bool {
        let (asked, patience) = match self.silent.remove(&number) {
            Some(asked) => (asked, Duration::ZERO),
            None => match ask(number) {
                Some(asked) => (asked, PATIENCE),
                None => return false,
            },
        };
        // The end of the connection counts too: then the server is new or gone, and connecting tells which
        let has_answered = has_news(&asked, patience);
        if !has_answered {
            self.silent.insert(number, asked);
        }
        has_answered
    }
}

fn ask(number: u32) -> Option<UnixStream> {
    let mut stream = reach(number)?;
    stream.write_all(&HELLO).ok()?;
    Some(stream)
}

fn has_news(stream: &UnixStream, patience: Duration) -> bool {
    let patience = patience.try_into().expect("less than a second fits");
    poll(&mut [PollFd::new(stream, PollFlags::IN)], Some(&patience)).is_ok_and(|ready| ready > 0)
}

/// Connects to a server like `x11rb` does, by the abstract name first, but never waits when its queue is full.
pub fn reach(number: u32) -> Option<UnixStream> {
    let path = format!("/tmp/.X11-unix/X{number}");
    match reach_at(&SocketAddrUnix::new_abstract_name(path.as_bytes()).ok()?) {
        Err(Errno::CONNREFUSED) => reach_at(&SocketAddrUnix::new(path).ok()?).ok(),
        reached => reached.ok(),
    }
}

fn reach_at(address: &SocketAddrUnix) -> Result<UnixStream, Errno> {
    let socket = socket_with(AddressFamily::UNIX, SocketType::STREAM, SocketFlags::CLOEXEC | SocketFlags::NONBLOCK, None)?;
    connect(&socket, address)?;
    Ok(socket.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::os::linux::net::SocketAddrExt;
    use std::os::unix::net::{SocketAddr, UnixListener};

    /// Far above the numbers of real servers, and another one for each test and process.
    fn listener(test: u32) -> (u32, UnixListener) {
        let number = 1_000_000 + test * 10_000_000 + std::process::id();
        let address = SocketAddr::from_abstract_name(format!("/tmp/.X11-unix/X{number}")).unwrap();
        (number, UnixListener::bind_addr(&address).unwrap())
    }

    #[test]
    fn passes_over_a_silent_server_until_it_answers() {
        let (number, listener) = listener(1);
        let mut servers = Servers::default();
        assert!(!servers.answers(number));
        assert!(!servers.answers(number));

        let (mut program, _) = listener.accept().unwrap();
        let mut hello = [0; 12];
        program.read_exact(&mut hello).unwrap();
        assert_eq!(hello, HELLO);
        program.write_all(&[0]).unwrap();
        assert!(servers.answers(number));
        listener.set_nonblocking(true).unwrap();
        assert!(listener.accept().is_err(), "asked more than once");
    }

    #[test]
    fn asks_again_after_a_silent_server_is_gone() {
        let (number, listener) = listener(2);
        let mut servers = Servers::default();
        assert!(!servers.answers(number));
        drop(listener);
        assert!(servers.answers(number));
        assert!(!servers.answers(number));
    }
}
