import Foundation
// The model test of AIUsage.swift (what the app holds of the core's usage
// answer), AIChoice.swift (which account each tab is on, and the menu that
// changes it) and Daemon/KeepCLI.swift (asking the `keep` inside the app),
// run by tools/usage-test.sh. Foundation only: no app, no real login, no
// real kit, no network beyond a stand-in on this machine.

// The two app types KeepCLI.swift reaches for, stubbed.
enum Trace { static func log(_ kind: String, _ detail: @autoclosure () -> String) {} }
enum Daemon { static var socketPath: String { "/tmp/sock-de-teste-uso" } }

var falhas = 0
var casos = 0
func confere(_ ok: Bool, _ nome: String, _ detalhe: @autoclosure () -> String = "") {
    casos += 1
    if ok { print("ok   \(nome)") } else { falhas += 1; print("FALHA \(nome) \(detalhe())") }
}

/// O que, no ambiente entregue a um `keep`, sai da casa falsa `casa`: nil
/// quando nada sai. A casa e a pasta de estado são as dela; o Chaveiro é um
/// de mentira; cada serviço tem endereço, e todos nesta máquina.
func furoNoIsolamento(_ e: [String: String], casa: String) -> String? {
    if e["KEEP_IA_HOME"] != casa { return "KEEP_IA_HOME=\(e["KEEP_IA_HOME"] ?? "nada")" }
    guard let estado = e["KEEP_IA_ESTADO"], estado.hasPrefix(casa + "/") else {
        return "KEEP_IA_ESTADO=\(e["KEEP_IA_ESTADO"] ?? "nada")"
    }
    guard let seguranca = e["KEEP_IA_SECURITY"], !seguranca.isEmpty, !seguranca.hasPrefix("/usr/bin/") else {
        return "KEEP_IA_SECURITY=\(e["KEEP_IA_SECURITY"] ?? "nada") (o Chaveiro de verdade)"
    }
    let servicos = [["KEEP_IA_PERFIL_URL", "CLAUDE_KIT_PERFIL_URL"], ["KEEP_IA_CLAUDE_URL", "KEEP_AI_USAGE_CLAUDE_URL"],
                    ["KEEP_IA_CODEX_URL", "KEEP_AI_USAGE_CODEX_URL"], ["KEEP_IA_OPENROUTER_URL"],
                    ["KEEP_IA_OPENROUTER_AUTH_URL"], ["KEEP_IA_TOKEN_URL"], ["KEEP_IA_PTAX_URL"]]
    for nomes in servicos {
        let valores = nomes.compactMap { e[$0] }
        if valores.isEmpty || !valores.allSatisfy({ $0.hasPrefix("http://127.0.0.1") }) {
            return "\(nomes[0])=\(valores.joined(separator: ",")) (um serviço de verdade)"
        }
    }
    return nil
}

// Runs as an app that reads a made-up home (tools/usage-test.sh): everything
// handed to a `keep` here is pointed at it. Refused outright otherwise.
let ambiente = ProcessInfo.processInfo.environment
guard let casaFalsa = KeepCLI.madeUpHome(ambiente), casaFalsa != NSHomeDirectory() else {
    print("FALHA recuso rodar: KEEP_AI_USAGE_HOME tem de ser uma casa falsa")
    exit(2)
}
let fm = FileManager.default
let casa = URL(fileURLWithPath: casaFalsa)
// Each run from an empty home: the sabotage runs this again on the same one.
for resto in (try? fm.contentsOfDirectory(at: casa, includingPropertiesForKeys: nil)) ?? [] {
    try? fm.removeItem(at: resto)
}

// --- a resposta do núcleo, como o `keep ia uso --json` a imprime
let respostaDoNucleo = """
{"ok":true,"versao":1,"medidoEm":1791084861.4,"gerenteExterno":true,
 "ordem":["claude:reserva","gpt:principal","claude:principal"],
 "linhas":[
  {"account":{"engine":"claude","key":"aaaa1111-uuid","alias":"reserva","aliases":["reserva"],
              "email":"ds@x.com","plan":"Max 20x","isActive":true,"isPreferred":true,"warning":null,
              "orderKey":"claude:reserva","hasToken":true,"roda":true,"weeklyCap":80.0,
              "armazens":[{"tipo":"cofre","arquivo":"/x"},{"tipo":"global"}]},
   "reading":{"windows":[{"label":"5h","title":"Sessão (5h)","percent":82.0,"resetsAt":1791086400.0},
                         {"label":"Fable","title":"Semanal — Fable","percent":0.0,"resetsAt":null}],
              "limitReached":false},
   "measuredAt":1791084861.45,"problem":null},
  {"account":{"engine":"codex","key":"acct","alias":"principal","aliases":["principal"],"email":null,
              "plan":"Pro","isActive":true,"isPreferred":false,"warning":null,"orderKey":"gpt:principal",
              "hasToken":true,"roda":true,"armazens":[],"off":true},
   "reading":null,"measuredAt":null,"problem":"consultas demais (HTTP 429); tenta de novo hoje às 01:50",
   "desligada":true},
  {"account":{"engine":"claude","key":"bbbb2222","alias":"principal","aliases":["principal","assinaturas"],
              "email":"a@y.com","plan":null,"isActive":false,"isPreferred":false,
              "warning":"login recusado: entre de novo com /login","orderKey":"claude:principal",
              "hasToken":false,"roda":false,"armazens":[]},
   "reading":{"windows":[{"label":"7d","title":"Semanal (7 dias)","percent":100,"resetsAt":1791194400}],
              "limitReached":true},
   "measuredAt":1791084000,"problem":null}]}
""".data(using: .utf8)!
let resposta = UsageAnswer.decode(respostaDoNucleo)
confere(resposta?.linhas.count == 3, "núcleo: três linhas lidas", "\(String(describing: resposta))")
confere(resposta?.linhas.map(\.account.order) == ["claude:reserva", "gpt:principal", "claude:principal"],
        "núcleo: na ordem em que ele as deu")
confere(resposta?.ordem == ["claude:reserva", "gpt:principal", "claude:principal"] && resposta?.gerenteExterno == true,
        "núcleo: a ordem e o gerente externo")
let primeira = resposta?.linhas.first
confere(primeira?.reading?.windows.first?.resetsAt == Date(timeIntervalSince1970: 1791086400),
        "núcleo: datas em segundos desde 1970", "\(String(describing: primeira?.reading?.windows.first?.resetsAt?.timeIntervalSince1970))")
confere(primeira?.measuredAt == Date(timeIntervalSince1970: 1791084861.45), "núcleo: medido em, em segundos desde 1970")
confere(primeira?.reading?.windows.last?.resetsAt == nil && primeira?.reading?.windows.last?.percent == 0,
        "núcleo: janela a 0% e sem reinício")
confere(primeira?.account.hasToken == true && primeira?.account.isActive == true && primeira?.account.plan == "Max 20x",
        "núcleo: o resumo da conta, sem os campos que o app não usa")
confere(primeira?.account.weeklyCap == 80 && resposta?.linhas[1].account.weeklyCap == nil,
        "núcleo: o teto da semanal, e nenhum na conta sem ele")
confere(primeira?.isAvailable == true, "núcleo: a sessão a 82% não passa pelo teto da semanal")
let segunda = resposta?.linhas[1]
confere(segunda?.reading == nil && segunda?.problem?.hasPrefix("consultas demais") == true && segunda?.account.email == nil,
        "núcleo: sem leitura, com o problema dito")
confere(segunda?.desligada == true && primeira?.desligada == nil,
        "núcleo: a conta desligada por inteiro, como ele a diz (e um núcleo antigo, sem a palavra)")
let terceira = resposta?.linhas[2]
confere(terceira?.account.keys == ["claude:principal", "claude:assinaturas"] && terceira?.isAvailable == false,
        "núcleo: apelidos viram chaves; aviso e limite tiram da fila")
confere(UsageAnswer.decode("{\"ok\":true}".data(using: .utf8)!) == nil, "núcleo: resposta sem linhas não é uma resposta")
confere(UsageAnswer.decode("lixo".data(using: .utf8)!) == nil, "núcleo: lixo não é uma resposta")
// O rodapé guarda as linhas como sempre guardou: o script de prioridade do
// kit lê `measuredAt` em segundos desde 2001.
if let linhas = resposta?.linhas, let guardado = try? JSONEncoder().encode(linhas),
   let lido = try? JSONSerialization.jsonObject(with: guardado) as? [[String: Any]] {
    let medido = lido.first?["measuredAt"] as? Double
    confere(medido == Date(timeIntervalSince1970: 1791084861.45).timeIntervalSinceReferenceDate,
            "guardado: no formato do Foundation, que o kit lê", "\(String(describing: medido))")
    confere((try? JSONDecoder().decode([AccountUsage].self, from: guardado)) == linhas, "guardado: volta igual")
} else { confere(false, "guardado: codifica") }

// --- o crédito do Jev, como o núcleo o escreve
let respostaDoJev = """
{"ok":true,"versao":1,"medidoEm":1791084861.5,
 "jev":{"credit":{"total":10,"used":0.0246,"keyLimit":5,"keyUsed":0.0042,"usedToday":0.0018,"usedThisMonth":0.0042},
        "measuredAt":1791084861.45,"problem":null}}
""".data(using: .utf8)!
let jev = JevAnswer.decode(respostaDoJev)?.jev
confere(jev?.credit?.total == 10 && jev?.credit?.keyLimit == 5 && jev?.credit?.usedToday == 0.0018,
        "jev: o crédito lido como o núcleo o escreve", "\(String(describing: jev))")
confere(jev?.measuredAt == Date(timeIntervalSince1970: 1791084861.45), "jev: medido em, em segundos desde 1970")
confere(abs((jev?.credit?.accountLeft ?? 0) - 9.9754) < 1e-9 && abs((jev?.credit?.keyLeft ?? 0) - 4.9958) < 1e-9,
        "jev: o saldo da conta e o da chave")
confere(abs((jev?.credit?.available ?? 0) - 4.9958) < 1e-9, "jev: o que ainda pode gastar é o menor dos dois")
confere(abs((jev?.credit?.keepPercent ?? 0) - 0.084) < 1e-9,
        "jev: com teto, a barra do Keep é o gasto da chave sobre o teto", "\(String(describing: jev?.credit?.keepPercent))")
// O pedido de 05/12/2026: a conta gastou US$ 3 (outras chaves, outros programas); a chave do Keep, 1 centavo.
let chaveSemTeto = JevCredit(total: 10, used: 3, keyLimit: nil, keyUsed: 0.0109, usedToday: nil, usedThisMonth: nil)
confere(chaveSemTeto.keyPercent == nil && abs(chaveSemTeto.available - 7) < 1e-9,
        "jev: chave sem teto gasta do crédito todo")
let contadores = chaveSemTeto.counters
confere(contadores.map(\.label) == ["gasto", "saldo"] && contadores.map(\.says) == ["gastou", "restam"]
        && contadores.map(\.bar) == [true, false],
        "jev: o gasto do Keep com barra, e o saldo da conta sem barra", "\(contadores.map(\.label))")
