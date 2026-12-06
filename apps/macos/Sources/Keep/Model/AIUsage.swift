import Foundation

// The AI accounts this Mac is signed in to, and how much of each one's
// allowance is spent — the facts behind the sidebar's usage footer.
//
// Found and measured by the core (`keep ia uso`, crates/keep-ia), the same
// code the Windows app runs: it reads the logins Claude Code and Codex keep,
// asks each service, and keeps the readings and the services' pauses. What
// lives here is what the app holds of its answer — no token, ever — and
// what the footer and the menus decide from it.
//
// Foundation only, and no state: proved with a bare `swiftc` and a test
// main (tools/usage-test.sh). The monitor that asks the core, and the view
// that draws its answer, live in the UI layer.

/// Which service an account belongs to.
enum AIEngine: String, Equatable, Codable {
    case claude
    case codex

    /// How the footer names the service: the product, not the vendor.
    var title: String {
        switch self {
        case .claude: return "Claude"
        case .codex: return "GPT"
        }
    }

    /// How the order and the core name the service — `claude:` and `gpt:`,
    /// the product again, since Codex is only the program that runs it.
    var orderPrefix: String {
        switch self {
        case .claude: return "claude"
        case .codex: return "gpt"
        }
    }

    /// The key one of its accounts goes by in the order and to the core:
    /// `claude:reserva`, `gpt:principal`.
    func key(_ alias: String) -> String { "\(orderPrefix):\(alias)" }
}

/// An account, as the core describes it: never with its token, which does
/// not leave the core. The names are the core's (`Conta` in
/// crates/keep-ia), which it writes for this type to read as it is.
struct AIAccountSummary: Equatable, Codable {
    func isUsed(by selectedAccount: String?) -> Bool {
        guard let selectedAccount else { return false }
        return ([alias] + aliases).contains { engine.key($0) == selectedAccount }
    }

    let engine: AIEngine
    let key: String
    let alias: String
    let aliases: [String]
    let email: String?
    let plan: String?
    let isActive: Bool
    let isPreferred: Bool
    let warning: String?
    /// Optional, both of them, so that a footer saved by a build that had
    /// neither still decodes: a missing key is nil, never an error that
    /// throws the whole saved footer away.
    var orderKey: String? = nil
    /// Whether the core found a token to measure it with — said apart from
    /// the token itself, which never leaves the core.
    var hasToken: Bool? = nil
    /// The weekly ceiling the order gives it (`claude:x teto7d=80`): from
    /// there up Keep puts no tab on it, and the rest of the week is left to
    /// whoever else uses the account. Nil: only 100% takes it out.
    var weeklyCap: Double? = nil
    /// The account's own weekly reserve pace. Nil inherits the global setting.
    var weeklyPace: Double? = nil
    /// Turned off by its switch in the footer (`keep ia ordem desligar`): kept, measured, used by no conversation
    /// outside Fable.
    var off: Bool? = nil
    /// Fable turned off in it by the switch beside its Fable bar (`keep ia ordem desligar <chave> --fable`): no
    /// conversation in Fable uses it.
    var fableOff: Bool? = nil

    /// The line's stable identity: the same account keeps its place and its
    /// fold across reads.
    var id: String { "\(engine.rawValue):\(key)" }

    /// "Claude · reserva": which service, and the name the order knows it by.
    var name: String { "\(engine.title) · \(alias)" }

    /// The key the core is told when this account moves in the order.
    var order: String { orderKey ?? engine.key(alias) }

    /// Every key that names this account, one per slot: a tab fixed on any
    /// of them is on this account.
    var keys: [String] { aliases.map(engine.key) }
}

// MARK: - noticing a change

