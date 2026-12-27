//! A IA de cada aba: que programa roda (Claude ou Codex), em que conta, e
//! qual a escolha da aba (seguir a ordem, ou uma conta) — lido do ambiente
//! do processo da frente, nunca adivinhado pelo título.
//!
//! - `KEEP_IA_ESCOLHA` (posta pelo Keep na linha que sobe a IA) ou
//!   `CLAUDE_KIT_CONTA` (a do kit) dizem a escolha;
//! - `CLAUDE_SECURESTORAGE_CONFIG_DIR` diz o login em que o Claude roda (sem
//!   ela, o global); `CODEX_HOME`, o do Codex (sem ela, o `~/.codex`). Quando
//!   ela é o armazém de uma aba (`quente.rs`), a escolha e a conta são as do
//!   estado dele: trocam com o Claude aberto.

use std::path::Path;

use serde::Serialize;

use crate::contas::{self, Armazem, Conta, Motor};
use crate::daemon::{self, Retrato};
use crate::uso::Linha;
use crate::{processos, sessoes, statusline, tela, vinculo};

pub const SEGUIR_ORDEM: &str = "claude:ordem";

/// Uma aba com IA, como o app a lê.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct IaAba {
    pub workspace: String,
    pub aba: u32,
    /// `claude` ou `codex`.
    pub agente: String,
    /// A escolha da aba: `claude:ordem`, ou a chave de uma conta.
    pub conta: String,
    /// A conta em que ela roda agora.
    pub atual: Option<String>,
    /// `exato` (o daemon disse o processo) ou `provavel` (deduzido).
    pub vinculo: String,
    pub pid: u32,
    /// A conversa (id), quando se sabe.
    pub conversa: Option<String>,
    /// A conta em que o Claude da aba respondeu por último, provada pelos
    /// limites que o serviço devolveu nessa resposta (a statusLine). Logo
    /// depois de uma troca a quente difere de `atual`: o Claude só passa a
    /// usar o token novo na primeira resposta depois de reler o armazém (até
    /// 30 s). Sem prova (sem resposta, sem medição que case), nada.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provada: Option<String>,
}

/// Uma chave que o Keep aceita: `claude:<apelido>`, `gpt:<apelido>` ou
/// `claude:ordem`.
pub fn chave_valida(chave: &str) -> bool {
    let Some((motor, ap)) = chave.split_once(':') else { return false };
    matches!(motor, "claude" | "gpt" | "gemini") && !ap.is_empty() && !ap.chars().any(|c| c.is_whitespace() || c == '/' || c == ':')
}

fn mesma_pasta(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

/// A conta (chave) que usa este armazém, se alguma.
fn dona<'a>(contas: &'a [Conta], achar: impl Fn(&Armazem) -> bool) -> Option<&'a Conta> {
    contas.iter().find(|c| c.armazens.iter().any(&achar))
}

/// A escolha e a conta atual de um processo de IA, pelo ambiente dele.
pub fn conta_do_processo(pid: u32, agente: &str, contas: &[Conta]) -> (String, Option<String>) {
    let ambiente = processos::ambiente(pid).unwrap_or_default();
    let var = |nome: &str| -> Option<String> {
        ambiente.iter().find(|(n, _)| if cfg!(windows) { n.eq_ignore_ascii_case(nome) } else { n == nome }).map(|(_, v)| v.clone())
    };
    conta_do_ambiente(var, agente, contas)
}

