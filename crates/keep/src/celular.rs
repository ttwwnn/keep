//! The phone moved from this computer (docs/android.md, "Controle pelo computador"): its screen read as text or
//! captured, a touch, a swipe, text typed, a key, an app opened. Each command is one request to the Keep app of the
//! phone that turned the control on for this computer, at that phone's Tailscale address and nowhere else, proved
//! with the key the phone made and sent here over its own SSH (`keep celular guardar`, run by the phone): kept in
//! `~/.config/keep/celular.json`, for its owner only. The phone answers only while the person keeps the control on
//! there, and only on mobile data or on a Wi-Fi the person marked private there; anything else finds it closed.
//!
//! One request a connection, each part a line of JSON:
//!
//! ```text
//! phone: {"keep":"controle","versao":1,"desafio":"<32 random bytes, base64>"}
//! here:  {"pedido":"<the request: JSON, in a string>","prova":"<base64 HMAC-SHA256 of `mensagem`, with the key>"}
//! phone: {"ok":true,…} or {"ok":false,"erro":"…"}
//! ```
//!
//! The challenge is new each connection: a request seen on the way proves nothing on the next one. The traffic itself
//! is WireGuard's, between the two Tailscale addresses.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// What every proof starts with: the protocol and its version.
const ROTULO: &str = "keep-controle/1";
const FALHA: i32 = 1;
const USO: i32 = 2;
/// The phone is not there: the control closed (a Wi-Fi out of the person's list, Tailscale or the control off), or no
/// phone turned it on for this computer.
const FORA: i32 = 4;
/// The largest answer read: a screenshot's PNG, in base64.
const RESPOSTA_MAX: u64 = 48 << 20;
/// The largest a request may be here: what `digitar` types.
const TEXTO_MAX: usize = 16 << 10;
/// The keys `keep celular tecla` presses, as the phone names them.
const TECLAS: [&str; 6] = ["voltar", "inicio", "recentes", "notificacoes", "ajustes", "enter"];

const AJUDA: &str = "\
uso: keep celular tela                      a tela do celular em texto: cada coisa nela e onde tocá-la
     keep celular captura [ARQUIVO.png]     uma captura da tela (sem ARQUIVO: no $TMPDIR); diz o caminho
     keep celular tocar X Y                 um toque no ponto (X, Y), em pixels da tela
     keep celular segurar X Y [MS]          um toque longo (800 ms sem MS)
     keep celular deslizar X1 Y1 X2 Y2 [MS] um arrasto de um ponto a outro (300 ms sem MS)
     keep celular digitar [--trocar] TEXTO  o texto no campo com o foco, depois do que já tem (--trocar: no lugar)
     keep celular tecla voltar|inicio|recentes|notificacoes|ajustes|enter
     keep celular abrir APP                 o app, pelo nome que o celular mostra ou pelo pacote
     keep celular depuracao                 liga a depuração do Android: a USB fica, a sem fio sai em 2 min
     keep celular trancar                   trava a tela e desliga a depuração (celular roubado)
     keep celular estado                    se o controle está aberto, a rede, a tela e o app na frente
Saída 4: o celular não atende (controle fechado, desligado ou sem rede; nenhum celular o ligou aqui).";

/// The phone that turned the control on for this computer, as `keep celular guardar` kept it.
#[derive(Debug, PartialEq)]
struct Aparelho {
    nome: String,
    endereco: Ipv4Addr,
    porta: u16,
    chave: Vec<u8>,
}