enum AIAccounts {
    /// What the files the logins live in look like, as cheaply as asking:
    /// the kit's vault (each slot, and `.ativa`, `.preferida`, `.ordem`
    /// beside them), each folder of a login of Keep's own
    /// (`fixas/<id>`, its `keep.json` or the kit's `conta.json`), Codex's
    /// login and each extra one, and the Jev's last reading and its book of
    /// calls. Different from the last time means worth
    /// asking the core again — a login added or renewed, an account switched,
    /// the order changed, a decision the Jev just made. The Jev's parts start
    /// with "jev ", so a call of the Jev's asks only about the Jev.
    ///
    /// Stat calls and directory listings; no file is opened. A login made
    /// with the footer's "+" is noticed by this within a couple of seconds,
    /// rather than at the next five-minute reading. The logins the Keychain
    /// holds change nothing here; they come with the next reading.
    static func signature(home: URL) -> [String] {
        let files = FileManager.default
        var parts: [String] = []
        let vault = home.appendingPathComponent(".claude/contas")
        for name in ((try? files.contentsOfDirectory(atPath: vault.path)) ?? []).sorted() {
            let slot = name.hasSuffix(".json") && !name.hasPrefix(".")
            guard slot || [".ativa", ".preferida", ".ordem"].contains(name) else { continue }
            parts.append(name + " " + stamp(vault.appendingPathComponent(name)))
        }
        let own = vault.appendingPathComponent("fixas")
        for name in ((try? files.contentsOfDirectory(atPath: own.path)) ?? []).sorted()
        where !name.hasPrefix(".") {
            let folder = own.appendingPathComponent(name)
            for file in ["keep.json", "conta.json"] {
                parts.append("fixas/\(name)/\(file) " + stamp(folder.appendingPathComponent(file)))
            }
        }
        parts.append("codex " + stamp(home.appendingPathComponent(".codex/auth.json")))
        // The Jev's reading, which the core writes when it measures and when a
        // connection to OpenRouter is made: where the person's app keeps its
        // state, or a test app's made-up home.
        for state in ["Library/Application Support/Keep/ia", ".keep-ia-estado"] {
            parts.append("jev " + stamp(home.appendingPathComponent(state + "/jev.json")))
        }
        // The book the Jev's skill writes a line in at each decision it pays
        // for: the core adds what OpenRouter has not counted yet.
        parts.append("jev livro " + stamp(home.appendingPathComponent(".claude/jev/chamadas.jsonl")))
        // The footer's switches: the Jev's "off" file, where each AI keeps its
        // plugins on and off, the skills the core writes in each (the Keep's
        // own too: `keep ia automacao keep desligar` in a terminal takes it out),
        // and the PR-Agent itself, which `uv tool install` puts in ~/.local/bin
        // (`keep ia automacao`).
        let skills = ["pr-agent", "security-audit", "diagnosing-bugs", "tdd", "keep"].flatMap { skill in
            [".claude", ".codex"].map { "\($0)/skills/\(skill)/SKILL.md" }
        }
        for file in [".claude/jev/desligado", ".claude/settings.json", ".codex/config.toml", ".local/bin/pr-agent"] + skills {
            parts.append("auto \(file) " + stamp(home.appendingPathComponent(file)))
        }
        let extras = home.appendingPathComponent(".codex-contas")
        for name in ((try? files.contentsOfDirectory(atPath: extras.path)) ?? []).sorted()
        where !name.hasPrefix(".") {
            let auth = extras.appendingPathComponent(name).appendingPathComponent("auth.json")
            parts.append("codex/\(name) " + stamp(auth))
        }
        return parts
    }

    /// A file as `stat` has it: which file (the inode — whoever writes these
    /// replaces them whole), when, and how long. "-" when it is not there.
    static func stamp(_ file: URL) -> String {
        var info = stat()
        guard stat(file.path, &info) == 0 else { return "-" }
        let modified = info.st_mtimespec
        return "\(info.st_ino) \(modified.tv_sec).\(modified.tv_nsec) \(info.st_size)"
    }
}

// MARK: - the core's answer

/// What `keep ia uso` answers: every account in the order of priority —
/// the one handed work first, first — each with what it last said, and the
/// order itself.
struct UsageAnswer: Decodable {
    let linhas: [AccountUsage]
    let ordem: [String]?
    /// Another manager of the accounts is installed (the kit), and it is
    /// the one that switches the login Claude's tabs share.
    let gerenteExterno: Bool?
    let medidoEm: Date?
    let ritmo: Double?

    /// The answer, or nil when what was printed is not one. Its dates are
    /// seconds since 1970, as the core writes them; the footer's own saved
    /// copy keeps Foundation's default, which the kit reads it with.
    static func decode(_ data: Data) -> UsageAnswer? {
        let decoder = JSONDecoder()
        decoder.dateDecodingStrategy = .secondsSince1970
        return try? decoder.decode(UsageAnswer.self, from: data)
    }
}

// MARK: - one account's line

