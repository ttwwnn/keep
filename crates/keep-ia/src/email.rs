//! `keep ia email`: as contas de e-mail que a pessoa cadastra no Keep (o botão "E-mail" do topo da janela, ao lado da
//! Senha) para a IA enviar quando precisar, sem que ela tenha de intervir (pedido de 05/12/2026).
//!
//! Cada conta tem um nome (o rótulo), o remetente, o servidor SMTP e o usuário; a senha (a de aplicativo) é um item
//! próprio no Chaveiro do macOS ou no Gerenciador de Credenciais do Windows, `Keep: e-mail para a IA (<nome>)`, e só
//! existe ali e na memória do processo que envia. O resto, sem segredo, fica em `~/.claude/keep/emails/contas.json`
//! (0600), que a IA presa à pasta do workspace (`confinar`) alcança, como o Chaveiro.
//!
//! A autorização é da pessoa, dada na folha, e quem a confere é este módulo, a cada envio, nunca o modelo: cada conta
//! tem os destinatários permitidos (endereços e domínios; o próprio endereço da conta sempre), ou "qualquer
//! destinatário", desligado por padrão; limites por hora e por dia (o que saiu para o servidor, enviado ou não) e de
//! tamanho; TLS obrigatório (STARTTLS ou desde o primeiro byte), com o certificado conferido pelo sistema; nada de
//! controle em cabeçalho; anexo de lugar de segredo recusado. Tudo o que se tentou fica em
//! `~/.claude/keep/emails/enviados.jsonl` (0600), sem o corpo nem os anexos.
//!
//! ```text
//! keep ia email [contas]                     as contas (nunca a senha), a regra, os limites e o uso; os provedores
//! keep ia email enviados [--n N]             as últimas tentativas do registro, a mais nova primeiro
//! keep ia email guardar [--editar NOME]      a conta em JSON pela entrada padrão, com a senha ("senha"; vazia, ao
//!                                            editar, mantém a guardada); nunca pela linha de comando
//! keep ia email apagar|padrao|ligar|desligar --conta NOME
//! keep ia email testar --conta NOME          uma mensagem de teste para o próprio endereço da conta
//! keep ia email enviar [--conta NOME] --para A[,B] [--cc C] [--assunto S] [--anexo CAMINHO]… [--html]
//!                                            o corpo pela entrada padrão; responde se foi, o id e quem o servidor
//!                                            aceitou e recusou
//! ```

use std::collections::BTreeMap;
use std::io::{IsTerminal, Read, Write};
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use lettre::Address;
use lettre::message::header::ContentType;
use lettre::message::{Attachment, Mailbox, Message, MultiPart, SinglePart};
use lettre::transport::smtp::authentication::{Credentials, Mechanism};
use lettre::transport::smtp::client::{Certificate, SmtpConnection, TlsParameters};
use lettre::transport::smtp::commands::{Data, Mail, Rcpt};
use lettre::transport::smtp::extension::{ClientId, Extension, MailBodyParameter, MailParameter};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::caminhos;
use crate::senha::cofre;

/// O começo do nome do item de cada conta no cofre do sistema.
const SERVICO: &str = "Keep: e-mail para a IA";
const NOME_MAX: usize = 80;
/// A senha cabe na linha do `security -i` (até 4032 bytes, com o JSON em hexadecimal): mais longa, ela iria como
/// argumento do `security`, visível no `ps`.
const SENHA_MAX: usize = 512;
const POR_HORA: u32 = 30;
const POR_DIA: u32 = 100;
const TAMANHO_MB: u32 = 10;
/// Destinatários numa mensagem, somados os do Para e do Cc.
const MAX_DESTINATARIOS: usize = 50;
const ASSUNTO_MAX: usize = 250;
/// Conexão e cada leitura ou escrita com o servidor.
const PRAZO: Duration = Duration::from_secs(30);
/// Passado disto, o registro vira `enviados.1.jsonl` (o anterior sai) e recomeça.
const REGISTRO_MAX: u64 = 5 << 20;
const ULTIMOS: usize = 20;
const SEM_CONTA: &str =
    "não há conta de e-mail cadastrada: a pessoa cadastra uma no botão E-mail (o envelope) do topo do Keep";
const COMO_LIBERAR: &str = "quem libera é a pessoa, na folha E-mail do Keep (os destinatários permitidos da conta, ou \
                            “Permitir qualquer destinatário”); não peça no chat";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Seguranca {
    /// Começa às claras e passa a TLS antes do login (a porta 587).
    Starttls,
    /// TLS desde o primeiro byte (a porta 465).
    Tls,
}

/// Uma conta de envio, sem a senha.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Conta {
    pub nome: String,
    pub endereco: String,
    #[serde(default)]
    pub exibicao: String,
    pub servidor: String,
    pub porta: u16,
    pub seguranca: Seguranca,
    pub usuario: String,
    /// Endereços (`a@example.com`) e domínios (`@example.com`), em minúsculas, além do próprio endereço.
    #[serde(default)]
    pub permitidos: Vec<String>,
    /// "Permitir qualquer destinatário".
    #[serde(default)]
    pub qualquer: bool,
    #[serde(default = "por_hora")]
    pub por_hora: u32,
    #[serde(default = "por_dia")]
    pub por_dia: u32,
    #[serde(default = "tamanho_mb")]
    pub tamanho_mb: u32,
    #[serde(default = "sim")]
    pub ligada: bool,
    #[serde(default)]
    pub desde: String,
}

fn por_hora() -> u32 {
    POR_HORA
}
fn por_dia() -> u32 {
    POR_DIA
}
fn tamanho_mb() -> u32 {
    TAMANHO_MB
}
fn sim() -> bool {
    true
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Cadastro {
    #[serde(default)]
    padrao: String,
    #[serde(default)]
    contas: Vec<Conta>,
}

/// Os servidores que a folha preenche sozinha, pelo domínio do endereço ou pela escolha da pessoa.
struct Provedor {
    id: &'static str,
    nome: &'static str,
    servidor: &'static str,
    porta: u16,
    seguranca: Seguranca,
    dominios: &'static [&'static str],
    dica: &'static str,
}

const PROVEDORES: [Provedor; 4] = [
    Provedor {
        id: "gmail",
        nome: "Gmail / Google Workspace",
        servidor: "smtp.gmail.com",
        porta: 587,
        seguranca: Seguranca::Starttls,
        dominios: &["gmail.com", "googlemail.com"],
        dica: "Use uma senha de app (myaccount.google.com/apppasswords), que pede a verificação em duas etapas ligada; \
               a senha da conta não entra.",
    },
    Provedor {
        id: "outlook",
        nome: "Outlook / Microsoft 365",
        servidor: "smtp.office365.com",
        porta: 587,
        seguranca: Seguranca::Starttls,
        dominios: &["outlook.com", "hotmail.com", "live.com", "msn.com", "outlook.com.br", "hotmail.com.br"],
        dica: "A Microsoft não aceita mais senha (nem senha de app) no SMTP do Outlook.com, e no Microsoft 365 só com o \
               SMTP AUTH liberado pelo administrador; o Keep não faz o login OAuth que ela pede.",
    },
    Provedor {
        id: "icloud",
        nome: "iCloud",
        servidor: "smtp.mail.me.com",
        porta: 587,
        seguranca: Seguranca::Starttls,
        dominios: &["icloud.com", "me.com", "mac.com"],
        dica: "Use uma senha específica de app (account.apple.com, Início de Sessão e Segurança); o usuário é o \
               endereço inteiro.",
    },
    Provedor {
        id: "yahoo",
        nome: "Yahoo",
        servidor: "smtp.mail.yahoo.com",
        porta: 465,
        seguranca: Seguranca::Tls,
        dominios: &["yahoo.com", "yahoo.com.br", "ymail.com", "rocketmail.com"],
        dica: "Use uma senha de app (Segurança da conta, no login.yahoo.com).",
    },
];

fn provedores() -> Value {
    Value::Array(
        PROVEDORES
            .iter()
            .map(|p| {
                json!({
                    "id": p.id, "nome": p.nome, "servidor": p.servidor, "porta": p.porta,
                    "seguranca": p.seguranca, "dominios": p.dominios, "dica": p.dica,
                })
            })
            .collect(),
    )
}

fn pasta() -> PathBuf {
    caminhos::claude().join("keep").join("emails")
}

fn arquivo() -> PathBuf {
    pasta().join("contas.json")
}

fn registro() -> PathBuf {
    pasta().join("enviados.jsonl")
}

fn usos_arquivo() -> PathBuf {
    pasta().join("limites.json")
}

/// O item do cofre do sistema da senha desta conta.
fn servico(nome: &str) -> String {
    format!("{SERVICO} ({nome})")
}

fn agora_curto() -> String {
    chrono::Local::now().format("%d/%m %H:%M").to_string()
}

fn ler() -> Result<Cadastro, String> {
    match caminhos::ler_texto_ate(&arquivo(), caminhos::LEITURA_MAXIMA) {
        Ok(texto) => serde_json::from_str(&texto).map_err(|e| format!("{} não se lê: {e}", arquivo().display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Cadastro::default()),
        Err(e) => Err(format!("{} não se lê: {e}", arquivo().display())),
    }
}

fn grava(c: &Cadastro) -> Result<(), String> {
    let texto = serde_json::to_vec_pretty(c).map_err(|e| e.to_string())?;
    caminhos::grava_privado(&arquivo(), &texto).map_err(|e| format!("não gravei {}: {e}", arquivo().display()))
}

/// Onde está a conta deste nome, sem diferença de maiúsculas.
fn posicao(contas: &[Conta], nome: &str) -> Option<usize> {
    let nome = nome.trim().to_lowercase();
    contas.iter().position(|c| c.nome.to_lowercase() == nome)
}

fn nomes(contas: &[Conta]) -> String {
    contas.iter().map(|c| format!("“{}”", c.nome)).collect::<Vec<_>>().join(", ")
}

/// A conta pedida: a do nome; sem nome, a padrão, ou a única.
fn escolher<'a>(c: &'a Cadastro, nome: Option<&str>) -> Result<&'a Conta, String> {
    if c.contas.is_empty() {
        return Err(SEM_CONTA.into());
    }
    let i = match nome {
        Some(n) => posicao(&c.contas, n).ok_or_else(|| format!("não há conta “{n}”; as cadastradas: {}", nomes(&c.contas)))?,
        None => match posicao(&c.contas, &c.padrao) {
            Some(i) => i,
            None if c.contas.len() == 1 => 0,
            None => return Err(format!("há {} contas e nenhuma padrão: diga qual com --conta: {}", c.contas.len(), nomes(&c.contas))),
        },
    };
    Ok(&c.contas[i])
}

// ---- o que entra: nomes, endereços, cabeçalhos ----

/// Um texto que vai para um cabeçalho da mensagem (o assunto, um nome) ou para a linha do `security -i` (o nome da
/// conta): sem CR, LF nem outro controle — com eles, um "assunto" acrescentaria cabeçalhos (um `Bcc:`) ou começaria o
/// corpo — e sem os separadores de linha do Unicode.
fn sem_controle(campo: &str, texto: &str, max: usize) -> Result<String, String> {
    if texto.chars().any(|c| c.is_control() || c == '\u{2028}' || c == '\u{2029}') {
        return Err(format!("{campo} com quebra de linha ou caractere de controle: recusado"));
    }
    if texto.chars().count() > max {
        return Err(format!("{campo} longo demais (até {max} caracteres)"));
    }
    Ok(texto.trim().to_string())
}

