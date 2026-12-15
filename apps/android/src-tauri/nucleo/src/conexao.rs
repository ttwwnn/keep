//! One computer: an SSH connection (russh) to its sshd, its host key pinned and the device's key signing, and on it
//! a channel running `keep ponte` for each list and each open tab, as the `keep` client does over its shared
//! connection (docs/remoto.md). A tab outlives the network: when its channel drops it is asked for again, at the
//! size said last, and the daemon there answers with the whole screen.

use std::borrow::Cow;
use std::future::Future;
use std::net::{IpAddr, UdpSocket};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use keep_proto::pareamento::{Codigo, impressao_digital, limpa_comentario, linha_de_chave, tipo_da_chave};
use keep_proto::{CEDE_DA_PONTE, ClientMsg, DaemonInfo, MARCA_DA_PONTE, MAX_FRAME, ServerMsg, WorkspaceInfo, comando_remoto};
use russh::{MethodKind, MethodSet};
use russh::client::{self, AuthResult, Handle, KeyboardInteractiveAuthResponse};
use russh::keys::ssh_key::private::Ed25519Keypair;
use russh::keys::{Algorithm, EcdsaCurve, PrivateKey, PrivateKeyWithHashAlg, PublicKey, PublicKeyOrCertificate};
use russh::{ChannelMsg, ChannelReadHalf, ChannelWriteHalf, Disconnect, Preferred};
use tokio::sync::{mpsc, watch};

use crate::assinatura::{Assina, ErroDeAssinatura, blob_publico};
use crate::envio::abre_canal;
use crate::{Assinador, Computador, Erro};

/// How long an address may take to answer before the next one is tried.
const ESPERA_ENDERECO: Duration = Duration::from_secs(5);
/// How often a connection waiting for Tailscale to come up looks whether it did.
const OLHA_O_TAILSCALE: Duration = Duration::from_millis(250);
/// How long the SSH handshake, a login, or a bridge's start may take.
pub(crate) const ESPERA_PONTE: Duration = Duration::from_secs(20);
/// The first wait before a dropped tab is asked for again, and the longest: each one doubles.
const ESPERA_MIN: Duration = Duration::from_secs(1);
const ESPERA_MAX: Duration = Duration::from_secs(10);
/// How often an open tab's viewers are asked for: whether the computer came to look at it, or left it to the phone.
const OLHA_OS_OUTROS: Duration = Duration::from_secs(3);
/// Out of sight this long (0×0: the app behind another, the drawer over the tab), an open tab lets its channel go:
/// what it writes would keep waking the phone and its radio. On the screen again, it attaches again, and the screen
/// comes whole.
const DESCANSO: Duration = Duration::from_secs(60);
/// What the remote shell's startup files may write before the bridge's mark, as `keep` allows.
const RUIDO_MAX: usize = 64 * 1024;

// ------------------------------------------------------------------------------------------------ the session

/// russh's side of the connection: the host key is the one paired, or the connection stops before anything is sent.
pub(crate) struct Cliente {
    chave: Vec<u8>,
    /// The key a server showed that was not the paired one, to say which.
    outra: Arc<Mutex<Option<Vec<u8>>>>,
}

impl client::Handler for Cliente {
    type Error = russh::Error;

    async fn check_server_key(&mut self, chave: &PublicKeyOrCertificate) -> Result<bool, Self::Error> {
        // A certificate is not what was paired: only the key itself.
        let PublicKeyOrCertificate::PublicKey { key, .. } = chave else { return Ok(false) };
        let blob = key.to_bytes().unwrap_or_default();
        if blob == self.chave {
            return Ok(true);
        }
        *self.outra.lock().unwrap() = Some(blob);
        Ok(false)
    }
}

/// The SSH connection to the first of the computer's addresses that answers with its key, not yet logged in. While
/// Tailscale comes up (`Assinador::tailscale_sobe`), no failure for want of it is said: the other addresses are tried
/// meanwhile, and all of them as soon as it is up.
async fn conecta(c: &Computador, assinador: &Arc<dyn Assinador>) -> Result<Handle<Cliente>, Erro> {
    conecta_por(c, assinador, |e| pela_tailscale(e, c.porta)).await
}

async fn conecta_por(
    c: &Computador,
    assinador: &Arc<dyn Assinador>,
    pela: impl Fn(&str) -> bool + Send + Sync,
) -> Result<Handle<Cliente>, Erro> {
    let desligado = || dica_do_tailscale(c, &pela).is_some();
    loop {
        if desligado() && !tailscale_sobe(assinador).await.is_zero() {
            let fora = |e: &&String| !e.parse().is_ok_and(e_da_tailscale);
            let outros = Computador { enderecos: c.enderecos.iter().filter(fora).cloned().collect(), ..c.clone() };
            let subiu = async {
                while desligado() && !tailscale_sobe(assinador).await.is_zero() {
                    tokio::time::sleep(OLHA_O_TAILSCALE).await;
                }
            };
            tokio::select! {
                biased;
                _ = subiu => {}
                Ok(sessao) = tenta(&outros) => return Ok(sessao),
            }
        }
        match tenta(c).await {
            // It went down in between (the app closed and opened again at once): it is coming up again.
            Err(Erro::SemRede(_)) if desligado() && !tailscale_sobe(assinador).await.is_zero() => {}
            feito => return feito,
        }
    }
}

async fn tailscale_sobe(assinador: &Arc<dyn Assinador>) -> Duration {
    let a = Arc::clone(assinador);
    tokio::task::spawn_blocking(move || a.tailscale_sobe()).await.unwrap_or_default()
}

