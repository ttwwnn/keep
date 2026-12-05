//! The person's `config.lua` (docs/lua.md), run in a Lua that reaches nothing outside the file and its folder, and
//! checked: `keep lua conferir` says what it found, to a person or, in JSON, to the apps; `keep lua rodar` makes its
//! layouts and runs its handlers when their events happen.
//!
//! The Lua never runs in the daemon or in an app. It runs in this process, and a script that errs, loops or blows up
//! takes this process down and nothing else.

mod atalhos;
mod eventos;
mod layout;
mod rodar;
mod valor;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use mlua::chunk::ChunkMode;
use mlua::{HookTriggers, Lua, LuaOptions, StdLib, Table, Value as Lv, VmState};
use serde_json::{Map, Value, json};

use atalhos::Plataforma;

/// What one run may take: memory; instructions (the whole file, or one call of a handler); and time on the clock, which
/// also counts what runs in C — a pattern match, say — where no instruction is counted.
const MEMORIA: usize = 32 << 20;
const INSTRUCOES: u64 = 20_000_000;
const PASSO: u32 = 10_000;
const RELOGIO: Duration = Duration::from_secs(5);
/// The largest file read: the config, or a module it requires.
const ARQUIVO_MAX: usize = 1 << 20;

const PROBLEMA: i32 = 1;
const USO: i32 = 2;

/// Where the person's file is: `KEEP_CONFIG`; else `config.lua` in `$XDG_CONFIG_HOME/keep`, or in `~/.config/keep`
/// (macOS, Linux) or `%APPDATA%\keep` (Windows) — the folder of `atalhos.json` (docs/atalhos.md).
pub fn arquivo_padrao() -> Option<PathBuf> {
    let var = |nome: &str| std::env::var_os(nome).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(arquivo) = var("KEEP_CONFIG") {
        return Some(arquivo);
    }
    let pasta = var("XDG_CONFIG_HOME").map(|x| x.join("keep"));
    #[cfg(windows)]
    let pasta = pasta.or_else(|| var("APPDATA").map(|a| a.join("keep")));
    #[cfg(not(windows))]
    let pasta = pasta.or_else(|| var("HOME").map(|h| h.join(".config").join("keep")));
    pasta.map(|p| p.join("config.lua"))
}

// ------------------------------------------------------------------------------------------------ reading a file

/// The bytes of `caminho`, if they are the user's alone: a plain file, the user's (or the system's, as in a nix
/// store), that no one else may write, in a folder no one else may write. Read from the handle that was checked.
fn le_do_usuario(caminho: &Path) -> Result<Vec<u8>, String> {
    let diz = |e: std::io::Error| format!("{}: {e}", caminho.display());
    let real = std::fs::canonicalize(caminho).map_err(diz)?;
    let arquivo = std::fs::File::open(&real).map_err(diz)?;
    let meta = arquivo.metadata().map_err(diz)?;
    if !meta.is_file() {
        return Err(format!("{}: não é um arquivo comum", caminho.display()));
    }
    so_do_usuario(&real, &meta)?;
    if let Some(pasta) = real.parent() {
        so_do_usuario(pasta, &std::fs::metadata(pasta).map_err(diz)?)?;
    }
    let mut texto = Vec::new();
    arquivo.take(ARQUIVO_MAX as u64 + 1).read_to_end(&mut texto).map_err(diz)?;
    if texto.len() > ARQUIVO_MAX {
        return Err(format!("{}: passa de 1 MiB", caminho.display()));
    }
    Ok(texto)
}

#[cfg(unix)]
fn so_do_usuario(caminho: &Path, meta: &std::fs::Metadata) -> Result<(), String> {
    use std::os::unix::fs::MetadataExt;
    if meta.uid() != unsafe { libc::geteuid() } && meta.uid() != 0 {
        return Err(format!("{}: é de outro usuário, e o Keep só lê o que é seu", caminho.display()));
    }
    if meta.mode() & 0o022 != 0 {
        let c = caminho.display();
        return Err(format!("{c}: outros podem gravar nele, e o Keep só lê o que só você grava (chmod go-w '{c}')"));
    }
    Ok(())
}

