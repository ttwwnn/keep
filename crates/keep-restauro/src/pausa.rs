//! `keep pausar W [N]` e `keep retomar W [N]` (docs/restauro.md, "Pausar uma aba e um workspace"): a aba deixa de
//! gastar e de fazer qualquer coisa, nada se perde, e ao retomar segue de onde parou. Sem `N`, o workspace inteiro (a
//! aba geral por último); o retomar do workspace solta só o que a pausa dele parou.
//!
//! O registro e o congelar são do `keep_ia::pausa`; aqui, o Esc no turno em curso, a espera do prompt, o "continue"
//! do retomar e a rodada do `keep continuar` (`manter`), que solta o que a pessoa fechou e para de novo o que subiu na
//! aba pausada (o Claude que a troca de conta pedida por ela reabriu).

use std::time::Duration;

use keep_ia::daemon;
use keep_ia::pausa::{self, POR_ABA, POR_WORKSPACE, Pausada};
use serde_json::{Value, json};

const REGISTRO: &str = "pausa.log";
/// A mensagem do retomar à conversa cujo turno a pausa cortou.
pub const MSG_RETOMADA: &str =
    "continue: a pessoa tinha pausado esta aba no meio do trabalho e acabou de retomá-la; siga exatamente de onde parou.";
/// Quanto a pausa espera o turno cortado pelo Esc voltar ao prompt antes de parar a aba assim mesmo.
const ESPERA_ESC: Duration = Duration::from_secs(3);
/// Quanto a pausa pedida espera uma troca de conta da aba acabar.
const ESPERA_TROCA: Duration = Duration::from_secs(30);
/// Quanto o "continue" do retomar espera a conversa de volta à caixa (a hibernada sobe do zero).
const ESPERA_CAIXA: Duration = Duration::from_secs(120);

fn registrar(texto: &str) {
    use std::io::Write;
    let _ = std::fs::create_dir_all(crate::pasta());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(crate::pasta().join(REGISTRO)) {
        let _ = writeln!(f, "{}  {texto}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"));
    }
}

/// A aba e os painéis dela.
fn grupo(r: &daemon::Retrato, ws: &str, raiz: u32) -> Vec<daemon::Aba> {
    r.abas.iter().filter(|a| a.ws == ws && !a.info.finished && r.raiz(ws, a.info.id) == raiz).cloned().collect()
}

/// As abas que a pausa pega: a de `aba`, ou todas as do workspace com a aba geral por último (ela coordena as outras, e
/// pode ser quem pediu).
fn raizes(r: &daemon::Retrato, ws: &str, aba: Option<u32>) -> Result<Vec<u32>, String> {
    if let Some(n) = aba {
        r.aba(ws, n).ok_or_else(|| format!("a aba {n} de {ws} não existe"))?;
        return Ok(vec![r.raiz(ws, n)]);
    }
    let mut v: Vec<u32> = r.abas.iter().filter(|a| a.ws == ws && !a.info.finished && a.info.split_of == 0).map(|a| a.info.id).collect();
    if v.is_empty() {
        return Err(format!("o workspace {ws} não tem abas"));
    }
    if let Some(i) = crate::geral::geral_de(ws).and_then(|g| v.iter().position(|&t| t == g)) {
        let g = v.remove(i);
        v.push(g);
    }
    Ok(v)
}

/// A IA da aba está num turno (o pedido em voo gasta): o Claude pela sessão dele, o Codex pela tela. Uma pergunta à
/// vista é da pessoa, e o Esc a responderia.
fn em_turno(ws: &str, tab: u32, agente: &str, pid: u32) -> bool {
    let tela = daemon::tela_vt(ws, tab).ok().map(|vt| keep_ia::tela::as_duas(&vt));
    let situacao = tela.map(|(l, c)| keep_ia::tela::situacao(&keep_ia::tela::programa(agente), &l, &c));
    if matches!(situacao, Some((keep_ia::tela::Estado::Dialogo, _))) {
        return false;
    }
    if agente == "claude" {
        if let Some(s) = keep_ia::sessoes::sessao_claude(pid) {
            return s.status == "busy";
        }
    }
    matches!(situacao, Some((keep_ia::tela::Estado::Ocupada, d)) if d == "trabalhando")
}