/// Each of the computer's addresses, once.
async fn tenta(c: &Computador) -> Result<Handle<Cliente>, Erro> {
    let algoritmo = match tipo_da_chave(&c.chave_do_host) {
        Some("ssh-ed25519") => Algorithm::Ed25519,
        Some("ecdsa-sha2-nistp256") => Algorithm::Ecdsa { curve: EcdsaCurve::NistP256 },
        Some("ecdsa-sha2-nistp384") => Algorithm::Ecdsa { curve: EcdsaCurve::NistP384 },
        Some("ecdsa-sha2-nistp521") => Algorithm::Ecdsa { curve: EcdsaCurve::NistP521 },
        _ => return Err(Erro::Outro(format!("a chave de {} é de um tipo que este app não confere", c.nome))),
    };
    let config = Arc::new(client::Config {
        // A network that went quiet is noticed in 15 s, not in the minutes TCP takes.
        keepalive_interval: Some(Duration::from_secs(5)),
        keepalive_max: 3,
        inactivity_timeout: None,
        nodelay: true,
        // Only the kind of key paired: a server that has several is asked for that one.
        preferred: Preferred { key: Cow::Owned(vec![algoritmo]), ..Preferred::DEFAULT },
        ..Default::default()
    });
    let mut falhas = Vec::new();
    let mut outra = None;
    for endereco in &c.enderecos {
        let tcp = match tokio::time::timeout(ESPERA_ENDERECO, tokio::net::TcpStream::connect((endereco.as_str(), c.porta))).await {
            Ok(Ok(tcp)) => tcp,
            Ok(Err(e)) => {
                falhas.push(format!("{endereco}: {e}"));
                continue;
            }
            Err(_) => {
                falhas.push(format!("{endereco}: não respondeu"));
                continue;
            }
        };
        let vista = Arc::new(Mutex::new(None));
        let cliente = Cliente { chave: c.chave_do_host.clone(), outra: Arc::clone(&vista) };
        let feita = tokio::time::timeout(ESPERA_PONTE, client::connect_stream(Arc::clone(&config), tcp, cliente)).await;
        let vista = vista.lock().unwrap().take();
        match (feita, vista) {
            (Ok(Ok(sessao)), _) => return Ok(sessao),
            // Another machine at that address (a private one, on another network), or someone in the middle:
            // nothing was sent to it, and the next address is tried.
            (_, Some(blob)) => {
                outra.get_or_insert_with(|| (endereco.clone(), impressao_digital(&blob)));
            }
            (Ok(Err(e)), None) => falhas.push(format!("{endereco}: {e}")),
            (Err(_), None) => falhas.push(format!("{endereco}: o ssh não respondeu")),
        }
    }
    match outra {
        Some((endereco, impressao)) => Err(Erro::ChaveDoHostMudou { endereco, impressao }),
        None if falhas.is_empty() => Err(Erro::SemRede(format!("{} não tem endereço", c.nome))),
        None => Err(Erro::SemRede(dica_do_tailscale(c, |e| pela_tailscale(e, c.porta)).into_iter().chain(falhas).collect::<Vec<_>>().join("; "))),
    }
}

/// Tailscale's addresses (100.64.0.0/10).
fn e_da_tailscale(ip: IpAddr) -> bool {
    matches!(ip, IpAddr::V4(v) if v.octets()[0] == 100 && (64..128).contains(&v.octets()[1]))
}

/// Whether this device would go to `endereco` through its own Tailscale: the address the system picks to leave from
/// is one of Tailscale's. Nothing is sent: a UDP socket's connect only asks the routes.
fn pela_tailscale(endereco: &str, porta: u16) -> bool {
    let Ok(s) = UdpSocket::bind(("0.0.0.0", 0)) else { return false };
    s.connect((endereco, porta)).is_ok() && s.local_addr().is_ok_and(|a| e_da_tailscale(a.ip()))
}

/// When no address answered: the computer has a Tailscale address and this device would not go to any of them through
/// Tailscale, which is off here; out of the computer's network, that is the only way to it. A mobile network that
/// hands out addresses of the same range (some carriers' NAT) only leaves the hint out.
fn dica_do_tailscale(c: &Computador, pela: impl Fn(&str) -> bool) -> Option<String> {
    let da_tailscale: Vec<&String> = c.enderecos.iter().filter(|e| e.parse().is_ok_and(e_da_tailscale)).collect();
    (!da_tailscale.is_empty() && !da_tailscale.iter().any(|e| pela(e)))
        .then(|| format!("o Tailscale deste celular está desligado: ligue-o para chegar a {} fora da rede dele", c.nome))
}

/// The connection, logged in with the device's key, or, for a computer paired by its password (its sshd takes no key),
/// with the password kept.
async fn entra(c: &Computador, assinador: &Arc<dyn Assinador>) -> Result<Handle<Cliente>, Erro> {
    // The password kept, opened before anything is asked there: one that does not open touches nothing there.
    let senha = match &c.senha {
        Some(selada) => Some(abre(assinador, selada).await?),
        None => None,
    };
    let mut sessao = conecta(c, assinador).await?;
    // Paired by its password: what the server takes is asked first, and the device's key goes only to one that takes
    // keys now. A key refused at every login would count against the phone's address (MaxAuthTries, fail2ban).
    let mut metodos = None;
    if senha.is_some() {
        match espera(sessao.authenticate_none(&c.usuario)).await? {
            AuthResult::Success => return Ok(sessao),
            AuthResult::Failure { remaining_methods, .. } => metodos = Some(remaining_methods),
        }
    }
    if metodos.as_ref().is_none_or(|m| m.contains(&MethodKind::PublicKey)) {
        let chave = PublicKey::from_bytes(&blob_do_aparelho(assinador).await?).map_err(|e| Erro::Outro(e.to_string()))?;
        let entrou = tokio::time::timeout(
            ESPERA_PONTE,
            sessao.authenticate_publickey_with(c.usuario.as_str(), chave, None, &mut Assina(Arc::clone(assinador))),
        )
        .await;
        match entrou {
            Ok(Ok(r)) if r.success() => return Ok(sessao),
            Ok(Ok(AuthResult::Failure { remaining_methods, .. })) if senha.is_some() => metodos = Some(remaining_methods),
            Ok(Ok(_)) => return Err(Erro::Recusado),
            Ok(Err(ErroDeAssinatura::Assinador(e))) => return Err(Erro::Outro(format!("o aparelho não assinou o login ({e})"))),
            Ok(Err(ErroDeAssinatura::Sessao)) | Err(_) => {
                return Err(Erro::SemRede(format!("a conexão com {} caiu no login", c.nome)));
            }
        }
    }
    let Some(senha) = senha else { return Err(Erro::Recusado) };
    if com_senha(&mut sessao, &c.usuario, &senha, metodos).await? { Ok(sessao) } else { Err(Erro::SenhaRecusada) }
}

