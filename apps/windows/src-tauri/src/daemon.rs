//! Finding the daemon, starting it, and asking it things.
//!
//! The app is a viewer, as on macOS: the daemon owns every shell and outlives
//! the window, so closing the app loses nothing. When it is not running — the
//! first launch after a reboot — the app starts it, detached, and from then on
//! it belongs to nobody.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use keep_proto::net::Stream;
use keep_proto::{ClientMsg, PaneMove, SearchHit, ServerMsg, TabInfo, WorkspaceInfo};
use serde::{Deserialize, Serialize};

/// Where the daemon listens: `KEEP_SOCKET` if set, else the user's own pipe
/// (Windows) or socket (elsewhere).
pub fn address() -> PathBuf {
    keep_proto::socket_path()
}

pub fn is_running() -> bool {
    Stream::connect(address()).is_ok()
}

/// The daemon's executable: `KEEPD_BIN`, then the copy installed with the
/// app, then one beside the app's own executable.
pub fn binary(resources: Option<&Path>) -> Option<PathBuf> {
    if let Ok(path) = std::env::var("KEEPD_BIN") {
        return Some(PathBuf::from(path));
    }
    let name = format!("keepd{}", std::env::consts::EXE_SUFFIX);
    let mut candidates = Vec::new();
    if let Some(dir) = resources {
        candidates.push(dir.join("bin").join(&name));
    }
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        candidates.push(dir.join("bin").join(&name));
        candidates.push(dir.join(&name));
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// Which daemon answers: its process and when it started, as `"<pid>-<ms>"`
/// — the start the daemon itself reports (`List3`), the one the core stamps
/// what is only true for one daemon with (docs/restauro.md). A daemon that is
/// not the one the window last saw — after a reboot, or after it was
/// restarted — has none of the workspaces the window remembers, whoever
/// started it, and its tab numbers start again from one.
///
/// A daemon from before `List3` cannot say; on Windows its process and the
/// time the system created it stand in (`"<pid>-<FILETIME>"`), enough to tell
/// it from another but not to stamp anything with. `None` where nothing can be
/// said.
pub fn identity() -> Option<String> {
    if let Ok(ServerMsg::Workspaces3(info, _)) = ask(ClientMsg::List3) {
        return Some(format!("{}-{}", info.pid, info.started_ms));
    }
    older_identity()
}

#[cfg(windows)]
fn older_identity() -> Option<String> {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
    use windows_sys::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    let sock = Stream::connect(address()).ok()?;
    let pid = sock.server_process_id().ok()?;
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return None;
    }
    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    let ok = unsafe { GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user) };
    unsafe { CloseHandle(process) };
    if ok == 0 {
        return None;
    }
    let started = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
    Some(format!("{pid}-{started}"))
}

#[cfg(not(windows))]
fn older_identity() -> Option<String> {
    None
}

/// Start the daemon unless it already answers, and wait until it does.
pub fn ensure(resources: Option<&Path>) -> Result<()> {
    if is_running() {
        return Ok(());
    }
    let exe = binary(resources).ok_or_else(|| anyhow!("keepd não encontrado junto do app"))?;
    spawn(&exe, &[]).with_context(|| format!("iniciar {}", exe.display()))?;
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline {
        if is_running() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    match last_failure() {
        Some(reason) => bail!("o keepd não respondeu: {reason}"),
        None => bail!("o keepd não respondeu em {}", address().display()),
    }
}

fn command(exe: &Path) -> std::process::Command {
    let mut cmd = std::process::Command::new(exe);
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    cmd
}

/// Detached from the app's console and job, so it outlives the app.
#[cfg(windows)]
fn spawn(exe: &Path, args: &[&str]) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
    let flags = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP;
    match command(exe).args(args).creation_flags(flags | CREATE_BREAKAWAY_FROM_JOB).spawn() {
        Ok(_) => Ok(()),
        Err(_) => command(exe).args(args).creation_flags(flags).spawn().map(|_| ()),
    }
}

