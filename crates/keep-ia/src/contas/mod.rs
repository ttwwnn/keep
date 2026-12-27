//! As contas de IA: quais existem, de quem são, em que ordem, e o que uma aba
//! precisa no ambiente para rodar em cada uma. Ver `docs/ia.md` ("Contas").

pub mod credencial;
pub mod donos;
pub mod mudancas;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{caminhos, programas};
use credencial::{Lido, Oauth};

/// O serviço de uma conta. Escrito como o app do macOS sempre escreveu
/// (`claude`, `codex`); na ordem e nas chaves, o GPT é `gpt:`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Motor {
    Claude,
    Codex,
    /// O Antigravity CLI. Tem linha no rodapé, lugar na ordem e chavinha, mas só abre por escolha da pessoa
    /// (`keep ia entrar gemini`): nenhuma conversa vai a ele sozinha nem se move para ele.
    Gemini,
}

impl Motor {
    /// O prefixo das chaves: `claude`, `gpt`.
    pub fn prefixo(self) -> &'static str {
        match self {
            Motor::Claude => "claude",
            Motor::Codex => "gpt",
            Motor::Gemini => "gemini",
        }
    }

    /// `claude:reserva`, `gpt:principal`.
    pub fn chave(self, apelido: &str) -> String {
        format!("{}:{apelido}", self.prefixo())
    }

    /// O programa que roda a conta.
    pub fn programa(self) -> &'static str {
        match self {
            Motor::Claude => "claude",
            Motor::Codex => "codex",
            Motor::Gemini => "gemini",
        }
    }

    /// O motor de uma chave (`claude:…`, `gpt:…`).
    pub fn da_chave(chave: &str) -> Option<Motor> {
        match chave.split_once(':')?.0 {
            "claude" => Some(Motor::Claude),
            "gpt" => Some(Motor::Codex),
            "gemini" => Some(Motor::Gemini),
            _ => None,
        }
    }
}

/// Onde mora o login de uma conta.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "tipo", rename_all = "lowercase")]
pub enum Armazem {
    /// O login padrão do Claude Code (Chaveiro no macOS, arquivo nos demais).
    Global,
    /// Uma pasta de login próprio: `CLAUDE_SECURESTORAGE_CONFIG_DIR=<pasta>`.
    Fixa { pasta: PathBuf },
    /// Um slot do cofre do kit: só leitura, não roda aba.
    Cofre { arquivo: PathBuf },
    /// Um `CODEX_HOME`; o principal é `~/.codex`.
    Codex { home: PathBuf, principal: bool },
    /// O login do Google que o Antigravity CLI guarda.
    Gemini,
}

/// Uma conta, como o rodapé e os menus a mostram. Os nomes dos campos são os
/// do app do macOS (`AIAccountSummary`), para ele ler direto.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conta {
    pub engine: Motor,
    /// A identidade da conta no serviço (uuid do dono, id da conta do
    /// ChatGPT, ou o e-mail): dois armazéns com o mesmo `key` são a mesma conta.
    pub key: String,
    pub alias: String,
    pub aliases: Vec<String>,
    pub email: Option<String>,
    pub plan: Option<String>,
    /// Claude: é a dona do login global. GPT: é a principal.
    pub is_active: bool,
    /// A primeira Claude da ordem.
    pub is_preferred: bool,
    /// Algo errado com o login (sem login, recusado), dito na linha dela.
    pub warning: Option<String>,
    /// A chave que a representa na ordem.
    pub order_key: String,
    pub has_token: bool,
    /// Onde estão os logins dela.
    pub armazens: Vec<Armazem>,
    /// O token que mede o consumo dela. Nunca sai em JSON.
    #[serde(skip)]
    pub token: Option<Token>,
    /// Se há um armazém em que uma aba pode rodar nela agora.
    pub roda: bool,
    /// O teto da semanal que a ordem dá a ela (`claude:x teto7d=80`): dele
    /// para cima o Keep não põe aba nela, e o resto da semana fica para quem
    /// divide a conta.
    pub weekly_cap: Option<f64>,
    /// Minutos por 1% da semana do Claude. Sem valor próprio, vale o global.
    pub minutes_per_percent: Option<u32>,
    /// Desligada pela chavinha geral do rodapé (`keep ia ordem desligar`): fica com o login, a configuração e a
    /// medição, mas nenhuma conversa fora do Fable a usa (para elas o Keep a tem por cheia), até ser ligada de novo.
    pub off: bool,
    /// O Fable desligado nela pela chavinha ao lado da barra dele (`keep ia ordem desligar <chave> --fable`, pedido
    /// de 02/12/2026): nenhuma conversa no Fable a usa. Com as duas desligadas, nenhuma conversa.
    pub fable_off: bool,
}

impl Conta {
    /// Todas as chaves que a nomeiam, uma por apelido.
    pub fn chaves(&self) -> Vec<String> {
        self.aliases.iter().map(|a| self.engine.chave(a)).collect()
    }

    /// Se `chave` nomeia esta conta.
    pub fn e(&self, chave: &str) -> bool {
        self.chaves().iter().any(|c| c == chave)
    }

    /// A pasta de login próprio, se ela tem uma com login.
    pub fn fixa(&self) -> Option<&PathBuf> {
        self.armazens.iter().find_map(|a| match a {
            Armazem::Fixa { pasta } => Some(pasta),
            _ => None,
        })
    }

    /// O `CODEX_HOME` dela.
    pub fn codex_home(&self) -> Option<(&PathBuf, bool)> {
        self.armazens.iter().find_map(|a| match a {
            Armazem::Codex { home, principal } => Some((home, *principal)),
            _ => None,
        })
    }

    pub fn global(&self) -> bool {
        self.armazens.iter().any(|a| matches!(a, Armazem::Global))
    }
}

/// Um token de acesso, só para medir o consumo. Nunca sai em JSON.
#[derive(Clone, Debug)]
pub struct Token {
    pub acesso: String,
    /// Unix ms; `None` quando o armazém não diz.
    pub expira_em: Option<u64>,
    /// GPT: o `ChatGPT-Account-Id`.
    pub conta_chatgpt: Option<String>,
}

/// Um armazém achado, antes de ser juntado aos outros da mesma conta.
struct Achado {
    motor: Motor,
    armazem: Armazem,
    apelidos: Vec<String>,
    dono: Option<String>,
    email: Option<String>,
    plano: Option<String>,
    token: Option<Token>,
    aviso: Option<String>,
    /// Pode rodar uma aba (tem login com refresh).
    roda: bool,
}

