//! The bridge of a tab open on a phone (`keep ponte --cede`, docs/android.md, "O tamanho da aba"): the daemon fits a
//! tab to its smallest viewer, so a phone that told its size would narrow the window of this Mac. The Mac never
//! changes: while a window here shows the tab, the bridge does not tell the phone's size, and the phone draws the
//! Mac's grid whole on its width (`ServerMsg::Fit`), with a smaller font. While no window here shows it (another tab
//! in front, the app's window closed), the phone tells its size, and the tab has the phone's width.
//!
//! What looks at the tab, the daemon does not say: it counts the clients of the tabs the app hides too. So the clients
//! write themselves down beside the daemon's socket (`anota`): the app's, with the file that says whether the tab is on
//! the screen; the ones of another computer, whose size the phone always leaves alone. One that did not (a `keep` in a
//! terminal of this Mac, or from before 0.3.257) is taken as on this Mac's screen.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use keep_proto::net::Stream;
use keep_proto::{CEDE_DA_PONTE, ClientMsg, MARCA_DA_PONTE, ServerMsg};

/// How often whether a window here shows the tab is asked: how long it may have the phone's width after it does.
const PASSO: Duration = Duration::from_millis(250);
/// How often the tab's grid and its clients are asked of the daemon.
const OLHA: Duration = Duration::from_secs(2);
/// The rows of a tab the phone left with its keyboard up. As short as it was then, an AI draws only a part of what it
/// asks (the Claude's trust in the folder, one option at a time), for who answers it without opening the tab.
const ALTURA: u16 = 30;
/// How often a tab on the phone's screen is said to be in sight: what puts the idle conversations to sleep hears of the
/// tabs the Mac's app shows, not of the phone's.
const A_VISTA: Duration = Duration::from_secs(120);
/// How long after this bridge attached its place among the tab's clients is sure: the one before may still be counted.
const ASSENTA: Duration = Duration::from_secs(1);

// ------------------------------------------------------------------------------------------ who looks, from this Mac

fn pasta() -> PathBuf {
    keep_proto::socket_path().with_extension("vistas")
}

/// Where a client shows its tab.
pub enum Mostra<'a> {
    /// On no screen of a computer: a phone's bridge, a tab kept without a window.
    Nada,
    /// On this Mac's, while this file says so (`attach::is_showing`).
    Aqui(&'a Path),
    /// On another computer's.
    Longe,
}

/// This process writes down that it is a client of the tab.
pub fn anota(workspace: &str, tab: u32, mostra: Mostra) {
    use std::os::unix::fs::DirBuilderExt;
    let pasta = pasta();
    let _ = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&pasta);
    let mostra = match mostra {
        Mostra::Nada => "-".into(),
        Mostra::Aqui(p) => p.to_string_lossy(),
        Mostra::Longe => "!".into(),
    };
    let _ = std::fs::write(pasta.join(std::process::id().to_string()), format!("{workspace}\n{tab}\n{mostra}\n"));
}

/// This client's tab is kept without a window from here on (`keeper`).
pub fn guardada() {
    let meu = pasta().join(std::process::id().to_string());
    let Ok(dito) = std::fs::read_to_string(&meu) else { return };
    let mut linhas = dito.lines();
    if let (Some(workspace), Some(Ok(tab))) = (linhas.next(), linhas.next().map(str::parse)) {
        anota(workspace, tab, Mostra::Nada);
    }
}

pub fn desanota() {
    let _ = std::fs::remove_file(pasta().join(std::process::id().to_string()));
}

/// Whether a client's tab is being looked at, and where.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Olhar {
    Nenhum,
    Daqui,
    DeLonge,
}

/// The clients of the tab that wrote themselves down, other than this process. What one that is gone left behind goes.
fn anotadas(pasta: &Path, workspace: &str, tab: u32) -> Vec<Olhar> {
    let Ok(dentro) = std::fs::read_dir(pasta) else { return Vec::new() };
    dentro
        .flatten()
        .filter_map(|f| {
            let pid: i32 = f.file_name().to_str()?.parse().ok()?;
            if pid == std::process::id() as i32 {
                return None;
            }
            // SAFETY: signal 0 only asks whether the process is there.
            if unsafe { libc::kill(pid, 0) } != 0 && io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH) {
                let _ = std::fs::remove_file(f.path());
                return None;
            }
            let dito = std::fs::read_to_string(f.path()).ok()?;
            let mut linhas = dito.lines();
            let dela = linhas.next()? == workspace && linhas.next()?.parse() == Ok(tab);
            dela.then(|| match linhas.next() {
                None | Some("-") => Olhar::Nenhum,
                Some("!") => Olhar::DeLonge,
                Some(p) if crate::attach::is_showing(Path::new(p)) => Olhar::Daqui,
                Some(_) => Olhar::Nenhum,
            })
        })
        .collect()
}

