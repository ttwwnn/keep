//! A aprovação de cada uso de uma senha do Keep (pedido de 13/12/2026): o `keep ia senha usar` só roda o comando
//! depois que a pessoa permite, numa janela do app do Keep, e a IA nunca vê a senha.
//!
//! O app sobe `keep ia senha aprovar` ao abrir e o mantém enquanto vive. Ele atende no `~/.claude/contas/.senha.sock`
//! (onde a IA presa à pasta do workspace também chega), acha a aba de quem pede pelo pid do outro lado da conexão (não
//! pelo que o pedido diz), manda a pergunta ao app numa linha da saída padrão e espera a resposta numa linha da
//! entrada, até 120 s; sem ela, é não. A permissão de 15 min, por aba (o shell dela) e por senha, vive só na memória
//! dele: some quando a aba fecha (o shell é outro) e quando o app sai (a entrada fecha e ele sai junto). Quem pede
//! confere que quem atende é filho do app do Keep de onde ele mesmo veio. O registro de cada decisão (quando, aba,
//! nome da senha, comando, decisão e de onde ela veio) fica em `senha-usos.log` no estado do Keep; a senha nunca passa
//! por aqui.
//!
//! O celular pareado também responde (fase 2, pedido de 13/12/2026): o `keep ls --json` que ele acompanha pelo SSH traz
//! os pedidos esperando (`pedidos`, lidos daqui, conferido que quem atende é o app), e a decisão dele volta por
//! `keep ia senha decidir`, assinada pela chave do aparelho (a do Keystore, a mesma do `authorized_keys`, marcada
//! `keep-aparelho:`) sobre o pedido inteiro (`keep_proto::senha`). Vale a primeira resposta, do Mac ou do celular: o
//! pedido sai da lista ao ser respondido ou ao vencer, e a mesma decisão de novo, ou para um pedido que já saiu, não
//! vale. A resposta do celular fecha a janela do Mac; a do Mac tira o pedido da lista, e o celular, a notificação.
//!
//! O mesmo servidor, filho do app e com as permissões dele, lê o arquivo que o macOS não deixa o SSH ler (Downloads,
//! Documentos e Mesa), para o celular baixá-lo (`keep ia arquivo`, docs/android.md, "Arquivos da conversa"): faz uma
//! cópia só do usuário na pasta temporária, que quem pediu lê e apaga. Só para quem veio pelo SSH, que tem entre os
//! ancestrais o `sshd-session` do root: a IA presa à pasta do workspace também chega a este socket.
//!
//! E exclui uma conta de IA pelo celular (a lixeira do rodapé, docs/android.md): na sessão do SSH o Chaveiro aparece
//! trancado com o Mac destrancado, e o núcleo não exclui uma conta do Claude assim. O servidor roda o mesmo
//! `keep ia contas excluir` na sessão do app, também só para quem veio pelo SSH.
//!
//! ```text
//! pedido (keep ia senha usar → socket)     {"senha": "<nome>", "comando": "<o literal que vai rodar>"}
//! resposta (socket → keep ia senha usar)    {"decisao": "permitido" | "negado" | "sem-resposta"}
//! lista (keep ls → socket)                  {"listar": true} → {"pedidos": [{"id", "workspace", "aba", "senha", "comando"}]}
//! decisão do celular (keep ia senha decidir → socket)
//!                                           {"decidir": "<id>", "decisao": "uma" | "15min" | "negar", "assinatura": "<DER, base64>"}
//!                                           → {"ok": true} | {"ok": false, "erro": "…"}
//! cópia (keep ia arquivo, pelo SSH → socket) {"copiar": "<caminho>", "limite": <bytes>} → {"copia": "<caminho>"} | {"erro": "…"}
//! Downloads (keep aba arquivos, pelo SSH → socket) {"downloads": true} → {"nomes": ["<nome>", …]} | {"erro": "…"}
//! exclusão (keep ia contas excluir, pelo SSH → socket)
//!                                           {"excluir": "<chave>", "seco": bool, "ultima": bool}
//!                                           → a resposta do `keep ia contas excluir` rodado pelo app | {"erro": "…"}
//! pergunta (aprovar → app, saída padrão)    {"id": "<id>", "workspace": "W" | null, "aba": 3 | null, "senha": …, "comando": …}
//!                                           {"fechar": "<id>"}: a espera acabou, ou o celular respondeu; a janela sai
//! resposta (app → aprovar, entrada padrão)  {"id": "<id>", "decisao": "uma" | "15min" | "negar"}
//! ```

// Fora do unix só o `pedir` (que recusa) e o `servir` (que sai) valem: o servidor fica sem uso.
#![cfg_attr(not(unix), allow(dead_code))]

use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, mpsc};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::caminhos;

/// Quanto a pergunta espera a pessoa.
pub const ESPERA: Duration = Duration::from_secs(120);
const QUINZE_MIN: Duration = Duration::from_secs(15 * 60);
pub(crate) const PERMITIDO: &str = "permitido";
pub(crate) const NEGADO: &str = "negado";
pub(crate) const SEM_RESPOSTA: &str = "sem-resposta";
const AVISE: &str = "a senha não foi usada e o comando não rodou; avise a pessoa em vez de repetir";
/// De onde veio a resposta, para o registro.
const MAC: &str = "mac";
const CELULAR: &str = "celular";
const JA_FOI: &str = "este pedido já foi respondido ou venceu: a decisão não vale";

