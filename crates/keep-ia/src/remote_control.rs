//! O Remote Control só pelo comando da pessoa (pedido de 07/12/2026), e as contas que nunca o abrem (28/11/2026).
//!
//! Todo Claude que o Keep sobe (a aba nova, o `keep nova`, a restauração, a aba que acorda, a troca de conta que reabre
//! a conversa, o `claude` digitado numa aba) vem sem o Remote Control (`linha`): `remoteControlAtStartup: false` no
//! `--settings`, por cima do "Enable Remote Control for all sessions" do `/config`; e a conversa retomada volta sem a
//! ponte que o transcrito guarda (`sem_ponte`), que o Claude Code religa ao retomar com a chave desligada ou não. Ele
//! entra quando a pessoa digita `/remote-control` (ou `claude remote-control`, `claude --remote-control`); ligado numa
//! conversa aberta, o Keep não o tira (a troca a quente segue no mesmo processo), e a conversa que o Keep reabre volta
//! sem ele. O Codex só o abre pelo `codex remote-control`, que o Keep nunca roda.
//!
//! Provado no Claude 2.1.339 (07/12/2026): com a chave desligada na linha a conversa nova sobe sem a ponte e o
//! `/remote-control` digitado a liga; a retomada religa a ponte do transcrito mesmo com a chave desligada na linha ou
//! no projeto, e a linha que o próprio Claude grava no "Disconnect this session" (`bridgeSessionId` vazio) a desfaz.
//! O Claude lê só o último `--settings` da linha: o do Keep leva junto o que a pessoa passava.
//!
//! Uma conta protegida nunca abre o Remote Control. O Claude Code só sabe desligá-lo por máquina
//! (`disableRemoteControl`), e o Keep põe abas de várias contas na mesma máquina: a trava vai na linha de cada Claude
//! que sobe numa conta protegida (`--settings`). Com ela o processo recusa também o `/remote-control` digitado.
//!
//! Provado no Claude 2.1.332: o conteúdo do `--settings` fica o da subida (regravar o arquivo não muda nada num Claude
//! aberto), e a chave não derruba uma ponte já aberta. Por isso um Claude que subiu sem a trava não recebe a conta
//! protegida a quente (`quente::REABRIR`): a conversa é reaberta com ela, com a aba parada (`trocar`). O que já está
//! numa conta protegida sem a trava (subiu antes de a conta entrar na lista, ou ganhou a conta por um `/login`) é
//! reaberto pela sincronização.
//!
//! A lista é da pessoa: `<estado>/contas-sem-remote-control.json` (`keep ia remote-control desligar <chave>`). Um
//! arquivo que não se lê protege todas as contas: na dúvida, sem ponte.
//!
//! No Windows as contas não são protegidas (o `keep ia remote-control` recusa), e o `--settings` do Keep vai num
//! arquivo: um argumento com aspas não passa por um atalho `.cmd` do npm.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::contas::credencial::{self, Lido, Oauth};
use crate::contas::{self, Conta, Motor, donos};
use crate::{caminhos, processos, quente, sessoes, tela};

const OPCAO: &str = "--settings";
const CHAVE: &str = "disableRemoteControl";
/// A chave do Claude Code que abre o Remote Control em toda conversa nova (o "Enable Remote Control for all sessions").
const AO_SUBIR: &str = "remoteControlAtStartup";
/// O começo do nome do arquivo com o `--settings` do Keep, no Windows (`<estado>/<isto><hash>.json`).
const ARQUIVO_DOS_AJUSTES: &str = "claude-ajustes-do-keep-";

fn arquivo() -> PathBuf {
    caminhos::estado().join("contas-sem-remote-control.json")
}

/// O que nomeia as contas protegidas: as chaves, o dono e o e-mail de cada uma.
fn ler() -> Result<BTreeSet<String>, String> {
    let caminho = arquivo();
    match std::fs::read(&caminho) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| format!("{} não se lê ({e})", caminho.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeSet::new()),
        Err(e) => Err(format!("{} não se lê ({e})", caminho.display())),
    }
}

fn nomes(c: &Conta) -> Vec<String> {
    c.chaves().into_iter().chain([c.key.clone()]).chain(c.email.clone()).collect()
}

