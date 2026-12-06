//! `keep lua rodar`: the file's layouts made when their workspaces do not exist, and its handlers run when their
//! events happen. One per file, held by a lock beside it; the clock counts the time the Lua runs, never what it waits
//! for from a method of the API (`keep.esperar`, say).

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::eventos::{self, Evento, Retrato};
use super::{Api, Carga, Lidos, Marca, PROBLEMA, RELOGIO, USO, layout, marca_de, valor};

/// How often the tabs and the file are looked at.
const VOLTA: Duration = Duration::from_secs(1);
/// How often the named hosts are asked, each by its own connection through ssh.
const VOLTA_DOS_HOSTS: Duration = Duration::from_secs(10);

/// The methods of the control API, by name, as the Lua has them (`aba.nova` is `keep.aba.nova`).
pub(super) fn metodos() -> Vec<String> {
    crate::api::metodos().into_iter().map(|m| m.nome.to_string()).collect()
}

/// A method of the control API, called in this process: its input checked against the method's schema, as
/// `keep api chamar` checks it.
fn api_do_keep(nome: &str, entrada: &Value) -> Result<(Value, i32), String> {
    crate::api::chamar_metodo(nome, entrada).map_err(|f| f.mensagem)
}

// ------------------------------------------------------------------------------------------------ the clock

/// How long the Lua has run in the current call — of a handler, or of the file itself — not counting the time it waited
/// for a method of the API.
struct Relogio {
    base: Instant,
    /// When the Lua started running again (milliseconds since `base`, plus one), or 0 when it is not running.
    desde: AtomicU64,
    /// How long it ran before that, in this call.
    antes: AtomicU64,
    /// What runs: the event, or the file.
    o_que: Mutex<String>,
}

impl Relogio {
    fn novo() -> Relogio {
        Relogio { base: Instant::now(), desde: AtomicU64::new(0), antes: AtomicU64::new(0), o_que: Mutex::default() }
    }

    fn agora(&self) -> u64 {
        self.base.elapsed().as_millis() as u64 + 1
    }

    fn comeca(&self, o_que: &str) {
        *self.o_que.lock().unwrap_or_else(|e| e.into_inner()) = o_que.to_string();
        self.antes.store(0, Ordering::SeqCst);
        self.desde.store(self.agora(), Ordering::SeqCst);
    }

    fn pausa(&self) {
        let desde = self.desde.swap(0, Ordering::SeqCst);
        if desde != 0 {
            self.antes.fetch_add(self.agora() - desde, Ordering::SeqCst);
        }
    }

    fn volta(&self) {
        self.desde.store(self.agora(), Ordering::SeqCst);
    }

    fn para(&self) {
        self.desde.store(0, Ordering::SeqCst);
        self.antes.store(0, Ordering::SeqCst);
    }

    /// How long the Lua has run in this call, while it runs.
    fn passou(&self) -> Option<Duration> {
        let desde = self.desde.load(Ordering::SeqCst);
        (desde != 0).then(|| Duration::from_millis(self.antes.load(Ordering::SeqCst) + self.agora().saturating_sub(desde)))
    }
}

/// Past `RELOGIO` of Lua in one call, the process ends, with what it was running said: a loop in C cannot be stopped
/// any other way. Whoever started it (the app) starts it again, and the tabs never notice.
fn vigia(relogio: Arc<Relogio>, arquivo: String) {
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_millis(100));
            if relogio.passou().is_some_and(|d| d > RELOGIO) {
                let o_que = relogio.o_que.lock().unwrap_or_else(|e| e.into_inner()).clone();
                eprintln!("keep lua rodar: {arquivo}: passou de {} s rodando ({o_que}), e o Keep o parou", RELOGIO.as_secs());
                std::process::exit(PROBLEMA);
            }
        }
    });
}

// ------------------------------------------------------------------------------------------------ the lock

