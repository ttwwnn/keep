//! O daemon do Keep, do jeito que a IA precisa dele: a lista com os
//! processos de cada aba, a tela de uma aba, digitar numa aba e abrir uma
//! aba nova. O socket é o de `KEEP_SOCKET` (o app passa o dele), senão o
//! padrão.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use keep_proto::net::Stream;
use keep_proto::{ClientMsg, DaemonInfo, ServerMsg, TabInfo};

/// Uma aba e o workspace dela.
#[derive(Clone, Debug)]
pub struct Aba {
    pub ws: String,
    pub info: TabInfo,
}

/// A lista que o daemon deu, e de que daemon ela é.
#[derive(Clone, Debug)]
pub struct Retrato {
    pub daemon: DaemonInfo,
    pub abas: Vec<Aba>,
    /// O daemon disse os processos de cada aba (`List3`). Sem isso, nada que
    /// mexa numa aba é feito: a conta e a conversa saem desses processos.
    pub exato: bool,
}

impl Retrato {
    pub fn aba(&self, ws: &str, tab: u32) -> Option<&Aba> {
        self.abas.iter().find(|a| a.ws == ws && a.info.id == tab && !a.info.finished)
    }

    /// A aba cujo shell é este processo ou o ancestral mais próximo dele que é shell de uma aba.
    pub fn aba_do_processo(&self, pid: u32) -> Option<&Aba> {
        let mut p = pid;
        for _ in 0..128 {
            if let Some(a) = self.abas.iter().find(|a| a.info.shell_pid == p && !a.info.finished) {
                return Some(a);
            }
            p = crate::processos::pai(p).filter(|&x| x != 0 && x != p)?;
        }
        None
    }

    /// A aba de que `tab` é painel, subindo pelos painéis; a própria, se é solta.
    pub fn raiz(&self, ws: &str, tab: u32) -> u32 {
        let mut atual = tab;
        for _ in 0..32 {
            match self.aba(ws, atual).map(|a| a.info.split_of) {
                Some(mae) if mae != 0 => atual = mae,
                _ => break,
            }
        }
        atual
    }
}

pub fn socket() -> PathBuf {
    keep_proto::socket_path()
}

fn conecta() -> Result<Stream, String> {
    keep_proto::net::connect(&socket()).map_err(|e| format!("o Keep não respondeu ({e})"))
}

fn pergunta(msg: ClientMsg) -> Result<ServerMsg, String> {
    let mut s = conecta()?;
    msg.write(&mut s).map_err(|e| e.to_string())?;
    match ServerMsg::read(&mut s) {
        Ok(Some(ServerMsg::Error(e))) => Err(e),
        Ok(Some(r)) => {
            if matches!(r, ServerMsg::Ok | ServerMsg::TabCreated { .. } | ServerMsg::ClosedEnded(1..)) {
                keep_proto::registro::pedido(&socket(), &msg);
            }
            Ok(r)
        }
        Ok(None) => Err("o Keep fechou sem responder".into()),
        Err(e) => Err(e.to_string()),
    }
}

/// A lista, com os processos de cada aba quando o daemon sabe dizê-los.
pub fn listar() -> Result<Retrato, String> {
    listar_em(&socket(), None)
}

/// `listar` num daemon dado, esperando cada resposta no máximo `espera`.
///
/// O daemon antigo (sem `List3`) não diz quem é: o pid vem do outro lado da
/// conexão, e o início, do processo — é por ele que `vinculo` acha os shells
/// das abas.
pub fn listar_em(endereco: &Path, espera: Option<Duration>) -> Result<Retrato, String> {
    // A quinta primeiro, com o painel flutuante de cada aba (o retrato da restauração o guarda); o keepd de antes
    // dela fecha a conexão, e a terceira responde.
    if let Ok((ServerMsg::Workspaces5(daemon, lista), _)) = pergunta_em(endereco, ClientMsg::List5, espera) {
        return Ok(Retrato { daemon, abas: achata(lista), exato: true });
    }
    match pergunta_em(endereco, ClientMsg::List3, espera) {
        Ok((ServerMsg::Workspaces3(daemon, lista), _)) => Ok(Retrato { daemon, abas: achata(lista), exato: true }),
        Ok(_) => Err("resposta inesperada do Keep".into()),
        Err(_) => match pergunta_em(endereco, ClientMsg::List2, espera) {
            Ok((ServerMsg::Workspaces2(lista) | ServerMsg::Workspaces(lista), pid)) => {
                let daemon = pid
                    .map(|pid| DaemonInfo {
                        pid,
                        started_ms: crate::processos::um(pid).map(|p| p.inicio_ms).unwrap_or(0),
                    })
                    .unwrap_or_default();
                Ok(Retrato { daemon, abas: achata(lista), exato: false })
            }
            Ok(_) => Err("resposta inesperada do Keep".into()),
            Err(e) => Err(e),
        },
    }
}

