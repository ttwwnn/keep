//! `keep host adicionar` (docs/remoto.md, docs/tailscale.md): this computer paired with another by the code that
//! `keep host parear` shows there, through the sshd already there — no port and no secret of Keep's own.
//!
//! The code says where the other computer is, its host key and a one-use key that may run only
//! `keep host aceitar-aparelho` there, once, within ten minutes. This logs in there with that key, trusting no host
//! key but the code's, and hands over Keep's own key of this computer (`~/.config/keep/ssh/id_ed25519`, made the
//! first time; never the person's own), which takes the one-use key's place there. The host is then named in
//! `hosts.json`, and every connection to it signs in with that key and trusts only that host key
//! (`remoto::opcoes_ssh`). Nothing in `~/.ssh` is touched, here or in the person's config.

use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use keep_proto::pareamento::{CODIGO_MAX, Codigo, le_codigo, le_linha_de_chave, linha_de_chave};

use crate::remoto::{self, Pareamento};

const USO: &str = "uso: keep host adicionar '<código>'|- [--nome N] [--sim]\n     \
                   (o código que keep host parear mostra no outro computador; ver docs/remoto.md)";

/// `keep host adicionar '<código>'|- [--nome N] [--sim]`. Exit codes: 0 paired, and the Keep there answers; 1 not
/// paired (the code expired or was used, the other computer said no, nothing was confirmed); 2 a bad argument or
/// code; 5 no address of the code answered, or paired and the Keep there does not answer (`keep host testar`).
pub fn adicionar(args: &[String]) -> i32 {
    let mut texto: Option<String> = None;
    let mut nome: Option<String> = None;
    let mut sim = false;
    let mut resto = args.iter().skip(1);
    while let Some(a) = resto.next() {
        match a.as_str() {
            "--sim" => sim = true,
            "--nome" => match resto.next() {
                Some(v) => nome = Some(v.clone()),
                None => return erro_de_uso("--nome sem valor"),
            },
            "-" if texto.is_none() => {
                let mut lido = String::new();
                if io::stdin().lock().take(CODIGO_MAX as u64 + 1).read_to_string(&mut lido).is_err() {
                    return erro_de_uso("a entrada não é texto");
                }
                texto = Some(lido);
            }
            v if texto.is_none() && !v.starts_with('-') => texto = Some(v.to_string()),
            outro => return erro_de_uso(&format!("opção desconhecida ou a mais: {outro}")),
        }
    }
    let Some(texto) = texto else { return erro_de_uso("falta o código") };
    match faz_adicionar(&texto, nome, sim) {
        Ok(codigo) => codigo,
        Err((codigo, e)) => {
            eprintln!("keep: {e}");
            codigo
        }
    }
}

fn erro_de_uso(motivo: &str) -> i32 {
    eprintln!("keep: {motivo}\n{USO}");
    2
}

type Falha = (i32, String);

