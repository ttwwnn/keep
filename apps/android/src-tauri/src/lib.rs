//! Keep para Android (docs/android.md): the paired computers, their workspaces and tabs, a tab on the screen, and the
//! notifications of what happens in the tabs. The core (nucleo) does the SSH, the protocol and the news; this keeps
//! the computers the person paired, the open tabs, the watching, and the device's side — the Keystore, the camera,
//! the screen's protection, the clipboard, the file picker, the notifications — through the plugin in gen/android
//! (AparelhoPlugin.kt).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use keep_android_nucleo::{Aba, AbaVista, Assinador, Computador, Conexao, Evento, Flutua, PedidoDeSenha, Preferencias, Vigia};
use serde::{Deserialize, Serialize};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Manager, State};

mod aparelho;
#[cfg(target_os = "android")]
mod assistente;

/// What the page is told about a computer.
#[derive(Serialize)]
struct ComputadorJs {
    id: String,
    nome: String,
    /// The name it gave itself, if the person calls it another one here.
    nome_de_la: Option<String>,
    usuario: String,
    enderecos: Vec<String>,
    porta: u16,
    impressao: String,
    /// Whether it logs in with a password (its sshd takes no key), kept sealed on this device.
    senha: bool,
}

impl From<&Computador> for ComputadorJs {
    fn from(c: &Computador) -> Self {
        ComputadorJs {
            id: c.impressao_digital(),
            nome: c.nome.clone(),
            nome_de_la: c.nome_de_la.clone(),
            usuario: c.usuario.clone(),
            enderecos: c.enderecos.clone(),
            porta: c.porta,
            impressao: c.impressao_digital(),
            senha: c.senha.is_some(),
        }
    }
}

/// A computer as it is kept on the device: what its pairing code said, without the one-use key. Nothing secret in
/// the clear: the device's key is the Keystore's, and a password (a computer whose sshd takes only one) is kept
/// sealed by a key of the Keystore's (`Assinador::sela`).
#[derive(Serialize, Deserialize)]
struct Guardado {
    nome: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    nome_de_la: Option<String>,
    usuario: String,
    porta: u16,
    enderecos: Vec<String>,
    chave_do_host: String,
    keep: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    senha: Option<String>,
}

impl Guardado {
    fn de(c: &Computador) -> Guardado {
        Guardado {
            nome: c.nome.clone(),
            nome_de_la: c.nome_de_la.clone(),
            usuario: c.usuario.clone(),
            porta: c.porta,
            enderecos: c.enderecos.clone(),
            chave_do_host: B64.encode(&c.chave_do_host),
            keep: c.keep.clone(),
            senha: c.senha.as_ref().map(|s| B64.encode(s)),
        }
    }

    fn computador(self) -> Option<Computador> {
        Some(Computador {
            nome: self.nome,
            nome_de_la: self.nome_de_la,
            usuario: self.usuario,
            porta: self.porta,
            enderecos: self.enderecos,
            chave_do_host: B64.decode(self.chave_do_host).ok()?,
            keep: self.keep,
            senha: match self.senha {
                Some(s) => Some(B64.decode(s).ok()?),
                None => None,
            },
        })
    }
}

struct Estado {
    arquivo: PathBuf,
    /// By the fingerprint of the host key: pairing the same computer again replaces it.
    conexoes: Mutex<Vec<Conexao>>,
    abas: Mutex<HashMap<u64, Aba>>,
    proxima: AtomicU64,
    assinador: Arc<dyn Assinador>,
    /// The watching for the notifications, while it runs.
    vigia: tokio::sync::Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
    /// The tab on the screen: the computer, the workspace, the tab.
    vendo: Mutex<Option<(String, String, u32)>>,
    /// The code shown to pair another device, while it is good: what gives it up, and its wait.
    pareando: tokio::sync::Mutex<Option<(tokio::sync::oneshot::Sender<()>, tauri::async_runtime::JoinHandle<()>)>>,
    /// The page's preferences, on the disk as soon as one changes (the nucleo's preferencias.rs).
    preferencias: Preferencias,
}

impl Estado {
    fn conexao(&self, id: &str) -> Result<Conexao, String> {
        let conexoes = self.conexoes.lock().unwrap();
        conexoes
            .iter()
            .find(|c| c.computador().impressao_digital() == id)
            .cloned()
            .ok_or_else(|| "este computador não está mais pareado".to_string())
    }

    /// A computer paired, or paired again: in place of the one with the same host key, and on the disk.
    fn guarda(&self, computador: Computador) -> Result<ComputadorJs, String> {
        let js = ComputadorJs::from(&computador);
        {
            let mut conexoes = self.conexoes.lock().unwrap();
            let nova = Conexao::nova(computador, Arc::clone(&self.assinador));
            match conexoes.iter_mut().find(|c| c.computador().impressao_digital() == js.id) {
                Some(velha) => *velha = nova,
                None => conexoes.push(nova),
            }
        }
        self.grava()?;
        Ok(js)
    }

    fn grava(&self) -> Result<(), String> {
        let guardados: Vec<Guardado> = self.conexoes.lock().unwrap().iter().map(|c| Guardado::de(c.computador())).collect();
        let texto = serde_json::to_vec_pretty(&guardados).map_err(|e| e.to_string())?;
        let novo = self.arquivo.with_extension("novo");
        std::fs::write(&novo, texto).and_then(|_| std::fs::rename(&novo, &self.arquivo)).map_err(|e| e.to_string())
    }
}

fn le_guardados(arquivo: &PathBuf) -> Vec<Computador> {
    let Ok(texto) = std::fs::read(arquivo) else { return Vec::new() };
    let guardados: Vec<Guardado> = serde_json::from_slice(&texto).unwrap_or_default();
    guardados.into_iter().filter_map(Guardado::computador).collect()
}

/// The page's preferences as last changed; none when the file was never written (the page hands its own over).
#[tauri::command]
fn preferencias(estado: State<'_, Estado>) -> Option<std::collections::BTreeMap<String, String>> {
    estado.preferencias.todas()
}

