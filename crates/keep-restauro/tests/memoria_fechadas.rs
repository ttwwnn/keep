//! A aba fechada que o keepd ainda segura para o "reabrir" ocupa memória: com a memória apertada, a rodada a encerra
//! antes de hibernar qualquer conversa à vista; com a memória folgada, ela fica para o reabrir.
#![cfg(unix)]

use std::collections::HashSet;
use std::time::Duration;

use keep_proto::{ClientMsg, ServerMsg};
use keep_restauro::adormecer;

const FOLGADA: &str = r#"{"totalMb":8192,"disponivelMb":4000}"#;
const APERTADA: &str = r#"{"totalMb":8192,"disponivelMb":300,"pressao":2}"#;

fn pergunta(sock: &std::path::Path, msg: ClientMsg) -> ServerMsg {
    let mut s = keep_proto::net::connect(sock).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    msg.write(&mut s).unwrap();
    ServerMsg::read(&mut s).unwrap().expect("resposta")
}

fn nova_aba(sock: &std::path::Path) -> u32 {
    match pergunta(sock, ClientMsg::NewTab { workspace: "A".into(), cwd: None, cols: 80, rows: 24, split_of: 0, split_dir: 0 }) {
        ServerMsg::TabCreated { tab } => tab,
        r => panic!("{r:?}"),
    }
}

#[test]
fn com_a_memoria_apertada_as_abas_fechadas_saem_antes_de_qualquer_conversa() {
    let dir = tempfile::tempdir().unwrap();
    let raiz = dir.path().canonicalize().unwrap();
    let leituras = raiz.join("memoria.json");
    let security = raiz.join("security");
    std::fs::write(&security, "#!/bin/sh\nexit 44\n").unwrap();
    std::fs::set_permissions(&security, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    // SAFETY: o único teste deste arquivo; nada mais lê o ambiente ao mesmo tempo.
    unsafe {
        std::env::set_var("KEEP_IA_SECURITY", &security);
        for v in ["KEEP_IA_TOKEN_URL", "KEEP_IA_PERFIL_URL", "KEEP_IA_CLAUDE_URL", "KEEP_IA_CODEX_URL"] {
            std::env::set_var(v, "http://127.0.0.1:9/nada");
        }
        std::env::set_var("KEEP_IA_HOME", raiz.join("casa"));
        std::env::set_var("KEEP_IA_ESTADO", raiz.join("ia"));
        std::env::set_var("KEEP_RESTAURO_ESTADO", raiz.join("restauro"));
        std::env::set_var("KEEP_STATE_DIR", raiz.join("app"));
        std::env::set_var("KEEP_MEMORIA_TESTE", &leituras);
        std::env::set_var("SHELL", "/bin/sh");
    }
    let sock = raiz.join("k.sock");
    let server = std::sync::Arc::new(keepd::Server::bind(&sock).expect("bind"));
    let run = std::sync::Arc::clone(&server);
    std::thread::spawn(move || {
        let _ = run.run();
    });
    unsafe { std::env::set_var("KEEP_SOCKET", &sock) };

    let fica = nova_aba(&sock);
    let fechada = nova_aba(&sock);
    assert_eq!(pergunta(&sock, ClientMsg::CloseLater { workspace: "A".into(), tabs: vec![fechada] }), ServerMsg::Ok);

    // Folgada: a fechada fica para o reabrir.
    std::fs::write(&leituras, FOLGADA).unwrap();
    let r = adormecer::adormecer(&HashSet::new(), false).unwrap();
    assert_eq!(r["memoria"]["fechadasEncerradas"], 0, "{r:#}");
    assert_eq!(pergunta(&sock, ClientMsg::Reopen), ServerMsg::Reopened { workspace: "A".into(), tabs: vec![fechada] });

    // Apertada e, sem ela, folgada: sai a fechada, e mais nada.
    assert_eq!(pergunta(&sock, ClientMsg::CloseLater { workspace: "A".into(), tabs: vec![fechada] }), ServerMsg::Ok);
    let segurada = server.registry().get("A").map(|w| w.tabs().len());
    assert_eq!(segurada, Some(1));
    std::fs::write(&leituras, format!("[{APERTADA},{FOLGADA}]")).unwrap();
    let r = adormecer::adormecer(&HashSet::new(), false).unwrap();
    assert_eq!(r["memoria"]["fechadasEncerradas"], 1, "{r:#}");
    assert!(r["memoria"]["falta"].is_null(), "a memória não aliviou depois da fechada: {r:#}");
    assert!(matches!(pergunta(&sock, ClientMsg::Reopen), ServerMsg::Error(_)), "a fechada ainda volta");
    let lista = match pergunta(&sock, ClientMsg::List) {
        ServerMsg::Workspaces(l) => l,
        r => panic!("{r:?}"),
    };
    let abas: Vec<u32> = lista.iter().find(|w| w.name == "A").unwrap().tabs.iter().map(|t| t.id).collect();
    assert_eq!(abas, vec![fica], "a rodada mexeu na aba à vista");

    // No seco, nada sai.
    let outra = nova_aba(&sock);
    assert_eq!(pergunta(&sock, ClientMsg::CloseLater { workspace: "A".into(), tabs: vec![outra] }), ServerMsg::Ok);
    std::fs::write(&leituras, APERTADA).unwrap();
    let r = adormecer::adormecer(&HashSet::new(), true).unwrap();
    assert_eq!(r["memoria"]["fechadasEncerradas"], 0, "{r:#}");
    assert_eq!(pergunta(&sock, ClientMsg::Reopen), ServerMsg::Reopened { workspace: "A".into(), tabs: vec![outra] });
    let _ = pergunta(&sock, ClientMsg::Kill { workspace: "A".into() });
    std::mem::forget(server);
}
