//! As abas do Keep de volta depois de reiniciar o computador.
//!
//! O keepd guarda os shells de todas as abas; quando o computador reinicia,
//! ele morre com eles. Este crate fotografa as abas enquanto o keepd vive
//! (`retrato`) e, no keepd seguinte, as recria (`restaurar`): o mesmo
//! workspace, a mesma pasta, o painel ao lado da aba de que ele era painel, o
//! nome dado no app e, na aba que tinha o Claude ou o Codex, a mesma conversa,
//! retomada direto (sem cartão a aceitar), com os parâmetros e a conta da aba.
//!
//! O app do macOS chama `keep restauro …` (JSON): uma vez ao abrir com um keepd
//! novo, para as abas (`--fase abas`), e depois a cada 30 s, para as conversas e
//! o retrato (`manter`).
//!
//! Aqui moram também `keep nova` (uma conversa nova do Claude numa aba nova, o
//! caminho para uma sessão abrir outra e o dos links `claude-cli://`) e `keep
//! continuar` (a conversa que parou numa queda de login, de rede ou de limite
//! recebe "continue" quando a causa passa), o adormecer (a conversa parada há
//! 12 h sai da memória e volta quando a aba é mostrada), o controle da memória
//! (`memoria`: hibernar com ela apertada, segurar abas novas na `fila`) e a
//! importação das abas de outro computador (`importar`).

pub mod adormecer;
pub mod cli;
pub mod continuar;
pub mod daemon;
pub mod deeplink;
pub mod fila;
pub mod geral;
pub mod importar;
pub mod links;
pub mod membro_json;
pub mod memoria;
pub mod nova;
pub mod pausa;
pub mod protocolo;
pub mod restaurar;
pub mod retrato;

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Versão dos arquivos e das respostas em JSON.
pub const VERSAO: u32 = 1;

/// A IA de uma aba: o bastante para retomar a conversa nela.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ia {
    /// `claude` ou `codex`.
    pub agente: String,
    /// O id da conversa (sessão do Claude, thread do Codex).
    pub conversa: String,
    /// A escolha de conta da aba (`claude:ordem`, `claude:<apelido>`, `gpt:<apelido>`).
    #[serde(default)]
    pub conta: String,
    /// A escolha feita à mão enquanto a aba espera, sem mudar a conta de origem do transcrito.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub para: Option<String>,
    /// As opções com que o programa rodava (`--model`, `--effort`…), sem a conversa.
    #[serde(default)]
    pub parametros: Vec<String>,
}

/// Um painel que flutuava sobre a aba (`keep_proto::Float`): o quadro, em décimos de milésimo da aba, e se estava
/// guardado na cápsula do canto. O lugar dele na divisão é o `split_of`/`split_dir` de sempre.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flutuante {
    #[serde(default)]
    pub minimizado: bool,
    pub x: u16,
    pub y: u16,
    pub largura: u16,
    pub altura: u16,
}

impl Flutuante {
    /// O do keepd, se o painel flutua.
    pub fn do_keepd(f: &keep_proto::Float) -> Option<Flutuante> {
        f.floats().then_some(Flutuante {
            minimizado: f.mode == keep_proto::FLOAT_MINIMIZED,
            x: f.x,
            y: f.y,
            largura: f.w,
            altura: f.h,
        })
    }

    pub fn para_o_keepd(&self) -> keep_proto::Float {
        keep_proto::Float {
            mode: if self.minimizado { keep_proto::FLOAT_MINIMIZED } else { keep_proto::FLOAT_SHOWN },
            x: self.x,
            y: self.y,
            w: self.largura,
            h: self.altura,
        }
    }
}

