//! The Keep's control, described by itself (rex's `api list|describe|call` and its `/llms.txt`).
//!
//! Every control command is a method in `metodos()`: its name, what it does, its command line, the JSON it takes
//! and gives (JSON Schema) and an example. That table is the one place they are said. `keep api listar|descrever|
//! llms` and the control part of `keep help` print it; `keep api chamar <método> <json>` and the command line
//! (`keep ver W A …`, read by the same table) both check the input against it before anything is asked of the
//! daemon; and a debug build checks every answer against it too, so a description that drifts from the code fails
//! the tests that run it.

use std::io::{IsTerminal, Read};

use serde_json::{Map, Value, json};

use crate::controle::{self, Falha, Resposta, TEMPO_MAX, TEMPO_PADRAO, USO, falha};

/// The most input `keep api chamar` reads.
const ENTRADA_MAX: usize = 256 * 1024;
/// The longest name of a workspace or tab taken.
const NOME_MAX: u64 = 200;

pub(crate) struct Metodo {
    pub nome: &'static str,
    pub resumo: &'static str,
    /// The command line, as `keep help` and the guide show it.
    pub linha: &'static str,
    /// The input's fields given by position on the command line, in order; one ending in `...` takes the rest,
    /// joined by spaces.
    pub posicoes: &'static [&'static str],
    pub entrada: Value,
    pub saida: Value,
    pub pedido: Value,
    pub resposta: Value,
    pub notas: &'static [&'static str],
    pub faz: fn(&Value) -> Resposta,
    /// What the command line says without `--json`.
    pub texto: fn(&Value) -> String,
}

// ------------------------------------------------------------------------------------------------ the methods

const ABA: &str = "A aba ou o painel: o número (o de `keep ls --json`, campo `aba`) ou o nome (o dado no app, ou o \
                   título). Um nome que sirva a mais de uma é recusado, nunca adivinhado.";
const WORKSPACE: &str = "O workspace: o nome dele no Keep, ou o que o app lhe deu.";

fn objeto(campos: Value, obrigatorios: &[&str]) -> Value {
    json!({ "type": "object", "properties": campos, "required": obrigatorios, "additionalProperties": false })
}

fn texto(descricao: &str) -> Value {
    json!({ "type": "string", "description": descricao })
}

fn inteiro(descricao: &str) -> Value {
    json!({ "type": "integer", "description": descricao })
}

fn ou_nada(tipo: &str, descricao: &str) -> Value {
    json!({ "type": [tipo, "null"], "description": descricao })
}

fn ws() -> Value {
    json!({ "type": "string", "minLength": 1, "maxLength": NOME_MAX, "description": WORKSPACE })
}

fn alvo_aba(descricao: &str) -> Value {
    json!({ "type": ["integer", "string"], "minimum": 1, "minLength": 1, "maxLength": NOME_MAX, "description": descricao })
}

fn tempo() -> Value {
    json!({ "type": "number", "minimum": 0, "maximum": TEMPO_MAX, "default": TEMPO_PADRAO, "description": "O prazo, em segundos." })
}

fn sim() -> Value {
    json!({ "const": true })
}

fn segundos() -> Value {
    json!({ "type": "number", "description": "Quanto levou, em segundos." })
}

fn codigo() -> Value {
    ou_nada("integer", "O código de saída do comando, quando o shell o anuncia (o zsh de uma aba o faz sozinho; bash, fish e o PowerShell, não); null quando não se sabe.")
}

/// A file of a conversation (`aba.arquivos`).
fn arquivo_da_conversa() -> Value {
    objeto(
        json!({
            "caminho": texto("Onde está, neste computador."),
            "nome": texto("O nome, sem a extensão."),
            "tipo": texto("A extensão, em minúsculas; vazia sem uma."),
            "modificadoMs": inteiro("Quando mudou por último, em milissegundos unix."),
            "tamanho": inteiro("Quantos bytes tem (0 numa pasta)."),
            "pasta": { "type": "boolean", "description": "Uma pasta (os Downloads as têm)." },
        }),
        &["caminho", "nome", "tipo", "modificadoMs", "tamanho", "pasta"],
    )
}

/// A tab of `keep ls --json`.
fn aba_da_lista() -> Value {
    objeto(
        json!({
            "workspace": texto("O workspace."),
            "aba": inteiro("O número da aba ou do painel."),
            "nome": texto("O nome dado no app (um painel leva o da aba dele), senão o título."),
            "titulo": texto("O que o programa da aba diz de si (OSC 0/2)."),
            "painelDe": ou_nada("integer", "A aba ou painel de que este é um painel; null numa aba."),
            "direcao": {
                "type": ["string", "null"],
                "enum": ["direita", "abaixo", null],
                "description": "De que lado de `painelDe` o painel saiu (como os apps desenham a divisão); null numa aba.",
            },
            "flutua": {
                "type": ["object", "null"],
                "description": "O painel flutuante sobre a aba (modo, e o quadro em décimos de milésimo da aba); null na divisão.",
                "properties": {
                    "modo": { "enum": ["mostrado", "guardado"] },
                    "x": { "type": "integer" }, "y": { "type": "integer" },
                    "largura": { "type": "integer" }, "altura": { "type": "integer" },
                },
                "required": ["modo", "x", "y", "largura", "altura"],
                "additionalProperties": false,
            },
            "tamanho": objeto(json!({ "colunas": inteiro("Colunas."), "linhas": inteiro("Linhas.") }), &["colunas", "linhas"]),
            "estado": { "enum": ["idle", "running", "exited"], "description": "No prompt, rodando um comando, ou acabada." },
            "pasta": texto("Onde o programa em frente trabalha; vazio quando não se lê."),
            "comando": texto("O programa em frente (o shell, no prompt)."),
            "clientes": inteiro("Quantas janelas ou clientes a mostram."),
            "estadoDaAba": {
                "type": ["object", "null"],
                "description": "O que a aba disse de si (`keep estado`).",
                "properties": {
                    "nivel": { "enum": ["parado", "trabalhando", "bloqueado", "concluido"] },
                    "texto": { "type": "string" },
                    "desdeMs": { "type": "integer" },
                },
                "required": ["nivel", "texto", "desdeMs"],
                "additionalProperties": false,
            },
            "ia": {
                "type": ["object", "null"],
                "description": "O Claude ou o Codex que roda na aba, e a vez dele.",
                "properties": {
                    "programa": { "enum": ["claude", "codex"] },
                    "estado": { "enum": ["trabalhando", "esperando", "parado", "desconhecido"] },
                    "segundoPlano": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "O trabalho que o turno do Claude deixou rodando, como o rodapé da caixa dele conta (`1 shell`, `2 monitors`): com ele, `estado` é `trabalhando`, mas o turno acabou. Ausente quando não há.",
                    },
                    "modo": {
                        "enum": ["plan", "acceptEdits", "bypass", "auto"],
                        "description": "O modo de permissão do Claude, com o turno rodando ou a aba dizendo que trabalha (`keep estado`). Ausente no modo manual.",
                    },
                },
                "required": ["programa", "estado"],
                "additionalProperties": false,
            },
            "codigoDeSaida": ou_nada("integer", "O último código de saída anunciado pelo shell (OSC 133;D)."),
            "saidas": inteiro("Quantos fins de comando o shell anunciou: um número novo é um comando que acabou, mesmo com o código do anterior."),
        }),
        &[
            "workspace", "aba", "nome", "titulo", "painelDe", "direcao", "flutua", "tamanho", "estado", "pasta", "comando",
            "clientes", "estadoDaAba", "ia", "codigoDeSaida", "saidas",
        ],
    )
}

fn codigo_em_texto(v: &Value) -> String {
    match v.get("codigo") {
        Some(Value::Number(n)) => format!("terminou com o código {n}\n"),
        _ => String::new(),
    }
}

fn numero_em_texto(v: &Value) -> String {
    format!("{}\n", v["aba"])
}

fn nada(_: &Value) -> String {
    String::new()
}

