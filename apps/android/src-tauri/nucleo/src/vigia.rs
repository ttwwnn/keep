//! What the tabs of a computer are doing, as `keep ls --json` there tells it, and the news in it for the
//! notifications: the rules of the Mac app's (TabEvent and Session.noteCommands in apps/macos), so that the phone
//! tells the same things at the same moments. What an AI is doing is read there, by the `keep` of that computer:
//! from the Claude's own session, else from the tab's screen.

use std::collections::{HashMap, HashSet};
use std::io::Cursor;
use std::time::{Duration, Instant};

use keep_proto::comando_remoto;
use serde::Deserialize;

use crate::Erro;
use crate::conexao::{Conexao, ESPERA_PONTE};
use crate::envio::executa;

/// The most of `keep ls --json` that is read: a few hundred tabs take a few hundred KB.
const LISTA_MAX: usize = 8 << 20;

/// A command is news when it ends after running this long: a shorter one ends while the person still looks.
pub const COMANDO_LONGO: Duration = Duration::from_secs(30);

/// The same news about the same tab once in a while: a turn read as over, at work and over again within moments is
/// the screen read mid-redraw, not three turns.
pub const SILENCIO: Duration = Duration::from_secs(20);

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
    /// `running` (a command in front of the shell), `idle` or `exited`.
    pub estado: String,
    #[serde(default)]
    pub pasta: String,
    #[serde(default)]
    pub comando: String,
    #[serde(default)]
    pub clientes: u32,
    /// What it said about itself (`keep estado`).
    #[serde(default)]
    pub estado_da_aba: Option<Dito>,
    /// The Claude or Codex in it, and where its turn stands.
    #[serde(default)]
    pub ia: Option<Ia>,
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
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Ia {
    /// `claude` or `codex`.
    pub programa: String,
    /// `trabalhando`, `esperando`, `parado` or `desconhecido`.
    pub estado: String,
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
struct Lista {
    ok: bool,
    #[serde(default)]
    erro: String,
    #[serde(default)]
    mensagem: String,
    #[serde(default)]
    abas: Vec<AbaVista>,
}

impl Conexao {
    /// The tabs there, in the daemon's order, with what each one's AI is doing: one command there, however many
    /// tabs. Never starts the daemon there.
    pub async fn abas(&self) -> Result<Vec<AbaVista>, Erro> {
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
        struct Geral {
            workspace: String,
            aba: u32,
        }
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

/// What `keep ls --json` wrote, ending with `codigo`.
fn le_lista(nome: &str, saida: &[u8], codigo: Option<u32>) -> Result<Vec<AbaVista>, Erro> {
    match codigo {
        // 127 where there is none; 126 where there is one that does not run there.
        Some(126 | 127) => return Err(Erro::Ponte(format!("não achei o Keep em {nome}: instale-o lá e pareie de novo"))),
        None => return Err(Erro::SemRede(format!("a conexão com {nome} caiu"))),
        Some(_) => {}
    }
    let lista: Lista = serde_json::from_slice(saida)
        .map_err(|_| Erro::Outro(format!("o Keep de {nome} respondeu o que este app não lê: atualize os dois")))?;
    match lista {
        Lista { ok: true, abas, .. } => Ok(abas),
        Lista { erro, .. } if erro == "sem-keepd" => Err(Erro::Ponte(format!("o Keep não está rodando em {nome}"))),
        Lista { mensagem, .. } => Err(Erro::Keepd(mensagem)),
    }
}

// ------------------------------------------------------------------------------------------------ the news

/// What happened in a tab: never what it says, only what kind of thing (as the Mac's notifications).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Novidade {
    /// A Claude or Codex turn is over.
    TurnoAcabou,
    /// A Claude or Codex question, permission or dialog waits on the person, or the tab said it is blocked.
    EsperaVoce,
    /// A command that ran for a while in front of the shell has finished.
    ComandoAcabou,
    /// The tab said it is done (`keep estado --nivel concluido`).
    Concluido,
}

impl Novidade {
    /// The notification's text: the Mac's.
    pub fn texto(self) -> &'static str {
        match self {
            Novidade::TurnoAcabou => "Terminou o turno.",
            Novidade::EsperaVoce => "Espera você.",
            Novidade::ComandoAcabou => "O comando terminou.",
            Novidade::Concluido => "Concluído.",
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

/// Where a turn stands (the Mac's ClaudeActivity, less the work handed off, which `keep ls` does not tell apart).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Atividade {
    Trabalhando,
    EsperaVoce,
    Acabou,
}

type Chave = (String, u32);

/// The news in a computer's tabs from one look to the next. The first look tells nothing: the watching has just
/// started, and what was already so is no news.
#[derive(Default)]
pub struct Vigia {
    /// Where each tab's AI turn stood at the last look.
    turnos: HashMap<Chave, Atividade>,
    /// What each tab had said about itself, and since when; none before the first look.
    ditos: Option<HashMap<Chave, (Atividade, u64)>>,
    /// The tabs with a command in front of the shell: since when, and whether an AI was seen in it meanwhile.
    comandos: HashMap<Chave, (Instant, bool)>,
    /// The last news told of each tab, and when.
    contadas: HashMap<Chave, (Novidade, Instant)>,
}

impl Vigia {
    /// The news since the last look, in the tabs' order. `vendo` is the tab on the screen while the app is in front:
    /// news of it is no news.
    pub fn olha(&mut self, abas: &[AbaVista], agora: Instant, vendo: Option<(&str, u32)>) -> Vec<Aviso> {
        let chave = |a: &AbaVista| (a.workspace.clone(), a.aba);
        let mut novas: Vec<(Chave, Novidade)> = Vec::new();

        // The turns: over after work, or a question that came up. A tab not seen before tells nothing, and a screen
        // that cannot say leaves what was known standing.
        let mut turnos = HashMap::new();
        for a in abas {
            let Some(ia) = &a.ia else { continue };
            let antes = self.turnos.get(&chave(a)).copied();
            let lida = match ia.estado.as_str() {
                "trabalhando" => Some(Atividade::Trabalhando),
                "esperando" => Some(Atividade::EsperaVoce),
                "parado" => Some(Atividade::Acabou),
                _ => None,
            };
            let Some(agora_) = lida.or(antes) else { continue };
            turnos.insert(chave(a), agora_);
            match (antes, agora_) {
                (Some(Atividade::Trabalhando), Atividade::Acabou) => novas.push((chave(a), Novidade::TurnoAcabou)),
                (Some(antes), Atividade::EsperaVoce) if antes != Atividade::EsperaVoce => {
                    novas.push((chave(a), Novidade::EsperaVoce))
                }
                _ => {}
            }
        }
        self.turnos = turnos;

        // What the tabs said about themselves: done, or waiting on the person, said anew. Said on purpose, so news
        // even with nothing said before it; the time tells a second "done" from the first.
        let ditos: HashMap<Chave, (Atividade, u64)> = abas
            .iter()
            .filter_map(|a| {
                let dito = a.estado_da_aba.as_ref()?;
                let atividade = match dito.nivel.as_str() {
                    "trabalhando" => Atividade::Trabalhando,
                    "bloqueado" => Atividade::EsperaVoce,
                    "concluido" => Atividade::Acabou,
                    _ => return None,
                };
                Some((chave(a), (atividade, dito.desde_ms)))
            })
            .collect();
        let mut disseram = HashSet::new();
        if let Some(antes) = &self.ditos {
            for a in abas {
                let Some(agora_) = ditos.get(&chave(a)) else { continue };
                if antes.get(&chave(a)) == Some(agora_) {
                    continue;
                }
                let novidade = match agora_.0 {
                    Atividade::Acabou => Novidade::Concluido,
                    Atividade::EsperaVoce => Novidade::EsperaVoce,
                    Atividade::Trabalhando => continue,
                };
                disseram.insert(chave(a));
                novas.push((chave(a), novidade));
            }
        }
        self.ditos = Some(ditos);

        // The commands that ran a while in front of a shell and have ended. A tab whose AI was seen while its command
        // ran is left out: its turns are the news, and its leaving is no command finishing. What a tab said is the
        // news of its command too: one notification, not two.
        let mut comandos = HashMap::new();
        for a in abas {
            let antes = self.comandos.get(&chave(a)).copied();
            let com_ia = a.ia.is_some() || self.turnos.contains_key(&chave(a));
            if a.ocupada() {
                let desde = antes.map_or(agora, |(desde, _)| desde);
                comandos.insert(chave(a), (desde, antes.is_some_and(|(_, ia)| ia) || com_ia));
            } else if let Some((desde, ia)) = antes {
                if !ia && !com_ia && !disseram.contains(&chave(a)) && agora.duration_since(desde) >= COMANDO_LONGO {
                    novas.push((chave(a), Novidade::ComandoAcabou));
                }
            }
        }
        self.comandos = comandos;

        // Told once in a while, and not of the tab on the screen.
        let nomes: HashMap<Chave, String> = abas.iter().map(|a| (chave(a), a.rotulo())).collect();
        self.contadas.retain(|c, _| nomes.contains_key(c));
        let mut avisos = Vec::new();
        for (c, novidade) in novas {
            if vendo == Some((c.0.as_str(), c.1)) {
                continue;
            }
            if let Some((ultima, quando)) = self.contadas.get(&c) {
                if *ultima == novidade && agora.duration_since(*quando) < SILENCIO {
                    continue;
                }
            }
            self.contadas.insert(c.clone(), (novidade, agora));
            avisos.push(Aviso { nome: nomes[&c].clone(), workspace: c.0, aba: c.1, novidade });
        }
        avisos
    }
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
            estado: estado.into(),
            pasta: String::new(),
            comando: String::new(),
            clientes: 0,
            estado_da_aba: None,
            ia: None,
        }
    }

    fn com_ia(id: u32, estado: &str) -> AbaVista {
        AbaVista { ia: Some(Ia { programa: "claude".into(), estado: estado.into() }), ..aba(id, "running") }
    }

    fn disse(id: u32, nivel: &str, desde_ms: u64) -> AbaVista {
        AbaVista { estado_da_aba: Some(Dito { nivel: nivel.into(), texto: "x".into(), desde_ms }), ..aba(id, "idle") }
    }

    fn em(base: Instant, segundos: u64) -> Instant {
        base + Duration::from_secs(segundos)
    }

    fn novidades(avisos: Vec<Aviso>) -> Vec<(u32, Novidade)> {
        avisos.into_iter().map(|a| (a.aba, a.novidade)).collect()
    }

    #[test]
    fn a_primeira_olhada_nao_avisa() {
        let t = Instant::now();
        let mut v = Vigia::default();
        let abas = [com_ia(1, "esperando"), disse(2, "concluido", 5), aba(3, "running")];
        assert!(v.olha(&abas, t, None).is_empty());
        // Nothing changed: nothing to tell.
        assert!(v.olha(&abas, em(t, 60), None).is_empty());
    }

    #[test]
    fn o_turno_que_acaba_e_a_pergunta_que_aparece() {
        let t = Instant::now();
        let mut v = Vigia::default();
        assert!(v.olha(&[com_ia(1, "trabalhando")], t, None).is_empty());
        let avisos = v.olha(&[com_ia(1, "parado")], em(t, 10), None);
        assert_eq!(novidades(avisos.clone()), [(1, Novidade::TurnoAcabou)]);
        assert_eq!(avisos[0].nome, "nome 1");
        assert_eq!(avisos[0].workspace, "w");
        assert_eq!(novidades(v.olha(&[com_ia(1, "esperando")], em(t, 20), None)), [(1, Novidade::EsperaVoce)]);
        // A screen that cannot say leaves the question standing: no news when it is read again.
        assert!(v.olha(&[com_ia(1, "desconhecido")], em(t, 30), None).is_empty());
        assert!(v.olha(&[com_ia(1, "esperando")], em(t, 40), None).is_empty());
        // Over without having worked since: no turn ended.
        assert!(v.olha(&[com_ia(1, "parado")], em(t, 50), None).is_empty());
        assert!(v.olha(&[com_ia(1, "trabalhando")], em(t, 60), None).is_empty());
        assert_eq!(novidades(v.olha(&[com_ia(1, "parado")], em(t, 70), None)), [(1, Novidade::TurnoAcabou)]);
    }

    #[test]
    fn a_mesma_novidade_em_seguida_e_a_tela_lida_no_meio() {
        let t = Instant::now();
        let mut v = Vigia::default();
        v.olha(&[com_ia(1, "trabalhando")], t, None);
        assert_eq!(novidades(v.olha(&[com_ia(1, "parado")], em(t, 10), None)), [(1, Novidade::TurnoAcabou)]);
        v.olha(&[com_ia(1, "trabalhando")], em(t, 15), None);
        // Over again within 20 s of the last one: the same news, not told.
        assert!(v.olha(&[com_ia(1, "parado")], em(t, 25), None).is_empty());
        v.olha(&[com_ia(1, "trabalhando")], em(t, 30), None);
        assert_eq!(novidades(v.olha(&[com_ia(1, "parado")], em(t, 31), None)), [(1, Novidade::TurnoAcabou)]);
        // Another kind of news is told at once.
        assert_eq!(novidades(v.olha(&[com_ia(1, "esperando")], em(t, 32), None)), [(1, Novidade::EsperaVoce)]);
    }

    #[test]
    fn o_que_a_aba_disse() {
        let t = Instant::now();
        let mut v = Vigia::default();
        v.olha(&[aba(1, "idle")], t, None);
        assert_eq!(novidades(v.olha(&[disse(1, "concluido", 100)], em(t, 10), None)), [(1, Novidade::Concluido)]);
        assert!(v.olha(&[disse(1, "concluido", 100)], em(t, 40), None).is_empty());
        // Done again, said later: news.
        assert_eq!(novidades(v.olha(&[disse(1, "concluido", 200)], em(t, 50), None)), [(1, Novidade::Concluido)]);
        assert_eq!(novidades(v.olha(&[disse(1, "bloqueado", 300)], em(t, 60), None)), [(1, Novidade::EsperaVoce)]);
        assert!(v.olha(&[disse(1, "trabalhando", 400)], em(t, 70), None).is_empty());
        assert!(v.olha(&[disse(1, "parado", 500)], em(t, 80), None).is_empty());
        // A tab that appears having said it is blocked: said on purpose, news.
        let avisos = v.olha(&[disse(1, "parado", 500), disse(2, "bloqueado", 600)], em(t, 90), None);
        assert_eq!(novidades(avisos), [(2, Novidade::EsperaVoce)]);
    }

    #[test]
    fn o_comando_longo_que_acaba() {
        let t = Instant::now();
        let mut v = Vigia::default();
        v.olha(&[aba(1, "running"), aba(2, "idle"), com_ia(3, "trabalhando")], t, None);
        v.olha(&[aba(1, "running"), aba(2, "running"), com_ia(3, "trabalhando")], em(t, 10), None);
        // 1 ran 35 s; 2, 25 s; 3 had an AI in it.
        let avisos = v.olha(&[aba(1, "idle"), aba(2, "running"), aba(3, "idle")], em(t, 35), None);
        assert_eq!(novidades(avisos), [(1, Novidade::ComandoAcabou)]);
        assert!(v.olha(&[aba(1, "idle"), aba(2, "idle"), aba(3, "idle")], em(t, 35), None).is_empty());
        // A tab that ends is a command that ended.
        v.olha(&[aba(4, "running")], em(t, 40), None);
        assert_eq!(novidades(v.olha(&[aba(4, "exited")], em(t, 80), None)), [(4, Novidade::ComandoAcabou)]);
    }

    #[test]
    fn o_que_a_aba_disse_e_a_noticia_do_comando() {
        let t = Instant::now();
        let mut v = Vigia::default();
        v.olha(&[aba(1, "running")], t, None);
        let avisos = v.olha(&[disse(1, "concluido", 100)], em(t, 60), None);
        assert_eq!(novidades(avisos), [(1, Novidade::Concluido)]);
    }

    #[test]
    fn a_aba_na_tela_nao_avisa() {
        let t = Instant::now();
        let mut v = Vigia::default();
        v.olha(&[com_ia(1, "trabalhando"), com_ia(2, "trabalhando")], t, None);
        let avisos = v.olha(&[com_ia(1, "parado"), com_ia(2, "parado")], em(t, 10), Some(("w", 1)));
        assert_eq!(novidades(avisos), [(2, Novidade::TurnoAcabou)]);
        // What was not told of the tab on the screen does not hold back the next news of it.
        v.olha(&[com_ia(1, "trabalhando"), com_ia(2, "parado")], em(t, 12), None);
        assert_eq!(novidades(v.olha(&[com_ia(1, "parado"), com_ia(2, "parado")], em(t, 14), None)), [(1, Novidade::TurnoAcabou)]);
        // The same number in another workspace is another tab.
        v.olha(&[com_ia(1, "trabalhando")], em(t, 40), None);
        assert_eq!(novidades(v.olha(&[com_ia(1, "parado")], em(t, 60), Some(("outro", 1)))), [(1, Novidade::TurnoAcabou)]);
    }

    #[test]
    fn o_rotulo() {
        assert_eq!(aba(1, "idle").rotulo(), "nome 1");
        assert_eq!(AbaVista { nome: " ".into(), titulo: "vim".into(), ..aba(1, "idle") }.rotulo(), "vim");
        assert_eq!(AbaVista { nome: String::new(), comando: "zsh".into(), ..aba(1, "idle") }.rotulo(), "zsh");
        assert_eq!(AbaVista { nome: String::new(), ..aba(7, "idle") }.rotulo(), "aba 7");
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
        let abas = le_lista("mac", saida.as_bytes(), Some(0)).unwrap();
        assert_eq!(abas.len(), 2);
        assert_eq!(abas[0].nome, "Revisão");
        assert!(abas[0].ocupada() && !abas[0].acabou());
        assert_eq!(abas[0].estado_da_aba, Some(Dito { nivel: "bloqueado".into(), texto: "aprovar".into(), desde_ms: 5 }));
        assert_eq!(abas[0].ia, Some(Ia { programa: "claude".into(), estado: "esperando".into() }));
        assert_eq!(abas[1].painel_de, Some(1));
        assert_eq!(abas[1].rotulo(), "zsh");

        let sem = r#"{"ok":false,"erro":"sem-keepd","mensagem":"o Keep não está rodando (/tmp/k.sock: ...)"}"#;
        assert_eq!(le_lista("mac", sem.as_bytes(), Some(4)), Err(Erro::Ponte("o Keep não está rodando em mac".into())));
        let outro = br#"{"ok":false,"erro":"keepd","mensagem":"resposta inesperada do Keep"}"#;
        assert_eq!(le_lista("mac", outro, Some(1)), Err(Erro::Keepd("resposta inesperada do Keep".into())));
        assert!(matches!(le_lista("mac", b"", Some(127)), Err(Erro::Ponte(e)) if e.contains("não achei o Keep")));
        assert!(matches!(le_lista("mac", b"w  1  zsh", Some(0)), Err(Erro::Outro(e)) if e.contains("atualize")));
        assert!(matches!(le_lista("mac", b"", None), Err(Erro::SemRede(_))));
    }
}
