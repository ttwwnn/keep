//! A linha que sobe a IA numa aba: o programa, os parâmetros com que a
//! pessoa costuma abri-lo, a conversa a retomar e o ambiente da conta —
//! escrita na sintaxe do shell da aba (zsh/bash/fish, PowerShell, cmd).
//!
//! O ambiente vai só para o comando (`env -u … VAR=… programa` nos shells
//! de Unix); no PowerShell e no cmd, que não têm isso, as variáveis são
//! postas antes e tiradas depois, na mesma linha.

/// Como o shell da aba escreve uma linha.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sintaxe {
    Posix,
    Fish,
    PowerShell,
    Cmd,
}

/// Pelo nome do shell (o `command` da aba no prompt, ou o processo do shell).
pub fn sintaxe(shell: &str) -> Sintaxe {
    let nome = shell.strip_prefix('-').unwrap_or(shell);
    let nome = nome.strip_suffix(".exe").unwrap_or(nome).to_ascii_lowercase();
    match nome.as_str() {
        "fish" => Sintaxe::Fish,
        "pwsh" | "powershell" => Sintaxe::PowerShell,
        "cmd" => Sintaxe::Cmd,
        _ => Sintaxe::Posix,
    }
}

/// O que subir: o programa, os argumentos, as variáveis a pôr e as a tirar.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Subida {
    pub programa: String,
    pub args: Vec<String>,
    pub definir: Vec<(String, String)>,
    pub tirar: Vec<String>,
    /// Entrar nesta pasta antes: a da aba sumiu (uma worktree apagada) e o
    /// programa não sobe numa pasta que não existe.
    pub pasta: Option<String>,
}

fn simples(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "@%+=:,./_-".contains(c))
}

fn posix(s: &str) -> String {
    if simples(s) { s.to_string() } else { format!("'{}'", s.replace('\'', r"'\''")) }
}

fn fish(s: &str) -> String {
    if simples(s) { s.to_string() } else { format!("'{}'", s.replace('\\', r"\\").replace('\'', r"\'")) }
}

/// O PowerShell lê como aspa simples também U+2018, U+2019, U+201A e U+201B (e `Escape...` as dobra todas): um nome
/// com `’` fecharia a cadeia no meio.
const ASPAS_SIMPLES_DO_POWERSHELL: [char; 5] = ['\'', '\u{2018}', '\u{2019}', '\u{201A}', '\u{201B}'];

fn powershell(s: &str) -> String {
    let mut fora = String::with_capacity(s.len() + 2);
    fora.push('\'');
    for c in s.chars() {
        fora.push(c);
        if ASPAS_SIMPLES_DO_POWERSHELL.contains(&c) {
            fora.push(c);
        }
    }
    fora.push('\'');
    fora
}

fn cmd(s: &str) -> String {
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || ":.\\/_-=,".contains(c)) {
        s.to_string()
    } else {
        format!("\"{}\"", s.replace('"', "\"\""))
    }
}

