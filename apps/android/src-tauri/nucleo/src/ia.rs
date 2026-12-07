//! What the sheets ask the core there about the AI (docs/android.md, "Folhas"): the passwords and the e-mail accounts
//! the AI uses, by `keep ia senha|email` there, as the computer's apps ask it (apps/windows/src-tauri/src/ia.rs). A
//! question of a fixed list, its words quoted; a password goes on the standard input, never in a word.

use std::io::Cursor;
use std::time::Duration;

use keep_proto::comando_remoto;
use serde_json::Value;

use crate::conexao::Conexao;
use crate::envio::executa;
use crate::Erro;

/// The most of an answer: the e-mail accounts with the last messages sent.
const RESPOSTA_MAX: usize = 256 << 10;

/// How long a question the phone may ask may take, or None for one it may not: the list, deleting one, an account's
/// default and switch, a test to the account's own address (a slow SMTP server takes minutes), and keeping one, whose
/// password comes on the standard input, and only then. Never `senha usar` nor `email enviar`, which are the AI's.
pub fn prazo(args: &[String], com_entrada: bool) -> Option<Duration> {
    let p = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
    if (p(2) == "guardar") != com_entrada {
        return None;
    }
    let segundos = match (p(0), p(1), p(2)) {
        ("ia", "senha", "listar" | "apagar" | "guardar") => 20,
        ("ia", "email", "contas" | "apagar" | "padrao" | "ligar" | "desligar" | "guardar") => 20,
        ("ia", "email", "testar") => 150,
        _ => return None,
    };
    Some(Duration::from_secs(segundos))
}

impl Conexao {
    /// `args` asked of the `keep` there (one `prazo` allows), `entrada` on its standard input: the JSON it prints
    /// whatever came of it (`ok`, `motivo`, `detalhe`), with `_saida`, its exit code, as the computer's apps read it.
    pub async fn pergunta(&self, args: &[String], entrada: Option<Vec<u8>>) -> Result<Value, Erro> {
        let Some(prazo) = prazo(args, entrada.is_some()) else {
            return Err(Erro::Outro(format!("{}: este app não pede isso", args.join(" "))));
        };
        let c = self.computador();
        let nome = c.nome.clone();
        let palavras: Vec<&str> = args.iter().map(String::as_str).collect();
        let linha = comando_remoto(c.keep.as_deref().unwrap_or("keep"), &palavras);
        let sessao = self.sessao().await?;
        let feito = match tokio::time::timeout(prazo, executa(&sessao, &linha, entrada.map(Cursor::new), None, RESPOSTA_MAX)).await {
            Ok(feito) => feito?,
            Err(_) => return Err(Erro::SemRede(format!("{nome} não respondeu a tempo"))),
        };
        let codigo = match feito.codigo {
            Some(126 | 127) => return Err(Erro::Ponte(format!("não achei o Keep em {nome}: instale-o lá e pareie de novo"))),
            None => return Err(Erro::SemRede(format!("a conexão com {nome} caiu"))),
            Some(c) => c,
        };
        let mut v: Value = serde_json::from_slice(&feito.saida)
            .ok()
            .filter(Value::is_object)
            .ok_or_else(|| Erro::Ponte(format!("o Keep de {nome} não sabe fazer isso: atualize-o")))?;
        v["_saida"] = codigo.into();
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn palavras(s: &str) -> Vec<String> {
        s.split(' ').map(String::from).collect()
    }

    #[test]
    fn so_as_perguntas_das_folhas_e_a_senha_so_pela_entrada() {
        assert!(prazo(&palavras("ia senha listar --json"), false).is_some());
        assert!(prazo(&palavras("ia senha guardar --nome=x --json"), true).is_some());
        assert!(prazo(&palavras("ia email testar --conta=x --json"), false) > prazo(&palavras("ia email contas --json"), false));
        // Keeping one only with its password on the input; nothing else with an input.
        assert!(prazo(&palavras("ia senha guardar --nome=x --json"), false).is_none());
        assert!(prazo(&palavras("ia senha listar --json"), true).is_none());
        // What the AI does with them, and anything else.
        for fora in ["ia senha usar --nome=x -- sh", "ia email enviar --para=a@b", "ia contas excluir", "host rm x", "ls"] {
            assert!(prazo(&palavras(fora), false).is_none(), "{fora}");
            assert!(prazo(&palavras(fora), true).is_none(), "{fora}");
        }
    }
}
