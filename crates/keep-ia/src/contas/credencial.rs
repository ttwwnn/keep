//! O login do Claude Code em cada armazém.
//!
//! O Keep lê daqui, e grava só o que a renovação (`crate::renovar`) traz de
//! volta para o MESMO armazém: nunca copia um login de um armazém para
//! outro. O refresh token gira a cada renovação; duas cópias da mesma família
//! terminam com uma delas morta.
//!
//! A exceção é o armazém de cada aba (`crate::quente`): ele recebe só o
//! token de ACESSO do dono da conta, com o refresh nulo — acesso se copia à
//! vontade; refresh, nunca.
//!
//! Como o Claude Code guarda (binário 2.1.296, funções `Lw()`, `j$()` e o
//! armazém `keychain` com o `plaintext` de reserva):
//! - macOS: item genérico do Chaveiro, conta `$USER` (ou `claude-code-user`),
//!   serviço `Claude Code-credentials`, com `-<sha256(pasta)[:8]>` quando a
//!   pasta vem de `CLAUDE_SECURESTORAGE_CONFIG_DIR` (ou de `CLAUDE_CONFIG_DIR`);
//!   lido com `security find-generic-password -w`, como o próprio CLI faz —
//!   e por isso sem pedir senha: o item confia no `security`. O CLI guarda o
//!   que leu por 30 s (`j0t`) e relê depois: regravar o item troca a conta
//!   de um Claude aberto.
//! - demais sistemas (Windows): `<pasta>/.credentials.json`, a pasta sendo a
//!   mesma; o CLI relê o arquivo quando ele muda.
//! - as travas do CLI moram na mesma pasta (`Lw()`): `.oauth_refresh.lock`
//!   para renovar e `.storage-write.lock` para gravar.
//!
//! Um teste no macOS pede o arquivo com `KEEP_IA_TESTE_ARMAZEM=arquivo`, para
//! o caminho do Windows rodar aqui também.

use std::path::Path;

use serde_json::Value;
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;

/// O que um armazém tem.
#[derive(Debug, Clone)]
pub enum Lido {
    Ok(Value),
    Ausente,
    /// Chaveiro trancado, pedido de senha na tela, JSON quebrado: nunca é o
    /// mesmo que ausente.
    Ilegivel(String),
}

/// As partes do login que interessam ao Keep.
#[derive(Debug, Clone, Default)]
pub struct Oauth {
    pub acesso: Option<String>,
    pub refresh: Option<String>,
    /// Unix ms.
    pub expira_em: Option<u64>,
    pub nivel: Option<String>,
    pub assinatura: Option<String>,
}

impl Oauth {
    pub fn de(valor: &Value) -> Option<Oauth> {
        let o = valor.get("claudeAiOauth")?.as_object()?;
        let texto = |k: &str| o.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
        Some(Oauth {
            acesso: texto("accessToken"),
            refresh: texto("refreshToken"),
            expira_em: o.get("expiresAt").and_then(Value::as_u64),
            nivel: texto("rateLimitTier"),
            assinatura: texto("subscriptionType"),
        })
    }

    /// O CLI zera o login quando o servidor recusa a renovação: sem refresh
    /// não há como voltar sem um login novo.
    pub fn recusado(&self) -> bool {
        self.refresh.is_none()
    }
}

/// O nome do serviço do Chaveiro de uma pasta, exatamente como o CLI calcula.
pub fn servico_de(pasta: &str) -> String {
    let normal: String = pasta.nfc().collect();
    let hash = Sha256::digest(normal.as_bytes());
    let hex: String = hash.iter().take(4).map(|b| format!("{b:02x}")).collect();
    format!("Claude Code-credentials-{hex}")
}

pub const SERVICO_GLOBAL: &str = "Claude Code-credentials";

/// A conta do item no Chaveiro: `$USER`, se só tiver caracteres comuns.
pub fn conta_do_item() -> String {
    let usuario = std::env::var("USER").unwrap_or_default();
    if !usuario.is_empty() && usuario.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)) {
        usuario
    } else {
        "claude-code-user".into()
    }
}

