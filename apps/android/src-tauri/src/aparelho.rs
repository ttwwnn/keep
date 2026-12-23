//! The device's side, in Kotlin (gen/android/app/src/main/java/br/ttwwnn/keep/AparelhoPlugin.kt): the key in the
//! Android Keystore, the camera reading a QR, the screen kept out of screenshots, the clipboard, the file picker, and
//! the notifications with the service that keeps the app alive for them (VigiaServico.kt). Elsewhere none of it
//! exists, and saying so is all this does there.

use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use keep_android_nucleo::{Assinador, Aviso, Novidade, PedidoDeSenha};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tauri::plugin::{Builder, TauriPlugin};
use tauri::{AppHandle, Manager, Url, Wry};

#[cfg(target_os = "android")]
struct Aparelho(tauri::plugin::PluginHandle<Wry>);

pub fn plugin() -> TauriPlugin<Wry> {
    Builder::new("aparelho")
        .setup(|_app, _api| {
            #[cfg(target_os = "android")]
            {
                _app.manage(Aparelho(_api.register_android_plugin("br.ttwwnn.keep", "AparelhoPlugin")?));
            }
            Ok(())
        })
        // The page is the app's only: one of the web never takes its place (a link the terminal could not hand on,
        // a script of the page's), and goes to the phone's browser instead.
        .on_navigation(|webview, url| match navegacao(url, if cfg!(dev) { webview.config().build.dev_url.as_ref() } else { None }) {
            Navegacao::Fica => true,
            Navegacao::NoNavegador => {
                // Not here: Android asks this on its main thread, which the browser's opening needs.
                let (app, url) = (webview.app_handle().clone(), url.to_string());
                std::thread::spawn(move || abre_link(&app, &url));
                false
            }
            Navegacao::Recusada => false,
        })
        .build()
}

/// Where a navigation of the page goes.
enum Navegacao {
    /// The app's own page (`http://tauri.localhost`, or the dev server's while developing).
    Fica,
    /// An address of the web: to the phone's browser, the app's page left as it is.
    NoNavegador,
    /// Anything else: nowhere.
    Recusada,
}

fn navegacao(url: &Url, dev: Option<&Url>) -> Navegacao {
    let mesma_origem = |o: &Url| o.origin() == url.origin();
    match url.scheme() {
        "http" | "https" if url.host_str() == Some("tauri.localhost") || dev.is_some_and(mesma_origem) => Navegacao::Fica,
        "http" | "https" => Navegacao::NoNavegador,
        _ => Navegacao::Recusada,
    }
}

#[cfg(target_os = "android")]
fn chama<T: DeserializeOwned>(app: &AppHandle, comando: &str, args: impl Serialize) -> Result<T, String> {
    app.state::<Aparelho>().0.run_mobile_plugin(comando, args).map_err(|e| e.to_string())
}

#[cfg(not(target_os = "android"))]
fn chama<T: DeserializeOwned>(_app: &AppHandle, _comando: &str, _args: impl Serialize) -> Result<T, String> {
    Err("isto só existe no Android".into())
}

#[derive(Deserialize)]
struct Chave {
    /// The P-256 public point, uncompressed, in base64.
    ponto: String,
    /// The device's maker and model, for the key's comment on the computer.
    modelo: String,
}

#[derive(Serialize, Deserialize)]
struct Dados {
    dados: String,
}

#[derive(Deserialize)]
struct Assinatura {
    /// DER, in base64.
    assinatura: String,
}

#[derive(Deserialize)]
struct Sobe {
    /// How much longer Tailscale may take to come up (Tailscale.kt).
    ms: u64,
}

/// The device's key, made in its Keystore the first time it is asked for and never out of it.
struct Keystore(AppHandle);

impl Assinador for Keystore {
    fn ponto_publico(&self) -> Result<Vec<u8>, String> {
        let chave: Chave = chama(&self.0, "chave", ())?;
        B64.decode(chave.ponto).map_err(|e| e.to_string())
    }

    fn assina(&self, dados: &[u8]) -> Result<Vec<u8>, String> {
        let r: Assinatura = chama(&self.0, "assina", Dados { dados: B64.encode(dados) })?;
        B64.decode(r.assinatura).map_err(|e| e.to_string())
    }

    fn sela(&self, dados: &[u8]) -> Result<Vec<u8>, String> {
        let r: Dados = chama(&self.0, "sela", Dados { dados: B64.encode(dados) })?;
        B64.decode(r.dados).map_err(|e| e.to_string())
    }

