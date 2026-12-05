//! The code that pairs a device with a computer (`keep host parear`, docs/android.md): what the QR on the terminal
//! says, read the same way by the Android app and by the `keep` of another computer.
//!
//! `keep-parear:1?n=<nome>&u=<usuário>&p=<porta>&a=<endereço>,<endereço>&hk=<chave do host>&k=<keep>&t=<semente>&tk=<pública>&e=<vence>`
//!
//! Values are percent-encoded (anything but a letter, a digit or one of `-._~/:@` becomes `%XX`); the binary ones,
//! the host's key and the one-use key's halves, are base64url without padding. A field nobody knows is skipped, so the code can grow
//! without breaking the readers already out there; a version other than this one is refused.

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};

pub const PREFIXO: &str = "keep-parear:";
pub const VERSAO: u32 = 1;
/// The longest code read: a QR on a terminal holds far less, and a pasted text this long is not a code.
pub const CODIGO_MAX: usize = 4096;
/// The longest public key line taken (an RSA key of 16384 bits is under 3 KiB).
pub const LINHA_MAX: usize = 8192;

/// The kinds of public key a line may carry: what OpenSSH reads in an `authorized_keys`.
pub const TIPOS: [&str; 7] = [
    "ssh-ed25519",
    "ecdsa-sha2-nistp256",
    "ecdsa-sha2-nistp384",
    "ecdsa-sha2-nistp521",
    "ssh-rsa",
    "sk-ssh-ed25519@openssh.com",
    "sk-ecdsa-sha2-nistp256@openssh.com",
];

/// What a pairing code says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Codigo {
    /// What the computer calls itself, for the person to recognise it. Never trusted for anything else.
    pub nome: String,
    pub usuario: String,
    pub porta: u16,
    /// Where the computer may be reached, in the order to try.
    pub enderecos: Vec<String>,
    /// The host's public key: the blob ssh puts in base64 in a `known_hosts` line, its type inside.
    pub chave_do_host: Vec<u8>,
    /// The `keep` there, when it is not in `~/.local/bin` or the PATH of a login by ssh.
    pub keep: Option<String>,
    /// The seed of the one-use ed25519 key that may run `keep host aceitar-aparelho` there, once.
    pub semente: Option<[u8; 32]>,
    /// The public half of that key, for a reader that hands the key to the system's ssh: an OpenSSH key file carries
    /// both halves, and working one out from the other takes ed25519 arithmetic. The app does without it.
    pub publica_temporaria: Option<[u8; 32]>,
    /// When the one-use key stops being accepted, in unix seconds; 0 when not said.
    pub vence: u64,
}

impl Default for Codigo {
    fn default() -> Self {
        Codigo {
            nome: String::new(),
            usuario: String::new(),
            porta: 22,
            enderecos: Vec::new(),
            chave_do_host: Vec::new(),
            keep: None,
            semente: None,
            publica_temporaria: None,
            vence: 0,
        }
    }
}

impl Codigo {
    /// The host key's fingerprint, as `ssh-keygen -l` and the app show it.
    pub fn impressao_digital(&self) -> String {
        impressao_digital(&self.chave_do_host)
    }
}

/// `SHA256:<base64>` of a public key blob: what OpenSSH prints for a key.
pub fn impressao_digital(blob: &[u8]) -> String {
    format!("SHA256:{}", STANDARD_NO_PAD.encode(Sha256::digest(blob)))
}

/// The type a public key blob says it is (its first string), when it is one of [`TIPOS`] and the blob holds more
/// than the name.
pub fn tipo_da_chave(blob: &[u8]) -> Option<&'static str> {
    let n = u32::from_be_bytes(blob.get(..4)?.try_into().ok()?) as usize;
    let nome = blob.get(4..4 + n)?;
    if blob.len() <= 4 + n {
        return None;
    }
    TIPOS.iter().copied().find(|t| t.as_bytes() == nome)
}

/// A public key as one line of `authorized_keys` or `known_hosts`: type, base64 and a comment.
pub fn linha_de_chave(blob: &[u8], comentario: &str) -> Option<String> {
    let tipo = tipo_da_chave(blob)?;
    let comentario = limpa_comentario(comentario);
    let base = STANDARD.encode(blob);
    Some(if comentario.is_empty() { format!("{tipo} {base}") } else { format!("{tipo} {base} {comentario}") })
}