#[cfg(not(windows))]
fn spawn(exe: &Path, args: &[&str]) -> std::io::Result<()> {
    use std::os::unix::process::CommandExt;
    // Its own session: a terminal or a launcher that started the app does
    // not take the daemon with it when it goes.
    unsafe {
        command(exe)
            .args(args)
            .pre_exec(|| {
                libc_setsid();
                Ok(())
            })
            .spawn()
            .map(|_| ())
    }
}

#[cfg(not(windows))]
fn libc_setsid() {
    unsafe extern "C" {
        fn setsid() -> i32;
    }
    unsafe {
        setsid();
    }
}

/// Why the daemon last refused to start, as it wrote it down.
fn last_failure() -> Option<String> {
    let dir = std::env::var("LOCALAPPDATA").ok()?;
    let text = std::fs::read_to_string(Path::new(&dir).join("Keep").join("keepd.log")).ok()?;
    let text = text.trim().to_string();
    (!text.is_empty()).then_some(text)
}

/// One question, one connection, one answer.
fn ask(question: ClientMsg) -> Result<ServerMsg> {
    ask_at(&address(), question)
}

/// The same, of the daemon at `endereco` (a named host's, through `keep host servir`).
fn ask_at(endereco: &Path, question: ClientMsg) -> Result<ServerMsg> {
    let mut sock = Stream::connect(endereco).context("conectar ao keepd")?;
    sock.set_read_timeout(Some(Duration::from_secs(10))).ok();
    question.write(&mut sock)?;
    ServerMsg::read(&mut sock)?.ok_or_else(|| anyhow!("o keepd fechou sem responder"))
}

fn ok_or_error(reply: ServerMsg) -> Result<()> {
    match reply {
        ServerMsg::Ok => Ok(()),
        ServerMsg::Error(e) => bail!(e),
        other => bail!("resposta inesperada: {other:?}"),
    }
}

/// What the interface is told about a tab. The protocol's own type with the
/// names spelled the way the JavaScript side reads them.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Tab {
    pub id: u32,
    pub cols: u16,
    pub rows: u16,
    pub clients: u32,
    pub finished: bool,
    pub title: String,
    pub busy: bool,
    pub split_of: u32,
    pub split_dir: u8,
    pub cwd: String,
    pub last_active: u64,
    pub command: String,
    /// The tab's shell, which names the file Claude Code's status line writes
    /// for it (`status::read`). Zero from a daemon that predates `List3`.
    pub shell_pid: u32,
    /// What the tab said about itself (`keep estado`): a level (0 none, 1
    /// stopped, 2 at work, 3 waiting on someone, 4 done), its text, and since
    /// when in unix milliseconds. Nothing from a daemon that predates `List4`.
    pub state: u8,
    pub state_text: String,
    pub state_since: u64,
    /// Whether the pane floats over its tab, and where (`keep_proto::Float`). In the split, from a daemon that
    /// predates `List5`.
    pub float: Float,
}

/// A pane floating over its tab: 0 in the split, 1 shown, 2 put away as a capsule at the tab's foot; and its frame,
/// left, top, width and height in ten-thousandths of the tab.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Float {
    pub mode: u8,
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
}

impl From<keep_proto::Float> for Float {
    fn from(f: keep_proto::Float) -> Self {
        Float { mode: f.mode, x: f.x, y: f.y, w: f.w, h: f.h }
    }
}

impl From<Float> for keep_proto::Float {
    fn from(f: Float) -> Self {
        keep_proto::Float { mode: f.mode, x: f.x, y: f.y, w: f.w, h: f.h }
    }
}

#[derive(Serialize, Clone, Debug)]
pub struct Workspace {
    pub name: String,
    pub tabs: Vec<Tab>,
    /// The named host it is on, for `host:workspace`; none for this computer's (docs/remoto.md).
    pub host: Option<String>,
}

