//! The set of live workspaces, keyed by name.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow};
use keep_proto::{DaemonInfo, SearchHit, TabInfo, WorkspaceInfo};

use crate::Workspace;
use crate::workspace::{Aside, Filling};

/// How long a closed tab is held, out of sight and still running, for
/// `Reopen` to bring back (`Registry::close_later`).
pub const CLOSED_HOLD: Duration = Duration::from_secs(60);

/// Tabs closed so that they can come back: from which workspace — the very
/// one, kept even if the reaper drops it from the list meanwhile, so the ids
/// mean the same thing when they return — and until when.
struct Closed {
    workspace: Arc<Workspace>,
    aside: Aside,
    until: Instant,
}

impl Closed {
    fn end(self) {
        for tab in self.aside.tabs() {
            tab.kill().ok();
        }
    }
}

#[derive(Default)]
pub struct Registry {
    workspaces: Mutex<HashMap<String, Arc<Workspace>>>,
    /// Closed tabs still held, the latest last.
    closed: Mutex<Vec<Closed>>,
    /// How long they are held, in milliseconds; 0 means `CLOSED_HOLD`.
    hold_ms: AtomicU64,
    /// When this daemon started, in unix milliseconds: with its pid, what
    /// tells one daemon's tab 3 from the next one's.
    started_ms: u64,
    /// Where the tabs that died within seconds of opening are written down
    /// (`Server::deaths_log`); none, nothing is.
    log: Option<PathBuf>,
    /// Where the shell integration of the tabs is kept (`Server::integration`);
    /// none, the shells start bare.
    integration: Option<PathBuf>,
}

impl Registry {
    pub fn new() -> Self {
        let started_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        Self { started_ms, ..Self::default() }
    }

    /// The same, writing the tabs that die young to `log`.
    pub fn with_log(self, log: Option<PathBuf>) -> Self {
        Self { log, ..self }
    }

    /// One line in the log, after the time: who closed what (pedido de 11/12/2026: workspaces sumiam sem que se
    /// soubesse por quem).
    pub fn note(&self, line: String) {
        if let Some(log) = &self.log {
            note(log, &[line]);
        }
    }

    /// The same, starting the shells of its tabs with the integration kept in
    /// `dir` (`zsh.rs`).
    pub fn with_integration(self, integration: Option<PathBuf>) -> Self {
        Self { integration, ..self }
    }

    /// Which daemon this is.
    pub fn daemon(&self) -> DaemonInfo {
        DaemonInfo { pid: std::process::id(), started_ms: self.started_ms }
    }

    pub fn list(&self) -> Vec<WorkspaceInfo> {
        let guard = match self.workspaces.lock() {
            Ok(g) => g,
            Err(_) => return Vec::new(),
        };
        let mut out: Vec<WorkspaceInfo> = guard
            .iter()
            .map(|(name, workspace)| WorkspaceInfo {
                name: name.clone(),
                tabs: workspace
                    .tabs()
                    .into_iter()
                    .map(|t| {
                        let (cols, rows) = t.tab.size();
                        let busy = t.tab.is_busy();
                        let (state, state_text, state_since) = t.tab.state(busy);
                        let (exit_code, exits) = t.tab.exit();
                        TabInfo {
                            id: t.id,
                            cols,
                            rows,
                            clients: t.tab.attached_clients() as u32,
                            finished: t.tab.is_finished(),
                            title: t.tab.title(),
                            busy,
                            split_of: t.split_of,
                            split_dir: t.split_dir,
                            cwd: t.tab.cwd(),
                            last_active: t.tab.last_active(),
                            command: t.tab.command(),
                            shell_pid: t.tab.shell_pid().unwrap_or(0),
                            pid: t.tab.foreground().unwrap_or(0),
                            state,
                            state_text,
                            state_since,
                            exit_code,
                            exits,
                            float: t.float,
                        }
                    })
                    .collect(),
            })
            .collect();
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }

    /// Every line of every tab's history that contains `query`, case
    /// insensitively, oldest tab first and oldest line first.
    ///
    /// The search runs here because this is where the text is: the daemon
    /// holds each tab's whole screen, scrollback included, for tabs no client
    /// has ever opened. Asking each client to search its own view would miss
    /// most of what there is to find.
    /// Lines of history containing `query`, case insensitively.
    ///
    /// `scope` of `None` searches every tab of every workspace; naming one
    /// scopes it to that pane. The search runs here because this is where the
    /// text is: the daemon holds each tab's whole screen, scrollback included,
    /// for tabs no client has ever opened.
    pub fn search(
        &self,
        query: &str,
        limit: usize,
        scope: Option<(&str, u32)>,
    ) -> Vec<SearchHit> {
        if query.is_empty() || limit == 0 {
            return Vec::new();
        }
        let needle = query.to_lowercase();
        let mut targets: Vec<(String, Arc<Workspace>)> = match self.workspaces.lock() {
            Ok(g) => g.iter().map(|(n, w)| (n.clone(), Arc::clone(w))).collect(),
            Err(_) => return Vec::new(),
        };
        targets.sort_by(|a, b| a.0.cmp(&b.0));
        if let Some((name, _)) = scope {
            targets.retain(|(n, _)| n == name);
        }

        /// How much of the surrounding output travels with a hit. Enough to
        /// recognise the place without going there; more would be the pane.
        const CONTEXT: usize = 2;

        let mut hits = Vec::new();
        for (name, workspace) in targets {
            for entry in workspace.tabs() {
                if let Some((_, tab)) = scope {
                    if entry.id != tab {
                        continue;
                    }
                }
                // Snapshot per tab, not per line: the lock is the tab's, and
                // holding it while matching would stall its reader thread.
                let Ok(text) = entry.tab.screen_text() else { continue };
                let lines: Vec<&str> = text.lines().collect();
                for (index, line) in lines.iter().enumerate() {
                    if hits.len() >= limit {
                        return hits;
                    }
                    let Some(at) = line.to_lowercase().find(&needle) else { continue };
                    // `find` on the lowercased copy gives a byte offset that
                    // is only meaningful there when case folding changes
                    // length; re-anchor on the original so the caller can
                    // slice it safely.
                    let start = if line.is_char_boundary(at) { at } else { 0 };
                    let len = if line.is_char_boundary(start + query.len()) {
                        query.len()
                    } else {
                        0
                    };
                    hits.push(SearchHit {
                        workspace: name.clone(),
                        tab: entry.id,
                        line: index as u32,
                        total: lines.len() as u32,
                        text: line.trim_end().to_string(),
                        match_start: start as u32,
                        match_len: len as u32,
                        before: lines[index.saturating_sub(CONTEXT)..index]
                            .iter()
                            .map(|l| l.trim_end().to_string())
                            .collect(),
                        after: lines[(index + 1).min(lines.len())
                            ..(index + 1 + CONTEXT).min(lines.len())]
                            .iter()
                            .map(|l| l.trim_end().to_string())
                            .collect(),
                    });
                }
            }
        }
        hits
    }

    pub fn get(&self, name: &str) -> Option<Arc<Workspace>> {
        self.workspaces.lock().ok()?.get(name).cloned()
    }

    /// Workspaces are created on demand: naming one is enough to have it.
    ///
    /// It comes back held as being filled (`Filling`), taken under the lock
    /// the reap drops empty workspaces under: a list asked while its first tab
    /// was starting used to drop it, and the tab with it.
    pub fn get_or_create(&self, name: &str) -> Result<Filling> {
        let mut guard = self.workspaces.lock().map_err(|_| anyhow!("registry poisoned"))?;
        let workspace = guard.entry(name.to_string()).or_insert_with(|| Arc::new(Workspace::new(name).with_integration(self.integration.clone())));
        Ok(Workspace::hold(workspace))
    }