pub fn socket() -> PathBuf {
    caminhos::contas().join(".senha.sock")
}

fn registro() -> PathBuf {
    caminhos::estado().join("senha-usos.log")
}

/// A aba de onde vem um pedido: o workspace, a aba (ou o painel) e o shell dela, que é outro quando a aba fecha.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Aba {
    pub ws: String,
    pub id: u32,
    pub shell: u32,
}

/// Pede à pessoa, na janela do Keep, para rodar `comando` com a senha `nome`: Ok só se ela permitiu.
pub fn pedir(nome: &str, comando: &str) -> Result<(), String> {
    #[cfg(unix)]
    return pedir_em(&socket(), nome, comando, ESPERA + Duration::from_secs(15), servidor_do_app);
    #[cfg(not(unix))]
    {
        let _ = (nome, comando);
        Err(format!("a aprovação de cada uso de senha na janela do Keep ainda só existe no Mac: {AVISE}"))
    }
}

#[cfg(unix)]
pub(crate) fn pedir_em(
    endereco: &std::path::Path, nome: &str, comando: &str, espera: Duration, do_app: impl Fn(u32) -> bool,
) -> Result<(), String> {
    let mut s = keep_proto::net::connect(endereco)
        .map_err(|_| format!("o app do Keep não está aberto neste Mac para a pessoa aprovar o uso da senha: {AVISE}"))?;
    if !keep_proto::net::peer_pid(&s).is_some_and(do_app) {
        return Err(format!("quem atendeu o pedido de aprovação não é o app do Keep: {AVISE}"));
    }
    let falhou = |_: std::io::Error| format!("a janela de aprovação do Keep não respondeu: {AVISE}");
    s.set_read_timeout(Some(espera)).map_err(falhou)?;
    s.write_all(format!("{}\n", json!({ "senha": nome, "comando": comando })).as_bytes()).map_err(falhou)?;
    let mut linha = String::new();
    std::io::BufReader::new(&s).read_line(&mut linha).map_err(falhou)?;
    let decisao = serde_json::from_str::<Value>(&linha).ok().and_then(|v| v["decisao"].as_str().map(String::from));
    match decisao.as_deref() {
        Some(PERMITIDO) => Ok(()),
        Some(NEGADO) => Err(format!("a pessoa negou o uso da senha “{nome}” na janela do Keep: {AVISE}")),
        Some(SEM_RESPOSTA) => {
            Err(format!("a pessoa não respondeu à janela do Keep em {} s: {AVISE}", ESPERA.as_secs()))
        }
        _ => Err(format!("a janela de aprovação do Keep não respondeu: {AVISE}")),
    }
}

/// Os pedidos esperando a pessoa agora, para o celular (`keep ls --json`): nenhum com o app fechado ou com outro
/// programa no lugar dele.
pub fn pedidos() -> Vec<Value> {
    #[cfg(unix)]
    return conversa(&socket(), &json!({ "listar": true }), Duration::from_secs(2), servidor_do_app)
        .ok()
        .and_then(|v| v["pedidos"].as_array().cloned())
        .unwrap_or_default();
    #[cfg(not(unix))]
    Vec::new()
}

/// Os nomes do que há nos Downloads, lidos pelo app do Keep, para `keep aba arquivos` pelo SSH, que o macOS não deixa
/// listá-los: None sem o app ou quando ele também não leu.
pub fn downloads() -> Option<Vec<String>> {
    #[cfg(unix)]
    return conversa(&socket(), &json!({ "downloads": true }), Duration::from_secs(5), servidor_do_app)
        .ok()?["nomes"]
        .as_array()
        .map(|l| l.iter().filter_map(|n| n.as_str().map(str::to_string)).collect());
    #[cfg(not(unix))]
    None
}

/// `keep ia contas excluir` (`--seco` só diz o que faria) rodado pelo app do Keep, para quem veio pelo SSH e vê o
/// Chaveiro trancado: a resposta dele, ou None quando o app não atende (fechado, ou quem pede não veio pelo SSH).
pub fn excluir_pelo_app(chave: &str, seco: bool, ultima: bool) -> Option<Value> {
    #[cfg(unix)]
    {
        let pedido = json!({ "excluir": chave, "seco": seco, "ultima": ultima });
        // O prazo do celular para a exclusão (nucleo/src/ia.rs): levar as abas a outra conta leva segundos cada.
        let v = conversa(&socket(), &pedido, Duration::from_secs(300), servidor_do_app).ok()?;
        v.get("ok").is_some().then_some(v)
    }
    #[cfg(not(unix))]
    {
        let _ = (chave, seco, ultima);
        None
    }
}

