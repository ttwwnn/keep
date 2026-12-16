//! `keep ia conta-da-aba`: diz ao Claude de uma aba em que conta ele roda.
//!
//! A troca a quente (`quente.rs`) muda só o armazém da aba; o
//! `~/.claude.json` (o `oauthAccount` que o `/status` mostra) é o login
//! global da máquina e não acompanha. Perguntado em que conta está, o Claude
//! lia esse arquivo e dizia a conta global (13/10/2026: a aba na IA·2 disse
//! "assinaturas" e mandou trocar a extensão do Chrome para ela).
//!
//! Com `--gancho` é o `UserPromptSubmit` do Claude Code: lê o JSON do evento
//! na entrada e, quando a conta da aba não é a do login global — ou mudou
//! desde o último aviso nesta conversa —, devolve o aviso como contexto
//! adicional. Sem `--gancho`, imprime a linha (para quem perguntar à mão).
//! Num aviso automático (tarefa em segundo plano, mensagem de outra sessão)
//! só fala quando a conta mudou: eram 7.681 linhas por semana, quase todas
//! repetidas (28/11/2026).
//!
//! O mesmo gancho conta, uma vez por conversa, os nomes das senhas guardadas pela chave Senha do topo (`senha`).
//!
//! E leva a toda aba do Keep a regra de economia de testes e revisões (`economia`), uma vez por conversa e de novo
//! depois de compactar.
//!
//! O mesmo gancho leva à aba geral do workspace (`geral`) o papel dela e o que
//! aconteceu nas outras abas desde a mensagem anterior: já instalado nos dois
//! sistemas, não pede gancho novo no settings.json.
//!
//! E solta a espera que a aba declarou (`keep estado --nivel bloqueado`) quando a pessoa lhe manda mensagem: a aba
//! respondida não fica em laranja à espera de o Claude lembrar de trocar o estado (pedido de 15/12/2026).

use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::contas::{self, Motor};
use crate::{caminhos, quente, trocar};

const VAR: &str = "CLAUDE_SECURESTORAGE_CONFIG_DIR";

/// A conta do Claude desta aba: o dono, o nome na lista ("IA·2") e o e-mail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DaAba {
    pub dono: String,
    pub nome: String,
    pub email: Option<String>,
    pub chrome_pendente: bool,
}

/// A conta do armazém `pasta`, se ela é o armazém de uma aba.
pub fn da_pasta(pasta: &Path) -> Option<DaAba> {
    let (_, r) = quente::registro_da_pasta(pasta)?;
    if r.dono.is_empty() {
        return None;
    }
    let lista = contas::listar(false);
    let conta = lista.iter().find(|c| c.engine == Motor::Claude && c.key == r.dono);
    let chave = conta.map(|c| c.order_key.clone()).unwrap_or(r.conta.clone());
    Some(DaAba {
        dono: r.dono.clone(),
        nome: trocar::rotulo_em(&lista, &chave),
        email: conta.and_then(|c| c.email.clone()),
        chrome_pendente: r.chrome_pendente_desde.is_some(),
    })
}

/// O dono da conta em que o Claude desta aba roda: a do armazém dela, senão a do login global.
pub fn dono_da_aba() -> Option<String> {
    match std::env::var_os(VAR).filter(|v| !v.is_empty()) {
        Some(pasta) => da_pasta(Path::new(&pasta)).map(|c| c.dono),
        None => dono_global(),
    }
}

/// O dono do login global: o `oauthAccount` do `~/.claude.json`.
fn dono_global() -> Option<String> {
    let dir = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|v| !v.is_empty()).map(PathBuf::from);
    let arquivo = match dir {
        Some(d) => d.join(".claude.json"),
        None => caminhos::casa().join(".claude.json"),
    };
    let v: Value = serde_json::from_slice(&std::fs::read(arquivo).ok()?).ok()?;
    v.get("oauthAccount")?.get("accountUuid")?.as_str().map(String::from)
}

