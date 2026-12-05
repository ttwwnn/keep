//! Closing a tab so that it can be taken back: held out of sight with its
//! shell running, brought back where it was, ended when the hold runs out or
//! its workspace ends.

use std::sync::Arc;
use std::time::{Duration, Instant};

use keep_proto::net::Stream;
use keep_proto::{ClientMsg, ServerMsg};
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

/// A tab in `workspace`, hanging off `split_of` (0: a tab of its own).
fn open(registry: &Registry, workspace: &str, split_of: u32, split_dir: u8) -> (u32, Arc<Tab>) {
    common::use_test_shell();
    registry.get_or_create(workspace).unwrap().new_tab(None, 80, 24, split_of, split_dir).unwrap()
}

/// The workspace's tabs as the list says them: (id, split_of, split_dir), in order.
fn layout(registry: &Registry, workspace: &str) -> Vec<(u32, u32, u8)> {
    registry
        .list()
        .into_iter()
        .find(|w| w.name == workspace)
        .map(|w| w.tabs.iter().map(|t| (t.id, t.split_of, t.split_dir)).collect())
        .unwrap_or_default()
}

fn ids(registry: &Registry, workspace: &str) -> Vec<u32> {
    layout(registry, workspace).into_iter().map(|t| t.0).collect()
}

fn ended(tab: &Tab) -> bool {
    wait_for(Duration::from_secs(10), || tab.is_finished())
}

#[test]
fn a_closed_tab_leaves_every_list_and_comes_back_with_its_number_its_place_and_its_screen() {
    let registry = Registry::new();
    let (a, _) = open(&registry, "w", 0, 0);
    let (b, tab_b) = open(&registry, "w", 0, 0);
    let (c, _) = open(&registry, "w", 0, 0);
    let (typed, shown) = common::computed("held", 40, 2);
    tab_b.send(&typed).unwrap();
    assert!(wait_for(Duration::from_secs(20), || tab_b.screen_text().unwrap_or_default().contains(&shown)));

    registry.close_later("w", &[b]).unwrap();
    assert_eq!(ids(&registry, "w"), vec![a, c], "the closed tab is still listed");
    assert!(registry.get("w").unwrap().tab(b).is_none(), "the closed tab can still be attached to");
    assert!(registry.search(&shown, 10, None).is_empty(), "the closed tab is still searched");
    std::thread::sleep(Duration::from_millis(300));
    assert!(!tab_b.is_finished(), "the closed tab's shell was ended at once");

    assert_eq!(registry.reopen().unwrap(), ("w".to_string(), vec![b]));
    assert_eq!(ids(&registry, "w"), vec![a, b, c], "the tab came back somewhere else");
    let back = registry.get("w").unwrap().tab(b).expect("the tab came back under another number");
    assert!(back.screen_text().unwrap().contains(&shown), "the screen did not come back with the tab");
    registry.kill("w").unwrap();
}

#[test]
fn a_tab_and_its_panes_come_back_together_in_their_arrangement() {
    let registry = Registry::new();
    let (other, _) = open(&registry, "w", 0, 0);
    let (root, _) = open(&registry, "w", 0, 0);
    let (right, _) = open(&registry, "w", root, keep_proto::SPLIT_RIGHT);
    let (below, _) = open(&registry, "w", right, keep_proto::SPLIT_DOWN);
    let before = layout(&registry, "w");

    registry.close_later("w", &[root, right, below]).unwrap();
    assert_eq!(ids(&registry, "w"), vec![other]);

    let (_, back) = registry.reopen().unwrap();
    assert_eq!(back, vec![root, right, below], "the root comes first, then its panes");
    assert_eq!(layout(&registry, "w"), before);
    registry.kill("w").unwrap();
}

#[test]
fn a_closed_pane_takes_back_its_slot_and_the_panes_the_close_handed_on() {
    let registry = Registry::new();
    let (root, _) = open(&registry, "w", 0, 0);
    let (middle, _) = open(&registry, "w", root, keep_proto::SPLIT_RIGHT);
    let (leaf, _) = open(&registry, "w", middle, keep_proto::SPLIT_DOWN);
    let before = layout(&registry, "w");

    registry.close_later("w", &[middle]).unwrap();
    assert_eq!(layout(&registry, "w"), vec![(root, 0, 0), (leaf, root, keep_proto::SPLIT_RIGHT)]);
    registry.reopen().unwrap();
    assert_eq!(layout(&registry, "w"), before, "the middle pane did not go back between the two");
    registry.kill("w").unwrap();
}

#[test]
fn a_closed_root_pane_comes_back_as_the_root_of_its_panes() {
    let registry = Registry::new();
    let (root, _) = open(&registry, "w", 0, 0);
    let (first, _) = open(&registry, "w", root, keep_proto::SPLIT_RIGHT);
    let (second, _) = open(&registry, "w", root, keep_proto::SPLIT_DOWN);
    let before = layout(&registry, "w");

    registry.close_later("w", &[root]).unwrap();
    assert_eq!(layout(&registry, "w"), vec![(first, 0, 0), (second, first, keep_proto::SPLIT_DOWN)]);
    registry.reopen().unwrap();
    assert_eq!(layout(&registry, "w"), before);
    registry.kill("w").unwrap();
}