/// A step of a login, within the bridge's time.
async fn espera<T>(f: impl Future<Output = Result<T, russh::Error>>) -> Result<T, Erro> {
    match tokio::time::timeout(ESPERA_PONTE, f).await {
        Ok(Ok(r)) => Ok(r),
        Ok(Err(e)) => Err(Erro::SemRede(e.to_string())),
        Err(_) => Err(Erro::SemRede("o computador parou de responder no login".into())),
    }
}

/// Logged in with a password, as the server takes one: `password`, or `keyboard-interactive` asking for it alone (as
/// an sshd with PAM does). False when the server took none of them, or did not take the password. `metodos`: what
/// the server said it takes, when a login on this session already asked; else a login with nothing asks it (a second
/// one would count as a failed try there).
async fn com_senha(sessao: &mut Handle<Cliente>, usuario: &str, senha: &str, metodos: Option<MethodSet>) -> Result<bool, Erro> {
    let metodos = match metodos {
        Some(m) => m,
        None => match espera(sessao.authenticate_none(usuario)).await? {
            AuthResult::Success => return Ok(true),
            AuthResult::Failure { remaining_methods, .. } => remaining_methods,
        },
    };
    if metodos.contains(&MethodKind::Password) {
        return Ok(espera(sessao.authenticate_password(usuario, senha)).await?.success());
    }
    if !metodos.contains(&MethodKind::KeyboardInteractive) {
        return Ok(false);
    }
    let mut resposta = espera(sessao.authenticate_keyboard_interactive_start(usuario, None)).await?;
    // A few rounds at most: the password, then the empty one PAM may end with.
    for _ in 0..4 {
        let respostas = match resposta {
            KeyboardInteractiveAuthResponse::Success => return Ok(true),
            KeyboardInteractiveAuthResponse::Failure { .. } => return Ok(false),
            KeyboardInteractiveAuthResponse::InfoRequest { prompts, .. } => match prompts.as_slice() {
                [] => Vec::new(),
                [p] if !p.echo => vec![senha.to_string()],
                // A code, a new password: not what the password kept answers.
                _ => return Ok(false),
            },
        };
        resposta = espera(sessao.authenticate_keyboard_interactive_respond(respostas)).await?;
    }
    Ok(false)
}

/// Whether the server takes a password, and no key: an sshd with `PubkeyAuthentication no`.
fn so_senha(metodos: &[MethodKind]) -> bool {
    !metodos.contains(&MethodKind::PublicKey)
        && (metodos.contains(&MethodKind::Password) || metodos.contains(&MethodKind::KeyboardInteractive))
}

/// A password sealed by the device, to keep.
async fn sela(assinador: &Arc<dyn Assinador>, senha: &str) -> Result<Vec<u8>, Erro> {
    let (a, dados) = (Arc::clone(assinador), senha.as_bytes().to_vec());
    tokio::task::spawn_blocking(move || a.sela(&dados))
        .await
        .map_err(|e| Erro::Outro(e.to_string()))?
        .map_err(|e| Erro::Outro(format!("o aparelho não guardou a senha ({e})")))
}

/// A password the device sealed, opened to log in. One that does not open (the Keystore's key gone, the file brought
/// from another device) is asked of the person again.
async fn abre(assinador: &Arc<dyn Assinador>, selada: &[u8]) -> Result<String, Erro> {
    let (a, selada) = (Arc::clone(assinador), selada.to_vec());
    let dados = tokio::task::spawn_blocking(move || a.abre(&selada))
        .await
        .map_err(|e| Erro::Outro(e.to_string()))?
        .map_err(|_| Erro::SenhaPerdida)?;
    String::from_utf8(dados).map_err(|_| Erro::SenhaPerdida)
}

/// Another password for a computer paired by its password, when the one kept no longer logs in: tried, and sealed to
/// keep once it does.
pub async fn nova_senha(c: &Computador, assinador: Arc<dyn Assinador>, senha: &str) -> Result<Computador, Erro> {
    let mut sessao = conecta(c, &assinador).await?;
    let entrou = com_senha(&mut sessao, &c.usuario, senha, None).await;
    let _ = sessao.disconnect(Disconnect::ByApplication, "", "").await;
    if !entrou? {
        return Err(Erro::SenhaRecusada);
    }
    Ok(Computador { senha: Some(sela(&assinador, senha).await?), ..c.clone() })
}

/// The device's public key as SSH writes it, asked of the Keystore off the session's threads.
/// This device's key's fingerprint, as `keep host aparelhos` lists it on a computer it is paired with.
pub async fn impressao_do_aparelho(assinador: &Arc<dyn Assinador>) -> Result<String, Erro> {
    Ok(keep_proto::pareamento::impressao_digital(&blob_do_aparelho(assinador).await?))
}

async fn blob_do_aparelho(assinador: &Arc<dyn Assinador>) -> Result<Vec<u8>, Erro> {
    let a = Arc::clone(assinador);
    let ponto = tokio::task::spawn_blocking(move || a.ponto_publico())
        .await
        .map_err(|e| Erro::Outro(e.to_string()))?
        .map_err(|e| Erro::Outro(format!("a chave deste aparelho ({e})")))?;
    blob_publico(&ponto).map_err(Erro::Outro)
}

// ------------------------------------------------------------------------------------------------ the bridge

/// A channel running `keep ponte`, past its mark: frames both ways from here.
struct Ponte {
    leitor: Leitor,
    escrita: ChannelWriteHalf<client::Msg>,
    sessao: Arc<Handle<Cliente>>,
    /// The bridge settles the tab's size between the phone and the computer (`keep_proto::CEDE_DA_PONTE`).
    cede: bool,
}

/// What a bridge is for.
enum Para {
    /// One question to the daemon there, which is not started for it.
    Pergunta,
    /// A tab, the phone last touched this many seconds ago.
    Aba(u64),
}

/// What a bridge writes, read a frame at a time.
struct Leitor {
    canal: ChannelReadHalf,
    buf: Vec<u8>,
    /// How the program there ended, once the server has said.
    saida: Option<u32>,
    /// The last of what it wrote on stderr, to say why.
    erro: Vec<u8>,
}

