//! A aba pausada pela pessoa (`keep pausar`, docs/restauro.md "Pausar uma aba"): o shell da aba, o dos painéis dela e
//! tudo o que desce deles param pelo SIGSTOP, e nada gasta nem anda até o `keep retomar`. Aqui ficam o registro
//! (`pausadas.json`, por keepd, no formato do `adormecidas.json`, que o app do Mac lê do mesmo jeito), o congelar e o
//! descongelar; quem espera o turno, aperta o Esc e manda o "continue" é o `keep_restauro::pausa`.
//!
//! O processo que o Claude soltou da aba (`setsid`, `nohup`, um daemon como o emulador do Android) não desce do shell
//! dela e não para.

use std::path::PathBuf;

use keep_proto::DaemonInfo;
use serde::{Deserialize, Serialize};

use crate::daemon::Retrato;

pub const ARQUIVO: &str = "pausadas.json";
/// A pessoa pausou a aba (o botão dela, `keep pausar W N`).
pub const POR_ABA: &str = "aba";
/// A pausa do workspace inteiro: só o retomar do workspace a desfaz, e ele não solta as pausadas uma a uma.
pub const POR_WORKSPACE: &str = "workspace";

/// Uma aba pausada: a raiz, com os painéis dela.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pausada {
    pub workspace: String,
    pub aba: u32,
    /// `POR_ABA` ou `POR_WORKSPACE`.
    pub por: String,
    pub desde_ms: u64,
    /// As abas (a raiz ou um painel) cujo turno a pausa cortou com o Esc: o retomar manda o "continue" a elas.
    #[serde(default)]
    pub cortadas: Vec<u32>,
    /// O que ela parou: pid e nascimento (ms), dos pais aos filhos. Vazio quando nada roda parado (a conversa
    /// hibernou, ou saiu do Claude para trocar de conta): a rodada do `keep continuar` para o que subir depois.
    #[serde(default)]
    pub congelados: Vec<(u32, u64)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Keepd {
    pid: u32,
    inicio_ms: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Arquivo {
    keepd: Keepd,
    #[serde(default)]
    abas: Vec<Pausada>,
}

fn caminho() -> PathBuf {
    crate::caminhos::restauro().join(ARQUIVO)
}

fn keepd(d: &DaemonInfo) -> Keepd {
    Keepd { pid: d.pid, inicio_ms: d.started_ms }
}

/// As pausadas do keepd `d` (de outro keepd, nenhuma: os números das abas valem só nele).
pub fn do_daemon(d: &DaemonInfo) -> Vec<Pausada> {
    std::fs::read(caminho())
        .ok()
        .and_then(|b| serde_json::from_slice::<Arquivo>(&b).ok())
        .filter(|a| d.pid != 0 && a.keepd == keepd(d))
        .map(|a| a.abas)
        .unwrap_or_default()
}

/// A pausa que vale para a aba `tab` de `ws` (num painel, a da aba dele).
pub fn da_aba(r: &Retrato, ws: &str, tab: u32) -> Option<Pausada> {
    let raiz = r.raiz(ws, tab);
    do_daemon(&r.daemon).into_iter().find(|p| p.workspace == ws && p.aba == raiz)
}

/// Para quem pergunta por muitas abas: o arquivo é lido uma vez, e a pergunta vale também para os painéis.
pub fn pausadas(r: &Retrato) -> impl Fn(&str, u32) -> bool + '_ {
    let abas = do_daemon(&r.daemon);
    move |ws, tab| {
        let raiz = r.raiz(ws, tab);
        abas.iter().any(|p| p.workspace == ws && p.aba == raiz)
    }
}

/// Lê, muda e grava as pausadas do keepd `d`, sob uma trava.
pub fn mudar<T>(d: &DaemonInfo, f: impl FnOnce(&mut Vec<Pausada>) -> T) -> T {
    let pasta = crate::caminhos::restauro();
    let _ = std::fs::create_dir_all(&pasta);
    let trava = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(pasta.join(".pausadas.lock"));
    let _trava = trava.ok().filter(|t| t.lock().is_ok());
    let mut abas = do_daemon(d);
    let antes = abas.clone();
    let saida = f(&mut abas);
    if abas != antes {
        let a = Arquivo { keepd: keepd(d), abas };
        if let Ok(b) = serde_json::to_vec_pretty(&a) {
            let _ = crate::caminhos::grava_privado(&caminho(), &b);
        }
    }
    saida
}

/// Para (SIGSTOP) cada shell e tudo o que desce dele, os pais antes dos filhos: o shell parado não vê o programa da
/// frente parar (o zsh tomaria o terminal de volta, "suspended", e o Claude voltaria em segundo plano), e nenhum pai
/// em pé vê um filho parar. Três passadas, para o que nasceu no meio. O que já estava parado por outro motivo (o
/// Ctrl+Z da pessoa) fica de fora, que não é desta pausa soltá-lo; o de `antes` que ainda vive fica na lista. Devolve
/// o que está parado por ela.
pub fn congelar(shells: &[u32], antes: &[(u32, u64)]) -> Vec<(u32, u64)> {
    #[cfg(windows)]
    {
        let _ = (shells, antes);
        Vec::new()
    }
    #[cfg(unix)]
    congelar_unix(shells, antes)
}