/// Preferences changed on the page (a null value takes one out), written before this answers.
#[tauri::command]
fn prefere(mudancas: Vec<(String, Option<String>)>, estado: State<'_, Estado>) -> Result<(), String> {
    estado.preferencias.muda(mudancas)
}

#[tauri::command]
fn computadores(estado: State<'_, Estado>) -> Vec<ComputadorJs> {
    estado.conexoes.lock().unwrap().iter().map(|c| ComputadorJs::from(c.computador())).collect()
}

/// What a code says, for the person to check before anything is sent: the computer, and its fingerprint.
#[derive(Serialize)]
struct CodigoJs {
    computador: ComputadorJs,
    vence: u64,
}

#[tauri::command]
fn le_codigo(texto: String) -> Result<CodigoJs, String> {
    let codigo = keep_android_nucleo::le_codigo(texto.trim())?;
    if codigo.semente.is_none() {
        return Err("este código não é de pareamento: gere um com keep host parear".into());
    }
    Ok(CodigoJs { computador: ComputadorJs::from(&Computador::de_codigo(&codigo)), vence: codigo.vence })
}

/// Pair by the code; with `senha`, for a computer whose sshd takes only a password (the first try without it says so).
#[tauri::command]
async fn parear(texto: String, senha: Option<String>, app: AppHandle, estado: State<'_, Estado>) -> Result<ComputadorJs, String> {
    let codigo = keep_android_nucleo::le_codigo(texto.trim())?;
    let nome = tauri::async_runtime::spawn_blocking(move || aparelho::nome_do_aparelho(&app)).await.map_err(|e| e.to_string())?;
    let computador = keep_android_nucleo::parear(&codigo, Arc::clone(&estado.assinador), &nome, senha.as_deref())
        .await
        .map_err(|e| e.to_string())?;
    // Paired again: by the name the person gave it here, if any.
    match estado.conexao(&computador.impressao_digital()) {
        Ok(c) if c.computador().nome_de_la.is_some() => estado.guarda(computador.renomeado(&c.computador().nome)),
        _ => estado.guarda(computador),
    }
}

/// The name this device shows a computer by; empty, the one it gave itself again. Nothing of it changes there.
#[tauri::command]
fn renomeia(id: String, nome: String, estado: State<'_, Estado>) -> Result<ComputadorJs, String> {
    let computador = estado.conexao(&id)?.computador().renomeado(&nome);
    estado.guarda(computador)
}

/// Another password for a computer paired by its password, once the one kept no longer logs in: kept only after it
/// does.
#[tauri::command]
async fn nova_senha(id: String, senha: String, estado: State<'_, Estado>) -> Result<ComputadorJs, String> {
    let computador = estado.conexao(&id)?.computador().clone();
    let computador =
        keep_android_nucleo::nova_senha(&computador, Arc::clone(&estado.assinador), &senha).await.map_err(|e| e.to_string())?;
    estado.guarda(computador)
}

#[tauri::command]
fn esquecer(id: String, estado: State<'_, Estado>) -> Result<(), String> {
    estado.conexoes.lock().unwrap().retain(|c| c.computador().impressao_digital() != id);
    estado.grava()
}

/// A tab as the list shows it.
#[derive(Serialize)]
struct AbaJs {
    id: u32,
    /// What the app there calls it: the name given to it, else its title, else what runs in it.
    titulo: String,
    comando: String,
    pasta: String,
    ocupada: bool,
    acabou: bool,
    /// The tab this one is a pane of, or none.
    painel_de: Option<u32>,
    /// Which side of it: `direita` or `abaixo`; none from an older `keep` (drawn to the right).
    direcao: Option<String>,
    /// What it said about itself (`keep estado`): `parado`, `trabalhando`, `bloqueado` or `concluido`; empty when
    /// it said nothing.
    nivel: String,
    estado_texto: String,
    /// Where the turn of the Claude or Codex in it stands: `trabalhando`, `esperando`, `parado` or `desconhecido`.
    ia: Option<String>,
    /// Which AI the core found in it (`claude` or `codex`): the program, as the Mac names it, where the process is
    /// called after its version (`2.1.345`).
    programa: Option<String>,
    /// The work its turn left running (`1 shell`): at work, but not its turn.
    segundo_plano: Vec<String>,
    /// The Claude's permission mode while its turn runs (`plan`, `acceptEdits`, `bypass`, `auto`): its colour.
    modo: Option<String>,
    clientes: u32,
    /// A pane over its tab, or put away as a capsule; none in the split.
    flutua: Option<FlutuaJs>,
    /// The person paused it (`keep pausar`): nothing runs in it until resumed.
    pausada: bool,
}

#[derive(Serialize)]
struct FlutuaJs {
    /// `mostrado` or `guardado`.
    modo: String,
    /// Left, top, width and height, in ten-thousandths of the tab.
    quadro: [u16; 4],
}

impl From<&Flutua> for FlutuaJs {
    fn from(f: &Flutua) -> Self {
        FlutuaJs { modo: f.modo.clone(), quadro: [f.x, f.y, f.largura, f.altura] }
    }
}

/// A computer's list: its workspaces, in the order of the app's sidebar there, and when its daemon started (the tab
/// numbers are that daemon's).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ListaJs {
    workspaces: Vec<WorkspaceJs>,
    inicio: u64,
    /// Whether that order is the Mac app's, which `workspace.mover` changes.
    ordem_do_app: bool,
    /// The uses of a kept password waiting on the person there, oldest first: the page asks them (folhaDaSenha.tsx).
    senhas: Vec<PedidoDeSenha>,
}

#[derive(Serialize)]
struct WorkspaceJs {
    nome: String,
    /// The name the app there shows for it, when one was given.
    dado: Option<String>,
    geral: Option<u32>,
    abas: Vec<AbaJs>,
}