fn texto(v: &Value, chave: &str) -> Option<String> {
    v.get(chave).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

/// "default_claude_max_20x" se lê "Max 20x"; o resto, pelo nome da assinatura.
pub fn plano_claude(nivel: Option<&str>, assinatura: Option<&str>) -> Option<String> {
    if let Some(n) = nivel {
        if let Some(i) = n.find("max_") {
            let resto = &n[i + 4..];
            let fim = resto.find(|c: char| !(c.is_ascii_alphanumeric())).unwrap_or(resto.len());
            if fim > 0 {
                return Some(format!("Max {}", &resto[..fim]));
            }
        }
    }
    assinatura.filter(|s| !s.is_empty()).map(maiuscula)
}

fn maiuscula(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(p) => p.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// As contas que recebem uma conversa já em curso, quando a troca não é da pessoa: a que bateu o limite, a que sobe na
/// fila e a que acorda. O Claude Pro fica só para aba nova, e a aba que saiu dele não volta (pedido de 18/12/2026).
pub fn para_conversa_em_curso(lista: &[Conta]) -> impl Iterator<Item = &Conta> {
    lista.iter().filter(|c| !(c.engine == Motor::Claude && c.plan.as_deref() == Some("Pro")))
}

/// Um apelido aceito em chave e em nome de pasta.
pub fn apelido_valido(a: &str) -> bool {
    !a.is_empty()
        && a.len() <= 40
        && a.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
        && a.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

/// Um apelido a partir de um e-mail: a parte antes do `@`, limpa.
pub fn apelido_de_email(email: &str) -> String {
    let local = email.split('@').next().unwrap_or("");
    let limpo: String = local
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || "._-".contains(c) { c } else { '-' })
        .collect::<String>()
        .trim_matches(|c: char| !c.is_ascii_alphanumeric())
        .chars()
        .take(40)
        .collect();
    if apelido_valido(&limpo) { limpo } else { "conta".into() }
}

// ------------------------------------------------------------------ Claude

/// Os metadados que o Keep grava numa pasta fixa criada por ele.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Metadados {
    pub versao: u32,
    #[serde(default)]
    pub apelido: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub uuid: String,
    #[serde(default, rename = "criadaEm")]
    pub criada_em: u64,
    /// A pasta virou o armazém de uma aba (`crate::quente`): só acesso, sem
    /// refresh, e não é mais um dono da conta.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub aba: bool,
}

pub fn ler_metadados(pasta: &Path) -> Option<Metadados> {
    serde_json::from_str(&caminhos::ler_texto_ate(&pasta.join("keep.json"), caminhos::LEITURA_MAXIMA).ok()?).ok()
}

/// Uma pasta fixa que virou o armazém de uma aba: não é conta, e a
/// renovação não passa por ela.
pub fn pasta_de_aba(pasta: &Path) -> bool {
    ler_metadados(pasta).is_some_and(|m| m.aba)
}

/// As pastas fixas que são donas de conta: as de `fixas/`, menos as que
/// viraram armazém de aba, em ordem.
pub fn pastas_fixas() -> Vec<PathBuf> {
    let Ok(dir) = std::fs::read_dir(caminhos::fixas()) else { return Vec::new() };
    let mut pastas: Vec<PathBuf> = dir
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir() && p.file_name().is_some_and(|n| !n.to_string_lossy().starts_with('.')))
        .filter(|p| !pasta_de_aba(p))
        .collect();
    pastas.sort();
    pastas
}

pub fn gravar_metadados(pasta: &Path, m: &Metadados) -> std::io::Result<()> {
    std::fs::create_dir_all(pasta)?;
    let tmp = pasta.join("keep.json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(m)?)?;
    std::fs::rename(&tmp, pasta.join("keep.json"))
}

fn token_claude(o: &Oauth) -> Option<Token> {
    Some(Token { acesso: o.acesso.clone()?, expira_em: o.expira_em, conta_chatgpt: None })
}

/// Os slots do cofre do kit, se houver: o apelido de cada dono, e um token
/// para medir quem não tem outro armazém legível.
fn slots_do_kit() -> Vec<Achado> {
    let mut saida = Vec::new();
    let Ok(dir) = std::fs::read_dir(caminhos::contas()) else { return saida };
    let mut arquivos: Vec<PathBuf> = dir
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension().is_some_and(|e| e == "json")
                && p.file_name().is_some_and(|n| !n.to_string_lossy().starts_with('.'))
        })
        .collect();
    arquivos.sort();
    for arquivo in arquivos {
        let Some(slot) = caminhos::ler_texto_ate(&arquivo, caminhos::LEITURA_MAXIMA).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok())
        else {
            continue;
        };
        let nome = arquivo.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let apelido = texto(&slot, "apelido").unwrap_or(nome);
        let oauth = slot.get("credenciais").and_then(Oauth::de);
        let conta = slot.get("oauthAccount");
        let email = texto(&slot, "email").or_else(|| conta.and_then(|c| texto(c, "emailAddress")));
        let uuid = texto(&slot, "accountUuid").or_else(|| conta.and_then(|c| texto(c, "accountUuid")));
        let morto = texto(&slot, "refreshMorto").is_some();
        saida.push(Achado {
            motor: Motor::Claude,
            armazem: Armazem::Cofre { arquivo: arquivo.clone() },
            apelidos: vec![apelido],
            dono: uuid,
            email,
            plano: oauth.as_ref().and_then(|o| plano_claude(o.nivel.as_deref(), o.assinatura.as_deref())),
            token: oauth.as_ref().and_then(token_claude),
            aviso: morto.then(|| "login recusado: entre de novo com /login".to_string()),
            // Um slot é uma cópia: nenhuma aba roda nele.
            roda: false,
        });
    }
    saida
}

