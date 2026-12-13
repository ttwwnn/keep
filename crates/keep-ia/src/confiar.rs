//! `keep ia confiar <pid do shell>`: responde "sim" à pergunta do Claude Code
//! sobre confiar na pasta ("Quick safety check: Is this a project you created
//! or one you trust?"), na aba cujo shell é o pid dado — quem digitou `claude`
//! ali já disse sim. Pelo keepd: vale com a aba à vista ou não.
//!
//! O ponteiro começa em "No, exit": desce até "Yes, I trust this folder" e só
//! então Enter, e só depois de ver a pergunta (tecla cedo vira Esc, que é
//! "No, exit"). Sai ao responder, quando o Claude já está no prompt, ou em
//! 40 s. Enquanto roda, `~/.local/state/keep/trust/<pid>` existe, e nem o app
//! nem outro `keep ia confiar` responde na mesma aba (duas setas passariam do
//! ponto).
//!
//! Nas pastas da pessoa, e noutra só onde ela não traz nada que o Claude Code
//! execute ao abrir (`por_que_nao_confiar`): a pergunta é a barreira dele
//! contra a pasta de terceiros (um repositório clonado, um zip, o ramo de um
//! PR) cujo `.claude/settings.json` roda um gancho assim que o `claude` abre.
//! Ali a pergunta fica para a pessoa. O app do Mac e o do Windows, que também
//! respondem, perguntam o mesmo ao núcleo (`keep ia pode-confiar`). A aba que
//! ficou na pergunta sem ninguém para responder, o `keep continuar` responde
//! (`responder_paradas`). A pergunta de como retomar a conversa grande, que o
//! Claude retomado faz ao subir ou ao receber a mensagem depois de muito tempo
//! parado, é respondida aqui também (`responder_retomada`).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::cli::{Args, recusa, responde, uso_errado};
use crate::{caminhos, daemon, trocar};

/// As chaves de `.claude/settings.json` e `settings.local.json` que o Claude Code não executa ao abrir. Qualquer outra
/// (`hooks`, `statusLine`, `env`, `apiKeyHelper`, `enabledPlugins`, `enableAllProjectMcpServers` e as que ainda vierem)
/// deixa a pergunta para a pessoa; `permissions`, só quando restringe (`permissoes_inertes`).
const CHAVES_INERTES: [&str; 11] = [
    "$schema",
    "model",
    "outputStyle",
    "language",
    "includeCoAuthoredBy",
    "cleanupPeriodDays",
    "alwaysThinkingEnabled",
    "effortLevel",
    "spinnerTipsEnabled",
    "respectGitignore",
    "disableAllHooks",
];

/// `permissions` que só restringem: negar (`deny`), perguntar (`ask`), o modo padrão ou o de plano. Liberar ferramentas
/// (`allow`) ou pastas (`additionalDirectories`), ou um modo que dispensa a aprovação, tira da pessoa o que a pergunta
/// de confiança guarda: o modelo, guiado pelo que a pasta traz (um `CLAUDE.md`), rodaria comandos sem ela aprovar.
fn permissoes_inertes(p: &Value) -> bool {
    p.as_object().is_some_and(|o| {
        o.iter().all(|(k, v)| match k.as_str() {
            "deny" | "ask" | "disableBypassPermissionsMode" => true,
            "allow" | "additionalDirectories" => v.as_array().is_some_and(|a| a.is_empty()),
            "defaultMode" => matches!(v.as_str(), Some("default" | "plan")),
            _ => false,
        })
    })
}

/// As pastas temporárias do sistema: a do processo (`TMPDIR`; no Windows, `%TEMP%`) e as de sempre no Unix.
fn temporarias() -> Vec<PathBuf> {
    let mut t = vec![std::env::temp_dir()];
    if cfg!(unix) {
        t.extend(["/tmp", "/var/tmp", "/var/folders"].map(PathBuf::from));
    }
    t
}

/// `d` é `raiz` ou fica dentro dela, como o sistema compara: pelo destino real dos dois (a pasta do keepd vem
/// resolvida, e a casa pode ter um link no caminho); no Windows, sem caixa (`C:\Users\Ana` é `c:\users\ana`).
fn sob(d: &Path, raiz: &Path) -> bool {
    if cfg!(windows) {
        crate::confinar_win::dentro_de(&raiz.to_string_lossy(), &d.to_string_lossy())
    } else {
        let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
        real(d).starts_with(real(raiz))
    }
}

/// Pasta baixada ou temporária, onde fica o clone de terceiros: o sim nunca vale nela. A temporária que contém a casa
/// (a casa de um teste) não barra o que está nela.
fn baixada_ou_temporaria(pasta: &Path, casa: &Path, temporarias: &[PathBuf]) -> bool {
    sob(pasta, &casa.join("Downloads")) || temporarias.iter().any(|t| sob(pasta, t) && !sob(casa, t))
}

/// Por que o Keep não responde sozinho "sim" à pergunta de confiança numa pasta. Decisão da pessoa (10/12/2026): nas
/// pastas dela — a casa, o que está em `Projetos` e `Documents` dela (as worktrees nascem dentro do projeto) e a pasta
/// dada ao `keep nova --pasta` — o sim vale sempre; numa baixada ou temporária (`Downloads`, as temporárias do
/// sistema), onde fica o clone de terceiros, nunca. Noutra, só quando ela, ou uma acima dela, não traz o que o Claude
/// Code executa ao abrir, antes de qualquer conversa — servidores MCP (`.mcp.json`; os que a configuração da pessoa
/// já aprova pelo nome sobem sozinhos) ou, em `.claude/settings.json` e `settings.local.json`, uma chave fora das
/// inertes, ou um arquivo que não dá para ler como objeto JSON. As pastas de cima vão até a casa, que fica de fora (a
/// `.claude` dela é a configuração da própria pessoa); fora da casa, até a raiz. `None`: pode responder.
pub fn por_que_nao_confiar(pasta: &Path) -> Option<String> {
    por_que_nao_confiar_em(pasta, &caminhos::casa(), &temporarias(), false)
}

