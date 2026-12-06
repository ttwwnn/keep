//! A restauração: no keepd novo, as abas do retrato do keepd anterior.
//!
//! Duas fases, numa ordem que o app segue: `abas` (rápida, o app espera por ela
//! ao abrir, para nada nascer antes no lugar delas) recria os workspaces, as
//! abas na mesma pasta e os painéis ao lado da aba-mãe; `ia` (devagar, em
//! segundo plano) retoma em cada aba a conversa do Claude ou do Codex que ela
//! tinha, uma de cada vez — cada uma espera a anterior subir, para várias não
//! brigarem por memória ao mesmo tempo.
//!
//! O que foi feito vai para `restaurado.json` antes de cada passo: uma rodada
//! que caiu no meio continua de onde parou e nunca cria a mesma aba duas vezes,
//! e a aba que voltou e a pessoa fechou não volta de novo.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use keep_ia::daemon;
use keep_ia::linha::{self, Subida};
use keep_ia::worktrees::ambiente::Ambiente;

use crate::retrato::{self, ANTERIOR, ARQUIVO};
use crate::{AbaGuardada, Ia, Keepd, Retrato};

pub const REGISTRO: &str = "restaurado.json";

/// Quanto esperar uma conversa subir antes de passar à próxima.
const ESPERA_IA: Duration = Duration::from_secs(25);

/// Uma aba que esta restauração criou.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Criada {
    pub workspace: String,
    /// O número dela no keepd do retrato.
    pub origem: u32,
    /// O número dela agora.
    pub aba: u32,
}

/// O que a restauração no keepd atual já fez.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Registro {
    pub keepd: Keepd,
    /// O keepd de que veio o retrato.
    #[serde(default)]
    pub origem: Option<Keepd>,
    #[serde(default)]
    pub abas_feitas: bool,
    #[serde(default)]
    pub feito: bool,
    #[serde(default)]
    pub criadas: Vec<Criada>,
    /// As conversas já mandadas subir.
    #[serde(default)]
    pub ias: Vec<String>,
}

/// O que uma rodada fez (a resposta em JSON).
#[derive(Clone, Debug, Default, Serialize)]
pub struct Resumo {
    pub origem: Option<String>,
    pub abas: usize,
    pub conversas: usize,
    pub falhas: Vec<String>,
    pub motivo: String,
    /// As abas que esta rodada criou e o número que cada uma tinha no keepd do retrato: com isso o app leva para
    /// as novas o que guarda por número de aba (a ordem delas, a que estava à frente).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub criadas: Vec<Criada>,
}

fn registro() -> Option<Registro> {
    crate::ler(&crate::pasta().join(REGISTRO))
}

fn grava_registro(r: &Registro) {
    let _ = crate::gravar(&crate::pasta().join(REGISTRO), r);
}

/// A restauração no keepd `k` acabou? Sem registro dele, não havia nada pendente nele.
pub fn restauracao_acabou(k: &Keepd) -> bool {
    match registro() {
        Some(r) if r.keepd.mesmo(k) => r.feito,
        _ => true,
    }
}

/// De que retrato restaurar: o mais novo, de outro keepd, com abas.
pub fn escolher_origem(atual: &Keepd, candidatos: Vec<Retrato>) -> Option<Retrato> {
    candidatos
        .into_iter()
        .filter(|r| !r.keepd.mesmo(atual) && !r.abas.is_empty())
        .max_by_key(|r| r.gravado_ms)
}

fn candidatos() -> Vec<Retrato> {
    [ARQUIVO, ANTERIOR].iter().filter_map(|n| crate::ler::<Retrato>(&crate::pasta().join(n))).collect()
}

