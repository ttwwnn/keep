//! As conversas em disco: a sessão viva de cada processo do Claude
//! (`~/.claude/sessions/<pid>.json`), a continuação de uma conversa que foi
//! para segundo plano, e se uma conversa do Claude ou do Codex existe (com
//! mensagem) para ser retomada.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use regex::Regex;
use serde_json::Value;

use crate::{caminhos, processos, tela};

/// Uma sessão do Claude, como ele mesmo a anota.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessaoClaude {
    pub pid: u32,
    pub id: String,
    /// `interactive`, `bg`…
    pub tipo: String,
    /// `idle`, `busy`, `waiting`, `shell`.
    pub status: String,
    pub job: Option<String>,
    pub cwd: Option<String>,
    pub nome: Option<String>,
}

impl SessaoClaude {
    /// Trabalhando (um turno, ou um comando do shell dele).
    pub fn trabalhando(&self) -> bool {
        matches!(self.status.as_str(), "busy" | "shell")
    }

    /// Esperando uma resposta (permissão, pergunta).
    pub fn esperando(&self) -> bool {
        self.status == "waiting"
    }
}


/// O `procStart` que o Claude grava ("Sat Oct  3 22:57:57 2026", em UTC) é
/// o do processo dono do pid agora? Um pid reaproveitado deixa o arquivo
/// velho apontando para outro processo.
pub fn mesmo_processo(d: &Value, pid: u32) -> bool {
    let Some(p) = processos::um(pid) else { return false };
    if let Some(texto) = d.get("procStart").and_then(Value::as_str) {
        let normal = texto.split_whitespace().collect::<Vec<_>>().join(" ");
        if let Ok(t) = chrono::NaiveDateTime::parse_from_str(&normal, "%a %b %d %H:%M:%S %Y") {
            let s = t.and_utc().timestamp();
            let real = (p.inicio_ms / 1000) as i64;
            // UTC no macOS; a hora local, se alguma versão gravar assim.
            let local = chrono::Local
                .from_local_datetime(&t)
                .single()
                .map(|l| l.timestamp())
                .unwrap_or(s);
            return (s - real).abs() <= 2 || (local - real).abs() <= 2;
        }
    }
    // Sem como conferir: vale se o processo é um Claude.
    tela::programa(&p.nome) == tela::Programa::Claude
        || processos::argv(pid).is_some_and(|a| a.iter().any(|x| x.contains("claude")))
}

use chrono::TimeZone;

fn de_json(d: &Value, pid: u32) -> Option<SessaoClaude> {
    let texto = |k: &str| d.get(k).and_then(Value::as_str).map(str::to_string).filter(|s| !s.is_empty());
    Some(SessaoClaude {
        pid,
        id: texto("sessionId")?,
        tipo: texto("kind").unwrap_or_else(|| "interactive".into()),
        status: texto("status").unwrap_or_default(),
        job: texto("jobId"),
        cwd: texto("cwd"),
        nome: texto("name"),
    })
}

/// A sessão do processo `pid`, se ele é um Claude vivo com sessão anotada: na pasta de sessões de `~/.claude` ou na
/// da configuração de uma IA presa (`caminhos::pastas_de_sessoes`), esta só com o `cwd` dentro da pasta dela.
pub fn sessao_claude(pid: u32) -> Option<SessaoClaude> {
    sessao_claude_em(pid, &caminhos::pastas_de_sessoes())
}

fn sessao_claude_em(pid: u32, pastas: &[(PathBuf, Option<caminhos::Presa>)]) -> Option<SessaoClaude> {
    pastas.iter().find_map(|(pasta, presa)| {
        let texto = caminhos::le_sessao(&pasta.join(format!("{pid}.json")))?;
        let d: Value = serde_json::from_str(&texto).ok()?;
        let cwd = d.get("cwd").and_then(Value::as_str).unwrap_or_default();
        if !mesmo_processo(&d, pid) || !caminhos::sessao_da_presa(pid, cwd, presa.as_ref()) {
            return None;
        }
        de_json(&d, pid)
    })
}

/// Toda sessão do Claude viva, interativa ou em segundo plano.
pub fn sessoes_vivas() -> Vec<SessaoClaude> {
    let pastas = caminhos::pastas_de_sessoes();
    let mut pids: Vec<u32> = pastas
        .iter()
        .flat_map(|(pasta, _)| std::fs::read_dir(pasta).into_iter().flatten().flatten())
        .filter_map(|e| e.file_name().into_string().ok()?.strip_suffix(".json")?.parse().ok())
        .collect();
    pids.sort_unstable();
    pids.dedup();
    pids.into_iter().filter_map(|pid| sessao_claude_em(pid, &pastas)).collect()
}

/// A sessão viva que roda a conversa `id`, de qualquer processo.
pub fn sessao_viva(id: &str) -> Option<SessaoClaude> {
    sessoes_vivas().into_iter().find(|s| s.id == id)
}

/// A sessão em segundo plano do job `referencia` (id do job, da conversa
/// ou o começo dela).
pub fn job_vivo(referencia: &str) -> Option<SessaoClaude> {
    if referencia.is_empty() {
        return None;
    }
    sessoes_vivas().into_iter().find(|s| {
        s.tipo == "bg" && (s.job.as_deref() == Some(referencia) || s.id == referencia || s.id.starts_with(referencia))
    })
}

/// Os transcritos da conversa `id` do Claude (um por pasta de projeto).
pub fn transcritos_claude(id: &str) -> Vec<PathBuf> {
    let Ok(projetos) = std::fs::read_dir(caminhos::claude().join("projects")) else { return Vec::new() };
    projetos
        .filter_map(|e| {
            let p = e.ok()?.path().join(format!("{id}.jsonl"));
            p.is_file().then_some(p)
        })
        .collect()
}

/// O transcrito da conversa `id` do Claude, onde ela nasceu: um `--resume`
/// de outra pasta continua gravando no original (o mexido por último).
pub fn transcrito_claude(id: &str) -> Option<PathBuf> {
    transcritos_claude(id).into_iter().max_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok())
}

/// O modo de permissão que a conversa `id` do Claude gravou por último no transcrito, com os nomes de
/// `tela::modo_no_rodape`: para a aba cuja tela não o mostra.
pub fn modo_claude(id: &str) -> Option<&'static str> {
    modo_no_transcrito(&transcrito_claude(id)?)
}

