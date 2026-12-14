//! The Keep of another computer, reached by ssh (docs/remoto.md).
//!
//! No port and no login of its own: `ssh <host> keep ponte` runs the `keep` there as a bridge between its standard
//! input and output and the daemon's socket, so ssh is the transport and its login the only one. The daemon takes
//! only its own user's connections (`net::peer_is_owner`): a login reaches that user's tabs and no one else's. Every
//! connection the client makes — a list, an attach — is one more session over one shared ssh connection
//! (`ControlMaster`): a channel each, not a handshake each.
//!
//! Here the bridge is one end of a socket pair whose other end is ssh's standard input and output: the client talks
//! to it as it talks to the daemon's own socket, and nothing above this module knows the difference. An attach goes
//! through a relay that makes the connection again when it drops (`conecta_refazendo`). A host may have a name of
//! its own (`keep host add`), kept in `~/.config/keep/hosts.json`; one paired by a code (`keep host adicionar`) signs
//! in with Keep's own key of this computer and trusts only the host key of the code (`opcoes_ssh`).

use std::io::{self, Read, Write};
#[cfg(unix)]
use std::os::fd::OwnedFd;
#[cfg(unix)]
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[cfg(unix)]
use keep_proto::{ClientMsg, ServerMsg};
// Shared with the Android app, which runs the same line over its own ssh.
use keep_proto::comando_remoto;
use keep_proto::copia::{CONFIRMA, DESCARTA, RECEBE, script};
use serde_json::{Value, json};

/// What the bridge writes first, once it holds a connection to the daemon: whatever comes before it is the noise of
/// the remote shell's startup files, whatever comes after it is the protocol.
const MARCA: &[u8] = keep_proto::MARCA_DA_PONTE;
/// The most noise skipped while looking for the mark.
const RUIDO_MAX: usize = 64 * 1024;
/// The exit code of `keep ls --host` (and of the other commands run there) when ssh did not get there, or found no
/// `keep` there.
pub const SEM_CONEXAO: i32 = 5;
/// The frames the relay looks into, header included: the small ones — an attached, an ended, a resize. The output of
/// the tabs passes through it as it came.
#[cfg(unix)]
const PEQUENO: usize = 5 + 64;
/// The longest wait between two tries at making a dropped connection again.
const ESPERA_MAX: Duration = Duration::from_secs(10);

/// `<host>:<workspace>`, as `keep` reads its argument: the host a named host or an ssh destination (`user@host`, or
/// a `Host` of `~/.ssh/config`); the workspace empty for the picker, there.
#[cfg(unix)]
pub fn alvo(arg: &str) -> Option<(&str, &str)> {
    let (host, ws) = arg.split_once(':')?;
    destino_valido(host).then_some((host, ws))
}

/// A destination ssh reads as one, and only as one: never an option (`-oProxyCommand=…`), never two words.
pub(crate) fn destino_valido(host: &str) -> bool {
    !host.is_empty() && !host.starts_with('-') && host.chars().all(|c| c.is_ascii_alphanumeric() || "._@%+-".contains(c))
}

/// Whether `args` say `--host` before a `--`: what follows a `--` is a command's own words (`keep rodar … -- CMD`).
pub fn tem_host(args: &[String]) -> bool {
    args.iter().take_while(|a| *a != "--").any(|a| a == "--host" || a.starts_with("--host="))
}

/// `--host H` or `--host=H` among `args`, before a `--`: the host, and the arguments without it. `None` when there is
/// no `--host`.
pub fn opcao_host(args: &[String]) -> Option<Result<(String, Vec<String>), String>> {
    let fim = args.iter().position(|a| a == "--").unwrap_or(args.len());
    let i = args[..fim].iter().position(|a| a == "--host" || a.starts_with("--host="))?;
    let (host, depois) = match args[i].strip_prefix("--host=") {
        Some(h) => (h.to_string(), i + 1),
        None => match args.get(i + 1) {
            Some(h) => (h.clone(), i + 2),
            None => return Some(Err("--host pede um computador (user@host, ou um Host do ~/.ssh/config)".into())),
        },
    };
    if !destino_valido(&host) {
        return Some(Err(format!("“{host}” não é um destino do ssh")));
    }
    let mut resto = args[..i].to_vec();
    resto.extend_from_slice(&args[depois..]);
    Some(Ok((host, resto)))
}

// ------------------------------------------------------------------------------------------------ the connection

/// A connection to the daemon of `host`, through `keep ponte` there. `subir` starts that daemon when it is not
/// running, as `keep` does here.
#[cfg(unix)]
pub fn conecta(host: &str, subir: bool) -> io::Result<UnixStream> {
    conecta_com(host, subir, true)
}

/// `interativo` lets ssh ask for a password or a passphrase and say what went wrong; a try at making a dropped
/// connection again does neither (`BatchMode`, or the password linked to the host): it runs under a tab drawn on the
/// screen.
#[cfg(unix)]
fn conecta_com(host: &str, subir: bool, interativo: bool) -> io::Result<UnixStream> {
    let (nosso, deles) = UnixStream::pair()?;
    let args: &[&str] = if subir { &["ponte", "--subir"] } else { &["ponte"] };
    let mut cmd = ssh(host, args, interativo);
    cmd.stdin(Stdio::from(OwnedFd::from(deles.try_clone()?))).stdout(Stdio::from(OwnedFd::from(deles)));
    if !interativo {
        cmd.stderr(Stdio::null());
    }
    let filho = cmd.spawn();
    // From here the other end lives in ssh alone: when ssh goes, this one reads the end of the stream.
    drop(cmd);
    let mut filho = filho.map_err(|e| io::Error::new(e.kind(), format!("não consegui rodar o ssh ({e})")))?;
    match espera_marca(&mut &nosso) {
        Ok(()) => {
            entrou(host);
            // Reaped when the connection ends, so that no ssh is left a zombie in a client that goes on.
            std::thread::spawn(move || {
                let _ = filho.wait();
            });
            Ok(nosso)
        }
        Err(erro) => {
            drop(nosso);
            let saida = filho.wait().ok();
            Err(io::Error::other(explica(host, saida, &erro)))
        }
    }
}

/// A connection to a tab of `host` that outlives the network: when the bridge drops with the tab still open and the
/// client still here, the connection is made again and the same tab asked for, at the size the client said last.
/// The daemon there answers any attach with the whole screen, and the client paints it as it paints a resync; until
/// then it shows a line saying the connection dropped. Keys typed meanwhile go nowhere: sent late, they could do
/// what nobody means any more.
#[cfg(unix)]
pub fn conecta_refazendo(host: &str) -> io::Result<UnixStream> {
    let ponte = conecta(host, true)?;
    let (cliente, nosso) = UnixStream::pair()?;
    let host = host.to_string();
    std::thread::spawn(move || revezar(&host, nosso, ponte));
    Ok(cliente)
}

/// What the relay keeps of a connection to ask for it again.
#[cfg(unix)]
#[derive(Default)]
struct Pedido {
    /// The client's first message: only an attach is asked for again.
    abertura: Option<ClientMsg>,
    /// The size the client said last.
    tamanho: Option<(u16, u16)>,
    /// The tab the daemon put it on: the same one is asked for, not whichever comes first.
    aba: Option<u32>,
    cliente_foi: bool,
    aba_acabou: bool,
}

#[cfg(unix)]
impl Pedido {
    fn nota_do_cliente(&mut self, quadro: &[u8]) {
        if self.abertura.is_none() {
            self.abertura = ClientMsg::read(&mut &quadro[..]).ok().flatten();
        } else if quadro.len() <= PEQUENO {
            if let Ok(Some(ClientMsg::Resize { cols, rows })) = ClientMsg::read(&mut &quadro[..]) {
                self.tamanho = Some((cols, rows));
            }
        }
    }

    fn nota_do_daemon(&mut self, quadro: &[u8]) {
        if quadro.len() <= PEQUENO {
            match ServerMsg::read(&mut &quadro[..]) {
                Ok(Some(ServerMsg::Attached { tab })) => self.aba = Some(tab),
                Ok(Some(ServerMsg::Ended)) => self.aba_acabou = true,
                _ => {}
            }
        }
    }

    /// The attach to send on a new connection: none for a client that has gone, a tab that ended, or a connection
    /// that was not an attach the daemon took.
    fn de_novo(&self) -> Option<ClientMsg> {
        match &self.abertura {
            Some(ClientMsg::Attach { workspace, cols, rows, .. }) if !self.cliente_foi && !self.aba_acabou => {
                let (cols, rows) = self.tamanho.unwrap_or((*cols, *rows));
                Some(ClientMsg::Attach { workspace: workspace.clone(), tab: self.aba?, cols, rows })
            }
            _ => None,
        }
    }
}

/// Relay frames between the client and the bridge, and make the bridge again when it drops (`conecta_refazendo`).
#[cfg(unix)]
fn revezar(host: &str, cliente: UnixStream, ponte: UnixStream) {
    let pedido = Arc::new(Mutex::new(Pedido::default()));
    let Ok(atual) = ponte.try_clone() else { return };
    let atual = Arc::new(Mutex::new(atual));
    // The client's frames, to whichever bridge is current. One that has dropped takes nothing.
    if let Ok(mut de) = cliente.try_clone() {
        let (pedido, atual) = (Arc::clone(&pedido), Arc::clone(&atual));
        std::thread::spawn(move || {
            while let Ok(Some(q)) = quadro(&mut de) {
                pedido.lock().unwrap().nota_do_cliente(&q);
                let _ = atual.lock().unwrap().write_all(&q);
            }
            pedido.lock().unwrap().cliente_foi = true;
            let _ = atual.lock().unwrap().shutdown(std::net::Shutdown::Both);
        });
    }
    let (mut ponte, mut para) = (ponte, cliente);
    loop {
        while let Ok(Some(q)) = quadro(&mut ponte) {
            pedido.lock().unwrap().nota_do_daemon(&q);
            if para.write_all(&q).is_err() {
                pedido.lock().unwrap().cliente_foi = true;
                break;
            }
        }
        let Some(de_novo) = pedido.lock().unwrap().de_novo() else {
            let _ = para.shutdown(std::net::Shutdown::Both);
            return;
        };
        let aviso = format!("\r\n\x1b[0m[keep] a conexão com {host} caiu; refazendo (Ctrl+\\ desanexa)\r\n");
        let _ = ServerMsg::Output(aviso.into_bytes()).write(&mut para);
        let mut espera = Duration::from_secs(1);
        ponte = loop {
            if pedido.lock().unwrap().cliente_foi {
                let _ = para.shutdown(std::net::Shutdown::Both);
                return;
            }
            if let Ok(mut nova) = conecta_com(host, true, false) {
                if de_novo.write(&mut nova).is_ok() {
                    break nova;
                }
            }
            std::thread::sleep(espera);
            espera = (espera * 2).min(ESPERA_MAX);
        };
        if let Ok(nova) = ponte.try_clone() {
            *atual.lock().unwrap() = nova;
        }
    }
}

/// One frame as it came, header and all (`[tag][len: u32 be][payload]`, keep_proto); `None` at a clean end.
#[cfg(unix)]
fn quadro(r: &mut impl Read) -> io::Result<Option<Vec<u8>>> {
    let mut q = vec![0u8; 5];
    match r.read_exact(&mut q) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let len = u32::from_be_bytes([q[1], q[2], q[3], q[4]]) as usize;
    if len > keep_proto::MAX_FRAME {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "quadro grande demais"));
    }
    q.resize(5 + len, 0);
    r.read_exact(&mut q[5..])?;
    Ok(Some(q))
}

/// The commands a `keep` of before them reads as the name of a workspace, and opens one by that name: run on another
/// computer only once the `keep` there says it is at least the version that brought them. A command added at the top
/// level goes here; one added under these (`keep aba …`, `keep api …`) is refused there by a keep that lacks it.
/// `estado` is older, but from another computer it only marks a tab it is told (`--workspace` and `--aba`, 0.3.133):
/// a session of ssh is no tab.
const DESDE: &[(&str, (u32, u32, u32))] = &[
    ("rodar", (0, 3, 132)),
    ("dividir", (0, 3, 132)),
    ("quem", (0, 3, 132)),
    ("aba", (0, 3, 132)),
    ("api", (0, 3, 132)),
    ("estado", (0, 3, 133)),
    ("workspace", (0, 3, 188)),
];