/// A frase que o Claude recebe.
pub fn aviso(c: &DaAba, global: bool) -> String {
    let quem = match &c.email {
        Some(e) => format!("{} ({e})", c.nome),
        None => c.nome.clone(),
    };
    let mut texto = if global {
        format!("Conta do Claude nesta aba do Keep: {quem}, a mesma do login global da máquina.")
    } else {
        format!(
            "Conta do Claude nesta aba do Keep: {quem}. O ~/.claude.json (oauthAccount), o /status e a variável \
             KEEP_IA_ESCOLHA mostram o login global da máquina ou a escolha de quando o Claude abriu, não a conta \
             desta aba: para dizer em que conta esta aba está, vale esta linha (ou `keep ia conta-da-aba`)."
        )
    };
    if c.chrome_pendente {
        texto.push_str(" A ponte do Chrome ainda aguarda reconexão pelo Keep quando a aba ficar livre. \
                        Ela pode conservar a conexão da conta anterior; o ~/.claude.json não comprova \
                        a conta dessa conexão nem a necessidade de outro login.");
    }
    texto
}

/// Se o gancho fala: a conta da aba não é a global, ou mudou desde o último
/// aviso nesta conversa.
pub fn deve_avisar(dono: &str, global: Option<&str>, ultimo: Option<&str>) -> bool {
    global != Some(dono) || ultimo.is_some_and(|u| u != dono)
}

/// O que o Claude Code entrega como mensagem sem ser da pessoa: aviso de tarefa em segundo plano, mensagem de outra
/// sessão, saída de comando. O texto colado por ela vem entre `<pasted_content>`.
pub fn automatico(prompt: &str) -> bool {
    let p = prompt.trim_start();
    (p.starts_with('<') && !p.starts_with("<pasted_content")) || p.starts_with("Another Claude session sent a message")
}

/// O que o próprio Keep digita na aba: o aviso à aba geral e o "continue" depois de uma queda, de um limite ou de uma
/// troca de conta (`keep_restauro::continuar` e `pausa`). Não responde o que a aba espera da pessoa.
/// O Claude Code 2.1.348 põe o texto longo, ou de muitas linhas, entre `<pasted_content>`, também o que o Keep digita.
pub fn do_keep(prompt: &str) -> bool {
    let p = prompt.trim();
    let colado = p.strip_prefix("<pasted_content").and_then(|r| r.split_once('>')).and_then(|(_, r)| r.rsplit_once("</pasted_content"));
    let p = colado.map_or(p, |(dentro, _)| dentro.trim());
    p.starts_with("[Keep] ")
        || p.starts_with("Na troca de conta, o trabalho em segundo plano desta conversa")
        || (p.starts_with("continue: ") && p.ends_with("siga exatamente de onde parou."))
}

/// Tira da aba em que `pid` roda a espera que ela declarou, respondida pela pessoa com `prompt`; nenhum outro estado.
fn solta_a_espera(pid: u32, prompt: &str) {
    if automatico(prompt) || do_keep(prompt) {
        return;
    }
    let Ok(lista) = crate::daemon::listar() else { return };
    if let Some(a) = lista.aba_do_processo(pid).filter(|a| a.info.state == keep_proto::STATE_BLOCKED) {
        let _ = crate::daemon::limpa_estado(&a.ws, a.info.id);
    }
}

fn arquivo_do_ultimo(sessao: &str) -> Option<PathBuf> {
    let limpo: String = sessao.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    (!limpo.is_empty()).then(|| caminhos::estado().join("avisos-de-conta").join(limpo))
}

