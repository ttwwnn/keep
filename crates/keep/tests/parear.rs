use std::process::Command;

#[test]
fn uma_aba_ou_o_claude_nao_autorizam_pareamento() {
    for origin in ["KEEP_WORKSPACE", "CLAUDECODE"] {
        for args in [&["parear", "--porta", "0"][..], &["parear", "--pela-janela", "--porta", "0"], &["aceitar-aparelho"]] {
            let result = Command::new(env!("CARGO_BIN_EXE_keep"))
                .arg("host")
                .args(args)
                .env_remove("KEEP_WORKSPACE")
                .env_remove("CLAUDECODE")
                .env(origin, "teste")
                .output()
                .unwrap();
            assert_eq!(result.status.code(), Some(2));
            assert!(result.stdout.is_empty());
            assert!(String::from_utf8_lossy(&result.stderr).contains("não de uma aba nem de uma IA"));
        }
    }
}

#[cfg(unix)]
#[test]
fn fechar_a_janela_recolhe_a_chave_temporaria() {
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;

    let dir = std::env::temp_dir().join(format!("keep-parear-janela-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let host = dir.join("host");
    assert!(Command::new("ssh-keygen").args(["-qt", "ed25519", "-N", "", "-f"]).arg(&host).status().unwrap().success());
    let keys = dir.join("authorized_keys");
    std::fs::write(&keys, "# chave de teste\n").unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_keep"))
        .args(["host", "parear", "--pela-janela", "--endereco", "127.0.0.1", "--nome", "teste", "--porta"])
        .arg(listener.local_addr().unwrap().port().to_string())
        .arg("--chave-do-host")
        .arg(host.with_extension("pub"))
        .arg("--chaves")
        .arg(&keys)
        .env("XDG_CONFIG_HOME", &dir)
        .env_remove("KEEP_WORKSPACE")
        .env_remove("CLAUDECODE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    output.read_line(&mut line).unwrap();
    let reply = serde_json::from_str::<serde_json::Value>(&line).unwrap();
    assert!(reply["codigo"].as_str().is_some_and(|code| code.starts_with("keep-parear:")));
    assert!(reply["impressao"].as_str().is_some_and(|value| value.starts_with("SHA256:")));
    assert!(reply["vence"].is_u64());
    assert!(std::fs::read_to_string(&keys).unwrap().contains("keep-parear-"));

    drop(child.stdin.take());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let result = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if std::time::Instant::now() >= deadline {
            child.kill().unwrap();
            break child.wait().unwrap();
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    let cleaned = std::fs::read_to_string(&keys).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    assert_eq!(result.code(), Some(1));
    assert!(std::time::Instant::now() < deadline, "a chave ficou disponível depois de fechar a janela");
    assert_eq!(cleaned, "# chave de teste\n");
}
