//! A file of the phone sent to one of its computers (docs/android.md, "Caixa de composição"), as `keep cp` sends one
//! (keep_proto::copia): a tar stream unpacked beside where it goes and put in place only once all of it came, into
//! `~/.cache/keep/anexos` there, or `$KEEP_ANEXOS`. Its path there comes back, to go in a prompt.

use std::future::Future;
use std::io::Cursor;
use std::path::Path;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use keep_proto::copia::{CONFIRMA, DESCARTA, RECEBE, script};
use russh::ChannelMsg;
use russh::client::Handle;
use tokio::io::{AsyncRead, AsyncReadExt, ReadBuf};

use crate::Erro;
use crate::conexao::{Cliente, Conexao, ESPERA_PONTE};

/// The largest file sent: a photo, a document, a log; not a backup.
pub const LIMITE: u64 = 100 << 20;

/// How long a send may go without a byte taken from the file or a word from the computer: then the network froze.
/// russh waits for a write without a limit, and its keepalive does not run meanwhile, so nothing else would notice.
const PARADO: Duration = Duration::from_secs(60);

/// Where the files go there, the user's alone, its path written back.
const PASTA: &str = r#"a=${KEEP_ANEXOS:-$HOME/.cache/keep/anexos}
(umask 077; mkdir -p "$a") && chmod 700 "$a" && printf "%s\n" "$a""#;

/// Read there for `baixa_arquivo`: a file (not a folder, not a device) no bigger than the limit, as it is. One the Mac
/// keeps from SSH (Downloads, Documents, Desktop) comes through the Keep app there, which may read it (`keep ia arquivo`,
/// the Keep at `$3`); when that cannot either, the computer (named `$4`) refused it.
const LE: &str = r#"f=$1; m=$2; k=$3; c=$4
[ -f "$f" ] || { echo "não é um arquivo: $f" >&2; exit 3; }
n=$(wc -c 2>/dev/null < "$f") || { [ "$(uname)" = Darwin ] && PATH="$HOME/.local/bin:$PATH" "$k" ia arquivo "$f" "$m" && exit 0; echo "$c recusou a leitura de $f (permissão)" >&2; exit 5; }
[ $n -le "$m" ] || { echo "o arquivo passa de $((m / 1048576)) MB, o limite" >&2; exit 4; }
exec cat -- "$f""#;

/// The name a file goes by there: the last part of what it was called, its letters, digits, `.`, `_` and `-` (anything
/// else a `-`), never starting with `.` or `-`, and within the 100 bytes of a tar header, its extension kept.
pub fn nome_limpo(nome: &str) -> String {
    let base = nome.rsplit(['/', '\\']).next().unwrap_or("");
    let limpo: String = base.chars().map(|c| if c.is_alphanumeric() || "._-".contains(c) { c } else { '-' }).collect();
    let mut limpo = limpo.trim_start_matches(['.', '-']).to_string();
    if limpo.is_empty() {
        limpo = "arquivo".into();
    }
    if limpo.len() > 100 {
        let ponto = limpo.rfind('.').filter(|&i| limpo.len() - i <= 16 && i > 0);
        let (corpo, extensao) = match ponto {
            Some(i) => (&limpo[..i], &limpo[i..]),
            None => (&limpo[..], ""),
        };
        let mut corte = (100 - extensao.len()).min(corpo.len());
        while !corpo.is_char_boundary(corte) {
            corte -= 1;
        }
        limpo = format!("{}{extensao}", &corpo[..corte]);
    }
    limpo
}

/// A field of a tar header: the number in octal, zero-padded, and a NUL.
fn octal(cabecalho: &mut [u8; 512], de: usize, ate: usize, valor: u64) {
    let texto = format!("{valor:0largura$o}", largura = ate - de - 1);
    cabecalho[de..ate - 1].copy_from_slice(texto.as_bytes());
    cabecalho[ate - 1] = 0;
}