/// `keep celular <args>`.
pub(crate) fn cli(args: &[String]) -> i32 {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    if a.as_slice() == ["guardar"] {
        return guardar();
    }
    if matches!(a.first(), None | Some(&"-h" | &"--help" | &"ajuda")) {
        println!("{AJUDA}");
        return if a.is_empty() { USO } else { 0 };
    }
    let pedido = match pedido_de(&a) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("keep celular: {e}\n{AJUDA}");
            return USO;
        }
    };
    let Some(arquivo) = arquivo() else {
        eprintln!("keep celular: sem HOME, não sei onde está a chave do celular");
        return FALHA;
    };
    let aparelho = match le_aparelho(&arquivo) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("keep celular: {e}");
            return FORA;
        }
    };
    // A screenshot takes longer than anything else: the phone makes the PNG and it comes over mobile data.
    let prazo = Duration::from_secs(if pedido["acao"] == "captura" { 60 } else { 20 });
    let resposta = match pede(&aparelho, &pedido, prazo) {
        Ok(r) => r,
        Err((codigo, e)) => {
            eprintln!("keep celular: {e}");
            return codigo;
        }
    };
    if resposta["ok"] != true {
        eprintln!("keep celular: {}", resposta["erro"].as_str().unwrap_or("o celular não fez isso"));
        return FALHA;
    }
    if pedido["acao"] == "captura" {
        let destino = match a.get(1) {
            Some(caminho) => PathBuf::from(caminho),
            None => std::env::temp_dir().join(format!("keep-celular-{}.png", agora_ms())),
        };
        let Some(png) = resposta["png"].as_str().and_then(|p| B64.decode(p).ok()) else {
            eprintln!("keep celular: o celular não mandou a imagem");
            return FALHA;
        };
        if let Err(e) = std::fs::write(&destino, png) {
            eprintln!("keep celular: {}: {e}", destino.display());
            return FALHA;
        }
        println!("{}", std::path::absolute(&destino).unwrap_or(destino).display());
        return 0;
    }
    if let Some(texto) = resposta["texto"].as_str() {
        println!("{}", texto.trim_end());
    }
    0
}

/// The request the command line asks for, as the phone reads it; why not, in words.
fn pedido_de(a: &[&str]) -> Result<Value, String> {
    let n = |s: &str| s.parse::<u32>().ok().filter(|v| *v <= 100_000).ok_or_else(|| format!("{s}: não é um ponto da tela"));
    let ms = |s: Option<&&str>, padrao: u32| match s {
        None => Ok(padrao),
        Some(s) => s.parse::<u32>().ok().filter(|v| (1..=60_000).contains(v)).ok_or_else(|| format!("{s}: não é um tempo em ms (1 a 60000)")),
    };
    Ok(match a {
        ["tela"] => json!({ "acao": "tela" }),
        ["estado"] => json!({ "acao": "estado" }),
        ["depuracao"] => json!({ "acao": "depuracao" }),
        ["trancar"] => json!({ "acao": "trancar" }),
        ["captura"] | ["captura", _] => json!({ "acao": "captura" }),
        ["tocar", x, y] => json!({ "acao": "toque", "x": n(x)?, "y": n(y)?, "ms": 60 }),
        ["segurar", x, y, resto @ ..] if resto.len() <= 1 => {
            json!({ "acao": "toque", "x": n(x)?, "y": n(y)?, "ms": ms(resto.first(), 800)? })
        }
        ["deslizar", x1, y1, x2, y2, resto @ ..] if resto.len() <= 1 => json!({
            "acao": "deslize", "x1": n(x1)?, "y1": n(y1)?, "x2": n(x2)?, "y2": n(y2)?, "ms": ms(resto.first(), 300)?,
        }),
        ["digitar", resto @ ..] => {
            let (trocar, palavras) = match resto {
                ["--trocar", p @ ..] => (true, p),
                p => (false, p),
            };
            let texto = palavras.join(" ");
            // Empty only to clear the field, in place of what it has.
            if texto.is_empty() && !trocar {
                return Err("digitar o quê?".into());
            }
            if texto.len() > TEXTO_MAX {
                return Err(format!("o texto passa de {} KB", TEXTO_MAX >> 10));
            }
            json!({ "acao": "texto", "texto": texto, "trocar": trocar })
        }
        ["tecla", t] if TECLAS.contains(t) => json!({ "acao": "tecla", "tecla": t }),
        ["tecla", ..] => return Err(format!("a tecla é uma destas: {}", TECLAS.join(", "))),
        ["abrir", app @ ..] if !app.is_empty() => json!({ "acao": "abre", "app": app.join(" ") }),
        [comando, ..] => return Err(format!("{comando}: não é um comando de keep celular, ou faltam ou sobram argumentos")),
        [] => return Err("qual comando?".into()),
    })
}

/// Where the phone that turned the control on is kept: beside the named hosts (`~/.config/keep`).
fn arquivo() -> Option<PathBuf> {
    Some(crate::remoto::arquivo_hosts()?.with_file_name("celular.json"))
}

