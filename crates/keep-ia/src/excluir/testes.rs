//! A exclusão de uma conta numa casa falsa: o Chaveiro de mentira do macOS e o arquivo do Windows, processos de
//! verdade no papel do shell das abas, um servidor de perfil nesta máquina e nenhum keepd. Nenhuma conta de verdade.

use super::*;
use crate::contas::testes::{Casa, casa, perfis};
use crate::quente::testes::{Filho, acesso, duas_contas, le, nos_dois};

/// O login global, com o que mais o Claude Code guarda ao lado dele (o `mcpOAuth` dos servidores MCP).
fn global_com(c: &Casa, valor: &Value) {
    let texto = valor.to_string();
    if credencial::usa_chaveiro() {
        std::fs::write(c.raiz.join("chaveiro").join(credencial::SERVICO_GLOBAL), texto).unwrap();
    } else {
        std::fs::write(c.raiz.join(".claude/.credentials.json"), texto).unwrap();
    }
}

fn chaves() -> Vec<String> {
    contas::listar(false).iter().map(|c| c.order_key.clone()).collect()
}

fn hibernadas_com(linhas: &[(&str, u32, &str)]) {
    let abas: Vec<Value> = linhas
        .iter()
        .map(|(ws, aba, conta)| json!({ "workspace": ws, "aba": aba, "ia": { "agente": "claude", "conta": conta }, "desde_ms": 1 }))
        .collect();
    let pasta = caminhos::restauro();
    std::fs::create_dir_all(&pasta).unwrap();
    std::fs::write(pasta.join("adormecidas.json"), json!({ "keepd": { "pid": 1, "inicio_ms": 1 }, "abas": abas }).to_string()).unwrap();
}

fn contas_hibernadas() -> Vec<String> {
    let v: Value = serde_json::from_slice(&std::fs::read(caminhos::restauro().join("adormecidas.json")).unwrap()).unwrap();
    v["abas"].as_array().unwrap().iter().map(|e| e["ia"]["conta"].as_str().unwrap().to_string()).collect()
}

#[test]
fn a_pasta_fixa_sai_com_o_login_e_a_aba_presa_nela_passa_a_seguir_a_ordem() {
    nos_dois("excluir-fixa", |c| {
        let bia = duas_contas(c);
        c.ordem(&["# fila", "claude:ana", "claude:bia teto7d=80"]);
        // Presa na Bia enquanto ela está ligada: desligada, nada a põe nela (`uso::Linha::usavel`).
        let shell = Filho::novo(&[]);
        let presa = quente::preparar("T", shell.pid(), Some("claude:bia"), None, "teste").unwrap();
        let outro = Filho::novo(&[]);
        let livre = quente::preparar("T", outro.pid(), None, None, "teste").unwrap();
        contas::desligar("claude:bia", true, false).unwrap();
        contas::desligar("claude:bia", true, true).unwrap();
        contas::desligar("claude:ana", true, true).unwrap();
        assert_eq!(acesso(&presa.pasta), "F");
        hibernadas_com(&[("T", 7, "claude:bia"), ("T", 8, "claude:ana"), ("T", 9, SEGUIR_ORDEM)]);

        let r = excluir("claude:bia", false).unwrap();
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(r["abas"]["escolhasSoltas"], 1, "{r}");
        assert_eq!(r["abas"]["hibernadas"], 1, "{r}");
        // O login e a pasta da Bia, fora; o global da Ana, intacto.
        assert!(!bia.exists(), "a pasta fixa sai");
        assert!(matches!(credencial::fixa(&bia), Lido::Ausente), "o login dela também");
        assert!(matches!(credencial::global(), Lido::Ok(ref v) if v["claudeAiOauth"]["refreshToken"] == "rG"));
        // Fora da fila e das chavinhas; as outras linhas, como estavam.
        assert_eq!(contas::ler_ordem(), ["claude:ana"]);
        assert_eq!(chaves(), ["claude:ana"]);
        assert!(contas::desligadas(false).is_empty());
        assert_eq!(contas::desligadas(true).into_iter().collect::<Vec<_>>(), ["claude:ana"]);
        // A aba presa na Bia segue a ordem, já na Ana, e diz quem a mudou; a outra não muda.
        let (_, reg) = quente::registro_da_pasta(&presa.pasta).unwrap();
        assert_eq!((reg.escolha.as_str(), reg.escolha_por.as_str()), (SEGUIR_ORDEM, POR));
        assert_eq!(acesso(&presa.pasta), "G", "a rodada de espalhar a leva para a primeira da ordem");
        assert!(le(&presa.pasta)["claudeAiOauth"]["refreshToken"].is_null(), "só o acesso, como sempre");
        assert_eq!(quente::registro_da_pasta(&livre.pasta).unwrap().1.escolha, SEGUIR_ORDEM);
        assert_eq!(acesso(&livre.pasta), "G");
        // A conversa hibernada na Bia volta pela ordem; as outras, como estavam.
        assert_eq!(contas_hibernadas(), ["claude:ordem", "claude:ana", "claude:ordem"]);
        assert!(r["feito"].as_str().unwrap().contains("IA·2"), "{r}");
        // A Bia volta (o login dela numa pasta nova): volta como conta nova, com o Fable desligado.
        c.fixa("k-9", Some(("F", "rF")), Some(("bia", "bia@y.com", "u-2")));
        let bia = contas::achar(&contas::listar(false), "claude:bia").cloned().expect("a Bia de volta");
        assert!(bia.fable_off && !bia.off, "{:?}", contas::desligadas(true));
    });
}

