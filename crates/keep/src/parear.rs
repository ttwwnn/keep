//! `keep host parear` and `keep host aceitar-aparelho` (docs/android.md): a device paired with this computer by a QR
//! on the terminal, through the sshd that is already here — no port and no secret of Keep's own.
//!
//! `parear` puts a one-use ed25519 key into `authorized_keys`, restricted to running `aceitar-aparelho` and expiring
//! in ten minutes, and shows a code (`keep_proto::pareamento`) with this computer's addresses, its host key, the path
//! of this `keep` and that key's seed. The device checks the host key, logs in once with the one-use key and sends
//! its own public key on standard input; `aceitar-aparelho` swaps the one-use line for the device's, restricted
//! (`restrict`: no terminal, no forwarding), and tells `parear`, which says so and ends. With `--encaminhar`, for a
//! computer that pairs with `keep host adicionar`, the line lets ports be forwarded too (`restrict,port-forwarding`),
//! which `keep encaminhar` and the `localhost` of `keep abrir` need. Unix only: the sshd it leans on is the macOS or
//! Linux one.
//!
//! An sshd that takes only a password takes no one-use key either: the device logs in with the password the person
//! types and runs `aceitar-aparelho --pela-senha <one-use public key>`, which finds the pairing by that key (the
//! device has it from the code) and does the same.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

// The code itself, read by the app and by the `keep` of another computer, is `keep_proto::pareamento`.
use keep_proto::pareamento::{
    Codigo, caminho_simples, escreve_codigo, impressao_digital, le_linha_de_chave, linha_de_chave, publica_ed25519,
};

/// How long a code may be used.
const PRAZO: Duration = Duration::from_secs(600);
/// What the one-use key's line in `authorized_keys` is known by.
const MARCA_TEMPORARIA: &str = "keep-parear-";

const USO: &str = "uso: keep host parear [--porta N] [--endereco A]... [--nome N] [--sem-qr] [--encaminhar]\n     \
                   (no computador que o celular vai alcançar; ver docs/android.md)";

/// The addresses this computer may be reached at, in the order a device should try them: Tailscale's (100.64.0.0/10)
/// first, which go on working off the home network, then the private ones of the local network, then any other.
pub fn enderecos() -> Vec<String> {
    let mut lista: Vec<std::net::Ipv4Addr> = Vec::new();
    // SAFETY: getifaddrs hands a list this walks without keeping, and frees it with freeifaddrs; every pointer is
    // checked for null before it is read.
    unsafe {
        let mut inicio: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut inicio) != 0 {
            return Vec::new();
        }
        let mut p = inicio;
        while !p.is_null() {
            let ifa = &*p;
            let ligada = ifa.ifa_flags & libc::IFF_UP as libc::c_uint != 0;
            if ligada && !ifa.ifa_addr.is_null() && (*ifa.ifa_addr).sa_family as libc::c_int == libc::AF_INET {
                let sin = &*(ifa.ifa_addr as *const libc::sockaddr_in);
                lista.push(std::net::Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr)));
            }
            p = ifa.ifa_next;
        }
        libc::freeifaddrs(inicio);
    }
    ordena_enderecos(lista)
}

/// Tailscale's first, the local network's next, the rest last; loopback and link-local left out, each once.
fn ordena_enderecos(lista: Vec<std::net::Ipv4Addr>) -> Vec<String> {
    let tailscale = |ip: &std::net::Ipv4Addr| ip.octets()[0] == 100 && (64..128).contains(&ip.octets()[1]);
    let mut uteis: Vec<std::net::Ipv4Addr> =
        lista.into_iter().filter(|ip| !ip.is_loopback() && !ip.is_link_local() && !ip.is_unspecified()).collect();
    uteis.sort_by_key(|ip| if tailscale(ip) { 0 } else if ip.is_private() { 1 } else { 2 });
    let mut vistos = Vec::new();
    for ip in uteis.into_iter().map(|ip| ip.to_string()) {
        if !vistos.contains(&ip) {
            vistos.push(ip);
        }
    }
    vistos
}

/// `keep host parear`.
pub fn parear(args: &[String]) -> i32 {
    let mut porta: u16 = 22;
    let mut enderecos_dados: Vec<String> = Vec::new();
    let mut nome: Option<String> = None;
    let mut sem_qr = false;
    let mut pela_janela = false;
    let mut encaminhar = false;
    let mut chaves: Option<PathBuf> = None;
    let mut chave_do_host: Option<PathBuf> = None;
    let mut i = 1;
    while i < args.len() {
        let valor = args.get(i + 1).cloned();
        match (args[i].as_str(), valor) {
            ("--porta", Some(v)) => match v.parse::<u16>() {
                Ok(p) if p != 0 => porta = p,
                _ => return erro_de_uso(&format!("“{v}” não é uma porta")),
            },
            ("--endereco", Some(v)) if keep_proto::pareamento::endereco_valido(&v) => enderecos_dados.push(v),
            ("--endereco", Some(v)) => return erro_de_uso(&format!("“{v}” não é um endereço")),
            ("--nome", Some(v)) => nome = Some(v),
            // For tests: another authorized_keys and another host key than the sshd's of this computer.
            ("--chaves", Some(v)) => chaves = Some(PathBuf::from(v)),
            ("--chave-do-host", Some(v)) => chave_do_host = Some(PathBuf::from(v)),
            ("--pela-janela", _) => {
                pela_janela = true;
                i += 1;
                continue;
            }
            ("--sem-qr", _) => {
                sem_qr = true;
                i += 1;
                continue;
            }
            ("--encaminhar", _) => {
                encaminhar = true;
                i += 1;
                continue;
            }
            (outro, _) => return erro_de_uso(&format!("opção desconhecida ou sem valor: {outro}")),
        }
        i += 2;
    }
    match faz_parear(porta, enderecos_dados, nome, sem_qr, pela_janela, encaminhar, chaves, chave_do_host) {
        Ok(()) => 0,
        Err(e) => {
            if pela_janela {
                let _ = writeln!(io::stdout().lock(), "{}", serde_json::json!({ "erro": e }));
            } else {
                eprintln!("keep: {e}");
            }
            1
        }
    }
}

