//! `keep ia rodar -- <programa> [argumentos…]`: sobe o Claude ou o Codex
//! numa aba do Keep com tudo o que é do Keep, e nada mais:
//!
//! - o Claude que abre conversa sobe no armazém de login da aba (`keep ia
//!   preparar`, docs/ia.md "Troca a quente"): só o acesso da conta da aba,
//!   que o Keep renova e espalha, e trocar a conta pelo menu da aba é
//!   regravar o armazém, com o Claude aberto. Com
//!   `CLAUDE_SECURESTORAGE_CONFIG_DIR` já posto (um Claude aberto de dentro
//!   de outro herda o da aba; uma conta presa à mão), fica o que veio;
//! - "confiar nesta pasta?" é respondido sim (`keep ia confiar`), em segundo
//!   plano: quem digitou `claude` na aba já disse sim — salvo numa pasta que
//!   traz o que o Claude Code executa ao abrir (um gancho, servidores MCP do
//!   projeto), onde a pergunta fica para a pessoa;
//! - o programa fica preso à pasta do workspace quando há uma (`keep ia
//!   confinar`);
//! - o Claude que abre conversa sobe num modelo ligado no rodapé (`keep ia
//!   modelos`): com o de partida desligado, a linha ganha o `--model` do
//!   substituto, aqui ou fora de uma aba.
//!
//! É a porta do shell: a função `claude()` (ou `codex()`) do zsh chama
//! `keep ia rodar -- claude "$@"`, com as preferências da pessoa já na linha
//! (esforço, modo de permissão). Fora de uma aba do Keep o programa roda
//! como rodaria. Uma falha ao preparar o login nunca impede o Claude de
//! subir: diz numa linha e sobe no login global. O mesmo, no PowerShell do
//! Windows, é o `ai.ps1` do keepd.

use std::path::Path;

/// O que o Keep faz com a linha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modo {
    /// Roda como rodaria: não abre conversa (`claude mcp`, `--version`…).
    Direto,
    /// Só a pasta do workspace: o que despacha sessões (`claude agents`,
    /// `attach`, `rc`) e o Codex.
    SoConfinar,
    /// Armazém da aba, "confiar nesta pasta" e a pasta do workspace.
    Completo,
}

/// Os subcomandos do Claude Code que não abrem conversa.
const SEM_CONVERSA: &[&str] = &[
    "auth", "auto-mode", "config", "daemon", "doctor", "gateway", "help", "import", "install", "kill", "logs", "mcp",
    "plugin", "plugins", "project", "respawn", "rm", "setup-token", "stop", "ultrareview", "update", "upgrade",
];

/// Os subcomandos do Codex que não abrem conversa: rodam em qualquer conta.
const SEM_CONVERSA_DO_CODEX: &[&str] =
    &["login", "logout", "mcp", "plugin", "completion", "update", "doctor", "help", "features", "apply"];

