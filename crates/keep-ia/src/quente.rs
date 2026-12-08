//! Trocar a conta do Claude de uma aba sem sair dele (pedido de 12/10/2026:
//! "pra trocar entre contas do claude não é pra colocar exit, é só trocar").
//!
//! Cada Claude que o Keep abre roda num armazém de login só dele, o da aba
//! (`CLAUDE_SECURESTORAGE_CONFIG_DIR=~/.claude/contas/abas/<chave>`), que tem
//! o token de ACESSO da conta da aba e o refresh nulo. O Claude relê o
//! armazém a cada uso (cache de 30 s no 2.1.296) e, sem refresh, nunca tenta
//! renovar: regravar o armazém com o acesso de outra conta troca a conta do
//! Claude aberto, na mesma conversa, em até 30 s. Provado em 12/10 com o
//! Claude de verdade: a statusLine passou de uma conta para a outra sem
//! /exit, e um token inválido no armazém voltou a funcionar ao ser regravado.
//!
//! Desde o Claude Code 2.1.339 a conversa gravada tem dono, que o Claude
//! aberto guarda: com ela noutra conta, a troca não é a quente (o próximo
//! pedido pararia em "This session belongs to another account"), e a
//! conversa entra na conta nova reaberta, já passada para ela
//! (`dono_da_conversa`). O Claude ainda sem conversa troca a quente.
//!
//! Um dono por conta: a pasta fixa da conta (ou o
//! login global, sem o kit) guarda a credencial inteira, e só a renovação do
//! Keep a renova (`renovar.rs`). A cada rodada dela, o acesso de cada dono é
//! espalhado pelos armazéns das abas da conta (`espalhar`); o refresh nunca
//! sai do dono. O armazém de uma aba que acabou é apagado.
//!
//! O estado (`~/.claude/contas/abas/estado.json`) diz, de cada armazém, a
//! pasta, a conta em que ele roda, a escolha da aba (`claude:ordem` ou uma
//! conta), o workspace, a aba e o shell dela.
//!
//! Abas de antes disto:
//! - com uma pasta fixa só delas: a pasta vira o armazém da aba (marcada no
//!   `keep.json`, deixa de ser dona da conta) e a troca é a quente; se ela
//!   era a única dona da conta, a credencial inteira MUDA para uma pasta fixa
//!   nova antes (nunca uma cópia: o refresh fica num lugar só);
//! - no login global: a troca individual é recusada (com o kit, a ordem
//!   global continua trocando todas sem sair; sem ele, a pessoa sai do Claude
//!   e retoma a conversa na aba, que sobe no armazém dela).
//!
//! O armazém de uma aba nasce mesmo sem rede: com o acesso do dono vencido e
//! a renovação falhando, ele leva o acesso que o dono tem, e a renovação o
//! alimenta quando a rede volta. O Claude nunca sobe fora dele por isso.
//!
//! Um login feito dentro de uma aba (`/login`) cai no armazém dela, com
//! refresh: ele é a escolha da aba, e a credencial muda para uma pasta fixa
//! nova quando a conta não tem dono — senão o refresh a mais é descartado.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::abas::SEGUIR_ORDEM;
use crate::contas::credencial::{self, Lido, Local, Oauth};
use crate::contas::{self, Armazem, Conta, Metadados, Motor, donos};
use crate::renovar::{TRAVA_GRAVAR, TRAVA_RENOVAR, TravaDoCli};
use crate::trocar::{Recusa, rotulo_em};
use crate::{caminhos, daemon, processos, remote_control, uso, vinculo};

/// A variável que diz ao Claude Code onde está o login.
pub const VAR: &str = "CLAUDE_SECURESTORAGE_CONFIG_DIR";

/// A recusa da troca a quente para uma conta sem Remote Control, num Claude que subiu podendo abri-lo: a conversa é
/// reaberta com a trava (`remote_control`).
pub const REABRIR: &str = "reabrir";

// ------------------------------------------------------------------ estado

/// Um armazém de aba.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Registro {
    /// O `CLAUDE_SECURESTORAGE_CONFIG_DIR` do Claude da aba.
    pub pasta: PathBuf,
    /// A chave da conta em que ele roda agora (`claude:reserva`).
    pub conta: String,
    /// O dono dessa conta (o `key` dela): o apelido pode mudar, ele não.
    pub dono: String,
    /// A escolha da aba: `claude:ordem` ou a chave de uma conta.
    pub escolha: String,
    /// De onde veio a escolha (o menu da aba, a seta do cabeçalho do workspace, `keep ia trocar` e a aba de quem o
    /// chamou, uma rotina do Keep) e quando, na hora local: gravados a cada mudança dela, como o `ordem.log` faz com a
    /// fila (pedido de 25/11/2026: abas presas numa conta sem que se soubesse quem as prendeu).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub escolha_por: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub escolha_quando: String,
    pub ws: String,
    pub aba: u32,
    /// O shell da aba, e quando ele nasceu (ms): os dois dizem se é o mesmo.
    pub shell: u32,
    pub nascimento: u64,
    /// Uma pasta fixa de antes, que virou o armazém desta aba.
    pub legada: bool,
    /// A última gravação (ms).
    pub em: u64,
    /// A ponte relê a conta quando o cache de login venceu e a aba está livre.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chrome_pendente_desde: Option<u64>,
    /// O problema que a renovação viu neste armazém, até ele passar.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub falha: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Estado {
    versao: u32,
    abas: BTreeMap<String, Registro>,
}

fn arquivo_estado() -> PathBuf {
    caminhos::abas().join("estado.json")
}