#[test]
fn a_pane_moved_while_the_other_was_closed_stays_where_it_was_moved() {
    let registry = Registry::new();
    let (root, _) = open(&registry, "w", 0, 0);
    let (middle, _) = open(&registry, "w", root, keep_proto::SPLIT_RIGHT);
    let (leaf, _) = open(&registry, "w", middle, keep_proto::SPLIT_DOWN);

    registry.close_later("w", &[middle]).unwrap();
    // Somebody puts the leaf under the root meanwhile: that is where it stays.
    registry.get("w").unwrap().rearrange(&[(leaf, root, keep_proto::SPLIT_DOWN)]).unwrap();
    registry.reopen().unwrap();
    let now = layout(&registry, "w");
    assert!(now.contains(&(middle, root, keep_proto::SPLIT_RIGHT)), "{now:?}");
    assert!(now.contains(&(leaf, root, keep_proto::SPLIT_DOWN)), "{now:?}");
    registry.kill("w").unwrap();
}

#[test]
fn reopening_goes_back_through_the_closes_the_latest_first() {
    let registry = Registry::new();
    let (a, _) = open(&registry, "w", 0, 0);
    let (b, _) = open(&registry, "w", 0, 0);
    let (c, _) = open(&registry, "v", 0, 0);
    registry.close_later("w", &[b]).unwrap();
    registry.close_later("v", &[c]).unwrap();

    assert_eq!(registry.reopen().unwrap(), ("v".to_string(), vec![c]));
    assert_eq!(registry.reopen().unwrap(), ("w".to_string(), vec![b]));
    assert!(registry.reopen().is_err(), "a third reopen found something");
    assert_eq!(ids(&registry, "w"), vec![a, b]);
    registry.kill("w").unwrap();
    registry.kill("v").unwrap();
}

#[test]
fn the_hold_runs_out_and_the_shell_ends() {
    let registry = Registry::new();
    registry.set_hold(Duration::from_millis(200));
    let (a, _) = open(&registry, "w", 0, 0);
    let (b, tab_b) = open(&registry, "w", 0, 0);
    registry.close_later("w", &[b]).unwrap();

    assert_eq!(registry.end_expired(Instant::now()), 0, "ended before the hold ran out");
    assert!(!tab_b.is_finished());
    assert_eq!(registry.end_expired(Instant::now() + Duration::from_secs(1)), 1);
    assert!(ended(&tab_b), "the shell outlived its hold");
    assert!(registry.reopen().is_err(), "an ended tab came back");
    assert_eq!(ids(&registry, "w"), vec![a]);
    registry.kill("w").unwrap();
}

#[test]
fn ending_the_workspace_ends_its_held_tabs_too() {
    let registry = Registry::new();
    let (_, tab_a) = open(&registry, "w", 0, 0);
    let (b, tab_b) = open(&registry, "w", 0, 0);
    let (c, tab_c) = open(&registry, "v", 0, 0);
    registry.close_later("w", &[b]).unwrap();
    registry.close_later("v", &[c]).unwrap();

    registry.kill("w").unwrap();
    assert!(ended(&tab_a) && ended(&tab_b), "a held tab outlived its workspace");
    assert!(!tab_c.is_finished(), "another workspace's held tab ended with it");
    assert_eq!(registry.reopen().unwrap(), ("v".to_string(), vec![c]));
    registry.kill("v").unwrap();
}

#[test]
fn a_workspace_left_with_only_a_held_tab_comes_back_with_it_or_ends_with_it() {
    let registry = Registry::new();
    let (t, tab) = open(&registry, "solo", 0, 0);
    registry.close_later("solo", &[t]).unwrap();
    registry.reap();
    assert!(registry.list().iter().all(|w| w.name != "solo"), "an empty workspace was kept");

    assert_eq!(registry.reopen().unwrap(), ("solo".to_string(), vec![t]));
    assert_eq!(ids(&registry, "solo"), vec![t]);
    // Its numbers are its own still: a new tab does not take the held one's.
    let (fresh, _) = open(&registry, "solo", 0, 0);
    assert!(fresh > t);

    registry.close_later("solo", &[t, fresh]).unwrap();
    registry.close_later("solo", &[]).unwrap_err();
    registry.reap();
    registry.kill("solo").expect("a workspace of held tabs only cannot be ended");
    assert!(ended(&tab), "the held tab outlived the end of its workspace");
    assert!(registry.kill("solo").is_err());
}

#[test]
fn a_workspace_made_afresh_under_the_same_name_takes_the_tab_under_a_new_number() {
    let registry = Registry::new();
    let (t, _) = open(&registry, "w", 0, 0);
    registry.close_later("w", &[t]).unwrap();
    registry.reap();
    let (other, _) = open(&registry, "w", 0, 0);
    assert_eq!(other, t, "the new workspace counts afresh");

    let (_, back) = registry.reopen().unwrap();
    assert_eq!(back.len(), 1);
    assert_ne!(back[0], other, "two tabs under one number");
    assert_eq!(ids(&registry, "w").len(), 2);
    registry.kill("w").unwrap();
}

