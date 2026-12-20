//! The app's core against a real sshd: one of the test's own, run as you on 127.0.0.1 with keys of its own (as
//! tools/remoto-test.sh does for `keep`), with this repository's `keep` and `keepd` behind it, on a daemon of the
//! test's own. Nothing of yours is touched: not your `authorized_keys`, not your daemon (checked by its pid before
//! any tab is opened).
//!
//! Needs `keep` and `keepd` built at the repository's root; tools/android-test.sh builds them and runs this.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use keep_android_nucleo::{
    Assinador, Aba, Codigo, Computador, Conexao, Erro, Evento, Fim, Novidade, Vigia, assistente, le_codigo, le_seguida,
    nova_senha, parear,
};
use russh::MethodKind;
use serde_json::json;
use keep_proto::pareamento::{impressao_digital, le_linha_de_chave, linha_de_chave};
use russh::keys::ssh_key::private::Ed25519Keypair;
use ring::rand::SystemRandom;
use ring::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair};
use tokio::sync::mpsc;

mod so_senha;

// ------------------------------------------------------------------------------------------------ the device

/// The Keystore's stand-in: a P-256 key in memory, signing in DER as `SHA256withECDSA` does. Counts its signatures.
struct ChaveDeTeste {
    par: EcdsaKeyPair,
    rng: SystemRandom,
    assinaturas: AtomicUsize,
}

impl ChaveDeTeste {
    fn nova() -> Arc<ChaveDeTeste> {
        let rng = SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng).unwrap();
        let par = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, pkcs8.as_ref(), &rng).unwrap();
        Arc::new(ChaveDeTeste { par, rng, assinaturas: AtomicUsize::new(0) })
    }

    fn blob(&self) -> Vec<u8> {
        keep_android_nucleo::assinatura::blob_publico(self.par.public_key().as_ref()).unwrap()
    }
}

impl Assinador for ChaveDeTeste {
    fn ponto_publico(&self) -> Result<Vec<u8>, String> {
        Ok(self.par.public_key().as_ref().to_vec())
    }

    fn assina(&self, dados: &[u8]) -> Result<Vec<u8>, String> {
        self.assinaturas.fetch_add(1, Ordering::SeqCst);
        self.par.sign(&self.rng, dados).map(|s| s.as_ref().to_vec()).map_err(|e| e.to_string())
    }

    // The Keystore's AES as the tests have it: reversible, and never the password as it was.
    fn sela(&self, dados: &[u8]) -> Result<Vec<u8>, String> {
        Ok([b"selado:".as_slice(), &dados.iter().map(|b| b ^ 0x5a).collect::<Vec<_>>()].concat())
    }

    fn abre(&self, selado: &[u8]) -> Result<Vec<u8>, String> {
        selado.strip_prefix(b"selado:").map(|d| d.iter().map(|b| b ^ 0x5a).collect()).ok_or_else(|| "não é selado".into())
    }
}

// ------------------------------------------------------------------------------------------------ the computer

fn binario(nome: &str) -> PathBuf {
    let dir = std::env::var_os("KEEP_TESTE_BIN")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../target/debug"));
    dir.join(nome)
        .canonicalize()
        .unwrap_or_else(|_| panic!("falta {nome} em {}: rode tools/android-test.sh, que compila keep e keepd", dir.display()))
}

fn porta_livre() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// An sshd of the test's own, and the daemon its sessions reach.
struct Servidor {
    dir: PathBuf,
    porta: u16,
    sshd: Child,
}

impl Servidor {
    fn novo(nome: &str) -> Servidor {
        Servidor::novo_com(nome, "")
    }