fn por_que_nao_confiar_em(pasta: &Path, casa: &Path, temporarias: &[PathBuf], dada: bool) -> Option<String> {
    if !pasta.is_absolute() {
        return Some(format!("a pasta não é um caminho absoluto ({})", pasta.display()));
    }
    // Existe (como arquivo, pasta ou link, até quebrado); `Err` quando não dá para saber.
    let existe = |p: &Path| match std::fs::symlink_metadata(p) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("{}: {e}", p.display())),
    };
    // Sem reconhecer a casa, a subida chegaria à configuração da própria pessoa, que tem ganchos, e nada mais seria
    // respondido.
    let e_a_casa = |d: &Path| sob(d, casa) && sob(casa, d);
    if baixada_ou_temporaria(pasta, casa, temporarias) {
        return Some(format!("{} é pasta baixada ou temporária", pasta.display()));
    }
    if dada || e_a_casa(pasta) || ["Projetos", "Documents"].iter().any(|a| sob(pasta, &casa.join(a))) {
        return None;
    }
    for dir in pasta.ancestors().take_while(|d| !e_a_casa(d)) {
        let mcp = dir.join(".mcp.json");
        match existe(&mcp) {
            Ok(false) => {}
            Ok(true) => return Some(format!("{} traz servidores MCP", mcp.display())),
            Err(e) => return Some(e),
        }
        for nome in ["settings.json", "settings.local.json"] {
            let arquivo = dir.join(".claude").join(nome);
            match existe(&arquivo) {
                Ok(false) => continue,
                Ok(true) => {}
                Err(e) => return Some(e),
            }
            let objeto = caminhos::ler_texto_ate(&arquivo, caminhos::LEITURA_MAXIMA)
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                .and_then(|v| v.as_object().cloned());
            let Some(objeto) = objeto else {
                return Some(format!("{} não dá para ler como configuração", arquivo.display()));
            };
            let executa = objeto.iter().find(|(k, v)| match k.as_str() {
                "permissions" => !permissoes_inertes(v),
                k => !CHAVES_INERTES.contains(&k),
            });
            if let Some((chave, _)) = executa {
                return Some(format!("{} tem `{chave}`", arquivo.display()));
            }
        }
    }
    None
}

/// `keep ia pode-confiar --pasta=<pasta>`: `ok` quando o Keep pode responder sozinho "sim" à pergunta de confiança
/// nessa pasta; recusa `baixada-ou-temporaria` ou `config-executavel`, com o porquê, quando não.
pub fn cli_pode(a: &Args) -> i32 {
    let Some(pasta) = a.opcao("pasta").map(Path::new).filter(|p| p.is_absolute()) else {
        return uso_errado("keep ia pode-confiar --pasta=<pasta absoluta>");
    };
    match por_que_nao_confiar(pasta) {
        None => responde(json!({ "ok": true })),
        Some(porque) if baixada_ou_temporaria(pasta, &caminhos::casa(), &temporarias()) => {
            responde(recusa("baixada-ou-temporaria", &porque))
        }
        Some(porque) => responde(recusa("config-executavel", &porque)),
    }
}

/// As linhas da pergunta, quando ela é o que está no pé da tela: o bloco depois da última régua (a tela inteira, se
/// não há régua), que termina no rodapé dela, com o cabeçalho e poucas linhas. O Claude Code desenha a pergunta sob
/// uma régua, logo abaixo do que o shell já mostrava (o comando que o subiu; numa aba que saiu de outro Claude, o
/// `/exit` e o "Resume this session"), e isso fica acima dela, de fora: em 10/11/2026 essas linhas passaram das 16 da
/// tela inteira, e a pergunta de uma conversa retomada na mesma aba ficou sem resposta. Uma conversa traz no pé a
/// caixa de entrada (duas réguas em volta do `❯`) e o rodapé dela: a pergunta impressa no meio da conversa (um
/// arquivo que o modelo leu, um `cat`) fica acima da última régua e não é ela, e responder apertaria Enter no que a
/// conversa tivesse à vista.
fn bloco_da_pergunta(tela: &str) -> Option<Vec<&str>> {
    let linhas: Vec<&str> = tela.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let regua = "─".repeat(12);
    let inicio = linhas.iter().rposition(|l| l.starts_with(&regua)).map_or(0, |i| i + 1);
    let bloco = linhas[inicio..].to_vec();
    let e = bloco.len() <= 16
        && bloco.last().is_some_and(|l| l.to_lowercase().contains("enter to confirm"))
        && bloco.iter().any(|l| l.contains("Quick safety check") || l.contains("Do you trust the files in this folder"));
    e.then_some(bloco)
}

pub fn e_a_pergunta(tela: &str) -> bool {
    bloco_da_pergunta(tela).is_some()
}

/// Onde o ponteiro da pergunta está: `Some(true)` no sim, `Some(false)` no
/// não, `None` quando a pergunta não está na tela. Só nas linhas dela.
pub fn ponteiro(tela: &str) -> Option<bool> {
    let bloco = bloco_da_pergunta(tela)?;
    let tem = |texto: &str| bloco.iter().any(|l| l.contains(texto));
    if !tem("Yes, I trust this folder") || !tem("No, exit") {
        return None;
    }
    // Um ponteiro só: outra pergunta (uma permissão) que mostre num arquivo as linhas desta traz o dela também, e o
    // Enter aprovaria o que ela pede.
    if bloco.iter().filter(|l| l.starts_with('❯')).count() != 1 {
        return None;
    }
    for t in bloco {
        if !t.starts_with('❯') {
            continue;
        }
        if t.contains("Yes, I trust this folder") {
            return Some(true);
        }
        if t.contains("No, exit") {
            return Some(false);
        }
    }
    None
}

/// O Claude já está na conversa: o rodapé dele nas últimas linhas da tela. O que o shell mostrou antes (um Claude
/// que saiu da mesma aba, um `cat`) fica acima e não conta.
fn na_conversa(tela: &str) -> bool {
    tela.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .rev()
        .take(3)
        .any(|l| l.contains("bypass permissions") || l.contains("? for shortcuts"))
}

pub fn marca(shell: u32) -> PathBuf {
    caminhos::casa().join(".local/state/keep/trust").join(shell.to_string())
}

fn aba_do_shell(shell: u32) -> Option<(String, u32)> {
    let r = daemon::listar().ok()?;
    r.abas
        .iter()
        .find(|a| a.info.shell_pid == shell && !a.info.finished)
        .map(|a| (a.ws.clone(), a.info.id))
}

/// A pasta do programa da frente da aba (o Claude que pergunta), como o keepd a vê agora.
fn pasta_da_aba(ws: &str, tab: u32) -> Option<PathBuf> {
    let r = daemon::listar().ok()?;
    let aba = r.abas.iter().find(|a| a.ws == ws && a.info.id == tab)?;
    Some(PathBuf::from(&aba.info.cwd)).filter(|p| p.is_absolute())
}

/// `keep ia confiar <shell> [--pasta-dada=<pasta>]`. `--pasta-dada`: a que o `keep nova --pasta` deu à aba, onde o sim
/// vale (`por_que_nao_confiar`).
pub fn cli(args: &[String]) -> i32 {
    let Some(shell) = args.first().and_then(|s| s.parse::<u32>().ok()) else { return 2 };
    let dada = args.iter().find_map(|a| a.strip_prefix("--pasta-dada=")).map(PathBuf::from);
    responder_uma(shell, dada.as_deref(), false);
    0
}

/// Outro já responde a aba deste shell: a marca dele tem menos de um minuto (quem responde dura até 40 s, e a marca de
/// um que morreu no meio não segura a aba).
fn ocupada(shell: u32) -> bool {
    std::fs::metadata(marca(shell))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|d| d < Duration::from_secs(60))
}

