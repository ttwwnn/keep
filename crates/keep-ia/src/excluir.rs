//! Excluir uma conta de IA do Keep (pedido de 04/12/2026: "quero que seja possível retirar uma conta de IA do Keep,
//! era pra ter um botão para excluir com um popup de confirmação").
//!
//! `keep ia contas excluir <chave> [--seco] [--ultima]`:
//! - `--seco` só diz o que faria: a conta, as abas que a usam, o que sai do computador e a pergunta pronta para o app
//!   mostrar (título, texto e botão);
//! - sem ele, as abas saem da conta, os logins dela são apagados e ela sai da fila. A última conta de um serviço (o
//!   Claude ou o GPT) só sai com `--ultima`: sem ela, as conversas daquele serviço ficam sem conta.
//!
//! A ordem importa. Primeiro as abas: a troca de uma aba que roda direto na pasta fixa da conta muda o login para uma
//! pasta nova, que sai junto. Depois os logins, sob a trava da renovação (uma rodada que já leu um deles não o grava de
//! volta) e as travas do Claude Code em cada armazém. Por fim a fila e as chavinhas.
//!
//! O que sai, por armazém (`docs/ia.md`, "Excluir uma conta"):
//! - o login global do Claude Code: só a chave `claudeAiOauth`, como o `/logout` do próprio Claude Code faz; o resto
//!   (o `mcpOAuth` dos servidores MCP) fica. No macOS, o item do Chaveiro e a cópia em `~/.claude/.credentials.json`;
//! - a pasta fixa: o login dela (o item do Chaveiro, ou o `.credentials.json`) e a pasta, que só guarda o login;
//! - o slot do cofre do kit. Com o kit ligado quem cuida das contas do Claude é ele, e a exclusão é recusada;
//! - o GPT: o `auth.json` do `CODEX_HOME` da conta. O resto da pasta (configuração, histórico de comandos, bancos do
//!   Codex) fica, e as conversas, que moram no `~/.codex/sessions`, também.
//!
//! Nunca as conversas, nem o que é de outra conta.
//!
//! As abas. A escolha guardada que nomeia a conta (o armazém da aba, a conversa hibernada) passa a seguir a ordem (no
//! GPT, a outra conta do GPT). A aba aberta nela vai para a primeira conta do Claude que roda, a quente, ou, no Codex,
//! para a primeira outra conta do GPT. A que não troca agora (trabalhando, com um diálogo na frente) fica dita em
//! `pendentes`: a do Claude, a sincronização da ordem leva na rodada seguinte; a do Codex, a pessoa troca pelo menu
//! dela. Sem outra conta do Claude que rode, o acesso da conta excluída sai também dos armazéns das abas.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};

use crate::abas::{self, SEGUIR_ORDEM};
use crate::cli::{Args, responde, uso_errado};
use crate::contas::credencial::{self, Lido, Local};
use crate::contas::{self, Armazem, Conta, Motor};
use crate::renovar::{TRAVA_GRAVAR, TRAVA_RENOVAR, TravaDoCli};
use crate::trocar::{self, Pedido, Recusa};
use crate::{caminhos, daemon, quente, renovar};

/// De onde veio a mudança, no registro da escolha das abas e no da fila.
pub const POR: &str = "conta excluída";

/// Uma aba que usa a conta: roda nela, ou a escolheu.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct AbaDaConta {
    pub ws: String,
    pub aba: u32,
    /// `claude` ou `codex`.
    pub agente: String,
    /// O título da aba, sem o sinal de atividade do começo; vazio quando ela não tem.
    pub titulo: String,
    /// A conversa está hibernada: volta na conta nova quando a aba for aberta.
    pub hibernada: bool,
    /// O Claude roda direto num login da conta, sem o armazém da aba: não troca sem sair dele.
    pub direta: bool,
}

impl AbaDaConta {
    fn nome(&self) -> String {
        if self.titulo.is_empty() { format!("{}, aba {}", self.ws, self.aba) } else { format!("“{}” ({})", self.titulo, self.ws) }
    }

    fn json(&self) -> Value {
        json!({ "ws": self.ws, "aba": self.aba })
    }
}