/// `keep <args>` run on `host`, its output on this one's and `entrada`, when given, on its standard input: its exit
/// code, or `SEM_CONEXAO` (said in JSON with `json`) when ssh did not get there, found no `keep` there, or found one
/// of before the command (`DESDE`), which is then never given it.
pub fn executa(host: &str, args: &[String], json: bool, entrada: Option<Vec<u8>>) -> i32 {
    let destino = destino(host);
    if e_windows(&destino) {
        let keep = std::env::var("KEEP_REMOTO_KEEP").unwrap_or_else(|_| KEEP_NO_WINDOWS.into());
        let palavras: Vec<&str> = args.iter().map(String::as_str).collect();
        if linha_windows(&keep, &palavras).is_none() {
            let mensagem = format!(
                "{host} é um servidor Windows: cada palavra vai só com letras, dígitos e ._:/\\=+-@ (o shell de lá leria o resto a seu modo)"
            );
            if json {
                println!("{}", json!({ "ok": false, "erro": "palavra", "mensagem": mensagem }));
            } else {
                eprintln!("keep: {mensagem}");
            }
            return 2;
        }
    }
    if let Some(comando) = args.first() {
        if let Err((erro, mensagem)) = conhece(&destino, host, comando) {
            return nao_rodou(json, erro, &mensagem);
        }
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let mut cmd = ssh(&destino, &args, true);
    cmd.stdin(if entrada.is_some() { Stdio::piped() } else { Stdio::null() });
    let fim = cmd.spawn().and_then(|mut filho| {
        if let (Some(bytes), Some(mut la)) = (entrada, filho.stdin.take()) {
            // Written while it runs: a keep there that reads no further ends the pipe, which is no error here.
            std::thread::spawn(move || {
                let _ = la.write_all(&bytes);
            });
        }
        filho.wait()
    });
    match fim.map(|s| s.code()) {
        Err(e) => nao_rodou(json, "sem-ssh", &format!("não consegui rodar o ssh ({e})")),
        Ok(Some(255)) => nao_rodou(json, "sem-conexao", &format!("o ssh não chegou a {host}")),
        // 127 where there is none; 126 where there is one that does not run there, and from the `sh` of a Mac.
        Ok(Some(126 | 127)) => nao_rodou(json, "sem-keep", &sem_keep(host)),
        Ok(codigo) => codigo.unwrap_or(1),
    }
}

/// A command that did not run on another computer, said as `keep` says its errors: in JSON with `json`.
fn nao_rodou(json: bool, erro: &str, mensagem: &str) -> i32 {
    if json {
        println!("{}", json!({ "ok": false, "erro": erro, "mensagem": mensagem }));
    } else {
        eprintln!("keep: {mensagem}");
    }
    SEM_CONEXAO
}

/// Whether the `keep` of `host` (reached at `destino`) knows `comando`: asked for its version first when the command
/// is one of `DESDE`; any other goes as it is.
fn conhece(destino: &str, host: &str, comando: &str) -> Result<(), (&'static str, String)> {
    let Some(&(_, desde)) = DESDE.iter().find(|(c, _)| *c == comando) else { return Ok(()) };
    let mut cmd = ssh(destino, &["--version"], true);
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::inherit());
    let saida = cmd.output().map_err(|e| ("sem-ssh", format!("não consegui rodar o ssh ({e})")))?;
    let la = match saida.status.code() {
        Some(255) => return Err(("sem-conexao", format!("o ssh não chegou a {host}"))),
        Some(126 | 127) => return Err(("sem-keep", sem_keep(host))),
        Some(0) => versao_dita(&String::from_utf8_lossy(&saida.stdout)),
        _ => None,
    };
    let Some(la) = la else {
        return Err(("sem-keep", format!("o keep de {host} não disse a sua versão (keep --version)")));
    };
    if la < desde {
        let (a, b, c) = desde;
        return Err((
            "keep-antigo",
            format!(
                "o keep de {host} é de antes da versão {a}.{b}.{c}, de que keep {comando} --host precisa: atualize-o (keep host instalar {host})"
            ),
        ));
    }
    Ok(())
}

/// The version in what `keep --version` printed: the line `keep X.Y.Z`, after whatever the startup files of the shell
/// there printed before it. Every keep says it; one of before 0.3.132 says the `0.0.1` of its crate.
fn versao_dita(saida: &str) -> Option<(u32, u32, u32)> {
    saida.lines().find_map(|l| versao(l.trim().strip_prefix("keep ")?))
}

/// `X.Y.Z`, as numbers that compare.
fn versao(s: &str) -> Option<(u32, u32, u32)> {
    let mut partes = s.trim().split('.').map(|p| p.parse::<u32>().ok());
    let v = (partes.next()??, partes.next()??, partes.next()??);
    partes.next().is_none().then_some(v)
}

/// `keep ponte [--subir] [--cede=<s>]`, run on the server by ssh for `conecta`: this standard input and output joined to the
/// daemon's socket, once the mark is written. `--subir` starts the daemon first, when it is not running. On a Windows
/// server the daemon listens on a named pipe, and the bridge is the same: OpenSSH gives it pipes, not a console.
pub fn ponte(args: &[String]) -> i32 {
    let socket = keep_proto::socket_path();
    if args.iter().any(|a| a == "--subir") {
        if let Err(e) = crate::ensure_daemon(&socket) {
            eprintln!("keep: {e:#}");
            return 4;
        }
    }
    let daemon = match keep_proto::net::connect(&socket) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("keep: o Keep não está rodando aqui ({}: {e})", socket.display());
            return 4;
        }
    };
    // A phone's tab: a window here that shows it keeps its size, and the phone is told the grid it draws. Elsewhere
    // there is no telling what shows it, and the phone, not told that it is settled here, settles it itself.
    #[cfg(target_os = "macos")]
    if args.iter().any(|a| a.starts_with("--cede=")) {
        return crate::cede::ponte(daemon);
    }
    let mut saida = io::stdout().lock();
    if saida.write_all(MARCA).and_then(|_| saida.flush()).is_err() {
        return 1;
    }
    let Ok(mut entrada) = daemon.try_clone() else { return 1 };
    std::thread::spawn(move || {
        let mut stdin = io::stdin().lock();
        // For the bridge of a phone on the same tab: one of another computer is on it (`cede`).
        #[cfg(target_os = "macos")]
        {
            let Ok(Some(msg)) = ClientMsg::read(&mut stdin) else {
                let _ = entrada.shutdown(std::net::Shutdown::Both);
                return;
            };
            if let ClientMsg::Attach { workspace, tab, .. } = &msg {
                crate::cede::anota(workspace, *tab, crate::cede::Mostra::Longe);
            }
            let _ = msg.write(&mut entrada);
        }
        let _ = io::copy(&mut stdin, &mut entrada);
        // The client has gone: the daemon hears it as it hears a client's own socket close.
        let _ = entrada.shutdown(std::net::Shutdown::Write);
    });
    let mut daemon = daemon;
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        match daemon.read(&mut buf) {
            Ok(0) => return 0,
            Ok(n) => {
                if saida.write_all(&buf[..n]).and_then(|_| saida.flush()).is_err() {
                    return 0;
                }
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return 0,
        }
    }
}

/// The ssh that reaches `host` and runs `keep <args>` there (`linha_do_keep`).
fn ssh(host: &str, args: &[&str], interativo: bool) -> Command {
    ssh_linha(host, &linha_do_keep(host, args), interativo)
}

/// The line that runs `keep <args>` on `destino`: from `~/.local/bin` (where it goes without root, docs/remoto.md) or
/// else the PATH, by `sh`; on a Windows server (`keep host add … --windows`), the `keep.exe` of
/// `%USERPROFILE%\.local\bin`, by the shell of its OpenSSH. On a host paired by a code, where the code said it is;
/// `KEEP_REMOTO_KEEP`, a full path, says where it is when somewhere else.
fn linha_do_keep(destino: &str, args: &[&str]) -> String {
    let keep = std::env::var("KEEP_REMOTO_KEEP").ok().or_else(|| pareamento_de(destino).and_then(|(_, p)| p.keep));
    if e_windows(destino) {
        // A word that shell would read its own way never gets here, `executa` refuses it first and says why; should
        // one get here all the same, `exit 2` is a line both shells of Windows read as a failure, and nothing else.
        return linha_windows(keep.as_deref().unwrap_or(KEEP_NO_WINDOWS), args).unwrap_or_else(|| "exit 2".into());
    }
    comando_remoto(keep.as_deref().unwrap_or("keep"), args)
}

/// Where the `keep` of a Windows server is, from the folder its OpenSSH starts a session in, the user's own: as
/// `~/.local/bin` elsewhere. A path from there reads the same in `cmd` and in PowerShell, where `%USERPROFILE%` would
/// be `cmd`'s alone.
const KEEP_NO_WINDOWS: &str = r".local\bin\keep.exe";

/// The line for a Windows server: `<programa> <args>` as they are, with no `sh` and no quotes, because its shell
/// (`cmd`, or PowerShell when the server was set to it) reads quotes, `%`, `^`, `&`, `$` and the rest each its own
/// way. So each word must be one neither reads: letters, digits and `._:/\=+-@`, not starting with `@`. `None` when
/// one is not.
fn linha_windows(programa: &str, args: &[&str]) -> Option<String> {
    let palavras: Vec<&str> = std::iter::once(programa).chain(args.iter().copied()).collect();
    palavras.iter().all(|p| palavra_windows(p)).then(|| palavras.join(" "))
}

fn palavra_windows(p: &str) -> bool {
    !p.is_empty() && !p.starts_with('@') && p.chars().all(|c| c.is_ascii_alphanumeric() || r"_.:/\=+-@".contains(c))
}

/// The ssh that reaches `host` and has the shell there read `linha`.
fn ssh_linha(host: &str, linha: &str, interativo: bool) -> Command {
    let mut cmd = Command::new(std::env::var_os("KEEP_SSH").unwrap_or_else(|| "ssh".into()));
    // No terminal: the stream is the protocol's. No agent and no X11 forwarded: the bridge needs neither. No escape
    // character: a `~.` in the stream is data. Neither the forwards nor the remote command the person's config gives
    // this host: those are for their own ssh.
    cmd.args(["-T", "-a", "-x", "-e", "none", "-o", "ClearAllForwardings=yes", "-o", "RemoteCommand=none"]);
    // A connection gone dead noticed in about 15 s, for the relay to make it again; a host that does not answer given
    // up after 20 s.
    cmd.args(["-o", "ServerAliveInterval=5", "-o", "ServerAliveCountMax=3", "-o", "ConnectTimeout=20"]);
    cmd.args(opcoes_do_pareado(host));
    // Nobody to ask: a key or the agent, or the password linked to the host (`keep host senha`), which ssh asks of
    // this same program (`askpass`) and reads on a pipe of its own — never a command line, never a log. One prompt a
    // connection, and only while the password has not been refused too often (`pode_tentar`). ssh asks the program
    // anything it would ask a person, and it answers only this host's password: a host key ssh does not know yet is a
    // no, as `BatchMode` says.
    if !interativo {
        match senha_de(host).filter(|s| pode_tentar(host, s)).zip(std::env::current_exe().ok()) {
            Some((senha, keep)) => {
                cmd.env("SSH_ASKPASS", keep).env("SSH_ASKPASS_REQUIRE", "force");
                cmd.env(ASKPASS, senha).env(ASKPASS_DESTINO, host);
                cmd.args(["-o", "BatchMode=no", "-o", "NumberOfPasswordPrompts=1"]);
            }
            None => {
                cmd.args(["-o", "BatchMode=yes"]);
            }
        }
    }
    // One connection to the host for every session, kept for 10 minutes after the last one ends.
    match pasta_de_controle() {
        Some(dir) => cmd.args([
            "-o".to_string(),
            "ControlMaster=auto".to_string(),
            "-o".to_string(),
            format!("ControlPath={}/%C", dir.display()),
            "-o".to_string(),
            "ControlPersist=600".to_string(),
        ]),
        None => cmd.args(["-o", "ControlMaster=no"]),
    };
    cmd.arg("--").arg(host).arg(linha);
    cmd
}

/// `/tmp/keep-ssh-<uid>`, for the sockets of the shared connections: the user's alone (made 0700; one that is
/// somebody else's, or open to anybody else, is not used), and short — a socket's path has room for about a hundred
/// bytes, and ssh adds 40 for `%C` and 17 more while making it.
#[cfg(unix)]
fn pasta_de_controle() -> Option<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    let uid = unsafe { libc::geteuid() };
    let dir = PathBuf::from(format!("/tmp/keep-ssh-{uid}"));
    let _ = std::fs::DirBuilder::new().mode(0o700).create(&dir);
    let m = std::fs::symlink_metadata(&dir).ok()?;
    (m.is_dir() && m.uid() == uid && m.mode() & 0o077 == 0).then_some(dir)
}

/// The ssh of Windows has no shared connections: each session makes its own.
#[cfg(windows)]
fn pasta_de_controle() -> Option<PathBuf> {
    None
}