/// Uma pergunta numa conexão própria; com a resposta, quem respondeu.
fn pergunta_em(endereco: &Path, msg: ClientMsg, espera: Option<Duration>) -> Result<(ServerMsg, Option<u32>), String> {
    let mut s = keep_proto::net::connect(endereco.as_ref()).map_err(|e| format!("o Keep não respondeu ({e})"))?;
    s.set_read_timeout(espera).map_err(|e| e.to_string())?;
    msg.write(&mut s).map_err(|e| e.to_string())?;
    let pid = pid_do_servidor(&s);
    match ServerMsg::read(&mut s) {
        Ok(Some(ServerMsg::Error(e))) => Err(e),
        Ok(Some(r)) => Ok((r, pid)),
        Ok(None) => Err("o Keep fechou sem responder".into()),
        Err(e) => Err(e.to_string()),
    }
}

/// O processo do outro lado da conexão.
#[cfg(target_os = "macos")]
fn pid_do_servidor(s: &Stream) -> Option<u32> {
    use std::os::fd::AsRawFd;
    let mut pid: libc::pid_t = 0;
    let mut tam = std::mem::size_of::<libc::pid_t>() as libc::socklen_t;
    let r = unsafe {
        libc::getsockopt(
            s.as_raw_fd(),
            libc::SOL_LOCAL,
            libc::LOCAL_PEERPID,
            (&mut pid as *mut libc::pid_t).cast(),
            &mut tam,
        )
    };
    (r == 0 && pid > 0).then_some(pid as u32)
}

#[cfg(target_os = "linux")]
fn pid_do_servidor(s: &Stream) -> Option<u32> {
    use std::os::fd::AsRawFd;
    let mut c: libc::ucred = unsafe { std::mem::zeroed() };
    let mut tam = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let r = unsafe {
        libc::getsockopt(s.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, (&mut c as *mut libc::ucred).cast(), &mut tam)
    };
    (r == 0 && c.pid > 0).then_some(c.pid as u32)
}

