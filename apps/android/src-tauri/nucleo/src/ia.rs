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

/// A use of a kept password waiting on the person there (`senhas` in `keep ls --json`, since 0.3.300): the tab it is
/// for (none: a program outside the tabs), the password's name and the very command. Answered here or on the
/// computer, the first answer stands; the password never comes to the phone (docs/android.md, "Senha pedida pela IA").
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct PedidoDeSenha {
    /// The computer's, random and of one use.
    pub id: String,
    #[serde(default)]
    pub workspace: Option<String>,
    #[serde(default)]
    pub aba: Option<u32>,
    pub senha: String,
    pub comando: String,
}

/// The most of an answer: the e-mail accounts with the last messages sent.
const RESPOSTA_MAX: usize = 256 << 10;

/// How long a question the phone may ask may take, or None for one it may not: the list, deleting one, an account's
/// default and switch, a test to the account's own address (a slow SMTP server takes minutes), and keeping one, whose
/// password comes on the standard input, and only then. Never `senha usar` nor `email enviar`, which are the AI's; and
/// `senha decidir` only as `decide_senha` asks it, the person's answer to a use of a password signed by this device.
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
        ("ia", "senha") if p(2) == "decidir" && args.len() == 6 && matches!(p(4), "uma" | "15min" | "negar") => 20,
        ("ia", "email") if matches!(p(2), "contas" | "apagar" | "padrao" | "ligar" | "desligar" | "guardar") => 20,
        ("ia", "email") if p(2) == "testar" => 150,
        ("host", "aparelhos" | "revogar" | "ls" | "add" | "rm") => 10,
        // The computer's footer: the accounts' usage as last measured (never a new measure from here) and its memory.
        ("ia", "uso") if args.len() == 4 && p(2) == "--cache" && p(3) == "--json" => 15,
        // The Tentar de novo of an account's warning: the computer's app asked to read its logins again, in its own
        // session (the phone's SSH one sees the Chaveiro locked); still no measure from here.
        ("ia", "uso") if args.len() == 5 && p(2) == "--cache" && p(3) == "--reler" && p(4) == "--json" => 15,
        ("restauro", "memoria") if args.len() == 2 && p(2) == "" => 10,
        // What is wrong with the computer's config.lua, as its own Lua (shut off from everything) finds it.
        ("lua", "conferir") if args.len() == 3 && p(2) == "--json" => 15,
        // And its switches: an account (or its Fable) on or off, one place up or down in the order, a skill on or off,
        // and the Jev's credit as last measured, each in the one shape the computer's footer asks it.
        ("ia", "ordem" | "automacao" | "jev") if do_rodape(args) => 20,
        // An account's bin: what deleting it would do (`--seco`), and the deletion the person said yes to, which moves
        // its tabs to another account, seconds each, as the computer's app asks it.
        ("ia", "contas") if exclusao(args) == Some(true) => 30,
        ("ia", "contas") if exclusao(args) == Some(false) => 300,
        // A tab's AI: which account each tab runs on, a tab moved to another (asked first on the phone), and a
        // conversation put to sleep or woken, under the computer's own rules. A whole workspace's, as long as the
        // computer gives its own (the zzz of its sidebar): every conversation in it leaving memory, one after another.
        ("restauro", "adormecer") if args.len() == 4 && da_aba(args) => 300,
        ("ia", "abas" | "trocar") | ("restauro", "adormecer" | "adormecidas" | "acordar") if da_aba(args) => 60,
        // A tab paused or resumed (`keep pausar W N`), or the whole workspace without the number, as the computer's
        // sidebar asks it; the waits are the computer's (a turn cut by the Esc, an account switch under way).
        ("pausar" | "retomar", _) if pausa(args) => 120,
        // What a tab said it waits on the person for, and the answer typed in its conversation, which waits for a hook
        // of the Claude's there (30 s) and for its box to show the text.
        ("geral", "espera" | "responder") if da_espera(args) => 60,
        _ => return None,
    };
    Some(Duration::from_secs(segundos))
}

/// The skills the footer turns on and off, by the core's names (`keep ia automacao`). Not the Fechar abas, the Keep's
/// own (pedido de 13/12/2026): no switch for it on the screen.
const AUTOMACOES: [&str; 6] = ["jev", "ponytail", "pr-agent", "impeccable", "seguranca", "engenharia"];

/// An account's key in the order: `claude:` or `gpt:` and a name without spaces, slashes or colons.
fn chave_de_conta(k: &str) -> bool {
    let nome = k.strip_prefix("claude:").or_else(|| k.strip_prefix("gpt:")).unwrap_or("");
    !nome.is_empty() && !nome.chars().any(|c| c.is_whitespace() || c == '/' || c == ':' || c.is_control())
}