/// Read up to the bridge's mark, and not a byte further: what follows is the daemon's.
fn espera_marca(r: &mut impl Read) -> io::Result<()> {
    let mut lido = Vec::new();
    let mut byte = [0u8; 1];
    while !lido.ends_with(MARCA) {
        if lido.len() >= RUIDO_MAX + MARCA.len() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "ruído demais antes da ponte"));
        }
        match r.read(&mut byte) {
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(_) => lido.push(byte[0]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// Why there is no bridge, for the person; ssh has said its own part on stderr already.
#[cfg(unix)]
fn explica(host: &str, saida: Option<std::process::ExitStatus>, erro: &io::Error) -> String {
    match saida.and_then(|s| s.code()) {
        Some(255) => format!("o ssh não chegou a {host}"),
        Some(126 | 127) => sem_keep(host),
        Some(4) => format!("o Keep não está rodando em {host}"),
        _ if erro.kind() == io::ErrorKind::InvalidData => {
            format!("{host} escreveu demais antes da ponte do Keep: os arquivos de início do shell de lá imprimem algo?")
        }
        Some(codigo) => format!("a ponte do Keep em {host} saiu com o código {codigo} (um keep de antes da ponte?)"),
        None => format!("a ponte do Keep em {host} parou ({erro})"),
    }
}

fn sem_keep(host: &str) -> String {
    format!("não há um keep que rode em {host}: nem em ~/.local/bin, nem no PATH (keep host instalar {host})")
}

// ------------------------------------------------------------------------------------------------ named hosts

/// Where the named hosts are kept: `$XDG_CONFIG_HOME/keep/hosts.json`, or `~/.config/keep/hosts.json`.
pub(crate) fn arquivo_hosts() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(|h| Path::new(&h).join(".config")))?;
    Some(base.join("keep").join("hosts.json"))
}

/// A host given a name with `keep host add`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Host {
    pub(crate) nome: String,
    /// What ssh is given: `user@host`, or a `Host` of `~/.ssh/config`.
    destino: String,
    /// The name of the password of Keep's Keychain it signs in with, for a server that takes only a password (`keep
    /// host senha`); none for one that takes a key or the agent.
    senha: Option<String>,
    /// A Windows server (`keep host add … --windows`): its OpenSSH runs the line with `cmd`, not `sh`.
    windows: bool,
    /// Paired by a code (`keep host adicionar`).
    pub(crate) pareamento: Option<Pareamento>,
}

/// What a host paired by a code (`keep host adicionar`) is reached with besides its destination. It signs in with
/// Keep's own key of this computer and trusts no host key but the code's, kept in Keep's `known_hosts` under
/// [`apelido`] of its name (`opcoes_ssh`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Pareamento {
    /// The port of its sshd.
    pub(crate) porta: u16,
    /// Where its `keep` is, as the code said (a Mac's is inside the app).
    pub(crate) keep: Option<String>,
}

/// The named hosts in `arquivo`, in the order they were added. One the file was given by hand that is not a
/// destination ssh reads as one is left out, as `keep host add` would have refused it.
fn hosts_em(arquivo: &Path) -> Vec<Host> {
    let Ok(texto) = std::fs::read(arquivo) else { return Vec::new() };
    let lista = serde_json::from_slice::<Value>(&texto).ok().and_then(|v| v.get("hosts")?.as_array().cloned());
    lista
        .unwrap_or_default()
        .iter()
        .filter_map(|h| {
            Some(Host {
                nome: h.get("nome")?.as_str()?.to_string(),
                destino: h.get("destino")?.as_str()?.to_string(),
                senha: h.get("senha").and_then(Value::as_str).map(str::to_string),
                windows: h.get("windows").and_then(Value::as_bool).unwrap_or(false),
                pareamento: h.get("pareado").and_then(|p| {
                    let porta = u16::try_from(p.get("porta")?.as_u64()?).ok().filter(|p| *p != 0)?;
                    let keep = p.get("keep").and_then(Value::as_str).filter(|k| keep_proto::pareamento::caminho_simples(k));
                    Some(Pareamento { porta, keep: keep.map(str::to_string) })
                }),
            })
        })
        .filter(|h| destino_valido(&h.nome) && destino_valido(&h.destino))
        .collect()
}

/// Written beside and renamed over: a reader never finds half a file.
fn grava_hosts_em(arquivo: &Path, lista: &[Host]) -> io::Result<()> {
    let pasta = arquivo.parent().ok_or_else(|| io::Error::other("sem pasta"))?;
    std::fs::create_dir_all(pasta)?;
    let hosts: Vec<Value> = lista.iter().map(json_do_host).collect();
    let temp = pasta.join(".hosts.json.novo");
    std::fs::write(&temp, format!("{:#}\n", json!({ "hosts": hosts })))?;
    std::fs::rename(&temp, arquivo)
}

fn json_do_host(h: &Host) -> Value {
    let mut v = json!({ "nome": h.nome, "destino": h.destino });
    if let Some(senha) = &h.senha {
        v["senha"] = json!(senha);
    }
    if h.windows {
        v["windows"] = json!(true);
    }
    if let Some(p) = &h.pareamento {
        v["pareado"] = json!({ "porta": p.porta });
        if let Some(keep) = &p.keep {
            v["pareado"]["keep"] = json!(keep);
        }
    }
    v
}

/// `nome` named for a computer paired by a code (`keep host adicionar`), in place of a host of that name.
#[cfg(unix)]
pub(crate) fn guarda_pareado(nome: &str, destino: &str, pareamento: Pareamento) -> io::Result<()> {
    let arquivo = arquivo_hosts().ok_or_else(|| io::Error::other("sem HOME"))?;
    let mut lista = hosts_em(&arquivo);
    let novo =
        Host { nome: nome.to_string(), destino: destino.to_string(), senha: None, windows: false, pareamento: Some(pareamento) };
    match lista.iter_mut().find(|h| h.nome == nome) {
        Some(h) => *h = novo,
        None => lista.push(novo),
    }
    grava_hosts_em(&arquivo, &lista)
}

/// Where Keep keeps what ssh is given for the hosts paired by a code: `~/.config/keep/ssh/`, with this computer's key
/// for Keep (`id_ed25519`) and the host keys of the codes (`known_hosts`).
pub(crate) fn pasta_ssh() -> Option<PathBuf> {
    Some(arquivo_hosts()?.parent()?.join("ssh"))
}

/// The name a paired host's key goes by in Keep's `known_hosts` (ssh's `HostKeyAlias`): the same at every address
/// the host is reached at.
pub(crate) fn apelido(nome: &str) -> String {
    format!("keep.{nome}")
}

/// What ssh is told to reach a host the way a code says: its port, the key to sign in with and nothing else (not the
/// agent's others), and no host key but the one in `conhecidos` under `apelido`, which ssh does not add to.
pub(crate) fn opcoes_ssh(porta: u16, chave: &Path, conhecidos: &Path, apelido: &str) -> Vec<String> {
    vec![
        "-p".into(),
        porta.to_string(),
        "-i".into(),
        chave.display().to_string(),
        "-o".into(),
        "IdentitiesOnly=yes".into(),
        "-o".into(),
        format!("UserKnownHostsFile=\"{}\"", conhecidos.display()),
        "-o".into(),
        "StrictHostKeyChecking=yes".into(),
        "-o".into(),
        format!("HostKeyAlias={apelido}"),
        "-o".into(),
        "UpdateHostKeys=no".into(),
    ]
}

/// The name and the pairing of the paired host with this destination, if there is one.
fn pareamento_de(destino: &str) -> Option<(String, Pareamento)> {
    hosts().into_iter().filter(|h| h.destino == destino).find_map(|h| Some((h.nome, h.pareamento?)))
}

/// [`opcoes_ssh`] for the paired host with this destination; none for any other.
fn opcoes_do_pareado(destino: &str) -> Vec<String> {
    match (pareamento_de(destino), pasta_ssh()) {
        (Some((nome, p)), Some(pasta)) => {
            opcoes_ssh(p.porta, &pasta.join("id_ed25519"), &pasta.join("known_hosts"), &apelido(&nome))
        }
        _ => Vec::new(),
    }
}

/// Keep's `known_hosts` with the lines of `apelido` taken out and `linha` (`<tipo> <base64>`) put in its place, if
/// any; written beside and renamed over.
pub(crate) fn lembra_chave_do_host(arquivo: &Path, apelido: &str, linha: Option<&str>) -> io::Result<()> {
    let atual = match std::fs::read_to_string(arquivo) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound && linha.is_none() => return Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let prefixo = format!("{apelido} ");
    let mut linhas: Vec<String> = atual.lines().filter(|l| !l.starts_with(&prefixo)).map(str::to_string).collect();
    if let Some(linha) = linha {
        linhas.push(format!("{prefixo}{linha}"));
    }
    let pasta = arquivo.parent().ok_or_else(|| io::Error::other("sem pasta"))?;
    std::fs::create_dir_all(pasta)?;
    let temp = pasta.join(".known_hosts.novo");
    let texto: String = linhas.iter().map(|l| format!("{l}\n")).collect();
    std::fs::write(&temp, texto)?;
    std::fs::rename(&temp, arquivo)
}

/// The named hosts (`keep host add`): each name, the destination ssh is given for it, and the password it signs in
/// with, if any.
pub(crate) fn hosts() -> Vec<Host> {
    arquivo_hosts().map(|a| hosts_em(&a)).unwrap_or_default()
}

/// Whether `host` is a name given with `keep host add`: a workspace `host:ws` of the apps is that computer's.
#[cfg(unix)]
pub fn e_host_nomeado(host: &str) -> bool {
    hosts().iter().any(|h| h.nome == host)
}

/// The name of the password a named host with this destination signs in with (`keep host senha`).
fn senha_de(destino: &str) -> Option<String> {
    hosts().into_iter().filter(|h| h.destino == destino).find_map(|h| h.senha)
}

/// Whether a named host with this destination is a Windows server (`keep host add … --windows`).
fn e_windows(destino: &str) -> bool {
    hosts().iter().any(|h| h.destino == destino && h.windows)
}

/// The variable that tells this program, run by ssh as its `SSH_ASKPASS`, which password of Keep's Keychain to give
/// it: a name, never the password.
pub const ASKPASS: &str = "KEEP_ASKPASS";
/// And the destination it is for: only that host's question is answered.
const ASKPASS_DESTINO: &str = "KEEP_ASKPASS_DESTINO";

/// `keep` run by ssh as its `SSH_ASKPASS` (`ssh_linha`), with `KEEP_ASKPASS` naming a password of Keep's Keychain:
/// that password on standard output, which is ssh's pipe, when what ssh asks is the password of the host it was
/// linked to; nothing for anything else — a host key to accept, a key's passphrase, a code, a new password, the
/// password of a `ProxyJump` host on the way (its ssh asks this same program) — which ssh then takes as a no.
pub fn askpass(nome: &str, pergunta: Option<&str>) -> i32 {
    let pergunta = pergunta.unwrap_or("");
    let destino = std::env::var(ASKPASS_DESTINO).unwrap_or_default();
    if !quem_entra(&destino).is_some_and(|q| pede_senha(pergunta, &q)) {
        eprintln!("keep: o ssh perguntou “{}”; o Keep só responde a senha do host dela", pergunta.trim());
        return 1;
    }
    conta_tentativa(&destino, nome);
    match keep_ia::senha::valor(nome) {
        Ok(senha) => {
            let mut saida = io::stdout().lock();
            i32::from(saida.write_all(format!("{senha}\n").as_bytes()).and_then(|_| saida.flush()).is_err())
        }
        Err(e) => {
            eprintln!("keep: a senha “{nome}” do Keep: {e}");
            1
        }
    }
}

/// Whether ssh is asking for the password of `quem` (`user@host`, as ssh names it): its own `user@host's password:`,
/// or a server's `Password:`, which it shows as `(user@host) Password:` (keyboard-interactive, since OpenSSH 8.4).
/// Never a new one, in a change of password.
fn pede_senha(pergunta: &str, quem: &str) -> bool {
    let p = pergunta.trim().to_lowercase();
    let quem = quem.to_lowercase();
    let do_host = p.starts_with(&format!("{quem}'s ")) || p.starts_with(&format!("({quem}) "));
    do_host && p.ends_with("password:") && !p.contains("new password")
}

/// How many times a host's password is given since it last got in: a password changed on the server is not tried
/// over and over — every try is a failed login there, and servers shut out an address that keeps failing (fail2ban;
/// OpenSSH's own PerSourcePenalties, since 9.8, after about three). Past them ssh is not let ask for it at all
/// (`BatchMode`): an askpass that refused would not do, as the login still fails there (OpenSSH 10 logs `Failed
/// none`, which fail2ban counts too). Linked again (`keep host senha`, which the apps do when the person keeps it
/// again), or kept again in another minute (another `desde`), it is tried again.
const TENTATIVAS: u32 = 2;

/// Where the tries at a destination are counted: `senha-<destino>` (its letters are a file name's), with the `desde`
/// of the password tried.
fn tentativas_de(destino: &str) -> Option<PathBuf> {
    #[cfg(unix)]
    let pasta = pasta_de_controle()?;
    #[cfg(windows)]
    let pasta = {
        let pasta = std::env::temp_dir().join("keep-ssh");
        std::fs::create_dir_all(&pasta).ok()?;
        pasta
    };
    destino_valido(destino).then(|| pasta.join(format!("senha-{destino}")))
}

/// When the Keep's password `nome` was kept, if the Keep keeps one by that name (in any case).
fn desde_de(nome: &str) -> Option<String> {
    let nome = nome.to_lowercase();
    keep_ia::senha::senhas().into_iter().find(|s| s.nome.to_lowercase() == nome).map(|s| s.desde)
}

