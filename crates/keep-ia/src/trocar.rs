//! Trocar a IA de uma aba: sair do Claude ou do Codex que roda nela (só com
//! a aba livre, ou com a pessoa dizendo que pode interromper), e subir a IA
//! escolhida na mesma conversa — ou, mudando de motor, numa conversa nova
//! com o contexto da anterior num arquivo privado.
//!
//! De uma conta do Claude para outra com o Claude aberto, nada sai: o
//! armazém de login da aba é regravado com o acesso da conta nova
//! (`quente.rs`), e o mesmo Claude passa a falar por ela — salvo com a
//! conversa gravada noutra conta, que o Claude Code 2.1.339 não leva: ela sai
//! e volta na conta nova, já passada para ela (`dono_da_conversa`).
//!
//! Porte do `keep-ia trocar` do kit. A aba é digitada pelo daemon (como a
//! pessoa digitaria); a conta vai no ambiente da linha que sobe a IA — o
//! armazém da aba, só com o acesso da conta —, nunca num login copiado.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Map, Value, json};

use crate::abas::{self, SEGUIR_ORDEM};
use crate::contas::{self, Conta, Falta, Motor};
use crate::daemon::{self, Retrato, Teclado};
use crate::historico::{self, Origem};
use crate::linha::{self, Subida};
use crate::sessoes::{self, SessaoClaude};
use crate::tela::{self, Estado, Programa};
use crate::{caminhos, codex_daemon, contexto, dono_da_conversa, processos, programas, quente, remote_control, uso};

/// Por que não trocou: o motivo (para o app decidir) e o que dizer.
#[derive(Clone, Debug, PartialEq)]
pub struct Recusa {
    pub motivo: String,
    pub detalhe: String,
    pub extras: Map<String, Value>,
}

impl Recusa {
    pub fn nova(motivo: &str, detalhe: impl Into<String>) -> Recusa {
        Recusa { motivo: motivo.into(), detalhe: detalhe.into(), extras: Map::new() }
    }

    pub fn json(&self) -> Value {
        let mut m = self.extras.clone();
        m.insert("ok".into(), json!(false));
        m.insert("motivo".into(), json!(self.motivo));
        m.insert("detalhe".into(), json!(self.detalhe));
        Value::Object(m)
    }
}

fn erro(detalhe: impl Into<String>) -> Recusa {
    Recusa::nova("erro", detalhe)
}

/// O trabalho em segundo plano que a troca parou na conversa `id` (`parar_fundo`), para o "continue" do `keep
/// continuar` dizê-lo a ela (pedido de 09/12/2026: a aba geral da Clinica teve de avisar a conversa à mão).
pub fn fundo_parado(id: &str) -> PathBuf {
    caminhos::estado().join("fundo-parado").join(id)
}

/// O pedido de uma troca.
#[derive(Clone, Debug, Default)]
pub struct Pedido {
    pub ws: String,
    pub aba: u32,
    /// A escolha: `claude:ordem`, `claude:<ap>`, `gpt:<ap>`.
    pub para: String,
    pub interromper: bool,
    /// A aba está parada na tela de limite: um Esc fecha a espera.
    pub cancelar_limite: bool,
    /// A aba bateu o limite e precisa sair da conta (a sincronização): o trabalho em segundo plano não a segura e para
    /// com a saída do Claude, sem Esc nenhum (pedido de 09/12/2026: a geral da Clinica ficou no limite por um shell).
    pub parar_fundo: bool,
    /// Para `claude:ordem`: a conta em que rodar (a sincronização decide).
    pub conta: Option<String>,
    /// De onde veio o pedido (o menu da aba, a sincronização da ordem...), para o registro da escolha da aba.
    pub por: String,
    /// Sair do Claude e voltar na mesma conversa, mesmo sem mudar de conta: o processo novo larga o que o velho
    /// guardou (a trava de créditos, `sincronizar`).
    pub reabrir: bool,
    /// A troca sem pedido (a sincronização): a escolha da aba que a decidiu. Se a pessoa escolheu outra depois, a troca
    /// não acontece; sem ela, a troca é pedida e espera a que está em curso na aba (pedido de 13/12/2026: a troca manual
    /// é soberana, vale sempre e nada a desfaz).
    pub escolha_vista: Option<String>,
}

/// A recusa de uma conta desligada no rodapé (`uso::Linha::usavel`), dita a quem a escolheu (pedido de 05/12/2026:
/// "mesmo com a IA3 desligada ela estava sendo usada").
pub fn desligada(contas: &[Conta], c: &Conta) -> Recusa {
    Recusa::nova(
        "desligada",
        format!(
            "A {} está desligada no rodapé (Consumo de IA): nenhuma conversa a usa. Para usá-la, ligue a chavinha \
             dela; até lá, escolha uma conta ligada.",
            rotulo_em(contas, &c.order_key)
        ),
    )
}

/// `Err` com a recusa quando a chave escolhida nomeia uma conta desligada por inteiro (`uso::usavel`): nem o menu, nem
/// `--para=`, nem `KEEP_IA_ESCOLHA` a põem numa aba. Seguir a ordem e uma chave que não é conta passam: quem as resolve
/// escolhe só entre as ligadas, ou recusa adiante.
pub fn conferir_ligada(contas: &[Conta], chave: &str) -> Result<(), Recusa> {
    match contas::achar(contas, chave) {
        // O Gemini não recebe conversa do Claude nem do GPT: o programa dele abre na própria aba.
        Some(c) if c.engine == Motor::Gemini => Err(Recusa::nova(
            "outro-programa",
            "O Gemini só abre numa aba dele: use “Abrir o Gemini em outra aba”, no menu da aba.",
        )),
        Some(c) if chave != SEGUIR_ORDEM && !uso::usavel(c, None) => Err(desligada(contas, c)),
        _ => Ok(()),
    }
}

/// O nome de uma conta para quem lê: `IA·n`, a posição dela na lista do
/// rodapé "Consumo de IA" (a ordem efetiva, Claude e GPT juntos, contando de
/// 1). Pedido de 13/10/2026: nada de "principal" ou "reserva" para a pessoa;
/// as chaves (`claude:ana`) ficam só por dentro. `None` para a ordem de
/// prioridade e para uma chave de conta nenhuma.
pub fn nome_em(contas: &[Conta], chave: &str) -> Option<String> {
    if chave == SEGUIR_ORDEM {
        return None;
    }
    contas.iter().position(|c| c.e(chave)).map(|i| format!("IA·{}", i + 1))
}

/// `nome_em`, para uma mensagem: a ordem de prioridade se diz assim, e uma
/// chave de conta nenhuma, "uma conta que o Keep não tem".
pub fn rotulo_em(contas: &[Conta], chave: &str) -> String {
    if chave == SEGUIR_ORDEM {
        return "a ordem de prioridade".into();
    }
    nome_em(contas, chave).unwrap_or_else(|| "uma conta que o Keep não tem".into())
}

/// `rotulo_em` com as contas lidas agora.
pub fn rotulo(chave: &str) -> String {
    rotulo_em(&contas::listar(false), chave)
}

/// O mesmo, com o artigo: "a IA·2", "a ordem de prioridade".
pub fn com_artigo(contas: &[Conta], chave: &str) -> String {
    match nome_em(contas, chave) {
        Some(n) => format!("a {n}"),
        None => rotulo_em(contas, chave),
    }
}

// --------------------------------------------------------------- destino

/// Onde a aba vai rodar: a escolha dela, a conta e o ambiente da conta.
struct Destino {
    escolha: String,
    conta: Conta,
    ambiente: Vec<(String, String)>,
}

impl Destino {
    fn motor(&self) -> Motor {
        self.conta.engine
    }
}

/// As contas com folga de verdade (medidas há pouco, `uso::Folga::Tem`), as que não se sabem cheias e as acima do
/// teto da semanal, pela última medição.
fn folgas() -> (Vec<String>, Vec<String>, Vec<String>) {
    let (mut com_folga, mut livres, mut reservadas) = (Vec::new(), Vec::new(), Vec::new());
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
    for l in uso::em_cache() {
        if l.folga_para(t, false) == uso::Folga::Tem {
            com_folga.push(l.account.key.clone());
        }
        if l.disponivel_em(t) {
            livres.push(l.account.key.clone());
        }
        if l.reservada_em(t) {
            reservadas.push(l.account.key);
        }
    }
    (com_folga, livres, reservadas)
}

fn destino(p: &Pedido, contas: &[Conta]) -> Result<Destino, Recusa> {
    if p.para == SEGUIR_ORDEM {
        // Seguir a ordem só leva a aba a uma conta ligada no rodapé (`uso::Linha::usavel`).
        let ligada = |c: &&Conta| c.engine == Motor::Claude && uso::usavel(c, Some(false));
        if contas::gerente_externo() {
            // O kit troca a conta do login global: seguir a ordem é rodar nele.
            let conta = contas
                .iter()
                .filter(ligada)
                .find(|c| c.global())
                .or_else(|| contas.iter().find(ligada))
                .ok_or_else(|| Recusa::nova("sem-conta", "Não há conta do Claude ligada neste Mac."))?;
            return Ok(Destino { escolha: p.para.clone(), conta: conta.clone(), ambiente: Vec::new() });
        }
        if let Some(chave) = &p.conta {
            let c = contas::achar(contas, chave)
                .ok_or_else(|| Recusa::nova("sem-conta", "A conta que a ordem pedia não está mais no Keep."))?;
            let ambiente = contas::ambiente(c).map_err(|_| {
                Recusa::nova("sem-conta", format!("A conta {} não tem login em que uma aba rode.", rotulo_em(contas, chave)))
            })?;
            return Ok(Destino { escolha: p.para.clone(), conta: c.clone(), ambiente });
        }
        // Seguir a ordem fica no Claude: o GPT só quando a pessoa o escolhe
        // no menu da aba, nunca por conta própria. A primeira da fila com
        // folga; sem nenhuma, a que não se sabe cheia; e, com todas no limite,
        // a primeira que roda, para a aba não ficar sem IA (no limite, ela
        // espera ali). A acima do teto da semanal só quando não há outra: o
        // fim da semana dela fica com quem divide a conta.
        let (com_folga, livres, reservadas) = folgas();
        let candidatas: Vec<(&Conta, Vec<(String, String)>)> = contas
            .iter()
            .filter(ligada)
            .filter(|c| c.roda)
            .filter_map(|c| contas::ambiente(c).ok().map(|a| (c, a)))
            .collect();
        let escolhida = candidatas
            .iter()
            .find(|(c, _)| com_folga.contains(&c.key))
            .or_else(|| candidatas.iter().find(|(c, _)| livres.contains(&c.key)))
            .or_else(|| candidatas.iter().find(|(c, _)| !reservadas.contains(&c.key)))
            .or_else(|| candidatas.first());
        if let Some((c, ambiente)) = escolhida {
            return Ok(Destino { escolha: p.para.clone(), conta: (*c).clone(), ambiente: ambiente.clone() });
        }
        return Err(Recusa::nova(
            "sem-conta",
            "Não há conta do Claude ligada em que uma aba possa rodar: ligue uma no rodapé, ou entre noutra pelo +.",
        ));
    }
    let c = contas::achar(contas, &p.para)
        .ok_or_else(|| Recusa::nova("sem-conta", "Essa conta não está no Keep. Entre nela pelo + do rodapé."))?;
    match contas::ambiente(c) {
        Ok(ambiente) => Ok(Destino { escolha: p.para.clone(), conta: c.clone(), ambiente }),
        Err(Falta::PrecisaLogin { apelido, .. }) => {
            let email = c.email.clone().unwrap_or_default();
            let (ws_login, aba_login, abriu) =
                crate::login::abre_login_da_conta(&apelido, &email, &c.key, &p.ws, p.aba, &p.para).map_err(erro)?;
            let ia = rotulo_em(contas, &p.para);
            let nome = format!("Entrar na {ia}");
            let onde = if abriu {
                format!("Abri a aba “{nome}” neste workspace")
            } else {
                format!("O login dela já está aberto na aba “{nome}” (workspace {ws_login})")
            };
            let mut r = Recusa::nova(
                "precisa-login",
                format!(
                    "A conta {ia} ainda não tem o login próprio das abas (uma aprovação no navegador, uma vez só). \
                     {onde}: aprove lá e esta aba passa para a {ia} sozinha. A conversa desta aba não foi mexida."
                ),
            );
            r.extras.insert("ws_login".into(), json!(ws_login));
            r.extras.insert("aba_login".into(), json!(aba_login));
            Err(r)
        }
        Err(Falta::SemConta(_)) => Err(Recusa::nova("sem-conta", "Essa conta não está no Keep.")),
    }
}

// ------------------------------------------------------------- a aba

fn aba_viva(ws: &str, tab: u32) -> Result<(Retrato, daemon::Aba), Recusa> {
    let r = daemon::listar().map_err(|e| erro(format!("o Keep recusou: {e}")))?;
    let a = r.aba(ws, tab).cloned().ok_or_else(|| erro("A aba não existe mais."))?;
    Ok((r, a))
}

/// As linhas da tela (sem cor; sem cor nem esmaecido).
pub fn tela_de(ws: &str, tab: u32) -> (Vec<String>, Vec<String>) {
    daemon::tela_vt(ws, tab).map(|vt| tela::as_duas(&vt)).unwrap_or_default()
}

/// Digita `texto`; só aperta Enter se ele aparecer na tela. `true` se mandou.
pub fn digita(ws: &str, tab: u32, texto: &str, enter: bool) -> Result<bool, Recusa> {
    // Antes de qualquer coisa: o texto vai como TECLAS para o editor de linha do shell, e um caractere de controle
    // (^U apaga a linha, ^C a cancela, ^J executa) anula as aspas de quem montou o comando e deixa solto o resto
    // (um nome de pasta com `\x15` no meio já executou um segundo comando). Nenhum dado legítimo precisa deles.
    if let Some(c) = texto.chars().find(|c| c.is_control()) {
        return Err(erro(format!("o texto tem um caractere de controle (U+{:04X}); não o digito", c as u32)));
    }
    let (_, a) = aba_viva(ws, tab)?;
    let mut t = Teclado::liga(&a).map_err(erro)?;
    t.manda(texto.as_bytes()).map_err(erro)?;
    let m = linha::marca(texto);
    let visto = daemon::espera(Duration::from_secs(5), Duration::from_millis(150), || {
        daemon::tela(ws, tab).ok().filter(|tela| linha::chegou(tela, &m)).map(|_| ())
    });
    if visto.is_none() {
        return Ok(false);
    }
    if enter {
        t.manda(b"\r").map_err(erro)?;
        std::thread::sleep(Duration::from_millis(300));
    }
    Ok(true)
}

pub fn tecla(ws: &str, tab: u32, dados: &[u8]) -> Result<(), Recusa> {
    let (_, a) = aba_viva(ws, tab)?;
    let mut t = Teclado::liga(&a).map_err(erro)?;
    t.manda(dados).map_err(erro)?;
    std::thread::sleep(Duration::from_millis(300));
    Ok(())
}

/// A aba voltou ao shell (programa da frente) e o prompt parou de mudar?
struct ShellPronto {
    ws: String,
    tab: u32,
    anterior: Option<String>,
    estavel: u32,
}

impl ShellPronto {
    fn novo(ws: &str, tab: u32) -> ShellPronto {
        ShellPronto { ws: ws.into(), tab, anterior: None, estavel: 0 }
    }

    fn agora(&mut self) -> bool {
        let pronta = daemon::listar().ok().and_then(|r| r.aba(&self.ws, self.tab).cloned()).is_some_and(|a| {
            matches!(tela::programa(&a.info.command), Programa::Shell(_)) && !a.info.busy
        });
        if !pronta {
            self.estavel = 0;
            return false;
        }
        let t = daemon::tela(&self.ws, self.tab).ok();
        self.estavel = if t.is_some() && t == self.anterior { self.estavel + 1 } else { 0 };
        self.anterior = t;
        self.estavel >= 2
    }
}

fn espera_shell(ws: &str, tab: u32, segundos: u64) -> bool {
    let mut p = ShellPronto::novo(ws, tab);
    daemon::espera(Duration::from_secs(segundos), Duration::from_millis(250), || p.agora().then_some(())).is_some()
}

/// O programa da aba virou `agente`?
fn subiu(ws: &str, tab: u32, agente: &str, segundos: u64) -> bool {
    daemon::espera(Duration::from_secs(segundos), Duration::from_millis(250), || {
        daemon::listar()
            .ok()
            .and_then(|r| r.aba(ws, tab).cloned())
            .filter(|a| tela::programa(&a.info.command).agente() == Some(agente))
            .map(|_| ())
    })
    .is_some()
}

/// A situação da aba: a tela, e a sessão do Claude quando ela prova mais.
pub(crate) fn situacao(a: &daemon::Aba, prog: &Programa, sessao: Option<&SessaoClaude>) -> (Estado, String) {
    if let Programa::Shell(_) = prog {
        return if a.info.busy { (Estado::Ocupada, "o shell está rodando algo".into()) } else { (Estado::Livre, String::new()) };
    }
    let (linhas, limpas) = tela_de(&a.ws, a.info.id);
    let (mut est, mut detalhe) = tela::situacao(prog, &linhas, &limpas);
    if est == Estado::Livre {
        if let Some(s) = sessao {
            // "shell" é o turno encerrado com trabalho em segundo plano, que o rodapé conta (`trabalho`): não é turno.
            if s.status == "busy" {
                (est, detalhe) = (Estado::Ocupada, "trabalhando".into());
            } else if s.esperando() {
                (est, detalhe) = (Estado::Dialogo, "com uma pergunta aberta".into());
            }
        }
    }
    (est, detalhe)
}

// ------------------------------------------------------------ processos

/// Encerra um processo e o que ele deixou rodando.
fn mata(pids: &[u32]) {
    #[cfg(unix)]
    {
        for sinal in [libc::SIGTERM, libc::SIGKILL] {
            let vivos: Vec<u32> = pids.iter().copied().filter(|&p| processos::vivo(p)).collect();
            for p in &vivos {
                unsafe {
                    if libc::getpgid(*p as i32) == *p as i32 {
                        libc::killpg(*p as i32, sinal);
                    } else {
                        libc::kill(*p as i32, sinal);
                    }
                }
            }
            if vivos.is_empty() {
                break;
            }
            let _ = daemon::espera(Duration::from_secs(3), Duration::from_millis(100), || {
                vivos.iter().all(|&p| !processos::vivo(p)).then_some(())
            });
        }
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
        for &p in pids {
            let h = unsafe { OpenProcess(PROCESS_TERMINATE, 0, p) };
            if !h.is_null() {
                unsafe {
                    TerminateProcess(h, 1);
                    CloseHandle(h);
                }
            }
        }
    }
}

/// O ambiente de um comando auxiliar do Claude (`stop`, `attach`, `auth`):
/// sem as variáveis que o CLI herda de uma sessão (CLAUDECODE, CLAUDE_CODE_*).
pub fn ambiente_limpo(cmd: &mut std::process::Command) {
    for (n, _) in std::env::vars_os() {
        let n = n.to_string_lossy().into_owned();
        if n == "CLAUDECODE" || n.starts_with("CLAUDE_CODE_") || n == "CLAUDE_SECURESTORAGE_CONFIG_DIR" {
            cmd.env_remove(&n);
        }
    }
}

fn claude_bin() -> String {
    programas::claude().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| "claude".into())
}

fn codex_bin() -> String {
    programas::codex().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| "codex".into())
}

fn descreve_job(j: &SessaoClaude) -> String {
    let nome = j.nome.clone().unwrap_or_else(|| j.id.chars().take(8).collect());
    format!("{nome}, job {}", j.job.as_deref().unwrap_or("?"))
}