fn erro_de_uso(motivo: &str) -> i32 {
    eprintln!("keep: {motivo}\n{USO}");
    2
}

fn faz_parear(
    porta: u16,
    enderecos_dados: Vec<String>,
    nome: Option<String>,
    sem_qr: bool,
    pela_janela: bool,
    encaminhar: bool,
    chaves: Option<PathBuf>,
    chave_do_host: Option<PathBuf>,
) -> Result<(), String> {
    let home = std::env::var_os("HOME").map(PathBuf::from).ok_or("sem HOME")?;
    let chaves = chaves.or_else(arquivo_de_chaves).ok_or("sem HOME")?;
    if std::net::TcpStream::connect_timeout(&([127, 0, 0, 1], porta).into(), Duration::from_secs(2)).is_err() {
        if cfg!(target_os = "macos") && pela_janela {
            return Err("O Acesso Remoto (Login Remoto) pode estar desligado. Ative-o em Ajustes do Sistema > Geral > Compartilhamento e clique em Gerar outro.".into());
        }
        return Err(format!(
            "nenhum sshd responde na porta {porta} deste computador{}",
            if cfg!(target_os = "macos") {
                ": ligue o Login Remoto em Ajustes do Sistema > Geral > Compartilhamento e rode de novo"
            } else {
                " (instale e ligue o openssh-server, ou diga a porta com --porta)"
            }
        ));
    }
    let chave_do_host = match chave_do_host {
        Some(arquivo) => le_chave_publica(&arquivo)?,
        None => chave_deste_host()?,
    };
    let keep = std::env::current_exe()
        .and_then(|p| p.canonicalize())
        .map_err(|e| format!("não achei este keep ({e})"))?
        .to_string_lossy()
        .into_owned();
    if !caminho_simples(&keep) {
        return Err(format!("o caminho deste keep ({keep}) tem aspas ou controles; mova-o para outro lugar"));
    }
    let enderecos = if enderecos_dados.is_empty() { enderecos() } else { enderecos_dados };
    if enderecos.is_empty() {
        return Err("este computador não tem um endereço de rede (diga um com --endereco)".into());
    }
    let usuario = std::env::var("USER")
        .or_else(|_| std::env::var("LOGNAME"))
        .ok()
        .filter(|u| keep_proto::pareamento::usuario_valido(u))
        .ok_or("sem USER, ou um USER que um login não aceita")?;
    let nome = nome.unwrap_or_else(nome_do_computador);

    ouve_cancelamento();
    let nonce = nonce()?;
    let pasta = pasta_de_parear(&home, &nonce)?;
    let feito = (|| -> Result<(), String> {
        let (semente, chave_temporaria) = chave_temporaria(&pasta, &nonce)?;
        let publica_temporaria = le_linha_de_chave(&chave_temporaria)
            .ok()
            .and_then(|(blob, _)| publica_ed25519(&blob))
            .ok_or("a chave temporária não é ed25519")?;
        std::fs::write(pasta.join("nonce"), &nonce).map_err(|e| format!("não consegui gravar em {} ({e})", pasta.display()))?;
        // What `aceitar-aparelho --pela-senha` finds here, beside the one-use key, for an sshd that takes only a password.
        std::fs::write(pasta.join("chaves"), chaves.to_string_lossy().as_bytes())
            .and_then(|()| if encaminhar { std::fs::write(pasta.join("encaminhar"), "") } else { Ok(()) })
            .map_err(|e| format!("não consegui gravar em {} ({e})", pasta.display()))?;
        let vence = agora() + PRAZO.as_secs();
        let linha = linha_temporaria(&chave_temporaria, &keep, &nonce, &pasta, &chaves, vence, encaminhar)?;
        if cancelado(pela_janela) {
            return Err("pareamento cancelado; o código não vale mais".into());
        }
        edita_chaves(&chaves, None, Some(&linha)).map_err(|e| format!("não consegui gravar {} ({e})", chaves.display()))?;
        let codigo = Codigo {
            nome,
            usuario,
            porta,
            enderecos,
            chave_do_host: chave_do_host.clone(),
            keep: Some(keep.clone()),
            semente: Some(semente),
            publica_temporaria: Some(publica_temporaria),
            vence,
        };
        let texto = escreve_codigo(&codigo);
        if pela_janela {
            // Only the parent app reads this pipe. No terminal escape codes, arguments or events carry the code.
            let mut saida = io::stdout().lock();
            writeln!(saida, "{}", serde_json::json!({
                "codigo": texto,
                "impressao": impressao_digital(&chave_do_host),
                "vence": vence,
            }))
            .and_then(|()| saida.flush())
            .map_err(|_| "a janela do pareamento fechou")?;
        } else {
            if !sem_qr {
                println!("{}", qr(&texto)?);
                println!("Escaneie com o app do Keep no celular (ou cole o código abaixo nele).");
            }
            println!("{texto}");
            println!("Este computador: {}", impressao_digital(&chave_do_host));
            println!("O celular mostra essa mesma impressão digital antes de guardar o computador. Ctrl+C cancela; vale por 10 minutos.");
            // The code has no quote of its own (`'` is percent-encoded): between single quotes, the shell takes it whole.
            println!("Noutro computador: keep host adicionar '{texto}'");
            if encaminhar {
                println!("A chave que entrar poderá encaminhar portas (keep encaminhar, keep abrir).");
            }
            let _ = io::stdout().flush();
        }
        let aceito = espera_aceite(&pasta, vence, pela_janela)?;
        if !pela_janela {
            println!("Pareado: {}", aceito.trim());
        }
        Ok(())
    })();
    // Whatever happened, the one-use line goes: accepted (gone already), expired, cancelled or failed.
    let _ = edita_chaves(&chaves, Some(&format!("{MARCA_TEMPORARIA}{nonce}")), None);
    let _ = std::fs::remove_dir_all(&pasta);
    feito
}