/// Responde a pergunta na aba do shell, um de cada vez: duas setas passariam do ponto, e o Enter cairia no "No, exit".
/// E a de como retomar a conversa grande, se ela vem ao subir (`responder`); `com_trava`: quem chama já tem a trava da
/// troca da aba (a troca). `true`: respondeu sim à confiança.
pub(crate) fn responder_uma(shell: u32, dada: Option<&Path>, com_trava: bool) -> bool {
    let m = marca(shell);
    if let Some(dir) = m.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if ocupada(shell) {
        return false;
    }
    let _ = std::fs::remove_file(&m);
    if std::fs::OpenOptions::new().write(true).create_new(true).open(&m).is_err() {
        return false;
    }
    let respondeu = responder(shell, dada, com_trava);
    let _ = std::fs::remove_file(&m);
    respondeu
}

fn responder(shell: u32, dada: Option<&Path>, com_trava: bool) -> bool {
    let Some((ws, tab)) = aba_do_shell(shell) else { return false };
    let fim = Instant::now() + Duration::from_secs(40);
    let mut ultimo: Option<Instant> = None;
    let mut pasta_conferida = false;
    let mut confiou = false;
    while Instant::now() < fim {
        std::thread::sleep(Duration::from_millis(400));
        let Ok(tela) = daemon::tela(&ws, tab) else { return confiou };
        match ponteiro(&tela) {
            None => {
                if na_conversa(&tela) {
                    return confiou;
                }
                // A pergunta de como retomar a conversa grande, que o Claude retomado faz ao subir, também depois desta
                // (pedido de 12/12/2026: a troca, a restauração e o acordar a respondem): com a trava da troca da aba,
                // como na rodada (`responder_retomadas`). Uma vez só: a que espera cota fica para a rodada.
                if na_retomada(&tela) {
                    let trava = if com_trava { None } else { trocar::trava_da_aba(&ws, tab).ok() };
                    if com_trava || trava.is_some() {
                        let _ = responder_retomada(&ws, tab);
                    }
                    return confiou;
                }
            }
            // O Enter no sim já foi: a pergunta ainda à vista não leva outro.
            Some(_) if confiou => {}
            Some(sim) => {
                // Com a pergunta na tela, a pasta é a do Claude que pergunta (a de quem digitou `claude` pode ser
                // outra: o `confinar` sobe na pasta presa). Sem pasta vista, ou com o que ele executa ao abrir, a
                // pergunta fica para a pessoa.
                if !pasta_conferida {
                    let pode = |p: &Path| por_que_nao_confiar_em(p, &caminhos::casa(), &temporarias(), dada == Some(p)).is_none();
                    match pasta_da_aba(&ws, tab) {
                        Some(pasta) if pode(&pasta) => pasta_conferida = true,
                        _ => return false,
                    }
                }
                if ultimo.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) {
                    continue;
                }
                let tecla: &[u8] = if sim { b"\r" } else { b"\x1b[B" };
                if trocar::tecla(&ws, tab, tecla).is_err() {
                    return false;
                }
                ultimo = Some(Instant::now());
                confiou = sim;
            }
        }
    }
    confiou
}

/// As abas paradas na pergunta sem ninguém para responder: a do `keep nova`, que só digita a linha; a do `keep ia
/// confiar` que desistiu antes de ela aparecer; a do rodapé que o Claude Code mudou (três abas em 10/12/2026, até
/// alguém ver). O `keep continuar`, que os apps pedem a cada 15 s, passa por elas. Só as que seguem iguais depois de
/// uma olhada: quem já responde (o app, numa aba desenhada) move o ponteiro nesse meio-tempo. Devolve as respondidas.
pub fn responder_paradas() -> Vec<(String, u32)> {
    let paradas = || -> Vec<(String, u32, u32, bool)> {
        let Ok(r) = daemon::listar() else { return Vec::new() };
        let contas = crate::contas::listar(false);
        let pausada = crate::pausa::pausadas(&r);
        crate::abas::das_abas(&r, &contas)
            .into_iter()
            .filter(|i| i.agente == "claude" && !pausada(&i.workspace, i.aba))
            .filter_map(|i| {
                let aba = r.aba(&i.workspace, i.aba)?;
                let no_sim = daemon::tela(&i.workspace, i.aba).ok().and_then(|t| ponteiro(&t))?;
                let shell = aba.info.shell_pid;
                let livre = shell != 0 && !ocupada(shell) && por_que_nao_confiar(Path::new(&aba.info.cwd)).is_none();
                livre.then_some((i.workspace, i.aba, shell, no_sim))
            })
            .collect()
    };
    let antes = paradas();
    if antes.is_empty() {
        return Vec::new();
    }
    std::thread::sleep(Duration::from_millis(1500));
    let depois = paradas();
    antes.into_iter().filter(|a| depois.contains(a) && responder_uma(a.2, None, false)).map(|(ws, aba, ..)| (ws, aba)).collect()
}

/// Uma opção da pergunta de como retomar a conversa grande.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Opcao {
    /// "Resume from summary (instant, recommended)", da pergunta de 10/12/2026.
    Resumo,
    /// A conversa inteira: "Resume full session as-is" (10/12/2026) ou "Resume" (12/12/2026).
    Inteira,
    /// O que perde a conversa ou a pergunta ("Start a new conversation", "Don't ask again"), ou outra: nunca.
    Outra,
}

/// A pergunta do Claude Code ao retomar uma conversa grande, no pé da tela. Duas versões: a de 10/12/2026 ("This
/// session is 2h 19m old and 360.2k tokens. Resuming the full session uses a lot of your usage limits…": "1. Resume
/// from summary (instant, recommended)", "2. Resume full session as-is", "3. Don't ask again") e a de 12/12/2026
/// ("Resume this conversation? This conversation has been inactive for 9h 45m and is 293.6k tokens long. Resuming it
/// will use about 5% of your 5-hour usage limit.": "1. Resume", "2. Start a new conversation", e "esc to resume" no
/// rodapé), que o Keep não reconhecia (uma aba ficou nela em 12/12/2026, depois de mudar de conta).
#[derive(Debug)]
struct Retomada {
    opcoes: Vec<Opcao>,
    /// A opção do ponteiro.
    ponteiro: usize,
    /// As linhas da pergunta numa só: a aba estreita quebra as frases.
    texto: String,
}