/// Uma aba como ela estava.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AbaGuardada {
    pub workspace: String,
    /// O número da aba no keepd que a tinha.
    pub aba: u32,
    pub cwd: String,
    /// A aba de que esta era painel (0 = solta) e de que lado.
    #[serde(default)]
    pub split_of: u32,
    #[serde(default)]
    pub split_dir: u8,
    /// O painel flutuava sobre a aba: volta flutuando, no mesmo quadro.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flutuante: Option<Flutuante>,
    pub cols: u16,
    pub rows: u16,
    /// O nome que a pessoa deu à aba no app.
    #[serde(default)]
    pub nome: Option<String>,
    #[serde(default)]
    pub ia: Option<Ia>,
    /// A conversa da aba tinha saído da memória (`adormecer`): volta adormecida.
    #[serde(default)]
    pub adormecida: bool,
    /// O nome que o adormecer pôs na aba (o título da conversa), que sai quando ela acorda.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nome_posto: Option<String>,
    /// A pessoa tinha pausado a aba (a dela, ou a de que ela é painel): volta hibernada e pausada, sem subir a conversa.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pausada: Option<keep_ia::pausa::Pausada>,
}

/// De que keepd é um retrato: o pid e o nascimento (List3), e o nascimento do
/// socket, que é como o app do macOS marca o que vale só para um keepd.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Keepd {
    pub pid: u32,
    pub inicio_ms: u64,
    #[serde(default)]
    pub socket_nasceu: Option<f64>,
}

impl Keepd {
    /// O mesmo keepd (pid reaproveitado depois do reinício não engana: o nascimento muda).
    pub fn mesmo(&self, outro: &Keepd) -> bool {
        if self.inicio_ms != 0 || outro.inicio_ms != 0 {
            return self.pid == outro.pid && self.inicio_ms == outro.inicio_ms;
        }
        match (self.socket_nasceu, outro.socket_nasceu) {
            (Some(a), Some(b)) => (a - b).abs() < 0.01,
            _ => self.pid == outro.pid,
        }
    }
}

/// Tudo o que um keepd tinha.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Retrato {
    pub versao: u32,
    pub gravado_ms: u64,
    pub keepd: Keepd,
    /// Os workspaces, na ordem do keepd.
    pub workspaces: Vec<String>,
    pub abas: Vec<AbaGuardada>,
}

/// Onde o Keep guarda os retratos: `KEEP_RESTAURO_ESTADO`, senão `restauro`
/// ao lado do estado da IA (no macOS, `~/Library/Application Support/Keep/restauro`).
pub fn pasta() -> PathBuf {
    keep_ia::caminhos::restauro()
}

pub fn agora_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Lê um JSON; `None` se não existe ou não se lê.
pub fn ler<T: for<'de> Deserialize<'de>>(caminho: &std::path::Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(caminho).ok()?).ok()
}

/// Grava um JSON por inteiro ou nada (arquivo temporário e troca), só para o dono.
pub fn gravar<T: Serialize>(caminho: &std::path::Path, valor: &T) -> std::io::Result<()> {
    keep_ia::caminhos::grava_privado(caminho, &serde_json::to_vec_pretty(valor).map_err(std::io::Error::other)?)
}

/// Dá nome a abas no app (`names.json` da pasta de estado dele, do keepd cujo socket nasceu em `nasceu`), sob a
/// trava com que o app grava o estado dele. `sobrescrever`: troca o nome que a aba já tinha.
pub fn nomear_no_app(amb: &keep_ia::worktrees::ambiente::Ambiente, nasceu: Option<f64>, nomes: &[(String, u32, String)], sobrescrever: bool) {
    if nomes.is_empty() {
        return;
    }
    nomes_do_app(amb, nasceu, |abas| {
        for (ws, aba, nome) in nomes {
            let k = format!("{ws}\u{1f}{aba}");
            if sobrescrever || !abas.contains_key(&k) {
                abas.insert(k, serde_json::Value::String(nome.clone()));
            }
        }
    });
}

/// Põe (`Some`) ou tira (`None`) o nome de uma aba no app, como `nomear_no_app`; o nome que ela tinha volta. Para
/// renomear e para levar o nome junto com a aba que muda de workspace (`keep aba`).
pub fn trocar_nome_no_app(
    amb: &keep_ia::worktrees::ambiente::Ambiente,
    nasceu: Option<f64>,
    ws: &str,
    aba: u32,
    nome: Option<&str>,
) -> Option<String> {
    let k = format!("{ws}\u{1f}{aba}");
    nomes_do_app(amb, nasceu, |abas| {
        let antes = match nome {
            Some(n) => abas.insert(k, serde_json::Value::String(n.to_string())),
            None => abas.remove(&k),
        };
        antes.and_then(|v| v.as_str().map(str::to_string))
    })
    .flatten()
}

