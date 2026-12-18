//! The Keep driven from a script or from another program — an AI in another
//! tab — in the manner of rex's `capture`, `send`, `wait`, `split`, `window`,
//! `run --wait` and `whoami`: what each method of `api` does. The table in
//! `api.rs` says what each one takes and gives; here is only the doing, on an
//! input already checked against it.
//!
//! Every one ends with the same codes: 0 done; 1 failed or out of time; 2 an
//! input it does not take; 3 no such workspace or tab, or more than one; 4 no
//! daemon to ask. None starts a daemon: a tab to look at needs one already
//! running.
//!
//! A tab is named by its number (the one `keep ls` shows) or by its name:
//! the one given in the app, or its title. Nothing typed into a tab is run
//! here: the bytes go to the tab's program, as a keyboard's would.

use std::io::Write;
use std::time::{Duration, Instant};

use keep_proto::{
    ClientMsg, DaemonInfo, EXIT_UNKNOWN, SPLIT_DOWN, SPLIT_NONE, SPLIT_RIGHT, STATE_BLOCKED, STATE_DONE, STATE_IDLE,
    STATE_NONE, STATE_WORKING, ServerMsg, TAB_ANY, TabInfo, WorkspaceInfo,
};
use serde_json::{Value, json};

pub(crate) const FALHA: i32 = 1;
pub(crate) const USO: i32 = 2;
const ALVO: i32 = 3;
const SEM_DAEMON: i32 = 4;

/// The most `keep enviar` (and `keep rodar`) types in one go.
pub(crate) const ENVIO_MAX: usize = 64 * 1024;
/// How often `keep esperar` looks.
const PASSO: Duration = Duration::from_millis(150);
/// How long `keep esperar` gives a command just sent to start: past this, a
/// tab at its prompt has finished rather than not begun.
const PARTIDA: Duration = Duration::from_secs(1);
pub(crate) const TEMPO_PADRAO: f64 = 300.0;
/// The longest `--tempo`: thirty days.
pub(crate) const TEMPO_MAX: f64 = 30.0 * 86400.0;

pub(crate) struct Falha {
    pub codigo: i32,
    pub motivo: &'static str,
    pub mensagem: String,
}

pub(crate) fn falha(codigo: i32, motivo: &'static str, mensagem: impl Into<String>) -> Falha {
    Falha { codigo, motivo, mensagem: mensagem.into() }
}

/// What a method answers, and the code to end with.
pub(crate) type Resposta = Result<(Value, i32), Falha>;

/// The answer, in JSON or as `texto` says it; and the code to end with.
pub(crate) fn conclui(json: bool, r: Resposta, texto: impl FnOnce(&Value) -> String) -> i32 {
    let mut out = std::io::stdout();
    match r {
        Ok((v, codigo)) => {
            let escrito = if json { format!("{v}\n") } else { texto(&v) };
            let _ = out.write_all(escrito.as_bytes());
            codigo
        }
        Err(f) => {
            if json {
                let _ = writeln!(out, "{}", json!({ "ok": false, "erro": f.motivo, "mensagem": f.mensagem }));
            } else {
                eprintln!("keep: {}", f.mensagem);
            }
            f.codigo
        }
    }
}

// ------------------------------------------------------------------ input

/// A field of the input as text: a number is its digits (an `aba` given by its number).
fn campo(e: &Value, nome: &str) -> Option<String> {
    match e.get(nome)? {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn marca(e: &Value, nome: &str) -> bool {
    e.get(nome).and_then(Value::as_bool).unwrap_or(false)
}

fn tempo(e: &Value) -> f64 {
    e.get("tempo").and_then(Value::as_f64).unwrap_or(TEMPO_PADRAO).clamp(0.0, TEMPO_MAX)
}

// ----------------------------------------------------------------- daemon

fn conecta() -> Result<keep_proto::net::Stream, Falha> {
    let socket = keep_proto::socket_path();
    keep_proto::net::connect(socket.as_ref())
        .map_err(|e| falha(SEM_DAEMON, "sem-keepd", format!("o Keep não está rodando ({}: {e})", socket.display())))
}

fn pergunta(msg: ClientMsg) -> Result<Option<ServerMsg>, Falha> {
    let mut s = conecta()?;
    s.set_read_timeout(Some(Duration::from_secs(10))).ok();
    msg.write(&mut s).map_err(|e| falha(SEM_DAEMON, "sem-keepd", format!("o Keep não respondeu ({e})")))?;
    // A daemon that does not know the question closes the connection on it.
    let resposta = ServerMsg::read(&mut s).ok().flatten();
    if matches!(resposta, Some(ServerMsg::Ok | ServerMsg::TabCreated { .. })) {
        keep_proto::registro::pedido(&keep_proto::socket_path(), &msg);
    }
    Ok(resposta)
}

/// A request the daemon answers with `Ok`.
fn feito(msg: ClientMsg) -> Result<(), Falha> {
    match pergunta(msg)? {
        Some(ServerMsg::Ok) => Ok(()),
        Some(ServerMsg::Error(e)) => Err(falha(FALHA, "keepd", e)),
        _ => Err(falha(FALHA, "keepd", "resposta inesperada do Keep")),
    }
}

/// A request the daemon answers with the tab it made, or moved.
fn criada(msg: ClientMsg) -> Result<u32, Falha> {
    match pergunta(msg)? {
        Some(ServerMsg::TabCreated { tab }) => Ok(tab),
        Some(ServerMsg::Error(e)) => Err(falha(FALHA, "keepd", e)),
        _ => Err(falha(FALHA, "keepd", "resposta inesperada do Keep")),
    }
}

/// The list, as full as the daemon can say it; `true` when it said each tab's state.
fn listar() -> Result<(DaemonInfo, Vec<WorkspaceInfo>, bool), Falha> {
    // The fifth first, with each pane's float; a daemon from before it closes the connection on it.
    if let Some(ServerMsg::Workspaces5(d, l)) = pergunta(ClientMsg::List5)? {
        return Ok((d, l, true));
    }
    match pergunta(ClientMsg::List4)? {
        Some(ServerMsg::Workspaces4(d, l)) => return Ok((d, l, true)),
        Some(ServerMsg::Error(e)) => return Err(falha(FALHA, "keepd", e)),
        _ => {}
    }
    match pergunta(ClientMsg::List3)? {
        Some(ServerMsg::Workspaces3(d, l)) => Ok((d, l, false)),
        _ => match pergunta(ClientMsg::List2)? {
            Some(ServerMsg::Workspaces2(l) | ServerMsg::Workspaces(l)) => Ok((DaemonInfo::default(), l, false)),
            _ => Err(falha(FALHA, "keepd", "resposta inesperada do Keep")),
        },
    }
}

/// The names given in the app: (workspace, tab) → name, and workspace → name.
struct Nomes {
    abas: std::collections::HashMap<(String, u32), String>,
    workspaces: std::collections::HashMap<String, String>,
}

fn nomes() -> Nomes {
    let amb = keep_ia::worktrees::ambiente::Ambiente::do_sistema();
    let nasceu = keep_ia::worktrees::abas::nascimento_do_socket(&amb);
    let abas = keep_ia::worktrees::abas::nomes_do_app(&amb, nasceu);
    let workspaces = amb
        .app
        .as_ref()
        .and_then(|app| std::fs::read(app.join("names.json")).ok())
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v.get("workspaces").and_then(Value::as_object).cloned())
        .map(|m| {
            m.into_iter()
                .filter_map(|(k, v)| Some((k, v.as_str()?.trim().to_string())))
                .filter(|(_, v)| !v.is_empty())
                .collect()
        })
        .unwrap_or_default();
    Nomes { abas, workspaces }
}

impl Nomes {
    /// A tab's name: the one given in the app (a pane wears its tab's), else its title.
    fn da_aba(&self, ws: &str, t: &TabInfo) -> String {
        self.abas
            .get(&(ws.to_string(), t.id))
            .or_else(|| (t.split_of != 0).then(|| self.abas.get(&(ws.to_string(), t.split_of))).flatten())
            .cloned()
            .unwrap_or_else(|| crate::plain(t.title.trim()))
    }

    fn do_workspace(&self, w: &WorkspaceInfo) -> Vec<String> {
        vec![w.name.clone(), self.workspaces.get(&w.name).cloned().unwrap_or_default()]
    }
}

/// Where the app keeps the tabs' names (`names.json`, for the daemon it shows), and when this daemon was born. With
/// `KEEP_SOCKET` pointing at another daemon and no `KEEP_STATE_DIR` beside it, that file is about the daemon the app
/// shows, not this one: writing it would take that one's names away, and is refused.
fn onde_nomear() -> Result<(keep_ia::worktrees::ambiente::Ambiente, f64), Falha> {
    let amb = keep_ia::worktrees::ambiente::Ambiente::do_sistema();
    if std::env::var_os("KEEP_STATE_DIR").is_none() && amb.socket != keep_proto::default_socket_path() {
        return Err(falha(
            FALHA,
            "sem-app",
            "os nomes das abas ficam no app, que mostra outro keepd: com KEEP_SOCKET, defina também KEEP_STATE_DIR",
        ));
    }
    match keep_ia::worktrees::abas::nascimento_do_socket(&amb) {
        Some(nasceu) if amb.app.is_some() => Ok((amb, nasceu)),
        _ => Err(falha(FALHA, "sem-app", "não há onde guardar o nome: o app do Keep não guarda nomes de abas neste computador")),
    }
}

/// Put a name on a tab in the app, or take it off (`None`); the name it had comes back.
fn nomeia(onde: &(keep_ia::worktrees::ambiente::Ambiente, f64), ws: &str, aba: u32, nome: Option<&str>) -> Option<String> {
    keep_restauro::trocar_nome_no_app(&onde.0, Some(onde.1), ws, aba, nome)
}

/// The one thing among `itens` that `quer` names, by `nomes` of each: exactly first, then ignoring case.
fn um_so<'a, T>(itens: &'a [T], quer: &str, nomes: impl Fn(&T) -> Vec<String>, o_que: &str) -> Result<&'a T, Falha> {
    for igual in [|a: &str, b: &str| a == b, |a: &str, b: &str| a.to_lowercase() == b.to_lowercase()] {
        let achados: Vec<&T> = itens.iter().filter(|i| nomes(i).iter().any(|n| !n.is_empty() && igual(n, quer))).collect();
        match achados.len() {
            0 => continue,
            1 => return Ok(achados[0]),
            n => return Err(falha(ALVO, "ambiguo", format!("“{quer}” nomeia {n} {o_que}s; use o número"))),
        }
    }
    Err(falha(ALVO, "sem-alvo", format!("nenhum {o_que} “{quer}”")))
}