/// The tabs, in the daemon's order, under their workspaces, in `ordem` (those it does not name after, in the daemon's).
fn workspaces_js(
    abas: Vec<AbaVista>,
    gerais: &HashMap<String, u32>,
    dados: &HashMap<String, String>,
    ordem: &[String],
) -> Vec<WorkspaceJs> {
    let mut workspaces: Vec<WorkspaceJs> = Vec::new();
    for a in abas {
        let dito = a.estado_da_aba.as_ref();
        let js = AbaJs {
            id: a.aba,
            titulo: a.rotulo(),
            ocupada: a.ocupada(),
            acabou: a.acabou(),
            painel_de: a.painel_de,
            direcao: a.direcao.clone(),
            nivel: dito.map(|d| d.nivel.clone()).unwrap_or_default(),
            estado_texto: dito.map(|d| d.texto.clone()).unwrap_or_default(),
            ia: a.ia.as_ref().map(|ia| ia.estado.clone()),
            programa: a.ia.as_ref().map(|ia| ia.programa.clone()),
            segundo_plano: a.ia.as_ref().map(|ia| ia.segundo_plano.clone()).unwrap_or_default(),
            modo: a.ia.as_ref().and_then(|ia| ia.modo.clone()),
            clientes: a.clientes,
            flutua: a.flutua.as_ref().map(FlutuaJs::from),
            pausada: a.pausada.is_some(),
            comando: a.comando,
            pasta: a.pasta,
        };
        match workspaces.iter_mut().find(|w| w.nome == a.workspace) {
            Some(w) => w.abas.push(js),
            None => workspaces.push(WorkspaceJs {
                geral: gerais.get(&a.workspace).copied(),
                dado: dados.get(&a.workspace).cloned(),
                nome: a.workspace,
                abas: vec![js],
            }),
        }
    }
    workspaces.sort_by_key(|w| ordem.iter().position(|o| *o == w.nome).unwrap_or(usize::MAX));
    workspaces
}

#[tauri::command]
async fn abas(id: String, estado: State<'_, Estado>) -> Result<ListaJs, String> {
    let conexao = estado.conexao(&id)?;
    let (lida, gerais) = tokio::join!(conexao.lista_viva(), conexao.gerais());
    let lida = lida.map_err(|e| e.to_string())?;
    Ok(ListaJs {
        workspaces: workspaces_js(lida.abas, &gerais, &lida.nomes, &lida.ordem),
        inicio: lida.inicio_ms,
        ordem_do_app: lida.ordem_do_app,
        senhas: lida.senhas,
    })
}

/// The person's answer on this phone to a use of a kept password asked there (`uma`, `15min` or `negar`), signed with
/// this device's key over the request as the computer lists it now: what is answered is what waits there, and an
/// answer to one already answered or out of time is refused there too. A yes takes the person's fingerprint or PIN, for
/// that computer may touch this phone's screen (ControleServico.kt); a no takes nothing.
#[tauri::command]
async fn decide_senha(id: String, pedido: String, decisao: String, app: AppHandle, estado: State<'_, Estado>) -> Result<(), String> {
    let conexao = estado.conexao(&id)?;
    let lida = conexao.lista_viva().await.map_err(|e| e.to_string())?;
    let Some(p) = lida.senhas.iter().find(|p| p.id == pedido) else {
        return Err("este pedido já foi respondido ou venceu".into());
    };
    if decisao != "negar" {
        let titulo = format!("Permitir o uso da senha “{}”?", p.senha);
        let comando = p.comando.clone();
        let sim = tauri::async_runtime::spawn_blocking(move || aparelho::confirma(&app, titulo, comando)).await.map_err(|e| e.to_string())??;
        if !sim {
            return Err("sem a sua digital ou o PIN, o uso não é permitido".into());
        }
    }
    conexao.decide_senha(p, &decisao).await.map_err(|e| e.to_string())
}

/// A method of the API there (one of the core's `METODOS`: make, name, move, split and close tabs, name
/// workspaces), with the input the page made for it: its answer (docs/android.md, "Trabalho nas abas").
#[tauri::command]
async fn chama(id: String, metodo: String, entrada: serde_json::Value, estado: State<'_, Estado>) -> Result<serde_json::Value, String> {
    let conexao = estado.conexao(&id)?;
    conexao.chama(&metodo, &entrada).await.map_err(|e| e.to_string())
}

/// A question to the core there about the AI (`keep ia senha|email …`, one of the nucleo's `ia::prazo`), `entrada`
/// on its standard input (a password, only when keeping one): its JSON answer, with `_saida`.
#[tauri::command]
async fn ia(id: String, args: Vec<String>, entrada: Option<String>, estado: State<'_, Estado>) -> Result<serde_json::Value, String> {
    let conexao = estado.conexao(&id)?;
    conexao.pergunta(&args, entrada.map(String::into_bytes)).await.map_err(|e| e.to_string())
}

/// This device's key's fingerprint: the sheet of a computer's devices marks this one by it.
#[tauri::command]
async fn impressao_do_aparelho(estado: State<'_, Estado>) -> Result<String, String> {
    keep_android_nucleo::impressao_do_aparelho(&estado.assinador).await.map_err(|e| e.to_string())
}

/// A code to pair another device with a computer, as the page draws it: the QR's modules as a string of `1` (dark)
/// and `0`, row by row.
#[derive(Serialize)]
struct CodigoNovoJs {
    codigo: String,
    impressao: String,
    vence: u64,
    lado: usize,
    modulos: String,
}

/// How the wait for another device ended: taken (`aceito`), or the code no longer good (`erro`). Given up here, no word.
#[derive(Serialize)]
struct FimJs {
    aceito: bool,
    erro: Option<String>,
}