pub(crate) fn metodos() -> Vec<Metodo> {
    vec![
        Metodo {
            nome: "ls",
            resumo: "Todas as abas e painéis de todos os workspaces, com o estado de cada um.",
            linha: "keep ls --json",
            posicoes: &[],
            entrada: objeto(json!({}), &[]),
            saida: objeto(
                json!({
                    "ok": sim(),
                    "daemon": objeto(
                        json!({ "pid": inteiro("O processo do keepd."), "inicioMs": inteiro("Quando ele começou, em milissegundos unix.") }),
                        &["pid", "inicioMs"],
                    ),
                    "abas": { "type": "array", "items": aba_da_lista(), "description": "Cada aba e painel, na ordem do keepd." },
                    "workspaces": {
                        "type": "array",
                        "description": "Cada workspace, na ordem da barra lateral do app (a que a fila da memória segue; sem app, a do keepd), com o nome que o app mostra para ele.",
                        "items": objeto(
                            json!({
                                "workspace": texto("O workspace: o nome dele no Keep."),
                                "nome": ou_nada("string", "O nome dado no app (`workspace.renomear`); null quando não há."),
                            }),
                            &["workspace", "nome"],
                        ),
                    },
                    "ordemDoApp": {
                        "type": "boolean",
                        "description": "A ordem de `workspaces` é a da barra lateral do app do Mac, que `workspace.mover` muda; false: a do keepd (ou a do app do Windows, que não se muda daqui).",
                    },
                    "senhas": {
                        "type": "array",
                        "description": "Os usos de senha guardada que esperam a aprovação da pessoa no app do Mac, para o celular pareado responder também; vazio com o app fechado.",
                        "items": objeto(
                            json!({
                                "id": texto("O pedido: aleatório, de um uso."),
                                "workspace": ou_nada("string", "O workspace da aba que pediu; null para um programa fora das abas."),
                                "aba": ou_nada("integer", "A aba que pediu; null para um programa fora das abas."),
                                "senha": texto("O nome da senha guardada."),
                                "comando": texto("O comando que roda com ela."),
                            }),
                            &["id", "workspace", "aba", "senha", "comando"],
                        ),
                    },
                }),
                &["ok", "daemon", "abas", "workspaces", "ordemDoApp", "senhas"],
            ),
            pedido: json!({}),
            resposta: json!({
                "ok": true,
                "daemon": { "pid": 4242, "inicioMs": 1796400000000u64 },
                "abas": [{
                    "workspace": "keep", "aba": 1, "nome": "testes", "titulo": "zsh", "painelDe": null, "direcao": null, "flutua": null,
                    "tamanho": { "colunas": 120, "linhas": 40 }, "estado": "idle", "pasta": "/Users/ana/keep",
                    "comando": "zsh", "clientes": 1, "estadoDaAba": null, "ia": null, "codigoDeSaida": 0, "saidas": 3,
                }],
                "workspaces": [{ "workspace": "keep", "nome": "Keep" }],
                "ordemDoApp": true,
                "senhas": [],
            }),
            notas: &["A linha de comando sem `--json` (`keep ls`) é a lista para gente, e sobe o daemon."],
            faz: controle::ls,
            texto: |v| format!("{v}\n"),
        },
        Metodo {
            nome: "ver",
            resumo: "A tela e o histórico de uma aba, em texto puro.",
            linha: "keep ver W A [--vt] [--linhas N]",
            posicoes: &["workspace", "aba"],
            entrada: objeto(
                json!({
                    "workspace": ws(),
                    "aba": alvo_aba(ABA),
                    "vt": { "type": "boolean", "default": false, "description": "Com os escapes (cores, estilos), em vez de texto puro." },
                    "linhas": { "type": "integer", "minimum": 0, "maximum": 1_000_000, "description": "Só as últimas N linhas." },
                }),
                &["workspace", "aba"],
            ),
            saida: objeto(
                json!({ "ok": sim(), "workspace": texto("O workspace."), "aba": inteiro("A aba."), "texto": texto("A tela, sem as linhas vazias do fim.") }),
                &["ok", "workspace", "aba", "texto"],
            ),
            pedido: json!({ "workspace": "keep", "aba": 1, "linhas": 2 }),
            resposta: json!({ "ok": true, "workspace": "keep", "aba": 1, "texto": "test result: ok. 28 passed\n$ " }),
            notas: &[],
            faz: controle::ver,
            texto: |v| {
                let t = v["texto"].as_str().unwrap_or_default();
                if t.is_empty() { String::new() } else { format!("{t}\n") }
            },
        },
        Metodo {
            nome: "enviar",
            resumo: "Digita numa aba, na ordem dada, como um teclado: texto e teclas. O texto para uma IA vai com o Enter; nas outras, Enter só quando pedido.",
            linha: "keep enviar W A [--texto T] [--tecla K]...",
            posicoes: &["workspace", "aba"],
            entrada: objeto(
                json!({
                    "workspace": ws(),
                    "aba": alvo_aba(ABA),
                    "sequencia": {
                        "type": "array",
                        "minItems": 1,
                        "maxItems": 1000,
                        "description": "O que digitar, na ordem: cada item é um texto ou uma tecla (na linha de comando, \
                                        cada --texto e --tecla, na ordem dada). Até 64 KiB ao todo.",
                        "items": {
                            "type": "object",
                            "properties": {
                                "texto": { "type": "string", "maxLength": 65536, "description": "Texto, sem caracteres de controle (quebra de linha, Esc): o que aperta tecla é só `tecla`." },
                                "tecla": { "type": "string", "enum": controle::nomes_das_teclas(), "description": "Uma tecla." },
                            },
                            "minProperties": 1,
                            "maxProperties": 1,
                            "additionalProperties": false,
                        },
                    },
                }),
                &["workspace", "aba", "sequencia"],
            ),
            saida: objeto(
                json!({ "ok": sim(), "workspace": texto("O workspace."), "aba": inteiro("A aba."), "bytes": inteiro("Quantos bytes foram digitados.") }),
                &["ok", "workspace", "aba", "bytes"],
            ),
            pedido: json!({ "workspace": "keep", "aba": 1, "sequencia": [{ "texto": "make test" }, { "tecla": "enter" }] }),
            resposta: json!({ "ok": true, "workspace": "keep", "aba": 1, "bytes": 10 }),
            notas: &[
                "Nada é executado neste computador: os bytes vão para o programa da aba, seja ele qual for.",
                "Numa aba com o Claude ou o Codex, um texto é uma mensagem: o Keep espera vê-lo na caixa e aperta Enter até ele sair dela, com `--tecla enter` ou sem. O rascunho que estava na caixa do Claude volta depois. Com uma pergunta na tela, o texto sozinho é digitado sem Enter.",
            ],
            faz: controle::enviar,
            texto: nada,
        },
        Metodo {
            nome: "esperar",
            resumo: "Espera o comando da aba terminar (e diz o código de saída, quando o shell o anuncia) ou um texto aparecer na tela.",
            linha: "keep esperar W A [--tempo S] [--ate TEXTO]",
            posicoes: &["workspace", "aba"],
            entrada: objeto(
                json!({
                    "workspace": ws(),
                    "aba": alvo_aba(ABA),
                    "tempo": tempo(),
                    "ate": { "type": "string", "maxLength": 4096, "description": "Espera este texto estar na tela, em vez do fim do comando." },
                }),
                &["workspace", "aba"],
            ),
            saida: objeto(
                json!({
                    "ok": sim(),
                    "workspace": texto("O workspace."),
                    "aba": inteiro("A aba."),
                    "terminou": sim(),
                    "codigo": codigo(),
                    "achou": texto("O texto que apareceu (com `ate`)."),
                    "segundos": segundos(),
                }),
                &["ok", "workspace", "aba", "segundos"],
            ),
            pedido: json!({ "workspace": "keep", "aba": 1, "tempo": 600 }),
            resposta: json!({ "ok": true, "workspace": "keep", "aba": 1, "terminou": true, "codigo": 0, "segundos": 41.2 }),
            notas: &["Um código diferente de 0 sai com 1; o tempo esgotado também (erro `tempo`)."],
            faz: controle::esperar,
            texto: codigo_em_texto,
        },
        Metodo {
            nome: "rodar",
            resumo: "Digita um comando no prompt do shell de uma aba e aperta Enter; com esperar, espera ele terminar e sai com o código dele.",
            linha: "keep rodar W A [--esperar] [--tempo S] -- COMANDO...",
            posicoes: &["workspace", "aba", "comando..."],
            entrada: objeto(
                json!({
                    "workspace": ws(),
                    "aba": alvo_aba(ABA),
                    "comando": { "type": "string", "minLength": 1, "maxLength": 65535, "description": "A linha a digitar, sem quebra de linha. Na linha de comando, as palavras depois de `--`, juntas por espaço (como no ssh)." },
                    "esperar": { "type": "boolean", "default": false, "description": "Espera o comando terminar e sai com o código dele." },
                    "tempo": tempo(),
                }),
                &["workspace", "aba", "comando"],
            ),
            saida: objeto(
                json!({
                    "ok": sim(),
                    "workspace": texto("O workspace."),
                    "aba": inteiro("A aba."),
                    "comando": texto("O que foi digitado."),
                    "terminou": sim(),
                    "codigo": codigo(),
                    "segundos": segundos(),
                }),
                &["ok", "workspace", "aba", "comando"],
            ),
            pedido: json!({ "workspace": "keep", "aba": 2, "comando": "cargo test -q", "esperar": true }),
            resposta: json!({ "ok": true, "workspace": "keep", "aba": 2, "comando": "cargo test -q", "terminou": true, "codigo": 101, "segundos": 73.5 }),
            notas: &[
                "Só no prompt do shell: uma aba rodando outro programa (um editor, um Claude) é recusada com o erro `ocupada` — `enviar` digita em qualquer programa.",
                "Com `esperar`, o código de saída do keep é o do comando (0 a 255); sem o código anunciado (bash, fish, PowerShell), 0 e `codigo` null. Os erros do próprio keep vêm em `erro`.",
            ],
            faz: controle::rodar,
            texto: codigo_em_texto,
        },
        Metodo {
            nome: "dividir",
            resumo: "Divide um painel: abre um novo à direita (ou abaixo) dele, na pasta onde ele trabalha. Devolve o número do painel novo.",
            linha: "keep dividir W A [--direita|--abaixo]",
            posicoes: &["workspace", "aba"],
            entrada: objeto(
                json!({
                    "workspace": ws(),
                    "aba": alvo_aba(ABA),
                    "direcao": { "type": "string", "enum": ["direita", "abaixo"], "default": "direita", "description": "Onde o painel novo fica." },
                }),
                &["workspace", "aba"],
            ),
            saida: objeto(
                json!({
                    "ok": sim(),
                    "workspace": texto("O workspace."),
                    "aba": inteiro("O painel novo."),
                    "painelDe": inteiro("O painel dividido."),
                    "direcao": { "enum": ["direita", "abaixo"] },
                }),
                &["ok", "workspace", "aba", "painelDe", "direcao"],
            ),
            pedido: json!({ "workspace": "keep", "aba": 1, "direcao": "abaixo" }),
            resposta: json!({ "ok": true, "workspace": "keep", "aba": 5, "painelDe": 1, "direcao": "abaixo" }),
            notas: &["O painel novo aparece na janela que mostra a aba; fecha-se com `aba.fechar`."],
            faz: controle::dividir,
            texto: numero_em_texto,
        },
        Metodo {
            nome: "aba.nova",
            resumo: "Abre uma aba num workspace (que é criado se não houver um com esse nome), sem anexar a ela. Devolve o número da aba.",
            linha: "keep aba nova W [--pasta P] [--nome N]",
            posicoes: &["workspace"],
            entrada: objeto(
                json!({
                    "workspace": ws(),
                    "pasta": { "type": "string", "minLength": 1, "maxLength": 4096, "description": "Onde o shell da aba começa; o padrão é a pasta de onde o comando roda." },
                    "nome": { "type": "string", "maxLength": NOME_MAX, "description": "O nome da aba no app." },
                }),
                &["workspace"],
            ),
            saida: objeto(
                json!({ "ok": sim(), "workspace": texto("O workspace."), "aba": inteiro("A aba nova."), "nome": ou_nada("string", "O nome dado.") }),
                &["ok", "workspace", "aba", "nome"],
            ),
            pedido: json!({ "workspace": "keep", "pasta": "/Users/ana/keep", "nome": "deploy" }),
            resposta: json!({ "ok": true, "workspace": "keep", "aba": 7, "nome": "deploy" }),
            notas: &[],
            faz: controle::aba_nova,
            texto: numero_em_texto,
        },
        Metodo {
            nome: "aba.renomear",
            resumo: "Dá nome a uma aba no app (um painel dá nome à aba dele). Nome vazio devolve à aba o título do programa.",
            linha: "keep aba renomear W A NOME...",
            posicoes: &["workspace", "aba", "nome..."],
            entrada: objeto(
                json!({
                    "workspace": ws(),
                    "aba": alvo_aba(ABA),
                    "nome": { "type": "string", "maxLength": NOME_MAX, "description": "O nome; vazio tira o que havia." },
                }),
                &["workspace", "aba", "nome"],
            ),
            saida: objeto(
                json!({ "ok": sim(), "workspace": texto("O workspace."), "aba": inteiro("A aba."), "nome": ou_nada("string", "O nome; null quando foi tirado.") }),
                &["ok", "workspace", "aba", "nome"],
            ),
            pedido: json!({ "workspace": "keep", "aba": 2, "nome": "testes" }),
            resposta: json!({ "ok": true, "workspace": "keep", "aba": 2, "nome": "testes" }),
            notas: &[],
            faz: controle::aba_renomear,
            texto: nada,
        },
        Metodo {
            nome: "aba.mover",
            resumo: "Leva uma aba (ou um painel, com os painéis dele) a outro workspace; ou, no mesmo workspace, um painel para junto de outro, ou para uma aba só dele.",
            linha: "keep aba mover W A (--para W2 | --junto B [--direita|--abaixo] | --solta)",
            posicoes: &["workspace", "aba"],
            entrada: objeto(
                json!({
                    "workspace": ws(),
                    "aba": alvo_aba(ABA),
                    "para": { "type": "string", "minLength": 1, "maxLength": NOME_MAX, "description": "O workspace para onde a aba vai (criado se não houver)." },
                    "junto": alvo_aba("O painel ao lado do qual este vai ficar, no mesmo workspace."),
                    "direcao": { "type": "string", "enum": ["direita", "abaixo"], "default": "direita", "description": "De que lado de `junto`." },
                    "solta": { "type": "boolean", "description": "O painel sai da divisão para uma aba só dele." },
                }),
                &["workspace", "aba"],
            ),
            saida: objeto(
                json!({
                    "ok": sim(),
                    "workspace": texto("Onde a aba está agora."),
                    "aba": inteiro("O número dela agora (muda ao mudar de workspace)."),
                    "de": objeto(json!({ "workspace": texto("De onde veio."), "aba": inteiro("O número que tinha.") }), &["workspace", "aba"]),
                    "painelDe": ou_nada("integer", "O painel de que ele é painel agora; null numa aba."),
                }),
                &["ok", "workspace", "aba"],
            ),
            pedido: json!({ "workspace": "keep", "aba": 3, "junto": 1, "direcao": "abaixo" }),
            resposta: json!({ "ok": true, "workspace": "keep", "aba": 3, "painelDe": 1 }),
            notas: &[
                "Uma e só uma de `para`, `junto` e `solta`.",
                "Os painéis que estavam divididos a partir do que sai ficam no lugar dele, como ao arrastar um painel no app.",
            ],
            faz: controle::aba_mover,
            texto: numero_em_texto,
        },
        Metodo {
            nome: "aba.fechar",
            resumo: "Fecha uma aba com os painéis dela, ou um painel só, como o app fecha: por 1 minuto ela pode ser reaberta (⇧⌘T, Ctrl+Shift+Alt+T).",
            linha: "keep aba fechar W A",
            posicoes: &["workspace", "aba"],
            entrada: objeto(json!({ "workspace": ws(), "aba": alvo_aba(ABA) }), &["workspace", "aba"]),
            saida: objeto(
                json!({
                    "ok": sim(),
                    "workspace": texto("O workspace."),
                    "aba": inteiro("A aba ou painel fechado."),
                    "fechadas": { "type": "array", "items": { "type": "integer" }, "description": "Os números fechados: a aba e os painéis dela." },
                }),
                &["ok", "workspace", "aba", "fechadas"],
            ),
            pedido: json!({ "workspace": "keep", "aba": 5 }),
            resposta: json!({ "ok": true, "workspace": "keep", "aba": 5, "fechadas": [5] }),
            notas: &["Feche só o que você abriu: o shell da aba e o que roda nela acabam quando o minuto passa."],
            faz: controle::aba_fechar,
            texto: nada,
        },
        Metodo {
            nome: "workspace.renomear",
            resumo: "Dá nome a um workspace no app. Nome vazio, ou o do próprio workspace, devolve o dele.",
            linha: "keep workspace renomear W NOME...",
            posicoes: &["workspace", "nome..."],
            entrada: objeto(
                json!({
                    "workspace": ws(),
                    "nome": { "type": "string", "maxLength": NOME_MAX, "description": "O nome; vazio tira o que havia." },
                }),
                &["workspace", "nome"],
            ),
            saida: objeto(
                json!({ "ok": sim(), "workspace": texto("O workspace: o nome dele no Keep."), "nome": ou_nada("string", "O nome; null quando foi tirado.") }),
                &["ok", "workspace", "nome"],
            ),
            pedido: json!({ "workspace": "keep", "nome": "Keep (app)" }),
            resposta: json!({ "ok": true, "workspace": "keep", "nome": "Keep (app)" }),
            notas: &[
                "O workspace guarda o nome dele no Keep, que os comandos e `keep ls` usam: o dado muda o que os apps mostram, e também acha o workspace.",
            ],
            faz: controle::workspace_renomear,
            texto: nada,
        },
        Metodo {
            nome: "workspace.mover",
            resumo: "Muda a ordem dos workspaces na barra lateral do app do Mac, a que a fila da memória segue: o workspace logo antes de outro, ou no fim.",
            linha: "keep workspace mover W [--antes OUTRO]",
            posicoes: &["workspace"],
            entrada: objeto(
                json!({
                    "workspace": ws(),
                    "antes": {
                        "type": ["string", "null"],
                        "minLength": 1,
                        "maxLength": NOME_MAX,
                        "description": "O workspace que fica logo depois dele; sem ele, ou null, vai para o fim.",
                    },
                }),
                &["workspace"],
            ),
            saida: objeto(
                json!({
                    "ok": sim(),
                    "workspace": texto("O workspace: o nome dele no Keep."),
                    "ordem": { "type": "array", "items": { "type": "string" }, "description": "Os workspaces na ordem nova, a de `keep ls --json`." },
                }),
                &["ok", "workspace", "ordem"],
            ),
            pedido: json!({ "workspace": "deploy", "antes": "keep" }),
            resposta: json!({ "ok": true, "workspace": "deploy", "ordem": ["deploy", "keep", "notas"] }),
            notas: &[
                "A ordem é a da barra lateral do app do Keep no Mac (o `windows.json` dele), que a fila da memória segue: quem está acima abre primeiro quando a memória libera. O app a relê e mostra em segundos, e `keep ls --json` a diz na hora (`ordemDoApp`), também quando a pessoa reordena no app.",
                "Com mais de uma janela, cada workspace fica na janela dele, e a ordem muda dentro dela. Um workspace que nenhuma janela mostra entra na janela de `antes` (sem ele, na última).",
                "Sem o app do Mac neste computador, o erro é `sem-app`, e a ordem é a do keepd.",
            ],
            faz: controle::workspace_mover,
            texto: |v| v["ordem"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|w| format!("{w}\n")).collect(),
        },
        Metodo {
            nome: "aba.arquivos",
            resumo: "Os arquivos da conversa do Claude Code ou do Codex numa aba: os que a pessoa mandou, os que a conversa fez para ela, e os Downloads deste computador.",
            linha: "keep aba arquivos W A",
            posicoes: &["workspace", "aba"],
            entrada: objeto(json!({ "workspace": ws(), "aba": alvo_aba(ABA) }), &["workspace", "aba"]),
            saida: objeto(
                json!({
                    "ok": sim(),
                    "workspace": texto("O workspace."),
                    "aba": inteiro("A aba ou o painel."),
                    "conversa": {
                        "type": ["object", "null"],
                        "description": "A conversa do Claude Code ou do Codex na aba (a transcrição e o id); null sem uma.",
                        "properties": { "transcricao": { "type": "string" }, "sessao": { "type": "string" } },
                        "required": ["transcricao", "sessao"],
                        "additionalProperties": false,
                    },
                    "enviados": { "type": "array", "items": arquivo_da_conversa(), "description": "Os que a pessoa mandou à conversa (colados, soltos, nomeados), o mais novo primeiro." },
                    "feitos": { "type": "array", "items": arquivo_da_conversa(), "description": "Os que a conversa fez e mostrou à pessoa, o mais novo primeiro." },
                    "downloads": { "type": "array", "items": arquivo_da_conversa(), "description": "A pasta Downloads deste computador, a mais nova primeiro." },
                    "downloadsNegado": { "type": "boolean", "description": "A pasta Downloads existe, mas não deu para lê-la (não é o mesmo que vazia)." },
                }),
                &["ok", "workspace", "aba", "conversa", "enviados", "feitos", "downloads", "downloadsNegado"],
            ),
            pedido: json!({ "workspace": "keep", "aba": 2 }),
            resposta: json!({
                "ok": true, "workspace": "keep", "aba": 2,
                "conversa": { "transcricao": "/Users/ana/.claude/projects/-Users-ana-keep/5c2f.jsonl", "sessao": "5c2f" },
                "enviados": [],
                "feitos": [{ "caminho": "/Users/ana/keep/relatorio.pdf", "nome": "relatorio", "tipo": "pdf", "modificadoMs": 1796400000000u64, "tamanho": 48213, "pasta": false }],
                "downloads": [],
                "downloadsNegado": false,
            }),
            notas: &[
                "Lido na transcrição, neste computador, a cada pedido: as regras são as do painel de arquivos dos apps (o leitor é o mesmo).",
                "Uma aba sem conversa (outro programa, um Claude que ainda não respondeu, um Codex que ainda não deu nome à conversa) diz `conversa` null, com as listas vazias. A do Codex é achada pelo nome que a linha de status dele dá à conversa, no `session_index.jsonl` da casa do Codex (`CODEX_HOME`, ou `~/.codex`).",
            ],
            faz: controle::arquivos,
            texto: |v| {
                let mut s = String::new();
                for lista in ["feitos", "enviados"] {
                    for a in v[lista].as_array().into_iter().flatten() {
                        s += &format!("{}\n", a["caminho"].as_str().unwrap_or_default());
                    }
                }
                s
            },
        },
        Metodo {
            nome: "caminhos",
            resumo: "Quais dos caminhos dados existem neste computador, e se cada um é um arquivo ou uma pasta: o que um app noutro aparelho faz de link no texto de uma aba (o do Android, pelo SSH).",
            linha: "keep caminhos CAMINHO...",
            posicoes: &["caminhos..."],
            entrada: objeto(
                json!({
                    "caminhos": {
                        "type": "array",
                        "maxItems": 512,
                        "description": "Os caminhos, inteiros (o `~` não é aberto aqui: a resposta diz a casa).",
                        "items": { "type": "string", "maxLength": 4096 },
                    },
                }),
                &["caminhos"],
            ),
            saida: objeto(
                json!({
                    "ok": sim(),
                    "casa": texto("A pasta da pessoa neste computador, para o `~` de um caminho."),
                    "achados": {
                        "type": "array",
                        "description": "Para cada caminho dado, na mesma ordem: o que ele é, ou null se não existe (ou se fica noutro computador: um compartilhamento de rede não é perguntado).",
                        "items": {
                            "type": ["object", "null"],
                            "properties": { "caminho": { "type": "string" }, "pasta": { "type": "boolean" } },
                            "required": ["caminho", "pasta"],
                            "additionalProperties": false,
                        },
                    },
                }),
                &["ok", "casa", "achados"],
            ),
            pedido: json!({ "caminhos": ["/Users/ana/keep/relatorio.pdf", "/Users/ana/keep/src"] }),
            resposta: json!({
                "ok": true, "casa": "/Users/ana",
                "achados": [{ "caminho": "/Users/ana/keep/relatorio.pdf", "pasta": false }, null],
            }),
            notas: &[
                "Pergunta ao sistema de arquivos daqui, como os links do texto de uma aba no app do Windows: quem chama escreve cada caminho de todos os jeitos que ele pode ter sido escrito e fica com o primeiro que existe.",
                "Leva no máximo 2 s: um disco que não responde deixa os seus caminhos de fora, como se não existissem.",
            ],
            faz: controle::caminhos,
            texto: |v| {
                let mut s = String::new();
                for a in v["achados"].as_array().into_iter().flatten().filter(|a| a.is_object()) {
                    s += &format!("{}{}\n", a["caminho"].as_str().unwrap_or_default(), if a["pasta"] == true { "/" } else { "" });
                }
                s
            },
        },
        Metodo {
            nome: "pastas",
            resumo: "As pastas aonde a pessoa vai neste computador, as de mais visitas e mais recentes primeiro, como o zoxide as guarda: onde um app noutro aparelho abre uma aba nova (o do Android, pelo SSH).",
            linha: "keep pastas",
            posicoes: &[],
            entrada: objeto(json!({}), &[]),
            saida: objeto(
                json!({
                    "ok": sim(),
                    "pastas": {
                        "type": "array",
                        "maxItems": 200,
                        "description": "Os caminhos, cada um uma vez, na ordem do zoxide; vazia sem o zoxide aqui.",
                        "items": { "type": "string" },
                    },
                }),
                &["ok", "pastas"],
            ),
            pedido: json!({}),
            resposta: json!({ "ok": true, "pastas": ["/Users/ana/keep", "/Users/ana/www/vendas"] }),
            notas: &[
                "O `zoxide query --list` daqui, sem shell: procurado no PATH e onde os instaladores o põem. Sem ele, ou sem resposta em 1,5 s, a lista vem vazia.",
                "No máximo 200 pastas, como no seletor do app do Windows, que lê as mesmas.",
            ],
            faz: controle::pastas,
            texto: |v| v["pastas"].as_array().into_iter().flatten().map(|p| format!("{}\n", p.as_str().unwrap_or_default())).collect(),
        },
        Metodo {
            nome: "estado",
            resumo: "Rodado dentro de uma aba: diz o que ela está fazendo, mostrado na aba e na barra lateral. Com workspace e aba, o de outra.",
            linha: "keep estado TEXTO... [--nivel parado|trabalhando|bloqueado|concluido] [--workspace W --aba A] | keep estado --limpar",
            posicoes: &["texto..."],
            entrada: objeto(
                json!({
                    "workspace": { "type": "string", "minLength": 1, "maxLength": NOME_MAX, "description": "Com `aba`, a aba a marcar, de fora dela (as funções de um config.lua, um script): o workspace." },
                    "aba": alvo_aba("Com `workspace`, a aba a marcar: o número ou o nome. Os dois, ou nenhum."),
                    "texto": { "type": "string", "maxLength": 4096, "description": "O que a aba está fazendo (limpo de controles e cortado em 200 caracteres)." },
                    "nivel": { "type": "string", "enum": ["parado", "trabalhando", "bloqueado", "concluido", "concluído"], "default": "trabalhando", "description": "trabalhando e bloqueado valem enquanto um comando roda na aba; parado e concluido ficam até serem trocados ou limpos." },
                    "limpar": { "type": "boolean", "description": "Tira o estado (sem texto nem nível)." },
                }),
                &[],
            ),
            saida: objeto(
                json!({
                    "ok": sim(),
                    "workspace": texto("O workspace."),
                    "aba": inteiro("A aba."),
                    "nivel": texto("O nível dito (vazio ao limpar)."),
                    "texto": texto("O texto como ficou."),
                    "via": { "enum": ["keepd", "terminal"], "description": "Pelo socket, ou pela marca OSC 7501 no terminal da aba (quem não alcança o socket)." },
                    "terminal": texto("O terminal em que a marca foi escrita."),
                }),
                &["ok", "nivel", "texto", "via"],
            ),
            pedido: json!({ "texto": "deploy em produção", "nivel": "bloqueado" }),
            resposta: json!({ "ok": true, "workspace": "keep", "aba": 2, "nivel": "bloqueado", "texto": "deploy em produção", "via": "keepd" }),
            notas: &[
                "Fora de uma aba do Keep, o erro é `fora-do-keep`.",
                "Com `workspace` e `aba`, marca aquela aba, de onde for, só pelo socket (`keep estado 'falhou' --nivel bloqueado --workspace api --aba 2`); um sem o outro é erro de uso.",
            ],
            faz: controle::estado,
            texto: nada,
        },
        Metodo {
            nome: "quem",
            resumo: "Quem e onde: o keep, o daemon (processo e versão), o socket, o usuário, o computador e a aba em que você está.",
            linha: "keep quem",
            posicoes: &[],
            entrada: objeto(json!({}), &[]),
            saida: objeto(
                json!({
                    "ok": sim(),
                    "versao": texto("A versão deste keep."),
                    "usuario": texto("O usuário."),
                    "uid": ou_nada("integer", "O uid (null no Windows)."),
                    "host": texto("O nome deste computador."),
                    "socket": texto("O endereço do keepd (socket unix ou pipe do Windows)."),
                    "daemon": objeto(
                        json!({
                            "pid": inteiro("O processo do keepd."),
                            "inicioMs": inteiro("Quando ele começou, em milissegundos unix."),
                            "versao": ou_nada("string", "A versão dele; null num keepd de antes da pergunta (vale depois do próximo reinício do computador)."),
                        }),
                        &["pid", "inicioMs", "versao"],
                    ),
                    "aqui": {
                        "type": ["object", "null"],
                        "description": "A aba em que este comando roda; null fora de uma aba do Keep.",
                        "properties": { "workspace": { "type": "string" }, "aba": { "type": ["integer", "null"] } },
                        "required": ["workspace", "aba"],
                        "additionalProperties": false,
                    },
                    "workspaces": inteiro("Quantos workspaces há."),
                    "abas": inteiro("Quantas abas e painéis vivos há."),
                }),
                &["ok", "versao", "usuario", "uid", "host", "socket", "daemon", "aqui", "workspaces", "abas"],
            ),
            pedido: json!({}),
            resposta: json!({
                "ok": true, "versao": keep_proto::VERSION, "usuario": "ana", "uid": 501, "host": "mac-da-ana",
                "socket": "/var/folders/xy/T/keep-ana.sock",
                "daemon": { "pid": 4242, "inicioMs": 1796400000000u64, "versao": keep_proto::VERSION },
                "aqui": { "workspace": "keep", "aba": 2 }, "workspaces": 3, "abas": 9,
            }),
            notas: &[],
            faz: controle::quem,
            texto: |v| {
                let d = &v["daemon"];
                let versao = d["versao"].as_str().map(|s| format!("versão {s}")).unwrap_or_else(|| "de antes da versão 0.3.132".into());
                let aqui = match &v["aqui"] {
                    Value::Object(a) => format!("workspace {}, aba {}", a["workspace"], a["aba"]),
                    _ => "fora de uma aba do Keep".into(),
                };
                format!(
                    "keep {} · {}@{}\nkeepd: pid {}, {versao}\nsocket: {}\naqui: {aqui}\n{} workspaces, {} abas\n",
                    v["versao"].as_str().unwrap_or_default(),
                    v["usuario"].as_str().unwrap_or_default(),
                    v["host"].as_str().unwrap_or_default(),
                    d["pid"],
                    v["socket"].as_str().unwrap_or_default(),
                    v["workspaces"],
                    v["abas"],
                )
            },
        },
    ]
}

