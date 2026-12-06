//! The daemon as a client starts it: its own binary, on an address in folders that are not there yet.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The mode of a folder, in octal, or "-" when there is none.
fn mode(folder: &Path) -> String {
    std::fs::metadata(folder).map(|m| format!("{:o}", m.permissions().mode() & 0o777)).unwrap_or_else(|_| "-".into())
}

/// `KEEP_SOCKET` two folders below one that does not exist: the daemon makes them, its owner's alone, and listens.
/// Made under the closed umask of the bind, they came out 0600, a folder no one can go into, not even its owner: the
/// second could not be made in the first, the bind failed and the daemon did not start.
#[test]
fn the_daemon_makes_the_folders_of_its_socket_and_listens() {
    // In /tmp, as the client's tests: a socket's path has to fit in about a hundred bytes.
    let base = PathBuf::from(format!("/tmp/keepd-socket-test-{}", std::process::id()));
    let (outer, inner) = (base.join("a"), base.join("a").join("b"));
    let socket = inner.join("keep.sock");
    std::fs::create_dir_all(&base).unwrap();
    let mut daemon = std::process::Command::new(env!("CARGO_BIN_EXE_keepd"))
        .env("KEEP_SOCKET", &socket)
        .env("SHELL", "/bin/sh")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut listening = false;
    while Instant::now() < deadline {
        listening = keep_proto::net::Stream::connect(&socket).is_ok();
        if listening || matches!(daemon.try_wait(), Ok(Some(_))) {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = daemon.kill();
    let _ = daemon.wait();
    let modes = [mode(&outer), mode(&inner)];
    // Opened up before it is taken away: a folder 0600 cannot be emptied.
    for folder in [&outer, &inner] {
        let _ = std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700));
    }
    let _ = std::fs::remove_dir_all(&base);
    assert!(listening, "the daemon did not listen on {} (folders {modes:?})", socket.display());
    assert_eq!(modes, ["700", "700"]);
}