/// How many times the password kept since `desde` was given to `destino`.
fn dadas(destino: &str, desde: &str) -> u32 {
    tentativas_de(destino)
        .and_then(|arquivo| std::fs::read_to_string(arquivo).ok())
        .and_then(|t| {
            let (quando, quantas) = t.trim_end().split_once('\t')?;
            (quando == desde).then(|| quantas.parse().ok()).flatten()
        })
        .unwrap_or(0)
}

/// Whether ssh may ask for the Keep's password `nome` at `destino`: the Keep keeps one by that name, and it was given
/// there fewer than `TENTATIVAS` times since it was kept.
fn pode_tentar(destino: &str, nome: &str) -> bool {
    desde_de(nome).is_some_and(|desde| dadas(destino, &desde) < TENTATIVAS)
}

/// One more try of the Keep's password `nome` at `destino`.
fn conta_tentativa(destino: &str, nome: &str) {
    let desde = desde_de(nome).unwrap_or_default();
    if let Some(arquivo) = tentativas_de(destino) {
        let _ = std::fs::write(arquivo, format!("{desde}\t{}\n", dadas(destino, &desde) + 1));
    }
}

/// `destino` let ssh in: its tries count from nothing again.
fn entrou(destino: &str) {
    if let Some(arquivo) = tentativas_de(destino) {
        let _ = std::fs::remove_file(arquivo);
    }
}

/// `user@host` as ssh names a destination in its questions: the user and the host name (or `HostKeyAlias`) of its
/// configuration for it (`ssh -G`), the host in lower case.
fn quem_entra(destino: &str) -> Option<String> {
    let saida = Command::new(std::env::var_os("KEEP_SSH").unwrap_or_else(|| "ssh".into()))
        .args(["-G", "--", destino])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|s| s.status.success())?;
    quem_em(&String::from_utf8_lossy(&saida.stdout))
}

/// `user@host` out of what `ssh -G` prints.
fn quem_em(configuracao: &str) -> Option<String> {
    let valor = |chave: &str| configuracao.lines().find_map(|l| l.strip_prefix(chave)?.strip_prefix(' ').map(str::trim));
    let host = valor("hostkeyalias").or_else(|| valor("hostname"))?;
    Some(format!("{}@{}", valor("user")?, host.to_lowercase()))
}

/// `keep host servir <nome>` (docs/remoto.md): the daemon of a named host answered here, at
/// `keep_proto::host_address`, for the apps — each connection one more to the bridge there, over ssh with nobody to
/// answer it (a key, the agent, or the password linked to the host: `keep host senha`), made again when it drops on
/// unix. The address
/// is the user's alone, and so is every connection taken. One per host: a second leaves the first be. Ends after ten
/// minutes without a connection; the apps start it again when they need it.
pub fn servir(nome: &str) -> i32 {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let destino = destino(nome);
    let endereco = keep_proto::host_address(nome);
    if keep_proto::net::connect(&endereco).is_ok() {
        return 0;
    }
    #[cfg(unix)]
    {
        if pasta_de_controle().is_none() {
            eprintln!("keep: a pasta {} não é só sua", endereco.parent().unwrap_or(Path::new("/")).display());
            return 1;
        }
        let _ = std::fs::remove_file(&endereco);
    }
    let ouvinte = match keep_proto::net::Listener::bind(&endereco) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("keep: não consegui atender em {} ({e})", endereco.display());
            return 1;
        }
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&endereco, std::fs::Permissions::from_mode(0o600));
    }
    let ativas = Arc::new(AtomicUsize::new(0));
    let ultima = Arc::new(Mutex::new(std::time::Instant::now()));
    {
        let (ativas, ultima, endereco) = (Arc::clone(&ativas), Arc::clone(&ultima), endereco.clone());
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(30));
            if ativas.load(Ordering::Acquire) == 0 && ultima.lock().unwrap().elapsed() > Duration::from_secs(600) {
                #[cfg(unix)]
                let _ = std::fs::remove_file(&endereco);
                #[cfg(windows)]
                let _ = &endereco;
                std::process::exit(0);
            }
        });
    }
    for conexao in ouvinte.incoming() {
        let Ok(conexao) = conexao else { continue };
        #[cfg(unix)]
        if !keep_proto::net::peer_is_owner(&conexao) {
            continue;
        }
        *ultima.lock().unwrap() = std::time::Instant::now();
        ativas.fetch_add(1, Ordering::AcqRel);
        let (ativas, ultima, destino) = (Arc::clone(&ativas), Arc::clone(&ultima), destino.clone());
        std::thread::spawn(move || {
            atende(&destino, conexao);
            *ultima.lock().unwrap() = std::time::Instant::now();
            ativas.fetch_sub(1, Ordering::AcqRel);
        });
    }
    0
}

/// One connection of `servir`, through the relay that makes it again when it drops.
#[cfg(unix)]
fn atende(destino: &str, cliente: UnixStream) {
    if let Ok(ponte) = conecta_com(destino, true, false) {
        revezar(destino, cliente, ponte);
    }
}

/// One connection of `servir`, joined to an ssh of its own (Windows has no socket pair to relay through).
#[cfg(windows)]
fn atende(destino: &str, cliente: keep_proto::net::Stream) {
    let mut ssh = ssh(destino, &["ponte", "--subir"], false);
    let Ok(mut filho) = ssh.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else { return };
    if let (Some(mut entrada), Some(mut saida)) = (filho.stdin.take(), filho.stdout.take()) {
        if let (Ok(()), Ok(mut de)) = (espera_marca(&mut saida), cliente.try_clone()) {
            entrou(destino);
            std::thread::spawn(move || {
                let _ = io::copy(&mut de, &mut entrada);
            });
            let mut para = cliente;
            let _ = io::copy(&mut saida, &mut para);
        }
    }
    let _ = filho.kill();
    let _ = filho.wait();
}

/// The ssh destination `host` stands for: a named host's (`keep host add`), or `host` itself.
pub fn destino(host: &str) -> String {
    hosts().into_iter().find(|h| h.nome == host).map(|h| h.destino).unwrap_or_else(|| host.to_string())
}

/// `keep host [ls|add|rm|senha|testar|instalar]` (docs/remoto.md). Exit codes: 0 done; 2 a bad argument; 3 no such
/// host, or no such password; 5 ssh did not get there.
pub fn host_cli(args: &[String]) -> i32 {
    let json = args.iter().any(|a| a == "--json");
    let pos: Vec<&str> = args.iter().map(String::as_str).filter(|a| *a != "--json").collect();
    if matches!(pos.as_slice(), ["parear" | "aceitar-aparelho", ..])
        && ["KEEP_WORKSPACE", "CLAUDECODE"].iter().any(|v| std::env::var_os(v).is_some_and(|x| !x.is_empty()))
    {
        eprintln!("keep: pareie pelo botão Parear o celular ou num terminal fora do Keep, não de uma aba nem de uma IA");
        return 2;
    }
    let Some(arquivo) = arquivo_hosts() else {
        eprintln!("keep: sem HOME, não há onde guardar os hosts");
        return 1;
    };
    let grava = |lista: &[Host]| match grava_hosts_em(&arquivo, lista) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("keep: não consegui gravar {} ({e})", arquivo.display());
            1
        }
    };
    match pos.as_slice() {
        [] | ["ls"] => {
            let lista = hosts_em(&arquivo);
            if json {
                let hosts: Vec<Value> = lista.iter().map(json_do_host).collect();
                println!("{}", json!({ "ok": true, "hosts": hosts }));
            } else if lista.is_empty() {
                println!("nenhum host (keep host add <nome> <user@host>)");
            }
            for h in lista.iter().filter(|_| !json) {
                let senha = h.senha.as_ref().map(|s| format!("  (entra com a senha “{s}” do Keep)")).unwrap_or_default();
                let windows = if h.windows { "  (Windows)" } else { "" };
                let pareado = match &h.pareamento {
                    Some(p) if p.porta != 22 => format!("  (pareado, porta {})", p.porta),
                    Some(_) => "  (pareado)".to_string(),
                    None => String::new(),
                };
                println!("{:<20} {}{windows}{pareado}{senha}", h.nome, h.destino);
            }
            0
        }
        ["add", nome, destino] | ["add", nome, destino, "--windows"] => {
            let windows = pos.len() == 4;
            if !destino_valido(nome) || !destino_valido(destino) {
                eprintln!("keep: “{nome}” e “{destino}” precisam ser letras, dígitos e ._@%+-, sem começar com -");
                return 2;
            }
            let mut lista = hosts_em(&arquivo);
            // Given again, a host keeps the password linked to it and its pairing (the code's host key, under its
            // name, at any address); whether it is Windows is said each time.
            match lista.iter_mut().find(|h| h.nome == *nome) {
                Some(h) => {
                    h.destino = destino.to_string();
                    h.windows = windows;
                }
                None => {
                    lista.push(Host { nome: nome.to_string(), destino: destino.to_string(), senha: None, windows, pareamento: None })
                }
            }
            let feito = grava(&lista);
            if feito == 0 {
                if json {
                    println!("{}", json!({ "ok": true }));
                } else {
                    println!("{nome} → {destino}{}", if windows { " (Windows)" } else { "" });
                }
            }
            feito
        }
        ["rm", nome] => {
            let mut lista = hosts_em(&arquivo);
            let antes = lista.len();
            lista.retain(|h| h.nome != *nome);
            if lista.len() == antes {
                eprintln!("keep: nenhum host “{nome}”");
                return 3;
            }
            // A paired host's key goes from Keep's known_hosts with it.
            if let Some(pasta) = pasta_ssh() {
                let _ = lembra_chave_do_host(&pasta.join("known_hosts"), &apelido(nome), None);
            }
            let feito = grava(&lista);
            if feito == 0 && json {
                println!("{}", json!({ "ok": true }));
            }
            feito
        }
        ["senha", nome, qual] => {
            let mut lista = hosts_em(&arquivo);
            let Some(h) = lista.iter_mut().find(|h| h.nome == *nome) else {
                eprintln!("keep: nenhum host “{nome}”");
                return 3;
            };
            h.senha = match *qual {
                "--nenhuma" => None,
                // Only one that is kept, under the name as it is kept (no difference of case).
                qual => {
                    let qual_min = qual.trim().to_lowercase();
                    match keep_ia::senha::senhas().into_iter().find(|s| s.nome.to_lowercase() == qual_min) {
                        Some(s) => Some(s.nome),
                        None => {
                            eprintln!("keep: o Keep não guarda uma senha “{qual}”: guarde-a no botão Senha (a chave no topo da janela)");
                            return 3;
                        }
                    }
                }
            };
            let dito = match &h.senha {
                Some(s) => format!("{nome} entra com a senha “{s}” do Keep"),
                None => format!("{nome} entra sem a senha do Keep"),
            };
            // Linked again, the password is tried again.
            entrou(&h.destino);
            let feito = grava(&lista);
            if feito == 0 {
                if json {
                    println!("{}", json!({ "ok": true }));
                } else {
                    println!("{dito}");
                }
            }
            feito
        }
        ["testar", nome] if destino_valido(nome) => testar(nome, json),
        // A device paired by a QR (docs/android.md); the second is the one-use key's forced command.
        #[cfg(unix)]
        ["parear", ..] => crate::parear::parear(args),
        #[cfg(unix)]
        ["aceitar-aparelho", ..] => crate::parear::aceitar_aparelho(args),
        // The devices paired here, and one of them let go (by its key's fingerprint).
        #[cfg(unix)]
        ["aparelhos"] => crate::parear::aparelhos(json),
        #[cfg(unix)]
        ["revogar", impressao] => crate::parear::revogar(impressao, json),
        // This computer paired with another by the code `parear` shows there.
        #[cfg(unix)]
        ["adicionar", ..] => crate::adicionar::adicionar(args),
        #[cfg(windows)]
        ["adicionar", ..] => {
            eprintln!("keep: keep host adicionar ainda não roda no Windows (docs/paridade-windows.md); use keep host add");
            2
        }
        #[cfg(windows)]
        ["parear" | "aceitar-aparelho" | "aparelhos" | "revogar", ..] => {
            eprintln!("keep: o celular pareia com um Mac ou um Linux, não com o Windows (docs/android.md)");
            2
        }
        ["servir", nome] if destino_valido(nome) => servir(nome),
        ["instalar", host] if destino_valido(host) => instalar(host, None),
        ["instalar", host, "--de", pasta] if destino_valido(host) => instalar(host, Some(Path::new(pasta))),
        _ => {
            eprintln!(
                "uso: keep host [ls] [--json] | keep host add <nome> <user@host> [--windows] | keep host rm <nome> |\n     \
                 keep host senha <nome> <nome da senha>|--nenhuma | keep host testar <nome> [--json] |\n     \
                 keep host instalar <host> [--de PASTA] | keep host parear [--porta N] [--endereco A]... [--encaminhar] |\n     \
                 keep host adicionar '<código>'|- [--nome N] [--sim] | keep host aparelhos [--json] |\n     \
                 keep host revogar <impressão> [--json]"
            );
            2
        }
    }
}

