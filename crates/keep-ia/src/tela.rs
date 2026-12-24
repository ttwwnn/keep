//! O que a tela de uma aba diz: qual programa roda, se ele está livre,
//! trabalhando, com uma pergunta aberta ou com texto na caixa, se há
//! trabalho em segundo plano, se ele parou no limite da conta, e o id da
//! conversa que o Claude e o Codex imprimem ao sair.
//!
//! As regras são as do kit, que as aprendeu com as telas do Claude Code
//! (2.1.28x) e do Codex (0.15x): a leitura da tela é um indício, e quem
//! tem como provar (a sessão do Claude, o daemon do Codex) é consultado antes.

use regex::Regex;
use std::sync::OnceLock;

/// O que segura o terminal de uma aba.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Programa {
    /// Um shell no prompt; o nome diz a sintaxe da linha a digitar.
    Shell(String),
    Claude,
    Codex,
    Outro(String),
    /// O daemon não disse (antigo, ou a aba acabou de abrir).
    Desconhecido,
}

pub const SHELLS: &[&str] = &[
    "zsh", "bash", "fish", "sh", "dash", "ksh", "tcsh", "csh", "nu", "login", "pwsh", "powershell", "cmd",
];

/// Pelo nome do processo da frente (o `command` do daemon).
pub fn programa(comando: &str) -> Programa {
    let nome = comando.strip_prefix('-').unwrap_or(comando);
    let nome = nome.strip_suffix(".exe").unwrap_or(nome).to_ascii_lowercase();
    if nome.is_empty() {
        return Programa::Desconhecido;
    }
    if SHELLS.contains(&nome.as_str()) {
        return Programa::Shell(nome);
    }
    if nome == "claude" || versao(&nome) {
        // O instalador do Claude guarda cada versão num arquivo com o nome
        // dela, e o processo se chama como o arquivo.
        return Programa::Claude;
    }
    if nome == "codex" {
        return Programa::Codex;
    }
    Programa::Outro(nome)
}

fn versao(nome: &str) -> bool {
    let partes: Vec<&str> = nome.split('.').collect();
    partes.len() >= 2 && partes.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

impl Programa {
    /// `claude` ou `codex`, para quem roda uma IA.
    pub fn agente(&self) -> Option<&'static str> {
        match self {
            Programa::Claude => Some("claude"),
            Programa::Codex => Some("codex"),
            _ => None,
        }
    }
}

// ------------------------------------------------------------- as linhas

/// A tela em VT (`PreviewVt`) em linhas, com o SGR guardado e o resto das
/// sequências fora. As linhas vêm separadas por `\r\n`.
pub fn linhas_vt(vt: &str) -> Vec<String> {
    // Depois das linhas, o keepd reescreve cada link sobre ele mesmo (`keep_vt`, `hyperlinks`): não é texto a mais.
    static LINKS: OnceLock<Regex> = OnceLock::new();
    let vt = re(r"\x1b\[\d+;\d+H\x1b\[0m\x1b\]8;;", &LINKS).find(vt).map_or(vt, |m| &vt[..m.start()]);
    let mut saida = String::with_capacity(vt.len());
    let mut it = vt.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\x1b' => match it.next() {
                Some('[') => {
                    let mut seq = String::from("\x1b[");
                    let mut privado = false;
                    let mut fim = None;
                    for d in it.by_ref() {
                        seq.push(d);
                        if ('\x40'..='\x7e').contains(&d) {
                            fim = Some(d);
                            break;
                        }
                        if matches!(d, '<' | '=' | '>' | '?') {
                            privado = true;
                        }
                    }
                    // Só o SGR de verdade fica: `\x1b[>4m` é outra coisa.
                    if fim == Some('m') && !privado {
                        saida.push_str(&seq);
                    }
                }
                Some(']') | Some('P') | Some('_') | Some('^') => {
                    // OSC, DCS, APC, PM: até o BEL ou o ST.
                    while let Some(d) = it.next() {
                        if d == '\x07' {
                            break;
                        }
                        if d == '\x1b' {
                            if it.peek() == Some(&'\\') {
                                it.next();
                            }
                            break;
                        }
                    }
                }
                Some('(') | Some(')') | Some('*') | Some('+') => {
                    it.next();
                }
                _ => {}
            },
            '\r' => {}
            _ => saida.push(c),
        }
    }
    saida.split('\n').map(str::to_string).collect()
}

fn re(padrao: &'static str, guarda: &'static OnceLock<Regex>) -> &'static Regex {
    guarda.get_or_init(|| Regex::new(padrao).expect("regex válida"))
}

/// A linha sem cor.
pub fn sem_cor(linha: &str) -> String {
    static R: OnceLock<Regex> = OnceLock::new();
    re(r"\x1b\[[0-9;:]*m", &R).replace_all(linha, "").into_owned()
}

/// A linha sem cor e sem o texto esmaecido (SGR 2): a sugestão cinza da
/// caixa vazia do Claude e do Codex parece texto digitado sem as cores. A
/// primeira letra dela, sob o cursor que o Claude desenha, vem invertida.
pub fn sem_esmaecido(linha: &str) -> String {
    static R: OnceLock<Regex> = OnceLock::new();
    static CURSOR: OnceLock<Regex> = OnceLock::new();
    let linha = &*re(r"\x1b\[7m[^\x1b]\x1b\[0m\x1b\[2m", &CURSOR).replace_all(linha, "\x1b[2m");
    let sgr = re(r"\x1b\[([0-9;:]*)m", &R);
    let mut saida = String::new();
    let mut fraco = false;
    let mut pos = 0;
    for m in sgr.captures_iter(linha) {
        let tudo = m.get(0).expect("o casamento inteiro");
        if !fraco {
            saida.push_str(&linha[pos..tudo.start()]);
        }
        let codigos = m.get(1).map(|c| c.as_str()).unwrap_or("");
        let codigos = if codigos.is_empty() { "0" } else { codigos };
        for cod in codigos.replace(':', ";").split(';') {
            match cod {
                "" | "0" | "22" => fraco = false,
                "2" => fraco = true,
                _ => {}
            }
        }
        pos = tudo.end();
    }
    if !fraco {
        saida.push_str(&linha[pos..]);
    }
    saida
}

/// As linhas da tela, sem cor e sem cor nem esmaecido, com o espaço
/// inseparável que o Claude põe depois do ❯ trocado por um espaço.
pub fn as_duas(vt: &str) -> (Vec<String>, Vec<String>) {
    let brutas = linhas_vt(vt);
    let linhas = brutas.iter().map(|l| sem_cor(l).replace('\u{a0}', " ")).collect();
    let limpas = brutas.iter().map(|l| sem_esmaecido(l).replace('\u{a0}', " ")).collect();
    (linhas, limpas)
}

// -------------------------------------------------------------- situação

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Estado {
    Livre,
    Ocupada,
    Dialogo,
    Digitado,
}

fn tira(l: &str, chars: &[char]) -> String {
    l.trim_matches(|c| chars.contains(&c)).to_string()
}

