//! What is different when Devisio runs as a Flatpak.
//!
//! Its sandbox hides the folder with the sockets of the X servers, and shows only the server of the desktop. The one of
//! gamescope can still be reached by its abstract name, since the sandbox shares the network with the system.

use std::os::fd::AsRawFd;
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixStream};
use std::path::PathBuf;

/// The name of the Flatpak, or None outside of one.
pub fn id() -> Option<String> {
    std::env::var("FLATPAK_ID").ok().filter(|id| !id.is_empty())
}

/// Where all processes of Devisio meet. In a Flatpak each start has a runtime folder of its own, except for this part.
pub fn runtime_folder() -> Option<PathBuf> {
    let folder = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    Some(id().map_or(folder.clone(), |id| folder.join("app").join(id)))
}

/// The numbers of the X servers that wait for programs at an abstract name.
pub fn displays() -> Vec<u32> {
    let sockets = std::fs::read_to_string("/proc/net/unix").unwrap_or_default();
    listed(&sockets).filter(|number| is_trusted(*number)).collect()
}

fn listed(sockets: &str) -> impl Iterator<Item = u32> + '_ {
    sockets.lines().filter_map(|line| {
        let mut fields = line.split_whitespace();
        // The connections of programs have the same name, but do not wait for others
        let is_waiting = fields.nth(3)? == "00010000";
        fields.nth(3)?.strip_prefix("@/tmp/.X11-unix/X")?.parse().ok().filter(|_| is_waiting)
    })
}

/// Everyone can take such a name, and a false server could pretend to be the game.
fn is_trusted(number: u32) -> bool {
    let address = SocketAddr::from_abstract_name(format!("/tmp/.X11-unix/X{number}"));
    let owner = address.and_then(|address| owner(&UnixStream::connect_addr(&address)?));
    owner.is_ok_and(|owner| owner == rustix::process::getuid().as_raw())
}

/// The user that runs the other end. Not with rustix, whose type for it cannot hold the process number 0, and that is what
/// a program outside of the sandbox has.
fn owner(stream: &UnixStream) -> std::io::Result<u32> {
    let mut peer = libc::ucred { pid: 0, uid: u32::MAX, gid: u32::MAX };
    let mut size = size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: `peer` and `size` live until the call returns, and `size` is that of `peer`
    let result = unsafe {
        libc::getsockopt(stream.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, (&raw mut peer).cast(), &raw mut size)
    };
    if result == 0 { Ok(peer.uid) } else { Err(std::io::Error::last_os_error()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_waiting_servers() {
        let sockets = "Num       RefCount Protocol Flags    Type St Inode Path\n\
            00000000: 00000003 00000000 00000000 0001 03 67275 @/tmp/.X11-unix/X0\n\
            00000000: 00000002 00000000 00010000 0001 01 45450 /tmp/.X11-unix/X0\n\
            00000000: 00000002 00000000 00010000 0001 01 45453 @/tmp/.X11-unix/X2\n\
            00000000: 00000002 00000000 00010000 0001 01 45454 @/tmp/.X11-unix/X1_\n\
            00000000: 00000003 00000000 00000000 0001 03 45455\n";
        assert_eq!(listed(sockets).collect::<Vec<_>>(), [2]);
    }

    #[test]
    fn knows_who_runs_the_other_end() {
        let (one, _other) = UnixStream::pair().unwrap();
        assert_eq!(owner(&one).unwrap(), rustix::process::getuid().as_raw());
    }
}