/// `keep host testar <host> [--json]`: whether the apps get to `host` the way they go — ssh with nobody to answer
/// it, signing in with the password linked to the host when there is one — and, when they do not, why: `senha` (the
/// server takes a password, and none is linked or the one linked was refused), `chave-do-host` (a host key ssh does
/// not know yet, or one that changed), `sem-keep`, `sem-conexao`. Exit codes: 0 gets there; 5 does not.
pub(crate) fn testar(nome: &str, json: bool) -> i32 {
    let destino = destino(nome);
    let senha = senha_de(&destino);
    let saida = ssh_linha(&destino, &linha_do_keep(&destino, &["ponte"]), false)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output();
    let (erro, mensagem) = match saida {
        Err(e) => ("sem-ssh", format!("não consegui rodar o ssh ({e})")),
        // The bridge there answered: with its daemon running, or saying it is not, which the apps start (4).
        Ok(s) if matches!(s.status.code(), Some(0 | 4)) => {
            entrou(&destino);
            if json {
                println!("{}", json!({ "ok": true, "senha": senha }));
            } else {
                let com = senha.map(|s| format!(", com a senha “{s}”")).unwrap_or_default();
                println!("{nome}: o Keep de lá responde{com}");
            }
            return 0;
        }
        Ok(s) => motivo(nome, &destino, s.status.code(), &String::from_utf8_lossy(&s.stderr), senha.as_deref()),
    };
    if json {
        println!("{}", json!({ "ok": false, "erro": erro, "mensagem": mensagem, "senha": senha }));
    } else {
        eprintln!("keep: {mensagem}");
    }
    SEM_CONEXAO
}

/// Why ssh, with nobody to answer it, did not get to a host: from its exit code and what it said.
fn motivo(nome: &str, destino: &str, codigo: Option<i32>, erros: &str, senha: Option<&str>) -> (&'static str, String) {
    if matches!(codigo, Some(126 | 127)) {
        return ("sem-keep", sem_keep(nome));
    }
    if erros.contains("Host key verification failed") || erros.contains("REMOTE HOST IDENTIFICATION HAS CHANGED") {
        let dito = if pareamento_de(destino).is_some() {
            format!("a chave de {nome} não é mais a do pareamento: pareie de novo (keep host parear lá, keep host adicionar aqui)")
        } else {
            format!("o ssh não conhece a chave de {nome}, ou ela mudou: entre uma vez com `ssh {destino}` e confira")
        };
        return ("chave-do-host", dito);
    }
    // `Permission denied (publickey,password).`: the ways in the server takes, between the parentheses.
    let com_senha = erros
        .lines()
        .filter_map(|l| l.split("Permission denied (").nth(1))
        .any(|modos| modos.contains("password") || modos.contains("keyboard-interactive"));
    match (com_senha, senha) {
        (true, None) => (
            "senha",
            format!("{nome} só entra com senha: guarde-a no botão Senha do Keep e ligue-a com `keep host senha {nome} <nome dela>`"),
        ),
        (true, Some(s)) => (
            "senha",
            format!(
                "a senha “{s}” do Keep não entrou em {nome}: guarde a certa no botão Senha do Keep e ligue-a de novo com \
                 `keep host senha {nome} <nome dela>`"
            ),
        ),
        (false, _) => {
            let ultima = erros.lines().map(str::trim).rfind(|l| !l.is_empty());
            ("sem-conexao", format!("o ssh não chegou a {nome}{}", ultima.map(|u| format!(" ({u})")).unwrap_or_default()))
        }
    }
}

/// `keep host instalar <host> [--de PASTA]`: `keep` and `keepd` into `~/.local/bin` there, without root — from
/// PASTA (`tools/build-linux.sh` puts Linux's in `dist/linux-<arch>`), or this computer's own when that one runs the
/// same system on the same processor; then the description of xterm-ghostty, when this computer has it and that one
/// has not. Each file is written beside and renamed over: a `keep` running there goes on running.
fn instalar(host: &str, de: Option<&Path>) -> i32 {
    let destino = destino(host);
    if e_windows(&destino) {
        eprintln!(
            "keep: {host} é um servidor Windows: copie a pasta bin do Keep para Windows para %USERPROFILE%\\.local\\bin de lá (docs/remoto.md, “Servidor Windows”)"
        );
        return 2;
    }
    let Some(la) = saida_de(&destino, "uname -sm") else {
        eprintln!("keep: o ssh não chegou a {host}");
        return SEM_CONEXAO;
    };
    let pasta = match de {
        Some(pasta) => pasta.to_path_buf(),
        None if mesmo_sistema(&la) => match std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
            Some(pasta) => pasta,
            None => {
                eprintln!("keep: não achei a pasta deste keep");
                return 1;
            }
        },
        None => {
            let dica = match sistema_de(&la) {
                Some(("linux", arch)) => format!("compile com tools/build-linux.sh e passe --de dist/linux-{arch}"),
                Some(("freebsd", arch)) => format!("compile com tools/build-freebsd.sh e passe --de dist/freebsd-{arch}"),
                _ => "passe --de com uma pasta que tenha o keep e o keepd de lá".to_string(),
            };
            eprintln!("keep: {host} roda {la}, e este computador não: {dica}");
            return 2;
        }
    };
    for nome in ["keepd", "keep"] {
        let Ok(arquivo) = std::fs::File::open(pasta.join(nome)) else {
            eprintln!("keep: não há {nome} em {}", pasta.display());
            return 2;
        };
        let linha = format!(
            r#"sh -c 'd="$HOME/.local/bin"; mkdir -p "$d" && cat > "$d/.$0.novo" && chmod 755 "$d/.$0.novo" && mv -f "$d/.$0.novo" "$d/$0"' {nome}"#
        );
        let feito = ssh_linha(&destino, &linha, true).stdin(arquivo).status().is_ok_and(|s| s.success());
        if !feito {
            eprintln!("keep: não consegui gravar {nome} em {host}:~/.local/bin");
            return SEM_CONEXAO;
        }
        println!("{nome} → {host}:~/.local/bin/{nome}");
    }
    terminfo(&destino, host);
    // The bridge there answers: with its daemon running (0), or saying it is not (4).
    let ponte = ssh(&destino, &["ponte"], true).stdin(Stdio::null()).stdout(Stdio::null()).status();
    match ponte.map(|s| s.code()) {
        Ok(Some(0)) => println!("a ponte de {host} responde, e o Keep de lá está rodando (o keepd que já rodava segue o de antes)"),
        Ok(Some(4)) => println!("a ponte de {host} responde; o Keep de lá sobe no primeiro keep {host}:<workspace>"),
        _ => {
            eprintln!("keep: o keep instalado em {host} não respondeu como ponte");
            return 1;
        }
    }
    0
}

/// The description of xterm-ghostty there, when this computer has it and that one has not: the keepd there then
/// names its tabs' terminal by it, keys and colours whole, instead of xterm-256color.
fn terminfo(destino: &str, host: &str) {
    let local = Command::new("infocmp").args(["-x", "xterm-ghostty"]).stderr(Stdio::null()).output();
    let Some(descricao) = local.ok().filter(|o| o.status.success()).map(|o| o.stdout) else {
        println!("terminfo: este computador não tem a descrição xterm-ghostty; o keepd de {host} usa xterm-256color");
        return;
    };
    if saida_de(destino, "sh -c 'infocmp xterm-ghostty >/dev/null 2>&1 && echo sim'").as_deref() == Some("sim") {
        println!("terminfo: {host} já tem xterm-ghostty");
        return;
    }
    let mut tic = ssh_linha(destino, "tic -x -", true);
    let feito = tic.stdin(Stdio::piped()).spawn().is_ok_and(|mut filho| {
        let escrito = filho.stdin.take().is_some_and(|mut s| s.write_all(&descricao).is_ok());
        filho.wait().is_ok_and(|s| s.success()) && escrito
    });
    if feito {
        println!("terminfo: xterm-ghostty instalada em {host}:~/.terminfo");
    } else {
        println!("terminfo: o tic de {host} não instalou xterm-ghostty; o keepd de lá usa xterm-256color");
    }
}

/// What `linha` prints on `host`, trimmed; `None` when ssh did not get there or the line failed.
fn saida_de(destino: &str, linha: &str) -> Option<String> {
    let saida = ssh_linha(destino, linha, true).stdin(Stdio::null()).output().ok()?;
    saida.status.success().then(|| String::from_utf8_lossy(&saida.stdout).trim().to_string())
}

/// Whether `uname -sm` of another computer says the system and the processor of this one.
fn mesmo_sistema(uname: &str) -> bool {
    sistema_de(uname) == Some((std::env::consts::OS, std::env::consts::ARCH))
}

/// The system and the processor `uname -sm` says, named as Rust names them; `None` for one Keep is not built for.
fn sistema_de(uname: &str) -> Option<(&'static str, &'static str)> {
    let mut partes = uname.split_whitespace();
    let sistema = match partes.next()? {
        "Darwin" => "macos",
        "Linux" => "linux",
        "FreeBSD" => "freebsd",
        _ => return None,
    };
    let processador = match partes.next()? {
        "arm64" | "aarch64" => "aarch64",
        "x86_64" | "amd64" => "x86_64",
        _ => return None,
    };
    Some((sistema, processador))
}

// ------------------------------------------------------------------------------------------------ keep cp

