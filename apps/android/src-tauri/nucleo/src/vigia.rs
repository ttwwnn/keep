//! What the tabs of a computer are doing, as `keep ls --json` there tells it. On Android only what the person alone
//! can answer and the link or file they asked for are notification-worthy, and only the general tab tells either (or
//! any tab of a workspace with none): the rest goes to the workspace's general tab, there.

use std::collections::{HashMap, HashSet};
use std::io::Cursor;
use std::time::{Duration, Instant};

use keep_proto::comando_remoto;
use russh::ChannelMsg;
use serde::Deserialize;

use crate::Erro;
use crate::conexao::{Conexao, ESPERA_PONTE};
use crate::envio::{abre_canal, executa};

/// The most of `keep ls --json` that is read: a few hundred tabs take a few hundred KB.
const LISTA_MAX: usize = 8 << 20;

/// The same news about the same tab once in a while: a turn read as over, at work and over again within moments is
/// the screen read mid-redraw, not three turns.
pub const SILENCIO: Duration = Duration::from_secs(20);

/// How long a wait stands before it is told: one answered there sooner (by the Jev, by the general tab, by the Keep
/// itself as a conversation comes back) never needed the person.
pub const PRAZO_DA_ESPERA: Duration = Duration::from_secs(90);

/// A tab as `keep ls --json` there tells it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AbaVista {
    pub workspace: String,
    pub aba: u32,
    /// What the app there calls it: the name given to it, else its title.
    #[serde(default)]
    pub nome: String,
    #[serde(default)]
    pub titulo: String,
    /// The tab this one is a pane of.
    #[serde(default)]
    pub painel_de: Option<u32>,
    /// Which side of `painel_de` it was split off: `direita` or `abaixo`; none from an older `keep`.
    #[serde(default)]
    pub direcao: Option<String>,
    /// `running` (a command in front of the shell), `idle` or `exited`.
    pub estado: String,
    #[serde(default)]
    pub pasta: String,
    #[serde(default)]
    pub comando: String,
    #[serde(default)]
    pub clientes: u32,
    #[serde(default)]
    pub codigo_de_saida: Option<i32>,
    /// What it said about itself (`keep estado`).
    #[serde(default)]
    pub estado_da_aba: Option<Dito>,
    /// The Claude or Codex in it, and where its turn stands.
    #[serde(default)]
    pub ia: Option<Ia>,
    /// A pane floating over its tab, or put away as a capsule; none in the split.
    #[serde(default)]
    pub flutua: Option<Flutua>,
    /// The person paused it (`keep pausar`): nothing runs in it, and nothing it shows is news.
    #[serde(default)]
    pub pausada: Option<Pausada>,
}

/// A pause, as `keep ls --json` tells it: by the tab's own button (`aba`) or by its workspace's (`workspace`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Pausada {
    pub por: String,
}

/// A pane over its tab (`keep ls --json`, `flutua`): shown or put away, and where, in ten-thousandths of the tab.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Flutua {
    /// `mostrado` or `guardado`.
    pub modo: String,
    pub x: u16,
    pub y: u16,
    pub largura: u16,
    pub altura: u16,
}

/// What a tab said about itself (`keep estado`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Dito {
    /// `parado`, `trabalhando`, `bloqueado` or `concluido`.
    pub nivel: String,
    #[serde(default)]
    pub texto: String,
    #[serde(default)]
    pub desde_ms: u64,
}

/// The AI in a tab.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Ia {
    /// `claude` or `codex`.
    pub programa: String,
    /// `trabalhando`, `esperando`, `parado` or `desconhecido`.
    pub estado: String,
    /// The work its turn left running, as the Claude there counts it (`1 shell`, `2 monitors`): `trabalhando`, but
    /// not its turn. Absent from a `keep` of before it.
    #[serde(default, rename = "segundoPlano")]
    pub segundo_plano: Vec<String>,
    /// The Claude's permission mode while its turn runs, as the Mac reads it off its box (`plan`, `acceptEdits`,
    /// `bypass` or `auto`): the colour of its turn. Absent in the manual mode and from a `keep` of before it.
    #[serde(default)]
    pub modo: Option<String>,
}

impl AbaVista {
    pub fn ocupada(&self) -> bool {
        self.estado == "running"
    }

    pub fn acabou(&self) -> bool {
        self.estado == "exited"
    }

