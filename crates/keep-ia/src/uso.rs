//! O consumo de cada conta: medido nos endpoints que o Claude Code e o Codex
//! usam, guardado sem token, com a cadência e as pausas que os serviços
//! pedem. Ver `docs/ia.md` ("Consumo").
//!
//! As regras são as do rodapé do app do macOS, que vieram do painel de uso:
//! cinco minutos entre leituras de uma conta; "Medir agora" no
//! máximo a cada 15 s; um 429 espera o `Retry-After` (pelo menos um minuto,
//! dez sem ele) e nem o clique pula essa espera; sem rede, tenta de novo em
//! um minuto. Token vencido não é renovado daqui — quem renova é a
//! ferramenta dona do login, ao usar.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use chrono::{Datelike, Local, TimeZone};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::cli::{Args, responde};
use crate::contas::{self, Conta, Motor, Token};
use crate::{caminhos, programas, rede};

const PERIODO: f64 = 300.0;
/// A reserva de ritmo do Claude (docs/ia.md, `contas::tempo_1pct`) na escolha de conta, na troca, na fila, no
/// `keep nova` e no `keep ia uso`: desligada, nenhuma conta fica na reserva, como com o tempo de 1% em zero. O
/// `.ordem`, o `keep ia ordem tempo-1pct` e a conta dela seguem como estão.
/// Desligado a pedido em 13/12; religar aqui.
const RESERVA_DE_RITMO: bool = false;

#[cfg(test)]
thread_local! {
    /// Os testes da conta da reserva a ligam só no seu fio (`testes::liga_a_reserva`), para quando ela voltar.
    static RESERVA_NO_TESTE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn reserva_ligada() -> bool {
    #[cfg(test)]
    if RESERVA_NO_TESTE.with(std::cell::Cell::get) {
        return true;
    }
    RESERVA_DE_RITMO
}
const ENTRE_CLIQUES: f64 = 15.0;
/// Quanto o "Medir agora" espera a rodada de outro processo terminar: o app do Mac dá 60 s à resposta inteira.
const ESPERA_DO_CLIQUE: Duration = Duration::from_secs(30);

/// Uma janela de consumo: uma barra no rodapé.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Janela {
    /// O nome curto ("5h", "7d", "Fable").
    pub label: String,
    /// O nome longo ("Sessão (5h)").
    pub title: String,
    /// Gasto, de 0 a 100.
    pub percent: f64,
    /// Quando recomeça, em segundos unix.
    pub resets_at: Option<f64>,
}

/// Tudo o que uma resposta diz de uma conta.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Leitura {
    pub windows: Vec<Janela>,
    /// O serviço diz que a conta está no limite, pelas janelas gerais.
    pub limit_reached: bool,
}

/// O que se guarda de cada conta entre uma medição e outra.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
struct Registro {
    reading: Option<Leitura>,
    measured_at: Option<f64>,
    problem: Option<String>,
    /// Até quando esperar antes de perguntar de novo, e se nem um clique
    /// passa por cima (o 429 do serviço).
    pausa_ate: Option<f64>,
    #[serde(default)]
    pausa_firme: bool,
    /// A recusa do serviço que uma conversa da conta gravou (`marcar_recusa`): a janela ("5h", "7d") e quando ela
    /// recomeça. Vale sobre a leitura até lá, e a medição não a desfaz.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    recusa: Option<(String, f64)>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Cache {
    #[serde(default)]
    contas: BTreeMap<String, Registro>,
    #[serde(default)]
    ultimo_clique: f64,
    /// Quando o celular pediu (`keep ia uso --cache --reler`) que o Mac releia os logins: o app do Mac, que vê o
    /// arquivo mudar, mede na hora, na sessão dele, a única em que o Chaveiro destrancado se lê.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reler_pedido: Option<f64>,
}

/// Uma linha do rodapé: a conta e o que ela disse por último. Os nomes são os
/// do app do macOS (`AccountUsage`).
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Linha {
    pub account: Conta,
    pub reading: Option<Leitura>,
    pub measured_at: Option<f64>,
    pub problem: Option<String>,
}

impl Linha {
    /// Se a conta pode receber trabalho agora: nada errado com o login, e
    /// não está no limite (só 100% da janela de 5 h ou da semanal tira a
    /// conta da fila, ou o teto da semanal que a ordem der a ela). Sem
    /// medição, ganha o benefício da dúvida.
    pub fn disponivel(&self) -> bool {
        self.disponivel_em(agora())
    }

    /// Se a semanal passou do teto que a ordem dá à conta (`teto7d=80`): o
    /// resto da semana fica para quem divide a conta, e para o Keep ela
    /// está cheia. Como nos 100%, a medição de antes do recomeço não vale.
    pub fn reservada_em(&self, agora: f64) -> bool {
        self.reservada_para(agora, false)
    }

    /// O mesmo para uma conversa no Fable (`fable`) ou fora dele: para cada uma vale a sua chavinha da conta, a do
    /// Fable ou a geral (pedido de 02/12/2026).
    pub fn reservada_para(&self, agora: f64, fable: bool) -> bool {
        // Desligada pela chavinha: cheia para o Keep, medida como sempre.
        !self.usavel(Some(fable)) || self.acima_do_teto(agora)
    }

    /// A regra única das chavinhas do rodapé (pedido de 05/12/2026: "mesmo com a IA3 desligada ela estava sendo
    /// usada"): se uma conversa pode estar nesta conta. Todo caminho que põe uma conversa numa conta, ou a deixa nela,
    /// pergunta aqui: a escolha pela ordem, a troca (o menu, `--para=`, a sincronização, o login que a esperava), a
    /// subida numa aba (`KEEP_IA_ESCOLHA`, o armazém da aba, o login global, o `codex` digitado), a restauração e o
    /// acordar. `fable`: a conversa está no Fable (`Some(true)`) ou fora dele (`Some(false)`), e vale a chavinha do
    /// modelo; `None`, o modelo acompanha a conta (a escolha da pessoa, a aba presa nela, a que volta para ela), e
    /// basta uma das duas ligada, a do Fable só numa conta do Claude com a barra dele (sem ela, o serviço não lhe dá o
    /// Fable e o rodapé não mostra a chavinha). O GPT não tem Fable: só a geral.
    pub fn usavel(&self, fable: Option<bool>) -> bool {
        usavel_com(&self.account, self.reading.as_ref(), fable)
    }

    /// Só o teto da semanal (`teto7d=80`), sem as chavinhas: vale para qualquer modelo, porque a semanal é uma só.
    pub fn acima_do_teto(&self, agora: f64) -> bool {
        let (Some(teto), Some(l)) = (self.account.weekly_cap, &self.reading) else { return false };
        l.windows.iter().any(|j| j.label == "7d" && j.percent >= teto && j.resets_at.is_none_or(|r| r > agora))
    }

    /// O mesmo, num instante: uma janela cheia cujo recomeço já passou não
    /// conta mais (a medição é de antes dele), e o "no limite" de uma leitura
    /// com mais de 20 min também não.
    pub fn disponivel_em(&self, agora: f64) -> bool {
        self.disponivel_para(agora, false)
    }

    /// O mesmo para uma conversa no Fable (`fable`) ou fora dele (`reservada_para`): sem saber que está cheia
    /// (`folga_para`), a conta ganha o benefício da dúvida. Para escolher para onde levar uma aba, só `Folga::Tem`.
    pub fn disponivel_para(&self, agora: f64, fable: bool) -> bool {
        self.folga_para(agora, fable) != Folga::Cheia
    }

    /// O que a última medição diz da folga da conta para uma conversa no Fable (`fable`) ou fora dele. Cheia: o login
    /// com aviso, desligada pela chavinha do modelo, acima do teto da semanal, o serviço dizendo que está no limite,
    /// ou uma janela no fim (5 h, semanal e, no Fable, a barra dele) antes do recomeço. Sem nada disso, tem folga se a
    /// medição é de agora; sem medição, ou com ela velha (o HTTP 429 do serviço segura a leitura por até uma hora),
    /// não se sabe.
    pub fn folga_para(&self, agora: f64, fable: bool) -> Folga {
        if self.acima_do_teto(agora) {
            return Folga::Cheia;
        }
        self.folga_na_janela(agora, fable, NO_FIM)
    }

    /// A conta escolhida à mão ainda trabalha para uma conversa no Fable (`fable`) ou fora dele: só o limite dela a
    /// tira, e não o teto da semanal nem a reserva (pedido de 13/12/2026: a escolha da pessoa é soberana).
    pub fn trabalha(&self, agora: f64, fable: bool) -> bool {
        self.folga_na_janela(agora, fable, NO_FIM) != Folga::Cheia
    }

    /// Se gastar mais `pontos` da janela `janela` ("5h", "7d") deixa a conta antes do fim dela (`NO_FIM`), pela última
    /// medição: a janela que já recomeçou, ou que a medição não traz, está vazia.
    pub fn cabe(&self, janela: &str, pontos: f64, agora: f64) -> bool {
        let gasto = self
            .reading
            .iter()
            .flat_map(|l| &l.windows)
            .find(|j| j.label == janela && j.resets_at.is_none_or(|r| r > agora))
            .map_or(0.0, |j| j.percent);
        gasto + pontos < NO_FIM
    }

    /// A aba geral pode usar até o fim da cota do Claude, sem teto do Keep nem margem de 1%.
    /// Sem leitura conclusiva, não se presume que a cota acabou.
    pub fn claude_com_cota(&self, agora: f64, fable: bool) -> bool {
        self.account.engine == Motor::Claude && self.account.roda && self.folga_na_janela(agora, fable, 100.0) != Folga::Cheia
    }

    fn folga_na_janela(&self, agora: f64, fable: bool, fim: f64) -> Folga {
        if self.account.warning.is_some() || !self.usavel(Some(fable)) {
            return Folga::Cheia;
        }
        let Some(l) = &self.reading else { return Folga::Desconhecida };
        let conta = |j: &&Janela| j.label == "5h" || j.label == "7d" || (fable && j.label == "Fable");
        let cheias: Vec<&Janela> = l.windows.iter().filter(conta).filter(|j| j.percent >= fim).collect();
        if cheias.iter().any(|j| j.resets_at.is_none_or(|r| r > agora)) {
            return Folga::Cheia;
        }
        let idade = self.measured_at.map(|m| agora - m);
        if l.limit_reached && idade.is_some_and(|i| i <= 20.0 * 60.0) && cheias.is_empty() {
            return Folga::Cheia;
        }
        if idade.is_some_and(|i| i <= MEDIDA_VALE) { Folga::Tem } else { Folga::Desconhecida }
    }

    fn semanal_recente(&self, agora: f64) -> Option<&Janela> {
        self.measured_at.filter(|m| (0.0..=MEDIDA_VALE).contains(&(agora - m)))?;
        self.reading.as_ref()?.windows.iter().find(|j| j.label == "7d")
    }