fn decodifica(texto: &str) -> Lido {
    let s = texto.trim();
    if s.is_empty() {
        return Lido::Ilegivel("vazio".into());
    }
    // `-w` devolve HEX quando o valor tem algo que não imprime.
    let s = if !s.starts_with('{') && s.len() % 2 == 0 && s.chars().all(|c| c.is_ascii_hexdigit()) {
        let bytes: Option<Vec<u8>> =
            (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect();
        match bytes.and_then(|b| String::from_utf8(b).ok()) {
            Some(t) => t,
            None => return Lido::Ilegivel("hex fora do UTF-8".into()),
        }
    } else {
        s.to_string()
    };
    match serde_json::from_str::<Value>(&s) {
        Ok(v) if v.is_object() => Lido::Ok(v),
        _ => Lido::Ilegivel(format!("JSON quebrado ({} bytes)", s.len())),
    }
}

/// O `security` a chamar: o de verdade, ou o de mentira dos testes
/// (`KEEP_IA_SECURITY`). Numa casa de teste (`KEEP_IA_HOME`) sem o `security`
/// de mentira, nenhum: o Chaveiro de verdade não tem item de casa falsa
/// nenhuma, e um teste esquecido ali leria (e gravaria) as contas da pessoa.
pub(crate) fn security() -> Result<String, String> {
    match std::env::var("KEEP_IA_SECURITY") {
        Ok(s) if !s.is_empty() => Ok(s),
        _ if std::env::var_os("KEEP_IA_HOME").is_some() => {
            Err("casa de teste sem o Chaveiro de teste (KEEP_IA_SECURITY): o de verdade fica de fora".into())
        }
        _ => Ok("/usr/bin/security".into()),
    }
}

/// Como está o Chaveiro, pelo Security.framework, que responde sem abrir janela.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chaveiro {
    Aberto,
    Trancado,
    /// O `securityd` não respondeu (fora do ar, reiniciando).
    SemResposta,
}

/// O Chaveiro da pessoa: o padrão (onde o `add-generic-password` grava) e o de login (onde moram os itens que o `find`
/// acha), que costumam ser o mesmo. Com `KEEP_IA_TESTE_CHAVEIRO_TRAVA`, o descartável de um teste no lugar deles. Fora
/// do macOS, e com o `security` de mentira dos testes (`KEEP_IA_SECURITY`), aberto. O `securityd` que não responde em
/// 3 s (preso, reiniciando) é `SemResposta`: a pergunta fica para trás, e quem perguntou segue.
#[cfg(target_os = "macos")]
pub fn estado_do_chaveiro() -> Chaveiro {
    let teste = std::env::var_os("KEEP_IA_TESTE_CHAVEIRO_TRAVA").filter(|s| !s.is_empty()).map(std::path::PathBuf::from);
    if teste.is_none() && std::env::var("KEEP_IA_SECURITY").is_ok_and(|s| !s.is_empty()) {
        return Chaveiro::Aberto;
    }
    let login = crate::caminhos::casa().join("Library/Keychains/login.keychain-db");
    let (manda, recebe) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let estados = match &teste {
            Some(kc) => vec![trava::estado(Some(kc))],
            None if login.is_file() => vec![trava::estado(None), trava::estado(Some(&login))],
            None => vec![trava::estado(None)],
        };
        let pior = [Chaveiro::Trancado, Chaveiro::SemResposta].into_iter().find(|e| estados.contains(e));
        let _ = manda.send(pior.unwrap_or(Chaveiro::Aberto));
    });
    recebe.recv_timeout(std::time::Duration::from_secs(3)).unwrap_or(Chaveiro::SemResposta)
}

/// Fora do macOS não há Chaveiro a trancar.
#[cfg(not(target_os = "macos"))]
pub fn estado_do_chaveiro() -> Chaveiro {
    Chaveiro::Aberto
}