/// O mesmo, pelo ambiente `var` (o valor de uma variável): o de um processo que roda, ou o desta subida
/// (`rodar::conta_desligada`).
pub fn conta_do_ambiente(var: impl Fn(&str) -> Option<String>, agente: &str, contas: &[Conta]) -> (String, Option<String>) {
    let var = |nome: &str| var(nome).filter(|v| !v.is_empty());
    let marcada = var("KEEP_IA_ESCOLHA").or_else(|| var("CLAUDE_KIT_CONTA")).filter(|c| chave_valida(c));
    if agente == "codex" {
        let home = var("CODEX_HOME");
        let atual = match &home {
            Some(h) => dona(contas, |a| matches!(a, Armazem::Codex { home: x, .. } if mesma_pasta(x, Path::new(h)))),
            None => dona(contas, |a| matches!(a, Armazem::Codex { principal: true, .. })),
        }
        .map(|c| c.order_key.clone());
        let escolha = marcada.or_else(|| atual.clone()).unwrap_or_else(|| "gpt:principal".into());
        return (escolha, atual);
    }
    let fixa = var("CLAUDE_SECURESTORAGE_CONFIG_DIR");
    // O armazém da aba (`quente.rs`): a conta muda com o processo vivo, e é o
    // estado dele que diz qual é — o ambiente diz só a de quando subiu.
    if let Some((_, r)) = fixa.as_deref().and_then(|p| crate::quente::registro_da_pasta(Path::new(p))) {
        let atual = contas
            .iter()
            .find(|c| c.engine == Motor::Claude && c.key == r.dono)
            .map(|c| c.order_key.clone())
            .or_else(|| (!r.conta.is_empty()).then(|| r.conta.clone()));
        let escolha = if r.escolha == SEGUIR_ORDEM || !chave_valida(&r.escolha) {
            SEGUIR_ORDEM.to_string()
        } else {
            contas::achar(contas, &r.escolha).map(|c| c.order_key.clone()).unwrap_or(r.escolha.clone())
        };
        return (escolha, atual);
    }
    // O login global mora na `~/.claude`: o Claude com outra pasta de configuração (um de teste, com casa própria) usa
    // o login dela, que o Keep não conhece (09/12/2026: um assim "seguia na IA·3, desligada").
    let config_global = var("CLAUDE_CONFIG_DIR").is_none_or(|d| mesma_pasta(Path::new(&d), &crate::caminhos::claude()));
    let atual = match &fixa {
        Some(p) => dona(contas, |a| matches!(a, Armazem::Fixa { pasta } if mesma_pasta(pasta, Path::new(p)))),
        None if config_global => dona(contas, |a| matches!(a, Armazem::Global)),
        None => None,
    }
    .filter(|c| c.engine == Motor::Claude)
    .map(|c| c.order_key.clone());
    let escolha = match (marcada, &fixa) {
        (Some(m), _) => m,
        // Uma pasta própria sem marca: a aba foi presa nessa conta.
        (None, Some(_)) => atual.clone().unwrap_or_else(|| SEGUIR_ORDEM.into()),
        (None, None) => SEGUIR_ORDEM.into(),
    };
    (escolha, atual)
}

/// Diferença, em segundos, até a qual um recomeço dito pela statusLine e o
/// medido no rodapé são o mesmo: os dois vêm do serviço, mas por caminhos
/// diferentes, e um pode vir arredondado.
const FOLGA_RECOMECO: f64 = 120.0;

/// A conta dona destes limites (o `rate_limits` da statusLine), pelos
/// recomeços das janelas de 5 h e da semana medidos de cada conta do Claude:
/// a única cujas janelas comparáveis casam todas. Nenhuma ou mais de uma,
/// nada — sem prova não se afirma.
pub fn conta_dos_limites(limites: &serde_json::Value, linhas: &[Linha]) -> Option<String> {
    let recomeco = |nome: &str| limites.get(nome)?.get("resets_at")?.as_f64();
    let ditas = [("5h", recomeco("five_hour")), ("7d", recomeco("seven_day"))];
    let mut achadas = linhas.iter().filter(|l| l.account.engine == Motor::Claude).filter(|l| {
        let Some(leitura) = &l.reading else { return false };
        let mut comparadas = 0;
        for (rotulo, dita) in ditas {
            let Some(dita) = dita else { continue };
            let Some(medida) = leitura.windows.iter().find(|j| j.label == rotulo).and_then(|j| j.resets_at) else {
                continue;
            };
            if (dita - medida).abs() > FOLGA_RECOMECO {
                return false;
            }
            comparadas += 1;
        }
        comparadas > 0
    });
    let achada = achadas.next()?;
    achadas.next().is_none().then(|| achada.account.order_key.clone())
}