/// A code to pair another device with the computer `id` (`keep host parear --pela-janela` there), with its QR; the
/// one shown before, on any computer, given up first and gone there before this one is asked for, as the Mac's sheet
/// does. `fim` hears once how the wait ended, unless it is given up here.
#[tauri::command]
async fn parear_outro(id: String, fim: Channel<FimJs>, estado: State<'_, Estado>) -> Result<CodigoNovoJs, String> {
    let conexao = estado.conexao(&id)?;
    let mut atual = estado.pareando.lock().await;
    para_o_pareamento(&mut atual).await;
    let (novo, pareando) = conexao.parear_outro().await.map_err(|e| e.to_string())?;
    let (parar, parado) = tokio::sync::oneshot::channel::<()>();
    let espera = tauri::async_runtime::spawn(async move {
        let fimado = match pareando.espera(async move {
            let _ = parado.await;
        })
        .await
        {
            Ok(keep_android_nucleo::Fim::Parado) => return,
            Ok(keep_android_nucleo::Fim::Aceito) => FimJs { aceito: true, erro: None },
            Err(e) => FimJs { aceito: false, erro: Some(e.to_string()) },
        };
        let _ = fim.send(fimado);
    });
    *atual = Some((parar, espera));
    Ok(CodigoNovoJs {
        codigo: novo.codigo,
        impressao: novo.impressao,
        vence: novo.vence,
        lado: novo.lado,
        modulos: novo.modulos.iter().map(|m| if *m { '1' } else { '0' }).collect(),
    })
}

/// The code shown given up (the sheet closed): gone there once this returns, or once the computer stops answering.
#[tauri::command]
async fn parear_outro_para(estado: State<'_, Estado>) -> Result<(), String> {
    para_o_pareamento(&mut *estado.pareando.lock().await).await;
    Ok(())
}

async fn para_o_pareamento(atual: &mut Option<(tokio::sync::oneshot::Sender<()>, tauri::async_runtime::JoinHandle<()>)>) {
    if let Some((parar, espera)) = atual.take() {
        let _ = parar.send(());
        let _ = espera.await;
    }
}

/// A line of a tab there with what was searched in it.
#[derive(Serialize)]
struct AchadoJs {
    workspace: String,
    aba: u32,
    /// The line, counted from the oldest of that tab's history, and how many lines the history holds: the distance from
    /// the newest is what two terminals agree on.
    linha: u32,
    total: u32,
    texto: String,
    /// Where the match sits in `texto`, in UTF-16 units, as a page's strings count (the daemon says bytes).
    inicio: u32,
    tamanho: u32,
}

/// `texto` in every tab there (its screen and history), up to `limite` lines.
#[tauri::command]
async fn busca(id: String, texto: String, limite: u32, estado: State<'_, Estado>) -> Result<Vec<AchadoJs>, String> {
    let conexao = estado.conexao(&id)?;
    let achados = conexao.busca(&texto, limite.min(500)).await.map_err(|e| e.to_string())?;
    Ok(achados
        .into_iter()
        .map(|h| {
            let (inicio, tamanho) = keep_android_nucleo::trecho_utf16(&h.text, h.match_start, h.match_len);
            AchadoJs { workspace: h.workspace, aba: h.tab, linha: h.line, total: h.total, texto: h.text, inicio, tamanho }
        })
        .collect())
}

/// A tab's screen there with its colours, and the grid it is held on: the palette's picture of it.
#[tauri::command]
async fn previa(id: String, workspace: String, aba: u32, estado: State<'_, Estado>) -> Result<keep_android_nucleo::Previa, String> {
    let conexao = estado.conexao(&id)?;
    conexao.previa(&workspace, aba).await.map_err(|e| e.to_string())
}

/// What came back of the tabs closed last there.
#[derive(Serialize)]
struct ReabertaJs {
    workspace: String,
    abas: Vec<u32>,
}

/// The tabs closed last there that its daemon still holds (a minute), back where they were; none when there are none.
#[tauri::command]
async fn reabre(id: String, estado: State<'_, Estado>) -> Result<Option<ReabertaJs>, String> {
    let conexao = estado.conexao(&id)?;
    let volta = conexao.reabre().await.map_err(|e| e.to_string())?;
    Ok(volta.map(|(workspace, abas)| ReabertaJs { workspace, abas }))
}

/// A workspace closed there as the apps close a tab: its tabs held a minute, in which `reabre` brings them back.
#[tauri::command]
async fn fecha_workspace(id: String, workspace: String, estado: State<'_, Estado>) -> Result<(), String> {
    let conexao = estado.conexao(&id)?;
    conexao.fecha_workspace(&workspace).await.map_err(|e| e.to_string())
}

/// A pane over its tab (`mostrado`), put away as a capsule (`guardado`) or back in the split (`nao`), in the frame
/// it had (`quadro`, ten-thousandths of the tab) or, the first time, where panes first float.
#[tauri::command]
async fn flutua(
    id: String,
    workspace: String,
    aba: u32,
    modo: String,
    quadro: Option<[u16; 4]>,
    estado: State<'_, Estado>,
) -> Result<(), String> {
    let modo = match modo.as_str() {
        "mostrado" => keep_android_nucleo::FLOAT_SHOWN,
        "guardado" => keep_android_nucleo::FLOAT_MINIMIZED,
        "nao" => keep_android_nucleo::FLOAT_NONE,
        _ => return Err(format!("modo de painel desconhecido: {modo}")),
    };
    let conexao = estado.conexao(&id)?;
    conexao.flutua(&workspace, aba, modo, quadro.map(|[x, y, w, h]| (x, y, w, h))).await.map_err(|e| e.to_string())
}

/// How often a computer whose `keep` does not tell by itself (before 0.3.244) is asked what its tabs are doing, while
/// the notifications are on.
const PASSO: Duration = Duration::from_secs(15);
/// After this many looks at such a computer, `keep ls --seguir` is tried there again: its `keep` may have been
/// updated.
const OLHADAS: u32 = 40;
/// The CPU kept awake for a line from a computer: read, and its news posted.
const ACORDADO_POR_LINHA: Duration = Duration::from_secs(5);
/// A computer that said nothing for this long, by the wall clock (the phone may have slept through it), is followed
/// again from the start: its `keep ls --seguir` says the same again every 4 min.
const CALADO: Duration = Duration::from_secs(10 * 60);
/// How often, while awake, the watching looks over the computers it follows: paired since, forgotten, gone quiet.
const RONDA: Duration = Duration::from_secs(20);
/// The longest wait before following a computer again after its connection went (from 2 s, doubling): short enough
/// for one of the phone's rounds (30 s awake, VigiaServico.kt) to try it.
const RETOMA_MAX: Duration = Duration::from_secs(16);