/// O `keep ia contas excluir` que o app roda por quem veio pelo SSH: o mesmo executável, na sessão do app.
#[cfg(unix)]
fn excluir_aqui(chave: &str, seco: bool, ultima: bool) -> Value {
    if !crate::abas::chave_valida(chave) {
        return json!({ "ok": false, "motivo": "uso", "detalhe": format!("“{chave}” não é uma conta do Keep") });
    }
    let mut args = vec!["ia", "contas", "excluir", chave];
    args.extend(seco.then_some("--seco"));
    args.extend(ultima.then_some("--ultima"));
    args.push("--json");
    let saida = std::env::current_exe()
        .and_then(|e| std::process::Command::new(e).args(&args).stdin(std::process::Stdio::null()).output());
    match saida.ok().and_then(|s| serde_json::from_slice::<Value>(&s.stdout).ok()) {
        Some(v) if v.get("ok").is_some() => v,
        _ => json!({ "ok": false, "motivo": "erro", "detalhe": "o app do Keep não conseguiu excluir a conta" }),
    }
}

/// `keep ia arquivo <caminho> <limite>`, que o celular roda pelo SSH quando o macOS não deixa o SSH ler o arquivo: a
/// cópia que o app do Keep faz dele sai inteira na saída padrão e é apagada; o motivo de não sair, na de erro.
pub fn arquivo(args: &[String]) -> i32 {
    let (Some(caminho), Some(limite)) = (args.first(), args.get(1).and_then(|l| l.parse::<u64>().ok())) else {
        eprintln!("uso: keep ia arquivo <caminho> <limite em bytes>");
        return 2;
    };
    #[cfg(unix)]
    {
        let pedido = json!({ "copiar": caminho, "limite": limite });
        let copia = match conversa(&socket(), &pedido, Duration::from_secs(120), servidor_do_app) {
            Ok(v) => match v["copia"].as_str() {
                Some(c) => PathBuf::from(c),
                None => {
                    eprintln!("{}", v["erro"].as_str().unwrap_or("o app do Keep não copiou o arquivo"));
                    return 1;
                }
            },
            Err(e) => {
                eprintln!("{e}");
                return 1;
            }
        };
        let saiu = std::fs::File::open(&copia).and_then(|mut f| std::io::copy(&mut f, &mut std::io::stdout().lock()));
        let _ = std::fs::remove_file(&copia);
        match saiu {
            Ok(_) => 0,
            Err(e) => {
                eprintln!("a cópia do app do Keep não saiu ({e})");
                1
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (caminho, limite);
        eprintln!("keep ia arquivo: só no Mac");
        1
    }
}

/// A cópia, só do usuário e em `destino`, do arquivo `caminho` de uma das `pastas`, de até `limite` bytes: o caminho
/// dela. Um atalho que leve para fora delas não vale.
#[cfg(unix)]
fn copia(caminho: &std::path::Path, limite: u64, pastas: &[PathBuf], destino: &std::path::Path) -> Result<PathBuf, String> {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    let nome = caminho.display();
    let real = caminho.canonicalize().map_err(|e| format!("o app do Keep não achou {nome} ({e})"))?;
    if !pastas.iter().filter_map(|p| p.canonicalize().ok()).any(|p| real.starts_with(p)) {
        return Err(format!("o app do Keep só lê pelo SSH os Downloads, os Documentos e a Mesa, não {nome}"));
    }
    // Antes de abrir: abrir um FIFO espera quem escreva nele.
    let meta = std::fs::metadata(&real).map_err(|e| format!("o app do Keep não leu {nome} ({e})"))?;
    if !meta.is_file() {
        return Err(format!("não é um arquivo: {nome}"));
    }
    let grande = || format!("o arquivo passa de {} MB, o limite", limite >> 20);
    if meta.len() > limite {
        return Err(grande());
    }
    let mut origem = std::fs::File::open(&real).map_err(|e| format!("o app do Keep não leu {nome} ({e})"))?;
    // shortcut: a cópia de quem caiu no meio da leitura fica na pasta temporária, que o macOS limpa; apagá-la aqui se
    // isso acumular.
    let alvo = destino.join(format!("keep-copia.{}", novo_id()));
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&alvo)
        .map_err(|e| format!("o app do Keep não fez a cópia ({e})"))?;
    match std::io::copy(&mut (&mut origem).take(limite + 1), &mut f) {
        Ok(n) if n <= limite => Ok(alvo),
        feito => {
            let _ = std::fs::remove_file(&alvo);
            Err(feito.map_or_else(|e| format!("o app do Keep não leu {nome} ({e})"), |_| grande()))
        }
    }
}

/// Os nomes do que `pasta` guarda, sem os ocultos, como `keep_conversa::downloads_in` os mostra.
#[cfg(unix)]
fn nomes_em(pasta: &std::path::Path) -> Result<Vec<String>, String> {
    let lidos = std::fs::read_dir(pasta).map_err(|e| format!("o app do Keep não leu {} ({e})", pasta.display()))?;
    Ok(lidos.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| !n.starts_with('.')).collect())
}

/// As pastas que o macOS não deixa o SSH ler e o app lê por ele.
#[cfg(unix)]
fn pastas_protegidas() -> Vec<PathBuf> {
    let casa = caminhos::casa();
    ["Downloads", "Documents", "Desktop"].iter().map(|p| casa.join(p)).collect()
}