/// A conta em que o Claude `pid` respondeu por último: a statusLine da aba
/// dele, gravada depois que ele nasceu (a de um Claude anterior na mesma
/// aba não vale). Se a conta trocada a quente já passou da janela do cache de
/// login e o Claude não respondeu desde então, os limites são os de antes da
/// troca e nada se afirma: a próxima fala já sai na conta nova.
fn conta_provada(pid: u32, linhas: &[Linha], atual: Option<&str>) -> Option<String> {
    let entrada = statusline_do_processo(pid)?;
    let conta = conta_dos_limites(entrada.get("rate_limits")?, linhas)?;
    if atual.is_some_and(|a| a != conta) {
        let valida_desde = crate::quente::registro_do_processo(pid)?.1.em + crate::quente::CACHE_LOGIN_MS;
        let transcrito = entrada.get("transcript_path").and_then(|t| t.as_str());
        if crate::quente::agora() >= valida_desde && !transcrito.is_some_and(|t| respondeu_depois(Path::new(t), valida_desde)) {
            return None;
        }
    }
    Some(conta)
}

/// A statusLine da aba do Claude `pid`, gravada depois que ele nasceu (a de um Claude anterior na mesma aba não vale).
fn statusline_do_processo(pid: u32) -> Option<serde_json::Value> {
    let shell = statusline::shell_da_aba(pid)?;
    let arquivo = statusline::pasta().join(format!("{shell}.json"));
    let gravado = std::fs::metadata(&arquivo).ok()?.modified().ok()?;
    let gravado_ms = gravado.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as u64;
    if processos::inicio_ms(pid).is_none_or(|nasceu| gravado_ms < nasceu) {
        return None;
    }
    serde_json::from_slice(&std::fs::read(&arquivo).ok()?).ok()
}

/// A conversa do Claude `pid` na aba dele: a transcrição e o id, como a statusLine da aba os diz. Sem statusLine (o
/// Claude ainda não respondeu, ou é anterior a ela), nenhuma.
pub fn conversa_do_claude(pid: u32) -> Option<(String, String)> {
    let e = statusline_do_processo(pid)?;
    let transcricao = e.get("transcript_path")?.as_str()?.to_string();
    let sessao = e.get("session_id")?.as_str()?.to_string();
    Some((transcricao, sessao))
}

/// O modelo da conversa do Claude `pid`, pela statusLine dela.
fn modelo_em_uso(pid: u32) -> Option<String> {
    statusline_do_processo(pid).and_then(|e| e.get("model")?.get("id")?.as_str().map(String::from))
}

/// Se a conversa do Claude `pid` está no Fable, pelo modelo da statusLine dela. Sem statusLine, não.
pub fn no_fable(pid: u32) -> bool {
    modelo_em_uso(pid).is_some_and(|m| crate::modelos::familia(&m) == Some("fable"))
}

/// Os parâmetros com que a IA `pid` sobe da próxima vez: os da linha dela, na versão do modelo que ela usa agora.
/// `None` se a linha não se lê.
pub fn parametros(agente: &str, pid: u32) -> Option<Vec<String>> {
    let mut argv = processos::argv(pid)?;
    if let Some(m) = (agente == "claude").then(|| modelo_em_uso(pid)).flatten() {
        argv = crate::modelos::com_a_versao_em_uso(argv, &m);
    }
    Some(crate::linha::parametros(agente, &argv))
}