/// A linha, pronta para digitar (sem o Enter).
pub fn linha(sx: Sintaxe, s: &Subida) -> String {
    let tirar: Vec<&String> = s.tirar.iter().filter(|t| !s.definir.iter().any(|(n, _)| n == *t)).collect();
    match sx {
        Sintaxe::Posix | Sintaxe::Fish => {
            let q = if sx == Sintaxe::Fish { fish } else { posix };
            let mut partes: Vec<String> = Vec::new();
            if !tirar.is_empty() || !s.definir.is_empty() {
                partes.push("env".into());
                for t in &tirar {
                    partes.push(format!("-u {}", q(t)));
                }
                for (n, v) in &s.definir {
                    partes.push(format!("{n}={}", q(v)));
                }
            }
            partes.push(q(&s.programa));
            partes.extend(s.args.iter().map(|a| q(a)));
            let comando = partes.join(" ");
            match &s.pasta {
                Some(p) => format!("cd {} && {comando}", q(p)),
                None => comando,
            }
        }
        Sintaxe::PowerShell => {
            let mut antes: Vec<String> = s.definir.iter().map(|(n, v)| format!("$env:{n}={}", powershell(v))).collect();
            antes.extend(tirar.iter().map(|t| format!("$env:{t}=$null")));
            let mut comando = format!("& {}", powershell(&s.programa));
            for a in &s.args {
                comando.push(' ');
                comando.push_str(&powershell(a));
            }
            let depois: Vec<String> = s.definir.iter().map(|(n, _)| format!("$env:{n}=$null")).collect();
            let mut partes: Vec<String> = s.pasta.iter().map(|p| format!("Set-Location -LiteralPath {}", powershell(p))).collect();
            partes.extend(antes);
            partes.push(comando);
            partes.extend(depois);
            partes.join("; ")
        }
        Sintaxe::Cmd => {
            // No cmd.exe `%VAR%` expande até entre aspas, uma quebra de linha termina o comando, e a aspa fecha a
            // cadeia de `cd` e de `set`: com isso no dado, a linha não sai (o que se digita é só um aviso).
            let perigoso = |t: &str, aspas: bool| t.chars().any(|c| matches!(c, '%' | '\r' | '\n') || (aspas && c == '"'));
            if s.pasta.iter().any(|p| perigoso(p, true))
                || s.definir.iter().any(|(n, v)| perigoso(n, true) || perigoso(v, true))
                || tirar.iter().any(|t| perigoso(t, true))
                || perigoso(&s.programa, false)
                || s.args.iter().any(|a| perigoso(a, false))
            {
                return "echo keep: nome com aspas, % ou quebra de linha - nao monto a linha".into();
            }
            let mut partes: Vec<String> = s.pasta.iter().map(|p| format!("cd /d \"{p}\"")).collect();
            partes.extend(s.definir.iter().map(|(n, v)| format!("set \"{n}={v}\"")));
            partes.extend(tirar.iter().map(|t| format!("set \"{t}=\"")));
            let mut comando = cmd(&s.programa);
            for a in &s.args {
                comando.push(' ');
                comando.push_str(&cmd(a));
            }
            partes.push(comando);
            partes.extend(s.definir.iter().map(|(n, _)| format!("set \"{n}=\"")));
            partes.join(" & ")
        }
    }
}

/// O fim da linha sem espaços, para conferir na tela que ela chegou
/// inteira antes do Enter (a tela quebra linhas compridas).
pub fn marca(texto: &str) -> String {
    let sem: Vec<char> = texto.chars().filter(|c| !c.is_whitespace()).collect();
    sem[sem.len().saturating_sub(24)..].iter().collect()
}

/// Se a tela mostra `marca` perto do fim (onde o cursor está).
pub fn chegou(tela: &str, marca: &str) -> bool {
    let sem: Vec<char> = tela.chars().filter(|c| !c.is_whitespace()).collect();
    let fim: String = sem[sem.len().saturating_sub(600)..].iter().collect();
    fim.contains(marca)
}

// ------------------------------------------------------ os parâmetros de cada um

/// Opções do Claude Code que levam um valor (o seguinte, ou depois do `=`).
const CLAUDE_COM_VALOR: &[&str] = &[
    "--add-dir",
    "--agent",
    "--agents",
    "--allowedTools",
    "--allowed-tools",
    "--disallowedTools",
    "--disallowed-tools",
    "--append-system-prompt",
    "--append-system-prompt-file",
    "--system-prompt",
    "--system-prompt-file",
    "--autocompact",
    "--betas",
    "--debug-file",
    "--effort",
    "--environment",
    "--fallback-model",
    "--mcp-config",
    "--model",
    "--permission-mode",
    "--plugin-dir",
    "--plugin-url",
    "--setting-sources",
    "--settings",
    "--tools",
    "--max-budget-usd",
    "--permission-prompts",
    "--system-prompt-snapshot",
    "--json-schema",
    "--input-format",
    "--output-format",
    "--file",
];

/// As que não seguem para a conversa retomada: elas escolhem outra
/// conversa, outro lugar ou outro modo de rodar. `true` = leva valor.
const CLAUDE_FORA: &[(&str, bool)] = &[
    ("--resume", false),
    ("-r", false),
    ("--continue", false),
    ("-c", false),
    ("--session-id", true),
    ("--fork-session", false),
    ("--from-pr", false),
    ("--teleport", false),
    ("--cloud", false),
    ("--bg", false),
    ("--background", false),
    ("--print", false),
    ("-p", false),
    ("--desktop", false),
    ("--name", true),
    ("-n", true),
    ("--remote-control", false),
    ("--rc", false),
    ("--remote-control-session-name-prefix", true),
    ("--tmux", false),
    ("--worktree", false),
    ("-w", false),
    ("--help", false),
    ("-h", false),
    ("--version", false),
    ("-v", false),
];

