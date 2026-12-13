//! Os armazéns das abas numa casa falsa: o Chaveiro de mentira do macOS e o
//! arquivo do Windows (`KEEP_IA_TESTE_ARMAZEM=arquivo`, o mesmo caminho que
//! o Claude Code usa lá), processos de verdade no papel do shell e do Claude
//! de uma aba, e um servidor de perfil nesta máquina. Nenhum teste toca em
//! conta de verdade.

use super::*;
use crate::contas::testes::{Casa, casa, perfis};

/// Um processo de teste que dorme (no papel do shell de uma aba, ou do
/// Claude dela), com o ambiente dado. Morre quando sai de cena.
pub(crate) struct Filho(std::process::Child);

impl Filho {
    pub(crate) fn novo(vars: &[(&str, &str)]) -> Filho {
        Filho::de(std::env::current_exe().unwrap(), vars)
    }

    /// O mesmo, com o nome `claude`: para quem procura os Claude que rodam
    /// num armazém, ele é um.
    fn claude(c: &Casa, vars: &[(&str, &str)]) -> Filho {
        Filho::de(Filho::programa(c), vars)
    }

    fn programa(c: &Casa) -> PathBuf {
        let bin = c.raiz.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let exe = bin.join("claude");
        if !exe.exists() {
            std::fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
        }
        exe
    }

