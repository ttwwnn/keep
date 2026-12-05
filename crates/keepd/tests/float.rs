//! Panes that float over their tab: the daemon keeps which do, where and
//! whether put away, for every client and across closing, reopening and
//! moving; and it never lets a tab float whole.

use std::sync::Arc;
use std::time::{Duration, Instant};

use keep_proto::net::Stream;
use keep_proto::{ClientMsg, FLOAT_MINIMIZED, FLOAT_NONE, FLOAT_SHOWN, Float, SPLIT_DOWN, SPLIT_RIGHT, ServerMsg};
use keepd::{Registry, Server, Tab};

mod common;

fn wait_for(timeout: Duration, mut done: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    done()
}

fn open(registry: &Registry, workspace: &str, split_of: u32, split_dir: u8) -> (u32, Arc<Tab>) {
    common::use_test_shell();
    registry.get_or_create(workspace).unwrap().new_tab(None, 80, 24, split_of, split_dir).unwrap()
}

/// Each tab as the list says it: (id, split_of, split_dir, float), in order.
fn listed(registry: &Registry, workspace: &str) -> Vec<(u32, u32, u8, Float)> {
    registry
        .list()
        .into_iter()
        .find(|w| w.name == workspace)
        .map(|w| w.tabs.iter().map(|t| (t.id, t.split_of, t.split_dir, t.float)).collect())
        .unwrap_or_default()
}

fn float_of(registry: &Registry, workspace: &str, id: u32) -> Float {
    listed(registry, workspace).into_iter().find(|t| t.0 == id).map(|t| t.3).expect("listed")
}

const PLACE: Float = Float { mode: FLOAT_SHOWN, x: 2_000, y: 1_000, w: 5_000, h: 6_000 };

#[test]
fn a_pane_floats_keeps_its_place_in_the_split_and_goes_back_to_it() {
    let registry = Registry::new();
    let (root, _) = open(&registry, "f", 0, 0);
    let (right, _) = open(&registry, "f", root, SPLIT_RIGHT);
    let (below, _) = open(&registry, "f", right, SPLIT_DOWN);
    let space = registry.get("f").unwrap();

    space.set_float(right, PLACE).unwrap();
    assert_eq!(
        listed(&registry, "f"),
        vec![
            (root, 0, 0, Float::default()),
            (right, root, SPLIT_RIGHT, PLACE),
            (below, right, SPLIT_DOWN, Float::default()),
        ],
        "floating moved the pane in the arrangement, or did not float it"
    );

    // Put away as a capsule, moved, then back in the split: the frame stays for next time.
    space.set_float(right, Float { mode: FLOAT_MINIMIZED, ..PLACE }).unwrap();
    assert_eq!(float_of(&registry, "f", right).mode, FLOAT_MINIMIZED);
    space.set_float(right, Float { mode: FLOAT_NONE, ..PLACE }).unwrap();
    assert_eq!(float_of(&registry, "f", right), Float { mode: FLOAT_NONE, ..PLACE });
    assert_eq!(listed(&registry, "f")[1], (right, root, SPLIT_RIGHT, Float { mode: FLOAT_NONE, ..PLACE }));

    // Never floated before: the daemon gives it its first place. Out of the tab: pulled in.
    space.set_float(below, Float { mode: FLOAT_SHOWN, ..Float::default() }).unwrap();
    assert_eq!(float_of(&registry, "f", below), Float::FIRST);
    space.set_float(below, Float { mode: FLOAT_SHOWN, x: 9_900, y: 9_900, w: 4_000, h: 4_000 }).unwrap();
    assert_eq!(float_of(&registry, "f", below), Float { mode: FLOAT_SHOWN, x: 6_000, y: 6_000, w: 4_000, h: 4_000 });
    assert!(space.set_float(99, PLACE).is_err(), "a pane that is not there floated");
    registry.kill("f").unwrap();
}

#[test]
fn the_last_pane_in_the_split_never_floats() {
    let registry = Registry::new();
    let (alone, _) = open(&registry, "g", 0, 0);
    let (root, _) = open(&registry, "g", 0, 0);
    let (pane, _) = open(&registry, "g", root, SPLIT_RIGHT);
    let space = registry.get("g").unwrap();

    assert!(space.set_float(alone, PLACE).is_err(), "a tab of one pane floated");
    // The root may float, with its pane left in the split; then the pane may not.
    space.set_float(root, PLACE).unwrap();
    assert!(space.set_float(pane, PLACE).is_err(), "the whole tab floated");
    assert!(space.set_float(pane, Float { mode: FLOAT_MINIMIZED, ..PLACE }).is_err(), "the whole tab was put away");
    assert_eq!(float_of(&registry, "g", pane).mode, FLOAT_NONE);
    // Another tab's split does not count as this one's.
    assert!(space.set_float(alone, PLACE).is_err());
    registry.kill("g").unwrap();
}

