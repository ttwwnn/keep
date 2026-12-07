//! The AI layer the footer, the tabs' menus and the close question use —
//! accounts and their usage, each tab's AI, the worktrees a closed tab leaves
//! behind — asked of `keep.exe`, the core's command line that goes in the
//! installer (`keep ia …`, `keep worktrees …`; docs/ia.md). Every question is
//! answered with one JSON object.
//!
//! One place runs it: off the window's thread, with no console window of its
//! own, told which daemon the app uses, and stopped when it outlives its time
//! — an answer held up by a hung helper would be a button that does nothing.
//! The page gets the answer as it came, with `"_saida"` added: the exit code,
//! which tells "refused" (1) from "asked wrong" (2), and 2 is what a core
//! that predates a command answers.
//!
//! The move to the Recycle Bin lives here too, with the steps around it
//! (`trash`): it must finish even when the window closes halfway, so it does
//! not depend on the page, and the app does not quit while it runs.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The core's command line: `KEEP_IA_BIN` when set — the only candidate
/// then, so a test that points it at nothing gets no AI layer rather than
/// the installed one — else the copy installed with the app, else one beside
/// the app's executable.
pub fn cli(resources: Option<&Path>) -> Option<PathBuf> {
    if let Some(named) = std::env::var_os("KEEP_IA_BIN") {
        let path = PathBuf::from(named);
        return path.is_file().then_some(path);
    }
    let name = format!("keep{}", std::env::consts::EXE_SUFFIX);
    let mut candidates = Vec::new();
    if let Some(dir) = resources {
        candidates.push(dir.join("bin").join(&name));
    }
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        candidates.push(dir.join("bin").join(&name));
        candidates.push(dir.join(&name));
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// What the page needs to know before it shows any of this.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    /// The core is here to be asked: without it there is no footer, no menu
    /// and no worktree in the close question.
    pub available: bool,
    /// A test pointed the core at a made-up home: nothing is kept between
    /// runs, as the macOS app keeps nothing under `KEEP_AI_USAGE_HOME`.
    pub test_home: bool,
    /// The home the logins are read from, for writing paths with "~".
    pub home: String,
}

pub fn info(resources: Option<&Path>) -> Info {
    let test = std::env::var("KEEP_IA_HOME").ok().filter(|h| !h.is_empty());
    Info { available: cli(resources).is_some(), test_home: test.is_some(), home: home().to_string_lossy().into_owned() }
}

/// Where the core keeps what is its own (`caminhos::estado` in crates/keep-ia).
fn state() -> PathBuf {
    if let Some(dir) = std::env::var_os("KEEP_IA_ESTADO").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir);
    }
    if std::env::var_os("KEEP_IA_HOME").is_some_and(|v| !v.is_empty()) {
        return home().join(".keep-ia-estado");
    }
    std::env::var_os("APPDATA")
        .filter(|v| !v.is_empty())
        .map(|a| PathBuf::from(a).join("Keep").join("ia"))
        .unwrap_or_else(|| home().join(".keep-ia"))
}

fn home() -> PathBuf {
    for var in ["KEEP_IA_HOME", "USERPROFILE", "HOME"] {
        if let Some(value) = std::env::var_os(var).filter(|v| !v.is_empty()) {
            return PathBuf::from(value);
        }
    }
    PathBuf::new()
}

/// How long each question may take: the contract's deadlines (docs/ia.md),
/// which are the macOS app's. `None` for a question the page may not ask —
/// the interactive login runs in a tab, never from here, and the two steps of
/// a move to the Recycle Bin only inside `trash`.
pub fn deadline(args: &[String]) -> Option<Duration> {
    let word = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
    let seconds = match (word(0), word(1)) {
        // Deleting an account moves its tabs first, each the seconds a switch takes; what it would do is quick.
        ("ia", "contas") if word(2) == "excluir" && !args.iter().any(|a| a == "--seco") => 300.0,
        ("ia", "contas") => 30.0,
        ("ia", "uso") => 30.0,
        ("ia", "jev") => 30.0,
        // The footer's switches, the Jev, the Ponytail and the PR-Agent: turning the plugin runs Claude Code once.
        ("ia", "automacao") => 20.0,
        ("ia", "ordem") if matches!(word(2), "mover" | "tempo-1pct") => 10.0,
        ("ia", "ordem") => 5.0,
        ("ia", "abas") => 5.0,
        // Claude Code asking whether to trust a folder: the core's word on whether the page may answer it (trust.ts).
        ("ia", "pode-confiar") => 10.0,
        // The passwords for the AI: their names, and deleting one. Never `guardar`, whose password comes on standard
        // input by `save_password`, nor `usar`, which runs a command with one.
        ("ia", "senha") if matches!(word(2), "listar" | "apagar") => 20.0,
        // The e-mail accounts for the AI: the list, deleting one, the default, the switch, and a test to the account's
        // own address (a server that answers slowly, the SMTP's minutes). Never `guardar`, whose password comes on
        // standard input by `save_email`, nor `enviar`, which is the AI's.
        ("ia", "email") if matches!(word(2), "contas" | "apagar" | "padrao" | "ligar" | "desligar") => 20.0,
        ("ia", "email") if word(2) == "testar" => 150.0,
        ("ia", "trocar") => 40.0,
        ("ia", "entrar") => 20.0,
        ("ia", "sincronizar") => 60.0,
        ("ia", "renovar") => 120.0,
        ("worktrees", "listar") => {
            let asked = args
                .iter()
                .position(|a| a == "--prazo")
                .and_then(|i| args.get(i + 1))
                .and_then(|s| s.parse::<f64>().ok())
                .unwrap_or(3.0);
            asked.clamp(0.5, 30.0) + 1.5
        }
        ("worktrees", "indexar") => 120.0,
        // The claude-cli:// links opening here: the state, and the person turning it on or off in Settings. Never
        // `abrir`: a link is opened by deeplink.rs, from what Windows launched, not by the page.
        ("links", "conferir" | "instalar" | "remover") => 20.0,
        // The tabs back after a restart (docs/restauro.md): the first phase is
        // quick and the window waits for it; the second brings the
        // conversations back one at a time, and the picture of the tabs for
        // the next restart. The full `restaurar`, with no phase, is not asked.
        ("restauro", "restaurar") if args.iter().any(|a| a == "--fase=abas") => 30.0,
        ("restauro", "manter") => 900.0,
        // The conversations left alone leave memory (every five minutes, or one tab on the person's word) and come
        // back as their tab is shown; and which tabs are asleep, for the sidebar to strike their titles.
        ("restauro", "adormecer") => 300.0,
        ("restauro", "acordar") => 120.0,
        ("restauro", "adormecidas") => 10.0,
        // Which tab is each workspace's general one, for the sidebar to put it first and mark it (`keep geral`).
        ("geral", "") => 10.0,
        // The first tab of a workspace just made becomes its general tab, Claude started in it.
        ("geral", "iniciar") => 60.0,
        // The conversations a dropped login, network or usage limit stopped.
        ("continuar", _) => 120.0,
        _ => return None,
    };
    Some(Duration::from_secs_f64(seconds))
}

