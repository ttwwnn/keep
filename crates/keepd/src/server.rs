//! The socket server: a unix socket, or a named pipe on Windows.
//!
//! One thread per connection. After a client attaches, only the pump thread
//! writes to the socket and only the connection thread reads from it, so the
//! two never interleave frames on the same stream.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{Context, Result};
use keep_proto::net::{Listener, Stream};
use keep_proto::{ClientMsg, ServerMsg, TAB_ANY};

use crate::Registry;

pub struct Server {
    listener: Listener,
    path: PathBuf,
    registry: Arc<Registry>,
}

impl Server {
    /// Bind the socket, refusing to displace a daemon that is already running.
    pub fn bind(path: &Path) -> Result<Self> {
        #[cfg(unix)]
        if path.exists() {
            // A stale socket from a crashed daemon is safe to remove; a live
            // one is not, so probe it before deciding.
            match Stream::connect(path) {
                Ok(_) => anyhow::bail!("a keep daemon is already listening on {}", path.display()),
                Err(_) => {
                    std::fs::remove_file(path).ok();
                }
            }
        }
        // A pipe leaves nothing behind when its daemon dies, so there is no
        // stale file to clear — only a live daemon to stand aside for.
        #[cfg(windows)]
        if Stream::connect(path).is_ok() {
            anyhow::bail!("a keep daemon is already listening on {}", path.display());
        }
        // A folder made for the socket is the user's alone; one that already exists (`/tmp`, `$TMPDIR`) is left as it is.
        #[cfg(unix)]
        if let Some(parent) = path.parent() {
            use std::os::unix::fs::DirBuilderExt;
            std::fs::DirBuilder::new().recursive(true).mode(0o700).create(parent).ok();
        }
        // Closed to everyone but its owner right after the bind (the daemon's `main` also binds under a closed umask,
        // so there is no moment in which it is not; the umask is the process's, so a library cannot juggle it).
        let listener = Listener::bind(path).with_context(|| format!("bind {}", path.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).ok();
        }

        let registry = Registry::new().with_log(Self::deaths_log(path)).with_integration(Self::integration(path));
        Ok(Self { listener, path: path.to_path_buf(), registry: Arc::new(registry) })
    }

    /// Where a daemon on `path` writes down the tabs that died within seconds
    /// of opening (`Registry::reap`): beside its socket — so a test's daemon
    /// writes beside the test's — or, on Windows, where the address is a pipe,
    /// in the app's folder, beside `keepd.log`.
    pub fn deaths_log(path: &Path) -> Option<PathBuf> {
        #[cfg(windows)]
        {
            let _ = path;
            std::env::var_os("LOCALAPPDATA").map(|dir| Path::new(&dir).join("Keep").join("abas.log"))
        }
        #[cfg(not(windows))]
        Some(path.with_extension("abas.log"))
    }

    /// Where a daemon on `path` keeps the shell integration of its tabs
    /// (`zsh.rs`): beside its socket, as the log above. None on Windows, where
    /// the shell's hook goes on its command line instead.
    pub fn integration(path: &Path) -> Option<PathBuf> {
        #[cfg(windows)]
        {
            let _ = path;
            None
        }
        #[cfg(not(windows))]
        Some(path.with_extension("zsh"))
    }