/// A pergunta da retomada no pé da tela, pelo que a define e não por uma frase: o rodapé dela ("enter to confirm",
/// também quebrado em duas linhas) no pé da tela, um ponteiro só, e as opções numeradas (também quebradas), com uma
/// que retoma a conversa inteira ("Resume…") e a que a retoma pelo resumo ou a que recomeça ("Start a new
/// conversation"). O bloco é o de depois da última régua: a mesma pergunta impressa numa conversa fica acima da caixa.
fn retomada(tela: &str) -> Option<Retomada> {
    static OPCAO: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let opcao = OPCAO.get_or_init(|| regex::Regex::new(r"^(❯\s*)?(\d+)\.\s+(.+)$").expect("regex válida"));
    let linhas: Vec<&str> = tela.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let regua = "─".repeat(12);
    let inicio = linhas.iter().rposition(|l| l.starts_with(&regua)).map_or(0, |i| i + 1);
    // Sem régua, as últimas linhas: numa aba estreita a pergunta passa de 12.
    let bloco = &linhas[inicio.max(linhas.len().saturating_sub(20))..];
    let rodape = bloco.iter().rposition(|l| l.to_lowercase().contains("enter to confirm"))?;
    if rodape + 2 < bloco.len() || bloco.iter().filter(|l| l.starts_with('❯')).count() != 1 {
        return None;
    }
    let mut opcoes: Vec<(bool, String)> = Vec::new();
    for l in &bloco[..rodape] {
        match opcao.captures(l) {
            Some(c) if c[2].parse::<usize>() == Ok(opcoes.len() + 1) => opcoes.push((c.get(1).is_some(), c[3].to_string())),
            // A opção quebrada segue na linha de baixo.
            _ => {
                if let Some(o) = opcoes.last_mut() {
                    o.1 = format!("{} {l}", o.1);
                }
            }
        }
    }
    let classe = |t: &str| {
        let t = t.to_lowercase();
        if !t.starts_with("resume") {
            Opcao::Outra
        } else if t.contains("summary") {
            Opcao::Resumo
        } else {
            Opcao::Inteira
        }
    };
    let classes: Vec<Opcao> = opcoes.iter().map(|o| classe(&o.1)).collect();
    let recomeca = opcoes.iter().any(|o| o.1.to_lowercase().contains("new conversation"));
    let e = classes.contains(&Opcao::Inteira) && (classes.contains(&Opcao::Resumo) || recomeca);
    let ponteiro = opcoes.iter().position(|o| o.0)?;
    e.then(|| Retomada { opcoes: classes, ponteiro, texto: bloco.join(" ") })
}

/// A pergunta da retomada (`retomada`) com o ponteiro na primeira opção, onde ela abre: ninguém o moveu.
pub fn na_retomada(tela: &str) -> bool {
    retomada(tela).is_some_and(|q| q.ponteiro == 0)
}

/// Os tokens que a pergunta da retomada diz ("This session is 2h 19m old and 360.2k tokens.", "…and is 293.6k tokens
/// long.").
fn tokens_da_retomada(texto: &str) -> Option<f64> {
    static R: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let r = R.get_or_init(|| regex::Regex::new(r"(?i)\b(\d+(?:\.\d+)?)\s*([km]?)\s+tokens\b").expect("regex válida"));
    let c = r.captures_iter(texto).last()?;
    let n: f64 = c[1].parse().ok()?;
    Some(n * match c[2].to_ascii_lowercase().as_str() {
        "k" => 1e3,
        "m" => 1e6,
        _ => 1.0,
    })
}

/// O quanto de uma janela da conta reler a conversa inteira gasta, pelo que a pergunta diz ("Resuming it will use
/// about 5% of your 5-hour usage limit."): a janela ("5h", "7d") e os pontos.
fn custo_da_retomada(texto: &str) -> Option<(&'static str, f64)> {
    static R: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let r = R.get_or_init(|| regex::Regex::new(r"(?i)(\d+(?:\.\d+)?)\s*%\s+of\s+your\s+(5-hour|weekly)").expect("regex válida"));
    let c = r.captures(texto)?;
    Some((if c[2].eq_ignore_ascii_case("weekly") { "7d" } else { "5h" }, c[1].parse().ok()?))
}

/// A janela de contexto do modelo que a última statusLine da aba de shell `shell` disse, se é da `conversa` que se
/// retoma (a do Claude que a levava antes); sem ela, a de 200 mil, a menor.
fn janela_de_contexto(shell: u32, conversa: Option<&str>) -> f64 {
    std::fs::read(crate::statusline::pasta().join(format!("{shell}.json")))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        // Só a da conversa que se retoma, e não a de outra que rodou antes no mesmo shell, talvez noutro modelo.
        .filter(|v| v.get("session_id").and_then(Value::as_str).is_none_or(|s| conversa == Some(s)))
        .and_then(|v| v.get("context_window")?.get("context_window_size")?.as_f64())
        .unwrap_or(200_000.0)
}

/// A decisão de 10/12/2026 («retomar pelo resumo perde detalhes»): a conversa grande volta inteira quando cabe com
/// folga na janela de contexto do modelo (até 80% dela: o resto é para o trabalho que segue, antes de o Claude a
/// compactar sozinho, o que daria um resumo do mesmo jeito) e a conta da aba tem cota para relê-la sem o cache (com
/// folga pela medição e fora da reserva do ritmo). Fora disso, pelo resumo, que o Claude recomenda; sem saber os
/// tokens, também. Nunca o "Don't ask again", que deixaria todas as retomadas sem a pergunta.
pub fn retomar_inteira(tokens: Option<f64>, janela: f64, com_cota: bool) -> bool {
    com_cota && tokens.is_some_and(|t| t <= janela * 0.8)
}

/// Se a conta em que a aba roda tem cota para reler a conversa inteira, com o `custo` que a pergunta diz
/// (`custo_da_retomada`): `Some(true)` com folga pela medição, fora da reserva do ritmo e com o custo cabendo na
/// janela dele; `Some(false)` sem isso; `None` sem saber (a conta da aba não se sabe, ou a medição é velha).
fn cota_da_aba(i: &crate::abas::IaAba, contas: &[crate::contas::Conta], custo: Option<(&str, f64)>) -> Option<bool> {
    let atual = i.atual.as_deref()?;
    let agora = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
    let fable = crate::abas::no_fable(i.pid);
    let l = crate::uso::em_cache_de(contas).into_iter().find(|l| l.account.e(atual))?;
    if l.reservada_para(agora, fable) {
        return Some(false);
    }
    match l.folga_para(agora, fable) {
        crate::uso::Folga::Cheia => Some(false),
        crate::uso::Folga::Desconhecida => None,
        crate::uso::Folga::Tem => Some(custo.is_none_or(|(janela, pontos)| l.cabe(janela, pontos, agora))),
    }
}

/// A opção a escolher (`responder_retomada`): na pergunta sem resumo, a inteira, salvo com a conta sabida sem `cota`
/// (`None`: a pergunta espera); na com resumo, a inteira quando `inteira` (`retomar_inteira`), senão o resumo. Nunca
/// a que recomeça nem a que deixa de perguntar.
fn alvo(opcoes: &[Opcao], cota: Option<bool>, inteira: bool) -> Option<Opcao> {
    match (opcoes.contains(&Opcao::Resumo), cota) {
        (false, Some(false)) => None,
        (false, _) => Some(Opcao::Inteira),
        (true, _) if inteira => Some(Opcao::Inteira),
        (true, _) => Some(Opcao::Resumo),
    }
}

