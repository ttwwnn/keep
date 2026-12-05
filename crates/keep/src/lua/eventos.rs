//! The events a `config.lua` reacts to, read from two answers of `ls` in a row: what changed between them.

use std::collections::BTreeMap;

use serde_json::{Value, json};

/// The events there are, in the order the handlers of one reading run.
pub(super) const NOMES: [&str; 5] = ["aba_nova", "comando_terminou", "estado_mudou", "host_conectou", "host_caiu"];

/// One tab as the events need it.
#[derive(Clone, Debug, PartialEq)]
struct Aba {
    nome: String,
    painel_de: Value,
    acabada: bool,
    saidas: u64,
    codigo: Value,
    /// The tab's own state (`keep estado`): its level, text and since when; `None` when it has none.
    estado: Option<(String, String, i64)>,
}

/// An answer of `ls`, by (workspace, tab).
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Retrato {
    /// The daemon that answered (its pid and when it started): another one is another life of the tabs.
    pub daemon: (i64, i64),
    abas: BTreeMap<(String, i64), Aba>,
}

impl Retrato {
    /// The answer of `ls` (`{ daemon, abas }`).
    pub fn de(ls: &Value) -> Retrato {
        let daemon = (ls["daemon"]["pid"].as_i64().unwrap_or(0), ls["daemon"]["inicioMs"].as_i64().unwrap_or(0));
        let abas = ls["abas"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|a| {
                let chave = (a["workspace"].as_str()?.to_string(), a["aba"].as_i64()?);
                let estado = a["estadoDaAba"].as_object().map(|e| {
                    let texto = |k: &str| e.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
                    (texto("nivel"), texto("texto"), e.get("desdeMs").and_then(Value::as_i64).unwrap_or(0))
                });
                let aba = Aba {
                    nome: a["nome"].as_str().unwrap_or_default().to_string(),
                    painel_de: a["painelDe"].clone(),
                    acabada: a["estado"] == "exited",
                    saidas: a["saidas"].as_u64().unwrap_or(0),
                    codigo: a["codigoDeSaida"].clone(),
                    estado,
                };
                Some((chave, aba))
            })
            .collect();
        Retrato { daemon, abas }
    }

    /// The workspaces with a tab still open.
    pub fn workspaces(&self) -> Vec<&str> {
        let mut ws: Vec<&str> = self.abas.iter().filter(|(_, a)| !a.acabada).map(|((w, _), _)| w.as_str()).collect();
        ws.dedup();
        ws
    }
}

/// An event and what its handlers are given.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Evento {
    pub nome: &'static str,
    pub dados: Value,
}

/// What happened between `antes` and `agora`, tab by tab in their order. A daemon other than the one before (the
/// computer restarted, say) gives no event: its tabs are not news, they are the start.
pub(super) fn das_abas(antes: &Retrato, agora: &Retrato) -> Vec<Evento> {
    if antes.daemon != agora.daemon {
        return Vec::new();
    }
    let mut eventos = Vec::new();
    for ((ws, id), a) in &agora.abas {
        let base = |mais: Value| {
            let mut dados = json!({ "workspace": ws, "aba": id, "nome": a.nome });
            if let (Some(d), Value::Object(m)) = (dados.as_object_mut(), mais) {
                d.extend(m);
            }
            dados
        };
        let Some(antes) = antes.abas.get(&(ws.clone(), *id)) else {
            if !a.acabada {
                eventos.push(Evento { nome: "aba_nova", dados: base(json!({ "painelDe": a.painel_de })) });
            }
            // A command that ended before the tab was first seen ended since the last look all the same.
            if a.saidas > 0 {
                eventos.push(Evento { nome: "comando_terminou", dados: base(json!({ "codigo": a.codigo })) });
            }
            continue;
        };
        if a.saidas > antes.saidas {
            eventos.push(Evento { nome: "comando_terminou", dados: base(json!({ "codigo": a.codigo })) });
        }
        if a.estado != antes.estado {
            let (nivel, texto) = match &a.estado {
                Some((nivel, texto, _)) => (json!(nivel), json!(texto)),
                None => (Value::Null, json!("")),
            };
            eventos.push(Evento { nome: "estado_mudou", dados: base(json!({ "nivel": nivel, "texto": texto })) });
        }
    }
    eventos
}

