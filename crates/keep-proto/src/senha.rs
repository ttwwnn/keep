//! A decision on a use of a kept password (`keep ia senha usar`) taken on a paired phone (pedido de 13/12/2026): the
//! bytes the phone's key signs and the Mac checks, the same on both sides.

/// What the phone signs to answer `decisao` (`uma`, `15min` or `negar`) to the request `id`, with the request as the
/// Mac listed it: the tab (none: a program outside the tabs), the password's name and the very command. A signature
/// says yes only to what the phone showed, and only once: `id` is the Mac's, random and of one use. Each field goes
/// with its length before it, so no two requests read alike.
pub fn mensagem_da_decisao(
    id: &str, decisao: &str, workspace: Option<&str>, aba: Option<u32>, senha: &str, comando: &str,
) -> Vec<u8> {
    let aba = aba.map(|a| a.to_string()).unwrap_or_default();
    let mut m = b"keep-senha-decisao/1".to_vec();
    for campo in [id, decisao, workspace.unwrap_or(""), &aba, senha, comando] {
        m.extend_from_slice(&(campo.len() as u32).to_be_bytes());
        m.extend_from_slice(campo.as_bytes());
    }
    m
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn cada_campo_vai_com_o_tamanho_e_nenhum_se_confunde_com_o_vizinho() {
        let um = mensagem_da_decisao("a1", "uma", Some("w"), Some(3), "teste-1", "ls");
        assert!(um.starts_with(b"keep-senha-decisao/1\0\0\0\x02a1\0\0\0\x03uma"));
        assert_ne!(um, mensagem_da_decisao("a1", "uma", Some("w"), Some(3), "teste-1l", "s"));
        assert_ne!(um, mensagem_da_decisao("a1", "15min", Some("w"), Some(3), "teste-1", "ls"));
        assert_ne!(mensagem_da_decisao("a1", "uma", None, None, "t", "c"), mensagem_da_decisao("a1", "uma", Some(""), Some(0), "t", "c"));
    }
}
