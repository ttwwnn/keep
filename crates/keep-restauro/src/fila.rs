//! A fila das abas novas que a memória segurou (pedido de 25/11/2026).
//!
//! `keep nova` (a aba geral abrindo trabalho) não sobe uma conversa a mais com a memória apertada ou no teto de
//! conversas vivas (`memoria`): primeiro hiberna as paradas (`adormecer::abrir_vaga`) e, se ainda faltar, o pedido
//! entra aqui, e `keep nova` responde "na fila: memória cheia (U / T em uso, X livres, N conversas vivas)". O workspace que a pessoa
//! acaba de criar (`keep geral iniciar`) não espera (pedido de 04/12/2026): hiberna as paradas do mesmo jeito e o
//! Claude sobe já. A fila anda a cada 15 s (`keep continuar`, que os dois apps rodam), um pedido por rodada, quando
//! couber mais uma (a seguinte é medida já com a que abriu), e, enquanto espera memória, mede de novo a cada 3 s até
//! perto da rodada seguinte (pedido de 10/12/2026); a aba geral do workspace fica sabendo de cada pedido que
//! abriu, ou que saiu sem abrir, pelas novidades. O pedido espera a memória o tempo que for (pedido de 25/11/2026: o
//! que o Keep barrou abre assim que ela baixar); só sai sem abrir se não der para abrir (o workspace fechou, a pasta
//! sumiu), com aviso.
//!
//! A ordem é a da barra lateral (pedido de 04/12/2026: quem está acima tem prioridade): o workspace de cima primeiro
//! e, dentro dele, a aba de cima (a geral, que o app desenha no topo, antes); a aba nova entra no fim do workspace
//! dela; no mesmo lugar, quem chegou antes. A ordem é lida de novo a cada rodada: mexer na barra reordena a fila.
//!
//! A aba que o Keep hibernou pela memória (a rodada ou o lugar para uma aba nova) entra aqui também (pedido de
//! 27/11/2026): quando chegar a vez dela, com a mesma medida dos pedidos novos, a conversa acorda (`adormecer`). Sai
//! calada se acordou antes por outro caminho (a pessoa a mostrou) ou se o Keep reiniciou. A que não voltou por falta
//! de conta com cota (a pessoa a mostrou, ou o Keep a restaurou) fica marcada entre as hibernadas, e a fila a recolhe
//! na rodada seguinte (pedido de 10/12/2026).
//!
//! ```text
//! keep restauro fila    → os pedidos que esperam
//! ```

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use keep_ia::daemon;
use keep_ia::geral::Evento;

use crate::{Keepd, adormecer, memoria, nova};

const ARQUIVO: &str = "fila.json";
const REGISTRO: &str = "fila.log";
/// Entre duas rodadas que hibernam para a fila andar (medir é barato; hibernar lê a tela de cada aba).
const ENTRE_ALIVIOS_MS: u64 = 60_000;