static PARAR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn ouve_cancelamento() {
    extern "C" fn para(_: libc::c_int) {
        PARAR.store(true, std::sync::atomic::Ordering::SeqCst);
    }
    // SAFETY: the handler only stores into an atomic, which is async-signal-safe.
    unsafe {
        for sinal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
            libc::signal(sinal, para as *const () as libc::sighandler_t);
        }
    }
}

fn cancelado(pela_janela: bool) -> bool {
    if PARAR.load(std::sync::atomic::Ordering::SeqCst) {
        return true;
    }
    if !pela_janela {
        return false;
    }
    // The app leaves stdin open without ever writing. Closing the sheet (or losing the app) closes that pipe.
    let mut entrada = libc::pollfd { fd: libc::STDIN_FILENO, events: libc::POLLIN, revents: 0 };
    // SAFETY: entrada is the one pollfd of this call, with no wait.
    (unsafe { libc::poll(&mut entrada, 1, 0) }) > 0
}

/// Wait for acceptance, expiry, or cancellation by the window or Ctrl+C.
fn espera_aceite(pasta: &Path, vence: u64, pela_janela: bool) -> Result<String, String> {
    loop {
        if let Ok(aceito) = std::fs::read_to_string(pasta.join("aceito")) {
            return Ok(aceito);
        }
        if cancelado(pela_janela) {
            return Err("pareamento cancelado; o código não vale mais".into());
        }
        if agora() >= vence {
            return Err("o código venceu sem ser usado; rode keep host parear de novo".into());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// `keep host aceitar-aparelho <nonce> <pasta> <authorized_keys> [--encaminhar]`: the forced command of the one-use
/// key. Reads the device's public key line on standard input and swaps the one-use line for it. `keep host
/// aceitar-aparelho --pela-senha <one-use public key, hex>`: the same, run by a device that logged in with a password.
pub fn aceitar_aparelho(args: &[String]) -> i32 {
    let achado = match args {
        [_, nonce, pasta, chaves] => Ok((nonce.clone(), PathBuf::from(pasta), PathBuf::from(chaves), false)),
        [_, nonce, pasta, chaves, opcao] if opcao == "--encaminhar" => {
            Ok((nonce.clone(), PathBuf::from(pasta), PathBuf::from(chaves), true))
        }
        [_, opcao, publica] if opcao == "--pela-senha" => match std::env::var_os("HOME") {
            Some(home) => pareamento_da_chave(&base_de_parear(Path::new(&home)), publica),
            None => Err("sem HOME".to_string()),
        },
        _ => {
            eprintln!("keep: aceitar-aparelho é rodado pelo sshd, no pareamento (keep host parear)");
            return 2;
        }
    };
    let (nonce, pasta, chaves, encaminhar) = match achado {
        Ok(achado) => achado,
        Err(e) => {
            eprintln!("keep: {e}");
            return 1;
        }
    };
    match aceita(&nonce, &pasta, &chaves, encaminhar, &mut io::stdin().lock()) {
        Ok(impressao) => {
            println!("ok {impressao}");
            0
        }
        Err(e) => {
            eprintln!("keep: {e}");
            1
        }
    }
}

fn aceita(nonce: &str, pasta: &Path, chaves: &Path, encaminhar: bool, entrada: &mut impl Read) -> Result<String, String> {
    use std::os::unix::fs::MetadataExt;
    if nonce.len() != 32 || !nonce.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("pareamento inválido".into());
    }
    // The folder `parear` made, still there, the user's alone and naming this pairing: one that has ended or been
    // cancelled takes nothing.
    let m = std::fs::symlink_metadata(pasta).map_err(|_| "este pareamento terminou; rode keep host parear de novo")?;
    if !m.is_dir() || m.uid() != unsafe { libc::geteuid() } || m.mode() & 0o077 != 0 {
        return Err("a pasta do pareamento não é só sua".into());
    }
    if std::fs::read_to_string(pasta.join("nonce")).ok().as_deref() != Some(nonce) {
        return Err("este pareamento terminou; rode keep host parear de novo".into());
    }
    let mut lido = Vec::new();
    entrada
        .take(keep_proto::pareamento::LINHA_MAX as u64 + 2)
        .read_to_end(&mut lido)
        .map_err(|e| format!("não li a chave ({e})"))?;
    let linha = String::from_utf8(lido).map_err(|_| "a chave não é texto")?;
    let (blob, comentario) = le_linha_de_chave(&linha)?;
    let comentario = format!("keep-aparelho:{}", if comentario.is_empty() { "sem-nome" } else { &comentario });
    let opcoes = if encaminhar { "restrict,port-forwarding" } else { "restrict" };
    let nova = format!("{opcoes} {}", linha_de_chave(&blob, &comentario).ok_or("chave de tipo desconhecido")?);
    edita_chaves(chaves, Some(&format!("{MARCA_TEMPORARIA}{nonce}")), Some(&nova))
        .map_err(|e| format!("não consegui gravar {} ({e})", chaves.display()))?;
    let impressao = impressao_digital(&blob);
    std::fs::write(pasta.join("aceito"), format!("{comentario} ({impressao})\n"))
        .map_err(|e| format!("a chave entrou, mas não consegui avisar o keep host parear ({e})"))?;
    Ok(impressao)
}

/// The `authorized_keys` the pairing writes and the devices are read from: `KEEP_AUTHORIZED_KEYS` (the tests' sshd,
/// whose file is another), else the person's.
fn arquivo_de_chaves() -> Option<PathBuf> {
    std::env::var_os("KEEP_AUTHORIZED_KEYS")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".ssh").join("authorized_keys")))
}

/// A device paired with this computer: the name it gave, its key's fingerprint, and the end of its line in
/// `authorized_keys` (its key and that name), which no other line has.
#[derive(Debug, PartialEq)]
struct Aparelho {
    nome: String,
    impressao: String,
    fim_da_linha: String,
}