    /// A reserva é só para novas escolhas: nunca confundi-la com o limite de uma aba em curso.
    pub(crate) fn folga_de_ritmo(&self, agora: f64, minutos: Option<f64>, tempo_global: u32) -> Folga {
        if !reserva_ligada() {
            return Folga::Tem;
        }
        self.ritmo(agora, minutos, tempo_global)
    }

    /// A conta da reserva de ritmo, ligada ou não (`RESERVA_DE_RITMO`).
    fn ritmo(&self, agora: f64, minutos: Option<f64>, tempo_global: u32) -> Folga {
        let tempo = self.account.minutes_per_percent.unwrap_or(tempo_global);
        if self.account.engine != Motor::Claude || tempo == 0 {
            return Folga::Tem;
        }
        let Some(j) = self.semanal_recente(agora) else { return Folga::Desconhecida };
        let Some(minutos) = minutos else { return Folga::Desconhecida };
        if j.resets_at.is_some_and(|r| r <= agora) || !(0.0..=100.0).contains(&j.percent) {
            return Folga::Desconhecida;
        }
        if 100.0 - j.percent.round() > (minutos / f64::from(tempo)).round() { Folga::Tem } else { Folga::Cheia }
    }
}

/// O mesmo horizonte para todas as contas, inclusive a que a fila está considerando e as que já chegaram ao limite.
pub(crate) fn minutos_ate_reset<'a>(linhas: impl IntoIterator<Item = &'a Linha>, agora: f64) -> Option<f64> {
    linhas
        .into_iter()
        .filter(|l| l.account.engine == Motor::Claude && l.usavel(None))
        .filter_map(|l| l.semanal_recente(agora)?.resets_at)
        .filter(|r| r.is_finite() && *r > agora)
        .min_by(f64::total_cmp)
        .map(|r| (r - agora) / 60.0)
}

/// A folga de uma conta pela última medição (`Linha::folga_para`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Folga {
    /// Recebe abas.
    Tem,
    /// Não recebe, e a aba nela sai se houver para onde.
    Cheia,
    /// Sem medição ou com ela velha: não recebe aba, nem é motivo para tirar uma aba dela.
    Desconhecida,
}

/// Até quanto uma medição diz que a conta tem folga (s): a cadência é de 5 min.
const MEDIDA_VALE: f64 = 15.0 * 60.0;

/// A partir de quanto uma janela está no fim. O serviço dá o gasto em inteiros, e o limite chega antes de ele dizer
/// 100: em 05/12/2026 a semanal da IA·1 medida em 99% já recusava as abas levadas para ela ("You've hit your weekly
/// limit").
const NO_FIM: f64 = 99.0;

fn agora() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

fn arquivo() -> PathBuf {
    caminhos::estado().join("uso.json")
}

