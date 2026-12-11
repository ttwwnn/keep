//! O Remote Control num daemon do próprio teste, com a IA falsa do keep-ia (`cargo build -p keep-ia --examples`) como
//! `claude`, que o liga e religa como o Claude Code 2.1.339 (`rc=ligado` na linha da subida). Com a preferência de
//! ligá-lo em toda conversa no `settings.json`, como neste Mac até 07/12/2026: todo Claude que o Keep sobe vem sem ele
//! (a aba nova, a troca que reabre, a aba que acorda, o `claude` digitado numa aba), o `/remote-control` digitado o
//! liga, a troca a quente não o tira, e a conversa que o Keep reabre volta sem a ponte que tinha. Uma conta que nunca o
//! abre: o Claude que sobe nela leva a trava na linha; o que subiu noutra conta só entra nela reaberto, na mesma
//! conversa, com a aba parada; a aba hibernada acorda com a trava; e a conversa parada no limite segue para o `keep
//! continuar` depois de reaberta, como seguiria na troca a quente.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::time::Duration;

use keep_ia::trocar::{Pedido, trocar};
use keep_ia::{daemon, quente, remote_control};
use keep_restauro::{adormecer, continuar};

/// O `--settings` que o Keep põe: o Remote Control desligado na subida, e na conta protegida também a trava.
const SEM_RC: &str = r#""--settings", "{\"remoteControlAtStartup\":false}""#;
const TRAVA: &str = r#""--settings", "{\"disableRemoteControl\":true,\"remoteControlAtStartup\":false}""#;

fn do_lado(nome: &str) -> Option<PathBuf> {
    let p = std::env::current_exe().ok()?.parent()?.parent()?.join(nome);
    p.is_file().then_some(p)
}

fn falsa() -> Option<PathBuf> {
    do_lado("examples/ia_falsa")
}

