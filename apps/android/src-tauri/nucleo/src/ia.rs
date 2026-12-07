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
///
/// And, for the sheet of the computer's devices and servers, its `keep host`: the devices paired with it and one let
/// go, its named hosts, one named and one taken off.
///
/// And, for the computer's footer, what it last measured of the accounts' usage (`keep ia uso --cache`) and its memory
/// (`keep restauro memoria`): readings only.
pub fn prazo(args: &[String], com_entrada: bool) -> Option<Duration> {
    let p = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
    if (p(0) == "ia" && p(2) == "guardar") != com_entrada {
        return None;
    }
    let segundos = match (p(0), p(1)) {
        ("ia", "senha") if matches!(p(2), "listar" | "apagar" | "guardar") => 20,
        ("ia", "email") if matches!(p(2), "contas" | "apagar" | "padrao" | "ligar" | "desligar" | "guardar") => 20,
        ("ia", "email") if p(2) == "testar" => 150,
        ("host", "aparelhos" | "revogar" | "ls" | "add" | "rm") => 10,
        // The computer's footer: the accounts' usage as last measured (never a new measure from here) and its memory.
        ("ia", "uso") if args.len() == 4 && p(2) == "--cache" && p(3) == "--json" => 15,
        ("restauro", "memoria") if args.len() == 2 && p(2) == "" => 10,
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
        let Some(mut v) = serde_json::from_slice::<Value>(&feito.saida).ok().filter(Value::is_object) else {
            // A refusal said in words (a host that is not there, a name it does not take): those words.
            let dito = String::from_utf8_lossy(&feito.erro);
            let dito = dito.trim().trim_start_matches("keep: ");
            return Err(if codigo != 0 && !dito.is_empty() {
                Erro::Outro(dito.lines().next().unwrap_or(dito).to_string())
            } else {
                Erro::Ponte(format!("o Keep de {nome} não sabe fazer isso: atualize-o"))
            });
        };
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
        // The computer's devices and named hosts, without an input; a host named "guardar" is one like any other.
        for host in ["host aparelhos --json", "host revogar SHA256:x --json", "host ls --json", "host add a b@c --json", "host rm guardar --json"] {
            assert!(prazo(&palavras(host), false).is_some(), "{host}");
            assert!(prazo(&palavras(host), true).is_none(), "{host}");
        }
        // The footer's readings, and only those: a new measure, a switch of the order, another restauro, no.
        for leitura in ["ia uso --cache --json", "restauro memoria"] {
            assert!(prazo(&palavras(leitura), false).is_some(), "{leitura}");
            assert!(prazo(&palavras(leitura), true).is_none(), "{leitura}");
        }
        for fora in ["ia uso --json", "ia uso --cache --json --medir", "ia ordem desligar claude:x --json", "restauro", "restauro adormecer", "restauro memoria --x"] {
            assert!(prazo(&palavras(fora), false).is_none(), "{fora}");
        }
        for fora in ["ia senha usar --nome=x -- sh", "ia email enviar --para=a@b", "ia contas excluir", "host parear", "host senha x y", "ls"] {
            assert!(prazo(&palavras(fora), false).is_none(), "{fora}");
            assert!(prazo(&palavras(fora), true).is_none(), "{fora}");
        }
    }
}
