//! A aprovação de cada uso de uma senha do Keep (pedido de 13/12/2026): o `keep ia senha usar` só roda o comando
//! depois que a pessoa permite, numa janela do app do Keep, e a IA nunca vê a senha.
//!
//! O app sobe `keep ia senha aprovar` ao abrir e o mantém enquanto vive. Ele atende no `~/.claude/contas/.senha.sock`
//! (onde a IA presa à pasta do workspace também chega), acha a aba de quem pede pelo pid do outro lado da conexão (não
//! pelo que o pedido diz), manda a pergunta ao app numa linha da saída padrão e espera a resposta numa linha da
//! entrada, até 120 s; sem ela, é não. A permissão de 15 min, por aba (o shell dela) e por senha, vive só na memória
//! dele: some quando a aba fecha (o shell é outro) e quando o app sai (a entrada fecha e ele sai junto). Quem pede
//! confere que quem atende é filho do app do Keep de onde ele mesmo veio. O registro de cada decisão (quando, aba,
//! nome da senha, comando, decisão) fica em `senha-usos.log` no estado do Keep; a senha nunca passa por aqui.
//!
//! ```text
//! pedido (keep ia senha usar → socket)     {"senha": "<nome>", "comando": "<o literal que vai rodar>"}
//! resposta (socket → keep ia senha usar)    {"decisao": "permitido" | "negado" | "sem-resposta"}
//! pergunta (aprovar → app, saída padrão)    {"id": 1, "workspace": "W" | null, "aba": 3 | null, "senha": …, "comando": …}
//!                                           {"fechar": 1}: a espera acabou, a janela sai
//! resposta (app → aprovar, entrada padrão)  {"id": 1, "decisao": "uma" | "15min" | "negar"}
//! ```

// Fora do unix só o `pedir` (que recusa) e o `servir` (que sai) valem: o servidor fica sem uso.
#![cfg_attr(not(unix), allow(dead_code))]

use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::{Mutex, mpsc};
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

/// Quem atende é filho do app do Keep de onde este `keep` veio (`Keep.app/Contents/Resources/keep` e
/// `Keep.app/Contents/MacOS/Keep`): outro programa no socket não aprova nada.
#[cfg(unix)]
pub(crate) fn servidor_do_app(pid: u32) -> bool {
    #[cfg(target_os = "macos")]
    {
        let app = std::env::current_exe()
            .and_then(|e| e.canonicalize())
            .ok()
            .and_then(|e| Some(e.parent()?.parent()?.join("MacOS/Keep")));
        app.is_some() && app == crate::processos::pai(pid).and_then(executavel)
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

/// O lado do app: os pedidos esperando resposta, as permissões de 15 min e por onde se pergunta ao app.
pub(crate) struct Servidor {
    pendentes: Mutex<HashMap<u64, mpsc::Sender<String>>>,
    permissoes: Mutex<HashMap<(Aba, String), Instant>>,
    app: Mutex<Box<dyn Write + Send>>,
    proximo: Mutex<u64>,
    espera: Duration,
    aba_de: Box<dyn Fn(u32) -> Option<Aba> + Send + Sync>,
}

impl Servidor {
    pub(crate) fn novo(
        espera: Duration, aba_de: impl Fn(u32) -> Option<Aba> + Send + Sync + 'static, app: impl Write + Send + 'static,
    ) -> Self {
        Servidor {
            pendentes: Mutex::default(),
            permissoes: Mutex::default(),
            app: Mutex::new(Box::new(app)),
            proximo: Mutex::new(0),
            espera,
            aba_de: Box::new(aba_de),
        }
    }

    fn ao_app(&self, v: Value) {
        let mut app = self.app.lock().unwrap_or_else(|e| e.into_inner());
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
        let aba = keep_proto::net::peer_pid(&s).and_then(|p| (self.aba_de)(p));
        let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
        let mut linha = String::new();
        if std::io::BufReader::new(&s).read_line(&mut linha).is_err() {
            return;
        }
        let pedido: Value = serde_json::from_str(&linha).unwrap_or_default();
        let (Some(nome), Some(comando)) = (pedido["senha"].as_str(), pedido["comando"].as_str()) else { return };
        let (decisao, como) = self.decidir(aba.as_ref(), nome, comando);
        registrar(aba.as_ref(), nome, comando, como);
        let _ = s.write_all(format!("{}\n", json!({ "decisao": decisao })).as_bytes());
    }

    /// A decisão (`PERMITIDO`, `NEGADO`, `SEM_RESPOSTA`) e como se chegou a ela, para o registro.
    fn decidir(&self, aba: Option<&Aba>, nome: &str, comando: &str) -> (&'static str, &'static str) {
        let chave = aba.map(|a| (a.clone(), nome.to_string()));
        if let Some(chave) = &chave {
            let mut permissoes = self.permissoes.lock().unwrap_or_else(|e| e.into_inner());
            permissoes.retain(|_, ate| *ate > Instant::now());
            if permissoes.contains_key(chave) {
                return (PERMITIDO, "permitido (15 min em vigor)");
            }
        }
        let id = {
            let mut n = self.proximo.lock().unwrap_or_else(|e| e.into_inner());
            *n += 1;
            *n
        };
        let (tx, rx) = mpsc::channel();
        self.pendentes.lock().unwrap_or_else(|e| e.into_inner()).insert(id, tx);
        let (ws, numero) = (aba.map(|a| a.ws.as_str()), aba.map(|a| a.id));
        self.ao_app(json!({ "id": id, "workspace": ws, "aba": numero, "senha": nome, "comando": comando }));
        let resposta = rx.recv_timeout(self.espera);
        self.pendentes.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
        match resposta.as_deref() {
            Ok("uma") => (PERMITIDO, "permitido uma vez"),
            Ok("15min") => match chave {
                Some(chave) => {
                    let ate = Instant::now() + QUINZE_MIN;
                    self.permissoes.lock().unwrap_or_else(|e| e.into_inner()).insert(chave, ate);
                    (PERMITIDO, "permitido por 15 min")
                }
                // Fora das abas do Keep não há a quem dar os 15 min.
                None => (PERMITIDO, "permitido uma vez"),
            },
            Ok(_) => (NEGADO, "negado"),
            Err(_) => {
                self.ao_app(json!({ "fechar": id }));
                (SEM_RESPOSTA, "sem resposta")
            }
        }
    }

    /// As respostas do app, uma por linha, até a entrada fechar.
    pub(crate) fn respostas(&self, entrada: impl BufRead) {
        for linha in entrada.lines().map_while(Result::ok) {
            let v: Value = serde_json::from_str(&linha).unwrap_or_default();
            let (Some(id), Some(decisao)) = (v["id"].as_u64(), v["decisao"].as_str()) else { continue };
            if let Some(tx) = self.pendentes.lock().unwrap_or_else(|e| e.into_inner()).get(&id) {
                let _ = tx.send(decisao.to_string());
            }
        }
    }
}

fn registrar(aba: Option<&Aba>, nome: &str, comando: &str, decisao: &str) {
    let linha = json!({
        "quando": chrono::Local::now().format("%d/%m/%Y %H:%M:%S").to_string(),
        "workspace": aba.map(|a| a.ws.as_str()),
        "aba": aba.map(|a| a.id),
        "senha": nome,
        "comando": comando,
        "decisao": decisao,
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
