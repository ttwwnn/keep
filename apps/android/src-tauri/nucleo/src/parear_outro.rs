//! Another device paired with a computer from the phone (docs/android.md, "Parear outro aparelho"): the one-use code
//! that `keep host parear --pela-janela` makes there, as the Mac's sheet asks for it (PairingSheet.swift), shown here
//! as a QR. The code is good while the channel that asked for it stays open: the end of its input there (the sheet
//! closed, the app gone, the network down) retires it, and so does its expiry or its use.

use std::future::Future;

use keep_proto::comando_remoto;
use qrcode::{Color, EcLevel, QrCode};
use russh::client::Msg;
use russh::{Channel, ChannelMsg};
use serde::Deserialize;

use crate::conexao::{Conexao, ESPERA_PONTE};
use crate::Erro;

/// The most of the first line there: the code, its fingerprint and expiry are well under a KB.
const LINHA_MAX: usize = 64 << 10;

/// A one-use code to pair another device with the computer, and its QR.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodigoNovo {
    /// The `keep-parear:` text, which the other device's app reads from the QR or takes pasted.
    pub codigo: String,
    /// The computer's host key fingerprint, which the other device shows before keeping the computer.
    pub impressao: String,
    /// Until when it is good, in Unix seconds.
    pub vence: u64,
    /// The QR's modules, row by row, `lado` by `lado`; true is dark. Error correction L, as the Mac's sheet draws it.
    pub lado: usize,
    pub modulos: Vec<bool>,
}

/// How a pairing under way ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fim {
    /// Another device took the code: its key is in the computer's `authorized_keys`.
    Aceito,
    /// Given up here: the code is retired there.
    Parado,
}

/// A code shown, waiting for another device to take it.
pub struct Pareando {
    canal: Channel<Msg>,
    nome: String,
}

#[derive(Deserialize)]
struct Linha {
    codigo: Option<String>,
    impressao: Option<String>,
    vence: Option<u64>,
    erro: Option<String>,
}

/// The QR of a text, as the Mac's sheet makes it (`CIQRCodeGenerator`, correction L): its side and its modules.
pub fn qr_de(texto: &str) -> Result<(usize, Vec<bool>), Erro> {
    let codigo = QrCode::with_error_correction_level(texto, EcLevel::L).map_err(|e| Erro::Outro(format!("o código não coube num QR ({e})")))?;
    Ok((codigo.width(), codigo.to_colors().into_iter().map(|c| c == Color::Dark).collect()))
}

/// The words asked of the `keep` there: through the sshd this phone reaches, at the addresses this phone knows,
/// the one that works first. A key that may forward ports is never asked for from here.
pub fn palavras(porta: u16, enderecos: &[String]) -> Vec<String> {
    let mut p: Vec<String> = ["host", "parear", "--pela-janela", "--porta"].map(String::from).into();
    p.push(porta.to_string());
    for e in enderecos.iter().filter(|e| keep_proto::pareamento::endereco_valido(e)) {
        p.push("--endereco".into());
        p.push(e.clone());
    }
    p
}

impl Conexao {
    /// A new code to pair another device with this computer, and the wait for it. Nothing is written to the input
    /// there: its end is what gives the code up (`Pareando::espera`).
    pub async fn parear_outro(&self) -> Result<(CodigoNovo, Pareando), Erro> {
        let c = self.computador();
        let nome = c.nome.clone();
        let args = palavras(c.porta, &c.enderecos);
        let ditas: Vec<&str> = args.iter().map(String::as_str).collect();
        let linha = comando_remoto(c.keep.as_deref().unwrap_or("keep"), &ditas);
        let sessao = self.sessao().await?;
        let mut canal = sessao.channel_open_session().await.map_err(|e| Erro::SemRede(e.to_string()))?;
        canal.exec(false, linha).await.map_err(|e| Erro::SemRede(e.to_string()))?;
        let lida = tokio::time::timeout(ESPERA_PONTE, primeira_linha(&mut canal)).await;
        let (saida, erro, codigo_de_saida) = match lida {
            Ok(l) => l,
            Err(_) => {
                let _ = canal.close().await;
                return Err(Erro::SemRede(format!("{nome} não respondeu a tempo")));
            }
        };
        let lido = serde_json::from_slice::<Linha>(&saida).ok();
        if let Some(Linha { codigo: Some(codigo), impressao: Some(impressao), vence: Some(vence), .. }) = lido {
            let (lado, modulos) = match qr_de(&codigo) {
                Ok(q) => q,
                Err(e) => {
                    let _ = canal.eof().await;
                    let _ = canal.close().await;
                    return Err(e);
                }
            };
            return Ok((CodigoNovo { codigo, impressao, vence, lado, modulos }, Pareando { canal, nome }));
        }
        let _ = canal.close().await;
        if let Some(Linha { erro: Some(e), .. }) = lido {
            return Err(Erro::Outro(e));
        }
        Err(match codigo_de_saida {
            Some(126 | 127) => Erro::Ponte(format!("não achei o Keep em {nome}: instale-o lá e pareie de novo")),
            // An older `keep` there: no `--pela-janela`, or none of this.
            Some(2) => Erro::Ponte(format!("o Keep de {nome} não sabe fazer isso: atualize-o")),
            None => Erro::SemRede(format!("a conexão com {nome} caiu")),
            Some(_) => {
                let dito = String::from_utf8_lossy(&erro);
                let dito = dito.trim().trim_start_matches("keep: ");
                Erro::Outro(if dito.is_empty() { format!("{nome} não gerou o código") } else { dito.lines().next().unwrap_or(dito).to_string() })
            }
        })
    }
}

