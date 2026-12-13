//! Um Claude Code ou Codex de mentira, para os testes da troca de IA numa
//! aba: copiado com o nome `claude` ou `codex`, ele mostra a caixa de texto
//! como os de verdade, anota a sessão e a conversa onde eles anotam
//! (debaixo de `KEEP_IA_HOME`), diz numa linha com que ambiente e argumentos
//! subiu, e sai pelo `/exit` (Claude) ou `/quit` (Codex) imprimindo o id da
//! conversa como eles imprimem. `/trabalhar` finge um turno em andamento;
//! um Esc o interrompe.
//!
//! Com `FALSA_CONFIANCA=1`, o Claude falso retomado (`--resume`) pergunta
//! antes se confia na pasta, como o 2.1.30x pergunta numa pasta nova: o
//! ponteiro em "No, exit", em cima; a seta para baixo leva ao sim, o Enter
//! confirma, e o Enter no não (ou um Esc) sai.
//!
//! Com `--fork-session`, o retomado abre uma cópia da conversa, com outro id e o transcrito dela.
//!
//! Com `FALSA_RETOMADA=1`, o retomado pergunta depois como retomar a conversa grande, como o Claude Code de dezembro
//! de 2026 ("Resume from summary" recomendada, com o ponteiro nela; "Resume full session as-is"; "Don't ask again"):
//! a seta para baixo desce, o Enter confirma, e a tela diz "● Retomada pelo resumo." ou "● Retomada inteira.". Com
//! `FALSA_RETOMADA=nova`, a pergunta de 12/12/2026 ("Resume this conversation?": "1. Resume", "2. Start a new
//! conversation", "esc to resume"): o Enter na primeira diz "● Retomada inteira.", e o Enter na segunda,
//! "● Retomada numa conversa nova." (o que o Keep nunca escolhe).
//!
//! O Claude falso relê o armazém de login a cada pedido, como o de verdade
//! (que guarda o que leu por 30 s), e diz o token de acesso que achou
//! (`conta=<token>`): é como os testes veem a troca de conta a quente. Só
//! tokens de teste aparecem inteiros; um comprido sai pela impressão.
//!
//! Com rascunho de feedback da conversa na fila (`<config>/feedback/drafts`)
//! ou `FALSA_RASCUNHO_NA_SAIDA=1`, o `/exit` do Claude falso pergunta por ele
//! como o 2.1.330: o Esc descarta o rascunho e sai; o Enter abre o envio, e o
//! Esc nele sai sem descartar.
//!
//! `/limite <recomeço> <frase>` finge a parada no limite de uso: a frase na
//! tela e, no fim do transcrito, a fala de erro como o Claude Code 2.1.318 a
//! grava (`error: rate_limit` e a recusa da janela de 5 h, com o recomeço em
//! segundos unix). Com `-` no recomeço, só a frase, como as versões antigas. `/espera` mostra a espera do
//! limite no rodapé ("continuing automatically"), sem gravar nada; `/limpar` limpa a tela; `/fundo`
//! deixa a sessão ociosa com um shell em segundo plano (status "shell", e "1 shell" no rodapé). `/menu-limite`
//! para no menu do limite como o Claude Code de dezembro de 2026 o desenha (três opções e o rodapé em minúsculas), com
//! a fala de erro no transcrito: o Esc, o 1 e o Enter o fecham esperando; o 3 liga os créditos de uso e o grava no
//! transcrito (`usage_credits`), o que o Keep nunca escolhe.
//!
//! O que se mediu no 2.1.337 (05/12/2026) e o Claude falso repete:
//! - O SIGTERM é o mesmo encerramento do `/exit`, sem pergunta nenhuma: as tarefas em segundo plano morrem, a
//!   sessão sai do disco, o terminal volta e a dica de retomada fica na tela, com as opções com que ele subiu
//!   (`claude --effort max --resume <id>`; numa worktree, `FALSA_WORKTREE=<nome>`, a forma curta
//!   `claude -w "<nome>" -r <id>`); o código de saída é 143. `FALSA_SAIDA_LENTA_MS` demora para sair (os ganchos de
//!   fim de sessão); com `FALSA_SURDA=1`, ele não ouve o SIGTERM.
//! - `/tarefa` deixa um comando rodando em segundo plano como o Bash dele deixa (um filho que sobe pelo retrato do
//!   shell, `shell-snapshots`), com a sessão ociosa e nada no rodapé; `/agendar <id> <unica|recorrente>` grava no
//!   transcrito uma tarefa agendada só da sessão (`CronCreate`), que `/desagendar <id>` cancela e `/disparar <id>`
//!   dispara. Com alguma das duas, o `/exit` para na pergunta "Background work is running" (1 sai e para tudo; 2 ou
//!   Esc fica).
//! - Com `FALSA_MENU_ENGOLE=1`, o primeiro Enter de uma linha com barra só fecha o menu de comandos, e o texto fica
//!   na caixa, como no Claude que ainda subia ou com o Enter colado ao texto; o Backspace apaga.
//! - Com `FALSA_ENVIO`, a caixa aceita colagem delimitada e reproduz os casos da regressão de envio:
//!   `multilinha`, `marcador`, `atraso`, `repete` (engole um Enter), `recusa` (engole todos), `rascunho` (depois
//!   do envio, a caixa recebe o pedido que um gancho bloqueou) ou `gancho` (o primeiro pedido passa 1,5 s no gancho
//!   UserPromptSubmit, com a caixa vazia, e volta a ela bloqueado, como no 2.1.339 com o Jev).
//! - Com `FALSA_EXIT_MUDO=1`, o `/exit` enviado não faz nada e a caixa volta vazia, como na aba em que a pergunta da
//!   saída era fechada a cada minuto.
//!
//! O dono da conversa como no 2.1.339 (08/12/2026), com `FALSA_DONO=1`: o primeiro pedido grava no transcrito a linha
//! `session-owner` da conta do login (a do perfil do token); retomada com o último dono noutra conta, a conversa para
//! na pergunta "This session belongs to another account" (qualquer tecla sai); e o Claude aberto guarda o dono: depois
//! de o login mudar de conta por baixo, o pedido não sai ("so nothing was sent").
//!
//! O Remote Control como no 2.1.339 (07/12/2026), dito no fim da linha da subida (`rc=ligado`/`rc=desligado`): liga
//! ao subir com `remoteControlAtStartup` (o do último `--settings`, senão o do `settings.json`); na retomada, religa a
//! ponte gravada no transcrito (a última linha `bridge-session` com id), com a chave desligada ou não; o
//! `/remote-control` digitado liga; o `disableRemoteControl` do `--settings` barra tudo isso. Ligado, grava a ponte no
//! transcrito, como o de verdade.