impl From<TabInfo> for Tab {
    fn from(t: TabInfo) -> Self {
        Tab {
            id: t.id,
            cols: t.cols,
            rows: t.rows,
            clients: t.clients,
            finished: t.finished,
            title: t.title,
            busy: t.busy,
            split_of: t.split_of,
            split_dir: t.split_dir,
            cwd: t.cwd,
            last_active: t.last_active,
            command: t.command,
            shell_pid: t.shell_pid,
            state: t.state,
            state_text: t.state_text,
            state_since: t.state_since,
            float: t.float.into(),
        }
    }
}

impl From<WorkspaceInfo> for Workspace {
    fn from(w: WorkspaceInfo) -> Self {
        Workspace { name: w.name, tabs: w.tabs.into_iter().map(Tab::from).collect(), host: None }
    }
}

/// The tabs, with the shell, the state and the float of each. `List5` carries them all; a daemon from before it —
/// they outlive the apps, so one can be running still — closes the connection on it, and is asked the older
/// questions, `List4` first.
pub fn list() -> Result<Vec<Workspace>> {
    // The named hosts are asked on their own, and the listing carries what they said last.
    refresh_remote();
    let mut list = list_at(&address())?;
    list.extend(remote_workspaces());
    Ok(list)
}

fn list_at(endereco: &Path) -> Result<Vec<Workspace>> {
    let ask = |question| ask_at(endereco, question);
    if let Ok(ServerMsg::Workspaces5(_, list)) = ask(ClientMsg::List5) {
        return Ok(list.into_iter().map(Workspace::from).collect());
    }
    let list = match ask(ClientMsg::List4) {
        Ok(ServerMsg::Workspaces4(_, list)) => list,
        Ok(ServerMsg::Error(e)) => bail!(e),
        _ => match ask(ClientMsg::List3) {
            Ok(ServerMsg::Workspaces3(_, list)) => list,
            Ok(ServerMsg::Error(e)) => bail!(e),
            _ => match ask(ClientMsg::List2)? {
                ServerMsg::Workspaces2(list) | ServerMsg::Workspaces(list) => list,
                ServerMsg::Error(e) => bail!(e),
                other => bail!("resposta inesperada: {other:?}"),
            },
        },
    };
    Ok(list.into_iter().map(Workspace::from).collect())
}

pub fn new_tab(
    workspace: &str,
    cwd: Option<String>,
    cols: u16,
    rows: u16,
    split_of: u32,
    split_dir: u8,
) -> Result<u32> {
    let cwd = cwd.filter(|c| !c.trim().is_empty());
    let (endereco, workspace) = rota(workspace)?;
    match ask_at(&endereco, ClientMsg::NewTab { workspace, cwd, cols, rows, split_of, split_dir })? {
        ServerMsg::TabCreated { tab } => Ok(tab),
        ServerMsg::Error(e) => bail!(e),
        other => bail!("resposta inesperada: {other:?}"),
    }
}

pub fn close_tab(workspace: &str, tab: u32) -> Result<()> {
    let (endereco, workspace) = rota(workspace)?;
    ok_or_error(ask_at(&endereco, ClientMsg::CloseTab { workspace, tab })?)
}

/// Close tabs so that Ctrl+Shift+Alt+T can bring them back for a while (`ClientMsg::CloseLater`): a tab's root and
/// its panes as one, or a lone pane. False when the daemon predates holding — it hangs up on a message it does not
/// know, and nothing was closed: the caller closes for good instead, as before.
pub fn close_later(workspace: &str, tabs: Vec<u32>) -> Result<bool> {
    let (endereco, workspace) = rota(workspace)?;
    let mut sock = Stream::connect(endereco).context("conectar ao keepd")?;
    sock.set_read_timeout(Some(Duration::from_secs(10))).ok();
    ClientMsg::CloseLater { workspace, tabs }.write(&mut sock)?;
    match ServerMsg::read(&mut sock) {
        Ok(Some(ServerMsg::Ok)) => Ok(true),
        Ok(Some(ServerMsg::Error(e))) => bail!(e),
        Ok(Some(other)) => bail!("resposta inesperada: {other:?}"),
        Ok(None) | Err(_) => Ok(false),
    }
}

