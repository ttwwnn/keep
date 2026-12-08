//! A conversa do Claude passa para a conta em que ela volta (pedido de 08/12/2026: a aba trocada de conta parava em
//! "This session belongs to another account" até alguém responder).
//!
//! O Claude Code (2.1.339) grava no transcrito de quem é a conversa: a linha `session-owner`, com a conta e a
//! organização do login (`accountUuid`, `organizationUuid`, `via: "login"`), que ele regrava de tempos em tempos junto
//! dos outros metadados. Retomada noutra conta (`--resume`), a conversa para numa pergunta ("Exit Claude Code",
//! "Change login", "Copy to your current account and continue", e depois "Continue"/"Go Back", com "Go Back" marcado),
//! e a cópia é uma conversa nova, com outro id. Vale o último `session-owner` do transcrito: com o da conta de destino
//! acrescentado antes de o Claude subir, a conversa volta nela, no mesmo id, sem pergunta. Provado em 08/12/2026 com o
//! Claude Code 2.1.339 de verdade entre duas contas: sem a linha, a pergunta; com ela, o pedido saiu pela conta nova.
//! O `--fork-session` não evita a pergunta.
//!
//! Com o Claude aberto, o dono fica na memória dele: regravar o login da aba com outra conta (`quente`) faz o próximo
//! pedido parar em "This session belongs to another account, so nothing was sent", mesmo com a linha acrescentada. Por
//! isso o Claude com conversa gravada muda de conta saindo e voltando nela (`quente::trocar_processo` devolve
//! `REABRIR`); o que ainda não tem conversa troca a quente, como antes (a conversa nasce na conta nova).
//!
//! Só entre contas do Claude que o Keep tem, e só de um login: de um dono que ele não conhece (outra pessoa, uma
//! organização, uma chave de API) a conversa não sai, e a pergunta fica para a pessoa. A conta de destino é a do login
//! do armazém em que o Claude vai subir: quem a escolheu (e recusou a desligada) foi `quente::preparar`.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::contas::credencial::{self, Lido};
use crate::contas::{self, Motor, donos};
use crate::sessoes;

/// De quem o Claude Code diz que a conversa é.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dono {
    pub conta: String,
    pub organizacao: String,
    /// Como a conversa entrou nessa conta: `login` (o do claude.ai), ou outra credencial.
    pub via: String,
}

/// O que `passar` fez.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Passagem {
    /// Nada a fazer: a conversa já é da conta, ou não tem dono gravado (o Claude Code não pergunta).
    Ja,
    /// A conversa passou para a conta do armazém.
    Passou,
    /// A conversa é de quem o Keep não conhece: fica, e o Claude Code pergunta à pessoa.
    Fica,
}

/// O último `session-owner` do transcrito: o que vale para o Claude Code.
pub fn dono_em(transcrito: &Path) -> Option<Dono> {
    let mut achado = None;
    sessoes::linhas_de_tras(transcrito, |linha| {
        if !linha.windows(15).any(|w| w == b"\"session-owner\"") {
            return true;
        }
        let Ok(d) = serde_json::from_slice::<Value>(linha) else { return true };
        if d.get("type").and_then(Value::as_str) != Some("session-owner") {
            return true;
        }
        let texto = |k: &str| d.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
        achado = Some(Dono { conta: texto("accountUuid"), organizacao: texto("organizationUuid"), via: texto("via") });
        false
    });
    achado
}

/// O dono da conversa `id`, pelo transcrito em que ela segue.
pub fn dono(id: &str) -> Option<Dono> {
    dono_em(&sessoes::transcrito_claude(id)?)
}

/// A conversa que o Claude `pid` tem aberta, quando ela é de outra conta que a de uuid `conta`: a que ele não leva para
/// a conta nova sem sair (ver o começo deste arquivo).
pub fn aberta_de_outra(pid: u32, conta: &str) -> Option<String> {
    let id = crate::abas::conversa_do_processo(pid, "claude")?;
    dono(&id).filter(|d| d.conta != conta).map(|_| id)
}

