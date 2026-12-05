//! The device's key as SSH sees it. The Keystore hands out a P-256 point and DER signatures (`SHA256withECDSA`);
//! SSH wants the `ecdsa-sha2-nistp256` blob and its own signature format. Nothing here sees a private key.

use std::future::Future;
use std::sync::Arc;

use russh::keys::HashAlg;
use russh::keys::agent::AgentIdentity;

use crate::Assinador;

/// The only kind of key the device has.
pub const TIPO: &str = "ecdsa-sha2-nistp256";

/// The SSH blob of a P-256 public key given as its uncompressed point (`04 || x || y`).
pub fn blob_publico(ponto: &[u8]) -> Result<Vec<u8>, String> {
    if ponto.len() != 65 || ponto[0] != 4 {
        return Err("a chave do aparelho não é um ponto P-256".into());
    }
    let mut b = Vec::with_capacity(104);
    string(&mut b, TIPO.as_bytes());
    string(&mut b, b"nistp256");
    string(&mut b, ponto);
    Ok(b)
}

/// The SSH signature blob (`string tipo, string(mpint r, mpint s)`) of a DER ECDSA signature.
pub fn assinatura_ssh(der: &[u8]) -> Result<Vec<u8>, String> {
    let (r, s) = der_rs(der).ok_or("a assinatura do Keystore não é DER")?;
    let mut dentro = Vec::with_capacity(72);
    mpint(&mut dentro, r);
    mpint(&mut dentro, s);
    let mut b = Vec::with_capacity(dentro.len() + 27);
    string(&mut b, TIPO.as_bytes());
    string(&mut b, &dentro);
    Ok(b)
}

/// `SEQUENCE { INTEGER r, INTEGER s }`, nothing before or after.
fn der_rs(der: &[u8]) -> Option<(&[u8], &[u8])> {
    let (0x30, corpo, []) = tlv(der)? else { return None };
    let (0x02, r, depois) = tlv(corpo)? else { return None };
    let (0x02, s, []) = tlv(depois)? else { return None };
    Some((r, s))
}

/// One DER element: tag, contents, what follows. A P-256 signature's lengths fit in the short form or in one byte.
fn tlv(b: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let tag = *b.first()?;
    let (n, inicio) = match *b.get(1)? {
        n if n < 0x80 => (n as usize, 2),
        0x81 => (*b.get(2)? as usize, 3),
        _ => return None,
    };
    let corpo = b.get(inicio..inicio + n)?;
    Some((tag, corpo, &b[inicio + n..]))
}

/// A non-negative integer as SSH's mpint: no leading zeros, and one zero in front when the top bit is set.
fn mpint(out: &mut Vec<u8>, x: &[u8]) {
    let x = &x[x.iter().take_while(|b| **b == 0).count()..];
    if x.first().is_some_and(|b| b & 0x80 != 0) {
        out.extend_from_slice(&(x.len() as u32 + 1).to_be_bytes());
        out.push(0);
        out.extend_from_slice(x);
    } else {
        string(out, x);
    }
}

fn string(out: &mut Vec<u8>, s: &[u8]) {
    out.extend_from_slice(&(s.len() as u32).to_be_bytes());
    out.extend_from_slice(s);
}

/// Why the device could not sign.
#[derive(Debug)]
pub enum ErroDeAssinatura {
    Sessao,
    Assinador(String),
}

impl From<russh::SendError> for ErroDeAssinatura {
    fn from(_: russh::SendError) -> Self {
        ErroDeAssinatura::Sessao
    }
}

/// russh's signer: the data signed by the device's key, and the signature put after it, as an agent's is.
pub(crate) struct Assina(pub Arc<dyn Assinador>);

impl russh::Signer for Assina {
    type Error = ErroDeAssinatura;

    fn auth_sign(
        &mut self,
        _chave: &AgentIdentity,
        _hash: Option<HashAlg>,
        mut dados: Vec<u8>,
    ) -> impl Future<Output = Result<Vec<u8>, Self::Error>> + Send {
        let assinador = Arc::clone(&self.0);
        async move {
            let copia = dados.clone();
            // The Keystore answers on the app's side, which may take a while; not on the session's thread.
            let der = tokio::task::spawn_blocking(move || assinador.assina(&copia))
                .await
                .map_err(|e| ErroDeAssinatura::Assinador(e.to_string()))?
                .map_err(ErroDeAssinatura::Assinador)?;
            let assinatura = assinatura_ssh(&der).map_err(ErroDeAssinatura::Assinador)?;
            string(&mut dados, &assinatura);
            Ok(dados)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_assinatura_der_vira_a_do_ssh() {
        // r with the top bit set (gets a zero in front), s with a leading zero byte (loses it).
        let r = [0x80u8; 32];
        let mut s = vec![0u8; 1];
        s.extend_from_slice(&[0x11u8; 31]);
        let mut der = vec![0x30, 0];
        der.extend_from_slice(&[0x02, 33, 0x00]);
        der.extend_from_slice(&r);
        der.extend_from_slice(&[0x02, 32]);
        der.extend_from_slice(&s);
        der[1] = (der.len() - 2) as u8;
        let ssh = assinatura_ssh(&der).unwrap();
        let mut esperado = Vec::new();
        string(&mut esperado, TIPO.as_bytes());
        let mut dentro = Vec::new();
        dentro.extend_from_slice(&33u32.to_be_bytes());
        dentro.push(0);
        dentro.extend_from_slice(&r);
        dentro.extend_from_slice(&31u32.to_be_bytes());
        dentro.extend_from_slice(&[0x11u8; 31]);
        string(&mut esperado, &dentro);
        assert_eq!(ssh, esperado);
        assert!(assinatura_ssh(&der[..der.len() - 1]).is_err(), "cortada");
        assert!(assinatura_ssh(&[der.clone(), vec![0]].concat()).is_err(), "com sobra");
    }

    #[test]
    fn o_blob_publico_e_o_de_uma_chave_p256() {
        let mut ponto = vec![4u8];
        ponto.extend_from_slice(&[7u8; 64]);
        let blob = blob_publico(&ponto).unwrap();
        assert_eq!(keep_proto::pareamento::tipo_da_chave(&blob), Some(TIPO));
        assert!(blob_publico(&ponto[1..]).is_err());
    }
}