    /// Move a tab — panes and all — from one workspace to another.
    ///
    /// Nothing about the shells changes: the same `Tab`s, the same PTYs, the
    /// same subscribers, filed under a different name with fresh ids. Ids are
    /// per-workspace counters, so the receiver assigns its own; the new root
    /// id comes back for whoever wants to follow the tab there.
    ///
    /// The two workspace locks are taken one at a time — take, then adopt —
    /// so this cannot deadlock against anything, and the worst a crash
    /// between the two could leave is a tab in transit, in a process that
    /// just crashed anyway.
    pub fn move_tab(&self, from: &str, tab: u32, to: &str) -> Result<u32> {
        if from == to {
            return Err(anyhow!("a tab cannot move to where it is"));
        }
        let source =
            self.get(from).ok_or_else(|| anyhow!("no such workspace: {from}"))?;
        let target = self.get_or_create(to)?;
        let tree = source.take_tree(tab)?;
        target.adopt_tree(tree)
    }

    /// End a workspace: its tabs, and the closed ones of it still held.
    pub fn kill(&self, name: &str) -> Result<()> {
        let held = self.end_closed(name, &[]);
        let workspace = {
            let mut guard = self.workspaces.lock().map_err(|_| anyhow!("registry poisoned"))?;
            match guard.remove(name) {
                Some(workspace) => workspace,
                // Only held tabs were left of it: they were the workspace.
                None if held > 0 => return Ok(()),
                None => return Err(anyhow!("no such workspace: {name}")),
            }
        };
        workspace.kill_all()
    }

    /// Hold closed tabs this long from now on (tests; the daemon holds them `CLOSED_HOLD`).
    pub fn set_hold(&self, hold: Duration) {
        self.hold_ms.store((hold.as_millis() as u64).max(1), Ordering::Relaxed);
    }

    fn hold(&self) -> Duration {
        match self.hold_ms.load(Ordering::Relaxed) {
            0 => CLOSED_HOLD,
            ms => Duration::from_millis(ms),
        }
    }

    /// Close tabs so that they can come back: out of their workspace — and so
    /// out of every list — at once, their shells running on, out of sight,
    /// until `Reopen` brings them back, the hold runs out (`end_expired`) or
    /// their workspace is ended. One call is one group: a tab and its panes
    /// come back together.
    pub fn close_later(&self, name: &str, tabs: &[u32]) -> Result<()> {
        let workspace = self.get(name).ok_or_else(|| anyhow!("no such workspace: {name}"))?;
        let aside = workspace.put_aside(tabs)?;
        let until = Instant::now() + self.hold();
        self.closed.lock().map_err(|_| anyhow!("registry poisoned"))?.push(Closed { workspace, aside, until });
        Ok(())
    }

    /// Bring back the tabs closed last that are still held, where they were:
    /// the workspace and the ids they came back as, the root first. A group
    /// whose shells have all ended meanwhile is passed over, for the one
    /// before it.
    pub fn reopen(&self) -> Result<(String, Vec<u32>)> {
        let closed = loop {
            let last = self.closed.lock().map_err(|_| anyhow!("registry poisoned"))?.pop();
            let Some(closed) = last else { return Err(anyhow!("no closed tab to reopen")) };
            if closed.aside.tabs().all(|t| t.is_finished()) {
                closed.end();
                continue;
            }
            break closed;
        };
        let name = closed.workspace.name().to_string();
        // Into the workspace of that name; if the reaper dropped it, it goes
        // back to the list, held as being filled until the tabs are in.
        let target = {
            let mut guard = self.workspaces.lock().map_err(|_| anyhow!("registry poisoned"))?;
            let workspace = guard.entry(name.clone()).or_insert_with(|| Arc::clone(&closed.workspace));
            Workspace::hold(workspace)
        };
        let ids = target.put_back(closed.aside)?;
        Ok((name, ids))
    }