// ------------------------------------------------------------------------------------------- the schema's check

fn tipos(esquema: &Value) -> Vec<&str> {
    match &esquema["type"] {
        Value::String(t) => vec![t.as_str()],
        Value::Array(ts) => ts.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

fn e_do_tipo(v: &Value, tipo: &str) -> bool {
    match tipo {
        "object" => v.is_object(),
        "array" => v.is_array(),
        "string" => v.is_string(),
        "boolean" => v.is_boolean(),
        "null" => v.is_null(),
        "number" => v.is_number(),
        "integer" => v.is_i64() || v.is_u64(),
        _ => false,
    }
}

fn nome_do_tipo(tipo: &str) -> &str {
    match tipo {
        "object" => "um objeto",
        "array" => "uma lista",
        "string" => "um texto",
        "boolean" => "true ou false",
        "null" => "null",
        "number" => "um número",
        "integer" => "um número inteiro",
        outro => outro,
    }
}

/// Whether `v` is what `esquema` says, by the part of JSON Schema the table uses; else what is not, and where.
pub(crate) fn confere(esquema: &Value, v: &Value, onde: &str) -> Result<(), String> {
    let tipos = tipos(esquema);
    if !tipos.is_empty() && !tipos.iter().any(|t| e_do_tipo(v, t)) {
        let nomes: Vec<&str> = tipos.iter().map(|t| nome_do_tipo(t)).collect();
        return Err(format!("{onde}: esperado {}", nomes.join(" ou ")));
    }
    if let Some(c) = esquema.get("const") {
        if v != c {
            return Err(format!("{onde}: esperado {c}"));
        }
    }
    if let Some(valores) = esquema["enum"].as_array() {
        if !valores.contains(v) {
            let lista: Vec<String> = valores.iter().map(Value::to_string).collect();
            return Err(format!("{onde}: um de {}", lista.join(", ")));
        }
    }
    let limite = |chave: &str| esquema[chave].as_f64();
    match v {
        Value::String(s) => {
            let n = s.chars().count() as f64;
            if limite("minLength").is_some_and(|m| n < m) {
                return Err(format!("{onde}: vazio"));
            }
            if let Some(m) = limite("maxLength").filter(|m| n > *m) {
                return Err(format!("{onde}: mais de {m} caracteres"));
            }
        }
        Value::Number(x) => {
            let x = x.as_f64().unwrap_or(f64::NAN);
            if let Some(m) = limite("minimum").filter(|m| !(x >= *m)) {
                return Err(format!("{onde}: menor que {m}"));
            }
            if let Some(m) = limite("maximum").filter(|m| !(x <= *m)) {
                return Err(format!("{onde}: maior que {m}"));
            }
        }
        Value::Array(itens) => {
            let n = itens.len() as f64;
            if let Some(m) = limite("minItems").filter(|m| n < *m) {
                return Err(format!("{onde}: menos de {m} itens"));
            }
            if let Some(m) = limite("maxItems").filter(|m| n > *m) {
                return Err(format!("{onde}: mais de {m} itens"));
            }
            if let Some(item) = esquema.get("items") {
                for (i, x) in itens.iter().enumerate() {
                    confere(item, x, &format!("{onde}[{i}]"))?;
                }
            }
        }
        Value::Object(campos) => {
            for falta in esquema["required"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                if !campos.contains_key(falta) {
                    return Err(format!("{onde}: falta o campo {falta}"));
                }
            }
            let n = campos.len() as f64;
            if limite("minProperties").is_some_and(|m| n < m) || limite("maxProperties").is_some_and(|m| n > m) {
                let props: Vec<&String> = esquema["properties"].as_object().map(|p| p.keys().collect()).unwrap_or_default();
                return Err(format!("{onde}: um e só um destes campos: {}", props.iter().map(|k| k.as_str()).collect::<Vec<_>>().join(", ")));
            }
            for (k, x) in campos {
                match esquema["properties"].get(k) {
                    Some(sub) => confere(sub, x, &format!("{onde}.{k}"))?,
                    None if esquema["additionalProperties"] == false => return Err(format!("{onde}: campo desconhecido {k}")),
                    None => {}
                }
            }
        }
        _ => {}
    }
    Ok(())
}

// ------------------------------------------------------------------------------------------ the command line

/// A value typed on the command line as the field `campo` takes it: a number for a number, the text for a text
/// (a value of an enum in any case: `--nivel Concluido`).
fn do_texto(campo: &Value, nome: &str, v: String) -> Result<Value, Falha> {
    let tipos = tipos(campo);
    if tipos.contains(&"integer") {
        if let Ok(n) = v.parse::<i64>() {
            return Ok(json!(n));
        }
    }
    if tipos.contains(&"number") {
        if let Some(n) = v.parse::<f64>().ok().filter(|n| n.is_finite()) {
            return Ok(json!(n));
        }
    }
    if tipos.contains(&"string") {
        return Ok(Value::String(if campo["enum"].is_array() { v.to_lowercase() } else { v }));
    }
    let o_que = if tipos.contains(&"integer") { "um número inteiro" } else { "um número" };
    Err(falha(USO, "uso", format!("--{nome} pede {o_que}")))
}

/// The command line as the method's input: the positionals by `posicoes`; `--campo valor` (or `--campo=valor`) by
/// the field's type; `--campo` alone for a boolean, and for a value of a field's enum (`--abaixo` is `direcao:
/// abaixo`); the fields of a list's objects fill it in the order given (`--texto ls --tecla enter`). `--json` is the
/// answer's form, and `--` ends the flags.
pub(crate) fn da_linha(m: &Metodo, args: &[String]) -> Result<Value, Falha> {
    let uso = |mensagem: String| falha(USO, "uso", format!("{mensagem} (uso: {})", m.linha));
    let campos = m.entrada["properties"].as_object().cloned().unwrap_or_default();
    let mut e = Map::new();
    let mut posicoes = Vec::new();
    let mut so_posicoes = false;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        i += 1;
        let Some(flag) = a.strip_prefix("--").filter(|_| !so_posicoes) else {
            posicoes.push(a.clone());
            continue;
        };
        if flag.is_empty() {
            so_posicoes = true;
            continue;
        }
        if flag == "json" {
            continue;
        }
        let (nome, junto) = match flag.split_once('=') {
            Some((n, v)) => (n, Some(v.to_string())),
            None => (flag, None),
        };
        // A field of the method; else a field of the objects of one of its lists.
        let alvo = campos
            .get(nome)
            .map(|c| (nome.to_string(), c.clone(), false))
            .or_else(|| campos.iter().find_map(|(lista, c)| c["items"]["properties"].get(nome).map(|f| (lista.clone(), f.clone(), true))));
        let Some((chave, campo, na_lista)) = alvo else {
            // A value of an enum, alone.
            if let Some((chave, _)) = campos.iter().find(|(_, c)| junto.is_none() && c["enum"].as_array().is_some_and(|v| v.iter().any(|x| x == nome))) {
                e.insert(chave.clone(), Value::String(nome.to_string()));
                continue;
            }
            return Err(uso(format!("opção desconhecida: --{nome}")));
        };
        if tipos(&campo) == ["boolean"] {
            if junto.is_some() {
                return Err(uso(format!("--{nome} não leva valor")));
            }
            e.insert(chave, Value::Bool(true));
            continue;
        }
        let valor = match junto {
            Some(v) => v,
            None => {
                let v = args.get(i).cloned().ok_or_else(|| uso(format!("--{nome} pede um valor")))?;
                i += 1;
                v
            }
        };
        let valor = do_texto(&campo, nome, valor)?;
        if na_lista {
            let lista = e.entry(chave).or_insert_with(|| json!([]));
            if let Some(l) = lista.as_array_mut() {
                l.push(json!({ nome: valor }));
            }
        } else {
            e.insert(chave, valor);
        }
    }
    let mut resto = posicoes.into_iter();
    for p in m.posicoes {
        if let Some(nome) = p.strip_suffix("...") {
            let palavras: Vec<String> = resto.by_ref().collect();
            if !palavras.is_empty() {
                // A list takes one word an item; text, the words joined.
                let lista = campos.get(nome).is_some_and(|c| tipos(c) == ["array"]);
                e.insert(nome.to_string(), if lista { json!(palavras) } else { Value::String(palavras.join(" ")) });
            }
        } else if let Some(v) = resto.next() {
            e.insert(p.to_string(), do_texto(&campos[*p], p, v)?);
        }
    }
    if let Some(a_mais) = resto.next() {
        return Err(uso(format!("argumento a mais: {a_mais}")));
    }
    Ok(Value::Object(e))
}

/// `--json` anywhere before `--`, to answer even a bad flag in JSON.
pub(crate) fn quer_json(args: &[String]) -> bool {
    args.iter().take_while(|a| *a != "--").any(|a| a == "--json")
}

/// The method run on an input already checked. A debug build holds the answer to the schema too: a method that
/// says something its description does not is a bug of this table, found by whatever test runs it.
fn executa(m: &Metodo, e: &Value) -> Resposta {
    let r = (m.faz)(e);
    #[cfg(debug_assertions)]
    if let Ok((v, _)) = &r {
        if let Err(erro) = confere(&m.saida, v, "saida") {
            panic!("keep {}: a resposta não segue o esquema do método ({erro}): {v}", m.nome);
        }
    }
    r
}

/// `keep <comando> …`: the method of that name, its input from the command line, its answer as text or `--json`.
pub fn cli(nome: &str, args: &[String]) -> i32 {
    let json = quer_json(args);
    let metodos = metodos();
    let Some(m) = metodos.iter().find(|m| m.nome == nome) else {
        eprintln!("keep: {nome}? (keep help)");
        return USO;
    };
    let r = da_linha(m, args).and_then(|e| {
        confere(&m.entrada, &e, "entrada").map_err(|erro| falha(USO, "uso", format!("{erro} (uso: {})", m.linha)))?;
        executa(m, &e)
    });
    controle::conclui(json, r, m.texto)
}

/// `keep aba nova|renomear|mover|fechar|arquivos …`.
pub fn aba(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        Some(sub @ ("nova" | "renomear" | "mover" | "fechar" | "arquivos")) => cli(&format!("aba.{sub}"), &args[1..]),
        _ => {
            let json = quer_json(args);
            controle::conclui(json, Err(falha(USO, "uso", "uso: keep aba nova|renomear|mover|fechar|arquivos … (keep help)")), nada)
        }
    }
}