/// An address the control may be reached at: the phone's in the tailnet (Tailscale's 100.64.0.0/10) and never one of
/// a local network; or this computer's own loopback, which a test forwards to an emulator.
fn endereco_aceito(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    (a == 100 && (64..128).contains(&b)) || ip.is_loopback()
}

/// The phone as `v` says it, checked as it was when kept: one of the tailnet, a port, a key of 32 bytes.
fn aparelho_de(v: &Value) -> Result<Aparelho, String> {
    let nome = v["nome"].as_str().filter(|n| !n.is_empty() && n.len() <= 120 && !n.chars().any(char::is_control));
    let endereco = v["endereco"].as_str().and_then(|e| e.parse::<Ipv4Addr>().ok());
    let porta = v["porta"].as_u64().and_then(|p| u16::try_from(p).ok()).filter(|p| *p >= 1024);
    let chave = v["chave"].as_str().and_then(|c| B64.decode(c).ok()).filter(|c| c.len() == 32);
    match (nome, endereco, porta, chave) {
        (None, ..) => Err("o nome do celular não veio, ou veio estranho".into()),
        (_, None, ..) => Err("o endereço do celular não veio".into()),
        (_, Some(e), ..) if !endereco_aceito(e) => Err(format!("{e} não é um endereço da Tailscale: o controle só vai por ela")),
        (_, _, None, _) => Err("a porta do controle não veio".into()),
        (_, _, _, None) => Err("a chave do controle não veio inteira".into()),
        (Some(nome), Some(endereco), Some(porta), Some(chave)) => Ok(Aparelho { nome: nome.to_string(), endereco, porta, chave }),
    }
}

fn le_aparelho(arquivo: &Path) -> Result<Aparelho, String> {
    let texto = std::fs::read(arquivo)
        .map_err(|_| "nenhum celular ligou o controle neste computador (no app do Keep: Controle pelo computador)".to_string())?;
    let v: Value = serde_json::from_slice(&texto).map_err(|_| format!("{} não se lê", arquivo.display()))?;
    aparelho_de(&v["aparelho"]).map_err(|e| format!("{}: {e}", arquivo.display()))
}

/// `keep celular guardar`, run by the phone over its SSH when the person turns the control on there: the phone's
/// name, Tailscale address, port and key, on the standard input. They take the place of the ones before (a phone
/// turned on again gets a new key, and the old one stops working), in a file only its owner reads, put in its place
/// whole. Answered in JSON, as the phone reads `keep ia`.
fn guardar() -> i32 {
    let recusa = |detalhe: String| {
        println!("{}", json!({ "ok": false, "motivo": "entrada", "detalhe": detalhe }));
        FALHA
    };
    let mut texto = String::new();
    if std::io::stdin().take(8 << 10).read_to_string(&mut texto).is_err() {
        return recusa("a entrada não se leu".into());
    }
    let Ok(v) = serde_json::from_str::<Value>(&texto) else { return recusa("a entrada não é JSON".into()) };
    let a = match aparelho_de(&v) {
        Ok(a) => a,
        Err(e) => return recusa(e),
    };
    let Some(arquivo) = arquivo() else { return recusa("sem HOME".into()) };
    if let Err(e) = grava(&arquivo, &a) {
        return recusa(format!("{}: {e}", arquivo.display()));
    }
    println!("{}", json!({ "ok": true }));
    0
}

fn grava(arquivo: &Path, a: &Aparelho) -> std::io::Result<()> {
    let pasta = arquivo.parent().ok_or_else(|| std::io::Error::other("sem pasta"))?;
    std::fs::create_dir_all(pasta)?;
    let corpo = json!({ "aparelho": {
        "nome": a.nome, "endereco": a.endereco.to_string(), "porta": a.porta, "chave": B64.encode(&a.chave),
    } });
    let temp = pasta.join(".celular.json.novo");
    let _ = std::fs::remove_file(&temp);
    let mut opcoes = std::fs::OpenOptions::new();
    opcoes.write(true).create_new(true);
    // The key's: its owner's only, from the moment the file exists.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut opcoes, 0o600);
    let mut f = opcoes.open(&temp)?;
    f.write_all(format!("{corpo:#}\n").as_bytes())?;
    f.sync_all()?;
    std::fs::rename(&temp, arquivo)
}

