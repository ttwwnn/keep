//! A memória do computador, para o Keep não a estourar (pedido de 25/11/2026).
//!
//! Cada conversa do Claude viva pesa centenas de MB; abertas demais, levam o swap ao limite, os comandos a levar
//! segundos e o sistema a derrubar serviços. O Keep mede a memória e:
//!
//! - hiberna as conversas paradas quando ela aperta (`adormecer`, a rodada do app), a parada há mais tempo primeiro,
//!   uma por vez, medindo de novo entre elas;
//! - segura as abas novas (`keep nova`, `keep geral iniciar`): sem memória, hiberna as paradas e, se ainda faltar, o
//!   pedido vai para a fila (`fila`), que abre pela ordem quando houver;
//! - abre uma conversa a mais só se a disponível, menos o peso medido de uma conversa (o RSS médio das vivas e metade
//!   dele de folga), ficar acima do mínimo (09/12/2026: o teto fixo de (RAM − 3 GB) / 450 MB segurava a fila com
//!   12 conversas de 180 MB, 2,8 GB disponíveis e a pressão normal).
//!
//! A leitura: no macOS, o nível de pressão do kernel (`kern.memorystatus_vm_pressure_level`: 1 normal, 2 alerta,
//! 4 crítica), a memória disponível (livre, inativa, purgeável e especulativa, de `host_statistics64`, a fonte do medidor
//! "Memória RAM" do app) e o swap (`vm.swapusage`, só mostrado: no macOS o usado não volta a baixar sozinho, e a
//! pressão do kernel já o leva em conta); no Windows, `GlobalMemoryStatusEx` (a física disponível). O usado que os
//! rodapés mostram é outra soma (`Leitura::usado`): a disponível conta as páginas inativas, que o kernel do macOS
//! equilibra com as ativas, e o total menos ela quase não se move quando os programas crescem.
//! `KEEP_MEMORIA_TESTE` (só nos testes) troca a leitura por um arquivo.

use serde::Serialize;
use serde_json::{Value, json};

use keep_ia::daemon;

/// O que pesa uma conversa viva do Claude, sem nenhuma medida.
const POR_CONVERSA: u64 = 450 << 20;
/// Abaixo disto disponível, qualquer que seja a RAM, a memória está apertada: sobra 1,5 GB (pedidos de 25/11 e de
/// 21/12/2026; os 15% da RAM que valiam também seguravam 2,7 GB num Mac de 18 GB).
const DISPONIVEL_MINIMA: u64 = 1536 << 20;

/// Uma leitura da memória, em bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Leitura {
    pub total: u64,
    pub disponivel: u64,
    /// A RAM em uso que o rodapé mostra, como o medidor do app do Mac a soma (a "Memória usada" do Monitor de
    /// Atividade: memória de apps, fixa e comprimida); no Windows e nos testes sem ela, o total menos a disponível.
    pub usado: u64,
    pub swap_usado: u64,
    pub swap_total: u64,
    /// O nível de pressão do kernel do macOS: 1 normal, 2 alerta, 4 crítica; 0 onde o sistema não diz (Windows).
    pub pressao: u32,
}

/// "0,3 GB".
pub fn gb(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / (1u64 << 30) as f64).replace('.', ",")
}

impl Leitura {
    /// Por que a memória está apertada, em palavras; `None` se não está. Pressão crítica, ou menos de 1,5 GB
    /// disponíveis. O swap usado não conta (27/11/2026): no macOS ele não volta a baixar sozinho, e a fila esperava
    /// por ele para sempre. A pressão em alerta também não (21/12/2026: segurava a fila com 4,4 GB disponíveis; o
    /// usuário quer só 1,5 GB sobrando).
    pub fn aperto(&self) -> Option<String> {
        if self.pressao >= 4 {
            return Some("pressão de memória crítica".into());
        }
        if self.falta_para(0) {
            let minima = self.minima();
            return Some(format!("só {} disponíveis de {} (o mínimo é {})", gb(self.disponivel), gb(self.total), gb(minima)));
        }
        None
    }

    /// O mínimo de memória disponível: 1,5 GB.
    fn minima(&self) -> u64 {
        DISPONIVEL_MINIMA
    }