/// Se o transcrito tem fala do Claude depois de `desde_ms` (lê só o fim).
fn respondeu_depois(transcrito: &Path, desde_ms: u64) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(transcrito) else { return false };
    let fim = f.metadata().map(|m| m.len()).unwrap_or(0);
    if f.seek(SeekFrom::Start(fim.saturating_sub(262_144))).is_err() {
        return false;
    }
    let mut bytes = Vec::new();
    if f.read_to_end(&mut bytes).is_err() {
        return false;
    }
    // O corte pode partir um caractere ao meio; a conversão com perda guarda as linhas inteiras.
    String::from_utf8_lossy(&bytes).lines().filter(|l| l.contains("\"type\":\"assistant\"")).any(|l| {
        serde_json::from_str::<serde_json::Value>(l)
            .ok()
            .and_then(|v| v.get("timestamp")?.as_str().and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok()))
            .is_some_and(|t| t.timestamp_millis() as u64 >= desde_ms)
    })
}

/// A conversa de um processo de IA.
pub fn conversa_do_processo(pid: u32, agente: &str) -> Option<String> {
    if agente == "claude" {
        if let Some(s) = sessoes::sessao_claude(pid) {
            return Some(s.id);
        }
        return processos::argv(pid).and_then(|a| sessoes::id_claude_do_argv(&a));
    }
    processos::argv(pid).and_then(|a| sessoes::id_codex_do_argv(&a))
}

/// O Claude ou o Codex que segura o terminal de cada aba viva: (workspace,
/// aba, agente, pid), sem perguntar nada das contas.
pub fn agentes(r: &Retrato) -> Vec<(String, u32, &'static str, u32)> {
    let vinculos = vinculo::vincular(r);
    let mut lista: Option<Vec<processos::Processo>> = None;
    let mut saida = Vec::new();
    for a in &r.abas {
        if a.info.finished {
            continue;
        }
        let prog = tela::programa(&a.info.command);
        let Some(v) = vinculos.get(&(a.ws.clone(), a.info.id)) else { continue };
        let (agente, pid) = match prog.agente() {
            Some(agente) => (agente, v.frente),
            // O keepd diz "zsh" de uma aba em que a IA roda com um filho dela na
            // frente (um servidor MCP, um php) — e o exato também, numa aba que
            // vem de antes (duas do usuário, de uma semana, diziam "zsh" com o
            // Claude como processo da frente: nada as via, nem o zzz): vale a IA
            // do shell. Com o shell na frente não há o que procurar.
            None if matches!(prog, tela::Programa::Shell(_)) && v.frente != v.shell => {
                let lista = lista.get_or_insert_with(processos::todos);
                match ia_na_frente(lista, v.shell, v.frente) {
                    Some(achada) => achada,
                    None => continue,
                }
            }
            None => continue,
        };
        saida.push((a.ws.clone(), a.info.id, agente, pid));
    }
    saida
}

/// Toda aba com Claude ou Codex vivo, a partir de uma lista do daemon.
pub fn das_abas(r: &Retrato, contas: &[Conta]) -> Vec<IaAba> {
    let mut linhas: Option<Vec<Linha>> = None;
    let mut saida = Vec::new();
    for (workspace, aba, agente, pid) in agentes(r) {
        let (conta, atual) = conta_do_processo(pid, agente, contas);
        let provada = if agente == "claude" {
            conta_provada(pid, linhas.get_or_insert_with(|| crate::uso::em_cache_de(contas)), atual.as_deref())
        } else {
            None
        };
        saida.push(IaAba {
            workspace,
            aba,
            agente: agente.into(),
            conta,
            atual,
            // O vínculo do exato vem do daemon (`List3`); sem ele, deduzido.
            vinculo: if r.exato { "exato" } else { "provavel" }.into(),
            pid,
            conversa: conversa_do_processo(pid, agente),
            provada,
        });
    }
    saida
}