/// Ask the core, as the page asked it.
pub fn ask(resources: Option<&Path>, daemon: &Path, args: &[String]) -> Result<Value, String> {
    let within = deadline(args).ok_or_else(|| format!("pedido que o app não faz: {}", args.join(" ")))?;
    let mut answer = run(resources, daemon, args, within, None)?;
    // A worktree's birth is in nanoseconds since 1970, past what a
    // JavaScript number holds exactly: it travels as text, and comes back to
    // `trash` as the same text.
    if args.first().map(String::as_str) == Some("worktrees") {
        if let Some(items) = answer.get_mut("lixeira").and_then(Value::as_array_mut) {
            for item in items {
                if let Some(born) = item.get("nasceu_ns").filter(|v| v.is_number()).map(|v| v.to_string()) {
                    item["nasceu_ns"] = Value::String(born);
                }
            }
        }
    }
    Ok(answer)
}

/// Keep a password for the AI under `name` (`keep ia senha guardar`): the password goes on the core's standard input,
/// never on its command line, where any process can read it. `editing`: the name of the one edited, which becomes
/// `name`; an empty password then keeps its value. The names go as `--nome=…`, one argument each.
pub fn save_password(
    resources: Option<&Path>,
    daemon: &Path,
    name: &str,
    editing: Option<&str>,
    password: &str,
) -> Result<Value, String> {
    let mut args = vec!["ia".to_string(), "senha".into(), "guardar".into(), format!("--nome={name}")];
    args.extend(editing.map(|e| format!("--editar={e}")));
    args.push("--json".into());
    run(resources, daemon, &args, Duration::from_secs(20), Some(format!("{password}\n").as_bytes()))
}

/// Keep an e-mail account for the AI: the account, with its password, goes to the core in JSON on standard input.
pub fn save_email(resources: Option<&Path>, daemon: &Path, account: &Value, editing: Option<&str>) -> Result<Value, String> {
    let mut args = vec!["ia".to_string(), "email".into(), "guardar".into()];
    args.extend(editing.map(|e| format!("--editar={e}")));
    args.push("--json".into());
    let input = serde_json::to_vec(account).map_err(|e| e.to_string())?;
    run(resources, daemon, &args, Duration::from_secs(20), Some(&input))
}

/// Why a named host stopped answering (`keep host testar`, docs/remoto.md), for daemon.rs: the core's `erro`, and the
/// password of the Keep's linked to the host, when one is.
pub fn host_reason(host: &str) -> Option<(String, Option<String>)> {
    let args = ["host", "testar", host, "--json"].map(String::from);
    let answer = run(None, &crate::daemon::address(), &args, Duration::from_secs(45), None).ok()?;
    let erro = answer.get("erro")?.as_str()?.to_string();
    Some((erro, answer.get("senha").and_then(Value::as_str).map(str::to_string)))
}

/// Link the Keep's password `name` to `host` (`keep host senha`): ssh signs in to it with that one from then on.
pub fn link_host_password(resources: Option<&Path>, daemon: &Path, host: &str, name: &str) -> Result<Value, String> {
    let args = ["host", "senha", host, name, "--json"].map(String::from);
    run(resources, daemon, &args, Duration::from_secs(10), None)
}

/// Run the core with `args` for at most `within`, with `input` on its standard input (then closed), or none.
fn run(
    resources: Option<&Path>,
    daemon: &Path,
    args: &[String],
    within: Duration,
    input: Option<&[u8]>,
) -> Result<Value, String> {
    let mut cmd = core_command(resources, daemon)?;
    cmd.args(args)
        .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = cmd.spawn().map_err(|e| format!("o keep não abriu: {e}"))?;
    if let (Some(input), Some(mut entry)) = (input, child.stdin.take()) {
        // Dropped at the end of the block: the core reads to the end of its input.
        let _ = entry.write_all(input);
    }
    // Read while it runs, so a long answer cannot fill the pipe and stall it.
    let mut out = child.stdout.take().ok_or_else(|| "o keep não abriu a saída".to_string())?;
    let reader = std::thread::spawn(move || {
        let mut data = Vec::new();
        let _ = out.read_to_end(&mut data);
        data
    });
    let until = Instant::now() + within;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(25)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("o keep passou de {} s", within.as_secs_f64().round()));
            }
            Err(e) => return Err(format!("o keep não respondeu: {e}")),
        }
    };
    let data = reader.join().unwrap_or_default();
    parse(&data, status.code().unwrap_or(-1))
}

