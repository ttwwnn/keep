//! Seguir a ordem: a aba que segue a fila de prioridade e está numa conta
//! que não pode mais trabalhar (no limite, com o login recusado, parada na
//! tela de limite, acima do teto da semanal, desligada) vai para a primeira
//! conta do Claude da fila que tem folga de verdade (`folga_da_conta`:
//! ligada, que roda, com o login lido, abaixo do teto, sem janela no fim — 5
//! h, semana e, no Fable, a barra dele — e medida há pouco). Conta no limite
//! nunca é destino; a sem medição, ou com ela velha (o HTTP 429 do serviço
//! segura a leitura), também não, nem é motivo para a aba sair dela. Sem
//! nenhuma com folga, a aba fica onde está (a que trabalha continua; a parada
//! no limite espera a janela, e o `keep continuar` a retoma), sem aviso
//! nenhum (pedido de 05/12/2026: as abas iam da conta acima do teto para uma
//! em 100%; e o aviso de que ficaram era desnecessário). O GPT é o último da
//! fila, depois de todas do Claude, onde quer que esteja nela; mas a aba não
//! vai sozinha para ele: a troca de motor (`trocar`) abre outra conversa, só
//! com um resumo desta, e a pessoa o escolhe no menu da aba. E a que está
//! numa conta mais abaixo na fila que a primeira com folga sobe para ela,
//! depois de dois minutos sem uso e com o cache da conversa já vencido
//! (`sobe`).
//!
//! Com o Claude aberto num armazém de aba (`quente.rs`), a troca é a quente:
//! nada é digitado e a conversa segue no mesmo processo — por isso ela vale
//! com a aba trabalhando. Com a conversa já gravada noutra conta (o dono dela,
//! no Claude Code 2.1.339: `dono_da_conversa`), a aba sai e volta nela na
//! conta nova quando fica livre (a ocupada espera a próxima rodada). O Claude
//! aberto no login global (de antes da troca a quente) fica com a ordem global.
//!
//! O app chama a cada 30 s. No máximo 3 abas por rodada; uma aba que
//! recusou a troca espera um pouco antes de ser tentada de novo. Com um
//! gerente externo (o kit), quem faz isso é ele, e aqui nada acontece (a
//! renovação leva as abas de armazém próprio para a conta que ele escolhe).
//!
//! Uma conta sem Remote Control (`remote_control`) não recebe a aba a quente: a aba livre sai do Claude e volta na
//! mesma conversa, com a trava; a que já está numa delas sem a trava é reaberta aqui, parada e com o cache vencido.
//!
//! Nunca sem consentimento (pedido de 25/11/2026):
//! - com o Chaveiro trancado, ou o `securityd` fora do ar, o login não se lê e
//!   a conta parece sem acesso; nenhuma aba sai da conta em que está: a
//!   rodada espera e olha de novo na seguinte;
//! - a aba que sai de uma conta que ainda trabalha, porque ela passou do teto
//!   da semanal ou porque a fila foi reordenada, é avisada à pessoa (no
//!   rodapé, por `aviso`, por uma hora, e à aba geral do workspace), com o
//!   motivo e como desfazer.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::abas::{self, SEGUIR_ORDEM};
use crate::contas::{self, Conta};
use crate::tela::{self, Estado};
use crate::trocar::{self, Pedido};
use crate::{caminhos, daemon, historico, processos, quente, remote_control, sessoes, uso};

const POR_RODADA: usize = 3;
const OCIOSA_MS: u64 = 120_000;
/// Quanto o cache de uma conversa dura na conta em que ela está (ms).
const CACHE_MS: u64 = 3600 * 1000;
/// Quanto tempo uma parada que já culpou uma conta é lembrada (s).
const CULPAS_POR: f64 = 12.0 * 3600.0;
/// Quanto tempo o aviso de uma troca sem pedido fica no rodapé (s).
const AVISO_POR: f64 = 3600.0;
/// Uma fila reordenada há menos que isto explica uma aba que sobe para a primeira conta (ms).
const REORDENADA_HA_MS: u64 = 24 * 3600 * 1000;
/// O alvo da espera de uma aba reaberta para ganhar a trava do Remote Control.
const REABERTURA: &str = "reabertura";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Bloqueio {
    em: f64,
    ate: f64,
    marca: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Espera {
    alvo: String,
    ate: f64,
    motivo: String,
    #[serde(default)]
    detalhe: String,
}

/// O que a pessoa precisa saber de abas que trocaram de conta sem ela pedir, e até quando dizer.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Aviso {
    texto: String,
    ate: f64,
}

/// As abas que seguem numa conta desligada no rodapé depois de uma rodada, e o aviso delas: ele fica enquanto elas
/// estiverem nela, e o `ate` é só o episódio (o conjunto delas), pelo qual o "x" do rodapé o dispensa.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Presas {
    /// `W#N@IA·n` de cada uma, na ordem das abas.
    chaves: Vec<String>,
    aviso: Aviso,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Registro {
    limites: BTreeMap<String, Bloqueio>,
    esperas: BTreeMap<String, Espera>,
    alvo: Option<String>,
    aviso: Option<Aviso>,
    /// As paradas no limite (do transcrito ou da tela) que já culparam uma
    /// conta (a marca, e quando). Uma parada culpa uma vez: a mesma, ainda no
    /// fim do transcrito ou à vista, não culpa a conta nova depois de uma troca
    /// nem bloqueia de novo a mesma conta quando o bloqueio vence (aí quem diz
    /// é a medição).
    culpas: BTreeMap<String, f64>,
    presas: Option<Presas>,
}

fn arquivo() -> PathBuf {
    caminhos::estado().join("ia-prioridade.json")
}

fn agora() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// O que o transcrito da conversa do Claude da aba diz do limite.
/// - `Some(Some(parada))`: a conversa parou no limite da conta (a última fala, desta abertura).
/// - `Some(None)`: a conversa não está parada no limite (andou depois, parou noutra coisa, ou a parada é de uma
///   abertura anterior) — e aí a tela, mesmo com a frase de uma parada antiga à vista, não conta.
/// - `None`: quem diz é a tela, como antes. O transcrito não pode ser lido (sem conversa ou sem arquivo), ou a
///   conversa parou num limite que ele não diz se é da conta: a frase genérica de versões antigas ("You've hit
///   your limit", que só o diálogo do limite na tela confirma), um formato novo.
fn transcrito_da_aba(i: &abas::IaAba) -> Option<Option<sessoes::ParadaNoLimite>> {
    let caminho = sessoes::transcrito_claude(i.conversa.as_deref()?)?;
    let nasceu = processos::inicio_ms(i.pid)?;
    o_que_a_fala_diz(sessoes::ultima_fala(&caminho).as_ref(), nasceu)
}

/// `transcrito_da_aba` sem o disco: a última fala da conversa e quando o processo abriu (ms). Sem fala (o
/// transcrito ainda sem a conversa, ou num formato que não se lê) ou sem carimbo na parada, a tela decide.
fn o_que_a_fala_diz(fala: Option<&Value>, nasceu: u64) -> Option<Option<sessoes::ParadaNoLimite>> {
    let fala = fala?;
    if fala.get("error").and_then(Value::as_str) != Some("rate_limit") {
        return Some(None);
    }
    match sessoes::carimbo_ms(fala) {
        0 => None,
        quando if quando < nasceu => Some(None),
        _ => sessoes::parada_no_limite(fala).filter(|p| p.da_conta).map(Some),
    }
}

/// A conta que parou no limite. A parada cuja janela já recomeçou (`agora`,
/// em segundos) acabou: de nenhuma. Depois que a conta da aba passou a valer
/// no Claude (`vale_em`), o pedido que parou saiu por ela (`atual`). Logo
/// depois de uma troca a quente (ou sem armazém de aba, quando a conta muda
/// com o login global), quem diz é o recomeço da janela recusada, se casa com
/// o medido de uma conta só; sem casar, depois da troca nenhuma leva a culpa
/// (a medição seguinte diz) e sem armazém de aba vale a da aba.
fn conta_que_parou(
    p: &sessoes::ParadaNoLimite,
    linhas: &[uso::Linha],
    atual: Option<&str>,
    vale_em: Option<u64>,
    agora: f64,
) -> Option<String> {
    if p.recomeca.is_some_and(|fim| fim <= agora) {
        return None;
    }
    if vale_em.is_some_and(|v| p.quando_ms >= v) {
        return atual.map(str::to_string);
    }
    if let (Some(janela), Some(recomeca)) = (&p.janela, p.recomeca) {
        let mut ditos = json!({});
        ditos[janela.as_str()] = json!({ "resets_at": recomeca });
        if let Some(c) = abas::conta_dos_limites(&ditos, linhas) {
            return Some(c);
        }
    }
    if vale_em.is_some() {
        return None;
    }
    atual.map(str::to_string)
}

/// Por que uma aba saiu, sem a pessoa pedir, de uma conta que ainda trabalha: (o motivo, como desfazer). A que passou
/// do teto da semanal (`reservada`), ou a que sobe para a primeira conta (`subiu`) logo depois de a fila ser
/// reordenada; `None` para a troca de sempre (a conta no limite, o login recusado) e para a volta à primeira conta
/// depois de um limite.
fn sem_pedido(de: &str, para: &str, teto: Option<f64>, subiu: bool, mudanca: Option<&contas::mudancas::Vista>) -> Option<(String, String)> {
    let quando = |v: &contas::mudancas::Vista| {
        use chrono::TimeZone;
        let hora = chrono::Local.timestamp_millis_opt(v.mudou_ms as i64).single().map(|h| h.format("%d/%m %H:%M").to_string());
        format!("{}, em {}", v.por, hora.unwrap_or_default())
    };
    if let Some(teto) = teto {
        let origem = mudanca.map(|v| format!(" (a fila de prioridade mudou por último: {})", quando(v))).unwrap_or_default();
        return Some((
            format!("a {de} passou do teto de {teto}% da semana que a fila de prioridade dá a ela{origem}"),
            format!("tire ou suba o teto7d da {de} em ~/.claude/contas/.ordem; as abas voltam sozinhas para ela em até 2 min"),
        ));
    }
    let v = mudanca.filter(|_| subiu)?;
    Some((
        format!("a fila de prioridade foi reordenada ({}) e a {para} ficou à frente da {de}", quando(v)),
        format!("suba a {de} de volta pelas setas do rodapé; as abas voltam sozinhas para ela em até 2 min"),
    ))
}