/// O que a exclusão de uma conta faria.
#[derive(Clone, Debug)]
pub struct Plano {
    pub conta: Conta,
    /// `IA·n`, como o rodapé a numera agora.
    pub rotulo: String,
    /// A última conta do serviço dela.
    pub ultima: bool,
    /// Para onde vão as abas dela (a chave), se há conta que as receba.
    pub destino: Option<String>,
    /// O destino como a pessoa o vê: `IA·n (e-mail)`.
    pub rotulo_destino: Option<String>,
    pub abas: Vec<AbaDaConta>,
    /// O que sai deste computador, uma linha por armazém.
    pub apaga: Vec<String>,
}

fn servico(m: Motor) -> &'static str {
    match m {
        Motor::Claude => "Claude",
        Motor::Codex => "GPT",
        Motor::Gemini => "Gemini",
    }
}

/// O título de uma aba sem o sinal de atividade que o programa põe no começo (✳, ◆, o pião), e curto.
fn titulo_limpo(t: &str) -> String {
    let t = t.trim_start_matches(|c: char| !c.is_alphanumeric()).trim();
    let curto: String = t.chars().take(48).collect();
    if curto.len() < t.len() { format!("{curto}…") } else { curto }
}

/// O que sai deste computador com cada armazém, para quem lê.
fn descreve(a: &Armazem) -> String {
    match a {
        Armazem::Global => "o login padrão do Claude Code (o claude aberto fora do Keep também deixa esta conta)".into(),
        Armazem::Fixa { .. } => "a pasta de login próprio da conta no Keep".into(),
        Armazem::Cofre { .. } => "a cópia da conta no cofre do kit".into(),
        Armazem::Codex { principal: true, .. } => {
            "o login do Codex em ~/.codex (o codex aberto fora do Keep também deixa esta conta)".into()
        }
        Armazem::Gemini => "o login do Google no Antigravity CLI (o agy aberto fora do Keep também deixa esta conta)".into(),
        Armazem::Codex { home, .. } => {
            format!("o login da conta em ~/.codex-contas/{}", home.file_name().map(|n| n.to_string_lossy()).unwrap_or_default())
        }
    }
}

/// O arquivo das conversas hibernadas (`keep restauro`, `adormecer.rs`).
fn arquivo_hibernadas() -> PathBuf {
    caminhos::restauro().join("adormecidas.json")
}

/// As conversas hibernadas do keepd de agora que voltam na conta.
fn hibernadas(r: &daemon::Retrato, conta: &Conta) -> Vec<(String, u32)> {
    let Some(v) = std::fs::read(arquivo_hibernadas()).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else {
        return Vec::new();
    };
    let k = &v["keepd"];
    let deste = k["pid"].as_u64() == Some(r.daemon.pid as u64)
        && (r.daemon.started_ms == 0 || k["inicio_ms"].as_u64() == Some(r.daemon.started_ms));
    if !deste {
        return Vec::new();
    }
    v["abas"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| e["ia"]["conta"].as_str().is_some_and(|c| conta.e(c)))
        .filter_map(|e| Some((e["workspace"].as_str()?.to_string(), u32::try_from(e["aba"].as_u64()?).ok()?)))
        .collect()
}

/// As conversas hibernadas na conta passam a voltar em `nova`. Todas as do arquivo, de qualquer keepd: a de outro
/// keepd não volta mais, e mudá-la não faz mal. Devolve quantas.
fn soltar_hibernadas(conta: &Conta, nova: &str) -> Result<usize, String> {
    let arquivo = arquivo_hibernadas();
    let Some(pasta) = arquivo.parent() else { return Ok(0) };
    if !arquivo.is_file() {
        return Ok(0);
    }
    // A mesma trava de quem adormece e acorda as abas.
    let _trava = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(pasta.join(".adormecidas.lock"))
        .ok()
        .filter(|f| f.lock().is_ok());
    let Some(mut v) = std::fs::read(&arquivo).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else {
        return Ok(0);
    };
    let mut n = 0;
    for e in v["abas"].as_array_mut().into_iter().flatten() {
        if e["ia"]["conta"].as_str().is_some_and(|c| conta.e(c)) {
            e["ia"]["conta"] = Value::String(nova.to_string());
            n += 1;
        }
    }
    if n > 0 {
        let bytes = serde_json::to_vec_pretty(&v).map_err(|e| e.to_string())?;
        caminhos::grava_privado(&arquivo, &bytes).map_err(|e| format!("não gravei as conversas hibernadas: {e}"))?;
    }
    Ok(n)
}

