//! The phone's assistant (docs/android.md, "Assistente do celular"): what the person said to the assistant's button,
//! taken to the first paired computer with a command for it (`keep ia assistente` there, which runs the one in its
//! `~/.config/keep/assistente`), and that command's answers, one per line, each as soon as it comes.

use std::io::Cursor;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use keep_proto::comando_remoto;
use russh::ChannelMsg;
use serde_json::Value;

use crate::conexao::Conexao;
use crate::envio::abre_canal;

/// An answer of the command there: what it says, whether the phone's voice says it (a link or a list is not: the
/// command sends those by other means), and the answer already spoken, when the command sent it (played instead).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resposta {
    pub texto: String,
    pub voz: bool,
    pub audio: Option<Vec<u8>>,
}

/// Why no answer came, or why they stopped: what is spoken (none when answers were already spoken), and what is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Falha {
    pub fala: Option<String>,
    pub detalhe: String,
}

/// How long the command there may take: its own limit there is 5 minutes, and the connection takes some.
pub const PRAZO: Duration = Duration::from_secs(5 * 60 + 30);

/// `keep ia assistente`'s exits there (crates/keep-ia/src/assistente.rs): nothing configured, and past its limit.
const SEM_CONFIGURACAO: u32 = 3;
const PASSOU_DO_PRAZO: u32 = 4;

/// The longest line read: an answer, with its audio.
const LINHA_MAX: usize = 16 << 20;

/// How a request to one computer ended.
enum Fim {
    /// It ran there, well or not: no other computer is asked.
    Rodou(Result<(), Falha>),
    /// Nothing configured there.
    SemConfiguracao,
    /// Its Keep has no assistant, or is not where the pairing said.
    SemAssistente(String),
    /// Not reached.
    Longe(String),
}

/// A line of the command's as an answer: an object with a `texto` that is not empty, and `voz` (false when missing).
fn resposta(linha: &[u8]) -> Option<Resposta> {
    let v: Value = serde_json::from_slice(linha).ok()?;
    let texto = v.get("texto")?.as_str()?.trim();
    if texto.is_empty() {
        return None;
    }
    Some(Resposta {
        texto: texto.to_string(),
        voz: v.get("voz").and_then(Value::as_bool).unwrap_or(false),
        audio: v.get("audio").and_then(Value::as_str).and_then(|a| B64.decode(a).ok()).filter(|a| !a.is_empty()),
    })
}

/// `pedido` to the paired computers, in the order they were paired, until one runs it: its answers go to `cada`, in
/// order, as they come. One that is not reached, or has nothing configured, passes it on; once it runs on one, no other
/// is asked, whatever came of it.
pub async fn assistente(conexoes: &[Conexao], pedido: &str, mut cada: impl FnMut(Resposta)) -> Result<(), Falha> {
    let mut sem_configuracao = false;
    let mut sem_assistente = None;
    let mut longe = None;
    for c in conexoes {
        match c.assistente(pedido, &mut cada).await {
            Fim::Rodou(r) => return r,
            Fim::SemConfiguracao => sem_configuracao = true,
            Fim::SemAssistente(e) => sem_assistente = Some(e),
            Fim::Longe(e) => longe = Some(e),
        }
    }
    let (fala, detalhe) = if sem_configuracao {
        (
            "O assistente não está configurado no computador.",
            "Ponha o comando do assistente em ~/.config/keep/assistente no computador.".to_string(),
        )
    } else if let Some(e) = sem_assistente {
        ("Atualize o Keep do computador para usar o assistente.", e)
    } else if let Some(e) = longe {
        ("Não consegui falar com o computador.", e)
    } else {
        ("Nenhum computador está pareado com este celular.", "Pareie um computador no app do Keep.".to_string())
    };
    Err(Falha { fala: Some(fala.to_string()), detalhe })
}

impl Conexao {
    /// `pedido` to `keep ia assistente` here, on its standard input, and its answers to `cada` as they come.
    async fn assistente(&self, pedido: &str, cada: &mut impl FnMut(Resposta)) -> Fim {
        let c = self.computador();
        let nome = c.nome.clone();
        let sessao = match self.sessao().await {
            Ok(s) => s,
            Err(e) => return Fim::Longe(format!("{nome}: {e}")),
        };
        let canal = match abre_canal(&sessao).await {
            Ok(canal) => canal,
            Err(e) => return Fim::Longe(format!("{nome}: {e}")),
        };
        let linha = comando_remoto(c.keep.as_deref().unwrap_or("keep"), &["ia", "assistente"]);
        if let Err(e) = canal.exec(false, linha).await {
            return Fim::Longe(format!("{nome}: {e}"));
        }
        let (mut leitor, escritor) = canal.split();
        // A few words, well within the channel's window: written whole before anything is read.
        let _ = escritor.data(Cursor::new(format!("{pedido}\n").into_bytes())).await;
        let _ = escritor.eof().await;
        let mut resto = Vec::new();
        let mut erro = Vec::new();
        let mut codigo = None;
        let mut respostas = 0usize;
        let leitura = async {
            while let Some(msg) = leitor.wait().await {
                match msg {
                    ChannelMsg::Data { data } => {
                        resto.extend_from_slice(&data);
                        while let Some(i) = resto.iter().position(|&b| b == b'\n') {
                            let linha: Vec<u8> = resto.drain(..=i).collect();
                            if let Some(r) = resposta(&linha) {
                                respostas += 1;
                                cada(r);
                            }
                        }
                        if resto.len() > LINHA_MAX {
                            resto.clear();
                        }
                    }
                    ChannelMsg::ExtendedData { data, .. } if erro.len() < 4096 => erro.extend_from_slice(&data),
                    ChannelMsg::ExitStatus { exit_status } => codigo = Some(exit_status),
                    ChannelMsg::Close => break,
                    _ => {}
                }
            }
        };
        let a_tempo = tokio::time::timeout(PRAZO, leitura).await.is_ok();
        // A last line without its line break.
        if let Some(r) = resposta(&resto) {
            respostas += 1;
            cada(r);
        }
        let dito = String::from_utf8_lossy(&erro);
        let dito = dito.lines().map(|l| l.trim().trim_start_matches("keep: ")).filter(|l| !l.is_empty()).last().unwrap_or("").to_string();
        // What is spoken of a failure: nothing, once answers were spoken.
        let falha = |fala: &str, detalhe: String| {
            Fim::Rodou(Err(Falha { fala: (respostas == 0).then(|| fala.to_string()), detalhe }))
        };
        if !a_tempo {
            return falha("O computador não respondeu a tempo.", format!("{nome} não respondeu em {} minutos", PRAZO.as_secs() / 60));
        }
        match codigo {
            Some(0) => Fim::Rodou(Ok(())),
            Some(SEM_CONFIGURACAO) if respostas == 0 => Fim::SemConfiguracao,
            // An older Keep refuses the word (its usage, exit 2); none at all where the pairing said (126, 127).
            Some(2 | 126 | 127) if respostas == 0 => Fim::SemAssistente(format!("o Keep de {nome} não tem o assistente: atualize-o")),
            Some(PASSOU_DO_PRAZO) => falha("O assistente do computador passou de cinco minutos.", dito),
            Some(_) => falha("O assistente do computador falhou.", if dito.is_empty() { format!("o comando de {nome} falhou") } else { dito }),
            None => falha("A conexão com o computador caiu.", format!("a conexão com {nome} caiu antes do fim")),
        }
    }
}
