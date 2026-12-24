//! `keep geral`: a aba geral de cada workspace (pedido de 24/11/2026).
//!
//! A aba do topo da lista, com o nome do workspace, é a que a pessoa usa para conduzir as demais abas dele, sem
//! deixar de poder falar direto com qualquer uma (`keep_ia::geral`). A rodada (a cada 15 s, com o `keep continuar`
//! que os dois apps já rodam):
//!
//! - acha a aba geral de cada workspace: a guardada (pelo número no mesmo keepd, pela conversa depois de um
//!   reinício) ou, sem ela, a que a pessoa já usava assim (a aba chamada "Geral" ou com o nome do workspace, com conversa); sem nenhuma, abre uma (`keep nova`) assim que o workspace tem uma conversa viva há 5 min — o que só
//!   dorme não pede coordenação, e um Claude parado em cada workspace pesaria na memória;
//! - grava qual é em `geral.json` (o formato das adormecidas: o app a põe no topo, com destaque);
//! - anota o que a pessoa pediu em cada outra aba e o que ela respondeu ao terminar (`geral-eventos.jsonl`), que a
//!   aba geral recebe pelo gancho na mensagem seguinte;
//! - a aba aberta depois da aba geral que terminou e ficou parada (10 min sem a pessoa voltar a ela) é levada à
//!   aba geral, digitada na caixa dela quando ela está parada e a pessoa há 20 s sem teclado nem
//!   mouse, para que ela confira e feche a que
//!   ficou sem pendências (`keep geral fechar`);
//! - a aba aberta depois da aba geral que terminou e ficou parada 3 min fecha sozinha quando o Jev, lendo o pedido e
//!   o relatório final, tem certeza de que nada ficou pendente (pedido de 10/12/2026: a pessoa não precisa mais mandar
//!   a aba geral fechar): pelo fechamento que o ⇧⌘T desfaz no primeiro minuto, com a novidade na aba geral e a linha
//!   no `geral.log`. Nunca a aba geral, a que trabalha, espera a pessoa, tem menu, texto na caixa, trabalho em segundo
//!   plano ou rascunho de feedback, a que a pessoa olha ou olhou há pouco, a que ela trouxe de volta, nem as dos
//!   workspaces de fora (`keep_ia::automacao::FecharAbas`); o shell comum sem nada rodando há 3 min também fecha;
//!   desligado o botão "Fechar abas" do rodapé, nenhuma.
//!
//! ```text
//! keep geral                                         → {"abas":[{workspace, aba}]}  (as gerais deste keepd)
//! keep geral rodada [--seco]                         → o que a rodada fez (ou faria)
//! keep geral abas --workspace W                      → as abas de W: número, nome, programa, situação
//! keep geral mandar --workspace W --aba N --texto T  → digita T na aba parada, e Enter (o rascunho da caixa volta depois)
//! keep geral fechar --workspace W --aba N            → fecha a aba (nunca a geral, nem a que trabalha)
//! keep geral iniciar --workspace W --aba N           → a única aba do workspace novo vira a geral, já no Claude
//!                                                      (sem memória, quando houver: a fila de memória)
//! keep geral responder --workspace W --aba N (--opcao K | --texto T)  → responde a pergunta em que a aba espera
//! keep geral espera --workspace W --aba N            → o que a aba declarou que espera da pessoa (`keep estado
//!                                                      --nivel bloqueado`) e a última mensagem do Claude, inteira
//! keep geral responder --workspace W --aba N --espera D --texto T  → responde a espera declarada em D
//! ```

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use regex::Regex;
use serde_json::{Value, json};

use keep_ia::automacao::FecharAbas;
use keep_ia::daemon;
use keep_ia::geral::{ARQUIVO, Evento, Geral};
use keep_ia::sessoes::{falas_de_tras, texto_da_fala, transcrito_claude};
use keep_ia::worktrees::ambiente::Ambiente;

use crate::continuar::{self, Conversa};
use crate::{Keepd, adormecer, nova};

const ESTADO: &str = "geral-estado.json";
const REGISTRO: &str = "geral.log";
/// Uma aba que terminou vai à aba geral depois deste tanto parada, sem a pessoa voltar a ela.
const QUIETO_MS: u64 = 10 * 60_000;
/// A aba que terminou fecha sozinha depois deste tanto parada, sem pendência pelo Jev: o bastante para a pessoa não
/// estar no meio de uma conversa com ela, antes do aviso à aba geral.
const FECHAR_MS: u64 = 3 * 60_000;
/// A certeza mínima do Jev (a da skill `jev`): abaixo, quem decide não é ele, e a aba fica.
const LIMIAR_JEV: f64 = 0.5;
/// Num keepd novo, a restauração ainda traz as conversas de volta: a aba geral de antes tem este prazo para voltar
/// antes de outra ser aberta.
const ESPERA_RESTAURO_MS: u64 = 15 * 60_000;
/// A aba geral só é aberta num workspace com uma conversa viva há este tanto: um workspace que um roteiro abre e
/// fecha em instantes (um teste no keepd de verdade, 24/11/2026) não ganha uma.
const IDADE_MS: u64 = 5 * 60_000;
/// Entre duas tentativas de abrir a aba geral de um workspace.
const NOVA_TENTATIVA_MS: u64 = 10 * 60_000;
/// Uma conversa que sumiu sai do estado depois disto.
const ESQUECE_MS: u64 = 30 * 24 * 3600 * 1000;
/// Uma aba parada num erro vai à aba geral depois deste tanto: o `keep continuar` tem a primeira chance.
const ERRO_MS: u64 = 2 * 60_000;
/// O tanto da pergunta que vai às novidades.
const PERGUNTA_MAX: usize = 1500;
/// Segundos sem teclado nem mouse antes de digitar o aviso na aba geral.
const OCIOSA_S: f64 = 20.0;
const PEDIDO_MAX: usize = 300;
/// Os relatórios anteriores que vão ao Jev com o final.
const ANTERIORES: usize = 3;

/// Um prazo em ms, trocado nos testes por `var` (em segundos).
fn prazo(var: &str, padrao: u64) -> u64 {
    std::env::var(var).ok().and_then(|s| s.parse::<u64>().ok()).map_or(padrao, |s| s * 1000)
}
const FIM_MAX: usize = 400;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Arquivo {
    keepd: Keepd,
    #[serde(default)]
    abas: Vec<Geral>,
}

/// O workspace que a pessoa deixou de fora do fechamento sozinho, pelo nome no Keep ou no app, sem diferença de
/// maiúsculas.
fn de_fora(f: &FecharAbas, ws: &str, chamado: &str) -> bool {
    f.workspaces_fora.iter().any(|w| igual(w, ws) || igual(w, chamado))
}

/// A aba que atende o dia todo, pelo nome (`abas_fora`): não fecha nem hiberna sozinha, nem avisa a aba geral a cada
/// resposta.
pub(crate) fn atende(f: &FecharAbas, nome: &str) -> bool {
    f.abas_fora.iter().any(|a| igual(a, nome))
}