/// The notifications on or off. On, a foreground service keeps the app and its connections alive out of sight
/// (VigiaServico.kt), and each paired computer is followed: its `keep ls --json --seguir` says what its tabs are doing
/// as it changes, and the phone sleeps in between; one whose `keep` does not know it is asked every `PASSO`, with the
/// CPU kept awake for it. The Android policy lives in nucleo/src/vigia.rs. Turned on again, the watching starts over:
/// what is so by then is no news.
#[tauri::command]
async fn vigia(liga: bool, app: AppHandle, estado: State<'_, Estado>) -> Result<(), String> {
    // One call at a time, the service and the watching together: one turning them on and one turning them off,
    // interleaved, would leave the service on and nothing watching.
    let mut vigia = estado.vigia.lock().await;
    let a = app.clone();
    tauri::async_runtime::spawn_blocking(move || aparelho::servico(&a, liga)).await.map_err(|e| e.to_string())??;
    if let Some(velha) = vigia.take() {
        velha.abort();
    }
    if liga {
        *vigia = Some(tauri::async_runtime::spawn(vigia_roda(app)));
    }
    Ok(())
}

async fn vigia_roda(app: AppHandle) {
    // What each computer's tabs were, kept while it is followed again after a drop: what changed meanwhile is news.
    let mut vigias: HashMap<String, Arc<Mutex<Vigia>>> = HashMap::new();
    let mut seguidos: HashMap<String, Seguido> = HashMap::new();
    let mut sem_resposta = 0;
    loop {
        // Android not reached (a call to the plugin that failed): asked again at the next round. Four in a row, the
        // watching ends; the activity that ends takes the process with it (MainActivity.onDestroy).
        let Some(situacao) = vigiando(&app).await else {
            sem_resposta += 1;
            if sem_resposta >= 4 {
                return;
            }
            tokio::time::sleep(RONDA).await;
            continue;
        };
        sem_resposta = 0;
        if !situacao.ligado {
            return;
        }
        let conexoes: Vec<Conexao> = app.state::<Estado>().conexoes.lock().unwrap().clone();
        let pareados: HashSet<String> = conexoes.iter().map(|c| c.computador().impressao_digital()).collect();
        vigias.retain(|id, _| pareados.contains(id));
        let agora = SystemTime::now();
        seguidos.retain(|id, s| pareados.contains(id) && !s.calado(agora));
        for c in conexoes {
            let id = c.computador().impressao_digital();
            if !seguidos.contains_key(&id) {
                let vigia = Arc::clone(vigias.entry(id.clone()).or_default());
                seguidos.insert(id, Seguido::novo(app.clone(), c, vigia));
            }
        }
        tokio::time::sleep(RONDA).await;
    }
}

/// A computer the watching follows: its task, and when it last said something, by the wall clock. Dropped, the task
/// ends.
struct Seguido {
    tarefa: tauri::async_runtime::JoinHandle<()>,
    ouvido: Arc<Mutex<SystemTime>>,
}

impl Seguido {
    fn novo(app: AppHandle, c: Conexao, vigia: Arc<Mutex<Vigia>>) -> Seguido {
        let ouvido = Arc::new(Mutex::new(SystemTime::now()));
        let tarefa = tauri::async_runtime::spawn(segue(app, c, vigia, Arc::clone(&ouvido)));
        Seguido { tarefa, ouvido }
    }

    /// Nothing from it for `CALADO`, or a clock put back since.
    fn calado(&self, agora: SystemTime) -> bool {
        !agora.duration_since(*self.ouvido.lock().unwrap()).is_ok_and(|d| d < CALADO)
    }
}

impl Drop for Seguido {
    fn drop(&mut self) {
        self.tarefa.abort();
    }
}

/// Follows one computer: its `keep ls --json --seguir`, each line read with the CPU awake for it, and followed again
/// when the connection goes; asked every `PASSO` instead while its `keep` does not know it.
async fn segue(app: AppHandle, c: Conexao, vigia: Arc<Mutex<Vigia>>, ouvido: Arc<Mutex<SystemTime>>) {
    let id = c.computador().impressao_digital();
    let mut retoma = Duration::from_secs(2);
    loop {
        if let Ok(mut seguindo) = c.segue().await {
            let mut disse = false;
            let mut olhada = None;
            loop {
                // A wait not told yet is looked at again once it has stood long enough, with the CPU awake until then:
                // nothing changing there, the next line would come only after minutes.
                let falta = olhada.as_ref().and_then(|_| vigia.lock().unwrap().falta(Instant::now()));
                let linha = if let Some(falta) = falta {
                    // A second at least: Android not reached, the wait stays untold, and is not asked again at once.
                    let falta = falta.max(Duration::from_secs(1));
                    acorda(&app, falta + ACORDADO_POR_LINHA).await;
                    tokio::time::timeout(falta, seguindo.proxima()).await
                } else {
                    Ok(seguindo.proxima().await)
                };
                if let Ok(linha) = linha {
                    let Some(linha) = linha else { break };
                    disse = true;
                    acorda(&app, ACORDADO_POR_LINHA).await;
                    *ouvido.lock().unwrap() = SystemTime::now();
                    retoma = Duration::from_secs(2);
                    // A daemon not running there, or a line this app does not read: no news, and the stream goes on.
                    olhada = keep_android_nucleo::le_seguida(&c.computador().nome, &linha).ok();
                }
                if let Some((lista, gerais)) = &olhada {
                    avisa_novidades(&app, &c, &id, &vigia, &lista.abas, gerais, &lista.senhas).await;
                }
            }
            if seguindo.codigo.is_some() && !disse {
                // The command there ended saying nothing: a `keep` that does not follow, which refuses `--seguir` at
                // once. One that followed and then ended (an error there) is followed again, as after a drop.
                pergunta(&app, &c, &id, &vigia, &ouvido).await;
                continue;
            }
        }
        // Away, asleep, or the connection went: again in a while.
        tokio::time::sleep(retoma).await;
        retoma = (retoma * 2).min(RETOMA_MAX);
    }
}