/// Por que não chamar o `security` agora, ou `None` para seguir.
///
/// Com o Chaveiro trancado, cada chamada do `security` abre um pedido de senha: com a tela travada eles ficam órfãos
/// na tela, e com a pessoa ali chegam em série, um a cada chamada (o `securityd` que reinicia sob falta de memória
/// volta com o Chaveiro de login trancado). Sem resposta do `securityd`, o `security` esperaria até o prazo e
/// morreria no meio do pedido, o que deixa o `securityd` com o pedido de um cliente que já não existe. O Keep só olha
/// o estado do Chaveiro, nunca o destranca, e espera: a próxima rodada olha de novo.
pub fn chaveiro_trancado() -> Option<String> {
    match estado_do_chaveiro() {
        Chaveiro::Aberto => None,
        Chaveiro::Trancado => Some(TRANCADO.into()),
        Chaveiro::SemResposta => Some(SEM_RESPOSTA.into()),
    }
}

const TRANCADO: &str = "o Chaveiro está trancado: espero destravar, sem abrir pedido de senha";
const SEM_RESPOSTA: &str = "o Chaveiro não responde (o securityd fora do ar): espero, sem chamar o security";

/// Se o login não se leu só por causa do Chaveiro (`chaveiro_trancado`), e não por ele mesmo.
pub fn so_o_chaveiro(por: &str) -> bool {
    por == TRANCADO || por == SEM_RESPOSTA
}

/// O que a pessoa lê na conta cujo login só o Chaveiro esconde, em palavras simples (pedido de 11/12/2026: "não tem
/// o Chaveiro aqui e não está claro como usá-lo"). O Keep nunca pede nem digita a senha dele: só diz o que fazer.
pub const AVISO_TRANCADO: &str = "O cofre de senhas do Mac (Chaveiro) está trancado, então o Keep não consegue ler o \
    login desta conta. Destranque o Mac na tela dele (senha de entrada) e toque em Tentar de novo.";
pub const AVISO_SEM_RESPOSTA: &str = "O cofre de senhas do Mac (Chaveiro) não está respondendo, então o Keep não \
    consegue ler o login desta conta agora. Toque em Tentar de novo daqui a pouco.";

/// O aviso da conta para um login ilegível só por causa do Chaveiro (`so_o_chaveiro`).
pub fn aviso_do_chaveiro(por: &str) -> Option<&'static str> {
    match por {
        TRANCADO => Some(AVISO_TRANCADO),
        SEM_RESPOSTA => Some(AVISO_SEM_RESPOSTA),
        _ => None,
    }
}

/// Se o aviso é um dos do Chaveiro (`aviso_do_chaveiro`).
pub fn e_aviso_do_chaveiro(aviso: &str) -> bool {
    aviso == AVISO_TRANCADO || aviso == AVISO_SEM_RESPOSTA
}

/// Por que não trocar agora a conta de uma aba por causa do Chaveiro: trancado, ou sem resposta (o `securityd` fora do
/// ar). O login que não se lê não é conta que acabou: a aba fica na conta dela e a rodada seguinte olha de novo.
pub fn chaveiro_indisponivel() -> Option<String> {
    match estado_do_chaveiro() {
        Chaveiro::Aberto => None,
        Chaveiro::Trancado => Some("o Chaveiro está trancado".into()),
        Chaveiro::SemResposta => Some("o Chaveiro não responde (o securityd fora do ar)".into()),
    }
}

/// O Chaveiro pelo Security.framework, que responde sem abrir janela.
#[cfg(target_os = "macos")]
pub(crate) mod trava {
    use std::ffi::{c_char, c_void, CString};
    use std::path::Path;

    use super::Chaveiro;