/// Como a tela do Claude ou do Codex está: livre (caixa vazia), ocupada
/// (trabalhando, ou sem a caixa à vista), diálogo (pergunta aberta) ou
/// digitado (texto na caixa). Com o detalhe para mostrar.
pub fn situacao(prog: &Programa, linhas: &[String], limpas: &[String]) -> (Estado, String) {
    static LISTA: OnceLock<Regex> = OnceLock::new();
    static CURSOR: OnceLock<Regex> = OnceLock::new();
    let lista = re(r"^\s*\d+\.", &LISTA);
    let cursor_em_lista = re(r"[❯›»]\s*\d+[.)]", &CURSOR);
    let marcas: &[&str] = if *prog == Programa::Claude { &["❯"] } else { &["»", "›"] };
    let mut entradas: Vec<(usize, &str)> = Vec::new();
    for (i, l) in linhas.iter().enumerate() {
        let aparada = l.trim_start_matches([' ', '│', '\t']);
        for m in marcas {
            if aparada.starts_with(m) {
                let depois = l.split_once(m).map(|(_, d)| d).unwrap_or("");
                if !lista.is_match(depois) {
                    entradas.push((i, m));
                }
            }
        }
    }
    let base: &[String] = match entradas.last() {
        Some((i, _)) => &linhas[i + 1..],
        None => linhas,
    };
    let fim: Vec<&String> = {
        let v: Vec<&String> = base.iter().filter(|l| !l.trim().is_empty()).collect();
        let n = v.len();
        v.into_iter().skip(n.saturating_sub(10)).collect()
    };
    let baixo = fim.iter().map(|l| l.as_str()).collect::<Vec<_>>().join(" ").to_lowercase();
    let mut fim_conversa = entradas.last().map(|(i, _)| *i).unwrap_or(0);
    let mut fila_codex = false;
    if *prog == Programa::Codex {
        let filas: Vec<usize> = linhas[..fim_conversa]
            .iter()
            .enumerate()
            .filter(|(_, l)| l.starts_with("• Messages to be submitted after next tool call"))
            .map(|(i, _)| i)
            .collect();
        if let Some(&f) = filas.last() {
            if linhas[f + 1..fim_conversa].iter().all(|l| l.trim().is_empty() || l.starts_with(char::is_whitespace)) {
                // O rodapé tem mensagens DO USUÁRIO na fila, não uma resposta.
                fila_codex = true;
                fim_conversa = f;
            }
        }
    }
    let mut acima: Vec<String> = linhas[..fim_conversa]
        .iter()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty() && !l.starts_with(&"─".repeat(12)))
        .collect();
    while *prog == Programa::Codex && acima.last().is_some_and(|l| l.starts_with("└ ")) {
        acima.pop();
    }
    // A espera do limite debaixo da caixa ("… · esc to cancel") não é pergunta: o Claude segue sozinho, ou o `keep
    // continuar` o segue, quando o limite volta (12/12/2026: a aba ficou laranja, com a mão, sem pergunta nenhuma).
    if espera_limite(linhas) && !dialogo_limite(linhas) {
        return (Estado::Ocupada, "aguardando o limite de uso".into());
    }
    let perguntas =
        ["esc to cancel", "enter to confirm", "enter continue", "esc back", "enter to submit", "enter submit", "trust this folder"];
    let fim_junto = fim.iter().map(|l| l.as_str()).collect::<Vec<_>>().join(" ");
    if perguntas.iter().any(|p| baixo.contains(p)) || cursor_em_lista.is_match(&fim_junto) {
        return (Estado::Dialogo, "com uma pergunta aberta".into());
    }
    if fila_codex
        || baixo.contains("esc to interrupt")
        || acima.last().is_some_and(|l| l.to_lowercase().contains("esc to interrupt"))
    {
        return (Estado::Ocupada, "trabalhando".into());
    }
    if *prog == Programa::Codex
        && acima.last().is_some_and(|l| l.ends_with('?') && !l.starts_with(['>', '$', '↳', '›', '»']))
    {
        let mensagens: Vec<usize> =
            linhas[..fim_conversa].iter().enumerate().filter(|(_, l)| l.starts_with("• ")).map(|(i, _)| i).collect();
        let usuario = linhas[..fim_conversa]
            .iter()
            .enumerate()
            .filter(|(_, l)| l.starts_with('›') || l.starts_with('»'))
            .map(|(i, _)| i as isize)
            .max()
            .unwrap_or(-1);
        if let Some(&ultima) = mensagens.last() {
            let cercas = linhas[ultima..fim_conversa].iter().filter(|l| l.trim().starts_with("```")).count();
            if ultima as isize > usuario && cercas % 2 == 0 {
                return (Estado::Dialogo, "com uma pergunta aberta".into());
            }
        }
    }
    let Some(&(i, marca)) = entradas.last() else {
        return (Estado::Ocupada, "sem a caixa de texto à vista".into());
    };
    let digitado = limpas
        .get(i)
        .and_then(|l| l.split_once(marca).map(|(_, d)| tira(d, &[' ', '│', '\t'])))
        .unwrap_or_default();
    if !digitado.is_empty() {
        let curto: String = digitado.chars().take(30).collect();
        return (Estado::Digitado, format!("há texto na caixa (“{curto}”)"));
    }
    (Estado::Livre, String::new())
}

// ------------------------------------------------- trabalho em segundo plano

/// O que o rodapé do Claude conta em segundo plano ("2 shells", "1 shell, 1
/// monitor"), nas três últimas linhas com texto. O "← for agents" aparece
/// sempre e não conta. A lista começa no início da linha ou depois de um "·",
/// e a vírgula só a continua: o rascunho da caixa ("❯ revise isso, 2 tasks
/// pendentes") não é rodapé.
pub fn segundo_plano_no_rodape(linhas: &[String]) -> Vec<String> {
    static R: OnceLock<Regex> = OnceLock::new();
    static P: OnceLock<Regex> = OnceLock::new();
    let lista = re(
        r"(?i)(?:^|·)\s*(\d+\s+(?:background\s+)?(?:shell|monitor|agent|subagent|task|workflow|teammate|job|loop)s?\b(?:\s*,\s*\d+\s+(?:background\s+)?(?:shell|monitor|agent|subagent|task|workflow|teammate|job|loop)s?\b)*)",
        &R,
    );
    let pilula = re(r"(?i)(\d+)\s+((?:background\s+)?(?:shell|monitor|agent|subagent|task|workflow|teammate|job|loop)s?)\b", &P);
    let com_texto: Vec<&String> = linhas.iter().filter(|l| !l.trim().is_empty()).collect();
    let mut achados = Vec::new();
    for l in com_texto.iter().skip(com_texto.len().saturating_sub(3)) {
        let l = l.replace('\u{a0}', " ");
        if l.trim_start().starts_with('❯') {
            continue;
        }
        for grupo in lista.captures_iter(&l) {
            for c in pilula.captures_iter(&grupo[1]) {
                if c[1].parse::<u32>().unwrap_or(0) > 0 {
                    achados.push(format!("{} {}", &c[1], &c[2]));
                }
            }
        }
    }
    achados
}

/// A régua de uma caixa de texto ("────", "╭────"), também com o nome da conversa no meio ("──── nome ─").
pub fn e_regua(linha: &str) -> bool {
    static REGUA: OnceLock<Regex> = OnceLock::new();
    re(r"^(?: *[╰╭└┌])?[─━]{3,}", &REGUA).is_match(linha)
}

/// O primeiro sinal da linha, dentro ou fora da borda de uma caixa.
pub fn marca(linha: &str) -> Option<char> {
    linha.trim_start_matches(['│', ' ']).chars().next()
}

/// A caixa de texto do Claude à vista: a linha do ❯ e a da régua que a fecha, como a leem o modo, o rascunho da troca
/// de conta, o `keep geral` e o `keep continuar`. O ❯ logo abaixo da régua é o da caixa; os do
/// histórico e os do próprio rascunho, não. Numa aba estreita, o nome da conversa toma a régua de cima, e só o último
/// traço dela fica (" Nome da conversa… ─"): aí o ❯ tem de estar na primeira coluna, onde o rascunho nunca chega (uma
/// tela destas colada na caixa fica recuada).
pub fn caixa_do_claude(linhas: &[String]) -> Option<(usize, usize)> {
    let abre = |i: usize| {
        let acima = &linhas[i - 1];
        marca(&linhas[i]) == Some('❯') && (e_regua(acima) || (linhas[i].starts_with('❯') && acima.trim_end().ends_with(" ─")))
    };
    let inicio = (1..linhas.len()).rev().find(|&i| abre(i))?;
    let fim = (inicio + 1..linhas.len()).find(|&j| e_regua(&linhas[j]))?;
    Some((inicio, fim))
}

/// O modo de permissão que o rodapé do Claude Code declara, lido como o app do Mac o lê (`ClaudeMode.declared`,
/// apps/macos/Sources/Keep/Model/Snapshots.swift): a primeira linha com texto debaixo da régua que fecha a caixa do
/// prompt (`caixa_do_claude`; um diálogo na frente desenha réguas suas).
/// `plan`, `acceptEdits`, `bypass` (também o don't ask, que o Claude Code pinta igual) ou `auto`; `Some(None)` no modo
/// manual, que não tem cor; `None` quando a tela não diz: sem a caixa ou sem o rodapé dela à vista (numa aba baixa,
/// como a do celular com o teclado aberto, o Claude Code não o desenha).
pub fn modo_no_rodape(linhas: &[String]) -> Option<Option<&'static str>> {
    let (_, fecha) = caixa_do_claude(linhas)?;
    // Uma régua abaixo da caixa é de um diálogo na frente dela.
    if linhas[fecha + 1..].iter().any(|l| e_regua(l.trim())) {
        return None;
    }
    let rodape = linhas[fecha + 1..].iter().map(|l| l.trim()).find(|l| !l.is_empty())?;
    Some(
        [
            ("⏸ plan mode on", "plan"),
            ("⏵⏵ accept edits on", "acceptEdits"),
            ("⏵⏵ bypass permissions on", "bypass"),
            ("⏵⏵ don't ask on", "bypass"),
            ("⏵⏵ auto mode on", "auto"),
        ]
        .into_iter()
        .find(|(dito, _)| rodape.starts_with(dito))
        .map(|(_, modo)| modo),
    )
}

/// A pergunta que o `/exit` abre quando há trabalho em segundo plano:
/// "Background work is running … ❯ 1. Exit and stop tasks / 2. Move to
/// background and exit / 3. Stay". Os números são lidos da tela.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PerguntaDeSaida {
    pub tarefas: Vec<String>,
    pub sair: Option<String>,
    pub ficar: Option<String>,
}