    pub fn registry(&self) -> Arc<Registry> {
        Arc::clone(&self.registry)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn run(&self) -> Result<()> {
        // Closed tabs end when their hold runs out, whether or not anyone asks
        // the daemon anything meanwhile.
        let held = Arc::downgrade(&self.registry);
        std::thread::Builder::new()
            .name("keepd-closed".into())
            .spawn(move || {
                while let Some(registry) = held.upgrade() {
                    registry.end_expired(std::time::Instant::now());
                    drop(registry);
                    std::thread::sleep(Duration::from_millis(250));
                }
            })
            .ok();
        for stream in self.listener.incoming() {
            let stream = match stream {
                Ok(s) => s,
                // A pipe that cannot open its next instance fails every
                // accept until it can; a moment between tries keeps that from
                // spinning a core.
                #[cfg(windows)]
                Err(_) => {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                    continue;
                }
                #[cfg(not(windows))]
                Err(_) => continue,
            };
            // This user's processes only, before a byte is read (`net::peer_is_owner`). A pipe on Windows is
            // already closed to every other account by its security descriptor.
            #[cfg(unix)]
            if !keep_proto::net::peer_is_owner(&stream) {
                continue;
            }
            let registry = Arc::clone(&self.registry);
            std::thread::Builder::new()
                .name("keepd-conn".into())
                .spawn(move || {
                    let _ = handle(stream, registry);
                })
                .ok();
        }
        Ok(())
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        #[cfg(unix)]
        std::fs::remove_file(&self.path).ok();
    }
}

/// Who is at the other end: the process, with its command line, and the ones above it up to launchd or init
/// (`keep aba fechar W 1 ← zsh ← sshd-session ← sshd` is the phone; `Keep ← launchd`, the Mac app).
fn quem(pid: Option<u32>) -> String {
    let Some(pid) = pid else { return "?".into() };
    let ps = |args: &[&str]| {
        std::process::Command::new("/bin/ps").args(args).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
    };
    let linha = ps(&["-o", "args=", "-p", &pid.to_string()]).unwrap_or_default();
    let mut cadeia = vec![format!("pid {pid} {}", linha.trim().chars().take(160).collect::<String>())];
    let todos = ps(&["-Ao", "pid=,ppid=,comm="]).unwrap_or_default();
    let pais: std::collections::HashMap<u32, (u32, String)> = todos
        .lines()
        .filter_map(|l| {
            let mut p = l.split_whitespace();
            let (pid, ppid) = (p.next()?.parse().ok()?, p.next()?.parse().ok()?);
            let comm = p.collect::<Vec<_>>().join(" ");
            Some((pid, (ppid, comm.rsplit('/').next().unwrap_or_default().to_string())))
        })
        .collect();
    let mut atual = pid;
    for _ in 0..6 {
        let Some((pai, _)) = pais.get(&atual) else { break };
        let Some((_, nome)) = pais.get(pai) else { break };
        cadeia.push(nome.clone());
        if *pai <= 1 {
            break;
        }
        atual = *pai;
    }
    cadeia.join(" ← ")
}

fn handle(stream: Stream, registry: Arc<Registry>) -> Result<()> {
    let mut reader = stream.try_clone().context("clone socket")?;
    let mut writer = stream;

    let Some(first) = ClientMsg::read(&mut reader)? else { return Ok(()) };

    // Every close is written down with who asked for it, read while that one still waits for the answer.
    let fecho = match &first {
        ClientMsg::Kill { workspace } => Some(format!("{workspace}: fechou o workspace")),
        ClientMsg::CloseTab { workspace, tab } => Some(format!("{workspace}/{tab}: fechou a aba")),
        ClientMsg::CloseLater { workspace, tabs } => Some(format!("{workspace}/{tabs:?}: fechou (o ⇧⌘T a traz de volta)")),
        ClientMsg::EndClosed { workspace, tabs } => Some(format!("{workspace}/{tabs:?}: encerrou as fechadas")),
        ClientMsg::MoveTab { workspace, tab, to } => Some(format!("{workspace}/{tab}: moveu para {to}")),
        _ => None,
    };
    if let Some(o_que) = fecho {
        registry.note(format!("{o_que}; pedido por {}", quem(keep_proto::net::peer_pid(&writer))));
    }

    match first {
        // Both questions are still answered. A client built before `cwd` and
        // `last_active` existed keeps asking the old one, and it keeps
        // working — the daemon outlives every client, so the two are never
        // upgraded together.
        ClientMsg::List => {
            registry.reap();
            ServerMsg::Workspaces(registry.list()).write(&mut writer)?;
            Ok(())
        }
        ClientMsg::List2 => {
            registry.reap();
            ServerMsg::Workspaces2(registry.list()).write(&mut writer)?;
            Ok(())
        }
        ClientMsg::List3 => {
            registry.reap();
            ServerMsg::Workspaces3(registry.daemon(), registry.list()).write(&mut writer)?;
            Ok(())
        }
        ClientMsg::List4 => {
            registry.reap();
            ServerMsg::Workspaces4(registry.daemon(), registry.list()).write(&mut writer)?;
            Ok(())
        }
        ClientMsg::List5 => {
            registry.reap();
            ServerMsg::Workspaces5(registry.daemon(), registry.list()).write(&mut writer)?;
            Ok(())
        }
        ClientMsg::SetFloat { workspace, tab, float } => {
            let reply = match registry.get(&workspace).map(|w| w.set_float(tab, float)) {
                Some(Ok(())) => ServerMsg::Ok,
                Some(Err(e)) => ServerMsg::Error(e.to_string()),
                None => ServerMsg::Error(format!("no such workspace: {workspace}")),
            };
            reply.write(&mut writer)?;
            Ok(())
        }
        ClientMsg::SetState { workspace, tab, level, text } => {
            let reply = match registry.get(&workspace).and_then(|w| w.tab(tab)) {
                Some(t) if !t.is_finished() => {
                    t.set_state(level, &text);
                    ServerMsg::Ok
                }
                _ => ServerMsg::Error(format!("no tab {tab} in workspace {workspace}")),
            };
            reply.write(&mut writer)?;
            Ok(())
        }
        ClientMsg::Kill { workspace } => {
            let msg = match registry.kill(&workspace) {
                Ok(()) => ServerMsg::Ok,
                Err(e) => ServerMsg::Error(e.to_string()),
            };
            msg.write(&mut writer)?;
            Ok(())
        }
        ClientMsg::NewTab { workspace, cwd, cols, rows, split_of, split_dir } => {
            let msg = match registry
                .get_or_create(&workspace)
                .and_then(|s| s.new_tab(cwd.as_deref(), cols, rows, split_of, split_dir))
            {
                Ok((tab, _)) => ServerMsg::TabCreated { tab },
                Err(e) => ServerMsg::Error(e.to_string()),
            };
            msg.write(&mut writer)?;
            Ok(())
        }
        ClientMsg::CloseTab { workspace, tab } => {
            let msg = match registry
                .get(&workspace)
                .ok_or_else(|| anyhow::anyhow!("no such workspace: {workspace}"))
                .and_then(|s| s.close_tab(tab))
            {
                Ok(()) => ServerMsg::Ok,
                Err(e) => ServerMsg::Error(e.to_string()),
            };
            msg.write(&mut writer)?;
            Ok(())
        }
        ClientMsg::CloseLater { workspace, tabs } => {
            let msg = match registry.close_later(&workspace, &tabs) {
                Ok(()) => ServerMsg::Ok,
                Err(e) => ServerMsg::Error(e.to_string()),
            };
            msg.write(&mut writer)?;
            Ok(())
        }
        ClientMsg::Reopen => {
            let msg = match registry.reopen() {
                Ok((workspace, tabs)) => ServerMsg::Reopened { workspace, tabs },
                Err(e) => ServerMsg::Error(e.to_string()),
            };
            msg.write(&mut writer)?;
            Ok(())
        }
        ClientMsg::EndClosed { workspace, tabs } => {
            ServerMsg::ClosedEnded(registry.end_closed(&workspace, &tabs) as u32).write(&mut writer)?;
            Ok(())
        }
        ClientMsg::MoveTab { workspace, tab, to } => {
            match registry.move_tab(&workspace, tab, &to) {
                Ok(root) => ServerMsg::TabCreated { tab: root }.write(&mut writer)?,
                Err(e) => ServerMsg::Error(e.to_string()).write(&mut writer)?,
            }
            Ok(())
        }
        ClientMsg::PreviewVt { workspace, tab } => {
            // The same screen the repaint is made of: text with the colours
            // and styles still on it. Lossy because it goes down a string
            // field, and a screen holds no invalid UTF-8 anyway — every byte
            // in it was decoded as a character before it was stored.
            let vt = registry
                .get(&workspace)
                .and_then(|w| w.tab(tab))
                .and_then(|t| t.repaint().ok())
                .unwrap_or_default();
            ServerMsg::PreviewText(String::from_utf8_lossy(&vt).into_owned()).write(&mut writer)?;
            Ok(())
        }
        ClientMsg::Preview { workspace, tab } => {
            // A tab that has gone previews as nothing: the picker showing it
            // is a list that can lag behind the daemon by a poll, and an
            // error there would be noise, not information.
            let text = registry
                .get(&workspace)
                .and_then(|w| w.tab(tab))
                .and_then(|t| t.screen_text().ok())
                .unwrap_or_default();
            ServerMsg::PreviewText(text).write(&mut writer)?;
            Ok(())
        }
        ClientMsg::Search { query, limit, workspace, tab } => {
            let scope = if workspace.is_empty() { None } else { Some((workspace.as_str(), tab)) };
            let hits = registry.search(&query, limit as usize, scope);
            ServerMsg::SearchHits(hits).write(&mut writer)?;
            Ok(())
        }
        ClientMsg::Rearrange { workspace, moves } => {
            let reply = match registry.get(&workspace) {
                None => ServerMsg::Error(format!("no such workspace: {workspace}")),
                Some(space) => {
                    let moves: Vec<(u32, u32, u8)> =
                        moves.iter().map(|m| (m.tab, m.split_of, m.split_dir)).collect();
                    match space.rearrange(&moves) {
                        Ok(()) => ServerMsg::Ok,
                        Err(e) => ServerMsg::Error(e.to_string()),
                    }
                }
            };
            reply.write(&mut writer)?;
            Ok(())
        }
        ClientMsg::Attach { workspace, tab, cols, rows } => {
            attach(reader, writer, registry, &workspace, tab, cols, rows)
        }
        ClientMsg::Version => {
            ServerMsg::Version(keep_proto::VERSION.into()).write(&mut writer)?;
            Ok(())
        }
        other => {
            ServerMsg::Error(format!("unexpected opening message: {other:?}")).write(&mut writer)?;
            Ok(())
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn attach(
    mut reader: Stream,
    mut writer: Stream,
    registry: Arc<Registry>,
    name: &str,
    tab_id: u32,
    cols: u16,
    rows: u16,
) -> Result<()> {
    let resolved = registry.get_or_create(name).and_then(|s| {
        if tab_id == TAB_ANY {
            s.first_or_create(cols, rows)
        } else {
            s.tab(tab_id)
                .map(|t| (tab_id, t))
                .ok_or_else(|| anyhow::anyhow!("no tab {tab_id} in workspace {name}"))
        }
    });

    let (tab_id, tab) = match resolved {
        Ok(pair) => pair,
        Err(e) => {
            ServerMsg::Error(e.to_string()).write(&mut writer)?;
            return Ok(());
        }
    };

    // Tell the client which tab it landed on — it may have asked for TAB_ANY.
    ServerMsg::Attached { tab: tab_id }.write(&mut writer)?;

    // The client's geometry joins the reckoning rather than winning it: the
    // tab fits whichever viewer is smallest, and this may be it.
    let (repaint, attachment) = tab.attach(cols, rows)?;
    let viewer = attachment.id();
    ServerMsg::Repaint(repaint).write(&mut writer)?;

    // Pump: session output to the socket. Sole writer for the rest of the
    // connection.
    //
    // It must be told when the client leaves. A quiet session produces no
    // output, so waiting for a failed write would leave this thread parked
    // forever, still holding the attachment and still counted as a watcher.
    let stop = Arc::new(AtomicBool::new(false));
    let pump_stop = Arc::clone(&stop);
    let ended_tab = Arc::clone(&tab);
    let pump = std::thread::Builder::new()
        .name("keepd-pump".into())
        .spawn(move || {
            loop {
                // A client the daemon had to drop output for is handed the
                // screen whole. Forwarding the rest of the stream instead
                // would leave it painting on top of a gap it cannot see.
                if attachment.overflowed() {
                    match attachment.resync() {
                        Ok(screen) => {
                            if ServerMsg::Repaint(screen).write(&mut writer).is_err() {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                    continue;
                }
                match attachment.output.recv_timeout(Duration::from_millis(200)) {
                    Ok(chunk) => {
                        // Borrowed, not owned: this chunk is shared with every
                        // other client watching the tab.
                        if ServerMsg::write_output(&mut writer, &chunk).is_err() {
                            break;
                        }
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                        if pump_stop.load(Ordering::Acquire) {
                            break;
                        }
                        if ended_tab.is_finished() {
                            let _ = ServerMsg::Ended.write(&mut writer);
                            break;
                        }
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                        let _ = ServerMsg::Ended.write(&mut writer);
                        break;
                    }
                }
            }
            // Unblock the reader side so the connection thread can finish.
            let _ = writer.shutdown(std::net::Shutdown::Both);
        })
        .context("spawn pump")?;

    // Input loop.
    while let Some(msg) = ClientMsg::read(&mut reader).unwrap_or(None) {
        match msg {
            ClientMsg::Input(data) => {
                if tab.send(&data).is_err() {
                    break;
                }
            }
            ClientMsg::Resize { cols, rows } => {
                tab.set_viewer_size(viewer, cols, rows).ok();
            }
            _ => break,
        }
    }

    // The client is gone. The workspace is not: that is the whole point.
    stop.store(true, Ordering::Release);
    drop(reader);
    // After the join, not before: the attachment is dropped on the pump
    // thread, and rebalancing while this viewer is still counted would leave
    // the tab fitted to somebody who has already gone.
    pump.join().ok();
    tab.rebalance();
    Ok(())
}