/// What came before the first line ended, or before the channel did: the line, what went to stderr, the exit code.
async fn primeira_linha(canal: &mut Channel<Msg>) -> (Vec<u8>, Vec<u8>, Option<u32>) {
    let (mut saida, mut erro, mut codigo) = (Vec::new(), Vec::new(), None);
    while let Some(msg) = canal.wait().await {
        match msg {
            ChannelMsg::Data { data } => {
                saida.extend_from_slice(&data);
                if let Some(fim) = saida.iter().position(|b| *b == b'\n') {
                    saida.truncate(fim);
                    break;
                }
                if saida.len() > LINHA_MAX {
                    break;
                }
            }
            ChannelMsg::ExtendedData { data, .. } if erro.len() < 4096 => erro.extend_from_slice(&data),
            ChannelMsg::ExitStatus { exit_status } => codigo = Some(exit_status),
            ChannelMsg::Close => break,
            _ => {}
        }
    }
    (saida, erro, codigo)
}

impl Pareando {
    /// Until another device takes the code, or the code ends there (expired, or the computer said why), or `parar`
    /// resolves: then the input there ends, the code is retired, and this waits a little for it to be gone.
    pub async fn espera(mut self, parar: impl Future<Output = ()>) -> Result<Fim, Erro> {
        tokio::pin!(parar);
        let mut dito = Vec::new();
        let mut codigo = None;
        let acabou = loop {
            tokio::select! {
                biased;
                () = &mut parar => break false,
                msg = self.canal.wait() => match msg {
                    Some(ChannelMsg::Data { data }) if dito.len() < LINHA_MAX => dito.extend_from_slice(&data),
                    Some(ChannelMsg::ExitStatus { exit_status }) => codigo = Some(exit_status),
                    Some(ChannelMsg::Close) | None => break true,
                    _ => {}
                },
            }
        };
        if !acabou {
            // The end of its input is what `keep host parear --pela-janela` waits for to retire the key.
            let _ = self.canal.eof().await;
            let _ = tokio::time::timeout(ESPERA_PONTE, async {
                while let Some(msg) = self.canal.wait().await {
                    if matches!(msg, ChannelMsg::Close) {
                        break;
                    }
                }
            })
            .await;
            let _ = self.canal.close().await;
            return Ok(Fim::Parado);
        }
        match codigo {
            Some(0) => Ok(Fim::Aceito),
            None => Err(Erro::SemRede(format!("a conexão com {} caiu, e o código não vale mais", self.nome))),
            Some(_) => {
                let erro = String::from_utf8_lossy(&dito)
                    .lines()
                    .find_map(|l| serde_json::from_str::<Linha>(l).ok().and_then(|l| l.erro))
                    .unwrap_or_else(|| "o código não vale mais".into());
                Err(Erro::Outro(erro))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_palavras_pedem_o_sshd_e_os_enderecos_deste_aparelho_sem_encaminhar() {
        let p = palavras(2222, &["100.64.0.7".into(), "-oProxyCommand=x".into(), "192.168.0.5".into()]);
        assert_eq!(p, ["host", "parear", "--pela-janela", "--porta", "2222", "--endereco", "100.64.0.7", "--endereco", "192.168.0.5"]);
        assert!(!p.iter().any(|w| w == "--encaminhar"));
    }

    #[test]
    fn o_qr_e_o_do_texto() {
        let (lado, modulos) = qr_de("keep-parear:teste").unwrap();
        assert_eq!(modulos.len(), lado * lado);
        // The finder pattern in the top-left corner: a dark ring, a light ring, a dark 3×3 centre.
        let em = |x: usize, y: usize| modulos[y * lado + x];
        assert!((0..7).all(|i| em(i, 0) && em(0, i) && em(6, i) && em(i, 6)));
        assert!((1..6).all(|i| !em(i, 1) && !em(1, i)));
        assert!((2..5).all(|y| (2..5).all(|x| em(x, y))));
    }
}
