//! `keep continuar`: a conversa do Claude que parou numa queda recebe
//! "continue" quando a causa passa.
//!
//! Quando o login cai no meio de um trabalho, a chamada à API volta "Not logged
//! in · Please run /login" e a conversa PARA ali; o login volta em segundos,
//! mas a aba fica parada até alguém digitar (em 23/09/2026 uma ficou 2h43
//! assim). O mesmo na queda de REDE (o Claude Code tenta 10 vezes e grava
//! `server_error`: "API Error: Connection lost…", "Request timed out") e no
//! LIMITE DE USO ("You've hit your session limit · resets 5:10pm"). O app roda
//! isto a cada 15 s.
//!
//! Quem diz que a aba parou é o TRANSCRITO: a última fala da conversa
//! (user/assistant, fora de subagente, sem comando local) é a fala sintética de
//! erro que o Claude Code grava, e ela aconteceu depois que este processo
//! abriu. A tela só confirma que é seguro digitar: a caixa vazia (ou já com a
//! mensagem, faltando o Enter), nada rodando, nenhuma tarefa do rodapé
//! selecionada e o erro à vista. Com a vista desviada (modo transcrito, painel
//! de agentes, diálogo do limite, conversa rolada para cima), volta à conversa
//! só se a pessoa está longe do teclado há 2 min.
//!
//! A porta de cada causa: login — a credencial da aba (a global, ou a da pasta
//! fixa dela) tem acesso válido, e a de quem roda num armazém só de acesso (todo
//! Claude que o Keep abre) foi regravada depois do erro e o Claude já a relê;
//! rede — a API responde; limite — a conta da aba
//! saiu do limite (a medição do rodapé "Consumo de IA"). No máximo 3 vezes
//! seguidas sem a conversa andar, com 2 min entre elas; a contagem recomeça
//! quando a conversa anda ou depois de 1 h. A mensagem tem de aparecer no
//! transcrito para contar como entregue.
//!
//! Era o `cc-continuar` do kit-mac (backend Keep), que passou para cá em
//! 13/10/2026.
//!
//!   keep continuar             varre e destrava (o app, a cada 15 s)
//!   keep continuar --seco      diz o que faria, sem tocar em aba nenhuma
//!   keep continuar --status    o que vê em cada conversa aberta (só leitura)

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use keep_ia::daemon;
use keep_ia::sessoes::{
    carimbo_ms, falas_de_tras, parada_no_limite, texto_da_fala as texto, transcrito_claude as transcrito, ultima_fala,
};

// ------------------------------------------------------------------ regras

/// O erro precisa ter ao menos esta idade: dá ao Claude Code o tempo de reler a credencial reposta.
const IDADE_MIN_MS: u64 = 5_000;
/// Sobrecarga, 5xx: a rede está boa, mas vale um respiro antes de pedir de novo.
const IDADE_SERVIDOR_MS: u64 = 60_000;
/// Mexer na vista da aba só com a pessoa longe do teclado há este tempo.
const OCIOSO_PARA_MEXER_S: f64 = 120.0;
const ESPERA_MS: u64 = 120_000;
const MAX_SEGUIDAS: u32 = 3;
const RECOMECA_MS: u64 = 60 * 60_000;
const ESQUECE_MS: u64 = 60 * 60_000;
/// A mensagem tem este prazo para aparecer no transcrito. Um gancho UserPromptSubmit pode segurá-la antes de gravar
/// (em 13/10/2026, no teste real, o do Jev rodou um /effort antes e ela entrou 11 s depois do Enter).
const CONFIRMA: Duration = Duration::from_secs(30);

pub const MSG_LOGIN: &str = "continue: o login caiu e já voltou sozinho; siga exatamente de onde parou.";
pub const MSG_REDE: &str = "continue: a conexão com a API caiu e já voltou; siga exatamente de onde parou.";
pub const MSG_CREDITOS: &str =
    "continue: o Claude Code tinha guardado um aviso de créditos que não era desta conta e a conversa foi reaberta; siga exatamente de onde parou.";
pub const MSG_LIMITE: &str =
    "continue: o limite de uso já liberou (ou a conta com folga está ativa); siga exatamente de onde parou.";

const MARCAS_DE_LOGIN: &[&str] = &["Please run /login", "Not logged in", "Login expired", "Could not refresh your login"];

fn re(padrao: &'static str, guarda: &'static OnceLock<Regex>) -> &'static Regex {
    guarda.get_or_init(|| Regex::new(padrao).expect("regex válida"))
}

fn erro_de_login(t: &str) -> bool {
    static R: OnceLock<Regex> = OnceLock::new();
    re(r"Not logged in|Login expired|OAuth (?:access )?token|Please run /login", &R).is_match(t)
}
fn erro_de_trava(t: &str) -> bool {
    t.contains("Could not refresh your login")
}
fn erro_de_config(t: &str) -> bool {
    static R: OnceLock<Regex> = OnceLock::new();
    re(r"(?i)Invalid API key|won't change|disabled API key|trusted device|Credit balance", &R).is_match(t)
}
fn erro_de_rede(t: &str) -> bool {
    static R: OnceLock<Regex> = OnceLock::new();
    re(r"^(?:API Error|Request timed out)", &R).is_match(t.trim())
}
fn erro_de_servidor(t: &str) -> bool {
    static R: OnceLock<Regex> = OnceLock::new();
    re(r"(?i)\b(?:5\d\d|Overloaded|Internal server error|Server error)\b", &R).is_match(t)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tipo {
    Login,
    Rede,
    Limite,
    /// A trava de créditos que o Claude Code guardou de antes: o `keep ia sincronizar` reabre a conversa, e daqui sai
    /// o "continue".
    Creditos,
}

/// A mensagem do "continue" para a conversa `sid`: na parada no limite, com o trabalho em segundo plano que a troca de
/// conta parou nela há menos de uma hora (`trocar::fundo_parado`), para ela não esperar por ele.
fn mensagem(tipo: Tipo, sid: &str) -> String {
    mensagem_com(tipo, &keep_ia::trocar::fundo_parado(sid))
}

fn mensagem_com(tipo: Tipo, fundo_parado: &Path) -> String {
    let recente = std::fs::metadata(fundo_parado)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|m| m.elapsed().ok())
        .is_some_and(|d| d < Duration::from_millis(RECOMECA_MS));
    match std::fs::read_to_string(fundo_parado).ok().filter(|f| tipo == Tipo::Limite && recente && !f.trim().is_empty()) {
        Some(fundo) => format!("{} {}", tipo.mensagem(), aviso_do_fundo(fundo.trim())),
        None => tipo.mensagem().to_string(),
    }
}

/// O aviso do trabalho em segundo plano que a troca de conta parou na conversa (`fundo`: o que parou, como o rodapé o
/// conta). As tarefas agendadas só da sessão morrem com o Claude, como o shell.
fn aviso_do_fundo(fundo: &str) -> String {
    format!(
        "Na troca de conta, o trabalho em segundo plano desta conversa ({fundo}) parou com a saída do Claude, e as tarefas \
         agendadas só da sessão também: refaça o que ainda for preciso deles."
    )
}

/// O aviso à conversa que não parou no limite e cujo trabalho em segundo plano a troca de conta parou
/// (`trocar::fundo_parado`, gravado depois que o Claude dela reabriu, há menos de uma hora): o "continue" do limite, que
/// o diz, não vem para ela, e ela esperaria pelo que não roda mais (pedido de 10/12/2026: «o Keep manda à aba, depois,
/// uma linha avisando que o shell e as tarefas agendadas da sessão pararam, para ela refazer»). Uma vez, com a conversa
/// parada e a caixa vazia à vista. `None` sem nada a avisar.
fn avisar_fundo_parado(c: &Conversa, seco: bool) -> Option<String> {
    let arq = keep_ia::trocar::fundo_parado(&c.sid);
    let gravado = std::fs::metadata(&arq).and_then(|m| m.modified()).ok()?;
    let gravado_ms = gravado.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    let fundo = std::fs::read_to_string(&arq).unwrap_or_default();
    if fundo.trim().is_empty() || gravado_ms < c.inicio_ms || crate::agora_ms().saturating_sub(gravado_ms) > RECOMECA_MS {
        // De outro processo da conversa, ou velho: não é mais deste.
        if !seco {
            let _ = std::fs::remove_file(&arq);
        }
        return None;
    }
    if keep_ia::sessoes::sessao_claude(c.pid).is_some_and(|s| s.status == "busy") {
        return Some("trabalhando; o aviso do trabalho em segundo plano parado fica para o fim do turno".into());
    }
    let t = tela_da_aba(&c.ws, c.tab)?;
    let rodape = t.linhas[t.rodape.min(t.linhas.len())..].join("\n");
    if t.caixa.is_none() || !t.digitado.is_empty() || rodape.contains("esc to interrupt") {
        return Some("o aviso do trabalho em segundo plano parado espera a caixa vazia".into());
    }
    if seco {
        return Some("avisaria do trabalho em segundo plano parado".into());
    }
    if let Err(porque) = transcrito(&c.sid).ok_or_else(|| "sem transcrito".to_string()).and_then(|t| tomar_a_vez(c, &t)) {
        return Some(format!("o aviso do trabalho em segundo plano parado espera a vez de retomar ({porque})"));
    }
    match digitar(&c.ws, c.tab, &aviso_do_fundo(fundo.trim()), false, 0.0) {
        Ok(()) => {
            let _ = std::fs::remove_file(&arq);
            registrar(&format!("{}: avisei do trabalho em segundo plano que a troca de conta parou ({})", c.rotulo, fundo.trim()));
            Some("avisei do trabalho em segundo plano parado".into())
        }
        Err(e) => Some(format!("não avisei do trabalho em segundo plano parado: {e}")),
    }
}

/// A vez de a conversa `c` retomar (`keep_ia::vez`): o que digitar nela faz o Claude reler a conversa inteira na conta
/// em que ela roda agora, e só uma retoma por vez, com folga na janela de 5 h da conta (pedido de 12/12/2026).
fn tomar_a_vez(c: &Conversa, transcrito: &Path) -> Result<(), String> {
    let contas = keep_ia::contas::listar(false);
    let conta = keep_ia::abas::conta_do_processo(c.pid, "claude", &contas).1.and_then(|k| keep_ia::contas::achar(&contas, &k).cloned());
    let pontos = keep_ia::vez::custo(conta.as_ref(), keep_ia::sessoes::tokens_do_contexto(transcrito).unwrap_or(0.0));
    keep_ia::vez::tomar(conta.as_ref(), &c.ws, c.tab, pontos)
}

