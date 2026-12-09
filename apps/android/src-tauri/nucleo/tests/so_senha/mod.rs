//! An sshd that takes only a password, as one with `PubkeyAuthentication no`: russh's server, running what it is asked
//! as an sshd does, with the environment it is given and nothing of the process's. The password is a test's own: a
//! real sshd would want your account's. Used by tests/servidor.rs, and by examples/so_senha.rs for the emulator's test
//! (tools/android-e2e.sh).
#![allow(dead_code)]

use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use russh::server::{self, Server as _};
use russh::{Channel, ChannelId, ChannelMsg, MethodKind, MethodSet};
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;

pub struct SoSenha {
    pub porta: u16,
    /// Changed, as a person changes theirs there.
    pub senha: Arc<Mutex<String>>,
    /// The passwords it was given, right or wrong.
    pub tentativas: Arc<AtomicUsize>,
    /// The keys offered to it, every one refused: it says it takes none, as such an sshd does, but a client may try.
    pub chaves: Arc<AtomicUsize>,
}

/// The server on `ouvinte`, with the host key in `chave_do_host` (an OpenSSH private key file), asking for `senha` as
/// `metodo` says: `Password`, or `KeyboardInteractive` with one prompt, as an sshd with PAM asks. What it runs gets
/// `ambiente` and nothing else.
pub fn sobe(
    ouvinte: TcpListener,
    chave_do_host: &Path,
    metodo: MethodKind,
    senha: &str,
    ambiente: Vec<(String, String)>,
) -> SoSenha {
    let porta = ouvinte.local_addr().unwrap().port();
    let senha = Arc::new(Mutex::new(senha.to_string()));
    let tentativas = Arc::new(AtomicUsize::new(0));
    let chaves = Arc::new(AtomicUsize::new(0));
    let config = Arc::new(server::Config {
        methods: MethodSet::from(&[metodo][..]),
        keys: vec![russh::keys::load_secret_key(chave_do_host, None).unwrap()],
        auth_rejection_time: Duration::from_millis(10),
        auth_rejection_time_initial: Some(Duration::ZERO),
        ..Default::default()
    });
    let mut porteiro = Porteiro {
        senha: Arc::clone(&senha),
        tentativas: Arc::clone(&tentativas),
        chaves: Arc::clone(&chaves),
        ambiente: Arc::new(ambiente),
    };
    tokio::spawn(async move {
        let _ = porteiro.run_on_socket(config, &ouvinte).await;
    });
    SoSenha { porta, senha, tentativas, chaves }
}

struct Porteiro {
    senha: Arc<Mutex<String>>,
    tentativas: Arc<AtomicUsize>,
    chaves: Arc<AtomicUsize>,
    ambiente: Arc<Vec<(String, String)>>,
}

impl server::Server for Porteiro {
    type Handler = SessaoPorSenha;

    fn new_client(&mut self, _: Option<std::net::SocketAddr>) -> SessaoPorSenha {
        SessaoPorSenha {
            senha: Arc::clone(&self.senha),
            tentativas: Arc::clone(&self.tentativas),
            chaves: Arc::clone(&self.chaves),
            ambiente: Arc::clone(&self.ambiente),
            canais: HashMap::new(),
        }
    }
}

struct SessaoPorSenha {
    senha: Arc<Mutex<String>>,
    tentativas: Arc<AtomicUsize>,
    chaves: Arc<AtomicUsize>,
    ambiente: Arc<Vec<(String, String)>>,
    /// Channels open and not yet asked to run anything.
    canais: HashMap<ChannelId, Channel<server::Msg>>,
}

impl SessaoPorSenha {
    fn confere(&self, senha: &[u8]) -> server::Auth {
        self.tentativas.fetch_add(1, Ordering::SeqCst);
        if senha == self.senha.lock().unwrap().as_bytes() { server::Auth::Accept } else { server::Auth::reject() }
    }
}

impl server::Handler for SessaoPorSenha {
    type Error = russh::Error;

    async fn auth_password(&mut self, _: &str, senha: &str) -> Result<server::Auth, Self::Error> {
        Ok(self.confere(senha.as_bytes()))
    }

    async fn auth_publickey_offered(&mut self, _: &str, _: server::PublicKeyOffer<'_>) -> Result<server::Auth, Self::Error> {
        self.chaves.fetch_add(1, Ordering::SeqCst);
        Ok(server::Auth::reject())
    }

    async fn auth_keyboard_interactive<'a>(
        &'a mut self,
        _: &str,
        _: &str,
        resposta: Option<server::Response<'a>>,
    ) -> Result<server::Auth, Self::Error> {
        Ok(match resposta {
            None => server::Auth::Partial {
                name: "".into(),
                instructions: "".into(),
                prompts: vec![("Password:".into(), false)].into(),
            },
            Some(mut r) => self.confere(&r.next().unwrap_or_default()),
        })
    }

    async fn channel_open_session(
        &mut self,
        canal: Channel<server::Msg>,
        resposta: server::ChannelOpenHandle,
        _: &mut server::Session,
    ) -> Result<(), Self::Error> {
        self.canais.insert(canal.id(), canal);
        resposta.accept().await;
        Ok(())
    }

    async fn exec_request(&mut self, id: ChannelId, comando: &[u8], sessao: &mut server::Session) -> Result<(), Self::Error> {
        let Some(canal) = self.canais.remove(&id) else { return sessao.channel_failure(id) };
        sessao.channel_success(id)?;
        tokio::spawn(roda(canal, String::from_utf8_lossy(comando).into_owned(), Arc::clone(&self.ambiente)));
        Ok(())
    }
}

/// What an sshd does with an `exec`: `sh -c`, with the session's environment and nothing of this process's (not a
/// tab's `KEEP_WORKSPACE`, not an AI's `CLAUDECODE`); the channel to its stdin, its stdout and stderr to the channel,
/// and its exit status at the end.
async fn roda(canal: Channel<server::Msg>, comando: String, ambiente: Arc<Vec<(String, String)>>) {
    let (mut leitura, escrita) = canal.split();
    let filho = tokio::process::Command::new("/bin/sh")
        .args(["-c", &comando])
        .env_clear()
        .envs(ambiente.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn();
    let Ok(mut filho) = filho else {
        let _ = escrita.exit_status(127).await;
        let _ = escrita.close().await;
        return;
    };
    let mut entrada = filho.stdin.take();
    let (saida, erro) = (filho.stdout.take().unwrap(), filho.stderr.take().unwrap());
    // The channel to stdin until its EOF; the channel gone takes stdin with it.
    let recebe = tokio::spawn(async move {
        while let Some(msg) = leitura.wait().await {
            match msg {
                ChannelMsg::Data { data } => {
                    if let Some(e) = entrada.as_mut() {
                        if e.write_all(&data).await.is_err() {
                            entrada = None;
                        }
                    }
                }
                ChannelMsg::Eof => entrada = None,
                _ => {}
            }
        }
    });
    let _ = tokio::join!(escrita.data(saida), escrita.extended_data(1, erro));
    let codigo = filho.wait().await.ok().and_then(|s| s.code()).unwrap_or(255);
    recebe.abort();
    let _ = escrita.exit_status(codigo as u32).await;
    let _ = escrita.eof().await;
    let _ = escrita.close().await;
}