fn modo_no_transcrito(caminho: &Path) -> Option<&'static str> {
    const TIPO: &[u8] = b"\"type\":\"permission-mode\"";
    let mut modo = None;
    linhas_de_tras(caminho, |linha| {
        if !linha.windows(TIPO.len()).any(|w| w == TIPO) {
            return true;
        }
        // Uma fala pode citar a linha: só vale a que é dela mesma.
        let Ok(d) = serde_json::from_slice::<Value>(linha) else { return true };
        if d.get("type").and_then(Value::as_str) != Some("permission-mode") {
            return true;
        }
        modo = match d.get("permissionMode").and_then(Value::as_str) {
            Some("plan") => Some("plan"),
            Some("acceptEdits") => Some("acceptEdits"),
            Some("bypassPermissions" | "dontAsk") => Some("bypass"),
            Some("auto") => Some("auto"),
            _ => None,
        };
        false
    });
    modo
}

/// O que se lê de trás para a frente, por vez, e no máximo.
const BLOCO: u64 = 64 << 10;
const TETO_LEITURA: u64 = 16 << 20;

/// As falas da pessoa que são comandos locais (`/effort`, `!ls`): não são da
/// conversa com o modelo.
const COMANDO_LOCAL: &[&str] = &[
    "<command-name>",
    "<command-message>",
    "<local-command-stdout>",
    "<local-command-stderr>",
    "<local-command-caveat>",
    "<bash-input>",
    "<bash-stdout>",
    "<bash-stderr>",
];

/// O texto de uma fala do transcrito.
pub fn texto_da_fala(d: &Value) -> String {
    match d.get("message").and_then(|m| m.get("content")) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(itens)) => {
            itens.iter().filter_map(|i| i.get("text").and_then(Value::as_str)).collect::<Vec<_>>().join(" ")
        }
        _ => String::new(),
    }
}

/// Quando a fala foi gravada (ms); 0 sem carimbo.
pub fn carimbo_ms(d: &Value) -> u64 {
    d.get("timestamp")
        .and_then(Value::as_str)
        .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
        .map(|t| t.timestamp_millis().max(0) as u64)
        .unwrap_or(0)
}

/// As falas da conversa principal, da última para a primeira (`continued-in` também: o fim deste transcrito
/// deixou de ser o fim da conversa). Lê o arquivo de trás para a frente, em blocos, e para quando `f` diz.
pub fn falas_de_tras(caminho: &Path, mut f: impl FnMut(&Value) -> bool) {
    linhas_de_tras(caminho, |linha: &[u8]| -> bool {
        let tem_tipo = |t: &[u8]| linha.windows(t.len()).any(|w| w == t);
        if !tem_tipo(b"\"type\":\"user\"") && !tem_tipo(b"\"type\":\"assistant\"") && !tem_tipo(b"\"type\":\"continued-in\"") {
            return true;
        }
        let Ok(d) = serde_json::from_slice::<Value>(linha) else { return true };
        let tipo = d.get("type").and_then(Value::as_str).unwrap_or("");
        if tipo == "continued-in" {
            return f(&d);
        }
        if !matches!(tipo, "user" | "assistant") {
            return true;
        }
        if d.get("isSidechain").and_then(Value::as_bool) == Some(true) || d.get("isMeta").and_then(Value::as_bool) == Some(true) {
            return true;
        }
        if tipo == "user" {
            let t = texto_da_fala(&d);
            let t = t.trim_start();
            if COMANDO_LOCAL.iter().any(|c| t.starts_with(c)) {
                return true;
            }
        }
        f(&d)
    });
}

/// As linhas do arquivo, da última para a primeira: lê de trás para a frente, em blocos, até `f` dizer que basta ou
/// até o teto de leitura. Devolve se leu até o começo do arquivo.
pub fn linhas_de_tras(caminho: &Path, mut f: impl FnMut(&[u8]) -> bool) -> bool {
    let Ok(mut fh) = std::fs::File::open(caminho) else { return false };
    let Ok(tamanho) = fh.seek(SeekFrom::End(0)) else { return false };
    let mut pos = tamanho;
    let mut resto: Vec<u8> = Vec::new();
    let mut lidos = 0u64;
    while pos > 0 && lidos < TETO_LEITURA {
        let n = BLOCO.min(pos);
        pos -= n;
        lidos += n;
        let mut bloco = vec![0u8; n as usize];
        if fh.seek(SeekFrom::Start(pos)).is_err() || fh.read_exact(&mut bloco).is_err() {
            return false;
        }
        bloco.extend_from_slice(&resto);
        let mut partes: Vec<&[u8]> = bloco.split(|b| *b == b'\n').collect();
        // a primeira parte pode ser o fim de uma linha que começa no bloco anterior
        let primeira = if pos > 0 { partes.remove(0).to_vec() } else { Vec::new() };
        for linha in partes.iter().rev() {
            if !linha.is_empty() && !f(linha) {
                return false;
            }
        }
        resto = primeira;
    }
    pos == 0
}

/// A conversa parou no limite de uso da conta: a fala de erro que o Claude
/// Code grava quando o serviço recusa o pedido (`"error": "rate_limit"`).
#[derive(Clone, Debug, PartialEq)]
pub struct ParadaNoLimite {
    pub uuid: String,
    pub quando_ms: u64,
    /// A janela da conta que o serviço recusou (`five_hour`, `seven_day`) e
    /// quando ela recomeça, em segundos unix: o que ele disse
    /// (`quotaLimits`), sem ler a frase da tela. `None` no Claude Code que não
    /// grava isso, e no limite de um modelo só.
    pub janela: Option<String>,
    pub recomeca: Option<f64>,
    /// O limite é da conta inteira (o que tira a conta da fila): a janela
    /// recusada, ou, sem ela, a frase de sessão, semana ou uso que a tela
    /// também reconhece. O de um modelo só (Opus, Fable) não é.
    pub da_conta: bool,
    /// O que a frase diz da janela e do recomeço (`tela::recomeco_dito`, contado de quando ela foi dita), para o
    /// Claude que não grava o que o serviço disse: a conta fica esgotada até lá, e não só 5 min.
    pub dito: Option<(String, f64)>,
}

