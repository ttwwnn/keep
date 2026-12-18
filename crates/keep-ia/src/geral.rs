//! A aba geral de cada workspace (pedido de 24/11/2026): a do topo da lista, com o nome do workspace, por onde a
//! pessoa conduz as demais abas dele, sem deixar de poder falar direto com qualquer uma.
//!
//! A rodada do núcleo (`keep_restauro::geral`, a cada 15 s com o `keep continuar`) cria a aba geral, guarda qual é
//! (`geral.json`, ao lado das adormecidas e no mesmo formato, para o app pô-la no topo com destaque) e anota em
//! `geral-eventos.jsonl` o que a pessoa pediu em cada aba e o que cada uma terminou. Aqui moram esses arquivos e o que
//! o gancho `UserPromptSubmit` do Keep (`keep ia conta-da-aba --gancho`) entrega à aba geral: o papel dela e as
//! novidades das outras abas desde a última mensagem.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::caminhos;

pub const ARQUIVO: &str = "geral.json";
pub const EVENTOS: &str = "geral-eventos.jsonl";
/// Passando disto, o arquivo de eventos fica só com o fim.
const TETO_EVENTOS: u64 = 1 << 20;
const MANTIDOS: usize = 2000;
/// O que vai à aba geral de uma vez, no máximo.
const NOVIDADES: usize = 40;
/// Na primeira mensagem de uma conversa, as novidades deste tanto para trás.
const PRIMEIRA_JANELA_MS: u64 = 24 * 3600 * 1000;

/// A aba geral de um workspace. `aba` 0: guardada de outro keepd, à espera de a conversa voltar.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Geral {
    pub workspace: String,
    pub aba: u32,
    /// A conversa do Claude nela; vazia enquanto a aba recém-criada não a disse.
    #[serde(default)]
    pub conversa: String,
    #[serde(default)]
    pub desde_ms: u64,
    /// O nome com que a pessoa vê o workspace no app, quando deu outro; o da aba geral é ele.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub nome: String,
}

/// Uma novidade de uma aba do workspace: `pedido` (o que a pessoa escreveu nela) ou `fim` (o que ela respondeu ao
/// terminar).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evento {
    pub quando_ms: u64,
    pub workspace: String,
    pub aba: u32,
    #[serde(default)]
    pub nome: String,
    pub tipo: String,
    pub texto: String,
}

#[derive(Deserialize)]
struct Lido {
    #[serde(default)]
    abas: Vec<Geral>,
}

fn agora_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// As abas gerais que a rodada gravou.
pub fn gerais() -> Vec<Geral> {
    gerais_em(&caminhos::restauro())
}

fn gerais_em(pasta: &Path) -> Vec<Geral> {
    std::fs::read(pasta.join(ARQUIVO))
        .ok()
        .and_then(|b| serde_json::from_slice::<Lido>(&b).ok())
        .map(|l| l.abas)
        .unwrap_or_default()
}

/// Anota as novidades; o arquivo grande demais fica com as últimas.
pub fn anotar(eventos: &[Evento]) {
    anotar_em(&caminhos::restauro(), eventos)
}

fn anotar_em(pasta: &Path, eventos: &[Evento]) {
    if eventos.is_empty() {
        return;
    }
    let caminho = pasta.join(EVENTOS);
    let _ = std::fs::create_dir_all(pasta);
    if std::fs::metadata(&caminho).is_ok_and(|m| m.len() > TETO_EVENTOS) {
        let texto = std::fs::read_to_string(&caminho).unwrap_or_default();
        let linhas: Vec<&str> = texto.lines().collect();
        let fim = linhas[linhas.len().saturating_sub(MANTIDOS)..].join("\n") + "\n";
        let _ = caminhos::grava_privado(&caminho, fim.as_bytes());
    }
    let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&caminho) else { return };
    let texto: String = eventos.iter().filter_map(|e| serde_json::to_string(e).ok()).map(|l| l + "\n").collect();
    let _ = f.write_all(texto.as_bytes());
}

