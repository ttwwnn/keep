//! `keep lua conferir`, run as the apps and a person run it: the binary, a file of the test's own, the exit code and
//! the answer. What the closed Lua refuses is proved beside it (src/lua.rs); here, what only a whole process shows —
//! the clock that ends a run nothing else can stop.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::Value;

fn pasta(nome: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("keep-lua-cli-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    dir
}

fn config(nome: &str, texto: &str) -> PathBuf {
    let arquivo = pasta(nome).join("config.lua");
    std::fs::write(&arquivo, texto).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&arquivo, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    arquivo
}

/// The exit code and the JSON answer.
fn conferir(arquivo: &Path) -> (i32, Value) {
    let saida = Command::new(env!("CARGO_BIN_EXE_keep")).args(["lua", "conferir", "--json"]).arg(arquivo).output().unwrap();
    let json = serde_json::from_slice(&saida.stdout).unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&saida.stdout)));
    (saida.status.code().unwrap(), json)
}

#[test]
fn a_right_file_answers_zero_with_what_the_apps_take() {
    let arquivo = config("certo", "keep.config.tema = 'Nord'\nkeep.config.fonte = 'Menlo'\nprint('dito na saída de erro')");
    let (codigo, json) = conferir(&arquivo);
    assert_eq!(codigo, 0, "{json}");
    assert_eq!(json["ok"], true);
    assert_eq!(json["existe"], true);
    assert_eq!(json["arquivo"], arquivo.display().to_string());
    assert_eq!(json["config"], serde_json::json!({ "tema": "Nord", "fonte": { "familia": "Menlo" }, "atalhos": {} }));
    assert_eq!(json["modulos"], serde_json::json!([]));
    assert_eq!(json["problemas"], serde_json::json!([]));
}

/// The modules the file asked for are said, in the order asked, even one not made yet: what the apps look at, with the
/// file, to read it again.
#[test]
fn the_modules_it_asked_for_are_said_even_one_not_made() {
    let arquivo = config("modulos", "require 'visual.tema'\nlocal ok = pcall(require, 'falta')\nassert(not ok)");
    let visual = arquivo.with_file_name("visual");
    std::fs::create_dir_all(&visual).unwrap();
    std::fs::write(visual.join("tema.lua"), "keep.config.tema = 'Nord'").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&visual, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::set_permissions(visual.join("tema.lua"), std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let (codigo, json) = conferir(&arquivo);
    assert_eq!((codigo, json["config"]["tema"].clone()), (0, Value::from("Nord")), "{json}");
    let esperados = [visual.join("tema.lua"), arquivo.with_file_name("falta.lua")].map(|m| Value::from(m.display().to_string()));
    assert_eq!(json["modulos"], Value::from(esperados.to_vec()), "{json}");
}

#[test]
fn a_wrong_file_answers_one_and_a_wrong_flag_two() {
    let (codigo, json) = conferir(&config("errado", "keep.config.cor = 'azul'"));
    assert_eq!((codigo, json["ok"].clone()), (1, Value::Bool(false)));
    assert_eq!(json["config"], serde_json::json!({ "atalhos": {} }));
    assert!(json["problemas"][0].as_str().unwrap().contains("keep.config.cor: campo desconhecido"), "{json}");

    let (codigo, json) = conferir(&config("quebrado", "keep.config.tema = "));
    assert_eq!((codigo, json["config"].clone()), (1, Value::Null), "{json}");

    let saida = Command::new(env!("CARGO_BIN_EXE_keep")).args(["lua", "conferir", "--nada"]).output().unwrap();
    assert_eq!(saida.status.code(), Some(2));
}

/// No file is a Keep with nothing changed: right, and said so.
#[test]
fn no_file_answers_zero() {
    let arquivo = pasta("nenhum").join("config.lua");
    let saida = Command::new(env!("CARGO_BIN_EXE_keep")).args(["lua", "conferir"]).env("KEEP_CONFIG", &arquivo).output().unwrap();
    assert_eq!(saida.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&saida.stdout).starts_with("não há config.lua em"));
    let (codigo, json) = conferir(&arquivo);
    assert_eq!((codigo, json["existe"].clone(), json["config"].clone()), (0, Value::Bool(false), serde_json::json!({})));
}

/// `keep lua rodar --com-o-app`, as the apps start it: it ends, with 0, when its standard input closes, which is the app
/// that started it gone; without the option a closed input changes nothing. No daemon: the socket is one of the test's.
#[test]
fn the_runner_ends_with_the_app_that_started_it() {
    use std::process::{Child, Stdio};
    let arquivo = config("com-o-app", "keep.ao('aba_nova', function() end)");
    let sobe = |opcoes: &[&str]| -> Child {
        Command::new(env!("CARGO_BIN_EXE_keep"))
            .args(["lua", "rodar"])
            .arg(&arquivo)
            .args(opcoes)
            .env("KEEP_SOCKET", arquivo.with_file_name("nada.sock"))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    };
    let saiu_em = |filho: &mut Child, prazo: Duration| {
        let inicio = Instant::now();
        while inicio.elapsed() < prazo {
            if let Some(s) = filho.try_wait().unwrap() {
                return Some(s.code());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        None
    };

    let mut sem = sobe(&[]);
    drop(sem.stdin.take());
    let saida = saiu_em(&mut sem, Duration::from_secs(2));
    let _ = sem.kill();
    let _ = sem.wait();
    assert_eq!(saida, None, "sem --com-o-app, o rodar saiu quando a entrada fechou");

    let mut com = sobe(&["--com-o-app"]);
    assert_eq!(saiu_em(&mut com, Duration::from_millis(1500)), None, "o rodar --com-o-app saiu com a entrada aberta");
    drop(com.stdin.take());
    let saida = saiu_em(&mut com, Duration::from_secs(5));
    let _ = com.kill();
    let _ = com.wait();
    assert_eq!(saida, Some(Some(0)), "o rodar --com-o-app não saiu, com 0, quando a entrada fechou");
}

/// A loop that catches the instruction limit and goes on, and a pattern that runs in C where no instruction is counted:
/// both end on the clock, with the problem said in the answer.
#[test]
fn what_nothing_else_stops_ends_on_the_clock() {
    for (nome, texto) in [
        ("pcall", "while true do pcall(function() while true do end end) end"),
        ("padrao", "string.find(string.rep('a', 100000), '.-.-.-.-.-.-b')"),
    ] {
        let inicio = Instant::now();
        let (codigo, json) = conferir(&config(nome, texto));
        let levou = inicio.elapsed();
        assert_eq!((codigo, json["config"].clone()), (1, Value::Null), "{nome}: {json}");
        assert!(json["problemas"][0].as_str().unwrap().contains("passou de 5 s rodando"), "{nome}: {json}");
        assert!(levou >= Duration::from_secs(5) && levou < Duration::from_secs(15), "{nome}: {levou:?}");
    }
}