fn faz_adicionar(texto: &str, nome: Option<String>, sim: bool) -> Result<i32, Falha> {
    let c = le_codigo(texto).map_err(|e| (2, e))?;
    let (Some(semente), Some(publica)) = (c.semente, c.publica_temporaria) else {
        return Err((2, "o código não traz a chave de uso único: rode keep host parear de novo lá, num Keep 0.3.146 ou mais novo".into()));
    };
    if c.vence != 0 && c.vence <= crate::parear::agora() {
        return Err((1, "o código venceu: rode keep host parear de novo lá".into()));
    }
    let nome = nome.unwrap_or_else(|| c.nome.clone());
    if !remoto::destino_valido(&nome) {
        return Err((2, format!("“{nome}” não serve de nome de host (letras, dígitos e ._@%+-): diga um com --nome")));
    }
    // Only the addresses ssh reads as a destination: one with colons (IPv6) is not one here.
    let enderecos: Vec<&str> =
        c.enderecos.iter().map(String::as_str).filter(|e| remoto::destino_valido(&format!("{}@{e}", c.usuario))).collect();
    if enderecos.is_empty() {
        return Err((2, "nenhum endereço do código serve ao ssh".into()));
    }
    println!("Computador “{}”: {} em {} (porta {})", c.nome, c.usuario, enderecos.join(", "), c.porta);
    println!("Impressão digital: {}", c.impressao_digital());
    if !sim {
        confirma()?;
    }

    let pasta = remoto::pasta_ssh().ok_or((1, "sem HOME, não há onde guardar a chave do Keep".to_string()))?;
    let minha = chave_do_keep(&pasta).map_err(|e| (1, e))?;
    let apelido = remoto::apelido(&nome);
    let linha_do_host = linha_de_chave(&c.chave_do_host, "").ok_or((2, "a chave do computador não é de um tipo conhecido".to_string()))?;
    let temporaria = pasta_temporaria(&pasta).map_err(|e| (1, e))?;
    let feito = (|| {
        let chave = temporaria.join("chave");
        escreve_privado(&chave, &chave_openssh(&semente, &publica, "keep-parear")).map_err(|e| (1, e))?;
        let conhecidos = temporaria.join("known_hosts");
        escreve_privado(&conhecidos, &format!("{apelido} {linha_do_host}\n")).map_err(|e| (1, e))?;
        entra(&c, &enderecos, &chave, &conhecidos, &apelido, &minha)
    })();
    let _ = std::fs::remove_dir_all(&temporaria);
    let endereco = feito?;

    let conhecidos = pasta.join("known_hosts");
    remoto::lembra_chave_do_host(&conhecidos, &apelido, Some(&linha_do_host))
        .map_err(|e| (1, format!("a chave do Keep entrou lá, mas não consegui gravar {} ({e})", conhecidos.display())))?;
    let destino = format!("{}@{endereco}", c.usuario);
    remoto::guarda_pareado(&nome, &destino, Pareamento { porta: c.porta, keep: c.keep.clone() })
        .map_err(|e| (1, format!("a chave do Keep entrou lá, mas não consegui gravar o host ({e})")))?;
    let porta = if c.porta == 22 { String::new() } else { format!(", porta {}", c.porta) };
    println!("Pareado: {nome} → {destino}{porta}. A chave do Keep deste computador entrou lá.");
    let _ = io::stdout().flush();
    // The first connection as every other will be: with Keep's key and the code's host key.
    Ok(remoto::testar(&nome, false))
}

/// The person says the fingerprint is the one the other computer shows. Asked on the terminal, whatever standard
/// input is (the code may have come on it).
fn confirma() -> Result<(), Falha> {
    let sem_terminal = || {
        (2, "confira a impressão digital com a que o keep host parear mostra lá e rode num terminal, ou com --sim".to_string())
    };
    let mut tty = std::fs::OpenOptions::new().read(true).write(true).open("/dev/tty").map_err(|_| sem_terminal())?;
    let _ = write!(tty, "É a mesma que o keep host parear mostra lá? [s/N] ");
    let _ = tty.flush();
    let mut resposta = String::new();
    io::BufReader::new(&tty).read_line(&mut resposta).map_err(|_| sem_terminal())?;
    match resposta.trim().to_lowercase().as_str() {
        "s" | "sim" | "y" | "yes" => Ok(()),
        _ => Err((1, "nada foi feito".into())),
    }
}

/// The one-use key's login, address by address in the code's order, with this computer's key line on standard
/// input for `aceitar-aparelho` there. The address it went through.
fn entra(c: &Codigo, enderecos: &[&str], chave: &Path, conhecidos: &Path, apelido: &str, minha: &str) -> Result<String, Falha> {
    let mut falhas = Vec::new();
    for endereco in enderecos {
        let mut ssh = Command::new(std::env::var_os("KEEP_SSH").unwrap_or_else(|| "ssh".into()));
        // Nothing of the person's config, agent or keys: the one-use key alone, and no host key but the code's.
        ssh.args(["-F", "/dev/null", "-T", "-a", "-x", "-e", "none", "-o", "BatchMode=yes", "-o", "ConnectTimeout=10"]);
        ssh.args(["-o", "IdentityAgent=none", "-o", "ControlMaster=no", "-o", "ControlPath=none"]);
        ssh.args(["-o", "PasswordAuthentication=no", "-o", "KbdInteractiveAuthentication=no"]);
        ssh.args(remoto::opcoes_ssh(c.porta, chave, conhecidos, apelido));
        ssh.arg("--").arg(format!("{}@{endereco}", c.usuario));
        ssh.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut filho = ssh.spawn().map_err(|e| (1, format!("não consegui rodar o ssh ({e})")))?;
        if let Some(mut entrada) = filho.stdin.take() {
            // Refused before reading it, the other side closes: the answer below says why.
            let _ = entrada.write_all(format!("{minha}\n").as_bytes());
        }
        let saida = filho.wait_with_output().map_err(|e| (1, format!("o ssh falhou ({e})")))?;
        let (dito, erros) = (String::from_utf8_lossy(&saida.stdout), String::from_utf8_lossy(&saida.stderr));
        if saida.status.success() && dito.lines().any(|l| l.starts_with("ok ")) {
            return Ok(endereco.to_string());
        }
        let ultima = erros.lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or("").to_string();
        if erros.contains("Host key verification failed") || erros.contains("REMOTE HOST IDENTIFICATION HAS CHANGED") {
            // Another computer at this address (a network elsewhere has it too): the next address may be the one.
            falhas.push(format!("{endereco}: quem respondeu não tem a chave do código"));
            continue;
        }
        if erros.contains("Permission denied") {
            return Err((
                1,
                format!(
                    "{endereco} não aceitou a chave de uso único: o código venceu, já foi usado ou o keep host parear \
                     foi encerrado lá; rode-o de novo"
                ),
            ));
        }
        if saida.status.code() != Some(255) {
            // The other side's `aceitar-aparelho` said no, and why.
            return Err((1, format!("o outro computador recusou: {}", ultima.trim_start_matches("keep: "))));
        }
        falhas.push(format!("{endereco}: {ultima}"));
    }
    Err((remoto::SEM_CONEXAO, format!("nenhum endereço do código respondeu:\n  {}", falhas.join("\n  "))))
}