/// A computer whose `keep` does not follow (before 0.3.244), asked every `PASSO` as before, with the CPU kept awake
/// until the next look while it answers; after `OLHADAS` looks, following is tried again.
async fn pergunta(app: &AppHandle, c: &Conexao, id: &str, vigia: &Mutex<Vigia>, ouvido: &Mutex<SystemTime>) {
    for _ in 0..OLHADAS {
        let (abas, gerais) = tokio::join!(c.abas(), c.gerais());
        if let Ok(abas) = abas {
            acorda(app, PASSO + ACORDADO_POR_LINHA).await;
            *ouvido.lock().unwrap() = SystemTime::now();
            avisa_novidades(app, c, id, vigia, &abas, &gerais, &[]).await;
        }
        tokio::time::sleep(PASSO).await;
    }
}

/// The news in what a computer said of its tabs, posted. Asked again first: turned off, or the app in front on that
/// tab (news of it is no news). Android not reached: nothing posted, and the news stays news for the next look. A
/// computer forgotten meanwhile: none.
async fn avisa_novidades(
    app: &AppHandle,
    c: &Conexao,
    id: &str,
    vigia: &Mutex<Vigia>,
    abas: &[AbaVista],
    gerais: &HashMap<String, u32>,
    senhas: &[PedidoDeSenha],
) {
    let estado = app.state::<Estado>();
    // By the name it has now: the person may have given it another since the watching began.
    let Ok(nome) = estado.conexao(id).map(|c| c.computador().nome.clone()) else { return };
    let Some(agora) = vigiando(app).await else { return };
    if !agora.ligado {
        return;
    }
    let vendo = if agora.frente { estado.vendo.lock().unwrap().clone() } else { None };
    let aqui = vendo.as_ref().filter(|(v, _, _)| v.as_str() == id).map(|(_, w, aba)| (w.as_str(), *aba));
    let (avisos, respondidas) = {
        let mut v = vigia.lock().unwrap();
        (v.olha(abas, gerais, Instant::now(), aqui), v.respondidas())
    };
    for aviso in avisos {
        let (a, id, nome) = (app.clone(), id.to_string(), nome.clone());
        let _ = tauri::async_runtime::spawn_blocking(move || aparelho::avisa(&a, &id, &nome, &aviso)).await;
    }
    for (workspace, aba) in respondidas {
        let (a, id) = (app.clone(), id.to_string());
        let _ = tauri::async_runtime::spawn_blocking(move || aparelho::cancela_aviso(&a, &id, &workspace, aba)).await;
    }
    // A use of a password asked there: a notification with the three answers, even with the app in front; one
    // answered (here or there) or out of time takes its notification away.
    let (novos, idos) = vigia.lock().unwrap().senhas(senhas);
    for p in novos {
        let aba = p.aba.map(|n| {
            let ws = p.workspace.clone().unwrap_or_default();
            abas.iter().find(|a| a.workspace == ws && a.aba == n).map(AbaVista::rotulo).unwrap_or_else(|| format!("{ws} {n}"))
        });
        let (a, id, nome) = (app.clone(), id.to_string(), nome.clone());
        let _ = tauri::async_runtime::spawn_blocking(move || aparelho::avisa_senha(&a, &id, &nome, &p, aba)).await;
    }
    for pedido in idos {
        let (a, id) = (app.clone(), id.to_string());
        let _ = tauri::async_runtime::spawn_blocking(move || aparelho::cancela_senha(&a, &id, &pedido)).await;
    }
}

/// The CPU awake for `por`, through the plugin (a call to Android blocks, on a thread of its own).
async fn acorda(app: &AppHandle, por: Duration) {
    let a = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || aparelho::acorda(&a, por)).await;
}

/// The person's word, as the page last gave it, until the app's task goes (VigiaServico.ligado), and whether the app
/// is in front; none when Android could not be asked.
async fn vigiando(app: &AppHandle) -> Option<aparelho::Vigiando> {
    let a = app.clone();
    tauri::async_runtime::spawn_blocking(move || aparelho::vigiando(&a)).await.ok()?.ok()
}

/// Android's permission to notify, asked of the person where Android asks it: whether it is given.
#[tauri::command]
async fn pede_avisos(app: AppHandle) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || aparelho::pede_avisos(&app)).await.map_err(|e| e.to_string())?
}

/// Whether the fixed notification of the notices shows: Android may raise its channel, born off.
#[tauri::command]
async fn aviso_fixo(app: AppHandle) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || aparelho::aviso_fixo(&app)).await.map_err(|e| e.to_string())?
}

/// The control of this phone by a paired computer (docs/android.md, "Controle pelo computador"), as Android has it
/// now (ControleServico.kt): passed to the page as the plugin says it.
#[tauri::command]
async fn controle(app: AppHandle) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || aparelho::controle(&app)).await.map_err(|e| e.to_string())?
}

/// Android's permission to the precise location, for the Wi-Fi's name: whether it is given.
#[tauri::command]
async fn pede_localizacao(app: AppHandle) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || aparelho::pede_localizacao(&app)).await.map_err(|e| e.to_string())?
}

/// A page of Android's settings the control needs: `acessibilidade`, `localizacao` or `app`.
#[tauri::command]
async fn abre_ajustes(qual: String, app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || aparelho::abre_ajustes(&app, &qual)).await.map_err(|e| e.to_string())?
}

/// The control off, as its notification's "Desligar" does: whether it was on.
#[tauri::command]
async fn desliga_controle(app: AppHandle) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || aparelho::desliga_controle(&app)).await.map_err(|e| e.to_string())?
}