fn cria_pasta(p: &Path) -> std::io::Result<()> {
    // A árvore inteira 0700 desde a criação (`contas/`, `abas/`): numa instalação limpa `create_dir_all` a deixava 0755.
    crate::worktrees::estado::cria_pasta(p)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

/// Um processo de cada vez mexendo no estado (o `preparar` de cada Claude
/// que sobe, a troca, a renovação).
struct TravaDoEstado(std::fs::File);

impl Drop for TravaDoEstado {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

fn trava_estado() -> Result<TravaDoEstado, String> {
    cria_pasta(&caminhos::abas()).map_err(|e| e.to_string())?;
    let f = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(caminhos::abas().join("estado.trava"))
        .map_err(|e| e.to_string())?;
    let fim = std::time::Instant::now() + Duration::from_secs(20);
    loop {
        match f.try_lock() {
            Ok(()) => return Ok(TravaDoEstado(f)),
            Err(_) if std::time::Instant::now() < fim => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => return Err(format!("o estado dos armazéns das abas está preso ({e})")),
        }
    }
}

fn le_estado() -> Estado {
    std::fs::read_to_string(arquivo_estado()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn grava_estado(e: &Estado) -> Result<(), String> {
    let arq = arquivo_estado();
    cria_pasta(&caminhos::abas()).map_err(|e| e.to_string())?;
    let tmp = arq.with_extension(format!("json.tmp-{}", std::process::id()));
    let mut e = e.clone();
    e.versao = 1;
    std::fs::write(&tmp, serde_json::to_vec_pretty(&e).map_err(|x| x.to_string())?).map_err(|x| x.to_string())?;
    std::fs::rename(&tmp, &arq).map_err(|x| x.to_string())
}

/// Uma pasta como a variável a diria: sem barra no fim, em NFC (o CLI
/// normaliza assim antes de tirar o nome do item).
fn normal(p: &Path) -> String {
    use unicode_normalization::UnicodeNormalization;
    let limpa: PathBuf = p.components().collect();
    limpa.to_string_lossy().nfc().collect()
}

fn mesma(a: &Path, b: &Path) -> bool {
    normal(a) == normal(b)
}

/// O armazém de aba desta pasta, se ela é um.
pub fn registro_da_pasta(pasta: &Path) -> Option<(String, Registro)> {
    le_estado().abas.into_iter().find(|(_, r)| mesma(&r.pasta, pasta))
}

/// O armazém de aba em que um processo roda, se ele roda num.
pub fn registro_do_processo(pid: u32) -> Option<(String, Registro)> {
    let v = processos::variavel(pid, VAR).filter(|v| !v.is_empty())?;
    registro_da_pasta(Path::new(&v))
}

/// Desde quando (ms) o Claude `pid` pede pela conta que está no armazém da
/// aba dele: o cache de login depois da última gravação, quando ela veio com
/// ele aberto (antes disso, um pedido ainda pode sair pela conta anterior);
/// senão, desde que ele abriu, porque nunca guardou outra conta. `None`: ele
/// não roda num armazém de aba.
pub fn conta_vale_em(pid: u32) -> Option<u64> {
    let (_, r) = registro_do_processo(pid)?;
    Some(vale_desde(r.em, processos::inicio_ms(pid).unwrap_or(0)))
}

/// Quanto o início de um processo pode sair adiantado em relação ao relógio: no Linux ele vem em tiques de 10 ms
/// desde o boot, e o boot, do tempo ligado em centésimos. Sem a folga, o armazém gravado logo antes de o Claude abrir
/// parecia gravado depois dele: uma troca a quente que não houve, e a conta da aba só valeria depois do cache de login.
const FOLGA_DO_INICIO_MS: u64 = 50;

/// `conta_vale_em` sem o processo: quando o armazém foi gravado e quando o Claude abriu (ms).
fn vale_desde(gravado: u64, nasceu: u64) -> u64 {
    if gravado > nasceu + FOLGA_DO_INICIO_MS { gravado + CACHE_LOGIN_MS } else { nasceu }
}

// ------------------------------------------------------------- de onde vem

/// O dono de uma conta, de onde o acesso dela é espalhado.
#[derive(Clone, Debug)]
pub struct Fonte {
    pub armazem: Armazem,
    /// O `claudeAiOauth` inteiro do dono. Nunca sai daqui inteiro.
    oauth: Value,
}

/// O acesso de um `claudeAiOauth`: o mesmo objeto, com o refresh nulo. É o
/// que vai para o armazém de uma aba.
pub fn so_acesso(oauth: &Value) -> Value {
    let mut o = oauth.as_object().cloned().unwrap_or_default();
    o.insert("refreshToken".into(), Value::Null);
    o.remove("refreshTokenExpiresAt");
    Value::Object(o)
}

pub(crate) fn agora() -> u64 {
    donos::agora_ms()
}

/// A origem de uma escolha que veio de um `/login` feito dentro da aba.
const POR_LOGIN: &str = "login feito na aba";

/// A origem e a hora da escolha `escolha` que um registro passa a ter: as de antes, se ela não mudou; senão, `por` e
/// agora.
fn origem_da_escolha(antes: Option<&Registro>, escolha: &str, por: &str) -> (String, String) {
    match antes.filter(|a| a.escolha == escolha) {
        Some(a) => (a.escolha_por.clone(), a.escolha_quando.clone()),
        None => (por.to_string(), chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()),
    }
}

/// Os armazéns que podem ser donos de uma conta, na ordem em que valem: sem
/// gerente externo, o global quando é dela (é a casa dela); as pastas fixas
/// dela; com o kit, o global por último (o kit o troca de dono e o renova).
fn candidatos(conta: &Conta) -> Vec<Armazem> {
    let externo = contas::gerente_externo();
    let mut v = Vec::new();
    if !externo && conta.global() {
        v.push(Armazem::Global);
    }
    v.extend(conta.armazens.iter().filter(|a| matches!(a, Armazem::Fixa { .. })).cloned());
    if externo && conta.global() {
        v.push(Armazem::Global);
    }
    v
}

fn local_de(a: &Armazem) -> Option<Local> {
    match a {
        Armazem::Global => Some(credencial::local_global()),
        Armazem::Fixa { pasta } => Some(credencial::local_fixa(pasta)),
        _ => None,
    }
}

/// O dono de uma conta com acesso em dia: o que vai para as abas dela.
/// `exceto` deixa de fora um armazém (o que vai deixar de ser dono).
fn fonte_exceto(conta: &Conta, exceto: Option<&Path>) -> Option<Fonte> {
    if conta.engine != Motor::Claude {
        return None;
    }
    for a in candidatos(conta) {
        if let (Armazem::Fixa { pasta }, Some(x)) = (&a, exceto) {
            if mesma(pasta, x) {
                continue;
            }
        }
        let Some(local) = local_de(&a) else { continue };
        let Lido::Ok(valor) = credencial::ler(&local) else { continue };
        let Some(o) = Oauth::de(&valor) else { continue };
        if o.recusado() || o.acesso.is_none() || crate::renovar::morto(&a, &o) {
            continue;
        }
        // Acesso vencido não vai para aba nenhuma: a renovação cuida dele.
        if o.expira_em.is_some_and(|e| e <= agora()) {
            continue;
        }
        let Some(oauth) = valor.get("claudeAiOauth").cloned() else { continue };
        return Some(Fonte { armazem: a, oauth });
    }
    None
}

pub fn fonte(conta: &Conta) -> Option<Fonte> {
    fonte_exceto(conta, None)
}

/// Se a conta tem dono que roda (com refresh vivo), em dia ou não. Com o
/// kit, o global não conta: ele muda de dono quando o kit quer, e um login
/// descartado por causa dele deixaria a conta sem dono na troca seguinte.
fn tem_dono(conta: &Conta, exceto: Option<&Path>) -> bool {
    let externo = contas::gerente_externo();
    candidatos(conta).into_iter().any(|a| {
        match (&a, exceto) {
            (Armazem::Global, _) if externo => return false,
            (Armazem::Fixa { pasta }, Some(x)) if mesma(pasta, x) => return false,
            _ => {}
        }
        local_de(&a).is_some_and(|l| contas::login_roda(credencial::ler(&l), &a))
    })
}

/// O `claudeAiOauth` do dono que roda, com o acesso vencido ou não: o que vai
/// para o armazém de uma aba que nasce quando a renovação não trouxe o acesso
/// novo (sem rede, ou o servidor recusando agora). O Claude sobe no armazém
/// da aba e volta a falar quando a renovação espalhar o acesso novo nele.
/// Subir fora dele (no login global, ou na pasta do dono) deixaria a conta
/// do Claude sem troca enquanto ele vivesse: em 10/11/2026 a restauração das
/// 15:51, sem rede, pôs a aba Geral no login global, presa na IA·2 com a
/// semanal a 100% e a IA·1 livre.
fn acesso_guardado(conta: &Conta) -> Option<Value> {
    if conta.engine != Motor::Claude {
        return None;
    }
    // Com o kit, o global não conta (como em `tem_dono`): ele muda de dono
    // quando o kit quer, e o acesso vencido dele pode ser de outra conta.
    let externo = contas::gerente_externo();
    candidatos(conta).into_iter().filter(|a| !(externo && matches!(a, Armazem::Global))).find_map(|a| {
        let local = local_de(&a)?;
        let Lido::Ok(valor) = credencial::ler(&local) else { return None };
        let o = Oauth::de(&valor)?;
        if o.recusado() || o.acesso.is_none() || crate::renovar::morto(&a, &o) {
            return None;
        }
        valor.get("claudeAiOauth").cloned()
    })
}

/// O dono em dia; com o acesso dele vencido, renova antes (uma rodada da
/// renovação) — um Claude que sobe agora não espera o próximo minuto.
fn fonte_renovando(conta: &Conta) -> Option<Fonte> {
    if let Some(f) = fonte(conta) {
        return Some(f);
    }
    if !tem_dono(conta, None) {
        return None;
    }
    for _ in 0..3 {
        if !crate::renovar::rodada(false).em_andamento {
            break;
        }
        std::thread::sleep(Duration::from_millis(700));
    }
    fonte(conta)
}

/// A conta de quem segue a ordem: a primeira do Claude com folga da fila
/// (pela última medição, recente: `uso::Folga::Tem`). Nenhuma com folga: sem
/// o kit, a conta em que a aba já roda (`ficar`): conta no limite nunca é
/// destino, e a sem medição também não (05/12/2026); senão a primeira que não
/// se sabe cheia; com o kit, a que ele pôs no login global (`.ativa`); por
/// fim, a primeira que roda, para a aba que precisa subir não ficar sem IA.
/// Desligada no rodapé, nunca: nenhuma ligada, nenhuma conta.
/// O `.ativa` não vale antes da fila: o kit o deixa numa conta no limite
/// quando o cofre dele perde o login de outra que o Keep ainda tem (29/10: a
/// aba nova nascia na IA·2, semanal a 100%, com a IA·1 livre). A conta acima
/// do teto da semanal só quando não há outra: o fim da semana dela fica com
/// quem divide a conta.
pub fn conta_da_ordem<'a>(lista: &'a [Conta], ficar: Option<&'a Conta>) -> Option<&'a Conta> {
    // Só as ligadas no rodapé (`uso::Linha::usavel`), até no último recurso: a conversa nova não está no Fable, e a
    // aba que fica onde está, na conta dela, sai de uma desligada por inteiro.
    let claude = |c: &&Conta| c.engine == Motor::Claude && uso::usavel(c, Some(false));
    let rodam: Vec<&Conta> = lista.iter().filter(claude).filter(|c| c.roda).collect();
    let com_folga = uso::com_folga_de(lista);
    if let Some(c) = rodam.iter().find(|c| com_folga.contains(&c.key)) {
        return Some(c);
    }
    if let Some(c) = ficar.filter(|c| c.roda && c.engine == Motor::Claude && !contas::gerente_externo() && uso::usavel(c, None)) {
        return Some(c);
    }
    let livres = uso::disponiveis_de(lista);
    if let Some(c) = rodam.iter().find(|c| livres.contains(&c.key)) {
        return Some(c);
    }
    let reservadas = uso::reservadas_de(lista);
    let sem_teto = |c: &&Conta| !reservadas.contains(&c.key);
    if contas::gerente_externo() {
        if let Some(ativa) = contas::ativa_do_kit() {
            if let Some(c) = lista.iter().filter(claude).filter(sem_teto).find(|c| c.aliases.contains(&ativa)) {
                return Some(c);
            }
        }
        return lista
            .iter()
            .filter(claude)
            .filter(sem_teto)
            .find(|c| c.global())
            .or_else(|| lista.iter().filter(claude).find(sem_teto))
            .or_else(|| lista.iter().find(claude));
    }
    rodam.iter().copied().find(sem_teto).or_else(|| rodam.first().copied())
}

fn conta_por_dono<'a>(lista: &'a [Conta], dono: &str) -> Option<&'a Conta> {
    (!dono.is_empty()).then(|| lista.iter().find(|c| c.engine == Motor::Claude && c.key == dono)).flatten()
}

/// A conta que uma escolha pede agora. `manter` é a conta em que a aba
/// está, para a rodada de `espalhar`: sem o kit, quem segue a ordem fica
/// nela (quem a move é a sincronização, com as regras dela).
fn conta_da_escolha<'a>(lista: &'a [Conta], escolha: &str, manter: Option<&'a Conta>) -> Option<&'a Conta> {
    if escolha == SEGUIR_ORDEM {
        if let Some(c) = manter.filter(|c| c.roda) {
            if !contas::gerente_externo() {
                return Some(c);
            }
            // Com o kit, a renovação também escolhe destinos. A reserva não tira uma aba em curso.
            let t = agora() as f64 / 1000.0;
            let linhas = uso::em_cache_de(lista);
            let tempo = contas::tempo_1pct();
            let minutos = uso::minutos_ate_reset(&linhas, t);
            let atual = linhas.iter().find(|l| l.account.engine == Motor::Claude && l.account.key == c.key);
            if atual.is_some_and(|l| l.folga_para(t, false) != uso::Folga::Cheia
                && l.folga_de_ritmo(t, minutos, tempo) == uso::Folga::Cheia)
            {
                return Some(c);
            }
            return uso::destino_ao_subir(&linhas, t, tempo, false, false, false, |c| contas::ambiente(c).is_ok())
                .and_then(|alvo| conta_por_dono(lista, &alvo.key))
                .or_else(|| uso::usavel(c, None).then_some(c));
        }
        return conta_da_ordem(lista, None);
    }
    contas::achar(lista, escolha).filter(|c| c.engine == Motor::Claude)
}

// ------------------------------------------------------------ o armazém

/// As duas travas do CLI na pasta de um armazém: ninguém renova nem grava
/// nele enquanto o Keep mexe.
struct TravasDaPasta {
    _renovar: TravaDoCli,
    _gravar: TravaDoCli,
}

impl TravasDaPasta {
    fn pega(pasta: &Path) -> Result<TravasDaPasta, String> {
        let r = TravaDoCli::pega(pasta, TRAVA_RENOVAR, Duration::from_secs(5))
            .ok_or("o Claude desta aba está renovando o login agora; tente de novo")?;
        let g = TravaDoCli::pega(pasta, TRAVA_GRAVAR, Duration::from_secs(5))
            .ok_or("o Claude desta aba está gravando o login agora; tente de novo")?;
        Ok(TravasDaPasta { _renovar: r, _gravar: g })
    }
}

/// O que o armazém de uma pasta tem (um objeto; vazio se não tem nada).
fn le_pasta(pasta: &Path) -> Result<Value, String> {
    match credencial::fixa(pasta) {
        Lido::Ok(v) => Ok(v),
        Lido::Ausente => Ok(json!({})),
        Lido::Ilegivel(por) => Err(format!("o armazém {} não se lê ({por})", pasta.display())),
    }
}

/// Grava `oauth` como o `claudeAiOauth` da pasta, mantendo o resto (os
/// `mcpOAuth` que o Claude da aba guardou). Com as travas na mão.
fn grava_travado(_t: &TravasDaPasta, pasta: &Path, oauth: &Value) -> Result<bool, String> {
    let mut valor = le_pasta(pasta)?;
    if valor.get("claudeAiOauth") == Some(oauth) {
        return Ok(false);
    }
    let obj = valor.as_object_mut().ok_or("o armazém não é um objeto")?;
    obj.insert("claudeAiOauth".into(), oauth.clone());
    credencial::gravar(&credencial::local_fixa(pasta), &valor)?;
    Ok(true)
}

/// Uma pasta fixa nova, dona de `dono`, com a credencial inteira `valor` (o
/// que estava num armazém que deixa de tê-la: o refresh MUDA de lugar).
fn promove(valor: &Value, dono: &donos::Dono, apelido: &str) -> Result<PathBuf, String> {
    let nova = contas::pasta_fixa_nova();
    cria_pasta(&nova).map_err(|e| e.to_string())?;
    let local = credencial::local_fixa(&nova);
    let so_login = json!({ "claudeAiOauth": valor.get("claudeAiOauth").cloned().unwrap_or(Value::Null) });
    if let Err(e) = credencial::gravar(&local, &so_login) {
        let _ = credencial::apagar(&local);
        let _ = std::fs::remove_dir_all(&nova);
        return Err(format!("não deu para guardar o login numa pasta fixa nova ({e})"));
    }
    contas::gravar_metadados(
        &nova,
        &Metadados {
            versao: 1,
            apelido: apelido.into(),
            email: dono.email.clone(),
            uuid: dono.uuid.clone(),
            criada_em: agora(),
            aba: false,
        },
    )
    .map_err(|e| e.to_string())?;
    Ok(nova)
}

/// Um apelido livre para uma conta que acabou de aparecer.
fn apelido_novo(lista: &[Conta], email: &str) -> String {
    let usados: Vec<String> = lista.iter().flat_map(|c| c.chaves()).collect();
    let base = contas::apelido_de_email(email);
    let mut ap = base.clone();
    let mut n = 2;
    while ap == "ordem" || usados.contains(&Motor::Claude.chave(&ap)) {
        ap = format!("{base}-{n}");
        n += 1;
    }
    ap
}

/// O login inteiro (com refresh) que está no armazém de uma aba — feito
/// nela com `/login`, ou de uma pasta fixa que vira armazém de aba — sai
/// dali: muda para uma pasta fixa nova quando a conta dele não tem outro
/// dono, e é descartado quando tem. O armazém fica só com o acesso. Devolve
/// o dono do login, se havia um.
fn tira_o_refresh(t: &TravasDaPasta, pasta: &Path, lista: &[Conta], meta: Option<&Metadados>) -> Result<Option<donos::Dono>, String> {
    let valor = le_pasta(pasta)?;
    let Some(oauth) = valor.get("claudeAiOauth").cloned() else { return Ok(None) };
    let Some(o) = Oauth::de(&valor) else { return Ok(None) };
    if o.refresh.is_none() {
        return Ok(None);
    }
    let acesso = o.acesso.clone().unwrap_or_default();
    let dono = donos::dono(&acesso, true)
        .or_else(|| meta.filter(|m| !m.uuid.is_empty()).map(|m| donos::Dono { uuid: m.uuid.clone(), email: m.email.clone() }))
        .ok_or("não deu para saber de quem é o login deste armazém (sem rede?)")?;
    let conta = lista.iter().find(|c| c.engine == Motor::Claude && c.key == dono.uuid);
    let outro_dono = conta.is_some_and(|c| tem_dono(c, Some(pasta)));
    if !outro_dono {
        let apelido = match (conta, meta) {
            (Some(c), _) => c.alias.clone(),
            (None, Some(m)) if contas::apelido_valido(&m.apelido) => m.apelido.clone(),
            _ => apelido_novo(lista, &dono.email),
        };
        promove(&valor, &dono, &apelido)?;
        if conta.is_none() {
            let _ = contas::acrescentar_na_ordem(&Motor::Claude.chave(&apelido));
        }
    }
    grava_travado(t, pasta, &so_acesso(&oauth))?;
    Ok(Some(dono))
}

/// A pasta de um registro só é um armazém do Keep se for filha direta de `abas/` (ou de `fixas/`, nos legados) e
/// não um link. O `estado.json` mora em `~/.claude`, que a IA presa grava: sem esta conferência um registro com
/// `"pasta": "~/Documents"` faria o Keep (fora do sandbox) apagar a pasta, a cada rodada.
fn pasta_de_armazem(p: &Path) -> bool {
    let Ok(real) = std::fs::canonicalize(p) else { return false };
    if std::fs::symlink_metadata(p).map(|m| m.file_type().is_symlink()).unwrap_or(true) {
        return false;
    }
    [caminhos::abas(), caminhos::fixas()]
        .iter()
        .filter_map(|base| std::fs::canonicalize(base).ok())
        .any(|base| real.parent() == Some(base.as_path()))
}

/// Apaga o armazém de uma aba que acabou: o item e a pasta.
fn apaga(r: &Registro) -> Result<(), String> {
    if !pasta_de_armazem(&r.pasta) {
        return Err(format!("{} não é um armazém do Keep; não apago", r.pasta.display()));
    }
    credencial::apagar(&credencial::local_fixa(&r.pasta))?;
    // O CLI deixa ao lado a trava antiga da renovação (`<pasta>.lock`).
    let _ = std::fs::remove_dir_all(PathBuf::from(format!("{}.lock", r.pasta.display())));
    std::fs::remove_dir_all(&r.pasta).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) }).map_err(|e| e.to_string())
}

