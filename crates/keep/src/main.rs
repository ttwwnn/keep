//! keep — persistent terminal workspaces.

#[cfg(unix)]
mod adicionar;
mod api;
mod attach;
#[cfg(target_os = "macos")]
mod cede;
mod celular;
mod controle;
#[cfg(windows)]
mod console;
#[cfg(unix)]
mod keeper;
mod lua;
#[cfg(unix)]
mod parear;
mod picker;
mod remoto;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use keep_proto::{ClientMsg, ServerMsg, TAB_ANY, WorkspaceInfo};

/// How to reach a daemon: a new connection each time it is called, to this computer's socket or, through ssh, to
/// another computer's (`remoto`).
type Conecta<'a> = &'a dyn Fn() -> std::io::Result<keep_proto::net::Stream>;

fn main() {
    if let Err(e) = run() {
        eprintln!("keep: {e:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Run by ssh as its SSH_ASKPASS, for a host that signs in with a password kept in the Keep (`remoto::askpass`):
    // the argument is ssh's question, never a workspace.
    if let Some(senha) = std::env::var(remoto::ASKPASS).ok().filter(|s| !s.is_empty()) {
        std::process::exit(remoto::askpass(&senha, args.first().map(String::as_str)));
    }
    // Chamado como ~/Applications/Ghostty.app (keep links): um link claude-cli:// para uma aba do Keep.
    if keep_restauro::links::e_o_desvio() {
        std::process::exit(keep_restauro::links::desvio(&args));
    }
    let socket = keep_proto::socket_path();
    let local = || keep_proto::net::connect(&socket);

    match args.first().map(String::as_str) {
        None => {
            ensure_daemon(&socket)?;

            // An embedder (the macOS app) launches this with no arguments and
            // leaves the target in the working directory. Read it exactly
            // once: the read consumes the file.
            if let Some(target) = embedded_target() {
                // A tab of a named host, opened by an app: attached there, and made again when it drops. Never kept
                // by this client when the surface goes (`keeper`): the relay lives in this process.
                #[cfg(unix)]
                if let Some((host, ws)) = remoto::alvo(&target.workspace).filter(|(h, _)| remoto::e_host_nomeado(h)) {
                    let destino = remoto::destino(host);
                    let options = attach::Options { mirror: None, take: None, ..target.options };
                    let conecta = || remoto::conecta_refazendo(&destino);
                    return enter(&conecta, ws, Some(host), target.tab, target.watching, options);
                }
                return enter(&local, &target.workspace, None, target.tab, target.watching, target.options);
            }

            let workspaces = list(&local)?;
            match picker::pick(&workspaces)? {
                picker::Choice::Workspace(name) | picker::Choice::New(name) => {
                    enter(&local, &name, None, TAB_ANY, None, attach::Options::default())
                }
                picker::Choice::Cancelled => Ok(()),
            }
        }
        // Another computer's list, screens, keys, waits, panes, tabs and their states, made there (docs/remoto.md).
        Some(
            comando @ ("ls" | "list" | "ver" | "enviar" | "esperar" | "rodar" | "dividir" | "quem" | "aba" | "workspace" | "api"
            | "estado"),
        ) if remoto::tem_host(&args[1..]) =>
        {
            std::process::exit(no_host(comando, &args[1..]))
        }
        // The named hosts, and putting the Keep on one.
        Some("host") => std::process::exit(remoto::host_cli(&args[1..])),
        // Files to and from another computer, its ports here and these there, and opening here what it asks to.
        Some("cp") => std::process::exit(remoto::cp(&args[1..])),
        Some("encaminhar") => std::process::exit(remoto::encaminhar(&args[1..])),
        #[cfg(unix)]
        Some("abrir") => std::process::exit(remoto::abrir(&args[1..])),
        // The list again each time what a phone watching for notices reads in it changes (docs/android.md, "Avisos").
        Some("ls" | "list") if args[1..].iter().any(|a| a == "--json") && args[1..].iter().any(|a| a == "--seguir") => {
            std::process::exit(controle::seguir())
        }
        // In JSON, for a script: the daemon is asked, never started. Each is a method of `api`, read from the
        // command line by the method's own schema.
        Some("ls" | "list") if args[1..].iter().any(|a| a == "--json") => std::process::exit(api::cli("ls", &args[1..])),
        Some(comando @ ("ver" | "enviar" | "esperar" | "estado" | "dividir" | "rodar" | "quem" | "caminhos" | "pastas")) => {
            std::process::exit(api::cli(comando, &args[1..]))
        }
        Some("aba") => std::process::exit(api::aba(&args[1..])),
        Some("workspace") => std::process::exit(api::workspace(&args[1..])),
        Some("api") => std::process::exit(api::api(&args[1..])),
        Some("ls" | "list") => {
            ensure_daemon(&socket)?;
            print_list(&list(&local)?);
            Ok(())
        }
        // Run by ssh on a server, for a client elsewhere: this computer's daemon on stdin and stdout (`remoto`). Typed
        // in a terminal, it is a workspace by that name.
        Some("ponte") if !std::io::IsTerminal::is_terminal(&std::io::stdin()) => {
            std::process::exit(remoto::ponte(&args[1..]))
        }
        Some("new") => {
            let name = args.get(1).context("usage: keep new <workspace>")?;
            ensure_daemon(&socket)?;
            let mut sock = keep_proto::net::connect(socket.as_ref())?;
            ClientMsg::NewTab {
                workspace: name.clone(),
                // Where it is run from. `keep <name>` has always opened a
                // workspace in the directory you were standing in; `keep new`
                // put its tab in the home directory instead, which is not a
                // second way of saying the same thing — it is the one thing
                // nobody wants after typing the command inside a project.
                cwd: std::env::current_dir().ok().map(|p| p.display().to_string()),
                cols: 80,
                rows: 24,
                split_of: TAB_ANY,
                split_dir: keep_proto::SPLIT_NONE,
            }
            .write(&mut sock)?;
            match ServerMsg::read(&mut sock)? {
                Some(ServerMsg::TabCreated { tab }) => {
                    println!("{name}: opened tab {tab}");
                    Ok(())
                }
                Some(ServerMsg::Error(e)) => anyhow::bail!(e),
                _ => anyhow::bail!("unexpected reply"),
            }
        }
        Some("kill") => {
            let name = args.get(1).context("usage: keep kill <name>")?;
            ensure_daemon(&socket)?;
            let mut sock = keep_proto::net::connect(socket.as_ref())?;
            let pedido = ClientMsg::Kill { workspace: name.clone() };
            pedido.write(&mut sock)?;
            match ServerMsg::read(&mut sock)? {
                Some(ServerMsg::Ok) => {
                    keep_proto::registro::pedido(socket.as_ref(), &pedido);
                    println!("killed {name}");
                    Ok(())
                }
                Some(ServerMsg::Error(e)) => anyhow::bail!(e),
                _ => anyhow::bail!("unexpected reply"),
            }
        }
        // The phone that turned its control on for this computer: its screen, a touch, text, an app (docs/android.md,
        // "Controle pelo computador").
        Some("celular") => std::process::exit(celular::cli(&args[1..])),
        // The AI accounts, usage and per-tab AI, and the worktrees a tab's
        // conversation left: see docs/ia.md. Answered in JSON, for the apps.
        Some("ia") => std::process::exit(keep_ia::cli::ia(&args[1..])),
        Some("worktrees") => std::process::exit(keep_ia::cli::worktrees(&args[1..])),
        Some("restauro") => std::process::exit(keep_restauro::cli::main(&args[1..])),
        Some("nova") => std::process::exit(keep_restauro::nova::cli(&args[1..])),
        Some("links") => std::process::exit(keep_restauro::links::cli(&args[1..])),
        Some("continuar") => std::process::exit(keep_restauro::continuar::cli(&args[1..])),
        // Pause a tab (or a whole workspace) and take it back (docs/restauro.md).
        Some("pausar") => std::process::exit(keep_restauro::pausa::cli(&args[1..], false)),
        Some("retomar") => std::process::exit(keep_restauro::pausa::cli(&args[1..], true)),
        Some("geral") => std::process::exit(keep_restauro::geral::cli(&args[1..])),
        // The person's config.lua, run in a closed Lua and checked (docs/lua.md).
        Some("lua") => std::process::exit(lua::cli(&args[1..])),
        Some("-h" | "--help" | "help") => {
            print_help();
            Ok(())
        }
        Some("--version" | "-V") => {
            println!("keep {}", keep_proto::VERSION);
            Ok(())
        }
        Some(name) => {
            // `keep <session> --tab N` targets one tab; without it the daemon
            // picks the session's first live tab.
            let tab = match args.iter().position(|a| a == "--tab") {
                Some(i) => args.get(i + 1).and_then(|v| v.parse().ok()).unwrap_or(TAB_ANY),
                None => TAB_ANY,
            };
            // `<host>:<workspace>` is another computer's, unless this one has a workspace by exactly that name.
            #[cfg(unix)]
            if let Some((host, ws)) = remoto::alvo(name) {
                if !list(&local).is_ok_and(|l| l.iter().any(|w| w.name == *name)) {
                    return enter_remoto(host, ws, tab);
                }
            }
            ensure_daemon(&socket)?;
            enter(&local, name, None, tab, None, attach::Options::default())
        }
    }
}

/// `host` is the computer the workspace is on, when it is not this one.
fn enter(
    conecta: Conecta,
    name: &str,
    host: Option<&str>,
    tab: u32,
    watching: Option<std::path::PathBuf>,
    options: attach::Options,
) -> Result<()> {
    let shown = match host {
        Some(host) => format!("{host}:{name}"),
        None => name.to_string(),
    };
    // What a program in the tab asks to open (`keep abrir`), opened on this computer.
    #[cfg(unix)]
    let destino = host.map(remoto::destino);
    #[cfg(unix)]
    let abre = move |alvo: String| remoto::abre_aqui(alvo, destino.clone());
    #[cfg(not(unix))]
    let abre = |_: String| {};
    // For the bridge of a phone on the same tab: where this one is seen.
    #[cfg(target_os = "macos")]
    if host.is_none() {
        if let Some(shown) = &watching {
            cede::anota(name, tab, cede::Mostra::Aqui(shown));
        } else if std::env::var_os("SSH_CONNECTION").is_some() {
            cede::anota(name, tab, cede::Mostra::Longe);
        }
    }
    let outcome = attach::attach(conecta, name, tab, watching, options, &abre);
    #[cfg(target_os = "macos")]
    cede::desanota();
    match (outcome?, host) {
        (attach::Outcome::Detached, _) => {
            println!("detached from {shown}");
        }
        (attach::Outcome::Lost, Some(host)) => {
            println!("a conexão com {host} caiu; keep {shown} volta a ele");
        }
        (attach::Outcome::Ended | attach::Outcome::Lost, _) => {
            println!("{shown} ended");
        }
    }
    Ok(())
}

/// `keep <host>:<workspace>`: attach there, through ssh, starting that computer's daemon if it is not running; with
/// no workspace, pick one of that computer's.
#[cfg(unix)]
fn enter_remoto(host: &str, ws: &str, tab: u32) -> Result<()> {
    let destino = remoto::destino(host);
    let lista = || remoto::conecta(&destino, true);
    let ws = if ws.is_empty() {
        match picker::pick(&list(&lista)?)? {
            picker::Choice::Workspace(name) | picker::Choice::New(name) => name,
            picker::Choice::Cancelled => return Ok(()),
        }
    } else {
        ws.to_string()
    };
    // Made again when the network drops it, the tab and its screen back as they are there.
    enter(&|| remoto::conecta_refazendo(&destino), &ws, Some(host), tab, None, attach::Options::default())
}

/// `keep <comando> --host H …`: the command run on H, as it says it there (`remoto::executa`). The input of `keep api
/// chamar` is read here and goes to the keep there on its standard input.
fn no_host(comando: &str, args: &[String]) -> i32 {
    match remoto::opcao_host(args) {
        Some(Ok((host, resto))) => {
            let comando = if comando == "list" { "ls" } else { comando };
            let chamar = comando == "api" && resto.first().is_some_and(|s| s == "chamar");
            // As the command says its errors: in JSON with `--json`, and always for `api chamar`.
            let json = chamar || api::quer_json(&resto);
            let (resto, entrada) = if chamar {
                match api::entrada_para_la(&resto[1..]) {
                    Ok((args, entrada)) => (std::iter::once("chamar".to_string()).chain(args).collect(), entrada),
                    Err(f) => return controle::conclui(true, Err(f), |_| String::new()),
                }
            } else {
                (resto, None)
            };
            let pedido: Vec<String> = std::iter::once(comando.to_string()).chain(resto).collect();
            remoto::executa(&host, &pedido, json, entrada)
        }
        Some(Err(e)) => {
            eprintln!("keep: {e}");
            2
        }
        None => 2,
    }
}

/// The workspace list, asking for the fuller answer first.
///
/// A daemon that predates `cwd` and `last_active` refuses the tag and closes,
/// which arrives here as a read error rather than as a reply — so the retry
/// needs a fresh connection, not another write on this one.
fn list(conecta: Conecta) -> Result<Vec<WorkspaceInfo>> {
    if let Ok(list) = ask(conecta, ClientMsg::List4) {
        return Ok(list);
    }
    if let Ok(list) = ask(conecta, ClientMsg::List2) {
        return Ok(list);
    }
    ask(conecta, ClientMsg::List)
}

fn ask(conecta: Conecta, question: ClientMsg) -> Result<Vec<WorkspaceInfo>> {
    let mut sock = conecta().context("connect to daemon")?;
    question.write(&mut sock)?;
    match ServerMsg::read(&mut sock)? {
        Some(ServerMsg::Workspaces(list) | ServerMsg::Workspaces2(list) | ServerMsg::Workspaces4(_, list)) => Ok(list),
        Some(ServerMsg::Error(e)) => anyhow::bail!(e),
        _ => anyhow::bail!("unexpected reply from daemon"),
    }
}

/// A name or title as text and nothing else: a workspace is named by whoever asks (`keep new "$(basename $PWD)"`) and
/// a title is written by the program in the tab, and either could carry escapes — an OSC 52 that swaps the clipboard of
/// whoever runs `keep ls`, a title, a cursor move. Control characters (the C1 ones included) become `?`.
pub(crate) fn plain(text: &str) -> String {
    text.chars().map(|c| if c.is_control() { '?' } else { c }).collect()
}

fn print_list(workspaces: &[WorkspaceInfo]) {
    if workspaces.is_empty() {
        println!("no workspaces");
        return;
    }
    for s in workspaces {
        let live = s.tabs.iter().filter(|t| !t.finished).count();
        let state = if s.busy() {
            "running"
        } else if s.clients() > 0 {
            "attached"
        } else {
            "idle"
        };
        println!("{:<24} {:>2} tab(s)  {}", plain(&s.name), live, state);
        for t in &s.tabs {
            // How many are watching, once that can be more than one: two
            // windows on one tab is a thing you do on purpose, and a thing
            // you can forget you did.
            let mark = if t.finished {
                "exited".to_string()
            } else if t.busy {
                "running".to_string()
            } else if t.clients > 1 {
                format!("attached \u{d7}{}", t.clients)
            } else if t.clients == 1 {
                "attached".to_string()
            } else {
                "idle".to_string()
            };
            let mut label = if t.title.is_empty() {
                format!("tab {}", t.id)
            } else {
                format!("tab {} · {}", t.id, plain(&t.title))
            };
            if t.split_of != TAB_ANY {
                label = format!("{label} (pane of {})", t.split_of);
            }
            let said = controle::estado_curto(t).map(|s| format!("  · {s}")).unwrap_or_default();
            println!("  {:<30} {:>4}x{:<4} {}{said}", label, t.cols, t.rows, mark);
        }
    }
}

/// Start the daemon if it is not already listening.
///
/// The daemon is deliberately not a child of this process: it must outlive
/// every client, including the one that happened to start it.
fn ensure_daemon(socket: &Path) -> Result<()> {
    if keep_proto::net::connect(socket.as_ref()).is_ok() {
        return Ok(());
    }

    let exe = daemon_binary()?;
    spawn_daemon(&exe).with_context(|| format!("start daemon at {}", exe.display()))?;

    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if keep_proto::net::connect(socket.as_ref()).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    anyhow::bail!("daemon did not start listening on {}", socket.display())
}

fn daemon_command(exe: &Path) -> std::process::Command {
    let mut cmd = std::process::Command::new(exe);
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    cmd
}

#[cfg(unix)]
fn spawn_daemon(exe: &Path) -> std::io::Result<()> {
    daemon_command(exe).spawn().map(|_| ())
}

/// On Windows a child is tied to its parent's console and, often, to a job
/// that ends with whatever started it — a terminal closing its window, an
/// editor quitting. The daemon is detached from both, so it outlives this
/// client the way it does on unix.
#[cfg(windows)]
fn spawn_daemon(exe: &Path) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
    let flags = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP;
    match daemon_command(exe).creation_flags(flags | CREATE_BREAKAWAY_FROM_JOB).spawn() {
        Ok(_) => Ok(()),
        // A job that does not allow breaking away refuses the flag; inside
        // one the daemon cannot outlive it anyway, so start it there.
        Err(_) => daemon_command(exe).creation_flags(flags).spawn().map(|_| ()),
    }
}

/// The name of the file an embedder drops in the working directory.
const TARGET_FILE: &str = ".keep-attach";

/// Read the workspace and tab an embedder wants, if it left them for us.
///
/// The macOS app cannot pass arguments: libghostty takes its spawn command
/// once per application, and the per-surface `command`, `env_vars` and
/// `initial_input` fields are all ignored by the runtime we link against.
/// `working_directory` is the one per-surface field that survives, so the app
/// gives each surface a private directory holding this file.
///
/// The file is consumed on read: a session that later runs `cd` into the same
/// directory must not be treated as a fresh attach request.
///
/// A third line, if present, names a file the embedder keeps updated with
/// whether its surface is on screen. That one is *not* consumed — it is read
/// for as long as this client runs.
///
/// The lines after it are `key=value` options (`attach::Options`): whether
/// to follow the surface into a mirror the tab can be kept in when the
/// surface goes, and which kept tab to take over. A client that does not
/// know them reads the first three and attaches as it always did.
struct Target {
    workspace: String,
    tab: u32,
    watching: Option<std::path::PathBuf>,
    options: attach::Options,
}

fn embedded_target() -> Option<Target> {
    embedded_target_in(&std::env::current_dir().ok()?)
}

fn embedded_target_in(dir: &Path) -> Option<Target> {
    let path = dir.join(TARGET_FILE);
    let body = std::fs::read_to_string(&path).ok()?;
    std::fs::remove_file(&path).ok();

    let mut lines = body.lines();
    let workspace = lines.next()?.trim().to_string();
    if workspace.is_empty() {
        return None;
    }
    let tab = lines.next().and_then(|v| v.trim().parse().ok()).unwrap_or(TAB_ANY);
    let watching = lines
        .next()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from);
    #[cfg(unix)]
    let options = keeper::Options::parse(lines);
    #[cfg(not(unix))]
    let options = {
        let _ = lines;
        attach::Options
    };
    Some(Target { workspace, tab, watching, options })
}