/// Quem pede veio por uma sessão do SSH: entre os ancestrais, o `sshd-session` do sistema (o `sshd` nos macOS antigos)
/// rodando como root. Um sshd que um usuário sobe é dele, não do root.
#[cfg(unix)]
fn veio_do_ssh(pid: u32) -> bool {
    #[cfg(target_os = "macos")]
    {
        let mut p = pid;
        for _ in 0..128 {
            let sshd = executavel(p).is_some_and(|e| e.as_os_str() == "/usr/libexec/sshd-session" || e.as_os_str() == "/usr/sbin/sshd");
            if sshd && crate::processos::dono(p) == Some(0) {
                return true;
            }
            match crate::processos::pai(p) {
                Some(x) if x != 0 && x != p => p = x,
                _ => return false,
            }
        }
        false
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = pid;
        false
    }
}

/// `keep ia senha decidir <id> <uma|15min|negar> <assinatura>`: a decisão tomada no celular, assinada pela chave dele,
/// entregue ao app; Err diz por que não valeu.
pub fn decidir(id: &str, decisao: &str, assinatura: &str) -> Result<(), String> {
    #[cfg(unix)]
    {
        let pedido = json!({ "decidir": id, "decisao": decisao, "assinatura": assinatura });
        let v = conversa(&socket(), &pedido, Duration::from_secs(10), servidor_do_app)?;
        if v["ok"] == true { Ok(()) } else { Err(v["erro"].as_str().unwrap_or("o app do Keep não aceitou a decisão").into()) }
    }
    #[cfg(not(unix))]
    {
        let _ = (id, decisao, assinatura);
        Err("a aprovação de cada uso de senha ainda só existe no Mac".into())
    }
}

/// Uma linha ao servidor do app e a linha que ele devolve, conferido antes que quem atende é o app.
#[cfg(unix)]
pub(crate) fn conversa(
    endereco: &std::path::Path, pedido: &Value, espera: Duration, do_app: impl Fn(u32) -> bool,
) -> Result<Value, String> {
    let mut s = keep_proto::net::connect(endereco)
        .map_err(|_| "o app do Keep não está aberto no Mac".to_string())?;
    if !keep_proto::net::peer_pid(&s).is_some_and(do_app) {
        return Err("quem atendeu não é o app do Keep".into());
    }
    let falhou = |e: std::io::Error| format!("o app do Keep não respondeu ({e})");
    s.set_read_timeout(Some(espera)).map_err(falhou)?;
    s.write_all(format!("{pedido}\n").as_bytes()).map_err(falhou)?;
    let mut linha = String::new();
    std::io::BufReader::new(&s).read_line(&mut linha).map_err(falhou)?;
    serde_json::from_str(&linha).map_err(|_| "o app do Keep não respondeu".to_string())
}

/// Quem atende é filho do app do Keep de onde este `keep` veio (`Keep.app/Contents/Resources/keep` e o executável de
/// `Keep.app/Contents/MacOS`, o `Keep`, ou o `KeepDev` dos testes): outro programa no socket não aprova nada.
#[cfg(unix)]
pub(crate) fn servidor_do_app(pid: u32) -> bool {
    #[cfg(target_os = "macos")]
    {
        let macos = std::env::current_exe()
            .and_then(|e| e.canonicalize())
            .ok()
            .and_then(|e| Some(e.parent()?.parent()?.join("MacOS")));
        let pai = crate::processos::pai(pid).and_then(executavel);
        macos.is_some() && macos.as_deref() == pai.as_deref().and_then(std::path::Path::parent)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = pid;
        false
    }
}

#[cfg(target_os = "macos")]
fn executavel(pid: u32) -> Option<PathBuf> {
    // PROC_PIDPATHINFO_MAXSIZE: o libc exporta a função, não a constante.
    let mut buf = vec![0u8; 4096];
    // SAFETY: o buffer tem o tamanho dito na chamada.
    let n = unsafe { libc::proc_pidpath(pid as i32, buf.as_mut_ptr().cast(), buf.len() as u32) };
    if n <= 0 {
        return None;
    }
    buf.truncate(n as usize);
    PathBuf::from(String::from_utf8(buf).ok()?).canonicalize().ok()
}

/// A aba cujo shell é este processo ou o ancestral mais próximo dele que é shell de uma aba, pelo keepd.
#[cfg(unix)]
fn aba_do_processo(pid: u32) -> Option<Aba> {
    let retrato = crate::daemon::listar().ok()?;
    let mut p = pid;
    for _ in 0..128 {
        if let Some(a) = retrato.abas.iter().find(|a| a.info.shell_pid == p && !a.info.finished) {
            return Some(Aba { ws: a.ws.clone(), id: a.info.id, shell: p });
        }
        p = crate::processos::pai(p).filter(|&x| x != 0 && x != p)?;
    }
    None
}