/// The tab came in the phone's sight: its conversation, if it hibernates, comes back by itself, as when the app of a
/// computer shows the tab (`keep restauro acordar`, which leaves alone what does not hibernate). In a process of its
/// own: this bridge ends with the phone's screen, and the conversation must not be left half way.
fn acorda(workspace: &str, tab: u32) {
    use std::os::unix::process::CommandExt;
    let Ok(keep) = std::env::current_exe() else { return };
    let filho = std::process::Command::new(keep)
        .args(["restauro", "acordar", "--workspace", workspace, "--aba", &tab.to_string()])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .process_group(0)
        .spawn();
    if let Ok(mut filho) = filho {
        std::thread::spawn(move || filho.wait());
    }
}

/// Whether the size is the computer's: `outros` clients besides the phone, the ones written down among them. A window
/// that shows the tab keeps its size, whoever uses what.
fn cede(outros: usize, anotadas: &[Olhar]) -> bool {
    outros > anotadas.len() || anotadas.iter().any(|o| *o != Olhar::Nenhum)
}

// ------------------------------------------------------------------------------------------------------- the bridge

struct Estado {
    /// The connection to the daemon, as written to.
    daemon: Stream,
    /// The one that took the place of the one just closed, for who reads it.
    nova: Option<Stream>,
    /// The tab this bridge attached to, and when it last did.
    aba: Option<(String, u32)>,
    anexou: Instant,
    /// The phone's size; zero while the tab is out of its sight.
    celular: (u16, u16),
    /// The size is this computer's: the phone's is not told.
    cede: bool,
    /// The tab's grid and its clients but this bridge, as the daemon last said, and when to ask again.
    grade: (u16, u16),
    outros: usize,
    olha_em: Instant,
    /// The grid last told the phone.
    dita: Option<(u16, u16)>,
}

impl Estado {
    /// Asks the daemon for the tab's grid and clients, of which `meus` are this bridge.
    fn olha(&mut self, meus: usize) {
        self.olha_em = Instant::now() + OLHA;
        let Some((workspace, tab)) = &self.aba else { return };
        let lista = || -> io::Result<Option<ServerMsg>> {
            let mut sock = keep_proto::net::connect(&keep_proto::socket_path())?;
            ClientMsg::List5.write(&mut sock)?;
            ServerMsg::read(&mut sock)
        };
        let Ok(Some(ServerMsg::Workspaces5(_, lista))) = lista() else { return };
        let achada = lista.iter().find(|w| &w.name == workspace).and_then(|w| w.tabs.iter().find(|t| t.id == *tab));
        let Some(t) = achada else { return };
        self.grade = (t.cols, t.rows);
        if meus == 0 || self.anexou.elapsed() >= ASSENTA {
            self.outros = (t.clients as usize).saturating_sub(meus);
        }
    }

    fn deve_ceder(&self) -> bool {
        let Some((workspace, tab)) = &self.aba else { return false };
        cede(self.outros, &anotadas(&pasta(), workspace, *tab))
    }

    /// The tab attached to again, telling the phone's size or not: the daemon then sends the whole screen, drawn on
    /// the grid there is.
    fn troca(&mut self, cede: bool) {
        self.cede = cede;
        let Some((workspace, tab)) = self.aba.clone() else { return };
        let (cols, rows) = if cede { (0, 0) } else { self.celular };
        // Told on the connection there is, before anything else: the window here has its size back at once.
        let _ = ClientMsg::Resize { cols, rows }.write(&mut self.daemon);
        if !cede {
            self.grade = self.celular;
        }
        let refaz = || -> io::Result<(Stream, Stream)> {
            let mut nova = keep_proto::net::connect(&keep_proto::socket_path())?;
            ClientMsg::Attach { workspace, tab, cols, rows }.write(&mut nova)?;
            Ok((nova.try_clone()?, nova))
        };
        if let Ok((le, escreve)) = refaz() {
            self.nova = Some(le);
            let velha = std::mem::replace(&mut self.daemon, escreve);
            let _ = velha.shutdown(std::net::Shutdown::Both);
            self.anexou = Instant::now();
        }
        self.olha_em = Instant::now() + OLHA;
    }