/// Põe (`Some`) ou tira (`None`) o nome que o app mostra para o workspace `ws`, sob a trava do app; o nome que ele
/// tinha volta. O nome de um workspace não é de um keepd (o workspace o leva de um daemon para o outro): o
/// `daemonStart` e os nomes das abas ficam como estão. `None` sem a pasta do app ou sem gravar.
pub fn trocar_nome_do_workspace_no_app(
    amb: &keep_ia::worktrees::ambiente::Ambiente,
    ws: &str,
    nome: Option<&str>,
) -> Option<Option<String>> {
    let app = amb.app.as_ref()?;
    let _ = std::fs::create_dir_all(app);
    let _trava = trava_do_app(app);
    let caminho = app.join("names.json");
    let mut v: serde_json::Value =
        ler(&caminho).filter(serde_json::Value::is_object).unwrap_or_else(|| serde_json::json!({}));
    if !v["workspaces"].is_object() {
        v["workspaces"] = serde_json::json!({});
    }
    let nomes = v["workspaces"].as_object_mut()?;
    let antes = match nome {
        Some(n) => nomes.insert(ws.to_string(), serde_json::Value::String(n.to_string())),
        None => nomes.remove(ws),
    };
    gravar(&caminho, &v).ok()?;
    Some(antes.and_then(|v| v.as_str().map(str::to_string)))
}

/// Os nomes das abas no `names.json` do app, mudados por `muda` e gravados, sob a trava do app. Um arquivo de outro
/// keepd perde os nomes de abas dele (os números são de outro daemon) e fica com os dos workspaces. `None` sem a pasta
/// do app ou sem saber quando o keepd nasceu.
fn nomes_do_app<T>(
    amb: &keep_ia::worktrees::ambiente::Ambiente,
    nasceu: Option<f64>,
    muda: impl FnOnce(&mut serde_json::Map<String, serde_json::Value>) -> T,
) -> Option<T> {
    let (Some(app), Some(nasceu)) = (&amb.app, nasceu) else { return None };
    let _ = std::fs::create_dir_all(app);
    let _trava = trava_do_app(app);
    let caminho = app.join("names.json");
    let mut v: serde_json::Value = ler(&caminho).unwrap_or_else(|| serde_json::json!({}));
    let mesmo = v.get("daemonStart").and_then(|d| d.as_f64()).is_some_and(|d| (d - nasceu).abs() < 0.01);
    if !mesmo || !v.is_object() {
        let ws = v.get("workspaces").cloned().unwrap_or_else(|| serde_json::json!({}));
        v = serde_json::json!({ "daemonStart": nasceu, "tabs": {}, "workspaces": ws });
    }
    if !v["tabs"].is_object() {
        v["tabs"] = serde_json::json!({});
    }
    let feito = muda(v["tabs"].as_object_mut()?);
    let _ = gravar(&caminho, &v);
    Some(feito)
}

/// Tira o nome da aba no app, se ainda for `se_for` (o que outro pôs; o que a pessoa deu depois fica).
pub fn tirar_nome_no_app(amb: &keep_ia::worktrees::ambiente::Ambiente, nasceu: Option<f64>, ws: &str, aba: u32, se_for: &str) {
    let (Some(app), Some(nasceu)) = (&amb.app, nasceu) else { return };
    let _trava = trava_do_app(app);
    let caminho = app.join("names.json");
    let Some(mut v) = ler::<serde_json::Value>(&caminho) else { return };
    if v.get("daemonStart").and_then(|d| d.as_f64()).is_none_or(|d| (d - nasceu).abs() >= 0.01) {
        return;
    }
    let k = format!("{ws}\u{1f}{aba}");
    if v["tabs"].get(&k).and_then(|n| n.as_str()) == Some(se_for) {
        v["tabs"].as_object_mut().map(|t| t.remove(&k));
        let _ = gravar(&caminho, &v);
    }
}