/// One of the footer's switches, in the shape the computer's footer asks it, and nothing else.
fn do_rodape(args: &[String]) -> bool {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    match a.as_slice() {
        ["ia", "ordem", "ligar" | "desligar", k, "--json"] | ["ia", "ordem", "ligar" | "desligar", k, "--fable", "--json"] => chave_de_conta(k),
        ["ia", "ordem", "mover", k, "cima" | "baixo", "--por=setas", "--json"] => chave_de_conta(k),
        ["ia", "automacao", "--json"] | ["ia", "jev", "--cache", "--json"] => true,
        ["ia", "automacao", nome, "ligar" | "desligar", "--json"] => AUTOMACOES.contains(nome),
        _ => false,
    }
}

/// An account's deletion in the shape the computer's footer asks it (`keep ia contas excluir`): Some(true) for the
/// question (`--seco`), Some(false) for the deletion itself, None for anything else. Never the order's own key.
fn exclusao(args: &[String]) -> Option<bool> {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let (k, seco) = match a.as_slice() {
        ["ia", "contas", "excluir", k, "--seco", "--json"] => (*k, true),
        ["ia", "contas", "excluir", k, "--json"] | ["ia", "contas", "excluir", k, "--ultima", "--json"] => (*k, false),
        _ => return None,
    };
    (chave_de_conta(k) && k != "claude:ordem").then_some(seco)
}

/// The wait a tab declared, read, or answered with a text: the one declared at that moment, never a dialog.
fn da_espera(args: &[String]) -> bool {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    match a.as_slice() {
        ["geral", "espera", "--workspace", w, "--aba", n] => nome_de_workspace(w) && numero(n),
        ["geral", "responder", "--workspace", w, "--aba", n, "--espera", d, "--texto", t] => {
            nome_de_workspace(w) && numero(n) && !d.is_empty() && d.len() <= 20 && d.chars().all(|c| c.is_ascii_digit()) && !t.trim().is_empty()
        }
        _ => false,
    }
}

/// `pausar`/`retomar` with a workspace and maybe a tab's number, and nothing else: the core's own options stay its own.
fn pausa(args: &[String]) -> bool {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    match a.as_slice() {
        [_, w] => nome_de_workspace(w),
        [_, w, n] => nome_de_workspace(w) && numero(n),
        _ => false,
    }
}

/// A workspace's name as a word of its own: not empty, no control characters, not an option.
fn nome_de_workspace(w: &str) -> bool {
    !w.is_empty() && !w.starts_with('-') && !w.chars().any(char::is_control)
}

/// A tab's number.
fn numero(n: &str) -> bool {
    !n.is_empty() && n.len() <= 9 && n.chars().all(|c| c.is_ascii_digit())
}