/// The devices among the lines of an `authorized_keys`: the ones the pairing wrote, known by their `keep-aparelho:`
/// comment. Any other line is the person's, and stays out.
fn aparelhos_em(texto: &str) -> Vec<Aparelho> {
    texto
        .lines()
        .filter_map(|l| {
            let l = l.trim_end();
            let em = l.find(" keep-aparelho:")?;
            let antes: Vec<&str> = l[..em].split_whitespace().collect();
            let [.., tipo, base64] = antes.as_slice() else { return None };
            let comentario = &l[em + 1..];
            let (blob, _) = le_linha_de_chave(&format!("{tipo} {base64} {comentario}")).ok()?;
            Some(Aparelho {
                nome: comentario["keep-aparelho:".len()..].to_string(),
                impressao: impressao_digital(&blob),
                fim_da_linha: format!("{base64} {comentario}"),
            })
        })
        .collect()
}

/// `keep host aparelhos`: the devices paired with this computer, by name and fingerprint.
pub fn aparelhos(json: bool) -> i32 {
    let Some(arquivo) = arquivo_de_chaves() else {
        eprintln!("keep: sem HOME");
        return 1;
    };
    let lista = aparelhos_em(&std::fs::read_to_string(&arquivo).unwrap_or_default());
    if json {
        let itens: Vec<serde_json::Value> =
            lista.iter().map(|a| serde_json::json!({ "nome": a.nome, "impressao": a.impressao })).collect();
        println!("{}", serde_json::json!({ "ok": true, "aparelhos": itens }));
    } else if lista.is_empty() {
        println!("nenhum aparelho pareado (keep host parear)");
    }
    for a in lista.iter().filter(|_| !json) {
        println!("{:<24} {}", a.nome, a.impressao);
    }
    0
}

/// `keep host revogar <impressão>`: the device with that key's fingerprint loses its line in `authorized_keys`, and
/// with it the way in; another device of the same name keeps its own.
pub fn revogar(impressao: &str, json: bool) -> i32 {
    let Some(arquivo) = arquivo_de_chaves() else {
        eprintln!("keep: sem HOME");
        return 1;
    };
    let lista = aparelhos_em(&std::fs::read_to_string(&arquivo).unwrap_or_default());
    let Some(alvo) = lista.iter().find(|a| a.impressao == impressao) else {
        eprintln!("keep: nenhum aparelho pareado com a chave {impressao}");
        return 3;
    };
    if let Err(e) = edita_chaves(&arquivo, Some(&alvo.fim_da_linha), None) {
        eprintln!("keep: não consegui gravar {} ({e})", arquivo.display());
        return 1;
    }
    if json {
        println!("{}", serde_json::json!({ "ok": true, "nome": alvo.nome }));
    } else {
        println!("{} não entra mais aqui", alvo.nome);
    }
    0
}

/// The one-use key's line: it runs `aceitar-aparelho` and nothing else (`restrict`: no terminal, no forwarding), and
/// sshd stops taking it at `vence`. `encaminhar` is passed on to `aceitar-aparelho`, for the key that comes in.
fn linha_temporaria(
    chave: &str,
    keep: &str,
    nonce: &str,
    pasta: &Path,
    chaves: &Path,
    vence: u64,
    encaminhar: bool,
) -> Result<String, String> {
    let (pasta, chaves) = (pasta.to_string_lossy(), chaves.to_string_lossy());
    for caminho in [keep, &pasta, &chaves] {
        if !caminho_simples(caminho) {
            return Err(format!("o caminho {caminho} tem aspas ou controles"));
        }
    }
    let (blob, _) = le_linha_de_chave(chave)?;
    let chave = linha_de_chave(&blob, &format!("{MARCA_TEMPORARIA}{nonce}")).ok_or("chave temporária inválida")?;
    let encaminhar = if encaminhar { " --encaminhar" } else { "" };
    Ok(format!(
        r#"restrict,command="'{keep}' host aceitar-aparelho {nonce} '{pasta}' '{chaves}'{encaminhar}",expiry-time="{}" {chave}"#,
        expiry_time(vence)
    ))
}

/// `authorized_keys` changed under a lock: the lines ending in `remover` taken out, `acrescentar` added at the end,
/// every other line kept as it was. Written beside and renamed over, so sshd never reads half a file. Made (in a
/// folder of the user's alone) when there is none; a link is not followed.
fn edita_chaves(arquivo: &Path, remover: Option<&str>, acrescentar: Option<&str>) -> io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
    let pasta = arquivo.parent().ok_or_else(|| io::Error::other("sem pasta"))?;
    if !pasta.exists() {
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(pasta)?;
    }
    let trava = std::fs::OpenOptions::new().create(true).append(true).mode(0o600).open(pasta.join(".keep-parear.trava"))?;
    // SAFETY: the descriptor is the file's own, open for the whole call.
    if unsafe { libc::flock(std::os::fd::AsRawFd::as_raw_fd(&trava), libc::LOCK_EX) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let atual = match std::fs::symlink_metadata(arquivo) {
        Ok(m) if m.file_type().is_symlink() => {
            return Err(io::Error::other("é um link; acrescente a chave à mão"));
        }
        Ok(_) => std::fs::read_to_string(arquivo)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let mut linhas: Vec<&str> = atual.lines().collect();
    if let Some(marca) = remover {
        let antes = linhas.len();
        let sufixo = format!(" {marca}");
        linhas.retain(|l| !l.trim_end().ends_with(&sufixo));
        if acrescentar.is_some() && linhas.len() == antes {
            return Err(io::Error::other("este código já foi usado ou cancelado"));
        }
    }
    if let Some(nova) = acrescentar {
        linhas.push(nova);
    }
    let mut novo = linhas.join("\n");
    if !novo.is_empty() {
        novo.push('\n');
    }
    if novo == atual {
        return Ok(());
    }
    let modo = std::fs::metadata(arquivo).map(|m| m.permissions().mode() & 0o777).unwrap_or(0o600);
    let temporario = pasta.join(format!(".{}.keep-novo", arquivo.file_name().and_then(|n| n.to_str()).unwrap_or("chaves")));
    {
        let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&temporario)?;
        f.write_all(novo.as_bytes())?;
        f.sync_all()?;
    }
    std::fs::set_permissions(&temporario, std::fs::Permissions::from_mode(modo))?;
    std::fs::rename(&temporario, arquivo)
}