/// A ordem de criação: por workspace (na ordem do retrato), a aba-mãe antes
/// dos painéis dela (por profundidade na árvore), depois pelo número.
pub fn ordem(r: &Retrato) -> Vec<&AbaGuardada> {
    let por_aba: HashMap<(&str, u32), &AbaGuardada> = r.abas.iter().map(|a| ((a.workspace.as_str(), a.aba), a)).collect();
    let profundidade = |a: &AbaGuardada| {
        let (mut n, mut atual) = (0, a);
        while atual.split_of != 0 && n < 32 {
            match por_aba.get(&(atual.workspace.as_str(), atual.split_of)) {
                Some(m) => {
                    atual = m;
                    n += 1;
                }
                None => break,
            }
        }
        n
    };
    let ws = |a: &AbaGuardada| r.workspaces.iter().position(|w| *w == a.workspace).unwrap_or(usize::MAX);
    let mut abas: Vec<&AbaGuardada> = r.abas.iter().collect();
    abas.sort_by_key(|a| (ws(a), profundidade(a), a.aba));
    abas
}

/// Restaura. `so_abas`: só a primeira fase. `seco`: diz o que faria.
pub fn restaurar(so_abas: bool, seco: bool) -> Result<Resumo, String> {
    let Some(_trava) = crate::Trava::pegar(".restaurar.lock") else {
        return Ok(Resumo { motivo: "outra restauração em andamento".into(), ..Default::default() });
    };
    let amb = Ambiente::do_sistema();
    let lista = daemon::listar()?;
    let atual = retrato::keepd_da_lista(&lista, &amb);
    let mut reg = match registro() {
        Some(r) if r.keepd.mesmo(&atual) => r,
        _ => Registro { keepd: atual.clone(), ..Default::default() },
    };
    if reg.feito {
        return Ok(Resumo { motivo: "já restaurado neste keepd".into(), ..Default::default() });
    }
    let todos = candidatos();
    let origem = match &reg.origem {
        Some(o) => todos.into_iter().find(|r| r.keepd.mesmo(o)),
        None => escolher_origem(&atual, todos),
    };
    let Some(origem) = origem else {
        if !seco {
            reg.abas_feitas = true;
            reg.feito = true;
            grava_registro(&reg);
        }
        return Ok(Resumo { motivo: "nada a restaurar".into(), ..Default::default() });
    };
    let mut resumo = Resumo {
        origem: Some(format!("keepd {} de {}", origem.keepd.pid, origem.keepd.inicio_ms)),
        ..Default::default()
    };
    if seco {
        for a in ordem(&origem) {
            resumo.falhas.push(format!(
                "[seco] {}#{} em {}{}{}",
                a.workspace,
                a.aba,
                a.cwd,
                if a.split_of != 0 { format!(", painel de #{}", a.split_of) } else { String::new() },
                a.ia.as_ref().map(|i| format!(", {} {}", i.agente, i.conversa)).unwrap_or_default()
            ));
        }
        resumo.motivo = "seco".into();
        return Ok(resumo);
    }
    reg.origem = Some(origem.keepd.clone());
    grava_registro(&reg);

    if !reg.abas_feitas {
        resumo.abas = recria_abas(&origem, &lista, &mut reg, &mut resumo.falhas);
        devolve_nomes(&amb, &atual, &origem, &reg);
        reg.abas_feitas = true;
        grava_registro(&reg);
        resumo.criadas = reg.criadas.clone();
    }
    if so_abas {
        resumo.motivo = "abas recriadas; as conversas seguem".into();
        return Ok(resumo);
    }
    resumo.conversas = retoma_conversas(&origem, &mut reg, &mut resumo.falhas);
    reg.feito = true;
    grava_registro(&reg);
    resumo.motivo = "restaurado".into();
    Ok(resumo)
}

/// As conversas que já rodam no keepd atual: a aba delas não é criada de novo.
fn conversas_vivas(lista: &daemon::Retrato) -> HashSet<String> {
    let contas = keep_ia::contas::listar(false);
    keep_ia::abas::das_abas(lista, &contas).into_iter().filter_map(|i| i.conversa).collect()
}