/// The core's command line, told which daemon the app uses and where its state is kept, with no console window of
/// its own: `run`'s, and config.lua's (lua.rs).
pub fn core_command(resources: Option<&Path>, daemon: &Path) -> Result<Command, String> {
    let exe = cli(resources).ok_or_else(|| "o keep.exe não está junto do app".to_string())?;
    let mut cmd = Command::new(&exe);
    cmd.env("KEEP_SOCKET", daemon)
        // The app asks for itself, never as a tab: the core lets only the app change the e-mail accounts, out of any
        // tab (`keep ia email`, docs/ia.md), whatever environment the app was started from.
        .env_remove("KEEP_WORKSPACE")
        .env_remove("CLAUDECODE")
        .env_remove("CODEX_THREAD_ID");
    // The program a registered claude-cli:// link opens is this one (`keep links instalar`).
    if let Ok(app) = std::env::current_exe() {
        cmd.env("KEEP_APP_EXE", app);
    }
    // What the core keeps beside the app's own: the pictures of the tabs and
    // the names given to them (docs/restauro.md). A test app, with a daemon
    // of its own, never reads the person's.
    if let Some(dir) = crate::settings::keep_dir() {
        if std::env::var_os("KEEP_STATE_DIR").is_none() {
            cmd.env("KEEP_STATE_DIR", &dir);
        }
        if std::env::var_os("KEEP_RESTAURO_ESTADO").is_none() {
            cmd.env("KEEP_RESTAURO_ESTADO", dir.join("restauro"));
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    Ok(cmd)
}

/// The object the core printed, with its exit code in `"_saida"`.
pub fn parse(data: &[u8], code: i32) -> Result<Value, String> {
    let text = String::from_utf8_lossy(data);
    let whole = serde_json::from_str::<Value>(text.trim()).ok().filter(Value::is_object);
    let answer = whole.or_else(|| {
        text.lines()
            .rev()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .find_map(|l| serde_json::from_str::<Value>(l).ok().filter(Value::is_object))
    });
    let Some(mut answer) = answer else {
        // A question this core does not know, said in words rather than in
        // JSON: the page reads it as "not here yet", as it reads exit 2.
        if code == 2 {
            return Ok(serde_json::json!({
                "versao": 1,
                "ok": false,
                "motivo": "uso",
                "detalhe": "o keep não entendeu o pedido",
                "_saida": 2,
            }));
        }
        return Err(format!("o keep respondeu algo que não dá para ler (saiu com {code})"));
    };
    if answer.get("versao").and_then(Value::as_i64) != Some(1) {
        return Err(format!("o keep respondeu noutra versão do contrato (saiu com {code})"));
    }
    if let Some(object) = answer.as_object_mut() {
        object.insert("_saida".into(), Value::from(code));
    }
    Ok(answer)
}

// ------------------------------------------------------------------ logins

/// The files the logins and the order live in, as a string that changes when
/// any of them does: a glance every two seconds that reads nothing over the
/// network, so that a login just made shows at once (the macOS footer's
/// `AIAccounts.signature`).
pub fn signature() -> String {
    signature_in(&home())
}

/// `signature` for the home given: a test's own, as in the macOS footer's `AIAccounts.signature(home:)`.
fn signature_in(home: &Path) -> String {
    let claude = home.join(".claude");
    let accounts = claude.join("contas");
    let mut files = vec![
        claude.join(".credentials.json"),
        accounts.join(".ordem"),
        accounts.join(".ativa"),
        home.join(".codex").join("auth.json"),
    ];
    let children = |dir: &Path| -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
            .map(|entries| entries.flatten().map(|e| e.path()).collect())
            .unwrap_or_default();
        found.sort();
        found
    };
    for path in children(&accounts) {
        if path.extension().is_some_and(|e| e == "json") {
            files.push(path);
        }
    }
    for dir in children(&accounts.join("fixas")) {
        for name in ["keep.json", "conta.json", ".credentials.json"] {
            files.push(dir.join(name));
        }
    }
    for dir in children(&home.join(".codex-contas")) {
        files.push(dir.join("auth.json"));
    }
    // The Jev's reading, which the core writes when it measures and when a
    // connection to OpenRouter is made: a connection made in a tab shows at once.
    files.push(state().join("jev.json"));
    // The book the Jev's skill writes a line in at each decision it pays for:
    // the core adds what OpenRouter has not counted yet, so a decision shows
    // in two seconds rather than when OpenRouter catches up.
    files.push(claude.join("jev").join("chamadas.jsonl"));
    // The footer's switches, where the Jev and each AI read them: turned in a
    // terminal (`jev auto desligar`, `/plugin`) they show as well. The skills
    // the core writes in each AI include the native Keep skill. They and
    // the PR-Agent itself, which `uv tool install` puts in ~/.local/bin:
    // installed later, its switch shows.
    files.push(claude.join("jev"));
    files.push(claude.join("skills").join("jev").join("ganchos.py"));
    files.push(claude.join("jev").join("desligado"));
    files.push(claude.join("settings.json"));
    files.push(home.join(".codex").join("config.toml"));
    for skill in ["pr-agent", "security-audit", "diagnosing-bugs", "tdd", "verification-before-completion", "teste-web-local", "keep"] {
        files.push(claude.join("skills").join(skill).join("SKILL.md"));
        files.push(home.join(".codex").join("skills").join(skill).join("SKILL.md"));
    }
    files.push(home.join(".local").join("bin").join("pr-agent.exe"));
    let mut out = String::new();
    for file in files {
        if let Ok(meta) = std::fs::metadata(&file) {
            let modified = meta
                .modified()
                .ok()
                .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_millis());
            out.push_str(&format!("{}|{}|{};", file.display(), meta.len(), modified));
        }
    }
    out
}

// ------------------------------------------------------------------ the Recycle Bin

/// One folder the question showed, to go to the Recycle Bin.
#[derive(Deserialize)]
pub struct Going {
    pub caminho: String,
    /// The birth the listing showed, as text (see `ask`): another worktree
    /// made at the same path while the question was up has another, and the
    /// yes was not for it.
    #[serde(default)]
    pub nasceu_ns: Option<String>,
}

