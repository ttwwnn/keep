//! What is done to a computer's workspaces, tabs and panes from the phone (docs/android.md, "Trabalho nas abas"):
//! by the `keep` there, through its API (`keep api chamar`, the input checked there against the method's schema, the
//! names kept where the apps there read them), or by one message of the protocol to its daemon through a bridge, for
//! what the API does not say (bring a closed tab back, float a pane, close a workspace). No command line is made from
//! what the page sends: a method of a fixed list, and its input as JSON on the standard input.

use std::io::Cursor;

use keep_proto::{ClientMsg, Float, SearchHit, ServerMsg, comando_remoto};
use serde::Serialize;
use serde_json::Value;

use crate::conexao::{Conexao, ESPERA_PONTE};
use crate::envio::executa;
use crate::Erro;

/// The API's methods the app calls there, and the `keep` that brought each: an older one reads `api` as the name of
/// a workspace and opens one (`keep --version` is asked first, as `keep … --host` does).
pub const METODOS: &[(&str, (u32, u32, u32))] = &[
    ("enviar", (0, 3, 132)),
    ("aba.nova", (0, 3, 132)),
    ("aba.renomear", (0, 3, 132)),
    ("aba.mover", (0, 3, 132)),
    ("aba.fechar", (0, 3, 132)),
    ("dividir", (0, 3, 132)),
    ("workspace.renomear", (0, 3, 188)),
    ("workspace.mover", (0, 3, 224)),
    ("aba.arquivos", (0, 3, 192)),
    ("caminhos", (0, 3, 214)),
    ("pastas", (0, 3, 228)),
];

/// A tab's screen there, as the palette draws it: the sequences its daemon repaints a terminal with, and the grid it
/// holds the tab on (a screen drawn on another would come out wrong).
#[derive(Serialize, Debug)]
pub struct Previa {
    pub colunas: u16,
    pub linhas: u16,
    pub texto: String,
}

/// The most of an answer that is read: one tab's or workspace's, a few hundred bytes.
const RESPOSTA_MAX: usize = 64 << 10;

/// The version in what `keep --version` printed: the line `keep X.Y.Z`, after whatever the startup files of the shell
/// there printed before it.
pub fn versao_dita(saida: &str) -> Option<(u32, u32, u32)> {
    saida.lines().find_map(|l| {
        let mut partes = l.trim().strip_prefix("keep ")?.split('.').map(|p| p.parse::<u32>().ok());
        let v = (partes.next()??, partes.next()??, partes.next()??);
        partes.next().is_none().then_some(v)
    })
}

/// The answer of `keep api chamar`, ending with `codigo`: the method's answer, or why not, for the person.
pub fn le_resposta(nome: &str, saida: &[u8], codigo: Option<u32>) -> Result<Value, Erro> {
    match codigo {
        Some(126 | 127) => return Err(Erro::Ponte(format!("não achei o Keep em {nome}: instale-o lá e pareie de novo"))),
        None => return Err(Erro::SemRede(format!("a conexão com {nome} caiu"))),
        Some(_) => {}
    }
    let v: Value = serde_json::from_slice(saida)
        .map_err(|_| Erro::Outro(format!("o Keep de {nome} respondeu o que este app não lê: atualize os dois")))?;
    if v["ok"] == Value::Bool(true) {
        return Ok(v);
    }
    let mensagem = v["mensagem"].as_str().unwrap_or("não deu certo").to_string();
    Err(match v["erro"].as_str() {
        Some("metodo") => Erro::Ponte(format!("o Keep de {nome} não sabe fazer isso: atualize-o")),
        _ => Erro::Keepd(mensagem),
    })
}

/// Where a match of the search sits in its line, from the daemon's bytes (`match_start`, `match_len`) to the UTF-16
/// units a page's strings count in (an emoji takes two): the start and the length, each at a character's edge.
pub fn trecho_utf16(texto: &str, inicio: u32, tamanho: u32) -> (u32, u32) {
    let ate = |b: u32| texto.char_indices().take_while(|(i, _)| (*i as u32) < b).map(|(_, c)| c.len_utf16() as u32).sum::<u32>();
    let de = ate(inicio);
    (de, ate(inicio.saturating_add(tamanho)) - de)
}