fn igual(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// As perguntas ao Jev sobre o relatório final. As opções saem em ordem alfabética, com a que fecha longe da primeira,
/// que ele pode favorecer.
fn perguntas_ao_jev() -> Value {
    json!({
        "pendencia": {
            "type": "noul",
            "instructions": "O texto traz o último pedido de uma pessoa a um assistente de programação e o relatório final                 dele. Depois desse relatório, algo ainda está pendente? Quando o pedido é só uma pergunta, o relatório \
                final traz só a resposta a ela: o que `relatorios_anteriores` (do mais novo ao mais antigo) deixaram \
                pendente e nada depois resolveu continua pendente.",
            "criteria": {
                "true": "O relatório faz uma pergunta ou pede decisão, autorização ou informação à pessoa; ou diz que espera                     alguém ou algo de fora (merge, deploy, CI, revisão, resposta, prazo); ou promete voltar, continuar,                     conferir ou acompanhar depois; ou termina com falha, erro ou parte do pedido sem fazer",
                "false": "A tarefa foi feita e entregue e nada espera ninguém; sugestões opcionais de próximo passo não                     contam como pendência",
            },
        },
        "situacao": {
            "type": "choice",
            "instructions": "Como a tarefa ficou, pelo relatório final do assistente?",
            "criteria": {
                "falha": "Terminou com erro, falha ou parte do pedido sem fazer",
                "other": "Nenhuma das outras",
                "pergunta": "Espera resposta, decisão, autorização ou informação da pessoa",
                "propria": "O assistente disse que ainda vai fazer, voltar, conferir ou acompanhar algo",
                "resolvida": "A tarefa foi feita e entregue, e nada espera ninguém",
                "terceiros": "Espera merge, deploy, CI, revisão, resposta ou prazo de outra pessoa ou sistema",
            },
        },
    })
}

/// O que o Jev respondeu: `Ok(motivo)` só com a certeza dele, nas duas perguntas, de que nada ficou pendente; senão
/// `Err(motivo)`, e a aba fica.
fn veredito(r: &Value) -> Result<String, String> {
    let p = r.pointer("/pendencia/noul").and_then(Value::as_f64).ok_or("o Jev não disse se há pendência")?;
    let situacao = r.pointer("/situacao/choice").and_then(Value::as_str).unwrap_or("");
    let certeza_da_situacao = r.pointer("/situacao/confidence").and_then(Value::as_f64).unwrap_or(0.0);
    let certeza = (2.0 * p - 1.0).abs();
    let virgula = |c: f64| format!("{c:.2}").replace('.', ",");
    if p < 0.5 && certeza >= LIMIAR_JEV && situacao == "resolvida" && certeza_da_situacao >= LIMIAR_JEV {
        return Ok(format!("nada pendente, certeza {}", virgula(certeza)));
    }
    let qual = match situacao {
        "pergunta" => "espera a pessoa",
        "terceiros" => "espera merge, deploy, CI, revisão ou resposta de fora",
        "propria" => "a aba disse que ainda volta a algo",
        "falha" => "terminou com falha ou parte por fazer",
        "resolvida" => "resolvida",
        _ => "outra situação",
    };
    if p >= 0.5 && certeza >= LIMIAR_JEV {
        Err(format!("o Jev vê pendência: {qual} (certeza {})", virgula(certeza)))
    } else {
        Err(format!("o Jev sem certeza de que nada ficou pendente ({qual}; pendência {})", virgula(p)))
    }
}

/// O pedido e o relatório final ao Jev: o começo do pedido e o fim do relatório, onde fica o que espera alguém. Os
/// relatórios anteriores vão junto: a resposta a uma simples pergunta não repete as pendências (pedido de 15/12/2026).
fn pergunta_ao_jev(pedido: &str, fim: &str, anteriores: &[String]) -> Result<String, String> {
    let anteriores: Vec<String> = anteriores.iter().map(|a| final_de(a, 1500)).collect();
    let estado =
        json!({ "pedido": comeco(pedido, 2000), "relatorio_final": final_de(fim, 6000), "relatorios_anteriores": anteriores });
    veredito(&keep_ia::jev::decidir(&estado, &perguntas_ao_jev())?)
}

/// O que segura aberta a aba de `c` que terminou, antes de perguntar ao Jev; `None`, nada.
/// Um workspace nunca some por uma limpeza sozinha (pedido de 11/12/2026: a rodada fechou o único shell restaurado do
/// Pai, e o workspace foi junto): a última aba dele, contadas as que esta rodada já fechou, só fecha a pedido da pessoa.
fn ultima_do_workspace(v: &Visao, ws: &str, fechadas: &[(String, u32, String)]) -> Option<String> {
    let abertas = v
        .lista
        .abas
        .iter()
        .filter(|a| a.ws == ws && !a.info.finished && a.info.split_of == 0)
        .filter(|a| !fechadas.iter().any(|(w, t, _)| w == ws && *t == a.info.id))
        .count();
    (abertas <= 1).then(|| "a última aba do workspace: ele só fecha a pedido da pessoa".into())
}

fn segura(v: &Visao, c: &Conversa, x: &Vista, fechar: &FecharAbas, agora: u64) -> Option<String> {
    let espera = prazo("KEEP_GERAL_FECHAR_S", FECHAR_MS);
    if x.fechada_ms != 0 {
        return Some("a pessoa a trouxe de volta".into());
    }
    if de_fora(fechar, &c.ws, &v.nome_ws(&c.ws)) {
        return Some("workspace de fora do fechamento sozinho".into());
    }
    if atende(fechar, &v.nome(&c.ws, c.tab)) {
        return Some("aba de fora do fechamento sozinho".into());
    }
    let Some(a) = v.lista.aba(&c.ws, c.tab) else { return Some("a aba sumiu da lista".into()) };
    if a.info.split_of != 0 || v.lista.abas.iter().any(|p| p.ws == c.ws && p.info.split_of == c.tab && !p.info.finished) {
        return Some("a aba tem painéis".into());
    }
    if a.info.clients > 0 || agora.saturating_sub(x.olhada_ms) < espera {
        return Some("a pessoa está nela ou olhou há pouco".into());
    }
    if agora.saturating_sub(c.inicio_ms) < espera {
        return Some("aberta há pouco".into());
    }
    if let Err(porque) = livre(c) {
        return Some(porque);
    }
    let mut fundo = continuar::tela_da_aba(&c.ws, c.tab).map(|t| keep_ia::tela::segundo_plano_no_rodape(&t.linhas)).unwrap_or_default();
    fundo.extend(keep_ia::sessoes::trabalho_de_fundo(c.pid));
    if !fundo.is_empty() {
        return Some(format!("trabalho em segundo plano ({})", fundo.join(", ")));
    }
    if keep_ia::sessoes::rascunhos_de_feedback(&c.sid, Some(c.pid)) > 0 {
        return Some("rascunho de feedback na fila".into());
    }
    None
}

/// O que a rodada já viu de cada conversa.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Vista {
    ws: String,
    /// O uuid do último pedido e da última resposta anotados.
    #[serde(default)]
    pedido: String,
    #[serde(default)]
    fim: String,
    /// Aberta depois da aba geral do workspace: ao terminar, vai a ela para conferir.
    #[serde(default)]
    nova: bool,
    /// A pergunta à pessoa que já foi levada à aba geral (o texto da tela, `sem_contagem`), e o erro (uuid da fala).
    #[serde(default)]
    pergunta: String,
    #[serde(default)]
    erro: String,
    #[serde(default)]
    visto_ms: u64,
    /// A resposta (uuid) que já foi ao Jev para fechar sozinha, e quando a rodada a fechou: a aba que a pessoa trouxe
    /// de volta não fecha sozinha de novo.
    #[serde(default)]
    julgado: String,
    #[serde(default)]
    fechada_ms: u64,
    /// A última rodada que viu a aba à mostra (um cliente ligado a ela: uma janela do app, o celular).
    #[serde(default)]
    olhada_ms: u64,
}

impl Vista {
    /// Guarda a pergunta da tela e diz se a aba geral ainda não a recebeu.
    fn pergunta_nova(&mut self, tela: &str) -> bool {
        let pergunta = sem_contagem(tela);
        if pergunta.is_empty() || pergunta == self.pergunta {
            return false;
        }
        self.pergunta = pergunta;
        true
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Estado {
    #[serde(default)]
    conversas: BTreeMap<String, Vista>,
    /// Por workspace, o que levar à aba geral: (aba, motivo), motivo `terminou`, `pergunta` ou `erro`.
    #[serde(default)]
    avisar: BTreeMap<String, Vec<(u32, String)>>,
    /// Por workspace, quando a aba geral foi aberta por último (para não abrir uma atrás da outra).
    #[serde(default)]
    tentativas: BTreeMap<String, u64>,
}

/// Uma aba solta de um workspace, como a rodada a vê.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AbaVista {
    pub aba: u32,
    pub nome: String,
    /// A conversa dela, viva ou adormecida.
    pub conversa: Option<String>,
    /// Há um Claude (ou Codex) rodando nela agora.
    pub viva: bool,
}

/// A hora em que o keepd subiu, nunca antes de o computador ligar: ligado com o relógio atrasado, o Mac deu ao keepd uma
/// hora de dois dias antes, a rodada não viu o reinício, largou as gerais e abriu outra em cada workspace (24/12/2026).
fn subiu_ms(inicio_ms: u64, ligado_ms: u64) -> u64 {
    inicio_ms.max(ligado_ms)
}

/// Quando o computador ligou, no relógio de agora (o sistema acerta esta hora quando acerta o relógio); 0 sem saber.
#[cfg(target_os = "macos")]
fn ligado_ms() -> u64 {
    // SAFETY: `timeval` só tem inteiros, e o tamanho dito é o dele.
    let mut t: libc::timeval = unsafe { std::mem::zeroed() };
    let mut n = std::mem::size_of::<libc::timeval>();
    let ok = unsafe {
        libc::sysctlbyname(c"kern.boottime".as_ptr(), (&raw mut t).cast(), &mut n, std::ptr::null_mut(), 0)
    };
    if ok == 0 { t.tv_sec as u64 * 1000 } else { 0 }
}

#[cfg(windows)]
fn ligado_ms() -> u64 {
    // SAFETY: não recebe nada.
    crate::agora_ms().saturating_sub(unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() })
}

#[cfg(not(any(target_os = "macos", windows)))]
fn ligado_ms() -> u64 {
    0
}

/// A aba geral do workspace `ws` entre as `abas` dele: a de `anterior` (pelo número no mesmo keepd, senão pela
/// conversa) ou, sem nenhuma guardada, a que a pessoa já usava como geral. `chamado`: o nome do workspace no app.
pub fn achar(ws: &str, chamado: &str, anterior: Option<&Geral>, mesmo_keepd: bool, abas: &[AbaVista], agora: u64) -> Option<Geral> {
    let com = |a: &AbaVista, desde: u64, conversa: &str| Geral {
        workspace: ws.into(),
        aba: a.aba,
        conversa: a.conversa.clone().unwrap_or_else(|| conversa.to_string()),
        desde_ms: desde,
        nome: String::new(),
    };
    if let Some(g) = anterior {
        if let Some(a) = abas.iter().find(|a| mesmo_keepd && a.aba == g.aba) {
            return Some(com(a, g.desde_ms, &g.conversa));
        }
        if let Some(a) = abas.iter().find(|a| !g.conversa.is_empty() && a.conversa.as_deref() == Some(g.conversa.as_str())) {
            return Some(com(a, g.desde_ms, &g.conversa));
        }
        return None;
    }
    // A que se chama "Geral" ou, sem ela, a que tem o nome do workspace, que é o que a geral leva: abrir outra repetia o
    // título dela na lista (24/12/2026).
    let de_nome = |nome: &str| abas.iter().find(|a| a.conversa.is_some() && igual(&a.nome, nome));
    de_nome("geral").or_else(|| de_nome(chamado)).map(|a| com(a, agora, ""))
}

/// Uma fala do transcrito: (uuid, quando em ms, texto).
type Fala = (String, u64, String);