fn recria_abas(origem: &Retrato, lista: &daemon::Retrato, reg: &mut Registro, falhas: &mut Vec<String>) -> usize {
    let vivas = conversas_vivas(lista);
    let mut novas: HashMap<(String, u32), u32> =
        reg.criadas.iter().map(|c| ((c.workspace.clone(), c.origem), c.aba)).collect();
    let mut feitas = 0;
    // Os painéis que flutuavam voltam a flutuar depois que a aba inteira voltou: antes disso o painel que fica na
    // divisão podia ainda não existir, e o keepd recusa deixar uma aba toda flutuando.
    let mut flutuantes: Vec<(String, u32, crate::Flutuante)> = Vec::new();
    for a in ordem(origem) {
        let chave = (a.workspace.clone(), a.aba);
        if novas.contains_key(&chave) {
            continue;
        }
        if a.ia.as_ref().is_some_and(|i| vivas.contains(&i.conversa)) {
            continue; // a conversa já está de pé numa aba deste keepd
        }
        let cwd = Some(a.cwd.as_str()).filter(|c| !c.is_empty() && Path::new(c).is_dir());
        let mae = (a.split_of != 0).then(|| novas.get(&(a.workspace.clone(), a.split_of)).copied()).flatten();
        let (cols, rows) = (a.cols.max(20), a.rows.max(5));
        let criada = match mae {
            Some(m) => crate::daemon::nova_aba(&a.workspace, cwd, cols, rows, m, a.split_dir)
                .or_else(|_| crate::daemon::nova_aba(&a.workspace, cwd, cols, rows, 0, 0)),
            None => crate::daemon::nova_aba(&a.workspace, cwd, cols, rows, 0, 0),
        };
        match criada {
            Ok(aba) => {
                novas.insert(chave, aba);
                reg.criadas.push(Criada { workspace: a.workspace.clone(), origem: a.aba, aba });
                grava_registro(reg);
                feitas += 1;
                if let Some(f) = a.flutuante {
                    flutuantes.push((a.workspace.clone(), aba, f));
                }
            }
            Err(e) => falhas.push(format!("{}#{}: {e}", a.workspace, a.aba)),
        }
    }
    for (ws, aba, f) in flutuantes {
        if let Err(e) = crate::daemon::flutua(&ws, aba, f.para_o_keepd()) {
            falhas.push(format!("{ws}#{aba}: o painel não voltou a flutuar ({e})"));
        }
    }
    feitas
}

/// O nome que a pessoa deu a cada aba volta para o app (`names.json`, do keepd atual).
fn devolve_nomes(amb: &Ambiente, atual: &Keepd, origem: &Retrato, reg: &Registro) {
    let nomes: Vec<(String, u32, String)> = reg
        .criadas
        .iter()
        .filter_map(|c| {
            let a = origem.abas.iter().find(|a| a.workspace == c.workspace && a.aba == c.origem)?;
            Some((c.workspace.clone(), c.aba, a.nome.clone().filter(|_| a.split_of == 0)?))
        })
        .collect();
    crate::nomear_no_app(amb, atual.socket_nasceu, &nomes, false);
}

fn retoma_conversas(origem: &Retrato, reg: &mut Registro, falhas: &mut Vec<String>) -> usize {
    let contas = keep_ia::contas::listar(false);
    let mut feitas = 0;
    let criadas = reg.criadas.clone();
    for c in &criadas {
        let Some(a) = origem.abas.iter().find(|a| a.workspace == c.workspace && a.aba == c.origem) else { continue };
        let Some(ia) = &a.ia else { continue };
        if reg.ias.contains(&ia.conversa) {
            continue;
        }
        reg.ias.push(ia.conversa.clone());
        grava_registro(reg);
        if a.adormecida {
            // Saiu da memória antes do reinício: segue assim até a aba ser mostrada.
            crate::adormecer::registrar(&reg.keepd, &c.workspace, c.aba, ia.clone(), a.nome_posto.clone());
            continue;
        }
        match retoma(&c.workspace, c.aba, ia, &contas, "restauração das abas (keep restauro)") {
            Ok(()) => feitas += 1,
            Err(e) => falhas.push(format!("{}#{} ({} {}): {e}", c.workspace, c.aba, ia.agente, ia.conversa)),
        }
    }
    feitas
}

