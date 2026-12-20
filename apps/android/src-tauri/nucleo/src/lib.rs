//! The Android app's core (docs/android.md). No Tauri and no Android here, so it runs and is tested on any computer
//! against a real sshd: the app hands it a signer (the Keystore), a pairing code and the paired computers, and gets
//! back the lists of workspaces and the tabs, each tab a stream of events that outlives the network, sends it
//! files as `keep cp` does, tells the news in its tabs for the notifications (vigia.rs), and makes, names, moves,
//! splits, floats, closes and brings back its workspaces, tabs and panes (trabalho.rs).
//!
//! Each computer is one SSH connection (russh), each question or open tab one channel on it running `keep ponte`
//! there, as the `keep` client does with its shared connection.

pub mod assinatura;
mod assistente;
mod conexao;
mod controle;
mod envio;
mod ia;
mod parear_outro;
mod preferencias;
mod trabalho;
mod vigia;

pub use assistente::{Falha, Resposta, assistente};
pub use conexao::{Aba, Conexao, Evento, impressao_do_aparelho, nova_senha, parear};
pub use envio::{LIMITE, nome_limpo};
pub use ia::PedidoDeSenha;
pub use parear_outro::{CodigoNovo, Fim, Pareando, qr_de};
pub use preferencias::Preferencias;
pub use trabalho::{METODOS, Previa, le_resposta, trecho_utf16, versao_dita};
pub use vigia::{AbaVista, Aviso, Dito, Flutua, Ia, ListaViva, Novidade, Olhada, Seguindo, Vigia, le_seguida};
pub use keep_proto::pareamento::{Codigo, le_codigo};
pub use keep_proto::{DaemonInfo, FLOAT_MINIMIZED, FLOAT_NONE, FLOAT_SHOWN, SearchHit, TAB_ANY, TabInfo, WorkspaceInfo};

/// A computer paired with this device: what its pairing code said, without the one-use key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Computador {
    pub nome: String,
    /// The name it gave itself when it was paired, if the person calls it another one on this device (`nome`).
    pub nome_de_la: Option<String>,
    pub usuario: String,
    pub porta: u16,
    /// Where it may be reached, in the order to try.
    pub enderecos: Vec<String>,
    /// Its host key, pinned: a connection that meets another one stops there.
    pub chave_do_host: Vec<u8>,
    /// The `keep` there, when it is not in `~/.local/bin` or the PATH.
    pub keep: Option<String>,
    /// For a computer whose sshd takes only a password: the password, as this device sealed it (`Assinador::sela`),
    /// opened only to log in. None for one that takes the device's key.
    pub senha: Option<Vec<u8>>,
}

impl Computador {
    pub fn de_codigo(c: &Codigo) -> Computador {
        Computador {
            nome: c.nome.clone(),
            nome_de_la: None,
            usuario: c.usuario.clone(),
            porta: c.porta,
            enderecos: c.enderecos.clone(),
            chave_do_host: c.chave_do_host.clone(),
            keep: c.keep.clone(),
            senha: None,
        }
    }

    pub fn impressao_digital(&self) -> String {
        keep_proto::pareamento::impressao_digital(&self.chave_do_host)
    }

    /// The same computer by the name the person gives it on this device; empty, by the one it gave itself again.
    pub fn renomeado(&self, nome: &str) -> Computador {
        let de_la = self.nome_de_la.as_ref().unwrap_or(&self.nome).clone();
        let nome = nome.trim();
        let outro = !nome.is_empty() && nome != de_la;
        Computador {
            nome: if outro { nome.to_string() } else { de_la.clone() },
            nome_de_la: outro.then_some(de_la),
            ..self.clone()
        }
    }
}