/// O último pedido da pessoa e a última resposta do modelo depois dele.
fn ultimas(caminho: &Path) -> (Option<Fala>, Option<Fala>) {
    let (mut pedido, mut fim) = (None, None);
    let mut vistas = 0;
    falas_de_tras(caminho, |d| {
        vistas += 1;
        let tipo = d.get("type").and_then(Value::as_str).unwrap_or("");
        if tipo == "continued-in" {
            return false;
        }
        let texto = texto_da_fala(d);
        let texto = texto.trim();
        let quando = keep_ia::sessoes::carimbo_ms(d);
        // A marca de cada fala: o uuid que o Claude Code grava, senão a hora dela.
        let uuid = d.get("uuid").and_then(Value::as_str).filter(|u| !u.is_empty()).map_or_else(|| quando.to_string(), String::from);
        if tipo == "assistant" && fim.is_none() && !texto.is_empty() {
            fim = Some((uuid, quando, texto.to_string()));
        } else if tipo == "user" && !texto.is_empty() && !texto.starts_with('<') {
            pedido = Some((uuid, quando, texto.to_string()));
            return false;
        }
        vistas < 3000
    });
    (pedido, fim)
}

/// A mensagem do modelo que o "Responder" do celular mostra: a última do pedido que traz perguntas com opções
/// (`keep_ia::geral` ensina a escrevê-las), senão a última. Um aviso de tarefa em segundo plano depois das perguntas
/// faz o modelo escrever outra mensagem, sem elas, e os botões sumiam (21/12/2026). O retorno de um gancho conta como
/// pedido: a pergunta que o Jev respondeu antes dele não volta.
fn mensagem_da_espera(caminho: &Path) -> Option<String> {
    let pergunta = Regex::new(r"(?m)^\s*[-*•]\s.*\(recomendad[ao]\)").expect("regex válida");
    let (mut ultima, mut com_pergunta) = (None, None);
    let mut vistas = 0;
    falas_de_tras(caminho, |d| {
        vistas += 1;
        let tipo = d.get("type").and_then(Value::as_str).unwrap_or("");
        let texto = texto_da_fala(d);
        let texto = texto.trim();
        if tipo == "continued-in" || (tipo == "user" && !texto.is_empty() && !texto.starts_with('<')) {
            return false;
        }
        if tipo == "assistant" && !texto.is_empty() {
            ultima.get_or_insert_with(|| texto.to_string());
            if pergunta.is_match(texto) {
                com_pergunta = Some(texto.to_string());
                return false;
            }
        }
        vistas < 3000
    });
    com_pergunta.or(ultima)
}

/// As respostas com que o modelo terminou os pedidos anteriores ao último, da mais nova à mais antiga.
fn relatorios_anteriores(caminho: &Path) -> Vec<String> {
    let (mut achados, mut vistas, mut falta) = (Vec::new(), 0, false);
    falas_de_tras(caminho, |d| {
        vistas += 1;
        let texto = texto_da_fala(d);
        let texto = texto.trim();
        match d.get("type").and_then(Value::as_str) {
            Some("user") if !texto.is_empty() && !texto.starts_with('<') => falta = true,
            Some("assistant") if falta && !texto.is_empty() => {
                achados.push(texto.to_string());
                falta = false;
            }
            _ => {}
        }
        vistas < 3000 && achados.len() < ANTERIORES
    });
    achados
}

/// A pergunta na tela de uma aba que espera a pessoa: as últimas linhas com texto, sem as bordas.
fn pergunta_da_tela(linhas: &[String]) -> String {
    let cheias: Vec<&str> =
        linhas.iter().map(|l| l.trim()).filter(|l| !l.is_empty() && !l.chars().all(|c| "─━│ ".contains(c))).collect();
    let texto = cheias[cheias.len().saturating_sub(25)..].join("\n");
    let total = texto.chars().count();
    if total <= PERGUNTA_MAX { texto } else { texto.chars().skip(total - PERGUNTA_MAX).collect() }
}

/// A pergunta sem a contagem regressiva do Claude Code ("will automatically block this request in 1:36", 2.1.332) e sem
/// as quebras de linha da largura da tela: o que muda a cada leitura do mesmo pedido. A última da tela é a do pedido.
fn sem_contagem(pergunta: &str) -> String {
    const ANTES: &str = "automatically block this request in ";
    let texto = uma_linha(pergunta);
    match texto.rsplit_once(ANTES) {
        Some((antes, depois)) => {
            format!("{antes}{ANTES}{}", depois.trim_start_matches(|c: char| c.is_ascii_digit() || c == ':'))
        }
        None => texto,
    }
}

/// A conversa parou num erro da API: a última fala é a de erro que o Claude Code grava. (marca, quando, texto).
fn erro_da_conversa(caminho: &Path) -> Option<Fala> {
    let d = keep_ia::sessoes::ultima_fala(caminho)?;
    let de_erro = d.get("isApiErrorMessage").and_then(Value::as_bool) == Some(true)
        || d.get("error").and_then(Value::as_str).is_some_and(|e| !e.is_empty());
    if d.get("type").and_then(Value::as_str) != Some("assistant") || !de_erro {
        return None;
    }
    let quando = keep_ia::sessoes::carimbo_ms(&d);
    let uuid = d.get("uuid").and_then(Value::as_str).filter(|u| !u.is_empty()).map_or_else(|| quando.to_string(), String::from);
    Some((uuid, quando, texto_da_fala(&d)))
}

fn uma_linha(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn comeco(t: &str, n: usize) -> String {
    let t = uma_linha(t);
    if t.chars().count() <= n { t } else { t.chars().take(n).collect::<String>() + "…" }
}

fn final_de(t: &str, n: usize) -> String {
    let t = uma_linha(t);
    let total = t.chars().count();
    if total <= n { t } else { "…".to_string() + &t.chars().skip(total - n).collect::<String>() }
}

fn registrar(texto: &str) {
    use std::io::Write;
    let _ = std::fs::create_dir_all(crate::pasta());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(crate::pasta().join(REGISTRO)) {
        let _ = writeln!(f, "{}  {texto}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"));
    }
}

/// O título que o programa deu à aba, sem a marca de estado da frente.
fn titulo(a: &daemon::Aba) -> String {
    a.info.title.trim_start_matches(|c: char| !c.is_alphanumeric()).trim().to_string()
}

/// O nome que a pessoa deu à aba no app; sem ele, o título do programa.
pub(crate) fn nome_da_aba(
    nomes: &std::collections::HashMap<(String, u32), String>,
    lista: &daemon::Retrato,
    ws: &str,
    aba: u32,
) -> String {
    nomes.get(&(ws.to_string(), aba)).cloned().or_else(|| lista.aba(ws, aba).map(titulo)).unwrap_or_default()
}

/// Tudo o que a rodada e os comandos olham, num instante.
struct Visao {
    lista: daemon::Retrato,
    amb: Ambiente,
    keepd: Keepd,
    nasceu: Option<f64>,
    nomes: std::collections::HashMap<(String, u32), String>,
    /// O nome que a pessoa deu a cada workspace no app (`names.json`, `workspaces`).
    nomes_ws: std::collections::HashMap<String, String>,
    /// (ws, aba) → (conversa, agente, pid) das abas com IA viva.
    vivas: BTreeMap<(String, u32), (Option<String>, String, u32)>,
    dormindo: Vec<adormecer::Adormecida>,
}

impl Visao {
    fn agora() -> Result<Visao, String> {
        let lista = daemon::listar()?;
        let amb = Ambiente::do_sistema();
        let keepd = crate::retrato::keepd_da_lista(&lista, &amb);
        let nasceu = keep_ia::worktrees::abas::nascimento_do_socket(&amb);
        let nomes = keep_ia::worktrees::abas::nomes_do_app(&amb, nasceu);
        let contas = keep_ia::contas::listar(false);
        let vivas = keep_ia::abas::das_abas(&lista, &contas)
            .into_iter()
            .map(|i| ((i.workspace, i.aba), (i.conversa, i.agente, i.pid)))
            .collect();
        let dormindo = adormecer::do_keepd(&keepd);
        let nomes_ws = amb
            .app
            .as_ref()
            .and_then(|app| crate::ler::<Value>(&app.join("names.json")))
            .and_then(|v| v.get("workspaces").and_then(Value::as_object).cloned())
            .map(|m| m.into_iter().filter_map(|(k, v)| Some((k, v.as_str()?.trim().to_string()))).filter(|(_, v)| !v.is_empty()).collect())
            .unwrap_or_default();
        Ok(Visao { lista, amb, keepd, nasceu, nomes, nomes_ws, vivas, dormindo })
    }

    fn workspaces(&self) -> Vec<String> {
        let mut ws: Vec<String> = Vec::new();
        for a in self.lista.abas.iter().filter(|a| !a.info.finished && a.ws != crate::retrato::RAPIDO) {
            if !ws.contains(&a.ws) {
                ws.push(a.ws.clone());
            }
        }
        ws
    }

    /// O nome com que a pessoa vê o workspace: o que ela deu no app, senão o do Keep.
    fn nome_ws(&self, ws: &str) -> String {
        self.nomes_ws.get(ws).cloned().unwrap_or_else(|| ws.to_string())
    }

    fn nome(&self, ws: &str, aba: u32) -> String {
        nome_da_aba(&self.nomes, &self.lista, ws, aba)
    }

    fn adormecida(&self, ws: &str, aba: u32) -> Option<&adormecer::Adormecida> {
        self.dormindo.iter().find(|d| d.workspace == ws && d.aba == aba)
    }

    /// As abas soltas de `ws` (os painéis contam com a aba de que são painel).
    fn abas(&self, ws: &str) -> Vec<AbaVista> {
        let soltas = self.lista.abas.iter().filter(|a| a.ws == ws && !a.info.finished && a.info.split_of == 0);
        soltas
            .map(|a| {
                let id = a.info.id;
                let paineis: Vec<u32> = std::iter::once(id)
                    .chain(self.lista.abas.iter().filter(|p| p.ws == ws && p.info.split_of == id).map(|p| p.info.id))
                    .collect();
                let viva = paineis.iter().find_map(|p| self.vivas.get(&(ws.to_string(), *p)));
                let conversa = viva
                    .and_then(|v| v.0.clone())
                    .or_else(|| paineis.iter().find_map(|p| self.adormecida(ws, *p)).map(|d| d.ia.conversa.clone()));
                AbaVista { aba: id, nome: self.nome(ws, id), conversa, viva: viva.is_some() }
            })
            .collect()
    }
}