/// The person's private Wi-Fi networks, where the control may open, in the place of the ones before.
#[tauri::command]
async fn privados_do_controle(privados: Vec<String>, app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || aparelho::privados_do_controle(&app, &privados)).await.map_err(|e| e.to_string())?
}

/// The control given to the computer `id`: a new key made on this phone, kept there first (`keep celular guardar`,
/// over the paired SSH), and only then here, in the place of the last: the computer that had it loses the control.
#[tauri::command]
async fn liga_controle(id: String, app: AppHandle, estado: State<'_, Estado>) -> Result<(), String> {
    let conexao = estado.conexao(&id)?;
    let a = app.clone();
    let nova = tauri::async_runtime::spawn_blocking(move || aparelho::nova_chave_do_controle(&a)).await.map_err(|e| e.to_string())??;
    conexao.guarda_controle(&nova.nome, &nova.endereco, nova.porta, &nova.chave).await.map_err(|e| e.to_string())?;
    let nome = conexao.computador().nome.clone();
    tauri::async_runtime::spawn_blocking(move || aparelho::guarda_chave_do_controle(&app, &nova.chave, &id, &nome))
        .await
        .map_err(|e| e.to_string())?
}

/// The tab on the screen, or none: while the app is in front, news of it is no news.
#[tauri::command]
fn vendo(id: Option<String>, workspace: Option<String>, aba: Option<u32>, estado: State<'_, Estado>) {
    *estado.vendo.lock().unwrap() = match (id, workspace, aba) {
        (Some(id), Some(workspace), Some(aba)) => Some((id, workspace, aba)),
        _ => None,
    };
}

/// The tab a tapped notification opens, once: the one that started the app, or one tapped since.
#[tauri::command]
async fn abertura(app: AppHandle) -> Result<Option<aparelho::Abertura>, String> {
    tauri::async_runtime::spawn_blocking(move || aparelho::abertura(&app)).await.map_err(|e| e.to_string())?
}

/// The kinds of what a tab sends the page: one byte, then the rest (a tab number, bytes of the screen, a reason).
mod tipo {
    pub const ANEXADA: u8 = 1;
    pub const TELA: u8 = 2;
    pub const SAIDA: u8 = 3;
    pub const CAIU: u8 = 4;
    pub const ACABOU: u8 = 5;
    pub const ERRO: u8 = 6;
    pub const GRADE: u8 = 7;
}

fn quadro(tipo: u8, corpo: &[u8]) -> InvokeResponseBody {
    let mut q = Vec::with_capacity(1 + corpo.len());
    q.push(tipo);
    q.extend_from_slice(corpo);
    InvokeResponseBody::Raw(q)
}

/// Async, as the core's tab is a task of the tokio runtime: a command without `async` runs on the app's main
/// thread, where there is none.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn anexa(
    id: String,
    workspace: String,
    aba: u32,
    cols: u16,
    rows: u16,
    eventos: Channel<InvokeResponseBody>,
    estado: State<'_, Estado>,
) -> Result<u64, String> {
    let conexao = estado.conexao(&id)?;
    let aberta = conexao.anexa(&workspace, aba, cols, rows, move |e| {
        let _ = eventos.send(match e {
            Evento::Anexada(tab) => quadro(tipo::ANEXADA, &tab.to_be_bytes()),
            Evento::Grade(cols, rows) => quadro(tipo::GRADE, &[cols.to_be_bytes(), rows.to_be_bytes()].concat()),
            Evento::Tela(b) => quadro(tipo::TELA, &b),
            Evento::Saida(b) => quadro(tipo::SAIDA, &b),
            Evento::Caiu(motivo) => quadro(tipo::CAIU, motivo.as_bytes()),
            Evento::Acabou => quadro(tipo::ACABOU, &[]),
            Evento::Erro(e) => quadro(tipo::ERRO, e.to_string().as_bytes()),
        });
    });
    let n = estado.proxima.fetch_add(1, Ordering::Relaxed);
    estado.abas.lock().unwrap().insert(n, aberta);
    Ok(n)
}

#[tauri::command]
fn escreve(aba: u64, dados: Vec<u8>, estado: State<'_, Estado>) {
    if let Some(a) = estado.abas.lock().unwrap().get(&aba) {
        a.escreve(dados);
    }
}

#[tauri::command]
fn tamanho(aba: u64, cols: u16, rows: u16, estado: State<'_, Estado>) {
    if let Some(a) = estado.abas.lock().unwrap().get(&aba) {
        a.tamanho(cols, rows);
    }
}

#[tauri::command]
fn fecha(aba: u64, estado: State<'_, Estado>) {
    if let Some(a) = estado.abas.lock().unwrap().remove(&aba) {
        a.fecha();
    }
}

/// The phone's network changed: every computer's connection is made again on the one there is now.
#[tauri::command]
fn rede_mudou(estado: State<'_, Estado>) {
    for c in estado.conexoes.lock().unwrap().iter() {
        c.rede_mudou();
    }
}

#[tauri::command]
async fn escaneia(app: AppHandle) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || aparelho::escaneia(&app)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn protege(sim: bool, app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || aparelho::protege(&app, sim)).await.map_err(|e| e.to_string())?
}