/// On Windows: owned by the user (or by the administrators or the system, who own what an elevated program makes),
/// and nothing in its list lets everyone, the authenticated users or the users write it.
#[cfg(windows)]
fn so_do_usuario(caminho: &Path, _meta: &std::fs::Metadata) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, LocalFree};
    use windows_sys::Win32::Security::Authorization::{
        GetEffectiveRightsFromAclW, GetNamedSecurityInfoW, NO_MULTIPLE_TRUSTEE, SE_FILE_OBJECT, TRUSTEE_IS_SID,
        TRUSTEE_IS_WELL_KNOWN_GROUP, TRUSTEE_W,
    };
    use windows_sys::Win32::Security::{
        ACL, CreateWellKnownSid, DACL_SECURITY_INFORMATION, EqualSid, GetTokenInformation, OWNER_SECURITY_INFORMATION,
        PSECURITY_DESCRIPTOR, PSID, TOKEN_QUERY, TOKEN_USER, TokenUser, WELL_KNOWN_SID_TYPE, WinAuthenticatedUserSid,
        WinBuiltinAdministratorsSid, WinBuiltinUsersSid, WinLocalSystemSid, WinWorldSid,
    };
    use windows_sys::Win32::Storage::FileSystem::{FILE_APPEND_DATA, FILE_WRITE_DATA, WRITE_DAC, WRITE_OWNER};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    // `canonicalize` gives `\\?\C:\…`: the plain form, for the call and for the person (a share's `\\?\UNC\` stays).
    let mut largo: Vec<u16> = caminho.as_os_str().encode_wide().collect();
    let prefixo: Vec<u16> = r"\\?\".encode_utf16().collect();
    if largo.starts_with(&prefixo) && !largo[prefixo.len()..].starts_with(&r"UNC\".encode_utf16().collect::<Vec<_>>()) {
        largo.drain(..prefixo.len());
    }
    let c = String::from_utf16_lossy(&largo);
    largo.push(0);
    let (mut dono, mut dacl, mut sd): (PSID, *mut ACL, PSECURITY_DESCRIPTOR) = (null_mut(), null_mut(), null_mut());
    let info = OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;
    let r = unsafe {
        GetNamedSecurityInfoW(largo.as_ptr(), SE_FILE_OBJECT, info, &mut dono, null_mut(), &mut dacl, null_mut(), &mut sd)
    };
    if r != 0 {
        return Err(format!("{c}: não foi possível ler as permissões (erro {r})"));
    }
    struct Livre(PSECURITY_DESCRIPTOR);
    impl Drop for Livre {
        fn drop(&mut self) {
            unsafe { LocalFree(self.0) };
        }
    }
    let _livre = Livre(sd);

    // A SID in words of 4 bytes, the alignment the structure asks for.
    let conhecido = |tipo: WELL_KNOWN_SID_TYPE| {
        let mut sid = [0u32; 17];
        let mut tam = std::mem::size_of_val(&sid) as u32;
        (unsafe { CreateWellKnownSid(tipo, null_mut(), sid.as_mut_ptr().cast(), &mut tam) } != 0).then_some(sid)
    };
    let mut token: HANDLE = null_mut();
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(format!("{c}: não foi possível saber quem é o usuário"));
    }
    let mut usuario = [0u64; 64];
    let mut tam = 0u32;
    let lido = unsafe {
        GetTokenInformation(token, TokenUser, usuario.as_mut_ptr().cast(), std::mem::size_of_val(&usuario) as u32, &mut tam)
    };
    unsafe { CloseHandle(token) };
    if lido == 0 {
        return Err(format!("{c}: não foi possível saber quem é o usuário"));
    }
    let usuario = unsafe { (*(usuario.as_ptr() as *const TOKEN_USER)).User.Sid };
    let donos = [WinBuiltinAdministratorsSid, WinLocalSystemSid].map(conhecido);
    let do_usuario = unsafe { EqualSid(dono, usuario) } != 0
        || donos.iter().flatten().any(|sid| unsafe { EqualSid(dono, sid.as_ptr() as PSID) } != 0);
    if !do_usuario {
        return Err(format!("{c}: é de outro usuário, e o Keep só lê o que é seu"));
    }
    if dacl.is_null() {
        return Err(format!("{c}: não tem lista de acesso, e qualquer um pode gravar nele"));
    }
    for tipo in [WinWorldSid, WinAuthenticatedUserSid, WinBuiltinUsersSid] {
        let Some(mut sid) = conhecido(tipo) else { continue };
        let quem = TRUSTEE_W {
            pMultipleTrustee: null_mut(),
            MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
            TrusteeForm: TRUSTEE_IS_SID,
            TrusteeType: TRUSTEE_IS_WELL_KNOWN_GROUP,
            ptstrName: sid.as_mut_ptr().cast(),
        };
        let mut direitos = 0u32;
        if unsafe { GetEffectiveRightsFromAclW(dacl, &quem, &mut direitos) } != 0 {
            return Err(format!("{c}: não foi possível ler as permissões"));
        }
        if direitos & (FILE_WRITE_DATA | FILE_APPEND_DATA | WRITE_DAC | WRITE_OWNER) != 0 {
            return Err(format!("{c}: outros usuários podem gravar nele, e o Keep só lê o que só você grava"));
        }
    }
    Ok(())
}

// ------------------------------------------------------------------------------------------------ the closed Lua

/// A file's size and when it last changed: another one is a file saved again.
type Marca = (u64, Option<SystemTime>);

fn marca_de(arquivo: &Path) -> Option<Marca> {
    let m = std::fs::metadata(arquivo).ok()?;
    Some((m.len(), m.modified().ok()))
}

/// The modules a run of the file asked `require` for, found or not, each with its mark from before it was read: what to
/// look at to know the file must run again.
type Lidos = Rc<RefCell<Vec<(PathBuf, Option<Marca>)>>>;

/// A Lua that reaches nothing outside: the base library without its loaders, `string` without `dump`, `table`, `math`
/// and `utf8`; no `io`, `os`, `package`, `debug` or `coroutine`. `require` reads only from `pasta` (and says each module
/// in `lidos`), `print` writes to stderr (stdout is the answer's), and every `PASSO` instructions count against `gasto`.
fn lua_fechado(pasta: &Path, gasto: Rc<Cell<u64>>, lidos: Lidos) -> mlua::Result<Lua> {
    let lua = Lua::new_with(StdLib::STRING | StdLib::TABLE | StdLib::MATH | StdLib::UTF8, LuaOptions::default())?;
    lua.set_memory_limit(MEMORIA)?;
    let g = lua.globals();
    for nome in ["dofile", "loadfile", "load", "collectgarbage", "warn"] {
        g.raw_set(nome, Lv::Nil)?;
    }
    g.get::<Table>("string")?.raw_set("dump", Lv::Nil)?;
    let tostring: mlua::Function = g.get("tostring")?;
    let print = lua.create_function(move |_, args: mlua::MultiValue| {
        let partes = args.into_iter().map(|v| tostring.call::<String>(v)).collect::<mlua::Result<Vec<_>>>()?;
        eprintln!("{}", partes.join("\t"));
        Ok(())
    })?;
    g.raw_set("print", print)?;
    g.raw_set("require", requisitor(&lua, pasta, lidos)?)?;
    lua.set_hook(HookTriggers::new().every_nth_instruction(PASSO), move |_, debug| {
        gasto.set(gasto.get() + u64::from(PASSO));
        if gasto.get() <= INSTRUCOES {
            return Ok(VmState::Continue);
        }
        let onde = match (debug.source().short_src, debug.current_line()) {
            (Some(arquivo), Some(linha)) => format!("{arquivo}:{linha}: "),
            _ => String::new(),
        };
        Err(mlua::Error::runtime(format!("{onde}passou de {} milhões de instruções", INSTRUCOES / 1_000_000)))
    })?;
    Ok(lua)
}

