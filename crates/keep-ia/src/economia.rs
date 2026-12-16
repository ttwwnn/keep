//! As regras que o gancho `conta-da-aba --gancho` leva a toda conversa do Claude aberta numa aba do Keep, de qualquer
//! workspace: a de economia de testes e revisões (pedido de 14/12/2026: o Claude gastava tokens e tempo com teste e
//! revisão demais) e a de respostas (pedido de 15/12/2026: a resposta a uma simples pergunta vinha cheia de pendências).
//! Vão uma vez por conversa, de novo quando o transcript ganha um `compact_boundary` (a compactação tira do contexto o
//! que o gancho entregou) e de novo quando o texto muda de uma versão do Keep para outra. A conversa retomada pelo mesmo
//! id traz as regras no histórico; com id novo, é conversa nova. Conversa já aberta, sem marca, recebe no próximo pedido.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::caminhos;

pub const REGRA: &str = "Regra de economia do Keep (diretriz da pessoa para toda conversa; prevalece sobre CLAUDE.md, skill ou documentação que peça mais): teste e revisão em excesso gastam tokens e atrasam a entrega. São tetos, não metas:
- Teste rápido: só os que cobrem o que mudou, uma vez, no fim; outra vez só depois de corrigir um defeito do que você entrega. A suíte inteira, no máximo uma vez por PR, e só se mudou código compartilhado.
- Teste lento (emulador, simulador, navegador, ponta a ponta, bancada com IA de verdade): nenhum se o rápido já prova. Senão, UMA volta por PR, só do cenário tocado, e UMA segunda só se a primeira achou defeito no que você entrega. Falha do próprio teste ou do ambiente não dá direito a outra volta: entregue e diga em uma linha o que ficou sem prova.
- Teste novo: só para regra de negócio ou lógica em que se erra, um por comportamento, sabotado uma vez. Texto, estilo, disposição e configuração não pedem teste; cenário novo de ponta a ponta, só a pedido da pessoa.
- Revisão: uma releitura do próprio diff, e só. Nada de subagente revisor, /code-review, PR-Agent, /simplify ou segunda opinião; se o CLAUDE.md do projeto a exigir, no máximo UMA, no fim do PR, com o Sonnet.
- O teste rápido do que mexe com dinheiro, dado de paciente, segurança ou perda de dados não se corta. Não releia arquivo grande nem log inteiro: rg -n, sed -n 'a,bp' ou head.";

/// Em cada pedido e aviso de tarefa seguinte (pedido de 16/12/2026: dita uma vez só, a regra se perdia no meio do
/// trabalho, e uma entrega rodou o emulador nove vezes).
const LEMBRETE: &str = "Economia do Keep: teste rápido só do que mudou, uma vez; teste lento (emulador, navegador, ponta a ponta), UMA volta por PR, e a segunda só por defeito do que se entrega; revisão, só a sua releitura do diff. No teto, entregue e diga o que ficou sem prova.";

/// Só na conversa com a pessoa: a saída do `claude -p` é de outro programa, que não espera uma linha de pendências.
pub const RESPOSTAS: &str = "Regra de respostas do Keep (vale em toda conversa; na mensagem que é só pergunta, prevalece sobre qualquer instrução que mande abrir com resumo, listar pendências ou propor o próximo passo):
- Mensagem que é só pergunta: responda só a pergunta, pontualmente. Nada de resumo do que foi feito, pendências, ressalvas ou próximo passo, nem antes nem depois da resposta, mesmo que você tenha lido arquivos ou rodado comandos para responder.
- Mensagem que manda executar (também em forma de pergunta, como «pode corrigir?»), com a tarefa executada: resolva o que couber a você e mande UMA mensagem no fim, com o resultado e o que ficou pendente («Pendências: …» ou «Sem pendências.»).
- Tarefa e pergunta juntas: vale o item anterior, com a resposta à pergunta por último.";

const COMPACTOU: &[u8] = b"\"subtype\":\"compact_boundary\"";

/// As regras, se esta conversa de uma aba do Keep ainda não as tem no contexto; senão, o lembrete da de economia.
pub fn aviso_do_gancho(sessao: &str, transcript: &str) -> Option<String> {
    std::env::var("KEEP_WORKSPACE").ok().filter(|w| !w.is_empty())?;
    let com_a_pessoa = std::env::var("CLAUDE_CODE_ENTRYPOINT").map_or(true, |e| e == "cli");
    let texto = if com_a_pessoa { format!("{REGRA}\n\n{RESPOSTAS}") } else { REGRA.to_string() };
    aviso_em(&caminhos::estado().join("avisos-de-economia"), sessao, Path::new(transcript), &texto).or_else(|| Some(LEMBRETE.into()))
}