// ------------------------------------------------------------ processos

/// Se um processo é um Claude Code (pelo nome, ou pelo programa da linha de
/// comando: o instalador põe cada versão num arquivo com o nome dela).
fn e_claude(p: &processos::Processo) -> bool {
    [Some(p.nome.clone()), processos::programa(p.pid)]
        .into_iter()
        .flatten()
        .any(|n| crate::tela::programa(&n) == crate::tela::Programa::Claude || n.to_ascii_lowercase().starts_with("claude"))
}

/// Quem roda com cada armazém: o valor da variável → os Claude que a têm sem
/// tê-la herdado do pai (o de cada aba, não um aberto de dentro dele). Os
/// outros processos com a variável (um servidor MCP, um shell da ferramenta
/// Bash, um que ficou órfão) não leem o login.
fn usos() -> HashMap<String, Vec<u32>> {
    let eu = std::process::id();
    let lista = processos::todos();
    let mut com: HashMap<u32, String> = HashMap::new();
    for p in &lista {
        if p.pid == eu || p.pid <= 1 {
            continue;
        }
        if let Some(v) = processos::variavel(p.pid, VAR).filter(|v| !v.is_empty()) {
            com.insert(p.pid, normal(Path::new(&v)));
        }
    }
    let mut saida: HashMap<String, Vec<u32>> = HashMap::new();
    for p in lista.iter().filter(|p| com.contains_key(&p.pid)) {
        let v = &com[&p.pid];
        if com.get(&p.ppid) == Some(v) || !e_claude(p) {
            continue;
        }
        saida.entry(v.clone()).or_default().push(p.pid);
    }
    saida
}