fn arquivo() -> std::path::PathBuf {
    crate::pasta().join(ARQUIVO)
}

/// A conversa `c` está parada e de caixa vazia: nada se perde ao fechá-la.
fn livre(c: &Conversa) -> Result<(), String> {
    match parada(c)?.digitado.as_str() {
        "" => Ok(()),
        _ => Err("a caixa tem texto".into()),
    }
}

/// A conversa `c` recebe uma mensagem: a tela nela, a caixa à vista. Se a aba trabalha, o Claude a põe na fila.
fn recebe(c: &Conversa) -> Result<continuar::Tela, String> {
    let t = continuar::tela_da_aba(&c.ws, c.tab).ok_or("não li a tela da aba")?;
    if let Some((oque, _)) = continuar::vista_desviada(&t) {
        return Err(format!("a vista está {oque}"));
    }
    if t.caixa.is_none() {
        return Err("sem caixa de entrada à vista".into());
    }
    // A aba geral na espera do limite de uso: o aviso fica para quando ela voltar, sem tentar a cada rodada.
    if keep_ia::tela::rodape_do_limite(&t.linhas) {
        return Err("aguardando o limite de uso".into());
    }
    Ok(t)
}

/// Pode digitar na conversa `c`? A sessão parada, e ela recebe a mensagem. O texto que está nela o
/// `continuar::digitar` guarda e devolve.
fn parada(c: &Conversa) -> Result<continuar::Tela, String> {
    let t = recebe(c)?;
    match keep_ia::sessoes::sessao_claude(c.pid).map(|s| s.status) {
        Some(s) if s == "idle" => {}
        // `busy` com o turno parado e um workflow ou shell em segundo plano: a tela decide.
        Some(s) if s == "busy" && continuar::turno_parado_na_tela(&t) => {}
        Some(s) if s == "busy" => return Err("a aba trabalha".into()),
        Some(s) => return Err(format!("a aba não está parada ({s})")),
        None => return Err("sem a sessão do Claude da aba".into()),
    }
    if t.linhas[t.rodape.min(t.linhas.len())..].join("\n").contains("esc to interrupt") {
        return Err("a aba trabalha".into());
    }
    Ok(t)
}

fn conversa_na(ws: &str, aba: u32) -> Result<Conversa, String> {
    let lista = daemon::listar()?;
    if keep_ia::pausa::da_aba(&lista, ws, aba).is_some() {
        return Err(format!("a aba {aba} de {ws} está pausada pela pessoa: nada entra nela até ela a retomar"));
    }
    continuar::conversas(&lista).0.into_iter().find(|c| c.ws == ws && c.tab == aba).ok_or_else(|| format!("a aba {aba} de {ws} não tem conversa do Claude aberta"))
}