    /// What a list or a notification calls it.
    pub fn rotulo(&self) -> String {
        [&self.nome, &self.titulo, &self.comando]
            .into_iter()
            .map(|s| s.trim())
            .find(|s| !s.is_empty())
            .map_or_else(|| format!("aba {}", self.aba), str::to_string)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Daemon {
    inicio_ms: u64,
}

/// A workspace and the name the app there shows for it (`keep ls --json`, `workspaces`; 0.3.188), in the order of the
/// app's sidebar there (0.3.224).
#[derive(Deserialize)]
struct NomeDoWorkspace {
    workspace: String,
    nome: Option<String>,
}

/// A workspace's general tab (`keep geral`, and `gerais` in a line of `keep ls --json --seguir`).
#[derive(Deserialize)]
struct Geral {
    workspace: String,
    aba: u32,
}

#[derive(Deserialize)]
struct Lista {
    ok: bool,
    #[serde(default)]
    erro: String,
    #[serde(default)]
    mensagem: String,
    /// Absent from a `keep` of before 0.3.188: no names given.
    #[serde(default)]
    workspaces: Vec<NomeDoWorkspace>,
    /// Absent from a `keep` of before 0.3.300: none asked of the phone.
    #[serde(default)]
    senhas: Vec<crate::ia::PedidoDeSenha>,
    #[serde(default)]
    daemon: Option<Daemon>,
    #[serde(default)]
    abas: Vec<AbaVista>,
    /// Only in a line of `keep ls --json --seguir`.
    #[serde(default)]
    gerais: Vec<Geral>,
    /// Whether `workspaces` is in the order of the Mac app's sidebar, which `workspace.mover` changes (0.3.224).
    #[serde(default, rename = "ordemDoApp")]
    ordem_do_app: bool,
}

/// What a line of `keep ls --json --seguir` says: the list, and the general tab of each workspace that has one.
pub type Olhada = (ListaViva, HashMap<String, u32>);

/// `keep ls --json --seguir` running there (since 0.3.244): a line each time what the watching reads changes, and the
/// same again every 4 min while nothing does. The watching holds one for each computer while the notices are on: the
/// computer tells, and the phone sleeps between lines, where it would otherwise have asked every 15 s.
pub struct Seguindo {
    /// Taken by `drop`, to close it.
    canal: Option<russh::Channel<russh::client::Msg>>,
    lido: Vec<u8>,
    /// How the command there ended, once it did: a `keep` of before 0.3.244 refuses `--seguir` at once.
    pub codigo: Option<u32>,
}

impl Seguindo {
    /// The next line, as it comes; none once the stream ended: `codigo` then says whether the command there ended,
    /// else the connection went. A line longer than `LISTA_MAX` ends it too.
    pub async fn proxima(&mut self) -> Option<Vec<u8>> {
        loop {
            while let Some(fim) = self.lido.iter().position(|&b| b == b'\n') {
                let mut linha: Vec<u8> = self.lido.drain(..=fim).collect();
                linha.pop();
                if !linha.iter().all(u8::is_ascii_whitespace) {
                    return Some(linha);
                }
            }
            if self.lido.len() > LISTA_MAX {
                return None;
            }
            match self.canal.as_mut()?.wait().await? {
                ChannelMsg::Data { data } => self.lido.extend_from_slice(&data),
                ChannelMsg::ExitStatus { exit_status } => self.codigo = Some(exit_status),
                ChannelMsg::Close => return None,
                _ => {}
            }
        }
    }
}

impl Drop for Seguindo {
    /// The command there ends with its channel, not with the session: closed here, it stops at once (it would go on
    /// asking its daemon until the session went).
    fn drop(&mut self) {
        if let (Some(canal), Ok(rt)) = (self.canal.take(), tokio::runtime::Handle::try_current()) {
            rt.spawn(async move {
                let _ = canal.close().await;
            });
        }
    }
}

/// A line of `keep ls --json --seguir`, from the computer called `nome`.
pub fn le_seguida(nome: &str, linha: &[u8]) -> Result<Olhada, Erro> {
    le_lista_e_gerais(nome, linha, Some(0))
}

impl Conexao {
    /// The tabs there, in the daemon's order, with what each one's AI is doing: one command there, however many
    /// tabs. Never starts the daemon there.
    pub async fn abas(&self) -> Result<Vec<AbaVista>, Erro> {
        self.lista_viva().await.map(|l| l.abas)
    }

    /// `keep ls --json --seguir` started there, to be read line by line (`Seguindo`). Never starts the daemon there.
    pub async fn segue(&self) -> Result<Seguindo, Erro> {
        let c = self.computador();
        let linha = comando_remoto(c.keep.as_deref().unwrap_or("keep"), &["ls", "--json", "--seguir"]);
        let sessao = self.sessao().await?;
        let aberto = async {
            let canal = abre_canal(&sessao).await?;
            canal.exec(false, linha).await.map_err(|e| Erro::SemRede(e.to_string()))?;
            Ok::<_, Erro>(canal)
        };
        match tokio::time::timeout(ESPERA_PONTE, aberto).await {
            Ok(canal) => Ok(Seguindo { canal: Some(canal?), lido: Vec::new(), codigo: None }),
            Err(_) => {
                self.esquece(&sessao).await;
                Err(Erro::SemRede(format!("{} parou de responder", c.nome)))
            }
        }
    }

    /// `abas`, with the names the app there shows for its workspaces and when its daemon started.
    pub async fn lista_viva(&self) -> Result<ListaViva, Erro> {
        let c = self.computador();
        let linha = comando_remoto(c.keep.as_deref().unwrap_or("keep"), &["ls", "--json"]);
        let sessao = self.sessao().await?;
        let lido = tokio::time::timeout(ESPERA_PONTE, executa(&sessao, &linha, None::<Cursor<Vec<u8>>>, None, LISTA_MAX));
        let feito = match lido.await {
            Ok(feito) => feito?,
            Err(_) => {
                self.esquece(&sessao).await;
                return Err(Erro::SemRede(format!("{} parou de responder", c.nome)));
            }
        };
        le_lista(&c.nome, &feito.saida, feito.codigo)
    }

    /// The authoritative general-tab roots. An older host still supplies its ordinary tab list.
    pub async fn gerais(&self) -> HashMap<String, u32> {
        #[derive(Deserialize)]
        struct Gerais {
            abas: Vec<Geral>,
        }
        let c = self.computador();
        let linha = comando_remoto(c.keep.as_deref().unwrap_or("keep"), &["geral"]);
        let consulta = async {
            let sessao = self.sessao().await.ok()?;
            let feito = executa(&sessao, &linha, None::<Cursor<Vec<u8>>>, None, LISTA_MAX).await.ok()?;
            if feito.codigo != Some(0) {
                return None;
            }
            let lido: Gerais = serde_json::from_slice(&feito.saida).ok()?;
            Some(lido.abas.into_iter().filter(|g| g.aba != 0).map(|g| (g.workspace, g.aba)).collect())
        };
        tokio::time::timeout(ESPERA_PONTE, consulta).await.ok().flatten().unwrap_or_default()
    }
}

/// What a computer's `keep ls --json` says.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ListaViva {
    /// The tabs and panes, in the daemon's order.
    pub abas: Vec<AbaVista>,
    /// The names the app there shows for its workspaces, by the workspace's own (0.3.188).
    pub nomes: HashMap<String, String>,
    /// The workspaces in the order of the app's sidebar there, the one the memory's queue opens by (the daemon's
    /// before 0.3.224, and none before 0.3.188).
    pub ordem: Vec<String>,
    /// Whether that is the Mac app's order, which `workspace.mover` changes: where it is not, it cannot be changed.
    pub ordem_do_app: bool,
    /// When the daemon there started, in milliseconds: its tab numbers are its own, and start over with another.
    pub inicio_ms: u64,
    /// The uses of a kept password waiting on the person there, oldest first.
    pub senhas: Vec<crate::ia::PedidoDeSenha>,
}

/// What `keep ls --json` wrote, ending with `codigo`.
fn le_lista(nome: &str, saida: &[u8], codigo: Option<u32>) -> Result<ListaViva, Erro> {
    le_lista_e_gerais(nome, saida, codigo).map(|(lista, _)| lista)
}

/// `le_lista`, with the general tabs a line of `keep ls --json --seguir` says.
fn le_lista_e_gerais(nome: &str, saida: &[u8], codigo: Option<u32>) -> Result<Olhada, Erro> {
    match codigo {
        // 127 where there is none; 126 where there is one that does not run there.
        Some(126 | 127) => return Err(Erro::Ponte(format!("não achei o Keep em {nome}: instale-o lá e pareie de novo"))),
        None => return Err(Erro::SemRede(format!("a conexão com {nome} caiu"))),
        Some(_) => {}
    }
    let lista: Lista = serde_json::from_slice(saida)
        .map_err(|_| Erro::Outro(format!("o Keep de {nome} respondeu o que este app não lê: atualize os dois")))?;
    match lista {
        Lista { ok: true, abas, workspaces, daemon, gerais, ordem_do_app, senhas, .. } => {
            let ordem = workspaces.iter().map(|w| w.workspace.clone()).collect();
            let nomes = workspaces.into_iter().filter_map(|w| Some((w.workspace, w.nome.filter(|n| !n.trim().is_empty())?))).collect();
            let gerais = gerais.into_iter().filter(|g| g.aba != 0).map(|g| (g.workspace, g.aba)).collect();
            Ok((ListaViva { abas, nomes, ordem, ordem_do_app, inicio_ms: daemon.map_or(0, |d| d.inicio_ms), senhas }, gerais))
        }
        Lista { erro, .. } if erro == "sem-keepd" => Err(Erro::Ponte(format!("o Keep não está rodando em {nome}"))),
        Lista { mensagem, .. } => Err(Erro::Keepd(mensagem)),
    }
}

// ------------------------------------------------------------------------------------------------ the news

/// What happened in a tab: never what it says, only what kind of thing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Novidade {
    /// A Claude or Codex question, permission or dialog waits on the person, or the tab said it is blocked, for
    /// `PRAZO_DA_ESPERA`: in the general tab, or in a workspace with none (the general tab answers the others' there).
    EsperaVoce,
    /// The tab said it is done with a link or a file in what it said (`keep estado "<link>" --nivel concluido`): the
    /// general tab, or one of a workspace with none (the others' files go to the general tab, which hands the person
    /// what they asked for).
    Entregou,
}

