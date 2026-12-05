//! The Keep's version, from the one place every PR raises it: the Windows app's `package.json` (the crates stay at
//! 0.0.1). `keep --version`, `keep quem` and the daemon's answer to `ClientMsg::Version` say it. Built away from the
//! repository, the crate's own version stands in.

fn main() {
    let manifesto = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/windows/package.json");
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