/// A aba que pode trabalhar na conta em que está sobe na fila? Parada há dois minutos (`ociosa`) e com o cache da
/// conversa vencido: ele é de cada conta, e subir antes relê a conversa inteira sem cache (28/11/2026: até US$ 7 por
/// subida). A fila reordenada há menos que isso vale já: foi a pessoa que pediu. `fala_ms`: a última fala da conversa
/// (`None`: sem conversa, nada a reler).
/// A conversa parou pedindo créditos (`sessoes::pediu_creditos`) nesta abertura do processo, que nasceu em `nasceu`
/// (ms): a parada de antes de uma reabertura já teve o conserto dela.
fn parou_na_trava_de_creditos(fala: Option<&Value>, nasceu: u64) -> bool {
    fala.is_some_and(|f| sessoes::pediu_creditos(f) && sessoes::carimbo_ms(f) >= nasceu.max(1))
}

/// Para onde vai a aba cuja conversa está no Fable (`fable`) ou fora dele: a primeira conta do Claude com folga para
/// esse modelo (`alvo_de`), na ordem da fila. A conversa no Fable numa conta reservada (`reservada_atual`: acima do
/// teto da semanal, ou com a chavinha do Fable desligada) sem nenhuma com folga para o Fable vai à primeira com folga
/// fora dele: o modelo acompanha a conta (o Jev troca na mensagem seguinte); sem isso, ela ficava na conta acima do
/// teto quando só essa tinha o Fable ligado. O contrário não: a conversa fora do Fable não vai sozinha a uma conta só
/// com o Fable. A aba que precisa sair (`sai`) e não acha nenhuma fora da reserva de ritmo vai à primeira com folga
/// dentro dela (`na_reserva_de`; pedido de 09/12/2026: nenhuma aba fica numa conta desligada com uma ligada disponível).
/// O GPT (`gpt`) só para a aba que precisa sair e sem nenhuma do Claude: o último da fila, onde quer que esteja nela
/// (pedido de 05/12/2026). Nenhuma com folga: a aba fica onde está; conta no limite nunca é destino (05/12/2026: o
/// "refúgio" levava a aba da conta acima do teto para uma em 100%).
fn destino<'a>(
    fable: bool,
    reservada_atual: bool,
    sai: bool,
    alvo_de: &dyn Fn(bool) -> Option<&'a Conta>,
    na_reserva_de: &dyn Fn(bool) -> Option<&'a Conta>,
    gpt: &dyn Fn() -> Option<&'a Conta>,
) -> Option<&'a Conta> {
    let para_o_modelo = |de: &dyn Fn(bool) -> Option<&'a Conta>| de(fable).or_else(|| if fable && reservada_atual { de(false) } else { None });
    para_o_modelo(alvo_de)
        .or_else(|| if sai { para_o_modelo(na_reserva_de) } else { None })
        .or_else(|| if sai { gpt() } else { None })
}

/// A folga de uma conta para a sincronização, para uma conversa no Fable (`fable`) ou fora dele, cada uma pela sua
/// chavinha da conta: cheia a que não roda, a desligada, a sem login lido (`com_login`) e a que parou uma aba há pouco
/// (`bloqueio`, até uma medição mais nova); fora disso, o que a medição diz (`uso::Linha::folga_para`), e sem medição
/// não se sabe.
fn folga_da_conta(
    c: &Conta,
    medida: Option<&uso::Linha>,
    bloqueio: Option<&Bloqueio>,
    com_login: impl FnOnce() -> bool,
    fable: bool,
    t: f64,
) -> uso::Folga {
    let bloqueada = bloqueio.is_some_and(|b| b.ate > t && medida.and_then(|l| l.measured_at).is_none_or(|m| m <= b.em));
    if !c.roda || !uso::usavel(c, Some(fable)) || bloqueada || !com_login() {
        return uso::Folga::Cheia;
    }
    medida.map_or(uso::Folga::Desconhecida, |l| l.folga_para(t, fable))
}

fn sobe(ociosa: bool, fala_ms: Option<u64>, reordenada_ms: Option<u64>, agora_ms: u64) -> bool {
    let ha_pouco = |quando: Option<u64>| quando.is_some_and(|q| agora_ms.saturating_sub(q) < CACHE_MS);
    ociosa && (!ha_pouco(fala_ms) || ha_pouco(reordenada_ms))
}