/// Um pedido esperando a pessoa: por onde a resposta (a decisão e de onde veio) chega a quem pede, e o que se
/// pergunta, para a lista do celular e para conferir a assinatura dele.
struct Pendente {
    tx: mpsc::Sender<(String, &'static str)>,
    aba: Option<Aba>,
    nome: String,
    comando: String,
    desde: Instant,
}

/// O lado do app: os pedidos esperando resposta, as permissões de 15 min e por onde se pergunta ao app.
pub(crate) struct Servidor {
    pendentes: Mutex<HashMap<String, Pendente>>,
    permissoes: Mutex<HashMap<(Aba, String), Instant>>,
    app: Mutex<Box<dyn Write + Send>>,
    espera: Duration,
    aba_de: Box<dyn Fn(u32) -> Option<Aba> + Send + Sync>,
    /// O `authorized_keys` de agora: só um aparelho pareado (e não revogado) decide pelo celular.
    chaves: Box<dyn Fn() -> String + Send + Sync>,
}

fn trava<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Um identificador de pedido que ninguém adivinha nem repete: 16 bytes do sistema, em hexadecimal.
fn novo_id() -> String {
    let mut b = [0u8; 16];
    if getrandom::fill(&mut b).is_err() {
        // Sem números do sistema, um que não se repete neste processo; a assinatura do celular cobre o pedido inteiro.
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        b[..8].copy_from_slice(&N.fetch_add(1, std::sync::atomic::Ordering::Relaxed).to_be_bytes());
        b[8..].copy_from_slice(&(std::process::id() as u64).to_be_bytes());
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// O `authorized_keys` em que o pareamento grava os aparelhos (`keep host parear`): `KEEP_AUTHORIZED_KEYS` nos testes.
fn authorized_keys() -> String {
    let arquivo = std::env::var_os("KEEP_AUTHORIZED_KEYS")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| caminhos::casa().join(".ssh/authorized_keys"));
    std::fs::read_to_string(arquivo).unwrap_or_default()
}

/// O ponto público (P-256, `04 || x || y`) de cada aparelho pareado: as linhas `ecdsa-sha2-nistp256` que o pareamento
/// marcou `keep-aparelho:`. Qualquer outra linha é da pessoa e não decide nada.
fn aparelhos(authorized_keys: &str) -> Vec<Vec<u8>> {
    use base64::Engine;
    let campo = |b: &mut &[u8]| -> Option<Vec<u8>> {
        let n = u32::from_be_bytes(b.get(..4)?.try_into().ok()?) as usize;
        let v = b.get(4..4 + n)?.to_vec();
        *b = &b[4 + n..];
        Some(v)
    };
    authorized_keys
        .lines()
        .filter_map(|l| {
            let em = l.find(" keep-aparelho:")?;
            let palavras: Vec<&str> = l[..em].split_whitespace().collect();
            let [.., "ecdsa-sha2-nistp256", b64] = palavras.as_slice() else { return None };
            let blob = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
            let mut b = blob.as_slice();
            let (tipo, curva, ponto) = (campo(&mut b)?, campo(&mut b)?, campo(&mut b)?);
            (tipo == b"ecdsa-sha2-nistp256" && curva == b"nistp256" && ponto.len() == 65 && ponto[0] == 4).then_some(ponto)
        })
        .collect()
}

/// Se `der` é a assinatura ECDSA P-256 com SHA-256 de `mensagem` pela chave de ponto público `ponto`, pelo
/// Security.framework do Mac.
#[cfg(target_os = "macos")]
fn confere(ponto: &[u8], mensagem: &[u8], der: &[u8]) -> bool {
    use core_foundation::base::TCFType;
    use core_foundation::data::CFData;
    use core_foundation::dictionary::CFDictionary;
    use core_foundation::string::CFString;
    use security_framework::key::{Algorithm, SecKey};
    use security_framework_sys::item::{kSecAttrKeyClass, kSecAttrKeyClassPublic, kSecAttrKeyType, kSecAttrKeyTypeECSECPrimeRandom};
    // SAFETY: constantes do Security.framework, que vivem enquanto o processo.
    let s = |c| unsafe { CFString::wrap_under_get_rule(c) };
    let atributos = CFDictionary::from_CFType_pairs(&[
        (s(unsafe { kSecAttrKeyType }), s(unsafe { kSecAttrKeyTypeECSECPrimeRandom })),
        (s(unsafe { kSecAttrKeyClass }), s(unsafe { kSecAttrKeyClassPublic })),
    ]);
    let dados = CFData::from_buffer(ponto);
    let mut erro = std::ptr::null_mut();
    // SAFETY: dados e atributos vivem durante a chamada; a chave volta com uma referência nossa, ou nula com o erro.
    let chave = unsafe {
        security_framework_sys::key::SecKeyCreateWithData(dados.as_concrete_TypeRef(), atributos.as_concrete_TypeRef(), &mut erro)
    };
    if chave.is_null() {
        if !erro.is_null() {
            // SAFETY: o erro veio com uma referência nossa.
            drop(unsafe { core_foundation::error::CFError::wrap_under_create_rule(erro) });
        }
        return false;
    }
    // SAFETY: a chave veio com uma referência nossa.
    let chave = unsafe { SecKey::wrap_under_create_rule(chave) };
    chave.verify_signature(Algorithm::ECDSASignatureMessageX962SHA256, mensagem, der).unwrap_or(false)
}

#[cfg(not(target_os = "macos"))]
fn confere(_: &[u8], _: &[u8], _: &[u8]) -> bool {
    false
}

impl Servidor {
    pub(crate) fn novo(
        espera: Duration, aba_de: impl Fn(u32) -> Option<Aba> + Send + Sync + 'static, app: impl Write + Send + 'static,
    ) -> Self {
        Servidor {
            pendentes: Mutex::default(),
            permissoes: Mutex::default(),
            app: Mutex::new(Box::new(app)),
            espera,
            aba_de: Box::new(aba_de),
            chaves: Box::new(authorized_keys),
        }
    }

    /// Outro `authorized_keys` que o da casa (os testes).
    #[cfg(test)]
    pub(crate) fn com_chaves(mut self, chaves: impl Fn() -> String + Send + Sync + 'static) -> Self {
        self.chaves = Box::new(chaves);
        self
    }

    fn ao_app(&self, v: Value) {
        let mut app = trava(&self.app);
        let _ = app.write_all(format!("{v}\n").as_bytes()).and_then(|()| app.flush());
    }

    /// Atende cada conexão numa thread própria: um pedido esperando a pessoa não segura os outros.
    #[cfg(unix)]
    pub(crate) fn aceitar(self: std::sync::Arc<Self>, escuta: std::os::unix::net::UnixListener) {
        for s in escuta.incoming().flatten() {
            let servidor = self.clone();
            std::thread::spawn(move || servidor.atender(s));
        }
    }

    #[cfg(unix)]
    fn atender(&self, mut s: std::os::unix::net::UnixStream) {
        let quem = keep_proto::net::peer_pid(&s);
        let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
        let mut linha = String::new();
        if std::io::BufReader::new(&s).read_line(&mut linha).is_err() {
            return;
        }
        let pedido: Value = serde_json::from_str(&linha).unwrap_or_default();
        let resposta = if pedido["listar"] == true {
            json!({ "pedidos": self.listar() })
        } else if let (Some(id), Some(decisao), Some(assinatura)) =
            (pedido["decidir"].as_str(), pedido["decisao"].as_str(), pedido["assinatura"].as_str())
        {
            match self.do_celular(id, decisao, assinatura) {
                Ok(()) => json!({ "ok": true }),
                Err(e) => json!({ "ok": false, "erro": e }),
            }
        } else if let (Some(nome), Some(comando)) = (pedido["senha"].as_str(), pedido["comando"].as_str()) {
            // Só o pedido de uso pergunta ao keepd de que aba vem: a lista do celular passa aqui a cada 3 s.
            let aba = quem.and_then(|p| (self.aba_de)(p));
            let (decisao, como, origem) = self.decidir(aba.as_ref(), nome, comando);
            registrar(aba.as_ref(), nome, comando, como, origem);
            json!({ "decisao": decisao })
        } else if let (Some(caminho), Some(limite)) = (pedido["copiar"].as_str(), pedido["limite"].as_u64()) {
            let feita = if quem.is_some_and(veio_do_ssh) {
                copia(std::path::Path::new(caminho), limite, &pastas_protegidas(), &std::env::temp_dir())
            } else {
                Err("só quem vem pelo SSH pede ao app do Keep a cópia de um arquivo".into())
            };
            match feita {
                Ok(c) => json!({ "copia": c }),
                Err(e) => json!({ "erro": e }),
            }
        } else if let Some(chave) = pedido["excluir"].as_str() {
            if quem.is_some_and(veio_do_ssh) {
                excluir_aqui(chave, pedido["seco"] == true, pedido["ultima"] == true)
            } else {
                json!({ "erro": "só quem vem pelo SSH pede ao app do Keep que exclua uma conta" })
            }
        } else if pedido["downloads"] == true {
            let lidos = if quem.is_some_and(veio_do_ssh) {
                nomes_em(&caminhos::casa().join("Downloads"))
            } else {
                Err("só quem vem pelo SSH pede ao app do Keep a lista dos Downloads".into())
            };
            match lidos {
                Ok(n) => json!({ "nomes": n }),
                Err(e) => json!({ "erro": e }),
            }
        } else {
            return;
        };
        let _ = s.write_all(format!("{resposta}\n").as_bytes());
    }

    /// Os pedidos esperando, do mais antigo ao mais novo: o que o celular mostra e assina.
    fn listar(&self) -> Vec<Value> {
        let pendentes = trava(&self.pendentes);
        let mut lista: Vec<(&String, &Pendente)> = pendentes.iter().collect();
        lista.sort_by_key(|(id, p)| (p.desde, (*id).clone()));
        lista
            .into_iter()
            .map(|(id, p)| {
                json!({
                    "id": id,
                    "workspace": p.aba.as_ref().map(|a| a.ws.as_str()),
                    "aba": p.aba.as_ref().map(|a| a.id),
                    "senha": p.nome,
                    "comando": p.comando,
                })
            })
            .collect()
    }

    /// Entrega `decisao` (de `origem`) ao pedido `id` e o tira da lista: false quando ele já saiu (respondido ou
    /// vencido). Tudo debaixo da trava, para que quem vence o prazo no mesmo instante ainda ache a resposta.
    fn responder(&self, id: &str, decisao: &str, origem: &'static str) -> bool {
        let mut pendentes = trava(&self.pendentes);
        match pendentes.remove(id) {
            Some(p) => {
                let _ = p.tx.send((decisao.to_string(), origem));
                true
            }
            None => false,
        }
    }

    /// A decisão do celular: vale só para um pedido ainda esperando, com a assinatura de um aparelho pareado sobre
    /// esse pedido e essa decisão.
    fn do_celular(&self, id: &str, decisao: &str, assinatura: &str) -> Result<(), String> {
        use base64::Engine;
        if !matches!(decisao, "uma" | "15min" | "negar") {
            return Err(format!("“{decisao}” não é uma decisão (uma, 15min ou negar)"));
        }
        let mensagem = {
            let pendentes = trava(&self.pendentes);
            let p = pendentes.get(id).ok_or(JA_FOI)?;
            let (ws, aba) = (p.aba.as_ref().map(|a| a.ws.as_str()), p.aba.as_ref().map(|a| a.id));
            keep_proto::senha::mensagem_da_decisao(id, decisao, ws, aba, &p.nome, &p.comando)
        };
        let der = base64::engine::general_purpose::STANDARD.decode(assinatura).map_err(|_| "a assinatura não veio em base64")?;
        if !aparelhos(&(self.chaves)()).iter().any(|ponto| confere(ponto, &mensagem, &der)) {
            return Err("a assinatura não é de um aparelho pareado com este Mac: a decisão não vale".into());
        }
        if self.responder(id, decisao, CELULAR) { Ok(()) } else { Err(JA_FOI.into()) }
    }

    /// A decisão (`PERMITIDO`, `NEGADO`, `SEM_RESPOSTA`), como se chegou a ela e de onde veio a resposta, para o
    /// registro.
    fn decidir(&self, aba: Option<&Aba>, nome: &str, comando: &str) -> (&'static str, &'static str, Option<&'static str>) {
        let chave = aba.map(|a| (a.clone(), nome.to_string()));
        if let Some(chave) = &chave {
            let mut permissoes = trava(&self.permissoes);
            permissoes.retain(|_, ate| *ate > Instant::now());
            if permissoes.contains_key(chave) {
                return (PERMITIDO, "permitido (15 min em vigor)", None);
            }
        }
        let id = novo_id();
        let (tx, rx) = mpsc::channel();
        let pendente = Pendente { tx, aba: aba.cloned(), nome: nome.into(), comando: comando.into(), desde: Instant::now() };
        trava(&self.pendentes).insert(id.clone(), pendente);
        let (ws, numero) = (aba.map(|a| a.ws.as_str()), aba.map(|a| a.id));
        self.ao_app(json!({ "id": id, "workspace": ws, "aba": numero, "senha": nome, "comando": comando }));
        let resposta = rx.recv_timeout(self.espera).ok().or_else(|| {
            // Venceu: o pedido sai da lista; se uma resposta o tirou no mesmo instante, ela já está no canal.
            let saiu = trava(&self.pendentes).remove(&id).is_some();
            if saiu { None } else { rx.try_recv().ok() }
        });
        let Some((decisao, origem)) = resposta else {
            self.ao_app(json!({ "fechar": id }));
            return (SEM_RESPOSTA, "sem resposta", None);
        };
        if origem == CELULAR {
            // Respondido no celular: a janela do Mac sai.
            self.ao_app(json!({ "fechar": id }));
        }
        let (decisao, como) = match decisao.as_str() {
            "uma" => (PERMITIDO, "permitido uma vez"),
            "15min" => match chave {
                Some(chave) => {
                    trava(&self.permissoes).insert(chave, Instant::now() + QUINZE_MIN);
                    (PERMITIDO, "permitido por 15 min")
                }
                // Fora das abas do Keep não há a quem dar os 15 min.
                None => (PERMITIDO, "permitido uma vez"),
            },
            _ => (NEGADO, "negado"),
        };
        (decisao, como, Some(origem))
    }

    /// As respostas do app, uma por linha, até a entrada fechar. A de um pedido que já saiu não vale.
    pub(crate) fn respostas(&self, entrada: impl BufRead) {
        for linha in entrada.lines().map_while(Result::ok) {
            let v: Value = serde_json::from_str(&linha).unwrap_or_default();
            let (Some(id), Some(decisao)) = (v["id"].as_str(), v["decisao"].as_str()) else { continue };
            self.responder(id, decisao, MAC);
        }
    }
}

fn registrar(aba: Option<&Aba>, nome: &str, comando: &str, decisao: &str, origem: Option<&str>) {
    let linha = json!({
        "quando": chrono::Local::now().format("%d/%m/%Y %H:%M:%S").to_string(),
        "workspace": aba.map(|a| a.ws.as_str()),
        "aba": aba.map(|a| a.id),
        "senha": nome,
        "comando": comando,
        "decisao": decisao,
        "origem": origem,
    });
    let arq = registro();
    let _ = std::fs::create_dir_all(arq.parent().unwrap_or(&arq));
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&arq) {
        let _ = f.write_all(format!("{linha}\n").as_bytes());
    }
}

/// `keep ia senha aprovar`: só o app do Keep o sobe, e ele vive enquanto a entrada (o app) estiver aberta.
pub fn servir() -> i32 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let endereco = socket();
        let _ = std::fs::create_dir_all(endereco.parent().unwrap_or(&endereco));
        // O último a subir atende: o socket de um app que saiu sem apagá-lo não segura o novo.
        // shortcut: um KeepDev aberto sem casa de teste (KEEP_AI_USAGE_HOME) toma o socket do Keep, cujas abas passam a
        // ouvir «não é o app do Keep» até ele reabrir; separar o socket por app se isso pegar alguém.
        let _ = std::fs::remove_file(&endereco);
        let escuta = match std::os::unix::net::UnixListener::bind(&endereco) {
            Ok(e) => e,
            Err(e) => {
                eprintln!("keep ia senha aprovar: {}: {e}", endereco.display());
                return 1;
            }
        };
        let _ = std::fs::set_permissions(&endereco, std::fs::Permissions::from_mode(0o600));
        let servidor = std::sync::Arc::new(Servidor::novo(ESPERA, aba_do_processo, std::io::stdout()));
        let atende = servidor.clone();
        std::thread::spawn(move || atende.aceitar(escuta));
        servidor.respostas(std::io::stdin().lock());
        0
    }
    #[cfg(not(unix))]
    {
        eprintln!("keep ia senha aprovar: só no Mac");
        1
    }
}

