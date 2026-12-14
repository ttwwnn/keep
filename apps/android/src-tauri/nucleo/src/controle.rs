//! The control of this phone by a paired computer (docs/android.md, "Controle pelo computador"): the key the phone made
//! for it, given to the `keep` there with the phone's name and Tailscale address (`keep celular guardar`, on its
//! standard input), which keeps them for `keep celular` to prove its requests with. The phone's side is the app's
//! (ControleServico.kt).

use std::io::Cursor;

use keep_proto::comando_remoto;
use serde_json::{Value, json};

use crate::Erro;
use crate::conexao::{Conexao, ESPERA_PONTE};
use crate::envio::executa;

/// The `keep` that brought `keep celular`: an older one reads `celular` as the name of a workspace, and opens one.
const CONTROLE_DESDE: (u32, u32, u32) = (0, 3, 306);

impl Conexao {
    /// This phone's name, its Tailscale address and the control's port, and the key (base64) given to the computer:
    /// Ok once it kept them, in the place of any other phone's.
    pub async fn guarda_controle(&self, nome: &str, endereco: &str, porta: u16, chave: &str) -> Result<(), Erro> {
        let c = self.computador();
        let la = c.nome.clone();
        if self.versao_la().await? < CONTROLE_DESDE {
            let (a, b, d) = CONTROLE_DESDE;
            return Err(Erro::Ponte(format!("o Keep de {la} é de antes da versão {a}.{b}.{d}, que recebe o controle: atualize-o")));
        }
        let linha = comando_remoto(c.keep.as_deref().unwrap_or("keep"), &["celular", "guardar"]);
        let corpo = json!({ "nome": nome, "endereco": endereco, "porta": porta, "chave": chave }).to_string().into_bytes();
        let sessao = self.sessao().await?;
        let lido = tokio::time::timeout(ESPERA_PONTE, executa(&sessao, &linha, Some(Cursor::new(corpo)), None, 4096));
        let feito = match lido.await {
            Ok(feito) => feito?,
            Err(_) => {
                self.esquece(&sessao).await;
                return Err(Erro::SemRede(format!("{la} parou de responder")));
            }
        };
        match feito.codigo {
            Some(126 | 127) => Err(Erro::Ponte(format!("não achei o Keep em {la}: instale-o lá e pareie de novo"))),
            None => Err(Erro::SemRede(format!("a conexão com {la} caiu"))),
            Some(_) => {
                let v: Value = serde_json::from_slice(&feito.saida).unwrap_or(Value::Null);
                if v["ok"] == true {
                    Ok(())
                } else {
                    let dito = v["detalhe"].as_str().unwrap_or("não guardou a chave");
                    Err(Erro::Outro(format!("{la}: {dito}")))
                }
            }
        }
    }
}