/// The public key of this computer's sshd: ed25519, or else ECDSA (both fit in a QR; RSA does not).
fn chave_deste_host() -> Result<Vec<u8>, String> {
    // For tests, as `KEEP_AUTHORIZED_KEYS`: the host key of a test's sshd, for a code asked for through it (the
    // Android app's, which cannot say `--chave-do-host`).
    if let Some(arquivo) = std::env::var_os("KEEP_CHAVE_DO_HOST").filter(|v| !v.is_empty()) {
        return le_chave_publica(Path::new(&arquivo));
    }
    for nome in ["ssh_host_ed25519_key.pub", "ssh_host_ecdsa_key.pub"] {
        for pasta in ["/etc/ssh", "/etc", "/usr/local/etc/ssh"] {
            let arquivo = Path::new(pasta).join(nome);
            if arquivo.exists() {
                return le_chave_publica(&arquivo);
            }
        }
    }
    Err(if cfg!(target_os = "macos") {
        "este Mac ainda não tem chaves de host do ssh: ligue o Login Remoto em Ajustes do Sistema > Geral > \
         Compartilhamento e rode de novo"
            .into()
    } else {
        "não achei a chave de host do sshd (/etc/ssh/ssh_host_ed25519_key.pub)".into()
    })
}

fn le_chave_publica(arquivo: &Path) -> Result<Vec<u8>, String> {
    let texto = std::fs::read_to_string(arquivo).map_err(|e| format!("não li {} ({e})", arquivo.display()))?;
    le_linha_de_chave(texto.lines().next().unwrap_or("")).map(|(blob, _)| blob)
}

/// The one-use key, made by `ssh-keygen` in the pairing's folder: its seed (for the code) and its public line.
fn chave_temporaria(pasta: &Path, nonce: &str) -> Result<([u8; 32], String), String> {
    let arquivo = pasta.join("chave");
    let saida = std::process::Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-C", &format!("{MARCA_TEMPORARIA}{nonce}"), "-f"])
        .arg(&arquivo)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("não consegui rodar o ssh-keygen ({e})"))?;
    if !saida.status.success() {
        return Err(format!("o ssh-keygen falhou: {}", String::from_utf8_lossy(&saida.stderr).trim()));
    }
    let privada = std::fs::read_to_string(&arquivo).map_err(|e| format!("não li a chave temporária ({e})"))?;
    let publica = std::fs::read_to_string(pasta.join("chave.pub")).map_err(|e| format!("não li a chave temporária ({e})"))?;
    let _ = std::fs::remove_file(&arquivo);
    Ok((semente_de_openssh(&privada)?, publica.trim().to_string()))
}

/// The 32-byte seed of an unencrypted ed25519 key in OpenSSH's format (`openssh-key-v1`), checked against the public
/// key the file carries beside it.
pub(crate) fn semente_de_openssh(texto: &str) -> Result<[u8; 32], String> {
    use base64::Engine;
    /// The fields of the format, read in order: big-endian words and length-prefixed strings.
    struct Leitor<'a>(&'a [u8]);
    impl<'a> Leitor<'a> {
        fn u32(&mut self) -> Result<u32, String> {
            let (cabeca, resto) = self.0.split_at_checked(4).ok_or("chave temporária curta")?;
            self.0 = resto;
            Ok(u32::from_be_bytes(cabeca.try_into().unwrap()))
        }
        fn string(&mut self) -> Result<&'a [u8], String> {
            let n = self.u32()? as usize;
            let (s, resto) = self.0.split_at_checked(n).ok_or("chave temporária curta")?;
            self.0 = resto;
            Ok(s)
        }
    }
    let corpo: String = texto.lines().filter(|l| !l.starts_with("-----")).collect();
    let bytes = base64::engine::general_purpose::STANDARD.decode(corpo.trim()).map_err(|_| "chave temporária ilegível")?;
    let resto = bytes.strip_prefix(b"openssh-key-v1\0".as_slice()).ok_or("chave temporária num formato inesperado")?;
    let mut r = Leitor(resto);
    let (cifra, kdf, _opcoes) = (r.string()?, r.string()?, r.string()?);
    if cifra != b"none" || kdf != b"none" {
        return Err("a chave temporária veio cifrada".into());
    }
    if r.u32()? != 1 {
        return Err("o arquivo da chave temporária traz mais de uma chave".into());
    }
    let _publica_de_fora = r.string()?;
    // The private section: two check words, then the key's type, public half, private half (seed and public) and
    // comment.
    let mut p = Leitor(r.string()?);
    if p.u32()? != p.u32()? {
        return Err("a chave temporária veio cifrada".into());
    }
    let (tipo, publica, privada) = (p.string()?, p.string()?, p.string()?);
    if tipo != b"ssh-ed25519" || publica.len() != 32 || privada.len() != 64 || privada[32..] != publica[..] {
        return Err("a chave temporária não é uma ed25519 inteira".into());
    }
    Ok(privada[..32].try_into().unwrap())
}

/// Where the pairings open here keep their folders: `~/.config/keep/parear`.
fn base_de_parear(home: &Path) -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME").filter(|d| !d.is_empty()).map(PathBuf::from).unwrap_or_else(|| home.join(".config"));
    base.join("keep").join("parear")
}