/// A linha que retoma a conversa, como o `keep ia trocar` a monta: o programa
/// pelo caminho, os parâmetros da aba, a conta dela e a pasta presa do
/// workspace (confinar).
/// `trava`: a conta nunca abre o Remote Control (`keep_ia::remote_control`), e sem como pôr a trava o Claude não sobe.
pub fn subida(ws: &str, ia: &Ia, programa: String, conversa: &str, contas: &[keep_ia::contas::Conta], trava: bool) -> Result<Subida, String> {
    let mut args = Vec::new();
    if ia.agente == "codex" {
        args.push("resume".to_string());
        args.push(conversa.to_string());
        args.extend(ia.parametros.iter().cloned());
    } else {
        args.extend(if trava { keep_ia::remote_control::travar(&ia.parametros)? } else { ia.parametros.clone() });
        args.push("--resume".into());
        args.push(conversa.to_string());
    }
    let mut definir = Vec::new();
    if !ia.conta.is_empty() {
        if let Some(conta) = keep_ia::contas::achar(contas, &ia.conta) {
            if let Ok(vars) = keep_ia::contas::ambiente(conta) {
                definir.extend(vars);
            }
        }
        definir.push(("KEEP_IA_ESCOLHA".to_string(), ia.conta.clone()));
    }
    let (programa, args) = keep_ia::confinar::envolve(ws, programa, args);
    Ok(Subida {
        programa,
        args,
        definir,
        tirar: ["CLAUDE_SECURESTORAGE_CONFIG_DIR", "CODEX_HOME", "KEEP_IA_ESCOLHA", "CLAUDE_KIT_CONTA"]
            .iter()
            .map(|s| s.to_string())
            .collect(),
        pasta: None,
    })
}

/// A conversa `ia` volta na aba `ws`#`tab`. `por`: a rotina que a traz, para o registro da escolha da aba.
pub(crate) fn retoma(ws: &str, tab: u32, ia: &Ia, contas: &[keep_ia::contas::Conta], por: &str) -> Result<(), String> {
    let mut ia = ia.clone();
    if ia.agente == "codex" {
        // A conversa do Codex volta na conta dela, e sem ela (não dita, ou que saiu do Keep) na principal, o `~/.codex`
        // (`subida`): desligada no rodapé, não volta (`keep_ia::uso::usavel`); nada é digitado, e a hibernada segue
        // hibernada.
        let conta = keep_ia::contas::achar(contas, &ia.conta).map_or("gpt:principal", |c| c.order_key.as_str());
        keep_ia::trocar::conferir_ligada(contas, conta).map_err(|r| r.detalhe)?;
    } else {
        ia.conta = escolha_ao_subir(&ia.conta, contas, &keep_ia::uso::disponiveis_de(contas), &keep_ia::uso::com_folga_de(contas));
    }
    let ia = &ia;
    let (programa, conversa) = if ia.agente == "codex" {
        let p = keep_ia::programas::codex().ok_or("o Codex não está instalado")?;
        (p, ia.conversa.clone())
    } else {
        let p = keep_ia::programas::claude().ok_or("o Claude Code não está instalado")?;
        let id = keep_ia::sessoes::continuacao(&ia.conversa);
        if !keep_ia::sessoes::conversa_claude_existe(&id) {
            return Err("a conversa não está mais em disco".into());
        }
        (p, id)
    };
    let shell = espera_shell(ws, tab).ok_or("a aba não mostrou o prompt")?;
    // O Claude volta no armazém de login da aba (`keep_ia::quente`): só o
    // acesso da conta dela, e a conta troca depois sem sair do Claude. Sem
    // como prepará-lo, volta como antes.
    let armazem = (ia.agente != "codex").then(|| armazem_da_aba(ws, tab, &ia.conta, por)).flatten();
    let trava = match &armazem {
        Some(p) => p.trava,
        None if ia.agente == "codex" => false,
        None => match keep_ia::contas::achar(contas, &ia.conta) {
            Some(c) => keep_ia::remote_control::protegida(c),
            None => keep_ia::remote_control::do_login(None),
        },
    };
    let mut s = subida(ws, ia, programa.to_string_lossy().into_owned(), &conversa, contas, trava)?;
    if let Some(p) = armazem {
        s.definir.retain(|(n, _)| n != keep_ia::quente::VAR);
        s.definir.insert(0, (keep_ia::quente::VAR.into(), p.pasta.to_string_lossy().into_owned()));
    }
    let texto = linha::linha(linha::sintaxe(&shell), &s);
    match keep_ia::trocar::digita(ws, tab, &texto, true) {
        Ok(true) => {}
        Ok(false) => return Err("a linha não apareceu na tela".into()),
        Err(r) => return Err(r.json().to_string()),
    }
    espera_subir(ws, tab, &ia.agente);
    Ok(())
}

