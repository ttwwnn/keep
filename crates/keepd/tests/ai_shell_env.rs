//! A daemon started from an AI's tool shell — an install an AI ran reopens
//! the app — does not hand that shell's settings to the tabs: on 06/12/2026
//! every conversation in the Keep lost its colours to Codex's `NO_COLOR`.
//! Started from anywhere else, the same variables pass, as any terminal's do.
//!
//! One test in its own process: it changes the environment the daemon reads.
#![cfg(unix)]

use std::sync::Arc;
use std::time::{Duration, Instant};

use keep_proto::net::Stream;
use keep_proto::{ClientMsg, ServerMsg, TAB_ANY};
use keepd::Server;

/// What the tab sees; each variable missing prints `sem`.
const SHOW: &str = "echo \"[${NO_COLOR-sem}|${LANG-sem}|${PAGER-sem}|${CODEX_THREAD_ID-sem}|\
${CLAUDE_SECURESTORAGE_CONFIG_DIR-sem}|${KEEP_TESTE_FICA-sem}]\"\n";

fn start_daemon(dir: &std::path::Path) -> std::path::PathBuf {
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

/// A new tab in `workspace`, and what it printed once it ran `SHOW`.
fn seen_by_a_new_tab(path: &std::path::Path, workspace: &str) -> String {
    let mut c = Stream::connect(path).expect("connect");
    ClientMsg::Attach { workspace: workspace.into(), tab: TAB_ANY, cols: 120, rows: 24 }.write(&mut c).unwrap();
    c.set_read_timeout(Some(Duration::from_millis(200))).ok();
    ClientMsg::Input(SHOW.as_bytes().to_vec()).write(&mut c).unwrap();
    let mut seen = String::new();
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        match ServerMsg::read(&mut c) {
            Ok(Some(ServerMsg::Output(data))) | Ok(Some(ServerMsg::Repaint(data))) => {
                seen.push_str(&String::from_utf8_lossy(&data));
                if let Some(line) = seen.lines().find(|l| l.starts_with('[') && l.ends_with(']')) {
                    return line.to_string();
                }
            }
            Ok(Some(_)) | Err(_) => continue,
            Ok(None) => break,
        }
    }
    panic!("the tab never printed its variables: {seen:?}");
}

#[test]
fn a_daemon_started_by_an_ai_tool_shell_keeps_its_settings_from_the_tabs() {
    let dir = std::env::temp_dir().join(format!("keep-test-aienv-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // SAFETY: the only test in this process; the daemon reads the environment when it opens a tab, after this.
    unsafe {
        // Whatever the run itself came from (the tests are often run by an AI) is not part of the test.
        for (key, _) in std::env::vars_os() {
            if key.to_str().is_some_and(|k| k.starts_with("CODEX_") || k.starts_with("CLAUDE")) {
                std::env::remove_var(key);
            }
        }
        std::env::set_var("SHELL", "/bin/sh");
        std::env::set_var("PS1", "$ ");
        // What Codex's tool shell had when it reopened the app on 06/12/2026.
        std::env::set_var("CODEX_CI", "1");
        std::env::set_var("CODEX_THREAD_ID", "01a24bdc");
        std::env::set_var("NO_COLOR", "1");
        std::env::set_var("LANG", "C.UTF-8");
        std::env::set_var("PAGER", "cat");
        // A Claude Code tab's own login folder.
        std::env::set_var("CLAUDE_SECURESTORAGE_CONFIG_DIR", "/contas/abas/1");
        // Anything else passes.
        std::env::set_var("KEEP_TESTE_FICA", "fica");
    }
    let path = start_daemon(&dir);
    // The locale passes: UTF-8 still, and a shell with none reads a typed accent as editing keys.
    assert_eq!(seen_by_a_new_tab(&path, "da-ia"), "[sem|C.UTF-8|sem|sem|sem|fica]");

    // Not started by an AI: the person's own settings reach the tab untouched.
    // SAFETY: as above; the first tab is already open.
    unsafe {
        std::env::remove_var("CODEX_CI");
        std::env::remove_var("CODEX_THREAD_ID");
        std::env::remove_var("CLAUDE_SECURESTORAGE_CONFIG_DIR");
    }
    assert_eq!(seen_by_a_new_tab(&path, "da-pessoa"), "[1|C.UTF-8|cat|sem|sem|fica]");
}