/// Look for `keepd` next to this binary first, so a build tree and an
/// installed copy never mix versions.
fn daemon_binary() -> Result<PathBuf> {
    if let Ok(p) = std::env::var("KEEPD_BIN") {
        return Ok(p.into());
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join(format!("keepd{}", std::env::consts::EXE_SUFFIX));
            if sibling.is_file() {
                return Ok(sibling);
            }
        }
    }
    Ok(PathBuf::from("keepd"))
}

fn print_help() {
    let mut out = std::io::stdout();
    let _ = write!(
        out,
        "\
keep — persistent terminal workspaces

USAGE
  keep                 pick a workspace (or type a name to start one)
  keep <name>          attach to <name>, creating it if needed
  keep <name> --tab N  attach to a specific tab
  keep new <name>      open a tab in <name>, without attaching
  keep ls              list workspaces and their tabs
  keep kill <name>     end a workspace
  keep restauro …      the tabs back after a restart (the app runs it)
  keep nova …          a new AI conversation in a new tab (keep nova --help)
  keep links …         the claude-cli:// links opening a tab (keep links conferir)
  keep continuar       continue the conversations a dropped login, network or
                       usage limit stopped (the app runs it; --status, --seco)
  keep pausar W [N]    pause tab N of workspace W (the whole workspace without N):
                       what runs in it stops (SIGSTOP) until keep retomar
  keep retomar W [N]   take back what keep pausar paused
  keep geral …         the general tab at the top of each workspace, which runs
                       the others (abas | mandar | fechar --workspace W; rodada)

{controle}
ANOTHER COMPUTER (through ssh; docs/remoto.md)
  keep <host>:<name>   attach to <name> on <host> (a named host, or an ssh
                       destination: user@host, a Host of ~/.ssh/config),
                       starting its daemon if needed; a dropped connection is
                       made again, with the screen as it is there
  keep <host>:         pick a workspace on <host>
  keep ls|ver|enviar|esperar|rodar|dividir|quem|aba|api|estado --host <host> …
                       the command run on <host>, as it says it there; from
                       rodar on, only by a keep there that knows it (0.3.132;
                       estado, with --workspace and --aba, 0.3.133), asked
                       first (an older one is given nothing), and the input of
                       api chamar (json, @file, -) read here. Exit 5: ssh did
                       not get there, or found no keep there, or one too old
  keep host [ls] [--json]           the named hosts
  keep host add <name> <user@host> [--windows]
                                   name a host (~/.config/keep/hosts.json);
                                   --windows: its OpenSSH runs cmd, not sh
  keep host rm <name>
  keep host parear [--encaminhar]  show the code that pairs this computer
                                   (a phone, or keep host adicionar on another
                                   computer); --encaminhar lets that one
                                   forward ports (docs/remoto.md)
  keep host adicionar '<code>'|- [--nome N] [--sim]
                                   pair with the computer whose code this is:
                                   Keep's own key goes there, and only the
                                   code's host key is trusted
  keep host aparelhos [--json]     the devices paired here, by name and key fingerprint
  keep host revogar <fingerprint>  that device's key out of authorized_keys: it
                                   cannot get in any more
  keep host servir <name>          the host's daemon answered here, for the
                                   apps (the apps start it themselves)
  keep host instalar <host> [--de DIR]
                       keep and keepd into ~/.local/bin there, without root:
                       this computer's own on the same system and processor,
                       else from DIR (tools/build-linux.sh: dist/linux-<arch>;
                       tools/build-freebsd.sh: dist/freebsd-<arch>)
  keep cp [-r] SRC... DEST         to or from <host>:<path>, as a tar stream:
                                   nothing half-copied ever appears, a file
                                   there is replaced, a folder there is not
  keep encaminhar -L|-R SPEC... <host>
                                   ssh's -L and -R, made again when they drop
  keep abrir URL|FILE              in a tab: opened where the tab is seen (the
                                   localhost port of the URL forwarded first,
                                   a file copied over); outside one: opened
                                   here. Only http, https and files

A PHONE (docs/android.md, Controle pelo computador)
  keep celular tela|captura|tocar|segurar|deslizar|digitar|tecla|abrir|estado
                       the phone that turned the control on for this computer
                       (in Keep's app there): its screen as text or a PNG, a
                       touch, a swipe, text, a key, an app; only through
                       Tailscale, each request proved with that phone's key
                       (keep celular --help). Exit 4: the phone does not answer

CONFIG (docs/lua.md)
  keep lua conferir [FILE] [--json]
                       run config.lua (~/.config/keep, or %APPDATA%\\keep on
                       Windows) in a Lua that reaches nothing outside, and say
                       what is wrong in it and the theme, font and shortcuts the
                       apps will take from it. Exit 1 when something is wrong
  keep lua rodar [FILE] [--com-o-app]
                       make its keep.layout workspaces (once per keepd, never
                       over one that exists) and call its keep.ao functions on
                       the tabs' events, through the methods of keep api. Runs
                       until the file is gone; one per file. --com-o-app (what
                       the apps start): ends when its standard input closes

IN A TAB
  ctrl-\\               detach, leaving everything running
",
        controle = api::ajuda()
    );
}

#[cfg(test)]
mod embedded {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("keep-target-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn reads_session_and_tab() {
        let dir = scratch("pair");
        std::fs::write(dir.join(TARGET_FILE), "orion\n7\n").unwrap();
        let target = embedded_target_in(&dir).expect("target");
        assert_eq!((target.workspace.as_str(), target.tab), ("orion", 7));
        assert!(target.watching.is_none(), "no third line means nobody is watching");
    }

    #[test]
    fn a_missing_tab_means_any_tab() {
        let dir = scratch("notab");
        std::fs::write(dir.join(TARGET_FILE), "orion\n").unwrap();
        let target = embedded_target_in(&dir).expect("target");
        assert_eq!((target.workspace.as_str(), target.tab), ("orion", TAB_ANY));
    }

    /// A third line names a file that says whether the surface is on screen.
    /// It is a path, not a state: the state changes while this client runs.
    #[test]
    fn a_third_line_names_the_file_that_says_if_we_are_seen() {
        let dir = scratch("watch");
        let flag = dir.join("showing");
        std::fs::write(dir.join(TARGET_FILE), format!("orion\n7\n{}\n", flag.display()))
            .unwrap();
        let target = embedded_target_in(&dir).expect("target");
        assert_eq!(target.watching.as_deref(), Some(flag.as_path()));
    }

    /// Reading consumes the file. Calling twice must not resurrect the target,
    /// and must not panic: an earlier version read it once to test and once to
    /// use, so the second read found nothing.
    #[test]
    fn the_target_is_consumed_by_reading_it() {
        let dir = scratch("once");
        std::fs::write(dir.join(TARGET_FILE), "orion\n1\n").unwrap();

        assert!(embedded_target_in(&dir).is_some(), "first read should find it");
        assert!(embedded_target_in(&dir).is_none(), "second read should find nothing");
        assert!(!dir.join(TARGET_FILE).exists(), "file should be gone");
    }

    /// The options after the third line, for the client that knows them.
    #[cfg(unix)]
    #[test]
    fn the_lines_after_the_third_are_options() {
        let dir = scratch("options");
        std::fs::write(
            dir.join(TARGET_FILE),
            "orion\n7\n/tmp/showing\nmirror=10000000\ntake=/tmp/keep-attach/old\napp=42\nground=242626\n",
        )
        .unwrap();
        let target = embedded_target_in(&dir).expect("target");
        assert_eq!(target.options.mirror, Some(10_000_000));
        assert_eq!(target.options.take.as_deref(), Some(Path::new("/tmp/keep-attach/old")));
        assert_eq!(target.options.app, Some(42));
        assert_eq!(target.options.ground, Some([0x24, 0x26, 0x26]));
        // Without them, the client of before.
        std::fs::write(dir.join(TARGET_FILE), "orion\n7\n/tmp/showing\n").unwrap();
        assert_eq!(embedded_target_in(&dir).expect("target").options, attach::Options::default());
    }

    #[test]
    fn no_file_is_not_an_error() {
        let dir = scratch("empty");
        std::fs::remove_file(dir.join(TARGET_FILE)).ok();
        assert!(embedded_target_in(&dir).is_none());
    }
}

#[cfg(test)]
mod plain_tests {
    use super::plain;

    #[test]
    fn escapes_in_a_name_do_not_reach_the_terminal() {
        assert_eq!(plain("x\u{1b}]52;c;AAAA\u{7}y"), "x?]52;c;AAAA?y");
        assert_eq!(plain("a\u{9b}31mb\nc"), "a?31mb?c");
        assert_eq!(plain("normal ação 日本"), "normal ação 日本");
    }
}