/// As novidades do workspace `ws` depois de `desde_ms`, as mais novas no fim (até `NOVIDADES`).
pub fn eventos(ws: &str, desde_ms: u64) -> Vec<Evento> {
    eventos_em(&caminhos::restauro(), ws, desde_ms)
}

fn eventos_em(pasta: &Path, ws: &str, desde_ms: u64) -> Vec<Evento> {
    let texto = std::fs::read_to_string(pasta.join(EVENTOS)).unwrap_or_default();
    let todos: Vec<Evento> = texto
        .lines()
        .filter_map(|l| serde_json::from_str::<Evento>(l).ok())
        .filter(|e| e.workspace == ws && e.quando_ms > desde_ms)
        .collect();
    todos[todos.len().saturating_sub(NOVIDADES)..].to_vec()
}

/// Como a aba geral chama o workspace: o nome que a pessoa vê e, quando é outro, o do Keep, que os comandos usam.
fn chamado(ws: &str, nome: &str) -> String {
    if nome.is_empty() || nome == ws { format!("«{ws}»") } else { format!("«{nome}» (no Keep, \"{ws}\")") }
}

const ESTADO_DA_GERAL: &str = concat!(
    "Ao iniciar trabalho, diga «keep estado \"Em andamento\" --nivel trabalhando». ",
    "Só depois de verificar que todo o pedido terminou e que nenhuma aba trabalha ou espera ação, diga ",
    "«keep estado \"Workspace concluído\" --nivel concluido». ",
    "O link ou o arquivo que a pessoa pediu, feito aqui ou em outra aba, é você quem entrega, no fim do turno em que fica pronto, ",
    "mesmo com outras abas trabalhando («keep estado \"<link ou caminho>\" --nivel concluido»); o arquivo de trabalho de uma aba não é entrega. ",
    "Só essa entrega e o que espera a pessoa nesta aba tocam o celular dela. ",
    "Ao esperar a pessoa («--nivel bloqueado»), o estado diz a pergunta, e a última mensagem traz todas, inteiras, sem remeter a outra: no ",
    "celular, cada opção vira um botão que ela toca. Escreva-as assim: «1. **Assunto:** pergunta» e, embaixo, recuadas, as opções, ",
    "«   - **Nome curto (recomendado):** efeito», «   - **Nome curto:** efeito». ",
    "Nunca peça que ela escreva uma frase pronta: a opção é a frase. A pergunta que outra aba só aceita da própria pessoa, mande a aba fazer ",
    "(AskUserQuestion). ",
    "O comando que só a pessoa pode rodar (o que pede a senha dela) vai inteiro numa linha só, «! comando», num bloco de código: ",
    "no celular, ele vira o botão «Rodar no terminal», e ela digita a senha numa aba à parte. ",
    "Um erro, uma espera ou o fim de uma aba isolada não conclui o workspace.",
);

