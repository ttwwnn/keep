//! O Keep fecha sozinho a aba que terminou sem pendência (pedido de 10/12/2026), num daemon do próprio teste, com a
//! IA falsa do keep-ia (`cargo build -p keep-ia --examples`) como `claude` e um Jev falso na porta local: o relatório
//! sem pendência fecha (pelo fechamento que o ⇧⌘T desfaz: o Claude segue vivo no keepd), vira novidade na aba geral e
//! linha no registro, e não volta como aviso; o shell comum parado também fecha; com pendência, com o Jev em dúvida,
//! com um comando em segundo plano, no shell com um comando rodando, no workspace de fora, na aba geral e com a chave
//! do rodapé desligada, fica aberta.
#![cfg(unix)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use keep_ia::daemon;
use keep_restauro::{geral, nova};

fn falsa() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let p = exe.parent()?.parent()?.join("examples").join("ia_falsa");
    p.is_file().then_some(p)
}

fn sobe_daemon(sock: &Path) {
    let server = Arc::new(keepd::Server::bind(sock).expect("bind"));
    let run = Arc::clone(&server);
    std::thread::spawn(move || {
        let _ = run.run();
    });
    std::mem::forget(server);
}

fn tela_tem(ws: &str, tab: u32, texto: &str, segundos: u64) -> bool {
    let sem_espaco = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    let alvo = sem_espaco(texto);
    daemon::espera(Duration::from_secs(segundos), Duration::from_millis(100), || {
        daemon::tela(ws, tab).ok().filter(|t| sem_espaco(t).contains(&alvo)).map(|_| ())
    })
    .is_some()
}

/// O Jev falso: a rota das decisões do OpenRouter, que responde pelo relatório que recebe. "PENDENTE" no relatório:
/// há pendência; "DUVIDA": o Jev sem certeza; o resto: nada pendente. Guarda cada corpo recebido.
fn sobe_jev() -> (String, Arc<Mutex<Vec<String>>>) {
    let escuta = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://127.0.0.1:{}/api/alpha/decisions", escuta.local_addr().unwrap().port());
    let corpos = Arc::new(Mutex::new(Vec::new()));
    let guardados = Arc::clone(&corpos);
    std::thread::spawn(move || {
        for conexao in escuta.incoming().flatten() {
            let mut leitor = BufReader::new(conexao.try_clone().unwrap());
            let mut tamanho = 0;
            loop {
                let mut linha = String::new();
                if leitor.read_line(&mut linha).unwrap_or(0) == 0 || linha == "\r\n" {
                    break;
                }
                if let Some(v) = linha.to_ascii_lowercase().strip_prefix("content-length:") {
                    tamanho = v.trim().parse().unwrap_or(0);
                }
            }
            let mut corpo = vec![0; tamanho];
            let _ = leitor.read_exact(&mut corpo);
            let corpo = String::from_utf8_lossy(&corpo).into_owned();
            let (sim, escolha, certeza) = if corpo.contains("PENDENTE") {
                (0.93, "terceiros", 0.9)
            } else if corpo.contains("DUVIDA") {
                (0.45, "resolvida", 0.2)
            } else {
                (0.03, "resolvida", 0.95)
            };
            guardados.lock().unwrap().push(corpo);
            let resposta = serde_json::json!({
                "id": "gen-teste",
                "model": "typesafe/jev-1.13",
                "answers": {
                    "pendencia": { "type": "noul", "noul": sim },
                    "situacao": { "type": "choice", "choice": escolha, "confidence": certeza, "probabilities": { escolha: certeza } },
                },
                "usage": { "input_tokens": 400, "output_tokens": 0, "cost": 0.0000168 },
            })
            .to_string();
            let mut saida = conexao;
            let _ = write!(
                saida,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resposta}",
                resposta.len()
            );
        }
    });
    (url, corpos)
}

fn aberta(ws: &str, aba: u32) -> bool {
    daemon::listar().unwrap().aba(ws, aba).is_some()
}

/// Uma aba aberta como a aba geral abre (`keep nova`), com o Claude falso, e um pedido que ele responde.
fn trabalho(ws: &str, pasta: &Path, nome: &str) -> u32 {
    let p = nova::Pedido {
        workspace: Some(ws.into()),
        pasta: pasta.to_path_buf(),
        conteudo: nova::Conteudo::Argumentos(Vec::new()),
        nome: Some(nome.into()),
        sem_enter: false,
        para: None,
    };
    let (_, aba, _) = nova::abrir(&p).unwrap();
    assert!(tela_tem(ws, aba, "Pronto.", 15), "{nome}");
    aba
}