pub fn cli(args: &[String]) -> i32 {
    let gancho = args.iter().any(|a| a == "--gancho");
    if !gancho {
        println!("{}", linha_da_aba());
        return 0;
    }
    let mut entrada = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut entrada);
    let evento = serde_json::from_slice::<Value>(&entrada).unwrap_or_default();
    let campo = |nome: &str| evento.get(nome).and_then(Value::as_str).unwrap_or_default().to_string();
    let (sessao, automatico) = (campo("session_id"), automatico(&campo("prompt")));
    // O mesmo gancho leva à aba geral do workspace (`geral`) o papel dela e as novidades das outras abas.
    let ws = std::env::var("KEEP_WORKSPACE").unwrap_or_default();
    if !ws.is_empty() {
        solta_a_espera(std::process::id(), &campo("prompt"));
    }
    let partes: Vec<String> = [
        aviso_do_gancho(&sessao, automatico),
        crate::geral::contexto(&ws, &sessao, automatico),
        crate::senha::aviso_do_gancho(&sessao),
        crate::email::aviso_do_gancho(&sessao),
        crate::economia::aviso_do_gancho(&sessao, &campo("transcript_path")),
    ]
    .into_iter()
    .flatten()
    .collect();
    if partes.is_empty() {
        return 0;
    }
    println!(
        "{}",
        json!({
            "hookSpecificOutput": {
                "hookEventName": "UserPromptSubmit",
                "additionalContext": partes.join("\n\n"),
            }
        })
    );
    0
}

/// A conta da aba, para quem pergunta à mão.
fn linha_da_aba() -> String {
    let Some(pasta) = std::env::var_os(VAR).filter(|v| !v.is_empty()).map(PathBuf::from) else {
        return "Esta aba usa o login global da máquina (o do ~/.claude.json).".into();
    };
    match da_pasta(&pasta) {
        Some(conta) => aviso(&conta, dono_global().as_deref() == Some(conta.dono.as_str())),
        None => format!("O armazém desta aba ({}) não é um que o Keep conheça.", pasta.display()),
    }
}