/// Uma rodada. `seco`: diz o que faria, sem abrir, digitar nem acordar.
pub fn rodada(seco: bool) -> Result<Value, String> {
    let Some(_trava) = crate::Trava::pegar(".geral.lock") else {
        return Ok(json!({ "motivo": "outra rodada em andamento" }));
    };
    let v = Visao::agora()?;
    let agora = crate::agora_ms();
    let antigo: Arquivo = crate::ler(&arquivo()).unwrap_or_default();
    let mesmo_keepd = antigo.keepd.mesmo(&v.keepd);
    let mut estado: Estado = crate::ler(&crate::pasta().join(ESTADO)).unwrap_or_default();
    let estado_antes = estado.clone();
    let keepd_novo = agora.saturating_sub(subiu_ms(v.keepd.inicio_ms, ligado_ms())) < ESPERA_RESTAURO_MS;
    // A geral de antes do reinício (guardada noutro keepd, ou já sem número neste) fica guardada pela conversa
    // enquanto a restauração pode trazê-la, mesmo antes de o workspace e as conversas dele voltarem: a rodada de
    // logo depois do reinício a largava, e a restauração não a reconhecia nem a rodada a achava depois.
    let de_antes = |g: &&Geral| keepd_novo && !g.conversa.is_empty() && (!mesmo_keepd || g.aba == 0);

    let (abertas, _) = continuar::conversas(&v.lista);
    let idade = prazo("KEEP_GERAL_IDADE_S", IDADE_MS);
    let mut gerais = Vec::new();
    let mut relato = Vec::new();
    let mut nomear = Vec::new();
    let workspaces = v.workspaces();
    for ws in workspaces.iter().cloned() {
        let abas = v.abas(&ws);
        let anterior = antigo.abas.iter().find(|g| g.workspace == ws);
        let chamado = v.nome_ws(&ws);
        let nome = if chamado == ws { String::new() } else { chamado.clone() };
        // A guardada que não volta mais dá lugar à que tem o nome dela, antes de abrir outra.
        let sem_ela = || anterior.filter(de_antes).is_none().then(|| achar(&ws, &chamado, None, mesmo_keepd, &abas, agora)).flatten();
        if let Some(g) = achar(&ws, &chamado, anterior, mesmo_keepd, &abas, agora).or_else(sem_ela) {
            let g = Geral { nome: nome.clone(), ..g };
            if !seco && anterior.is_none_or(|a| a.aba != g.aba || !mesmo_keepd || a.nome != g.nome) {
                nomear.push((ws.clone(), g.aba, chamado.clone()));
                registrar(&format!("{ws}: a aba {} é a geral", g.aba));
            }
            gerais.push(g);
            continue;
        }
        if let Some(g) = anterior.filter(de_antes) {
            gerais.push(Geral { aba: 0, ..g.clone() });
            relato.push(json!({ "workspace": ws, "situacao": "a aba geral de antes ainda pode voltar com a restauração" }));
            continue;
        }
        // Ninguém a coordenar enquanto nenhuma conversa do workspace está viva; e a de um workspace recém-aberto espera.
        if !abas.iter().any(|a| a.viva) {
            continue;
        }
        if !abertas.iter().any(|c| c.ws == ws && agora.saturating_sub(c.inicio_ms) >= idade) {
            relato.push(json!({ "workspace": ws, "situacao": "conversas novas demais; espero" }));
            continue;
        }
        if estado.tentativas.get(&ws).is_some_and(|t| agora.saturating_sub(*t) < prazo("KEEP_GERAL_NOVA_TENTATIVA_S", NOVA_TENTATIVA_MS)) {
            relato.push(json!({ "workspace": ws, "situacao": "aba geral aberta há pouco; espero" }));
            continue;
        }
        // Uma conversa a mais com a memória apertada (ou sem disponível para o peso dela) não: a próxima rodada tenta.
        let memoria = crate::memoria::Situacao::de(&v.lista);
        if let Some(porque) = memoria.falta(1) {
            relato.push(json!({ "workspace": ws, "situacao": format!("memória cheia ({porque}; {}): a aba geral espera", memoria.resumo()) }));
            continue;
        }
        if seco {
            relato.push(json!({ "workspace": ws, "situacao": "abriria a aba geral" }));
            continue;
        }
        estado.tentativas.insert(ws.clone(), agora);
        let pedido = nova::Pedido {
            workspace: Some(ws.clone()),
            // Fora da pasta pessoal, onde a confiança não fica (keep_ia::caminhos::fora_da_casa).
            pasta: keep_ia::caminhos::fora_da_casa(&keep_ia::caminhos::casa().to_string_lossy())
                .map_or_else(keep_ia::caminhos::casa, std::path::PathBuf::from),
            conteudo: nova::Conteudo::Argumentos(Vec::new()),
            nome: Some(chamado.clone()),
            sem_enter: false,
            para: None,
        };
        match nova::abrir(&pedido) {
            Ok((_, aba, _)) => {
                registrar(&format!("{ws}: abri a aba geral (aba {aba})"));
                relato.push(json!({ "workspace": ws, "situacao": format!("abri a aba geral (aba {aba})") }));
                gerais.push(Geral { workspace: ws.clone(), aba, conversa: String::new(), desde_ms: agora, nome });
            }
            Err(e) => {
                registrar(&format!("{ws}: não abri a aba geral: {e}"));
                relato.push(json!({ "workspace": ws, "situacao": format!("não abri a aba geral: {e}") }));
            }
        }
    }
    // E a do workspace que a restauração ainda nem recriou.
    gerais.extend(antigo.abas.iter().filter(de_antes).filter(|g| !workspaces.contains(&g.workspace)).map(|g| Geral { aba: 0, ..g.clone() }));
    let novo = Arquivo { keepd: v.keepd.clone(), abas: gerais.clone() };
    if !seco && novo != antigo {
        crate::gravar(&arquivo(), &novo).map_err(|e| format!("não gravei {ARQUIVO}: {e}"))?;
    }
    if !seco {
        crate::nomear_no_app(&v.amb, v.nasceu, &nomear, true);
    }

    // As novidades das outras abas.
    let mut eventos = Vec::new();
    let fechar = keep_ia::automacao::fechar_abas();
    let mut fechadas: Vec<(String, u32, String)> = Vec::new();
    let vivas: Vec<&str> = abertas.iter().map(|c| c.sid.as_str()).collect();
    estado.conversas.retain(|sid, x| vivas.contains(&sid.as_str()) || agora.saturating_sub(x.visto_ms) < ESQUECE_MS);
    for c in &abertas {
        let Some(g) = gerais.iter().find(|g| g.workspace == c.ws && g.aba != 0) else { continue };
        if c.tab == g.aba || c.sid == g.conversa {
            continue;
        }
        let Some(caminho) = transcrito_claude(&c.sid) else { continue };
        let (pedido, fim) = ultimas(&caminho);
        // A conversa que já existia quando a aba geral chegou entra sem novidades; a de depois, com todas.
        let ja_havia = antigo.abas.iter().any(|a| a.workspace == c.ws);
        let x = estado.conversas.entry(c.sid.clone()).or_insert_with(|| {
            let nova = ja_havia;
            Vista {
                ws: c.ws.clone(),
                pedido: if nova { String::new() } else { pedido.as_ref().map(|p| p.0.clone()).unwrap_or_default() },
                fim: if nova { String::new() } else { fim.as_ref().map(|f| f.0.clone()).unwrap_or_default() },
                nova,
                visto_ms: agora,
                ..Default::default()
            }
        });
        if x.nova && v.lista.aba(&c.ws, c.tab).is_some_and(|a| a.info.clients > 0) {
            x.olhada_ms = agora;
        }
        let nome = v.nome(&c.ws, c.tab);
        let evento = |tipo: &str, quando: u64, texto: String| Evento {
            quando_ms: if quando == 0 { agora } else { quando },
            workspace: c.ws.clone(),
            aba: c.tab,
            nome: nome.clone(),
            tipo: tipo.into(),
            texto,
        };
        if let Some((uuid, quando, texto)) = &pedido {
            if *uuid != x.pedido {
                eventos.push(evento("pedido", *quando, comeco(texto, PEDIDO_MAX)));
                x.pedido = uuid.clone();
                x.visto_ms = agora;
            }
        }
        let status = keep_ia::sessoes::sessao_claude(c.pid).map(|s| s.status).unwrap_or_default();
        let mut avisa = |motivo: &str| {
            let lista = estado.avisar.entry(c.ws.clone()).or_default();
            if !lista.iter().any(|(t, m)| *t == c.tab && m == motivo) {
                lista.push((c.tab, motivo.to_string()));
            }
        };
        // A aba espera a pessoa (uma pergunta, uma permissão): a pergunta vai à aba geral, que a repete à pessoa
        // (pedido de 24/11/2026: trabalhar com os workspaces recolhidos).
        // Menos a espera do limite de uso, que o Claude Code pode marcar `waiting` e não pergunta nada (12/12/2026).
        let vista = (status == "waiting").then(|| continuar::tela_da_aba(&c.ws, c.tab)).flatten();
        if status == "waiting" && !vista.as_ref().is_some_and(|t| keep_ia::tela::rodape_do_limite(&t.linhas)) {
            let tela = vista.map(|t| pergunta_da_tela(&t.linhas)).unwrap_or_default();
            if x.pergunta_nova(&tela) {
                eventos.push(evento("pergunta", agora, tela));
                x.visto_ms = agora;
                avisa("pergunta");
            }
        } else {
            x.pergunta.clear();
        }
        // Parada num erro da API (rede, servidor, limite, o que for) que o `keep continuar` não curou em 2 min.
        if let Some((uuid, quando, texto)) = erro_da_conversa(&caminho) {
            // `busy` também, quando a tela diz que o turno parou (um workflow ou shell segue em segundo plano).
            let parada = status == "idle"
                || (status == "busy"
                    && continuar::tela_da_aba(&c.ws, c.tab).is_some_and(|t| continuar::turno_parado_na_tela(&t)));
            if parada && uuid != x.erro && agora.saturating_sub(quando) >= prazo("KEEP_GERAL_ERRO_S", ERRO_MS) {
                eventos.push(evento("erro", quando, comeco(&texto, PEDIDO_MAX)));
                x.erro = uuid;
                x.visto_ms = agora;
                avisa("erro");
            }
            continue;
        }
        let Some((uuid, quando, texto)) = &fim else { continue };
        // A que terminou sem pendência fecha sozinha (pedido de 10/12/2026), sem esperar a aba geral: o Jev lê o pedido e
        // o relatório final, uma vez por resposta.
        let quieta = agora.saturating_sub(*quando) >= prazo("KEEP_GERAL_FECHAR_S", FECHAR_MS);
        let ligado = fechar.ligado() && keep_ia::automacao::jev_nao_desligado();
        if x.nova && ligado && status == "idle" && quieta && *uuid != x.fim && *uuid != x.julgado {
            match segura(&v, c, x, &fechar, agora).or_else(|| ultima_do_workspace(&v, &c.ws, &fechadas)) {
                Some(porque) if seco => {
                    relato.push(json!({ "workspace": c.ws, "aba": c.tab, "situacao": format!("terminou; não fecha sozinha: {porque}") }));
                }
                Some(_) => {}
                None if seco => {
                    relato.push(json!({ "workspace": c.ws, "aba": c.tab, "situacao": "terminou: iria ao Jev para fechar sozinha" }));
                }
                None => {
                    x.julgado = uuid.clone();
                    x.visto_ms = agora;
                    let pedido = pedido.as_ref().map_or("", |p| p.2.as_str());
                    let fechou = pergunta_ao_jev(pedido, texto, &relatorios_anteriores(&caminho))
                        .and_then(|motivo| daemon::fecha_depois(&c.ws, &[c.tab]).map(|()| motivo));
                    match fechou {
                        Ok(motivo) => {
                            let feito = format!("fechei a aba {} por ter terminado sem pendência (Jev: {motivo})", c.tab);
                            registrar(&format!("{}: {feito}", c.ws));
                            eventos.push(evento("fechada", agora, format!("{} (Jev: {motivo})", final_de(texto, FIM_MAX))));
                            x.fim = uuid.clone();
                            x.fechada_ms = agora;
                            relato.push(json!({ "workspace": c.ws, "aba": c.tab, "situacao": feito }));
                            fechadas.push((c.ws.clone(), c.tab, motivo));
                            continue;
                        }
                        Err(porque) => registrar(&format!("{}: não fechei sozinha a aba {}: {porque}", c.ws, c.tab)),
                    }
                }
            }
        }
        if *uuid == x.fim || agora.saturating_sub(*quando) < prazo("KEEP_GERAL_QUIETO_S", QUIETO_MS) || status != "idle" {
            continue;
        }
        eventos.push(evento("fim", *quando, final_de(texto, FIM_MAX)));
        x.fim = uuid.clone();
        x.visto_ms = agora;
        if x.nova && !atende(&fechar, &nome) {
            avisa("terminou");
        }
    }
    // O shell comum parado também fecha sozinho (correção de 10/12/2026: a pessoa mandava fechá-los): nada rodando nele
    // há 3 min, ninguém olhando, sem painéis, sem conversa hibernada nele, e nunca a aba geral.
    if fechar.ligado() {
        let espera = prazo("KEEP_GERAL_FECHAR_S", FECHAR_MS);
        for ws in workspaces.iter().filter(|ws| !de_fora(&fechar, ws, &v.nome_ws(ws))) {
            let soltas = v.lista.abas.iter().filter(|a| &a.ws == ws && !a.info.finished && a.info.split_of == 0);
            for a in soltas {
                let tab = a.info.id;
                let paineis = v.lista.abas.iter().any(|p| &p.ws == ws && p.info.split_of == tab && !p.info.finished);
                let parado = !a.info.busy && a.info.last_active != 0 && agora.saturating_sub(a.info.last_active) >= espera;
                let geral = gerais.iter().any(|g| &g.workspace == ws && g.aba == tab);
                if !parado
                    || paineis
                    || geral
                    || a.info.clients > 0
                    || v.adormecida(ws, tab).is_some()
                    || v.vivas.contains_key(&(ws.clone(), tab))
                    || ultima_do_workspace(&v, ws, &fechadas).is_some()
                {
                    continue;
                }
                if seco {
                    relato.push(json!({ "workspace": ws, "aba": tab, "situacao": "shell parado: fecharia sozinho" }));
                    continue;
                }
                match daemon::fecha_depois(ws, &[tab]) {
                    Ok(()) => {
                        let feito = format!("fechei a aba {tab}, um shell sem nada rodando");
                        registrar(&format!("{ws}: {feito}"));
                        eventos.push(Evento {
                            quando_ms: agora,
                            workspace: ws.clone(),
                            aba: tab,
                            nome: v.nome(ws, tab),
                            tipo: "fechada".into(),
                            texto: "shell sem nada rodando".into(),
                        });
                        relato.push(json!({ "workspace": ws, "aba": tab, "situacao": feito }));
                        fechadas.push((ws.clone(), tab, "shell sem nada rodando".into()));
                    }
                    Err(e) => registrar(&format!("{ws}: não fechei sozinho o shell da aba {tab}: {e}")),
                }
            }
        }
    }
    // A que fechou sozinha não vai à aba geral conferir.
    for (ws, aba, _) in &fechadas {
        if let Some(lista) = estado.avisar.get_mut(ws) {
            lista.retain(|(t, _)| t != aba);
        }
    }
    if !seco {
        keep_ia::geral::anotar(&eventos);
    }

    // O que pede a aba geral vai a ela.
    let mut avisadas = Vec::new();
    for (ws, abas) in estado.avisar.iter_mut() {
        abas.retain(|(t, _)| v.lista.aba(ws, *t).is_some());
        let Some(g) = gerais.iter().find(|g| &g.workspace == ws && g.aba != 0) else { continue };
        if abas.is_empty() {
            continue;
        }
        if v.adormecida(ws, g.aba).is_some() {
            if !seco {
                let _ = adormecer::acordar(ws, g.aba);
            }
            relato.push(json!({ "workspace": ws, "situacao": "acordei a aba geral para o que pede a ela" }));
            continue;
        }
        let Some(c) = abertas.iter().find(|c| &c.ws == ws && c.tab == g.aba) else { continue };
        // Com a pessoa no teclado, o aviso podia se misturar ao que ela começa a digitar na aba geral.
        if continuar::ocioso_ha() < OCIOSA_S {
            relato.push(json!({ "workspace": ws, "situacao": "abas a conferir; espero a pessoa parar de digitar" }));
            continue;
        }
        if let Err(porque) = parada(c) {
            relato.push(json!({ "workspace": ws, "situacao": format!("abas a conferir; a aba geral espera: {porque}") }));
            continue;
        }
        let lista: Vec<String> = abas
            .iter()
            .map(|(t, motivo)| {
                let aba = match v.nome(ws, *t) {
                    n if n.is_empty() => format!("aba {t}"),
                    n => format!("aba {t} «{n}»"),
                };
                match motivo.as_str() {
                    "pergunta" => format!("{aba} pergunta (responda se souber; à pessoa, só o que ninguém sabe)"),
                    "erro" => format!("{aba} parou com erro (retome-a)"),
                    _ => format!("{aba} terminou (confira e feche se resolvida)"),
                }
            })
            .collect();
        let texto = format!("[Keep] Pedem sua ação: {}. Detalhes nas novidades.", lista.join("; "));
        if seco {
            relato.push(json!({ "workspace": ws, "situacao": format!("digitaria: {texto}") }));
            continue;
        }
        match continuar::digitar(&c.ws, c.tab, &texto, false, OCIOSA_S) {
            Ok(()) => {
                registrar(&format!("{ws}: levei à aba geral: {}", lista.join(", ")));
                avisadas.push(json!({ "workspace": ws, "abas": abas.iter().map(|(t, _)| *t).collect::<Vec<_>>() }));
                abas.clear();
            }
            Err(e) => relato.push(json!({ "workspace": ws, "situacao": format!("não digitei na aba geral: {e}") })),
        }
    }
    estado.avisar.retain(|_, a| !a.is_empty());
    if !seco && estado != estado_antes {
        let _ = crate::gravar(&crate::pasta().join(ESTADO), &estado);
    }
    Ok(json!({
        "versao": crate::VERSAO,
        "gerais": gerais.iter().map(|g| json!({ "workspace": g.workspace, "aba": g.aba })).collect::<Vec<_>>(),
        "eventos": eventos.len(),
        "avisadas": avisadas,
        "fechadas": fechadas.iter().map(|(ws, aba, motivo)| json!({ "workspace": ws, "aba": aba, "motivo": motivo })).collect::<Vec<_>>(),
        "relato": relato,
    }))
}

