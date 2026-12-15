//! A regra de economia de testes e revisões (pedido de 14/12/2026: o Claude gastava tokens e tempo com teste e revisão
//! demais), levada pelo gancho `conta-da-aba --gancho` a toda conversa do Claude aberta numa aba do Keep, de qualquer
//! workspace. Vai uma vez por conversa, e de novo quando o transcript ganha um `compact_boundary` (a compactação tira
//! do contexto o que o gancho entregou). A conversa retomada pelo mesmo id traz a regra no histórico; com id novo, é
//! conversa nova. Conversa já aberta, sem marca, recebe no próximo pedido.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use crate::caminhos;

pub const REGRA: &str = "Regra de economia do Keep (vale em toda conversa, até a pessoa mandar o contrário: teste e revisão em excesso gastam tokens e tempo):
- Testes: rode só os que cobrem o que mudou. A suíte inteira, no máximo uma vez por PR, no fim, e só se a mudança tocou código compartilhado. Não repita teste que já passou sem mudança no código que ele cobre.
- Teste novo: um por comportamento pedido, com a prova de que falha quando sabotado; a sabotagem vale só para os testes novos.
- Revisão: nada de subagente revisor, /code-review, PR-Agent, /simplify ou segunda opinião; basta uma releitura do próprio diff antes do PR.
- Se o CLAUDE.md do projeto exigir revisão por agente, faça no máximo UMA, no fim do PR, com o Sonnet.
- Não releia arquivo grande nem log inteiro: rg -n, sed -n 'a,bp' ou head.";

const COMPACTOU: &[u8] = b"\"subtype\":\"compact_boundary\"";

/// A regra, se esta conversa de uma aba do Keep ainda não a tem no contexto.
pub fn aviso_do_gancho(sessao: &str, transcript: &str) -> Option<String> {
    std::env::var("KEEP_WORKSPACE").ok().filter(|w| !w.is_empty())?;
    aviso_em(&caminhos::estado().join("avisos-de-economia"), sessao, Path::new(transcript))
}

/// A marca da conversa guarda até onde o transcript foi lido; cada pedido lê só o que entrou desde o anterior.
fn aviso_em(pasta: &Path, sessao: &str, transcript: &Path) -> Option<String> {
    let limpo: String = sessao.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    if limpo.is_empty() {
        return None;
    }
    let marca = pasta.join(limpo);
    let ate = std::fs::metadata(transcript).map_or(0, |m| m.len());
    let lido = std::fs::read_to_string(&marca).ok().and_then(|t| t.trim().parse::<u64>().ok());
    let entrega = lido.is_none_or(|de| compactou(transcript, de, ate));
    let _ = std::fs::create_dir_all(pasta);
    let _ = std::fs::write(&marca, ate.to_string());
    entrega.then(|| REGRA.to_string())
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
    fn a_regra_curta_cabe_em_dez_linhas() {
        assert!(REGRA.lines().count() <= 10);
    }
}
