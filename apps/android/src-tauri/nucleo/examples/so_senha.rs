//! The tests' sshd that takes only a password (tests/so_senha), on its own, for the emulator's test
//! (tools/android-e2e.sh): what it runs gets this process's environment, which the script gives it clean.
//!
//!   so_senha --porta <porta> --chave <chave do host> --senha <senha>
#[path = "../tests/so_senha/mod.rs"]
mod so_senha;

use std::path::PathBuf;

#[tokio::main]
async fn main() {
    let (mut porta, mut chave, mut senha) = (None, None, None);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--porta" => porta = args.next().and_then(|p| p.parse::<u16>().ok()),
            "--chave" => chave = args.next().map(PathBuf::from),
            "--senha" => senha = args.next(),
            _ => {}
        }
    }
    let (Some(porta), Some(chave), Some(senha)) = (porta, chave, senha) else {
        eprintln!("uso: so_senha --porta <porta> --chave <chave do host> --senha <senha>");
        std::process::exit(2);
    };
    let ouvinte = tokio::net::TcpListener::bind(("127.0.0.1", porta)).await.expect("a porta do servidor de senha");
    so_senha::sobe(ouvinte, &chave, russh::MethodKind::Password, &senha, std::env::vars().collect());
    std::future::pending::<()>().await;
}
