//! The bridge of a tab open on a phone (`keep ponte --cede`, docs/android.md, "O tamanho da aba"): the daemon fits a
//! tab to its smallest viewer, so a phone that told its size would narrow the window of whoever is at this Mac. The
//! bridge tells the phone's size only while nobody is using this Mac's window on the tab, and takes it back at the
//! first key or mouse move here: from here, with the phone's network up or not.
//!
//! The size goes to the last one touched. The Mac has it from a key or a mouse move on, and for `PARADO` after; past
//! that, the phone has it once it is touched (the tab opened, the terminal touched, a key). A Mac and a phone both
//! left alone on a tab do not trade it back and forth.
//!
//! What looks at the tab, the daemon does not say: it counts the clients of the tabs the app hides too. So the clients
//! write themselves down beside the daemon's socket (`anota`): the app's, with the file that says whether the tab is on
//! the screen; the ones of another computer, whose size the phone always leaves alone. One that did not (a `keep` in a
//! terminal of this Mac, or from before this) is taken as on this Mac's screen.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use keep_proto::net::Stream;
use keep_proto::{CEDE_DA_PONTE, ClientMsg, MARCA_DA_PONTE, ServerMsg};

/// How long after its last key or mouse move this Mac still counts as in use, in seconds.
const PARADO: f64 = 15.0;
/// How often the Mac's last key or mouse move is asked for: how long its window may stay at the phone's size after it.
const PASSO: Duration = Duration::from_millis(250);
/// How often the tab's grid and its clients are asked of the daemon.
const OLHA: Duration = Duration::from_secs(2);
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

/// Whether this Mac is in use: idle for `ocioso` seconds, the phone touched `tocado` seconds ago.
// shortcut: any key or mouse move counts, in another app too, and whether Keep's window is in front is not asked;
// ask it when a phone should keep its size while somebody works in another app on this Mac.
fn em_uso(ocioso: f64, tocado: f64) -> bool {
    ocioso < PARADO || ocioso < tocado
}

/// Whether the size is the computer's: `outros` clients besides the phone, the ones written down among them.
fn cede(outros: usize, anotadas: &[Olhar], em_uso: impl FnOnce() -> bool) -> bool {
    anotadas.contains(&Olhar::DeLonge)
        || ((outros > anotadas.len() || anotadas.contains(&Olhar::Daqui)) && em_uso())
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
    /// When the phone was last touched.
    tocado: Instant,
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
        cede(self.outros, &anotadas(&pasta(), workspace, *tab), || {
            em_uso(keep_restauro::continuar::ocioso_ha(), self.tocado.elapsed().as_secs_f64())
        })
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
                let (cols, rows) = if self.cede { (0, 0) } else { (cols, rows) };
                ClientMsg::Attach { workspace, tab, cols, rows }.write(&mut self.daemon)
            }
            ClientMsg::Resize { cols, rows } => {
                let escondida = self.celular.0 == 0;
                self.celular = (cols, rows);
                if cols == 0 {
                    return ClientMsg::Resize { cols, rows }.write(&mut self.daemon);
                }
                self.tocado = Instant::now();
                if escondida {
                    // What the tab wrote meanwhile was drawn on the computer's grid: the whole screen again.
                    self.olha(1);
                    let cede = self.deve_ceder();
                    self.troca(cede);
                } else if !self.cede {
                    ClientMsg::Resize { cols, rows }.write(&mut self.daemon)?;
                    self.grade = self.celular;
                    self.olha_em = Instant::now() + PASSO;
                }
                Ok(())
            }
            msg => {
                // A key typed is the phone touched; what its terminal answers a program by itself (ESC first) is not.
                if matches!(&msg, ClientMsg::Input(b) if b.first() != Some(&0x1b)) {
                    self.tocado = Instant::now();
                }
                msg.write(&mut self.daemon)
            }
        }
    }
}

/// `keep ponte --cede=<seconds since the phone was touched>`, over a connection to the daemon: the bridge of one
/// attach. The seconds, because one made again after the network dropped is not the phone touched.
pub fn ponte(daemon: Stream, tocado: u64) -> i32 {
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
        tocado: agora.checked_sub(Duration::from_secs(tocado)).unwrap_or(agora),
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
        e.aba = None;
        let _ = e.daemon.shutdown(std::net::Shutdown::Both);
    });

    // Whose the size is, looked at while the tab is on the phone's screen.
    let (vigia, dizer) = (Arc::clone(&estado), Arc::clone(&saida));
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(PASSO);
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
    fn o_tamanho_e_de_quem_foi_tocado_por_ultimo() {
        // A key on the Mac a moment ago, whatever the phone did since.
        assert!(em_uso(0.2, 0.0));
        assert!(em_uso(PARADO - 1.0, 2.0));
        // The Mac left alone, and the phone touched after it: the phone's.
        assert!(!em_uso(40.0, 3.0));
        // Both left alone, the Mac the last one touched: it stays the Mac's.
        assert!(em_uso(40.0, 50.0));
    }

    #[test]
    fn so_cede_a_quem_olha() {
        use Olhar::*;
        // Alone on the tab.
        assert!(!cede(0, &[], || true));
        // A client of the app's on a tab it hides: nobody looks.
        assert!(!cede(1, &[Nenhum], || true));
        // On this Mac's screen: as long as the Mac is in use. So one that did not say.
        assert!(cede(1, &[Daqui], || true));
        assert!(!cede(1, &[Daqui], || false));
        assert!(cede(2, &[Nenhum], || true));
        assert!(!cede(2, &[Nenhum], || false));
        // On another computer's, whose use is not known here: always.
        assert!(cede(1, &[DeLonge], || false));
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