/// `claude stop <job>`, e os processos que o job deixou (o `stop` não para
/// os shells das tarefas dele).
fn encerra_job(j: &SessaoClaude) -> Result<(), Recusa> {
    let filhos = processos::descendentes(j.pid);
    let job = j.job.clone().unwrap_or_default();
    let mut cmd = std::process::Command::new(claude_bin());
    cmd.args(["stop", &job]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    ambiente_limpo(&mut cmd);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let _ = cmd.status().map_err(|e| erro(format!("Não consegui parar a conversa em segundo plano ({}): {e}", descreve_job(j))))?;
    let parou = daemon::espera(Duration::from_secs(15), Duration::from_millis(300), || {
        sessoes::job_vivo(&job).is_none().then_some(())
    });
    if parou.is_none() {
        return Err(erro(format!("A conversa em segundo plano ({}) não parou; nada foi trocado.", descreve_job(j))));
    }
    mata(&filhos);
    Ok(())
}

/// O `claude attach <job>` que a aba mostra, se for isso: a conversa (e a
/// conta) são do processo do job.
fn job_anexado(frente: u32) -> Option<SessaoClaude> {
    let argv = processos::argv(frente)?;
    let i = argv.iter().take(4).position(|a| a == "attach")?;
    sessoes::job_vivo(argv.get(i + 1)?)
}

// --------------------------------------------------------------- sair

/// Quanto o Claude tem para sair depois do sinal: o encerramento dele espera os ganchos de fim de sessão, com um
/// limite próprio de alguns segundos.
#[cfg(unix)]
const ESPERA_SAIDA: u64 = 20;

/// O Claude da frente da aba, pelo vínculo exato do keepd (o pid do processo da frente), com a sessão dele anotada:
/// é a ele que o sinal vai. O keepd antigo, sem o vínculo exato, não diz o processo certo; o `claude attach` só
/// desanexaria a conversa, que segue no job.
fn claude_da_frente(ws: &str, tab: u32) -> Option<SessaoClaude> {
    let r = daemon::listar().ok()?;
    let v = crate::vinculo::vincular(&r).get(&(ws.to_string(), tab)).copied().filter(|v| v.exato && v.frente != v.shell)?;
    if processos::argv(v.frente).is_some_and(|a| a.iter().take(4).any(|x| x == "attach")) {
        return None;
    }
    sessoes::sessao_claude(v.frente)
}

/// Sai do Claude da aba e espera o shell voltar. Antes, nada que pare trabalho: com trabalho em segundo plano (o que
/// o rodapé conta, os comandos que o Claude deixou rodando e as tarefas agendadas só da sessão), só sai com
/// `interromper`. No Unix, pelo SIGTERM ao processo do Claude da frente, o mesmo encerramento do `/exit` (grava a
/// conversa, devolve o terminal, imprime o `--resume`, mantém a worktree), sem nada digitado na caixa, sem pergunta de
/// saída e sem a conversa poder ir para segundo plano com outro id. O `/exit` digitado fica para o Windows, que não
/// tem o sinal, e para o keepd antigo, que não diz o processo da frente. Com rascunho de feedback na fila, recusa.
pub fn sai_do_claude(ws: &str, tab: u32, interromper: bool, sintaxe: linha::Sintaxe) -> Result<(), Recusa> {
    sai(ws, tab, interromper, sintaxe, false)
}

/// A saída do `sai_do_claude`; na troca de conta (`na_troca`), o rascunho de feedback na fila não a segura (pedido de
/// 10/12/2026: «descartar sem enviar nada à Anthropic, ou trocar sem perguntar; nunca enviar»): o sinal sai sem a
/// pergunta dele, e ele fica na fila, sem ir a lugar nenhum; no `/exit` digitado, o Esc o descarta. O Enter, que o
/// enviaria, nunca.
fn sai(ws: &str, tab: u32, interromper: bool, sintaxe: linha::Sintaxe, na_troca: bool) -> Result<(), Recusa> {
    let claude = claude_da_frente(ws, tab);
    if !interromper {
        let mut fundo = tela::segundo_plano_no_rodape(&tela_de(ws, tab).0);
        fundo.extend(claude.iter().flat_map(|s| sessoes::trabalho_de_fundo(s.pid)));
        if !fundo.is_empty() {
            return Err(Recusa::nova(
                "ocupada",
                format!("A conversa tem trabalho em segundo plano ({}), que para quando ela sai do Claude.", fundo.join(", ")),
            ));
        }
    }
    // Com rascunho de feedback na fila, o `/exit` pergunta por ele (enviar ou descartar), e fora da troca essa escolha
    // é da pessoa; o sinal sairia sem a pergunta.
    if !na_troca && claude.as_ref().is_some_and(|s| sessoes::rascunhos_de_feedback(&s.id, Some(s.pid)) > 0) {
        return Err(Recusa::nova(
            "rascunho-de-feedback",
            "A conversa tem rascunho de feedback na fila, e o Claude pergunta por ele ao sair. Envie ou descarte o rascunho pelo /feedback do Claude; nada saiu.",
        ));
    }
    // A aba pausada sai pelo pedido da pessoa (a troca, a hibernação): parado, o Claude não ouviria o sinal nem o /exit.
    crate::pausa::soltar(ws, tab);
    #[cfg(unix)]
    if let Some(s) = &claude {
        return sai_pelo_sinal(ws, tab, s);
    }
    sai_pelo_exit(ws, tab, interromper, sintaxe, na_troca)
}

/// O SIGTERM ao Claude `s`, e a espera do shell. Sem sair em `ESPERA_SAIDA`, o SIGKILL, só com o transcrito parado
/// (nada mais sendo gravado) e o processo ainda o mesmo.
#[cfg(unix)]
fn sai_pelo_sinal(ws: &str, tab: u32, s: &SessaoClaude) -> Result<(), Recusa> {
    let nasceu = processos::inicio_ms(s.pid);
    let o_mesmo = || nasceu.is_some() && processos::inicio_ms(s.pid) == nasceu;
    if o_mesmo() {
        unsafe { libc::kill(s.pid as i32, libc::SIGTERM) };
    }
    if espera_shell(ws, tab, ESPERA_SAIDA) {
        return Ok(());
    }
    if o_mesmo() && transcrito_parado(&s.id, Duration::from_secs(3)) {
        unsafe { libc::kill(s.pid as i32, libc::SIGKILL) };
        if espera_shell(ws, tab, 5) {
            return Ok(());
        }
    }
    Err(nao_saiu(ws, tab))
}

/// O transcrito da conversa `id` não mudou em `janela`. Sem transcrito, não há o que perder.
#[cfg(unix)]
fn transcrito_parado(id: &str, janela: Duration) -> bool {
    let estado = || sessoes::transcrito_claude(id).and_then(|t| std::fs::metadata(t).ok()).map(|m| (m.len(), m.modified().ok()));
    let antes = estado();
    std::thread::sleep(janela);
    estado() == antes
}

fn nao_saiu(ws: &str, tab: u32) -> Recusa {
    let linhas = tela_de(ws, tab).0;
    let fim: String = linhas.iter().filter(|l| !l.trim().is_empty()).rev().take(2).cloned().collect::<Vec<_>>().join(" ");
    Recusa::nova("tela-inesperada", format!("O Claude não saiu (ainda na tela: “{}”).", fim.chars().take(120).collect::<String>()))
}

/// O `/exit` que ficou na caixa (digitado sem o Enter pegar, como no Claude que ainda subia): sai pelo Backspace, para
/// o próximo Enter de quem estiver na aba não encerrar a conversa. O Esc fecharia só o menu, e dois seguidos abrem o
/// "voltar a uma mensagem" do Claude.
fn apaga_exit(ws: &str, tab: u32) {
    let caixa = tela_de(ws, tab).0.into_iter().rev().find_map(|l| {
        l.trim_start_matches([' ', '│']).strip_prefix('❯').map(|resto| resto.trim().to_string())
    });
    if caixa.as_deref() == Some("/exit") {
        let _ = tecla(ws, tab, &[0x7f; 5]);
    }
}

/// A saída pelo `/exit` digitado: responde as perguntas de saída (a worktree fica; com trabalho em segundo plano, sai
/// só com `interromper`; o rascunho de feedback na fila, na troca de conta, sai descartado pelo Esc), e a conversa que
/// foi para segundo plano em vez de sair é recusa.
fn sai_pelo_exit(ws: &str, tab: u32, interromper: bool, sintaxe: linha::Sintaxe, na_troca: bool) -> Result<(), Recusa> {
    // Um `/exit` por tentativa, e nenhum outro enquanto o último segue sem efeito na tela: repeti-lo não adianta.
    if tela::exit_sem_efeito(&tela_de(ws, tab).0) {
        return Err(Recusa::nova("exit-sem-efeito", "O último /exit da conversa ficou sem efeito, e o Keep não o repete; o Claude segue aberto."));
    }
    let ja_na_tela = tela::jobs_na_tela(&tela_de(ws, tab).0);
    if !digita(ws, tab, "/exit", true)? {
        apaga_exit(ws, tab);
        return Err(Recusa::nova("tela-inesperada", "O /exit não apareceu na caixa; nada foi feito."));
    }
    let mut pronto = ShellPronto::novo(ws, tab);
    let mut respondida = false;
    let mut worktree_respondida = false;
    let mut rascunho_descartado = false;
    let fim = std::time::Instant::now() + Duration::from_secs(20);
    while std::time::Instant::now() < fim {
        let linhas = tela_de(ws, tab).0;
        let novos: Vec<String> = tela::jobs_na_tela(&linhas).into_iter().filter(|j| !ja_na_tela.contains(j)).collect();
        if let Some(job) = novos.last() {
            // Alguém escolheu "Move to background": a conversa segue no job,
            // com outro id. Retomá-la aqui daria uma segunda cópia viva.
            if daemon::espera(Duration::from_secs(5), Duration::from_millis(250), || sessoes::job_vivo(job)).is_some() {
                let s = Subida { programa: claude_bin(), args: vec!["attach".into(), job.clone()], ..Default::default() };
                let _ = digita(ws, tab, &linha::linha(sintaxe, &s), true);
                return Err(Recusa::nova(
                    "segundo-plano",
                    format!("A conversa foi para segundo plano (job {job}) em vez de sair; voltei com ela para esta aba e nada foi trocado."),
                ));
            }
            return Err(Recusa::nova(
                "segundo-plano",
                format!("A conversa foi para segundo plano (job {job}) em vez de sair; nada foi trocado. Para voltar a ela: claude attach {job}"),
            ));
        }
        if pronto.agora() {
            return Ok(());
        }
        if let Some(manter) = tela::worktree_na_saida(&linhas) {
            if !worktree_respondida {
                tecla(ws, tab, manter.as_bytes())?;
                worktree_respondida = true;
            }
            continue;
        }
        if tela::rascunho_na_saida(&linhas) && na_troca {
            // O Esc descarta o rascunho e sai; o Enter abriria o envio.
            if !rascunho_descartado {
                tecla(ws, tab, b"\x1b")?;
                rascunho_descartado = true;
            }
        } else if tela::rascunho_na_saida(&linhas) {
            // O Enter abre o envio do rascunho e o Esc o descarta: fora da troca, nenhum dos dois cabe ao Keep.
            return Err(Recusa::nova(
                "rascunho-de-feedback",
                "O Claude parou na pergunta do rascunho de feedback na fila da conversa (o Enter revisa e envia; o Esc descarta e sai); o Keep não a responde.",
            ));
        }
        if let Some(p) = tela::pergunta_de_saida(&linhas) {
            if !respondida {
                let tarefas = if p.tarefas.is_empty() { "sem a lista".to_string() } else { p.tarefas.join(", ") };
                if interromper {
                    if let Some(sair) = &p.sair {
                        tecla(ws, tab, sair.as_bytes())?;
                        respondida = true;
                        continue;
                    }
                }
                tecla(ws, tab, p.ficar.as_deref().unwrap_or("\x1b").as_bytes())?;
                let _ = daemon::espera(Duration::from_secs(5), Duration::from_millis(250), || {
                    tela::pergunta_de_saida(&tela_de(ws, tab).0).is_none().then_some(())
                });
                return Err(Recusa::nova(
                    "ocupada",
                    format!("A conversa tem trabalho em segundo plano ({tarefas}), que para quando ela sai do Claude."),
                ));
            }
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    let r = nao_saiu(ws, tab);
    apaga_exit(ws, tab);
    Err(r)
}

// ---------------------------------------------------------------- subir

fn home_codex(contas: &[Conta], chave: Option<&str>) -> PathBuf {
    chave
        .and_then(|k| contas::achar(contas, k))
        .and_then(|c| c.codex_home().map(|(h, _)| h.clone()))
        .unwrap_or_else(caminhos::codex)
}

/// A linha que sobe a IA do destino.
fn subida(ws: &str, d: &Destino, ident: Option<&str>, copia: bool, parametros: &[String], contexto: Option<&Path>) -> Result<Subida, Recusa> {
    let mut args = Vec::new();
    let programa = match d.motor() {
        Motor::Claude => {
            // O Remote Control só pelo comando da pessoa: a conversa sobe e volta sem ele (`remote_control`).
            args.extend(remote_control::linha(parametros, remote_control::protegida(&d.conta)).map_err(erro)?);
            if let Some(id) = ident {
                remote_control::sem_ponte(id);
                args.push("--resume".into());
                args.push(id.into());
                if copia {
                    args.push("--fork-session".into());
                }
            }
            claude_bin()
        }
        Motor::Codex => {
            if let Some(id) = ident {
                args.push("resume".into());
                args.push(id.into());
            }
            args.extend(parametros.iter().cloned());
            codex_bin()
        }
        Motor::Gemini => return Err(Recusa::nova("outro-programa", "O Gemini só abre numa aba dele.")),
    };
    let mut definir = d.ambiente.clone();
    definir.push(("KEEP_IA_ESCOLHA".into(), d.escolha.clone()));
    // Workspace com pasta permitida: a IA sobe presa a ela (confinar.rs).
    let (programa, args) = crate::confinar::envolve(ws, programa, args);
    let (programa, args) = contexto::envolve(programa, args, contexto);
    Ok(Subida {
        programa,
        args,
        definir,
        tirar: ["CLAUDE_SECURESTORAGE_CONFIG_DIR", "CODEX_HOME", "KEEP_IA_ESCOLHA", "CLAUDE_KIT_CONTA"]
            .iter()
            .map(|s| s.to_string())
            .collect(),
        pasta: None,
    })
}

/// Onde subir a IA quando a pasta da aba sumiu (uma worktree apagada): a
/// pasta em que a conversa do Claude começou, se ainda existe, ou a casa.
/// Com a pasta da aba de pé, nenhuma — sobe onde a aba está.
fn pasta_de_partida(a: &daemon::Aba, conversa_claude: Option<&str>) -> Option<String> {
    let cwd = a.info.cwd.trim();
    if cwd.is_empty() || Path::new(cwd).is_dir() {
        return None;
    }
    conversa_claude
        .and_then(pasta_onde_comecou)
        .filter(|p| Path::new(p).is_dir())
        .or_else(|| Some(caminhos::casa().to_string_lossy().into_owned()))
}

/// A pasta da primeira fala da conversa `id` do Claude: é por ela que o
/// `--resume` acha o transcrito.
fn pasta_onde_comecou(id: &str) -> Option<String> {
    use std::io::{BufRead, BufReader, Read};
    let t = sessoes::transcritos_claude(id).into_iter().next()?;
    let f = std::fs::File::open(t).ok()?;
    BufReader::new(f.take(4 * 1024 * 1024)).lines().map_while(Result::ok).find_map(|l| {
        if !l.contains("\"cwd\"") {
            return None;
        }
        serde_json::from_str::<serde_json::Value>(&l).ok()?.get("cwd")?.as_str().map(str::to_string)
    })
}

/// A sintaxe do shell da aba: o da frente, senão o do vínculo.
pub fn sintaxe_da_aba(a: &daemon::Aba, vinculo_shell: Option<u32>) -> linha::Sintaxe {
    if let Programa::Shell(nome) = tela::programa(&a.info.command) {
        return linha::sintaxe(&nome);
    }
    vinculo_shell
        .and_then(processos::um)
        .map(|p| linha::sintaxe(&p.nome))
        .unwrap_or(if cfg!(windows) { linha::Sintaxe::PowerShell } else { linha::Sintaxe::Posix })
}

/// Sobe de novo o Codex na mesma conversa e conta: a troca tirou a tela de
/// um turno que segue rodando no daemon.
fn devolve_ao_codex(
    ws: &str,
    tab: u32,
    tid: &str,
    conta: Option<&Conta>,
    escolha: &str,
    parametros: &[String],
    sintaxe: linha::Sintaxe,
) -> bool {
    let Some(conta) = conta else { return false };
    let Ok(ambiente) = contas::ambiente(conta) else { return false };
    let d = Destino { escolha: escolha.into(), conta: conta.clone(), ambiente };
    let Ok(s) = subida(ws, &d, Some(tid), false, parametros, None) else { return false };
    matches!(digita(ws, tab, &linha::linha(sintaxe, &s), true), Ok(true)) && subiu(ws, tab, "codex", 10)
}

// ---------------------------------------------------------------- trocar

/// Claude → Claude com o Claude aberto: o armazém dele é regravado com o
/// acesso da conta nova (`quente.rs`); a conversa segue no mesmo processo.
fn troca_a_quente(p: &Pedido, r: &Retrato, contas: &[Conta]) -> Result<String, Recusa> {
    let v = crate::vinculo::vincular(r).get(&(p.ws.clone(), p.aba)).copied().ok_or_else(|| {
        Recusa::nova("tela-inesperada", "Não deu para saber que processo roda nesta aba; tente de novo em instantes.")
    })?;
    // `claude attach <job>`: a conta é a do processo do job.
    let pid = job_anexado(v.frente).map(|j| j.pid).unwrap_or(v.frente);
    match quente::trocar_processo(pid, v.shell, &p.ws, p.aba, &p.para, p.conta.as_deref(), contas, &p.por) {
        Ok(quente::Feito::Ja(conta)) => Ok(format!("a aba já está na {}", rotulo_em(contas, &conta))),
        Ok(quente::Feito::Trocou(conta)) => {
            let mut feito = format!("passou para a {} sem sair do Claude", rotulo_em(contas, &conta));
            if p.para == SEGUIR_ORDEM {
                feito.push_str(" (seguindo a ordem)");
            }
            Ok(feito)
        }
        // A conta sem login próprio: a aba do login dela, como na troca de
        // sempre (a troca acontece sozinha quando ele termina).
        Err(e) if e.motivo == "precisa-login" => Err(destino(p, contas).err().unwrap_or(e)),
        Err(e) => Err(e),
    }
}

/// Uma troca por aba de cada vez, entre todos os processos (e nenhuma pausa no meio dela: `keep_restauro::pausa`).
pub struct TravaDaAba(std::fs::File);

pub fn trava_da_aba(ws: &str, tab: u32) -> Result<TravaDaAba, Recusa> {
    use sha2::{Digest, Sha256};
    let nome: String = Sha256::digest(format!("{}|{ws}|{tab}", daemon::socket().display()).as_bytes())
        .iter()
        .take(12)
        .map(|b| format!("{b:02x}"))
        .collect();
    let dir = caminhos::estado();
    let _ = std::fs::create_dir_all(&dir);
    let f = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(format!("troca-{nome}.trava")))
        .map_err(|e| erro(e.to_string()))?;
    f.try_lock().map_err(|_| Recusa::nova("ocupada", "A conta desta aba já está sendo trocada."))?;
    Ok(TravaDaAba(f))
}

/// A trava da aba para a troca pedida: a que está em curso termina antes, e a pedida vem depois dela (até 2 min).
fn espera_a_trava(ws: &str, tab: u32) -> Result<TravaDaAba, Recusa> {
    let ate = std::time::Instant::now() + Duration::from_secs(120);
    loop {
        match trava_da_aba(ws, tab) {
            Err(r) if r.motivo == "ocupada" && std::time::Instant::now() < ate => std::thread::sleep(Duration::from_millis(300)),
            outro => return outro,
        }
    }
}

impl Drop for TravaDaAba {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

/// A troca inteira. `Ok` diz o que foi feito.
/// A conversa hibernada da aba `ws`#`aba` (`<restauro>/adormecidas.json`, deste keepd) passa a voltar na conta
/// `para`. `None` quando a aba não está hibernada.
fn escolha_da_hibernada(
    r: &daemon::Retrato, ws: &str, aba: u32, para: &str, contas: &[Conta],
) -> Result<Option<String>, Recusa> {
    let pasta = caminhos::restauro();
    let arquivo = pasta.join("adormecidas.json");
    let _trava = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(pasta.join(".adormecidas.lock"))
        .ok()
        .filter(|f| f.lock().is_ok());
    let Some(mut v) = std::fs::read(&arquivo).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) else {
        return Ok(None);
    };
    let k = &v["keepd"];
    let deste = k["pid"].as_u64() == Some(r.daemon.pid as u64)
        && (r.daemon.started_ms == 0 || k["inicio_ms"].as_u64() == Some(r.daemon.started_ms));
    if !deste {
        return Ok(None);
    }
    let Some(entrada) = v["abas"].as_array_mut().and_then(|l| {
        l.iter_mut().find(|e| e["workspace"].as_str() == Some(ws) && e["aba"].as_u64() == Some(aba as u64))
    }) else {
        return Ok(None);
    };
    let agente = entrada["ia"]["agente"].as_str().unwrap_or("claude").to_string();
    if agente != "claude" && !para.starts_with("gpt:") {
        return Err(Recusa::nova(
            "hibernada",
            "A conversa desta aba está hibernada: abra a aba para ela voltar e troque a IA depois.",
        ));
    }
    if para != SEGUIR_ORDEM && contas::achar(contas, para).is_none() {
        return Err(Recusa::nova("sem-conta", "A conta escolhida não está no Keep."));
    }
    entrada["ia"]["para"] = serde_json::Value::String(para.to_string());
    caminhos::grava_privado(&arquivo, &serde_json::to_vec_pretty(&v).map_err(|e| Recusa::nova("erro", e.to_string()))?)
        .map_err(|e| Recusa::nova("erro", format!("não gravei a escolha da aba hibernada: {e}")))?;
    let onde = if para == abas::SEGUIR_ORDEM { "seguindo a ordem".to_string() } else { format!("na {}", rotulo_em(contas, para)) };
    Ok(Some(format!("a aba está hibernada: a conversa volta {onde} quando a aba for aberta")))
}

pub fn trocar(p: &Pedido) -> Result<String, Recusa> {
    let mut rascunho: Option<PathBuf> = None;
    trocar_guardando(p, &mut rascunho).map_err(|mut r| {
        if let Some(arq) = rascunho {
            r.detalhe.push_str(&format!(" O texto que estava na caixa da aba está guardado em {}.", arq.display()));
        }
        r
    })
}

/// O texto digitado na caixa e não enviado, guardado em `<estado>/rascunhos` antes de a aba sair do Claude ou do Codex
/// (só o dono lê). `None` se não deu para gravar.
fn guarda_rascunho(ws: &str, tab: u32, texto: &str) -> Option<PathBuf> {
    let nome: String = ws.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
    let arq = caminhos::estado().join("rascunhos").join(format!("{}-{nome}-{tab}.txt", crate::contas::donos::agora_ms()));
    std::fs::create_dir_all(arq.parent()?).ok()?;
    caminhos::grava_privado(&arq, texto.as_bytes()).ok()?;
    Some(arq)
}

/// O texto sem os espaços nem as quebras, que a caixa redistribui.
fn compacto(t: &str) -> String {
    t.chars().filter(|c| !c.is_whitespace()).collect()
}

/// A caixa vazia depois de o rascunho dela ser guardado: o `/quit` do Codex e o `/exit` digitado do Claude iriam para
/// o fim do texto da pessoa, e o Enter o enviaria. Apaga com Backspace (o Ctrl+C sem texto pede a saída) o que ela
/// mostra a cada vez, também a última mensagem que o Esc tenha devolvido a ela, e no mínimo o rascunho.
fn esvazia_caixa(ws: &str, tab: u32, prog: &Programa, texto: &str) -> Result<(), Recusa> {
    let colunas = aba_viva(ws, tab)?.1.info.cols;
    let na_caixa = || {
        let (linhas, limpas) = tela_de(ws, tab);
        tela::texto_da_caixa(prog, &linhas, &limpas, colunas)
    };
    for _ in 0..3 {
        let n = na_caixa().map_or(0, |t| t.chars().count()).max(texto.chars().count());
        tecla(ws, tab, &vec![0x7f; n + 16])?;
        if daemon::espera(Duration::from_secs(3), Duration::from_millis(200), || na_caixa().is_none().then_some(())).is_some() {
            return Ok(());
        }
    }
    Err(Recusa::nova(
        "tela-inesperada",
        "O texto da caixa não saiu inteiro dela (parte pode ter saído); a IA da aba segue aberta, na mesma conta.",
    ))
}

/// Cola de volta na caixa da IA que subiu o rascunho guardado. Antes, espera a caixa vazia à vista (até 30 s), também
/// com a IA trabalhando (a que sobe com o contexto da conversa anterior começa por ele, e a caixa aceita texto durante
/// o turno, sem enviá-lo), e responde a pergunta de como retomar a conversa grande, que a esconde
/// (`confiar::responder_retomada`). A colagem que o Claude Code mostra como "[Pasted text #1 +N lines]" vai de novo, o
/// que a abre no texto (2.1.341: "paste again to expand"). Devolve se o texto ficou na caixa e se ficou idêntico, com as
/// mesmas quebras (sem a colagem delimitada ele vai numa linha só; o marcador da colagem não mostra o texto).
fn devolve_rascunho(ws: &str, tab: u32, agente: &str, texto: &str) -> (bool, bool) {
    let prog = if agente == "codex" { Programa::Codex } else { Programa::Claude };
    let Ok((_, a)) = aba_viva(ws, tab) else { return (false, false) };
    let colunas = a.info.cols;
    let na_caixa = || {
        let (linhas, limpas) = tela_de(ws, tab);
        tela::texto_da_caixa(&prog, &linhas, &limpas, colunas)
    };
    let livre = daemon::espera(Duration::from_secs(30), Duration::from_millis(300), || {
        if prog == Programa::Claude && crate::confiar::responder_retomada(ws, tab).is_some() {
            return None;
        }
        let (linhas, limpas) = tela_de(ws, tab);
        let vazia = tela::caixa(&prog, &linhas, &limpas, colunas).is_some_and(|t| t.is_empty());
        (vazia && tela::situacao(&prog, &linhas, &limpas).0 != Estado::Dialogo).then_some(())
    });
    if livre.is_none() {
        return (false, false);
    }
    let colagem = daemon::tela_vt(ws, tab).is_ok_and(|vt| vt.rfind("\x1b[?2004h") > vt.rfind("\x1b[?2004l"));
    // Sem a colagem delimitada, o Enter de cada quebra enviaria o texto: vai numa linha só.
    let dados = if colagem { format!("\x1b[200~{texto}\x1b[201~") } else { texto.replace(['\r', '\n'], " ") };
    let marcadores = |t: &str| t.matches("[Pasted text #").count() + t.matches("[Pasted Content ").count();
    for vez in 0..2 {
        if vez == 1 && !(prog == Programa::Claude && na_caixa().is_some_and(|t| marcadores(&t) > 0)) {
            break;
        }
        if tecla(ws, tab, dados.as_bytes()).is_err() {
            return (false, false);
        }
        // A primeira, até o texto aparecer; a segunda, até o marcador se abrir no texto.
        let _ = daemon::espera(Duration::from_secs(5), Duration::from_millis(200), || {
            na_caixa().filter(|t| vez == 0 || marcadores(t) == 0).map(|_| ())
        });
    }
    let quebras = |t: &str| t.matches('\n').count();
    match na_caixa() {
        Some(t) if compacto(&t) == compacto(texto) => (true, quebras(&t) == quebras(texto)),
        // A segunda colagem não abriu a primeira, e o texto ficou em dobro na caixa: ela esvazia, e ele fica só no
        // arquivo (enviado assim, iria duas vezes).
        Some(t) if marcadores(&t) > 1 => {
            let _ = esvazia_caixa(ws, tab, &prog, &t);
            (false, false)
        }
        Some(t) => (marcadores(&t) == 1, false),
        None => (false, false),
    }
}

fn trocar_guardando(p: &Pedido, guardado: &mut Option<PathBuf>) -> Result<String, Recusa> {
    if !abas::chave_valida(&p.para) {
        return Err(Recusa::nova("uso", format!("“{}” não é uma conta.", p.para)));
    }
    let contas = contas::listar(true);
    // A conta pedida (o menu, `--para=`, o login que a esperava) ou decidida (a sincronização) desligada no rodapé não
    // recebe a aba: a recusa vem antes de qualquer coisa nela, até da trava de outra troca em curso, e vale também na
    // hibernada e na troca a quente.
    for chave in std::iter::once(&p.para).chain(&p.conta) {
        conferir_ligada(&contas, chave)?;
    }
    let _trava = match p.escolha_vista {
        Some(_) => trava_da_aba(&p.ws, p.aba)?,
        None => espera_a_trava(&p.ws, p.aba)?,
    };
    let (r, a) = aba_viva(&p.ws, p.aba)?;
    if let Some(vista) = &p.escolha_vista {
        let agora = crate::abas::das_abas(&r, &contas).into_iter().find(|i| i.workspace == p.ws && i.aba == p.aba);
        if agora.is_some_and(|i| &i.conta != vista) {
            return Err(Recusa::nova("escolha-da-pessoa", "A IA desta aba foi escolhida de novo desde a rodada: vale a escolha."));
        }
    }
    let prog = tela::programa(&a.info.command);
    match &prog {
        Programa::Outro(nome) => {
            return Err(Recusa::nova("outro-programa", format!("Esta aba está rodando {nome}. Feche-o antes de escolher a IA.")));
        }
        Programa::Desconhecido => {
            return Err(Recusa::nova("tela-inesperada", "A aba ainda está abrindo; tente de novo em instantes."));
        }
        _ => {}
    }
    // De uma conta do Claude para outra com o Claude aberto: a quente, sem
    // sair dele e sem digitar nada na aba (pedido de 12/10/2026: "pra trocar
    // entre contas do claude não é pra colocar exit, é só trocar").
    let mut reabrir = p.reabrir;
    if !reabrir && prog == Programa::Claude && p.para.starts_with("claude:") {
        match troca_a_quente(p, &r, &contas) {
            // A conta não abre o Remote Control, e este Claude subiu podendo abri-lo: a conversa sai e volta com a trava.
            Err(e) if e.motivo == quente::REABRIR => reabrir = true,
            outro => return outro,
        }
    }
    // Aba hibernada: a conversa dela está guardada para voltar com `--resume`. Abrir o Claude aqui abriria uma
    // conversa nova e a aba perderia a dela (25/11/2026): só a escolha muda, e vale quando a conversa voltar.
    if matches!(prog, Programa::Shell(_)) {
        if let Some(feito) = escolha_da_hibernada(&r, &p.ws, p.aba, &p.para, &contas)? {
            return Ok(feito);
        }
    }
    let destino = destino(p, &contas)?;
    let agente_alvo = destino.motor().programa();
    let vinc = crate::vinculo::vincular(&r).get(&(p.ws.clone(), p.aba)).copied();
    let frente = vinc.map(|v| v.frente);
    let sintaxe = sintaxe_da_aba(&a, vinc.map(|v| v.shell));
    if prog.agente().is_some() && frente.is_none() {
        return Err(Recusa::nova(
            "tela-inesperada",
            "Não deu para saber que processo roda nesta aba; tente de novo em instantes.",
        ));
    }
    let anexo = if prog == Programa::Claude { frente.and_then(job_anexado) } else { None };
    let (escolha_agora, atual_agora) = match (prog.agente(), frente) {
        (Some(ag), Some(f)) => {
            let (e, at) = abas::conta_do_processo(anexo.as_ref().map(|j| j.pid).unwrap_or(f), ag, &contas);
            (Some(e), at)
        }
        _ => (None, None),
    };
    if !reabrir
        && prog.agente() == Some(agente_alvo)
        && escolha_agora.as_deref() == Some(destino.escolha.as_str())
        && atual_agora.as_deref() == Some(destino.conta.order_key.as_str())
    {
        return Ok(format!("a aba já está na {}", rotulo_em(&contas, &destino.conta.order_key)));
    }
    let sessao = if prog == Programa::Claude && anexo.is_none() { frente.and_then(sessoes::sessao_claude) } else { None };

    // A situação da tela.
    let (linhas, limpas) = tela_de(&p.ws, p.aba);
    let trabalho = if prog == Programa::Claude && anexo.is_none() { tela::segundo_plano_no_rodape(&linhas) } else { Vec::new() };
    let fundo_txt = if trabalho.is_empty() {
        String::new()
    } else {
        format!(" e tem trabalho em segundo plano ({}), que para quando ela sai do Claude", trabalho.join(", "))
    };
    let (mut est, mut detalhe) = situacao(&a, &prog, sessao.as_ref());
    // O texto digitado na caixa e não enviado (também durante o turno), lido da tela antes de qualquer tecla: o Esc
    // pode devolver à caixa a última mensagem, que já foi enviada. Uma pergunta aberta esconde a caixa. Só na troca
    // pedida (a sincronização espera).
    let rascunho: Option<String> = match prog.agente() {
        Some(_) if p.interromper && est != Estado::Dialogo => tela::texto_da_caixa(&prog, &linhas, &limpas, a.info.cols),
        _ => None,
    };
    // O texto da caixa sai com a IA: guardado antes de qualquer tecla.
    if let Some(texto) = &rascunho {
        *guardado = Some(guarda_rascunho(&p.ws, p.aba, texto).ok_or_else(|| {
            Recusa::nova("erro", "Não deu para guardar o texto digitado na caixa da aba; ela ficou como estava.")
        })?);
    }
    if p.cancelar_limite && tela::espera_limite(&linhas) {
        for _ in 0..2 {
            tecla(&p.ws, p.aba, b"\x1b")?;
            let _ = daemon::espera(Duration::from_secs(3), Duration::from_millis(200), || {
                (situacao(&a, &prog, None).0 == Estado::Livre).then_some(())
            });
            (est, detalhe) = situacao(&a, &prog, None);
            if !tela::espera_limite(&tela_de(&p.ws, p.aba).0) {
                break;
            }
        }
    }
    match est {
        Estado::Ocupada | Estado::Dialogo => {
            if !p.interromper {
                return Err(Recusa::nova("ocupada", format!("A aba está {detalhe}{fundo_txt}.")));
            }
            // UM Esc: dois abrem o rewind (Claude) / backtrack (Codex).
            tecla(&p.ws, p.aba, b"\x1b")?;
            let livre = daemon::espera(Duration::from_secs(15), Duration::from_millis(300), || {
                let a = aba_viva(&p.ws, p.aba).ok()?.1;
                let s = if prog == Programa::Claude { frente.and_then(sessoes::sessao_claude) } else { None };
                (situacao(&a, &prog, s.as_ref()).0 == Estado::Livre).then_some(())
            });
            // O Claude sai pelo sinal mesmo sem parar no Esc.
            if livre.is_none() && !(cfg!(unix) && prog == Programa::Claude) {
                return Err(Recusa::nova("ocupada", "A aba não parou depois do Esc; tente de novo."));
            }
        }
        // A sincronização espera: a pessoa pode estar escrevendo, e o que ela teclasse depois da saída iria ao shell. A
        // troca pedida sai com o texto guardado e o devolve à caixa (pedido de 10/12/2026: «tem que trocar e ponto
        // final», sem perder o que foi digitado).
        Estado::Digitado if !p.interromper => {
            return Err(Recusa::nova("tela-inesperada", "Há texto digitado na caixa da aba; apague-o antes de trocar."));
        }
        // O texto que o Keep não consegue ler da caixa não fica guardado: a saída o perderia (e o `/quit` ou o `/exit`
        // digitado iria para o fim dele, e o Enter o enviaria). O que a pessoa digitou não se perde.
        Estado::Digitado if rascunho.is_none() => {
            return Err(Recusa::nova(
                "tela-inesperada",
                "Há texto na caixa da aba que o Keep não conseguiu ler para guardar; envie-o ou apague-o antes de trocar.",
            ));
        }
        Estado::Digitado | Estado::Livre => {}
    }

    let chave_hist = historico::chave(&r, &p.ws, p.aba);
    let hist = historico::le(&chave_hist);
    let mut anterior_claude = hist.claude.clone();
    let mut por_conta = hist.codex_por_conta.clone();
    let mut origem: Option<Origem> = if matches!(prog, Programa::Shell(_)) { hist.ultima_conversa.clone() } else { None };
    let mut preparado: Option<(String, Option<PathBuf>)> = None;
    let cwd: PathBuf = frente
        .and_then(processos::cwd)
        .or_else(|| (!a.info.cwd.is_empty()).then(|| PathBuf::from(&a.info.cwd)))
        .unwrap_or_else(caminhos::casa);
    let pasta_contextos = caminhos::estado().join("contextos");
    let parametros_agora: Option<Vec<String>> = match (prog.agente(), frente) {
        (Some(ag), Some(f)) => crate::abas::parametros(ag, anexo.as_ref().map(|j| j.pid).unwrap_or(f)),
        _ => None,
    };
    // Os da IA que está na aba, antes dos guardados: estes são os da subida anterior.
    let do_mesmo = parametros_agora.clone().filter(|_| prog.agente() == Some(agente_alvo));
    let parametros = if reabrir {
        // A mesma conversa, com os parâmetros de agora.
        parametros_agora.clone().ok_or_else(|| Recusa::nova("tela-inesperada", "Não deu para ler como o Claude desta aba subiu; ela não foi reaberta."))?
    } else {
        do_mesmo.or_else(|| hist.parametros.get(agente_alvo).cloned()).unwrap_or_default()
    };
    // Sem como pôr o ajuste do Remote Control no Claude que sobe, a aba não sai do que roda nela.
    if destino.motor() == Motor::Claude {
        remote_control::linha(&parametros, remote_control::protegida(&destino.conta)).map_err(erro)?;
    }
    let homes_de = |motor: &str, conta: Option<&str>| -> Vec<PathBuf> {
        if motor == "claude" { vec![caminhos::claude()] } else { vec![home_codex(&contas, conta)] }
    };
    let prepara = |motor: &str, id: &str, conta: Option<&str>| -> Result<(String, Option<PathBuf>), Recusa> {
        contexto::criar(motor, id, conta.unwrap_or(""), &destino.escolha, &cwd, &pasta_contextos, &homes_de(motor, conta))
            .map(|arq| (id.to_string(), arq))
            .map_err(|e| {
                Recusa::nova(
                    "contexto-indisponivel",
                    format!("A conversa {id} está preservada, mas não deu para preparar o contexto dela para a troca: {e}. Escolha a conta anterior para retomá-la."),
                )
            })
    };

    // A conversa do Claude que esta aba vai retomar pode estar viva noutro
    // processo (segundo plano, ou aberta noutra aba): conferido ANTES de a
    // aba sair do que roda nela.
    let mut fundo: Option<SessaoClaude> = None;
    let mut copia_de: Option<u32> = None;
    if destino.motor() == Motor::Claude && prog != Programa::Claude {
        let alvo = anterior_claude.as_deref().map(sessoes::continuacao);
        let viva = alvo.as_deref().and_then(sessoes::sessao_viva).or_else(|| {
            if matches!(prog, Programa::Shell(_)) { tela::jobs_na_tela(&linhas).last().and_then(|j| sessoes::job_vivo(j)) } else { None }
        });
        match viva {
            Some(v) if v.tipo == "bg" && v.job.is_some() => {
                if !p.interromper {
                    return Err(Recusa::nova(
                        "ocupada",
                        format!("A conversa desta aba continua rodando em segundo plano ({}). Trocar a conta para esse processo, e com ele o trabalho em segundo plano da conversa.", descreve_job(&v)),
                    ));
                }
                anterior_claude = Some(v.id.clone());
                fundo = Some(v);
            }
            Some(v) if !p.interromper => {
                return Err(Recusa::nova(
                    "em-uso",
                    format!(
                        "A conversa desta aba está aberta em outro lugar (processo {}, em {}); feche-a lá antes de trocar.",
                        v.pid,
                        v.cwd.as_deref().unwrap_or("?")
                    ),
                ));
            }
            // Na troca pedida, esta aba retoma uma cópia dela (`--fork-session`: outro id, o histórico inteiro), e o
            // processo de lá segue com a dele, sem nada tirado de quem o usa (pedido de 10/12/2026).
            Some(v) => {
                anterior_claude = Some(v.id.clone());
                copia_de = Some(v.pid);
            }
            None => anterior_claude = alvo,
        }
    }

    let conta_agora = atual_agora.clone().or(escolha_agora.clone());
    // O trabalho em segundo plano que parou com a saída do Claude sem a pessoa mandar (`parar_fundo`).
    let mut parado: Vec<String> = Vec::new();
    match &prog {
        Programa::Claude if anexo.is_some() => {
            let j = anexo.clone().expect("conferido acima");
            if !p.interromper {
                return Err(Recusa::nova(
                    "ocupada",
                    format!("Esta aba mostra uma conversa que roda em segundo plano ({}). Trocar a conta para esse processo, e com ele o trabalho em segundo plano da conversa.", descreve_job(&j)),
                ));
            }
            if agente_alvo != "claude" {
                preparado = Some(prepara("claude", &j.id, conta_agora.as_deref())?);
            }
            encerra_job(&j)?;
            if !espera_shell(&p.ws, p.aba, 20) {
                return Err(Recusa::nova(
                    "tela-inesperada",
                    format!("A conversa em segundo plano parou, mas a aba não voltou ao shell. Ela está em disco: claude --resume {}", j.id),
                ));
            }
            anterior_claude = Some(j.id.clone());
            origem = Some(Origem { motor: "claude".into(), id: Some(j.id.clone()), conta: conta_agora.clone() });
        }
        Programa::Claude => {
            if !trabalho.is_empty() && !p.interromper && !p.parar_fundo {
                return Err(Recusa::nova(
                    "ocupada",
                    format!("A conversa tem trabalho em segundo plano ({}), que para quando ela sai do Claude.", trabalho.join(", ")),
                ));
            }
            let sid = sessao.as_ref().map(|s| s.id.clone()).or_else(|| frente.and_then(|f| abas::conversa_do_processo(f, "claude")));
            if agente_alvo != "claude" {
                if let Some(id) = &sid {
                    preparado = Some(prepara("claude", id, conta_agora.as_deref())?);
                }
            }
            if reabrir {
                // Sem saber a conversa, nada muda: reaberta, a aba perderia a dela.
                let id = sid.as_deref().filter(|id| sessoes::conversa_claude_existe(id)).ok_or_else(|| {
                    Recusa::nova("tela-inesperada", "Não deu para saber a conversa desta aba; ela não foi reaberta.")
                })?;
                remote_control::anotar_reabertura(id, frente.and_then(processos::inicio_ms).unwrap_or(u64::MAX));
            }
            if p.parar_fundo || p.interromper {
                parado = if trabalho.is_empty() { frente.map(sessoes::trabalho_de_fundo).unwrap_or_default() } else { trabalho.clone() };
            }
            // O sinal sai sem nada digitado; o `/exit` digitado precisa da caixa vazia.
            if let Some(texto) = rascunho.as_deref().filter(|_| !(cfg!(unix) && claude_da_frente(&p.ws, p.aba).is_some())) {
                esvazia_caixa(&p.ws, p.aba, &prog, texto)?;
            }
            sai(&p.ws, p.aba, p.interromper || p.parar_fundo, sintaxe, true)?;
            let na_tela = tela::id_na_tela(&tela_de(&p.ws, p.aba).0, "claude");
            anterior_claude = na_tela.or(sid);
            origem = Some(Origem { motor: "claude".into(), id: anterior_claude.clone(), conta: conta_agora.clone() });
        }
        Programa::Codex => {
            let tid_vivo = frente.and_then(|f| abas::conversa_do_processo(f, "codex"));
            let conta_codex = atual_agora.clone().filter(|c| c.starts_with("gpt:"));
            let home = home_codex(&contas, conta_codex.as_deref());
            if let Some(tid) = &tid_vivo {
                // O turno roda no daemon do Codex, e a tela já deu como livre
                // um Codex trabalhando: com a conversa conhecida, quem responde
                // é o daemon.
                match codex_daemon::turno(&home, tid) {
                    Some(codex_daemon::Turno::Ativo | codex_daemon::Turno::Pergunta) if !p.interromper => {
                        return Err(Recusa::nova("ocupada", "A aba está trabalhando (o Codex está num turno)."));
                    }
                    Some(codex_daemon::Turno::Ativo | codex_daemon::Turno::Pergunta) => {
                        if codex_daemon::interromper(&home, tid) != Some(true) {
                            return Err(Recusa::nova("ocupada", "O turno do Codex não parou depois de interrompido; tente de novo."));
                        }
                    }
                    _ => {}
                }
                if agente_alvo != "codex" {
                    preparado = Some(prepara("codex", tid, conta_codex.as_deref())?);
                }
            }
            if let Some(texto) = &rascunho {
                esvazia_caixa(&p.ws, p.aba, &prog, texto)?;
            }
            if !digita(&p.ws, p.aba, "/quit", true)? {
                return Err(Recusa::nova("tela-inesperada", "O /quit não apareceu na caixa; nada foi feito."));
            }
            if !espera_shell(&p.ws, p.aba, 20) {
                return Err(Recusa::nova("tela-inesperada", "O Codex não saiu."));
            }
            let na_tela = tela::id_na_tela(&tela_de(&p.ws, p.aba).0, "codex");
            let tid = tid_vivo.clone().or(na_tela.clone());
            // O /quit fecha só a tela: um turno em andamento segue no daemon,
            // sem ninguém vendo. Sem a troca confirmada, a aba volta para ele.
            let candidatos: Vec<String> = [na_tela.clone(), tid_vivo.clone()].into_iter().flatten().collect();
            let rodando = candidatos.iter().find(|t| {
                matches!(codex_daemon::turno(&home, t), Some(codex_daemon::Turno::Ativo | codex_daemon::Turno::Pergunta))
            });
            if let Some(t) = rodando {
                let conta_obj = conta_codex.as_deref().and_then(|k| contas::achar(&contas, k));
                let params = parametros_agora.clone().unwrap_or_default();
                let esc = escolha_agora.clone().unwrap_or_else(|| "gpt:principal".into());
                if !p.interromper && devolve_ao_codex(&p.ws, p.aba, t, conta_obj, &esc, &params, sintaxe) {
                    return Err(Recusa::nova(
                        "ocupada",
                        "A aba está trabalhando: o Codex seguia num turno depois do /quit, e a aba voltou para ele, na mesma conversa.",
                    ));
                }
                if codex_daemon::interromper(&home, t) != Some(true) {
                    devolve_ao_codex(&p.ws, p.aba, t, conta_obj, &esc, &params, sintaxe);
                    return Err(Recusa::nova(
                        "ocupada",
                        format!("O turno do Codex (conversa {t}) não parou depois de interrompido; a aba voltou para ele."),
                    ));
                }
            }
            if let (Some(t), Some(c)) = (&tid, &conta_codex) {
                por_conta.insert(c.clone(), t.clone());
            }
            origem = Some(Origem { motor: "codex".into(), id: tid, conta: conta_codex });
        }
        _ => {}
    }
    if let Some(j) = &fundo {
        // Só agora: se a aba não tivesse saído, a conversa seguiria onde estava.
        encerra_job(j)?;
    }
    historico::anota(&chave_hist, |e| {
        e.claude = anterior_claude.clone();
        e.codex_por_conta = por_conta.clone();
        e.ultima_conversa = origem.clone();
        if let (Some(ag), Some(params)) = (prog.agente(), &parametros_agora) {
            e.parametros.insert(ag.into(), params.clone());
        }
    });

    // Claude → Claude (outra conta): a MESMA conversa. Entre motores, uma
    // conversa nova, com o contexto da anterior.
    let home_destino = destino.conta.codex_home().map(|(h, _)| h.clone()).unwrap_or_else(caminhos::codex);
    let mut ident: Option<String> = match destino.motor() {
        Motor::Claude => anterior_claude.clone(),
        Motor::Codex => destino.conta.chaves().iter().find_map(|k| por_conta.get(k).cloned()),
        Motor::Gemini => None,
    };
    ident = ident.filter(|id| match destino.motor() {
        Motor::Claude => sessoes::conversa_claude_existe(id),
        Motor::Codex => sessoes::conversa_codex_existe(&home_destino, id),
        Motor::Gemini => false,
    });
    let (_, a) = aba_viva(&p.ws, p.aba)?;
    let sintaxe = sintaxe_da_aba(&a, None);
    let precisa_contexto = origem
        .as_ref()
        .is_some_and(|o| o.id.is_some() && (o.motor != agente_alvo || o.id != ident));
    let mut contexto_arq: Option<PathBuf> = None;
    if precisa_contexto {
        let o = origem.clone().expect("conferido acima");
        let id = o.id.clone().expect("conferido acima");
        contexto_arq = match &preparado {
            Some((pid, arq)) if *pid == id => arq.clone(),
            _ => prepara(&o.motor, &id, o.conta.as_deref())?.1,
        };
        if contexto_arq.is_some() && o.motor != agente_alvo {
            // Retomar a conversa antiga do destino recarregaria o histórico
            // inteiro dela além do resumo: a troca de motor começa leve.
            ident = None;
        }
    }
    let copia = copia_de.filter(|_| destino.motor() == Motor::Claude && ident.is_some() && ident == anterior_claude);
    let mut s = subida(&p.ws, &destino, ident.as_deref(), copia.is_some(), &parametros, contexto_arq.as_deref())?;
    s.pasta = pasta_de_partida(&a, anterior_claude.as_deref())
        .or_else(|| (destino.motor() == Motor::Claude).then(|| caminhos::fora_da_casa(&a.info.cwd)).flatten());
    // O Claude sobe no armazém da aba (só o acesso da conta): a próxima troca
    // de conta nele é a quente. Sem como prepará-lo, sobe como antes.
    let mut sem_passar: Option<String> = None;
    if destino.motor() == Motor::Claude {
        if let Some(v) = vinc {
            if let Ok(pr) = quente::preparar(&p.ws, v.shell, Some(&destino.escolha), Some(&destino.conta), &p.por) {
                s.definir.retain(|(n, _)| n != quente::VAR);
                s.definir.insert(0, (quente::VAR.into(), pr.pasta.to_string_lossy().into_owned()));
                // A conversa volta na conta da aba sem a pergunta do Claude Code de copiá-la para ela.
                if let Some(id) = ident.as_deref() {
                    sem_passar = match dono_da_conversa::passar(id, &pr.pasta) {
                        Ok(dono_da_conversa::Passagem::Fica) => Some("ela é de uma conta que o Keep não tem".into()),
                        Err(e) => Some(e),
                        Ok(_) => None,
                    };
                }
            }
        }
    }
    let texto = linha::linha(sintaxe, &s);
    if !digita(&p.ws, p.aba, &texto, true)? {
        return Err(Recusa::nova("tela-inesperada", "O comando não apareceu inteiro na aba; nada foi executado."));
    }
    if !subiu(&p.ws, p.aba, agente_alvo, 20) {
        return Err(Recusa::nova(
            "inicio-falhou",
            "A IA escolhida não iniciou nesta aba. O histórico e o contexto da tarefa continuam salvos; escolha novamente a conta para retomar.",
        ));
    }
    // A pergunta de confiança na pasta (a casa, que o Claude Code nunca grava como confiável): o app só a responde
    // numa aba desenhada, e a da sincronização pode estar fora da tela (pedido de 09/12/2026). E a de como retomar a
    // conversa grande, que vem ao subir (com a trava desta troca).
    if let (Motor::Claude, Some(v)) = (destino.motor(), vinc) {
        crate::confiar::responder_uma(v.shell, None, true);
    }
    if let (false, Some(id)) = (parado.is_empty(), ident.as_deref()) {
        let arq = fundo_parado(id);
        let _ = arq.parent().map(std::fs::create_dir_all);
        let _ = caminhos::grava_privado(&arq, parado.join(", ").as_bytes());
    }
    historico::anota(&chave_hist, |e| {
        e.conta = Some(destino.escolha.clone());
        e.contexto = contexto_arq.as_ref().map(|c| c.display().to_string());
        e.ultima_conversa = None;
    });
    // O rascunho de volta à caixa; o arquivo fica só se ele não voltou.
    let rascunho_voltou = rascunho.as_deref().map(|t| devolve_rascunho(&p.ws, p.aba, agente_alvo, t));
    if rascunho_voltou == Some((true, true)) {
        if let Some(arq) = guardado.take() {
            let _ = std::fs::remove_file(arq);
        }
    }
    let mut feito = format!(
        "{} {}",
        match (&ident, copia) {
            (Some(_), Some(_)) => "retomou uma cópia da conversa na",
            (Some(_), None) => "retomou a conversa na",
            (None, _) => "abriu conversa nova na",
        },
        rotulo_em(&contas, &destino.conta.order_key)
    );
    if destino.escolha == SEGUIR_ORDEM {
        feito.push_str(" (seguindo a ordem)");
    }
    if contexto_arq.is_some() {
        feito.push_str(" com o contexto da tarefa anterior");
    }
    if let Some(porque) = sem_passar {
        feito.push_str(&format!("; a conversa não passou para esta conta ({porque}), e o Claude pergunta se a copia"));
    }
    if !parado.is_empty() {
        feito.push_str(&format!("; o trabalho em segundo plano dela ({}) parou na saída do Claude", parado.join(", ")));
    }
    if let Some(pid) = copia {
        feito.push_str(&format!("; a original segue aberta no processo {pid}"));
    }
    match (rascunho_voltou, guardado.take()) {
        (Some((true, true)), _) => feito.push_str("; o texto que estava na caixa voltou para ela"),
        (Some((true, false)), Some(arq)) => feito.push_str(&format!(
            "; o texto que estava na caixa voltou para ela, e o original está guardado em {}",
            arq.display()
        )),
        (Some((false, _)), Some(arq)) => {
            feito.push_str(&format!("; o texto que estava na caixa não voltou para ela e está guardado em {}", arq.display()))
        }
        _ => {}
    }
    Ok(feito)
}

/// De onde veio um `keep ia trocar`, para o registro da escolha da aba: o comando e a aba de onde ele foi chamado (a IA
/// de uma aba, uma aba geral); fora de uma aba, o app diz `--por=menu` (o menu da aba) ou `--por=cabecalho` (a seta do
/// cabeçalho do workspace), e sem isso vale o programa que o chamou. De dentro de uma aba o `--por` não vale: em
/// 05/12/2026 a aba geral de um workspace passava `--por=menu` e as trocas dela ficavam registradas como do menu.
fn origem_do_comando(por: Option<&str>) -> String {
    let aba = daemon::listar().ok().and_then(|r| {
        let shell = quente::shell_da_aba(std::process::id(), Some(&r));
        crate::vinculo::vincular(&r).into_iter().find(|(_, v)| v.shell == shell).map(|((ws, aba), _)| format!("{ws}#{aba}"))
    });
    match (aba, por) {
        (Some(aba), _) => format!("keep ia trocar, da aba {aba}"),
        (None, Some("menu")) => "menu da aba".into(),
        (None, Some("cabecalho")) => "seta do cabeçalho do workspace".into(),
        (None, _) => match contas::mudancas::pai() {
            Some(pai) => format!("keep ia trocar, chamado por {pai}"),
            None => "keep ia trocar".into(),
        },
    }
}

/// `keep ia trocar --ws=<W> --aba=<N> --para=<chave> [--interromper] [--por=menu|cabecalho]`. A troca pedida (o
/// rodapé, o menu, a linha de comando) interrompe sempre, com ou sem `--interromper` (pedido de 10/12/2026: «se eu
/// quiser trocar, tem que trocar e ponto final»): o turno, a pergunta aberta e o trabalho em segundo plano param, e o
/// `keep continuar` diz à conversa o que parou. Só a sincronização espera a aba ficar livre.
pub fn cli(a: &crate::cli::Args) -> i32 {
    let (Some(ws), Some(aba), Some(para)) = (a.opcao("ws"), a.opcao("aba").and_then(|n| n.parse().ok()), a.opcao("para")) else {
        return crate::cli::uso_errado("keep ia trocar --ws=<W> --aba=<N> --para=<chave> [--interromper] [--por=menu|cabecalho]");
    };
    let p = Pedido {
        ws: ws.into(),
        aba,
        para: para.into(),
        interromper: true,
        por: origem_do_comando(a.opcao("por")),
        ..Default::default()
    };
    match trocar(&p) {
        Ok(feito) => crate::cli::responde(json!({ "ok": true, "feito": feito })),
        Err(r) => crate::cli::responde(r.json()),
    }
}

#[cfg(all(test, unix))]
mod ponta_a_ponta {
    //! Um daemon do próprio teste, com a IA falsa (`examples/ia_falsa.rs`)
    //! no lugar do Claude e do Codex: a troca de verdade, digitada na aba.

    use super::*;
    use crate::contas::testes::{casa, perfis};

    fn falsa() -> Option<PathBuf> {
        let exe = std::env::current_exe().ok()?;
        let p = exe.parent()?.parent()?.join("examples").join("ia_falsa");
        p.is_file().then_some(p)
    }

    fn daemon(dir: &Path) -> PathBuf {
        let sock = dir.join("k.sock");
        let server = std::sync::Arc::new(keepd::Server::bind(&sock).expect("bind"));
        let run = std::sync::Arc::clone(&server);
        std::thread::spawn(move || {
            let _ = run.run();
        });
        std::mem::forget(server);
        sock
    }

    /// A tela mostra `texto` (a tela quebra as linhas compridas: os espaços
    /// e as quebras não contam).
    fn tela_tem(ws: &str, tab: u32, texto: &str) -> bool {
        let sem = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
        let alvo = sem(texto);
        daemon::espera(Duration::from_secs(15), Duration::from_millis(100), || {
            daemon::tela(ws, tab).ok().filter(|t| sem(t).contains(&alvo)).map(|_| ())
        })
        .is_some()
    }

    fn ia_da_aba(tab: u32) -> abas::IaAba {
        let (_, ia) = abas::ler().expect("a lista");
        ia.into_iter().find(|i| i.workspace == "T" && i.aba == tab).expect("a aba com IA")
    }

    #[test]
    fn a_troca_leva_a_conversa_de_conta_em_conta_e_de_motor() {
        let Some(falsa) = falsa() else {
            eprintln!("sem a IA falsa (cargo build -p keep-ia --examples): pulado");
            return;
        };
        let keep = falsa.parent().unwrap().parent().unwrap().join("keep");
        assert!(keep.is_file(), "compile o launcher: cargo build -p keep -p keep-ia --examples --bins");
        let c = casa("troca");
        perfis(&[("G", "u-1", "ana@x.com"), ("F", "u-2", "bia@y.com")]);
        c.global("G", "r");
        let _fixa = c.fixa("k-2", Some(("F", "r")), Some(("bia", "bia@y.com", "u-2")));
        c.codex(&c.raiz.join(".codex"), "ana@x.com", "acct-1");
        let bin = c.raiz.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        for nome in ["claude", "codex"] {
            std::fs::copy(&falsa, bin.join(nome)).unwrap();
        }
        let sock = daemon(&c.raiz);
        let shell_antes = std::env::var_os("SHELL");
        // SAFETY: a casa (e a trava) está de pé.
        unsafe {
            std::env::set_var("KEEP_IA_CLAUDE_BIN", bin.join("claude"));
            std::env::set_var("KEEP_IA_CODEX_BIN", bin.join("codex"));
            std::env::set_var("KEEP_IA_KEEP_BIN", &keep);
            std::env::set_var("KEEP_SOCKET", &sock);
            std::env::set_var("SHELL", "/bin/sh");
            std::env::set_var("PS1", "$ ");
        }
        let _ = contas::listar(true); // os donos ficam em cache
        let tab = daemon::nova_aba("T", Some(&c.raiz.to_string_lossy()), 160, 40).unwrap();
        assert!(tela_tem("T", tab, "$"), "o prompt do shell");

        // A pessoa sobe o Claude à mão, com os parâmetros dela, sem o armazém
        // da aba (como as abas de antes da troca a quente): o login global. O
        // menu dele engole o Enter de cada comando (como o Claude que ainda
        // subia): o `/exit` digitado ficaria na caixa, e a troca sai pelo sinal.
        let mao = format!("FALSA_MENU_ENGOLE=1 {} --effort max", bin.join("claude").display());
        assert!(digita("T", tab, &mao, true).unwrap());
        assert!(tela_tem("T", tab, "FALSO claude"));
        assert!(tela_tem("T", tab, "fixa= home="), "sem armazém de aba");
        let antes = ia_da_aba(tab);
        assert_eq!((antes.conta.as_str(), antes.atual.as_deref()), ("claude:ordem", Some("claude:ana")));
        let _id = antes.conversa.clone().expect("a conversa da sessão anotada");

        let p = |para: &str, interromper: bool| Pedido { ws: "T".into(), aba: tab, para: para.into(), interromper, ..Default::default() };
        // No login global, a troca individual é recusada — e o Claude aberto
        // nunca sai: nada é digitado na aba (pedido de 12/10/2026).
        for interromper in [false, true] {
            let recusa = trocar(&p("claude:bia", interromper)).unwrap_err();
            assert_eq!(recusa.motivo, "claude-global", "{recusa:?}");
            assert!(!daemon::tela("T", tab).unwrap_or_default().contains("/exit"), "digitou /exit");
            assert_eq!(ia_da_aba(tab).atual.as_deref(), Some("claude:ana"));
        }

        // Um comando em segundo plano, que a saída pararia (a sessão ociosa e o
        // rodapé limpo, como no 2.1.337): recusa, sem nada digitado.
        assert!(digita("T", tab, "/tarefa", true).unwrap());
        tecla("T", tab, b"\r").unwrap();
        assert!(tela_tem("T", tab, "Comando em segundo plano"));
        let tarefas: Vec<u32> = processos::descendentes(antes.pid)
            .into_iter()
            .filter(|&p| processos::argv(p).is_some_and(|a| a.iter().any(|x| x.contains("shell-snapshots"))))
            .collect();
        assert_eq!(tarefas.len(), 1, "a tarefa do Claude falso");
        let recusa = trocar(&p("gpt:principal", false)).unwrap_err();
        assert_eq!(recusa.motivo, "ocupada", "{recusa:?}");
        assert!(recusa.detalhe.contains("1 comando rodando"), "{recusa:?}");
        assert!(!daemon::tela("T", tab).unwrap_or_default().contains("/exit"), "digitou /exit");

        // Trabalhando: só com a pessoa dizendo que pode interromper.
        assert!(digita("T", tab, "/trabalhar", true).unwrap());
        tecla("T", tab, b"\r").unwrap();
        assert!(tela_tem("T", tab, "esc to interrupt"));
        assert_eq!(trocar(&p("gpt:principal", false)).unwrap_err().motivo, "ocupada");

        // Claude → Codex: conversa nova, com o contexto da anterior. A pessoa
        // mandou interromper: o Claude sai pelo sinal mesmo com o comando em
        // segundo plano, que para com ele.
        let feito = trocar(&p("gpt:principal", true)).unwrap();
        assert_eq!(
            feito,
            "abriu conversa nova na IA·3 com o contexto da tarefa anterior; o trabalho em segundo plano dela (1 comando rodando) parou na saída do Claude"
        );
        assert!(!daemon::tela("T", tab).unwrap_or_default().contains("/exit"), "digitou /exit");
        let parou = daemon::espera(Duration::from_secs(5), Duration::from_millis(100), || {
            tarefas.iter().all(|&p| !processos::vivo(p)).then_some(())
        });
        assert!(parou.is_some(), "a tarefa parou com o Claude");
        assert!(tela_tem("T", tab, "FALSO codex"));
        assert!(tela_tem("T", tab, contexto::PROMPT_TROCA.trim_end()));
        let codex = ia_da_aba(tab);
        assert_eq!((codex.agente.as_str(), codex.conta.as_str(), codex.atual.as_deref()), ("codex", "gpt:principal", Some("gpt:principal")));

        // Codex → seguir a ordem: volta ao Claude da frente da fila, mesmo
        // com o GPT no topo dela (o GPT nunca entra sozinho) — e sobe no
        // armazém da aba, só com o acesso da conta. Para a pessoa, cada conta
        // é a posição dela na lista: GPT IA·1, ana IA·2, bia IA·3.
        std::fs::write(c.raiz.join(".claude/contas/.ordem"), "gpt:principal\nclaude:ana\nclaude:bia\n").unwrap();
        let feito = trocar(&p("claude:ordem", false)).unwrap();
        assert_eq!(feito, "abriu conversa nova na IA·2 (seguindo a ordem) com o contexto da tarefa anterior");
        let abas_dir = caminhos::abas().to_string_lossy().into_owned();
        assert!(tela_tem("T", tab, &format!("escolha=claude:ordem fixa={abas_dir}/")), "{}", daemon::tela("T", tab).unwrap_or_default());
        assert!(tela_tem("T", tab, "conta=G"), "o Claude lê o acesso da Ana no armazém da aba");
        assert_eq!(trocar(&p("claude:ordem", false)).unwrap(), "a aba já está na IA·2");
        let claude = ia_da_aba(tab);
        assert_eq!((claude.conta.as_str(), claude.atual.as_deref()), ("claude:ordem", Some("claude:ana")));

        // Claude → Claude noutra conta, com o Claude aberto: a quente. O mesmo
        // processo (a mesma conversa) passa a falar pela Bia; nada é digitado.
        let tela_antes = daemon::tela("T", tab).unwrap_or_default();
        assert_eq!(trocar(&p("claude:bia", false)).unwrap(), "passou para a IA·3 sem sair do Claude");
        assert_eq!(daemon::tela("T", tab).unwrap_or_default(), tela_antes, "a troca a quente digitou na aba");
        let bia = ia_da_aba(tab);
        assert_eq!((bia.pid, bia.conta.as_str(), bia.atual.as_deref()), (claude.pid, "claude:bia", Some("claude:bia")));
        assert!(digita("T", tab, "um", true).unwrap());
        assert!(tela_tem("T", tab, "Feito: um, conta=F"), "{}", daemon::tela("T", tab).unwrap_or_default());
        assert_eq!(trocar(&p("claude:bia", false)).unwrap(), "a aba já está na IA·3");
        // Sem medição, a Ana não é destino: a aba aberta fica na Bia. Medida com folga, a ordem a leva para a Ana.
        assert_eq!(trocar(&p("claude:ordem", false)).unwrap(), "passou para a IA·3 sem sair do Claude (seguindo a ordem)");
        assert_eq!(ia_da_aba(tab).atual.as_deref(), Some("claude:bia"));
        let lista = contas::listar(false);
        crate::uso::testes::semanal(contas::achar(&lista, "claude:ana").unwrap(), 10.0);
        assert_eq!(trocar(&p("claude:ordem", false)).unwrap(), "passou para a IA·2 sem sair do Claude (seguindo a ordem)");
        assert!(digita("T", tab, "dois", true).unwrap());
        assert!(tela_tem("T", tab, "Feito: dois, conta=G"));
        assert_eq!(ia_da_aba(tab).pid, claude.pid, "o mesmo Claude");

        // Seguir a ordem sozinho: a conta da aba chega ao limite (semanal a
        // 100%) e a sincronização a leva para a próxima disponível da fila —
        // a quente, sem digitar nada, mesmo com a aba trabalhando.
        let _uso = crate::uso::testes::servidor(|p| match p.token.as_str() {
            "G" => (200, vec![], r#"{"five_hour":{"utilization":10},"seven_day":{"utilization":100}}"#.into()),
            _ => (200, vec![], r#"{"five_hour":{"utilization":1},"seven_day":{"utilization":2}}"#.into()),
        });
        let _ = crate::uso::medir(false, Some("claude:ana"));
        assert!(digita("T", tab, "/trabalhar", true).unwrap());
        assert!(tela_tem("T", tab, "esc to interrupt"));
        let tela_antes = daemon::tela("T", tab).unwrap_or_default();
        let r = crate::sincronizar::rodada();
        assert_eq!(r["alvo"], "claude:bia", "{r}");
        assert_eq!(r["alteradas"].as_array().map(Vec::len), Some(1), "{r}");
        assert_eq!(r["alteradas"][0]["feito"], "passou para a IA·3 sem sair do Claude (seguindo a ordem)", "{r}");
        assert_eq!(daemon::tela("T", tab).unwrap_or_default(), tela_antes, "a rodada digitou na aba");
        let seguindo = ia_da_aba(tab);
        assert_eq!(
            (seguindo.pid, seguindo.conta.as_str(), seguindo.atual.as_deref()),
            (claude.pid, "claude:ordem", Some("claude:bia"))
        );
        let r = crate::sincronizar::rodada();
        assert_eq!(r["alteradas"].as_array().map(Vec::len), Some(0), "{r}");

        // A renovação espalha o acesso novo do dono da Bia pelo armazém da aba.
        tecla("T", tab, b"\x1b").unwrap();
        let k2 = c.fixa("k-2", Some(("F2", "r2")), None);
        assert!(k2.ends_with("k-2"));
        let r = crate::renovar::rodada(false);
        assert_eq!(r.abas.atualizadas, 1, "{r:?}");
        assert!(digita("T", tab, "tres", true).unwrap());
        assert!(tela_tem("T", tab, "Feito: tres, conta=F2"), "{}", daemon::tela("T", tab).unwrap_or_default());
        assert_eq!(ia_da_aba(tab).pid, claude.pid, "sempre o mesmo Claude");

        // SAFETY: a casa (e a trava) está de pé.
        unsafe {
            match shell_antes {
                Some(s) => std::env::set_var("SHELL", s),
                None => std::env::remove_var("SHELL"),
            }
            std::env::remove_var("PS1");
        }
    }

    /// A conversa do Claude 2.1.339 tem dono (pedido de 08/12/2026: a aba trocada de conta parava em "This session
    /// belongs to another account" até alguém responder). Sem conversa gravada, a troca é a quente; com ela, o Claude sai
    /// e volta na mesma conversa, já passada para a conta nova, sem a pergunta; trabalhando, a aba espera ficar livre. A
    /// sincronização leva sozinha a aba que segue a ordem, e ela responde na conta nova. Sem o Keep, a pergunta aparece.
    /// E como a geral da Clinica em 09/12/2026: parada no limite com um shell em segundo plano, a aba sai sozinha (o
    /// shell para, e a aba geral sabe), e a pergunta de confiança na pasta de cada retomada é respondida.
    #[test]
    fn a_conversa_muda_de_conta_sem_a_pergunta_do_claude() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};
        let Some(falsa) = falsa() else {
            eprintln!("sem a IA falsa (cargo build -p keep-ia --examples): pulado");
            return;
        };
        let keep = falsa.parent().unwrap().parent().unwrap().join("keep");
        assert!(keep.is_file(), "compile o launcher: cargo build -p keep -p keep-ia --examples --bins");
        let c = casa("dono");
        perfis(&[("G", "u-1", "ana@x.com"), ("F", "u-2", "bia@y.com")]);
        c.global("G", "r");
        let _fixa = c.fixa("k-2", Some(("F", "r")), Some(("bia", "bia@y.com", "u-2")));
        c.ordem(&["claude:ana", "claude:bia"]);
        let bin = c.raiz.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::copy(&falsa, bin.join("claude")).unwrap();
        let sock = daemon(&c.raiz);
        let shell_antes = std::env::var_os("SHELL");
        // SAFETY: a casa (e a trava) está de pé.
        unsafe {
            std::env::set_var("KEEP_IA_CLAUDE_BIN", bin.join("claude"));
            std::env::set_var("KEEP_IA_KEEP_BIN", &keep);
            std::env::set_var("KEEP_SOCKET", &sock);
            std::env::set_var("SHELL", "/bin/sh");
            std::env::set_var("PS1", "$ ");
            std::env::set_var("FALSA_DONO", "1");
            std::env::set_var("FALSA_CONFIANCA", "1");
        }
        let ana_cheia = Arc::new(AtomicBool::new(false));
        let cheia = Arc::clone(&ana_cheia);
        let _uso = crate::uso::testes::servidor(move |p| match p.token.as_str() {
            "G" if cheia.load(Ordering::SeqCst) => (200, vec![], r#"{"five_hour":{"utilization":10},"seven_day":{"utilization":100}}"#.into()),
            _ => (200, vec![], r#"{"five_hour":{"utilization":1},"seven_day":{"utilization":2}}"#.into()),
        });
        let _ = contas::listar(true); // os donos ficam em cache
        let _ = crate::uso::medir(false, None);
        let tab = daemon::nova_aba("T", Some(&c.raiz.to_string_lossy()), 160, 40).unwrap();
        assert!(tela_tem("T", tab, "$"), "o prompt do shell");
        let p = |para: &str| Pedido { ws: "T".into(), aba: tab, para: para.into(), ..Default::default() };
        let tela = || daemon::tela("T", tab).unwrap_or_default();
        let pergunta = "belongs to another account";

        assert_eq!(trocar(&p("claude:ana")).unwrap(), "abriu conversa nova na IA·1");
        assert!(tela_tem("T", tab, "conta=G"), "{}", tela());
        // Nenhum pedido ainda, nenhum dono: a quente, como antes, e a conversa nasce na Bia.
        assert_eq!(trocar(&p("claude:bia")).unwrap(), "passou para a IA·2 sem sair do Claude");
        assert!(digita("T", tab, "um", true).unwrap());
        assert!(tela_tem("T", tab, "Feito: um, conta=F"), "{}", tela());
        let antes = ia_da_aba(tab);
        let id = antes.conversa.clone().expect("a conversa da sessão anotada");
        assert_eq!(dono_da_conversa::dono(&id).map(|d| d.conta).as_deref(), Some("u-2"));

        // Com a conversa da Bia, a Ana a recebe reaberta: o Claude sai pelo sinal e volta nela, já da Ana, sem pergunta.
        assert_eq!(trocar(&p("claude:ana")).unwrap(), "retomou a conversa na IA·1");
        assert!(tela_tem("T", tab, &format!("id={id} conta=G")), "{}", tela());
        let depois = ia_da_aba(tab);
        assert_ne!(depois.pid, antes.pid, "reaberta");
        assert_eq!(depois.conversa.as_deref(), Some(id.as_str()), "a mesma conversa, não uma cópia");
        assert_eq!(dono_da_conversa::dono(&id).map(|d| (d.conta, d.organizacao)), Some(("u-1".into(), "org-u-1".into())));
        assert!(digita("T", tab, "dois", true).unwrap());
        assert!(tela_tem("T", tab, "Feito: dois, conta=G"), "{}", tela());
        assert!(!tela().contains(pergunta), "{}", tela());

        // Trabalhando, a aba não troca a quente (o pedido em curso pararia) nem é interrompida: espera ficar livre.
        assert!(digita("T", tab, "/trabalhar", true).unwrap());
        assert!(tela_tem("T", tab, "esc to interrupt"));
        let tela_antes = tela();
        assert_eq!(trocar(&p("claude:bia")).unwrap_err().motivo, "ocupada");
        assert_eq!(tela(), tela_antes, "a troca digitou na aba");
        tecla("T", tab, b"\x1b").unwrap();
        assert!(tela_tem("T", tab, "Interrompido"));

        // Sozinha: a aba segue a ordem, a Ana chega ao limite com um shell em segundo plano na conversa (a sessão diz
        // "shell", que a troca lia como turno em curso), e a sincronização a leva para a Bia; ela responde lá.
        assert_eq!(trocar(&p("claude:ordem")).unwrap(), "passou para a IA·1 sem sair do Claude (seguindo a ordem)");
        ana_cheia.store(true, Ordering::SeqCst);
        let _ = crate::uso::medir(false, Some("claude:ana"));
        assert!(digita("T", tab, "/limite - You've hit your weekly limit, resets Dec 14 at 2am", true).unwrap());
        assert!(tela_tem("T", tab, "You've hit your weekly limit"));
        assert!(digita("T", tab, "/fundo", true).unwrap());
        assert!(tela_tem("T", tab, "1 shell · ↓ to manage"), "{}", tela());
        let r = crate::sincronizar::rodada();
        assert_eq!(r["alteradas"].as_array().map(Vec::len), Some(1), "{r}");
        assert_eq!(
            r["alteradas"][0]["feito"],
            "retomou a conversa na IA·2 (seguindo a ordem); o trabalho em segundo plano dela (1 shell) parou na saída do Claude",
            "{r}"
        );
        assert!(tela_tem("T", tab, &format!("id={id} conta=F")), "{}", tela());
        let eventos = std::fs::read_to_string(crate::caminhos::restauro().join(crate::geral::EVENTOS)).unwrap_or_default();
        assert!(eventos.contains("bateu o limite e retomou a conversa na IA·2 (seguindo a ordem); o trabalho em segundo plano"), "{eventos}");
        // E a própria conversa sabe pelo "continue" do `keep continuar`.
        assert_eq!(std::fs::read_to_string(fundo_parado(&id)).ok().as_deref(), Some("1 shell"));
        assert!(digita("T", tab, "tres", true).unwrap());
        assert!(tela_tem("T", tab, "Feito: tres, conta=F"), "{}", tela());
        assert!(!tela().contains(pergunta), "{}", tela());
        let seguindo = ia_da_aba(tab);
        assert_eq!((seguindo.conta.as_str(), seguindo.atual.as_deref()), ("claude:ordem", Some("claude:bia")));
        assert_eq!(dono_da_conversa::dono(&id).map(|d| d.conta).as_deref(), Some("u-2"));

        // Sem o Keep, a mesma conversa retomada noutra conta (o login global, da Ana) para na pergunta do Claude.
        assert!(digita("T", tab, "/exit", true).unwrap());
        assert!(tela_tem("T", tab, &format!("claude --resume {id}")), "{}", tela());
        let mao = format!("FALSA_CONFIANCA=0 env -u CLAUDE_SECURESTORAGE_CONFIG_DIR {} --resume {id}", bin.join("claude").display());
        assert!(digita("T", tab, &mao, true).unwrap());
        assert!(tela_tem("T", tab, "This session belongs to another account"), "{}", tela());
        tecla("T", tab, b"\x1b").unwrap();

        // SAFETY: a casa (e a trava) está de pé.
        unsafe {
            match shell_antes {
                Some(s) => std::env::set_var("SHELL", s),
                None => std::env::remove_var("SHELL"),
            }
            std::env::remove_var("PS1");
            std::env::remove_var("FALSA_DONO");
            std::env::remove_var("FALSA_CONFIANCA");
        }
    }

    /// A aba parada na pergunta de confiança sem ninguém para responder (o `keep nova` só digita a linha; três abas
    /// ficaram assim em 10/12/2026): a rodada do `keep continuar` responde nas pastas da pessoa, mesmo com o que o
    /// Claude Code executa ao abrir, e nunca na baixada.
    #[test]
    fn a_aba_parada_na_pergunta_de_confianca_e_respondida_na_rodada() {
        let Some(falsa) = falsa() else {
            eprintln!("sem a IA falsa (cargo build -p keep-ia --examples): pulado");
            return;
        };
        let c = casa("confia");
        let bin = c.raiz.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::copy(&falsa, bin.join("claude")).unwrap();
        let sock = daemon(&c.raiz);
        let shell_antes = std::env::var_os("SHELL");
        // SAFETY: a casa (e a trava) está de pé.
        unsafe {
            std::env::set_var("KEEP_SOCKET", &sock);
            std::env::set_var("SHELL", "/bin/sh");
            std::env::set_var("PS1", "$ ");
            std::env::set_var("FALSA_CONFIANCA", "1");
        }
        let abre = |pasta: &Path| {
            std::fs::create_dir_all(pasta).unwrap();
            std::fs::write(pasta.join(".mcp.json"), "{}").unwrap();
            let tab = daemon::nova_aba("T", Some(&pasta.to_string_lossy()), 160, 40).unwrap();
            assert!(tela_tem("T", tab, "$"), "o prompt do shell");
            let linha = format!("{} --resume 00000000-0000-4000-8000-00000000000{tab}", bin.join("claude").display());
            assert!(digita("T", tab, &linha, true).unwrap());
            assert!(tela_tem("T", tab, "Yes, I trust this folder"), "{}", daemon::tela("T", tab).unwrap_or_default());
            tab
        };
        let projeto = abre(&c.raiz.join("Projetos").join("app"));
        let baixada = abre(&c.raiz.join("Downloads").join("app"));
        assert_eq!(crate::confiar::responder_paradas(), vec![("T".to_string(), projeto)]);
        assert!(tela_tem("T", projeto, "FALSO"), "{}", daemon::tela("T", projeto).unwrap_or_default());
        let fica = daemon::tela("T", baixada).unwrap_or_default();
        assert!(fica.contains("Yes, I trust this folder"), "a baixada fica para a pessoa: {fica}");

        // SAFETY: a casa (e a trava) está de pé.
        unsafe {
            match shell_antes {
                Some(s) => std::env::set_var("SHELL", s),
                None => std::env::remove_var("SHELL"),
            }
            std::env::remove_var("PS1");
            std::env::remove_var("FALSA_CONFIANCA");
        }
    }

    /// A aba parada na pergunta de como retomar a conversa grande (uma aba ficou nela em 10/12/2026, depois de
    /// mudar de conta): a rodada do `keep continuar` confirma o resumo, que o Claude recomenda; a aba em que alguém
    /// moveu o ponteiro fica com quem o moveu.
    #[test]
    fn a_aba_parada_na_pergunta_da_retomada_segue_pelo_resumo() {
        let Some(falsa) = falsa() else {
            eprintln!("sem a IA falsa (cargo build -p keep-ia --examples): pulado");
            return;
        };
        let c = casa("retomada");
        let bin = c.raiz.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::copy(&falsa, bin.join("claude")).unwrap();
        let sock = daemon(&c.raiz);
        let shell_antes = std::env::var_os("SHELL");
        // SAFETY: a casa (e a trava) está de pé.
        unsafe {
            std::env::set_var("KEEP_SOCKET", &sock);
            std::env::set_var("SHELL", "/bin/sh");
            std::env::set_var("PS1", "$ ");
            std::env::set_var("FALSA_RETOMADA", "1");
        }
        let abre = || {
            let tab = daemon::nova_aba("T", Some(&c.raiz.to_string_lossy()), 160, 40).unwrap();
            assert!(tela_tem("T", tab, "$"), "o prompt do shell");
            let linha = format!("{} --resume 00000000-0000-4000-8000-00000000000{tab}", bin.join("claude").display());
            assert!(digita("T", tab, &linha, true).unwrap());
            assert!(tela_tem("T", tab, "Resume from summary"), "{}", daemon::tela("T", tab).unwrap_or_default());
            tab
        };
        let parada = abre();
        let mexida = abre();
        tecla("T", mexida, b"\x1b[B").unwrap();
        assert!(tela_tem("T", mexida, "❯ 2. Resume full session"), "{}", daemon::tela("T", mexida).unwrap_or_default());
        assert_eq!(crate::confiar::responder_retomadas(), vec![("T".to_string(), parada, "pelo resumo")]);
        assert!(tela_tem("T", parada, "Retomada pelo resumo"), "{}", daemon::tela("T", parada).unwrap_or_default());
        let fica = daemon::tela("T", mexida).unwrap_or_default();
        assert!(fica.contains("❯ 2. Resume full session"), "a mexida fica com quem mexeu: {fica}");

        // SAFETY: a casa (e a trava) está de pé.
        unsafe {
            match shell_antes {
                Some(s) => std::env::set_var("SHELL", s),
                None => std::env::remove_var("SHELL"),
            }
            std::env::remove_var("PS1");
            std::env::remove_var("FALSA_RETOMADA");
        }
    }

    /// A casa dos testes da conta esgotada: a Ana (o login global) e a Bia, nessa ordem, a semanal da Ana em 100%
    /// quando `cheia`, o Claude falso com dono da conversa e sem a pergunta de confiança, e uma aba no shell.
    struct Esgotada {
        c: crate::contas::testes::Casa,
        keep: PathBuf,
        tab: u32,
        cheia: std::sync::Arc<std::sync::atomic::AtomicBool>,
        _uso: std::sync::Arc<std::sync::Mutex<Vec<crate::uso::testes::Pedido>>>,
        _fixa: PathBuf,
        shell_antes: Option<std::ffi::OsString>,
    }

    fn esgotada(nome: &str) -> Option<Esgotada> {
        use std::sync::atomic::{AtomicBool, Ordering};
        let Some(falsa) = falsa() else {
            eprintln!("sem a IA falsa (cargo build -p keep-ia --examples): pulado");
            return None;
        };
        let keep = falsa.parent().unwrap().parent().unwrap().join("keep");
        assert!(keep.is_file(), "compile o launcher: cargo build -p keep -p keep-ia --examples --bins");
        let c = casa(nome);
        perfis(&[("G", "u-1", "ana@x.com"), ("F", "u-2", "bia@y.com")]);
        c.global("G", "r");
        let _fixa = c.fixa("k-2", Some(("F", "r")), Some(("bia", "bia@y.com", "u-2")));
        c.ordem(&["claude:ana", "claude:bia"]);
        let bin = c.raiz.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::copy(&falsa, bin.join("claude")).unwrap();
        let sock = daemon(&c.raiz);
        let shell_antes = std::env::var_os("SHELL");
        // SAFETY: a casa (e a trava) está de pé.
        unsafe {
            std::env::set_var("KEEP_IA_CLAUDE_BIN", bin.join("claude"));
            std::env::set_var("KEEP_IA_KEEP_BIN", &keep);
            std::env::set_var("KEEP_SOCKET", &sock);
            std::env::set_var("SHELL", "/bin/sh");
            std::env::set_var("PS1", "$ ");
            std::env::set_var("FALSA_DONO", "1");
            std::env::set_var("FALSA_CONFIANCA", "1");
        }
        let cheia = std::sync::Arc::new(AtomicBool::new(false));
        let da_ana = std::sync::Arc::clone(&cheia);
        let _uso = crate::uso::testes::servidor(move |p| match p.token.as_str() {
            "G" if da_ana.load(Ordering::SeqCst) => (200, vec![], r#"{"five_hour":{"utilization":10},"seven_day":{"utilization":100}}"#.into()),
            _ => (200, vec![], r#"{"five_hour":{"utilization":1},"seven_day":{"utilization":2}}"#.into()),
        });
        let _ = contas::listar(true); // os donos ficam em cache
        let _ = crate::uso::medir(false, None);
        let tab = daemon::nova_aba("T", Some(&c.raiz.to_string_lossy()), 260, 40).unwrap(); // larga: a IA falsa não quebra a linha da caixa
        assert!(tela_tem("T", tab, "$"), "o prompt do shell");
        Some(Esgotada { c, keep, tab, cheia, _uso, _fixa, shell_antes })
    }

    impl Esgotada {
        fn tela(&self) -> String {
            daemon::tela("T", self.tab).unwrap_or_default()
        }

        /// A Ana chega ao fim da semanal, pela leitura.
        fn esgota_a_ana(&self) {
            self.cheia.store(true, std::sync::atomic::Ordering::SeqCst);
            let _ = crate::uso::medir(false, Some("claude:ana"));
        }
    }

    impl Drop for Esgotada {
        fn drop(&mut self) {
            // SAFETY: a casa (e a trava) está de pé até o fim deste valor.
            unsafe {
                match self.shell_antes.take() {
                    Some(s) => std::env::set_var("SHELL", s),
                    None => std::env::remove_var("SHELL"),
                }
                std::env::remove_var("PS1");
                std::env::remove_var("FALSA_DONO");
                std::env::remove_var("FALSA_CONFIANCA");
            }
        }
    }

    /// A decisão de 10/12/2026 («retomar pelo resumo perde detalhes»): a conversa grande volta inteira quando cabe com
    /// folga na janela de contexto do modelo (a statusLine da aba diz a janela) e a conta da aba tem cota; numa janela
    /// de 200 mil, ou com a conta sem cota, pelo resumo.
    #[test]
    fn a_conversa_grande_volta_inteira_quando_cabe_e_a_conta_tem_cota() {
        let Some(falsa) = falsa() else {
            eprintln!("sem a IA falsa (cargo build -p keep-ia --examples): pulado");
            return;
        };
        let c = casa("retomada-inteira");
        perfis(&[("G", "u-1", "ana@x.com")]);
        c.global("G", "r");
        let bin = c.raiz.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::copy(&falsa, bin.join("claude")).unwrap();
        let sock = daemon(&c.raiz);
        let status = c.raiz.join("status");
        std::fs::create_dir_all(&status).unwrap();
        let shell_antes = std::env::var_os("SHELL");
        // SAFETY: a casa (e a trava) está de pé.
        unsafe {
            std::env::set_var("KEEP_SOCKET", &sock);
            std::env::set_var("SHELL", "/bin/sh");
            std::env::set_var("PS1", "$ ");
            std::env::set_var("FALSA_RETOMADA", "1");
            std::env::set_var("KEEP_STATUS_DIR", &status);
        }
        let lista = contas::listar(true);
        let ana = contas::achar(&lista, "claude:ana").expect("a Ana").clone();
        crate::uso::testes::semanal(&ana, 10.0);
        // A conversa de 360,2 mil tokens, retomada numa aba cujo Claude tinha a janela de contexto `janela` na conversa
        // `de` (a própria, sem ela).
        let abre_de = |janela: u64, de: Option<&str>| {
            let tab = daemon::nova_aba("T", Some(&c.raiz.to_string_lossy()), 160, 40).unwrap();
            assert!(tela_tem("T", tab, "$"), "o prompt do shell");
            let shell = daemon::listar().unwrap().aba("T", tab).unwrap().info.shell_pid;
            let conversa = format!("00000000-0000-4000-8000-00000000000{tab}");
            let linha = json!({ "session_id": de.unwrap_or(&conversa), "context_window": { "context_window_size": janela } });
            std::fs::write(status.join(format!("{shell}.json")), linha.to_string()).unwrap();
            let comando = format!("{} --resume {conversa}", bin.join("claude").display());
            assert!(digita("T", tab, &comando, true).unwrap());
            assert!(tela_tem("T", tab, "Resume from summary"), "{}", daemon::tela("T", tab).unwrap_or_default());
            tab
        };
        let abre = |janela: u64| abre_de(janela, None);
        let longa = abre(1_000_000);
        let curta = abre(200_000);
        // A janela grande era de outra conversa, que rodou antes no mesmo shell: não vale, e fica a padrão.
        let alheia = abre_de(1_000_000, Some("00000000-0000-4000-8000-0000000000ff"));
        let mut feitas = crate::confiar::responder_retomadas();
        feitas.sort();
        assert_eq!(
            feitas,
            vec![("T".to_string(), longa, "inteira"), ("T".to_string(), curta, "pelo resumo"), ("T".to_string(), alheia, "pelo resumo")]
        );
        assert!(tela_tem("T", longa, "Retomada inteira"), "{}", daemon::tela("T", longa).unwrap_or_default());
        assert!(tela_tem("T", curta, "Retomada pelo resumo"), "{}", daemon::tela("T", curta).unwrap_or_default());
        // A conta sem cota (a semanal no fim): a que cabe também volta pelo resumo.
        crate::uso::testes::semanal(&ana, 100.0);
        let sem_cota = abre(1_000_000);
        assert_eq!(crate::confiar::responder_retomadas(), vec![("T".to_string(), sem_cota, "pelo resumo")]);
        assert!(tela_tem("T", sem_cota, "Retomada pelo resumo"), "{}", daemon::tela("T", sem_cota).unwrap_or_default());

        // SAFETY: a casa (e a trava) está de pé.
        unsafe {
            match shell_antes {
                Some(s) => std::env::set_var("SHELL", s),
                None => std::env::remove_var("SHELL"),
            }
            std::env::remove_var("PS1");
            std::env::remove_var("FALSA_RETOMADA");
            std::env::remove_var("KEEP_STATUS_DIR");
        }
    }

    /// A pergunta de 12/12/2026 ("Resume this conversation?", sem resumo; uma aba ficou nela até a aba geral responder):
    /// a rodada confirma o "Resume" quando a conta tem cota para reler a conversa, com o que a pergunta diz que isso
    /// gasta da janela de 5 h; sem essa cota, a pergunta espera como estava, e a conversa nunca recomeça. O vigia que a
    /// troca, a restauração e o acordar chamam ao subir o Claude responde ela também, depois da confiança na pasta.
    #[test]
    fn a_pergunta_nova_da_retomada_retoma_a_conversa_e_nunca_recomeca() {
        let Some(falsa) = falsa() else {
            eprintln!("sem a IA falsa (cargo build -p keep-ia --examples): pulado");
            return;
        };
        let c = casa("retomada-nova");
        perfis(&[("G", "u-1", "ana@x.com")]);
        c.global("G", "r");
        let bin = c.raiz.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::copy(&falsa, bin.join("claude")).unwrap();
        let sock = daemon(&c.raiz);
        let shell_antes = std::env::var_os("SHELL");
        // SAFETY: a casa (e a trava) está de pé.
        unsafe {
            std::env::set_var("KEEP_SOCKET", &sock);
            std::env::set_var("SHELL", "/bin/sh");
            std::env::set_var("PS1", "$ ");
            std::env::set_var("FALSA_RETOMADA", "nova");
        }
        let lista = contas::listar(true);
        let ana = contas::achar(&lista, "claude:ana").expect("a Ana").clone();
        crate::uso::testes::medida(&ana, 10.0, 10.0);
        let abre = |pasta: &Path, espera: &str| {
            std::fs::create_dir_all(pasta).unwrap();
            let tab = daemon::nova_aba("T", Some(&pasta.to_string_lossy()), 160, 40).unwrap();
            assert!(tela_tem("T", tab, "$"), "o prompt do shell");
            let linha = format!("{} --resume 00000000-0000-4000-8000-00000000000{tab}", bin.join("claude").display());
            assert!(digita("T", tab, &linha, true).unwrap());
            assert!(tela_tem("T", tab, espera), "{}", daemon::tela("T", tab).unwrap_or_default());
            tab
        };
        let com_cota = abre(&c.raiz, "Resume this conversation?");
        assert_eq!(crate::confiar::responder_retomadas(), vec![("T".to_string(), com_cota, "inteira")]);
        assert!(tela_tem("T", com_cota, "Retomada inteira"), "{}", daemon::tela("T", com_cota).unwrap_or_default());
        // A janela de 5 h em 97%: os 5% da retomada não cabem, e a pergunta espera, sem tecla nenhuma.
        crate::uso::testes::medida(&ana, 97.0, 10.0);
        let sem_cota = abre(&c.raiz, "Resume this conversation?");
        crate::vez::testes::passar_a_vez();
        assert_eq!(crate::confiar::responder_retomadas(), vec![]);
        let fica = daemon::tela("T", sem_cota).unwrap_or_default();
        assert!(fica.contains("❯ 1. Resume") && !fica.contains("Retomada"), "a pergunta espera a cota: {fica}");
        // Com a cota de volta, a rodada seguinte responde.
        crate::uso::testes::medida(&ana, 10.0, 10.0);
        crate::vez::testes::passar_a_vez();
        assert_eq!(crate::confiar::responder_retomadas(), vec![("T".to_string(), sem_cota, "inteira")]);
        assert!(tela_tem("T", sem_cota, "Retomada inteira"), "{}", daemon::tela("T", sem_cota).unwrap_or_default());
        // O vigia de quem sobe o Claude: a confiança na pasta e, depois dela, a retomada.
        // SAFETY: a casa (e a trava) está de pé.
        unsafe { std::env::set_var("FALSA_CONFIANCA", "1") };
        crate::vez::testes::passar_a_vez();
        let projeto = abre(&c.raiz.join("Projetos").join("app"), "Yes, I trust this folder");
        let shell = daemon::listar().unwrap().aba("T", projeto).unwrap().info.shell_pid;
        assert_eq!(crate::confiar::cli(&[shell.to_string()]), 0);
        assert!(tela_tem("T", projeto, "Retomada inteira"), "{}", daemon::tela("T", projeto).unwrap_or_default());

        // SAFETY: a casa (e a trava) está de pé.
        unsafe {
            match shell_antes {
                Some(s) => std::env::set_var("SHELL", s),
                None => std::env::remove_var("SHELL"),
            }
            std::env::remove_var("PS1");
            std::env::remove_var("FALSA_RETOMADA");
            std::env::remove_var("FALSA_CONFIANCA");
        }
    }

    /// A troca pedida sempre troca (pedido de 10/12/2026: «se eu quiser trocar, tem que trocar e ponto final»). Com texto
    /// digitado e não enviado na caixa, a aba sai com ele guardado e o cola de volta na caixa da IA que sobe: do Claude,
    /// que sai pelo sinal, e do Codex, cuja caixa esvazia antes do `/quit` (que iria para o fim do texto, e o Enter o
    /// enviaria). Com a conversa da aba aberta noutro processo, a aba retoma uma cópia dela (`--fork-session`), e o
    /// processo de lá segue com a dele.
    #[test]
    fn a_troca_pedida_guarda_o_rascunho_e_copia_a_conversa_aberta_noutro_lugar() {
        let Some(falsa) = falsa() else {
            eprintln!("sem a IA falsa (cargo build -p keep-ia --examples): pulado");
            return;
        };
        let keep = falsa.parent().unwrap().parent().unwrap().join("keep");
        assert!(keep.is_file(), "compile o launcher: cargo build -p keep -p keep-ia --examples --bins");
        let c = casa("sempre");
        perfis(&[("G", "u-1", "ana@x.com"), ("F", "u-2", "bia@y.com")]);
        c.global("G", "r");
        let _fixa = c.fixa("k-2", Some(("F", "r")), Some(("bia", "bia@y.com", "u-2")));
        c.codex(&c.raiz.join(".codex"), "ana@x.com", "acct-1");
        let bin = c.raiz.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        for nome in ["claude", "codex"] {
            std::fs::copy(&falsa, bin.join(nome)).unwrap();
        }
        let sock = daemon(&c.raiz);
        let shell_antes = std::env::var_os("SHELL");
        // SAFETY: a casa (e a trava) está de pé.
        unsafe {
            std::env::set_var("KEEP_IA_CLAUDE_BIN", bin.join("claude"));
            std::env::set_var("KEEP_IA_CODEX_BIN", bin.join("codex"));
            std::env::set_var("KEEP_IA_KEEP_BIN", &keep);
            std::env::set_var("KEEP_SOCKET", &sock);
            std::env::set_var("SHELL", "/bin/sh");
            std::env::set_var("PS1", "$ ");
            // A caixa aceita a colagem delimitada, como as de verdade.
            std::env::set_var("FALSA_ENVIO", "colagem");
        }
        let _ = contas::listar(true); // os donos ficam em cache
        let tab = daemon::nova_aba("T", Some(&c.raiz.to_string_lossy()), 160, 40).unwrap();
        assert!(tela_tem("T", tab, "$"), "o prompt do shell");
        // Como o rodapé, o menu e `keep ia trocar` pedem.
        let p = |para: &str| Pedido { ws: "T".into(), aba: tab, para: para.into(), interromper: true, ..Default::default() };
        let caixa = |prog: Programa| {
            let (linhas, limpas) = tela_de("T", tab);
            tela::texto_da_caixa(&prog, &linhas, &limpas, 160)
        };
        let guardados = || std::fs::read_dir(caminhos::estado().join("rascunhos")).map(|d| d.count()).unwrap_or(0);
        trocar(&p("claude:ana")).unwrap();
        assert!(tela_tem("T", tab, "FALSO claude"));

        // 1. Claude → Codex com o texto na caixa: o Claude sai pelo sinal, e o texto volta na caixa do Codex.
        const RASCUNHO: &str = "meu rascunho sem enviar";
        assert!(digita("T", tab, RASCUNHO, false).unwrap());
        assert_eq!(caixa(Programa::Claude).as_deref(), Some(RASCUNHO));
        let feito = trocar(&p("gpt:principal")).unwrap();
        assert!(feito.ends_with("; o texto que estava na caixa voltou para ela"), "{feito}");
        assert!(tela_tem("T", tab, "FALSO codex"));
        assert_eq!(caixa(Programa::Codex).as_deref(), Some(RASCUNHO), "{}", daemon::tela("T", tab).unwrap_or_default());
        assert_eq!(guardados(), 0, "o arquivo do texto que voltou sai");

        // 2. Codex → Claude da Bia: a caixa do Codex esvazia antes do /quit, e o texto volta na caixa do Claude.
        let feito = trocar(&p("claude:bia")).unwrap();
        assert!(feito.ends_with("; o texto que estava na caixa voltou para ela"), "{feito}\n{}", daemon::tela("T", tab).unwrap_or_default());
        assert!(tela_tem("T", tab, "conta=F"), "{}", daemon::tela("T", tab).unwrap_or_default());
        assert_eq!(caixa(Programa::Claude).as_deref(), Some(RASCUNHO), "{}", daemon::tela("T", tab).unwrap_or_default());
        assert_eq!(guardados(), 0);

        // 3. A conversa da aba aberta noutro processo: a aba vai ao Codex (a conversa do Claude fica no histórico dela)
        // e sai dele à mão; noutra aba, a pessoa abre a mesma conversa do Claude.
        let conversa = ia_da_aba(tab).conversa.expect("a conversa na Bia");
        trocar(&p("gpt:principal")).unwrap();
        assert!(tela_tem("T", tab, "FALSO codex"));
        tecla("T", tab, &[0x7f; 64]).unwrap();
        assert!(digita("T", tab, "/quit", true).unwrap());
        assert!(espera_shell("T", tab, 15), "{}", daemon::tela("T", tab).unwrap_or_default());
        let outra = daemon::nova_aba("T", Some(&c.raiz.to_string_lossy()), 160, 40).unwrap();
        assert!(tela_tem("T", outra, "$"), "o prompt do shell");
        assert!(digita("T", outra, &format!("{} --resume {conversa}", bin.join("claude").display()), true).unwrap());
        assert!(tela_tem("T", outra, &format!("id={conversa}")));
        let de_la = ia_da_aba(outra);
        // A troca pedida retoma uma cópia; a de lá segue viva, na conversa dela.
        let feito = trocar(&p("claude:ana")).unwrap();
        assert!(feito.starts_with("retomou uma cópia da conversa na IA·1"), "{feito}");
        assert!(feito.contains(&format!("a original segue aberta no processo {}", de_la.pid)), "{feito}");
        assert!(tela_tem("T", tab, "--fork-session"), "{}", daemon::tela("T", tab).unwrap_or_default());
        let copia = ia_da_aba(tab).conversa.expect("a cópia");
        assert_ne!(copia, conversa);
        assert!(processos::vivo(de_la.pid));
        assert_eq!(ia_da_aba(outra).conversa.as_deref(), Some(conversa.as_str()));

        // SAFETY: a casa (e a trava) está de pé.
        unsafe {
            match shell_antes {
                Some(s) => std::env::set_var("SHELL", s),
                None => std::env::remove_var("SHELL"),
            }
            std::env::remove_var("PS1");
            std::env::remove_var("FALSA_ENVIO");
        }
    }

    /// 10/12/2026: cinco abas ficaram no menu do limite ("What do you want to do? … 3. Switch to usage credits"), que o
    /// Claude Code passou a desenhar com o rodapé em minúsculas, dizendo "pergunta aberta". A aba fixada à mão nunca sai
    /// sozinha da conta dela, nem esgotada (pedido de 13/12/2026): fica nela, com a Bia livre, e o menu fecha pelo Esc
    /// (nunca pelo 3, que ligaria os créditos de uso), para a espera do limite não ficar como pergunta.
    #[test]
    fn a_aba_fixada_numa_conta_esgotada_fica_nela_e_o_menu_do_limite_fecha_sem_os_creditos() {
        let Some(e) = esgotada("menu-do-limite") else { return };
        let tab = e.tab;
        // Fixada na Ana, como pelo menu da aba; a conversa nasce dela.
        let fixa = Pedido { ws: "T".into(), aba: tab, para: "claude:ana".into(), ..Default::default() };
        assert_eq!(trocar(&fixa).unwrap(), "abriu conversa nova na IA·1");
        assert!(tela_tem("T", tab, "conta=G"), "{}", e.tela());
        assert!(digita("T", tab, "um", true).unwrap());
        assert!(tela_tem("T", tab, "Feito: um, conta=G"), "{}", e.tela());
        let id = ia_da_aba(tab).conversa.clone().expect("a conversa da sessão anotada");

        // Com folga na Ana, a fixada fica nela.
        let r = crate::sincronizar::rodada();
        assert_eq!(r["alteradas"].as_array().map(Vec::len), Some(0), "{r}");
        assert_eq!(ia_da_aba(tab).conta, "claude:ana", "{r}");

        // A Ana esgota, e a aba para no menu do limite.
        e.esgota_a_ana();
        assert!(digita("T", tab, "/menu-limite", true).unwrap());
        assert!(tela_tem("T", tab, "enter to confirm · esc to cancel"), "{}", e.tela());
        for _ in 0..2 {
            let r = crate::sincronizar::rodada();
            assert_eq!(r["alteradas"].as_array().map(Vec::len), Some(0), "{r}");
            let ia = ia_da_aba(tab);
            assert_eq!((ia.conta.as_str(), ia.atual.as_deref(), ia.conversa.as_deref()), ("claude:ana", Some("claude:ana"), Some(id.as_str())));
        }
        assert!(tela_tem("T", tab, "Parado até o limite recomeçar."), "{}", e.tela());
        // O menu fechou pelo Esc: os créditos de uso, nunca.
        let transcrito = crate::sessoes::transcrito_claude(&id).expect("o transcrito");
        assert!(!std::fs::read_to_string(transcrito).unwrap().contains("usage_credits"));
    }

    /// 10/12/2026: abas numa conta esgotada pela leitura, sem o limite na tela, não trocavam por um shell em segundo
    /// plano, e uma, pelo rascunho de feedback na fila. Agora a troca vai mesmo assim: o shell para, o rascunho fica na
    /// fila sem ser enviado, e o `keep continuar` diz à conversa, que não parou no limite, o que parou, para ela refazer.
    #[test]
    fn a_conta_esgotada_nao_segura_a_aba_pelo_shell_nem_pelo_rascunho() {
        let Some(e) = esgotada("fundo-esgotada") else { return };
        let tab = e.tab;
        let ordem = Pedido { ws: "T".into(), aba: tab, para: "claude:ordem".into(), ..Default::default() };
        assert_eq!(trocar(&ordem).unwrap(), "abriu conversa nova na IA·1 (seguindo a ordem)");
        assert!(tela_tem("T", tab, "conta=G"), "{}", e.tela());
        assert!(digita("T", tab, "um", true).unwrap());
        assert!(tela_tem("T", tab, "Feito: um, conta=G"), "{}", e.tela());
        let ia = ia_da_aba(tab);
        let id = ia.conversa.clone().expect("a conversa da sessão anotada");

        // Um shell em segundo plano, e um rascunho de feedback na fila da conversa.
        assert!(digita("T", tab, "/fundo", true).unwrap());
        assert!(tela_tem("T", tab, "1 shell · ↓ to manage"), "{}", e.tela());
        let config = crate::processos::variavel(ia.pid, "CLAUDE_CONFIG_DIR").map(PathBuf::from).unwrap_or_else(crate::caminhos::claude);
        let fila = config.join("feedback/drafts");
        std::fs::create_dir_all(&fila).unwrap();
        let rascunho = fila.join("d-1.json");
        let criado = chrono::Utc::now().to_rfc3339();
        std::fs::write(
            &rascunho,
            format!(r#"{{"draft_id":"d-1","status":"queued","source_session_id":"{id}","created_at":"{criado}","text":"o rascunho"}}"#),
        )
        .unwrap();
        assert_eq!(crate::sessoes::rascunhos_de_feedback(&id, Some(ia.pid)), 1);

        // A Ana esgota pela leitura; a tela não mostra o limite.
        e.esgota_a_ana();
        let r = crate::sincronizar::rodada();
        assert_eq!(r["alteradas"].as_array().map(Vec::len), Some(1), "{r}");
        assert_eq!(
            r["alteradas"][0]["feito"],
            "retomou a conversa na IA·2 (seguindo a ordem); o trabalho em segundo plano dela (1 shell) parou na saída do Claude",
            "{r}"
        );
        assert!(tela_tem("T", tab, &format!("id={id} conta=F")), "{}", e.tela());
        assert!(rascunho.is_file(), "o rascunho segue na fila, sem envio");
        assert_eq!(std::fs::read_to_string(fundo_parado(&id)).ok().as_deref(), Some("1 shell"));
        let eventos = std::fs::read_to_string(crate::caminhos::restauro().join(crate::geral::EVENTOS)).unwrap_or_default();
        assert!(eventos.contains("estava numa conta esgotada e retomou a conversa na IA·2"), "{eventos}");

        // A conversa não parou no limite: o "continue" dele não vem, e o `keep continuar` diz o que parou, uma vez.
        let continuar = || String::from_utf8_lossy(&std::process::Command::new(&e.keep).arg("continuar").output().unwrap().stdout).into_owned();
        let saida = continuar();
        assert!(tela_tem("T", tab, "Feito: Na troca de conta, o trabalho em segundo plano desta conversa (1 shell) parou"), "{}\n{saida}", e.tela());
        assert!(!fundo_parado(&id).exists());
        continuar();
        let vezes = e.tela().matches("Feito: Na troca de conta").count();
        assert_eq!(vezes, 1, "{}", e.tela());

        // A troca pedida pela pessoa (o rodapé, o menu, `keep ia trocar`) nunca recusa (pedido de 10/12/2026): com o
        // turno em curso e um comando em segundo plano, sem `--interromper`, ela interrompe, troca, e o `keep continuar`
        // diz o que parou.
        e.cheia.store(false, std::sync::atomic::Ordering::SeqCst);
        let _ = crate::uso::medir(false, Some("claude:ana"));
        assert!(digita("T", tab, "/tarefa", true).unwrap());
        assert!(digita("T", tab, "/trabalhar", true).unwrap());
        assert!(tela_tem("T", tab, "esc to interrupt"), "{}", e.tela());
        let aba = format!("--aba={tab}");
        let saida = std::process::Command::new(&e.keep)
            .args(["ia", "trocar", "--ws=T", aba.as_str(), "--para=claude:ana", "--por=menu"])
            .output()
            .unwrap();
        let r: serde_json::Value = serde_json::from_slice(&saida.stdout).unwrap_or_default();
        assert_eq!(r["ok"], true, "{r} {}", e.tela());
        assert!(tela_tem("T", tab, &format!("id={id} conta=G")), "{}", e.tela());
        assert_eq!(std::fs::read_to_string(fundo_parado(&id)).ok().as_deref(), Some("1 comando rodando"));
        let saida = continuar();
        assert!(tela_tem("T", tab, "(1 comando rodando) parou com a saída do Claude"), "{}\n{saida}", e.tela());
        let _ = &e.c;
    }

    /// Excluir a conta de uma aba aberta (pedido de 04/12/2026): a pergunta diz a aba e para onde ela vai; a aba presa
    /// na conta passa a seguir a ordem e vai a quente para a primeira que roda, e o mesmo Claude segue a conversa pela
    /// conta nova, sem nada digitado na aba. O login da excluída sai, e o da outra fica.
    #[test]
    fn excluir_a_conta_da_aba_a_leva_a_quente_para_a_da_ordem() {
        let Some(falsa) = falsa() else {
            eprintln!("sem a IA falsa (cargo build -p keep-ia --examples): pulado");
            return;
        };
        let keep = falsa.parent().unwrap().parent().unwrap().join("keep");
        assert!(keep.is_file(), "compile o launcher: cargo build -p keep -p keep-ia --examples --bins");
        let c = casa("excluir-aba");
        perfis(&[("G", "u-1", "ana@x.com"), ("F", "u-2", "bia@y.com")]);
        c.global("G", "r");
        let fixa = c.fixa("k-2", Some(("F", "r")), Some(("bia", "bia@y.com", "u-2")));
        let bin = c.raiz.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::copy(&falsa, bin.join("claude")).unwrap();
        let sock = daemon(&c.raiz);
        let shell_antes = std::env::var_os("SHELL");
        // SAFETY: a casa (e a trava) está de pé.
        unsafe {
            std::env::set_var("KEEP_IA_CLAUDE_BIN", bin.join("claude"));
            std::env::set_var("KEEP_IA_KEEP_BIN", &keep);
            std::env::set_var("KEEP_SOCKET", &sock);
            std::env::set_var("SHELL", "/bin/sh");
            std::env::set_var("PS1", "$ ");
        }
        let _ = contas::listar(true); // os donos ficam em cache
        let tab = daemon::nova_aba("T", Some(&c.raiz.to_string_lossy()), 160, 40).unwrap();
        assert!(tela_tem("T", tab, "$"), "o prompt do shell");
        let p = Pedido { ws: "T".into(), aba: tab, para: "claude:bia".into(), ..Default::default() };
        assert_eq!(trocar(&p).unwrap(), "abriu conversa nova na IA·2");
        assert!(tela_tem("T", tab, "conta=F"), "{}", daemon::tela("T", tab).unwrap_or_default());
        let antes = ia_da_aba(tab);
        assert_eq!((antes.conta.as_str(), antes.atual.as_deref()), ("claude:bia", Some("claude:bia")));

        let plano = crate::excluir::plano("claude:bia").unwrap();
        assert_eq!(plano.abas.len(), 1, "{:?}", plano.abas);
        assert!(!plano.abas[0].direta, "o Claude da aba roda no armazém dela");
        let (titulo, texto, _) = plano.pergunta();
        assert_eq!(titulo, "Excluir a conta IA·2 do Claude (bia@y.com)?");
        assert!(texto.contains("Abas nesta conta (1)"), "{texto}");
        assert!(texto.contains("Elas passam a seguir a ordem e vão para a IA·1 (ana@x.com)."), "{texto}");

        let tela_antes = daemon::tela("T", tab).unwrap_or_default();
        let r = crate::excluir::excluir("claude:bia", false).unwrap();
        assert_eq!(r["abas"]["trocadas"].as_array().map(Vec::len), Some(1), "{r}");
        assert_eq!(r["abas"]["pendentes"], json!([]), "{r}");
        assert_eq!(r["feito"], "A IA·2 (bia@y.com) saiu do Keep. 1 aba foi para a IA·1 (ana@x.com).", "{r}");
        assert_eq!(daemon::tela("T", tab).unwrap_or_default(), tela_antes, "a exclusão digitou na aba");
        let depois = ia_da_aba(tab);
        assert_eq!(
            (depois.pid, depois.conta.as_str(), depois.atual.as_deref()),
            (antes.pid, "claude:ordem", Some("claude:ana")),
            "o mesmo Claude, seguindo a ordem, na Ana"
        );
        assert!(digita("T", tab, "um", true).unwrap());
        assert!(tela_tem("T", tab, "Feito: um, conta=G"), "{}", daemon::tela("T", tab).unwrap_or_default());
        assert!(!fixa.exists(), "o login da Bia saiu");
        assert!(matches!(crate::contas::credencial::global(), crate::contas::credencial::Lido::Ok(_)), "o da Ana ficou");
        assert_eq!(contas::listar(false).iter().map(|c| c.order_key.clone()).collect::<Vec<_>>(), ["claude:ana"]);

        // SAFETY: a casa (e a trava) está de pé.
        unsafe {
            match shell_antes {
                Some(s) => std::env::set_var("SHELL", s),
                None => std::env::remove_var("SHELL"),
            }
            std::env::remove_var("PS1");
        }
    }

    /// A parada no limite leva a aba que segue a ordem para a próxima conta,
    /// e quem leva a culpa é a conta que parou. O transcrito manda: a parada
    /// no fim dele (com o que o serviço disse, a janela recusada e o recomeço
    /// dela, numa frase que a tela não conhece) e a conversa que andou depois;
    /// a tela da conta antiga, ainda à vista depois da troca a quente, não
    /// culpa a conta nova. Sem transcrito, a tela.
    #[test]
    fn a_parada_no_limite_culpa_a_conta_que_parou() {
        let Some(falsa) = falsa() else {
            eprintln!("sem a IA falsa (cargo build -p keep-ia --examples): pulado");
            return;
        };
        let keep = falsa.parent().unwrap().parent().unwrap().join("keep");
        assert!(keep.is_file(), "compile o launcher: cargo build -p keep -p keep-ia --examples --bins");
        let c = casa("parada");
        perfis(&[("G", "u-1", "ana@x.com"), ("F", "u-2", "bia@y.com")]);
        c.global("G", "r");
        let _fixa = c.fixa("k-2", Some(("F", "r")), Some(("bia", "bia@y.com", "u-2")));
        let bin = c.raiz.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::copy(&falsa, bin.join("claude")).unwrap();
        let sock = daemon(&c.raiz);
        let shell_antes = std::env::var_os("SHELL");
        // SAFETY: a casa (e a trava) está de pé.
        unsafe {
            std::env::set_var("KEEP_IA_CLAUDE_BIN", bin.join("claude"));
            std::env::set_var("KEEP_IA_KEEP_BIN", &keep);
            std::env::set_var("KEEP_SOCKET", &sock);
            std::env::set_var("SHELL", "/bin/sh");
            std::env::set_var("PS1", "$ ");
        }
        // As duas com folga pela medição, cada uma com o recomeço da janela de 5 h dela.
        const RECOMECO_ANA: u64 = 1_900_000_000; // 2030-03-17T17:46:40Z
        const RECOMECO_BIA: u64 = 1_900_003_600;
        let _uso = crate::uso::testes::servidor(|p| match p.token.as_str() {
            "G" => (200, vec![], r#"{"five_hour":{"utilization":10,"resets_at":"2030-03-17T17:46:40+00:00"},"seven_day":{"utilization":2}}"#.into()),
            _ => (200, vec![], r#"{"five_hour":{"utilization":1,"resets_at":"2030-03-17T18:46:40+00:00"},"seven_day":{"utilization":3}}"#.into()),
        });
        let _ = contas::listar(true); // os donos ficam em cache
        let tab = daemon::nova_aba("T", Some(&c.raiz.to_string_lossy()), 160, 40).unwrap();
        assert!(tela_tem("T", tab, "$"), "o prompt do shell");
        let p = Pedido { ws: "T".into(), aba: tab, para: "claude:ordem".into(), ..Default::default() };
        trocar(&p).unwrap();
        assert!(tela_tem("T", tab, "FALSO claude"));
        let antes = ia_da_aba(tab);
        assert_eq!((antes.conta.as_str(), antes.atual.as_deref()), ("claude:ordem", Some("claude:ana")));
        let limite = |recomeco: &str, frase: &str| {
            assert!(digita("T", tab, &format!("/limite {recomeco} {frase}"), true).unwrap());
            assert!(tela_tem("T", tab, &format!("⎿ {frase}")), "{}", daemon::tela("T", tab).unwrap_or_default());
        };
        let rodada = |rotulo: &str| {
            let r = crate::sincronizar::rodada();
            let alteradas = r["alteradas"].as_array().map(Vec::len).unwrap_or(99);
            let pendentes: Vec<String> =
                r["pendentes"].as_array().into_iter().flatten().map(|p| p["motivo"].as_str().unwrap_or("?").to_string()).collect();
            eprintln!("{rotulo}: {r}");
            (r["alvo"].as_str().map(str::to_string), alteradas, pendentes)
        };

        // Os bloqueios da rodada e as recusas que o serviço disse (no uso.json).
        let sem_bloqueios = || {
            let _ = std::fs::remove_file(caminhos::estado().join("ia-prioridade.json"));
            let uso = caminhos::estado().join("uso.json");
            if let Some(mut v) = std::fs::read_to_string(&uso).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
                for r in v["contas"].as_object_mut().into_iter().flat_map(|m| m.values_mut()) {
                    r.as_object_mut().map(|o| o.remove("recusa"));
                }
                std::fs::write(&uso, v.to_string()).unwrap();
            }
        };
        let limpa_a_tela = || {
            assert!(digita("T", tab, "/limpar", true).unwrap());
            let limpa = daemon::espera(Duration::from_secs(15), Duration::from_millis(100), || {
                daemon::tela("T", tab).ok().filter(|t| !t.contains("You've hit") && !t.contains("allowance")).map(|_| ())
            });
            assert!(limpa.is_some(), "{}", daemon::tela("T", tab).unwrap_or_default());
        };

        // A frase do limite, com o recomeço de 2 a 3 h daqui, que ainda não veio a qualquer hora do dia.
        let as_horas = (chrono::Local::now() + chrono::Duration::hours(3)).format("%-I%P").to_string();
        let da_sessao = format!("You've hit your session limit - resets {as_horas}");

        // 1. Um Claude que não grava a recusa, só a frase: a parada no fim do transcrito, de quando a conta da aba já
        // valia, é da Ana; a aba passa à Bia.
        limite("-", &da_sessao);
        assert_eq!(rodada("frase, 1ª"), (Some("claude:bia".into()), 1, vec![]));
        assert_eq!(ia_da_aba(tab).atual.as_deref(), Some("claude:bia"));
        // A mesma parada, de antes de a Bia valer no Claude, com a tela da Ana ainda à vista: a Bia não leva a culpa.
        assert_eq!(rodada("frase, 2ª"), (Some("claude:bia".into()), 0, vec![]));
        // Cinco minutos depois o bloqueio da Ana venceu, e a medição segue dando folga a ela; mas a frase disse quando a
        // janela de 5 h dela recomeça (pedido de 10/12/2026: a conta fica esgotada até a hora dita, e não 5 min): a Ana
        // segue fora, a Bia ainda não leva a culpa, e a aba fica na Bia.
        let arquivo = caminhos::estado().join("ia-prioridade.json");
        let sem_os_bloqueios_de_5_min = || {
            let mut registro: Value = serde_json::from_str(&std::fs::read_to_string(&arquivo).unwrap()).unwrap();
            registro["limites"] = json!({});
            std::fs::write(&arquivo, registro.to_string()).unwrap();
        };
        // A Ana no limite da janela de 5 h até a hora que a frase diz, também no rodapé e em `keep ia uso`.
        let esgotada_ate_o_recomeco = |frase: &str| {
            let fim = tela::recomeco_dito(frase, chrono::Local::now()).expect("a hora da frase").1;
            let agora = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
            let medidas = crate::uso::medir(true, None);
            let l = medidas.iter().find(|l| l.account.e("claude:ana")).expect("a linha da Ana");
            assert!(crate::uso::no_limite(l, agora), "{:?}", l.reading);
            let cinco = l.reading.as_ref().and_then(|r| r.windows.iter().find(|j| j.label == "5h")).expect("a janela de 5 h");
            assert_eq!(cinco.percent, 100.0);
            assert!(cinco.resets_at.is_some_and(|r| (r - fim).abs() < 1.0), "{:?} contra {fim}", cinco.resets_at);
        };
        esgotada_ate_o_recomeco(&da_sessao);
        sem_os_bloqueios_de_5_min();
        assert_eq!(rodada("frase, depois do bloqueio"), (Some("claude:bia".into()), 0, vec![]));
        // A conversa andou na Bia (o "continue"), com a frase da Ana ainda à vista: nenhuma conta parou.
        assert!(digita("T", tab, "continue", true).unwrap());
        assert!(tela_tem("T", tab, "Feito: continue, conta=F"));
        assert!(tela::limite_na_tela(&tela_de("T", tab).0), "a frase da Ana segue à vista");
        assert_eq!(rodada("frase, a conversa andou"), (Some("claude:bia".into()), 0, vec![]));
        assert_eq!(ia_da_aba(tab).atual.as_deref(), Some("claude:bia"));

        // 2. O que o serviço disse, numa frase que a tela não conhece: a parada é da Bia (pelo recomeço dela, ou por
        // ser de quando ela já valia), e a aba volta à Ana.
        sem_bloqueios();
        limpa_a_tela();
        limite(&RECOMECO_BIA.to_string(), "Session allowance used up");
        assert_eq!(rodada("serviço, 1ª"), (Some("claude:ana".into()), 1, vec![]));
        assert_eq!(ia_da_aba(tab).atual.as_deref(), Some("claude:ana"));
        // A parada segue no fim do transcrito, já na Ana: é da Bia, pelo recomeço; a aba fica.
        assert_eq!(rodada("serviço, 2ª"), (Some("claude:ana".into()), 0, vec![]));

        // 3. Logo depois da troca (o cache de login do Claude ainda vale), a parada é da Ana pelo recomeço dela:
        // as duas pararam, e a aba espera.
        limite(&RECOMECO_ANA.to_string(), "Session allowance used up");
        assert_eq!(rodada("serviço, as duas"), (None, 0, vec!["todas-no-limite".to_string()]));
        assert_eq!(ia_da_aba(tab).atual.as_deref(), Some("claude:ana"));
        // Os bloqueios de 5 min venceram, e a medição segue dando folga às duas, mas o serviço disse que cada uma
        // recomeça só às 17h46 e às 18h46 de 17/03/2030: as duas seguem esgotadas até lá, também no rodapé e em
        // `keep ia uso` (pedido de 10/12/2026: leitura e mensagem divergentes), e a aba espera.
        sem_os_bloqueios_de_5_min();
        assert_eq!(rodada("serviço, depois dos bloqueios"), (None, 0, vec!["todas-no-limite".to_string()]));
        assert_eq!(ia_da_aba(tab).atual.as_deref(), Some("claude:ana"));
        let medidas = crate::uso::medir(true, None);
        for (conta, recomeco) in [("claude:ana", RECOMECO_ANA), ("claude:bia", RECOMECO_BIA)] {
            let l = medidas.iter().find(|l| l.account.e(conta)).expect("a linha da conta");
            assert!(crate::uso::no_limite(l, std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64()), "{conta}: {:?}", l.reading);
            let cinco = l.reading.as_ref().and_then(|r| r.windows.iter().find(|j| j.label == "5h")).expect("a janela de 5 h");
            assert_eq!((cinco.percent, cinco.resets_at), (100.0, Some(recomeco as f64)), "{conta}");
        }

        // 4. Sem o transcrito, quem diz é a tela: a Ana parou e a aba passa à Bia; a mesma tela não culpa a Bia.
        sem_bloqueios();
        let conversa = ia_da_aba(tab).conversa.expect("a conversa da aba");
        std::fs::remove_file(crate::sessoes::transcrito_claude(&conversa).expect("o transcrito")).unwrap();
        limpa_a_tela();
        limite("-", &da_sessao);
        // Com a conta da aba ainda não reconhecida, a tela não culpa ninguém, e não fica lembrada por isso.
        let estado = caminhos::abas().join("estado.json");
        let original = std::fs::read_to_string(&estado).unwrap();
        let mut sumida: Value = serde_json::from_str(&original).unwrap();
        for r in sumida["abas"].as_object_mut().unwrap().values_mut().filter(|r| r["aba"] == json!(tab)) {
            r["conta"] = json!("claude:sumida");
            r["dono"] = json!("u-sumida");
        }
        std::fs::write(&estado, sumida.to_string()).unwrap();
        assert_eq!(rodada("tela, conta desconhecida").0, Some("claude:ana".into()));
        std::fs::write(&estado, &original).unwrap();
        assert_eq!(ia_da_aba(tab).atual.as_deref(), Some("claude:ana"));
        // Reconhecida a conta, a mesma tela culpa a Ana, e a aba passa à Bia.
        assert_eq!(rodada("tela, 1ª"), (Some("claude:bia".into()), 1, vec![]));
        assert_eq!(rodada("tela, 2ª"), (Some("claude:bia".into()), 0, vec![]));
        // Só na tela, sem nada no transcrito, o limite também vale até a hora que ela diz, e não 5 min.
        esgotada_ate_o_recomeco(&da_sessao);
        // Depois que o bloqueio de 5 min venceu, a Ana segue fora até lá, e a tela que já culpou uma conta fica
        // lembrada: a Bia não leva a culpa.
        sem_os_bloqueios_de_5_min();
        assert_eq!(rodada("tela, depois do bloqueio"), (Some("claude:bia".into()), 0, vec![]));
        assert_eq!(ia_da_aba(tab).atual.as_deref(), Some("claude:bia"));

        // 5. A conversa parou num limite que o transcrito não diz se é da conta (um formato que ele não conhece):
        // a tela decide, como antes, e o aviso dela culpa a Bia; a aba volta à Ana.
        sem_bloqueios();
        std::fs::write(crate::sessoes::transcritos_claude(&conversa).first().cloned().unwrap_or_else(|| {
            caminhos::claude().join("projects/-falso").join(format!("{conversa}.jsonl"))
        }), "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"pedido feito no claude\"}}\n").unwrap();
        limpa_a_tela();
        limite("-", &format!("Usage limit reached - resets {as_horas}"));
        assert_eq!(rodada("formato novo"), (Some("claude:ana".into()), 1, vec![]));
        assert_eq!(ia_da_aba(tab).atual.as_deref(), Some("claude:ana"));

        // 6. A conversa andou (o fim do transcrito não é parada), mas o Claude espera o limite na tela, no rodapé:
        // a espera só fica à vista enquanto ele espera, e vale; a Ana parou, e a aba passa à Bia.
        sem_bloqueios();
        assert!(digita("T", tab, "segue", true).unwrap());
        assert!(tela_tem("T", tab, "Feito: segue"));
        assert!(digita("T", tab, "/espera", true).unwrap());
        assert!(tela_tem("T", tab, "continuing automatically"));
        assert_eq!(rodada("espera na tela"), (Some("claude:bia".into()), 1, vec![]));
        assert_eq!(ia_da_aba(tab).atual.as_deref(), Some("claude:bia"));

        // SAFETY: a casa (e a trava) está de pé.
        unsafe {
            match shell_antes {
                Some(s) => std::env::set_var("SHELL", s),
                None => std::env::remove_var("SHELL"),
            }
            std::env::remove_var("PS1");
        }
    }

    /// A aba que segue a ordem numa conta acima do teto da semanal (`teto7d=80`) só sai dela para uma conta com folga:
    /// com a outra no limite, ela fica, trabalhando, e a pessoa é avisada uma vez (05/12/2026: a sincronização a levava
    /// para a conta em 100%, "no limite, a aba espera ali"). Com a outra de volta com folga, ela sai, com o aviso do
    /// teto. A aba nova que segue a ordem não nasce na conta acima do teto.
    #[test]
    fn a_aba_que_segue_a_ordem_so_sai_da_conta_acima_do_teto_para_uma_com_folga() {
        use std::sync::atomic::{AtomicU64, Ordering};
        let Some(falsa) = falsa() else {
            eprintln!("sem a IA falsa (cargo build -p keep-ia --examples): pulado");
            return;
        };
        let keep = falsa.parent().unwrap().parent().unwrap().join("keep");
        assert!(keep.is_file(), "compile o launcher: cargo build -p keep -p keep-ia --examples --bins");
        let c = casa("teto-seguidora");
        perfis(&[("G", "u-1", "ana@x.com"), ("F", "u-2", "bia@y.com")]);
        c.global("G", "r");
        let _fixa = c.fixa("k-2", Some(("F", "r")), Some(("bia", "bia@y.com", "u-2")));
        c.ordem(&["claude:ana teto7d=80", "claude:bia"]);
        let bin = c.raiz.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::copy(&falsa, bin.join("claude")).unwrap();
        let sock = daemon(&c.raiz);
        let shell_antes = std::env::var_os("SHELL");
        // SAFETY: a casa (e a trava) está de pé.
        unsafe {
            std::env::set_var("KEEP_IA_CLAUDE_BIN", bin.join("claude"));
            std::env::set_var("KEEP_IA_KEEP_BIN", &keep);
            std::env::set_var("KEEP_SOCKET", &sock);
            std::env::set_var("SHELL", "/bin/sh");
            std::env::set_var("PS1", "$ ");
        }
        // A semanal de cada uma, que o teste muda: a Bia começa no limite da semanal.
        let semanal_da_ana = std::sync::Arc::new(AtomicU64::new(10));
        let semanal_da_bia = std::sync::Arc::new(AtomicU64::new(100));
        let (da_ana, da_bia) = (semanal_da_ana.clone(), semanal_da_bia.clone());
        let reset = (chrono::Utc::now() + chrono::Duration::hours(24)).to_rfc3339();
        let _uso = crate::uso::testes::servidor(move |p| {
            let pct = if p.token == "G" { da_ana.load(Ordering::SeqCst) } else { da_bia.load(Ordering::SeqCst) };
            let corpo = format!(
                r#"{{"five_hour":{{"utilization":1}},"seven_day":{{"utilization":{pct},"resets_at":"{reset}"}}}}"#
            );
            (200, vec![], corpo)
        });
        let _ = contas::listar(true); // os donos ficam em cache
        let _ = crate::uso::medir(false, None);
        let tab = daemon::nova_aba("T", Some(&c.raiz.to_string_lossy()), 160, 40).unwrap();
        assert!(tela_tem("T", tab, "$"), "o prompt do shell");
        // Abaixo do teto, a Ana atende quem segue a ordem.
        trocar(&Pedido { ws: "T".into(), aba: tab, para: "claude:ordem".into(), ..Default::default() }).unwrap();
        assert!(tela_tem("T", tab, "FALSO claude"));
        assert_eq!(ia_da_aba(tab).atual.as_deref(), Some("claude:ana"));

        // A Ana passa do teto com a Bia no limite: nenhuma conta com folga, e a aba aberta fica na Ana.
        semanal_da_ana.store(85, Ordering::SeqCst);
        let _ = crate::uso::medir(false, Some("claude:ana"));
        // Mas não com o Chaveiro trancado (um descartável de verdade, no lugar do da pessoa): o login que não se lê não
        // é conta que acabou; a aba fica na conta dela e a rodada espera.
        #[cfg(target_os = "macos")]
        {
            let kc = c.raiz.join("trancado.keychain-db");
            let caminho = kc.to_str().unwrap();
            let sec = |args: &[&str]| {
                std::process::Command::new("/usr/bin/security")
                    .env("HOME", &c.raiz)
                    .args(args)
                    .stdin(std::process::Stdio::null())
                    .status()
                    .is_ok_and(|s| s.success())
            };
            assert!(sec(&["create-keychain", "-p", "kit", caminho]) && sec(&["lock-keychain", caminho]), "o Chaveiro descartável");
            // SAFETY: a casa (e a trava) está de pé.
            unsafe { std::env::set_var("KEEP_IA_TESTE_CHAVEIRO_TRAVA", &kc) };
            let r = crate::sincronizar::rodada();
            assert_eq!(r["estado"], "chaveiro-trancado", "{r}");
            assert_eq!(r["alteradas"].as_array().map(Vec::len), Some(0), "{r}");
            assert_eq!(ia_da_aba(tab).atual.as_deref(), Some("claude:ana"), "a aba fica na conta dela: {r}");
            // Destrancado, a rodada seguinte segue (abaixo).
            assert!(sec(&["unlock-keychain", "-p", "kit", caminho]));
            assert_eq!(crate::contas::credencial::chaveiro_indisponivel(), None);
            sec(&["delete-keychain", caminho]);
            unsafe { std::env::remove_var("KEEP_IA_TESTE_CHAVEIRO_TRAVA") };
        }
        let eventos = || std::fs::read_to_string(crate::caminhos::restauro().join(crate::geral::EVENTOS)).unwrap_or_default();
        let r = crate::sincronizar::rodada();
        assert_eq!(r["alteradas"].as_array().map(Vec::len), Some(0), "{r}");
        assert_eq!(ia_da_aba(tab).atual.as_deref(), Some("claude:ana"), "a Bia no limite não é destino: {r}");
        assert_eq!(r["pendentes"][0]["motivo"], "todas-no-limite", "{r}");
        // Ficar onde está não é novidade: nem o rodapé nem a aba geral dizem nada, nesta rodada ou na seguinte.
        assert!(r["aviso"].is_null() && r["aviso_ate"].is_null(), "sem aviso: {r}");
        assert!(!eventos().contains("ficou na"), "sem novidade na aba geral: {}", eventos());
        let r = crate::sincronizar::rodada();
        assert_eq!(r["alteradas"].as_array().map(Vec::len), Some(0), "{r}");
        assert!(r["aviso"].is_null() && r["aviso_ate"].is_null(), "sem aviso: {r}");
        assert!(!eventos().contains("ficou na"), "sem novidade na aba geral: {}", eventos());

        // A Bia volta a ter folga: a aba sai da Ana.
        semanal_da_bia.store(50, Ordering::SeqCst);
        let _ = crate::uso::medir(false, Some("claude:bia"));
        let r = crate::sincronizar::rodada();
        assert_eq!(r["alteradas"].as_array().map(Vec::len), Some(1), "{r}");
        assert_eq!(ia_da_aba(tab).atual.as_deref(), Some("claude:bia"), "{r}");
        // Sem a pessoa pedir, de uma conta que ainda trabalha: o rodapé e a aba geral sabem, com o motivo e como desfazer.
        let aviso = r["aviso"].as_str().unwrap_or_default().to_string();
        assert!(aviso.starts_with("1 aba saiu da IA·1 para a IA·2 sem pedido seu: a IA·1 passou do teto de 80% da semana"), "{r}");
        assert!(aviso.contains("Para desfazer: tire ou suba o teto7d da IA·1"), "{r}");
        // E a marca do episódio, por onde os apps lembram o aviso dispensado no "x": daqui a uma hora.
        let ate = r["aviso_ate"].as_f64().unwrap_or_default();
        let agora_s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
        assert!(ate > agora_s + 3500.0 && ate <= agora_s + 3600.0, "{r}");
        let eventos = eventos();
        assert!(eventos.contains(r#""tipo":"conta""#) && eventos.contains("saiu da IA·1 para a IA·2 sem pedido seu"), "{eventos}");
        let r = crate::sincronizar::rodada();
        assert_eq!(r["alteradas"].as_array().map(Vec::len), Some(0), "e fica na Bia: {r}");
        assert_eq!(r["aviso"].as_str(), Some(aviso.as_str()), "o aviso segue no rodapé por uma hora: {r}");
        assert_eq!(r["aviso_ate"].as_f64(), Some(ate), "o mesmo episódio: o aviso dispensado não volta: {r}");

        // Quem passa a seguir a ordem agora também vai para a Bia.
        let outra = daemon::nova_aba("T", Some(&c.raiz.to_string_lossy()), 160, 40).unwrap();
        assert!(tela_tem("T", outra, "$"), "o prompt do shell");
        trocar(&Pedido { ws: "T".into(), aba: outra, para: "claude:ordem".into(), ..Default::default() }).unwrap();
        assert!(tela_tem("T", outra, "FALSO claude"));
        assert_eq!(ia_da_aba(outra).atual.as_deref(), Some("claude:bia"));

        // SAFETY: a casa (e a trava) está de pé.
        unsafe {
            match shell_antes {
                Some(s) => std::env::set_var("SHELL", s),
                None => std::env::remove_var("SHELL"),
            }
            std::env::remove_var("PS1");
        }
    }

    /// A aba escolhida à mão fica na conta dela enquanto a conta trabalha (pedido de 13/12/2026): nem a ordem (a Bia
    /// vem antes), nem a folga maior da Bia, nem a semanal acima do teto a tiram da Ana.
    #[test]
    fn a_aba_escolhida_a_mao_nao_sai_pela_ordem_pela_folga_nem_pelo_teto() {
        fixa_na_ana("escolhida-fica", false, |tab| {
            for _ in 0..2 {
                let r = crate::sincronizar::rodada();
                assert_eq!(r["alteradas"].as_array().map(Vec::len), Some(0), "{r}");
                let ia = ia_da_aba(tab);
                assert_eq!((ia.conta.as_str(), ia.atual.as_deref()), ("claude:ana", Some("claude:ana")), "{r}");
            }
        });
    }

    /// O mesmo numa conta só com o Fable ligado (a geral desligada), que segura a aba escolhida à mão.
    #[test]
    fn a_aba_escolhida_a_mao_numa_conta_so_com_o_fable_fica_acima_do_teto() {
        fixa_na_ana("escolhida-fica-fable", true, |tab| {
            let r = crate::sincronizar::rodada();
            assert_eq!(r["alteradas"].as_array().map(Vec::len), Some(0), "{r}");
            assert_eq!(ia_da_aba(tab).atual.as_deref(), Some("claude:ana"), "{r}");
        });
    }

    /// A troca manual vence a automática (pedido de 13/12/2026): a troca da rodada decidida antes de a pessoa escolher a
    /// Ana não a desfaz, e a troca pedida com outra em curso na aba espera por ela em vez de ser recusada.
    #[test]
    fn a_troca_manual_vence_a_automatica() {
        fixa_na_ana("manual-vence", false, |tab| {
            let automatica = Pedido {
                ws: "T".into(),
                aba: tab,
                para: SEGUIR_ORDEM.into(),
                conta: Some("claude:bia".into()),
                por: "sincronização da ordem de prioridade".into(),
                escolha_vista: Some(SEGUIR_ORDEM.into()),
                ..Default::default()
            };
            let e = trocar(&automatica).unwrap_err();
            assert_eq!(e.motivo, "escolha-da-pessoa", "{}", e.detalhe);
            let ia = ia_da_aba(tab);
            assert_eq!((ia.conta.as_str(), ia.atual.as_deref()), ("claude:ana", Some("claude:ana")));
            // Com outra troca em curso na aba, a pedida vem logo depois dela.
            let em_curso = trava_da_aba("T", tab).unwrap();
            let solta = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(2));
                drop(em_curso);
            });
            let pedida = Pedido { ws: "T".into(), aba: tab, para: "claude:bia".into(), por: "menu da aba".into(), ..Default::default() };
            trocar(&pedida).unwrap();
            solta.join().unwrap();
            let ia = ia_da_aba(tab);
            assert_eq!((ia.conta.as_str(), ia.atual.as_deref()), ("claude:bia", Some("claude:bia")));
        });
    }

    /// Uma aba com a IA falsa presa à mão na Ana, que vem depois da Bia na ordem, com a semanal em 85% (acima do teto
    /// de 80%) e a Bia em 20%; `so_fable` desliga a geral da Ana. `depois` recebe o número da aba.
    fn fixa_na_ana(nome: &str, so_fable: bool, depois: impl FnOnce(u32)) {
        let Some(falsa) = falsa() else {
            eprintln!("sem a IA falsa (cargo build -p keep-ia --examples): pulado");
            return;
        };
        let keep = falsa.parent().unwrap().parent().unwrap().join("keep");
        assert!(keep.is_file(), "compile o launcher: cargo build -p keep -p keep-ia --examples --bins");
        let c = casa(nome);
        perfis(&[("G", "u-1", "ana@x.com"), ("F", "u-2", "bia@y.com")]);
        c.global("G", "r");
        let _fixa = c.fixa("k-2", Some(("F", "r")), Some(("bia", "bia@y.com", "u-2")));
        c.ordem(&["claude:bia", "claude:ana teto7d=80"]);
        let bin = c.raiz.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::copy(&falsa, bin.join("claude")).unwrap();
        let sock = daemon(&c.raiz);
        let shell_antes = std::env::var_os("SHELL");
        // SAFETY: a casa (e a trava) está de pé.
        unsafe {
            std::env::set_var("KEEP_IA_CLAUDE_BIN", bin.join("claude"));
            std::env::set_var("KEEP_IA_KEEP_BIN", &keep);
            std::env::set_var("KEEP_SOCKET", &sock);
            std::env::set_var("SHELL", "/bin/sh");
            std::env::set_var("PS1", "$ ");
        }
        // Com a barra do Fable (a que segura a aba na conta só com o Fable).
        let reset = (chrono::Utc::now() + chrono::Duration::hours(24)).to_rfc3339();
        let _uso = crate::uso::testes::servidor(move |p| {
            let pct = if p.token == "G" { 85 } else { 20 };
            let corpo = format!(
                r#"{{"five_hour":{{"utilization":1}},"seven_day":{{"utilization":{pct},"resets_at":"{reset}"}},"limits":[{{"kind":"weekly_scoped","percent":5,"resets_at":"{reset}","scope":{{"model":{{"display_name":"Fable"}}}}}}]}}"#
            );
            (200, vec![], corpo)
        });
        let _ = contas::listar(true); // os donos ficam em cache
        if so_fable {
            contas::desligar("claude:ana", true, false).unwrap();
        }
        let _ = crate::uso::medir(false, None);
        let tab = daemon::nova_aba("T", Some(&c.raiz.to_string_lossy()), 160, 40).unwrap();
        assert!(tela_tem("T", tab, "$"), "o prompt do shell");
        // Presa na Ana, como pelo menu da aba.
        trocar(&Pedido { ws: "T".into(), aba: tab, para: "claude:ana".into(), ..Default::default() }).unwrap();
        assert!(tela_tem("T", tab, "FALSO claude"));
        assert_eq!((ia_da_aba(tab).conta.as_str(), ia_da_aba(tab).atual.as_deref()), ("claude:ana", Some("claude:ana")));
        depois(tab);
        // SAFETY: a casa (e a trava) está de pé.
        unsafe {
            match shell_antes {
                Some(s) => std::env::set_var("SHELL", s),
                None => std::env::remove_var("SHELL"),
            }
            std::env::remove_var("PS1");
        }
    }

    /// 05/12/2026: "mesmo com a IA3 desligada ela estava sendo usada". A aba geral de um workspace passou abas para o
    /// GPT desligado pelo `keep ia trocar --para= --por=menu`, e as abas que ficaram nele não tinham para onde ir e não
    /// diziam nada. Agora: a troca vinda de uma aba fica registrada como dela, a conta desligada recusa a aba, a que
    /// está nela e não tem para onde ir fica com o aviso no rodapé, e sai quando outra conta tem folga.
    #[test]
    fn a_conta_desligada_recusa_a_aba_e_a_que_fica_nela_e_avisada() {
        use std::sync::atomic::{AtomicU64, Ordering};
        let Some(falsa) = falsa() else {
            eprintln!("sem a IA falsa (cargo build -p keep-ia --examples): pulado");
            return;
        };
        let keep = falsa.parent().unwrap().parent().unwrap().join("keep");
        assert!(keep.is_file(), "compile o launcher: cargo build -p keep -p keep-ia --examples --bins");
        let c = casa("desligada-ponta");
        perfis(&[("G", "u-1", "ana@x.com"), ("F", "u-2", "bia@y.com")]);
        c.global("G", "r");
        let _fixa = c.fixa("k-2", Some(("F", "r")), Some(("bia", "bia@y.com", "u-2")));
        c.codex(&c.raiz.join(".codex"), "ana@x.com", "acct-1");
        let bin = c.raiz.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        for nome in ["claude", "codex"] {
            std::fs::copy(&falsa, bin.join(nome)).unwrap();
        }
        let sock = daemon(&c.raiz);
        let shell_antes = std::env::var_os("SHELL");
        // SAFETY: a casa (e a trava) está de pé.
        unsafe {
            std::env::set_var("KEEP_IA_CLAUDE_BIN", bin.join("claude"));
            std::env::set_var("KEEP_IA_CODEX_BIN", bin.join("codex"));
            std::env::set_var("KEEP_IA_KEEP_BIN", &keep);
            std::env::set_var("KEEP_SOCKET", &sock);
            std::env::set_var("SHELL", "/bin/sh");
            std::env::set_var("PS1", "$ ");
        }
        // A Ana livre; a semanal da Bia, que o teste muda, no limite.
        let semanal_da_bia = std::sync::Arc::new(AtomicU64::new(100));
        let da_bia = semanal_da_bia.clone();
        let reset = (chrono::Utc::now() + chrono::Duration::hours(24)).to_rfc3339();
        let _uso = crate::uso::testes::servidor(move |p| {
            let pct = if p.token == "F" { da_bia.load(Ordering::SeqCst) } else { 10 };
            (200, vec![], format!(r#"{{"five_hour":{{"utilization":1}},"seven_day":{{"utilization":{pct},"resets_at":"{reset}"}}}}"#))
        });
        let _ = contas::listar(true); // os donos ficam em cache
        let _ = crate::uso::medir(false, None);
        let tab = daemon::nova_aba("T", Some(&c.raiz.to_string_lossy()), 160, 40).unwrap();
        let geral = daemon::nova_aba("T", Some(&c.raiz.to_string_lossy()), 160, 40).unwrap();
        assert!(tela_tem("T", tab, "$") && tela_tem("T", geral, "$"), "os prompts");
        // Presa na Ana por uma IA de outra aba, que diz `--por=menu`: o registro diz a aba de onde veio.
        let pedido = format!("'{}' ia trocar --ws=T --aba={tab} --para=claude:ana --por=menu", keep.display());
        assert!(digita("T", geral, &pedido, true).unwrap());
        assert!(tela_tem("T", tab, "FALSO claude"), "o Claude na Ana");
        // A troca digitada acabou (a resposta dela na aba de onde veio): a trava da aba está solta para a próxima.
        assert!(tela_tem("T", geral, r#""ok":true"#), "a resposta da troca digitada");
        let ia = ia_da_aba(tab);
        assert_eq!((ia.conta.as_str(), ia.atual.as_deref()), ("claude:ana", Some("claude:ana")));
        let registro = quente::registro_do_processo(ia.pid).expect("o armazém da aba").1;
        assert_eq!(registro.escolha_por, format!("keep ia trocar, da aba T#{geral}"));

        // O GPT desligado: a troca para ele é recusada, mesmo interrompendo, e a aba segue no Claude da Ana.
        contas::desligar("gpt:principal", true, false).unwrap();
        let e = trocar(&Pedido { ws: "T".into(), aba: tab, para: "gpt:principal".into(), interromper: true, ..Default::default() })
            .unwrap_err();
        assert_eq!(e.motivo, "desligada", "{}", e.detalhe);
        assert_eq!((ia_da_aba(tab).agente.as_str(), ia_da_aba(tab).atual.as_deref()), ("claude", Some("claude:ana")));

        // A Ana desligada por inteiro, e a Bia no limite: a aba não tem para onde ir, fica, e o rodapé avisa, o mesmo
        // episódio enquanto ela estiver lá.
        contas::desligar("claude:ana", true, false).unwrap();
        contas::desligar("claude:ana", true, true).unwrap();
        let r = crate::sincronizar::rodada();
        assert_eq!(r["alteradas"].as_array().map(Vec::len), Some(0), "{r}");
        assert_eq!(ia_da_aba(tab).atual.as_deref(), Some("claude:ana"), "{r}");
        let aviso = r["aviso"].as_str().unwrap_or_default();
        assert!(aviso.starts_with(&format!("A aba T#{tab} segue na IA·1, desligada no rodapé")), "{r}");
        let episodio = r["aviso_ate"].as_f64();
        let r = crate::sincronizar::rodada();
        assert_eq!((r["aviso"].as_str(), r["aviso_ate"].as_f64()), (Some(aviso), episodio), "{r}");

        // A Bia com folga: a aba sai a quente para ela, passa a seguir a ordem, e o aviso sai.
        semanal_da_bia.store(20, Ordering::SeqCst);
        let _ = crate::uso::medir(false, Some("claude:bia"));
        let r = crate::sincronizar::rodada();
        assert_eq!(r["alteradas"].as_array().map(Vec::len), Some(1), "{r}");
        let ia = ia_da_aba(tab);
        assert_eq!((ia.conta.as_str(), ia.atual.as_deref()), ("claude:ordem", Some("claude:bia")), "{r}");
        assert!(r["aviso"].is_null(), "{r}");

        // SAFETY: a casa (e a trava) está de pé.
        unsafe {
            match shell_antes {
                Some(s) => std::env::set_var("SHELL", s),
                None => std::env::remove_var("SHELL"),
            }
            std::env::remove_var("PS1");
        }
    }

    /// Depois da troca a quente, a ponte do Chrome é reconectada na conta nova
    /// (`/mcp reconnect claude-in-chrome`) mesmo com a aba levada para outra
    /// área e com um shell em segundo plano na sessão (06/11/2026: as duas
    /// coisas faziam a rodada pular a aba para sempre, sem erro).
    #[test]
    fn a_ponte_do_chrome_reconecta_na_aba_que_mudou_de_area_e_tem_shell_no_fundo() {
        let Some(falsa) = falsa() else {
            eprintln!("sem a IA falsa (cargo build -p keep-ia --examples): pulado");
            return;
        };
        let keep = falsa.parent().unwrap().parent().unwrap().join("keep");
        assert!(keep.is_file(), "compile o launcher: cargo build -p keep -p keep-ia --examples --bins");
        let c = casa("chrome");
        perfis(&[("G", "u-1", "ana@x.com"), ("F", "u-2", "bia@y.com")]);
        c.global("G", "r");
        let _fixa = c.fixa("k-2", Some(("F", "r")), Some(("bia", "bia@y.com", "u-2")));
        let bin = c.raiz.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::copy(&falsa, bin.join("claude")).unwrap();
        let sock = daemon(&c.raiz);
        let shell_antes = std::env::var_os("SHELL");
        // SAFETY: a casa (e a trava) está de pé.
        unsafe {
            std::env::set_var("KEEP_IA_CLAUDE_BIN", bin.join("claude"));
            std::env::set_var("KEEP_IA_KEEP_BIN", &keep);
            std::env::set_var("KEEP_SOCKET", &sock);
            std::env::set_var("SHELL", "/bin/sh");
            std::env::set_var("PS1", "$ ");
        }
        let _ = contas::listar(true);
        let tab = daemon::nova_aba("T", Some(&c.raiz.to_string_lossy()), 160, 40).unwrap();
        assert!(tela_tem("T", tab, "$"), "o prompt do shell");
        let p = |para: &str| Pedido { ws: "T".into(), aba: tab, para: para.into(), ..Default::default() };
        trocar(&p("claude:ordem")).unwrap();
        assert!(tela_tem("T", tab, "FALSO claude"));
        assert_eq!(trocar(&p("claude:bia")).unwrap(), "passou para a IA·2 sem sair do Claude");
        // A aba foi levada para outra área depois da troca: o registro guarda a de antes.
        let estado = caminhos::abas().join("estado.json");
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&estado).unwrap()).unwrap();
        let mut movidas = 0;
        for r in v["abas"].as_object_mut().unwrap().values_mut().filter(|r| r["aba"] == json!(tab)) {
            assert!(r["chromePendenteDesde"].is_u64(), "a troca marca a reconexão: {r}");
            r["ws"] = json!("Outra");
            r["aba"] = json!(tab + 50);
            movidas += 1;
        }
        assert_eq!(movidas, 1, "o registro da aba: {v}");
        std::fs::write(&estado, v.to_string()).unwrap();
        // E a sessão está ociosa, com um shell em segundo plano.
        assert!(digita("T", tab, "/fundo", true).unwrap());
        assert!(tela_tem("T", tab, "Rodando em segundo plano"));
        // Antes do cache de login do Claude vencer, nada é digitado.
        assert!(crate::quente::reconectar_chrome().is_empty());
        std::thread::sleep(Duration::from_millis(crate::quente::CACHE_LOGIN_MS + 500));
        let feitas = crate::quente::reconectar_chrome();
        assert_eq!(feitas.len(), 1, "{feitas:?}");
        assert!(tela_tem("T", tab, "Feito: /mcp reconnect claude-in-chrome"), "{}", daemon::tela("T", tab).unwrap_or_default());
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&estado).unwrap()).unwrap();
        assert!(v["abas"].as_object().unwrap().values().all(|r| r.get("chromePendenteDesde").is_none_or(Value::is_null)), "{v}");
        assert!(crate::quente::reconectar_chrome().is_empty(), "uma vez só");

        // SAFETY: a casa (e a trava) está de pé.
        unsafe {
            match shell_antes {
                Some(s) => std::env::set_var("SHELL", s),
                None => std::env::remove_var("SHELL"),
            }
            std::env::remove_var("PS1");
        }
    }

    #[test]
    fn a_aba_aberta_para_o_login_fecha_quando_ele_da_certo() {
        let c = casa("fecha-login");
        let sock = daemon(&c.raiz);
        let shell_antes = std::env::var_os("SHELL");
        // SAFETY: a casa (e a trava) está de pé.
        unsafe {
            std::env::set_var("KEEP_SOCKET", &sock);
            std::env::set_var("SHELL", "/bin/sh");
            std::env::set_var("PS1", "$ ");
            // No lugar do `keep`: mostra a linha que o login receberia.
            std::env::set_var("KEEP_IA_KEEP_BIN", "/bin/echo");
            std::env::set_var("KEEP_IA_FECHAR_EM_MS", "0");
        }
        let vizinha = daemon::nova_aba("T", Some(&c.raiz.to_string_lossy()), 120, 30).unwrap();
        assert!(tela_tem("T", vizinha, "$"), "o prompt do shell");
        let tab = crate::login::abre_aba_com("T", &["ia".into(), "login".into(), "claude".into()]).unwrap();
        let marca = format!("ia login claude --fechar-aba=T:{tab}");
        assert!(tela_tem("T", tab, &marca), "{}", daemon::tela("T", tab).unwrap_or_default());
        // Outra aba nunca: só a dita, e só se existe.
        crate::login::fecha_a_propria_aba(Some("T:999"));
        crate::login::fecha_a_propria_aba(Some(&format!("T:{tab}")));
        let fechou = daemon::espera(Duration::from_secs(5), Duration::from_millis(100), || {
            let r = daemon::listar().ok()?;
            r.aba("T", tab).is_none_or(|a| a.info.finished).then_some(())
        });
        assert!(fechou.is_some(), "a aba do login continua aberta");
        assert!(daemon::listar().unwrap().aba("T", vizinha).is_some_and(|a| !a.info.finished), "a vizinha fechou junto");
        // SAFETY: a casa (e a trava) está de pé.
        unsafe {
            match shell_antes {
                Some(s) => std::env::set_var("SHELL", s),
                None => std::env::remove_var("SHELL"),
            }
            std::env::remove_var("PS1");
            std::env::remove_var("KEEP_IA_KEEP_BIN");
            std::env::remove_var("KEEP_IA_FECHAR_EM_MS");
        }
    }

    /// Um daemon do teste com o Claude falso como `claude`, e a aba nova no shell: (a aba, a pasta dos programas).
    fn aba_com_o_falso(c: &crate::contas::testes::Casa) -> Option<(u32, PathBuf)> {
        let falsa = falsa()?;
        let bin = c.raiz.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::copy(&falsa, bin.join("claude")).unwrap();
        let sock = daemon(&c.raiz);
        // SAFETY: a casa (e a trava) está de pé.
        unsafe {
            std::env::set_var("KEEP_IA_CLAUDE_BIN", bin.join("claude"));
            std::env::set_var("KEEP_SOCKET", &sock);
            std::env::set_var("SHELL", "/bin/sh");
            std::env::set_var("PS1", "$ ");
        }
        let tab = daemon::nova_aba("T", Some(&c.raiz.to_string_lossy()), 160, 40).unwrap();
        assert!(tela_tem("T", tab, "$"), "o prompt do shell");
        Some((tab, bin))
    }

    /// Sobe o Claude falso na aba, com `ambiente` na frente, e devolve a sessão dele.
    fn sobe_o_falso(tab: u32, bin: &Path, ambiente: &str) -> SessaoClaude {
        let linha = format!("{ambiente} {} --effort max", bin.join("claude").display());
        assert!(digita("T", tab, linha.trim(), true).unwrap());
        assert!(tela_tem("T", tab, "FALSO claude"));
        let s = daemon::espera(Duration::from_secs(10), Duration::from_millis(100), || claude_da_frente("T", tab)).expect("o Claude da frente");
        assert!(processos::argv(s.pid).is_some_and(|a| a.iter().any(|x| x.ends_with("claude"))), "o pid é o do Claude falso");
        s
    }

    /// Manda um comando ao Claude falso; com o menu que engole o Enter, mais um Enter.
    fn comando(tab: u32, texto: &str, engole: bool) {
        assert!(digita("T", tab, texto, true).unwrap());
        if engole {
            tecla("T", tab, b"\r").unwrap();
        }
    }

    /// A saída pelo sinal (pedido de 05/12/2026: "o keep fica mandando /exit mas isso não funciona para hibernar nem
    /// para fechar a aba"). O Claude falso tem o menu que engole o Enter, como o Claude que ainda subia: o `/exit`
    /// digitado ficaria na caixa. O sinal sai sem digitar nada; e nada que pare trabalho em segundo plano sai.
    #[test]
    fn a_saida_vai_pelo_sinal_sem_digitar_e_nunca_para_trabalho_de_fundo() {
        let c = casa("sair-sinal");
        let Some((tab, bin)) = aba_com_o_falso(&c) else {
            eprintln!("sem a IA falsa (cargo build -p keep-ia --examples): pulado");
            return;
        };
        let s = sobe_o_falso(tab, &bin, "FALSA_MENU_ENGOLE=1");

        // Um comando em segundo plano (a sessão ociosa e o rodapé limpo, como no 2.1.337): recusa, sem sinal nem tecla.
        comando(tab, "/tarefa", true);
        assert!(tela_tem("T", tab, "Comando em segundo plano"));
        let r = sai_do_claude("T", tab, false, linha::Sintaxe::Posix).unwrap_err();
        assert_eq!(r.motivo, "ocupada", "{r:?}");
        assert!(r.detalhe.contains("1 comando rodando"), "{r:?}");
        assert!(processos::vivo(s.pid), "o Claude segue de pé");
        let tarefas: Vec<u32> = processos::descendentes(s.pid)
            .into_iter()
            .filter(|&p| processos::argv(p).is_some_and(|a| a.iter().any(|x| x.contains("shell-snapshots"))))
            .collect();
        assert_eq!(tarefas.len(), 1, "a tarefa segue rodando");
        for p in tarefas {
            unsafe { libc::killpg(p as i32, libc::SIGKILL) };
        }
        let _ = daemon::espera(Duration::from_secs(5), Duration::from_millis(100), || sessoes::trabalho_de_fundo(s.pid).is_empty().then_some(()));

        // Uma tarefa agendada só da sessão (nem a sessão nem o rodapé a mostram): recusa até ela disparar.
        comando(tab, "/agendar aaaa0001 unica", true);
        assert!(tela_tem("T", tab, "Agendado."));
        let r = sai_do_claude("T", tab, false, linha::Sintaxe::Posix).unwrap_err();
        assert!(r.detalhe.contains("1 tarefa agendada"), "{r:?}");
        comando(tab, "/disparar aaaa0001", true);
        assert!(tela_tem("T", tab, "Disparou."));

        // Livre: sai pelo sinal, a sessão some do disco e a dica do `--resume` traz o id, com as opções no meio.
        sai_do_claude("T", tab, false, linha::Sintaxe::Posix).unwrap();
        assert!(!processos::vivo(s.pid));
        assert!(sessoes::sessao_claude(s.pid).is_none());
        assert!(tela_tem("T", tab, &format!("claude --effort max --resume {}", s.id)));
        assert_eq!(tela::id_na_tela(&tela_de("T", tab).0, "claude").as_deref(), Some(s.id.as_str()));
        let tela = daemon::tela("T", tab).unwrap_or_default();
        assert!(!tela.contains("/exit"), "nada de /exit na aba:\n{tela}");

        // O que demora a sair (os ganchos de fim de sessão) é esperado.
        let s = sobe_o_falso(tab, &bin, "FALSA_SAIDA_LENTA_MS=2500");
        let t0 = std::time::Instant::now();
        sai_do_claude("T", tab, false, linha::Sintaxe::Posix).unwrap();
        assert!(t0.elapsed() >= Duration::from_millis(2500) && !processos::vivo(s.pid));

        // Com `interromper`, sai mesmo com trabalho em segundo plano (a troca que a pessoa mandou interromper), e o
        // trabalho para com ele, como no Claude de verdade.
        let s = sobe_o_falso(tab, &bin, "");
        comando(tab, "/tarefa", false);
        assert!(tela_tem("T", tab, "Comando em segundo plano"));
        assert_eq!(sai_do_claude("T", tab, false, linha::Sintaxe::Posix).unwrap_err().motivo, "ocupada");
        sai_do_claude("T", tab, true, linha::Sintaxe::Posix).unwrap();
        assert!(!processos::vivo(s.pid));

        // O que não ouve o SIGTERM: o SIGKILL, com o transcrito parado.
        let s = sobe_o_falso(tab, &bin, "FALSA_SURDA=1");
        sai_do_claude("T", tab, false, linha::Sintaxe::Posix).unwrap();
        assert!(!processos::vivo(s.pid));
    }

    /// O `/exit` digitado (o caminho do Windows) que o menu engole não fica na caixa: o próximo Enter de quem estiver
    /// na aba encerraria a conversa. E com trabalho em segundo plano ele nem é digitado.
    #[test]
    fn o_exit_digitado_que_nao_pega_sai_da_caixa() {
        let c = casa("sair-exit");
        let Some((tab, bin)) = aba_com_o_falso(&c) else {
            eprintln!("sem a IA falsa (cargo build -p keep-ia --examples): pulado");
            return;
        };
        let s = sobe_o_falso(tab, &bin, "FALSA_MENU_ENGOLE=1");
        let r = sai_pelo_exit("T", tab, false, linha::Sintaxe::Posix, false).unwrap_err();
        assert!(r.detalhe.starts_with("O Claude não saiu"), "{r:?}");
        assert!(processos::vivo(s.pid));
        let caixa_vazia = daemon::espera(Duration::from_secs(5), Duration::from_millis(100), || {
            let caixa = tela_de("T", tab).0.into_iter().rev().find_map(|l| l.trim_start().strip_prefix('❯').map(|r| r.trim().to_string()));
            (caixa.as_deref() == Some("")).then_some(())
        });
        assert!(caixa_vazia.is_some(), "o /exit ficou na caixa:\n{}", daemon::tela("T", tab).unwrap_or_default());
        // A caixa vazia aceita o comando seguinte sem resto do /exit.
        comando(tab, "oi", false);
        assert!(tela_tem("T", tab, "Feito: oi"));
    }

    #[test]
    fn o_exit_sem_efeito_nao_se_repete() {
        let c = casa("sair-exit-mudo");
        let Some((tab, bin)) = aba_com_o_falso(&c) else {
            eprintln!("sem a IA falsa (cargo build -p keep-ia --examples): pulado");
            return;
        };
        let s = sobe_o_falso(tab, &bin, "FALSA_EXIT_MUDO=1");
        let exits = || daemon::tela("T", tab).unwrap_or_default().matches("/exit").count();
        let r = sai_pelo_exit("T", tab, false, linha::Sintaxe::Posix, false).unwrap_err();
        assert!(r.detalhe.starts_with("O Claude não saiu"), "{r:?}");
        assert_eq!(exits(), 1, "um /exit na tentativa");
        // As tentativas seguintes (a rodada de memória volta a cada minuto) não digitam outro.
        for _ in 0..2 {
            let r = sai_pelo_exit("T", tab, false, linha::Sintaxe::Posix, false).unwrap_err();
            assert_eq!(r.motivo, "exit-sem-efeito", "{r:?}");
        }
        assert_eq!(exits(), 1, "nenhum /exit a mais:\n{}", daemon::tela("T", tab).unwrap_or_default());
        assert!(processos::vivo(s.pid));
        // Um pedido depois dele e o /exit volta a valer, uma vez.
        comando(tab, "oi", false);
        assert!(tela_tem("T", tab, "Feito: oi"));
        let _ = sai_pelo_exit("T", tab, false, linha::Sintaxe::Posix, false);
        assert_eq!(exits(), 2);
    }
}

#[cfg(all(test, unix))]
mod pasta_de_partida {
    use super::*;
    use keep_proto::TabInfo;

    fn aba(cwd: &Path) -> daemon::Aba {
        daemon::Aba { ws: "W".into(), info: TabInfo { id: 1, cwd: cwd.to_string_lossy().into_owned(), ..TabInfo::default() } }
    }

    #[test]
    fn a_pasta_que_sumiu_vira_a_da_conversa_ou_a_casa() {
        let c = crate::contas::testes::casa("pasta-de-partida");
        let viva = c.raiz.join("projeto");
        let worktree = c.raiz.join("wt-apagada");
        std::fs::create_dir_all(&viva).unwrap();
        let projetos = c.raiz.join(".claude/projects/-x");
        std::fs::create_dir_all(&projetos).unwrap();
        std::fs::write(
            projetos.join("c-1.jsonl"),
            format!(
                "{{\"type\":\"summary\"}}\n{{\"type\":\"user\",\"cwd\":\"{}\"}}\n{{\"type\":\"user\",\"cwd\":\"{}\"}}\n",
                viva.display(),
                worktree.display()
            ),
        )
        .unwrap();
        // A pasta da aba existe: sobe onde está.
        assert_eq!(pasta_de_partida(&aba(&viva), Some("c-1")), None);
        // Sumiu: a pasta em que a conversa começou.
        assert_eq!(pasta_de_partida(&aba(&worktree), Some("c-1")), Some(viva.to_string_lossy().into_owned()));
        // Sem conversa, ou com a pasta dela também apagada: a casa.
        let casa = caminhos::casa().to_string_lossy().into_owned();
        assert_eq!(pasta_de_partida(&aba(&worktree), None), Some(casa.clone()));
        std::fs::remove_dir_all(&viva).unwrap();
        assert_eq!(pasta_de_partida(&aba(&worktree), Some("c-1")), Some(casa));
    }
}

#[cfg(test)]
mod nomes {
    use super::*;
    use crate::contas::testes::{casa, perfis};

    #[test]
    fn a_conta_se_diz_pela_posicao_na_lista_do_consumo() {
        let c = casa("nomes");
        perfis(&[("G", "u-1", "ana@x.com"), ("F", "u-2", "bia@y.com")]);
        c.global("G", "r");
        c.fixa("k-2", Some(("F", "r")), Some(("bia", "bia@y.com", "u-2")));
        c.codex(&c.raiz.join(".codex"), "ana@x.com", "acct-1");
        c.ordem(&["claude:bia", "gpt:principal", "claude:ana"]);
        let l = contas::listar(true);
        assert_eq!(contas::ordem_efetiva(&l), ["claude:bia", "gpt:principal", "claude:ana"]);
        // Claude e GPT juntos, na ordem da lista, contando de 1.
        assert_eq!(rotulo_em(&l, "claude:bia"), "IA·1");
        assert_eq!(rotulo_em(&l, "gpt:principal"), "IA·2");
        assert_eq!(rotulo_em(&l, "claude:ana"), "IA·3");
        assert_eq!(com_artigo(&l, "claude:ana"), "a IA·3");
        assert_eq!(rotulo_em(&l, SEGUIR_ORDEM), "a ordem de prioridade");
        assert_eq!(com_artigo(&l, SEGUIR_ORDEM), "a ordem de prioridade");
        assert_eq!(nome_em(&l, "claude:ninguem"), None);
        assert_eq!(rotulo_em(&l, "claude:ninguem"), "uma conta que o Keep não tem");
        // Subir uma conta na lista muda o nome dela, não a chave.
        contas::mover("claude:ana", true, "keep ia ordem").unwrap();
        let l = contas::listar(false);
        assert_eq!((rotulo_em(&l, "claude:ana"), rotulo_em(&l, "gpt:principal")), ("IA·2".into(), "IA·3".into()));
    }
}

#[cfg(test)]
mod origem {
    use super::*;

    #[test]
    fn o_app_diz_de_qual_seta_veio_e_o_resto_diz_quem_chamou() {
        let _c = crate::contas::testes::casa("origem-do-comando");
        assert_eq!(origem_do_comando(Some("menu")), "menu da aba");
        assert_eq!(origem_do_comando(Some("cabecalho")), "seta do cabeçalho do workspace");
        // Fora de uma aba do Keep (aqui, sem keepd): o programa que chamou.
        for por in [None, Some("qualquer")] {
            let o = origem_do_comando(por);
            assert!(o.starts_with("keep ia trocar, chamado por ") && o.contains("(pid "), "{o}");
        }
    }
}

#[cfg(test)]
mod desligada {
    use super::*;
    use crate::contas::testes::{casa, perfis};

    /// 05/12/2026: a aba geral de um workspace passou três abas para a IA·3, desligada no rodapé, por `keep ia trocar
    /// --para=gpt:principal --por=menu`, e a troca subiu o Codex nela.
    #[test]
    fn a_troca_para_uma_conta_desligada_e_recusada_antes_de_tocar_na_aba() {
        let c = casa("troca-desligada");
        perfis(&[("G", "u-1", "ana@x.com")]);
        c.global("G", "r");
        c.codex(&c.raiz.join(".codex"), "ana@x.com", "acct-1");
        let _ = contas::listar(true); // o dono do login global fica em cache
        contas::desligar("gpt:principal", true, false).unwrap();
        // O menu, o `--para=` de uma IA, o login que a esperava: recusados com o porquê, antes do Keep (aqui fora do
        // ar) e da aba.
        let p = Pedido { ws: "Clinica".into(), aba: 30, para: "gpt:principal".into(), por: "menu da aba".into(), ..Default::default() };
        let e = trocar(&p).unwrap_err();
        assert_eq!(e.motivo, "desligada", "{}", e.detalhe);
        assert_eq!(
            e.detalhe,
            "A IA·2 está desligada no rodapé (Consumo de IA): nenhuma conversa a usa. Para usá-la, ligue a chavinha dela; \
             até lá, escolha uma conta ligada."
        );
        // A conta que a sincronização decidisse: também.
        let s = Pedido { para: SEGUIR_ORDEM.into(), conta: Some("gpt:principal".into()), ..p.clone() };
        assert_eq!(trocar(&s).unwrap_err().motivo, "desligada");
        // Seguir a ordem com a única do Claude desligada por inteiro: nenhuma conta, e não a primeira da fila "para a
        // aba não ficar sem IA".
        contas::desligar("claude:ana", true, false).unwrap();
        contas::desligar("claude:ana", true, true).unwrap();
        let ordem = Pedido { para: SEGUIR_ORDEM.into(), ..Default::default() };
        assert_eq!(destino(&ordem, &contas::listar(false)).err().map(|r| r.motivo), Some("sem-conta".into()));
        // Religada, a troca segue adiante (e para aqui, sem o Keep no ar).
        contas::desligar("gpt:principal", false, false).unwrap();
        assert_ne!(trocar(&p).unwrap_err().motivo, "desligada");
    }
}

#[cfg(test)]
mod controles {
    use super::*;

    #[test]
    fn o_texto_com_caractere_de_controle_nao_e_digitado() {
        // Antes de olhar a aba: a recusa não depende de daemon. ^U apaga a linha do shell e solta o resto do comando.
        for ruim in ["cd '\u{15}true;touch PWNED;echo '", "a\u{3}b", "x\ny", "t\tz", "\u{1b}[200~"] {
            let e = digita("qualquer", 1, ruim, true).expect_err(ruim);
            assert!(format!("{e:?}").contains("controle"), "{e:?}");
        }
    }
}