/// One account's place in the footer: who it is, and the last it said.
///
/// Here rather than beside the view, so that what the menus decide from it
/// (`AIChoices`) can be proved without an app.
struct AccountUsage: Identifiable, Equatable, Codable {
    let account: AIAccountSummary
    /// The last reading that came back, kept through later failures: an old
    /// figure marked as old says more than a blank.
    var reading: UsageReading?
    var measuredAt: Date?
    /// Why the latest attempt brought nothing back, when it did not.
    var problem: String?
    /// Switched off entirely in the footer, as the core judges it (`desligada` in `keep ia uso`, its
    /// `uso::Linha::usavel`): no conversation uses it, and a tab's menu does not offer it (pedido de 05/12/2026:
    /// "mesmo com a IA3 desligada ela estava sendo usada"). Nil from a core older than the app.
    var desligada: Bool?

    init(
        account: AIAccountSummary, reading: UsageReading? = nil, measuredAt: Date? = nil,
        problem: String? = nil
    ) {
        self.account = account
        self.reading = reading
        self.measuredAt = measuredAt
        self.problem = problem
    }

    var id: String { account.id }

    /// Whether this account can take work now, as the core judges it: nothing
    /// known to be wrong with its login, and not at its limit. The service
    /// refuses at 100% of the five-hour or the weekly window, and only there
    /// does an account leave the order — in the kit as in the usage panel it came
    /// from. At 95% the kit moves on ahead of the limit, but only to an
    /// account with room; one past 95% still takes work, and taking it for
    /// one at its limit sent new tabs to GPT while a Claude account still
    /// answered. One not measured yet is given the benefit of the doubt.
    /// An account with a weekly ceiling in the order leaves it at the
    /// ceiling (`isReserved`), as the core's `Linha::reservada_em`.
    var isAvailable: Bool {
        guard account.warning == nil, account.off != true else { return false }
        guard let reading else { return true }
        if reading.limitReached || isReserved { return false }
        return !reading.windows.contains { ($0.label == "5h" || $0.label == "7d") && $0.percent >= 100 }
    }

    /// The weekly window is at or past the ceiling the order gives the
    /// account: what is left of the week is kept for whoever else uses it.
    var isReserved: Bool { reserved(at: Date()) }

    func reserved(at now: Date) -> Bool {
        if account.off == true { return true }
        guard let cap = account.weeklyCap, let reading else { return false }
        return reading.windows.contains {
            $0.label == "7d" && $0.percent >= cap && ($0.resetsAt.map { $0 > now } ?? true)
        }
    }

    /// "reservada: passou do teto de 80% da semana".
    var reservedNote: String? {
        if account.off == true {
            // Só a geral desligada: a conta segue com as conversas no Fable, pela chavinha ao lado da barra dele.
            let fable = account.fableOff != true && reading?.windows.contains { $0.label == "Fable" } == true
            return fable
                ? "só o Fable: os outros modelos não a usam; o consumo segue medido"
                : "desligada: nenhuma conversa a usa; o consumo segue medido"
        }
        guard isReserved, let cap = account.weeklyCap else { return nil }
        return "reservada: passou do teto de \(UsageText.percent(cap)) da semana"
    }
}

// MARK: - a reading

/// One allowance window: a bar in the footer.
struct UsageWindow: Equatable, Codable {
    /// The short name beside the bar ("5h", "7d", "Fable").
    let label: String
    /// The long name, for the tooltip ("Sessão (5h)").
    let title: String
    /// Spent, from 0 to 100 — both services answer in percent.
    let percent: Double
    let resetsAt: Date?
}

/// Everything one answer says about one account.
struct UsageReading: Equatable, Codable {
    let windows: [UsageWindow]
    /// The service says the account is at its limit now — by its general
    /// windows. A per-model window, extra credits or an additional limit at
    /// 100% show red on their own bar; the account itself still works.
    let limitReached: Bool
}

// MARK: - the Jev's credit

/// What OpenRouter says of the credit the Jev spends, in dollars (`keep ia
/// jev`): what the account bought and spent, and the ceiling and spending of
/// the Keep's own key (the Jev's, which only the Keep of this machine uses).
struct JevCredit: Equatable, Codable {
    let total: Double
    let used: Double
    let keyLimit: Double?
    let keyUsed: Double?
    let usedToday: Double?
    let usedThisMonth: Double?

    var accountLeft: Double { max(0, total - used) }

    var keyLeft: Double? { keyLimit.map { max(0, $0 - (keyUsed ?? 0)) } }