#[test]
fn o_login_global_sai_como_no_logout_e_o_resto_dele_fica() {
    nos_dois("excluir-global", |c| {
        perfis(&[("G", "u-1", "ana@x.com"), ("F", "u-2", "bia@y.com")]);
        let mcp = json!({ "servidor|abc": { "accessToken": "m" } });
        global_com(c, &json!({ "claudeAiOauth": { "accessToken": "G", "refreshToken": "rG", "expiresAt": u64::MAX / 2 }, "mcpOAuth": mcp }));
        let bia = c.fixa("k-2", Some(("F", "rF")), Some(("bia", "bia@y.com", "u-2")));
        assert_eq!(contas::listar(true).len(), 2);

        excluir("claude:ana", false).unwrap();
        // Só a chave do login sai; os servidores MCP seguem com o login deles.
        match credencial::global() {
            Lido::Ok(v) => assert_eq!(v, json!({ "mcpOAuth": mcp }), "{v}"),
            outro => panic!("o resto do armazém global sumiu: {outro:?}"),
        }
        // E sem a chave não sobra conta nenhuma ali (nem uma "global" com aviso).
        assert_eq!(chaves(), ["claude:bia"]);
        assert!(contas::listar(false)[0].warning.is_none());
        assert!(bia.exists(), "a outra conta fica");
    });
}

#[test]
fn o_global_so_com_o_login_sai_inteiro() {
    let c = casa("excluir-global-inteiro");
    duas_contas(&c);
    excluir("claude:ana", false).unwrap();
    assert!(matches!(credencial::global(), Lido::Ausente));
    assert_eq!(chaves(), ["claude:bia"]);
}

#[test]
fn a_ultima_conta_do_claude_so_sai_com_o_aviso() {
    let c = casa("excluir-ultima");
    perfis(&[("G", "u-1", "ana@x.com")]);
    c.global("G", "rG");
    c.codex(&c.raiz.join(".codex"), "ana@x.com", "acct-1");
    let shell = Filho::novo(&[]);
    let aba = quente::preparar("T", shell.pid(), None, None, "teste").unwrap();

    let p = plano("claude:ana").unwrap();
    assert!(p.ultima && p.destino.is_none());
    let (titulo, texto, _) = p.pergunta();
    assert!(titulo.contains("a última conta do Claude"), "{titulo}");
    assert!(texto.contains("É a última conta do Claude no Keep"), "{texto}");

    let e = excluir("claude:ana", false).unwrap_err();
    assert_eq!(e.motivo, "ultima-conta");
    assert!(matches!(credencial::global(), Lido::Ok(_)), "recusada, nada sai");
    assert_eq!(chaves(), ["claude:ana", "gpt:principal"]);

    let r = excluir("claude:ana", true).unwrap();
    assert_eq!(chaves(), ["gpt:principal"], "o GPT fica");
    // Sem outra conta do Claude, nem o acesso dela fica no armazém da aba.
    assert_eq!(r["abas"]["semAcesso"], json!([aba.chave]), "{r}");
    assert!(matches!(credencial::fixa(&aba.pasta), Lido::Ausente));
    assert!(aba.pasta.exists(), "o armazém da aba fica, à espera de uma conta");
}

#[test]
fn o_gpt_sai_so_com_o_auth_json_e_as_conversas_ficam() {
    let c = casa("excluir-gpt");
    c.codex(&c.raiz.join(".codex"), "ana@x.com", "acct-1");
    let sessoes = c.raiz.join(".codex/sessions/2026/12");
    std::fs::create_dir_all(&sessoes).unwrap();
    std::fs::write(sessoes.join("rollout.jsonl"), "{}\n").unwrap();
    let outra = c.raiz.join(".codex-contas/outra");
    c.codex(&outra, "carla@z.com", "acct-2");
    std::os::unix::fs::symlink(c.raiz.join(".codex/sessions"), outra.join("sessions")).unwrap();
    std::fs::write(outra.join("history.jsonl"), "{}\n").unwrap();
    c.ordem(&["gpt:outra", "gpt:principal"]);
    hibernadas_com(&[("T", 1, "gpt:outra"), ("T", 2, "gpt:principal")]);

    let r = excluir("gpt:outra", false).unwrap();
    assert_eq!(r["apagados"], json!(["o login da conta em ~/.codex-contas/outra"]), "{r}");
    assert!(!outra.join("auth.json").exists());
    assert!(sessoes.join("rollout.jsonl").is_file(), "as conversas ficam");
    assert!(outra.join("history.jsonl").is_file(), "e o resto da pasta");
    assert!(c.raiz.join(".codex/auth.json").is_file(), "o login da outra conta também");
    assert_eq!(chaves(), ["gpt:principal"]);
    assert_eq!(contas::ler_ordem(), ["gpt:principal"]);
    assert_eq!(contas_hibernadas(), ["gpt:principal", "gpt:principal"], "a hibernada volta na outra conta do GPT");
}