fn nome(programa: &str) -> String {
    Path::new(programa).file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// A porta das abas para uma conta desligada no rodapé (pedido de 05/12/2026: "mesmo com a IA3 desligada ela estava
/// sendo usada"): o que se digita numa aba (o `codex`, o Claude que sobe no login global ou numa pasta de login posta
/// à mão) não abre conversa numa conta desligada por inteiro (`uso::Linha::usavel`). A conta é a do ambiente desta
/// subida (`abas::conta_do_ambiente`); a do armazém da aba é do Keep, que já a escolheu (`quente::preparar`). Devolve
/// o porquê da recusa. A porta é o `keep ia rodar` no Mac e o `keep ia confinar` do `ai.ps1` no Windows.
pub fn conta_desligada(programa: &str, args: &[String]) -> Option<String> {
    let nome = Path::new(programa).file_stem().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let ajuda = args.iter().any(|a| matches!(a.as_str(), "-h" | "--help" | "-V" | "--version"));
    let agente = match nome.as_str() {
        "claude" if modo("claude", args) != Modo::Direto => "claude",
        "codex" if !ajuda && !args.first().is_some_and(|a| SEM_CONVERSA_DO_CODEX.contains(&a.as_str())) => "codex",
        _ => return None,
    };
    let var = |n: &str| std::env::var(n).ok();
    if agente == "claude" && var(crate::quente::VAR).is_some_and(|p| crate::quente::registro_da_pasta(Path::new(&p)).is_some()) {
        return None;
    }
    let lista = crate::contas::listar(false);
    let (_, atual) = crate::abas::conta_do_ambiente(var, agente, &lista);
    crate::trocar::conferir_ligada(&lista, &atual?).err().map(|r| r.detalhe)
}

pub fn modo(programa: &str, args: &[String]) -> Modo {
    match nome(programa).as_str() {
        "claude" => {
            if args.iter().any(|a| matches!(a.as_str(), "-v" | "--version" | "-h" | "--help")) {
                return Modo::Direto;
            }
            match args.first().map(String::as_str) {
                Some(s) if SEM_CONVERSA.contains(&s) => Modo::Direto,
                Some("agents" | "attach" | "rc" | "remote-control") => Modo::SoConfinar,
                _ => Modo::Completo,
            }
        }
        _ => Modo::SoConfinar,
    }
}

#[cfg(unix)]
pub fn cli(args: &[String]) -> i32 {
    use std::os::unix::process::CommandExt;
    let args: Vec<String> = match args.first().map(String::as_str) {
        Some("--") => args[1..].to_vec(),
        _ => args.to_vec(),
    };
    let Some((programa, resto)) = args.split_first() else {
        eprintln!("uso: keep ia rodar -- <programa> [argumentos...]");
        return 2;
    };
    let ws = std::env::var("KEEP_WORKSPACE").unwrap_or_default();
    let modo = modo(programa, resto);
    let armazem = std::env::var_os("CLAUDE_SECURESTORAGE_CONFIG_DIR").filter(|v| !v.is_empty());
    let do_login = || crate::remote_control::do_login(armazem.as_deref().map(Path::new));
    // Uma conta sem Remote Control não abre o servidor dele, e o Claude dela que abre conversa leva a trava; a visão de
    // agentes também, para as sessões que ela despacha (no login deste ambiente: ela não tem armazém de aba).
    if e_o(programa, resto, &["rc", "remote-control"]) && do_login() {
        eprintln!("Keep: esta conta não abre o Remote Control (keep ia remote-control).");
        return 1;
    }
    let agents = e_o(programa, resto, &["agents"]) && modo == Modo::SoConfinar;
    let mut args = if modo == Modo::Completo && nome(programa) == "claude" {
        crate::modelos::linha_com_modelo_ligado(&args)
    } else {
        args.clone()
    };
    let mut travar = agents && do_login();
    let abre_conversa = modo == Modo::Completo;
    if abre_conversa {
        let mut trava = None;
        if !ws.is_empty() {
            let shell = std::os::unix::process::parent_id();
            confiar_em_segundo_plano(shell, None);
            if armazem.is_none() {
                let escolha = std::env::var("KEEP_IA_ESCOLHA").ok().filter(|e| !e.is_empty());
                match crate::quente::preparar(&ws, shell, escolha.as_deref(), None, "subida do Claude na aba (keep ia rodar)") {
                    Ok(p) => {
                        // SAFETY: um só fio; o processo vira o programa logo adiante.
                        unsafe { std::env::set_var("CLAUDE_SECURESTORAGE_CONFIG_DIR", &p.pasta) };
                        trava = Some(p.trava);
                    }
                    // A conta escolhida (`KEEP_IA_ESCOLHA`) está desligada no rodapé: o Claude não sobe, nem no login
                    // global no lugar dela.
                    Err(r) if r.motivo == "desligada" => {
                        eprintln!("Keep: {}", r.detalhe);
                        return 1;
                    }
                    Err(r) => eprintln!("Keep: não deu para preparar o login desta aba ({}); o Claude sobe como antes.", r.motivo),
                }
            }
            // A conversa retomada no armazém da aba volta na conta dele sem a pergunta do Claude Code de copiá-la
            // (`dono_da_conversa`). Um dono que o Keep não tem fica, e a pergunta é da pessoa.
            let pasta = std::env::var_os(crate::quente::VAR).map(std::path::PathBuf::from);
            let da_aba = pasta.filter(|p| crate::quente::registro_da_pasta(p).is_some());
            if let (Some(id), Some(pasta)) = (crate::sessoes::id_claude_do_argv(&args), da_aba) {
                if let Err(e) = crate::dono_da_conversa::passar(&id, &pasta) {
                    eprintln!("Keep: a conversa não passou para a conta desta aba ({e}); o Claude pergunta se a copia.");
                }
            }
        }
        travar = trava.unwrap_or_else(do_login);
    }
    // O Remote Control só pelo comando da pessoa (pedido de 07/12/2026): numa aba do Keep a conversa sobe e volta sem
    // ele (`remote_control`); fora de uma aba, só a conta protegida leva a trava, e o Claude roda como rodaria.
    let numa_aba = !ws.is_empty() && (abre_conversa || agents);
    if travar || numa_aba {
        // Os argumentos do `agents` vêm depois do nome dele.
        let fixos = 1 + usize::from(agents);
        match crate::remote_control::linha(&args[fixos..], travar) {
            Ok(novos) => {
                args.truncate(fixos);
                args.extend(novos);
            }
            Err(e) if travar => {
                eprintln!("Keep: o Claude não sobe nesta conta sem a trava do Remote Control: {e}.");
                return 1;
            }
            Err(e) => {
                eprintln!("Keep: o Claude não sobe sem o ajuste do Remote Control: {e}.");
                return 1;
            }
        }
        if numa_aba && abre_conversa {
            if let Ok(aqui) = std::env::current_dir() {
                crate::remote_control::sem_ponte_na_linha(&args[1..], &aqui);
            }
        }
    }
    // Um keepd anterior a guardar as imagens devolve a tela sem elas ao reabrir o app (sobra a moldura): ali o Claude
    // Code não as desenha, até o keepd novo subir, no reinício do computador. O que a pessoa escolheu fica.
    if !ws.is_empty() && !guarda_imagens(|n| std::env::var_os(n)) {
        // SAFETY: um só fio; o processo vira o programa logo adiante.
        unsafe { std::env::set_var(IMAGENS_DO_CLAUDE, "0") };
    }
    if !ws.is_empty() {
        if let Some(porque) = conta_desligada(&args[0], &args[1..]) {
            eprintln!("Keep: {porque}");
            return 1;
        }
        // O código do Codex nas cores do terminal, como o do Claude (`codex_tema`).
        if nome(&args[0]) == "codex" {
            crate::codex_tema::garantir();
        }
    }
    if ws.is_empty() || modo == Modo::Direto {
        let erro = std::process::Command::new(&args[0]).args(&args[1..]).exec();
        eprintln!("Keep: não foi possível rodar {}: {erro}", args[0]);
        return 127;
    }
    crate::confinar::cli(&args)
}

/// A variável com que o Claude Code desenha (`1`) ou não (`0`) as miniaturas na conversa. A
/// `CLAUDE_CODE_FORCE_TERMINAL_IMAGES` só obriga: com `0`, ele as desenha do mesmo jeito (medido na 2.1.353 e na 2.1.354).
#[cfg(unix)]
const IMAGENS_DO_CLAUDE: &str = "CLAUDE_CODE_IMAGE_THUMBNAILS";

/// Se nada precisa ser dito das imagens: o keepd da aba as guarda, ou a pessoa já escolheu.
#[cfg(unix)]
fn guarda_imagens(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> bool {
    [keep_proto::IMAGES_ENV, IMAGENS_DO_CLAUDE].iter().any(|n| var(n).is_some_and(|v| !v.is_empty()))
}

/// Se a linha é `claude <um destes subcomandos>`.
#[cfg(unix)]
fn e_o(programa: &str, args: &[String], subcomandos: &[&str]) -> bool {
    nome(programa) == "claude" && args.first().is_some_and(|a| subcomandos.contains(&a.as_str()))
}

#[cfg(windows)]
pub fn cli(_args: &[String]) -> i32 {
    eprintln!("Keep: no Windows quem sobe a IA na aba é a função do PowerShell (ai.ps1).");
    2
}

/// `keep ia confiar <shell>` solto: o `sh` sai na hora e o ajudante fica
/// com o launchd, não como filho do programa que este processo vai virar.
/// `dada`: a pasta que o `keep nova --pasta` deu à aba.
#[cfg(unix)]
pub fn confiar_em_segundo_plano(shell: u32, dada: Option<&Path>) {
    // O `keep` que roda isto (um teste aponta outro por `KEEP_IA_KEEP_BIN`). A cópia chamada Ghostty (o desvio dos
    // links) abriria um link, e um binário de teste leria filtros: sem o `keep`, a rodada do `keep continuar` responde.
    let keep = std::env::var_os("KEEP_IA_KEEP_BIN").map(std::path::PathBuf::from).or_else(|| std::env::current_exe().ok());
    let Some(keep) = keep.filter(|k| k.file_stem().is_some_and(|n| n == "keep")) else { return };
    let _ = std::process::Command::new("/bin/sh")
        .args(["-c", "\"$0\" ia confiar \"$@\" </dev/null >/dev/null 2>&1 &"])
        .arg(keep)
        .arg(shell.to_string())
        .args(dada.map(|p| format!("--pasta-dada={}", p.display())))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

#[cfg(test)]
mod testes {
    use super::*;

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn so_a_conversa_do_claude_ganha_o_armazem_da_aba() {
        assert_eq!(modo("claude", &v(&["--effort", "max"])), Modo::Completo);
        assert_eq!(modo("/Users/a/.local/bin/claude", &v(&["--resume", "x"])), Modo::Completo);
        assert_eq!(modo("claude", &v(&["-p", "oi"])), Modo::Completo);
        assert_eq!(modo("claude", &v(&[])), Modo::Completo);
        for sub in ["mcp", "update", "auth", "doctor", "plugin"] {
            assert_eq!(modo("claude", &v(&[sub, "list"])), Modo::Direto, "{sub}");
        }
        assert_eq!(modo("claude", &v(&["--version"])), Modo::Direto);
        for sub in ["agents", "attach", "rc", "remote-control"] {
            assert_eq!(modo("claude", &v(&[sub])), Modo::SoConfinar, "{sub}");
        }
        assert_eq!(modo("codex", &v(&["resume"])), Modo::SoConfinar);
    }

    /// 05/12/2026: "mesmo com a IA3 desligada ela estava sendo usada". O que se digita numa aba não abre conversa numa
    /// conta desligada no rodapé.
    #[test]
    fn a_porta_da_aba_recusa_a_conta_desligada() {
        use crate::contas::{self, testes::{casa, perfis}};
        let c = casa("porta-da-aba");
        perfis(&[("G", "u-1", "ana@x.com")]);
        c.global("G", "r");
        c.codex(&c.raiz.join(".codex"), "ana@x.com", "acct-1");
        let outra = c.raiz.join(".codex-contas/outra");
        c.codex(&outra, "carla@z.com", "acct-2");
        assert_eq!(contas::listar(true).len(), 3, "o dono do login global fica em cache");
        let conversa = v(&["Continue a tarefa"]);
        assert_eq!(conta_desligada("/u/.local/bin/codex", &conversa), None, "tudo ligado");
        contas::desligar("gpt:principal", true, false).unwrap();
        // O `codex` digitado na aba, sem CODEX_HOME: a principal, desligada.
        let porque = conta_desligada("/u/.local/bin/codex", &conversa).expect("recusado");
        assert!(porque.starts_with("A IA·2 está desligada no rodapé"), "{porque}");
        assert!(conta_desligada("/u/.local/bin/codex.exe", &v(&["exec", "oi"])).is_some(), "o do Windows também");
        // O que não abre conversa roda em qualquer conta.
        for a in [&["login"][..], &["--version"], &["resume", "--help"]] {
            assert_eq!(conta_desligada("codex", &v(a)), None, "{a:?}");
        }
        // Outra conta, ligada, pelo CODEX_HOME dela: passa.
        // SAFETY: a casa (e a trava) está de pé.
        unsafe { std::env::set_var("CODEX_HOME", &outra) };
        assert_eq!(conta_desligada("codex", &conversa), None);
        unsafe { std::env::remove_var("CODEX_HOME") };
        // O Claude que sobe no login global (o armazém da aba não deu), numa conta desligada por inteiro: recusado; o
        // que não abre conversa passa.
        assert_eq!(conta_desligada("claude", &v(&["--resume", "x"])), None, "a Ana ligada");
        contas::desligar("claude:ana", true, false).unwrap();
        contas::desligar("claude:ana", true, true).unwrap();
        assert!(conta_desligada("claude", &v(&["--resume", "x"])).is_some_and(|p| p.starts_with("A IA·1 está desligada")));
        assert_eq!(conta_desligada("claude", &v(&["mcp", "list"])), None);
        // O do Windows (`claude.exe`, pelo `keep ia confinar` do `ai.ps1`): o mesmo, com e sem conversa.
        assert!(conta_desligada("/u/.local/bin/claude.exe", &v(&["--resume", "x"])).is_some());
        assert_eq!(conta_desligada("/u/.local/bin/claude.exe", &v(&["mcp", "list"])), None);
    }

    /// A porta de verdade: o `keep ia rodar` que a função `codex()`/`claude()` do zsh chama numa aba (o `keep`
    /// compilado; `cargo build -p keep`). Recusada, nada sobe e a saída é 1; o Claude pedido numa conta desligada não
    /// cai no login global de outra conta.
    #[cfg(unix)]
    #[test]
    fn o_keep_ia_rodar_nao_sobe_a_ia_numa_conta_desligada() {
        use crate::contas::{self, testes::{casa, perfis}};
        let Some(keep) = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.parent()?.join("keep"))).filter(|k| k.is_file())
        else {
            eprintln!("sem o launcher (cargo build -p keep): pulado");
            return;
        };
        let c = casa("rodar-desligada");
        perfis(&[("G", "u-1", "ana@x.com"), ("F", "u-2", "bia@y.com")]);
        c.global("G", "r");
        let _bia = c.fixa("k-2", Some(("F", "r")), Some(("bia", "bia@y.com", "u-2")));
        c.codex(&c.raiz.join(".codex"), "ana@x.com", "acct-1");
        let _ = contas::listar(true);
        let bin = c.raiz.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        for nome in ["claude", "codex"] {
            let p = bin.join(nome);
            std::fs::write(&p, "#!/bin/sh\necho SUBIU \"$0\" \"miniaturas=$CLAUDE_CODE_IMAGE_THUMBNAILS\"\n").unwrap();
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let roda = |programa: &str, escolha: Option<&str>| {
            let mut cmd = std::process::Command::new(&keep);
            cmd.args(["ia", "rodar", "--"]).arg(bin.join(programa)).arg("oi").env("KEEP_WORKSPACE", "T");
            // Como na aba de um keepd que não guarda as imagens.
            cmd.env_remove(keep_proto::IMAGES_ENV).env_remove(IMAGENS_DO_CLAUDE);
            if let Some(e) = escolha {
                cmd.env("KEEP_IA_ESCOLHA", e);
            }
            let s = cmd.output().unwrap();
            (s.status.code(), String::from_utf8_lossy(&s.stdout).into_owned() + &String::from_utf8_lossy(&s.stderr))
        };
        let (codigo, saida) = roda("codex", None);
        assert!(codigo == Some(0) && saida.contains("SUBIU"), "ligada, sobe: {saida}");
        assert!(saida.contains("miniaturas=0"), "sem keepd que as guarde, sem miniaturas: {saida}");
        contas::desligar("gpt:principal", true, false).unwrap();
        let (codigo, saida) = roda("codex", None);
        assert_eq!(codigo, Some(1), "{saida}");
        assert!(saida.contains("Keep: A IA·3 está desligada no rodapé") && !saida.contains("SUBIU"), "{saida}");
        // O Claude pedido na Bia, desligada: não sobe, nem no login global, da Ana, ligada.
        contas::desligar("claude:bia", true, false).unwrap();
        contas::desligar("claude:bia", true, true).unwrap();
        let (codigo, saida) = roda("claude", Some("claude:bia"));
        assert_eq!(codigo, Some(1), "{saida}");
        assert!(saida.contains("Keep: A IA·2 está desligada no rodapé") && !saida.contains("SUBIU"), "{saida}");
    }

    #[cfg(unix)]
    #[test]
    fn sem_keepd_que_guarde_imagens_o_claude_nao_as_desenha() {
        let com = |quais: &'static [(&'static str, &'static str)]| {
            guarda_imagens(|n| quais.iter().find(|(k, _)| *k == n).map(|(_, v)| v.into()))
        };
        assert!(!com(&[]), "keepd antigo: desliga");
        assert!(com(&[(keep_proto::IMAGES_ENV, "1")]));
        assert!(com(&[(IMAGENS_DO_CLAUDE, "1")]), "o que a pessoa escolheu fica");
    }
}