/// The tabs closed last that the daemon still holds, brought back where they were: their workspace and ids, the root
/// first. None when none is held, or the daemon predates holding.
pub fn reopen() -> Result<Option<(String, Vec<u32>)>> {
    match ask(ClientMsg::Reopen) {
        Ok(ServerMsg::Reopened { workspace, tabs }) => Ok(Some((workspace, tabs))),
        Ok(ServerMsg::Error(_)) | Err(_) => Ok(None),
        Ok(other) => bail!("resposta inesperada: {other:?}"),
    }
}

/// End held tabs now: the groups holding any of `tabs` in `workspace`, every one of `workspace` when `tabs` is empty,
/// every one held when `workspace` is empty too. How many groups ended.
pub fn end_closed(workspace: &str, tabs: Vec<u32>) -> Result<u32> {
    let (endereco, workspace) = if workspace.is_empty() { (address(), String::new()) } else { rota(workspace)? };
    match ask_at(&endereco, ClientMsg::EndClosed { workspace, tabs }) {
        Ok(ServerMsg::ClosedEnded(n)) => Ok(n),
        Ok(ServerMsg::Error(e)) => bail!(e),
        Ok(other) => bail!("resposta inesperada: {other:?}"),
        // A daemon from before holding holds nothing.
        Err(_) => Ok(0),
    }
}

pub fn kill(workspace: &str) -> Result<()> {
    let (endereco, workspace) = rota(workspace)?;
    ok_or_error(ask_at(&endereco, ClientMsg::Kill { workspace })?)
}

pub fn move_tab(workspace: &str, tab: u32, to: &str) -> Result<u32> {
    // A tab moves within one daemon: from a computer to another it would be another shell.
    if remote(workspace).map(|r| r.0) != remote(to).map(|r| r.0) {
        bail!("uma aba não muda de computador");
    }
    let to = remote(to).map(|r| r.1).unwrap_or_else(|| to.to_string());
    let (endereco, workspace) = rota(workspace)?;
    match ask_at(&endereco, ClientMsg::MoveTab { workspace, tab, to })? {
        ServerMsg::TabCreated { tab } => Ok(tab),
        ServerMsg::Error(e) => bail!(e),
        other => bail!("resposta inesperada: {other:?}"),
    }
}

/// Float a pane over its tab, put it away, move it or put it back in the split (`ClientMsg::SetFloat`). False when
/// the daemon predates floating panes: it hangs up on the message and nothing changed. The daemon's refusal (the
/// last pane of a split never floats) is an error.
pub fn set_float(workspace: &str, tab: u32, float: Float) -> Result<bool> {
    let (endereco, workspace) = rota(workspace)?;
    let mut sock = Stream::connect(endereco).context("conectar ao keepd")?;
    sock.set_read_timeout(Some(Duration::from_secs(10))).ok();
    ClientMsg::SetFloat { workspace, tab, float: float.into() }.write(&mut sock)?;
    match ServerMsg::read(&mut sock) {
        Ok(Some(ServerMsg::Ok)) => Ok(true),
        Ok(Some(ServerMsg::Error(e))) => bail!(e),
        Ok(Some(other)) => bail!("resposta inesperada: {other:?}"),
        Ok(None) | Err(_) => Ok(false),
    }
}

pub fn rearrange(workspace: &str, moves: Vec<PaneMove>) -> Result<()> {
    let (endereco, workspace) = rota(workspace)?;
    ok_or_error(ask_at(&endereco, ClientMsg::Rearrange { workspace, moves })?)
}

pub fn preview(workspace: &str, tab: u32) -> Result<String> {
    let (endereco, workspace) = rota(workspace)?;
    match ask_at(&endereco, ClientMsg::Preview { workspace, tab })? {
        ServerMsg::PreviewText(text) => Ok(text),
        ServerMsg::Error(e) => bail!(e),
        other => bail!("resposta inesperada: {other:?}"),
    }
}