/// O shell da aba de um processo: ele, ou o ancestral cujo pai é o keepd
/// (o do daemon que responde: nunca outro).
pub(crate) fn shell_da_aba(pid: u32, r: Option<&daemon::Retrato>) -> u32 {
    let Some(keepd) = r.map(|r| r.daemon.pid).filter(|p| *p != 0) else { return pid };
    let mut atual = pid;
    for _ in 0..32 {
        match processos::pai(atual) {
            Some(p) if p == keepd => return atual,
            Some(p) if p > 1 && p != atual => atual = p,
            _ => break,
        }
    }
    pid
}

/// O mesmo processo de antes? Pelo pid e por quando nasceu.
fn mesmo_processo(pid: u32, nascimento: u64) -> bool {
    processos::inicio_ms(pid).is_some_and(|n| n.abs_diff(nascimento) <= 2000)
}

// --------------------------------------------------------------- preparar

/// O armazém pronto para um Claude subir numa aba.
#[derive(Clone, Debug, PartialEq)]
pub struct Preparada {
    pub chave: String,
    pub pasta: PathBuf,
    pub conta: String,
    pub escolha: String,
    /// A conta nunca abre o Remote Control: o Claude sobe com a trava (`remote_control::linha`).
    pub trava: bool,
}

/// Cria (ou atualiza) o armazém da aba do shell `shell` e põe nele o acesso
/// da conta da escolha. `conta` já decidida (a troca que sobe o Claude)
/// vale mais que a escolha. Sem escolha: a que a aba já tinha, ou seguir a
/// ordem. `por`: de onde veio o pedido, para o registro da escolha.
pub fn preparar(ws: &str, shell: u32, escolha: Option<&str>, conta: Option<&Conta>, por: &str) -> Result<Preparada, Recusa> {
    if let Some(e) = escolha {
        if e != SEGUIR_ORDEM && !(e.starts_with("claude:") && crate::abas::chave_valida(e)) {
            return Err(Recusa::nova("uso", format!("“{e}” não é uma conta do Claude.")));
        }
    }
    let r = daemon::listar().ok();
    let shell = shell_da_aba(shell, r.as_ref());
    let nascimento = processos::inicio_ms(shell)
        .ok_or_else(|| Recusa::nova("erro", format!("O shell {shell} não existe.")))?;
    let (ws, aba) = r
        .as_ref()
        .and_then(|r| vinculo::vincular(r).into_iter().find(|(_, v)| v.shell == shell).map(|((w, a), _)| (w, a)))
        .unwrap_or_else(|| (ws.to_string(), 0));
    let chave = format!("{shell}-{nascimento}");
    let lista = contas::listar(false);
    // A escolha dada (`KEEP_IA_ESCOLHA`, `--escolha=`, a troca) de uma conta desligada no rodapé é recusada antes de
    // tudo, e a conta já decidida também: o Claude não sobe nela, nem no login global no lugar dela (`rodar`, o
    // `ai.ps1`).
    for e in escolha.into_iter().chain(conta.map(|c| c.order_key.as_str())) {
        crate::trocar::conferir_ligada(&lista, e)?;
    }
    let antes = le_estado().abas.get(&chave).cloned();
    let pasta = antes.as_ref().map(|r| r.pasta.clone()).unwrap_or_else(|| caminhos::abas().join(&chave));

    // Um /login feito no armazém desta aba é a escolha dela. Sem como tirar o
    // login dali agora (sem rede para saber de quem é), o armazém fica como
    // está: o Claude roda no login dele, e a renovação o adota depois.
    let mut escolha_antes = antes.as_ref().map(|r| r.escolha.clone());
    let mut dono_antes = antes.as_ref().map(|r| r.dono.clone()).unwrap_or_default();
    if let Some(r) = antes.as_ref().filter(|r| r.pasta.is_dir()) {
        let t = TravasDaPasta::pega(&pasta).map_err(|e| Recusa::nova("ocupada", e))?;
        match tira_o_refresh(&t, &pasta, &lista, None) {
            Ok(Some(d)) => {
                if d.uuid != dono_antes {
                    escolha_antes = None;
                }
                dono_antes = d.uuid;
            }
            Ok(None) => {}
            Err(_) => {
                let trava = remote_control::do_login(Some(&pasta));
                return Ok(Preparada { chave, pasta, conta: r.conta.clone(), escolha: r.escolha.clone(), trava });
            }
        }
    }
    let lista = if dono_antes.is_empty() || conta_por_dono(&lista, &dono_antes).is_some() { lista } else { contas::listar(false) };
    let ja = conta_por_dono(&lista, &dono_antes);
    // A escolha que sai do dono de um /login feito na aba é desse login, não de quem sobe o Claude.
    let do_login = escolha.is_none() && escolha_antes.as_deref().is_none_or(str::is_empty) && antes.is_some() && ja.is_some();
    let escolha = escolha
        .map(str::to_string)
        .or(escolha_antes.filter(|e| !e.is_empty()))
        .or_else(|| ja.filter(|_| antes.is_some()).map(|c| c.order_key.clone()))
        .unwrap_or_else(|| SEGUIR_ORDEM.into());
    // A aba que volta presa numa conta desligada depois (a escolha guardada no armazém, ou o dono de um /login feito
    // nela) passa a seguir a ordem, como a sincronização a tiraria dali.
    let desligada = (escolha != SEGUIR_ORDEM)
        .then(|| contas::achar(&lista, &escolha))
        .flatten()
        .filter(|c| !uso::usavel(c, None))
        .map(|c| format!("{por}, com a {} desligada", rotulo_em(&lista, &c.order_key)));
    let escolha = if desligada.is_some() { SEGUIR_ORDEM.to_string() } else { escolha };
    let alvo = match conta {
        Some(c) => Some(c),
        None => conta_da_escolha(&lista, &escolha, None),
    }
    .ok_or_else(|| {
        if escolha == SEGUIR_ORDEM {
            Recusa::nova("sem-conta", "Não há conta do Claude ligada em que esta aba possa rodar: ligue uma no rodapé, ou entre noutra pelo +.")
        } else {
            Recusa::nova("sem-conta", "Essa conta não está no Keep. Entre nela pelo + do rodapé.")
        }
    })?;
    // Sem o acesso em dia (a renovação falhou agora), o armazém nasce com o
    // que o dono tem, e a renovação o alimenta: o Claude da aba nunca sobe
    // fora do armazém dela por falta de rede.
    let oauth = fonte_renovando(alvo).map(|f| f.oauth).or_else(|| acesso_guardado(alvo)).ok_or_else(|| {
        Recusa::nova(
            "precisa-login",
            format!(
                "A conta {} não tem um login em dia que o Keep renove; entre nela pelo + do rodapé.",
                rotulo_em(&lista, &alvo.order_key)
            ),
        )
    })?;
    let _e = trava_estado().map_err(|e| Recusa::nova("erro", e))?;
    cria_pasta(&pasta).map_err(|e| Recusa::nova("erro", e.to_string()))?;
    {
        let t = TravasDaPasta::pega(&pasta).map_err(|e| Recusa::nova("ocupada", e))?;
        grava_travado(&t, &pasta, &so_acesso(&oauth)).map_err(|e| Recusa::nova("erro", e))?;
    }
    let mut estado = le_estado();
    let legada = antes.as_ref().is_some_and(|r| r.legada);
    let por = match &desligada {
        Some(p) => p.as_str(),
        None if do_login => POR_LOGIN,
        None => por,
    };
    let (escolha_por, escolha_quando) = origem_da_escolha(antes.as_ref(), &escolha, por);
    estado.abas.insert(
        chave.clone(),
        Registro {
            pasta: pasta.clone(),
            conta: alvo.order_key.clone(),
            dono: alvo.key.clone(),
            escolha: escolha.clone(),
            escolha_por,
            escolha_quando,
            ws,
            aba,
            shell,
            nascimento,
            legada,
            em: agora(),
            chrome_pendente_desde: None,
            falha: None,
        },
    );
    grava_estado(&estado).map_err(|e| Recusa::nova("erro", e))?;
    Ok(Preparada { chave, pasta, conta: alvo.order_key.clone(), escolha, trava: remote_control::protegida(alvo) })
}

