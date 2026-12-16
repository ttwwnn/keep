//! O adormecer de verdade, num daemon do próprio teste, com a IA falsa do keep-ia (`cargo build -p keep-ia
//! --examples`) como `claude` em quatro abas: só a parada, livre e fora de vista sai da memória; a aba fica
//! no shell, o retrato a leva com a conversa, e o acordar a retoma com as mesmas opções, respondendo a
//! pergunta de confiança na pasta que a conversa retomada faz. Depois de um
//! reinício (outro daemon) ela volta adormecida e acorda do mesmo jeito.
#![cfg(unix)]

mod contas;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use keep_ia::daemon;
use keep_restauro::{adormecer, restaurar, retrato};

fn falsa() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let p = exe.parent()?.parent()?.join("examples").join("ia_falsa");
    p.is_file().then_some(p)
}

fn sobe_daemon(sock: &Path) {
    let server = std::sync::Arc::new(keepd::Server::bind(sock).expect("bind"));
    let run = std::sync::Arc::clone(&server);
    std::thread::spawn(move || {
        let _ = run.run();
    });
    std::mem::forget(server);
}

fn sem_espaco(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

fn tela_tem(ws: &str, tab: u32, texto: &str, segundos: u64) -> bool {
    let alvo = sem_espaco(texto);
    daemon::espera(Duration::from_secs(segundos), Duration::from_millis(100), || {
        daemon::tela(ws, tab).ok().filter(|t| sem_espaco(t).contains(&alvo)).map(|_| ())
    })
    .is_some()
}

fn conversa_da_aba(tab: u32) -> String {
    daemon::espera(Duration::from_secs(10), Duration::from_millis(200), || {
        let (_, ia) = keep_ia::abas::ler().ok()?;
        ia.into_iter().find(|i| i.aba == tab)?.conversa
    })
    .expect("a conversa da aba")
}

/// O Claude da aba sobe na conta.
fn esta_na(aba: u32, conta: &str, quando: &str) {
    let mut visto = None;
    let chegou = daemon::espera(Duration::from_secs(15), Duration::from_millis(200), || {
        visto = keep_ia::abas::ler().ok()?.1.into_iter().find(|i| i.aba == aba)?.atual;
        (visto.as_deref() == Some(conta)).then_some(())
    });
    assert!(chegou.is_some(), "{quando}: a aba está em {visto:?}, e não em {conta}");
}

/// A última fala da conversa fica para trás (a IA falsa não põe hora nas falas: vale o arquivo).
fn envelhece(casa: &Path, conversa: &str) {
    let arq = casa.join(".claude/projects/-falso").join(format!("{conversa}.jsonl"));
    let f = std::fs::OpenOptions::new().append(true).open(&arq).unwrap();
    f.set_modified(SystemTime::now() - Duration::from_secs(2 * 3600)).unwrap();
}

fn situacao<'a>(r: &'a serde_json::Value, aba: u32) -> &'a str {
    let rotulo = format!("A#{aba}");
    r["abas"].as_array().unwrap().iter().find(|a| a["aba"] == rotulo.as_str()).and_then(|a| a["situacao"].as_str()).unwrap_or("(não vista)")
}