/// The lock that keeps one `keep lua rodar` per file: `.config.lua.rodar`, beside the file, in a folder that must be the
/// user's alone (as the file's must). It also keeps which layouts were made for which daemon, so that a `rodar` that
/// starts again does not open again what the person closed.
fn trava(arquivo: &Path) -> Result<File, String> {
    let real = std::fs::canonicalize(arquivo).map_err(|e| format!("{}: {e}", arquivo.display()))?;
    let pasta = real.parent().ok_or_else(|| format!("{}: não tem pasta", arquivo.display()))?;
    let meta = std::fs::metadata(pasta).map_err(|e| format!("{}: {e}", pasta.display()))?;
    super::so_do_usuario(pasta, &meta)?;
    let nome = real.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let caminho = pasta.join(format!(".{nome}.rodar"));
    let mut abrir = std::fs::OpenOptions::new();
    abrir.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        abrir.mode(0o600).custom_flags(libc::O_NOFOLLOW);
    }
    let f = abrir.open(&caminho).map_err(|e| format!("{}: {e}", caminho.display()))?;
    match f.try_lock() {
        Ok(()) => Ok(f),
        Err(std::fs::TryLockError::WouldBlock) => {
            // Not a problem of the file: said on the standard output, which an app does not show.
            println!("keep lua rodar: outro já roda para {}; este espera ele sair", arquivo.display());
            f.lock().map_err(|e| format!("{}: {e}", caminho.display()))?;
            Ok(f)
        }
        Err(std::fs::TryLockError::Error(e)) => Err(format!("{}: {e}", caminho.display())),
    }
}

/// The layouts made for one daemon.
#[derive(Default, Debug, PartialEq)]
struct Feitos {
    daemon: (i64, i64),
    layouts: BTreeSet<String>,
}

impl Feitos {
    fn le(f: &mut File) -> Feitos {
        let mut texto = String::new();
        let _ = f.rewind().and_then(|_| f.read_to_string(&mut texto));
        let v: Value = serde_json::from_str(&texto).unwrap_or_default();
        let daemon = (v["daemon"][0].as_i64().unwrap_or(0), v["daemon"][1].as_i64().unwrap_or(0));
        let layouts = v["layouts"].as_array().into_iter().flatten().filter_map(|l| l.as_str().map(String::from)).collect();
        Feitos { daemon, layouts }
    }

    fn grava(&self, f: &mut File) {
        let texto = json!({ "daemon": [self.daemon.0, self.daemon.1], "layouts": self.layouts }).to_string();
        let _ = f.set_len(0).and_then(|_| f.rewind()).and_then(|_| f.write_all(texto.as_bytes()));
    }
}

// ------------------------------------------------------------------------------------------------ the hosts

/// Whether the daemon of a named host answers through `keep host servir`, at the address the apps keep (docs/remoto.md):
/// a host nobody here is using has no address, and does not answer.
fn responde(host: &str) -> bool {
    let endereco = keep_proto::host_address(host);
    #[cfg(unix)]
    if !endereco.exists() {
        return false;
    }
    let Ok(mut s) = keep_proto::net::connect(&endereco) else { return false };
    s.set_read_timeout(Some(Duration::from_secs(5))).ok();
    if keep_proto::ClientMsg::List.write(&mut s).is_err() {
        return false;
    }
    matches!(keep_proto::ServerMsg::read(&mut s), Ok(Some(keep_proto::ServerMsg::Workspaces(_))))
}

/// The named hosts and whether each answers, asked every `VOLTA_DOS_HOSTS` by a thread of their own: a host slow to
/// answer holds no handler up.
fn vigia_hosts() -> Arc<Mutex<Option<BTreeMap<String, bool>>>> {
    let visto = Arc::new(Mutex::new(None));
    let guarda = Arc::clone(&visto);
    std::thread::spawn(move || {
        loop {
            let agora: BTreeMap<String, bool> =
                crate::remoto::hosts().into_iter().map(|h| (h.nome.clone(), responde(&h.nome))).collect();
            *guarda.lock().unwrap_or_else(|e| e.into_inner()) = Some(agora);
            std::thread::sleep(VOLTA_DOS_HOSTS);
        }
    });
    visto
}

// ------------------------------------------------------------------------------------------------ the runner

struct Executor {
    arquivo: PathBuf,
    /// The API as the runner calls it (`ls`, the layouts), and as the handlers do: the clock waits while it answers.
    api: Rc<Api>,
    api_lua: Rc<Api>,
    relogio: Arc<Relogio>,
    trava: File,
    carga: Option<Carga>,
    marca: Option<Marca>,
    /// The modules the last run of the file asked for, each with its mark then.
    modulos: Vec<(PathBuf, Option<Marca>)>,
    retrato: Option<Retrato>,
    feitos: Feitos,
    hosts: Option<BTreeMap<String, bool>>,
    sem_daemon: bool,
    /// Where what goes wrong with the file is said: the error output, one line each, which the apps show. What is only
    /// news (another runner holds the file, no daemon, the file gone) goes to the standard output.
    diz: Box<dyn Fn(&str)>,
}