/// `keep ia preparar --ws=<W> --shell=<pid> [--escolha=<chave>]`: o armazém
/// do Claude que vai subir nesta aba (a função `claude()` do shell chama e
/// põe `CLAUDE_SECURESTORAGE_CONFIG_DIR=<pasta>` na linha dele).
pub fn cli_preparar(a: &crate::cli::Args) -> i32 {
    let (Some(ws), Some(shell)) = (a.opcao("ws"), a.opcao("shell").and_then(|s| s.parse::<u32>().ok())) else {
        return crate::cli::uso_errado(
            "keep ia preparar --ws=<W> --shell=<pid> [--escolha=claude:ordem|claude:<apelido>] [--conversa=<id>]",
        );
    };
    let escolha = a.opcao("escolha").filter(|e| !e.is_empty());
    match preparar(ws, shell, escolha, None, "subida do Claude na aba (keep ia preparar)") {
        Ok(p) => {
            let mut corpo = json!({
                "ok": true,
                "chave": p.chave,
                "pasta": p.pasta.to_string_lossy(),
                "conta": p.conta,
                "escolha": p.escolha,
                "semRemoteControl": p.trava,
            });
            // A conversa do `claude --resume <id>` da aba (a função do PowerShell, no Windows) volta na conta do
            // armazém sem a pergunta do Claude Code de copiá-la: o mesmo do `keep ia rodar` no Mac.
            if let Some(id) = a.opcao("conversa").filter(|id| crate::tela::e_uuid(id)) {
                if let Err(e) = crate::dono_da_conversa::passar(id, &p.pasta) {
                    corpo["conversaNaoPassou"] = json!(e);
                }
            }
            crate::cli::responde(corpo)
        }
        Err(r) => crate::cli::responde(r.json()),
    }
}

// ----------------------------------------------------------------- trocar

/// O que a troca a quente fez.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Feito {
    /// Já estava nessa conta (a chave dela).
    Ja(String),
    /// Passou para essa conta.
    Trocou(String),
}

/// O caminho de um Claude que roda fora do login próprio da aba (no login
/// global, ou numa pasta que outro Claude também usa): sair dele e retomar a
/// conversa na aba, onde ele sobe no armazém dela (a função `claude` do
/// shell). Quem sai é a pessoa: o Keep não tira o Claude de ninguém para
/// trocar a conta (pedido de 12/10/2026).
fn como_reabrir(pid: u32) -> String {
    let retomar = crate::abas::conversa_do_processo(pid, "claude")
        .map(|id| format!("claude --resume {id}"))
        .unwrap_or_else(|| "claude --resume".into());
    format!(
        "Para trocar a conta desta aba, saia do Claude (/exit) e retome a conversa nela ({retomar}): ela volta no login próprio da aba e, daí em diante, troca de conta sem sair."
    )
}

