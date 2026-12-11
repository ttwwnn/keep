//! The connection to the daemon: a unix socket where there is one, a named
//! pipe on Windows.
//!
//! The frames are the same either way, so the daemon, the terminal client and
//! the Windows app share one connection type and one way of finding the
//! daemon. On unix this is the standard library's socket and nothing else —
//! the code that was written against `UnixStream` keeps running on exactly
//! that.

#[cfg(unix)]
pub use std::os::unix::net::{UnixListener as Listener, UnixStream as Stream};

#[cfg(windows)]
pub use crate::pipe::{Listener, Stream};

/// Whether a daemon answers at `path`.
pub fn is_listening(path: &std::path::Path) -> bool {
    connect(path).is_ok()
}

/// Connect to the daemon at `path`, and only to one that belongs to this user: whoever answers on a socket in a
/// shared folder (`/tmp/keep-<user>.sock` when no `TMPDIR` is set) gets every key typed and every screen asked
/// for, so a socket made by another user is refused. (On Windows the pipe client already checks the server's SID.)
pub fn connect(path: &std::path::Path) -> std::io::Result<Stream> {
    let stream = Stream::connect(path)?;
    #[cfg(unix)]
    {
        let (uid, euid) = (peer_uid(&stream)?, unsafe { libc::geteuid() });
        if uid != euid && euid != 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("o socket {} é de outro usuário (uid {uid}), não do seu", path.display()),
            ));
        }
    }
    Ok(stream)
}

/// Whether the process at the other end of a connection the daemon accepted is its own user's — or root's, who
/// reaches everything the daemon holds by other ways anyway. The socket is already closed to everyone else (0600, in
/// a folder of the user's); this holds when that is not so — a socket made under a wider umask, a mode changed by
/// hand — and it is what makes a login by ssh reach only the daemon of the user it logged in as (docs/remoto.md).
#[cfg(unix)]
pub fn peer_is_owner(stream: &Stream) -> bool {
    peer_uid(stream).is_ok_and(|uid| accepts(uid, unsafe { libc::geteuid() }))
}

#[cfg(unix)]
fn accepts(peer: libc::uid_t, owner: libc::uid_t) -> bool {
    peer == owner || peer == 0
}

/// The uid of the process at the other end of a unix socket.
#[cfg(all(unix, not(any(target_os = "linux", target_os = "android"))))]
fn peer_uid(stream: &Stream) -> std::io::Result<libc::uid_t> {
    use std::os::fd::AsRawFd;
    let (mut uid, mut gid) = (0 as libc::uid_t, 0 as libc::gid_t);
    // SAFETY: both out-pointers are valid for the call, and the fd is the stream's own.
    if unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(uid)
}

// Android's libc is Linux's here, and has no getpeereid: the Android app builds this crate for its protocol.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn peer_uid(stream: &Stream) -> std::io::Result<libc::uid_t> {
    use std::os::fd::AsRawFd;
    let mut cred: libc::ucred = unsafe { std::mem::zeroed() };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: `cred` and `len` are valid for the call, and the fd is the stream's own.
    let r = unsafe {
        libc::getsockopt(stream.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, (&mut cred as *mut libc::ucred).cast(), &mut len)
    };
    if r != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(cred.uid)
}

/// The pid of the process at the other end of a unix socket, read as it connects: keepd writes down who asked for
/// each close (`Registry::note`), so that a workspace that vanished can be traced to the app, a `keep` in a tab or
/// one over ssh.
#[cfg(target_vendor = "apple")]
pub fn peer_pid(stream: &Stream) -> Option<u32> {
    use std::os::fd::AsRawFd;
    let mut pid: libc::pid_t = 0;
    let mut len = std::mem::size_of::<libc::pid_t>() as libc::socklen_t;
    // SAFETY: `pid` and `len` are valid for the call, and the fd is the stream's own.
    let r = unsafe {
        libc::getsockopt(stream.as_raw_fd(), libc::SOL_LOCAL, libc::LOCAL_PEERPID, (&mut pid as *mut libc::pid_t).cast(), &mut len)
    };
    (r == 0 && pid > 0).then_some(pid as u32)
}

#[cfg(any(target_os = "linux", target_os = "android"))]
pub fn peer_pid(stream: &Stream) -> Option<u32> {
    use std::os::fd::AsRawFd;
    let mut cred: libc::ucred = unsafe { std::mem::zeroed() };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: `cred` and `len` are valid for the call, and the fd is the stream's own.
    let r = unsafe {
        libc::getsockopt(stream.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, (&mut cred as *mut libc::ucred).cast(), &mut len)
    };
    (r == 0 && cred.pid > 0).then_some(cred.pid as u32)
}

// shortcut: on Windows the pipe's client is not asked (GetNamedPipeClientProcessId would): the log says «?».
#[cfg(not(any(target_vendor = "apple", target_os = "linux", target_os = "android")))]
pub fn peer_pid(_stream: &Stream) -> Option<u32> {
    None
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn connects_to_a_socket_of_the_same_user() {
        let dir = std::env::temp_dir().join(format!("keep-net-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("k.sock");
        let _ = std::fs::remove_file(&path);
        let _listener = Listener::bind(&path).unwrap();
        let s = connect(&path).expect("a socket of this user is accepted");
        assert_eq!(peer_uid(&s).unwrap(), unsafe { libc::geteuid() });
        assert!(is_listening(&path));
        assert!(connect(&dir.join("none.sock")).is_err());
        let (accepted, _) = _listener.accept().unwrap();
        assert!(peer_is_owner(&accepted), "the daemon takes a client of its own user");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_daemon_takes_only_its_own_user_and_root() {
        assert!(accepts(501, 501));
        assert!(accepts(0, 501), "root reaches the daemon by other ways anyway");
        assert!(!accepts(502, 501));
        assert!(!accepts(501, 0), "root's daemon is root's alone");
    }
}