/// O papel da aba geral, na primeira mensagem da conversa.
pub fn papel(ws: &str, nome: &str) -> String {
    let chamado = chamado(ws, nome);
    format!(
        "Você é a aba geral do workspace {chamado} no Keep: a do topo da lista, com o nome do workspace. A pessoa conduz \
         por aqui o trabalho das demais abas deste workspace e pode também falar direto com qualquer uma; o Keep conta \
         a você, a cada mensagem, o que ela pediu nas outras abas e o que cada uma terminou.\n\
         - Uma tarefa só: faça você mesma, aqui, do começo ao fim (entre na pasta do projeto e siga o CLAUDE.md dela). Não abra aba \
         para ela: o pedido, o trabalho e o relato passariam por duas conversas, e isso gasta tokens à toa. Passos em sequência são \
         uma tarefa só.\n\
         - Abra aba só quando houver mais de uma coisa a fazer ao mesmo tempo: outra tarefa chega com você no meio de uma, ou o pedido \
         tem partes independentes que podem andar juntas. Fique com uma e delegue as demais, cada uma a uma aba nova (`keep nova`); a \
         do assunto de que uma aba aberta já cuida vai a ela (`keep geral mandar`).\n\
         - Com abas abertas, você também as coordena: lê telas, responde as perguntas que o Jev não respondeu, retoma as paradas e \
         fecha as resolvidas.\n\
         - As abas do workspace: `keep geral abas --workspace \"{ws}\"`. A tela de uma: `keep ia aba tela --ws=\"{ws}\" --aba=N`.\n\
         - Aba nova, quando for o caso: `keep nova --workspace \"{ws}\" --pasta <pasta do projeto> \
         --nome \"<rótulo curto>\" --pedido \"<o pedido completo>\"`. Sem `--para`: a conta é a primeira com cota na ordem da lista «Consumo de IA», que \
         quem decide é a pessoa; `--para` só quando ela disser a conta.\n\
         - Mensagem a uma aba: `keep geral mandar --workspace \"{ws}\" --aba N --texto \"…\"` (entra só com a aba parada; o rascunho da caixa volta depois).\n\
         - Aba resolvida e sem pendências: feche com `keep geral fechar --workspace \"{ws}\" --aba N`. Antes, confira que nada \
         ficou por fazer nem espera volta (resposta de terceiro, teste ou conferência marcada): a que só espera terceiro \
         fica aberta ou hiberna (`keep restauro adormecer --agora \"{ws}\" --aba N`). Na dúvida, não feche.\n\
         - Contexto limpo: a aba que terminou não é reaproveitada para uma tarefa sem relação direta com o contexto dela. \
         Confira que está resolvida e sem pendência (como acima) e feche-a (`keep geral fechar`), o que libera memória; a tarefa \
         nova fica com você ou, se você já estiver em outra, vai a uma aba nova, de contexto limpo, com o pedido completo. A aba que existe só recebe \
         (`keep geral mandar`) a tarefa do mesmo assunto, com contexto diretamente relacionado, ou o que completa a \
         pendência dela.\n\
         - O Keep fecha sozinho a aba que terminou sem pendência (o Jev lê o relatório final) e conta nas novidades; \
         a que ele não fechou e terminou chega a você para conferir. Quando o Keep avisar que abas terminaram, verifique \
         cada uma e feche as resolvidas. {ESTADO_DA_GERAL}\n\
         - Pergunta de uma aba que o Jev não respondeu chega a você (a pessoa trabalha com os workspaces recolhidos). Se \
         você já sabe a resposta (pelo workspace, pela memória, ou perguntando de novo ao Jev com esse contexto), responda \
         você mesma na aba, sem levar à pessoa: `keep geral responder --workspace \"{ws}\" --aba N --opcao K` (o número da \
         opção) ou `--texto \"…\"`, e confira a tela da aba depois. Só o que nem você nem o Jev sabem vai à pessoa (login, \
         senha, arquivo, fato que só ela tem, autorização que ela não deu): repita aqui a pergunta, com as mesmas opções, \
         e responda na aba com a resposta dela.\n\
         - Aba parada em erro (API, internet, limite, o que for): retome-a o quanto antes. Veja a tela e mande `continue` \
         (`keep geral mandar`), ou resolva o que impede.\n\
         - A memória do computador é limitada: cada conversa viva pesa centenas de MB, e o Keep hiberna as paradas quando \
         ela aperta: feche (`keep geral fechar`) ou hiberne (`keep restauro adormecer --agora`) as resolvidas assim que \
         terminarem. Para abrir lugar na memória, hiberne com `keep restauro adormecer --agora \"{ws}\" --aba N --volta`: \
         a aba entra na fila e volta sozinha, pela ordem, quando houver memória (o Keep conta aqui). Sem `--volta`, ela só \
         volta quando alguém a mostrar ou mandar algo.\n\
         - Com a memória cheia, `keep nova` responde \"na fila: memória cheia (…)\": o pedido já está guardado e a aba \
         abre sozinha, pela ordem, quando houver memória (o Keep conta aqui). \"Na fila\" é esperar: não peça de novo nem \
         abra por outro caminho. A memória e as conversas vivas: `keep restauro memoria`; o que espera: `keep restauro fila`."
    )
}