    /// What the Jev can still spend: the smaller of the two.
    var available: Double { keyLeft.map { min($0, accountLeft) } ?? accountLeft }

    /// How much of the account's credit is gone, from 0 to 100: the colour of its balance, never a bar.
    var accountPercent: Double { total > 0 ? min(100, used / total * 100) : 100 }

    var keyPercent: Double? {
        guard let keyLimit else { return nil }
        return keyLimit > 0 ? min(100, (keyUsed ?? 0) / keyLimit * 100) : 100
    }

    /// The Keep's spending as a bar, from 0 to 100 (pedido de 05/12/2026: "a barra de gasto do openrouter deve ser
    /// somente o gasto com o keep"): what the Keep's key spent of its ceiling, or, without one, of the credit the
    /// account bought. Nil without the key's reading.
    var keepPercent: Double? {
        guard let keyUsed else { return nil }
        let whole = keyLimit ?? total
        guard whole > 0 else { return keyUsed > 0 ? 100 : 0 }
        return min(100, max(0, keyUsed) / whole * 100)
    }

    /// One of the footer's counters: `spent` colours the figure and, with
    /// `bar`, is the bar; `figure` the dollars beside it, and `says` how the
    /// figure reads aloud.
    struct Counter: Equatable {
        let label: String
        let spent: Double
        let bar: Bool
        let figure: Double
        let says: String
        let help: String
    }

    /// "gasto", the Keep's: what the Keep's key spent, its bar against the
    /// key's ceiling or, without one, against the credit the account bought;
    /// and "saldo", what is left of the account's credit, every key's, with
    /// no bar: one needs it to know whether the Jev will stop, and the account
    /// spends for more than the Keep.
    var counters: [Counter] { counters(in: nil) }

    /// The same, the figures in the help in reais by `cambio` (in dollars without it). `figure` stays in dollars:
    /// the footer writes it with `UsageText.money`.
    func counters(in cambio: JevCambio?) -> [Counter] {
        let money = { (usd: Double) in UsageText.money(usd, cambio) }
        var counters: [Counter] = []
        if let keyUsed, let keepPercent {
            let help = keyLimit.map { limit in
                "Gasto do Jev no Keep desta máquina: \(money(keyUsed)) do teto de \(money(limit)) da chave do Keep; "
                    + "restam \(money(keyLeft ?? 0))"
            } ?? "Gasto do Jev no Keep desta máquina: \(money(keyUsed)), \(UsageText.share(keepPercent)) dos "
                + "\(money(total)) de crédito comprado; a chave do Keep não tem teto"
            counters.append(Counter(label: "gasto", spent: keepPercent, bar: true, figure: max(0, keyUsed),
                                    says: "gastou", help: help))
        }
        counters.append(Counter(label: "saldo", spent: accountPercent, bar: false, figure: accountLeft, says: "restam",
                                help: "Saldo da conta no OpenRouter, de onde gastam o Keep e as outras chaves da conta: "
                                    + "restam \(money(accountLeft)) de \(money(total)) comprados"))
        return counters
    }
}

/// The exchange the core sends with the Jev's credit (`keep ia jev`, pedido de 27/11/2026): the PTAX of `data`
/// (the Banco Central's selling rate at the close), the bank's spread and the IOF, and what a dollar costs in reais
/// with them, `fator`. The footer shows OpenRouter's figures in reais by it.
struct JevCambio: Equatable, Codable {
    let data: String
    let ptax: Double
    let spread: Double
    let iof: Double
    let fator: Double

    /// "PTAX de 27/11/2026: R$ 5,1987 · spread 2% · IOF 3,5% · R$ 5,4882 por dólar".
    var help: String {
        let dia = data.split(separator: "-").reversed().joined(separator: "/")
        let pct = { (v: Double) in UsageText.decimal(v * 100, places: abs(v * 100 - (v * 100).rounded()) < 1e-9 ? 0 : 1) + "%" }
        return "PTAX de venda de \(dia): R$ \(UsageText.decimal(ptax, places: 4)) · spread \(pct(spread)) · "
            + "IOF \(pct(iof)) · R$ \(UsageText.decimal(fator, places: 4)) por dólar"
    }
}