    /// Ocupados mais `bytes`, a disponível fica abaixo do mínimo.
    fn falta_para(&self, bytes: u64) -> bool {
        self.total > 0 && self.disponivel < self.minima() + bytes
    }
}

/// O que mais uma conversa deve ocupar: o RSS médio das de `pids` e metade dele de folga, para os filhos dela (os
/// servidores MCP, os comandos que roda) e para crescer; sem medida, 450 MB.
pub fn peso(pids: impl IntoIterator<Item = u32>) -> u64 {
    let medidas: Vec<u64> = pids.into_iter().filter_map(rss).collect();
    if medidas.is_empty() {
        return POR_CONVERSA;
    }
    medidas.iter().sum::<u64>() / medidas.len() as u64 * 3 / 2
}

/// O RSS de um processo, em bytes; `None` se ele já saiu.
#[cfg(target_os = "macos")]
fn rss(pid: u32) -> Option<u64> {
    let tamanho = std::mem::size_of::<libc::proc_taskinfo>() as i32;
    // SAFETY: `proc_taskinfo` é uma estrutura C simples; zerada é válida.
    let mut i: libc::proc_taskinfo = unsafe { std::mem::zeroed() };
    // SAFETY: o buffer é a estrutura, com o tamanho dela.
    let n = unsafe { libc::proc_pidinfo(pid as i32, libc::PROC_PIDTASKINFO, 0, (&mut i as *mut libc::proc_taskinfo).cast(), tamanho) };
    (n == tamanho && i.pti_resident_size > 0).then_some(i.pti_resident_size)
}

// shortcut: fora do macOS o peso fica nos 450 MB; medir (GetProcessMemoryInfo) quando a fila do Windows segurar à toa.
#[cfg(not(target_os = "macos"))]
fn rss(_pid: u32) -> Option<u64> {
    None
}

/// A memória de agora: a leitura de teste, a do sistema, ou `None` (sem leitura nada é segurado).
pub fn ler() -> Option<Leitura> {
    match std::env::var_os("KEEP_MEMORIA_TESTE") {
        Some(arq) if !arq.is_empty() => de_teste(std::path::Path::new(&arq)),
        _ => do_sistema(),
    }
}

/// A leitura de um arquivo, nos testes: um objeto (`{"totalMb", "disponivelMb", "usadoMb", "swapUsadoMb",
/// "swapTotalMb", "pressao"}`) vale sempre; uma lista dá uma leitura por vez, a primeira, e a última fica.
fn de_teste(arq: &std::path::Path) -> Option<Leitura> {
    let v: Value = serde_json::from_slice(&std::fs::read(arq).ok()?).ok()?;
    let atual = match &v {
        Value::Array(lista) => {
            let primeira = lista.first()?.clone();
            if lista.len() > 1 {
                let _ = std::fs::write(arq, Value::Array(lista[1..].to_vec()).to_string());
            }
            primeira
        }
        outro => outro.clone(),
    };
    let mb = |k: &str| atual.get(k).and_then(Value::as_u64).unwrap_or(0) << 20;
    let (total, disponivel) = (mb("totalMb"), mb("disponivelMb"));
    Some(Leitura {
        total,
        disponivel,
        usado: atual.get("usadoMb").and_then(Value::as_u64).map_or(total.saturating_sub(disponivel), |u| u << 20),
        swap_usado: mb("swapUsadoMb"),
        swap_total: mb("swapTotalMb"),
        pressao: atual.get("pressao").and_then(Value::as_u64).unwrap_or(1) as u32,
    })
}

