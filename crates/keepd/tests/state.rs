//! What a tab says about itself (`keep estado`): over the socket, and through
//! the terminal as a mark the daemon reads out of the tab's output.

use std::sync::Arc;
use std::time::{Duration, Instant};

use keep_proto::net::Stream;
use keep_proto::{ClientMsg, EXIT_UNKNOWN, STATE_DONE, STATE_NONE, STATE_WORKING, ServerMsg, TabInfo};
use keepd::Server;

mod common;

fn start_daemon(tag: &str) -> std::path::PathBuf {
    common::use_test_shell();
    let dir = std::env::temp_dir().join(format!("keep-state-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("keep.sock");
    let server = Arc::new(Server::bind(&path).expect("bind"));
    let run = Arc::clone(&server);
    std::thread::spawn(move || {
        let _ = run.run();
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline && Stream::connect(&path).is_err() {
        std::thread::sleep(Duration::from_millis(20));
    }
    std::mem::forget(server);
    path
}

fn ask(path: &std::path::Path, msg: ClientMsg) -> ServerMsg {
    let mut s = Stream::connect(path).expect("connect");
    msg.write(&mut s).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).ok();
    ServerMsg::read(&mut s).unwrap().expect("a reply")
}

fn tab(path: &std::path::Path, ws: &str, id: u32) -> TabInfo {
    match ask(path, ClientMsg::List4) {
        ServerMsg::Workspaces4(_, list) => list
            .into_iter()
            .find(|w| w.name == ws)
            .and_then(|w| w.tabs.into_iter().find(|t| t.id == id))
            .expect("the tab is listed"),
        other => panic!("expected the fourth list, got {other:?}"),
    }
}

fn new_tab(path: &std::path::Path, ws: &str) -> u32 {
    match ask(path, ClientMsg::NewTab { workspace: ws.into(), cwd: None, cols: 80, rows: 24, split_of: 0, split_dir: 0 }) {
        ServerMsg::TabCreated { tab } => tab,
        other => panic!("expected a tab, got {other:?}"),
    }
}

fn type_in(path: &std::path::Path, ws: &str, id: u32, bytes: &[u8]) {
    let mut s = Stream::connect(path).expect("connect");
    ClientMsg::Attach { workspace: ws.into(), tab: id, cols: 0, rows: 0 }.write(&mut s).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).ok();
    assert!(matches!(ServerMsg::read(&mut s).unwrap(), Some(ServerMsg::Attached { .. })));
    ClientMsg::write_input(&mut s, bytes).unwrap();
    std::thread::sleep(Duration::from_millis(200));
}

fn until(timeout: Duration, mut cond: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if cond() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

#[test]
fn a_state_said_over_the_socket_is_listed_cleaned_and_ends_at_the_prompt() {
    let path = start_daemon("socket");
    let id = new_tab(&path, "w");
    assert!(until(Duration::from_secs(20), || common::shows_prompt(&match ask(&path, ClientMsg::Preview {
        workspace: "w".into(),
        tab: id
    }) {
        ServerMsg::PreviewText(t) => t,
        _ => String::new(),
    })));
    let fresh = tab(&path, "w", id);
    assert_eq!((fresh.state, fresh.exit_code, fresh.exits), (STATE_NONE, EXIT_UNKNOWN, 0));

    let said = ClientMsg::SetState { workspace: "w".into(), tab: id, level: STATE_DONE, text: "pronto\x1b]52;c;QQ==\x07 ok".into() };
    assert_eq!(ask(&path, said), ServerMsg::Ok);
    let t = tab(&path, "w", id);
    assert_eq!((t.state, t.state_text.as_str()), (STATE_DONE, "pronto ]52;c;QQ== ok"));
    assert!(t.state_since > 0);

    // A tab that does not exist is refused, not created.
    let nobody = ClientMsg::SetState { workspace: "w".into(), tab: 999, level: STATE_DONE, text: "x".into() };
    assert!(matches!(ask(&path, nobody), ServerMsg::Error(_)));

    // Working with nothing running: gone once the prompt has been seen twice, two seconds apart.
    assert_eq!(ask(&path, ClientMsg::SetState { workspace: "w".into(), tab: id, level: STATE_WORKING, text: "deploy".into() }), ServerMsg::Ok);
    assert_eq!(tab(&path, "w", id).state, STATE_WORKING, "the first look only notes the prompt");
    std::thread::sleep(Duration::from_millis(2200));
    assert_eq!(tab(&path, "w", id).state, STATE_NONE, "a working state outlived its command");
    // Done stands.
    assert_eq!(ask(&path, ClientMsg::SetState { workspace: "w".into(), tab: id, level: STATE_DONE, text: "fim".into() }), ServerMsg::Ok);
    tab(&path, "w", id);
    std::thread::sleep(Duration::from_millis(2200));
    assert_eq!(tab(&path, "w", id).state, STATE_DONE);
    ask(&path, ClientMsg::Kill { workspace: "w".into() });
}

/// The marks pass through ConPTY only as far as its version lets them, so
/// this one is the unix PTY's (docs/paridade-windows.md).
#[cfg(unix)]
#[test]
fn a_program_says_its_state_and_its_exit_through_the_terminal() {
    let path = start_daemon("mark");
    let id = new_tab(&path, "m");
    // `deploy`, base64: ZGVwbG95. Working while the command after it runs, gone once the prompt is back.
    // The command ends with the code it announced: a zsh tab announces it again at its prompt (`zsh.rs`), the
    // only other mark to be read.
    type_in(&path, "m", id, &common::line(r"printf '\033]7501;state=working:msg=ZGVwbG95\033\\'; sleep 3; printf '\033]133;D;7\007'; (exit 7)"));
    let announced = if std::env::var("SHELL").is_ok_and(|s| s.ends_with("/zsh")) { 2 } else { 1 };
    assert!(
        until(Duration::from_secs(10), || {
            let t = tab(&path, "m", id);
            t.state == STATE_WORKING && t.state_text == "deploy"
        }),
        "the mark was never read"
    );
    std::thread::sleep(Duration::from_millis(2200));
    assert_eq!(tab(&path, "m", id).state, STATE_WORKING, "it ended while its command still ran");
    assert!(
        until(Duration::from_secs(10), || {
            let t = tab(&path, "m", id);
            (t.exit_code, t.exits) == (7, announced)
        }),
        "the exit code was never read"
    );
    assert!(until(Duration::from_secs(10), || tab(&path, "m", id).state == STATE_NONE), "it outlived its command");
    // Too long, and a state nobody knows: nothing.
    type_in(&path, "m", id, &common::line(&format!(r"printf '\033]7501;state=done:msg={}\007\033]7501;state=talvez\007'", "QUFB".repeat(1100))));
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(tab(&path, "m", id).state, STATE_NONE);
    ask(&path, ClientMsg::Kill { workspace: "m".into() });
}