/// A mesma trava com que o app grava o estado dele (`.state.lock`): esperada até ser dada, e solta ao largar o arquivo.
pub(crate) fn trava_do_app(app: &std::path::Path) -> Option<std::fs::File> {
    let f = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(app.join(".state.lock")).ok()?;
    // A trava do sistema de arquivos de cada sistema: `flock` no Unix, `LockFileEx` no Windows.
    f.lock().ok()?;
    Some(f)
}

/// Uma trava entre processos (o app pode chamar duas vezes): `None` se outro a tem. Solta ao largar o arquivo, ou
/// quando o processo acaba.
pub struct Trava {
    _arquivo: std::fs::File,
}

impl Trava {
    pub fn pegar(nome: &str) -> Option<Trava> {
        Trava::pegar_em(&pasta(), nome)
    }

    /// Como `pegar`, mas espera até `ate` por quem a tem: o pedido da pessoa não some porque a rodada de 5 min estava
    /// no meio.
    pub fn esperar(nome: &str, ate: std::time::Duration) -> Option<Trava> {
        Trava::esperar_em(&pasta(), nome, ate)
    }

    fn esperar_em(dir: &std::path::Path, nome: &str, ate: std::time::Duration) -> Option<Trava> {
        // Sem poder nem abrir o arquivo da trava não é "ocupada": esperar não adianta.
        std::fs::create_dir_all(dir).ok()?;
        std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join(nome)).ok()?;
        let fim = std::time::Instant::now() + ate;
        loop {
            if let Some(t) = Trava::pegar_em(dir, nome) {
                return Some(t);
            }
            if std::time::Instant::now() >= fim {
                return None;
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
    }

    fn pegar_em(dir: &std::path::Path, nome: &str) -> Option<Trava> {
        std::fs::create_dir_all(dir).ok()?;
        let arquivo = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join(nome)).ok()?;
        arquivo.try_lock().ok()?;
        Some(Trava { _arquivo: arquivo })
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_trava_e_de_um_so_ate_ser_largada() {
        let dir = tempfile::tempdir().unwrap();
        let primeira = Trava::pegar_em(dir.path(), ".x.lock").expect("a primeira pega");
        assert!(Trava::pegar_em(dir.path(), ".x.lock").is_none(), "outra rodada com a trava na mão");
        assert!(Trava::pegar_em(dir.path(), ".y.lock").is_some(), "cada nome tem a sua");
        drop(primeira);
        assert!(Trava::pegar_em(dir.path(), ".x.lock").is_some(), "largada, a trava volta");
    }

    #[test]
    fn quem_espera_pega_a_trava_quando_ela_e_largada_e_desiste_no_prazo() {
        let dir = tempfile::tempdir().unwrap();
        let primeira = Trava::pegar_em(dir.path(), ".x.lock").expect("a primeira pega");
        let curto = std::time::Duration::from_millis(300);
        assert!(Trava::esperar_em(dir.path(), ".x.lock", curto).is_none(), "ninguém larga: desiste no prazo");
        let caminho = dir.path().to_path_buf();
        let largando = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(400));
            drop(primeira);
        });
        assert!(Trava::esperar_em(&caminho, ".x.lock", std::time::Duration::from_secs(10)).is_some(), "largada, quem espera a pega");
        largando.join().unwrap();
    }

    #[test]
    fn mesmo_keepd_pelo_nascimento() {
        let a = Keepd { pid: 941, inicio_ms: 1000, socket_nasceu: Some(5.0) };
        assert!(a.mesmo(&Keepd { pid: 941, inicio_ms: 1000, socket_nasceu: None }));
        assert!(!a.mesmo(&Keepd { pid: 941, inicio_ms: 2000, socket_nasceu: Some(5.0) }), "pid reaproveitado");
        let velho = Keepd { pid: 7, inicio_ms: 0, socket_nasceu: Some(5.0) };
        assert!(velho.mesmo(&Keepd { pid: 8, inicio_ms: 0, socket_nasceu: Some(5.001) }));
        assert!(!velho.mesmo(&Keepd { pid: 7, inicio_ms: 0, socket_nasceu: Some(9.0) }));
    }

    /// `keep aba renomear` e `keep aba mover`: o nome entra, troca e sai, e o anterior volta; os nomes dos workspaces
    /// e os de outras abas ficam, e um arquivo de outro keepd perde só os nomes das abas.
    #[test]
    fn o_nome_de_uma_aba_se_troca_no_app() {
        let base = std::env::temp_dir().join(format!("keep-restauro-nome-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let amb = keep_ia::worktrees::ambiente::Ambiente::de_teste(&base, base.join("k.sock"));
        let app = amb.app.clone().unwrap();
        std::fs::create_dir_all(&app).unwrap();
        let ler = || -> serde_json::Value { serde_json::from_slice(&std::fs::read(app.join("names.json")).unwrap()).unwrap() };
        std::fs::write(
            app.join("names.json"),
            r#"{"daemonStart": 5.0, "tabs": {"w\u001f9": "outra"}, "workspaces": {"w": "Projeto"}}"#,
        )
        .unwrap();
        assert_eq!(trocar_nome_no_app(&amb, Some(5.0), "w", 2, Some("testes")), None);
        assert_eq!(trocar_nome_no_app(&amb, Some(5.0), "w", 2, Some("build")), Some("testes".into()));
        assert_eq!(ler()["tabs"], serde_json::json!({ "w\u{1f}2": "build", "w\u{1f}9": "outra" }));
        assert_eq!(trocar_nome_no_app(&amb, Some(5.0), "w", 2, None), Some("build".into()));
        assert_eq!(ler()["tabs"], serde_json::json!({ "w\u{1f}9": "outra" }));
        assert_eq!(ler()["workspaces"], serde_json::json!({ "w": "Projeto" }));
        // Another daemon's numbers name other tabs: theirs go, the workspaces' stay.
        assert_eq!(trocar_nome_no_app(&amb, Some(7.0), "w", 1, Some("nova")), None);
        assert_eq!(ler(), serde_json::json!({ "daemonStart": 7.0, "tabs": { "w\u{1f}1": "nova" }, "workspaces": { "w": "Projeto" } }));
        // Without knowing the daemon, nothing is written.
        assert_eq!(trocar_nome_no_app(&amb, None, "w", 1, None), None);
        assert_eq!(ler()["tabs"], serde_json::json!({ "w\u{1f}1": "nova" }));
        let _ = std::fs::remove_dir_all(&base);
    }

    /// `keep workspace renomear`: o nome do workspace entra, troca e sai, e o anterior volta; o `daemonStart` e os
    /// nomes das abas ficam, e o arquivo que não havia nasce só com ele.
    #[test]
    fn o_nome_de_um_workspace_se_troca_no_app() {
        let base = std::env::temp_dir().join(format!("keep-restauro-ws-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let amb = keep_ia::worktrees::ambiente::Ambiente::de_teste(&base, base.join("k.sock"));
        let app = amb.app.clone().unwrap();
        let ler = || -> serde_json::Value { serde_json::from_slice(&std::fs::read(app.join("names.json")).unwrap()).unwrap() };
        assert_eq!(trocar_nome_do_workspace_no_app(&amb, "api", Some("API")), Some(None));
        assert_eq!(ler(), serde_json::json!({ "workspaces": { "api": "API" } }));
        std::fs::write(
            app.join("names.json"),
            r#"{"daemonStart": 5.0, "tabs": {"w\u001f9": "outra"}, "workspaces": {"w": "Projeto"}}"#,
        )
        .unwrap();
        assert_eq!(trocar_nome_do_workspace_no_app(&amb, "w", Some("Clínica")), Some(Some("Projeto".into())));
        assert_eq!(
            ler(),
            serde_json::json!({ "daemonStart": 5.0, "tabs": { "w\u{1f}9": "outra" }, "workspaces": { "w": "Clínica" } })
        );
        assert_eq!(trocar_nome_do_workspace_no_app(&amb, "w", None), Some(Some("Clínica".into())));
        assert_eq!(ler()["workspaces"], serde_json::json!({}));
        assert_eq!(ler()["tabs"], serde_json::json!({ "w\u{1f}9": "outra" }));
        let _ = std::fs::remove_dir_all(&base);
    }
}