/// This computer's key for Keep (`id_ed25519` in `pasta`), made the first time, as the line handed over: its type,
/// its key and this computer's name.
fn chave_do_keep(pasta: &Path) -> Result<String, String> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(pasta)
        .map_err(|e| format!("não consegui criar {} ({e})", pasta.display()))?;
    let arquivo = pasta.join("id_ed25519");
    if !arquivo.exists() {
        let saida = Command::new("ssh-keygen")
            .args(["-q", "-t", "ed25519", "-N", "", "-C", "keep", "-f"])
            .arg(&arquivo)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("não consegui rodar o ssh-keygen ({e})"))?;
        if !saida.status.success() {
            return Err(format!("o ssh-keygen falhou: {}", String::from_utf8_lossy(&saida.stderr).trim()));
        }
    }
    let publica = pasta.join("id_ed25519.pub");
    let texto = std::fs::read_to_string(&publica).map_err(|e| format!("não li {} ({e})", publica.display()))?;
    let (blob, _) = le_linha_de_chave(texto.trim())?;
    linha_de_chave(&blob, &crate::parear::nome_do_computador()).ok_or_else(|| "a chave do Keep é de um tipo desconhecido".into())
}

/// A folder of this pairing's own, the user's alone, for the one-use key and its `known_hosts`.
fn pasta_temporaria(pasta: &Path) -> Result<PathBuf, String> {
    use std::os::unix::fs::DirBuilderExt;
    let temporaria = pasta.join(format!("adicionar-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temporaria);
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&temporaria)
        .map_err(|e| format!("não consegui criar {} ({e})", temporaria.display()))?;
    Ok(temporaria)
}

fn escreve_privado(arquivo: &Path, texto: &str) -> Result<(), String> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(arquivo)
        .and_then(|mut f| f.write_all(texto.as_bytes()))
        .map_err(|e| format!("não consegui gravar {} ({e})", arquivo.display()))
}