/// O nome da conta: obrigatório, e sem o que não cabe entre as aspas da linha do `security -i` (aspas duplas, barra
/// invertida), como o nome de uma senha (`senha.rs`).
fn rotulo(nome: &str) -> Result<String, String> {
    let nome = sem_controle("o nome da conta", nome, NOME_MAX)?;
    if nome.is_empty() {
        return Err("dê um nome à conta (o rótulo que a IA usa em --conta)".into());
    }
    if nome.contains('"') || nome.contains('\\') {
        return Err("o nome da conta não pode ter aspas duplas nem barra invertida".into());
    }
    Ok(nome)
}

/// Um endereço de e-mail como o Keep aceita: ASCII (um domínio com acento vai em punycode), sem espaço nem controle,
/// e o que o lettre lê como endereço.
fn endereco(texto: &str) -> Result<Address, String> {
    let t = texto.trim_matches(' ');
    let mostra: String = t.chars().filter(|c| !c.is_control()).take(80).collect();
    if texto.chars().any(char::is_control) {
        return Err(format!("“{mostra}”: endereço com quebra de linha ou caractere de controle: recusado"));
    }
    if t.is_empty() || t.len() > 254 || !t.is_ascii() || t.contains(' ') {
        return Err(format!("“{mostra}” não é um endereço de e-mail"));
    }
    t.parse::<Address>().map_err(|_| format!("“{mostra}” não é um endereço de e-mail"))
}

/// Um domínio: letras, algarismos, pontos e hífens, com um ponto pelo menos.
fn dominio(texto: &str) -> Option<String> {
    let d = texto.trim().trim_start_matches('@').to_ascii_lowercase();
    let ok = d.contains('.')
        && d.len() <= 253
        && d.split('.').all(|p| !p.is_empty() && !p.starts_with('-') && !p.ends_with('-'))
        && d.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    ok.then_some(d)
}

/// A lista dos permitidos como fica guardada: endereços e `@domínio`, em minúsculas, sem repetir.
fn permitidos(lista: &[String]) -> Result<Vec<String>, String> {
    let mut v: Vec<String> = Vec::new();
    for item in lista.iter().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let norma = if item.contains('@') && !item.starts_with('@') {
            endereco(item)?.to_string().to_ascii_lowercase()
        } else {
            format!("@{}", dominio(item).ok_or_else(|| format!("“{item}” não é endereço nem domínio"))?)
        };
        if !v.contains(&norma) {
            v.push(norma);
        }
    }
    if v.len() > 500 {
        return Err("lista de permitidos longa demais (até 500)".into());
    }
    Ok(v)
}

fn servidor(texto: &str) -> Result<String, String> {
    let s = texto.trim().to_ascii_lowercase();
    let ok = !s.is_empty()
        && s.len() <= 253
        && !s.starts_with(['-', '.'])
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    if ok { Ok(s) } else { Err(format!("“{}” não é um nome de servidor", texto.trim())) }
}

/// A conta como fica guardada: cada campo conferido. Vale ao guardar e de novo a cada envio, porque o arquivo mora
/// numa pasta que outros programas gravam.
fn validar(mut c: Conta) -> Result<Conta, String> {
    c.nome = rotulo(&c.nome)?;
    c.endereco = endereco(&c.endereco)?.to_string();
    c.exibicao = sem_controle("o nome de exibição", &c.exibicao, NOME_MAX)?;
    c.servidor = servidor(&c.servidor)?;
    if c.porta == 0 {
        return Err("diga a porta do servidor (587 com STARTTLS, 465 com TLS)".into());
    }
    c.usuario = sem_controle("o usuário", &c.usuario, 254)?;
    if c.usuario.is_empty() {
        return Err("diga o usuário do servidor (quase sempre o endereço)".into());
    }
    c.permitidos = permitidos(&c.permitidos)?;
    for (campo, valor, max) in [("por hora", c.por_hora, 500), ("por dia", c.por_dia, 5000), ("MB por mensagem", c.tamanho_mb, 50)] {
        if valor == 0 || valor > max {
            return Err(format!("o limite {campo} vai de 1 a {max}"));
        }
    }
    Ok(c)
}

/// Se a regra da conta deixa mandar para `a`: o próprio endereço, um da lista, um de um domínio da lista, ou qualquer
/// um quando a pessoa ligou "Permitir qualquer destinatário".
fn permitido(c: &Conta, a: &str) -> bool {
    let a = a.to_ascii_lowercase();
    if c.qualquer || a == c.endereco.to_ascii_lowercase() {
        return true;
    }
    let dominio = a.rsplit_once('@').map(|(_, d)| d).unwrap_or_default();
    c.permitidos.iter().any(|p| match p.strip_prefix('@') {
        Some(d) => d == dominio,
        None => *p == a,
    })
}

// ---- anexos ----

/// Por que um arquivo nunca sai como anexo: um lugar de segredo — o Chaveiro, as chaves do SSH e do GPG, os logins
/// das nuvens e das IAs (as pastas que o confinamento fecha à IA presa, `contas/` e `presas/` da `~/.claude`), o
/// estado do Keep —, ou um nome de segredo em qualquer pasta (`.env`, credenciais, chaves privadas). O caminho já vem
/// sem links (`canonicalize`), e a comparação ignora maiúsculas, como o APFS e o NTFS.
fn segredo(real: &Path) -> Option<&'static str> {
    let minusc = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    let casa = caminhos::casa();
    let casa = minusc(&caminhos::sem_prefixo(std::fs::canonicalize(&casa).unwrap_or(casa)));
    let real = minusc(&caminhos::sem_prefixo(real.to_path_buf()));
    const PASTAS: [(&str, &str); 19] = [
        ("library/keychains", "é o Chaveiro"),
        (".ssh", "são as chaves do SSH"),
        (".gnupg", "são as chaves do GPG"),
        (".password-store", "é um cofre de senhas"),
        (".aws", "é o login da AWS"),
        (".azure", "é o login da Azure"),
        (".config/gcloud", "é o login do Google Cloud"),
        (".config/gh", "é o login do GitHub"),
        (".kube", "é o acesso ao Kubernetes"),
        (".docker", "é o login do Docker"),
        (".claude/contas", "são os logins das contas de IA"),
        (".claude/presas", "são as configurações das IAs presas"),
        (".claude/keep", "é o cadastro do Keep"),
        (".codex-contas", "são os logins das contas do GPT"),
        ("appdata/roaming/microsoft/credentials", "é o Gerenciador de Credenciais"),
        ("appdata/local/microsoft/credentials", "é o Gerenciador de Credenciais"),
        ("appdata/roaming/microsoft/protect", "são as chaves do Windows"),
        ("library/application support/keep", "é o estado do Keep"),
        ("appdata/roaming/keep", "é o estado do Keep"),
    ];
    for (sub, por) in PASTAS {
        if real.starts_with(casa.join(sub)) {
            return Some(por);
        }
    }
    const ARQUIVOS: [&str; 10] = [
        ".claude.json",
        ".claude/.credentials.json",
        ".codex/auth.json",
        ".netrc",
        ".git-credentials",
        ".npmrc",
        ".pypirc",
        ".pgpass",
        ".my.cnf",
        ".config/keep/hosts.json",
    ];
    if ARQUIVOS.iter().any(|a| real == casa.join(a)) {
        return Some("é um arquivo de login");
    }
    if real.components().any(|c| c.as_os_str() == "keychains") {
        return Some("é um Chaveiro");
    }
    let nome = real.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = real.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
    if nome == ".env" || nome.starts_with(".env.") {
        return Some("é um .env, que guarda segredos");
    }
    if matches!(nome.as_str(), "credentials" | "credentials.json" | ".credentials.json" | "auth.json")
        || nome.starts_with("client_secret")
    {
        return Some("é um arquivo de credenciais");
    }
    if matches!(nome.as_str(), "id_rsa" | "id_dsa" | "id_ecdsa" | "id_ed25519" | "id_ecdsa_sk" | "id_ed25519_sk")
        || matches!(
            ext.as_str(),
            "p12" | "pfx" | "ppk" | "jks" | "keystore" | "kdbx" | "keychain" | "keychain-db"
        )
    {
        return Some("é uma chave privada ou um cofre");
    }
    None
}

struct Anexo {
    nome: String,
    dados: Vec<u8>,
}

/// O tipo de um anexo pela extensão; o resto vai como `application/octet-stream`.
fn tipo_do(nome: &str) -> ContentType {
    let ext = Path::new(nome).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let mime = match ext.as_str() {
        "pdf" => "application/pdf",
        "txt" | "log" | "md" => "text/plain; charset=utf-8",
        "csv" => "text/csv; charset=utf-8",
        "html" | "htm" => "text/html; charset=utf-8",
        "json" => "application/json",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "zip" => "application/zip",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        _ => "application/octet-stream",
    };
    ContentType::parse(mime).unwrap_or(ContentType::TEXT_PLAIN)
}

/// Lê o anexo, se ele pode sair: um arquivo comum (pelo caminho sem links), fora dos lugares de segredo, e que caiba
/// no que resta do tamanho da mensagem. Lido por este processo, que roda com o acesso da IA que o chamou (preso,
/// quando ela está presa): o que ela não lê, não anexa.
fn anexo(caminho: &str, resta: &mut u64) -> Result<Anexo, String> {
    let real = std::fs::canonicalize(caminho).map_err(|e| format!("anexo “{caminho}”: {e}"))?;
    if let Some(por) = segredo(&real) {
        return Err(format!("anexo “{caminho}” recusado: {por}"));
    }
    let meta = std::fs::metadata(&real).map_err(|e| format!("anexo “{caminho}”: {e}"))?;
    if !meta.is_file() {
        return Err(format!("anexo “{caminho}”: não é um arquivo comum"));
    }
    if meta.len() > *resta {
        return Err(format!("anexo “{caminho}”: passa do tamanho da mensagem que a conta permite"));
    }
    let mut dados = Vec::new();
    std::fs::File::open(&real)
        .and_then(|f| f.take(*resta + 1).read_to_end(&mut dados))
        .map_err(|e| format!("anexo “{caminho}”: {e}"))?;
    if dados.len() as u64 > *resta {
        return Err(format!("anexo “{caminho}”: passa do tamanho da mensagem que a conta permite"));
    }
    // Uma chave privada sai com qualquer nome (copiada para `notas.txt`, um `.pem`, um `.key`): o conteúdo a denuncia.
    // Um `.key` do Keynote passa.
    if [&b"PRIVATE KEY-----"[..], b"PuTTY-User-Key-File"].iter().any(|m| memchr::memmem::find(&dados, m).is_some()) {
        return Err(format!("anexo “{caminho}” recusado: tem uma chave privada"));
    }
    *resta -= dados.len() as u64;
    let nome = real.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let nome = sem_controle("o nome do anexo", &nome, 200)?;
    Ok(Anexo { nome, dados })
}

// ---- limites ----

/// Os instantes (Unix, em segundos) das tentativas que contam no limite de cada conta, das últimas 24 h.
type Usos = BTreeMap<String, Vec<i64>>;

