//! The Keep's version, from the one place every PR raises it: the Windows app's `package.json` (the crates stay at
//! 0.0.1). `keep --version`, `keep quem` and the daemon's answer to `ClientMsg::Version` say it. Built away from the
//! repository, the crate's own version stands in.

fn main() {
    // Read as it runs: a target folder shared by two worktrees keeps the script compiled in the other one.
    let crate_aqui = std::env::var("CARGO_MANIFEST_DIR").expect("o cargo diz a pasta");
    let manifesto = std::path::Path::new(&crate_aqui).join("../../apps/windows/package.json");
    println!("cargo:rerun-if-changed={}", manifesto.display());
    let versao = std::fs::read_to_string(&manifesto)
        .ok()
        .and_then(|texto| versao_em(&texto))
        .unwrap_or_else(|| std::env::var("CARGO_PKG_VERSION").unwrap_or_default());
    println!("cargo:rustc-env=KEEP_VERSAO={versao}");
}

/// The first `"version": "…"` of the file: the package's own, which comes before its dependencies'.
fn versao_em(texto: &str) -> Option<String> {
    let depois = &texto[texto.find("\"version\"")? + "\"version\"".len()..];
    let valor = depois.trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    let versao = &valor[..valor.find('"')?];
    versao.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+')).then(|| versao.to_string())
}