/// Responde a pergunta de como retomar a conversa grande na aba `ws`#`aba`, se ela está nela com o ponteiro na
/// primeira opção, onde ela abre (quem chama tem a trava da troca da aba, `trocar::trava_da_aba`). Na de 10/12/2026,
/// inteira quando `retomar_inteira` diz (a seta para baixo, o ponteiro conferido, e o Enter), senão pelo resumo (o
/// Enter). Na de 12/12/2026, que não tem resumo, o "Resume" (o Enter) quando a conta da aba tem cota para reler a
/// conversa, com o que a pergunta diz que isso gasta da janela de 5 h; sabida sem essa cota, a pergunta espera a conta
/// ter folga ou a troca a quente levar a aba para uma que tenha (`sincronizar`), sem tecla nenhuma; sem medição, o
/// "Resume", para a aba não ficar parada (o limite, se vier, segue o caminho de sempre). O Enter só confirma uma opção
/// que retoma a conversa: nunca o "Start a new conversation", que a perde, nem o "Don't ask again". Devolve como
/// respondeu.
pub fn responder_retomada(ws: &str, aba: u32) -> Option<&'static str> {
    let q = daemon::tela(ws, aba).ok().and_then(|t| retomada(&t)).filter(|q| q.ponteiro == 0)?;
    let r = daemon::listar().ok()?;
    let contas = crate::contas::listar(false);
    let shell = r.aba(ws, aba)?.info.shell_pid;
    let abas = crate::abas::das_abas(&r, &contas);
    let i = abas.iter().find(|i| i.workspace == ws && i.aba == aba);
    let cota = i.and_then(|i| cota_da_aba(i, &contas, custo_da_retomada(&q.texto)));
    let janela = janela_de_contexto(shell, i.and_then(|i| i.conversa.as_deref()));
    let tokens = tokens_da_retomada(&q.texto);
    let alvo = alvo(&q.opcoes, cota, retomar_inteira(tokens, janela, cota == Some(true)))?;
    // Uma retomada por vez, e só com folga na janela de 5 h da conta, somadas as que a medição ainda não viu
    // (`crate::vez`): a pergunta fica para a próxima rodada. O custo que ela diz ensina o da conta.
    let conta = i.and_then(|i| i.atual.as_deref()).and_then(|k| crate::contas::achar(&contas, k));
    let dito = custo_da_retomada(&q.texto).filter(|(janela, _)| *janela == "5h").map(|(_, p)| p);
    if let (Some(p), Some(c), Some(t)) = (dito, conta, tokens) {
        crate::vez::aprender(c, t, p);
    }
    let pontos = dito.unwrap_or_else(|| crate::vez::custo(conta, tokens.unwrap_or(0.0)));
    crate::vez::tomar(conta, ws, aba, pontos).ok()?;
    // A opção escolhida é a do ponteiro ou a logo abaixo dela: uma seta, no máximo, conferida.
    match q.opcoes.iter().position(|o| *o == alvo)? {
        0 => {}
        1 => {
            trocar::tecla(ws, aba, b"\x1b[B").ok()?;
            let _ = daemon::espera(Duration::from_secs(2), Duration::from_millis(100), || {
                retomada(&daemon::tela(ws, aba).ok()?).filter(|q| q.ponteiro == 1).map(|_| ())
            });
        }
        _ => return None,
    }
    // O Enter confirma onde o ponteiro está: na inteira (a seta pegou, também depois da espera) ou no resumo (a seta não
    // pegou). A pergunta não fica com o ponteiro que o próprio Keep moveu. A seta que não pegou em 2 s ainda pode pegar
    // antes do Enter, e aí não se sabe ao certo qual ele confirmou.
    let agora = retomada(&daemon::tela(ws, aba).ok()?)?;
    let como = match agora.opcoes.get(agora.ponteiro)? {
        Opcao::Inteira => "inteira",
        Opcao::Resumo if alvo == Opcao::Inteira => "pelo resumo (ou inteira, se a seta pegou depois)",
        Opcao::Resumo => "pelo resumo",
        Opcao::Outra => return None,
    };
    trocar::tecla(ws, aba, b"\r").ok()?;
    Some(como)
}

