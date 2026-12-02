//! `keep ia modelos`: os modelos do Claude que as conversas podem usar, cada um ligado ou desligado no rodapé.
//!
//! A verdade é a do próprio Claude Code: a lista `availableModels` do `settings.json` dele, a mesma pasta da
//! statusLine. O seletor do `/model`, o `--model` e o `model` do arquivo a respeitam, e ela vale a quente nas
//! conversas abertas (Claude Code 2.1.334). Sem a lista, todos ligados. Desligar um modelo é tirá-lo da lista
//! (criada com os outros, quando não havia); ligar é pô-lo de volta, e com os quatro ligados a lista sai. O Jev lê
//! a mesma lista para escolher o modelo de cada mensagem, e a barra do Claude no Keep só oferece os ligados.
//!
//! O que a lista não alcança é o "Default (recommended)" do seletor, o padrão do Claude Code (o Opus): fora da
//! política gerenciada, ele fica de pé mesmo desligado. Por isso o Claude que abre conversa sobe com o `--model`
//! de um ligado quando o modelo de partida está desligado (`linha_com_modelo_ligado`).
//!
//! Um fica sempre ligado: a lista vazia, para o Claude Code, é "só o padrão".

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::ajustar_claude::{self, CHAVE_MODELOS, Plano};
use crate::cli::{Args, recusa, responde, uso_errado};

/// As famílias, na ordem do rodapé, com o nome que ele mostra.
pub const FAMILIAS: [(&str, &str); 4] = [("fable", "Fable"), ("opus", "Opus"), ("sonnet", "Sonnet"), ("haiku", "Haiku")];

/// Quem fica no lugar de uma família desligada, do mais perto ao mais longe: o mesmo degrau do Jev.
const SUBSTITUTOS: [(&str, [&str; 3]); 4] = [
    ("opus", ["fable", "sonnet", "haiku"]),
    ("sonnet", ["opus", "fable", "haiku"]),
    ("fable", ["opus", "sonnet", "haiku"]),
    ("haiku", ["sonnet", "opus", "fable"]),
];

/// O padrão do Claude Code quando nada diz outro modelo.
const PADRAO: &str = "opus";

fn pasta() -> PathBuf {
    ajustar_claude::pasta_do_claude()
}

/// A família de um nome de modelo (`claude-opus-5-5[1m]` → `opus`); `None` para um sem nenhuma (`default`, `best`).
pub fn familia(modelo: &str) -> Option<&'static str> {
    let m = modelo.to_lowercase();
    FAMILIAS.iter().map(|(f, _)| *f).find(|f| m.contains(f))
}

fn nome(familia: &str) -> &str {
    FAMILIAS.iter().find(|(f, _)| *f == familia).map_or(familia, |(_, n)| n)
}

/// A lista do arquivo: `None` sem ela (todos ligados); erro para uma que não é uma lista de nomes.
fn lista(settings: &Map<String, Value>) -> Result<Option<Vec<String>>, String> {
    match settings.get(CHAVE_MODELOS) {
        None => Ok(None),
        Some(Value::Array(itens)) => itens
            .iter()
            .map(|v| v.as_str().map(String::from))
            .collect::<Option<Vec<_>>>()
            .map(Some)
            .ok_or_else(|| format!("{CHAVE_MODELOS} do settings.json tem algo que não é um nome de modelo")),
        Some(_) => Err(format!("{CHAVE_MODELOS} do settings.json não é uma lista")),
    }
}

/// As famílias ligadas: todas sem lista; com ela, as que algum nome dela cobre (`opus`, `claude-opus-5-5`).
fn ligadas(lista: Option<&[String]>) -> Vec<&'static str> {
    FAMILIAS
        .iter()
        .map(|(f, _)| *f)
        .filter(|f| lista.is_none_or(|l| l.iter().any(|m| m.to_lowercase().contains(f))))
        .collect()
}