/// The launcher's shortcuts to the tabs opened last.
#[tauri::command]
async fn atalhos_do_icone(abas: Vec<aparelho::AbaDoAtalho>, app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || aparelho::atalhos(&app, &abas)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn copia(texto: String, app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || aparelho::copia(&app, texto)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cola(app: AppHandle) -> Result<aparelho::Colado, String> {
    tauri::async_runtime::spawn_blocking(move || aparelho::cola(&app)).await.map_err(|e| e.to_string())?
}

/// Files chosen with Android's picker, copied into the app's cache; an error when the person went back.
#[tauri::command]
async fn escolhe_arquivos(app: AppHandle) -> Result<Vec<aparelho::Escolhido>, String> {
    tauri::async_runtime::spawn_blocking(move || aparelho::escolhe_arquivos(&app)).await.map_err(|e| e.to_string())?
}

/// A photo taken now with the phone's camera, in the app's cache; an error when the person went back.
#[tauri::command]
async fn tira_foto(app: AppHandle) -> Result<aparelho::Escolhido, String> {
    tauri::async_runtime::spawn_blocking(move || aparelho::tira_foto(&app)).await.map_err(|e| e.to_string())?
}

/// What other apps shared with this one, copied into the app's cache, since the page last asked.
#[tauri::command]
async fn compartilhados(app: AppHandle) -> Result<aparelho::Compartilhados, String> {
    tauri::async_runtime::spawn_blocking(move || aparelho::compartilhados(&app)).await.map_err(|e| e.to_string())?
}

/// The file at `caminho` on the computer `id` (one of a conversation's, docs/android.md "Arquivos da conversa")
/// brought into the app's cache as `nome`, to be opened or shared on the phone: its path here.
#[tauri::command]
async fn baixa_arquivo(id: String, caminho: String, nome: String, app: AppHandle, estado: State<'_, Estado>) -> Result<String, String> {
    let pasta = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("baixados");
    std::fs::create_dir_all(&pasta).map_err(|e| e.to_string())?;
    let destino = pasta.join(keep_android_nucleo::nome_limpo(&nome));
    let conexao = estado.conexao(&id)?;
    conexao.baixa_arquivo(&caminho, &destino).await.map_err(|e| e.to_string())?;
    Ok(destino.to_string_lossy().into_owned())
}

/// A picture of the computer `id` (one of a conversation's) brought into the app's cache as `baixa_arquivo` brings a
/// file, its bytes handed to the page, which shows it in the sheet of the conversation's files.
#[tauri::command]
async fn traz_imagem(
    id: String,
    caminho: String,
    nome: String,
    app: AppHandle,
    estado: State<'_, Estado>,
) -> Result<tauri::ipc::Response, String> {
    let aqui = baixa_arquivo(id, caminho, nome, app, estado).await?;
    std::fs::read(aqui).map(tauri::ipc::Response::new).map_err(|e| e.to_string())
}

/// A file brought from a computer, opened by the app the person picks (`ver`) or shared with one.
#[tauri::command]
async fn entrega_arquivo(caminho: String, ver: bool, app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || aparelho::entrega(&app, &caminho, ver)).await.map_err(|e| e.to_string())?
}

/// A link the terminal shows, tapped: opened in the phone's browser, never in the app's page.
#[tauri::command]
async fn abre_link(url: String, app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || aparelho::abre_link(&app, &url)).await.map_err(|e| e.to_string())?
}

/// The app's own update, from the project's Releases (docs/android.md, "Compilar e instalar").
#[tauri::command]
async fn atualiza(baixa: bool, app: AppHandle) -> Result<aparelho::Versoes, String> {
    tauri::async_runtime::spawn_blocking(move || aparelho::atualiza(&app, baixa)).await.map_err(|e| e.to_string())?
}

/// The file the picker copied to `caminho` sent to the computer `id` as `nome` (docs/android.md, "Caixa de
/// composição"): its path there. The copy goes either way.
#[tauri::command]
async fn envia_arquivo(
    id: String,
    caminho: String,
    nome: String,
    app: AppHandle,
    estado: State<'_, Estado>,
) -> Result<String, String> {
    let arquivo = PathBuf::from(caminho);
    // Only a copy the picker made: the page names a file, and none other of the app's is ever sent or deleted.
    let pasta = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("anexos");
    let do_seletor = arquivo.parent().and_then(|p| p.canonicalize().ok()).is_some_and(|p| Some(p) == pasta.canonicalize().ok());
    if !do_seletor {
        return Err("esse arquivo não veio do seletor".into());
    }
    let enviado = match estado.conexao(&id) {
        Ok(conexao) => conexao.envia_arquivo(&nome, &arquivo).await.map_err(|e| e.to_string()),
        Err(e) => Err(e),
    };
    let _ = std::fs::remove_file(&arquivo);
    enviado
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(aparelho::plugin())
        .setup(|app| {
            let pasta = app.path().app_data_dir()?;
            std::fs::create_dir_all(&pasta)?;
            let arquivo = pasta.join("computadores.json");
            let assinador = aparelho::assinador(app.handle());
            let conexoes = le_guardados(&arquivo).into_iter().map(|c| Conexao::nova(c, Arc::clone(&assinador))).collect();
            let preferencias = Preferencias::abre(pasta.join("preferencias.json"));
            app.manage(Estado {
                arquivo,
                conexoes: Mutex::new(conexoes),
                abas: Mutex::default(),
                proxima: AtomicU64::new(1),
                assinador,
                vigia: tokio::sync::Mutex::default(),
                vendo: Mutex::default(),
                pareando: tokio::sync::Mutex::default(),
                preferencias,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            preferencias,
            prefere,
            previa,
            computadores,
            le_codigo,
            parear,
            nova_senha,
            renomeia,
            esquecer,
            abas,
            decide_senha,
            anexa,
            escreve,
            tamanho,
            fecha,
            rede_mudou,
            escaneia,
            protege,
            ia,
            impressao_do_aparelho,
            copia,
            cola,
            escolhe_arquivos,
            tira_foto,
            compartilhados,
            baixa_arquivo,
            traz_imagem,
            entrega_arquivo,
            abre_link,
            atualiza,
            envia_arquivo,
            pede_avisos,
            aviso_fixo,
            controle,
            pede_localizacao,
            abre_ajustes,
            desliga_controle,
            privados_do_controle,
            liga_controle,
            vigia,
            vendo,
            abertura,
            chama,
            reabre,
            fecha_workspace,
            flutua,
            busca,
            parear_outro,
            parear_outro_para,
            atalhos_do_icone
        ])
        .run(tauri::generate_context!())
        .expect("o app não abriu");
}