const CODEX_COM_VALOR: &[&str] = &[
    "-c",
    "--config",
    "--enable",
    "--disable",
    "--remote",
    "--remote-auth-token-env",
    "-m",
    "--model",
    "--local-provider",
    "-p",
    "--profile",
    "-s",
    "--sandbox",
    "-C",
    "--cd",
    "--add-dir",
    "-a",
    "--ask-for-approval",
];

const CODEX_FORA: &[(&str, bool)] = &[
    ("--last", false),
    ("--all", false),
    ("--include-non-interactive", false),
    ("-i", true),
    ("--image", true),
    ("--help", false),
    ("-h", false),
    ("--version", false),
    ("-V", false),
];

/// Os parâmetros da linha de comando de um Claude ou Codex que seguem para
/// a próxima vez que ele subir na aba: o modelo, o esforço, as permissões…
/// Ficam de fora a conversa (`--resume`, `resume <id>`), o texto inicial e
/// o que escolhe outro modo de rodar.
pub fn parametros(agente: &str, argv: &[String]) -> Vec<String> {
    let (com_valor, fora) = if agente == "codex" { (CODEX_COM_VALOR, CODEX_FORA) } else { (CLAUDE_COM_VALOR, CLAUDE_FORA) };
    let mut saida = Vec::new();
    let mut i = 1;
    let mut subcomando_visto = false;
    while i < argv.len() {
        let a = &argv[i];
        i += 1;
        if a == "--" {
            break;
        }
        if !a.starts_with('-') || a == "-" {
            // Texto inicial, id ou subcomando (`codex resume <id>`).
            if agente == "codex" && !subcomando_visto && a == "resume" {
                subcomando_visto = true;
                if argv.get(i).is_some_and(|p| !p.starts_with('-')) {
                    i += 1;
                }
            }
            continue;
        }
        let (nome, junto) = match a.split_once('=') {
            Some((n, _)) if n.starts_with("--") => (n, true),
            _ => (a.as_str(), false),
        };
        // A regra que o Keep põe num Claude preso (sem a ferramenta Bash) não é
        // da pessoa: não segue para um Claude que sobe sem estar preso.
        if nome == "--settings" {
            let valor = if junto { a.split_once('=').map(|(_, v)| v) } else { argv.get(i).map(String::as_str) };
            if valor.is_some_and(|v| v.rsplit(['/', '\\']).next() == Some(crate::confinar::ARQUIVO_SEM_BASH)) {
                if !junto {
                    i += 1;
                }
                continue;
            }
            // Nem o ajuste do Remote Control que o Keep pôs (a trava da conta em que ele subiu, a próxima pode ser
            // outra): a próxima subida põe o dela.
            if let Some(v) = valor {
                if !junto {
                    i += 1;
                }
                saida.extend(crate::remote_control::sem_a_trava(v).into_iter().flat_map(|v| ["--settings".to_string(), v]));
                continue;
            }
        }
        if let Some(&(_, leva)) = fora.iter().find(|(n, _)| *n == nome) {
            // As de valor opcional (`--resume [id]`) levam o seguinte junto
            // quando ele não é outra opção.
            let opcional =
                matches!(nome, "--resume" | "-r" | "--from-pr" | "--teleport" | "--cloud" | "--remote-control" | "--rc" | "--worktree" | "-w");
            if !junto && (leva || opcional) && argv.get(i).is_some_and(|p| !p.starts_with('-')) {
                i += 1;
            }
            continue;
        }
        saida.push(a.clone());
        if !junto && com_valor.contains(&nome) {
            if let Some(v) = argv.get(i) {
                saida.push(v.clone());
                i += 1;
            }
        }
    }
    saida
}

#[cfg(test)]
mod testes {
    use super::*;

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    fn subida() -> Subida {
        Subida {
            programa: "/Users/a b/.local/bin/claude".into(),
            args: v(&["--effort", "max", "--resume", "9e2fff2d-f449-4d5f-998f-1b3495689c61"]),
            definir: vec![
                ("KEEP_IA_ESCOLHA".into(), "claude:ordem".into()),
                ("CLAUDE_SECURESTORAGE_CONFIG_DIR".into(), "/x/fixas/k-1".into()),
            ],
            tirar: v(&["CODEX_HOME", "CLAUDE_SECURESTORAGE_CONFIG_DIR"]),
            pasta: None,
        }
    }