/// O aviso de uma rodada: as abas que trocaram sem pedido, por conta de origem e destino.
fn texto_do_aviso(trocas: &[(String, String, String, String)]) -> String {
    let mut grupos: Vec<(&(String, String, String, String), usize)> = Vec::new();
    for t in trocas {
        match grupos.iter_mut().find(|(g, _)| *g == t) {
            Some((_, n)) => *n += 1,
            None => grupos.push((t, 1)),
        }
    }
    grupos
        .iter()
        .map(|((de, para, motivo, desfazer), n)| {
            let abas = if *n == 1 { "1 aba saiu".to_string() } else { format!("{n} abas saíram") };
            format!("{abas} da {de} para a {para} sem pedido seu: {motivo}. Para desfazer: {desfazer}.")
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// O aviso das abas que seguem numa conta desligada no rodapé (pedido de 05/12/2026: "mesmo com a IA3 desligada ela
/// estava sendo usada"): a aba que estava na conta quando ela foi desligada sai pela regra de sempre, e a que não tem
/// para onde ir, ou ainda não pode trocar, não fica calada. `presas`: a aba (`W#N`) e a conta (`IA·n`), na ordem das
/// abas. `para`: a conta ligada com folga para onde o Keep as leva, se houver; `porques`: o que segura cada uma.
fn texto_das_presas(presas: &[(String, String)], para: Option<&str>, porques: &[Option<String>]) -> String {
    if let Some(para) = para {
        let mut contas: Vec<&str> = Vec::new();
        for (_, c) in presas {
            if !contas.contains(&c.as_str()) {
                contas.push(c);
            }
        }
        return contas
            .iter()
            .map(|conta| {
                let abas: Vec<String> = presas
                    .iter()
                    .zip(porques.iter().chain(std::iter::repeat(&None)))
                    .filter(|((_, c), _)| c == conta)
                    .map(|((a, _), p)| p.as_ref().map_or(a.clone(), |p| format!("{a} ({p})")))
                    .collect();
                match abas.as_slice() {
                    [uma] => format!("A aba {uma} segue na {conta}, desligada no rodapé: o Keep a leva para a {para} assim que ela puder trocar."),
                    varias => format!(
                        "{} abas seguem na {conta}, desligada no rodapé: {}. O Keep leva cada uma para a {para} assim que ela puder trocar.",
                        varias.len(),
                        varias.join(", ")
                    ),
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
    }
    let mut contas: Vec<&str> = Vec::new();
    for (_, c) in presas {
        if !contas.contains(&c.as_str()) {
            contas.push(c);
        }
    }
    contas
        .iter()
        .map(|conta| {
            let abas: Vec<&str> = presas.iter().filter(|(_, c)| c == conta).map(|(a, _)| a.as_str()).collect();
            match abas.as_slice() {
                [uma] => format!(
                    "A aba {uma} segue na {conta}, desligada no rodapé: sai sozinha para uma conta ligada com folga assim \
                     que houver uma e ela puder trocar. Para tirá-la antes, ligue outra conta ou feche a aba."
                ),
                varias => format!(
                    "{} abas seguem na {conta}, desligada no rodapé ({}): saem sozinhas para uma conta ligada com folga \
                     assim que houver uma e cada uma puder trocar. Para tirá-las antes, ligue outra conta ou feche as abas.",
                    varias.len(),
                    varias.join(", ")
                ),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// O que segura uma aba, curto, de uma recusa da troca ("A aba está trabalhando." → "trabalhando").
fn bloqueio_curto(detalhe: &str) -> String {
    let d = detalhe.trim().trim_end_matches('.');
    match d.strip_prefix("A aba está ") {
        Some(resto) => resto.to_string(),
        None => d.chars().next().map(|c| c.to_lowercase().collect::<String>() + &d[c.len_utf8()..]).unwrap_or_default(),
    }
}

/// O aviso do rodapé: o das abas numa conta desligada, enquanto houver, antes do das trocas sem pedido. O episódio é o
/// mais novo dos dois, e o das presas o guarda: quando o das trocas sai, fica o mesmo episódio, e o que o "x" dispensou
/// segue dispensado até o conjunto das presas mudar.
fn juntar(presas: Option<&mut Aviso>, trocas: Option<&Aviso>) -> Option<Aviso> {
    match (presas, trocas) {
        (Some(p), Some(a)) => {
            p.ate = p.ate.max(a.ate);
            Some(Aviso { texto: format!("{} {}", p.texto, a.texto), ate: p.ate })
        }
        (Some(p), None) => Some(p.clone()),
        (None, a) => a.cloned(),
    }
}

/// Uma rodada. Devolve o objeto da resposta (sem `versao`).
pub fn rodada() -> Value {
    if contas::gerente_externo() {
        return json!({ "ok": true, "estado": "gerente-externo", "alteradas": [], "pendentes": [] });
    }
    let _ = std::fs::create_dir_all(caminhos::estado());
    let Ok(trava) = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(caminhos::estado().join("sincronizar.trava"))
    else {
        return json!({ "ok": false, "motivo": "erro", "detalhe": "não deu para abrir a trava" });
    };
    if trava.try_lock().is_err() {
        return json!({ "ok": true, "estado": "em-andamento", "alteradas": [], "pendentes": [] });
    }
    let anterior: Registro = std::fs::read_to_string(arquivo()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let mut presas_antes = anterior.presas.clone();
    let aviso_vigente = juntar(presas_antes.as_mut().map(|p| &mut p.aviso), anterior.aviso.as_ref().filter(|a| a.ate > agora()));
    // O login que não se lê com o Chaveiro trancado (ou o securityd fora do ar) não é conta que acabou: nenhuma aba sai
    // da conta em que está; a próxima rodada olha de novo.
    if let Some(por) = crate::contas::credencial::chaveiro_indisponivel() {
        return com_aviso(json!({ "ok": true, "estado": "chaveiro-trancado", "detalhe": format!("{por}: nenhuma aba troca de conta até ele voltar"), "alteradas": [], "pendentes": [] }), aviso_vigente.as_ref());
    }
    let Ok(r) = daemon::listar() else {
        return com_aviso(json!({ "ok": true, "estado": "sem-keepd", "alteradas": [], "pendentes": [] }), aviso_vigente.as_ref());
    };
    let contas = contas::listar(true);
    // O availableModels do Claude Code segue as chavinhas das contas, também quando uma conta entra ou sai. Uma lista
    // que não se lê fica como está: o Claude Code a toma por vazia, e o estado dos modelos o diz.
    let _ = crate::modelos::ajustar(&contas);
    let linhas = uso::medir(false, None);
    // Depois da medição: um bloqueio criado nesta rodada não pode ser mais velho que a medição que ela acabou de fazer
    // (uma medição mais nova que o bloqueio o desfaz).
    let t = agora();
    let mut bloqueios = anterior.limites.clone();
    bloqueios.retain(|_, b| b.ate > t);
    let mut culpas = anterior.culpas.clone();
    culpas.retain(|_, em| t - *em < CULPAS_POR);
    // A aba pausada pela pessoa fica onde está: nada a move de conta nem a reabre (`pausa`).
    let pausada = crate::pausa::pausadas(&r);
    let ia: Vec<abas::IaAba> = abas::das_abas(&r, &contas).into_iter().filter(|i| !pausada(&i.workspace, i.aba)).collect();

    // As abas que seguem a ordem, e o que as telas delas dizem.
    struct Seguidora {
        ia: abas::IaAba,
        estado: Estado,
        /// A tela mostra o limite.
        limite: bool,
        /// Quem parou no limite foi a conta em que a aba está (e não a de
        /// antes de uma troca, cuja tela ainda está à vista).
        limite_da_atual: bool,
        ociosa: bool,
        claude_aberto: bool,
        /// O Claude roda num armazém de aba: troca a quente.
        armazem_proprio: bool,
        /// A conversa está no Fable: vale a chavinha do Fable de cada conta, e não a geral.
        fable: bool,
        /// Fixada pela pessoa numa conta ligada: fica nela, também no limite.
        fixa: bool,
        /// A tela mostra o menu do limite.
        menu_do_limite: bool,
    }
    let mut seguidoras = Vec::new();
    // As que estão numa conta sem Remote Control, num Claude que subiu podendo abri-lo.
    let destravada = |i: &abas::IaAba| {
        i.agente == "claude"
            && i.atual.as_deref().and_then(|k| contas::achar(&contas, k)).is_some_and(remote_control::protegida)
            && quente::registro_do_processo(i.pid).is_some()
            && !remote_control::travado(i.pid)
    };
    let destravadas: Vec<abas::IaAba> = ia.iter().filter(|i| destravada(i)).cloned().collect();
    // E as que pararam pedindo créditos para o modelo numa conta com o Fable ligado e com folga: é a trava de créditos
    // que o Claude Code guardou de antes (do limite desta conta ou de outra), e só um processo novo a desfaz.
    let fable_com_folga = |c: &Conta| {
        let leitura = linhas.iter().find(|l| l.account.key == c.key).and_then(|l| l.reading.as_ref());
        uso::usavel(c, Some(true)) && leitura.is_some_and(|r| r.windows.iter().any(|j| j.label == "Fable" && j.percent < 100.0))
    };
    let travada = |i: &abas::IaAba| {
        // Só a conversa no Fable: é o modelo que a trava segura.
        i.agente == "claude"
            && abas::no_fable(i.pid)
            && i.atual.as_deref().and_then(|k| contas::achar(&contas, k)).is_some_and(fable_com_folga)
            && i.conversa.as_deref().and_then(sessoes::transcrito_claude).is_some_and(|c| {
                parou_na_trava_de_creditos(sessoes::ultima_fala(&c).as_ref(), processos::inicio_ms(i.pid).unwrap_or(u64::MAX))
            })
    };
    let travadas: Vec<abas::IaAba> = ia.iter().filter(|i| travada(i)).cloned().collect();
    // E as presas numa conta desligada por inteiro (`usavel`), que passam a seguir a ordem. A escolha da pessoa é
    // soberana (pedido de 13/12/2026): nem a ordem, nem a folga maior de outra, nem o teto da semanal a tiram da conta
    // que ainda trabalha; só o limite de uso dela ou a pessoa, desligando-a ou escolhendo outra. Desligada
    // por inteiro é a regra única das chavinhas (`uso::Linha::usavel`), com a medição desta rodada: a geral e, numa do
    // Claude com a barra do Fable, a do Fable. Com uma das duas ligada a aba presa fica, qualquer que seja o modelo da
    // conversa: a conta foi escolha da pessoa, e o modelo é que acompanha a conta (o Jev troca na mensagem seguinte).
    let usavel = |c: &Conta| linhas.iter().find(|l| l.account.key == c.key).map_or_else(|| uso::usavel(c, None), |l| l.usavel(None));
    let presa_desligada = |i: &abas::IaAba| contas::achar(&contas, &i.conta).is_some_and(|c| !usavel(c));
    // E as fixadas numa conta do Claude: a tela e o transcrito de cada uma dizem se a conta dela parou no limite (que a
    // marca esgotada para as que seguem a ordem); a aba fica nela mesmo assim (pedido de 13/12/2026).
    let fixada = |i: &abas::IaAba| {
        i.conta != SEGUIR_ORDEM && contas::achar(&contas, &i.conta).is_some_and(|c| c.engine == contas::Motor::Claude)
    };
    let no_fable = |i: &abas::IaAba| i.agente == "claude" && abas::no_fable(i.pid);
    let com_modelo = ia.into_iter().map(|i| {
        let fable = no_fable(&i);
        (i, fable)
    });
    for (i, fable) in com_modelo.filter(|(i, _)| i.conta == SEGUIR_ORDEM || presa_desligada(i) || fixada(i)) {
        let fixa = i.conta != SEGUIR_ORDEM && !presa_desligada(&i);
        let Some(a) = r.aba(&i.workspace, i.aba) else { continue };
        let prog = tela::programa(&a.info.command);
        let (linhas_tela, limpas) = trocar::tela_de(&i.workspace, i.aba);
        let (estado, _) = tela::situacao(&prog, &linhas_tela, &limpas);
        // A espera do limite debaixo da caixa sai como o menu dele: o Esc da troca a cancela (`cancelar_limite`).
        let estado = if tela::espera_limite(&linhas_tela) { Estado::Dialogo } else { estado };
        let limite = estado != Estado::Digitado && tela::limite_na_tela(&linhas_tela);
        let claude_aberto = prog == tela::Programa::Claude;
        let vale_em = if claude_aberto { quente::conta_vale_em(i.pid) } else { None };
        let atual = i.atual.as_deref().and_then(|k| contas::achar(&contas, k));
        // Quem parou no limite. O transcrito, quando há, vale antes da tela: a
        // frase muda de uma versão do Claude Code para outra, e a tela da conta
        // que parou segue à vista depois da troca a quente para a próxima,
        // mesmo depois que a conversa andou nela.
        let leitura = match claude_aberto.then(|| transcrito_da_aba(&i)).flatten() {
            // O diálogo do limite e a espera dele ("continuing automatically") só ficam à vista enquanto o Claude
            // espera, ao contrário da frase de uma parada antiga: valem mesmo com o transcrito sem a parada.
            Some(None) if tela::espera_limite(&linhas_tela) => None,
            outra => outra,
        };
        let (culpada, marca, recomeca, janela) = match leitura {
            Some(Some(p)) => {
                let marca = format!("parada|{}", p.uuid);
                let culpada = (!culpas.contains_key(&marca))
                    .then(|| conta_que_parou(&p, &linhas, i.atual.as_deref(), vale_em, t))
                    .flatten()
                    .and_then(|k| contas::achar(&contas, &k));
                // Sem o que o serviço disse, o que a frase diz (pedido de 10/12/2026: a conta fica esgotada até o
                // recomeço dito, e não 5 min).
                let (janela, recomeca) = match (p.janela, p.recomeca, p.dito) {
                    (Some(j), Some(r), _) => (Some(j), Some(r)),
                    // A janela que o serviço disse vale; a frase completa só o recomeço.
                    (j, _, Some((da_frase, r))) => (Some(j.unwrap_or(da_frase)), Some(r)),
                    (j, r, None) => (j, r),
                };
                (culpada, marca, recomeca, janela)
            }
            // A conversa andou depois da parada (o "continue", a resposta da conta nova) ou não parou no limite.
            Some(None) => (None, String::new(), None, None),
            // Sem o transcrito, a tela.
            None if limite => {
                let marca = format!("{}|{}|{}", historico::nascimento(&r), i.pid, tela::impressao(&linhas_tela));
                // A tela que já culpou uma conta é a de antes da troca: não culpa a conta nova, nem depois
                // que o bloqueio da antiga venceu (a tela segue à vista enquanto ninguém digita).
                let nova = !culpas.contains_key(&marca) && !bloqueios.values().any(|b| b.marca == marca);
                // E fica lembrada enquanto segue à vista: 12 h depois, a mesma frase não culpa de novo (com o recomeço
                // dito, esgotaria a conta da aba até a próxima vez que a hora dela passasse).
                if let Some(em) = culpas.get_mut(&marca) {
                    *em = t;
                }
                // A frase estava na tela desde a última vez que ela mudou, e não só desde agora (o Keep fechado, o Mac
                // dormindo): contada de lá. shortcut: a frase vista pela primeira vez muito depois de dita, com a tela
                // mudando noutro ponto nesse meio-tempo, conta de quando a tela mudou.
                let mudou = chrono::DateTime::from_timestamp_millis(a.info.last_active as i64).filter(|_| a.info.last_active > 0);
                let desde = mudou.map_or_else(chrono::Local::now, |m| m.with_timezone(&chrono::Local));
                // A frase do limite é julgada uma vez só, na primeira que ela culparia uma conta, e não a cada mudança
                // da tela em volta dela (o texto na caixa, o rodapé, que dão outra marca): a vencida culparia na rodada
                // seguinte, e o recomeço contado de depois, com uma hora já passada, seria o de amanhã. E fica lembrada
                // enquanto segue à vista.
                let aviso = tela::aviso_na_tela(&linhas_tela).map(|f| format!("dito|{}|{}|{f}", historico::nascimento(&r), i.pid));
                let julgada = aviso.as_ref().is_some_and(|k| culpas.contains_key(k));
                let culpa = atual.filter(|_| nova && !julgada);
                if let Some(k) = aviso.filter(|_| julgada || culpa.is_some()) {
                    culpas.insert(k, t);
                }
                let dito = culpa.as_ref().and_then(|_| tela::recomeco_na_tela(&linhas_tela, desde));
                (culpa, marca, dito.map(|d| d.1), dito.map(|d| d.0.to_string()))
            }
            None => (None, String::new(), None, None),
        };
        // A parada cujo recomeço dito já veio acabou, e não é de nenhuma (a frase ainda à vista, uma parada antiga).
        let culpada = culpada.filter(|_| recomeca.is_none_or(|fim| fim > t));
        if let Some(c) = culpada {
            // Lembrada só quando culpou alguém: a conta da aba ainda não reconhecida culpa depois.
            culpas.insert(marca.clone(), t);
            // O serviço disse a janela recusada e quando ela recomeça, ou a frase do limite o disse (no transcrito, ou
            // só na tela): a conta fica esgotada até lá, mesmo com a medição dizendo menos.
            if let (Some(janela), Some(fim)) = (janela.as_deref(), recomeca) {
                uso::marcar_recusa(c, janela, fim);
            }
            // A mesma parada não prorroga o bloqueio, que acaba no máximo quando a janela recusada recomeça.
            if bloqueios.get(&c.key).is_none_or(|b| b.marca != marca) {
                let ate = recomeca.map_or(t + 300.0, |fim| fim.min(t + 300.0));
                bloqueios.insert(c.key.clone(), Bloqueio { em: t, ate, marca });
            }
        }
        let limite_da_atual = culpada.is_some_and(|c| atual.is_some_and(|a| a.key == c.key));
        let ociosa = a.info.last_active != 0
            && crate::contas::donos::agora_ms().saturating_sub(a.info.last_active) >= OCIOSA_MS;
        let armazem_proprio = vale_em.is_some();
        let menu_do_limite = tela::dialogo_limite(&linhas_tela);
        seguidoras.push(Seguidora { ia: i, estado, limite, limite_da_atual, ociosa, claude_aberto, armazem_proprio, fable, fixa, menu_do_limite });
    }

    // A folga de cada conta para uma conversa no Fable (`fable`) ou fora dele, cada uma pela sua chavinha da conta:
    // ligada, que roda, com o login lido, sem a parada recente de uma aba e com a medição dizendo que tem folga.
    let folga = |c: &Conta, fable: bool| {
        let medida = linhas.iter().find(|l| l.account.key == c.key);
        folga_da_conta(c, medida, bloqueios.get(&c.key), || contas::ambiente(c).is_ok(), fable, t)
    };
    let tempo = contas::tempo_1pct();
    let minutos = uso::minutos_ate_reset(&linhas, t);
    let em_reserva = |c: &Conta| linhas.iter().find(|l| l.account.key == c.key && l.account.engine == c.engine)
        .is_some_and(|l| l.folga_de_ritmo(t, minutos, tempo) == uso::Folga::Cheia);
    let livre = |c: &Conta, fable: bool| folga(c, fable) == uso::Folga::Tem && !em_reserva(c);
    let posicao = |chave: &str| contas.iter().position(|c| c.e(chave));
    // Na ordem da fila, a primeira do Claude com folga, fora do Claude Pro; o GPT, depois de todas (`destino`).
    let alvo_de = |fable: bool| contas::para_conversa_em_curso(&contas).find(|c| c.engine == contas::Motor::Claude && livre(c, fable));
    let na_reserva_de = |fable: bool| {
        contas::para_conversa_em_curso(&contas).find(|c| c.engine == contas::Motor::Claude && folga(c, fable) == uso::Folga::Tem)
    };
    let gpt = || contas.iter().find(|c| c.e("gpt:principal") && livre(c, false));
    let alvo: Option<&Conta> = alvo_de(false);
    let reservada = |c: &Conta, fable: bool| {
        !uso::usavel(c, Some(fable)) || linhas.iter().find(|l| l.account.key == c.key).is_some_and(|l| l.reservada_para(t, fable))
    };
    let mut alteradas = Vec::new();
    let mut pendentes = Vec::new();
    let mut esperas = BTreeMap::new();
    // As trocas sem pedido desta rodada: (de, para, motivo, como desfazer), e as novidades para as abas gerais.
    let mut sem_pedir: Vec<(String, String, String, String)> = Vec::new();
    let mut novidades = Vec::new();
    let mudanca = contas::mudancas::vista()
        .filter(|v| v.por != "ritmo" && v.mudou_ms > 0 && crate::contas::donos::agora_ms().saturating_sub(v.mudou_ms) < REORDENADA_HA_MS);
    for s in &seguidoras {
        let i = &s.ia;
        let refe = |motivo: &str, detalhe: &str| json!({ "ws": i.workspace, "aba": i.aba, "motivo": motivo, "detalhe": detalhe });
        let atual = i.atual.as_deref().and_then(|k| contas::achar(&contas, k));
        // A conta de agora segura a aba enquanto não se sabe que ela está cheia: a medição ausente ou velha não tira
        // ninguém de onde está.
        let atual_livre = atual.is_some_and(|c| folga(c, s.fable) != uso::Folga::Cheia) && !s.limite_da_atual;
        // Esgotada pela leitura, bloqueada por uma parada recente ou desligada no rodapé: ali a aba não faz mais nada.
        let esgotada = atual.is_some_and(|c| {
            !usavel(c) || bloqueios.contains_key(&c.key) || linhas.iter().any(|l| l.account.key == c.key && uso::no_limite(l, t))
        });
        // A fixada pela pessoa nunca sai sozinha da conta dela, nem no limite (pedido de 13/12/2026): espera ele voltar,
        // e só a pessoa a move (escolhendo outra, ou desligando a conta no rodapé, e aí ela já não é `fixa`).
        if s.fixa {
            // A espera do limite nela não fica como pergunta: o menu do limite fecha pelo Esc, como a troca o fechava
            // (nunca pelos créditos de uso), e o Claude ou o `keep continuar` seguem quando o limite voltar.
            if s.menu_do_limite {
                if let Ok(_trava) = trocar::trava_da_aba(&i.workspace, i.aba) {
                    let _ = trocar::tecla(&i.workspace, i.aba, b"\x1b");
                }
            }
            continue;
        }
        // Ao entrar na reserva, a aba que ainda pode trabalhar termina onde está.
        if atual_livre && atual.is_some_and(em_reserva) {
            continue;
        }
        let reservada_atual = atual.is_some_and(|c| reservada(c, s.fable));
        let para = destino(s.fable, reservada_atual, !atual_livre, &alvo_de, &na_reserva_de, &gpt);
        // O GPT é o último da fila, mas a troca de motor abre outra conversa, só com um resumo desta (`trocar`): a
        // aba não vai para ele sem a pessoa escolher no menu, e fica como as que não têm para onde ir: na pendência,
        // sem aviso no rodapé nem na aba geral (pedido de 05/12/2026: o aviso de que ficou era desnecessário).
        let Some(alvo) = para.filter(|c| c.engine == contas::Motor::Claude) else {
            if !atual_livre {
                pendentes.push(refe("todas-no-limite", if para.is_some() { "só o GPT tem folga" } else { "" }));
            }
            continue;
        };
        if atual.is_some_and(|c| c.key == alvo.key) {
            continue;
        }
        // Precisa sair da conta em que está, ou só subir na fila?
        let abaixo = match (i.atual.as_deref().and_then(|k| posicao(k)), posicao(&alvo.order_key)) {
            (Some(a), Some(b)) => a > b,
            _ => true,
        };
        let fala = || {
            let caminho = sessoes::transcrito_claude(i.conversa.as_deref()?)?;
            sessoes::ultima_fala(&caminho).map(|f| sessoes::carimbo_ms(&f))
        };
        let agora_ms = crate::contas::donos::agora_ms();
        if atual_livre && !(abaixo && sobe(s.ociosa, fala(), mudanca.as_ref().map(|v| v.mudou_ms), agora_ms)) {
            continue;
        }
        // Com o Claude aberto no login global, nunca: trocar a conta dele
        // seria sair e voltar. Com o kit, a ordem global é que o leva; sem
        // ele, só a pessoa, saindo e retomando a conversa na aba.
        if s.claude_aberto && !s.armazem_proprio {
            if !atual_livre {
                pendentes.push(refe(
                    "claude-global",
                    if contas::gerente_externo() {
                        "O Claude da aba roda no login global; a conta dele muda com a ordem global."
                    } else {
                        "O Claude da aba roda no login global, sem o login próprio da aba: a conta dele só troca saindo dele (/exit) e retomando a conversa na aba (claude --resume)."
                    },
                ));
            }
            continue;
        }
        // A quente, a aba pode estar trabalhando: nada é digitado nela.
        if !s.armazem_proprio && s.estado != Estado::Livre && !(s.estado == Estado::Dialogo && s.limite) {
            pendentes.push(refe(
                match s.estado {
                    Estado::Ocupada => "ocupada",
                    Estado::Dialogo => "dialogo",
                    Estado::Digitado => "digitado",
                    Estado::Livre => "livre",
                },
                "",
            ));
            continue;
        }
        if alteradas.len() >= POR_RODADA {
            pendentes.push(refe("aguardando-rodada", ""));
            continue;
        }
        let chave_aba = historico::chave(&r, &i.workspace, i.aba);
        // Parada no limite da conta em que está, ou numa conta esgotada pela leitura ou desligada no rodapé, a aba sai
        // mesmo com trabalho em segundo plano (pedidos de 09/12 e 10/12/2026: a aba não faz mais nada naquela conta, e
        // o `keep continuar` diz à conversa o que parou), e a espera por ele não a segura mais. Acima do teto, não: a
        // conta ainda serve, e o trabalho termina nela.
        let parar_fundo = !atual_livre && (s.limite || esgotada);
        if let Some(e) = anterior.esperas.get(&chave_aba) {
            if e.alvo == alvo.order_key && e.ate > t && !(parar_fundo && e.detalhe.contains("segundo plano")) {
                esperas.insert(chave_aba.clone(), e.clone());
                pendentes.push(refe(&e.motivo, &e.detalhe));
                continue;
            }
        }
        let p = Pedido {
            ws: i.workspace.clone(),
            aba: i.aba,
            para: SEGUIR_ORDEM.into(),
            conta: Some(alvo.order_key.clone()),
            cancelar_limite: s.limite,
            parar_fundo,
            interromper: false,
            por: "sincronização da ordem de prioridade".into(),
            escolha_vista: Some(i.conta.clone()),
            ..Default::default()
        };
        match trocar::trocar(&p) {
            Ok(feito) => {
                // A aba geral sabe de cada troca uma vez (pedido de 10/12/2026): o que parou com a saída do Claude é da
                // conversa, para ela decidir se o refaz, e a troca sem pedido diz por quê e como desfazer.
                let mut evento = None;
                if parar_fundo && feito.contains("segundo plano") {
                    let por = if s.limite {
                        "bateu o limite"
                    } else if atual.is_some_and(|c| !usavel(c)) {
                        "estava numa conta desligada no rodapé"
                    } else {
                        "estava numa conta esgotada"
                    };
                    evento = Some(format!("{por} e {feito}."));
                }
                alteradas.push(json!({ "ws": i.workspace, "aba": i.aba, "feito": feito }));
                if let Some(de) = atual {
                    // O teto só quando foi ele: a chavinha desligada foi pedido da pessoa, sem aviso. A aba presa
                    // nunca sai pelo teto.
                    let pelo_teto = i.conta == SEGUIR_ORDEM && uso::usavel(de, Some(s.fable)) && reservada(de, s.fable);
                    let teto = de.weekly_cap.filter(|_| pelo_teto);
                    let (rotulo_de, rotulo_para) = (trocar::rotulo_em(&contas, &de.order_key), trocar::rotulo_em(&contas, &alvo.order_key));
                    if let Some((motivo, desfazer)) = sem_pedido(&rotulo_de, &rotulo_para, teto, atual_livre && abaixo, mudanca.as_ref()) {
                        let sem = format!("saiu da {rotulo_de} para a {rotulo_para} sem pedido seu: {motivo}. Para desfazer: {desfazer}.");
                        evento = Some(evento.map_or(sem.clone(), |e| format!("{e} {}{}", sem[..1].to_uppercase(), &sem[1..])));
                        sem_pedir.push((rotulo_de, rotulo_para, motivo, desfazer));
                    }
                }
                if let Some(texto) = evento {
                    novidades.push(crate::geral::Evento {
                        quando_ms: crate::contas::donos::agora_ms(),
                        workspace: i.workspace.clone(),
                        aba: i.aba,
                        nome: String::new(),
                        tipo: "conta".into(),
                        texto,
                    });
                }
            }
            Err(e) => {
                // Trabalho em segundo plano pode durar dias: não reabrir a mesma
                // pergunta a cada rodada.
                let prazo = if e.motivo == "ocupada" && e.detalhe.contains("segundo plano") { 300.0 } else { 30.0 };
                esperas.insert(
                    chave_aba,
                    Espera { alvo: alvo.order_key.clone(), ate: t + prazo, motivo: e.motivo.clone(), detalhe: e.detalhe.clone() },
                );
                pendentes.push(refe(&e.motivo, &e.detalhe));
            }
        }
    }
    // Uma por rodada, a aba geral por último: cada uma sai do Claude e volta na mesma conversa.
    let gerais = crate::geral::gerais();
    let e_geral = |i: &abas::IaAba| gerais.iter().any(|g| g.workspace == i.workspace && g.aba == i.aba);
    let adiada = |i: &abas::IaAba| anterior.esperas.get(&historico::chave(&r, &i.workspace, i.aba)).filter(|e| e.alvo == REABERTURA && e.ate > t);
    let so_gerais = destravadas.iter().all(|i| e_geral(i));
    let mut reabriu = false;
    // As paradas na trava de créditos primeiro: a conversa não anda enquanto não reabre.
    let a_reabrir = travadas.iter().map(|i| (i, true)).chain(destravadas.iter().filter(|i| so_gerais || !e_geral(i)).map(|i| (i, false)));
    for (i, creditos) in a_reabrir {
        let chave_aba = historico::chave(&r, &i.workspace, i.aba);
        if let Some(e) = adiada(i) {
            esperas.insert(chave_aba, e.clone());
            continue;
        }
        let Some(a) = r.aba(&i.workspace, i.aba) else { continue };
        let agora_ms = crate::contas::donos::agora_ms();
        let fala = i.conversa.as_deref().and_then(sessoes::transcrito_claude).and_then(|c| sessoes::ultima_fala(&c));
        let ociosa = a.info.last_active != 0 && agora_ms.saturating_sub(a.info.last_active) >= OCIOSA_MS;
        if reabriu || alteradas.iter().any(|x| x["ws"] == json!(i.workspace) && x["aba"] == json!(i.aba)) {
            continue;
        }
        // A parada nos créditos não espera o cache vencer: a conversa já parou.
        if !creditos && !sobe(ociosa, fala.as_ref().map(sessoes::carimbo_ms), None, agora_ms) {
            continue;
        }
        let p = Pedido {
            ws: i.workspace.clone(),
            aba: i.aba,
            para: i.conta.clone(),
            conta: i.atual.clone(),
            por: if creditos { "reabertura sem a trava de créditos" } else { "reabertura sem o Remote Control" }.into(),
            reabrir: creditos,
            ..Default::default()
        };
        reabriu = true;
        // Reaberta ou recusada, não de novo por uma hora (`CACHE_MS`): uma que não ganhasse a trava não fica saindo e
        // voltando.
        let (motivo, detalhe) = match trocar::trocar(&p) {
            Ok(feito) => {
                alteradas.push(json!({ "ws": i.workspace, "aba": i.aba, "feito": feito }));
                (String::new(), String::new())
            }
            Err(e) => {
                pendentes.push(json!({ "ws": i.workspace, "aba": i.aba, "motivo": e.motivo, "detalhe": e.detalhe }));
                (e.motivo, e.detalhe)
            }
        };
        // A recusada nos créditos (ocupada, um diálogo na frente) tenta de novo em um minuto; reaberta, a parada passa
        // a ser de antes do processo e não conta mais.
        let espera = if creditos { 60.0 } else { CACHE_MS as f64 / 1000.0 };
        esperas.insert(chave_aba, Espera { alvo: REABERTURA.into(), ate: t + espera, motivo, detalhe });
    }
    // As que seguem numa conta desligada por inteiro depois desta rodada (sem conta ligada com folga para onde ir, ou
    // ainda sem poder trocar): o aviso fica no rodapé enquanto elas estiverem nela, e a aba geral sabe de cada uma
    // quando ela entra no conjunto.
    let saiu = |i: &abas::IaAba| alteradas.iter().any(|x| x["ws"] == json!(i.workspace) && x["aba"] == json!(i.aba));
    let presas: Vec<(&abas::IaAba, (String, String))> = seguidoras
        .iter()
        .map(|s| &s.ia)
        .filter(|&i| !saiu(i))
        .filter_map(|i| {
            let c = i.atual.as_deref().and_then(|k| contas::achar(&contas, k)).filter(|&c| !usavel(c))?;
            Some((i, (format!("{}#{}", i.workspace, i.aba), trocar::rotulo_em(&contas, &c.order_key))))
        })
        .collect();
    let rotulos: Vec<(String, String)> = presas.iter().map(|(_, r)| r.clone()).collect();
    // Havendo conta ligada com folga, o aviso diz o que segura cada uma (a recusa desta rodada ou a espera de antes) e
    // para onde o Keep a leva, em vez de "assim que houver uma" (pedido de 10/12/2026: o aviso só diz a verdade).
    let para = alvo.map(|c| trocar::rotulo_em(&contas, &c.order_key));
    let bloqueio = |i: &abas::IaAba| {
        let daqui = pendentes.iter().find(|p| p["ws"] == json!(i.workspace) && p["aba"] == json!(i.aba)).and_then(|p| p["detalhe"].as_str());
        daqui.or_else(|| esperas.get(&historico::chave(&r, &i.workspace, i.aba)).map(|e| e.detalhe.as_str())).map(bloqueio_curto)
    };
    let porques: Vec<Option<String>> = presas.iter().map(|(i, _)| bloqueio(i)).collect();
    let texto = texto_das_presas(&rotulos, para.as_deref(), &porques);
    let (mut presas_agora, novas) = episodio_das_presas(anterior.presas.as_ref(), &rotulos, texto, t);
    for n in novas {
        let (i, (_, conta)) = &presas[n];
        let porque = porques[n].as_ref().map(|p| format!(" ({p})")).unwrap_or_default();
        novidades.push(crate::geral::Evento {
            quando_ms: crate::contas::donos::agora_ms(),
            workspace: i.workspace.clone(),
            aba: i.aba,
            nome: String::new(),
            tipo: "conta".into(),
            texto: match &para {
                Some(p) => format!("segue na {conta}, desligada no rodapé{porque}: o Keep a leva para a {p} assim que ela puder trocar."),
                None => format!(
                    "segue na {conta}, desligada no rodapé: sai sozinha para uma conta ligada com folga assim que houver uma e \
                     ela puder trocar."
                ),
            },
        });
    }
    if !novidades.is_empty() {
        crate::geral::anotar(&novidades);
    }
    let aviso = if sem_pedir.is_empty() {
        anterior.aviso.clone().filter(|a| a.ate > t)
    } else {
        Some(Aviso { texto: texto_do_aviso(&sem_pedir), ate: t + AVISO_POR })
    };
    let mostrado = juntar(presas_agora.as_mut().map(|p| &mut p.aviso), aviso.as_ref());
    let novo = Registro {
        limites: bloqueios,
        esperas,
        alvo: alvo.map(|c| c.order_key.clone()),
        aviso: aviso.clone(),
        culpas,
        presas: presas_agora,
    };
    if let Ok(texto) = serde_json::to_vec_pretty(&novo) {
        let tmp = arquivo().with_extension("json.tmp");
        if std::fs::write(&tmp, texto).is_ok() {
            let _ = std::fs::rename(&tmp, arquivo());
        }
    }
    let _ = trava.unlock();
    com_aviso(
        json!({
            "ok": true,
            "estado": "feito",
            "alvo": alvo.map(|c| c.order_key.clone()),
            "alteradas": alteradas,
            "pendentes": pendentes,
        }),
        mostrado.as_ref(),
    )
}

/// O episódio das abas numa conta desligada depois de uma rodada (`presas`: a aba e a conta, na ordem das abas): o
/// mesmo de antes enquanto o conjunto não muda (o "x" do rodapé segue valendo), outro quando muda, nenhum sem elas. Diz
/// também quais entraram agora (os índices em `presas`), para a aba geral saber delas.
fn episodio_das_presas(antes: Option<&Presas>, presas: &[(String, String)], texto: String, t: f64) -> (Option<Presas>, Vec<usize>) {
    let chaves: Vec<String> = presas.iter().map(|(aba, conta)| format!("{aba}@{conta}")).collect();
    if chaves.is_empty() {
        return (None, Vec::new());
    }
    // O mesmo episódio diz o bloqueio de agora.
    if let Some(p) = antes.filter(|p| p.chaves == chaves) {
        let mut p = p.clone();
        p.aviso.texto = texto;
        return (Some(p), Vec::new());
    }
    let novas = (0..chaves.len()).filter(|&n| antes.is_none_or(|p| !p.chaves.contains(&chaves[n]))).collect();
    (Some(Presas { chaves, aviso: Aviso { texto, ate: t + AVISO_POR } }), novas)
}

/// O aviso na resposta: o texto e `aviso_ate`, quando ele deixa de valer. Cada troca sem pedido faz um aviso com outro
/// `aviso_ate`, e é por ele que os apps lembram o aviso que a pessoa dispensou no "x" do rodapé: o mesmo fica fora
/// nas rodadas seguintes, e o de uma troca nova aparece.
fn com_aviso(mut resposta: Value, aviso: Option<&Aviso>) -> Value {
    resposta["aviso"] = json!(aviso.map(|a| &a.texto));
    resposta["aviso_ate"] = json!(aviso.map(|a| a.ate));
    resposta
}

/// `keep ia sincronizar`.
pub fn cli() -> i32 {
    crate::cli::responde(rodada())
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::abas::testes::linha;
    use crate::contas::Motor;

    #[test]
    fn a_troca_sem_pedido_diz_o_motivo_e_como_desfazer() {
        let mudou = contas::mudancas::Vista { texto: String::new(), mudou_ms: 1_795_000_000_000, por: "arquivo editado por fora".into() };
        // O teto da semanal: com a mudança da fila, de onde ela veio.
        let (motivo, desfazer) = sem_pedido("IA·1", "IA·3", Some(75.0), false, Some(&mudou)).unwrap();
        assert!(motivo.starts_with("a IA·1 passou do teto de 75% da semana que a fila de prioridade dá a ela (a fila de prioridade mudou por último: arquivo editado por fora, em "), "{motivo}");
        assert!(desfazer.starts_with("tire ou suba o teto7d da IA·1"), "{desfazer}");
        assert!(sem_pedido("IA·1", "IA·3", Some(75.0), false, None).unwrap().0.ends_with("dá a ela"), "sem mudança recente, só o teto");
        // A fila reordenada: a aba sobe para a nova primeira.
        let (motivo, desfazer) = sem_pedido("IA·2", "IA·1", None, true, Some(&mudou)).unwrap();
        assert!(motivo.starts_with("a fila de prioridade foi reordenada (arquivo editado por fora, em ") && motivo.ends_with("e a IA·1 ficou à frente da IA·2"), "{motivo}");
        assert!(desfazer.starts_with("suba a IA·2 de volta pelas setas do rodapé"), "{desfazer}");
        // A volta à primeira conta depois de um limite, sem a fila mudar, e a troca de quem está no limite: as de sempre.
        assert_eq!(sem_pedido("IA·2", "IA·1", None, true, None), None);
        assert_eq!(sem_pedido("IA·1", "IA·2", None, false, Some(&mudou)), None);
        // Várias abas da mesma troca, numa frase só.
        let t = |de: &str| (de.to_string(), "IA·3".to_string(), "m".to_string(), "d".to_string());
        assert_eq!(
            texto_do_aviso(&[t("IA·1"), t("IA·1"), t("IA·2")]),
            "2 abas saíram da IA·1 para a IA·3 sem pedido seu: m. Para desfazer: d. 1 aba saiu da IA·2 para a IA·3 sem pedido seu: m. Para desfazer: d."
        );
    }

    #[test]
    fn a_parada_nos_creditos_e_desta_abertura_do_processo() {
        let fala = |erro: &str, quando: &str| json!({ "type": "assistant", "apiError": erro, "timestamp": quando });
        let parada = fala("consent_unanswered", "2026-12-03T01:15:38.999Z");
        let quando = sessoes::carimbo_ms(&parada);
        assert!(quando > 0);
        // O processo que parou: reabre. O que nasceu depois da parada (já reaberto): não de novo.
        assert!(parou_na_trava_de_creditos(Some(&parada), quando - 1));
        assert!(!parou_na_trava_de_creditos(Some(&parada), quando + 1));
        assert!(parou_na_trava_de_creditos(Some(&fala("model_requires_usage_credits", "2026-12-03T01:15:38.999Z")), 1));
        // Outra parada, fala sem carimbo, nenhuma fala.
        assert!(!parou_na_trava_de_creditos(Some(&json!({ "type": "assistant", "error": "rate_limit", "timestamp": "2026-12-03T01:15:38.999Z" })), 1));
        assert!(!parou_na_trava_de_creditos(Some(&json!({ "type": "assistant", "apiError": "consent_unanswered" })), 0));
        assert!(!parou_na_trava_de_creditos(None, 0));
    }

    #[test]
    fn a_aba_que_fica_numa_conta_desligada_e_avisada_enquanto_estiver_nela() {
        let t = 1_900_000_000.0;
        let presas = |abas: &[(&str, &str)]| abas.iter().map(|(a, c)| (a.to_string(), c.to_string())).collect::<Vec<_>>();
        // 05/12/2026: três abas do Codex na IA·3 desligada, sem conta ligada com folga para onde ir.
        let tres = presas(&[("Clinica#30", "IA·3"), ("Clinica#31", "IA·3"), ("Clinica#32", "IA·3")]);
        let episodio_das_presas = |antes: Option<&Presas>, p: &[(String, String)], t: f64| {
            super::episodio_das_presas(antes, p, texto_das_presas(p, None, &[]), t)
        };
        let (p, novas) = episodio_das_presas(None, &tres, t);
        let p = p.expect("o aviso");
        assert_eq!(novas, [0, 1, 2], "a aba geral sabe de cada uma");
        assert_eq!(
            p.aviso.texto,
            "3 abas seguem na IA·3, desligada no rodapé (Clinica#30, Clinica#31, Clinica#32): saem sozinhas para uma conta \
             ligada com folga assim que houver uma e cada uma puder trocar. Para tirá-las antes, ligue outra conta ou feche as abas."
        );
        // As mesmas na rodada seguinte: o mesmo episódio, também depois da hora (o aviso fica enquanto elas ficam), e
        // nada de novo para a aba geral.
        let (mesmo, novas) = episodio_das_presas(Some(&p), &tres, t + 2.0 * AVISO_POR);
        assert_eq!((mesmo.map(|m| m.aviso.ate), novas.len()), (Some(p.aviso.ate), 0));
        // Uma saiu: outro episódio, sem novidade.
        let duas = presas(&[("Clinica#30", "IA·3"), ("Clinica#32", "IA·3")]);
        let (outro, novas) = episodio_das_presas(Some(&p), &duas, t + 60.0);
        assert!(outro.as_ref().is_some_and(|o| o.aviso.ate != p.aviso.ate) && novas.is_empty());
        // Uma entrou: só ela é novidade.
        let mais = presas(&[("Clinica#30", "IA·3"), ("Keep#2", "IA·1"), ("Clinica#32", "IA·3")]);
        assert_eq!(episodio_das_presas(outro.as_ref(), &mais, t + 120.0).1, [1]);
        // Nenhuma: o aviso sai.
        assert!(episodio_das_presas(Some(&p), &[], t).0.is_none());
        assert_eq!(
            texto_das_presas(&presas(&[("W#1", "IA·1")]), None, &[]),
            "A aba W#1 segue na IA·1, desligada no rodapé: sai sozinha para uma conta ligada com folga assim que houver uma \
             e ela puder trocar. Para tirá-la antes, ligue outra conta ou feche a aba."
        );
        // Com uma conta ligada com folga para onde ir (pedido de 10/12/2026: o aviso só diz a verdade): o que segura
        // cada uma e para onde o Keep a leva, sem "assim que houver uma" nem "ligue outra conta".
        assert_eq!(
            texto_das_presas(&presas(&[("W#1", "IA·1")]), Some("IA·2"), &[Some("trabalhando".into())]),
            "A aba W#1 (trabalhando) segue na IA·1, desligada no rodapé: o Keep a leva para a IA·2 assim que ela puder trocar."
        );
        assert_eq!(
            texto_das_presas(&presas(&[("W#1", "IA·3"), ("W#2", "IA·3")]), Some("IA·2"), &[None, Some(bloqueio_curto("A aba está com uma pergunta aberta."))]),
            "2 abas seguem na IA·3, desligada no rodapé: W#1, W#2 (com uma pergunta aberta). O Keep leva cada uma para a IA·2 \
             assim que ela puder trocar."
        );
        assert_eq!(
            bloqueio_curto("Há texto digitado na caixa da aba; apague-o antes de trocar."),
            "há texto digitado na caixa da aba; apague-o antes de trocar"
        );
        // O mesmo episódio diz o bloqueio de agora, sem mudar o episódio (o "x" segue valendo).
        let (agora, _) = super::episodio_das_presas(Some(&p), &tres, "outro".into(), t + 60.0);
        assert_eq!(agora.map(|a| (a.aviso.texto, a.aviso.ate)), Some(("outro".to_string(), p.aviso.ate)));
        // Junto do aviso das trocas sem pedido: o das presas primeiro, e o episódio é o mais novo.
        let troca = Aviso { texto: "1 aba saiu.".into(), ate: t + AVISO_POR + 10.0 };
        let mut das_presas = p.aviso.clone();
        let j = juntar(Some(&mut das_presas), Some(&troca)).unwrap();
        assert!(j.texto.starts_with("3 abas seguem") && j.texto.ends_with(" 1 aba saiu.") && j.ate == troca.ate, "{j:?}");
        // O das trocas sai depois de uma hora, e o das presas fica no mesmo episódio: o "x" dado no aviso junto segue
        // valendo até o conjunto das presas mudar.
        assert_eq!(juntar(Some(&mut das_presas), None).map(|a| a.ate), Some(j.ate));
        assert_eq!(juntar(None, Some(&troca)).map(|a| a.texto), Some("1 aba saiu.".into()));
    }

    /// Uma conta da fila, para os testes: a chave, o motor e a semanal medida há um minuto (`None`: sem medição).
    fn da_fila(chave: &str, motor: Motor, semanal: Option<f64>, t: f64) -> (Conta, Option<uso::Linha>) {
        let mut l = linha(motor, chave, &[("7d", t + 86_400.0)]);
        l.account.order_key = chave.into();
        l.measured_at = Some(t - 60.0);
        match semanal {
            Some(pct) => l.reading.as_mut().unwrap().windows[0].percent = pct,
            None => l.reading = None,
        }
        (l.account.clone(), Some(l))
    }

    /// O destino, como a rodada o pede: a primeira do Claude com folga para o modelo, e o GPT por último.
    fn destino_na_fila(fila: &[(Conta, Option<uso::Linha>)], fable: bool, reservada_atual: bool, sai: bool, t: f64) -> Option<String> {
        destino_com_reserva(fila, &[], fable, reservada_atual, sai, t)
    }

    /// O mesmo, com as contas (a chave) na reserva de ritmo.
    fn destino_com_reserva(
        fila: &[(Conta, Option<uso::Linha>)], reserva: &[&str], fable: bool, reservada_atual: bool, sai: bool, t: f64,
    ) -> Option<String> {
        let folga = |c: &Conta, f: bool| {
            let medida = fila.iter().find(|(x, _)| x.key == c.key).and_then(|(_, l)| l.as_ref());
            folga_da_conta(c, medida, None, || true, f, t)
        };
        let lista: Vec<Conta> = fila.iter().map(|(c, _)| c.clone()).collect();
        let primeira = |motor: Motor, f: bool, dentro: bool| {
            crate::contas::para_conversa_em_curso(&lista)
                .find(|c| c.engine == motor && folga(c, f) == uso::Folga::Tem && (dentro || !reserva.contains(&c.key.as_str())))
        };
        destino(
            fable,
            reservada_atual,
            sai,
            &|f| primeira(Motor::Claude, f, false),
            &|f| primeira(Motor::Claude, f, true),
            &|| primeira(Motor::Codex, false, false),
        )
        .map(|c| c.order_key.clone())
    }

    #[test]
    fn a_aba_que_sai_da_conta_nunca_vai_ao_claude_pro() {
        // 18/12/2026: o Pro só recebe aba nova; a parada no limite não continua nele, e a que saiu dele não volta.
        let t = 1_000_000.0;
        let mut pro = da_fila("claude:ana", Motor::Claude, Some(10.0), t);
        pro.0.plan = Some("Pro".into());
        let max = da_fila("claude:bia", Motor::Claude, Some(10.0), t);
        assert_eq!(destino_na_fila(&[pro.clone(), max], false, false, true, t).as_deref(), Some("claude:bia"));
        assert_eq!(destino_na_fila(&[pro.clone()], false, false, false, t), None);
        let gpt = da_fila("gpt:principal", Motor::Codex, Some(10.0), t);
        assert_eq!(destino_na_fila(&[pro, gpt], false, false, true, t).as_deref(), Some("gpt:principal"));
    }

    #[test]
    fn a_aba_que_precisa_sair_vai_a_uma_ligada_na_reserva_antes_do_gpt() {
        // 09/12/2026: a galaxy-provas#3 "seguia na IA·3, desligada" com a IA·2 ligada em 70%, só que na reserva de ritmo.
        let t = 1_900_000_000.0;
        let mut desligada = da_fila("claude:c", Motor::Claude, Some(10.0), t);
        desligada.0.off = true;
        let fila = vec![
            da_fila("gpt:principal", Motor::Codex, Some(5.0), t),
            da_fila("claude:a", Motor::Claude, Some(99.0), t),
            da_fila("claude:b", Motor::Claude, Some(70.0), t),
            desligada,
        ];
        assert_eq!(destino_com_reserva(&fila, &["claude:b"], false, true, true, t).as_deref(), Some("claude:b"));
        assert_eq!(destino_com_reserva(&fila, &["claude:b"], false, false, false, t), None, "a que pode ficar não vai à reserva");
        assert_eq!(destino_com_reserva(&fila[..2], &[], false, true, true, t).as_deref(), Some("gpt:principal"));
    }

    #[test]
    fn o_destino_e_a_primeira_conta_com_folga_e_o_gpt_so_no_fim() {
        let t = 1_900_000_000.0;
        // 05/12/2026: a IA·2 (dividida com outra pessoa, teto de 70%) passou do teto; a IA·1 lida em 99% e a IA·3 em 100% já
        // recusavam a semana. A aba ficava na IA·1 ou na IA·3 ("refúgio, mesmo no limite"): agora fica onde está.
        let mut dividida = da_fila("claude:dividida", Motor::Claude, Some(70.0), t);
        dividida.0.weekly_cap = Some(70.0);
        dividida.1.as_mut().unwrap().account.weekly_cap = Some(70.0);
        let incidente = vec![
            da_fila("claude:primeira", Motor::Claude, Some(99.0), t),
            dividida.clone(),
            da_fila("claude:terceira", Motor::Claude, Some(100.0), t),
        ];
        assert_eq!(destino_na_fila(&incidente, false, true, true, t), None, "nenhuma com folga: a aba fica na conta dela");
        // Com uma conta com folga mais abaixo na fila, desce até ela, pulando as cheias e a acima do teto.
        let mut com_folga = incidente.clone();
        com_folga.push(da_fila("claude:quarta", Motor::Claude, Some(40.0), t));
        assert_eq!(destino_na_fila(&com_folga, false, true, true, t).as_deref(), Some("claude:quarta"));
        // A fila manda: com duas com folga, a primeira.
        let duas = vec![da_fila("claude:b", Motor::Claude, Some(10.0), t), da_fila("claude:a", Motor::Claude, Some(5.0), t)];
        assert_eq!(destino_na_fila(&duas, false, false, true, t).as_deref(), Some("claude:b"));

        // O GPT ligado e com folga só depois de todas do Claude, mesmo na frente da fila.
        let gpt = da_fila("gpt:principal", Motor::Codex, Some(5.0), t);
        let gpt_na_frente = |resto: &[(Conta, Option<uso::Linha>)]| [vec![gpt.clone()], resto.to_vec()].concat();
        assert_eq!(destino_na_fila(&gpt_na_frente(&com_folga), false, true, true, t).as_deref(), Some("claude:quarta"));
        assert_eq!(destino_na_fila(&gpt_na_frente(&incidente), false, true, true, t).as_deref(), Some("gpt:principal"));
        // ...e só para a aba que precisa sair: a que pode ficar não sobe para ele.
        assert_eq!(destino_na_fila(&gpt_na_frente(&incidente), false, false, false, t), None);
        // O GPT desligado, ou no limite, não entra.
        let mut desligado = gpt.clone();
        desligado.0.off = true;
        assert_eq!(destino_na_fila(&[incidente.clone(), vec![desligado]].concat(), false, true, true, t), None);
        let cheio = da_fila("gpt:principal", Motor::Codex, Some(100.0), t);
        assert_eq!(destino_na_fila(&[incidente.clone(), vec![cheio]].concat(), false, true, true, t), None);

        // A conta desligada pela chavinha não é destino, por mais folga que tenha; a do Fable vale para o Fable.
        let mut so_fable = da_fila("claude:so-fable", Motor::Claude, Some(1.0), t);
        so_fable.0.off = true;
        so_fable.1.as_mut().unwrap().account.off = true;
        let fila = vec![so_fable.clone(), da_fila("claude:geral", Motor::Claude, Some(30.0), t)];
        assert_eq!(destino_na_fila(&fila, false, true, true, t).as_deref(), Some("claude:geral"));
        assert_eq!(destino_na_fila(&fila, true, true, true, t).as_deref(), Some("claude:so-fable"));
        // Fora do Fable, nunca sozinha para uma conta só com o Fable.
        assert_eq!(destino_na_fila(&[so_fable.clone()], false, true, true, t), None);

        // Sem medição, ou com ela velha (o 429 do serviço), a conta não é destino.
        let mut velha = da_fila("claude:velha", Motor::Claude, Some(5.0), t);
        velha.1.as_mut().unwrap().measured_at = Some(t - 3600.0);
        let sem_medicao = da_fila("claude:nova", Motor::Claude, None, t);
        assert_eq!(destino_na_fila(&[velha.clone(), sem_medicao.clone()], false, true, true, t), None);
        assert_eq!(destino_na_fila(&[velha, sem_medicao, duas[0].clone()], false, true, true, t).as_deref(), Some("claude:b"));
    }

    #[test]
    fn a_conversa_no_fable_segue_a_barra_do_fable() {
        let t = 1_900_000_000.0;
        let com_fable = |chave: &str, fable_pct: f64| {
            let (c, mut l) = da_fila(chave, Motor::Claude, Some(10.0), t);
            l.as_mut().unwrap().reading.as_mut().unwrap().windows.push(uso::Janela {
                label: "Fable".into(),
                title: String::new(),
                percent: fable_pct,
                resets_at: Some(t + 86_400.0),
            });
            (c, l)
        };
        let fila = vec![com_fable("claude:ana", 100.0), com_fable("claude:bia", 20.0)];
        // A barra do Fable cheia tira a conta do Fable, e só dele.
        assert_eq!(destino_na_fila(&fila, true, false, true, t).as_deref(), Some("claude:bia"));
        assert_eq!(destino_na_fila(&fila, false, false, true, t).as_deref(), Some("claude:ana"));
        // Sem conta com o Fable com folga: na conta reservada, a das outras famílias (o modelo acompanha a conta); fora
        // dela, fica.
        let sem_fable = vec![com_fable("claude:ana", 100.0), com_fable("claude:bia", 99.0)];
        assert_eq!(destino_na_fila(&sem_fable, true, true, true, t).as_deref(), Some("claude:ana"));
        assert_eq!(destino_na_fila(&sem_fable, true, false, true, t), None);
    }

    #[test]
    fn a_conta_que_parou_uma_aba_ha_pouco_nao_e_destino_ate_a_medicao_seguinte() {
        let t = 1_900_000_000.0;
        let (c, l) = da_fila("claude:ana", Motor::Claude, Some(10.0), t);
        let l = l.unwrap();
        let bloqueio = Bloqueio { em: t - 30.0, ate: t + 270.0, marca: "m".into() };
        assert_eq!(folga_da_conta(&c, Some(&l), Some(&bloqueio), || true, false, t), uso::Folga::Cheia, "medida antes da parada");
        let mut depois = l.clone();
        depois.measured_at = Some(t - 10.0);
        assert_eq!(folga_da_conta(&c, Some(&depois), Some(&bloqueio), || true, false, t), uso::Folga::Tem, "medida depois");
        assert_eq!(folga_da_conta(&c, Some(&l), None, || false, false, t), uso::Folga::Cheia, "sem login lido");
        let mut nao_roda = c.clone();
        nao_roda.roda = false;
        assert_eq!(folga_da_conta(&nao_roda, Some(&l), None, || true, false, t), uso::Folga::Cheia);
        assert_eq!(folga_da_conta(&c, None, None, || true, false, t), uso::Folga::Desconhecida, "sem medição");
    }

    #[test]
    fn a_aba_so_sobe_na_fila_com_o_cache_vencido_ou_a_fila_recem_reordenada() {
        let agora = 10 * CACHE_MS;
        let ha = |ms: u64| Some(agora - ms);
        // A conversa falou há pouco: fica, até o cache vencer.
        assert!(!sobe(true, ha(10 * 60_000), None, agora));
        assert!(sobe(true, ha(CACHE_MS), None, agora));
        // Sem conversa, nada a reler.
        assert!(sobe(true, None, None, agora));
        // A pessoa reordenou a fila há pouco: vale já; a reordenação velha não explica mais nada.
        assert!(sobe(true, ha(10 * 60_000), ha(5 * 60_000), agora));
        assert!(!sobe(true, ha(10 * 60_000), ha(CACHE_MS), agora));
        // Em uso, nunca.
        assert!(!sobe(false, ha(2 * CACHE_MS), ha(60_000), agora) && !sobe(false, None, None, agora));
    }

    #[test]
    fn o_transcrito_cala_a_tela_so_quando_a_conversa_nao_esta_parada() {
        let fala = |erro: Option<&str>, texto: &str, cota: Option<&str>| {
            let mut v = json!({ "type": "assistant", "uuid": "u", "timestamp": "2026-11-04T18:00:00Z",
                "message": { "content": [{ "type": "text", "text": texto }] } });
            if let Some(e) = erro {
                v["error"] = json!(e);
            }
            if let Some(tipo) = cota {
                v["quotaLimits"] = json!({ "status": "rejected", "resetsAt": 1_793_833_200, "rateLimitType": tipo });
            }
            v
        };
        let abriu = sessoes::carimbo_ms(&json!({ "timestamp": "2026-11-04T17:00:00Z" }));
        let diz = |v: &Value| o_que_a_fala_diz(Some(v), abriu).map(|p| p.map(|p| p.janela));
        // Parada no limite da conta: o transcrito diz.
        assert_eq!(diz(&fala(Some("rate_limit"), "x", Some("five_hour"))), Some(Some(Some("five_hour".into()))));
        assert_eq!(diz(&fala(Some("rate_limit"), "You've hit your weekly limit · resets 8pm", None)), Some(Some(None)));
        // A conversa não está parada no limite: a tela não conta.
        assert_eq!(diz(&fala(None, "Feito.", None)), Some(None));
        assert_eq!(diz(&fala(Some("server_error"), "API Error: Connection error.", None)), Some(None));
        let depois = sessoes::carimbo_ms(&json!({ "timestamp": "2026-11-04T19:00:00Z" }));
        assert_eq!(o_que_a_fala_diz(Some(&fala(Some("rate_limit"), "x", Some("five_hour"))), depois), Some(None), "de outra abertura");
        // Parada num limite que o transcrito não diz se é da conta: a tela decide, como antes.
        assert_eq!(diz(&fala(Some("rate_limit"), "You've hit your limit · resets 5pm", None)), None);
        assert_eq!(diz(&fala(Some("rate_limit"), "Usage limit reached · resets 5pm", None)), None);
        assert_eq!(diz(&fala(Some("rate_limit"), "You've hit your Opus limit · resets 8pm", Some("seven_day_opus"))), None);
        // Sem fala, ou a parada sem carimbo (não se sabe de que abertura): a tela decide.
        assert_eq!(o_que_a_fala_diz(None, abriu), None);
        let mut sem_carimbo = fala(Some("rate_limit"), "x", Some("five_hour"));
        sem_carimbo.as_object_mut().unwrap().remove("timestamp");
        assert_eq!(o_que_a_fala_diz(Some(&sem_carimbo), abriu), None);
    }

    #[test]
    fn a_culpa_e_da_conta_que_parou() {
        let linhas = vec![
            linha(Motor::Claude, "claude:ana", &[("5h", 1_900_000_000.0)]),
            linha(Motor::Claude, "claude:bia", &[("5h", 1_900_003_600.0)]),
        ];
        let parada = |recomeca: Option<f64>, quando_ms: u64| sessoes::ParadaNoLimite {
            uuid: "u".into(),
            quando_ms,
            janela: Some("five_hour".into()),
            recomeca,
            da_conta: true,
            dito: None,
        };
        const ANTES: f64 = 1_700_000_000.0; // antes de todos os recomeços
        const DA_ANA: Option<f64> = Some(1_900_000_060.0);
        // A aba está na Bia; a conta dela vale no Claude desde 50_000 ms.
        let culpa = |p: sessoes::ParadaNoLimite, vale_em: Option<u64>, agora: f64| {
            conta_que_parou(&p, &linhas, Some("claude:bia"), vale_em, agora)
        };
        // Depois que a conta da aba vale, a parada é dela, diga o recomeço o que disser.
        assert_eq!(culpa(parada(DA_ANA, 90_000), Some(50_000), ANTES).as_deref(), Some("claude:bia"));
        assert_eq!(culpa(parada(None, 50_000), Some(50_000), ANTES).as_deref(), Some("claude:bia"));
        // Logo depois da troca: o recomeço dito casa com o medido de uma conta, e é ela.
        assert_eq!(culpa(parada(DA_ANA, 10_000), Some(50_000), ANTES).as_deref(), Some("claude:ana"));
        // ...e sem casar, nenhuma: o pedido pode ter saído pela conta de antes.
        assert_eq!(culpa(parada(None, 49_999), Some(50_000), ANTES), None);
        assert_eq!(culpa(parada(Some(1_800_000_000.0), 10_000), Some(50_000), ANTES), None);
        // Sem armazém de aba (a conta muda com o login global): o recomeço, senão a da aba.
        assert_eq!(culpa(parada(DA_ANA, 90_000), None, ANTES).as_deref(), Some("claude:ana"));
        assert_eq!(culpa(parada(None, 90_000), None, ANTES).as_deref(), Some("claude:bia"));
        // A janela recusada já recomeçou: a parada acabou, de nenhuma.
        assert_eq!(culpa(parada(DA_ANA, 90_000), None, 1_900_000_060.0), None);
        assert_eq!(culpa(parada(DA_ANA, 90_000), Some(50_000), 1_900_000_061.0), None);
        assert_eq!(culpa(parada(DA_ANA, 90_000), None, 1_900_000_059.0).as_deref(), Some("claude:ana"));
    }
}