pub fn pergunta_de_saida(linhas: &[String]) -> Option<PerguntaDeSaida> {
    static R: OnceLock<Regex> = OnceLock::new();
    let opcao = re(r"^(\d)\.\s+(.+)$", &R);
    let inicio = linhas.iter().rposition(|l| l.contains("Background work is running"))?;
    let mut tarefas = Vec::new();
    let mut opcoes: Vec<(String, String)> = Vec::new();
    let mut lendo = false;
    for l in &linhas[inicio + 1..] {
        let s = l.replace('\u{a0}', " ");
        let s = s.trim().trim_start_matches(['❯', '›', '>']).trim().to_string();
        if let Some(c) = opcao.captures(&s) {
            opcoes.push((c[2].trim().to_lowercase(), c[1].to_string()));
            lendo = false;
        } else if s.to_lowercase().contains("will stop when you exit") {
            lendo = true;
        } else if lendo && !s.is_empty() {
            tarefas.push(s);
        }
    }
    let acha = |prefixo: &str| opcoes.iter().find(|(t, _)| t.starts_with(prefixo)).map(|(_, n)| n.clone());
    Some(PerguntaDeSaida { tarefas, sair: acha("exit and stop"), ficar: acha("stay") })
}

/// A pergunta que o `/exit` abre quando a conversa tem rascunho de feedback na fila ("You have 1 unsent feedback
/// draft", com "Enter to review & send · Esc to discard and exit" embaixo, ou em minúsculas, como o Claude Code de
/// dezembro de 2026 desenha o rodapé das perguntas), no pé da tela. Depois dela o `/exit` não volta atrás: o Enter
/// abre o envio, e o Esc descarta o rascunho e sai. As linhas vêm com o esmaecido (o rodapé dela é esmaecido).
pub fn rascunho_na_saida(linhas: &[String]) -> bool {
    let fim: Vec<String> = linhas.iter().map(|l| l.trim().to_lowercase()).filter(|l| !l.is_empty()).rev().take(3).collect();
    fim.first().is_some_and(|l| l.contains("esc to discard and exit"))
        && fim.iter().skip(1).any(|l| l.contains("unsent feedback draft"))
}

/// O último pedido enviado foi um `/exit` que não teve efeito: o Claude seguiu na conversa sem escrever nada depois
/// (`⎿` ou `●`), como na aba em que a rodada de memória digitava o `/exit` e fechava a pergunta da saída a cada
/// minuto. Os pedidos são as linhas do `❯`, e a última é a caixa.
pub fn exit_sem_efeito(linhas: &[String]) -> bool {
    let mut pedidos = linhas
        .iter()
        .enumerate()
        .rev()
        .filter_map(|(i, l)| l.trim_start_matches([' ', '│']).strip_prefix('❯').map(|p| (i, p.trim())));
    let (Some((caixa, _)), Some((antes, "/exit"))) = (pedidos.next(), pedidos.next()) else { return false };
    !linhas[antes + 1..caixa].iter().any(|l| l.trim_start().starts_with(['⎿', '●']))
}

/// A pergunta que o `/exit` abre numa conversa que entrou numa worktree ("Exiting worktree session", com "1. Keep
/// worktree" e "2. Remove worktree"): o número de manter. Manter é o que cabe ao Keep: a conversa volta nela ao
/// acordar (`claude --worktree X --resume`), e remover apagaria trabalho (pedido de 23/11/2026: "não era pra eu ter
/// que escolher nada").
pub fn worktree_na_saida(linhas: &[String]) -> Option<String> {
    static R: OnceLock<Regex> = OnceLock::new();
    let opcao = re(r"^(\d)\.\s+(.+)$", &R);
    let inicio = linhas.iter().rposition(|l| l.contains("Exiting worktree session"))?;
    linhas[inicio + 1..].iter().find_map(|l| {
        let s = l.replace('\u{a0}', " ");
        let s = s.trim().trim_start_matches(['❯', '›', '>']).trim();
        let c = opcao.captures(s)?;
        c[2].trim().to_lowercase().starts_with("keep worktree").then(|| c[1].to_string())
    })
}

/// A worktree em que a conversa volta, como o Claude a ensina ao sair dela: `claude --worktree "X" --resume <id>`,
/// ou, sem caber na largura, `claude -w "X" -r <id>`, com as opções com que ele subiu entre o `claude` e a worktree
/// (2.1.337). Sem o `--worktree`, o `--resume` subiria na pasta do repositório, fora dela. Contam as 30 linhas até a
/// última com texto: numa aba alta com a conversa curta, a dica fica no alto da tela, acima de linhas em branco.
pub fn worktree_ao_retomar(linhas: &[String]) -> Option<String> {
    static R: OnceLock<Regex> = OnceLock::new();
    let r = re(r#"\bclaude\s(?:[^\n]*?\s)?(?:--worktree|-w)\s+"?([^"\s]+)"?\s+(?:--resume|-r)\s"#, &R);
    let texto = fim_da_conversa(linhas, 30).join(" ");
    r.captures_iter(&texto).last().map(|c| c[1].to_string())
}

/// Os jobs que a tela diz terem ido para segundo plano ("backgrounded · 7fb66140").
pub fn jobs_na_tela(linhas: &[String]) -> Vec<String> {
    static R: OnceLock<Regex> = OnceLock::new();
    let job = re(r"backgrounded\s+·\s+([0-9a-f]{6,})", &R);
    let texto = fim_da_conversa(linhas, 40).join(" ");
    job.captures_iter(&texto).map(|c| c[1].to_string()).collect()
}

const UUID: &str = r"[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}";

pub fn e_uuid(s: &str) -> bool {
    static R: OnceLock<Regex> = OnceLock::new();
    re(r"^(?i)[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$", &R).is_match(s)
}

/// O id que o Claude (`claude --resume <id>`, com as opções com que subiu no meio e a forma curta `-r <id>`) ou o
/// Codex (`codex resume <id>`) imprime ao sair, o último das 30 linhas até a última com texto.
pub fn id_na_tela(linhas: &[String], agente: &str) -> Option<String> {
    static C: OnceLock<Regex> = OnceLock::new();
    static X: OnceLock<Regex> = OnceLock::new();
    let r = if agente == "claude" {
        C.get_or_init(|| Regex::new(&format!(r"\bclaude\s(?:[^\n]*?\s)?(?:--resume|-r)\s+({UUID})")).unwrap())
    } else {
        X.get_or_init(|| Regex::new(&format!(r"codex\s+resume\s+({UUID})")).unwrap())
    };
    let texto = fim_da_conversa(linhas, 30).join(" ");
    r.captures_iter(&texto).last().map(|c| c[1].to_string())
}

// ----------------------------------------------------------------- a conversa do Codex

/// O nome que o Codex (0.173) dá à conversa, escrito no rodapé debaixo da caixa, depois da pasta (`GPT-6-Astra xhigh
/// · ~ · Recupere a conversa`): o que acha o arquivo dela (`keep_conversa::codex_source`). Nenhum antes de ele dar
/// nome. A mesma leitura dos apps (Windows: `aiStatus.ts`, `readCodexModel`; Mac: `ClaudeStatus.swift`): vale o
/// primeiro rodapé debaixo da última caixa, que é a linha que começa por `›` ou `»` sem ser uma opção numerada.
pub fn conversa_do_codex(linhas: &[String]) -> Option<String> {
    static RODAPE: OnceLock<Regex> = OnceLock::new();
    static SEM_ESFORCO: OnceLock<Regex> = OnceLock::new();
    static OPCAO: OnceLock<Regex> = OnceLock::new();
    // `gpt-6.1-sol high · 100% context left`, `gpt-5.2-codex xhigh fast · 80% left · ~/proj`
    let rodape = re(
        r"(?i)^([A-Za-z][\w.:/-]*)\s+(?:minimal|low|medium|high|xhigh|max|ultra|none)(?:\s+fast)?(?:\s*·|\s{2,}|\s*$)",
        &RODAPE,
    );
    // `gpt-4.1 · 100% context left`: um modelo sem esforço a dizer
    let sem_esforco = re(r"(?i)^([A-Za-z][\w.:/-]*)\s*·\s*\d+% ", &SEM_ESFORCO);
    let opcao = re(r"^[❯›»]\s*\d+[.)]\s+", &OPCAO);
    let limpas: Vec<&str> = linhas.iter().map(|l| l.trim()).collect();
    let caixa = limpas.iter().rposition(|l| (l.starts_with('›') || l.starts_with('»')) && !opcao.is_match(l))?;
    for linha in &limpas[caixa + 1..] {
        let Some(modelo) = rodape.captures(linha).or_else(|| sem_esforco.captures(linha)) else { continue };
        // O nome de um modelo tem um algarismo ou um hífen (`gpt-5.1-codex-max`, `o3`).
        if !modelo[1].chars().any(|c| c.is_ascii_digit() || c == '-') {
            continue;
        }
        let partes: Vec<&str> = linha.split(" · ").collect();
        let e_pasta = |p: &str| {
            let b = p.as_bytes();
            p.starts_with('~') || p.starts_with('/') || (b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/'))
        };
        let pasta = partes.iter().enumerate().position(|(i, p)| i > 0 && e_pasta(p))?;
        let nome = partes[pasta + 1..].join(" · ");
        return (!nome.is_empty()).then_some(nome);
    }
    None
}

// ----------------------------------------------------------------- limite

/// O diálogo do Claude no limite: "What do you want to do? ❯ 1. Stop and wait
/// for limit to reset … Esc to cancel". O de dezembro de 2026 tem mais opções
/// ("2. Wait here, then continue automatically…", "3. Switch to usage
/// credits") e o rodapé em minúsculas ("enter to confirm · esc to cancel"):
/// com o rodapé só em maiúsculas, a troca não o fechava e a aba ficava nele.
/// O de 12/12/2026 traz "3. Add funds…" na terceira, que o Keep nunca escolhe
/// (só o Esc o fecha). Numa aba estreita a primeira opção e o rodapé quebram.
pub fn dialogo_limite(linhas: &[String]) -> bool {
    static R: OnceLock<Regex> = OnceLock::new();
    let parar = re(r"^\s*(?:❯\s*)?1\.\s+Stop(?: and wait\b.*)?$", &R);
    let com_texto: Vec<&String> = linhas.iter().filter(|l| !l.trim().is_empty()).collect();
    let fim = &com_texto[com_texto.len().saturating_sub(12)..];
    let rodape = fim[fim.len().saturating_sub(2)..].iter().map(|l| l.trim()).collect::<Vec<_>>().join(" ").to_lowercase();
    fim.iter().any(|l| l.contains("What do you want to do?")) && fim.iter().any(|l| parar.is_match(l.trim_end())) && rodape.contains("esc to cancel")
}

/// O Claude esperando o limite passar, no diálogo ou no rodapé (`rodape_do_limite`) que o Esc cancela.
pub fn espera_limite(linhas: &[String]) -> bool {
    dialogo_limite(linhas) || (rodape_do_limite(linhas) && ultimas_minusculas(linhas).join(" ").contains("esc to cancel"))
}

/// O rodapé do Claude esperando o limite de uso passar, debaixo da caixa: "⚠ Usage limit reached · resets 3am" e
/// "continuing automatically · esc to cancel"; no de 12/12/2026, "⚠ Usage limit reached · limit resets 2:20pm" e
/// "Continuing automatically at 2:20pm · esc to cancel · /usage-credits to continue now", ou, com a volta sozinha
/// cancelada, "Automatic continue cancelled · /rate-limit-options to wait again". Ninguém tem o que responder nele.
pub fn rodape_do_limite(linhas: &[String]) -> bool {
    let fim = ultimas_minusculas(linhas);
    let texto = fim.join(" ");
    let aviso = fim.iter().any(|l| l.trim_start_matches(['⚠', ' ']).starts_with("usage limit reached"));
    (aviso && (texto.contains("continuing automatically") || texto.contains("continuing shortly")))
        || fim.iter().any(|l| l.starts_with("automatic continue cancelled"))
}

/// As últimas linhas com texto, aparadas e em minúsculas: o rodapé do limite, quebrado numa aba estreita, e a linha
/// do modo embaixo dele.
fn ultimas_minusculas(linhas: &[String]) -> Vec<String> {
    let com_texto: Vec<String> = linhas.iter().map(|l| l.trim().to_lowercase()).filter(|l| !l.is_empty()).collect();
    com_texto[com_texto.len().saturating_sub(6)..].to_vec()
}

/// As últimas `n` linhas até a última com texto: numa conversa curta numa aba
/// alta, o fim da conversa fica no alto da tela, acima de linhas em branco.
/// As em branco do meio contam, como sempre.
fn fim_da_conversa(linhas: &[String], n: usize) -> &[String] {
    let fim = linhas.iter().rposition(|l| !l.trim().is_empty()).map_or(0, |i| i + 1);
    &linhas[fim.saturating_sub(n)..fim]
}

/// Os avisos de limite do CLI no rodapé (nunca uma menção qualquer a
/// "limit" na conversa).
pub fn limite_na_tela(linhas: &[String]) -> bool {
    let aviso = aviso_da_conta();
    fim_da_conversa(linhas, 12).iter().any(|l| aviso.is_match(l)) || espera_limite(linhas)
}

/// A linha do aviso de limite da conta inteira (o de um modelo só, "You've hit your Opus limit", não é).
fn aviso_da_conta() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(r"^\s*(?:[■⎿●⚠]\s*)?(?:You've hit your (?:usage|session|weekly|5-hour) limit|Usage limit reached)\b", &R)
}

/// Uma impressão das últimas linhas, para não contar a mesma tela de
/// limite duas vezes.
pub fn impressao(linhas: &[String]) -> String {
    use sha2::{Digest, Sha256};
    let fim = fim_da_conversa(linhas, 12).join("\n");
    Sha256::digest(fim.as_bytes()).iter().take(12).map(|b| format!("{b:02x}")).collect()
}

const MESES: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];