    fn abre(&self, selado: &[u8]) -> Result<Vec<u8>, String> {
        let r: Dados = chama(&self.0, "abre", Dados { dados: B64.encode(selado) })?;
        B64.decode(r.dados).map_err(|e| e.to_string())
    }

    fn tailscale_sobe(&self) -> Duration {
        Duration::from_millis(chama::<Sobe>(&self.0, "tailscaleSobe", ()).map_or(0, |s| s.ms))
    }
}

pub fn assinador(app: &AppHandle) -> Arc<dyn Assinador> {
    Arc::new(Keystore(app.clone()))
}

/// What the computer's `authorized_keys` calls this device's key: its maker and model.
pub fn nome_do_aparelho(app: &AppHandle) -> String {
    chama::<Chave>(app, "chave", ()).map(|c| c.modelo).unwrap_or_else(|_| "Android".into())
}

#[derive(Serialize, Deserialize)]
struct Texto {
    texto: String,
}

/// The text of a QR the camera read; an error when the person went back.
pub fn escaneia(app: &AppHandle) -> Result<String, String> {
    chama::<Texto>(app, "escaneia", ()).map(|e| e.texto)
}

/// Text into the clipboard, marked sensitive (the system's preview leaves it out).
pub fn copia(app: &AppHandle, texto: String) -> Result<(), String> {
    chama::<serde_json::Value>(app, "copia", Texto { texto }).map(|_| ())
}

/// What the clipboard holds: text, or the images copied, in the app's cache as the picker's files.
#[derive(Deserialize, Serialize)]
pub struct Colado {
    pub texto: String,
    pub arquivos: Vec<Escolhido>,
}

pub fn cola(app: &AppHandle) -> Result<Colado, String> {
    chama::<Colado>(app, "cola", ())
}

/// A file the person chose with Android's picker, copied into the app's cache (`cache/anexos`): the picker's grant
/// lasts only while the app holds the document, and the copy is what goes to the computer.
#[derive(Deserialize, Serialize)]
pub struct Escolhido {
    pub caminho: String,
    pub nome: String,
    pub tamanho: u64,
}

#[derive(Deserialize)]
struct Escolhidos {
    arquivos: Vec<Escolhido>,
}

/// Files chosen with Android's picker, one or several; an error when the person went back.
pub fn escolhe_arquivos(app: &AppHandle) -> Result<Vec<Escolhido>, String> {
    chama::<Escolhidos>(app, "escolheArquivos", ()).map(|e| e.arquivos)
}

/// A photo taken now with the phone's camera app; an error when the person went back.
pub fn tira_foto(app: &AppHandle) -> Result<Escolhido, String> {
    chama::<Escolhido>(app, "tiraFoto", ())
}

/// What other apps shared with this one since the page last asked, once, and why any of it could not be read.
#[derive(Deserialize, Serialize)]
pub struct Compartilhados {
    pub arquivos: Vec<Escolhido>,
    pub erro: Option<String>,
}

pub fn compartilhados(app: &AppHandle) -> Result<Compartilhados, String> {
    chama::<Compartilhados>(app, "compartilhados", ())
}

#[derive(Serialize)]
struct Caminho<'a> {
    caminho: &'a str,
}

/// A file brought from a computer opened by the app the person picks (`ver`), or shared with one.
pub fn entrega(app: &AppHandle, caminho: &str, ver: bool) -> Result<(), String> {
    chama::<serde_json::Value>(app, if ver { "abreArquivo" } else { "compartilhaArquivo" }, Caminho { caminho }).map(|_| ())
}

#[derive(Serialize)]
struct Link<'a> {
    url: &'a str,
}

/// An address of the web opened in the phone's browser (the one Android has for it), out of the app.
pub fn abre_link(app: &AppHandle, url: &str) -> Result<(), String> {
    chama::<serde_json::Value>(app, "abreLink", Link { url }).map(|_| ())
}

#[derive(Serialize)]
struct Atualiza {
    baixa: bool,
}

/// The version here, and the newest published when it is another.
#[derive(Deserialize, Serialize)]
pub struct Versoes {
    pub atual: String,
    pub nova: Option<String>,
}

/// Whether the project's Releases have a newer APK; with `baixa`, it is fetched and handed to Android's installer.
pub fn atualiza(app: &AppHandle, baixa: bool) -> Result<Versoes, String> {
    chama::<Versoes>(app, "atualiza", Atualiza { baixa })
}

#[derive(Serialize)]
struct Confirma {
    titulo: String,
    texto: String,
}

#[derive(Deserialize)]
struct Confirmado {
    sim: bool,
}