/// Run by the shell on the sending side of a copy from there: the tar stream of a path, a folder only with `r`.
const ENVIA: &str = r#"p=$1
case $p in "~") p=$HOME ;; "~/"*) p=$HOME/${p#??} ;; esac
if [ ! -e "$p" ] && [ ! -L "$p" ]; then echo "keep cp: não há $p" >&2; exit 3; fi
if [ -d "$p" ] && [ ! -L "$p" ] && [ "$2" != r ]; then echo "keep cp: $p é uma pasta: use -r" >&2; exit 2; fi
x=; tar --no-xattrs --version >/dev/null 2>&1 && x=--no-xattrs
cd "$(dirname "$p")" && COPYFILE_DISABLE=1 exec tar $x -cf - "$(basename "$p")""#;

/// A side of a copy that is another computer's: `host:caminho`, with the `:` before any `/` (a name of this computer
/// with a `:` in it goes as `./nome`).
fn lado(arg: &str) -> Option<(&str, &str)> {
    let (host, caminho) = arg.split_once(':')?;
    destino_valido(host).then_some((host, caminho))
}

/// `keep cp [-r] ORIGEM... DESTINO` (docs/remoto.md): to or from another computer — one side `host:caminho` — as a
/// tar stream through ssh. What arrives is unpacked in a folder beside the destination and renamed into place only
/// when both ends say the copy went whole: nothing half-copied is ever seen there, and a file already there is
/// replaced in one step. A folder already there is refused, so that nothing in it is lost. Exit codes: 0 done;
/// 1 failed; 2 a bad argument; 5 ssh did not get there.
pub fn cp(args: &[String]) -> i32 {
    let opcao = |a: &str| matches!(a, "-r" | "-R" | "--recursivo");
    let recursivo = args.iter().any(|a| opcao(a));
    let pos: Vec<&str> = args.iter().map(String::as_str).filter(|a| !opcao(a)).collect();
    let uso = || {
        eprintln!("uso: keep cp [-r] ORIGEM... DESTINO (um dos lados é host:caminho; um nome daqui com : vai como ./nome)");
        2
    };
    let Some((destino, origens)) = pos.split_last().filter(|(_, o)| !o.is_empty()) else { return uso() };
    if pos.iter().any(|a| a.starts_with('-') || a.contains('\n')) {
        return uso();
    }
    match lado(destino) {
        Some((host, la)) if origens.iter().all(|o| lado(o).is_none()) => envia(host, la, origens, recursivo),
        None => {
            let lados: Vec<(&str, &str)> = origens.iter().filter_map(|o| lado(o)).collect();
            let um_host = lados.iter().all(|(h, c)| *h == lados[0].0 && !c.is_empty());
            if lados.len() != origens.len() || !um_host {
                return uso();
            }
            let caminhos: Vec<&str> = lados.iter().map(|(_, c)| *c).collect();
            traz(lados[0].0, &caminhos, destino, recursivo)
        }
        Some(_) => uso(),
    }
}

/// `keep cp` of this computer's `origens` to `la` on `host`.
fn envia(host: &str, la: &str, origens: &[&str], recursivo: bool) -> i32 {
    let destino = destino(host);
    if e_windows(&destino) {
        return sem_cp_no_windows(host);
    }
    for origem in origens {
        let caminho = Path::new(origem.trim_end_matches('/'));
        let Ok(meta) = std::fs::symlink_metadata(caminho) else {
            eprintln!("keep: não há {origem}");
            return 1;
        };
        if meta.is_dir() && !recursivo {
            eprintln!("keep: {origem} é uma pasta: use -r");
            return 2;
        }
        let Some(nome) = caminho.file_name().and_then(|n| n.to_str()) else {
            eprintln!("keep: {origem} não tem nome que se copie");
            return 2;
        };
        let pai = caminho.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let mut tar = Command::new("tar");
        tar.env("COPYFILE_DISABLE", "1");
        if cfg!(target_os = "macos") {
            tar.arg("--no-xattrs");
        }
        tar.arg("-cf").arg("-").arg("-C").arg(pai).arg(nome).stdout(Stdio::piped());
        let Ok(mut tar) = tar.spawn() else {
            eprintln!("keep: não consegui rodar o tar");
            return 1;
        };
        let Some(fluxo) = tar.stdout.take() else { return 1 };
        let recebido =
            ssh_linha(&destino, &script(RECEBE, &[la, nome]), true).stdin(fluxo).stdout(Stdio::piped()).output();
        let inteiro = tar.wait().is_ok_and(|s| s.success());
        let recebido = match recebido {
            Ok(r) => r,
            Err(e) => {
                eprintln!("keep: não consegui rodar o ssh ({e})");
                return 1;
            }
        };
        match recebido.status.code() {
            Some(0) => {}
            Some(255) => {
                eprintln!("keep: o ssh não chegou a {host}");
                return SEM_CONEXAO;
            }
            // The shell there said why.
            _ => return 1,
        }
        let texto = String::from_utf8_lossy(&recebido.stdout);
        let mut linhas = texto.lines();
        let (Some(temp), Some(alvo)) = (linhas.next(), linhas.next()) else { return 1 };
        let fim = if inteiro { script(CONFIRMA, &[temp, nome, alvo]) } else { script(DESCARTA, &[temp]) };
        let posto = ssh_linha(&destino, &fim, true).stdin(Stdio::null()).status().is_ok_and(|s| s.success());
        if !inteiro {
            eprintln!("keep: o tar daqui não leu {origem} inteiro; nada foi posto em {host}");
            return 1;
        }
        if !posto {
            return 1;
        }
        println!("{origem} → {host}:{alvo}");
    }
    0
}

/// `keep cp` of `caminhos` of `host` to `aqui`, on this computer.
fn traz(host: &str, caminhos: &[&str], aqui: &str, recursivo: bool) -> i32 {
    let destino = destino(host);
    if e_windows(&destino) {
        return sem_cp_no_windows(host);
    }
    let aqui = Path::new(aqui);
    if caminhos.len() > 1 && !aqui.is_dir() {
        eprintln!("keep: com mais de uma origem, o destino é uma pasta que já existe");
        return 2;
    }
    for caminho in caminhos {
        match traz_um(&destino, caminho, aqui, recursivo) {
            Ok(alvo) => println!("{host}:{caminho} → {}", alvo.display()),
            Err(codigo) => {
                if codigo == SEM_CONEXAO {
                    eprintln!("keep: o ssh não chegou a {host}");
                }
                return codigo;
            }
        }
    }
    0
}

/// `keep cp` runs `sh` and `tar` on the other side, which a Windows server does not have.
fn sem_cp_no_windows(host: &str) -> i32 {
    eprintln!("keep: {host} é um servidor Windows, e o keep cp pede um sh lá: use o scp ou o sftp do OpenSSH");
    2
}

/// One path of `destino` copied to `aqui` (into it, when it is a folder): unpacked in a folder beside it, renamed
/// into place when both ends say the copy went whole. Where it was put, or the exit code.
fn traz_um(destino: &str, caminho: &str, aqui: &Path, recursivo: bool) -> Result<PathBuf, i32> {
    let dentro = aqui.is_dir();
    let pai = if dentro { aqui } else { aqui.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")) };
    static VEZ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let vez = VEZ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let temp = pai.join(format!(".keep-cp.{}.{vez}", std::process::id()));
    if let Err(e) = std::fs::create_dir(&temp) {
        eprintln!("keep: não consegui criar {} ({e})", temp.display());
        return Err(1);
    }
    let feito = (|| {
        let linha = script(ENVIA, &[caminho, if recursivo { "r" } else { "" }]);
        let mut ssh = ssh_linha(destino, &linha, true).stdin(Stdio::null()).stdout(Stdio::piped()).spawn().map_err(|_| 1)?;
        let fluxo = ssh.stdout.take().ok_or(1)?;
        let desempacotado =
            Command::new("tar").arg("-xf").arg("-").arg("-C").arg(&temp).stdin(fluxo).status().is_ok_and(|s| s.success());
        match ssh.wait().ok().and_then(|s| s.code()) {
            Some(0) if desempacotado => {}
            Some(255) => return Err(SEM_CONEXAO),
            Some(2) => return Err(2),
            _ => return Err(1),
        }
        // What came is one thing, by the name that computer gives it.
        let mut itens = std::fs::read_dir(&temp).map_err(|_| 1)?.filter_map(Result::ok);
        let (Some(item), None) = (itens.next(), itens.next()) else { return Err(1) };
        let alvo = if dentro { aqui.join(item.file_name()) } else { aqui.to_path_buf() };
        if std::fs::symlink_metadata(&alvo).is_ok_and(|m| m.is_dir()) {
            eprintln!("keep: {} já existe e é uma pasta; nada foi trocado", alvo.display());
            return Err(1);
        }
        std::fs::rename(item.path(), &alvo).map_err(|e| {
            eprintln!("keep: não consegui pôr {} ({e})", alvo.display());
            1
        })?;
        Ok(alvo)
    })();
    let _ = std::fs::remove_dir_all(&temp);
    feito
}

// ------------------------------------------------------------------------------------------------ keep encaminhar

/// `keep encaminhar [-L|-R ESPEC]... <host>` (docs/remoto.md): the forwards of `ssh -L` and `ssh -R`, kept up — a
/// connection of their own (`ssh -N`), made again when it drops (1 s to 10 s between tries), until Ctrl+C.
pub fn encaminhar(args: &[String]) -> i32 {
    let uso = || {
        eprintln!("uso: keep encaminhar -L [ender:]porta:host:porta [-R …]… <host>");
        2
    };
    let (mut pedidos, mut host) = (Vec::new(), None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-L" | "-R" => match it.next() {
                Some(espec) if espec_valida(espec) => pedidos.push((a.clone(), espec.clone())),
                _ => return uso(),
            },
            h if host.is_none() && destino_valido(h) => host = Some(h.to_string()),
            _ => return uso(),
        }
    }
    let Some(host) = host.filter(|_| !pedidos.is_empty()) else { return uso() };
    let destino = destino(&host);
    let ditos: Vec<String> = pedidos.iter().map(|(o, e)| format!("{o} {e}")).collect();
    let mut espera = Duration::from_secs(1);
    loop {
        eprintln!("keep: encaminhando {} por {host} (Ctrl+C encerra)", ditos.join(", "));
        let inicio = std::time::Instant::now();
        let mut ssh = Command::new(std::env::var_os("KEEP_SSH").unwrap_or_else(|| "ssh".into()));
        // A connection of its own, outside the shared one: it lives as long as this and no longer.
        ssh.args(["-N", "-T", "-a", "-x", "-o", "ExitOnForwardFailure=yes", "-o", "RemoteCommand=none"]);
        ssh.args(["-o", "ServerAliveInterval=5", "-o", "ServerAliveCountMax=3", "-o", "ConnectTimeout=20"]);
        ssh.args(["-o", "ControlMaster=no", "-o", "ControlPath=none"]);
        ssh.args(opcoes_do_pareado(&destino));
        for (opcao, espec) in &pedidos {
            ssh.arg(opcao).arg(espec);
        }
        let _ = ssh.arg("--").arg(&destino).stdin(Stdio::null()).status();
        if inicio.elapsed() > Duration::from_secs(30) {
            espera = Duration::from_secs(1);
        }
        eprintln!("keep: o encaminhamento por {host} caiu; refazendo em {} s", espera.as_secs());
        std::thread::sleep(espera);
        espera = (espera * 2).min(ESPERA_MAX);
    }
}

/// What ssh takes after -L and -R (`[ender:]porta:host:porta`), and nothing it could read as an option.
fn espec_valida(espec: &str) -> bool {
    !espec.is_empty()
        && !espec.starts_with('-')
        && espec.chars().all(|c| c.is_ascii_alphanumeric() || ".:[]_-*".contains(c))
}

// ------------------------------------------------------------------------------------------------ keep abrir

/// The longest target `keep abrir` sends: in base64 it must fit the mark (`mark::MARK_MAX`).
#[cfg(unix)]
const ALVO_MAX: usize = 3000;

/// `keep abrir URL|ARQUIVO` (docs/remoto.md): in a tab of the Keep, a mark on the tab's terminal asks whoever is
/// looking at the tab to open it — on the Mac of a `keep srv:ws`, with the localhost ports of the URL forwarded first
/// (the return of an OAuth login), a file copied over first. Outside a tab of the Keep, it is opened here.
/// `BROWSER="keep abrir"` sends a program's browser the same way. Only http and https, and files.
#[cfg(unix)]
pub fn abrir(args: &[String]) -> i32 {
    let [alvo] = args else {
        eprintln!("uso: keep abrir URL|ARQUIVO (só http e https, ou um arquivo)");
        return 2;
    };
    let alvo = if e_url(alvo) {
        alvo.clone()
    } else if alvo.contains("://") {
        eprintln!("keep: só se abrem endereços http e https, e arquivos");
        return 2;
    } else {
        match std::fs::canonicalize(alvo) {
            Ok(caminho) => caminho.display().to_string(),
            Err(e) => {
                eprintln!("keep: {alvo}: {e}");
                return 1;
            }
        }
    };
    if alvo.chars().any(char::is_control) || alvo.len() > ALVO_MAX {
        eprintln!("keep: o que abrir tem caracteres de controle, ou mais de {ALVO_MAX} bytes");
        return 2;
    }
    if crate::controle::no_terminal(&keep_proto::mark::open_mark(&alvo)).is_some() {
        return 0;
    }
    if abre_com_o_sistema(&alvo) { 0 } else { 1 }
}

#[cfg(unix)]
fn e_url(alvo: &str) -> bool {
    let minusculo = alvo.get(..8).unwrap_or(alvo).to_ascii_lowercase();
    minusculo.starts_with("http://") || minusculo.starts_with("https://")
}

/// What a `keep abrir` in a tab asked, done on this computer (the client attached to the tab hands it over): a URL
/// in the browser, the localhost ports in it forwarded first when the tab is on `destino`; a file as it is here, or
/// copied over first from `destino` and marked as downloaded, so that the system checks it as it checks anything that
/// came from elsewhere. Nothing else is opened: a program in a tab does not get to run things on this computer.
#[cfg(unix)]
pub fn abre_aqui(alvo: String, destino: Option<String>) {
    if alvo.chars().any(char::is_control) || !(e_url(&alvo) || alvo.starts_with('/')) {
        return;
    }
    std::thread::spawn(move || match (e_url(&alvo), destino) {
        (true, Some(destino)) => {
            for porta in portas_locais(&alvo) {
                encaminha_porta(&destino, porta);
            }
            abre_com_o_sistema(&alvo);
        }
        (true, None) | (false, None) => {
            abre_com_o_sistema(&alvo);
        }
        (false, Some(destino)) => {
            let Some(pasta) = pasta_de_abrir() else { return };
            if let Ok(copia) = traz_um(&destino, &alvo, &pasta, false) {
                marca_baixado(&copia);
                abre_com_o_sistema(&copia.display().to_string());
            }
        }
    });
}

/// The localhost ports a URL names — in itself, or in its query once decoded (an OAuth `redirect_uri`): those a
/// browser here will be sent back to, and that must reach the program waiting on that computer. Ports from 1024 up.
#[cfg(unix)]
fn portas_locais(url: &str) -> Vec<u16> {
    let mut textos = vec![url.to_string()];
    for _ in 0..2 {
        let decodificado = percent_decode(textos.last().unwrap());
        if textos.contains(&decodificado) {
            break;
        }
        textos.push(decodificado);
    }
    let mut portas = Vec::new();
    for texto in &textos {
        for nome in ["localhost:", "127.0.0.1:", "[::1]:"] {
            for (i, _) in texto.match_indices(nome) {
                let digitos: String = texto[i + nome.len()..].chars().take_while(char::is_ascii_digit).collect();
                if let Ok(porta) = digitos.parse::<u16>() {
                    if porta >= 1024 && !portas.contains(&porta) {
                        portas.push(porta);
                    }
                }
            }
        }
    }
    portas
}

