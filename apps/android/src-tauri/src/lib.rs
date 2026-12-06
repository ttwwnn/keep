//! Keep para Android (docs/android.md): the paired computers, their workspaces and tabs, and a tab on the screen.
//! The core (nucleo) does the SSH and the protocol; this keeps the computers the person paired, the open tabs, and
//! the device's side — the Keystore, the camera, the screen's protection, the clipboard, the file picker — through
//! the plugin in gen/android (AparelhoPlugin.kt).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use keep_android_nucleo::{Aba, Assinador, Computador, Conexao, Evento, TabInfo, WorkspaceInfo};
use serde::{Deserialize, Serialize};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Manager, State};

mod aparelho;

/// What the page is told about a computer.
#[derive(Serialize)]
struct ComputadorJs {
    id: String,
    nome: String,
    usuario: String,
    enderecos: Vec<String>,
    porta: u16,
    impressao: String,
}

impl From<&Computador> for ComputadorJs {
    fn from(c: &Computador) -> Self {
        ComputadorJs {
            id: c.impressao_digital(),
            nome: c.nome.clone(),
            usuario: c.usuario.clone(),
            enderecos: c.enderecos.clone(),
            porta: c.porta,
            impressao: c.impressao_digital(),
        }
    }
}

/// A computer as it is kept on the device: what its pairing code said, without the one-use key. Nothing secret:
/// the device's key is the Keystore's.
#[derive(Serialize, Deserialize)]
struct Guardado {
    nome: String,
    usuario: String,
    porta: u16,
    enderecos: Vec<String>,
    chave_do_host: String,
    keep: Option<String>,
}

impl Guardado {
    fn de(c: &Computador) -> Guardado {
        Guardado {
            nome: c.nome.clone(),
            usuario: c.usuario.clone(),
            porta: c.porta,
            enderecos: c.enderecos.clone(),
            chave_do_host: B64.encode(&c.chave_do_host),
            keep: c.keep.clone(),
        }
    }

    fn computador(self) -> Option<Computador> {
        Some(Computador {
            nome: self.nome,
            usuario: self.usuario,
            porta: self.porta,
            enderecos: self.enderecos,
            chave_do_host: B64.decode(self.chave_do_host).ok()?,
            keep: self.keep,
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

#[tauri::command]
async fn parear(texto: String, app: AppHandle, estado: State<'_, Estado>) -> Result<ComputadorJs, String> {
    let codigo = keep_android_nucleo::le_codigo(texto.trim())?;
    let nome = tauri::async_runtime::spawn_blocking(move || aparelho::nome_do_aparelho(&app)).await.map_err(|e| e.to_string())?;
    let computador = keep_android_nucleo::parear(&codigo, Arc::clone(&estado.assinador), &nome).await.map_err(|e| e.to_string())?;
    let js = ComputadorJs::from(&computador);
    {
        let mut conexoes = estado.conexoes.lock().unwrap();
        conexoes.retain(|c| c.computador().impressao_digital() != js.id);
        conexoes.push(Conexao::nova(computador, Arc::clone(&estado.assinador)));
    }
    estado.grava()?;
    Ok(js)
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
    titulo: String,
    comando: String,
    pasta: String,
    ocupada: bool,
    acabou: bool,
    /// The tab this one is a pane of, or none.
    painel_de: Option<u32>,
    estado: u8,
    estado_texto: String,
    clientes: u32,
}

#[derive(Serialize)]
struct WorkspaceJs {
    nome: String,
    abas: Vec<AbaJs>,
}

fn aba_js(t: &TabInfo) -> AbaJs {
    AbaJs {
        id: t.id,
        titulo: t.title.clone(),
        comando: t.command.clone(),
        pasta: t.cwd.clone(),
        ocupada: t.busy,
        acabou: t.finished,
        painel_de: (t.split_of != keep_android_nucleo::TAB_ANY).then_some(t.split_of),
        estado: t.state,
        estado_texto: t.state_text.clone(),
        clientes: t.clients,
    }
}

fn workspace_js(w: &WorkspaceInfo) -> WorkspaceJs {
    WorkspaceJs { nome: w.name.clone(), abas: w.tabs.iter().map(aba_js).collect() }
}

#[tauri::command]
async fn lista(id: String, estado: State<'_, Estado>) -> Result<Vec<WorkspaceJs>, String> {
    let conexao = estado.conexao(&id)?;
    let (_, workspaces) = conexao.lista().await.map_err(|e| e.to_string())?;
    Ok(workspaces.iter().map(workspace_js).collect())
}

/// The kinds of what a tab sends the page: one byte, then the rest (a tab number, bytes of the screen, a reason).
mod tipo {
    pub const ANEXADA: u8 = 1;
    pub const TELA: u8 = 2;
    pub const SAIDA: u8 = 3;
    pub const CAIU: u8 = 4;
    pub const ACABOU: u8 = 5;
    pub const ERRO: u8 = 6;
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

#[tauri::command]
async fn copia(texto: String, app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || aparelho::copia(&app, texto)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cola(app: AppHandle) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || aparelho::cola(&app)).await.map_err(|e| e.to_string())?
}

/// A file chosen with Android's picker, copied into the app's cache; an error when the person went back.
#[tauri::command]
async fn escolhe_arquivo(app: AppHandle) -> Result<aparelho::Escolhido, String> {
    tauri::async_runtime::spawn_blocking(move || aparelho::escolhe_arquivo(&app)).await.map_err(|e| e.to_string())?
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
            app.manage(Estado {
                arquivo,
                conexoes: Mutex::new(conexoes),
                abas: Mutex::default(),
                proxima: AtomicU64::new(1),
                assinador,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            computadores,
            le_codigo,
            parear,
            esquecer,
            lista,
            anexa,
            escreve,
            tamanho,
            fecha,
            rede_mudou,
            escaneia,
            protege,
            copia,
            cola,
            escolhe_arquivo,
            envia_arquivo
        ])
        .run(tauri::generate_context!())
        .expect("o app não abriu");
}