    /// End held tabs now: the groups holding any of `tabs` in `workspace`,
    /// every group of `workspace` when `tabs` is empty, and every one when
    /// `workspace` is empty too — the memory needing them (`keep restauro`),
    /// or the app that closed them quitting. How many groups ended.
    pub fn end_closed(&self, workspace: &str, tabs: &[u32]) -> usize {
        let matches = |c: &Closed| {
            workspace.is_empty()
                || (c.workspace.name() == workspace && (tabs.is_empty() || tabs.iter().any(|t| c.aside.holds(*t))))
        };
        self.end_where(matches)
    }

    /// End the groups whose hold ran out by `now`.
    pub fn end_expired(&self, now: Instant) -> usize {
        self.end_where(|c| c.until <= now)
    }

    fn end_where(&self, ends: impl Fn(&Closed) -> bool) -> usize {
        let ending: Vec<Closed> = match self.closed.lock() {
            Ok(mut guard) => {
                let (gone, kept): (Vec<Closed>, Vec<Closed>) = guard.drain(..).partition(|c| ends(c));
                *guard = kept;
                gone
            }
            Err(_) => return 0,
        };
        // Outside the lock: ending a shell waits a moment for it to go.
        let count = ending.len();
        for closed in ending {
            closed.end();
        }
        count
    }

    /// Drop dead tabs, then workspaces left with nothing in them. How each
    /// one ended is written down: nobody asked for that close, and their
    /// workspace can go with them.
    pub fn reap(&self) {
        let workspaces: Vec<Arc<Workspace>> = match self.workspaces.lock() {
            Ok(g) => g.values().cloned().collect(),
            Err(_) => return,
        };
        let until = std::time::Instant::now() + crate::workspace::SHELL_EXIT_GRACE;
        let young: Vec<String> = workspaces.iter().flat_map(|w| w.reap(until)).collect();
        if let (Some(log), false) = (&self.log, young.is_empty()) {
            note(log, &young);
        }
        if let Ok(mut guard) = self.workspaces.lock() {
            guard.retain(|_, s| !s.is_empty() || s.is_being_filled());
        }
    }
}

/// Add the lines to the log, each after the time in unix seconds. Best effort:
/// a log that cannot be written changes nothing else. Past 1 MB it starts
/// over, the old one kept beside it as `.1`: every close goes in it.
fn note(log: &Path, lines: &[String]) {
    if let Some(dir) = log.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if std::fs::symlink_metadata(log).is_ok_and(|m| m.is_file() && m.len() > 1_000_000) {
        let _ = std::fs::rename(log, log.with_extension("log.1"));
    }
    // Never through a link planted beside the socket (it would append to whatever it points at), only for the
    // owner, and one line per entry: a workspace name with a newline in it cannot forge another.
    let mut options = std::fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
    }
    let Ok(mut file) = options.open(log) else { return };
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    for line in lines {
        let line: String = line.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        let _ = writeln!(file, "{at} {line}");
    }
}

#[cfg(all(test, unix))]
mod note_tests {
    use super::note;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn the_log_is_private_one_line_per_entry_and_never_written_through_a_link() {
        let dir = std::env::temp_dir().join(format!("keep-note-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("k.abas.log");
        note(&log, &["w/1: morreu\nw/9: forjada".to_string()]);
        let text = std::fs::read_to_string(&log).unwrap();
        assert_eq!(text.lines().count(), 1, "{text}");
        assert!(text.contains("w/1: morreu w/9: forjada"));
        assert_eq!(std::fs::metadata(&log).unwrap().permissions().mode() & 0o777, 0o600);
        // A link planted where the log goes: what it points at stays as it was.
        let alvo = dir.join("zshrc");
        std::fs::write(&alvo, "export A=1\n").unwrap();
        let ligado = dir.join("l.abas.log");
        std::os::unix::fs::symlink(&alvo, &ligado).unwrap();
        note(&ligado, &["w/2: morreu".to_string()]);
        assert_eq!(std::fs::read_to_string(&alvo).unwrap(), "export A=1\n");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