fn resolver(lista: &[WorkspaceInfo], nomes: &Nomes, ws: &str, aba: &str) -> Result<(String, TabInfo), Falha> {
    let w = um_so(lista, ws, |w| nomes.do_workspace(w), "workspace")?;
    let vivas: Vec<TabInfo> = w.tabs.iter().filter(|t| !t.finished).cloned().collect();
    let t = match aba.parse::<u32>() {
        Ok(id) => vivas
            .iter()
            .find(|t| t.id == id)
            .ok_or_else(|| falha(ALVO, "sem-alvo", format!("o workspace “{}” não tem a aba {id}", w.name)))?,
        // Its own name: a pane wears its tab's in a list, but the name names the tab.
        Err(_) => um_so(
            &vivas,
            aba,
            |t| vec![nomes.abas.get(&(w.name.clone(), t.id)).cloned().unwrap_or_default(), crate::plain(t.title.trim())],
            "aba",
        )?,
    };
    Ok((w.name.clone(), t.clone()))
}

/// The tab of the input's `workspace` and `campo_aba`, in `lista`.
fn alvo_em(lista: &[WorkspaceInfo], nomes: &Nomes, e: &Value, campo_aba: &str) -> Result<(String, TabInfo), Falha> {
    resolver(lista, nomes, &campo(e, "workspace").unwrap_or_default(), &campo(e, campo_aba).unwrap_or_default())
}

/// The tab of the input's `workspace` and `aba`, as the daemon lists it now.
fn alvo(e: &Value) -> Result<(String, TabInfo), Falha> {
    let (_, lista, _) = listar()?;
    alvo_em(&lista, &nomes(), e, "aba")
}

/// The tab a pane belongs to: the root its splits lead up to.
fn raiz(lista: &[WorkspaceInfo], ws: &str, aba: u32) -> u32 {
    let Some(w) = lista.iter().find(|w| w.name == ws) else { return aba };
    let mut id = aba;
    for _ in 0..=w.tabs.len() {
        match w.tabs.iter().find(|t| t.id == id) {
            Some(t) if t.split_of != TAB_ANY => id = t.split_of,
            _ => break,
        }
    }
    id
}

// --------------------------------------------------------------- keep ls

pub fn nivel_nome(nivel: u8) -> &'static str {
    match nivel {
        STATE_IDLE => "parado",
        STATE_WORKING => "trabalhando",
        STATE_BLOCKED => "bloqueado",
        STATE_DONE => "concluido",
        _ => "",
    }
}

fn nivel_de(nome: &str) -> Option<u8> {
    Some(match nome {
        "parado" => STATE_IDLE,
        "trabalhando" => STATE_WORKING,
        "bloqueado" => STATE_BLOCKED,
        "concluido" | "concluído" => STATE_DONE,
        _ => return None,
    })
}

/// A tab's AI as `keep ls --json` says it: the turn, the work the turn left running, and the Claude's permission mode
/// while its turn runs or the tab says of itself that it is at work (`disse`, `keep estado`), read off the foot of its
/// box as the Mac reads it (`keep_ia::tela::modo_no_rodape`): the colour of a tab at work on the Mac's sidebar, and so
/// on the phone's list (pedido de 11/12/2026). A tab that said so keeps that colour with its turn over and shells
/// running, where the phone had none to paint (pedido de 16/12/2026). The screen is asked for the mode only then; where it does not show it (a tab as low as the phone's with the keyboard up), the conversation's
/// own record says it, as the Mac keeps the last one it read.
fn ia_da_aba(ws: &str, aba: u32, agente: &str, pid: u32, disse: u8) -> (&'static str, Vec<String>, Option<&'static str>) {
    let (estado, fundo) = estado_da_ia(ws, aba, agente, pid);
    let modo = (agente == "claude" && (estado == "trabalhando" || disse == STATE_WORKING))
        .then(|| {
            let na_tela = keep_ia::daemon::tela_vt(ws, aba).ok().map(|vt| keep_ia::tela::as_duas(&vt).0);
            na_tela
                .and_then(|linhas| keep_ia::tela::modo_no_rodape(&linhas))
                .unwrap_or_else(|| keep_ia::sessoes::modo_claude(&keep_ia::sessoes::sessao_claude(pid)?.id))
        })
        .flatten();
    (estado, fundo, modo)
}

/// Where the turn of the Claude or Codex in a tab stands, and the work a turn of the Claude's left running (`1 shell`,
/// `2 monitors`, as the foot of its box counts it): at work, but not its turn, as the Mac's sidebar paints it blue. The
/// Claude's own session first, the screen after.
fn estado_da_ia(ws: &str, aba: u32, agente: &str, pid: u32) -> (&'static str, Vec<String>) {
    let tela = || keep_ia::daemon::tela_vt(ws, aba).ok().map(|vt| keep_ia::tela::as_duas(&vt));
    if agente == "claude" {
        if let Some(s) = keep_ia::sessoes::sessao_claude(pid) {
            // A espera do limite de uso, que o Claude Code pode marcar `waiting`, não espera a pessoa: o Claude segue
            // sozinho, ou pelo `keep continuar`, quando o limite volta.
            if s.status == "waiting" && tela().is_some_and(|(linhas, _)| keep_ia::tela::rodape_do_limite(&linhas)) {
                return ("trabalhando", Vec::new());
            }
            let rodape = || tela().map(|(linhas, _)| keep_ia::tela::segundo_plano_no_rodape(&linhas)).unwrap_or_default();
            if let Some(turno) = turno_da_sessao(&s.status, rodape) {
                return turno;
            }
        }
    }
    let Some((linhas, limpas)) = tela() else { return ("desconhecido", Vec::new()) };
    let programa = keep_ia::tela::programa(agente);
    match keep_ia::tela::situacao(&programa, &linhas, &limpas) {
        (keep_ia::tela::Estado::Dialogo, _) => ("esperando", Vec::new()),
        (keep_ia::tela::Estado::Ocupada, d) if d == "trabalhando" || d == "aguardando o limite de uso" => ("trabalhando", Vec::new()),
        (keep_ia::tela::Estado::Ocupada, _) => ("desconhecido", Vec::new()),
        _ if programa == keep_ia::tela::Programa::Claude => match keep_ia::tela::segundo_plano_no_rodape(&linhas) {
            fundo if fundo.is_empty() => ("parado", fundo),
            fundo => ("trabalhando", fundo),
        },
        _ => ("parado", Vec::new()),
    }
}

/// The turn as a Claude's own session says it (`status`): `busy` at work, `waiting` on the person, `idle` over, and
/// `shell` over with work it left running, which `rodape` reads under its box (the screen asked only then). None for
/// a status it does not tell: the screen says.
fn turno_da_sessao(status: &str, rodape: impl FnOnce() -> Vec<String>) -> Option<(&'static str, Vec<String>)> {
    match status {
        "waiting" => Some(("esperando", Vec::new())),
        "busy" => Some(("trabalhando", Vec::new())),
        // The footer cut off (a tab as narrow as the phone's) still leaves the turn over, as the Mac paints it: blue.
        "shell" => Some(("trabalhando", Some(rodape()).filter(|f| !f.is_empty()).unwrap_or_else(|| vec!["tarefa".into()]))),
        "idle" => Some(("parado", Vec::new())),
        _ => None,
    }
}

/// A tab's AI, for `keep ls --json`: its program, the turn, the work the turn left running, and the Claude's mode.
type IaDaAba<'a> = (&'a str, &'a str, &'a [String], Option<&'a str>);

/// A tab as `keep ls --json` says it.
fn aba_json(ws: &str, t: &TabInfo, nomes: &Nomes, ia: Option<IaDaAba>) -> Value {
    json!({
        "workspace": ws,
        "aba": t.id,
        "nome": nomes.da_aba(ws, t),
        "titulo": crate::plain(&t.title),
        "painelDe": (t.split_of != 0).then_some(t.split_of),
        // Which side of the pane it was split off it stands: what draws the split as the apps draw it.
        "direcao": (t.split_of != 0).then_some(if t.split_dir == SPLIT_DOWN { "abaixo" } else { "direita" }),
        // Floating over its tab (`modo`: shown or put away as a capsule), and where, in ten-thousandths of the tab.
        "flutua": t.float.floats().then(|| json!({
            "modo": if t.float.mode == keep_proto::FLOAT_MINIMIZED { "guardado" } else { "mostrado" },
            "x": t.float.x, "y": t.float.y, "largura": t.float.w, "altura": t.float.h,
        })),
        "tamanho": { "colunas": t.cols, "linhas": t.rows },
        "estado": if t.finished { "exited" } else if t.busy { "running" } else { "idle" },
        "pasta": t.cwd,
        "comando": t.command,
        "clientes": t.clients,
        "estadoDaAba": (t.state != STATE_NONE).then(|| json!({
            "nivel": nivel_nome(t.state), "texto": t.state_text, "desdeMs": t.state_since,
        })),
        "ia": ia.map(|(programa, estado, fundo, modo)| {
            let mut ia = json!({ "programa": programa, "estado": estado });
            if !fundo.is_empty() {
                ia["segundoPlano"] = json!(fundo);
            }
            if let Some(modo) = modo {
                ia["modo"] = json!(modo);
            }
            ia
        }),
        "codigoDeSaida": (t.exit_code != EXIT_UNKNOWN).then_some(t.exit_code),
        // How many ends the shell announced: a new count is a command that ended, even with the code of the last.
        "saidas": t.exits,
    })
}