/// The hosts that came and went between two readings (`true`: answering). A host seen for the first time is the start,
/// not news.
pub(super) fn dos_hosts(antes: &BTreeMap<String, bool>, agora: &BTreeMap<String, bool>) -> Vec<Evento> {
    agora
        .iter()
        .filter_map(|(host, &vivo)| match antes.get(host) {
            Some(&antes) if antes != vivo => {
                Some(Evento { nome: if vivo { "host_conectou" } else { "host_caiu" }, dados: json!({ "host": host }) })
            }
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn aba(ws: &str, id: i64, saidas: u64, codigo: i64, estado: Value) -> Value {
        json!({ "workspace": ws, "aba": id, "nome": format!("{ws}-{id}"), "painelDe": null, "estado": "idle",
                "saidas": saidas, "codigoDeSaida": codigo, "estadoDaAba": estado })
    }

    fn ls(daemon: i64, abas: Vec<Value>) -> Retrato {
        Retrato::de(&json!({ "ok": true, "daemon": { "pid": daemon, "inicioMs": 1000 }, "abas": abas }))
    }

    #[test]
    fn each_change_of_a_tab_is_one_event() {
        let parado = json!({ "nivel": "trabalhando", "texto": "build", "desdeMs": 5 });
        let antes = ls(9, vec![aba("api", 1, 2, 0, Value::Null), aba("api", 2, 0, 0, parado.clone())]);
        let agora = ls(
            9,
            vec![
                aba("api", 1, 3, 1, Value::Null),
                aba("api", 2, 0, 0, Value::Null),
                aba("web", 4, 0, 0, Value::Null),
            ],
        );
        assert_eq!(
            das_abas(&antes, &agora),
            vec![
                Evento {
                    nome: "comando_terminou",
                    dados: json!({ "workspace": "api", "aba": 1, "nome": "api-1", "codigo": 1 })
                },
                Evento {
                    nome: "estado_mudou",
                    dados: json!({ "workspace": "api", "aba": 2, "nome": "api-2", "nivel": null, "texto": "" })
                },
                Evento {
                    nome: "aba_nova",
                    dados: json!({ "workspace": "web", "aba": 4, "nome": "web-4", "painelDe": null })
                },
            ]
        );
        assert_eq!(das_abas(&agora, &agora), vec![], "the same reading twice is no news");
    }

    /// A tab first seen with a command already ended (a layout's, quick): it is new, and its command ended.
    #[test]
    fn a_new_tab_whose_command_already_ended_says_both() {
        let antes = ls(9, vec![]);
        let agora = ls(9, vec![aba("api", 3, 1, 1, Value::Null)]);
        let nomes: Vec<&str> = das_abas(&antes, &agora).iter().map(|e| e.nome).collect();
        assert_eq!(nomes, vec!["aba_nova", "comando_terminou"]);
    }

    /// Two commands that end with the same code between two readings are told apart by the count of ends.
    #[test]
    fn the_same_code_again_is_another_end() {
        let antes = ls(9, vec![aba("api", 1, 4, 0, Value::Null)]);
        let agora = ls(9, vec![aba("api", 1, 5, 0, Value::Null)]);
        assert_eq!(das_abas(&antes, &agora).len(), 1);
    }

    #[test]
    fn another_daemon_is_a_start_not_news() {
        let antes = ls(9, vec![]);
        let agora = ls(10, vec![aba("api", 1, 0, 0, Value::Null)]);
        assert_eq!(das_abas(&antes, &agora), vec![]);
        assert_eq!(agora.workspaces(), vec!["api"]);
    }

    #[test]
    fn a_host_that_comes_or_goes_is_an_event_and_a_new_one_is_not() {
        let antes: BTreeMap<String, bool> = [("a".into(), false), ("b".into(), true)].into();
        let agora: BTreeMap<String, bool> = [("a".into(), true), ("b".into(), false), ("c".into(), true)].into();
        let nomes: Vec<(&str, Value)> = dos_hosts(&antes, &agora).into_iter().map(|e| (e.nome, e.dados)).collect();
        assert_eq!(nomes, vec![("host_conectou", json!({ "host": "a" })), ("host_caiu", json!({ "host": "b" }))]);
    }
}