    #[link(name = "Security", kind = "framework")]
    unsafe extern "C" {
        fn SecKeychainCopyDefault(keychain: *mut *mut c_void) -> i32;
        fn SecKeychainOpen(path: *const c_char, keychain: *mut *mut c_void) -> i32;
        fn SecKeychainGetStatus(keychain: *mut c_void, status: *mut u32) -> i32;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(cf: *const c_void);
    }

    /// `kSecUnlockStateStatus`.
    const DESTRANCADO: u32 = 1;
    /// `errSecNoDefaultKeychain`: ninguém configurou um padrão; não há o que esperar.
    const SEM_PADRAO: i32 = -25307;

    /// O estado do Chaveiro padrão, ou o do caminho, só pelo `SecKeychainGetStatus`. Um erro do framework (o
    /// `securityd` fora do ar) é `SemResposta`.
    pub fn estado(caminho: Option<&Path>) -> Chaveiro {
        let mut kc: *mut c_void = std::ptr::null_mut();
        let aberto_ok = match caminho {
            None => unsafe { SecKeychainCopyDefault(&mut kc) },
            Some(p) => match CString::new(p.to_string_lossy().as_bytes()) {
                Ok(c) => unsafe { SecKeychainOpen(c.as_ptr(), &mut kc) },
                Err(_) => return Chaveiro::Aberto,
            },
        };
        if aberto_ok == SEM_PADRAO {
            return Chaveiro::Aberto;
        }
        if aberto_ok != 0 || kc.is_null() {
            return Chaveiro::SemResposta;
        }
        let mut st: u32 = 0;
        let lido = unsafe { SecKeychainGetStatus(kc, &mut st) } == 0;
        unsafe { CFRelease(kc) };
        match (lido, st & DESTRANCADO != 0) {
            (false, _) => Chaveiro::SemResposta,
            (true, true) => Chaveiro::Aberto,
            (true, false) => Chaveiro::Trancado,
        }
    }
}

/// Lê um item do Chaveiro com o `security` (ou `KEEP_IA_SECURITY`, nos testes).
#[cfg(target_os = "macos")]
fn chaveiro(servico: &str) -> Lido {
    let security = match security() {
        Ok(s) => s,
        Err(_) => return Lido::Ausente,
    };
    if let Some(por) = chaveiro_trancado() {
        return Lido::Ilegivel(por);
    }
    let mut filho = match std::process::Command::new(&security)
        .args(["find-generic-password", "-a", &conta_do_item(), "-w", "-s", servico])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
    {
        Ok(f) => f,
        Err(e) => return Lido::Ilegivel(format!("security: {e}")),
    };
    // O mesmo prazo que o CLI dá ao `security`: um pedido de senha na tela
    // não pode prender quem pergunta.
    let fim = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        match filho.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() < fim => {
                std::thread::sleep(std::time::Duration::from_millis(20))
            }
            _ => {
                let _ = filho.kill();
                let _ = filho.wait();
                return Lido::Ilegivel("o security não respondeu (pedido de senha na tela?)".into());
            }
        }
    }
    let saida = match filho.wait_with_output() {
        Ok(s) => s,
        Err(e) => return Lido::Ilegivel(format!("security: {e}")),
    };
    // 44 = errSecItemNotFound.
    match saida.status.code() {
        Some(0) => decodifica(&String::from_utf8_lossy(&saida.stdout)),
        Some(44) => Lido::Ausente,
        codigo => Lido::Ilegivel(format!("security saiu {codigo:?}")),
    }
}

fn arquivo(pasta: &Path) -> Lido {
    arquivo_em(&pasta.join(".credentials.json"))
}

fn arquivo_em(arq: &Path) -> Lido {
    match std::fs::read_to_string(arq) {
        Ok(texto) => decodifica(&texto),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Lido::Ausente,
        Err(e) => Lido::Ilegivel(e.to_string()),
    }
}

/// Onde um login está guardado, para ler e regravar no mesmo lugar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Local {
    /// Um item do Chaveiro (macOS), pelo serviço.
    Chaveiro(String),
    /// Um `.credentials.json`.
    Arquivo(std::path::PathBuf),
}

