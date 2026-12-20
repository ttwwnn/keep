//! `keep ia assistente`: o pedido que a pessoa fez ao assistente do celular (o botão do assistente do Android ou o do
//! fone, docs/android.md, "Assistente do celular"), levado ao comando que ela pôs em `~/.config/keep/assistente`.
//!
//! O pedido vem pela entrada padrão e vai à entrada do comando. O que o comando escreve, uma resposta por linha
//! (`{"texto": "...", "voz": true|false}`), sai daqui na hora em que chega, até ele acabar ou passar de 5 minutos: o
//! celular fala as de `voz: true` assim que as lê. Linha que não é uma resposta fica de fora; o erro padrão do comando
//! passa como está.
//!
//! A configuração é um arquivo de texto: a primeira linha que não está vazia nem começa com `#` é o comando, rodado
//! pelo `/bin/sh -c` (no Windows, `cmd /C`), com `~/.local/bin`, `/opt/homebrew/bin` e `/usr/local/bin` no PATH.
//!
//! Saída 0: o comando acabou bem. 1: o comando falhou (o código dele vai no erro padrão). 2: uso errado ou pedido
//! vazio. 3: sem configuração. 4: passou do prazo (o comando é encerrado).

use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use serde_json::{Value, json};

use crate::caminhos;

/// Quanto o comando pode levar.
pub const PRAZO: Duration = Duration::from_secs(5 * 60);
/// A saída de quando não há comando configurado: o celular tenta o próximo computador pareado.
pub const SEM_CONFIGURACAO: i32 = 3;
/// A saída de quando o comando passou do prazo.
pub const PASSOU_DO_PRAZO: i32 = 4;
/// O maior pedido aceito: uma fala, não um documento.
const PEDIDO_MAX: u64 = 64 << 10;
/// Acabado o comando, quanto se espera pelo resto do que ele escreveu, se um filho dele segura a saída aberta.
const SOBRA: Duration = Duration::from_secs(2);

/// `~/.config/keep/assistente`.
pub fn arquivo() -> PathBuf {
    caminhos::casa().join(".config/keep/assistente")
}

/// O comando do arquivo: a primeira linha que não está vazia nem é um comentário.
pub fn comando_de(texto: &str) -> Option<&str> {
    texto.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#'))
}

/// Uma linha do comando como ela vai ao celular: um objeto com `texto` não vazio, `voz` (falso quando falta) e, quando
/// veio, `audio`: a resposta já falada, em base64, que o celular toca no lugar da voz dele (um `audio` que não é base64
/// fica de fora); outra coisa, nada.
pub fn resposta(linha: &str) -> Option<String> {
    let v: Value = serde_json::from_str(linha.trim()).ok()?;
    let texto = v.get("texto")?.as_str()?.trim();
    if texto.is_empty() {
        return None;
    }
    let voz = v.get("voz").and_then(Value::as_bool).unwrap_or(false);
    let mut r = json!({ "texto": texto, "voz": voz });
    if let Some(a) = v.get("audio").and_then(Value::as_str).filter(|a| B64.decode(a).is_ok_and(|b| !b.is_empty())) {
        r["audio"] = a.into();
    }
    Some(r.to_string())
}

