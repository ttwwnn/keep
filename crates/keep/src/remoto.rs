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
//! its own (`keep host add`), kept in `~/.config/keep/hosts.json`.

use std::io::{self, Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use keep_proto::{ClientMsg, ServerMsg};
use serde_json::{Value, json};

/// What the bridge writes first, once it holds a connection to the daemon: whatever comes before it is the noise of
/// the remote shell's startup files, whatever comes after it is the protocol.
const MARCA: &[u8] = b"\0keep-ponte 1\n";
/// The most noise skipped while looking for the mark.
const RUIDO_MAX: usize = 64 * 1024;
/// The exit code of `keep ls --host` (and of the other commands run there) when ssh did not get there, or found no
/// `keep` there.
pub const SEM_CONEXAO: i32 = 5;
/// The frames the relay looks into, header included: the small ones — an attached, an ended, a resize. The output of
/// the tabs passes through it as it came.
const PEQUENO: usize = 5 + 64;
/// The longest wait between two tries at making a dropped connection again.
const ESPERA_MAX: Duration = Duration::from_secs(10);

/// `<host>:<workspace>`, as `keep` reads its argument: the host a named host or an ssh destination (`user@host`, or
/// a `Host` of `~/.ssh/config`); the workspace empty for the picker, there.
pub fn alvo(arg: &str) -> Option<(&str, &str)> {
    let (host, ws) = arg.split_once(':')?;
    destino_valido(host).then_some((host, ws))
}

/// A destination ssh reads as one, and only as one: never an option (`-oProxyCommand=…`), never two words.
fn destino_valido(host: &str) -> bool {
    !host.is_empty() && !host.starts_with('-') && host.chars().all(|c| c.is_ascii_alphanumeric() || "._@%+-".contains(c))
}

/// `--host H` or `--host=H` among `args`: the host, and the arguments without it. `None` when there is no `--host`.
pub fn opcao_host(args: &[String]) -> Option<Result<(String, Vec<String>), String>> {
    let i = args.iter().position(|a| a == "--host" || a.starts_with("--host="))?;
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
pub fn conecta(host: &str, subir: bool) -> io::Result<UnixStream> {
    conecta_com(host, subir, true)
}

/// `interativo` lets ssh ask for a password or a passphrase and say what went wrong; a try at making a dropped
/// connection again does neither (`BatchMode`): it runs under a tab drawn on the screen.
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
pub fn conecta_refazendo(host: &str) -> io::Result<UnixStream> {
    let ponte = conecta(host, true)?;
    let (cliente, nosso) = UnixStream::pair()?;
    let host = host.to_string();
    std::thread::spawn(move || revezar(&host, nosso, ponte));
    Ok(cliente)
}

/// What the relay keeps of a connection to ask for it again.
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

/// `keep <args>` run on `host`, its output on this one's: its exit code, or `SEM_CONEXAO` (said in JSON with
/// `json`) when ssh did not get there or found no `keep` there.
pub fn executa(host: &str, args: &[String], json: bool) -> i32 {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let mut cmd = ssh(&destino(host), &args, true);
    cmd.stdin(Stdio::null());
    let falha = |erro: &str, mensagem: String| {
        if json {
            println!("{}", json!({ "ok": false, "erro": erro, "mensagem": mensagem }));
        } else {
            eprintln!("keep: {mensagem}");
        }
        SEM_CONEXAO
    };
    match cmd.status().map(|s| s.code()) {
        Err(e) => falha("sem-ssh", format!("não consegui rodar o ssh ({e})")),
        Ok(Some(255)) => falha("sem-conexao", format!("o ssh não chegou a {host}")),
        // 127 where there is none; 126 where there is one that does not run there, and from the `sh` of a Mac.
        Ok(Some(126 | 127)) => falha("sem-keep", sem_keep(host)),
        Ok(codigo) => codigo.unwrap_or(1),
    }
}

/// `keep ponte [--subir]`, run on the server by ssh for `conecta`: this standard input and output joined to the
/// daemon's socket, once the mark is written. `--subir` starts the daemon first, when it is not running.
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
    let mut saida = io::stdout().lock();
    if saida.write_all(MARCA).and_then(|_| saida.flush()).is_err() {
        return 1;
    }
    let Ok(mut entrada) = daemon.try_clone() else { return 1 };
    std::thread::spawn(move || {
        let _ = io::copy(&mut io::stdin().lock(), &mut entrada);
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

/// The ssh that reaches `host` and runs `keep <args>` there: from `~/.local/bin` (where it goes without root,
/// docs/remoto.md) or else the PATH; or from `KEEP_REMOTO_KEEP`, a full path, when it is somewhere else.
fn ssh(host: &str, args: &[&str], interativo: bool) -> Command {
    let keep = std::env::var("KEEP_REMOTO_KEEP").unwrap_or_else(|_| "keep".into());
    ssh_linha(host, &comando_remoto(&keep, args), interativo)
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
    if !interativo {
        cmd.args(["-o", "BatchMode=yes"]);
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

/// The command line ssh gives the remote shell, which reads it as words: `<programa> <args>`, run by `sh` (any login
/// shell can start it), each word quoted for it, with `~/.local/bin` ahead in the PATH.
fn comando_remoto(programa: &str, args: &[&str]) -> String {
    let mut linha = String::from(r#"sh -c 'PATH="$HOME/.local/bin:$PATH"; export PATH; exec "$0" "$@"'"#);
    for palavra in std::iter::once(programa).chain(args.iter().copied()) {
        linha.push(' ');
        linha.push_str(&aspas(palavra));
    }
    linha
}

/// `s` as one word for a POSIX shell.
fn aspas(s: &str) -> String {
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "_./:=@%+,-".contains(c)) {
        return s.to_string();
    }
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// `/tmp/keep-ssh-<uid>`, for the sockets of the shared connections: the user's alone (made 0700; one that is
/// somebody else's, or open to anybody else, is not used), and short — a socket's path has room for about a hundred
/// bytes, and ssh adds 40 for `%C` and 17 more while making it.
fn pasta_de_controle() -> Option<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    let uid = unsafe { libc::geteuid() };
    let dir = PathBuf::from(format!("/tmp/keep-ssh-{uid}"));
    let _ = std::fs::DirBuilder::new().mode(0o700).create(&dir);
    let m = std::fs::symlink_metadata(&dir).ok()?;
    (m.is_dir() && m.uid() == uid && m.mode() & 0o077 == 0).then_some(dir)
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
fn explica(host: &str, saida: Option<ExitStatus>, erro: &io::Error) -> String {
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
fn arquivo_hosts() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".config")))?;
    Some(base.join("keep").join("hosts.json"))
}

/// The named hosts in `arquivo`, in the order they were added: (name, destination). One the file was given by hand
/// that is not a destination ssh reads as one is left out, as `keep host add` would have refused it.
fn hosts_em(arquivo: &Path) -> Vec<(String, String)> {
    let Ok(texto) = std::fs::read(arquivo) else { return Vec::new() };
    let lista = serde_json::from_slice::<Value>(&texto).ok().and_then(|v| v.get("hosts")?.as_array().cloned());
    lista
        .unwrap_or_default()
        .iter()
        .filter_map(|h| Some((h.get("nome")?.as_str()?.to_string(), h.get("destino")?.as_str()?.to_string())))
        .filter(|(nome, destino)| destino_valido(nome) && destino_valido(destino))
        .collect()
}

/// Written beside and renamed over: a reader never finds half a file.
fn grava_hosts_em(arquivo: &Path, lista: &[(String, String)]) -> io::Result<()> {
    let pasta = arquivo.parent().ok_or_else(|| io::Error::other("sem pasta"))?;
    std::fs::create_dir_all(pasta)?;
    let hosts: Vec<Value> = lista.iter().map(|(nome, destino)| json!({ "nome": nome, "destino": destino })).collect();
    let temp = pasta.join(".hosts.json.novo");
    std::fs::write(&temp, format!("{:#}\n", json!({ "hosts": hosts })))?;
    std::fs::rename(&temp, arquivo)
}

fn hosts() -> Vec<(String, String)> {
    arquivo_hosts().map(|a| hosts_em(&a)).unwrap_or_default()
}

/// The ssh destination `host` stands for: a named host's (`keep host add`), or `host` itself.
pub fn destino(host: &str) -> String {
    hosts().into_iter().find(|(nome, _)| nome == host).map(|(_, d)| d).unwrap_or_else(|| host.to_string())
}

/// `keep host [ls|add|rm|instalar]` (docs/remoto.md). Exit codes: 0 done; 2 a bad argument; 3 no such host; 5 ssh
/// did not get there.
pub fn host_cli(args: &[String]) -> i32 {
    let json = args.iter().any(|a| a == "--json");
    let pos: Vec<&str> = args.iter().map(String::as_str).filter(|a| *a != "--json").collect();
    let Some(arquivo) = arquivo_hosts() else {
        eprintln!("keep: sem HOME, não há onde guardar os hosts");
        return 1;
    };
    match pos.as_slice() {
        [] | ["ls"] => {
            let lista = hosts_em(&arquivo);
            if json {
                let hosts: Vec<Value> = lista.iter().map(|(n, d)| json!({ "nome": n, "destino": d })).collect();
                println!("{}", json!({ "ok": true, "hosts": hosts }));
            } else if lista.is_empty() {
                println!("nenhum host (keep host add <nome> <user@host>)");
            }
            for (nome, destino) in lista.iter().filter(|_| !json) {
                println!("{nome:<20} {destino}");
            }
            0
        }
        ["add", nome, destino] => {
            if !destino_valido(nome) || !destino_valido(destino) {
                eprintln!("keep: “{nome}” e “{destino}” precisam ser letras, dígitos e ._@%+-, sem começar com -");
                return 2;
            }
            let mut lista = hosts_em(&arquivo);
            match lista.iter_mut().find(|(n, _)| n == nome) {
                Some(h) => h.1 = destino.to_string(),
                None => lista.push((nome.to_string(), destino.to_string())),
            }
            match grava_hosts_em(&arquivo, &lista) {
                Ok(()) => {
                    println!("{nome} → {destino}");
                    0
                }
                Err(e) => {
                    eprintln!("keep: não consegui gravar {} ({e})", arquivo.display());
                    1
                }
            }
        }
        ["rm", nome] => {
            let mut lista = hosts_em(&arquivo);
            let antes = lista.len();
            lista.retain(|(n, _)| n != nome);
            if lista.len() == antes {
                eprintln!("keep: nenhum host “{nome}”");
                return 3;
            }
            match grava_hosts_em(&arquivo, &lista) {
                Ok(()) => 0,
                Err(e) => {
                    eprintln!("keep: não consegui gravar {} ({e})", arquivo.display());
                    1
                }
            }
        }
        ["instalar", host] if destino_valido(host) => instalar(host, None),
        ["instalar", host, "--de", pasta] if destino_valido(host) => instalar(host, Some(Path::new(pasta))),
        _ => {
            eprintln!(
                "uso: keep host [ls] [--json] | keep host add <nome> <user@host> | keep host rm <nome> |\n     \
                 keep host instalar <host> [--de PASTA]"
            );
            2
        }
    }
}

/// `keep host instalar <host> [--de PASTA]`: `keep` and `keepd` into `~/.local/bin` there, without root — from
/// PASTA (`tools/build-linux.sh` puts Linux's in `dist/linux-<arch>`), or this computer's own when that one runs the
/// same system on the same processor; then the description of xterm-ghostty, when this computer has it and that one
/// has not. Each file is written beside and renamed over: a `keep` running there goes on running.
fn instalar(host: &str, de: Option<&Path>) -> i32 {
    let destino = destino(host);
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
            eprintln!("keep: {host} roda {la}, e este computador não: compile com tools/build-linux.sh e passe --de dist/linux-<arch>");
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
    let mut partes = uname.split_whitespace();
    let sistema = match partes.next() {
        Some("Darwin") => "macos",
        Some("Linux") => "linux",
        _ => return false,
    };
    let processador = match partes.next() {
        Some("arm64" | "aarch64") => "aarch64",
        Some("x86_64" | "amd64") => "x86_64",
        _ => return false,
    };
    sistema == std::env::consts::OS && processador == std::env::consts::ARCH
}

#[cfg(test)]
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
        let lista = vec![("srv".to_string(), "ana@srv.exemplo.com".to_string()), ("mini".into(), "mac-mini".into())];
        grava_hosts_em(&arquivo, &lista).unwrap();
        assert_eq!(hosts_em(&arquivo), lista);
        // A destination given by hand that ssh would read as an option is left out.
        std::fs::write(&arquivo, r#"{"hosts":[{"nome":"mau","destino":"-oProxyCommand=x"},{"nome":"bom","destino":"b"}]}"#)
            .unwrap();
        assert_eq!(hosts_em(&arquivo), vec![("bom".to_string(), "b".to_string())]);
        let _ = std::fs::remove_dir_all(&pasta);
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
}