impl Tipo {
    pub fn mensagem(self) -> &'static str {
        match self {
            Tipo::Login => MSG_LOGIN,
            Tipo::Rede => MSG_REDE,
            Tipo::Limite => MSG_LIMITE,
            Tipo::Creditos => MSG_CREDITOS,
        }
    }
    fn nome(self) -> &'static str {
        match self {
            Tipo::Login => "o login",
            Tipo::Rede => "a rede",
            Tipo::Limite => "o limite de uso",
            Tipo::Creditos => "a reabertura da conversa",
        }
    }
}

/// O erro em que a conversa parou.
#[derive(Clone, Debug, PartialEq)]
pub struct Erro {
    pub uuid: String,
    pub quando_ms: u64,
    pub texto: String,
    pub tipo: Tipo,
    /// No limite: a parada, com a janela recusada e quando ela recomeça, como o serviço disse.
    pub parada: Option<keep_ia::sessoes::ParadaNoLimite>,
}

// ------------------------------------------------------------------ transcrito
// (o leitor do transcrito é o do núcleo, `keep_ia::sessoes`: o `keep ia sincronizar` lê a mesma parada)

fn tem(d: &Value, tipo: &str) -> bool {
    d.get("message")
        .and_then(|m| m.get("content"))
        .and_then(Value::as_array)
        .is_some_and(|c| c.iter().any(|i| i.get("type").and_then(Value::as_str) == Some(tipo)))
}

/// A conversa parou num erro que isto conserta? `inicio_ms`: quando o processo abriu (o erro anterior a uma
/// reabertura é de quem reabriu decidir).
pub fn avaliar(caminho: &Path, inicio_ms: u64) -> Result<Erro, String> {
    let d = ultima_fala(caminho).ok_or("sem fala no transcrito")?;
    if d.get("type").and_then(Value::as_str) == Some("continued-in") {
        return Err("a conversa seguiu em outra sessão".into());
    }
    let msg = texto(&d);
    let erro = d.get("error").and_then(Value::as_str).unwrap_or("");
    let tipo_fala = d.get("type").and_then(Value::as_str).unwrap_or("");
    let creditos = tipo_fala == "assistant" && keep_ia::sessoes::pediu_creditos(&d);
    if !creditos && (tipo_fala != "assistant" || !matches!(erro, "authentication_failed" | "server_error" | "rate_limit")) {
        return Err(format!("última fala: {tipo_fala}{}", if erro.is_empty() { String::new() } else { format!(" ({erro})") }));
    }
    let tipo = match erro {
        _ if creditos => Tipo::Creditos,
        "server_error" if erro_de_trava(&msg) => Tipo::Login,
        "server_error" if erro_de_rede(&msg) => Tipo::Rede,
        "server_error" => return Err(format!("erro de servidor desconhecido ({:?})", corta(&msg, 50))),
        // A recusa de uma janela da conta, como o serviço a disse (ou a frase das versões que não a gravam).
        "rate_limit" if parada_no_limite(&d).is_some() => Tipo::Limite,
        "rate_limit" => return Err(format!("limite desconhecido ({:?})", corta(&msg, 50))),
        _ if erro_de_config(&msg) || !erro_de_login(&msg) => {
            return Err(format!("erro de autenticação que login não cura ({:?})", corta(&msg, 50)))
        }
        _ => Tipo::Login,
    };
    let quando_ms = carimbo_ms(&d);
    if quando_ms < inicio_ms {
        return Err("erro anterior a esta abertura".into());
    }
    let uuid = d.get("uuid").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| quando_ms.to_string());
    let parada = if tipo == Tipo::Limite { parada_no_limite(&d) } else { None };
    Ok(Erro { uuid, quando_ms, texto: msg, tipo, parada })
}

