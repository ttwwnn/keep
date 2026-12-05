//! `keepd --sistema [--grupo keep]`: the shared mode of a Linux or FreeBSD server (docs/modos-do-servidor.md). Run by
//! root, it starts one keepd per user, running as that user, when somebody of its group asks; the user is the one the
//! system says connected, never one a client names. It reads and writes nothing of the tabs.

use std::ffi::{CStr, CString};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

/// The PATH of a keepd the service starts: a login's would come from PAM and the profile, which the shells of its
/// tabs still read.
const PATH_PADRAO: &str = "/usr/local/bin:/usr/bin:/bin:/usr/local/sbin:/usr/sbin:/sbin";

pub fn run(args: &[String]) -> Result<()> {
    let grupo = match args {
        [] => "keep".to_string(),
        [opcao, nome] if opcao == "--grupo" => nome.clone(),
        _ => bail!("uso: keepd --sistema [--grupo NOME]"),
    };
    if unsafe { libc::geteuid() } != 0 {
        bail!("keepd --sistema roda como root (docs/modos-do-servidor.md)");
    }
    let gid = gid_do_grupo(&grupo).with_context(|| format!("não há o grupo {grupo}"))?;
    let base = keep_proto::sistema::pasta();
    pasta_do_root(&base, 0o755)?;
    pasta_do_root(&base.join("u"), 0o711)?;
    let caminho = keep_proto::sistema::socket();
    let _ = std::fs::remove_file(&caminho);
    // Born closed (0600 root), and only then opened to the group: never a moment open to everyone.
    let antes = unsafe { libc::umask(0o177) };
    let escuta = UnixListener::bind(&caminho).with_context(|| format!("escutar em {}", caminho.display()));
    unsafe { libc::umask(antes) };
    let escuta = escuta?;
    chown(&caminho, 0, gid)?;
    std::fs::set_permissions(&caminho, std::fs::Permissions::from_mode(0o660))?;
    // The keepds it starts are reaped by the kernel; each puts SIGCHLD back for its own tabs (`sobe`).
    unsafe { libc::signal(libc::SIGCHLD, libc::SIG_IGN) };
    eprintln!("keepd --sistema em {} (grupo {grupo})", caminho.display());
    for conexao in escuta.incoming() {
        let Ok(mut conexao) = conexao else { continue };
        let resposta = match atende(&conexao, gid) {
            Ok(()) => "pronto\n".to_string(),
            Err(e) => format!("erro {e:#}\n"),
        };
        let _ = conexao.write_all(resposta.as_bytes());
    }
    Ok(())
}

