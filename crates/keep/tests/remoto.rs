//! The Keep of another computer, through ssh (docs/remoto.md), run as a person runs it.
//!
//! The other computer is this one. An ssh of the test's own does what sshd does with the command line — a shell
//! reads it — and the `keep` "there" talks to a daemon of the test's own, on a socket no client here names, so
//! nothing a person has open is touched. `tools/remoto-test.sh` runs this same test through a real sshd, giving
//! `KEEP_TESTE_SSH`, `KEEP_TESTE_HOST` and `KEEP_TESTE_SOCKET_REMOTO`.

#![cfg(unix)]

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use keep_vt::Terminal;
use portable_pty::{CommandBuilder, PtySize, native_pty_system};

fn keep_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_keep"))
}

fn keepd_bin() -> PathBuf {
    keep_bin().with_file_name("keepd")
}

/// Stands in for ssh: notes its pid and its arguments, skips the options and the destination, and has a shell read
/// the command line, as sshd does — against the test's daemon, in a home of the test's. The pid is the bridge's (each
/// shell execs the next), so killing it drops the connection as the network would. The bridge's run gets a line of a
/// server's startup noise before it, which the client skips.
const FALSO_SSH: &str = r#"#!/bin/sh
printf '%s %s\n' "$$" "$*" >> "$KEEP_TESTE_LOG"
while [ "$1" != "--" ]; do shift; done
shift 2
case "$*" in *ponte*) echo "bem-vindo ao servidor de teste" ;; esac
KEEP_SOCKET="$KEEP_TESTE_SOCKET_REMOTO"
HOME="$KEEP_TESTE_HOME"
export KEEP_SOCKET HOME
exec /bin/sh -c "$*"
"#;

struct Lado {
    dir: PathBuf,
    /// The ssh (`KEEP_SSH`) and the destination given to `keep`.
    ssh: PathBuf,
    host: String,
    /// The socket of the daemon "there", and the socket "here", where no daemon runs.
    remoto: PathBuf,
    local: PathBuf,
    log: PathBuf,
}