impl Novidade {
    /// The Android notification's text.
    pub fn texto(self) -> &'static str {
        match self {
            Novidade::EsperaVoce => "Espera você.",
            Novidade::Entregou => "Entregou o que você pediu.",
        }
    }
}

/// News to notify: which tab, what it is called, and what kind of thing happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aviso {
    pub workspace: String,
    pub aba: u32,
    pub nome: String,
    pub novidade: Novidade,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Espera {
    Dialogo,
    Declarada(u64),
}

/// A wait the phone may be told of: since when it stands, and whether it was told, or needs no telling.
#[derive(Debug, Clone, Copy)]
struct Esperando {
    espera: Espera,
    desde: Instant,
    contada: bool,
}

type Chave = (String, u32);

/// The news in a computer's tabs from one look to the next. The first look tells nothing: the watching has just
/// started, and what was already so is no news.
#[derive(Default)]
pub struct Vigia {
    leu: bool,
    esperas: HashMap<Chave, Esperando>,
    /// The last delivery confirmed by each observed tab. Idle alone is not a successful finish.
    entregas: HashMap<Chave, Option<u64>>,
    /// The last news told of each tab, and when.
    contadas: HashMap<Chave, (Novidade, Instant)>,
    /// The tabs whose "Espera você." is on the phone.
    esperas_avisadas: HashSet<Chave>,
    /// The uses of a password waiting there at the last look, by id.
    senhas: HashSet<String>,
}

impl Vigia {
    /// The uses of a password asked since the last look (the first look tells those already waiting: each is still
    /// to be answered), and the ids of those no longer waiting, answered here or there or out of time: each told once,
    /// and its notification taken away once it goes.
    pub fn senhas(&mut self, atuais: &[crate::ia::PedidoDeSenha]) -> (Vec<crate::ia::PedidoDeSenha>, Vec<String>) {
        let agora: HashSet<String> = atuais.iter().map(|p| p.id.clone()).collect();
        let mut idos: Vec<String> = self.senhas.difference(&agora).cloned().collect();
        idos.sort();
        let novos = atuais.iter().filter(|p| !self.senhas.contains(&p.id)).cloned().collect();
        self.senhas = agora;
        (novos, idos)
    }