/// As janelas da conta inteira: as que tiram a conta da fila
/// (`uso::Linha::disponivel`).
const JANELAS_DA_CONTA: &[&str] = &["five_hour", "seven_day"];

/// A frase das versões que não gravam a janela recusada.
fn frase_de_limite(t: &str) -> bool {
    t.trim().starts_with("You've hit your ") && t.contains("limit")
}

/// Se a fala é a parada no limite de uso. Vale primeiro o que o serviço disse
/// (a recusa de uma janela da conta, gravada junto da fala), depois a frase
/// das versões antigas ("You've hit your session limit · resets 5:10pm").
/// A fala sintética de quando o Claude Code para pedindo créditos para o modelo, sem enviar o pedido
/// (`consent_unanswered`: a pergunta dos créditos ficou sem resposta; `model_requires_usage_credits`: o serviço
/// recusou). Numa conta com o Fable em dia é a trava de créditos que o processo guardou de antes
/// (`quente::vai_ao_fable`): só um processo novo a desfaz.
pub fn pediu_creditos(d: &Value) -> bool {
    matches!(d.get("apiError").and_then(Value::as_str), Some("consent_unanswered" | "model_requires_usage_credits"))
}

pub fn parada_no_limite(d: &Value) -> Option<ParadaNoLimite> {
    if d.get("type").and_then(Value::as_str) != Some("assistant")
        || d.get("error").and_then(Value::as_str) != Some("rate_limit")
    {
        return None;
    }
    let recusa = d
        .get("quotaLimits")
        .or_else(|| d.get("apiErrorParams").and_then(|p| p.get("rate_limit_info")))
        .filter(|i| i.get("status").and_then(Value::as_str) == Some("rejected"));
    let janela = recusa.and_then(|i| i.get("rateLimitType")).and_then(Value::as_str).filter(|t| JANELAS_DA_CONTA.contains(t));
    let texto = texto_da_fala(d);
    if janela.is_none() && !frase_de_limite(&texto) {
        return None;
    }
    let quando_ms = carimbo_ms(d);
    let da_conta = janela.is_some() || tela::limite_na_tela(&[texto.trim().to_string()]);
    Some(ParadaNoLimite {
        uuid: d.get("uuid").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| quando_ms.to_string()),
        quando_ms,
        janela: janela.map(str::to_string),
        recomeca: janela.and(recusa).and_then(|i| i.get("resetsAt")).and_then(Value::as_f64),
        da_conta,
        // Só o da conta inteira: o limite de um modelo só não esgota a conta.
        dito: chrono::DateTime::from_timestamp_millis(quando_ms as i64)
            .filter(|_| quando_ms > 0 && da_conta)
            .and_then(|q| tela::recomeco_dito(&texto, q.with_timezone(&chrono::Local)))
            .map(|(j, fim)| (j.to_string(), fim)),
    })
}

/// O turno em que a conversa parou foi aberto pelo aviso de uma tarefa em segundo plano que terminou (`origin.kind`
/// "task-notification"), e não por um pedido: a primeira fala de usuário com texto, de trás para a frente.
pub fn turno_aberto_por_tarefa(caminho: &Path) -> bool {
    let mut por_tarefa = false;
    falas_de_tras(caminho, |d| {
        if d.get("type").and_then(Value::as_str) != Some("user") {
            return true;
        }
        let resultado = d
            .pointer("/message/content")
            .and_then(Value::as_array)
            .is_some_and(|c| c.iter().any(|i| i.get("type").and_then(Value::as_str) == Some("tool_result")));
        if resultado {
            return true;
        }
        por_tarefa = d.pointer("/origin/kind").and_then(Value::as_str) == Some("task-notification");
        false
    });
    por_tarefa
}

/// O tamanho da conversa em tokens, como a última resposta do modelo o contou (a entrada, a gravada no cache e a lida
/// dele): o que retomá-la relê.
pub fn tokens_do_contexto(caminho: &Path) -> Option<f64> {
    let mut tokens = None;
    falas_de_tras(caminho, |d| {
        let Some(u) = d.pointer("/message/usage") else { return true };
        let n = |k: &str| u.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        let soma = n("input_tokens") + n("cache_creation_input_tokens") + n("cache_read_input_tokens");
        if soma > 0.0 {
            tokens = Some(soma);
            return false;
        }
        true
    });
    tokens
}

/// A última fala da conversa principal (`continued-in` também): onde a
/// conversa parou, se parou.
pub fn ultima_fala(caminho: &Path) -> Option<Value> {
    let mut ultima = None;
    falas_de_tras(caminho, |d| {
        ultima = Some(d.clone());
        false
    });
    ultima
}

fn cauda(arquivo: &Path, bytes: u64) -> Option<String> {
    let mut f = std::fs::File::open(arquivo).ok()?;
    let n = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(n.saturating_sub(bytes))).ok()?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

