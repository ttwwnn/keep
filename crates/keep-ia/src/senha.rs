//! `keep ia senha`: a senha que a pessoa digita no Keep (o botão "Senha" do rodapé) para a IA usar sem que ela passe
//! pelo chat (pedido de 04/12/2026). O segredo fica no Chaveiro; ao lado, em `~/.claude/contas/.senha.json`, só quando
//! foi guardada, para o gancho do Claude contar que há uma e como usá-la. Em `~/.claude` e não no estado do Keep: a
//! IA presa à pasta do workspace (`confinar`) alcança aquela e o Chaveiro, não este.
//!
//! ```text
//! keep ia senha guardar        lê a senha da entrada padrão (nunca da linha de comando) e a guarda
//! keep ia senha usar -- CMD…   roda CMD com a senha na entrada padrão (o `sudo -S` a lê dali) e em $KEEP_SENHA;
//!                              a saída volta com a senha trocada por ********
//! keep ia senha esquecer       apaga
//! keep ia senha                {"tem": …, "desde": …}
//! ```
//!
//! O Claude usa a senha sem vê-la: o `usar` a entrega ao comando, e o que o comando imprimir dela é mascarado.

use std::io::{Read, Write};
use std::path::PathBuf;

use serde_json::{Value, json};

use crate::caminhos;

/// O item do Chaveiro.
#[cfg(target_os = "macos")]
const SERVICO: &str = "Keep: senha para a IA";
/// O que aparece no lugar da senha na saída do comando.
const MASCARA: &str = "********";

fn marca() -> PathBuf {
    caminhos::contas().join(".senha.json")
}

/// Quando a senha foi guardada ("04/12 17:30"); `None` se não há.
pub fn desde() -> Option<String> {
    let v: Value = serde_json::from_slice(&std::fs::read(marca()).ok()?).ok()?;
    v.get("desde").and_then(Value::as_str).map(str::to_string)
}

#[cfg(target_os = "macos")]
fn local() -> crate::contas::credencial::Local {
    crate::contas::credencial::Local::Chaveiro(SERVICO.into())
}

#[cfg(target_os = "macos")]
fn guardar(senha: &str) -> Result<(), String> {
    crate::contas::credencial::gravar(&local(), &json!({ "senha": senha }))?;
    let desde = chrono::Local::now().format("%d/%m %H:%M").to_string();
    caminhos::grava_privado(&marca(), json!({ "desde": desde }).to_string().as_bytes()).map_err(|e| e.to_string())
}

#[cfg(target_os = "macos")]
fn ler() -> Result<String, String> {
    use crate::contas::credencial::{Lido, ler};
    match ler(&local()) {
        Lido::Ok(v) => v.get("senha").and_then(Value::as_str).map(str::to_string).ok_or("a senha guardada não se lê".into()),
        Lido::Ausente => Err("não há senha guardada: peça à pessoa que a digite no botão Senha do rodapé do Keep".into()),
        Lido::Ilegivel(por) => Err(format!("a senha guardada não se lê ({por})")),
    }
}