/// As abas do Claude paradas na pergunta de como retomar a conversa grande, que nenhuma troca nem reabertura do Keep
/// respondeu (uma aba ficou nela em 10/12/2026 e outra em 12/12/2026, depois de mudar de conta), respondidas por
/// `responder_retomada` (pedido de 10/12/2026: nada fica parado). Só as que seguem iguais depois de uma olhada: quem
/// está na aba e mexe no ponteiro decide. Devolve as respondidas, e como.
pub fn responder_retomadas() -> Vec<(String, u32, &'static str)> {
    let paradas = || -> Vec<(String, u32)> {
        let Ok(r) = daemon::listar() else { return Vec::new() };
        let contas = crate::contas::listar(false);
        let pausada = crate::pausa::pausadas(&r);
        crate::abas::das_abas(&r, &contas)
            .into_iter()
            .filter(|i| i.agente == "claude" && !pausada(&i.workspace, i.aba))
            .filter(|i| daemon::tela(&i.workspace, i.aba).is_ok_and(|t| na_retomada(&t)))
            .map(|i| (i.workspace, i.aba))
            .collect()
    };
    let antes = paradas();
    if antes.is_empty() {
        return Vec::new();
    }
    std::thread::sleep(Duration::from_millis(1500));
    let depois = paradas();
    // Com a trava da troca da aba: a troca em curso responde ela mesma (`trocar::devolve_rascunho`), e duas respostas
    // juntas, cada uma com a sua seta, levariam o ponteiro ao "Don't ask again".
    antes
        .into_iter()
        .filter(|a| depois.contains(a))
        .filter_map(|(ws, aba)| {
            let _trava = trocar::trava_da_aba(&ws, aba).ok()?;
            Some((ws.clone(), aba, responder_retomada(&ws, aba)?))
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    /// A pergunta de 10/12/2026, numa aba.
    fn pergunta_antiga() -> String {
        let regua = "─".repeat(40);
        format!(
            "  ⎿  Feedback cancelled\n{regua}\n  This session is 2h 19m old and 360.2k tokens.\n  Resuming the full session uses a \
             lot of your usage limits. Resuming from a summary uses\n  less.\n  ❯ 1. Resume from summary (instant, \
             recommended)\n    2. Resume full session as-is\n    3. Don't ask again\n  enter to confirm · esc to cancel\n"
        )
    }

    /// A pergunta de 12/12/2026 na aba de 41 colunas em que ela parou, com as frases quebradas como o Claude Code as
    /// quebra.
    fn pergunta_nova_41() -> String {
        let regua = "─".repeat(41);
        format!(
            "● Pronto.\n{regua}\n  Resume this conversation?\n\n  This conversation has been inactive for\n  9h 45m and is \
             293.6k tokens long.\n  Resuming it will use about 5% of your\n  5-hour usage limit.\n\n  ❯ 1. Resume\n    2. Start a \
             new conversation\n\n  enter to confirm · esc to resume\n"
        )
    }

    #[test]
    fn a_pergunta_da_retomada_pelo_resumo() {
        let pergunta = pergunta_antiga();
        assert!(na_retomada(&pergunta));
        let q = retomada(&pergunta).unwrap();
        assert_eq!(q.opcoes, [Opcao::Resumo, Opcao::Inteira, Opcao::Outra], "o \"Don't ask again\" nunca é escolha");
        assert_eq!(tokens_da_retomada(&q.texto), Some(360_200.0));
        assert_eq!(custo_da_retomada(&q.texto), None);
        // O ponteiro em outra opção: quem o moveu decide.
        let outra = pergunta.replace("  ❯ 1. Resume from summary", "    1. Resume from summary").replace("    2. Resume full", "  ❯ 2. Resume full");
        assert!(!na_retomada(&outra));
        assert_eq!(retomada(&outra).map(|q| q.ponteiro), Some(1));
        // A mesma pergunta mostrada dentro de uma conversa, com a caixa embaixo.
        let regua = "─".repeat(40);
        let na_conversa = format!("{pergunta}{regua}\n❯ \n{regua}\n  ⏵⏵ bypass permissions on\n");
        assert!(retomada(&na_conversa).is_none());
    }

    /// A pergunta de 12/12/2026 (uma aba ficou nela até a aba geral responder): reconhecida na aba estreita, com as
    /// frases e o rodapé quebrados, sem régua, sob o que o shell mostrava, e por mais que mude a redação em volta das
    /// opções.
    #[test]
    fn a_pergunta_nova_da_retomada_em_qualquer_largura() {
        let estreita = pergunta_nova_41();
        assert!(na_retomada(&estreita), "41 colunas");
        let q = retomada(&estreita).unwrap();
        assert_eq!(q.opcoes, [Opcao::Inteira, Opcao::Outra], "o \"Start a new conversation\" nunca é escolha");
        assert_eq!(tokens_da_retomada(&q.texto), Some(293_600.0));
        assert_eq!(custo_da_retomada(&q.texto), Some(("5h", 5.0)));
        // Mais estreita: a opção e o rodapé também quebram.
        let regua = "─".repeat(28);
        let apertada = format!(
            "{regua}\n  Resume this conversation?\n  This conversation has been\n  inactive for 9h 45m and is\n  293.6k tokens \
             long.\n  Resuming it will use about\n  5% of your 5-hour usage\n  limit.\n  ❯ 1. Resume\n    2. Start a new\n       \
             conversation\n  enter to confirm · esc to\n  resume\n"
        );
        assert_eq!(retomada(&apertada).map(|q| (q.opcoes, q.ponteiro)), Some((vec![Opcao::Inteira, Opcao::Outra], 0)));
        // A tela como a aba geral a leu (larga, sem régua), sob o que o shell mostrava.
        let larga = "  Resume this conversation?\n  This conversation has been inactive for 9h 45m and is 293.6k tokens long.\n  \
                     Resuming it will use about 5% of your 5-hour usage limit.\n  ❯ 1. Resume\n    2. Start a new conversation\n  \
                     enter to confirm · esc to resume\n";
        assert!(na_retomada(&format!("{SHELL_ANTES}{larga}")));
        // Outra redação em volta das opções, e a frase da mensagem guardada.
        let outra = larga
            .replace("Resume this conversation?", "Pick up where you left off?")
            .replace("  ❯ 1. Resume\n", "  Your unsent message will still be there after you answer.\n  ❯ 1. Resume\n");
        assert!(na_retomada(&outra));
        // O ponteiro no recomeço: quem o moveu decide, e o Keep não confirma.
        let no_recomeco = estreita.replace("  ❯ 1. Resume", "    1. Resume").replace("    2. Start", "  ❯ 2. Start");
        assert!(!na_retomada(&no_recomeco));
        assert_eq!(retomada(&no_recomeco).map(|q| q.opcoes[q.ponteiro]), Some(Opcao::Outra));
    }

    /// O que não é a pergunta, mesmo com as palavras dela.
    #[test]
    fn as_palavras_da_retomada_fora_da_pergunta_nao_sao_ela() {
        let regua = "─".repeat(41);
        let pergunta = pergunta_nova_41();
        // Na conversa, com a caixa embaixo.
        assert!(retomada(&format!("{pergunta}{regua}\n❯ \n{regua}\n  ⏵⏵ bypass permissions on\n")).is_none());
        // O rodapé dela tem de ser o pé da tela.
        assert!(retomada(&format!("{pergunta}  uma linha\n  e outra\n  e mais outra\n")).is_none());
        // Uma permissão que mostra as linhas dela num arquivo: dois ponteiros, ou o ponteiro numa opção que não é dela.
        let permissao = |arquivo: &str| {
            format!(
                "{regua}\n Create file notas.txt\n  Resume this conversation?\n{arquivo}\n Do you want to create notas.txt?\n \
                 ❯ 1. Yes\n   2. No\n Enter to confirm · Esc to cancel\n"
            )
        };
        assert!(retomada(&permissao("  ❯ 1. Resume\n    2. Start a new conversation")).is_none());
        assert!(retomada(&permissao("  1. Resume\n  2. Start a new conversation")).is_none());
        // Uma lista com "Resume" sem a opção do resumo nem a que recomeça: outra pergunta.
        let outra = format!("{regua}\n  What now?\n  ❯ 1. Resume\n    2. Cancel\n  enter to confirm · esc to cancel\n");
        assert!(retomada(&outra).is_none());
    }

    /// A política (pedidos de 10/12 e 12/12/2026): na pergunta nova, o "Resume" com cota ou sem saber dela, e a espera
    /// com a conta sabida sem cota; na antiga, a inteira quando cabe e a conta tem cota, senão o resumo. Nunca a opção
    /// que recomeça nem a que deixa de perguntar.
    #[test]
    fn a_escolha_da_retomada() {
        let nova = [Opcao::Inteira, Opcao::Outra];
        assert_eq!(alvo(&nova, Some(true), false), Some(Opcao::Inteira));
        assert_eq!(alvo(&nova, None, false), Some(Opcao::Inteira), "sem medição, a aba não fica parada");
        assert_eq!(alvo(&nova, Some(false), true), None, "sem cota, espera: nunca recomeça");
        let antiga = [Opcao::Resumo, Opcao::Inteira, Opcao::Outra];
        assert_eq!(alvo(&antiga, Some(true), true), Some(Opcao::Inteira));
        assert_eq!(alvo(&antiga, Some(true), false), Some(Opcao::Resumo));
        assert_eq!(alvo(&antiga, Some(false), false), Some(Opcao::Resumo));
        assert_eq!(custo_da_retomada("Resuming it will use about 12.5% of your weekly usage limit."), Some(("7d", 12.5)));
    }

    const PERGUNTA: &str = " Quick safety check: Is this a project you created or one you trust?\n\n ❯ No, exit\n   Yes, I trust this folder\n\n Enter to confirm · Esc to cancel\n";

    #[test]
    fn le_onde_o_ponteiro_esta() {
        assert_eq!(ponteiro(PERGUNTA), Some(false));
        let no_sim = PERGUNTA.replace(" ❯ No, exit", "   No, exit").replace("   Yes, I trust", " ❯ Yes, I trust");
        assert_eq!(ponteiro(&no_sim), Some(true));
        assert_eq!(ponteiro("ele disse: Yes, I trust this folder e No, exit\n❯ "), None);
        assert_eq!(ponteiro("❯ "), None);
    }

    #[test]
    fn a_pergunta_impressa_dentro_de_uma_conversa_nao_e_a_pergunta() {
        let regua = "─".repeat(40);
        // As mesmas linhas, com a caixa de entrada que toda conversa traz embaixo.
        let na_conversa = format!("● Li o arquivo:\n{PERGUNTA}\n{regua}\n❯ \n{regua}\n  ⏵⏵ bypass permissions on\n");
        assert_eq!(ponteiro(&na_conversa), None);
        // Sem o cabeçalho e o rodapé dela, nem a tela inteira conta.
        assert_eq!(ponteiro(" ❯ No, exit\n   Yes, I trust this folder\n"), None);
        // Uma tela cheia de outra coisa, com as linhas no meio.
        let cheia: String = (0..30).map(|i| format!("linha {i}\n")).collect::<String>() + PERGUNTA;
        assert_eq!(ponteiro(&cheia), None);
        // O diálogo antigo, numerado, com o cabeçalho antigo.
        let antigo = "Do you trust the files in this folder?\n ❯ 1. Yes, I trust this folder\n   2. No, exit\n\n Enter to confirm · Esc to cancel\n";
        assert_eq!(ponteiro(antigo), Some(true));
    }

    /// O que o shell já mostrava quando o Claude subiu, numa aba que saiu de outro Claude (`/exit`) e retomou a
    /// conversa: o Claude Code desenha a pergunta sob uma régua, logo abaixo disso (a tela de 10/11/2026, com outros
    /// nomes).
    const SHELL_ANTES: &str = "Last login: Tue Nov 10 15:50:58 on ttys004\n\
pessoa@mac ~ % env -u CODEX_HOME KEEP_IA_ESCOLHA=claude:ana /usr/local/bin/claude --allow-dangerously-skip-permis\n\
sions --effort max --resume 00000000-0000-4000-8000-000000000000\n\
\n\
Resume this session with:\n\
claude --allow-dangerously-skip-permissions --effort max --resume 00000000-0000-4000-8000-000000000000\n\
pessoa@mac ~ % KEEP_IA_ESCOLHA=claude:ana claude --resume 00000000-0000-4000-8000-0000000000\n\
00\n";

    const PERGUNTA_NOVA: &str = " Accessing workspace:\n\n /Users/ana\n\n \
Quick safety check: Is this a project you created or one you trust? (Like your own code, a well-known open\n \
source project, or work from your team). If not, take a moment to review what's in this folder first.\n\n \
Claude Code'll be able to read, edit, and execute files here.\n\n Security guide\n\n \
❯ No, exit\n   Yes, I trust this folder\n\n Enter to confirm · Esc to cancel\n";

    #[test]
    fn a_pergunta_sob_o_que_o_shell_mostrava_e_a_pergunta() {
        let regua = "─".repeat(100);
        let tela = format!("{SHELL_ANTES}{regua}\n{PERGUNTA_NOVA}");
        assert!(tela.lines().filter(|l| !l.trim().is_empty()).count() > 16, "a tela inteira passa das 16 linhas");
        assert_eq!(ponteiro(&tela), Some(false));
        let no_sim = tela.replace(" ❯ No, exit", "   No, exit").replace("   Yes, I trust", " ❯ Yes, I trust");
        assert_eq!(ponteiro(&no_sim), Some(true));
        // O ponteiro é o da pergunta: as mesmas palavras mais acima, num `cat` do shell, não contam.
        let citada = format!("❯ Yes, I trust this folder\n{tela}");
        assert_eq!(ponteiro(&citada), Some(false));
        // Pergunta comprida demais (a régua não separa nada): não é ela.
        let comprida = format!("{regua}\n{}{PERGUNTA_NOVA}", "texto\n".repeat(12));
        assert_eq!(ponteiro(&comprida), None);
        // Uma permissão (régua, ponteiro e rodapé dela) que mostra as linhas da pergunta num arquivo: dois
        // ponteiros, não é ela.
        let permissao = format!(
            "{regua}\n Create file x.txt\n Quick safety check: Is this a project you created or one you trust?\n \
             ❯ Yes, I trust this folder\n   No, exit\n Do you want to create x.txt?\n ❯ 1. Yes\n   2. No\n\n \
             Enter to confirm · Esc to cancel\n"
        );
        assert_eq!(ponteiro(&permissao), None);
        // O rodapé dela tem de ser o pé da tela, e uma caixa de entrada embaixo não é ela.
        assert_eq!(ponteiro(&format!("{tela} depois do rodapé\n")), None);
        assert_eq!(ponteiro(&format!("{tela}{regua}\n❯ \n{regua}\n")), None);
    }

    /// A pergunta do Claude Code de dezembro de 2026, com o rodapé em minúsculas (três abas ficaram nela em 10/12/2026:
    /// o Keep só reconhecia "Enter to confirm"), na casa, com a frase de que lá o sim só vale nesta sessão.
    #[test]
    fn a_pergunta_com_o_rodape_em_minusculas_e_a_pergunta() {
        let regua = "─".repeat(54);
        let tela = format!(
            "{SHELL_ANTES}{regua}\n Accessing workspace:\n\n /Users/ana\n\n Quick safety check: Is this a project you created or\n \
             one you trust? (Like your own code, a well-known\n open source project, or work from your team). If\n \
             not, take a moment to review what's in this folder\n first.\n\n Claude Code'll be able to read, edit, and execute\n \
             files here. This is your home folder, so Yes lasts\n for this session only.\n\n Security guide\n\n \
             ❯ No, exit\n   Yes, I trust this folder\n\n enter to confirm · esc to cancel\n"
        );
        assert_eq!(ponteiro(&tela), Some(false));
        let no_sim = tela.replace(" ❯ No, exit", "   No, exit").replace("   Yes, I trust", " ❯ Yes, I trust");
        assert_eq!(ponteiro(&no_sim), Some(true));
    }

    #[test]
    fn o_rodape_de_um_claude_que_ja_saiu_nao_e_a_conversa_aberta() {
        let regua = "─".repeat(40);
        let aberta = format!("● Pronto.\n{regua}\n❯ \n{regua}\n  ⏵⏵ bypass permissions on (shift+tab to cycle)\n");
        assert!(na_conversa(&aberta));
        assert!(na_conversa(&format!("{regua}\n❯ \n{regua}\n  ? for shortcuts\n")));
        // O rodapé de antes, e o shell embaixo com o Claude novo subindo.
        let saiu = format!("{aberta}{SHELL_ANTES}");
        assert!(!na_conversa(&saiu));
    }

    #[test]
    fn so_confia_sozinho_onde_a_pasta_nao_traz_o_que_o_claude_executa_ao_abrir() {
        let d = tempfile::tempdir().unwrap();
        let casa = d.path().join("casa");
        // Fora de `Projetos` e `Documents`, onde o sim vale sempre (o teste abaixo).
        let repo = casa.join("Desktop").join("repo");
        let sub = repo.join("sub");
        let config = |dir: &Path, nome: &str, texto: &str| {
            std::fs::create_dir_all(dir.join(".claude")).unwrap();
            std::fs::write(dir.join(".claude").join(nome), texto).unwrap();
        };
        std::fs::create_dir_all(&sub).unwrap();
        // A pasta sem nada, e a que só traz o inerte (o modelo, permissões que só restringem).
        assert_eq!(por_que_nao_confiar_em(&sub, &casa, &[], false), None);
        let restringe = r#"{"deny":["Bash(rm:*)"],"ask":["Bash(git push:*)"],"allow":[],"defaultMode":"plan"}"#;
        config(&sub, "settings.json", &format!(r#"{{"$schema":"x","permissions":{restringe},"model":"opus"}}"#));
        assert_eq!(por_que_nao_confiar_em(&sub, &casa, &[], false), None);
        // Permissões que liberam: o modelo rodaria, sem a pessoa aprovar, o que a pasta mandasse.
        for libera in [
            r#"{"allow":["Bash(*)"]}"#,
            r#"{"defaultMode":"bypassPermissions"}"#,
            r#"{"defaultMode":"acceptEdits"}"#,
            r#"{"additionalDirectories":["/"]}"#,
            r#"{"nova":true}"#,
            r#"["Bash(*)"]"#,
        ] {
            config(&sub, "settings.local.json", &format!(r#"{{"permissions":{libera}}}"#));
            let porque = por_que_nao_confiar_em(&sub, &casa, &[], false).unwrap_or_else(|| panic!("{libera}"));
            assert!(porque.contains("`permissions`"), "{porque}");
        }
        // O que o Claude Code executa ao abrir, e a chave que ainda não existe hoje.
        for chave in ["hooks", "statusLine", "env", "apiKeyHelper", "enabledPlugins", "enableAllProjectMcpServers", "nova"] {
            config(&sub, "settings.local.json", &format!(r#"{{"model":"opus","{chave}":{{}}}}"#));
            let porque = por_que_nao_confiar_em(&sub, &casa, &[], false).unwrap_or_else(|| panic!("{chave}"));
            assert!(porque.contains(&format!("`{chave}`")) && porque.contains("settings.local.json"), "{porque}");
        }
        std::fs::remove_file(sub.join(".claude").join("settings.local.json")).unwrap();
        // O que não dá para ler como configuração: a pergunta fica.
        for texto in ["[1]", "{", ""] {
            config(&sub, "settings.json", texto);
            assert!(por_que_nao_confiar_em(&sub, &casa, &[], false).is_some(), "{texto:?}");
        }
        config(&sub, "settings.json", "{}");
        // Servidores MCP do projeto, na pasta ou numa de cima.
        std::fs::write(repo.join(".mcp.json"), "{}").unwrap();
        assert!(por_que_nao_confiar_em(&sub, &casa, &[], false).unwrap().contains(".mcp.json"));
        std::fs::remove_file(repo.join(".mcp.json")).unwrap();
        // Um gancho no repositório de cima (uma worktree ou uma subpasta dele).
        config(&repo, "settings.json", r#"{"hooks":{"SessionStart":[]}}"#);
        assert!(por_que_nao_confiar_em(&sub, &casa, &[], false).is_some());
        std::fs::remove_file(repo.join(".claude").join("settings.json")).unwrap();
        // A casa é da pessoa: os ganchos e o `.mcp.json` dela não contam, nem o que fica acima dela.
        config(&casa, "settings.json", r#"{"hooks":{}}"#);
        std::fs::write(casa.join(".mcp.json"), "{}").unwrap();
        config(d.path(), "settings.json", r#"{"hooks":{}}"#);
        assert_eq!(por_que_nao_confiar_em(&sub, &casa, &[], false), None);
        assert_eq!(por_que_nao_confiar_em(&casa, &casa, &[], false), None);
        // A casa dada por um link e a pasta pelo caminho real (como o keepd a diz): reconhecida do mesmo jeito.
        #[cfg(unix)]
        {
            let link = d.path().join("link-da-casa");
            std::os::unix::fs::symlink(&casa, &link).unwrap();
            assert_eq!(por_que_nao_confiar_em(&sub.canonicalize().unwrap(), &link, &[], false), None);
        }
        // Fora da casa, as de cima contam até a raiz.
        let fora = d.path().join("fora").join("x");
        std::fs::create_dir_all(&fora).unwrap();
        assert!(por_que_nao_confiar_em(&fora, &casa, &[], false).is_some());
        // Caminho relativo: nada a conferir, nada a responder.
        assert!(por_que_nao_confiar_em(Path::new("repo"), &casa, &[], false).is_some());
    }

    /// Decisão de 10/12/2026: nas pastas da pessoa o sim vale mesmo com o que o Claude Code executa ao abrir; numa
    /// baixada ou temporária, nunca; noutra, a regra de sempre, salvo a pasta dada ao `keep nova --pasta`.
    #[test]
    fn nas_pastas_da_pessoa_o_sim_vale_sempre_e_nunca_na_baixada_ou_temporaria() {
        let d = tempfile::tempdir().unwrap();
        let casa = d.path().join("casa");
        let tmp = d.path().join("tmp");
        let pode = |p: &Path, dada| por_que_nao_confiar_em(p, &casa, std::slice::from_ref(&tmp), dada);
        let executa = |dir: &Path| {
            std::fs::create_dir_all(dir.join(".claude")).unwrap();
            std::fs::write(dir.join(".claude").join("settings.json"), r#"{"hooks":{"SessionStart":[]}}"#).unwrap();
            std::fs::write(dir.join(".mcp.json"), "{}").unwrap();
        };
        for p in [
            casa.clone(),
            casa.join("Projetos").join("app"),
            casa.join("Projetos").join("app").join(".claude").join("worktrees").join("w"),
            casa.join("Documents").join("notas"),
        ] {
            executa(&p);
            assert_eq!(pode(&p, false), None, "{}", p.display());
        }
        for p in [casa.join("Downloads").join("repo"), tmp.join("clone")] {
            std::fs::create_dir_all(&p).unwrap();
            for dada in [false, true] {
                let porque = pode(&p, dada).unwrap_or_else(|| panic!("{}", p.display()));
                assert!(porque.contains("baixada ou temporária"), "{porque}");
            }
        }
        let outra = casa.join("Desktop").join("repo");
        executa(&outra);
        assert!(pode(&outra, false).is_some());
        assert_eq!(pode(&outra, true), None, "a dada ao `keep nova --pasta`");
        // A temporária que contém a casa (a de um teste) não barra o que está nela.
        assert_eq!(por_que_nao_confiar_em(&casa.join("Projetos").join("app"), &casa, &[d.path().to_path_buf()], false), None);
    }
}