/// O que excluir a conta `chave` faria. Recusa a conta que não existe e, com o kit cuidando das contas do Claude, as
/// do Claude.
pub fn plano(chave: &str) -> Result<Plano, Recusa> {
    let lista = contas::listar(true);
    let Some(conta) = contas::achar(&lista, chave).cloned() else {
        return Err(Recusa::nova("sem-conta", format!("Não há a conta “{chave}” no Keep.")));
    };
    if conta.engine == Motor::Claude && contas::gerente_externo() {
        return Err(Recusa::nova(
            "gerente-externo",
            "Neste computador quem cuida das contas do Claude é o kit: tire a conta por ele.",
        ));
    }
    let rotulo = trocar::rotulo_em(&lista, &conta.order_key);
    let mesma = |c: &Conta| c.engine == conta.engine && c.key == conta.key;
    let outras: Vec<Conta> = lista.iter().filter(|c| !mesma(c)).cloned().collect();
    let ultima = !outras.iter().any(|c| c.engine == conta.engine);
    let destino = match conta.engine {
        Motor::Claude => quente::conta_da_ordem(&outras, None).map(|c| c.order_key.clone()),
        // Só uma ligada no rodapé (`uso::Linha::usavel`), como a ordem faz no Claude.
        Motor::Codex => outras
            .iter()
            .find(|c| c.engine == Motor::Codex && c.codex_home().is_some() && crate::uso::usavel(c, None))
            .map(|c| c.order_key.clone()),
        Motor::Gemini => None,
    };
    let rotulo_destino = destino.as_deref().map(|d| {
        let email = contas::achar(&lista, d).and_then(|c| c.email.clone());
        let n = trocar::rotulo_em(&lista, d);
        match email {
            Some(e) => format!("{n} ({e})"),
            None => n,
        }
    });
    let mut abas = Vec::new();
    if let Ok(r) = daemon::listar() {
        for i in abas::das_abas(&r, &lista) {
            let nela = conta.e(&i.conta) || i.atual.as_deref().is_some_and(|k| conta.e(k));
            if !nela {
                continue;
            }
            let titulo = r.aba(&i.workspace, i.aba).map(|a| titulo_limpo(&a.info.title)).unwrap_or_default();
            let direta = i.agente == "claude" && quente::registro_do_processo(i.pid).is_none();
            abas.push(AbaDaConta { ws: i.workspace, aba: i.aba, agente: i.agente, titulo, hibernada: false, direta });
        }
        for (ws, aba) in hibernadas(&r, &conta) {
            let titulo = r.aba(&ws, aba).map(|a| titulo_limpo(&a.info.title)).unwrap_or_default();
            let agente = conta.engine.programa().to_string();
            abas.push(AbaDaConta { ws, aba, agente, titulo, hibernada: true, direta: false });
        }
    }
    let mut apaga: Vec<String> = Vec::new();
    for a in &conta.armazens {
        let d = descreve(a);
        if !apaga.contains(&d) {
            apaga.push(d);
        }
    }
    Ok(Plano { conta, rotulo, ultima, destino, rotulo_destino, abas, apaga })
}