#[cfg(target_os = "macos")]
fn do_sistema() -> Option<Leitura> {
    use std::ffi::{CString, c_void};

    /// Um número do `sysctl` (de 4 ou de 8 bytes).
    fn numero(nome: &str) -> Option<u64> {
        let nome = CString::new(nome).ok()?;
        let mut v = [0u8; 8];
        let mut n = v.len();
        // SAFETY: o buffer tem o tamanho dito em `n`, que o kernel atualiza com o que escreveu.
        let r = unsafe { libc::sysctlbyname(nome.as_ptr(), v.as_mut_ptr() as *mut c_void, &mut n, std::ptr::null_mut(), 0) };
        match (r, n) {
            (0, 4) => Some(u32::from_ne_bytes([v[0], v[1], v[2], v[3]]) as u64),
            (0, 8) => Some(u64::from_ne_bytes(v)),
            _ => None,
        }
    }

    let total = numero("hw.memsize")?;
    let pagina = numero("vm.pagesize").unwrap_or(16_384);
    let pressao = numero("kern.memorystatus_vm_pressure_level").unwrap_or(1) as u32;
    let swap = {
        let nome = CString::new("vm.swapusage").ok()?;
        // SAFETY: `xsw_usage` é uma estrutura C simples; zerada é válida.
        let mut s: libc::xsw_usage = unsafe { std::mem::zeroed() };
        let mut n = std::mem::size_of::<libc::xsw_usage>();
        // SAFETY: o buffer é a estrutura, com o tamanho dela em `n`.
        let r = unsafe { libc::sysctlbyname(nome.as_ptr(), &mut s as *mut _ as *mut c_void, &mut n, std::ptr::null_mut(), 0) };
        (r == 0).then_some((s.xsu_used, s.xsu_total))
    };
    // SAFETY: `vm_statistics64` é uma estrutura C simples; zerada é válida.
    let mut e: libc::vm_statistics64 = unsafe { std::mem::zeroed() };
    // Contada até os campos lidos aqui (o HOST_VM_INFO64_REV1_COUNT do C), como o medidor do app: um tamanho maior
    // que o do kernel em uso é anotado por ele como erro de quem chama, a cada leitura.
    let mut conta = (std::mem::offset_of!(libc::vm_statistics64, swapped_count) / std::mem::size_of::<libc::integer_t>())
        as libc::mach_msg_type_number_t;
    // SAFETY: a estrutura tem pelo menos `conta` inteiros, e o kernel escreve no máximo isso.
    let r = unsafe {
        #[allow(deprecated)]
        let host = libc::mach_host_self();
        libc::host_statistics64(host, libc::HOST_VM_INFO64, &mut e as *mut _ as *mut libc::integer_t, &mut conta)
    };
    if r != libc::KERN_SUCCESS {
        return None;
    }
    let paginas = e.free_count as u64 + e.inactive_count as u64 + e.purgeable_count as u64 + e.speculative_count as u64;
    // A soma do MemoryMeter.swift: as anônimas que não são purgeáveis, as fixas e as do compressor.
    let em_uso = (e.internal_page_count as u64).saturating_sub(e.purgeable_count as u64)
        + e.wire_count as u64
        + e.compressor_page_count as u64;
    let (swap_usado, swap_total) = swap.unwrap_or((0, 0));
    Some(Leitura {
        total,
        disponivel: (paginas * pagina).min(total),
        usado: (em_uso * pagina).min(total),
        swap_usado,
        swap_total,
        pressao,
    })
}

#[cfg(windows)]
fn do_sistema() -> Option<Leitura> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    // SAFETY: a estrutura é zerada e leva o tamanho que a chamada pede.
    unsafe {
        let mut s: MEMORYSTATUSEX = std::mem::zeroed();
        s.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut s) == 0 || s.ullTotalPhys == 0 {
            return None;
        }
        let usado = s.ullTotalPhys.saturating_sub(s.ullAvailPhys);
        Some(Leitura { total: s.ullTotalPhys, disponivel: s.ullAvailPhys, usado, swap_usado: 0, swap_total: 0, pressao: 0 })
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
fn do_sistema() -> Option<Leitura> {
    None
}

/// "1 conversa viva", "9 conversas vivas".
fn conversas(n: usize) -> String {
    if n == 1 { "1 conversa viva".into() } else { format!("{n} conversas vivas") }
}

/// A memória e as conversas vivas nas abas do Keep, num instante.
#[derive(Clone, Debug)]
pub struct Situacao {
    pub leitura: Option<Leitura>,
    /// Abas com o Claude ou o Codex vivo.
    pub vivas: usize,
    /// O que mais uma conversa deve ocupar (`peso`).
    pub peso: u64,
}

impl Situacao {
    pub fn de(lista: &daemon::Retrato) -> Situacao {
        let ias = keep_ia::abas::das_abas(lista, &[]);
        Situacao { leitura: ler(), vivas: ias.len(), peso: peso(ias.iter().map(|i| i.pid)) }
    }