/// A primeira aba de um workspace que a pessoa acabou de criar vira a aba geral dele (pedido de 24/11/2026: o
/// workspace novo já entra no Claude, sem uma aba a mais): o Claude sobe no shell dela, ela leva o nome do workspace
/// e fica guardada. Os apps chamam logo depois de criar o workspace; só a aba sozinha de um workspace sem aba geral.
/// Com a memória apertada (ou sem disponível para o peso de mais uma), as paradas hibernam antes, e o Claude sobe já,
/// sem esperar a fila de memória (pedido de 04/12/2026; `fila::iniciar`), na conta da vez da fila de prioridade.
pub fn iniciar(ws: &str, aba: u32) -> Result<Value, String> {
    crate::fila::iniciar(ws, aba)
}

/// `iniciar`, já com lugar na memória.
pub(crate) fn iniciar_ja(ws: &str, aba: u32) -> Result<Value, String> {
    let _trava = crate::Trava::esperar(".geral.lock", Duration::from_secs(60)).ok_or("outra rodada não terminou")?;
    let v = Visao::agora()?;
    let soltas: Vec<u32> = v.abas(ws).iter().map(|a| a.aba).collect();
    if soltas != [aba] {
        return Err(format!("a aba {aba} não é a única aba de {ws}"));
    }
    let mut a: Arquivo = crate::ler(&arquivo()).filter(|a: &Arquivo| a.keepd.mesmo(&v.keepd)).unwrap_or_default();
    if a.abas.iter().any(|g| g.workspace == ws && g.aba != 0) {
        return Err(format!("{ws} já tem aba geral"));
    }
    let shell = crate::restaurar::espera_shell(ws, aba).ok_or_else(|| format!("a aba {aba} de {ws} não mostrou o prompt do shell"))?;
    // Pela função do shell da pessoa, quando há uma; sem o Remote Control mesmo sem ela (`keep_ia::remote_control`).
    let subida = keep_ia::linha::Subida { programa: "claude".into(), args: keep_ia::remote_control::linha(&[], false)?, ..Default::default() };
    let texto = keep_ia::linha::linha(keep_ia::linha::sintaxe(&shell), &subida);
    if !keep_ia::trocar::digita(ws, aba, &texto, true).map_err(|r| r.json().to_string())? {
        return Err(format!("o comando não apareceu inteiro na aba {aba} de {ws}"));
    }
    let chamado = v.nome_ws(ws);
    let nome = if chamado == ws { String::new() } else { chamado.clone() };
    a.keepd = v.keepd.clone();
    a.abas.retain(|g| g.workspace != ws);
    a.abas.push(Geral { workspace: ws.into(), aba, conversa: String::new(), desde_ms: crate::agora_ms(), nome });
    crate::gravar(&arquivo(), &a).map_err(|e| format!("não gravei {ARQUIVO}: {e}"))?;
    crate::nomear_no_app(&v.amb, v.nasceu, &[(ws.to_string(), aba, chamado)], true);
    registrar(&format!("{ws}: a aba {aba}, a primeira do workspace novo, é a geral"));
    Ok(json!({ "versao": crate::VERSAO, "ok": true, "workspace": ws, "aba": aba }))
}

/// As abas gerais do keepd `k`: (workspace, aba).
pub(crate) fn do_keepd(k: &Keepd) -> Vec<(String, u32)> {
    let a: Arquivo = crate::ler(&arquivo()).unwrap_or_default();
    if !a.keepd.mesmo(k) {
        return Vec::new();
    }
    a.abas.iter().filter(|g| g.aba != 0).map(|g| (g.workspace.clone(), g.aba)).collect()
}

/// Na retomada de uma aba, o número só vale no mesmo keepd. Depois de reiniciar, vale a conversa.
pub(crate) fn e_geral(k: &Keepd, ws: &str, aba: u32, conversa: &str) -> bool {
    let a: Arquivo = crate::ler(&arquivo()).unwrap_or_default();
    a.abas.iter().any(|g| {
        g.workspace == ws && ((g.aba == aba && a.keepd.mesmo(k)) || (!g.conversa.is_empty() && g.conversa == conversa))
    })
}

/// As abas gerais deste keepd, para o app desenhar (o do macOS lê o arquivo; o do Windows pergunta).
pub fn listar() -> Result<Value, String> {
    let lista = daemon::listar()?;
    let keepd = crate::retrato::keepd_da_lista(&lista, &Ambiente::do_sistema());
    let a: Arquivo = crate::ler(&arquivo()).unwrap_or_default();
    let abas: Vec<Value> = if a.keepd.mesmo(&keepd) {
        a.abas.iter().filter(|g| g.aba != 0).map(|g| json!({ "workspace": g.workspace, "aba": g.aba })).collect()
    } else {
        Vec::new()
    };
    Ok(json!({ "versao": crate::VERSAO, "abas": abas }))
}

pub(crate) fn geral_de(ws: &str) -> Option<u32> {
    let lista = daemon::listar().ok()?;
    let keepd = crate::retrato::keepd_da_lista(&lista, &Ambiente::do_sistema());
    let a: Arquivo = crate::ler(&arquivo())?;
    a.keepd.mesmo(&keepd).then(|| a.abas.iter().find(|g| g.workspace == ws && g.aba != 0).map(|g| g.aba)).flatten()
}

/// As abas do workspace, para a aba geral.
pub fn abas(ws: &str) -> Result<Value, String> {
    let v = Visao::agora()?;
    if !v.workspaces().iter().any(|w| w == ws) {
        return Err(format!("workspace {ws:?} não existe no Keep"));
    }
    let geral = geral_de(ws);
    let pausada = keep_ia::pausa::pausadas(&v.lista);
    let lista: Vec<Value> = v
        .abas(ws)
        .iter()
        .map(|a| {
            let viva = v.vivas.get(&(ws.to_string(), a.aba));
            let (programa, situacao) = match viva {
                Some((_, agente, _)) if pausada(ws, a.aba) => (agente.clone(), "pausada pela pessoa"),
                None if pausada(ws, a.aba) => ("shell".into(), "pausada pela pessoa"),
                Some((_, agente, pid)) => {
                    let s = keep_ia::sessoes::sessao_claude(*pid).map(|s| s.status).unwrap_or_default();
                    let situacao = match s.as_str() {
                        "busy" => "trabalhando",
                        "waiting" => "esperando a pessoa",
                        "idle" => "parada",
                        _ => "aberta",
                    };
                    (agente.clone(), situacao)
                }
                None if v.adormecida(ws, a.aba).is_some() => ("claude".into(), "hibernando"),
                None => ("shell".into(), "shell"),
            };
            json!({
                "aba": a.aba,
                "nome": a.nome,
                "geral": Some(a.aba) == geral,
                "programa": programa,
                "situacao": situacao,
                "conversa": a.conversa,
            })
        })
        .collect();
    Ok(json!({ "versao": crate::VERSAO, "workspace": ws, "geral": geral, "abas": lista }))
}

/// Digita `texto` na conversa da aba, parada, e aperta Enter.
pub fn mandar(ws: &str, aba: u32, texto: &str) -> Result<Value, String> {
    let texto = uma_linha(texto);
    if texto.is_empty() {
        return Err("texto vazio".into());
    }
    let c = conversa_na(ws, aba)?;
    parada(&c).map_err(|e| format!("não digito na aba {aba}: {e}"))?;
    continuar::digitar(ws, aba, &texto, false, 0.0)?;
    Ok(json!({ "versao": crate::VERSAO, "ok": true, "workspace": ws, "aba": aba }))
}