impl Leitor {
    fn novo(canal: ChannelReadHalf) -> Leitor {
        Leitor { canal, buf: Vec::new(), saida: None, erro: Vec::new() }
    }

    /// Wait for more of the stream: false once the channel has closed. Safe to drop at any await (`select!`):
    /// what came is in `buf`, and what has not stays in the channel.
    async fn mais(&mut self) -> bool {
        loop {
            match self.canal.wait().await {
                Some(ChannelMsg::Data { data }) => {
                    self.buf.extend_from_slice(&data);
                    return true;
                }
                Some(ChannelMsg::ExtendedData { data, .. }) => {
                    self.erro.extend_from_slice(&data);
                    let sobra = self.erro.len().saturating_sub(2048);
                    self.erro.drain(..sobra);
                }
                Some(ChannelMsg::ExitStatus { exit_status }) => self.saida = Some(exit_status),
                Some(ChannelMsg::Close) | None => return false,
                Some(_) => {}
            }
        }
    }

    /// Up to the bridge's mark: what came before it was the remote shell's, what follows is the daemon's. Whether the
    /// bridge settles the tab's size, which it says right before.
    async fn marca(&mut self, nome: &str) -> Result<bool, Erro> {
        loop {
            if let Some(i) = self.buf.windows(MARCA_DA_PONTE.len()).position(|w| w == MARCA_DA_PONTE) {
                let cede = self.buf[..i].ends_with(CEDE_DA_PONTE);
                self.buf.drain(..i + MARCA_DA_PONTE.len());
                return Ok(cede);
            }
            if self.buf.len() >= RUIDO_MAX + MARCA_DA_PONTE.len() {
                return Err(Erro::Ponte(format!(
                    "{nome} escreveu demais antes da ponte do Keep: os arquivos de início do shell de lá imprimem algo?"
                )));
            }
            if !self.mais().await {
                return Err(self.explica(nome));
            }
        }
    }

    /// The daemon's next message; `None` once the channel has closed.
    async fn quadro(&mut self) -> Result<Option<ServerMsg>, Erro> {
        while self.buf.len() < 5 {
            if !self.mais().await {
                return Ok(None);
            }
        }
        let len = u32::from_be_bytes([self.buf[1], self.buf[2], self.buf[3], self.buf[4]]) as usize;
        if len > MAX_FRAME {
            return Err(Erro::Outro("o Keep de lá mandou um quadro grande demais".into()));
        }
        while self.buf.len() < 5 + len {
            if !self.mais().await {
                return Ok(None);
            }
        }
        let msg = ServerMsg::read(&mut &self.buf[..5 + len])
            .map_err(|e| Erro::Outro(format!("o Keep de lá mandou o que este app não lê ({e}): atualize os dois")))?;
        self.buf.drain(..5 + len);
        Ok(msg)
    }

    /// Why the bridge ended, for the person.
    fn explica(&self, nome: &str) -> Erro {
        let erro = String::from_utf8_lossy(&self.erro);
        let disse = erro.lines().rev().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
        match self.saida {
            // 127 where there is none; 126 where there is one that does not run there.
            Some(126 | 127) => Erro::Ponte(format!("não achei o Keep em {nome}: instale-o lá e pareie de novo")),
            Some(4) => Erro::Ponte(format!("o Keep não está rodando em {nome}")),
            Some(codigo) if disse.is_empty() => Erro::Ponte(format!("a ponte do Keep em {nome} saiu com o código {codigo}")),
            Some(codigo) => Erro::Ponte(format!("a ponte do Keep em {nome} saiu com o código {codigo}: {disse}")),
            None => Erro::SemRede(format!("a conexão com {nome} caiu")),
        }
    }
}

async fn envia(escrita: &ChannelWriteHalf<client::Msg>, msg: &ClientMsg) -> Result<(), Erro> {
    let mut quadro = Vec::new();
    msg.write(&mut quadro).map_err(|e| Erro::Outro(e.to_string()))?;
    escrita.data(&quadro[..]).await.map_err(|_| Erro::SemRede("a conexão caiu".into()))
}

// ------------------------------------------------------------------------------------------------ a computer

/// A paired computer, reached when asked: the SSH connection is made for the first list or tab, shared by those that
/// follow, and made again when it drops.
#[derive(Clone)]
pub struct Conexao(Arc<Interna>);

struct Interna {
    computador: Computador,
    assinador: Arc<dyn Assinador>,
    sessao: tokio::sync::Mutex<Option<Arc<Handle<Cliente>>>>,
    /// Counts the phone's network changes: each one makes the open tabs drop what they had and try again at once.
    rede: watch::Sender<u64>,
    /// The version the `keep` there said, on the session it said it on (trabalho.rs): asked once a connection. The
    /// session is held weakly, so another made at the same address is never taken for it.
    versao: Mutex<Option<(Weak<Handle<Cliente>>, (u32, u32, u32))>>,
    /// The password kept was refused (changed there), or does not open here: not tried again until another is given
    /// (`nova_senha`, and a new connection with it), so that the list, the tabs and the notifications, asking every few
    /// seconds, neither lock the account (PAM's faillock) nor get the phone's address barred (sshd's penalties,
    /// fail2ban). Which of the two, to say it again.
    senha_parada: Mutex<Option<Erro>>,
}

impl Conexao {
    /// This device's key, for what is signed besides logging in (`decide_senha`).
    pub(crate) fn assinador(&self) -> Arc<dyn Assinador> {
        Arc::clone(&self.0.assinador)
    }

    pub fn nova(computador: Computador, assinador: Arc<dyn Assinador>) -> Conexao {
        Conexao(Arc::new(Interna {
            computador,
            assinador,
            sessao: tokio::sync::Mutex::new(None),
            rede: watch::channel(0).0,
            versao: Mutex::new(None),
            senha_parada: Mutex::new(None),
        }))
    }

    pub fn computador(&self) -> &Computador {
        &self.0.computador
    }

    /// The workspaces there and their tabs, with the daemon's pid and start.
    pub async fn lista(&self) -> Result<(DaemonInfo, Vec<WorkspaceInfo>), Erro> {
        match self.pede(&ClientMsg::List5).await? {
            ServerMsg::Workspaces5(info, workspaces) => Ok((info, workspaces)),
            _ => Err(Erro::Outro(format!("o Keep de {} respondeu outra coisa à lista: atualize-o", self.0.computador.nome))),
        }
    }