#[test]
fn ending_held_tabs_on_request_goes_as_far_as_asked() {
    let registry = Registry::new();
    let (a, tab_a) = open(&registry, "w", 0, 0);
    let (b, tab_b) = open(&registry, "w", 0, 0);
    let (c, tab_c) = open(&registry, "v", 0, 0);
    let (_keep, _) = open(&registry, "w", 0, 0);
    let (_keep, _) = open(&registry, "v", 0, 0);
    registry.close_later("w", &[a]).unwrap();
    registry.close_later("w", &[b]).unwrap();
    registry.close_later("v", &[c]).unwrap();

    assert_eq!(registry.end_closed("w", &[b]), 1);
    assert!(ended(&tab_b));
    assert!(!tab_a.is_finished() && !tab_c.is_finished());
    assert_eq!(registry.end_closed("w", &[]), 1);
    assert!(ended(&tab_a));
    assert!(!tab_c.is_finished());
    assert_eq!(registry.end_closed("", &[]), 1);
    assert!(ended(&tab_c));
    assert!(registry.reopen().is_err());
    registry.kill("w").unwrap();
    registry.kill("v").unwrap();
}

#[test]
fn a_group_whose_shell_ended_meanwhile_is_passed_over() {
    let registry = Registry::new();
    let (_, _) = open(&registry, "w", 0, 0);
    let (b, _) = open(&registry, "w", 0, 0);
    let (c, tab_c) = open(&registry, "w", 0, 0);
    registry.close_later("w", &[b]).unwrap();
    registry.close_later("w", &[c]).unwrap();
    tab_c.kill().unwrap();
    assert!(ended(&tab_c));

    assert_eq!(registry.reopen().unwrap(), ("w".to_string(), vec![b]));
    assert!(registry.reopen().is_err());
    registry.kill("w").unwrap();
}

#[test]
fn the_daemon_holds_over_the_wire_and_ends_the_hold_by_itself() {
    common::use_test_shell();
    let dir = std::env::temp_dir().join(format!("keep-test-reopen-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("keep.sock");
    let server = Arc::new(Server::bind(&path).expect("bind"));
    server.registry().set_hold(Duration::from_millis(400));
    let run = Arc::clone(&server);
    std::thread::spawn(move || {
        let _ = run.run();
    });
    assert!(wait_for(Duration::from_secs(5), || Stream::connect(&path).is_ok()));

    let ask = |msg: ClientMsg| -> ServerMsg {
        let mut sock = Stream::connect(&path).unwrap();
        msg.write(&mut sock).unwrap();
        sock.set_read_timeout(Some(Duration::from_secs(10))).ok();
        ServerMsg::read(&mut sock).unwrap().expect("an answer")
    };
    let new_tab = || match ask(ClientMsg::NewTab {
        workspace: "fio".into(),
        cwd: None,
        cols: 80,
        rows: 24,
        split_of: 0,
        split_dir: 0,
    }) {
        ServerMsg::TabCreated { tab } => tab,
        other => panic!("{other:?}"),
    };
    let listed = || -> Vec<u32> {
        match ask(ClientMsg::List) {
            ServerMsg::Workspaces(list) => list
                .into_iter()
                .find(|w| w.name == "fio")
                .map(|w| w.tabs.iter().map(|t| t.id).collect())
                .unwrap_or_default(),
            other => panic!("{other:?}"),
        }
    };
    let first = new_tab();
    let second = new_tab();

    assert_eq!(ask(ClientMsg::CloseLater { workspace: "fio".into(), tabs: vec![second] }), ServerMsg::Ok);
    assert_eq!(listed(), vec![first]);
    assert_eq!(ask(ClientMsg::Reopen), ServerMsg::Reopened { workspace: "fio".into(), tabs: vec![second] });
    assert_eq!(listed(), vec![first, second]);

    // Nobody asks anything: the hold ends by itself.
    let held = server.registry().get("fio").unwrap().tab(second).unwrap();
    assert_eq!(ask(ClientMsg::CloseLater { workspace: "fio".into(), tabs: vec![second] }), ServerMsg::Ok);
    assert!(ended(&held), "the daemon kept the closed tab past its hold");
    assert!(matches!(ask(ClientMsg::Reopen), ServerMsg::Error(_)));

    assert_eq!(ask(ClientMsg::CloseLater { workspace: "fio".into(), tabs: vec![first] }), ServerMsg::Ok);
    assert_eq!(ask(ClientMsg::EndClosed { workspace: String::new(), tabs: vec![] }), ServerMsg::ClosedEnded(1));
    assert_eq!(ask(ClientMsg::EndClosed { workspace: String::new(), tabs: vec![] }), ServerMsg::ClosedEnded(0));
    assert!(matches!(ask(ClientMsg::CloseLater { workspace: "nada".into(), tabs: vec![1] }), ServerMsg::Error(_)));
    std::mem::forget(server);
}