/// Se a conta nunca abre o Remote Control; o erro é o da lista que não se lê.
pub fn conferir(conta: &Conta) -> Result<bool, String> {
    if !cfg!(unix) || conta.engine != Motor::Claude {
        return Ok(false);
    }
    ler().map(|l| nomes(conta).iter().any(|n| l.contains(n)))
}

/// O mesmo para quem sobe um Claude: com a lista ilegível, ele sobe com a trava.
pub fn protegida(conta: &Conta) -> bool {
    conferir(conta).unwrap_or(true)
}

/// Se o login que um Claude usaria com este ambiente é de uma conta protegida: o armazém posto na variável, ou o login
/// global da máquina. Um token que o Keep ainda não conhece é perguntado ao servidor; um login que ninguém sabe de quem
/// é conta como protegido: na dúvida, sem ponte.
pub fn do_login(pasta: Option<&Path>) -> bool {
    if !cfg!(unix) || ler().is_ok_and(|l| l.is_empty()) {
        return false;
    }
    let anotado = pasta.and_then(|p| {
        quente::registro_da_pasta(p).map(|(_, r)| r.dono).or_else(|| contas::ler_metadados(p).map(|m| m.uuid))
    });
    let dono = anotado.filter(|d| !d.is_empty()).or_else(|| {
        let Lido::Ok(login) = pasta.map_or_else(credencial::global, credencial::fixa) else { return None };
        donos::dono(&Oauth::de(&login)?.acesso?, true).map(|d| d.uuid)
    });
    let Some(dono) = dono else { return true };
    contas::listar(false)
        .iter()
        .find(|c| c.engine == Motor::Claude && c.key == dono)
        .map_or_else(|| ler().map_or(true, |l| l.contains(&dono)), protegida)
}

/// Protege a conta `chave` (`desligar`) ou deixa de protegê-la. Devolve os nomes da lista depois da mudança.
pub fn mudar(chave: &str, desligar: bool) -> Result<BTreeSet<String>, String> {
    if !cfg!(unix) {
        return Err("no Windows o Keep não tira o Remote Control de uma conta".into());
    }
    let lista = contas::listar(false);
    let conta = contas::achar(&lista, chave)
        .filter(|c| c.engine == Motor::Claude)
        .ok_or_else(|| format!("não há conta do Claude {chave}"))?;
    let mut l = ler()?;
    for n in nomes(conta) {
        l.remove(&n);
    }
    if desligar {
        l.extend(nomes(conta));
    }
    grava(&arquivo(), &l)?;
    Ok(l)
}