/// A escolha com que o Claude volta: a conta presa da aba, salvo quando ela está no limite pela última medição
/// (fora de `livres`) e outra do Claude tem folga de verdade (`com_folga`, medida há pouco); aí a aba volta seguindo a
/// ordem, na primeira com folga da fila (pedido de 12/11/2026: a aba acordada numa conta com o limite estourado já
/// abre na próxima da lista). Uma outra sem medição não a tira da conta dela (05/12/2026). Desligada no rodapé, a
/// conta não a recebe de volta: ela volta seguindo a ordem, como a sincronização a tiraria dali (`keep_ia::uso::usavel`).
fn escolha_ao_subir(escolha: &str, contas: &[keep_ia::contas::Conta], livres: &[String], com_folga: &[String]) -> String {
    use keep_ia::contas::Motor;
    let Some(c) = (escolha != keep_ia::abas::SEGUIR_ORDEM && escolha.starts_with("claude:"))
        .then(|| keep_ia::contas::achar(contas, escolha))
        .flatten()
    else {
        return escolha.to_string();
    };
    if !keep_ia::uso::usavel(c, None) {
        return keep_ia::abas::SEGUIR_ORDEM.to_string();
    }
    let outra_livre = contas.iter().any(|o| o.engine == Motor::Claude && o.roda && o.key != c.key && com_folga.contains(&o.key));
    if !livres.contains(&c.key) && outra_livre { keep_ia::abas::SEGUIR_ORDEM.to_string() } else { escolha.to_string() }
}

/// O armazém de login da aba `ws`#`tab` para o Claude que volta nela, com a
/// escolha que ela tinha (seguir a ordem, ou uma conta do Claude).
fn armazem_da_aba(ws: &str, tab: u32, conta: &str, por: &str) -> Option<keep_ia::quente::Preparada> {
    let r = daemon::listar().ok()?;
    let shell = keep_ia::vinculo::vincular(&r).get(&(ws.to_string(), tab))?.shell;
    let escolha = conta.starts_with("claude:").then_some(conta);
    keep_ia::quente::preparar(ws, shell, escolha, None, por).ok()
}

/// O shell da aba parou no prompt (algo na tela, nada rodando, duas leituras iguais). Devolve o nome dele.
pub(crate) fn espera_shell(ws: &str, tab: u32) -> Option<String> {
    let mut anterior = String::new();
    daemon::espera(Duration::from_secs(20), Duration::from_millis(300), || {
        let l = daemon::listar().ok()?;
        let a = l.aba(ws, tab)?;
        let tela = daemon::tela(ws, tab).ok()?;
        let pronto = !a.info.busy && !tela.trim().is_empty() && tela == anterior;
        anterior = tela;
        pronto.then(|| a.info.command.clone())
    })
}