/// A tab's screen with its colours, and the grid it is held on. The sequences
/// say where everything goes by rows and columns of that grid — a picture of
/// the screen drawn on another one is a picture of something else — so the size
/// comes with them, asked for in the same breath, rather than from a listing
/// that may be a second old and a window resize behind.
#[derive(Serialize, Clone, Debug)]
pub struct Screen {
    pub cols: u16,
    pub rows: u16,
    pub text: String,
}

/// The same screen as `preview`, with its colours still on it: the sequences
/// the daemon repaints an attaching client with. A daemon that predates the
/// question closes the connection, which the page takes as its cue to ask
/// `preview`.
pub fn preview_vt(workspace: &str, tab: u32) -> Result<Screen> {
    let size = list()?
        .into_iter()
        .find(|w| w.name == workspace)
        .and_then(|w| w.tabs.into_iter().find(|t| t.id == tab))
        .map(|t| (t.cols, t.rows))
        .unwrap_or((80, 24));
    let (endereco, workspace) = rota(workspace)?;
    match ask_at(&endereco, ClientMsg::PreviewVt { workspace, tab })? {
        ServerMsg::PreviewText(text) => Ok(Screen { cols: size.0, rows: size.1, text }),
        ServerMsg::Error(e) => bail!(e),
        other => bail!("resposta inesperada: {other:?}"),
    }
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    pub workspace: String,
    pub tab: u32,
    pub line: u32,
    pub total: u32,
    pub text: String,
    pub match_start: u32,
    pub match_len: u32,
    pub before: Vec<String>,
    pub after: Vec<String>,
}

impl From<SearchHit> for Hit {
    fn from(h: SearchHit) -> Self {
        Hit {
            workspace: h.workspace,
            tab: h.tab,
            line: h.line,
            total: h.total,
            text: h.text,
            match_start: h.match_start,
            match_len: h.match_len,
            before: h.before,
            after: h.after,
        }
    }
}

pub fn search(query: &str, limit: u32, workspace: &str, tab: u32) -> Result<Vec<Hit>> {
    let host = remote(workspace).map(|r| r.0);
    let (endereco, workspace) = if workspace.is_empty() { (address(), String::new()) } else { rota(workspace)? };
    match ask_at(&endereco, ClientMsg::Search { query: query.into(), limit, workspace, tab })? {
        ServerMsg::SearchHits(hits) => Ok(hits
            .into_iter()
            .map(Hit::from)
            .map(|mut h| {
                if let Some(host) = &host {
                    h.workspace = format!("{host}:{}", h.workspace);
                }
                h
            })
            .collect()),
        ServerMsg::Error(e) => bail!(e),
        other => bail!("resposta inesperada: {other:?}"),
    }
}

// ------------------------------------------------------------------ other computers (docs/remoto.md)

/// The named hosts (`keep host add`), as `keep` keeps them: `hosts.json` in `XDG_CONFIG_HOME/keep`, else in
/// `.config/keep` of the user's home. A name ssh would not take as one is left out, as `keep` leaves it.
pub fn host_names() -> Vec<String> {
    let base = std::env::var_os("XDG_CONFIG_HOME").filter(|d| !d.is_empty()).map(PathBuf::from).or_else(|| {
        std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(|h| Path::new(&h).join(".config"))
    });
    let Some(texto) = base.and_then(|b| std::fs::read(b.join("keep").join("hosts.json")).ok()) else {
        return Vec::new();
    };
    let valido =
        |n: &str| !n.is_empty() && !n.starts_with('-') && n.chars().all(|c| c.is_ascii_alphanumeric() || "._@%+-".contains(c));
    serde_json::from_slice::<serde_json::Value>(&texto)
        .ok()
        .and_then(|v| v.get("hosts")?.as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|h| h.get("nome")?.as_str().map(str::to_string))
        .filter(|n| valido(n))
        .collect()
}