fn sem_espaco(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

fn tela_tem(tab: u32, texto: &str, segundos: u64) -> bool {
    let alvo = sem_espaco(texto);
    daemon::espera(Duration::from_secs(segundos), Duration::from_millis(100), || {
        daemon::tela("A", tab).ok().filter(|t| sem_espaco(t).contains(&alvo)).map(|_| ())
    })
    .is_some()
}

/// A linha com que o Claude falso da aba subiu por último ("FALSO claude args=[…] escolha=…").
fn ultima_subida(tab: u32) -> String {
    let t = sem_espaco(&daemon::tela("A", tab).unwrap_or_default());
    t.rsplit("FALSOclaude").next().unwrap_or_default().split("●").next().unwrap_or_default().to_string()
}

fn subidas(tab: u32) -> usize {
    sem_espaco(&daemon::tela("A", tab).unwrap_or_default()).matches("FALSOclaude").count()
}

/// A conversa da aba e a conta em que o armazém dela está.
fn aba(tab: u32) -> (String, String) {
    daemon::espera(Duration::from_secs(10), Duration::from_millis(200), || {
        let (_, ia) = keep_ia::abas::ler().ok()?;
        let i = ia.into_iter().find(|i| i.aba == tab)?;
        let conta = quente::registro_do_processo(i.pid)?.1.conta;
        Some((i.conversa?, conta))
    })
    .expect("a conversa e o armazém da aba")
}

fn pede(tab: u32, para: &str) -> Result<String, keep_ia::trocar::Recusa> {
    trocar(&Pedido { ws: "A".into(), aba: tab, para: para.into(), por: "teste".into(), ..Default::default() })
}

/// A última ponte do Remote Control gravada no transcrito da conversa: o id dela ("" depois de desfeita).
fn ponte(casa: &Path, id: &str) -> Option<String> {
    let t = std::fs::read_to_string(casa.join(".claude/projects/-falso").join(format!("{id}.jsonl"))).unwrap_or_default();
    t.lines()
        .rev()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .find(|v| v["type"] == "bridge-session")
        .and_then(|v| v["bridgeSessionId"].as_str().map(str::to_string))
}

/// O `/remote-control` digitado na conversa da aba: liga a ponte, como o de verdade.
fn liga_o_rc(tab: u32, casa: &Path) {
    digita(tab, "/remote-control");
    assert!(tela_tem(tab, "/remote-control is active", 10), "o comando da pessoa liga");
    let (id, _) = aba(tab);
    assert!(ponte(casa, &id).is_some_and(|p| !p.is_empty()), "a ponte gravada");
}

fn digita(tab: u32, texto: &str) {
    assert!(keep_ia::trocar::digita("A", tab, texto, true).unwrap(), "{texto}");
}

/// Uma conta com login próprio: o dono dela vem do `keep.json` (o servidor de perfil não responde).
fn conta(casa: &Path, apelido: &str, uuid: &str, token: &str) {
    let pasta = casa.join(".claude/contas/fixas").join(format!("k-{apelido}"));
    std::fs::create_dir_all(&pasta).unwrap();
    let vence = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64 + 3_600_000 * 5;
    let login = serde_json::json!({"claudeAiOauth": {"accessToken": token, "refreshToken": "r", "expiresAt": vence,
        "subscriptionType": "max", "scopes": ["user:inference"]}});
    std::fs::write(pasta.join(".credentials.json"), login.to_string()).unwrap();
    let meta = serde_json::json!({"versao": 1, "apelido": apelido, "email": format!("{apelido}@x.com"), "uuid": uuid, "criadaEm": 1});
    std::fs::write(pasta.join("keep.json"), meta.to_string()).unwrap();
}

#[test]
fn a_conta_sem_remote_control_nunca_recebe_um_claude_sem_a_trava() {
    let Some(falsa) = falsa() else {
        eprintln!("sem a IA falsa (cargo build -p keep-ia --examples): pulado");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let raiz = dir.path().canonicalize().unwrap();
    let (casa, bin) = (raiz.join("casa"), raiz.join("bin"));
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::copy(&falsa, bin.join("claude")).unwrap();
    conta(&casa, "ana", "u-1", "G");
    conta(&casa, "bia", "u-2", "F");
    std::fs::write(casa.join(".claude/contas/.ordem"), "claude:ana\nclaude:bia\n").unwrap();
    // A preferência de abrir o Remote Control em toda conversa ("Enable Remote Control for all sessions"), ligada.
    std::fs::write(casa.join(".claude/settings.json"), r#"{"remoteControlAtStartup":true}"#).unwrap();
    // SAFETY: o único teste deste arquivo; nada mais lê o ambiente ao mesmo tempo.
    unsafe {
        std::env::set_var("KEEP_IA_TESTE_ARMAZEM", "arquivo");
        std::env::set_var("KEEP_IA_SECURITY", "/nao/existe");
        for v in ["KEEP_IA_TOKEN_URL", "KEEP_IA_PERFIL_URL", "KEEP_IA_CLAUDE_URL", "KEEP_IA_CODEX_URL"] {
            std::env::set_var(v, "http://127.0.0.1:9/nada");
        }
        std::env::set_var("KEEP_IA_HOME", &casa);
        std::env::set_var("KEEP_IA_ESTADO", raiz.join("ia"));
        std::env::set_var("KEEP_RESTAURO_ESTADO", raiz.join("restauro"));
        std::env::set_var("KEEP_STATE_DIR", raiz.join("app"));
        std::env::set_var("KEEP_IA_CLAUDE_BIN", bin.join("claude"));
        let memoria = raiz.join("memoria.json");
        std::fs::write(&memoria, r#"{"totalMb":16384,"disponivelMb":12000}"#).unwrap();
        std::env::set_var("KEEP_MEMORIA_TESTE", &memoria);
        std::env::set_var("SHELL", "/bin/sh");
        std::env::set_var("PS1", "$ ");
        for v in ["CLAUDE_SECURESTORAGE_CONFIG_DIR", "CLAUDE_CONFIG_DIR", "KEEP_IA_ESCOLHA", "CLAUDE_KIT_CONTA", "CODEX_HOME"] {
            std::env::remove_var(v);
        }
    }
    let sock = raiz.join("k.sock");
    let server = std::sync::Arc::new(keepd::Server::bind(&sock).expect("bind"));
    let run = std::sync::Arc::clone(&server);
    std::thread::spawn(move || {
        let _ = run.run();
    });
    std::mem::forget(server);
    unsafe { std::env::set_var("KEEP_SOCKET", &sock) };
    // Toda aba nova sobe sem o Remote Control, com a preferência ligada.
    let abre = |para: &str| {
        let t = daemon::nova_aba("A", Some(&raiz.to_string_lossy()), 160, 48).unwrap();
        assert!(tela_tem(t, "$", 15), "o prompt");
        pede(t, para).unwrap();
        assert!(tela_tem(t, "Pronto.", 15));
        assert!(ultima_subida(t).contains("rc=desligado"), "{}", ultima_subida(t));
        t
    };

    // ---- sem lista: sobe sem o Remote Control nem a trava, o comando da pessoa o liga e a troca a quente não o tira
    let t = abre("claude:ana");
    let s = ultima_subida(t);
    assert!(s.contains(&sem_espaco(&format!("args=[{SEM_RC}]"))), "{s}");
    let (id, c) = aba(t);
    assert_eq!(c, "claude:ana");
    liga_o_rc(t, &casa);
    assert!(pede(t, "claude:bia").unwrap().contains("sem sair do Claude"));
    assert!(pede(t, "claude:ana").unwrap().contains("sem sair do Claude"));
    assert_eq!(subidas(t), 1, "o Claude com o Remote Control segue o mesmo");
    assert!(ponte(&casa, &id).is_some_and(|p| !p.is_empty()));

    // ---- a bia protegida: quem subiu na ana, sem a trava, não entra nela com a aba ocupada
    remote_control::mudar("claude:bia", true).unwrap();
    digita(t, "/trabalhar");
    assert!(tela_tem(t, "esc to interrupt", 10));
    assert_eq!(pede(t, "claude:bia").unwrap_err().motivo, "ocupada", "num turno");
    assert_eq!(aba(t), (id.clone(), "claude:ana".into()), "fica na conta em que está");
    keep_ia::trocar::tecla("A", t, b"\x1b").unwrap();
    assert!(tela_tem(t, "Interrompido", 10));
    digita(t, "/fundo");
    assert!(tela_tem(t, "1 shell", 10));
    assert_eq!(pede(t, "claude:bia").unwrap_err().motivo, "ocupada", "com trabalho em segundo plano");
    assert_eq!(aba(t).1, "claude:ana");
    // O shell de segundo plano acabou (a IA falsa volta a ociosa ao sair de um turno).
    digita(t, "/limpar");
    digita(t, "/trabalhar");
    assert!(tela_tem(t, "esc to interrupt", 10));
    keep_ia::trocar::tecla("A", t, b"\x1b").unwrap();
    assert!(tela_tem(t, "Interrompido", 10));
    digita(t, "/limpar");
    digita(t, "segue");
    assert!(tela_tem(t, "Feito: segue, conta=G", 10));
    keep_ia::trocar::tecla("A", t, b"rascunho").unwrap();
    assert!(tela_tem(t, "rascunho", 5));
    assert_eq!(pede(t, "claude:bia").unwrap_err().motivo, "tela-inesperada", "com um rascunho na caixa");
    assert_eq!(aba(t).1, "claude:ana");
    digita(t, "");
    assert!(tela_tem(t, "Feito: rascunho", 10));
    assert_eq!(subidas(t), 0, "nada saiu da aba (a tela foi limpa antes)");

    // ---- parada, ela sai e volta na mesma conversa, com a trava e na conta, e sem a ponte que a pessoa ligou
    let feito = pede(t, "claude:bia").unwrap();
    assert!(feito.starts_with("retomou a conversa"), "{feito}");
    assert!(tela_tem(t, "Pronto.", 15));
    let s = ultima_subida(t);
    assert!(s.contains(&sem_espaco(&format!(r#"args=[{TRAVA}, "--resume", "{id}"]"#))), "{s}");
    assert!(s.contains("conta=F") && s.contains("rc=desligado"), "{s}");
    assert_eq!(ponte(&casa, &id).as_deref(), Some(""), "a reaberta volta sem a ponte");
    assert_eq!(aba(t), (id.clone(), "claude:bia".into()));
    digita(t, "/remote-control");
    assert!(tela_tem(t, "Remote Control is disabled", 10), "na conta protegida, nem pelo comando");
    // Com a trava, daí em diante é a quente, para sair e para voltar.
    let antes = subidas(t);
    for para in ["claude:ana", "claude:bia"] {
        assert!(pede(t, para).unwrap().contains("sem sair do Claude"), "{para}");
        assert_eq!(aba(t).1, para);
    }
    assert_eq!(subidas(t), antes);

    // ---- os parâmetros da aba voltam com ela, o que a pessoa passa no --settings também
    let p = daemon::nova_aba("A", Some(&raiz.to_string_lossy()), 160, 48).unwrap();
    assert!(tela_tem(p, "$", 15));
    let shell = keep_ia::vinculo::vincular(&daemon::listar().unwrap())[&("A".to_string(), p)].shell;
    let armazem = quente::preparar("A", shell, Some("claude:ana"), None, "teste").unwrap();
    assert!(!armazem.trava);
    let linha = format!(
        "{}={} {} --effort max --model opus --settings '{{\"a\":1}}'",
        quente::VAR,
        armazem.pasta.display(),
        bin.join("claude").display()
    );
    digita(p, &linha);
    assert!(tela_tem(p, "Pronto.", 15));
    // Subiu fora do Keep (o programa direto, com a preferência ligada): com o Remote Control.
    assert!(ultima_subida(p).contains("rc=ligado"), "{}", ultima_subida(p));
    let (id_p, _) = aba(p);
    pede(p, "claude:bia").unwrap();
    assert!(tela_tem(p, "--resume", 15) && tela_tem(p, "Pronto.", 15));
    let s = ultima_subida(p);
    let junto = r#""--settings", "{\"a\":1,\"disableRemoteControl\":true,\"remoteControlAtStartup\":false}", "--effort", "max", "--model", "opus", "--resume""#;
    assert!(s.contains(&sem_espaco(&format!(r#"args=[{junto}, "{id_p}"]"#))) && s.contains("rc=desligado"), "{s}");
    assert_eq!(ponte(&casa, &id_p).as_deref(), Some(""));

    // ---- a conversa parada no limite, reaberta, ainda é desta abertura para o continuar; a de antes dela, não
    let l = abre("claude:ana");
    let (id_l, _) = aba(l);
    digita(l, "/limite 4102444800 You've hit your session limit · resets 5:10pm");
    assert!(tela_tem(l, "hit your session limit", 10));
    let transcrito = casa.join(".claude/projects/-falso").join(format!("{id_l}.jsonl"));
    assert!(continuar::avaliar(&transcrito, 0).is_ok());
    pede(l, "claude:bia").unwrap();
    assert!(tela_tem(l, "--resume", 15) && tela_tem(l, "Pronto.", 15));
    let agora = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    assert!(continuar::avaliar(&transcrito, agora).is_err(), "a parada é de antes deste processo");
    let desde = remote_control::aberta_desde(&id_l, agora);
    assert!(continuar::avaliar(&transcrito, desde).is_ok(), "mas o Keep reabriu a conversa: o continue vai, como iria a quente");
    assert_eq!(remote_control::aberta_desde(&id_l, agora + 3_600_000), agora + 3_600_000, "reaberta pela pessoa depois, não");

    // ---- hibernada na conta, acorda com a trava; noutra conta, sem ela
    let dorme_e_acorda = |tab: u32| {
        let r = adormecer::adormecer_agora("A", Some(tab), &Default::default(), false).unwrap();
        assert_eq!(r["adormecidas"], 1, "{r:#}");
        assert!(tela_tem(tab, "Resume this session", 10));
        digita(tab, "clear");
        assert_eq!(adormecer::acordar("A", tab).unwrap()["acordadas"], 1);
        assert!(tela_tem(tab, "Pronto.", 15));
        ultima_subida(tab)
    };
    let s = dorme_e_acorda(t);
    assert!(s.contains(&sem_espaco(&format!(r#"args=[{TRAVA}, "--resume", "{id}"]"#))) && s.contains("conta=F"), "{s}");
    // Numa conta comum, a pessoa ligou o Remote Control: a aba acorda sem ele, e sem a ponte gravada.
    let n = abre("claude:ana");
    liga_o_rc(n, &casa);
    let (id_n, _) = aba(n);
    let s = dorme_e_acorda(n);
    assert!(s.contains(&sem_espaco(&format!(r#"args=[{SEM_RC}, "--resume", "{id_n}"]"#))), "{s}");
    assert!(s.contains("conta=G") && s.contains("rc=desligado"), "{s}");
    assert_eq!(ponte(&casa, &id_n).as_deref(), Some(""));
    // A troca que reabre a conversa na mesma conta: o mesmo.
    liga_o_rc(n, &casa);
    let reaberta = Pedido { ws: "A".into(), aba: n, para: "claude:ana".into(), por: "teste".into(), reabrir: true, ..Default::default() };
    let antes = subidas(n);
    assert!(trocar(&reaberta).unwrap().starts_with("retomou a conversa"));
    let subiu = daemon::espera(Duration::from_secs(15), Duration::from_millis(100), || (subidas(n) > antes).then_some(()));
    assert!(subiu.is_some() && tela_tem(n, "Pronto.", 15));
    let s = ultima_subida(n);
    assert!(s.contains(&sem_espaco(&format!(r#"args=[{SEM_RC}, "--resume", "{id_n}"]"#))) && s.contains("rc=desligado"), "{s}");
    assert_eq!(ponte(&casa, &id_n).as_deref(), Some(""));
    // Travada e trocada a quente para a ana, ela acorda na ana sem a trava.
    pede(t, "claude:ana").unwrap();
    let s = dorme_e_acorda(t);
    assert!(s.contains(&sem_espaco(SEM_RC)) && !s.contains("disableRemoteControl") && s.contains("conta=G"), "{s}");

    // ---- pela função do shell (`keep ia rodar`): a conta da aba, o servidor do Remote Control e o --settings torto
    if let Some(keep) = do_lado("keep") {
        let r = daemon::nova_aba("A", Some(&raiz.to_string_lossy()), 160, 48).unwrap();
        assert!(tela_tem(r, "$", 15));
        let claude = bin.join("claude").display().to_string();
        let roda = |resto: &str| format!("{} ia rodar -- {claude} {resto}", keep.display());
        digita(r, &format!("KEEP_IA_ESCOLHA=claude:ana {}", roda("--effort max")));
        assert!(tela_tem(r, "Pronto.", 15));
        let s = ultima_subida(r);
        assert!(s.contains(&sem_espaco(&format!(r#"args=[{SEM_RC}, "--effort", "max"]"#))), "{s}");
        assert!(s.contains("conta=G") && s.contains("rc=desligado"), "{s}");
        // A pessoa liga o Remote Control, sai e retoma a conversa pela função do shell: ela volta sem a ponte.
        liga_o_rc(r, &casa);
        let (id_r, _) = aba(r);
        digita(r, "/exit");
        assert!(tela_tem(r, "Resume this session", 10));
        digita(r, "clear");
        digita(r, &format!("KEEP_IA_ESCOLHA=claude:ana {}", roda(&format!("--effort max --resume {id_r}"))));
        assert!(tela_tem(r, "Pronto.", 15));
        let s = ultima_subida(r);
        assert!(s.contains(&sem_espaco(&format!(r#"args=[{SEM_RC}, "--effort", "max", "--resume", "{id_r}"]"#))), "{s}");
        assert!(s.contains("rc=desligado"), "{s}");
        assert_eq!(ponte(&casa, &id_r).as_deref(), Some(""));
        digita(r, "/exit");
        assert!(tela_tem(r, "Resume this session", 10));
        digita(r, "clear");
        digita(r, &format!("KEEP_IA_ESCOLHA=claude:bia {}", roda("--effort max")));
        assert!(tela_tem(r, "Pronto.", 15));
        let s = ultima_subida(r);
        assert!(s.contains(&sem_espaco(&format!(r#"args=[{TRAVA}, "--effort", "max"]"#))) && s.contains("conta=F"), "{s}");
        digita(r, "/exit");
        assert!(tela_tem(r, "Resume this session", 10));
        digita(r, "clear");
        digita(r, &roda("--settings /nao/existe.json"));
        assert!(tela_tem(r, "não sobe nesta conta sem a trava", 15));
        assert_eq!(subidas(r), 0);
        digita(r, "clear");
        // Fora de uma aba do Keep, pelo armazém posto: o mesmo.
        let pasta = casa.join(".claude/contas/fixas/k-bia").display().to_string();
        digita(r, &format!("{}={pasta} {}", quente::VAR, roda("rc")));
        assert!(tela_tem(r, "não abre o Remote Control", 15));
        digita(r, &format!("KEEP_WORKSPACE= {}={pasta} {}", quente::VAR, roda("-p oi")));
        assert!(tela_tem(r, "Pronto.", 15));
        let s = ultima_subida(r);
        assert!(s.contains(&sem_espaco(&format!(r#"args=[{TRAVA}, "-p", "oi"]"#))), "{s}");
        digita(r, "/exit");
        assert!(tela_tem(r, "Resume this session", 10));
        digita(r, "clear");
        // A visão de agentes leva a trava depois do nome dela, e só na conta protegida.
        digita(r, &format!("KEEP_WORKSPACE= {}={pasta} {}", quente::VAR, roda("agents --effort max")));
        assert!(tela_tem(r, "Pronto.", 15));
        let s = ultima_subida(r);
        assert!(s.contains(&sem_espaco(&format!(r#"args=["agents", {TRAVA}, "--effort", "max"]"#))), "{s}");
        digita(r, "/exit");
        assert!(tela_tem(r, "Resume this session", 10));
        digita(r, "clear");
        // Fora de uma aba, num login global que ninguém sabe de quem é (aqui não há nenhum): com a trava.
        for (linha, args) in [
            ("--effort max", format!(r#"args=[{TRAVA}, "--effort", "max"]"#)),
            ("agents -x", format!(r#"args=["agents", {TRAVA}, "-x"]"#)),
        ] {
            digita(r, &format!("KEEP_WORKSPACE= {}", roda(linha)));
            assert!(tela_tem(r, "Pronto.", 15));
            let s = ultima_subida(r);
            assert!(s.contains(&sem_espaco(&args)), "{linha}: {s}");
            digita(r, "/exit");
            assert!(tela_tem(r, "Resume this session", 10));
            digita(r, "clear");
        }
        // Sem conta na lista, fora de uma aba como veio; numa aba, sem o Remote Control na subida.
        remote_control::mudar("claude:bia", false).unwrap();
        digita(r, &format!("KEEP_WORKSPACE= {}", roda("agents -x")));
        assert!(tela_tem(r, "Pronto.", 15));
        assert!(ultima_subida(r).contains(r#"args=["agents","-x"]"#), "{}", ultima_subida(r));
        digita(r, "/exit");
        assert!(tela_tem(r, "Resume this session", 10));
        digita(r, "clear");
        digita(r, &roda("agents -x"));
        assert!(tela_tem(r, "Pronto.", 15));
        let s = ultima_subida(r);
        assert!(s.contains(&sem_espaco(&format!(r#"args=["agents", {SEM_RC}, "-x"]"#))), "{s}");
        remote_control::mudar("claude:bia", true).unwrap();
        digita(r, "/exit");
    } else {
        eprintln!("sem o keep (cargo build -p keep): a subida pelo `keep ia rodar` ficou de fora");
    }

    // ---- a lista que não se lê: quem não tem a trava não troca de conta, e quem sobe leva a trava
    std::fs::write(raiz.join("ia/contas-sem-remote-control.json"), "torto").unwrap();
    assert_eq!(pede(n, "claude:bia").unwrap_err().motivo, "erro");
    assert_eq!(aba(n).1, "claude:ana");
    let z = abre("claude:ana");
    assert!(ultima_subida(z).contains(&sem_espaco(TRAVA)), "{}", ultima_subida(z));
    assert!(pede(z, "claude:bia").unwrap().contains("sem sair do Claude"), "com a trava, troca");
}
