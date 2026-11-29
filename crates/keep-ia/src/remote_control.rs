//! As contas que nunca abrem o Remote Control (pedido de 28/11/2026).
//!
//! O Remote Control espelha a conversa no servidor, na conta da aba. O Claude Code só sabe desligá-lo por máquina
//! (`disableRemoteControl`), e o Keep põe abas de várias contas na mesma máquina: a trava vai na linha de cada Claude
//! que sobe numa conta protegida (`--settings`). Com ela o processo recusa o início automático, o `/remote-control`
//! digitado e a volta da ponte de uma conversa retomada.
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
//! No Windows as contas não são protegidas (o `keep ia remote-control` recusa): a linha do PowerShell de cada aba não
//! passa por aqui.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::contas::credencial::{self, Lido, Oauth};
use crate::contas::{self, Conta, Motor, donos};
use crate::{caminhos, processos, quente};

const OPCAO: &str = "--settings";
const CHAVE: &str = "disableRemoteControl";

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

/// Os argumentos do Claude com a trava, junto do `--settings` que eles já traziam (o último, o que o Claude usa). Um
/// que não se lê é erro: sem como pôr a trava, o Claude não sobe na conta.
pub fn travar(args: &[String]) -> Result<Vec<String>, String> {
    let (valores, resto) = separa(args);
    let mut ajustes = match valores.last().map(|v| v.trim()) {
        None => Map::new(),
        Some(v) if v.starts_with('{') => objeto(v).map_err(|e| format!("o --settings da linha não se lê ({e})"))?,
        Some(v) => caminhos::ler_texto_ate(Path::new(v), caminhos::LEITURA_MAXIMA)
            .map_err(|e| e.to_string())
            .and_then(|t| objeto(&t))
            .map_err(|e| format!("o --settings {v} não se lê ({e})"))?,
    };
    ajustes.insert(CHAVE.into(), json!(true));
    let mut novos = vec![OPCAO.to_string(), Value::Object(ajustes).to_string()];
    novos.extend(resto);
    Ok(novos)
}

/// O valor de um `--settings` sem a trava do Keep, para a próxima subida (que pode ser noutra conta): o mesmo, quando
/// não a traz; `None` quando só havia a trava.
pub fn sem_a_trava(valor: &str) -> Option<String> {
    let Some(mut m) = valor.trim_start().starts_with('{').then(|| objeto(valor).ok()).flatten() else {
        return Some(valor.to_string());
    };
    if m.remove(CHAVE).is_none() {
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
    fn a_trava_entra_na_linha_junto_do_que_a_pessoa_passava() {
        let so = r#"{"disableRemoteControl":true}"#;
        assert_eq!(travar(&v(&["--effort", "max"])).unwrap(), v(&["--settings", so, "--effort", "max"]));
        // Antes do "--" e do texto: depois dele tudo é texto.
        assert_eq!(travar(&v(&["--", "--settings"])).unwrap(), v(&["--settings", so, "--", "--settings"]));
        let junto = travar(&v(&["--settings", r#"{"a":1}"#, "-c"])).unwrap();
        assert_eq!(junto, v(&["--settings", r#"{"a":1,"disableRemoteControl":true}"#, "-c"]));
        // O que liga de volta não passa, nem numa segunda opção.
        let junto = travar(&v(&[r#"--settings={"disableRemoteControl":false}"#, "--settings", r#"{"b":2}"#])).unwrap();
        assert_eq!(junto, v(&["--settings", r#"{"b":2,"disableRemoteControl":true}"#]));
        let d = tempfile::tempdir().unwrap();
        let arq = d.path().join("meu.json");
        std::fs::write(&arq, r#"{"c":3}"#).unwrap();
        let caminho = arq.to_string_lossy().into_owned();
        assert_eq!(travar(&v(&["--settings", &caminho])).unwrap(), v(&["--settings", r#"{"c":3,"disableRemoteControl":true}"#]));
        // Sem como pôr a trava, erro: o Claude não sobe na conta.
        assert!(travar(&v(&["--settings", "/nao/existe.json"])).is_err());
        assert!(travar(&v(&["--settings", "{torto"])).is_err());
    }

    #[test]
    fn a_trava_nao_segue_para_a_proxima_subida() {
        assert_eq!(sem_a_trava(r#"{"disableRemoteControl":true}"#), None);
        assert_eq!(sem_a_trava(r#"{"a":1,"disableRemoteControl":true}"#).as_deref(), Some(r#"{"a":1}"#));
        assert_eq!(sem_a_trava(r#"{"a":1}"#).as_deref(), Some(r#"{"a":1}"#));
        assert_eq!(sem_a_trava("meu.json").as_deref(), Some("meu.json"));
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