/// Se os logins moram no Chaveiro (macOS) ou em arquivo (os demais, e um
/// teste do macOS que pede o caminho do Windows).
pub fn usa_chaveiro() -> bool {
    cfg!(target_os = "macos") && std::env::var("KEEP_IA_TESTE_ARMAZEM").as_deref() != Ok("arquivo")
}

/// Onde está o login global agora: no macOS, o Chaveiro, ou o arquivo quando
/// o Chaveiro não tem o item e o arquivo existe (é a cópia que o CLI lê).
pub fn local_global() -> Local {
    let arq = crate::caminhos::claude().join(".credentials.json");
    #[cfg(target_os = "macos")]
    if usa_chaveiro() {
        if matches!(chaveiro(SERVICO_GLOBAL), Lido::Ausente) && arq.is_file() {
            return Local::Arquivo(arq);
        }
        return Local::Chaveiro(SERVICO_GLOBAL.into());
    }
    Local::Arquivo(arq)
}

/// Onde está o login de uma pasta (`CLAUDE_SECURESTORAGE_CONFIG_DIR`): uma
/// pasta fixa, ou o armazém de uma aba.
pub fn local_fixa(pasta: &Path) -> Local {
    if usa_chaveiro() {
        Local::Chaveiro(servico_de(&pasta.to_string_lossy()))
    } else {
        Local::Arquivo(pasta.join(".credentials.json"))
    }
}

/// Apaga o login de um local (o armazém de uma aba que acabou). Já ausente
/// conta como apagado.
pub fn apagar(local: &Local) -> Result<(), String> {
    match local {
        Local::Chaveiro(servico) => {
            let security = security()?;
            if let Some(por) = chaveiro_trancado() {
                return Err(por);
            }
            let st = std::process::Command::new(security)
                .args(["delete-generic-password", "-a", &conta_do_item(), "-s", servico])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .map_err(|e| format!("security: {e}"))?;
            // 44 = errSecItemNotFound.
            match st.code() {
                Some(0 | 44) => Ok(()),
                c => Err(format!("security saiu {c:?}")),
            }
        }
        Local::Arquivo(arq) => match std::fs::remove_file(arq) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        },
    }
}

/// Lê o login de um local.
pub fn ler(local: &Local) -> Lido {
    match local {
        #[cfg(target_os = "macos")]
        Local::Chaveiro(servico) => chaveiro(servico),
        #[cfg(not(target_os = "macos"))]
        Local::Chaveiro(_) => Lido::Ausente,
        Local::Arquivo(arq) => arquivo_em(arq),
    }
}

/// Grava o JSON inteiro de um login no local, compacto e sem quebra de linha
/// (com "\n" no valor, o `find-generic-password -w` devolve hex e o CLI diz
/// "Not logged in"), e confere lendo de volta.
pub fn gravar(local: &Local, valor: &Value) -> Result<(), String> {
    let texto = serde_json::to_string(valor).map_err(|e| e.to_string())?;
    match local {
        Local::Chaveiro(servico) => grava_chaveiro(servico, &texto)?,
        Local::Arquivo(arq) => grava_arquivo(arq, &texto)?,
    }
    match ler(local) {
        Lido::Ok(v) if &v == valor => Ok(()),
        Lido::Ok(_) => Err("o login lido de volta não é o gravado".into()),
        Lido::Ausente => Err("o login sumiu depois de gravado".into()),
        Lido::Ilegivel(por) => Err(format!("o login gravado não se lê ({por})")),
    }
}