/// A janela da conta (`five_hour`, `seven_day`) e quando ela recomeça (segundos unix), pelo que a frase do limite diz
/// ("You've hit your session limit · resets 5:30pm", "… weekly limit · resets Dec 14 at 7am (America/Sao_Paulo)"),
/// contado de `desde`, quando a frase foi dita: a hora sem data é a próxima depois dele. Sem o nome da janela na frase,
/// a que recomeça em até 5 h é a de 5 h.
/// shortcut: a hora vale no fuso deste computador, que é o que o Claude Code mostra; o fuso entre parênteses não é
/// lido (usar chrono-tz se aparecer um Claude que mostra outro fuso).
pub fn recomeco_dito(frase: &str, desde: chrono::DateTime<chrono::Local>) -> Option<(&'static str, f64)> {
    recomeco_com(frase, desde, false)
}

/// `recomeco_dito` com `desde` `estimado` (a tela, da última vez que ela mudou): a hora sem data que passou há menos
/// de uma hora é a de hoje, já passada ("resets 5pm" lida às 17h01), e não a de amanhã (o que esgotaria a conta por um
/// dia); e a que passou há mais, sem o nome da janela na frase, não vale: tanto pode ser a semanal de amanhã quanto a
/// de 5 h de uma frase velha ("Usage limit reached · resets 5pm" lida às 18h30).
fn recomeco_com(frase: &str, desde: chrono::DateTime<chrono::Local>, estimado: bool) -> Option<(&'static str, f64)> {
    use chrono::{Datelike, Local, NaiveDate, NaiveTime, TimeDelta, TimeZone};
    static HORA: OnceLock<Regex> = OnceLock::new();
    static DAQUI: OnceLock<Regex> = OnceLock::new();
    let hora = re(
        r"(?i)\bresets\s+(?:at\s+)?(?:(jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*\.?\s+(\d{1,2}),?\s+(?:at\s+)?)?(\d{1,2})(?::(\d{2}))?\s*([ap]m)?\b",
        &HORA,
    );
    let daqui = re(r"(?i)\bresets\s+in\s+(\d+)\s*(minute|min|hour|hr|day)s?\b", &DAQUI);
    let mut rolou = false;
    let quando = if let Some(c) = daqui.captures(frase) {
        let n: i64 = c[1].parse().ok()?;
        let por = match c[2].to_ascii_lowercase().as_str() {
            "minute" | "min" => 60,
            "hour" | "hr" => 3600,
            _ => 86_400,
        };
        desde + TimeDelta::seconds(n * por)
    } else {
        let c = hora.captures(frase)?;
        let mut h: u32 = c[3].parse().ok()?;
        let m: u32 = match c.get(4) {
            Some(m) => m.as_str().parse().ok()?,
            None => 0,
        };
        match c.get(5).map(|ap| ap.as_str().to_ascii_lowercase()) {
            Some(ap) if (1..=12).contains(&h) => h = h % 12 + if ap == "pm" { 12 } else { 0 },
            Some(_) => return None,
            // "resets 5", sem am/pm nem minutos, não é hora.
            None if c.get(4).is_none() => return None,
            None => {}
        }
        let as_horas = NaiveTime::from_hms_opt(h, m, 0)?;
        let local = |d: NaiveDate| Local.from_local_datetime(&d.and_time(as_horas)).earliest();
        match (c.get(1), c.get(2)) {
            (Some(mes), Some(dia)) => {
                let mes = MESES.iter().position(|x| mes.as_str().eq_ignore_ascii_case(x))? as u32 + 1;
                let dia: u32 = dia.as_str().parse().ok()?;
                let q = local(NaiveDate::from_ymd_opt(desde.year(), mes, dia)?)?;
                // "Jan 3" dito em dezembro é do ano seguinte.
                if q < desde - TimeDelta::days(180) { local(NaiveDate::from_ymd_opt(desde.year() + 1, mes, dia)?)? } else { q }
            }
            // A próxima depois de `desde` (menos a hora de folga, se estimado).
            _ => {
                let q = local(desde.date_naive())?;
                rolou = q <= desde - TimeDelta::hours(if estimado { 1 } else { 0 });
                if rolou { local(desde.date_naive() + TimeDelta::days(1))? } else { q }
            }
        }
    };
    let fim = quando.timestamp() as f64;
    let minusculas = frase.to_lowercase();
    let de_5h = minusculas.contains("session limit") || minusculas.contains("5-hour");
    if estimado && rolou && !de_5h && !minusculas.contains("weekly") && fim - desde.timestamp() as f64 > 5.0 * 3600.0 {
        return None;
    }
    let janela = if de_5h {
        "five_hour"
    } else if minusculas.contains("weekly") {
        "seven_day"
    } else if fim - desde.timestamp() as f64 <= 5.0 * 3600.0 {
        "five_hour"
    } else {
        "seven_day"
    };
    // A janela de 5 h que recomeçaria a mais de 5 h daqui é de uma frase velha ("resets 5pm" lida às 18h30, de ontem):
    // ela esgotaria a conta por quase um dia.
    if janela == "five_hour" && fim - desde.timestamp() as f64 > 5.0 * 3600.0 + 60.0 {
        return None;
    }
    Some((janela, fim))
}