    /// A tab's size and how many viewers it has (this phone's attach among them, once made); none when it cannot be
    /// told.
    pub(crate) async fn grade(&self, workspace: &str, aba: u32) -> Option<(u16, u16, u32)> {
        let (_, workspaces) = self.lista().await.ok()?;
        let t = workspaces.iter().find(|w| w.name == workspace)?.tabs.iter().find(|t| t.id == aba)?;
        Some((t.cols, t.rows, t.clients))
    }

    /// One message to the daemon there, on a bridge of its own (the daemon takes one question per connection), and
    /// its answer; an error it gave is an `Erro::Keepd`. Never starts the daemon there.
    pub async fn pede(&self, msg: &ClientMsg) -> Result<ServerMsg, Erro> {
        let nome = &self.0.computador.nome;
        let Ponte { mut leitor, escrita, sessao, .. } = self.ponte(Para::Pergunta).await?;
        envia(&escrita, msg).await?;
        let resposta = tokio::time::timeout(ESPERA_PONTE, leitor.quadro()).await;
        let _ = escrita.close().await;
        match resposta {
            Ok(Ok(Some(ServerMsg::Error(e)))) => Err(Erro::Keepd(e)),
            Ok(Ok(Some(r))) => Ok(r),
            Ok(Ok(None)) => Err(leitor.explica(nome)),
            Ok(Err(e)) => Err(e),
            Err(_) => {
                self.esquece(&sessao).await;
                Err(Erro::SemRede(format!("{nome} parou de responder")))
            }
        }
    }

    /// Open the tab `aba` of `workspace` at this size. Its events go to `aviso`, in order, from a task of the tokio
    /// runtime this is called in; what is typed and the size go through the `Aba`.
    pub fn anexa(
        &self,
        workspace: &str,
        aba: u32,
        cols: u16,
        rows: u16,
        aviso: impl Fn(Evento) + Send + Sync + 'static,
    ) -> Aba {
        let (pedidos, recebe) = mpsc::unbounded_channel();
        tokio::spawn(segura(self.clone(), workspace.to_string(), aba, (cols, rows), recebe, Box::new(aviso)));
        Aba { pedidos }
    }

    /// The phone's network changed (Wi-Fi to mobile data, or back): what was made over the other one is dropped now,
    /// rather than when its keepalive notices, and the open tabs are asked for again at once.
    pub fn rede_mudou(&self) {
        // A connection being made right now is being made on the network there is now: left alone.
        if let Ok(mut sessao) = self.0.sessao.try_lock() {
            sessao.take();
        }
        self.0.rede.send_modify(|n| *n = n.wrapping_add(1));
    }

    pub(crate) async fn sessao(&self) -> Result<Arc<Handle<Cliente>>, Erro> {
        let mut sessao = self.0.sessao.lock().await;
        if let Some(viva) = sessao.as_ref().filter(|s| !s.is_closed()) {
            return Ok(Arc::clone(viva));
        }
        *sessao = None;
        if let Some(parada) = self.0.senha_parada.lock().unwrap().clone() {
            return Err(parada);
        }
        let nova = match entra(&self.0.computador, &self.0.assinador).await {
            Err(e @ (Erro::SenhaRecusada | Erro::SenhaPerdida)) => {
                *self.0.senha_parada.lock().unwrap() = Some(e.clone());
                return Err(e);
            }
            entrou => Arc::new(entrou?),
        };
        *sessao = Some(Arc::clone(&nova));
        Ok(nova)
    }

    /// The version the `keep` there said on this session, if it was asked on it.
    pub(crate) fn versao_dita_em(&self, sessao: &Arc<Handle<Cliente>>) -> Option<(u32, u32, u32)> {
        let guardada = self.0.versao.lock().unwrap();
        guardada.as_ref().filter(|(s, _)| Weak::ptr_eq(s, &Arc::downgrade(sessao))).map(|(_, v)| *v)
    }

    pub(crate) fn guarda_versao(&self, sessao: &Arc<Handle<Cliente>>, versao: (u32, u32, u32)) {
        *self.0.versao.lock().unwrap() = Some((Arc::downgrade(sessao), versao));
    }

    /// A session that stopped answering is not handed out again.
    pub(crate) async fn esquece(&self, velha: &Arc<Handle<Cliente>>) {
        let mut sessao = self.0.sessao.lock().await;
        if sessao.as_ref().is_some_and(|s| Arc::ptr_eq(s, velha)) {
            *sessao = None;
        }
        let velha = Arc::clone(velha);
        tokio::spawn(async move {
            let _ = velha.disconnect(Disconnect::ByApplication, "", "").await;
        });
    }

    /// A new channel running `keep ponte` there, past its mark. For a tab, the daemon there is started when it is not
    /// running, as opening a tab in `keep` does.
    async fn ponte(&self, para: Para) -> Result<Ponte, Erro> {
        let sessao = self.sessao().await?;
        let c = &self.0.computador;
        let keep = c.keep.as_deref().unwrap_or("keep");
        let linha = match para {
            Para::Pergunta => comando_remoto(keep, &["ponte"]),
            Para::Aba(tocado) => comando_remoto(keep, &["ponte", "--subir", &format!("--cede={tocado}")]),
        };
        let aberta = tokio::time::timeout(ESPERA_PONTE, async {
            let canal = abre_canal(&sessao).await?;
            canal.exec(false, linha).await.map_err(|e| Erro::SemRede(e.to_string()))?;
            let (leitura, escrita) = canal.split();
            let mut leitor = Leitor::novo(leitura);
            let cede = leitor.marca(&c.nome).await?;
            Ok((leitor, escrita, cede))
        })
        .await;
        match aberta {
            Ok(Ok((leitor, escrita, cede))) => Ok(Ponte { leitor, escrita, sessao, cede }),
            Ok(Err(e)) => {
                if sessao.is_closed() {
                    self.esquece(&sessao).await;
                }
                Err(e)
            }
            Err(_) => {
                self.esquece(&sessao).await;
                Err(Erro::SemRede(format!("{} parou de responder", c.nome)))
            }
        }
    }
}