pub(crate) fn ls(_: &Value) -> Resposta {
    let (daemon, lista, _) = listar()?;
    let nomes = nomes();
    let ordem = ordem(&lista);
    let retrato = keep_ia::daemon::Retrato {
        daemon,
        abas: lista
            .iter()
            .flat_map(|w| w.tabs.iter().map(|t| keep_ia::daemon::Aba { ws: w.name.clone(), info: t.clone() }))
            .collect(),
        exato: daemon.pid != 0,
    };
    // Pausada pela pessoa (`keep pausar`): o turno dela não anda, e a tela parada não diz nada de novo.
    let pausas = keep_ia::pausa::do_daemon(&daemon);
    let pausa = |ws: &str, aba: u32| pausas.iter().find(|p| p.workspace == ws && p.aba == retrato.raiz(ws, aba));
    let ias: std::collections::HashMap<(String, u32), (&str, &str, Vec<String>, Option<&str>)> = keep_ia::abas::agentes(&retrato)
        .into_iter()
        .map(|(ws, aba, agente, pid)| {
            let disse = retrato.aba(&ws, aba).map_or(STATE_NONE, |a| a.info.state);
            let (estado, fundo, modo) =
                if pausa(&ws, aba).is_some() { ("pausada", Vec::new(), None) } else { ia_da_aba(&ws, aba, agente, pid, disse) };
            ((ws, aba), (agente, estado, fundo, modo))
        })
        .collect();
    let abas: Vec<Value> = lista
        .iter()
        .flat_map(|w| w.tabs.iter().map(move |t| (w, t)))
        .map(|(w, t)| {
            let ia = ias
                .get(&(w.name.clone(), t.id))
                .map(|(agente, estado, fundo, modo)| (*agente, *estado, fundo.as_slice(), *modo));
            let mut v = aba_json(&w.name, t, &nomes, ia);
            if let Some(p) = pausa(&w.name, t.id) {
                v["pausada"] = json!({ "por": p.por, "desdeMs": p.desde_ms });
            }
            v
        })
        .collect();
    Ok((
        json!({
            "ok": true,
            "daemon": { "pid": daemon.pid, "inicioMs": daemon.started_ms },
            "abas": abas,
            "workspaces": workspaces_json(&ordem.0, &nomes),
            "ordemDoApp": ordem.1,
            // The uses of a kept password waiting for the person (keep_ia::aprovacao), for the phone to answer too.
            "senhas": keep_ia::aprovacao::pedidos(),
        }),
        0,
    ))
}

/// How often `keep ls --json --seguir` looks again.
const SEGUIR_PASSO: Duration = Duration::from_secs(3);
/// How long it goes without a line while nothing changes: the same line again tells whoever reads that the stream
/// still stands (a phone watching for notices, docs/android.md, "Avisos", gives it up after 10 min without one).
const SEGUIR_FOLEGO: Duration = Duration::from_secs(240);

/// `keep ls --json --seguir`: the list as `ls` says it, with the general tabs (`gerais`, as `keep geral` says them),
/// a line each time what a phone watching for notices reads in it changes and stays so for one more look, and the same
/// line again after `SEGUIR_FOLEGO` without one. A daemon not running is a line too, and the stream goes on until it is
/// back. It ends when whoever reads it went: the channel of the ssh that ran it closed, or a line that cannot be
/// written.
pub(crate) fn seguir() -> i32 {
    let mut out = std::io::stdout();
    let mut seguida = Seguida::default();
    loop {
        if leitor_foi() {
            return 0;
        }
        let linha = linha_a_seguir();
        if seguida.vale(o_que_o_vigia_le(&linha), Instant::now()) && writeln!(out, "{linha}").and_then(|_| out.flush()).is_err() {
            return 0;
        }
        std::thread::sleep(SEGUIR_PASSO);
    }
}

/// Whether the other end of the output went (the ssh channel closed, the pipe read by nobody), asked of the system
/// without writing: sshd closes it with the channel, and a line that says the same would only go after
/// `SEGUIR_FOLEGO`.
#[cfg(unix)]
fn leitor_foi() -> bool {
    let mut saida = libc::pollfd { fd: libc::STDOUT_FILENO, events: libc::POLLOUT, revents: 0 };
    // SAFETY: one pollfd of this frame, for as long as the call.
    unsafe { libc::poll(&mut saida, 1, 0) > 0 && saida.revents & (libc::POLLHUP | libc::POLLERR) != 0 }
}

#[cfg(not(unix))]
fn leitor_foi() -> bool {
    false
}

/// When a line of `seguir` goes out: the first at once (the reader needs where things stand); then only what was read
/// twice in a row (a screen read mid-redraw, a turn read as unknown for a moment, is not news), when it changed or
/// `SEGUIR_FOLEGO` went by since the last.
#[derive(Default)]
struct Seguida {
    mandada: Option<(Value, Instant)>,
    lida: Option<Value>,
}

impl Seguida {
    fn vale(&mut self, agora: Value, quando: Instant) -> bool {
        let firme = self.lida.as_ref() == Some(&agora);
        self.lida = Some(agora.clone());
        let vale = match &self.mandada {
            None => true,
            Some((mandada, em)) => firme && (*mandada != agora || quando.duration_since(*em) >= SEGUIR_FOLEGO),
        };
        if vale {
            self.mandada = Some((agora, quando));
        }
        vale
    }
}

/// A line of `seguir`: `ls`, with the general tabs; or what kept it from the daemon.
fn linha_a_seguir() -> Value {
    match ls(&json!({})) {
        Ok((mut v, _)) => {
            v["gerais"] = keep_restauro::geral::listar().ok().and_then(|g| g.get("abas").cloned()).unwrap_or_else(|| json!([]));
            v
        }
        Err(f) => json!({ "ok": false, "erro": f.motivo, "mensagem": f.mensagem }),
    }
}

/// What, of a line of `seguir`, the phone's watching reads (apps/android/src-tauri/nucleo/src/vigia.rs, `olha`): each
/// tab's place and state, its exit code, the level of what it said, its AI's turn; the general tabs; the daemon; the
/// error; the uses of a password waiting for the person. A change in anything else (a title, a size, a folder, a name, the clients, the work a turn left running) is
/// no reason for a line.
fn o_que_o_vigia_le(linha: &Value) -> Value {
    let aba = |a: &Value| {
        json!({
            "workspace": a["workspace"], "aba": a["aba"], "painelDe": a["painelDe"], "estado": a["estado"],
            "codigoDeSaida": a["codigoDeSaida"],
            "estadoDaAba": a["estadoDaAba"].get("nivel").map(|_| json!([a["estadoDaAba"]["nivel"], a["estadoDaAba"]["desdeMs"]])),
            "ia": a["ia"].get("programa").map(|_| json!([a["ia"]["programa"], a["ia"]["estado"]])),
            "pausada": a["pausada"],
        })
    };
    let abas: Vec<Value> = linha["abas"].as_array().map(|abas| abas.iter().map(aba).collect()).unwrap_or_default();
    json!({
        "ok": linha["ok"], "erro": linha["erro"], "daemon": linha["daemon"], "gerais": linha["gerais"], "abas": abas,
        "senhas": linha["senhas"],
    })
}

/// Each workspace, in `ordem`, with the name the app shows for it.
fn workspaces_json(ordem: &[String], nomes: &Nomes) -> Vec<Value> {
    ordem.iter().map(|w| json!({ "workspace": w, "nome": nomes.workspaces.get(w) })).collect()
}

/// The workspaces in the order of the app's sidebar here, which the memory's queue opens by (`keep_restauro::fila`),
/// and whether it is the Mac app's, which `workspace.mover` changes. With `KEEP_SOCKET` naming another daemon than the
/// app's and no `KEEP_STATE_DIR` beside it, the app's sidebar is about that other one: the daemon's order.
fn ordem(lista: &[WorkspaceInfo]) -> (Vec<String>, bool) {
    let nomes: Vec<String> = lista.iter().map(|w| w.name.clone()).collect();
    let amb = keep_ia::worktrees::ambiente::Ambiente::do_sistema();
    let do_app = std::env::var_os("KEEP_STATE_DIR").is_some() || amb.socket == keep_proto::default_socket_path();
    keep_restauro::fila::ordem_dos_workspaces(amb.app.as_deref().filter(|_| do_app), &nomes)
}

