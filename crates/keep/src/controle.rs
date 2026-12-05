//! The Keep driven from a script or from another program — an AI in another
//! tab — in the manner of rex's `capture`, `send` and `wait`:
//!
//! ```text
//! keep ls --json                                   the tabs, with their state
//! keep ver <workspace> <aba> [--vt] [--linhas N]   the screen and its history
//! keep enviar <workspace> <aba> [--texto T] [--tecla K]…
//! keep esperar <workspace> <aba> [--tempo S] [--ate TEXTO]
//! keep estado <texto> [--nivel parado|trabalhando|bloqueado|concluido] | --limpar
//! ```
//!
//! Every one answers in JSON with `--json`, and ends with the same codes: 0
//! done; 1 failed or out of time; 2 a flag it does not take; 3 no such
//! workspace or tab, or more than one; 4 no daemon to ask. None starts a
//! daemon: a tab to look at needs one already running.
//!
//! A tab is named by its number (the one `keep ls` shows) or by its name:
//! the one given in the app, or its title. Nothing typed into a tab is run
//! here: the bytes go to the tab's program, as a keyboard's would.

use std::io::Write;
use std::time::{Duration, Instant};

use keep_proto::{
    ClientMsg, DaemonInfo, EXIT_UNKNOWN, STATE_BLOCKED, STATE_DONE, STATE_IDLE, STATE_NONE, STATE_WORKING, ServerMsg,
    TabInfo, WorkspaceInfo,
};
use serde_json::{Value, json};

const FALHA: i32 = 1;
const USO: i32 = 2;
const ALVO: i32 = 3;
const SEM_DAEMON: i32 = 4;

/// The most `keep enviar` types in one go.
const ENVIO_MAX: usize = 64 * 1024;
/// How often `keep esperar` looks.
const PASSO: Duration = Duration::from_millis(150);
/// How long `keep esperar` gives a command just sent to start: past this, a
/// tab at its prompt has finished rather than not begun.
const PARTIDA: Duration = Duration::from_secs(1);
const TEMPO_PADRAO: f64 = 300.0;

struct Falha {
    codigo: i32,
    motivo: &'static str,
    mensagem: String,
}

fn falha(codigo: i32, motivo: &'static str, mensagem: impl Into<String>) -> Falha {
    Falha { codigo, motivo, mensagem: mensagem.into() }
}