/// One request: whoever connected, as the system says, gets their keepd up.
fn atende(conexao: &UnixStream, grupo: libc::gid_t) -> Result<()> {
    let uid = keep_proto::net::peer_uid(conexao).context("quem conectou")?;
    if uid == 0 {
        bail!("o root usa o modo pessoal");
    }
    let usuario = Usuario::de(uid).context("um usuário sem entrada no passwd")?;
    if !usuario.grupos.contains(&grupo) {
        bail!("{} não é do grupo do Keep", usuario.nome);
    }
    let socket = keep_proto::sistema::socket_do_usuario(uid);
    if keep_proto::net::connect(&socket).is_ok() {
        return Ok(());
    }
    let pasta = socket.parent().context("sem pasta")?;
    pasta_do_usuario(pasta, &usuario)?;
    sobe(&usuario, &socket)?;
    let fim = Instant::now() + Duration::from_secs(5);
    while Instant::now() < fim {
        if keep_proto::net::connect(&socket).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    bail!("o keepd de {} não subiu", usuario.nome)
}

/// The keepd of `usuario`, as `usuario`: their groups, their gid and uid (and no way back to root), an environment of
/// their own made from the passwd, their home as the working folder, listening at `socket`.
fn sobe(usuario: &Usuario, socket: &Path) -> Result<()> {
    let exe = std::env::current_exe().context("onde está este keepd")?;
    let (uid, gid, grupos) = (usuario.uid, usuario.gid, usuario.grupos.clone());
    let casa = CString::new(usuario.casa.as_os_str().as_encoded_bytes()).context("pasta pessoal")?;
    let mut cmd = Command::new(exe);
    cmd.env_clear()
        .env("HOME", &usuario.casa)
        .env("USER", &usuario.nome)
        .env("LOGNAME", &usuario.nome)
        .env("SHELL", &usuario.shell)
        .env("PATH", PATH_PADRAO)
        .env("LANG", "C.UTF-8")
        .env("KEEP_SOCKET", socket)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // SAFETY: between fork and exec only calls that take no lock (setgroups, setgid, setuid, umask, chdir, signal),
    // on values made before the fork.
    unsafe {
        cmd.pre_exec(move || {
            libc::signal(libc::SIGCHLD, libc::SIG_DFL);
            if libc::setgroups(grupos.len() as _, grupos.as_ptr()) != 0
                || libc::setgid(gid) != 0
                || libc::setuid(uid) != 0
            {
                return Err(io::Error::last_os_error());
            }
            if libc::setuid(0) == 0 {
                return Err(io::Error::other("voltou a root"));
            }
            libc::umask(0o022);
            // A home it cannot enter (gone, or on a disk not mounted) leaves the keepd in /, as a login would.
            if libc::chdir(casa.as_ptr()) != 0 {
                libc::chdir(c"/".as_ptr());
            }
            Ok(())
        });
    }
    cmd.spawn().with_context(|| format!("subir o keepd de {}", usuario.nome))?;
    Ok(())
}

/// What the passwd and the group file say of a user.
struct Usuario {
    uid: libc::uid_t,
    gid: libc::gid_t,
    nome: String,
    casa: PathBuf,
    shell: String,
    grupos: Vec<libc::gid_t>,
}

impl Usuario {
    fn de(uid: libc::uid_t) -> Option<Usuario> {
        let mut pw: libc::passwd = unsafe { std::mem::zeroed() };
        let mut buf = vec![0 as libc::c_char; 16 * 1024];
        let mut achado: *mut libc::passwd = std::ptr::null_mut();
        // SAFETY: every pointer is valid for the call, and the strings it fills live in `buf`, read before it goes.
        let r = unsafe { libc::getpwuid_r(uid, &mut pw, buf.as_mut_ptr(), buf.len(), &mut achado) };
        if r != 0 || achado.is_null() {
            return None;
        }
        fn texto(p: *const libc::c_char) -> String {
            // SAFETY: a NUL-terminated string of the passwd entry, alive while `buf` is.
            unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
        }
        let nome = texto(pw.pw_name);
        let grupos = grupos_de(pw.pw_name, pw.pw_gid)?;
        Some(Usuario {
            uid,
            gid: pw.pw_gid,
            casa: PathBuf::from(texto(pw.pw_dir)),
            shell: texto(pw.pw_shell),
            nome,
            grupos,
        })
    }
}

/// The groups of a user: the primary one and every one the group file lists them in.
fn grupos_de(nome: *const libc::c_char, gid: libc::gid_t) -> Option<Vec<libc::gid_t>> {
    let mut n: libc::c_int = 64;
    loop {
        let mut grupos = vec![0 as libc::gid_t; n as usize];
        let antes = n;
        // SAFETY: `grupos` holds `n` entries; the call says how many it needed when that is not enough.
        let r = unsafe { libc::getgrouplist(nome, gid as _, grupos.as_mut_ptr() as *mut _, &mut n) };
        if r >= 0 {
            grupos.truncate(n as usize);
            return Some(grupos);
        }
        if n <= antes {
            n = antes * 2;
        }
        if n > 65536 {
            return None;
        }
    }
}

fn gid_do_grupo(nome: &str) -> Option<libc::gid_t> {
    let nome = CString::new(nome).ok()?;
    let mut gr: libc::group = unsafe { std::mem::zeroed() };
    let mut buf = vec![0 as libc::c_char; 16 * 1024];
    let mut achado: *mut libc::group = std::ptr::null_mut();
    // SAFETY: as in `Usuario::de`.
    let r = unsafe { libc::getgrnam_r(nome.as_ptr(), &mut gr, buf.as_mut_ptr(), buf.len(), &mut achado) };
    (r == 0 && !achado.is_null()).then_some(gr.gr_gid)
}

/// A folder of root's with `modo`, made when missing; one that is somebody else's, or a link, stops the service.
fn pasta_do_root(pasta: &Path, modo: u32) -> Result<()> {
    match std::fs::symlink_metadata(pasta) {
        Ok(m) if m.is_dir() && m.uid() == 0 => {}
        Ok(_) => bail!("{} existe e não é uma pasta do root", pasta.display()),
        Err(_) => {
            std::fs::DirBuilder::new().mode(modo).create(pasta).with_context(|| format!("criar {}", pasta.display()))?
        }
    }
    std::fs::set_permissions(pasta, std::fs::Permissions::from_mode(modo))?;
    Ok(())
}

/// `u/<uid>`: the user's own (0700), made for them; one there with another owner, another mode or that is a link is
/// refused, not fixed. Nobody but root makes anything in `u/` (0711), so what is there was made here.
fn pasta_do_usuario(pasta: &Path, usuario: &Usuario) -> Result<()> {
    match std::fs::symlink_metadata(pasta) {
        Ok(m) if m.is_dir() && m.uid() == usuario.uid && m.mode() & 0o777 == 0o700 => Ok(()),
        Ok(_) => bail!("{} não é uma pasta só de {}", pasta.display(), usuario.nome),
        Err(_) => {
            std::fs::DirBuilder::new().mode(0o700).create(pasta)?;
            chown(pasta, usuario.uid, usuario.gid)
        }
    }
}

fn chown(caminho: &Path, uid: libc::uid_t, gid: libc::gid_t) -> Result<()> {
    let c = CString::new(caminho.as_os_str().as_encoded_bytes())?;
    // SAFETY: a valid C string for the call.
    if unsafe { libc::chown(c.as_ptr(), uid, gid) } != 0 {
        return Err(io::Error::last_os_error()).with_context(|| format!("chown {}", caminho.display()));
    }
    Ok(())
}