/// A workspace's place in the Mac app's sidebar, the order the memory's queue opens by: right before `antes`, or last.
/// The app reads it back within seconds and shows it, as `keep ls --json` does at once.
pub(crate) fn workspace_mover(e: &Value) -> Resposta {
    let (_, lista, _) = listar()?;
    let nomes = nomes();
    let achado = |quer: String| um_so(&lista, &quer, |w| nomes.do_workspace(w), "workspace").map(|w| w.name.clone());
    let ws = achado(campo(e, "workspace").unwrap_or_default())?;
    let antes = campo(e, "antes").map(achado).transpose()?;
    if antes.as_ref() == Some(&ws) {
        return Err(falha(USO, "uso", format!("“{ws}” não vai antes de si mesmo")));
    }
    let amb = keep_ia::worktrees::ambiente::Ambiente::do_sistema();
    if std::env::var_os("KEEP_STATE_DIR").is_none() && amb.socket != keep_proto::default_socket_path() {
        return Err(falha(
            FALHA,
            "sem-app",
            "a ordem dos workspaces fica no app, que mostra outro keepd: com KEEP_SOCKET, defina também KEEP_STATE_DIR",
        ));
    }
    let app = amb.app.as_deref().ok_or_else(|| falha(FALHA, "sem-app", "o app do Keep não guarda a ordem dos workspaces neste computador"))?;
    keep_restauro::fila::mover(app, &ws, antes.as_deref()).map_err(|m| falha(FALHA, "sem-app", m))?;
    Ok((json!({ "ok": true, "workspace": ws, "ordem": ordem(&lista).0 }), 0))
}

// -------------------------------------------------------------- arquivos da conversa

/// A file of a conversation, as `arquivos` says it.
fn arquivo_json(i: &keep_conversa::Item) -> Value {
    json!({
        "caminho": i.path, "nome": i.name, "tipo": i.kind, "modificadoMs": i.modified as u64, "tamanho": i.size,
        "pasta": i.dir,
    })
}

/// Which of the paths given are here, a file or a folder (`keep-conversa`, the check of the Windows app's links), for
/// an app elsewhere that makes links of the paths a tab prints: the Android one, through SSH. Each is asked alone; the
/// caller spells a path every way it may have been meant and keeps the first that is here. The home goes with it, for
/// the `~` the caller opens.
pub(crate) fn caminhos(e: &Value) -> Resposta {
    let grupos = e["caminhos"].as_array().into_iter().flatten().map(|c| vec![c.as_str().unwrap_or_default().to_string()]).collect();
    let achados: Vec<Value> = keep_conversa::find_paths(grupos)
        .into_iter()
        .map(|h| h.map_or(Value::Null, |h| json!({ "caminho": h.path, "pasta": h.dir })))
        .collect();
    Ok((json!({ "ok": true, "casa": keep_conversa::home(), "achados": achados }), 0))
}

/// The folders the person goes to here, best first, as zoxide keeps them (`keep-conversa`, the Windows app's picker's
/// reader), for an app elsewhere to open a tab in one: the Android one, through SSH. None without zoxide.
pub(crate) fn pastas(_: &Value) -> Resposta {
    Ok((json!({ "ok": true, "pastas": keep_conversa::zoxide::directories() }), 0))
}

/// The files of the conversation of the Claude Code or the Codex in a tab, read from its transcript here
/// (`keep-conversa`, the same reader as the apps' panel): the ones the person sent, the ones the conversation made for
/// them, and this computer's Downloads. Codex's is found by the name its status line gives the conversation, as the
/// apps find it. A tab with no conversation (another program, a Claude that has not answered yet, a Codex that has not
/// named it yet) has none.
pub(crate) fn arquivos(e: &Value) -> Resposta {
    let (daemon, lista, _) = listar()?;
    let (ws, t) = alvo_em(&lista, &nomes(), e, "aba")?;
    let retrato = keep_ia::daemon::Retrato {
        daemon,
        abas: lista
            .iter()
            .flat_map(|w| w.tabs.iter().map(|t| keep_ia::daemon::Aba { ws: w.name.clone(), info: t.clone() }))
            .collect(),
        exato: daemon.pid != 0,
    };
    let conversa = match keep_ia::abas::agentes(&retrato).into_iter().find(|(w, aba, _, _)| *w == ws && *aba == t.id) {
        Some((_, _, "claude", pid)) => keep_ia::abas::conversa_do_claude(pid),
        Some((_, _, "codex", _)) => conversa_do_codex(&ws, t.id),
        _ => None,
    }
    .filter(|(_, sessao)| keep_conversa::valid_session(sessao));
    let Some((transcricao, sessao)) = conversa else {
        let nada: Vec<Value> = Vec::new();
        return Ok((
            json!({ "ok": true, "workspace": ws, "aba": t.id, "conversa": null, "enviados": nada, "feitos": nada,
                    "downloads": nada, "downloadsNegado": false }),
            0,
        ));
    };
    let mut leitor = keep_conversa::Reader::new(
        &transcricao,
        &sessao,
        keep_conversa::image_folder(),
        keep_conversa::downloads_folder(),
        &keep_conversa::home(),
    );
    let mut lidos = leitor.read();
    // Pelo SSH o macOS não deixa listar os Downloads, só ver cada arquivo: os nomes vêm do app do Keep.
    if lidos.downloads_denied {
        if let (Some(pasta), Some(nomes)) = (keep_conversa::downloads_folder(), keep_ia::aprovacao::downloads()) {
            lidos.downloads = nomes.iter().map(|n| keep_conversa::Item::of(&pasta.join(n))).collect();
            lidos.downloads_denied = false;
        }
    }
    // Os mais novos primeiro: o celular mostra só os primeiros.
    lidos.downloads.sort_by(|a, b| b.modified.total_cmp(&a.modified));
    let itens = |l: &[keep_conversa::Item]| l.iter().map(arquivo_json).collect::<Vec<_>>();
    Ok((
        json!({
            "ok": true, "workspace": ws, "aba": t.id,
            "conversa": { "transcricao": transcricao, "sessao": sessao },
            "enviados": itens(&lidos.sent), "feitos": itens(&lidos.made), "downloads": itens(&lidos.downloads),
            "downloadsNegado": lidos.downloads_denied,
        }),
        0,
    ))
}

/// The rollout and the id of the Codex conversation in a tab: the name on the screen's status line, looked up in
/// Codex's own index (`keep_conversa::codex_source`).
fn conversa_do_codex(ws: &str, aba: u32) -> Option<(String, String)> {
    let Ok(Some(ServerMsg::PreviewText(texto))) = pergunta(ClientMsg::Preview { workspace: ws.to_string(), tab: aba }) else {
        return None;
    };
    let linhas: Vec<String> = texto.lines().map(str::to_string).collect();
    let nome = keep_ia::tela::conversa_do_codex(&linhas)?;
    keep_conversa::codex_source(&nome, &keep_conversa::codex_home())
}

// -------------------------------------------------------------- keep ver

pub(crate) fn ver(e: &Value) -> Resposta {
    let vt = marca(e, "vt");
    let linhas = e.get("linhas").and_then(Value::as_u64).map(|n| n as usize);
    let (ws, t) = alvo(e)?;
    let pedido = if vt {
        ClientMsg::PreviewVt { workspace: ws.clone(), tab: t.id }
    } else {
        ClientMsg::Preview { workspace: ws.clone(), tab: t.id }
    };
    let texto = match pergunta(pedido)? {
        Some(ServerMsg::PreviewText(t)) => t,
        _ => return Err(falha(FALHA, "keepd", "o Keep não mostrou a tela")),
    };
    // The rows under the last line written are blank, and say nothing.
    let mut corpo: Vec<&str> = texto.split('\n').collect();
    if !vt {
        while corpo.last().is_some_and(|l| l.trim().is_empty()) {
            corpo.pop();
        }
    }
    if let Some(n) = linhas {
        corpo.drain(..corpo.len().saturating_sub(n));
    }
    let texto = corpo.join("\n");
    Ok((json!({ "ok": true, "workspace": ws, "aba": t.id, "texto": texto }), 0))
}

// ----------------------------------------------------------- keep enviar

/// The keys `enviar` presses, as a terminal sends them: the name, its other names, the bytes. Besides these,
/// `ctrl-a` … `ctrl-z`.
const TECLAS: &[(&str, &[&str], &str)] = &[
    ("enter", &["return"], "\r"),
    ("tab", &[], "\t"),
    ("shift-tab", &[], "\x1b[Z"),
    ("esc", &["escape"], "\x1b"),
    ("backspace", &[], "\x7f"),
    ("space", &["espaco", "espaço"], " "),
    ("up", &["cima"], "\x1b[A"),
    ("down", &["baixo"], "\x1b[B"),
    ("right", &["direita"], "\x1b[C"),
    ("left", &["esquerda"], "\x1b[D"),
    ("home", &[], "\x1b[H"),
    ("end", &[], "\x1b[F"),
    ("pgup", &["pageup"], "\x1b[5~"),
    ("pgdn", &["pagedown"], "\x1b[6~"),
    ("delete", &["del"], "\x1b[3~"),
];

/// Every key name `enviar` takes, for the method's schema.
pub(crate) fn nomes_das_teclas() -> Vec<String> {
    let nomeadas = TECLAS.iter().flat_map(|(nome, outros, _)| std::iter::once(*nome).chain(outros.iter().copied()));
    nomeadas.map(str::to_string).chain((b'a'..=b'z').map(|c| format!("ctrl-{}", c as char))).collect()
}

/// What a key sends, as a terminal sends it.
fn tecla(nome: &str) -> Option<Vec<u8>> {
    let nome = nome.to_ascii_lowercase();
    if let Some(letra) = nome.strip_prefix("ctrl-").filter(|l| l.len() == 1) {
        let c = letra.as_bytes()[0];
        return c.is_ascii_lowercase().then(|| vec![c - b'a' + 1]);
    }
    TECLAS.iter().find(|(n, outros, _)| *n == nome || outros.contains(&nome.as_str())).map(|(_, _, b)| b.as_bytes().to_vec())
}

/// Type `dados` into a tab, as a keyboard would.
fn digita(ws: &str, t: &TabInfo, dados: &[u8]) -> Result<(), Falha> {
    let aba = keep_ia::daemon::Aba { ws: ws.to_string(), info: t.clone() };
    keep_ia::daemon::Teclado::liga(&aba)
        .and_then(|mut k| {
            k.manda(dados)?;
            // The daemon reads what came before it sees the connection close.
            std::thread::sleep(Duration::from_millis(150));
            Ok(())
        })
        .map_err(|e| falha(FALHA, "envio", e))
}