    /// Um Claude que subiu com a trava do Remote Control na linha (o `--skip` do teste leva o `--settings` como valor).
    fn travado(c: &Casa, vars: &[(&str, &str)]) -> Filho {
        Filho::com(Filho::programa(c), &["--skip", "--settings", r#"{"disableRemoteControl":true}"#], vars)
    }

    fn de(exe: PathBuf, vars: &[(&str, &str)]) -> Filho {
        Filho::com(exe, &[], vars)
    }

    fn com(exe: PathBuf, args: &[&str], vars: &[(&str, &str)]) -> Filho {
        let mut cmd = std::process::Command::new(exe);
        cmd.args(["--exact", "quente::testes::dorme", "--ignored", "--test-threads=1", "-q"])
            .args(args)
            .env("KEEP_IA_TESTE_DORME", "1")
            .env_remove(VAR)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        for (n, v) in vars {
            cmd.env(n, v);
        }
        let f = cmd.spawn().unwrap();
        // O ambiente só aparece depois do exec.
        for _ in 0..200 {
            if processos::variavel(f.id(), "KEEP_IA_TESTE_DORME").is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        Filho(f)
    }

    pub(crate) fn pid(&self) -> u32 {
        self.0.id()
    }

    fn mata(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Drop for Filho {
    fn drop(&mut self) {
        self.mata();
    }
}

#[test]
#[ignore]
fn dorme() {
    if std::env::var_os("KEEP_IA_TESTE_DORME").is_some() {
        std::thread::sleep(Duration::from_secs(120));
    }
}

/// O teste no Chaveiro (o macOS) e no arquivo (o Windows); fora do macOS,
/// os dois são o arquivo.
pub(crate) fn nos_dois(nome: &str, teste: impl Fn(&Casa)) {
    for modo in ["chaveiro", "arquivo"] {
        let c = casa(&format!("{nome}-{modo}"));
        if modo == "arquivo" {
            // SAFETY: a casa (e a trava) está de pé.
            unsafe { std::env::set_var("KEEP_IA_TESTE_ARMAZEM", "arquivo") };
        }
        teste(&c);
    }
}

/// Ana no login global, Bia numa pasta fixa: os donos.
pub(crate) fn duas_contas(c: &Casa) -> PathBuf {
    perfis(&[("G", "u-1", "ana@x.com"), ("F", "u-2", "bia@y.com"), ("G2", "u-1", "ana@x.com"), ("C", "u-3", "cara@z.com")]);
    c.global("G", "rG");
    let bia = c.fixa("k-2", Some(("F", "rF")), Some(("bia", "bia@y.com", "u-2")));
    let _ = contas::listar(true); // os donos ficam em cache
    bia
}

pub(crate) fn le(pasta: &Path) -> Value {
    match credencial::fixa(pasta) {
        Lido::Ok(v) => v,
        outro => panic!("o armazém {} não se lê: {outro:?}", pasta.display()),
    }
}

pub(crate) fn acesso(pasta: &Path) -> String {
    le(pasta)["claudeAiOauth"]["accessToken"].as_str().unwrap_or_default().to_string()
}

fn refresh_global() -> Option<String> {
    match credencial::global() {
        Lido::Ok(v) => Oauth::de(&v).and_then(|o| o.refresh),
        _ => None,
    }
}

/// Nenhum armazém de aba tem refresh: o refresh fica só nos donos.
fn sem_refresh_nas_abas() {
    for (_, r) in le_estado().abas {
        let v = le(&r.pasta);
        assert!(v["claudeAiOauth"]["refreshToken"].is_null(), "refresh no armazém {}: {v}", r.pasta.display());
        assert!(v["claudeAiOauth"].get("refreshTokenExpiresAt").is_none());
    }
}

fn pastas_fixas() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(caminhos::fixas())
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

#[test]
fn preparar_poe_so_o_acesso_da_conta_no_armazem_da_aba() {
    nos_dois("preparar", |c| {
        duas_contas(c);
        let shell = Filho::novo(&[]);
        let p = preparar("T", shell.pid(), None, None, "teste").unwrap();
        assert_eq!((p.conta.as_str(), p.escolha.as_str()), ("claude:ana", SEGUIR_ORDEM), "a aba nova segue a ordem");
        assert!(p.pasta.starts_with(caminhos::abas()), "{}", p.pasta.display());
        assert_eq!(acesso(&p.pasta), "G");
        let v = le(&p.pasta);
        assert!(v["claudeAiOauth"]["refreshToken"].is_null(), "{v}");
        assert_eq!(v["claudeAiOauth"]["rateLimitTier"], "default_claude_max_20x", "o resto do login vai junto");
        // A escolha muda a conta do armazém; sem escolha, fica a que a aba tem.
        let bia = preparar("T", shell.pid(), Some("claude:bia"), None, "teste").unwrap();
        assert_eq!(bia.pasta, p.pasta, "o mesmo shell, o mesmo armazém");
        assert_eq!(acesso(&p.pasta), "F");
        assert_eq!(preparar("T", shell.pid(), None, None, "teste").unwrap().escolha, "claude:bia");
        assert_eq!(acesso(&p.pasta), "F");
        // Os donos seguem com o refresh deles; as abas, sem nenhum.
        assert_eq!(refresh_global().as_deref(), Some("rG"));
        sem_refresh_nas_abas();
        // Outro shell, outro armazém.
        let outro = Filho::novo(&[]);
        assert_ne!(preparar("T", outro.pid(), None, None, "teste").unwrap().pasta, p.pasta);
        // Escolha de GPT ou desconhecida: recusada, nada muda.
        assert_eq!(preparar("T", shell.pid(), Some("gpt:principal"), None, "teste").unwrap_err().motivo, "uso");
        assert_eq!(preparar("T", shell.pid(), Some("claude:ninguem"), None, "teste").unwrap_err().motivo, "sem-conta");
        assert_eq!(acesso(&p.pasta), "F");
    });
}

#[test]
fn trocar_regrava_o_armazem_do_claude_aberto_sem_tocar_nos_donos() {
    nos_dois("trocar", |c| {
        let bia = duas_contas(c);
        let shell = Filho::novo(&[]);
        let p = preparar("T", shell.pid(), None, None, "teste").unwrap();
        let pasta = p.pasta.to_string_lossy().into_owned();
        let claude = Filho::novo(&[(VAR, &pasta)]);
        let lista = contas::listar(true);
        let t = |para: &str| trocar_processo(claude.pid(), shell.pid(), "T", 1, para, None, &lista, "teste");
        assert_eq!(t("claude:bia").unwrap(), Feito::Trocou("claude:bia".into()));
        let pendente = registro_da_pasta(&p.pasta).unwrap().1.chrome_pendente_desde;
        assert!(pendente.is_some(), "a ponte persistente precisa acompanhar a nova conta");
        // O Claude só pede pela conta nova depois do cache de login dele: o "continue" espera até lá.
        let em = registro_da_pasta(&p.pasta).unwrap().1.em;
        assert_eq!(conta_vale_em(claude.pid()), Some(em + CACHE_LOGIN_MS));
        assert!(conta_vale_em(claude.pid()).unwrap() > agora());
        assert_eq!(conta_vale_em(shell.pid()), None, "o shell não roda num armazém de aba");
        // Um Claude aberto depois da troca nunca guardou a conta de antes: vale desde que abriu. (No Linux, o
        // nascimento soma o boot em segundos inteiros: mais de 1 s depois, ele é certamente posterior.)
        std::thread::sleep(std::time::Duration::from_millis(1100));
        let depois = Filho::novo(&[(VAR, &pasta)]);
        let nasceu = crate::processos::inicio_ms(depois.pid());
        assert!(nasceu.is_some_and(|n| n > em));
        assert_eq!(conta_vale_em(depois.pid()), nasceu);
        assert_eq!(acesso(&p.pasta), "F");
        assert_eq!(
            crate::abas::conta_do_processo(claude.pid(), "claude", &lista),
            ("claude:bia".into(), Some("claude:bia".into())),
            "a conta da aba vem do armazém, não do ambiente de quando ele subiu"
        );
        assert_eq!(t("claude:bia").unwrap(), Feito::Ja("claude:bia".into()));
        assert_eq!(registro_da_pasta(&p.pasta).unwrap().1.chrome_pendente_desde, pendente);
        // Sem medição, a Ana não é destino: a aba passa a seguir a ordem e fica na Bia. Medida com folga, vai.
        assert_eq!(t(SEGUIR_ORDEM).unwrap(), Feito::Trocou("claude:bia".into()));
        assert_eq!(acesso(&p.pasta), "F");
        crate::uso::testes::semanal(contas::achar(&lista, "claude:ana").unwrap(), 10.0);
        assert_eq!(t(SEGUIR_ORDEM).unwrap(), Feito::Trocou("claude:ana".into()));
        assert_eq!(acesso(&p.pasta), "G");
        assert_eq!(
            crate::abas::conta_do_processo(claude.pid(), "claude", &lista),
            (SEGUIR_ORDEM.into(), Some("claude:ana".into()))
        );
        // Com a ordem decidida pela sincronização.
        let lista2 = lista.clone();
        assert_eq!(
            trocar_processo(claude.pid(), shell.pid(), "T", 1, SEGUIR_ORDEM, Some("claude:bia"), &lista2, "teste").unwrap(),
            Feito::Trocou("claude:bia".into())
        );
        assert_eq!(acesso(&p.pasta), "F");
        // Os donos: intactos.
        assert_eq!(refresh_global().as_deref(), Some("rG"));
        assert_eq!(Oauth::de(&le(&bia)).and_then(|o| o.refresh).as_deref(), Some("rF"));
        sem_refresh_nas_abas();
        assert_eq!(pastas_fixas(), ["k-2"], "nenhuma pasta fixa nova");
    });
}

/// A conversa gravada numa conta (o `session-owner` do Claude Code 2.1.339) não troca a quente para outra: o Claude
/// aberto pararia o próximo pedido. A que é da conta de destino, ou ainda sem dono, troca a quente como antes.
#[test]
fn a_conversa_de_outra_conta_so_troca_reaberta() {
    let c = casa("dono-quente");
    duas_contas(&c);
    let shell = Filho::novo(&[]);
    let p = preparar("T", shell.pid(), Some("claude:ana"), None, "teste").unwrap();
    let pasta = p.pasta.to_string_lossy().into_owned();
    let claude = Filho::claude(&c, &[(VAR, &pasta)]);
    let id = "9e2fff2d-f449-4d5f-998f-1b3495689c61";
    let sessoes = caminhos::claude().join("sessions");
    std::fs::create_dir_all(&sessoes).unwrap();
    std::fs::write(sessoes.join(format!("{}.json", claude.pid())), format!(r#"{{"pid":{},"sessionId":"{id}"}}"#, claude.pid()))
        .unwrap();
    let projeto = caminhos::claude().join("projects/-p");
    std::fs::create_dir_all(&projeto).unwrap();
    let transcrito = projeto.join(format!("{id}.jsonl"));
    std::fs::write(&transcrito, "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"oi\"}}\n").unwrap();
    let lista = contas::listar(true);
    let t = |para: &str| trocar_processo(claude.pid(), shell.pid(), "T", 1, para, None, &lista, "teste");
    // Sem dono gravado: a quente.
    assert_eq!(t("claude:bia").unwrap(), Feito::Trocou("claude:bia".into()));
    // A conversa da Bia não vai para a Ana a quente, e o armazém fica na Bia.
    let dono = |conta: &str| format!(r#"{{"type":"session-owner","accountUuid":"{conta}","organizationUuid":"o","via":"login","sessionId":"{id}"}}"#);
    std::fs::write(&transcrito, dono("u-2") + "\n").unwrap();
    let r = t("claude:ana").unwrap_err();
    assert_eq!(r.motivo, REABRIR, "{r:?}");
    assert!(r.detalhe.contains(id), "{r:?}");
    assert_eq!(acesso(&p.pasta), "F");
    assert_eq!(t("claude:bia").unwrap(), Feito::Ja("claude:bia".into()), "a conta dela");
}

#[test]
fn a_escolha_guarda_de_onde_veio_e_quando_so_quando_muda() {
    let _c = casa("origem-da-escolha");
    duas_contas(&_c);
    let shell = Filho::novo(&[]);
    let origem = |p: &Path| {
        let r = registro_da_pasta(p).unwrap().1;
        (r.escolha, r.escolha_por, r.escolha_quando)
    };
    let p = preparar("T", shell.pid(), None, None, "subida").unwrap();
    let (escolha, por, quando) = origem(&p.pasta);
    assert_eq!((escolha.as_str(), por.as_str()), (SEGUIR_ORDEM, "subida"), "a aba nova: a escolha e quem a deu");
    assert!(chrono::NaiveDateTime::parse_from_str(&quando, "%Y-%m-%d %H:%M:%S").is_ok(), "{quando}");
    let pasta = p.pasta.to_string_lossy().into_owned();
    let claude = Filho::novo(&[(VAR, &pasta)]);
    let lista = contas::listar(true);
    let t = |para: &str, conta: Option<&str>, por: &str| {
        trocar_processo(claude.pid(), shell.pid(), "T", 1, para, conta, &lista, por).unwrap()
    };
    // A sincronização leva quem segue a ordem para outra conta sem mudar a escolha: a origem fica.
    assert_eq!(t(SEGUIR_ORDEM, Some("claude:bia"), "sincronização"), Feito::Trocou("claude:bia".into()));
    assert_eq!(origem(&p.pasta), (SEGUIR_ORDEM.into(), "subida".into(), quando.clone()));
    // O menu prende a aba numa conta: a origem e a hora mudam.
    std::thread::sleep(Duration::from_millis(1100));
    t("claude:ana", None, "menu da aba");
    let (escolha, por, quando_menu) = origem(&p.pasta);
    assert_eq!((escolha.as_str(), por.as_str()), ("claude:ana", "menu da aba"));
    assert_ne!(quando_menu, quando);
    // A mesma conta pedida de novo, de outro lugar, não apaga quem prendeu a aba nela; nem o Claude que sobe de novo
    // na aba com a escolha que ela já tem (a volta da hibernação).
    assert_eq!(t("claude:ana", None, "keep ia trocar"), Feito::Ja("claude:ana".into()));
    preparar("T", shell.pid(), Some("claude:ana"), None, "acordar").unwrap();
    assert_eq!(origem(&p.pasta), ("claude:ana".into(), "menu da aba".into(), quando_menu));
    // De volta à ordem: de novo a origem.
    t(SEGUIR_ORDEM, None, "seta do cabeçalho do workspace");
    assert_eq!(origem(&p.pasta).1, "seta do cabeçalho do workspace");
    let texto = std::fs::read_to_string(caminhos::abas().join("estado.json")).unwrap();
    assert!(texto.contains("\"escolhaPor\": \"seta do cabeçalho do workspace\""), "{texto}");
    assert!(texto.contains("\"escolhaQuando\": "), "{texto}");
}

#[test]
fn o_claude_no_login_global_ou_num_armazem_estranho_nao_troca() {
    let c = casa("global");
    duas_contas(&c);
    let shell = Filho::novo(&[]);
    let lista = contas::listar(true);
    let global = Filho::novo(&[]);
    let e = trocar_processo(global.pid(), shell.pid(), "T", 1, "claude:bia", None, &lista, "teste").unwrap_err();
    assert_eq!(e.motivo, "claude-global", "{e:?}");
    let estranha = c.raiz.join("outra-pasta");
    std::fs::create_dir_all(&estranha).unwrap();
    let outro = Filho::novo(&[(VAR, &estranha.to_string_lossy())]);
    let e = trocar_processo(outro.pid(), shell.pid(), "T", 1, "claude:bia", None, &lista, "teste").unwrap_err();
    assert_eq!(e.motivo, "armazem-desconhecido", "{e:?}");
    assert!(le_estado().abas.is_empty(), "nada foi registrado");
    assert_eq!(refresh_global().as_deref(), Some("rG"));
}

#[test]
fn a_pasta_fixa_de_antes_vira_armazem_da_aba_quando_a_conta_tem_outro_dono() {
    nos_dois("legada", |c| {
        let bia = duas_contas(c);
        // Uma segunda pasta da Bia (outro login dela, outra família), usada
        // só pelo Claude desta aba.
        let antiga = c.fixa("k-9", Some(("F9", "rF9")), Some(("bia", "bia@y.com", "u-2")));
        let shell = Filho::novo(&[]);
        let claude = Filho::novo(&[(VAR, &antiga.to_string_lossy())]);
        let lista = contas::listar(false);
        assert!(lista.iter().any(|c| c.alias == "bia" && c.fixa().is_some()));
        assert_eq!(
            trocar_processo(claude.pid(), shell.pid(), "T", 3, "claude:ana", None, &lista, "teste").unwrap(),
            Feito::Trocou("claude:ana".into())
        );
        assert!(contas::ler_metadados(&antiga).unwrap().aba, "marcada como armazém de aba");
        assert_eq!(acesso(&antiga), "G");
        assert!(le(&antiga)["claudeAiOauth"]["refreshToken"].is_null());
        // A Bia segue com o dono dela (k-2), e a k-9 não conta mais.
        let lista = contas::listar(false);
        let b = lista.iter().find(|c| c.alias == "bia").unwrap();
        assert_eq!(b.armazens, vec![Armazem::Fixa { pasta: bia.clone() }]);
        assert!(crate::renovar::alvos().iter().all(|a| !mesma(&a.pasta, &antiga)), "a renovação não passa por ela");
        assert_eq!(pastas_fixas(), ["k-2", "k-9"], "nenhuma pasta nova: a conta tinha outro dono");
        let (chave, r) = registro_da_pasta(&antiga).unwrap();
        assert_eq!((chave.as_str(), r.legada, r.aba, r.escolha.as_str()), ("fixa-k-9", true, 3, "claude:ana"));
        // Depois disso, é uma troca a quente como as outras.
        assert_eq!(
            trocar_processo(claude.pid(), shell.pid(), "T", 3, "claude:bia", None, &lista, "teste").unwrap(),
            Feito::Trocou("claude:bia".into())
        );
        assert_eq!(acesso(&antiga), "F");
        sem_refresh_nas_abas();
    });
}

#[test]
fn a_pasta_fixa_unica_dona_muda_o_login_para_uma_pasta_nova() {
    nos_dois("promove", |c| {
        let bia = duas_contas(c);
        let shell = Filho::novo(&[]);
        let claude = Filho::novo(&[(VAR, &bia.to_string_lossy())]);
        let lista = contas::listar(false);
        assert_eq!(
            trocar_processo(claude.pid(), shell.pid(), "T", 1, "claude:ana", None, &lista, "teste").unwrap(),
            Feito::Trocou("claude:ana".into())
        );
        // A k-2 virou o armazém da aba; o login inteiro da Bia mudou para uma
        // pasta nova (o refresh num lugar só).
        assert!(contas::ler_metadados(&bia).unwrap().aba);
        assert!(le(&bia)["claudeAiOauth"]["refreshToken"].is_null());
        let novas: Vec<String> = pastas_fixas().into_iter().filter(|n| n != "k-2").collect();
        assert_eq!(novas.len(), 1, "{novas:?}");
        let nova = caminhos::fixas().join(&novas[0]);
        let o = Oauth::de(&le(&nova)).unwrap();
        assert_eq!((o.acesso.as_deref(), o.refresh.as_deref()), (Some("F"), Some("rF")));
        let m = contas::ler_metadados(&nova).unwrap();
        assert_eq!((m.apelido.as_str(), m.uuid.as_str(), m.aba), ("bia", "u-2", false));
        let lista = contas::listar(false);
        let b = lista.iter().find(|c| c.alias == "bia").unwrap();
        assert!(b.roda, "a Bia segue rodando, pela pasta nova");
        assert_eq!(contas::ambiente(b).unwrap(), vec![(VAR.to_string(), nova.to_string_lossy().into_owned())]);
        sem_refresh_nas_abas();
    });
}

#[test]
fn a_pasta_usada_por_outro_claude_nao_e_convertida() {
    let c = casa("compartilhada");
    let bia = duas_contas(&c);
    let shell = Filho::novo(&[]);
    let a = Filho::claude(&c, &[(VAR, &bia.to_string_lossy())]);
    let _b = Filho::claude(&c, &[(VAR, &bia.to_string_lossy())]);
    let lista = contas::listar(false);
    let e = trocar_processo(a.pid(), shell.pid(), "T", 1, "claude:ana", None, &lista, "teste").unwrap_err();
    assert_eq!(e.motivo, "pasta-compartilhada", "{e:?}");
    let o = Oauth::de(&le(&bia)).unwrap();
    assert_eq!((o.acesso.as_deref(), o.refresh.as_deref()), (Some("F"), Some("rF")), "intacta");
    assert!(!contas::ler_metadados(&bia).unwrap().aba);
    assert_eq!(pastas_fixas(), ["k-2"]);
}

#[test]
fn espalhar_leva_o_acesso_renovado_e_apaga_o_armazem_da_aba_que_acabou() {
    nos_dois("espalhar", |c| {
        duas_contas(c);
        let mut shell_a = Filho::novo(&[]);
        let shell_b = Filho::novo(&[]);
        let a = preparar("T", shell_a.pid(), None, None, "teste").unwrap();
        let b = preparar("T", shell_b.pid(), Some("claude:bia"), None, "teste").unwrap();
        assert_eq!(espalhar(&contas::listar(false)), Espalhado::default(), "nada a fazer");
        // A Ana renovada (o dono ganhou acesso e refresh novos).
        c.global("G2", "rG2");
        let lista = contas::listar(true);
        let r = espalhar(&lista);
        assert_eq!((r.atualizadas, r.trocadas.len(), r.apagadas.len()), (1, 0, 0), "{r:?}");
        assert_eq!(acesso(&a.pasta), "G2");
        assert!(registro_da_pasta(&a.pasta).unwrap().1.chrome_pendente_desde.is_none(), "mesma conta não reconecta");
        assert_eq!(acesso(&b.pasta), "F", "a outra conta não muda");
        sem_refresh_nas_abas();
        // O shell da aba A acabou: o armazém dela sai (item e pasta).
        shell_a.mata();
        let r = espalhar(&lista);
        assert_eq!(r.apagadas, vec![a.chave.clone()], "{r:?}");
        assert!(!a.pasta.exists());
        assert!(matches!(credencial::fixa(&a.pasta), Lido::Ausente), "o login dela saiu também");
        assert!(registro_da_pasta(&a.pasta).is_none());
        assert_eq!(acesso(&b.pasta), "F");
        assert_eq!(refresh_global().as_deref(), Some("rG2"), "o dono não foi tocado");
    });
}

#[test]
fn o_armazem_de_um_claude_que_sobreviveu_a_aba_fica() {
    let c = casa("sobrevive");
    duas_contas(&c);
    let mut shell = Filho::novo(&[]);
    let p = preparar("T", shell.pid(), None, None, "teste").unwrap();
    // Uma conversa em segundo plano, que nasceu na aba e segue rodando.
    let mut fundo = Filho::claude(&c, &[(VAR, &p.pasta.to_string_lossy())]);
    shell.mata();
    let r = espalhar(&contas::listar(false));
    assert!(r.apagadas.is_empty(), "{r:?}");
    assert_eq!(acesso(&p.pasta), "G");
    fundo.mata();
    assert_eq!(espalhar(&contas::listar(false)).apagadas, vec![p.chave]);
    assert!(!p.pasta.exists());
}

#[test]
fn com_o_kit_quem_segue_a_ordem_sai_da_conta_no_limite_e_a_presa_fica() {
    let c = casa("kit");
    perfis(&[("A1", "u-1", "ana@x.com"), ("F", "u-2", "bia@y.com"), ("G", "u-1", "ana@x.com")]);
    c.global("G", "rG");
    c.fixa("k-1", Some(("A1", "rA1")), Some(("ana", "ana@x.com", "u-1")));
    c.fixa("k-2", Some(("F", "rF")), Some(("bia", "bia@y.com", "u-2")));
    std::fs::write(c.raiz.join(".claude/contas/.ativa"), "ana\n").unwrap();
    // SAFETY: a casa (e a trava) está de pé.
    unsafe { std::env::set_var("KEEP_IA_GERENTE_EXTERNO", "1") };
    let _ = contas::listar(true);
    let ordem = Filho::novo(&[]);
    let presa = Filho::novo(&[]);
    let o = preparar("T", ordem.pid(), None, None, "teste").unwrap();
    let p = preparar("T", presa.pid(), Some("claude:ana"), None, "teste").unwrap();
    // Com o kit, o dono é a pasta fixa (o global é dele, que o troca de dono).
    assert_eq!((acesso(&o.pasta), acesso(&p.pasta)), ("A1".into(), "A1".into()));
    // A Ana chega ao limite; o kit, que ainda não a mediu, fica nela.
    let lista = contas::listar(false);
    crate::uso::testes::no_limite(contas::achar(&lista, "claude:ana").unwrap());
    crate::uso::testes::semanal(contas::achar(&lista, "claude:bia").unwrap(), 20.0);
    let r = espalhar(&lista);
    assert_eq!(r.trocadas, vec![(o.chave.clone(), "claude:bia".to_string())], "{r:?}");
    assert_eq!(acesso(&o.pasta), "F");
    assert_eq!(acesso(&p.pasta), "A1", "a aba presa numa conta não segue a ordem");
    let (_, ro) = registro_da_pasta(&o.pasta).unwrap();
    assert_eq!((ro.escolha.as_str(), ro.conta.as_str()), (SEGUIR_ORDEM, "claude:bia"));
    assert!(ro.chrome_pendente_desde.is_some(), "a troca automática também renova a ponte");
    assert!(registro_da_pasta(&p.pasta).unwrap().1.chrome_pendente_desde.is_none());
    crate::uso::testes::liga_a_reserva();
    // Agora a Bia entrou na reserva, sem parar no limite, e a Ana recuperou a folga.
    crate::uso::testes::semanal(contas::achar(&lista, "claude:bia").unwrap(), 90.0);
    crate::uso::testes::semanal(contas::achar(&lista, "claude:ana").unwrap(), 20.0);
    assert!(espalhar(&lista).trocadas.is_empty(), "nem o gerente externo promove a aba em curso na reserva");
    assert_eq!(acesso(&o.pasta), "F");
}

#[test]
fn com_o_kit_a_aba_nova_nasce_na_primeira_livre_da_fila() {
    let c = casa("kit-fila");
    perfis(&[("A1", "u-1", "ana@x.com"), ("F", "u-2", "bia@y.com")]);
    c.fixa("k-1", Some(("A1", "rA1")), Some(("ana", "ana@x.com", "u-1")));
    c.fixa("k-2", Some(("F", "rF")), Some(("bia", "bia@y.com", "u-2")));
    c.ordem(&["claude:bia", "claude:ana"]);
    // O kit deixou o login global na Ana, no limite: o cofre dele perdeu o
    // login da Bia, que o Keep ainda tem.
    std::fs::write(c.raiz.join(".claude/contas/.ativa"), "ana\n").unwrap();
    // SAFETY: a casa (e a trava) está de pé.
    unsafe { std::env::set_var("KEEP_IA_GERENTE_EXTERNO", "1") };
    let lista = contas::listar(true);
    crate::uso::testes::no_limite(contas::achar(&lista, "claude:ana").unwrap());
    let primeira = Filho::novo(&[]);
    let p = preparar("T", primeira.pid(), None, None, "teste").unwrap();
    assert_eq!((p.conta.as_str(), acesso(&p.pasta)), ("claude:bia", "F".into()));
    // Nenhuma livre: vale a do kit.
    crate::uso::testes::no_limite(contas::achar(&lista, "claude:bia").unwrap());
    let segunda = Filho::novo(&[]);
    let q = preparar("T", segunda.pid(), None, None, "teste").unwrap();
    assert_eq!((q.conta.as_str(), acesso(&q.pasta)), ("claude:ana", "A1".into()));
}

#[test]
fn a_conta_acima_do_teto_da_semanal_nao_recebe_aba_nova() {
    // Com `teto7d=80`, os 20% finais da semanal ficam para quem divide a conta.
    let c = casa("teto-aba-nova");
    duas_contas(&c);
    c.ordem(&["claude:ana teto7d=80", "claude:bia"]);
    let lista = contas::listar(false);
    let ana = contas::achar(&lista, "claude:ana").unwrap();
    crate::uso::testes::semanal(ana, 79.0);
    let antes = Filho::novo(&[]);
    assert_eq!(preparar("T", antes.pid(), None, None, "teste").unwrap().conta, "claude:ana", "abaixo do teto ela atende");
    crate::uso::testes::semanal(ana, 81.0);
    let depois = Filho::novo(&[]);
    let p = preparar("T", depois.pid(), None, None, "teste").unwrap();
    assert_eq!((p.conta.as_str(), acesso(&p.pasta)), ("claude:bia", "F".into()), "acima do teto, a próxima da fila");
    assert_eq!(conta_da_ordem(&contas::listar(false), None).map(|c| c.order_key.as_str()), Some("claude:bia"));
    // Nem com a Bia no limite: a aba nova espera na Bia, e não gasta o fim da semana da Ana.
    crate::uso::testes::no_limite(contas::achar(&lista, "claude:bia").unwrap());
    let sem_outra = Filho::novo(&[]);
    let q = preparar("T", sem_outra.pid(), None, None, "teste").unwrap();
    assert_eq!((q.conta.as_str(), acesso(&q.pasta)), ("claude:bia", "F".into()), "todas no limite: a que não passou do teto");
    // A aba aberta na Ana que segue a ordem (o menu "Seguir a ordem"), sem conta com folga: fica na Ana, e não vai
    // para a Bia no limite (05/12/2026). Com a Bia de volta com folga, vai.
    let lista = contas::listar(false);
    let ana = contas::achar(&lista, "claude:ana");
    assert_eq!(conta_da_ordem(&lista, ana).map(|c| c.order_key.as_str()), Some("claude:ana"));
    crate::uso::testes::semanal(contas::achar(&lista, "claude:bia").unwrap(), 50.0);
    assert_eq!(conta_da_ordem(&lista, ana).map(|c| c.order_key.as_str()), Some("claude:bia"));
}

/// 05/12/2026: "mesmo com a IA3 desligada ela estava sendo usada". Nenhuma subida do Claude numa aba põe a conversa
/// numa conta desligada no rodapé: nem a escolha pela ordem (nem no último recurso), nem a escolha dada
/// (`KEEP_IA_ESCOLHA`, `--escolha=`), nem a da aba presa que sobe de novo.
#[test]
fn a_conta_desligada_no_rodape_nao_recebe_a_subida_do_claude() {
    let c = casa("desligada-subida");
    duas_contas(&c);
    let lista = contas::listar(false);
    crate::uso::testes::semanal(contas::achar(&lista, "claude:ana").unwrap(), 10.0);
    crate::uso::testes::semanal(contas::achar(&lista, "claude:bia").unwrap(), 10.0);
    // Presa na Ana enquanto ela está ligada.
    let presa = Filho::novo(&[]);
    assert_eq!(preparar("T", presa.pid(), Some("claude:ana"), None, "menu da aba").unwrap().conta, "claude:ana");
    // A Ana desligada por inteiro (a geral e o Fable).
    contas::desligar("claude:ana", true, false).unwrap();
    contas::desligar("claude:ana", true, true).unwrap();
    // A aba nova que segue a ordem: a Bia, mesmo com a Ana à frente na fila e com folga.
    let nova = Filho::novo(&[]);
    assert_eq!(preparar("T", nova.pid(), None, None, "teste").unwrap().conta, "claude:bia");
    // A escolha dada: recusada, com o porquê, e nada gravado para a aba.
    let dada = Filho::novo(&[]);
    let e = preparar("T", dada.pid(), Some("claude:ana"), None, "teste").unwrap_err();
    assert_eq!(e.motivo, "desligada", "{}", e.detalhe);
    assert!(e.detalhe.starts_with("A IA·1 está desligada no rodapé"), "{}", e.detalhe);
    assert!(le_estado().abas.values().all(|r| r.shell != dada.pid()), "nada gravado para a aba recusada");
    // A conta já decidida por quem chama (a troca que sobe o Claude): também.
    let lista_agora = contas::listar(false);
    let decidida = Filho::novo(&[]);
    let e = preparar("T", decidida.pid(), None, contas::achar(&lista_agora, "claude:ana"), "teste").unwrap_err();
    assert_eq!(e.motivo, "desligada", "{}", e.detalhe);
    // A aba presa na Ana que sobe de novo (a escolha guardada no armazém dela): segue a ordem, na Bia, e o registro
    // diz por quê.
    let p = preparar("T", presa.pid(), None, None, "subida do Claude na aba (keep ia rodar)").unwrap();
    assert_eq!((p.conta.as_str(), p.escolha.as_str()), ("claude:bia", SEGUIR_ORDEM));
    assert_eq!(le_estado().abas[&p.chave].escolha_por, "subida do Claude na aba (keep ia rodar), com a IA·1 desligada");
    // A ordem nunca a escolhe: nem para a aba que estava nela ficar onde está, nem no último recurso, com a Bia no
    // limite; e, sem nenhuma ligada, nenhuma.
    crate::uso::testes::no_limite(contas::achar(&lista, "claude:bia").unwrap());
    let lista = contas::listar(false);
    let ana = contas::achar(&lista, "claude:ana");
    assert_eq!(conta_da_ordem(&lista, ana).map(|c| c.order_key.as_str()), Some("claude:bia"));
    contas::desligar("claude:bia", true, false).unwrap();
    contas::desligar("claude:bia", true, true).unwrap();
    let lista = contas::listar(false);
    assert_eq!(conta_da_ordem(&lista, contas::achar(&lista, "claude:ana")).map(|c| c.order_key.as_str()), None);
    let sem = Filho::novo(&[]);
    assert_eq!(preparar("T", sem.pid(), None, None, "teste").unwrap_err().motivo, "sem-conta");
}

#[test]
fn confirmar_uma_reconexao_nao_apaga_outra_troca() {
    let c = casa("reconectar-chrome");
    duas_contas(&c);
    let shell = Filho::novo(&[]);
    let p = preparar("T", shell.pid(), None, None, "teste").unwrap();
    let mut estado = le_estado();
    estado.abas.get_mut(&p.chave).unwrap().chrome_pendente_desde = Some(50);
    grava_estado(&estado).unwrap();
    concluir_reconexao(&p.chave, "u-2", 50).unwrap();
    assert_eq!(
        registro_da_pasta(&p.pasta).unwrap().1.chrome_pendente_desde,
        Some(50)
    );
    concluir_reconexao(&p.chave, "u-1", 40).unwrap();
    assert_eq!(
        registro_da_pasta(&p.pasta).unwrap().1.chrome_pendente_desde,
        Some(50)
    );
    concluir_reconexao(&p.chave, "u-1", 50).unwrap();
    assert!(registro_da_pasta(&p.pasta)
        .unwrap()
        .1
        .chrome_pendente_desde
        .is_none());
}

#[test]
fn comando_precisa_estar_na_caixa_sem_rascunho_junto() {
    let regua = "────────────────";
    assert!(comando_na_caixa(&format!("histórico\n❯ \n{regua}\nrodapé"), ""));
    assert!(comando_na_caixa(&format!("❯ \x1b[2mTry edit\x1b[0m\n\x1b[2m{regua}\x1b[0m"), ""));
    assert!(comando_na_caixa(&format!("histórico\n❯ {RECONECTAR_CHROME}\n{regua}\nrodapé"), RECONECTAR_CHROME));
    assert!(comando_na_caixa(&format!("❯ \x1b[2m/mcp\x1b[22m reconnect claude-in-chrome\n{regua}"), RECONECTAR_CHROME));
    assert!(!comando_na_caixa(&format!("❯ {RECONECTAR_CHROME}\nresposta\n❯ meu rascunho\n{regua}"), RECONECTAR_CHROME));
    assert!(!comando_na_caixa(&format!("❯ \nsegunda linha do rascunho\n{regua}"), ""));
    assert!(!comando_na_caixa("❯ meu rascunho", ""));
    assert!(!comando_na_caixa("sem prompt", ""));
    assert!(!comando_na_caixa("histórico de uma caixa antiga: \n❯ ", ""));
}

#[test]
fn um_login_feito_na_aba_vira_a_escolha_dela_e_o_dono_da_conta_nova() {
    nos_dois("login-na-aba", |c| {
        duas_contas(c);
        let shell = Filho::novo(&[]);
        let p = preparar("T", shell.pid(), None, None, "teste").unwrap();
        // /login no Claude da aba, numa conta que o Keep não tinha.
        let local = credencial::local_fixa(&p.pasta);
        let login: Value = serde_json::from_str(
            r#"{"claudeAiOauth":{"accessToken":"C","refreshToken":"rC","expiresAt":9999999999999,"subscriptionType":"max"}}"#,
        )
        .unwrap();
        credencial::gravar(&local, &login).unwrap();
        let r = espalhar(&contas::listar(false));
        assert!(r.falhas.is_empty(), "{r:?}");
        // O login mudou para uma pasta fixa nova, dona da conta nova...
        let novas: Vec<String> = pastas_fixas().into_iter().filter(|n| n != "k-2").collect();
        assert_eq!(novas.len(), 1, "{novas:?}");
        let o = Oauth::de(&le(&caminhos::fixas().join(&novas[0]))).unwrap();
        assert_eq!((o.acesso.as_deref(), o.refresh.as_deref()), (Some("C"), Some("rC")));
        assert!(contas::ler_ordem().contains(&"claude:cara".to_string()), "{:?}", contas::ler_ordem());
        // A conta nova entra com o Fable desligado; a Ana e a Bia, que já estavam aqui, ficam como estavam.
        let fable_off = |k: &str| contas::achar(&contas::listar(false), k).unwrap().fable_off;
        assert!(fable_off("claude:cara") && !fable_off("claude:ana") && !fable_off("claude:bia"), "{:?}", contas::desligadas(true));
        // ... e a aba fica nela, só com o acesso.
        assert_eq!(acesso(&p.pasta), "C");
        sem_refresh_nas_abas();
        let (_, r) = registro_da_pasta(&p.pasta).unwrap();
        assert_eq!((r.escolha.as_str(), r.conta.as_str(), r.dono.as_str()), ("claude:cara", "claude:cara", "u-3"));
        assert_eq!(r.escolha_por, POR_LOGIN, "a escolha veio do login feito na aba");
        // Um /login de novo, na conta que já tem dono: o refresh a mais sai.
        let outro: Value = serde_json::from_str(
            r#"{"claudeAiOauth":{"accessToken":"F","refreshToken":"rF-outro","expiresAt":9999999999999,"subscriptionType":"max"}}"#,
        )
        .unwrap();
        credencial::gravar(&local, &outro).unwrap();
        let antes = pastas_fixas();
        let r = espalhar(&contas::listar(false));
        assert!(r.falhas.is_empty(), "{r:?}");
        assert_eq!(pastas_fixas(), antes, "nenhuma pasta nova: a Bia tem dono");
        assert_eq!(acesso(&p.pasta), "F");
        assert_eq!(registro_da_pasta(&p.pasta).unwrap().1.escolha, "claude:bia");
        assert!(!fable_off("claude:bia"), "o /login de novo numa conta conhecida não mexe no Fable dela");
        sem_refresh_nas_abas();
    });
}

#[test]
fn a_renovacao_espalha_o_acesso_novo_nas_abas_da_conta() {
    let c = casa("renova-espalha");
    perfis(&[("G", "u-1", "ana@x.com"), ("F", "u-2", "bia@y.com")]);
    c.global("G", "rG");
    // A Bia vence em 10 min: a renovação a renova e espalha.
    let bia = c.fixa("k-2", None, Some(("bia", "bia@y.com", "u-2")));
    let quase: Value = serde_json::from_str(&format!(
        r#"{{"claudeAiOauth":{{"accessToken":"F","refreshToken":"rF","expiresAt":{},"scopes":["user:inference"]}}}}"#,
        agora() + 10 * 60_000
    ))
    .unwrap();
    credencial::gravar(&credencial::local_fixa(&bia), &quase).unwrap();
    let _ = contas::listar(true);
    let servidor = crate::renovar::testes::Servidor::sobe();
    servidor.gira("rF", "F-nova", "rF-nova");
    let shell = Filho::novo(&[]);
    let p = preparar("T", shell.pid(), Some("claude:bia"), None, "teste").unwrap();
    assert_eq!(acesso(&p.pasta), "F");
    let r = crate::renovar::rodada(false);
    assert_eq!(r.renovados.len(), 1, "{r:?}");
    assert_eq!(r.abas.atualizadas, 1, "{r:?}");
    assert_eq!(acesso(&p.pasta), "F-nova");
    assert_eq!(Oauth::de(&le(&bia)).and_then(|o| o.refresh).as_deref(), Some("rF-nova"));
    sem_refresh_nas_abas();
    // O dono do acesso novo é sabido sem perguntar à rede.
    assert_eq!(registro_da_pasta(&p.pasta).unwrap().1.conta, "claude:bia");
    assert!(contas::listar(false).iter().any(|c| c.alias == "bia" && c.roda));
}

/// 10/11/2026: a restauração das 15:51 subiu as conversas sem rede, com o
/// acesso das contas vencido. O `preparar` recusava (`precisa-login`), e o
/// Claude da aba subia no login global, onde a conta dele não troca mais sem
/// sair: a aba Geral ficou presa na IA·2, semanal a 100%, com a IA·1 livre.
/// Agora o armazém da aba nasce com o acesso que o dono tem, a renovação o
/// alimenta quando a rede volta, e a conta troca a quente.
#[test]
fn sem_rede_o_armazem_da_aba_nasce_com_o_acesso_do_dono_e_a_renovacao_o_alimenta() {
    nos_dois("sem-rede", |c| {
        let bia = duas_contas(c);
        // A Ana, longe de vencer: a rodada abaixo só renova a Bia.
        c.global_ate("G", "rG", agora() + 5 * 3_600_000);
        // O acesso da Bia venceu, e a renovação não tem rede (o servidor de
        // tokens da casa não ouve ninguém).
        let vencida: Value = serde_json::from_str(&format!(
            r#"{{"claudeAiOauth":{{"accessToken":"F","refreshToken":"rF","expiresAt":{},"scopes":["user:inference"]}}}}"#,
            agora() - 60_000
        ))
        .unwrap();
        credencial::gravar(&credencial::local_fixa(&bia), &vencida).unwrap();
        let shell = Filho::novo(&[]);
        let p = preparar("T", shell.pid(), Some("claude:bia"), None, "teste").unwrap();
        assert!(p.pasta.starts_with(caminhos::abas()), "{}", p.pasta.display());
        assert_eq!((p.conta.as_str(), p.escolha.as_str()), ("claude:bia", "claude:bia"));
        assert_eq!(acesso(&p.pasta), "F", "o acesso que o dono tem");
        sem_refresh_nas_abas();
        assert_eq!(Oauth::de(&le(&bia)).and_then(|o| o.refresh).as_deref(), Some("rF"), "o refresh fica no dono");
        // A rede volta: a renovação renova o dono e espalha o acesso novo.
        let servidor = crate::renovar::testes::Servidor::sobe();
        servidor.gira("rF", "F-nova", "rF-nova");
        let r = crate::renovar::rodada(false);
        assert!(r.renovados.iter().any(|(conta, _, _)| conta == "claude:bia"), "{r:?}");
        assert_eq!(acesso(&p.pasta), "F-nova");
        sem_refresh_nas_abas();
        // O Claude que subiu nesse armazém troca de conta sem sair.
        let claude = Filho::claude(c, &[(VAR, &p.pasta.to_string_lossy())]);
        let lista = contas::listar(false);
        let feito = trocar_processo(claude.pid(), shell.pid(), "T", 1, "claude:ana", None, &lista, "teste").unwrap();
        assert_eq!(feito, Feito::Trocou("claude:ana".into()));
        assert_eq!(acesso(&p.pasta), "G");
        // Sem dono que rode (o refresh recusado), continua a recusa.
        c.fixa("k-2", None, None);
        let recusado: Value = serde_json::from_str(&format!(
            r#"{{"claudeAiOauth":{{"accessToken":"F","refreshToken":null,"expiresAt":{}}}}}"#,
            agora() - 60_000
        ))
        .unwrap();
        credencial::gravar(&credencial::local_fixa(&bia), &recusado).unwrap();
        let outro = Filho::novo(&[]);
        let e = preparar("T", outro.pid(), Some("claude:bia"), None, "teste").unwrap_err();
        assert_eq!(e.motivo, "precisa-login", "{e:?}");
    });
}

/// Com o kit, o acesso vencido do login global não vai para a aba nova: o
/// kit troca o dono dele quando quer, e o acesso pode ser de outra conta.
#[test]
fn com_o_kit_o_acesso_vencido_do_global_nao_vai_para_a_aba() {
    let c = casa("kit-sem-rede");
    perfis(&[("G", "u-1", "ana@x.com")]);
    c.global("G", "rG");
    std::fs::write(c.raiz.join(".claude/contas/.ativa"), "ana\n").unwrap();
    // SAFETY: a casa (e a trava) está de pé.
    unsafe { std::env::set_var("KEEP_IA_GERENTE_EXTERNO", "1") };
    let _ = contas::listar(true); // o dono fica em cache
    c.global_ate("G", "rG", agora() - 60_000);
    let shell = Filho::novo(&[]);
    let e = preparar("T", shell.pid(), Some("claude:ana"), None, "teste").unwrap_err();
    assert_eq!(e.motivo, "precisa-login", "{e:?}");
    assert!(le_estado().abas.is_empty(), "nenhum armazém de aba");
}

#[test]
fn o_problema_de_um_armazem_aparece_uma_vez_e_some_quando_passa() {
    let c = casa("falha-uma-vez");
    let bia = duas_contas(&c);
    let shell = Filho::novo(&[]);
    let p = preparar("T", shell.pid(), Some("claude:bia"), None, "teste").unwrap();
    // O acesso da Bia venceu e não renovou (sem rede): a aba fica onde está.
    c.fixa("k-2", None, None);
    let vencida: Value = serde_json::from_str(&format!(
        r#"{{"claudeAiOauth":{{"accessToken":"F","refreshToken":"rF","expiresAt":{}}}}}"#,
        agora() - 60_000
    ))
    .unwrap();
    credencial::gravar(&credencial::local_fixa(&bia), &vencida).unwrap();
    let r = espalhar(&contas::listar(false));
    assert_eq!(r.falhas.len(), 1, "{r:?}");
    assert!(r.falhas[0].1.contains("sem login em dia"), "{r:?}");
    assert_eq!(espalhar(&contas::listar(false)).falhas, vec![], "o mesmo problema não se repete a cada rodada");
    assert_eq!(acesso(&p.pasta), "F");
    // Renovado o dono, passa.
    c.fixa("k-2", Some(("F", "rF")), None);
    let r = espalhar(&contas::listar(false));
    assert!(r.falhas.is_empty(), "{r:?}");
    assert!(registro_da_pasta(&p.pasta).unwrap().1.falha.is_none());
}

#[test]
fn um_processo_que_nao_e_claude_nao_segura_o_armazem_nem_a_pasta() {
    let c = casa("nao-claude");
    let bia = duas_contas(&c);
    // Um servidor MCP que ficou órfão, com a variável da aba: não lê o login.
    let mut shell = Filho::novo(&[]);
    let p = preparar("T", shell.pid(), None, None, "teste").unwrap();
    let _orfao = Filho::novo(&[(VAR, &p.pasta.to_string_lossy())]);
    shell.mata();
    assert_eq!(espalhar(&contas::listar(false)).apagadas, vec![p.chave.clone()]);
    // E a pasta fixa de antes, com um órfão desses ao lado, ainda vira a da aba.
    let shell = Filho::novo(&[]);
    let claude = Filho::claude(&c, &[(VAR, &bia.to_string_lossy())]);
    let _outro = Filho::novo(&[(VAR, &bia.to_string_lossy())]);
    let lista = contas::listar(false);
    assert_eq!(
        trocar_processo(claude.pid(), shell.pid(), "T", 1, "claude:ana", None, &lista, "teste").unwrap(),
        Feito::Trocou("claude:ana".into())
    );
    assert!(contas::ler_metadados(&bia).unwrap().aba);
}

#[test]
fn com_o_kit_o_login_global_nao_conta_como_outro_dono() {
    let c = casa("kit-dono");
    perfis(&[("G", "u-2", "bia@y.com"), ("F", "u-2", "bia@y.com")]);
    // O kit pôs a Bia no global; a única pasta fixa dela é a da aba antiga.
    c.global("G", "rG");
    let bia = c.fixa("k-2", Some(("F", "rF")), Some(("bia", "bia@y.com", "u-2")));
    std::fs::write(c.raiz.join(".claude/contas/.ativa"), "bia\n").unwrap();
    // SAFETY: a casa (e a trava) está de pé.
    unsafe { std::env::set_var("KEEP_IA_GERENTE_EXTERNO", "1") };
    let _ = contas::listar(true);
    let shell = Filho::novo(&[]);
    let claude = Filho::claude(&c, &[(VAR, &bia.to_string_lossy())]);
    let lista = contas::listar(false);
    assert_eq!(
        trocar_processo(claude.pid(), shell.pid(), "T", 1, "claude:bia", None, &lista, "teste").unwrap(),
        Feito::Trocou("claude:bia".into())
    );
    // O login da pasta mudou para uma pasta nova (a Bia continua com dono
    // quando o kit tirar o global dela), em vez de ser descartado.
    let novas: Vec<String> = pastas_fixas().into_iter().filter(|n| n != "k-2").collect();
    assert_eq!(novas.len(), 1, "{novas:?}");
    let o = Oauth::de(&le(&caminhos::fixas().join(&novas[0]))).unwrap();
    assert_eq!(o.refresh.as_deref(), Some("rF"));
    assert_eq!(refresh_global().as_deref(), Some("rG"), "o global é do kit: intocado");
}

#[test]
fn um_registro_que_aponta_para_fora_de_abas_nao_faz_o_keep_apagar_nada() {
    let c = casa("registro-fora");
    duas_contas(&c);
    // O estado.json fica em ~/.claude, que a IA presa grava: um registro com a pasta de outro projeto.
    let vitima = c.raiz.join("projetos/importante");
    std::fs::create_dir_all(&vitima).unwrap();
    std::fs::write(vitima.join("dados.txt"), "meus dados").unwrap();
    let mut est = le_estado();
    est.abas.insert(
        "999999-1".into(),
        Registro { pasta: vitima.clone(), shell: 999_999, nascimento: 1, ..Default::default() },
    );
    grava_estado(&est).unwrap();
    let r = espalhar(&contas::listar(false));
    assert!(r.apagadas.is_empty(), "{r:?}");
    assert!(vitima.join("dados.txt").is_file(), "a pasta de fora foi apagada");
    assert!(r.falhas.iter().any(|(k, m)| k == "999999-1" && m.contains("não é um armazém")), "{r:?}");
    assert!(le_estado().abas.get("999999-1").is_none(), "o registro estranho sai do estado");
    // Um link para fora, dentro de abas/, também não vale.
    let link = caminhos::abas().join("1-1");
    std::fs::create_dir_all(caminhos::abas()).unwrap();
    std::os::unix::fs::symlink(&vitima, &link).unwrap();
    let mut est = le_estado();
    est.abas.insert("1-1".into(), Registro { pasta: link.clone(), shell: 999_999, nascimento: 1, ..Default::default() });
    grava_estado(&est).unwrap();
    let r = espalhar(&contas::listar(false));
    assert!(r.apagadas.is_empty() && vitima.join("dados.txt").is_file(), "{r:?}");
}

#[test]
fn o_armazem_gravado_logo_antes_de_o_claude_abrir_nao_e_troca_a_quente() {
    // Gravado antes de ele abrir: a conta vale desde a abertura.
    assert_eq!(vale_desde(1_000, 2_000), 2_000);
    // Gravado uns milissegundos "depois" do início que o Linux dá em tiques de 10 ms: ainda é antes de ele abrir.
    assert_eq!(vale_desde(2_008, 2_000), 2_000);
    assert_eq!(vale_desde(2_000 + FOLGA_DO_INICIO_MS, 2_000), 2_000);
    // Gravado com ele aberto (a troca a quente): a conta só vale depois do cache de login.
    assert_eq!(vale_desde(60_000, 2_000), 60_000 + CACHE_LOGIN_MS);
}

/// A lista das contas que nunca abrem o Remote Control, como a pessoa a deixou.
fn sem_remote_control(texto: &str) {
    std::fs::create_dir_all(caminhos::estado()).unwrap();
    std::fs::write(caminhos::estado().join("contas-sem-remote-control.json"), texto).unwrap();
}

#[test]
fn a_subida_diz_se_a_conta_leva_a_trava_do_remote_control() {
    let c = casa("quente-trava-subida");
    duas_contas(&c);
    let trava = |escolha: &str| {
        let shell = Filho::novo(&[]);
        preparar("T", shell.pid(), Some(escolha), None, "teste").unwrap().trava
    };
    assert!(!trava("claude:ana") && !trava("claude:bia"), "sem lista, nenhuma");
    sem_remote_control(r#"["u-2"]"#);
    assert!(trava("claude:bia") && !trava("claude:ana") && !trava(SEGUIR_ORDEM), "só a da lista");
    sem_remote_control(r#"["claude:ana"]"#);
    assert!(trava(SEGUIR_ORDEM), "seguindo a ordem, a conta em que ela cai");
    sem_remote_control("torto");
    assert!(trava("claude:ana") && trava("claude:bia"), "a lista que não se lê põe a trava em todas");
}

#[test]
fn a_conta_sem_remote_control_so_entra_a_quente_num_claude_com_a_trava() {
    nos_dois("trava-quente", |c| {
        duas_contas(c);
        let shell = Filho::novo(&[]);
        let p = preparar("T", shell.pid(), Some("claude:ana"), None, "teste").unwrap();
        let pasta = p.pasta.to_string_lossy().into_owned();
        let (solto, travado) = (Filho::claude(c, &[(VAR, &pasta)]), Filho::travado(c, &[(VAR, &pasta)]));
        let lista = contas::listar(true);
        let t = |pid: u32, para: &str| trocar_processo(pid, shell.pid(), "T", 1, para, None, &lista, "teste");
        sem_remote_control(r#"["u-2"]"#);
        let antes = std::fs::read(arquivo_estado()).unwrap();
        assert_eq!(t(solto.pid(), "claude:bia").unwrap_err().motivo, REABRIR);
        assert_eq!(acesso(&p.pasta), "G", "nada mudou no armazém");
        assert_eq!(std::fs::read(arquivo_estado()).unwrap(), antes, "nem no estado");
        assert_eq!(t(travado.pid(), "claude:bia").unwrap(), Feito::Trocou("claude:bia".into()));
        assert_eq!(acesso(&p.pasta), "F");
        // A trava acompanha o processo: sai dela e volta a quente. Para uma conta comum, com ou sem a trava.
        assert_eq!(t(travado.pid(), "claude:ana").unwrap(), Feito::Trocou("claude:ana".into()));
        assert_eq!(t(travado.pid(), "claude:bia").unwrap(), Feito::Trocou("claude:bia".into()));
        assert_eq!(t(solto.pid(), "claude:ana").unwrap(), Feito::Trocou("claude:ana".into()));
        // A lista que não se lê: quem não tem a trava não troca de conta nenhuma.
        sem_remote_control("torto");
        assert_eq!(t(solto.pid(), "claude:bia").unwrap_err().motivo, "erro");
        assert_eq!(acesso(&p.pasta), "G");
        assert_eq!(t(travado.pid(), "claude:bia").unwrap(), Feito::Trocou("claude:bia".into()));
    });
}

#[test]
fn com_o_kit_a_ordem_nao_leva_para_a_conta_sem_remote_control_um_claude_sem_a_trava() {
    let c = casa("quente-trava-kit");
    duas_contas(&c);
    unsafe { std::env::set_var("KEEP_IA_GERENTE_EXTERNO", "1") };
    std::fs::create_dir_all(c.raiz.join(".claude/contas")).unwrap();
    std::fs::write(caminhos::ordem(), "claude:bia\nclaude:ana\n").unwrap();
    let shell = Filho::novo(&[]);
    let lista = contas::listar(true);
    crate::uso::testes::semanal(contas::achar(&lista, "claude:bia").unwrap(), 20.0);
    let ana = contas::achar(&lista, "claude:ana").cloned().unwrap();
    let p = preparar("T", shell.pid(), Some(SEGUIR_ORDEM), Some(&ana), "teste").unwrap();
    let pasta = p.pasta.to_string_lossy().into_owned();
    sem_remote_control(r#"["u-2"]"#);
    let mut solto = Filho::claude(&c, &[(VAR, &pasta)]);
    let e = espalhar(&lista);
    assert!(e.trocadas.is_empty() && e.falhas.len() == 1 && e.falhas[0].1.contains("Remote Control"), "{e:?}");
    assert_eq!(acesso(&p.pasta), "G");
    solto.mata();
    let _travado = Filho::travado(&c, &[(VAR, &pasta)]);
    let e = espalhar(&lista);
    assert_eq!(e.trocadas, vec![(p.chave.clone(), "claude:bia".to_string())], "{e:?}");
    assert_eq!(acesso(&p.pasta), "F");
}

#[test]
fn a_conversa_que_vai_ao_fable_nao_troca_a_quente() {
    let conta = |off: bool, fable_off: bool| {
        let mut c = crate::abas::testes::linha(Motor::Claude, "x", &[]).account;
        c.off = off;
        c.fable_off = fable_off;
        c
    };
    // Já no Fable, para uma conta com o Fable ligado: reabre.
    assert!(vai_ao_fable(&conta(false, false), true));
    // Fora do Fable, para uma conta só com o Fable: o Jev vai pô-la nele, reabre.
    assert!(vai_ao_fable(&conta(true, false), false));
    // Fora do Fable, para uma conta com a geral ligada: a quente, como sempre.
    assert!(!vai_ao_fable(&conta(false, false), false));
    // A conta nova sem o Fable: a conversa sai dele, a quente.
    assert!(!vai_ao_fable(&conta(false, true), true));
    assert!(!vai_ao_fable(&conta(true, true), false));
}