/// O Claude ou o Codex debaixo de `shell` que segura o terminal: ele mesmo
/// na frente, ou um ancestral do processo da frente. Com o shell no prompt,
/// nenhum.
fn ia_na_frente(lista: &[processos::Processo], shell: u32, frente: u32) -> Option<(&'static str, u32)> {
    if frente == shell {
        return None;
    }
    let debaixo = processos::descendentes_em(lista, shell);
    if !debaixo.contains(&frente) {
        return None;
    }
    // Sobe da frente até o shell: o primeiro Claude ou Codex do caminho.
    let mut atual = frente;
    for _ in 0..64 {
        if atual == shell || atual == 0 {
            return None;
        }
        let p = lista.iter().find(|p| p.pid == atual)?;
        let nomes = [Some(p.nome.clone()), processos::programa(atual)];
        for n in nomes.into_iter().flatten() {
            if let Some(agente) = tela::programa(&n).agente() {
                return Some((agente, atual));
            }
        }
        atual = p.ppid;
    }
    None
}

/// `keep ia abas`: a lista do daemon e a IA de cada aba.
pub fn ler() -> Result<(Retrato, Vec<IaAba>), String> {
    let r = daemon::listar()?;
    let contas = contas::listar(false);
    let ia = das_abas(&r, &contas);
    Ok((r, ia))
}

#[cfg(test)]
pub(crate) mod testes {
    use super::*;

    #[test]
    fn a_ia_do_shell_e_a_que_segura_o_terminal() {
        // Números altos: nenhum processo de verdade.
        let p = |pid: u32, ppid: u32, nome: &str| processos::Processo { pid, ppid, nome: nome.into(), inicio_ms: 0 };
        let lista = vec![p(4_000_010, 1, "zsh"), p(4_000_011, 4_000_010, "claude"), p(4_000_012, 4_000_011, "php")];
        assert_eq!(ia_na_frente(&lista, 4_000_010, 4_000_012), Some(("claude", 4_000_011)));
        assert_eq!(ia_na_frente(&lista, 4_000_010, 4_000_011), Some(("claude", 4_000_011)));
        // O shell no prompt, ou uma frente de fora da árvore dele: nenhuma.
        assert_eq!(ia_na_frente(&lista, 4_000_010, 4_000_010), None);
        assert_eq!(ia_na_frente(&lista, 4_000_010, 4_000_099), None);
        let sem_ia = vec![p(4_000_010, 1, "zsh"), p(4_000_013, 4_000_010, "vim")];
        assert_eq!(ia_na_frente(&sem_ia, 4_000_010, 4_000_013), None);
    }

    #[test]
    fn respondeu_depois_olha_so_a_fala_do_claude_posterior_a_troca() {
        let dir = tempfile::tempdir().unwrap();
        let t = dir.path().join("c.jsonl");
        // 2026-10-28T13:37:26Z = 1793194646 s; o /mcp local depois dela não conta.
        std::fs::write(
            &t,
            concat!(
                "{\"type\":\"assistant\",\"timestamp\":\"2026-10-28T13:37:26.460Z\"}\n",
                "{\"type\":\"user\",\"timestamp\":\"2026-10-28T13:38:06.484Z\"}\n"
            ),
        )
        .unwrap();
        assert!(respondeu_depois(&t, 1_793_194_640_000));
        assert!(!respondeu_depois(&t, 1_793_194_700_000));
        assert!(!respondeu_depois(&dir.path().join("nao-existe"), 0));
    }

    pub(crate) fn linha(motor: Motor, ordem: &str, janelas: &[(&str, f64)]) -> Linha {
        Linha {
            account: Conta {
                engine: motor,
                key: ordem.into(),
                alias: ordem.into(),
                aliases: vec![],
                email: None,
                plan: None,
                is_active: false,
                is_preferred: false,
                warning: None,
                order_key: ordem.into(),
                has_token: true,
                armazens: vec![],
                token: None,
                roda: true,
                weekly_cap: None,
                minutes_per_percent: None,
                off: false,
                fable_off: false,
            },
            reading: Some(crate::uso::Leitura {
                windows: janelas
                    .iter()
                    .map(|(l, r)| crate::uso::Janela { label: (*l).into(), title: String::new(), percent: 1.0, resets_at: Some(*r) })
                    .collect(),
                limit_reached: false,
            }),
            measured_at: None,
            problem: None,
        }
    }