/// A outra conta do GPT desligada no rodapé não recebe as abas da excluída (05/12/2026: "mesmo com a IA3 desligada
/// ela estava sendo usada").
#[test]
fn a_conta_desligada_nao_recebe_as_abas_da_excluida() {
    let c = casa("excluir-gpt-desligada");
    c.codex(&c.raiz.join(".codex"), "ana@x.com", "acct-1");
    c.codex(&c.raiz.join(".codex-contas/outra"), "carla@z.com", "acct-2");
    c.ordem(&["gpt:outra", "gpt:principal"]);
    contas::desligar("gpt:principal", true, false).unwrap();
    hibernadas_com(&[("T", 1, "gpt:outra")]);
    let r = excluir("gpt:outra", false).unwrap();
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(contas_hibernadas(), ["gpt:outra"], "a hibernada não vai para a desligada; ao voltar, a recusa diz por quê");
}

#[test]
fn o_slot_do_cofre_sai_junto() {
    let c = casa("excluir-slot");
    duas_contas(&c);
    c.slot("bia", "u-2", "bia@y.com", "S2");
    let slot = crate::caminhos::contas().join("bia.json");
    assert_eq!(contas::achar(&contas::listar(false), "claude:bia").unwrap().armazens.len(), 2);
    excluir("claude:bia", false).unwrap();
    assert!(!slot.exists());
    assert_eq!(chaves(), ["claude:ana"]);
}

#[test]
fn seco_so_diz_o_que_faria() {
    let c = casa("excluir-seco");
    let bia = duas_contas(&c);
    let p = plano("claude:bia").unwrap();
    let j = p.json();
    assert_eq!((j["conta"].as_str(), j["rotulo"].as_str(), j["ultima"].as_bool()), (Some("claude:bia"), Some("IA·2"), Some(false)));
    assert_eq!(j["destino"], "claude:ana");
    assert_eq!(j["apaga"], json!(["a pasta de login próprio da conta no Keep"]));
    let titulo = j["pergunta"]["titulo"].as_str().unwrap();
    assert_eq!(titulo, "Excluir a conta IA·2 do Claude (bia@y.com)?");
    assert_eq!(j["pergunta"]["acao"], "Excluir Conta");
    let detalhe = j["pergunta"]["detalhe"].as_str().unwrap();
    assert!(detalhe.split_once("\n\n").is_some_and(|(o_que, _)| o_que.contains("apaga o login")), "{detalhe}");
    assert!(bia.exists() && matches!(credencial::fixa(&bia), Lido::Ok(_)), "nada saiu");
    assert_eq!(chaves(), ["claude:ana", "claude:bia"]);
}

#[test]
fn a_conta_que_nao_existe_e_a_do_claude_com_o_kit_sao_recusadas() {
    let c = casa("excluir-recusas");
    duas_contas(&c);
    assert_eq!(excluir("claude:ninguem", true).unwrap_err().motivo, "sem-conta");
    // SAFETY: a casa (e a trava) está de pé.
    unsafe { std::env::set_var("KEEP_IA_GERENTE_EXTERNO", "1") };
    assert_eq!(excluir("claude:bia", true).unwrap_err().motivo, "gerente-externo");
    unsafe { std::env::set_var("KEEP_IA_GERENTE_EXTERNO", "0") };
    assert_eq!(chaves(), ["claude:ana", "claude:bia"]);
}

#[test]
fn uma_pasta_fora_de_fixas_nunca_e_apagada() {
    let c = casa("excluir-fora");
    let fora = c.raiz.join("documentos");
    std::fs::create_dir_all(&fora).unwrap();
    std::fs::write(fora.join("tese.txt"), "x").unwrap();
    assert!(apaga_fixa(&fora).is_err());
    assert!(fora.join("tese.txt").is_file());
    // Nem por um link dentro de fixas/.
    let link = crate::caminhos::fixas().join("k-link");
    std::os::unix::fs::symlink(&fora, &link).unwrap();
    assert!(apaga_fixa(&link).is_err());
    assert!(fora.join("tese.txt").is_file());
}