/// The Jev's line of the footer: the last credit that came back, kept through
/// later failures, and why the latest attempt brought nothing when it did not.
/// `credit` already counts `pending`: what this Mac's decisions spent that
/// OpenRouter had not counted when it was measured (it takes a couple of
/// minutes), from the book the Jev's skill keeps.
struct JevLine: Equatable, Codable {
    var credit: JevCredit?
    var measuredAt: Date?
    var problem: String?
    var pending: Double?
    /// What the Jev spends on OpenRouter through Keep on this machine in 30 days, as the core measures it.
    var spent30d: Double?
    /// The exchange to show the dollars above in reais; nil before the first PTAX (they stay in dollars).
    var cambio: JevCambio?
}

/// Where the OpenRouter account buys credit.
let openRouterCreditsURL = URL(string: "https://openrouter.ai/settings/credits")!

/// What `keep ia jev` answers. `jev` is null when this Mac has no key of the
/// Jev's: there is then nothing to show.
struct JevAnswer: Decodable {
    let jev: JevLine?

    static func decode(_ data: Data) -> JevAnswer? {
        let decoder = JSONDecoder()
        decoder.dateDecodingStrategy = .secondsSince1970
        return try? decoder.decode(JevAnswer.self, from: data)
    }
}

/// The footer's switches, as `keep ia automacao` answers: the Jev, which
/// decides each message's model, effort and whether it takes the Ponytail's
/// rules; the plugins in Claude and Codex (the Ponytail and the Impeccable);
/// and the skills the core writes into both (the PR-Agent, which reviews a PR
/// through `claude -p`; the Keep's, which teaches them to drive its tabs with
/// `keep`, on until turned off; the Segurança and the Engenharia). Nil is not
/// installed on this Mac, and the footer shows no switch for it.
struct Automation: Equatable {
    private var states: [Switch: Bool] = [:]
    /// The Claude models' switches (`keep ia modelos`), in the footer's order; nil when Claude Code never ran here.
    var models: [ModelSwitch]? = nil

    enum Switch: String, CaseIterable {
        case jev
        case ponytail
        case prAgent = "pr-agent"
        case keep
        case impeccable
        case seguranca
        case engenharia

        /// How the footer names it.
        var title: String {
            switch self {
            case .jev: return "Jev"
            case .ponytail: return "Ponytail"
            case .prAgent: return "PR Agent"
            case .keep: return "Keep"
            case .impeccable: return "Impeccable"
            case .seguranca: return "Segurança"
            case .engenharia: return "Engenharia"
            }
        }

        /// How a sentence names it: "o Jev", "a Segurança"; the Keep's is "a skill do Keep", not the app.
        var named: String {
            switch self {
            case .seguranca, .engenharia: return "a " + title
            case .keep: return "a skill do Keep"
            default: return "o " + title
            }
        }

        /// The footer's row: the first holds who works for the AIs on every
        /// message (the Jev, the Ponytail) and, beside them, the tools the AIs
        /// take up when the work asks (the PR-Agent, the Keep's skill); the
        /// second, the skills for design, security and engineering.
        var row: Int {
            switch self {
            case .impeccable, .seguranca, .engenharia: return 2
            default: return 1
            }
        }
    }

    static func decode(_ data: Data) -> Automation? {
        guard let answer = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { return nil }
        var automation = Automation()
        for which in Switch.allCases {
            guard let item = answer[which.rawValue] as? [String: Any], item["instalado"] as? Bool == true else { continue }
            automation.states[which] = item["ligado"] as? Bool ?? false
        }
        automation.models = ModelSwitch.decode(answer["modelos"])
        return automation
    }

    var isEmpty: Bool { states.isEmpty && (models ?? []).isEmpty }

    subscript(_ which: Switch) -> Bool? {
        get { states[which] }
        set { states[which] = newValue }
    }
}

/// A Claude model the conversations may use, on or off in the footer (pedido de 02/12/2026): its family, as the core
/// and Claude Code's `availableModels` name it, and the name the footer shows. Off, neither the bar's menu, nor
/// Claude Code's `/model`, nor the Jev chooses it.
struct ModelSwitch: Equatable, Hashable {
    let family: String
    let name: String
    var on: Bool

    /// The core's `modelos`, in its order; nil when it has none.
    static func decode(_ value: Any?) -> [ModelSwitch]? {
        guard let items = value as? [[String: Any]] else { return nil }
        return items.compactMap { item in
            guard let family = item["familia"] as? String, let name = item["nome"] as? String else { return nil }
            return ModelSwitch(family: family, name: name, on: item["ligado"] as? Bool ?? true)
        }
    }