fn grava(caminho: &Path, v: &impl Serialize) -> Result<(), String> {
    if let Some(dir) = caminho.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    caminhos::grava_privado(caminho, &serde_json::to_vec(v).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

// ----------------------------------------------------------------- a trava na linha

/// Os `--settings` de uma linha, e a linha sem eles.
fn separa(args: &[String]) -> (Vec<String>, Vec<String>) {
    let (mut valores, mut resto) = (Vec::new(), Vec::new());
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        i += 1;
        if a == "--" {
            resto.extend_from_slice(&args[i - 1..]);
            break;
        }
        if a == OPCAO {
            valores.extend(args.get(i).cloned());
            i += 1;
        } else if let Some(v) = a.strip_prefix(OPCAO).and_then(|v| v.strip_prefix('=')) {
            valores.push(v.to_string());
        } else {
            resto.push(a.clone());
        }
    }
    (valores, resto)
}

fn objeto(texto: &str) -> Result<Map<String, Value>, String> {
    serde_json::from_str(texto).map_err(|e| e.to_string())
}

/// O que a linha passa no `--settings` (o último, o que o Claude lê), e a linha sem nenhum. Um que não se lê é erro.
pub fn ajustes_da_linha(args: &[String]) -> Result<(Map<String, Value>, Vec<String>), String> {
    let (valores, resto) = separa(args);
    let ajustes = match valores.last().map(|v| v.trim()) {
        None => Map::new(),
        Some(v) if v.starts_with('{') => objeto(v).map_err(|e| format!("o --settings da linha não se lê ({e})"))?,
        Some(v) => caminhos::ler_texto_ate(Path::new(v), caminhos::LEITURA_MAXIMA)
            .map_err(|e| e.to_string())
            .and_then(|t| objeto(&t))
            .map_err(|e| format!("o --settings {v} não se lê ({e})"))?,
    };
    Ok((ajustes, resto))
}

/// Os argumentos de um Claude que o Keep sobe: o Remote Control desligado na subida e, numa conta protegida
/// (`protegida`), também a trava; junto do `--settings` que eles já traziam. Um que não se lê é erro: sem como pôr o
/// ajuste, o Claude não sobe.
pub fn linha(args: &[String], protegida: bool) -> Result<Vec<String>, String> {
    let (mut ajustes, resto) = ajustes_da_linha(args)?;
    ajustes.insert(AO_SUBIR.into(), json!(false));
    if protegida {
        ajustes.insert(CHAVE.into(), json!(true));
    }
    let valor = if cfg!(windows) { em_arquivo(&ajustes)? } else { Value::Object(ajustes).to_string() };
    let mut novos = vec![OPCAO.to_string(), valor];
    novos.extend(resto);
    Ok(novos)
}

/// Os ajustes num arquivo do estado do Keep, um por conteúdo; devolve o caminho.
fn em_arquivo(ajustes: &Map<String, Value>) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    let texto = Value::Object(ajustes.clone()).to_string();
    let hash: String = Sha256::digest(texto.as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect();
    let caminho = caminhos::estado().join(format!("{ARQUIVO_DOS_AJUSTES}{hash}.json"));
    if caminhos::ler_texto_ate(&caminho, caminhos::LEITURA_MAXIMA).ok().as_deref() != Some(texto.as_str()) {
        caminhos::grava_privado(&caminho, texto.as_bytes()).map_err(|e| format!("não gravei {} ({e})", caminho.display()))?;
    }
    Ok(caminho.to_string_lossy().into_owned())
}

/// O valor de um `--settings` sem o que o Keep põe nele, para a próxima subida (que pode ser noutra conta): o mesmo,
/// quando não traz nada do Keep; `None` quando só havia o do Keep. O arquivo do Keep (Windows) vira o JSON do que
/// sobra dele.
pub fn sem_a_trava(valor: &str) -> Option<String> {
    let nosso = Path::new(valor).file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(ARQUIVO_DOS_AJUSTES));
    let texto = if nosso { caminhos::ler_texto_ate(Path::new(valor), caminhos::LEITURA_MAXIMA).ok()? } else { valor.to_string() };
    let Some(mut m) = texto.trim_start().starts_with('{').then(|| objeto(&texto).ok()).flatten() else {
        return (!nosso).then(|| valor.to_string());
    };
    let tinha = m.remove(CHAVE).is_some() | m.remove(AO_SUBIR).is_some();
    if !tinha && !nosso {
        return Some(valor.to_string());
    }
    (!m.is_empty()).then(|| Value::Object(m).to_string())
}

/// Se o Claude `pid` subiu com a trava. Sem como ler a linha dele, não.
pub fn travado(pid: u32) -> bool {
    processos::argv(pid).is_some_and(|argv| {
        let (valores, _) = separa(&argv);
        valores.last().and_then(|v| objeto(v).ok()).is_some_and(|m| m.get(CHAVE) == Some(&json!(true)))
    })
}

// --------------------------------------------------------- a ponte da conversa retomada

/// Se a última ponte do Remote Control gravada no transcrito está de pé. Sem achá-la no trecho que se lê de um
/// transcrito grande, de pé: a linha a mais (`sem_ponte`) não muda nada numa conversa que não tinha ponte.
fn ponte_de_pe(transcrito: &Path) -> bool {
    const PONTE: &[u8] = b"\"bridge-session\"";
    let mut achada = None;
    let inteiro = sessoes::linhas_de_tras(transcrito, |linha| {
        if !linha.windows(PONTE.len()).any(|w| w == PONTE) {
            return true;
        }
        let Ok(d) = serde_json::from_slice::<Value>(linha) else { return true };
        if d.get("type").and_then(Value::as_str) != Some("bridge-session") {
            return true;
        }
        achada = Some(d.get("bridgeSessionId").and_then(Value::as_str).is_some_and(|s| !s.is_empty()));
        false
    });
    achada.unwrap_or(!inteiro)
}