#[test]
fn a_tab_left_with_only_floating_panes_gets_its_root_back_in_the_split() {
    let registry = Registry::new();
    let (root, _) = open(&registry, "h", 0, 0);
    let (a, _) = open(&registry, "h", root, SPLIT_RIGHT);
    let (b, _) = open(&registry, "h", root, SPLIT_DOWN);
    let space = registry.get("h").unwrap();
    space.set_float(a, PLACE).unwrap();
    space.set_float(b, Float { mode: FLOAT_MINIMIZED, ..PLACE }).unwrap();

    // The one pane in the split closes: its heir (a) becomes the root, and comes down into the split.
    space.close_tab(root).unwrap();
    let now = listed(&registry, "h");
    assert_eq!(now.iter().find(|t| t.0 == a).map(|t| (t.1, t.3.mode)), Some((0, FLOAT_NONE)), "{now:?}");
    assert_eq!(now.iter().find(|t| t.0 == b).map(|t| (t.1, t.3.mode)), Some((a, FLOAT_MINIMIZED)), "{now:?}");
    registry.kill("h").unwrap();
}

#[test]
fn closing_and_reopening_and_moving_keep_the_float() {
    let registry = Registry::new();
    let (root, _) = open(&registry, "i", 0, 0);
    let (pane, _) = open(&registry, "i", root, SPLIT_RIGHT);
    let space = registry.get("i").unwrap();
    space.set_float(pane, PLACE).unwrap();

    // The whole tab closed and taken back.
    registry.close_later("i", &[root, pane]).unwrap();
    assert!(listed(&registry, "i").is_empty());
    registry.reopen().unwrap();
    assert_eq!(float_of(&registry, "i", pane), PLACE, "the float did not come back with the tab");

    // The floating pane alone closed and taken back.
    registry.close_later("i", &[pane]).unwrap();
    assert_eq!(listed(&registry, "i").len(), 1);
    registry.reopen().unwrap();
    assert_eq!(float_of(&registry, "i", pane), PLACE, "the float did not come back with the pane");

    // To another workspace, panes and all.
    let moved = registry.move_tab("i", root, "j").unwrap();
    let there = listed(&registry, "j");
    assert_eq!(there.len(), 2);
    assert_eq!(there.iter().find(|t| t.1 == moved).map(|t| t.3), Some(PLACE), "{there:?}");
    registry.kill("j").unwrap();
}

#[test]
fn a_client_floats_a_pane_and_every_client_reads_it_on_the_fifth_list() {
    let dir = std::env::temp_dir().join(format!("keep-test-float-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("keep.sock");
    let server = Arc::new(Server::bind(&path).expect("bind"));
    let run = Arc::clone(&server);
    std::thread::spawn(move || {
        let _ = run.run();
    });
    assert!(wait_for(Duration::from_secs(5), || Stream::connect(&path).is_ok()));
    common::use_test_shell();

    let ask = |msg: ClientMsg| -> ServerMsg {
        let mut sock = Stream::connect(&path).unwrap();
        msg.write(&mut sock).unwrap();
        sock.set_read_timeout(Some(Duration::from_secs(10))).ok();
        ServerMsg::read(&mut sock).unwrap().expect("an answer")
    };
    let new_tab = |split_of: u32| match ask(ClientMsg::NewTab {
        workspace: "k".into(),
        cwd: None,
        cols: 80,
        rows: 24,
        split_of,
        split_dir: SPLIT_RIGHT,
    }) {
        ServerMsg::TabCreated { tab } => tab,
        other => panic!("{other:?}"),
    };
    let root = new_tab(0);
    let pane = new_tab(root);

    assert_eq!(ask(ClientMsg::SetFloat { workspace: "k".into(), tab: pane, float: PLACE }), ServerMsg::Ok);
    assert!(matches!(ask(ClientMsg::SetFloat { workspace: "k".into(), tab: root, float: PLACE }), ServerMsg::Error(_)));
    assert!(matches!(ask(ClientMsg::SetFloat { workspace: "nada".into(), tab: 1, float: PLACE }), ServerMsg::Error(_)));
    match ask(ClientMsg::List5) {
        ServerMsg::Workspaces5(daemon, list) => {
            assert_eq!(daemon.pid, std::process::id());
            let tabs = &list.iter().find(|w| w.name == "k").unwrap().tabs;
            assert_eq!(tabs.iter().find(|t| t.id == pane).map(|t| t.float), Some(PLACE));
            assert_eq!(tabs.iter().find(|t| t.id == root).map(|t| t.float), Some(Float::default()));
        }
        other => panic!("{other:?}"),
    }
    // The older lists go on as they were.
    assert!(matches!(ask(ClientMsg::List4), ServerMsg::Workspaces4(..)));
    server.registry().kill("k").ok();
    std::mem::forget(server);
}