/// `require "nome"`: `nome.lua` from the config's folder (`require "a.b"`: `a/b.lua`), read as the config is read —
/// the user's alone, text only, never bytecode — run once, and a module that comes back to itself refused.
fn requisitor(lua: &Lua, pasta: &Path, lidos: Lidos) -> mlua::Result<mlua::Function> {
    let pasta = pasta.to_path_buf();
    let carregados = lua.create_table()?;
    let carregando = RefCell::new(HashSet::<String>::new());
    lua.create_function(move |lua, nome: String| {
        let valido = nome.len() <= 100
            && nome.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'));
        if !valido {
            let nome = crate::plain(&nome);
            return Err(mlua::Error::runtime(format!(
                "require \"{nome}\": um módulo é um nome de letras, dígitos e _, com . entre pastas, na pasta do config.lua"
            )));
        }
        let pronto: Lv = carregados.raw_get(nome.as_str())?;
        if !pronto.is_nil() {
            return Ok(pronto);
        }
        if !carregando.borrow_mut().insert(nome.clone()) {
            return Err(mlua::Error::runtime(format!("require \"{nome}\": o módulo pede a si mesmo")));
        }
        let mut caminho = pasta.clone();
        caminho.extend(nome.split('.'));
        caminho.set_extension("lua");
        let relativo = format!("{}.lua", nome.replace('.', "/"));
        // Said before it is read, and even when it is not there: a module saved, fixed or made runs the file again.
        if !lidos.borrow().iter().any(|(p, _)| *p == caminho) {
            lidos.borrow_mut().push((caminho.clone(), marca_de(&caminho)));
        }
        let rodado = le_do_usuario(&caminho).map_err(mlua::Error::runtime).and_then(|texto| {
            lua.load(texto).set_name(format!("@{relativo}")).set_mode(ChunkMode::Text).call::<Lv>(nome.as_str())
        });
        carregando.borrow_mut().remove(&nome);
        let valor = match rodado? {
            Lv::Nil => Lv::Boolean(true),
            v => v,
        };
        carregados.raw_set(nome.as_str(), valor.clone())?;
        Ok(valor)
    })
}

/// One line for a Lua error, where it happened first: a Rust function's error comes wrapped with the stack it was
/// called from, and the first line of that stack in a file is the place to look.
fn mensagem(e: &mlua::Error) -> String {
    match e {
        mlua::Error::CallbackError { traceback, cause } => {
            let causa = mensagem(cause);
            let onde = traceback
                .lines()
                .map(str::trim)
                .filter(|l| !l.starts_with("[C]") && !l.starts_with("stack traceback"))
                .find_map(|l| l.split_once(": in ").map(|(onde, _)| onde.to_string()));
            match onde {
                Some(onde) if !causa.starts_with(&onde) => format!("{onde}: {causa}"),
                _ => causa,
            }
        }
        // An error a function raised carries the stack it came through: one line is said, the first.
        mlua::Error::RuntimeError(m) => m.split("\nstack traceback:").next().unwrap_or_default().to_string(),
        mlua::Error::SyntaxError { message, .. } => message.clone(),
        mlua::Error::MemoryError(_) => format!("passou de {} MiB de memória", MEMORIA >> 20),
        outro => outro.to_string(),
    }
}

// ------------------------------------------------------------------------------------------------ the file, run

/// A method of the control API (`keep api`), by name and with its input: the answer and its exit code, or what went
/// wrong. The handlers reach the tabs through it, and through nothing else.
type Api = dyn Fn(&str, &Value) -> Result<(Value, i32), String>;