/// Grava um item do Chaveiro como o CLI grava: a linha
/// `add-generic-password -U … -X <hex>` pela entrada padrão do `security -i`
/// (o token não aparece no `ps`); linha longa demais para o modo interativo
/// vai por argv, como no CLI.
pub(crate) fn grava_chaveiro(servico: &str, texto: &str) -> Result<(), String> {
    use std::io::Write as _;
    const LIMITE_LINHA_INTERATIVA: usize = 4032;
    let security = security()?;
    if let Some(por) = chaveiro_trancado() {
        return Err(por);
    }
    let hex: String = texto.bytes().map(|b| format!("{b:02x}")).collect();
    let conta = conta_do_item();
    let linha = format!("add-generic-password -U -a \"{conta}\" -s \"{servico}\" -X \"{hex}\"\n");
    let mut cmd = std::process::Command::new(&security);
    let interativo = linha.len() <= LIMITE_LINHA_INTERATIVA;
    if interativo {
        cmd.arg("-i");
    } else {
        cmd.args(["add-generic-password", "-U", "-a", &conta, "-s", servico, "-X", &hex]);
    }
    let mut filho = cmd
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("security: {e}"))?;
    if let Some(mut entrada) = filho.stdin.take() {
        if interativo {
            let _ = entrada.write_all(linha.as_bytes());
        }
    }
    let fim = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        match filho.try_wait() {
            Ok(Some(st)) if st.success() => return Ok(()),
            Ok(Some(st)) => return Err(format!("security saiu {:?}", st.code())),
            Ok(None) if std::time::Instant::now() < fim => std::thread::sleep(std::time::Duration::from_millis(20)),
            _ => {
                let _ = filho.kill();
                let _ = filho.wait();
                return Err("o security não respondeu (pedido de senha na tela?)".into());
            }
        }
    }
}

/// Grava um `.credentials.json` de uma vez (arquivo ao lado e troca), só
/// para o dono ler.
fn grava_arquivo(arq: &Path, texto: &str) -> Result<(), String> {
    crate::caminhos::grava_privado(arq, texto.as_bytes()).map_err(|e| e.to_string())
}

/// O login global: o que uma aba usa sem variável nenhuma.
pub fn global() -> Lido {
    #[cfg(target_os = "macos")]
    if usa_chaveiro() {
        // Um `.credentials.json` no macOS vira a cópia que o CLI lê quando o
        // Chaveiro está vazio; o Chaveiro vem primeiro.
        return match chaveiro(SERVICO_GLOBAL) {
            Lido::Ausente => arquivo(&crate::caminhos::claude()),
            outro => outro,
        };
    }
    arquivo(&crate::caminhos::claude())
}