fn pede(ws: &str, aba: u32, pedido: &str) {
    assert!(keep_ia::trocar::digita(ws, aba, pedido, true).unwrap());
    assert!(tela_tem(ws, aba, &format!("Feito: {pedido}"), 10), "{pedido}");
}

fn pid_do_claude(ws: &str, aba: u32) -> u32 {
    keep_ia::abas::ler().unwrap().1.into_iter().find(|i| i.workspace == ws && i.aba == aba).expect("o Claude da aba").pid
}

fn vivo(pid: u32) -> bool {
    unsafe { libc::kill(pid as i32, 0) == 0 }
}

#[test]
fn a_aba_que_terminou_sem_pendencia_fecha_sozinha_e_as_outras_ficam() {
    let Some(falsa) = falsa() else {
        eprintln!("sem a IA falsa (cargo build -p keep-ia --examples): pulado");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let raiz = dir.path().canonicalize().unwrap();
    let (casa, bin, app, restauro, ia) = (raiz.join("casa"), raiz.join("bin"), raiz.join("app"), raiz.join("restauro"), raiz.join("ia"));
    for d in [&casa.join(".claude"), &bin, &app, &ia] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::copy(&falsa, bin.join("claude")).unwrap();
    // O `security` de mentira: só a chave do Jev existe nele.
    let security = raiz.join("security");
    std::fs::write(&security, "#!/bin/sh\ncase \"$*\" in *openrouter-api-key*) echo sk-or-v1-chave-de-teste-0000000000000000; exit 0;; esac\nexit 44\n").unwrap();
    std::fs::set_permissions(&security, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let (jev, corpos) = sobe_jev();
    // SAFETY: o único teste deste arquivo; nada mais lê o ambiente ao mesmo tempo.
    unsafe {
        std::env::set_var("KEEP_IA_SECURITY", &security);
        std::env::set_var("OPENROUTER_API_KEY", "sk-or-v1-chave-de-teste-0000000000000000");
        for v in ["KEEP_IA_TOKEN_URL", "KEEP_IA_PERFIL_URL", "KEEP_IA_CLAUDE_URL", "KEEP_IA_CODEX_URL", "KEEP_IA_OPENROUTER_URL"] {
            std::env::set_var(v, "http://127.0.0.1:9/nada");
        }
        std::env::set_var("KEEP_IA_JEV_URL", &jev);
        std::env::set_var("KEEP_IA_HOME", &casa);
        std::env::set_var("KEEP_IA_ESTADO", &ia);
        std::env::set_var("KEEP_RESTAURO_ESTADO", &restauro);
        std::env::set_var("KEEP_STATE_DIR", &app);
        std::env::set_var("KEEP_IA_CLAUDE_BIN", bin.join("claude"));
        let memoria = raiz.join("memoria.json");
        std::fs::write(&memoria, r#"{"totalMb":16384,"disponivelMb":12000}"#).unwrap();
        std::env::set_var("KEEP_MEMORIA_TESTE", &memoria);
        // Sem as esperas: a aba geral abre já, o fim vai a ela já e a aba que terminou pode fechar já.
        std::env::set_var("KEEP_GERAL_IDADE_S", "0");
        std::env::set_var("KEEP_GERAL_QUIETO_S", "0");
        std::env::set_var("KEEP_GERAL_FECHAR_S", "0");
        std::env::set_var("KEEP_CONTINUAR_OCIOSO_S", "999");
        std::env::set_var("SHELL", "/bin/sh");
        for v in ["CLAUDE_SECURESTORAGE_CONFIG_DIR", "CLAUDE_CONFIG_DIR", "KEEP_IA_ESCOLHA", "CLAUDE_KIT_CONTA", "CODEX_HOME"] {
            std::env::remove_var(v);
        }
        std::env::set_var("PS1", "$ ");
        std::env::set_var("PATH", format!("{}:/usr/bin:/bin", bin.display()));
    }
    let sock = raiz.join("k.sock");
    sobe_daemon(&sock);
    unsafe { std::env::set_var("KEEP_SOCKET", &sock) };

    // O workspace de fora (no app, «Projeto Fora») e a aba de fora pelo nome, como a pessoa os deixa na casa dela.
    std::fs::write(app.join("names.json"), r#"{"workspaces":{"F":"Projeto Fora"}}"#).unwrap();
    std::fs::write(
        ia.join("fechar-abas.json"),
        r#"{"workspaces_fora":["Projeto Fora"],"abas_fora":["atendente"]}"#,
    )
    .unwrap();

    // ---- a aba geral de cada workspace
    for ws in ["A", "F"] {
        let a = daemon::nova_aba(ws, Some(&raiz.to_string_lossy()), 480, 30).unwrap();
        assert!(tela_tem(ws, a, "$", 15));
        assert!(keep_ia::trocar::digita(ws, a, "claude", true).unwrap());
        assert!(tela_tem(ws, a, "Pronto.", 15));
    }
    let r = geral::rodada(false).unwrap();
    let geral_de = |ws: &str| -> u32 {
        r["gerais"].as_array().unwrap().iter().find(|g| g["workspace"] == ws).expect("a aba geral")["aba"].as_u64().unwrap() as u32
    };
    let (g, gf) = (geral_de("A"), geral_de("F"));
    assert!(tela_tem("A", g, "Pronto.", 15) && tela_tem("F", gf, "Pronto.", 15));
    let _ = geral::rodada(false).unwrap();
    let conversa_g = keep_ia::abas::ler().unwrap().1.into_iter().find(|i| i.workspace == "A" && i.aba == g).unwrap().conversa.unwrap();

    // ---- as abas abertas depois dela, cada uma com o seu relatório final
    let resolvida = trabalho("A", &casa, "Relatório");
    let pendente = trabalho("A", &casa, "Deploy");
    let duvida = trabalho("A", &casa, "Talvez");
    let fundo = trabalho("A", &casa, "Com fundo");
    let atendente = trabalho("A", &casa, "Atendente");
    // Um shell comum parado e outro com um comando rodando.
    let shell = daemon::nova_aba("A", Some(&raiz.to_string_lossy()), 120, 30).unwrap();
    let rodando = daemon::nova_aba("A", Some(&raiz.to_string_lossy()), 120, 30).unwrap();
    assert!(tela_tem("A", shell, "$", 15) && tela_tem("A", rodando, "$", 15));
    // Um workspace só com um shell parado (o Pai restaurado sem conversa, 11/12/2026): a última aba dele fica.
    let sozinho = daemon::nova_aba("S", Some(&raiz.to_string_lossy()), 120, 30).unwrap();
    assert!(tela_tem("S", sozinho, "$", 15));
    assert!(keep_ia::trocar::digita("A", rodando, "sleep 600", true).unwrap());
    let ocupado = || daemon::listar().ok()?.aba("A", rodando).filter(|a| a.info.busy).map(|_| ());
    assert!(daemon::espera(Duration::from_secs(10), Duration::from_millis(100), ocupado).is_some(), "o sleep roda");
    let fora = trabalho("F", &casa, "No workspace de fora");
    let _ = geral::rodada(false).unwrap();
    pede("A", resolvida, "faca o relatorio");
    pede("A", pendente, "PENDENTE espere o merge");
    pede("A", duvida, "DUVIDA talvez falte algo");
    pede("F", fora, "relatorio do outro workspace");
    pede("A", atendente, "mensagem do atendente");
    // Um comando em segundo plano, que a saída do Claude pararia: a sessão segue ociosa.
    pede("A", fundo, "suba o servidor");
    assert!(keep_ia::trocar::digita("A", fundo, "/tarefa", true).unwrap());
    assert!(tela_tem("A", fundo, "Comando em segundo plano.", 10));
    let pid_resolvida = pid_do_claude("A", resolvida);
    std::thread::sleep(Duration::from_millis(300));

    let r = geral::rodada(false).unwrap();

    // ---- terminou sem pendência: fechou, pelo fechamento que o ⇧⌘T desfaz
    assert!(!aberta("A", resolvida), "a aba resolvida fechou sozinha: {r:#}");
    assert!(vivo(pid_resolvida), "o keepd segura a aba fechada (o ⇧⌘T a traz de volta): o Claude dela segue vivo");
    let pedidos = corpos.lock().unwrap().clone();
    let ao_jev = pedidos.iter().find(|c| c.contains("faca o relatorio")).expect("o relatório foi ao Jev");
    assert!(ao_jev.contains("typesafe/jev-1.13") && ao_jev.contains("\"zdr\":true"), "o modelo e a retenção zero: {ao_jev}");
    let livro = std::fs::read_to_string(casa.join(".claude/jev/chamadas.jsonl")).unwrap_or_default();
    assert!(livro.contains("\"custo_usd\"") && !livro.contains("chave-de-teste"), "o custo no livro do rodapé, sem a chave: {livro}");
    let ctx = keep_ia::geral::contexto("A", &conversa_g, false).expect("a aba geral recebe a novidade");
    assert!(ctx.contains(&format!("aba {resolvida} «Relatório»")) && ctx.contains("fechou sozinha"), "{ctx}");
    let registro = std::fs::read_to_string(restauro.join("geral.log")).unwrap();
    assert!(registro.contains(&format!("A: fechei a aba {resolvida} por ter terminado sem pendência")), "{registro}");
    // e não volta como aviso: só as que ficaram vão à aba geral conferir
    let avisadas: Vec<u64> = r["avisadas"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|a| a["workspace"] == "A")
        .flat_map(|a| a["abas"].as_array().unwrap().iter().filter_map(|n| n.as_u64()).collect::<Vec<_>>())
        .collect();
    assert!(!avisadas.contains(&(resolvida as u64)), "a fechada não vai à aba geral como «terminou»: {r:#}");

    // ---- com pendência e com o Jev em dúvida: ficam, e o aviso de hoje vai à aba geral
    assert!(aberta("A", pendente) && aberta("A", duvida), "{r:#}");
    assert!(avisadas.contains(&(pendente as u64)) && avisadas.contains(&(duvida as u64)), "o aviso de hoje: {r:#}");
    assert!(tela_tem("A", g, "terminou (confira e feche se resolvida)", 10));

    // ---- a aba que atende o dia todo, pelo nome: fica, não vai ao Jev nem à aba geral, e a resposta segue nas novidades
    assert!(aberta("A", atendente), "a aba de fora: {r:#}");
    assert!(!avisadas.contains(&(atendente as u64)), "a resposta dela não é um fim a conferir: {r:#}");
    assert!(!corpos.lock().unwrap().iter().any(|c| c.contains("mensagem do atendente")), "a aba de fora nem vai ao Jev");
    assert!(ctx.contains(&format!("aba {atendente} «Atendente»")), "{ctx}");

    // ---- o shell parado fecha; o que roda um comando, não
    assert!(!aberta("A", shell), "o shell comum parado fecha sozinho: {r:#}");
    assert!(aberta("A", rodando), "o shell com um comando rodando fica: {r:#}");
    assert!(registro.contains(&format!("A: fechei a aba {shell}, um shell sem nada rodando")), "{registro}");
    assert!(aberta("S", sozinho), "a última aba de um workspace nunca fecha sozinha: o workspace iria junto: {r:#}");

    // ---- com comando em segundo plano, o workspace de fora e a aba geral: ficam
    assert!(aberta("A", fundo), "o comando em segundo plano segura a aba: {r:#}");
    assert!(aberta("F", fora), "o workspace de fora: {r:#}");
    assert!(aberta("A", g) && aberta("F", gf), "a aba geral nunca");
    assert!(!corpos.lock().unwrap().iter().any(|c| c.contains("relatorio do outro workspace")),
        "o que é de fora nem vai ao Jev");

    // ---- a mesma resposta não volta ao Jev
    let antes = corpos.lock().unwrap().len();
    let _ = geral::rodada(false).unwrap();
    assert_eq!(corpos.lock().unwrap().len(), antes, "cada relatório vai ao Jev uma vez");

    // ---- com a chave do rodapé desligada, nada fecha; religada, a resolvida fecha
    keep_ia::automacao::ligar_fechar_abas(false).unwrap();
    assert_eq!(keep_ia::automacao::estado()["fechar-abas"], serde_json::json!({ "instalado": true, "ligado": false }));
    let outra = trabalho("A", &casa, "Outra");
    let _ = geral::rodada(false).unwrap();
    pede("A", outra, "outra entrega pronta");
    std::thread::sleep(Duration::from_millis(300));
    let _ = geral::rodada(false).unwrap();
    assert!(aberta("A", outra), "desligado, não fecha");
    keep_ia::automacao::ligar_fechar_abas(true).unwrap();
    pede("A", outra, "mais uma entrega pronta");
    std::thread::sleep(Duration::from_millis(300));
    let r = geral::rodada(false).unwrap();
    assert!(!aberta("A", outra), "religado, fecha: {r:#}");
    assert!(keep_ia::automacao::estado()["fechar-abas"]["ligado"] == true);

    let _ = daemon::encerra_fechadas();
}