#[cfg(unix)]
fn congelar_unix(shells: &[u32], antes: &[(u32, u64)]) -> Vec<(u32, u64)> {
    use crate::processos;
    let mut feitos: Vec<(u32, u64)> =
        antes.iter().copied().filter(|&(p, nasceu)| processos::inicio_ms(p).is_some_and(|n| nasceu == 0 || n == nasceu)).collect();
    for _ in 0..3 {
        let lista = processos::todos();
        let arvore = shells.iter().filter(|&&s| s != 0).flat_map(|&s| std::iter::once(s).chain(processos::descendentes_em(&lista, s)));
        let novos: Vec<u32> = arvore.filter(|p| !feitos.iter().any(|f| f.0 == *p) && !processos::parado(*p)).collect();
        if novos.is_empty() {
            break;
        }
        for p in novos {
            let nasceu = lista.iter().find(|q| q.pid == p).map(|q| q.inicio_ms).unwrap_or(0);
            if unsafe { libc::kill(p as i32, libc::SIGSTOP) } == 0 {
                feitos.push((p, nasceu));
            }
        }
    }
    feitos
}

/// Solta (SIGCONT) o que `congelar` parou, os filhos antes dos pais e o shell por último: cada pai volta com os filhos
/// já andando. Só o processo de mesmo nascimento: o pid de um que acabou pode ser de outro.
pub fn descongelar(lista: &[(u32, u64)]) {
    #[cfg(unix)]
    for &(p, nasceu) in lista.iter().rev() {
        if nasceu == 0 || crate::processos::inicio_ms(p) == Some(nasceu) {
            unsafe { libc::kill(p as i32, libc::SIGCONT) };
        }
    }
    #[cfg(windows)]
    let _ = lista;
}

/// A aba pausada vai sair do Claude por um pedido da pessoa (a troca de conta, a hibernação): o que a pausa parou volta
/// a andar, senão o sinal de saída fica pendente e nada sai. A aba segue pausada, e a rodada do `keep continuar` para
/// o que subir nela depois.
pub fn soltar(ws: &str, tab: u32) {
    if let Ok(r) = crate::daemon::listar() {
        if let Some(p) = da_aba(&r, ws, tab).filter(|p| !p.congelados.is_empty()) {
            descongelar(&p.congelados);
            mudar(&r.daemon, |abas| {
                abas.iter_mut().filter(|q| q.workspace == p.workspace && q.aba == p.aba).for_each(|q| q.congelados.clear())
            });
        }
    }
}

#[cfg(all(test, unix))]
mod testes {
    use super::*;
    use crate::processos;

    #[test]
    fn congela_o_shell_e_os_filhos_e_solta_so_o_que_parou() {
        let mut sh = std::process::Command::new("sh").args(["-c", "sleep 60 & sleep 60; wait"]).spawn().unwrap();
        let shell = sh.id();
        let filhos = || processos::descendentes(shell);
        assert!(crate::daemon::espera(std::time::Duration::from_secs(5), std::time::Duration::from_millis(50), || (filhos().len() == 2).then_some(())).is_some());
        // Um processo parado antes (o Ctrl+Z da pessoa) não é desta pausa.
        let ja_parado = filhos()[0];
        unsafe { libc::kill(ja_parado as i32, libc::SIGSTOP) };
        let espera_parado = |p: u32, sim: bool| {
            crate::daemon::espera(std::time::Duration::from_secs(5), std::time::Duration::from_millis(20), || (processos::parado(p) == sim).then_some(())).is_some()
        };
        assert!(espera_parado(ja_parado, true));
        let feitos = congelar(&[shell], &[]);
        let pids: Vec<u32> = feitos.iter().map(|f| f.0).collect();
        assert_eq!(pids[0], shell, "o shell para primeiro");
        assert!(!pids.contains(&ja_parado));
        assert_eq!(pids.len(), 2);
        for p in std::iter::once(shell).chain(filhos()) {
            assert!(espera_parado(p, true), "{p} parado");
        }
        // Congelar de novo não perde o que já estava parado por ela.
        assert_eq!(congelar(&[shell], &feitos), feitos);
        descongelar(&feitos);
        for &p in &pids {
            assert!(espera_parado(p, false), "{p} andando");
        }
        assert!(processos::parado(ja_parado), "o Ctrl+Z da pessoa segue parado");
        unsafe { libc::kill(ja_parado as i32, libc::SIGCONT) };
        for p in filhos() {
            unsafe { libc::kill(p as i32, libc::SIGKILL) };
        }
        let _ = sh.kill();
        let _ = sh.wait();
    }
}