/// The header of one regular file in a tar stream (ustar), its owner's alone. `nome` is a `nome_limpo`.
pub fn cabecalho(nome: &str, tamanho: u64, data: u64) -> [u8; 512] {
    let mut h = [0u8; 512];
    h[..nome.len()].copy_from_slice(nome.as_bytes());
    octal(&mut h, 100, 108, 0o600);
    octal(&mut h, 108, 116, 0);
    octal(&mut h, 116, 124, 0);
    octal(&mut h, 124, 136, tamanho);
    octal(&mut h, 136, 148, data);
    h[156] = b'0';
    h[257..263].copy_from_slice(b"ustar\0");
    h[263..265].copy_from_slice(b"00");
    // The checksum is of the header with its own field taken as spaces.
    h[148..156].fill(b' ');
    let soma: u32 = h.iter().map(|&b| u32::from(b)).sum();
    h[148..156].copy_from_slice(format!("{soma:06o}\0 ").as_bytes());
    h
}

/// What closes the stream after the file: its last block filled with zeros, and the two empty blocks that end an
/// archive.
pub fn fim_do_tar(tamanho: u64) -> Vec<u8> {
    vec![0; ((512 - tamanho % 512) % 512) as usize + 1024]
}

impl Conexao {
    /// The file at `caminho` on the computer (one of a conversation's) brought into `destino` on the phone, whole or not
    /// at all: what `LE` reads there, up to the limit.
    pub async fn baixa_arquivo(&self, caminho: &str, destino: &Path) -> Result<u64, Erro> {
        let nome = self.computador().nome.clone();
        let keep = self.computador().keep.clone().unwrap_or_else(|| "keep".into());
        let linha = script(LE, &[caminho, &LIMITE.to_string(), &keep, &nome]);
        let sessao = self.sessao().await?;
        // shortcut: one deadline for the whole file, not one that waits on each byte as sending does; enough for
        // a photo or a document over a phone's network, not for 100 MB on a slow one.
        let lido = tokio::time::timeout(Duration::from_secs(600), executa(&sessao, &linha, None::<Cursor<Vec<u8>>>, None, LIMITE as usize + 1));
        let feito = match lido.await {
            Ok(feito) => feito?,
            Err(_) => return Err(Erro::SemRede(format!("{nome} parou de mandar o arquivo"))),
        };
        match feito.codigo {
            Some(0) if feito.saida.len() as u64 <= LIMITE => {}
            Some(0) => return Err(Erro::Outro(format!("o arquivo passa de {} MB, o limite", LIMITE >> 20))),
            Some(_) => {
                let dito = String::from_utf8_lossy(&feito.erro).trim().to_string();
                return Err(Erro::Outro(if dito.is_empty() { format!("{nome} não mandou o arquivo") } else { dito }));
            }
            None => return Err(Erro::SemRede(format!("a conexão com {nome} caiu"))),
        }
        tokio::fs::write(destino, &feito.saida).await.map_err(|e| Erro::Outro(format!("não guardei o arquivo ({e})")))?;
        Ok(feito.saida.len() as u64)
    }

