//! Between Lua and JSON: what a script hands to a method of the control API, and the answer it gets back.

use mlua::{Lua, Table, Value as Lv};
use serde_json::{Map, Number, Value};

/// How deep a table may nest: deeper is a mistake, or a table that holds itself.
const FUNDO_MAX: usize = 32;

/// A Lua value as JSON: a table with keys 1..n is a list, one with text keys an object (an empty one, an object);
/// a number with no fraction an integer. What has no JSON — a function, a table with both kinds of key, a number
/// that is not finite, text that is not UTF-8 — is an error that says where.
pub(super) fn para_json(v: &Lv) -> Result<Value, String> {
    converte(v, "", 0)
}

fn converte(v: &Lv, onde: &str, fundo: usize) -> Result<Value, String> {
    let aqui = |o_que: String| if onde.is_empty() { o_que } else { format!("{onde}: {o_que}") };
    Ok(match v {
        Lv::Nil => Value::Null,
        Lv::Boolean(b) => Value::Bool(*b),
        Lv::Integer(i) => Value::from(*i),
        Lv::Number(n) => match Number::from_f64(*n) {
            Some(_) if n.fract() == 0.0 && n.abs() < 9.0e15 => Value::from(*n as i64),
            Some(x) => Value::Number(x),
            None => return Err(aqui("um número que não é finito".into())),
        },
        Lv::String(s) => Value::String(s.to_str().map_err(|_| aqui("texto que não é UTF-8".into()))?.to_string()),
        Lv::Table(t) => {
            if fundo >= FUNDO_MAX {
                return Err(aqui(format!("tabelas uma dentro da outra mais de {FUNDO_MAX} vezes")));
            }
            tabela(t, onde, fundo).map_err(aqui)?
        }
        outro => return Err(aqui(format!("um valor sem equivalente em JSON ({})", outro.type_name()))),
    })
}

fn tabela(t: &Table, onde: &str, fundo: usize) -> Result<Value, String> {
    let mut lista: Vec<(i64, Lv)> = Vec::new();
    let mut objeto = Map::new();
    for par in t.pairs::<Lv, Lv>() {
        let (k, v) = par.map_err(|e| e.to_string())?;
        match k {
            Lv::Integer(i) => lista.push((i, v)),
            Lv::String(s) => {
                let k = s.to_str().map_err(|_| "uma chave que não é UTF-8".to_string())?.to_string();
                let dentro = if onde.is_empty() { k.clone() } else { format!("{onde}.{k}") };
                objeto.insert(k, converte(&v, &dentro, fundo + 1)?);
            }
            outra => return Err(format!("uma chave que não é texto nem posição ({})", outra.type_name())),
        }
    }
    match (lista.is_empty(), objeto.is_empty()) {
        (true, _) => Ok(Value::Object(objeto)),
        (false, false) => Err("uma tabela com chaves de texto e posições ao mesmo tempo".into()),
        (false, true) => {
            lista.sort_by_key(|(i, _)| *i);
            if lista.iter().enumerate().any(|(n, (i, _))| *i != n as i64 + 1) {
                return Err("uma lista com buracos (as posições vão de 1 a n)".into());
            }
            let itens = lista.iter().map(|(i, v)| converte(v, &format!("{onde}[{i}]"), fundo + 1));
            Ok(Value::Array(itens.collect::<Result<_, _>>()?))
        }
    }
}

/// JSON as a Lua value: an object a table with text keys, a list a table with 1..n, null nil (which, in a table, is
/// a key that is not there).
pub(super) fn de_json(lua: &Lua, v: &Value) -> mlua::Result<Lv> {
    Ok(match v {
        Value::Null => Lv::Nil,
        Value::Bool(b) => Lv::Boolean(*b),
        Value::Number(n) => match n.as_i64() {
            Some(i) => Lv::Integer(i),
            None => Lv::Number(n.as_f64().unwrap_or(f64::NAN)),
        },
        Value::String(s) => Lv::String(lua.create_string(s)?),
        Value::Array(itens) => {
            let t = lua.create_table_with_capacity(itens.len(), 0)?;
            for (i, item) in itens.iter().enumerate() {
                t.raw_set(i + 1, de_json(lua, item)?)?;
            }
            Lv::Table(t)
        }
        Value::Object(campos) => {
            let t = lua.create_table_with_capacity(0, campos.len())?;
            for (k, item) in campos {
                t.raw_set(k.as_str(), de_json(lua, item)?)?;
            }
            Lv::Table(t)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn lua_de(texto: &str) -> (Lua, Lv) {
        let lua = Lua::new();
        let v = lua.load(texto).eval::<Lv>().unwrap();
        (lua, v)
    }

    #[test]
    fn a_table_becomes_the_json_it_reads_as() {
        let (_lua, v) = lua_de(
            "return { workspace = 'api', aba = 2, sequencia = { { texto = 'ls' }, { tecla = 'enter' } },
                      esperar = true, tempo = 1.5, inteiro = 3.0, vazio = {} }",
        );
        assert_eq!(
            para_json(&v).unwrap(),
            json!({ "workspace": "api", "aba": 2, "sequencia": [{ "texto": "ls" }, { "tecla": "enter" }],
                    "esperar": true, "tempo": 1.5, "inteiro": 3, "vazio": {} })
        );
    }

    #[test]
    fn what_has_no_json_is_said_with_where() {
        for (texto, erro) in [
            ("return { a = { b = print } }", "a.b: um valor sem equivalente em JSON (function)"),
            ("return { 1, x = 2 }", "uma tabela com chaves de texto e posições ao mesmo tempo"),
            ("return { [1] = 'a', [3] = 'c' }", "uma lista com buracos (as posições vão de 1 a n)"),
            ("return { n = 0/0 }", "n: um número que não é finito"),
            ("local t = {} t.t = t return t", "tabelas uma dentro da outra mais de 32 vezes"),
            ("return { [true] = 1 }", "uma chave que não é texto nem posição (boolean)"),
        ] {
            let (_lua, v) = lua_de(texto);
            let e = para_json(&v).unwrap_err();
            assert!(e.ends_with(erro), "{texto}: {e}");
        }
    }

    #[test]
    fn an_answer_comes_back_as_tables() {
        let lua = Lua::new();
        let resposta = json!({ "ok": true, "aba": 7, "abas": [{ "nome": "a", "painelDe": null }], "tempo": 0.5 });
        lua.globals().set("r", de_json(&lua, &resposta).unwrap()).unwrap();
        let lido: (bool, i64, String, bool, f64, i64) =
            lua.load("return r.ok, r.aba, r.abas[1].nome, r.abas[1].painelDe == nil, r.tempo, #r.abas").eval().unwrap();
        assert_eq!(lido, (true, 7, "a".to_string(), true, 0.5, 1));
    }
}