    /// Por que não cabem mais `mais` conversas vivas: a memória apertada, ou a disponível que ficaria abaixo do mínimo
    /// com o peso delas; `None` se cabem (e sem leitura, que não segura nada). Com `mais` 0, se o que já está vivo cabe.
    pub fn falta(&self, mais: usize) -> Option<String> {
        let l = self.leitura.as_ref()?;
        if let Some(a) = l.aperto() {
            return Some(a);
        }
        (mais > 0 && l.falta_para(self.peso * mais as u64)).then(|| {
            let deixa = if mais == 1 { "deixaria" } else { "deixariam" };
            format!(
                "só {} disponíveis, e uma conversa pesa {}: mais {mais} {deixa} menos que o mínimo de {}",
                gb(l.disponivel),
                gb(self.peso),
                gb(l.minima())
            )
        })
    }

    /// Se hibernar conversas abre o lugar que falta para mais `mais`: a memória disponível volta com elas; a pressão
    /// do kernel sozinha, não na hora (27/11/2026: a fila hibernava uma conversa por minuto sem abrir nada). Quem abre
    /// lugar para uma aba nova só hiberna com isto.
    pub fn hibernar_resolve(&self, mais: usize) -> bool {
        self.leitura.as_ref().is_some_and(|l| l.falta_para(self.peso * mais as u64))
    }

    /// "7,7 GB / 8,0 GB em uso, 0,3 GB livres, 9 conversas vivas": primeiro o que os rodapés mostram, com os mesmos
    /// números e o mesmo sentido (pedido de 10/12/2026: o rodapé dizia 5,1 GB em uso e esta linha só 1,4 GB livres,
    /// que não somam os 8 GB: a disponível e o usado são somas diferentes), depois a disponível, que decide a fila.
    pub fn resumo(&self) -> String {
        let memoria = self.leitura.as_ref().map_or("memória sem leitura".into(), |l| {
            format!("{} / {} em uso, {} livres", gb(l.usado), gb(l.total), gb(l.disponivel))
        });
        format!("{memoria}, {}", conversas(self.vivas))
    }

    pub fn json(&self) -> Value {
        json!({
            "leitura": self.leitura,
            "vivas": self.vivas,
            "peso": self.peso,
            "aperto": self.leitura.as_ref().and_then(Leitura::aperto),
            "cabeMaisUma": self.falta(1).is_none(),
            // O que segura a próxima da fila, nas palavras dela (o rodapé o mostra).
            "falta": self.falta(1),
            "resumo": self.resumo(),
        })
    }
}

/// `keep restauro memoria`: a leitura, as conversas vivas, o peso de uma, se cabe mais uma e quantos pedidos esperam na
/// fila.
pub fn mostrar() -> Result<Value, String> {
    let lista = daemon::listar()?;
    let mut v = Situacao::de(&lista).json();
    v["versao"] = json!(crate::VERSAO);
    v["fila"] = json!(crate::fila::listar().ok().and_then(|f| f["fila"].as_array().map(Vec::len)).unwrap_or(0));
    Ok(v)
}

#[cfg(test)]
mod testes {
    use super::*;

    const MB: u64 = 1 << 20;

    fn leitura(total_mb: u64, disponivel_mb: u64, swap: (u64, u64), pressao: u32) -> Leitura {
        let (total, disponivel) = (total_mb * MB, disponivel_mb * MB);
        Leitura { total, disponivel, usado: total.saturating_sub(disponivel), swap_usado: swap.0 * MB, swap_total: swap.1 * MB, pressao }
    }