    /// The file at `arquivo` (on the phone) sent to the computer as `nome` (`nome_limpo` makes it a plain name);
    /// where it is there comes back. A file of that name there is replaced.
    pub async fn envia_arquivo(&self, nome: &str, arquivo: &Path) -> Result<String, Erro> {
        let nome = nome_limpo(nome);
        let local = tokio::fs::File::open(arquivo).await.map_err(|e| Erro::Outro(format!("o arquivo não abriu ({e})")))?;
        let tamanho = local.metadata().await.map_err(|e| Erro::Outro(format!("o arquivo não abriu ({e})")))?.len();
        if tamanho > LIMITE {
            return Err(Erro::Outro(format!(
                "o arquivo tem {} MB, e o limite é de {} MB",
                tamanho.div_ceil(1 << 20),
                LIMITE >> 20
            )));
        }
        let pasta = self.roda_curto(&script(PASTA, &[])).await?;
        let pasta = pasta.lines().next().unwrap_or("");
        if !pasta.starts_with('/') {
            return Err(Erro::Outro(format!("{} não disse onde guardar o arquivo", self.computador().nome)));
        }
        let data = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        // A file that shrank while it was read leaves the stream short, and tar there refuses it.
        let andamento = Andamento::novo();
        let fluxo = Lido {
            dentro: Cursor::new(cabecalho(&nome, tamanho, data))
                .chain(local.take(tamanho))
                .chain(Cursor::new(fim_do_tar(tamanho))),
            andamento: andamento.clone(),
        };
        let linha = script(RECEBE, &[pasta, &nome]);
        let envio = self.roda(&linha, Some(fluxo), Some(&andamento));
        let Some(recebido) = vigiado(envio, &andamento, PARADO).await else {
            // The connection under it is stuck in a write: dropped, and the open tabs come back over a new one.
            self.rede_mudou();
            return Err(Erro::SemRede(format!("{} parou de receber o arquivo", self.computador().nome)));
        };
        let recebido = recebido?;
        let mut linhas = recebido.lines();
        let (Some(temporaria), Some(alvo)) = (linhas.next(), linhas.next()) else {
            return Err(Erro::Outro(format!("{} não disse onde o arquivo ficou", self.computador().nome)));
        };
        if let Err(e) = self.roda_curto(&script(CONFIRMA, &[temporaria, &nome, alvo])).await {
            let _ = self.roda_curto(&script(DESCARTA, &[temporaria])).await;
            return Err(e);
        }
        Ok(alvo.to_string())
    }

    /// `roda` with no input, for what takes as long as a bridge's start at most.
    async fn roda_curto(&self, linha: &str) -> Result<String, Erro> {
        tokio::time::timeout(ESPERA_PONTE, self.roda(linha, None::<Cursor<Vec<u8>>>, None))
            .await
            .map_err(|_| Erro::SemRede(format!("{} parou de responder", self.computador().nome)))?
    }

    /// `linha` run there on a channel of its own, `entrada` on its input: what it wrote, when it ended with 0; what
    /// it said on stderr, when not. Every word from there moves `andamento`.
    async fn roda(
        &self,
        linha: &str,
        entrada: Option<impl AsyncRead + Unpin>,
        andamento: Option<&Andamento>,
    ) -> Result<String, Erro> {
        let nome = &self.computador().nome;
        let sessao = self.sessao().await?;
        let feito = executa(&sessao, linha, entrada, andamento, 4096).await?;
        // The first line says what went wrong; tar's last one only that it ended in error.
        let disse = String::from_utf8_lossy(&feito.erro);
        let disse = disse.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
        match feito.codigo {
            Some(0) => Ok(String::from_utf8_lossy(&feito.saida).into_owned()),
            Some(c) if disse.is_empty() => Err(Erro::Outro(format!("{nome} não guardou o arquivo (código {c})"))),
            Some(_) => Err(Erro::Outro(format!("{nome} não guardou o arquivo: {disse}"))),
            None => Err(Erro::SemRede(format!("a conexão com {nome} caiu"))),
        }
    }
}

/// What a command run there left: its output and its stderr (each up to the limit given), and its exit code, if the
/// server said it.
pub(crate) struct Feito {
    pub saida: Vec<u8>,
    pub erro: Vec<u8>,
    pub codigo: Option<u32>,
}

/// A session channel of `sessao`. The sshd there refuses one past its `MaxSessions` (10 unless set) while that many are
/// open, as when a page back from the background asks for everything at once: refused, nothing ran there, so it is
/// asked for again as they end, for about 2 s. On the Galaxy (14/12/2026) the answer tapped on a password's
/// notification was lost so: "Failed to open channel (ConnectFailed)".
pub(crate) async fn abre_canal(sessao: &Handle<Cliente>) -> Result<russh::Channel<russh::client::Msg>, Erro> {
    let mut espera = Duration::from_millis(150);
    loop {
        match sessao.channel_open_session().await {
            Err(russh::Error::ChannelOpenFailure(_)) if espera <= Duration::from_millis(1200) => {
                tokio::time::sleep(espera).await;
                espera *= 2;
            }
            aberto => return aberto.map_err(|e| Erro::SemRede(e.to_string())),
        }
    }
}

