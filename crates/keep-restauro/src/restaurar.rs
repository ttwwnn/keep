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
use keep_ia::abas::SEGUIR_ORDEM;
use keep_ia::contas::{self, Conta, Motor};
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
        if a.adormecida || a.pausada.is_some() {
            // Saiu da memória antes do reinício: segue assim até a aba ser mostrada. A pausada, sem acordar a conversa
            // nem mandar "continue", até a pessoa a retomar.
            crate::adormecer::registrar(&reg.keepd, &c.workspace, c.aba, ia.clone(), a.nome_posto.clone(), false);
            if let Some(p) = a.pausada.as_ref().filter(|_| a.split_of == 0) {
                let d = keep_proto::DaemonInfo { pid: reg.keepd.pid, started_ms: reg.keepd.inicio_ms };
                let nova = keep_ia::pausa::Pausada {
                    workspace: c.workspace.clone(),
                    aba: c.aba,
                    cortadas: if p.cortadas.contains(&a.aba) { vec![c.aba] } else { Vec::new() },
                    congelados: Vec::new(),
                    ..p.clone()
                };
                keep_ia::pausa::mudar(&d, |abas| abas.push(nova));
            }
            continue;
        }
        let geral = crate::geral::e_geral(&origem.keepd, &c.workspace, c.origem, &ia.conversa);
        match retoma(&c.workspace, c.aba, ia, &contas, geral, "restauração das abas (keep restauro)") {
            Ok(()) => feitas += 1,
            Err(e) if e == keep_ia::uso::AGUARDA_CONTA => {
                crate::adormecer::registrar(&reg.keepd, &c.workspace, c.aba, ia.clone(), a.nome_posto.clone(), true);
            }
            Err(e) => falhas.push(format!("{}#{} ({} {}): {e}", c.workspace, c.aba, ia.agente, ia.conversa)),
        }
    }
    feitas
}