confere(abs(contadores[0].figure - 0.0109) < 1e-9 && abs(contadores[0].spent - 0.109) < 1e-9,
        "jev: o gasto é só o da chave do Keep, sobre o crédito comprado, nunca o da conta (US$ 3)",
        "\(contadores[0].figure) \(contadores[0].spent)")
confere(contadores[0].help == "Gasto do Jev no Keep desta máquina: US$ 0,01, 0,1% dos US$ 10,00 de crédito comprado; "
        + "a chave do Keep não tem teto", "jev: a dica do gasto diz de quem é e sobre o quê", contadores[0].help)
confere(abs(contadores[1].figure - 7) < 1e-9 && abs(contadores[1].spent - 30) < 1e-9,
        "jev: o saldo é o que resta da conta, e a cor segue o que a conta já gastou", "\(contadores[1].figure)")
confere(!contadores.contains { $0.help.contains("US$ 3,00") }, "jev: o gasto da conta não aparece em contador nenhum",
        contadores.map(\.help).joined(separator: " | "))
let comTeto = jev?.credit?.counters ?? []
confere(comTeto.map(\.label) == ["gasto", "saldo"] && abs((comTeto.first?.figure ?? 0) - 0.0042) < 1e-9
        && comTeto.first?.help == "Gasto do Jev no Keep desta máquina: < US$ 0,01 do teto de US$ 5,00 da chave do Keep; "
            + "restam US$ 5,00",
        "jev: com teto na chave, o gasto do Keep sobre o teto, e o que resta dele na dica",
        comTeto.first?.help ?? "")
confere(JevCredit(total: 10, used: 3, keyLimit: nil, keyUsed: nil, usedToday: nil, usedThisMonth: nil).counters.map(\.label)
        == ["saldo"], "jev: sem a leitura da chave, nenhum gasto inventado: só o saldo")
confere(JevCredit(total: 0, used: 0, keyLimit: nil, keyUsed: 0, usedToday: nil, usedThisMonth: nil).keepPercent == 0,
        "jev: sem crédito comprado e sem gasto, a barra fica vazia")
let semTeto = JevCredit(total: 10, used: 12, keyLimit: nil, keyUsed: 15, usedToday: nil, usedThisMonth: nil)
confere(semTeto.available == 0 && semTeto.keyPercent == nil && semTeto.accountPercent == 100 && semTeto.keepPercent == 100,
        "jev: gasto além do comprado não dá saldo negativo nem barra além do fim")
confere(UsageText.share(0.4) == "0,4%" && UsageText.share(0.01) == "menos de 0,1%" && UsageText.share(0) == "0,0%",
        "jev: a fração do crédito com uma casa", UsageText.share(0.01))
confere(UsageText.dollars(9.9754) == "US$ 9,98" && UsageText.dollars(0) == "US$ 0,00"
        && UsageText.dollars(0.004) == "< US$ 0,01" && UsageText.dollars(-1) == "US$ 0,00"
        && UsageText.dollars(1500.5) == "US$ 1500,50",
        "jev: dólar com vírgula, duas casas, e o que arredonda a nada dito como tal",
        "\(UsageText.dollars(9.9754)) \(UsageText.dollars(0.004))")
let comPendente = JevAnswer.decode("""
{"versao":1,"ok":true,"jev":{"credit":{"total":10,"used":0.0313,"keyLimit":null,"keyUsed":0.0109,"usedToday":null,
"usedThisMonth":null},"measuredAt":1791084861.45,"problem":null,"pending":0.0002}}
""".data(using: .utf8)!)?.jev
confere(comPendente?.pending == 0.0002, "jev: o que o OpenRouter ainda não contou chega ao app",
        "\(String(describing: comPendente))")
confere(jev?.pending == nil, "jev: sem pendente, nada")
confere(JevAnswer.decode("{\"ok\":true,\"jev\":null}".data(using: .utf8)!)?.jev == nil
        && JevAnswer.decode("{\"ok\":true,\"jev\":null}".data(using: .utf8)!) != nil,
        "jev: sem chave é uma resposta, com jev nulo")
confere(JevAnswer.decode("lixo".data(using: .utf8)!) == nil, "jev: lixo não é uma resposta")

// --- em reais, pela PTAX do dia com spread e IOF (pedido de 27/11/2026)
let comCambio = JevAnswer.decode("""
{"ok":true,"jev":{"credit":{"total":20,"used":3.39,"keyLimit":null,"keyUsed":null,"usedToday":null,"usedThisMonth":null},
"measuredAt":1791084861.45,"problem":null,"cambio":{"data":"2026-11-26","ptax":5.0,"spread":0.02,"iof":0.035,
"fator":5.2785}}}
""".data(using: .utf8)!)?.jev
let cambio = comCambio?.cambio
confere(cambio?.data == "2026-11-26" && cambio?.fator == 5.2785, "reais: o câmbio lido como o núcleo o escreve",
        "\(String(describing: cambio))")
confere(UsageText.money(16.61, cambio) == "R$ 87,68", "reais: US$ 16,61 × 5,2785", UsageText.money(16.61, cambio))
confere(UsageText.money(1000, cambio) == "R$ 5.278,50" && UsageText.money(250_000, cambio) == "R$ 1.319.625,00",
        "reais: milhar com ponto, sempre duas casas", "\(UsageText.money(1000, cambio)) \(UsageText.money(250_000, cambio))")
confere(UsageText.money(0, cambio) == "R$ 0,00" && UsageText.money(0.001, cambio) == "< R$ 0,01"
        && UsageText.money(-3, cambio) == "R$ 0,00" && UsageText.money(0.1, cambio) == "R$ 0,53",
        "reais: zero, o que arredonda a nada e o negativo", UsageText.money(0.1, cambio))
confere(UsageText.money(16.61, nil) == "US$ 16,61", "reais: sem PTAX ainda, em dólares")
confere(cambio?.help == "PTAX de venda de 26/11/2026: R$ 5,0000 · spread 2% · IOF 3,5% · R$ 5,2785 por dólar",
        "reais: a dica diz a data, a PTAX, o spread, o IOF e o dólar em reais", cambio?.help ?? "")
let emReais = comCambio?.credit?.counters(in: cambio) ?? []
confere(emReais.first?.help == "Saldo da conta no OpenRouter, de onde gastam o Keep e as outras chaves da conta: "
        + "restam R$ 87,68 de R$ 105,57 comprados", "reais: a dica dos contadores em reais", emReais.first?.help ?? "")
confere(JevAnswer.decode(respostaDoJev)?.jev?.cambio == nil, "reais: resposta sem câmbio, nenhum")
if let jev, let guardado = try? JSONEncoder().encode(jev) {
    confere((try? JSONDecoder().decode(JevLine.self, from: guardado)) == jev, "jev: guardado volta igual")
} else { confere(false, "jev: codifica") }

// --- a assinatura dos arquivos (o vigia de 2 s)
let cofre = casa.appendingPathComponent(".claude/contas")
try! fm.createDirectory(at: cofre.appendingPathComponent("fixas"), withIntermediateDirectories: true)
let assinatura0 = AIAccounts.signature(home: casa)
confere(assinatura0 == AIAccounts.signature(home: casa), "assinatura: igual quando nada muda")
func muda(_ nome: String, _ faz: () -> Void) {
    let antes = AIAccounts.signature(home: casa)
    Thread.sleep(forTimeInterval: 0.01)
    faz()
    confere(AIAccounts.signature(home: casa) != antes, "assinatura: muda com \(nome)")
}
muda("a .ordem") { try! "gpt:principal\n".write(to: cofre.appendingPathComponent(".ordem"), atomically: true, encoding: .utf8) }
muda("um slot do cofre do kit") { try! "{}".write(to: cofre.appendingPathComponent("reserva.json"), atomically: true, encoding: .utf8) }
muda("uma pasta de login do Keep nova") { try! fm.createDirectory(at: cofre.appendingPathComponent("fixas/k-0001"), withIntermediateDirectories: true) }
muda("o keep.json dela") { try! "{}".write(to: cofre.appendingPathComponent("fixas/k-0001/keep.json"), atomically: true, encoding: .utf8) }
muda("o conta.json de uma pasta do kit") {
    try! fm.createDirectory(at: cofre.appendingPathComponent("fixas/aaaa1111"), withIntermediateDirectories: true)
    try! "{}".write(to: cofre.appendingPathComponent("fixas/aaaa1111/conta.json"), atomically: true, encoding: .utf8)
}
muda("o login do Codex") {
    try! fm.createDirectory(at: casa.appendingPathComponent(".codex"), withIntermediateDirectories: true)
    try! "{}".write(to: casa.appendingPathComponent(".codex/auth.json"), atomically: true, encoding: .utf8)
}
muda("a leitura do Jev, gravada pelo núcleo") {
    try! fm.createDirectory(at: casa.appendingPathComponent(".keep-ia-estado"), withIntermediateDirectories: true)
    try! "{}".write(to: casa.appendingPathComponent(".keep-ia-estado/jev.json"), atomically: true, encoding: .utf8)
}
muda("uma decisão do Jev, no livro de chamadas da skill") {
    try! fm.createDirectory(at: casa.appendingPathComponent(".claude/jev"), withIntermediateDirectories: true)
    try! "{}\n".write(to: casa.appendingPathComponent(".claude/jev/chamadas.jsonl"), atomically: false, encoding: .utf8)
}
do {
    let antes = AIAccounts.signature(home: casa)
    Thread.sleep(forTimeInterval: 0.01)
    let livro = try! FileHandle(forWritingTo: casa.appendingPathComponent(".claude/jev/chamadas.jsonl"))
    livro.seekToEndOfFile()
    livro.write("{\"quando\":1}\n".data(using: .utf8)!)
    try! livro.close()
    let depois = AIAccounts.signature(home: casa)
    let soJev = { (partes: [String]) in partes.filter { !$0.hasPrefix("jev ") } }
    confere(depois != antes && soJev(depois) == soJev(antes),
            "assinatura: uma linha a mais no livro muda só a parte do Jev", "\(antes) \(depois)")
}
// A chavinha mudada num terminal aparece: a skill do Keep que `keep ia automacao keep desligar` tira, em cada IA.
for ia in [".claude", ".codex"] {
    let skill = casa.appendingPathComponent(ia + "/skills/keep")
    muda("a skill do Keep gravada em \(ia)") {
        try! fm.createDirectory(at: skill, withIntermediateDirectories: true)
        try! "---\nname: keep\n---\n".write(to: skill.appendingPathComponent("SKILL.md"), atomically: true, encoding: .utf8)
    }
    muda("e tirada de \(ia)") { try! fm.removeItem(at: skill) }
}
muda("uma conta GPT nova") {
    try! fm.createDirectory(at: casa.appendingPathComponent(".codex-contas/nova"), withIntermediateDirectories: true)
    try! "{}".write(to: casa.appendingPathComponent(".codex-contas/nova/auth.json"), atomically: true, encoding: .utf8)
}
let antesDoOculto = AIAccounts.signature(home: casa)
try! "{}".write(to: cofre.appendingPathComponent(".oculto.json"), atomically: true, encoding: .utf8)
try! fm.createDirectory(at: cofre.appendingPathComponent("fixas/.tmp"), withIntermediateDirectories: true)
confere(AIAccounts.signature(home: casa) == antesDoOculto, "assinatura: arquivo e pasta ocultos não contam")

