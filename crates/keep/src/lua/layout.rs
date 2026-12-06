//! `keep.layout(workspace, {...})`: a workspace with its tabs, panes and commands, made by the methods of the control
//! API (`aba.nova`, `rodar`, `dividir`) when it does not exist.

use std::path::PathBuf;

use mlua::{Table, Value as Lv};
use serde_json::{Value, json};

/// A method of the control API by name, with its input: the answer, or what went wrong.
pub(super) type Chamada<'a> = dyn Fn(&str, &Value) -> Result<Value, String> + 'a;

/// How many panes deep a layout may split one tab.
const DIVISOES_MAX: usize = 8;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Layout {
    pub workspace: String,
    abas: Vec<Aba>,
}

#[derive(Clone, Debug, PartialEq)]
struct Aba {
    nome: Option<String>,
    pasta: Option<String>,
    painel: Painel,
}

/// What a tab or a pane runs, and the pane it is split into.
#[derive(Clone, Debug, Default, PartialEq)]
struct Painel {
    rodar: Option<String>,
    dividir: Option<(&'static str, Box<Painel>)>,
}

impl Layout {
    /// How many tabs it opens.
    pub fn abas(&self) -> usize {
        self.abas.len()
    }
}

/// A text field: absent, or text of one line.
fn texto(t: &Table, campo: &str, onde: &str) -> Result<Option<String>, String> {
    match t.raw_get::<Lv>(campo).map_err(|e| e.to_string())? {
        Lv::Nil => Ok(None),
        Lv::String(s) => {
            let s = s.to_str().map_err(|_| format!("{onde}.{campo}: não é texto UTF-8"))?.to_string();
            if s.trim().is_empty() || s.contains(['\n', '\r']) {
                return Err(format!("{onde}.{campo}: é um texto de uma linha"));
            }
            Ok(Some(s))
        }
        outro => Err(format!("{onde}.{campo}: é um texto, não {}", outro.type_name())),
    }
}

/// The fields of `t` that are not in `campos`.
fn desconhecidos(t: &Table, campos: &[&str], onde: &str) -> Result<(), String> {
    for par in t.pairs::<Lv, Lv>() {
        let (k, _) = par.map_err(|e| e.to_string())?;
        let nome = match &k {
            Lv::String(s) => s.to_string_lossy(),
            outro => format!("[{}]", outro.type_name()),
        };
        if !campos.contains(&nome.as_str()) {
            return Err(format!("{onde}.{}: campo desconhecido (são {})", crate::plain(&nome), campos.join(", ")));
        }
    }
    Ok(())
}

fn tabela(v: Lv, onde: &str) -> Result<Table, String> {
    match v {
        Lv::Table(t) => Ok(t),
        outro => Err(format!("{onde}: é uma tabela, não {}", outro.type_name())),
    }
}

fn painel(t: &Table, campos: &[&str], onde: &str, fundo: usize) -> Result<Painel, String> {
    desconhecidos(t, campos, onde)?;
    let rodar = texto(t, "rodar", onde)?;
    let dividir = match t.raw_get::<Lv>("dividir").map_err(|e| e.to_string())? {
        Lv::Nil => None,
        v => {
            let aqui = format!("{onde}.dividir");
            if fundo >= DIVISOES_MAX {
                return Err(format!("{aqui}: mais de {DIVISOES_MAX} divisões numa aba"));
            }
            let d = tabela(v, &aqui)?;
            desconhecidos(&d, &["direita", "abaixo"], &aqui)?;
            let lados: Vec<&'static str> =
                ["direita", "abaixo"].into_iter().filter(|l| d.contains_key(*l).unwrap_or(false)).collect();
            let &[lado] = lados.as_slice() else {
                return Err(format!("{aqui}: leva um lado só, {{ direita = {{…}} }} ou {{ abaixo = {{…}} }}"));
            };
            let dentro = format!("{aqui}.{lado}");
            let p = tabela(d.raw_get(lado).map_err(|e| e.to_string())?, &dentro)?;
            Some((lado, Box::new(painel(&p, &["rodar", "dividir"], &dentro, fundo + 1)?)))
        }
    };
    Ok(Painel { rodar, dividir })
}

/// `keep.layout(workspace, { pasta = …, abas = { { nome, pasta, rodar, dividir }, … } })`, read and checked.
pub(super) fn le(workspace: &Lv, spec: &Lv) -> Result<Layout, String> {
    let Lv::String(ws) = workspace else {
        return Err(format!("keep.layout: o primeiro argumento é o nome do workspace, não {}", workspace.type_name()));
    };
    let ws = ws.to_str().map_err(|_| "keep.layout: o nome do workspace não é texto UTF-8".to_string())?.trim().to_string();
    if ws.is_empty() || ws.chars().count() > 100 || ws.chars().any(char::is_control) {
        return Err("keep.layout: o nome do workspace é um texto de uma linha, com até 100 caracteres".into());
    }
    let onde = format!("keep.layout(\"{}\")", crate::plain(&ws));
    let spec = tabela(spec.clone(), &onde)?;
    desconhecidos(&spec, &["pasta", "abas"], &onde)?;
    let pasta = texto(&spec, "pasta", &onde)?;
    let lista = tabela(spec.raw_get("abas").map_err(|e| e.to_string())?, &format!("{onde}.abas"))?;
    let n = lista.raw_len();
    if n == 0 || lista.pairs::<Lv, Lv>().count() != n {
        return Err(format!("{onde}.abas: é uma lista de abas, {{ {{ nome = …, rodar = … }}, … }}, com pelo menos uma"));
    }
    let mut abas = Vec::new();
    for i in 1..=n {
        let aqui = format!("{onde}.abas[{i}]");
        let a = tabela(lista.raw_get(i).map_err(|e| e.to_string())?, &aqui)?;
        let p = painel(&a, &["nome", "pasta", "rodar", "dividir"], &aqui, 0)?;
        let aba_pasta = texto(&a, "pasta", &aqui)?.or_else(|| pasta.clone());
        abas.push(Aba { nome: texto(&a, "nome", &aqui)?, pasta: aba_pasta, painel: p });
    }
    Ok(Layout { workspace: ws, abas })
}

/// A folder as the person wrote it: `~` is the home folder, and a relative path starts there too.
fn pasta_de(pasta: Option<&str>) -> Option<String> {
    let casa = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)?;
    let p = match pasta {
        None => casa,
        Some(p) => match p.strip_prefix('~') {
            Some(resto) => casa.join(resto.trim_start_matches(['/', '\\'])),
            None => casa.join(p),
        },
    };
    Some(p.display().to_string())
}