/// The pairing open here whose one-use key is `publica` (its 32 bytes, in hex): its nonce, folder and
/// `authorized_keys`, and whether the key that comes in may forward ports. `aceita` checks the folder and the nonce.
fn pareamento_da_chave(base: &Path, publica: &str) -> Result<(String, PathBuf, PathBuf, bool), String> {
    let procurada: Vec<u8> = (0..publica.len())
        .step_by(2)
        .map(|i| publica.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok()))
        .collect::<Option<_>>()
        .filter(|b: &Vec<u8>| b.len() == 32)
        .ok_or("chave temporária inválida")?;
    let entradas = std::fs::read_dir(base).map_err(|_| "nenhum pareamento aberto aqui; rode keep host parear")?;
    for pasta in entradas.flatten().map(|e| e.path()) {
        let Ok(linha) = std::fs::read_to_string(pasta.join("chave.pub")) else { continue };
        if le_linha_de_chave(&linha).ok().and_then(|(blob, _)| publica_ed25519(&blob)).as_ref().map(|p| p.as_slice()) != Some(&procurada[..]) {
            continue;
        }
        let nonce = std::fs::read_to_string(pasta.join("nonce")).map_err(|_| "este pareamento terminou; rode keep host parear de novo")?;
        let chaves = std::fs::read_to_string(pasta.join("chaves"))
            .map_err(|_| "este pareamento é de um keep anterior; rode keep host parear de novo")?;
        let encaminhar = pasta.join("encaminhar").exists();
        return Ok((nonce, pasta, PathBuf::from(chaves), encaminhar));
    }
    Err("nenhum pareamento aberto com esta chave; rode keep host parear de novo".into())
}

/// The pairing's folder: `~/.config/keep/parear/<nonce>`, the user's alone.
fn pasta_de_parear(home: &Path, nonce: &str) -> Result<PathBuf, String> {
    use std::os::unix::fs::DirBuilderExt;
    let pasta = base_de_parear(home).join(nonce);
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&pasta)
        .map_err(|e| format!("não consegui criar {} ({e})", pasta.display()))?;
    Ok(pasta)
}