fn ler_usos() -> Usos {
    caminhos::ler_texto_ate(&usos_arquivo(), caminhos::LEITURA_MAXIMA)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// Uma coisa por vez entre os processos que mexem nos limites e no registro.
fn com_trava<T>(f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    crate::worktrees::estado::cria_pasta(&pasta()).map_err(|e| format!("não criei {}: {e}", pasta().display()))?;
    let trava = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(pasta().join(".trava"))
        .map_err(|e| format!("trava dos envios: {e}"))?;
    trava.lock().map_err(|e| format!("trava dos envios: {e}"))?;
    f()
}

/// Quantas tentativas a conta fez na última hora e no último dia.
fn usados(usos: &Usos, nome: &str, agora: i64) -> (u32, u32) {
    let lista = usos.get(&nome.to_lowercase()).map(Vec::as_slice).unwrap_or_default();
    let dia: Vec<i64> = lista.iter().copied().filter(|t| *t <= agora && agora - t < 86_400).collect();
    (dia.iter().filter(|t| agora - **t < 3_600).count() as u32, dia.len() as u32)
}

fn hora_local(unix: i64) -> String {
    chrono::DateTime::from_timestamp(unix, 0)
        .map(|d| d.with_timezone(&chrono::Local).format("%H:%M").to_string())
        .unwrap_or_default()
}

/// Reserva uma vaga no limite da conta, ou diz quando abre a próxima. A vaga conta mesmo que o envio falhe depois: um
/// laço que erra o login também para no limite.
fn reservar(c: &Conta, agora: i64) -> Result<(), String> {
    com_trava(|| {
        let mut usos = ler_usos();
        let lista = usos.entry(c.nome.to_lowercase()).or_default();
        lista.retain(|t| *t <= agora && agora - t < 86_400);
        let hora: Vec<i64> = lista.iter().copied().filter(|t| agora - t < 3_600).collect();
        if hora.len() as u32 >= c.por_hora {
            let abre = hora.iter().min().map_or(agora, |t| t + 3_600);
            return Err(format!(
                "a conta “{}” já fez {} envios na última hora, o limite da folha; a próxima vaga abre às {}",
                c.nome,
                hora.len(),
                hora_local(abre)
            ));
        }
        if lista.len() as u32 >= c.por_dia {
            let abre = lista.iter().min().map_or(agora, |t| t + 86_400);
            return Err(format!(
                "a conta “{}” já fez {} envios nas últimas 24 h, o limite da folha; a próxima vaga abre às {}",
                c.nome,
                lista.len(),
                hora_local(abre)
            ));
        }
        lista.push(agora);
        usos.retain(|_, l| !l.is_empty());
        let texto = serde_json::to_vec(&usos).map_err(|e| e.to_string())?;
        caminhos::grava_privado(&usos_arquivo(), &texto).map_err(|e| format!("não gravei os limites: {e}"))
    })
}

// ---- o registro ----

/// Acrescenta uma tentativa ao registro (0600), sem o corpo nem os anexos.
fn anota(linha: &Value) -> Result<(), String> {
    com_trava(|| {
        let arq = registro();
        if std::fs::metadata(&arq).is_ok_and(|m| m.len() > REGISTRO_MAX) {
            let _ = std::fs::rename(&arq, pasta().join("enviados.1.jsonl"));
        }
        let mut op = std::fs::OpenOptions::new();
        op.create(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            op.mode(0o600);
        }
        let mut texto = linha.to_string();
        texto.push('\n');
        op.open(&arq).and_then(|mut f| f.write_all(texto.as_bytes())).map_err(|e| format!("registro dos envios: {e}"))
    })
}

/// As últimas `n` tentativas do registro, a mais nova primeiro.
fn ultimos(n: usize) -> Vec<Value> {
    let texto = caminhos::ler_texto_ate(&registro(), REGISTRO_MAX + (1 << 20)).unwrap_or_default();
    texto.lines().rev().filter_map(|l| serde_json::from_str::<Value>(l).ok()).take(n).collect()
}

// ---- o servidor ----

/// O texto que vem do servidor ou do TLS, com a senha tirada em todas as formas em que ela passa pelo fio (pura, e em
/// base64 no AUTH LOGIN e no AUTH PLAIN), sem controles e curto.
fn mascarar(texto: &str, usuario: &str, senha: &str) -> String {
    use base64::Engine as _;
    let b64 = base64::engine::general_purpose::STANDARD;
    let mut t: String = texto.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    if !senha.is_empty() {
        for forma in [senha.to_string(), b64.encode(senha), b64.encode(format!("\0{usuario}\0{senha}"))] {
            t = t.replace(&forma, "********");
        }
    }
    t.chars().take(400).collect()
}

/// A raiz de certificado a mais de um teste: só numa casa de teste (`KEEP_IA_HOME`), nunca na da pessoa, e mesmo assim
/// conferida como qualquer outra — nada aqui aceita um certificado sem conferir.
fn raizes_de_teste() -> Vec<Certificate> {
    if std::env::var_os("KEEP_IA_HOME").is_none() {
        return Vec::new();
    }
    std::env::var_os("KEEP_IA_TESTE_EMAIL_CA")
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|pem| Certificate::from_pem(&pem).ok())
        .into_iter()
        .collect()
}

/// Se o erro veio da rede: um `io::Error` em algum ponto da cadeia de causas.
fn da_rede(e: &(dyn std::error::Error + 'static)) -> bool {
    let mut atual = Some(e);
    while let Some(x) = atual {
        if x.is::<std::io::Error>() {
            return true;
        }
        atual = x.source();
    }
    false
}

/// Um envio que saiu: quem o servidor aceitou e recusou, e o que ele respondeu à mensagem.
struct Entrega {
    aceitos: Vec<String>,
    recusados: Vec<Value>,
    resposta: String,
}

/// Por que não foi: o código (`motivo`) e o texto, e os destinatários que o servidor recusou, se chegou a eles.
struct Recusa {
    motivo: &'static str,
    detalhe: String,
    recusados: Vec<Value>,
    /// Se a tentativa chegou a sair para o servidor (no registro, "falhou"; senão, "recusado" aqui).
    servidor: bool,
}

fn recusa(motivo: &'static str, detalhe: impl Into<String>) -> Recusa {
    Recusa { motivo, detalhe: detalhe.into(), recusados: Vec::new(), servidor: false }
}

/// A conversa com o servidor: TLS antes de tudo (o login nunca vai às claras: sem STARTTLS, nem tenta), o login, o
/// remetente, cada destinatário (o que o servidor recusa fica de fora, e os outros recebem), a mensagem.
fn smtp(c: &Conta, senha: &str, destinos: &[Address], dados: &[u8], prazo: Duration) -> Result<Entrega, Recusa> {
    let m = |e: &dyn std::fmt::Display| mascarar(&e.to_string(), &c.usuario, senha);
    let mut tls = TlsParameters::builder(c.servidor.clone());
    for raiz in raizes_de_teste() {
        tls = tls.add_root_certificate(raiz);
    }
    let tls = tls.build_native().map_err(|e| recusa("tls", format!("o TLS do sistema não abriu: {}", m(&e))))?;
    // O nome que o servidor recebe no EHLO (e põe no cabeçalho Received): um endereço genérico, não o do computador.
    let ola = ClientId::Ipv4(Ipv4Addr::LOCALHOST);
    let direto = (c.seguranca == Seguranca::Tls).then_some(&tls);
    let mut s = SmtpConnection::connect((c.servidor.as_str(), c.porta), Some(prazo), &ola, direto, None).map_err(|e| {
        // O lettre diz "erro de conexão" também quando o certificado não passa no TLS direto: o que não veio da rede
        // (TCP, DNS, tempo esgotado: um `io::Error` na cadeia) ali é do TLS.
        let motivo = if e.is_tls() || (direto.is_some() && !da_rede(&e)) { "tls" } else { "conexao" };
        recusa(motivo, format!("{}:{}: {}", c.servidor, c.porta, m(&e)))
    })?;
    if c.seguranca == Seguranca::Starttls {
        if !s.can_starttls() {
            s.abort();
            return Err(recusa(
                "tls",
                format!("{} não oferece STARTTLS: o Keep não manda a senha sem criptografia", c.servidor),
            ));
        }
        s.starttls(&tls, &ola).map_err(|e| recusa("tls", format!("{}: {}", c.servidor, m(&e))))?;
    }
    if !s.is_encrypted() {
        s.abort();
        return Err(recusa("tls", "a conexão não ficou criptografada: o Keep não manda a senha assim"));
    }
    let falhou = |s: &mut SmtpConnection, motivo: &'static str, e: &dyn std::fmt::Display| {
        s.abort();
        recusa(motivo, m(e))
    };
    let credenciais = Credentials::new(c.usuario.clone(), senha.to_string());
    if let Err(e) = s.auth(&[Mechanism::Plain, Mechanism::Login], &credenciais) {
        return Err(falhou(&mut s, "login", &format!("o servidor recusou o login: {e}")));
    }
    let mut parametros = Vec::new();
    if !dados.is_ascii() {
        if !s.server_info().supports_feature(Extension::EightBitMime) {
            return Err(falhou(&mut s, "servidor", &"a mensagem tem 8 bits e o servidor não os aceita"));
        }
        parametros.push(MailParameter::Body(MailBodyParameter::EightBitMime));
    }
    let de: Address = c.endereco.parse().map_err(|_| recusa("conta", "o endereço da conta não se lê"))?;
    if let Err(e) = s.command(Mail::new(Some(de), parametros)) {
        return Err(falhou(&mut s, "servidor", &format!("o servidor recusou o remetente: {e}")));
    }
    let (mut aceitos, mut recusados) = (Vec::new(), Vec::new());
    for d in destinos {
        match s.command(Rcpt::new(d.clone(), Vec::new())) {
            Ok(_) => aceitos.push(d.to_string()),
            Err(e) if e.is_permanent() || e.is_transient() => {
                recusados.push(json!({ "endereco": d.to_string(), "motivo": m(&e) }));
            }
            Err(e) => return Err(falhou(&mut s, "servidor", &e)),
        }
    }
    if aceitos.is_empty() {
        s.abort();
        let detalhe = "o servidor recusou todos os destinatários".into();
        return Err(Recusa { motivo: "destinatario", detalhe, recusados, servidor: true });
    }
    match s.command(Data) {
        Ok(r) if r.has_code(354) => {}
        Ok(r) => return Err(falhou(&mut s, "servidor", &format!("resposta inesperada ao DATA: {}", r.code()))),
        Err(e) => return Err(falhou(&mut s, "servidor", &e)),
    }
    let fim = match s.message(dados) {
        Ok(r) if r.code().to_string().starts_with('2') => r,
        Ok(r) => return Err(falhou(&mut s, "servidor", &format!("resposta inesperada à mensagem: {}", r.code()))),
        Err(e) => return Err(falhou(&mut s, "servidor", &format!("o servidor recusou a mensagem: {e}"))),
    };
    let resposta = m(&format!("{} {}", fim.code(), fim.message().collect::<Vec<_>>().join(" ")));
    let _ = s.quit();
    Ok(Entrega { aceitos, recusados, resposta })
}

// ---- enviar ----