/// What a run of the file registered besides `keep.config`.
#[derive(Default)]
struct Registro {
    pub layouts: Vec<layout::Layout>,
    pub handlers: Vec<(&'static str, mlua::Function)>,
    pub problemas: Vec<String>,
}

/// The file, run: its Lua (kept for the handlers), `keep.config` as the file left it, what it registered, the count of
/// instructions (set back to zero before each handler) and whether the control API may be called — only inside a
/// handler, never while the file itself runs (`keep lua conferir` runs it too, each time it changes).
struct Carga {
    pub lua: Lua,
    pub config: Lv,
    pub registro: Rc<RefCell<Registro>>,
    pub gasto: Rc<Cell<u64>>,
    pub ativo: Rc<Cell<bool>>,
}

/// The name the file's lines are said with, and the folder its modules come from.
fn nome_e_pasta(arquivo: &Path) -> (String, &Path) {
    let nome = arquivo.file_name().map_or_else(|| "config.lua".into(), |n| n.to_string_lossy().into_owned());
    (nome, arquivo.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")))
}

/// Read the file (if it is the user's alone) and run it; the modules it asked for are said in `lidos`, whether it ran
/// or not.
fn carrega_arquivo(arquivo: &Path, api: Rc<Api>, lidos: &Lidos) -> Result<Carga, String> {
    let texto = le_do_usuario(arquivo)?;
    let (nome, pasta) = nome_e_pasta(arquivo);
    carrega(&texto, &nome, pasta, api, lidos)
}

fn carrega(texto: &[u8], nome: &str, pasta: &Path, api: Rc<Api>, lidos: &Lidos) -> Result<Carga, String> {
    let gasto = Rc::new(Cell::new(0));
    let lua = lua_fechado(pasta, Rc::clone(&gasto), Rc::clone(lidos)).map_err(|e| mensagem(&e))?;
    let registro = Rc::new(RefCell::new(Registro::default()));
    let ativo = Rc::new(Cell::new(false));
    let keep = tabela_keep(&lua, &registro, &ativo, api).map_err(|e| mensagem(&e))?;
    lua.load(texto).set_name(format!("@{nome}")).set_mode(ChunkMode::Text).exec().map_err(|e| mensagem(&e))?;
    // The table the file was handed, even if it set the global `keep` to something else afterwards.
    let config: Lv = keep.raw_get("config").map_err(|e| mensagem(&e))?;
    Ok(Carga { lua, config, registro, gasto, ativo })
}

/// Where in the file the function that called a Rust one is: `config.lua:7: `.
fn onde_chamou(lua: &Lua) -> String {
    lua.inspect_stack(1, |d| match (d.source().short_src, d.current_line()) {
        (Some(arquivo), Some(linha)) => format!("{arquivo}:{linha}: "),
        _ => String::new(),
    })
    .unwrap_or_default()
}

/// The `keep` table: `sistema`, `config`, `layout` and `ao`, the methods of the control API (`keep.ver{…}`,
/// `keep.aba.nova{…}`) and `keep.chamar(método, {…})`.
fn tabela_keep(lua: &Lua, registro: &Rc<RefCell<Registro>>, ativo: &Rc<Cell<bool>>, api: Rc<Api>) -> mlua::Result<Table> {
    let keep = lua.create_table()?;
    keep.raw_set("sistema", std::env::consts::OS)?;
    let config = lua.create_table()?;
    config.raw_set("atalhos", lua.create_table()?)?;
    keep.raw_set("config", config)?;

    let r = Rc::clone(registro);
    let registra_layout = lua.create_function(move |lua, (ws, spec): (Lv, Lv)| {
        let onde = onde_chamou(lua);
        let mut r = r.borrow_mut();
        match layout::le(&ws, &spec) {
            Ok(l) if r.layouts.iter().any(|x| x.workspace == l.workspace) => {
                let ws = crate::plain(&l.workspace);
                r.problemas.push(format!("{onde}keep.layout(\"{ws}\"): esse workspace já tem um layout no arquivo"));
            }
            Ok(l) => r.layouts.push(l),
            Err(e) => r.problemas.push(format!("{onde}{e}")),
        }
        Ok(())
    })?;
    keep.raw_set("layout", registra_layout)?;

    let r = Rc::clone(registro);
    let registra_handler = lua.create_function(move |lua, (evento, f): (Lv, Lv)| {
        let onde = onde_chamou(lua);
        let nome = match &evento {
            Lv::String(s) => crate::plain(&s.to_string_lossy()),
            outro => format!("[{}]", outro.type_name()),
        };
        let mut r = r.borrow_mut();
        let Some(&evento) = eventos::NOMES.iter().find(|n| **n == nome) else {
            let todos = eventos::NOMES.join(", ");
            r.problemas.push(format!("{onde}keep.ao(\"{nome}\"): não há esse evento (são {todos})"));
            return Ok(());
        };
        match f {
            Lv::Function(f) => r.handlers.push((evento, f)),
            outro => r.problemas.push(format!(
                "{onde}keep.ao(\"{evento}\"): o segundo argumento é uma função, não {}",
                outro.type_name()
            )),
        }
        Ok(())
    })?;
    keep.raw_set("ao", registra_handler)?;

    // Each method is a Lua function around the Rust one, so that what goes wrong is raised by `error` itself: a plain
    // message, with the line of the call, that `pcall` hands back as text.
    let embrulha: mlua::Function = lua
        .load(
            "local error = error return function(f) return function(...) local ok, r, codigo = f(...) \
             if not ok then error(r, 2) end return r, codigo end end",
        )
        .set_name("=keep")
        .eval()?;
    for metodo in rodar::metodos() {
        let (a, api) = (Rc::clone(ativo), Rc::clone(&api));
        let m = metodo.clone();
        let cru = lua.create_function(move |lua, args: Lv| chama(lua, &m, &args, &a, &*api))?;
        let f: mlua::Function = embrulha.call(cru)?;
        match metodo.split_once('.') {
            Some((grupo, nome)) => {
                let t = match keep.raw_get::<Lv>(grupo)? {
                    Lv::Table(t) => t,
                    _ => {
                        let t = lua.create_table()?;
                        keep.raw_set(grupo, t.clone())?;
                        t
                    }
                };
                t.raw_set(nome, f)?;
            }
            None => keep.raw_set(metodo.as_str(), f)?,
        }
    }
    let (a, api) = (Rc::clone(ativo), Rc::clone(&api));
    let cru = lua.create_function(move |lua, (metodo, args): (String, Lv)| chama(lua, &metodo, &args, &a, &*api))?;
    keep.raw_set("chamar", embrulha.call::<mlua::Function>(cru)?)?;
    lua.globals().raw_set("keep", keep.clone())?;
    Ok(keep)
}

/// A method of the control API called from Lua: its input from a table, its answer as one, and its exit code after
/// it (`local r, codigo = keep.rodar{…}`) — or `false` and what went wrong, which the function around it raises.
fn chama(lua: &Lua, metodo: &str, args: &Lv, ativo: &Cell<bool>, api: &Api) -> mlua::Result<(bool, Lv, i32)> {
    let erro = |e: String| -> mlua::Result<(bool, Lv, i32)> {
        Ok((false, Lv::String(lua.create_string(format!("keep.{}: {e}", crate::plain(metodo)))?), 0))
    };
    if !ativo.get() {
        return erro(
            "só vale dentro de uma função de keep.ao (o arquivo também roda no keep lua conferir, a cada mudança)".into(),
        );
    }
    let entrada = match args {
        Lv::Nil => json!({}),
        v => match valor::para_json(v) {
            Ok(entrada) => entrada,
            Err(e) => return erro(e),
        },
    };
    match api(metodo, &entrada) {
        Ok((resposta, codigo)) => Ok((true, valor::de_json(lua, &resposta)?, codigo)),
        Err(e) => erro(e),
    }
}

// ------------------------------------------------------------------------------------------------ the config

/// What a run of the file found.
pub struct Leitura {
    pub arquivo: PathBuf,
    pub existe: bool,
    /// What `keep.config` says, with each entry that has a problem left out; `None` when the file did not run to its
    /// end (an app then keeps what it had).
    pub config: Option<Value>,
    /// The layouts (the workspace, and how many tabs) and how many handlers each event has.
    pub layouts: Vec<(String, usize)>,
    pub eventos: BTreeMap<&'static str, usize>,
    /// The modules the file asked `require` for, found or not: with the file, what an app looks at for changes.
    pub modulos: Vec<PathBuf>,
    pub problemas: Vec<String>,
}

impl Leitura {
    fn de(arquivo: &Path) -> Leitura {
        Leitura {
            arquivo: arquivo.to_path_buf(),
            existe: true,
            config: None,
            layouts: Vec::new(),
            eventos: BTreeMap::new(),
            modulos: Vec::new(),
            problemas: Vec::new(),
        }
    }

    pub fn ok(&self) -> bool {
        self.config.is_some() && self.problemas.is_empty()
    }

    fn json(&self) -> Value {
        json!({
            "ok": self.ok(),
            "arquivo": self.arquivo.display().to_string(),
            "existe": self.existe,
            "config": self.config,
            "layouts": self.layouts.iter().map(|(ws, abas)| json!({ "workspace": ws, "abas": abas })).collect::<Vec<_>>(),
            "eventos": self.eventos,
            "modulos": self.modulos.iter().map(|m| m.display().to_string()).collect::<Vec<_>>(),
            "problemas": self.problemas,
        })
    }
}

/// Run the file at `arquivo` and check what it put in `keep.config` and what it registered. The control API is never
/// called here.
pub fn ler(arquivo: &Path) -> Leitura {
    let mut leitura = Leitura::de(arquivo);
    if std::fs::symlink_metadata(arquivo).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
        leitura.existe = false;
        leitura.config = Some(json!({}));
        return leitura;
    }
    let nunca: Rc<Api> = Rc::new(|_, _| Err("a API de controle só é chamada pelo keep lua rodar".into()));
    let lidos = Lidos::default();
    let carregado = carrega_arquivo(arquivo, nunca, &lidos);
    leitura.modulos = lidos.borrow().iter().map(|(m, _)| m.clone()).collect();
    match carregado {
        Ok(carga) => {
            let (config, mut problemas) = valida(&carga.config, Plataforma::daqui());
            let r = carga.registro.borrow();
            problemas.extend(r.problemas.iter().cloned());
            problemas.sort();
            leitura.layouts = r.layouts.iter().map(|l| (l.workspace.clone(), l.abas())).collect();
            for (evento, _) in &r.handlers {
                *leitura.eventos.entry(evento).or_default() += 1;
            }
            leitura.config = Some(config);
            leitura.problemas = problemas;
        }
        Err(e) => leitura.problemas.push(e),
    }
    leitura
}

/// A key as the person wrote it, for saying where a problem is.
fn chave(k: &Lv) -> String {
    match k {
        Lv::String(s) => crate::plain(&s.to_string_lossy()),
        Lv::Integer(i) => format!("[{i}]"),
        outro => format!("[{}]", outro.type_name()),
    }
}

/// The pairs of a table, or the problem that it is not one.
fn pares(v: &Lv, onde: &str, o_que: &str, problemas: &mut Vec<String>) -> Option<Vec<(String, Lv)>> {
    let Lv::Table(t) = v else {
        problemas.push(format!("{onde}: é {o_que}, não {}", v.type_name()));
        return None;
    };
    Some(t.pairs::<Lv, Lv>().filter_map(Result::ok).map(|(k, v)| (chave(&k), v)).collect())
}

/// A name — a theme's, a font family's: text, one line, at most 128 characters.
fn nome(v: &Lv) -> Result<String, String> {
    let Lv::String(s) = v else { return Err(format!("é um nome em texto, não {}", v.type_name())) };
    let s = s.to_str().map_err(|_| "não é texto UTF-8".to_string())?.trim().to_string();
    if s.is_empty() || s.chars().count() > 128 || s.chars().any(char::is_control) {
        return Err("é um nome de uma linha, com até 128 caracteres".into());
    }
    Ok(s)
}

/// `keep.config` as the apps read it, and what is wrong with it: each entry with a problem is said, with where it is,
/// and left out; the rest stands. Shortcuts are checked as `plataforma`'s app takes them (on a computer with no app,
/// only that the command and the key exist).
fn valida(config: &Lv, plataforma: Option<Plataforma>) -> (Value, Vec<String>) {
    let mut problemas = Vec::new();
    let mut saida = Map::new();
    for (campo, v) in pares(config, "keep.config", "uma tabela", &mut problemas).unwrap_or_default() {
        let onde = format!("keep.config.{campo}");
        let valor = match campo.as_str() {
            "tema" => tema(&v, &onde, &mut problemas),
            "fonte" => fonte(&v, &onde, &mut problemas),
            "atalhos" => teclas(&v, &onde, plataforma, &mut problemas),
            _ => {
                problemas.push(format!("{onde}: campo desconhecido (são tema, fonte e atalhos)"));
                None
            }
        };
        if let Some(valor) = valor {
            saida.insert(campo, valor);
        }
    }
    problemas.sort();
    (Value::Object(saida), problemas)
}

/// A theme's name, or one for the dark and one for the light.
fn tema(v: &Lv, onde: &str, problemas: &mut Vec<String>) -> Option<Value> {
    if !matches!(v, Lv::Table(_)) {
        return nome(v).map(Value::String).map_err(|e| problemas.push(format!("{onde}: {e}"))).ok();
    }
    let mut par = Map::new();
    for (k, v) in pares(v, onde, "uma tabela", problemas)? {
        match k.as_str() {
            "escuro" | "claro" => match nome(&v) {
                Ok(n) => drop(par.insert(k, Value::String(n))),
                Err(e) => problemas.push(format!("{onde}.{k}: {e}")),
            },
            _ => problemas.push(format!("{onde}.{k}: campo desconhecido (são escuro e claro)")),
        }
    }
    if par.len() == 2 {
        return Some(Value::Object(par));
    }
    problemas.push(format!("{onde}: pede os dois, {{ escuro = \"…\", claro = \"…\" }}"));
    None
}

/// A font: its family, its size, or both; or just the family's name.
fn fonte(v: &Lv, onde: &str, problemas: &mut Vec<String>) -> Option<Value> {
    if !matches!(v, Lv::Table(_)) {
        let familia = nome(v).map_err(|e| problemas.push(format!("{onde}: {e}"))).ok()?;
        return Some(json!({ "familia": familia }));
    }
    let mut f = Map::new();
    for (k, v) in pares(v, onde, "uma tabela", problemas)? {
        let lido = match k.as_str() {
            "familia" => nome(&v).map(Value::String),
            "tamanho" => match v {
                Lv::Integer(n) if (6..=48).contains(&n) => Ok(json!(n)),
                Lv::Number(n) if (6.0..=48.0).contains(&n) => Ok(json!(n)),
                _ => Err("é um número de 6 a 48".to_string()),
            },
            _ => Err("campo desconhecido (são familia e tamanho)".to_string()),
        };
        match lido {
            Ok(valor) => drop(f.insert(k, valor)),
            Err(e) => problemas.push(format!("{onde}.{k}: {e}")),
        }
    }
    (!f.is_empty()).then_some(Value::Object(f))
}

/// The shortcuts: a command of the palette and its key, read and refused as the apps read and refuse it
/// (docs/atalhos.md); `false` or "" leaves the command without a key. The command's own default is always taken. A key
/// given to two commands here is a problem for both, which are left out.
fn teclas(v: &Lv, onde: &str, plataforma: Option<Plataforma>, problemas: &mut Vec<String>) -> Option<Value> {
    let mut lidas = BTreeMap::new();
    for (comando, v) in pares(v, onde, "uma tabela { comando = \"tecla\" }", problemas)? {
        let aqui = format!("{onde}.{comando}");
        let existe = |p| atalhos::padrao(p, &comando);
        let padrao = match plataforma {
            Some(p) => existe(p),
            None => existe(Plataforma::Mac).or(existe(Plataforma::Windows)),
        };
        let Some(padrao) = padrao else {
            let outra = [Plataforma::Mac, Plataforma::Windows].into_iter().find(|&p| existe(p).is_some());
            problemas.push(match (outra, plataforma) {
                (Some(outra), Some(p)) => {
                    format!("{aqui}: esse comando só existe no {}, não no {}", outra.nome(), p.nome())
                }
                _ => format!("{aqui}: não há esse comando (a lista está em docs/atalhos.md)"),
            });
            continue;
        };
        let lida = match &v {
            Lv::Boolean(false) => Ok(String::new()),
            Lv::String(s) => match s.to_str() {
                Ok(s) => atalhos::le(&s).map_err(|e| format!("\"{}\": {}", crate::plain(&s), e.explica())),
                Err(_) => Err("não é texto UTF-8".to_string()),
            },
            outro => Err(format!("é uma tecla em texto (\"cmd+d\") ou false, não {}", outro.type_name())),
        };
        let lida = lida.and_then(|tecla| {
            let recusa = plataforma.filter(|_| !tecla.is_empty() && tecla != padrao);
            match recusa.and_then(|p| atalhos::recusa(p, &tecla).map(|por| por.explica(p))) {
                Some(por) => Err(format!("\"{tecla}\" {por}")),
                None => Ok(tecla),
            }
        });
        match lida {
            Ok(tecla) => drop(lidas.insert(comando, tecla)),
            Err(e) => problemas.push(format!("{aqui}: {e}")),
        }
    }
    let mut donos: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (comando, tecla) in lidas.iter().filter(|(_, t)| !t.is_empty()) {
        donos.entry(tecla.as_str()).or_default().push(comando.as_str());
    }
    let repetidas: Vec<String> = donos.values().filter(|c| c.len() > 1).flatten().map(|c| c.to_string()).collect();
    for comando in &repetidas {
        let tecla = &lidas[comando];
        let outros: Vec<&str> = donos[tecla.as_str()].iter().copied().filter(|c| c != comando).collect();
        problemas.push(format!("{onde}.{comando}: \"{tecla}\" também foi dada a {}", outros.join(", ")));
    }
    for comando in &repetidas {
        lidas.remove(comando);
    }
    Some(json!(lidas))
}

// ------------------------------------------------------------------------------------------------ the command

const USO_TEXTO: &str = "uso: keep lua conferir [ARQUIVO] [--json] | keep lua rodar [ARQUIVO]";

/// `keep lua …`.
pub fn cli(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        Some("conferir") => conferir(&args[1..]),
        Some("rodar") => rodar::cli(&args[1..]),
        Some("-h" | "--help" | "help") => {
            println!(
                "{USO_TEXTO}\n\nconferir: roda o config.lua num Lua fechado e diz o que há de errado nele.\n\
                 rodar: faz os layouts dele e roda as funções de keep.ao quando os eventos acontecem (docs/lua.md)."
            );
            0
        }
        _ => {
            eprintln!("{USO_TEXTO}");
            USO
        }
    }
}