/// `keep workspace renomear …` and `keep workspace mover …`.
pub fn workspace(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        Some(sub @ ("renomear" | "mover")) => cli(&format!("workspace.{sub}"), &args[1..]),
        _ => {
            let json = quer_json(args);
            let uso = "uso: keep workspace renomear W NOME… | keep workspace mover W [--antes OUTRO] (keep help)";
            controle::conclui(json, Err(falha(USO, "uso", uso)), nada)
        }
    }
}

// ------------------------------------------------------------------------------------------------- keep api

/// `keep api listar|descrever|chamar|llms`.
pub fn api(args: &[String]) -> i32 {
    let resto = args.get(1..).unwrap_or_default();
    match args.first().map(String::as_str) {
        None | Some("listar") => listar(resto),
        Some("descrever") => descrever(resto),
        Some("chamar") => chamar(resto),
        Some("llms") => {
            print!("{}", llms());
            0
        }
        Some(outro) => {
            eprintln!("keep: api {outro}? (keep api listar | descrever <método> | chamar <método> [json|@arquivo|-] | llms)");
            USO
        }
    }
}

fn descricao(m: &Metodo) -> Value {
    json!({
        "nome": m.nome,
        "resumo": m.resumo,
        "linha": m.linha,
        "entrada": m.entrada,
        "saida": m.saida,
        "exemplo": { "pedido": m.pedido, "resposta": m.resposta },
        "notas": m.notas,
    })
}