// ------------------------------------------------------------------------------------------------ a tab

/// What happens to an open tab, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Evento {
    /// The daemon put the attach on this tab (the same one, after a drop).
    Anexada(u32),
    /// The size the screen is drawn at from now on: another viewer's (the computer's window), which the phone draws
    /// as it is, or (0, 0) for the phone's own. Said before the `Tela` drawn at it.
    Grade(u16, u16),
    /// The tab's whole screen, its history included: painted over whatever was there.
    Tela(Vec<u8>),
    /// What the tab wrote since.
    Saida(Vec<u8>),
    /// The connection dropped, and the tab is being asked for again: why. Keys typed until the next `Tela` go
    /// nowhere: sent late, they could do what nobody means any more.
    Caiu(String),
    /// The tab ended there. Nothing more comes.
    Acabou,
    /// Nothing more comes, for this reason.
    Erro(Erro),
}

enum Pedido {
    Entrada(Vec<u8>),
    Tamanho(u16, u16),
    Fecha,
}

/// An open tab: what is typed and its size go to it; its events, to the function given to `anexa`. Dropping it
/// detaches.
pub struct Aba {
    pedidos: mpsc::UnboundedSender<Pedido>,
}

impl Aba {
    pub fn escreve(&self, bytes: Vec<u8>) {
        let _ = self.pedidos.send(Pedido::Entrada(bytes));
    }

    /// The tab's size here; 0×0 while the app is not on the screen, so that it does not shrink the tab for those
    /// who are looking at it.
    pub fn tamanho(&self, cols: u16, rows: u16) {
        let _ = self.pedidos.send(Pedido::Tamanho(cols, rows));
    }

    pub fn fecha(&self) {
        let _ = self.pedidos.send(Pedido::Fecha);
    }
}

/// The open tab's task: attach, relay, and when the channel drops, attach again (backing off from 1 s to 10 s, at
/// once when the network changes) until the tab ends, the computer refuses this device, or the `Aba` goes. Out of
/// sight for `DESCANSO`, it lets the channel go, and attaches again once the tab is on the screen.
///
/// The daemon fits a tab to the smallest viewer looking at it, so a phone that told its size would narrow the
/// computer's window on the same tab. The bridge of a Mac settles that there (`Ponte::cede`): it is told the phone's
/// size always, gives the tab the phone's width only while no window of the Mac shows it (since Keep 0.3.266), and
/// says the grid to draw (`ServerMsg::Fit`) when it is another than the phone's. With one that does not (a
/// Keep before 0.3.257, another system), while another viewer looks at the tab the phone tells no size (0×0, which
/// the daemon does not count) and draws the one that viewer set (`Evento::Grade`); alone on it, it tells its own. The
/// viewers are asked for every few seconds: a computer that comes to look takes the size back, by an attach made
/// again; one that leaves gives it to the phone.
async fn segura(
    c: Conexao,
    workspace: String,
    mut aba: u32,
    mut tamanho: (u16, u16),
    mut pedidos: mpsc::UnboundedReceiver<Pedido>,
    aviso: Box<dyn Fn(Evento) + Send + Sync>,
) {
    let mut rede = c.0.rede.subscribe();
    let mut espera = ESPERA_MIN;
    let mut tocado = tokio::time::Instant::now();
    let escondida = |t: (u16, u16)| t.0 == 0 || t.1 == 0;
    loop {
        rede.mark_unchanged();
        let mut descansa = false;
        let motivo = match c.ponte(Para::Aba(tocado.elapsed().as_secs())).await {
            Err(e @ (Erro::Recusado | Erro::SenhaRecusada | Erro::SenhaPerdida)) => return aviso(Evento::Erro(e)),
            Err(e) => Some(e.to_string()),
            Ok(Ponte { mut leitor, escrita, sessao: _sessao, cede }) => {
                // Another viewer's size, when one looks: what this attach draws at.
                let mut segue = match tamanho {
                    _ if cede => None,
                    (0, _) | (_, 0) => None,
                    _ => c.grade(&workspace, aba).await.filter(|g| g.2 > 0).map(|g| (g.0, g.1)),
                };
                let (cols, rows) = if segue.is_some() { (0, 0) } else { tamanho };
                let pedido = ClientMsg::Attach { workspace: workspace.clone(), tab: aba, cols, rows };
                if !cede {
                    aviso(Evento::Grade(segue.map_or(0, |g| g.0), segue.map_or(0, |g| g.1)));
                }
                let mut olha = tokio::time::interval(OLHA_OS_OUTROS);
                olha.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                olha.tick().await;
                let descanso = tokio::time::sleep(DESCANSO);
                tokio::pin!(descanso);
                match envia(&escrita, &pedido).await {
                    Err(e) => Some(e.to_string()),
                    Ok(()) => loop {
                        tokio::select! {
                            quadro = leitor.quadro() => match quadro {
                                Ok(Some(ServerMsg::Attached { tab })) => {
                                    aba = tab;
                                    aviso(Evento::Anexada(tab));
                                }
                                Ok(Some(ServerMsg::Repaint(tela))) => {
                                    espera = ESPERA_MIN;
                                    // Drawn again whole after the other viewer changed the size: at the size it set.
                                    if segue.is_some() {
                                        if let Some(g) = c.grade(&workspace, aba).await.map(|g| (g.0, g.1)).filter(|g| Some(*g) != segue) {
                                            segue = Some(g);
                                            aviso(Evento::Grade(g.0, g.1));
                                        }
                                    }
                                    aviso(Evento::Tela(tela));
                                }
                                Ok(Some(ServerMsg::Fit { cols, rows })) => aviso(Evento::Grade(cols, rows)),
                                Ok(Some(ServerMsg::Output(bytes))) => aviso(Evento::Saida(bytes)),
                                Ok(Some(ServerMsg::Ended)) => return aviso(Evento::Acabou),
                                Ok(Some(ServerMsg::Error(e))) => return aviso(Evento::Erro(Erro::Keepd(e))),
                                Ok(Some(_)) => {}
                                Ok(None) => break Some(leitor.explica(&c.0.computador.nome).to_string()),
                                Err(e) => break Some(e.to_string()),
                            },
                            pedido = pedidos.recv() => match pedido {
                                Some(Pedido::Entrada(bytes)) => {
                                    // What the terminal answers a program by itself (ESC first) is no touch.
                                    if bytes.first() != Some(&0x1b) {
                                        tocado = tokio::time::Instant::now();
                                    }
                                    if let Err(e) = envia(&escrita, &ClientMsg::Input(bytes)).await {
                                        break Some(e.to_string());
                                    }
                                }
                                Some(Pedido::Tamanho(cols, rows)) => {
                                    if escondida((cols, rows)) && !escondida(tamanho) {
                                        descanso.as_mut().reset(tokio::time::Instant::now() + DESCANSO);
                                    }
                                    tamanho = (cols, rows);
                                    if !escondida(tamanho) {
                                        tocado = tokio::time::Instant::now();
                                    }
                                    if segue.is_none() {
                                        if let Err(e) = envia(&escrita, &ClientMsg::Resize { cols, rows }).await {
                                            break Some(e.to_string());
                                        }
                                    }
                                }
                                Some(Pedido::Fecha) | None => {
                                    let _ = escrita.close().await;
                                    return;
                                }
                            },
                            _ = olha.tick(), if !cede && !escondida(tamanho) => {
                                let Some((_, _, vendo)) = c.grade(&workspace, aba).await else { continue };
                                if segue.is_some() && vendo <= 1 {
                                    // Alone on it now: the phone's own size.
                                    segue = None;
                                    aviso(Evento::Grade(0, 0));
                                    if let Err(e) = envia(&escrita, &ClientMsg::Resize { cols: tamanho.0, rows: tamanho.1 }).await {
                                        break Some(e.to_string());
                                    }
                                } else if segue.is_none() && vendo >= 2 {
                                    // Someone else looks: attached again without a size, to draw at theirs.
                                    let _ = escrita.close().await;
                                    break None;
                                }
                            }
                            _ = rede.changed() => break Some("a rede deste aparelho mudou".to_string()),
                            () = &mut descanso, if escondida(tamanho) => {
                                let _ = escrita.close().await;
                                descansa = true;
                                break None;
                            }
                        }
                    },
                }
            }
        };
        if descansa {
            // Nothing attached until the tab is on the screen again; what is typed meanwhile goes nowhere.
            loop {
                match pedidos.recv().await {
                    Some(Pedido::Tamanho(cols, rows)) if !escondida((cols, rows)) => {
                        tamanho = (cols, rows);
                        tocado = tokio::time::Instant::now();
                        break;
                    }
                    Some(Pedido::Tamanho(..) | Pedido::Entrada(_)) => {}
                    Some(Pedido::Fecha) | None => return,
                }
            }
            espera = ESPERA_MIN;
            continue;
        }
        let Some(motivo) = motivo else { continue };
        aviso(Evento::Caiu(motivo));
        // The wait, with what is typed meanwhile thrown away and the size kept; a network change cuts it short.
        let ate = tokio::time::sleep(espera);
        tokio::pin!(ate);
        loop {
            tokio::select! {
                _ = &mut ate => break,
                _ = rede.changed() => break,
                pedido = pedidos.recv() => match pedido {
                    Some(Pedido::Tamanho(cols, rows)) => tamanho = (cols, rows),
                    Some(Pedido::Entrada(_)) => {}
                    Some(Pedido::Fecha) | None => return,
                },
            }
        }
        espera = (espera * 2).min(ESPERA_MAX);
    }
}