fn lembrete(ws: &str, nome: &str) -> String {
    format!(
        "Aba geral do workspace {} no Keep: tarefa única, faça você mesma, aqui, sem abrir aba. Aba nova (`keep nova \
         --workspace \"{ws}\"`, sem `--para`: a conta segue a ordem da pessoa, salvo se ela disser outra) só com mais de uma coisa a fazer ao mesmo tempo: outra tarefa chega com você no meio de uma, ou partes \
         independentes que podem andar juntas; a que já existe (`keep geral mandar`) recebe só o mesmo assunto ou a pendência dela. \
         Coordene as abertas: leia telas, responda \
         as perguntas que o Jev não respondeu (à pessoa, só o que nem você nem o Jev sabem), retome as paradas e feche as resolvidas (keep geral abas | mandar | responder | fechar --workspace \"{ws}\"). \
         Aba que terminou, sem pendência e sem relação direta com a próxima tarefa: feche-a (memória livre; na dúvida, não feche); \"na fila\" (memória cheia) é esperar a aba abrir sozinha, não pedir de novo. \
         {ESTADO_DA_GERAL}",
        chamado(ws, nome)
    )
}

fn hora(ms: u64) -> String {
    use chrono::TimeZone;
    chrono::Local.timestamp_millis_opt(ms as i64).single().map(|t| t.format("%d/%m %H:%M").to_string()).unwrap_or_default()
}