/// A pasta fixa de antes em que um Claude roda vira o armazém da aba dele:
/// só se ninguém mais roda nela. O login inteiro sai dela (muda para uma
/// pasta nova se ela era a única dona da conta), e o `keep.json` a marca.
fn converte(pasta: &Path, pid: u32, lista: &[Conta]) -> Result<Option<donos::Dono>, Recusa> {
    let outros: Vec<u32> =
        usos().get(&normal(pasta)).map(|v| v.iter().copied().filter(|p| *p != pid).collect()).unwrap_or_default();
    // O Claude da aba pode ter subido de dentro de outro (herdou a pasta):
    // então ele não é raiz, e a raiz é o outro.
    if !outros.is_empty() {
        return Err(Recusa::nova(
            "pasta-compartilhada",
            format!(
                "O login desta aba ({}) é usado também por outro Claude (processo {}): trocar a conta dele aqui trocaria a dos dois. {}",
                pasta.display(),
                outros.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(", "),
                como_reabrir(pid)
            ),
        ));
    }
    let t = TravasDaPasta::pega(pasta).map_err(|e| Recusa::nova("ocupada", e))?;
    let mut meta = contas::ler_metadados(pasta).unwrap_or_default();
    if meta.uuid.is_empty() {
        // Pasta do kit: `conta.json` diz de quem ela é.
        if let Some(v) = std::fs::read_to_string(pasta.join("conta.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
            let txt = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
            meta.uuid = txt("accountUuid");
            meta.email = txt("email");
            if meta.apelido.is_empty() {
                meta.apelido = txt("apelido");
            }
        }
    }
    let dono = tira_o_refresh(&t, pasta, lista, Some(&meta)).map_err(|e| Recusa::nova("erro", e))?;
    meta.versao = meta.versao.max(1);
    meta.aba = true;
    contas::gravar_metadados(pasta, &meta).map_err(|e| Recusa::nova("erro", e.to_string()))?;
    Ok(dono)
}

/// Se a conversa vai rodar o Fable na conta `alvo`: já está nele (`no_fable`), ou a conta só tem o Fable ligado (a
/// geral desligada: o Jev troca o modelo na mensagem seguinte). Uma conversa assim não troca de conta a quente: o
/// Claude Code guarda no processo a trava de que o modelo exige créditos (`accountCreditLatches`, 2.1.335), ligada por
/// uma resposta de limite ou de plano da conta de antes, e só a desfaz num login dele ou num processo novo. Em
/// 02/12/2026 a aba nascida numa conta no limite e levada a uma conta Max só com o Fable parava em "Fable 5.2 now
/// requires usage credits", sem enviar o pedido.
fn vai_ao_fable(alvo: &Conta, no_fable: bool) -> bool {
    !alvo.fable_off && (no_fable || alvo.off)
}

/// Troca a conta do Claude `pid` (o da aba `ws`#`aba`, de shell `shell`)
/// para a escolha `para` (`claude:ordem` ou uma conta; com a ordem, `conta`
/// é a conta já decidida pela sincronização), regravando o armazém dele.
/// Nada é digitado na aba. `por`: de onde veio o pedido, para o registro da
/// escolha.
#[allow(clippy::too_many_arguments)]
pub fn trocar_processo(
    pid: u32,
    shell: u32,
    ws: &str,
    aba: u32,
    para: &str,
    conta: Option<&str>,
    lista: &[Conta],
    por: &str,
) -> Result<Feito, Recusa> {
    let Some(pasta) = processos::variavel(pid, VAR).filter(|v| !v.is_empty()).map(PathBuf::from) else {
        // Sem o kit, ninguém troca a conta do login global pela ordem: ela só
        // muda com um /login.
        let ordem = if contas::gerente_externo() {
            "A conta dele muda com a ordem de prioridade, junto com a das outras abas no login global, sem sair."
        } else {
            "A conta dele não troca sem sair."
        };
        return Err(Recusa::nova(
            "claude-global",
            format!("O Claude desta aba roda no login global, sem o login próprio da aba. {ordem} {}", como_reabrir(pid)),
        ));
    };
    let registro = registro_da_pasta(&pasta);
    let dentro_de = |base: &Path| pasta.parent().is_some_and(|p| mesma(p, base));
    let legada = registro.is_none() && dentro_de(&caminhos::fixas());
    if registro.is_none() && !legada && !dentro_de(&caminhos::abas()) {
        return Err(Recusa::nova(
            "armazem-desconhecido",
            format!("O Claude desta aba usa um login que o Keep não conhece ({}); a troca a quente não mexe nele.", pasta.display()),
        ));
    }
    let alvo = match (para, conta) {
        (SEGUIR_ORDEM, Some(c)) => contas::achar(lista, c),
        // Sem conta com folga, a aba fica na conta em que roda.
        (SEGUIR_ORDEM, None) => conta_da_ordem(lista, registro.as_ref().and_then(|(_, r)| conta_por_dono(lista, &r.dono))),
        _ => conta_da_escolha(lista, para, None),
    }
    .filter(|c| c.engine == Motor::Claude)
    .ok_or_else(|| {
        if para == SEGUIR_ORDEM {
            Recusa::nova("sem-conta", "Não há conta do Claude ligada em que esta aba possa rodar: ligue uma no rodapé, ou entre noutra pelo +.")
        } else {
            Recusa::nova("sem-conta", "Essa conta não está no Keep. Entre nela pelo + do rodapé.")
        }
    })?;
    let sem_remote_control = remote_control::conferir(alvo);
    if sem_remote_control != Ok(false) && !remote_control::travado(pid) {
        return Err(match sem_remote_control {
            Err(e) => Recusa::nova("erro", format!("Não dá para saber se essa conta abre o Remote Control: {e}. A aba não trocou de conta.")),
            Ok(_) => Recusa::nova(
                REABRIR,
                format!(
                    "A {} não abre o Remote Control, e o Claude desta aba subiu podendo abri-lo: a conversa só entra nela reaberta.",
                    rotulo_em(lista, &alvo.order_key)
                ),
            ),
        });
    }
    // A conversa que vai rodar o Fable na conta nova entra nela reaberta (`vai_ao_fable`).
    let muda_de_conta = registro.as_ref().is_none_or(|(_, r)| r.dono != alvo.key);
    if muda_de_conta && vai_ao_fable(alvo, crate::abas::no_fable(pid)) {
        return Err(Recusa::nova(
            REABRIR,
            format!(
                "A conversa vai rodar o Fable na {}, e o Claude aberto pode guardar da conta de antes a trava de que o Fable exige créditos: a conversa só entra nela reaberta.",
                rotulo_em(lista, &alvo.order_key)
            ),
        ));
    }
    // A conversa gravada noutra conta: o Claude aberto guarda o dono dela, e a conta nova pararia o próximo pedido em
    // "This session belongs to another account" (`dono_da_conversa`). Ela entra na conta nova reaberta, já passada para
    // ela; o Claude ainda sem conversa troca a quente.
    if let Some(id) = crate::dono_da_conversa::aberta_de_outra(pid, &alvo.key) {
        return Err(Recusa::nova(
            REABRIR,
            format!(
                "A conversa desta aba ({id}) é de outra conta, e o Claude aberto não a leva para a {}: ela entra nela reaberta.",
                rotulo_em(lista, &alvo.order_key)
            ),
        ));
    }
    let f = fonte_renovando(alvo).ok_or_else(|| {
        Recusa::nova(
            "precisa-login",
            format!("A conta {} não tem um login em dia para as abas.", rotulo_em(lista, &alvo.order_key)),
        )
    })?;
    let _e = trava_estado().map_err(|e| Recusa::nova("erro", e))?;
    let mut estado = le_estado();
    let chave = registro.as_ref().map(|(k, _)| k.clone()).unwrap_or_else(|| {
        let nome = pasta.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if legada { format!("fixa-{nome}") } else { nome }
    });
    let antes = estado.abas.get(&chave).cloned().unwrap_or_default();
    let shell_vivo = processos::inicio_ms(shell);
    let (escolha_por, escolha_quando) = origem_da_escolha(Some(&antes), para, por);
    let registro_de = |conta: &str, dono: &str| Registro {
        pasta: pasta.clone(),
        conta: conta.to_string(),
        dono: dono.to_string(),
        escolha: para.to_string(),
        escolha_por: escolha_por.clone(),
        escolha_quando: escolha_quando.clone(),
        ws: ws.to_string(),
        aba,
        shell: if shell_vivo.is_some() { shell } else { antes.shell },
        nascimento: shell_vivo.unwrap_or(antes.nascimento),
        legada: legada || antes.legada,
        em: agora(),
        chrome_pendente_desde: if antes.dono != dono { Some(agora()) } else { antes.chrome_pendente_desde },
        falha: None,
    };
    if legada {
        // A pasta vira armazém de aba e entra no estado na hora: daqui em
        // diante quem a alimenta é a renovação, mesmo se a gravação abaixo
        // falhar.
        let dono = converte(&pasta, pid, lista)?.map(|d| d.uuid).unwrap_or_default();
        let conta = conta_por_dono(lista, &dono).map(|c| c.order_key.clone()).unwrap_or_default();
        estado.abas.insert(chave.clone(), registro_de(&conta, &dono));
        grava_estado(&estado).map_err(|e| Recusa::nova("erro", e))?;
    }
    {
        let t = TravasDaPasta::pega(&pasta).map_err(|e| Recusa::nova("ocupada", e))?;
        if !legada {
            // Um /login feito na aba: o login sai do armazém antes da troca.
            tira_o_refresh(&t, &pasta, lista, None).map_err(|e| Recusa::nova("erro", e))?;
        }
        grava_travado(&t, &pasta, &so_acesso(&f.oauth)).map_err(|e| Recusa::nova("erro", e))?;
    }
    let igual = antes.dono == alvo.key && antes.escolha == para;
    estado.abas.insert(chave, registro_de(&alvo.order_key, &alvo.key));
    grava_estado(&estado).map_err(|e| Recusa::nova("erro", e))?;
    Ok(if igual { Feito::Ja(alvo.order_key.clone()) } else { Feito::Trocou(alvo.order_key.clone()) })
}

// ---------------------------------------------------------------- conexão do Chrome

const RECONECTAR_CHROME: &str = "/mcp reconnect claude-in-chrome";
// O Claude 2.1.296 guarda o login em cache por 30 s. Reconectar antes disso
// pode autenticar de novo a ponte na conta anterior.
pub(crate) const CACHE_LOGIN_MS: u64 = 32_000;

fn comando_na_caixa(tela: &str, comando: &str) -> bool {
    let (linhas, limpas) = crate::tela::as_duas(tela);
    let Some(i) = linhas.iter().rposition(|l| l.trim().starts_with('❯')) else { return false };
    // A sugestão da caixa vazia é esmaecida; o nome de um comando local
    // válido também é. Ao confirmar o comando, precisamos do nome inteiro.
    let linha = if comando.is_empty() { &limpas[i] } else { &linhas[i] };
    if linha.trim().strip_prefix('❯').map(str::trim) != Some(comando) {
        return false;
    }
    // Uma primeira linha vazia não significa que um rascunho multilinha está vazio.
    for (linha, limpa) in linhas[i + 1..].iter().zip(&limpas[i + 1..]) {
        let linha = linha.trim();
        if linha.chars().take_while(|c| matches!(c, '─' | '▔' | '━')).count() >= 8 {
            return true;
        }
        if !limpa.trim().is_empty() {
            return false;
        }
    }
    false
}

fn concluir_reconexao(chave: &str, dono: &str, desde: u64) -> Result<(), String> {
    let _e = trava_estado()?;
    let mut estado = le_estado();
    if let Some(r) = estado.abas.get_mut(chave) {
        // Uma troca posterior ainda precisa de sua própria reconexão.
        if r.dono == dono && r.chrome_pendente_desde == Some(desde) {
            r.chrome_pendente_desde = None;
            grava_estado(&estado)?;
        }
    }
    Ok(())
}

/// A conta de inferência é relida pelo Claude, mas uma conexão MCP já
/// aberta continua autenticada na conta anterior. Usa o comando local do
/// Claude para renovar somente essa conexão, sem inferência, /exit ou login.
/// Nunca digita em aba trabalhando, diálogo, rascunho ou vínculo deduzido.
pub fn reconectar_chrome() -> Vec<(String, String)> {
    // A rodada periódica e o diagnóstico podem chegar juntos. Só um deles
    // pode digitar; a trava se solta inclusive quando o processo termina.
    let Ok(trava) = std::fs::OpenOptions::new().create(true).truncate(false).write(true)
        .open(caminhos::abas().join("chrome-reconexao.trava")) else { return vec![] };
    if trava.try_lock().is_err() {
        return vec![];
    }
    let _trava = TravaDoEstado(trava);
    let pendentes: Vec<_> = le_estado()
        .abas
        .into_iter()
        .filter_map(|(chave, r)| {
            let desde = r.chrome_pendente_desde?;
            (agora().saturating_sub(desde) >= CACHE_LOGIN_MS).then_some((chave, r, desde))
        })
        .collect();
    if pendentes.is_empty() {
        return vec![];
    }
    let Ok(retrato) = crate::daemon::listar() else {
        return vec![];
    };
    if !retrato.exato {
        return vec![];
    }
    let mut saida = vec![];
    for (chave, r, desde) in pendentes {
        // A aba pelo shell dela: o registro guarda a área e o número de quando a
        // conta foi trocada, e a aba pode ter mudado de área depois.
        let Some(aba) = retrato.abas.iter().find(|a| !a.info.finished && a.info.shell_pid == r.shell) else {
            continue;
        };
        if !mesmo_processo(r.shell, r.nascimento) {
            continue;
        }
        let pid = aba.info.pid;
        if usize::from(aba.info.cols) < RECONECTAR_CHROME.chars().count() + 2 {
            continue;
        }
        if crate::tela::programa(&aba.info.command) != crate::tela::Programa::Claude
            || processos::variavel(pid, VAR).as_deref() != r.pasta.to_str()
        {
            continue;
        }
        // Uma sessão que abriu depois da troca já nasceu na conta nova.
        if processos::inicio_ms(pid).is_some_and(|inicio| inicio >= desde) {
            let _ = concluir_reconexao(&chave, &r.dono, desde);
            continue;
        }
        // Ociosa com um shell em segundo plano ("shell"), a sessão aceita um
        // comando local: só a tela (turno, diálogo, rascunho) decide.
        let sessao = crate::sessoes::sessao_claude(pid).filter(|s| s.status != "shell");
        if crate::trocar::situacao(aba, &crate::tela::Programa::Claude, sessao.as_ref()).0
            != crate::tela::Estado::Livre
        {
            continue;
        }
        // Relê a identidade imediatamente antes de tocar no terminal.
        let Ok(atual) = crate::daemon::listar() else {
            continue;
        };
        let Some(aba) = atual
            .abas
            .iter()
            .find(|a| atual.exato && !a.info.finished && a.info.pid == pid && a.info.shell_pid == r.shell)
        else {
            continue;
        };
        let (ws, id) = (aba.ws.clone(), aba.info.id);
        let Ok(tela) = crate::daemon::tela_vt(&ws, id) else {
            continue;
        };
        if !comando_na_caixa(&tela, "") {
            continue;
        }
        let Ok(mut teclado) = crate::daemon::Teclado::liga(aba) else {
            continue;
        };
        if teclado.manda(RECONECTAR_CHROME.as_bytes()).is_err() {
            continue;
        }
        let visto =
            crate::daemon::espera(Duration::from_secs(3), Duration::from_millis(100), || {
                let tela = crate::daemon::tela_vt(&ws, id).ok()?;
                comando_na_caixa(&tela, RECONECTAR_CHROME).then_some(())
            });
        if visto.is_some() && teclado.manda(b"\r").is_ok() {
            let _ = concluir_reconexao(&chave, &r.dono, desde);
            saida.push((
                chave,
                "reconexão do Chrome solicitada na conta da aba".into(),
            ));
        }
        // No máximo uma interação com terminal por rodada de renovação.
        break;
    }
    saida
}

// ------------------------------------------------------- conta excluída

/// As abas presas numa conta que sai do Keep (`crate::excluir`) passam a seguir a ordem: a escolha de cada armazém de
/// aba que nomeia a conta (qualquer chave dela) vira `claude:ordem`, com `por` como origem. Devolve as abas, (workspace,
/// número). A conta delas não muda aqui: a troca e a rodada de `espalhar` é que as levam para outra.
pub fn soltar_escolha(conta: &Conta, por: &str) -> Result<Vec<(String, u32)>, String> {
    let _e = trava_estado()?;
    let mut estado = le_estado();
    let mut soltas = Vec::new();
    for r in estado.abas.values_mut().filter(|r| conta.e(&r.escolha)) {
        let (escolha_por, escolha_quando) = origem_da_escolha(Some(&*r), SEGUIR_ORDEM, por);
        r.escolha = SEGUIR_ORDEM.into();
        r.escolha_por = escolha_por;
        r.escolha_quando = escolha_quando;
        soltas.push((r.ws.clone(), r.aba));
    }
    if !soltas.is_empty() {
        grava_estado(&estado)?;
    }
    Ok(soltas)
}

/// Apaga o acesso que os armazéns das abas ainda têm da conta de dono `dono`, que saiu do Keep sem outra conta do
/// Claude para recebê-las: o Claude delas fica sem login até outra conta entrar (a rodada de `espalhar` põe o acesso
/// dela). O armazém e o registro ficam. Devolve as chaves dos armazéns apagados.
pub fn esquecer_dono(dono: &str) -> Vec<String> {
    let Ok(_e) = trava_estado() else { return Vec::new() };
    let mut estado = le_estado();
    let mut apagados = Vec::new();
    for (chave, r) in estado.abas.iter_mut().filter(|(_, r)| !dono.is_empty() && r.dono == dono) {
        if !pasta_de_armazem(&r.pasta) {
            continue;
        }
        let Ok(_t) = TravasDaPasta::pega(&r.pasta) else { continue };
        if credencial::apagar(&credencial::local_fixa(&r.pasta)).is_ok() {
            r.falha = Some("a conta da aba saiu do Keep, e não há outra do Claude".into());
            apagados.push(chave.clone());
        }
    }
    if !apagados.is_empty() {
        let _ = grava_estado(&estado);
    }
    apagados
}

// ---------------------------------------------------------------- espalhar

/// O que uma rodada de `espalhar` fez.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Espalhado {
    /// Armazéns que passaram para outra conta: (chave, conta).
    pub trocadas: Vec<(String, String)>,
    /// Armazéns que receberam o acesso renovado da mesma conta.
    pub atualizadas: usize,
    /// Armazéns de abas que acabaram, apagados.
    pub apagadas: Vec<String>,
    pub falhas: Vec<(String, String)>,
}