#[cfg(unix)]
fn main() {
    falsa::main();
}

#[cfg(not(unix))]
fn main() {}

#[cfg(unix)]
mod falsa {
    use std::io::{Read, Write};
    use std::path::PathBuf;
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicI32, Ordering};

    /// O que o tratador do SIGTERM usa, preparado antes: num sinal, só chamadas seguras (nada de alocar).
    struct NoSinal {
        despedida: Vec<u8>,
        sessao: std::ffi::CString,
        termios: Option<libc::termios>,
        lento_ms: u64,
    }

    static NO_SINAL: OnceLock<NoSinal> = OnceLock::new();
    /// O grupo do comando em segundo plano (`/tarefa`), que morre com a saída.
    static TAREFA: AtomicI32 = AtomicI32::new(0);

    fn para_a_tarefa() {
        let t = TAREFA.swap(0, Ordering::SeqCst);
        if t > 0 {
            unsafe { libc::kill(-t, libc::SIGKILL) };
        }
    }

    extern "C" fn no_sigterm(_: libc::c_int) {
        if let Some(s) = NO_SINAL.get() {
            unsafe {
                if s.lento_ms > 0 {
                    let t = libc::timespec { tv_sec: (s.lento_ms / 1000) as _, tv_nsec: ((s.lento_ms % 1000) * 1_000_000) as _ };
                    libc::nanosleep(&t, std::ptr::null_mut());
                }
                let t = TAREFA.load(Ordering::SeqCst);
                if t > 0 {
                    libc::kill(-t, libc::SIGKILL);
                }
                libc::unlink(s.sessao.as_ptr());
                if let Some(t) = &s.termios {
                    libc::tcsetattr(0, libc::TCSANOW, t);
                }
                libc::write(1, s.despedida.as_ptr().cast(), s.despedida.len());
            }
        }
        unsafe { libc::_exit(143) };
    }

    /// Prepara o SIGTERM: a despedida com a dica de retomada como o 2.1.337 a imprime (as opções com que subiu entre
    /// o `claude` e o `--resume`; numa worktree, a forma curta).
    fn ouve_o_sigterm(id: &str, args: &[String], sessao: &std::path::Path, termios: Option<libc::termios>) {
        let mut opcoes: Vec<&str> = Vec::new();
        let mut i = 0;
        while i < args.len() {
            if args[i] == "--resume" || args[i] == "-r" {
                i += 2;
                continue;
            }
            opcoes.push(&args[i]);
            i += 1;
        }
        let mut linha = String::from("claude");
        for o in opcoes {
            linha.push(' ');
            linha.push_str(o);
        }
        match std::env::var("FALSA_WORKTREE") {
            Ok(w) if !w.is_empty() => linha.push_str(&format!(" -w \"{w}\" -r {id}")),
            _ => linha.push_str(&format!(" --resume {id}")),
        }
        let despedida = format!("\r\n\r\nResume this session with:\r\n{linha}\r\n").into_bytes();
        let lento_ms = std::env::var("FALSA_SAIDA_LENTA_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        let sessao = std::ffi::CString::new(sessao.as_os_str().as_encoded_bytes()).unwrap_or_default();
        let _ = NO_SINAL.set(NoSinal { despedida, sessao, termios, lento_ms });
        let tratador = if std::env::var("FALSA_SURDA").as_deref() == Ok("1") {
            libc::SIG_IGN
        } else {
            no_sigterm as extern "C" fn(libc::c_int) as libc::sighandler_t
        };
        unsafe { libc::signal(libc::SIGTERM, tratador) };
    }

    /// Um registro no transcrito, com a data de agora.
    fn grava(transcrito: &std::path::Path, mut v: serde_json::Value) {
        v["timestamp"] = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true).into();
        if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(transcrito) {
            let _ = writeln!(f, "{v}");
        }
    }

    fn uso(nome: &str, id_uso: &str, entrada: serde_json::Value) -> serde_json::Value {
        serde_json::json!({"type": "assistant", "message": {"role": "assistant",
            "content": [{"type": "tool_use", "id": id_uso, "name": nome, "input": entrada}]}})
    }

    fn resultado(id_uso: &str, texto: &str) -> serde_json::Value {
        serde_json::json!({"type": "user", "message": {"role": "user",
            "content": [{"type": "tool_result", "tool_use_id": id_uso, "content": texto}]}})
    }

    fn casa() -> PathBuf {
        PathBuf::from(std::env::var("KEEP_IA_HOME").or_else(|_| std::env::var("HOME")).unwrap_or_default())
    }

    /// O token de acesso do armazém em que este Claude roda: o da variável,
    /// senão o global — relido agora. Nunca o Chaveiro de verdade: sem o
    /// `security` de mentira dos testes, não lê nada.
    fn conta_no_armazem() -> String {
        use keep_ia::contas::credencial::{self, Lido, Oauth};
        if credencial::usa_chaveiro() && std::env::var_os("KEEP_IA_SECURITY").is_none() {
            return "?".into();
        }
        let local = match std::env::var("CLAUDE_SECURESTORAGE_CONFIG_DIR") {
            Ok(d) if !d.is_empty() => credencial::local_fixa(std::path::Path::new(&d)),
            _ => credencial::local_global(),
        };
        match credencial::ler(&local) {
            Lido::Ok(v) => match Oauth::de(&v).and_then(|o| o.acesso) {
                Some(a) if a.len() <= 16 => a,
                Some(a) => keep_ia::contas::donos::impressao(&a),
                None => "-".into(),
            },
            _ => "-".into(),
        }
    }

    /// A conta e a organização do login em que este Claude roda agora, como o de verdade as sabe: as gravadas no
    /// login, senão as do perfil do token.
    fn dono_do_login() -> Option<keep_ia::dono_da_conversa::Dono> {
        use keep_ia::contas::credencial::{self, Lido};
        let local = match std::env::var("CLAUDE_SECURESTORAGE_CONFIG_DIR") {
            Ok(d) if !d.is_empty() => credencial::local_fixa(std::path::Path::new(&d)),
            _ => credencial::local_global(),
        };
        let Lido::Ok(v) = credencial::ler(&local) else { return None };
        let texto = |v: &serde_json::Value, k: &str| v.pointer(k).and_then(|x| x.as_str()).map(str::to_string);
        let oauth = v.get("claudeAiOauth")?;
        let (conta, organizacao) = match (texto(oauth, "/accountUuid"), texto(oauth, "/organizationUuid")) {
            (Some(c), Some(o)) => (c, o),
            _ => {
                let p = keep_ia::contas::donos::perfil(&texto(oauth, "/accessToken")?)?;
                (texto(&p, "/account/uuid")?, texto(&p, "/organization/uuid").unwrap_or_default())
            }
        };
        Some(keep_ia::dono_da_conversa::Dono { conta, organizacao, via: "login".into() })
    }

    /// Os rascunhos de feedback desta conversa na fila, onde o Claude os guarda (`<config>/feedback/drafts`).
    fn rascunhos_na_fila(id: &str) -> Vec<PathBuf> {
        let config = std::env::var("CLAUDE_CONFIG_DIR").map(PathBuf::from).unwrap_or_else(|_| casa().join(".claude"));
        let Ok(dir) = std::fs::read_dir(config.join("feedback/drafts")) else { return vec![] };
        dir.flatten()
            .map(|e| e.path())
            .filter(|p| {
                std::fs::read_to_string(p)
                    .ok()
                    .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
                    .is_some_and(|d| d["source_session_id"] == id && d["status"] == "queued")
            })
            .collect()
    }

    fn agora_ms() -> u64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64
    }

    /// O Remote Control desta subida: se a trava o barra, e se ele liga ao subir.
    fn remote_control(args: &[String]) -> (bool, bool) {
        let ajustes = keep_ia::remote_control::ajustes_da_linha(args).map(|(m, _)| m).unwrap_or_default();
        let barrado = ajustes.get("disableRemoteControl") == Some(&serde_json::json!(true));
        let ao_subir = ajustes.get("remoteControlAtStartup").cloned().or_else(|| {
            std::fs::read_to_string(casa().join(".claude/settings.json"))
                .ok()
                .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
                .and_then(|v| v.get("remoteControlAtStartup").cloned())
        });
        (barrado, ao_subir == Some(serde_json::json!(true)))
    }

    /// Se a última ponte gravada no transcrito tem id.
    fn ponte_gravada(transcrito: &std::path::Path) -> bool {
        std::fs::read_to_string(transcrito)
            .unwrap_or_default()
            .lines()
            .rev()
            .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
            .find(|v| v["type"] == "bridge-session")
            .is_some_and(|v| v["bridgeSessionId"].as_str().is_some_and(|s| !s.is_empty()))
    }

    /// A ponte ligada, gravada no transcrito como o de verdade a grava.
    fn liga_a_ponte(transcrito: &std::path::Path, id: &str) {
        grava(
            transcrito,
            serde_json::json!({"type": "bridge-session", "sessionId": id, "bridgeSessionId": format!("cse_falso_{}", agora_ms()), "lastSequenceNum": 0}),
        );
    }

    fn uuid_novo() -> String {
        let n = agora_ms() ^ ((std::process::id() as u64) << 20);
        let h = format!("{:016x}{:016x}", n.wrapping_mul(0x9e37_79b9_7f4a_7c15), n.rotate_left(17));
        format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
    }

    fn inicio_utc() -> String {
        // O procStart que o Claude grava: o nascimento do processo, em UTC.
        let ms = keep_ia::processos::um(std::process::id()).map(|p| p.inicio_ms).unwrap_or_else(agora_ms);
        chrono::DateTime::from_timestamp((ms / 1000) as i64, 0)
            .map(|d| d.format("%a %b %e %H:%M:%S %Y").to_string())
            .unwrap_or_default()
    }

    struct Bruto(libc::termios);

    impl Bruto {
        fn liga() -> Option<Bruto> {
            let mut t: libc::termios = unsafe { std::mem::zeroed() };
            if unsafe { libc::tcgetattr(0, &mut t) } != 0 {
                return None;
            }
            let antes = t;
            unsafe { libc::cfmakeraw(&mut t) };
            t.c_oflag |= libc::OPOST | libc::ONLCR;
            unsafe { libc::tcsetattr(0, libc::TCSANOW, &t) };
            Some(Bruto(antes))
        }
    }

    impl Drop for Bruto {
        fn drop(&mut self) {
            unsafe { libc::tcsetattr(0, libc::TCSANOW, &self.0) };
        }
    }

    /// A pergunta de como retomar a conversa grande (`FALSA_RETOMADA`), com o rodapé em minúsculas, a de 10/12/2026 ou
    /// a `nova`, de 12/12/2026: o que o Enter escolheu.
    fn retoma(out: &mut std::io::Stdout, nova: bool) -> &'static str {
        std::thread::sleep(std::time::Duration::from_millis(300));
        let (opcoes, escolhas): (&[&str], &[&'static str]) = if nova {
            (&["1. Resume", "2. Start a new conversation"], &["inteira", "numa conversa nova"])
        } else {
            (
                &["1. Resume from summary (instant, recommended)", "2. Resume full session as-is", "3. Don't ask again"],
                &["pelo resumo", "inteira", "sem perguntar de novo"],
            )
        };
        let desenha = |out: &mut std::io::Stdout, n: usize| {
            let linhas: String = opcoes
                .iter()
                .enumerate()
                .map(|(i, o)| format!("  {}{o}\r\n", if i == n { "❯ " } else { "  " }))
                .collect();
            let (cima, rodape) = if nova {
                (
                    "  Resume this conversation?\r\n\r\n  This conversation has been inactive for 9h 45m and is 293.6k tokens long.\r\n  Resuming it will use about 5% of your 5-hour usage limit.",
                    "esc to resume",
                )
            } else {
                (
                    "  This session is 2h 19m old and 360.2k tokens.\r\n  Resuming the full session uses a lot of your usage limits. Resuming from a summary uses\r\n  less.",
                    "esc to cancel",
                )
            };
            let _ = write!(out, "\x1b[2J\x1b[H{}\r\n{cima}\r\n\r\n{linhas}\r\n  enter to confirm · {rodape}\r\n", "─".repeat(40));
            let _ = out.flush();
        };
        let mut n = 0;
        desenha(out, n);
        let mut byte = [0u8; 1];
        let mut seq: Vec<u8> = Vec::new();
        while std::io::stdin().read(&mut byte).unwrap_or(0) == 1 {
            seq.push(byte[0]);
            match seq.as_slice() {
                [0x1b] | [0x1b, b'['] => continue,
                [0x1b, b'[', b'B'] => n = (n + 1).min(opcoes.len() - 1),
                [0x1b, b'[', b'A'] => n = n.saturating_sub(1),
                [b'\r'] | [b'\n'] => {
                    let _ = write!(out, "\x1b[2J\x1b[H");
                    return escolhas[n];
                }
                _ => {}
            }
            seq.clear();
            desenha(out, n);
        }
        "sem resposta"
    }

    /// A pergunta de confiança na pasta, desenhada depois de o processo subir
    /// (como a do de verdade, com o rodapé em minúsculas de dezembro de
    /// 2026): `true` se a resposta foi o sim.
    fn confia(out: &mut std::io::Stdout) -> bool {
        std::thread::sleep(std::time::Duration::from_millis(400));
        let desenha = |out: &mut std::io::Stdout, no_sim: bool| {
            let (nao, sim) = if no_sim { ("  ", "❯ ") } else { ("❯ ", "  ") };
            let _ = write!(
                out,
                "\x1b[2J\x1b[H Quick safety check: Is this a project you created or one you trust?\r\n\r\n {nao}No, exit\r\n {sim}Yes, I trust this folder\r\n\r\n enter to confirm · esc to cancel\r\n"
            );
            let _ = out.flush();
        };
        let mut no_sim = false;
        desenha(out, no_sim);
        let mut byte = [0u8; 1];
        let mut seq: Vec<u8> = Vec::new();
        while std::io::stdin().read(&mut byte).unwrap_or(0) == 1 {
            seq.push(byte[0]);
            match seq.as_slice() {
                [0x1b] | [0x1b, b'['] => continue,
                [0x1b, b'[', b'B'] | [0x1b, b'[', b'A'] => no_sim = seq[2] == b'B',
                [b'\r'] | [b'\n'] => {
                    let _ = write!(out, "\x1b[2J\x1b[H");
                    return no_sim;
                }
                [0x1b, ..] if seq.len() >= 2 => return false,
                _ => {}
            }
            seq.clear();
            desenha(out, no_sim);
        }
        false
    }

    pub fn main() {
        let argv: Vec<String> = std::env::args().collect();
        let papel = PathBuf::from(&argv[0]).file_name().unwrap().to_string_lossy().into_owned();
        let codex = papel.contains("codex");
        let var = |n: &str| std::env::var(n).unwrap_or_default();
        let retomada = if codex {
            argv.windows(2).find(|w| w[0] == "resume").map(|w| w[1].clone())
        } else {
            argv.windows(2).find(|w| w[0] == "--resume").map(|w| w[1].clone())
        };
        // `--resume <id> --fork-session`: uma cópia da conversa, com outro id e o histórico dela.
        let copia_de = retomada.clone().filter(|_| !codex && argv.iter().any(|a| a == "--fork-session"));
        let id = if copia_de.is_some() { uuid_novo() } else { retomada.clone().unwrap_or_else(uuid_novo) };
        let pid = std::process::id();
        let sessao = casa().join(".claude/sessions").join(format!("{pid}.json"));
        let anota = |status: &str| {
            if codex {
                return;
            }
            let _ = std::fs::create_dir_all(sessao.parent().unwrap());
            let cwd = std::env::current_dir().unwrap_or_default();
            let _ = std::fs::write(
                &sessao,
                format!(
                    r#"{{"pid":{pid},"sessionId":"{id}","cwd":"{}","startedAt":{},"procStart":"{}","kind":"interactive","status":"{status}"}}"#,
                    cwd.display(),
                    agora_ms(),
                    inicio_utc()
                ),
            );
        };
        anota("idle");
        let transcrito = casa().join(".claude/projects/-falso").join(format!("{id}.jsonl"));
        // A conversa, com um pedido, onde cada um a guarda.
        if codex {
            let home = std::env::var("CODEX_HOME").map(PathBuf::from).unwrap_or_else(|_| casa().join(".codex"));
            let dir = home.join("sessions/2026/10/04");
            let _ = std::fs::create_dir_all(&dir);
            let arq = dir.join(format!("rollout-2026-10-04T00-00-00-{id}.jsonl"));
            if !arq.exists() {
                let _ = std::fs::write(
                    &arq,
                    "{\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"role\":\"user\",\"content\":[{\"type\":\"input_text\",\"text\":\"pedido feito no codex\"}]}}\n",
                );
            }
        } else {
            let _ = std::fs::create_dir_all(transcrito.parent().unwrap());
            if let Some(original) = &copia_de {
                let _ = std::fs::copy(transcrito.with_file_name(format!("{original}.jsonl")), &transcrito);
            }
            if !transcrito.exists() {
                let _ = std::fs::write(
                    &transcrito,
                    "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"pedido feito no claude\"}}\n",
                );
            }
        }
        let _bruto = Bruto::liga();
        if !codex {
            ouve_o_sigterm(&id, &argv[1..], &sessao, _bruto.as_ref().map(|b| b.0));
        }
        let mut out = std::io::stdout();
        if !codex && retomada.is_some() && var("FALSA_CONFIANCA") == "1" && !confia(&mut out) {
            let _ = std::fs::remove_file(&sessao);
            return;
        }
        if !codex && retomada.is_some() && matches!(var("FALSA_RETOMADA").as_str(), "1" | "nova") {
            let como = retoma(&mut out, var("FALSA_RETOMADA") == "nova");
            let _ = write!(out, "● Retomada {como}.\r\n");
        }
        let com_dono = !codex && var("FALSA_DONO") == "1";
        let mut dono = if com_dono { keep_ia::dono_da_conversa::dono_em(&transcrito) } else { None };
        if let Some(d) = dono.as_ref().filter(|_| retomada.is_some()) {
            if dono_do_login().is_some_and(|login| login.conta != d.conta) {
                let _ = write!(
                    out,
                    "This session belongs to another account\r\n  Started as    {}\r\n  Logged in as  your current account\r\n  \
                     ❯ Exit Claude Code\r\n    Change login\r\n    Copy to your current account and continue\r\n  \
                     Enter to confirm · Esc to exit\r\n",
                    d.conta
                );
                let _ = out.flush();
                let _ = std::io::stdin().read(&mut [0u8; 1]);
                let _ = std::fs::remove_file(&sessao);
                return;
            }
        }
        let resto: Vec<&String> = argv.iter().skip(1).collect();
        let (rc_barrado, rc_ao_subir) = if codex { (true, false) } else { remote_control(&argv[1..]) };
        let mut rc = !rc_barrado && (rc_ao_subir || retomada.is_some() && ponte_gravada(&transcrito));
        if rc {
            liga_a_ponte(&transcrito, &id);
        }
        let conta = if codex { String::new() } else { format!(" conta={} rc={}", conta_no_armazem(), if rc { "ligado" } else { "desligado" }) };
        let _ = write!(
            out,
            "FALSO {papel} args={resto:?} escolha={} fixa={} home={} id={id}{conta}\r\n",
            var("KEEP_IA_ESCOLHA"),
            var("CLAUDE_SECURESTORAGE_CONFIG_DIR"),
            var("CODEX_HOME")
        );
        let marca = if codex { "›" } else { "❯" };
        let caixa = |out: &mut std::io::Stdout, acima: &str| {
            let linha = "─".repeat(30);
            // O cursor volta à caixa subindo duas linhas, e não pela posição guardada (ESC 7), que a tela cheia
            // desfaz ao rolar.
            let _ = write!(out, "{acima}\r\n{linha}\r\n{marca} \r\n{linha}\r\n  ? for shortcuts\x1b[2A\r\x1b[2C");
            let _ = out.flush();
        };
        let envio = var("FALSA_ENVIO");
        if !envio.is_empty() {
            let _ = write!(out, "\x1b[?2004h");
        }
        caixa(&mut out, "● Pronto.");
        let mut buf = String::new();
        let mut byte = [0u8; 1];
        let mut trabalhando = false;
        let mut bloqueou = false;
        let engole = var("FALSA_MENU_ENGOLE") == "1";
        let mut menu_fechado = false;
        let mut agendadas: Vec<String> = Vec::new();
        while std::io::stdin().read(&mut byte).unwrap_or(0) == 1 {
            match byte[0] {
                0x1b if !envio.is_empty() => {
                    let mut seq = [0; 5];
                    let mut entrada = std::io::stdin().lock();
                    if entrada.read_exact(&mut seq).is_err() || &seq != b"[200~" {
                        continue;
                    }
                    let mut colado = Vec::new();
                    while entrada.read_exact(&mut byte).is_ok() {
                        colado.push(byte[0]);
                        if colado.ends_with(b"\x1b[201~") {
                            colado.truncate(colado.len() - 6);
                            break;
                        }
                    }
                    buf.push_str(&String::from_utf8_lossy(&colado));
                    if envio == "atraso" {
                        std::thread::sleep(std::time::Duration::from_millis(3400));
                    }
                    let visivel = match envio.as_str() {
                        "marcador" if codex => format!("[Pasted Content {} chars]", buf.chars().count()),
                        "marcador" => "[Pasted text #1]".to_string(),
                        "multilinha" => buf.replace("❯", "\r\n  ❯"),
                        _ => buf.clone(),
                    };
                    let _ = write!(out, "\x1b[J{visivel}\x1b7\r\n{}\x1b8", "─".repeat(30));
                    let _ = out.flush();
                }
                0x1b => {
                    if trabalhando {
                        trabalhando = false;
                        anota("idle");
                        caixa(&mut out, "\r\n⎿ Interrompido.");
                    }
                }
                0x7f | 0x08 => {
                    if buf.pop().is_some() {
                        let _ = write!(out, "\x08 \x08");
                        let _ = out.flush();
                    }
                    menu_fechado = false;
                }
                b'\r' | b'\n' if envio == "recusa" => {}
                b'\r' | b'\n' if (envio == "repete" || engole && buf.starts_with('/')) && !menu_fechado => {
                    // O Enter só fecha o menu de comandos; o texto fica na caixa.
                    menu_fechado = true;
                }
                b'\r' | b'\n' => {
                    menu_fechado = false;
                    let cmd = std::mem::take(&mut buf);
                    match cmd.trim() {
                        "/exit" if !codex && var("FALSA_EXIT_MUDO") == "1" => caixa(&mut out, "\r\n"),
                        "/exit" if !codex && (TAREFA.load(Ordering::SeqCst) > 0 || !agendadas.is_empty()) => {
                            // Como o 2.1.337: a lista do que pararia, e a escolha.
                            let mut lista = String::new();
                            if TAREFA.load(Ordering::SeqCst) > 0 {
                                lista.push_str("shell · sleep 600\r\n");
                            }
                            for a in &agendadas {
                                lista.push_str(&format!("scheduled task · runs once in 3h · tarefa {a}\r\n"));
                            }
                            let _ = write!(
                                out,
                                "\r\nBackground work is running\r\nThe following will stop when you exit:\r\n{lista}❯ 1. Exit and stop tasks\r\n  2. Stay\r\nEnter to confirm · Esc to cancel\r\n"
                            );
                            let _ = out.flush();
                            let mut sai = false;
                            while std::io::stdin().read(&mut byte).unwrap_or(0) == 1 {
                                match byte[0] {
                                    b'1' | b'\r' => {
                                        sai = true;
                                        break;
                                    }
                                    b'2' | 0x1b => break,
                                    _ => {}
                                }
                            }
                            if sai {
                                para_a_tarefa();
                                let _ = std::fs::remove_file(&sessao);
                                let _ = write!(out, "\r\n\r\nResume this session with:\r\nclaude --resume {id}\r\n");
                                let _ = out.flush();
                                return;
                            }
                            caixa(&mut out, "\r\n");
                        }
                        "/exit" if !codex => {
                            let rascunhos = rascunhos_na_fila(&id);
                            if !rascunhos.is_empty() || var("FALSA_RASCUNHO_NA_SAIDA") == "1" {
                                // Como o 2.1.330: o /exit não volta atrás; o Esc descarta e sai, o Enter abre o
                                // envio (e o Esc nele sai sem descartar).
                                let _ = write!(
                                    out,
                                    "\r\n▔▔▔▔▔▔▔▔▔▔\r\n  You have 1 unsent feedback draft\r\n  Enter to review & send · Esc to discard and exit\r\n"
                                );
                                let _ = out.flush();
                                let mut painel = false;
                                while std::io::stdin().read(&mut byte).unwrap_or(0) == 1 {
                                    match byte[0] {
                                        0x1b => {
                                            if !painel {
                                                for r in &rascunhos {
                                                    let _ = std::fs::remove_file(r);
                                                }
                                            }
                                            break;
                                        }
                                        b'\r' if !painel => {
                                            painel = true;
                                            let _ = write!(out, "\r\n  Feedback: 1 rascunho\r\n");
                                            let _ = out.flush();
                                        }
                                        _ => {}
                                    }
                                }
                            }
                            let _ = std::fs::remove_file(&sessao);
                            let _ = write!(out, "\r\n\r\nResume this session with:\r\nclaude --resume {id}\r\n");
                            let _ = out.flush();
                            return;
                        }
                        "/quit" if codex => {
                            let _ = write!(out, "\r\n\r\nTo continue this session, run codex resume {id}\r\n");
                            let _ = out.flush();
                            return;
                        }
                        "/trabalhar" => {
                            trabalhando = true;
                            anota("busy");
                            caixa(&mut out, if codex { "\r\nWorking (0s • esc to interrupt)" } else { "\r\n✻ Pensando… (esc to interrupt)" });
                        }
                        "/remote-control" if !codex => {
                            if rc_barrado {
                                caixa(&mut out, "\r\n  ⎿  Remote Control is disabled (disableRemoteControl).");
                            } else {
                                if !rc {
                                    liga_a_ponte(&transcrito, &id);
                                    rc = true;
                                }
                                caixa(&mut out, "\r\n  /remote-control is active");
                            }
                        }
                        outro if codex => caixa(&mut out, &format!("\r\n> {outro}\r\n● Feito.")),
                        // A espera do limite no rodapé, como o 2.1.31x a mostra, sem nada no transcrito.
                        "/espera" if !codex => {
                            // O recomeço de 2 a 3 h daqui, que ainda não veio a qualquer hora do dia.
                            let linha = "─".repeat(30);
                            let recomeco = (chrono::Local::now() + chrono::Duration::hours(3)).format("%-I%P");
                            let _ = write!(
                                out,
                                "\r\n{linha}\r\n{marca} \r\n{linha}\r\n⚠ Usage limit reached · resets {recomeco}\r\ncontinuing automatically · esc to cancel"
                            );
                            let _ = out.flush();
                        }
                        // Ocioso com um shell em segundo plano: a sessão diz "shell", como o 2.1.318, e o rodapé o conta.
                        "/fundo" if !codex => {
                            anota("shell");
                            let linha = "─".repeat(30);
                            let _ = write!(
                                out,
                                "\r\n● Rodando em segundo plano.\r\n{linha}\r\n{marca} \x1b7\r\n{linha}\r\n  ⏵⏵ bypass permissions on · 1 shell · ↓ to manage\x1b8"
                            );
                            let _ = out.flush();
                        }
                        // Um comando em segundo plano como o Bash do Claude o deixa: um filho num grupo dele, que sobe
                        // pelo retrato do shell; a sessão segue ociosa e o rodapé, limpo.
                        "/tarefa" if !codex => {
                            use std::os::unix::process::CommandExt;
                            let retrato = casa().join(".claude/shell-snapshots/snapshot-zsh-falso.sh");
                            let filho = std::process::Command::new("/bin/sh")
                                .args(["-c", &format!("sleep 600; : {}", retrato.display())])
                                .stdin(std::process::Stdio::null())
                                .stdout(std::process::Stdio::null())
                                .stderr(std::process::Stdio::null())
                                .process_group(0)
                                .spawn();
                            if let Ok(f) = filho {
                                TAREFA.store(f.id() as i32, Ordering::SeqCst);
                            }
                            caixa(&mut out, "\r\n● Comando em segundo plano.");
                        }
                        outro if !codex && outro.starts_with("/agendar ") => {
                            let mut partes = outro["/agendar ".len()..].split_whitespace();
                            let (tarefa, tipo) = (partes.next().unwrap_or("0000aaaa").to_string(), partes.next().unwrap_or("unica"));
                            let recorrente = tipo == "recorrente";
                            let id_uso = format!("uso-cria-{tarefa}");
                            grava(&transcrito, uso("CronCreate", &id_uso, serde_json::json!({"cron": "5 20 5 12 *", "recurring": recorrente, "prompt": "tarefa de teste"})));
                            let texto = if recorrente {
                                format!("Scheduled recurring job {tarefa} (5 20 5 12 *). Next run: Dec 5 8:05pm. Session-only (not written to disk, dies when Claude exits). Auto-expires after 30 days. Use CronDelete to cancel sooner.")
                            } else {
                                format!("Scheduled one-shot task {tarefa} (5 20 5 12 *). Next run: Dec 5 8:05pm. Session-only (not written to disk, dies when Claude exits). It will fire once then auto-delete.")
                            };
                            grava(&transcrito, resultado(&id_uso, &texto));
                            agendadas.push(tarefa);
                            caixa(&mut out, "\r\n● Agendado.");
                        }
                        outro if !codex && outro.starts_with("/desagendar ") => {
                            let tarefa = outro["/desagendar ".len()..].trim().to_string();
                            let id_uso = format!("uso-apaga-{tarefa}");
                            grava(&transcrito, uso("CronDelete", &id_uso, serde_json::json!({"id": tarefa})));
                            grava(&transcrito, resultado(&id_uso, &format!("Cancelled job {tarefa}.")));
                            agendadas.retain(|a| *a != tarefa);
                            caixa(&mut out, "\r\n● Cancelado.");
                        }
                        outro if !codex && outro.starts_with("/disparar ") => {
                            let tarefa = outro["/disparar ".len()..].trim().to_string();
                            grava(&transcrito, serde_json::json!({"type": "system", "subtype": "scheduled_task_fire",
                                "content": "Running scheduled task", "taskId": tarefa, "cron": "5 20 5 12 *", "prompt": "tarefa de teste"}));
                            agendadas.retain(|a| *a != tarefa);
                            caixa(&mut out, "\r\n● Disparou.");
                        }
                        // Limpa a tela (o que estava à vista some; o transcrito fica).
                        "/limpar" => {
                            let _ = write!(out, "\x1b[2J\x1b[H");
                            caixa(&mut out, "● Pronto.");
                        }
                        "/menu-limite" if !codex => {
                            let fala = serde_json::json!({
                                "type": "assistant", "uuid": uuid_novo(), "isApiErrorMessage": true, "error": "rate_limit",
                                "timestamp": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
                                "message": {"role": "assistant", "content": [{"type": "text", "text": "You've hit your weekly limit · resets Dec 14 at 7am"}]}
                            });
                            if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(&transcrito) {
                                let _ = writeln!(f, "{fala}");
                            }
                            let _ = write!(
                                out,
                                "\r\n  ⎿  You've hit your weekly limit · resets Dec 14 at 7am\r\n\r\n What do you want to do?\r\n\r\n \
                                 ❯ 1. Stop and wait for limit to reset\r\n   2. Wait here, then continue automatically when the limit resets\r\n   \
                                 3. Switch to usage credits\r\n\r\n enter to confirm · esc to cancel"
                            );
                            let _ = out.flush();
                            while std::io::stdin().read(&mut byte).unwrap_or(0) == 1 {
                                match byte[0] {
                                    b'3' => {
                                        if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(&transcrito) {
                                            let _ = writeln!(f, r#"{{"type":"system","subtype":"usage_credits"}}"#);
                                        }
                                        caixa(&mut out, "\r\n● Créditos de uso ligados.");
                                        break;
                                    }
                                    0x1b | b'1' | b'\r' => {
                                        caixa(&mut out, "\r\n● Parado até o limite recomeçar.");
                                        break;
                                    }
                                    _ => {}
                                }
                            }
                        }
                        outro if outro.starts_with("/limite ") => {
                            let (recomeco, frase) = outro["/limite ".len()..].split_once(' ').unwrap_or(("-", ""));
                            let mut fala = serde_json::json!({
                                "type": "assistant", "uuid": uuid_novo(), "isApiErrorMessage": true, "error": "rate_limit",
                                "timestamp": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
                                "message": {"role": "assistant", "content": [{"type": "text", "text": frase}]}
                            });
                            if let Ok(r) = recomeco.parse::<f64>() {
                                fala["quotaLimits"] = serde_json::json!({"status": "rejected", "resetsAt": r, "rateLimitType": "five_hour"});
                            }
                            if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(&transcrito) {
                                let _ = writeln!(f, "{fala}");
                            }
                            caixa(&mut out, &format!("\r\n  ⎿  {frase}"));
                        }
                        // O gancho examina o pedido com a caixa vazia (o que se tecla nesse meio-tempo fica para
                        // depois) e o bloqueia: ele volta à caixa.
                        outro if envio == "gancho" && !bloqueou => {
                            bloqueou = true;
                            caixa(&mut out, &format!("\r\n> {outro}\r\n✻ Pensando… (running UserPromptSubmit hooks… 0/1 · 0s)"));
                            std::thread::sleep(std::time::Duration::from_millis(1500));
                            buf = outro.to_string();
                            caixa(&mut out, "\r\n∷ UserPromptSubmit operation blocked by hook:");
                            let _ = write!(out, "{buf}");
                            let _ = out.flush();
                        }
                        // A resposta diz o pedido: cada uma se acha na tela. A conversa anda também no
                        // transcrito, como o de verdade grava: a fala da pessoa e a resposta.
                        outro => {
                            let conta = conta_no_armazem();
                            let login = if com_dono { dono_do_login() } else { None };
                            if let (Some(d), Some(l)) = (&dono, &login) {
                                if d.conta != l.conta {
                                    caixa(&mut out, "\r\n∷ This session belongs to another account, so nothing was sent. Send a message to choose which account to use.");
                                    continue;
                                }
                            }
                            if let Some(l) = login.filter(|_| dono.is_none()) {
                                let linha = serde_json::json!({"type": "session-owner", "accountUuid": l.conta,
                                    "organizationUuid": l.organizacao, "via": "login", "sessionId": id});
                                if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(&transcrito) {
                                    let _ = writeln!(f, "{linha}");
                                }
                                dono = Some(l);
                            }
                            if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(&transcrito) {
                                let quando = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
                                let pessoa = serde_json::json!({"type": "user", "timestamp": quando, "message": {"role": "user", "content": outro}});
                                let resposta = serde_json::json!({"type": "assistant", "timestamp": quando,
                                    "message": {"role": "assistant", "content": [{"type": "text", "text": format!("Feito: {outro}")}]}});
                                let _ = writeln!(f, "{pessoa}\n{resposta}");
                            }
                            caixa(&mut out, &format!("\r\n> {outro}\r\n● Feito: {outro}, conta={conta}"));
                            if envio == "rascunho" {
                                // Como o 2.1.337: o pedido que um gancho bloqueou volta à caixa depois do envio.
                                buf = "pedido guardado pelo gancho".into();
                                let _ = write!(out, "{buf}");
                                let _ = out.flush();
                            }
                        }
                    }
                }
                b => {
                    buf.push(b as char);
                    let _ = out.write_all(&[b]);
                    let _ = out.flush();
                }
            }
        }
    }
}