/// O aviso de limite da conta à vista (`limite_na_tela`), que numa aba estreita continua na linha de baixo.
pub fn aviso_na_tela(linhas: &[String]) -> Option<String> {
    let fim = fim_da_conversa(linhas, 12);
    let i = fim.iter().rposition(|l| aviso_da_conta().is_match(l))?;
    Some(fim[i..(i + 2).min(fim.len())].iter().map(|l| l.trim()).collect::<Vec<_>>().join(" "))
}

/// `recomeco_dito` do aviso à vista (`aviso_na_tela`), contado de `desde`, a última vez que a tela da aba mudou (a
/// frase já estava nela): uma estimativa, e a do transcrito tem o carimbo de quando foi dita (`recomeco_com`).
pub fn recomeco_na_tela(linhas: &[String], desde: chrono::DateTime<chrono::Local>) -> Option<(&'static str, f64)> {
    recomeco_com(&aviso_na_tela(linhas)?, desde, true)
}

// ------------------------------------------------------- rascunho na caixa

/// O texto digitado na caixa do Claude ou do Codex (o rascunho que a pessoa não enviou), como ela o escreveu: a linha
/// que a caixa quebrou sozinha volta a ser uma, e a quebra que a pessoa deu fica. O Claude Code 2.1.341 quebra no
/// espaço, que some, e parte a palavra maior que a caixa (`colunas` − 4 de largura). `None` com a caixa vazia (a
/// sugestão esmaecida não conta) ou fora da vista.
/// shortcut: conta caracteres, não a largura deles na tela (CJK e emoji ocupam duas); usar unicode-width se um
/// rascunho assim voltar com as linhas trocadas.
pub fn texto_da_caixa(prog: &Programa, linhas: &[String], limpas: &[String], colunas: u16) -> Option<String> {
    caixa(prog, linhas, limpas, colunas).filter(|t| !t.is_empty())
}