fn corta(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

fn compacto(t: &str) -> String {
    t.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Depois de `desde_ms` a conversa andou DE VERDADE (ferramenta executada, pedido da pessoa, texto do modelo
/// seguido de fala sem erro)? O pedaço que o Claude Code grava quando a conexão cai no meio da resposta não conta.
pub fn houve_progresso(caminho: &Path, desde_ms: u64) -> bool {
    let nossas: Vec<String> = [MSG_LOGIN, MSG_REDE, MSG_LIMITE].iter().map(|m| compacto(m)).collect();
    let mut depois: Option<Value> = None;
    let mut andou = false;
    falas_de_tras(caminho, |d| {
        let quando = carimbo_ms(d);
        if quando != 0 && quando < desde_ms {
            return false;
        }
        match d.get("type").and_then(Value::as_str) {
            Some("user") => {
                if tem(d, "tool_result") {
                    andou = true;
                    return false;
                }
                let t = texto(d);
                let t = t.trim();
                if !t.is_empty() && !t.starts_with('<') && !nossas.contains(&compacto(t)) {
                    andou = true;
                    return false;
                }
            }
            Some("assistant") => {
                let sem_erro = |x: &Value| x.get("error").is_none_or(Value::is_null);
                if sem_erro(d) && tem(d, "text") && depois.as_ref().is_some_and(sem_erro) {
                    andou = true;
                    return false;
                }
            }
            _ => {}
        }
        depois = Some(d.clone());
        true
    });
    andou
}

/// A mensagem virou fala da pessoa (mesmo que o modelo já tenha respondido depois)?
pub fn chegou(caminho: &Path, desde_ms: u64, mensagem: &str) -> bool {
    let alvo = compacto(mensagem);
    let mut achou = false;
    falas_de_tras(caminho, |d| {
        let quando = carimbo_ms(d);
        if quando != 0 && quando + 2000 < desde_ms {
            return false;
        }
        if d.get("type").and_then(Value::as_str) == Some("user") && compacto(&texto(d)).contains(&alvo) {
            achou = true;
            return false;
        }
        true
    });
    achou
}

// ------------------------------------------------------------------ tela

/// A tela da aba: as linhas sem cor, os limites da caixa e seu texto, sem a sugestão esmaecida.
#[derive(Clone, Debug, Default)]
pub struct Tela {
    pub linhas: Vec<String>,
    pub caixa: Option<usize>,
    pub digitado: String,
    pub rodape: usize,
    colagem: bool,
    /// O rascunho é mais alto que a caixa: só o fim dele está à vista ("─── ↑ 2 more ─"), em `digitado`.
    cheia: bool,
}

pub fn ler_tela(vt: &str) -> Tela {
    let (linhas, limpas) = keep_ia::tela::as_duas(vt);
    let codex = || {
        let i = (0..linhas.len()).rev().find(|&i| linhas[i].starts_with(['›', '»']))?;
        let fim = (i + 1..linhas.len()).find(|&j| keep_ia::tela::e_regua(&linhas[j]) || linhas[j].trim().is_empty())?;
        Some((i, fim))
    };
    let mut t = Tela {
        rodape: linhas.len(),
        colagem: vt.rfind("\x1b[?2004h") > vt.rfind("\x1b[?2004l"),
        ..Tela::default()
    };
    if let Some((i, fim)) = keep_ia::tela::caixa_do_claude(&linhas).or_else(codex) {
        let marca = keep_ia::tela::marca(&linhas[i]).unwrap();
        let partes = std::iter::once(limpas[i].split_once(marca).map(|(_, d)| d).unwrap_or(""))
            .chain(limpas[i + 1..fim].iter().map(String::as_str));
        t.digitado = partes.flat_map(str::split_whitespace).collect::<Vec<_>>().join(" ");
        t.caixa = Some(i);
        t.rodape = fim + 1;
    } else if let Some((i, cheia)) = caixa_sem_pe(&linhas) {
        let primeira = if cheia { "" } else { limpas[i].split_once('❯').map_or("", |(_, d)| d) };
        t.digitado = std::iter::once(primeira).chain(limpas[i + 1..].iter().map(String::as_str))
            .take_while(|l| !keep_ia::tela::e_regua(l)).flat_map(str::split_whitespace).collect::<Vec<_>>().join(" ");
        // Sem texto, o ❯ no fim da tela é o prompt de um shell.
        if !t.digitado.is_empty() {
            (t.caixa, t.cheia) = (Some(i), cheia);
        }
    }
    t.linhas = linhas;
    t
}

/// A caixa do Claude numa aba baixa demais para o rascunho (medido no 2.1.348, com 11 linhas): a régua de baixo sai da
/// tela e, com mais texto, o começo dele também, com o ❯ ("─── ↑ 2 more ─── nome ─"). A linha do ❯, ou a da régua que
/// diz quanto falta, e se falta.
fn caixa_sem_pe(linhas: &[String]) -> Option<(usize, bool)> {
    static CHEIA: OnceLock<Regex> = OnceLock::new();
    if let Some(i) = linhas.iter().rposition(|l| re(r"^─+ ↑ \d+ more ─", &CHEIA).is_match(l)) {
        return Some((i, true));
    }
    static OPCAO: OnceLock<Regex> = OnceLock::new();
    let i = linhas.iter().rposition(|l| l.starts_with('❯')).filter(|i| *i > 0)?;
    // A régua com o nome da conversa é sempre a da caixa. Sob uma sem nome, "❯ 1. Yes" pode ser a opção de uma pergunta
    // cortada pela tela, que o Enter responderia.
    let (nomeada, opcao) = (linhas[i - 1].trim_end().ends_with(" ─"), re(r"^❯\s*\d+[.)]\s", &OPCAO).is_match(&linhas[i]));
    (nomeada || (keep_ia::tela::e_regua(&linhas[i - 1]) && !opcao)).then_some((i, false))
}

impl Tela {
    /// A caixa do Claude numa aba estreita (a do celular): o nome da conversa toma a régua de cima dela.
    pub fn estreita(&self) -> bool {
        self.caixa.is_some_and(|i| self.linhas[i].starts_with('❯') && !keep_ia::tela::e_regua(&self.linhas[i - 1]))
    }
}

/// A vista não mostra a conversa ao vivo: (o que é, as teclas que voltam a ela).
pub fn vista_desviada(t: &Tela) -> Option<(&'static str, &'static [u8])> {
    let cheias: Vec<&String> = t.linhas.iter().filter(|l| !l.trim().is_empty()).collect();
    let base = &cheias[cheias.len().saturating_sub(4)..];
    if base.iter().any(|l| l.contains("Showing detailed transcript")) {
        return Some(("no modo transcrito (ctrl+o)", b"\x0f"));
    }
    if keep_ia::tela::dialogo_limite(&t.linhas) {
        return Some(("no diálogo do limite de uso", b"\x1b"));
    }
    if base.iter().any(|l| l.contains("enter to return") && l.contains("space to reply")) {
        return Some(("no painel de agentes", b"\x1b"));
    }
    if let Some(i) = t.caixa {
        static ROLADA: OnceLock<Regex> = OnceLock::new();
        let acima = t.linhas[i.saturating_sub(4)..i].join("\n");
        if re(r"new messages? \(ctrl\+End\)|Jump to bottom", &ROLADA).is_match(&acima) {
            return Some(("rolada para cima dentro do Claude", b"\x1b[1;5F"));
        }
    }
    None
}

/// A tela diz que o turno acabou, mesmo com a sessão `busy` (o Claude Code a deixa assim enquanto um workflow ou um
/// shell roda em segundo plano): a caixa à vista, sem "esc to interrupt" no rodapé e sem a linha do spinner
/// ("✶ Imagining… (36m 2s") logo acima da caixa, que o Claude mostra enquanto o turno roda. Na aba estreita em que o
/// nome da conversa toma a régua de cima, a tela não o diz: a linha do spinner pode ter ficado fora dela.
pub fn turno_parado_na_tela(t: &Tela) -> bool {
    static SPINNER: OnceLock<Regex> = OnceLock::new();
    let Some(caixa) = t.caixa else { return false };
    if t.estreita() || t.cheia {
        return false;
    }
    if t.linhas[t.rodape.min(t.linhas.len())..].join("\n").contains("esc to interrupt") {
        return false;
    }
    // "(36m 2s" no Claude que já conta o tempo; "(esc to interrupt)" no primeiro instante do turno.
    let spinner = re(r"…\s*\((?:\d|esc to interrupt)", &SPINNER);
    !t.linhas[caixa.saturating_sub(8)..caixa].iter().any(|l| {
        spinner.is_match(l) || (l.trim_start_matches([' ', '•']).starts_with("Working (") && l.contains("esc to interrupt"))
    })
}

/// Um gancho do Claude examina o pedido que acabou de sair da caixa ("✻ Doodling… (running UserPromptSubmit hooks…
/// 0/3 · 0s)", no 2.1.339): a caixa fica vazia por uns segundos e, se o gancho bloquear o pedido, ele volta a ela.
fn gancho_do_pedido(t: &Tela) -> bool {
    let Some(caixa) = t.caixa else { return false };
    // Só a linha do turno: da régua de cima da caixa para cima, até o pedido ecoado ou uma caixa anterior.
    t.linhas[..caixa.saturating_sub(1)]
        .iter()
        .rev()
        .take(6)
        .take_while(|l| !l.trim_start().starts_with(['❯', '>', '─']))
        .any(|l| l.contains("running UserPromptSubmit hook"))
}

/// Pode digitar? (sim, por quê, só falta o Enter).
pub fn tela_segura(t: &Tela, erro: &Erro) -> (bool, String, bool) {
    let Some(caixa) = t.caixa else { return (false, "sem caixa de entrada à vista".into(), false) };
    let rodape = t.linhas[t.rodape.min(t.linhas.len())..].join("\n");
    if rodape.contains("esc to interrupt") {
        return (false, "ocupada (esc to interrupt)".into(), false);
    }
    if rodape.contains("to view tasks") {
        return (false, "tarefa do rodapé selecionada".into(), false);
    }
    let acima = compacto(&t.linhas[..caixa].join("\n"));
    let mut marcas = vec![corta(erro.texto.trim(), 24)];
    if erro.tipo == Tipo::Login {
        marcas.extend(MARCAS_DE_LOGIN.iter().map(|m| m.to_string()));
    }
    // A parada nos créditos é retomada num processo novo (a porta dela), e a conversa reaberta não a mostra mais.
    if erro.tipo != Tipo::Creditos && !marcas.iter().any(|m| !m.is_empty() && acima.contains(&compacto(m))) {
        return (false, "o erro não aparece na tela".into(), false);
    }
    if !t.digitado.is_empty() {
        // Com ou sem o aviso do trabalho em segundo plano parado (`mensagem`).
        if compacto(&t.digitado).starts_with(&compacto(erro.tipo.mensagem())) {
            return (true, "a mensagem já está na caixa, falta o Enter".into(), true);
        }
        return (false, format!("caixa com texto ({:?})", corta(&t.digitado, 30)), false);
    }
    (true, "ociosa, caixa vazia, erro à vista".into(), false)
}

/// Segundos sem teclado nem mouse (no Mac, o HIDIdleTime; no Windows, o `GetLastInputInfo`). Sem leitura, 0: na
/// dúvida, a pessoa está por perto. O `KEEP_CONTINUAR_OCIOSO_S` dos testes diz os segundos, ou o arquivo que os diz.
pub fn ocioso_ha() -> f64 {
    let dito = std::env::var("KEEP_CONTINUAR_OCIOSO_S").ok();
    if let Some(v) = dito.and_then(|v| v.parse().ok().or_else(|| std::fs::read_to_string(&v).ok()?.trim().parse().ok())) {
        return v;
    }
    ocioso_do_sistema()
}

#[cfg(target_os = "macos")]
fn ocioso_do_sistema() -> f64 {
    let Ok(saida) = std::process::Command::new("/usr/sbin/ioreg").args(["-c", "IOHIDSystem", "-d", "4", "-r", "-k", "HIDIdleTime"]).output()
    else {
        return 0.0;
    };
    static R: OnceLock<Regex> = OnceLock::new();
    re(r#""HIDIdleTime"\s*=\s*(\d+)"#, &R)
        .captures(&String::from_utf8_lossy(&saida.stdout))
        .and_then(|c| c[1].parse::<f64>().ok())
        .map(|ns| ns / 1e9)
        .unwrap_or(0.0)
}

/// O Windows guarda quando foi a última entrada da sessão da pessoa (teclado, mouse) no mesmo relógio de `GetTickCount`.
#[cfg(windows)]
fn ocioso_do_sistema() -> f64 {
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut info = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: `info` tem o tamanho dito em `cbSize`, como a chamada pede; `GetTickCount` não recebe nada.
    unsafe {
        if GetLastInputInfo(&mut info) == 0 {
            return 0.0;
        }
        ocioso_de_ticks(GetTickCount(), info.dwTime)
    }
}

/// Sem leitura do sistema (Linux): na dúvida, a pessoa está por perto.
#[cfg(not(any(target_os = "macos", windows)))]
fn ocioso_do_sistema() -> f64 {
    0.0
}

/// Os segundos entre a última entrada e agora, dados os dois relógios do Windows (ms desde que ele ligou, em 32
/// bits: voltam a zero a cada 49,7 dias, e a subtração em ciclo acerta a conta nessa virada).
#[cfg_attr(not(windows), allow(dead_code))]
fn ocioso_de_ticks(agora: u32, ultimo: u32) -> f64 {
    f64::from(agora.wrapping_sub(ultimo)) / 1000.0
}

// ------------------------------------------------------------------ portas

/// O login da aba voltou: acesso e renovação presentes, acesso dentro do prazo.
fn credencial_boa(fixa: Option<&str>) -> (bool, String) {
    use keep_ia::contas::credencial::{self, Lido, Oauth};
    let lido = match fixa {
        Some(p) => credencial::fixa(Path::new(p)),
        None => credencial::global(),
    };
    let Lido::Ok(v) = lido else { return (false, "credencial ilegível ou ausente".into()) };
    let Some(o) = Oauth::de(&v) else { return (false, "credencial zerada".into()) };
    if o.acesso.is_none() || o.refresh.is_none() {
        return (false, "credencial zerada".into());
    }
    let falta = o.expira_em.unwrap_or(0) as i64 - crate::agora_ms() as i64;
    if falta <= 0 {
        return (false, "acesso expirado".into());
    }
    (true, format!("ok (expira em {} min)", falta / 60_000))
}

/// O login de quem roda num armazém de aba (`quente`: só o acesso; o refresh fica com o dono da conta e o Keep
/// espalha o acesso novo): voltou quando o armazém foi regravado DEPOIS do erro e o Claude já o relê
/// (`vale_em`: a regravação mais o cache de login dele). Um erro de depois disso é do acesso que a aba tem
/// (revogado ou vencido), e só uma renovação do Keep o cura. Não há refresh a exigir: a pergunta "o login caiu?" é
/// "o acesso daqui é outro e vale?".
fn porta_do_login_da_aba(vale_em: u64, erro_ms: u64, agora: u64, expira_em: Option<u64>) -> (bool, String) {
    if agora < vale_em {
        return (false, format!("o login da aba foi regravado há pouco; o Claude o relê em {} s", (vale_em - agora).div_ceil(1000)));
    }
    if erro_ms >= vale_em {
        return (false, "o acesso que a aba tem é o que falhou; espero o Keep renová-lo".into());
    }
    match expira_em {
        Some(e) if e > agora => (true, format!("ok (acesso novo, expira em {} min)", (e - agora) / 60_000)),
        _ => (false, "o acesso do armazém da aba está vencido".into()),
    }
}

/// Quando vence o acesso que a pasta guarda.
fn acesso_expira_em(pasta: &str) -> Option<u64> {
    use keep_ia::contas::credencial::{self, Lido, Oauth};
    let Lido::Ok(v) = credencial::fixa(Path::new(pasta)) else { return None };
    Oauth::de(&v)?.expira_em
}

/// A API responde? Qualquer resposta HTTP prova DNS, conexão e TLS.
fn rede_de_volta() -> (bool, String) {
    let url = std::env::var("KEEP_CONTINUAR_SONDA").unwrap_or_else(|_| "https://api.anthropic.com/api/hello".into());
    match keep_ia::rede::get(&url, &[("User-Agent", "keep-continuar".to_string())], Duration::from_secs(10)) {
        Ok(r) => (true, format!("a API respondeu (HTTP {})", r.status)),
        Err(e) => (false, format!("a API não responde ({e})")),
    }
}

/// O que segura o "continue" de uma parada no limite antes da medição, em `agora` (ms). `vale_em`: desde quando a
/// conta do armazém da aba vale no Claude (`quente::conta_vale_em`; `None` sem armazém de aba).
/// - Logo depois de uma troca a quente, o Claude ainda pede pela conta de antes (o cache de login): o "continue"
///   voltaria no limite e gastaria uma das tentativas, com 2 min até a próxima (uma aba em 29/10/2026,
///   08:15:33 e 08:17:34).
/// - A parada da própria conta em que a aba está: espera o recomeço que o serviço disse da janela recusada (a
///   medição pode ter até 5 min e ainda dizer folga). Num armazém de aba, é a parada de quando a conta dele já
///   valia no Claude. Sem armazém (o login global, que muda de conta por fora), é a que tem o recomeço medido da
///   conta de agora (`casa_com_a_conta`: a janela e o recomeço ditos); sem casar, quem decide é a medição.
/// A parada nos créditos só passa num processo novo: a porta abre quando a conversa foi reaberta depois dela
/// (`keep ia sincronizar`, com o Fable da conta em dia). No processo que parou, o "continue" pararia igual.
fn porta_dos_creditos(nasceu_ms: Option<u64>, erro_ms: u64) -> (bool, String) {
    match nasceu_ms {
        Some(nasceu) if nasceu > erro_ms => (true, "a conversa foi reaberta".into()),
        _ => (false, "a conversa ainda não foi reaberta".into()),
    }
}

fn porta_do_limite(vale_em: Option<u64>, erro: &Erro, casa_com_a_conta: impl Fn(&str, f64) -> bool, agora: u64) -> Option<String> {
    if let Some(falta) = vale_em.and_then(|v| v.checked_sub(agora)).filter(|f| *f > 0) {
        return Some(format!("a conta nova da aba vale no Claude em {} s", falta.div_ceil(1000)));
    }
    let p = erro.parada.as_ref()?;
    let recomeca = p.recomeca.filter(|r| *r * 1000.0 > agora as f64)?;
    let da_conta_atual = match vale_em {
        Some(v) => erro.quando_ms >= v,
        None => p.janela.as_deref().is_some_and(|j| casa_com_a_conta(j, recomeca)),
    };
    da_conta_atual.then(|| format!("a janela recusada recomeça {}", keep_ia::uso::momento(recomeca, agora as f64 / 1000.0)))
}

/// A conta da aba saiu do limite? A porta acima, depois a medição do rodapé "Consumo de IA". A conta é a que o
/// processo roda agora (`conta_do_processo`: o armazém da aba, trocado a quente, ou a pasta fixa, ou a global); sem
/// processo, a global.
fn cota_livre(pid: Option<u32>, erro: Option<&Erro>) -> (bool, String) {
    let linhas = keep_ia::uso::medir(false, None);
    let atual = pid.and_then(|p| keep_ia::abas::conta_do_processo(p, "claude", &keep_ia::contas::listar(false)).1);
    let da_aba = linhas.iter().find(|l| match &atual {
        Some(chave) => l.account.order_key == *chave,
        None => l.account.global(),
    });
    if let Some(e) = erro {
        let casa = |janela: &str, recomeca: f64| {
            let mut ditos = json!({});
            ditos[janela] = json!({ "resets_at": recomeca });
            let dona = keep_ia::abas::conta_dos_limites(&ditos, &linhas);
            da_aba.is_some_and(|l| dona.as_deref() == Some(l.account.order_key.as_str()))
        };
        if let Some(espera) = porta_do_limite(pid.and_then(keep_ia::quente::conta_vale_em), e, casa, crate::agora_ms()) {
            return (false, espera);
        }
    }
    // A folga para o modelo da conversa: numa conta só com o Fable ligado, a conversa no Fable segue a chavinha dele, e
    // não a geral desligada (que a fazia parecer cheia para sempre).
    let fable = pid.is_some_and(keep_ia::abas::no_fable);
    match da_aba {
        Some(l) if l.disponivel_para(crate::agora_ms() as f64 / 1000.0, fable) => (true, "a conta da aba tem folga".into()),
        Some(_) => (false, "a conta da aba segue no limite".into()),
        None => (false, "não sei qual conta a aba usa".into()),
    }
}

// ------------------------------------------------------------------ conversas abertas

#[derive(Clone, Debug)]
pub struct Conversa {
    pub ws: String,
    pub tab: u32,
    pub pid: u32,
    pub sid: String,
    pub inicio_ms: u64,
    pub fixa: Option<String>,
    pub rotulo: String,
}

/// As sessões do Claude gravadas em `~/.claude/sessions` e nas configurações das IAs presas, estas só com o `cwd`
/// dentro da pasta presa (`keep_ia::caminhos::pastas_de_sessoes`). A de `~/.claude` vem primeiro e vence.
fn sessoes_brutas() -> HashMap<u32, Value> {
    let mut saida = HashMap::new();
    for (pasta, presa) in keep_ia::caminhos::pastas_de_sessoes() {
        for e in std::fs::read_dir(&pasta).into_iter().flatten().flatten() {
            let Some(texto) = keep_ia::caminhos::le_sessao(&e.path()) else { continue };
            let Ok(v) = serde_json::from_str::<Value>(&texto) else { continue };
            let cwd = v.get("cwd").and_then(Value::as_str).unwrap_or_default();
            let Some(pid) = v.get("pid").and_then(Value::as_u64).and_then(|p| u32::try_from(p).ok()) else { continue };
            // Só a sessão do processo que a gravou: um arquivo velho de um Claude que caiu, com o pid reaproveitado,
            // não encobre a sessão de quem roda agora. E a IA presa grava na pasta de sessões dela o que quiser: dali,
            // só a de um processo que sobe com essa configuração própria (`caminhos::sessao_da_presa`).
            if !keep_ia::sessoes::mesmo_processo(&v, pid) || !keep_ia::caminhos::sessao_da_presa(pid, cwd, presa.as_ref()) {
                continue;
            }
            saida.entry(pid).or_insert(v);
        }
    }
    saida
}

/// As conversas do Claude abertas em abas do Keep, cada uma com a sessão que a aba mostra (a estacionada em
/// segundo plano mostra a do processo `bg`).
pub fn conversas(lista: &daemon::Retrato) -> (Vec<Conversa>, Vec<(String, String)>) {
    let contas = keep_ia::contas::listar(false);
    let brutas = sessoes_brutas();
    let fundo: HashMap<String, &Value> = brutas
        .values()
        .filter(|v| v.get("kind").and_then(Value::as_str) == Some("bg"))
        .filter_map(|v| Some((v.get("jobId")?.as_str()?.to_string(), v)))
        .collect();
    let (mut validas, mut ignoradas) = (Vec::new(), Vec::new());
    let pausada = keep_ia::pausa::pausadas(lista);
    for ia in keep_ia::abas::das_abas(lista, &contas) {
        let rotulo = format!("{}#{}", ia.workspace, ia.aba);
        if ia.agente != "claude" {
            continue;
        }
        // Intocável até a pessoa retomar: nem "continue", nem aviso, nem mensagem da aba geral.
        if pausada(&ia.workspace, ia.aba) {
            ignoradas.push((rotulo, "pausada pela pessoa".into()));
            continue;
        }
        if ia.vinculo != "exato" {
            ignoradas.push((rotulo, "aba sem vínculo exato (keepd antigo): não digito".into()));
            continue;
        }
        let Some(sessao) = keep_ia::sessoes::sessao_claude(ia.pid) else {
            ignoradas.push((rotulo, "sem a sessão do Claude (ou pid reaproveitado)".into()));
            continue;
        };
        if !matches!(sessao.tipo.as_str(), "" | "interactive") {
            continue;
        }
        let bruta = brutas.get(&ia.pid);
        let mut sid = sessao.id.clone();
        let mut inicio = bruta.and_then(|v| v.get("startedAt")).and_then(Value::as_u64).unwrap_or(0);
        if let Some(job) = bruta.and_then(|v| v.get("parkedJobId")).and_then(Value::as_str) {
            let Some(bg) = fundo.get(job) else {
                ignoradas.push((rotulo, format!("estacionada em segundo plano ({job}) sem a sessão bg")));
                continue;
            };
            let Some(bsid) = bg.get("sessionId").and_then(Value::as_str) else { continue };
            sid = bsid.to_string();
            inicio = bg.get("startedAt").and_then(Value::as_u64).unwrap_or(0);
        }
        // A conversa que o Keep reabriu (`keep_ia::remote_control`) está aberta desde antes disso.
        let inicio = keep_ia::remote_control::aberta_desde(&sid, inicio);
        let fixa = keep_ia::processos::variavel(ia.pid, "CLAUDE_SECURESTORAGE_CONFIG_DIR").filter(|v| !v.is_empty());
        validas.push(Conversa { ws: ia.workspace, tab: ia.aba, pid: ia.pid, sid, inicio_ms: inicio, fixa, rotulo });
    }
    (validas, ignoradas)
}

// ------------------------------------------------------------------ estado e registro

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Registro {
    #[serde(default)]
    erro: String,
    #[serde(default)]
    at: u64,
    #[serde(default)]
    seguidas: u32,
    #[serde(default)]
    aviso: String,
}

fn arquivo_estado() -> PathBuf {
    crate::pasta().join("continuar.json")
}

fn registrar(texto: &str) {
    use std::io::Write;
    let arq = crate::pasta().join("continuar.log");
    let _ = std::fs::create_dir_all(crate::pasta());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(arq) {
        let _ = writeln!(f, "{}  {texto}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"));
    }
}

pub(crate) fn tela_da_aba(ws: &str, tab: u32) -> Option<Tela> {
    daemon::tela_vt(ws, tab).ok().map(|vt| ler_tela(&vt))
}

pub(crate) fn manda(ws: &str, tab: u32, dados: &[u8]) -> bool {
    let Ok(l) = daemon::listar() else { return false };
    let Some(a) = l.aba(ws, tab) else { return false };
    let Ok(mut t) = daemon::Teclado::liga(a) else { return false };
    let ok = t.manda(dados).is_ok();
    // O daemon lê o que veio antes de ver a conexão fechar (`aba::DEMORA_AO_SAIR`): fechada na hora, a tecla se
    // perdia (a resposta do `keep geral responder` não chegava à aba).
    std::thread::sleep(Duration::from_millis(150));
    ok
}

/// Nada foi digitado: a tela mostra uma pergunta, uma janela ou outra vista.
pub const SEM_CAIXA: &str = "sem caixa de entrada à vista";

/// Digita na caixa da conversa, espera ver o texto nela e aperta Enter até ela soltar o texto: o que o Keep digita não
/// fica preso na caixa (pedido de 16/12/2026). Nunca aperta Enter sem ver a caixa, que pode ser uma pergunta. O rascunho
/// que já estava nela o Claude guarda (Ctrl+S) e devolve depois do envio.
pub fn digitar(ws: &str, tab: u32, mensagem: &str, so_enter: bool, ociosa_s: f64) -> Result<(), String> {
    let enviar = || {
        let esperado = compacto(mensagem);
        if esperado.is_empty() || mensagem.chars().any(|c| c.is_control() && c != '\n') {
            return Err("a mensagem precisa ser texto".into());
        }
        let l = daemon::listar()?;
        let a = l.aba(ws, tab).ok_or("a aba sumiu")?;
        // O número da aba se repete entre workspaces; o nome do workspace vai ao arquivo só com letras e números.
        let nome: String = ws.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
        let _trava = crate::Trava::esperar(&format!(".envio-{}-{nome}-{tab}.lock", l.daemon.pid), Duration::from_secs(20))
            .ok_or("outro envio para a aba em andamento")?;
        let mut teclado = daemon::Teclado::liga(a)?;
        let ociosa = || ociosa_s == 0.0 || ocioso_ha() >= ociosa_s;
        let ler = || {
            let t = tela_da_aba(ws, tab)?;
            let i = t.caixa?;
            let prog = if matches!(keep_ia::tela::marca(&t.linhas[i]), Some('›' | '»')) {
                keep_ia::tela::Programa::Codex
            } else {
                keep_ia::tela::Programa::Claude
            };
            // Só a caixa da conversa, nunca o seletor de uma pergunta ou a do histórico.
            // Nem a da espera do limite de uso, que o Claude não lê até o limite voltar.
            (vista_desviada(&t).is_none()
                && keep_ia::tela::situacao(&prog, &t.linhas, &t.linhas).0 != keep_ia::tela::Estado::Dialogo
                && !keep_ia::tela::rodape_do_limite(&t.linhas))
                .then_some(t)
        };
        if !ociosa() {
            return Err("a pessoa voltou ao teclado".into());
        }
        let mut antes = ler().ok_or(SEM_CAIXA)?;
        if !so_enter && gancho_do_pedido(&antes) {
            // O que se digitasse agora se misturaria ao pedido que o gancho bloquear (08/12/2026: o aviso da aba geral
            // entrou enquanto o Jev examinava o pedido da pessoa, e os dois ficaram juntos na caixa, nenhum enviado).
            // Sai daqui com duas leituras seguidas sem o gancho: o pedido bloqueado já voltou à caixa.
            let limite = std::time::Instant::now() + Duration::from_secs(30);
            let mut livres = 0;
            while livres < 2 {
                if std::time::Instant::now() >= limite {
                    return Err("um gancho do Claude ainda examina o pedido anterior".into());
                }
                std::thread::sleep(Duration::from_millis(400));
                antes = ler().ok_or(SEM_CAIXA)?;
                livres = if gancho_do_pedido(&antes) { 0 } else { livres + 1 };
            }
        }
        let trabalhando = !turno_parado_na_tela(&antes);
        let prazo_enter = Duration::from_secs(if trabalhando { 3 } else { 1 });
        let passo = Duration::from_millis(200);
        let colagem = antes.colagem;
        let pronto = |t: &Tela| {
            static COLADO: OnceLock<Regex> = OnceLock::new();
            let lido = compacto(&t.digitado);
            lido == esperado
                || (t.cheia && esperado.ends_with(&lido))
                || (!so_enter && colagem && (
                    re(r"^\[Pasted text #\d+(?: \+\d+ lines?)?\]$", &COLADO).is_match(&t.digitado)
                    || t.digitado == format!("[Pasted Content {} chars]", mensagem.chars().count())
                ))
        };

        if so_enter {
            if !pronto(&antes) {
                return Err("a mensagem já não está na caixa".into());
            }
        } else {
            if !antes.digitado.is_empty() {
                if antes.caixa.is_some_and(|i| matches!(keep_ia::tela::marca(&antes.linhas[i]), Some('›' | '»'))) {
                    return Err("a caixa já tem texto".into());
                }
                teclado.manda(b"\x13")?;
                daemon::espera(Duration::from_secs(5), passo, || ler().filter(|t| t.digitado.is_empty()))
                    .ok_or("a caixa já tem texto, e o Claude não o guardou")?;
            }
            if colagem {
                // Uma colagem fechada evita que a IA interprete o aviso como várias rajadas de teclado.
                teclado.manda(format!("\x1b[200~{mensagem}\x1b[201~").as_bytes())?;
            } else if mensagem.contains('\n') {
                return Err("o programa da aba não recebe colagem: cada linha iria como uma mensagem".into());
            } else {
                teclado.manda(mensagem.as_bytes())?;
            }
        }
        std::thread::sleep(passo);
        let mut ultima = None;
        // O Mac carregado demora a desenhar a caixa. O texto que não é só o nosso (a pessoa digitou junto) vai depois de
        // 3 s parado.
        let mut parado: Option<(String, std::time::Instant)> = None;
        let destaque = daemon::espera(Duration::from_secs(30), passo, || {
            ultima = ler();
            let t = ultima.as_ref().filter(|t| !t.digitado.is_empty())?;
            let desde = match &parado {
                Some((d, desde)) if *d == t.digitado => *desde,
                _ => parado.insert((t.digitado.clone(), std::time::Instant::now())).1,
            };
            (pronto(t) || desde.elapsed() >= Duration::from_secs(3)).then(|| t.digitado.clone())
        });
        let motivo = if let Some(destaque) = destaque {
            for _ in 0..10 {
                teclado.manda(b"\r")?;
                std::thread::sleep(passo);
                // A caixa pode sumir quando o turno começa. Só repita a tecla com o texto ainda nela; outro no lugar é um
                // rascunho guardado que o Claude devolveu.
                let solta = |t: &Tela| !(pronto(t) || t.digitado == destaque || compacto(&t.digitado).contains(&esperado));
                daemon::espera(prazo_enter, passo, || {
                    ultima = ler();
                    ultima.as_ref().filter(|t| solta(t)).map(|_| ())
                });
                if ultima.as_ref().is_none_or(solta) {
                    return Ok(());
                }
            }
            "a mensagem ficou na caixa depois de dez Enter"
        } else {
            // Com a caixa à vista e vazia, o Enter nada faz, ou manda o texto que ela ainda vai desenhar.
            if ultima.is_some() {
                teclado.manda(b"\r")?;
            }
            "a caixa não mostrou a mensagem"
        };

        if !so_enter && ultima.zip(ler()).is_some_and(|(ultima, atual)| {
            let lido = compacto(&atual.digitado);
            !lido.is_empty() && ultima.digitado == atual.digitado
                && (pronto(&atual) || esperado.starts_with(&lido))
        }) {
            // Começamos com a caixa vazia e só apagamos texto reconhecido como nosso.
            teclado.manda(&vec![0x7f; mensagem.chars().count()])?;
            if daemon::espera(prazo_enter, passo, || ler().filter(|t| t.digitado.is_empty())).is_none() {
                return Err(format!("{motivo}; não confirmei a limpeza da caixa"));
            }
        }
        Err(motivo.into())
    };
    let resultado = enviar();
    if let Err(ref e) = resultado {
        registrar(&format!("{ws}:{tab}: envio cancelado: {e}"));
    }
    resultado
}

/// Uma rodada. `seco`: diz o que faria. `status`: o que vê, só leitura.
pub fn rodada(seco: bool, status: bool) -> Result<Value, String> {
    let Some(_trava) = crate::Trava::pegar(".continuar.lock") else {
        return Ok(json!({ "motivo": "outra rodada em andamento" }));
    };
    let lista = daemon::listar()?;
    let (abertas, ignoradas) = conversas(&lista);
    let mut estado: BTreeMap<String, Registro> = crate::ler(&arquivo_estado()).unwrap_or_default();
    let agora = crate::agora_ms();
    let vivas: Vec<&str> = abertas.iter().map(|c| c.sid.as_str()).collect();
    estado.retain(|sid, r| vivas.contains(&sid.as_str()) || agora.saturating_sub(r.at) <= ESQUECE_MS);

    let mut vistas = Vec::new();
    let mut portas: HashMap<(Tipo, Option<String>), (bool, String)> = HashMap::new();
    let mut enviadas: Vec<(Conversa, PathBuf, Tipo, u64, u32)> = Vec::new();
    for c in &abertas {
        let Some(caminho) = transcrito(&c.sid) else {
            vistas.push(json!({ "aba": c.rotulo, "situacao": "sem transcrito" }));
            continue;
        };
        let erro = match avaliar(&caminho, c.inicio_ms) {
            Ok(e) => e,
            Err(motivo) => {
                let situacao = avisar_fundo_parado(c, seco || status).unwrap_or(motivo);
                vistas.push(json!({ "aba": c.rotulo, "situacao": situacao }));
                continue;
            }
        };
        let r = estado.entry(c.sid.clone()).or_default();
        let aviso = |r: &mut Registro, chave: &str, texto: String| {
            let marca = format!("{}|{chave}", erro.uuid);
            if r.aviso != marca && !seco && !status {
                registrar(&format!("{}: {texto}", c.rotulo));
            }
            r.aviso = marca;
        };
        let idade_min = if erro.tipo == Tipo::Rede && erro_de_servidor(&erro.texto) { IDADE_SERVIDOR_MS } else { IDADE_MIN_MS };
        if agora.saturating_sub(erro.quando_ms) < idade_min {
            vistas.push(json!({ "aba": c.rotulo, "situacao": "parada há pouco: dou tempo" }));
            continue;
        }
        // A parada no limite de um turno que só o aviso de uma tarefa em segundo plano abriu não tem pedido pendente: o
        // "continue" releria a conversa à toa (pedido de 12/12/2026: uma espera de 55 min que acabou no limite).
        if erro.tipo == Tipo::Limite && keep_ia::sessoes::turno_aberto_por_tarefa(&caminho) {
            let texto = "parada no limite num turno que só uma tarefa em segundo plano abriu, sem pedido pendente: não retomo";
            aviso(r, "tarefa", texto.to_string());
            vistas.push(json!({ "aba": c.rotulo, "situacao": texto }));
            continue;
        }
        let fixa = c.fixa.clone();
        // A porta do limite é de cada conversa (o processo e a parada dele); a do login, de cada armazém; a da rede, uma.
        let chave = (erro.tipo, match erro.tipo {
            Tipo::Rede => None,
            Tipo::Limite | Tipo::Creditos => Some(format!("pid:{}", c.pid)),
            Tipo::Login => fixa.clone(),
        });
        let (boa, porque) = portas
            .entry(chave)
            .or_insert_with(|| match erro.tipo {
                Tipo::Login => match (fixa.as_deref(), keep_ia::quente::conta_vale_em(c.pid)) {
                    (Some(pasta), Some(vale_em)) => {
                        porta_do_login_da_aba(vale_em, erro.quando_ms, crate::agora_ms(), acesso_expira_em(pasta))
                    }
                    _ => credencial_boa(fixa.as_deref()),
                },
                Tipo::Rede => rede_de_volta(),
                Tipo::Limite => cota_livre(Some(c.pid), Some(&erro)),
                Tipo::Creditos => porta_dos_creditos(keep_ia::processos::inicio_ms(c.pid), erro.quando_ms),
            })
            .clone();
        if !boa {
            aviso(r, "porta", format!("parada; {} ainda não voltou ({porque}) -- espero", erro.tipo.nome()));
            vistas.push(json!({ "aba": c.rotulo, "situacao": format!("parada; {} ainda não voltou ({porque})", erro.tipo.nome()) }));
            continue;
        }
        // O Claude Code 2.1.312+ não escreve mais "esc to interrupt": quem diz que ele trabalha é a sessão dele.
        // Sem isto, o "continue" ia para a caixa de um Claude trabalhando (cuja última fala principal ainda era a
        // parada) e ficava lá sem Enter, dobrado na rodada seguinte (uma aba em 06/11/2026).
        // Antes de qualquer tecla: o Esc que volta a vista interromperia o trabalho.
        // Mas a sessão segue `busy` enquanto um workflow ou um shell roda em segundo plano, com o turno já parado no
        // erro (uma aba ficou assim 3 h em 24/11/2026, sem ninguém retomar): aí quem decide é a tela.
        if keep_ia::sessoes::sessao_claude(c.pid).is_some_and(|s| s.status == "busy")
            && !tela_da_aba(&c.ws, c.tab).is_some_and(|t| turno_parado_na_tela(&t))
        {
            let texto = "parada no transcrito, mas a sessão diz que o Claude trabalha";
            aviso(r, "trabalhando", texto.to_string());
            vistas.push(json!({ "aba": c.rotulo, "situacao": texto }));
            continue;
        }
        // a tela: volta à conversa se a vista está desviada e a pessoa longe
        let mut tela = tela_da_aba(&c.ws, c.tab).unwrap_or_default();
        let mut motivo_desvio = None;
        for _ in 0..3 {
            let Some((oque, teclas)) = vista_desviada(&tela) else {
                motivo_desvio = None;
                break;
            };
            motivo_desvio = Some(oque);
            if seco || status || ocioso_ha() < OCIOSO_PARA_MEXER_S || !manda(&c.ws, c.tab, teclas) {
                break;
            }
            std::thread::sleep(Duration::from_millis(400));
            tela = tela_da_aba(&c.ws, c.tab).unwrap_or_default();
        }
        if let Some(oque) = motivo_desvio {
            let texto = format!("parada, mas a vista está {oque} e você está por perto");
            aviso(r, "vista", texto.clone());
            vistas.push(json!({ "aba": c.rotulo, "situacao": texto }));
            continue;
        }
        let (pode, motivo, so_enter) = tela_segura(&tela, &erro);
        if !pode {
            aviso(r, &format!("tela:{motivo}"), format!("parada, mas não digito: {motivo}"));
            vistas.push(json!({ "aba": c.rotulo, "situacao": format!("parada, mas não digito: {motivo}") }));
            continue;
        }
        let mut seguidas = r.seguidas;
        if r.at != 0 && (houve_progresso(&caminho, r.at) || agora.saturating_sub(r.at) > RECOMECA_MS) {
            seguidas = 0;
        } else if agora.saturating_sub(r.at) < ESPERA_MS {
            vistas.push(json!({ "aba": c.rotulo, "situacao": "mandei há pouco: espero" }));
            continue;
        }
        if seguidas >= MAX_SEGUIDAS {
            aviso(r, "desisti", format!("{seguidas} continuações sem a conversa andar -- desisto (volto se ela andar ou em 1 h)"));
            vistas.push(json!({ "aba": c.rotulo, "situacao": "desisti por agora" }));
            continue;
        }
        if seco || status {
            vistas.push(json!({ "aba": c.rotulo, "situacao": format!("mandaria continuar ({motivo})") }));
            continue;
        }
        // Na queda da rede, não: as conversas pararam juntas há pouco, e o cache delas ainda vale.
        if let Err(porque) = if erro.tipo == Tipo::Rede { Ok(()) } else { tomar_a_vez(c, &caminho) } {
            aviso(r, "vez", format!("parada; espero a vez de retomar ({porque})"));
            vistas.push(json!({ "aba": c.rotulo, "situacao": format!("espera a vez de retomar ({porque})") }));
            continue;
        }
        // o estado vai ao disco ANTES de digitar: sem ele, a espera e o teto não valeriam
        *r = Registro { erro: erro.uuid.clone(), at: agora, seguidas: seguidas + 1, aviso: String::new() };
        crate::gravar(&arquivo_estado(), &estado).map_err(|e| format!("não gravei o estado ({e}): não digito"))?;
        match digitar(&c.ws, c.tab, &mensagem(erro.tipo, &c.sid), so_enter, 0.0) {
            Ok(()) => enviadas.push((c.clone(), caminho, erro.tipo, agora, seguidas + 1)),
            Err(e) => {
                registrar(&format!("{}: parou em {:?}, {} de volta, mas {e}", c.rotulo, corta(&erro.texto, 40), erro.tipo.nome()));
                vistas.push(json!({ "aba": c.rotulo, "situacao": e }));
            }
        }
    }
    // digita em todas primeiro e confere depois, num prazo único
    let fim = std::time::Instant::now() + CONFIRMA;
    let mut confirmadas = Vec::new();
    while confirmadas.len() < enviadas.len() && std::time::Instant::now() < fim {
        std::thread::sleep(Duration::from_millis(500));
        for (c, caminho, tipo, desde, _) in &enviadas {
            if !confirmadas.contains(&c.sid) && chegou(caminho, *desde, tipo.mensagem()) {
                confirmadas.push(c.sid.clone());
            }
        }
    }
    for (c, _, tipo, _, n) in &enviadas {
        let ok = confirmadas.contains(&c.sid);
        if ok && *tipo == Tipo::Limite {
            let _ = std::fs::remove_file(keep_ia::trocar::fundo_parado(&c.sid));
        }
        registrar(&format!(
            "{}: {} de volta -> mandei continuar ({n}ª) -- {}",
            c.rotulo,
            tipo.nome(),
            if ok { "a mensagem entrou" } else { "SEM confirmação no transcrito" }
        ));
        vistas.push(json!({ "aba": c.rotulo, "situacao": if ok { "mandei continuar" } else { "mandei continuar, sem confirmação" } }));
    }
    if !seco && !status {
        let _ = crate::gravar(&arquivo_estado(), &estado);
    }
    // no --status, as três portas da aba global, para ver de longe se cada causa voltou
    let portas_globais = status.then(|| {
        let porta = |(boa, porque): (bool, String)| json!({ "aberta": boa, "porque": porque });
        json!({ "login": porta(credencial_boa(None)), "rede": porta(rede_de_volta()), "limite": porta(cota_livre(None, None)) })
    });
    Ok(json!({
        "versao": crate::VERSAO,
        "portas": portas_globais,
        "conversas": vistas,
        "ignoradas": ignoradas.iter().map(|(a, m)| json!({ "aba": a, "motivo": m })).collect::<Vec<_>>(),
        "enviadas": enviadas.len(),
        "confirmadas": confirmadas.len(),
    }))
}

pub fn cli(args: &[String]) -> i32 {
    let tem = |o: &str| args.iter().any(|a| a == o);
    // A aba pausada que a pessoa fechou solta o que estava parado, e a que voltou a ter algo andando para de novo.
    if !tem("--seco") && !tem("--status") {
        let _ = crate::pausa::manter();
    }
    let resposta = rodada(tem("--seco"), tem("--status"));
    // A aba geral de cada workspace anda com esta rodada, que os dois apps já pedem a cada 15 s (`geral`). O que ela
    // faz vai ao `geral.log`; um erro dela não muda a resposta desta.
    if !tem("--seco") && !tem("--status") {
        let _ = crate::geral::rodada(false);
        // E a fila das abas novas que a memória segurou anda (`fila`), na mesma batida, e mede de novo a cada leitura
        // até perto da batida seguinte, se ainda esperar memória.
        let _ = crate::fila::andar_ate(std::time::Duration::from_secs(10));
        // E a aba parada na pergunta de confiança na pasta, sem ninguém para responder, é respondida.
        for (ws, aba) in keep_ia::confiar::responder_paradas() {
            registrar(&format!("{ws}:{aba}: respondi sim à pergunta de confiança na pasta"));
        }
        // E a parada na pergunta de como retomar a conversa grande: inteira, quando cabe e a conta tem cota, ou pelo resumo.
        for (ws, aba, como) in keep_ia::confiar::responder_retomadas() {
            registrar(&format!("{ws}:{aba}: retomei a conversa {como}"));
        }
    }
    match resposta {
        Ok(v) => {
            println!("{v}");
            0
        }
        Err(e) => {
            println!("{}", json!({ "versao": crate::VERSAO, "erro": e }));
            1
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn transcrito_com(linhas: &[Value]) -> tempfile::NamedTempFile {
        let f = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(f.path(), linhas.iter().map(|l| l.to_string() + "\n").collect::<String>()).unwrap();
        f
    }

    fn fala(tipo: &str, texto: &str, quando: &str) -> Value {
        json!({ "type": tipo, "timestamp": quando, "uuid": format!("u-{quando}"), "message": { "content": [{ "type": "text", "text": texto }] } })
    }

    fn erro(tipo_erro: &str, texto: &str, quando: &str) -> Value {
        let mut v = fala("assistant", texto, quando);
        v["error"] = json!(tipo_erro);
        v
    }

    #[test]
    fn so_a_ultima_fala_de_erro_conta() {
        let f = transcrito_com(&[
            fala("user", "faça", "2026-10-13T01:00:00Z"),
            erro("authentication_failed", "Not logged in · Please run /login", "2026-10-13T01:00:05Z"),
            json!({ "type": "system", "timestamp": "2026-10-13T01:00:06Z" }),
            json!({ "type": "user", "isMeta": true, "message": { "content": "meta" } }),
            fala("user", "<local-command-stdout>Login successful</local-command-stdout>", "2026-10-13T01:00:07Z"),
        ]);
        let e = avaliar(f.path(), 0).unwrap();
        assert_eq!(e.tipo, Tipo::Login);
        assert!(avaliar(f.path(), carimbo_ms(&json!({ "timestamp": "2026-10-13T01:00:06Z" }))).is_err(), "erro anterior à abertura");
        let mencao = transcrito_com(&[fala("assistant", "o erro Not logged in aparece quando…", "2026-10-13T01:00:00Z")]);
        assert!(avaliar(mencao.path(), 0).is_err(), "só mencionar a frase não é parar");
    }

    #[test]
    fn o_login_da_aba_volta_quando_o_armazem_foi_regravado_depois_do_erro() {
        let (erro, vale, agora, expira) = (1_000_000u64, 1_030_000u64, 1_040_000u64, Some(1_040_000 + 7 * 3_600_000));
        // Regravado depois do erro (a janela de 3-5 s da renovação), o Claude já o relê: continua.
        let (boa, porque) = porta_do_login_da_aba(vale, erro, agora, expira);
        assert!(boa, "{porque}");
        // O cache de 30 s do Claude ainda não passou: espera.
        assert!(!porta_do_login_da_aba(vale, erro, vale - 5_000, expira).0);
        // O erro é mais novo que a regravação: o acesso daqui é o que falhou, só uma renovação do Keep o cura.
        assert!(!porta_do_login_da_aba(vale, vale + 1, agora + 10_000, expira).0);
        // Regravado, mas com o acesso já vencido: não adianta.
        assert!(!porta_do_login_da_aba(vale, erro, agora, Some(agora - 1)).0);
        assert!(!porta_do_login_da_aba(vale, erro, agora, None).0);
    }

    #[test]
    fn rede_limite_e_o_que_login_nao_cura() {
        let rede = transcrito_com(&[erro("server_error", "API Error: Connection lost mid-response", "2026-10-13T01:00:00Z")]);
        assert_eq!(avaliar(rede.path(), 0).unwrap().tipo, Tipo::Rede);
        let lim = transcrito_com(&[erro("rate_limit", "You've hit your session limit · resets 5:10pm", "2026-10-13T01:00:00Z")]);
        assert_eq!(avaliar(lim.path(), 0).unwrap().tipo, Tipo::Limite);
        let chave = transcrito_com(&[erro("authentication_failed", "Invalid API key · Please run /login", "2026-10-13T01:00:00Z")]);
        assert!(avaliar(chave.path(), 0).is_err());
        let seguiu = transcrito_com(&[erro("authentication_failed", "Not logged in", "2026-10-13T01:00:00Z"), json!({ "type": "continued-in" })]);
        assert!(avaliar(seguiu.path(), 0).is_err());
    }

    #[test]
    fn o_continue_do_limite_diz_o_trabalho_em_segundo_plano_que_a_troca_parou() {
        let d = tempfile::tempdir().unwrap();
        let arq = d.path().join("conversa");
        assert_eq!(mensagem_com(Tipo::Limite, &arq), MSG_LIMITE, "sem nada parado");
        std::fs::write(&arq, "1 shell").unwrap();
        let m = mensagem_com(Tipo::Limite, &arq);
        assert!(m.starts_with(MSG_LIMITE) && m.contains("(1 shell) parou com a saída do Claude"), "{m}");
        assert_eq!(mensagem_com(Tipo::Login, &arq), MSG_LOGIN, "só o limite troca de conta");
        // O de mais de uma hora é de outra troca.
        let velho = std::time::SystemTime::now() - Duration::from_millis(RECOMECA_MS + 60_000);
        std::fs::File::options().write(true).open(&arq).unwrap().set_modified(velho).unwrap();
        assert_eq!(mensagem_com(Tipo::Limite, &arq), MSG_LIMITE);
    }

    #[test]
    fn a_parada_nos_creditos_continua_so_depois_da_reabertura() {
        // Como o Claude Code 2.1.335 a grava: sem `error`, só o `apiError` (02/12/2026).
        let mut parada = fala("assistant", "Claude stopped here because Fable 5.2 now requires usage credits. Switch models with /model, or send a message to choose again.", "2026-12-03T01:15:38.999Z");
        parada["apiError"] = json!("consent_unanswered");
        let t = transcrito_com(&[parada]);
        let erro = avaliar(t.path(), 0).unwrap();
        assert_eq!(erro.tipo, Tipo::Creditos);
        assert!(erro.tipo.mensagem().starts_with("continue: "));
        // No processo que parou, o "continue" pararia igual: só depois que a conversa reabre.
        assert!(!porta_dos_creditos(Some(erro.quando_ms - 1), erro.quando_ms).0);
        assert!(porta_dos_creditos(Some(erro.quando_ms + 1), erro.quando_ms).0);
        assert!(!porta_dos_creditos(None, erro.quando_ms).0);
        // A conversa reaberta não mostra mais a parada (visto no 2.1.335): a caixa vazia e nada rodando bastam.
        let reaberta = "⏺ ok\n──────────────\n❯ \n──────────────\n  ⏵⏵ bypass permissions on\n";
        assert!(tela_segura(&ler_tela(reaberta), &erro).0, "{:?}", tela_segura(&ler_tela(reaberta), &erro));
        assert!(!tela_segura(&ler_tela(&reaberta.replace("❯ ", "❯ um rascunho")), &erro).0, "com texto na caixa, não");
        // Nas outras paradas o erro tem de estar à vista, como sempre.
        let limite = Erro { tipo: Tipo::Limite, ..erro.clone() };
        assert_eq!(tela_segura(&ler_tela(reaberta), &limite).1, "o erro não aparece na tela");
    }

    #[test]
    fn o_limite_vale_pelo_que_o_servico_disse_e_nao_pela_frase() {
        let recusa = |tipo: &str, frase: &str| {
            let mut e = erro("rate_limit", frase, "2026-11-04T18:54:42.688Z");
            e["quotaLimits"] = json!({ "status": "rejected", "resetsAt": 1793833200, "rateLimitType": tipo });
            e
        };
        // Uma frase nova para a semanal da conta: a recusa gravada basta.
        let nova = transcrito_com(&[recusa("seven_day", "Weekly allowance used up · resets 8pm")]);
        assert_eq!(avaliar(nova.path(), 0).unwrap().tipo, Tipo::Limite);
        // O limite de um modelo só segue como antes: sem a frase conhecida, não se digita nada.
        let fable = transcrito_com(&[recusa("seven_day_fable", "You've reached your Fable limit.")]);
        assert!(avaliar(fable.path(), 0).unwrap_err().starts_with("limite desconhecido"));
    }

    #[test]
    fn o_continue_espera_o_cache_de_login_e_o_recomeco_da_propria_conta() {
        const AGORA: u64 = 1_793_818_000_000; // 04/11/2026, 18:46:40Z
        let parada = |quando_ms: u64, recomeca: Option<f64>| Erro {
            uuid: "u".into(),
            quando_ms,
            texto: String::new(),
            tipo: Tipo::Limite,
            parada: Some(keep_ia::sessoes::ParadaNoLimite {
                uuid: "u".into(),
                quando_ms,
                janela: Some("five_hour".into()),
                recomeca,
                da_conta: true,
                dito: None,
            }),
        };
        // A conta de agora é a dona do recomeço 1_793_833_200 (5 h).
        let dela = |janela: &str, r: f64| janela == "five_hour" && r == 1_793_833_200.0;
        let porta = |vale_em: Option<u64>, e: Erro| porta_do_limite(vale_em, &e, dela, AGORA);
        // Logo depois da troca a quente, a conta nova ainda não vale no Claude.
        assert_eq!(porta(Some(AGORA + 12_000), parada(AGORA - 60_000, None)).as_deref(), Some("a conta nova da aba vale no Claude em 12 s"));
        assert_eq!(porta(Some(AGORA + 1), parada(AGORA - 60_000, None)).as_deref(), Some("a conta nova da aba vale no Claude em 1 s"));
        // A conta nova já vale, e a parada foi da de antes: quem decide é a medição da nova.
        assert_eq!(porta(Some(AGORA - 1_000), parada(AGORA - 60_000, Some(1_793_833_200.0))), None);
        // A parada foi da própria conta da aba (depois de ela valer, ou sem armazém de aba): o recomeço dito.
        let espera = porta(Some(AGORA - 120_000), parada(AGORA - 60_000, Some(1_793_833_200.0))).unwrap();
        assert!(espera.starts_with("a janela recusada recomeça "), "{espera}");
        assert!(porta(None, parada(AGORA - 60_000, Some(1_793_833_200.0))).is_some());
        // Sem armazém de aba, o login global mudou de conta: o recomeço dito não é o da conta de agora, e quem decide
        // é a medição dela (não a espera, de dias, pela janela da conta de antes).
        assert_eq!(porta(None, parada(AGORA - 60_000, Some(1_794_400_000.0))), None);
        // O recomeço já passou, ou o serviço não disse: a medição.
        assert_eq!(porta(Some(AGORA - 120_000), parada(AGORA - 60_000, Some(1_793_817_000.0))), None);
        assert_eq!(porta(None, parada(AGORA - 60_000, None)), None);
    }

    #[test]
    fn transcrito_grande_lido_de_tras_em_blocos() {
        let mut linhas: Vec<Value> = (0..3000).map(|i| fala("user", &format!("pedido {i} {}", "x".repeat(100)), "2026-10-13T00:00:00Z")).collect();
        linhas.push(erro("authentication_failed", "Not logged in · Please run /login", "2026-10-13T01:00:00Z"));
        let f = transcrito_com(&linhas);
        assert!(std::fs::metadata(f.path()).unwrap().len() > 3 * (64 << 10), "mais de três blocos da leitura de trás");
        assert_eq!(avaliar(f.path(), 0).unwrap().tipo, Tipo::Login);
    }

    #[test]
    fn progresso_e_chegada() {
        let f = transcrito_com(&[
            erro("authentication_failed", "Not logged in", "2026-10-13T01:00:00Z"),
            fala("user", MSG_LOGIN, "2026-10-13T01:01:00Z"),
            erro("authentication_failed", "Not logged in", "2026-10-13T01:01:05Z"),
        ]);
        let desde = carimbo_ms(&json!({ "timestamp": "2026-10-13T01:00:30Z" }));
        assert!(chegou(f.path(), desde, MSG_LOGIN));
        assert!(!houve_progresso(f.path(), desde), "a nossa mensagem e um erro de novo não são andar");
        let andou = transcrito_com(&[
            fala("user", MSG_LOGIN, "2026-10-13T01:01:00Z"),
            json!({ "type": "user", "timestamp": "2026-10-13T01:01:10Z", "message": { "content": [{ "type": "tool_result", "content": "ok" }] } }),
            erro("server_error", "API Error: Connection lost", "2026-10-13T01:02:00Z"),
        ]);
        assert!(houve_progresso(andou.path(), desde));
    }

    const TELA_PARADA: &str = "● Rodei os testes.\r\n  ⎿  Not logged in · Please run /login\r\n\r\n───────────────\r\n❯ \x1b[2mTry \"fix lint\"\x1b[22m\r\n───────────────\r\n  ⏵⏵ bypass permissions on · ← for agents";

    #[test]
    fn a_tela_parada_e_segura_e_a_sugestao_cinza_nao_e_texto() {
        let t = ler_tela(TELA_PARADA);
        assert_eq!(t.digitado, "", "a sugestão esmaecida não conta");
        let e = Erro { uuid: "u".into(), quando_ms: 0, texto: "Not logged in · Please run /login".into(), tipo: Tipo::Login, parada: None };
        assert!(tela_segura(&t, &e).0);
        let ocupada = ler_tela(&TELA_PARADA.replace("for agents", "for agents · esc to interrupt"));
        assert!(!tela_segura(&ocupada, &e).0);
        let digitando = ler_tela(&TELA_PARADA.replace("\x1b[2mTry \"fix lint\"\x1b[22m", "meu rascunho"));
        assert!(!tela_segura(&digitando, &e).0);
        let com_a_nossa = ler_tela(&TELA_PARADA.replace("\x1b[2mTry \"fix lint\"\x1b[22m", MSG_LOGIN));
        assert_eq!(tela_segura(&com_a_nossa, &e), (true, "a mensagem já está na caixa, falta o Enter".into(), true));
        // Com o aviso do trabalho em segundo plano parado no fim (`mensagem`), também.
        let com_o_aviso = ler_tela(&TELA_PARADA.replace("\x1b[2mTry \"fix lint\"\x1b[22m", &format!("{MSG_LOGIN} O shell parou.")));
        assert!(tela_segura(&com_o_aviso, &e).2);
        let sem_erro = ler_tela(&TELA_PARADA.replace("Not logged in · Please run /login", "tudo certo"));
        assert!(!tela_segura(&sem_erro, &e).0);
    }

    /// Uma tela de 35 colunas, como a da aba aberta no celular: o nome da conversa toma a régua de cima da caixa.
    fn estreita(acima: &str, caixa: &str, rodape: &str) -> Tela {
        ler_tela(&format!("{acima}\n Um nome de conversa comprido d… ─\n❯ {caixa}\n{}\n{rodape}", "─".repeat(35)))
    }

    #[test]
    fn a_caixa_da_aba_estreita_com_rodape_esta_a_vista_e_vazia() {
        let t = estreita("● Pronto.\n", "\x1b[2mTry \"fix lint\"\x1b[22m", "  ⏵⏵ bypass permissions on · 1 ");
        assert!(t.caixa.is_some() && t.digitado.is_empty(), "{t:?}");
        assert_eq!(t.linhas[t.rodape], "  ⏵⏵ bypass permissions on · 1 ");
        // Com a sessão `busy`, esta tela não prova que o turno parou: a linha do spinner pode não caber nela.
        assert!(!turno_parado_na_tela(&t));
    }

    #[test]
    fn a_caixa_da_aba_estreita_sem_rodape_esta_a_vista_e_vazia() {
        let t = estreita("● Pronto.\n", "", "");
        assert!(t.caixa.is_some() && t.digitado.is_empty(), "{t:?}");
        // O prompt de um shell, sem a régua que fecha a caixa, não é caixa.
        assert!(ler_tela(" ~/projeto ─\n❯ ").caixa.is_none());
    }

    #[test]
    fn o_texto_na_caixa_da_aba_estreita_aparece_mesmo_com_uma_tela_colada_nele() {
        assert_eq!(estreita("● Pronto.\n", "meu\n  rascunho", "").digitado, "meu rascunho");
        // Uma tela destas colada na caixa fica recuada: o ❯ dela, vazio, não é o da caixa.
        let colada = estreita("● Pronto.\n", &format!("veja:\n   Outro nome de conversa… ─\n  ❯ \n  {}", "─".repeat(33)), "");
        assert!(colada.digitado.starts_with("veja:"), "{colada:?}");
    }

    #[test]
    fn o_rascunho_mais_alto_que_a_caixa_se_le_pelo_fim() {
        // O Claude Code 2.1.348 numa aba de 31x11: três linhas tiram a régua de baixo, e com cinco o ❯ também sai.
        let topo = "▎ en/permission-modes\n           ◐ medium · /effort\n";
        let tres = ler_tela(&format!("{topo}──────────────── conversa-e2e ─\n❯ um dois\n  três\n  quatro "));
        assert!(tres.caixa.is_some() && !tres.cheia && tres.digitado == "um dois três quatro", "{tres:?}");
        let cinco = ler_tela(&format!("{topo}─── ↑ 2 more ─── conversa-e2e ─\n  três\n  quatro\n  cinco "));
        assert!(cinco.caixa.is_some() && cinco.cheia && cinco.digitado == "três quatro cinco", "{cinco:?}");
        assert!(!turno_parado_na_tela(&cinco), "a tela baixa não diz se o turno parou");
        // Uma pergunta cortada não é a caixa: o Enter a responderia.
        assert!(ler_tela(&format!("{topo}────────────────\n❯ 1. Yes\n  2. No")).caixa.is_none());
        let lista = ler_tela(&format!("{topo}──────────────── conversa-e2e ─\n❯ 1. com\n  2. a segunda"));
        assert_eq!(lista.digitado, "1. com 2. a segunda", "o que a pessoa respondeu em lista é da caixa");
    }

    #[test]
    fn a_pergunta_na_aba_estreita_nao_e_caixa_vazia() {
        let regua = "─".repeat(35);
        let pergunta = format!(
            "{regua}\n ☐ Cor\n\nQual cor, da paleta ─\n\n❯ 1. Azul\n  2. Verde\n{regua}\n  3. Chat about this\n\nEnter to select · Esc to cancel"
        );
        for tela in [pergunta.clone(), pergunta.replace("─\n\n❯", "─\n❯")] {
            let t = ler_tela(&tela);
            assert!(t.caixa.is_none() || !t.digitado.is_empty(), "{t:?}");
            // E o `digitar` lê a pergunta como diálogo, que não é a caixa da conversa.
            let dialogo = keep_ia::tela::situacao(&keep_ia::tela::Programa::Claude, &t.linhas, &t.linhas).0;
            assert_eq!(dialogo, keep_ia::tela::Estado::Dialogo);
        }
    }

    #[test]
    fn o_ocioso_do_windows_sai_dos_dois_relogios_mesmo_na_virada() {
        assert_eq!(ocioso_de_ticks(10_000, 7_500), 2.5);
        assert_eq!(ocioso_de_ticks(5_000, 5_000), 0.0);
        // O relógio de 32 bits deu a volta entre a última entrada e agora.
        assert_eq!(ocioso_de_ticks(1_000, u32::MAX - 999), 2.0);
        assert_eq!(ocioso_de_ticks(0, u32::MAX), 0.001);
    }

    #[test]
    fn vistas_desviadas() {
        let transcrito = ler_tela("❯ faça X\r\n● fiz\r\n  Showing detailed transcript · ctrl+o to toggle");
        assert_eq!(vista_desviada(&transcrito).map(|v| v.1), Some(&b"\x0f"[..]));
        let rolada = ler_tela("● a\r\n  3 new messages (ctrl+End)\r\n───\r\n❯ \r\n───");
        assert_eq!(vista_desviada(&rolada).map(|v| v.1), Some(&b"\x1b[1;5F"[..]));
        let limite = ler_tela(" What do you want to do?\r\n ❯ 1. Stop and wait for limit to reset\r\n   2. Wait here\r\n Esc to cancel");
        assert_eq!(vista_desviada(&limite).map(|v| v.1), Some(&b"\x1b"[..]));
        // O de dezembro de 2026: três opções e o rodapé em minúsculas.
        let hoje = ler_tela(
            " You've hit your weekly limit · resets Dec 14 at 7am\r\n What do you want to do?\r\n ❯ 1. Stop and wait for limit to reset\r\n   \
             2. Wait here, then continue automatically when the limit resets\r\n   3. Switch to usage credits\r\n\r\n enter to confirm · esc to cancel",
        );
        assert_eq!(vista_desviada(&hoje).map(|v| v.1), Some(&b"\x1b"[..]));
        assert!(vista_desviada(&ler_tela(TELA_PARADA)).is_none());
    }

    #[test]
    fn com_a_sessao_busy_a_tela_diz_se_o_turno_parou() {
        let linha = "─".repeat(40);
        let tela = |acima: &str, rodape: &str| ler_tela(&format!("{acima}\n{linha}\n❯ \n{linha}\n{rodape}"));
        // um workflow em segundo plano: o turno parou no erro, a sessão segue busy
        let fundo = tela(
            "● Rodei os testes.\n  ⎿  API Error: Connection error.",
            "  ⏵⏵ bypass permissions on (shift+tab to cycle)\n  ◯ fluxo  ██████░░░░  5/7 · 4h09m",
        );
        assert!(turno_parado_na_tela(&fundo));
        // o turno roda: a linha do spinner acima da caixa, com ou sem "esc to interrupt"
        let roda = tela("● Rodando.\n✶ Imagining… (36m 2s · ↓ 82.5k tokens)\n  ⎿  Tip: Use /btw", "  ⏵⏵ bypass permissions on");
        assert!(!turno_parado_na_tela(&roda));
        assert!(!turno_parado_na_tela(&tela("● Rodando.\n✻ Pensando… (esc to interrupt)", "  ? for shortcuts")));
        assert!(!turno_parado_na_tela(&tela("• Working (0s • esc to interrupt)", "  ? for shortcuts")));
        assert!(!turno_parado_na_tela(&tela("● Rodando.", "  ⏵⏵ bypass permissions on · esc to interrupt")));
        // um "…" de texto cortado não é spinner; sem caixa à vista, nada se decide
        assert!(turno_parado_na_tela(&tela("     git status re…", "  ⏵⏵ bypass permissions on")));
        assert!(!turno_parado_na_tela(&ler_tela("Showing detailed transcript")));
    }

    #[test]
    fn com_o_gancho_do_pedido_a_caixa_vazia_nao_esta_livre() {
        // 2.1.339 com o Jev (08/12/2026): a caixa vazia enquanto o gancho examina o pedido; bloqueado, ele volta a ela
        let linha = "─".repeat(40);
        let tela = |acima: &str, caixa: &str| {
            ler_tela(&format!("{acima}\n{linha}\n❯ {caixa}\n{linha}\n  ⏵⏵ bypass permissions on · esc to interrupt"))
        };
        let gancho = "✽ Metamorphosing… (running UserPromptSubmit hooks… 0/3 · 0s)";
        let examina = tela(&format!("❯ faça uma análise rigorosa\n{gancho}\n                    ○ low · /effort"), "");
        assert!(gancho_do_pedido(&examina));
        // a linha do gancho que ficou acima do pedido ecoado ou de uma caixa anterior já não é a do turno
        let devolvido = tela(
            &format!("{gancho}\n❯ faça uma análise rigorosa\n∷ UserPromptSubmit operation blocked by hook:\n  Original prompt: faça"),
            "faça uma análise rigorosa",
        );
        assert!(!gancho_do_pedido(&devolvido));
        assert!(!gancho_do_pedido(&tela("● Pronto.\n✻ Pensando… (12s · esc to interrupt)", "")));
    }
}