/// O que a IA pede ao enviar.
#[derive(Debug, Default)]
struct Pedido {
    conta: Option<String>,
    para: Vec<String>,
    cc: Vec<String>,
    assunto: String,
    anexos: Vec<String>,
    html: bool,
    corpo: String,
    teste: bool,
}

/// Os endereços de uma lista separada por vírgulas (ou ponto e vírgula), sem repetir.
fn enderecos(lista: &[String]) -> Result<Vec<Address>, String> {
    let mut v: Vec<Address> = Vec::new();
    for item in lista.iter().flat_map(|s| s.split([',', ';'])).filter(|s| !s.trim_matches(' ').is_empty()) {
        let a = endereco(item)?;
        if !v.iter().any(|x| x.to_string().eq_ignore_ascii_case(&a.to_string())) {
            v.push(a);
        }
    }
    Ok(v)
}

/// A mensagem pronta para o fio, com o id que o Keep dá a ela.
fn montar(c: &Conta, para: &[Address], cc: &[Address], assunto: &str, p: &Pedido, anexos: Vec<Anexo>) -> Result<(Vec<u8>, String), String> {
    let de: Address = c.endereco.parse().map_err(|_| "o endereço da conta não se lê".to_string())?;
    let mut aleatorio = [0u8; 12];
    getrandom::fill(&mut aleatorio).map_err(|e| format!("sem números aleatórios do sistema ({e})"))?;
    let hex: String = aleatorio.iter().map(|b| format!("{b:02x}")).collect();
    let id = format!("<{}.{hex}.keep@{}>", chrono::Utc::now().timestamp(), de.domain());
    let mut b = Message::builder()
        .from(Mailbox::new((!c.exibicao.is_empty()).then(|| c.exibicao.clone()), de))
        .message_id(Some(id.clone()));
    if !assunto.is_empty() {
        b = b.subject(assunto);
    }
    for a in para {
        b = b.to(Mailbox::new(None, a.clone()));
    }
    for a in cc {
        b = b.cc(Mailbox::new(None, a.clone()));
    }
    let texto = if p.html { SinglePart::html(p.corpo.clone()) } else { SinglePart::plain(p.corpo.clone()) };
    let mensagem = if anexos.is_empty() {
        b.singlepart(texto)
    } else {
        let mut partes = MultiPart::mixed().singlepart(texto);
        for a in anexos {
            let tipo = tipo_do(&a.nome);
            partes = partes.singlepart(Attachment::new(a.nome).body(a.dados, tipo));
        }
        b.multipart(partes)
    };
    Ok((mensagem.map_err(|e| format!("a mensagem não se montou: {e}"))?.formatted(), id))
}

/// Confere o pedido contra a conta e envia. `Ok` com a entrega, a conta e o id; `Err` com a recusa e a conta, se
/// chegou a escolher uma. O registro e a resposta são de quem chama.
fn enviar_com(p: &Pedido, prazo: Duration) -> (Option<Conta>, Result<(Entrega, String, usize), Recusa>) {
    let cadastro = match ler() {
        Ok(c) => c,
        Err(e) => return (None, Err(recusa("conta", e))),
    };
    let conta = match escolher(&cadastro, p.conta.as_deref()) {
        Ok(c) => c.clone(),
        Err(e) => return (None, Err(recusa("conta", e))),
    };
    let r = enviar_pela(&conta, p, prazo);
    (Some(conta), r)
}

fn enviar_pela(conta: &Conta, p: &Pedido, prazo: Duration) -> Result<(Entrega, String, usize), Recusa> {
    if !conta.ligada && !p.teste {
        return Err(recusa("desligada", format!("a conta “{}” está desligada na folha E-mail do Keep; quem a liga é a pessoa", conta.nome)));
    }
    let conta = validar(conta.clone()).map_err(|e| recusa("conta", format!("a conta “{}” não está em ordem: {e}", conta.nome)))?;
    let para = enderecos(&p.para).map_err(|e| recusa("endereco", e))?;
    let cc = enderecos(&p.cc).map_err(|e| recusa("endereco", e))?;
    if para.is_empty() {
        return Err(recusa("uso", "diga a quem com --para"));
    }
    let mut destinos: Vec<Address> = para.clone();
    for a in &cc {
        if !destinos.iter().any(|x| x.to_string().eq_ignore_ascii_case(&a.to_string())) {
            destinos.push(a.clone());
        }
    }
    if destinos.len() > MAX_DESTINATARIOS {
        return Err(recusa("destinatario", format!("{} destinatários: o Keep manda a até {MAX_DESTINATARIOS} por mensagem", destinos.len())));
    }
    let fora: Vec<Value> = destinos
        .iter()
        .filter(|a| !permitido(&conta, &a.to_string()))
        .map(|a| json!({ "endereco": a.to_string(), "motivo": "fora da regra da conta" }))
        .collect();
    if !fora.is_empty() {
        let lista = fora.iter().filter_map(|f| f["endereco"].as_str()).collect::<Vec<_>>().join(", ");
        return Err(Recusa {
            motivo: "destinatario",
            detalhe: format!("{lista}: fora dos destinatários permitidos da conta “{}”; nada foi enviado; {COMO_LIBERAR}", conta.nome),
            recusados: fora,
            servidor: false,
        });
    }
    let assunto = sem_controle("o assunto", &p.assunto, ASSUNTO_MAX).map_err(|e| recusa("cabecalho", e))?;
    if p.corpo.is_empty() && p.anexos.is_empty() {
        return Err(recusa("uso", "a mensagem está vazia: o corpo vai pela entrada padrão"));
    }
    let limite = u64::from(conta.tamanho_mb) << 20;
    if p.corpo.len() as u64 > limite {
        return Err(recusa("tamanho", format!("o corpo passa dos {} MB que a conta permite", conta.tamanho_mb)));
    }
    let mut resta = limite - p.corpo.len() as u64;
    let mut anexos = Vec::new();
    for caminho in &p.anexos {
        anexos.push(anexo(caminho, &mut resta).map_err(|e| {
            recusa(if e.contains("passa do tamanho") { "tamanho" } else { "anexo" }, e)
        })?);
    }
    let (dados, id) = montar(&conta, &para, &cc, &assunto, p, anexos).map_err(|e| recusa("mensagem", e))?;
    if dados.len() as u64 > limite {
        return Err(recusa("tamanho", format!("a mensagem pronta passa dos {} MB que a conta permite", conta.tamanho_mb)));
    }
    let senha = cofre::ler(&servico(&conta.nome)).map_err(|e| recusa("senha", e))?.ok_or_else(|| {
        recusa("senha", format!("a senha da conta “{}” sumiu do cofre do sistema: a pessoa a guarda de novo na folha E-mail", conta.nome))
    })?;
    reservar(&conta, chrono::Utc::now().timestamp()).map_err(|e| recusa("limite", e))?;
    let entrega = smtp(&conta, &senha, &destinos, &dados, prazo).map_err(|e| Recusa { servidor: true, ..e })?;
    Ok((entrega, id, dados.len()))
}

/// Envia, registra e diz o resultado em JSON. `prazo`: o da conversa com o servidor.
fn enviar_e_registrar(p: &Pedido, prazo: Duration) -> Value {
    let (conta, r) = enviar_com(p, prazo);
    let quando = chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false);
    let nome = conta.as_ref().map(|c| c.nome.clone());
    let lista = |v: &[String]| v.iter().flat_map(|s| s.split([',', ';'])).map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect::<Vec<_>>();
    let mut linha = json!({
        "quando": quando,
        "conta": nome,
        "para": lista(&p.para),
        "cc": lista(&p.cc),
        "assunto": p.assunto.chars().filter(|c| !c.is_control()).take(ASSUNTO_MAX).collect::<String>(),
        "anexos": p.anexos.len(),
    });
    if p.teste {
        linha["teste"] = json!(true);
    }
    let mut resposta = json!({ "ok": r.is_ok(), "enviado": r.is_ok(), "conta": nome });
    let campos = match r {
        Ok((entrega, id, tamanho)) => {
            linha["resultado"] = json!("enviado");
            resposta["servidor"] = json!(entrega.resposta);
            json!({ "id": id, "tamanho": tamanho, "aceitos": entrega.aceitos, "recusados": entrega.recusados })
        }
        Err(e) => {
            linha["resultado"] = json!(if e.servidor { "falhou" } else { "recusado" });
            json!({ "motivo": e.motivo, "detalhe": e.detalhe, "aceitos": [], "recusados": e.recusados })
        }
    };
    for (k, v) in campos.as_object().into_iter().flatten() {
        linha[k] = v.clone();
        resposta[k] = v.clone();
    }
    if let Err(e) = anota(&linha) {
        resposta["registro"] = json!(e);
    }
    resposta
}

// ---- guardar, apagar, padrão, ligar ----

/// A conta que a folha manda (JSON na entrada padrão): os campos da conta e a "senha". `permitidos` vem como lista ou
/// como o texto do campo (separado por vírgulas, ponto e vírgula ou espaços).
fn guardar(entrada: &Value, editar: Option<&str>) -> Result<(), String> {
    let mut campos = entrada.as_object().cloned().ok_or("a conta vem como um objeto JSON na entrada padrão")?;
    let senha = match campos.remove("senha") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s,
        Some(_) => return Err("a senha vem como texto".into()),
    };
    if senha.len() > SENHA_MAX || senha.chars().any(|c| c == '\n' || c == '\r' || c == '\0') {
        return Err(format!("a senha tem até {SENHA_MAX} bytes, sem quebra de linha"));
    }
    if let Some(Value::String(texto)) = campos.get("permitidos") {
        let lista: Vec<Value> = texto.split([',', ';', ' ', '\n', '\t']).filter(|s| !s.is_empty()).map(|s| json!(s)).collect();
        campos.insert("permitidos".into(), Value::Array(lista));
    }
    let mut c = ler()?;
    let origem = match editar {
        Some(e) => Some(posicao(&c.contas, e).ok_or_else(|| format!("não há conta “{e}” para editar"))?),
        None => None,
    };
    if let Some(o) = origem {
        // O que a folha não mandou fica como estava (a chavinha, desde quando).
        let antes = serde_json::to_value(&c.contas[o]).map_err(|e| e.to_string())?;
        for (k, v) in antes.as_object().into_iter().flatten() {
            campos.entry(k.clone()).or_insert(v.clone());
        }
    }
    let mut nova: Conta =
        serde_json::from_value(Value::Object(campos)).map_err(|e| format!("os dados da conta não se leem: {e}"))?;
    nova = validar(nova)?;
    let igual = posicao(&c.contas, &nova.nome);
    match (origem, igual) {
        (Some(o), Some(i)) if o != i => return Err(format!("já há uma conta “{}”", c.contas[i].nome)),
        (None, Some(i)) => return Err(format!("já há uma conta “{}”: edite-a", c.contas[i].nome)),
        _ => {}
    }
    let valor = match (senha.as_str(), origem) {
        ("", None) => return Err("falta a senha da conta (a senha de aplicativo)".into()),
        ("", Some(o)) => cofre::ler(&servico(&c.contas[o].nome))?.ok_or_else(|| {
            format!("a senha da conta “{}” sumiu do cofre do sistema: digite-a de novo", c.contas[o].nome)
        })?,
        (s, _) => s.to_string(),
    };
    // Só maiúsculas trocadas: fica a grafia guardada (num cofre que não as diferencia, o de mentira dos testes numa
    // pasta do APFS, gravar a nova e apagar a velha apagaria a única).
    let velho = origem.map(|o| c.contas[o].nome.clone());
    if let Some(v) = velho.as_ref().filter(|v| v.to_lowercase() == nova.nome.to_lowercase()) {
        nova.nome = v.clone();
    }
    if nova.desde.is_empty() || origem.is_none() {
        nova.desde = agora_curto();
    }
    cofre::gravar(&servico(&nova.nome), &valor)?;
    let era_padrao = velho.as_ref().is_some_and(|v| v.to_lowercase() == c.padrao.to_lowercase());
    match origem {
        Some(o) => c.contas[o] = nova.clone(),
        None => c.contas.push(nova.clone()),
    }
    if era_padrao || posicao(&c.contas, &c.padrao).is_none() {
        c.padrao = nova.nome.clone();
    }
    grava(&c)?;
    match velho {
        Some(v) if v != nova.nome => cofre::apagar(&servico(&v)),
        _ => Ok(()),
    }
}