#[test]
fn so_a_aba_parada_e_livre_fora_de_vista_adormece_e_volta_ao_ser_mostrada() {
    let Some(falsa) = falsa() else {
        eprintln!("sem a IA falsa (cargo build -p keep-ia --examples): pulado");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let raiz = dir.path().canonicalize().unwrap();
    let (casa, bin, app) = (raiz.join("casa"), raiz.join("bin"), raiz.join("app"));
    for d in [&casa.join(".claude"), &bin, &app] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::copy(&falsa, bin.join("claude")).unwrap();
    // o Chaveiro vazio: nada de login de verdade
    let security = raiz.join("security");
    std::fs::write(&security, "#!/bin/sh\nexit 44\n").unwrap();
    std::fs::set_permissions(&security, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    // SAFETY: o único teste deste arquivo; nada mais lê o ambiente ao mesmo tempo.
    unsafe {
        std::env::set_var("KEEP_IA_SECURITY", &security);
        for v in ["KEEP_IA_TOKEN_URL", "KEEP_IA_PERFIL_URL", "KEEP_IA_CLAUDE_URL", "KEEP_IA_CODEX_URL"] {
            std::env::set_var(v, "http://127.0.0.1:9/nada");
        }
        std::env::set_var("KEEP_IA_HOME", &casa);
        std::env::set_var("KEEP_IA_ESTADO", raiz.join("ia"));
        std::env::set_var("KEEP_RESTAURO_ESTADO", raiz.join("restauro"));
        std::env::set_var("KEEP_STATE_DIR", &app);
        std::env::set_var("KEEP_IA_CLAUDE_BIN", bin.join("claude"));
        std::env::set_var("KEEP_ADORMECER_PARADA_S", "3600");
        // A memória folgada: só a regra das 12 h (aqui, 1 h) decide (a apertada é o teste `memoria`).
        let memoria = raiz.join("memoria.json");
        std::fs::write(&memoria, r#"{"totalMb":16384,"disponivelMb":12000}"#).unwrap();
        std::env::set_var("KEEP_MEMORIA_TESTE", &memoria);
        // A conversa retomada pergunta se confia na pasta, como o Claude 2.1.30x numa pasta nova.
        std::env::set_var("FALSA_CONFIANCA", "1");
        std::env::set_var("SHELL", "/bin/sh");
        for v in ["CLAUDE_SECURESTORAGE_CONFIG_DIR", "CLAUDE_CONFIG_DIR", "KEEP_IA_ESCOLHA", "CLAUDE_KIT_CONTA", "CODEX_HOME"] {
            std::env::remove_var(v);
        }
        std::env::set_var("PS1", "$ ");
    }
    contas::claude("principal", 20.0, 24.0);
    let sock1 = raiz.join("k1.sock");
    sobe_daemon(&sock1);
    unsafe { std::env::set_var("KEEP_SOCKET", &sock1) };

    let claude = format!("{} --effort max", bin.join("claude").display());
    // O título que o Claude dá à aba (OSC 0), posto pelo shell antes da IA falsa, que não diz nenhum.
    // `ambiente`: as variáveis do Claude falso, na frente dele; `linhas`: a altura da aba.
    let abre_alta = |ambiente: &str, linhas: u16| {
        let aba = daemon::nova_aba("A", Some(&raiz.to_string_lossy()), 120, linhas).unwrap();
        assert!(tela_tem("A", aba, "$", 15), "o prompt");
        let linha = format!(r"printf '\033]0;✳ Conversa {aba}\007'; {ambiente}{claude}");
        assert!(keep_ia::trocar::digita("A", aba, &linha, true).unwrap());
        assert!(tela_tem("A", aba, "FALSO claude", 15));
        assert!(tela_tem("A", aba, "Pronto.", 15));
        (aba, conversa_da_aba(aba))
    };
    let abre = |ambiente: &str| abre_alta(ambiente, 30);
    // A parada tem o menu que engole o Enter (o Claude que ainda subia, o Enter colado ao texto): o `/exit` digitado
    // ficaria na caixa, sem sair; o sinal sai sem digitar nada.
    let (parada, id) = abre("FALSA_MENU_ENGOLE=1 ");
    let (vista, id_vista) = abre("");
    let (recente, _) = abre("");
    let (ocupada, id_ocupada) = abre("");
    for c in [&id, &id_vista, &id_ocupada] {
        envelhece(&casa, c);
    }
    assert!(keep_ia::trocar::digita("A", ocupada, "/trabalhar", true).unwrap());
    assert!(tela_tem("A", ocupada, "esc to interrupt", 10));
    let vistas: HashSet<(String, u32)> = [("A".to_string(), vista)].into();
    let nome_no_app = |aba: u32| -> Option<String> {
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(app.join("names.json")).ok()?).ok()?;
        v["tabs"][format!("A\u{1f}{aba}")].as_str().map(str::to_string)
    };

    // ---- no seco, só diz
    let seco = adormecer::adormecer(&vistas, true).unwrap();
    assert!(situacao(&seco, parada).starts_with("adormeceria"), "{seco:#}");
    assert!(!tela_tem("A", parada, "Resume this session", 1), "o seco não sai do Claude");

    // ---- de verdade: só a parada, livre e fora de vista
    let r = adormecer::adormecer(&vistas, false).unwrap();
    assert_eq!(r["adormecidas"], 1, "{r:#}");
    assert_eq!(situacao(&r, vista), "à vista", "{r:#}");
    assert!(situacao(&r, recente).starts_with("parada há 0 min"), "{r:#}");
    assert!(situacao(&r, ocupada).contains("trabalhando"), "{r:#}");
    // O 2.1.337 sai pelo SIGTERM imprimindo as opções com que subiu: `claude --effort max --resume <id>`.
    assert!(tela_tem("A", parada, &format!("claude --effort max --resume {id}"), 10), "saiu pelo sinal");
    assert!(!daemon::tela("A", parada).unwrap_or_default().contains("/exit"), "nada digitado na caixa");
    let l = daemon::listar().unwrap();
    assert!(matches!(keep_ia::tela::programa(&l.aba("A", parada).unwrap().info.command), keep_ia::tela::Programa::Shell(_)));
    let k1 = retrato::keepd_da_lista(&l, &keep_ia::worktrees::ambiente::Ambiente::do_sistema());
    let guardadas = adormecer::do_keepd(&k1);
    assert_eq!(guardadas.len(), 1, "{guardadas:?}");
    assert_eq!((guardadas[0].aba, guardadas[0].ia.conversa.as_str()), (parada, id.as_str()));
    assert_eq!(guardadas[0].ia.parametros, vec!["--effort", "max"]);
    // Sem o Claude a aba perde o título: fica com o da conversa como nome.
    assert_eq!(guardadas[0].nome_posto.as_deref(), Some(format!("Conversa {parada}").as_str()));
    assert_eq!(nome_no_app(parada), Some(format!("Conversa {parada}")));

    // ---- trocar a IA da aba hibernada só muda a escolha guardada: nada sobe na aba (abria uma conversa nova)
    let para = "claude:principal".to_string();
    let tela_antes = daemon::tela("A", parada).unwrap_or_default();
    let pedido = keep_ia::trocar::Pedido {
        ws: "A".into(),
        aba: parada,
        para: para.clone(),
        conta: None,
        cancelar_limite: false,
        parar_fundo: false,
        interromper: false,
        por: "teste".into(),
        reabrir: false,
        escolha_vista: None,
    };
    let feito = keep_ia::trocar::trocar(&pedido).unwrap();
    assert!(feito.starts_with("a aba está hibernada"), "{feito}");
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(daemon::tela("A", parada).unwrap_or_default(), tela_antes, "nada digitado na aba hibernada");
    assert_eq!(adormecer::do_keepd(&k1)[0].ia.para.as_deref(), Some(para.as_str()), "a escolha nova fica para quando a conversa voltar");
    let gpt = keep_ia::trocar::Pedido { para: "gpt:principal".into(), ..pedido };
    assert_eq!(keep_ia::trocar::trocar(&gpt).unwrap_err().motivo, "sem-conta", "o GPT ausente não é uma escolha");

    // ---- o retrato leva a conversa da adormecida
    let foto = retrato::fotografar().unwrap();
    let a = foto.abas.iter().find(|a| a.aba == parada).unwrap();
    assert!(a.adormecida, "{a:?}");
    assert_eq!(a.ia.as_ref().map(|i| i.conversa.as_str()), Some(id.as_str()));

    // ---- outra rodada não a perde
    let _ = adormecer::adormecer(&vistas, false).unwrap();
    assert_eq!(adormecer::do_keepd(&k1).len(), 1);

    // ---- agora: o workspace pedido, sem esperar as 12 h; o que trabalha e o que está à vista ficam
    let r = adormecer::adormecer_agora("B", None, &vistas, false).unwrap();
    assert_eq!(r["adormecidas"], 0, "{r:#}");
    // a aba pedida, não as outras do workspace; sem o filtro da aba a `recente` também sairia
    let r = adormecer::adormecer_agora("A", Some(ocupada), &HashSet::new(), false).unwrap();
    assert_eq!(r["adormecidas"], 0, "{r:#}");
    assert!(situacao(&r, ocupada).contains("trabalhando"), "{r:#}");
    assert_eq!(situacao(&r, recente), "(não vista)", "{r:#}");
    // pedida pela pessoa, a recusa vai em palavras, sem o "parada há…" da rodada; aba sem Claude também diz por quê
    assert!(!situacao(&r, ocupada).contains("parada há"), "{r:#}");
    let r = adormecer::adormecer_agora("A", Some(9999), &vistas, false).unwrap();
    assert_eq!(r["adormecidas"], 0, "{r:#}");
    assert_eq!(situacao(&r, 9999), "o Keep não achou o Claude nesta aba", "{r:#}");
    let r = adormecer::adormecer_agora("A", Some(recente), &vistas, false).unwrap();
    assert_eq!(r["adormecidas"], 1, "{r:#}");
    assert_eq!(adormecer::do_keepd(&k1).len(), 2);
    // pedir de novo a aba que já dorme diz isso, não "não achei o Claude"
    let r = adormecer::adormecer_agora("A", Some(recente), &vistas, false).unwrap();
    assert_eq!(situacao(&r, recente), "a conversa já está hibernada", "{r:#}");
    let ia_recente = adormecer::do_keepd(&k1).into_iter().find(|a| a.aba == recente).unwrap().ia;
    // a lista que o app do Windows pergunta: as duas adormecidas, e só elas
    let mut dormem: Vec<u64> = adormecer::listar().unwrap()["abas"].as_array().unwrap().iter().map(|a| a["aba"].as_u64().unwrap()).collect();
    dormem.sort();
    assert_eq!(dormem, vec![parada as u64, recente as u64]);
    // enquanto acorda ela segue na lista: sem a entrada, com o shell ainda parado, a limpeza das abas a fecharia
    let marcas = raiz.join("restauro/acordadas.json");
    let acordando = std::thread::spawn(move || adormecer::acordar("A", recente).unwrap());
    while !acordando.is_finished() {
        let na_lista = adormecer::do_keepd(&k1).iter().any(|a| a.aba == recente);
        let rodando = daemon::listar().unwrap().aba("A", recente).unwrap().info.busy;
        assert!(na_lista || rodando, "fora da lista com o shell parado");
        // e, com o Claude de volta, já está marcada: a rodada que o pegasse parado desde antes a hibernaria de novo
        let marcada = std::fs::read_to_string(&marcas).unwrap_or_default().contains(&format!("\"aba\": {recente},"));
        assert!(marcada || !rodando, "o Claude de volta sem a marca de acordada");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(acordando.join().unwrap()["acordadas"], 1);
    assert_eq!(adormecer::listar().unwrap()["abas"].as_array().unwrap().len(), 1, "a que acordou sai da lista");
    assert!(tela_tem("A", recente, "Pronto.", 15));
    // a corrida: mostrar a aba enquanto o Claude ainda sai dela (a entrada já gravada, o Claude vivo) não perde a conversa
    adormecer::registrar(&k1, "A", recente, ia_recente, None, false);
    let r = adormecer::acordar("A", recente).unwrap();
    assert_eq!(r["acordadas"], 0, "{r:#}");
    assert!(r["falhas"][0].as_str().unwrap().contains("ainda está saindo"), "{r:#}");
    assert!(adormecer::do_keepd(&k1).iter().any(|a| a.aba == recente), "a entrada volta: a conversa não fica sem dono");
    // e o que a aba faz depois segue valendo: dorme de verdade, sem entrada em dobro, e acorda
    let r = adormecer::adormecer_agora("A", Some(recente), &vistas, false).unwrap();
    assert_eq!(r["adormecidas"], 1, "{r:#}");
    assert_eq!(adormecer::do_keepd(&k1).iter().filter(|a| a.aba == recente).count(), 1);
    assert_eq!(adormecer::acordar("A", recente).unwrap()["acordadas"], 1);
    assert!(tela_tem("A", recente, "Pronto.", 15));
    // sem aba, as livres do workspace; o que trabalha e o que está à vista ficam
    let r = adormecer::adormecer_agora("A", None, &vistas, false).unwrap();
    assert_eq!(r["adormecidas"], 1, "{r:#}");
    assert!(situacao(&r, ocupada).contains("trabalhando"), "{r:#}");
    assert_eq!(situacao(&r, vista), "à vista", "{r:#}");
    assert!(tela_tem("A", recente, "Resume this session", 10), "a recente saiu pelo sinal");
    assert_eq!(adormecer::do_keepd(&k1).len(), 2);
    assert_eq!(adormecer::acordar("A", recente).unwrap()["acordadas"], 1);
    assert!(tela_tem("A", recente, "Pronto.", 15));

    // ---- outra aba mostrada: nada acorda; a dela, acorda com as mesmas opções
    assert_eq!(adormecer::acordar("A", vista).unwrap()["acordadas"], 0);
    let r = adormecer::acordar("A", parada).unwrap();
    assert_eq!(r["acordadas"], 1, "{r:#}");
    assert!(tela_tem("A", parada, &format!(r#""--effort", "max", "--resume", "{id}""#), 15));
    assert!(adormecer::do_keepd(&k1).is_empty());
    assert_eq!(nome_no_app(parada), None, "o nome posto sai: o Claude diz o título de novo");
    assert_eq!(adormecer::acordar("A", parada).unwrap()["acordadas"], 0, "nada em dobro");

    // ---- rascunho de feedback na fila: o Claude pergunta por ele ao sair (enviar ou descartar), e essa escolha é da
    // pessoa. Ela fica no Claude.
    let (com_rascunho, id_rascunho) = abre("");
    envelhece(&casa, &id_rascunho);
    let fila = casa.join(".claude/feedback/drafts");
    std::fs::create_dir_all(&fila).unwrap();
    let rascunho = "10000000-0000-4000-8000-000000000001";
    let grava = |status: &str| {
        let d = serde_json::json!({
            "draft_id": rascunho, "created_at": chrono::Utc::now().to_rfc3339(), "source_session_id": id_rascunho,
            "type": "bug", "title": "x", "details": "y", "status": status
        });
        std::fs::write(fila.join(format!("{rascunho}.json")), d.to_string()).unwrap();
    };
    grava("queued");
    let seco = adormecer::adormecer(&vistas, true).unwrap();
    assert!(situacao(&seco, com_rascunho).contains("mas a conversa tem rascunho de feedback na fila"), "{seco:#}");
    let r = adormecer::adormecer_agora("A", Some(com_rascunho), &vistas, false).unwrap();
    assert_eq!(r["adormecidas"], 0, "{r:#}");
    assert!(situacao(&r, com_rascunho).starts_with("a conversa tem rascunho de feedback na fila"), "{r:#}");
    assert!(!tela_tem("A", com_rascunho, "unsent feedback draft", 1), "nem tentou sair");
    assert!(!adormecer::do_keepd(&k1).iter().any(|a| a.aba == com_rascunho));
    // Enviado (ou descartado), o rascunho sai da fila, e a conversa dorme como as outras.
    grava("submitted");
    let r = adormecer::adormecer_agora("A", Some(com_rascunho), &vistas, false).unwrap();
    assert_eq!(r["adormecidas"], 1, "{r:#}");
    assert!(tela_tem("A", com_rascunho, "Resume this session", 10));

    // ---- a pergunta do rascunho é do `/exit`: o sinal sai sem ela (o 2.1.337 só a faz no `/exit`), e o rascunho que
    // o Keep não vê fica onde estava, sem ninguém o descartar.
    let (saida, _) = abre("FALSA_RASCUNHO_NA_SAIDA=1 ");
    let r = adormecer::adormecer_agora("A", Some(saida), &vistas, false).unwrap();
    assert_eq!(r["adormecidas"], 1, "{r:#}");
    assert!(tela_tem("A", saida, "Resume this session", 10));
    assert!(!tela_tem("A", saida, "Esc to discard and exit", 1), "nenhuma pergunta");
    assert_eq!(adormecer::acordar("A", saida).unwrap()["acordadas"], 1);
    assert!(tela_tem("A", saida, "Pronto.", 15));

    // ---- uma tarefa agendada só da sessão (`CronCreate`): nem a sessão nem o rodapé a mostram, e a saída a mataria.
    // Ela fica, sem nada digitado, até a tarefa sair; e a worktree da dica de retomada (a forma curta do 2.1.337,
    // `-w "X" -r <id>`) vai junto para o acordar. A aba é alta e a conversa curta, como numa aba nova: a dica fica no
    // alto da tela, acima de linhas em branco (com o Claude de verdade numa aba de 40 linhas, ela não era lida).
    let (agendada, _) = abre_alta("FALSA_WORKTREE=caminho-x ", 70);
    assert!(keep_ia::trocar::digita("A", agendada, "/agendar bbbb0001 recorrente", true).unwrap());
    assert!(tela_tem("A", agendada, "Agendado.", 10));
    let r = adormecer::adormecer_agora("A", Some(agendada), &vistas, false).unwrap();
    assert_eq!(r["adormecidas"], 0, "{r:#}");
    assert_eq!(situacao(&r, agendada), "em segundo plano: 1 tarefa agendada", "{r:#}");
    assert!(!daemon::tela("A", agendada).unwrap_or_default().contains("/exit"), "nem tentou sair");
    assert!(!adormecer::do_keepd(&k1).iter().any(|a| a.aba == agendada));
    assert!(keep_ia::trocar::digita("A", agendada, "/desagendar bbbb0001", true).unwrap());
    assert!(tela_tem("A", agendada, "Cancelado.", 10));
    let r = adormecer::adormecer_agora("A", Some(agendada), &vistas, false).unwrap();
    assert_eq!(r["adormecidas"], 1, "{r:#}");
    assert!(tela_tem("A", agendada, "-w \"caminho-x\" -r", 10));
    let guardada = adormecer::do_keepd(&k1).into_iter().find(|a| a.aba == agendada).expect("a agendada dorme");
    assert!(guardada.ia.parametros.windows(2).any(|w| w == ["--worktree", "caminho-x"]), "{:?}", guardada.ia.parametros);
    assert_eq!(adormecer::acordar("A", agendada).unwrap()["acordadas"], 1);
    assert!(tela_tem("A", agendada, r#""--worktree", "caminho-x", "--resume""#, 15), "acorda na worktree");
    for t in [com_rascunho, saida, agendada] {
        daemon::fecha_aba("A", t).unwrap();
    }

    // ---- adormece de novo e o computador reinicia
    assert!(tela_tem("A", parada, "Pronto.", 15));
    for t in [vista, recente, ocupada] {
        daemon::fecha_aba("A", t).unwrap();
    }
    // O nome que a pessoa deu fica, e não é trocado pelo título.
    let nasceu = std::fs::metadata(&sock1).unwrap().created().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
    std::fs::write(
        app.join("names.json"),
        format!(r#"{{"daemonStart":{nasceu},"tabs":{{"A\u001f{parada}":"Meu nome"}},"workspaces":{{}}}}"#),
    )
    .unwrap();
    // Acordada há pouco e sem mensagem desde então: a rodada não a faz dormir de novo antes da mensagem que a acordou
    // (sem isto, a rodada das 12 h hibernava a aba acordada antes de o pedido entrar).
    let r = adormecer::adormecer(&HashSet::new(), false).unwrap();
    assert_eq!(r["adormecidas"], 0, "{r:#}");
    assert!(situacao(&r, parada).starts_with("acordada há ") && situacao(&r, parada).ends_with("min, à espera da mensagem que a acordou"), "{r:#}");
    // Acordada há 2 h (a marca do acordar, para trás), sem mensagem: a parada conta do acordar, e ela dorme.
    let mut m: serde_json::Value = serde_json::from_slice(&std::fs::read(&marcas).unwrap()).unwrap();
    for x in m["abas"].as_array_mut().unwrap() {
        x["em_ms"] = (x["em_ms"].as_u64().unwrap() - 2 * 3600 * 1000).into();
    }
    std::fs::write(&marcas, m.to_string()).unwrap();
    let _ = std::fs::remove_file(raiz.join("restauro/vistas.json"));
    let r = adormecer::adormecer(&HashSet::new(), false).unwrap();
    assert_eq!(r["adormecidas"], 1, "{r:#}");
    assert!(tela_tem("A", parada, "Resume this session", 10));
    assert_eq!(nome_no_app(parada).as_deref(), Some("Meu nome"));
    assert_eq!(adormecer::do_keepd(&k1)[0].nome_posto, None);
    retrato::gravar().unwrap();
    let sock2 = raiz.join("k2.sock");
    sobe_daemon(&sock2);
    unsafe { std::env::set_var("KEEP_SOCKET", &sock2) };
    let f1 = restaurar::restaurar(true, false).unwrap();
    assert_eq!(f1.abas, 1, "{f1:?}");
    let f2 = restaurar::restaurar(false, false).unwrap();
    assert_eq!((f2.conversas, f2.falhas.len()), (0, 0), "volta adormecida: {f2:?}");
    let nova = f1.criadas[0].aba;
    assert!(tela_tem("A", nova, "$", 15));
    assert!(!tela_tem("A", nova, "FALSO claude", 2), "não subiu sozinha");
    assert_eq!(nome_no_app(nova).as_deref(), Some("Meu nome"), "o nome volta com a aba");
    contas::claude("principal", 90.0, 24.0);
    let r = adormecer::acordar("A", nova).unwrap();
    assert_eq!(r["acordadas"], 1, "a conta fixada antes de hibernar segue nela mesmo na reserva: {r:#}");
    assert!(tela_tem("A", nova, &format!(r#""--effort", "max", "--resume", "{id}""#), 15));
    assert_eq!(nome_no_app(nova).as_deref(), Some("Meu nome"), "o nome dado pela pessoa fica ao acordar");

    // ---- presa numa conta desligada, a conversa acorda sozinha na primeira ligada com folga (10/12/2026: o acordar
    // falhava, e a aba ficava parada com cota noutra conta)
    contas::claude("vizinha", 20.0, 24.0);
    let liga = |conta: &str, ligada: bool| {
        for fable in [false, true] {
            keep_ia::contas::desligar(conta, !ligada, fable).unwrap();
        }
    };
    let dorme = |aba: u32, para: &str| {
        assert!(tela_tem("A", aba, "Pronto.", 15));
        assert_eq!(adormecer::adormecer_agora("A", Some(aba), &HashSet::new(), false).unwrap()["adormecidas"], 1);
        let p = keep_ia::trocar::Pedido { ws: "A".into(), aba, para: para.into(), ..Default::default() };
        keep_ia::trocar::trocar(&p).unwrap();
    };
    let acorda_na = |aba: u32, conta: &str, quando: &str| {
        let r = adormecer::acordar("A", aba).unwrap();
        assert_eq!(r["acordadas"], 1, "{quando}: {r:#}");
        esta_na(aba, conta, quando);
    };
    let seguir = keep_ia::abas::SEGUIR_ORDEM;
    dorme(nova, "claude:principal");
    liga("claude:principal", false);
    acorda_na(nova, "claude:vizinha", "a escolhida à mão foi desligada");
    liga("claude:principal", true);
    // ---- no limite (99%: o serviço já recusa), a escolhida à mão espera ele voltar mesmo com a vizinha livre: só a
    // pessoa a move (pedido de 13/12/2026)
    contas::claude("principal", 99.0, 24.0);
    dorme(nova, "claude:principal");
    let r = adormecer::acordar("A", nova).unwrap();
    assert_eq!(r["acordadas"], 0, "a escolhida à mão no limite não vai para a vizinha: {r:#}");
    assert!(r["falhas"][0].as_str().unwrap().contains(keep_ia::uso::AGUARDA_CONTA), "{r:#}");
    contas::claude("principal", 20.0, 24.0);
    acorda_na(nova, "claude:principal", "o limite da escolhida à mão voltou");
    contas::claude("principal", 99.0, 24.0);

    // ---- sem cota em nenhuma ligada (a única em 99%), a conversa espera na fila, e volta sozinha quando houver
    let na_fila = || keep_restauro::fila::listar().unwrap()["fila"].as_array().unwrap().len();
    let volta_com_cota = |aba: u32, quando: &str| {
        let r = keep_restauro::fila::andar();
        assert_eq!(r["espera"], keep_ia::uso::AGUARDA_CONTA, "{quando}: {r:#}");
        contas::claude("principal", 20.0, 24.0);
        let r = keep_restauro::fila::andar();
        assert_eq!(r["abertas"][0]["aba"], aba, "{quando}: {r:#}");
        assert_eq!(na_fila(), 0);
        esta_na(aba, "claude:principal", quando);
    };
    dorme(nova, seguir);
    liga("claude:vizinha", false);
    for _ in 0..2 {
        let r = adormecer::acordar("A", nova).unwrap();
        assert_eq!(r["acordadas"], 0, "{r:#}");
        assert!(r["falhas"][0].as_str().unwrap().contains(keep_ia::uso::AGUARDA_CONTA), "{r:#}");
        assert_eq!(keep_restauro::fila::andar()["espera"], keep_ia::uso::AGUARDA_CONTA);
        assert_eq!(na_fila(), 1, "uma vez só, por mais que o app a mostre");
    }
    volta_com_cota(nova, "a que o app mostrou sem cota");
    // O mesmo com a que estava viva no reinício.
    assert!(tela_tem("A", nova, "Pronto.", 15));
    retrato::gravar().unwrap();
    daemon::fecha_aba("A", nova).unwrap();
    assert!(daemon::espera(Duration::from_secs(10), Duration::from_millis(200), || keep_ia::sessoes::sessao_viva(&id).is_none().then_some(())).is_some());
    let sock3 = raiz.join("k3.sock");
    sobe_daemon(&sock3);
    unsafe { std::env::set_var("KEEP_SOCKET", &sock3) };
    contas::claude("principal", 99.0, 24.0);
    let f = restaurar::restaurar(false, false).unwrap();
    assert_eq!((f.abas, f.conversas, f.falhas.len()), (1, 0, 0), "{f:?}");
    let nova = f.criadas[0].aba;
    volta_com_cota(nova, "a restaurada sem cota");
    assert!(tela_tem("A", nova, "Pronto.", 15));

    let keep = std::env::current_exe().unwrap().parent().unwrap().parent().unwrap().join("keep");
    if keep.is_file() {
        // O executável de verdade do launcher, quando a suíte roda com o keep também compilado.
        let codex = bin.join("codex");
        std::fs::copy(&falsa, &codex).unwrap();
        unsafe {
            std::env::set_var("KEEP_IA_KEEP_BIN", keep);
            std::env::set_var("KEEP_IA_CODEX_BIN", codex);
        }
        assert_eq!(adormecer::adormecer_agora("A", Some(nova), &HashSet::new(), false).unwrap()["adormecidas"], 1);
        keep_ia::trocar::trocar(&keep_ia::trocar::Pedido {
            ws: "A".into(), aba: nova, para: keep_ia::abas::SEGUIR_ORDEM.into(), ..Default::default()
        }).unwrap();
        contas::gpt();
        keep_ia::contas::desligar("gpt:principal", true, false).unwrap();
        // Cheia: só na reserva de ritmo, a conversa voltaria nela (09/12/2026).
        contas::claude("principal", 99.0, 24.0);
        let espera = adormecer::acordar("A", nova).unwrap();
        assert_eq!(espera["acordadas"], 0, "{espera:#}");
        assert!(espera["falhas"][0].as_str().unwrap().contains(keep_ia::uso::AGUARDA_CONTA), "{espera:#}");
        keep_ia::contas::desligar("gpt:principal", false, false).unwrap();
        let volta = adormecer::acordar("A", nova).unwrap();
        assert_eq!(volta["acordadas"], 1, "{volta:#}");
        assert!(tela_tem("A", nova, "FALSO codex args=[\"Continue a tarefa desta aba a partir do contexto local em:", 15));
        assert!(keep_ia::sessoes::transcrito_claude(&id).is_some(), "o Claude conserva seu histórico");
        let chave = keep_ia::historico::chave(&daemon::listar().unwrap(), "A", nova);
        assert_eq!(keep_ia::historico::le(&chave).claude.as_deref(), Some(id.as_str()), "a troca de volta pode retomar o Claude");
    }
}