    /// The grid to tell the phone, when it is another than it was told.
    fn a_dizer(&mut self) -> Option<ServerMsg> {
        let agora = if self.grade == self.celular { (0, 0) } else { self.grade };
        (self.dita.replace(agora) != Some(agora)).then_some(ServerMsg::Fit { cols: agora.0, rows: agora.1 })
    }

    /// The phone leaves the tab, at the phone's size: not at the keyboard's.
    fn sai(&mut self) {
        let (cols, rows) = self.celular;
        if cols > 0 && rows < ALTURA && !self.cede {
            let _ = ClientMsg::Resize { cols, rows: ALTURA }.write(&mut self.daemon);
        }
    }

    /// What the phone sent, on its way to the daemon.
    fn do_celular(&mut self, msg: ClientMsg) -> io::Result<()> {
        match msg {
            ClientMsg::Attach { workspace, tab, cols, rows } => {
                anota(&workspace, tab, Mostra::Nada);
                self.aba = Some((workspace.clone(), tab));
                self.celular = (cols, rows);
                self.olha(0);
                self.cede = cols > 0 && self.deve_ceder();
                self.anexou = Instant::now();
                if cols > 0 {
                    acorda(&workspace, tab);
                }
                let (cols, rows) = if self.cede { (0, 0) } else { (cols, rows) };
                ClientMsg::Attach { workspace, tab, cols, rows }.write(&mut self.daemon)
            }
            ClientMsg::Resize { cols, rows } => {
                if cols == 0 {
                    self.sai();
                }
                let escondida = self.celular.0 == 0;
                self.celular = (cols, rows);
                if cols == 0 {
                    return ClientMsg::Resize { cols, rows }.write(&mut self.daemon);
                }
                if escondida {
                    // What the tab wrote meanwhile was drawn on the computer's grid: the whole screen again.
                    self.olha(1);
                    let cede = self.deve_ceder();
                    self.troca(cede);
                    if let Some((workspace, tab)) = &self.aba {
                        acorda(workspace, *tab);
                    }
                } else if !self.cede {
                    ClientMsg::Resize { cols, rows }.write(&mut self.daemon)?;
                    self.grade = self.celular;
                    self.olha_em = Instant::now() + PASSO;
                }
                Ok(())
            }
            msg => msg.write(&mut self.daemon),
        }
    }
}