pub(crate) fn enviar(e: &Value) -> Resposta {
    // In the order given: `--texto ls --tecla enter` types, then presses.
    let mut dados = Vec::new();
    for parte in e["sequencia"].as_array().into_iter().flatten() {
        if let Some(texto) = parte.get("texto").and_then(Value::as_str) {
            // Typed, never run: a line break or an escape here would press keys nobody named.
            if texto.chars().any(char::is_control) {
                return Err(falha(USO, "uso", "o texto não leva caracteres de controle (quebra de linha, Esc): use tecla"));
            }
            dados.extend_from_slice(texto.as_bytes());
        } else if let Some(nome) = parte.get("tecla").and_then(Value::as_str) {
            dados.extend(tecla(nome).ok_or_else(|| falha(USO, "uso", format!("tecla desconhecida: {nome} (keep api descrever enviar)")))?);
        }
    }
    if dados.is_empty() {
        return Err(falha(USO, "uso", "nada a enviar: --texto T e/ou --tecla K"));
    }
    if dados.len() > ENVIO_MAX {
        return Err(falha(USO, "uso", format!("mais de {} KiB de uma vez", ENVIO_MAX / 1024)));
    }
    let (ws, t) = alvo(e)?;
    // A message to an AI goes with its Enter, named or not: one left in the box waited on the person (16/12/2026).
    let mensagem = e["sequencia"].as_array().and_then(|s| match s.as_slice() {
        [texto, _] if dados.last() == Some(&b'\r') => Some((texto["texto"].as_str()?, true)),
        [texto] => Some((texto["texto"].as_str()?, false)),
        _ => None,
    });
    if let Some((texto, com_enter)) = mensagem.filter(|(texto, _)| !texto.trim().is_empty()) {
        let ia = keep_ia::tela::programa(&t.command).agente().is_some()
            || (t.busy && keep_ia::daemon::listar().ok().is_some_and(|lista| {
                keep_ia::abas::agentes(&lista).iter().any(|(w, id, _, _)| w == &ws && *id == t.id)
            }));
        if ia {
            match keep_restauro::continuar::digitar(&ws, t.id, texto, false, 0.0) {
                // A question or a window of the AI's: a letter alone is an answer to it, typed as it is.
                Err(e) if e == keep_restauro::continuar::SEM_CAIXA && !com_enter => {}
                r => {
                    r.map_err(|e| falha(FALHA, "envio", e))?;
                    return Ok((json!({ "ok": true, "workspace": ws, "aba": t.id, "bytes": dados.len() }), 0));
                }
            }
        }
    }
    digita(&ws, &t, &dados)?;
    Ok((json!({ "ok": true, "workspace": ws, "aba": t.id, "bytes": dados.len() }), 0))
}

// ---------------------------------------------------------- keep esperar

/// Wait for the command running in a tab to end: the shell back at its prompt, the end it announced (OSC 133;D,
/// counted in `exits` since `exits0`), or the tab gone. The exit code, when one was said, and the seconds it took.
fn espera_fim(ws: &str, aba: u32, exits0: u32, mut viu_rodando: bool, tempo: f64) -> Result<(Option<i32>, f64), Falha> {
    let inicio = Instant::now();
    let fim = inicio + Duration::from_secs_f64(tempo);
    loop {
        let (_, lista, _) = listar()?;
        let agora = lista.iter().find(|w| w.name == ws).and_then(|w| w.tabs.iter().find(|x| x.id == aba));
        let terminou = match agora {
            None => Some(None),
            Some(a) if a.finished => Some((a.exit_code != EXIT_UNKNOWN).then_some(a.exit_code)),
            // The shell said the command ended (OSC 133;D).
            Some(a) if a.exits != exits0 && !a.busy => Some((a.exit_code != EXIT_UNKNOWN).then_some(a.exit_code)),
            Some(a) if a.busy => {
                viu_rodando = true;
                None
            }
            Some(_) if viu_rodando || inicio.elapsed() >= PARTIDA => Some(None),
            Some(_) => None,
        };
        if let Some(codigo) = terminou {
            return Ok((codigo, inicio.elapsed().as_secs_f64()));
        }
        if Instant::now() >= fim {
            return Err(falha(FALHA, "tempo", format!("{tempo} s se passaram e a aba não terminou")));
        }
        std::thread::sleep(PASSO);
    }
}

pub(crate) fn esperar(e: &Value) -> Resposta {
    let tempo = tempo(e);
    let ate = campo(e, "ate").filter(|t| !t.is_empty());
    let (ws, t) = alvo(e)?;
    let Some(texto) = ate else {
        let (codigo, segundos) = espera_fim(&ws, t.id, t.exits, t.busy, tempo)?;
        let v = json!({ "ok": true, "workspace": ws, "aba": t.id, "terminou": true, "codigo": codigo, "segundos": segundos });
        return Ok((v, if codigo.unwrap_or(0) == 0 { 0 } else { FALHA }));
    };
    let inicio = Instant::now();
    let fim = inicio + Duration::from_secs_f64(tempo);
    loop {
        if let Some(ServerMsg::PreviewText(tela)) = pergunta(ClientMsg::Preview { workspace: ws.clone(), tab: t.id })? {
            if tela.contains(texto.as_str()) {
                let v = json!({ "ok": true, "workspace": ws, "aba": t.id, "achou": texto, "segundos": inicio.elapsed().as_secs_f64() });
                return Ok((v, 0));
            }
        }
        if Instant::now() >= fim {
            return Err(falha(FALHA, "tempo", format!("{tempo} s se passaram e a aba não mostrou o texto")));
        }
        std::thread::sleep(PASSO);
    }
}

// ------------------------------------------------------------ keep rodar

/// Type a command at a tab's prompt and press Enter; with `esperar`, wait for it and end with its code.
pub(crate) fn rodar(e: &Value) -> Resposta {
    let comando = campo(e, "comando").unwrap_or_default();
    if comando.trim().is_empty() {
        return Err(falha(USO, "uso", "rodar pede um comando (keep rodar W A -- <comando>)"));
    }
    // One line, typed as it is: Enter is pressed once, after it, by this command.
    if comando.chars().any(char::is_control) {
        return Err(falha(USO, "uso", "o comando é uma linha só, sem quebra de linha nem Esc"));
    }
    if comando.len() + 1 > ENVIO_MAX {
        return Err(falha(USO, "uso", format!("mais de {} KiB de uma vez", ENVIO_MAX / 1024)));
    }
    let tempo = tempo(e);
    let (ws, t) = alvo(e)?;
    // A command typed into a program that is not the shell — an editor, a Claude — would be read as its input.
    if t.busy {
        let programa = if t.command.is_empty() { "um programa".to_string() } else { crate::plain(&t.command) };
        return Err(falha(
            FALHA,
            "ocupada",
            format!("a aba {} de “{ws}” está rodando {programa}: rodar digita só no prompt do shell (keep enviar digita em qualquer programa)", t.id),
        ));
    }
    digita(&ws, &t, format!("{comando}\r").as_bytes())?;
    let mut v = json!({ "ok": true, "workspace": ws, "aba": t.id, "comando": comando });
    if !marca(e, "esperar") {
        return Ok((v, 0));
    }
    let (codigo, segundos) = espera_fim(&ws, t.id, t.exits, false, tempo)?;
    v["terminou"] = json!(true);
    v["codigo"] = json!(codigo);
    v["segundos"] = json!(segundos);
    // Its own code, as a shell gives it; one past what a process can end with says only that it failed.
    let saida = match codigo {
        Some(c) if (0..=255).contains(&c) => c,
        Some(_) => FALHA,
        None => 0,
    };
    Ok((v, saida))
}

// ---------------------------------------------------------- keep dividir

/// Split a pane: a new one beside it (or below), where its work is, the size it is until a window shows it.
pub(crate) fn dividir(e: &Value) -> Resposta {
    let abaixo = campo(e, "direcao").as_deref() == Some("abaixo");
    let (ws, t) = alvo(e)?;
    let (cols, rows) = if t.cols > 0 && t.rows > 0 { (t.cols, t.rows) } else { (80, 24) };
    let nova = criada(ClientMsg::NewTab {
        workspace: ws.clone(),
        cwd: (!t.cwd.is_empty()).then(|| t.cwd.clone()),
        cols,
        rows,
        split_of: t.id,
        split_dir: if abaixo { SPLIT_DOWN } else { SPLIT_RIGHT },
    })?;
    let direcao = if abaixo { "abaixo" } else { "direita" };
    Ok((json!({ "ok": true, "workspace": ws, "aba": nova, "painelDe": t.id, "direcao": direcao }), 0))
}

// ------------------------------------------------------------- keep aba

/// A name as it may be given: no control characters, the spaces of its ends gone.
fn nome_limpo(nome: &str, o_que: &str) -> Result<String, Falha> {
    if nome.chars().any(char::is_control) {
        return Err(falha(USO, "uso", format!("o nome {o_que} não leva caracteres de controle")));
    }
    Ok(nome.trim().to_string())
}