static TRASHING: AtomicUsize = AtomicUsize::new(0);

/// Moves still under way: the app waits for them before it quits.
pub fn trashing() -> usize {
    TRASHING.load(Ordering::SeqCst)
}

struct Busy;

impl Busy {
    fn start() -> Busy {
        TRASHING.fetch_add(1, Ordering::SeqCst);
        Busy
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        TRASHING.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Send the listed folders to the Recycle Bin once the tabs' processes are
/// gone; what did not go, one line each, empty when everything did.
///
/// Only what the question showed: consent was given for that list. Each
/// folder is prepared by the core first — its HEAD, and any change not yet
/// committed, saved in `refs/keep-lixeira` so that no commit depends on the
/// folder surviving the Bin — then moved here, then its registration in the
/// repository dropped by the core, so its branch is free again. A folder
/// something still runs in is tried again for a minute, the time a test
/// runner the conversation left behind takes to notice; then it stays, and
/// says so. The macOS app's `Worktrees.trash`, step for step.
pub fn trash(resources: Option<&Path>, daemon: &Path, items: Vec<Going>, pids: Vec<u32>) -> Vec<String> {
    let _busy = Busy::start();
    if items.is_empty() {
        return Vec::new();
    }
    let home = home();
    // The tabs' own processes gone, or nothing moves: a conversation still
    // running is still using its worktrees, whatever the close reported.
    let running = wait_for_exit(&pids, Duration::from_secs(20));
    if !running.is_empty() {
        let pids = running.iter().map(u32::to_string).collect::<Vec<_>>().join(", ");
        return items
            .iter()
            .map(|i| format!("{}: a conversa da aba ainda está rodando (pid {pids}); nada foi movido", tilde(&i.caminho, &home)))
            .collect();
    }
    let mut problems = Vec::new();
    for item in items {
        let place = tilde(&item.caminho, &home);
        let mut reason = "sem resposta do keep".to_string();
        let give_up = Instant::now() + Duration::from_secs(60);
        let ready = loop {
            let mut args = vec!["worktrees".to_string(), "preparar".into(), item.caminho.clone()];
            if let Some(born) = item.nasceu_ns.as_ref().filter(|b| !b.is_empty()) {
                args.extend(["--nasceu".to_string(), born.clone()]);
            }
            // `preparar` also takes the folder's new files into
            // refs/keep-lixeira (a `git add -A` into an index of its own),
            // which walks the whole folder: two minutes.
            match run(resources, daemon, &args, Duration::from_secs(120), None) {
                Err(why) => {
                    reason = why;
                    break false;
                }
                Ok(answer) if answer.get("ok").and_then(Value::as_bool) == Some(true) => break true,
                Ok(answer) => {
                    reason = text(&answer, "motivo").unwrap_or_else(|| "recusada pelo keep".into());
                    // Only something still running is worth waiting out.
                    let busy = answer.get("processos").and_then(Value::as_array).is_some_and(|p| !p.is_empty());
                    if busy && Instant::now() < give_up {
                        std::thread::sleep(Duration::from_secs(3));
                        continue;
                    }
                    break false;
                }
            }
        };
        if !ready {
            problems.push(format!("{place}: {reason}"));
            continue;
        }
        let destination = match to_recycle_bin(Path::new(&item.caminho)) {
            Ok(destination) => destination,
            Err(why) => {
                problems.push(format!("{place}: {why}"));
                continue;
            }
        };
        let args = vec![
            "worktrees".to_string(),
            "concluir".into(),
            item.caminho.clone(),
            destination.to_string_lossy().into_owned(),
        ];
        match run(resources, daemon, &args, Duration::from_secs(30), None) {
            Err(why) => problems.push(format!("{place} foi para a Lixeira, mas o git ainda a registra: {why}")),
            Ok(answer) if answer.get("ok").and_then(Value::as_bool) != Some(true) => {
                let why = text(&answer, "motivo").unwrap_or_else(|| "recusado".into());
                problems.push(format!("{place} foi para a Lixeira, mas o git ainda a registra: {why}"));
            }
            Ok(_) => {}
        }
    }
    problems
}

/// The worktrees of tabs that closed without the question — the shell
/// exited, the workspace ended another way, the computer restarted and the
/// tab did not come back — as the core finds them (`keep worktrees orfas`),
/// sent where the question would have sent them: the Recycle Bin, by
/// `trash`'s steps, with no tab left to wait for. A registration whose folder
/// is already gone leaves the repository on its own (`esquecer`). The consent
/// is the person's standing rule; the care is the core's (an orphan waits
/// twenty minutes, and anything in doubt stays). Then what the Keep itself
/// sent to the Recycle Bin more than three days ago leaves it for good
/// (`purge`). What did not go, and what the purge did, one line each. The
/// macOS app's `Worktrees.sweep`, step for step.
pub fn sweep(resources: Option<&Path>, daemon: &Path) -> Vec<String> {
    let args = vec!["worktrees".to_string(), "orfas".into(), "--json".into()];
    let answer = match run(resources, daemon, &args, Duration::from_secs(120), None) {
        Ok(answer) => answer,
        Err(why) => {
            // The purge does not depend on this round's orphans.
            let mut lines = vec![format!("o keep worktrees orfas falhou: {why}")];
            lines.extend(purge(resources, daemon));
            return lines;
        }
    };
    // A core from before the sweep does not know the question; another round
    // under way in the core is no round here.
    if answer.get("_saida").and_then(Value::as_i64) == Some(2)
        || answer.get("ocupado").and_then(Value::as_bool) == Some(true)
    {
        return Vec::new();
    }
    let listed = |key: &str| -> Vec<Going> {
        answer
            .get(key)
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| {
                        Some(Going {
                            caminho: item.get("caminho")?.as_str()?.to_string(),
                            nasceu_ns: item.get("nasceu_ns").filter(|v| v.is_number()).map(Value::to_string),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut problems = trash(resources, daemon, listed("lixeira"), Vec::new());
    let home = home();
    for item in listed("registros") {
        let mut args = vec!["worktrees".to_string(), "esquecer".into(), item.caminho.clone()];
        if let Some(born) = item.nasceu_ns.as_ref().filter(|b| !b.is_empty()) {
            args.extend(["--nasceu".to_string(), born.clone()]);
        }
        match run(resources, daemon, &args, Duration::from_secs(30), None) {
            Err(why) => problems.push(format!("{}: {why}", tilde(&item.caminho, &home))),
            Ok(answer) if answer.get("ok").and_then(Value::as_bool) != Some(true) => {
                let why = text(&answer, "motivo").unwrap_or_else(|| "registro mantido".into());
                problems.push(format!("{}: {why}", tilde(&item.caminho, &home)));
            }
            Ok(_) => {}
        }
    }
    problems.extend(purge(resources, daemon));
    problems
}

/// What the Keep sent to the Recycle Bin more than three days ago leaves it
/// for good (`keep worktrees purgar`): the core deletes only what is still
/// the folder it sent — the exact place written in its log, the same NTFS
/// file index and birth, a worktree's `.git` — and never anything of the
/// person's. The commits and the folder's changes stay in refs/keep-lixeira.
/// Lines for the log: what went for good, what stayed and why.
fn purge(resources: Option<&Path>, daemon: &Path) -> Vec<String> {
    let home = home();
    let args = vec!["worktrees".to_string(), "purgar".into(), "--json".into()];
    let answer = match run(resources, daemon, &args, Duration::from_secs(600), None) {
        Ok(answer) if answer.get("_saida").and_then(Value::as_i64) == Some(2) => return Vec::new(),
        Ok(answer) => answer,
        Err(why) => return vec![format!("o keep worktrees purgar falhou: {why}")],
    };
    let list = |key: &str| answer.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
    let mut lines = Vec::new();
    for gone in list("purgadas") {
        lines.push(format!("saiu da Lixeira de vez: {}", tilde(&text(&gone, "destino").unwrap_or_default(), &home)));
    }
    for kept in list("ignoradas") {
        let place = tilde(&text(&kept, "destino").unwrap_or_default(), &home);
        lines.push(format!("fica na Lixeira: {place} — {}", text(&kept, "motivo").unwrap_or_default()));
    }
    lines.extend(list("avisos").iter().filter_map(|a| a.as_str().map(str::to_string)));
    lines
}

fn text(answer: &Value, key: &str) -> Option<String> {
    answer.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string)
}

/// A path under the home, written from "~".
pub fn tilde(path: &str, home: &Path) -> String {
    let home = home.to_string_lossy();
    let home = home.trim_end_matches(['\\', '/']);
    if home.is_empty() {
        return path.to_string();
    }
    // Windows paths are compared as Windows compares them: either slash, any case.
    let same = |a: &str, b: &str| a.replace('/', "\\").to_lowercase() == b.replace('/', "\\").to_lowercase();
    if same(path, home) {
        return "~".into();
    }
    match (path.get(..home.len()), path.get(home.len()..)) {
        (Some(head), Some(rest)) if same(head, home) && rest.starts_with(['\\', '/']) => format!("~{rest}"),
        _ => path.to_string(),
    }
}

/// Until every one of these processes is gone, or the time is up; the ones
/// still running then.
pub fn wait_for_exit(pids: &[u32], upto: Duration) -> Vec<u32> {
    let until = Instant::now() + upto;
    let mut running = Vec::new();
    for &pid in pids {
        if pid == 0 {
            continue;
        }
        if !exits_by(pid, until) {
            running.push(pid);
        }
    }
    running
}

#[cfg(windows)]
fn exits_by(pid: u32, until: Instant) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
    // SAFETY: a handle opened here, waited on and closed here.
    unsafe {
        let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if process.is_null() {
            // Gone already: there is no process of that number to open.
            return true;
        }
        let left = until.saturating_duration_since(Instant::now()).as_millis().min(u128::from(u32::MAX - 1)) as u32;
        let waited = WaitForSingleObject(process, left);
        CloseHandle(process);
        waited == WAIT_OBJECT_0
    }
}

#[cfg(not(windows))]
fn exits_by(pid: u32, until: Instant) -> bool {
    unsafe extern "C" {
        fn kill(pid: i32, signal: i32) -> i32;
    }
    loop {
        // SAFETY: signal 0 asks whether the process exists and sends nothing.
        if unsafe { kill(pid as i32, 0) } != 0 {
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Move a folder to the Recycle Bin, as Explorer's Delete does, and say where
/// it went there. A folder too big for the Bin is not deleted for good
/// behind the person's back: Windows asks first (`FOF_WANTNUKEWARNING`), and
/// a no is a folder that stays.
#[cfg(windows)]
pub fn to_recycle_bin(path: &Path) -> Result<PathBuf, String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
    use windows_sys::Win32::UI::Shell::{
        FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOF_WANTNUKEWARNING,
        SHFILEOPSTRUCTW, SHFileOperationW,
    };
    let full = std::path::absolute(path).map_err(|e| format!("caminho ilegível: {e}"))?;
    if !full.is_dir() {
        return Err("a pasta não existe mais".into());
    }
    // The name the Bin will record is the long one: a path given in 8.3
    // (`C:\Users\RUNNER~1\…`, which TEMP often is) is looked for by both.
    let long = std::fs::canonicalize(&full).ok().map(|p| {
        let text = p.to_string_lossy().into_owned();
        PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text))
    });
    // A list of paths, each ended by a NUL, the list by another.
    let mut from: Vec<u16> = full.as_os_str().encode_wide().collect();
    from.extend([0, 0]);
    let started = std::time::SystemTime::now();
    let mut op = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: from.as_ptr(),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI | FOF_WANTNUKEWARNING) as u16,
        ..Default::default()
    };
    // SAFETY: the shell's own operation over a list that outlives the call;
    // COM is entered and left on this thread around it.
    let (code, aborted) = unsafe {
        let entered = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let code = SHFileOperationW(&mut op);
        if entered >= 0 {
            CoUninitialize();
        }
        (code, op.fAnyOperationsAborted != 0)
    };
    if code != 0 {
        return Err(format!("o Windows não moveu a pasta (código {code:#x})"));
    }
    if aborted || full.exists() {
        return Err("a pasta continua no lugar".into());
    }
    let names: Vec<&Path> = std::iter::once(full.as_path()).chain(long.as_deref()).collect();
    Ok(find_in_recycle_bin(&names, started).unwrap_or_else(|| recycle_bin_of(&full)))
}

#[cfg(not(windows))]
pub fn to_recycle_bin(_path: &Path) -> Result<PathBuf, String> {
    Err("a Lixeira do Windows só existe no Windows".into())
}

/// The Recycle Bin of the drive a path is on.
#[cfg_attr(not(windows), allow(dead_code))]
fn recycle_bin_of(path: &Path) -> PathBuf {
    let root: PathBuf = path.components().take_while(|c| !matches!(c, std::path::Component::Normal(_))).collect();
    root.join("$Recycle.Bin")
}

/// Where in the Recycle Bin a folder just sent there is: the `$R…` item whose
/// `$I…` twin records its original path, the newest of them. The Bin keeps
/// one folder per user (their SID) on each drive; only one's own can be read.
#[cfg_attr(not(windows), allow(dead_code))]
fn find_in_recycle_bin(names: &[&Path], since: std::time::SystemTime) -> Option<PathBuf> {
    let fold = |p: &str| p.replace('/', "\\").trim_end_matches('\\').to_lowercase();
    let wanted: Vec<String> = names.iter().map(|p| fold(&p.to_string_lossy())).collect();
    let earliest = since.checked_sub(Duration::from_secs(5)).unwrap_or(since);
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for user in std::fs::read_dir(recycle_bin_of(names.first()?)).ok()?.flatten() {
        let Ok(entries) = std::fs::read_dir(user.path()) else { continue };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(rest) = name.strip_prefix("$I") else { continue };
            let Some(modified) = entry.metadata().ok().and_then(|m| m.modified().ok()) else { continue };
            if modified < earliest {
                continue;
            }
            let Ok(data) = std::fs::read(entry.path()) else { continue };
            let Some(recorded) = recorded_path(&data) else { continue };
            if !wanted.contains(&fold(&recorded)) {
                continue;
            }
            let item = entry.path().with_file_name(format!("$R{rest}"));
            if item.exists() && best.as_ref().is_none_or(|(t, _)| modified > *t) {
                best = Some((modified, item));
            }
        }
    }
    best.map(|(_, item)| item)
}

/// The original path a `$I…` file records: version 2 (Windows 10 on) has its
/// length before it, version 1 a fixed 260 characters.
pub fn recorded_path(data: &[u8]) -> Option<String> {
    if data.len() < 28 {
        return None;
    }
    let version = i64::from_le_bytes(data[0..8].try_into().ok()?);
    let (start, chars) = match version {
        2 => (28, u32::from_le_bytes(data[24..28].try_into().ok()?) as usize),
        1 => (24, 260),
        _ => return None,
    };
    let units: Vec<u16> = data
        .get(start..)?
        .chunks_exact(2)
        .take(chars)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&u| u != 0)
        .collect();
    (!units.is_empty()).then(|| String::from_utf16_lossy(&units))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A switch turned in a terminal shows in the footer: the two-second glance sees each skill the core writes, in
    /// each AI, come and go — including the native Keep skill, which the core restores if removed.
    #[test]
    fn each_skill_of_the_switches_changes_the_signature() {
        let home = std::env::temp_dir().join(format!("keep-signature-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        for skill in ["pr-agent", "security-audit", "diagnosing-bugs", "tdd", "verification-before-completion", "teste-web-local", "keep"] {
            for ai in [".claude", ".codex"] {
                let folder = home.join(ai).join("skills").join(skill);
                let before = signature_in(&home);
                std::fs::create_dir_all(&folder).unwrap();
                std::fs::write(folder.join("SKILL.md"), "---\nname: x\n---\n").unwrap();
                assert_ne!(signature_in(&home), before, "{ai}/skills/{skill} written");
                std::fs::remove_dir_all(&folder).unwrap();
                assert_eq!(signature_in(&home), before, "{ai}/skills/{skill} taken out");
            }
        }
        let _ = std::fs::remove_dir_all(&home);
    }

    /// The sweep against a stand-in core (a shell script named by
    /// `KEEP_IA_BIN`): what it asks, in what order, and what it reports. The
    /// Recycle Bin itself is Windows', so here the move is the error it says.
    #[cfg(unix)]
    #[test]
    fn the_sweep_moves_what_the_core_lists_and_forgets_what_is_gone() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("keep-sweep-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (log, listing, code, fake) = (dir.join("log"), dir.join("orfas.json"), dir.join("saida"), dir.join("keep"));
        let script = format!(
            "#!/bin/sh\necho \"$@\" >> '{}'\ncase \"$2\" in\n  orfas) cat '{}'; exit $(cat '{}' 2>/dev/null || echo 0);;\n  \
             preparar|concluir) echo '{{\"versao\":1,\"ok\":true}}';;\n  \
             esquecer) if [ \"$3\" = /x/recusado ]; then echo '{{\"versao\":1,\"ok\":false,\"motivo\":\"travada: teste\"}}'; \
             else echo '{{\"versao\":1,\"ok\":true}}'; fi;;\n  \
             purgar) echo '{{\"versao\":1,\"purgadas\":[{{\"destino\":\"/x/lixeira/wt-velha\"}}],\"ignoradas\":[{{\"destino\":\"/x/lixeira/da-pessoa\",\"motivo\":\"outro item\"}}],\"avisos\":[]}}';;\nesac\n",
            log.display(),
            listing.display(),
            code.display()
        );
        std::fs::write(&fake, script).unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        // SAFETY: the only test in this binary that runs the core.
        unsafe { std::env::set_var("KEEP_IA_BIN", &fake) };
        let calls = || std::fs::read_to_string(&log).unwrap_or_default().lines().map(String::from).collect::<Vec<_>>();
        std::fs::write(
            &listing,
            r#"{"versao":1,"lixeira":[{"caminho":"/x/orfa","nasceu_ns":1790000000987654321}],
                "registros":[{"caminho":"/x/sumiu","nasceu_ns":1790000000111111111},{"caminho":"/x/recusado"}],
                "aguardando":[{"caminho":"/x/espera","motivo":"aba fechada há 3 min"}],"mantidas":[],"avisos":[]}"#,
        )
        .unwrap();
        let problems = sweep(None, Path::new("/tmp/sock"));
        assert_eq!(
            calls(),
            vec![
                "worktrees orfas --json",
                "worktrees preparar /x/orfa --nasceu 1790000000987654321",
                "worktrees esquecer /x/sumiu --nasceu 1790000000111111111",
                "worktrees esquecer /x/recusado",
                "worktrees purgar --json",
            ]
        );
        assert_eq!(
            problems,
            vec![
                "/x/orfa: a Lixeira do Windows só existe no Windows",
                "/x/recusado: travada: teste",
                "saiu da Lixeira de vez: /x/lixeira/wt-velha",
                "fica na Lixeira: /x/lixeira/da-pessoa — outro item",
            ]
        );
        // A core from before the sweep (exit 2), and one already sweeping: nothing more.
        for (answer, exit) in [("keep worktrees: desconhecido", "2"), (r#"{"versao":1,"ocupado":true}"#, "0")] {
            std::fs::remove_file(&log).ok();
            std::fs::write(&listing, answer).unwrap();
            std::fs::write(&code, exit).unwrap();
            assert!(sweep(None, Path::new("/tmp/sock")).is_empty(), "{answer}");
            assert_eq!(calls(), vec!["worktrees orfas --json"], "{answer}");
        }
        // A password for the AI goes on the core's standard input, never among its arguments.
        let entry = dir.join("entrada");
        std::fs::remove_file(&log).ok();
        std::fs::write(
            &fake,
            format!(
                "#!/bin/sh\necho \"$@\" >> '{}'\ncat > '{}'\necho '{{\"versao\":1,\"ok\":true}}'\n",
                log.display(),
                entry.display()
            ),
        )
        .unwrap();
        let saved = save_password(None, Path::new("/tmp/sock"), "GitHub pessoal", Some("GitHub"), "p4ss w0rd").unwrap();
        assert_eq!(saved["ok"], true);
        assert_eq!(calls(), vec!["ia senha guardar --nome=GitHub pessoal --editar=GitHub --json"]);
        assert_eq!(std::fs::read_to_string(&entry).unwrap(), "p4ss w0rd\n");
        // And an e-mail account the same way: all of it, the password too, in JSON on standard input — asked as the
        // app, not as the tab or the Claude Code the app may have been started from.
        std::fs::remove_file(&log).ok();
        let tab = dir.join("aba");
        std::fs::write(
            &fake,
            format!(
                "#!/bin/sh\necho \"$@\" >> '{}'\necho \"[${{KEEP_WORKSPACE-}}][${{CLAUDECODE-}}]\" > '{}'\ncat > '{}'\n\
                 echo '{{\"versao\":1,\"ok\":true}}'\n",
                log.display(),
                tab.display(),
                entry.display()
            ),
        )
        .unwrap();
        // SAFETY: the only test in this binary that runs the core.
        unsafe {
            std::env::set_var("KEEP_WORKSPACE", "w1");
            std::env::set_var("CLAUDECODE", "1");
        }
        let account = serde_json::json!({ "nome": "Trabalho", "endereco": "eu@example.com", "senha": "s3nh@ de app" });
        let saved = save_email(None, Path::new("/tmp/sock"), &account, Some("Antiga")).unwrap();
        assert_eq!(saved["ok"], true);
        assert_eq!(calls(), vec!["ia email guardar --editar=Antiga --json"]);
        let sent: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&entry).unwrap()).unwrap();
        assert_eq!(sent, account);
        assert_eq!(std::fs::read_to_string(&tab).unwrap(), "[][]\n");
        unsafe {
            std::env::remove_var("KEEP_WORKSPACE");
            std::env::remove_var("CLAUDECODE");
            std::env::remove_var("KEEP_IA_BIN");
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_answer_carries_its_exit_code() {
        let answer = parse(b"{\"versao\":1,\"ok\":false,\"motivo\":\"ocupada\"}\n", 1).unwrap();
        assert_eq!(answer["_saida"], 1);
        assert_eq!(answer["motivo"], "ocupada");
        // Pretty-printed, or after a line of something else.
        assert!(parse(b"aviso\n{\"versao\":1,\"ok\":true}\n", 0).is_ok());
        assert!(parse(b"{\n  \"versao\": 1,\n  \"ok\": true\n}\n", 0).is_ok());
        let older = parse(b"keep worktrees: ainda n\xc3\xa3o implementado", 2).unwrap();
        assert_eq!((older["_saida"].as_i64(), older["motivo"].as_str()), (Some(2), Some("uso")));
        assert!(parse(b"panic", 101).is_err());
        assert!(parse(b"{\"versao\":2}", 0).is_err());
    }

    #[test]
    fn only_the_questions_the_page_asks_have_a_deadline() {
        let args = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
        assert_eq!(deadline(&args("ia trocar --ws=a --aba=1 --para=gpt:x --json")), Some(Duration::from_secs(40)));
        assert_eq!(deadline(&args("ia ordem mover gpt:x cima --json")), Some(Duration::from_secs(10)));
        assert_eq!(deadline(&args("ia jev --agora --json")), Some(Duration::from_secs(30)));
        assert_eq!(deadline(&args("ia automacao ponytail desligar --json")), Some(Duration::from_secs(20)));
        assert_eq!(deadline(&args("ia contas excluir claude:x --seco --json")), Some(Duration::from_secs(30)));
        assert_eq!(deadline(&args("ia contas excluir claude:x --ultima --json")), Some(Duration::from_secs(300)));
        assert_eq!(deadline(&args("ia entrar openrouter --ws=a --json")), Some(Duration::from_secs(20)));
        assert_eq!(deadline(&args("ia pode-confiar --pasta=C:\\x --json")), Some(Duration::from_secs(10)));
        // The passwords' names and deleting one; keeping one has its own way in, and using one is the AI's.
        assert_eq!(deadline(&args("ia senha listar --json")), Some(Duration::from_secs(20)));
        assert_eq!(deadline(&args("ia senha apagar --nome=x --json")), Some(Duration::from_secs(20)));
        assert_eq!(deadline(&args("ia senha guardar --nome=x --json")), None);
        assert_eq!(deadline(&args("ia senha usar --nome=x -- cmd")), None);
        assert_eq!(deadline(&args("ia senha")), None);
        // The e-mail accounts: the list, the sheet's buttons and the test; keeping one has its own way in, and sending
        // is the AI's.
        assert_eq!(deadline(&args("ia email contas --json")), Some(Duration::from_secs(20)));
        assert_eq!(deadline(&args("ia email desligar --conta=x --json")), Some(Duration::from_secs(20)));
        assert_eq!(deadline(&args("ia email testar --conta=x --json")), Some(Duration::from_secs(150)));
        assert_eq!(deadline(&args("ia email guardar --json")), None);
        assert_eq!(deadline(&args("ia email enviar --para=a@example.com")), None);
        assert_eq!(deadline(&args("ia email")), None);
        assert_eq!(deadline(&args("ia login openrouter")), None);
        assert_eq!(deadline(&args("worktrees listar --prazo 3.0 a:1")), Some(Duration::from_secs_f64(4.5)));
        assert_eq!(deadline(&args("ia login claude")), None);
        assert_eq!(deadline(&args("worktrees preparar C:\\x")), None);
        // The restart's two phases, the stopped conversations and the ones left alone; nothing else of theirs.
        assert_eq!(deadline(&args("restauro restaurar --fase=abas")), Some(Duration::from_secs(30)));
        assert_eq!(deadline(&args("restauro manter")), Some(Duration::from_secs(900)));
        assert_eq!(deadline(&args("restauro adormecer --agora a --aba 2")), Some(Duration::from_secs(300)));
        assert_eq!(deadline(&args("restauro acordar --workspace a --aba 2")), Some(Duration::from_secs(120)));
        assert_eq!(deadline(&args("restauro adormecidas")), Some(Duration::from_secs(10)));
        // The general tab's listing, never its commands: closing or typing into a tab is the general tab's, not the page's.
        assert_eq!(deadline(&args("geral")), Some(Duration::from_secs(10)));
        assert_eq!(deadline(&args("geral fechar --workspace W --aba 2")), None);
        assert_eq!(deadline(&args("geral iniciar --workspace W --aba 1")), Some(Duration::from_secs(60)));
        assert_eq!(deadline(&args("restauro restaurar")), None);
        assert_eq!(deadline(&args("restauro retrato --print")), None);
        assert_eq!(deadline(&args("continuar")), Some(Duration::from_secs(120)));
        assert_eq!(deadline(&args("continuar --status")), Some(Duration::from_secs(120)));
        assert_eq!(deadline(&args("nova --workspace a")), None);
        // The links opening here: the page turns them on and off and looks; opening one is not its to ask.
        assert_eq!(deadline(&args("links conferir --json")), Some(Duration::from_secs(20)));
        assert_eq!(deadline(&args("links instalar --json")), Some(Duration::from_secs(20)));
        assert_eq!(deadline(&args("links remover --json")), Some(Duration::from_secs(20)));
        assert_eq!(deadline(&args("links abrir claude-cli://open")), None);
    }

    #[test]
    fn the_recycle_bin_record_says_where_a_folder_came_from() {
        let path = "C:\\Users\\ana\\repo-wt";
        let mut v2 = Vec::new();
        v2.extend(2i64.to_le_bytes());
        v2.extend(4096i64.to_le_bytes());
        v2.extend(0u64.to_le_bytes());
        let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
        v2.extend((wide.len() as u32).to_le_bytes());
        for u in &wide {
            v2.extend(u.to_le_bytes());
        }
        assert_eq!(recorded_path(&v2).as_deref(), Some(path));
        let mut v1 = Vec::new();
        v1.extend(1i64.to_le_bytes());
        v1.extend(4096i64.to_le_bytes());
        v1.extend(0u64.to_le_bytes());
        let mut fixed = wide.clone();
        fixed.resize(260, 0);
        for u in &fixed {
            v1.extend(u.to_le_bytes());
        }
        assert_eq!(recorded_path(&v1).as_deref(), Some(path));
        assert_eq!(recorded_path(b"short"), None);
    }

    #[test]
    fn a_path_under_home_is_written_from_the_tilde() {
        let home = Path::new("C:\\Users\\Ana");
        assert_eq!(tilde("C:\\Users\\ana\\projetos\\wt-x", home), "~\\projetos\\wt-x");
        assert_eq!(tilde("C:\\Users\\Ana", home), "~");
        assert_eq!(tilde("D:\\outro", home), "D:\\outro");
        assert_eq!(tilde("C:\\Users\\Anabela\\x", home), "C:\\Users\\Anabela\\x");
    }
}