    /// The tabs told as waiting that no longer wait at the last look (answered there, or gone): each told once, for
    /// its notification to be taken away.
    pub fn respondidas(&mut self) -> Vec<(String, u32)> {
        let esperas = &self.esperas;
        let (ficam, idas) = self.esperas_avisadas.drain().partition(|c| esperas.contains_key(c));
        self.esperas_avisadas = ficam;
        idas.into_iter().collect()
    }

    /// How long until a wait of the last look has stood long enough to be told; none waiting for that. The computer
    /// says nothing while nothing changes there: whoever looks must look again by then.
    pub fn falta(&self, agora: Instant) -> Option<Duration> {
        self.esperas.values().filter(|e| !e.contada).map(|e| PRAZO_DA_ESPERA.saturating_sub(agora.duration_since(e.desde))).min()
    }

    /// The news since the last look, in the tabs' order. `vendo` is the tab on the screen while the app is in front:
    /// news of it is no news.
    pub fn olha(
        &mut self,
        abas: &[AbaVista],
        gerais: &HashMap<String, u32>,
        agora: Instant,
        vendo: Option<(&str, u32)>,
    ) -> Vec<Aviso> {
        let chave = |a: &AbaVista| (a.workspace.clone(), a.aba);
        let e_geral = |a: &AbaVista| a.painel_de.is_none() && gerais.get(&a.workspace) == Some(&a.aba);
        let com_geral: HashSet<&str> = abas.iter().filter(|a| e_geral(a)).map(|a| a.workspace.as_str()).collect();
        let mut esperas = HashMap::new();
        let mut entregas = HashMap::new();
        let mut avisos = Vec::new();
        self.contadas.retain(|c, _| abas.iter().any(|a| a.workspace == c.0 && a.aba == c.1));
        for a in abas {
            let c = chave(a);
            let dita = a.estado_da_aba.as_ref();
            let turno = turno_de(a);
            // The workspace's general tab answers for the others, and hands the person what they asked for.
            let toca = e_geral(a) || !com_geral.contains(a.workspace.as_str());
            let antes = self.esperas.get(&c).copied();
            let espera = if a.acabou() || a.pausada.is_some() {
                None
            } else if let Some(d) = dita.filter(|d| d.nivel == "bloqueado") {
                Some(Espera::Declarada(d.desde_ms))
            } else {
                match turno {
                    Some("esperando") => Some(Espera::Dialogo),
                    Some("desconhecido") if antes.is_some_and(|e| e.espera == Espera::Dialogo) => Some(Espera::Dialogo),
                    _ => None,
                }
            };
            let mut noticia = None;
            if let Some(espera) = espera.filter(|_| toca) {
                let mut e = antes.filter(|e| e.espera == espera).unwrap_or(Esperando { espera, desde: agora, contada: !self.leu });
                // Seen on the phone's screen, it needs no telling later.
                e.contada |= vendo == Some((c.0.as_str(), c.1));
                if !e.contada && agora.duration_since(e.desde) >= PRAZO_DA_ESPERA {
                    e.contada = true;
                    noticia = Some(Novidade::EsperaVoce);
                }
                esperas.insert(c.clone(), e);
            }
            let ja_entregue = self.entregas.get(&c);
            let entregou = dita.filter(|d| d.nivel == "concluido" && entrega(&d.texto))
                .filter(|_| espera.is_none() && turno != Some("trabalhando"))
                .filter(|_| !a.acabou() || a.codigo_de_saida.is_none_or(|codigo| codigo == 0))
                .map(|d| d.desde_ms);
            if toca && entregou.is_some() && ja_entregue.is_some_and(|antes| *antes != entregou) {
                noticia = Some(Novidade::Entregou);
            }
            entregas.insert(c.clone(), entregou.or(ja_entregue.copied().flatten()));
            let Some(novidade) = noticia else { continue };
            if vendo == Some((c.0.as_str(), c.1)) {
                continue;
            }
            if let Some((ultima, quando)) = self.contadas.get(&c) {
                if *ultima == novidade && agora.duration_since(*quando) < SILENCIO {
                    continue;
                }
            }
            self.contadas.insert(c.clone(), (novidade, agora));
            // One notification per tab: a delivery takes the wait's place, and stays.
            if novidade == Novidade::EsperaVoce {
                self.esperas_avisadas.insert(c.clone());
            } else {
                self.esperas_avisadas.remove(&c);
            }
            avisos.push(Aviso { nome: a.rotulo(), workspace: c.0, aba: c.1, novidade });
        }
        self.leu = true;
        self.esperas = esperas;
        self.entregas = entregas;
        avisos
    }
}

fn turno_de(a: &AbaVista) -> Option<&str> {
    a.ia.as_ref()
        .filter(|ia| matches!(ia.programa.as_str(), "claude" | "codex"))
        .map(|ia| ia.estado.as_str())
}