#[cfg(all(test, unix))]
mod testes {
    /// A lista dos Downloads que o app dá ao SSH: os arquivos e as pastas, sem os ocultos (o `.DS_Store` do Finder).
    #[test]
    fn os_nomes_dos_downloads_sem_os_ocultos() {
        let pasta = std::env::temp_dir().join(format!("keep-nomes-teste-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(pasta.join("pasta")).unwrap();
        std::fs::write(pasta.join("a.pdf"), b"x").unwrap();
        std::fs::write(pasta.join(".DS_Store"), b"x").unwrap();
        let mut nomes = super::nomes_em(&pasta).unwrap();
        nomes.sort();
        assert_eq!(nomes, ["a.pdf", "pasta"]);
        assert!(super::nomes_em(&pasta.join("nao-ha")).is_err());
        std::fs::remove_dir_all(&pasta).unwrap();
    }

    /// A exclusão de uma conta pelo app vale só para quem veio pelo SSH: daqui, um teste sem o sshd entre os ancestrais,
    /// o app recusa, sem rodar nada.
    #[test]
    fn a_exclusao_pelo_app_so_para_quem_vem_pelo_ssh() {
        let pasta = std::env::temp_dir().join(format!("keep-excluir-teste-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(&pasta).unwrap();
        let sock = pasta.join("s.sock");
        let escuta = std::os::unix::net::UnixListener::bind(&sock).unwrap();
        let servidor = std::sync::Arc::new(super::Servidor::novo(super::ESPERA, |_| None, std::io::sink()));
        std::thread::spawn(move || servidor.aceitar(escuta));
        let pedido = serde_json::json!({ "excluir": "claude:a", "seco": true, "ultima": false });
        let v = super::conversa(&sock, &pedido, std::time::Duration::from_secs(20), |_| true).unwrap();
        assert!(v["erro"].as_str().is_some_and(|e| e.contains("SSH")), "{v}");
        let _ = std::fs::remove_dir_all(&pasta);
    }

    /// O arquivo de uma pasta que o macOS não deixa o SSH ler (aqui, uma que faz o papel dos Downloads) sai inteiro numa
    /// cópia só do usuário; o de fora dessas pastas, mesmo por um atalho de dentro delas, e o que passa do limite, não.
    #[test]
    fn a_copia_so_sai_das_pastas_protegidas() {
        use std::os::unix::fs::PermissionsExt;
        let raiz = std::env::temp_dir().join(format!("keep-copia-teste-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz);
        let (downloads, fora, destino) = (raiz.join("Downloads"), raiz.join("fora"), raiz.join("tmp"));
        for p in [&downloads, &fora, &destino] {
            std::fs::create_dir_all(p).unwrap();
        }
        std::fs::write(downloads.join("nota.pdf"), b"%PDF-1.4 teste").unwrap();
        std::fs::write(fora.join("outro"), b"x").unwrap();
        std::os::unix::fs::symlink(fora.join("outro"), downloads.join("atalho")).unwrap();
        let pastas = vec![downloads.clone()];

        let c = super::copia(&downloads.join("nota.pdf"), 1 << 20, &pastas, &destino).unwrap();
        assert!(c.starts_with(&destino));
        assert_eq!(std::fs::read(&c).unwrap(), b"%PDF-1.4 teste");
        assert_eq!(std::fs::metadata(&c).unwrap().permissions().mode() & 0o777, 0o600);

        assert!(super::copia(&fora.join("outro"), 1 << 20, &pastas, &destino).is_err());
        assert!(super::copia(&downloads.join("atalho"), 1 << 20, &pastas, &destino).is_err());
        assert!(super::copia(&downloads.join("nota.pdf"), 3, &pastas, &destino).is_err());
        assert_eq!(std::fs::read_dir(&destino).unwrap().count(), 1, "só a primeira cópia ficou");
        let _ = std::fs::remove_dir_all(&raiz);
    }
}