fn listar(args: &[String]) -> i32 {
    let metodos = metodos();
    if quer_json(args) {
        let todos: Vec<Value> = metodos.iter().map(descricao).collect();
        println!("{}", json!({ "ok": true, "versao": keep_proto::VERSION, "metodos": todos }));
        return 0;
    }
    let largura = metodos.iter().map(|m| m.nome.len()).max().unwrap_or(0);
    println!("{:<largura$}  RESUMO", "MÉTODO");
    for m in &metodos {
        println!("{:<largura$}  {}", m.nome, m.resumo);
    }
    println!("\nkeep api descrever <método> · keep api chamar <método> '<json>' · keep api llms");
    0
}

fn o_metodo<'a>(metodos: &'a [Metodo], nome: Option<&String>) -> Result<&'a Metodo, Falha> {
    let Some(nome) = nome else { return Err(falha(USO, "uso", "falta o método (keep api listar)")) };
    metodos.iter().find(|m| m.nome == nome).ok_or_else(|| falha(USO, "metodo", format!("não há o método “{nome}” (keep api listar)")))
}

fn bonito(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_default()
}

fn descrever(args: &[String]) -> i32 {
    let metodos = metodos();
    let json = quer_json(args);
    let nome = args.iter().find(|a| !a.starts_with("--"));
    let r = o_metodo(&metodos, nome).map(|m| (descricao(m), 0));
    controle::conclui(json, r, |d| {
        let mut s = format!("Método: {}\n{}\n\nLinha de comando: {}\n", d["nome"].as_str().unwrap_or_default(), d["resumo"].as_str().unwrap_or_default(), d["linha"].as_str().unwrap_or_default());
        s += &format!("\nEntrada (JSON Schema):\n{}\n\nSaída (JSON Schema):\n{}\n", bonito(&d["entrada"]), bonito(&d["saida"]));
        s += &format!("\nPedido de exemplo:\n{}\n\nResposta de exemplo:\n{}\n", bonito(&d["exemplo"]["pedido"]), bonito(&d["exemplo"]["resposta"]));
        for n in d["notas"].as_array().into_iter().flatten() {
            s += &format!("\n- {}", n.as_str().unwrap_or_default());
        }
        if d["notas"].as_array().is_some_and(|n| !n.is_empty()) {
            s.push('\n');
        }
        s
    })
}