    #[test]
    fn a_regra_que_o_keep_poe_num_claude_preso_nao_segue_para_o_proximo() {
        let nosso = r"C:\Users\a\AppData\Local\Keep\confine\claude-sem-bash.json";
        assert_eq!(parametros("claude", &v(&["claude", "--settings", nosso, "--effort", "max"])), v(&["--effort", "max"]));
        assert_eq!(parametros("claude", &v(&["claude", &format!("--settings={nosso}"), "--model", "opus"])), v(&["--model", "opus"]));
        assert_eq!(parametros("claude", &v(&["claude", "--settings", "/k/confine/claude-sem-bash.json"])), Vec::<String>::new());
        // O ajuste do Remote Control que o Keep pôs (a trava da conta em que ele subiu) também não; o que a pessoa
        // passava junto, sim.
        let trava = r#"{"disableRemoteControl":true}"#;
        assert_eq!(parametros("claude", &v(&["claude", "--settings", trava, "--effort", "max"])), v(&["--effort", "max"]));
        assert_eq!(parametros("claude", &v(&["claude", &format!("--settings={trava}"), "-v"])), Vec::<String>::new());
        let junto = r#"{"a":1,"disableRemoteControl":true}"#;
        assert_eq!(parametros("claude", &v(&["claude", "--settings", junto])), v(&["--settings", r#"{"a":1}"#]));
        let ajuste = r#"{"a":1,"disableRemoteControl":true,"remoteControlAtStartup":false}"#;
        assert_eq!(parametros("claude", &v(&["claude", "--settings", ajuste])), v(&["--settings", r#"{"a":1}"#]));
        let so_o_ajuste = r#"{"remoteControlAtStartup":false}"#;
        assert_eq!(parametros("claude", &v(&["claude", "--settings", so_o_ajuste, "--effort", "max"])), v(&["--effort", "max"]));
        // O Remote Control pedido na linha de antes não volta sozinho na próxima subida, nem pela forma curta.
        for rc in [&["--remote-control"][..], &["--rc"], &["--rc", "nome"], &["--remote-control", "nome"]] {
            let mut argv = v(&["claude", "--effort", "max"]);
            argv.extend(v(rc));
            assert_eq!(parametros("claude", &argv), v(&["--effort", "max"]), "{rc:?}");
        }
        // A da pessoa continua.
        assert_eq!(
            parametros("claude", &v(&["claude", "--settings", "meu.json", "--effort", "max"])),
            v(&["--settings", "meu.json", "--effort", "max"])
        );
    }

    #[test]
    fn a_pasta_que_sumiu_vira_um_cd_antes() {
        let mut s = subida();
        s.pasta = Some("/Users/a b".into());
        assert!(linha(Sintaxe::Posix, &s).starts_with("cd '/Users/a b' && env -u CODEX_HOME "), "{}", linha(Sintaxe::Posix, &s));
        assert!(linha(Sintaxe::Fish, &s).starts_with("cd '/Users/a b' && env "));
        assert!(linha(Sintaxe::PowerShell, &s).starts_with("Set-Location -LiteralPath '/Users/a b'; $env:KEEP_IA_ESCOLHA="));
        assert!(linha(Sintaxe::Cmd, &s).starts_with("cd /d \"/Users/a b\" & set "));
    }

    #[test]
    fn a_linha_em_cada_shell() {
        assert_eq!(
            linha(Sintaxe::Posix, &subida()),
            "env -u CODEX_HOME KEEP_IA_ESCOLHA=claude:ordem CLAUDE_SECURESTORAGE_CONFIG_DIR=/x/fixas/k-1 '/Users/a b/.local/bin/claude' --effort max --resume 9e2fff2d-f449-4d5f-998f-1b3495689c61"
        );
        assert_eq!(
            linha(Sintaxe::PowerShell, &subida()),
            "$env:KEEP_IA_ESCOLHA='claude:ordem'; $env:CLAUDE_SECURESTORAGE_CONFIG_DIR='/x/fixas/k-1'; $env:CODEX_HOME=$null; & '/Users/a b/.local/bin/claude' '--effort' 'max' '--resume' '9e2fff2d-f449-4d5f-998f-1b3495689c61'; $env:KEEP_IA_ESCOLHA=$null; $env:CLAUDE_SECURESTORAGE_CONFIG_DIR=$null"
        );
        assert_eq!(
            linha(Sintaxe::Cmd, &subida()),
            "set \"KEEP_IA_ESCOLHA=claude:ordem\" & set \"CLAUDE_SECURESTORAGE_CONFIG_DIR=/x/fixas/k-1\" & set \"CODEX_HOME=\" & \"/Users/a b/.local/bin/claude\" --effort max --resume 9e2fff2d-f449-4d5f-998f-1b3495689c61 & set \"KEEP_IA_ESCOLHA=\" & set \"CLAUDE_SECURESTORAGE_CONFIG_DIR=\""
        );
        let mut s = subida();
        s.args = v(&["isn't"]);
        assert!(linha(Sintaxe::Posix, &s).ends_with(r"'isn'\''t'"));
        assert!(linha(Sintaxe::Fish, &s).ends_with(r"'isn\'t'"));
        assert_eq!(sintaxe("-zsh"), Sintaxe::Posix);
        assert_eq!(sintaxe("pwsh.exe"), Sintaxe::PowerShell);
    }

    #[test]
    fn a_marca_acha_a_linha_quebrada_na_tela() {
        let l = "env KEEP_IA_ESCOLHA=claude:ordem claude --resume 9e2fff2d-f449-4d5f-998f-1b3495689c61";
        let m = marca(l);
        let tela = "$ env KEEP_IA_ESCOLHA=claude:ordem claude --resume 9e2fff2d-f449-4d5f-99\n8f-1b3495689c61\n\n";
        assert!(chegou(tela, &m));
        assert!(!chegou("$ ", &m));
    }

    #[test]
    fn os_parametros_que_seguem() {
        let argv = v(&[
            "claude",
            "--allow-dangerously-skip-permissions",
            "--effort",
            "max",
            "--resume",
            "9e2fff2d-f449-4d5f-998f-1b3495689c61",
            "Continue a tarefa desta aba",
        ]);
        assert_eq!(parametros("claude", &argv), v(&["--allow-dangerously-skip-permissions", "--effort", "max"]));
        let argv = v(&["claude", "-c", "--model=opus", "-n", "nome", "--verbose"]);
        assert_eq!(parametros("claude", &argv), v(&["--model=opus", "--verbose"]));
        let argv = v(&[
            "codex",
            "resume",
            "01a103e9-cc76-75b1-b919-7702b666146a",
            "--dangerously-bypass-approvals-and-sandbox",
            "-c",
            "model_reasoning_effort=high",
            "faz isso",
        ]);
        assert_eq!(
            parametros("codex", &argv),
            v(&["--dangerously-bypass-approvals-and-sandbox", "-c", "model_reasoning_effort=high"])
        );
    }

    #[test]
    fn o_powershell_dobra_as_cinco_aspas_simples_e_o_cmd_nao_monta_linha_com_o_que_o_quebra() {
        let mut sub = subida();
        sub.pasta = Some("C:\\proj\\Ana\u{2019}s;calc;\u{2018}x".into());
        let linha_ps = linha(Sintaxe::PowerShell, &sub);
        assert!(linha_ps.contains("'C:\\proj\\Ana\u{2019}\u{2019}s;calc;\u{2018}\u{2018}x'"), "{linha_ps}");
        assert_eq!(powershell("a'b"), "'a''b'");
        // cmd: aspas, % e quebra de linha no dado, nada de linha com ele.
        for ruim in ["C:\\a\"&calc&\"b", "C:\\a%PATH%", "C:\\a\r\nb"] {
            let mut sub = subida();
            sub.pasta = Some(ruim.into());
            let l = linha(Sintaxe::Cmd, &sub);
            assert!(l.starts_with("echo keep:") && !l.contains("calc") && !l.contains("PATH"), "{l}");
        }
        let mut sub = subida();
        sub.pasta = Some("C:\\Users\\a b\\proj".into());
        assert!(linha(Sintaxe::Cmd, &sub).starts_with("cd /d \"C:\\Users\\a b\\proj\" & set"));
    }
}