/// A public key line someone sent (`<tipo> <base64> [comentário]`): one line, no options in front, a type of
/// [`TIPOS`] that the blob itself says too. The blob and the comment, cleaned.
pub fn le_linha_de_chave(linha: &str) -> Result<(Vec<u8>, String), String> {
    let linha = linha.strip_suffix('\n').unwrap_or(linha);
    let linha = linha.strip_suffix('\r').unwrap_or(linha);
    if linha.len() > LINHA_MAX {
        return Err("a linha da chave é longa demais".into());
    }
    if linha.contains(['\n', '\r', '\0']) {
        return Err("a chave tem de vir numa linha só".into());
    }
    let mut partes = linha.splitn(3, ' ');
    let tipo = partes.next().unwrap_or("");
    let base = partes.next().unwrap_or("");
    let comentario = partes.next().unwrap_or("");
    if !TIPOS.contains(&tipo) {
        return Err(format!("“{}” não é um tipo de chave conhecido (nem opções são aceitas)", limpa_comentario(tipo)));
    }
    let blob = STANDARD.decode(base).map_err(|_| "a chave não é base64".to_string())?;
    if tipo_da_chave(&blob) != Some(tipo) {
        return Err("o conteúdo da chave não é do tipo que a linha diz".into());
    }
    Ok((blob, limpa_comentario(comentario)))
}

/// A comment as it may go into an `authorized_keys` line and be shown: letters, digits and `-._@:+`, other
/// characters made `-`, up to 64.
pub fn limpa_comentario(texto: &str) -> String {
    texto
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| if c.is_alphanumeric() || "-._@:+".contains(c) { c } else { '-' })
        .take(64)
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}

/// The code as the QR says it.
pub fn escreve_codigo(c: &Codigo) -> String {
    let mut s = format!("{PREFIXO}{VERSAO}?");
    let mut campos: Vec<(&str, String)> = Vec::new();
    if !c.nome.is_empty() {
        campos.push(("n", escapa(&c.nome)));
    }
    campos.push(("u", escapa(&c.usuario)));
    if c.porta != 22 {
        campos.push(("p", c.porta.to_string()));
    }
    campos.push(("a", c.enderecos.iter().map(|e| escapa(e)).collect::<Vec<_>>().join(",")));
    campos.push(("hk", URL_SAFE_NO_PAD.encode(&c.chave_do_host)));
    if let Some(keep) = &c.keep {
        campos.push(("k", escapa(keep)));
    }
    if let Some(semente) = &c.semente {
        campos.push(("t", URL_SAFE_NO_PAD.encode(semente)));
    }
    if let Some(publica) = &c.publica_temporaria {
        campos.push(("tk", URL_SAFE_NO_PAD.encode(publica)));
    }
    if c.vence != 0 {
        campos.push(("e", c.vence.to_string()));
    }
    s.push_str(&campos.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("&"));
    s
}

/// Read a pairing code, refusing what does not hold together: no user, no address, a host key of no known type, a
/// seed of the wrong size, a `keep` that is not a plain absolute path.
pub fn le_codigo(texto: &str) -> Result<Codigo, String> {
    let texto = texto.trim();
    if texto.len() > CODIGO_MAX {
        return Err("o código é longo demais".into());
    }
    let resto = texto.strip_prefix(PREFIXO).ok_or("isto não é um código de parear do Keep")?;
    let (versao, campos) = resto.split_once('?').ok_or("o código não tem campos")?;
    match versao.parse::<u32>() {
        Ok(VERSAO) => {}
        Ok(v) => return Err(format!("código da versão {v}, que este Keep não lê: atualize o Keep")),
        Err(_) => return Err("o código não diz a versão".into()),
    }
    let mut c = Codigo::default();
    let mut tem_chave = false;
    for campo in campos.split('&').filter(|c| !c.is_empty()) {
        let (k, v) = campo.split_once('=').unwrap_or((campo, ""));
        match k {
            "n" => c.nome = limpa_comentario(&desescapa(v)?),
            "u" => c.usuario = desescapa(v)?,
            "p" => c.porta = v.parse().ok().filter(|p| *p != 0).ok_or("a porta do código não é um número")?,
            "a" => {
                c.enderecos = v.split(',').filter(|e| !e.is_empty()).map(desescapa).collect::<Result<_, _>>()?;
            }
            "hk" => {
                c.chave_do_host = URL_SAFE_NO_PAD.decode(v).map_err(|_| "a chave do host não é base64")?;
                tem_chave = true;
            }
            "k" => c.keep = Some(desescapa(v)?),
            "t" => {
                let bytes = URL_SAFE_NO_PAD.decode(v).map_err(|_| "a chave temporária não é base64")?;
                c.semente = Some(bytes.try_into().map_err(|_| "a chave temporária não tem 32 bytes")?);
            }
            "tk" => {
                let bytes = URL_SAFE_NO_PAD.decode(v).map_err(|_| "a chave temporária não é base64")?;
                c.publica_temporaria = Some(bytes.try_into().map_err(|_| "a chave temporária não tem 32 bytes")?);
            }
            "e" => c.vence = v.parse().map_err(|_| "o prazo do código não é um número")?,
            _ => {}
        }
    }
    if !usuario_valido(&c.usuario) {
        return Err("o código não traz um usuário válido".into());
    }
    if c.enderecos.is_empty() || !c.enderecos.iter().all(|e| endereco_valido(e)) {
        return Err("o código não traz um endereço válido".into());
    }
    if !tem_chave || c.chave_do_host.len() > 2048 || tipo_da_chave(&c.chave_do_host).is_none() {
        return Err("o código não traz a chave do computador".into());
    }
    if let Some(keep) = &c.keep {
        if !caminho_simples(keep) {
            return Err("o caminho do keep no código não é um caminho absoluto simples".into());
        }
    }
    Ok(c)
}