/// The person's fingerprint, or the phone's PIN, for what the question says: what a program that touches the screen
/// cannot give.
pub fn confirma(app: &AppHandle, titulo: String, texto: String) -> Result<bool, String> {
    chama::<Confirmado>(app, "confirma", Confirma { titulo, texto }).map(|c| c.sim)
}

#[derive(Serialize)]
struct Protege {
    sim: bool,
}

/// The screen kept out of screenshots, recordings and the recents (`FLAG_SECURE`), or let back in.
pub fn protege(app: &AppHandle, sim: bool) -> Result<(), String> {
    chama::<serde_json::Value>(app, "protege", Protege { sim }).map(|_| ())
}

#[derive(Serialize)]
struct Liga {
    liga: bool,
}

/// The foreground service that keeps the app and its connections alive out of sight, for the notifications; or off.
pub fn servico(app: &AppHandle, liga: bool) -> Result<(), String> {
    chama::<serde_json::Value>(app, "servico", Liga { liga }).map(|_| ())
}

#[derive(Serialize)]
struct Acorda {
    ms: u64,
}

/// The CPU awake for `por` (VigiaServico.kt, Acordado), never for less than already asked: with the notices on and
/// the screen off, nothing else keeps it awake.
pub fn acorda(app: &AppHandle, por: std::time::Duration) -> Result<(), String> {
    chama::<serde_json::Value>(app, "acorda", Acorda { ms: por.as_millis() as u64 }).map(|_| ())
}

/// Whether the notices are on (VigiaServico.ligado), and whether the app is in front.
#[derive(Deserialize)]
pub struct Vigiando {
    pub ligado: bool,
    pub frente: bool,
}

/// A tab of the launcher's shortcuts: the computer's fingerprint, the workspace, the tab and its name.
#[derive(Deserialize, Serialize)]
pub struct AbaDoAtalho {
    computador: String,
    workspace: String,
    aba: u32,
    nome: String,
}

#[derive(Serialize)]
struct Atalhos<'a> {
    abas: &'a [AbaDoAtalho],
}

/// The launcher's shortcuts (a long press on Keep's icon): these tabs, each straight to it (AparelhoPlugin.atalhos).
pub fn atalhos(app: &AppHandle, abas: &[AbaDoAtalho]) -> Result<(), String> {
    chama::<serde_json::Value>(app, "atalhos", Atalhos { abas }).map(|_| ())
}

pub fn vigiando(app: &AppHandle) -> Result<Vigiando, String> {
    chama::<Vigiando>(app, "vigiando", ())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AvisoJs<'a> {
    /// The computer's fingerprint, what the app knows it by.
    computador: &'a str,
    nome_do_computador: &'a str,
    workspace: &'a str,
    aba: u32,
    titulo: &'a str,
    texto: &'a str,
    /// A question waits: the notification also offers "Responder", which opens its sheet, never answers by itself.
    pergunta: bool,
}

/// A notification of news in a tab: its name and what kind of thing happened, never what it says. One per tab: the
/// next replaces it. Tapped, it opens the tab.
pub fn avisa(app: &AppHandle, computador: &str, nome_do_computador: &str, aviso: &Aviso) -> Result<(), String> {
    let js = AvisoJs {
        computador,
        nome_do_computador,
        workspace: &aviso.workspace,
        aba: aviso.aba,
        titulo: &aviso.nome,
        texto: aviso.novidade.texto(),
        pergunta: aviso.novidade == Novidade::EsperaVoce,
    };
    chama::<serde_json::Value>(app, "avisa", js).map(|_| ())
}

/// The notification of a tab that no longer waits for the person, taken away.
pub fn cancela_aviso(app: &AppHandle, computador: &str, workspace: &str, aba: u32) -> Result<(), String> {
    let js = serde_json::json!({ "computador": computador, "workspace": workspace, "aba": aba });
    chama::<serde_json::Value>(app, "cancelaAviso", js).map(|_| ())
}

/// The tab a tapped notification opens: the computer's fingerprint, the workspace, the tab and its name; with
/// `responder`, its "Responder": the question's sheet, not the tab.
#[derive(Deserialize, Serialize)]
pub struct Abertura {
    pub computador: String,
    pub workspace: String,
    pub aba: u32,
    pub nome: String,
    #[serde(default)]
    pub responder: bool,
    /// A use of a password's notification: the request, and the answer chosen on it (none: the notification itself
    /// tapped, the sheet asks).
    #[serde(default)]
    pub pedido: Option<String>,
    #[serde(default)]
    pub decisao: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SenhaJs<'a> {
    computador: &'a str,
    nome_do_computador: &'a str,
    pedido: &'a str,
    /// The tab, as the list there names it; none for a program outside the tabs (no 15 minutes then).
    aba: Option<String>,
    senha: &'a str,
    comando: &'a str,
}