/// The one-use key as ssh reads a private key file (`openssh-key-v1`, unencrypted): its seed and its public half,
/// the two the code carries.
fn chave_openssh(semente: &[u8; 32], publica: &[u8; 32], comentario: &str) -> String {
    use base64::Engine;
    fn string(b: &mut Vec<u8>, s: &[u8]) {
        b.extend_from_slice(&(s.len() as u32).to_be_bytes());
        b.extend_from_slice(s);
    }
    let mut blob = Vec::new();
    string(&mut blob, b"ssh-ed25519");
    string(&mut blob, publica);
    // The private section: two equal check words, the key's type, its public half, the private half (seed, then the
    // public half again), the comment, padded to the block of the cipher "none" (8) with 1, 2, 3…
    let mut privada = Vec::new();
    privada.extend_from_slice(&[0x4b, 0x65, 0x65, 0x70, 0x4b, 0x65, 0x65, 0x70]);
    string(&mut privada, b"ssh-ed25519");
    string(&mut privada, publica);
    string(&mut privada, &[&semente[..], &publica[..]].concat());
    string(&mut privada, comentario.as_bytes());
    let mut n = 1u8;
    while privada.len() % 8 != 0 {
        privada.push(n);
        n += 1;
    }
    let mut corpo = b"openssh-key-v1\0".to_vec();
    string(&mut corpo, b"none");
    string(&mut corpo, b"none");
    string(&mut corpo, b"");
    corpo.extend_from_slice(&1u32.to_be_bytes());
    string(&mut corpo, &blob);
    string(&mut corpo, &privada);
    let base = base64::engine::general_purpose::STANDARD.encode(corpo);
    let mut texto = String::from("-----BEGIN OPENSSH PRIVATE KEY-----\n");
    for pedaco in base.as_bytes().chunks(70) {
        texto.push_str(std::str::from_utf8(pedaco).unwrap_or_default());
        texto.push('\n');
    }
    texto.push_str("-----END OPENSSH PRIVATE KEY-----\n");
    texto
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The key made from the code's two halves is the one ssh-keygen made: the same seed read back, the same public
    /// key derived by ssh-keygen itself.
    #[test]
    fn a_chave_de_uso_unico_volta_ao_formato_do_ssh() {
        let pasta = std::env::temp_dir().join(format!("keep-adicionar-teste-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(&pasta).unwrap();
        let original = pasta.join("original");
        let feito = Command::new("ssh-keygen")
            .args(["-q", "-t", "ed25519", "-N", "", "-C", "x", "-f"])
            .arg(&original)
            .stdin(Stdio::null())
            .status()
            .unwrap();
        assert!(feito.success());
        let semente = crate::parear::semente_de_openssh(&std::fs::read_to_string(&original).unwrap()).unwrap();
        let linha = std::fs::read_to_string(pasta.join("original.pub")).unwrap();
        let (blob, _) = le_linha_de_chave(linha.trim()).unwrap();
        let publica = keep_proto::pareamento::publica_ed25519(&blob).unwrap();

        let refeita = pasta.join("refeita");
        escreve_privado(&refeita, &chave_openssh(&semente, &publica, "keep-parear")).unwrap();
        assert_eq!(crate::parear::semente_de_openssh(&std::fs::read_to_string(&refeita).unwrap()).unwrap(), semente);
        let derivada = Command::new("ssh-keygen").arg("-y").arg("-f").arg(&refeita).stdin(Stdio::null()).output().unwrap();
        assert!(derivada.status.success(), "{}", String::from_utf8_lossy(&derivada.stderr));
        let derivada = String::from_utf8(derivada.stdout).unwrap();
        let tipo_e_chave = |l: &str| l.split_whitespace().take(2).collect::<Vec<_>>().join(" ");
        assert_eq!(tipo_e_chave(&derivada), tipo_e_chave(&linha));
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn um_codigo_que_nao_serve_nada_faz() {
        let base = Codigo {
            nome: "estudio".into(),
            usuario: "ana".into(),
            enderecos: vec!["127.0.0.1".into()],
            chave_do_host: {
                let mut b = Vec::new();
                for parte in [&b"ssh-ed25519"[..], &[7u8; 32]] {
                    b.extend_from_slice(&(parte.len() as u32).to_be_bytes());
                    b.extend_from_slice(parte);
                }
                b
            },
            semente: Some([1; 32]),
            publica_temporaria: Some([2; 32]),
            ..Codigo::default()
        };
        let escreve = keep_proto::pareamento::escreve_codigo;
        let falha = |c: &Codigo, nome: Option<&str>| faz_adicionar(&escreve(c), nome.map(str::to_string), true).unwrap_err();
        // Expired, without the one-use key, from a Keep older than `tk`, or with no name ssh reads as one.
        assert_eq!(falha(&Codigo { vence: 1, ..base.clone() }, None).0, 1);
        assert_eq!(falha(&Codigo { semente: None, ..base.clone() }, None).0, 2);
        assert_eq!(falha(&Codigo { publica_temporaria: None, ..base.clone() }, None).0, 2);
        assert_eq!(falha(&Codigo { nome: "estúdio".into(), ..base.clone() }, None).0, 2);
        assert_eq!(falha(&base, Some("-oProxyCommand=x")).0, 2);
        assert_eq!(falha(&Codigo { enderecos: vec!["fe80::1".into()], ..base.clone() }, None).0, 2);
        assert_eq!(faz_adicionar("keep-parear:1?u=ana", None, true).unwrap_err().0, 2);
    }
}