impl Conexao {
    /// The version of the `keep` there: asked once a connection, as it does not change under one.
    pub(crate) async fn versao_la(&self) -> Result<(u32, u32, u32), Erro> {
        let c = self.computador();
        let linha = comando_remoto(c.keep.as_deref().unwrap_or("keep"), &["--version"]);
        let sessao = self.sessao().await?;
        if let Some(v) = self.versao_dita_em(&sessao) {
            return Ok(v);
        }
        let lido = tokio::time::timeout(ESPERA_PONTE, executa(&sessao, &linha, None::<Cursor<Vec<u8>>>, None, 4096));
        let feito = match lido.await {
            Ok(feito) => feito?,
            Err(_) => {
                self.esquece(&sessao).await;
                return Err(Erro::SemRede(format!("{} parou de responder", c.nome)));
            }
        };
        match feito.codigo {
            Some(126 | 127) => Err(Erro::Ponte(format!("não achei o Keep em {}: instale-o lá e pareie de novo", c.nome))),
            None => Err(Erro::SemRede(format!("a conexão com {} caiu", c.nome))),
            Some(_) => {
                let v = versao_dita(&String::from_utf8_lossy(&feito.saida))
                    .ok_or_else(|| Erro::Ponte(format!("o Keep de {} não disse a sua versão", c.nome)))?;
                self.guarda_versao(&sessao, v);
                Ok(v)
            }
        }
    }

    /// The method `metodo` of the API there (one of `METODOS`), with `entrada`: its answer. Asked only of a `keep`
    /// that knows it.
    pub async fn chama(&self, metodo: &str, entrada: &Value) -> Result<Value, Erro> {
        let nome = self.computador().nome.clone();
        let Some(&(_, desde)) = METODOS.iter().find(|(m, _)| *m == metodo) else {
            return Err(Erro::Outro(format!("{metodo}: este app não pede isso")));
        };
        let la = self.versao_la().await?;
        if la < desde {
            let (a, b, c) = desde;
            return Err(Erro::Ponte(format!("o Keep de {nome} é de antes da versão {a}.{b}.{c}, que faz isso: atualize-o")));
        }
        let c = self.computador();
        let linha = comando_remoto(c.keep.as_deref().unwrap_or("keep"), &["api", "chamar", metodo, "-"]);
        let corpo = serde_json::to_vec(entrada).map_err(|e| Erro::Outro(e.to_string()))?;
        let sessao = self.sessao().await?;
        let lido = tokio::time::timeout(ESPERA_PONTE, executa(&sessao, &linha, Some(Cursor::new(corpo)), None, RESPOSTA_MAX));
        let feito = match lido.await {
            Ok(feito) => feito?,
            Err(_) => {
                self.esquece(&sessao).await;
                return Err(Erro::SemRede(format!("{nome} parou de responder")));
            }
        };
        le_resposta(&nome, &feito.saida, feito.codigo)
    }

    /// The tabs closed last there that the daemon still holds, back where they were: their workspace and numbers,
    /// the root first. None when there is nothing to bring back.
    pub async fn reabre(&self) -> Result<Option<(String, Vec<u32>)>, Erro> {
        match self.pede(&ClientMsg::Reopen).await {
            Ok(ServerMsg::Reopened { workspace, tabs }) if !tabs.is_empty() => Ok(Some((workspace, tabs))),
            Ok(ServerMsg::Reopened { .. }) => Ok(None),
            Err(Erro::Keepd(e)) if e.contains("no closed tab") => Ok(None),
            Ok(_) => Err(Erro::Outro(format!("o Keep de {} respondeu outra coisa: atualize-o", self.computador().nome))),
            Err(e) => Err(e),
        }
    }

    /// A workspace closed as the apps close a tab: every tab and pane it has now (asked of the daemon, not taken
    /// from a list that may be seconds old), held by the daemon for a minute, in which `reabre` brings them back.
    pub async fn fecha_workspace(&self, workspace: &str) -> Result<(), Erro> {
        let (_, lista) = self.lista().await?;
        let abas: Vec<u32> = lista
            .iter()
            .filter(|w| w.name == workspace)
            .flat_map(|w| w.tabs.iter().filter(|t| !t.finished).map(|t| t.id))
            .collect();
        if abas.is_empty() {
            return Err(Erro::Outro(format!("o workspace “{workspace}” não tem aba aberta")));
        }
        self.ok(ClientMsg::CloseLater { workspace: workspace.to_string(), tabs: abas }).await
    }

    /// A pane over its tab (`modo` FLOAT_SHOWN), put away as a capsule (FLOAT_MINIMIZED), or back in the split
    /// (FLOAT_NONE), keeping the frame it floated in; the first time, the daemon's first frame (`Float::FIRST`).
    pub async fn flutua(&self, workspace: &str, aba: u32, modo: u8, quadro: Option<(u16, u16, u16, u16)>) -> Result<(), Erro> {
        let (x, y, w, h) = quadro.unwrap_or((Float::FIRST.x, Float::FIRST.y, Float::FIRST.w, Float::FIRST.h));
        let float = Float { mode: modo, x, y, w, h };
        self.ok(ClientMsg::SetFloat { workspace: workspace.to_string(), tab: aba, float }).await
    }