// --- texto
let t0 = Date(timeIntervalSince1970: 1_790_000_000)
confere(UsageText.until(t0.addingTimeInterval(41 * 60), now: t0) == "41min", "falta 41min")
confere(UsageText.until(t0.addingTimeInterval(4 * 3600 + 10 * 60), now: t0) == "4h10", "falta 4h10")
confere(UsageText.until(t0.addingTimeInterval(3 * 3600), now: t0) == "3h", "falta 3h")
confere(UsageText.until(t0.addingTimeInterval(37 * 3600 + 5), now: t0) == "1d13h", "falta 1d13h")
confere(UsageText.until(t0.addingTimeInterval(-5), now: t0) == "agora", "reset passado: agora")
confere(UsageText.until(nil, now: t0) == nil, "sem reset: nada")
confere(UsageText.percent(16.6) == "17%" && UsageText.percent(-3) == "0%", "percentual arredondado e sem negativo")
confere(UsageText.level(74.9) == .normal && UsageText.level(75) == .attention && UsageText.level(89.9) == .attention && UsageText.level(90) == .critical, "faixas 75/90")
var cal = Calendar(identifier: .gregorian); cal.timeZone = TimeZone(identifier: "America/Sao_Paulo")!
let meioDia = cal.date(from: DateComponents(year: 2026, month: 9, day: 26, hour: 12))!
confere(UsageText.moment(cal.date(byAdding: .hour, value: 3, to: meioDia)!, now: meioDia, calendar: cal) == "hoje às 15:00", "momento: hoje")
confere(UsageText.moment(cal.date(byAdding: .hour, value: 19, to: meioDia)!, now: meioDia, calendar: cal) == "amanhã às 07:00", "momento: amanhã")
confere(UsageText.moment(cal.date(byAdding: .day, value: 2, to: meioDia)!, now: meioDia, calendar: cal) == "em 28/09 às 12:00", "momento: data")
confere(UsageText.ago(t0.addingTimeInterval(-30), now: t0) == "agora" && UsageText.ago(t0.addingTimeInterval(-23 * 60), now: t0) == "há 23 min", "há quanto tempo")

// --- o aviso de troca de conta sem pedido, e o × que o dispensa (pedido de 04/12/2026)
do {
    let frase = "1 aba saiu da IA·2 para a IA·1 sem pedido seu: a fila de prioridade foi reordenada. Para desfazer: suba a IA·2."
    var aviso = FooterWarning()
    aviso.said("  \(frase)\n", until: 1_796_440_000.25)
    confere(aviso.shown == frase, "aviso: o que o núcleo diz, sem os brancos", "\(String(describing: aviso.shown))")
    aviso.dismiss()
    confere(aviso.shown == nil, "aviso: o × o tira")
    aviso.said(frase, until: 1_796_440_000.25)
    confere(aviso.shown == nil, "aviso: dispensado, a rodada seguinte do mesmo episódio não o traz de volta")
    // Depois de reabrir o app: só a marca guardada, e a rodada que o núcleo diz.
    var reaberto = FooterWarning()
    reaberto.dismissed = aviso.dismissed
    reaberto.said(frase, until: 1_796_440_000.25)
    confere(reaberto.shown == nil, "aviso: dispensado, segue fora depois de reabrir o app")
    confere(aviso.dismissed.map { !$0.contains("IA·") } == true, "aviso: o que se guarda é a marca do episódio, não a frase",
            "\(String(describing: aviso.dismissed))")
    // Outra troca (outra conta, outro motivo, ou a mesma frase num episódio novo): volta.
    aviso.said("1 aba saiu da IA·1 para a IA·3 sem pedido seu: a IA·1 passou do teto.", until: 1_796_443_000)
    confere(aviso.shown?.hasPrefix("1 aba saiu da IA·1") == true, "aviso: outra troca volta a aparecer")
    aviso.said(frase, until: 1_796_446_000)
    confere(aviso.shown == frase, "aviso: a mesma frase num episódio novo volta a aparecer")
    // Resolvido (o núcleo não diz nada) e de novo: volta.
    aviso.dismiss()
    aviso.said(nil, until: nil)
    confere(aviso.shown == nil, "aviso: o núcleo sem aviso, nada")
    aviso.said(frase, until: 1_796_450_000)
    confere(aviso.shown == frase, "aviso: um episódio depois de resolvido volta a aparecer")
    // Sem a marca (um núcleo de antes do app), a frase é o episódio: o × ainda vale, e outra frase volta.
    var antigo = FooterWarning()
    antigo.said(frase, until: nil)
    antigo.dismiss()
    antigo.said(frase, until: nil)
    confere(antigo.shown == nil, "aviso sem marca: o × vale para a mesma frase")
    antigo.said("outra frase", until: nil)
    confere(antigo.shown == "outra frase", "aviso sem marca: outra frase volta")
    var vazio = FooterWarning()
    vazio.said("  ", until: 1)
    vazio.dismiss()
    confere(vazio.shown == nil && vazio.dismissed == nil, "aviso: só brancos não é aviso, e não há o que dispensar")
}

// --- um interruptor do rodapé mostra o último clique até a palavra do núcleo ser lida (05/12/2026: o do Fable dizia
// "desligado" por segundos depois de ligado)
do {
    let t0 = Date(timeIntervalSince1970: 1_796_440_000)
    confere(SwitchHold.showsOff(nil, linesSay: true), "interruptor: ninguém mexendo, mostra o que as linhas dizem")
    confere(!SwitchHold.showsOff(SwitchHold.turned(nil, off: false), linesSay: true), "interruptor: o clique aparece na hora")
    // Desligar e religar logo: a resposta do primeiro não põe o primeiro clique de volta.
    var h: SwitchHold? = SwitchHold.turned(SwitchHold.turned(nil, off: true), off: false)
    h = SwitchHold.answered(h, ok: true, at: t0)
    confere(!SwitchHold.showsOff(h, linesSay: true), "interruptor: a resposta do primeiro clique não desfaz o segundo")
    h = SwitchHold.read(h, askedAt: t0.addingTimeInterval(0.1))
    confere(!SwitchHold.showsOff(h, linesSay: true), "interruptor: com um clique ainda sem resposta, a leitura não o solta")
    h = SwitchHold.answered(h, ok: true, at: t0.addingTimeInterval(2))
    confere(!SwitchHold.showsOff(h, linesSay: true), "interruptor: respondido, segue o clique até uma leitura nova")
    h = SwitchHold.read(h, askedAt: t0.addingTimeInterval(1.9))
    confere(h != nil, "interruptor: uma leitura pedida antes da resposta não o solta")
    h = SwitchHold.read(h, askedAt: t0.addingTimeInterval(2))
    confere(h == nil, "interruptor: a leitura pedida depois da resposta o solta")
    // Recusado: solta na hora, e as linhas dizem como está.
    let recusado = SwitchHold.answered(SwitchHold.turned(nil, off: false), ok: false, at: t0)
    confere(recusado == nil && SwitchHold.showsOff(recusado, linesSay: true), "interruptor: recusado, mostra o que as linhas dizem")
    confere(SwitchHold.answered(nil, ok: true, at: t0) == nil && SwitchHold.read(nil, askedAt: t0) == nil,
            "interruptor: resposta ou leitura sem clique não muda nada")
}

// --- disponibilidade
func linha(_ conta: AIAccountSummary, _ janelas: [(String, Double)] = [], limite: Bool = false, lida: Bool = true) -> AccountUsage {
    AccountUsage(account: conta,
                 reading: lida ? UsageReading(windows: janelas.map { UsageWindow(label: $0.0, title: $0.0, percent: $0.1, resetsAt: nil) }, limitReached: limite) : nil)
}
func conta(_ motor: AIEngine, _ apelido: String, ativa: Bool = false, aviso: String? = nil, apelidos: [String]? = nil, email: String? = nil) -> AIAccountSummary {
    AIAccountSummary(engine: motor, key: "\(motor.orderPrefix)-\(apelido)", alias: apelido, aliases: apelidos ?? [apelido],
                     email: email ?? "\(apelido)@x", plan: nil, isActive: ativa, isPreferred: false, warning: aviso)
}
confere(linha(conta(.claude, "a"), lida: false).isAvailable, "disponível: sem leitura")
confere(linha(conta(.claude, "a"), [("5h", 94.9), ("7d", 50), ("Fable", 100)]).isAvailable, "disponível: 5h/7d abaixo de 100 (janela por modelo não conta)")
confere(linha(conta(.claude, "a"), [("5h", 95)]).isAvailable, "disponível: 5h em 95% (perto do limite, ainda atende)")
confere(linha(conta(.claude, "a"), [("5h", 6), ("7d", 96)]).isAvailable, "disponível: 7d em 96%")
confere(linha(conta(.codex, "a"), [("7d", 99)]).isAvailable, "disponível: 7d em 99%")
confere(!linha(conta(.claude, "a"), [("5h", 100)]).isAvailable, "indisponível: 5h em 100%")
confere(!linha(conta(.claude, "a"), [("5h", 33), ("7d", 100)]).isAvailable, "indisponível: 7d em 100%")
confere(!linha(conta(.claude, "a"), [("5h", 10)], limite: true).isAvailable, "indisponível: limitReached")
confere(!linha(conta(.claude, "a", aviso: "login recusado"), lida: false).isAvailable, "indisponível: aviso da conta")
// O teto da semanal que a ordem dá à conta (`claude:x teto7d=80`): dele para
// cima ela fica para quem divide a conta, e o Keep não põe aba nela.
func comTeto(_ teto: Double?, _ janelas: [(String, Double)], recomeca: Date? = nil) -> AccountUsage {
    var c = conta(.claude, "ana", email: "ana@x")
    c.weeklyCap = teto
    return AccountUsage(account: c, reading: UsageReading(
        windows: janelas.map { UsageWindow(label: $0.0, title: $0.0, percent: $0.1, resetsAt: recomeca) }, limitReached: false))
}
confere(!comTeto(80, [("5h", 5), ("7d", 85)]).isAvailable, "indisponível: 7d acima do teto da ordem")
confere(!comTeto(80, [("7d", 80)]).isAvailable, "indisponível: 7d no teto")
confere(comTeto(80, [("7d", 79.9)]).isAvailable, "disponível: 7d abaixo do teto")
confere(comTeto(nil, [("7d", 85)]).isAvailable, "disponível: sem teto, 7d em 85%")
confere(comTeto(80, [("5h", 85), ("7d", 10)]).isAvailable, "disponível: o teto é só da semanal")
confere(comTeto(80, [("7d", 85)], recomeca: Date(timeIntervalSinceNow: -60)).isAvailable, "disponível: a semanal acima do teto já recomeçou")
confere(comTeto(80, [("7d", 85)], recomeca: Date(timeIntervalSinceNow: 3600)).isReserved, "reservada: a semanal acima do teto ainda não recomeçou")
confere(comTeto(80, [("7d", 85)]).reservedNote == "reservada: passou do teto de 80% da semana",
        "reservada: a nota diz o teto", String(describing: comTeto(80, [("7d", 85)]).reservedNote))
