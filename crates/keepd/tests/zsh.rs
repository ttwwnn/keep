//! The zsh of a tab says how each of its commands ended (OSC 133;D), and the
//! person's own files are read as they would have been without the Keep
//! (`zsh.rs`). A real zsh, on a home of the test's own: its `.zshenv` and
//! `.zshrc`, and then a `ZDOTDIR` of its own.
//!
//! One test, as the daemon reads `SHELL`, `HOME` and `ZDOTDIR` from its own
//! environment for every tab it opens.

#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use keep_proto::net::Stream;
use keep_proto::{ClientMsg, EXIT_UNKNOWN, ServerMsg, TabInfo};
use keepd::Server;

mod common;

fn ask(path: &Path, msg: ClientMsg) -> ServerMsg {
    let mut s = Stream::connect(path).expect("connect");
    msg.write(&mut s).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).ok();
    ServerMsg::read(&mut s).unwrap().expect("a reply")
}

fn tab(path: &Path, ws: &str, id: u32) -> TabInfo {
    match ask(path, ClientMsg::List4) {
        ServerMsg::Workspaces4(_, list) => list
            .into_iter()
            .find(|w| w.name == ws)
            .and_then(|w| w.tabs.into_iter().find(|t| t.id == id))
            .expect("the tab is listed"),
        other => panic!("expected the fourth list, got {other:?}"),
    }
}

fn screen(path: &Path, ws: &str, id: u32) -> String {
    match ask(path, ClientMsg::Preview { workspace: ws.into(), tab: id }) {
        ServerMsg::PreviewText(t) => t,
        _ => String::new(),
    }
}

fn new_tab(path: &Path, ws: &str) -> u32 {
    match ask(path, ClientMsg::NewTab { workspace: ws.into(), cwd: None, cols: 100, rows: 30, split_of: 0, split_dir: 0 }) {
        ServerMsg::TabCreated { tab } => tab,
        other => panic!("expected a tab, got {other:?}"),
    }
}

fn type_in(path: &Path, ws: &str, id: u32, bytes: &[u8]) {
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

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn zsh() -> Option<PathBuf> {
    ["/bin/zsh", "/usr/bin/zsh"].into_iter().map(PathBuf::from).find(|p| p.is_file())
}

/// What the tab's shell has in the variables the test's files set, computed by the shell: never in the echo of
/// the command typed.
const ASK_FILES: &str = r#"echo "[${ZDOTDIR-sem}|${KEEP_ZDOTDIR-sem}|$KEEP_TESTE_ENV|$KEEP_TESTE_RC]""#;

#[test]
fn a_zsh_tab_says_how_its_commands_ended_and_reads_the_persons_own_files() {
    let Some(zsh) = zsh() else {
        eprintln!("sem zsh: pulado");
        return;
    };
    let root = std::env::temp_dir().join(format!("keep-zsh-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let home = root.join("home");
    write(&home.join(".zshenv"), "export KEEP_TESTE_ENV=env-lido\n");
    write(&home.join(".zshrc"), "PS1='%? z$ '\nexport KEEP_TESTE_RC=rc-lido\n");
    let theirs = root.join("zdot");
    write(&theirs.join(".zshenv"), "export KEEP_TESTE_ENV=zdot-env\n");
    write(&theirs.join(".zshrc"), "PS1='%? y$ '\nexport KEEP_TESTE_RC=zdot-rc\n");
    // Edition 2021: still a safe call, and this is the binary's one test.
    std::env::set_var("SHELL", &zsh);
    std::env::set_var("HOME", &home);
    std::env::remove_var("ZDOTDIR");
    std::env::remove_var("KEEP_ZDOTDIR");

    let path = root.join("k.sock");
    let server = Arc::new(Server::bind(&path).expect("bind"));
    let run = Arc::clone(&server);
    std::thread::spawn(move || {
        let _ = run.run();
    });
    assert!(until(Duration::from_secs(5), || Stream::connect(&path).is_ok()));

    let id = new_tab(&path, "z");
    assert!(until(Duration::from_secs(20), || screen(&path, "z", id).contains("0 z$")), "the prompt of their .zshrc never came: {}", screen(&path, "z", id));
    assert!(root.join("k.zsh").join(".zshenv").is_file(), "the integration is kept beside the socket");
    let fresh = tab(&path, "z", id);
    assert_eq!((fresh.exit_code, fresh.exits), (EXIT_UNKNOWN, 0), "a shell that ran nothing says nothing");

    // Their files, read as zsh would have read them, and nothing of the Keep's left in the shell.
    type_in(&path, "z", id, &common::line(ASK_FILES));
    assert!(until(Duration::from_secs(10), || screen(&path, "z", id).contains("[sem|sem|env-lido|rc-lido]")), "{}", screen(&path, "z", id));

    // Each command, how it ended; their prompt still sees the same code.
    type_in(&path, "z", id, &common::line("(exit 7)"));
    assert!(until(Duration::from_secs(10), || { let t = tab(&path, "z", id); (t.exit_code, t.exits) == (7, 2) }), "{:?}", tab(&path, "z", id));
    assert!(until(Duration::from_secs(5), || screen(&path, "z", id).contains("7 z$")), "{}", screen(&path, "z", id));
    // An empty line runs nothing, and says nothing.
    type_in(&path, "z", id, b"\n");
    std::thread::sleep(Duration::from_millis(500));
    let t = tab(&path, "z", id);
    assert_eq!((t.exit_code, t.exits), (7, 2), "an empty line was taken for a command");
    type_in(&path, "z", id, &common::line("true"));
    assert!(until(Duration::from_secs(10), || { let t = tab(&path, "z", id); (t.exit_code, t.exits) == (0, 3) }), "{:?}", tab(&path, "z", id));

    // A ZDOTDIR of their own: given back, and their files read from it.
    std::env::set_var("ZDOTDIR", &theirs);
    let other = new_tab(&path, "y");
    assert!(until(Duration::from_secs(20), || screen(&path, "y", other).contains("0 y$")), "{}", screen(&path, "y", other));
    type_in(&path, "y", other, &common::line(ASK_FILES));
    let wanted = format!("[{}|sem|zdot-env|zdot-rc]", theirs.display());
    assert!(until(Duration::from_secs(10), || screen(&path, "y", other).contains(&wanted)), "{}", screen(&path, "y", other));
    type_in(&path, "y", other, &common::line("(exit 3)"));
    assert!(until(Duration::from_secs(10), || tab(&path, "y", other).exit_code == 3), "{:?}", tab(&path, "y", other));

    ask(&path, ClientMsg::Kill { workspace: "z".into() });
    ask(&path, ClientMsg::Kill { workspace: "y".into() });
    let _ = std::fs::remove_dir_all(&root);
}
