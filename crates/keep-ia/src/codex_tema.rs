//! O realce de código do Codex nas cores do terminal, como o do Claude Code no tema `dark-ansi`: `theme = "ansi"` na
//! seção `[tui]` do `~/.codex/config.toml` (a opção oficial do Codex, `tui.theme`). Sem ela, o Codex pinta código,
//! diff e a linha de status com a Catppuccin, em cores fixas que nenhum tema do Keep alcança.
//!
//! Gravado uma vez, na primeira subida do Codex numa aba (`keep ia rodar` no Mac, `keep ia confinar` no Windows), e só
//! onde a pessoa não escolheu tema (o `/theme` do Codex grava a escolha aí): a marca `codex-tema-ansi` na pasta do
//! Keep diz que já foi, e quem apagar a linha depois fica sem ela. As contas do GPT leem o mesmo arquivo (um link para
//! ele, `login::liga_ao_principal`).

use std::path::Path;

const LINHA: &str = "theme = \"ansi\"";

/// O `config.toml` com o tema, ou `None` onde ele não entra: a pessoa já escolheu um, ou escreveu o `tui` de um
/// jeito (tabela em linha, chaves com ponto na raiz) em que uma seção `[tui]` nova seria um erro de TOML.
pub fn com_tema(texto: &str) -> Option<String> {
    let linhas: Vec<&str> = texto.lines().collect();
    let sem_comentario = |l: &str| l.split('#').next().unwrap_or("").trim().to_string();
    let chave = |l: &str| sem_comentario(l).split_once('=').map(|(k, _)| k.trim().trim_matches('"').to_string());
    let mut secao = String::new();
    let mut cabecalho = None;
    for (i, linha) in linhas.iter().enumerate() {
        let limpa = sem_comentario(linha);
        if limpa.starts_with('[') {
            secao = limpa.trim_matches(|c| c == '[' || c == ']').trim().to_string();
            if secao == "tui" {
                cabecalho = Some(i);
            }
            continue;
        }
        let Some(k) = chave(linha) else { continue };
        match secao.as_str() {
            "tui" if k == "theme" => return None,
            "" if k == "tui" || k.starts_with("tui.") => return None,
            _ => {}
        }
    }
    let mut saida: Vec<String> = linhas.iter().map(|l| l.to_string()).collect();
    match cabecalho {
        Some(i) => saida.insert(i + 1, LINHA.to_string()),
        None => {
            if saida.last().is_some_and(|l| !l.trim().is_empty()) {
                saida.push(String::new());
            }
            saida.push("[tui]".to_string());
            saida.push(LINHA.to_string());
        }
    }
    Some(saida.join("\n") + "\n")
}

/// Grava o tema no `config.toml` de `codex` (a pasta do Codex) uma vez só, com a marca em `marca`. Devolve se gravou.
pub fn garantir_em(codex: &Path, marca: &Path) -> Result<bool, String> {
    if marca.exists() || !codex.is_dir() {
        return Ok(false);
    }
    let arquivo = codex.join("config.toml");
    // O arquivo de verdade, não o link de uma conta: o `rename` trocaria o link por uma cópia.
    let arquivo = std::fs::canonicalize(&arquivo).unwrap_or(arquivo);
    let texto = match std::fs::read_to_string(&arquivo) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("não li {}: {e}", arquivo.display())),
    };
    let gravou = match com_tema(&texto) {
        Some(novo) => {
            crate::caminhos::grava_privado(&arquivo, novo.as_bytes()).map_err(|e| format!("não gravei {}: {e}", arquivo.display()))?;
            true
        }
        None => false,
    };
    crate::caminhos::grava_privado(marca, b"tui.theme do Codex: feito\n").map_err(|e| format!("não gravei {}: {e}", marca.display()))?;
    Ok(gravou)
}

/// A porta das abas: o tema no Codex da pessoa, com uma linha de aviso se não deu.
pub fn garantir() {
    let marca = crate::caminhos::estado().join("codex-tema-ansi");
    if let Err(e) = garantir_em(&crate::caminhos::codex(), &marca) {
        eprintln!("Keep: o realce de código do Codex segue o dele ({e}).");
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_tema_entra_na_secao_tui_e_nada_mais_muda() {
        let antes = "model = \"x\"\n\n[tui]\nscreen_reader_detection_done = true\n\n[tui.keymap.editor]\ninsert_newline = [\"shift-enter\"]\n";
        assert_eq!(
            com_tema(antes).unwrap(),
            "model = \"x\"\n\n[tui]\ntheme = \"ansi\"\nscreen_reader_detection_done = true\n\n[tui.keymap.editor]\ninsert_newline = [\"shift-enter\"]\n"
        );
        // Sem seção, ela vem no fim; arquivo vazio vira só ela.
        assert_eq!(com_tema("model = \"x\"\n").unwrap(), "model = \"x\"\n\n[tui]\ntheme = \"ansi\"\n");
        assert_eq!(com_tema("").unwrap(), "[tui]\ntheme = \"ansi\"\n");
    }

    #[test]
    fn o_tema_da_pessoa_fica() {
        for dela in [
            "[tui]\ntheme = \"dracula\"\n",
            "[tui]\n  \"theme\" = \"nord\" # o meu\n",
            "tui.theme = \"github\"\n",
            "tui = { theme = \"zenburn\" }\n",
            "tui.status_line = [\"model\"]\n",
        ] {
            assert_eq!(com_tema(dela), None, "{dela}");
        }
        // Um tema numa subseção ou comentado não é o tema.
        assert!(com_tema("[tui.keymap]\ntheme = \"x\"\n").is_some());
        assert!(com_tema("[tui]\n# theme = \"nord\"\n").is_some());
    }

    #[test]
    fn grava_uma_vez_e_respeita_quem_apagou() {
        let d = tempfile::tempdir().unwrap();
        let codex = d.path().join(".codex");
        let marca = d.path().join("estado/codex-tema-ansi");
        // Sem Codex instalado, nada.
        assert!(!garantir_em(&codex, &marca).unwrap());
        assert!(!marca.exists());
        std::fs::create_dir_all(&codex).unwrap();
        std::fs::write(codex.join("config.toml"), "[tui]\nx = 1\n").unwrap();
        assert!(garantir_em(&codex, &marca).unwrap());
        assert_eq!(std::fs::read_to_string(codex.join("config.toml")).unwrap(), "[tui]\ntheme = \"ansi\"\nx = 1\n");
        // A pessoa apagou a linha: fica apagada.
        std::fs::write(codex.join("config.toml"), "[tui]\nx = 1\n").unwrap();
        assert!(!garantir_em(&codex, &marca).unwrap());
        assert_eq!(std::fs::read_to_string(codex.join("config.toml")).unwrap(), "[tui]\nx = 1\n");
    }

    #[cfg(unix)]
    #[test]
    fn grava_no_arquivo_e_nao_no_link_da_conta() {
        let d = tempfile::tempdir().unwrap();
        let principal = d.path().join(".codex");
        let conta = d.path().join("conta");
        std::fs::create_dir_all(&principal).unwrap();
        std::fs::create_dir_all(&conta).unwrap();
        std::fs::write(principal.join("config.toml"), "").unwrap();
        std::os::unix::fs::symlink(principal.join("config.toml"), conta.join("config.toml")).unwrap();
        assert!(garantir_em(&conta, &d.path().join("marca")).unwrap());
        assert!(conta.join("config.toml").symlink_metadata().unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read_to_string(principal.join("config.toml")).unwrap(), "[tui]\ntheme = \"ansi\"\n");
    }
}