confere(comTeto(80, [("7d", 79)]).reservedNote == nil && comTeto(nil, [("7d", 99)]).reservedNote == nil, "reservada: só acima do teto")
// A geral desligada com o Fable ligado e medido: a conta é só do Fable, e a nota o diz (02/12/2026).
func desligada(fable: Bool?, _ janelas: [String]) -> AccountUsage {
    var c = conta(.claude, "ana", email: "ana@x")
    c.off = true
    c.fableOff = fable
    return AccountUsage(account: c, reading: UsageReading(
        windows: janelas.map { UsageWindow(label: $0, title: $0, percent: 0, resetsAt: nil) }, limitReached: false))
}
confere(desligada(fable: false, ["7d", "Fable"]).reservedNote == "só o Fable: os outros modelos não a usam; o consumo segue medido",
        "só o Fable: a geral desligada e o Fable ligado", String(describing: desligada(fable: false, ["7d", "Fable"]).reservedNote))
confere(desligada(fable: true, ["7d", "Fable"]).reservedNote == "desligada: nenhuma conversa a usa; o consumo segue medido",
        "desligada: as duas chavinhas desligadas")
confere(desligada(fable: nil, ["7d"]).reservedNote == "desligada: nenhuma conversa a usa; o consumo segue medido",
        "desligada: sem barra do Fable, a geral desligada é tudo")

// --- o menu da aba (AIChoices)
let cheia = linha(conta(.claude, "cheia", email: "c@x"), [("5h", 100), ("7d", 20)])
let gptP = linha(conta(.codex, "principal", ativa: true, email: "g@x"), [("7d", 3)])
let ativa = linha(conta(.claude, "principal", ativa: true, apelidos: ["principal", "assinaturas"], email: "p@x"), [("5h", 10), ("7d", 10)])
let morta = linha(conta(.claude, "reserva", aviso: "login recusado: entre de novo", email: "r@x"), lida: false)
confere(gptP.account.isUsed(by: "gpt:principal"), "ponto verde: Codex da aba selecionada")
confere(!ativa.account.isUsed(by: "gpt:principal"), "ponto verde: Claude ativo não marca aba Codex")
confere(AIChoices.followed(in: [cheia, gptP, ativa, morta])?.account.alias == "principal", "seguir a ordem: a 1ª Claude livre da lista")
confere(AIChoices.followed(in: [cheia, gptP, morta])?.account.alias == "cheia", "seguir a ordem: nenhuma Claude livre, a 1ª Claude")
confere(AIChoices.followed(in: [gptP]) == nil, "seguir a ordem: só GPT, nenhuma")
confere(!gptP.account.isUsed(by: "claude:ordem"), "ponto verde: ordem Claude não marca Codex")
confere(ativa.account.isUsed(by: "claude:assinaturas"), "ponto verde: apelidos da mesma conta")
confere(!ativa.account.isUsed(by: nil) && !gptP.account.isUsed(by: nil), "ponto verde: sem conta conhecida, sem indicação")
let fila = [cheia, gptP, ativa, morta]
let linhasClaude = AIChoices.rows(lines: fila, current: "claude:reserva", program: .claude)
confere(linhasClaude.map(\.kind) == [.follow, .separator, .account, .account, .account, .account], "menu: seguir, separador, uma linha por conta na ordem")
confere(linhasClaude.map(\.title) == [AIChoices.followTitle, "", "IA·1 · c@x — no limite", "IA·2 · g@x",
                                        "IA·3 · p@x", "IA·4 · r@x — login recusado: entre de novo"],
        "menu: títulos pela posição na lista, com 'no limite' ou o aviso", "\(linhasClaude.map(\.title))")
confere(linhasClaude.map(\.mark) == [.none, .none, .none, .none, .none, .on], "menu: ✓ na conta da aba", "\(linhasClaude.map(\.mark))")
confere(linhasClaude.allSatisfy { $0.kind == .separator || $0.enabled }, "menu: tudo habilitado para o Claude")
confere(linhasClaude.map(\.key) == [AIHelper.followOrder, nil, "claude:cheia", "gpt:principal", "claude:principal", "claude:reserva"],
        "menu: seguir a ordem pede claude:ordem, mesmo com a 1ª disponível no GPT (o núcleo resolve)", "\(linhasClaude.map(\.key))")
confere(linhasClaude.first?.help == "Agora: IA·3", "menu: ajuda do seguir diz a 1ª Claude livre pela posição", "\(String(describing: linhasClaude.first?.help))")
confere(linhasClaude.map(\.label) == ["a ordem de prioridade", "", "IA·1", "IA·2", "IA·3", "IA·4"],
        "menu: cada escolha é dita pela posição na lista", "\(linhasClaude.map(\.label))")
confere(!linhasClaude.contains { $0.title.contains("principal") || $0.title.contains("reserva") || $0.title.contains("Claude ·") },
        "menu: nenhum apelido nem nome de IA nos títulos")
let pelaAssinatura = AIChoices.rows(lines: fila, current: "claude:assinaturas", program: .claude)
confere(pelaAssinatura[4].mark == .on, "menu: ✓ por qualquer apelido da conta")
let seguindo = AIChoices.rows(lines: fila, current: AIHelper.followOrder, program: .claude)
confere(seguindo[0].mark == .on && seguindo[4].mark == .mixed && seguindo.filter { $0.mark == .mixed }.count == 1,
        "menu: ✓ em seguir e, sem a conta dita, traço na 1ª Claude livre", "\(seguindo.map(\.mark))")
// O login global numa conta no limite e outra livre: seguir a ordem é a livre (29/10/2026: a aba nova nascia na IA·2).
let livre = linha(conta(.claude, "reserva", email: "r@x"), [("5h", 1), ("7d", 15)])
let globalCheia = linha(conta(.claude, "principal", ativa: true, email: "p@x"), [("5h", 0), ("7d", 100)])
let filaGlobal = [livre, globalCheia, gptP]
let seguindoGlobal = AIChoices.rows(lines: filaGlobal, current: AIHelper.followOrder, program: .claude)
confere(seguindoGlobal[2].mark == .mixed && seguindoGlobal[3].mark == .none, "menu: o traço na livre, não no login global", "\(seguindoGlobal.map(\.mark))")
confere(AIChoices.tabLabel(command: "claude", account: "claude:ordem", running: nil, lines: filaGlobal) == "(IA·1)",
        "lateral: seguindo a ordem, a livre, não o login global")
let rodandoNoGPT = AIChoices.rows(lines: fila, current: AIHelper.followOrder, running: "gpt:principal", program: .codex)
confere(rodandoNoGPT[0].mark == .on && rodandoNoGPT[3].mark == .mixed && rodandoNoGPT.filter { $0.mark == .mixed }.count == 1,
        "menu: seguindo a ordem no GPT, o traço vai na conta em que roda", "\(rodandoNoGPT.map(\.mark))")
let rodandoNaOutra = AIChoices.rows(lines: fila, current: AIHelper.followOrder, running: "claude:assinaturas", program: .claude)
confere(rodandoNaOutra[4].mark == .mixed && rodandoNaOutra.filter { $0.mark == .mixed }.count == 1,
        "menu: a conta em que roda casa por qualquer apelido")
let rodandoSemLinha = AIChoices.rows(lines: fila, current: AIHelper.followOrder, running: "claude:sumida", program: .claude)
confere(rodandoSemLinha.filter { $0.mark == .mixed }.isEmpty,
        "menu: a conta em que roda, fora da fila, não põe o traço em outra")
let fixaComAtual = AIChoices.rows(lines: fila, current: "claude:reserva", running: "claude:principal", program: .claude)
confere(fixaComAtual[5].mark == .on && fixaComAtual.filter { $0.mark == .mixed }.isEmpty,
        "menu: aba fixa numa conta: ✓ nela, sem traço")
let outro = AIChoices.rows(lines: fila, current: nil, program: AIProgramKind(command: "sleep"))
confere(outro.first?.title == "Esta aba está rodando sleep" && outro.first?.kind == .note, "outro programa: a linha que diz o quê")
confere(outro.allSatisfy { !$0.enabled }, "outro programa: tudo desabilitado")
let concha = AIChoices.rows(lines: fila, current: nil, program: .shell)
confere(concha.allSatisfy { $0.kind == .separator || $0.enabled } && concha.allSatisfy { $0.mark == .none }, "concha: tudo habilitado, nada marcado")
confere(AIChoices.rows(lines: [], current: nil, program: .claude).map(\.kind) == [.follow], "sem contas: só seguir a ordem")
let perto = linha(conta(.claude, "reserva", email: "r@x"), [("5h", 6), ("7d", 96)])
confere(!AIChoices.title(perto, number: 1).contains("no limite"), "menu: conta perto do limite não diz 'no limite'", AIChoices.title(perto, number: 1))
let reservada = comTeto(80, [("5h", 3), ("7d", 85)])
confere(AIChoices.title(reservada, number: 3) == "IA·3 · ana@x — reservada: passou do teto de 80% da semana",
        "menu: a conta acima do teto diz que está reservada", AIChoices.title(reservada, number: 3))
let livreDepois = linha(conta(.claude, "bia", email: "bia@x"), [("5h", 3), ("7d", 20)])
confere(AIChoices.followed(in: [reservada, livreDepois])?.account.alias == "bia",
        "menu: seguir a ordem pula a conta acima do teto")
// A conta desligada no rodapé, como o núcleo a diz (05/12/2026: "mesmo com a IA3 desligada ela estava sendo usada"):
// o menu diz que está desligada e não a oferece, e seguir a ordem nunca aponta para ela.
func desligada(_ l: AccountUsage) -> AccountUsage {
    var conta = l.account
    conta.off = true
    conta.fableOff = true
    var nova = AccountUsage(account: conta, reading: l.reading, measuredAt: l.measuredAt, problem: l.problem)
    nova.desligada = true
    return nova
}
let comDesligadas = AIChoices.rows(lines: [desligada(ativa), cheia, desligada(gptP)], current: AIHelper.followOrder, program: .claude)
    .filter { $0.kind == .account }
confere(comDesligadas.map(\.enabled) == [false, true, false], "menu: a desligada não é oferecida; a no limite é",
        "\(comDesligadas.map(\.enabled))")