#[cfg(unix)]
fn percent_decode(texto: &str) -> String {
    let bytes = texto.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        match (bytes[i], bytes.get(i + 1).and_then(|&b| hex(b)), bytes.get(i + 2).and_then(|&b| hex(b))) {
            (b'%', Some(a), Some(b)) => {
                out.push((a * 16 + b) as u8);
                i += 3;
            }
            (b, _, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `localhost:porta` here forwarded to the same port there, over the shared connection to `destino` (`ssh -O
/// forward`): it lasts as long as that connection.
#[cfg(unix)]
fn encaminha_porta(destino: &str, porta: u16) {
    let Some(dir) = pasta_de_controle() else { return };
    let _ = Command::new(std::env::var_os("KEEP_SSH").unwrap_or_else(|| "ssh".into()))
        .arg("-o")
        .arg(format!("ControlPath={}/%C", dir.display()))
        // The port is in the name of the shared connection's socket (`%C`).
        .args(opcoes_do_pareado(destino))
        .args(["-O", "forward", "-L", &format!("{porta}:localhost:{porta}"), "--", destino])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// A folder of the user's own for the files copied over to be opened: `$TMPDIR/keep-abrir` (0700).
#[cfg(unix)]
fn pasta_de_abrir() -> Option<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    let pasta = std::env::temp_dir().join("keep-abrir");
    let _ = std::fs::DirBuilder::new().mode(0o700).create(&pasta);
    let m = std::fs::symlink_metadata(&pasta).ok()?;
    (m.is_dir() && m.uid() == unsafe { libc::geteuid() } && m.mode() & 0o077 == 0).then_some(pasta)
}

/// Marked as a download (macOS: `com.apple.quarantine`), so that opening it goes through Gatekeeper's questions.
#[cfg(unix)]
fn marca_baixado(caminho: &Path) {
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::ffi::OsStrExt;
        let segundos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let valor = format!("0081;{segundos:x};Keep;");
        let (Ok(nome), Ok(arquivo)) =
            (std::ffi::CString::new("com.apple.quarantine"), std::ffi::CString::new(caminho.as_os_str().as_bytes()))
        else {
            return;
        };
        // SAFETY: both strings are NUL-terminated and live for the call; the value is the buffer it says it is.
        unsafe {
            libc::setxattr(arquivo.as_ptr(), nome.as_ptr(), valor.as_ptr().cast(), valor.len(), 0, 0);
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = caminho;
}

/// The system's way of opening a URL or a file: `open` on macOS, `xdg-open` elsewhere; `KEEP_ABRIR` in their place
/// when it names a program.
#[cfg(unix)]
fn abre_com_o_sistema(alvo: &str) -> bool {
    let programa = std::env::var_os("KEEP_ABRIR")
        .unwrap_or_else(|| if cfg!(target_os = "macos") { "open".into() } else { "xdg-open".into() });
    Command::new(programa)
        .arg(alvo)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(all(test, unix))]
mod testes {
    use super::*;

    #[test]
    fn o_alvo_e_um_destino_do_ssh_e_um_workspace() {
        assert_eq!(alvo("srv:proj"), Some(("srv", "proj")));
        assert_eq!(alvo("ana@srv.exemplo.com:meu projeto"), Some(("ana@srv.exemplo.com", "meu projeto")));
        assert_eq!(alvo("srv:"), Some(("srv", "")), "the picker, there");
        assert_eq!(alvo("srv:a:b"), Some(("srv", "a:b")));
        // Not a destination ssh would read as one: a workspace of this computer.
        assert_eq!(alvo("proj"), None);
        assert_eq!(alvo(":proj"), None);
        assert_eq!(alvo("-oProxyCommand=x:y"), None);
        assert_eq!(alvo("meu projeto: v2"), None);
        assert_eq!(alvo("a/b:c"), None);
    }

    #[test]
    fn o_host_sai_das_opcoes() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(opcao_host(&a(&["--json"])), None);
        assert_eq!(opcao_host(&a(&["--host", "srv", "--json"])), Some(Ok(("srv".into(), a(&["--json"])))));
        assert_eq!(opcao_host(&a(&["--json", "--host=ana@srv"])), Some(Ok(("ana@srv".into(), a(&["--json"])))));
        assert!(matches!(opcao_host(&a(&["--host"])), Some(Err(_))));
        assert!(matches!(opcao_host(&a(&["--host", "-oProxyCommand=x"])), Some(Err(_))));
        // After `--` the words are a command's (`keep rodar W A -- ssh --host x`), never this keep's.
        let rodar = a(&["w", "1", "--", "ssh", "--host", "x"]);
        assert_eq!(opcao_host(&rodar), None);
        assert!(!tem_host(&rodar));
        let rodar = a(&["--host", "srv", "w", "1", "--", "echo", "--host=y"]);
        assert!(tem_host(&rodar));
        assert_eq!(opcao_host(&rodar), Some(Ok(("srv".into(), a(&["w", "1", "--", "echo", "--host=y"])))));
    }

    #[test]
    fn a_versao_de_la_se_le_e_se_compara() {
        assert_eq!(versao("0.3.132"), Some((0, 3, 132)));
        assert_eq!(versao(" 1.0.7\n"), Some((1, 0, 7)));
        assert_eq!(versao("0.3"), None);
        assert_eq!(versao("0.3.132.1"), None);
        assert_eq!(versao("0.3.x"), None);
        // What a keep of before 0.3.132 says, after the noise of a server's startup files.
        assert_eq!(versao_dita("bem-vindo\nkeep 0.0.1\n"), Some((0, 0, 1)));
        assert_eq!(versao_dita(&format!("keep {}\n", keep_proto::VERSION)), versao(keep_proto::VERSION));
        assert_eq!(versao_dita("keep\n"), None);
        // Each command a keep of before it would read as a workspace's name has the version that brought it.
        for comando in ["rodar", "dividir", "quem", "aba", "api", "estado", "workspace"] {
            let desde = DESDE.iter().find(|(c, _)| *c == comando).map(|(_, v)| *v);
            assert!(desde.is_some_and(|v| (0, 0, 1) < v && Some(v) <= versao(keep_proto::VERSION)), "{comando}");
        }
        assert!(!DESDE.iter().any(|(c, _)| ["ls", "ver", "enviar", "esperar"].contains(c)));
    }

    /// Each word reaches the program there as it was, through the remote shell and the `sh -c` of the line.
    #[test]
    fn as_palavras_chegam_inteiras_ao_keep_de_la() {
        let estranhas = ["%s\\n", "ponte", "", "dois espaços  aqui", "it's", r#"$HOME "x" `y` \z"#, "a;b|c&d", "ação"];
        // What sshd does with the line: a shell reads it. `printf` stands in for `keep` there.
        let linha = comando_remoto("/usr/bin/printf", &estranhas);
        let out = Command::new("/bin/sh").arg("-c").arg(&linha).output().unwrap();
        let dito = String::from_utf8(out.stdout).unwrap();
        assert_eq!(dito, estranhas[1..].iter().map(|p| format!("{p}\n")).collect::<String>(), "{linha}");
        // And `keep` itself is looked for in ~/.local/bin first.
        assert!(comando_remoto("keep", &["ponte"]).ends_with(r#"exec "$0" "$@"' keep ponte"#));
    }

    #[test]
    fn a_ponte_comeca_depois_da_marca() {
        let mut fluxo: &[u8] = b"bem-vindo ao servidor\n\0keep-ponte 1\n\x81resto";
        espera_marca(&mut fluxo).unwrap();
        assert_eq!(fluxo, b"\x81resto", "not a byte of the protocol is taken");
        let mut sem: &[u8] = b"sh: keep: not found\n";
        assert_eq!(espera_marca(&mut sem).unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
        let ruido = vec![b'x'; RUIDO_MAX + 100];
        assert_eq!(espera_marca(&mut ruido.as_slice()).unwrap_err().kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn a_pasta_das_conexoes_e_so_do_usuario() {
        use std::os::unix::fs::MetadataExt;
        let dir = pasta_de_controle().expect("a folder of the user's own");
        let m = std::fs::metadata(&dir).unwrap();
        assert_eq!(m.mode() & 0o777, 0o700);
        // Room for ssh's 40-character hash and the 17 it adds while making the socket, under macOS's 104 bytes.
        assert!(dir.as_os_str().len() + 1 + 40 + 17 < 104);
    }

    fn em_bytes(msg: impl FnOnce(&mut Vec<u8>) -> io::Result<()>) -> Vec<u8> {
        let mut v = Vec::new();
        msg(&mut v).unwrap();
        v
    }

    /// The relay asks again for the tab it was on, at the size said last, and for nothing else.
    #[test]
    fn o_anexo_e_pedido_de_novo_com_a_mesma_aba_e_o_ultimo_tamanho() {
        let attach = ClientMsg::Attach { workspace: "proj".into(), tab: 0, cols: 80, rows: 24 };
        let mut p = Pedido::default();
        p.nota_do_cliente(&em_bytes(|w| attach.write(w)));
        assert_eq!(p.de_novo(), None, "not before the daemon said which tab");
        p.nota_do_daemon(&em_bytes(|w| ServerMsg::Attached { tab: 3 }.write(w)));
        assert_eq!(p.de_novo(), Some(ClientMsg::Attach { workspace: "proj".into(), tab: 3, cols: 80, rows: 24 }));
        p.nota_do_cliente(&em_bytes(|w| ClientMsg::Resize { cols: 120, rows: 40 }.write(w)));
        p.nota_do_cliente(&em_bytes(|w| ClientMsg::write_input(w, b"ls\r")));
        p.nota_do_daemon(&em_bytes(|w| ServerMsg::Output(b"x".to_vec()).write(w)));
        assert_eq!(p.de_novo(), Some(ClientMsg::Attach { workspace: "proj".into(), tab: 3, cols: 120, rows: 40 }));
        // A tab that ended, a client that has gone, a connection that was not an attach: nothing.
        let mut acabou = Pedido { aba_acabou: false, ..std::mem::take(&mut p) };
        acabou.nota_do_daemon(&em_bytes(|w| ServerMsg::Ended.write(w)));
        assert_eq!(acabou.de_novo(), None);
        let foi = Pedido { cliente_foi: true, abertura: Some(attach.clone()), aba: Some(3), ..Pedido::default() };
        assert_eq!(foi.de_novo(), None);
        let mut lista = Pedido::default();
        lista.nota_do_cliente(&em_bytes(|w| ClientMsg::List4.write(w)));
        lista.nota_do_daemon(&em_bytes(|w| ServerMsg::Attached { tab: 1 }.write(w)));
        assert_eq!(lista.de_novo(), None);
    }

    #[test]
    fn um_quadro_passa_inteiro_e_um_absurdo_nao() {
        let saida = em_bytes(|w| ServerMsg::Output(vec![7; 300]).write(w));
        let mut fluxo = [saida.clone(), em_bytes(|w| ServerMsg::Ended.write(w))].concat();
        let mut r = fluxo.as_slice();
        assert_eq!(quadro(&mut r).unwrap(), Some(saida));
        assert!(quadro(&mut r).unwrap().is_some());
        assert_eq!(quadro(&mut r).unwrap(), None, "a clean end");
        fluxo = vec![0x93, 0xff, 0xff, 0xff, 0xff];
        assert!(quadro(&mut fluxo.as_slice()).is_err());
    }

    #[test]
    fn os_hosts_nomeados_ficam_num_arquivo() {
        let pasta = std::env::temp_dir().join(format!("keep-hosts-{}", std::process::id()));
        let arquivo = pasta.join("keep").join("hosts.json");
        assert!(hosts_em(&arquivo).is_empty());
        let host = |nome: &str, destino: &str, senha: Option<&str>| Host {
            nome: nome.into(),
            destino: destino.into(),
            senha: senha.map(str::to_string),
            windows: false,
            pareamento: None,
        };
        let pc = Host { windows: true, ..host("pc", "ana@pc-windows", None) };
        let keep = "/Applications/Keep Dev.app/Contents/Resources/keep";
        let estudio = Host {
            pareamento: Some(Pareamento { porta: 2222, keep: Some(keep.into()) }),
            ..host("estudio", "ana@100.64.0.7", None)
        };
        let lista =
            vec![host("srv", "ana@srv.exemplo.com", Some("servidor x")), host("mini", "mac-mini", None), pc, estudio];
        grava_hosts_em(&arquivo, &lista).unwrap();
        assert_eq!(hosts_em(&arquivo), lista);
        // The name of the password and nothing of the password; a host without one says nothing of it, and one that
        // is not Windows says nothing of that.
        let gravado = std::fs::read_to_string(&arquivo).unwrap();
        assert_eq!(gravado.matches("\"senha\"").count(), 1, "{gravado}");
        assert_eq!(gravado.matches("\"windows\": true").count(), 1, "{gravado}");
        assert_eq!(gravado.matches("\"pareado\"").count(), 1, "{gravado}");
        // A pairing given by hand with no port, or a keep there that would not go between quotes, is not one.
        std::fs::write(
            &arquivo,
            r#"{"hosts":[{"nome":"a","destino":"a","pareado":{"keep":"/k"}},{"nome":"b","destino":"b","pareado":{"porta":22,"keep":"/x'y"}}]}"#,
        )
        .unwrap();
        let lidos = hosts_em(&arquivo);
        assert_eq!(lidos[0].pareamento, None);
        assert_eq!(lidos[1].pareamento, Some(Pareamento { porta: 22, keep: None }));
        // A destination given by hand that ssh would read as an option is left out.
        std::fs::write(&arquivo, r#"{"hosts":[{"nome":"mau","destino":"-oProxyCommand=x"},{"nome":"bom","destino":"b"}]}"#)
            .unwrap();
        assert_eq!(hosts_em(&arquivo), vec![host("bom", "b", None)]);
        let _ = std::fs::remove_dir_all(&pasta);
    }

    /// A paired host: its port, Keep's key and nothing else, and only the code's host key, kept under its name.
    #[test]
    fn o_host_pareado_entra_com_a_chave_do_keep_e_so_confia_na_do_codigo() {
        let opcoes = opcoes_ssh(2222, Path::new("/h/k/ssh/id_ed25519"), Path::new("/h/k/ssh/known hosts"), "keep.estudio");
        let dito = opcoes.join(" ");
        for opcao in [
            "-p 2222",
            "-i /h/k/ssh/id_ed25519",
            "-o IdentitiesOnly=yes",
            r#"-o UserKnownHostsFile="/h/k/ssh/known hosts""#,
            "-o StrictHostKeyChecking=yes",
            "-o HostKeyAlias=keep.estudio",
            "-o UpdateHostKeys=no",
        ] {
            assert!(dito.contains(opcao), "{opcao} em {dito}");
        }
        let pasta = std::env::temp_dir().join(format!("keep-conhecidos-{}", std::process::id()));
        let arquivo = pasta.join("known_hosts");
        lembra_chave_do_host(&arquivo, "keep.a", Some("ssh-ed25519 AAAA")).unwrap();
        lembra_chave_do_host(&arquivo, "keep.ab", Some("ssh-ed25519 BBBB")).unwrap();
        lembra_chave_do_host(&arquivo, "keep.a", Some("ssh-ed25519 CCCC")).unwrap();
        assert_eq!(std::fs::read_to_string(&arquivo).unwrap(), "keep.ab ssh-ed25519 BBBB\nkeep.a ssh-ed25519 CCCC\n");
        lembra_chave_do_host(&arquivo, "keep.ab", None).unwrap();
        assert_eq!(std::fs::read_to_string(&arquivo).unwrap(), "keep.a ssh-ed25519 CCCC\n");
        let _ = std::fs::remove_dir_all(&pasta);
    }

    /// The password goes only to the question of the host it is for: never to a host key to accept, a passphrase, a
    /// code, a new password, or the host of a `ProxyJump` on the way, whose ssh asks the same program.
    #[test]
    fn a_senha_so_responde_a_pergunta_do_host_dela() {
        let quem = "ana@srv.exemplo.com";
        assert!(pede_senha("ana@srv.exemplo.com's password: ", quem));
        assert!(pede_senha("(ana@srv.exemplo.com) Password: ", quem), "a server's own, keyboard-interactive");
        assert!(pede_senha("(ANA@SRV.exemplo.com) Password:\n", quem));
        assert!(!pede_senha("ana@salto.exemplo.com's password: ", quem), "the host of a ProxyJump");
        assert!(!pede_senha("ana@srv.exemplo.com.mau.invalid's password: ", quem));
        assert!(!pede_senha("(ana@salto.exemplo.com) Password: ", quem));
        assert!(!pede_senha(
            "The authenticity of host 'srv.exemplo.com (192.0.2.1)' can't be established.\nED25519 key fingerprint is \
             SHA256:x.\nAre you sure you want to continue connecting (yes/no/[fingerprint])? ",
            quem
        ));
        assert!(!pede_senha("Please type 'yes', 'no' or the fingerprint: ", quem));
        assert!(!pede_senha("Enter passphrase for key '/home/ana/.ssh/id_ed25519': ", quem));
        assert!(!pede_senha("(ana@srv.exemplo.com) Verification code: ", quem));
        assert!(!pede_senha("(ana@srv.exemplo.com) Enter new password: ", quem));
        assert!(!pede_senha("Enter ana@srv.exemplo.com's old password: ", quem));
        assert!(!pede_senha("", quem));
        // Who ssh says it signs in as: the user and the host name of its configuration, or the alias of the host key.
        let g = "user ana\nhostname SRV.exemplo.com\nport 22\n";
        assert_eq!(quem_em(g).as_deref(), Some("ana@srv.exemplo.com"));
        assert_eq!(quem_em(&format!("{g}hostkeyalias apelido\n")).as_deref(), Some("ana@apelido"));
        assert_eq!(quem_em("hostname srv\n"), None);
        assert_eq!(quem_em("user ana\nhostnamex srv\n"), None);
    }

    #[test]
    fn o_motivo_de_nao_chegar_vem_do_que_o_ssh_disse() {
        let m = |codigo, erros: &str, senha| motivo("srv", "ana@srv", Some(codigo), erros, senha).0;
        let negada = "ana@srv: Permission denied (publickey,password).\r\n";
        assert_eq!(m(255, negada, None), "senha");
        assert_eq!(m(255, "ana@srv: Permission denied (publickey,keyboard-interactive).\n", None), "senha");
        assert_eq!(m(255, negada, Some("x")), "senha");
        assert!(motivo("srv", "ana@srv", Some(255), negada, Some("x")).1.contains("“x” do Keep não entrou"));
        assert_eq!(m(255, "ana@srv: Permission denied (publickey).\n", None), "sem-conexao", "a password would not help");
        assert_eq!(m(255, "No ED25519 host key is known for srv and you have requested strict checking.\nHost key verification failed.\n", None), "chave-do-host");
        assert_eq!(m(255, "@@@ WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED! @@@\n", Some("x")), "chave-do-host");
        assert_eq!(m(255, "ssh: connect to host srv port 22: Connection refused\n", None), "sem-conexao");
        assert!(motivo("srv", "ana@srv", Some(255), "a\nssh: connect to host srv port 22: Connection refused\n", None)
            .1
            .ends_with("(ssh: connect to host srv port 22: Connection refused)"));
        assert_eq!(m(127, "sh: keep: not found\n", None), "sem-keep");
    }

    #[test]
    fn o_mesmo_sistema_e_o_mesmo_processador() {
        let aqui = format!(
            "{} {}",
            if cfg!(target_os = "macos") { "Darwin" } else { "Linux" },
            if cfg!(target_arch = "aarch64") { "arm64" } else { "x86_64" }
        );
        assert!(mesmo_sistema(&aqui), "{aqui}");
        assert!(!mesmo_sistema("FreeBSD amd64"));
        assert!(!mesmo_sistema(if cfg!(target_os = "macos") { "Linux aarch64" } else { "Darwin arm64" }));
    }

    /// What `uname -sm` says on each system `keep host instalar` knows: FreeBSD names its processors amd64 and arm64.
    #[test]
    fn o_sistema_que_o_uname_diz() {
        assert_eq!(sistema_de("FreeBSD amd64"), Some(("freebsd", "x86_64")));
        assert_eq!(sistema_de("FreeBSD arm64"), Some(("freebsd", "aarch64")));
        assert_eq!(sistema_de("Linux aarch64"), Some(("linux", "aarch64")));
        assert_eq!(sistema_de("Darwin arm64"), Some(("macos", "aarch64")));
        assert_eq!(sistema_de("OpenBSD amd64"), None);
        assert_eq!(sistema_de("FreeBSD riscv"), None);
        assert_eq!(sistema_de(""), None);
    }

    /// The line for a Windows server: the words as they are, for `cmd` or PowerShell to read; any word either would
    /// read its own way, and the line is not made.
    #[test]
    fn a_linha_do_windows_leva_so_palavras_que_o_shell_de_la_nao_le() {
        let ponte = linha_windows(KEEP_NO_WINDOWS, &["ponte", "--subir"]);
        assert_eq!(ponte.as_deref(), Some(r".local\bin\keep.exe ponte --subir"));
        assert_eq!(
            linha_windows(r"C:\Keep\keep.exe", &["ls", "--json", "--workspace=proj_1", "a.b:c/d+e@f"]).as_deref(),
            Some(r"C:\Keep\keep.exe ls --json --workspace=proj_1 a.b:c/d+e@f")
        );
        let mas = ["a b", "a&b", "a|b", "a%PATH%", "a^b", "\"a\"", "'a'", "a<b", "a>b", "(a)", "$env:x", "`a", "a;b"];
        for ma in mas.into_iter().chain(["a,b", "@a", "", "a\nb", "ã"]) {
            assert_eq!(linha_windows(KEEP_NO_WINDOWS, &["ls", ma]), None, "{ma:?}");
        }
        assert_eq!(linha_windows(r"C:\Program Files\Keep\keep.exe", &["ponte"]), None);
    }

    #[test]
    fn as_portas_de_volta_de_um_login_sao_achadas() {
        let oauth = "https://accounts.exemplo.invalid/o/auth?client_id=x&redirect_uri=http%3A%2F%2Flocalhost%3A8765%2Fcb&s=1";
        assert_eq!(portas_locais(oauth), vec![8765]);
        assert_eq!(portas_locais("http://127.0.0.1:9000/x"), vec![9000]);
        assert_eq!(portas_locais("https://x.invalid/?r=http%253A%252F%252Flocalhost%253A4321"), vec![4321], "encoded twice");
        assert!(portas_locais("http://localhost:80/").is_empty(), "a port under 1024 is root's here");
        assert!(portas_locais("https://exemplo.invalid/localhost").is_empty());
        assert_eq!(percent_decode("a%20b%zz%"), "a b%zz%");
    }

    #[test]
    fn so_se_abre_http_https_e_arquivo() {
        assert!(e_url("https://x.invalid") && e_url("HTTP://x.invalid"));
        assert!(!e_url("file:///etc/passwd") && !e_url("x-apple.systempreferences:a") && !e_url("/tmp/a"));
        assert!(espec_valida("8080:localhost:3000") && espec_valida("127.0.0.1:8080:[::1]:3000") && espec_valida("9000"));
        assert!(!espec_valida("-oProxyCommand=x") && !espec_valida("8080:a b:1") && !espec_valida(""));
    }

    #[test]
    fn os_lados_de_uma_copia() {
        assert_eq!(lado("srv:proj/a.txt"), Some(("srv", "proj/a.txt")));
        assert_eq!(lado("srv:"), Some(("srv", "")));
        assert_eq!(lado("./srv:a"), None, "a name of here with a colon");
        assert_eq!(lado("a.txt"), None);
        assert_eq!(lado("/tmp/x:y"), None);
    }

    /// The scripts of `keep cp`, run by a real `sh` as the shell there would run them, on one line.
    #[test]
    fn a_copia_so_aparece_inteira_e_nao_apaga_pasta() {
        let raiz = std::env::temp_dir().join(format!("keep-cp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz);
        std::fs::create_dir_all(raiz.join("origem/sub")).unwrap();
        std::fs::write(raiz.join("origem/sub/a.txt"), "um").unwrap();
        std::fs::create_dir_all(raiz.join("la")).unwrap();
        let roda = |linha: String, entrada: Option<&Path>| {
            let mut sh = Command::new("/bin/sh");
            sh.arg("-c").arg(&linha).stdout(Stdio::piped()).stderr(Stdio::null());
            sh.stdin(match entrada {
                Some(arquivo) => Stdio::from(std::fs::File::open(arquivo).unwrap()),
                None => Stdio::null(),
            });
            let saida = sh.output().unwrap();
            (saida.status.code(), String::from_utf8_lossy(&saida.stdout).into_owned())
        };
        assert!(!script(RECEBE, &[]).contains('\n'));
        let tar = raiz.join("fluxo.tar");
        let feito = Command::new("tar").arg("-cf").arg(&tar).arg("-C").arg(raiz.join("origem")).arg("sub").status().unwrap();
        assert!(feito.success());
        let la = raiz.join("la").display().to_string();
        // Received beside, nothing in place yet; put in place on the word.
        let (codigo, ditos) = roda(script(RECEBE, &[&la, "sub"]), Some(&tar));
        assert_eq!(codigo, Some(0));
        let ditos: Vec<&str> = ditos.lines().collect();
        assert_eq!(ditos[1], format!("{la}/sub"));
        assert!(!raiz.join("la/sub").exists(), "nothing at the destination before the word");
        assert_eq!(roda(script(CONFIRMA, &[ditos[0], "sub", ditos[1]]), None).0, Some(0));
        assert_eq!(std::fs::read_to_string(raiz.join("la/sub/a.txt")).unwrap(), "um");
        // A folder already there is refused, and what came is thrown away.
        assert_eq!(roda(script(RECEBE, &[&la, "sub"]), Some(&tar)).0, Some(3));
        // A send that did not go whole: thrown away, nothing left beside.
        let (_, ditos) = roda(script(RECEBE, &[&format!("{la}/outra"), "sub"]), Some(&tar));
        let temp = ditos.lines().next().unwrap().to_string();
        assert_eq!(roda(script(DESCARTA, &[&temp]), None).0, Some(0));
        assert!(!raiz.join("la/outra").exists());
        let sobras: Vec<_> = std::fs::read_dir(raiz.join("la")).unwrap().filter_map(Result::ok).map(|e| e.file_name()).collect();
        assert_eq!(sobras, vec![std::ffi::OsString::from("sub")], "nothing left beside");
        // Discarding is only ever of a folder `RECEBE` made.
        assert_eq!(roda(script(DESCARTA, &[&la]), None).0, Some(0));
        assert!(raiz.join("la/sub/a.txt").exists());
        // The sending side: a folder only with r; what is not there, said.
        let origem = raiz.join("origem/sub").display().to_string();
        assert_eq!(roda(script(ENVIA, &[&origem, ""]), None).0, Some(2));
        assert_eq!(roda(script(ENVIA, &[&raiz.join("nada").display().to_string(), "r"]), None).0, Some(3));
        let _ = std::fs::remove_dir_all(&raiz);
    }
}