/// A new tab in a workspace (made when there is none by that name), in `pasta` or where this is run.
pub(crate) fn aba_nova(e: &Value) -> Resposta {
    let quer = nome_limpo(&campo(e, "workspace").unwrap_or_default(), "do workspace")?;
    if quer.is_empty() {
        return Err(falha(USO, "uso", "aba nova pede um workspace"));
    }
    let nome = campo(e, "nome").map(|n| nome_limpo(&n, "da aba")).transpose()?.filter(|n| !n.is_empty());
    // Read here, never run: the daemon starts the tab's shell in it.
    let pasta = match campo(e, "pasta") {
        Some(p) => {
            let caminho = std::fs::canonicalize(&p).map_err(|err| falha(USO, "uso", format!("a pasta “{p}”: {err}")))?;
            if !caminho.is_dir() {
                return Err(falha(USO, "uso", format!("“{p}” não é uma pasta")));
            }
            Some(caminho.display().to_string())
        }
        None => std::env::current_dir().ok().map(|p| p.display().to_string()),
    };
    let (_, lista, _) = listar()?;
    let nomes = nomes();
    let ws = match um_so(&lista, &quer, |w| nomes.do_workspace(w), "workspace") {
        Ok(w) => w.name.clone(),
        Err(f) if f.motivo == "sem-alvo" => quer,
        Err(f) => return Err(f),
    };
    // Where the name goes, known before the tab is made: a tab that cannot have the name it was asked for is not made.
    let onde = nome.as_ref().map(|_| onde_nomear()).transpose()?;
    let aba = criada(ClientMsg::NewTab { workspace: ws.clone(), cwd: pasta, cols: 80, rows: 24, split_of: TAB_ANY, split_dir: SPLIT_NONE })?;
    if let (Some(n), Some(onde)) = (&nome, &onde) {
        nomeia(onde, &ws, aba, Some(n));
    }
    Ok((json!({ "ok": true, "workspace": ws, "aba": aba, "nome": nome }), 0))
}

/// The name of a tab in the app (a pane names its tab); an empty one gives the tab its program's title back.
pub(crate) fn aba_renomear(e: &Value) -> Resposta {
    let nome = nome_limpo(&campo(e, "nome").unwrap_or_default(), "da aba")?;
    let (_, lista, _) = listar()?;
    let (ws, t) = alvo_em(&lista, &nomes(), e, "aba")?;
    let aba = raiz(&lista, &ws, t.id);
    nomeia(&onde_nomear()?, &ws, aba, (!nome.is_empty()).then_some(nome.as_str()));
    Ok((json!({ "ok": true, "workspace": ws, "aba": aba, "nome": (!nome.is_empty()).then_some(nome) }), 0))
}

/// The name the app shows for a workspace (`names.json`): the daemon's name stays, and finds it as ever. Empty, or the
/// workspace's own, takes the given one off.
pub(crate) fn workspace_renomear(e: &Value) -> Resposta {
    let nome = nome_limpo(&campo(e, "nome").unwrap_or_default(), "do workspace")?;
    let (_, lista, _) = listar()?;
    let nomes = nomes();
    let ws = um_so(&lista, &campo(e, "workspace").unwrap_or_default(), |w| nomes.do_workspace(w), "workspace")?.name.clone();
    let (amb, _) = onde_nomear()?;
    let dado = (!nome.is_empty() && nome != ws).then_some(nome.as_str());
    keep_restauro::trocar_nome_do_workspace_no_app(&amb, &ws, dado)
        .ok_or_else(|| falha(FALHA, "sem-app", "não consegui guardar o nome onde o app do Keep o lê"))?;
    Ok((json!({ "ok": true, "workspace": ws, "nome": dado }), 0))
}

/// Move a tab (or a pane, with the panes split off it) to another workspace; or, within its tab's workspace, a pane
/// beside another (`junto`) or out to a tab of its own (`solta`), by the app's rule for dragging a pane.
pub(crate) fn aba_mover(e: &Value) -> Resposta {
    let para = campo(e, "para");
    let junto = campo(e, "junto");
    let solta = marca(e, "solta");
    if usize::from(para.is_some()) + usize::from(junto.is_some()) + usize::from(solta) != 1 {
        return Err(falha(USO, "uso", "aba mover pede uma e só uma de: --para WORKSPACE, --junto ABA, --solta"));
    }
    if e.get("direcao").is_some() && junto.is_none() {
        return Err(falha(USO, "uso", "--direita e --abaixo valem com --junto"));
    }
    let (_, lista, _) = listar()?;
    let nomes = nomes();
    let (ws, t) = alvo_em(&lista, &nomes, e, "aba")?;
    if let Some(para) = para {
        let destino = match um_so(&lista, &para, |w| nomes.do_workspace(w), "workspace") {
            Ok(w) => w.name.clone(),
            Err(f) if f.motivo == "sem-alvo" => nome_limpo(&para, "do workspace")?,
            Err(f) => return Err(f),
        };
        if destino.is_empty() || destino == ws {
            return Err(falha(USO, "uso", format!("a aba já está em “{ws}”")));
        }
        let nova = criada(ClientMsg::MoveTab { workspace: ws.clone(), tab: t.id, to: destino.clone() })?;
        // The name goes with the tab, as the app takes it along; with nowhere to keep names, there is none to take.
        if let (TAB_ANY, Ok(onde)) = (t.split_of, onde_nomear()) {
            if let Some(nome) = nomeia(&onde, &ws, t.id, None) {
                nomeia(&onde, &destino, nova, Some(&nome));
            }
        }
        return Ok((json!({ "ok": true, "workspace": destino, "aba": nova, "de": { "workspace": ws, "aba": t.id } }), 0));
    }
    let w = lista.iter().find(|w| w.name == ws).map(|w| w.tabs.as_slice()).unwrap_or_default();
    let mut moves = vagando(w, t.id);
    if let Some(junto) = junto {
        let (_, alvo) = resolver(&lista, &nomes, &ws, &junto)?;
        if alvo.id == t.id {
            return Err(falha(USO, "uso", "um painel não vai para junto de si mesmo"));
        }
        let abaixo = campo(e, "direcao").as_deref() == Some("abaixo");
        moves.push(keep_proto::PaneMove { tab: t.id, split_of: alvo.id, split_dir: if abaixo { SPLIT_DOWN } else { SPLIT_RIGHT } });
    } else {
        if t.split_of == TAB_ANY {
            return Err(falha(USO, "uso", format!("a aba {} já é uma aba, não um painel", t.id)));
        }
        moves.push(keep_proto::PaneMove { tab: t.id, split_of: TAB_ANY, split_dir: SPLIT_NONE });
    }
    feito(ClientMsg::Rearrange { workspace: ws.clone(), moves })?;
    let (_, depois, _) = listar()?;
    let agora = depois.iter().find(|w| w.name == ws).and_then(|w| w.tabs.iter().find(|x| x.id == t.id));
    let painel_de = agora.map(|a| a.split_of).filter(|&p| p != TAB_ANY);
    Ok((json!({ "ok": true, "workspace": ws, "aba": t.id, "painelDe": painel_de }), 0))
}

/// The moves that take a pane out of its place without taking the panes split off it along (the app's `vacating`):
/// the first of them takes its place, the others hang off that one, each on its own side.
fn vagando(abas: &[TabInfo], pane: u32) -> Vec<keep_proto::PaneMove> {
    let filhos: Vec<&TabInfo> = abas.iter().filter(|t| !t.finished && t.split_of == pane && t.id != pane).collect();
    let Some(herdeiro) = filhos.first() else { return Vec::new() };
    let lugar = abas.iter().find(|t| t.id == pane).map(|t| (t.split_of, t.split_dir)).unwrap_or((TAB_ANY, SPLIT_NONE));
    let mut moves = vec![keep_proto::PaneMove { tab: herdeiro.id, split_of: lugar.0, split_dir: lugar.1 }];
    moves.extend(filhos[1..].iter().map(|f| keep_proto::PaneMove { tab: f.id, split_of: herdeiro.id, split_dir: f.split_dir }));
    moves
}

/// Close a tab with its panes, or a lone pane, as the app does: out of every list at once, its shell held for a
/// minute in which ⇧⌘T (Ctrl+Shift+Alt+T) or `ClientMsg::Reopen` brings it back.
pub(crate) fn aba_fechar(e: &Value) -> Resposta {
    let (_, lista, _) = listar()?;
    let (ws, t) = alvo_em(&lista, &nomes(), e, "aba")?;
    let w = lista.iter().find(|w| w.name == ws).map(|w| w.tabs.as_slice()).unwrap_or_default();
    // A tab goes with its panes; a pane alone, its own panes handed on as closing hands them.
    let ids: Vec<u32> = if t.split_of == TAB_ANY {
        std::iter::once(t.id).chain(w.iter().filter(|x| !x.finished && raiz(&lista, &ws, x.id) == t.id && x.id != t.id).map(|x| x.id)).collect()
    } else {
        vec![t.id]
    };
    feito(ClientMsg::CloseLater { workspace: ws.clone(), tabs: ids.clone() })?;
    Ok((json!({ "ok": true, "workspace": ws, "aba": t.id, "fechadas": ids }), 0))
}

// ------------------------------------------------------------- keep quem

pub(crate) fn quem(_: &Value) -> Resposta {
    let (daemon, lista, _) = listar()?;
    let versao = match pergunta(ClientMsg::Version)? {
        Some(ServerMsg::Version(v)) => Some(v),
        // A daemon from before the question: the next restart brings this one's.
        _ => None,
    };
    let aqui = match minha_aba(&lista) {
        Some((ws, aba)) => Some(json!({ "workspace": ws, "aba": aba })),
        None => std::env::var("KEEP_WORKSPACE").ok().filter(|w| !w.is_empty()).map(|ws| json!({ "workspace": ws, "aba": null })),
    };
    let abas: usize = lista.iter().map(|w| w.tabs.iter().filter(|t| !t.finished).count()).sum();
    Ok((
        json!({
            "ok": true,
            "versao": keep_proto::VERSION,
            "usuario": usuario(),
            "uid": uid(),
            "host": host(),
            "socket": keep_proto::socket_path().display().to_string(),
            "daemon": { "pid": daemon.pid, "inicioMs": daemon.started_ms, "versao": versao },
            "aqui": aqui,
            "workspaces": lista.len(),
            "abas": abas,
        }),
        0,
    ))
}