/// `host:workspace` of a named host: the host and the workspace there. None for this computer's — one whose name only
/// looks like that, with no host of that name, included.
pub fn remote(workspace: &str) -> Option<(String, String)> {
    let (host, name) = workspace.split_once(':')?;
    host_names().iter().any(|h| h == host).then(|| (host.to_string(), name.to_string()))
}

/// The daemon `workspace` is on and its name there. A host the last listing could not reach is not waited on.
pub fn rota(workspace: &str) -> Result<(PathBuf, String)> {
    let Some((host, name)) = remote(workspace) else { return Ok((address(), workspace.to_string())) };
    if REMOTOS.lock().map_err(|_| anyhow!("estado envenenado"))?.fora.contains(&host) {
        bail!("sem conexão com {host}");
    }
    servindo(&host)?;
    Ok((keep_proto::host_address(&host), name))
}

/// `keep host servir <host>` answering, started when nothing does yet (it ends by itself when idle).
fn servindo(host: &str) -> Result<()> {
    let endereco = keep_proto::host_address(host);
    if Stream::connect(&endereco).is_ok() {
        return Ok(());
    }
    let exe = crate::ia::cli(None).ok_or_else(|| anyhow!("o keep.exe não está junto do app"))?;
    spawn(&exe, &["host", "servir", host]).context("iniciar o keep host servir")?;
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if Stream::connect(&endereco).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    bail!("o keep host servir {host} não respondeu")
}

#[derive(Default)]
struct Remotos {
    /// Each host's last listing, its workspaces named `host:workspace`.
    listas: HashMap<String, Vec<Workspace>>,
    /// The hosts the last question did not reach.
    fora: HashSet<String>,
    perguntando: HashSet<String>,
    /// When each host that does not answer is asked again, and how long it waited last (`pausa`).
    proxima: HashMap<String, (Instant, Duration)>,
    /// The hosts that do not answer because they cannot sign in (`keep host testar`: a password, or a host key).
    sem_entrar: HashSet<String>,
    /// The hosts whose password was just linked (`religar`): asked again at once, and why it fails asked again too.
    religar: HashSet<String>,
    /// The hosts to ask the person a password for (`take_password_asks`).
    pedidos: Vec<PasswordAsk>,
}

static REMOTOS: LazyLock<Mutex<Remotos>> = LazyLock::new(Mutex::default);

/// A named host whose server takes only a password, and the Keep has none for it or the one linked was refused
/// (docs/remoto.md): the page asks the person for it, on the passwords card.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PasswordAsk {
    pub host: String,
    /// The password of the Keep's linked to the host, when one is.
    pub linked: Option<String>,
}

/// How long a host that did not answer waits before it is asked again: from 5 s, doubling to a minute; ten minutes
/// when it cannot sign in, for each look is then a failed login there — servers shut out an address that keeps
/// failing (fail2ban; OpenSSH's own PerSourcePenalties, since 9.8, after about three in a row), the person's own ssh
/// with it. A password linked asks at once (`religar`). The macOS app's `Daemon.pause`.
fn pausa(ultima: Option<Duration>, sem_entrar: bool) -> Duration {
    if sem_entrar {
        return Duration::from_secs(600);
    }
    ultima.map_or(Duration::from_secs(5), |u| (u * 2).min(Duration::from_secs(60)))
}