/// A linha que retoma a conversa, como o `keep ia trocar` a monta: o programa
/// pelo caminho, os parâmetros da aba, a conta dela e a pasta presa do
/// workspace (confinar). O Claude sobe e volta sem o Remote Control, que só entra pelo comando da pessoa
/// (`keep_ia::remote_control`); `trava`: a conta nunca o abre. Sem como pôr o ajuste, o Claude não sobe.
fn subida(ws: &str, ia: &Ia, programa: String, conversa: Option<&str>, mut definir: Vec<(String, String)>, trava: bool) -> Result<Subida, String> {
    let mut args = Vec::new();
    if ia.agente == "codex" {
        if let Some(id) = conversa {
            args.extend(["resume".into(), id.into()]);
        }
        args.extend(ia.parametros.iter().cloned());
    } else {
        args.extend(keep_ia::remote_control::linha(&ia.parametros, trava)?);
        if let Some(id) = conversa {
            keep_ia::remote_control::sem_ponte(id);
            args.extend(["--resume".into(), id.into()]);
        }
    }
    if !ia.conta.is_empty() {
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

/// A mesma subida com conta decidida para pedidos novos e retomadas, sem cair no login global se o preparo falhar.
pub(crate) fn subida_na_conta(
    ws: &str, tab: u32, ia: &Ia, conta: Option<&Conta>, conversa: Option<&str>, por: &str,
) -> Result<Subida, String> {
    let (programa, definir, trava) = if ia.agente == "codex" {
        let p = keep_ia::programas::codex().ok_or("o Codex não está instalado")?;
        let atual = contas::listar(false);
        let chave = conta.map_or("gpt:principal", |c| c.order_key.as_str());
        keep_ia::trocar::conferir_ligada(&atual, chave).map_err(|e| e.detalhe)?;
        let vars = if conta.is_some() {
            let c = contas::achar(&atual, chave).ok_or("a conta do Codex não está mais no Keep")?;
            contas::ambiente(c).map_err(|_| "o Codex não tem login nesta conta")?
        } else {
            Vec::new()
        };
        (p, vars, false)
    } else {
        let p = keep_ia::programas::claude().ok_or("o Claude Code não está instalado")?;
        let conta = conta.ok_or("a conta do Claude não está no Keep")?;
        let r = daemon::listar()?;
        let shell = keep_ia::vinculo::vincular(&r).get(&(ws.to_string(), tab)).ok_or("a aba não tem shell")?.shell;
        let preparada = keep_ia::quente::preparar(ws, shell, Some(&ia.conta), Some(conta), por).map_err(|e| e.detalhe)?;
        if !conta.e(&preparada.conta) {
            return Err("o login desta aba não pôde mudar para a conta escolhida".into());
        }
        // A conversa volta na conta da aba sem a pergunta do Claude Code de copiá-la para ela; sem como passá-la, a
        // pergunta fica para a pessoa.
        if let Some(id) = conversa {
            let _ = keep_ia::dono_da_conversa::passar(id, &preparada.pasta);
        }
        (p, vec![(keep_ia::quente::VAR.into(), preparada.pasta.to_string_lossy().into_owned())], preparada.trava)
    };
    subida(ws, ia, programa.to_string_lossy().into_owned(), conversa, definir, trava)
}

/// Onde uma conversa volta.
pub(crate) struct Destino {
    /// `None`: o Codex, sem conta dele no Keep.
    conta: Option<Conta>,
    /// A conta veio da ordem: a aba segue nela.
    pela_ordem: bool,
    /// Os parâmetros dela nessa conta.
    parametros: Vec<String>,
}

/// Em que conta a conversa `ia` volta agora. A escolhida à mão (enquanto dormia, ou a em que estava presa) a recebe
/// ligada, e no limite dela a conversa espera ele voltar (`AGUARDA_CONTA`), sem ir sozinha para outra (pedido de
/// 13/12/2026); desligada, ou sem escolha, a conversa segue a ordem sozinha (pedido de 10/12/2026).
pub(crate) fn destino(ia: &Ia, contas: &[Conta], geral: bool) -> Result<Destino, String> {
    let agora = crate::agora_ms() as f64 / 1000.0;
    let mede = |c: &Conta, serve: &dyn Fn(&keep_ia::uso::Linha) -> bool| {
        keep_ia::uso::em_cache_de(std::slice::from_ref(c)).first().is_some_and(serve)
    };
    let fable = ia.parametros.iter().enumerate().filter_map(|(i, arg)| {
        arg.strip_prefix("--model=").or_else(|| (arg == "--model").then(|| ia.parametros.get(i + 1).map(String::as_str)).flatten())
    }).any(|m| keep_ia::modelos::familia(m) == Some("fable"));
    let escolhida = ia.para.as_deref().filter(|p| *p != SEGUIR_ORDEM)
        .and_then(|chave| contas::achar(contas, chave))
        .filter(|c| c.roda && keep_ia::uso::usavel(c, None));
    // A conta escolhida pela pessoa é soberana (pedido de 13/12/2026): nem o limite, o ritmo, o teto da semanal ou a folga
    // maior de outra a tiram. Pedir a ordem ao dormir desfaz o vínculo. Na escolhida à mão o modelo acompanha a conta:
    // basta a cota de um deles.
    let trabalha = |c: &Conta| {
        mede(c, &|l| match c.engine {
            Motor::Claude if geral => l.claude_com_cota(agora, false) || l.claude_com_cota(agora, true),
            Motor::Claude => l.trabalha(agora, false) || l.trabalha(agora, true),
            _ => l.disponivel_para(agora, false),
        })
    };
    let presa = (ia.para.is_none() && ia.agente == "claude" && ia.conta != SEGUIR_ORDEM)
        .then(|| contas::achar(contas, &ia.conta))
        .flatten()
        .filter(|c| c.engine == Motor::Claude && c.roda && keep_ia::uso::usavel(c, None));
    let mut pela_ordem = false;
    let conta = if let Some(c) = escolhida.or(presa) {
        if ia.agente != "codex" && !trabalha(c) {
            return Err(keep_ia::uso::AGUARDA_CONTA.into());
        }
        Some(c.clone())
    } else if ia.agente == "codex" {
        let c = contas::achar(contas, &ia.conta).or_else(|| contas::achar(contas, "gpt:principal"));
        keep_ia::trocar::conferir_ligada(contas, c.map_or("gpt:principal", |c| c.order_key.as_str())).map_err(|e| e.detalhe)?;
        c.cloned()
    } else {
        // A conversa que acorda já está em curso: o Claude Pro fica para aba nova (pedido de 18/12/2026).
        let em_curso: Vec<Conta> = contas::para_conversa_em_curso(contas).cloned().collect();
        let c = keep_ia::uso::conta_ao_subir(&em_curso, fable, geral).ok_or(keep_ia::uso::AGUARDA_CONTA)?;
        pela_ordem = c.engine == Motor::Claude;
        Some(c)
    };
    let mut parametros = ia.parametros.clone();
    // A conta com o Fable desligado, ou só com a cota dele no fim, não sobe nele: a conversa volta no que o substitui.
    // shortcut: o substituto é o primeiro de Opus, Sonnet e Haiku, sem olhar a lista de modelos do settings.json.
    let sem_o_fable = |c: &Conta| {
        !keep_ia::uso::usavel(c, Some(true)) || mede(c, &|l| !l.claude_com_cota(agora, true) && l.claude_com_cota(agora, false))
    };
    if fable && conta.as_ref().is_some_and(|c| c.engine == Motor::Claude && sem_o_fable(c)) {
        let outros = ["opus", "sonnet", "haiku"].map(String::from);
        parametros.insert(0, ia.agente.clone());
        parametros = keep_ia::modelos::linha_com_modelo(&parametros, Some(&outros), None, None).split_off(1);
    }
    Ok(Destino { conta, pela_ordem, parametros })
}

/// A conversa `ia` volta na aba `ws`#`tab`. `por`: a rotina que a traz, para o registro da escolha da aba.
pub(crate) fn retoma(ws: &str, tab: u32, ia: &Ia, contas: &[Conta], geral: bool, por: &str) -> Result<(), String> {
    let Destino { conta, pela_ordem, parametros } = destino(ia, contas, geral)?;
    let motor = conta.as_ref().map_or(Motor::Codex, |c| c.engine);
    let mudando_motor = ia.agente == "claude" && motor == Motor::Codex;
    let conversa = if ia.agente == "claude" { keep_ia::sessoes::continuacao(&ia.conversa) } else { ia.conversa.clone() };
    let mut chave_hist = None;
    let contexto = if let Some(gpt) = conta.as_ref().filter(|_| mudando_motor) {
        let dados = daemon::listar()?;
        let aba = dados.aba(ws, tab).ok_or("a aba não existe mais")?;
        chave_hist = Some(keep_ia::historico::chave(&dados, ws, tab));
        keep_ia::contexto::criar(
            "claude", &conversa, &ia.conta, &gpt.order_key, Path::new(&aba.info.cwd),
            &keep_ia::caminhos::estado().join("contextos"), &[keep_ia::caminhos::claude()],
        )?
    } else {
        if motor == Motor::Claude && !keep_ia::sessoes::conversa_claude_existe(&conversa) {
            return Err("a conversa não está mais em disco".into());
        }
        None
    };
    let mut destino = Ia { parametros, ..ia.clone() };
    destino.agente = motor.programa().into();
    if let Some(c) = &conta {
        destino.conta = if pela_ordem { SEGUIR_ORDEM.into() } else { c.order_key.clone() };
    }
    if mudando_motor {
        destino.parametros.clear();
    }
    let shell = espera_shell(ws, tab).ok_or("a aba não mostrou o prompt")?;
    let mut s = subida_na_conta(ws, tab, &destino, conta.as_ref(), (!mudando_motor).then_some(conversa.as_str()), por)?;
    if motor == Motor::Claude && s.pasta.is_none() {
        s.pasta = daemon::listar().ok().and_then(|d| d.aba(ws, tab).and_then(|a| keep_ia::caminhos::fora_da_casa(&a.info.cwd)));
    }
    (s.programa, s.args) = keep_ia::contexto::envolve(s.programa, s.args, contexto.as_deref());
    let texto = linha::linha(linha::sintaxe(&shell), &s);
    match keep_ia::trocar::digita(ws, tab, &texto, true) {
        Ok(true) => {}
        Ok(false) => return Err("a linha não apareceu na tela".into()),
        Err(r) => return Err(r.json().to_string()),
    }
    if let Some(chave) = chave_hist {
        keep_ia::historico::anota(&chave, |h| {
            h.claude = Some(conversa);
            h.parametros.insert("claude".into(), ia.parametros.clone());
        });
    }
    espera_subir(ws, tab, &destino.agente);
    Ok(())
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
            minutes_per_percent: None,
            off: false,
            fable_off: false,
        }
    }

    #[test]
    fn a_conversa_numa_conta_desligada_nao_volta_nela() {
        use keep_ia::contas::Motor::{Claude, Codex};
        let mut ana = conta(Claude, "ana", "u-1");
        (ana.off, ana.fable_off) = (true, true);
        let mut gpt = conta(Codex, "principal", "g-1");
        gpt.off = true;
        let contas = [ana, conta(Claude, "bia", "u-2"), gpt];
        let claude = Ia { agente: "claude".into(), conversa: "c-1".into(), conta: "claude:ana".into(), ..Ia::default() };
        assert_eq!(retoma("W", 1, &claude, &[], false, "teste").unwrap_err(), keep_ia::uso::AGUARDA_CONTA);
        // A escolhida à mão e desligada (ou que saiu do Keep) não prende a conversa: ela segue a ordem (10/12/2026).
        for escolha in ["claude:ana", "claude:que-saiu"] {
            let presa = Ia { para: Some(escolha.into()), ..claude.clone() };
            assert_eq!(retoma("W", 1, &presa, &contas[..1], false, "teste").unwrap_err(), keep_ia::uso::AGUARDA_CONTA, "{escolha}");
        }
        // O Codex na conta dele, desligada (dita, ou a principal: sem conta dita, ou com uma que saiu do Keep): não
        // volta, e nada é digitado na aba (a recusa vem antes do daemon, que este teste não tem).
        let codex = |conta: &str| Ia { agente: "codex".into(), conversa: "t-1".into(), conta: conta.into(), ..Ia::default() };
        for escolha in ["gpt:principal", "", "gpt:que-saiu"] {
            let e = retoma("W", 1, &codex(escolha), &contas, false, "teste").unwrap_err();
            assert!(e.starts_with("A IA·3 está desligada no rodapé"), "{escolha:?}: {e}");
        }
    }

    #[test]
    fn a_conversa_no_fable_nao_sobe_nele_numa_conta_sem_o_fable() {
        use keep_ia::contas::Motor::Claude;
        let mut ana = conta(Claude, "ana", "u-1");
        let ia = Ia {
            agente: "claude".into(),
            para: Some("claude:ana".into()),
            parametros: vec!["--model".into(), "fable".into(), "--effort".into(), "max".into()],
            ..Ia::default()
        };
        assert_eq!(destino(&ia, &[ana.clone()], false).unwrap().parametros, ia.parametros);
        ana.fable_off = true;
        assert_eq!(destino(&ia, &[ana], false).unwrap().parametros, ["--model", "opus", "--effort", "max"]);
    }

    fn aba(ws: &str, n: u32, mae: u32) -> AbaGuardada {
        AbaGuardada {
            workspace: ws.into(), aba: n, cwd: "/".into(), split_of: mae, split_dir: if mae != 0 { 1 } else { 0 },
            flutuante: None, cols: 80, rows: 24, nome: None, ia: None, adormecida: false, nome_posto: None, pausada: None,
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
        let ia = Ia { agente: "claude".into(), parametros: vec!["--effort".into(), "max".into()], ..Ia::default() };
        // O Remote Control só pelo comando da pessoa: sem ele na subida, em toda conta; a protegida leva também a trava.
        let s = subida("W", &ia, "/bin/claude".into(), Some("c2"), vec![], false).unwrap();
        assert_eq!(s.args, vec!["--settings", r#"{"remoteControlAtStartup":false}"#, "--effort", "max", "--resume", "c2"]);
        let s = subida("W", &ia, "/bin/claude".into(), Some("c2"), vec![], true).unwrap();
        let travada = r#"{"disableRemoteControl":true,"remoteControlAtStartup":false}"#;
        assert_eq!(s.args, vec!["--settings", travada, "--effort", "max", "--resume", "c2"]);
        let torta = Ia { parametros: vec!["--settings".into(), "/nao/existe.json".into()], ..ia.clone() };
        assert!(subida("W", &torta, "/bin/claude".into(), Some("c2"), vec![], true).is_err(), "sem a trava, a conversa não volta");
        assert!(subida("W", &torta, "/bin/claude".into(), Some("c2"), vec![], false).is_err(), "nem sem o ajuste");
        let cx = Ia { agente: "codex".into(), conta: "gpt:principal".into(), parametros: vec!["-m".into(), "x".into()], ..Ia::default() };
        let s = subida("W", &cx, "/bin/codex".into(), Some("t1"), vec![], false).unwrap();
        assert_eq!(s.args, vec!["resume", "t1", "-m", "x"]);
        assert!(s.definir.contains(&("KEEP_IA_ESCOLHA".to_string(), "gpt:principal".to_string())));
        assert_eq!(subida("W", &cx, "/bin/codex".into(), None, vec![], false).unwrap().args, ["-m", "x"], "trocar de motor não retoma um ID do Claude no Codex");
    }
}