/// At most `ENTRADA_MAX` bytes of `r`, as text.
fn le_ate(r: impl Read) -> Result<String, Falha> {
    let mut texto = String::new();
    r.take(ENTRADA_MAX as u64 + 1).read_to_string(&mut texto).map_err(|e| falha(USO, "uso", format!("não li a entrada: {e}")))?;
    if texto.len() > ENTRADA_MAX {
        return Err(falha(USO, "uso", format!("a entrada passa de {} KiB", ENTRADA_MAX / 1024)));
    }
    Ok(texto)
}

/// The text of an input: inline, from a file (`@arquivo`) or from standard input (`-`); at most `ENTRADA_MAX` bytes.
fn texto_de(arg: &str) -> Result<String, Falha> {
    match arg {
        "-" => le_ate(std::io::stdin().lock()),
        a if a.starts_with('@') => {
            let caminho = &a[1..];
            le_ate(std::fs::File::open(caminho).map_err(|e| falha(USO, "uso", format!("{caminho}: {e}")))?)
        }
        a => le_ate(a.as_bytes()),
    }
}

/// `keep api chamar <método> [entrada] --host H`: the input read on this computer, for the keep there to read from
/// its standard input (`-`), which checks it as any other; and the arguments that say so. Read here, an `@arquivo`
/// is a file of this computer, and a long input is never a word of the ssh command line.
pub(crate) fn entrada_para_la(args: &[String]) -> Result<(Vec<String>, Option<Vec<u8>>), Falha> {
    let mut args = args.to_vec();
    let entrada = (0..args.len()).filter(|&i| args[i] != "--json").nth(1);
    let Some(i) = entrada else { return Ok((args, None)) };
    let texto = texto_de(&args[i])?;
    args[i] = "-".into();
    Ok((args, Some(texto.into_bytes())))
}

/// The input of `keep api chamar`: a JSON object, `{}` when none is given.
fn entrada_de(arg: Option<&str>) -> Result<Value, Falha> {
    let texto = match arg {
        None => "{}".to_string(),
        Some(a) => texto_de(a)?,
    };
    let v: Value = serde_json::from_str(&texto).map_err(|e| falha(USO, "uso", format!("a entrada não é JSON: {e}")))?;
    if !v.is_object() {
        return Err(falha(USO, "uso", "a entrada é um objeto JSON ({…})"));
    }
    Ok(v)
}

/// A method called from inside the `keep` (`keep api chamar`, and the Lua of `keep lua`, docs/lua.md): the input
/// checked against the method's schema before anything is asked of the daemon, then the method; its answer and the
/// code it ends with. Nothing is printed and nothing exits.
pub(crate) fn chamar_metodo(nome: &str, entrada: &Value) -> Resposta {
    let metodos = metodos();
    let m = o_metodo(&metodos, Some(&nome.to_string()))?;
    confere(&m.entrada, entrada, "entrada").map_err(|erro| falha(USO, "uso", erro))?;
    executa(m, entrada)
}

fn chamar(args: &[String]) -> i32 {
    let metodos = metodos();
    let soltos: Vec<&String> = args.iter().filter(|a| *a != "--json").collect();
    let r = (|| {
        if soltos.len() > 2 {
            return Err(falha(USO, "uso", "uso: keep api chamar <método> [json|@arquivo|-]"));
        }
        // The method first: one nobody has is said before any input is read.
        let m = o_metodo(&metodos, soltos.first().copied())?;
        let e = entrada_de(soltos.get(1).map(|s| s.as_str()))?;
        chamar_metodo(m.nome, &e)
    })();
    let (v, codigo) = match r {
        Ok(feito) => feito,
        Err(f) => (json!({ "ok": false, "erro": f.motivo, "mensagem": f.mensagem }), f.codigo),
    };
    // Indented for a person at a terminal, one line for a program.
    println!("{}", if std::io::stdout().is_terminal() { bonito(&v) } else { v.to_string() });
    codigo
}