    #[test]
    fn a_conta_provada_e_a_unica_cujos_recomecos_casam() {
        // Os números da troca de 13/10/2026: IA·1 e IA·2 com recomeços diferentes.
        let linhas = vec![
            linha(Motor::Claude, "claude:principal", &[("5h", 1_791_925_200.0), ("7d", 1_792_404_000.0)]),
            linha(Motor::Claude, "claude:reserva", &[("5h", 1_791_923_400.0), ("7d", 1_792_018_800.0)]),
            linha(Motor::Codex, "gpt:principal", &[("7d", 1_792_018_800.0)]),
        ];
        let limites = |cinco: Option<f64>, sete: Option<f64>| {
            let mut v = serde_json::json!({});
            if let Some(r) = cinco {
                v["five_hour"] = serde_json::json!({"used_percentage": 2, "resets_at": r});
            }
            if let Some(r) = sete {
                v["seven_day"] = serde_json::json!({"used_percentage": 21, "resets_at": r});
            }
            v
        };
        let prova = |c, s| conta_dos_limites(&limites(c, s), &linhas);
        assert_eq!(prova(Some(1_791_923_400.0), Some(1_792_018_800.0)).as_deref(), Some("claude:reserva"));
        assert_eq!(prova(Some(1_791_925_200.0), Some(1_792_404_000.0)).as_deref(), Some("claude:principal"));
        // Só a semana, e com o arredondamento de um minuto: basta.
        assert_eq!(prova(None, Some(1_792_404_060.0)).as_deref(), Some("claude:principal"));
        // Uma janela de cada conta: nenhuma casa todas.
        assert_eq!(prova(Some(1_791_925_200.0), Some(1_792_018_800.0)), None);
        // Uma janela que recomeçou depois da medição: nada casa, nada se afirma.
        assert_eq!(prova(Some(1_791_941_400.0), None), None);
        // Sem janela nenhuma, nada.
        assert_eq!(prova(None, None), None);
        // Duas contas com os mesmos recomeços: ambíguo, nada (e o Codex não entra).
        let gemeas = vec![
            linha(Motor::Claude, "claude:a", &[("7d", 1_792_018_800.0)]),
            linha(Motor::Claude, "claude:b", &[("7d", 1_792_018_800.0)]),
        ];
        assert_eq!(conta_dos_limites(&limites(None, Some(1_792_018_800.0)), &gemeas), None);
    }

    #[test]
    fn o_claude_na_frente_de_um_shell_que_o_daemon_chama_de_zsh_e_achado() {
        let p = |pid, ppid, nome: &str| processos::Processo { pid, ppid, nome: nome.into(), inicio_ms: 0 };
        // keepd → zsh (100) → claude (101), e o servidor MCP dele (102) segurando o terminal
        let lista = [p(1, 0, "keepd"), p(100, 1, "zsh"), p(101, 100, "claude"), p(102, 101, "node")];
        assert_eq!(ia_na_frente(&lista, 100, 101), Some(("claude", 101)));
        assert_eq!(ia_na_frente(&lista, 100, 102), Some(("claude", 101)), "a IA é o primeiro do caminho");
        // a versão do Claude também é o nome do arquivo que roda
        let versao = [p(100, 1, "zsh"), p(101, 100, "2.1.310")];
        assert_eq!(ia_na_frente(&versao, 100, 101), Some(("claude", 101)));
        // sem IA no caminho, ou com o shell na frente: nada
        let so_php = [p(100, 1, "zsh"), p(101, 100, "php")];
        assert_eq!(ia_na_frente(&so_php, 100, 101), None);
        assert_eq!(ia_na_frente(&lista, 100, 100), None);
    }