/// A conversa `conversa` do Claude volta sem a ponte do Remote Control que tinha: ao retomá-la, o Claude Code religa a
/// ponte gravada no transcrito, e a linha que ele mesmo grava no "Disconnect this session" desfaz isso. O
/// `/remote-control` digitado depois liga de novo. Nada muda numa conversa aberta noutro processo (a ponte dela é de
/// quem a ligou) nem numa sem ponte.
pub fn sem_ponte(conversa: &str) {
    if !tela::e_uuid(conversa) || sessoes::sessao_viva(conversa).is_some() {
        return;
    }
    let linha = format!(r#"{{"type":"bridge-session","sessionId":"{conversa}","bridgeSessionId":"","lastSequenceNum":0}}"#);
    for t in sessoes::transcritos_claude(conversa) {
        if ponte_de_pe(&t) {
            if let Err(e) = acrescenta(&t, &linha) {
                eprintln!("Keep: não tirei a ponte do Remote Control de {} ({e}).", t.display());
            }
        }
    }
}

/// O mesmo para o `claude` digitado numa aba (`keep ia rodar`): a conversa do `--resume <id>` ou, no `--continue`, a
/// mais recente da `pasta`, como o Claude a escolhe.
// shortcut: o `--resume` sem id (a lista) e o `--from-pr` escolhem a conversa dentro do Claude, e a dela pode voltar com a
// ponte que já tinha; resolver quando o Claude Code tiver como retomar sem a ponte.
pub fn sem_ponte_na_linha(args: &[String], pasta: &Path) {
    let continua = args.iter().take_while(|a| *a != "--").any(|a| a == "-c" || a == "--continue");
    let conversa = if continua { mais_recente(pasta) } else { sessoes::id_claude_do_argv(args) };
    if let Some(c) = conversa {
        sem_ponte(&c);
    }
}

/// A conversa mais recente da pasta que não está aberta: a que o `claude --continue` retoma.
fn mais_recente(pasta: &Path) -> Option<String> {
    let projetos = caminhos::claude().join("projects");
    let vivas: Vec<String> = sessoes::sessoes_vivas().into_iter().map(|s| s.id).collect();
    crate::confinar::pastas_exatas_do_claude(pasta)
        .into_iter()
        .flat_map(|nome| std::fs::read_dir(projetos.join(nome)).into_iter().flatten().flatten())
        .filter_map(|e| {
            let p = e.path();
            let id = p.file_stem()?.to_str()?.to_string();
            let quando = e.metadata().ok().filter(|m| m.is_file())?.modified().ok()?;
            (p.extension()? == "jsonl" && tela::e_uuid(&id) && !vivas.contains(&id)).then_some((quando, id))
        })
        .max()
        .map(|(_, id)| id)
}

/// Uma linha no fim do arquivo, numa escrita só, depois de fechar a última se ela ficou sem o fim.
fn acrescenta(caminho: &Path, linha: &str) -> std::io::Result<()> {
    let mut f = std::fs::OpenOptions::new().read(true).append(true).open(caminho)?;
    let tamanho = f.seek(SeekFrom::End(0))?;
    let mut ultimo = [b'\n'];
    if tamanho > 0 {
        f.seek(SeekFrom::Start(tamanho - 1))?;
        f.read_exact(&mut ultimo)?;
    }
    let antes = if ultimo[0] == b'\n' { "" } else { "\n" };
    f.write_all(format!("{antes}{linha}\n").as_bytes())
}

// -------------------------------------------------------------- a conversa reaberta

/// Uma conversa que o Keep reabriu para pôr a trava: desde quando (ms) o Claude dela estava aberto antes disso.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct Reaberta {
    inicio: u64,
    em: u64,
}

/// Depois disto a reabertura não conta mais para ninguém (ms).
const LEMBRA_MS: u64 = 24 * 3600 * 1000;

fn arquivo_das_reabertas() -> PathBuf {
    caminhos::estado().join("conversas-reabertas.json")
}