/// What the proof is made over: the protocol, the phone's challenge and the very request, a line each.
fn mensagem(desafio: &str, pedido: &str) -> Vec<u8> {
    format!("{ROTULO}\n{desafio}\n{pedido}").into_bytes()
}

/// HMAC-SHA256 (RFC 2104).
fn hmac(chave: &[u8], dados: &[u8]) -> [u8; 32] {
    let mut bloco = [0u8; 64];
    if chave.len() > bloco.len() {
        bloco[..32].copy_from_slice(&Sha256::digest(chave));
    } else {
        bloco[..chave.len()].copy_from_slice(chave);
    }
    let dentro = Sha256::new().chain_update(bloco.map(|b| b ^ 0x36)).chain_update(dados).finalize();
    Sha256::new().chain_update(bloco.map(|b| b ^ 0x5c)).chain_update(dentro).finalize().into()
}

/// `pedido` asked of the phone: its answer; or the exit code and why not.
fn pede(aparelho: &Aparelho, pedido: &Value, prazo: Duration) -> Result<Value, (i32, String)> {
    let onde = SocketAddr::new(IpAddr::V4(aparelho.endereco), aparelho.porta);
    let fechado = |e: std::io::Error| {
        (FORA, format!("{} não atendeu em {onde} ({e}): o controle está fechado lá (um Wi-Fi fora da lista dele, a \
                        Tailscale ou o controle desligados) ou o celular está sem rede", aparelho.nome))
    };
    let mut s = TcpStream::connect_timeout(&onde, Duration::from_secs(8)).map_err(fechado)?;
    let _ = s.set_read_timeout(Some(prazo));
    let _ = s.set_write_timeout(Some(prazo));
    let caiu = |e: std::io::Error| (FALHA, format!("a conexão com {} caiu ({e})", aparelho.nome));
    let mut leitor = BufReader::new(s.try_clone().map_err(caiu)?);
    // Closed before saying hello (a forwarding with no one behind it, a reset): no one listening there either.
    let ola: Value = serde_json::from_str(&le_linha(&mut leitor, 4096).map_err(|e| match e.kind() {
        std::io::ErrorKind::UnexpectedEof | std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::ConnectionAborted => fechado(e),
        _ => caiu(e),
    })?)
        .map_err(|_| (FALHA, format!("quem atendeu em {onde} não é o controle do Keep")))?;
    let desafio = match (&ola["keep"], ola["versao"].as_u64(), ola["desafio"].as_str()) {
        (Value::String(k), Some(1), Some(d)) if k == "controle" => d.to_string(),
        (Value::String(k), Some(_), _) if k == "controle" => {
            return Err((FALHA, "o Keep do celular fala outra versão do controle: atualize os dois".into()));
        }
        _ => return Err((FALHA, format!("quem atendeu em {onde} não é o controle do Keep"))),
    };
    let corpo = pedido.to_string();
    let prova = B64.encode(hmac(&aparelho.chave, &mensagem(&desafio, &corpo)));
    writeln!(s, "{}", json!({ "pedido": corpo, "prova": prova })).map_err(caiu)?;
    let resposta = le_linha(&mut leitor, RESPOSTA_MAX).map_err(caiu)?;
    serde_json::from_str(&resposta).map_err(|_| (FALHA, "o celular respondeu o que este keep não lê".into()))
}

/// One line, of at most `max` bytes: an error for a longer one, or for none.
fn le_linha(leitor: &mut impl BufRead, max: u64) -> std::io::Result<String> {
    let mut linha = String::new();
    let n = leitor.take(max + 1).read_line(&mut linha)?;
    if n == 0 {
        return Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "fechou sem responder"));
    }
    if !linha.ends_with('\n') {
        return Err(std::io::Error::other("resposta longa demais, ou cortada"));
    }
    Ok(linha)
}