// ------------------------------------------------------------------------------------------------ the guides

/// What a field's schema says, in a line: its type, its limits, its default and its description.
fn sobre(c: &Value) -> (String, String) {
    let mut tipo: Vec<String> = tipos(c)
        .iter()
        .map(|t| match *t {
            "array" => format!("lista de {}", tipos(&c["items"]).first().map(|t| nome_do_tipo(t)).unwrap_or("itens")),
            t => nome_do_tipo(t).to_string(),
        })
        .collect();
    if let Some(valores) = c["enum"].as_array() {
        let lista: Vec<String> = valores.iter().map(|v| format!("`{}`", v.as_str().unwrap_or_default())).collect();
        tipo = vec![format!("um de: {}", lista.join(", "))];
    }
    if let Some(constante) = c.get("const") {
        tipo = vec![format!("`{constante}`")];
    }
    let mut descricao = c["description"].as_str().unwrap_or_default().to_string();
    let mut limites = Vec::new();
    if let Some(m) = c["maxLength"].as_u64() {
        limites.push(format!("até {m} caracteres"));
    }
    if let (Some(a), Some(b)) = (c["minimum"].as_f64(), c["maximum"].as_f64()) {
        limites.push(format!("de {a} a {b}"));
    }
    if let Some(m) = c["maxItems"].as_u64() {
        limites.push(format!("até {m} itens"));
    }
    if let Some(d) = c.get("default") {
        limites.push(format!("padrão: `{}`", d.as_str().map(str::to_string).unwrap_or_else(|| d.to_string())));
    }
    if !limites.is_empty() {
        descricao = format!("{descricao} ({})", limites.join("; ")).trim().to_string();
    }
    (tipo.join(" ou "), descricao)
}