    #[test]
    fn chaves() {
        assert!(chave_valida("claude:ordem"));
        assert!(chave_valida("gpt:principal"));
        assert!(!chave_valida("claude:"));
        assert!(!chave_valida("claude:a/b"));
        assert!(!chave_valida("outro:x"));
    }

    #[test]
    fn a_conta_sai_do_ambiente_do_processo() {
        let c = crate::contas::testes::casa("abas");
        crate::contas::testes::perfis(&[("G", "u-1", "ana@x.com"), ("F", "u-2", "bia@y.com")]);
        c.global("G", "r");
        let fixa = c.fixa("k-2", Some(("F", "r")), Some(("bia", "bia@y.com", "u-2")));
        c.codex(&c.raiz.join(".codex"), "ana@x.com", "acct-1");
        let contas = crate::contas::listar(true);
        let filho = |vars: &[(&str, &str)]| {
            let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
            cmd.args(["--exact", "processos::testes::dorminhoco", "--ignored", "-q"])
                .env("KEEP_IA_TESTE_PROCESSO", "1")
                .env_remove("CLAUDE_SECURESTORAGE_CONFIG_DIR")
                .env_remove("CODEX_HOME")
                .env_remove("KEEP_IA_ESCOLHA")
                .env_remove("CLAUDE_KIT_CONTA")
                .env_remove("CLAUDE_CONFIG_DIR")
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null());
            for (n, v) in vars {
                cmd.env(n, v);
            }
            let f = cmd.spawn().unwrap();
            for _ in 0..100 {
                if processos::variavel(f.id(), "KEEP_IA_TESTE_PROCESSO").is_some() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
            f
        };
        let mut a = filho(&[]);
        assert_eq!(conta_do_processo(a.id(), "claude", &contas), ("claude:ordem".into(), Some("claude:ana".into())));
        let pasta = fixa.to_string_lossy().into_owned();
        let mut b = filho(&[("CLAUDE_SECURESTORAGE_CONFIG_DIR", &pasta)]);
        assert_eq!(conta_do_processo(b.id(), "claude", &contas), ("claude:bia".into(), Some("claude:bia".into())));
        let mut d = filho(&[("CLAUDE_SECURESTORAGE_CONFIG_DIR", &pasta), ("KEEP_IA_ESCOLHA", "claude:ordem")]);
        assert_eq!(conta_do_processo(d.id(), "claude", &contas), ("claude:ordem".into(), Some("claude:bia".into())));
        let mut e = filho(&[("KEEP_IA_ESCOLHA", "claude:ordem")]);
        assert_eq!(conta_do_processo(e.id(), "codex", &contas), ("claude:ordem".into(), Some("gpt:principal".into())));
        for p in [&mut a, &mut b, &mut d, &mut e] {
            p.kill().ok();
            p.wait().ok();
        }
        // Sem armazém da aba, o login global só com a pasta de configuração da `~/.claude`: com outra (09/12/2026, um
        // Claude de teste com casa própria), a conta é a do login dela, que o Keep não conhece.
        let amb = |pares: Vec<(&'static str, String)>| move |n: &str| pares.iter().find(|(k, _)| *k == n).map(|(_, v)| v.clone());
        let global = crate::caminhos::claude().to_string_lossy().into_owned();
        assert_eq!(conta_do_ambiente(amb(vec![("CLAUDE_CONFIG_DIR", global)]), "claude", &contas).1, Some("claude:ana".into()));
        let outra = c.raiz.join("teste").join("cfg").to_string_lossy().into_owned();
        assert_eq!(conta_do_ambiente(amb(vec![("CLAUDE_CONFIG_DIR", outra.clone())]), "claude", &contas), ("claude:ordem".into(), None));
        let com_armazem = vec![("CLAUDE_CONFIG_DIR", outra), ("CLAUDE_SECURESTORAGE_CONFIG_DIR", pasta.clone())];
        assert_eq!(conta_do_ambiente(amb(com_armazem), "claude", &contas).1, Some("claude:bia".into()), "a IA presa segue no armazém");
    }
}