confere(comDesligadas.first?.title == "IA·1 · p@x — desligada: nenhuma conversa a usa; o consumo segue medido",
        "menu: a desligada diz que está", "\(String(describing: comDesligadas.first?.title))")
confere(AIChoices.followed(in: [desligada(ativa), cheia])?.account.alias == "cheia"
            && AIChoices.followed(in: [desligada(ativa)]) == nil,
        "seguir a ordem: nenhuma livre, a 1ª Claude ligada; só desligadas, nenhuma")
// A lateral: a aba de IA leva só o número da conta em que roda, "(IA·n)" (13/10/2026).
func rotulo(_ comando: String, _ conta: String?, _ rodando: String? = nil) -> String {
    AIChoices.tabLabel(command: comando, account: conta, running: rodando, lines: fila)
}
confere(rotulo("claude", "claude:reserva") == "(IA·4)", "lateral: aba presa numa conta, o número dela", rotulo("claude", "claude:reserva"))
confere(rotulo("claude", "claude:ordem") == "(IA·3)", "lateral: seguindo a ordem, sem a conta dita, a 1ª Claude livre", rotulo("claude", "claude:ordem"))
confere(rotulo("claude", "claude:ordem", "claude:assinaturas") == "(IA·3)", "lateral: a conta em que roda, por qualquer apelido")
confere(rotulo("codex", "gpt:principal") == "(IA·2)", "lateral: o Codex também, pelo número", rotulo("codex", "gpt:principal"))
confere(rotulo("2.1.296", "claude:reserva") == "(IA·4)", "lateral: o Claude chamado pela versão")
confere(rotulo("codex", "gpt:trabalho") == "", "lateral: conta fora da lista, nada")
confere(rotulo("zsh", nil) == "— zsh", "lateral: sem IA, o programa")
confere(!rotulo("claude", "claude:reserva").contains("claude"), "lateral: nunca o nome da IA")
// Trocada a quente e ainda sem resposta na conta nova: as duas, "(IA·de→para)" (13/10/2026).
func rotuloProvado(_ conta: String?, _ rodando: String?, _ provada: String?) -> String {
    AIChoices.tabLabel(command: "claude", account: conta, running: rodando, proven: provada, lines: fila)
}
confere(rotuloProvado("claude:reserva", "claude:reserva", "claude:assinaturas") == "(IA·3→4)",
        "lateral: trocada e ainda respondendo na antiga, as duas", rotuloProvado("claude:reserva", "claude:reserva", "claude:assinaturas"))
confere(rotuloProvado("claude:reserva", "claude:reserva", "claude:reserva") == "(IA·4)", "lateral: a resposta já veio da nova, só ela")
confere(rotuloProvado("claude:ordem", nil, "claude:principal") == "(IA·3)", "lateral: a prova por outro apelido da mesma conta, só ela")
confere(rotuloProvado("claude:reserva", "claude:reserva", "claude:sumida") == "(IA·4)", "lateral: prova de conta fora da lista, ignorada")
confere(rotuloProvado("claude:reserva", "claude:reserva", nil) == "(IA·4)", "lateral: sem prova, a conta em que roda")

// --- o programa da aba
confere(AIProgramKind(command: "-zsh") == .shell && AIProgramKind(command: "zsh") == .shell
        && AIProgramKind(command: "bash") == .shell && AIProgramKind(command: "fish") == .shell, "programa: conchas")
confere(AIProgramKind(command: "2.1.284") == .claude && AIProgramKind(command: "claude") == .claude, "programa: claude (e número de versão)")
confere(AIProgramKind(command: "codex") == .codex, "programa: codex")
confere(AIProgramKind(command: "") == .unknown && AIProgramKind(command: "").allowsChoice, "programa: vazio é desconhecido e liberado")
confere(AIProgramKind(command: "vim") == .other("vim") && !AIProgramKind(command: "vim").allowsChoice, "programa: outro programa trava o menu")
confere(AIProgramKind(command: "2.1") == .claude && AIProgramKind(command: "2.") == .other("2."), "programa: versão precisa de números dos dois lados")

// --- a IA de cada aba (keep ia abas)
let inicio: UInt64 = 1_791_000_000_123
func abas(exato: Bool = true, inicioMs: UInt64? = inicio, pid: UInt32 = 4242, versao: Int = 1, ok: Bool = true,
          ia: [[String: Any]]) -> Data {
    var keepd: [String: Any] = ["pid": pid]
    if let inicioMs { keepd["inicioMs"] = inicioMs }
    return try! JSONSerialization.data(withJSONObject: ["versao": versao, "ok": ok, "exato": exato, "keepd": keepd, "ia": ia])
}
let entradas: [[String: Any]] = [
    ["workspace": "w", "aba": 2, "agente": "claude", "conta": "claude:ordem", "atual": "claude:reserva", "vinculo": "exato", "pid": 10, "conversa": NSNull(), "provada": "claude:principal"],
    ["workspace": "w", "aba": 3, "agente": "codex", "conta": "gpt:trabalho", "atual": "gpt:trabalho", "vinculo": "provavel", "pid": 11],
    ["workspace": "w", "aba": 4, "agente": "claude", "conta": "claude:com espaço", "vinculo": "exato"],
    ["workspace": "w", "aba": 5, "agente": "codex", "conta": "claude:ordem", "atual": "gpt:principal", "vinculo": "exato"],
    ["workspace": "w", "aba": 6, "agente": "claude", "conta": "claude:reserva", "atual": "claude:ordem", "vinculo": "exato", "provada": "claude:ordem"],
]
func ms(_ d: Date = Date()) -> Double { d.timeIntervalSince1970 * 1000 }
MainActor.assumeIsolated {
    let loja = AITabAccounts()
    _ = loja.daemon(Date(timeIntervalSince1970: 1_791_000_000))
    confere(!loja.adopt(abas(ia: entradas), askedAt: ms(), daemonPid: nil, daemonStartedMs: nil),
            "abas: sem saber do daemon do app, nada é crido")
    confere(loja.adopt(abas(ia: entradas), askedAt: ms(), daemonPid: 4242, daemonStartedMs: inicio + 1),
            "abas: daemon novo, início dentro de 1 ms: lido")
    confere(loja.account(workspace: "w", tab: 2, program: .claude) == AIHelper.followOrder, "abas: a escolha da aba 2 (seguir a ordem)")
    confere(loja.running(workspace: "w", tab: 2, program: .claude) == "claude:reserva", "abas: a conta em que ela roda")
    confere(loja.confirmedAccount(workspace: "w", tab: 2, program: .claude) == "claude:reserva", "rodapé: marca a conta em que roda")
    confere(loja.account(workspace: "w", tab: 3, program: .codex) == "gpt:trabalho", "abas: Codex numa conta (vínculo provável também vale)")
    confere(loja.account(workspace: "w", tab: 4, program: .claude) == AIHelper.followOrder, "abas: chave inválida ignorada (fica o padrão)")
    confere(loja.account(workspace: "w", tab: 5, program: .codex) == AIHelper.followOrder
            && loja.running(workspace: "w", tab: 5, program: .codex) == "gpt:principal",
            "abas: Codex seguindo a ordem: a escolha é claude:ordem, roda no GPT")
    confere(loja.confirmedAccount(workspace: "w", tab: 5, program: .codex) == "gpt:principal", "rodapé: o Codex que segue a ordem marca o GPT")
    confere(loja.running(workspace: "w", tab: 6, program: .claude) == nil, "abas: 'atual' que não é conta é ignorado")
    confere(loja.proven(workspace: "w", tab: 2, program: .claude) == "claude:principal", "abas: a conta provada pela resposta")
    confere(loja.proven(workspace: "w", tab: 6, program: .claude) == nil, "abas: 'provada' que não é conta é ignorada")
    confere(loja.proven(workspace: "w", tab: 2, program: .shell) == nil, "abas: aba de volta à concha não tem prova")
    confere(loja.account(workspace: "w", tab: 9, program: .claude) == AIHelper.followOrder, "abas: Claude sem linha segue a ordem")
    confere(loja.account(workspace: "w", tab: 9, program: .codex) == "gpt:principal", "abas: Codex sem linha está no principal")
    confere(loja.account(workspace: "w", tab: 2, program: .shell) == nil && loja.running(workspace: "w", tab: 2, program: .shell) == nil,
            "abas: aba de volta à concha não tem conta")
    confere(loja.account(workspace: "w", tab: 2, program: .other("vim")) == nil, "abas: outro programa não tem conta")
    confere(loja.confirmedAccount(workspace: "w", tab: 2, program: .shell) == "claude:reserva"
            && loja.confirmedAccount(workspace: "w", tab: 3, program: .unknown) == "gpt:trabalho",
            "rodapé: o daemon antigo diz zsh de uma aba com IA: vale o que o núcleo achou nela")
    confere(loja.confirmedAccount(workspace: "w", tab: 9, program: .shell) == nil
            && loja.confirmedAccount(workspace: "w", tab: 2, program: .other("vim")) == nil,
            "rodapé: concha sem IA que o núcleo ache, ou outro programa, não marca conta")
    confere(!loja.adopt(abas(ia: entradas), askedAt: ms(), daemonPid: 4242, daemonStartedMs: inicio), "abas: a mesma resposta não muda nada")
    // anotação otimista: vale até uma resposta pedida depois dela
    let antesDaTroca = ms()
    Thread.sleep(forTimeInterval: 0.01)
    loja.note(workspace: "w", tab: 2, key: "claude:principal")
    confere(loja.account(workspace: "w", tab: 2, program: .claude) == "claude:principal", "otimista: a troca aparece na hora")
    confere(loja.running(workspace: "w", tab: 2, program: .claude) == nil, "otimista: e a conta antiga não fica dita")
    _ = loja.adopt(abas(ia: entradas), askedAt: antesDaTroca, daemonPid: 4242, daemonStartedMs: inicio)
    confere(loja.account(workspace: "w", tab: 2, program: .claude) == "claude:principal", "otimista: resposta pedida antes da troca não a desfaz")
    var novas = entradas
    novas[0]["conta"] = "claude:assinaturas"
    novas[0]["atual"] = "claude:assinaturas"
    Thread.sleep(forTimeInterval: 0.01)
    confere(loja.adopt(abas(ia: novas), askedAt: ms(), daemonPid: 4242, daemonStartedMs: inicio), "otimista: resposta pedida depois publica")
    confere(loja.account(workspace: "w", tab: 2, program: .claude) == "claude:assinaturas", "otimista: vale o que o núcleo leu")
    confere(!loja.adopt(abas(ia: entradas), askedAt: antesDaTroca, daemonPid: 4242, daemonStartedMs: inicio)
            && loja.account(workspace: "w", tab: 2, program: .claude) == "claude:assinaturas",
            "abas: resposta mais velha que a que se tem é descartada")
    // de outro keepd, ou fora do contrato: ignorada
    let agora = ms() + 1000
    confere(!loja.adopt(abas(ia: entradas), askedAt: agora, daemonPid: 4242, daemonStartedMs: inicio + 2),
            "abas: daemon novo com início 2 ms diferente: ignorada")
    confere(!loja.adopt(abas(versao: 2, ia: entradas), askedAt: agora, daemonPid: 4242, daemonStartedMs: inicio), "abas: versão 2 ignorada")
    confere(!loja.adopt(abas(ok: false, ia: entradas), askedAt: agora, daemonPid: 4242, daemonStartedMs: inicio), "abas: ok false ignorada")
    confere(loja.account(workspace: "w", tab: 2, program: .claude) == "claude:assinaturas", "abas: as ignoradas não mexeram em nada")
    // daemon antigo: o núcleo não sabe o início do daemon; vale o processo
    // do outro lado do socket
    confere(loja.adopt(abas(exato: false, inicioMs: 1_790_000_000_000, pid: 4242, ia: entradas), askedAt: ms() + 2000,
                       daemonPid: 4242, daemonStartedMs: nil),
            "abas: daemon antigo, mesmo processo: lida, qualquer que seja o início que o núcleo viu")
    confere(loja.account(workspace: "w", tab: 2, program: .claude) == AIHelper.followOrder, "abas: daemon antigo: a escolha lida")
    confere(!loja.adopt(abas(exato: false, pid: 999, ia: novas), askedAt: ms() + 3000, daemonPid: 4242, daemonStartedMs: nil),
            "abas: daemon antigo de outro processo: ignorada")
    confere(!loja.adopt(abas(exato: false, ia: novas), askedAt: ms() + 4000, daemonPid: nil, daemonStartedMs: nil),
            "abas: daemon antigo, sem saber o processo do app: ignorada")
    // outro daemon no socket do app: o que se sabia era de abas que acabaram
    confere(loja.daemon(Date(timeIntervalSince1970: 1_791_000_500)) && loja.account(workspace: "w", tab: 3, program: .codex) == "gpt:principal",
            "abas: keepd novo apaga o que se leu")
    confere(!loja.daemon(Date(timeIntervalSince1970: 1_791_000_500)), "abas: o mesmo keepd não apaga nada")
}