/// O que o settings.json diz: a lista e o `model`. Sem arquivo, ou com um que não se lê, nada.
fn do_arquivo(arquivo: &Path) -> (Result<Option<Vec<String>>, String>, Option<String>) {
    let Some(settings) = ajustar_claude::ler(arquivo).ok().flatten().and_then(|t| ajustar_claude::objeto(&t)) else {
        return (Ok(None), None);
    };
    let modelo = settings.get("model").and_then(Value::as_str).map(String::from);
    (lista(&settings), modelo)
}

/// As famílias que as conversas podem usar; `None` quando o Claude Code não barra nenhuma. Uma lista que não se
/// lê, o Claude Code a toma por vazia (só o padrão): nenhuma.
pub fn permitidas() -> Option<Vec<&'static str>> {
    match do_arquivo(&pasta().join("settings.json")).0 {
        Ok(l) => l.map(|l| ligadas(Some(&l))),
        Err(_) => Some(Vec::new()),
    }
}

/// O estado para o rodapé: `null` sem a pasta do Claude Code (ele nunca rodou aqui); senão cada família, na ordem
/// do rodapé, com o nome e se está ligada.
pub fn estado() -> Value {
    if !pasta().is_dir() {
        return Value::Null;
    }
    let ligadas = permitidas();
    Value::Array(
        FAMILIAS
            .iter()
            .map(|(f, n)| json!({ "familia": f, "nome": n, "ligado": ligadas.as_ref().is_none_or(|l| l.contains(f)) }))
            .collect(),
    )
}

/// A lista depois de ligar ou desligar `familia` (`None`: sem lista, todos ligados). Desligar tira todo nome que a
/// cobre, e o último ligado não sai; ligar põe a família pelo nome dela, e as quatro, cada uma só pelo nome, são o
/// mesmo que nenhuma lista. Os nomes da pessoa que não são de família alguma ficam.
pub fn lista_nova(atual: Option<&[String]>, familia: &str, ligar: bool) -> Result<Option<Vec<String>>, String> {
    let todas: Vec<String> = FAMILIAS.iter().map(|(f, _)| f.to_string()).collect();
    if ligar {
        let Some(atual) = atual else { return Ok(None) };
        let mut nova = atual.to_vec();
        if !nova.iter().any(|m| m.to_lowercase().contains(familia)) {
            nova.push(familia.to_string());
        }
        let mut ordem = nova.clone();
        ordem.sort();
        let mut quatro = todas;
        quatro.sort();
        return Ok(if ordem == quatro { None } else { Some(nova) });
    }
    let nova: Vec<String> =
        atual.map_or(todas, <[String]>::to_vec).into_iter().filter(|m| !m.to_lowercase().contains(familia)).collect();
    if ligadas(Some(&nova)).is_empty() {
        return Err(format!("o {} é o último modelo ligado, e um fica sempre ligado", nome(familia)));
    }
    Ok(Some(nova))
}

/// Liga ou desliga `familia` no settings.json do Claude Code, só por cima do texto que leu: mudou nesse
/// meio-tempo (o próprio Claude Code grava nele), lê de novo.
pub fn ligar(familia: &str, ligar: bool) -> Result<(), String> {
    let pasta = pasta();
    if !pasta.is_dir() {
        return Err(format!("sem {}: o Claude Code ainda não rodou aqui", pasta.display()));
    }
    let arquivo = pasta.join("settings.json");
    for _ in 0..3 {
        let lido = ajustar_claude::ler(&arquivo)?;
        let settings = match lido.as_deref().filter(|t| !t.trim().is_empty()) {
            Some(t) => ajustar_claude::objeto(t).ok_or("o settings.json do Claude Code não é um objeto JSON")?,
            None => Map::new(),
        };
        let nova = lista_nova(lista(&settings)?.as_deref(), familia, ligar)?;
        match ajustar_claude::plano_modelos(lido.as_deref(), nova.as_deref()) {
            Plano::Nosso => return Ok(()),
            Plano::Gravar(texto) => {
                if ajustar_claude::trocar(&arquivo, lido.as_deref(), &texto)? {
                    return Ok(());
                }
            }
            Plano::Ilegivel(porque) | Plano::Outro(porque) => return Err(porque),
        }
    }
    Err("o settings.json do Claude Code mudou enquanto era gravado; tente de novo".into())
}