/// The device's key: the Android Keystore on a phone, a key in memory in the tests. The private half never leaves
/// it; this only asks it to sign.
pub trait Assinador: Send + Sync + 'static {
    /// The public point of the P-256 key, uncompressed (65 bytes, `04 || x || y`).
    fn ponto_publico(&self) -> Result<Vec<u8>, String>;
    /// An ECDSA signature of `dados` with SHA-256, in DER, as `Signature("SHA256withECDSA")` gives it.
    fn assina(&self, dados: &[u8]) -> Result<Vec<u8>, String>;
    /// `dados` sealed with a key of the device's that never leaves it (AES-GCM in the Keystore): how the password of a
    /// computer that takes only a password is kept.
    fn sela(&self, dados: &[u8]) -> Result<Vec<u8>, String>;
    /// What `sela` sealed.
    fn abre(&self, selado: &[u8]) -> Result<Vec<u8>, String>;
    /// How much longer Tailscale, which the app turns on as it opens, may take to come up here; nothing when it was
    /// not asked to, or had its time.
    fn tailscale_sobe(&self) -> std::time::Duration {
        std::time::Duration::ZERO
    }
}

/// What can go wrong, said so the app can tell the person what to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Erro {
    /// None of the computer's addresses answered.
    SemRede(String),
    /// An address answered with another host key than the one paired (and none answered with it): which, and the
    /// fingerprint of the key it showed. Nothing was sent to it.
    ChaveDoHostMudou { endereco: String, impressao: String },
    /// The computer did not take the device's key (removed from its `authorized_keys`, or a pairing code already
    /// used).
    Recusado,
    /// Its sshd takes only a password (it offers no key), and none was given: the pairing asks the person for it.
    SoSenha,
    /// The password given, or the one kept, did not log in.
    SenhaRecusada,
    /// The password kept does not open on this device (its Keystore key gone, the file brought from another one):
    /// the page asks for it again.
    SenhaPerdida,
    /// The bridge there did not answer: no `keep` there, the shell's startup files writing too much…
    Ponte(String),
    /// The daemon there said no: a tab that ended, a workspace not found.
    Keepd(String),
    Outro(String),
}

impl std::fmt::Display for Erro {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Erro::SemRede(e) => write!(f, "sem conexão ({e})"),
            Erro::ChaveDoHostMudou { endereco, impressao } => write!(
                f,
                "{endereco} respondeu com outra chave ({impressao}): pode ser outro computador nesta rede, ou alguém \
                 no meio; nada foi enviado. Se a chave do computador mudou de verdade, pareie de novo"
            ),
            Erro::Recusado => write!(f, "o computador não aceitou a chave deste aparelho; pareie de novo"),
            // The page knows these three by their words (api.ts).
            Erro::SoSenha => write!(f, "este computador só aceita senha: entre com a senha dele"),
            Erro::SenhaRecusada => write!(f, "o computador recusou a senha"),
            Erro::SenhaPerdida => write!(f, "este aparelho não abriu a senha guardada deste computador: digite-a de novo"),
            Erro::Ponte(e) => write!(f, "{e}"),
            Erro::Keepd(e) => write!(f, "o Keep de lá disse: {e}"),
            Erro::Outro(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Erro {}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_nome_dado_no_celular_nao_muda_mais_nada_e_vazio_volta_o_de_la() {
        let estudio = Computador {
            nome: "estudio".into(),
            nome_de_la: None,
            usuario: "ana".into(),
            porta: 2222,
            enderecos: vec!["192.168.0.20".into(), "100.99.7.10".into()],
            chave_do_host: b"chave".to_vec(),
            keep: Some("/opt/keep".into()),
            senha: Some(b"selada".to_vec()),
        };
        let casa = estudio.renomeado("  Mac de casa ");
        assert_eq!(casa, Computador { nome: "Mac de casa".into(), nome_de_la: Some("estudio".into()), ..estudio.clone() });
        let outro = casa.renomeado("Estúdio novo");
        assert_eq!((outro.nome.as_str(), outro.nome_de_la.as_deref()), ("Estúdio novo", Some("estudio")));
        for volta in ["", "   ", "estudio"] {
            assert_eq!(outro.renomeado(volta), estudio, "{volta:?}");
        }
        assert_eq!(estudio.renomeado(""), estudio);
    }
}