// --- o keep do app: onde, e com que ambiente
let falso = ambiente["FALSO_IA"]!
let falsoDir = ambiente["FAKE_IA_DIR"]!
confere(AIHelper.path(environment: ["KEEP_IA_BIN": "/nao/existe"], bundled: falso) == nil, "ajudante: KEEP_IA_BIN inexistente = nenhum (sem cair no do app)")
confere(AIHelper.path(environment: ["KEEP_IA_BIN": "/var/empty"], bundled: falso) == nil, "ajudante: KEEP_IA_BIN pasta = nenhum")
confere(AIHelper.path(environment: ["KEEP_IA_BIN": falso], bundled: "/nao/existe") == falso, "ajudante: KEEP_IA_BIN executável = ele")
confere(AIHelper.path(environment: [:], bundled: falso) == falso, "ajudante: sem KEEP_IA_BIN, o keep de dentro do app")
confere(AIHelper.path(environment: [:], bundled: "/nao/existe") == nil, "ajudante: sem nenhum, nenhum")
confere(AIHelper.path(environment: [:], bundled: falsoDir) == nil, "ajudante: pasta no lugar do keep do app não conta")
confere(AIHelper.path(environment: [:]) == nil, "ajudante: um binário sem pacote não tem keep dentro")
confere(KeepCLI.bundledPath.hasSuffix("/Contents/Resources/keep"), "ajudante: o do app é Contents/Resources/keep")
let real = KeepCLI.environment(["HOME": "/Users/x", "PATH": "/bin"])
confere(real["KEEP_SOCKET"] == Daemon.socketPath && real["KEEP_IA_HOME"] == nil && real["KEEP_IA_SECURITY"] == nil
        && real["KEEP_IA_CLAUDE_URL"] == nil && real["PATH"] == "/bin",
        "ambiente: o app de verdade passa só o socket, por cima do próprio ambiente", "\(real)")
let teste = KeepCLI.environment(["KEEP_AI_USAGE_HOME": "/casa/falsa"])
confere(teste["KEEP_IA_HOME"] == "/casa/falsa" && teste["KEEP_IA_ESTADO"] == "/casa/falsa/.keep-ia-estado",
        "ambiente: app de teste: o núcleo lê e grava só na casa falsa", "\(teste)")
confere(teste["KEEP_IA_SECURITY"] == "/casa/falsa/.keep-ia-estado/sem-chaveiro",
        "ambiente: app de teste: o Chaveiro é um que não tem nada")
confere(teste["KEEP_IA_PERFIL_URL"] == KeepCLI.nowhere && teste["KEEP_IA_CLAUDE_URL"] == KeepCLI.nowhere
        && teste["KEEP_IA_CODEX_URL"] == KeepCLI.nowhere && teste["KEEP_IA_OPENROUTER_URL"] == KeepCLI.nowhere
        && teste["KEEP_IA_TOKEN_URL"] == KeepCLI.nowhere && teste["KEEP_IA_PTAX_URL"] == KeepCLI.nowhere,
        "ambiente: app de teste: os serviços apontam para onde nada escuta")
let comSubstitutos = KeepCLI.environment(["KEEP_AI_USAGE_HOME": "/c", "KEEP_IA_SECURITY": "/meu/security",
                                          "KEEP_AI_USAGE_CLAUDE_URL": "http://127.0.0.1:5/claude",
                                          "KEEP_IA_CODEX_URL": "http://127.0.0.1:5/codex", "CLAUDE_KIT_PERFIL_URL": "http://127.0.0.1:5/p"])
confere(comSubstitutos["KEEP_IA_SECURITY"] == "/meu/security" && comSubstitutos["KEEP_IA_CLAUDE_URL"] == nil
        && comSubstitutos["KEEP_IA_CODEX_URL"] == "http://127.0.0.1:5/codex" && comSubstitutos["KEEP_IA_PERFIL_URL"] == nil,
        "ambiente: os substitutos que o teste nomeou (por qualquer dos nomes) ficam", "\(comSubstitutos)")
confere(KeepCLI.environment(["KEEP_AI_USAGE_HOME": ""])["KEEP_IA_HOME"] == nil, "ambiente: casa falsa vazia não é casa")
let estadoDoTeste = casa.appendingPathComponent(".keep-ia-estado").path
let preparado = KeepCLI.environment(ambiente)
KeepCLI.prepare(preparado)
let semChaveiro = estadoDoTeste + "/" + KeepCLI.noKeychainName
confere(preparado["KEEP_IA_SECURITY"] == semChaveiro && fm.isExecutableFile(atPath: semChaveiro),
        "Chaveiro do app de teste: escrito na casa falsa, executável")
let pergunta = Process()
pergunta.executableURL = URL(fileURLWithPath: semChaveiro)
pergunta.arguments = ["find-generic-password", "-a", "x", "-w", "-s", "Claude Code-credentials"]
var respondeu: Int32 = -1
if (try? pergunta.run()) != nil {
    pergunta.waitUntilExit()
    respondeu = pergunta.terminationStatus
}
confere(respondeu == 44, "Chaveiro do app de teste: não tem item nenhum (44)", "saiu \(respondeu)")
KeepCLI.prepare(["KEEP_IA_ESTADO": "/var/empty/x", "KEEP_IA_SECURITY": "/outro/lugar"])
confere(!fm.fileExists(atPath: "/outro/lugar"), "Chaveiro do app de teste: só onde o próprio ambiente pôs")
confere(AIHelper.isValidKey("claude:reserva") && AIHelper.isValidKey("gpt:principal") && AIHelper.isValidKey(AIHelper.followOrder),
        "chave: formatos válidos")
for ruim in ["claude:", "gpt:a b", "claude:a/b", "claude:a:b", "--para=x", "outro:x", "claude:x\n"] {
    confere(!AIHelper.isValidKey(ruim), "chave recusada: \(ruim.debugDescription)")
}

