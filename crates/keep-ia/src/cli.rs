//! A linha de comando: `keep ia …` e `keep worktrees …`, em JSON.
//!
//! Sempre um objeto com `"versao": 1`. Saída 0 = `ok: true`; 1 = recusado
//! (`ok: false`, com `motivo` e `detalhe` para mostrar a quem usa); 2 = uso
//! errado.

use serde_json::{Value, json};

use crate::{VERSAO, contas};

/// Os argumentos de um comando: as posições, e as opções `--nome=valor` ou
/// `--nome` (valor vazio). Um valor que começa com "-" não vira opção, porque
/// só vale depois do `=`.
pub struct Args {
    pub posicoes: Vec<String>,
    pub opcoes: Vec<(String, String)>,
}

impl Args {
    pub fn de(args: &[String]) -> Args {
        let mut posicoes = Vec::new();
        let mut opcoes = Vec::new();
        for a in args {
            if let Some(resto) = a.strip_prefix("--") {
                match resto.split_once('=') {
                    Some((n, v)) => opcoes.push((n.to_string(), v.to_string())),
                    None => opcoes.push((resto.to_string(), String::new())),
                }
            } else {
                posicoes.push(a.clone());
            }
        }
        Args { posicoes, opcoes }
    }

    pub fn opcao(&self, nome: &str) -> Option<&str> {
        self.opcoes.iter().find(|(n, _)| n == nome).map(|(_, v)| v.as_str())
    }

    pub fn tem(&self, nome: &str) -> bool {
        self.opcao(nome).is_some()
    }
}

/// Imprime a resposta e devolve o código de saída.
pub fn responde(mut corpo: Value) -> i32 {
    if let Some(o) = corpo.as_object_mut() {
        o.insert("versao".into(), json!(VERSAO));
    }
    let ok = corpo.get("ok").and_then(Value::as_bool).unwrap_or(false);
    println!("{}", serde_json::to_string(&corpo).unwrap_or_else(|_| "{}".into()));
    if ok { 0 } else { 1 }
}

pub(crate) fn de_uma_aba() -> bool {
    ["KEEP_WORKSPACE", "CLAUDECODE"].iter().any(|v| std::env::var_os(v).is_some_and(|x| !x.is_empty()))
}

pub fn recusa(motivo: &str, detalhe: &str) -> Value {
    json!({ "ok": false, "motivo": motivo, "detalhe": detalhe })
}

pub fn uso_errado(texto: &str) -> i32 {
    println!("{}", json!({ "versao": VERSAO, "ok": false, "motivo": "uso", "detalhe": texto }));
    2
}