/// A use of a kept password asked on the computer `computador`: a notification with the tab, the password's name and
/// the very command, and its answers (AparelhoPlugin.kt, avisaSenha).
pub fn avisa_senha(
    app: &AppHandle, computador: &str, nome_do_computador: &str, p: &PedidoDeSenha, aba: Option<String>,
) -> Result<(), String> {
    let js = SenhaJs { computador, nome_do_computador, pedido: &p.id, aba, senha: &p.senha, comando: &p.comando };
    chama::<serde_json::Value>(app, "avisaSenha", js).map(|_| ())
}

/// The notification of a use answered (here or on the computer) or out of time, taken away.
pub fn cancela_senha(app: &AppHandle, computador: &str, pedido: &str) -> Result<(), String> {
    chama::<serde_json::Value>(app, "cancelaSenha", serde_json::json!({ "computador": computador, "pedido": pedido })).map(|_| ())
}

#[derive(Deserialize)]
struct TalvezAbertura {
    aba: Option<Abertura>,
}

/// The tab a tapped notification opens, once: the one that started the app, or one tapped while the page was not
/// there to be told.
pub fn abertura(app: &AppHandle) -> Result<Option<Abertura>, String> {
    chama::<TalvezAbertura>(app, "abertura", ()).map(|t| t.aba)
}

#[derive(Deserialize)]
struct Permitido {
    permitido: bool,
}

/// Android's permission to notify, asked of the person where Android asks it (13 and later): whether it is given.
pub fn pede_avisos(app: &AppHandle) -> Result<bool, String> {
    chama::<Permitido>(app, "pedeAvisos", ()).map(|p| p.permitido)
}

#[derive(Deserialize)]
struct Visivel {
    visivel: bool,
}

/// Whether the fixed notification of the notices shows (AparelhoPlugin.avisoFixo).
pub fn aviso_fixo(app: &AppHandle) -> Result<bool, String> {
    chama::<Visivel>(app, "avisoFixo", ()).map(|v| v.visivel)
}

// ------------------------------------------------------------------------------------ the control by a computer

/// The control by a computer (ControleServico.kt), as the plugin tells it to the page: passed as it is.
pub fn controle(app: &AppHandle) -> Result<serde_json::Value, String> {
    chama::<serde_json::Value>(app, "controle", ())
}

/// Android's permission to the precise location, for the Wi-Fi's name: whether it is given.
pub fn pede_localizacao(app: &AppHandle) -> Result<bool, String> {
    chama::<Permitido>(app, "pedeLocalizacao", ()).map(|p| p.permitido)
}

#[derive(Serialize)]
struct Qual<'a> {
    qual: &'a str,
}

/// A page of Android's settings the control needs: `acessibilidade`, `localizacao` or `app`.
pub fn abre_ajustes(app: &AppHandle, qual: &str) -> Result<(), String> {
    chama::<serde_json::Value>(app, "abreAjustes", Qual { qual }).map(|_| ())
}

#[derive(Deserialize)]
struct Desligado {
    desligado: bool,
}

/// The control off: whether it was on.
pub fn desliga_controle(app: &AppHandle) -> Result<bool, String> {
    chama::<Desligado>(app, "desligaControle", ()).map(|d| d.desligado)
}

#[derive(Serialize)]
struct Privados<'a> {
    privados: &'a [String],
}

/// The person's private Wi-Fi networks, in the place of the ones before.
pub fn privados_do_controle(app: &AppHandle, privados: &[String]) -> Result<(), String> {
    chama::<serde_json::Value>(app, "privadosDoControle", Privados { privados }).map(|_| ())
}

/// A new key for the control and what the computer needs to reach this phone, not yet kept on it.
#[derive(Deserialize)]
pub struct ChaveNova {
    pub chave: String,
    pub endereco: String,
    pub porta: u16,
    pub nome: String,
}

pub fn nova_chave_do_controle(app: &AppHandle) -> Result<ChaveNova, String> {
    chama::<ChaveNova>(app, "novaChaveDoControle", ())
}

#[derive(Serialize)]
struct ChaveGuardada<'a> {
    chave: &'a str,
    computador: &'a str,
    nome: &'a str,
}

/// The key the computer `computador` (its id; `nome`, its name) kept, into the Keystore in the place of the last.
pub fn guarda_chave_do_controle(app: &AppHandle, chave: &str, computador: &str, nome: &str) -> Result<(), String> {
    chama::<serde_json::Value>(app, "guardaChaveDoControle", ChaveGuardada { chave, computador, nome }).map(|_| ())
}
