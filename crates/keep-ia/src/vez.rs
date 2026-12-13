//! A vez de retomar (pedido de 12/12/2026): retomar uma conversa grande, ou mandar o "continue" a uma conversa parada há
//! mais tempo que o cache, relê a conversa inteira na conta (a pergunta do Claude Code diz uns 5% da janela de 5 h de
//! uma conta Pro para 290 mil tokens). Dez retomadas juntas esvaziaram uma janela em dez minutos. Uma por vez em todo o
//! Mac: a próxima espera `VEZ_MS` depois da última, e só vem se couber na folga da janela de 5 h da conta dela, somadas
//! as retomadas que a medição do rodapé ainda não viu.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::caminhos;
use crate::contas::{Conta, donos::agora_ms};
use crate::uso;

/// Quanto a próxima retomada espera depois da última.
pub const VEZ_MS: u64 = 120_000;
/// O que retomar custa, em pontos da janela de 5 h por mil tokens da conversa, enquanto o Claude Code não o disse numa
/// pergunta de retomar da conta: 5% para 293,6 mil tokens, a de 12/12/2026 numa conta Pro.
const POR_MIL: f64 = 5.0 / 293.6;
/// Quanto tempo uma retomada fica no registro.
const GUARDA_MS: u64 = 6 * 3600 * 1000;

#[derive(Serialize, Deserialize, Default)]
struct Registro {
    #[serde(default)]
    retomadas: Vec<Retomada>,
    /// Os pontos por mil tokens de cada conta (a chave dela), como a pergunta de retomar os disse por último.
    #[serde(default)]
    por_mil: BTreeMap<String, f64>,
}

#[derive(Serialize, Deserialize, Clone)]
struct Retomada {
    conta: String,
    ws: String,
    aba: u32,
    pontos: f64,
    em_ms: u64,
}

fn arquivo() -> PathBuf {
    caminhos::estado().join("retomadas.json")
}