/// Para a aba `raiz` de `ws` e os painéis dela. `espera_troca`: quanto esperar a troca de conta em curso na aba (parada
/// no meio, ela ficaria com a conta pela metade).
fn pausar_uma(ws: &str, raiz: u32, por: &str, espera_troca: Duration) -> Result<Value, String> {
    let r = daemon::listar()?;
    let antes = pausa::da_aba(&r, ws, raiz);
    let grupo = grupo(&r, ws, raiz);
    let mut travas = Vec::new();
    for a in &grupo {
        let t = daemon::espera(espera_troca, Duration::from_millis(250), || keep_ia::trocar::trava_da_aba(ws, a.info.id).ok())
            .ok_or_else(|| format!("a conta da aba {} está sendo trocada; tente de novo em instantes", a.info.id))?;
        travas.push(t);
    }
    let mut cortadas = antes.as_ref().map(|p| p.cortadas.clone()).unwrap_or_default();
    let congelados_antes = antes.as_ref().map(|p| p.congelados.clone()).unwrap_or_default();
    let congelados = {
        // O turno em curso para pelo Esc antes: o pedido em voo cai limpo, e a conversa não fica esperando uma resposta
        // que nunca vem. A aba já parada não recebe tecla: ela só chegaria ao retomar.
        if congelados_antes.is_empty() {
            for (w, t, agente, pid) in keep_ia::abas::agentes(&r).into_iter().filter(|(w, t, ..)| w == ws && r.raiz(ws, *t) == raiz) {
                if !em_turno(&w, t, agente, pid) {
                    continue;
                }
                crate::continuar::manda(&w, t, b"\x1b");
                if !cortadas.contains(&t) {
                    cortadas.push(t);
                }
                let _ = daemon::espera(ESPERA_ESC, Duration::from_millis(100), || (!em_turno(&w, t, agente, pid)).then_some(()));
            }
        }
        let shells: Vec<u32> = grupo.iter().map(|a| a.info.shell_pid).collect();
        let c = pausa::congelar(&shells, &congelados_antes);
        if c.is_empty() {
            return Err("o Keep não achou o que parar nesta aba".into());
        }
        c
    };
    // A pausa da aba vale sobre a do workspace: o retomar do workspace não a solta.
    let por = match &antes {
        Some(p) if p.por == POR_ABA => POR_ABA,
        _ => por,
    };
    let nova = Pausada {
        workspace: ws.into(),
        aba: raiz,
        por: por.into(),
        desde_ms: antes.as_ref().map(|p| p.desde_ms).unwrap_or_else(crate::agora_ms),
        cortadas: cortadas.clone(),
        congelados: congelados.clone(),
    };
    pausa::mudar(&r.daemon, |abas| {
        abas.retain(|p| !(p.workspace == ws && p.aba == raiz));
        abas.push(nova);
    });
    drop(travas);
    registrar(&format!("{ws}#{raiz}: pausada ({por}); {} processo(s) parado(s); turno cortado: {cortadas:?}", congelados.len()));
    Ok(json!({ "aba": raiz, "por": por, "cortou": !cortadas.is_empty() }))
}

/// O processo de agora desce do shell de uma destas abas: a aba pede a própria pausa.
#[cfg(unix)]
fn dentro(shells: &[u32]) -> bool {
    let mut p = std::process::id();
    for _ in 0..64 {
        if shells.contains(&p) {
            return true;
        }
        match keep_ia::processos::pai(p) {
            Some(q) if q > 1 && q != p => p = q,
            _ => return false,
        }
    }
    false
}