impl Plano {
    /// A pergunta que o app mostra antes de excluir: o título, o texto (o primeiro parágrafo, o que acontece; depois,
    /// o que sai e as abas) e o botão.
    pub fn pergunta(&self) -> (String, String, String) {
        let s = servico(self.conta.engine);
        let email = self.conta.email.as_deref().map(|e| format!(" ({e})")).unwrap_or_default();
        let titulo = if self.ultima {
            format!("Excluir a {}{email}, a última conta do {s}?", self.rotulo)
        } else {
            format!("Excluir a conta {} do {s}{email}?", self.rotulo)
        };
        let mut texto = String::from(
            "O Keep apaga o login desta conta neste computador e a tira da ordem de prioridade. As conversas e as \
             outras contas ficam como estão; para usar esta conta de novo, entre nela pelo + do rodapé.",
        );
        if !self.apaga.is_empty() {
            texto.push_str("\n\nSai deste computador:");
            for a in &self.apaga {
                texto.push_str(&format!("\n• {a}"));
            }
        }
        if self.ultima {
            texto.push_str(&format!(
                "\n\nÉ a última conta do {s} no Keep: as conversas do {s} ficam sem conta até você entrar em outra pelo + \
                 do rodapé."
            ));
        }
        let abertas: Vec<&AbaDaConta> = self.abas.iter().filter(|a| !a.hibernada).collect();
        if !abertas.is_empty() {
            let nomes: Vec<String> = abertas.iter().map(|a| a.nome()).collect();
            texto.push_str(&format!("\n\nAbas nesta conta ({}): {}.", abertas.len(), nomes.join(", ")));
            match (&self.rotulo_destino, self.conta.engine) {
                (Some(d), Motor::Claude) => texto.push_str(&format!(" Elas passam a seguir a ordem e vão para a {d}.")),
                (Some(d), _) => texto.push_str(&format!(
                    " Elas passam para a {d}, na mesma conversa; a que estiver trabalhando agora fica, e você a troca \
                     pelo menu dela."
                )),
                (None, _) if self.ultima => {}
                (None, _) => texto.push_str(&format!(
                    " Nenhuma outra conta do {s} ligada tem login em dia para recebê-las: elas ficam sem conta até uma ter."
                )),
            }
        }
        let diretas: Vec<String> = abertas.iter().filter(|a| a.direta).map(|a| a.nome()).collect();
        if !diretas.is_empty() {
            texto.push_str(&format!(
                "\n\n{} roda{} o Claude direto neste login e fica{} sem conta: saia do Claude (/exit) e retome a conversa \
                 (claude --resume) para ir a outra.",
                diretas.join(", "),
                if diretas.len() > 1 { "m" } else { "" },
                if diretas.len() > 1 { "m" } else { "" },
            ));
        }
        let hib = self.abas.iter().filter(|a| a.hibernada).count();
        if hib > 0 {
            let onde = match (self.conta.engine, &self.rotulo_destino) {
                (Motor::Claude, _) => "seguindo a ordem".to_string(),
                (_, Some(d)) => format!("na {d}"),
                (_, None) => "sem conta".to_string(),
            };
            texto.push_str(&format!(
                "\n\nConversas hibernadas nesta conta: {hib}. Voltam {onde} quando a aba for aberta."
            ));
        }
        (titulo, texto, "Excluir Conta".into())
    }

    pub fn json(&self) -> Value {
        let (titulo, detalhe, acao) = self.pergunta();
        json!({
            "ok": true,
            "conta": self.conta.order_key,
            "rotulo": self.rotulo,
            "email": self.conta.email,
            "servico": self.conta.engine,
            "ultima": self.ultima,
            "destino": self.destino,
            "abas": self.abas,
            "apaga": self.apaga,
            "pergunta": { "titulo": titulo, "detalhe": detalhe, "acao": acao },
        })
    }
}

// ------------------------------------------------------------ os logins

/// Tira o `claudeAiOauth` de um local, como o `/logout` do Claude Code: o resto (o `mcpOAuth`) fica, e sem resto o
/// item (ou o arquivo) sai.
fn sem_login(local: &Local) -> Result<(), String> {
    match credencial::ler(local) {
        Lido::Ausente => Ok(()),
        Lido::Ilegivel(por) => Err(format!("o login não se lê ({por})")),
        Lido::Ok(mut v) => {
            let Some(o) = v.as_object_mut() else { return Err("o login não é um objeto".into()) };
            if o.remove("claudeAiOauth").is_none() {
                return Ok(());
            }
            if o.is_empty() { credencial::apagar(local) } else { credencial::gravar(local, &v) }
        }
    }
}