/// `linha` run on a channel of its own of `sessao`, `entrada` on its input. Every word from there moves `andamento`.
pub(crate) async fn executa(
    sessao: &Handle<Cliente>,
    linha: &str,
    entrada: Option<impl AsyncRead + Unpin>,
    andamento: Option<&Andamento>,
    limite: usize,
) -> Result<Feito, Erro> {
    let canal = abre_canal(sessao).await?;
    canal.exec(false, linha).await.map_err(|e| Erro::SemRede(e.to_string()))?;
    let (mut leitor, escritor) = canal.split();
    // The input goes while what comes from there is read. A script that ends before it takes all of it (a full
    // disk there, a folder where the file would go) closes the channel, and russh drops what is written to a closed
    // channel and then waits for room in it forever: the end there, with what it said, ends the writing here. What
    // tar there says is what counts: a stream that came short, because a read here failed, it refuses.
    let escrita = async {
        if let Some(entrada) = entrada {
            let _ = escritor.data(entrada).await;
        }
        let _ = escritor.eof().await;
    };
    let leitura = async {
        let mut feito = Feito { saida: Vec::new(), erro: Vec::new(), codigo: None };
        while let Some(msg) = leitor.wait().await {
            if let Some(a) = andamento {
                a.anda();
            }
            match msg {
                ChannelMsg::Data { data } if feito.saida.len() < limite => feito.saida.extend_from_slice(&data),
                ChannelMsg::ExtendedData { data, .. } if feito.erro.len() < 4096 => feito.erro.extend_from_slice(&data),
                ChannelMsg::ExitStatus { exit_status } => feito.codigo = Some(exit_status),
                ChannelMsg::Close => break,
                _ => {}
            }
        }
        feito
    };
    tokio::pin!(escrita, leitura);
    let mut escrito = false;
    Ok(loop {
        tokio::select! {
            () = &mut escrita, if !escrito => escrito = true,
            lido = &mut leitura => break lido,
        }
    })
}

/// When a send last moved.
#[derive(Clone)]
pub(crate) struct Andamento(Arc<Mutex<Instant>>);

impl Andamento {
    fn novo() -> Self {
        Self(Arc::new(Mutex::new(Instant::now())))
    }

    fn anda(&self) {
        *self.0.lock().unwrap() = Instant::now();
    }

    fn parado_ha(&self) -> Duration {
        self.0.lock().unwrap().elapsed()
    }
}

/// A reader that moves `andamento` with every byte taken from it: russh takes them as the computer makes room.
struct Lido<R> {
    dentro: R,
    andamento: Andamento,
}

impl<R: AsyncRead + Unpin> AsyncRead for Lido<R> {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        let antes = buf.filled().len();
        let lido = Pin::new(&mut self.dentro).poll_read(cx, buf);
        if buf.filled().len() > antes {
            self.andamento.anda();
        }
        lido
    }
}