fn agora_ms() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    #[test]
    fn hmac_e_o_da_rfc_4231() {
        assert_eq!(
            hex(&hmac(&[0x0b; 20], b"Hi There")),
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
        );
        assert_eq!(
            hex(&hmac(b"Jefe", b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        // A key longer than the block is hashed first.
        assert_eq!(
            hex(&hmac(&[0xaa; 131], b"Test Using Larger Than Block-Size Key - Hash Key First")),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
    }

    /// The same vector as the phone's test (ControleTest.kt): both make the proof over the same bytes.
    #[test]
    fn a_prova_e_a_mesma_do_celular() {
        let chave: Vec<u8> = (0..32).collect();
        let prova = hmac(&chave, &mensagem("AAECAw==", r#"{"acao":"tela"}"#));
        assert_eq!(hex(&prova), "afd7f947a70f95379931cd9259e1d0fdf86467819faa3647b39c57a9e395ec1b");
    }

    #[test]
    fn so_a_tailscale_e_o_proprio_computador() {
        assert!(endereco_aceito("100.101.102.103".parse().unwrap()));
        assert!(endereco_aceito("100.64.0.1".parse().unwrap()));
        assert!(endereco_aceito("100.127.255.254".parse().unwrap()));
        assert!(endereco_aceito("127.0.0.1".parse().unwrap()));
        assert!(!endereco_aceito("100.63.255.255".parse().unwrap()));
        assert!(!endereco_aceito("100.128.0.1".parse().unwrap()));
        assert!(!endereco_aceito("192.168.15.76".parse().unwrap()));
        assert!(!endereco_aceito("10.0.0.2".parse().unwrap()));
    }

    fn guardado() -> Value {
        json!({ "nome": "Galaxy", "endereco": "100.70.1.2", "porta": 27185, "chave": B64.encode([7u8; 32]) })
    }

    #[test]
    fn o_celular_guardado_e_conferido() {
        let a = aparelho_de(&guardado()).unwrap();
        assert_eq!(a, Aparelho { nome: "Galaxy".into(), endereco: "100.70.1.2".parse().unwrap(), porta: 27185, chave: vec![7; 32] });
        let com = |campo: &str, valor: Value| {
            let mut v = guardado();
            v[campo] = valor;
            aparelho_de(&v)
        };
        assert!(com("endereco", json!("192.168.15.76")).unwrap_err().contains("Tailscale"));
        assert!(com("endereco", json!("um nome")).is_err());
        assert!(com("chave", json!(B64.encode([7u8; 31]))).is_err());
        assert!(com("chave", json!("não é base64")).is_err());
        assert!(com("porta", json!(80)).is_err());
        assert!(com("porta", json!(70000)).is_err());
        assert!(com("nome", json!("a\nb")).is_err());
        assert!(com("nome", json!("")).is_err());
    }

    #[test]
    fn a_chave_fica_so_para_o_dono() {
        let pasta = std::env::temp_dir().join(format!("keep-celular-teste-{}", agora_ms()));
        let arquivo = pasta.join("keep").join("celular.json");
        let a = aparelho_de(&guardado()).unwrap();
        grava(&arquivo, &a).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&arquivo).unwrap().permissions().mode() & 0o777, 0o600);
        }
        assert_eq!(le_aparelho(&arquivo).unwrap(), a);
        // Kept again, in the place of the one before.
        let b = Aparelho { chave: vec![9; 32], ..a };
        grava(&arquivo, &b).unwrap();
        assert_eq!(le_aparelho(&arquivo).unwrap(), b);
        std::fs::remove_dir_all(&pasta).unwrap();
    }

    #[test]
    fn a_linha_de_comando_vira_o_pedido() {
        let p = |s: &str| pedido_de(&s.split(' ').collect::<Vec<_>>());
        assert_eq!(p("tocar 540 1200").unwrap(), json!({ "acao": "toque", "x": 540, "y": 1200, "ms": 60 }));
        assert_eq!(p("segurar 1 2").unwrap()["ms"], 800);
        assert_eq!(p("segurar 1 2 1500").unwrap()["ms"], 1500);
        assert_eq!(p("deslizar 1 2 3 4").unwrap(), json!({ "acao": "deslize", "x1": 1, "y1": 2, "x2": 3, "y2": 4, "ms": 300 }));
        assert_eq!(p("digitar oi tudo bem").unwrap(), json!({ "acao": "texto", "texto": "oi tudo bem", "trocar": false }));
        assert_eq!(p("digitar --trocar").unwrap(), json!({ "acao": "texto", "texto": "", "trocar": true }));
        assert_eq!(p("abrir Google Maps").unwrap(), json!({ "acao": "abre", "app": "Google Maps" }));
        assert_eq!(p("tecla voltar").unwrap(), json!({ "acao": "tecla", "tecla": "voltar" }));
        assert_eq!(p("depuracao").unwrap(), json!({ "acao": "depuracao" }));
        assert_eq!(p("trancar").unwrap(), json!({ "acao": "trancar" }));
        assert!(p("digitar").is_err());
        assert!(p("tecla power").is_err());
        assert!(p("tocar 1").is_err());
        assert!(p("tocar -1 2").is_err());
        assert!(p("tocar 1 2 3").is_err());
        assert!(p("segurar 1 2 0").is_err());
        assert!(p("abrir").is_err());
        assert!(p("formatar").is_err());
    }

    /// A phone of the test's: the challenge, the proof checked with `chave`, and an answer saying what was asked.
    fn celular_falso(chave: Vec<u8>) -> (u16, std::thread::JoinHandle<Option<String>>) {
        let ouvinte = TcpListener::bind("127.0.0.1:0").unwrap();
        let porta = ouvinte.local_addr().unwrap().port();
        let fio = std::thread::spawn(move || {
            let (mut s, _) = ouvinte.accept().unwrap();
            writeln!(s, r#"{{"keep":"controle","versao":1,"desafio":"ZGVzYWZpbw=="}}"#).unwrap();
            let mut leitor = BufReader::new(s.try_clone().unwrap());
            let v: Value = serde_json::from_str(&le_linha(&mut leitor, 1 << 20).unwrap()).unwrap();
            let pedido = v["pedido"].as_str().unwrap().to_string();
            let certa = B64.encode(hmac(&chave, &mensagem("ZGVzYWZpbw==", &pedido)));
            if v["prova"] != certa.as_str() {
                writeln!(s, r#"{{"ok":false,"erro":"a prova não confere"}}"#).unwrap();
                return None;
            }
            writeln!(s, "{}", json!({ "ok": true, "texto": format!("feito: {pedido}") })).unwrap();
            Some(pedido)
        });
        (porta, fio)
    }

    #[test]
    fn o_pedido_vai_com_a_prova_da_chave() {
        let (porta, fio) = celular_falso(vec![5; 32]);
        let a = Aparelho { nome: "teste".into(), endereco: Ipv4Addr::LOCALHOST, porta, chave: vec![5; 32] };
        let r = pede(&a, &json!({ "acao": "tela" }), Duration::from_secs(5)).unwrap();
        assert_eq!(r["ok"], true);
        assert_eq!(fio.join().unwrap().as_deref(), Some(r#"{"acao":"tela"}"#));
    }

    #[test]
    fn outra_chave_nao_convence() {
        let (porta, fio) = celular_falso(vec![5; 32]);
        let a = Aparelho { nome: "teste".into(), endereco: Ipv4Addr::LOCALHOST, porta, chave: vec![6; 32] };
        let r = pede(&a, &json!({ "acao": "tela" }), Duration::from_secs(5)).unwrap();
        assert_eq!(r["ok"], false);
        assert_eq!(fio.join().unwrap(), None);
    }

    #[test]
    fn ninguem_ouvindo_e_fora() {
        let porta = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let a = Aparelho { nome: "teste".into(), endereco: Ipv4Addr::LOCALHOST, porta, chave: vec![5; 32] };
        assert_eq!(pede(&a, &json!({ "acao": "tela" }), Duration::from_secs(5)).unwrap_err().0, FORA);
        // A forwarding (adb's, a proxy's) that takes the connection and closes it, with no one behind it.
        let encaminha = TcpListener::bind("127.0.0.1:0").unwrap();
        let a = Aparelho { porta: encaminha.local_addr().unwrap().port(), ..a };
        let fecha = std::thread::spawn(move || drop(encaminha.accept().unwrap()));
        assert_eq!(pede(&a, &json!({ "acao": "tela" }), Duration::from_secs(5)).unwrap_err().0, FORA);
        fecha.join().unwrap();
    }
}