/// A tab's AI asked about, moved, put to sleep or woken, or a workspace's put to sleep, in the shape the computer's apps
/// ask it, and nothing else.
fn da_aba(args: &[String]) -> bool {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let troca = |ws: &str, aba: &str, para: &str| {
        ws.strip_prefix("--ws=").is_some_and(nome_de_workspace)
            && aba.strip_prefix("--aba=").is_some_and(numero)
            && para.strip_prefix("--para=").is_some_and(chave_de_conta)
    };
    match a.as_slice() {
        ["ia", "abas", "--json"] | ["restauro", "adormecidas"] => true,
        ["ia", "trocar", ws, aba, para, "--por=menu"] | ["ia", "trocar", ws, aba, para, "--interromper", "--por=menu"] => troca(ws, aba, para),
        ["restauro", "adormecer", "--agora", w, "--aba", n] | ["restauro", "acordar", "--workspace", w, "--aba", n] => {
            nome_de_workspace(w) && numero(n)
        }
        ["restauro", "adormecer", "--agora", w] => nome_de_workspace(w),
        _ => false,
    }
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

    /// The person's answer to `pedido` on this phone (`uma`, `15min` or `negar`), signed with this device's key over the
    /// request as the computer listed it (`keep_proto::senha`), to its `keep ia senha decidir`: Ok once it took it. Only
    /// the answer goes; the password stays in the computer's Keychain.
    pub async fn decide_senha(&self, pedido: &PedidoDeSenha, decisao: &str) -> Result<(), Erro> {
        use base64::Engine;
        let mensagem = keep_proto::senha::mensagem_da_decisao(
            &pedido.id, decisao, pedido.workspace.as_deref(), pedido.aba, &pedido.senha, &pedido.comando,
        );
        let a = self.assinador();
        let der = tokio::task::spawn_blocking(move || a.assina(&mensagem))
            .await
            .map_err(|e| Erro::Outro(e.to_string()))?
            .map_err(Erro::Outro)?;
        let assinatura = base64::engine::general_purpose::STANDARD.encode(der);
        let args: Vec<String> =
            ["ia", "senha", "decidir", &pedido.id, decisao, &assinatura].iter().map(|s| s.to_string()).collect();
        let v = self.pergunta(&args, None).await?;
        if v["ok"] == true {
            return Ok(());
        }
        let dito = v["detalhe"].as_str().unwrap_or("o computador não aceitou a resposta");
        Err(Erro::Outro(dito.to_string()))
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
        for leitura in ["ia uso --cache --json", "ia uso --cache --reler --json", "restauro memoria", "lua conferir --json"] {
            assert!(prazo(&palavras(leitura), false).is_some(), "{leitura}");
            assert!(prazo(&palavras(leitura), true).is_none(), "{leitura}");
        }
        for fora in ["ia uso --json", "ia uso --cache --json --medir", "ia uso --reler --json", "ia uso --agora --json", "restauro", "restauro adormecer", "restauro memoria --x", "lua rodar", "lua conferir /tmp/x.lua --json"] {
            assert!(prazo(&palavras(fora), false).is_none(), "{fora}");
        }
        // The footer's switches, each in its one shape.
        for chave in [
            "ia ordem desligar claude:conta --json",
            "ia ordem ligar gpt:principal --fable --json",
            "ia ordem mover claude:conta baixo --por=setas --json",
            "ia automacao --json",
            "ia automacao pr-agent desligar --json",
            "ia automacao engenharia ligar --json",
            "ia jev --cache --json",
            "ia contas excluir claude:conta --seco --json",
            "ia contas excluir gpt:principal --json",
            "ia contas excluir claude:conta --ultima --json",
        ] {
            assert!(prazo(&palavras(chave), false).is_some(), "{chave}");
            assert!(prazo(&palavras(chave), true).is_none(), "{chave}");
        }
        // A tab's AI.
        for chave in [
            "ia abas --json",
            "ia trocar --ws=meu --aba=3 --para=claude:conta --por=menu",
            "ia trocar --ws=meu --aba=3 --para=claude:ordem --interromper --por=menu",
            "restauro adormecer --agora meu --aba 3",
            "restauro adormecer --agora meu",
            "restauro adormecidas",
            "restauro acordar --workspace meu --aba 3",
            "pausar meu 3",
            "retomar meu",
            "geral espera --workspace meu --aba 3",
            "geral responder --workspace meu --aba 3 --espera 1797372624936 --texto sim",
        ] {
            assert!(prazo(&palavras(chave), false).is_some(), "{chave}");
        }
        for fora in ["ia automacao fechar-abas ligar --json", "pausar meu 3 --destacada", "retomar meu 3 --continuar", "pausar -x", "retomar meu x", "pausar"] {
            assert!(prazo(&palavras(fora), false).is_none(), "{fora}");
        }
        for fora in [
            "ia trocar --ws=meu --aba=3 --para=claude:conta",
            "ia trocar --ws=meu --aba=x --para=claude:conta --por=menu",
            "ia trocar --ws=-x --aba=3 --para=claude:conta --por=menu",
            "ia trocar --ws=meu --aba=3 --para=rm --por=menu",
            "restauro adormecer",
            "restauro adormecer --agora -meu",
            "restauro adormecer --agora meu --volta",
            "restauro adormecer --agora -meu --aba 3",
            "restauro acordar --workspace meu --aba tres",
            "restauro restaurar",
            "geral responder --workspace meu --aba 3 --texto sim",
            "geral responder --workspace meu --aba 3 --opcao 1",
            "geral responder --workspace meu --aba 3 --espera x --texto sim",
            "geral mandar --workspace meu --aba 3 --texto sim",
            "geral fechar --workspace meu --aba 3",
        ] {
            assert!(prazo(&palavras(fora), false).is_none(), "{fora}");
        }
        for fora in [
            "ia ordem desligar outra:conta --json",
            "ia ordem desligar claude: --json",
            "ia ordem desligar claude:a/b --json",
            "ia ordem mover claude:conta baixo --json",
            "ia ordem tempo-1pct 200 --json",
            "ia automacao rm-rf ligar --json",
            "ia automacao jev --json",
            "ia jev desconectar --json",
            "ia jev --json",
            "ia jev --agora --json",
            "ia contas excluir claude:ordem --seco --json",
            "ia contas excluir claude:a/b --json",
            "ia contas excluir claude:conta",
            "ia contas excluir claude:conta --seco --ultima --json",
            "ia contas excluir --json claude:conta",
        ] {
            assert!(prazo(&palavras(fora), false).is_none(), "{fora}");
        }
        for fora in ["ia senha usar --nome=x -- sh", "ia email enviar --para=a@b", "ia contas excluir", "host parear", "host senha x y", "ls"] {
            assert!(prazo(&palavras(fora), false).is_none(), "{fora}");
            assert!(prazo(&palavras(fora), true).is_none(), "{fora}");
        }
    }
}