/// `envio`'s result, or nothing once it went `parado` without moving.
async fn vigiado<T>(envio: impl Future<Output = T>, andamento: &Andamento, parado: Duration) -> Option<T> {
    tokio::pin!(envio);
    loop {
        let falta = parado.saturating_sub(andamento.parado_ha());
        if falta.is_zero() {
            return None;
        }
        tokio::select! {
            r = &mut envio => return Some(r),
            () = tokio::time::sleep(falta) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A send that stops moving is given up; one that keeps moving, however long it takes, is not.
    #[tokio::test]
    async fn o_envio_parado_e_largado() {
        let andamento = Andamento::novo();
        let parado = tokio::time::timeout(
            Duration::from_secs(5),
            vigiado(std::future::pending::<()>(), &andamento, Duration::from_millis(200)),
        )
        .await
        .expect("o envio parado não foi largado");
        assert!(parado.is_none());

        let andamento = Andamento::novo();
        let a = andamento.clone();
        let anda = async move {
            for _ in 0..6 {
                tokio::time::sleep(Duration::from_millis(100)).await;
                a.anda();
            }
            7
        };
        assert_eq!(vigiado(anda, &andamento, Duration::from_millis(250)).await, Some(7));
    }

    #[test]
    fn o_nome_fica_simples_e_curto() {
        assert_eq!(nome_limpo("foto.jpg"), "foto.jpg");
        assert_eq!(nome_limpo("20261205-221530-Relatório final (2).pdf"), "20261205-221530-Relatório-final--2-.pdf");
        assert_eq!(nome_limpo("../../.ssh/authorized_keys"), "authorized_keys");
        assert_eq!(nome_limpo(r"C:\fotos\a b.png"), "a-b.png");
        assert_eq!(nome_limpo(".bashrc"), "bashrc");
        assert_eq!(nome_limpo("-rf"), "rf");
        assert_eq!(nome_limpo("..."), "arquivo");
        assert_eq!(nome_limpo("nome'com\"aspas$(x)`y`.txt"), "nome-com-aspas--x--y-.txt");
        let longo = format!("{}.jpeg", "é".repeat(80));
        let curto = nome_limpo(&longo);
        assert!(curto.len() <= 100 && curto.ends_with(".jpeg") && curto.starts_with('é'), "{curto}");
    }

    #[test]
    fn o_cabecalho_e_o_de_um_tar() {
        let h = cabecalho("a.txt", 5, 1_700_000_000);
        assert_eq!(&h[..6], b"a.txt\0");
        assert_eq!(&h[124..136], b"00000000005\0");
        assert_eq!(&h[257..265], b"ustar\x0000");
        let soma: u32 = h.iter().enumerate().map(|(i, &b)| if (148..156).contains(&i) { 32 } else { u32::from(b) }).sum();
        assert_eq!(std::str::from_utf8(&h[148..154]).unwrap(), format!("{soma:06o}"));
        assert_eq!(fim_do_tar(5).len(), 507 + 1024);
        assert_eq!(fim_do_tar(512).len(), 1024);
    }

    /// A file the computer will not read (as the Mac keeps Downloads from SSH), with the Keep app there not reading it
    /// either: the Mac refused it, said so, and nothing about its size.
    #[test]
    fn a_leitura_negada_diz_que_o_mac_recusou() {
        use std::os::unix::fs::PermissionsExt;
        let arquivo = std::env::temp_dir().join(format!("keep-and-negado-{}.pdf", std::process::id()));
        std::fs::write(&arquivo, b"%PDF").unwrap();
        std::fs::set_permissions(&arquivo, std::fs::Permissions::from_mode(0o000)).unwrap();
        let caminho = arquivo.to_str().unwrap();
        let feito = std::process::Command::new("sh")
            .args(["-c", &script(LE, &[caminho, &LIMITE.to_string(), "false", "o Mac"])])
            .output()
            .unwrap();
        let _ = std::fs::remove_file(&arquivo);
        let dito = String::from_utf8_lossy(&feito.stderr);
        assert_eq!(feito.status.code(), Some(5), "{dito}");
        assert!(feito.stdout.is_empty());
        assert_eq!(dito.trim(), format!("o Mac recusou a leitura de {caminho} (permissão)"));
    }

    /// The stream, unpacked by the computer's own tar, gives the file back as it was.
    #[test]
    fn o_tar_de_la_desempacota_o_arquivo() {
        let dir = std::env::temp_dir().join(format!("keep-and-tar-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dados: Vec<u8> = (0..70_000u32).map(|i| (i * 7 % 251) as u8).collect();
        let mut fluxo = cabecalho("dados.bin", dados.len() as u64, 1_700_000_000).to_vec();
        fluxo.extend_from_slice(&dados);
        fluxo.extend_from_slice(&fim_do_tar(dados.len() as u64));
        let mut tar = std::process::Command::new("tar")
            .args(["-xf", "-", "-C"])
            .arg(&dir)
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        std::io::Write::write_all(tar.stdin.as_mut().unwrap(), &fluxo).unwrap();
        drop(tar.stdin.take());
        assert!(tar.wait().unwrap().success());
        assert_eq!(std::fs::read(dir.join("dados.bin")).unwrap(), dados);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