// --- perguntas ao núcleo, contra o falso que registra o que recebe
func registro(_ arquivo: String) -> [[String: Any]] {
    ((try? String(contentsOfFile: falsoDir + "/" + arquivo, encoding: .utf8)) ?? "").split(separator: "\n")
        .compactMap { try? JSONSerialization.jsonObject(with: Data($0.utf8)) as? [String: Any] }
}
func chamadas() -> [[String]] { registro("calls.jsonl").compactMap { $0["argv"] as? [String] } }
func leituras() -> [[String]] { registro("reads.jsonl").compactMap { $0["argv"] as? [String] } }
func limpa() { try? fm.removeItem(atPath: falsoDir + "/calls.jsonl"); try? fm.removeItem(atPath: falsoDir + "/reads.jsonl") }
setenv("KEEP_IA_BIN", falso, 1)
limpa()
if case .success(let nova) = AIHelper.moveOrder("claude:assinaturas", up: false) {
    confere(nova.contains("claude:assinaturas"), "mover: devolve a ordem nova", "\(nova)")
} else { confere(false, "mover: ok") }
// `--por=setas`: o núcleo registra cada mudança da ordem e por onde ela veio.
confere(chamadas().last == ["ordem", "mover", "claude:assinaturas", "baixo", "--por=setas", "--json"], "mover: argumentos", "\(chamadas())")
let ultima = registro("calls.jsonl").last
confere(ultima?["grupo"] as? String == "ia", "mover: chamado como o keep do app, com ia na frente")
confere(ultima?["socket"] as? String == Daemon.socketPath, "mover: com o socket do app")
confere(ultima?["casa"] as? String == casaFalsa, "mover: com a casa falsa do app de teste")
limpa()
if case .failure(let p) = AIHelper.moveOrder("claude:a b", up: true) { confere(p.reason == "uso" && chamadas().isEmpty, "mover: chave inválida nem chega ao núcleo") } else { confere(false, "mover: chave inválida") }
if case .failure = AIHelper.moveOrder(AIHelper.followOrder, up: true) { confere(chamadas().isEmpty, "mover: claude:ordem não é conta da fila") } else { confere(false, "mover: claude:ordem") }
limpa()
if case .success(let r) = AIHelper.switchAccount(workspace: "-ws estranho", tab: 7, to: "gpt:trabalho", interrupt: false, origin: .tabMenu) {
    confere(r.contains("gpt:trabalho"), "trocar: ok com o feito", r)
} else { confere(false, "trocar: ok") }
confere(chamadas().last == ["trocar", "--ws=-ws estranho", "--aba=7", "--para=gpt:trabalho", "--por=menu", "--json"], "trocar: argumentos com =, workspace com traço e espaço", "\(chamadas())")
try! "".write(toFile: falsoDir + "/ocupada", atomically: true, encoding: .utf8)
if case .failure(let p) = AIHelper.switchAccount(workspace: "w", tab: 2, to: "claude:reserva", interrupt: false, origin: .tabMenu) {
    confere(p.reason == "ocupada" && p.detail == "A aba está no meio de uma resposta.", "trocar: ocupada chega com motivo e detalhe", "\(p)")
} else { confere(false, "trocar: ocupada") }
if case .success = AIHelper.switchAccount(workspace: "w", tab: 2, to: AIHelper.followOrder, interrupt: true, origin: .workspaceHeader) {
    confere(chamadas().last == ["trocar", "--ws=w", "--aba=2", "--para=claude:ordem", "--por=cabecalho", "--interromper", "--json"], "trocar: seguir a ordem, com --interromper", "\(chamadas())")
} else { confere(false, "trocar: interromper") }
try? fm.removeItem(atPath: falsoDir + "/ocupada")
limpa()
if case .failure(let p) = AIHelper.switchAccount(workspace: "w", tab: 2, to: "claude:x/y", interrupt: false, origin: .tabMenu) {
    confere(p.reason == "uso" && chamadas().isEmpty, "trocar: chave inválida recusada antes")
} else { confere(false, "trocar: chave inválida") }
// entrar: o falso abre a aba pelo cliente dado; aqui um cliente falso que só diz o número
let clienteFalso = falsoDir + "/keep-falso.sh"
try! "#!/bin/sh\necho \"$2: opened tab 7\"\n".write(toFile: clienteFalso, atomically: true, encoding: .utf8)
chmod(clienteFalso, 0o755)
setenv("FAKE_IA_KEEP", clienteFalso, 1)
if case .success(let aberta) = AIHelper.signIn(.gpt, workspace: "casa") {
    confere(aberta.workspace == "casa" && aberta.tab == 7, "entrar: devolve workspace e aba", "\(aberta)")
} else { confere(false, "entrar: ok") }
confere(chamadas().last == ["entrar", "gpt", "--ws=casa", "--json"], "entrar: argumentos", "\(chamadas())")
if case .success(let aberta) = AIHelper.signIn(.openrouter, workspace: "casa") {
    confere(aberta.tab == 7 && chamadas().last == ["entrar", "openrouter", "--ws=casa", "--json"],
            "conectar o Jev: o núcleo abre o login do OpenRouter numa aba", "\(chamadas())")
} else { confere(false, "conectar o Jev: ok") }
confere(fm.fileExists(atPath: casa.appendingPathComponent(".codex-contas/nova/auth.json").path), "entrar (falso): a conta nova aparece na casa falsa")
// conta fixa sem o login próprio: o núcleo abre o login numa aba e diz qual
try! "".write(toFile: falsoDir + "/precisa-login", atomically: true, encoding: .utf8)
if case .failure(let p) = AIHelper.switchAccount(workspace: "casa", tab: 2, to: "claude:reserva", interrupt: false, origin: .tabMenu) {
    confere(p.reason == "precisa-login" && p.login?.tab == 7 && p.login?.workspace == "casa",
            "trocar: precisa-login traz a aba do login e o workspace dela", "\(p)")
} else { confere(false, "trocar: precisa-login") }
try? fm.removeItem(atPath: falsoDir + "/precisa-login")
try! "".write(toFile: falsoDir + "/ocupada", atomically: true, encoding: .utf8)
if case .failure(let p) = AIHelper.switchAccount(workspace: "casa", tab: 2, to: "claude:reserva", interrupt: false, origin: .tabMenu) {
    confere(p.login == nil, "trocar: recusa sem aba de login não inventa uma", "\(p)")
} else { confere(false, "trocar: ocupada sem login") }
try? fm.removeItem(atPath: falsoDir + "/ocupada")
// uso, abas e sincronizar: leituras, que o app faz sozinho
limpa()
try! JSONSerialization.data(withJSONObject: try! JSONSerialization.jsonObject(with: respostaDoNucleo))
    .write(to: URL(fileURLWithPath: falsoDir + "/uso.json"))
for (pedido, argumentos) in [(AIHelper.Measure.due, ["uso", "--json"]), (.now, ["uso", "--agora", "--json"]),
                             (.cached, ["uso", "--cache", "--json"]), (.only("gpt:trabalho"), ["uso", "--conta=gpt:trabalho", "--json"])] {
    if case .success(let r) = AIHelper.usage(pedido) {
        confere(r.linhas.count == 3 && leituras().last == argumentos, "uso \(pedido.label): argumentos e linhas", "\(leituras())")
    } else { confere(false, "uso \(pedido.label): ok") }
}
for (pedido, argumentos) in [(AIHelper.Measure.due, ["jev", "--json"]), (.now, ["jev", "--agora", "--json"]),
                             (.cached, ["jev", "--cache", "--json"])] {
    if case .success(let r) = AIHelper.jev(pedido) {
        confere(r.jev == nil && leituras().last == argumentos, "jev \(pedido.label): argumentos, e sem chave não há jev", "\(leituras())")
    } else { confere(false, "jev \(pedido.label): ok") }
}
try! JSONSerialization.data(withJSONObject: try! JSONSerialization.jsonObject(with: respostaDoJev))
    .write(to: URL(fileURLWithPath: falsoDir + "/jev.json"))
if case .success(let r) = AIHelper.jev(.due) {
    confere(r.jev?.credit?.available != nil, "jev: o crédito atravessa o ajudante")
} else { confere(false, "jev: crédito pelo ajudante") }
confere(chamadas().isEmpty, "jev: leitura não conta como pedido de mudança")
try! "{\"versao\":1,\"ok\":true,\"jev\":\"texto\"}".write(toFile: falsoDir + "/jev.json", atomically: true, encoding: .utf8)
if case .failure(let p) = AIHelper.jev(.due) { confere(p.detail.contains("não dá para ler"), "jev: resposta estranha dita", p.detail) } else { confere(false, "jev: resposta estranha") }
try? fm.removeItem(atPath: falsoDir + "/jev.json")
if case .failure(let p) = AIHelper.usage(.only("claude:ordem")) { confere(p.reason == "uso", "uso: claude:ordem não é uma conta para medir") } else { confere(false, "uso: claude:ordem") }
confere(chamadas().isEmpty, "uso: leitura não conta como pedido de mudança")
try! "{\"versao\":1,\"ok\":true}".write(toFile: falsoDir + "/uso.json", atomically: true, encoding: .utf8)
if case .failure(let p) = AIHelper.usage(.due) { confere(p.detail.contains("não dá para ler"), "uso: resposta sem linhas dita", p.detail) } else { confere(false, "uso: resposta sem linhas") }
try? fm.removeItem(atPath: falsoDir + "/uso.json")
try! JSONSerialization.data(withJSONObject: ["ia": entradas]).write(to: URL(fileURLWithPath: falsoDir + "/abas.json"))
setenv("FAKE_IA_INICIO_MS", String(inicio), 1)
if case .success(let dados) = AIHelper.tabs() {
    let lidas = AITabAccounts.parse(dados, daemonPid: 0, daemonStartedMs: nil)
    confere(lidas?.count == 4 && leituras().last == ["abas", "--json"], "abas: argumentos e entradas", "\(String(describing: lidas))")
} else { confere(false, "abas: ok") }
unsetenv("FAKE_IA_INICIO_MS")
if case .success(let rodada) = AIHelper.sync() {
    confere(rodada["estado"] as? String == "feito" && leituras().last == ["sincronizar", "--json"], "sincronizar: argumentos e rodada")
} else { confere(false, "sincronizar: ok") }
if case .success(let rodada) = AIHelper.renew() {
    confere(rodada["estado"] as? String == "feito" && leituras().last == ["renovar", "--json"], "renovar: argumentos e rodada")
} else { confere(false, "renovar: ok") }
// prazo: o lento é morto no prazo
AIHelper.timeScale = 0.2
try! "5".write(toFile: falsoDir + "/lento", atomically: true, encoding: .utf8)
let t1 = Date()
if case .failure(let p) = AIHelper.moveOrder("claude:reserva", up: true) {
    confere(Date().timeIntervalSince(t1) < 4 && p.detail.contains("passou de 2 s"), "prazo: o lento é cortado em ~2 s", p.detail)
} else { confere(false, "prazo: devia falhar") }
try? fm.removeItem(atPath: falsoDir + "/lento")
AIHelper.timeScale = 1
// resposta que não é do contrato
let quebrado = falsoDir + "/quebrado.sh"
try! "#!/bin/sh\necho 'isto não é json'\nexit 1\n".write(toFile: quebrado, atomically: true, encoding: .utf8)
chmod(quebrado, 0o755)
setenv("KEEP_IA_BIN", quebrado, 1)
if case .failure(let p) = AIHelper.switchAccount(workspace: "w", tab: 1, to: "claude:reserva", interrupt: false, origin: .tabMenu) {
    confere(p.detail.contains("não dá para ler"), "resposta ilegível: dita", p.detail)
} else { confere(false, "resposta ilegível") }
setenv("KEEP_IA_BIN", "/nao/existe", 1)
if case .failure(let p) = AIHelper.moveOrder("claude:reserva", up: true) {
    confere(p.reason == "sem-ajudante", "sem keep: nada roda")
} else { confere(false, "sem keep") }

// --- as chavinhas dos modelos do Claude (`keep ia modelos`, também no `automacao`)
let comModelos = Automation.decode(Data("""
{"versao":1,"ok":true,"jev":{"instalado":false},"ponytail":{"instalado":false},"pr-agent":{"instalado":false},
 "modelos":[{"familia":"fable","nome":"Fable","ligado":false},{"familia":"opus","nome":"Opus","ligado":true},
            {"familia":"sonnet","nome":"Sonnet"},{"nome":"sem família"}]}
""".utf8))
let modelosLidos = comModelos?.models
confere(modelosLidos == [ModelSwitch(family: "fable", name: "Fable", on: false), ModelSwitch(family: "opus", name: "Opus", on: true),
                         ModelSwitch(family: "sonnet", name: "Sonnet", on: true)],
        "modelos: lidos na ordem do núcleo, sem o que não tem família", "\(String(describing: modelosLidos))")