/// O id em que a conversa segue: ao ir para segundo plano o Claude continua
/// a conversa noutro id e grava `continuedInSessionId` no fim do transcrito.
/// Retomar o id antigo daria uma cópia paralela da conversa.
pub fn continuacao(id: &str) -> String {
    let re = Regex::new(r#""continuedInSessionId"\s*:\s*"([0-9a-f-]{36})""#).expect("regex válida");
    let mut atual = id.to_string();
    let mut vistos = vec![];
    while !atual.is_empty() && !vistos.contains(&atual) && vistos.len() < 5 {
        vistos.push(atual.clone());
        let proximo = transcritos_claude(&atual)
            .iter()
            .filter_map(|t| cauda(t, 512 * 1024))
            .find_map(|c| re.captures_iter(&c).last().map(|m| m[1].to_string()));
        match proximo {
            Some(p) => atual = p,
            None => break,
        }
    }
    atual
}

/// A conversa do Claude tem ao menos uma mensagem gravada (sem nenhuma,
/// `--resume` diz "No conversation found").
pub fn conversa_claude_existe(id: &str) -> bool {
    let re = Regex::new(r#""type"\s*:\s*"(?:user|assistant)""#).expect("regex válida");
    transcritos_claude(id).iter().any(|t| {
        let mut buf = Vec::new();
        std::fs::File::open(t).and_then(|f| f.take(4 * 1024 * 1024).read_to_end(&mut buf)).is_ok()
            && re.is_match(&String::from_utf8_lossy(&buf))
    })
}

/// Por quantos dias o Claude Code guarda um rascunho de feedback na fila: o mais velho não conta.
const RASCUNHO_VALE_DIAS: i64 = 30;
/// O maior rascunho de feedback que o Claude Code lê: um maior não conta.
const RASCUNHO_MAXIMO: u64 = 32 * 1024;

/// Os rascunhos de feedback da conversa `conversa` que esperam envio na fila do Claude Code. Com algum, o `/exit`
/// não sai: o Claude pergunta por eles ("Enter to review & send · Esc to discard and exit"), e o único jeito de sair
/// sem enviar descarta o rascunho. Conta como o Claude Code conta ao sair: `<config>/feedback/drafts/<draft_id>.json`,
/// com `status` "queued", da conversa, de até 30 dias e 32 KB. `pid` é o Claude que roda a conversa: a fila fica na
/// pasta de configuração dele (o `CLAUDE_CONFIG_DIR`, o de uma IA presa); sem ele, ou sem a variável, `~/.claude`.
pub fn rascunhos_de_feedback(conversa: &str, pid: Option<u32>) -> usize {
    let config = pid
        .and_then(|p| processos::variavel(p, "CLAUDE_CONFIG_DIR"))
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(caminhos::claude);
    rascunhos_em(&config.join("feedback").join("drafts"), conversa, chrono::Utc::now())
}

fn rascunhos_em(pasta: &Path, conversa: &str, agora: chrono::DateTime<chrono::Utc>) -> usize {
    let Ok(dir) = std::fs::read_dir(pasta) else { return 0 };
    dir.flatten()
        .filter(|e| {
            let nome = e.file_name().to_string_lossy().into_owned();
            let Some(id) = nome.strip_suffix(".json") else { return false };
            // Até um byte além do máximo: assim o maior se mostra maior, e não cortado no ponto.
            let Ok(texto) = caminhos::ler_texto_ate(&e.path(), RASCUNHO_MAXIMO + 1) else { return false };
            if texto.len() as u64 > RASCUNHO_MAXIMO {
                return false;
            }
            let Ok(d) = serde_json::from_str::<Value>(&texto) else { return false };
            // A data que não se lê não vence, como no Claude Code.
            let vencido = d["created_at"]
                .as_str()
                .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
                .is_some_and(|c| agora.signed_duration_since(c) > chrono::Duration::days(RASCUNHO_VALE_DIAS));
            d["draft_id"] == id && d["status"] == "queued" && d["source_session_id"] == conversa && !vencido
        })
        .count()
}

// ------------------------------------------------- trabalho em segundo plano

/// O trabalho em segundo plano do Claude `pid` que pararia com a saída dele, lido sem perguntar a ele: o `/exit`
/// mostra a lista numa pergunta (e cada tentativa fica na conversa), e o sinal não pergunta nada, para tudo. Há dois
/// tipos. Os comandos que ele deixou rodando, as tarefas do Bash e os monitores, sobem pelo retrato do shell
/// (`<config>/shell-snapshots/`) como filhos dele. As tarefas agendadas só desta sessão (`CronCreate`, o `/loop`) não
/// têm processo e morrem com o dele: saem do transcrito, desde que ele nasceu. Vazio: nada pararia.
pub fn trabalho_de_fundo(pid: u32) -> Vec<String> {
    let mut fundo = Vec::new();
    let comandos = comandos_de_fundo(pid);
    if comandos > 0 {
        fundo.push(format!("{comandos} {} rodando", if comandos == 1 { "comando" } else { "comandos" }));
    }
    let agendadas = sessao_claude(pid)
        .and_then(|s| transcrito_do_processo(pid, &s.id))
        .map(|t| agendadas_em(&t, processos::inicio_ms(pid).unwrap_or(0)))
        .unwrap_or(0);
    if agendadas > 0 {
        fundo.push(format!("{agendadas} {}", if agendadas == 1 { "tarefa agendada" } else { "tarefas agendadas" }));
    }
    fundo
}

/// As tarefas do Bash e os monitores que o Claude `pid` deixou rodando: os descendentes que sobem pelo retrato do
/// shell dele (`/bin/zsh -c source <config>/shell-snapshots/snapshot-zsh-….sh … && eval '…'`).
fn comandos_de_fundo(pid: u32) -> usize {
    processos::descendentes(pid)
        .into_iter()
        .filter(|&p| processos::argv(p).is_some_and(|a| a.iter().any(|x| x.contains("shell-snapshots"))))
        .count()
}

/// O transcrito da conversa `id` do Claude `pid`: na pasta de configuração dele (o `CLAUDE_CONFIG_DIR`), senão na de
/// `~/.claude`.
fn transcrito_do_processo(pid: u32, id: &str) -> Option<PathBuf> {
    let config = processos::variavel(pid, "CLAUDE_CONFIG_DIR").map(PathBuf::from).filter(|p| p.is_absolute());
    let na_config = config.and_then(|c| {
        std::fs::read_dir(c.join("projects"))
            .ok()?
            .flatten()
            .map(|e| e.path().join(format!("{id}.jsonl")))
            .filter(|p| p.is_file())
            .max_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok())
    });
    na_config.or_else(|| transcrito_claude(id))
}

/// Quantas tarefas agendadas só da sessão o transcrito `t` deixa vivas, contadas do nascimento do processo
/// (`desde_ms`: as de antes morreram com o processo que as criou). Cada `CronCreate` que deu certo conta até o
/// `CronDelete` dela; a de uma vez só, até o disparo (o registro `scheduled_task_fire`). A gravada em disco
/// (`durable`) volta sozinha na sessão seguinte e não conta. O `ScheduleWakeup` (o `/loop` sem intervalo) conta até o
/// disparo seguinte ou o `stop`. Na dúvida, conta: o `CronCreate` cujo id não se lê fica para sempre.
fn agendadas_em(t: &Path, desde_ms: u64) -> usize {
    use std::collections::HashMap;
    use std::io::BufRead;
    use std::sync::OnceLock;
    static FILTRO: OnceLock<regex::bytes::Regex> = OnceLock::new();
    static ID: OnceLock<Regex> = OnceLock::new();
    let filtro = FILTRO.get_or_init(|| {
        regex::bytes::Regex::new(r#"CronCreate|CronDelete|ScheduleWakeup|scheduled_task_fire|"tool_use_id""#).expect("regex válida")
    });
    let id_da_tarefa = ID.get_or_init(|| Regex::new(r"\b(?:job|task)\s+([0-9a-f]{6,})\b").expect("regex válida"));
    let Ok(f) = std::fs::File::open(t) else { return 0 };
    // Pedido (o id do uso da ferramenta) → a de uma vez só; o id da tarefa → recorrente.
    let mut criando: HashMap<String, bool> = HashMap::new();
    let mut apagando: HashMap<String, String> = HashMap::new();
    let mut vivas: HashMap<String, bool> = HashMap::new();
    let mut sem_id = 0usize;
    let mut despertar = false;
    for bruta in std::io::BufReader::new(f).split(b'\n').map_while(Result::ok) {
        if !filtro.is_match(&bruta) {
            continue;
        }
        let Ok(d) = serde_json::from_slice::<Value>(&bruta) else { continue };
        let quando = d["timestamp"].as_str().and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok());
        // As cópias de pedidos (`api-request-blob`) não têm data nem contam.
        let Some(quando) = quando else { continue };
        if (quando.timestamp_millis().max(0) as u64) + 2_000 < desde_ms {
            continue;
        }
        let conteudo = d["message"]["content"].as_array().cloned().unwrap_or_default();
        match d["type"].as_str() {
            Some("assistant") => {
                for u in conteudo.iter().filter(|u| u["type"] == "tool_use") {
                    let (uso, entrada) = (u["id"].as_str().unwrap_or_default().to_string(), &u["input"]);
                    match u["name"].as_str() {
                        Some("CronCreate") if entrada["durable"] != true => {
                            criando.insert(uso, entrada["recurring"].as_bool().unwrap_or(true));
                        }
                        Some("CronDelete") => {
                            if let Some(id) = entrada["id"].as_str() {
                                apagando.insert(uso, id.to_string());
                            }
                        }
                        Some("ScheduleWakeup") => despertar = entrada["stop"] != true,
                        _ => {}
                    }
                }
            }
            Some("user") => {
                for r in conteudo.iter().filter(|r| r["type"] == "tool_result") {
                    let uso = r["tool_use_id"].as_str().unwrap_or_default();
                    let erro = r["is_error"] == true;
                    if let Some(recorrente) = criando.remove(uso) {
                        if erro {
                            continue;
                        }
                        let texto = match &r["content"] {
                            Value::String(s) => s.clone(),
                            Value::Array(partes) => partes.iter().filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join(" "),
                            _ => String::new(),
                        };
                        match id_da_tarefa.captures(&texto) {
                            Some(c) => {
                                vivas.insert(c[1].to_string(), recorrente);
                            }
                            None => sem_id += 1,
                        }
                    } else if let Some(id) = apagando.remove(uso) {
                        if !erro {
                            vivas.remove(&id);
                        }
                    }
                }
            }
            Some("system") if d["subtype"] == "scheduled_task_fire" => {
                let id = d["taskId"].as_str().unwrap_or_default();
                match vivas.get(id) {
                    Some(false) => {
                        vivas.remove(id);
                    }
                    Some(true) => {}
                    // Um disparo que não é de tarefa conhecida é o do `/loop`.
                    None => despertar = false,
                }
            }
            _ => {}
        }
    }
    vivas.len() + sem_id + usize::from(despertar)
}

/// Os rollouts da conversa `id` do Codex em `home` (`sessions/AAAA/MM/DD/rollout-…-<id>.jsonl`).
pub fn rollouts_codex(home: &Path, id: &str) -> Vec<PathBuf> {
    let mut saida = Vec::new();
    let mut pilha = vec![home.join("sessions")];
    let fim = format!("{id}.jsonl");
    while let Some(dir) = pilha.pop() {
        let Ok(it) = std::fs::read_dir(&dir) else { continue };
        for e in it.flatten() {
            let p = e.path();
            match e.file_type() {
                Ok(t) if t.is_dir() => pilha.push(p),
                Ok(_) => {
                    let nome = e.file_name().to_string_lossy().into_owned();
                    if nome.starts_with("rollout-") && nome.ends_with(&fim) {
                        saida.push(p);
                    }
                }
                Err(_) => {}
            }
        }
    }
    saida
}

/// A conversa do Codex está em disco nessa conta (sem ela, `codex resume`
/// diz "no rollout found").
pub fn conversa_codex_existe(home: &Path, id: &str) -> bool {
    !rollouts_codex(home, id).is_empty()
}

/// O id de `codex resume <id>` numa linha de comando.
pub fn id_codex_do_argv(argv: &[String]) -> Option<String> {
    argv.windows(2).find(|w| w[0] == "resume" && tela::e_uuid(&w[1])).map(|w| w[1].clone())
}

/// O id de `claude --resume <id>` (`-r <id>`, `--resume=<id>`) numa linha de comando.
pub fn id_claude_do_argv(argv: &[String]) -> Option<String> {
    argv.windows(2)
        .find(|w| (w[0] == "--resume" || w[0] == "-r") && tela::e_uuid(&w[1]))
        .map(|w| w[1].clone())
        .or_else(|| argv.iter().find_map(|a| a.strip_prefix("--resume=").filter(|v| tela::e_uuid(v)).map(String::from)))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ids_nas_linhas_de_comando() {
        let a: Vec<String> = ["codex", "resume", "01a103e9-cc76-75b1-b919-7702b666146a", "--yolo"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(id_codex_do_argv(&a).as_deref(), Some("01a103e9-cc76-75b1-b919-7702b666146a"));
        let a: Vec<String> =
            ["claude", "-r", "9e2fff2d-f449-4d5f-998f-1b3495689c61"].iter().map(|s| s.to_string()).collect();
        assert_eq!(id_claude_do_argv(&a).as_deref(), Some("9e2fff2d-f449-4d5f-998f-1b3495689c61"));
    }

    #[test]
    fn o_modo_da_conversa_e_o_ultimo_gravado_no_transcrito() {
        let arquivo = std::env::temp_dir().join(format!("keep-modo-{}.jsonl", std::process::id()));
        let linha = |modo: &str| format!("{{\"type\":\"permission-mode\",\"permissionMode\":\"{modo}\",\"sessionId\":\"x\"}}\n");
        let fala = "{\"type\":\"user\",\"message\":{\"content\":\"oi\"}}\n";
        let le = |texto: String| {
            std::fs::write(&arquivo, texto).unwrap();
            modo_no_transcrito(&arquivo)
        };
        assert_eq!(le(format!("{}{}{fala}", linha("plan"), linha("bypassPermissions"))), Some("bypass"));
        assert_eq!(le(format!("{}{}{fala}", linha("bypassPermissions"), linha("default"))), None);
        assert_eq!(le(fala.into()), None);
        std::fs::remove_file(&arquivo).unwrap();
    }

    #[test]
    fn o_proc_start_confere_com_o_processo() {
        let eu = std::process::id();
        let inicio = crate::processos::um(eu).unwrap().inicio_ms;
        let utc = chrono::DateTime::from_timestamp((inicio / 1000) as i64, 0).unwrap();
        let texto = utc.format("%a %b %e %H:%M:%S %Y").to_string();
        assert!(mesmo_processo(&serde_json::json!({ "procStart": texto }), eu), "{texto}");
        let outro = (utc - chrono::Duration::hours(3)).format("%a %b %e %H:%M:%S %Y").to_string();
        let local = chrono::Local.timestamp_opt((inicio / 1000) as i64, 0).unwrap();
        if local.offset().local_minus_utc() != -3 * 3600 {
            assert!(!mesmo_processo(&serde_json::json!({ "procStart": outro }), eu), "{outro}");
        }
    }

    /// A fala de erro como o Claude Code 2.1.318 a grava (04/11/2026), sem a conversa em volta.
    fn parada(tipo: &str, frase: &str, quando: &str) -> Value {
        serde_json::json!({
            "type": "assistant", "uuid": format!("u-{quando}"), "timestamp": quando, "isApiErrorMessage": true,
            "error": "rate_limit", "apiError": "usage_limit_reached",
            "apiErrorParams": {"rate_limit_info": {"status": "rejected", "resetsAt": 1793833200, "rateLimitType": tipo}},
            "quotaLimits": {"status": "rejected", "resetsAt": 1793833200, "rateLimitType": tipo, "overageStatus": "rejected"},
            "message": {"role": "assistant", "content": [{"type": "text", "text": frase}]}
        })
    }

    #[test]
    fn a_parada_no_limite_vale_pelo_que_o_servico_disse() {
        let semanal = parada_no_limite(&parada("seven_day", "You've hit your weekly limit · resets 8pm", "2026-11-04T18:54:42.688Z")).unwrap();
        assert_eq!((semanal.janela.as_deref(), semanal.recomeca, semanal.da_conta), (Some("seven_day"), Some(1_793_833_200.0), true));
        assert_eq!((semanal.uuid.as_str(), semanal.quando_ms), ("u-2026-11-04T18:54:42.688Z", 1_793_818_482_688));
        // Outra frase para a mesma recusa: vale o que o serviço disse.
        let outra = parada_no_limite(&parada("five_hour", "Your session allowance is used up", "2026-11-04T18:54:42Z")).unwrap();
        assert_eq!(outra.janela.as_deref(), Some("five_hour"));
        // O limite de um modelo só não tira a conta da fila: só a frase antiga o diz, como antes, sem janela.
        let opus = parada_no_limite(&parada("seven_day_opus", "You've hit your Opus limit · resets 8pm", "2026-11-04T18:54:42Z")).unwrap();
        assert_eq!((opus.janela, opus.recomeca, opus.da_conta), (None, None, false));
        assert!(parada_no_limite(&parada("seven_day_fable", "You've reached your Fable limit.", "2026-11-04T18:54:42Z")).is_none());
        // A versão que não grava a recusa: a frase.
        let antiga = serde_json::json!({"type": "assistant", "error": "rate_limit", "timestamp": "2026-10-13T01:00:00Z",
            "message": {"content": [{"type": "text", "text": "You've hit your session limit · resets 5:10pm"}]}});
        assert_eq!(parada_no_limite(&antiga).map(|p| (p.janela, p.da_conta)), Some((None, true)));
        // Não é parada no limite.
        let mut sem_frase = antiga.clone();
        sem_frase["message"]["content"][0]["text"] = "API Error: Request rejected (429)".into();
        assert!(parada_no_limite(&sem_frase).is_none());
        let mut servidor = parada("seven_day", "x", "2026-11-04T18:54:42Z");
        servidor["error"] = "server_error".into();
        assert!(parada_no_limite(&servidor).is_none());
        let mut aceita = parada("seven_day", "x", "2026-11-04T18:54:42Z");
        aceita["quotaLimits"]["status"] = "allowed".into();
        aceita["apiErrorParams"]["rate_limit_info"]["status"] = "allowed".into();
        assert!(parada_no_limite(&aceita).is_none());
    }

    #[test]
    fn a_ultima_fala_e_a_da_conversa_principal() {
        let dir = tempfile::tempdir().unwrap();
        let t = dir.path().join("t.jsonl");
        let erro = parada("five_hour", "You've hit your session limit · resets 5pm", "2026-11-04T18:00:00Z");
        let linhas = [
            serde_json::json!({"type": "user", "timestamp": "2026-11-04T17:59:00Z", "message": {"content": "faça"}}),
            erro.clone(),
            serde_json::json!({"type": "assistant", "isSidechain": true, "timestamp": "2026-11-04T18:00:05Z", "message": {"content": [{"type": "text", "text": "subagente"}]}}),
            serde_json::json!({"type": "user", "timestamp": "2026-11-04T18:00:06Z", "message": {"content": "<command-name>/effort</command-name>"}}),
        ];
        let texto: String = linhas.iter().map(|l| format!("{l}\n")).collect();
        std::fs::write(&t, &texto).unwrap();
        let parada = |t: &Path| ultima_fala(t).and_then(|d| parada_no_limite(&d));
        assert_eq!(parada(&t).map(|p| p.uuid), Some("u-2026-11-04T18:00:00Z".into()), "subagente e comando local não contam");
        std::fs::write(&t, format!("{texto}{}\n", serde_json::json!({"type": "assistant", "timestamp": "2026-11-04T18:05:00Z", "message": {"content": [{"type": "text", "text": "pronto"}]}}))).unwrap();
        assert!(parada(&t).is_none(), "o Claude respondeu depois");
    }

    /// O turno que parou no limite foi aberto pelo aviso de uma tarefa em segundo plano, e não por um pedido (pedido de
    /// 12/12/2026: a espera de 55 min que acabou no limite não pede "continue"), e o tamanho da conversa que retomá-la relê.
    #[test]
    fn o_turno_aberto_por_tarefa_em_segundo_plano_e_o_tamanho_da_conversa() {
        let dir = tempfile::tempdir().unwrap();
        let t = dir.path().join("t.jsonl");
        let uso = serde_json::json!({"input_tokens": 3, "cache_creation_input_tokens": 1000, "cache_read_input_tokens": 250_000});
        let pedido = serde_json::json!({"type": "user", "origin": {"kind": "human"}, "timestamp": "2026-12-12T10:00:00Z", "message": {"content": "rode os testes"}});
        let ferramenta = serde_json::json!({"type": "assistant", "timestamp": "2026-12-12T10:00:05Z", "message": {"content": [{"type": "tool_use", "id": "t1", "name": "Bash", "input": {}}], "usage": uso}});
        let resultado = serde_json::json!({"type": "user", "timestamp": "2026-12-12T10:00:09Z", "message": {"content": [{"type": "tool_result", "tool_use_id": "t1", "content": "ok"}]}});
        let espera = serde_json::json!({"type": "assistant", "timestamp": "2026-12-12T10:00:12Z", "message": {"content": [{"type": "text", "text": "Aguardo o aviso."}], "usage": uso}});
        let aviso = serde_json::json!({"type": "user", "origin": {"kind": "task-notification"}, "timestamp": "2026-12-12T10:55:00Z", "message": {"content": "<task-notification>\n<status>completed</status>\n</task-notification>"}});
        let erro = parada("five_hour", "You've hit your 5-hour limit · resets 2:20pm", "2026-12-12T10:55:02Z");
        let grava = |linhas: &[&Value]| std::fs::write(&t, linhas.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap();
        grava(&[&pedido, &ferramenta, &resultado, &espera, &aviso, &erro]);
        assert!(turno_aberto_por_tarefa(&t), "o aviso abriu o turno que parou");
        assert_eq!(tokens_do_contexto(&t), Some(251_003.0), "a parada não conta: a última resposta com uso");
        grava(&[&pedido, &ferramenta, &resultado, &erro]);
        assert!(!turno_aberto_por_tarefa(&t), "o pedido abriu o turno, e o resultado da ferramenta não muda isso");
        grava(&[&aviso, &espera, &pedido, &erro]);
        assert!(!turno_aberto_por_tarefa(&t), "o pedido veio depois do aviso");
    }

    #[test]
    fn so_conta_o_rascunho_da_conversa_que_o_claude_poe_na_fila() {
        let dir = tempfile::tempdir().unwrap();
        let pasta = dir.path();
        let conversa = "aaaaaaaa-0000-4000-8000-000000000001";
        let agora = chrono::DateTime::parse_from_rfc3339("2026-11-23T12:00:00Z").unwrap().with_timezone(&chrono::Utc);
        let grava = |id: &str, mudar: &dyn Fn(&mut Value)| {
            let mut d = serde_json::json!({
                "draft_id": id, "created_at": "2026-11-20T15:25:19.662Z", "source_session_id": conversa,
                "type": "bug", "title": "x", "details": "y", "status": "queued"
            });
            mudar(&mut d);
            std::fs::write(pasta.join(format!("{id}.json")), d.to_string()).unwrap();
        };
        let conta = || rascunhos_em(pasta, conversa, agora);
        assert_eq!(rascunhos_em(&pasta.join("nao-existe"), conversa, agora), 0, "sem a pasta, nenhum");
        grava("10000000-0000-4000-8000-000000000001", &|_| {});
        assert_eq!(conta(), 1);
        // Outra conversa, ou o que já saiu da fila: não contam.
        grava("10000000-0000-4000-8000-000000000002", &|d| d["source_session_id"] = "bbbbbbbb-0000-4000-8000-000000000002".into());
        for status in ["submitted", "discarded", "expired"] {
            grava("10000000-0000-4000-8000-000000000003", &|d| d["status"] = status.into());
            assert_eq!(conta(), 1, "{status}");
        }
        // Vencido (mais de 30 dias) não conta; a data que não se lê não vence.
        grava("10000000-0000-4000-8000-000000000004", &|d| d["created_at"] = "2026-10-23T11:59:59Z".into());
        assert_eq!(conta(), 1);
        grava("10000000-0000-4000-8000-000000000004", &|d| d["created_at"] = "2026-10-24T12:00:00Z".into());
        assert_eq!(conta(), 2, "30 dias certos ainda valem");
        grava("10000000-0000-4000-8000-000000000005", &|d| d["created_at"] = "ontem".into());
        assert_eq!(conta(), 3);
        // O nome do arquivo tem de ser o do rascunho; maior que 32 KB, ou que não se lê, fica de fora.
        grava("10000000-0000-4000-8000-000000000006", &|d| d["draft_id"] = "10000000-0000-4000-8000-000000000099".into());
        grava("10000000-0000-4000-8000-000000000007", &|d| d["details"] = "z".repeat(33 * 1024).into());
        std::fs::write(pasta.join("10000000-0000-4000-8000-000000000008.json"), "{").unwrap();
        std::fs::write(pasta.join("10000000-0000-4000-8000-000000000009.json.tmp.1"), "{}").unwrap();
        assert_eq!(conta(), 3);
    }

    /// Os registros como o Claude Code 2.1.336 os grava: o pedido do `CronCreate`, a resposta com o id, o cancelamento
    /// e o disparo; e a cópia do pedido à API (`api-request-blob`, sem data), que não conta.
    #[test]
    fn as_agendadas_saem_do_transcrito_desde_o_nascimento_do_processo() {
        let dir = tempfile::tempdir().unwrap();
        let t = dir.path().join("conversa.jsonl");
        let quando = |s: u64| {
            chrono::DateTime::from_timestamp(1_796_400_000 + s as i64, 0).unwrap().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
        };
        let cria = |s: u64, uso: &str, cron: &str, recorrente: bool, extra: &str| {
            json_linha(&format!(
                r#"{{"type":"assistant","timestamp":"{}","message":{{"role":"assistant","content":[{{"type":"tool_use","id":"{uso}","name":"CronCreate","input":{{"cron":"{cron}","recurring":{recorrente},"prompt":"conferir o deploy"{extra}}}}}]}}}}"#,
                quando(s)
            ))
        };
        let resposta = |s: u64, uso: &str, texto: &str, erro: bool| {
            json_linha(&format!(
                r#"{{"type":"user","timestamp":"{}","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"{uso}","is_error":{erro},"content":"{texto}"}}]}}}}"#,
                quando(s)
            ))
        };
        let apaga = |s: u64, uso: &str, id: &str| {
            json_linha(&format!(
                r#"{{"type":"assistant","timestamp":"{}","message":{{"role":"assistant","content":[{{"type":"tool_use","id":"{uso}","name":"CronDelete","input":{{"id":"{id}"}}}}]}}}}"#,
                quando(s)
            ))
        };
        let dispara = |s: u64, id: &str| {
            json_linha(&format!(r#"{{"type":"system","subtype":"scheduled_task_fire","timestamp":"{}","taskId":"{id}","cron":"x"}}"#, quando(s)))
        };
        let desperta = |s: u64, uso: &str, parar: bool| {
            json_linha(&format!(
                r#"{{"type":"assistant","timestamp":"{}","message":{{"role":"assistant","content":[{{"type":"tool_use","id":"{uso}","name":"ScheduleWakeup","input":{{"delaySeconds":600,"stop":{parar}}}}}]}}}}"#,
                quando(s)
            ))
        };
        let recorrente = |id: &str| format!("Scheduled recurring job {id} (3,13 * * * *). Next run: Dec 5 12:44pm. Session-only (not written to disk, dies when Claude exits).");
        let de_uma_vez = |id: &str| format!("Scheduled one-shot task {id} (5 20 5 12 *). Next run: Dec 5 8:05pm. Session-only (not written to disk, dies when Claude exits). It will fire once then auto-delete.");
        let mut linhas: Vec<String> = Vec::new();
        let conta = |linhas: &[String], desde: u64| {
            std::fs::write(&t, linhas.join("\n") + "\n").unwrap();
            agendadas_em(&t, (1_796_400_000 + desde) * 1000)
        };
        // Antes do nascimento do processo (100 s): morreu com o processo que a criou.
        linhas.extend([cria(10, "u1", "1 * * * *", true, ""), resposta(11, "u1", &recorrente("aaaa0001"), false)]);
        assert_eq!(conta(&linhas, 100), 0);
        // Recorrente: conta até o CronDelete dela.
        linhas.extend([cria(110, "u2", "3,13 * * * *", true, ""), resposta(111, "u2", &recorrente("aaaa0002"), false)]);
        assert_eq!(conta(&linhas, 100), 1);
        linhas.push(dispara(120, "aaaa0002"));
        assert_eq!(conta(&linhas, 100), 1, "a recorrente segue depois de disparar");
        linhas.extend([apaga(130, "u3", "aaaa0002"), resposta(131, "u3", "Cancelled job aaaa0002.", false)]);
        assert_eq!(conta(&linhas, 100), 0);
        // De uma vez só: conta até disparar. A cópia do pedido à API, sem data, não conta.
        linhas.extend([cria(140, "u4", "5 20 5 12 *", false, ""), resposta(141, "u4", &de_uma_vez("aaaa0004"), false)]);
        linhas.push(r#"{"type":"api-request-blob","message":{"content":[{"type":"tool_use","id":"u9","name":"CronCreate","input":{}}]}}"#.into());
        assert_eq!(conta(&linhas, 100), 1);
        linhas.push(dispara(150, "aaaa0004"));
        assert_eq!(conta(&linhas, 100), 0);
        // A gravada em disco volta sozinha; a que deu erro não existe; a sem id que se leia conta, na dúvida.
        linhas.extend([cria(160, "u5", "1 * * * *", true, r#","durable":true"#), resposta(161, "u5", &recorrente("aaaa0005"), false)]);
        linhas.extend([cria(170, "u6", "1 * * * *", true, ""), resposta(171, "u6", "Invalid cron expression", true)]);
        assert_eq!(conta(&linhas, 100), 0);
        linhas.extend([cria(180, "u7", "1 * * * *", true, ""), resposta(181, "u7", "Agendado.", false)]);
        assert_eq!(conta(&linhas, 100), 1);
        linhas.truncate(linhas.len() - 2);
        // O `/loop` sem intervalo: conta até o disparo seguinte, ou até o `stop`.
        linhas.push(desperta(190, "u8", false));
        assert_eq!(conta(&linhas, 100), 1);
        linhas.push(dispara(200, "loop0001"));
        assert_eq!(conta(&linhas, 100), 0);
        linhas.push(desperta(210, "u10", false));
        linhas.push(desperta(220, "u11", true));
        assert_eq!(conta(&linhas, 100), 0);
    }

    fn json_linha(texto: &str) -> String {
        let v: Value = serde_json::from_str(texto).expect("linha de teste em JSON");
        v.to_string()
    }

    #[test]
    fn a_continuacao_segue_o_continued_in() {
        let c = crate::contas::testes::casa("sessoes");
        let projeto = c.raiz.join(".claude/projects/-x");
        std::fs::create_dir_all(&projeto).unwrap();
        let a = "aaaaaaaa-0000-0000-0000-000000000001";
        let b = "bbbbbbbb-0000-0000-0000-000000000002";
        std::fs::write(projeto.join(format!("{a}.jsonl")), format!("{{\"type\":\"user\"}}\n{{\"type\":\"continued-in\",\"continuedInSessionId\":\"{b}\"}}\n")).unwrap();
        std::fs::write(projeto.join(format!("{b}.jsonl")), "{\"type\":\"assistant\"}\n").unwrap();
        assert_eq!(continuacao(a), b);
        assert!(conversa_claude_existe(b));
        assert!(!conversa_claude_existe("cccccccc-0000-0000-0000-000000000003"));
    }
}