/// O que está na caixa do Claude ou do Codex à vista (`texto_da_caixa`): vazio com a caixa vazia, `None` sem caixa.
pub fn caixa(prog: &Programa, linhas: &[String], limpas: &[String], colunas: u16) -> Option<String> {
    let (inicio, fim) = match prog {
        Programa::Claude => caixa_do_claude(linhas)?,
        // A do Codex vai até a última linha em branco (ou régua) antes do rodapé, a última com texto: o rascunho pode
        // ter linhas em branco no meio. shortcut: sem rodapé à vista, a linha em branco do rascunho encerra a caixa.
        Programa::Codex => {
            let i = (0..linhas.len()).rev().find(|&i| matches!(marca(&linhas[i]), Some('›' | '»')))?;
            let ultima = (i..linhas.len()).rev().find(|&j| !linhas[j].trim().is_empty()).unwrap_or(i);
            let separa = |j: &usize| linhas[*j].trim().is_empty() || e_regua(&linhas[*j]);
            (i, (i + 1..=ultima).rev().find(separa).unwrap_or(ultima + 1))
        }
        _ => return None,
    };
    let m = marca(&linhas[inicio])?;
    let primeira = limpas.get(inicio)?.split_once(m).map(|(_, d)| d.strip_prefix(' ').unwrap_or(d)).unwrap_or("");
    let mut partes: Vec<&str> = vec![primeira.trim_end()];
    partes.extend(limpas.get(inicio + 1..fim)?.iter().map(|l| l.strip_prefix("  ").unwrap_or(l.trim_start()).trim_end()));
    while partes.last().is_some_and(|p| p.is_empty()) {
        partes.pop();
    }
    if partes.iter().all(|p| p.trim().is_empty()) {
        return Some(String::new());
    }
    let largura = usize::from(colunas).saturating_sub(4).max(1);
    let n = |s: &str| s.chars().count();
    let mut texto = partes[0].to_string();
    for par in partes.windows(2) {
        let (a, b) = (par[0], par[1]);
        let palavra = b.split(' ').next().map_or(0, n);
        texto.push_str(if n(a) >= largura {
            ""
        } else if !b.is_empty() && palavra < largura && n(a) + 1 + palavra > largura {
            " "
        } else {
            "\n"
        });
        texto.push_str(b);
    }
    Some(texto)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn l(texto: &str) -> Vec<String> {
        texto.lines().map(str::to_string).collect()
    }

    #[test]
    fn o_nome_da_conversa_do_codex_vem_do_rodape() {
        // Uma tela real do Codex 0.173 (02/12/2026): o nome depois da pasta.
        let tela = l("• Pronto.\n\n› Ask Codex to do anything\n\n  GPT-6-Astra xhigh · ~ · Recupere a conversa sobre Planilha\n  ← for agents · ? for shortcuts");
        assert_eq!(conversa_do_codex(&tela).as_deref(), Some("Recupere a conversa sobre Planilha"));
        // Um nome com " · " dentro, e a pasta do Windows.
        let tela = l("›\nGPT-6-Astra max · C:\\Users\\ana · Uma conversa · com ponto");
        assert_eq!(conversa_do_codex(&tela).as_deref(), Some("Uma conversa · com ponto"));
        // Antes de o Codex dar nome: a pasta é a última coisa, ou nem ela aparece.
        assert_eq!(conversa_do_codex(&l("›\ngpt-5.1-codex-max xhigh · 80% left · ~/proj")), None);
        assert_eq!(conversa_do_codex(&l("›\ngpt-4.1 · 100% context left")), None);
        // Sem a caixa, uma opção numerada não é ela, e o que o modelo não é não vira rodapé.
        assert_eq!(conversa_do_codex(&l("GPT-6-Astra xhigh · ~ · Sem caixa")), None);
        assert_eq!(conversa_do_codex(&l("› 1. Yes\nGPT-6-Astra xhigh · ~ · Numa pergunta")), None);
        assert_eq!(conversa_do_codex(&l("›\nCodex high · ~ · Sem algarismo")), None);
        // Vale o rodapé da última caixa.
        let tela = l("›\nGPT-6-Astra xhigh · ~ · Antiga\n• Mais\n›\nGPT-6-Astra xhigh · ~ · Nova");
        assert_eq!(conversa_do_codex(&tela).as_deref(), Some("Nova"));
    }

    #[test]
    fn programas_pelo_nome() {
        assert_eq!(programa("2.1.289"), Programa::Claude);
        assert_eq!(programa("claude"), Programa::Claude);
        assert_eq!(programa("Codex.exe"), Programa::Codex);
        assert_eq!(programa("-zsh"), Programa::Shell("zsh".into()));
        assert_eq!(programa("pwsh"), Programa::Shell("pwsh".into()));
        assert_eq!(programa("vim"), Programa::Outro("vim".into()));
        assert_eq!(programa(""), Programa::Desconhecido);
    }

    #[test]
    fn o_vt_vira_linhas_com_o_sgr() {
        let vt = "\x1b[?1049h\x1b[>4m\x1b[1mOi\x1b[0m\r\n\x1b]0;título\x07linha 2\x1b[37;3H\x1b[=5;1u";
        assert_eq!(linhas_vt(vt), ["\x1b[1mOi\x1b[0m", "linha 2"]);
        // O link à vista, reescrito no fim, não se cola à última linha.
        let vt = "veja http://a.b\r\n❯ oi\x1b[1;6H\x1b[0m\x1b]8;;http://a.b\x1b\\http://a.b\x1b]8;;\x1b\\\x1b[2;5H";
        assert_eq!(linhas_vt(vt), ["veja http://a.b", "❯ oi"]);
    }

    #[test]
    fn o_esmaecido_some() {
        assert_eq!(sem_esmaecido("❯ \x1b[2mTry \"fix\"\x1b[0m"), "❯ ");
        assert_eq!(sem_esmaecido("❯ \x1b[1mfeito\x1b[22m!"), "❯ feito!");
        // O Claude Code 2.1.348 com o cursor na caixa vazia; e no fim do que a pessoa digitou, que fica.
        assert_eq!(sem_esmaecido("❯ \x1b[0m\x1b[7mO\x1b[0m\x1b[2mnce fixed, resend your message\x1b[0m"), "❯ ");
        assert_eq!(sem_esmaecido("❯ meu rascunh\x1b[7mo\x1b[0m"), "❯ meu rascunho");
    }

    #[test]
    fn claude_livre_trabalhando_com_pergunta_e_digitado() {
        let p = Programa::Claude;
        let livre = l("● Pronto.\n\n────────────────\n❯ \n────────────────\n  ⏵⏵ bypass permissions on");
        assert_eq!(situacao(&p, &livre, &livre).0, Estado::Livre);
        let ocupada = l("✻ Pensando… (esc to interrupt)\n────────────────────\n❯ \n────────────────────");
        assert_eq!(situacao(&p, &ocupada, &ocupada).0, Estado::Ocupada);
        let dialogo = l("Do you want to proceed?\n❯ 1. Yes\n  2. No\n\nEsc to cancel");
        assert_eq!(situacao(&p, &dialogo, &dialogo).0, Estado::Dialogo);
        let digitado = l("────\n❯ apaga tudo\n────");
        assert_eq!(situacao(&p, &digitado, &digitado).0, Estado::Digitado);
        // a sugestão esmaecida não é texto digitado
        let (linhas, limpas) = as_duas("────\r\n❯ \x1b[2mTry \"refactor\"\x1b[0m\r\n────");
        assert_eq!(situacao(&p, &linhas, &limpas).0, Estado::Livre);
    }

    #[test]
    fn o_modo_e_o_do_rodape_da_caixa_do_prompt_como_o_mac_le() {
        let regua = "─".repeat(20);
        let caixa = |rodape: &str| l(&format!("● Feito.\n{regua} sessao ─\n❯ \n{regua}\n  {rodape}"));
        assert_eq!(modo_no_rodape(&caixa("⏵⏵ bypass permissions on · 2 shells · ↓ to manage")), Some(Some("bypass")));
        assert_eq!(modo_no_rodape(&caixa("⏵⏵ don't ask on")), Some(Some("bypass")));
        assert_eq!(modo_no_rodape(&caixa("⏵⏵ accept edits on (shift+tab to cycle)")), Some(Some("acceptEdits")));
        assert_eq!(modo_no_rodape(&caixa("⏸ plan mode on")), Some(Some("plan")));
        assert_eq!(modo_no_rodape(&caixa("⏵⏵ auto mode on")), Some(Some("auto")));
        // O manual não tem cor; a caixa sem rodapé não diz o modo.
        assert_eq!(modo_no_rodape(&caixa("? for shortcuts")), Some(None));
        assert_eq!(modo_no_rodape(&l(&format!("{regua}\n❯ \n{regua}"))), None);
        // As mesmas palavras na conversa não são o modo; um diálogo na frente, com réguas suas, também não.
        let na_conversa = l(&format!("⏵⏵ bypass permissions on\n{regua}\n❯ \n{regua}\n  ? for shortcuts"));
        assert_eq!(modo_no_rodape(&na_conversa), Some(None));
        let dialogo = l(&format!("{regua}\n Do you want to proceed?\n ❯ 1. Yes\n{regua}\n  ⏵⏵ bypass permissions on"));
        assert_eq!(modo_no_rodape(&dialogo), None);
    }

    #[test]
    fn o_modo_se_le_na_aba_estreita_em_que_o_nome_toma_a_regua() {
        let regua = "─".repeat(35);
        let estreita = l(&format!("✳ Waddling… (4m 11s)\n\n Uma tarefa de nome compri… ─\n❯ \n{regua}\n  ⏵⏵ bypass permissions on · 1 "));
        assert_eq!(modo_no_rodape(&estreita), Some(Some("bypass")));
    }

    #[test]
    fn codex_com_mensagens_na_fila_esta_trabalhando() {
        let p = Programa::Codex;
        let t = l("• Messages to be submitted after next tool call\n  ↳ e depois?\n\n› \n");
        assert_eq!(situacao(&p, &t, &t).0, Estado::Ocupada);
    }

    #[test]
    fn segundo_plano_e_a_pergunta_do_exit() {
        let rodape = l("❯ \n  ⏵⏵ bypass permissions on · 2 shells · ← for agents · ↓ to manage");
        assert_eq!(segundo_plano_no_rodape(&rodape), ["2 shells"]);
        // O 2.1.337 com duas tarefas do Bash em segundo plano (medido numa aba de rascunho, 05/12/2026).
        let rodape = l("❯ \n\n  ⏵⏵ bypass permissions on · 2 shells · ↓ to manage");
        assert_eq!(segundo_plano_no_rodape(&rodape), ["2 shells"]);
        // O 2.1.339 com um shell e um monitor (lido numa aba de verdade, 08/12/2026).
        let rodape = l("❯ continue\n\n  ⏵⏵ bypass permissions on · 1 shell, 1 monitor · ↓ to manage");
        assert_eq!(segundo_plano_no_rodape(&rodape), ["1 shell", "1 monitor"]);
        // O rascunho da caixa, com vírgula, na linha do prompt ou na seguinte, não é rodapé.
        let rascunho = l("❯ revise isso, 2 tasks pendentes\n\n  ⏵⏵ bypass permissions on · ↓ to manage");
        assert!(segundo_plano_no_rodape(&rascunho).is_empty());
        let rascunho = l("❯ revise isso\n  e depois, 2 tasks pendentes\n  ⏵⏵ bypass permissions on · ↓ to manage");
        assert!(segundo_plano_no_rodape(&rascunho).is_empty());
        let pergunta = l(
            "Background work is running\nThe following will stop when you exit:\nshell · sleep 900\n❯ 1. Exit and stop tasks\n  2. Move to background and exit\n  3. Stay\nEnter to confirm · Esc to cancel",
        );
        let p = pergunta_de_saida(&pergunta).unwrap();
        assert_eq!(p.tarefas, ["shell · sleep 900"]);
        assert_eq!(p.sair.as_deref(), Some("1"));
        assert_eq!(p.ficar.as_deref(), Some("3"));
        assert_eq!(jobs_na_tela(&l("⎿ backgrounded · 7fb66140")), ["7fb66140"]);
    }

    #[test]
    fn a_pergunta_do_rascunho_de_feedback_no_exit() {
        // A tela do Claude Code 2.1.330 depois do /exit: a conversa em cima, a pergunta no pé.
        let regua = "▔".repeat(40);
        let tela = l(&format!(
            "⏺ Pronto.\n{regua}\n  You have 1 unsent feedback draft\n  Enter to review & send · Esc to discard and exit\n\n"
        ));
        assert!(rascunho_na_saida(&tela));
        assert!(rascunho_na_saida(&l("You have 2 unsent feedback drafts\nEnter to review & send · Esc to discard and exit")));
        // O rodapé em minúsculas, como o das outras perguntas do Claude Code de dezembro de 2026.
        assert!(rascunho_na_saida(&l("You have 1 unsent feedback draft\nenter to review & send · esc to discard and exit")));
        // Só no pé da tela: a mesma frase citada na conversa, com a caixa de entrada embaixo, não é ela.
        let citada = l(&format!(
            "● Ele mostra \"You have 1 unsent feedback draft\" e \"Esc to discard and exit\".\n{regua}\n❯ \n{regua}\n  ⏵⏵ bypass permissions on · 1 feedback draft"
        ));
        assert!(!rascunho_na_saida(&citada));
        // O rodapé sem o aviso, ou outra pergunta do /exit, não é ela.
        assert!(!rascunho_na_saida(&l("Enter to review & send · Esc to discard and exit")));
        assert!(!rascunho_na_saida(&l("Background work is running\n❯ 1. Exit and stop tasks\n  3. Stay\nEnter to confirm · Esc to cancel")));
    }

    #[test]
    fn a_pergunta_da_worktree_na_saida_mantem_a_worktree() {
        // A tela de 23/11/2026, da aba Brokerfy #14.
        let tela = l("✻ Baked for 46s · done 12:29 PM\n  Exiting worktree session\n  You are working in a worktree. Keep it to continue working there, or remove it to clean up.\n\n  ❯ 1. Keep worktree    Stays at\n                        /Users/x/Projetos/p/.claude/worktrees/w\n    2. Remove worktree  Clean up the worktree directory.\n\n  Enter to confirm · Esc to cancel");
        assert_eq!(worktree_na_saida(&tela).as_deref(), Some("1"));
        // Na outra ordem, o número de manter, não o primeiro.
        let trocada = l("Exiting worktree session\n  1. Remove worktree  Clean up\n❯ 2. Keep worktree    Stays at /w");
        assert_eq!(worktree_na_saida(&trocada).as_deref(), Some("2"));
        // A pergunta do trabalho em segundo plano não é ela.
        assert_eq!(worktree_na_saida(&l("Background work is running\n❯ 1. Exit and stop tasks\n  3. Stay")), None);
    }

    #[test]
    fn a_worktree_em_que_a_conversa_volta() {
        let saida = l("Resume this session with:\nclaude --worktree \"ferias-trava-30-dias-2311\" --resume 3026fe32-56c0-4502-a570-eb68d3c1e7c0\nWorktree kept.");
        assert_eq!(worktree_ao_retomar(&saida).as_deref(), Some("ferias-trava-30-dias-2311"));
        assert_eq!(worktree_ao_retomar(&l("claude --resume 3026fe32-56c0-4502-a570-eb68d3c1e7c0")), None);
        // O 2.1.337, saindo pelo SIGTERM numa aba de 120 colunas: as opções com que subiu no meio e a forma curta.
        let curta = l("Resume this session with:\nclaude --allow-dangerously-skip-permissions --effort max -w \"teste-sinal\" -r 879384e5-3590-4040-ba02-91194fdaf772\n% ");
        assert_eq!(worktree_ao_retomar(&curta).as_deref(), Some("teste-sinal"));
        let longa = l("claude --effort max --worktree \"teste-sinal\" --resume 879384e5-3590-4040-ba02-91194fdaf772");
        assert_eq!(worktree_ao_retomar(&longa).as_deref(), Some("teste-sinal"));
        assert_eq!(worktree_ao_retomar(&l("claude --effort max --resume 879384e5-3590-4040-ba02-91194fdaf772")), None);
    }

    #[test]
    fn o_id_que_os_clis_imprimem_ao_sair() {
        let t = l("Resume this session with:\nclaude --resume 9e2fff2d-f449-4d5f-998f-1b3495689c61\n$ ");
        assert_eq!(id_na_tela(&t, "claude").as_deref(), Some("9e2fff2d-f449-4d5f-998f-1b3495689c61"));
        // O 2.1.337: as opções com que subiu entre o `claude` e o `--resume`; numa worktree estreita, `-w` e `-r`.
        let t = l("Resume this session with:\nclaude --allow-dangerously-skip-permissions --effort max --resume c21fe50a-17ca-4010-9908-5d6de01ff73c\n% ");
        assert_eq!(id_na_tela(&t, "claude").as_deref(), Some("c21fe50a-17ca-4010-9908-5d6de01ff73c"));
        let t = l("claude --effort max -w \"teste-sinal\" -r 879384e5-3590-4040-ba02-91194fdaf772");
        assert_eq!(id_na_tela(&t, "claude").as_deref(), Some("879384e5-3590-4040-ba02-91194fdaf772"));
        let t = l("To continue this session, run codex resume 01a103e9-cc76-75b1-b919-7702b666146a");
        assert_eq!(id_na_tela(&t, "codex").as_deref(), Some("01a103e9-cc76-75b1-b919-7702b666146a"));
        assert!(e_uuid("01a103e9-cc76-75b1-b919-7702b666146a"));
    }

    #[test]
    fn a_dica_no_alto_de_uma_aba_alta() {
        // O Claude de verdade numa aba nova de 40 linhas, com a conversa curta: a dica fica no alto, e o fim é branco.
        let mut alta = l("% claude -w teste-sinal2 --effort low\n\nResume this session with:\nclaude --effort low -w \"teste-sinal2\" -r b1b6994d-3a84-4743-bb72-18ffab268762\n% ");
        alta.extend(vec![String::new(); 35]);
        assert_eq!(worktree_ao_retomar(&alta).as_deref(), Some("teste-sinal2"));
        assert_eq!(id_na_tela(&alta, "claude").as_deref(), Some("b1b6994d-3a84-4743-bb72-18ffab268762"));
        let mut jobs = l("✻ Worked · backgrounded · 7fb66140");
        jobs.extend(vec![String::new(); 45]);
        assert_eq!(jobs_na_tela(&jobs), vec!["7fb66140".to_string()]);
    }

    #[test]
    fn o_exit_que_ficou_sem_efeito() {
        // A aba de trabalho de 05/12/2026 (Claude 2.1.336): um `/exit` por minuto, sem nada depois de nenhum.
        let aba = "● Feito.\n\n❯ /exit   \n\n❯ /exit   \n                ✔ Update installed · Restart to update\n──── ◉ xhigh · /effort  Pendências ─\n❯ \n────\n  ⏵⏵ bypass permissions on";
        assert!(exit_sem_efeito(&l(aba)));
        // Uma resposta depois do `/exit`, outro pedido por último, ou só a caixa: não.
        assert!(!exit_sem_efeito(&l("❯ /exit\n  ⎿  (no content)\n────\n❯ \n────")));
        assert!(!exit_sem_efeito(&l("❯ /exit\n● Ok.\n────\n❯ \n────")));
        assert!(!exit_sem_efeito(&l("❯ /exit\n❯ faca o relatorio\n● Feito.\n────\n❯ \n────")));
        assert!(!exit_sem_efeito(&l("● Pronto.\n────\n❯ /exit\n────")));
    }

    #[test]
    fn as_telas_de_limite() {
        // O de 10/12/2026, nas abas presas na conta esgotada: três opções e o rodapé em minúsculas.
        let hoje = l(
            "⏺ Vou rodar os testes.\n\n You've hit your weekly limit · resets Dec 14 at 7am\n\n What do you want to do?\n\n \
             ❯ 1. Stop and wait for limit to reset\n   2. Wait here, then continue automatically when the limit resets\n   \
             3. Switch to usage credits\n\n enter to confirm · esc to cancel",
        );
        assert!(dialogo_limite(&hoje) && espera_limite(&hoje) && limite_na_tela(&hoje));
        let d = l("You've hit your limit\nWhat do you want to do?\n❯ 1. Stop and wait for limit to reset\n  2. Upgrade\nEsc to cancel");
        assert!(dialogo_limite(&d) && espera_limite(&d) && limite_na_tela(&d));
        // O de 12/12/2026 ("3. Add funds…", que o Keep nunca escolhe), na aba de 41 colunas e numa mais estreita, com a
        // primeira opção e o rodapé quebrados.
        let de_41 = l(
            "  ⎿  You've hit your weekly limit · resets Dec 16\n     at 8pm (America/Sao_Paulo) · out of usage\n     credits\n\n              What do you want to do?\n\n ❯ 1. Stop and wait for limit to reset\n   2. Wait here, then continue\n                   automatically at 8:00pm\n   3. Add funds to continue with usage\n      credits\n\n enter to confirm · esc to cancel",
        );
        assert!(dialogo_limite(&de_41) && espera_limite(&de_41) && limite_na_tela(&de_41));
        let estreita = l(
            " What do you want to do?\n ❯ 1. Stop and wait for limit\n      to reset\n   2. Wait here, then\n      continue \
             automatically\n      at 8:00pm\n   3. Add funds to\n      continue with usage\n      credits\n enter to confirm · esc\n to cancel",
        );
        assert!(dialogo_limite(&estreita));
        // O menu com outra coisa embaixo do rodapé não está à vista.
        assert!(!dialogo_limite(&l(&format!("{}\n● depois\n❯ \n────", hoje.join("\n")))));
        let r = l("● ok\n⚠ Usage limit reached · resets 3am\ncontinuing automatically · esc to cancel");
        assert!(espera_limite(&r));
        // O de 12/12/2026 debaixo da caixa (uma aba ficou laranja, com a mão, sem pergunta nenhuma): a espera, e não
        // uma pergunta; com a volta sozinha cancelada, também a espera, que o Esc não tem mais o que cancelar.
        let regua = "─".repeat(93);
        let tela = |rodape: &str| {
            l(&format!(
                "  ⎿  You've hit your 5-hour limit · resets 2:20pm (America/Sao_Paulo)\n\n{regua}\n❯ siga até publicar e \
                 mandar o relato\n{regua}\n  ⚠ Usage limit reached · limit resets 2:20pm\n    {rodape}\n\n  ⏵⏵ bypass \
                 permissions on (shift+tab to cycle)"
            ))
        };
        let espera = tela("Continuing automatically at 2:20pm · esc to cancel · /usage-credits to continue now");
        assert!(rodape_do_limite(&espera) && espera_limite(&espera) && limite_na_tela(&espera));
        assert_eq!(situacao(&Programa::Claude, &espera, &espera), (Estado::Ocupada, "aguardando o limite de uso".into()));
        let cancelada = tela("Automatic continue cancelled · /rate-limit-options to wait again");
        assert!(rodape_do_limite(&cancelada) && !espera_limite(&cancelada) && limite_na_tela(&cancelada));
        assert_eq!(situacao(&Programa::Claude, &cancelada, &cancelada).0, Estado::Digitado);
        // O aviso de 12/12/2026 da janela de 5 h, sem o rodapé, é o da conta.
        assert!(limite_na_tela(&l("  ⎿  You've hit your 5-hour limit · resets 2:20pm (America/Sao_Paulo)\n────\n❯ \n────")));
        // A pergunta de verdade, com o mesmo rodapé de antes dela na conversa, segue pergunta.
        let pergunta = l(&format!("{}\n Do you want to proceed?\n ❯ 1. Yes\n   2. No\n\n Esc to cancel", espera.join("\n")));
        assert_eq!(situacao(&Programa::Claude, &pergunta, &pergunta).0, Estado::Dialogo);
        assert!(!limite_na_tela(&l("● falamos do limit da conta\n❯ ")));
    }

    #[test]
    fn o_limite_no_alto_de_uma_aba_alta() {
        // Conversa curta numa aba de 40 linhas: o aviso fica no alto, e o fim da tela é branco.
        let alta = |aviso: &str| {
            let mut t = l(&format!("● Rodei.\n  ⎿  {aviso}\n──────\n❯ \n──────\n  ? for shortcuts"));
            t.extend(std::iter::repeat_n(String::new(), 34));
            t
        };
        assert!(limite_na_tela(&alta("You've hit your session limit · resets 5pm")));
        assert!(!limite_na_tela(&alta("Pronto.")));
        // E duas paradas diferentes nunca dão a mesma impressão (a do branco).
        assert_ne!(impressao(&alta("You've hit your session limit · resets 5pm")), impressao(&alta("You've hit your weekly limit · resets 8pm")));
        // As linhas em branco do meio contam: a frase 13 linhas acima do fim da conversa já saiu da janela.
        let andou = l("  ⎿  You've hit your session limit · resets 5pm\n\n> continue: o limite de uso já liberou\n\n● Feito.\n\nlinha\n\nlinha\n\n──────\n❯ \n──────");
        assert_eq!(andou.len(), 13);
        assert!(!limite_na_tela(&andou));
    }

    #[test]
    fn a_hora_em_que_o_limite_dito_recomeca() {
        use chrono::{Local, TimeZone};
        // Quarta, 10/12/2026, 14h30 no fuso deste computador.
        let desde = Local.with_ymd_and_hms(2026, 12, 10, 14, 30, 0).unwrap();
        let em = |d: u32, h: u32, m: u32| Local.with_ymd_and_hms(2026, 12, d, h, m, 0).unwrap().timestamp() as f64;
        let dito = |f: &str| recomeco_dito(f, desde);
        assert_eq!(dito("You've hit your session limit · resets 5pm"), Some(("five_hour", em(10, 17, 0))));
        assert_eq!(dito("You've hit your session limit - resets 5:30pm"), Some(("five_hour", em(10, 17, 30))));
        // A hora que já passou hoje é a de amanhã.
        assert_eq!(dito("You've hit your weekly limit · resets 3am"), Some(("seven_day", em(11, 3, 0))));
        // A de 5 h que passou seria a de amanhã, a mais de 5 h: a frase não vale.
        assert_eq!(dito("You've hit your session limit · resets 2pm"), None);
        // Na tela, a que passou há menos de uma hora é a de hoje: a frase ficou à vista depois do recomeço.
        let tela = |f: &str| recomeco_na_tela(&l(&format!("  ⎿  {f}\n──────\n❯ \n──────")), desde);
        assert_eq!(tela("You've hit your session limit · resets 2pm"), Some(("five_hour", em(10, 14, 0))));
        assert_eq!(tela("You've hit your session limit · resets 1pm"), None);
        // Sem o nome da janela, a hora que passou é a semanal de amanhã no transcrito, e na tela não vale (pode ser a
        // de 5 h de uma frase velha).
        assert_eq!(dito("Usage limit reached · resets 1pm"), Some(("seven_day", em(11, 13, 0))));
        assert_eq!(tela("Usage limit reached · resets 1pm"), None);
        assert_eq!(tela("You've hit your weekly limit · resets 1pm"), Some(("seven_day", em(11, 13, 0))));
        assert_eq!(dito("You've hit your weekly limit · resets Dec 14 at 7am (America/Sao_Paulo)"), Some(("seven_day", em(14, 7, 0))));
        assert_eq!(dito("You've hit your weekly limit, resets Dec 14 at 7am"), Some(("seven_day", em(14, 7, 0))));
        assert_eq!(dito("You've hit your weekly limit · resets 8pm (America/Sao_Paulo)"), Some(("seven_day", em(10, 20, 0))));
        // Sem o nome da janela: até 5 h é a de 5 h; mais longe, a da semana.
        assert_eq!(dito("Usage limit reached · resets 6pm"), Some(("five_hour", em(10, 18, 0))));
        assert_eq!(dito("You've hit your limit · resets 11pm"), Some(("seven_day", em(10, 23, 0))));
        assert_eq!(dito("You've hit your usage limit · resets in 2 hours"), Some(("five_hour", desde.timestamp() as f64 + 7200.0)));
        // "Jan 3" dito em dezembro é do ano seguinte.
        let janeiro = Local.with_ymd_and_hms(2027, 1, 3, 9, 0, 0).unwrap().timestamp() as f64;
        assert_eq!(dito("You've hit your weekly limit · resets Jan 3 at 9am"), Some(("seven_day", janeiro)));
        // Sem hora que se leia, nada.
        assert_eq!(dito("You've hit your session limit"), None);
        assert_eq!(dito("You've hit your session limit · resets 5"), None);
        assert_eq!(dito("You've hit your session limit · resets 13pm"), None);
        // Na tela, o aviso que a aba estreita partiu em dois.
        let tela = l("● Rodei.\n  ⎿  You've hit your weekly limit · resets Dec 14\n     at 7am (America/Sao_Paulo)\n──────\n❯ \n──────");
        assert_eq!(recomeco_na_tela(&tela, desde), Some(("seven_day", em(14, 7, 0))));
        assert_eq!(recomeco_na_tela(&l("● Pronto.\n──────\n❯ \n──────"), desde), None);
        // O aviso de um modelo só, abaixo do da conta, não diz o recomeço da conta.
        let tela = l("  ⎿  You've hit your session limit · resets 5pm\n  ⎿  You've hit your Opus limit · resets Dec 14 at 7am\n──────\n❯ \n──────");
        assert_eq!(recomeco_na_tela(&tela, desde), Some(("five_hour", em(10, 17, 0))));
    }

    #[test]
    fn o_rascunho_da_caixa_como_a_pessoa_o_escreveu() {
        let regua = "─".repeat(60);
        // O Claude Code 2.1.341 numa aba de 60 colunas (a caixa tem 56): quebra no espaço, que some, e parte a
        // palavra maior que a caixa; a quebra que a pessoa deu fica.
        let tela = format!(
            "● Pronto.\n\n                                     ctrl+g to edit in Vim\n{regua}\n❯ primeira linha curta\n  \
             segunda linha bem comprida com muitas palavras para\n  passar da largura da caixa e quebrar sozinha no meio do\n  \
             caminho sem enter\n  terceira_palavra_enorme_sem_espacos_que_nao_cabe_na_larg\n  ura_da_caixa_de_jeito_nenhum fim\n\
             {regua}\n\n  ⏵⏵ bypass permissions on (shift+tab to cycle)"
        );
        let linhas = l(&tela);
        assert_eq!(
            texto_da_caixa(&Programa::Claude, &linhas, &linhas, 60).as_deref(),
            Some(
                "primeira linha curta\nsegunda linha bem comprida com muitas palavras para passar da largura da caixa e quebrar \
                 sozinha no meio do caminho sem enter\nterceira_palavra_enorme_sem_espacos_que_nao_cabe_na_largura_da_caixa_de_jeito_nenhum fim"
            )
        );
        // A caixa vazia (a sugestão esmaecida sai das limpas), e o ❯ do histórico, que não é a caixa.
        let vazia = l(&format!("❯ faça o relatório\n● Feito.\n{regua}\n❯ \n{regua}"));
        assert_eq!(texto_da_caixa(&Programa::Claude, &vazia, &vazia, 60), None);
        let sugestao = l(&format!("● Feito.\n{regua}\n❯ Try \"fix lint errors\"\n{regua}"));
        let sem = l(&format!("● Feito.\n{regua}\n❯ \n{regua}"));
        assert_eq!(texto_da_caixa(&Programa::Claude, &sugestao, &sem, 60), None);
        // Na aba estreita, o nome da conversa toma a régua de cima: o rascunho segue à vista da troca de conta.
        let estreita = l(&format!("● Feito.\n\n Um nome de conversa comprido d… ─\n❯ meu rascunho\n{}", "─".repeat(35)));
        assert_eq!(texto_da_caixa(&Programa::Claude, &estreita, &estreita, 35).as_deref(), Some("meu rascunho"));
        // O Codex: a caixa acaba na linha em branco antes do rodapé, e a do meio do rascunho fica nele.
        let codex = l("• Feito.\n\n› revise o módulo\n  e rode os testes\n\n  ⏎ send   ⌃J newline\n\n");
        assert_eq!(texto_da_caixa(&Programa::Codex, &codex, &codex, 80).as_deref(), Some("revise o módulo\ne rode os testes"));
        let paragrafos = l("• Feito.\n\n› revise o módulo\n\n  e rode os testes\n\n  GPT-6 xhigh · ~\n  ? for shortcuts");
        assert_eq!(
            texto_da_caixa(&Programa::Codex, &paragrafos, &paragrafos, 80).as_deref(),
            Some("revise o módulo\n\ne rode os testes")
        );
    }
}