impl Executor {
    fn novo(arquivo: &Path, api: Rc<Api>, mut trava: File, diz: Box<dyn Fn(&str)>) -> Executor {
        let relogio = Arc::new(Relogio::novo());
        let api_lua: Rc<Api> = {
            let (relogio, api) = (Arc::clone(&relogio), Rc::clone(&api));
            Rc::new(move |metodo, entrada| {
                relogio.pausa();
                let resposta = api(metodo, entrada);
                relogio.volta();
                resposta
            })
        };
        let feitos = Feitos::le(&mut trava);
        Executor {
            arquivo: arquivo.to_path_buf(),
            api,
            api_lua,
            relogio,
            trava,
            carga: None,
            marca: None,
            modulos: Vec::new(),
            retrato: None,
            feitos,
            hosts: None,
            sem_daemon: false,
            diz,
        }
    }

    /// Run the file again when it, or a module it asked for, changed; a file that does not run keeps the handlers of the
    /// last one that did. `false` when the file is gone.
    fn le_arquivo(&mut self) -> bool {
        let Some(marca) = marca_de(&self.arquivo) else { return false };
        if self.marca == Some(marca) && self.modulos.iter().all(|(m, antes)| marca_de(m) == *antes) {
            return true;
        }
        self.marca = Some(marca);
        let lidos = Lidos::default();
        self.relogio.comeca("lendo o arquivo");
        let lido = super::carrega_arquivo(&self.arquivo, Rc::clone(&self.api_lua), &lidos);
        self.relogio.para();
        self.modulos = lidos.borrow().clone();
        match lido {
            Ok(carga) => {
                for p in &carga.registro.borrow().problemas {
                    (self.diz)(p);
                }
                self.carga = Some(carga);
            }
            Err(e) => (self.diz)(&e),
        }
        true
    }

    /// A look at the tabs: the layouts not yet made for this daemon, and the events since the last look.
    fn abas(&mut self) {
        let Some(carga) = &self.carga else { return };
        let ls = match (self.api)("ls", &json!({})) {
            Ok((ls, _)) => ls,
            Err(e) => {
                // Not a problem of the file, and the app that started this one sees the daemon itself: the
                // standard output, once.
                if !self.sem_daemon {
                    println!("keep lua rodar: {e}");
                }
                self.sem_daemon = true;
                self.retrato = None;
                return;
            }
        };
        self.sem_daemon = false;
        let agora = Retrato::de(&ls);
        if self.feitos.daemon != agora.daemon {
            self.feitos = Feitos { daemon: agora.daemon, layouts: BTreeSet::new() };
        }
        let existem: BTreeSet<&str> = agora.workspaces().into_iter().collect();
        let mut feitos_agora = false;
        let layouts = carga.registro.borrow().layouts.clone();
        for l in &layouts {
            if !self.feitos.layouts.insert(l.workspace.clone()) {
                continue;
            }
            feitos_agora = true;
            // A workspace that exists — opened before, or brought back after a restart — is not touched.
            if existem.contains(l.workspace.as_str()) {
                continue;
            }
            let chamar = |metodo: &str, e: &Value| (self.api)(metodo, e).map(|(v, _)| v);
            for problema in layout::aplica(l, &chamar) {
                (self.diz)(&problema);
            }
        }
        if feitos_agora {
            self.feitos.grava(&mut self.trava);
        }
        let eventos = self.retrato.as_ref().map(|antes| eventos::das_abas(antes, &agora)).unwrap_or_default();
        self.retrato = Some(agora);
        for ev in &eventos {
            self.dispara(ev);
        }
    }

    /// The hosts as last seen; the events of those that came or went.
    fn hosts(&mut self, agora: BTreeMap<String, bool>) {
        let eventos = self.hosts.as_ref().map(|antes| eventos::dos_hosts(antes, &agora)).unwrap_or_default();
        self.hosts = Some(agora);
        for ev in &eventos {
            self.dispara(ev);
        }
    }