/// The number of the tab or pane an answer names.
fn aba_da(resposta: &Value, metodo: &str) -> Result<Value, String> {
    resposta.get("aba").filter(|a| a.is_u64()).cloned().ok_or_else(|| format!("{metodo} não disse a aba que fez"))
}

/// Make the workspace: each tab, its name, the command in it, the panes it is split into and theirs. What went wrong is
/// said, with which tab: a name that cannot be kept (no app on this computer keeps names) leaves the tab without one,
/// and any other failure ends the layout there.
pub(super) fn aplica(layout: &Layout, chamar: &Chamada<'_>) -> Vec<String> {
    let ws = &layout.workspace;
    let mut problemas = Vec::new();
    for (i, aba) in layout.abas.iter().enumerate() {
        let diz = |e: String| format!("keep.layout(\"{}\").abas[{}]: {e}", crate::plain(ws), i + 1);
        let mut feito = || -> Result<(), String> {
            let mut pedido = json!({ "workspace": ws });
            if let Some(pasta) = pasta_de(aba.pasta.as_deref()) {
                pedido["pasta"] = json!(pasta);
            }
            let mut alvo = aba_da(&chamar("aba.nova", &pedido).map_err(diz)?, "aba.nova").map_err(diz)?;
            if let Some(nome) = &aba.nome {
                if let Err(e) = chamar("aba.renomear", &json!({ "workspace": ws, "aba": alvo, "nome": nome })) {
                    problemas.push(diz(e));
                }
            }
            let mut painel = &aba.painel;
            loop {
                if let Some(comando) = &painel.rodar {
                    chamar("rodar", &json!({ "workspace": ws, "aba": alvo, "comando": comando })).map_err(diz)?;
                }
                let Some((lado, dentro)) = &painel.dividir else { return Ok(()) };
                let feito = chamar("dividir", &json!({ "workspace": ws, "aba": alvo, "direcao": lado })).map_err(diz)?;
                alvo = aba_da(&feito, "dividir").map_err(diz)?;
                painel = dentro;
            }
        };
        if let Err(e) = feito() {
            problemas.push(e);
            break;
        }
    }
    problemas
}

#[cfg(test)]
mod tests {
    use super::*;
    use mlua::Lua;
    use std::cell::RefCell;

    fn le_lua(texto: &str) -> Result<Layout, String> {
        let lua = Lua::new();
        let (ws, spec): (Lv, Lv) = lua.load(texto).eval().unwrap();
        le(&ws, &spec)
    }