fn usuario() -> String {
    ["USER", "LOGNAME", "USERNAME"].iter().find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty())).unwrap_or_default()
}

#[cfg(unix)]
fn uid() -> Option<u32> {
    // SAFETY: getuid has no failure and touches no memory of ours.
    Some(unsafe { libc::getuid() })
}

#[cfg(not(unix))]
fn uid() -> Option<u32> {
    None
}

#[cfg(unix)]
fn host() -> String {
    let mut buf = [0u8; 256];
    // SAFETY: the buffer is ours and its length is said; a name that fills it is cut, never read past.
    if unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) } != 0 {
        return String::new();
    }
    let n = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..n]).into_owned()
}

#[cfg(not(unix))]
fn host() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_default()
}

// ----------------------------------------------------------- keep estado

pub(crate) fn estado(e: &Value) -> Resposta {
    let texto = campo(e, "texto").unwrap_or_default();
    let nivel = if marca(e, "limpar") {
        if e.get("nivel").is_some() || !texto.is_empty() {
            return Err(falha(USO, "uso", "--limpar não leva texto nem nível"));
        }
        STATE_NONE
    } else {
        match campo(e, "nivel") {
            Some(n) => nivel_de(&n).ok_or_else(|| falha(USO, "uso", format!("nível desconhecido: {n} (parado, trabalhando, bloqueado, concluido)")))?,
            None => STATE_WORKING,
        }
    };
    if nivel != STATE_NONE && texto.trim().is_empty() {
        return Err(falha(USO, "uso", "uso: keep estado <texto> [--nivel …] | keep estado --limpar"));
    }
    let texto = keep_proto::clean_state_text(&texto);
    // Another tab, named: from outside any tab (the functions of a config.lua, a script). Both or neither.
    let dada = match (e.get("workspace").is_some(), e.get("aba").is_some()) {
        (true, true) => Some(alvo(e)?),
        (false, false) => None,
        _ => return Err(falha(USO, "uso", "o estado de outra aba pede o workspace e a aba, os dois")),
    };
    let de_outra = dada.is_some();
    let pelo_socket = (|| {
        let (ws, t) = match dada {
            Some((ws, t)) => (ws, t.id),
            None => {
                let (_, lista, _) = listar()?;
                minha_aba(&lista).ok_or_else(|| falha(ALVO, "fora-do-keep", "este processo não roda numa aba do Keep"))?
            }
        };
        match pergunta(ClientMsg::SetState { workspace: ws.clone(), tab: t, level: nivel, text: texto.clone() })? {
            Some(ServerMsg::Ok) => Ok(json!({ "ok": true, "workspace": ws, "aba": t, "nivel": nivel_nome(nivel), "texto": texto, "via": "keepd" })),
            Some(ServerMsg::Error(e)) => Err(falha(FALHA, "keepd", e)),
            // The daemon outlives the apps: one from before this closes on the question.
            _ => Err(falha(
                FALHA,
                "keepd-antigo",
                "o daemon do Keep em execução é de antes dos estados de aba: eles passam a valer quando ele for trocado, no próximo reinício do computador",
            )),
        }
    })();
    match pelo_socket {
        Ok(v) => Ok((v, 0)),
        // A program held to a folder is denied the socket, and one whose tab the process tree no longer leads
        // to is not found by it: the terminal still reaches the daemon — its own tab's, never another's.
        Err(f) if !de_outra && (f.codigo == SEM_DAEMON || f.codigo == ALVO) => match pelo_terminal(nivel, &texto) {
            Some(dispositivo) => Ok((json!({ "ok": true, "nivel": nivel_nome(nivel), "texto": texto, "via": "terminal", "terminal": dispositivo }), 0)),
            None => Err(f),
        },
        Err(f) => Err(f),
    }
}

/// The tab this process runs in: the first of its ancestors that is a tab's shell.
fn minha_aba(lista: &[WorkspaceInfo]) -> Option<(String, u32)> {
    let shells: std::collections::HashMap<u32, (String, u32)> = lista
        .iter()
        .flat_map(|w| w.tabs.iter().filter(|t| !t.finished && t.shell_pid != 0).map(move |t| (t.shell_pid, (w.name.clone(), t.id))))
        .collect();
    let mut pid = std::process::id();
    for _ in 0..128 {
        if let Some(aba) = shells.get(&pid) {
            return Some(aba.clone());
        }
        pid = keep_ia::processos::pai(pid).filter(|&p| p != 0 && p != pid)?;
    }
    None
}

/// Write the state mark to the terminal of the tab this process runs in: its own, or else the nearest ancestor's (an
/// AI's shell has none of its own). Only inside a tab of the Keep (`KEEP_WORKSPACE`), where the daemon reads it.
#[cfg(unix)]
fn pelo_terminal(nivel: u8, texto: &str) -> Option<String> {
    no_terminal(&keep_proto::mark::state_mark(nivel, texto))
}

/// Write `marca` to the terminal of the tab this process runs in: its own, or else the nearest ancestor's (an AI's
/// shell has none of its own). Only inside a tab of the Keep (`KEEP_WORKSPACE`), where the daemon and the clients
/// read it. The terminal's device, when written.
#[cfg(unix)]
pub(crate) fn no_terminal(marca: &[u8]) -> Option<String> {
    std::env::var_os("KEEP_WORKSPACE")?;
    let escreve = |caminho: &str| {
        let mut f = std::fs::OpenOptions::new().write(true).open(caminho).ok()?;
        f.write_all(marca).ok()?;
        Some(caminho.to_string())
    };
    if let Some(feito) = escreve("/dev/tty") {
        return Some(feito);
    }
    let mut pid = std::process::id();
    for _ in 0..128 {
        pid = keep_ia::processos::pai(pid).filter(|&p| p > 1 && p != pid)?;
        if let Some(d) = keep_ia::processos::dispositivo_do_terminal(pid) {
            return escreve(&d);
        }
    }
    None
}

#[cfg(not(unix))]
fn pelo_terminal(_nivel: u8, _texto: &str) -> Option<String> {
    None
}