/// A link or a file in what a tab said: `https://…`, `/caminho`, `~/caminho` or `C:\caminho`.
fn entrega(texto: &str) -> bool {
    texto.split_whitespace()
        .map(|p| p.trim_start_matches(['«', '"', '\'', '(', '`', '<']))
        .any(|p| p.contains("://") || (p.starts_with('/') && p.len() > 1) || p.starts_with("~/") || p.get(1..3) == Some(":\\"))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn aba(id: u32, estado: &str) -> AbaVista {
        AbaVista {
            workspace: "w".into(),
            aba: id,
            nome: format!("nome {id}"),
            titulo: String::new(),
            painel_de: None,
            direcao: None,
            estado: estado.into(),
            pasta: String::new(),
            comando: String::new(),
            clientes: 0,
            codigo_de_saida: None,
            estado_da_aba: None,
            ia: None,
            flutua: None,
            pausada: None,
        }
    }

    fn com_ia(id: u32, estado: &str) -> AbaVista {
        AbaVista { ia: Some(Ia { programa: "claude".into(), estado: estado.into(), ..Ia::default() }), ..aba(id, "running") }
    }

    fn disse(id: u32, nivel: &str, desde_ms: u64) -> AbaVista {
        disse_com(id, nivel, "x", desde_ms)
    }

    fn disse_com(id: u32, nivel: &str, texto: &str, desde_ms: u64) -> AbaVista {
        AbaVista { estado_da_aba: Some(Dito { nivel: nivel.into(), texto: texto.into(), desde_ms }), ..aba(id, "idle") }
    }

    fn em(base: Instant, segundos: u64) -> Instant {
        base + Duration::from_secs(segundos)
    }

    fn novidades(avisos: Vec<Aviso>) -> Vec<(u32, Novidade)> {
        avisos.into_iter().map(|a| (a.aba, a.novidade)).collect()
    }

    #[test]
    fn fins_comuns_erros_e_progresso_nao_avisam() {
        let t = Instant::now();
        let mut v = Vigia::default();
        let sem_geral = HashMap::new();
        v.olha(&[com_ia(1, "trabalhando"), aba(2, "running"), aba(3, "idle"), aba(4, "running")],
            &sem_geral, t, None);
        let erro = AbaVista { codigo_de_saida: Some(1), ..aba(4, "exited") };
        assert!(v.olha(
            &[com_ia(1, "parado"), aba(2, "idle"), disse(3, "concluido", 99), erro],
            &sem_geral, em(t, 35), None,
        ).is_empty());
        assert!(v.olha(&[disse(3, "trabalhando", 100), com_ia(1, "desconhecido")],
            &sem_geral, em(t, 50), None).is_empty());
        assert!(v.olha(&[disse(3, "parado", 101), com_ia(1, "trabalhando")],
            &sem_geral, em(t, 65), None).is_empty());
    }

    #[test]
    fn pergunta_do_claude_e_autorizacao_do_codex_avisam() {
        let t = Instant::now();
        let mut v = Vigia::default();
        let sem_geral = HashMap::new();
        let codex = |estado: &str| AbaVista {
            ia: Some(Ia { programa: "codex".into(), estado: estado.into(), ..Ia::default() }),
            ..aba(2, "running")
        };
        v.olha(&[com_ia(1, "trabalhando"), codex("trabalhando")], &sem_geral, t, None);
        assert!(v.olha(&[com_ia(1, "esperando"), codex("esperando")], &sem_geral, em(t, 15), None).is_empty());
        let avisos = v.olha(&[com_ia(1, "desconhecido"), codex("esperando")], &sem_geral, em(t, 105), None);
        assert_eq!(novidades(avisos), [(1, Novidade::EsperaVoce), (2, Novidade::EsperaVoce)]);
        assert!(v.olha(&[com_ia(1, "desconhecido"), codex("esperando")], &sem_geral, em(t, 200), None).is_empty());
        assert!(v.olha(&[com_ia(1, "esperando"), codex("esperando")], &sem_geral, em(t, 300), None).is_empty());
    }

    #[test]
    fn a_espera_respondida_antes_do_prazo_nao_avisa_e_a_que_fica_avisa_uma_vez() {
        let t = Instant::now();
        let mut v = Vigia::default();
        let gerais = HashMap::from([("w".to_string(), 1)]);
        v.olha(&[com_ia(1, "trabalhando")], &gerais, t, None);
        assert_eq!(v.falta(t), None);
        // Answered there within the time: never told, and nothing left to look at again.
        assert!(v.olha(&[com_ia(1, "esperando")], &gerais, em(t, 10), None).is_empty());
        assert_eq!(v.falta(em(t, 40)), Some(PRAZO_DA_ESPERA - Duration::from_secs(30)));
        assert!(v.olha(&[com_ia(1, "trabalhando")], &gerais, em(t, 99), None).is_empty());
        assert_eq!(v.falta(em(t, 99)), None);
        // Another one counts from its own start, and is told once.
        assert!(v.olha(&[com_ia(1, "esperando")], &gerais, em(t, 110), None).is_empty());
        assert!(v.olha(&[com_ia(1, "esperando")], &gerais, em(t, 199), None).is_empty());
        assert_eq!(novidades(v.olha(&[com_ia(1, "esperando")], &gerais, em(t, 200), None)), [(1, Novidade::EsperaVoce)]);
        assert_eq!(v.falta(em(t, 200)), None);
        assert!(v.olha(&[com_ia(1, "esperando")], &gerais, em(t, 400), None).is_empty());
    }

    #[test]
    fn o_aviso_da_espera_sai_quando_ela_acaba_e_o_da_entrega_fica() {
        let t = Instant::now();
        let mut v = Vigia::default();
        let sem_geral = HashMap::new();
        let w = |id| ("w".to_string(), id);
        v.olha(&[com_ia(1, "trabalhando"), com_ia(2, "trabalhando")], &sem_geral, t, None);
        let esperam = [com_ia(1, "esperando"), com_ia(2, "esperando")];
        v.olha(&esperam, &sem_geral, em(t, 10), None);
        assert_eq!(v.olha(&esperam, &sem_geral, em(t, 100), None).len(), 2);
        assert_eq!(v.respondidas(), []);
        // Answered there: its notification goes, once. The other, done with a link, says so in the same one.
        let entregue = disse_com(2, "concluido", "https://example.com/pr/1", 300);
        assert_eq!(novidades(v.olha(&[com_ia(1, "trabalhando"), entregue], &sem_geral, em(t, 130), None)), [(2, Novidade::Entregou)]);
        assert_eq!(v.respondidas(), [w(1)]);
        assert_eq!(v.respondidas(), []);
    }

    #[test]
    fn pendencia_declarada_avisa_uma_vez_sem_revelar_o_texto() {
        let t = Instant::now();
        let mut v = Vigia::default();
        let sem_geral = HashMap::new();
        v.olha(&[aba(1, "idle")], &sem_geral, t, None);
        let bloqueada = disse(1, "bloqueado", 50);
        assert!(v.olha(&[bloqueada.clone()], &sem_geral, em(t, 10), None).is_empty());
        let avisos = v.olha(&[bloqueada.clone()], &sem_geral, em(t, 100), None);
        assert_eq!(avisos, [Aviso {
            workspace: "w".into(), aba: 1, nome: "nome 1".into(), novidade: Novidade::EsperaVoce,
        }]);
        assert!(v.olha(&[bloqueada], &sem_geral, em(t, 200), None).is_empty());
        assert!(v.olha(&[disse(1, "bloqueado", 150)], &sem_geral, em(t, 210), None).is_empty());
        assert_eq!(novidades(v.olha(&[disse(1, "bloqueado", 150)], &sem_geral, em(t, 300), None)),
            [(1, Novidade::EsperaVoce)]);
    }

    #[test]
    fn so_a_geral_ou_o_workspace_sem_geral_avisam_que_esperam_voce() {
        let t = Instant::now();
        let mut v = Vigia::default();
        let gerais = HashMap::from([("w".to_string(), 7)]);
        let outro = |id, estado: &str| AbaVista { workspace: "outro".into(), ..com_ia(id, estado) };
        v.olha(&[com_ia(1, "trabalhando"), com_ia(7, "trabalhando"), outro(2, "trabalhando")], &gerais, t, None);
        // The general tab answers the others' questions and blocks: only its own, and those of a workspace with none,
        // reach the phone.
        let esperam = [com_ia(1, "esperando"), com_ia(7, "esperando"), outro(2, "esperando")];
        assert!(v.olha(&esperam, &gerais, em(t, 15), None).is_empty());
        assert_eq!(novidades(v.olha(&esperam, &gerais, em(t, 105), None)), [(7, Novidade::EsperaVoce), (2, Novidade::EsperaVoce)]);
        let bloqueada = disse(1, "bloqueado", 50);
        assert!(v.olha(&[bloqueada.clone(), com_ia(7, "esperando"), outro(2, "esperando")], &gerais, em(t, 200), None).is_empty());
        // The general tab gone, no one there answers the others: told once it stays gone, not while another takes over.
        assert!(v.olha(&[bloqueada.clone()], &gerais, em(t, 300), None).is_empty());
        assert_eq!(novidades(v.olha(&[bloqueada], &gerais, em(t, 390), None)), [(1, Novidade::EsperaVoce)]);
    }

    #[test]
    fn o_fim_so_avisa_quando_entrega_um_link_ou_um_arquivo() {
        let t = Instant::now();
        let mut v = Vigia::default();
        let gerais = HashMap::from([("w".to_string(), 7)]);
        v.olha(&[com_ia(1, "trabalhando"), com_ia(7, "trabalhando")], &gerais, t, None);
        // A tab's end and the general tab's plain completion are news for the general tab, not for the phone.
        let geral = disse_com(7, "concluido", "Workspace concluído", 100);
        assert!(v.olha(&[com_ia(1, "parado"), geral.clone()], &gerais, em(t, 15), None).is_empty());
        // Said mid-turn, the delivery waits for the turn's end, where the link is.
        let no_turno = AbaVista { ia: com_ia(7, "trabalhando").ia, ..disse_com(7, "concluido", "«/tmp/relatorio.pdf»", 200) };
        assert!(v.olha(&[com_ia(1, "parado"), no_turno], &gerais, em(t, 30), None).is_empty());
        let entregue = disse_com(7, "concluido", "«/tmp/relatorio.pdf»", 200);
        assert_eq!(v.olha(&[com_ia(1, "parado"), entregue.clone()], &gerais, em(t, 45), None), [Aviso {
            workspace: "w".into(), aba: 7, nome: "nome 7".into(), novidade: Novidade::Entregou,
        }]);
        assert!(v.olha(&[com_ia(1, "parado"), entregue], &gerais, em(t, 60), None).is_empty());
        let link = disse_com(7, "concluido", "https://example.com/pr/1", 300);
        assert_eq!(novidades(v.olha(&[com_ia(1, "parado"), link], &gerais, em(t, 75), None)), [(7, Novidade::Entregou)]);
    }

    #[test]
    fn o_arquivo_de_uma_aba_comum_vai_a_geral_e_nao_ao_celular() {
        let t = Instant::now();
        let mut v = Vigia::default();
        let gerais = HashMap::from([("w".to_string(), 7)]);
        let outro = |id, ms| AbaVista { workspace: "outro".into(), ..disse_com(id, "concluido", "/tmp/a.md", ms) };
        v.olha(&[com_ia(1, "trabalhando"), com_ia(7, "parado"), outro(2, 10)], &gerais, t, None);
        // A report one tab leaves for the general tab, said again and again; the same in a workspace with no general
        // tab, where no one else hands it over.
        let relatorio = |ms| disse_com(1, "concluido", "/tmp/abas/resultado.md", ms);
        let avisos = v.olha(&[relatorio(100), com_ia(7, "parado"), outro(2, 100)], &gerais, em(t, 30), None);
        assert_eq!(avisos.iter().map(|a| (a.workspace.as_str(), a.aba, a.novidade)).collect::<Vec<_>>(), [("outro", 2, Novidade::Entregou)]);
        assert!(v.olha(&[relatorio(200), com_ia(7, "parado"), outro(2, 100)], &gerais, em(t, 60), None).is_empty());
        // The general tab gone: what was said before is no news.
        assert!(v.olha(&[relatorio(200), outro(2, 100)], &gerais, em(t, 90), None).is_empty());
    }

    #[test]
    fn o_que_e_link_ou_arquivo() {
        for sim in ["https://example.com/a", "em «/tmp/a.pdf»", "~/Downloads/b.apk", "C:\\Users\\a\\b.txt", "(file:///x)"] {
            assert!(entrega(sim), "{sim}");
        }
        for nao in ["Workspace concluído", "PR #3: 1/2 abas", "e / ou", "x"] {
            assert!(!entrega(nao), "{nao}");
        }
    }

    #[test]
    fn geral_ociosa_ou_que_saiu_com_erro_nao_entrega() {
        let t = Instant::now();
        let mut v = Vigia::default();
        let gerais = HashMap::from([("w".to_string(), 7)]);
        assert!(v.olha(&[com_ia(7, "trabalhando")], &gerais, t, None).is_empty());
        assert!(v.olha(&[com_ia(7, "parado")], &gerais, em(t, 15), None).is_empty());
        let saiu = AbaVista { estado: "exited".into(), codigo_de_saida: Some(1), ..disse_com(7, "concluido", "/tmp/a", 100) };
        assert!(v.olha(&[saiu], &gerais, em(t, 30), None).is_empty());
    }

    #[test]
    fn nao_repete_ao_ligar_os_avisos_nem_avisa_da_aba_na_tela() {
        let t = Instant::now();
        let mut v = Vigia::default();
        let gerais = HashMap::from([("w".to_string(), 1)]);
        let fim = disse_com(7, "concluido", "/tmp/a.pdf", 90);
        assert!(v.olha(&[com_ia(1, "esperando"), fim.clone()], &gerais, t, None).is_empty());
        assert!(v.olha(&[com_ia(1, "trabalhando"), fim.clone()], &gerais, em(t, 20), None).is_empty());
        assert!(v.olha(&[com_ia(1, "esperando"), fim.clone()], &gerais, em(t, 35), Some(("w", 1))).is_empty());
        assert!(v.olha(&[com_ia(1, "esperando"), fim], &gerais, em(t, 160), None).is_empty());
    }

    #[test]
    fn o_rotulo() {
        assert_eq!(aba(1, "idle").rotulo(), "nome 1");
        assert_eq!(AbaVista { nome: " ".into(), titulo: "vim".into(), ..aba(1, "idle") }.rotulo(), "vim");
        assert_eq!(AbaVista { nome: String::new(), comando: "zsh".into(), ..aba(1, "idle") }.rotulo(), "zsh");
        assert_eq!(AbaVista { nome: String::new(), ..aba(7, "idle") }.rotulo(), "aba 7");
    }

    #[test]
    fn a_linha_seguida_traz_as_abas_gerais() {
        let linha = br#"{"ok":true,"daemon":{"pid":7,"inicioMs":1},"workspaces":[],
            "abas":[{"workspace":"w","aba":1,"estado":"idle"}],"gerais":[{"workspace":"w","aba":1},{"workspace":"x","aba":0}]}"#;
        let (lista, gerais) = le_seguida("mac", linha).unwrap();
        assert_eq!((lista.abas.len(), lista.inicio_ms), (1, 1));
        // `aba` 0: kept from another daemon, waiting for its conversation; no tab of this one.
        assert_eq!(gerais, HashMap::from([("w".to_string(), 1)]));
        // The daemon not running there: no list, and the stream goes on.
        assert!(matches!(le_seguida("mac", br#"{"ok":false,"erro":"sem-keepd","mensagem":"x"}"#), Err(Erro::Ponte(_))));
        // `keep ls --json`, without them: none.
        assert!(le_lista_e_gerais("mac", br#"{"ok":true,"abas":[]}"#, Some(0)).unwrap().1.is_empty());
    }

    #[test]
    fn o_trabalho_que_o_turno_deixou_vem_no_ia() {
        // As `keep ls --json` writes it since 0.3.243: the turn over, with a shell and a monitor it left.
        let ia: Ia = serde_json::from_str(r#"{"programa":"claude","estado":"trabalhando","segundoPlano":["1 shell","1 monitor"]}"#)
            .unwrap();
        assert_eq!(ia.segundo_plano, ["1 shell", "1 monitor"]);
        assert_eq!(ia.modo, None);
        let ia: Ia = serde_json::from_str(r#"{"programa":"claude","estado":"trabalhando","modo":"bypass"}"#).unwrap();
        assert_eq!(ia.modo.as_deref(), Some("bypass"));
    }

    #[test]
    fn cada_pedido_de_senha_avisa_uma_vez_e_some_quando_respondido_la_ou_aqui() {
        // As `keep ls --json --seguir` writes it since 0.3.300: a use of a password waiting on the person.
        let linha = br#"{"ok":true,"abas":[],"senhas":[{"id":"a1","workspace":"w","aba":3,"senha":"teste-1","comando":"ls -l"}]}"#;
        let (lista, _) = le_seguida("mac", linha).unwrap();
        let a1 = crate::ia::PedidoDeSenha {
            id: "a1".into(), workspace: Some("w".into()), aba: Some(3), senha: "teste-1".into(), comando: "ls -l".into(),
        };
        assert_eq!(lista.senhas, [a1.clone()]);
        let fora = crate::ia::PedidoDeSenha { id: "b2".into(), workspace: None, aba: None, ..a1.clone() };
        let mut v = Vigia::default();
        assert_eq!(v.senhas(&lista.senhas), (vec![a1.clone()], vec![]), "o primeiro olhar já avisa");
        assert_eq!(v.senhas(&[a1.clone(), fora.clone()]), (vec![fora.clone()], vec![]), "uma vez cada");
        assert_eq!(v.senhas(&[fora]), (vec![], vec!["a1".to_string()]), "respondido, a notificação sai");
        assert_eq!(v.senhas(&[]), (vec![], vec!["b2".to_string()]));
    }

    #[test]
    fn a_lista_de_la() {
        // As `keep ls --json` writes it (0.3.156), a field this app does not read included.
        let saida = r#"{"ok":true,"daemon":{"pid":7,"inicioMs":1},"abas":[
            {"workspace":"w","aba":1,"nome":"Revisão","titulo":"claude","painelDe":null,"flutua":null,
             "tamanho":{"colunas":80,"linhas":24},"estado":"running","pasta":"/p","comando":"claude","clientes":1,
             "estadoDaAba":{"nivel":"bloqueado","texto":"aprovar","desdeMs":5},
             "ia":{"programa":"claude","estado":"esperando"},"codigoDeSaida":null,"saidas":3},
            {"workspace":"w","aba":2,"nome":"","titulo":"","painelDe":1,"estado":"idle","pasta":"","comando":"zsh",
             "clientes":0,"estadoDaAba":null,"ia":null,"saidas":0}]}"#;
        let ListaViva { abas, nomes, ordem, ordem_do_app, inicio_ms, .. } = le_lista("mac", saida.as_bytes(), Some(0)).unwrap();
        assert!(nomes.is_empty(), "a keep of before 0.3.188 names no workspace");
        assert!(ordem.is_empty() && !ordem_do_app, "nor gives their order");
        assert_eq!(inicio_ms, 1);
        assert_eq!(abas.len(), 2);
        assert_eq!(abas[0].flutua, None);
        assert_eq!(abas[0].nome, "Revisão");
        assert!(abas[0].ocupada() && !abas[0].acabou());
        assert_eq!(abas[0].estado_da_aba, Some(Dito { nivel: "bloqueado".into(), texto: "aprovar".into(), desde_ms: 5 }));
        assert_eq!(abas[0].ia, Some(Ia { programa: "claude".into(), estado: "esperando".into(), ..Ia::default() }));
        assert_eq!(abas[1].painel_de, Some(1));
        assert_eq!(abas[1].rotulo(), "zsh");

        // 0.3.188: the names the app shows for the workspaces, and a pane that floats.
        let com_nomes = r#"{"ok":true,"daemon":{"pid":7,"inicioMs":1},"abas":[
            {"workspace":"w","aba":3,"nome":"","titulo":"zsh","painelDe":1,
             "flutua":{"modo":"guardado","x":1500,"y":1200,"largura":7000,"altura":7200},"estado":"idle"}],
            "workspaces":[{"workspace":"w","nome":"Projeto"},{"workspace":"v","nome":null},{"workspace":"x","nome":" "}]}"#;
        let ListaViva { abas, nomes, ordem, ordem_do_app, .. } = le_lista("mac", com_nomes.as_bytes(), Some(0)).unwrap();
        assert_eq!(nomes, HashMap::from([("w".to_string(), "Projeto".to_string())]));
        assert_eq!((ordem, ordem_do_app), (vec!["w".to_string(), "v".into(), "x".into()], false));
        assert_eq!(
            abas[0].flutua,
            Some(Flutua { modo: "guardado".into(), x: 1500, y: 1200, largura: 7000, altura: 7200 })
        );

        // 0.3.224: the workspaces in the order of the Mac app's sidebar, which the phone can change.
        let do_app = r#"{"ok":true,"daemon":{"pid":7,"inicioMs":1},"abas":[],"ordemDoApp":true,
            "workspaces":[{"workspace":"x","nome":null},{"workspace":"w","nome":"Projeto"}]}"#;
        let ListaViva { ordem, ordem_do_app, .. } = le_lista("mac", do_app.as_bytes(), Some(0)).unwrap();
        assert_eq!((ordem, ordem_do_app), (vec!["x".to_string(), "w".into()], true));

        let sem = r#"{"ok":false,"erro":"sem-keepd","mensagem":"o Keep não está rodando (/tmp/k.sock: ...)"}"#;
        assert_eq!(le_lista("mac", sem.as_bytes(), Some(4)), Err(Erro::Ponte("o Keep não está rodando em mac".into())));
        let outro = br#"{"ok":false,"erro":"keepd","mensagem":"resposta inesperada do Keep"}"#;
        assert_eq!(le_lista("mac", outro, Some(1)), Err(Erro::Keepd("resposta inesperada do Keep".into())));
        assert!(matches!(le_lista("mac", b"", Some(127)), Err(Erro::Ponte(e)) if e.contains("não achei o Keep")));
        assert!(matches!(le_lista("mac", b"w  1  zsh", Some(0)), Err(Erro::Outro(e)) if e.contains("atualize")));
        assert!(matches!(le_lista("mac", b"", None), Err(Erro::SemRede(_))));
    }
}