/// Ask each named host for its listing, each on a thread of its own and one question per host at a time, a host that
/// does not answer only once its wait is over (`pausa`). It keeps its last listing and is marked unreachable; why, the
/// core is asked as it stops answering, and a server that takes only a password is a question for the person.
fn refresh_remote() {
    let nomes = host_names();
    let agora = Instant::now();
    let Ok(mut r) = REMOTOS.lock() else { return };
    r.listas.retain(|h, _| nomes.contains(h));
    r.fora.retain(|h| nomes.contains(h));
    let devidos: Vec<String> = nomes
        .into_iter()
        .filter(|h| !r.perguntando.contains(h) && r.proxima.get(h).is_none_or(|(quando, _)| *quando <= agora))
        .collect();
    r.perguntando.extend(devidos.iter().cloned());
    drop(r);
    for host in devidos {
        std::thread::spawn(move || {
            let lista = list_host(&host);
            let falhou = lista.is_err();
            let Ok(mut r) = REMOTOS.lock() else { return };
            let parou = falhou && (!r.fora.contains(&host) || r.religar.contains(&host));
            r.religar.remove(&host);
            match lista {
                Ok(lista) => {
                    r.listas.insert(host.clone(), lista);
                    r.fora.remove(&host);
                    r.proxima.remove(&host);
                    r.sem_entrar.remove(&host);
                }
                Err(_) => {
                    r.fora.insert(host.clone());
                }
            }
            drop(r);
            let porque = if parou { crate::ia::host_reason(&host) } else { None };
            let Ok(mut r) = REMOTOS.lock() else { return };
            if let Some((erro, ligada)) = porque {
                if erro == "senha" || erro == "chave-do-host" {
                    r.sem_entrar.insert(host.clone());
                } else {
                    r.sem_entrar.remove(&host);
                }
                let pedido = PasswordAsk { host: host.clone(), linked: ligada };
                if erro == "senha" && !r.pedidos.contains(&pedido) {
                    r.pedidos.push(pedido);
                }
            }
            // Linked while this question was on its way: asked again at once.
            if falhou && !r.religar.contains(&host) {
                let espera = pausa(r.proxima.get(&host).map(|p| p.1), r.sem_entrar.contains(&host));
                r.proxima.insert(host.clone(), (Instant::now() + espera, espera));
            }
            r.perguntando.remove(&host);
        });
    }
}

/// The hosts to ask a password for, handed over once.
pub fn take_password_asks() -> Vec<PasswordAsk> {
    REMOTOS.lock().map(|mut r| std::mem::take(&mut r.pedidos)).unwrap_or_default()
}

/// A password was just linked to `host` (`keep host senha`): it is asked again at once, and why it fails, too.
pub fn religar(host: &str) {
    if let Ok(mut r) = REMOTOS.lock() {
        r.religar.insert(host.to_string());
        r.proxima.remove(host);
    }
}

/// A host's workspaces, named `host:workspace`. Its processes are another computer's: no tab of it carries one this
/// app could look up here.
fn list_host(host: &str) -> Result<Vec<Workspace>> {
    servindo(host)?;
    Ok(list_at(&keep_proto::host_address(host))?
        .into_iter()
        .map(|mut w| {
            w.name = format!("{host}:{}", w.name);
            w.host = Some(host.to_string());
            for t in &mut w.tabs {
                t.shell_pid = 0;
            }
            w
        })
        .collect())
}

/// Every host's last listing. The tabs of one the last question did not reach say so on themselves, in the words and
/// the colour of a tab waiting on someone (`keep estado`): `sem conexão com <host>`.
fn remote_workspaces() -> Vec<Workspace> {
    let Ok(r) = REMOTOS.lock() else { return Vec::new() };
    let mut hosts: Vec<&String> = r.listas.keys().collect();
    hosts.sort();
    hosts
        .into_iter()
        .flat_map(|host| {
            let fora = r.fora.contains(host);
            r.listas[host].iter().cloned().map(move |mut w| {
                if fora {
                    for t in &mut w.tabs {
                        t.state = 3;
                        t.state_text = format!("sem conexão com {host}");
                    }
                }
                w
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A host that does not answer is asked again from 5 s, doubling to a minute; one that cannot sign in, every ten
    /// minutes, whatever it waited before — every look at it is a failed login there.
    #[test]
    fn um_host_fora_espera_cada_vez_mais() {
        let mut espera = None;
        let mut vistas = Vec::new();
        for _ in 0..7 {
            let e = pausa(espera, false);
            vistas.push(e.as_secs());
            espera = Some(e);
        }
        assert_eq!(vistas, [5, 10, 20, 40, 60, 60, 60]);
        assert_eq!(pausa(None, true), Duration::from_secs(600));
        assert_eq!(pausa(Some(Duration::from_secs(5)), true), Duration::from_secs(600));
    }
}