    #[test]
    fn apertada_pela_pressao_ou_pela_disponivel_e_nao_pelo_swap() {
        // folgada
        assert_eq!(leitura(8192, 3000, (1000, 5120), 1).aperto(), None);
        // o kernel crítico; em alerta, não (21/12/2026)
        assert_eq!(leitura(8192, 3000, (0, 0), 2).aperto(), None);
        assert_eq!(leitura(8192, 3000, (0, 0), 4).aperto().as_deref(), Some("pressão de memória crítica"));
        // menos de 1,5 GB disponíveis, qualquer que seja a RAM: num Mac de 8 GB (15% são 1,2 GB) 1500 aperta, 1600 não
        assert_eq!(leitura(8192, 1200, (0, 0), 1).aperto().as_deref(), Some("só 1,2 GB disponíveis de 8,0 GB (o mínimo é 1,5 GB)"));
        assert_eq!(leitura(8192, 1500, (0, 0), 1).aperto().as_deref(), Some("só 1,5 GB disponíveis de 8,0 GB (o mínimo é 1,5 GB)"));
        assert_eq!(leitura(8192, 1600, (0, 0), 1).aperto(), None);
        // e 1,5 GB também num de 18 GB, não 15% da RAM (21/12/2026): 2,0 GB disponíveis cabem
        assert_eq!(leitura(18_432, 2048, (0, 0), 1).aperto(), None);
        assert_eq!(leitura(18_432, 1400, (0, 0), 1).aperto().as_deref(), Some("só 1,4 GB disponíveis de 18,0 GB (o mínimo é 1,5 GB)"));
        // o swap, nem passando da metade: no macOS ele não volta a baixar sozinho
        assert_eq!(leitura(8192, 3000, (4200, 5120), 1).aperto(), None);
        assert_eq!(leitura(8192, 1434, (2000, 3072), 1).aperto().as_deref(), Some("só 1,4 GB disponíveis de 8,0 GB (o mínimo é 1,5 GB)"));
        assert_eq!(leitura(8192, 3000, (0, 0), 0).aperto(), None);
    }

    #[test]
    fn cabe_mais_uma_pela_disponivel_depois_do_peso_medido_e_nao_por_um_teto() {
        let s = |vivas: usize, peso_mb: u64, leitura: Option<Leitura>| Situacao { leitura, vivas, peso: peso_mb * MB };
        // O caso de 09/12/2026: 12 conversas de 180 MB num Mac de 8 GB, 2,8 GB disponíveis e a pressão normal. O teto
        // fixo, (8 − 3) GB / 450 MB = 11, segurava a fila; com o peso medido (270 MB), a disponível fica em 2,5 GB.
        let medida = Some(leitura(8192, 2870, (0, 0), 1));
        assert_eq!(s(12, 270, medida.clone()).falta(1), None);
        assert_eq!(s(30, 270, medida.clone()).falta(0), None, "o que está vivo, com a memória folgada, cabe");
        // A disponível que ficaria abaixo do mínimo (1,5 GB) com mais uma, ou com mais duas.
        assert_eq!(
            s(12, 270, Some(leitura(8192, 1700, (0, 0), 1))).falta(1).as_deref(),
            Some("só 1,7 GB disponíveis, e uma conversa pesa 0,3 GB: mais 1 deixaria menos que o mínimo de 1,5 GB")
        );
        assert_eq!(s(12, 270, Some(leitura(8192, 2000, (0, 0), 1))).falta(1), None);
        assert!(s(12, 270, Some(leitura(8192, 2000, (0, 0), 1))).falta(2).unwrap().ends_with("mais 2 deixariam menos que o mínimo de 1,5 GB"));
        // A proteção de 07/12 continua pela pressão e pela disponível.
        assert_eq!(s(1, 270, Some(leitura(8192, 4000, (0, 0), 2))).falta(1), None, "em alerta com folga, cabe (21/12/2026)");
        assert_eq!(s(1, 270, Some(leitura(8192, 4000, (0, 0), 4))).falta(1).as_deref(), Some("pressão de memória crítica"));
        assert_eq!(s(1, 270, Some(leitura(8192, 1200, (0, 0), 1))).falta(0).as_deref(), Some("só 1,2 GB disponíveis de 8,0 GB (o mínimo é 1,5 GB)"));
        assert_eq!(s(40, 270, None).falta(1), None, "sem leitura, nada é segurado");
        assert_eq!(s(9, 270, Some(leitura(8192, 60, (4200, 5120), 2))).resumo(), "7,9 GB / 8,0 GB em uso, 0,1 GB livres, 9 conversas vivas");
        // O usado do rodapé e a disponível são somas diferentes: a linha diz as duas, a do rodapé primeiro.
        let medida = Leitura { usado: 5222 * MB, ..leitura(8192, 1434, (0, 0), 1) };
        assert_eq!(s(15, 270, Some(medida)).resumo(), "5,1 GB / 8,0 GB em uso, 1,4 GB livres, 15 conversas vivas");
        assert_eq!(s(2, 270, None).resumo(), "memória sem leitura, 2 conversas vivas");
        // O que segura a próxima da fila vai no JSON, para o rodapé dizer: o caso de 11/12, 1,5 GB livres em alerta.
        assert_eq!(
            s(11, 270, Some(leitura(8192, 1536, (1843, 2048), 2))).json()["falta"],
            "só 1,5 GB disponíveis, e uma conversa pesa 0,3 GB: mais 1 deixaria menos que o mínimo de 1,5 GB"
        );
        assert_eq!(s(11, 270, Some(leitura(8192, 3277, (1843, 2048), 1))).json()["falta"], serde_json::Value::Null);
    }