/// The plain `keep ls`'s word for a tab's state, when it said one.
pub fn estado_curto(t: &TabInfo) -> Option<String> {
    (t.state != STATE_NONE).then(|| {
        let texto = crate::plain(&t.state_text);
        if texto.is_empty() { nivel_nome(t.state).to_string() } else { format!("{texto} ({})", nivel_nome(t.state)) }
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    fn aba(id: u32, titulo: &str, split_of: u32) -> TabInfo {
        TabInfo { id, title: titulo.into(), split_of, ..TabInfo::default() }
    }

    fn lista() -> Vec<WorkspaceInfo> {
        vec![
            WorkspaceInfo { name: "keep".into(), tabs: vec![aba(1, "zsh", 0), aba(2, "✳ testes", 0), aba(3, "zsh", 2)] },
            WorkspaceInfo { name: "Keep-dev".into(), tabs: vec![aba(1, "Build", 0)] },
            WorkspaceInfo { name: "Keep".into(), tabs: vec![aba(1, "zsh", 0)] },
            WorkspaceInfo { name: "clinica".into(), tabs: vec![TabInfo { finished: true, ..aba(4, "morta", 0) }] },
        ]
    }

    fn nomes() -> Nomes {
        Nomes {
            abas: [(("keep".to_string(), 2), "Testes".to_string())].into_iter().collect(),
            workspaces: [("clinica".to_string(), "Clínica".to_string())].into_iter().collect(),
        }
    }

    fn alvo(ws: &str, aba: &str) -> Result<(String, u32), i32> {
        resolver(&lista(), &nomes(), ws, aba).map(|(w, t)| (w, t.id)).map_err(|f| f.codigo)
    }

    #[test]
    fn o_alvo_se_resolve_por_numero_ou_nome() {
        assert_eq!(alvo("keep", "1"), Ok(("keep".into(), 1)));
        // The app's name, exactly or ignoring case; a pane wears its tab's.
        assert_eq!(alvo("keep", "Testes"), Ok(("keep".into(), 2)));
        assert_eq!(alvo("keep-dev", "build"), Ok(("Keep-dev".into(), 1)));
        // Two tabs titled alike, two workspaces alike ignoring case: ambiguous, never a guess. Exactly is not.
        assert_eq!(alvo("keep", "zsh"), Err(ALVO));
        assert_eq!(alvo("KEEP", "1"), Err(ALVO));
        assert_eq!(alvo("Keep", "1"), Ok(("Keep".into(), 1)));
        // The app's workspace name names it; a tab that ended is not a target.
        assert_eq!(alvo("Clínica", "4"), Err(ALVO));
        assert_eq!(alvo("keep", "9"), Err(ALVO));
        assert_eq!(alvo("nenhum", "1"), Err(ALVO));
        assert_eq!(nomes().da_aba("keep", &aba(3, "zsh", 2)), "Testes");
    }

    #[test]
    fn o_painel_flutuante_aparece_no_json() {
        let solto = aba_json("keep", &aba(1, "zsh", 0), &nomes(), None);
        assert!(solto["flutua"].is_null(), "{solto}");
        let float = keep_proto::Float { mode: keep_proto::FLOAT_MINIMIZED, x: 1, y: 2, w: 3000, h: 4000 };
        let guardado = aba_json("keep", &TabInfo { float, ..aba(3, "zsh", 2) }, &nomes(), None);
        assert_eq!(guardado["flutua"], json!({ "modo": "guardado", "x": 1, "y": 2, "largura": 3000, "altura": 4000 }));
        let mostrado = TabInfo { float: keep_proto::Float { mode: keep_proto::FLOAT_SHOWN, ..float }, ..aba(3, "zsh", 2) };
        assert_eq!(aba_json("keep", &mostrado, &nomes(), None)["flutua"]["modo"], "mostrado");
        // In the split, with the frame it last floated in kept: not floating.
        let de_volta = TabInfo { float: keep_proto::Float { mode: keep_proto::FLOAT_NONE, ..float }, ..aba(3, "zsh", 2) };
        assert!(aba_json("keep", &de_volta, &nomes(), None)["flutua"].is_null());
    }

    #[test]
    fn o_painel_diz_de_que_lado_saiu() {
        assert!(aba_json("keep", &aba(1, "zsh", 0), &nomes(), None)["direcao"].is_null());
        let abaixo = TabInfo { split_dir: SPLIT_DOWN, ..aba(3, "zsh", 2) };
        assert_eq!(aba_json("keep", &abaixo, &nomes(), None)["direcao"], "abaixo");
        let direita = TabInfo { split_dir: SPLIT_RIGHT, ..aba(3, "zsh", 2) };
        assert_eq!(aba_json("keep", &direita, &nomes(), None)["direcao"], "direita");
    }

    #[test]
    fn cada_workspace_vem_com_o_nome_que_o_app_mostra() {
        let ordem: Vec<String> = ["clinica", "keep", "Keep-dev", "Keep"].map(String::from).to_vec();
        assert_eq!(
            workspaces_json(&ordem, &nomes()),
            vec![
                json!({ "workspace": "clinica", "nome": "Clínica" }),
                json!({ "workspace": "keep", "nome": null }),
                json!({ "workspace": "Keep-dev", "nome": null }),
                json!({ "workspace": "Keep", "nome": null }),
            ]
        );
    }

    #[test]
    fn as_teclas_sao_as_de_um_terminal() {
        assert_eq!(tecla("enter"), Some(b"\r".to_vec()));
        assert_eq!(tecla("ctrl-c"), Some(vec![3]));
        assert_eq!(tecla("CTRL-D"), Some(vec![4]));
        assert_eq!(tecla("esc"), Some(b"\x1b".to_vec()));
        assert_eq!(tecla("up"), Some(b"\x1b[A".to_vec()));
        assert_eq!(tecla("cima"), Some(b"\x1b[A".to_vec()));
        assert_eq!(tecla("ctrl-1"), None);
        assert_eq!(tecla("hiper"), None);
        // Every name the schema offers presses something.
        assert!(nomes_das_teclas().iter().all(|n| tecla(n).is_some()));
        assert!(nomes_das_teclas().contains(&"ctrl-z".to_string()));
    }

    /// A pane taken out of its place leaves the panes split off it where it was: the first takes its place, the
    /// others hang off that one (the Mac's `vacating`).
    #[test]
    fn o_painel_que_sai_deixa_os_seus_no_lugar() {
        let abas = vec![
            aba(1, "a", 0),
            TabInfo { split_dir: SPLIT_RIGHT, ..aba(2, "b", 1) },
            TabInfo { split_dir: SPLIT_DOWN, ..aba(3, "c", 2) },
            TabInfo { split_dir: SPLIT_RIGHT, ..aba(4, "d", 2) },
        ];
        let m = |tab, split_of, split_dir| keep_proto::PaneMove { tab, split_of, split_dir };
        assert_eq!(vagando(&abas, 2), vec![m(3, 1, SPLIT_RIGHT), m(4, 3, SPLIT_RIGHT)]);
        assert_eq!(vagando(&abas, 3), vec![]);
        assert_eq!(vagando(&abas, 1), vec![m(2, 0, SPLIT_NONE)]);
    }

    #[test]
    fn a_raiz_de_um_painel_e_a_aba_dele() {
        let l = vec![WorkspaceInfo { name: "w".into(), tabs: vec![aba(1, "a", 0), aba(2, "b", 1), aba(3, "c", 2), aba(4, "d", 0)] }];
        assert_eq!(raiz(&l, "w", 3), 1);
        assert_eq!(raiz(&l, "w", 4), 4);
        assert_eq!(raiz(&l, "outro", 3), 3);
    }

    #[test]
    fn o_trabalho_que_o_turno_deixou_rodando_conta_como_trabalho_e_diz_qual() {
        let lido = std::cell::Cell::new(0);
        let rodape = || {
            lido.set(lido.get() + 1);
            vec!["1 shell".to_string(), "1 monitor".to_string()]
        };
        // Over, with a shell and a monitor it left: at work, and which; the screen read for it alone.
        assert_eq!(turno_da_sessao("shell", rodape), Some(("trabalhando", vec!["1 shell".into(), "1 monitor".into()])));
        assert_eq!(lido.get(), 1);
        for (status, turno) in [("busy", "trabalhando"), ("waiting", "esperando"), ("idle", "parado")] {
            assert_eq!(turno_da_sessao(status, rodape), Some((turno, Vec::new())));
        }
        assert_eq!(lido.get(), 1, "a tela foi lida sem trabalho deixado pelo turno");
        // The footer out of sight: still work left running, never the turn at work (pedido de 18/12/2026).
        assert_eq!(turno_da_sessao("shell", Vec::new), Some(("trabalhando", vec!["tarefa".into()])));
        // A status it does not know: the screen says.
        assert_eq!(turno_da_sessao("", rodape), None);
    }

    #[test]
    fn a_linha_seguida_sai_no_comeco_na_mudanca_firme_e_no_folego() {
        let t0 = Instant::now();
        let s = |n: u64| t0 + Duration::from_secs(n);
        let mut seguida = Seguida::default();
        assert!(seguida.vale(json!(1), s(0)), "the first line, at once");
        assert!(!seguida.vale(json!(1), s(3)), "the same, again");
        // A change read once (a screen mid-redraw) is not news; read twice, it is, once.
        assert!(!seguida.vale(json!(2), s(6)));
        assert!(!seguida.vale(json!(1), s(9)));
        assert!(!seguida.vale(json!(2), s(12)));
        assert!(seguida.vale(json!(2), s(15)));
        assert!(!seguida.vale(json!(2), s(18)));
        // Nothing new for SEGUIR_FOLEGO: the same line again, and then not until the next.
        assert!(!seguida.vale(json!(2), s(15 + 239)));
        assert!(seguida.vale(json!(2), s(15 + 240)));
        assert!(!seguida.vale(json!(2), s(15 + 243)));
        // Due again, but read mid-redraw: not that; the next firm reading goes.
        assert!(!seguida.vale(json!(3), s(15 + 480)));
        assert!(!seguida.vale(json!(2), s(15 + 483)));
        assert!(seguida.vale(json!(2), s(15 + 486)));
    }

    #[test]
    fn a_linha_seguida_so_muda_com_o_que_o_vigia_do_celular_le() {
        let linha = |titulo: &str, estado_ia: &str, fundo: &[&str], gerais: Value| {
            json!({
                "ok": true, "daemon": { "pid": 7, "inicioMs": 1 }, "gerais": gerais,
                "workspaces": [{ "workspace": "w", "nome": titulo }],
                "abas": [{
                    "workspace": "w", "aba": 1, "nome": titulo, "titulo": titulo, "painelDe": null, "estado": "running",
                    "tamanho": { "colunas": 80, "linhas": 24 }, "pasta": titulo, "comando": "claude", "clientes": 1,
                    "codigoDeSaida": null, "saidas": 3, "estadoDaAba": { "nivel": "trabalhando", "texto": titulo, "desdeMs": 5 },
                    "ia": { "programa": "claude", "estado": estado_ia, "segundoPlano": fundo },
                }],
            })
        };
        let base = o_que_o_vigia_le(&linha("um", "trabalhando", &[], json!([])));
        // A title, a name, a folder, what the tab wrote, the work left running: the same for the phone.
        assert_eq!(o_que_o_vigia_le(&linha("dois", "trabalhando", &["1 shell"], json!([]))), base);
        // The turn, the general tabs: news.
        assert_ne!(o_que_o_vigia_le(&linha("um", "esperando", &[], json!([]))), base);
        assert_ne!(o_que_o_vigia_le(&linha("um", "trabalhando", &[], json!([{ "workspace": "w", "aba": 1 }]))), base);
        // The daemon gone, and back.
        let sem = json!({ "ok": false, "erro": "sem-keepd", "mensagem": "o keepd não está rodando" });
        assert_ne!(o_que_o_vigia_le(&sem), base);
    }

    #[test]
    fn o_trabalho_em_segundo_plano_vai_no_json_so_quando_ha() {
        let nomes = Nomes { abas: Default::default(), workspaces: Default::default() };
        let t = aba(1, "zsh", 0);
        let fundo = ["2 shells".to_string()];
        let com = aba_json("w", &t, &nomes, Some(("claude", "trabalhando", &fundo, None)));
        assert_eq!(com["ia"], json!({ "programa": "claude", "estado": "trabalhando", "segundoPlano": ["2 shells"] }));
        let sem = aba_json("w", &t, &nomes, Some(("claude", "trabalhando", &[], None)));
        assert_eq!(sem["ia"], json!({ "programa": "claude", "estado": "trabalhando" }));
    }

    #[test]
    fn o_modo_do_claude_vai_no_json_so_quando_ha() {
        let nomes = Nomes { abas: Default::default(), workspaces: Default::default() };
        let t = aba(1, "claude", 0);
        let com = aba_json("w", &t, &nomes, Some(("claude", "trabalhando", &[], Some("bypass"))));
        assert_eq!(com["ia"], json!({ "programa": "claude", "estado": "trabalhando", "modo": "bypass" }));
        let sem = aba_json("w", &t, &nomes, Some(("claude", "parado", &[], None)));
        assert!(sem["ia"].get("modo").is_none());
    }
}