impl Lado {
    fn novo(nome: &str) -> Lado {
        let dir = PathBuf::from(format!("/tmp/keep-remoto-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("ssh.log");
        let (ssh, host, remoto) = match std::env::var_os("KEEP_TESTE_SSH") {
            Some(ssh) => (
                PathBuf::from(ssh),
                std::env::var("KEEP_TESTE_HOST").expect("KEEP_TESTE_HOST"),
                PathBuf::from(std::env::var_os("KEEP_TESTE_SOCKET_REMOTO").expect("KEEP_TESTE_SOCKET_REMOTO")),
            ),
            None => {
                let ssh = dir.join("ssh");
                std::fs::write(&ssh, FALSO_SSH).unwrap();
                std::fs::set_permissions(&ssh, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
                (ssh, "servidor-teste".to_string(), dir.join("remoto.sock"))
            }
        };
        std::fs::create_dir_all(dir.join("home")).unwrap();
        Lado { local: dir.join("local.sock"), dir, ssh, host, remoto, log }
    }

    /// The environment of a `keep` here: its own socket (with no daemon), the ssh, the `keep` there, the hosts file.
    fn variaveis(&self) -> Vec<(&'static str, std::ffi::OsString)> {
        vec![
            ("KEEP_SOCKET", self.local.clone().into()),
            ("KEEP_SSH", self.ssh.clone().into()),
            ("KEEP_REMOTO_KEEP", keep_bin().into()),
            ("KEEP_TESTE_SOCKET_REMOTO", self.remoto.clone().into()),
            ("KEEP_TESTE_LOG", self.log.clone().into()),
            ("KEEP_TESTE_HOME", self.dir.join("home").into()),
            ("XDG_CONFIG_HOME", self.dir.join("config").into()),
            ("KEEPD_BIN", keepd_bin().into()),
            ("SHELL", "/bin/sh".into()),
        ]
    }

    fn env(&self, cmd: &mut Command) {
        for (k, v) in self.variaveis() {
            cmd.env(k, v);
        }
    }

    /// The pid of the last connection to a bridge: the bridge itself through the ssh of the test, the local ssh
    /// through a real one — either way, killing it drops that connection.
    fn ultima_ponte(&self) -> Option<(usize, i32)> {
        let log = std::fs::read_to_string(&self.log).ok()?;
        let pontes: Vec<&str> = log.lines().filter(|l| l.contains(" ponte")).collect();
        let pid = pontes.last()?.split_whitespace().next()?.parse().ok()?;
        Some((pontes.len(), pid))
    }

    fn keep(&self, args: &[&str]) -> Output {
        let mut cmd = Command::new(keep_bin());
        cmd.args(args).stdin(std::process::Stdio::null());
        self.env(&mut cmd);
        cmd.output().expect("keep")
    }

    fn pty(&self, args: &[&str]) -> (Tela, Box<dyn portable_pty::Child + Send>) {
        let pty = native_pty_system()
            .openpty(PtySize { rows: 30, cols: 100, pixel_width: 0, pixel_height: 0 })
            .expect("openpty");
        let mut cmd = CommandBuilder::new(keep_bin());
        cmd.args(args);
        for (k, v) in self.variaveis() {
            cmd.env(k, v);
        }
        let child = pty.slave.spawn_command(cmd).expect("spawn keep");
        drop(pty.slave);
        let writer = pty.master.take_writer().expect("writer");
        let mut reader = pty.master.try_clone_reader().expect("reader");
        let grid = Arc::new(Mutex::new(Terminal::new(100, 30).expect("grid")));
        grid.lock().unwrap().answer_queries().expect("answers");
        let replies: Arc<Mutex<Vec<u8>>> = Arc::default();
        {
            let (grid, replies) = (Arc::clone(&grid), Arc::clone(&replies));
            std::thread::spawn(move || {
                let mut buf = [0u8; 16 * 1024];
                while let Ok(n) = reader.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    let mut g = grid.lock().unwrap();
                    g.write(&buf[..n]);
                    replies.lock().unwrap().extend(g.take_replies());
                }
            });
        }
        (Tela { grid, replies, writer, _master: pty.master }, child)
    }
}

impl Drop for Lado {
    fn drop(&mut self) {
        // The daemon "there", started by the bridge: ended by its pid, from its own list.
        let out = Command::new(keep_bin()).args(["ls", "--json"]).env("KEEP_SOCKET", &self.remoto).output();
        if let Some(pid) = out
            .ok()
            .and_then(|o| serde_json::from_slice::<serde_json::Value>(&o.stdout).ok())
            .and_then(|v| v["daemon"]["pid"].as_u64())
            .filter(|p| *p > 1)
        {
            let _ = Command::new("kill").arg(pid.to_string()).status();
            // Gone before its folder is: its tabs' shells write their history into the home there as they end.
            let fim = Instant::now() + Duration::from_secs(5);
            let vivo = || Command::new("kill").args(["-0", &pid.to_string()]).stderr(std::process::Stdio::null()).status();
            while vivo().is_ok_and(|s| s.success())
                && Instant::now() < fim
            {
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        for _ in 0..20 {
            if std::fs::remove_dir_all(&self.dir).is_ok() || !self.dir.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

struct Tela {
    grid: Arc<Mutex<Terminal>>,
    replies: Arc<Mutex<Vec<u8>>>,
    writer: Box<dyn Write + Send>,
    _master: Box<dyn portable_pty::MasterPty + Send>,
}

impl Tela {
    fn texto(&self) -> String {
        self.grid.lock().ok().and_then(|g| g.text().ok()).unwrap_or_default()
    }

    fn manda(&mut self, bytes: &[u8]) {
        self.writer.write_all(bytes).unwrap();
        self.writer.flush().unwrap();
    }

    /// Wait for `cond` on the screen, answering what the terminal is asked meanwhile.
    fn espera(&mut self, segundos: u64, cond: impl Fn(&str) -> bool) -> bool {
        let fim = Instant::now() + Duration::from_secs(segundos);
        while Instant::now() < fim {
            let pendentes = std::mem::take(&mut *self.replies.lock().unwrap());
            if !pendentes.is_empty() {
                self.manda(&pendentes);
            }
            if cond(&self.texto()) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }
}

/// A daemon of the test's, ended when the test is, passed or not.
struct Encerra(std::process::Child);

impl Drop for Encerra {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

fn sai(child: &mut Box<dyn portable_pty::Child + Send>) -> bool {
    let fim = Instant::now() + Duration::from_secs(15);
    while Instant::now() < fim {
        if let Ok(Some(_)) = child.try_wait() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

fn json(out: &Output) -> serde_json::Value {
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|_| {
            panic!("not JSON: {:?} / {:?}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
        })
}

#[test]
fn um_workspace_de_outro_computador_se_anexa_e_se_lista() {
    let lado = Lado::novo("anexa");
    let host = lado.host.clone();

    // Nothing runs there yet: the list there says so, and starts nothing. (Through a real sshd, this is also what
    // proves the remote end talks to the test's daemon and never to a person's.)
    let antes = lado.keep(&["ls", "--host", &host, "--json"]);
    assert_eq!(antes.status.code(), Some(4), "{}", String::from_utf8_lossy(&antes.stderr));
    assert_eq!(json(&antes)["erro"], "sem-keepd");

    // Attaching starts the daemon there, through the bridge, and the tab runs what is typed.
    let (mut tela, mut cliente) = lado.pty(&[&format!("{host}:remoto")]);
    assert!(tela.espera(30, |t| t.contains('$') || t.contains('#')), "no prompt there: {:?}", tela.texto());
    tela.manda(b"echo remoto-$((6*7))\r");
    assert!(tela.espera(20, |t| t.contains("remoto-42")), "the command did not run there: {:?}", tela.texto());
    tela.manda(b"\x1c");
    assert!(tela.espera(10, |t| t.contains(&format!("detached from {host}:remoto"))), "{:?}", tela.texto());
    assert!(sai(&mut cliente), "the client is still running after detaching");

    // The workspace stayed there, and both lists say so as `keep ls` says it there.
    let depois = lado.keep(&["ls", "--host", &host, "--json"]);
    assert_eq!(depois.status.code(), Some(0), "{}", String::from_utf8_lossy(&depois.stderr));
    let v = json(&depois);
    assert!(v["abas"].as_array().unwrap().iter().any(|a| a["workspace"] == "remoto"), "{v}");
    let texto = lado.keep(&["ls", &format!("--host={host}")]);
    assert!(String::from_utf8_lossy(&texto.stdout).contains("remoto"), "{:?}", texto);

    // With no workspace named, the picker lists the ones there, and Enter goes into the first.
    let (mut tela, mut cliente) = lado.pty(&[&format!("{host}:")]);
    assert!(tela.espera(30, |t| t.contains("remoto")), "the picker did not list it: {:?}", tela.texto());
    tela.manda(b"\r");
    assert!(tela.espera(20, |t| t.contains("remoto-42")), "the screen there did not come back: {:?}", tela.texto());
    tela.manda(b"\x1c");
    assert!(tela.espera(10, |t| t.contains("detached from")), "{:?}", tela.texto());
    assert!(sai(&mut cliente));

    // A workspace of this computer named like that is this computer's: no ssh is run for it.
    if std::env::var_os("KEEP_TESTE_SSH").is_none() {
        let _aqui = Encerra(Command::new(keepd_bin())
            .env("KEEP_SOCKET", &lado.local)
            .env("SHELL", "/bin/sh")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap());
        let fim = Instant::now() + Duration::from_secs(10);
        while !lado.local.exists() && Instant::now() < fim {
            std::thread::sleep(Duration::from_millis(25));
        }
        let nome = format!("{host}:daqui");
        assert!(lado.keep(&["new", &nome]).status.success());
        let corridas = std::fs::read_to_string(&lado.log).unwrap().lines().count();
        let _ = lado.keep(&[&nome]);
        let depois = std::fs::read_to_string(&lado.log).unwrap().lines().count();
        assert_eq!(depois, corridas, "ssh was run for a local workspace");
        // Typed in a terminal, `keep ponte` is a workspace by that name, never the bridge's bytes on the screen.
        let (mut tela, mut cliente) = lado.pty(&["ponte"]);
        assert!(tela.espera(30, |t| t.contains('$') || t.contains('#')), "no prompt in \"ponte\": {:?}", tela.texto());
        tela.manda(b"\x1c");
        assert!(tela.espera(10, |t| t.contains("detached from ponte")), "{:?}", tela.texto());
        assert!(sai(&mut cliente));
    }

    // The ssh was asked for no agent, no X11, no escape character, and the one shared connection.
    if std::env::var_os("KEEP_TESTE_SSH").is_none() {
        let log = std::fs::read_to_string(&lado.log).unwrap();
        let opcoes =
            ["-T -a -x -e none", "ClearAllForwardings=yes", "RemoteCommand=none", "ControlMaster=auto", "ControlPath=/tmp/keep-ssh-"];
        for opcao in opcoes {
            assert!(log.lines().all(|l| l.contains(opcao)), "{opcao} missing: {log}");
        }
    }
}

/// A host with a name of its own; a connection dropped under an attach, made again with the tab as it was there; the
/// screen there read from here; the Keep put there; the name taken away.
#[test]
fn a_conexao_que_cai_e_refeita_e_o_host_tem_nome() {
    let lado = Lado::novo("refaz");
    let real = std::env::var_os("KEEP_TESTE_SSH").is_some();
    assert!(lado.keep(&["host", "add", "teste", &lado.host]).status.success());
    let hosts = json(&lado.keep(&["host", "ls", "--json"]));
    assert_eq!(hosts["hosts"][0]["destino"], lado.host.as_str(), "{hosts}");

    let (mut tela, mut cliente) = lado.pty(&["teste:refaz"]);
    assert!(tela.espera(30, |t| t.contains('$') || t.contains('#')), "no prompt there: {:?}", tela.texto());
    tela.manda(b"echo antes-$((1+1))\r");
    assert!(tela.espera(20, |t| t.contains("antes-2")), "{:?}", tela.texto());

    // The connection drops, as the network would drop it.
    let (pontes, pid) = lado.ultima_ponte().expect("the attach's connection in the ssh log");
    assert!(Command::new("kill").args(["-9", &pid.to_string()]).status().unwrap().success());
    let fim = Instant::now() + Duration::from_secs(30);
    while lado.ultima_ponte().is_none_or(|(n, _)| n == pontes) && Instant::now() < fim {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(lado.ultima_ponte().is_some_and(|(n, _)| n > pontes), "the connection was not made again");
    assert!(tela.espera(20, |t| t.contains("antes-2") && !t.contains("refazendo")), "{:?}", tela.texto());
    assert!(cliente.try_wait().ok().flatten().is_none(), "the client gave up on the tab");
    tela.manda(b"echo depois-$((2+1))\r");
    assert!(tela.espera(20, |t| t.contains("depois-3")), "the tab did not come back: {:?}", tela.texto());

    // The screen there, read from here through the host's name.
    let ver = lado.keep(&["ver", "--host", "teste", "refaz", "1"]);
    assert!(String::from_utf8_lossy(&ver.stdout).contains("depois-3"), "{ver:?}");
    tela.manda(b"\x1c");
    assert!(tela.espera(10, |t| t.contains("detached from teste:refaz")), "{:?}", tela.texto());
    assert!(sai(&mut cliente));

    // The Keep put there (a home of the test's, through the ssh of the test only: a real one would write in yours),
    // and the bridge answering from what was put there.
    if !real {
        let mut cmd = Command::new(keep_bin());
        cmd.args(["host", "instalar", "teste"]).stdin(std::process::Stdio::null());
        lado.env(&mut cmd);
        let instalado = cmd.env_remove("KEEP_REMOTO_KEEP").output().unwrap();
        let dito = String::from_utf8_lossy(&instalado.stdout);
        assert!(instalado.status.success() && dito.contains("a ponte de teste responde"), "{instalado:?}");
        for nome in ["keep", "keepd"] {
            use std::os::unix::fs::PermissionsExt;
            let la = std::fs::metadata(lado.dir.join("home/.local/bin").join(nome)).unwrap();
            assert_eq!(la.len(), std::fs::metadata(keep_bin().with_file_name(nome)).unwrap().len(), "{nome}");
            assert_eq!(la.permissions().mode() & 0o777, 0o755, "{nome}");
        }
    }

    assert!(lado.keep(&["host", "rm", "teste"]).status.success());
    assert_eq!(lado.keep(&["host", "rm", "teste"]).status.code(), Some(3));
}

#[test]
fn sem_keep_la_a_falha_diz_o_que_falta() {
    let lado = Lado::novo("sem-keep");
    let host = lado.host.clone();
    let mut cmd = Command::new(keep_bin());
    cmd.args(["ls", "--host", &host, "--json"]).stdin(std::process::Stdio::null());
    lado.env(&mut cmd);
    let out = cmd.env("KEEP_REMOTO_KEEP", "/nao/existe/keep").output().unwrap();
    assert_eq!(out.status.code(), Some(5));
    assert_eq!(json(&out)["erro"], "sem-keep");

    let mut cmd = Command::new(keep_bin());
    cmd.arg(format!("{host}:x")).stdin(std::process::Stdio::null());
    lado.env(&mut cmd);
    let out = cmd.env("KEEP_REMOTO_KEEP", "/nao/existe/keep").output().unwrap();
    assert!(!out.status.success());
    let erro = String::from_utf8_lossy(&out.stderr);
    assert!(erro.contains("não há um keep que rode em") && erro.contains("~/.local/bin"), "{erro}");
    let la = Command::new(keep_bin()).args(["ls", "--json"]).env("KEEP_SOCKET", &lado.remoto).output().unwrap();
    assert_eq!(la.status.code(), Some(4), "no daemon was started there");
}