impl Espalhado {
    pub fn json(&self) -> Value {
        json!({
            "trocadas": self.trocadas.iter().map(|(c, k)| json!({ "chave": c, "conta": k })).collect::<Vec<_>>(),
            "atualizadas": self.atualizadas,
            "apagadas": self.apagadas,
            "falhas": self.falhas.iter().map(|(c, m)| json!({ "chave": c, "motivo": m })).collect::<Vec<_>>(),
        })
    }
}

/// O que a rodada fez com um armazém.
enum Passo {
    Nada,
    Atualizado,
    Trocado(String),
}

/// Um armazém de aba na rodada: o login feito nela sai (e vira a escolha
/// dela), e o acesso atual do dono da conta entra.
fn espalha_um(r: &mut Registro, lista: &[Conta]) -> Result<Passo, String> {
    let t = TravasDaPasta::pega(&r.pasta)?;
    if let Some(d) = tira_o_refresh(&t, &r.pasta, lista, None)? {
        if d.uuid != r.dono {
            // Login noutra conta, feito na aba: é a escolha dela.
            if let Some(c) = conta_por_dono(&contas::listar(false), &d.uuid) {
                (r.escolha_por, r.escolha_quando) = origem_da_escolha(Some(&*r), &c.order_key, POR_LOGIN);
                r.escolha = c.order_key.clone();
                r.conta = c.order_key.clone();
            }
            r.dono = d.uuid;
        }
    }
    let agora_lista;
    let lista = if r.dono.is_empty() || conta_por_dono(lista, &r.dono).is_some() {
        lista
    } else {
        // Uma conta que acabou de aparecer (um login feito na aba).
        agora_lista = contas::listar(false);
        &agora_lista
    };
    let manter = conta_por_dono(lista, &r.dono);
    let alvo = conta_da_escolha(lista, &r.escolha, manter).ok_or_else(|| {
        if r.escolha == SEGUIR_ORDEM {
            "não há conta do Claude em que a aba possa rodar".to_string()
        } else {
            "a conta da aba não está mais no Keep".to_string()
        }
    })?;
    let trocou = alvo.key != r.dono;
    if trocou {
        let abertos = usos().remove(&normal(&r.pasta)).unwrap_or_default();
        if remote_control::protegida(alvo) && abertos.iter().any(|pid| !remote_control::travado(*pid)) {
            return Err(format!("a {} não abre o Remote Control: a conversa só entra nela reaberta", rotulo_em(lista, &alvo.order_key)));
        }
        // O Claude aberto numa conversa de outra conta pararia no próximo pedido (`dono_da_conversa`).
        if abertos.iter().any(|pid| crate::dono_da_conversa::aberta_de_outra(*pid, &alvo.key).is_some()) {
            return Err(format!("a conversa da aba só entra na {} reaberta", rotulo_em(lista, &alvo.order_key)));
        }
    }
    let f = fonte(alvo).ok_or_else(|| format!("a conta {} está sem login em dia", rotulo_em(lista, &alvo.order_key)))?;
    let gravou = grava_travado(&t, &r.pasta, &so_acesso(&f.oauth))?;
    if trocou {
        r.chrome_pendente_desde = Some(agora());
    }
    r.dono = alvo.key.clone();
    r.conta = alvo.order_key.clone();
    if gravou || trocou {
        r.em = agora();
    }
    Ok(if trocou {
        Passo::Trocado(alvo.order_key.clone())
    } else if gravou {
        Passo::Atualizado
    } else {
        Passo::Nada
    })
}