/// O login de uma pasta: o que uma aba usa com
/// `CLAUDE_SECURESTORAGE_CONFIG_DIR=<pasta>`.
pub fn fixa(pasta: &Path) -> Lido {
    ler(&local_fixa(pasta))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_servico_de_uma_pasta_e_o_do_cli() {
        // sha256("/Users/ana/.claude/contas/fixas/aaaa1111")[:8], o item
        // que o kit e o CLI usam para a aba fixa dessa conta.
        let s = servico_de("/Users/ana/.claude/contas/fixas/aaaa1111");
        assert!(s.starts_with("Claude Code-credentials-"));
        assert_eq!(s.len(), "Claude Code-credentials-".len() + 8);
        // NFC: a mesma pasta escrita decomposta dá o mesmo item.
        assert_eq!(servico_de("/x/João"), servico_de("/x/Joa\u{0303}o"));
    }

    #[test]
    fn json_e_hex_decodificam_e_lixo_nao() {
        assert!(matches!(decodifica(r#"{"claudeAiOauth":{}}"#), Lido::Ok(_)));
        let hex: String = r#"{"a":1}"#.bytes().map(|b| format!("{b:02x}")).collect();
        assert!(matches!(decodifica(&hex), Lido::Ok(_)));
        assert!(matches!(decodifica("{quebrado"), Lido::Ilegivel(_)));
        assert!(matches!(decodifica(""), Lido::Ilegivel(_)));
    }

    /// Num Chaveiro descartável (criado com HOME de mentira, que não mexe na
    /// lista de busca da pessoa): trancado, a trava diz que não, e a guarda
    /// que o Keep consulta antes do `security` e antes de trocar a conta de uma
    /// aba também (com a tela destravada ou não); destrancado com
    /// a senha, diz que sim. Nada abre janela, e a trava não tenta destrancar.
    /// Um caminho que o framework não abre é `SemResposta`, nunca aberto.
    /// Fica de fora do CI (`--ignored` para rodar à mão).
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore]
    fn a_trava_ve_o_chaveiro_trancado_sem_abrir_janela() {
        let casa = std::env::temp_dir().join(format!("keep-trava-{}", std::process::id()));
        std::fs::create_dir_all(&casa).unwrap();
        let kc = casa.join("teste.keychain-db");
        let sec = |args: &[&str]| {
            std::process::Command::new("/usr/bin/security")
                .env("HOME", &casa)
                .args(args)
                .stdin(std::process::Stdio::null())
                .status()
                .unwrap()
                .success()
        };
        let caminho = kc.to_str().unwrap();
        assert!(sec(&["create-keychain", "-p", "kit", caminho]));
        assert!(sec(&["lock-keychain", caminho]));
        let trancado = trava::estado(Some(&kc));
        // A guarda de verdade, apontada para o descartável (sem o `security` de mentira, que a desligaria).
        // SAFETY: rodado à mão e sozinho (`--ignored --exact`).
        unsafe { std::env::set_var("KEEP_IA_TESTE_CHAVEIRO_TRAVA", &kc) };
        let guarda_trancado = (chaveiro_trancado(), chaveiro_indisponivel());
        assert!(sec(&["unlock-keychain", "-p", "kit", caminho]));
        let destrancado = trava::estado(Some(&kc));
        let guarda_destrancado = (chaveiro_trancado(), chaveiro_indisponivel());
        sec(&["delete-keychain", caminho]);
        let _ = std::fs::remove_dir_all(&casa);
        let sumido = trava::estado(Some(&casa.join("nao-existe.keychain-db")));
        // Sem resposta (aqui, um Chaveiro que o framework não lê): nem o `security` roda, nem a aba troca de conta.
        unsafe { std::env::set_var("KEEP_IA_TESTE_CHAVEIRO_TRAVA", casa.join("nao-existe.keychain-db")) };
        let guarda_sem_resposta = (chaveiro_trancado(), chaveiro_indisponivel());
        assert!(guarda_sem_resposta.0.as_ref().is_some_and(|p| p.contains("não responde")), "{guarda_sem_resposta:?}");
        assert!(guarda_sem_resposta.1.as_ref().is_some_and(|p| p.contains("não responde")), "{guarda_sem_resposta:?}");
        unsafe { std::env::remove_var("KEEP_IA_TESTE_CHAVEIRO_TRAVA") };
        assert_eq!(trancado, Chaveiro::Trancado, "trancado, a trava tem de dizer que não");
        assert!(guarda_trancado.0.as_ref().is_some_and(|p| p.contains("trancado")), "{guarda_trancado:?}");
        assert!(guarda_trancado.1.as_ref().is_some_and(|p| p.contains("trancado")), "{guarda_trancado:?}");
        assert_eq!(destrancado, Chaveiro::Aberto, "destrancado, a trava tem de deixar seguir");
        assert_eq!(guarda_destrancado, (None, None));
        assert_ne!(sumido, Chaveiro::Aberto, "o que o framework não lê não é Chaveiro aberto");
    }

    #[test]
    fn o_login_recusado_e_o_sem_refresh() {
        let v: Value = serde_json::from_str(
            r#"{"claudeAiOauth":{"accessToken":"a","refreshToken":"","expiresAt":1,"rateLimitTier":"default_claude_max_20x"}}"#,
        )
        .unwrap();
        let o = Oauth::de(&v).unwrap();
        assert!(o.recusado());
        assert_eq!(o.expira_em, Some(1));
        assert_eq!(o.nivel.as_deref(), Some("default_claude_max_20x"));
    }
}