/// `keep ia assistente`, o pedido pela entrada padrão.
pub fn cli(args: &[String]) -> i32 {
    if !args.is_empty() {
        eprintln!("uso: keep ia assistente (o pedido pela entrada padrão)");
        return 2;
    }
    let mut pedido = String::new();
    if std::io::stdin().take(PEDIDO_MAX).read_to_string(&mut pedido).is_err() || pedido.trim().is_empty() {
        eprintln!("keep: o pedido ao assistente vem pela entrada padrão, e veio vazio");
        return 2;
    }
    let caminho = arquivo();
    let Some(linha) = std::fs::read_to_string(&caminho).ok().as_deref().and_then(comando_de).map(str::to_owned) else {
        eprintln!("keep: o assistente não está configurado: ponha o comando em {}", caminho.display());
        return SEM_CONFIGURACAO;
    };
    let mut filho = match comando(&linha).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn() {
        Ok(f) => f,
        Err(e) => {
            eprintln!("keep: o comando do assistente não abriu ({e}): {linha}");
            return 1;
        }
    };
    // A entrada à parte: um comando que só a lê depois de escrever não trava esta leitura.
    if let Some(mut entrada) = filho.stdin.take() {
        let pedido = pedido.trim().to_string();
        std::thread::spawn(move || {
            let _ = entrada.write_all(pedido.as_bytes());
            let _ = entrada.write_all(b"\n");
        });
    }
    let (manda, recebe) = mpsc::channel::<String>();
    if let Some(saida) = filho.stdout.take() {
        std::thread::spawn(move || {
            for linha in BufReader::new(saida).lines() {
                let Ok(linha) = linha else { break };
                if manda.send(linha).is_err() {
                    break;
                }
            }
        });
    }
    let fim = Instant::now() + PRAZO;
    let mut acabou_em: Option<Instant> = None;
    let mut saida = std::io::stdout().lock();
    loop {
        let agora = Instant::now();
        if agora >= fim {
            encerra(&mut filho);
            eprintln!("keep: o comando do assistente passou de {} minutos e foi encerrado", PRAZO.as_secs() / 60);
            return PASSOU_DO_PRAZO;
        }
        match recebe.recv_timeout((fim - agora).min(Duration::from_millis(250))) {
            Ok(linha) => {
                if let Some(r) = resposta(&linha) {
                    // O celular que caiu não para o comando: ele acaba o que começou (e já respondeu por outro meio).
                    let _ = writeln!(saida, "{r}").and_then(|()| saida.flush());
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {
                if acabou_em.is_none() && filho.try_wait().ok().flatten().is_some() {
                    acabou_em = Some(Instant::now());
                }
                if acabou_em.is_some_and(|t| t.elapsed() >= SOBRA) {
                    break;
                }
            }
        }
    }
    // A command that closed its output and goes on still has only its time.
    let acabou = loop {
        match filho.try_wait() {
            Ok(None) if Instant::now() < fim => std::thread::sleep(Duration::from_millis(100)),
            Ok(None) => {
                encerra(&mut filho);
                eprintln!("keep: o comando do assistente passou de {} minutos e foi encerrado", PRAZO.as_secs() / 60);
                return PASSOU_DO_PRAZO;
            }
            Ok(Some(s)) => break Ok(s),
            Err(e) => break Err(e),
        }
    };
    match acabou {
        Ok(s) if s.success() => 0,
        Ok(s) => {
            match s.code() {
                Some(c) => eprintln!("keep: o comando do assistente saiu com o código {c}"),
                None => eprintln!("keep: o comando do assistente foi encerrado por um sinal"),
            }
            1
        }
        Err(e) => {
            eprintln!("keep: o comando do assistente não deu o código de saída ({e})");
            1
        }
    }
}

/// A linha configurada, no shell do sistema, num grupo de processos próprio (o prazo encerra o grupo inteiro).
fn comando(linha: &str) -> Command {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let mut c = Command::new("/bin/sh");
        c.arg("-c").arg(linha).process_group(0);
        // Pelo SSH do celular o PATH é o mínimo do sistema: os programas da pessoa ficam nestas pastas.
        let casa = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        let mut pastas = vec![casa.join(".local/bin"), PathBuf::from("/opt/homebrew/bin"), PathBuf::from("/usr/local/bin")];
        pastas.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()));
        if let Ok(path) = std::env::join_paths(pastas) {
            c.env("PATH", path);
        }
        c
    }
    #[cfg(windows)]
    {
        let mut c = Command::new("cmd");
        c.arg("/C").arg(linha);
        c
    }
}

/// O comando e os filhos dele: um pedido para acabar, e 2 s depois, à força.
fn encerra(filho: &mut Child) {
    #[cfg(unix)]
    {
        let grupo = filho.id() as libc::pid_t;
        unsafe { libc::killpg(grupo, libc::SIGTERM) };
        let fim = Instant::now() + Duration::from_secs(2);
        while Instant::now() < fim && filho.try_wait().ok().flatten().is_none() {
            std::thread::sleep(Duration::from_millis(100));
        }
        unsafe { libc::killpg(grupo, libc::SIGKILL) };
    }
    let _ = filho.kill();
    let _ = filho.wait();
}