/// `keep lua conferir [ARQUIVO] [--json]`: 0 when the file is right or there is none; 1 when it has a problem; 2 for a
/// flag it does not take.
fn conferir(args: &[String]) -> i32 {
    let mut json = false;
    let mut dado = None;
    for a in args {
        match a.as_str() {
            "--json" => json = true,
            s if s.starts_with('-') || dado.is_some() => {
                eprintln!("{USO_TEXTO}");
                return USO;
            }
            s => dado = Some(PathBuf::from(s)),
        }
    }
    let Some(arquivo) = dado.or_else(arquivo_padrao) else {
        eprintln!("keep: não sei onde fica a pasta pessoal (HOME)");
        return PROBLEMA;
    };
    let dito = vigia(json, arquivo.clone());
    let leitura = ler(&arquivo);
    let mut dito = dito.lock().unwrap_or_else(|e| e.into_inner());
    *dito = true;
    if json {
        println!("{}", leitura.json());
    } else {
        print!("{}", texto(&leitura));
    }
    if leitura.ok() { 0 } else { PROBLEMA }
}

/// The clock: past `RELOGIO`, the run is ended here with the problem said, whatever it is doing — a loop in C counts
/// no instructions. What it says is guarded by the lock the answer is said under, so only one of the two speaks.
fn vigia(json: bool, arquivo: PathBuf) -> Arc<Mutex<bool>> {
    let dito = Arc::new(Mutex::new(false));
    let guarda = Arc::clone(&dito);
    std::thread::spawn(move || {
        std::thread::sleep(RELOGIO);
        let dito = guarda.lock().unwrap_or_else(|e| e.into_inner());
        if *dito {
            return;
        }
        let mut leitura = Leitura::de(&arquivo);
        leitura.problemas.push(format!("{}: passou de {} s rodando, e o Keep o parou", arquivo.display(), RELOGIO.as_secs()));
        if json {
            println!("{}", leitura.json());
        } else {
            print!("{}", texto(&leitura));
        }
        std::process::exit(PROBLEMA);
    });
    dito
}