/// Lê, muda e grava o registro com a trava dele.
fn com_registro<T>(f: impl FnOnce(&mut Registro) -> T) -> T {
    let _ = std::fs::create_dir_all(caminhos::estado());
    let trava = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(caminhos::estado().join("retomadas.trava"));
    let _trava = trava.ok().filter(|t| t.lock().is_ok());
    let mut r: Registro = std::fs::read(arquivo()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let saida = f(&mut r);
    let agora = agora_ms();
    r.retomadas.retain(|x| agora.saturating_sub(x.em_ms) < GUARDA_MS);
    if let Ok(texto) = serde_json::to_vec_pretty(&r) {
        let tmp = arquivo().with_extension("json.tmp");
        if std::fs::File::create(&tmp).and_then(|mut f| f.write_all(&texto)).is_ok() {
            let _ = std::fs::rename(&tmp, arquivo());
        }
    }
    saida
}

/// O que retomar uma conversa de `tokens` custa na conta, em pontos da janela de 5 h.
pub fn custo(conta: Option<&Conta>, tokens: f64) -> f64 {
    let por_mil = conta.and_then(|c| com_registro(|r| r.por_mil.get(&c.key).copied())).unwrap_or(POR_MIL);
    tokens / 1000.0 * por_mil
}

/// A pergunta de retomar disse que `tokens` custam `pontos` da janela de 5 h da conta.
pub fn aprender(conta: &Conta, tokens: f64, pontos: f64) {
    if tokens > 0.0 && pontos > 0.0 {
        com_registro(|r| r.por_mil.insert(conta.key.clone(), pontos / tokens * 1000.0));
    }
}

/// A vez de a aba `ws`#`aba` retomar, na conta `conta`, uma conversa que custa `pontos` da janela de 5 h: tomada, ela
/// fica marcada, e a próxima espera. `Err` diz por que não é a vez dela.
pub fn tomar(conta: Option<&Conta>, ws: &str, aba: u32, pontos: f64) -> Result<(), String> {
    let linha = conta.and_then(|c| uso::em_cache_de(std::slice::from_ref(c)).into_iter().next());
    let agora = agora_ms();
    com_registro(|r| {
        if let Some(u) = r.retomadas.iter().filter(|x| x.ws != ws || x.aba != aba).max_by_key(|x| x.em_ms) {
            let ha = agora.saturating_sub(u.em_ms);
            if ha < VEZ_MS {
                return Err(format!(
                    "uma retomada por vez: {}#{} retomou há {} s, e a próxima espera {} s",
                    u.ws,
                    u.aba,
                    ha / 1000,
                    VEZ_MS / 1000
                ));
            }
        }
        if let (Some(c), Some(l)) = (conta, &linha) {
            let medida_ms = l.measured_at.map_or(0, |m| (m * 1000.0) as u64);
            let pendentes: f64 = r.retomadas.iter().filter(|x| x.conta == c.key && x.em_ms > medida_ms).map(|x| x.pontos).sum();
            if !l.cabe("5h", pendentes + pontos, agora as f64 / 1000.0) {
                return Err(format!(
                    "a janela de 5 h da conta não tem folga para retomar esta conversa ({pontos:.0}%{})",
                    if pendentes > 0.0 { format!(", mais {pendentes:.0}% de retomadas que a medição ainda não viu") } else { String::new() }
                ));
            }
        }
        r.retomadas.push(Retomada { conta: conta.map(|c| c.key.clone()).unwrap_or_default(), ws: ws.into(), aba, pontos, em_ms: agora });
        Ok(())
    })
}

/// Alguém tomou a vez há menos de `VEZ_MS`: a fila de retorno espera para acordar a próxima.
pub fn ocupada() -> Option<String> {
    let agora = agora_ms();
    com_registro(|r| {
        r.retomadas
            .iter()
            .max_by_key(|x| x.em_ms)
            .filter(|u| agora.saturating_sub(u.em_ms) < VEZ_MS)
            .map(|u| format!("uma retomada por vez: {}#{} retomou há {} s", u.ws, u.aba, agora.saturating_sub(u.em_ms) / 1000))
    })
}

#[cfg(test)]
pub(crate) mod testes {
    use super::*;

    /// As retomadas do registro ficam `VEZ_MS` mais velhas: a vez passou.
    pub(crate) fn passar_a_vez() {
        com_registro(|r| r.retomadas.iter_mut().for_each(|x| x.em_ms = x.em_ms.saturating_sub(VEZ_MS)));
    }
    use crate::contas::{self, testes::{casa, perfis}};

    /// Uma retomada por vez em todo o Mac, e só com folga na janela de 5 h da conta, somadas as retomadas que a medição
    /// ainda não viu (pedido de 12/12/2026).
    #[test]
    fn uma_retomada_por_vez_e_so_com_folga_na_janela() {
        let c = casa("vez-de-retomar");
        perfis(&[("G", "u-1", "ana@x.com")]);
        c.global("G", "r");
        let lista = contas::listar(true);
        let ana = contas::achar(&lista, "claude:ana").expect("a Ana").clone();
        uso::testes::medida_de_ha(&ana, 80.0, 10.0, 600.0);
        assert_eq!(tomar(Some(&ana), "W", 1, 5.0), Ok(()));
        // A mesma aba de novo pode; outra espera a vez.
        assert_eq!(tomar(Some(&ana), "W", 1, 5.0), Ok(()));
        assert!(tomar(Some(&ana), "W", 2, 1.0).unwrap_err().starts_with("uma retomada por vez"));
        assert!(ocupada().is_some());
        // Passada a vez: 80% medidos há 10 min, mais os 10 das retomadas que a medição não viu, mais 10, chega ao fim.
        passar_a_vez();
        assert_eq!(ocupada(), None);
        assert!(tomar(Some(&ana), "W", 2, 10.0).unwrap_err().contains("não tem folga"));
        assert_eq!(tomar(Some(&ana), "W", 2, 5.0), Ok(()));
        // O que a pergunta de retomar diz ensina o custo da conta.
        assert!((custo(Some(&ana), 293_600.0) - 5.0).abs() < 1e-9);
        aprender(&ana, 200_000.0, 4.0);
        assert!((custo(Some(&ana), 100_000.0) - 2.0).abs() < 1e-9);
    }
}