/// O mesmo `keep` com `args`, solto numa sessão própria: o fim do comando que a aba rodou (o Esc do Claude mata o grupo
/// dele) não o alcança, e a resposta não depende da aba que vai parar.
#[cfg(unix)]
fn destacar(args: &[String]) -> Result<(), String> {
    use std::os::unix::process::CommandExt;
    use std::process::Stdio;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut c = std::process::Command::new(exe);
    c.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    unsafe {
        c.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    c.spawn().map(|_| ()).map_err(|e| format!("não consegui seguir fora da aba: {e}"))
}

pub fn pausar(ws: &str, aba: Option<u32>, destacada: bool) -> Result<Value, String> {
    if cfg!(windows) {
        return Err("a pausa ainda não existe no Windows".into());
    }
    let r = daemon::listar()?;
    if !r.exato {
        return Err("o Keep em uso não diz os processos das abas, e a pausa precisa deles".into());
    }
    let raizes = raizes(&r, ws, aba)?;
    let por = if aba.is_some() { POR_ABA } else { POR_WORKSPACE };
    #[cfg(unix)]
    {
        let shells: Vec<u32> = raizes.iter().flat_map(|&t| grupo(&r, ws, t)).map(|a| a.info.shell_pid).collect();
        if destacada {
            // Fora da árvore da aba antes de parar qualquer coisa: o pai (o `keep` que a aba rodou) já saiu.
            let _ = daemon::espera(Duration::from_secs(5), Duration::from_millis(20), || (!dentro(&shells)).then_some(()));
        } else if dentro(&shells) {
            let mut args = vec!["pausar".to_string(), ws.to_string()];
            args.extend(aba.map(|n| n.to_string()));
            args.push("--destacada".into());
            destacar(&args)?;
            return Ok(json!({ "versao": crate::VERSAO, "ok": true, "destacada": true,
                "feito": "a pausa segue fora desta aba, que para em instantes" }));
        }
    }
    let _trava = crate::Trava::esperar(".pausa.lock", Duration::from_secs(60)).ok_or("outra pausa ou retomada em andamento")?;
    let (mut feitas, mut falhas) = (Vec::new(), Vec::new());
    for raiz in raizes {
        match pausar_uma(ws, raiz, por, ESPERA_TROCA) {
            Ok(v) => feitas.push(v),
            Err(e) => {
                registrar(&format!("{ws}#{raiz}: não pausei: {e}"));
                falhas.push(json!({ "aba": raiz, "erro": e }));
            }
        }
    }
    // O retrato leva a pausa através de um reinício; sem esperar a gravação de 30 s.
    let _ = crate::retrato::gravar();
    Ok(json!({ "versao": crate::VERSAO, "ok": falhas.is_empty(), "pausadas": feitas, "falhas": falhas }))
}

pub fn retomar(ws: &str, aba: Option<u32>) -> Result<Value, String> {
    let r = daemon::listar()?;
    let alvos: Vec<Pausada> = pausa::do_daemon(&r.daemon)
        .into_iter()
        .filter(|p| p.workspace == ws && aba.map_or(p.por == POR_WORKSPACE, |n| p.aba == r.raiz(ws, n)))
        .collect();
    let _trava = crate::Trava::esperar(".pausa.lock", Duration::from_secs(60)).ok_or("outra pausa ou retomada em andamento")?;
    let keepd = crate::retrato::keepd_da_lista(&r, &keep_ia::worktrees::ambiente::Ambiente::do_sistema());
    let mut feitas = Vec::new();
    for p in &alvos {
        pausa::mudar(&r.daemon, |abas| abas.retain(|q| !(q.workspace == p.workspace && q.aba == p.aba)));
        pausa::descongelar(&p.congelados);
        // A hibernada durante a pausa volta agora (o acordar recusa a pausada, e ela já não está).
        let hibernada = crate::adormecer::do_keepd(&keepd).iter().any(|d| d.workspace == ws && r.raiz(ws, d.aba) == p.aba);
        let acordou = if hibernada { crate::adormecer::acordar(ws, p.aba).unwrap_or_else(|e| json!({ "erro": e })) } else { Value::Null };
        #[cfg(unix)]
        for t in &p.cortadas {
            if let Err(e) = destacar(&["retomar".into(), ws.into(), t.to_string(), "--continuar".into()]) {
                registrar(&format!("{ws}#{t}: o continue não saiu: {e}"));
            }
        }
        registrar(&format!("{ws}#{}: retomada ({}); continue para {:?}", p.aba, p.por, p.cortadas));
        feitas.push(json!({ "aba": p.aba, "acordou": acordou, "continua": !p.cortadas.is_empty() }));
    }
    let _ = crate::retrato::gravar();
    Ok(json!({ "versao": crate::VERSAO, "ok": true, "retomadas": feitas }))
}

/// O "continue" à conversa da aba `tab` cujo turno a pausa cortou, quando ela está de novo parada na caixa: a que só
/// voltou a andar já está; a que hibernou sobe do zero.
fn continuar_cortada(ws: &str, tab: u32) -> Result<Value, String> {
    let pronta = daemon::espera(ESPERA_CAIXA, Duration::from_secs(1), || {
        let r = daemon::listar().ok()?;
        if pausa::da_aba(&r, ws, tab).is_some() {
            return Some(false); // pausada de novo: nada
        }
        let (w, t, agente, pid) = keep_ia::abas::agentes(&r).into_iter().find(|(w, t, ..)| w == ws && *t == tab)?;
        let parada = !em_turno(&w, t, agente, pid)
            && (agente != "claude" || keep_ia::sessoes::sessao_claude(pid).is_some_and(|s| s.status == "idle"));
        parada.then_some(true)
    });
    if pronta != Some(true) {
        registrar(&format!("{ws}#{tab}: o continue não saiu: a conversa não voltou à caixa"));
        return Err("a conversa não voltou à caixa".into());
    }
    crate::continuar::digitar(ws, tab, MSG_RETOMADA, false, 0.0).inspect_err(|e| registrar(&format!("{ws}#{tab}: o continue não saiu: {e}")))?;
    registrar(&format!("{ws}#{tab}: continue enviado"));
    Ok(json!({ "versao": crate::VERSAO, "ok": true }))
}

/// A rodada do `keep continuar`: a aba pausada que sumiu (a pessoa a fechou) tem o que estava parado solto, para o fim
/// do terminal chegar; a que tem de novo algo andando (o Claude que a troca pedida pela pessoa reabriu) para de novo,
/// fora de uma troca em curso.
pub fn manter() -> Vec<String> {
    let Ok(r) = daemon::listar() else { return Vec::new() };
    let mut feito = Vec::new();
    for p in pausa::do_daemon(&r.daemon) {
        let rotulo = format!("{}#{}", p.workspace, p.aba);
        if r.aba(&p.workspace, p.aba).is_none() {
            pausa::descongelar(&p.congelados);
            pausa::mudar(&r.daemon, |abas| abas.retain(|q| !(q.workspace == p.workspace && q.aba == p.aba)));
            feito.push(format!("{rotulo}: fechada; o que estava parado foi solto"));
            continue;
        }
        let andando = grupo(&r, &p.workspace, p.aba).iter().any(|a| {
            a.info.busy
                && std::iter::once(a.info.shell_pid)
                    .chain(keep_ia::processos::descendentes(a.info.shell_pid))
                    .any(|q| !keep_ia::processos::parado(q))
        });
        if andando && cfg!(unix) {
            match pausar_uma(&p.workspace, p.aba, &p.por, Duration::ZERO) {
                Ok(_) => feito.push(format!("{rotulo}: parada de novo")),
                Err(e) => feito.push(format!("{rotulo}: não parei de novo: {e}")),
            }
        }
    }
    for f in &feito {
        registrar(f);
    }
    feito
}

/// `keep pausar W [N]` e `keep retomar W [N]`, em JSON (o app do Mac e o do Android chamam os mesmos).
pub fn cli(args: &[String], retomando: bool) -> i32 {
    let tem = |o: &str| args.iter().any(|a| a == o);
    let livres: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    let aba = match livres.get(1) {
        None => Ok(None),
        Some(n) => n.parse::<u32>().ok().filter(|&n| n > 0).map(Some).ok_or(()),
    };
    let (Some(ws), Ok(aba), true) = (livres.first(), aba, livres.len() <= 2) else {
        eprintln!("uso: keep {} <workspace> [aba]", if retomando { "retomar" } else { "pausar" });
        return 2;
    };
    let resposta = if retomando && tem("--continuar") {
        match aba {
            Some(n) => continuar_cortada(ws, n),
            None => Err("--continuar pede a aba".into()),
        }
    } else if retomando {
        retomar(ws, aba)
    } else {
        pausar(ws, aba, tem("--destacada"))
    };
    match resposta {
        Ok(v) => {
            println!("{v}");
            if v["ok"] == json!(false) { 1 } else { 0 }
        }
        Err(e) => {
            println!("{}", json!({ "versao": crate::VERSAO, "ok": false, "erro": e }));
            1
        }
    }
}