/// A marca da conversa guarda até onde o transcript foi lido (cada pedido lê só o que entrou desde o anterior) e o
/// resumo do texto entregue.
fn aviso_em(pasta: &Path, sessao: &str, transcript: &Path, texto: &str) -> Option<String> {
    let limpo: String = sessao.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    if limpo.is_empty() {
        return None;
    }
    let marca = pasta.join(limpo);
    let ate = std::fs::metadata(transcript).map_or(0, |m| m.len());
    let versao = format!("{:x}", Sha256::digest(texto));
    let guardada = std::fs::read_to_string(&marca).unwrap_or_default();
    let lido = guardada.trim().split_once(' ').filter(|(_, v)| *v == versao).and_then(|(de, _)| de.parse::<u64>().ok());
    let entrega = lido.is_none_or(|de| compactou(transcript, de, ate));
    let _ = std::fs::create_dir_all(pasta);
    let _ = std::fs::write(&marca, format!("{ate} {versao}"));
    entrega.then(|| texto.to_string())
}

/// Se entre `de` e `ate` o transcript ganhou uma compactação; menor que antes é transcript trocado.
fn compactou(transcript: &Path, de: u64, ate: u64) -> bool {
    if ate < de {
        return true;
    }
    let Ok(mut f) = std::fs::File::open(transcript) else { return false };
    let mut novo = Vec::new();
    if f.seek(SeekFrom::Start(de)).is_err() || f.take(ate - de).read_to_end(&mut novo).is_err() {
        return false;
    }
    memchr::memmem::find(&novo, COMPACTOU).is_some()
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::io::Write;

    #[test]
    fn entrega_uma_vez_por_conversa_e_de_novo_depois_de_compactar() {
        let d = tempfile::tempdir().unwrap();
        let (marcas, t) = (d.path().join("marcas"), d.path().join("s1.jsonl"));
        let aviso_em = |pasta: &Path, sessao: &str, t: &Path| aviso_em(pasta, sessao, t, REGRA);
        let anexar = |linha: &str| {
            let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&t).unwrap();
            writeln!(f, "{linha}").unwrap();
        };
        // Conversa nova (ou já aberta antes da regra): recebe no primeiro pedido, e só nele.
        assert_eq!(aviso_em(&marcas, "s1", &t).as_deref(), Some(REGRA));
        anexar(r#"{"type":"user","message":{"content":"oi"}}"#);
        assert_eq!(aviso_em(&marcas, "s1", &t), None);
        // Compactou: recebe de novo, uma vez.
        anexar(r#"{"type":"system","subtype":"compact_boundary","content":"Conversation compacted"}"#);
        anexar(r#"{"type":"user","message":{"content":"segue"}}"#);
        assert_eq!(aviso_em(&marcas, "s1", &t).as_deref(), Some(REGRA));
        anexar(r#"{"type":"user","message":{"content":"e agora"}}"#);
        assert_eq!(aviso_em(&marcas, "s1", &t), None);
        // Outra conversa tem a sua própria marca.
        assert_eq!(aviso_em(&marcas, "s2", &t).as_deref(), Some(REGRA));
        // Sem id de conversa, nada (sem marca, repetiria a cada pedido).
        assert_eq!(aviso_em(&marcas, "../", &t), None);
    }

    #[test]
    fn a_conversa_ja_aberta_recebe_o_texto_novo_uma_vez() {
        let d = tempfile::tempdir().unwrap();
        let t = d.path().join("s1.jsonl");
        std::fs::write(&t, "{}\n").unwrap();
        // A marca de uma versão do Keep anterior à regra de respostas: só o tanto lido.
        std::fs::write(d.path().join("s1"), "3").unwrap();
        assert_eq!(aviso_em(d.path(), "s1", &t, "novo").as_deref(), Some("novo"));
        assert_eq!(aviso_em(d.path(), "s1", &t, "novo"), None);
        assert_eq!(aviso_em(d.path(), "s1", &t, "mais novo").as_deref(), Some("mais novo"));
    }

    #[test]
    fn as_regras_curtas_cabem_em_dez_linhas() {
        assert!(REGRA.lines().count() + RESPOSTAS.lines().count() <= 10);
    }
}