#[cfg(windows)]
fn pid_do_servidor(s: &Stream) -> Option<u32> {
    s.server_process_id().ok()
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn pid_do_servidor(_s: &Stream) -> Option<u32> {
    None
}

fn achata(lista: Vec<keep_proto::WorkspaceInfo>) -> Vec<Aba> {
    lista
        .into_iter()
        .flat_map(|w| {
            let ws = w.name;
            w.tabs.into_iter().map(move |info| Aba { ws: ws.clone(), info })
        })
        .collect()
}

/// A tela de uma aba, em texto.
pub fn tela(ws: &str, tab: u32) -> Result<String, String> {
    match pergunta(ClientMsg::Preview { workspace: ws.into(), tab })? {
        ServerMsg::PreviewText(t) => Ok(t),
        _ => Err("resposta inesperada do Keep".into()),
    }
}

/// A mesma tela com as cores (o texto esmaecido da sugestão do Claude e do
/// Codex só se distingue do digitado por elas).
pub fn tela_vt(ws: &str, tab: u32) -> Result<String, String> {
    match pergunta(ClientMsg::PreviewVt { workspace: ws.into(), tab })? {
        ServerMsg::PreviewText(t) => Ok(t),
        _ => Err("resposta inesperada do Keep".into()),
    }
}

/// Uma aba nova em `ws`, do tamanho dado. Devolve o número dela.
pub fn nova_aba(ws: &str, cwd: Option<&str>, cols: u16, rows: u16) -> Result<u32, String> {
    match pergunta(ClientMsg::NewTab {
        workspace: ws.into(),
        cwd: cwd.map(str::to_string),
        cols,
        rows,
        split_of: keep_proto::TAB_ANY,
        split_dir: keep_proto::SPLIT_NONE,
    })? {
        ServerMsg::TabCreated { tab } => Ok(tab),
        _ => Err("resposta inesperada do Keep".into()),
    }
}

/// Tira o estado que a aba declarou (`keep estado`).
pub fn limpa_estado(ws: &str, tab: u32) -> Result<(), String> {
    match pergunta(ClientMsg::SetState { workspace: ws.into(), tab, level: keep_proto::STATE_NONE, text: String::new() })? {
        ServerMsg::Ok => Ok(()),
        _ => Err("resposta inesperada do Keep".into()),
    }
}

/// Fecha uma aba (o shell dela e o que roda nele recebem o fim do terminal).
pub fn fecha_aba(ws: &str, tab: u32) -> Result<(), String> {
    match pergunta(ClientMsg::CloseTab { workspace: ws.into(), tab })? {
        ServerMsg::Ok => Ok(()),
        _ => Err("resposta inesperada do Keep".into()),
    }
}

/// Fecha as abas `tabs` de `ws` como o app (⌘W) e o `keep aba fechar`: fora de todas as listas na hora, o shell
/// segurado pelo keepd por um minuto, em que o ⇧⌘T (`Reopen`) as traz de volta; as worktrees vão à Lixeira pela
/// varredura das órfãs. Um keepd de antes do "reabrir" larga a conexão: erro, e nada fecha.
pub fn fecha_depois(ws: &str, tabs: &[u32]) -> Result<(), String> {
    match pergunta(ClientMsg::CloseLater { workspace: ws.into(), tabs: tabs.to_vec() })? {
        ServerMsg::Ok => Ok(()),
        _ => Err("resposta inesperada do Keep".into()),
    }
}

/// Encerra já as abas fechadas que o keepd ainda segura para o "reabrir" (todas): ocupam memória e já foram
/// fechadas pela pessoa. Quantos fechamentos encerrou; 0 num keepd de antes do "reabrir", que não as segura.
pub fn encerra_fechadas() -> Result<u32, String> {
    match pergunta(ClientMsg::EndClosed { workspace: String::new(), tabs: Vec::new() }) {
        Ok(ServerMsg::ClosedEnded(n)) => Ok(n),
        Ok(_) => Err("resposta inesperada do Keep".into()),
        // O keepd antigo larga a conexão na mensagem que não conhece.
        Err(_) if conecta().is_ok() => Ok(0),
        Err(e) => Err(e),
    }
}

/// Um teclado ligado a uma aba: o que se manda chega ao programa dela como
/// se tivesse sido digitado. Entra com o tamanho que a aba já tem, para não
/// mexer nele; sai ao ser solto.
pub struct Teclado {
    conexao: Stream,
}

impl Teclado {
    pub fn liga(aba: &Aba) -> Result<Teclado, String> {
        let mut conexao = conecta()?;
        ClientMsg::Attach { workspace: aba.ws.clone(), tab: aba.info.id, cols: aba.info.cols, rows: aba.info.rows }
            .write(&mut conexao)
            .map_err(|e| e.to_string())?;
        match ServerMsg::read(&mut conexao) {
            Ok(Some(ServerMsg::Attached { .. })) => {}
            Ok(Some(ServerMsg::Error(e))) => return Err(e),
            _ => return Err("o Keep não deixou entrar na aba".into()),
        }
        // A tela inteira e o que a aba escrever daqui em diante: lidos e
        // jogados fora, para o daemon nunca esperar por este cliente.
        let mut leitor = conexao.try_clone().map_err(|e| e.to_string())?;
        std::thread::spawn(move || while let Ok(Some(_)) = ServerMsg::read(&mut leitor) {});
        Ok(Teclado { conexao })
    }

    pub fn manda(&mut self, dados: &[u8]) -> Result<(), String> {
        ClientMsg::write_input(&mut self.conexao, dados).map_err(|e| e.to_string())?;
        self.conexao.flush().map_err(|e| e.to_string())
    }
}

impl Drop for Teclado {
    fn drop(&mut self) {
        let _ = self.conexao.shutdown(std::net::Shutdown::Both);
    }
}

/// Repete `cond` até ela dar `Some`/`true` ou o prazo acabar.
pub fn espera<T>(prazo: Duration, passo: Duration, mut cond: impl FnMut() -> Option<T>) -> Option<T> {
    let fim = Instant::now() + prazo;
    loop {
        if let Some(v) = cond() {
            return Some(v);
        }
        if Instant::now() >= fim {
            return None;
        }
        std::thread::sleep(passo);
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use keep_proto::net::Listener;
    use keep_proto::{TabInfo, WorkspaceInfo};

    fn lista() -> Vec<WorkspaceInfo> {
        vec![WorkspaceInfo { name: "W".into(), tabs: vec![TabInfo { id: 1, cwd: "/x".into(), ..TabInfo::default() }] }]
    }

    /// Um daemon de mentira neste processo, que responde até a pergunta `nivel` (5: `List5`, 3: `List3`, 2: só
    /// `List2`) e fecha a conexão nas que não conhece, como o keepd de antes delas.
    fn daemon(endereco: &Path, nivel: u8) {
        let l = Listener::bind(endereco).unwrap();
        std::thread::spawn(move || {
            for _ in 0..4 {
                let Ok((mut s, _)) = l.accept() else { return };
                match ClientMsg::read(&mut s) {
                    Ok(Some(ClientMsg::List5)) if nivel >= 5 => {
                        let mut l = lista();
                        l[0].tabs[0].float = keep_proto::Float { mode: keep_proto::FLOAT_SHOWN, ..keep_proto::Float::FIRST };
                        ServerMsg::Workspaces5(DaemonInfo { pid: 5, started_ms: 6 }, l).write(&mut s).ok();
                    }
                    Ok(Some(ClientMsg::List3)) if nivel >= 3 => {
                        ServerMsg::Workspaces3(DaemonInfo { pid: 7, started_ms: 9 }, lista()).write(&mut s).ok();
                    }
                    Ok(Some(ClientMsg::List2)) => {
                        ServerMsg::Workspaces2(lista()).write(&mut s).ok();
                    }
                    _ => {}
                }
            }
        });
    }

    #[test]
    fn o_daemon_novo_diz_quem_e_e_o_antigo_e_achado_pela_conexao() {
        let d = tempfile::tempdir().unwrap();
        let (quinto, novo, antigo) = (d.path().join("quinto.sock"), d.path().join("novo.sock"), d.path().join("antigo.sock"));
        daemon(&quinto, 5);
        daemon(&novo, 3);
        daemon(&antigo, 2);
        let r = listar_em(&quinto, Some(Duration::from_secs(5))).unwrap();
        assert!(r.exato);
        assert_eq!((r.daemon.pid, r.daemon.started_ms), (5, 6));
        assert_eq!(r.aba("W", 1).map(|a| a.info.float.mode), Some(keep_proto::FLOAT_SHOWN), "o painel flutuante se perdeu");
        let r = listar_em(&novo, Some(Duration::from_secs(5))).unwrap();
        assert!(r.exato);
        assert_eq!((r.daemon.pid, r.daemon.started_ms), (7, 9));
        assert_eq!(r.aba("W", 1).map(|a| a.info.cwd.as_str()), Some("/x"));
        let r = listar_em(&antigo, Some(Duration::from_secs(5))).unwrap();
        assert!(!r.exato);
        assert_eq!(r.daemon.pid, std::process::id(), "o pid do outro lado da conexão");
        assert_eq!(r.daemon.started_ms, crate::processos::um(std::process::id()).unwrap().inicio_ms);
        assert!(listar_em(&d.path().join("ninguem.sock"), Some(Duration::from_secs(1))).is_err());
    }
}