fn le_cache() -> Cache {
    std::fs::read_to_string(arquivo()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn grava_cache(c: &Cache) {
    let caminho = arquivo();
    if let Some(dir) = caminho.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // O pedido do celular que chegou depois que quem grava leu o arquivo (uma rodada lê no começo e grava no fim,
    // depois da rede) fica: vale o mais novo dos dois.
    // shortcut: sem trava de arquivo, um pedido gravado entre esta leitura e o rename abaixo (microssegundos) se
    // perde; a rodada seguinte do Mac (60 s) relê o login assim mesmo. Trava de arquivo se o atraso de 1 min incomodar.
    let pedido = match (c.reler_pedido, le_cache().reler_pedido) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    };
    let Ok(mut valor) = serde_json::to_value(c) else { return };
    if let (Some(p), Some(o)) = (pedido, valor.as_object_mut()) {
        o.insert("relerPedido".into(), json!(p));
    }
    if let Ok(texto) = serde_json::to_vec_pretty(&valor) {
        let tmp = caminho.with_extension(format!("json.{}.tmp", std::process::id()));
        if std::fs::write(&tmp, texto).is_ok() {
            let _ = std::fs::rename(&tmp, &caminho);
        }
    }
}

/// Uma medição por vez entre os processos: o app e a sincronização chamam
/// juntos, e duas rodadas ao mesmo tempo dobram as consultas (e os 429).
struct Trava(PathBuf);

impl Trava {
    /// A trava de quem clicou: a rodada que outro processo está fazendo termina antes, em segundos (cada consulta tem
    /// 15 s), e o clique mede depois dela, em vez de devolver o que havia antes (pedido de 10/12/2026: "mesmo clicando
    /// para atualizar não está mostrando a porcentagem correta").
    fn espera(limite: Duration) -> Option<Trava> {
        let inicio = std::time::Instant::now();
        loop {
            if let Some(t) = Trava::pega() {
                return Some(t);
            }
            if inicio.elapsed() >= limite {
                return None;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    fn pega() -> Option<Trava> {
        let caminho = caminhos::estado().join("uso.trava");
        let _ = std::fs::create_dir_all(caminhos::estado());
        for _ in 0..2 {
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&caminho) {
                Ok(_) => return Some(Trava(caminho)),
                Err(_) => {
                    // Uma trava de quem morreu no meio não prende ninguém
                    // por mais de um minuto.
                    let velha = std::fs::metadata(&caminho)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|m| m.elapsed().ok())
                        .is_some_and(|d| d > Duration::from_secs(60));
                    if !velha {
                        return None;
                    }
                    let _ = std::fs::remove_file(&caminho);
                }
            }
        }
        None
    }
}

impl Drop for Trava {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn id(c: &Conta) -> String {
    format!("{}:{}", match c.engine { Motor::Claude => "claude", Motor::Codex => "codex" }, c.key)
}

// ---------------------------------------------------------------- leituras

fn numero(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.parse().ok(),
        _ => None,
    }
}

fn data(v: Option<&Value>) -> Option<f64> {
    let texto = v?.as_str()?;
    chrono::DateTime::parse_from_rfc3339(texto).ok().map(|d| d.timestamp() as f64)
}

/// `GET /api/oauth/usage`, como o Claude Code lê: `five_hour` e `seven_day`
/// em percentual (1.0 é um por cento); as janelas por modelo em `limits`
/// (`weekly_scoped`), ou nas chaves antigas quando a lista não cita nenhuma;
/// os créditos extras só quando ligados.
pub fn ler_claude(corpo: &[u8]) -> Option<Leitura> {
    let raiz: Value = serde_json::from_slice(corpo).ok()?;
    let limites: Vec<Value> = raiz.get("limits").and_then(Value::as_array).cloned().unwrap_or_default();
    let do_tipo = |tipo: &str| limites.iter().find(|l| l.get("kind").and_then(Value::as_str) == Some(tipo)).cloned();
    let mut janelas = Vec::new();
    let mut no_limite = false;
    let mut soma = |rotulo: &str, titulo: &str, janela: Option<&Value>, limite: Option<&Value>, geral: bool| {
        let Some(pct) = numero(janela.and_then(|j| j.get("utilization")))
            .or_else(|| numero(limite.and_then(|l| l.get("percent"))))
        else {
            return;
        };
        let reset = data(janela.and_then(|j| j.get("resets_at"))).or_else(|| data(limite.and_then(|l| l.get("resets_at"))));
        janelas.push(Janela { label: rotulo.into(), title: titulo.into(), percent: pct, resets_at: reset });
        if geral && pct >= 100.0 {
            no_limite = true;
        }
    };
    soma("5h", "Sessão (5h)", raiz.get("five_hour"), do_tipo("session").as_ref(), true);
    soma("7d", "Semanal (7 dias)", raiz.get("seven_day"), do_tipo("weekly_all").as_ref(), true);
    let por_modelo: Vec<&Value> =
        limites.iter().filter(|l| l.get("kind").and_then(Value::as_str) == Some("weekly_scoped")).collect();
    for l in &por_modelo {
        let escopo = l.get("scope");
        let nome = escopo
            .and_then(|s| s.get("model"))
            .and_then(|m| m.get("display_name"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                escopo
                    .and_then(|s| s.get("surface"))
                    .and_then(|m| m.get("display_name"))
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or("modelo");
        soma(nome, &format!("Semanal — {nome}"), None, Some(l), false);
    }
    if por_modelo.is_empty() {
        soma("Opus", "Semanal — Opus", raiz.get("seven_day_opus"), None, false);
        soma("Sonnet", "Semanal — Sonnet", raiz.get("seven_day_sonnet"), None, false);
    }
    if let Some(extra) = raiz.get("extra_usage") {
        if extra.get("is_enabled").and_then(Value::as_bool) == Some(true) {
            soma("Extra", "Créditos extras do mês", Some(extra), None, false);
        }
    }
    (!janelas.is_empty()).then_some(Leitura { windows: janelas, limit_reached: no_limite })
}

/// "5h" para cinco horas, "7d" para uma semana, a duração nos outros casos.
fn nome_da_janela(segundos: Option<f64>) -> (String, String) {
    let Some(s) = segundos.filter(|s| *s > 0.0) else { return ("janela".into(), "Janela".into()) };
    let horas = (s / 3600.0).round() as i64;
    match horas {
        5 => ("5h".into(), "Sessão (5h)".into()),
        168 => ("7d".into(), "Semanal (7 dias)".into()),
        h if h % 24 == 0 => (format!("{}d", h / 24), format!("Janela de {} dias", h / 24)),
        h => (format!("{h}h"), format!("Janela de {h}h")),
    }
}

/// `GET /backend-api/wham/usage`, como o Codex lê: janelas nomeadas pela
/// duração, que a resposta dá em segundos.
pub fn ler_codex(corpo: &[u8]) -> Option<Leitura> {
    let raiz: Value = serde_json::from_slice(corpo).ok()?;
    let mut janelas = Vec::new();
    let mut no_limite = false;
    let mut toma = |limite: Option<&Value>, prefixo: Option<&str>| {
        let Some(limite) = limite else { return };
        if prefixo.is_none() && limite.get("limit_reached").and_then(Value::as_bool) == Some(true) {
            no_limite = true;
        }
        for chave in ["primary_window", "secondary_window"] {
            let Some(j) = limite.get(chave) else { continue };
            let Some(pct) = numero(j.get("used_percent")) else { continue };
            let (rotulo, titulo) = nome_da_janela(numero(j.get("limit_window_seconds")));
            janelas.push(Janela {
                label: prefixo.map(|p| format!("{p} {rotulo}")).unwrap_or(rotulo),
                title: prefixo.map(|p| format!("{titulo} — {p}")).unwrap_or(titulo),
                percent: pct,
                resets_at: numero(j.get("reset_at")),
            });
            if prefixo.is_none() && pct >= 100.0 {
                no_limite = true;
            }
        }
    };
    toma(raiz.get("rate_limit"), None);
    if let Some(extras) = raiz.get("additional_rate_limits").and_then(Value::as_array) {
        for e in extras {
            let nome = e
                .get("limit_name")
                .and_then(Value::as_str)
                .or_else(|| e.get("metered_feature").and_then(Value::as_str))
                .unwrap_or("extra")
                .to_string();
            toma(Some(e.get("rate_limit").unwrap_or(e)), Some(&nome));
        }
    }
    (!janelas.is_empty()).then_some(Leitura { windows: janelas, limit_reached: no_limite })
}

/// O registro do Gemini no cache. Ele não é conta da ordem (`contas::listar`): sai à parte no `keep ia uso`.
const GEMINI: &str = "gemini";

/// `agy usage --json`: o que resta do grupo dos modelos do Google, em fração. O outro grupo (Claude e GPT pelo Google)
/// fica de fora.
pub fn ler_gemini(corpo: &[u8]) -> Option<Leitura> {
    let raiz: Value = serde_json::from_slice(corpo).ok()?;
    let baldes: Vec<&Value> =
        raiz.pointer("/command/data/groups")?.as_array()?.iter().filter_map(|g| g["buckets"].as_array()).flatten().collect();
    let windows: Vec<Janela> = [("gemini-5h", 5.0 * 3600.0), ("gemini-weekly", 7.0 * 86400.0)]
        .into_iter()
        .filter_map(|(id, segundos)| {
            let b = baldes.iter().find(|b| b["id"] == id)?;
            let resets_at = data(b.get("reset_time"));
            // Sem a fração e com recomeço marcado: o Google omite o zero, e nada resta.
            let resta = numero(b.get("remaining_fraction")).or(resets_at.map(|_| 0.0))?;
            let (label, title) = nome_da_janela(Some(segundos));
            Some(Janela { label, title, percent: ((1.0 - resta) * 100.0).clamp(0.0, 100.0), resets_at })
        })
        .collect();
    let limit_reached = windows.iter().any(|j| j.percent >= 100.0);
    (!windows.is_empty()).then_some(Leitura { windows, limit_reached })
}

/// "hoje às 01:50", "amanhã às 07:00", "ontem às 23:10", "em 28/09 às 07:00".
pub fn momento(quando: f64, agora: f64) -> String {
    let (Some(q), Some(a)) = (Local.timestamp_opt(quando as i64, 0).single(), Local.timestamp_opt(agora as i64, 0).single())
    else {
        return String::new();
    };
    let hora = q.format("%H:%M").to_string();
    let dia = |d: &chrono::DateTime<Local>| (d.year(), d.ordinal());
    if dia(&q) == dia(&a) {
        return format!("hoje às {hora}");
    }
    if a.checked_add_signed(chrono::Duration::days(1)).is_some_and(|d| dia(&q) == dia(&d)) {
        return format!("amanhã às {hora}");
    }
    if a.checked_sub_signed(chrono::Duration::days(1)).is_some_and(|d| dia(&q) == dia(&d)) {
        return format!("ontem às {hora}");
    }
    format!("em {} às {hora}", q.format("%d/%m"))
}

// ----------------------------------------------------------------- medir

enum Resultado {
    Leitura(Leitura),
    Falha(String, Option<(f64, bool)>),
}

fn pergunta(conta: &Conta, token: &Token, agora_s: f64) -> Resultado {
    let (url, cabecalhos) = match conta.engine {
        Motor::Claude => (
            rede::url_de_teste(
                &["KEEP_IA_CLAUDE_URL", "KEEP_AI_USAGE_CLAUDE_URL"],
                "https://api.anthropic.com/api/oauth/usage",
            ),
            vec![
                ("Authorization", format!("Bearer {}", token.acesso)),
                ("Accept", "application/json".to_string()),
                ("anthropic-beta", "oauth-2025-04-20".to_string()),
                ("User-Agent", programas::agente_claude()),
            ],
        ),
        Motor::Codex => {
            let mut c = vec![
                ("Authorization", format!("Bearer {}", token.acesso)),
                ("Accept", "application/json".to_string()),
                ("User-Agent", format!("codex_cli_rs/{}", programas::versao_codex())),
            ];
            if let Some(conta) = &token.conta_chatgpt {
                c.push(("ChatGPT-Account-Id", conta.clone()));
            }
            (
                rede::url_de_teste(
                    &["KEEP_IA_CODEX_URL", "KEEP_AI_USAGE_CODEX_URL"],
                    "https://chatgpt.com/backend-api/wham/usage",
                ),
                c,
            )
        }
    };
    let resposta = match rede::get(&url, &cabecalhos, Duration::from_secs(15)) {
        Ok(r) => r,
        Err(_) => return Resultado::Falha("sem rede; tenta de novo em 1 min".into(), Some((agora_s + 60.0, false))),
    };
    match resposta.status {
        200 => {
            let leitura = match conta.engine {
                Motor::Claude => ler_claude(&resposta.corpo),
                Motor::Codex => ler_codex(&resposta.corpo),
            };
            match leitura {
                Some(l) => Resultado::Leitura(l),
                None => Resultado::Falha("resposta sem limites legíveis".into(), Some((agora_s + PERIODO, false))),
            }
        }
        s @ (401 | 403) => Resultado::Falha(
            format!("o serviço recusou o acesso (HTTP {s}); renova sozinho ao usar"),
            Some((agora_s + PERIODO, false)),
        ),
        429 => {
            let espera = resposta.retry_after.and_then(|r| r.trim().parse::<f64>().ok()).map(|s| s.max(60.0)).unwrap_or(600.0);
            let ate = agora_s + espera;
            Resultado::Falha(
                format!("consultas demais (HTTP 429); tenta de novo {}", momento(ate, agora_s)),
                Some((ate, true)),
            )
        }
        s => Resultado::Falha(format!("sem leitura (HTTP {s})"), Some((agora_s + 60.0, false))),
    }
}

/// Pergunta a cota ao programa do Google, que usa o login dele; não gasta cota nem abre conversa. Sem login, ele só diz
/// que falta entrar, sem abrir o navegador.
fn pergunta_ao_gemini(agy: PathBuf, agora_s: f64) -> Resultado {
    use std::process::{Command, Stdio};
    let falha = |p: &str| Resultado::Falha(p.into(), Some((agora_s + PERIODO, false)));
    let mut cmd = Command::new(agy);
    // Sem o arquivo de registro que cada chamada deixaria na pasta dele.
    cmd.args(["--log-file", if cfg!(windows) { "NUL" } else { "/dev/null" }, "usage", "--json"])
        .current_dir(caminhos::casa())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let Ok(mut filho) = cmd.spawn() else { return falha("o programa do Gemini não abriu") };
    let fim = std::time::Instant::now() + Duration::from_secs(15);
    while let Ok(None) = filho.try_wait() {
        if std::time::Instant::now() >= fim {
            let _ = filho.kill();
            let _ = filho.wait();
            return falha("o Gemini não respondeu; tenta de novo em 5 min");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    match filho.wait_with_output().ok().and_then(|s| ler_gemini(&s.stdout)) {
        Some(l) => Resultado::Leitura(l),
        None => falha("sem leitura; abra o Gemini e confira o login"),
    }
}

/// A linha do Gemini no formato das contas, para o rodapé: só depois da primeira leitura (instalado e sem login, nada).
fn gemini_json(cache: &Cache) -> Value {
    match cache.contas.get(GEMINI) {
        Some(r) if r.reading.is_some() => json!({
            "account": {
                "engine": GEMINI, "key": GEMINI, "alias": GEMINI, "aliases": [GEMINI], "orderKey": GEMINI,
                "isActive": false, "isPreferred": false,
            },
            "reading": r.reading, "measuredAt": r.measured_at, "problem": r.problem,
        }),
        _ => Value::Null,
    }
}

fn linhas(contas: Vec<Conta>, cache: &Cache) -> Vec<Linha> {
    contas
        .into_iter()
        .map(|c| {
            let r = cache.contas.get(&id(&c)).cloned().unwrap_or_default();
            let mut reading = r.reading;
            if let Some((janela, ate)) = r.recusa.filter(|(_, ate)| *ate > agora()) {
                let l = reading.get_or_insert_with(|| Leitura { windows: Vec::new(), limit_reached: false });
                l.limit_reached = true;
                match l.windows.iter_mut().find(|j| j.label == janela) {
                    Some(j) => {
                        j.percent = j.percent.max(100.0);
                        j.resets_at = Some(ate);
                    }
                    None => {
                        let segundos = if janela == "5h" { 5.0 * 3600.0 } else { 7.0 * 86400.0 };
                        let title = nome_da_janela(Some(segundos)).1;
                        l.windows.push(Janela { label: janela, title, percent: 100.0, resets_at: Some(ate) });
                    }
                }
            }
            Linha { account: c, reading, measured_at: r.measured_at, problem: r.problem }
        })
        .collect()
}

/// A conversa da conta `c` parou porque o serviço recusou a janela `janela` dela (`five_hour`, `seven_day`), que
/// recomeça em `ate` (segundos unix): a conta fica esgotada até lá, também no rodapé e em `keep ia uso`, mesmo com a
/// leitura dizendo menos (pedido de 10/12/2026: leitura e mensagem divergentes, e as abas voltavam a ela).
pub(crate) fn marcar_recusa(c: &Conta, janela: &str, ate: f64) {
    let rotulo = match janela {
        "five_hour" => "5h",
        "seven_day" => "7d",
        _ => return,
    };
    let Some(_trava) = Trava::espera(Duration::from_secs(20)) else { return };
    let mut cache = le_cache();
    cache.contas.entry(id(c)).or_default().recusa = Some((rotulo.to_string(), ate));
    grava_cache(&cache);
}

/// As linhas como estão, sem ir à rede.
pub fn em_cache() -> Vec<Linha> {
    linhas(contas::listar(false), &le_cache())
}

/// As linhas destas contas como estão, sem ir à rede nem reler os logins.
pub fn em_cache_de(lista: &[Conta]) -> Vec<Linha> {
    linhas(lista.to_vec(), &le_cache())
}

/// `Linha::usavel` de uma conta: com o modelo da conversa dito, só as chavinhas; sem ele, também a última medição dela
/// (a barra do Fable), sem ir à rede.
pub fn usavel(c: &Conta, fable: Option<bool>) -> bool {
    if fable.is_some() {
        return usavel_com(c, None, fable);
    }
    let cache = le_cache();
    usavel_com(c, cache.contas.get(&id(c)).and_then(|r| r.reading.as_ref()), None)
}

/// A regra de `Linha::usavel`, com a leitura da conta.
fn usavel_com(c: &Conta, leitura: Option<&Leitura>, fable: Option<bool>) -> bool {
    let claude = c.engine == Motor::Claude;
    match fable {
        Some(true) if claude => !c.fable_off,
        Some(_) => !c.off,
        None => {
            let barra_do_fable = || leitura.is_none_or(|l| l.windows.iter().any(|j| j.label == "Fable"));
            !c.off || (claude && !c.fable_off && barra_do_fable())
        }
    }
}

/// As contas (o `key`) que podem receber trabalho agora, pela última
/// medição, entre as dadas — sem ir à rede nem reler os logins.
pub fn disponiveis_de(lista: &[Conta]) -> Vec<String> {
    linhas(lista.to_vec(), &le_cache()).into_iter().filter(Linha::disponivel).map(|l| l.account.key).collect()
}

/// As contas (o `key`) com folga de verdade (`Folga::Tem`) para uma conversa fora do Fable, pela última medição,
/// entre as dadas: as únicas para onde levar uma aba.
pub fn com_folga_de(lista: &[Conta]) -> Vec<String> {
    let t = agora();
    linhas(lista.to_vec(), &le_cache()).into_iter().filter(|l| l.folga_para(t, false) == Folga::Tem).map(|l| l.account.key).collect()
}

pub(crate) fn destino_ao_subir(
    linhas: &[Linha], agora: f64, tempo: u32, fable: bool, pode_gpt: bool, geral: bool, login: impl Fn(&Conta) -> bool,
) -> Option<&Conta> {
    let minutos = minutos_ate_reset(linhas, agora);
    let apta = |l: &Linha| l.account.roda && login(&l.account);
    let claude = |serve: &dyn Fn(&Linha) -> bool| linhas.iter().find(|l| l.account.engine == Motor::Claude && serve(l) && apta(l));
    let gpt = |serve: &dyn Fn(&Linha) -> bool| linhas.iter().find(|l| pode_gpt && l.account.e("gpt:principal") && serve(l) && apta(l));
    let pode = |l: &Linha, f| l.folga_para(agora, f) == Folga::Tem && l.folga_de_ritmo(agora, minutos, tempo) == Folga::Tem;
    // A reserva de ritmo ordena, não barra (pedido de 09/12/2026: a fila, o `keep nova` e o acordar paravam aguardando
    // conta com a IA·2 ligada em 70% e na reserva): sem outra, a ligada disponível na ordem, a com folga medida antes.
    let no_modelo = |f| {
        claude(&|l| pode(l, f))
            .or_else(|| geral.then(|| claude(&|l| l.claude_com_cota(agora, f))).flatten())
            .or_else(|| gpt(&|l| pode(l, false)))
            .or_else(|| claude(&|l| l.folga_para(agora, f) == Folga::Tem))
            .or_else(|| claude(&|l| l.folga_para(agora, f) == Folga::Desconhecida))
    };
    // A conversa no Fable, sem nenhuma conta com ele, vai a uma ligada fora dele (pedido de 10/12/2026: nada fica parado
    // com cota numa ligada); por último, o GPT ligado sem leitura recente, com o benefício da dúvida, como o Claude.
    no_modelo(fable)
        .or_else(|| if fable { no_modelo(false) } else { None })
        .or_else(|| gpt(&|l| l.folga_para(agora, false) == Folga::Desconhecida))
        .map(|l| &l.account)
}

/// Conta para um pedido novo ou um Claude retomado. Na aba geral, só esgotar a cota permite recorrer ao Codex.
pub fn conta_ao_subir(lista: &[Conta], fable: bool, geral: bool) -> Option<Conta> {
    let (claude, codex) = (programas::claude().is_some(), programas::codex().is_some());
    destino_ao_subir(&em_cache_de(lista), agora(), contas::tempo_1pct(), fable, codex, geral, |c| {
        (c.engine != Motor::Claude || claude) && contas::ambiente(c).is_ok()
    }).cloned()
}

/// Mensagem do comando que pediu uma aba, não um aviso do rodapé nem uma ordem para mudar de conta.
pub const AGUARDA_CONTA: &str = "A conversa ficou aguardando a escolha de uma conta.";

/// As contas (o `key`) acima do teto da semanal, pela última medição, entre
/// as dadas: com todas no limite, elas só recebem aba se não houver outra.
pub fn reservadas_de(lista: &[Conta]) -> Vec<String> {
    let t = agora();
    linhas(lista.to_vec(), &le_cache()).into_iter().filter(|l| l.reservada_em(t)).map(|l| l.account.key).collect()
}

/// Uma rodada: mede as contas devidas (ou `so` esta), em paralelo, e devolve
/// todas as linhas. `forcar` é o "Medir agora".
pub fn medir(forcar: bool, so: Option<&str>) -> Vec<Linha> {
    let lista = contas::listar(true);
    let trava = if forcar { Trava::espera(ESPERA_DO_CLIQUE) } else { Trava::pega() };
    let Some(_trava) = trava else {
        // Outra rodada está medindo: o que ela já tem serve (o clique esperou por ela até o limite).
        return linhas(lista, &le_cache());
    };
    let mut cache = le_cache();
    let agora_s = agora();
    let mut forcar = forcar;
    if forcar {
        if agora_s - cache.ultimo_clique < ENTRE_CLIQUES {
            forcar = false;
        } else {
            cache.ultimo_clique = agora_s;
        }
    }
    let mut tarefas = Vec::new();
    for conta in &lista {
        let chave = id(conta);
        if so.is_some_and(|s| !conta.e(s)) {
            continue;
        }
        let r = cache.contas.get(&chave).cloned().unwrap_or_default();
        if let Some(ate) = r.pausa_ate {
            if ate > agora_s && (!forcar || r.pausa_firme) {
                continue;
            }
        }
        let devida = forcar
            || so.is_some()
            || r.problem.is_some()
            // O login que o Chaveiro acabou de esconder: o aviso dele já nesta rodada, não no fim do período.
            || conta.warning.as_deref().is_some_and(contas::credencial::e_aviso_do_chaveiro)
            || r.measured_at.is_none_or(|m| agora_s - m >= PERIODO - 5.0);
        if !devida {
            continue;
        }
        let mut novo = r.clone();
        novo.pausa_ate = None;
        novo.pausa_firme = false;
        let Some(token) = conta.token.clone() else {
            // O login que só o Chaveiro esconde: o aviso dele, medido aqui, com a leitura de antes e a idade dela.
            novo.problem = Some(match conta.warning.as_deref().filter(|w| contas::credencial::e_aviso_do_chaveiro(w)) {
                Some(w) => w.into(),
                None => "sem credencial salva".into(),
            });
            cache.contas.insert(chave, novo);
            continue;
        };
        if let Some(expira) = token.expira_em {
            let expira_s = expira as f64 / 1000.0;
            if expira_s <= agora_s + 60.0 {
                // Não é renovado daqui: quem é dono do login renova ao usar.
                novo.problem = Some(if expira_s <= agora_s {
                    format!("acesso vencido {}; renova sozinho ao usar", momento(expira_s, agora_s))
                } else {
                    "acesso vence agora; medindo no próximo minuto".into()
                });
                cache.contas.insert(chave, novo);
                continue;
            }
        }
        let conta = conta.clone();
        tarefas.push(std::thread::spawn(move || {
            let resultado = pergunta(&conta, &token, agora_s);
            (chave, novo, resultado)
        }));
    }
    // O Gemini, só onde ele já foi aberto alguma vez.
    let gemini = programas::gemini().filter(|_| caminhos::casa().join(".gemini/antigravity-cli").is_dir());
    match gemini {
        Some(agy) if so.is_none() => {
            let mut novo = cache.contas.get(GEMINI).cloned().unwrap_or_default();
            let espera = novo.pausa_ate.take().is_some_and(|ate| ate > agora_s);
            let nova = novo.problem.is_none() && novo.measured_at.is_some_and(|m| agora_s - m < PERIODO - 5.0);
            if forcar || !(espera || nova) {
                tarefas.push(std::thread::spawn(move || (GEMINI.to_string(), novo, pergunta_ao_gemini(agy, agora_s))));
            }
        }
        Some(_) => {}
        None => drop(cache.contas.remove(GEMINI)),
    }
    for tarefa in tarefas {
        let Ok((chave, mut r, resultado)) = tarefa.join() else { continue };
        match resultado {
            Resultado::Leitura(l) => {
                r.reading = Some(l);
                r.measured_at = Some(agora());
                r.problem = None;
            }
            Resultado::Falha(problema, pausa) => {
                r.problem = Some(problema);
                if let Some((ate, firme)) = pausa {
                    r.pausa_ate = Some(ate);
                    r.pausa_firme = firme;
                }
            }
        }
        cache.contas.insert(chave, r);
    }
    // Conta que sumiu sai depois de uma semana sem leitura.
    let vivas: Vec<String> = lista.iter().map(id).collect();
    cache.contas.retain(|k, r| vivas.contains(k) || (k == GEMINI && r.reading.is_none()) || r.measured_at.is_some_and(|m| agora_s - m < 7.0 * 86400.0));
    grava_cache(&cache);
    linhas(lista, &cache)
}

/// Se o Keep tem a conta por esgotada, fora as chavinhas e o teto: a janela de 5 h ou a semanal no fim (`NO_FIM`) antes
/// do recomeço, ou o serviço dizendo que está no limite numa leitura de até 20 min, como `folga_na_janela` julga. O que
/// os rodapés escrevem como "no limite" (pedido de 10/12/2026: a semanal medida em 99% já recusava as abas, e o rodapé
/// só dizia "no limite" aos 100%).
pub(crate) fn no_limite(l: &Linha, agora: f64) -> bool {
    let Some(r) = &l.reading else { return false };
    let no_fim = r.windows.iter().any(|j| {
        (j.label == "5h" || j.label == "7d") && j.percent >= NO_FIM && j.resets_at.is_none_or(|v| v > agora)
    });
    no_fim || (r.limit_reached && l.measured_at.is_some_and(|m| agora - m <= 20.0 * 60.0))
}

/// As linhas como saem no JSON, cada uma com a decisão do núcleo: se a
/// conta pode receber trabalho agora (`disponivel`, a mesma regra das abas),
/// se está acima do teto da semanal (`reservada`), se está desligada por
/// inteiro no rodapé (`desligada`: nenhuma conversa a usa, e o menu da aba não a
/// oferece) e se está no limite (`noLimite`). Programas que rodam o Claude fora das abas seguem a fila por elas.
fn linhas_json(lista: &[Linha], agora: f64) -> Vec<Value> {
    lista
        .iter()
        .map(|l| {
            let mut v = serde_json::to_value(l).unwrap_or(Value::Null);
            if let Some(o) = v.as_object_mut() {
                o.insert("disponivel".into(), json!(l.disponivel_em(agora)));
                o.insert("reservada".into(), json!(l.reservada_em(agora)));
                o.insert("desligada".into(), json!(!l.usavel(None)));
                o.insert("noLimite".into(), json!(no_limite(l, agora)));
            }
            v
        })
        .collect()
}

/// O celular pede que o Mac releia os logins agora (o Tentar de novo do aviso do Chaveiro): só a marca, que o app do
/// Mac vê no arquivo e atende medindo (`medir`); quem pede lê o Chaveiro na sessão SSH dele, onde ele parece trancado.
fn pede_releitura() -> Option<f64> {
    let mut c = le_cache();
    c.reler_pedido = Some(agora());
    grava_cache(&c);
    c.reler_pedido
}

/// `keep ia uso [--agora] [--conta=<chave>] [--cache [--reler]]`.
pub fn cli(a: &Args) -> i32 {
    let reler = if a.tem("cache") && a.tem("reler") { pede_releitura() } else { le_cache().reler_pedido };
    let mut lista = if a.tem("cache") { em_cache() } else { medir(a.tem("agora"), a.opcao("conta")) };
    // O aviso do Chaveiro que quem pergunta leu agora é da sessão dele (a do SSH do celular o vê trancado com o Mac
    // destrancado): vale o que o Mac mediu (`problem`), o mesmo no Mac e no celular.
    // shortcut: um `keep ia uso` medido fora da sessão do Mac (por SSH) grava o aviso até a rodada seguinte do Mac.
    for l in &mut lista {
        if l.account.warning.as_deref().is_some_and(contas::credencial::e_aviso_do_chaveiro) {
            l.account.warning = None;
        }
    }
    let ordem: Vec<String> = lista.iter().map(|l| l.account.order_key.clone()).collect();
    responde(json!({
        "relerPedido": reler,
        "ok": true,
        "linhas": linhas_json(&lista, agora()),
        "gemini": gemini_json(&le_cache()),
        "ordem": ordem,
        "tempo1pct": contas::tempo_1pct(),
        "gerenteExterno": contas::gerente_externo(),
        "medidoEm": agora(),
    }))
}

#[cfg(test)]
pub(crate) mod testes {
    use super::*;
    use crate::contas::testes::{casa, perfis};
    use std::collections::HashMap;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    /// Um pedido que o servidor falso recebeu.
    #[derive(Clone, Debug)]
    pub(crate) struct Pedido {
        pub(crate) caminho: String,
        pub(crate) token: String,
        pub(crate) conta: Option<String>,
        /// O corpo de um POST, como veio.
        pub(crate) corpo: String,
    }

    pub(crate) type Resposta = (u16, Vec<(&'static str, String)>, String);

    #[test]
    fn o_celular_pede_que_o_mac_releia_e_o_cache_guarda_o_pedido() {
        let _c = casa("reler");
        assert!(le_cache().reler_pedido.is_none());
        let rodada = le_cache();
        let pedido = pede_releitura();
        assert!(pedido.is_some() && le_cache().reler_pedido == pedido);
        // Uma rodada que leu o arquivo antes do pedido e grava depois não o apaga.
        grava_cache(&rodada);
        assert_eq!(le_cache().reler_pedido, pedido);
    }

    #[test]
    fn a_cota_do_gemini_sai_a_parte_das_contas() {
        let corpo = br#"{"command":{"data":{"groups":[
            {"name":"Gemini Models","buckets":[
                {"id":"gemini-weekly","remaining_fraction":0.75,"reset_time":"2027-01-03T18:26:01Z"},
                {"id":"gemini-5h","reset_time":"2026-12-27T23:26:01Z"}]},
            {"name":"Claude and GPT models","buckets":[{"id":"3p-5h","remaining_fraction":0.5}]}]}}}"#;
        let l = ler_gemini(corpo).unwrap();
        let barras: Vec<_> = l.windows.iter().map(|j| (j.label.as_str(), j.percent)).collect();
        assert_eq!(barras, [("5h", 100.0), ("7d", 25.0)], "o que falta da fração é o que se gastou");
        assert!(l.limit_reached && l.windows.iter().all(|j| j.resets_at.is_some()));
        assert!(ler_gemini(b"Error: Please sign in to view account usage.").is_none());

        let _c = casa("gemini");
        assert!(gemini_json(&le_cache()).is_null());
        let mut c = le_cache();
        c.contas.insert(GEMINI.into(), Registro { reading: Some(l), measured_at: Some(agora()), ..Default::default() });
        grava_cache(&c);
        assert_eq!(gemini_json(&le_cache())["account"]["engine"], "gemini");
        assert!(em_cache().iter().all(|l| id(&l.account) != GEMINI), "nunca entra na ordem das contas");
    }

    /// Guarda, como a última medição desta conta, a semanal cheia.
    pub(crate) fn no_limite(conta: &Conta) {
        semanal(conta, 100.0);
    }

    /// Guarda, como a última medição desta conta, a semanal em `pct`.
    pub(crate) fn semanal(conta: &Conta, pct: f64) {
        let mut c = le_cache();
        let semanal = Janela { label: "7d".into(), title: "Semanal (7 dias)".into(), percent: pct, resets_at: Some(agora() + 86_400.0) };
        let reading = Leitura { windows: vec![semanal], limit_reached: pct >= 100.0 };
        c.contas.insert(id(conta), Registro { reading: Some(reading), measured_at: Some(agora()), ..Default::default() });
        grava_cache(&c);
    }

    /// A medição da conta agora: a janela de 5 h e a semanal, com o gasto de cada uma.
    pub(crate) fn medida(conta: &Conta, cinco: f64, semanal: f64) {
        medida_de_ha(conta, cinco, semanal, 0.0);
    }

    /// O mesmo, medido há `ha` segundos.
    pub(crate) fn medida_de_ha(conta: &Conta, cinco: f64, semanal: f64, ha: f64) {
        let mut c = le_cache();
        let janela = |label: &str, percent: f64, daqui: f64| Janela { label: label.into(), title: String::new(), percent, resets_at: Some(agora() + daqui) };
        let windows = vec![janela("5h", cinco, 3600.0), janela("7d", semanal, 86_400.0)];
        let reading = Leitura { windows, limit_reached: cinco >= 100.0 || semanal >= 100.0 };
        c.contas.insert(id(conta), Registro { reading: Some(reading), measured_at: Some(agora() - ha), ..Default::default() });
        grava_cache(&c);
    }

    /// Os endpoints de consumo nesta máquina: `responde` decide por pedido, e
    /// a lista guarda todos.
    pub(crate) fn servidor(responde: impl Fn(&Pedido) -> Resposta + Send + 'static) -> Arc<Mutex<Vec<Pedido>>> {
        let pedidos = Arc::new(Mutex::new(Vec::new()));
        let guarda = pedidos.clone();
        let ouvinte = TcpListener::bind("127.0.0.1:0").unwrap();
        let porta = ouvinte.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for conexao in ouvinte.incoming() {
                let Ok(mut c) = conexao else { continue };
                let mut buf = [0u8; 8192];
                let n = c.read(&mut buf).unwrap_or(0);
                let mut lido = buf[..n].to_vec();
                // O corpo de um POST pode chegar depois do cabeçalho.
                let fim_do_cabecalho = |b: &[u8]| b.windows(4).position(|w| w == b"\r\n\r\n").map(|i| i + 4);
                if let Some(inicio) = fim_do_cabecalho(&lido) {
                    let cab = String::from_utf8_lossy(&lido[..inicio]).to_ascii_lowercase();
                    let tamanho = cab
                        .lines()
                        .find_map(|l| l.strip_prefix("content-length:").and_then(|v| v.trim().parse::<usize>().ok()))
                        .unwrap_or(0);
                    while lido.len() < inicio + tamanho {
                        let n = c.read(&mut buf).unwrap_or(0);
                        if n == 0 {
                            break;
                        }
                        lido.extend_from_slice(&buf[..n]);
                    }
                }
                let texto = String::from_utf8_lossy(&lido).to_string();
                let caminho = texto.split_whitespace().nth(1).unwrap_or("").to_string();
                let cabecalhos: HashMap<String, String> = texto
                    .lines()
                    .skip(1)
                    .filter_map(|l| l.split_once(':'))
                    .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
                    .collect();
                let p = Pedido {
                    caminho,
                    token: cabecalhos.get("authorization").and_then(|a| a.strip_prefix("Bearer ")).unwrap_or("").into(),
                    conta: cabecalhos.get("chatgpt-account-id").cloned(),
                    corpo: texto.split_once("\r\n\r\n").map(|(_, c)| c.to_string()).unwrap_or_default(),
                };
                let (status, extras, corpo) = responde(&p);
                guarda.lock().unwrap().push(p);
                let mut r = format!("HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n", corpo.len());
                for (k, v) in extras {
                    r.push_str(&format!("{k}: {v}\r\n"));
                }
                r.push_str("\r\n");
                r.push_str(&corpo);
                let _ = c.write_all(r.as_bytes());
            }
        });
        // SAFETY: chamado com a casa (e a trava) de pé.
        unsafe {
            std::env::set_var("KEEP_IA_CLAUDE_URL", format!("http://127.0.0.1:{porta}/claude"));
            std::env::set_var("KEEP_IA_CODEX_URL", format!("http://127.0.0.1:{porta}/codex"));
        }
        pedidos
    }

    fn quantos(p: &Arc<Mutex<Vec<Pedido>>>) -> usize {
        p.lock().unwrap().len()
    }

    fn zera_o_clique() {
        let mut c = le_cache();
        c.ultimo_clique = 0.0;
        grava_cache(&c);
    }

    const CHEIA: &str = r#"{"five_hour":{"utilization":12},"seven_day":{"utilization":100}}"#;
    const CODEX: &str = r#"{"rate_limit":{"primary_window":{"used_percent":30,"limit_window_seconds":18000}}}"#;

    #[test]
    fn a_rodada_mede_as_devidas_e_respeita_as_pausas() {
        let c = casa("uso-rodada");
        perfis(&[("segredo-ana", "u-1", "ana@x.com"), ("segredo-bia", "u-2", "bia@y.com")]);
        c.global("segredo-ana", "r");
        c.fixa("k-2", Some(("segredo-bia", "r")), Some(("bia", "bia@y.com", "u-2")));
        c.codex(&c.raiz.join(".codex"), "ana@x.com", "acct-1");
        let pedidos = servidor(|p| match (p.caminho.as_str(), p.token.as_str()) {
            ("/claude", "segredo-ana") => (200, vec![], CHEIA.into()),
            ("/claude", _) => (429, vec![("Retry-After", "120".into())], String::new()),
            _ => (200, vec![], CODEX.into()),
        });

        let l = medir(false, None);
        assert_eq!(l.iter().map(|l| l.account.order_key.as_str()).collect::<Vec<_>>(), ["claude:ana", "claude:bia", "gpt:principal"]);
        assert_eq!(quantos(&pedidos), 3);
        assert!(l[0].reading.is_some() && l[0].measured_at.is_some() && l[0].problem.is_none());
        assert!(!l[0].disponivel(), "a semanal a 100% tira a conta da fila");
        assert!(l[1].problem.as_deref().is_some_and(|p| p.starts_with("consultas demais (HTTP 429); tenta de novo ")), "{:?}", l[1].problem);
        assert!(l[1].disponivel(), "sem leitura, o benefício da dúvida");
        assert!(l[2].disponivel());
        assert_eq!(pedidos.lock().unwrap().iter().find(|p| p.caminho == "/codex").and_then(|p| p.conta.clone()).as_deref(), Some("acct-1"));

        medir(false, None);
        assert_eq!(quantos(&pedidos), 3, "medidas há pouco e uma em pausa: ninguém pergunta");

        medir(true, None);
        assert_eq!(quantos(&pedidos), 5, "o clique mede de novo, menos a do 429");
        medir(true, None);
        assert_eq!(quantos(&pedidos), 5, "dois cliques em 15 s valem um");
        zera_o_clique();
        medir(false, Some("claude:bia"));
        medir(true, Some("claude:bia"));
        assert_eq!(quantos(&pedidos), 5, "nem pedida pelo nome a do 429 pergunta antes da hora");

        let guardado = std::fs::read_to_string(caminhos::estado().join("uso.json")).unwrap();
        assert!(!guardado.contains("segredo"), "o cache não guarda token");
        let cache = em_cache();
        assert_eq!(cache.len(), 3);
        assert!(cache[1].problem.as_deref().is_some_and(|p| p.contains("HTTP 429")));
        assert_eq!(cache[0].reading.as_ref().map(|l| l.windows.len()), Some(2));
    }

    #[test]
    fn no_limite_aos_99_da_semanal_ou_da_sessao_ate_o_recomeco() {
        // 07h53 de 10/12/2026: a semanal medida em 99% e as abas já com "You've hit your weekly limit"; o rodapé só
        // dizia "no limite" aos 100%.
        let t = 1_900_000_000.0;
        let linha = |rotulo: &str, pct: f64, recomeca: f64, limite: bool, idade: f64| {
            let mut l = crate::abas::testes::linha(Motor::Claude, "ana", &[(rotulo, recomeca)]);
            let r = l.reading.as_mut().unwrap();
            r.windows[0].percent = pct;
            r.limit_reached = limite;
            l.measured_at = Some(t - idade);
            l
        };
        let json = |l: &Linha| linhas_json(std::slice::from_ref(l), t)[0]["noLimite"].as_bool();
        assert_eq!(json(&linha("7d", 99.0, t + 3600.0, false, 40.0)), Some(true), "a semanal aos 99%");
        assert_eq!(json(&linha("5h", 100.0, t + 3600.0, false, 40.0)), Some(true), "a sessão cheia");
        assert_eq!(json(&linha("7d", 98.0, t + 3600.0, false, 40.0)), Some(false));
        assert_eq!(json(&linha("7d", 99.0, t - 60.0, false, 4000.0)), Some(false), "a semana já recomeçou");
        assert_eq!(json(&linha("Fable", 100.0, t + 3600.0, false, 40.0)), Some(false), "a barra de um modelo não esgota a conta");
        assert_eq!(json(&linha("7d", 50.0, t + 3600.0, true, 60.0)), Some(true), "o serviço dizendo que está no limite");
        assert_eq!(json(&linha("7d", 50.0, t + 3600.0, true, 1500.0)), Some(false), "numa leitura de mais de 20 min, não");
    }

    #[test]
    fn o_clique_espera_a_rodada_de_outro_processo_e_mede_depois_dela() {
        // 10/12/2026: o clique que chegava com a sincronização medindo devolvia o cache, e o rodapé seguia com o
        // número de antes. Agora ele espera a outra rodada soltar a trava e mede.
        let c = casa("uso-clique-espera");
        perfis(&[("segredo-ana", "u-1", "ana@x.com")]);
        c.global("segredo-ana", "r");
        let pedidos = servidor(|_| (200, vec![], CHEIA.into()));
        medir(false, None);
        assert_eq!(quantos(&pedidos), 1);
        zera_o_clique();
        let outra = Trava::pega().expect("a trava da outra rodada");
        let solta = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(600));
            drop(outra);
        });
        let inicio = std::time::Instant::now();
        let l = medir(true, None);
        let levou = inicio.elapsed();
        solta.join().unwrap();
        assert!(levou >= Duration::from_millis(500), "o clique esperou a outra rodada: {levou:?}");
        assert_eq!(quantos(&pedidos), 2, "e mediu depois dela");
        assert!(l[0].measured_at.is_some_and(|m| agora() - m < 5.0));
        // Sem clique, a rodada que acha a trava ocupada não espera: devolve o que há.
        let _outra = Trava::pega().unwrap();
        let inicio = std::time::Instant::now();
        zera_o_clique();
        medir(false, Some("claude:ana"));
        assert!(inicio.elapsed() < Duration::from_millis(400));
        assert_eq!(quantos(&pedidos), 2);
    }

    #[test]
    fn sem_credencial_ou_com_acesso_vencido_nao_vai_a_rede() {
        let c = casa("uso-vencido");
        perfis(&[("segredo-velho", "u-1", "ana@x.com")]);
        c.global_ate("segredo-velho", "r", crate::contas::donos::agora_ms() - 3_600_000);
        c.fixa("k-2", None, Some(("bia", "bia@y.com", "u-2")));
        let pedidos = servidor(|_| (200, vec![], CHEIA.into()));
        let l = medir(true, None);
        assert_eq!(quantos(&pedidos), 0);
        let problemas: Vec<&str> = l.iter().filter_map(|l| l.problem.as_deref()).collect();
        assert_eq!(problemas.len(), 2, "{problemas:?}");
        assert!(problemas[0].starts_with("acesso vencido ") && problemas[0].ends_with("; renova sozinho ao usar"), "{problemas:?}");
        assert_eq!(problemas[1], "sem credencial salva");
    }

    #[test]
    fn recusa_e_resposta_estranha_viram_problema_com_pausa() {
        let c = casa("uso-recusa");
        perfis(&[("segredo-ana", "u-1", "ana@x.com")]);
        c.global("segredo-ana", "r");
        let pedidos = servidor(|_| (401, vec![], String::new()));
        let l = medir(false, None);
        assert_eq!(l[0].problem.as_deref(), Some("o serviço recusou o acesso (HTTP 401); renova sozinho ao usar"));
        medir(false, None);
        assert_eq!(quantos(&pedidos), 1, "a recusa espera o período");
        zera_o_clique();
        medir(true, None);
        assert_eq!(quantos(&pedidos), 2, "mas o clique passa por cima");
    }

    #[test]
    fn o_momento_fala_em_hoje_amanha_ou_na_data() {
        let meio_dia = Local::now()
            .date_naive()
            .and_hms_opt(12, 0, 0)
            .and_then(|d| d.and_local_timezone(Local).single())
            .unwrap()
            .timestamp() as f64;
        assert_eq!(momento(meio_dia + 1800.0, meio_dia), "hoje às 12:30");
        assert_eq!(momento(meio_dia + 86400.0, meio_dia), "amanhã às 12:00");
        assert_eq!(momento(meio_dia - 86400.0, meio_dia), "ontem às 12:00");
        assert!(momento(meio_dia + 3.0 * 86400.0, meio_dia).starts_with("em "));
    }

    #[test]
    fn o_claude_le_as_janelas_gerais_e_as_do_modelo() {
        let corpo = br#"{"five_hour":{"utilization":12.0,"resets_at":"2026-10-04T05:00:00.123456+00:00"},
            "seven_day":{"utilization":100,"resets_at":"2026-10-05T07:00:00+00:00"},
            "limits":[{"kind":"weekly_scoped","percent":40,"scope":{"model":{"display_name":"Fable"}}}],
            "extra_usage":{"is_enabled":false,"utilization":3}}"#;
        let l = ler_claude(corpo).unwrap();
        let rotulos: Vec<&str> = l.windows.iter().map(|j| j.label.as_str()).collect();
        assert_eq!(rotulos, ["5h", "7d", "Fable"]);
        assert!(l.limit_reached, "a semanal a 100% fecha a conta");
        assert_eq!(l.windows[0].resets_at, Some(1_791_090_000.0));
    }

    #[test]
    fn o_claude_antigo_le_opus_e_sonnet() {
        let corpo = br#"{"five_hour":{"utilization":0},"seven_day":{"utilization":1},"seven_day_opus":{"utilization":5}}"#;
        let l = ler_claude(corpo).unwrap();
        assert_eq!(l.windows.iter().map(|j| j.label.as_str()).collect::<Vec<_>>(), ["5h", "7d", "Opus"]);
        assert!(!l.limit_reached);
        assert_eq!(l.windows[0].percent, 0.0, "zero por cento é uma janela, não um booleano");
    }

    #[test]
    fn o_codex_nomeia_as_janelas_pela_duracao() {
        let corpo = br#"{"rate_limit":{"limit_reached":false,
            "primary_window":{"used_percent":30,"limit_window_seconds":18000,"reset_at":1791090000},
            "secondary_window":{"used_percent":100,"limit_window_seconds":604800}},
            "additional_rate_limits":[{"limit_name":"GPT-5","rate_limit":{"primary_window":{"used_percent":100,"limit_window_seconds":604800}}}]}"#;
        let l = ler_codex(corpo).unwrap();
        let rotulos: Vec<&str> = l.windows.iter().map(|j| j.label.as_str()).collect();
        assert_eq!(rotulos, ["5h", "7d", "GPT-5 7d"]);
        assert!(l.limit_reached, "a semanal do plano a 100% fecha");
    }

    #[test]
    fn a_conta_desligada_e_cheia_para_o_keep_e_segue_medida() {
        let t = 1_900_000_000.0;
        let mut l = crate::abas::testes::linha(Motor::Claude, "claude:x", &[("7d", t + 3600.0)]);
        l.reading.as_mut().unwrap().windows[0].percent = 5.0;
        assert!(l.disponivel_em(t) && !l.reservada_em(t), "ligada, com folga: livre");
        l.account.off = true;
        assert!(!l.disponivel_em(t) && l.reservada_em(t), "desligada: nenhuma conversa fora do Fable a usa");
        assert!(l.disponivel_para(t, true) && !l.reservada_para(t, true), "a conversa no Fable segue a chavinha dele");
        l.account.fable_off = true;
        assert!(!l.disponivel_para(t, true) && l.reservada_para(t, true), "as duas desligadas: nenhuma conversa");
        l.account.off = false;
        assert!(l.disponivel_em(t) && !l.disponivel_para(t, true), "só o Fable desligado: as outras a usam");
        l.account.off = true;
        assert!(l.reading.is_some(), "a medição continua");
        l.reading = None;
        assert!(!l.disponivel_em(t) && !l.disponivel_para(t, true), "nem sem medição");
    }

    #[test]
    fn a_conta_desligada_por_inteiro_nao_recebe_conversa_nenhuma() {
        let t = 1_900_000_000.0;
        let com = |motor: Motor, off: bool, fable_off: bool, barra: bool| {
            let janelas: &[(&str, f64)] = if barra { &[("7d", t + 3600.0), ("Fable", t + 3600.0)] } else { &[("7d", t + 3600.0)] };
            let mut l = crate::abas::testes::linha(motor, "x", janelas);
            l.account.off = off;
            l.account.fable_off = fable_off;
            l
        };
        // Só o Fable ligado, com a barra dele: a escolha da pessoa vale (o modelo acompanha a conta), e das conversas
        // que seguem a ordem só a do Fable a usa.
        let so_fable = com(Motor::Claude, true, false, true);
        assert!(so_fable.usavel(None) && so_fable.usavel(Some(true)) && !so_fable.usavel(Some(false)));
        // Sem a barra do Fable (o serviço não lhe dá o Fable, e o rodapé não mostra a chavinha), a geral é tudo.
        assert!(!com(Motor::Claude, true, false, false).usavel(None));
        // As duas desligadas: nenhuma conversa.
        let nada = com(Motor::Claude, true, true, true);
        assert!(!nada.usavel(None) && !nada.usavel(Some(true)) && !nada.usavel(Some(false)));
        // A geral ligada: a conta recebe, e a conversa no Fable segue a chavinha dele.
        let sem_fable = com(Motor::Claude, false, true, true);
        assert!(sem_fable.usavel(None) && sem_fable.usavel(Some(false)) && !sem_fable.usavel(Some(true)));
        // O GPT não tem Fable: vale só a geral.
        let gpt = com(Motor::Codex, true, false, false);
        assert!(!gpt.usavel(None) && !gpt.usavel(Some(true)) && !gpt.usavel(Some(false)));
        assert!(com(Motor::Codex, false, false, false).usavel(None));
        // O JSON do `uso` diz a desligada por inteiro, para o menu da aba não a oferecer.
        let json = linhas_json(&[nada, so_fable, gpt], t);
        let desligadas: Vec<Option<bool>> = json.iter().map(|l| l["desligada"].as_bool()).collect();
        assert_eq!(desligadas, [Some(true), Some(false), Some(true)]);
    }

    #[test]
    fn o_teto_da_semanal_tira_a_conta_da_fila_antes_dos_100() {
        let t = 1_900_000_000.0;
        let com = |rotulo: &str, pct: f64, teto: Option<f64>, recomeca: f64| {
            let mut l = crate::abas::testes::linha(Motor::Claude, "claude:x", &[(rotulo, recomeca)]);
            l.reading.as_mut().unwrap().windows[0].percent = pct;
            l.account.weekly_cap = teto;
            l
        };
        let depois = t + 3600.0;
        assert!(!com("7d", 85.0, Some(80.0), depois).disponivel_em(t), "acima do teto: cheia para o Keep");
        assert!(com("7d", 85.0, Some(80.0), depois).reservada_em(t));
        assert!(!com("7d", 80.0, Some(80.0), depois).disponivel_em(t), "no teto também");
        assert!(com("7d", 79.9, Some(80.0), depois).disponivel_em(t), "abaixo do teto, livre");
        assert!(com("7d", 85.0, None, depois).disponivel_em(t), "sem teto, só os 100% tiram da fila");
        assert!(!com("7d", 85.0, None, depois).reservada_em(t));
        assert!(com("7d", 85.0, Some(80.0), t - 1.0).disponivel_em(t), "a medição de antes do recomeço não vale");
        assert!(com("5h", 85.0, Some(80.0), depois).disponivel_em(t), "o teto é só da semanal");
        let mut sem_leitura = com("7d", 85.0, Some(80.0), depois);
        sem_leitura.reading = None;
        assert!(sem_leitura.disponivel_em(t), "sem medição, o benefício da dúvida");
        // O teto sozinho, sem as chavinhas: a chavinha desligada não é teto, e o teto vale para qualquer modelo.
        let mut desligada = com("7d", 10.0, Some(80.0), depois);
        desligada.account.off = true;
        assert!(desligada.reservada_em(t) && !desligada.acima_do_teto(t), "desligada, abaixo do teto");
        let mut so_fable = com("7d", 85.0, Some(80.0), depois);
        so_fable.account.off = true;
        assert!(so_fable.acima_do_teto(t) && so_fable.reservada_para(t, true), "o Fable ligado não segura o teto");
        assert!(!sem_leitura.acima_do_teto(t) && !com("7d", 85.0, None, depois).acima_do_teto(t));
        // O JSON do `uso` leva a decisão, para quem roda o Claude fora das abas.
        let json = linhas_json(&[com("7d", 85.0, Some(80.0), depois), com("7d", 79.0, Some(80.0), depois)], t);
        assert_eq!((json[0]["disponivel"].as_bool(), json[0]["reservada"].as_bool()), (Some(false), Some(true)));
        assert_eq!((json[1]["disponivel"].as_bool(), json[1]["reservada"].as_bool()), (Some(true), Some(false)));
        assert_eq!(json[0]["account"]["weeklyCap"].as_f64(), Some(80.0));
        assert!(json[0]["reading"]["windows"].is_array(), "o resto da linha segue como era");
    }

    #[test]
    fn folga_so_com_medicao_recente_e_sem_janela_no_fim() {
        let t = 1_900_000_000.0;
        let com = |janelas: &[(&str, f64)], medida_ha: Option<f64>| {
            let mut l = crate::abas::testes::linha(Motor::Claude, "claude:x", &[]);
            l.reading.as_mut().unwrap().windows = janelas
                .iter()
                .map(|(rotulo, pct)| Janela { label: (*rotulo).into(), title: String::new(), percent: *pct, resets_at: Some(t + 3600.0) })
                .collect();
            l.measured_at = medida_ha.map(|ha| t - ha);
            l
        };
        assert_eq!(com(&[("5h", 10.0), ("7d", 50.0)], Some(60.0)).folga_para(t, false), Folga::Tem);
        // A janela no fim, medida há pouco ou há muito: cheia. O 99% também: o serviço dá inteiros.
        assert_eq!(com(&[("5h", 10.0), ("7d", 100.0)], Some(60.0)).folga_para(t, false), Folga::Cheia);
        assert_eq!(com(&[("5h", 100.0)], Some(7200.0)).folga_para(t, false), Folga::Cheia);
        assert_eq!(com(&[("7d", 99.0)], Some(60.0)).folga_para(t, false), Folga::Cheia);
        assert_eq!(com(&[("7d", 98.0)], Some(60.0)).folga_para(t, false), Folga::Tem);
        // Sem medição, ou com ela velha (um 429 segura a leitura): não se sabe.
        assert_eq!(com(&[("7d", 10.0)], Some(MEDIDA_VALE + 1.0)).folga_para(t, false), Folga::Desconhecida);
        assert_eq!(com(&[("7d", 10.0)], None).folga_para(t, false), Folga::Desconhecida);
        let mut sem_leitura = com(&[], Some(60.0));
        sem_leitura.reading = None;
        assert_eq!(sem_leitura.folga_para(t, false), Folga::Desconhecida);
        assert!(sem_leitura.disponivel_em(t), "a disponibilidade segue com o benefício da dúvida");
        // A barra do Fable vale só para a conversa no Fable.
        let fable_cheio = com(&[("7d", 10.0), ("Fable", 100.0)], Some(60.0));
        assert_eq!((fable_cheio.folga_para(t, true), fable_cheio.folga_para(t, false)), (Folga::Cheia, Folga::Tem));
        // O serviço dizendo que está no limite, numa leitura recente.
        let mut no_limite = com(&[("7d", 10.0)], Some(60.0));
        no_limite.reading.as_mut().unwrap().limit_reached = true;
        assert_eq!(no_limite.folga_para(t, false), Folga::Cheia);
        // O login com aviso e a chavinha desligada: cheia, com qualquer medição.
        let mut aviso = com(&[("7d", 10.0)], Some(60.0));
        aviso.account.warning = Some("login recusado".into());
        assert_eq!(aviso.folga_para(t, false), Folga::Cheia);
        let mut desligada = com(&[("7d", 10.0)], None);
        desligada.account.off = true;
        assert_eq!(desligada.folga_para(t, false), Folga::Cheia);
    }

    /// O que reler a conversa inteira gasta ("about 5% of your 5-hour usage limit") cabe na janela dita, antes do fim.
    #[test]
    fn o_custo_cabe_so_antes_do_fim_da_janela() {
        let t = 1_900_000_000.0;
        let mut l = crate::abas::testes::linha(Motor::Claude, "claude:x", &[]);
        let janela = |rotulo: &str, pct: f64, recomeca: f64| Janela { label: rotulo.into(), title: String::new(), percent: pct, resets_at: Some(recomeca) };
        l.reading.as_mut().unwrap().windows = vec![janela("5h", 90.0, t + 3600.0), janela("7d", 40.0, t + 86_400.0)];
        assert!(l.cabe("5h", 5.0, t) && l.cabe("7d", 50.0, t));
        assert!(!l.cabe("5h", 9.0, t), "90 + 9 chega ao fim (99)");
        assert!(!l.cabe("7d", 60.0, t));
        // A janela que já recomeçou está vazia; a que a medição não traz, também.
        assert!(l.cabe("5h", 50.0, t + 7200.0));
        assert!(l.cabe("Fable", 50.0, t));
    }

    #[test]
    fn a_reserva_usa_o_primeiro_reset_semanal_inclusive_da_propria_conta() {
        liga_a_reserva();
        let t = 1_900_000_000.0;
        let linha = |motor: Motor, apelido: &str, pct: f64, horas: f64| {
            let mut l = crate::abas::testes::linha(motor, apelido, &[("7d", t + horas * 3600.0), ("5h", t + 1800.0)]);
            l.account.aliases = vec![apelido.into()];
            l.account.order_key = motor.chave(apelido);
            l.measured_at = Some(t - 60.0);
            l.reading.as_mut().unwrap().windows[0].percent = pct;
            l
        };
        let destino = |fila: &[Linha]| destino_ao_subir(fila, t, 120, false, true, false, |_| true).map(|c| c.order_key.clone());
        let principal = linha(Motor::Claude, "principal", 100.0, 20.4);
        let reserva = linha(Motor::Claude, "reserva", 88.0, 82.0);
        let gpt = linha(Motor::Codex, "principal", 5.0, 1.0);
        let mut fila = vec![gpt, principal, reserva];
        assert_eq!(minutos_ate_reset(&fila, t), Some(1224.0), "nem a janela de 5 h nem o GPT contam");
        assert_eq!(destino(&fila).as_deref(), Some("claude:reserva"), "round(1224 ÷ 120) = 10; sobram dois pontos");
        // A mesma janela vale para a primeira conta, mesmo que ela seja a candidata.
        fila[1].reading.as_mut().unwrap().windows[0].percent = 89.0;
        assert_eq!(destino(&fila).as_deref(), Some("claude:principal"), "restam 11 pontos; não arredondar para cima");
        fila[1].reading.as_mut().unwrap().windows[0].percent = 90.0;
        fila[2].reading.as_mut().unwrap().windows[0].percent = 90.0;
        assert_eq!(destino(&fila).as_deref(), Some("gpt:principal"), "igual à reserva já não pode gastar");
        fila[2].account.minutes_per_percent = Some(180);
        assert_eq!(destino(&fila).as_deref(), Some("claude:reserva"), "com 180 min por 1%, a reserva cai para 7");
        fila[2].account.minutes_per_percent = None;
        fila[0].account.off = true;
        assert_eq!(destino(&fila).as_deref(), Some("claude:principal"), "GPT desligado nunca entra; sem ele, a reserva cede, na ordem");
        fila[1].reading.as_mut().unwrap().windows[0].percent = 100.0;
        assert_eq!(destino(&fila).as_deref(), Some("claude:reserva"), "a cheia não entra nem quando a reserva cede");
        fila[2].reading.as_mut().unwrap().windows[0].percent = 5.0;
        fila[2].measured_at = Some(t - MEDIDA_VALE - 1.0);
        assert_eq!(destino(&fila).as_deref(), Some("claude:reserva"), "a leitura velha não dá folga, mas a ligada disponível recebe");
        fila[2].account.minutes_per_percent = Some(0);
        assert_eq!(destino(&fila).as_deref(), Some("claude:reserva"));
        fila[2].measured_at = Some(t - MEDIDA_VALE);
        fila[2].reading = None;
        assert_eq!(destino(&fila).as_deref(), Some("claude:reserva"), "sem leitura, também: benefício da dúvida");
        fila[2].account.off = true;
        assert_eq!(destino(&fila), None, "nenhuma ligada disponível: a conversa espera");
        fila[2].account.off = false;
        fila[1].reading.as_mut().unwrap().windows[0].percent = 90.0;

        fila[0].account.off = false;
        fila[1].account.off = true;
        fila[1].account.fable_off = true;
        fila[2] = linha(Motor::Claude, "reserva", 88.0, 82.0);
        assert_eq!(minutos_ate_reset(&fila, t), Some(4920.0), "a desligada não encurta a reserva");
        assert_eq!(destino(&fila).as_deref(), Some("gpt:principal"));
        fila[2].account.minutes_per_percent = Some(0);
        assert_eq!(destino(&fila).as_deref(), Some("claude:reserva"));
        fila[2].account.weekly_cap = Some(88.0);
        assert_eq!(destino(&fila).as_deref(), Some("gpt:principal"), "o teto semanal ainda vale");

        let destino_geral = |fila: &[Linha]| destino_ao_subir(fila, t, 120, false, true, true, |_| true).map(|c| c.order_key.clone());
        fila[2].account.minutes_per_percent = None;
        fila[2].reading.as_mut().unwrap().windows[0].percent = 99.9;
        assert_eq!(destino_geral(&fila).as_deref(), Some("claude:reserva"), "a geral aproveita qualquer cota, acima do teto e na reserva");
        assert_eq!(destino(&fila).as_deref(), Some("gpt:principal"), "as outras abas continuam respeitando os limiares");
        fila[2].reading.as_mut().unwrap().windows[0].percent = 100.0;
        assert_eq!(destino_geral(&fila).as_deref(), Some("gpt:principal"), "quando a cota acaba, vale a alternativa");
        fila[2].reading = None;
        assert_eq!(destino_geral(&fila).as_deref(), Some("claude:reserva"), "sem leitura, não se presume que a cota acabou");
        fila[2].account.off = true;
        assert_eq!(destino_geral(&fila).as_deref(), Some("gpt:principal"), "a chavinha continua valendo para a geral");
    }

    /// A reserva de ritmo desligada a pedido em 13/12 (`RESERVA_DE_RITMO`): os testes da conta dela a ligam no seu fio.
    pub(crate) fn liga_a_reserva() {
        RESERVA_NO_TESTE.with(|c| c.set(true));
    }

    #[test]
    fn a_reserva_desligada_nao_pesa_na_escolha() {
        // 13/12/2026: o cenário de 09/12 (Tempo de 1% em 200 min, a IA·2 em 70%, 30 pontos contra 33 de reserva) sem a
        // reserva: a IA·2 tem folga, e a outra mais abaixo na fila já não passa à frente dela.
        let t = 1_900_000_000.0;
        let linha = |apelido: &str, pct: f64, horas: f64| {
            let mut l = crate::abas::testes::linha(Motor::Claude, apelido, &[("7d", t + horas * 3600.0)]);
            l.account.order_key = Motor::Claude.chave(apelido);
            l.measured_at = Some(t - 60.0);
            l.reading.as_mut().unwrap().windows[0].percent = pct;
            l
        };
        let fila = vec![linha("primeira", 99.0, 111.0), linha("assinaturas", 70.0, 116.0), linha("folgada", 10.0, 116.0)];
        assert_eq!(fila[1].folga_de_ritmo(t, minutos_ate_reset(&fila, t), 200), Folga::Tem);
        let destino = destino_ao_subir(&fila, t, 200, false, false, false, |_| true).map(|c| c.order_key.clone());
        assert_eq!(destino.as_deref(), Some("claude:assinaturas"));
    }

    #[test]
    fn a_reserva_cede_quando_so_ela_separa_a_conversa_de_uma_conta_ligada() {
        liga_a_reserva();
        // 09/12/2026, Tempo de 1% em 200 min: a IA·1 em 99%, a IA·2 ligada em 70% (30 pontos contra a reserva de 33), a
        // IA·3 e o GPT desligados. A fila, o `keep nova` e o acordar paravam "aguardando a escolha de uma conta".
        let t = 1_900_000_000.0;
        let linha = |motor: Motor, apelido: &str, pct: f64, horas: f64| {
            let mut l = crate::abas::testes::linha(motor, apelido, &[("7d", t + horas * 3600.0)]);
            l.account.order_key = motor.chave(apelido);
            l.measured_at = Some(t - 60.0);
            l.reading.as_mut().unwrap().windows[0].percent = pct;
            l
        };
        let destino = |fila: &[Linha]| destino_ao_subir(fila, t, 200, false, true, false, |_| true).map(|c| c.order_key.clone());
        let mut ia3 = linha(Motor::Claude, "reserva", 10.0, 7.0);
        ia3.account.off = true;
        let mut gpt = linha(Motor::Codex, "principal", 48.0, 70.0);
        gpt.account.off = true;
        let mut fila = vec![linha(Motor::Claude, "emilia", 99.0, 111.0), linha(Motor::Claude, "assinaturas", 70.0, 116.0), ia3, gpt];
        assert_eq!(fila[1].folga_de_ritmo(t, minutos_ate_reset(&fila, t), 200), Folga::Cheia, "a IA·2 está na reserva");
        assert_eq!(destino(&fila).as_deref(), Some("claude:assinaturas"));
        // A reserva ainda ordena: uma fora dela vem antes, mesmo mais abaixo na fila; e a desligada nunca entra.
        fila.push(linha(Motor::Claude, "folgada", 10.0, 116.0));
        assert_eq!(destino(&fila).as_deref(), Some("claude:folgada"));
        fila[4].account.off = true;
        fila[1].account.off = true;
        assert_eq!(destino(&fila), None);
    }

    #[test]
    fn com_cota_numa_ligada_a_conversa_nao_espera() {
        liga_a_reserva();
        // 10/12/2026: a conversa no Fable sem conta com ele, e o GPT ligado sem leitura recente, esperavam conta.
        let t = 1_900_000_000.0;
        let linha = |motor: Motor, apelido: &str, pct: f64| {
            let mut l = crate::abas::testes::linha(motor, apelido, &[("7d", t + 36_000.0)]);
            l.account.aliases = vec![apelido.into()];
            l.account.order_key = motor.chave(apelido);
            l.measured_at = Some(t - 60.0);
            l.reading.as_mut().unwrap().windows[0].percent = pct;
            l
        };
        let destino = |fila: &[Linha], fable| destino_ao_subir(fila, t, 120, fable, true, false, |_| true).map(|c| c.order_key.clone());
        // 99% é o limite: o serviço já recusa ali.
        let mut fila = vec![linha(Motor::Claude, "ana", 99.0), linha(Motor::Claude, "bia", 10.0)];
        fila[1].account.fable_off = true;
        assert_eq!(destino(&fila, true).as_deref(), Some("claude:bia"), "no Fable, sem conta com ele: a ligada fora dele");
        // Com o Fable numa, é nela, mesmo na reserva de ritmo e com a outra fora dela: 600 min ÷ 120 = 5 pontos.
        fila[0].reading.as_mut().unwrap().windows[0].percent = 95.0;
        assert_eq!(destino(&fila, false).as_deref(), Some("claude:bia"));
        assert_eq!(destino(&fila, true).as_deref(), Some("claude:ana"));
        // O GPT ligado sem leitura recente vem depois de todo Claude ligado, e antes de esperar.
        fila.push(linha(Motor::Codex, "principal", 5.0));
        fila[2].measured_at = None;
        assert_eq!(destino(&fila, false).as_deref(), Some("claude:bia"));
        fila[0].account.off = true;
        fila[1].account.off = true;
        assert_eq!(destino(&fila, false).as_deref(), Some("gpt:principal"));
        fila[2].reading.as_mut().unwrap().windows[0].percent = 99.0;
        fila[2].measured_at = Some(t - 60.0);
        assert_eq!(destino(&fila, false), None, "o GPT no limite também não");
        fila[2].reading.as_mut().unwrap().windows[0].percent = 5.0;
        fila[2].account.off = true;
        assert_eq!(destino(&fila, false), None, "desligada, nunca");
    }

    #[test]
    fn um_limite_extra_cheio_nao_fecha_a_conta() {
        let corpo = br#"{"rate_limit":{"primary_window":{"used_percent":10,"limit_window_seconds":18000}},
            "additional_rate_limits":[{"limit_name":"GPT-5","rate_limit":{"limit_reached":true,"primary_window":{"used_percent":100,"limit_window_seconds":604800}}}]}"#;
        assert!(!ler_codex(corpo).unwrap().limit_reached);
    }
}