    #[test]
    fn o_peso_e_o_rss_medio_das_vivas_com_metade_de_folga() {
        // Este processo, medido: o peso é uma vez e meia o RSS dele (que muda um pouco entre uma leitura e outra).
        #[cfg(target_os = "macos")]
        {
            let meu = rss(std::process::id()).expect("o RSS deste processo");
            let p = peso([std::process::id()]);
            assert!(meu > MB && p > meu && p < 450 * MB, "{meu} {p}");
        }
        // Sem conversa viva, ou com processos que já saíram: 450 MB.
        assert_eq!(peso([]), 450 * MB);
        assert_eq!(peso([u32::MAX - 1]), 450 * MB);
    }

    #[test]
    fn hibernar_abre_lugar_pela_disponivel_mas_nao_pela_pressao() {
        let s = |vivas: usize, l: Leitura| Situacao { leitura: Some(l), vivas, peso: 270 * MB };
        // só a pressão em alerta (1,4 GB era o caso medido, abaixo do mínimo: esse resolve)
        assert!(!s(9, leitura(8192, 3000, (0, 0), 2)).hibernar_resolve(1));
        assert!(s(9, leitura(8192, 1434, (2000, 3072), 2)).hibernar_resolve(1));
        // a disponível que ficaria abaixo do mínimo com a conversa nova, com ou sem pressão
        assert!(s(12, leitura(8192, 1700, (0, 0), 1)).hibernar_resolve(1));
        assert!(s(12, leitura(8192, 1700, (0, 0), 2)).hibernar_resolve(1));
        assert!(!s(12, leitura(8192, 2870, (0, 0), 1)).hibernar_resolve(1), "cabe: nada a resolver");
        assert!(!Situacao { leitura: None, vivas: 40, peso: 270 * MB }.hibernar_resolve(1), "sem leitura, nada");
    }

    #[test]
    fn a_leitura_de_teste_vem_do_arquivo_uma_por_vez() {
        let d = tempfile::tempdir().unwrap();
        let arq = d.path().join("memoria.json");
        std::fs::write(
            &arq,
            r#"[{"totalMb":8192,"disponivelMb":100,"pressao":2},{"totalMb":8192,"disponivelMb":4000,"swapUsadoMb":10,"swapTotalMb":20}]"#,
        )
        .unwrap();
        assert_eq!(de_teste(&arq), Some(leitura(8192, 100, (0, 0), 2)));
        assert_eq!(de_teste(&arq), Some(leitura(8192, 4000, (10, 20), 1)));
        assert_eq!(de_teste(&arq), Some(leitura(8192, 4000, (10, 20), 1)), "a última fica");
        std::fs::write(&arq, r#"{"totalMb":4096,"disponivelMb":1}"#).unwrap();
        assert_eq!(de_teste(&arq), Some(leitura(4096, 1, (0, 0), 1)));
        // O usado do rodapé, quando o teste o diz; sem ele, o total menos a disponível.
        std::fs::write(&arq, r#"{"totalMb":8192,"disponivelMb":1500,"usadoMb":5000}"#).unwrap();
        assert_eq!(de_teste(&arq), Some(Leitura { usado: 5000 * MB, ..leitura(8192, 1500, (0, 0), 1) }));
        assert_eq!(de_teste(&d.path().join("nada.json")), None);
    }

    #[cfg(any(target_os = "macos", windows))]
    #[test]
    fn a_leitura_do_sistema_diz_a_ram_inteira() {
        let l = do_sistema().expect("a leitura do sistema");
        assert!(l.total >= 1 << 30, "{l:?}");
        assert!(l.disponivel <= l.total, "{l:?}");
        assert!(l.usado > 0 && l.usado <= l.total, "{l:?}");
        assert!(l.swap_usado <= l.swap_total || l.swap_total == 0, "{l:?}");
    }
}