/// Responde a pergunta em que a aba espera a pessoa: `opcao` aperta o número da opção (e o Enter, se o diálogo não
/// fechou com ele); `texto` digita e aperta Enter (o texto livre, depois de escolher a opção de digitar).
pub fn responder(ws: &str, aba: u32, opcao: Option<u32>, texto: Option<&str>) -> Result<Value, String> {
    let c = conversa_na(ws, aba)?;
    let esperando = || keep_ia::sessoes::sessao_claude(c.pid).is_some_and(|s| s.status == "waiting");
    if !esperando() {
        return Err(format!("a aba {aba} não espera resposta"));
    }
    let antes = continuar::tela_da_aba(ws, aba).map(|t| t.linhas).unwrap_or_default();
    match (opcao, texto) {
        (Some(n), None) if (1..=9).contains(&n) => {
            continuar::manda(ws, aba, n.to_string().as_bytes()).then_some(()).ok_or("não consegui teclar na aba")?;
            // A tela mostra a escolha (sob carga, em até uns segundos); se o diálogo não fechou com ela, o Enter.
            let mudou = daemon::espera(Duration::from_secs(3), Duration::from_millis(150), || {
                continuar::tela_da_aba(ws, aba).filter(|t| t.linhas != antes).map(|_| ())
            });
            std::thread::sleep(Duration::from_millis(300));
            if mudou.is_some() && esperando() {
                continuar::manda(ws, aba, b"\r");
            }
        }
        (None, Some(t)) => {
            // O campo de texto de um diálogo não é a caixa da conversa: a confirmação de `digitar` não o lê.
            let t = uma_linha(t);
            continuar::manda(ws, aba, t.as_bytes()).then_some(()).ok_or("não consegui teclar na aba")?;
            std::thread::sleep(Duration::from_millis(300));
            continuar::manda(ws, aba, b"\r");
        }
        _ => return Err("diga --opcao N (1 a 9) ou --texto T".into()),
    }
    registrar(&format!("{ws}: respondi a pergunta da aba {aba}"));
    Ok(json!({ "versao": crate::VERSAO, "ok": true, "workspace": ws, "aba": aba }))
}

/// O que a aba declarou que espera da pessoa (`keep estado --nivel bloqueado`), com a última mensagem inteira do Claude
/// nela e o que impede de responder agora, para o "Responder" do celular. `espera` nula: nada declarado, ou respondido.
pub fn espera(ws: &str, aba: u32) -> Result<Value, String> {
    let lista = daemon::listar()?;
    let a = lista.aba(ws, aba).ok_or_else(|| format!("a aba {aba} de {ws} não existe"))?;
    let declarada = (a.info.state == keep_proto::STATE_BLOCKED).then(|| json!({ "texto": a.info.state_text, "desde": a.info.state_since }));
    let c = conversa_na(ws, aba);
    let mensagem = c.as_ref().ok().and_then(|c| transcrito_claude(&c.sid)).and_then(|t| mensagem_da_espera(&t));
    let impede = match &c {
        Ok(c) => recebe(c).err(),
        Err(e) => Some(e.clone()),
    };
    Ok(json!({ "versao": crate::VERSAO, "ok": true, "espera": declarada, "mensagem": mensagem, "impede": impede }))
}

/// Responde a espera que a aba declarou em `desde`: `texto` vai à caixa da conversa, com as quebras de linha, e o Enter.
/// Respondida no computador, ou trocada por outra, nada é digitado. Quem tira a espera é o gancho da mensagem
/// (`keep_ia::conta_da_aba`).
pub fn responder_espera(ws: &str, aba: u32, desde: u64, texto: &str) -> Result<Value, String> {
    let lista = daemon::listar()?;
    let a = lista.aba(ws, aba).ok_or_else(|| format!("a aba {aba} de {ws} não existe"))?;
    if (a.info.state, a.info.state_since) != (keep_proto::STATE_BLOCKED, desde) {
        return Err("a pergunta já foi respondida, ou a aba espera outra coisa agora".into());
    }
    recebe(&conversa_na(ws, aba)?)?;
    let texto: String = texto.trim().chars().map(|c| if c.is_control() && c != '\n' { ' ' } else { c }).collect();
    continuar::digitar(ws, aba, &texto, false, 0.0)?;
    registrar(&format!("{ws}: respondi a espera da aba {aba}"));
    Ok(json!({ "versao": crate::VERSAO, "ok": true, "workspace": ws, "aba": aba }))
}

/// Fecha a aba `aba` de `ws`: a conversa sai do Claude (pelo SIGTERM ao processo dele, sem nada digitado; no Windows,
/// pelo `/exit`; a worktree dela fica para a varredura das órfãs) e a aba fecha. Nunca a aba geral, nem a que
/// trabalha, espera a pessoa, tem texto na caixa ou trabalho em segundo plano (que a saída pararia).
pub fn fechar(ws: &str, aba: u32) -> Result<Value, String> {
    if geral_de(ws) == Some(aba) {
        return Err("esta é a aba geral do workspace; ela não se fecha por aqui".into());
    }
    let lista = daemon::listar()?;
    let a = lista.aba(ws, aba).ok_or_else(|| format!("a aba {aba} de {ws} não existe"))?;
    if a.info.split_of != 0 {
        return Err(format!("a aba {aba} é painel de outra; feche a aba {}", a.info.split_of));
    }
    if let Some(c) = continuar::conversas(&lista).0.into_iter().find(|c| c.ws == ws && c.tab == aba) {
        livre(&c).map_err(|e| format!("não fecho a aba {aba}: {e}"))?;
        let vinculo = keep_ia::vinculo::vincular(&lista).get(&(ws.to_string(), aba)).map(|v| v.shell);
        let sintaxe = keep_ia::trocar::sintaxe_da_aba(a, vinculo);
        keep_ia::trocar::sai_do_claude(ws, aba, false, sintaxe).map_err(|r| format!("não fecho a aba {aba}: {}", r.json()))?;
    } else if lista.abas.iter().any(|p| p.ws == ws && (p.info.id == aba || p.info.split_of == aba) && p.info.busy) {
        return Err(format!("não fecho a aba {aba}: algo roda nela"));
    }
    daemon::fecha_aba(ws, aba)?;
    std::thread::sleep(Duration::from_millis(200));
    registrar(&format!("{ws}: fechei a aba {aba}"));
    Ok(json!({ "versao": crate::VERSAO, "ok": true, "workspace": ws, "aba": aba }))
}

/// O valor de `--nome valor` ou `--nome=valor`.
fn opcao<'a>(args: &'a [String], nome: &str) -> Option<&'a str> {
    let com_igual = format!("{nome}=");
    args.iter().enumerate().find_map(|(i, a)| {
        if a == nome {
            args.get(i + 1).map(String::as_str)
        } else {
            a.strip_prefix(&com_igual)
        }
    })
}