/// O modelo ligado mais perto de `familia`: ela mesma, ligada; senão o primeiro ligado dos substitutos dela.
pub fn substituta(familia: &str, ligadas: &[&str]) -> Option<&'static str> {
    let (propria, outras) = SUBSTITUTOS.iter().find(|(f, _)| *f == familia)?;
    std::iter::once(propria).chain(outras.iter()).find(|f| ligadas.contains(*f)).copied()
}

/// O valor do `--model` da linha (`--model x` ou `--model=x`) e onde ele está.
fn modelo_da_linha(args: &[String]) -> Option<(usize, String)> {
    args.iter().enumerate().skip(1).find_map(|(i, a)| match a.as_str() {
        "--model" => args.get(i + 1).map(|v| (i + 1, v.clone())),
        _ => a.strip_prefix("--model=").map(|v| (i, v.to_string())),
    })
}

/// A linha de um Claude que abre conversa (`args[0]` é o programa), com o modelo de partida ligado: o `--model` de
/// um modelo desligado vira o substituto; sem `--model`, o modelo com que ele subiria — o `ANTHROPIC_MODEL`, o
/// `model` do settings.json, o padrão do Claude Code — ganha um `--model` com o substituto quando está desligado.
/// O substituto da família do `model` da pessoa vai com o nome dela (`opus[1m]`). Sem lista, ou com o modelo
/// ligado, a linha fica como veio.
pub fn linha_com_modelo(args: &[String], lista: Option<&[String]>, do_arquivo: Option<&str>, do_ambiente: Option<&str>) -> Vec<String> {
    let Some(lista) = lista else { return args.to_vec() };
    let ligadas = ligadas(Some(lista));
    let da_linha = modelo_da_linha(args);
    let partida = da_linha
        .as_ref()
        .map(|(_, m)| m.as_str())
        .or(do_ambiente.filter(|m| !m.is_empty()))
        .or(do_arquivo)
        .unwrap_or(PADRAO);
    let de_partida = familia(partida).unwrap_or(PADRAO);
    if ligadas.contains(&de_partida) {
        return args.to_vec();
    }
    let Some(outra) = substituta(de_partida, &ligadas) else { return args.to_vec() };
    let novo = do_arquivo.filter(|m| familia(m) == Some(outra)).unwrap_or(outra).to_string();
    let mut linha = args.to_vec();
    match da_linha {
        Some((i, _)) if linha[i].starts_with("--model=") => linha[i] = format!("--model={novo}"),
        Some((i, _)) => linha[i] = novo,
        None => linha.extend(["--model".to_string(), novo]),
    }
    linha
}

/// `linha_com_modelo` com o settings.json e o ambiente deste Claude.
pub fn linha_com_modelo_ligado(args: &[String]) -> Vec<String> {
    let (lista, modelo) = do_arquivo(&pasta().join("settings.json"));
    let lista = match lista {
        Ok(l) => l,
        Err(_) => return args.to_vec(),
    };
    let ambiente = std::env::var("ANTHROPIC_MODEL").ok();
    linha_com_modelo(args, lista.as_deref(), modelo.as_deref(), ambiente.as_deref())
}

const USO: &str = "keep ia modelos [fable|opus|sonnet|haiku ligar|desligar]";