/// As duas travas do Claude Code numa pasta de armazém: nenhum Claude renova nem grava nele enquanto o Keep apaga.
fn travas(pasta: &Path) -> Result<(TravaDoCli, TravaDoCli), String> {
    let r = TravaDoCli::pega(pasta, TRAVA_RENOVAR, Duration::from_secs(10))
        .ok_or("o Claude Code está renovando este login agora; tente de novo")?;
    let g = TravaDoCli::pega(pasta, TRAVA_GRAVAR, Duration::from_secs(10))
        .ok_or("o Claude Code está gravando este login agora; tente de novo")?;
    Ok((r, g))
}

fn apaga_global() -> Result<(), String> {
    let pasta = caminhos::claude();
    let _t = travas(&pasta)?;
    // O Chaveiro e a cópia em arquivo que o Claude Code lê quando o Chaveiro não tem o item: as duas, ou a conta
    // voltaria pela que ficou.
    if credencial::usa_chaveiro() {
        sem_login(&Local::Chaveiro(credencial::SERVICO_GLOBAL.into()))?;
    }
    sem_login(&Local::Arquivo(pasta.join(".credentials.json")))
}

/// Se `p` é uma filha de verdade (não um link) de `base`.
fn filha_de(p: &Path, base: &Path) -> bool {
    let link = std::fs::symlink_metadata(p).map(|m| m.file_type().is_symlink()).unwrap_or(true);
    let (Ok(real), Ok(base)) = (std::fs::canonicalize(p), std::fs::canonicalize(base)) else { return false };
    !link && real.parent() == Some(base.as_path())
}

fn apaga_fixa(pasta: &Path) -> Result<(), String> {
    if !pasta.exists() {
        return credencial::apagar(&credencial::local_fixa(pasta));
    }
    if !filha_de(pasta, &caminhos::fixas()) {
        return Err(format!("{} não é uma pasta de login do Keep; não apago", pasta.display()));
    }
    {
        let _t = travas(pasta)?;
        credencial::apagar(&credencial::local_fixa(pasta))?;
    }
    // O Claude Code deixa ao lado a trava antiga da renovação (`<pasta>.lock`).
    let _ = std::fs::remove_dir_all(PathBuf::from(format!("{}.lock", pasta.display())));
    match std::fs::remove_dir_all(pasta) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("o login saiu, mas a pasta {} ficou ({e})", pasta.display())),
        _ => Ok(()),
    }
}

fn apaga_slot(arquivo: &Path) -> Result<(), String> {
    if !filha_de(arquivo, &caminhos::contas()) || arquivo.extension().is_none_or(|e| e != "json") {
        return Err(format!("{} não é um slot do cofre; não apago", arquivo.display()));
    }
    std::fs::remove_file(arquivo).map_err(|e| e.to_string())
}

fn apaga_codex(home: &Path) -> Result<(), String> {
    // Um link no lugar do `auth.json` sai como link: o arquivo para onde ele aponta fica.
    match std::fs::remove_file(home.join("auth.json")) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("não apaguei {}/auth.json ({e})", home.display())),
        _ => Ok(()),
    }
}

/// `agy logout`, e a conferência de que ele saiu mesmo: a conta só some da lista sem login.
fn apaga_gemini() -> Result<(), String> {
    crate::programas::roda_gemini(&["logout"]).ok_or("o agy não respondeu")?;
    match crate::programas::roda_gemini(&["login", "--status"]) {
        Some(dito) if dito.contains("not signed in") => contas::esquecer_gemini().map_err(|e| e.to_string()),
        _ => Err("o agy segue com o login".into()),
    }
}

fn apaga(a: &Armazem) -> Result<(), String> {
    match a {
        Armazem::Global => apaga_global(),
        Armazem::Fixa { pasta } => apaga_fixa(pasta),
        Armazem::Cofre { arquivo } => apaga_slot(arquivo),
        Armazem::Codex { home, .. } => apaga_codex(home),
        Armazem::Gemini => apaga_gemini(),
    }
}

// ------------------------------------------------------------- excluir