/// `keep ponte --cede=<seconds since the phone was touched>`, over a connection to the daemon: the bridge of one
/// attach. The seconds, which the phone still sends, no longer count: whether a window here shows the tab decides.
pub fn ponte(daemon: Stream) -> i32 {
    let Ok(mut leitura) = daemon.try_clone() else { return 1 };
    let saida = Arc::new(Mutex::new(io::stdout()));
    if saida.lock().unwrap().write_all(&[CEDE_DA_PONTE, MARCA_DA_PONTE].concat()).and_then(|()| io::stdout().flush()).is_err() {
        return 1;
    }
    let agora = Instant::now();
    let estado = Arc::new(Mutex::new(Estado {
        daemon,
        nova: None,
        aba: None,
        anexou: agora,
        celular: (0, 0),
        cede: false,
        grade: (0, 0),
        outros: 0,
        olha_em: agora,
        dita: None,
    }));

    // The phone's, to the daemon. Its end is the bridge's.
    let dele = Arc::clone(&estado);
    std::thread::spawn(move || {
        let mut entrada = io::stdin().lock();
        while let Ok(Some(msg)) = ClientMsg::read(&mut entrada) {
            if dele.lock().unwrap().do_celular(msg).is_err() {
                break;
            }
        }
        let mut e = dele.lock().unwrap();
        e.sai();
        e.aba = None;
        let _ = e.daemon.shutdown(std::net::Shutdown::Both);
    });

    // Whose the size is, looked at while the tab is on the phone's screen.
    let (vigia, dizer) = (Arc::clone(&estado), Arc::clone(&saida));
    std::thread::spawn(move || {
        // Coming in sight said it already (`acorda`).
        let mut dito_em = Instant::now();
        loop {
            std::thread::sleep(PASSO);
            if dito_em.elapsed() >= A_VISTA {
                dito_em = Instant::now();
                let na_tela = {
                    let e = vigia.lock().unwrap();
                    e.aba.clone().filter(|_| e.celular.0 > 0)
                };
                if let Some((workspace, tab)) = na_tela {
                    let _ = keep_restauro::adormecer::a_vista(&workspace, tab);
                }
            }
            {
                let mut e = vigia.lock().unwrap();
                // Nothing told yet: the first screen, on its way, says it.
                if e.aba.is_none() || e.celular.0 == 0 || e.dita.is_none() {
                    continue;
                }
                if Instant::now() >= e.olha_em {
                    e.olha(1);
                }
                let cede = e.deve_ceder();
                if cede != e.cede {
                    e.troca(cede);
                    continue;
                }
            }
            // Only if nothing is being written: a phone whose network stopped must not hold the window here.
            let Ok(mut saida) = dizer.try_lock() else { continue };
            let Some(fit) = vigia.lock().unwrap().a_dizer() else { continue };
            let _ = fit.write(&mut *saida);
        }
    });

    // The daemon's, to the phone.
    loop {
        let Ok(Some(msg)) = ServerMsg::read(&mut leitura) else {
            match estado.lock().unwrap().nova.take() {
                Some(nova) => leitura = nova,
                None => break,
            }
            continue;
        };
        let mut saida = saida.lock().unwrap();
        // The grid the screen that comes is drawn on, before it.
        if matches!(msg, ServerMsg::Repaint(_)) {
            let fit = {
                let mut e = estado.lock().unwrap();
                e.olha(1);
                e.a_dizer()
            };
            if fit.is_some_and(|f| f.write(&mut *saida).is_err()) {
                break;
            }
        }
        if msg.write(&mut *saida).is_err() {
            break;
        }
    }
    desanota();
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn so_cede_a_quem_olha() {
        use Olhar::*;
        // Alone on the tab.
        assert!(!cede(0, &[]));
        // A client of the app's on a tab it hides: nobody looks.
        assert!(!cede(1, &[Nenhum]));
        // On this Mac's screen, used or not: the Mac's. So one that did not say.
        assert!(cede(1, &[Daqui]));
        assert!(cede(2, &[Nenhum]));
        assert!(cede(1, &[]));
        // On another computer's: its own.
        assert!(cede(1, &[DeLonge]));
    }

    #[test]
    fn as_anotadas_sao_as_vivas_da_aba() {
        let dir = std::env::temp_dir().join(format!("keep-vistas-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mostra = dir.join("showing");
        std::fs::write(&mostra, "1").unwrap();
        let escreve = |pid: u32, linha: String| std::fs::write(dir.join(pid.to_string()), linha).unwrap();
        // Alive: the test's parent. Another tab's, and this process's own, are not among them.
        let vivo = unsafe { libc::getppid() } as u32;
        escreve(vivo, format!("orion\n7\n{}\n", mostra.display()));
        escreve(std::process::id(), format!("orion\n7\n{}\n", mostra.display()));
        assert_eq!(anotadas(&dir, "orion", 7), [Olhar::Daqui]);
        assert_eq!(anotadas(&dir, "orion", 8), []);
        assert_eq!(anotadas(&dir, "outro", 7), []);
        std::fs::write(&mostra, "0").unwrap();
        assert_eq!(anotadas(&dir, "orion", 7), [Olhar::Nenhum]);
        escreve(vivo, "orion\n7\n!\n".into());
        assert_eq!(anotadas(&dir, "orion", 7), [Olhar::DeLonge]);
        escreve(vivo, "orion\n7\n-\n".into());
        assert_eq!(anotadas(&dir, "orion", 7), [Olhar::Nenhum]);
        // Gone: what it wrote goes too.
        let mut morto = std::process::Command::new("/usr/bin/true").spawn().unwrap();
        morto.wait().unwrap();
        escreve(morto.id(), "orion\n7\n-\n".into());
        assert_eq!(anotadas(&dir, "orion", 7), [Olhar::Nenhum]);
        assert!(!dir.join(morto.id().to_string()).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