/// O aviso da conta no gancho: quando a conta da aba não é a do login global (nas mensagens da pessoa), ou mudou desde
/// o último aviso nesta conversa.
fn aviso_do_gancho(sessao: &str, automatico: bool) -> Option<String> {
    let pasta = std::env::var_os(VAR).filter(|v| !v.is_empty()).map(PathBuf::from)?;
    let conta = da_pasta(&pasta)?;
    let global = dono_global();
    let guardado = arquivo_do_ultimo(sessao);
    let ultimo = guardado.as_ref().and_then(|p| std::fs::read_to_string(p).ok());
    let ultimo = ultimo.as_deref().map(str::trim);
    if !deve_avisar(&conta.dono, global.as_deref(), ultimo) || (automatico && ultimo == Some(conta.dono.as_str())) {
        return None;
    }
    if let Some(p) = &guardado {
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(p, &conta.dono);
    }
    Some(aviso(&conta, global.as_deref() == Some(conta.dono.as_str())))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn avisa_quando_a_aba_nao_e_a_global_ou_quando_mudou() {
        // Na IA·2 com a global na IA·1: sempre.
        assert!(deve_avisar("u-2", Some("u-1"), None));
        assert!(deve_avisar("u-2", Some("u-1"), Some("u-2")));
        // Sem saber da global: avisa (melhor dizer a mais).
        assert!(deve_avisar("u-2", None, None));
        // Na global, sem aviso antes: nada a dizer.
        assert!(!deve_avisar("u-1", Some("u-1"), None));
        assert!(!deve_avisar("u-1", Some("u-1"), Some("u-1")));
        // De volta à global depois de um aviso de outra: avisa a volta.
        assert!(deve_avisar("u-1", Some("u-1"), Some("u-2")));
    }

    #[test]
    fn o_aviso_automatico_nao_e_mensagem_da_pessoa() {
        assert!(automatico("<task-notification>\n<task-id>b1</task-id>"));
        assert!(automatico("Another Claude session sent a message:\n<cross-session-message from=\"x\">"));
        assert!(!automatico("faça X") && !automatico("<pasted_content id=\"1\">x</pasted_content>"));
        assert!(!automatico("[Keep] Pedem sua ação: aba 3 terminou"));
    }

    /// Pedido de 15/12/2026: a aba respondida pela pessoa larga a espera que declarou, sem o Claude trocar o estado; o
    /// que não é resposta dela (aviso automático, o que o Keep digita) e os outros estados ficam.
    #[cfg(unix)]
    #[test]
    fn a_mensagem_da_pessoa_solta_a_espera_declarada() {
        use keep_proto::{ClientMsg, STATE_BLOCKED, STATE_DONE, STATE_NONE, ServerMsg};
        let c = crate::contas::testes::casa("espera");
        let sock = c.raiz.join("k.sock");
        let server = std::sync::Arc::new(keepd::Server::bind(&sock).expect("bind"));
        std::thread::spawn(move || server.run());
        // SAFETY: a casa (e a trava) está de pé.
        unsafe { std::env::set_var("KEEP_SOCKET", &sock) };
        let id = crate::daemon::nova_aba("T", Some(&c.raiz.to_string_lossy()), 100, 30).unwrap();
        // Algo rodando na aba, como o Claude: a espera de um shell de volta ao prompt sai sozinha.
        assert!(crate::trocar::digita("T", id, "sleep 60", true).unwrap());
        let aba = || crate::daemon::listar().unwrap().aba("T", id).unwrap().info.clone();
        let ocupada = crate::daemon::espera(std::time::Duration::from_secs(15), std::time::Duration::from_millis(100), || {
            (aba().command == "sleep").then_some(())
        });
        assert!(ocupada.is_some(), "o sleep não subiu: {:?}", aba());
        let declara = |level: u8| {
            let mut s = keep_proto::net::connect(&sock).unwrap();
            ClientMsg::SetState { workspace: "T".into(), tab: id, level, text: "com ou sem?".into() }.write(&mut s).unwrap();
            assert!(matches!(ServerMsg::read(&mut s), Ok(Some(ServerMsg::Ok))));
        };
        let dentro = aba().pid;
        assert_ne!(dentro, aba().shell_pid, "o processo de dentro da aba, não o shell");
        declara(STATE_BLOCKED);
        for outro in [
            "<task-notification>\n<task-id>b1</task-id>",
            "[Keep] Pedem sua ação: aba 3 terminou (confira e feche se resolvida). Detalhes nas novidades.",
            "continue: a conexão com a API caiu e já voltou; siga exatamente de onde parou.",
            "\n\n<pasted_content id=\"b02e\">\n[Keep] Pedem sua ação: aba 3 terminou.\n</pasted_content id=\"b02e\">\n",
        ] {
            solta_a_espera(dentro, outro);
            assert_eq!(aba().state, STATE_BLOCKED, "{outro}");
        }
        solta_a_espera(dentro, "<pasted_content id=\"b02e\">\n1. Cor: com\n</pasted_content id=\"b02e\">");
        assert_eq!((aba().state, aba().state_text), (STATE_NONE, String::new()));
        declara(STATE_DONE);
        solta_a_espera(dentro, "e mais isto");
        assert_eq!(aba().state, STATE_DONE);
        crate::daemon::fecha_aba("T", id).unwrap();
    }

    #[test]
    fn a_frase_diz_o_numero_o_email_e_onde_nao_olhar() {
        let c = DaAba { dono: "u-2".into(), nome: "IA·2".into(), email: Some("b@x".into()), chrome_pendente: false };
        let fora = aviso(&c, false);
        assert!(fora.starts_with("Conta do Claude nesta aba do Keep: IA·2 (b@x)."), "{fora}");
        assert!(fora.contains("~/.claude.json") && fora.contains("/status"), "{fora}");
        let dentro = aviso(&c, true);
        assert!(dentro.contains("mesma do login global") && !dentro.contains("/status"), "{dentro}");
    }

    #[test]
    fn a_conversa_vira_nome_de_arquivo_sem_sair_da_pasta() {
        let p = arquivo_do_ultimo("../../etc/abc-1").unwrap();
        assert_eq!(p.file_name().unwrap(), "etcabc-1");
        assert!(arquivo_do_ultimo("").is_none() && arquivo_do_ultimo("../").is_none());
    }
}