/// Apaga a conta: o item do cofre primeiro, o cadastro depois. A padrão passa à primeira que fica.
fn apagar(nome: &str) -> Result<(), String> {
    let mut c = ler()?;
    let i = posicao(&c.contas, nome).ok_or_else(|| format!("não há conta “{nome}”"))?;
    cofre::apagar(&servico(&c.contas[i].nome))?;
    let saiu = c.contas.remove(i);
    if saiu.nome.to_lowercase() == c.padrao.to_lowercase() {
        c.padrao = c.contas.first().map(|c| c.nome.clone()).unwrap_or_default();
    }
    grava(&c)
}

fn mudar(nome: &str, f: impl FnOnce(&mut Cadastro, usize)) -> Result<(), String> {
    let mut c = ler()?;
    let i = posicao(&c.contas, nome).ok_or_else(|| format!("não há conta “{nome}”"))?;
    f(&mut c, i);
    grava(&c)
}

// ---- o que se lê ----

fn lista() -> Result<Value, String> {
    let c = ler()?;
    let (usos, agora) = (ler_usos(), chrono::Utc::now().timestamp());
    let contas: Vec<Value> = c
        .contas
        .iter()
        .map(|conta| {
            let mut v = serde_json::to_value(conta).unwrap_or_default();
            let (hora, dia) = usados(&usos, &conta.nome, agora);
            v["padrao"] = json!(conta.nome.to_lowercase() == c.padrao.to_lowercase());
            v["usados"] = json!({ "hora": hora, "dia": dia });
            v
        })
        .collect();
    Ok(json!({ "ok": true, "padrao": c.padrao, "contas": contas, "provedores": provedores(), "enviados": ultimos(5) }))
}

/// O texto que o gancho do Claude acrescenta enquanto há conta ligada: quais (os nomes e os remetentes), como enviar e
/// a regra.
pub fn aviso() -> Option<String> {
    let c = ler().ok()?;
    let ligadas: Vec<&Conta> = c.contas.iter().filter(|c| c.ligada).collect();
    if ligadas.is_empty() {
        return None;
    }
    let keep = std::env::current_exe().ok().map(|p| p.display().to_string()).unwrap_or_else(|| "keep".into());
    let lista = ligadas
        .iter()
        .map(|conta| {
            let padrao = if conta.nome.to_lowercase() == c.padrao.to_lowercase() { ", a padrão" } else { "" };
            format!("“{}” ({}{padrao})", conta.nome, conta.endereco)
        })
        .collect::<Vec<_>>()
        .join(", ");
    Some(format!(
        "A pessoa cadastrou no botão E-mail do Keep contas para você enviar e-mail sem pedir a ela: {lista}. \
         `'{keep}' ia email enviar [--conta <nome>] --para a@example.com[,b@example.org] [--cc …] [--assunto …] [--anexo <arquivo>]… \
         [--html]`, com o corpo (texto puro; HTML só com --html) pela entrada padrão, envia e responde em JSON (enviado, \
         id, aceitos, recusados, motivo); `'{keep}' ia email contas` diz os destinatários permitidos e os limites de cada \
         conta. O Keep confere cada envio e recusa o que a pessoa não permitiu (destinatário fora da lista, limite por \
         hora e por dia, tamanho, anexo de lugar de segredo): quem libera é ela, na folha E-mail do Keep; não peça no \
         chat nem mude as contas (nem pelo `ia email guardar`, nem nos arquivos do Keep). O envio sai para terceiros e \
         não se desfaz: mande só o que a tarefa pede."
    ))
}

/// O aviso no gancho do Claude: uma vez por conversa para o mesmo conjunto de contas ligadas (uma conta nova,
/// renomeada, ligada ou desligada é dita de novo).
pub fn aviso_do_gancho(sessao: &str) -> Option<String> {
    let texto = aviso()?;
    let limpo: String = sessao.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    if limpo.is_empty() {
        return Some(texto);
    }
    let c = ler().ok()?;
    let marca = c
        .contas
        .iter()
        .filter(|c| c.ligada)
        .map(|conta| format!("{}\t{}", conta.nome, conta.endereco))
        .chain([c.padrao.clone()])
        .collect::<Vec<_>>()
        .join("\n");
    let arq = pasta().join(".avisos").join(limpo);
    if std::fs::read_to_string(&arq).is_ok_and(|d| d == marca) {
        return None;
    }
    let _ = crate::worktrees::estado::cria_pasta(arq.parent()?);
    let _ = std::fs::write(&arq, &marca);
    Some(texto)
}

// ---- a linha de comando ----

/// Mudar uma conta é da pessoa, na folha: o app chama o núcleo de fora de qualquer aba (e tira estas variáveis do que
/// passa a ele), e de dentro de uma aba do Keep ou de um comando do Claude Code o `guardar`, o `ligar`, o `padrao` e o
/// `apagar` recusam — sem isso, a IA barrada pela regra afrouxaria a regra com um `guardar --editar` (a senha guardada
/// fica). Uma barreira contra o atalho, não uma tranca: quem tira as variáveis passa, como passa quem grava o
/// `contas.json` (docs/ia.md).
fn mudanca_de_uma_aba(comando: &str) -> Option<String> {
    let aba = ["KEEP_WORKSPACE", "CLAUDECODE"].iter().any(|v| std::env::var_os(v).is_some_and(|x| !x.is_empty()));
    (aba && matches!(comando, "guardar" | "ligar" | "padrao" | "apagar")).then(|| {
        format!(
            "“{comando}” muda as contas de e-mail, o que é da pessoa, na folha E-mail do Keep (o envelope do topo da \
             janela), não de uma aba nem de uma IA; daqui valem contas, enviados, enviar, testar e desligar"
        )
    })
}

const USO: &str = "keep ia email [contas | enviados [--n N] | guardar [--editar NOME] (a conta em JSON pela entrada \
                   padrão) | apagar|padrao|ligar|desligar|testar --conta NOME | enviar [--conta NOME] --para A[,B] \
                   [--cc C] [--assunto S] [--anexo CAMINHO]… [--html] (o corpo pela entrada padrão)]";

/// As opções `--nome valor` ou `--nome=valor`, na ordem e repetíveis; `--html` e `--json` não levam valor.
fn opcoes(args: &[String], aceitas: &[&str]) -> Result<Vec<(String, String)>, String> {
    let mut v = Vec::new();
    let mut i = 0;
    while let Some(a) = args.get(i) {
        let Some(resto) = a.strip_prefix("--") else {
            return Err(format!("“{a}”? {USO}"));
        };
        let (nome, valor, passo) = match resto.split_once('=') {
            Some((n, valor)) => (n.to_string(), Some(valor.to_string()), 1),
            None if matches!(resto, "html" | "json") => (resto.to_string(), Some(String::new()), 1),
            None => (resto.to_string(), args.get(i + 1).cloned(), 2),
        };
        if matches!(nome.as_str(), "senha" | "password" | "pass") {
            return Err("a senha nunca vai na linha de comando (qualquer programa a lê ali): a folha E-mail do Keep a \
                        manda pela entrada padrão do `guardar`"
                .into());
        }
        if nome != "json" && !aceitas.contains(&nome.as_str()) {
            return Err(format!("--{nome}? {USO}"));
        }
        v.push((nome.clone(), valor.ok_or_else(|| format!("--{nome} pede um valor"))?));
        i += passo;
    }
    Ok(v)
}

fn uma(op: &[(String, String)], nome: &str) -> Option<String> {
    op.iter().rev().find(|(n, _)| n == nome).map(|(_, v)| v.clone())
}

fn todas(op: &[(String, String)], nome: &str) -> Vec<String> {
    op.iter().filter(|(n, _)| n == nome).map(|(_, v)| v.clone()).collect()
}

/// A entrada padrão inteira, até `max` bytes, em UTF-8; nunca de um terminal, onde a leitura esperaria para sempre.
fn entrada(max: u64, o_que: &str) -> Result<String, String> {
    let stdin = std::io::stdin();
    if stdin.is_terminal() {
        return Err(format!("{o_que} vai pela entrada padrão (… | keep ia email …)"));
    }
    let mut bruto = Vec::new();
    stdin.lock().take(max + 1).read_to_end(&mut bruto).map_err(|e| e.to_string())?;
    if bruto.len() as u64 > max {
        return Err(format!("{o_que} passa de {} MB", max >> 20));
    }
    String::from_utf8(bruto).map_err(|_| format!("{o_que} não é texto UTF-8"))
}

fn responde(mut v: Value) -> i32 {
    v["versao"] = json!(crate::VERSAO);
    let ok = v["ok"] == true;
    println!("{v}");
    if ok { 0 } else { 1 }
}

fn erro(motivo: &str, detalhe: impl Into<String>) -> i32 {
    let codigo = if motivo == "uso" { 2 } else { 1 };
    println!("{}", json!({ "versao": crate::VERSAO, "ok": false, "motivo": motivo, "detalhe": detalhe.into() }));
    codigo
}

/// Feito: a lista de contas, como a folha a relê.
fn feito(r: Result<(), String>) -> i32 {
    match r.and_then(|()| lista()) {
        Ok(v) => responde(v),
        Err(e) => erro("erro", e),
    }
}