/// O slot que o kit diz estar no login global (`.ativa`), se houver kit.
pub fn ativa_do_kit() -> Option<String> {
    caminhos::ler_texto_ate(&caminhos::contas().join(".ativa"), 4096)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn achado_de_login(lido: Lido, armazem: Armazem, perguntar: bool, quem: &str) -> Option<Achado> {
    match lido {
        // Sem a chave `claudeAiOauth` não há login nenhum: é o que a exclusão de uma conta deixa no armazém global,
        // com o resto dele (o `mcpOAuth` dos servidores MCP) intacto. O login que o servidor recusou tem a chave,
        // com o refresh zerado, e segue dizendo que precisa de login.
        Lido::Ok(ref valor) if valor.get("claudeAiOauth").is_none() => None,
        Lido::Ausente => None,
        Lido::Ilegivel(por) => Some(Achado {
            motor: Motor::Claude,
            armazem,
            apelidos: vec![],
            dono: None,
            email: None,
            plano: None,
            token: None,
            aviso: Some(match credencial::aviso_do_chaveiro(&por) {
                Some(simples) => simples.to_string(),
                None => format!("não deu para ler o login {quem} ({por})"),
            }),
            roda: false,
        }),
        Lido::Ok(valor) => {
            let oauth = Oauth::de(&valor);
            let token = oauth.as_ref().and_then(token_claude);
            let dono = token.as_ref().and_then(|t| donos::dono(&t.acesso, perguntar));
            // Sem refresh (o CLI zerou), ou com o refresh que o servidor
            // recusou na renovação do Keep: só um login novo resolve.
            let recusado = oauth.as_ref().is_none_or(|o| o.recusado() || crate::renovar::morto(&armazem, o));
            Some(Achado {
                motor: Motor::Claude,
                armazem,
                apelidos: vec![],
                dono: dono.as_ref().map(|d| d.uuid.clone()),
                email: dono.map(|d| d.email).filter(|e| !e.is_empty()),
                plano: oauth.as_ref().and_then(|o| plano_claude(o.nivel.as_deref(), o.assinatura.as_deref())),
                token,
                aviso: recusado.then(|| format!("login {quem} recusado: entre de novo com /login")),
                roda: !recusado,
            })
        }
    }
}

/// O login global e as pastas fixas.
fn armazens_claude(perguntar: bool) -> Vec<Achado> {
    let mut saida = Vec::new();
    let global = credencial::global();
    // O global que só o Chaveiro trancado esconde (é como a sessão SSH do celular o vê) não diz de quem é: não é uma
    // conta a mais, e o app do Mac, que o lê, o junta à conta dona (pedido de 11/12/2026: a IA·4 só no celular).
    let so_o_chaveiro = matches!(&global, Lido::Ilegivel(por) if credencial::so_o_chaveiro(por));
    if let Some(mut a) = achado_de_login(global, Armazem::Global, perguntar, "global").filter(|_| !so_o_chaveiro) {
        // Dono que o servidor não confirmou (token vencido, sem rede): o kit
        // sabe qual slot está no global. Sem o kit, o `.ativa` é sobra dele e
        // não diz nada: emprestado a um global morto, punha uma segunda conta
        // com a chave de uma viva, na frente dela (10/11: a aba presa à IA·1
        // ficou sem acesso e caiu em "OAuth token revoked").
        if a.dono.is_none() && gerente_externo() {
            if let Some(ativa) = ativa_do_kit() {
                a.apelidos.push(ativa);
            }
        }
        saida.push(a);
    }
    for pasta in pastas_fixas() {
        let meta = ler_metadados(&pasta);
        let armazem = Armazem::Fixa { pasta: pasta.clone() };
        let achado = achado_de_login(credencial::fixa(&pasta), armazem.clone(), perguntar, "próprio");
        let mut a = match achado {
            Some(a) => a,
            // Pasta sem login: só vale se o Keep sabe de quem ela é (um login
            // a fazer, ou desfeito).
            None => match &meta {
                Some(m) if !m.uuid.is_empty() || !m.email.is_empty() => Achado {
                    motor: Motor::Claude,
                    armazem,
                    apelidos: vec![],
                    dono: None,
                    email: None,
                    plano: None,
                    token: None,
                    aviso: Some("sem login próprio: entre pelo menu da aba".into()),
                    roda: false,
                },
                _ => continue,
            },
        };
        if let Some(m) = &meta {
            if a.dono.is_none() && !m.uuid.is_empty() {
                a.dono = Some(m.uuid.clone());
            }
            if a.email.is_none() && !m.email.is_empty() {
                a.email = Some(m.email.clone());
            }
            if apelido_valido(&m.apelido) {
                a.apelidos.push(m.apelido.clone());
            }
        }
        // As pastas do kit têm o nome dos 8 primeiros do uuid do dono.
        if a.dono.is_none() {
            a.dono = pasta.file_name().map(|n| format!("prefixo:{}", n.to_string_lossy()));
        }
        saida.push(a);
    }
    saida
}

// --------------------------------------------------------------------- GPT

/// As declarações de um JWT, sem conferir a assinatura: só decidem o que
/// mostrar; o servidor confere o token a cada pedido.
pub fn jwt(token: &str) -> Option<Value> {
    use base64::Engine;
    let parte = token.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(parte.trim_end_matches('='))
        .ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn achado_codex(home: &Path, apelido: &str, principal: bool) -> Option<Achado> {
    let arquivo: Value = serde_json::from_str(&caminhos::ler_texto_ate(&home.join("auth.json"), caminhos::LEITURA_MAXIMA).ok()?).ok()?;
    let tokens = arquivo.get("tokens")?;
    let acesso = texto(tokens, "access_token")?;
    let declaracoes = jwt(&acesso);
    let identidade = texto(tokens, "id_token").and_then(|t| jwt(&t));
    let perfil = declaracoes.as_ref().and_then(|c| c.get("https://api.openai.com/profile").cloned());
    let auth = declaracoes
        .as_ref()
        .and_then(|c| c.get("https://api.openai.com/auth").cloned())
        .or_else(|| identidade.as_ref().and_then(|c| c.get("https://api.openai.com/auth").cloned()));
    let email = perfil
        .as_ref()
        .and_then(|p| texto(p, "email"))
        .or_else(|| identidade.as_ref().and_then(|i| texto(i, "email")));
    let conta = texto(tokens, "account_id").or_else(|| auth.as_ref().and_then(|a| texto(a, "chatgpt_account_id")));
    let expira = declaracoes.as_ref().and_then(|c| c.get("exp")).and_then(Value::as_u64).map(|s| s * 1000);
    let plano = auth.as_ref().and_then(|a| texto(a, "chatgpt_plan_type")).map(|p| maiuscula(&p));
    Some(Achado {
        motor: Motor::Codex,
        armazem: Armazem::Codex { home: home.to_path_buf(), principal },
        apelidos: vec![apelido.to_string()],
        dono: conta.clone().or_else(|| email.clone()),
        email,
        plano,
        token: Some(Token { acesso, expira_em: expira, conta_chatgpt: conta }),
        aviso: None,
        roda: true,
    })
}

fn armazens_codex() -> Vec<Achado> {
    let mut saida: Vec<Achado> = achado_codex(&caminhos::codex(), "principal", true).into_iter().collect();
    let Ok(dir) = std::fs::read_dir(caminhos::codex_contas()) else { return saida };
    let mut nomes: Vec<String> = dir
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.') && apelido_valido(n))
        .collect();
    nomes.sort();
    for nome in nomes {
        if let Some(a) = achado_codex(&caminhos::codex_contas().join(&nome), &nome, false) {
            saida.push(a);
        }
    }
    saida
}

/// O e-mail da conta do Google, como o `agy` disse por último: `listar` roda a toda hora e não o chama.
fn arquivo_do_gemini() -> PathBuf {
    caminhos::estado().join("gemini.json")
}

/// Pergunta ao `agy` em que conta ele está, com a medição do consumo. Sem resposta clara (sem rede), fica a de antes.
pub fn conferir_gemini(forcar: bool) {
    if programas::gemini().is_none() || !caminhos::casa().join(".gemini/antigravity-cli").is_dir() {
        return;
    }
    let arq = arquivo_do_gemini();
    // Sem conta, a cada rodada: o login que a pessoa acabou de fazer aparece logo.
    let vale = if armazem_gemini().is_some() { 290 } else { 30 };
    let idade = std::fs::metadata(&arq).and_then(|m| m.modified()).ok().and_then(|m| m.elapsed().ok());
    if !forcar && idade.is_some_and(|i| i.as_secs() < vale) {
        return;
    }
    let Some(dito) = programas::roda_gemini(&["login", "--status"]) else { return };
    let email = dito.split_once("Signed in as ").and_then(|(_, r)| r.split_whitespace().next());
    if email.is_some() || dito.contains("not signed in") {
        let _ = caminhos::grava_privado(&arq, serde_json::json!({ "email": email }).to_string().as_bytes());
    }
}

/// O login saiu (`excluir`): a conta some já, sem esperar a próxima conferência.
pub fn esquecer_gemini() -> std::io::Result<()> {
    caminhos::grava_privado(&arquivo_do_gemini(), b"{}")
}

fn armazem_gemini() -> Option<Achado> {
    let v: Value = serde_json::from_slice(&std::fs::read(arquivo_do_gemini()).ok()?).ok()?;
    let email = v["email"].as_str()?.to_string();
    programas::gemini()?;
    Some(Achado {
        motor: Motor::Gemini,
        armazem: Armazem::Gemini,
        apelidos: vec!["principal".into()],
        dono: None,
        email: Some(email),
        plano: None,
        // Vazio: quem tem o token, e mede com ele, é o `agy`.
        token: Some(Token { acesso: String::new(), expira_em: None, conta_chatgpt: None }),
        aviso: None,
        roda: true,
    })
}

// ------------------------------------------------------------------- juntar

/// Junta os armazéns de cada dono numa conta.
fn juntar(achados: Vec<Achado>, ativa: Option<&str>) -> Vec<Conta> {
    // Donos conhecidos só pelo prefixo (pasta do kit sem login legível)
    // ficam com o dono inteiro de quem tiver o mesmo começo.
    let inteiros: Vec<String> =
        achados.iter().filter_map(|a| a.dono.clone()).filter(|d| !d.starts_with("prefixo:")).collect();
    let mut grupos: Vec<(String, Vec<Achado>)> = Vec::new();
    for (n, mut a) in achados.into_iter().enumerate() {
        if let Some(prefixo) = a.dono.as_deref().and_then(|d| d.strip_prefix("prefixo:")) {
            a.dono = inteiros.iter().find(|u| u.starts_with(prefixo)).cloned();
        }
        let chave = match (&a.dono, &a.email) {
            (Some(d), _) => d.clone(),
            (None, Some(e)) => e.clone(),
            (None, None) => format!("sem-dono-{n}"),
        };
        let motor = a.motor;
        match grupos.iter_mut().find(|(k, g)| *k == chave && g[0].motor == motor) {
            Some((_, g)) => g.push(a),
            None => grupos.push((chave, vec![a])),
        }
    }

    let mut contas = Vec::new();
    let mut usados: BTreeSet<String> = BTreeSet::new();
    for (key, grupo) in grupos {
        let motor = grupo[0].motor;
        let email = grupo.iter().find_map(|a| a.email.clone());
        // Apelidos: os do cofre do kit primeiro (são os da ordem dele), depois
        // os dados pelo Keep, depois o do e-mail.
        let mut aliases: Vec<String> = Vec::new();
        for a in grupo.iter().filter(|a| matches!(a.armazem, Armazem::Cofre { .. } | Armazem::Codex { .. })) {
            for ap in &a.apelidos {
                if !aliases.contains(ap) {
                    aliases.push(ap.clone());
                }
            }
        }
        for a in &grupo {
            for ap in &a.apelidos {
                if !aliases.contains(ap) {
                    aliases.push(ap.clone());
                }
            }
        }
        if aliases.is_empty() {
            let mut base = email.as_deref().map(apelido_de_email).unwrap_or_else(|| {
                if grupo.iter().any(|a| matches!(a.armazem, Armazem::Global)) { "global".into() } else { "conta".into() }
            });
            if usados.contains(&motor.chave(&base)) {
                let mut n = 2;
                while usados.contains(&motor.chave(&format!("{base}-{n}"))) {
                    n += 1;
                }
                base = format!("{base}-{n}");
            }
            aliases.push(base);
        }
        for a in &aliases {
            usados.insert(motor.chave(a));
        }
        let is_active = match motor {
            Motor::Claude => grupo.iter().any(|a| matches!(a.armazem, Armazem::Global)),
            Motor::Codex => grupo.iter().any(|a| matches!(a.armazem, Armazem::Codex { principal: true, .. })),
            Motor::Gemini => true,
        };
        // Mostrada pelo nome que as abas conhecem: o slot ativo do kit, ou o
        // principal do GPT.
        let alias = match (motor, ativa) {
            (Motor::Claude, Some(at)) if is_active && aliases.iter().any(|a| a == at) => at.to_string(),
            (Motor::Codex, _) if is_active => "principal".to_string(),
            _ => aliases[0].clone(),
        };
        // O token mais novo mede; empate: global, fixa, cofre.
        let peso = |a: &Achado| match a.armazem {
            Armazem::Global | Armazem::Gemini | Armazem::Codex { principal: true, .. } => 3,
            Armazem::Fixa { .. } | Armazem::Codex { .. } => 2,
            Armazem::Cofre { .. } => 1,
        };
        let token = grupo
            .iter()
            .filter(|a| a.token.is_some() && a.aviso.is_none())
            .max_by_key(|a| (a.token.as_ref().and_then(|t| t.expira_em).unwrap_or(0), peso(a)))
            .or_else(|| grupo.iter().filter(|a| a.token.is_some()).max_by_key(|a| peso(a)))
            .and_then(|a| a.token.clone());
        let roda = grupo.iter().any(|a| a.roda);
        // Aviso só quando nenhum armazém dela serve: um login recusado num
        // e bom noutro é uma conta que funciona.
        let aceitavel = grupo.iter().any(|a| a.aviso.is_none() && (a.roda || a.token.is_some()));
        let warning = if aceitavel { None } else { grupo.iter().find_map(|a| a.aviso.clone()) };
        let plan = grupo.iter().find_map(|a| a.plano.clone());
        let armazens = grupo.iter().map(|a| a.armazem.clone()).collect();
        contas.push(Conta {
            engine: motor,
            key,
            order_key: motor.chave(&alias),
            alias,
            aliases,
            email,
            plan,
            is_active,
            is_preferred: false,
            warning,
            has_token: token.is_some(),
            armazens,
            token,
            roda,
            weekly_cap: None,
            minutes_per_percent: None,
            off: false,
            fable_off: false,
        });
    }
    contas
}

// -------------------------------------------------------------------- ordem

pub const TEMPO_1PCT_PADRAO: u32 = 120;
pub(crate) const TEMPO_1PCT_MAXIMO: u32 = 43_200;

#[derive(Default)]
struct Ordem {
    tempo_1pct: Option<u32>,
    fila: Vec<LinhaDaOrdem>,
}

#[derive(Debug, PartialEq)]
struct LinhaDaOrdem {
    chave: String,
    teto: Option<f64>,
    tempo_1pct: Option<u32>,
}

/// O teto escrito depois da chave: `teto7d=80` (ou `80%`), de 0 a 100.
fn teto_de(resto: &str) -> Option<f64> {
    resto.split_whitespace().find_map(|p| {
        let v = p.strip_prefix("teto7d=")?.trim_end_matches('%').parse::<f64>().ok()?;
        (0.0..=100.0).contains(&v).then_some(v)
    })
}

fn validar_tempo_1pct(minutos: u32) -> Option<u32> {
    (minutos <= TEMPO_1PCT_MAXIMO).then_some(minutos)
}

pub(crate) fn ler_duracao_1pct(texto: &str) -> Option<u32> {
    let texto = texto.trim();
    let Some((horas, resto)) = texto.split_once('h') else {
        return validar_tempo_1pct(texto.parse().ok()?);
    };
    let horas = horas.trim_end().parse::<u32>().ok()?;
    let resto = resto.trim();
    let minutos = if resto.is_empty() {
        0
    } else {
        let n = resto.strip_suffix("min").or_else(|| resto.strip_suffix('m')).unwrap_or(resto);
        n.trim_end().parse::<u32>().ok()?
    };
    if minutos >= 60 {
        return None;
    }
    validar_tempo_1pct(horas.checked_mul(60)?.checked_add(minutos)?)
}

fn converter_ritmo(texto: &str) -> Option<u32> {
    let ritmo = texto.trim().replace(',', ".").parse::<f64>().ok()?;
    if !(0.0..=100.0).contains(&ritmo) {
        return None;
    }
    Some(if ritmo == 0.0 { 0 } else { (60.0 / ritmo).round().clamp(1.0, f64::from(TEMPO_1PCT_MAXIMO)) as u32 })
}

fn tempo_da_ordem<'a>(campos: impl Iterator<Item = &'a str> + Clone) -> Option<u32> {
    match campos.clone().find_map(|p| p.strip_prefix("tempo1pct=")) {
        Some(valor) => validar_tempo_1pct(valor.trim().parse().ok()?),
        None => campos.filter_map(|p| p.strip_prefix("ritmo=")).find_map(converter_ritmo),
    }
}

/// A ordem guarda uma conta por linha, com teto e tempo de 1% próprios opcionais.
/// O tempo global fica numa linha só dele.
fn ler_ordem_do_disco() -> std::io::Result<Ordem> {
    // Sem o arquivo, a fila é a padrão; e apagá-lo por fora também é uma mudança a registrar.
    let texto = match caminhos::ler_texto_ate(&caminhos::ordem(), caminhos::LEITURA_MAXIMA) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    mudancas::vigiar(&texto);
    let mut vistos = BTreeSet::new();
    let linhas = texto.lines().map(|l| l.split('#').next().unwrap_or_default().trim()).filter(|l| !l.is_empty());
    let mut ordem = Ordem { tempo_1pct: tempo_da_ordem(linhas.clone()), fila: Vec::new() };
    for linha in linhas {
        if linha.starts_with("tempo1pct=") || linha.starts_with("ritmo=") {
            continue;
        }
        let (chave, resto) = linha.split_once(char::is_whitespace).unwrap_or((linha, ""));
        if vistos.insert(chave) {
            ordem.fila.push(LinhaDaOrdem {
                chave: chave.into(),
                teto: teto_de(resto),
                tempo_1pct: tempo_da_ordem(resto.split_whitespace()),
            });
        }
    }
    Ok(ordem)
}

fn ler_fila() -> Ordem {
    ler_ordem_do_disco().unwrap_or_default()
}

pub fn tempo_1pct() -> u32 {
    ler_fila().tempo_1pct.unwrap_or(TEMPO_1PCT_PADRAO)
}

/// As chaves da ordem, da primeira à última.
pub fn ler_ordem() -> Vec<String> {
    ler_fila().fila.into_iter().map(|l| l.chave).collect()
}

/// Dá a cada conta os limites que a ordem dá a um dos apelidos dela.
fn aplicar_limites(contas: &mut [Conta], fila: &[LinhaDaOrdem]) {
    for c in contas {
        c.weekly_cap = fila.iter().filter(|l| c.e(&l.chave)).find_map(|l| l.teto);
        if c.engine == Motor::Claude {
            c.minutes_per_percent = fila.iter().filter(|l| c.e(&l.chave)).find_map(|l| l.tempo_1pct);
        }
    }
}

/// As contas na ordem: a de cada uma é a menor posição entre os apelidos
/// dela; as que o arquivo não cita vêm depois, Claude antes de GPT, a global
/// e a principal primeiro.
pub fn ordenar(mut contas: Vec<Conta>, ordem: &[String]) -> Vec<Conta> {
    contas.sort_by(|a, b| {
        let motor = |c: &Conta| if c.engine == Motor::Claude { 0 } else { 1 };
        (motor(a), !a.is_active, &a.alias).cmp(&(motor(b), !b.is_active, &b.alias))
    });
    let posicao = |chave: &str| ordem.iter().position(|k| k == chave);
    let mut listadas: Vec<(usize, usize, Conta)> = Vec::new();
    let mut resto = Vec::new();
    for (n, mut conta) in contas.into_iter().enumerate() {
        let melhor = conta.chaves().into_iter().filter_map(|k| posicao(&k).map(|p| (p, k))).min();
        match melhor {
            Some((p, k)) => {
                conta.order_key = k;
                listadas.push((p, n, conta));
            }
            None => {
                conta.order_key = conta.engine.chave(&conta.alias);
                resto.push(conta);
            }
        }
    }
    listadas.sort_by_key(|(p, n, _)| (*p, *n));
    let mut saida: Vec<Conta> = listadas.into_iter().map(|(_, _, c)| c).chain(resto).collect();
    if let Some(primeira) = saida.iter_mut().find(|c| c.engine == Motor::Claude) {
        primeira.is_preferred = true;
    }
    saida
}

/// Todas as contas, na ordem de prioridade. `perguntar` deixa ir à rede para
/// saber de quem é um login ainda não visto (o resultado fica em cache).
pub fn listar(perguntar: bool) -> Vec<Conta> {
    let mut achados = slots_do_kit();
    achados.extend(armazens_claude(perguntar));
    achados.extend(armazens_codex());
    achados.extend(armazem_gemini());
    let ativa = ativa_do_kit();
    let fila = ler_fila().fila;
    let chaves: Vec<String> = fila.iter().map(|l| l.chave.clone()).collect();
    let mut contas = ordenar(juntar(achados, ativa.as_deref()), &chaves);
    aplicar_limites(&mut contas, &fila);
    let (desligadas, sem_fable) = (desligadas(false), desligadas(true));
    for c in &mut contas {
        c.off = c.chaves().iter().any(|k| desligadas.contains(k));
        c.fable_off = c.chaves().iter().any(|k| sem_fable.contains(k));
    }
    estreias(&mut contas, perguntar);
    contas
}

// ------------------------------------------------- conta nova do Claude: o Fable desligado

/// As identidades das contas do Claude que o Keep já viu (o uuid do dono e o e-mail), para saber qual é nova.
fn arquivo_das_conhecidas() -> PathBuf {
    caminhos::estado().join("contas-conhecidas.json")
}

/// `None` sem o arquivo (ou com um que não se lê): a primeira leitura desta versão.
fn conhecidas() -> Option<BTreeSet<String>> {
    serde_json::from_slice::<BTreeSet<String>>(&std::fs::read(arquivo_das_conhecidas()).ok()?).ok()
}

/// O que reconhece a conta de uma leitura para outra: o uuid do dono (ou o e-mail, sem ele) e o e-mail. Vazio sem
/// dono sabido (sem rede, login ilegível): uma identidade de ocasião faria a mesma conta parecer nova depois.
fn identidade(c: &Conta) -> Vec<String> {
    if c.engine != Motor::Claude || c.key.starts_with("sem-dono-") {
        return Vec::new();
    }
    let mut v = vec![c.key.to_lowercase()];
    v.extend(c.email.as_deref().map(str::to_lowercase).filter(|e| *e != v[0]));
    v
}

/// Os lugares dos logins de uma conta do Claude (o global, a pasta, o slot do kit), que a lista guarda para a conta
/// antiga que ninguém identificava quando ela começou.
fn lugares(c: &Conta) -> Vec<String> {
    c.armazens
        .iter()
        .filter_map(|a| match a {
            Armazem::Global => Some("armazem:global".to_string()),
            Armazem::Fixa { pasta } => Some(format!("armazem:{}", pasta.display())),
            Armazem::Cofre { arquivo } => Some(format!("armazem:{}", arquivo.display())),
            Armazem::Codex { .. } | Armazem::Gemini => None,
        })
        .collect()
}

/// A trava das listas das chavinhas e das contas conhecidas: a marca de uma conta nova e um clique numa chavinha, ao
/// mesmo tempo, não apagam um ao outro.
fn trava_das_chavinhas() -> Option<std::fs::File> {
    let _ = std::fs::create_dir_all(caminhos::estado());
    let f = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(caminhos::estado().join("chavinhas.trava"))
        .ok()?;
    f.lock().ok()?;
    Some(f)
}

/// Conta NOVA do Claude entra com o Fable desligado (pedido de 06/12/2026: "sempre que adicionarmos uma nova conta do
/// claude o fable deve ficar desligado por padrão"). A marca é a da chavinha do Fable (`contas-sem-fable.json`), e este
/// é o único lugar que a grava numa conta nova: todo caminho que traz uma conta passa por `listar`. Nova é a conta cuja
/// identidade não está entre as conhecidas; a conhecida nunca é tocada (a escolha dela fica, e a ausência da marca segue
/// sendo o Fable ligado). Sem o arquivo, as contas daqui entram nele como antigas, sem marca; uma sem dono sabido adia
/// esse começo enquanto ainda puder ser identificada (numa leitura que não perguntou à rede, viva, com um token que ainda
/// vale, ou ilegível com o Chaveiro trancado), para não ficar de fora e parecer nova quando o dono aparecer. A que
/// ninguém identifica mais (parada de token vencido, ou ilegível com o Chaveiro aberto) não segura o começo: fica
/// conhecida pelo lugar do login (`lugares`), e quem aparecer ali com dono sabido é ela, antiga. Na dúvida, não mexe.
fn estreias(contas: &mut [Conta], perguntar: bool) {
    let claude: Vec<usize> = (0..contas.len()).filter(|&i| contas[i].engine == Motor::Claude).collect();
    // Com dono sabido, falta gravar a identidade que a lista não tem, ou tirar dela o lugar que ninguém mais precisa lembrar.
    let falta = |c: &Conta, k: &BTreeSet<String>| {
        let id = identidade(c);
        id.iter().any(|x| !k.contains(x)) || !id.is_empty() && lugares(c).iter().any(|l| k.contains(l))
    };
    let agora = donos::agora_ms();
    let identificavel = |c: &Conta| {
        c.roda
            || match &c.token {
                Some(t) => t.expira_em.is_none_or(|e| e > agora),
                None => credencial::usa_chaveiro() && credencial::chaveiro_indisponivel().is_some(),
            }
    };
    let adia = |c: &Conta| identidade(c).is_empty() && (!perguntar || identificavel(c));
    match conhecidas() {
        Some(k) if !claude.iter().any(|&i| falta(&contas[i], &k)) => return,
        None if claude.iter().any(|&i| adia(&contas[i])) => return,
        _ => {}
    }
    let _t = trava_das_chavinhas();
    // Relidas com a trava na mão: outra leitura pode ter gravado agora.
    let antes = conhecidas();
    let mut todas = antes.clone().unwrap_or_default();
    let mut novas = Vec::new();
    for &i in &claude {
        let id = identidade(&contas[i]);
        let onde = lugares(&contas[i]);
        match &antes {
            None if id.is_empty() => todas.extend(onde.iter().cloned()),
            Some(k) if !id.is_empty() && !id.iter().chain(&onde).any(|x| k.contains(x)) => novas.push(i),
            _ => {}
        }
        if !id.is_empty() {
            for l in &onde {
                todas.remove(l);
            }
        }
        todas.extend(id);
    }
    // As conhecidas antes da marca: uma marca gravada sem elas voltaria na leitura seguinte, por cima do Fable que a
    // pessoa tivesse ligado nesse meio-tempo.
    if caminhos::grava_privado(&arquivo_das_conhecidas(), &serde_json::to_vec(&todas).unwrap_or_default()).is_err()
        || novas.is_empty()
    {
        return;
    }
    let mut sem_fable = desligadas(true);
    sem_fable.extend(novas.iter().map(|&i| contas[i].order_key.clone()));
    if gravar_desligadas(true, &sem_fable).is_ok() {
        for i in novas {
            contas[i].fable_off = true;
        }
    }
}

/// A conta excluída sai das conhecidas: se ela voltar, volta como nova, com o Fable desligado.
pub fn esquecer(conta: &Conta) {
    let id = identidade(conta);
    let _t = trava_das_chavinhas();
    let Some(mut k) = conhecidas().filter(|k| id.iter().any(|x| k.contains(x))) else { return };
    k.retain(|x| !id.contains(x));
    let _ = caminhos::grava_privado(&arquivo_das_conhecidas(), &serde_json::to_vec(&k).unwrap_or_default());
}

/// O arquivo das contas desligadas pela chavinha geral, ou (`fable`) das com o Fable desligado.
pub fn arquivo_das_desligadas(fable: bool) -> std::path::PathBuf {
    caminhos::estado().join(if fable { "contas-sem-fable.json" } else { "contas-desligadas.json" })
}

/// As chaves das contas desligadas pela chavinha geral do rodapé, ou (`fable`) pela do Fable.
pub fn desligadas(fable: bool) -> BTreeSet<String> {
    std::fs::read(arquivo_das_desligadas(fable))
        .ok()
        .and_then(|b| serde_json::from_slice::<Vec<String>>(&b).ok())
        .map(|v| v.into_iter().collect())
        .unwrap_or_default()
}

/// Liga ou desliga a conta `chave` (`claude:x`, `gpt:x`), ou (`fable`) o Fable nela. Devolve as desligadas (ou as
/// sem o Fable) depois da mudança.
pub fn desligar(chave: &str, off: bool, fable: bool) -> Result<BTreeSet<String>, String> {
    let lista = listar(false);
    let conta = achar(&lista, chave).ok_or_else(|| format!("não há conta {chave}"))?;
    let _t = trava_das_chavinhas();
    let mut d = desligadas(fable);
    for k in conta.chaves() {
        d.remove(&k);
    }
    if off {
        d.insert(conta.order_key.clone());
    }
    gravar_desligadas(fable, &d)?;
    Ok(d)
}

/// Grava a lista das desligadas (ou das sem o Fable), privada.
pub fn gravar_desligadas(fable: bool, d: &BTreeSet<String>) -> Result<(), String> {
    let caminho = arquivo_das_desligadas(fable);
    if let Some(dir) = caminho.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    caminhos::grava_privado(&caminho, &serde_json::to_vec(d).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

/// A conta que uma chave nomeia. Duas com a mesma chave (um login sem dono
/// confirmado que pegou o apelido de outra): vale a que roda.
pub fn achar<'a>(contas: &'a [Conta], chave: &str) -> Option<&'a Conta> {
    let mut nomeadas = contas.iter().filter(|c| c.e(chave));
    let primeira = nomeadas.next()?;
    if primeira.roda {
        return Some(primeira);
    }
    nomeadas.find(|c| c.roda).or(Some(primeira))
}

/// A ordem efetiva: a chave de cada conta, da primeira à última.
pub fn ordem_efetiva(contas: &[Conta]) -> Vec<String> {
    contas.iter().map(|c| c.order_key.clone()).collect()
}

/// A fila efetiva, com os limites de cada conta, para gravar de volta.
fn fila_efetiva(contas: &[Conta]) -> Vec<LinhaDaOrdem> {
    contas
        .iter()
        .map(|c| LinhaDaOrdem { chave: c.order_key.clone(), teto: c.weekly_cap, tempo_1pct: c.minutes_per_percent })
        .collect()
}

/// Grava a fila inteira, com os limites. `por`: de onde veio o pedido, para o
/// registro das mudanças (`mudancas`).
fn gravar_ordem(ordem: &Ordem, por: &str) -> std::io::Result<()> {
    let caminho = caminhos::ordem();
    if let Some(dir) = caminho.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut texto = String::from("# fila de prioridade das contas de IA (Keep); a 1a disponivel atende\n");
    if let Some(minutos) = ordem.tempo_1pct {
        texto.push_str(&format!("tempo1pct={minutos}\n"));
    }
    for LinhaDaOrdem { chave, teto, tempo_1pct } in &ordem.fila {
        texto.push_str(chave);
        if let Some(t) = teto {
            texto.push_str(&format!(" teto7d={t}"));
        }
        if let Some(minutos) = tempo_1pct {
            texto.push_str(&format!(" tempo1pct={minutos}"));
        }
        texto.push('\n');
    }
    mudancas::gravar(por, &texto, || caminhos::grava_privado(&caminho, texto.as_bytes()))
}

pub(crate) fn ajustar_tempo_1pct(chave: Option<&str>, valor: Option<u32>) -> Result<(), String> {
    let mut ordem = ler_ordem_do_disco().map_err(|e| e.to_string())?;
    if let Some(chave) = chave {
        let contas = listar(false);
        let c = achar(&contas, chave).filter(|c| c.engine == Motor::Claude).ok_or("escolha uma conta do Claude")?;
        for l in ordem.fila.iter_mut().filter(|l| c.e(&l.chave)) {
            l.tempo_1pct = None;
        }
        if valor.is_some() && !ordem.fila.iter().any(|l| l.chave == c.order_key) {
            // Incluir as omitidas na ordem que já tinham, sem adiantar só a conta cujo tempo mudou.
            let novas: Vec<_> =
                fila_efetiva(&contas).into_iter().filter(|l| !ordem.fila.iter().any(|o| o.chave == l.chave)).collect();
            ordem.fila.extend(novas);
        }
        if let Some(l) = ordem.fila.iter_mut().find(|l| l.chave == c.order_key) {
            l.tempo_1pct = valor;
        }
    } else {
        ordem.tempo_1pct = valor;
    }
    gravar_ordem(&ordem, "ritmo").map_err(|e| e.to_string())
}

/// Troca uma conta de lugar com a vizinha e grava a ordem inteira. Subir a
/// primeira (ou descer a última) não muda nada e não é erro. `por`: de onde
/// veio o pedido (as setas do rodapé, `keep ia ordem`), para o registro.
pub fn mover(chave: &str, para_cima: bool, por: &str) -> Result<Vec<String>, String> {
    let contas = listar(false);
    let Some(i) = contas.iter().position(|c| c.e(chave)) else {
        return Err(format!("“{chave}” não é uma conta que o Keep conheça."));
    };
    let mut fila = fila_efetiva(&contas);
    let j = if para_cima { i.checked_sub(1) } else { Some(i + 1).filter(|j| *j < fila.len()) };
    if let Some(j) = j {
        fila.swap(i, j);
    }
    let ordem = Ordem { tempo_1pct: ler_fila().tempo_1pct, fila };
    gravar_ordem(&ordem, por).map_err(|e| e.to_string())?;
    Ok(ordem.fila.into_iter().map(|l| l.chave).collect())
}

/// Tira da fila as linhas de uma conta excluída (todas as chaves dela, `chaves`), e das listas das chavinhas
/// desligadas. As outras linhas ficam como estão, com o teto delas; a fila que não tinha a conta não é regravada.
pub fn tirar_da_ordem(chaves: &[String]) -> Result<(), String> {
    let mut ordem = ler_fila();
    let antes = ordem.fila.len();
    ordem.fila.retain(|l| !chaves.contains(&l.chave));
    if ordem.fila.len() != antes {
        gravar_ordem(&ordem, "conta excluída").map_err(|e| e.to_string())?;
    }
    let _t = trava_das_chavinhas();
    for fable in [false, true] {
        let mut d = desligadas(fable);
        let antes = d.len();
        d.retain(|k| !chaves.contains(k));
        if d.len() != antes {
            gravar_desligadas(fable, &d)?;
        }
    }
    Ok(())
}

/// Põe uma conta nova no fim da ordem (se ela ainda não está).
pub fn acrescentar_na_ordem(chave: &str) -> std::io::Result<()> {
    let contas = listar(false);
    let mut fila = fila_efetiva(&contas);
    if !fila.iter().any(|l| l.chave == chave) {
        fila.push(LinhaDaOrdem { chave: chave.into(), teto: None, tempo_1pct: None });
    }
    gravar_ordem(&Ordem { tempo_1pct: ler_fila().tempo_1pct, fila }, "login de conta nova")
}

// ----------------------------------------------------------------- rodar

/// Quem troca a conta do login global, quando não é o Keep: o kit do autor.
/// Com ele, "seguir a ordem" é o login global, e o Keep não move abas de um
/// Claude para outro (`docs/ia.md`, "Gerente externo").
///
/// Só com o agente de renovação do kit ligado (o plist do
/// `br.ttwwnn.kit.claude-conectado`): um kit instalado pela metade tem o
/// cofre e os scripts, mas ninguém renova o login global, e o Keep, calado,
/// deixava o Claude cair na tela de login (um MacBook, 20/10/2026).
pub fn gerente_externo() -> bool {
    match std::env::var("KEEP_IA_GERENTE_EXTERNO").as_deref() {
        Ok("1") => return true,
        Ok("0") => return false,
        _ => {}
    }
    let casa = caminhos::casa();
    caminhos::contas().join(".ativa").is_file()
        && casa.join(".local/bin/claude-melhor-conta").is_file()
        && casa.join("Library/LaunchAgents/br.ttwwnn.kit.claude-conectado.plist").is_file()
}

/// Por que uma conta não pode receber uma aba agora.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Falta {
    /// Nenhuma conta com essa chave.
    SemConta(String),
    /// A conta existe, mas não há login dela que uma aba possa usar: o login
    /// próprio dela precisa ser feito.
    PrecisaLogin { chave: String, apelido: String },
}