/// `keep ia modelos [<família> ligar|desligar]`: o estado, ou muda um e responde o estado novo.
pub fn cli(a: &Args) -> i32 {
    let alvo = a.posicoes.get(1).map(String::as_str);
    let acao = a.posicoes.get(2).map(String::as_str);
    let feito = match (alvo, acao) {
        (None, None) => Ok(()),
        (Some(f), Some(acao @ ("ligar" | "desligar"))) if FAMILIAS.iter().any(|(x, _)| *x == f) => ligar(f, acao == "ligar"),
        _ => return uso_errado(USO),
    };
    match feito {
        Ok(()) => responde(json!({ "ok": true, "modelos": estado() })),
        Err(e) => responde(recusa("modelos", &e)),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::contas::testes::casa;

    fn nomes(n: &[&str]) -> Vec<String> {
        n.iter().map(|s| s.to_string()).collect()
    }

    fn linha(n: &[&str]) -> Vec<String> {
        nomes(n)
    }

    #[test]
    fn a_familia_vem_do_nome() {
        assert_eq!(familia("claude-opus-5-5[1m]"), Some("opus"));
        assert_eq!(familia("opus[1m]"), Some("opus"));
        assert_eq!(familia("claude-fable-5-2"), Some("fable"));
        assert_eq!(familia("Sonnet 5.5"), Some("sonnet"));
        assert_eq!(familia("default"), None);
    }

    #[test]
    fn desligar_cria_a_lista_com_os_outros_e_ligar_tudo_a_tira() {
        let sem_fable = lista_nova(None, "fable", false).unwrap();
        assert_eq!(sem_fable, Some(nomes(&["opus", "sonnet", "haiku"])));
        let so_fable = lista_nova(Some(&nomes(&["fable"])), "fable", false);
        assert!(so_fable.unwrap_err().contains("último"), "o último ligado não sai");
        assert_eq!(lista_nova(sem_fable.as_deref(), "fable", true).unwrap(), None, "os quatro de volta = sem lista");
        assert_eq!(lista_nova(None, "opus", true).unwrap(), None, "sem lista, já está ligado");
        // Os nomes da pessoa ficam; o que cobre a família desligada sai inteiro.
        let dela = nomes(&["claude-opus-5-5", "sonnet", "meu-modelo"]);
        assert_eq!(lista_nova(Some(&dela), "opus", false).unwrap(), Some(nomes(&["sonnet", "meu-modelo"])));
        assert_eq!(
            lista_nova(Some(&dela), "fable", true).unwrap(),
            Some(nomes(&["claude-opus-5-5", "sonnet", "meu-modelo", "fable"]))
        );
    }

    #[test]
    fn o_substituto_e_o_mais_perto_ligado() {
        assert_eq!(substituta("opus", &["fable", "sonnet"]), Some("fable"));
        assert_eq!(substituta("opus", &["sonnet", "haiku"]), Some("sonnet"));
        assert_eq!(substituta("sonnet", &["opus", "haiku"]), Some("opus"));
        assert_eq!(substituta("fable", &["opus"]), Some("opus"));
        assert_eq!(substituta("fable", &["fable"]), Some("fable"));
        assert_eq!(substituta("haiku", &[]), None);
    }

    #[test]
    fn a_linha_sobe_num_modelo_ligado() {
        let so_fable = nomes(&["fable"]);
        let sem_fable = nomes(&["opus", "sonnet", "haiku"]);
        // O padrão da pessoa desligado: --model com o substituto.
        assert_eq!(
            linha_com_modelo(&linha(&["claude", "--resume", "x"]), Some(&so_fable), Some("opus[1m]"), None),
            linha(&["claude", "--resume", "x", "--model", "fable"])
        );
        // Ligado, ou sem lista: como veio.
        assert_eq!(linha_com_modelo(&linha(&["claude"]), Some(&sem_fable), Some("opus[1m]"), None), linha(&["claude"]));
        assert_eq!(linha_com_modelo(&linha(&["claude"]), None, Some("opus[1m]"), None), linha(&["claude"]));
        // O --model da linha manda, nas duas grafias.
        assert_eq!(
            linha_com_modelo(&linha(&["claude", "--model", "fable", "oi"]), Some(&sem_fable), Some("opus[1m]"), None),
            linha(&["claude", "--model", "opus[1m]", "oi"]),
            "o substituto da família do padrão da pessoa vai com o nome dela"
        );
        assert_eq!(
            linha_com_modelo(&linha(&["claude", "--model=sonnet"]), Some(&nomes(&["opus", "haiku"])), None, None),
            linha(&["claude", "--model=opus"])
        );
        // O ANTHROPIC_MODEL vem antes do arquivo; sem nada, o padrão do Claude Code (o Opus).
        assert_eq!(
            linha_com_modelo(&linha(&["claude"]), Some(&sem_fable), Some("opus[1m]"), Some("claude-fable-5-2")),
            linha(&["claude", "--model", "opus[1m]"])
        );
        assert_eq!(linha_com_modelo(&linha(&["claude"]), Some(&nomes(&["sonnet"])), None, None), linha(&["claude", "--model", "sonnet"]));
    }

    const ARQUIVO: &str = "{\n  \"model\": \"opus[1m]\",\n  \"theme\": \"auto\"\n}\n";

    #[test]
    fn ligar_e_desligar_gravam_a_lista_e_voltam_o_arquivo_byte_a_byte() {
        let c = casa("modelos-ligar");
        let arquivo = c.raiz.join(".claude/settings.json");
        std::fs::write(&arquivo, ARQUIVO).unwrap();
        assert_eq!(permitidas(), None);
        let todos = estado();
        assert_eq!(todos.as_array().unwrap().len(), 4);
        assert!(todos.as_array().unwrap().iter().all(|m| m["ligado"] == true));

        ligar("fable", false).unwrap();
        let texto = std::fs::read_to_string(&arquivo).unwrap();
        assert!(texto.starts_with("{\n  \"model\": \"opus[1m]\",\n  \"theme\": \"auto\",\n"), "{texto}");
        assert_eq!(permitidas(), Some(vec!["opus", "sonnet", "haiku"]));
        assert_eq!(estado()[0], json!({ "familia": "fable", "nome": "Fable", "ligado": false }));

        ligar("opus", false).unwrap();
        ligar("sonnet", false).unwrap();
        assert!(ligar("haiku", false).is_err(), "o último ligado não sai");
        assert_eq!(permitidas(), Some(vec!["haiku"]));
        for f in ["fable", "opus", "sonnet"] {
            ligar(f, true).unwrap();
        }
        assert_eq!(std::fs::read_to_string(&arquivo).unwrap(), ARQUIVO, "todos ligados: o arquivo como era");
        assert_eq!(permitidas(), None);
    }

    #[test]
    fn sem_o_claude_code_nao_ha_modelos_e_lista_estranha_nao_e_tocada() {
        let c = casa("modelos-sem-claude");
        std::fs::remove_dir_all(c.raiz.join(".claude")).unwrap();
        assert_eq!(estado(), Value::Null);
        assert!(ligar("fable", false).is_err());
        std::fs::create_dir_all(c.raiz.join(".claude")).unwrap();
        let estranho = "{\"availableModels\": \"opus\"}";
        std::fs::write(c.raiz.join(".claude/settings.json"), estranho).unwrap();
        assert!(ligar("fable", false).unwrap_err().contains("não é uma lista"));
        assert_eq!(std::fs::read_to_string(c.raiz.join(".claude/settings.json")).unwrap(), estranho);
        assert_eq!(permitidas(), Some(Vec::new()), "o Claude Code a toma por vazia");
        // Sem arquivo, desligar cria um só com a lista.
        std::fs::remove_file(c.raiz.join(".claude/settings.json")).unwrap();
        ligar("fable", false).unwrap();
        assert_eq!(permitidas(), Some(vec!["opus", "sonnet", "haiku"]));
    }
}
