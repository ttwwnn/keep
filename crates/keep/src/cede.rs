//! The bridge of a tab open on a phone (`keep ponte --cede`, docs/android.md, "O tamanho da aba"): the phone always
//! fits. It tells its size while the tab is on its screen, and the daemon, which fits a tab to its smallest viewer,
//! gives the tab the phone's width, with this Mac's window on it too: the window keeps its own size and shows the
//! narrower grid. The phone looking away (0×0: another screen, its screen off, the app behind) or gone gives the tab
//! back to the window here.
//!
//! The grid may still be another than the phone's: fewer rows in the window here, or a narrower one. The bridge tells
//! the phone the grid to draw (`ServerMsg::Fit`) when it is another, before the screen drawn on it.

use std::io::{self, Write};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use keep_proto::net::Stream;
use keep_proto::{CEDE_DA_PONTE, ClientMsg, MARCA_DA_PONTE, ServerMsg};

/// How soon after the phone tells a new size the tab's grid is asked for.
const PASSO: Duration = Duration::from_millis(250);
/// How often the tab's grid is asked of the daemon: a window here that changes it does not tell the phone.
const OLHA: Duration = Duration::from_secs(2);

struct Estado {
    /// The connection to the daemon, as written to.
    daemon: Stream,
    /// The one that took the place of the one just closed, for who reads it.
    nova: Option<Stream>,
    /// The tab this bridge attached to.
    aba: Option<(String, u32)>,
    /// The phone's size; zero while the tab is out of its sight.
    celular: (u16, u16),
    /// The tab's grid, as the daemon last said, and when to ask again.
    grade: (u16, u16),
    olha_em: Instant,
    /// The grid last told the phone.
    dita: Option<(u16, u16)>,
}

impl Estado {
    /// Asks the daemon for the tab's grid.
    fn olha(&mut self) {
        self.olha_em = Instant::now() + OLHA;
        let Some((workspace, tab)) = &self.aba else { return };
        let lista = || -> io::Result<Option<ServerMsg>> {
            let mut sock = keep_proto::net::connect(&keep_proto::socket_path())?;
            ClientMsg::List5.write(&mut sock)?;
            ServerMsg::read(&mut sock)
        };
        let Ok(Some(ServerMsg::Workspaces5(_, lista))) = lista() else { return };
        let achada = lista.iter().find(|w| &w.name == workspace).and_then(|w| w.tabs.iter().find(|t| t.id == *tab));
        if let Some(t) = achada {
            self.grade = (t.cols, t.rows);
        }
    }

    /// The tab attached to again at the phone's size: the daemon then sends the whole screen, drawn on that grid.
    fn refaz(&mut self) {
        let Some((workspace, tab)) = self.aba.clone() else { return };
        let (cols, rows) = self.celular;
        let refaz = || -> io::Result<(Stream, Stream)> {
            let mut nova = keep_proto::net::connect(&keep_proto::socket_path())?;
            ClientMsg::Attach { workspace, tab, cols, rows }.write(&mut nova)?;
            Ok((nova.try_clone()?, nova))
        };
        match refaz() {
            Ok((le, escreve)) => {
                self.nova = Some(le);
                let velha = std::mem::replace(&mut self.daemon, escreve);
                let _ = velha.shutdown(std::net::Shutdown::Both);
            }
            // The size at least, on the connection there is.
            Err(_) => {
                let _ = ClientMsg::Resize { cols, rows }.write(&mut self.daemon);
            }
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
        match &msg {
            ClientMsg::Attach { workspace, tab, cols, rows } => {
                self.aba = Some((workspace.clone(), *tab));
                self.celular = (*cols, *rows);
            }
            ClientMsg::Resize { cols, rows } => {
                let escondida = self.celular.0 == 0;
                self.celular = (*cols, *rows);
                if escondida && *cols > 0 {
                    // What the tab wrote meanwhile was drawn on the window's grid here: the whole screen again.
                    self.refaz();
                    return Ok(());
                }
                self.olha_em = Instant::now() + PASSO;
            }
            _ => {}
        }
        msg.write(&mut self.daemon)
    }
}

/// `keep ponte --cede=<seconds since the phone was touched>`, over a connection to the daemon: the bridge of one
/// attach. The seconds, which the phone still sends, no longer count: it has its width whenever it looks.
pub fn ponte(daemon: Stream) -> i32 {
    let Ok(mut leitura) = daemon.try_clone() else { return 1 };
    let saida = Arc::new(Mutex::new(io::stdout()));
    if saida.lock().unwrap().write_all(&[CEDE_DA_PONTE, MARCA_DA_PONTE].concat()).and_then(|()| io::stdout().flush()).is_err() {
        return 1;
    }
    let estado = Arc::new(Mutex::new(Estado {
        daemon,
        nova: None,
        aba: None,
        celular: (0, 0),
        grade: (0, 0),
        olha_em: Instant::now(),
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

    // The grid, looked at while the tab is on the phone's screen.
    let (vigia, dizer) = (Arc::clone(&estado), Arc::clone(&saida));
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(PASSO);
            {
                let mut e = vigia.lock().unwrap();
                // Nothing told yet: the first screen, on its way, says it.
                if e.aba.is_none() || e.celular.0 == 0 || e.dita.is_none() || Instant::now() < e.olha_em {
                    continue;
                }
                e.olha();
            }
            // Only if nothing is being written: a phone whose network stopped must not hold this up.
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
                e.olha();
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
    0
}