/// Espera a IA da aba subir e, no Claude, responde por ela a pergunta de confiança na pasta que ele faz ao
/// abrir numa pasta nova (como faria a pessoa que a abriu). A pergunta vem depois de o Claude já estar na frente:
/// quem a responde é o mesmo do app (`keep ia confiar`), que espera vê-la e para quando o prompt aparece.
fn espera_subir(ws: &str, tab: u32, agente: &str) {
    let contas = keep_ia::contas::listar(false);
    let subiu = daemon::espera(ESPERA_IA, Duration::from_millis(500), || {
        let l = daemon::listar().ok()?;
        keep_ia::abas::das_abas(&l, &contas).into_iter().find(|i| i.workspace == ws && i.aba == tab && i.agente == agente)
    });
    if agente != "claude" || subiu.is_none() {
        return;
    }
    let shell = daemon::listar().ok().and_then(|l| l.aba(ws, tab).map(|a| a.info.shell_pid)).filter(|p| *p != 0);
    if let Some(shell) = shell {
        keep_ia::confiar::cli(&[shell.to_string()]);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn conta(engine: keep_ia::contas::Motor, ap: &str, key: &str) -> keep_ia::contas::Conta {
        keep_ia::contas::Conta {
            engine,
            key: key.into(),
            alias: ap.into(),
            aliases: vec![ap.into()],
            email: None,
            plan: None,
            is_active: false,
            is_preferred: false,
            warning: None,
            order_key: engine.chave(ap),
            has_token: true,
            armazens: vec![],
            token: None,
            roda: true,
            weekly_cap: None,
            off: false,
            fable_off: false,
        }
    }

    #[test]
    fn a_conta_presa_no_limite_volta_seguindo_a_ordem() {
        use keep_ia::contas::Motor::{Claude, Codex};
        let contas = [conta(Claude, "ana", "u-1"), conta(Claude, "bia", "u-2"), conta(Codex, "principal", "g-1")];
        let livres = |k: &[&str]| k.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // A Ana no limite, a Bia com folga: volta pela ordem, que a leva à Bia.
        assert_eq!(escolha_ao_subir("claude:ana", &contas, &livres(&["u-2"]), &livres(&["u-2"])), "claude:ordem");
        // A Bia sem medição (fora da folga de verdade): fica na Ana, onde a pessoa a pôs.
        assert_eq!(escolha_ao_subir("claude:ana", &contas, &livres(&["u-2"]), &livres(&[])), "claude:ana");
        // A Ana livre: fica na Ana.
        assert_eq!(escolha_ao_subir("claude:ana", &contas, &livres(&["u-1", "u-2"]), &livres(&["u-1", "u-2"])), "claude:ana");
        // Nenhuma outra do Claude com folga (o GPT não conta): fica onde a pessoa a pôs.
        assert_eq!(escolha_ao_subir("claude:ana", &contas, &livres(&["g-1"]), &livres(&["g-1"])), "claude:ana");
        // Quem segue a ordem, o GPT e uma conta que o Keep não tem: como estão.
        assert_eq!(escolha_ao_subir("claude:ordem", &contas, &livres(&[]), &livres(&[])), "claude:ordem");
        assert_eq!(escolha_ao_subir("gpt:principal", &contas, &livres(&["u-2"]), &livres(&["u-2"])), "gpt:principal");
        assert_eq!(escolha_ao_subir("claude:ninguem", &contas, &livres(&["u-2"]), &livres(&["u-2"])), "claude:ninguem");
    }

    #[test]
    fn a_conversa_numa_conta_desligada_nao_volta_nela() {
        use keep_ia::contas::Motor::{Claude, Codex};
        let mut ana = conta(Claude, "ana", "u-1");
        (ana.off, ana.fable_off) = (true, true);
        let mut gpt = conta(Codex, "principal", "g-1");
        gpt.off = true;
        let contas = [ana, conta(Claude, "bia", "u-2"), gpt];
        let todas = |k: &[&str]| k.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // O Claude preso na Ana, desligada: volta seguindo a ordem, mesmo com a Ana livre e nenhuma outra com folga.
        assert_eq!(escolha_ao_subir("claude:ana", &contas, &todas(&["u-1"]), &todas(&["u-1"])), "claude:ordem");
        // O Codex na conta dele, desligada (dita, ou a principal: sem conta dita, ou com uma que saiu do Keep): não
        // volta, e nada é digitado na aba (a recusa vem antes do daemon, que este teste não tem).
        let codex = |conta: &str| Ia { agente: "codex".into(), conversa: "t-1".into(), conta: conta.into(), parametros: vec![] };
        for escolha in ["gpt:principal", "", "gpt:que-saiu"] {
            let e = retoma("W", 1, &codex(escolha), &contas, "teste").unwrap_err();
            assert!(e.starts_with("A IA·3 está desligada no rodapé"), "{escolha:?}: {e}");
        }
    }

    fn aba(ws: &str, n: u32, mae: u32) -> AbaGuardada {
        AbaGuardada {
            workspace: ws.into(), aba: n, cwd: "/".into(), split_of: mae, split_dir: if mae != 0 { 1 } else { 0 },
            flutuante: None, cols: 80, rows: 24, nome: None, ia: None, adormecida: false, nome_posto: None,
        }
    }

    fn retrato(k: u64, abas: Vec<AbaGuardada>) -> Retrato {
        Retrato {
            versao: 1, gravado_ms: k, keepd: Keepd { pid: k as u32, inicio_ms: k, socket_nasceu: None },
            workspaces: vec!["B".into(), "A".into()], abas,
        }
    }

    #[test]
    fn a_mae_vem_antes_do_painel_e_os_workspaces_na_ordem() {
        let r = retrato(1, vec![aba("A", 1, 0), aba("B", 3, 2), aba("B", 2, 5), aba("B", 5, 0), aba("B", 9, 77)]);
        let o: Vec<(&str, u32)> = ordem(&r).iter().map(|a| (a.workspace.as_str(), a.aba)).collect();
        // B primeiro (ordem do retrato); 5 (solta) e 9 (mãe que não está no retrato), depois 2, depois 3
        assert_eq!(o, vec![("B", 5), ("B", 9), ("B", 2), ("B", 3), ("A", 1)]);
    }

    #[test]
    fn origem_e_o_mais_novo_de_outro_keepd_com_abas() {
        let atual = Keepd { pid: 3, inicio_ms: 3, socket_nasceu: None };
        let vazio = retrato(2, vec![]);
        let velho = retrato(1, vec![aba("A", 1, 0)]);
        let do_atual = retrato(3, vec![aba("A", 1, 0)]);
        assert_eq!(escolher_origem(&atual, vec![vazio, velho.clone(), do_atual]).map(|r| r.gravado_ms), Some(1));
        let novo = retrato(2, vec![aba("A", 1, 0)]);
        assert_eq!(escolher_origem(&atual, vec![velho, novo]).map(|r| r.gravado_ms), Some(2));
    }

    #[test]
    fn subida_do_claude_e_do_codex() {
        let ia = Ia { agente: "claude".into(), conversa: "c1".into(), conta: String::new(), parametros: vec!["--effort".into(), "max".into()] };
        let s = subida("W", &ia, "/bin/claude".into(), "c2", &[], false).unwrap();
        assert_eq!(s.args, vec!["--effort", "max", "--resume", "c2"]);
        let s = subida("W", &ia, "/bin/claude".into(), "c2", &[], true).unwrap();
        assert_eq!(s.args, vec!["--settings", r#"{"disableRemoteControl":true}"#, "--effort", "max", "--resume", "c2"]);
        let torta = Ia { parametros: vec!["--settings".into(), "/nao/existe.json".into()], ..ia.clone() };
        assert!(subida("W", &torta, "/bin/claude".into(), "c2", &[], true).is_err(), "sem a trava, a conversa não volta");
        assert!(subida("W", &torta, "/bin/claude".into(), "c2", &[], false).is_ok());
        let cx = Ia { agente: "codex".into(), conversa: "t1".into(), conta: "gpt:principal".into(), parametros: vec!["-m".into(), "x".into()] };
        let s = subida("W", &cx, "/bin/codex".into(), "t1", &[], false).unwrap();
        assert_eq!(s.args, vec!["resume", "t1", "-m", "x"]);
        assert!(s.definir.contains(&("KEEP_IA_ESCOLHA".to_string(), "gpt:principal".to_string())));
    }
}