#[cfg(target_os = "macos")]
fn esquecer() -> Result<(), String> {
    crate::contas::credencial::apagar(&local())?;
    match std::fs::remove_file(marca()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

// shortcut: só no macOS (o Chaveiro); no Windows, quando o app de lá ganhar o botão, guardar no Gerenciador de
// Credenciais como a chave do Jev.
#[cfg(not(target_os = "macos"))]
fn guardar(_: &str) -> Result<(), String> {
    Err("a senha para a IA só existe no macOS por enquanto".into())
}
#[cfg(not(target_os = "macos"))]
fn ler() -> Result<String, String> {
    guardar("").map(|_| String::new())
}
#[cfg(not(target_os = "macos"))]
fn esquecer() -> Result<(), String> {
    guardar("")
}

/// `texto` com cada ocorrência de `senha` mascarada.
fn mascarar(texto: &[u8], senha: &str) -> Vec<u8> {
    let texto = String::from_utf8_lossy(texto);
    if senha.is_empty() { texto.into_owned() } else { texto.replace(senha, MASCARA) }.into_bytes()
}

/// Roda o comando com a senha: o código de saída dele e a saída e os erros, mascarados.
fn usar(cmd: &[String]) -> Result<(i32, Vec<u8>, Vec<u8>), String> {
    let (programa, args) = cmd.split_first().ok_or("uso: keep ia senha usar -- <comando> [argumentos…]")?;
    let senha = ler()?;
    let mut filho = std::process::Command::new(programa)
        .args(args)
        .env("KEEP_SENHA", &senha)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("{programa}: {e}"))?;
    if let Some(mut entrada) = filho.stdin.take() {
        // Quem não lê a entrada fecha o cano: não é erro.
        let _ = entrada.write_all(format!("{senha}\n").as_bytes());
    }
    // shortcut: a saída só aparece no fim (é mascarada inteira); para um comando longo que precisa mostrar o
    // andamento, mascarar linha a linha.
    let saida = filho.wait_with_output().map_err(|e| e.to_string())?;
    Ok((saida.status.code().unwrap_or(1), mascarar(&saida.stdout, &senha), mascarar(&saida.stderr, &senha)))
}

/// A linha que o gancho do Claude acrescenta enquanto há senha guardada.
pub fn aviso() -> Option<String> {
    let desde = desde()?;
    let keep = std::env::current_exe().ok().map(|p| p.display().to_string()).unwrap_or_else(|| "keep".into());
    Some(format!(
        "A pessoa guardou uma senha no botão Senha do Keep ({desde}) para você usar sem que ela passe pelo chat: \
         `'{keep}' ia senha usar -- <comando> [argumentos…]` roda o comando com a senha na entrada padrão (como o \
         `sudo -S` lê) e na variável KEEP_SENHA (use `sh -c '… \"$KEEP_SENHA\" …'` para pô-la num argumento), e \
         mascara a senha na saída. Nunca a imprima, grave ou mande a lugar nenhum, nem a peça no chat."
    ))
}

/// O aviso no gancho do Claude: uma vez por conversa para cada senha guardada (a mesma senha não se repete a cada
/// mensagem; uma nova é dita de novo).
pub fn aviso_do_gancho(sessao: &str) -> Option<String> {
    let texto = aviso()?;
    let limpo: String = sessao.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    if limpo.is_empty() {
        return Some(texto);
    }
    let arq = caminhos::contas().join(".avisos-de-senha").join(limpo);
    let desde = desde()?;
    if std::fs::read_to_string(&arq).is_ok_and(|d| d == desde) {
        return None;
    }
    let _ = std::fs::create_dir_all(arq.parent()?);
    let _ = std::fs::write(&arq, &desde);
    Some(texto)
}

pub fn cli(args: &[String]) -> i32 {
    // O `--json` que o app manda a todo comando: a resposta já é JSON. No `usar`, o que vem é do comando.
    let args: Vec<String> = match args.first().map(String::as_str) {
        Some("usar") => args.to_vec(),
        _ => args.iter().filter(|a| *a != "--json").cloned().collect(),
    };
    let r = match args.first().map(String::as_str) {
        None => Ok(json!({ "versao": crate::VERSAO, "ok": true, "tem": desde().is_some(), "desde": desde() })),
        Some("guardar") => {
            let mut senha = String::new();
            match std::io::stdin().read_to_string(&mut senha) {
                // A linha que fecha a entrada não é da senha.
                Ok(_) => match senha.strip_suffix('\n').unwrap_or(&senha) {
                    "" => Err("senha vazia".to_string()),
                    s => guardar(s).map(|()| json!({ "versao": crate::VERSAO, "ok": true, "tem": true, "desde": desde() })),
                },
                Err(e) => Err(e.to_string()),
            }
        }
        Some("esquecer") => esquecer().map(|()| json!({ "versao": crate::VERSAO, "ok": true, "tem": false })),
        Some("usar") => {
            let cmd = match args.get(1).map(String::as_str) {
                Some("--") => &args[2..],
                _ => &args[1..],
            };
            return match usar(cmd) {
                Ok((codigo, saida, erros)) => {
                    let _ = std::io::stdout().write_all(&saida);
                    let _ = std::io::stderr().write_all(&erros);
                    codigo
                }
                Err(e) => {
                    eprintln!("keep ia senha: {e}");
                    1
                }
            };
        }
        Some(outro) => Err(format!("“{outro}”? uso: keep ia senha [guardar | usar -- CMD… | esquecer]")),
    };
    match r {
        Ok(v) => {
            println!("{v}");
            0
        }
        Err(e) => {
            println!("{}", json!({ "versao": crate::VERSAO, "ok": false, "motivo": "erro", "detalhe": e }));
            1
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn guarda_usa_sem_mostrar_avisa_uma_vez_e_esquece() {
        let _c = crate::contas::testes::casa("senha");
        assert!(desde().is_none() && aviso().is_none());
        assert!(usar(&["true".into()]).unwrap_err().contains("não há senha guardada"));

        guardar("s3nh@ com espaço").unwrap();
        assert!(desde().is_some());
        // O comando a recebe na entrada e na variável; a saída volta mascarada.
        let cmd = ["sh", "-c", "read -r x; echo \"entrada=$x\"; echo \"var=$KEEP_SENHA\" >&2; exit 3"].map(String::from);
        let (codigo, saida, erros) = usar(&cmd).unwrap();
        assert_eq!((codigo, saida.as_slice(), erros.as_slice()), (3, &b"entrada=********\n"[..], &b"var=********\n"[..]));

        // O gancho conta uma vez por conversa, e de novo quando a senha muda.
        let primeira = aviso_do_gancho("sessao-1").expect("o aviso");
        assert!(primeira.contains("ia senha usar --") && !primeira.contains("s3nh@"), "{primeira}");
        assert!(aviso_do_gancho("sessao-1").is_none());
        assert!(aviso_do_gancho("sessao-2").is_some());
        std::fs::write(marca(), r#"{"desde":"05/12 08:00"}"#).unwrap();
        assert!(aviso_do_gancho("sessao-1").is_some());

        esquecer().unwrap();
        assert!(desde().is_none() && aviso_do_gancho("sessao-3").is_none());
        assert!(usar(&cmd).unwrap_err().contains("não há senha guardada"));
        esquecer().unwrap();
    }

    #[test]
    fn a_saida_volta_com_a_senha_mascarada() {
        assert_eq!(mascarar(b"Password: s3nh@\nok s3nh@", "s3nh@"), b"Password: ********\nok ********");
        assert_eq!(mascarar(b"nada aqui", "s3nh@"), b"nada aqui");
        assert_eq!(mascarar(b"vazia", ""), b"vazia");
    }
}