/// Se um login guardado pode rodar uma aba: tem o refresh que o CLI zera
/// quando o servidor recusa, e o servidor não recusou esse refresh na
/// renovação do Keep.
pub(crate) fn login_roda(lido: Lido, armazem: &Armazem) -> bool {
    matches!(lido, Lido::Ok(ref v) if Oauth::de(v).is_some_and(|o| !o.recusado() && !crate::renovar::morto(armazem, &o)))
}

/// O ambiente de uma aba que roda nesta conta: nada para o login global ou o
/// GPT principal; a pasta fixa ou o `CODEX_HOME` para as outras. Lido na
/// hora, porque é para subir uma conversa agora.
///
/// Com um gerente externo (o kit), o login global troca de dono quando ele
/// quer: uma aba presa numa conta roda sempre na pasta própria dela.
pub fn ambiente(conta: &Conta) -> Result<Vec<(String, String)>, Falta> {
    match conta.engine {
        Motor::Claude => {
            // O global, quando roda, é a casa da conta.
            if conta.global() && !gerente_externo() && login_roda(credencial::global(), &Armazem::Global) {
                return Ok(Vec::new());
            }
            for a in &conta.armazens {
                if let Armazem::Fixa { pasta } = a {
                    if login_roda(credencial::fixa(pasta), a) {
                        return Ok(vec![(
                            "CLAUDE_SECURESTORAGE_CONFIG_DIR".into(),
                            pasta.to_string_lossy().into_owned(),
                        )]);
                    }
                }
            }
            Err(Falta::PrecisaLogin { chave: conta.order_key.clone(), apelido: conta.alias.clone() })
        }
        Motor::Codex => match conta.codex_home() {
            Some((_, true)) => Ok(Vec::new()),
            Some((home, false)) => Ok(vec![("CODEX_HOME".into(), home.to_string_lossy().into_owned())]),
            None => Err(Falta::SemConta(conta.order_key.clone())),
        },
        Motor::Gemini => Err(Falta::SemConta(conta.order_key.clone())),
    }
}

/// Uma pasta fixa nova, para o login de uma conta ainda sem armazém.
pub fn pasta_fixa_nova() -> PathBuf {
    let mut bytes = [0u8; 4];
    let agora = donos::agora_ms();
    bytes.copy_from_slice(&((agora as u32) ^ std::process::id().rotate_left(16)).to_be_bytes());
    let base = caminhos::fixas();
    let mut n = 0u32;
    loop {
        let nome = format!("k-{:08x}", u32::from_be_bytes(bytes).wrapping_add(n));
        let p = base.join(nome);
        if !p.exists() {
            return p;
        }
        n += 1;
    }
}

#[cfg(test)]
pub(crate) mod testes;