/// The fields of an object's schema as rows of a table, the ones of the objects inside it named by their path.
fn linhas(esquema: &Value, prefixo: &str, saida: &mut String) {
    let obrigatorios: Vec<&str> = esquema["required"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    for (k, c) in esquema["properties"].as_object().into_iter().flatten() {
        let (tipo, descricao) = sobre(c);
        let marca = if obrigatorios.contains(&k.as_str()) { "sim" } else { "" };
        *saida += &format!("| `{prefixo}{k}` | {tipo} | {marca} | {} |\n", descricao.replace('|', "\\|"));
        if c["properties"].is_object() {
            linhas(c, &format!("{prefixo}{k}."), saida);
        } else if c["items"]["properties"].is_object() {
            linhas(&c["items"], &format!("{prefixo}{k}[]."), saida);
        }
    }
}

fn tabela(esquema: &Value) -> String {
    if esquema["properties"].as_object().is_none_or(|p| p.is_empty()) {
        return "Nenhum campo.\n".into();
    }
    let mut s = "| campo | tipo | obrigatório | descrição |\n|---|---|---|---|\n".to_string();
    linhas(esquema, "", &mut s);
    s
}

const INTRODUCAO: &str = "\
O Keep é um terminal com workspaces que sobrevivem à janela: um daemon (`keepd`) guarda os shells de cada aba, e os \
apps do macOS e do Windows e o cliente `keep` são vistas dele. Um workspace é um projeto, com abas; uma aba pode ser \
dividida em painéis, e cada painel tem um número próprio no workspace. Estes métodos deixam um script, ou uma IA numa \
aba, ver e dirigir as abas sem abri-las. Nenhum deles sobe o daemon.

## Como chamar

- Pela linha de comando: `keep <comando> …`, com a linha de cada método abaixo. `--json` dá a resposta em JSON, a \
mesma da API.
- Pela API: `keep api chamar <método> '<json>'` (ou `@arquivo`, ou `-` para ler da entrada padrão), com a entrada no \
esquema do método. `keep api listar` e `keep api descrever <método>` dizem os métodos, com o esquema JSON de entrada \
e de saída. A entrada é conferida antes de qualquer coisa: campo desconhecido, tipo errado ou texto longo demais é \
recusado.
- O alvo é `workspace` e `aba`: o workspace pelo nome (o do Keep, ou o dado no app); a aba ou o painel pelo número \
(o de `keep ls --json`) ou pelo nome (o dado no app, ou o título). Um nome que sirva a mais de um é recusado, nunca \
adivinhado: use o número.
- `keep quem` diz em que aba você está (`aqui`) quando roda numa aba do Keep.
- Em outro computador: `--host H` (um host de `keep host ls`, `user@host` ou um `Host` do `~/.ssh/config`) roda \
`ls`, `ver`, `enviar`, `esperar`, `rodar`, `dividir`, `quem`, `aba`, `api` ou `estado` no `keep` de lá, por ssh, e a \
resposta é a dele. De `rodar` em diante, o comando só vai a um `keep` de lá que o conheça (0.3.132; `estado`, que de \
lá só marca a aba dada por `workspace` e `aba`, 0.3.133), perguntado antes: um mais antigo leria o comando como nome \
de workspace. A entrada de `keep api chamar` (JSON, `@arquivo` ou `-`) é lida neste computador.
- O `keep` fica ao lado do keepd (no Mac, em `/Applications/Keep.app/Contents/Resources/keep`); numa aba do Keep ele \
está no fim do PATH.
- Nada do que se manda a uma aba é executado neste computador pelo `keep`: o texto vai para o programa da aba, como \
de um teclado.

## Respostas e erros

A resposta é um objeto com `ok: true`. Um erro é `{\"ok\": false, \"erro\": \"<motivo>\", \"mensagem\": \"<texto>\"}`, \
e o código de saída diz a classe: 0 feito; 1 falhou ou o tempo acabou; 2 entrada inválida; 3 workspace ou aba não \
achados, ou ambíguos; 4 o Keep não está rodando; 5 (com `--host`) o ssh não chegou lá, ou não achou lá um `keep`, \
ou achou um antigo demais. `keep rodar --esperar` sai com o código do comando.

Motivos: `uso` e `metodo` (2); `sem-alvo`, `ambiguo` e `fora-do-keep` (3); `sem-keepd` (4); `keepd`, \
`keepd-antigo`, `tempo`, `envio`, `ocupada` e `sem-app` (1); `sem-ssh`, `sem-conexao`, `sem-keep` e `keep-antigo` \
(5).

Os nomes das abas são os do app (o que a pessoa vê): `aba.nova` com `nome`, `aba.renomear` e o nome que acompanha \
`aba.mover` os gravam onde o app os guarda. Sem o app neste computador, ou com `KEEP_SOCKET` apontando para outro \
keepd sem `KEEP_STATE_DIR`, o erro é `sem-app` e nada é criado nem trocado.

## Métodos
";

/// The guide for an AI (rex's `/llms.txt`), in Markdown: every method, from the table.
pub(crate) fn llms() -> String {
    let mut s = format!("# Keep {}: controle pela linha de comando e API\n\n{INTRODUCAO}", keep_proto::VERSION);
    for m in metodos() {
        s += &format!("\n### `{}`\n\n{}\n\n", m.nome, m.resumo);
        s += &format!("- Linha de comando: `{}`\n- API: `keep api chamar {} '{}'`\n", m.linha, m.nome, m.pedido);
        for n in m.notas {
            s += &format!("- {n}\n");
        }
        s += &format!("\nEntrada:\n\n{}\nSaída:\n\n{}", tabela(&m.entrada), tabela(&m.saida));
        s += &format!("\nResposta de exemplo:\n\n```json\n{}\n```\n", m.resposta);
    }
    s
}

/// The control part of `keep help`, from the table.
pub(crate) fn ajuda() -> String {
    let mut s = String::from("CONTROL (from a script or another program; never starts the daemon; the whole guide: keep api llms)\n");
    for m in metodos() {
        s += &format!("  {}\n", m.linha);
        let mut linha = String::from("      ");
        for palavra in m.resumo.split_whitespace() {
            if linha.len() + palavra.len() > 78 && linha.trim().len() > 0 {
                s += &format!("{}\n", linha.trim_end());
                linha = String::from("      ");
            }
            linha += palavra;
            linha.push(' ');
        }
        s += &format!("{}\n", linha.trim_end());
    }
    s += "  keep api listar | descrever <método> | chamar <método> [json|@arquivo|-] | llms\n";
    s += "      the same methods in JSON, with each one's input and output schema\n";
    s += "\n  W is a workspace, A a tab: its number (keep ls) or its name. All take --json,\n";
    s += "  and --host H, to run on another computer (below).\n";
    s += "  Exit codes: 0 done; 1 failed or out of time; 2 bad input; 3 no such\n";
    s += "  workspace/tab, or ambiguous; 4 the daemon is not running; 5 (--host)\n";
    s += "  ssh did not get there, or found no keep there, or one too old.\n";
    s
}

#[cfg(test)]
mod testes {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn metodo(nome: &str) -> Metodo {
        metodos().into_iter().find(|m| m.nome == nome).unwrap()
    }

    fn linha(nome: &str, v: &[&str]) -> Result<Value, i32> {
        let m = metodo(nome);
        da_linha(&m, &args(v)).and_then(|e| confere(&m.entrada, &e, "entrada").map(|_| e).map_err(|e| falha(USO, "uso", e))).map_err(|f| f.codigo)
    }

    /// The table is one place: each example is what its schema says, every positional is a field, and no two
    /// methods share a name.
    #[test]
    fn cada_exemplo_segue_o_seu_esquema() {
        let todos = metodos();
        for m in &todos {
            confere(&m.entrada, &m.pedido, "pedido").unwrap_or_else(|e| panic!("{}: {e}", m.nome));
            confere(&m.saida, &m.resposta, "resposta").unwrap_or_else(|e| panic!("{}: {e}", m.nome));
            for p in m.posicoes {
                assert!(m.entrada["properties"].get(p.trim_end_matches("...")).is_some(), "{}: {p}", m.nome);
            }
            assert_eq!(todos.iter().filter(|o| o.nome == m.nome).count(), 1, "{}", m.nome);
            assert!(m.linha.starts_with("keep "), "{}", m.nome);
        }
    }

    #[test]
    fn a_entrada_e_conferida_antes_de_tudo() {
        let ver = metodo("ver").entrada;
        assert!(confere(&ver, &json!({ "workspace": "w", "aba": 1 }), "e").is_ok());
        assert!(confere(&ver, &json!({ "workspace": "w", "aba": "testes" }), "e").is_ok());
        // Missing, unknown, of the wrong type, too long, out of range.
        assert_eq!(confere(&ver, &json!({ "workspace": "w" }), "e"), Err("e: falta o campo aba".into()));
        assert!(confere(&ver, &json!({ "workspace": "w", "aba": 1, "rodar": "rm -rf /" }), "e").unwrap_err().contains("desconhecido"));
        assert!(confere(&ver, &json!({ "workspace": "w", "aba": 1.5 }), "e").is_err());
        assert!(confere(&ver, &json!({ "workspace": "w", "aba": 0 }), "e").is_err());
        assert!(confere(&ver, &json!({ "workspace": "", "aba": 1 }), "e").is_err());
        assert!(confere(&ver, &json!({ "workspace": "w".repeat(201), "aba": 1 }), "e").unwrap_err().contains("200"));
        assert!(confere(&ver, &json!({ "workspace": "w", "aba": 1, "vt": "sim" }), "e").is_err());
        assert!(confere(&ver, &json!({ "workspace": "w", "aba": 1, "linhas": -1 }), "e").is_err());
        assert!(confere(&ver, &json!([]), "e").is_err());
        // A list of one-field objects: never two fields in one, never an unknown key.
        let enviar = metodo("enviar").entrada;
        let com = |s: Value| json!({ "workspace": "w", "aba": 1, "sequencia": s });
        assert!(confere(&enviar, &com(json!([{ "texto": "ls" }, { "tecla": "enter" }])), "e").is_ok());
        assert!(confere(&enviar, &com(json!([{ "texto": "ls", "tecla": "enter" }])), "e").is_err());
        assert!(confere(&enviar, &com(json!([{ "tecla": "hiper" }])), "e").is_err());
        assert!(confere(&enviar, &com(json!([])), "e").is_err());
        assert!(confere(&enviar, &com(json!([{ "texto": "x".repeat(65537) }])), "e").is_err());
    }

    #[test]
    fn a_linha_de_comando_vira_a_entrada_do_metodo() {
        assert_eq!(linha("ver", &["w", "2", "--vt", "--linhas", "5"]), Ok(json!({ "workspace": "w", "aba": 2, "vt": true, "linhas": 5 })));
        assert_eq!(linha("ver", &["w", "testes", "--json"]), Ok(json!({ "workspace": "w", "aba": "testes" })));
        // In the order given, keys in any case.
        assert_eq!(
            linha("enviar", &["w", "1", "--tecla", "esc", "--texto=:wq", "--tecla", "ENTER"]),
            Ok(json!({ "workspace": "w", "aba": 1, "sequencia": [{ "tecla": "esc" }, { "texto": ":wq" }, { "tecla": "enter" }] }))
        );
        // A value of an enum alone, and the words after `--` joined.
        assert_eq!(linha("dividir", &["w", "1", "--abaixo"]), Ok(json!({ "workspace": "w", "aba": 1, "direcao": "abaixo" })));
        assert_eq!(
            linha("rodar", &["w", "1", "--esperar", "--tempo", "60", "--", "make", "-j4", "--keep-going"]),
            Ok(json!({ "workspace": "w", "aba": 1, "esperar": true, "tempo": 60.0, "comando": "make -j4 --keep-going" }))
        );
        assert_eq!(
            linha("estado", &["deploy", "em", "produção", "--nivel", "Concluido"]),
            Ok(json!({ "texto": "deploy em produção", "nivel": "concluido" }))
        );
        assert_eq!(
            linha("estado", &["falhou", "--workspace", "api", "--aba", "servidor"]),
            Ok(json!({ "texto": "falhou", "workspace": "api", "aba": "servidor" }))
        );
        assert_eq!(linha("aba.renomear", &["w", "1", ""]), Ok(json!({ "workspace": "w", "aba": 1, "nome": "" })));
        assert_eq!(linha("workspace.renomear", &["api", "Back", "end"]), Ok(json!({ "workspace": "api", "nome": "Back end" })));
        assert_eq!(linha("workspace.renomear", &["api"]), Err(USO));
        assert_eq!(linha("workspace.mover", &["api", "--antes", "keep"]), Ok(json!({ "workspace": "api", "antes": "keep" })));
        assert_eq!(linha("workspace.mover", &["api"]), Ok(json!({ "workspace": "api" })));
        assert_eq!(linha("workspace.mover", &[]), Err(USO));
        assert_eq!(linha("aba.mover", &["w", "3", "--junto", "1", "--abaixo"]), Ok(json!({ "workspace": "w", "aba": 3, "junto": 1, "direcao": "abaixo" })));
        // A list of words: one an item, blanks and all.
        assert_eq!(linha("caminhos", &["/a b/c.txt", "~/x"]), Ok(json!({ "caminhos": ["/a b/c.txt", "~/x"] })));
        assert_eq!(linha("caminhos", &[]), Err(USO));
        assert_eq!(linha("pastas", &[]), Ok(json!({})));
        assert_eq!(linha("pastas", &["/x"]), Err(USO));
        // What it does not take.
        assert_eq!(linha("ver", &["w"]), Err(USO));
        assert_eq!(linha("ver", &["w", "1", "3"]), Err(USO));
        assert_eq!(linha("ver", &["w", "1", "--nada"]), Err(USO));
        assert_eq!(linha("ver", &["w", "1", "--vt=1"]), Err(USO));
        assert_eq!(linha("ver", &["w", "1", "--linhas", "x"]), Err(USO));
        assert_eq!(linha("esperar", &["w", "1", "--tempo"]), Err(USO));
        assert_eq!(linha("enviar", &["w", "1", "--tecla", "hiper"]), Err(USO));
        assert_eq!(linha("rodar", &["w", "1"]), Err(USO));
        assert_eq!(linha("ver", &["w", "1", "--", "--vt"]), Err(USO));
    }

    /// The guide and the help say every method and every field, from the table.
    #[test]
    fn os_guias_saem_da_tabela() {
        let guia = llms();
        let ajuda = ajuda();
        for m in metodos() {
            assert!(guia.contains(&format!("### `{}`", m.nome)), "{}", m.nome);
            assert!(ajuda.contains(m.linha), "{}", m.nome);
            for campo in m.entrada["properties"].as_object().unwrap().keys().chain(m.saida["properties"].as_object().unwrap().keys()) {
                assert!(guia.contains(&format!("`{campo}`")), "{}: {campo}", m.nome);
            }
        }
        assert!(guia.contains("`abas[].estadoDaAba.nivel`"), "the fields inside a list are named by their path");
        assert!(guia.contains(keep_proto::VERSION));
    }

    /// Called from inside (the Lua), a method checks its input as the command line does, before the daemon is asked.
    #[test]
    fn chamar_por_dentro_confere_antes_de_perguntar() {
        assert_eq!(chamar_metodo("nada", &json!({})).err().map(|f| f.motivo), Some("metodo"));
        let f = chamar_metodo("ver", &json!({ "workspace": "w" })).err().unwrap();
        assert_eq!((f.codigo, f.motivo), (USO, "uso"));
        let f = chamar_metodo("rodar", &json!({ "workspace": "w", "aba": 1, "comando": "ls", "como": "sh -c" })).err().unwrap();
        assert!(f.mensagem.contains("campo desconhecido como"), "{}", f.mensagem);
        // Another tab's state names the tab whole: a workspace with no tab is never taken for the caller's own.
        for meio in [json!({ "texto": "falhou", "workspace": "w" }), json!({ "texto": "falhou", "aba": 2 })] {
            let f = chamar_metodo("estado", &meio).err().unwrap();
            assert_eq!((f.codigo, f.motivo), (USO, "uso"), "{meio}");
            assert!(f.mensagem.contains("os dois"), "{}", f.mensagem);
        }
    }

    #[test]
    fn a_entrada_da_api_tem_limite() {
        assert_eq!(entrada_de(None).ok(), Some(json!({})));
        assert_eq!(entrada_de(Some("{\"workspace\": \"w\"}")).ok(), Some(json!({ "workspace": "w" })));
        assert_eq!(entrada_de(Some("[1]")).err().map(|f| f.codigo), Some(USO));
        assert_eq!(entrada_de(Some("{nada")).err().map(|f| f.codigo), Some(USO));
        let grande = format!("{{\"texto\": \"{}\"}}", "x".repeat(ENTRADA_MAX));
        assert_eq!(entrada_de(Some(&grande)).err().map(|f| f.codigo), Some(USO));
        assert_eq!(entrada_de(Some("@/nao/existe.json")).err().map(|f| f.codigo), Some(USO));
    }
}