/// A conta e a organização do login do armazém `pasta`: as que o Claude Code grava no `claudeAiOauth` ao entrar; sem
/// elas (um login antigo), as do perfil do servidor.
fn dono_do_armazem(pasta: &Path) -> Result<Dono, String> {
    let valor = match credencial::fixa(pasta) {
        Lido::Ok(v) => v,
        Lido::Ausente => return Err("o login desta aba está vazio".into()),
        Lido::Ilegivel(por) => return Err(format!("o login desta aba não se lê ({por})")),
    };
    let oauth = valor.get("claudeAiOauth").ok_or("o login desta aba não é do Claude")?;
    let texto = |v: &Value, k: &str| v.pointer(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
    let dono = |conta, organizacao| Dono { conta, organizacao, via: "login".into() };
    if let (Some(c), Some(o)) = (texto(oauth, "/accountUuid"), texto(oauth, "/organizationUuid")) {
        return Ok(dono(c, o));
    }
    let acesso = texto(oauth, "/accessToken").ok_or("o login desta aba não tem acesso")?;
    let perfil = donos::perfil(&acesso).ok_or("o servidor não disse de que conta é o login desta aba")?;
    match (texto(&perfil, "/account/uuid"), texto(&perfil, "/organization/uuid")) {
        (Some(c), Some(o)) => Ok(dono(c, o)),
        _ => Err("o perfil do login desta aba veio sem a conta ou a organização".into()),
    }
}

/// Acrescenta ao transcrito a linha de dono da conversa `id`, como o Claude Code a grava. Numa linha inteira, num só
/// `write` com `O_APPEND`: um Claude que grave ao mesmo tempo não a corta.
fn acrescenta(transcrito: &Path, id: &str, novo: &Dono) -> Result<(), String> {
    use std::io::{Read, Seek, SeekFrom};
    let erro = |e: std::io::Error| format!("o transcrito {} não aceitou o dono novo: {e}", transcrito.display());
    let mut f = std::fs::OpenOptions::new().read(true).append(true).open(transcrito).map_err(erro)?;
    let mut ultimo = [0u8; 1];
    let termina_na_linha = f.seek(SeekFrom::End(-1)).is_err() || (f.read_exact(&mut ultimo).is_ok() && ultimo[0] == b'\n');
    let linha = json!({
        "type": "session-owner",
        "accountUuid": novo.conta,
        "organizationUuid": novo.organizacao,
        "via": novo.via,
        "sessionId": id,
    });
    let texto = format!("{}{linha}\n", if termina_na_linha { "" } else { "\n" });
    f.write_all(texto.as_bytes()).map_err(erro)
}

/// Passa a conversa `id` para a conta do login do armazém `pasta` (o `CLAUDE_SECURESTORAGE_CONFIG_DIR` do Claude que vai
/// subir nela com `--resume id`), antes de ele subir. Cada transcrito da conversa (um por pasta de projeto) com o dono
/// noutra conta do Claude que o Keep tem ganha a linha da conta nova.
pub fn passar(id: &str, pasta: &Path) -> Result<Passagem, String> {
    let com_dono: Vec<(PathBuf, Dono)> =
        sessoes::transcritos_claude(id).into_iter().filter_map(|t| dono_em(&t).map(|d| (t, d))).collect();
    if com_dono.is_empty() {
        return Ok(Passagem::Ja);
    }
    let novo = dono_do_armazem(pasta)?;
    let mudar: Vec<&(PathBuf, Dono)> =
        com_dono.iter().filter(|(_, d)| d.conta != novo.conta || d.organizacao != novo.organizacao).collect();
    let contas = contas::listar(false);
    // Todos conferidos antes de gravar: um transcrito de outro dono deixa a conversa inteira como estava.
    let conhecida = |d: &Dono| d.via == "login" && contas.iter().any(|c| c.engine == Motor::Claude && c.key == d.conta);
    if !mudar.iter().all(|(_, d)| conhecida(d)) {
        return Ok(Passagem::Fica);
    }
    for (t, _) in &mudar {
        acrescenta(t, id, &novo)?;
    }
    Ok(if mudar.is_empty() { Passagem::Ja } else { Passagem::Passou })
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::contas::testes::casa;
    use crate::quente::testes::{Filho, duas_contas};

    const ID: &str = "9e2fff2d-f449-4d5f-998f-1b3495689c61";

    fn dono_linha(conta: &str, org: &str) -> String {
        format!(r#"{{"type":"session-owner","accountUuid":"{conta}","organizationUuid":"{org}","via":"login","sessionId":"{ID}"}}"#)
    }

    /// Um transcrito da conversa `ID` com uma fala e o dono dado.
    fn transcrito(projeto: &str, conta: &str) -> std::path::PathBuf {
        let pasta = crate::caminhos::claude().join("projects").join(projeto);
        std::fs::create_dir_all(&pasta).unwrap();
        let t = pasta.join(format!("{ID}.jsonl"));
        let fala = format!(r#"{{"type":"user","sessionId":"{ID}","message":{{"role":"user","content":"oi"}}}}"#);
        std::fs::write(&t, format!("{}\n{fala}\n{}\n", dono_linha("u-velha", "o-velha"), dono_linha(conta, &format!("org-{conta}"))))
            .unwrap();
        t
    }

    #[test]
    fn o_ultimo_dono_do_transcrito_e_o_que_vale() {
        let _c = casa("dono-ultimo");
        let t = transcrito("-p", "u-1");
        assert_eq!(dono_em(&t), Some(Dono { conta: "u-1".into(), organizacao: "org-u-1".into(), via: "login".into() }));
        assert_eq!(dono(ID).map(|d| d.conta).as_deref(), Some("u-1"));
        std::fs::write(&t, "{\"type\":\"user\"}\n").unwrap();
        assert_eq!(dono_em(&t), None, "sem dono gravado");
    }

    #[test]
    fn a_conversa_passa_para_a_conta_do_armazem_e_so_entre_contas_do_keep() {
        let c = casa("dono-passar");
        duas_contas(&c);
        let shell = Filho::novo(&[]);
        // O armazém da aba na Bia (u-2): o login dela não traz a organização, que vem do perfil.
        let p = crate::quente::preparar("T", shell.pid(), Some("claude:bia"), None, "teste").unwrap();
        let t = transcrito("-proj", "u-1");
        let outro = transcrito("-outro", "u-1");
        assert_eq!(passar(ID, &p.pasta), Ok(Passagem::Passou));
        for t in [&t, &outro] {
            assert_eq!(dono_em(t).map(|d| (d.conta, d.organizacao)), Some(("u-2".into(), "org-u-2".into())));
            let texto = std::fs::read_to_string(t).unwrap();
            assert_eq!(texto.lines().filter(|l| l.contains("session-owner")).count(), 3, "acrescentado, nada reescrito");
            assert!(texto.ends_with("\n"));
        }
        assert_eq!(passar(ID, &p.pasta), Ok(Passagem::Ja), "já é da Bia");

        // A organização gravada no login vale sem perguntar ao servidor.
        let mut v = crate::quente::testes::le(&p.pasta);
        v["claudeAiOauth"]["accountUuid"] = json!("u-2");
        v["claudeAiOauth"]["organizationUuid"] = json!("org-propria");
        credencial::gravar(&credencial::local_fixa(&p.pasta), &v).unwrap();
        // SAFETY: a casa (e a trava) está de pé.
        unsafe { std::env::set_var("KEEP_IA_PERFIL_URL", "http://127.0.0.1:9/nada") };
        assert_eq!(passar(ID, &p.pasta), Ok(Passagem::Passou));
        assert_eq!(dono(ID).map(|d| d.organizacao).as_deref(), Some("org-propria"));

        // Um dono que o Keep não tem fica, e a conversa inteira com ele: o outro transcrito, da Ana, não muda.
        // Um transcrito sem fim de linha não perde a linha dele.
        // Nas duas ordens: qualquer que seja o transcrito lido primeiro.
        for (estranho, da_ana) in [(&outro, &t), (&t, &outro)] {
            std::fs::write(estranho, dono_linha("u-estranha", "o-x")).unwrap();
            std::fs::write(da_ana, format!("{}\n", dono_linha("u-1", "org-u-1"))).unwrap();
            assert_eq!(passar(ID, &p.pasta), Ok(Passagem::Fica));
            assert_eq!(dono_em(estranho).map(|d| d.conta).as_deref(), Some("u-estranha"));
            assert_eq!(dono_em(da_ana).map(|d| d.conta).as_deref(), Some("u-1"), "nada gravado pela metade");
        }
        std::fs::write(&t, dono_linha("u-1", "org-u-1")).unwrap();
        std::fs::remove_file(&outro).unwrap();
        assert_eq!(passar(ID, &p.pasta), Ok(Passagem::Passou));
        let texto = std::fs::read_to_string(&t).unwrap();
        assert_eq!(texto.lines().count(), 2, "{texto}");
        assert!(texto.lines().all(|l| serde_json::from_str::<Value>(l).is_ok()), "{texto}");

        // Sem transcrito, ou sem dono gravado: nada.
        assert_eq!(passar("00000000-0000-0000-0000-000000000000", &p.pasta), Ok(Passagem::Ja));
    }

    /// O `claude --resume <id>` da função do PowerShell (Windows): o `keep ia preparar` da aba recebe a conversa e a
    /// passa para a conta do armazém. Sem a opção, ou com o que não é um id, nada muda.
    #[test]
    fn o_preparar_da_aba_passa_a_conversa_dita() {
        let c = casa("dono-preparar");
        duas_contas(&c);
        let shell = Filho::novo(&[]);
        let t = transcrito("-proj", "u-1");
        let preparar = |extra: &[&str]| {
            let mut args = vec!["--ws=T".to_string(), format!("--shell={}", shell.pid()), "--escolha=claude:bia".into()];
            args.extend(extra.iter().map(|s| s.to_string()));
            crate::quente::cli_preparar(&crate::cli::Args::de(&args))
        };
        assert_eq!(preparar(&[]), 0);
        assert_eq!(dono_em(&t).map(|d| d.conta).as_deref(), Some("u-1"));
        assert_eq!(preparar(&["--conversa=busca"]), 0);
        assert_eq!(dono_em(&t).map(|d| d.conta).as_deref(), Some("u-1"));
        assert_eq!(preparar(&[&format!("--conversa={ID}")]), 0);
        assert_eq!(dono_em(&t).map(|d| d.conta).as_deref(), Some("u-2"));
    }
}