fn nonce() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|e| format!("sem números aleatórios ({e})"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// What this computer calls itself, short.
pub(crate) fn nome_do_computador() -> String {
    let saida = std::process::Command::new("hostname").arg("-s").output().ok();
    let nome = saida.map(|s| String::from_utf8_lossy(&s.stdout).trim().to_string()).unwrap_or_default();
    keep_proto::pareamento::limpa_comentario(&nome)
}

pub(crate) fn agora() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// A unix time as `authorized_keys` reads `expiry-time`: `YYYYMMDDHHMMSSZ`, in UTC.
fn expiry_time(segundos: u64) -> String {
    let (dias, resto) = ((segundos / 86_400) as i64, segundos % 86_400);
    // Days since 1970-01-01 to the civil date (Howard Hinnant's algorithm).
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let dia = doy - (153 * mp + 2) / 5 + 1;
    let mes = if mp < 10 { mp + 3 } else { mp - 9 };
    let ano = yoe + era * 400 + i64::from(mes <= 2);
    format!("{ano:04}{mes:02}{dia:02}{:02}{:02}{:02}Z", resto / 3600, resto % 3600 / 60, resto % 60)
}

/// The QR of `texto` for a terminal: dark modules on a light ground whatever the terminal's colours, two rows to a
/// line (half blocks), with the quiet zone around it that readers need.
fn qr(texto: &str) -> Result<String, String> {
    use qrcode::{Color, EcLevel, QrCode};
    let codigo = QrCode::with_error_correction_level(texto, EcLevel::L).map_err(|e| format!("não coube num QR ({e})"))?;
    let largura = codigo.width();
    let cores = codigo.to_colors();
    let borda = 4;
    let escuro = |x: isize, y: isize| {
        x >= 0 && y >= 0 && (x as usize) < largura && (y as usize) < largura && cores[y as usize * largura + x as usize] == Color::Dark
    };
    let mut out = String::new();
    let lado = largura as isize + 2 * borda;
    let mut y = -borda;
    while y < lado - borda {
        // Black ink on a white ground, said every line: a terminal with a dark theme gets the same picture.
        out.push_str("\x1b[30;107m");
        for x in -borda..lado - borda {
            out.push(match (escuro(x, y), escuro(x, y + 1)) {
                (false, false) => ' ',
                (true, false) => '▀',
                (false, true) => '▄',
                (true, true) => '█',
            });
        }
        out.push_str("\x1b[0m\n");
        y += 2;
    }
    out.pop();
    Ok(out)
}

#[cfg(test)]
mod tests {

    #[test]
    fn pela_senha_o_pareamento_e_achado_pela_chave_temporaria() {
        let base = std::env::temp_dir().join(format!("keep-pela-senha-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let ed25519 = |b: u8| [b"\0\0\0\x0bssh-ed25519\0\0\0\x20".as_slice(), &[b; 32]].concat();
        let hex = |b: u8| format!("{b:02x}").repeat(32);
        // Two pairings open, the second one's key forwarding ports.
        for (nonce, b, encaminhar) in [("0123456789abcdef0123456789abcdef", 7u8, false), ("fedcba9876543210fedcba9876543210", 8, true)] {
            let pasta = base.join(nonce);
            std::fs::create_dir_all(&pasta).unwrap();
            std::fs::write(pasta.join("chave.pub"), linha_de_chave(&ed25519(b), &format!("{MARCA_TEMPORARIA}{nonce}")).unwrap()).unwrap();
            std::fs::write(pasta.join("nonce"), nonce).unwrap();
            std::fs::write(pasta.join("chaves"), format!("/h/.ssh/ak-{b}")).unwrap();
            if encaminhar {
                std::fs::write(pasta.join("encaminhar"), "").unwrap();
            }
        }
        let (nonce, pasta, chaves, encaminhar) = pareamento_da_chave(&base, &hex(7)).unwrap();
        assert_eq!((nonce.as_str(), chaves, encaminhar), ("0123456789abcdef0123456789abcdef", PathBuf::from("/h/.ssh/ak-7"), false));
        assert_eq!(pasta, base.join("0123456789abcdef0123456789abcdef"));
        assert!(pareamento_da_chave(&base, &hex(8)).unwrap().3);
        // A key no pairing has, half a key, and one that is not hex take nothing.
        for outra in [hex(9), hex(7)[..32].to_string(), "zz".repeat(32)] {
            assert!(pareamento_da_chave(&base, &outra).is_err(), "{outra}");
        }
        // Without the file of where the keys go (a pairing of an older keep), nothing either.
        std::fs::remove_file(base.join("0123456789abcdef0123456789abcdef").join("chaves")).unwrap();
        assert!(pareamento_da_chave(&base, &hex(7)).unwrap_err().contains("anterior"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn os_aparelhos_sao_as_linhas_do_pareamento_e_revogar_tira_so_a_chave_dada() {
        let pasta = std::env::temp_dir().join(format!("keep-aparelhos-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(&pasta).unwrap();
        let arquivo = pasta.join("authorized_keys");
        // Two devices of the same name, one with forwarding, and a key of the person's.
        let um = linha_de_chave(&[0, 0, 0, 11, b's', b's', b'h', b'-', b'e', b'd', b'2', b'5', b'5', b'1', b'9', 0, 0, 0, 32, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1], "keep-aparelho:Pixel").unwrap();
        let dois = linha_de_chave(&[0, 0, 0, 11, b's', b's', b'h', b'-', b'e', b'd', b'2', b'5', b'5', b'1', b'9', 0, 0, 0, 32, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2], "keep-aparelho:Pixel").unwrap();
        let texto = format!("ssh-ed25519 AAAAC3Nza minha\nrestrict {um}\nrestrict,port-forwarding {dois}\n");
        std::fs::write(&arquivo, &texto).unwrap();
        let lidos = aparelhos_em(&texto);
        assert_eq!(lidos.iter().map(|a| a.nome.as_str()).collect::<Vec<_>>(), ["Pixel", "Pixel"]);
        assert_ne!(lidos[0].impressao, lidos[1].impressao);
        assert!(lidos.iter().all(|a| a.impressao.starts_with("SHA256:")));
        edita_chaves(&arquivo, Some(&lidos[0].fim_da_linha), None).unwrap();
        let depois = std::fs::read_to_string(&arquivo).unwrap();
        assert_eq!(depois, format!("ssh-ed25519 AAAAC3Nza minha\nrestrict,port-forwarding {dois}\n"));
        let _ = std::fs::remove_dir_all(&pasta);
    }

    use super::*;

    #[test]
    fn os_enderecos_vem_na_ordem_de_tentar() {
        let ips = ["127.0.0.1", "8.8.4.4", "192.168.0.10", "169.254.1.2", "100.64.0.7", "10.0.0.2", "192.168.0.10"];
        let lista = ordena_enderecos(ips.iter().map(|s| s.parse().unwrap()).collect());
        assert_eq!(lista, ["100.64.0.7", "192.168.0.10", "10.0.0.2", "8.8.4.4"]);
    }

    #[test]
    fn o_prazo_vai_no_formato_do_sshd() {
        assert_eq!(expiry_time(0), "19700101000000Z");
        assert_eq!(expiry_time(951_782_400), "20000229000000Z", "29 de fevereiro de 2000");
        assert_eq!(expiry_time(1_796_500_000), "20261205194640Z");
        assert_eq!(expiry_time(4_102_444_799), "20991231235959Z");
    }

    #[test]
    fn a_linha_temporaria_so_roda_o_aceite() {
        let chave = format!("ssh-ed25519 {} qualquer", {
            use base64::Engine;
            let mut b = Vec::new();
            b.extend_from_slice(&11u32.to_be_bytes());
            b.extend_from_slice(b"ssh-ed25519");
            b.extend_from_slice(&32u32.to_be_bytes());
            b.extend_from_slice(&[5u8; 32]);
            base64::engine::general_purpose::STANDARD.encode(b)
        });
        let nonce = "0123456789abcdef0123456789abcdef";
        let linha =
            linha_temporaria(&chave, "/opt/keep/keep", nonce, Path::new("/h/.config/keep/parear/x"), Path::new("/h/.ssh/ak"), 0, false)
                .unwrap();
        assert!(linha.starts_with(r#"restrict,command="'/opt/keep/keep' host aceitar-aparelho 0123456789abcdef0123456789abcdef '/h/.config/keep/parear/x' '/h/.ssh/ak'",expiry-time="19700101000000Z" ssh-ed25519 "#), "{linha}");
        assert!(linha.ends_with(" keep-parear-0123456789abcdef0123456789abcdef"), "{linha}");
        assert!(linha_temporaria(&chave, "/a'b/keep", nonce, Path::new("/p"), Path::new("/c"), 0, false).is_err());
        assert!(linha_temporaria(&chave, "/keep", nonce, Path::new("/p\"x"), Path::new("/c"), 0, false).is_err());
        // For a computer: the key that comes in may forward ports, and only it — the one-use line stays `restrict`.
        let linha = linha_temporaria(&chave, "/k", nonce, Path::new("/p"), Path::new("/c"), 0, true).unwrap();
        assert!(linha.starts_with(r#"restrict,command="'/k' host aceitar-aparelho 0123456789abcdef0123456789abcdef '/p' '/c' --encaminhar","#), "{linha}");
    }

    #[test]
    fn o_qr_tem_o_tamanho_do_codigo_e_a_borda() {
        let qr = qr("keep-parear:1?u=ana&a=10.0.0.2&hk=x").unwrap();
        let linhas: Vec<&str> = qr.lines().collect();
        let largura = linhas[0].trim_start_matches("\x1b[30;107m").trim_end_matches("\x1b[0m").chars().count();
        assert!(largura >= 21 + 4, "{largura}");
        assert_eq!(linhas.len(), largura.div_ceil(2));
    }

    #[test]
    fn a_semente_sai_da_chave_do_ssh_keygen() {
        let pasta = std::env::temp_dir().join(format!("keep-parear-teste-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let (semente, publica) = chave_temporaria(&pasta, "abc").unwrap();
        assert_ne!(semente, [0u8; 32]);
        assert!(publica.starts_with("ssh-ed25519 ") && publica.ends_with(" keep-parear-abc"), "{publica}");
        assert!(!pasta.join("chave").exists(), "a privada não fica no disco");
        let _ = std::fs::remove_dir_all(&pasta);
        assert!(semente_de_openssh("-----BEGIN OPENSSH PRIVATE KEY-----\nAAAA\n-----END OPENSSH PRIVATE KEY-----").is_err());
    }

    #[test]
    fn as_chaves_sao_editadas_sem_perder_linha() {
        use std::os::unix::fs::PermissionsExt;
        let pasta = std::env::temp_dir().join(format!("keep-chaves-teste-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        let arquivo = pasta.join(".ssh").join("authorized_keys");
        edita_chaves(&arquivo, None, Some("ssh-ed25519 AAAA temporaria keep-parear-1")).unwrap();
        assert_eq!(std::fs::metadata(&arquivo).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::metadata(arquivo.parent().unwrap()).unwrap().permissions().mode() & 0o777, 0o700);
        // A file of the person's, without the last newline, with lines that look alike.
        std::fs::write(&arquivo, "ssh-rsa BBBB minha\n# keep-parear-1 comentario\nssh-ed25519 AAAA temporaria keep-parear-1").unwrap();
        edita_chaves(&arquivo, Some("keep-parear-1"), Some("restrict ecdsa-sha2-nistp256 CCCC keep-aparelho:pixel")).unwrap();
        assert_eq!(
            std::fs::read_to_string(&arquivo).unwrap(),
            "ssh-rsa BBBB minha\n# keep-parear-1 comentario\nrestrict ecdsa-sha2-nistp256 CCCC keep-aparelho:pixel\n"
        );
        // A link is not followed.
        let outro = pasta.join("outro");
        std::fs::write(&outro, "x\n").unwrap();
        let link = pasta.join("link");
        std::os::unix::fs::symlink(&outro, &link).unwrap();
        assert!(edita_chaves(&link, None, Some("y")).is_err());
        assert_eq!(std::fs::read_to_string(&outro).unwrap(), "x\n");
        let _ = std::fs::remove_dir_all(&pasta);
    }

    /// What the one-use key's forced command does: the device's key in, restricted, in place of the one-use key,
    /// once, for this pairing only. `keep host parear` takes the one-use key out too when it ends; this is the
    /// aceite's own part.
    #[test]
    fn o_aceite_troca_a_chave_de_uso_unico_pela_do_aparelho() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("keep-aceite-teste-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let pasta = dir.join("parear");
        std::fs::create_dir_all(&pasta).unwrap();
        std::fs::set_permissions(&pasta, std::fs::Permissions::from_mode(0o700)).unwrap();
        let nonce = "0123456789abcdef0123456789abcdef";
        std::fs::write(pasta.join("nonce"), nonce).unwrap();
        let chaves = dir.join("authorized_keys");
        let temporaria = format!("restrict,command=\"x\" ssh-ed25519 AAAA {MARCA_TEMPORARIA}{nonce}");
        std::fs::write(&chaves, format!("ssh-rsa BBBB minha\n{temporaria}\n")).unwrap();
        // A P-256 key as the device sends it: its type, its curve, its point.
        let mut blob = Vec::new();
        for parte in [&b"ecdsa-sha2-nistp256"[..], b"nistp256", &[4u8; 65]] {
            blob.extend_from_slice(&(parte.len() as u32).to_be_bytes());
            blob.extend_from_slice(parte);
        }
        let enviada = format!("{}\n", linha_de_chave(&blob, "Pixel 9 de Ana").unwrap());

        // Another pairing's nonce, and a line with options or two lines: refused, nothing written.
        assert!(aceita("ffffffffffffffffffffffffffffffff", &pasta, &chaves, false, &mut enviada.as_bytes()).is_err());
        assert!(aceita(nonce, &pasta, &chaves, false, &mut format!("command=\"sh\" {enviada}").as_bytes()).is_err());
        assert!(aceita(nonce, &pasta, &chaves, false, &mut format!("{enviada}{enviada}").as_bytes()).is_err());
        assert_eq!(std::fs::read_to_string(&chaves).unwrap(), format!("ssh-rsa BBBB minha\n{temporaria}\n"));

        assert_eq!(aceita(nonce, &pasta, &chaves, false, &mut enviada.as_bytes()).unwrap(), impressao_digital(&blob));
        let aparelho = linha_de_chave(&blob, "keep-aparelho:Pixel-9-de-Ana").unwrap();
        assert_eq!(std::fs::read_to_string(&chaves).unwrap(), format!("ssh-rsa BBBB minha\nrestrict {aparelho}\n"));
        assert!(std::fs::read_to_string(pasta.join("aceito")).unwrap().starts_with("keep-aparelho:Pixel-9-de-Ana ("));

        // A second acceptance cannot put in a key after the one-use line has gone.
        assert!(aceita(nonce, &pasta, &chaves, false, &mut enviada.as_bytes()).is_err());
        assert_eq!(std::fs::read_to_string(&chaves).unwrap(), format!("ssh-rsa BBBB minha\nrestrict {aparelho}\n"));

        // A computer paired with --encaminhar: its key may forward ports too, and nothing more.
        let outro = "fedcba9876543210fedcba9876543210";
        std::fs::write(pasta.join("nonce"), outro).unwrap();
        let temporaria = format!("restrict,command=\"x\" ssh-ed25519 AAAA {MARCA_TEMPORARIA}{outro}");
        std::fs::write(&chaves, format!("{temporaria}\n")).unwrap();
        let computador = format!("{}\n", linha_de_chave(&blob, "estudio").unwrap());
        aceita(outro, &pasta, &chaves, true, &mut computador.as_bytes()).unwrap();
        let linha = linha_de_chave(&blob, "keep-aparelho:estudio").unwrap();
        assert_eq!(std::fs::read_to_string(&chaves).unwrap(), format!("restrict,port-forwarding {linha}\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