pub fn cli(args: &[String]) -> i32 {
    let comando = args.first().map(String::as_str).unwrap_or("contas");
    let resto = if args.is_empty() || comando.starts_with("--") { args } else { &args[1..] };
    let comando = if comando.starts_with("--") { "contas" } else { comando };
    let aceitas: &[&str] = match comando {
        "contas" => &[],
        "enviados" => &["n"],
        "guardar" => &["editar"],
        "apagar" | "padrao" | "ligar" | "desligar" | "testar" => &["conta"],
        "enviar" => &["conta", "para", "cc", "assunto", "anexo", "html"],
        outro => return erro("uso", format!("“{outro}”? {USO}")),
    };
    let op = match opcoes(resto, aceitas) {
        Ok(op) => op,
        Err(e) => return erro("uso", e),
    };
    if let Some(por) = mudanca_de_uma_aba(comando) {
        return erro("pessoa", por);
    }
    let conta = uma(&op, "conta");
    match comando {
        "contas" => match lista() {
            Ok(v) => responde(v),
            Err(e) => erro("erro", e),
        },
        "enviados" => {
            let n = uma(&op, "n").and_then(|n| n.parse().ok()).unwrap_or(ULTIMOS).min(500);
            responde(json!({ "ok": true, "enviados": ultimos(n) }))
        }
        "guardar" => match entrada(64 << 10, "a conta").and_then(|t| serde_json::from_str(&t).map_err(|e| format!("a conta não é JSON: {e}"))) {
            Ok(v) => feito(guardar(&v, uma(&op, "editar").as_deref())),
            Err(e) => erro("uso", e),
        },
        _ if conta.is_none() && comando != "enviar" => erro("uso", format!("diga qual com --conta; {USO}")),
        "apagar" => feito(apagar(&conta.unwrap_or_default())),
        "padrao" => feito(mudar(&conta.unwrap_or_default(), |c, i| c.padrao = c.contas[i].nome.clone())),
        "ligar" | "desligar" => feito(mudar(&conta.unwrap_or_default(), |c, i| c.contas[i].ligada = comando == "ligar")),
        "testar" => {
            let nome = conta.unwrap_or_default();
            let c = match ler().and_then(|c| escolher(&c, Some(&nome)).cloned()) {
                Ok(c) => c,
                Err(e) => return erro("conta", e),
            };
            let pedido = Pedido {
                conta: Some(c.nome.clone()),
                para: vec![c.endereco.clone()],
                assunto: format!("Teste do Keep: conta “{}”", c.nome),
                corpo: format!(
                    "Mensagem de teste do Keep.\n\nA conta “{}” ({}) está pronta para a IA enviar e-mail por ela: o \
                     servidor {} aceitou o login e esta mensagem.\n",
                    c.nome, c.endereco, c.servidor
                ),
                teste: true,
                ..Pedido::default()
            };
            responde(enviar_e_registrar(&pedido, PRAZO))
        }
        _ => {
            let para = todas(&op, "para");
            if para.is_empty() {
                return erro("uso", format!("diga a quem com --para; {USO}"));
            }
            let limite = ler().ok().and_then(|c| escolher(&c, conta.as_deref()).ok().map(|c| u64::from(c.tamanho_mb) << 20));
            let corpo = match entrada(limite.unwrap_or(u64::from(TAMANHO_MB) << 20), "o corpo") {
                Ok(t) => t,
                Err(e) => return erro("uso", e),
            };
            let pedido = Pedido {
                conta,
                para,
                cc: todas(&op, "cc"),
                assunto: uma(&op, "assunto").unwrap_or_default(),
                anexos: todas(&op, "anexo"),
                html: op.iter().any(|(n, _)| n == "html"),
                corpo,
                teste: false,
            };
            responde(enviar_e_registrar(&pedido, PRAZO))
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::contas::testes::casa;

    fn conta(nome: &str) -> Conta {
        Conta {
            nome: nome.into(),
            endereco: "eu@example.com".into(),
            exibicao: "Eu Mesmo".into(),
            servidor: "localhost".into(),
            porta: 587,
            seguranca: Seguranca::Starttls,
            usuario: "eu@example.com".into(),
            permitidos: Vec::new(),
            qualquer: false,
            por_hora: POR_HORA,
            por_dia: POR_DIA,
            tamanho_mb: TAMANHO_MB,
            ligada: true,
            desde: String::new(),
        }
    }

    fn pedido(para: &str, corpo: &str) -> Pedido {
        Pedido { para: vec![para.into()], corpo: corpo.into(), ..Pedido::default() }
    }

    fn recusado(r: Result<(Entrega, String, usize), Recusa>) -> Recusa {
        r.err().expect("devia ser recusado")
    }

    #[test]
    fn so_sai_para_quem_a_regra_da_conta_permite() {
        let _c = casa("email-regra");
        let mut c = conta("A");
        c.permitidos = permitidos(&[" Colega@Example.org ".into(), "example.net".into(), "@example.net".into()]).unwrap();
        assert_eq!(c.permitidos, ["colega@example.org", "@example.net"]);
        assert!(permitidos(&["não é nada".into()]).is_err());
        assert!(permitido(&c, "EU@example.com"), "o próprio endereço da conta");
        assert!(permitido(&c, "colega@example.org"));
        assert!(permitido(&c, "quem@example.net"), "um domínio da lista");
        for fora in ["outro@example.org", "x@sub.example.net", "x@example.net.example.com", "x@example.com"] {
            assert!(!permitido(&c, fora), "{fora}");
        }
        // Fora da regra, nada sai, nem para os de dentro, e a resposta diz quem libera.
        let mut p = pedido("colega@example.org", "oi");
        p.cc = vec!["outro@example.org".into()];
        let e = recusado(enviar_pela(&c, &p, PRAZO));
        assert_eq!((e.motivo, e.servidor), ("destinatario", false));
        assert!(e.detalhe.contains("outro@example.org") && e.detalhe.contains("folha E-mail"), "{}", e.detalhe);
        assert_eq!(e.recusados, [json!({ "endereco": "outro@example.org", "motivo": "fora da regra da conta" })]);
        // "Permitir qualquer destinatário" libera; desligada, a conta não manda nada.
        c.qualquer = true;
        assert!(permitido(&c, "x@example.com"));
        c.ligada = false;
        assert_eq!(recusado(enviar_pela(&c, &p, PRAZO)).motivo, "desligada");
    }

    #[test]
    fn quebra_de_linha_nunca_entra_num_cabecalho() {
        let _c = casa("email-cabecalho");
        let c = conta("A");
        for assunto in ["Oi\r\nBcc: outro@example.org", "Oi\nBcc: outro@example.org", "Oi\rX", "Oi\u{2028}X", "Oi\u{7}"] {
            let mut p = pedido("eu@example.com", "oi");
            p.assunto = assunto.into();
            let e = recusado(enviar_pela(&c, &p, PRAZO));
            assert_eq!(e.motivo, "cabecalho", "{assunto:?}: {}", e.detalhe);
        }
        let mut x = conta("A");
        x.exibicao = "Eu\r\nBcc: outro@example.org".into();
        assert!(validar(x).unwrap_err().contains("quebra de linha"));
        assert!(rotulo("a\nb").is_err() && rotulo("a\"b").is_err() && rotulo("  ").is_err());
        for a in ["eu@example.com\r\nBcc: x@example.org", "eu@example.com\nx", "eu @example.com", "eu@exämple.com", "<eu@example.com>", "eu", ""] {
            assert!(endereco(a).is_err(), "{a:?}");
        }
        // A quebra de linha é recusada por ser quebra de linha, antes de o endereço ser lido.
        for a in ["eu@example.com\r\nBcc: x@example.org", "\r\nx@example.org", "eu@example.com\r"] {
            assert!(endereco(a).unwrap_err().contains("quebra de linha"), "{a:?}");
        }
        let mut p = pedido("eu@example.com,\r\noutro@example.org", "oi");
        assert_eq!(recusado(enviar_pela(&c, &p, PRAZO)).motivo, "endereco");
        p.para = vec!["eu@example.com".into()];
        p.cc = vec!["x@example.org\nBcc: y@example.org".into()];
        assert_eq!(recusado(enviar_pela(&c, &p, PRAZO)).motivo, "endereco");
    }

    #[test]
    fn a_conta_guardada_e_conferida_campo_a_campo() {
        assert!(validar(conta("A")).is_ok());
        for (campo, mexe) in [
            ("porta", Box::new(|c: &mut Conta| c.porta = 0) as Box<dyn Fn(&mut Conta)>),
            ("servidor", Box::new(|c: &mut Conta| c.servidor = "smtp.example.com; rm".into())),
            ("servidor", Box::new(|c: &mut Conta| c.servidor = "-o.example.com".into())),
            ("usuario", Box::new(|c: &mut Conta| c.usuario = " ".into())),
            ("por hora", Box::new(|c: &mut Conta| c.por_hora = 0)),
            ("por dia", Box::new(|c: &mut Conta| c.por_dia = 5001)),
            ("MB", Box::new(|c: &mut Conta| c.tamanho_mb = 51)),
        ] {
            let mut c = conta("A");
            mexe(&mut c);
            assert!(validar(c).is_err(), "{campo}");
        }
        assert_eq!(validar(Conta { servidor: " SMTP.Example.com ".into(), ..conta("A") }).unwrap().servidor, "smtp.example.com");
    }

    #[test]
    fn o_limite_por_hora_e_por_dia_vale_para_cada_conta() {
        let _c = casa("email-limite");
        let a = Conta { por_hora: 2, por_dia: 3, ..conta("A") };
        let t = 1_800_000_000;
        reservar(&a, t).unwrap();
        reservar(&a, t + 10).unwrap();
        assert!(reservar(&a, t + 20).unwrap_err().contains("na última hora"));
        // Outra conta tem o dela.
        reservar(&conta("B"), t + 20).unwrap();
        // Passada a hora da primeira, abre uma vaga; o dia segura a quarta.
        reservar(&a, t + 3_600).unwrap();
        assert!(reservar(&a, t + 7_300).unwrap_err().contains("nas últimas 24 h"));
        assert_eq!(usados(&ler_usos(), "a", t + 7_300), (0, 3));
        // Um dia depois, livre.
        reservar(&a, t + 90_000).unwrap();
        assert_eq!(usados(&ler_usos(), "A", t + 90_000), (1, 1));
    }

    #[test]
    fn anexo_de_lugar_de_segredo_nao_sai() {
        let c = casa("email-anexo");
        let projeto = c.raiz.join("projeto");
        let escreve = |p: PathBuf, texto: &str| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, texto).unwrap();
            p.to_string_lossy().into_owned()
        };
        let comum = escreve(projeto.join("relatorio.pdf"), "%PDF-1.4 de mentira");
        let mut resta = 1 << 20;
        let a = anexo(&comum, &mut resta).unwrap();
        assert_eq!((a.nome.as_str(), a.dados.len()), ("relatorio.pdf", 19));
        assert_eq!(resta, (1 << 20) - 19);
        let chave = "-----BEGIN OPENSSH PRIVATE KEY-----\nAAAA\n-----END OPENSSH PRIVATE KEY-----\n";
        let protegidos = [
            escreve(c.raiz.join(".ssh/id_ed25519"), chave),
            escreve(c.raiz.join(".ssh/config"), "Host x"),
            escreve(c.raiz.join(".claude/contas/fixas/a.json"), "{}"),
            escreve(c.raiz.join(".claude/keep/emails/contas.json"), "{}"),
            escreve(c.raiz.join("Library/Keychains/login.keychain-db"), "x"),
            escreve(c.raiz.join(".aws/credentials"), "x"),
            escreve(c.raiz.join(".claude.json"), "{}"),
            escreve(projeto.join(".env"), "TOKEN=x"),
            escreve(projeto.join(".env.local"), "TOKEN=x"),
            escreve(projeto.join("credentials.json"), "{}"),
            escreve(projeto.join("notas.txt"), chave),
        ];
        for p in &protegidos {
            let e = anexo(p, &mut resta).err().unwrap_or_else(|| panic!("{p} saiu"));
            assert!(e.contains("recusado"), "{p}: {e}");
        }
        // Um link para um lugar de segredo vale pelo destino, com qualquer nome.
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(c.raiz.join(".ssh/config"), projeto.join("leia-me.txt")).unwrap();
            let link = projeto.join("leia-me.txt").to_string_lossy().into_owned();
            assert!(anexo(&link, &mut resta).err().unwrap().contains("SSH"));
            std::os::unix::fs::symlink(c.raiz.join(".ssh"), projeto.join("pasta")).unwrap();
            let dentro = projeto.join("pasta/config").to_string_lossy().into_owned();
            assert!(anexo(&dentro, &mut resta).err().unwrap().contains("SSH"));
        }
        // Pasta, arquivo que não existe e o que passa do tamanho também não.
        assert!(anexo(&projeto.to_string_lossy(), &mut resta).err().unwrap().contains("não é um arquivo comum"));
        assert!(anexo(&projeto.join("nada").to_string_lossy(), &mut resta).is_err());
        let mut pouco = 5;
        assert!(anexo(&comum, &mut pouco).err().unwrap().contains("passa do tamanho"));
        assert_eq!(pouco, 5);
    }

    #[test]
    fn a_senha_nunca_vai_na_linha_de_comando() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        for args in [a(&["--senha", "x"]), a(&["--senha=x"]), a(&["--password", "x"]), a(&["--conta", "A", "--pass=x"])] {
            let e = opcoes(&args, &["conta", "editar"]).unwrap_err();
            assert!(e.contains("nunca vai na linha de comando"), "{args:?}: {e}");
        }
        let op = opcoes(&a(&["--para", "a@example.com", "--para=b@example.com", "--html", "--assunto", "--x"]), &["para", "html", "assunto"]);
        assert_eq!(
            op.unwrap(),
            [("para", "a@example.com"), ("para", "b@example.com"), ("html", ""), ("assunto", "--x")].map(|(a, b)| (a.to_string(), b.to_string()))
        );
        assert!(opcoes(&a(&["--anexo", "x"]), &["para"]).is_err());
        assert!(opcoes(&a(&["--para"]), &["para"]).is_err());
    }

    #[test]
    fn de_uma_aba_a_ia_nao_muda_a_conta() {
        let _c = casa("email-aba");
        let antes: Vec<_> = ["KEEP_WORKSPACE", "CLAUDECODE"].iter().map(|v| (*v, std::env::var_os(v))).collect();
        // SAFETY: a trava da casa garante um teste por vez mexendo no ambiente.
        let poe = |v: &str, valor: Option<&std::ffi::OsStr>| match valor {
            Some(x) => unsafe { std::env::set_var(v, x) },
            None => unsafe { std::env::remove_var(v) },
        };
        poe("KEEP_WORKSPACE", None);
        poe("CLAUDECODE", None);
        for comando in ["guardar", "ligar", "padrao", "apagar", "desligar", "enviar", "testar", "contas"] {
            assert!(mudanca_de_uma_aba(comando).is_none(), "{comando}, fora de uma aba");
        }
        for (var, valor) in [("KEEP_WORKSPACE", "w1"), ("CLAUDECODE", "1")] {
            poe(var, Some(std::ffi::OsStr::new(valor)));
            for comando in ["guardar", "ligar", "padrao", "apagar"] {
                let e = mudanca_de_uma_aba(comando).unwrap_or_else(|| panic!("{comando} com {var}"));
                assert!(e.contains("folha E-mail"), "{e}");
            }
            for comando in ["desligar", "enviar", "testar", "contas", "enviados"] {
                assert!(mudanca_de_uma_aba(comando).is_none(), "{comando} com {var}");
            }
            poe(var, None);
        }
        for (var, valor) in antes {
            poe(var, valor.as_deref());
        }
    }

    #[test]
    fn o_texto_do_servidor_sai_sem_a_senha() {
        use base64::Engine as _;
        let b = base64::engine::general_purpose::STANDARD;
        let t = format!("535 errado (s3nh@)\r\n{} {}", b.encode("s3nh@"), b.encode("\0eu@example.com\0s3nh@"));
        let m = mascarar(&t, "eu@example.com", "s3nh@");
        assert!(!m.contains("s3nh@") && !m.contains(&b.encode("s3nh@")) && !m.contains('\r'), "{m}");
        assert_eq!(m.matches("********").count(), 3, "{m}");
        assert_eq!(mascarar("nada", "u", ""), "nada");
    }

    /// O cofre de mentira (a pasta de `casa`) e o `security` que anota a própria linha de comando.
    #[cfg(target_os = "macos")]
    fn item(c: &crate::contas::testes::Casa, nome: &str) -> Option<String> {
        std::fs::read_to_string(c.raiz.join("chaveiro").join(servico(nome))).ok()
    }

    #[cfg(target_os = "macos")]
    fn anota_o_security(c: &crate::contas::testes::Casa) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let log = c.raiz.join("security.argv");
        let real = std::env::var("KEEP_IA_SECURITY").unwrap();
        let script = c.raiz.join("security-anotado");
        std::fs::write(&script, format!("#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\nexec '{real}' \"$@\"\n", log.display())).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        // SAFETY: a trava da casa garante um teste por vez mexendo no ambiente.
        unsafe { std::env::set_var("KEEP_IA_SECURITY", &script) };
        log
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn contas_guardam_a_senha_so_no_cofre_e_o_cofre_acompanha() {
        let c = casa("email-contas");
        let log = anota_o_security(&c);
        assert!(aviso().is_none());
        let base = json!({
            "nome": "Trabalho", "endereco": "eu@example.com", "exibicao": "Eu Mesmo", "servidor": "smtp.example.com",
            "porta": 587, "seguranca": "starttls", "usuario": "eu@example.com",
            "permitidos": "Colega@example.org; example.net",
        });
        assert!(guardar(&base, None).unwrap_err().contains("falta a senha"));
        let com = |v: &Value, senha: &str| {
            let mut v = v.clone();
            v["senha"] = json!(senha);
            v
        };
        assert!(guardar(&com(&base, &"x".repeat(SENHA_MAX + 1)), None).unwrap_err().contains("até 512 bytes"));
        assert!(guardar(&com(&base, "a\nb"), None).is_err());
        guardar(&com(&base, "s3nh@ de app"), None).unwrap();
        let mut pessoal = com(&base, "outra");
        pessoal["nome"] = json!("Pessoal");
        pessoal["endereco"] = json!("eu@example.net");
        guardar(&pessoal, None).unwrap();
        assert!(guardar(&com(&base, "y"), None).unwrap_err().contains("já há uma conta"));

        let cadastro = ler().unwrap();
        assert_eq!(cadastro.padrao, "Trabalho");
        assert_eq!(cadastro.contas[0].permitidos, ["colega@example.org", "@example.net"]);
        assert_eq!((cadastro.contas[0].por_hora, cadastro.contas[0].por_dia, cadastro.contas[0].tamanho_mb), (30, 100, 10));
        assert!(cadastro.contas.iter().all(|c| c.ligada && !c.qualquer));
        // A senha só no cofre, nunca no cadastro nem na linha de comando do `security`.
        let texto = std::fs::read_to_string(arquivo()).unwrap();
        assert!(!texto.contains("s3nh@") && !texto.contains("outra"), "{texto}");
        assert_eq!(item(&c, "Trabalho").as_deref(), Some(r#"{"senha":"s3nh@ de app"}"#));
        let hex: String = "s3nh@ de app".bytes().map(|b| format!("{b:02x}")).collect();
        let argv = std::fs::read_to_string(&log).unwrap();
        assert!(argv.contains("-i") && !argv.contains(&hex) && !argv.contains("s3nh@"), "{argv}");
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(arquivo()).unwrap().permissions().mode() & 0o777, 0o600);

        // O gancho diz as contas ligadas uma vez por conversa, sem senha.
        let aviso1 = aviso_do_gancho("sessao-1").expect("o aviso");
        assert!(aviso1.contains("ia email enviar") && aviso1.contains("“Trabalho” (eu@example.com, a padrão)"), "{aviso1}");
        assert!(aviso1.contains("“Pessoal” (eu@example.net)") && !aviso1.contains("s3nh@"), "{aviso1}");
        assert!(aviso_do_gancho("sessao-1").is_none());
        assert!(aviso_do_gancho("sessao-2").is_some());

        // Editar sem senha mantém a guardada; renomear leva o item do cofre e a padrão junto.
        let mut nova = base.clone();
        nova["nome"] = json!("Firma");
        nova["por_hora"] = json!(5);
        guardar(&nova, Some("trabalho")).unwrap();
        assert!(item(&c, "Trabalho").is_none());
        assert_eq!(item(&c, "Firma").as_deref(), Some(r#"{"senha":"s3nh@ de app"}"#));
        let cadastro = ler().unwrap();
        assert_eq!((cadastro.padrao.as_str(), cadastro.contas[0].por_hora), ("Firma", 5));
        assert!(aviso_do_gancho("sessao-1").expect("renomeada, dita de novo").contains("“Firma”"));
        assert!(guardar(&pessoal, Some("Firma")).unwrap_err().contains("já há uma conta “Pessoal”"));

        // Desligada, some do aviso e o envio recusa; ligar devolve.
        mudar("Firma", |c, i| c.contas[i].ligada = false).unwrap();
        assert!(!aviso().unwrap().contains("Firma"));
        let (_, r) = enviar_com(&Pedido { conta: Some("firma".into()), ..pedido("eu@example.com", "oi") }, PRAZO);
        assert_eq!(recusado(r).motivo, "desligada");
        mudar("Firma", |c, i| c.contas[i].ligada = true).unwrap();

        // Sem --conta, com duas e uma padrão, vai a padrão; a que não existe recusa dizendo as que há.
        let cadastro = ler().unwrap();
        assert_eq!(escolher(&cadastro, None).unwrap().nome, "Firma");
        assert!(escolher(&cadastro, Some("nada")).unwrap_err().contains("“Firma”, “Pessoal”"));

        // Apagar tira o item do cofre; a padrão passa para a que fica; sem contas, nada de aviso.
        apagar("FIRMA").unwrap();
        assert!(item(&c, "Firma").is_none());
        assert_eq!(ler().unwrap().padrao, "Pessoal");
        apagar("Pessoal").unwrap();
        assert!(item(&c, "Pessoal").is_none() && ler().unwrap().contas.is_empty() && aviso().is_none());
        let (_, r) = enviar_com(&pedido("eu@example.com", "oi"), PRAZO);
        assert!(recusado(r).detalhe.contains("não há conta de e-mail cadastrada"));
    }

    /// O servidor SMTP de mentira (`tools/email-test/smtp-falso.py`), em 127.0.0.1, com o certificado de uma
    /// autoridade de teste que só esta casa conhece.
    #[cfg(target_os = "macos")]
    struct Falso {
        filho: std::process::Child,
        pasta: PathBuf,
        porta: u16,
    }

    #[cfg(target_os = "macos")]
    impl Drop for Falso {
        fn drop(&mut self) {
            let _ = self.filho.kill();
            let _ = self.filho.wait();
        }
    }

    #[cfg(target_os = "macos")]
    const SMTP_FALSO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/email-test/smtp-falso.py");

    #[cfg(target_os = "macos")]
    fn certificados(c: &crate::contas::testes::Casa) {
        let pasta = c.raiz.join("certs");
        let st = std::process::Command::new("python3").arg(SMTP_FALSO).arg("certs").arg(&pasta).status().expect("python3");
        assert!(st.success(), "os certificados de teste não saíram");
        // SAFETY: a trava da casa garante um teste por vez mexendo no ambiente.
        unsafe { std::env::set_var("KEEP_IA_TESTE_EMAIL_CA", pasta.join("ca.pem")) };
    }

    #[cfg(target_os = "macos")]
    fn falso(c: &crate::contas::testes::Casa, nome: &str, args: &[&str]) -> Falso {
        let pasta = c.raiz.join(nome);
        std::fs::create_dir_all(&pasta).unwrap();
        for f in ["servidor.pem", "servidor.key", "intruso.pem", "intruso.key"] {
            std::fs::copy(c.raiz.join("certs").join(f), pasta.join(f)).unwrap();
        }
        let filho = std::process::Command::new("python3")
            .arg(SMTP_FALSO)
            .arg("servir")
            .arg(&pasta)
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .spawn()
            .expect("python3");
        let fim = std::time::Instant::now() + Duration::from_secs(15);
        loop {
            if let Some(porta) = std::fs::read_to_string(pasta.join("porta")).ok().and_then(|p| p.trim().parse().ok()) {
                return Falso { filho, pasta, porta };
            }
            assert!(std::time::Instant::now() < fim, "o servidor falso não subiu");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    #[cfg(target_os = "macos")]
    impl Falso {
        fn comandos(&self) -> String {
            std::fs::read_to_string(self.pasta.join("comandos.log")).unwrap_or_default()
        }
        fn mensagem(&self, n: u32) -> Option<Value> {
            let texto = std::fs::read_to_string(self.pasta.join(format!("msg-{n}.json"))).ok()?;
            serde_json::from_str(&texto).ok()
        }
    }

    #[cfg(target_os = "macos")]
    fn cadastra(nome: &str, f: &Falso, seguranca: &str, senha: &str) {
        let v = json!({
            "nome": nome, "endereco": "eu@example.com", "exibicao": "Eu Mesmo", "servidor": "localhost", "porta": f.porta,
            "seguranca": seguranca, "usuario": "eu@example.com", "permitidos": ["colega@example.org", "@example.net"],
            "senha": senha,
        });
        let editar = posicao(&ler().unwrap().contas, nome).map(|_| nome.to_string());
        guardar(&v, editar.as_deref()).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn envia_pelo_servidor_falso_com_tls_e_registra_sem_o_corpo() {
        let c = casa("email-envio");
        certificados(&c);
        let f = falso(&c, "starttls", &["--recusar", "sumiu@example.net"]);
        cadastra("Trabalho", &f, "starttls", "s3nh@ de app");
        let projeto = c.raiz.join("projeto");
        std::fs::create_dir_all(&projeto).unwrap();
        std::fs::write(projeto.join("dados.csv"), "a,b\n1,2\n").unwrap();

        let p = Pedido {
            para: vec!["colega@example.org, sumiu@example.net".into()],
            cc: vec!["eu@example.com".into()],
            assunto: "Relatório de hoje".into(),
            corpo: "Ola,\n.\nlinha depois do ponto sozinho\nsegredo-do-corpo\n".into(),
            anexos: vec![projeto.join("dados.csv").to_string_lossy().into_owned()],
            ..Pedido::default()
        };
        let r = enviar_e_registrar(&p, PRAZO);
        assert_eq!(r["enviado"], true, "{r}");
        assert_eq!(r["aceitos"], json!(["colega@example.org", "eu@example.com"]), "{r}");
        assert_eq!(r["recusados"][0]["endereco"], "sumiu@example.net", "{r}");
        assert!(r["recusados"][0]["motivo"].as_str().unwrap().contains("550"), "{r}");
        let id = r["id"].as_str().unwrap();
        assert!(id.starts_with('<') && id.ends_with("@example.com>"), "{id}");

        // O servidor recebeu o login só depois do TLS, e a mensagem inteira.
        let m = f.mensagem(1).expect("a mensagem chegou");
        assert_eq!((m["tls"].clone(), m["usuario"].clone(), m["senha"].clone()), (json!(true), json!("eu@example.com"), json!("s3nh@ de app")));
        assert_eq!(m["de"], "eu@example.com");
        assert_eq!(m["para"], json!(["colega@example.org", "eu@example.com"]));
        let dados = m["dados"].as_str().unwrap();
        for parte in ["From: \"Eu Mesmo\" <eu@example.com>", "To: colega@example.org, sumiu@example.net", "Cc: eu@example.com", "Subject: =?utf-8?", "linha depois do ponto sozinho", "filename=\"dados.csv\""] {
            assert!(dados.contains(parte), "faltou {parte:?} em {dados}");
        }
        assert!(dados.contains(&format!("Message-ID: {id}")), "{dados}");
        assert!(dados.contains("\r\n.\r\nlinha depois"), "o ponto sozinho numa linha não pode encerrar a mensagem: {dados}");
        assert!(!dados.contains("Bcc"), "{dados}");
        let comandos = f.comandos();
        assert!(comandos.contains("STARTTLS\n") && comandos.contains("AUTH PLAIN tls=sim"), "{comandos}");
        assert!(comandos.starts_with("EHLO [127.0.0.1]"), "o EHLO não diz o nome do computador: {comandos}");

        // O registro tem quem, quando e o resultado; nunca o corpo nem o anexo.
        let lido = std::fs::read_to_string(registro()).unwrap();
        let linha: Value = serde_json::from_str(lido.lines().last().unwrap()).unwrap();
        assert_eq!((linha["resultado"].clone(), linha["conta"].clone(), linha["anexos"].clone()), (json!("enviado"), json!("Trabalho"), json!(1)));
        assert_eq!(linha["para"], json!(["colega@example.org", "sumiu@example.net"]));
        assert_eq!(linha["assunto"], "Relatório de hoje");
        assert!(!lido.contains("segredo-do-corpo") && !lido.contains("dados.csv") && !lido.contains("s3nh@"), "{lido}");
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(registro()).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(ultimos(5)[0]["id"], id);

        // Fora da regra: recusado aqui, sem conexão nenhuma, e registrado como recusado.
        let antes = f.comandos();
        let r = enviar_e_registrar(&pedido("outro@example.com", "oi"), PRAZO);
        assert_eq!((r["enviado"].clone(), r["motivo"].clone()), (json!(false), json!("destinatario")), "{r}");
        assert_eq!(f.comandos(), antes);
        assert_eq!(ultimos(1)[0]["resultado"], "recusado");

        // O limite conta o que saiu: com 1 por hora, o segundo envio para antes do servidor.
        let mut v = serde_json::to_value(&ler().unwrap().contas[0]).unwrap();
        v["por_hora"] = json!(1);
        guardar(&v, Some("Trabalho")).unwrap();
        let r = enviar_e_registrar(&pedido("colega@example.org", "de novo"), PRAZO);
        assert_eq!(r["motivo"], "limite", "{r}");
        assert!(r["detalhe"].as_str().unwrap().contains("próxima vaga abre às"), "{r}");
        assert!(f.mensagem(2).is_none());

        // O teste da folha manda para o próprio endereço, mesmo com a conta desligada.
        v["por_hora"] = json!(30);
        v["ligada"] = json!(false);
        guardar(&v, Some("Trabalho")).unwrap();
        let t = enviar_e_registrar(
            &Pedido { conta: Some("Trabalho".into()), para: vec!["eu@example.com".into()], corpo: "teste".into(), teste: true, ..Pedido::default() },
            PRAZO,
        );
        assert_eq!(t["enviado"], true, "{t}");
        assert_eq!(f.mensagem(2).unwrap()["para"], json!(["eu@example.com"]));
        assert_eq!(ultimos(1)[0]["teste"], true);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn sem_tls_conferido_a_senha_nao_sai() {
        let c = casa("email-tls");
        certificados(&c);

        // TLS desde o primeiro byte (a 465) também serve.
        let direto = falso(&c, "direto", &["--modo", "tls"]);
        cadastra("A", &direto, "tls", "s3nh@");
        let r = enviar_e_registrar(&pedido("eu@example.com", "oi"), PRAZO);
        assert_eq!(r["enviado"], true, "{r}");
        assert_eq!(direto.mensagem(1).unwrap()["tls"], true);

        // Um servidor que não oferece STARTTLS não recebe a senha.
        let rebaixado = falso(&c, "sem-tls", &["--modo", "sem-tls"]);
        cadastra("A", &rebaixado, "starttls", "s3nh@");
        let r = enviar_e_registrar(&pedido("eu@example.com", "oi"), PRAZO);
        assert_eq!(r["motivo"], "tls", "{r}");
        assert!(!rebaixado.comandos().contains("AUTH"), "{}", rebaixado.comandos());

        // Nem um com o certificado de outro (que se assina sozinho), em STARTTLS ou em TLS direto.
        for (modo, seguranca) in [("starttls", "starttls"), ("tls", "tls")] {
            let intruso = falso(&c, &format!("intruso-{modo}"), &["--modo", modo, "--intruso"]);
            cadastra("A", &intruso, seguranca, "s3nh@");
            let r = enviar_e_registrar(&pedido("eu@example.com", "oi"), PRAZO);
            assert_eq!((r["enviado"].clone(), r["motivo"].clone()), (json!(false), json!("tls")), "{modo}: {r}");
            assert!(!intruso.comandos().contains("AUTH"), "{modo}: {}", intruso.comandos());
        }

        // Fora da casa de teste, a autoridade de teste não vale: nem o servidor "certo" passa.
        let certo = falso(&c, "certo", &[]);
        cadastra("A", &certo, "starttls", "s3nh@");
        // SAFETY: a trava da casa garante um teste por vez mexendo no ambiente.
        unsafe { std::env::remove_var("KEEP_IA_TESTE_EMAIL_CA") };
        let r = enviar_e_registrar(&pedido("eu@example.com", "oi"), PRAZO);
        assert_eq!(r["motivo"], "tls", "{r}");
        assert!(!certo.comandos().contains("AUTH"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn login_recusado_e_servidor_mudo_dizem_o_motivo_sem_a_senha() {
        let c = casa("email-login");
        certificados(&c);
        let f = falso(&c, "senha", &["--senha", "a-certa"]);
        cadastra("A", &f, "starttls", "s3nh@-errada");
        let r = enviar_e_registrar(&pedido("eu@example.com", "oi"), PRAZO);
        assert_eq!(r["motivo"], "login", "{r}");
        let detalhe = r["detalhe"].as_str().unwrap();
        assert!(detalhe.contains("535") && detalhe.contains("********") && !detalhe.contains("s3nh@"), "{detalhe}");
        let lido = std::fs::read_to_string(registro()).unwrap();
        assert!(!lido.contains("s3nh@") && lido.contains("\"falhou\""), "{lido}");

        let mudo = falso(&c, "mudo", &["--mudo"]);
        cadastra("A", &mudo, "starttls", "s3nh@");
        let inicio = std::time::Instant::now();
        let r = enviar_e_registrar(&pedido("eu@example.com", "oi"), Duration::from_secs(2));
        assert_eq!((r["enviado"].clone(), r["motivo"].clone()), (json!(false), json!("conexao")), "{r}");
        assert!(inicio.elapsed() < Duration::from_secs(10), "{:?}", inicio.elapsed());
    }
}