    /// The family of a model's id or name (`claude-opus-5-5[1m]`, `Opus 5.5` → `opus`), as the core reads it.
    static func family(of model: String) -> String? {
        let lowered = model.lowercased()
        return ["fable", "opus", "sonnet", "haiku"].first { lowered.contains($0) }
    }

    /// Whether `models` lets a conversation use `model`: yes when the core has no switches, or the model is of no
    /// family it knows.
    static func allows(_ model: String, in models: [ModelSwitch]?) -> Bool {
        guard let models, let family = family(of: model),
              let item = models.first(where: { $0.family == family }) else { return true }
        return item.on
    }
}

// MARK: - saying it

enum UsageText {
    /// The bars of an expanded account: Fable's weekly window before the
    /// general "7d" one. The folded row keeps "5h · 7d", the order the core gives.
    static func barOrder(_ windows: [UsageWindow]) -> [UsageWindow] {
        guard let total = windows.firstIndex(where: { $0.label == "7d" }),
              let fable = windows.firstIndex(where: { $0.label == "Fable" }), fable > total else { return windows }
        var ordered = windows
        ordered.swapAt(total, fable)
        return ordered
    }

    /// "17%", whole numbers: a tenth of a percent of a weekly allowance is
    /// not something anyone acts on.
    static func percent(_ value: Double) -> String {
        "\(Int(max(0, min(999, value)).rounded()))%"
    }

    /// "US$ 9,98": a dollar figure the way the footer says it — two places,
    /// a comma, and "menos de" for what rounds to nothing.
    static func dollars(_ value: Double) -> String {
        let value = max(0, value)
        if value > 0, value < 0.01 { return "< US$ 0,01" }
        return "US$ " + String(format: "%.2f", value).replacingOccurrences(of: ".", with: ",")
    }

    /// "R$ 1.234,56": an OpenRouter figure, which comes in dollars, in reais by the day's `cambio` (pedido de
    /// 27/11/2026) — always two places, a dot between thousands; in dollars while there is no PTAX yet.
    static func money(_ usd: Double, _ cambio: JevCambio?) -> String {
        guard let cambio else { return dollars(usd) }
        let value = max(0, usd) * cambio.fator
        if value > 0, value < 0.01 { return "< R$ 0,01" }
        return "R$ " + decimal(value, places: 2)
    }

    /// "0,4%": a share with one place, and "menos de 0,1%" for what rounds to nothing.
    static func share(_ percent: Double) -> String {
        if percent > 0, percent < 0.05 { return "menos de 0,1%" }
        return decimal(percent, places: 1) + "%"
    }

    /// `value` written the Brazilian way, with `places` decimals: "1.234,56".
    static func decimal(_ value: Double, places: Int) -> String {
        let scale = pow(10, Double(places))
        let units = Int((max(0, value) * scale).rounded())
        var whole = String(units / Int(scale))
        var groups: [String] = []
        while whole.count > 3 {
            groups.insert(String(whole.suffix(3)), at: 0)
            whole.removeLast(3)
        }
        groups.insert(whole, at: 0)
        let integer = groups.joined(separator: ".")
        guard places > 0 else { return integer }
        let fraction = String(units % Int(scale))
        return integer + "," + String(repeating: "0", count: places - fraction.count) + fraction
    }

    /// How long until a window starts over, in the fewest characters that
    /// still say it: "41min", "4h10", "1d13h".
    static func until(_ date: Date?, now: Date) -> String? {
        guard let date else { return nil }
        let minutes = Int((date.timeIntervalSince(now) / 60).rounded(.up))
        if minutes <= 0 { return "agora" }
        if minutes < 60 { return "\(minutes)min" }
        let hours = minutes / 60
        if hours < 24 {
            let rest = minutes % 60
            return rest == 0 ? "\(hours)h" : "\(hours)h" + String(format: "%02d", rest)
        }
        let days = hours / 24
        let restHours = hours % 24
        return restHours == 0 ? "\(days)d" : "\(days)d\(restHours)h"
    }