fn reabertas() -> BTreeMap<String, Reaberta> {
    std::fs::read(arquivo_das_reabertas()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// A conversa vai ser reaberta: a parada de antes (o limite, a queda) continua sendo desta abertura para o `keep
/// continuar`, como seria na troca a quente.
pub fn anotar_reabertura(conversa: &str, inicio: u64) {
    let em = donos::agora_ms();
    let mut r = reabertas();
    r.retain(|_, x| em.saturating_sub(x.em) < LEMBRA_MS);
    let inicio = r.get(conversa).map_or(inicio, |x| x.inicio.min(inicio));
    r.insert(conversa.to_string(), Reaberta { inicio, em });
    let _ = grava(&arquivo_das_reabertas(), &r);
}

/// Desde quando a conversa está aberta, contando a abertura de antes de o Keep reabri-la: o processo `inicio` (ms) tem
/// de ter nascido logo depois da reabertura.
pub fn aberta_desde(conversa: &str, inicio: u64) -> u64 {
    match reabertas().get(conversa) {
        Some(r) if inicio >= r.em && inicio - r.em < 2 * 60_000 => r.inicio.min(inicio),
        _ => inicio,
    }
}

/// `keep ia remote-control [desligar|ligar <chave>]`.
pub fn cli(a: &crate::cli::Args) -> i32 {
    use crate::cli::{recusa, responde, uso_errado};
    let feito = match (a.posicoes.get(1).map(String::as_str), a.posicoes.get(2)) {
        (None, _) => ler(),
        (Some(acao @ ("desligar" | "ligar")), Some(chave)) => mudar(chave, acao == "desligar"),
        _ => return uso_errado("keep ia remote-control [desligar|ligar <chave>]"),
    };
    match feito {
        Ok(_) => {
            let lista = contas::listar(false);
            let chaves: Vec<&String> = lista.iter().filter(|c| protegida(c)).map(|c| &c.order_key).collect();
            responde(json!({ "ok": true, "desligadas": chaves }))
        }
        Err(detalhe) => responde(recusa("erro", &detalhe)),
    }
}

#[cfg(all(test, unix))]
mod testes {
    use super::*;
    use crate::contas::testes::{casa, perfis};

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    /// Ana (no login global) e Bia (numa pasta fixa).
    fn contas_de(nome: &str) -> (crate::contas::testes::Casa, Vec<Conta>) {
        let c = casa(nome);
        perfis(&[("G", "u-1", "ana@x.com"), ("F", "u-2", "bia@y.com")]);
        c.global("G", "rG");
        c.fixa("k-2", Some(("F", "rF")), Some(("bia", "bia@y.com", "u-2")));
        let lista = contas::listar(true);
        (c, lista)
    }

    /// O token do login global renovado por outro programa, que o Keep ainda não viu.
    #[test]
    fn o_login_global_que_o_keep_nao_conhece_e_perguntado_e_na_duvida_protegido() {
        let c = casa("rc-global");
        perfis(&[("G", "u-1", "ana@x.com"), ("N", "u-1", "ana@x.com"), ("O", "u-9", "eva@z.com")]);
        c.fixa("k-1", Some(("F", "rF")), Some(("ana", "ana@x.com", "u-1")));
        c.fixa("k-2", Some(("F2", "rF2")), Some(("bia", "bia@y.com", "u-2")));
        c.global("X", "rX");
        assert!(!do_login(None), "sem lista, nem o que ninguém sabe de quem é");
        c.global("G", "rG");
        mudar("claude:bia", true).unwrap();
        assert!(!do_login(None), "a Ana não é da lista");
        mudar("claude:bia", false).unwrap();
        mudar("claude:ana", true).unwrap();
        c.global("N", "rN");
        assert!(do_login(None), "a Ana, com o token novo");
        mudar("claude:ana", false).unwrap();
        mudar("claude:bia", true).unwrap();
        c.global("X", "rX");
        assert!(do_login(None), "um token que o servidor não diz de quem é");
        // De uma conta que o Keep não tem: vale o que a lista disser do dono.
        let fora = c.fixa("../outro-login", Some(("O", "rO")), None);
        assert!(!do_login(Some(&fora)));
        std::fs::write(arquivo(), r#"["u-9"]"#).unwrap();
        assert!(do_login(Some(&fora)));
    }

    #[test]
    fn so_a_conta_da_lista_e_protegida_e_a_lista_ilegivel_protege_todas() {
        let (_c, lista) = contas_de("rc-lista");
        let de = |chave: &str| protegida(contas::achar(&lista, chave).unwrap());
        assert!(!de("claude:ana") && !de("claude:bia"), "sem lista, nenhuma");
        mudar("claude:bia", true).unwrap();
        assert!(de("claude:bia") && !de("claude:ana"));
        // O dono basta: o apelido pode mudar.
        std::fs::write(arquivo(), r#"["u-2"]"#).unwrap();
        assert!(de("claude:bia") && !de("claude:ana"));
        assert!(!do_login(None), "o login global é da Ana");
        assert!(do_login(Some(&caminhos::fixas().join("k-2"))), "a pasta fixa é da Bia");
        mudar("claude:ana", true).unwrap();
        assert!(do_login(None));
        mudar("claude:ana", false).unwrap();
        mudar("claude:bia", false).unwrap();
        assert!(!de("claude:bia") && !do_login(None));
        assert!(mudar("gpt:principal", true).is_err() && mudar("claude:ninguem", true).is_err());
        // Na dúvida, sem ponte.
        std::fs::write(arquivo(), "{").unwrap();
        assert!(de("claude:ana") && de("claude:bia") && do_login(None));
        assert!(mudar("claude:bia", true).is_err(), "um arquivo que não se lê não é regravado por cima");
    }

    #[test]
    fn todo_claude_sobe_sem_o_remote_control_e_a_conta_protegida_tambem_com_a_trava() {
        let sem = r#"{"remoteControlAtStartup":false}"#;
        let so = r#"{"disableRemoteControl":true,"remoteControlAtStartup":false}"#;
        assert_eq!(linha(&v(&["--effort", "max"]), false).unwrap(), v(&["--settings", sem, "--effort", "max"]));
        assert_eq!(linha(&v(&["--effort", "max"]), true).unwrap(), v(&["--settings", so, "--effort", "max"]));
        // Antes do "--" e do texto: depois dele tudo é texto.
        assert_eq!(linha(&v(&["--", "--settings"]), true).unwrap(), v(&["--settings", so, "--", "--settings"]));
        let junto = linha(&v(&["--settings", r#"{"a":1}"#, "-c"]), true).unwrap();
        assert_eq!(junto, v(&["--settings", r#"{"a":1,"disableRemoteControl":true,"remoteControlAtStartup":false}"#, "-c"]));
        // O que liga de volta não passa, nem numa segunda opção, nem na preferência da pessoa.
        let junto = linha(&v(&[r#"--settings={"disableRemoteControl":false}"#, "--settings", r#"{"b":2}"#]), true).unwrap();
        assert_eq!(junto, v(&["--settings", r#"{"b":2,"disableRemoteControl":true,"remoteControlAtStartup":false}"#]));
        let ligado = linha(&v(&["--settings", r#"{"remoteControlAtStartup":true,"b":2}"#]), false).unwrap();
        assert_eq!(ligado, v(&["--settings", r#"{"b":2,"remoteControlAtStartup":false}"#]));
        let d = tempfile::tempdir().unwrap();
        let arq = d.path().join("meu.json");
        std::fs::write(&arq, r#"{"c":3}"#).unwrap();
        let caminho = arq.to_string_lossy().into_owned();
        assert_eq!(linha(&v(&["--settings", &caminho]), false).unwrap(), v(&["--settings", r#"{"c":3,"remoteControlAtStartup":false}"#]));
        // Sem como pôr o ajuste, erro: o Claude não sobe.
        for protegida in [false, true] {
            assert!(linha(&v(&["--settings", "/nao/existe.json"]), protegida).is_err());
            assert!(linha(&v(&["--settings", "{torto"]), protegida).is_err());
        }
    }

    #[test]
    fn o_ajuste_do_keep_nao_segue_para_a_proxima_subida() {
        assert_eq!(sem_a_trava(r#"{"disableRemoteControl":true}"#), None);
        assert_eq!(sem_a_trava(r#"{"remoteControlAtStartup":false}"#), None);
        assert_eq!(sem_a_trava(r#"{"a":1,"disableRemoteControl":true,"remoteControlAtStartup":false}"#).as_deref(), Some(r#"{"a":1}"#));
        assert_eq!(sem_a_trava(r#"{"a":1}"#).as_deref(), Some(r#"{"a":1}"#));
        assert_eq!(sem_a_trava("meu.json").as_deref(), Some("meu.json"));
    }

    /// O `--settings` do Keep no Windows vai num arquivo (um por conteúdo), e o que é da pessoa sai dele para a
    /// próxima subida.
    #[test]
    fn o_arquivo_dos_ajustes_do_windows() {
        let _c = casa("rc-arquivo");
        let ajustes = |t: &str| objeto(t).unwrap();
        let um = em_arquivo(&ajustes(r#"{"a":1,"remoteControlAtStartup":false}"#)).unwrap();
        assert!(Path::new(&um).starts_with(caminhos::estado()), "{um}");
        assert_eq!(std::fs::read_to_string(&um).unwrap(), r#"{"a":1,"remoteControlAtStartup":false}"#);
        assert_eq!(em_arquivo(&ajustes(r#"{"a":1,"remoteControlAtStartup":false}"#)).unwrap(), um, "o mesmo conteúdo, o mesmo arquivo");
        let so_o_keep = em_arquivo(&ajustes(r#"{"remoteControlAtStartup":false}"#)).unwrap();
        assert_ne!(so_o_keep, um);
        assert_eq!(sem_a_trava(&um).as_deref(), Some(r#"{"a":1}"#));
        assert_eq!(sem_a_trava(&so_o_keep), None);
        // O que o Claude lê dele é o que estava na linha.
        assert_eq!(ajustes_da_linha(&v(&["--settings", &um, "-c"])).unwrap(), (ajustes(r#"{"a":1,"remoteControlAtStartup":false}"#), v(&["-c"])));
    }

    /// Uma conversa do Claude com o transcrito dado (linhas JSON), onde o Claude a guarda.
    fn conversa(id: &str, linhas: &[&str]) -> PathBuf {
        let p = caminhos::claude().join("projects/-pasta").join(format!("{id}.jsonl"));
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, linhas.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap();
        p
    }

    fn ponte(id: &str, ponte: &str) -> String {
        format!(r#"{{"type":"bridge-session","sessionId":"{id}","bridgeSessionId":"{ponte}","lastSequenceNum":0}}"#)
    }

    const FALA: &str = r#"{"type":"user","message":{"role":"user","content":"oi"}}"#;

    #[test]
    fn a_conversa_retomada_volta_sem_a_ponte_que_tinha() {
        let _c = casa("rc-ponte");
        let id = "9e2fff2d-f449-4d5f-998f-1b3495689c61";
        let ligada = ponte(id, "cse_01ABC");
        let t = conversa(id, &[FALA, &ligada]);
        sem_ponte(id);
        let texto = std::fs::read_to_string(&t).unwrap();
        assert_eq!(texto, format!("{FALA}\n{ligada}\n{}\n", ponte(id, "")), "a linha do \"Disconnect this session\"");
        // Já sem ponte, nada a mais.
        sem_ponte(id);
        assert_eq!(std::fs::read_to_string(&t).unwrap(), texto);
        // Uma conversa que nunca teve ponte fica como estava; a última linha sem o fim ganha o dela antes.
        let outra = "0d8e3d2c-6b0c-4f6e-9a55-3c1f7e2b9a10";
        let t2 = conversa(outra, &[FALA]);
        sem_ponte(outra);
        assert_eq!(std::fs::read_to_string(&t2).unwrap(), format!("{FALA}\n"));
        std::fs::write(&t2, format!("{FALA}\n{}\n{{\"type\":\"user\"", ponte(outra, "cse_02"))).unwrap();
        sem_ponte(outra);
        assert!(std::fs::read_to_string(&t2).unwrap().ends_with(&format!("{{\"type\":\"user\"\n{}\n", ponte(outra, ""))));
        // Um id que não é de conversa não mexe em nada.
        sem_ponte("../x");
    }

    #[test]
    fn a_conversa_aberta_noutro_processo_fica_com_a_ponte_dela() {
        let _c = casa("rc-viva");
        let id = "1b4c5d6e-7f80-4912-a3b4-c5d6e7f80912";
        let ligada = ponte(id, "cse_viva");
        let t = conversa(id, &[FALA, &ligada]);
        // Este processo, como o Claude que roda a conversa (a sessão que ele anota).
        let pid = std::process::id();
        let nasceu = processos::um(pid).unwrap().inicio_ms;
        let quando = chrono::DateTime::from_timestamp((nasceu / 1000) as i64, 0).unwrap().format("%a %b %e %H:%M:%S %Y");
        let sessoes = caminhos::claude().join("sessions");
        std::fs::create_dir_all(&sessoes).unwrap();
        std::fs::write(sessoes.join(format!("{pid}.json")), format!(r#"{{"pid":{pid},"sessionId":"{id}","procStart":"{quando}"}}"#))
            .unwrap();
        sem_ponte(id);
        assert_eq!(std::fs::read_to_string(&t).unwrap(), format!("{FALA}\n{ligada}\n"));
        std::fs::remove_file(sessoes.join(format!("{pid}.json"))).unwrap();
        sem_ponte(id);
        assert!(std::fs::read_to_string(&t).unwrap().ends_with(&format!("{}\n", ponte(id, ""))));
    }

    /// O `claude` digitado numa aba: a conversa do `--resume <id>` e, no `--continue`, a mais recente da pasta.
    #[test]
    fn o_claude_digitado_retoma_sem_a_ponte() {
        let _c = casa("rc-digitado");
        let d = tempfile::tempdir().unwrap();
        let pasta = d.path().canonicalize().unwrap();
        let nome = crate::confinar::pastas_exatas_do_claude(&pasta).remove(0);
        let na_pasta = |id: &str| {
            let p = caminhos::claude().join("projects").join(&nome).join(format!("{id}.jsonl"));
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, format!("{FALA}\n{}\n", ponte(id, "cse_x"))).unwrap();
            p
        };
        let (velha, nova, por_id) =
            ("aaaaaaaa-0000-4000-8000-000000000001", "aaaaaaaa-0000-4000-8000-000000000002", "aaaaaaaa-0000-4000-8000-000000000003");
        let tv = na_pasta(velha);
        std::thread::sleep(std::time::Duration::from_millis(20));
        let tn = na_pasta(nova);
        let tr = na_pasta(por_id);
        // A do --resume tem de ser mais velha que a nova, senão a nova não seria a mais recente.
        let antes = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
        std::fs::File::options().write(true).open(&tr).unwrap().set_modified(antes).unwrap();
        std::fs::File::options().write(true).open(&tv).unwrap().set_modified(antes).unwrap();
        let desligada = |t: &Path| std::fs::read_to_string(t).unwrap().trim_end().ends_with(r#""bridgeSessionId":"","lastSequenceNum":0}"#);
        sem_ponte_na_linha(&v(&["--effort", "max", "-c"]), &pasta);
        assert!(desligada(&tn), "a mais recente");
        assert!(!desligada(&tv) && !desligada(&tr), "só ela");
        sem_ponte_na_linha(&v(&["-r", por_id]), &pasta);
        assert!(desligada(&tr));
        sem_ponte_na_linha(&v(&[&format!("--resume={velha}")]), &pasta);
        assert!(desligada(&tv));
        // Sem retomada nenhuma, nada.
        let outra = na_pasta("aaaaaaaa-0000-4000-8000-000000000004");
        let antes = std::fs::read_to_string(&outra).unwrap();
        sem_ponte_na_linha(&v(&["--effort", "max", "--", "-c"]), &pasta);
        assert_eq!(std::fs::read_to_string(&outra).unwrap(), antes, "o -c depois do -- é texto");
    }

    #[test]
    fn a_conversa_reaberta_conta_desde_a_abertura_de_antes() {
        let _c = casa("rc-reaberta");
        let agora = donos::agora_ms();
        anotar_reabertura("conv", agora - 60_000);
        // O Claude que nasceu logo depois da reabertura é a continuação do de antes.
        assert_eq!(aberta_desde("conv", agora + 3_000), agora - 60_000);
        // Um que nasceu antes dela, ou muito depois, é dele mesmo; a de outra conversa também.
        assert_eq!(aberta_desde("conv", agora - 1_000), agora - 1_000);
        assert_eq!(aberta_desde("conv", agora + 3_600_000), agora + 3_600_000);
        assert_eq!(aberta_desde("outra", agora + 3_000), agora + 3_000);
    }
}
