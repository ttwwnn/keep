//! Keep for Windows: the window over the daemon.
//!
//! The daemon (`keepd`) owns every shell; this app shows them. Each command
//! below is one question to the daemon or one attached tab, and the page —
//! sidebar, tab strip, terminals — is in `../src`.

mod atalhos;
// The files of a conversation: the core's (crates/keep-conversa), shared with `keep api chamar arquivos`.
use keep_conversa as chat_files;
mod claude_settings;
mod clipboard;
mod confinement;
mod daemon;
mod deeplink;
mod fonts;
mod glass;
mod ia;
mod links;
mod lua;
mod memory;
mod names;
mod quick;
mod sessions;
mod settings;
mod status;
mod windows;

use std::path::PathBuf;
use std::sync::Arc;

use keep_proto::PaneMove;
use serde::{Deserialize, Serialize};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Manager, State};

use sessions::Sessions;

type Answer<T> = Result<T, String>;

fn text(e: anyhow::Error) -> String {
    format!("{e:#}")
}

fn resources(app: &AppHandle) -> Option<PathBuf> {
    app.path().resource_dir().ok()
}

/// What the page needs to know before it draws anything.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Startup {
    platform: &'static str,
    windows_build: u32,
    home: String,
    /// The login name: what a daemon with nothing in it first names a workspace.
    user: String,
    address: String,
    version: &'static str,
    /// Set by tests: the page runs its scripted check and reports here.
    e2e_report: Option<String>,
    /// Set by tests: the scripted check covers the AI layer too, against a
    /// stand-in core ("falso") or the real one ("real").
    e2e_ia: Option<String>,
    /// Whether this window was made transparent: the translucent ground (glass.rs) only shows in one that was.
    window_transparent: bool,
}

#[tauri::command]
fn startup(app: AppHandle, window: tauri::Window) -> Startup {
    Startup {
        platform: std::env::consts::OS,
        windows_build: settings::windows_build(),
        home: std::env::var("USERPROFILE")
            .or_else(|_| std::env::var("HOME"))
            .unwrap_or_default(),
        user: std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_default(),
        address: daemon::address().display().to_string(),
        version: env!("CARGO_PKG_VERSION"),
        e2e_report: std::env::var("KEEP_E2E_REPORT").ok(),
        e2e_ia: std::env::var("KEEP_E2E_IA").ok().filter(|v| !v.is_empty()),
        window_transparent: app.state::<glass::Glass>().is_transparent(window.label()),
    }
}