    /// `texto` in every tab's screen and history there, up to `limite` lines, newest first, as the computer's apps
    /// search all tabs (`ClientMsg::Search`). An empty text finds nothing and asks nothing.
    pub async fn busca(&self, texto: &str, limite: u32) -> Result<Vec<SearchHit>, Erro> {
        if texto.trim().is_empty() {
            return Ok(Vec::new());
        }
        let pedido = ClientMsg::Search { query: texto.to_string(), limit: limite, workspace: String::new(), tab: 0 };
        match self.pede(&pedido).await? {
            ServerMsg::SearchHits(achados) => Ok(achados),
            _ => Err(Erro::Outro(format!("o Keep de {} respondeu outra coisa à busca: atualize-o", self.computador().nome))),
        }
    }

    /// The screen of the tab `aba` of `workspace` there with its colours (`ClientMsg::PreviewVt`, which every daemon a
    /// bridge reaches knows), and its grid: the palette's picture of a tab, as the computer's apps show one. A tab
    /// gone is an empty screen. The grid and the screen are asked at once, each on a bridge of its own.
    pub async fn previa(&self, workspace: &str, aba: u32) -> Result<Previa, Erro> {
        let pedido = ClientMsg::PreviewVt { workspace: workspace.to_string(), tab: aba };
        let (grade, tela) = tokio::join!(self.grade(workspace, aba), self.pede(&pedido));
        let (colunas, linhas) = grade.map_or((80, 24), |(c, l, _)| (c, l));
        match tela? {
            ServerMsg::PreviewText(texto) => Ok(Previa { colunas, linhas, texto }),
            _ => Err(Erro::Outro(format!("o Keep de {} respondeu outra coisa à prévia: atualize-o", self.computador().nome))),
        }
    }

    async fn ok(&self, msg: ClientMsg) -> Result<(), Erro> {
        match self.pede(&msg).await? {
            ServerMsg::Ok => Ok(()),
            _ => Err(Erro::Outro(format!("o Keep de {} respondeu outra coisa: atualize-o", self.computador().nome))),
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_trecho_achado_e_contado_como_a_pagina_conta() {
        // "achado" after "ação 🔍 " : ç and ã take two bytes each and one unit; the emoji four bytes and two units.
        let texto = "ação 🔍 achado";
        let inicio = texto.find("achado").unwrap() as u32;
        assert_eq!(trecho_utf16(texto, inicio, 6), (8, 6));
        let em_js: String = texto.encode_utf16().skip(8).take(6).map(|u| char::from_u32(u32::from(u)).unwrap()).collect();
        assert_eq!(em_js, "achado");
        // The emoji itself: one character, two units.
        assert_eq!(trecho_utf16(texto, texto.find('🔍').unwrap() as u32, 4), (5, 2));
        assert_eq!(trecho_utf16("abc", 0, 99), (0, 3));
    }

    #[test]
    fn a_versao_vem_depois_do_ruido_do_shell() {
        assert_eq!(versao_dita("bem-vindo\nkeep 0.3.188\n"), Some((0, 3, 188)));
        assert_eq!(versao_dita("keep 0.0.1"), Some((0, 0, 1)));
        assert_eq!(versao_dita("keep\n"), None);
        assert_eq!(versao_dita("keep 1.2"), None);
        assert_eq!(versao_dita("keep 1.2.3.4"), None);
    }

    #[test]
    fn a_resposta_diz_o_que_houve() {
        let ok = le_resposta("mac", br#"{"ok":true,"workspace":"w","aba":3}"#, Some(0)).unwrap();
        assert_eq!(ok["aba"], 3);
        let alvo = le_resposta("mac", r#"{"ok":false,"erro":"sem-alvo","mensagem":"nenhum workspace “x”"}"#.as_bytes(), Some(3));
        assert_eq!(alvo, Err(Erro::Keepd("nenhum workspace “x”".into())));
        let antigo = le_resposta("mac", br#"{"ok":false,"erro":"metodo","mensagem":"nada?"}"#, Some(2));
        assert!(matches!(antigo, Err(Erro::Ponte(m)) if m.contains("atualize")));
        assert!(matches!(le_resposta("mac", b"", Some(127)), Err(Erro::Ponte(m)) if m.contains("não achei")));
        assert!(matches!(le_resposta("mac", b"", None), Err(Erro::SemRede(_))));
        assert!(matches!(le_resposta("mac", b"lixo", Some(0)), Err(Erro::Outro(_))));
    }

    /// Every method the app calls is one a `keep` of at least the API's first version knows, and none twice.
    #[test]
    fn cada_metodo_tem_a_versao_que_o_trouxe() {
        for (m, desde) in METODOS {
            assert!(*desde >= (0, 3, 132), "{m}");
            assert_eq!(METODOS.iter().filter(|(o, _)| o == m).count(), 1, "{m}");
        }
    }
}