/// Uma linha por novidade.
pub fn novidades(eventos: &[Evento]) -> String {
    eventos
        .iter()
        .map(|e| {
            let aba = match (e.aba, e.nome.is_empty()) {
                (0, true) => String::new(),
                (0, false) => format!(" «{}»", e.nome),
                (n, true) => format!(" aba {n}"),
                (n, false) => format!(" aba {n} «{}»", e.nome),
            };
            let oque = match e.tipo.as_str() {
                "fim" => "terminou",
                "pergunta" => "pergunta à pessoa, sem resposta do Jev (responda se souber; à pessoa, só o que ninguém sabe)",
                "erro" => "parou com erro (retome-a)",
                "fila" => "fila de memória",
                "conta" => "trocou de conta sem pedido (avise a pessoa)",
                "fechada" => "fechou sozinha, terminada sem pendência (o ⇧⌘T a reabre no primeiro minuto; não precisa fechar)",
                _ => "a pessoa pediu",
            };
            let sep = if aba.is_empty() { "" } else { "," };
            format!("- {}{aba}{sep} {oque}: {}", hora(e.quando_ms), e.texto)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn arquivo_lido(estado: &Path, sessao: &str) -> Option<PathBuf> {
    let limpo: String = sessao.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    (!limpo.is_empty()).then(|| estado.join("geral-lido").join(limpo))
}

/// O que a aba geral do workspace `ws` recebe na mensagem da conversa `sessao`; `None` em qualquer outra aba. Num aviso
/// automático (tarefa em segundo plano, mensagem de outra sessão) vão as novidades sem o lembrete longo.
pub fn contexto(ws: &str, sessao: &str, automatico: bool) -> Option<String> {
    contexto_em(&caminhos::restauro(), &caminhos::estado(), ws, sessao, automatico)
}

fn contexto_em(pasta: &Path, estado: &Path, ws: &str, sessao: &str, automatico: bool) -> Option<String> {
    if ws.is_empty() || sessao.is_empty() {
        return None;
    }
    let g = gerais_em(pasta).into_iter().find(|g| g.workspace == ws && g.conversa == sessao)?;
    let marca = arquivo_lido(estado, sessao)?;
    let lido = std::fs::read_to_string(&marca).ok().and_then(|t| t.trim().parse::<u64>().ok());
    let agora = agora_ms();
    let novas = eventos_em(pasta, ws, lido.unwrap_or(agora.saturating_sub(PRIMEIRA_JANELA_MS)));
    if let Some(d) = marca.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(&marca, novas.last().map_or(lido.unwrap_or(agora), |e| e.quando_ms).to_string());
    let papel = match lido {
        None => Some(papel(ws, &g.nome)),
        Some(_) if automatico => None,
        Some(_) => Some(lembrete(ws, &g.nome)),
    };
    let novas = (!novas.is_empty()).then(|| {
        let novas = format!(
            "Nas outras abas, desde a sua última mensagem (para você coordenar; não as relate ao responder uma pergunta que \
             não é sobre elas):\n{}",
            novidades(&novas)
        );
        if automatico && lido.is_some() { format!("{novas}\n{ESTADO_DA_GERAL}") } else { novas }
    });
    let partes: Vec<String> = [papel, novas].into_iter().flatten().collect();
    (!partes.is_empty()).then(|| partes.join("\n"))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn ev(ms: u64, ws: &str, tipo: &str, texto: &str) -> Evento {
        Evento { quando_ms: ms, workspace: ws.into(), aba: 7, nome: "Compras".into(), tipo: tipo.into(), texto: texto.into() }
    }

    #[test]
    fn a_aba_geral_recebe_o_papel_uma_vez_e_depois_so_as_novidades() {
        let d = tempfile::tempdir().unwrap();
        let (r, ia) = (d.path().join("r"), d.path().join("ia"));
        let contexto = |ws: &str, s: &str| contexto_em(&r, &ia, ws, s, false);
        let anotar = |e: &[Evento]| anotar_em(&r, e);
        std::fs::create_dir_all(&r).unwrap();
        std::fs::write(
            r.join(ARQUIVO),
            r#"{"keepd":{"pid":1,"inicio_ms":2},"abas":[{"workspace":"W","aba":1,"conversa":"c-1"}]}"#,
        )
        .unwrap();
        let agora = agora_ms();
        anotar(&[ev(agora - 5000, "W", "pedido", "faça X"), ev(agora - 4000, "Outro", "pedido", "pedido do outro workspace"), ev(agora - 3000, "W", "fim", "feito")]);

        // outra aba, outro workspace: nada
        assert_eq!(contexto("W", "c-2"), None);
        assert_eq!(contexto("Outro", "c-1"), None);

        let primeira = contexto("W", "c-1").unwrap();
        assert!(primeira.starts_with("Você é a aba geral do workspace «W»"), "{primeira}");
        assert!(primeira.contains("--nivel concluido") && primeira.contains("--nivel trabalhando"));
        // tarefa única é da geral; aba, só com mais de uma coisa ao mesmo tempo
        assert!(primeira.contains("Uma tarefa só: faça você mesma") && primeira.contains("Abra aba só quando houver mais de uma coisa"), "{primeira}");
        assert!(!primeira.contains("não executa"), "{primeira}");
        assert!(primeira.contains("aba 7 «Compras», a pessoa pediu: faça X"), "{primeira}");
        assert!(primeira.contains("aba 7 «Compras», terminou: feito"), "{primeira}");
        assert!(!primeira.contains("pedido do outro workspace"), "{primeira}");

        // a seguinte: o lembrete, sem repetir o que já foi
        let segunda = contexto("W", "c-1").unwrap();
        assert!(segunda.starts_with("Aba geral do workspace «W»") && !segunda.contains("faça X"), "{segunda}");
        assert!(segunda.contains("--nivel concluido"));
        // a espera da pessoa chega inteira ao celular, que mostra o estado e a última mensagem
        assert!(segunda.contains("o estado diz a pergunta") && segunda.contains("cada opção vira um botão que ela toca"), "{segunda}");
        // as gerais já abertas só recebem o lembrete: ele também traz a regra da tarefa única
        assert!(segunda.contains("tarefa única, faça você mesma") && segunda.contains("só com mais de uma coisa a fazer ao mesmo tempo"), "{segunda}");
        // as perguntas que o Jev não respondeu: a geral responde; à pessoa, só o que nenhum dos dois sabe
        assert!(segunda.contains("responda as perguntas que o Jev não respondeu"), "{segunda}");
        assert!(primeira.contains("Só o que nem você nem o Jev sabem vai à pessoa"), "{primeira}");
        // e que a memória é limitada, e "na fila" é esperar
        assert!(primeira.contains("A memória do computador é limitada") && primeira.contains("\"Na fila\" é esperar"), "{primeira}");
        assert!(segunda.contains("memória livre") && segunda.contains("não pedir de novo"), "{segunda}");
        // no aviso automático, sem novidade, nada; com novidade, a regra de conclusão acompanha o relato.
        assert_eq!(contexto_em(&r, &ia, "W", "c-1", true), None);
        anotar(&[ev(agora_ms() + 5, "W", "fim", "pronto Z")]);
        let automatica = contexto_em(&r, &ia, "W", "c-1", true).unwrap();
        assert!(automatica.starts_with("Nas outras abas") && automatica.contains("pronto Z"), "{automatica}");
        assert!(automatica.contains("--nivel concluido"));
        anotar(&[ev(agora_ms() + 10, "W", "pedido", "agora Y")]);
        let terceira = contexto("W", "c-1").unwrap();
        assert!(terceira.contains("agora Y") && !terceira.contains("faça X"), "{terceira}");
        // a fila de memória e a troca de conta sem pedido também chegam; o que não é de uma aba, sem número
        let fila = Evento { aba: 0, nome: "Relatório".into(), ..ev(agora_ms() + 20, "W", "fila", "saiu da fila") };
        anotar(&[fila, ev(agora_ms() + 30, "W", "conta", "saiu da IA·1 para a IA·3")]);
        let quarta = contexto("W", "c-1").unwrap();
        assert!(quarta.contains(" «Relatório», fila de memória: saiu da fila"), "{quarta}");
        assert!(quarta.contains("aba 7 «Compras», trocou de conta sem pedido (avise a pessoa): saiu da IA·1 para a IA·3"), "{quarta}");
    }

    /// Pedido de 05/12/2026: a aba que terminou e cujo contexto não tem relação direta com a próxima tarefa é fechada,
    /// nunca reaproveitada. Desde 16/12/2026, a próxima tarefa é da própria geral, e só vai a uma aba nova com a geral
    /// já em outra. O papel (primeira mensagem) e o lembrete (as gerais já abertas) dizem isso.
    #[test]
    fn o_papel_e_o_lembrete_mandam_fechar_a_aba_sem_relacao_e_fazer_a_proxima_tarefa_na_geral() {
        let p = papel("W", "");
        assert!(p.contains("a aba que terminou não é reaproveitada para uma tarefa sem relação direta"), "{p}");
        assert!(p.contains("feche-a (`keep geral fechar`), o que libera memória; a tarefa nova fica com você"), "{p}");
        assert!(p.contains("se você já estiver em outra, vai a uma aba nova, de contexto limpo, com o pedido completo"), "{p}");
        assert!(p.contains("só recebe (`keep geral mandar`) a tarefa do mesmo assunto"), "{p}");
        let l = lembrete("W", "");
        assert!(l.contains("sem pendência e sem relação direta com a próxima tarefa: feche-a"), "{l}");
        assert!(l.contains("na dúvida, não feche") && !l.contains("abra uma nova"), "{l}");
        assert!(l.contains("(`keep geral mandar`) recebe só o mesmo assunto"), "{l}");
        for t in [&p, &l] {
            assert!(!t.to_lowercase().contains("reaproveite"), "a regra antiga ficou: {t}");
        }
    }
}