/// Exclui a conta `chave` (`ultima`: a pessoa confirmou que pode ser a última do serviço dela). Devolve o objeto da
/// resposta, sem `versao`.
pub fn excluir(chave: &str, ultima: bool) -> Result<Value, Recusa> {
    let p = plano(chave)?;
    let s = servico(p.conta.engine);
    if p.ultima && !ultima {
        return Err(Recusa::nova(
            "ultima-conta",
            format!(
                "A {} é a última conta do {s} no Keep: sem ela, as conversas do {s} ficam sem conta. Para excluí-la \
                 mesmo assim, confirme o aviso (keep ia contas excluir {} --ultima).",
                p.rotulo, p.conta.order_key
            ),
        ));
    }
    let claude = p.conta.engine == Motor::Claude;
    // Os logins do Claude moram no Chaveiro: trancado, nada se apaga, nem a conta das abas muda.
    if claude && credencial::usa_chaveiro() {
        if let Some(por) = credencial::chaveiro_indisponivel() {
            return Err(Recusa::nova("chaveiro", format!("{por}: a conta não foi excluída. Tente de novo com ele aberto.")));
        }
    }
    let _ = std::fs::create_dir_all(caminhos::estado());
    let trava = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(caminhos::estado().join("excluir.trava"))
        .map_err(|e| Recusa::nova("erro", e.to_string()))?;
    trava.try_lock().map_err(|_| Recusa::nova("em-andamento", "Outra conta está sendo excluída agora; tente de novo em instantes."))?;

    // 1. As escolhas guardadas que nomeiam a conta.
    let soltas = if claude { quente::soltar_escolha(&p.conta, POR).map_err(|e| Recusa::nova("erro", e))?.len() } else { 0 };
    let nova = if claude { Some(SEGUIR_ORDEM.to_string()) } else { p.destino.clone() };
    let hibernadas = match &nova {
        Some(n) => soltar_hibernadas(&p.conta, n).map_err(|e| Recusa::nova("erro", e))?,
        None => 0,
    };

    // 2. As abas abertas nela.
    let mut trocadas = Vec::new();
    let mut pendentes = Vec::new();
    for a in p.abas.iter().filter(|a| !a.hibernada) {
        let Some(destino) = &p.destino else {
            let mut j = a.json();
            j["motivo"] = json!("sem-outra-conta");
            j["detalhe"] = json!(format!("Não há outra conta do {s} ligada e com login em dia para receber a aba."));
            pendentes.push(j);
            continue;
        };
        let pedido = if claude {
            Pedido { ws: a.ws.clone(), aba: a.aba, para: SEGUIR_ORDEM.into(), conta: Some(destino.clone()), por: POR.into(), ..Default::default() }
        } else {
            Pedido { ws: a.ws.clone(), aba: a.aba, para: destino.clone(), por: POR.into(), ..Default::default() }
        };
        let mut j = a.json();
        match trocar::trocar(&pedido) {
            Ok(feito) => {
                j["feito"] = json!(feito);
                trocadas.push(j);
            }
            Err(e) => {
                j["motivo"] = json!(e.motivo);
                j["detalhe"] = json!(e.detalhe);
                j["direta"] = json!(a.direta);
                pendentes.push(j);
            }
        }
    }

    // 3. Um login feito dentro de uma aba e ainda não levado a uma pasta fixa passa a ser dela agora, para sair junto.
    if claude {
        let _ = quente::espalhar(&contas::listar(false));
    }

    // 4. Os logins, sob a trava da renovação.
    let rodada = renovar::trava_da_rodada(Duration::from_secs(30))
        .ok_or_else(|| Recusa::nova("ocupada", "A renovação dos logins está rodando agora; tente de novo em instantes."))?;
    let agora = contas::listar(false);
    let mut armazens = p.conta.armazens.clone();
    let mut chaves = p.conta.chaves();
    if let Some(c) = agora.iter().find(|c| c.engine == p.conta.engine && c.key == p.conta.key) {
        armazens.extend(c.armazens.iter().filter(|a| !p.conta.armazens.contains(a)).cloned());
        chaves.extend(c.chaves().into_iter().filter(|k| !p.conta.chaves().contains(k)));
    }
    let mut apagados = Vec::new();
    let mut falhas = Vec::new();
    for a in &armazens {
        match apaga(a) {
            Ok(()) => {
                let d = descreve(a);
                if !apagados.contains(&d) {
                    apagados.push(d);
                }
            }
            Err(e) => falhas.push(format!("{}: {e}", descreve(a))),
        }
    }
    renovar::esquecer(&armazens);
    if !falhas.is_empty() {
        let mut r = Recusa::nova(
            "erro",
            format!(
                "A {} não saiu de todo: {}. Ela segue na ordem; tente de novo.",
                p.rotulo,
                falhas.join("; ")
            ),
        );
        r.extras.insert("apagados".into(), json!(apagados));
        return Err(r);
    }
    // Esquecida antes da fila: com os logins já fora, a conta que voltar é nova mesmo se a fila não mudar.
    contas::esquecer(&p.conta);
    contas::tirar_da_ordem(&chaves).map_err(|e| Recusa::nova("erro", format!("os logins saíram, mas a fila não mudou: {e}")))?;
    drop(rodada);

    // 5. O que segue a conta: a lista dos modelos, e as abas que ainda têm o acesso dela.
    let lista = contas::listar(false);
    let _ = crate::modelos::ajustar(&lista);
    let mut sem_acesso: Vec<String> = Vec::new();
    if claude {
        let _ = quente::espalhar(&lista);
        if p.destino.is_none() {
            sem_acesso = quente::esquecer_dono(&p.conta.key);
        }
    }
    drop(trava);

    let email = p.conta.email.as_deref().map(|e| format!(" ({e})")).unwrap_or_default();
    let mut feito = format!("A {}{email} saiu do Keep.", p.rotulo);
    if !trocadas.is_empty() {
        let n = trocadas.len();
        let destino = p.rotulo_destino.clone().unwrap_or_default();
        feito.push_str(&if n == 1 { format!(" 1 aba foi para a {destino}.") } else { format!(" {n} abas foram para a {destino}.") });
    }
    // A aba que roda o Claude direto no login da conta não troca sem sair dele: a sincronização não a leva.
    let diretas = pendentes.iter().filter(|j| j["direta"] == json!(true)).count();
    let outras = pendentes.len() - diretas;
    let nao_trocaram = |n: usize| if n == 1 { "1 aba não trocou agora".to_string() } else { format!("{n} abas não trocaram agora") };
    if outras > 0 {
        let depois = match (claude, &p.destino) {
            (true, Some(_)) => "a sincronização da ordem as leva assim que estiverem livres",
            (false, Some(_)) => "troque a conta delas pelo menu da aba",
            (_, None) => "elas ficam sem conta até você entrar em outra pelo + do rodapé",
        };
        feito.push_str(&format!(" {}: {depois}.", nao_trocaram(outras)));
    }
    if diretas > 0 {
        feito.push_str(&format!(
            " {} por rodar o Claude direto no login excluído: saia do Claude (/exit) e retome a conversa (claude --resume).",
            nao_trocaram(diretas)
        ));
    }
    Ok(json!({
        "ok": true,
        "conta": p.conta.order_key,
        "rotulo": p.rotulo,
        "email": p.conta.email,
        "apagados": apagados,
        "abas": {
            "trocadas": trocadas,
            "pendentes": pendentes,
            "escolhasSoltas": soltas,
            "hibernadas": hibernadas,
            "semAcesso": sem_acesso,
        },
        "feito": feito,
    }))
}

/// `keep ia contas excluir <chave> [--seco] [--ultima]`.
pub fn cli(a: &Args) -> i32 {
    let Some(chave) = a.posicoes.get(2) else {
        return uso_errado("keep ia contas excluir <chave> [--seco] [--ultima]");
    };
    // Pelo SSH (o celular) o Chaveiro aparece trancado com o Mac destrancado: o app do Keep roda este mesmo comando na
    // sessão dele. Sem o app, ou com o Mac trancado de verdade, fica a resposta daqui.
    if credencial::usa_chaveiro() && credencial::chaveiro_indisponivel().is_some() {
        if let Some(v) = crate::aprovacao::excluir_pelo_app(chave, a.tem("seco"), a.tem("ultima")) {
            return responde(v);
        }
    }
    if a.tem("seco") {
        return match plano(chave) {
            Ok(p) => responde(p.json()),
            Err(e) => responde(e.json()),
        };
    }
    match excluir(chave, a.tem("ultima")) {
        Ok(v) => responde(v),
        Err(e) => responde(e.json()),
    }
}

#[cfg(all(test, unix))]
mod testes;