    /// One whose sshd_config has `extra` too.
    fn novo_com(nome: &str, extra: &str) -> Servidor {
        // Short: a socket's path has room for about a hundred bytes.
        let dir = PathBuf::from(format!("/tmp/keep-and-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("config")).unwrap();
        std::fs::set_permissions(&dir, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
        gera_chave(&dir.join("host"));
        std::fs::write(dir.join("authorized_keys"), "").unwrap();
        let porta = porta_livre();
        let ambiente: Vec<String> = ambiente_de(&dir).iter().map(|(k, v)| format!("{k}={v}")).collect();
        let config = format!(
            "Port {porta}\nListenAddress 127.0.0.1\nHostKey {d}/host\nAuthorizedKeysFile {d}/authorized_keys\n\
             PidFile {d}/sshd.pid\nUsePAM no\nStrictModes no\nPasswordAuthentication no\n\
             KbdInteractiveAuthentication no\nPubkeyAuthentication yes\nSetEnv {}\nLogLevel ERROR\n{extra}",
            ambiente.join(" "),
            d = dir.display(),
        );
        std::fs::write(dir.join("sshd_config"), config).unwrap();
        // The AI's home and Keychain there, the test's: the real ones are never reached (`keep ia` refuses the real
        // Keychain in a home of a test's). The Keychain as `security` answers the core: one file per item.
        std::fs::create_dir_all(dir.join("ia")).unwrap();
        std::fs::create_dir_all(dir.join("chaveiro")).unwrap();
        let security = format!(
            "#!/bin/sh\nOP=\"$1\"; S=; X=\nif [ \"$OP\" = -i ]; then\n  IFS= read -r L; OP=${{L%% *}}\n  \
             S=$(printf %s \"$L\" | sed -n 's/.* -s \"\\([^\"]*\\)\".*/\\1/p')\n  \
             X=$(printf %s \"$L\" | sed -n 's/.* -X \"\\([0-9a-fA-F]*\\)\".*/\\1/p')\nelse\n  \
             while [ $# -gt 0 ]; do case \"$1\" in -s) shift; S=\"$1\";; -X) shift; X=\"$1\";; esac; shift; done\nfi\n\
             F=\"{d}/chaveiro/$S\"\n\
             if [ \"$OP\" = add-generic-password ]; then printf %s \"$X\" | xxd -r -p > \"$F\"; exit 0; fi\n\
             [ -f \"$F\" ] || exit 44\n[ \"$OP\" = delete-generic-password ] && {{ rm -f \"$F\"; exit 0; }}\ncat \"$F\"\n",
            d = dir.display(),
        );
        std::fs::write(dir.join("security"), security).unwrap();
        std::fs::set_permissions(dir.join("security"), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let log = std::fs::File::create(dir.join("sshd.log")).unwrap();
        let sshd = Command::new("/usr/sbin/sshd")
            .args(["-D", "-e", "-f"])
            .arg(dir.join("sshd_config"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(log)
            .spawn()
            .expect("/usr/sbin/sshd");
        let fim = Instant::now() + Duration::from_secs(10);
        while TcpStream::connect(("127.0.0.1", porta)).is_err() {
            assert!(Instant::now() < fim, "o sshd de teste não abriu a porta: {}", std::fs::read_to_string(dir.join("sshd.log")).unwrap_or_default());
            std::thread::sleep(Duration::from_millis(50));
        }
        Servidor { dir, porta, sshd }
    }

    /// `keep` here, on the test's daemon.
    fn keep(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(binario("keep"));
        cmd.args(args)
            .env("KEEP_SOCKET", self.dir.join("k.sock"))
            .env("KEEPD_BIN", binario("keepd"))
            .env("SHELL", "/bin/sh")
            .env("HISTFILE", self.dir.join("historico"))
            .env("XDG_CONFIG_HOME", self.dir.join("config"))
            .env("KEEP_RESTAURO_ESTADO", self.dir.join("restauro"))
            .env("KEEP_STATE_DIR", self.dir.join("estado"))
            // A person in a terminal outside the Keep: `keep host parear` refuses a tab's or an AI's environment.
            .env_remove("KEEP_WORKSPACE")
            .env_remove("CLAUDECODE")
            .stdin(Stdio::null());
        cmd
    }

    /// `keep host parear` as a person runs it, for the sshd on `porta`, on the test's `authorized_keys`: running (it
    /// waits for the device), what it says after its code, and the code.
    fn parear_la(&self, porta: u16) -> (Child, std::io::Lines<BufReader<ChildStdout>>, Codigo) {
        let mut parear_la = self
            .keep(&["host", "parear", "--sem-qr", "--porta", &porta.to_string(), "--endereco", "127.0.0.1"])
            .args(["--chaves"])
            .arg(self.dir.join("authorized_keys"))
            .arg("--chave-do-host")
            .arg(self.dir.join("host.pub"))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut linhas = BufReader::new(parear_la.stdout.take().unwrap()).lines();
        let texto = loop {
            match linhas.next() {
                Some(Ok(l)) if l.starts_with("keep-parear:") => break l,
                Some(Ok(_)) => {}
                _ => {
                    let mut erro = String::new();
                    let _ = parear_la.stderr.take().unwrap().read_to_string(&mut erro);
                    panic!("keep host parear não mostrou o código: {erro}");
                }
            }
        };
        (parear_la, linhas, le_codigo(&texto).unwrap())
    }

    /// A workspace of the test's daemon (started by this), and its pid.
    fn workspace(&self, nome: &str) -> u32 {
        let feito = self.keep(&["new", nome]).output().unwrap();
        assert!(feito.status.success(), "keep new: {}", String::from_utf8_lossy(&feito.stderr));
        self.pid_do_daemon().expect("o daemon de teste não está rodando")
    }

    /// The `estado` of the tab `aba` of `workspace` (idle, running, exited), as `keep ls --json` says it here.
    fn estado_da(&self, workspace: &str, aba: u32) -> Option<String> {
        let saida = self.keep(&["ls", "--json"]).output().ok()?;
        let v: serde_json::Value = serde_json::from_slice(&saida.stdout).ok()?;
        v["abas"].as_array()?.iter()
            .find(|a| a["workspace"] == workspace && a["aba"] == aba)
            .and_then(|a| a["estado"].as_str().map(str::to_string))
    }

    /// The grid of the tab `aba` of `workspace`, as this computer has it: columns by lines.
    fn tamanho_da(&self, workspace: &str, aba: u32) -> (u64, u64) {
        let saida = self.keep(&["ls", "--json"]).output().unwrap();
        let v: serde_json::Value = serde_json::from_slice(&saida.stdout).unwrap();
        let t = v["abas"].as_array().unwrap().iter()
            .find(|a| a["workspace"] == workspace && a["aba"] == aba)
            .map(|a| a["tamanho"].clone())
            .unwrap_or_default();
        (t["colunas"].as_u64().unwrap_or(0), t["linhas"].as_u64().unwrap_or(0))
    }

    /// Until the tab is on that grid, and how long it took.
    async fn ate_o_tamanho(&self, workspace: &str, aba: u32, grade: (u64, u64)) -> Duration {
        let antes = Instant::now();
        while self.tamanho_da(workspace, aba) != grade {
            assert!(antes.elapsed() < Duration::from_secs(10), "{:?} e não {grade:?}", self.tamanho_da(workspace, aba));
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        antes.elapsed()
    }

    /// This computer's window on a tab, of 120×40: an app's, on the screen while the file `showing` of the folder says
    /// so, or (none) a `keep` in a terminal.
    fn janela(&self, workspace: &str, aba: u32, pasta: Option<&Path>) -> Janela {
        let cliente = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../tools/android-e2e-cliente.py");
        let mut cmd = Command::new("python3");
        cmd.arg(cliente).arg(binario("keep")).args([workspace, &aba.to_string(), "120", "40"]);
        if let Some(pasta) = pasta {
            std::fs::create_dir_all(pasta).unwrap();
            std::fs::write(pasta.join("showing"), "1").unwrap();
            cmd.arg(pasta);
        }
        cmd.env("KEEP_SOCKET", self.dir.join("k.sock")).env("KEEPD_BIN", binario("keepd"));
        Janela(cmd.env_remove("SSH_CONNECTION").stdin(Stdio::null()).spawn().unwrap())
    }

    /// This computer idle for so many seconds.
    fn ocioso(&self, segundos: u32) {
        std::fs::write(self.dir.join("ocioso"), segundos.to_string()).unwrap();
    }

    fn pid_do_daemon(&self) -> Option<u32> {
        let saida = self.keep(&["ls", "--json"]).output().ok()?;
        let v: serde_json::Value = serde_json::from_slice(&saida.stdout).ok()?;
        v["daemon"]["pid"].as_u64().filter(|p| *p > 1).map(|p| p as u32)
    }

    fn chave_do_host(&self) -> Vec<u8> {
        le_linha_de_chave(&std::fs::read_to_string(self.dir.join("host.pub")).unwrap()).unwrap().0
    }

    /// The device's key put in `authorized_keys` as pairing puts it.
    fn autoriza(&self, chave: &ChaveDeTeste) {
        let linha = format!("restrict {}\n", linha_de_chave(&chave.blob(), "keep-aparelho:teste").unwrap());
        std::fs::write(self.dir.join("authorized_keys"), linha).unwrap();
    }

    fn computador(&self, porta: u16) -> Computador {
        Computador {
            nome: "computador-de-teste".into(),
            nome_de_la: None,
            usuario: usuario(),
            porta,
            enderecos: vec!["127.0.0.1".into()],
            chave_do_host: self.chave_do_host(),
            keep: Some(binario("keep").to_string_lossy().into_owned()),
            senha: None,
        }
    }
}

/// A window of the computer's (`Servidor::janela`), gone when dropped.
struct Janela(Child);

impl Drop for Janela {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Drop for Servidor {
    fn drop(&mut self) {
        if let Some(pid) = self.pid_do_daemon() {
            let _ = Command::new("kill").arg(pid.to_string()).status();
            let fim = Instant::now() + Duration::from_secs(5);
            while Command::new("kill").args(["-0", &pid.to_string()]).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
                && Instant::now() < fim
            {
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        let _ = self.sshd.kill();
        let _ = self.sshd.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// What the test's sshd sets for every session (its `SetEnv`), and the password one too: the test's daemon and files,
/// never yours.
fn ambiente_de(dir: &Path) -> Vec<(String, String)> {
    let d = dir.display();
    [
        ("KEEP_SOCKET", format!("{d}/k.sock")),
        ("KEEPD_BIN", binario("keepd").display().to_string()),
        ("SHELL", "/bin/sh".into()),
        ("HISTFILE", format!("{d}/historico")),
        ("KEEP_ANEXOS", format!("{d}/anexos")),
        ("KEEP_RESTAURO_ESTADO", format!("{d}/restauro")),
        ("KEEP_STATE_DIR", format!("{d}/estado")),
        ("KEEP_STATUS_DIR", format!("{d}/status")),
        ("XDG_CACHE_HOME", format!("{d}/cache")),
        ("KEEP_IA_HOME", format!("{d}/ia")),
        ("KEEP_IA_SECURITY", format!("{d}/security")),
        ("KEEP_AUTHORIZED_KEYS", format!("{d}/authorized_keys")),
        ("KEEP_CHAVE_DO_HOST", format!("{d}/host.pub")),
        ("XDG_CONFIG_HOME", format!("{d}/config")),
        ("KEEP_MEMORIA_TESTE", format!("{d}/memoria.json")),
        // How long this computer has been idle, in place of yours.
        ("KEEP_CONTINUAR_OCIOSO_S", format!("{d}/ocioso")),
        ("_ZO_DATA_DIR", format!("{d}/zoxide")),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect()
}

fn gera_chave(arquivo: &Path) {
    let feito = Command::new("ssh-keygen").args(["-q", "-t", "ed25519", "-N", "", "-C", "teste", "-f"]).arg(arquivo).status().unwrap();
    assert!(feito.success());
}

fn usuario() -> String {
    String::from_utf8(Command::new("id").arg("-un").output().unwrap().stdout).unwrap().trim().to_string()
}

/// The gate: the daemon the core reaches through the test's sshd is the test's, never yours, before any tab is
/// opened or typed into.
async fn confere_o_daemon(conexao: &Conexao, servidor: &Servidor, pid: u32) -> Vec<keep_android_nucleo::WorkspaceInfo> {
    let (info, workspaces) = conexao.lista().await.expect("a lista pelo sshd de teste");
    assert_eq!(info.pid, pid, "a sessão do sshd de teste chegou a outro daemon; nada foi anexado");
    assert!(servidor.dir.join("k.sock").exists());
    workspaces
}

fn aba_de(workspaces: &[keep_android_nucleo::WorkspaceInfo], nome: &str) -> u32 {
    workspaces.iter().find(|w| w.name == nome).unwrap_or_else(|| panic!("sem o workspace {nome}")).tabs[0].id
}

// ------------------------------------------------------------------------------------------------ a password only

impl Servidor {
    /// The computer behind an sshd that takes only a password (so_senha), asked for as `metodo` says, with this
    /// one's host key and environment.
    async fn so_senha(&self, metodo: MethodKind, senha: &str) -> so_senha::SoSenha {
        let ouvinte = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut ambiente = vec![
            ("HOME".to_string(), std::env::var("HOME").unwrap_or_default()),
            ("USER".to_string(), usuario()),
            ("LOGNAME".to_string(), usuario()),
            ("PATH".to_string(), "/usr/bin:/bin:/usr/sbin:/sbin".to_string()),
        ];
        ambiente.extend(ambiente_de(&self.dir));
        so_senha::sobe(ouvinte, &self.dir.join("host"), metodo, senha, ambiente)
    }
}

// ------------------------------------------------------------------------------------------------ the network

/// A hop between the app and the sshd that the test can cut, as a network that goes: at once (`corta`), or
/// silently, the connections left open and nothing passing (`congela`), as TCP sees a Wi-Fi left behind.
struct Rede {
    porta: u16,
    conexoes: Arc<Mutex<Vec<(TcpStream, Arc<AtomicBool>)>>>,
}

impl Rede {
    fn nova(destino: u16) -> Rede {
        let ouvinte = TcpListener::bind("127.0.0.1:0").unwrap();
        let porta = ouvinte.local_addr().unwrap().port();
        let conexoes: Arc<Mutex<Vec<(TcpStream, Arc<AtomicBool>)>>> = Arc::default();
        let lista = Arc::clone(&conexoes);
        std::thread::spawn(move || {
            for entrada in ouvinte.incoming() {
                let Ok(a) = entrada else { continue };
                let Ok(b) = TcpStream::connect(("127.0.0.1", destino)) else { continue };
                let parada = Arc::new(AtomicBool::new(false));
                let mut lista = lista.lock().unwrap();
                lista.push((a.try_clone().unwrap(), Arc::clone(&parada)));
                lista.push((b.try_clone().unwrap(), Arc::clone(&parada)));
                passa(a.try_clone().unwrap(), b.try_clone().unwrap(), Arc::clone(&parada));
                passa(b, a, parada);
            }
        });
        Rede { porta, conexoes }
    }

    fn corta(&self) {
        for (s, _) in self.conexoes.lock().unwrap().drain(..) {
            let _ = s.shutdown(Shutdown::Both);
        }
    }

    fn congela(&self) {
        for (_, parada) in self.conexoes.lock().unwrap().drain(..) {
            parada.store(true, Ordering::SeqCst);
        }
    }
}

fn passa(mut de: TcpStream, mut para: TcpStream, parada: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        let mut buf = [0u8; 16 * 1024];
        loop {
            let n = match de.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            // Frozen: what comes is swallowed, and the connection stays open.
            if parada.load(Ordering::SeqCst) {
                continue;
            }
            if para.write_all(&buf[..n]).is_err() {
                break;
            }
        }
        if !parada.load(Ordering::SeqCst) {
            let _ = para.shutdown(Shutdown::Both);
        }
    });
}

// ------------------------------------------------------------------------------------------------ a tab's events

struct Eventos {
    rx: mpsc::UnboundedReceiver<Evento>,
    /// What the tab wrote, since the last `Tela` or `ate`.
    texto: String,
}

fn anexa(conexao: &Conexao, workspace: &str, aba: u32) -> (Aba, Eventos) {
    let (tx, rx) = mpsc::unbounded_channel();
    let aba = conexao.anexa(workspace, aba, 80, 24, move |e| {
        let _ = tx.send(e);
    });
    (aba, Eventos { rx, texto: String::new() })
}

impl Eventos {
    /// Events until one that `fim` takes, within `segundos`; the screen's text kept, a repaint's included.
    async fn ate(&mut self, segundos: u64, fim: impl Fn(&Evento, &str) -> bool) -> Evento {
        let limite = tokio::time::Instant::now() + Duration::from_secs(segundos);
        loop {
            let e = match tokio::time::timeout_at(limite, self.rx.recv()).await {
                Ok(Some(e)) => e,
                Ok(None) => panic!("a aba parou de mandar eventos; texto: {:?}", self.texto),
                Err(_) => panic!("{segundos} s sem o evento esperado; texto: {:?}", self.texto),
            };
            match &e {
                Evento::Tela(b) => self.texto = String::from_utf8_lossy(b).into_owned(),
                Evento::Saida(b) => self.texto.push_str(&String::from_utf8_lossy(b)),
                _ => {}
            }
            if fim(&e, &self.texto) {
                return e;
            }
        }
    }
}

// ------------------------------------------------------------------------------------------------ the tests

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn o_codigo_pareia_e_a_aba_se_abre() {
    let servidor = Servidor::novo("par");
    let workspace = format!("teste-{}", std::process::id());
    let pid = servidor.workspace(&workspace);

    // `keep host parear` as a person runs it, on the test's sshd and authorized_keys.
    let (mut parear_la, linhas, codigo) = servidor.parear_la(servidor.porta);
    assert_eq!(codigo.chave_do_host, servidor.chave_do_host(), "the code pins this computer's host key");
    assert_eq!(codigo.impressao_digital(), impressao_digital(&servidor.chave_do_host()));
    // The one-use key's public half (`tk`, for a `keep` that hands the key to the system's ssh) is the seed's.
    let semente = codigo.semente.expect("a semente");
    assert_eq!(codigo.publica_temporaria, Some(Ed25519Keypair::from_seed(&semente).public.0));

    let chave = ChaveDeTeste::nova();
    let computador = parear(&codigo, chave.clone(), "Telefone de teste", None).await.expect("o pareamento");
    assert_eq!(computador.chave_do_host, servidor.chave_do_host());
    // `keep host parear` saw it, and went.
    let resto: Vec<String> = linhas.map_while(Result::ok).collect();
    assert!(resto.iter().any(|l| l.starts_with("Pareado: keep-aparelho:Telefone-de-teste")), "{resto:?}");
    assert!(parear_la.wait().unwrap().success());
    let chaves = std::fs::read_to_string(servidor.dir.join("authorized_keys")).unwrap();
    let linha = linha_de_chave(&chave.blob(), "keep-aparelho:Telefone-de-teste").unwrap();
    assert_eq!(chaves, format!("restrict {linha}\n"), "only the device's key, restricted; the one-use key gone");
    // The code was good once.
    match parear(&codigo, ChaveDeTeste::nova(), "outro", None).await {
        Err(Erro::Outro(e)) => assert!(e.contains("vale uma vez"), "{e}"),
        outro => panic!("um código usado pareou de novo: {outro:?}"),
    }

    let conexao = Conexao::nova(computador, chave.clone());
    let workspaces = confere_o_daemon(&conexao, &servidor, pid).await;
    let aba = aba_de(&workspaces, &workspace);
    let (aberta, mut eventos) = anexa(&conexao, &workspace, aba);
    assert_eq!(eventos.ate(15, |e, _| matches!(e, Evento::Anexada(_))).await, Evento::Anexada(aba));
    eventos.ate(15, |e, _| matches!(e, Evento::Tela(_))).await;
    // The shell there runs what is typed here: the sum is its, not an echo of the keys.
    aberta.escreve(b"echo marca-$((40+2))\r".to_vec());
    eventos.ate(15, |_, t| t.contains("marca-42")).await;
    aberta.fecha();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_aba_volta_quando_a_rede_cai() {
    let servidor = Servidor::novo("rede");
    let workspace = format!("rede-{}", std::process::id());
    let pid = servidor.workspace(&workspace);
    let chave = ChaveDeTeste::nova();
    servidor.autoriza(&chave);
    let rede = Rede::nova(servidor.porta);
    let conexao = Conexao::nova(servidor.computador(rede.porta), chave);
    let aba = aba_de(&confere_o_daemon(&conexao, &servidor, pid).await, &workspace);
    let (aberta, mut eventos) = anexa(&conexao, &workspace, aba);
    eventos.ate(15, |e, _| matches!(e, Evento::Tela(_))).await;
    aberta.escreve(b"echo um-$((1+1))\r".to_vec());
    eventos.ate(15, |_, t| t.contains("um-2")).await;

    // Cut: the drop is said, the keys typed meanwhile go nowhere, and the tab comes back with its screen.
    rede.corta();
    eventos.ate(15, |e, _| matches!(e, Evento::Caiu(_))).await;
    aberta.escreve(b"echo perdido-$((3+3))\r".to_vec());
    let tela = eventos.ate(20, |e, _| matches!(e, Evento::Tela(_))).await;
    let Evento::Tela(tela) = tela else { unreachable!() };
    assert!(String::from_utf8_lossy(&tela).contains("um-2"), "the screen came back as it was");
    aberta.escreve(b"echo dois-$((2+2))\r".to_vec());
    eventos.ate(15, |_, t| t.contains("dois-4")).await;
    assert!(!eventos.texto.contains("perdido-6"), "a key typed while the network was down reached the tab");

    // Silent: nothing closes, and the phone says its network changed; the tab does not wait for the keepalive.
    rede.congela();
    let antes = Instant::now();
    conexao.rede_mudou();
    eventos.ate(5, |e, _| matches!(e, Evento::Caiu(_))).await;
    eventos.ate(10, |e, _| matches!(e, Evento::Tela(_))).await;
    assert!(antes.elapsed() < Duration::from_secs(10), "took {:?}", antes.elapsed());
    aberta.escreve(b"echo tres-$((3+3))\r".to_vec());
    eventos.ate(15, |_, t| t.contains("tres-6")).await;
    aberta.fecha();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn o_tamanho_da_aba_e_do_computador_so_enquanto_ele_esta_em_uso() {
    let servidor = Servidor::novo("tam");
    let workspace = format!("tam-{}", std::process::id());
    let pid = servidor.workspace(&workspace);
    let chave = ChaveDeTeste::nova();
    servidor.autoriza(&chave);
    let conexao = Conexao::nova(servidor.computador(servidor.porta), chave);
    let aba = aba_de(&confere_o_daemon(&conexao, &servidor, pid).await, &workspace);

    // The tab on the computer's screen, somebody at it: the phone draws the computer's grid, which stays.
    servidor.ocioso(0);
    let pasta = servidor.dir.join("janela");
    let janela = servidor.janela(&workspace, aba, Some(&pasta));
    servidor.ate_o_tamanho(&workspace, aba, (120, 40)).await;
    let (aberta, mut eventos) = anexa(&conexao, &workspace, aba);
    eventos.ate(15, |e, _| *e == Evento::Grade(120, 40)).await;
    eventos.ate(5, |e, _| matches!(e, Evento::Tela(_))).await;
    for _ in 0..15 {
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(servidor.tamanho_da(&workspace, aba), (120, 40), "o celular estreitou a janela do computador em uso");
    }

    // Nobody at the computer: its window keeps its size all the same (0.3.266, docs/android.md "O tamanho da aba";
    // until then the phone took the tab when the computer sat idle).
    servidor.ocioso(60);
    for _ in 0..10 {
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(servidor.tamanho_da(&workspace, aba), (120, 40), "o celular mudou a janela do computador parado");
    }
    servidor.ocioso(0);
    aberta.escreve(b"echo quatro-$((2+2))\r".to_vec());
    eventos.ate(15, |_, t| t.contains("quatro-4")).await;

    // The computer in use, on another of its tabs: nobody looks at this one there.
    std::fs::write(pasta.join("showing"), "0").unwrap();
    servidor.ate_o_tamanho(&workspace, aba, (80, 24)).await;
    eventos.ate(5, |e, _| *e == Evento::Grade(0, 0)).await;
    // And back on it, the phone's app out of sight meanwhile.
    aberta.tamanho(0, 0);
    std::fs::write(pasta.join("showing"), "1").unwrap();
    servidor.ate_o_tamanho(&workspace, aba, (120, 40)).await;
    aberta.tamanho(70, 30);
    eventos.ate(5, |e, _| *e == Evento::Grade(120, 40)).await;
    eventos.ate(5, |e, _| matches!(e, Evento::Tela(_))).await;

    // The computer's window closed: the phone alone.
    drop(janela);
    servidor.ate_o_tamanho(&workspace, aba, (70, 30)).await;
    eventos.ate(5, |e, _| *e == Evento::Grade(0, 0)).await;

    // A `keep` in a terminal of this computer, which says nothing of itself: as a window on its screen.
    let terminal = servidor.janela(&workspace, aba, None);
    servidor.ate_o_tamanho(&workspace, aba, (120, 40)).await;
    servidor.ocioso(60);
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(servidor.tamanho_da(&workspace, aba), (120, 40), "o celular mudou o terminal do computador parado");
    drop(terminal);
    servidor.ate_o_tamanho(&workspace, aba, (70, 30)).await;

    // Another computer's, whose use is not known here: its size, always.
    let mut ponte = servidor.keep(&["ponte", "--subir"]).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
    let pedido = keep_proto::ClientMsg::Attach { workspace: workspace.clone(), tab: aba, cols: 100, rows: 50 };
    pedido.write(ponte.stdin.as_mut().unwrap()).unwrap();
    servidor.ate_o_tamanho(&workspace, aba, (100, 50)).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(servidor.tamanho_da(&workspace, aba), (100, 50), "o celular estreitou a janela de outro computador");
    drop(ponte.stdin.take());
    let _ = ponte.wait();
    servidor.ate_o_tamanho(&workspace, aba, (70, 30)).await;
    aberta.fecha();
}

/// The bridge of a Keep from before `--cede`: the phone leaves the size to whoever else looks at the tab, as it did.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn com_o_keep_antigo_la_o_tamanho_e_de_quem_mais_olha() {
    let servidor = Servidor::novo("tamv");
    let workspace = format!("tamv-{}", std::process::id());
    let pid = servidor.workspace(&workspace);
    let chave = ChaveDeTeste::nova();
    servidor.autoriza(&chave);
    let antigo = servidor.dir.join("keep-antigo");
    let script = "#!/bin/sh\nfor a; do shift; case $a in --cede=*) ;; *) set -- \"$@\" \"$a\";; esac; done\n";
    std::fs::write(&antigo, format!("{script}exec '{}' \"$@\"\n", binario("keep").display())).unwrap();
    std::fs::set_permissions(&antigo, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let computador = Computador { keep: Some(antigo.to_string_lossy().into_owned()), ..servidor.computador(servidor.porta) };
    let conexao = Conexao::nova(computador, chave);
    let aba = aba_de(&confere_o_daemon(&conexao, &servidor, pid).await, &workspace);
    servidor.ocioso(60);
    let janela = servidor.janela(&workspace, aba, None);
    servidor.ate_o_tamanho(&workspace, aba, (120, 40)).await;
    let (aberta, mut eventos) = anexa(&conexao, &workspace, aba);
    eventos.ate(15, |e, _| *e == Evento::Grade(120, 40)).await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_eq!(servidor.tamanho_da(&workspace, aba), (120, 40));
    drop(janela);
    servidor.ate_o_tamanho(&workspace, aba, (80, 24)).await;
    eventos.ate(5, |e, _| *e == Evento::Grade(0, 0)).await;
    aberta.fecha();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn outra_chave_do_host_para_antes_do_login() {
    let servidor = Servidor::novo("outra");
    let chave = ChaveDeTeste::nova();
    servidor.autoriza(&chave);
    gera_chave(&servidor.dir.join("impostor"));
    let mut computador = servidor.computador(servidor.porta);
    computador.chave_do_host =
        le_linha_de_chave(&std::fs::read_to_string(servidor.dir.join("impostor.pub")).unwrap()).unwrap().0;
    match Conexao::nova(computador, chave.clone()).lista().await {
        Err(Erro::ChaveDoHostMudou { endereco, impressao }) => {
            assert_eq!(endereco, "127.0.0.1");
            assert_eq!(impressao, impressao_digital(&servidor.chave_do_host()), "says which key it met");
        }
        outro => panic!("a connection to a host with another key went on: {outro:?}"),
    }
    assert_eq!(chave.assinaturas.load(Ordering::SeqCst), 0, "the device signed a login for a host it did not know");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_chave_tirada_do_computador_e_recusada() {
    let servidor = Servidor::novo("tirada");
    let conexao = Conexao::nova(servidor.computador(servidor.porta), ChaveDeTeste::nova());
    assert_eq!(conexao.lista().await.unwrap_err(), Erro::Recusado);
    // An open tab says it once and stops asking.
    let (_aberta, mut eventos) = anexa(&conexao, "qualquer", 0);
    assert_eq!(eventos.ate(15, |_, _| true).await, Evento::Erro(Erro::Recusado));
    assert!(tokio::time::timeout(Duration::from_secs(3), eventos.rx.recv()).await.is_ok_and(|e| e.is_none()));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sem_keep_la_a_falha_diz_o_que_falta() {
    let servidor = Servidor::novo("semkeep");
    let chave = ChaveDeTeste::nova();
    servidor.autoriza(&chave);
    let mut computador = servidor.computador(servidor.porta);
    computador.keep = Some(servidor.dir.join("nao-ha/keep").to_string_lossy().into_owned());
    match Conexao::nova(computador, chave).lista().await {
        Err(Erro::Ponte(e)) => assert!(e.contains("não achei o Keep"), "{e}"),
        outro => panic!("{outro:?}"),
    }
}

/// The sshd there refuses a channel past its `MaxSessions` while that many are open, as when a page back from the
/// background asks for everything at once: nothing ran, and the channel is asked for again as they end. On the Galaxy
/// (14/12/2026) the answer tapped on a password's notification was lost so: "Failed to open channel (ConnectFailed)".
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn o_canal_recusado_pelo_limite_de_sessoes_e_pedido_de_novo() {
    let servidor = Servidor::novo_com("sessoes", "MaxSessions 1\n");
    let chave = ChaveDeTeste::nova();
    servidor.autoriza(&chave);
    // A `keep` there whose following holds the only session for 1 s, and that answers anything else at once.
    let keep = servidor.dir.join("keep-da-sessao");
    std::fs::write(&keep, "#!/bin/sh\ncase \"$*\" in *--seguir*) exec sleep 1;; esac\necho '{\"ok\":true}'\n").unwrap();
    std::fs::set_permissions(&keep, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let mut computador = servidor.computador(servidor.porta);
    computador.keep = Some(keep.to_string_lossy().into_owned());
    let conexao = Conexao::nova(computador, chave);
    let _seguindo = conexao.segue().await.unwrap();
    let args: Vec<String> = ["ia", "uso", "--cache", "--json"].iter().map(|s| s.to_string()).collect();
    let v = conexao.pergunta(&args, None).await.unwrap();
    assert_eq!(v["ok"], true);
}

/// A file of the phone arrives whole in the computer's `KEEP_ANEXOS`, its owner's alone, under a plain name; sent
/// again under that name, it replaces the first, and nothing half-copied stays beside it. Its path is what comes back.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn um_arquivo_do_celular_chega_inteiro() {
    use std::os::unix::fs::PermissionsExt;
    let servidor = Servidor::novo("envio");
    let chave = ChaveDeTeste::nova();
    servidor.autoriza(&chave);
    let conexao = Conexao::nova(servidor.computador(servidor.porta), chave);
    let no_celular = servidor.dir.join("no-celular.bin");
    // More than the channel's window, so that the stream has to wait for the computer to take it.
    let dados: Vec<u8> = (0..3_000_000u32).map(|i| (i * 31 % 253) as u8).collect();
    std::fs::write(&no_celular, &dados).unwrap();
    let alvo = conexao.envia_arquivo("20261205-221530-Foto da tela.png", &no_celular).await.expect("o envio");
    let pasta = servidor.dir.join("anexos");
    assert_eq!(alvo, pasta.join("20261205-221530-Foto-da-tela.png").display().to_string());
    assert!(std::fs::read(&alvo).unwrap() == dados, "o arquivo chegou diferente");
    assert_eq!(std::fs::metadata(&alvo).unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(std::fs::metadata(&pasta).unwrap().permissions().mode() & 0o777, 0o700);

    std::fs::write(&no_celular, b"de novo").unwrap();
    let de_novo = conexao.envia_arquivo("20261205-221530-Foto da tela.png", &no_celular).await.expect("o envio de novo");
    assert_eq!(de_novo, alvo);
    assert_eq!(std::fs::read(&alvo).unwrap(), b"de novo");
    let nomes: Vec<String> =
        std::fs::read_dir(&pasta).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(nomes, vec!["20261205-221530-Foto-da-tela.png".to_string()]);

    // A folder there where the file would go: the script there ends before it takes the stream, and the send ends
    // with what it said, at once. Larger than the channel's window, the stream would wait for room in a closed channel.
    std::fs::create_dir(pasta.join("ocupado.bin")).unwrap();
    std::fs::write(&no_celular, &dados).unwrap();
    let ocupado = tokio::time::timeout(Duration::from_secs(20), conexao.envia_arquivo("ocupado.bin", &no_celular))
        .await
        .expect("o envio para uma pasta ficou esperando")
        .unwrap_err();
    assert!(ocupado.to_string().contains("já existe e é uma pasta"), "{ocupado}");

    // Past the limit, nothing is sent.
    let grande = std::fs::File::create(&no_celular).unwrap();
    grande.set_len(keep_android_nucleo::LIMITE + 1).unwrap();
    let recusado = conexao.envia_arquivo("grande.bin", &no_celular).await.unwrap_err();
    assert!(recusado.to_string().contains("limite"), "{recusado}");
    assert!(!pasta.join("grande.bin").exists());
}

/// What the tabs there are doing, as `keep ls --json` there tells it: before the daemon runs (said, and none started),
/// after, and the news in what a tab says about itself (`keep estado`), as the notifications will tell it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn o_vigia_le_as_abas_de_la() {
    let servidor = Servidor::novo("vigia");
    let chave = ChaveDeTeste::nova();
    servidor.autoriza(&chave);
    let conexao = Conexao::nova(servidor.computador(servidor.porta), chave);
    match conexao.abas().await {
        Err(Erro::Ponte(e)) => assert!(e.contains("não está rodando"), "{e}"),
        outro => panic!("{outro:?}"),
    }
    assert!(servidor.pid_do_daemon().is_none(), "a lista subiu o daemon de lá");

    let workspace = format!("vigia-{}", std::process::id());
    let pid = servidor.workspace(&workspace);
    let aba = aba_de(&confere_o_daemon(&conexao, &servidor, pid).await, &workspace);
    let abas = conexao.abas().await.expect("a lista de lá");
    let vista = abas.iter().find(|a| a.workspace == workspace && a.aba == aba).expect("a aba na lista");
    assert!(!vista.acabou() && vista.ia.is_none() && vista.estado_da_aba.is_none(), "{vista:?}");
    let mut vigia = Vigia::default();
    let agora = Instant::now();
    let gerais = conexao.gerais().await;
    assert!(gerais.is_empty());
    assert!(vigia.olha(&abas, &gerais, agora, None).is_empty());

    let aba_texto = aba.to_string();
    let feito = servidor
        .keep(&["estado", "pronto", "--nivel", "concluido", "--workspace", &workspace, "--aba", &aba_texto])
        .output()
        .unwrap();
    assert!(feito.status.success(), "keep estado: {}", String::from_utf8_lossy(&feito.stderr));
    let abas = conexao.abas().await.expect("a lista de lá");
    let vista = abas.iter().find(|a| a.workspace == workspace && a.aba == aba).unwrap();
    let dito = vista.estado_da_aba.as_ref().map(|d| (d.nivel.as_str(), d.texto.as_str()));
    assert_eq!(dito, Some(("concluido", "pronto")));
    assert!(vigia.olha(&abas, &gerais, agora + Duration::from_secs(10), None).is_empty());

    let feito = servidor
        .keep(&["estado", "autorizar", "--nivel", "bloqueado", "--workspace", &workspace, "--aba", &aba_texto])
        .output()
        .unwrap();
    assert!(feito.status.success());
    let abas = conexao.abas().await.expect("a lista depois do pedido de ação");
    assert!(vigia.olha(&abas, &gerais, agora + Duration::from_secs(25), None).is_empty());
    let avisos = vigia.olha(&abas, &gerais, agora + Duration::from_secs(115), None);
    assert_eq!(avisos.iter().map(|a| (a.workspace.as_str(), a.aba, a.novidade)).collect::<Vec<_>>(), [(
        workspace.as_str(),
        aba,
        Novidade::EsperaVoce
    )]);

    let lista = servidor.keep(&["ls", "--json"]).output().unwrap();
    let lista: serde_json::Value = serde_json::from_slice(&lista.stdout).unwrap();
    let restauro = servidor.dir.join("restauro");
    std::fs::create_dir_all(&restauro).unwrap();
    std::fs::write(restauro.join("geral.json"), serde_json::json!({
        "keepd": { "pid": lista["daemon"]["pid"], "inicio_ms": lista["daemon"]["inicioMs"] },
        "abas": [{ "workspace": &workspace, "aba": aba }],
    }).to_string()).unwrap();
    let gerais = conexao.gerais().await;
    assert_eq!(gerais.get(&workspace), Some(&aba));
    assert!(vigia.olha(&abas, &gerais, agora + Duration::from_secs(130), None).is_empty());
    assert!(servidor
        .keep(&["estado", "entregue em /tmp/relatorio.pdf", "--nivel", "concluido", "--workspace", &workspace, "--aba", &aba_texto])
        .output().unwrap().status.success());
    let abas = conexao.abas().await.expect("a lista após a conclusão da aba geral");
    let avisos = vigia.olha(&abas, &gerais, agora + Duration::from_secs(145), None);
    assert_eq!(avisos.iter().map(|a| (a.aba, a.novidade)).collect::<Vec<_>>(), [(aba, Novidade::Entregou)]);
}

/// The notices without asking (docs/android.md, "Avisos"): `keep ls --json --seguir` there says where things stand at
/// once, each change that the watching reads as it comes (and nothing for a name given), with the general tabs; and a
/// `keep` that does not know it (before 0.3.244) ends the stream with its code, for the watching to ask instead.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn o_vigia_segue_as_abas_de_la() {
    let servidor = Servidor::novo("segue");
    let chave = ChaveDeTeste::nova();
    servidor.autoriza(&chave);
    let conexao = Conexao::nova(servidor.computador(servidor.porta), chave.clone());
    let workspace = format!("segue-{}", std::process::id());
    let pid = servidor.workspace(&workspace);
    let aba = aba_de(&confere_o_daemon(&conexao, &servidor, pid).await, &workspace);
    let aba_texto = aba.to_string();

    let mut seguindo = conexao.segue().await.expect("keep ls --json --seguir");
    let (lista, gerais) = le_seguida("computador-de-teste", &proxima_linha(&mut seguindo, "a primeira").await).unwrap();
    assert!(na_lista(&lista.abas, &workspace, aba).is_some() && gerais.is_empty());
    let mut vigia = Vigia::default();
    let agora = Instant::now();
    assert!(vigia.olha(&lista.abas, &gerais, agora, None).is_empty());

    // A tab that starts waiting, said while a command runs in it (at its prompt, keepd ends a working or blocked state
    // within seconds: Tab::state): told within moments, without asking.
    assert!(servidor.keep(&["enviar", &workspace, &aba_texto, "--texto", "sleep 600", "--tecla", "enter"]).output().unwrap().status.success());
    let ocupada = Instant::now();
    while servidor.estado_da(&workspace, aba).as_deref() != Some("running") {
        assert!(ocupada.elapsed() < Duration::from_secs(15), "a aba não ficou ocupada com o sleep");
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(servidor
        .keep(&["estado", "autorizar", "--nivel", "bloqueado", "--workspace", &workspace, "--aba", &aba_texto])
        .output().unwrap().status.success());
    let lista = loop {
        let (lista, gerais) = le_seguida("computador-de-teste", &proxima_linha(&mut seguindo, "o pedido de ação").await).unwrap();
        assert!(vigia.olha(&lista.abas, &gerais, agora + Duration::from_secs(25), None).is_empty());
        if na_lista(&lista.abas, &workspace, aba).and_then(|a| a.estado_da_aba.as_ref()).is_some_and(|d| d.nivel == "bloqueado") {
            break lista;
        }
    };
    let avisos = vigia.olha(&lista.abas, &gerais, agora + Duration::from_secs(115), None);
    assert_eq!(avisos.iter().map(|a| (a.aba, a.novidade)).collect::<Vec<_>>(), [(aba, Novidade::EsperaVoce)]);

    // A name given to the tab is nothing the watching reads: no line.
    conexao.chama("aba.renomear", &json!({ "workspace": workspace, "aba": aba, "nome": "outro nome" })).await.expect("renomear");
    assert!(tokio::time::timeout(Duration::from_secs(8), seguindo.proxima()).await.is_err(), "uma linha sem mudar o que os avisos leem");

    // The general tab, as the round there writes it: in the line.
    let daemon = &lista.inicio_ms;
    let restauro = servidor.dir.join("restauro");
    std::fs::create_dir_all(&restauro).unwrap();
    std::fs::write(restauro.join("geral.json"), json!({
        "keepd": { "pid": pid, "inicio_ms": daemon },
        "abas": [{ "workspace": &workspace, "aba": aba }],
    }).to_string()).unwrap();
    let (_, gerais) = le_seguida("computador-de-teste", &proxima_linha(&mut seguindo, "a aba geral").await).unwrap();
    assert_eq!(gerais.get(&workspace), Some(&aba));
    assert!(seguindo.codigo.is_none());

    // A `keep` of before 0.3.244: it refuses `--seguir` (an option it does not know), and the stream ends with its code.
    let antigo = servidor.dir.join("keep-antigo");
    std::fs::write(&antigo, format!(
        "#!/bin/sh\nfor a in \"$@\"; do [ \"$a\" = --seguir ] && {{ echo '{{\"ok\":false,\"erro\":\"uso\",\"mensagem\":\"opção desconhecida: --seguir\"}}'; exit 2; }}; done\nexec {} \"$@\"\n",
        binario("keep").display(),
    )).unwrap();
    std::fs::set_permissions(&antigo, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let velho = Conexao::nova(Computador { keep: Some(antigo.to_string_lossy().into_owned()), ..servidor.computador(servidor.porta) }, chave);
    let mut recusado = velho.segue().await.expect("o keep antigo começa");
    let fim = tokio::time::timeout(Duration::from_secs(20), async {
        while let Some(l) = recusado.proxima().await {
            assert!(le_seguida("computador-de-teste", &l).is_err(), "o keep antigo deu uma lista: {}", String::from_utf8_lossy(&l));
        }
    });
    fim.await.expect("o fluxo do keep antigo não acabou");
    assert_eq!(recusado.codigo, Some(2));
    // Its list, asked as before, is there.
    assert!(na_lista(&velho.abas().await.expect("a lista pelo keep antigo"), &workspace, aba).is_some());
}

/// The next line of `seguindo`, within 20 s; `quando` says which, if none comes.
async fn proxima_linha(seguindo: &mut keep_android_nucleo::Seguindo, quando: &str) -> Vec<u8> {
    tokio::time::timeout(Duration::from_secs(20), seguindo.proxima())
        .await
        .unwrap_or_else(|_| panic!("{quando}: nenhuma linha em 20 s"))
        .unwrap_or_else(|| panic!("{quando}: o fluxo acabou"))
}

/// The tab of `workspace` numbered `aba` in the list there, if it is there.
fn na_lista<'a>(abas: &'a [keep_android_nucleo::AbaVista], workspace: &str, aba: u32) -> Option<&'a keep_android_nucleo::AbaVista> {
    abas.iter().find(|a| a.workspace == workspace && a.aba == aba)
}

/// What the phone does to the tabs there (docs/android.md, "Trabalho nas abas"): a tab made, named, split, floated,
/// put away and back, joined, let loose, moved to another workspace with its name, closed with its panes and brought
/// back; a workspace named, closed whole and brought back; and nothing asked of the API that this app does not call.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn o_celular_trabalha_nas_abas_de_la() {
    let servidor = Servidor::novo("trab");
    let chave = ChaveDeTeste::nova();
    servidor.autoriza(&chave);
    let conexao = Conexao::nova(servidor.computador(servidor.porta), chave);
    let workspace = format!("trab-{}", std::process::id());
    let pid = servidor.workspace(&workspace);
    let um = aba_de(&confere_o_daemon(&conexao, &servidor, pid).await, &workspace);

    // A method the app does not call is never asked there, whatever the page sends.
    match conexao.chama("rodar", &json!({ "workspace": workspace, "aba": um, "comando": "true" })).await {
        Err(Erro::Outro(e)) => assert!(e.contains("não pede"), "{e}"),
        outro => panic!("{outro:?}"),
    }

    // A new tab, in the folder given, with its name.
    let pasta = servidor.dir.join("pasta");
    std::fs::create_dir_all(&pasta).unwrap();
    let pasta = pasta.canonicalize().unwrap().to_string_lossy().into_owned();
    let nova = conexao
        .chama("aba.nova", &json!({ "workspace": workspace, "pasta": pasta, "nome": "servidor" }))
        .await
        .expect("aba.nova");
    let dois = nova["aba"].as_u64().unwrap() as u32;
    let lida = conexao.lista_viva().await.unwrap();
    assert_eq!(na_lista(&lida.abas, &workspace, dois).map(|a| a.nome.as_str()), Some("servidor"));
    assert!(lida.inicio_ms > 0, "the daemon's start, for the tab numbers kept on the phone");

    conexao.chama("aba.renomear", &json!({ "workspace": workspace, "aba": dois, "nome": "api" })).await.expect("renomear");
    let abas = conexao.abas().await.unwrap();
    assert_eq!(na_lista(&abas, &workspace, dois).unwrap().nome, "api");

    // A pane split off it, which floats, is put away and comes back to the split.
    let dividida = conexao.chama("dividir", &json!({ "workspace": workspace, "aba": dois, "direcao": "abaixo" })).await.unwrap();
    let tres = dividida["aba"].as_u64().unwrap() as u32;
    assert_eq!(na_lista(&conexao.abas().await.unwrap(), &workspace, tres).unwrap().painel_de, Some(dois));
    conexao.flutua(&workspace, tres, keep_android_nucleo::FLOAT_SHOWN, None).await.expect("flutuar");
    let abas = conexao.abas().await.unwrap();
    let flutua = na_lista(&abas, &workspace, tres).unwrap().flutua.clone().expect("flutua");
    assert_eq!(flutua.modo, "mostrado");
    conexao
        .flutua(&workspace, tres, keep_android_nucleo::FLOAT_MINIMIZED, Some((flutua.x, flutua.y, flutua.largura, flutua.altura)))
        .await
        .expect("guardar");
    let abas = conexao.abas().await.unwrap();
    let guardado = na_lista(&abas, &workspace, tres).unwrap().flutua.clone().unwrap();
    assert_eq!((guardado.modo.as_str(), guardado.largura), ("guardado", flutua.largura), "put away in the frame it had");
    conexao.flutua(&workspace, tres, keep_android_nucleo::FLOAT_NONE, None).await.expect("voltar à divisão");
    assert_eq!(na_lista(&conexao.abas().await.unwrap(), &workspace, tres).unwrap().flutua, None);
    // The daemon floats no pane that is the last one left in its split, and says so.
    match conexao.flutua(&workspace, um, keep_android_nucleo::FLOAT_SHOWN, None).await {
        Err(Erro::Keepd(_)) => {}
        outro => panic!("a lone tab floated: {outro:?}"),
    }

    // The pane out to a tab of its own, then beside the first tab.
    conexao.chama("aba.mover", &json!({ "workspace": workspace, "aba": tres, "solta": true })).await.expect("soltar");
    assert_eq!(na_lista(&conexao.abas().await.unwrap(), &workspace, tres).unwrap().painel_de, None);
    conexao
        .chama("aba.mover", &json!({ "workspace": workspace, "aba": tres, "junto": um, "direcao": "direita" }))
        .await
        .expect("juntar");
    assert_eq!(na_lista(&conexao.abas().await.unwrap(), &workspace, tres).unwrap().painel_de, Some(um));

    // The named tab to another workspace: another number there, the same name.
    let outro = format!("{workspace}-b");
    let movida = conexao.chama("aba.mover", &json!({ "workspace": workspace, "aba": dois, "para": outro })).await.expect("mover");
    let la = movida["aba"].as_u64().unwrap() as u32;
    let abas = conexao.abas().await.unwrap();
    assert!(na_lista(&abas, &workspace, dois).is_none());
    assert_eq!(na_lista(&abas, &outro, la).map(|a| a.nome.as_str()), Some("api"));

    // A tab closed with its pane, out of the list, and back with the same numbers.
    let fechadas = conexao.chama("aba.fechar", &json!({ "workspace": workspace, "aba": um })).await.expect("fechar");
    let mut fechadas: Vec<u64> = fechadas["fechadas"].as_array().unwrap().iter().filter_map(|n| n.as_u64()).collect();
    fechadas.sort();
    assert_eq!(fechadas, [u64::from(um.min(tres)), u64::from(um.max(tres))]);
    assert!(na_lista(&conexao.abas().await.unwrap(), &workspace, um).is_none());
    let (ws, mut voltaram) = conexao.reabre().await.expect("reabrir").expect("havia o que reabrir");
    voltaram.sort();
    assert_eq!((ws.as_str(), voltaram), (workspace.as_str(), vec![um.min(tres), um.max(tres)]));
    assert!(na_lista(&conexao.abas().await.unwrap(), &workspace, um).is_some());

    // The workspace named in the apps there, which the list says.
    conexao.chama("workspace.renomear", &json!({ "workspace": outro, "nome": "Projeto B" })).await.expect("renomear o workspace");
    assert_eq!(conexao.lista_viva().await.unwrap().nomes.get(&outro).map(String::as_str), Some("Projeto B"));

    // A workspace closed whole, and back whole; then nothing more to bring back.
    conexao.fecha_workspace(&outro).await.expect("fechar o workspace");
    assert!(!conexao.abas().await.unwrap().iter().any(|a| a.workspace == outro && !a.acabou()));
    let (ws, voltaram) = conexao.reabre().await.unwrap().expect("o workspace de volta");
    assert_eq!((ws.as_str(), voltaram), (outro.as_str(), vec![la]));
    assert_eq!(na_lista(&conexao.abas().await.unwrap(), &outro, la).map(|a| a.nome.as_str()), Some("api"));
    match conexao.fecha_workspace("nenhum").await {
        Err(Erro::Outro(e)) => assert!(e.contains("não tem aba"), "{e}"),
        outro => panic!("{outro:?}"),
    }
    assert_eq!(conexao.reabre().await.expect("nada a reabrir"), None);
}

/// The `keep` there is asked its version once a connection, not before every change (a round trip more, each, on a
/// phone's network), and again on a new connection.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_versao_de_la_e_perguntada_uma_vez_por_conexao() {
    let servidor = Servidor::novo("versao");
    let chave = ChaveDeTeste::nova();
    servidor.autoriza(&chave);
    let workspace = format!("versao-{}", std::process::id());
    let pid = servidor.workspace(&workspace);
    // A `keep` there that writes down how it was called, and runs the real one.
    let contado = servidor.dir.join("keep-contado");
    let chamadas = servidor.dir.join("chamadas");
    std::fs::write(
        &contado,
        format!("#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\nexec '{}' \"$@\"\n", chamadas.display(), binario("keep").display()),
    )
    .unwrap();
    std::fs::set_permissions(&contado, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let mut computador = servidor.computador(servidor.porta);
    computador.keep = Some(contado.to_string_lossy().into_owned());
    let conexao = Conexao::nova(computador, chave);
    let aba = aba_de(&confere_o_daemon(&conexao, &servidor, pid).await, &workspace);
    let versoes = || std::fs::read_to_string(&chamadas).unwrap_or_default().lines().filter(|l| *l == "--version").count();
    for nome in ["um", "dois", "tres"] {
        conexao.chama("aba.renomear", &json!({ "workspace": workspace, "aba": aba, "nome": nome })).await.expect("renomear");
    }
    assert_eq!(versoes(), 1, "three changes, one question");
    conexao.rede_mudou();
    conexao.chama("aba.renomear", &json!({ "workspace": workspace, "aba": aba, "nome": "" })).await.expect("renomear de novo");
    assert_eq!(versoes(), 2, "a new connection asks again");
}

/// The search in all tabs there (the palette's): a line a tab wrote is found, in its tab, with where the match is; a
/// text no tab has finds nothing, and an empty one asks nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_busca_acha_a_linha_na_aba_de_la() {
    let servidor = Servidor::novo("busca");
    let chave = ChaveDeTeste::nova();
    servidor.autoriza(&chave);
    let conexao = Conexao::nova(servidor.computador(servidor.porta), chave);
    let workspace = format!("busca-{}", std::process::id());
    let pid = servidor.workspace(&workspace);
    let aba = aba_de(&confere_o_daemon(&conexao, &servidor, pid).await, &workspace);
    let aba_texto = aba.to_string();
    // The shell there writes the line: the sum is its, not an echo of what was typed.
    let feito = servidor
        .keep(&["enviar", &workspace, &aba_texto, "--texto", "echo achado-$((40+2))-aqui", "--tecla", "enter"])
        .output()
        .unwrap();
    assert!(feito.status.success(), "keep enviar: {}", String::from_utf8_lossy(&feito.stderr));
    let fim = Instant::now() + Duration::from_secs(15);
    let achados = loop {
        let achados = conexao.busca("achado-42", 10).await.expect("a busca");
        if !achados.is_empty() || Instant::now() > fim {
            break achados;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    let h = achados.iter().find(|h| h.text.trim_end() == "achado-42-aqui").unwrap_or_else(|| panic!("{achados:?}"));
    assert_eq!((h.workspace.as_str(), h.tab), (workspace.as_str(), aba));
    assert_eq!(&h.text[h.match_start as usize..(h.match_start + h.match_len) as usize], "achado-42");
    assert!(h.line < h.total);
    assert!(conexao.busca("nenhuma-aba-tem-isto-7z", 10).await.unwrap().is_empty());
    assert!(conexao.busca("   ", 10).await.unwrap().is_empty());
}


/// A tab's screen there with its colours, as the palette draws it (`previa`): what the shell wrote, in the colour it
/// wrote it, on the grid the daemon holds the tab on.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_previa_da_aba_de_la_com_as_cores() {
    let servidor = Servidor::novo("previa");
    let chave = ChaveDeTeste::nova();
    servidor.autoriza(&chave);
    let conexao = Conexao::nova(servidor.computador(servidor.porta), chave);
    let workspace = format!("previa-{}", std::process::id());
    let pid = servidor.workspace(&workspace);
    let lista = confere_o_daemon(&conexao, &servidor, pid).await;
    let aba = aba_de(&lista, &workspace);
    let grade = lista.iter().find(|w| w.name == workspace).and_then(|w| w.tabs.iter().find(|t| t.id == aba)).map(|t| (t.cols, t.rows));
    // Red, by the shell's printf: the colour is the screen's, not an echo of what was typed.
    let feito = servidor
        .keep(&["enviar", &workspace, &aba.to_string(), "--texto", r"printf '\033[31mprevia-%s\033[0m\n' $((6*7))", "--tecla", "enter"])
        .output()
        .unwrap();
    assert!(feito.status.success(), "keep enviar: {}", String::from_utf8_lossy(&feito.stderr));
    let fim = Instant::now() + Duration::from_secs(15);
    let previa = loop {
        let previa = conexao.previa(&workspace, aba).await.expect("a prévia");
        if previa.texto.contains("previa-42") || Instant::now() > fim {
            break previa;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    assert!(previa.texto.contains("previa-42"), "{:?}", previa.texto);
    // The red the line was written in, just before it: `ESC[31m`, or as the daemon repaints it, colour 1 of the
    // palette (`ESC[38;5;1m`).
    let antes = &previa.texto[..previa.texto.find("previa-42").unwrap()];
    let sgr: Vec<&str> = antes.rsplit("\x1b[").next().unwrap_or_default().trim_end_matches('m').split(';').collect();
    let vermelho = sgr.contains(&"31") || sgr.windows(3).any(|t| t == ["38", "5", "1"]);
    assert!(vermelho, "sem o vermelho antes da linha: {:?}", &antes[antes.len().saturating_sub(40)..]);
    assert_eq!(Some((previa.colunas, previa.linhas)), grade);
    // A tab that is not there is an empty screen, as the computer's apps show nothing for it.
    assert_eq!(conexao.previa(&workspace, 9999).await.expect("a prévia de nenhuma").texto, "");
}

/// The folders zoxide knows there (`keep pastas`), the palette's: the ones its database has, the most visited first;
/// none from a database that has none. The database is the test's (`_ZO_DATA_DIR`), never the person's.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn as_pastas_do_zoxide_de_la() {
    let Some(zoxide) = ["/opt/homebrew/bin/zoxide", "/usr/local/bin/zoxide", "/usr/bin/zoxide"].into_iter().map(PathBuf::from).find(|p| p.is_file())
    else {
        eprintln!("sem o zoxide neste computador: as pastas de lá não são conferidas");
        return;
    };
    let servidor = Servidor::novo("zox");
    let chave = ChaveDeTeste::nova();
    servidor.autoriza(&chave);
    let conexao = Conexao::nova(servidor.computador(servidor.porta), chave);
    assert_eq!(conexao.chama("pastas", &json!({})).await.expect("pastas")["pastas"], json!([]), "um banco sem nenhuma");
    let (vendas, api) = (servidor.dir.join("vendas"), servidor.dir.join("api"));
    for (pasta, vezes) in [(&vendas, 1), (&api, 3)] {
        std::fs::create_dir_all(pasta).unwrap();
        for _ in 0..vezes {
            let feito = Command::new(&zoxide).arg("add").arg(pasta).env("_ZO_DATA_DIR", servidor.dir.join("zoxide")).output().unwrap();
            assert!(feito.status.success(), "zoxide add: {}", String::from_utf8_lossy(&feito.stderr));
        }
    }
    let r = conexao.chama("pastas", &json!({})).await.expect("pastas");
    assert_eq!(r["pastas"], json!([api, vendas]), "{r}");
}

/// The paths a tab printed, asked of the computer as a tap on one asks (`keep caminhos`): which is there, a file or a
/// folder, and the home there; the tab open meanwhile stays up and takes what is typed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn os_caminhos_de_la_com_a_aba_aberta() {
    let servidor = Servidor::novo("cam");
    let chave = ChaveDeTeste::nova();
    servidor.autoriza(&chave);
    let conexao = Conexao::nova(servidor.computador(servidor.porta), chave);
    let workspace = format!("cam-{}", std::process::id());
    let pid = servidor.workspace(&workspace);
    let aba = aba_de(&confere_o_daemon(&conexao, &servidor, pid).await, &workspace);
    let (aberta, mut eventos) = anexa(&conexao, &workspace, aba);
    eventos.ate(15, |e, _| matches!(e, Evento::Tela(_))).await;
    let pasta = servidor.dir.to_string_lossy().into_owned();
    let arquivo = format!("{pasta}/relatorio-cam.txt");
    std::fs::write(&arquivo, b"x").unwrap();
    for _ in 0..3 {
        let casa = conexao.chama("caminhos", &json!({ "caminhos": [] })).await.expect("caminhos");
        assert!(!casa["casa"].as_str().unwrap_or_default().is_empty(), "{casa}");
        let r = conexao
            .chama("caminhos", &json!({ "caminhos": [format!("{pasta}/nao-existe.txt"), arquivo, pasta] }))
            .await
            .expect("caminhos");
        assert_eq!(r["achados"], json!([null, { "caminho": arquivo, "pasta": false }, { "caminho": pasta, "pasta": true }]), "{r}");
    }
    aberta.escreve(b"echo depois-$((4+4))\r".to_vec());
    eventos
        .ate(15, |e, t| {
            assert!(!matches!(e, Evento::Caiu(_)), "a aba caiu com as perguntas dos caminhos");
            t.contains("depois-8")
        })
        .await;
    aberta.fecha();
}

/// The files of the Claude Code conversation in a tab there (`keep aba arquivos`, the reader of the apps' panel):
/// a Claude in the tab (a program by that name), its statusLine naming its transcript, and in the transcript a file
/// handed to the person; asked from the phone, the file is there, made by the conversation. A tab with a shell only
/// has no conversation.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn os_arquivos_da_conversa_de_la() {
    let servidor = Servidor::novo("arq");
    let chave = ChaveDeTeste::nova();
    servidor.autoriza(&chave);
    let conexao = Conexao::nova(servidor.computador(servidor.porta), chave);
    let workspace = format!("arq-{}", std::process::id());
    let pid = servidor.workspace(&workspace);
    let aba = aba_de(&confere_o_daemon(&conexao, &servidor, pid).await, &workspace);
    let sem = conexao.chama("aba.arquivos", &json!({ "workspace": workspace, "aba": aba })).await.expect("arquivos");
    assert!(sem["conversa"].is_null() && sem["feitos"].as_array().unwrap().is_empty(), "{sem}");

    // A program called claude in the tab, as the Claude Code is: `sleep` under that name.
    let bin = servidor.dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::copy("/bin/sleep", bin.join("claude")).unwrap();
    // A copy of a system program keeps its signature for its old place, and the Mac kills it: signed again here.
    #[cfg(target_os = "macos")]
    assert!(Command::new("codesign").args(["-f", "-s", "-"]).arg(bin.join("claude")).status().unwrap().success());
    let aba_texto = aba.to_string();
    let roda = format!("{} 600", bin.join("claude").display());
    let feito = servidor.keep(&["enviar", &workspace, &aba_texto, "--texto", &roda, "--tecla", "enter"]).output().unwrap();
    assert!(feito.status.success(), "keep enviar: {}", String::from_utf8_lossy(&feito.stderr));
    let fim = Instant::now() + Duration::from_secs(15);
    let shell = loop {
        let lista = servidor.keep(&["ls", "--json"]).output().unwrap();
        let v: serde_json::Value = serde_json::from_slice(&lista.stdout).unwrap();
        let a = v["abas"].as_array().unwrap().iter().find(|a| a["workspace"] == workspace.as_str() && a["aba"] == aba).cloned();
        if a.as_ref().is_some_and(|a| a["comando"] == "claude") {
            let saida = Command::new("pgrep").args(["-f", &roda]).output().unwrap();
            let claude: u32 = String::from_utf8_lossy(&saida.stdout).lines().next().unwrap().trim().parse().unwrap();
            let pai = Command::new("ps").args(["-o", "ppid=", "-p", &claude.to_string()]).output().unwrap();
            break String::from_utf8_lossy(&pai.stdout).trim().to_string();
        }
        assert!(Instant::now() < fim, "o claude falso não chegou à frente da aba: {a:?}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    // The conversation: a file it made and handed over, in a transcript its statusLine names (written after the
    // Claude started, as the hook writes it).
    let pasta = servidor.dir.join("projeto");
    std::fs::create_dir_all(&pasta).unwrap();
    std::fs::write(pasta.join("relatorio.pdf"), b"%PDF").unwrap();
    let relatorio = pasta.join("relatorio.pdf").canonicalize().unwrap();
    let transcricao = servidor.dir.join("conversa.jsonl");
    let linha = json!({"type": "assistant", "timestamp": "2026-01-01T00:00:00.000Z", "message": {"role": "assistant",
        "content": [{"type": "tool_use", "name": "SendUserFile", "input": {"files": [relatorio.to_string_lossy()]}}]}});
    std::fs::write(&transcricao, format!("{linha}\n")).unwrap();
    std::fs::create_dir_all(servidor.dir.join("status")).unwrap();
    std::fs::write(
        servidor.dir.join("status").join(format!("{shell}.json")),
        json!({ "transcript_path": transcricao, "session_id": "sessao-de-teste" }).to_string(),
    )
    .unwrap();

    let lidos = conexao.chama("aba.arquivos", &json!({ "workspace": workspace, "aba": aba })).await.expect("arquivos");
    assert_eq!(lidos["conversa"]["sessao"], "sessao-de-teste", "{lidos}");
    let feitos: Vec<&str> = lidos["feitos"].as_array().unwrap().iter().filter_map(|a| a["caminho"].as_str()).collect();
    assert_eq!(feitos, [relatorio.to_string_lossy()], "{lidos}");
    assert_eq!(lidos["feitos"][0]["tipo"], "pdf");
    let _ = servidor.keep(&["enviar", &workspace, &aba_texto, "--tecla", "ctrl-c"]).output();
}

/// The sheets' questions about the AI (`keep ia senha|email` there): a password kept with it on the standard input,
/// listed by name (never its value), and deleted; the e-mail accounts' book; and what the phone may not ask, refused
/// here before it goes. The home and Keychain there are the test's.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn as_senhas_e_o_email_da_ia_de_la() {
    let servidor = Servidor::novo("ia");
    let chave = ChaveDeTeste::nova();
    servidor.autoriza(&chave);
    let conexao = Conexao::nova(servidor.computador(servidor.porta), chave);
    let pede = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
    let palavras = |p: &[&str]| p.iter().map(|s| s.to_string()).collect::<Vec<_>>();

    let vazio = conexao.pergunta(&pede("ia senha listar --json"), None).await.expect("listar");
    assert_eq!((vazio["ok"].as_bool(), vazio["_saida"].as_i64()), (Some(true), Some(0)), "{vazio}");
    assert!(vazio["senhas"].as_array().is_none_or(Vec::is_empty), "{vazio}");

    let guardada = conexao
        .pergunta(&palavras(&["ia", "senha", "guardar", "--nome=servidor de testes", "--json"]), Some(b"segredo-7q\n".to_vec()))
        .await
        .expect("guardar");
    // The words go quoted: "servidor de testes" is one name, spaces and all.
    assert_eq!(guardada["ok"], true, "{guardada}");
    let lista = conexao.pergunta(&pede("ia senha listar --json"), None).await.expect("listar");
    let nomes: Vec<&str> = lista["senhas"].as_array().unwrap().iter().filter_map(|s| s["nome"].as_str()).collect();
    assert_eq!(nomes, ["servidor de testes"], "{lista}");
    assert!(!lista.to_string().contains("segredo-7q"), "o valor saiu na lista: {lista}");
    let no_cofre = std::fs::read_dir(servidor.dir.join("chaveiro")).unwrap().count();
    assert_eq!(no_cofre, 1, "a senha foi para o Chaveiro de teste");

    let apagada = conexao.pergunta(&palavras(&["ia", "senha", "apagar", "--nome=servidor de testes", "--json"]), None).await.expect("apagar");
    assert_eq!(apagada["ok"], true, "{apagada}");
    let depois = conexao.pergunta(&pede("ia senha listar --json"), None).await.expect("listar");
    assert!(depois["senhas"].as_array().is_none_or(Vec::is_empty), "{depois}");

    let email = conexao.pergunta(&pede("ia email contas --json"), None).await.expect("contas");
    assert_eq!(email["ok"], true, "{email}");
    assert!(email["provedores"].as_array().is_some_and(|p| !p.is_empty()), "{email}");

    // Never what the AI does with them, and a password never as a word.
    assert!(conexao.pergunta(&pede("ia senha usar --nome=x -- sh -c id"), None).await.is_err());
    assert!(conexao.pergunta(&pede("ia senha guardar --nome=x --json"), None).await.is_err());
}

/// The control of this phone given to the computer (`keep celular guardar` there): its name, Tailscale address, port and
/// key kept in a file only the owner reads, the next one in the place of the last; an address outside Tailscale
/// refused, in the core's words.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn o_controle_do_celular_fica_no_computador() {
    let servidor = Servidor::novo("controle");
    let chave = ChaveDeTeste::nova();
    servidor.autoriza(&chave);
    let conexao = Conexao::nova(servidor.computador(servidor.porta), chave);
    let arquivo = servidor.dir.join("config/keep/celular.json");
    let lido = || serde_json::from_slice::<serde_json::Value>(&std::fs::read(&arquivo).unwrap()).unwrap();

    let segredo = "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc=";
    conexao.guarda_controle("Celular de teste", "100.101.102.103", 27185, segredo).await.expect("guardar");
    let v = lido();
    assert_eq!(v["aparelho"], json!({ "nome": "Celular de teste", "endereco": "100.101.102.103", "porta": 27185, "chave": segredo }));
    let modo = std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&arquivo).unwrap().permissions());
    assert_eq!(modo & 0o777, 0o600, "a chave é só do dono");

    let outro = "CAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAg=";
    conexao.guarda_controle("Celular de teste", "100.101.102.104", 27185, outro).await.expect("guardar de novo");
    assert_eq!(lido()["aparelho"]["chave"], outro, "a chave nova no lugar da velha");

    match conexao.guarda_controle("Celular de teste", "10.0.0.7", 27185, segredo).await {
        Err(Erro::Outro(e)) => assert!(e.contains("Tailscale"), "{e}"),
        outro => panic!("{outro:?}"),
    }
    assert_eq!(lido()["aparelho"]["chave"], outro, "a recusa não mexe no que estava guardado");
}

/// The sheet of the computer's devices and servers (`keep host` there, on the test's authorized_keys and hosts.json):
/// this device listed, under the fingerprint of its own key; another device let go, and only it, this one still
/// getting in; a server named and taken off, and a refusal said in the core's words.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn os_aparelhos_e_os_servidores_de_la() {
    let servidor = Servidor::novo("apa");
    let chave = ChaveDeTeste::nova();
    servidor.autoriza(&chave);
    let outro = format!("restrict {}\n", linha_de_chave(&ChaveDeTeste::nova().blob(), "keep-aparelho:outro").unwrap());
    let mut arquivo = std::fs::OpenOptions::new().append(true).open(servidor.dir.join("authorized_keys")).unwrap();
    std::io::Write::write_all(&mut arquivo, outro.as_bytes()).unwrap();
    let meu = keep_proto::pareamento::impressao_digital(&chave.blob());
    let assinador: Arc<dyn Assinador> = chave;
    assert_eq!(keep_android_nucleo::impressao_do_aparelho(&assinador).await.unwrap(), meu);
    let conexao = Conexao::nova(servidor.computador(servidor.porta), Arc::clone(&assinador));
    let pede = |p: &[&str]| p.iter().map(|s| s.to_string()).collect::<Vec<_>>();

    let lidos = conexao.pergunta(&pede(&["host", "aparelhos", "--json"]), None).await.expect("aparelhos");
    let nomes: Vec<(&str, &str)> = lidos["aparelhos"].as_array().unwrap().iter()
        .map(|a| (a["nome"].as_str().unwrap(), a["impressao"].as_str().unwrap())).collect();
    assert_eq!(nomes.len(), 2, "{lidos}");
    assert_eq!(nomes[0], ("teste", meu.as_str()));
    let (_, do_outro) = nomes[1];
    let revogado = conexao.pergunta(&pede(&["host", "revogar", do_outro, "--json"]), None).await.expect("revogar");
    assert_eq!(revogado["nome"], "outro", "{revogado}");
    let chaves = std::fs::read_to_string(servidor.dir.join("authorized_keys")).unwrap();
    assert!(!chaves.contains("keep-aparelho:outro") && chaves.contains("keep-aparelho:teste"), "{chaves}");
    // This one still gets in: the next question goes.
    let depois = conexao.pergunta(&pede(&["host", "aparelhos", "--json"]), None).await.expect("aparelhos depois");
    assert_eq!(depois["aparelhos"].as_array().unwrap().len(), 1, "{depois}");

    let nomeado = conexao.pergunta(&pede(&["host", "add", "srv-teste", "ana@estudio.local", "--json"]), None).await.expect("add");
    assert_eq!(nomeado["ok"], true, "{nomeado}");
    let hosts = conexao.pergunta(&pede(&["host", "ls", "--json"]), None).await.expect("ls");
    assert_eq!(hosts["hosts"][0]["destino"], "ana@estudio.local", "{hosts}");
    assert!(servidor.dir.join("config/keep/hosts.json").exists(), "o hosts.json é o do teste");
    conexao.pergunta(&pede(&["host", "rm", "srv-teste", "--json"]), None).await.expect("rm");
    let recusa = conexao.pergunta(&pede(&["host", "rm", "srv-teste", "--json"]), None).await.unwrap_err().to_string();
    assert!(recusa.contains("srv-teste"), "{recusa}");
}

/// A file of the computer brought to the phone (`baixa_arquivo`, the "Abrir no celular" of a conversation's file): a
/// name with spaces and quotes arrives whole, its bytes as they are; a folder and a file that is not there are
/// refused, in the words of the computer.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn um_arquivo_de_la_chega_inteiro() {
    let servidor = Servidor::novo("bai");
    let chave = ChaveDeTeste::nova();
    servidor.autoriza(&chave);
    let conexao = Conexao::nova(servidor.computador(servidor.porta), chave);
    let la = servidor.dir.join("relatório d'ana \"final\".pdf");
    let conteudo: Vec<u8> = (0..70_000u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(&la, &conteudo).unwrap();
    let aqui = servidor.dir.join("trazido");
    let n = conexao.baixa_arquivo(la.to_str().unwrap(), &aqui).await.expect("baixa");
    assert_eq!(n, conteudo.len() as u64);
    assert_eq!(std::fs::read(&aqui).unwrap(), conteudo);
    let pasta = conexao.baixa_arquivo(servidor.dir.to_str().unwrap(), &aqui).await.unwrap_err().to_string();
    assert!(pasta.contains("não é um arquivo"), "{pasta}");
    let sumido = conexao.baixa_arquivo("/nao/existe/nada.pdf", &aqui).await.unwrap_err().to_string();
    assert!(sumido.contains("não é um arquivo"), "{sumido}");
}

/// Another device paired from the phone (`parear_outro`, the "Parear outro aparelho" of the devices' sheet): the code
/// comes from `keep host parear --pela-janela` there, for the sshd and the addresses this phone uses and the host key
/// of that sshd, with its QR; another device takes it and gets in, and the wait here ends with it. A code given up
/// here is gone there: its one-use key left `authorized_keys`, and the code pairs nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn o_celular_pareia_outro_aparelho() {
    let servidor = Servidor::novo("out");
    let chave = ChaveDeTeste::nova();
    servidor.autoriza(&chave);
    let conexao = Conexao::nova(servidor.computador(servidor.porta), chave.clone());
    let chaves = || std::fs::read_to_string(servidor.dir.join("authorized_keys")).unwrap();

    let (novo, pareando) = conexao.parear_outro().await.expect("o código");
    let codigo = le_codigo(&novo.codigo).expect("um código que o app lê");
    assert_eq!(codigo.chave_do_host, servidor.chave_do_host(), "the test sshd's host key, not this computer's");
    assert_eq!(novo.impressao, impressao_digital(&servidor.chave_do_host()));
    assert_eq!((codigo.porta, codigo.enderecos.clone()), (servidor.porta, vec!["127.0.0.1".to_string()]));
    assert_eq!((novo.lado, novo.modulos.clone()), keep_android_nucleo::qr_de(&novo.codigo).unwrap());
    assert!(novo.vence > 0 && chaves().contains("keep-parear-"), "{}", chaves());

    let (pronto, esperado) = tokio::sync::oneshot::channel::<()>();
    let espera = tokio::spawn(pareando.espera(async move {
        let _ = esperado.await;
    }));
    let outro = ChaveDeTeste::nova();
    parear(&codigo, outro.clone(), "Outro aparelho", None).await.expect("o outro aparelho pareia");
    assert_eq!(tokio::time::timeout(Duration::from_secs(15), espera).await.expect("a espera acaba").unwrap().unwrap(), Fim::Aceito);
    drop(pronto);
    let depois = chaves();
    let linha = linha_de_chave(&outro.blob(), "keep-aparelho:Outro-aparelho").unwrap();
    assert!(depois.contains(&format!("restrict {linha}")) && depois.contains("keep-aparelho:teste"), "{depois}");
    assert!(!depois.contains("keep-parear-"), "{depois}");

    // Given up: the one-use key goes, and the code pairs nothing.
    let (novo, pareando) = conexao.parear_outro().await.expect("outro código");
    assert!(chaves().contains("keep-parear-"));
    let fim = pareando.espera(async {}).await.expect("parado");
    assert_eq!(fim, Fim::Parado);
    let prazo = Instant::now() + Duration::from_secs(5);
    while chaves().contains("keep-parear-") {
        assert!(Instant::now() < prazo, "a chave de uso único ficou: {}", chaves());
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let codigo = le_codigo(&novo.codigo).unwrap();
    assert!(parear(&codigo, ChaveDeTeste::nova(), "tarde", None).await.is_err(), "um código largado pareou");
    // This phone still gets in.
    conexao.pergunta(&["host".to_string(), "aparelhos".into(), "--json".into()], None).await.expect("aparelhos");
}

/// The computer's footer from the phone: its memory (`keep restauro memoria`, on the test's daemon, read from the
/// test's file there), asked again, comes new, in use as the Mac's bar sums it; and the accounts' usage as last
/// measured there (`keep ia uso --cache`, in the test's AI home); a new measure is not asked from here.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn o_rodape_de_la() {
    let servidor = Servidor::novo("rod");
    servidor.workspace(&format!("teste-{}", std::process::id()));
    let chave = ChaveDeTeste::nova();
    servidor.autoriza(&chave);
    let conexao = Conexao::nova(servidor.computador(servidor.porta), chave);
    let pede = |p: &[&str]| p.iter().map(|s| s.to_string()).collect::<Vec<_>>();

    // Two readings 30 s apart on this Mac (08/12): the total less the available hardly moved (5,1 → 5,3 GB), the
    // Mac's bar went from 4,8 to 6,1 GB. Each `keep restauro memoria` there takes the next.
    std::fs::write(
        servidor.dir.join("memoria.json"),
        r#"[{"totalMb":8192,"disponivelMb":2959,"usadoMb":4895},{"totalMb":8192,"disponivelMb":2724,"usadoMb":6195}]"#,
    )
    .unwrap();
    let mut usados = Vec::new();
    for _ in 0..2 {
        let memoria = conexao.pergunta(&pede(&["restauro", "memoria"]), None).await.expect("a memória de lá");
        assert_eq!(memoria["leitura"]["total"].as_u64(), Some(8192 << 20), "{memoria}");
        assert!(memoria["vivas"].is_u64(), "{memoria}");
        usados.push(memoria["leitura"]["usado"].as_u64().unwrap_or(0) >> 20);
    }
    assert_eq!(usados, [4895, 6195], "a memória lida de novo não veio nova");

    let uso = conexao.pergunta(&pede(&["ia", "uso", "--cache", "--json"]), None).await.expect("o uso de lá");
    assert_eq!(uso["ok"], true, "{uso}");
    assert!(uso["linhas"].is_array(), "{uso}");
    assert!(conexao.pergunta(&pede(&["ia", "uso", "--json"]), None).await.is_err(), "a new measure was asked from the phone");
}

/// The footer's switches from the phone, in the test's AI home: the skills and the Jev's credit as last measured are
/// read, and an account the order does not know is refused there in the core's words (the shapes go through).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn os_interruptores_do_rodape_de_la() {
    let servidor = Servidor::novo("int");
    let chave = ChaveDeTeste::nova();
    servidor.autoriza(&chave);
    let conexao = Conexao::nova(servidor.computador(servidor.porta), chave);
    let pede = |p: &[&str]| p.iter().map(|s| s.to_string()).collect::<Vec<_>>();

    let automacao = conexao.pergunta(&pede(&["ia", "automacao", "--json"]), None).await.expect("as skills de lá");
    assert_eq!(automacao["ok"], true, "{automacao}");
    let jev = conexao.pergunta(&pede(&["ia", "jev", "--cache", "--json"]), None).await.expect("o Jev de lá");
    assert_eq!(jev["ok"], true, "{jev}");
    let recusa = conexao.pergunta(&pede(&["ia", "ordem", "desligar", "claude:nenhuma", "--json"]), None).await.expect("a resposta de lá");
    assert_ne!(recusa["ok"], true, "{recusa}");
    assert!(conexao.pergunta(&pede(&["ia", "ordem", "desligar", "claude:a b", "--json"]), None).await.is_err());
}

/// A tab's AI from the phone, on the test's daemon: which account each tab runs on, a conversation put to sleep (a tab
/// without Claude is not, and the computer says why), the sleeping ones, and a move refused there for a tab without AI.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_ia_da_aba_de_la() {
    let servidor = Servidor::novo("iab");
    let workspace = format!("teste-{}", std::process::id());
    servidor.workspace(&workspace);
    let chave = ChaveDeTeste::nova();
    servidor.autoriza(&chave);
    let conexao = Conexao::nova(servidor.computador(servidor.porta), chave);
    let pede = |p: &[&str]| p.iter().map(|s| s.to_string()).collect::<Vec<_>>();

    let abas = conexao.pergunta(&pede(&["ia", "abas", "--json"]), None).await.expect("as abas de lá");
    assert_eq!(abas["ok"], true, "{abas}");
    let dormiu = conexao.pergunta(&pede(&["restauro", "adormecer", "--agora", &workspace, "--aba", "1"]), None).await.expect("adormecer");
    assert_eq!(dormiu["adormecidas"], 0, "{dormiu}");
    assert!(dormiu["abas"][0]["situacao"].as_str().is_some_and(|s| !s.is_empty()), "{dormiu}");
    let dormindo = conexao.pergunta(&pede(&["restauro", "adormecidas"]), None).await.expect("adormecidas");
    assert!(dormindo["abas"].is_array(), "{dormindo}");
    let troca = conexao
        .pergunta(&pede(&["ia", "trocar", &format!("--ws={workspace}"), "--aba=1", "--para=claude:ordem", "--por=menu"]), None)
        .await
        .expect("a resposta da troca");
    assert_ne!(troca["ok"], true, "{troca}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn o_computador_que_so_aceita_senha() {
    let servidor = Servidor::novo("senha");
    let workspace = format!("teste-{}", std::process::id());
    let pid = servidor.workspace(&workspace);
    let la = servidor.so_senha(MethodKind::Password, "senha-de-teste").await;
    let (mut parear_la, linhas, codigo) = servidor.parear_la(la.porta);
    let chave = ChaveDeTeste::nova();

    // It takes no key, not even the code's: the app asks the person for the password, and the code is still good.
    assert_eq!(parear(&codigo, chave.clone(), "Telefone de teste", None).await.unwrap_err(), Erro::SoSenha);
    assert!(la.chaves.load(Ordering::SeqCst) > 0, "o servidor não contou a chave do código");
    assert_eq!(parear(&codigo, chave.clone(), "Telefone de teste", Some("outra")).await.unwrap_err(), Erro::SenhaRecusada);
    let computador =
        parear(&codigo, chave.clone(), "Telefone de teste", Some("senha-de-teste")).await.expect("o pareamento pela senha");
    assert_eq!(computador.chave_do_host, servidor.chave_do_host());
    // Kept sealed by the device, never as it was typed.
    let selada = computador.senha.clone().expect("a senha guardada");
    assert!(!selada.windows(b"senha-de-teste".len()).any(|j| j == b"senha-de-teste"));
    assert_eq!(chave.abre(&selada).unwrap(), b"senha-de-teste");
    // `keep host parear` saw it, and went: the device's key in `authorized_keys`, as after a pairing by the key.
    let resto: Vec<String> = linhas.map_while(Result::ok).collect();
    assert!(resto.iter().any(|l| l.starts_with("Pareado: keep-aparelho:Telefone-de-teste")), "{resto:?}");
    assert!(parear_la.wait().unwrap().success());
    let linha = linha_de_chave(&chave.blob(), "keep-aparelho:Telefone-de-teste").unwrap();
    assert_eq!(std::fs::read_to_string(servidor.dir.join("authorized_keys")).unwrap(), format!("restrict {linha}\n"));

    // Every login after is the password's, and no key is offered to it: it said it takes none.
    let chaves = la.chaves.load(Ordering::SeqCst);
    let conexao = Conexao::nova(computador.clone(), chave.clone());
    let workspaces = confere_o_daemon(&conexao, &servidor, pid).await;
    let aba = aba_de(&workspaces, &workspace);
    let (aberta, mut eventos) = anexa(&conexao, &workspace, aba);
    assert_eq!(eventos.ate(15, |e, _| matches!(e, Evento::Anexada(_))).await, Evento::Anexada(aba));
    eventos.ate(15, |e, _| matches!(e, Evento::Tela(_))).await;
    aberta.escreve(b"echo marca-$((40+2))\r".to_vec());
    eventos.ate(15, |_, t| t.contains("marca-42")).await;
    aberta.fecha();
    assert_eq!(la.chaves.load(Ordering::SeqCst), chaves, "a chave do aparelho foi oferecida a quem só aceita senha");

    // A password kept that does not open on this device (the Keystore's key gone, the file from another phone): the
    // person is asked for it again, and nothing is tried there meanwhile.
    let perdido = Computador { senha: Some(b"de outro aparelho".to_vec()), ..computador.clone() };
    let sem_ela = Conexao::nova(perdido.clone(), chave.clone());
    let tentativas = la.tentativas.load(Ordering::SeqCst);
    assert_eq!(sem_ela.lista().await.unwrap_err(), Erro::SenhaPerdida);
    assert_eq!(sem_ela.lista().await.unwrap_err(), Erro::SenhaPerdida);
    assert_eq!(la.tentativas.load(Ordering::SeqCst), tentativas, "uma senha foi tentada sem a guardada");
    let de_novo = nova_senha(&perdido, chave.clone(), "senha-de-teste").await.expect("a senha dada de novo");
    assert_eq!(chave.abre(de_novo.senha.as_ref().unwrap()).unwrap(), b"senha-de-teste");

    // The password changed there: the connection says so, once. Asked again (the list and the notifications ask
    // every few seconds), it does not try the old one again: an sshd with PAM locks the account after a few.
    *la.senha.lock().unwrap() = "senha-nova".into();
    let velha = Conexao::nova(computador.clone(), chave.clone());
    assert_eq!(velha.lista().await.unwrap_err(), Erro::SenhaRecusada);
    let tentativas = la.tentativas.load(Ordering::SeqCst);
    assert_eq!(velha.lista().await.unwrap_err(), Erro::SenhaRecusada);
    let (_aberta, mut eventos) = anexa(&velha, &workspace, aba);
    assert_eq!(eventos.ate(15, |_, _| true).await, Evento::Erro(Erro::SenhaRecusada));
    assert_eq!(la.tentativas.load(Ordering::SeqCst), tentativas, "a senha recusada foi tentada de novo");
    // Another one is kept only once it logs in.
    assert_eq!(nova_senha(&computador, chave.clone(), "errada").await.unwrap_err(), Erro::SenhaRecusada);
    let trocado = nova_senha(&computador, chave.clone(), "senha-nova").await.expect("a senha nova");
    assert_eq!(chave.abre(trocado.senha.as_ref().unwrap()).unwrap(), b"senha-nova");
    confere_o_daemon(&Conexao::nova(trocado, chave.clone()), &servidor, pid).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_senha_pedida_como_o_pam_pede() {
    let servidor = Servidor::novo("pam");
    let pid = servidor.workspace(&format!("teste-{}", std::process::id()));
    let la = servidor.so_senha(MethodKind::KeyboardInteractive, "senha-de-teste").await;
    let (mut parear_la, linhas, codigo) = servidor.parear_la(la.porta);
    let chave = ChaveDeTeste::nova();
    assert_eq!(parear(&codigo, chave.clone(), "Telefone", None).await.unwrap_err(), Erro::SoSenha);
    assert_eq!(parear(&codigo, chave.clone(), "Telefone", Some("outra")).await.unwrap_err(), Erro::SenhaRecusada);
    let computador = parear(&codigo, chave.clone(), "Telefone", Some("senha-de-teste")).await.expect("o pareamento");
    let _: Vec<String> = linhas.map_while(Result::ok).collect();
    assert!(parear_la.wait().unwrap().success());
    confere_o_daemon(&Conexao::nova(computador, chave), &servidor, pid).await;
}

/// The assistant's request (docs/android.md, "Assistente do celular"): with nothing configured there, said so; with a
/// command there, each of its answers comes as soon as it is written, only what is an answer, and a computer not
/// reached first passes the request on to the next.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn o_pedido_do_assistente_e_as_respostas_uma_a_uma() {
    let servidor = Servidor::novo("assist");
    let chave = ChaveDeTeste::nova();
    servidor.autoriza(&chave);
    let conexao = Conexao::nova(servidor.computador(servidor.porta), chave.clone());
    let falha = assistente(&[conexao.clone()], "que horas são", |r| panic!("resposta sem comando: {r:?}")).await.unwrap_err();
    assert_eq!(falha.fala.as_deref(), Some("O assistente não está configurado no computador."), "{falha:?}");

    // Two answers two seconds apart, a line between them that is no answer, and what it heard kept.
    let pasta = servidor.dir.join("ia/.config/keep");
    std::fs::create_dir_all(&pasta).unwrap();
    let ouvido = servidor.dir.join("ouvido");
    let comando = format!(
        "cat > {}; echo '{{\"texto\": \"já estou vendo\", \"voz\": true}}'; echo 'não é resposta'; sleep 2; \
         echo '{{\"texto\": \"https://exemplo\", \"voz\": false, \"audio\": \"AAEC\"}}'",
        ouvido.display()
    );
    std::fs::write(pasta.join("assistente"), format!("# o assistente de teste\n\n{comando}\n")).unwrap();
    let longe = Conexao::nova(servidor.computador(porta_livre()), chave.clone());
    let inicio = Instant::now();
    let mut chegadas = Vec::new();
    assistente(&[longe, conexao], "que horas são", |r| chegadas.push((r, inicio.elapsed()))).await.expect("o pedido");
    let fim = inicio.elapsed();
    let respostas: Vec<_> = chegadas.iter().map(|(r, _)| (r.texto.as_str(), r.voz)).collect();
    assert_eq!(respostas, [("já estou vendo", true), ("https://exemplo", false)]);
    let audios: Vec<_> = chegadas.iter().map(|(r, _)| r.audio.clone()).collect();
    assert_eq!(audios, [None, Some(vec![0, 1, 2])], "o áudio em base64 chega em bytes, só na resposta que o trouxe");
    assert!(fim - chegadas[0].1 >= Duration::from_millis(1500), "a primeira chegou junto com a segunda: {chegadas:?}, {fim:?}");
    assert_eq!(std::fs::read_to_string(&ouvido).unwrap(), "que horas são\n");
}
