//! The Keep of another computer, reached by ssh (docs/remoto.md).
//!
//! No port and no login of its own: `ssh <host> keep ponte` runs the `keep` there as a bridge between its standard
//! input and output and the daemon's socket, so ssh is the transport and its login the only one. The daemon takes
//! only its own user's connections (`net::peer_is_owner`): a login reaches that user's tabs and no one else's. Every
//! connection the client makes — a list, an attach — is one more session over one shared ssh connection
//! (`ControlMaster`): a channel each, not a handshake each.
//!
//! Here the bridge is one end of a socket pair whose other end is ssh's standard input and output: the client talks
//! to it as it talks to the daemon's own socket, and nothing above this module knows the difference.

use std::io::{self, Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Command, ExitStatus, Stdio};

/// What the bridge writes first, once it holds a connection to the daemon: whatever comes before it is the noise of
/// the remote shell's startup files, whatever comes after it is the protocol.
const MARCA: &[u8] = b"\0keep-ponte 1\n";
/// The most noise skipped while looking for the mark.
const RUIDO_MAX: usize = 64 * 1024;
/// The exit code of `keep ls --host` when ssh did not get there, or found no `keep` there.
pub const SEM_CONEXAO: i32 = 5;

/// `<host>:<workspace>`, as `keep` reads its argument: the host an ssh destination (`user@host`, or a `Host` of
/// `~/.ssh/config`); the workspace empty for the picker, there.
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

/// A connection to the daemon of `host`, through `keep ponte` there. `subir` starts that daemon when it is not
/// running, as `keep` does here.
pub fn conecta(host: &str, subir: bool) -> io::Result<UnixStream> {
    let (nosso, deles) = UnixStream::pair()?;
    let args: &[&str] = if subir { &["ponte", "--subir"] } else { &["ponte"] };
    let mut cmd = ssh(host, args);
    cmd.stdin(Stdio::from(OwnedFd::from(deles.try_clone()?))).stdout(Stdio::from(OwnedFd::from(deles)));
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

/// `keep <args>` run on `host`, its output on this one's: its exit code, or `SEM_CONEXAO` (said in JSON with
/// `json`) when ssh did not get there or found no `keep` there.
pub fn executa(host: &str, args: &[String], json: bool) -> i32 {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let mut cmd = ssh(host, &args);
    cmd.stdin(Stdio::null());
    let falha = |erro: &str, mensagem: String| {
        if json {
            println!("{}", serde_json::json!({ "ok": false, "erro": erro, "mensagem": mensagem }));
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

/// The ssh that reaches `host` and runs `keep <args>` there.
fn ssh(host: &str, args: &[&str]) -> Command {
    let mut cmd = Command::new(std::env::var_os("KEEP_SSH").unwrap_or_else(|| "ssh".into()));
    // No terminal: the stream is the protocol's. No agent and no X11 forwarded: the bridge needs neither. No escape
    // character: a `~.` in the stream is data. Neither the forwards nor the remote command the person's config gives
    // this host: those are for their own ssh.
    cmd.args(["-T", "-a", "-x", "-e", "none", "-o", "ClearAllForwardings=yes", "-o", "RemoteCommand=none"]);
    // A connection gone dead noticed within a minute, a host that does not answer given up after 20 s.
    cmd.args(["-o", "ServerAliveInterval=15", "-o", "ServerAliveCountMax=3", "-o", "ConnectTimeout=20"]);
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
    // `keep` from `~/.local/bin` (where it goes without root, docs/remoto.md) or else the PATH; or from
    // `KEEP_REMOTO_KEEP`, a full path, when it is somewhere else.
    let keep = std::env::var("KEEP_REMOTO_KEEP").unwrap_or_else(|_| "keep".into());
    cmd.arg("--").arg(host).arg(comando_remoto(&keep, args));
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
    format!("não há um keep que rode em {host}: nem em ~/.local/bin, nem no PATH (docs/remoto.md, “Instalar no servidor”)")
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

    /// Each word reaches the remote `keep` as it was, through the remote shell and the `sh -c` of the command line.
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
}
