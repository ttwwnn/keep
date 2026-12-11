//! The daemon's log, beside its socket: the tabs that ended by themselves and every close, with who asked for it
//! (pedido de 11/12/2026: workspaces sumiam sem que se soubesse por quem). The daemon writes what it was asked; the
//! client writes it too, since a daemon from before this log runs until the computer restarts.

use std::io::Write;
use std::path::{Path, PathBuf};

use crate::ClientMsg;

/// Where the daemon on `socket` keeps its log: beside its socket, so a test's daemon writes beside the test's; on
/// Windows, where the address is a pipe, in the app's folder, beside `keepd.log`.
pub fn log_de(socket: &Path) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let _ = socket;
        std::env::var_os("LOCALAPPDATA").map(|dir| Path::new(&dir).join("Keep").join("abas.log"))
    }
    #[cfg(not(windows))]
    Some(socket.with_extension("abas.log"))
}

/// What a message closes, in the log's words; none for one that closes nothing.
pub fn o_que(msg: &ClientMsg) -> Option<String> {
    match msg {
        ClientMsg::Kill { workspace } => Some(format!("{workspace}: fechou o workspace")),
        ClientMsg::CloseTab { workspace, tab } => Some(format!("{workspace}/{tab}: fechou a aba")),
        ClientMsg::CloseLater { workspace, tabs } => Some(format!("{workspace}/{tabs:?}: fechou (o ⇧⌘T a traz de volta)")),
        ClientMsg::EndClosed { workspace, tabs } => Some(format!("{workspace}/{tabs:?}: encerrou as fechadas")),
        ClientMsg::MoveTab { workspace, tab, to } => Some(format!("{workspace}/{tab}: moveu para {to}")),
        _ => None,
    }
}

/// The close a client asked of the daemon on `socket` and it did, written down by the client: `msg` that closes
/// nothing is passed over.
pub fn pedido(socket: &Path, msg: &ClientMsg) {
    if let (Some(o_que), Some(log)) = (o_que(msg), log_de(socket)) {
        anotar(&log, &[format!("{o_que}; pedido por {} (anotado por quem pediu)", quem(Some(std::process::id())))]);
    }
}

/// Who `pid` is: the process, with its command line, and the ones above it up to launchd or init
/// (`keep aba fechar W 1 ← zsh ← sshd-session ← sshd` is the phone; `Keep ← launchd`, the Mac app).
pub fn quem(pid: Option<u32>) -> String {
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

/// Add the lines to the log, each after the time in unix seconds. Best effort: a log that cannot be written changes
/// nothing else. Past 1 MB it starts over, the old one kept beside it as `.1`.
pub fn anotar(log: &Path, lines: &[String]) {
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
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    for line in lines {
        let line: String = line.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        let _ = writeln!(file, "{at} {line}");
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn the_log_is_private_one_line_per_entry_and_never_written_through_a_link() {
        let dir = std::env::temp_dir().join(format!("keep-note-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("k.abas.log");
        anotar(&log, &["w/1: morreu\nw/9: forjada".to_string()]);
        let text = std::fs::read_to_string(&log).unwrap();
        assert_eq!(text.lines().count(), 1, "{text}");
        assert!(text.contains("w/1: morreu w/9: forjada"));
        assert_eq!(std::fs::metadata(&log).unwrap().permissions().mode() & 0o777, 0o600);
        // A link planted where the log goes: what it points at stays as it was.
        let alvo = dir.join("zshrc");
        std::fs::write(&alvo, "export A=1\n").unwrap();
        let ligado = dir.join("l.abas.log");
        std::os::unix::fs::symlink(&alvo, &ligado).unwrap();
        anotar(&ligado, &["w/2: morreu".to_string()]);
        assert_eq!(std::fs::read_to_string(&alvo).unwrap(), "export A=1\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The client writes down the close it asked for, beside the socket, with itself as the one who asked; a
    /// message that closes nothing leaves no line.
    #[test]
    fn the_client_writes_down_the_close_it_asked_for() {
        let dir = std::env::temp_dir().join(format!("keep-pedido-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("k.sock");
        pedido(&socket, &ClientMsg::List);
        pedido(&socket, &ClientMsg::CloseLater { workspace: "Taissa Leal".into(), tabs: vec![1] });
        let text = std::fs::read_to_string(dir.join("k.abas.log")).unwrap();
        assert_eq!(text.lines().count(), 1, "{text}");
        assert!(text.contains("Taissa Leal/[1]: fechou (o ⇧⌘T a traz de volta); pedido por pid "), "{text}");
        assert!(text.contains(&format!("pid {} ", std::process::id())), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