// ------------------------------------------------------------------------------------------------ pairing

/// Pair with the computer whose code this is: logged in with the code's one-use key (its host key checked against
/// the code's), the device's public key is handed to `keep host aceitar-aparelho` there, which puts it in its
/// `authorized_keys`. The app has shown the person the fingerprint before calling this.
///
/// An sshd that takes only a password takes no one-use key either: without `senha` that is `Erro::SoSenha`, and the
/// app asks the person for it. With it, the login is the password's, `aceitar-aparelho --pela-senha` finds the pairing
/// there by the one-use key, and the computer comes back with the password sealed, for every login after.
pub async fn parear(
    codigo: &Codigo,
    assinador: Arc<dyn Assinador>,
    nome_do_aparelho: &str,
    senha: Option<&str>,
) -> Result<Computador, Erro> {
    let semente = codigo
        .semente
        .ok_or_else(|| Erro::Outro("este código não traz a chave de pareamento: gere outro com keep host parear".into()))?;
    let mut computador = Computador::de_codigo(codigo);
    let blob = blob_do_aparelho(&assinador).await?;
    let linha = linha_de_chave(&blob, &limpa_comentario(nome_do_aparelho))
        .ok_or_else(|| Erro::Outro("a chave deste aparelho não é de um tipo conhecido".into()))?;
    let mut sessao = conecta(&computador, &assinador).await?;
    let temporaria = Ed25519Keypair::from_seed(&semente);
    let comando = match senha {
        None => {
            let chave = PrivateKeyWithHashAlg::new(Arc::new(PrivateKey::from(temporaria)), None);
            match tokio::time::timeout(ESPERA_PONTE, sessao.authenticate_publickey(computador.usuario.as_str(), chave)).await {
                Ok(Ok(r)) if r.success() => {}
                Ok(Ok(AuthResult::Failure { remaining_methods, .. })) if so_senha(&remaining_methods) => {
                    let _ = sessao.disconnect(Disconnect::ByApplication, "", "").await;
                    return Err(Erro::SoSenha);
                }
                Ok(Ok(_)) => {
                    return Err(Erro::Outro(
                        "o computador não aceitou o código: ele vale uma vez, por 10 minutos, enquanto o keep host parear \
                         está aberto; gere outro"
                            .into(),
                    ));
                }
                Ok(Err(e)) => return Err(Erro::SemRede(e.to_string())),
                Err(_) => return Err(Erro::SemRede(format!("{} parou de responder", computador.nome))),
            }
            // The one-use key runs `aceitar-aparelho` whatever is asked (its forced command); this names it all the same.
            "keep host aceitar-aparelho".to_string()
        }
        Some(senha) => {
            if !com_senha(&mut sessao, &computador.usuario, senha, None).await? {
                let _ = sessao.disconnect(Disconnect::ByApplication, "", "").await;
                return Err(Erro::SenhaRecusada);
            }
            computador.senha = Some(sela(&assinador, senha).await?);
            let publica: String = temporaria.public.0.iter().map(|b| format!("{b:02x}")).collect();
            comando_remoto(computador.keep.as_deref().unwrap_or("keep"), &["host", "aceitar-aparelho", "--pela-senha", &publica])
        }
    };
    let feito = tokio::time::timeout(ESPERA_PONTE, async {
        let mut canal = abre_canal(&sessao).await?;
        canal.exec(false, comando.as_str()).await.map_err(|e| Erro::SemRede(e.to_string()))?;
        canal.data(format!("{linha}\n").as_bytes()).await.map_err(|e| Erro::SemRede(e.to_string()))?;
        canal.eof().await.map_err(|e| Erro::SemRede(e.to_string()))?;
        let (mut saida, mut erro, mut codigo) = (Vec::new(), Vec::new(), None);
        while let Some(msg) = canal.wait().await {
            match msg {
                ChannelMsg::Data { data } if saida.len() < 4096 => saida.extend_from_slice(&data),
                ChannelMsg::ExtendedData { data, .. } if erro.len() < 4096 => erro.extend_from_slice(&data),
                ChannelMsg::ExitStatus { exit_status } => codigo = Some(exit_status),
                ChannelMsg::Close => break,
                _ => {}
            }
        }
        Ok::<_, Erro>((saida, erro, codigo))
    })
    .await;
    let _ = sessao.disconnect(Disconnect::ByApplication, "", "").await;
    let (saida, erro, codigo) = feito.map_err(|_| Erro::SemRede(format!("{} parou de responder", computador.nome)))??;
    let esperado = format!("ok {}", impressao_digital(&blob));
    if codigo == Some(0) && String::from_utf8_lossy(&saida).lines().any(|l| l.trim() == esperado) {
        return Ok(computador);
    }
    let disse = String::from_utf8_lossy(&erro).trim().trim_start_matches("keep: ").to_string();
    Err(Erro::Outro(if disse.is_empty() { "o computador não guardou a chave deste aparelho".into() } else { disse }))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn computador(enderecos: &[&str]) -> Computador {
        Computador {
            nome: "estudio".into(),
            nome_de_la: None,
            usuario: "ana".into(),
            porta: 22,
            enderecos: enderecos.iter().map(|e| e.to_string()).collect(),
            chave_do_host: Vec::new(),
            keep: None,
            senha: None,
        }
    }

    #[test]
    fn sem_o_tailscale_aqui_a_falha_diz_para_liga_lo() {
        let os_dois = computador(&["100.99.7.10", "192.168.0.20"]);
        let dica = dica_do_tailscale(&os_dois, |_| false).expect("a dica");
        assert!(dica.contains("Tailscale") && dica.contains("estudio"), "{dica}");
        // Tailscale on here: the computer itself did not answer, and the hint would mislead.
        assert_eq!(dica_do_tailscale(&os_dois, |e| e == "100.99.7.10"), None);
        // No Tailscale address to go to, or a name instead of one: nothing to say.
        assert_eq!(dica_do_tailscale(&computador(&["192.168.0.20", "estudio.local"]), |_| false), None);
        // 100.128.0.1 is past Tailscale's range.
        assert_eq!(dica_do_tailscale(&computador(&["100.128.0.1"]), |_| false), None);
        assert!(dica_do_tailscale(&computador(&["100.64.0.1"]), |_| false).is_some());
    }

    /// A device whose Tailscale is coming up for a while more.
    struct Subindo(std::time::Instant);

    impl Assinador for Subindo {
        fn ponto_publico(&self) -> Result<Vec<u8>, String> {
            unreachable!()
        }
        fn assina(&self, _: &[u8]) -> Result<Vec<u8>, String> {
            unreachable!()
        }
        fn sela(&self, _: &[u8]) -> Result<Vec<u8>, String> {
            unreachable!()
        }
        fn abre(&self, _: &[u8]) -> Result<Vec<u8>, String> {
            unreachable!()
        }
        fn tailscale_sobe(&self) -> Duration {
            self.0.saturating_duration_since(std::time::Instant::now())
        }
    }

    #[tokio::test]
    async fn com_o_tailscale_subindo_a_conexao_espera_por_ele_e_tenta_os_outros_enderecos() {
        let local = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let agora = std::time::Instant::now();
        let por = |ms| -> Arc<dyn Assinador> { Arc::new(Subindo(agora + Duration::from_millis(ms))) };
        let mut c = computador(&["100.64.0.1", "127.0.0.1"]);
        c.porta = local.local_addr().unwrap().port();
        c.chave_do_host = [b"\0\0\0\x0bssh-ed25519\0\0\0\x20".as_slice(), &[7; 32]].concat();
        // Off: the computer's own network is tried at once, not after Tailscale's address gave up.
        let subindo = por(60_000);
        tokio::select! {
            r = tokio::time::timeout(Duration::from_secs(2), local.accept()) => assert!(r.is_ok(), "o endereço local não foi tentado"),
            _ = conecta_por(&c, &subindo, |_| false) => panic!("a falha foi dita com o Tailscale subindo"),
        }
        // Nothing answers at any address (port 0 fails at once): the failure waits until Tailscale is up, and no more.
        c.porta = 0;
        let sobe_em = std::time::Instant::now() + Duration::from_millis(600);
        assert!(conecta_por(&c, &por(60_000), |_| std::time::Instant::now() >= sobe_em).await.is_err());
        let dita_em = std::time::Instant::now();
        assert!(dita_em >= sobe_em && dita_em < sobe_em + Duration::from_secs(3), "{:?}", dita_em - agora);
        // It never came up: said once its time is over.
        let Err(e) = conecta_por(&c, &por(0), |_| false).await else { panic!("conectou a nada") };
        assert!(e.to_string().contains("Tailscale"), "{e}");
    }

    #[test]
    fn a_rota_ao_proprio_computador_nao_e_a_do_tailscale() {
        assert!(!pela_tailscale("127.0.0.1", 22));
    }
}

