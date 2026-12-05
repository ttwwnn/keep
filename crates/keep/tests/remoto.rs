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
        std::fs::create_dir_all(dir.join("tmp")).unwrap();
        // What opens things here (`keep abrir`): it notes what it was given.
        let abre = dir.join("abre");
        std::fs::write(&abre, "#!/bin/sh\nprintf '%s\\n' \"$1\" >> \"$KEEP_TESTE_ABERTOS\"\n").unwrap();
        std::fs::set_permissions(&abre, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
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
            ("KEEP_ABRIR", self.dir.join("abre").into()),
            ("KEEP_TESTE_ABERTOS", self.dir.join("abertos").into()),
            ("TMPDIR", self.dir.join("tmp").into()),
        ]
    }

    /// The lines of the ssh log that say `palavra`: how many, and the pid of the last.
    fn ultima(&self, palavra: &str) -> Option<(usize, i32)> {
        let log = std::fs::read_to_string(&self.log).ok()?;
        let linhas: Vec<&str> = log.lines().filter(|l| l.contains(palavra)).collect();
        let pid = linhas.last()?.split_whitespace().next()?.parse().ok()?;
        Some((linhas.len(), pid))
    }

    fn abertos(&self) -> Vec<String> {
        std::fs::read_to_string(self.dir.join("abertos")).unwrap_or_default().lines().map(str::to_string).collect()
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
        self.pty_em(args, None)
    }

    /// `keep` in a terminal of the test's, started in `pasta` when given (where an app leaves `.keep-attach`).
    fn pty_em(&self, args: &[&str], pasta: Option<&std::path::Path>) -> (Tela, Box<dyn portable_pty::Child + Send>) {
        let pty = native_pty_system()
            .openpty(PtySize { rows: 30, cols: 100, pixel_width: 0, pixel_height: 0 })
            .expect("openpty");
        let mut cmd = CommandBuilder::new(keep_bin());
        cmd.args(args);
        if let Some(pasta) = pasta {
            cmd.cwd(pasta);
        }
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
        // The daemon "there", started by the bridge, and one "here", started by a client with no arguments before it
        // read the app's `.keep-attach`: ended by their pids, from their own lists.
        for socket in [&self.remoto, &self.local] {
            let out = Command::new(keep_bin()).args(["ls", "--json"]).env("KEEP_SOCKET", socket).output();
            if let Some(pid) = out
                .ok()
                .and_then(|o| serde_json::from_slice::<serde_json::Value>(&o.stdout).ok())
                .and_then(|v| v["daemon"]["pid"].as_u64())
                .filter(|p| *p > 1)
            {
                let _ = Command::new("kill").arg(pid.to_string()).status();
                // Gone before its folder is: its tabs' shells write their history into the home there as they end.
                let fim = Instant::now() + Duration::from_secs(5);
                let vivo =
                    || Command::new("kill").args(["-0", &pid.to_string()]).stderr(std::process::Stdio::null()).status();
                while vivo().is_ok_and(|s| s.success()) && Instant::now() < fim {
                    std::thread::sleep(Duration::from_millis(50));
                }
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

/// Files go there and come back whole; a file there is replaced, a folder there is not; a copy this side could not
/// read whole leaves nothing there, not even what it was unpacked in.
#[test]
fn a_copia_vai_e_volta_inteira() {
    let lado = Lado::novo("copia");
    let (aqui, la) = (lado.dir.join("aqui"), lado.dir.join("la"));
    std::fs::create_dir_all(aqui.join("origem/sub")).unwrap();
    std::fs::create_dir_all(&la).unwrap();
    std::fs::write(aqui.join("origem/sub/a.txt"), "um").unwrap();
    std::fs::write(aqui.join("b.txt"), "bê").unwrap();
    let host = &lado.host;
    let ali = |caminho: &std::path::Path| format!("{host}:{}", caminho.display());
    let cp = |args: &[&str]| lado.keep(&[&["cp"], args].concat());
    let b = aqui.join("b.txt").display().to_string();
    let origem = aqui.join("origem").display().to_string();
    assert!(cp(&[&b, &ali(&la)]).status.success());
    assert_eq!(std::fs::read_to_string(la.join("b.txt")).unwrap(), "bê");
    assert_eq!(cp(&[&origem, &ali(&la)]).status.code(), Some(2), "a folder without -r");
    assert!(cp(&["-r", &origem, &ali(&la)]).status.success());
    assert_eq!(std::fs::read_to_string(la.join("origem/sub/a.txt")).unwrap(), "um");
    let de_novo = cp(&["-r", &origem, &ali(&la)]);
    assert_eq!(de_novo.status.code(), Some(1), "a folder there is not replaced: {de_novo:?}");
    assert_eq!(std::fs::read_to_string(la.join("origem/sub/a.txt")).unwrap(), "um");
    std::fs::write(aqui.join("b.txt"), "novo").unwrap();
    assert!(cp(&[&b, &ali(&la.join("b.txt"))]).status.success());
    assert_eq!(std::fs::read_to_string(la.join("b.txt")).unwrap(), "novo");

    // And back.
    let volta = lado.dir.join("volta");
    assert!(cp(&["-r", &ali(&la.join("origem")), &volta.display().to_string()]).status.success());
    assert_eq!(std::fs::read_to_string(volta.join("sub/a.txt")).unwrap(), "um");
    assert!(cp(&[&ali(&la.join("b.txt")), &volta.display().to_string()]).status.success());
    assert_eq!(std::fs::read_to_string(volta.join("b.txt")).unwrap(), "novo");
    assert_eq!(cp(&[&ali(&la.join("nada")), &volta.display().to_string()]).status.code(), Some(1));

    // A file this side cannot read: the copy is not whole, and nothing is put there.
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(aqui.join("ruim")).unwrap();
    std::fs::write(aqui.join("ruim/ok.txt"), "ok").unwrap();
    std::fs::write(aqui.join("ruim/fechado.txt"), "x").unwrap();
    std::fs::set_permissions(aqui.join("ruim/fechado.txt"), std::fs::Permissions::from_mode(0o000)).unwrap();
    let ruim = cp(&["-r", &aqui.join("ruim").display().to_string(), &ali(&la)]);
    std::fs::set_permissions(aqui.join("ruim/fechado.txt"), std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(ruim.status.code(), Some(1), "{ruim:?}");
    let mut ficou: Vec<String> = std::fs::read_dir(&la).unwrap().filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().into()).collect();
    ficou.sort();
    assert_eq!(ficou, vec!["b.txt", "origem"], "nothing of the copy that failed, nothing beside");
}

/// What a program in a tab there asks to open is opened here: a URL, with the localhost port of its OAuth return
/// forwarded first; a file, copied over first and marked as downloaded.
#[test]
fn o_que_a_aba_de_la_abre_abre_aqui() {
    let lado = Lado::novo("abre");
    let host = lado.host.clone();
    let porta = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let (mut tela, mut cliente) = lado.pty(&[&format!("{host}:abre")]);
    assert!(tela.espera(30, |t| t.contains('$') || t.contains('#')), "no prompt there: {:?}", tela.texto());
    let url = format!("https://exemplo.invalid/entrar?redirect_uri=http%3A%2F%2Flocalhost%3A{porta}%2Fcb");
    tela.manda(format!("{} abrir '{url}'\r", keep_bin().display()).as_bytes());
    let fim = Instant::now() + Duration::from_secs(20);
    while !lado.abertos().contains(&url) && Instant::now() < fim {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(lado.abertos(), vec![url.clone()], "{:?}", tela.texto());
    let pedido = format!("-O forward -L {porta}:localhost:{porta}");
    assert!(std::fs::read_to_string(&lado.log).unwrap().contains(&pedido), "the port was not forwarded first");

    let la = lado.dir.join("la-remoto.txt");
    tela.manda(format!("printf conteudo > {}; {} abrir {}\r", la.display(), keep_bin().display(), la.display()).as_bytes());
    let fim = Instant::now() + Duration::from_secs(20);
    while lado.abertos().len() < 2 && Instant::now() < fim {
        std::thread::sleep(Duration::from_millis(50));
    }
    let copia = lado.abertos().get(1).cloned().unwrap_or_default();
    assert!(copia.starts_with(&lado.dir.join("tmp/keep-abrir").display().to_string()), "not copied over: {copia:?}");
    assert_eq!(std::fs::read_to_string(&copia).unwrap(), "conteudo");
    #[cfg(target_os = "macos")]
    {
        let marcado = Command::new("xattr").args(["-p", "com.apple.quarantine", &copia]).output().unwrap();
        assert!(marcado.status.success(), "not marked as downloaded");
    }
    tela.manda(b"\x1c");
    assert!(tela.espera(10, |t| t.contains("detached from")), "{:?}", tela.texto());
    assert!(sai(&mut cliente));
}

/// A forward kept up: it answers, the connection under it drops, and it answers again. Through a real sshd only:
/// the ssh of the test forwards nothing.
#[test]
fn o_encaminhamento_volta_depois_de_cair() {
    if std::env::var_os("KEEP_TESTE_SSH").is_none() {
        return;
    }
    use std::io::{Read as _, Write as _};
    let lado = Lado::novo("encaminha");
    // A service "there": it answers what it is sent in capitals.
    let servico = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let la = servico.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for mut c in servico.incoming().flatten() {
            let mut b = [0u8; 16];
            if let Ok(n) = c.read(&mut b) {
                let _ = c.write_all(&b[..n].to_ascii_uppercase());
            }
        }
    });
    let aqui = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let mut cmd = Command::new(keep_bin());
    cmd.args(["encaminhar", "-L", &format!("{aqui}:127.0.0.1:{la}"), &lado.host]);
    lado.env(&mut cmd);
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    let _grupo = Grupo(cmd.stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap());
    let responde = || {
        std::net::TcpStream::connect(("127.0.0.1", aqui))
            .and_then(|mut s| {
                s.set_read_timeout(Some(Duration::from_secs(2)))?;
                s.write_all(b"oi")?;
                let mut b = [0u8; 2];
                s.read_exact(&mut b)?;
                Ok(&b == b"OI")
            })
            .unwrap_or(false)
    };
    let espera = |segundos: u64, cond: &dyn Fn() -> bool| {
        let fim = Instant::now() + Duration::from_secs(segundos);
        while !cond() && Instant::now() < fim {
            std::thread::sleep(Duration::from_millis(100));
        }
        cond()
    };
    assert!(espera(30, &responde), "the forward never answered");
    let (vezes, pid) = lado.ultima(" -N ").expect("the forward's ssh in the log");
    assert!(Command::new("kill").args(["-9", &pid.to_string()]).status().unwrap().success());
    assert!(espera(60, &|| lado.ultima(" -N ").is_some_and(|(n, _)| n > vezes) && responde()), "it did not come back");
}

/// A named host answered here, as the apps reach it: the questions of the protocol and a new tab, through
/// `keep host servir` at its local address (the user's alone); and an app's surface attaching to `host:workspace`
/// through `.keep-attach`.
#[test]
fn o_host_nomeado_atende_aqui_para_os_apps() {
    let lado = Lado::novo("serve");
    let nome = format!("teste-{}", std::process::id());
    assert!(lado.keep(&["host", "add", &nome, &lado.host]).status.success());
    let endereco = PathBuf::from(format!("/tmp/keep-ssh-{}/host-{nome}.sock", unsafe { libc::geteuid() }));
    let mut cmd = Command::new(keep_bin());
    cmd.args(["host", "servir", &nome]).stdin(std::process::Stdio::null());
    lado.env(&mut cmd);
    let _servir = Encerra(cmd.spawn().unwrap());
    let fim = Instant::now() + Duration::from_secs(10);
    while !endereco.exists() && Instant::now() < fim {
        std::thread::sleep(Duration::from_millis(25));
    }
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(std::fs::metadata(&endereco).unwrap().permissions().mode() & 0o777, 0o600, "the user's alone");
    let pergunta = |msg: keep_proto::ClientMsg| {
        let mut s = std::os::unix::net::UnixStream::connect(&endereco).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
        msg.write(&mut s).unwrap();
        keep_proto::ServerMsg::read(&mut s).unwrap()
    };
    let nova = keep_proto::ClientMsg::NewTab {
        workspace: "via-app".into(),
        cwd: None,
        cols: 80,
        rows: 24,
        split_of: 0,
        split_dir: keep_proto::SPLIT_NONE,
    };
    assert!(matches!(pergunta(nova), Some(keep_proto::ServerMsg::TabCreated { .. })));
    match pergunta(keep_proto::ClientMsg::List4) {
        Some(keep_proto::ServerMsg::Workspaces4(_, lista)) => assert!(lista.iter().any(|w| w.name == "via-app")),
        outra => panic!("{outra:?}"),
    }

    // The surface of an app: `.keep-attach` names `host:workspace`, and the client attaches there.
    let pasta = lado.dir.join("superficie");
    std::fs::create_dir_all(&pasta).unwrap();
    std::fs::write(pasta.join(".keep-attach"), format!("{nome}:via-app\n")).unwrap();
    let (mut tela, mut cliente) = lado.pty_em(&[], Some(&pasta));
    assert!(tela.espera(30, |t| t.contains('$') || t.contains('#')), "no prompt there: {:?}", tela.texto());
    tela.manda(b"echo app-$((3*3))\r");
    assert!(tela.espera(20, |t| t.contains("app-9")), "{:?}", tela.texto());
    tela.manda(b"\x1c");
    assert!(tela.espera(10, |t| t.contains(&format!("detached from {nome}:via-app"))), "{:?}", tela.texto());
    assert!(sai(&mut cliente));
    drop(_servir);
    let _ = std::fs::remove_file(&endereco);
}

/// A process group of the test's, interrupted as Ctrl+C would, when the test ends.
struct Grupo(std::process::Child);

impl Drop for Grupo {
    fn drop(&mut self) {
        let _ = Command::new("kill").args(["-INT", &format!("-{}", self.0.id())]).status();
        let _ = self.0.wait();
    }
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

/// The rest of the control — rodar, dividir, quem, aba, api — run by the keep of another computer, with the input of
/// `api chamar` read here; and a keep there of before them asked its version and given none of them, which it would
/// read as the name of a workspace to open.
#[test]
fn o_controle_roda_la_e_o_keep_antigo_nada_recebe() {
    let lado = Lado::novo("controle");
    let host = lado.host.clone();
    let corridas = || std::fs::read_to_string(&lado.log).unwrap_or_default().lines().count();
    // The daemon there, with a workspace of one tab.
    let _la = Encerra(
        Command::new(keepd_bin())
            .env("KEEP_SOCKET", &lado.remoto)
            .env("SHELL", "/bin/sh")
            .env("HOME", lado.dir.join("home"))
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap(),
    );
    // Answering, not only there: a socket left by a daemon of an earlier test may still be in the folder.
    let responde = || {
        let out = Command::new(keep_bin()).args(["ls", "--json"]).env("KEEP_SOCKET", &lado.remoto).output();
        out.is_ok_and(|o| o.status.success())
    };
    let fim = Instant::now() + Duration::from_secs(10);
    while !responde() && Instant::now() < fim {
        std::thread::sleep(Duration::from_millis(50));
    }
    let criada = Command::new(keep_bin()).args(["new", "ctl"]).env("KEEP_SOCKET", &lado.remoto).output().unwrap();
    assert!(criada.status.success(), "{criada:?}");

    // quem, there: the keep and the daemon of that computer.
    let quem = lado.keep(&["quem", "--host", &host, "--json"]);
    assert_eq!(quem.status.code(), Some(0), "{quem:?}");
    let v = json(&quem);
    assert_eq!(v["socket"], lado.remoto.to_str().unwrap(), "{v}");
    // The daemon there answered, its version too (one of before 0.3.132 says none). Not compared with the keep's: the
    // keepd a `cargo test -p keep` runs is whatever was built last.
    assert!(v["daemon"]["pid"].as_u64().is_some() && v["daemon"]["versao"].is_string(), "{v}");

    // dividir, there: tab 1 gets a pane, numbered there.
    let d = lado.keep(&["dividir", "--host", &host, "ctl", "1", "--abaixo", "--json"]);
    assert_eq!(d.status.code(), Some(0), "{d:?}");
    assert_eq!(json(&d)["painelDe"], 1, "{d:?}");
    let painel = json(&d)["aba"].as_u64().unwrap().to_string();

    // rodar, there, in that pane: a `--host` after `--` is a word of the command. Its screen read back from here.
    let r = lado.keep(&[
        "rodar",
        &format!("--host={host}"),
        "ctl",
        &painel,
        "--esperar",
        "--tempo",
        "20",
        "--json",
        "--",
        "echo",
        "la-$((6*7))",
        "--host",
        "x",
    ]);
    assert_eq!(r.status.code(), Some(0), "{r:?}");
    let fim = Instant::now() + Duration::from_secs(10);
    let mut tela = String::new();
    while !tela.contains("la-42 --host x") && Instant::now() < fim {
        tela = String::from_utf8_lossy(&lado.keep(&["ver", "--host", &host, "ctl", &painel]).stdout).into_owned();
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(tela.contains("la-42 --host x"), "the command did not run there: {tela:?}");
    // A `--host` only after `--` is the command's: the command is this computer's (no daemon here), and no ssh runs.
    let antes = corridas();
    let aqui = lado.keep(&["rodar", "ctl", "1", "--json", "--", "echo", "--host", &host]);
    assert_eq!(aqui.status.code(), Some(4), "{aqui:?}");
    assert_eq!(corridas(), antes, "ssh was run for a command of this computer");

    // aba, there: a new tab in the workspace there, listed there.
    let nova = lado.keep(&["aba", "--host", &host, "nova", "ctl", "--json"]);
    assert_eq!(nova.status.code(), Some(0), "{nova:?}");
    let numero = json(&nova)["aba"].clone();
    let ls = json(&lado.keep(&["ls", "--host", &host, "--json"]));
    assert!(ls["abas"].as_array().unwrap().iter().any(|a| a["workspace"] == "ctl" && a["aba"] == numero), "{ls}");

    // estado, there: the tab it is told, marked there.
    let marcada =
        lado.keep(&["estado", "deploy lá", "--nivel", "concluido", "--workspace", "ctl", "--aba", "1", "--host", &host, "--json"]);
    assert_eq!(marcada.status.code(), Some(0), "{marcada:?}");
    let ls = json(&lado.keep(&["ls", "--host", &host, "--json"]));
    let primeira = ls["abas"].as_array().unwrap().iter().find(|a| a["workspace"] == "ctl" && a["aba"] == 1).cloned();
    assert_eq!(primeira.as_ref().map(|a| a["estadoDaAba"]["texto"].clone()), Some("deploy lá".into()), "{ls}");

    // api, there, its input read here: from a file of this computer, which the ssh command line never names, and from
    // standard input. The keep there checks it as its own.
    let arquivo = lado.dir.join("entrada.json");
    std::fs::write(&arquivo, format!(r#"{{"workspace": "ctl", "aba": {painel}}}"#)).unwrap();
    let antes = corridas();
    let v = lado.keep(&["api", "chamar", "ver", &format!("@{}", arquivo.display()), "--host", &host]);
    assert_eq!(v.status.code(), Some(0), "{v:?}");
    assert!(json(&v)["texto"].as_str().unwrap().contains("la-42"), "{v:?}");
    let log = std::fs::read_to_string(&lado.log).unwrap();
    let novas: Vec<&str> = log.lines().skip(antes).collect();
    assert!(novas.iter().any(|l| l.contains("chamar ver -")), "{novas:?}");
    assert!(novas.iter().all(|l| !l.contains("entrada.json")), "the file was named there: {novas:?}");
    let mut cmd = Command::new(keep_bin());
    cmd.args(["api", "chamar", "--host", &host, "ver", "-"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped());
    lado.env(&mut cmd);
    let mut filho = cmd.spawn().unwrap();
    let pedido = format!(r#"{{"workspace": "ctl", "aba": {painel}, "linhas": 50}}"#);
    filho.stdin.take().unwrap().write_all(pedido.as_bytes()).unwrap();
    let v = filho.wait_with_output().unwrap();
    assert_eq!(v.status.code(), Some(0), "{v:?}");
    assert!(json(&v)["texto"].as_str().unwrap().contains("la-42"), "{v:?}");
    let recusada = lado.keep(&["api", "chamar", "ver", r#"{"workspace": "ctl", "aba": 1, "nada": 1}"#, "--host", &host]);
    assert_eq!(recusada.status.code(), Some(2), "{recusada:?}");
    assert_eq!(json(&recusada)["erro"], "uso");
    // Longer than an input may be: refused here, before any ssh.
    let grande = lado.dir.join("grande.json");
    std::fs::write(&grande, format!(r#"{{"texto": "{}"}}"#, "x".repeat(300 * 1024))).unwrap();
    let antes = corridas();
    let longa = lado.keep(&["api", "chamar", "enviar", &format!("@{}", grande.display()), "--host", &host]);
    assert_eq!(longa.status.code(), Some(2), "{longa:?}");
    assert_eq!(json(&longa)["erro"], "uso");
    assert_eq!(corridas(), antes);

    // A keep there of before these commands: asked its version, and given none of them. A keep that only notes what
    // it is given, and says the version it is told to.
    let falso = |nome: &str, versao: &str| {
        let keep = lado.dir.join(format!("keep-{nome}"));
        let pedidos = lado.dir.join(format!("{nome}.log"));
        let script = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\n[ \"$1\" = --version ] && echo 'keep {versao}'\nexit 0\n",
            pedidos.display()
        );
        std::fs::write(&keep, script).unwrap();
        std::fs::set_permissions(&keep, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        (keep, pedidos)
    };
    let (antigo, pedidos) = falso("antigo", "0.0.1");
    let novos: [&[&str]; 6] = [
        &["dividir", "ctl", "1"],
        &["quem"],
        &["aba", "nova", "ctl"],
        &["api", "llms"],
        &["rodar", "ctl", "1"],
        &["estado", "x", "--workspace", "ctl", "--aba", "1"],
    ];
    for args in novos {
        let mut cmd = Command::new(keep_bin());
        cmd.arg(args[0]).args(["--host", &host, "--json"]).args(&args[1..]).stdin(std::process::Stdio::null());
        if args[0] == "rodar" {
            cmd.args(["--", "true"]);
        }
        lado.env(&mut cmd);
        let out = cmd.env("KEEP_REMOTO_KEEP", &antigo).output().unwrap();
        assert_eq!(out.status.code(), Some(5), "{args:?}: {out:?}");
        assert_eq!(json(&out)["erro"], "keep-antigo", "{args:?}");
    }
    let dito = std::fs::read_to_string(&pedidos).unwrap();
    assert_eq!(dito, "--version\n".repeat(6), "the old keep was given a command");
    // One of 0.3.132 knows quem, and not the --workspace and --aba of estado: given the one, only asked about the other.
    let (de_132, pedidos_132) = falso("132", "0.3.132");
    let roda = |args: &[&str]| {
        let mut cmd = Command::new(keep_bin());
        cmd.args(args).stdin(std::process::Stdio::null());
        lado.env(&mut cmd);
        cmd.env("KEEP_REMOTO_KEEP", &de_132).output().unwrap()
    };
    assert_eq!(roda(&["quem", "--host", &host, "--json"]).status.code(), Some(0));
    let out = roda(&["estado", "x", "--workspace", "ctl", "--aba", "1", "--host", &host, "--json"]);
    assert_eq!(out.status.code(), Some(5), "{out:?}");
    assert_eq!(json(&out)["erro"], "keep-antigo");
    assert_eq!(std::fs::read_to_string(&pedidos_132).unwrap(), "--version\nquem --json\n--version\n");
    // Said for a person without --json; and a command it has had since before --host goes to it as before.
    let mut cmd = Command::new(keep_bin());
    cmd.args(["dividir", "--host", &host, "ctl", "1"]).stdin(std::process::Stdio::null());
    lado.env(&mut cmd);
    let out = cmd.env("KEEP_REMOTO_KEEP", &antigo).output().unwrap();
    assert_eq!(out.status.code(), Some(5));
    let erro = String::from_utf8_lossy(&out.stderr);
    assert!(erro.contains("de antes da versão 0.3.132") && erro.contains("keep host instalar"), "{erro}");
    let mut cmd = Command::new(keep_bin());
    cmd.args(["ver", "--host", &host, "ctl", "1"]).stdin(std::process::Stdio::null());
    lado.env(&mut cmd);
    assert_eq!(cmd.env("KEEP_REMOTO_KEEP", &antigo).output().unwrap().status.code(), Some(0));
    assert!(std::fs::read_to_string(&pedidos).unwrap().ends_with("ver ctl 1\n"));

    // No keep there at all: said as for the other commands.
    let mut cmd = Command::new(keep_bin());
    cmd.args(["quem", "--host", &host, "--json"]).stdin(std::process::Stdio::null());
    lado.env(&mut cmd);
    let out = cmd.env("KEEP_REMOTO_KEEP", "/nao/existe/keep").output().unwrap();
    assert_eq!(out.status.code(), Some(5));
    assert_eq!(json(&out)["erro"], "sem-keep");
}

/// Stands in for ssh to a server that takes only a password (`KEEP_TESTE_SENHA_DO_SERVIDOR`): `ssh -G` says who signs
/// in, the password is asked of `SSH_ASKPASS` as ssh asks it (the question in `KEEP_TESTE_PERGUNTA`, when the test
/// gives another), and the command line then runs as in `FALSO_SSH`, in an environment without the askpass's: sshd
/// gives the command a new one.
const FALSO_SSH_COM_SENHA: &str = r#"#!/bin/sh
if [ "$1" = -G ]; then printf 'user teste\nhostname %s\nport 22\n' "$3"; exit 0; fi
printf '%s %s\n' "$$" "$*" >> "$KEEP_TESTE_LOG"
while [ "$1" != "--" ]; do shift; done
destino=$2
shift 2
dada=
padrao="teste@$destino's password: "
pergunta=${KEEP_TESTE_PERGUNTA:-$padrao}
if [ "$SSH_ASKPASS_REQUIRE" = force ] && [ -n "$SSH_ASKPASS" ]; then
    dada=$("$SSH_ASKPASS" "$pergunta") || echo "askpass recusou" >> "$KEEP_TESTE_LOG"
fi
if [ -z "$dada" ] || [ "$dada" != "$KEEP_TESTE_SENHA_DO_SERVIDOR" ]; then
    [ -n "$dada" ] && echo "askpass deu outra" >> "$KEEP_TESTE_LOG"
    echo "teste@$destino: Permission denied (publickey,password)." >&2
    exit 255
fi
echo "askpass deu a senha" >> "$KEEP_TESTE_LOG"
unset SSH_ASKPASS SSH_ASKPASS_REQUIRE KEEP_ASKPASS KEEP_ASKPASS_DESTINO
KEEP_SOCKET="$KEEP_TESTE_SOCKET_REMOTO"
HOME="$KEEP_TESTE_HOME"
export KEEP_SOCKET HOME
exec /bin/sh -c "$*"
"#;

/// The Keychain as the core reaches it, `security`, out of a folder of the test's (as in keep-ia's tests).
const FALSO_SECURITY: &str = "#!/bin/sh\nOP=\"$1\"; S=; X=\n\
     if [ \"$OP\" = -i ]; then IFS= read -r L; OP=${L%% *}; \
     S=$(printf %s \"$L\" | sed -n 's/.* -s \"\\([^\"]*\\)\".*/\\1/p'); \
     X=$(printf %s \"$L\" | sed -n 's/.* -X \"\\([0-9a-fA-F]*\\)\".*/\\1/p'); \
     else while [ $# -gt 0 ]; do case \"$1\" in -s) shift; S=\"$1\";; -X) shift; X=\"$1\";; esac; shift; done; fi\n\
     F=\"$KEEP_IA_TESTE_CHAVEIRO/$S\"\n\
     if [ \"$OP\" = add-generic-password ]; then printf %s \"$X\" | xxd -r -p > \"$F\"; exit 0; fi\n\
     [ -f \"$F\" ] || exit 44\n\
     [ \"$OP\" = delete-generic-password ] && { rm -f \"$F\"; exit 0; }\ncat \"$F\"\n";

/// A server that takes only a password: the apps get to it with the password the person kept in the Keep, linked to
/// the host, which ssh asks of `keep` itself (SSH_ASKPASS) — never on a command line — and which goes only to the
/// question of that host.
#[cfg(target_os = "macos")]
#[test]
fn o_servidor_que_so_entra_com_senha_entra_pela_senha_do_keep() {
    use std::os::unix::fs::PermissionsExt;
    let lado = Lado::novo("senha");
    let ssh = lado.dir.join("ssh-com-senha");
    std::fs::write(&ssh, FALSO_SSH_COM_SENHA).unwrap();
    std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).unwrap();
    let ia = lado.dir.join("ia");
    std::fs::create_dir_all(ia.join(".claude/contas")).unwrap();
    std::fs::create_dir_all(ia.join("chaveiro")).unwrap();
    let security = lado.dir.join("security");
    std::fs::write(&security, FALSO_SECURITY).unwrap();
    std::fs::set_permissions(&security, std::fs::Permissions::from_mode(0o755)).unwrap();
    let variaveis = |cmd: &mut Command| {
        lado.env(cmd);
        cmd.env("KEEP_SSH", &ssh)
            .env("KEEP_TESTE_SENHA_DO_SERVIDOR", "s3nh@ do servidor")
            .env("KEEP_IA_HOME", &ia)
            .env("KEEP_IA_ESTADO", ia.join("estado"))
            .env("KEEP_IA_SECURITY", &security)
            .env("KEEP_IA_TESTE_CHAVEIRO", ia.join("chaveiro"))
            .env("KEEP_IA_GERENTE_EXTERNO", "0");
    };
    let keep = |args: &[&str], entrada: Option<&str>, extra: &[(&str, &str)]| -> Output {
        let mut cmd = Command::new(keep_bin());
        cmd.args(args).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
        variaveis(&mut cmd);
        for (k, v) in extra {
            cmd.env(k, v);
        }
        cmd.stdin(if entrada.is_some() { std::process::Stdio::piped() } else { std::process::Stdio::null() });
        let mut filho = cmd.spawn().expect("keep");
        if let Some(texto) = entrada {
            filho.stdin.take().unwrap().write_all(texto.as_bytes()).unwrap();
        }
        filho.wait_with_output().expect("keep")
    };
    // A destination of this test's alone: the tries at it are counted beside the shared connections, and the other
    // tests' connections, getting in, would count them from nothing again.
    let nome = format!("senha-{}", std::process::id());
    let destino = format!("servidor-senha-{}", std::process::id());
    let tentativas = PathBuf::from(format!("/tmp/keep-ssh-{}/senha-{destino}", unsafe { libc::geteuid() }));
    assert!(keep(&["host", "add", &nome, &destino], None, &[]).status.success());

    // With no password, the apps' way in is refused, and says why.
    let sem = keep(&["host", "testar", &nome, "--json"], None, &[]);
    assert_eq!(sem.status.code(), Some(5));
    assert_eq!(json(&sem)["erro"], "senha", "{:?}", json(&sem));
    // A password the Keep does not keep is not linked.
    assert_eq!(keep(&["host", "senha", &nome, "servidor x"], None, &[]).status.code(), Some(3));

    // Kept in the Keep as the sheet keeps it, on standard input, and linked under the name as it is kept.
    let guardada = keep(&["ia", "senha", "guardar", "--nome", "servidor x"], Some("s3nh@ do servidor\n"), &[]);
    assert!(guardada.status.success(), "{:?}", String::from_utf8_lossy(&guardada.stdout));
    assert!(keep(&["host", "senha", &nome, "SERVIDOR X"], None, &[]).status.success());
    let hosts = std::fs::read_to_string(lado.dir.join("config/keep/hosts.json")).unwrap();
    assert!(hosts.contains(r#""senha": "servidor x""#) && !hosts.contains("s3nh@"), "{hosts}");
    let com = keep(&["host", "testar", &nome, "--json"], None, &[]);
    assert_eq!(com.status.code(), Some(0), "{:?}", String::from_utf8_lossy(&com.stderr));
    assert_eq!(json(&com)["senha"], "servidor x");

    // The apps' way in, `keep host servir`: a tab made there and listed through it.
    let endereco = PathBuf::from(format!("/tmp/keep-ssh-{}/host-{nome}.sock", unsafe { libc::geteuid() }));
    let _ = std::fs::remove_file(&endereco);
    let mut cmd = Command::new(keep_bin());
    cmd.args(["host", "servir", &nome]).stdin(std::process::Stdio::null());
    variaveis(&mut cmd);
    let servir = Encerra(cmd.spawn().unwrap());
    let fim = Instant::now() + Duration::from_secs(10);
    while !endereco.exists() && Instant::now() < fim {
        std::thread::sleep(Duration::from_millis(25));
    }
    let pergunta = |msg: keep_proto::ClientMsg| {
        let mut s = std::os::unix::net::UnixStream::connect(&endereco).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
        msg.write(&mut s).unwrap();
        keep_proto::ServerMsg::read(&mut s).unwrap()
    };
    let nova = keep_proto::ClientMsg::NewTab {
        workspace: "com-senha".into(),
        cwd: None,
        cols: 80,
        rows: 24,
        split_of: 0,
        split_dir: keep_proto::SPLIT_NONE,
    };
    assert!(matches!(pergunta(nova), Some(keep_proto::ServerMsg::TabCreated { .. })));
    match pergunta(keep_proto::ClientMsg::List4) {
        Some(keep_proto::ServerMsg::Workspaces4(_, lista)) => assert!(lista.iter().any(|w| w.name == "com-senha")),
        outra => panic!("{outra:?}"),
    }
    drop(servir);
    let _ = std::fs::remove_file(&endereco);

    // On no command line (the ssh's arguments, as the log has them), and given each time ssh asked.
    let log = std::fs::read_to_string(&lado.log).unwrap();
    assert!(!log.contains("s3nh@"), "{log}");
    assert!(log.matches("askpass deu a senha").count() >= 3, "{log}");

    // The question of another host — the host of a ProxyJump on the way, whose ssh asks the same program — gets
    // nothing, and neither does a host key to accept.
    for outra in ["teste@salto's password: ", "Are you sure you want to continue connecting (yes/no/[fingerprint])? "] {
        let antes = std::fs::read_to_string(&lado.log).unwrap().matches("askpass recusou").count();
        let salto = keep(&["host", "testar", &nome, "--json"], None, &[("KEEP_TESTE_PERGUNTA", outra)]);
        assert_eq!(json(&salto)["erro"], "senha");
        let depois = std::fs::read_to_string(&lado.log).unwrap().matches("askpass recusou").count();
        assert_eq!(depois, antes + 1, "{outra}");
    }

    // The server's password changed: the one kept does not get in, and that is what is said.
    let trocada = || keep(&["host", "testar", &nome, "--json"], None, &[("KEEP_TESTE_SENHA_DO_SERVIDOR", "outra")]);
    let primeira = trocada();
    assert_eq!(json(&primeira)["erro"], "senha");
    let dito = json(&primeira)["mensagem"].as_str().unwrap_or_default().to_string();
    assert!(dito.contains("“servidor x” do Keep não entrou"), "{dito}");
    // Refused, it is given once more and then no more: every try is a failed login there, and servers shut out an
    // address after a few. Nor is ssh let ask for it then — the login of an askpass that refused fails there all the
    // same — but kept from passwords, as with none linked. Linked again, it is tried again.
    let dadas = || std::fs::read_to_string(&lado.log).unwrap().matches("askpass deu outra").count();
    let ultima = || {
        let log = std::fs::read_to_string(&lado.log).unwrap();
        log.lines().filter(|l| l.contains(" -- ")).next_back().unwrap_or_default().to_string()
    };
    assert_eq!(dadas(), 1);
    assert_eq!(json(&trocada())["erro"], "senha");
    assert_eq!(dadas(), 2);
    assert_eq!(json(&trocada())["erro"], "senha");
    assert_eq!(dadas(), 2, "not a third time");
    let sem_senha = ultima();
    assert!(sem_senha.contains("BatchMode=yes") && !sem_senha.contains("NumberOfPasswordPrompts"), "{sem_senha}");
    assert!(keep(&["host", "senha", &nome, "servidor x"], None, &[]).status.success());
    assert_eq!(json(&trocada())["erro"], "senha");
    assert_eq!(dadas(), 3);

    // Unlinked, the host goes back to a key or the agent: no password is asked for.
    assert!(keep(&["host", "senha", &nome, "--nenhuma"], None, &[]).status.success());
    let desligada = keep(&["host", "testar", &nome, "--json"], None, &[]);
    assert_eq!((json(&desligada)["erro"].as_str(), json(&desligada)["senha"].is_null()), (Some("senha"), true));
    assert_eq!(dadas(), 3);
    assert!(keep(&["host", "rm", &nome], None, &[]).status.success());
    let _ = std::fs::remove_file(&tentativas);
}

/// A Windows server (`keep host add … --windows`): the line goes for the shell of its OpenSSH — the keep's path and
/// the words as they are, with no `sh` — and a word that shell would read its own way is refused before ssh is run.
/// The ssh of the test runs the line with `sh`, which reads a line of plain words as `cmd` does.
#[test]
fn o_servidor_windows_recebe_a_linha_do_cmd() {
    let lado = Lado::novo("windows");
    let add = lado.keep(&["host", "add", "win", &lado.host, "--windows"]);
    assert!(add.status.success(), "{}", String::from_utf8_lossy(&add.stderr));
    let ls = lado.keep(&["host", "ls", "--json"]);
    let hosts: serde_json::Value = serde_json::from_slice(&ls.stdout).unwrap();
    assert_eq!(hosts["hosts"][0]["windows"], true, "{hosts}");
    let keep = keep_bin().display().to_string();
    let ultima_linha = || std::fs::read_to_string(&lado.log).unwrap_or_default().lines().last().map(str::to_string);

    // The bridge, as the apps reach it: it answers.
    let testar = lado.keep(&["host", "testar", "win", "--json"]);
    let disse = format!("{}{}", String::from_utf8_lossy(&testar.stdout), String::from_utf8_lossy(&testar.stderr));
    assert!(testar.status.success(), "{disse}");
    let linha = ultima_linha().unwrap();
    assert!(linha.ends_with(&format!("-- {} {keep} ponte", lado.host)), "{linha}");

    // A command run there: the keep there answers it (no keepd runs there, which it says itself).
    let ls = lado.keep(&["ls", "--host", "win", "--json"]);
    let disse = String::from_utf8_lossy(&ls.stdout).to_string();
    assert_eq!(ls.status.code(), Some(4), "{disse}{}", String::from_utf8_lossy(&ls.stderr));
    assert!(disse.contains("\"sem-keepd\""), "{disse}");
    let linha = ultima_linha().unwrap();
    assert!(linha.ends_with(&format!("-- {} {keep} ls --json", lado.host)), "{linha}");
    assert!(!linha.contains("sh -c"), "{linha}");

    // A word with a space, or one cmd expands: refused, and ssh never run.
    let antes = std::fs::read_to_string(&lado.log).unwrap().lines().count();
    for palavra in ["olá mundo", "%PATH%", "a&b"] {
        let enviar = lado.keep(&["enviar", "--host", "win", "ws", "1", palavra]);
        assert_eq!(enviar.status.code(), Some(2), "{palavra}");
        assert!(String::from_utf8_lossy(&enviar.stderr).contains("servidor Windows"), "{palavra}");
    }
    assert_eq!(std::fs::read_to_string(&lado.log).unwrap().lines().count(), antes);

    // What needs a sh there says so, and does not try.
    let instalar = lado.keep(&["host", "instalar", "win"]);
    assert_eq!(instalar.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&instalar.stderr).contains("pasta bin"));
    std::fs::write(lado.dir.join("um.txt"), "um").unwrap();
    let cp = lado.keep(&["cp", lado.dir.join("um.txt").to_str().unwrap(), "win:um.txt"]);
    assert_eq!(cp.status.code(), Some(2));
    assert_eq!(std::fs::read_to_string(&lado.log).unwrap().lines().count(), antes);

    // Named again without --windows, it is a server of sh again.
    lado.keep(&["host", "add", "win", &lado.host]);
    let testar = lado.keep(&["host", "testar", "win"]);
    assert!(testar.status.success());
    assert!(ultima_linha().unwrap().contains("sh -c"));
}