/// The 32 bytes of an ed25519 public key blob (`ssh-ed25519` and the key, nothing after), or None for any other.
pub fn publica_ed25519(blob: &[u8]) -> Option<[u8; 32]> {
    let resto = blob.strip_prefix(b"\0\0\0\x0bssh-ed25519\0\0\0\x20".as_slice())?;
    resto.try_into().ok()
}

/// A user name as a login takes it: letters, digits, `._-`, not starting with `-`.
pub fn usuario_valido(u: &str) -> bool {
    !u.is_empty() && u.len() <= 64 && !u.starts_with('-') && u.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

/// A host name or an address (IPv6 included), never an option.
pub fn endereco_valido(e: &str) -> bool {
    !e.is_empty() && e.len() <= 253 && !e.starts_with('-') && e.chars().all(|c| c.is_ascii_alphanumeric() || ".:-%[]".contains(c))
}

/// An absolute path that goes into a command line between single quotes: no quote, no line, no control.
pub fn caminho_simples(p: &str) -> bool {
    p.starts_with('/') && p.len() <= 1024 && !p.chars().any(|c| c.is_control() || c == '\'' || c == '"' || c == '\\')
}

fn escapa(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/:@".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn desescapa(s: &str) -> Result<String, String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = bytes.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok());
            let b = hex.and_then(|h| u8::from_str_radix(h, 16).ok()).ok_or("o código tem um % sem dois dígitos")?;
            out.push(b);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| "o código não é UTF-8".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An ed25519 public key blob: the type and 32 bytes.
    fn blob_ed25519(byte: u8) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(&11u32.to_be_bytes());
        b.extend_from_slice(b"ssh-ed25519");
        b.extend_from_slice(&32u32.to_be_bytes());
        b.extend_from_slice(&[byte; 32]);
        b
    }

    fn exemplo() -> Codigo {
        Codigo {
            nome: "estudio".into(),
            usuario: "ana.silva".into(),
            porta: 2222,
            enderecos: vec!["100.64.0.7".into(), "192.168.0.10".into(), "fe80::1%en0".into()],
            chave_do_host: blob_ed25519(7),
            keep: Some("/Applications/Keep Dev.app/Contents/Resources/keep".into()),
            semente: Some([9; 32]),
            publica_temporaria: Some([8; 32]),
            vence: 1_796_500_000,
        }
    }

    #[test]
    fn o_codigo_volta_como_foi() {
        let c = exemplo();
        let texto = escreve_codigo(&c);
        assert!(texto.starts_with("keep-parear:1?"), "{texto}");
        assert!(!texto.contains(' '), "nada que quebre o QR ou um texto colado: {texto}");
        assert_eq!(le_codigo(&texto).unwrap(), c);
        // The defaults are left unsaid, and read back as defaults.
        let curto =
            Codigo { porta: 22, keep: None, semente: None, publica_temporaria: None, vence: 0, nome: String::new(), ..exemplo() };
        let texto = escreve_codigo(&curto);
        assert!(["?n=", "&p=", "&k=", "&t=", "&tk=", "&e="].iter().all(|campo| !texto.contains(campo)), "{texto}");
        assert_eq!(le_codigo(&texto).unwrap(), curto);
    }

    #[test]
    fn campos_desconhecidos_sao_ignorados_e_outra_versao_e_recusada() {
        let texto = escreve_codigo(&exemplo()).replace("?", "?zz=algo%20novo&");
        assert_eq!(le_codigo(&texto).unwrap(), exemplo());
        let v2 = escreve_codigo(&exemplo()).replace("keep-parear:1?", "keep-parear:2?");
        assert!(le_codigo(&v2).unwrap_err().contains("versão 2"));
        assert!(le_codigo("https://exemplo.com/?u=a").is_err());
    }

    #[test]
    fn o_que_nao_fecha_e_recusado() {
        let base = escreve_codigo(&exemplo());
        let sem = |campo: &str| {
            let (cabeca, campos) = base.split_once('?').unwrap();
            let resto: Vec<&str> = campos.split('&').filter(|c| !c.starts_with(&format!("{campo}="))).collect();
            format!("{cabeca}?{}", resto.join("&"))
        };
        assert!(le_codigo(&sem("u")).is_err(), "sem usuário");
        assert!(le_codigo(&sem("a")).is_err(), "sem endereço");
        assert!(le_codigo(&sem("hk")).is_err(), "sem a chave do host");
        let mut c = exemplo();
        c.usuario = "-oProxyCommand=x".into();
        assert!(le_codigo(&escreve_codigo(&c)).is_err(), "um usuário que viraria opção");
        let mut c = exemplo();
        c.enderecos = vec!["-oProxyCommand=x".into()];
        assert!(le_codigo(&escreve_codigo(&c)).is_err(), "um endereço que viraria opção");
        let mut c = exemplo();
        c.keep = Some("keep; rm -rf ~".into());
        assert!(le_codigo(&escreve_codigo(&c)).is_err(), "um keep que não é caminho absoluto");
        let mut c = exemplo();
        c.keep = Some("/x/keep' ; rm -rf ~ ; '".into());
        assert!(le_codigo(&escreve_codigo(&c)).is_err(), "um keep com aspas");
        let mut c = exemplo();
        c.chave_do_host = b"\0\0\0\x07ssh-dss\0".to_vec();
        assert!(le_codigo(&escreve_codigo(&c)).is_err(), "uma chave de tipo desconhecido");
        assert!(le_codigo(&base.replace(&format!("t={}", URL_SAFE_NO_PAD.encode([9u8; 32])), "t=AAAA")).is_err(), "semente curta");
        assert!(le_codigo(&base.replace(&format!("tk={}", URL_SAFE_NO_PAD.encode([8u8; 32])), "tk=AAAA")).is_err(), "pública curta");
        assert!(le_codigo(&format!("{base}&{}", "x".repeat(CODIGO_MAX))).is_err(), "longo demais");
    }

    #[test]
    fn a_publica_ed25519_sai_so_de_um_blob_ed25519() {
        assert_eq!(publica_ed25519(&blob_ed25519(3)), Some([3; 32]));
        let mut longo = blob_ed25519(3);
        longo.push(0);
        assert_eq!(publica_ed25519(&longo), None);
        assert_eq!(publica_ed25519(&blob_ed25519(3)[..50]), None);
        assert_eq!(publica_ed25519(b"\0\0\0\x13ecdsa-sha2-nistp256"), None);
    }

    #[test]
    fn a_impressao_digital_e_a_do_openssh() {
        // ssh-keygen -lf of the key "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcH".
        let blob = blob_ed25519(7);
        assert_eq!(STANDARD.encode(&blob), "AAAAC3NzaC1lZDI1NTE5AAAAIAcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcH");
        let fp = impressao_digital(&blob);
        assert!(fp.starts_with("SHA256:") && !fp.ends_with('='), "{fp}");
        assert_eq!(fp.len(), "SHA256:".len() + 43);
    }

    #[test]
    fn a_linha_de_uma_chave_e_conferida() {
        let blob = blob_ed25519(3);
        let linha = linha_de_chave(&blob, "Pixel 9 (Ana)").unwrap();
        assert_eq!(linha, format!("ssh-ed25519 {} Pixel-9--Ana", STANDARD.encode(&blob)));
        let (b, comentario) = le_linha_de_chave(&format!("{linha}\n")).unwrap();
        assert_eq!((b, comentario.as_str()), (blob.clone(), "Pixel-9--Ana"));
        // No options in front, no second line, a type the blob agrees with.
        assert!(le_linha_de_chave(&format!("command=\"sh\" {linha}")).is_err());
        assert!(le_linha_de_chave(&format!("{linha}\nssh-ed25519 AAAA outra")).is_err());
        let mentira = format!("ssh-rsa {}", STANDARD.encode(&blob));
        assert!(le_linha_de_chave(&mentira).unwrap_err().contains("não é do tipo"));
        assert!(le_linha_de_chave("ssh-ed25519 não-é-base64").is_err());
        assert!(le_linha_de_chave(&format!("ssh-ed25519 {}", STANDARD.encode(b"\0\0\0\x0bssh-ed25519"))).is_err(), "só o nome");
        assert!(le_linha_de_chave(&"a".repeat(LINHA_MAX + 1)).is_err());
    }
}