/// A rodada: cada armazém de aba recebe o acesso atual do dono da conta dele
/// (com o kit, quem segue a ordem passa para a conta que o kit pôs no login
/// global); o de uma aba que acabou, sem ninguém mais rodando nele, é
/// apagado. Um problema num armazém aparece uma vez, quando surge (fica no
/// registro dele), e não a cada rodada.
pub fn espalhar(lista: &[Conta]) -> Espalhado {
    let mut saida = Espalhado::default();
    let Ok(_e) = trava_estado() else {
        saida.falhas.push(("estado".into(), "o estado dos armazéns das abas está preso".into()));
        return saida;
    };
    let mut estado = le_estado();
    let mut em_uso: Option<HashMap<String, Vec<u32>>> = None;
    let antes = estado.clone();
    let chaves: Vec<String> = estado.abas.keys().cloned().collect();
    for chave in chaves {
        let mut r = estado.abas[&chave].clone();
        if !r.pasta.is_dir() {
            estado.abas.remove(&chave);
            continue;
        }
        if !pasta_de_armazem(&r.pasta) {
            // Nem apaga, nem grava: o registro de uma pasta que não é do Keep sai do estado.
            saida.falhas.push((chave.clone(), format!("{} não é um armazém do Keep; tirei o registro", r.pasta.display())));
            estado.abas.remove(&chave);
            continue;
        }
        if !mesmo_processo(r.shell, r.nascimento) {
            let usos = em_uso.get_or_insert_with(usos);
            if usos.get(&normal(&r.pasta)).is_none_or(Vec::is_empty) {
                match apaga(&r) {
                    Ok(()) => {
                        estado.abas.remove(&chave);
                        saida.apagadas.push(chave);
                    }
                    Err(e) => saida.falhas.push((chave, format!("não apaguei o armazém: {e}"))),
                }
                continue;
            }
        }
        match espalha_um(&mut r, lista) {
            Ok(passo) => {
                r.falha = None;
                match passo {
                    Passo::Trocado(conta) => saida.trocadas.push((chave.clone(), conta)),
                    Passo::Atualizado => saida.atualizadas += 1,
                    Passo::Nada => {}
                }
            }
            Err(e) => {
                if r.falha.as_deref() != Some(e.as_str()) {
                    saida.falhas.push((chave.clone(), e.clone()));
                }
                r.falha = Some(e);
            }
        }
        estado.abas.insert(chave, r);
    }
    // Pastas em abas/ que o estado não conhece (um `preparar` que caiu no
    // meio): sem ninguém rodando nelas, saem.
    if let Ok(dir) = std::fs::read_dir(caminhos::abas()) {
        for p in dir.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_dir()) {
            if estado.abas.values().any(|r| mesma(&r.pasta, &p)) {
                continue;
            }
            let usos = em_uso.get_or_insert_with(usos);
            if usos.get(&normal(&p)).is_none_or(Vec::is_empty) {
                let nome = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                match apaga(&Registro { pasta: p.clone(), ..Default::default() }) {
                    Ok(()) => saida.apagadas.push(nome),
                    Err(e) => saida.falhas.push((nome, format!("não apaguei o armazém solto: {e}"))),
                }
            }
        }
    }
    if estado.abas != antes.abas {
        if let Err(e) = grava_estado(&estado) {
            saida.falhas.push(("estado".into(), e));
        }
    }
    saida
}

#[cfg(all(test, unix))]
pub(crate) mod testes;