/// `keep ia <args>`.
pub fn ia(args: &[String]) -> i32 {
    // Os que passam a linha adiante ou falam com o Claude Code, sem JSON.
    match args.first().map(String::as_str) {
        Some("confinar") => return crate::confinar::cli(&args[1..]),
        Some("rodar") => return crate::rodar::cli(&args[1..]),
        Some("aba") => return crate::aba::cli(&args[1..]),
        Some("statusline") => return crate::statusline::cli(),
        Some("conta-da-aba") => return crate::conta_da_aba::cli(&args[1..]),
        Some("iniciar-com-contexto") => return crate::contexto::cli_iniciar(&args[1..]),
        Some("confiar") => return crate::confiar::cli(&args[1..]),
        Some("senha") => return crate::senha::cli(&args[1..]),
        Some("email") => return crate::email::cli(&args[1..]),
        Some("arquivo") => return crate::aprovacao::arquivo(&args[1..]),
        Some("assistente") => return crate::assistente::cli(&args[1..]),
        _ => {}
    }
    let a = Args::de(args);
    let comando = a.posicoes.first().map(String::as_str).unwrap_or("");
    match comando {
        "contas" => match a.posicoes.get(1).map(String::as_str) {
            None => {
                let lista = contas::listar(true);
                responde(json!({
                    "ok": true,
                    "contas": lista,
                    "ordem": contas::ordem_efetiva(&lista),
                    "gerenteExterno": contas::gerente_externo(),
                }))
            }
            Some("excluir") => crate::excluir::cli(&a),
            Some(_) => uso_errado("keep ia contas [excluir <chave> [--seco] [--ultima]]"),
        },
        "ordem" => match a.posicoes.get(1).map(String::as_str) {
            None => {
                let lista = contas::listar(false);
                let tempos: serde_json::Map<String, Value> = lista
                    .iter()
                    .filter_map(|c| c.minutes_per_percent.map(|r| (c.order_key.clone(), json!(r))))
                    .collect();
                responde(json!({ "ok": true, "ordem": contas::ordem_efetiva(&lista), "tempo1pct": contas::tempo_1pct(), "tempos1pct": tempos }))
            }
            Some("tempo-1pct") => {
                let (valor, chave) = match &a.posicoes[2..] {
                    [valor] => (valor.as_str(), None),
                    [valor, chave] => (valor.as_str(), Some(chave.as_str())),
                    _ => return uso_errado("keep ia ordem tempo-1pct <minutos|padrao> [claude:<conta>]"),
                };
                let valor = match valor {
                    "padrao" => None,
                    v => match contas::ler_duracao_1pct(v) {
                        Some(r) => Some(r),
                        None => return uso_errado(&format!("informe de 0 a {} minutos (ex.: 120 ou 2h), ou padrao", contas::TEMPO_1PCT_MAXIMO)),
                    },
                };
                match contas::ajustar_tempo_1pct(chave, valor) {
                    Ok(()) => responde(json!({ "ok": true, "tempo1pct": valor })),
                    Err(detalhe) => responde(recusa("tempo-1pct", &detalhe)),
                }
            }
            Some("mover") => {
                let (Some(chave), Some(sentido)) = (a.posicoes.get(2), a.posicoes.get(3)) else {
                    return uso_errado("keep ia ordem mover <chave> cima|baixo [--por=setas|menu]");
                };
                let cima = match sentido.as_str() {
                    "cima" => true,
                    "baixo" => false,
                    _ => return uso_errado("o sentido é cima ou baixo"),
                };
                // De onde veio, para o registro das mudanças da ordem: as setas do rodapé dizem `--por=setas`.
                let por = match a.opcao("por") {
                    Some("setas") => "setas do rodapé",
                    Some("menu") => "menu",
                    _ => "keep ia ordem",
                };
                match contas::mover(chave, cima, por) {
                    Ok(ordem) => responde(json!({ "ok": true, "ordem": ordem })),
                    Err(detalhe) => responde(recusa("sem-conta", &detalhe)),
                }
            }
            // A chavinha geral da conta, ou (`--fable`) a do Fable nela; o availableModels do Claude Code segue as duas.
            Some(acao @ ("ligar" | "desligar")) => {
                let Some(chave) = a.posicoes.get(2) else {
                    return uso_errado("keep ia ordem ligar|desligar <chave> [--fable]");
                };
                let fable = a.tem("fable");
                match contas::desligar(chave, acao == "desligar", fable) {
                    Ok(d) => match crate::modelos::ajustar(&contas::listar(false)) {
                        Ok(()) => responde(json!({ "ok": true, if fable { "semFable" } else { "desligadas" }: d })),
                        Err(e) => responde(recusa(
                            "modelos",
                            &format!("a chavinha mudou, mas o availableModels do settings.json do Claude Code não: {e}"),
                        )),
                    },
                    Err(detalhe) => responde(recusa("sem-conta", &detalhe)),
                }
            }
            Some(_) => uso_errado("keep ia ordem [mover <chave> cima|baixo | ligar|desligar <chave> [--fable] | tempo-1pct <minutos|padrao> [chave]]"),
        },
        "uso" => crate::uso::cli(&a),
        "jev" => crate::jev::cli(&a),
        "remote-control" => crate::remote_control::cli(&a),
        "automacao" => crate::automacao::cli(&a),
        "modelos" => crate::modelos::cli(&a),
        "abas" => match crate::abas::ler() {
            Ok((r, ia)) => responde(json!({
                "ok": true,
                "keepd": { "pid": r.daemon.pid, "inicioMs": r.daemon.started_ms },
                "exato": r.exato,
                "ia": ia,
            })),
            Err(e) => responde(recusa("sem-keepd", &e)),
        },
        "trocar" => crate::trocar::cli(&a),
        "preparar" => crate::quente::cli_preparar(&a),
        "entrar" => crate::login::cli_entrar(&a),
        "login" => crate::login::cli_login(&a),
        "sincronizar" => crate::sincronizar::cli(),
        "renovar" => crate::renovar::cli(&a),
        "ajustar-claude" => crate::ajustar_claude::cli(&a),
        "pode-confiar" => crate::confiar::cli_pode(&a),
        "reconectar-chrome" => responde(json!({ "ok": true, "reconectadas": crate::quente::reconectar_chrome() })),
        _ => uso_errado(
            "keep ia contas [excluir] | uso | jev | automacao | ordem [mover] | remote-control | abas | trocar | preparar | entrar | login | sincronizar | renovar | rodar | aba | confinar | statusline | confiar | pode-confiar | ajustar-claude | senha | email | arquivo | assistente",
        ),
    }
}

/// `keep worktrees <args>`.
pub fn worktrees(args: &[String]) -> i32 {
    crate::worktrees::cli(args)
}
