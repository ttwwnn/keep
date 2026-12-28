//! `keep ia modelos`: os modelos do Claude que as conversas podem usar, pelas chavinhas das contas no rodapé.
//!
//! Cada conta do Claude tem duas (pedido de 02/12/2026: "os botões dos modelos devem ser só 2, um do fable o outro
//! do resto"): a do Fable, ao lado da barra do Fable, e a geral, que vale para o resto (Opus, Sonnet, Haiku). A
//! sincronização leva cada conversa a uma conta com a chavinha do modelo dela ligada (`sincronizar`); aqui fica o
//! que vale para a máquina inteira: um modelo que nenhuma conta deixa usar sai das escolhas.
//!
//! A verdade é a do próprio Claude Code: a lista `availableModels` do `settings.json` dele, a mesma pasta da
//! statusLine. O seletor do `/model`, o `--model` e o `model` do arquivo a respeitam, e ela vale a quente nas
//! conversas abertas (Claude Code 2.1.334). Sem a lista, todos ligados. `ajustar` grava nela o Fable quando alguma
//! conta do Claude o tem ligado, e o resto quando alguma tem a geral ligada; com tudo ligado, ou nada, a lista sai.
//! O Jev lê a mesma lista para escolher o modelo de cada mensagem, e a barra do Claude no Keep só oferece os ligados.
//!
//! O que a lista não alcança é o "Default (recommended)" do seletor, o padrão do Claude Code (o Opus): fora da
//! política gerenciada, ele fica de pé mesmo desligado. Por isso o Claude que abre conversa sobe com o `--model`
//! de um ligado quando o modelo de partida está desligado (`linha_com_modelo_ligado`).
//!
//! A lista nunca fica vazia: para o Claude Code ela seria "só o padrão".

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::ajustar_claude::{self, CHAVE_MODELOS, Plano};
use crate::cli::{Args, responde, uso_errado};
use crate::contas::{self, Conta, Motor};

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

/// A lista que as chavinhas das contas pedem: o Fable quando `fable` (alguma conta do Claude com ele ligado), o resto
/// quando `resto` (alguma com a geral ligada), e os nomes da pessoa que não são de família alguma. Tudo ligado sem
/// nome dela, ou nada ligado (o Keep não barra o que não roda em conta nenhuma): sem lista.
pub fn lista_derivada(atual: Option<&[String]>, fable: bool, resto: bool) -> Option<Vec<String>> {
    let dela: Vec<String> = atual.unwrap_or_default().iter().filter(|m| familia(m).is_none()).cloned().collect();
    if !fable && !resto || fable && resto && dela.is_empty() {
        return None;
    }
    let mut nova: Vec<String> =
        FAMILIAS.iter().map(|(f, _)| *f).filter(|f| if *f == "fable" { fable } else { resto }).map(String::from).collect();
    nova.extend(dela);
    Some(nova)
}

/// Na primeira vez (sem o arquivo das contas sem o Fable), quem vinha da chavinha global do Fable (a 0.3.100) com ele
/// desligado o tem desligado em todas as contas do Claude. Devolve se o Fable ficou ligado; `None` sem nada a migrar.
fn migrar_fable(claude: &[&Conta], atual: Option<&[String]>) -> Result<Option<bool>, String> {
    if contas::arquivo_das_desligadas(true).exists() {
        return Ok(None);
    }
    let ligado = ligadas(atual).contains(&"fable");
    let d = if ligado { Default::default() } else { claude.iter().map(|c| c.order_key.clone()).collect() };
    contas::gravar_desligadas(true, &d)?;
    Ok(Some(ligado))
}