    fn quer_hosts(&self) -> bool {
        self.carga.as_ref().is_some_and(|c| c.registro.borrow().handlers.iter().any(|(n, _)| n.starts_with("host_")))
    }

    /// Each handler of the event, in the order the file gave them, each with its own instructions and clock. One that
    /// errs is said, and the next one runs.
    fn dispara(&self, ev: &Evento) {
        let Some(carga) = &self.carga else { return };
        let handlers: Vec<mlua::Function> =
            carga.registro.borrow().handlers.iter().filter(|(n, _)| *n == ev.nome).map(|(_, f)| f.clone()).collect();
        for f in handlers {
            let feito = valor::de_json(&carga.lua, &ev.dados).and_then(|dados| {
                carga.gasto.set(0);
                carga.ativo.set(true);
                self.relogio.comeca(&format!("ao {}", ev.nome));
                let feito = f.call::<()>(dados);
                self.relogio.para();
                carga.ativo.set(false);
                feito
            });
            if let Err(e) = feito {
                (self.diz)(&format!("{} (ao {})", super::mensagem(&e), ev.nome));
            }
        }
    }
}

/// `--com-o-app`: the process ends when its standard input does. The app that started it holds the other end, and the
/// system closes it when the app is gone, even when it fell: a runner never outlives the app that looks after it, nor
/// waits for the lock of one that did.
fn ate_a_entrada_fechar() {
    std::thread::spawn(|| {
        let mut lixo = [0u8; 256];
        let mut entrada = std::io::stdin().lock();
        loop {
            match entrada.read(&mut lixo) {
                Ok(0) => break,
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
        std::process::exit(0);
    });
}

/// `keep lua rodar [ARQUIVO] [--com-o-app]`: runs until the file is gone (0), the app that started it is (0, with
/// `--com-o-app`), or it cannot hold its lock (1).
pub(super) fn cli(args: &[String]) -> i32 {
    let mut dado = None;
    let mut com_o_app = false;
    for a in args {
        if a == "--com-o-app" {
            com_o_app = true;
            continue;
        }
        if a.starts_with('-') || dado.is_some() {
            eprintln!("uso: keep lua rodar [ARQUIVO] [--com-o-app]");
            return USO;
        }
        dado = Some(PathBuf::from(a));
    }
    if com_o_app {
        ate_a_entrada_fechar();
    }
    let Some(arquivo) = dado.or_else(super::arquivo_padrao) else {
        eprintln!("keep: não sei onde fica a pasta pessoal (HOME)");
        return PROBLEMA;
    };
    if marca_de(&arquivo).is_none() {
        println!("não há config.lua em {} (docs/lua.md diz o que pôr nele)", arquivo.display());
        return 0;
    }
    let trava = match trava(&arquivo) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("keep lua rodar: {e}");
            return PROBLEMA;
        }
    };
    let diz = Box::new(|m: &str| eprintln!("keep lua rodar: {m}"));
    let mut executor = Executor::novo(&arquivo, Rc::new(api_do_keep), trava, diz);
    vigia(Arc::clone(&executor.relogio), arquivo.display().to_string());
    let mut hosts = None;
    loop {
        if !executor.le_arquivo() {
            println!("keep lua rodar: {} saiu do lugar; até a próxima", arquivo.display());
            return 0;
        }
        executor.abas();
        if executor.quer_hosts() {
            let visto = hosts.get_or_insert_with(vigia_hosts);
            let agora = visto.lock().unwrap_or_else(|e| e.into_inner()).clone();
            if let Some(agora) = agora {
                executor.hosts(agora);
            }
        }
        std::thread::sleep(VOLTA);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A folder of the test's own, the user's alone.
    fn pasta(nome: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("keep-lua-rodar-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        dir
    }

    fn escreve(arquivo: &Path, texto: &str) {
        std::fs::write(arquivo, texto).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(arquivo, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
    }

    /// A daemon of the test's: the answer of `ls` it gives, and each method called with its input.
    #[derive(Default)]
    struct Falso {
        ls: RefCell<Value>,
        chamadas: RefCell<Vec<(String, Value)>>,
    }

    fn aba(ws: &str, id: i64, saidas: u64, codigo: i64) -> Value {
        json!({ "workspace": ws, "aba": id, "nome": ws, "painelDe": null, "estado": "idle", "saidas": saidas,
                "codigoDeSaida": codigo, "estadoDaAba": null })
    }

    fn ls(abas: Vec<Value>) -> Value {
        json!({ "ok": true, "daemon": { "pid": 7, "inicioMs": 100 }, "abas": abas })
    }

    fn executor(nome: &str, texto: &str) -> (Executor, Rc<Falso>, Rc<RefCell<Vec<String>>>, PathBuf) {
        let dir = pasta(nome);
        let arquivo = dir.join("config.lua");
        escreve(&arquivo, texto);
        let falso = Rc::new(Falso { ls: RefCell::new(ls(vec![])), ..Default::default() });
        let f = Rc::clone(&falso);
        let api: Rc<Api> = Rc::new(move |metodo, entrada| {
            if metodo == "ls" {
                return Ok((f.ls.borrow().clone(), 0));
            }
            f.chamadas.borrow_mut().push((metodo.to_string(), entrada.clone()));
            match metodo {
                "rodar" if entrada["comando"] == "falha" => Err("o comando falhou".into()),
                "esperar" => Ok((json!({ "ok": true, "codigo": 3 }), 3)),
                _ => Ok((json!({ "ok": true, "aba": 40 }), 0)),
            }
        });
        let ditos = Rc::new(RefCell::new(Vec::new()));
        let d = Rc::clone(&ditos);
        let diz = Box::new(move |m: &str| d.borrow_mut().push(m.to_string()));
        let e = Executor::novo(&arquivo, api, trava(&arquivo).unwrap(), diz);
        (e, falso, ditos, arquivo)
    }

    #[test]
    fn a_layout_is_made_once_for_a_daemon_and_never_over_what_exists() {
        let (mut e, falso, ditos, arquivo) = executor(
            "layout",
            "keep.layout('api', { abas = { { nome = 'servidor', rodar = 'make' } } })
             keep.layout('web', { abas = { { rodar = 'npm start' } } })",
        );
        *falso.ls.borrow_mut() = ls(vec![aba("web", 1, 0, 0)]);
        assert!(e.le_arquivo());
        e.abas();
        let feitas: Vec<String> = falso.chamadas.borrow().iter().map(|(m, v)| format!("{m} {}", v["workspace"])).collect();
        assert_eq!(feitas, vec!["aba.nova \"api\"", "aba.renomear \"api\"", "rodar \"api\""], "{:?}", ditos.borrow());
        // Closed by the person, it is not made again, not by this runner nor by the next.
        *falso.ls.borrow_mut() = ls(vec![aba("web", 1, 0, 0)]);
        e.abas();
        drop(e);
        let mut outra = File::open(arquivo.with_file_name(".config.lua.rodar")).unwrap();
        assert_eq!(Feitos::le(&mut outra).layouts, ["api", "web"].map(String::from).into());
        let (mut e, falso, _, _) = executor("layout-volta", "keep.layout('api', { abas = { { rodar = 'make' } } })");
        e.feitos = Feitos { daemon: (7, 100), layouts: ["api".to_string()].into() };
        e.le_arquivo();
        e.abas();
        assert_eq!(falso.chamadas.borrow().len(), 0);
        // Another daemon is another start: the layout is made again.
        *falso.ls.borrow_mut() = json!({ "ok": true, "daemon": { "pid": 8, "inicioMs": 200 }, "abas": [] });
        e.abas();
        assert_eq!(falso.chamadas.borrow().len(), 2);
    }

    #[test]
    fn a_handler_gets_its_event_and_reaches_the_tabs_through_the_api() {
        let (mut e, falso, ditos, _) = executor(
            "evento",
            "keep.ao('comando_terminou', function(ev)
                if ev.codigo ~= 0 then
                  local r, codigo = keep.esperar{ workspace = ev.workspace, aba = ev.aba }
                  keep.estado{ workspace = ev.workspace, aba = ev.aba, texto = 'falhou com ' .. ev.codigo .. ' e ' .. codigo, nivel = 'bloqueado' }
                end
              end)
              keep.ao('comando_terminou', function(ev) error('segunda') end)
              keep.ao('comando_terminou', function(ev) local ok, erro = pcall(keep.rodar, { workspace = 'x', aba = 1, comando = 'falha' }) assert(not ok and erro == 'keep.rodar: o comando falhou', erro) end)
              keep.ao('comando_terminou', function(ev)
                keep.rodar{ workspace = 'x', aba = 1, comando = 'falha' }
              end)",
        );
        e.le_arquivo();
        *falso.ls.borrow_mut() = ls(vec![aba("api", 2, 4, 0)]);
        e.abas();
        assert_eq!(falso.chamadas.borrow().len(), 0, "the first look is the start, not news");
        *falso.ls.borrow_mut() = ls(vec![aba("api", 2, 5, 1)]);
        e.abas();
        let chamadas = falso.chamadas.borrow().clone();
        assert_eq!(chamadas[0], ("esperar".to_string(), json!({ "workspace": "api", "aba": 2 })));
        assert_eq!(
            chamadas[1],
            (
                "estado".to_string(),
                json!({ "workspace": "api", "aba": 2, "texto": "falhou com 1 e 3", "nivel": "bloqueado" })
            )
        );
        assert_eq!(chamadas[2].0, "rodar");
        let ditos = ditos.borrow();
        assert_eq!(ditos.len(), 2, "{ditos:?}");
        assert!(ditos[0].starts_with("config.lua:7: segunda (ao comando_terminou)"), "{ditos:?}");
        // A method that fails is said at the line that called it, as an error of the file's own.
        assert_eq!(ditos[1], "config.lua:10: keep.rodar: o comando falhou (ao comando_terminou)");
    }

    #[test]
    fn the_api_is_not_reached_while_the_file_runs() {
        let (mut e, falso, ditos, _) = executor("fora", "keep.rodar{ workspace = 'x', aba = 1, comando = 'ls' }");
        e.le_arquivo();
        assert!(e.carga.is_none());
        assert!(ditos.borrow()[0].contains("keep.rodar: só vale dentro de uma função de keep.ao"), "{:?}", ditos.borrow());
        assert_eq!(falso.chamadas.borrow().len(), 0);
    }

    /// Each call of a handler has the whole of the instructions: ten calls of a handler that spends most of them pass.
    #[test]
    fn each_call_of_a_handler_has_its_own_instructions() {
        let (mut e, falso, ditos, _) = executor(
            "instrucoes",
            "keep.ao('aba_nova', function(ev) for i = 1, 2.2e6 do end end)
             keep.ao('estado_mudou', function(ev) while true do end end)",
        );
        e.le_arquivo();
        e.abas();
        for i in 1..=10 {
            *falso.ls.borrow_mut() = ls((1..=i).map(|id| aba("api", id, 0, 0)).collect());
            e.abas();
        }
        assert_eq!(ditos.borrow().len(), 0, "{:?}", ditos.borrow());
        let mut com_estado = aba("api", 1, 0, 0);
        com_estado["estadoDaAba"] = json!({ "nivel": "trabalhando", "texto": "x", "desdeMs": 1 });
        *falso.ls.borrow_mut() = ls(vec![com_estado]);
        e.abas();
        assert!(ditos.borrow()[0].contains("passou de 20 milhões de instruções (ao estado_mudou)"), "{:?}", ditos.borrow());
    }

    /// A file saved again is run again; one that does not run leaves the handlers of the last that did.
    #[test]
    fn a_file_saved_again_is_run_again_and_a_broken_one_keeps_the_last() {
        let (mut e, falso, ditos, arquivo) = executor("de-novo", "keep.ao('aba_nova', function() keep.quem() end)");
        e.le_arquivo();
        e.abas();
        std::thread::sleep(Duration::from_millis(20));
        escreve(&arquivo, "keep.ao('aba_nova', function() keep.ver{ workspace = 'api', aba = 1 } end)\n-- outra");
        e.le_arquivo();
        *falso.ls.borrow_mut() = ls(vec![aba("api", 1, 0, 0)]);
        e.abas();
        assert_eq!(falso.chamadas.borrow().iter().map(|(m, _)| m.as_str()).collect::<Vec<_>>(), vec!["ver"]);
        escreve(&arquivo, "keep.ao('aba_nova', function() end) x.y = 1 -- quebrado, e maior");
        e.le_arquivo();
        assert!(ditos.borrow()[0].starts_with("config.lua:1:"), "{:?}", ditos.borrow());
        *falso.ls.borrow_mut() = ls(vec![aba("api", 1, 0, 0), aba("api", 2, 0, 0)]);
        e.abas();
        assert_eq!(falso.chamadas.borrow().len(), 2, "the last file that ran still answers");
        std::fs::remove_file(&arquivo).unwrap();
        assert!(!e.le_arquivo());
    }

    /// A module saved again runs the file again, and so does one made after the file asked for it.
    #[test]
    fn a_module_saved_or_made_runs_the_file_again() {
        let (mut e, falso, ditos, arquivo) = executor(
            "modulo",
            "local m = require 'acoes' keep.ao('aba_nova', m.ao_abrir) keep.ao('aba_nova', require('depois'))",
        );
        let acoes = arquivo.with_file_name("acoes.lua");
        let marca = |texto: &str| {
            format!("return {{ ao_abrir = function(ev) keep.estado{{ workspace = ev.workspace, aba = ev.aba, texto = '{texto}' }} end }}")
        };
        escreve(&acoes, &marca("v1"));
        e.le_arquivo();
        assert!(ditos.borrow()[0].contains("depois.lua"), "the module not made yet is said: {:?}", ditos.borrow());
        assert!(e.carga.is_none());
        escreve(&arquivo.with_file_name("depois.lua"), "return function() end");
        e.le_arquivo();
        e.abas();
        *falso.ls.borrow_mut() = ls(vec![aba("api", 1, 0, 0)]);
        e.abas();
        std::thread::sleep(Duration::from_millis(20));
        escreve(&acoes, &marca("v2, salvo de novo"));
        assert!(e.le_arquivo());
        *falso.ls.borrow_mut() = ls(vec![aba("api", 1, 0, 0), aba("api", 2, 0, 0)]);
        e.abas();
        let textos: Vec<Value> = falso.chamadas.borrow().iter().map(|(_, v)| v["texto"].clone()).collect();
        assert_eq!(textos, vec![json!("v1"), json!("v2, salvo de novo")], "{:?}", ditos.borrow());
    }

    #[test]
    fn a_host_that_comes_and_goes_reaches_its_handlers() {
        let (mut e, falso, _, _) = executor(
            "hosts",
            "keep.ao('host_conectou', function(ev) keep.estado{ texto = 'veio ' .. ev.host } end)
             keep.ao('host_caiu', function(ev) keep.estado{ texto = 'foi ' .. ev.host } end)",
        );
        e.le_arquivo();
        assert!(e.quer_hosts());
        e.hosts([("srv".to_string(), false)].into());
        e.hosts([("srv".to_string(), true)].into());
        e.hosts([("srv".to_string(), false)].into());
        let textos: Vec<Value> = falso.chamadas.borrow().iter().map(|(_, v)| v["texto"].clone()).collect();
        assert_eq!(textos, vec![json!("veio srv"), json!("foi srv")]);
    }

    #[test]
    fn the_clock_counts_the_lua_and_not_the_wait() {
        let mut r = Relogio::novo();
        assert_eq!(r.passou(), None);
        r.comeca("ao aba_nova");
        // Move the clock's origin instead of depending on the thread scheduler to sleep precisely.
        r.base -= Duration::from_millis(30);
        let antes = r.agora();
        let rodou = r.passou().unwrap();
        assert!(rodou >= Duration::from_millis(30));
        r.pausa();
        let margem_pausa = r.agora() - antes;
        assert_eq!(r.passou(), None, "waiting for the API is not running");
        r.base -= Duration::from_secs(60);
        let antes = r.agora();
        r.volta();
        let passou = r.passou().unwrap();
        let margem = Duration::from_millis(margem_pausa + r.agora() - antes);
        assert!((rodou..=rodou + margem).contains(&passou), "{passou:?}");
        r.para();
        assert_eq!(r.passou(), None);
    }

    #[test]
    fn one_runner_holds_the_file() {
        let dir = pasta("trava");
        let arquivo = dir.join("config.lua");
        escreve(&arquivo, "");
        let primeira = trava(&arquivo).unwrap();
        let caminho = dir.join(".config.lua.rodar");
        let outra = std::fs::OpenOptions::new().read(true).write(true).open(&caminho).unwrap();
        assert!(matches!(outra.try_lock(), Err(std::fs::TryLockError::WouldBlock)));
        drop(primeira);
        assert!(outra.try_lock().is_ok());
    }
}