/// Several windows may ask at once; the daemon is started by one of them, and the others find it up.
static STARTING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Make sure the daemon runs. Started here when it does not — the first
/// launch after a reboot — and from then on it belongs to nobody.
#[tauri::command]
async fn ensure_daemon(app: AppHandle) -> Answer<()> {
    let dir = resources(&app);
    tauri::async_runtime::spawn_blocking(move || {
        let _one = STARTING.lock().unwrap_or_else(|e| e.into_inner());
        daemon::ensure(dir.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(text)
}

/// Which daemon is answering; see `daemon::identity`.
#[tauri::command]
async fn daemon_identity() -> Answer<Option<String>> {
    tauri::async_runtime::spawn_blocking(daemon::identity).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn list() -> Answer<Vec<daemon::Workspace>> {
    tauri::async_runtime::spawn_blocking(daemon::list).await.map_err(|e| e.to_string())?.map_err(text)
}

#[tauri::command]
async fn new_tab(
    app: AppHandle,
    workspace: String,
    cwd: Option<String>,
    cols: u16,
    rows: u16,
    split_of: Option<u32>,
    split_dir: Option<u8>,
) -> Answer<u32> {
    let made = tauri::async_runtime::spawn_blocking(move || {
        daemon::new_tab(&workspace, cwd, cols, rows, split_of.unwrap_or(0), split_dir.unwrap_or(0))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(text);
    windows::daemon_changed(&app);
    made
}

#[tauri::command]
async fn close_tab(app: AppHandle, workspace: String, tab: u32) -> Answer<()> {
    let closed = tauri::async_runtime::spawn_blocking(move || daemon::close_tab(&workspace, tab))
        .await
        .map_err(|e| e.to_string())?
        .map_err(text);
    windows::daemon_changed(&app);
    closed
}

/// Close a tab (its root and panes) or a pane so that it can be reopened for a while; false when the daemon predates
/// that and nothing closed (`daemon::close_later`).
#[tauri::command]
async fn close_later(app: AppHandle, workspace: String, tabs: Vec<u32>) -> Answer<bool> {
    let held = tauri::async_runtime::spawn_blocking(move || daemon::close_later(&workspace, tabs))
        .await
        .map_err(|e| e.to_string())?
        .map_err(text);
    windows::daemon_changed(&app);
    held
}

/// The tabs closed last that the daemon still holds, back where they were: `[workspace, ids]`, or null.
#[tauri::command]
async fn reopen_tab(app: AppHandle) -> Answer<Option<(String, Vec<u32>)>> {
    let back = tauri::async_runtime::spawn_blocking(daemon::reopen)
        .await
        .map_err(|e| e.to_string())?
        .map_err(text);
    windows::daemon_changed(&app);
    back
}

/// End held tabs now (`daemon::end_closed`): how many groups ended.
#[tauri::command]
async fn end_closed(workspace: String, tabs: Vec<u32>) -> Answer<u32> {
    tauri::async_runtime::spawn_blocking(move || daemon::end_closed(&workspace, tabs))
        .await
        .map_err(|e| e.to_string())?
        .map_err(text)
}

#[tauri::command]
async fn kill_workspace(app: AppHandle, workspace: String) -> Answer<()> {
    let killed = tauri::async_runtime::spawn_blocking(move || daemon::kill(&workspace))
        .await
        .map_err(|e| e.to_string())?
        .map_err(text);
    windows::daemon_changed(&app);
    killed
}

#[tauri::command]
async fn move_tab(app: AppHandle, workspace: String, tab: u32, to: String) -> Answer<u32> {
    let moved = tauri::async_runtime::spawn_blocking(move || daemon::move_tab(&workspace, tab, &to))
        .await
        .map_err(|e| e.to_string())?
        .map_err(text);
    windows::daemon_changed(&app);
    moved
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Move {
    tab: u32,
    split_of: u32,
    split_dir: u8,
}

#[tauri::command]
async fn rearrange(app: AppHandle, workspace: String, moves: Vec<Move>) -> Answer<()> {
    let moves: Vec<PaneMove> =
        moves.into_iter().map(|m| PaneMove { tab: m.tab, split_of: m.split_of, split_dir: m.split_dir }).collect();
    let done = tauri::async_runtime::spawn_blocking(move || daemon::rearrange(&workspace, moves))
        .await
        .map_err(|e| e.to_string())?
        .map_err(text);
    windows::daemon_changed(&app);
    done
}

/// Float a pane, put it away, move it or put it back in the split; false from a daemon that predates floating panes.
#[tauri::command]
async fn set_float(app: AppHandle, workspace: String, tab: u32, float: daemon::Float) -> Answer<bool> {
    let done = tauri::async_runtime::spawn_blocking(move || daemon::set_float(&workspace, tab, float))
        .await
        .map_err(|e| e.to_string())?
        .map_err(text);
    windows::daemon_changed(&app);
    done
}

#[tauri::command]
async fn preview(workspace: String, tab: u32) -> Answer<String> {
    tauri::async_runtime::spawn_blocking(move || daemon::preview(&workspace, tab))
        .await
        .map_err(|e| e.to_string())?
        .map_err(text)
}

/// A tab's screen with its colours (the sequences the daemon repaints with),
/// and the grid it is held on.
#[tauri::command]
async fn preview_vt(workspace: String, tab: u32) -> Answer<daemon::Screen> {
    tauri::async_runtime::spawn_blocking(move || daemon::preview_vt(&workspace, tab))
        .await
        .map_err(|e| e.to_string())?
        .map_err(text)
}

/// The folders the person goes to, from zoxide; none where it is not installed.
#[tauri::command]
async fn directories() -> Answer<Vec<String>> {
    tauri::async_runtime::spawn_blocking(keep_conversa::zoxide::directories).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn search(query: String, limit: u32, workspace: Option<String>, tab: Option<u32>) -> Answer<Vec<daemon::Hit>> {
    tauri::async_runtime::spawn_blocking(move || {
        daemon::search(&query, limit, workspace.as_deref().unwrap_or(""), tab.unwrap_or(0))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(text)
}

/// Attach to a tab. What it writes arrives on `channel` (see `sessions::kind`);
/// the returned handle is for `input`, `resize` and `detach`.
#[tauri::command]
fn attach(
    sessions: State<'_, Arc<Sessions>>,
    window: tauri::Window,
    workspace: String,
    tab: u32,
    cols: u16,
    rows: u16,
    ground: Option<String>,
    channel: Channel<InvokeResponseBody>,
) -> Answer<u64> {
    sessions.inner().attach(window.label().to_string(), workspace, tab, cols, rows, ground, channel).map_err(text)
}

#[tauri::command]
fn input(sessions: State<'_, Arc<Sessions>>, handle: u64, data: String) -> Answer<()> {
    sessions.input(handle, data.as_bytes()).map_err(text)
}

/// Input that is bytes rather than text: mouse reports in the X10 encoding.
#[tauri::command]
fn input_bytes(sessions: State<'_, Arc<Sessions>>, handle: u64, data: Vec<u8>) -> Answer<()> {
    sessions.input(handle, &data).map_err(text)
}

#[tauri::command]
fn resize(sessions: State<'_, Arc<Sessions>>, handle: u64, cols: u16, rows: u16) -> Answer<()> {
    sessions.resize(handle, cols, rows).map_err(text)
}

#[tauri::command]
fn detach(sessions: State<'_, Arc<Sessions>>, handle: u64) {
    sessions.detach(handle);
}

/// What reading the state found wrong when the app opened, once: an
/// unreadable file, and what was done about it.
#[tauri::command]
fn state_warning() -> Option<String> {
    settings::take_warning()
}

#[derive(Serialize)]
struct ShellChoice {
    chosen: String,
    available: Vec<settings::Shell>,
}

#[tauri::command]
fn shells() -> ShellChoice {
    ShellChoice { chosen: settings::chosen_shell(), available: settings::shells() }
}

#[tauri::command]
fn choose_shell(command: String) -> Answer<()> {
    settings::choose_shell(&command).map_err(text)
}

/// The font families installed here, for the settings' list of faces: each
/// the names a family goes by, best first; the page keeps the monospaced ones.
/// See `fonts`.
#[tauri::command]
async fn installed_fonts() -> Answer<Vec<Vec<String>>> {
    tauri::async_runtime::spawn_blocking(fonts::installed_families).await.map_err(|e| e.to_string())
}

/// How the windows hear of config.lua (lua.rs): every one of them, each change.
fn lua_avisa(app: &AppHandle) -> lua::Avisa {
    let app = app.clone();
    Arc::new(move |estado| {
        use tauri::Emitter;
        let _ = app.emit(lua::EVENT, estado);
    })
}

/// Start reading config.lua, and its runner: asked by the window that leads once the tabs of a restart are back.
#[tauri::command]
fn lua_comecar(app: AppHandle, lua: State<Arc<lua::Lua>>) {
    if !lua::roda() {
        return;
    }
    let resources = resources(&app);
    let nucleo: lua::Nucleo = Arc::new(move || ia::core_command(resources.as_deref(), &daemon::address()));
    lua::comecar(Arc::clone(&lua), nucleo, lua_avisa(&app));
}

#[tauri::command]
fn lua_estado(lua: State<Arc<lua::Lua>>) -> lua::Estado {
    lua.estado()
}

/// The footer's ×: the line away, in every window, until something else is wrong.
#[tauri::command]
fn lua_dispensar(app: AppHandle, lua: State<Arc<lua::Lua>>, linha: String) {
    lua.dispensar(&lua_avisa(&app), linha);
}

/// What of the terminal's look is the file's now, kept for the next reading.
#[tauri::command]
fn lua_aplicado(lua: State<Arc<lua::Lua>>, look: lua::Look) {
    lua.guardar_aplicado(look);
}

/// Whether the core is here to ask about AI accounts and worktrees.
/// The computer's memory in use; none where it cannot be read.
#[tauri::command]
fn memory_now() -> Option<memory::Memory> {
    memory::now()
}

#[tauri::command]
fn memory_monitor() {
    memory::open_monitor();
}

#[tauri::command]
fn ia_info(app: AppHandle) -> ia::Info {
    ia::info(resources(&app).as_deref())
}

/// One question to the core (`keep ia …`, `keep worktrees …`), answered with
/// what it printed; see `ia`.
#[tauri::command]
async fn ia(app: AppHandle, args: Vec<String>) -> Answer<serde_json::Value> {
    let dir = resources(&app);
    tauri::async_runtime::spawn_blocking(move || ia::ask(dir.as_deref(), &daemon::address(), &args))
        .await
        .map_err(|e| e.to_string())?
}

/// Keep a password for the AI (the key at the top of the window): it goes to the core on standard input.
#[tauri::command]
async fn ia_save_password(
    app: AppHandle,
    name: String,
    editing: Option<String>,
    password: String,
) -> Answer<serde_json::Value> {
    let dir = resources(&app);
    tauri::async_runtime::spawn_blocking(move || {
        ia::save_password(dir.as_deref(), &daemon::address(), &name, editing.as_deref(), &password)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Keep an e-mail account for the AI (the envelope at the top of the window): it goes to the core, its password with
/// it, on standard input.
#[tauri::command]
async fn ia_save_email(app: AppHandle, account: serde_json::Value, editing: Option<String>) -> Answer<serde_json::Value> {
    let dir = resources(&app);
    tauri::async_runtime::spawn_blocking(move || {
        ia::save_email(dir.as_deref(), &daemon::address(), &account, editing.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Link a password kept for the AI to a named host whose server takes only a password (`keep host senha`,
/// docs/remoto.md), and ask the host again at once.
#[tauri::command]
async fn link_host_password(app: AppHandle, host: String, name: String) -> Answer<serde_json::Value> {
    let dir = resources(&app);
    tauri::async_runtime::spawn_blocking(move || {
        let answer = ia::link_host_password(dir.as_deref(), &daemon::address(), &host, &name)?;
        if answer.get("_saida").and_then(serde_json::Value::as_i64) == Some(0) {
            daemon::religar(&host);
        }
        Ok(answer)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The named hosts whose server takes only a password the Keep has none for, or that refused the one linked: the
/// page asks the person, once each (docs/remoto.md).
#[tauri::command]
fn host_password_asks() -> Vec<daemon::PasswordAsk> {
    daemon::take_password_asks()
}

/// The login files as they stand, to notice a new one without the network.
#[tauri::command]
async fn ia_signature() -> Answer<String> {
    tauri::async_runtime::spawn_blocking(ia::signature).await.map_err(|e| e.to_string())
}

/// Send the worktrees a closed tab left to the Recycle Bin; what did not go.
#[tauri::command]
async fn ia_trash(app: AppHandle, items: Vec<ia::Going>, pids: Vec<u32>) -> Answer<Vec<String>> {
    let dir = resources(&app);
    tauri::async_runtime::spawn_blocking(move || ia::trash(dir.as_deref(), &daemon::address(), items, pids))
        .await
        .map_err(|e| e.to_string())
}

/// The worktrees of tabs that closed without the question, to the Recycle
/// Bin by the core's say; what did not go.
#[tauri::command]
async fn ia_sweep(app: AppHandle) -> Answer<Vec<String>> {
    let dir = resources(&app);
    tauri::async_runtime::spawn_blocking(move || ia::sweep(dir.as_deref(), &daemon::address()))
        .await
        .map_err(|e| e.to_string())
}

/// What Claude Code's status line saved for each of these shells (the model
/// and the effort it runs with): the JSON text, by shell pid; see `status`.
#[tauri::command]
async fn claude_statuses(shells: Vec<u32>) -> Answer<std::collections::HashMap<u32, String>> {
    tauri::async_runtime::spawn_blocking(move || {
        status::directory(|name| std::env::var(name).ok())
            .map(|dir| status::read(&dir, &shells))
            .unwrap_or_default()
    })
    .await
    .map_err(|e| e.to_string())
}

/// Claude Code's settings file as it stands, and the status line script this
/// app carries: what the page needs to set the status line up and to put
/// back a default `/model <id>` saved; see `claude_settings`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ClaudeSettings {
    path: String,
    /// The file's text; `None` when there is no file.
    text: Option<String>,
    /// Whether Claude Code's folder is there: where it is not, Claude Code
    /// has not run here, and no file is made for it.
    folder: bool,
    /// The `keep-statusline.ps1` installed with the app, when it is there.
    script: Option<String>,
    /// The core's command line (`keep.exe`), which the account hook runs.
    keep: Option<String>,
}

#[tauri::command]
async fn claude_settings(app: AppHandle) -> Answer<ClaudeSettings> {
    let resources = resources(&app);
    tauri::async_runtime::spawn_blocking(move || {
        let dir = claude_settings::directory(|name| std::env::var(name).ok())
            .ok_or_else(|| "sem pasta do usuário".to_string())?;
        let path = dir.join("settings.json");
        let text = claude_settings::read(&path).map_err(crate::text)?;
        let keep = ia::cli(resources.as_deref()).map(|p| claude_settings::plain(&p));
        let script = resources
            .map(|r| r.join("keep-statusline.ps1"))
            .filter(|p| p.is_file())
            .map(|p| claude_settings::plain(&p));
        Ok(ClaudeSettings { path: claude_settings::plain(&path), text, folder: dir.is_dir(), script, keep })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Write Claude Code's settings file, if it still holds what the page read
/// (`expected`; `None` for no file). False when it changed meanwhile.
#[tauri::command]
async fn write_claude_settings(expected: Option<String>, text: String) -> Answer<bool> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = claude_settings::directory(|name| std::env::var(name).ok())
            .ok_or_else(|| "sem pasta do usuário".to_string())?;
        claude_settings::replace(&dir.join("settings.json"), expected.as_deref(), &text).map_err(crate::text)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Codex's model cache, when it is not the version the page has.
#[derive(Serialize)]
struct CodexModels {
    /// Which version is there; `None` when there is no cache.
    stamp: Option<String>,
    /// Its text, when the version changed.
    text: Option<String>,
}

#[tauri::command]
async fn codex_models(known: Option<String>) -> Answer<CodexModels> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(path) = status::codex_cache(|name| std::env::var(name).ok()) else {
            return CodexModels { stamp: None, text: None };
        };
        let (stamp, text) = status::if_changed(&path, known.as_deref());
        CodexModels { stamp, text }
    })
    .await
    .map_err(|e| e.to_string())
}

/// The names file the core shares with the window, when it is not the version
/// `known`; see `names`.
#[derive(Serialize)]
struct Names {
    /// Which version is there; `None` when there is no file.
    stamp: Option<String>,
    /// Its text, when the version changed.
    text: Option<String>,
}

#[tauri::command]
async fn names_read(known: Option<String>) -> Answer<Names> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(path) = names::file() else { return Names { stamp: None, text: None } };
        let (stamp, text) = names::read(&path, known.as_deref());
        Names { stamp, text }
    })
    .await
    .map_err(|e| e.to_string())
}

/// Write the names file; the stamp of what was written.
#[tauri::command]
async fn names_write(text: String) -> Answer<Option<String>> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = names::file().ok_or_else(|| "sem pasta do Keep".to_string())?;
        names::write(&path, &text).map_err(crate::text)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The keys the person gave the palette's commands (`atalhos`), when the file
/// is not the version `known`: the same answer as the names file's.
#[tauri::command]
async fn atalhos_read(known: Option<String>) -> Answer<Names> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(path) = atalhos::file() else { return Names { stamp: None, text: None } };
        let (stamp, text) = atalhos::read(&path, known.as_deref());
        Names { stamp, text }
    })
    .await
    .map_err(|e| e.to_string())
}

/// Write atalhos.json whole; the stamp of what was written.
#[tauri::command]
async fn atalhos_write(text: String) -> Answer<Option<String>> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = atalhos::file().ok_or_else(|| "sem pasta para o atalhos.json".to_string())?;
        atalhos::write(&path, &text).map_err(crate::text)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// A line for the app's log (`settings::log_file`): what the page did that
/// nobody sees, such as a status line left alone or a picker backed out of.
#[tauri::command]
async fn app_log(line: String) {
    let _ = tauri::async_runtime::spawn_blocking(move || settings::log(&line)).await;
}

/// For the scripted check: whether a path is still there.
#[tauri::command]
fn path_exists(path: String) -> bool {
    std::path::Path::new(&path).exists()
}

/// The files of the Claude Code conversation whose transcript this is, for the panel beside it, and the
/// Downloads folder; only what the transcript gained since the last read is read (`chat_files`).
#[tauri::command]
async fn chat_files(
    readers: State<'_, chat_files::Readers>,
    transcript: String,
    session: String,
) -> Answer<chat_files::Files> {
    // The page names the transcript from the status line's file; a session id names folders here.
    if !chat_files::valid_session(&session)
        || !transcript.to_ascii_lowercase().ends_with(".jsonl")
        || links::is_network_path(&transcript)
    {
        return Err("conversa que o Keep não lê".into());
    }
    let reader = readers.reader(&transcript, &session);
    tauri::async_runtime::spawn_blocking(move || reader.lock().unwrap_or_else(|e| e.into_inner()).read())
        .await
        .map_err(|e| e.to_string())
}

/// The rollout and the id of the Codex conversation its status line names, for the files panel: found once by the
/// page, then read by `chat_files` like a Claude Code transcript (`chat_files::codex_source`).
#[tauri::command]
async fn codex_chat(thread: String) -> Answer<Option<(String, String)>> {
    tauri::async_runtime::spawn_blocking(move || chat_files::codex_source(&thread, &chat_files::codex_home()))
        .await
        .map_err(|e| e.to_string())
}

/// The folders of the files of the Codex conversation its status line names: where a bare file name Codex printed is
/// looked for (links.ts). Empty while Codex has not named the conversation.
#[tauri::command]
async fn codex_folders(readers: State<'_, chat_files::Readers>, thread: String) -> Answer<Vec<String>> {
    let found = tauri::async_runtime::spawn_blocking(move || chat_files::codex_source(&thread, &chat_files::codex_home()))
        .await
        .map_err(|e| e.to_string())?;
    let Some((transcript, session)) = found else { return Ok(Vec::new()) };
    let reader = readers.reader(&transcript, &session);
    tauri::async_runtime::spawn_blocking(move || reader.lock().unwrap_or_else(|e| e.into_inner()).folders())
        .await
        .map_err(|e| e.to_string())
}

/// For each group of spellings of one path the terminal printed, the first
/// that exists; see `links`.
#[tauri::command]
async fn find_paths(groups: Vec<Vec<String>>) -> Answer<Vec<Option<links::Hit>>> {
    tauri::async_runtime::spawn_blocking(move || links::find(groups)).await.map_err(|e| e.to_string())
}

/// Open a file or folder the terminal printed, with what the system opens it with.
#[tauri::command]
async fn open_path(path: String) -> Answer<()> {
    tauri::async_runtime::spawn_blocking(move || links::open(&path)).await.map_err(|e| e.to_string())?
}

/// Show a file the terminal printed in the file manager, selected.
#[tauri::command]
async fn reveal_path(path: String) -> Answer<()> {
    tauri::async_runtime::spawn_blocking(move || links::reveal(&path)).await.map_err(|e| e.to_string())?
}

/// Open an address the terminal printed: a page, a mail or a phone link.
#[tauri::command]
async fn open_url(url: String) -> Answer<()> {
    tauri::async_runtime::spawn_blocking(move || links::open_url(&url)).await.map_err(|e| e.to_string())?
}

/// For the scripted check: have the test photograph the screen now, as
/// `<name>.png` beside the report, and wait until it has.
#[tauri::command]
async fn e2e_shot(name: String) -> Answer<()> {
    let report = std::env::var("KEEP_E2E_REPORT").map_err(|_| "sem KEEP_E2E_REPORT".to_string())?;
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(format!("nome de tela inválido: {name}"));
    }
    tauri::async_runtime::spawn_blocking(move || {
        let dir = std::path::Path::new(&report).parent().map(|d| d.join("telas")).unwrap_or_default();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let picture = dir.join(format!("{name}.png"));
        let _ = std::fs::remove_file(&picture);
        std::fs::write(dir.join(format!("{name}.pedido")), b"").map_err(|e| e.to_string())?;
        let until = std::time::Instant::now() + std::time::Duration::from_secs(15);
        while std::time::Instant::now() < until {
            if picture.is_file() {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        Err(format!("a tela {name} não foi fotografada em 15 s"))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// For the scripted check: what the stand-in core answers about the tabs.
#[tauri::command]
fn e2e_fake(state: serde_json::Value) -> Answer<()> {
    let path = std::env::var("KEEP_E2E_FAKE_STATE").map_err(|_| "sem KEEP_E2E_FAKE_STATE".to_string())?;
    let mut current: serde_json::Value = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    if let (Some(into), Some(from)) = (current.as_object_mut(), state.as_object()) {
        for (k, v) in from {
            into.insert(k.clone(), v.clone());
        }
    }
    std::fs::write(&path, serde_json::to_vec_pretty(&current).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

/// Where a scripted run writes what it found, for the test that started it.
#[tauri::command]
fn e2e_report(report: String) -> Answer<()> {
    let path = std::env::var("KEEP_E2E_REPORT").map_err(|_| "sem KEEP_E2E_REPORT".to_string())?;
    std::fs::write(path, report).map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // An app opened again waits for the one it replaces, before the single-instance guard looks for it.
    glass::wait_for_predecessor();
    let sessions = Arc::new(Sessions::default());
    let on_exit = Arc::clone(&sessions);
    tauri::Builder::default()
        // A second launch brings the window that is already open forward,
        // rather than a second viewer of the same daemon. One made by a claude-cli:// link
        // (deeplink.rs) also asks for its tab.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if let Some(link) = deeplink::link_in(&args) {
                deeplink::open(app, resources(app), link);
            }
            windows::show_front(app)
        }))
        .plugin(
            tauri_plugin_window_state::Builder::new()
                // The first window's size and place. The others' are kept with their records (windows.rs), and the
                // drop-down terminal is placed by quick.rs at every showing, never where it was left.
                .with_filter(|label| label == "main")
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::SIZE
                        | tauri_plugin_window_state::StateFlags::POSITION
                        | tauri_plugin_window_state::StateFlags::MAXIMIZED,
                )
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_notification::init())
        // Ctrl+` from anywhere: the drop-down terminal (quick.rs).
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(sessions)
        .manage(windows::Hub::default())
        .manage(quick::Quick::default())
        .manage(glass::Glass::default())
        .manage(chat_files::Readers::default())
        .manage(Arc::new(lua::Lua::default()))
        .setup(|app| {
            // Awake for the whole run, on this (the main) thread: no idle sleep with the screen locked (docs/restauro.md).
            #[cfg(windows)]
            unsafe {
                use windows_sys::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED};
                SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED);
            }
            windows::start(app.handle());
            quick::setup(app.handle());
            // The first window is made here and not by the configuration: whether it is transparent depends on the state.
            glass::open_main(app.handle())?;
            // A link that started the app: its tab is asked for as soon as the app is up.
            let launch: Vec<String> = std::env::args().collect();
            if let Some(link) = deeplink::link_in(&launch) {
                deeplink::open(app.handle(), resources(app.handle()), link);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // A window that is gone lets go of the tabs it was showing.
            if let tauri::WindowEvent::Destroyed = event {
                window.state::<Arc<Sessions>>().detach_window(window.label());
            }
            windows::on_window_event(window, event);
        })
        .on_window_event(quick::on_window_event)
        .invoke_handler(tauri::generate_handler![
            startup,
            ensure_daemon,
            daemon_identity,
            list,
            new_tab,
            close_tab,
            close_later,
            reopen_tab,
            end_closed,
            kill_workspace,
            move_tab,
            rearrange,
            set_float,
            preview,
            preview_vt,
            directories,
            search,
            attach,
            input,
            input_bytes,
            resize,
            detach,
            windows::window_boot,
            windows::window_sync,
            windows::window_open,
            windows::window_under,
            windows::window_show,
            state_warning,
            shells,
            choose_shell,
            installed_fonts,
            lua_comecar,
            lua_estado,
            lua_dispensar,
            lua_aplicado,
            ia_info,
            memory_now,
            memory_monitor,
            ia,
            ia_save_password,
            ia_save_email,
            link_host_password,
            host_password_asks,
            ia_signature,
            ia_trash,
            ia_sweep,
            claude_statuses,
            claude_settings,
            write_claude_settings,
            codex_models,
            names_read,
            names_write,
            atalhos_read,
            atalhos_write,
            app_log,
            confinement::confinement_all,
            confinement::confinement_set,
            quick::quick_toggle,
            quick::quick_status,
            quick::quick_set_shortcut,
            quick::quick_ready,
            quick::quick_look,
            glass::glass_apply,
            glass::glass_status,
            glass::restart_app,
            path_exists,
            find_paths,
            chat_files,
            codex_chat,
            codex_folders,
            clipboard::clipboard_files,
            open_path,
            reveal_path,
            open_url,
            e2e_shot,
            e2e_fake,
            e2e_report,
        ])
        .build(tauri::generate_context!())
        .expect("erro ao iniciar o Keep")
        .run(move |app, event| match event {
            // Worktrees on their way to the Recycle Bin: the window may go,
            // the app waits for them. A folder half dealt with and nobody
            // told is worse than a process that lingers a few seconds.
            tauri::RunEvent::ExitRequested { api, .. } if ia::trashing() > 0 => {
                // The windows closing on the way out put nothing away.
                windows::leave(app);
                api.prevent_exit();
                let app = app.clone();
                std::thread::spawn(move || {
                    let until = std::time::Instant::now() + std::time::Duration::from_secs(180);
                    while ia::trashing() > 0 && std::time::Instant::now() < until {
                        std::thread::sleep(std::time::Duration::from_millis(200));
                    }
                    app.exit(0);
                });
            }
            tauri::RunEvent::ExitRequested { .. } => windows::leave(app),
            // Leaving lets go of every tab and nothing more: the shells are
            // the daemon's, and they keep running.
            tauri::RunEvent::Exit => {
                windows::leave(app);
                on_exit.detach_all();
            }
            // The panel, kept hidden between uses, would keep the app alive once the other windows are gone.
            tauri::RunEvent::WindowEvent { .. } => quick::on_run_event(app, &event),
            _ => {}
        });
}