    /// The reset as a moment, for the tooltip: "hoje às 01:50", "amanhã às
    /// 07:00", "em 28/09 às 07:00".
    static func moment(_ date: Date, now: Date, calendar: Calendar = .current) -> String {
        let clock = DateFormatter()
        clock.calendar = calendar
        clock.timeZone = calendar.timeZone
        clock.dateFormat = "HH:mm"
        let time = clock.string(from: date)
        if calendar.isDate(date, inSameDayAs: now) { return "hoje às \(time)" }
        if let tomorrow = calendar.date(byAdding: .day, value: 1, to: now),
           calendar.isDate(date, inSameDayAs: tomorrow) { return "amanhã às \(time)" }
        clock.dateFormat = "dd/MM"
        return "em \(clock.string(from: date)) às \(time)"
    }

    /// "agora", "há 3 min", "há 2h".
    static func ago(_ date: Date, now: Date) -> String {
        let minutes = Int(now.timeIntervalSince(date) / 60)
        if minutes < 1 { return "agora" }
        if minutes < 60 { return "há \(minutes) min" }
        return "há \(minutes / 60)h"
    }

    /// The same thresholds as the usage panel it came from: a warning from 75, and
    /// critical from 90. The kit moves the tabs to an account with room from
    /// 95, and off an account at its limit — 100 — to the next one in the
    /// order that still answers.
    enum Level: Equatable { case normal, attention, critical }

    static func level(_ percent: Double) -> Level {
        if percent >= 90 { return .critical }
        if percent >= 75 { return .attention }
        return .normal
    }
}

// MARK: - a warning put away

/// The footer's warning of tabs moved off their account without being asked (`keep ia sincronizar`), and its ×
/// (pedido de 04/12/2026: the yellow warnings of the footer get an × to put them away). The core says it every round
/// for an hour; put away, it stays away for as long as the core says the same episode — its `aviso_ate`, which every
/// move made anew changes — and the next one shows. Putting it away hides the words, never the cause: the tabs stay
/// where the core put them, and undoing it is what the words said.
struct FooterWarning: Equatable {
    /// What the core says now, and which episode it is.
    private(set) var text: String?
    private(set) var episode: String?
    /// The episode put away: kept across relaunches, in the app's defaults (`UsageMonitor`).
    var dismissed: String?

    /// The words to show: none, or none while they are the ones put away.
    var shown: String? { episode != nil && episode == dismissed ? nil : text }

    /// A round of the core: what it says, and until when (its episode). Without the mark (a core older than the
    /// app), the words are the episode.
    mutating func said(_ text: String?, until: Double?) {
        let words = text?.trimmingCharacters(in: .whitespacesAndNewlines)
        self.text = (words?.isEmpty ?? true) ? nil : words
        episode = self.text.map { words in until.map { String($0) } ?? words }
    }

    mutating func dismiss() { dismissed = episode }
}

// MARK: - a switch being turned

/// A footer switch turned, an account's or its Fable's (05/12/2026: the Fable switch seen saying "desligado" for
/// seconds after it was turned on). It shows what was pressed last until the core has answered every turn of it and a
/// reading asked after the last answer has come in: an earlier answer never puts back a later press, nor a reading of
/// before the answer what the core has just written. A refusal lets go at once: the lines say how things are. `nil`
/// in its place is a switch nobody is turning.
struct SwitchHold: Equatable {
    /// What was pressed last.
    private(set) var off: Bool
    /// Turns asked of the core and not answered yet.
    private var out = 0
    /// When the last turn was answered: a reading asked from then on shows the core's word.
    private var answeredAt: Date?

    /// Pressed: shown at once, one more turn out.
    static func turned(_ hold: SwitchHold?, off: Bool) -> SwitchHold {
        SwitchHold(off: off, out: (hold?.out ?? 0) + 1, answeredAt: nil)
    }

    /// A turn answered (`ok`) or refused, at `at`.
    static func answered(_ hold: SwitchHold?, ok: Bool, at: Date) -> SwitchHold? {
        guard var hold else { return nil }
        hold.out = max(0, hold.out - 1)
        guard hold.out == 0 else { return hold }
        guard ok else { return nil }
        hold.answeredAt = at
        return hold
    }

    /// A reading of the lines, asked at `askedAt`, has come in: once it is of after the last answer, it lets go.
    static func read(_ hold: SwitchHold?, askedAt: Date) -> SwitchHold? {
        guard let hold, hold.out == 0, let answeredAt = hold.answeredAt, askedAt >= answeredAt else { return hold }
        return nil
    }

    /// Whether the switch shows off: what was pressed, while held, or what the lines say.
    static func showsOff(_ hold: SwitchHold?, linesSay: Bool) -> Bool { hold?.off ?? linesSay }
}