    #[test]
    fn a_layout_is_made_tab_by_tab_and_pane_by_pane() {
        let layout = le_lua(
            "return 'api', { pasta = '~/code/api', abas = {
                { nome = 'servidor', rodar = 'npm run dev' },
                { nome = 'testes', pasta = '/tmp', rodar = 'npm test',
                  dividir = { direita = { rodar = 'git status', dividir = { abaixo = {} } } } },
            } }",
        )
        .unwrap();
        assert_eq!(layout.abas(), 2);
        let feito = RefCell::new(Vec::new());
        let proxima = std::cell::Cell::new(10);
        let chamar = |metodo: &str, e: &Value| -> Result<Value, String> {
            feito.borrow_mut().push((metodo.to_string(), e.clone()));
            proxima.set(proxima.get() + 1);
            Ok(json!({ "ok": true, "aba": proxima.get() }))
        };
        assert_eq!(aplica(&layout, &chamar), Vec::<String>::new());
        let casa = PathBuf::from(pasta_de(None).unwrap());
        let esperado = vec![
            ("aba.nova", json!({ "workspace": "api", "pasta": casa.join("code/api") })),
            ("aba.renomear", json!({ "workspace": "api", "aba": 11, "nome": "servidor" })),
            ("rodar", json!({ "workspace": "api", "aba": 11, "comando": "npm run dev" })),
            ("aba.nova", json!({ "workspace": "api", "pasta": casa.join("/tmp") })),
            ("aba.renomear", json!({ "workspace": "api", "aba": 14, "nome": "testes" })),
            ("rodar", json!({ "workspace": "api", "aba": 14, "comando": "npm test" })),
            ("dividir", json!({ "workspace": "api", "aba": 14, "direcao": "direita" })),
            ("rodar", json!({ "workspace": "api", "aba": 17, "comando": "git status" })),
            ("dividir", json!({ "workspace": "api", "aba": 17, "direcao": "abaixo" })),
        ];
        let feito: Vec<(String, Value)> = feito.into_inner();
        assert_eq!(feito, esperado.into_iter().map(|(m, v)| (m.to_string(), v)).collect::<Vec<_>>());
    }

    #[test]
    fn the_first_failure_ends_the_layout_and_says_which_tab() {
        let layout = le_lua("return 'api', { abas = { { rodar = 'a' }, { rodar = 'b' } } }").unwrap();
        let chamadas = RefCell::new(0);
        let chamar = |metodo: &str, _: &Value| -> Result<Value, String> {
            *chamadas.borrow_mut() += 1;
            match metodo {
                "rodar" => Err("o workspace “api” não tem a aba 1".into()),
                _ => Ok(json!({ "ok": true, "aba": 1 })),
            }
        };
        let p = aplica(&layout, &chamar);
        assert_eq!(p, vec!["keep.layout(\"api\").abas[1]: o workspace “api” não tem a aba 1".to_string()]);
        assert_eq!(chamadas.into_inner(), 2);
    }

    /// No app on this computer keeps names (a server reached by ssh): the tab is made without one, and the rest goes on.
    #[test]
    fn a_name_that_cannot_be_kept_leaves_the_tab_without_one() {
        let layout = le_lua("return 'api', { abas = { { nome = 'servidor', rodar = 'make' } } }").unwrap();
        let feitos = RefCell::new(Vec::new());
        let chamar = |metodo: &str, _: &Value| -> Result<Value, String> {
            feitos.borrow_mut().push(metodo.to_string());
            match metodo {
                "aba.renomear" => Err("não há onde guardar o nome".into()),
                _ => Ok(json!({ "ok": true, "aba": 1 })),
            }
        };
        let p = aplica(&layout, &chamar);
        assert_eq!(p, vec!["keep.layout(\"api\").abas[1]: não há onde guardar o nome".to_string()]);
        assert_eq!(feitos.into_inner(), vec!["aba.nova", "aba.renomear", "rodar"]);
    }

    #[test]
    fn a_wrong_layout_says_where() {
        for (texto, erro) in [
            ("return 5, {}", "keep.layout: o primeiro argumento é o nome do workspace, não integer"),
            ("return 'w', { abas = {} }", "keep.layout(\"w\").abas: é uma lista de abas"),
            ("return 'w', { abas = { {} }, cor = 1 }", "keep.layout(\"w\").cor: campo desconhecido (são pasta, abas)"),
            ("return 'w', { abas = { { rodar = 1 } } }", "keep.layout(\"w\").abas[1].rodar: é um texto, não integer"),
            (
                "return 'w', { abas = { { dividir = { direita = {}, abaixo = {} } } } }",
                "keep.layout(\"w\").abas[1].dividir: leva um lado só",
            ),
            (
                "return 'w', { abas = { { dividir = { direita = { nome = 'x' } } } } }",
                "keep.layout(\"w\").abas[1].dividir.direita.nome: campo desconhecido (são rodar, dividir)",
            ),
            ("return 'w', { abas = { { rodar = 'a\\nb' } } }", "keep.layout(\"w\").abas[1].rodar: é um texto de uma linha"),
        ] {
            let e = le_lua(texto).unwrap_err();
            assert!(e.starts_with(erro), "{texto}: {e}");
        }
        // A tab split 8 times is taken; 9, not.
        let dividida = |vezes: usize| {
            let mut aba = "{}".to_string();
            for _ in 0..vezes {
                aba = format!("{{ dividir = {{ abaixo = {aba} }} }}");
            }
            le_lua(&format!("return 'w', {{ abas = {{ {aba} }} }}"))
        };
        assert!(dividida(8).is_ok());
        assert!(dividida(9).unwrap_err().contains("mais de 8 divisões numa aba"));
    }
}
