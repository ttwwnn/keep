//! The person's config.lua in the app (docs/lua.md, fatia 3): what the macOS app's `LuaConfigWatcher` does.
//!
//! Read through the core (`keep lua conferir --json`) once the window that leads has brought back the tabs of a
//! restart (`lua_comecar`), and again whenever the file or a module it asked for is saved, made or removed: their
//! marks are looked at every second. Each reading goes to the windows (`keep://lua`), which take its theme, font and
//! keys and say what is wrong in the sidebar's footer (luaStore.ts). `keep lua rodar --com-o-app` runs its layouts and
//! its functions for events, and is started again, later each time, when it stops on a problem. Its standard input
//! is this app's: Windows closes it when the app is gone, even fallen, and the runner ends.
//!
//! Only the person's app, or a test app told which file to read (`KEEP_CONFIG`): a test app (`KEEP_STATE_DIR`) must
//! not run the person's functions in its daemon, nor take the lock their runner holds.

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const EVENT: &str = "keep://lua";

/// What of the terminal's look is the file's (luaConfig.ts `mergeLook`), kept for the next reading: `lua.json` in the
/// app's folder, beside its state.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Look {
    pub theme: Option<String>,
    pub family: Option<String>,
    pub size: Option<f64>,
}

/// What the windows are told, and ask for when they start.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Estado {
    /// The last answer of `keep lua conferir --json`.
    pub leitura: Option<Value>,
    /// How many readings there have been: the window that leads adopts the look of each once.
    pub leituras: u64,
    /// The last thing `keep lua rodar` said of the file, past what the reading says; a new reading forgets it.
    pub do_rodar: Option<String>,
    /// The footer's line put away with its ×, until something else is wrong.
    pub dispensada: Option<String>,
    pub aplicado: Look,
}

/// The core's command line, as the app runs it (`ia::core_command`).
pub type Nucleo = Arc<dyn Fn() -> Result<Command, String> + Send + Sync>;
/// How the windows are told of a new state.
pub type Avisa = Arc<dyn Fn(Estado) + Send + Sync>;

#[derive(Default)]
pub struct Lua {
    estado: Mutex<Estado>,
    comecou: AtomicBool,
}

