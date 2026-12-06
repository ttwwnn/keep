use keep_ia::{caminhos, contas::donos};
use serde_json::{Value, json};
use std::{fs, path::Path};

#[allow(dead_code)]
pub fn claude(nome: &str, pct: f64, horas: f64) {
    // SAFETY: as suítes que usam esta casa de teste têm um só teste por processo.
    unsafe { std::env::set_var("KEEP_IA_TESTE_ARMAZEM", "arquivo") };
    let fixa = caminhos::fixas().join(nome);
    let chave = format!("dono-{nome}");
    let acesso = format!("acesso-falso-{nome}");
    grava(&fixa.join("keep.json"), json!({"versao": 1, "apelido": nome, "uuid": chave}));
    grava(&fixa.join(".credentials.json"), json!({"claudeAiOauth": {
        "accessToken": acesso, "refreshToken": "refresh-falso", "expiresAt": donos::agora_ms() + 3_600_000
    }}));
    acrescenta("donos.json", &donos::impressao(&acesso), json!({"uuid": chave, "em": donos::agora_ms()}));
    uso(&format!("claude:{chave}"), pct, horas);
}

#[allow(dead_code)]
pub fn gpt() {
    grava(&caminhos::codex().join("auth.json"), json!({"tokens": {
        "access_token": "acesso-falso", "account_id": "dono-gpt"
    }}));
    uso("codex:dono-gpt", 5.0, 1.0);
}

pub fn uso(id: &str, percent: f64, horas: f64) {
    let t = donos::agora_ms() as f64 / 1000.0;
    let arquivo = caminhos::estado().join("uso.json");
    let mut cache = le(&arquivo);
    cache["contas"][id] = json!({
        "reading": { "windows": [{ "label": "7d", "title": "Semanal", "percent": percent, "resetsAt": t + horas * 3600.0 }],
                     "limitReached": percent >= 100.0 },
        "measuredAt": t
    });
    grava(&arquivo, cache);
}

fn acrescenta(arquivo: &str, chave: &str, valor: Value) {
    let arquivo = caminhos::estado().join(arquivo);
    let mut v = le(&arquivo);
    v[chave] = valor;
    grava(&arquivo, v);
}

fn le(p: &Path) -> Value {
    fs::read(p).ok().map(|b| serde_json::from_slice(&b).unwrap()).unwrap_or_else(|| json!({}))
}

fn grava(p: &Path, v: Value) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, serde_json::to_vec(&v).unwrap()).unwrap();
}