pub fn cli(args: &[String]) -> i32 {
    const USO: &str = "keep geral [rodada [--seco] | abas --workspace W | mandar --workspace W --aba N --texto T | fechar --workspace W --aba N | iniciar --workspace W --aba N | responder --workspace W --aba N (--opcao K | [--espera D] --texto T) | espera --workspace W --aba N]";
    let ws = opcao(args, "--workspace");
    let aba = opcao(args, "--aba").and_then(|n| n.parse::<u32>().ok());
    let resposta = match (args.first().map(String::as_str), ws, aba) {
        (None, _, _) => listar(),
        (Some("rodada"), _, _) => rodada(args.iter().any(|a| a == "--seco")),
        (Some("abas"), Some(ws), _) => abas(ws),
        (Some("mandar"), Some(ws), Some(aba)) => match opcao(args, "--texto") {
            Some(t) => mandar(ws, aba, t),
            None => Err(format!("falta --texto. uso: {USO}")),
        },
        (Some("fechar"), Some(ws), Some(aba)) => fechar(ws, aba),
        (Some("iniciar"), Some(ws), Some(aba)) => iniciar(ws, aba),
        (Some("espera"), Some(ws), Some(aba)) => espera(ws, aba),
        (Some("responder"), Some(ws), Some(aba)) => match opcao(args, "--espera") {
            None => responder(ws, aba, opcao(args, "--opcao").and_then(|n| n.parse().ok()), opcao(args, "--texto")),
            Some(d) => match (d.parse(), opcao(args, "--texto")) {
                (Ok(desde), Some(t)) => responder_espera(ws, aba, desde, t),
                _ => Err(format!("a resposta à espera pede --espera D e --texto T. uso: {USO}")),
            },
        },
        _ => {
            eprintln!("uso: {USO}");
            return 2;
        }
    };
    match resposta {
        Ok(v) => {
            println!("{v}");
            0
        }
        Err(e) => {
            println!("{}", json!({ "versao": crate::VERSAO, "ok": false, "erro": e }));
            1
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn aba(n: u32, nome: &str, conversa: Option<&str>) -> AbaVista {
        AbaVista { aba: n, nome: nome.into(), conversa: conversa.map(String::from), viva: conversa.is_some() }
    }

    fn geral(aba: u32, conversa: &str) -> Geral {
        Geral { workspace: "W".into(), aba, conversa: conversa.into(), desde_ms: 5, nome: String::new() }
    }

    #[test]
    fn so_fecha_sozinha_com_a_certeza_do_jev_de_que_nada_ficou_pendente() {
        let r = |p: f64, situacao: &str, c: f64| {
            json!({ "pendencia": { "type": "noul", "noul": p }, "situacao": { "type": "choice", "choice": situacao, "confidence": c } })
        };
        assert_eq!(veredito(&r(0.03, "resolvida", 0.95)), Ok("nada pendente, certeza 0,94".into()));
        assert!(veredito(&r(0.93, "terceiros", 0.9)).unwrap_err().contains("vê pendência: espera merge"));
        // em dúvida numa das duas, ou as duas discordando: fica
        assert!(veredito(&r(0.45, "resolvida", 0.9)).unwrap_err().contains("sem certeza"));
        assert!(veredito(&r(0.1, "resolvida", 0.3)).unwrap_err().contains("sem certeza"));
        assert!(veredito(&r(0.1, "pergunta", 0.8)).is_err());
        assert!(veredito(&json!({ "situacao": { "choice": "resolvida", "confidence": 1.0 } })).is_err(), "sem a pendência");
        // a opção que fecha não é a primeira que o Jev vê
        let opcoes: Vec<String> = perguntas_ao_jev()["situacao"]["criteria"].as_object().unwrap().keys().cloned().collect();
        assert_ne!(opcoes[0], "resolvida", "{opcoes:?}");
    }

    #[test]
    fn o_workspace_de_fora_so_fecha_quando_a_pessoa_pede() {
        let f: FecharAbas = serde_json::from_value(json!({ "workspaces_fora": ["Projeto Fora"] })).unwrap();
        assert!(de_fora(&f, "F", "projeto fora"), "pelo nome do app, sem maiúsculas");
        assert!(de_fora(&f, "Projeto Fora", "Projeto Fora"), "pelo nome do Keep");
        assert!(!de_fora(&f, "Outro", "Outro"));
    }

    #[test]
    fn a_geral_guardada_e_achada_pelo_numero_e_depois_de_reiniciar_pela_conversa() {
        let abas = [aba(1, "X", Some("c-1")), aba(4, "W", Some("c-9"))];
        // mesmo keepd: pelo número, com a conversa de agora (um /clear troca a conversa, a aba segue a geral)
        assert_eq!(achar("W", "Loja", Some(&geral(1, "velha")), true, &abas, 9), Some(Geral { conversa: "c-1".into(), ..geral(1, "") }));
        // keepd novo: o número não vale; a conversa diz qual é
        assert_eq!(achar("W", "Loja", Some(&geral(1, "c-9")), false, &abas, 9), Some(geral(4, "c-9")));
        // keepd novo e a conversa ainda não voltou: nenhuma (a rodada espera ou abre outra)
        assert_eq!(achar("W", "Loja", Some(&geral(1, "c-7")), false, &abas, 9), None);
        // a aba guardada fechou: nenhuma; a de mesmo nome não é adotada no lugar dela
        assert_eq!(achar("W", "Loja", Some(&geral(2, "")), true, &abas, 9), None);
    }

    #[test]
    fn na_primeira_vez_a_geral_que_a_pessoa_ja_usava_e_adotada() {
        let abas = [aba(1, "Compras", Some("c-1")), aba(5, " Geral ", Some("c-5"))];
        assert_eq!(achar("W", "Loja", None, true, &abas, 9), Some(Geral { aba: 5, conversa: "c-5".into(), desde_ms: 9, ..geral(0, "") }));
        // sem ela, a que tem o nome do workspace no app: outra aberta repetiria o título
        let abas = [aba(2, "Compras", Some("c-2")), aba(3, "loja", Some("c-3"))];
        assert_eq!(achar("W", "Loja", None, true, &abas, 9), Some(Geral { aba: 3, conversa: "c-3".into(), desde_ms: 9, ..geral(0, "") }));
        // sem conversa (um shell chamado Geral) não é adotada
        let abas = [aba(5, "Geral", None)];
        assert_eq!(achar("W", "Loja", None, true, &abas, 9), None);
    }

    #[test]
    fn o_keepd_nao_e_mais_velho_que_o_computador_ligado() {
        // ligou com o relógio dois dias atrás: vale a hora de ligar, já acertada
        assert_eq!(subiu_ms(1_797_937_561_584, 1_798_128_456_000), 1_798_128_456_000);
        assert_eq!(subiu_ms(1_798_128_500_000, 1_798_128_456_000), 1_798_128_500_000);
        if cfg!(any(target_os = "macos", windows)) {
            assert!((1_600_000_000_000..=crate::agora_ms()).contains(&ligado_ms()));
        }
    }

    #[test]
    fn o_ultimo_pedido_e_a_resposta_depois_dele() {
        let f = tempfile::NamedTempFile::new().unwrap();
        let fala = |tipo: &str, uuid: &str, texto: &str| {
            json!({ "type": tipo, "uuid": uuid, "timestamp": "2026-11-24T10:00:00Z", "message": { "content": [{ "type": "text", "text": texto }] } })
                .to_string()
        };
        let resultado = json!({ "type": "user", "uuid": "r", "message": { "content": [{ "type": "tool_result", "content": "ok" }] } }).to_string();
        let linhas = [
            fala("user", "p1", "primeiro"),
            fala("assistant", "a1", "resposta 1"),
            fala("user", "p2", "faça X"),
            fala("assistant", "a2", "vou fazer"),
            resultado,
            fala("user", "s", "<system-reminder>nada</system-reminder>"),
            fala("assistant", "a3", "X feito"),
        ];
        std::fs::write(f.path(), linhas.join("\n") + "\n").unwrap();
        let (p, r) = ultimas(f.path());
        assert_eq!(p.map(|p| (p.0, p.2)), Some(("p2".into(), "faça X".into())));
        assert_eq!(r.map(|r| (r.0, r.2)), Some(("a3".into(), "X feito".into())));
        // uma pergunta depois da tarefa: o relatório dela segue ao Jev, sem as falas do meio
        let depois = [&linhas[..], &[fala("user", "p3", "qual a porta?"), fala("assistant", "a4", "8080")]].concat();
        std::fs::write(f.path(), depois.join("\n") + "\n").unwrap();
        assert_eq!(relatorios_anteriores(f.path()), ["X feito", "resposta 1"]);

        // pedido ainda sem resposta: nenhuma
        std::fs::write(f.path(), [fala("assistant", "a1", "antes"), fala("user", "p2", "e agora?")].join("\n") + "\n").unwrap();
        let (p, r) = ultimas(f.path());
        assert_eq!((p.map(|p| p.0), r), (Some("p2".into()), None));
    }

    #[test]
    fn a_espera_mostra_a_mensagem_com_as_perguntas_mesmo_com_outra_depois() {
        let f = tempfile::NamedTempFile::new().unwrap();
        let fala = |tipo: &str, texto: &str| {
            json!({ "type": tipo, "uuid": texto, "timestamp": "2026-12-21T17:00:00Z", "message": { "content": [{ "type": "text", "text": texto }] } })
                .to_string()
        };
        let perguntas = "1. **Envio:** mando?\n   - **Enviar (recomendado):** sai\n   - **Não enviar:** fica";
        let mut linhas = vec![fala("user", "faça X"), fala("assistant", perguntas), fala("user", "<task-notification>x</task-notification>"),
            fala("assistant", "o deploy terminou")];
        std::fs::write(f.path(), linhas.join("\n") + "\n").unwrap();
        assert_eq!(mensagem_da_espera(f.path()).as_deref(), Some(perguntas));
        // o Jev respondeu: o retorno do gancho fecha o pedido, e as perguntas de antes dele não voltam
        linhas.splice(3..3, [fala("user", "Stop hook feedback: o Jev respondeu")]);
        std::fs::write(f.path(), linhas.join("\n") + "\n").unwrap();
        assert_eq!(mensagem_da_espera(f.path()).as_deref(), Some("o deploy terminou"));
    }

    #[test]
    fn o_pedido_com_contagem_regressiva_vai_uma_vez_so() {
        // A tela de um pedido de permissão do Claude Code 2.1.332 numa sessão sem ninguém.
        let pedido = |comando: &str, falta: &str| {
            format!(
                "│ {comando}\n⚠ Claude Code will automatically block this request in {falta}, to avoid holding up an \
                 unattended session\nDo you want to proceed?\n❯ 1. Yes\n2. No\nEsc to cancel · Tab to amend"
            )
        };
        let mut x = Vista::default();
        assert!(x.pergunta_nova(&pedido("rm a", "1:53")));
        for falta in ["1:38", "0:54", "0:08", "0:00"] {
            assert!(!x.pergunta_nova(&pedido("rm a", falta)), "{falta}");
        }
        // A aba mais estreita quebra a linha no meio da contagem.
        assert!(!x.pergunta_nova(&pedido("rm a", "0:05").replace("request in ", "request in\n")));
        // Outro pedido vai, e o que o Claude escreveu sobre a contagem acima dele não se confunde com a dele.
        assert!(x.pergunta_nova(&pedido("rm b", "1:53")));
        let antes = "⏺ Vi o aviso: will automatically block this request in 1:36.\n";
        assert!(x.pergunta_nova(&format!("{antes}{}", pedido("rm b", "1:53"))));
        assert!(!x.pergunta_nova(&format!("{antes}{}", pedido("rm b", "1:40"))));
        assert!(!x.pergunta_nova(""), "sem a tela, nada");
        // Uma pergunta sem contagem segue como era: outra opção escrita é outra pergunta.
        assert!(x.pergunta_nova("Qual hora?\n❯ 1. 1:36\n2. 1:40"));
        assert!(x.pergunta_nova("Qual hora?\n❯ 1. 1:37\n2. 1:40"));
    }

    #[test]
    fn textos_curtos_numa_linha() {
        assert_eq!(comeco("a\n b  c", 10), "a b c");
        assert_eq!(comeco("abcdef", 3), "abc…");
        assert_eq!(final_de("abcdef", 3), "…def");
        let args: Vec<String> = ["fechar", "--workspace", "Meu WS", "--aba=7"].iter().map(|s| s.to_string()).collect();
        assert_eq!((opcao(&args, "--workspace"), opcao(&args, "--aba")), (Some("Meu WS"), Some("7")));
    }
}