/// The answer for a person: the verdict, the problems, and what the apps will take.
fn texto(leitura: &Leitura) -> String {
    let arquivo = leitura.arquivo.display();
    if !leitura.existe {
        return format!("não há config.lua em {arquivo} (docs/lua.md diz o que pôr nele)\n");
    }
    let mut s = match (&leitura.config, leitura.problemas.len()) {
        (None, _) => format!("{arquivo}: não rodou\n"),
        (Some(_), 0) => format!("{arquivo}: certo\n"),
        (Some(_), 1) => format!("{arquivo}: 1 problema\n"),
        (Some(_), n) => format!("{arquivo}: {n} problemas\n"),
    };
    for p in &leitura.problemas {
        s += &format!("  {p}\n");
    }
    let Some(config) = &leitura.config else { return s };
    let mut vale = Vec::new();
    match &config["tema"] {
        Value::String(t) => vale.push(format!("tema: {t}")),
        Value::Object(t) => vale.push(format!("tema: {} (escuro), {} (claro)", t["escuro"], t["claro"]).replace('"', "")),
        _ => {}
    }
    if let Some(f) = config["fonte"].as_object() {
        let partes: Vec<String> = ["familia", "tamanho"].iter().filter_map(|k| f.get(*k)).map(|v| v.to_string()).collect();
        vale.push(format!("fonte: {}", partes.join(", ").replace('"', "")));
    }
    for (comando, tecla) in config["atalhos"].as_object().into_iter().flatten() {
        let tecla = tecla.as_str().filter(|t| !t.is_empty()).unwrap_or("(sem tecla)");
        vale.push(format!("atalho: {comando} {tecla}"));
    }
    for (ws, abas) in &leitura.layouts {
        vale.push(format!("layout: {} ({abas} {})", crate::plain(ws), if *abas == 1 { "aba" } else { "abas" }));
    }
    for (evento, n) in &leitura.eventos {
        vale.push(format!("ao {evento}: {n} {}", if *n == 1 { "função" } else { "funções" }));
    }
    if !vale.is_empty() {
        s += if leitura.problemas.is_empty() { "" } else { "o resto vale:\n" };
        for v in vale {
            s += &format!("  {v}\n");
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of the test's own, the user's alone, as a config folder must be.
    fn pasta(nome: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("keep-lua-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        dir
    }

    fn escreve(dir: &Path, nome: &str, texto: &str) -> PathBuf {
        let arquivo = dir.join(nome);
        if let Some(p) = arquivo.parent() {
            std::fs::create_dir_all(p).unwrap();
        }
        std::fs::write(&arquivo, texto).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&arquivo, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        arquivo
    }

    fn le(nome: &str, texto: &str) -> Leitura {
        let dir = pasta(nome);
        ler(&escreve(&dir, "config.lua", texto))
    }

    #[test]
    fn a_config_gives_the_theme_the_font_and_the_shortcuts() {
        let l = le(
            "certo",
            r#"
            keep.config.tema = "Catppuccin Mocha"
            keep.config.fonte = { familia = "JetBrains Mono", tamanho = 14 }
            local mod = keep.sistema == "windows" and "ctrl+shift+" or "cmd+"
            keep.config.atalhos.newTab = mod .. "y"
            keep.config.atalhos.closePane = false
            "#,
        );
        assert_eq!(l.problemas, Vec::<String>::new());
        assert!(l.ok());
        let c = l.config.expect("ran");
        assert_eq!(c["tema"], "Catppuccin Mocha");
        assert_eq!(c["fonte"], json!({ "familia": "JetBrains Mono", "tamanho": 14 }));
        let y = if cfg!(windows) { "ctrl+shift+y" } else { "cmd+y" };
        assert_eq!(c["atalhos"], json!({ "newTab": y, "closePane": "" }));
    }

    #[test]
    fn no_file_is_no_problem() {
        let dir = pasta("nenhum");
        let l = ler(&dir.join("config.lua"));
        assert!(!l.existe && l.ok());
        assert_eq!(l.config, Some(json!({})));
    }

    /// Nothing that reaches outside is there: no files, no processes, no loading code from anywhere but the folder.
    #[test]
    fn the_lua_reaches_nothing_outside() {
        let fora = [
            "io", "os", "package", "debug", "coroutine", "dofile", "loadfile", "load", "collectgarbage", "warn",
            "loadstring",
        ];
        let checa: String = fora.iter().map(|n| format!("assert({n} == nil, '{n} is there')\n")).collect();
        let l = le("fechado", &format!("{checa}assert(string.dump == nil, 'string.dump is there')"));
        assert_eq!(l.problemas, Vec::<String>::new());
        let l = le("os", "os.execute('touch /tmp/keep-lua-nao')");
        assert!(l.config.is_none());
        assert!(l.problemas[0].starts_with("config.lua:1:") && l.problemas[0].contains("'os'"), "{:?}", l.problemas);
    }

    #[test]
    fn a_module_comes_from_the_folder_once_and_nowhere_else() {
        let dir = pasta("require");
        escreve(&dir, "cores.lua", "conta = (conta or 0) + 1\nreturn { tema = 'Nord' }");
        escreve(&dir, "a/b.lua", "return 'b'");
        let arquivo = escreve(
            &dir,
            "config.lua",
            "local c = require 'cores'\nrequire 'cores'\nassert(conta == 1)\nassert(require 'a.b' == 'b')\nkeep.config.tema = c.tema",
        );
        let l = ler(&arquivo);
        assert_eq!((l.problemas.clone(), l.config.unwrap()["tema"].clone()), (vec![], json!("Nord")));

        for (nome, espera) in [("../fora", "um módulo é um nome"), ("/etc/passwd", "um módulo é um nome"), ("nada", "nada.lua")] {
            escreve(&dir, "config.lua", &format!("require '{nome}'"));
            let l = ler(&arquivo);
            assert!(l.config.is_none() && l.problemas[0].contains(espera), "{nome}: {:?}", l.problemas);
            assert!(l.problemas[0].starts_with("config.lua:1:"), "{:?}", l.problemas);
        }
        escreve(&dir, "um.lua", "require 'dois'");
        escreve(&dir, "dois.lua", "require 'um'");
        escreve(&dir, "config.lua", "require 'um'");
        let l = ler(&arquivo);
        assert!(l.problemas[0].contains("o módulo pede a si mesmo"), "{:?}", l.problemas);
    }

    /// Bytecode can do what text cannot — break out of the VM — so only text is loaded.
    #[test]
    fn bytecode_is_refused() {
        let dir = pasta("bytecode");
        std::fs::write(dir.join("m.lua"), b"\x1bLua\x54\x00junk").unwrap();
        let arquivo = escreve(&dir, "config.lua", "require 'm'");
        let recusado = "attempt to load a binary chunk (mode is 't')";
        let l = ler(&arquivo);
        assert!(l.config.is_none() && l.problemas[0].contains(recusado), "{:?}", l.problemas);
        std::fs::write(&arquivo, b"\x1bLua\x54\x00junk").unwrap();
        let l = ler(&arquivo);
        assert!(l.config.is_none() && l.problemas[0].contains(recusado), "{:?}", l.problemas);
    }

    #[test]
    fn a_loop_and_a_hoard_are_stopped() {
        // A loop with an end past the limit: without the limit it ends, and the test fails instead of hanging.
        let l = le("laco", "keep.config.tema = 'x'\nfor i = 1, 1e8 do end");
        assert!(l.config.is_none());
        assert!(l.problemas[0].starts_with("config.lua:2: passou de 20 milhões de instruções"), "{:?}", l.problemas);
        let l = le("memoria", "local t = {} for i = 1, 1e9 do t[i] = ('x'):rep(4096) .. i end");
        assert_eq!(l.problemas, vec!["passou de 32 MiB de memória".to_string()]);
    }

    #[cfg(unix)]
    #[test]
    fn a_file_or_folder_others_may_write_is_not_read() {
        use std::os::unix::fs::PermissionsExt;
        let dir = pasta("permissoes");
        let arquivo = escreve(&dir, "config.lua", "keep.config.tema = 'Nord'");
        assert!(ler(&arquivo).ok());
        std::fs::set_permissions(&arquivo, std::fs::Permissions::from_mode(0o620)).unwrap();
        let l = ler(&arquivo);
        assert!(l.config.is_none() && l.problemas[0].contains("outros podem gravar nele"), "{:?}", l.problemas);
        std::fs::set_permissions(&arquivo, std::fs::Permissions::from_mode(0o600)).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o777)).unwrap();
        let l = ler(&arquivo);
        assert!(l.config.is_none() && l.problemas[0].contains("outros podem gravar nele"), "{:?}", l.problemas);
        // A module is held to the same.
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        let m = escreve(&dir, "m.lua", "return 1");
        std::fs::set_permissions(&m, std::fs::Permissions::from_mode(0o606)).unwrap();
        escreve(&dir, "config.lua", "require 'm'");
        let l = ler(&arquivo);
        assert!(l.config.is_none() && l.problemas[0].contains("outros podem gravar nele"), "{:?}", l.problemas);
    }

    #[test]
    fn each_wrong_entry_is_said_and_left_out_and_the_rest_stands() {
        let l = le(
            "errado",
            r#"
            keep.config.temas = "Nord"
            keep.config.tema = { escuro = "Nord" }
            keep.config.fonte = { familia = "Menlo", tamanho = 100, peso = 3 }
            keep.config.atalhos.splitRigth = "cmd+d"
            keep.config.atalhos.newTab = "cmd+hyper+t"
            keep.config.atalhos.copyMode = 3
            "#,
        );
        let c = l.config.clone().expect("ran");
        assert_eq!(c, json!({ "fonte": { "familia": "Menlo" }, "atalhos": {} }));
        let p = l.problemas.join("\n");
        for parte in [
            "keep.config.temas: campo desconhecido",
            "keep.config.tema: pede os dois",
            "keep.config.fonte.tamanho: é um número de 6 a 48",
            "keep.config.fonte.peso: campo desconhecido",
            "keep.config.atalhos.splitRigth: não há esse comando",
            "keep.config.atalhos.newTab: \"cmd+hyper+t\": antes da tecla só vão",
            "keep.config.atalhos.copyMode: é uma tecla em texto",
        ] {
            assert!(p.contains(parte), "{parte} not in:\n{p}");
        }
        assert_eq!(l.problemas.len(), 7, "{p}");
    }

    #[test]
    fn shortcuts_are_refused_as_each_app_refuses_them() {
        let config = |texto: &str, p| {
            let lua = Lua::new();
            let v: Lv = lua.load(texto).eval().unwrap();
            valida(&v, p)
        };
        let (c, p) = config("{ atalhos = { newTab = 'ctrl+t', splitRight = 'cmd+q', closePane = 'cmd+w' } }", Some(Plataforma::Mac));
        assert_eq!(c["atalhos"], json!({}));
        assert_eq!(p.len(), 3, "{p:?}");
        assert!(p.iter().any(|x| x.contains("newTab: \"ctrl+t\" é do programa do terminal")), "{p:?}");
        assert!(p.iter().any(|x| x.contains("splitRight: \"cmd+q\" é do sistema")), "{p:?}");
        assert!(p.iter().any(|x| x.contains("closePane: \"cmd+w\" está desligada")), "{p:?}");

        // A command's own default is taken for it, though the rule would refuse it for another.
        let (c, p) = config("{ atalhos = { fullscreen = 'f11', settings = 'ctrl+,' } }", Some(Plataforma::Windows));
        assert_eq!((c["atalhos"].clone(), p), (json!({ "fullscreen": "f11", "settings": "ctrl+," }), vec![]));
        let (_, p) = config("{ atalhos = { newTab = 'f11' } }", Some(Plataforma::Windows));
        assert!(p[0].contains("é do programa do terminal"), "{p:?}");

        // Another app's command is said to be that app's; with no app here, both lists count.
        let (_, p) = config("{ atalhos = { settings = 'cmd+e' } }", Some(Plataforma::Mac));
        assert!(p[0].contains("só existe no Windows, não no Mac"), "{p:?}");
        let (c, p) = config("{ atalhos = { settings = 'ctrl+e', cursorEffect = 'cmd+e' } }", None);
        assert_eq!((c["atalhos"].clone(), p), (json!({ "settings": "ctrl+e", "cursorEffect": "cmd+e" }), vec![]));

        // One key for two commands: both are left out.
        let (c, p) = config("{ atalhos = { newTab = 'cmd+e', splitDown = 'CMD+E', fontReset = 'cmd+j' } }", Some(Plataforma::Mac));
        assert_eq!(c["atalhos"], json!({ "fontReset": "cmd+j" }));
        assert_eq!(p.len(), 2, "{p:?}");
        assert!(p.iter().any(|x| x.contains("newTab: \"cmd+e\" também foi dada a splitDown")), "{p:?}");
    }

    #[test]
    fn a_broken_file_says_where() {
        let l = le("sintaxe", "keep.config.tema = 'Nord'\nkeep.config.fonte = {");
        assert!(l.config.is_none());
        assert!(l.problemas[0].starts_with("config.lua:2:"), "{:?}", l.problemas);
        let l = le("nil", "\n\nx.y = 1");
        assert!(l.problemas[0].starts_with("config.lua:3:"), "{:?}", l.problemas);
    }
}