/// The answer, in JSON or as `texto` says it; and the code to end with.
fn conclui(json: bool, r: Result<(Value, i32), Falha>, texto: impl FnOnce(&Value) -> String) -> i32 {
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

// ------------------------------------------------------------------ flags

struct Opcoes {
    pos: Vec<String>,
    json: bool,
    /// The flags with a value, in the order given: `keep enviar` types them in it.
    valores: Vec<(String, String)>,
    marcas: Vec<String>,
}

impl Opcoes {
    fn valor(&self, nome: &str) -> Option<&str> {
        self.valores.iter().rev().find(|(k, _)| k == nome).map(|(_, v)| v.as_str())
    }
    fn tem(&self, nome: &str) -> bool {
        self.marcas.iter().any(|m| m == nome)
    }
}

/// `--nome valor`, `--nome=valor`, `--marca`, and `--` before positionals that start with a dash.
fn opcoes(args: &[String], com_valor: &[&str], sem_valor: &[&str]) -> Result<Opcoes, Falha> {
    let mut o = Opcoes { pos: Vec::new(), json: false, valores: Vec::new(), marcas: Vec::new() };
    let mut i = 0;
    let mut so_posicoes = false;
    while i < args.len() {
        let a = &args[i];
        i += 1;
        let Some(nome) = a.strip_prefix("--").filter(|_| !so_posicoes) else {
            o.pos.push(a.clone());
            continue;
        };
        if nome.is_empty() {
            so_posicoes = true;
            continue;
        }
        let (nome, junto) = match nome.split_once('=') {
            Some((n, v)) => (n, Some(v.to_string())),
            None => (nome, None),
        };
        if nome == "json" && junto.is_none() {
            o.json = true;
        } else if com_valor.contains(&nome) {
            let v = match junto {
                Some(v) => v,
                None => {
                    let v = args.get(i).cloned().ok_or_else(|| falha(USO, "uso", format!("--{nome} pede um valor")))?;
                    i += 1;
                    v
                }
            };
            o.valores.push((nome.to_string(), v));
        } else if sem_valor.contains(&nome) && junto.is_none() {
            o.marcas.push(nome.to_string());
        } else {
            return Err(falha(USO, "uso", format!("opção desconhecida: --{nome}")));
        }
    }
    Ok(o)
}

/// `--json` anywhere among the arguments, to answer a bad flag in JSON too.
fn quer_json(args: &[String]) -> bool {
    args.iter().take_while(|a| *a != "--").any(|a| a == "--json")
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
    Ok(ServerMsg::read(&mut s).ok().flatten())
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
    let w = um_so(lista, ws, |w| vec![w.name.clone(), nomes.workspaces.get(&w.name).cloned().unwrap_or_default()], "workspace")?;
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

fn alvo(o: &Opcoes, comando: &str) -> Result<(String, TabInfo), Falha> {
    let [ws, aba] = &o.pos[..] else {
        return Err(falha(USO, "uso", format!("uso: keep {comando} <workspace> <aba> (keep help)")));
    };
    let (_, lista, _) = listar()?;
    resolver(&lista, &nomes(), ws, aba)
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

/// Where the turn of the Claude or Codex in a tab stands: the Claude's own session first, the screen after.
fn estado_da_ia(ws: &str, aba: u32, agente: &str, pid: u32) -> &'static str {
    if agente == "claude" {
        if let Some(s) = keep_ia::sessoes::sessao_claude(pid) {
            if s.esperando() {
                return "esperando";
            }
            if s.trabalhando() {
                return "trabalhando";
            }
            if s.status == "idle" {
                return "parado";
            }
        }
    }
    let Ok(vt) = keep_ia::daemon::tela_vt(ws, aba) else { return "desconhecido" };
    let (linhas, limpas) = keep_ia::tela::as_duas(&vt);
    match keep_ia::tela::situacao(&keep_ia::tela::programa(agente), &linhas, &limpas) {
        (keep_ia::tela::Estado::Dialogo, _) => "esperando",
        (keep_ia::tela::Estado::Ocupada, d) if d == "trabalhando" => "trabalhando",
        (keep_ia::tela::Estado::Ocupada, _) => "desconhecido",
        _ => "parado",
    }
}

fn aba_json(ws: &str, t: &TabInfo, nomes: &Nomes, ia: Option<(&str, &str)>) -> Value {
    json!({
        "workspace": ws,
        "aba": t.id,
        "nome": nomes.da_aba(ws, t),
        "titulo": crate::plain(&t.title),
        "painelDe": (t.split_of != 0).then_some(t.split_of),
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
        "ia": ia.map(|(programa, estado)| json!({ "programa": programa, "estado": estado })),
        "codigoDeSaida": (t.exit_code != EXIT_UNKNOWN).then_some(t.exit_code),
    })
}

pub fn ls_json() -> i32 {
    let r = (|| {
        let (daemon, lista, _) = listar()?;
        let nomes = nomes();
        let retrato = keep_ia::daemon::Retrato {
            daemon,
            abas: lista
                .iter()
                .flat_map(|w| w.tabs.iter().map(|t| keep_ia::daemon::Aba { ws: w.name.clone(), info: t.clone() }))
                .collect(),
            exato: daemon.pid != 0,
        };
        let ias: std::collections::HashMap<(String, u32), (&str, &str)> = keep_ia::abas::agentes(&retrato)
            .into_iter()
            .map(|(ws, aba, agente, pid)| {
                let estado = estado_da_ia(&ws, aba, agente, pid);
                ((ws, aba), (agente, estado))
            })
            .collect();
        let abas: Vec<Value> = lista
            .iter()
            .flat_map(|w| w.tabs.iter().map(move |t| (w, t)))
            .map(|(w, t)| aba_json(&w.name, t, &nomes, ias.get(&(w.name.clone(), t.id)).copied()))
            .collect();
        Ok((json!({ "ok": true, "daemon": { "pid": daemon.pid, "inicioMs": daemon.started_ms }, "abas": abas }), 0))
    })();
    conclui(true, r, |_| String::new())
}

// -------------------------------------------------------------- keep ver

pub fn ver(args: &[String]) -> i32 {
    let json = quer_json(args);
    let r = (|| {
        let o = opcoes(args, &["linhas"], &["vt"])?;
        let linhas = match o.valor("linhas") {
            Some(n) => Some(n.parse::<usize>().map_err(|_| falha(USO, "uso", "--linhas pede um número"))?),
            None => None,
        };
        let (ws, t) = alvo(&o, "ver")?;
        let pedido = if o.tem("vt") {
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
        if !o.tem("vt") {
            while corpo.last().is_some_and(|l| l.trim().is_empty()) {
                corpo.pop();
            }
        }
        if let Some(n) = linhas {
            corpo.drain(..corpo.len().saturating_sub(n));
        }
        let texto = corpo.join("\n");
        Ok((json!({ "ok": true, "workspace": ws, "aba": t.id, "texto": texto }), 0))
    })();
    conclui(json, r, |v| {
        let t = v["texto"].as_str().unwrap_or_default();
        if t.is_empty() { String::new() } else { format!("{t}\n") }
    })
}

// ----------------------------------------------------------- keep enviar

/// What a key sends, as a terminal sends it.
fn tecla(nome: &str) -> Option<Vec<u8>> {
    let nome = nome.to_ascii_lowercase();
    if let Some(letra) = nome.strip_prefix("ctrl-").filter(|l| l.len() == 1) {
        let c = letra.as_bytes()[0];
        return c.is_ascii_lowercase().then(|| vec![c - b'a' + 1]);
    }
    Some(
        match nome.as_str() {
            "enter" | "return" => "\r",
            "tab" => "\t",
            "shift-tab" => "\x1b[Z",
            "esc" | "escape" => "\x1b",
            "backspace" => "\x7f",
            "space" | "espaco" | "espaço" => " ",
            "up" | "cima" => "\x1b[A",
            "down" | "baixo" => "\x1b[B",
            "right" | "direita" => "\x1b[C",
            "left" | "esquerda" => "\x1b[D",
            "home" => "\x1b[H",
            "end" => "\x1b[F",
            "pgup" | "pageup" => "\x1b[5~",
            "pgdn" | "pagedown" => "\x1b[6~",
            "delete" | "del" => "\x1b[3~",
            _ => return None,
        }
        .as_bytes()
        .to_vec(),
    )
}

pub fn enviar(args: &[String]) -> i32 {
    let json = quer_json(args);
    let r = (|| {
        let o = opcoes(args, &["texto", "tecla"], &[])?;
        // In the order given: `--texto ls --tecla enter` types, then presses.
        let mut dados = Vec::new();
        for (k, v) in &o.valores {
            if k == "texto" {
                // Typed, never run: a line break or an escape here would press keys nobody named.
                if v.chars().any(char::is_control) {
                    return Err(falha(USO, "uso", "--texto não leva caracteres de controle (quebra de linha, Esc): use --tecla"));
                }
                dados.extend_from_slice(v.as_bytes());
            } else {
                dados.extend(tecla(v).ok_or_else(|| falha(USO, "uso", format!("tecla desconhecida: {v} (keep help)")))?);
            }
        }
        if dados.is_empty() {
            return Err(falha(USO, "uso", "nada a enviar: --texto T e/ou --tecla K"));
        }
        if dados.len() > ENVIO_MAX {
            return Err(falha(USO, "uso", format!("mais de {} KiB de uma vez", ENVIO_MAX / 1024)));
        }
        let (ws, t) = alvo(&o, "enviar")?;
        let aba = keep_ia::daemon::Aba { ws: ws.clone(), info: t.clone() };
        keep_ia::daemon::Teclado::liga(&aba)
            .and_then(|mut k| {
                k.manda(&dados)?;
                // The daemon reads what came before it sees the connection close.
                std::thread::sleep(Duration::from_millis(150));
                Ok(())
            })
            .map_err(|e| falha(FALHA, "envio", e))?;
        Ok((json!({ "ok": true, "workspace": ws, "aba": t.id, "bytes": dados.len() }), 0))
    })();
    conclui(json, r, |_| String::new())
}

// ---------------------------------------------------------- keep esperar

pub fn esperar(args: &[String]) -> i32 {
    let json = quer_json(args);
    let r = (|| {
        let o = opcoes(args, &["tempo", "ate"], &[])?;
        let tempo = match o.valor("tempo") {
            Some(s) => s.parse::<f64>().ok().filter(|s| s.is_finite() && *s >= 0.0).ok_or_else(|| falha(USO, "uso", "--tempo pede segundos"))?,
            None => TEMPO_PADRAO,
        };
        let ate = o.valor("ate").map(str::to_string).filter(|t| !t.is_empty());
        let (ws, t) = alvo(&o, "esperar")?;
        let inicio = Instant::now();
        let fim = inicio + Duration::from_secs_f64(tempo.min(30.0 * 86400.0));
        let base = (ws.clone(), t.id);
        let exits0 = t.exits;
        let mut viu_rodando = t.busy;
        loop {
            if let Some(texto) = &ate {
                if let Some(ServerMsg::PreviewText(tela)) = pergunta(ClientMsg::Preview { workspace: base.0.clone(), tab: base.1 })? {
                    if tela.contains(texto.as_str()) {
                        return Ok((json!({ "ok": true, "workspace": ws, "aba": t.id, "achou": texto, "segundos": inicio.elapsed().as_secs_f64() }), 0));
                    }
                }
            } else {
                let (_, lista, _) = listar()?;
                let agora = lista.iter().find(|w| w.name == base.0).and_then(|w| w.tabs.iter().find(|x| x.id == base.1));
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
                    let v = json!({ "ok": true, "workspace": ws, "aba": t.id, "terminou": true, "codigo": codigo, "segundos": inicio.elapsed().as_secs_f64() });
                    return Ok((v, if codigo.unwrap_or(0) == 0 { 0 } else { FALHA }));
                }
            }
            if Instant::now() >= fim {
                return Err(falha(FALHA, "tempo", format!("{tempo} s se passaram e a aba não {}", if ate.is_some() { "mostrou o texto" } else { "terminou" })));
            }
            std::thread::sleep(PASSO);
        }
    })();
    conclui(json, r, |v| match v.get("codigo") {
        Some(Value::Number(n)) => format!("terminou com o código {n}\n"),
        _ => String::new(),
    })
}

// ----------------------------------------------------------- keep estado

pub fn estado(args: &[String]) -> i32 {
    let json = quer_json(args);
    let r = (|| {
        let o = opcoes(args, &["nivel"], &["limpar"])?;
        let texto = o.pos.join(" ");
        let nivel = if o.tem("limpar") {
            if o.valor("nivel").is_some() || !texto.is_empty() {
                return Err(falha(USO, "uso", "--limpar não leva texto nem nível"));
            }
            STATE_NONE
        } else {
            match o.valor("nivel") {
                Some(n) => nivel_de(n).ok_or_else(|| falha(USO, "uso", format!("nível desconhecido: {n} (parado, trabalhando, bloqueado, concluido)")))?,
                None => STATE_WORKING,
            }
        };
        if nivel != STATE_NONE && texto.trim().is_empty() {
            return Err(falha(USO, "uso", "uso: keep estado <texto> [--nivel …] | keep estado --limpar"));
        }
        let texto = keep_proto::clean_state_text(&texto);
        let pelo_socket = (|| {
            let (_, lista, _) = listar()?;
            let (ws, t) = minha_aba(&lista).ok_or_else(|| falha(ALVO, "fora-do-keep", "este processo não roda numa aba do Keep"))?;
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
            // to is not found by it: the terminal still reaches the daemon.
            Err(f) if f.codigo == SEM_DAEMON || f.codigo == ALVO => match pelo_terminal(nivel, &texto) {
                Some(dispositivo) => Ok((json!({ "ok": true, "nivel": nivel_nome(nivel), "texto": texto, "via": "terminal", "terminal": dispositivo }), 0)),
                None => Err(f),
            },
            Err(f) => Err(f),
        }
    })();
    conclui(json, r, |_| String::new())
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
        f.write_all(&marca).ok()?;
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
    fn as_opcoes_recusam_o_que_nao_conhecem() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let o = opcoes(&a(&["w", "1", "--texto", "ls -la", "--tecla=enter", "--json"]), &["texto", "tecla"], &[]).ok().unwrap();
        assert_eq!(o.pos, a(&["w", "1"]));
        assert!(o.json);
        assert_eq!(o.valores, vec![("texto".into(), "ls -la".into()), ("tecla".into(), "enter".into())]);
        assert_eq!(opcoes(&a(&["--tempo"]), &["tempo"], &[]).err().map(|f| f.codigo), Some(USO));
        assert_eq!(opcoes(&a(&["--vt=1"]), &[], &["vt"]).err().map(|f| f.codigo), Some(USO));
        assert_eq!(opcoes(&a(&["--nada"]), &[], &[]).err().map(|f| f.codigo), Some(USO));
        assert_eq!(opcoes(&a(&["--", "--limpar"]), &[], &["limpar"]).ok().unwrap().pos, a(&["--limpar"]));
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
    fn as_teclas_sao_as_de_um_terminal() {
        assert_eq!(tecla("enter"), Some(b"\r".to_vec()));
        assert_eq!(tecla("ctrl-c"), Some(vec![3]));
        assert_eq!(tecla("CTRL-D"), Some(vec![4]));
        assert_eq!(tecla("esc"), Some(b"\x1b".to_vec()));
        assert_eq!(tecla("up"), Some(b"\x1b[A".to_vec()));
        assert_eq!(tecla("ctrl-1"), None);
        assert_eq!(tecla("hiper"), None);
    }
}