/// Grava no settings.json do Claude Code a lista que as chavinhas das `contas` pedem (`lista_derivada`), só por cima
/// do texto que leu: mudou nesse meio-tempo (o próprio Claude Code grava nele), lê de novo. Sem o Claude Code, ou
/// sem conta do Claude no Keep, nada: a lista é da pessoa. Uma lista que não se lê fica como está.
pub fn ajustar(contas: &[Conta]) -> Result<(), String> {
    let pasta = pasta();
    let claude: Vec<&Conta> = contas.iter().filter(|c| c.engine == Motor::Claude).collect();
    if !pasta.is_dir() || claude.is_empty() {
        return Ok(());
    }
    let arquivo = pasta.join("settings.json");
    for _ in 0..3 {
        let lido = ajustar_claude::ler(&arquivo)?;
        let settings = match lido.as_deref().filter(|t| !t.trim().is_empty()) {
            Some(t) => ajustar_claude::objeto(t).ok_or("o settings.json do Claude Code não é um objeto JSON")?,
            None => Map::new(),
        };
        let atual = lista(&settings)?;
        let fable = match migrar_fable(&claude, atual.as_deref())? {
            Some(ligado) => ligado,
            None => claude.iter().any(|c| !c.fable_off),
        };
        let nova = lista_derivada(atual.as_deref(), fable, claude.iter().any(|c| !c.off));
        if ligadas(nova.as_deref()) == ligadas(atual.as_deref()) {
            return Ok(());
        }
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

/// A linha com que o Claude subiu (`args[0]` é o programa), com a versão do modelo que a conversa usa agora
/// (`em_uso`): a pessoa a troca no `/model`, e reaberta pela linha antiga a conversa voltava à versão de antes
/// (24/12/2026: o ERP, no Opus 5.6 desde 22/12, reabria no 5.5). Só a versão, na mesma família, e só quando a linha
/// diz uma: um apelido (`opus[1m]`) já é a mais nova.
/// shortcut: outra família fica como estava (o Jev põe o Sonnet num pedido banal); ler o `/model` do transcrito
/// quando a pessoa trocar de família sem o Jev.
pub fn com_a_versao_em_uso(mut args: Vec<String>, em_uso: &str) -> Vec<String> {
    let Some((i, de)) = modelo_da_linha(&args) else { return args };
    let base = de.trim_end_matches("[1m]");
    if !base.starts_with("claude-") || em_uso.starts_with(base) || familia(base).is_none() || familia(base) != familia(em_uso) {
        return args;
    }
    let janela = if de.ends_with("[1m]") { "[1m]" } else { "" };
    let opcao = if args[i].starts_with("--model=") { "--model=" } else { "" };
    args[i] = format!("{opcao}{}{janela}", em_uso.trim_end_matches("[1m]"));
    args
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

/// `keep ia modelos [--aba]`: o estado, da máquina ou (`--aba`) da conversa desta aba. As chavinhas são as das contas
/// (`keep ia ordem ligar|desligar <chave> [--fable]`).
pub fn cli(a: &Args) -> i32 {
    if a.tem("gemini") {
        return match crate::programas::roda_gemini(&["models"]) {
            Some(dito) => responde(json!({ "ok": true, "modelos": do_gemini(&dito) })),
            None => responde(json!({ "ok": false, "motivo": "erro", "detalhe": "o Gemini não respondeu" })),
        };
    }
    if a.posicoes.len() > 1 {
        return uso_errado("keep ia modelos [--aba | --gemini] (as chavinhas: keep ia ordem ligar|desligar <chave> [--fable])");
    }
    responde(json!({ "ok": true, "modelos": if a.tem("aba") { da_aba(estado()) } else { estado() } }))
}

/// Os modelos do `agy models` (`gemini-4-neon-high<tab>Gemini Neon (High)`), na ordem dele, com os esforços de cada um
/// juntos: o `/model` do Gemini recebe `<id>-<esforço>`, ou só o `id` no que não tem esforço (o Orchestrator).
fn do_gemini(dito: &str) -> Value {
    const ESFORCOS: [&str; 6] = ["none", "low", "medium", "high", "xhigh", "max"];
    let mut modelos: Vec<(&str, &str, Vec<&str>)> = Vec::new();
    for (id, nome) in dito.lines().filter_map(|l| l.trim().split_once('\t')) {
        let com_esforco = ESFORCOS.iter().find_map(|e| {
            let base = id.strip_suffix(e)?.strip_suffix('-')?;
            let (n, dentro) = nome.strip_suffix(')')?.rsplit_once(" (")?;
            dentro.eq_ignore_ascii_case(e).then_some((base, n, *e))
        });
        let (id, nome, esforco) = com_esforco.map_or((id, nome, None), |(i, n, e)| (i, n, Some(e)));
        let i = modelos.iter().position(|m| m.0 == id).unwrap_or_else(|| {
            modelos.push((id, nome, Vec::new()));
            modelos.len() - 1
        });
        modelos[i].2.extend(esforco);
    }
    modelos
        .into_iter()
        .map(|(id, nome, mut esforcos)| {
            esforcos.sort_by_key(|e| ESFORCOS.iter().position(|x| x == e));
            json!({ "id": id, "nome": nome, "esforcos": esforcos })
        })
        .collect()
}

/// O estado para a conversa desta aba: o da máquina com as chavinhas da conta em que ela roda (pedido de 02/12/2026:
/// o Jev pôs o Opus numa aba cuja conta só tinha o Fable ligado, porque a lista da máquina vale para todas as contas).
/// Fora de uma conta do Claude que o Keep conheça, o da máquina.
fn da_aba(estado: Value) -> Value {
    let Some(dono) = crate::conta_da_aba::dono_da_aba() else { return estado };
    match contas::listar(false).iter().find(|c| c.engine == Motor::Claude && c.key == dono) {
        Some(c) => com_a_conta(estado, c),
        None => estado,
    }
}

/// O estado com as chavinhas da conta `c`: o Fable pela dele, o resto pela geral.
fn com_a_conta(mut estado: Value, c: &Conta) -> Value {
    for m in estado.as_array_mut().into_iter().flatten() {
        if if m["familia"] == "fable" { c.fable_off } else { c.off } {
            m["ligado"] = json!(false);
        }
    }
    estado
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn os_modelos_do_gemini_juntam_os_esforcos_de_cada_um() {
        let dito = "Fetching available models...\ngemini-4-neon-high\tGemini Neon (High)\ngemini-4-neon-xhigh\tGemini Neon (XHigh)\n\
                    gemini-4-neon-low\tGemini Neon (Low)\ngemini-pro-orchestrator\tOrchestrator (Carbon)\n";
        assert_eq!(
            do_gemini(dito),
            json!([
                { "id": "gemini-4-neon", "nome": "Gemini Neon", "esforcos": ["low", "high", "xhigh"] },
                { "id": "gemini-pro-orchestrator", "nome": "Orchestrator (Carbon)", "esforcos": [] },
            ])
        );
    }
    use crate::contas::testes::casa;

    #[test]
    fn a_conversa_reabre_na_versao_que_usava() {
        let com = |m: &str, em_uso: &str| com_a_versao_em_uso(linha(&["claude", "--model", m, "--effort", "max"]), em_uso)[2].clone();
        assert_eq!(com("claude-opus-5-5[1m]", "claude-opus-5-6"), "claude-opus-5-6[1m]");
        assert_eq!(com("claude-opus-5-5", "claude-opus-5-6[1m]"), "claude-opus-5-6");
        assert_eq!(com("opus[1m]", "claude-opus-5-6"), "opus[1m]", "o apelido fica");
        assert_eq!(com("claude-opus-5-5[1m]", "claude-sonnet-5-6"), "claude-opus-5-5[1m]", "o Sonnet do Jev não fica");
        assert_eq!(com("claude-haiku-5-5", "claude-haiku-5-5-20261001"), "claude-haiku-5-5", "a mesma versão");
        assert_eq!(com_a_versao_em_uso(linha(&["claude", "--model=claude-opus-5-5"]), "claude-opus-5-6")[1], "--model=claude-opus-5-6");
        assert_eq!(com_a_versao_em_uso(linha(&["claude"]), "claude-opus-5-6"), linha(&["claude"]));
    }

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
    fn a_aba_so_tem_os_modelos_que_a_conta_dela_deixa() {
        let c = casa("modelos-da-aba");
        std::fs::write(c.raiz.join(".claude/settings.json"), "{}").unwrap();
        let ligados = |v: Value| -> Vec<String> {
            v.as_array().unwrap().iter().filter(|m| m["ligado"] == true).map(|m| m["familia"].as_str().unwrap().into()).collect()
        };
        assert_eq!(ligados(com_a_conta(estado(), &conta("claude:a", Motor::Claude, true, false))), ["fable"], "só o Fable");
        assert_eq!(ligados(com_a_conta(estado(), &conta("claude:a", Motor::Claude, false, true))), ["opus", "sonnet", "haiku"]);
        std::fs::write(c.raiz.join(".claude/settings.json"), "{\"availableModels\": [\"opus\"]}").unwrap();
        assert_eq!(ligados(com_a_conta(estado(), &conta("claude:a", Motor::Claude, false, false))), ["opus"], "e a lista da máquina vale");
    }

    #[test]
    fn a_lista_sai_das_chavinhas_das_contas() {
        assert_eq!(lista_derivada(None, true, true), None, "tudo ligado: sem lista");
        assert_eq!(lista_derivada(None, false, true), Some(nomes(&["opus", "sonnet", "haiku"])));
        assert_eq!(lista_derivada(None, true, false), Some(nomes(&["fable"])));
        assert_eq!(lista_derivada(Some(&nomes(&["fable"])), false, false), None, "nada ligado: nunca a lista vazia");
        // Os nomes da pessoa que não são de família alguma ficam; os de família seguem as chavinhas.
        let dela = nomes(&["claude-opus-5-5", "meu-modelo"]);
        assert_eq!(lista_derivada(Some(&dela), false, true), Some(nomes(&["opus", "sonnet", "haiku", "meu-modelo"])));
        assert_eq!(lista_derivada(Some(&dela), true, true), Some(nomes(&["fable", "opus", "sonnet", "haiku", "meu-modelo"])));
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

    fn conta(ordem: &str, motor: Motor, off: bool, fable_off: bool) -> Conta {
        let mut c = crate::abas::testes::linha(motor, ordem, &[]).account;
        c.off = off;
        c.fable_off = fable_off;
        c
    }

    #[test]
    fn ajustar_grava_a_lista_e_volta_o_arquivo_byte_a_byte() {
        let c = casa("modelos-ajustar");
        let arquivo = c.raiz.join(".claude/settings.json");
        std::fs::write(&arquivo, ARQUIVO).unwrap();
        // O arquivo das contas sem o Fable já existe: nada a migrar.
        contas::gravar_desligadas(true, &Default::default()).unwrap();
        let gpt = conta("gpt:a", Motor::Codex, false, true);

        ajustar(&[conta("claude:a", Motor::Claude, false, true), conta("claude:b", Motor::Claude, false, false), gpt.clone()]).unwrap();
        assert_eq!(std::fs::read_to_string(&arquivo).unwrap(), ARQUIVO, "o Fable ligado numa conta: tudo segue");
        assert_eq!(permitidas(), None);

        ajustar(&[conta("claude:a", Motor::Claude, false, true), conta("claude:b", Motor::Claude, false, true), gpt.clone()]).unwrap();
        let texto = std::fs::read_to_string(&arquivo).unwrap();
        assert!(texto.starts_with("{\n  \"model\": \"opus[1m]\",\n  \"theme\": \"auto\",\n"), "{texto}");
        assert_eq!(permitidas(), Some(vec!["opus", "sonnet", "haiku"]), "o Fable desligado em todas: sai da máquina");
        assert_eq!(estado()[0], json!({ "familia": "fable", "nome": "Fable", "ligado": false }));

        ajustar(&[conta("claude:a", Motor::Claude, true, false), conta("claude:b", Motor::Claude, true, true)]).unwrap();
        assert_eq!(permitidas(), Some(vec!["fable"]), "a geral desligada em todas: só o Fable");

        ajustar(&[conta("claude:a", Motor::Claude, false, false)]).unwrap();
        assert_eq!(std::fs::read_to_string(&arquivo).unwrap(), ARQUIVO, "tudo ligado de novo: o arquivo como era");

        ajustar(&[gpt]).unwrap();
        assert_eq!(std::fs::read_to_string(&arquivo).unwrap(), ARQUIVO, "sem conta do Claude, a lista é da pessoa");
    }

    #[test]
    fn a_chavinha_global_do_fable_desligada_vira_a_de_cada_conta() {
        let c = casa("modelos-migrar");
        std::fs::write(c.raiz.join(".claude/settings.json"), "{\"availableModels\": [\"opus\", \"haiku\", \"sonnet\"]}").unwrap();
        let contas = [conta("claude:a", Motor::Claude, false, false), conta("claude:b", Motor::Claude, false, false)];
        ajustar(&contas).unwrap();
        assert_eq!(contas::desligadas(true), ["claude:a", "claude:b"].map(String::from).into(), "desligado em todas");
        assert_eq!(permitidas(), Some(vec!["opus", "sonnet", "haiku"]), "e a lista como estava");
        // Só na primeira vez: depois valem as chavinhas.
        ajustar(&[conta("claude:a", Motor::Claude, false, false)]).unwrap();
        assert_eq!(permitidas(), None);
    }

    #[test]
    fn sem_o_claude_code_nao_ha_modelos_e_lista_estranha_nao_e_tocada() {
        let c = casa("modelos-sem-claude");
        let so_claude = [conta("claude:a", Motor::Claude, false, true)];
        std::fs::remove_dir_all(c.raiz.join(".claude")).unwrap();
        assert_eq!(estado(), Value::Null);
        assert_eq!(ajustar(&so_claude), Ok(()), "sem o Claude Code, nada a gravar");
        std::fs::create_dir_all(c.raiz.join(".claude")).unwrap();
        let estranho = "{\"availableModels\": \"opus\"}";
        std::fs::write(c.raiz.join(".claude/settings.json"), estranho).unwrap();
        assert!(ajustar(&so_claude).unwrap_err().contains("não é uma lista"));
        assert_eq!(std::fs::read_to_string(c.raiz.join(".claude/settings.json")).unwrap(), estranho);
        assert_eq!(permitidas(), Some(Vec::new()), "o Claude Code a toma por vazia");
        // Sem arquivo, o ajuste cria um só com a lista.
        std::fs::remove_file(c.raiz.join(".claude/settings.json")).unwrap();
        contas::gravar_desligadas(true, &Default::default()).unwrap();
        ajustar(&so_claude).unwrap();
        assert_eq!(permitidas(), Some(vec!["opus", "sonnet", "haiku"]));
    }
}