impl Lua {
    pub fn estado(&self) -> Estado {
        self.estado.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn muda(&self, avisa: &Avisa, mudanca: impl FnOnce(&mut Estado)) {
        let agora = {
            let mut estado = self.estado.lock().unwrap_or_else(|e| e.into_inner());
            mudanca(&mut estado);
            estado.clone()
        };
        avisa(agora);
    }

    pub fn dispensar(&self, avisa: &Avisa, linha: String) {
        self.muda(avisa, |e| e.dispensada = Some(linha));
    }

    pub fn guardar_aplicado(&self, look: Look) {
        if let Some(arquivo) = arquivo_aplicado() {
            if let Ok(texto) = serde_json::to_vec(&look) {
                let _ = std::fs::write(arquivo, texto);
            }
        }
        self.estado.lock().unwrap_or_else(|e| e.into_inner()).aplicado = look;
    }
}

fn arquivo_aplicado() -> Option<PathBuf> {
    crate::settings::keep_dir().map(|d| d.join("lua.json"))
}

/// The person's app, or a test app told which file to read.
pub fn roda() -> bool {
    std::env::var_os("KEEP_CONFIG").is_some() || std::env::var_os("KEEP_STATE_DIR").is_none()
}

/// Start looking at the file, once.
pub fn comecar(lua: Arc<Lua>, nucleo: Nucleo, avisa: Avisa) {
    if lua.comecou.swap(true, Ordering::SeqCst) {
        return;
    }
    if let Some(look) = arquivo_aplicado()
        .and_then(|a| std::fs::read(a).ok())
        .and_then(|t| serde_json::from_slice::<Look>(&t).ok())
    {
        lua.estado.lock().unwrap_or_else(|e| e.into_inner()).aplicado = look;
    }
    std::thread::spawn(move || vigia(lua, nucleo, avisa, Duration::from_secs(1)));
}

/// A file's size and when it last changed; another one is the file saved again (the core's `marca_de`).
type Marca = (u64, Option<SystemTime>);

fn marcas(caminhos: &[PathBuf]) -> Vec<Option<Marca>> {
    caminhos.iter().map(|c| std::fs::metadata(c).ok().map(|m| (m.len(), m.modified().ok()))).collect()
}

fn problemas(leitura: &Value) -> Vec<&str> {
    leitura["problemas"].as_array().map(|p| p.iter().filter_map(Value::as_str).collect()).unwrap_or_default()
}

/// The file, then the modules it asked for.
fn caminhos(leitura: &Value) -> Vec<PathBuf> {
    let arquivo = leitura["arquivo"].as_str().map(PathBuf::from);
    let modulos = leitura["modulos"].as_array().into_iter().flatten().filter_map(Value::as_str).map(PathBuf::from);
    arquivo.into_iter().chain(modulos).collect()
}

/// A layout or a function for an event: work for the runner.
fn automatiza(leitura: &Value) -> bool {
    leitura["layouts"].as_array().is_some_and(|l| !l.is_empty())
        || leitura["eventos"].as_object().is_some_and(|e| !e.is_empty())
}

fn conferir(nucleo: &Nucleo) -> Result<Value, String> {
    let mut cmd = nucleo()?;
    cmd.args(["lua", "conferir", "--json"]).stdin(Stdio::null()).stderr(Stdio::null());
    // No deadline of its own: the core's clock ends the Lua in 5 s.
    let saida = cmd.output().map_err(|e| format!("o keep lua conferir não abriu: {e}"))?;
    serde_json::from_slice::<Value>(&saida.stdout)
        .ok()
        .filter(|v| v["arquivo"].is_string())
        .ok_or_else(|| format!("o keep lua conferir respondeu algo que não dá para ler (saiu com {:?})", saida.status.code()))
}

/// The waits before the runner is started again after it stopped on a problem: longer each time it stops, and the
/// shortest again once one has run a minute (the macOS app's `RunnerBackoff`).
const ESPERAS: [u64; 6] = [1, 2, 5, 10, 30, 60];

fn espera(paradas: &mut usize, rodou: Duration) -> Duration {
    if rodou >= Duration::from_secs(60) {
        *paradas = 0;
    }
    let segundos = ESPERAS[(*paradas).min(ESPERAS.len() - 1)];
    *paradas += 1;
    Duration::from_secs(segundos)
}

#[derive(Default)]
struct Rodar {
    quer: bool,
    filho: Option<(Child, ChildStdin, Instant)>,
    paradas: usize,
    de_novo_em: Option<Instant>,
}

impl Rodar {
    /// The runner as the last reading wants it: started, stopped, or started again after a wait.
    fn cuida(&mut self, lua: &Arc<Lua>, nucleo: &Nucleo, avisa: &Avisa) {
        if let Some((filho, _, desde)) = &mut self.filho {
            if let Ok(Some(status)) = filho.try_wait() {
                let rodou = desde.elapsed();
                self.filho = None;
                if status.success() {
                    // The file gone: a reading that finds it again starts another.
                    self.quer = false;
                } else {
                    let depois = espera(&mut self.paradas, rodou);
                    crate::settings::log(&format!("keep lua rodar saiu com {:?}; de novo em {} s", status.code(), depois.as_secs()));
                    self.de_novo_em = Some(Instant::now() + depois);
                }
            }
        }
        if !self.quer {
            if let Some((mut filho, ..)) = self.filho.take() {
                let _ = filho.kill();
                let _ = filho.wait();
            }
            self.de_novo_em = None;
            return;
        }
        if self.filho.is_some() || self.de_novo_em.is_some_and(|t| Instant::now() < t) {
            return;
        }
        self.de_novo_em = None;
        match comeca_rodar(lua, nucleo, avisa) {
            Ok(filho) => self.filho = Some((filho.0, filho.1, Instant::now())),
            Err(e) => {
                crate::settings::log(&e);
                self.de_novo_em = Some(Instant::now() + espera(&mut self.paradas, Duration::ZERO));
            }
        }
    }
}

/// `keep lua rodar --com-o-app`, its error output read line by line: each problem of the file it says, the footer's,
/// unless the reading says it already.
fn comeca_rodar(lua: &Arc<Lua>, nucleo: &Nucleo, avisa: &Avisa) -> Result<(Child, ChildStdin), String> {
    let mut cmd = nucleo()?;
    cmd.args(["lua", "rodar", "--com-o-app"]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
    let mut filho = cmd.spawn().map_err(|e| format!("o keep lua rodar não abriu: {e}"))?;
    let entrada = filho.stdin.take().ok_or("o keep lua rodar não abriu a entrada")?;
    if let Some(erros) = filho.stderr.take() {
        let (lua, avisa) = (Arc::clone(lua), Arc::clone(avisa));
        std::thread::spawn(move || {
            let mut leitor = BufReader::new(erros);
            let mut linha = Vec::new();
            // Read to the end whatever it writes (what the file prints too): a pipe left full stops the runner.
            while leitor.read_until(b'\n', &mut linha).is_ok_and(|n| n > 0) {
                let texto = String::from_utf8_lossy(&linha).trim().to_string();
                linha.clear();
                let Some(problema) = texto.strip_prefix("keep lua rodar: ").map(str::trim).filter(|p| !p.is_empty()) else {
                    continue;
                };
                let ja_dito = lua.estado().leitura.as_ref().is_some_and(|l| problemas(l).contains(&problema));
                if !ja_dito {
                    lua.muda(&avisa, |e| e.do_rodar = Some(problema.to_string()));
                }
            }
        });
    }
    Ok((filho, entrada))
}

/// Read the file now and whenever it, or a module of it, changes; keep the runner as each reading wants it.
fn vigia(lua: Arc<Lua>, nucleo: Nucleo, avisa: Avisa, volta: Duration) {
    let mut vistos: Vec<PathBuf> = Vec::new();
    let mut marcas_vistas: Vec<Option<Marca>> = Vec::new();
    let mut ler_em = Some(Instant::now());
    let mut rodar = Rodar::default();
    loop {
        // Before the core reads them: a file saved while it reads is another mark at the next look.
        let agora = marcas(&vistos);
        if ler_em.is_some_and(|t| Instant::now() >= t) || (!vistos.is_empty() && agora != marcas_vistas) {
            match conferir(&nucleo) {
                Ok(leitura) => {
                    let novos = caminhos(&leitura);
                    marcas_vistas = if novos == vistos { agora } else { marcas(&novos) };
                    vistos = novos;
                    ler_em = None;
                    // A file that did not run changes nothing but the footer: the runner keeps what it had.
                    if leitura["config"].is_object() {
                        rodar.quer = automatiza(&leitura);
                    }
                    let nada = problemas(&leitura).is_empty();
                    lua.muda(&avisa, |e| {
                        if nada {
                            e.dispensada = None;
                        }
                        e.leitura = Some(leitura);
                        e.leituras += 1;
                        e.do_rodar = None;
                    });
                }
                Err(e) => {
                    crate::settings::log(&e);
                    ler_em = Some(Instant::now() + Duration::from_secs(30));
                }
            }
        }
        rodar.cuida(&lua, &nucleo, &avisa);
        std::thread::sleep(volta);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_waits_grow_and_start_over_after_a_minute() {
        let mut paradas = 0;
        let esperas: Vec<u64> = (0..7).map(|_| espera(&mut paradas, Duration::ZERO).as_secs()).collect();
        assert_eq!(esperas, [1, 2, 5, 10, 30, 60, 60]);
        assert_eq!(espera(&mut paradas, Duration::from_secs(61)).as_secs(), 1);
        assert_eq!(espera(&mut paradas, Duration::from_secs(3)).as_secs(), 2);
    }

    /// Against a stand-in core: the first reading, a module saved that brings a new one, the runner started for a
    /// layout and what it says of the file, started again after it stops on a problem, and stopped when the file no
    /// longer has work for it.
    #[cfg(unix)]
    #[test]
    fn the_file_is_read_again_and_the_runner_kept_as_it_wants() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("keep-lua-app-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (resposta, modulo, log, codigo, fake) =
            (dir.join("resposta.json"), dir.join("tema.lua"), dir.join("log"), dir.join("codigo"), dir.join("keep"));
        // conferir answers what the test wrote; rodar says a problem and a print, then runs until the test writes the
        // code it stops with.
        let script = format!(
            "#!/bin/sh\ncase \"$2\" in\n  conferir) cat '{r}';;\n  rodar) echo \"rodar $$\" >> '{l}'; \
             echo 'olá do print' >&2; echo 'keep lua rodar: config.lua:9: falhou (ao aba_nova)' >&2; \
             echo 'keep lua rodar: keep.config.cor: campo desconhecido' >&2; \
             while :; do if [ -s '{c}' ]; then echo \"fim $$\" >> '{l}'; exit $(cat '{c}'); fi; sleep 0.1; done;;\nesac\n",
            r = resposta.display(),
            l = log.display(),
            c = codigo.display()
        );
        std::fs::write(&fake, script).unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let ler = |modulos: &str, layouts: &str, config: &str| {
            std::fs::write(
                &resposta,
                format!(
                    r#"{{"arquivo":"{a}","existe":true,"config":{config},"layouts":{layouts},"eventos":{{}},"modulos":[{modulos}],"problemas":["keep.config.cor: campo desconhecido"]}}"#,
                    a = dir.join("config.lua").display()
                ),
            )
            .unwrap();
        };
        std::fs::write(dir.join("config.lua"), "-- o arquivo").unwrap();
        ler(&format!("\"{}\"", modulo.display()), "[]", "{}");

        let lua = Arc::new(Lua::default());
        let ditos: Arc<Mutex<Vec<Estado>>> = Arc::default();
        let avisa: Avisa = {
            let ditos = Arc::clone(&ditos);
            Arc::new(move |e| ditos.lock().unwrap().push(e))
        };
        let nucleo: Nucleo = {
            let fake = fake.clone();
            Arc::new(move || Ok(Command::new(&fake)))
        };
        {
            let (lua, avisa) = (Arc::clone(&lua), Arc::clone(&avisa));
            std::thread::spawn(move || vigia(lua, nucleo, avisa, Duration::from_millis(100)));
        }
        let espera_ate = |o_que: &str, cond: &dyn Fn() -> bool| {
            let ate = Instant::now() + Duration::from_secs(10);
            while !cond() {
                assert!(Instant::now() < ate, "não aconteceu: {o_que}");
                std::thread::sleep(Duration::from_millis(50));
            }
        };
        let rodados = || std::fs::read_to_string(&log).unwrap_or_default().lines().map(String::from).collect::<Vec<_>>();
        let ultimo = || rodados().iter().rev().find_map(|l| l.strip_prefix("rodar ").map(String::from)).unwrap();
        let vivo = |pid: &str| Command::new("kill").args(["-0", pid]).status().is_ok_and(|s| s.success());

        espera_ate("a primeira leitura", &|| lua.estado().leituras == 1);
        assert!(rodados().is_empty(), "sem layout nem função, nenhum rodar");

        // A module that was not there, made: read again; a layout now, and the runner starts.
        ler(&format!("\"{}\"", modulo.display()), r#"[{"workspace":"api","abas":1}]"#, "{}");
        std::fs::write(&modulo, "keep.config.tema = 'Nord'").unwrap();
        espera_ate("a leitura do módulo feito", &|| lua.estado().leituras == 2);
        espera_ate("o rodar subir", &|| rodados().len() == 1);
        espera_ate("o problema do rodar", &|| lua.estado().do_rodar.is_some());
        assert_eq!(lua.estado().do_rodar.as_deref(), Some("config.lua:9: falhou (ao aba_nova)"), "o print não é problema, e o que a leitura já diz não se repete");

        // A file that does not run keeps the runner going.
        ler("", r#"[]"#, "null");
        std::fs::write(dir.join("config.lua"), "-- o arquivo, quebrado").unwrap();
        espera_ate("a leitura do arquivo quebrado", &|| lua.estado().leituras == 3);
        assert_eq!(lua.estado().do_rodar, None, "uma leitura nova esquece o que o rodar disse");
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(rodados().len(), 1, "nenhum rodar novo com o arquivo que não roda");
        assert!(vivo(&ultimo()), "o rodar segue com o arquivo que não roda");

        // Stopped on a problem: started again a second later.
        std::fs::write(&codigo, "1").unwrap();
        ler("", r#"[{"workspace":"api","abas":1}]"#, "{}");
        std::fs::write(dir.join("config.lua"), "-- o arquivo, o que para de rodar").unwrap();
        espera_ate("o rodar parar", &|| rodados().iter().any(|l| l.starts_with("fim")));
        std::fs::remove_file(&codigo).unwrap();
        espera_ate("o rodar subir de novo", &|| rodados().iter().filter(|l| l.starts_with("rodar")).count() >= 2);

        // No more work for it: stopped, and not started again.
        let ultimo = ultimo();
        let subidos = rodados().iter().filter(|l| l.starts_with("rodar")).count();
        ler("", "[]", "{}");
        std::fs::write(dir.join("config.lua"), "-- o arquivo, sem layout nenhum").unwrap();
        espera_ate("o rodar parar sem trabalho", &|| !vivo(&ultimo));
        std::thread::sleep(Duration::from_millis(1500));
        assert_eq!(rodados().iter().filter(|l| l.starts_with("rodar")).count(), subidos, "nenhum rodar novo sem trabalho");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