/// O que espera memória.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "camelCase")]
pub enum Item {
    /// Uma conversa nova numa aba nova (`keep nova`).
    Nova { pedido: nova::Pedido },
    /// O Claude na primeira aba de um workspace novo, que vira a aba geral dele (`keep geral iniciar`); vale só no
    /// keepd em que a aba existe.
    Iniciar { workspace: String, aba: u32, keepd: Keepd },
    /// A conversa que o Keep hibernou pela memória, ou que não achou `conta` com cota, de volta na mesma aba; vale só
    /// no keepd em que a aba existe.
    Acordar {
        workspace: String,
        aba: u32,
        keepd: Keepd,
        #[serde(default)]
        conta: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NaFila {
    pub desde_ms: u64,
    pub item: Item,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Arquivo {
    #[serde(default)]
    itens: Vec<NaFila>,
    /// Quando a fila hibernou paradas por último, para andar.
    #[serde(default)]
    aliviou_ms: u64,
}

fn ler() -> Arquivo {
    crate::ler(&crate::pasta().join(ARQUIVO)).unwrap_or_default()
}

fn gravar(a: &Arquivo) -> Result<(), String> {
    crate::gravar(&crate::pasta().join(ARQUIVO), a).map_err(|e| format!("não gravei a fila: {e}"))
}

fn registrar(texto: &str) {
    use std::io::Write;
    let _ = std::fs::create_dir_all(crate::pasta());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(crate::pasta().join(REGISTRO)) {
        let _ = writeln!(f, "{}  {texto}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"));
    }
}

fn hora(ms: u64) -> String {
    use chrono::TimeZone;
    chrono::Local.timestamp_millis_opt(ms as i64).single().map(|t| t.format("%H:%M").to_string()).unwrap_or_default()
}

/// O workspace e o rótulo de um pedido, para as novidades e o registro.
fn de_quem(item: &Item) -> (String, String) {
    match item {
        Item::Nova { pedido } => {
            (pedido.workspace.clone().unwrap_or_default(), pedido.nome.clone().unwrap_or_else(|| "aba nova".into()))
        }
        Item::Iniciar { workspace, aba, .. } => (workspace.clone(), format!("o Claude da aba {aba}, a geral do workspace novo")),
        Item::Acordar { workspace, aba, conta: true, .. } => (workspace.clone(), format!("a aba {aba}, à espera de conta com cota")),
        Item::Acordar { workspace, aba, .. } => (workspace.clone(), format!("a aba {aba}, hibernada pela memória")),
    }
}

/// O keepd de agora (sem ele, nenhum).
fn keepd_de_agora() -> Option<Keepd> {
    let lista = daemon::listar().ok()?;
    Some(crate::retrato::keepd_da_lista(&lista, &keep_ia::worktrees::ambiente::Ambiente::do_sistema()))
}

/// A ordem da barra lateral: os workspaces de cima para baixo e as abas de cada um. O que o app não guardou (ou guardou
/// para outro keepd) segue, depois, na ordem do keepd.
#[derive(Debug, Default)]
struct Barra {
    workspaces: Vec<String>,
    abas: HashMap<String, Vec<u32>>,
    /// Para achar a aba de cima de um painel.
    lista: Option<daemon::Retrato>,
}

/// O lugar de um item na fila: o workspace, a aba e quando chegou.
type Lugar = (usize, usize, u64);

impl Barra {
    fn agora() -> Barra {
        let Ok(lista) = daemon::listar() else { return Barra::default() };
        let amb = keep_ia::worktrees::ambiente::Ambiente::do_sistema();
        let keepd = crate::retrato::keepd_da_lista(&lista, &amb);
        let (workspaces, abas) = amb.app.as_deref().map(|p| do_app(p, &keepd)).unwrap_or_default();
        Barra::de(workspaces, abas, &crate::geral::do_keepd(&keepd), lista)
    }

    /// A ordem guardada pelo app, completada pela do keepd, com a aba geral de cada workspace no topo dele.
    fn de(mut workspaces: Vec<String>, mut abas: HashMap<String, Vec<u32>>, gerais: &[(String, u32)], lista: daemon::Retrato) -> Barra {
        for a in lista.abas.iter().filter(|a| !a.info.finished && a.info.split_of == 0) {
            if !workspaces.contains(&a.ws) {
                workspaces.push(a.ws.clone());
            }
            let ordem = abas.entry(a.ws.clone()).or_default();
            if !ordem.contains(&a.info.id) {
                ordem.push(a.info.id);
            }
        }
        for (ws, geral) in gerais {
            let ordem = abas.entry(ws.clone()).or_default();
            ordem.retain(|t| t != geral);
            ordem.insert(0, *geral);
        }
        Barra { workspaces, abas, lista: Some(lista) }
    }

    fn lugar(&self, f: &NaFila) -> Lugar {
        let ws_de = |ws: &str| self.workspaces.iter().position(|w| w == ws).unwrap_or(usize::MAX);
        let aba_de = |ws: &str, aba: u32| {
            let aba = self.lista.as_ref().map_or(aba, |l| adormecer::raiz(l, ws, aba));
            self.abas.get(ws).and_then(|o| o.iter().position(|t| *t == aba)).unwrap_or(usize::MAX)
        };
        match &f.item {
            // A aba nova entra no fim do workspace; sem workspace dito, o keep nova escolhe na hora: depois de todos.
            Item::Nova { pedido } => (pedido.workspace.as_deref().map_or(usize::MAX, ws_de), usize::MAX, f.desde_ms),
            Item::Iniciar { workspace, aba, .. } | Item::Acordar { workspace, aba, .. } => {
                (ws_de(workspace), aba_de(workspace, *aba), f.desde_ms)
            }
        }
    }

    /// A fila na ordem da barra.
    fn ordenar(&self, itens: &mut [NaFila]) {
        itens.sort_by_cached_key(|f| self.lugar(f));
    }
}

/// O que o app guardou da barra lateral, se é deste keepd. No macOS, `windows.json` (os workspaces de cada janela, a
/// primeira janela antes) e `tab-order.json` (as abas, com o nascimento do socket do keepd). No Windows, o
/// `state.json` da janela (na pasta do app, ou na `br.ttwwnn.keep` ao lado da do Keep): `order` de cada janela
/// (`main`, `w1`…) e `tabOrder`, com o keepd em `daemon` (`pid-início`).
fn do_app(app: &Path, keepd: &Keepd) -> (Vec<String>, HashMap<String, Vec<u32>>) {
    let ler = |p: &Path| std::fs::read(p).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    let lista = |v: Option<&Value>| -> Vec<String> {
        v.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
    };
    let abas = |v: Option<&Value>| -> HashMap<String, Vec<u32>> {
        v.and_then(Value::as_object)
            .into_iter()
            .flatten()
            .map(|(ws, ids)| {
                let ids = ids.as_array().into_iter().flatten().filter_map(Value::as_u64).map(|n| n as u32).collect();
                (ws.clone(), ids)
            })
            .collect()
    };
    let mut workspaces: Vec<String> = Vec::new();
    let mut juntar = |ws: Vec<String>| {
        for w in ws {
            if !workspaces.contains(&w) {
                workspaces.push(w);
            }
        }
    };
    if let Some(Value::Object(janelas)) = ler(&app.join("windows.json")) {
        let mut janelas: Vec<(&String, &Value)> = janelas.iter().collect();
        janelas.sort_by_key(|(k, _)| k.parse::<u64>().unwrap_or(u64::MAX));
        for (_, j) in janelas {
            juntar(lista(j.get("workspaces")));
        }
        let ordem = ler(&app.join("tab-order.json")).filter(|v| {
            let gravado = v.get("daemonStart").and_then(Value::as_f64);
            gravado.zip(keepd.socket_nasceu).is_some_and(|(g, n)| (g - n).abs() < 0.01)
        });
        return (workspaces, abas(ordem.as_ref().and_then(|v| v.get("order"))));
    }
    let estado = ler(&app.join("state.json")).or_else(|| ler(&app.parent()?.join("br.ttwwnn.keep").join("state.json")));
    let Some(estado) = estado else { return (workspaces, HashMap::new()) };
    // Versão 2: o que é de todas as janelas em `shared`, e o de cada uma em `windows`; versão 1: tudo junto.
    let comum = estado.get("shared").unwrap_or(&estado);
    match estado.get("windows").and_then(Value::as_object) {
        Some(janelas) => {
            let ordem_da = |k: &str| if k == "main" { Some(0) } else { k.strip_prefix('w')?.parse::<u64>().ok() };
            let mut janelas: Vec<(&String, &Value)> = janelas.iter().collect();
            janelas.sort_by_key(|(k, _)| ordem_da(k).unwrap_or(u64::MAX));
            for (_, j) in janelas {
                juntar(lista(j.get("order")));
            }
        }
        None => juntar(lista(estado.get("order"))),
    }
    let deste = comum.get("daemon").and_then(Value::as_str) == Some(format!("{}-{}", keepd.pid, keepd.inicio_ms).as_str());
    (workspaces, if deste { abas(comum.get("tabOrder")) } else { HashMap::new() })
}

/// A ordem dos workspaces de agora (`keepd`, na ordem do keepd) com que a fila abre, para quem a mostra de fora (`keep
/// ls --json`, o celular): os das janelas do app daqui, de cima para baixo, e depois os outros, na ordem do keepd.
/// `true` quando as janelas são as do app do Mac (`windows.json`), cuja ordem `mover` muda.
pub fn ordem_dos_workspaces(app: Option<&Path>, keepd: &[String]) -> (Vec<String>, bool) {
    let janelas = app.map(|p| do_app(p, &Keepd::default()).0).unwrap_or_default();
    let mut ordem: Vec<String> = janelas.into_iter().filter(|w| keepd.contains(w)).collect();
    for w in keepd {
        if !ordem.contains(w) {
            ordem.push(w.clone());
        }
    }
    (ordem, app.is_some_and(|p| janelas_do_mac(p).is_some()))
}

/// As janelas que o app do Mac guardou (`windows.json`: o número de cada uma e o que ela mostra); nenhuma sem o arquivo.
fn janelas_do_mac(app: &Path) -> Option<serde_json::Map<String, Value>> {
    crate::ler::<Value>(&app.join("windows.json"))?.as_object().filter(|j| !j.is_empty()).cloned()
}

/// `ws` logo antes de `antes` (no fim, sem ele) na barra lateral do app do Mac, a ordem da fila (pedido de 08/12/2026:
/// o celular reordena a mesma barra, não uma cópia dele). Cada janela fica com os seus workspaces, na ordem nova; o que
/// nenhuma mostra entra na janela de `antes` (sem ela, na última), como o app poria um workspace novo. Gravado sob a
/// trava com que o app grava o estado dele, que o relê na volta seguinte e mostra a ordem nova.
pub fn mover(app: &Path, ws: &str, antes: Option<&str>) -> Result<(), String> {
    let _trava = crate::trava_do_app(app);
    let Some(mut janelas) = janelas_do_mac(app) else {
        return Err("não achei a barra lateral do app do Keep neste computador: a ordem dos workspaces é a do app do Mac, aberto".into());
    };
    let lista = |j: &Value| -> Vec<String> {
        j.get("workspaces").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
    };
    // As janelas pela ordem do número, como `do_app` as lê.
    let mut chaves: Vec<String> = janelas.keys().cloned().collect();
    chaves.sort_by_key(|k| k.parse::<u64>().unwrap_or(u64::MAX));
    let mut ordem: Vec<String> = Vec::new();
    for k in &chaves {
        for w in lista(&janelas[k]) {
            if !ordem.contains(&w) {
                ordem.push(w);
            }
        }
    }
    if !ordem.iter().any(|w| w == ws) {
        let dela = antes.and_then(|a| chaves.iter().find(|k| lista(&janelas[k.as_str()]).iter().any(|w| w == a)));
        let destino = dela.or(chaves.last()).cloned().unwrap_or_default();
        if let Some(Value::Array(l)) = janelas.get_mut(&destino).and_then(|j| j.get_mut("workspaces")) {
            l.push(Value::String(ws.to_string()));
        }
    }
    ordem.retain(|w| w != ws);
    let em = antes.and_then(|a| ordem.iter().position(|w| w == a)).unwrap_or(ordem.len());
    ordem.insert(em, ws.to_string());
    let lugar = |w: &Value| w.as_str().and_then(|w| ordem.iter().position(|o| o == w)).unwrap_or(usize::MAX);
    let antigas = janelas.clone();
    for j in janelas.values_mut() {
        // `showing`: o que a barra mostrava, na mesma ordem.
        for campo in ["workspaces", "showing"] {
            if let Some(Value::Array(l)) = j.get_mut(campo) {
                l.sort_by_key(lugar);
            }
        }
    }
    if janelas == antigas {
        return Ok(());
    }
    crate::gravar(&app.join("windows.json"), &janelas).map_err(|e| format!("não gravei a ordem dos workspaces: {e}"))
}

/// As abas hibernadas pela memória, ou sem `conta` com cota, para voltar pela fila (que se ordena pela barra lateral ao
/// andar).
fn com_as_que_voltam(a: &mut Arquivo, abas: &[(String, u32)], conta: bool) {
    let Some(keepd) = keepd_de_agora().filter(|_| !abas.is_empty()) else { return };
    for (workspace, aba) in abas {
        let item = Item::Acordar { workspace: workspace.clone(), aba: *aba, keepd: keepd.clone(), conta };
        registrar(&format!("{workspace}: {}, na fila para voltar", de_quem(&item).1));
        a.itens.push(NaFila { desde_ms: crate::agora_ms(), item });
    }
}

/// A rodada do adormecer hibernou estas abas pela memória: elas entram na fila para voltar.
pub(crate) fn voltar(abas: &[(String, u32)]) {
    if abas.is_empty() {
        return;
    }
    let Some(_trava) = crate::Trava::esperar(".fila.lock", Duration::from_secs(60)) else {
        registrar(&format!("{} aba(s) hibernada(s) pela memória ficaram fora da fila: ela estava ocupada", abas.len()));
        return;
    };
    let mut a = ler();
    com_as_que_voltam(&mut a, abas, false);
    let _ = gravar(&a);
}

/// As hibernadas marcadas à espera de conta com cota que ainda não estão na fila entram nela.
fn recolher_as_sem_conta(a: &mut Arquivo) {
    let Some(k) = keepd_de_agora() else { return };
    let na_fila = |w: &str, n: u32| a.itens.iter().any(|f| matches!(&f.item, Item::Acordar { workspace, aba, .. } if workspace == w && *aba == n));
    let novas: Vec<(String, u32)> = adormecer::esperam_conta(&k).into_iter().filter(|(w, n)| !na_fila(w, *n)).collect();
    if !novas.is_empty() {
        com_as_que_voltam(a, &novas, true);
        let _ = gravar(a);
    }
}

/// A aba de um `Acordar` ainda dorme da hibernação que a pôs na fila (não acordou por outro caminho, nem dorme de
/// novo pelo zzz, nem o Keep reiniciou).
fn ainda_dorme(workspace: &str, aba: u32, keepd: &Keepd, desde_ms: u64, agora: Option<&Keepd>) -> bool {
    agora.is_some_and(|k| k.mesmo(keepd))
        && adormecer::do_keepd(keepd).iter().any(|d| d.workspace == workspace && d.aba == aba && d.desde_ms <= desde_ms)
}

/// Uma novidade para a aba geral do workspace do pedido.
fn conta_a_geral(item: &Item, aba: u32, texto: String) {
    let (workspace, nome) = de_quem(item);
    if workspace.is_empty() {
        return;
    }
    keep_ia::geral::anotar(&[Evento { quando_ms: crate::agora_ms(), workspace, aba, nome, tipo: "fila".into(), texto }]);
}

/// A memória e as conversas vivas de agora (sem o keepd, nenhuma conversa).
fn situacao() -> memoria::Situacao {
    daemon::listar().map(|l| memoria::Situacao::de(&l)).unwrap_or(memoria::Situacao { leitura: memoria::ler(), vivas: 0, peso: memoria::peso([]) })
}

/// Cabem mais `mais` conversas vivas? Sem caber e com `aliviar`, as paradas hibernam antes de dizer que não, e entram
/// no fim da fila `a` para voltar. `Err`: por que não, com a memória e as conversas vivas.
fn cabe(a: &mut Arquivo, mais: usize, aliviar: bool) -> Result<(), (String, memoria::Situacao)> {
    let s = situacao();
    let Some(porque) = s.falta(mais) else { return Ok(()) };
    if !aliviar {
        return Err((porque, s));
    }
    if let Ok((_, voltam)) = adormecer::abrir_vaga(mais) {
        com_as_que_voltam(a, &voltam, false);
    }
    let s = situacao();
    match s.falta(mais) {
        None => Ok(()),
        Some(porque) => Err((porque, s)),
    }
}

/// Abre o que o item pede: o workspace e a aba.
fn abrir(item: &Item) -> Result<(String, u32), String> {
    match item {
        Item::Nova { pedido } => nova::abrir(pedido).map(|(ws, aba, _)| (ws, aba)),
        Item::Iniciar { workspace, aba, keepd } => {
            let lista = daemon::listar()?;
            let agora = crate::retrato::keepd_da_lista(&lista, &keep_ia::worktrees::ambiente::Ambiente::do_sistema());
            if !agora.mesmo(keepd) {
                return Err("o Keep reiniciou depois do pedido".into());
            }
            crate::geral::iniciar_ja(workspace, *aba).map(|_| (workspace.clone(), *aba))
        }
        Item::Acordar { workspace, aba, .. } => {
            let r = adormecer::acordar_pela_fila(workspace, *aba)?;
            if r["acordadas"].as_u64().unwrap_or(0) > 0 {
                return Ok((workspace.clone(), *aba));
            }
            let falhas: Vec<&str> = r["falhas"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            Err(if falhas.is_empty() { "a conversa não voltou".into() } else { falhas.join("; ") })
        }
    }
}

/// O que `keep nova` fez.
pub enum Desfecho {
    /// O workspace, a aba e a linha digitada nela.
    Aberta(String, u32, String),
    /// Por que não abriu (a memória e as conversas vivas) e a posição na fila.
    NaFila { porque: String, resumo: String, posicao: usize },
}

/// `keep nova` com a memória medida: abre, ou põe na fila. Quem está acima na barra lateral vai antes: o que espera
/// num lugar acima do pedido anda primeiro, e o pedido passa à frente do que espera abaixo dele.
pub fn nova(p: &nova::Pedido) -> Result<Desfecho, String> {
    nova::destino(p)?;
    let _trava = crate::Trava::esperar(".fila.lock", Duration::from_secs(60)).ok_or("a fila de memória está ocupada; tente de novo")?;
    let mut a = ler();
    let barra = Barra::agora();
    let desde_ms = crate::agora_ms();
    let meu = barra.lugar(&NaFila { desde_ms, item: Item::Nova { pedido: p.clone() } });
    let acima = |a: &Arquivo| a.itens.iter().filter(|f| barra.lugar(f) < meu).count();
    let abriu = acima(&a) > 0 && andou(&mut a, &barra);
    let (porque, s) = match acima(&a) {
        0 if !abriu => match cabe(&mut a, 1, true) {
            Ok(()) => {
                gravar(&a)?;
                return nova::abrir(p).map(|(ws, aba, texto)| Desfecho::Aberta(ws, aba, texto));
            }
            Err(e) => e,
        },
        0 => (ABRIU_AGORA.into(), situacao()),
        n => (format!("{n} pedido(s) antes deste na fila"), situacao()),
    };
    // O workspace que não existe é recusado já, como na hora de abrir: quem pediu não espera memória por nada.
    if let Some(ws) = &p.workspace {
        let lista = daemon::listar().map_err(|e| format!("O Keep não está aberto ({e}). Abra o Keep; não use o Terminal."))?;
        if !lista.abas.iter().any(|a| !a.info.finished && &a.ws == ws) {
            return Err(format!("workspace {ws:?} não existe no Keep"));
        }
    }
    // O texto do pedido vai já para o arquivo que a aba vai ler: a fila guarda só o caminho.
    let item = Item::Nova { pedido: nova::para_a_fila(p)? };
    let (ws, nome) = de_quem(&item);
    // As abas que hibernaram para ele, se estão acima, vão antes.
    let posicao = acima(&a) + 1;
    a.itens.push(NaFila { desde_ms, item });
    barra.ordenar(&mut a.itens);
    gravar(&a)?;
    registrar(&format!("{ws}: «{nome}» na fila ({porque}; {})", s.resumo()));
    Ok(Desfecho::NaFila { porque, resumo: s.resumo(), posicao })
}

/// `keep geral iniciar`: o workspace que a pessoa acabou de criar entra no Claude já, na conta da vez da fila de
/// prioridade (pedido de 04/12/2026). Sem lugar na memória, as paradas hibernam antes, como para uma aba nova, mas ele
/// não espera a fila de memória.
pub fn iniciar(ws: &str, aba: u32) -> Result<Value, String> {
    if let Some(_trava) = crate::Trava::esperar(".fila.lock", Duration::from_secs(30)) {
        let mut a = ler();
        if let Err((porque, s)) = cabe(&mut a, 1, true) {
            registrar(&format!("{ws}: o Claude da aba {aba} (workspace novo) sobe sem esperar a memória ({porque}; {})", s.resumo()));
        }
        let _ = gravar(&a);
    }
    crate::geral::iniciar_ja(ws, aba)
}

/// A fila anda (`keep continuar`, a cada 15 s): abre o primeiro da fila (o de cima na barra lateral), se couber mais uma
/// conversa.
pub fn andar() -> Value {
    let Some(_trava) = crate::Trava::pegar(".fila.lock") else {
        return json!({ "motivo": "outra rodada da fila em andamento" });
    };
    let mut a = ler();
    recolher_as_sem_conta(&mut a);
    if a.itens.is_empty() {
        return json!({ "abertas": [], "esperam": 0 });
    }
    andar_com(&mut a, &Barra::agora())
}

/// Entre duas medidas da fila que espera memória: a leitura nova do medidor do rodapé.
const ENTRE_LEITURAS: Duration = Duration::from_secs(3);

/// A fila anda e, enquanto o que espera é a memória, mede de novo a cada leitura nova até `prazo`: a memória que uma
/// aba fechada ou uma conversa hibernada liberou abre o pedido em segundos, não na rodada seguinte (pedido de
/// 10/12/2026). Para no que abrir: a conversa que acabou de subir só pesa na medição da próxima rodada.
pub fn andar_ate(prazo: Duration) -> Value {
    let fim = std::time::Instant::now() + prazo;
    loop {
        let r = andar();
        let espera_memoria = r["esperam"].as_u64().is_some_and(|n| n > 0)
            && r["abertas"].as_array().is_some_and(Vec::is_empty)
            && r["espera"].as_str().is_some_and(|e| e != keep_ia::uso::AGUARDA_CONTA);
        if !espera_memoria || std::time::Instant::now() + ENTRE_LEITURAS > fim {
            return r;
        }
        std::thread::sleep(ENTRE_LEITURAS);
    }
}

/// Por que o pedido novo espera, quando a fila acabou de abrir outro nesta mesma chamada.
const ABRIU_AGORA: &str = "um pedido da fila acabou de abrir; este abre na próxima rodada, medida já com ele";

/// A fila anda e diz se abriu algum.
fn andou(a: &mut Arquivo, barra: &Barra) -> bool {
    andar_com(a, barra)["abertas"].as_array().is_some_and(|x| !x.is_empty())
}

/// A fila anda (com a trava na mão) e é gravada: no máximo um pedido aberto por rodada.
fn andar_com(a: &mut Arquivo, barra: &Barra) -> Value {
    let antes = a.clone();
    let agora = crate::agora_ms();
    let mut abertas = Vec::new();
    let mut saiu = Vec::new();
    let mut espera = None;
    let mut aguardam_conta = Vec::new();
    let keepd = keepd_de_agora();
    loop {
        // Ordenada a cada passo: as abas que hibernaram nele entram no lugar delas.
        barra.ordenar(&mut a.itens);
        let Some(i) = a.itens.iter().position(|f| !aguardam_conta.contains(f)) else { break };
        let primeiro = a.itens[i].clone();
        // A aba que já acordou por outro caminho (ou de um keepd que se foi) sai sem pedir memória.
        if let Item::Acordar { workspace, aba, keepd: dela, .. } = &primeiro.item {
            if !ainda_dorme(workspace, *aba, dela, primeiro.desde_ms, keepd.as_ref()) {
                a.itens.remove(i);
                registrar(&format!("{workspace}: a aba {aba} saiu da fila sem precisar dela (já acordou, ou o Keep reiniciou)"));
                continue;
            }
        }
        // A pausada espera a pessoa a retomar, sem tomar a vez das outras.
        if let Item::Acordar { workspace, aba, .. } = &primeiro.item {
            if daemon::listar().is_ok_and(|r| keep_ia::pausa::da_aba(&r, workspace, *aba).is_some()) {
                aguardam_conta.push(primeiro);
                continue;
            }
        }
        let sem_conta = match &primeiro.item {
            Item::Nova { pedido } => nova::destino(pedido).is_err_and(|e| e == keep_ia::uso::AGUARDA_CONTA),
            Item::Acordar { workspace, aba, keepd, .. } => adormecer::sem_conta(keepd, workspace, *aba),
            Item::Iniciar { .. } => false,
        };
        if sem_conta {
            espera = Some(keep_ia::uso::AGUARDA_CONTA.into());
            aguardam_conta.push(primeiro);
            continue;
        }
        // Uma conversa volta por vez (pedido de 12/12/2026): a que retomou há pouco ainda relê a conversa na conta, e a
        // próxima fica hibernada até a vez dela (`keep_ia::vez`).
        if let Some(porque) = matches!(primeiro.item, Item::Acordar { .. }).then(keep_ia::vez::ocupada).flatten() {
            espera = Some(porque);
            break;
        }
        // Medir, a cada vez; hibernar paradas para a fila andar, no máximo uma vez por minuto.
        let falta = match cabe(a, 1, false) {
            Err(_) if agora.saturating_sub(a.aliviou_ms) >= ENTRE_ALIVIOS_MS => {
                a.aliviou_ms = agora;
                cabe(a, 1, true).err()
            }
            outro => outro.err(),
        };
        if let Some((porque, s)) = falta {
            espera = Some(format!("{porque}; {}", s.resumo()));
            break;
        }
        let (ws, nome) = de_quem(&primeiro.item);
        let abertura = abrir(&primeiro.item);
        if abertura.as_ref().is_err_and(|e| e.contains(keep_ia::uso::AGUARDA_CONTA)) {
            espera = Some(keep_ia::uso::AGUARDA_CONTA.into());
            aguardam_conta.push(primeiro);
            continue;
        }
        a.itens.remove(i);
        match abertura {
            Ok((ws, aba)) => {
                registrar(&format!("{ws}: «{nome}» abriu da fila (aba {aba})"));
                let texto = match &primeiro.item {
                    Item::Acordar { conta: true, .. } => format!("a conversa que esperava conta com cota desde as {} voltou", hora(primeiro.desde_ms)),
                    Item::Acordar { .. } => format!("a conversa hibernada pela memória às {} voltou da fila de memória", hora(primeiro.desde_ms)),
                    _ => format!("abriu da fila de memória o pedido das {} («{nome}»)", hora(primeiro.desde_ms)),
                };
                conta_a_geral(&primeiro.item, aba, texto);
                abertas.push(json!({ "workspace": ws, "aba": aba, "nome": nome }));
                // Uma por rodada: a conversa que acabou de subir ainda não aparece na medição; a próxima rodada a conta.
                let _ = gravar(a);
                break;
            }
            Err(e) => {
                registrar(&format!("{ws}: «{nome}» saiu da fila sem abrir: {e}"));
                conta_a_geral(&primeiro.item, 0, format!("o pedido das {} («{nome}») saiu da fila de memória sem abrir: {e}", hora(primeiro.desde_ms)));
                saiu.push(nome);
            }
        }
        // Gravada a cada passo: o que abriu não abre de novo se a rodada cair no meio.
        let _ = gravar(a);
    }
    if *a != antes {
        let _ = gravar(a);
    }
    json!({ "abertas": abertas, "sairam": saiu, "esperam": a.itens.len(), "espera": espera })
}

/// `keep restauro fila`: os pedidos que esperam memória, na ordem.
pub fn listar() -> Result<Value, String> {
    let mut a = ler();
    Barra::agora().ordenar(&mut a.itens);
    let itens: Vec<Value> = a
        .itens
        .iter()
        .map(|f| {
            let (workspace, nome) = de_quem(&f.item);
            json!({ "desde": hora(f.desde_ms), "workspace": workspace, "nome": nome })
        })
        .collect();
    Ok(json!({ "versao": crate::VERSAO, "fila": itens }))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn retrato(abas: &[(&str, u32, u32)]) -> daemon::Retrato {
        daemon::Retrato {
            daemon: Default::default(),
            abas: abas
                .iter()
                .map(|(ws, id, mae)| daemon::Aba {
                    ws: ws.to_string(),
                    info: keep_proto::TabInfo { id: *id, split_of: *mae, ..Default::default() },
                })
                .collect(),
            exato: true,
        }
    }

    fn keepd() -> Keepd {
        Keepd { pid: 9, inicio_ms: 3, socket_nasceu: Some(100.0) }
    }

    fn pedido(ws: Option<&str>) -> nova::Pedido {
        nova::Pedido {
            workspace: ws.map(str::to_string),
            pasta: "/p".into(),
            conteudo: nova::Conteudo::Passagem("/h/abas/1.md".into()),
            nome: None,
            sem_enter: false,
            para: None,
        }
    }

    #[test]
    fn a_fila_segue_a_barra_lateral_workspace_e_aba_de_cima_primeiro() {
        // A barra: B em cima de A; em A, a aba 7 em cima da 2; a 5 o app não guardou (fica depois, na ordem do keepd).
        let lista = retrato(&[("A", 2, 0), ("A", 5, 0), ("A", 7, 0), ("A", 8, 7), ("B", 1, 0), ("C", 4, 0)]);
        let abas = HashMap::from([("A".to_string(), vec![7, 2])]);
        let barra = Barra::de(vec!["B".into(), "A".into()], abas, &[], lista);
        assert_eq!(barra.workspaces, ["B", "A", "C"]);
        assert_eq!(barra.abas["A"], [7, 2, 5]);
        let k = keepd();
        let item = |desde_ms, item| NaFila { desde_ms, item };
        let acordar = |ws: &str, aba| Item::Acordar { workspace: ws.into(), aba, keepd: k.clone(), conta: false };
        let mut fila = vec![
            item(1, Item::Nova { pedido: pedido(None) }),
            item(2, Item::Nova { pedido: pedido(Some("A")) }),
            item(3, acordar("C", 4)),
            item(4, acordar("A", 2)),
            item(5, Item::Nova { pedido: pedido(Some("B")) }),
            item(6, acordar("A", 8)),
            item(7, acordar("A", 5)),
            item(8, Item::Nova { pedido: pedido(Some("A")) }),
            item(9, acordar("B", 1)),
        ];
        barra.ordenar(&mut fila);
        // B: a aba 1, depois a nova; A: o painel 8 conta como a aba 7, depois a 2, a 5 e as novas pela chegada; C; sem
        // workspace, no fim.
        assert_eq!(fila.iter().map(|f| f.desde_ms).collect::<Vec<_>>(), [9, 5, 6, 4, 7, 2, 8, 3, 1]);

        // A aba geral vai ao topo do workspace dela, como o app a desenha.
        let barra = Barra::de(vec!["A".into()], HashMap::from([("A".to_string(), vec![7, 2])]), &[("A".into(), 2)], retrato(&[]));
        assert_eq!(barra.abas["A"], [2, 7]);
    }

    #[test]
    fn a_ordem_guardada_pelo_app_vale_so_para_o_keepd_dela() {
        let d = tempfile::tempdir().unwrap();
        // macOS: as janelas pela ordem do número (a 10 depois da 2), sem repetir workspace.
        std::fs::write(
            d.path().join("windows.json"),
            r#"{"10":{"workspaces":["Z"]},"0":{"workspaces":["B","A"],"showing":["B"]},"2":{"workspaces":["C","A"]}}"#,
        )
        .unwrap();
        std::fs::write(d.path().join("tab-order.json"), r#"{"daemonStart":100.001,"order":{"A":[7,2]}}"#).unwrap();
        let (ws, abas) = do_app(d.path(), &keepd());
        assert_eq!(ws, ["B", "A", "C", "Z"]);
        assert_eq!(abas, HashMap::from([("A".to_string(), vec![7, 2])]));
        // A ordem das abas de outro keepd (os números recomeçam) não vale; a dos workspaces, sim.
        std::fs::write(d.path().join("tab-order.json"), r#"{"daemonStart":50,"order":{"A":[7,2]}}"#).unwrap();
        assert_eq!(do_app(d.path(), &keepd()), (vec!["B".into(), "A".into(), "C".into(), "Z".into()], HashMap::new()));

        // Windows, versão 2, ao lado da pasta do Keep: `main` antes de `w1` e `w2`.
        let d = tempfile::tempdir().unwrap();
        let app = d.path().join("Keep");
        std::fs::create_dir_all(d.path().join("br.ttwwnn.keep")).unwrap();
        std::fs::write(
            d.path().join("br.ttwwnn.keep").join("state.json"),
            r#"{"version":2,"shared":{"tabOrder":{"A":[3,1]},"daemon":"9-3"},"windows":{"w2":{"order":["C"]},"main":{"order":["B"]},"w1":{"order":["A","B"]}}}"#,
        )
        .unwrap();
        assert_eq!(do_app(&app, &keepd()), (vec!["B".into(), "A".into(), "C".into()], HashMap::from([("A".to_string(), vec![3, 1])])));
        // Versão 1 (tudo junto), na pasta do app (`KEEP_STATE_DIR`), de outro keepd: só os workspaces.
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(app.join("state.json"), r#"{"version":1,"order":["X","Y"],"tabOrder":{"X":[2]},"daemon":"9-4"}"#).unwrap();
        assert_eq!(do_app(&app, &keepd()), (vec!["X".into(), "Y".into()], HashMap::new()));
        // Sem nada guardado: a ordem do keepd.
        let vazia = tempfile::tempdir().unwrap();
        assert_eq!(do_app(&vazia.path().join("Keep"), &keepd()), (Vec::new(), HashMap::new()));
    }

    #[test]
    fn mover_muda_a_barra_do_app_e_a_fila_segue() {
        let d = tempfile::tempdir().unwrap();
        let janelas = d.path().join("windows.json");
        // Como o app do Mac grava: o quadro, os workspaces (com o lugar do que não roda agora, "velho") e o que mostra.
        std::fs::write(
            &janelas,
            r#"{"0":{"height":700,"showing":["a","b","c"],"tab":{"root":1,"workspace":"a"},"width":1100,"workspaces":["a","velho","b","c"],"x":40,"y":160}}"#,
        )
        .unwrap();
        let fila = |barra: &[String]| {
            let barra = Barra::de(barra.to_vec(), HashMap::new(), &[], retrato(&[("a", 1, 0), ("b", 2, 0), ("c", 3, 0)]));
            let mut itens: Vec<NaFila> =
                ["a", "b", "c"].into_iter().enumerate().map(|(i, w)| NaFila { desde_ms: i as u64, item: Item::Nova { pedido: pedido(Some(w)) } }).collect();
            barra.ordenar(&mut itens);
            itens.iter().map(|f| de_quem(&f.item).0).collect::<Vec<_>>()
        };
        assert_eq!(fila(&do_app(d.path(), &keepd()).0), ["a", "b", "c"]);

        mover(d.path(), "c", Some("a")).unwrap();
        let v: Value = crate::ler(&janelas).unwrap();
        assert_eq!(v["0"]["workspaces"], json!(["c", "a", "velho", "b"]));
        assert_eq!(v["0"]["showing"], json!(["c", "a", "b"]));
        // O resto do que o app guardou fica como estava.
        assert_eq!((&v["0"]["x"], &v["0"]["width"], &v["0"]["tab"]["workspace"]), (&json!(40), &json!(1100), &json!("a")));
        // A fila lê a mesma barra: o pedido de c abre primeiro.
        assert_eq!(fila(&do_app(d.path(), &keepd()).0), ["c", "a", "b"]);
        let keepd_agora = ["a".to_string(), "b".into(), "c".into(), "fora".into()];
        assert_eq!(ordem_dos_workspaces(Some(d.path()), &keepd_agora), (vec!["c".into(), "a".into(), "b".into(), "fora".into()], true));

        // Para o fim; e um que nenhuma janela mostra entra na de `antes`, no lugar pedido.
        mover(d.path(), "c", None).unwrap();
        assert_eq!(crate::ler::<Value>(&janelas).unwrap()["0"]["workspaces"], json!(["a", "velho", "b", "c"]));
        mover(d.path(), "fora", Some("b")).unwrap();
        assert_eq!(crate::ler::<Value>(&janelas).unwrap()["0"]["workspaces"], json!(["a", "velho", "fora", "b", "c"]));

        // Sem as janelas do app do Mac, nada a mover, e a ordem é a do keepd.
        let vazia = tempfile::tempdir().unwrap();
        assert!(mover(vazia.path(), "a", None).is_err());
        assert_eq!(ordem_dos_workspaces(Some(vazia.path()), &keepd_agora), (keepd_agora.to_vec(), false));
        assert_eq!(ordem_dos_workspaces(None, &keepd_agora), (keepd_agora.to_vec(), false));
    }

    #[test]
    fn com_duas_janelas_cada_workspace_fica_na_sua() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("windows.json"), r#"{"1":{"workspaces":["c","d"]},"0":{"workspaces":["a","b"]}}"#).unwrap();
        // d antes de a: a janela 1 não perde d, que passa à frente de c.
        mover(d.path(), "d", Some("a")).unwrap();
        let v: Value = crate::ler(&d.path().join("windows.json")).unwrap();
        assert_eq!((&v["0"]["workspaces"], &v["1"]["workspaces"]), (&json!(["a", "b"]), &json!(["d", "c"])));
        assert_eq!(do_app(d.path(), &keepd()).0, ["a", "b", "d", "c"]);
    }

    #[test]
    fn o_pedido_vai_e_volta_da_fila_igual() {
        let p = nova::Pedido {
            workspace: Some("W".into()),
            pasta: "/p".into(),
            conteudo: nova::Conteudo::Passagem("/h/abas/1.md".into()),
            nome: Some("Compras".into()),
            sem_enter: false,
            para: None,
        };
        let a = Arquivo {
            itens: vec![
                NaFila { desde_ms: 5, item: Item::Nova { pedido: p.clone() } },
                NaFila { desde_ms: 6, item: Item::Iniciar { workspace: "N".into(), aba: 1, keepd: Keepd { pid: 9, inicio_ms: 3, socket_nasceu: None } } },
                NaFila { desde_ms: 7, item: Item::Acordar { workspace: "W".into(), aba: 4, keepd: Keepd { pid: 9, inicio_ms: 3, socket_nasceu: None }, conta: false } },
            ],
            aliviou_ms: 0,
        };
        let texto = serde_json::to_string(&a).unwrap();
        assert_eq!(serde_json::from_str::<Arquivo>(&texto).unwrap(), a);
        assert_eq!(de_quem(&a.itens[0].item), ("W".into(), "Compras".into()));
        assert_eq!(de_quem(&a.itens[1].item).0, "N");
        assert_eq!(de_quem(&a.itens[2].item), ("W".into(), "a aba 4, hibernada pela memória".into()));
    }
}