confere(comModelos?.isEmpty == false, "modelos: só com eles, as chavinhas não estão vazias")
confere(Automation.decode(Data(#"{"versao":1,"ok":true,"modelos":null}"#.utf8))?.models == nil,
        "modelos: sem o Claude Code, nenhuma chavinha")
confere(!ModelSwitch.allows("claude-fable-5-2", in: modelosLidos), "modelos: o Fable desligado sai do menu da barra")
confere(ModelSwitch.allows("claude-opus-5-5[1m]", in: modelosLidos), "modelos: o Opus 1M segue o Opus")
confere(ModelSwitch.allows("claude-haiku-5-5", in: modelosLidos), "modelos: o que o núcleo não lista fica")
confere(ModelSwitch.allows("claude-fable-5-2", in: nil), "modelos: sem chavinhas, todos")

// --- a chavinha da skill do Keep (`"keep"` no `automacao`), ao lado do PR Agent
let comKeep = Automation.decode(Data("""
{"versao":1,"ok":true,"pr-agent":{"instalado":false},"keep":{"instalado":true,"ligado":false,"claude":false,"codex":null}}
""".utf8))
confere(comKeep?[.keep] == false && comKeep?[.prAgent] == nil, "keep: a chavinha lida, desligada",
        "\(String(describing: comKeep?[.keep]))")
confere(Automation.decode(Data(#"{"versao":1,"ok":true,"keep":{"instalado":true,"ligado":true}}"#.utf8))?[.keep] == true,
        "keep: ligada")
confere(Automation.decode(Data(#"{"versao":1,"ok":true}"#.utf8))?[.keep] == nil, "keep: um núcleo de antes, sem chavinha")
confere(Automation.Switch.allCases.map(\.rawValue) == ["jev", "ponytail", "pr-agent", "keep", "impeccable", "seguranca", "engenharia"],
        "skills: ordem das chavinhas")
confere(Automation.Switch.keep.named == "a skill do Keep", "keep: dita como skill, não como o app")

// --- o núcleo de verdade (crates/keep-ia), o que o app vai mesmo ler
if let nucleo = ambiente["NUCLEO"], fm.isExecutableFile(atPath: nucleo) {
    setenv("KEEP_IA_BIN", nucleo, 1)
    // Uma casa só dele: um slot do cofre do kit e o login do Codex, ambos
    // medidos pelo substituto dos serviços nesta máquina.
    let outra = URL(fileURLWithPath: ambiente["CASA_NUCLEO"]!)
    setenv("KEEP_AI_USAGE_HOME", outra.path, 1)
    // Antes de qualquer pergunta ao núcleo de verdade: o ambiente que o app
    // lhe entregaria aponta só para a casa falsa, um Chaveiro de mentira e
    // serviços nesta máquina. Um ajudante quebrado (as sabotagens do
    // isolamento) para aqui: seguir em frente deixava o núcleo ler e gravar
    // a casa de verdade — a ordem das contas da pessoa, por exemplo.
    if let furo = furoNoIsolamento(KeepCLI.environment(ProcessInfo.processInfo.environment), casa: outra.path) {
        confere(false, "núcleo de verdade: recuso perguntar fora da casa falsa", furo)
        print("\(casos - falhas)/\(casos) ok")
        exit(1)
    }
    if case .success(let r) = AIHelper.usage(.cached) {
        confere(r.linhas.map(\.account.order) == ["claude:principal", "gpt:principal"],
                "núcleo de verdade, sem rede: as contas da casa falsa, na ordem", "\(r.linhas.map(\.account.order))")
        confere(r.linhas.allSatisfy { $0.reading == nil }, "núcleo de verdade, sem rede: nada medido ainda")
    } else { confere(false, "núcleo de verdade: --cache respondeu") }
    if case .success(let r) = AIHelper.usage(.due) {
        let claude = r.linhas.first { $0.account.engine == .claude }
        let gpt = r.linhas.first { $0.account.engine == .codex }
        confere(claude?.reading?.windows.map(\.label) == ["5h", "7d"] && claude?.reading?.windows.first?.percent == 17,
                "núcleo de verdade: a leitura do Claude chega ao app", "\(String(describing: claude))")
        confere(claude?.reading?.windows.first?.resetsAt == Date(timeIntervalSince1970: 1_791_100_000),
                "núcleo de verdade: o reinício chega como data", "\(String(describing: claude?.reading?.windows.first?.resetsAt?.timeIntervalSince1970))")
        confere(claude?.measuredAt.map { abs($0.timeIntervalSinceNow) < 60 } == true, "núcleo de verdade: medido agora")
        confere(gpt?.reading?.limitReached == true && gpt?.isAvailable == false,
                "núcleo de verdade: o GPT no limite sai da fila", "\(String(describing: gpt))")
        confere(claude?.account.email == "um@exemplo.com" && claude?.account.plan == "Max 20x",
                "núcleo de verdade: e-mail e plano da conta")
    } else { confere(false, "núcleo de verdade: a rodada respondeu") }
    // O Jev: sem chave no Chaveiro do app de teste não há Jev; com a chave
    // numa "security" de teste, o crédito vem do substituto do OpenRouter.
    if case .success(let r) = AIHelper.jev(.now) {
        confere(r.jev == nil, "núcleo de verdade: sem chave do Jev no Chaveiro, não há jev", "\(String(describing: r.jev))")
    } else { confere(false, "núcleo de verdade: jev sem chave respondeu") }
    if let comChave = ambiente["SEGURANCA_COM_CHAVE"] {
        setenv("KEEP_IA_SECURITY", comChave, 1)
        if case .success(let r) = AIHelper.jev(.now) {
            let credito = r.jev?.credit
            confere(credito?.total == 10 && credito?.keyLimit == 5 && abs((credito?.available ?? 0) - 4.9958) < 1e-9,
                    "núcleo de verdade: o crédito do Jev chega ao app", "\(String(describing: r.jev))")
            confere(r.jev?.measuredAt.map { abs($0.timeIntervalSinceNow) < 60 } == true && r.jev?.problem == nil,
                    "núcleo de verdade: o crédito do Jev medido agora")
            confere(credito?.counters.first.map { $0.label == "gasto" && abs($0.figure - 0.0042) < 1e-9 } == true,
                    "núcleo de verdade: o gasto do rodapé é o da chave do Keep (US$ 0,0042), não o da conta (US$ 0,0246)",
                    "\(String(describing: credito?.counters.first))")
        } else { confere(false, "núcleo de verdade: jev com chave respondeu") }
        let guardado = (try? String(contentsOf: outra.appendingPathComponent(".keep-ia-estado/jev.json"), encoding: .utf8)) ?? ""
        confere(!guardado.isEmpty && !guardado.contains("sk-or-do-teste"), "núcleo de verdade: o cache do Jev não guarda a chave")
        unsetenv("KEEP_IA_SECURITY")
        if case .success(let r) = AIHelper.jev(.now) {
            confere(r.jev == nil, "núcleo de verdade: tirada a chave, o Jev some", "\(String(describing: r.jev))")
        } else { confere(false, "núcleo de verdade: jev sem chave de novo respondeu") }
    }
    confere(fm.isExecutableFile(atPath: outra.appendingPathComponent(".keep-ia-estado/sem-chaveiro").path),
            "núcleo de verdade: perguntado com o Chaveiro vazio do app de teste")
    if case .success(let r) = AIHelper.usage(.only("claude:principal")) {
        confere(r.linhas.count == 2, "núcleo de verdade: --conta responde todas as linhas")
    } else { confere(false, "núcleo de verdade: --conta respondeu") }
    if case .success(let nova) = AIHelper.moveOrder("gpt:principal", up: true) {
        confere(nova == ["gpt:principal", "claude:principal"], "núcleo de verdade: mover na ordem", "\(nova)")
    } else { confere(false, "núcleo de verdade: mover respondeu") }
    if case .success(let r) = AIHelper.usage(.cached) {
        confere(r.linhas.map(\.account.order) == ["gpt:principal", "claude:principal"] && r.linhas.last?.reading != nil,
                "núcleo de verdade: a ordem nova e as leituras guardadas", "\(r.linhas.map(\.account.order))")
    } else { confere(false, "núcleo de verdade: --cache depois de mover") }
    // O teto da semanal escrito na fila: a semanal do Claude, a 50%, passa
    // dos 40% do teto; o teto chega ao app e fica quando a fila é regravada.
    let fila = outra.appendingPathComponent(".claude/contas/.ordem")
    try! "gpt:principal\nclaude:principal teto7d=40\n".write(to: fila, atomically: true, encoding: .utf8)
    if case .success(let r) = AIHelper.usage(.cached) {
        let claude = r.linhas.first { $0.account.engine == .claude }
        confere(claude?.account.weeklyCap == 40 && claude?.isReserved == true && claude?.isAvailable == false,
                "núcleo de verdade: a conta acima do teto da fila fica reservada", "\(String(describing: claude))")
    } else { confere(false, "núcleo de verdade: --cache com teto") }
    if case .success(let nova) = AIHelper.moveOrder("claude:principal", up: true) {
        let texto = (try? String(contentsOf: fila, encoding: .utf8)) ?? ""
        confere(nova == ["claude:principal", "gpt:principal"] && texto.hasSuffix("\nclaude:principal teto7d=40\ngpt:principal\n"),
                "núcleo de verdade: mover na ordem não perde o teto", texto)
    } else { confere(false, "núcleo de verdade: mover com teto respondeu") }
    confere((try? AIHelper.setPace("0,75", account: nil).get()) != nil
            && (try? AIHelper.setPace("0", account: "claude:principal").get()) != nil,
            "núcleo de verdade: o app grava os ritmos global e da conta")
    if case .success(let r) = AIHelper.usage(.cached) {
        let claude = r.linhas.first { $0.account.engine == .claude }
        confere(r.ritmo == 0.75 && claude?.account.weeklyPace == 0 && claude?.account.weeklyCap == 40,
                "núcleo de verdade: o app relê ambos os ritmos sem perder o teto")
    } else { confere(false, "núcleo de verdade: --cache com os ritmos") }
    confere((try? AIHelper.setPace("padrao", account: "claude:principal").get()) != nil,
            "núcleo de verdade: o app devolve a conta ao ritmo global")
    // A chavinha do Fable da conta: o núcleo a grava e leva a lista do Claude Code na casa falsa, e a tira.
    let ajustes = outra.appendingPathComponent(".claude/settings.json")
    if case .success(let semFable) = AIHelper.setAccountOff("claude:principal", true, fable: true) {
        confere(semFable == ["claude:principal"], "núcleo de verdade: o Fable da conta desligado", "\(semFable)")
    } else { confere(false, "núcleo de verdade: ordem desligar --fable respondeu") }
    if case .success(let r) = AIHelper.usage(.cached) {
        let claude = r.linhas.first { $0.account.engine == .claude }
        confere(claude?.account.fableOff == true && claude?.account.off != true,
                "núcleo de verdade: a conta sem o Fable chega ao app, e a geral ligada", "\(String(describing: claude?.account))")
    } else { confere(false, "núcleo de verdade: --cache com o Fable desligado") }
    let lista = (try? String(contentsOf: ajustes, encoding: .utf8)) ?? ""
    confere(lista.contains("\"availableModels\"") && !lista.contains("\"fable\""),
            "núcleo de verdade: sem o Fable em conta nenhuma, ele sai da lista do Claude Code", lista)
    if case .success(let semFable) = AIHelper.setAccountOff("claude:principal", false, fable: true) {
        let volta = (try? String(contentsOf: ajustes, encoding: .utf8)) ?? ""
        confere(semFable.isEmpty && !volta.contains("availableModels"), "núcleo de verdade: o Fable de volta, a lista sai", volta)
    } else { confere(false, "núcleo de verdade: ordem ligar --fable respondeu") }
} else {
    print("(pulado: sem NUCLEO, o keep de verdade)")
}

try? fm.removeItem(at: casa.appendingPathComponent(".codex-contas"))
print("\(casos - falhas)/\(casos) ok")
exit(falhas == 0 ? 0 : 1)
