import AppKit
import SwiftUI

/// The "Tempo de 1%" buttons, the global one and each Claude account's: the rhythm reserve they set no longer weighs
/// (`RESERVA_DE_RITMO` in the core), so they stay off the footer. Desligado a pedido em 13/12; religar aqui.
private let showsPace = false

/// Every signed-in account's usage, for every window's footer — as the core
/// measures it (`keep ia uso`).
///
/// One for the app, not one per window: the answer is the same in all of
/// them. The core keeps the cadence and the pauses — five minutes between
/// readings of an account, sooner after a failure, a "Medir agora" at most
/// every 15 s, a service's "too many requests" waited out even by a click —
/// so asking it every minute costs the services nothing it would not have
/// spent anyway, and keeps a failure retried sooner than a success repeated.
///
/// Which accounts there are, and in what order, is watched apart from that:
/// a glance at the files every two seconds (`AIAccounts.signature`), which
/// reads nothing over the network, so that a login just made or an order
/// just changed shows at once — the core is then asked what it has without
/// asking any service, and only an account that is new is measured on the
/// spot.
///
/// The work is the poller's shape: the core runs off the main thread, one
/// question at a time, and only its answer is handed back to the main actor.
@MainActor
final class UsageMonitor: ObservableObject {
    static let shared = UsageMonitor()

    @Published private(set) var lines: [AccountUsage] = []
    /// The Gemini's line, under the accounts and outside their order.
    @Published private(set) var gemini: AccountUsage?
    @Published private(set) var minutesPerPercent: Int?
    private var paceAsOf = Date.distantPast
    /// A round somebody asked for is running.
    @Published private(set) var measuring = false
    /// Whether there is a `keep` to ask (the one inside the app). Without it
    /// there is no order to change and no login to open, and the footer
    /// offers neither.
    @Published private(set) var helperAvailable = false
    /// What the footer has to say for a moment: a change the core refused.
    @Published private(set) var notice: String?
    /// Tabs the core took off their account without being asked — a weekly
    /// cap, the order changed — with why and how to undo it; said for as long
    /// as the core says it (`keep ia sincronizar`, an hour), unless put away
    /// with its × (`warning`).
    @Published private(set) var accountWarning: String?
    /// What the core says of those tabs, and the episode put away.
    private var warning = FooterWarning()
    /// What the Jev can still spend, when this Mac has a key of its own for
    /// OpenRouter; nil when it has none, and the footer says nothing of it.
    @Published private(set) var jev: JevLine?
    private var jevDisconnectedAt = Date.distantPast
    /// The Jev's, the Ponytail's and the PR-Agent's switches; nil until the
    /// core has said, and a member nil when that one is not installed here.
    @Published private(set) var automation: Automation?
    /// The switches turned, by line: what was pressed shows until the core's word is read (`SwitchHold`).
    @Published private(set) var offPending: [String: SwitchHold] = [:]
    /// The same, for each account's Fable switch.
    @Published private(set) var fableOffPending: [String: SwitchHold] = [:]
    /// Accounts being deleted, by their key in the order: their trash has nothing to press until the core answers.
    @Published private(set) var removing: Set<String> = []

    private var timer: Timer?
    private var glance: Timer?
    private var inFlight = false
    /// A click that came while a question was out, owed a round of its own.
    private var clickPending = false
    /// The last time the phone asked for the logins to be read again (`keep ia uso --cache --reler`, its Tentar de
    /// novo), answered: one asked before this app started is not.
    private var rereadAsked = Date()
    /// A round of the due accounts owed when the question out lands.
    private var tickPending = false
    /// Accounts found while a question was out, owed a reading as soon as it
    /// lands.
    private var owed: Set<String> = []
    /// When each line first showed, and when the answer its figures came
    /// from was asked for. Answers overtake each other — a round of readings
    /// takes seconds, a look at what the core has takes a moment — and one
    /// asked for earlier is laid only over what is older than it: it neither
    /// takes away an account that showed after it was asked for, nor puts
    /// back figures a later answer replaced.
    private var arrived: [String: Date] = [:]
    private var figuresAsOf: [String: Date] = [:]

    /// The files the logins live in, as last read.
    private var signature: [String]?
    private var looking = false
    private var lookAgain = false
    /// The next look asks the core whether or not the files seem to have
    /// changed.
    private var rereading = false

    /// Moves of the order asked of the core and not yet answered.
    private var movesPending = 0
    /// The order being shown while the core catches up with the arrows — by
    /// line, first to last — and until when it holds against its answers.
    private var heldOrder: [String]?
    private var heldUntil = Date.distantPast
    /// One move at a time, in the order they were clicked: each is a step
    /// from wherever the one before left the order.
    private let orderQueue = DispatchQueue(label: "keep.usage.order", qos: .userInitiated)
    private var noticeTicket = 0

    nonisolated static let tick: TimeInterval = 60
    nonisolated static let glanceEvery: TimeInterval = 2
    /// How long an order shown ahead of the core is held against what it
    /// answers, after the last arrow. The core writes within a second; what
    /// this covers is an answer asked for just before it did.
    nonisolated static let holdFor: TimeInterval = 10

    private let environment = ProcessInfo.processInfo.environment

    /// Where the logins are watched. A test points this at a stand-in home,
    /// and the core is told the same (`KeepCLI.environment`), so the real
    /// logins are never opened.
    private var home: URL {
        KeepCLI.madeUpHome(environment).map { URL(fileURLWithPath: $0) }
            ?? FileManager.default.homeDirectoryForCurrentUser
    }

    func start() {
        guard timer == nil else { return }
        restore()
        helperAvailable = AIHelper.path != nil
        // What the core has first, then a round over it.
        look(thenMeasure: true)
        let timer = Timer(timeInterval: Self.tick, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.measure(clicked: false) }
        }
        // In the common modes as well, so a drag or an open menu does not
        // hold the next reading back.
        RunLoop.main.add(timer, forMode: .common)
        self.timer = timer
        let glance = Timer(timeInterval: Self.glanceEvery, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.look() }
        }
        RunLoop.main.add(glance, forMode: .common)
        self.glance = glance
    }

    /// The footer's refresh button: every account, now — within the core's reason (one such round in 15 s, never
    /// through a service's "too many requests"), which it says beside each account rather than here dropping the
    /// click: a click that changed nothing used to look like a footer that did not listen (10/12/2026).
    func measureNow() {
        guard !inFlight else {
            // Not dropped: run as soon as the question out lands.
            clickPending = true
            measuring = true
            return
        }
        measure(clicked: true)
    }

    // MARK: - which accounts, in what order

    /// A glance at the files the logins live in. Changed since the last one
    /// — a login added or renewed, the account the tabs run on switched,
    /// the order rewritten — the core is asked what it has, without asking
    /// any service, and whatever is new among the accounts measured now
    /// rather than at the next round.
    private func look(force: Bool = false, thenMeasure: Bool = false) {
        if force { rereading = true }
        guard !looking else {
            lookAgain = true
            return
        }
        looking = true
        let home = self.home
        let known = rereading ? nil : signature
        rereading = false
        DispatchQueue.global(qos: .utility).async { [weak self] in
            let now = AIAccounts.signature(home: home)
            let helper = AIHelper.path != nil
            // Asked once per change of the files, answered or not: a core
            // that fails is asked again at the next change or the next tick,
            // never every two seconds. A change of the Jev's files alone — a
            // decision it just made — asks only about the Jev.
            let asks = helper && now != known
            let isJev = { (part: String) in part.hasPrefix("jev ") }
            let isAuto = { (part: String) in part.hasPrefix("auto ") }
            let isAccount = { (part: String) in !isJev(part) && !isAuto(part) }
            let accountsChanged = known.map { $0.filter(isAccount) } != now.filter(isAccount)
            let jevChanged = known.map { $0.filter(isJev) } != now.filter(isJev)
            let autoChanged = known.map { $0.filter(isAuto) } != now.filter(isAuto)
            let askedAt = Date()
            let answer = asks && accountsChanged ? try? AIHelper.usage(.cached).get() : nil
            // The Jev as the core has it: a connection just made, a key gone,
            // or what a decision just spent, from the book.
            let credit = asks && jevChanged ? try? AIHelper.jev(.cached).get() : nil
            // The switches, from the files the Jev and the AIs read them in:
            // turned in a terminal (`jev auto desligar`, `/plugin`) as well.
            let automation = asks && autoChanged ? try? AIHelper.automation().get() : nil
            DispatchQueue.main.async {
                guard let self else { return }
                self.looking = false
                if self.helperAvailable != helper { self.helperAvailable = helper }
                if asks { self.signature = now }
                if let credit { self.adoptJev(credit.jev, askedAt: askedAt) }
                if let automation, self.switching == 0, automation != self.automation { self.automation = automation }
                if let answer {
                    let fresh = self.adopt(answer, askedAt: askedAt)
                    if !thenMeasure, !fresh.isEmpty {
                        Trace.log("usage", "found \(fresh.sorted().joined(separator: " ")); measuring now")
                        self.measure(clicked: false, only: fresh)
                    }
                }
                if thenMeasure { self.measure(clicked: false) }
                if self.lookAgain {
                    self.lookAgain = false
                    self.look()
                }
            }
        }
    }

    /// The accounts as the core had them when it was asked, at `askedAt`,
    /// each with what it last said — laid over what is shown only where the
    /// answer is the newer news. The ones that were not there before, or have
    /// just been given a token, are handed back, by the key the core knows
    /// them by: they are worth asking about now.
    @discardableResult
    private func adopt(_ usage: UsageAnswer, askedAt: Date) -> Set<String> {
        // The phone's Tentar de novo: read here, in this session, the only one that reads an unlocked Chaveiro (the
        // phone's SSH session sees it locked). The file it marks is one the glance watches, so this comes in seconds.
        if let asked = usage.relerPedido, asked > rereadAsked {
            rereadAsked = asked
            DispatchQueue.main.async { [weak self] in self?.measureNow() }
        }
        if askedAt >= paceAsOf {
            paceAsOf = askedAt
            if minutesPerPercent != usage.tempo1pct { minutesPerPercent = usage.tempo1pct }
            if gemini != usage.gemini { gemini = usage.gemini }
        }
        let answer = usage.linhas
        let previous = Dictionary(lines.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
        let answered = Set(answer.map(\.id))
        var merged = answer.map { line -> AccountUsage in
            guard let shown = previous[line.id], let asOf = figuresAsOf[line.id], asOf > askedAt
            else { return line }
            return shown
        }
        merged += lines.filter { !answered.contains($0.id) && (arrived[$0.id] ?? .distantPast) > askedAt }
        let now = Date()
        for line in merged where arrived[line.id] == nil { arrived[line.id] = now }
        for id in answered where (figuresAsOf[id] ?? .distantPast) <= askedAt { figuresAsOf[id] = askedAt }
        let kept = Set(merged.map(\.id))
        arrived = arrived.filter { kept.contains($0.key) }
        figuresAsOf = figuresAsOf.filter { kept.contains($0.key) }
        let next = holding(merged)
        if next != lines {
            lines = next
            remember()
        }
        release(readAt: askedAt)
        // Before the first answer there is nothing to tell new from old:
        // the round that follows it measures whatever is due.
        guard !previous.isEmpty else { return [] }
        return Set(next.compactMap { line in
            guard let before = previous[line.id] else { return line.account.order }
            return before.account.hasToken != true && line.account.hasToken == true
                ? line.account.order : nil
        })
    }

    /// The order being held, laid over lines the core answered: an order
    /// changed by the arrows is shown before the core has written it, and an
    /// answer asked for in between must not put it back as it was.
    private func holding(_ next: [AccountUsage]) -> [AccountUsage] {
        guard let held = heldOrder else { return next }
        var rank: [String: Int] = [:]
        for (place, id) in held.enumerated() where rank[id] == nil { rank[id] = place }
        let placed = next.filter { rank[$0.id] != nil }.sorted { rank[$0.id]! < rank[$1.id]! }
        return placed + next.filter { rank[$0.id] == nil }
    }

    /// One place up (`-1`) or down (`1`) the order of priority.
    ///
    /// Shown at once and asked of the core behind it, one move at a time: it
    /// writes the order, and the tabs that follow it move on its next round.
    /// What it refuses is taken back — the order is asked again as the core
    /// has it — and said.
    func move(_ line: AccountUsage, by step: Int) {
        guard helperAvailable, step != 0,
              let at = lines.firstIndex(where: { $0.id == line.id }),
              lines.indices.contains(at + step)
        else { return }
        let key = lines[at].account.order
        let up = step < 0
        var next = lines
        next.insert(next.remove(at: at), at: at + step)
        lines = next
        heldOrder = next.map(\.id)
        heldUntil = Date().addingTimeInterval(Self.holdFor)
        movesPending += 1
        quiet()
        Trace.log("ia", "order: \(key) \(up ? "up" : "down"), shown now as "
            + next.map(\.account.order).joined(separator: " "))
        orderQueue.async { [weak self] in
            let answer = AIHelper.moveOrder(key, up: up)
            DispatchQueue.main.async { self?.moved(key, answer) }
        }
        releaseLater()
    }

    private func moved(_ key: String, _ answer: Result<[String], AIHelper.Problem>) {
        movesPending -= 1
        switch answer {
        case .success(let order):
            Trace.log("ia", "order: the core has \(order.joined(separator: " "))")
        case .failure(let problem):
            Trace.log("ia", "order: \(key) refused (\(problem.reason ?? "?")): \(problem.detail)")
            // Taken back by asking the order as the core has it — which also
            // keeps whatever an earlier move did get through.
            heldOrder = nil
            say("Não deu para mudar a ordem: \(problem.detail)")
            look(force: true)
        }
        if movesPending == 0 { releaseLater() }
    }

    /// Stop holding the order once the last move is answered and the hold
    /// has run out, and ask what the core says: its word is the last.
    private func releaseLater() {
        let until = heldUntil
        let wait = max(0, until.timeIntervalSinceNow) + 0.05
        DispatchQueue.main.asyncAfter(deadline: .now() + wait) { [weak self] in
            guard let self, self.heldUntil == until, self.movesPending == 0, self.heldOrder != nil
            else { return }
            self.heldOrder = nil
            self.look(force: true)
        }
    }

    /// What the last round of `keep ia sincronizar` said of tabs that changed
    /// account without being asked, and until when (`aviso_ate`, the episode);
    /// nil takes it away.
    func warnOfAccounts(_ text: String?, until: Double?) {
        warning.said(text, until: until)
        showWarning()
    }

    /// The warning's ×: away until the core says another episode. Only the
    /// words go; the tabs stay where the core put them.
    func dismissAccountWarning() {
        guard warning.shown != nil else { return }
        warning.dismiss()
        Trace.log("usage", "aviso de troca de conta dispensado")
        rememberDismissed()
        showWarning()
    }

    private func showWarning() {
        if accountWarning != warning.shown { accountWarning = warning.shown }
    }

    /// The × of what the footer says for a moment: it goes now rather than in
    /// a few seconds, and nothing brings it back but something new to say.
    func dismissNotice() { quiet() }

    /// Something said in the footer for a few seconds.
    private func say(_ text: String) {
        noticeTicket += 1
        let ticket = noticeTicket
        notice = text
        DispatchQueue.main.asyncAfter(deadline: .now() + 12) { [weak self] in
            guard let self, self.noticeTicket == ticket else { return }
            self.notice = nil
        }
    }

    private func quiet() {
        noticeTicket += 1
        if notice != nil { notice = nil }
    }

    // MARK: - how much each has spent

    /// One question to the core: the accounts due (`clicked`: all of them,
    /// as "Medir agora"), or `only` these, by their keys, one after another.
    /// Its answer is laid onto the footer whole — the core keeps every
    /// reading, every failure and every pause.
    private func measure(clicked: Bool, only: Set<String>? = nil) {
        guard AIHelper.path != nil else { return }
        guard !inFlight else {
            if let only { owed.formUnion(only) } else if !clicked { tickPending = true }
            return
        }
        inFlight = true
        if clicked { measuring = true }
        let questions: [AIHelper.Measure] = only.map { $0.sorted().map { .only($0) } }
            ?? [clicked ? .now : .due]
        DispatchQueue.global(qos: .utility).async { [weak self] in
            var last: Result<UsageAnswer, AIHelper.Problem>?
            var credit: Result<JevAnswer, AIHelper.Problem>?
            var askedAt = Date()
            for question in questions {
                let started = Date()
                askedAt = started
                let answer = AIHelper.usage(question)
                let took = Int(Date().timeIntervalSince(started) * 1000)
                switch answer {
                case .success(let answer):
                    Trace.log("usage", "uso \(question.label): \(took)ms, "
                        + "\(answer.linhas.filter { $0.reading != nil }.count)/\(answer.linhas.count) lidas")
                case .failure(let problem):
                    Trace.log("usage", "uso \(question.label) falhou em \(took)ms: \(problem.detail)")
                }
                last = answer
            }
            // The Jev's credit is asked in the rounds of everybody's usage
            // and not in the ones for a login just made: the core keeps its
            // own cadence, as it does for the accounts.
            if only == nil {
                let started = Date()
                credit = AIHelper.jev(clicked ? .now : .due)
                let took = Int(Date().timeIntervalSince(started) * 1000)
                switch credit {
                case .success(let answer)?:
                    Trace.log("usage", "jev: \(took)ms, " + (answer.jev == nil ? "sem chave" : "lido"))
                case .failure(let problem)?:
                    Trace.log("usage", "jev falhou em \(took)ms: \(problem.detail)")
                case nil: break
                }
            }
            DispatchQueue.main.async {
                guard let self else { return }
                self.inFlight = false
                self.measuring = false
                if case .success(let answer)? = last { self.adopt(answer, askedAt: askedAt) }
                // The click asked for figures it did not get: why, rather than the old ones as if they were new.
                if clicked, case .failure(let problem)? = last { self.say("Não deu para medir agora: \(problem.detail)") }
                if case .success(let answer)? = credit { self.adoptJev(answer.jev, askedAt: askedAt) }
                if !self.owed.isEmpty {
                    let owed = self.owed
                    self.owed = []
                    self.measure(clicked: false, only: owed)
                } else if self.clickPending {
                    self.clickPending = false
                    self.measureNow()
                } else if self.tickPending {
                    self.tickPending = false
                    self.measure(clicked: false)
                }
            }
        }
    }

    /// Switches turned and not yet answered: the look of the files does not
    /// put back what they show meanwhile.
    private var switching = 0

    /// An account's switch, or (`fable`) its Fable's: off keeps it and its measuring, and no conversation outside
    /// Fable (or in Fable) uses it (the core moves the tabs off it). Shown at once, and held until the core's word is
    /// read (`SwitchHold`); what the core refuses is said.
    func setOff(_ line: AccountUsage, _ off: Bool, fable: Bool = false) {
        guard helperAvailable else { return }
        let key = line.account.order
        let id = line.id
        hold(id, fable: fable) { SwitchHold.turned($0, off: off) }
        Trace.log("ia", "conta: \(key) \(fable ? "fable " : "")\(off ? "desligar" : "ligar")")
        orderQueue.async { [weak self] in
            let answer = AIHelper.setAccountOff(key, off, fable: fable)
            let at = Date()
            DispatchQueue.main.async {
                guard let self else { return }
                if case .failure(let problem) = answer {
                    self.say("Não deu para \(off ? "desligar" : "ligar") \(fable ? "o Fable da" : "a") conta: \(problem.detail)")
                }
                self.hold(id, fable: fable) { SwitchHold.answered($0, ok: (try? answer.get()) != nil, at: at) }
                self.look(force: true)
            }
        }
    }

    private func hold(_ id: String, fable: Bool, _ change: (SwitchHold?) -> SwitchHold?) {
        if fable { fableOffPending[id] = change(fableOffPending[id]) } else { offPending[id] = change(offPending[id]) }
    }

    func setMinutesPerPercent(_ value: String, account: String?) {
        orderQueue.async { [weak self] in
            let answer = AIHelper.setMinutesPerPercent(value, account: account)
            DispatchQueue.main.async {
                if case .failure(let problem) = answer { self?.say("Não deu para ajustar o tempo de 1%: \(problem.detail)") }
                self?.look(force: true)
            }
        }
    }

    /// A reading asked at `askedAt` has come in: the switches whose turns were all answered before it show, from now
    /// on, what the core read.
    private func release(readAt askedAt: Date) {
        for id in offPending.keys where SwitchHold.read(offPending[id], askedAt: askedAt) == nil { offPending[id] = nil }
        for id in fableOffPending.keys where SwitchHold.read(fableOffPending[id], askedAt: askedAt) == nil {
            fableOffPending[id] = nil
        }
    }

    /// Delete an account, once the person said yes to the sheet that asked (`Session.askToRemoveAccount`): the core moves
    /// its tabs, takes its logins off this Mac and the account out of the order, and says so in a sentence, which the
    /// footer says. `last`: the yes was to it being the last of its service.
    func remove(_ key: String, last: Bool) {
        guard helperAvailable, !removing.contains(key) else { return }
        removing.insert(key)
        Trace.log("ia", "conta: \(key) excluir\(last ? " (a última)" : "")")
        say(key == "openrouter" ? "Apagando a chave do OpenRouter…" : "Excluindo a conta…")
        orderQueue.async { [weak self] in
            let answer = AIHelper.removeAccount(key, last: last)
            DispatchQueue.main.async {
                guard let self else { return }
                self.removing.remove(key)
                switch answer {
                case .success(let done):
                    if key == "openrouter" {
                        self.jevDisconnectedAt = Date()
                        self.adoptJev(nil, askedAt: self.jevDisconnectedAt)
                    }
                    Trace.log("ia", "conta: \(key) excluída: \(done)")
                    self.say(done.isEmpty ? "A conta saiu do Keep." : done)
                case .failure(let problem):
                    Trace.log("ia", "conta: \(key) não excluída (\(problem.reason ?? "?")): \(problem.detail)")
                    let action = key == "openrouter" ? "apagar a chave" : "excluir a conta"
                    self.say("Não deu para \(action): \(problem.detail)")
                }
                self.look(force: true)
            }
        }
    }

    /// Whether the account's switch shows on.
    func isOn(_ line: AccountUsage) -> Bool { !SwitchHold.showsOff(offPending[line.id], linesSay: line.account.off == true) }

    /// Whether the account's Fable switch shows on.
    func isFableOn(_ line: AccountUsage) -> Bool {
        !SwitchHold.showsOff(fableOffPending[line.id], linesSay: line.account.fableOff == true)
    }

    /// One switch of the footer, turned: shown at once, written by the core
    /// behind it. What the core refuses is taken back and said.
    func toggle(_ which: Automation.Switch) {
        guard helperAvailable, var next = automation, let on = next[which] else { return }
        next[which] = !on
        automation = next
        switching += 1
        quiet()
        Trace.log("ia", "automacao: \(which.rawValue) \(on ? "desligar" : "ligar")")
        orderQueue.async { [weak self] in
            let answer = AIHelper.automation(set: (which, !on))
            DispatchQueue.main.async {
                guard let self else { return }
                self.switching -= 1
                switch answer {
                case .success(let state):
                    if self.switching == 0 { self.automation = state }
                case .failure(let problem):
                    Trace.log("ia", "automacao: \(which.rawValue) recusado: \(problem.detail)")
                    self.say("Não deu para \(on ? "desligar" : "ligar") \(which.named): \(problem.detail)")
                    self.look(force: true)
                }
            }
        }
    }

    /// The Jev's line as the core had it: none when there is no key, which
    /// takes the line off the footer.
    private func adoptJev(_ line: JevLine?, askedAt: Date) {
        guard askedAt >= jevDisconnectedAt, line != jev else { return }
        jev = line
        rememberJev()
    }

    // MARK: - across relaunches

    /// The lines kept in the app's defaults — no token, only figures — so a
    /// relaunch shows the last figures at once, before the core has said
    /// anything. Not when a test points the monitor at a home of its own.
    ///
    /// In Foundation's own encoding, as it always was: the kit's priority
    /// script reads the footer from here (`usageFooterLines`).
    private var persists: Bool { KeepCLI.madeUpHome(environment) == nil }
    private static let linesKey = "usageFooterLines"
    private static let jevKey = "usageFooterJev"
    /// The episode of the warning put away: the moment the core gives it (`aviso_ate`), not its words.
    private static let dismissedKey = "usageFooterDismissedWarning"

    private func restore() {
        guard persists else { return }
        let defaults = UserDefaults.standard
        if let data = defaults.data(forKey: Self.linesKey),
           let saved = try? JSONDecoder().decode([AccountUsage].self, from: data) {
            lines = saved
        }
        if let data = defaults.data(forKey: Self.jevKey),
           let saved = try? JSONDecoder().decode(JevLine.self, from: data) {
            jev = saved
        }
        warning.dismissed = defaults.string(forKey: Self.dismissedKey)
    }

    private func rememberDismissed() {
        guard persists else { return }
        UserDefaults.standard.set(warning.dismissed, forKey: Self.dismissedKey)
    }

    private func rememberJev() {
        guard persists else { return }
        if let jev, let data = try? JSONEncoder().encode(jev) {
            UserDefaults.standard.set(data, forKey: Self.jevKey)
        } else {
            UserDefaults.standard.removeObject(forKey: Self.jevKey)
        }
    }

    private func remember() {
        guard persists else { return }
        if let data = try? JSONEncoder().encode(lines) {
            UserDefaults.standard.set(data, forKey: Self.linesKey)
        }
    }
}

// MARK: - the footer

/// The usage footer at the bottom of the sidebar: every signed-in account,
/// its windows as bars, and when each starts over.
///
/// Set apart by a rule and pinned under the list (DESIGN.md: "the footer is
/// set apart by a rule"), quiet until something is near its limit: the bars
/// are the ink of resting text, and only a window past 75% takes a colour —
/// amber, then red from 90, the thresholds of the usage panel this
/// mirrors. The figure is always written beside the bar, so the colour is
/// never the only thing saying it.
///
/// The accounts are listed in the order of priority, and — when there is a
/// `keep` to ask — each with its place in it, arrows to move one up or
/// down, and a "+" in the heading to sign in to another.
struct UsageFooter: View {
    @ObservedObject var monitor: UsageMonitor
    /// What is wrong in the person's config.lua, said here too (`LuaConfigWatcher`).
    @ObservedObject private var config = LuaConfigWatcher.shared
    /// This window's channel to the session: a login opened from here opens
    /// in the workspace this window is in.
    let dispatch: (Intent) -> Void
    var selectedAccount: String? = nil
    /// The account the selected tab runs on; following the order, the one
    /// the order gives it now.
    private var usedAccount: String? {
        selectedAccount == AIHelper.followOrder
            ? AIChoices.followed(in: monitor.lines)?.account.order : selectedAccount
    }
    /// Quiet at rest, legible under the pointer (PRODUCT.md).
    /// The terminal's zoom, which the footer's text follows as the sidebar's
    /// names do: at 100% it was too small to read, so it also sits a step up.
    @State private var zoom = GhosttyApp.shared.zoomLevel
    @State private var footerHeight: CGFloat?
    private var scale: CGFloat { CGFloat(zoom) * 1.2 * CGFloat(GhosttyApp.textBoost) }
    @State private var hoverFold = false
    @State private var hoverSkills = false
    @State private var hoverMeasure = false
    @State private var hoverArrow: String?
    /// Folded, it is one line per account. A convenience of this Mac's, so it
    /// lives in the app's defaults rather than in any window's record.
    @AppStorage("usageFooterFolded") private var folded = false
    @AppStorage("skillsFooterExpanded") private var skillsExpanded = false
    @Environment(\.sidebarInUse) private var inUse
    @Environment(\.colorScheme) private var scheme
    /// The window at rest, for the controls AppKit draws (see `RestingTone`).
    private var resting: Bool { !inUse && scheme == .dark }

    var body: some View {
        if monitor.lines.isEmpty && !monitor.helperAvailable && config.problem == nil {
            // No login found and nothing to sign in with: no footer, not an
            // empty box.
            Color.clear.frame(height: 0)
        } else {
            // Re-read the clock every ten seconds, so "4h10" keeps counting
            // down and "há 40 s" up between readings without anybody
            // publishing anything.
            // Keep the footer snug until the window is too short for it.
            TimelineView(.periodic(from: .now, by: 10)) { context in
                ScrollView {
                    footer(now: context.date)
                        .onGeometryChange(for: CGFloat.self, of: { $0.size.height }) { footerHeight = $0 }
                }
                .frame(maxHeight: footerHeight)
                .scrollBounceBehavior(.basedOnSize)
            }
            .onReceive(NotificationCenter.default.publisher(for: GhosttyApp.textSizeDidChange)) { _ in
                zoom = GhosttyApp.shared.zoomLevel
            }
        }
    }

    /// A tab's name's face and size: the footer writes in the sidebar's own text.
    private var numbers: Font { Font(GhosttyApp.shared.tabNameFont) }

    private func footer(now: Date) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            Rectangle()
                .fill(UsageInk.wash(0.08))
                .frame(height: 1)
            header
                .padding(.horizontal, 17)
                .padding(.top, 7)
                .padding(.bottom, folded ? 4 : 5)
            if let notice = monitor.notice {
                dismissable("notice", { monitor.dismissNotice() }) {
                    Text(notice)
                        .font(numbers)
                        .foregroundStyle(UsageInk.attention)
                        .lineLimit(6)
                        .fixedSize(horizontal: false, vertical: true)
                        .accessibilityIdentifier("usage-notice")
                }
            }
            if let warning = monitor.accountWarning {
                dismissable("account-warning", { monitor.dismissAccountWarning() }) {
                    // The words can be selected, so their name is on a group around them, never on them: on
                    // macOS 27 selectable words that carry a name ask themselves for it, forever, and the app
                    // dies of it as soon as an accessibility client reads them while they come or go.
                    VStack(alignment: .leading, spacing: 0) {
                        Text(warning)
                            .font(numbers)
                            .foregroundStyle(UsageInk.attention)
                            .lineLimit(8)
                            .fixedSize(horizontal: false, vertical: true)
                            .textSelection(.enabled)
                            .accessibilityIdentifier("usage-account-warning")
                    }
                    .accessibilityElement(children: .contain)
                    .accessibilityLabel("Troca de conta sem pedido")
                }
            }
            // What is wrong in config.lua, with the file and the line: here, never in a window (docs/lua.md).
            if let problem = config.problem {
                dismissable("config", { config.dismiss() }) {
                    // Named by a group around the words, as the warning above.
                    VStack(alignment: .leading, spacing: 0) {
                        Text(problem)
                            .font(numbers)
                            .foregroundStyle(UsageInk.attention)
                            .lineLimit(4)
                            .fixedSize(horizontal: false, vertical: true)
                            .textSelection(.enabled)
                            .accessibilityIdentifier("usage-config-problem")
                    }
                    .accessibilityElement(children: .contain)
                    .accessibilityLabel("Problema no config.lua")
                }
            }
            VStack(alignment: .leading, spacing: folded ? 3 : 8) {
                if showsPace, monitor.lines.contains(where: { $0.account.engine == .claude }) {
                    paceButton()
                }
                ForEach(Array(monitor.lines.enumerated()), id: \.element.id) { index, line in
                    if folded {
                        compact(line, at: index)
                    } else {
                        block(line, at: index, now: now)
                    }
                }
                if let gemini = monitor.gemini {
                    if folded {
                        compact(gemini, at: nil)
                    } else {
                        block(gemini, at: nil, now: now)
                    }
                }
                if monitor.jev != nil || monitor.automation?[.jev] != nil {
                    if folded {
                        jevCompact(monitor.jev)
                    } else {
                        jevBlock(monitor.jev, now: now)
                    }
                }
            }
            .padding(.horizontal, 17)
            // An account that moves in the order is seen to move: the
            // arrows' answer, in the footer's own time.
            .animation(.easeOut(duration: 0.18), value: monitor.lines.map(\.id))
            if monitor.helperAvailable { skills }
        }
        .padding(.bottom, 10)
        .animation(.easeOut(duration: 0.15), value: folded)
    }

    private var header: some View {
        HStack(spacing: 4) {
            Button {
                folded.toggle()
            } label: {
                HStack(spacing: 4) {
                    Image(systemName: "chevron.right")
                        .font(.system(size: 8 * scale, weight: .semibold))
                        .rotationEffect(.degrees(folded ? 0 : 90))
                    Text("Consumo de IA")
                        .font(numbers)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .foregroundStyle(hoverFold ? UsageInk.inkResting : UsageInk.inkFaint)
            .onHover { hoverFold = $0 }
            .accessibilityLabel("Consumo de IA")
            .help(folded ? "Mostrar as janelas de cada conta" : "Uma linha por conta")
            Spacer(minLength: 4)
            if monitor.helperAvailable {
                // Signing in is a menu — either AI, and the Jev's key on
                // OpenRouter — and the login itself is the core's: it opens
                // in a tab of this window's workspace.
                MenuGlyph(
                    symbol: "plus", pointSize: 9, weight: .semibold,
                    label: "Entrar em outra conta", identifier: "usage-signin",
                    help: "Entrar em outra conta",
                    resting: resting ? RestingTone.faint : UsageInk.faintColor,
                    lit: resting ? RestingTone.text : UsageInk.restingColor,
                    menu: {
                        AccountMenu.signIn(jevConnected: monitor.jev != nil) { service in
                            dispatch(.signIn(service))
                        }
                    })
                    .frame(width: 16 * scale, height: 14 * scale)
            }
            if monitor.measuring {
                Text("medindo…")
                    .font(numbers)
                    .foregroundStyle(UsageInk.inkFaint)
                    .accessibilityIdentifier("usage-measuring")
            }
            Button {
                monitor.measureNow()
            } label: {
                Image(systemName: "arrow.clockwise")
                    .font(.system(size: 9 * scale, weight: .semibold))
                    .frame(width: 16 * scale, height: 14 * scale)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .foregroundStyle(hoverMeasure ? UsageInk.inkResting : UsageInk.inkFaint)
            .onHover { hoverMeasure = $0 }
            .opacity(monitor.measuring ? 0.35 : 1)
            .help("Medir agora")
            .accessibilityLabel("Medir agora")
        }
        .foregroundStyle(UsageInk.inkFaint)
    }

    /// A yellow warning and its × (pedido de 04/12/2026): the × at the right of its first line, as faint as the
    /// arrows, sharp while the pointer is over the warning; pressed, the warning goes (`UsageMonitor` says until
    /// when). Colour stays the warning's: the × is ink, as every control of the footer.
    private func dismissable<Words: View>(_ name: String, _ dismiss: @escaping () -> Void,
                                          @ViewBuilder _ words: () -> Words) -> some View {
        let key = "dismiss \(name)"
        return HStack(alignment: .firstTextBaseline, spacing: 4) {
            words()
            Spacer(minLength: 0)
            Button(action: dismiss) {
                Image(systemName: "xmark")
                    .font(.system(size: 7.5 * scale, weight: .bold))
                    .frame(width: 12 * scale, height: 12 * scale)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .foregroundStyle(hoverArrow == key ? UsageInk.ink : UsageInk.inkFaint)
            .help("Dispensar aviso")
            .accessibilityLabel("Dispensar aviso")
            .accessibilityIdentifier("usage-dismiss-\(name)")
        }
        .onHover { inside in
            hoverArrow = inside ? key : (hoverArrow == key ? nil : hoverArrow)
        }
        .padding(.horizontal, 17)
        .padding(.bottom, 6)
    }

    /// "Claude · principal": the service and the order's name for the account.
    /// The service: what the row's number does not say. Never the order's
    /// own names for the accounts ("principal", "reserva"): an account is its
    /// place in this list (13/10/2026).
    private func title(_ line: AccountUsage) -> String { line.account.engine.title }

    /// "IA·2 · Claude": what the tabs call the account, for the tooltips.
    private func numbered(_ line: AccountUsage) -> String {
        let number = monitor.lines.firstIndex { $0.account.id == line.account.id }.map { $0 + 1 }
        return number.map { "\(AIChoices.name(number: $0)) · \(title(line))" } ?? title(line)
    }

    /// "2 · Claude · reserva": the same, after its place in the order, which
    /// is what the arrows beside it change. The place is written only when
    /// there is a `keep` to keep the order: without it the footer is
    /// as it always was.
    /// No place (`index` nil): the Gemini, which is not in the order.
    private func heading(_ text: String, _ line: AccountUsage, at index: Int?) -> Text {
        let name = Text(text).foregroundStyle(line.account.isUsed(by: usedAccount) ? UsageInk.ink : UsageInk.inkResting)
        guard monitor.helperAvailable, let index else { return name }
        return Text("\(index + 1) · ").foregroundStyle(UsageInk.inkFaint) + name
    }

    /// Claude's `✳` or Codex's `◆`, in the colours the sidebar marks their tabs with: which service the row is,
    /// folded too, where the row says only the login's name (pedido de 27/11/2026).
    private func engineMark(_ line: AccountUsage) -> some View {
        let program = line.account.engine.rawValue
        return Text(BusyMark.glyph(of: program))
            .font(numbers)
            .foregroundStyle(BusyMark.ink(of: program))
            .help(title(line))
            .accessibilityLabel(title(line))
            .accessibilityIdentifier("usage-engine-\(line.account.order)")
    }

    private func block(_ line: AccountUsage, at index: Int?, now: Date) -> some View {
        let stale = line.problem != nil
            || line.measuredAt.map { now.timeIntervalSince($0) > 15 * 60 } ?? true
        return VStack(alignment: .leading, spacing: 3) {
            HStack(spacing: 5) {
                HStack(spacing: 5) {
                    engineMark(line)
                    heading(title(line), line, at: index)
                        .font(numbers)
                        .lineLimit(1)
                        .truncationMode(.middle)
                        .accessibilityIdentifier("usage-heading-\(line.account.order)")
                    if line.account.isUsed(by: usedAccount) {
                        Circle()
                            .fill(UsageInk.live)
                            .frame(width: 5, height: 5)
                            .help("Conta usada nesta aba")
                            .accessibilityLabel("Conta usada nesta aba")
                            .accessibilityIdentifier("usage-active-\(line.account.order)")
                    }
                    if index != nil, line.account.email == nil { removeButton(line) }
                    Spacer(minLength: 0)
                }
                .help(accountHelp(line, now: now))
                arrows(line, at: index, switchHere: switchBar(line) == nil)
            }
            .keptWhole("account \(line.account.order)")

            // Which login this is, written out: the slot's name says which
            // one the order means, the address says which one the service does.
            // The trash beside it, unfolded only (pedido de 04/12/2026); without an address, beside the name.
            if let email = line.account.email {
                HStack(spacing: 5) {
                    Text(email)
                        .font(numbers)
                        .foregroundStyle(UsageInk.inkResting)
                        .lineLimit(1)
                        .truncationMode(.middle)
                        .help(accountHelp(line, now: now))
                        .accessibilityIdentifier("usage-email-\(line.account.order)")
                    removeButton(line)
                }
            }

            if let reading = line.reading {
                // The account's switch stands beside the bar of all its models, and a Claude account's Fable switch
                // beside its Fable bar, both in the switches' column (pedido de 02/12/2026); the other bars keep that
                // column empty, so the bars stay one length.
                let accountBar = index == nil ? nil : switchBar(line)
                ForEach(Array(UsageText.barOrder(reading.windows).enumerated()), id: \.offset) { n, window in
                    HStack(spacing: 5) {
                        bar(window, of: line, now: now)
                            .opacity(stale ? 0.55 : 1)
                        if accountBar != nil || index == nil {
                            if let index, window.label == accountBar {
                                accountSwitch(line, at: index)
                            } else if let index, window.label == "Fable", line.account.engine == .claude {
                                fableSwitch(line, at: index)
                            } else {
                                Color.clear.frame(width: 28, height: 1).accessibilityHidden(true)
                            }
                            Color.clear.frame(width: 24 * scale + 1, height: 1).accessibilityHidden(true)
                        }
                    }
                    .keptWhole("account \(line.account.order) bar \(n)")
                }
            }

            if showsPace, line.account.engine == .claude { paceButton(line) }
            if let note = note(line, now: now) {
                // Whole: the Chaveiro's warning is a sentence that says what to do (pedido de 11/12/2026).
                Text(note)
                    .font(numbers)
                    .foregroundStyle(line.atLimit ? UsageInk.critical : UsageInk.inkFaint)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if line.problem != nil || line.account.warning != nil {
                // The logins read again now, as the refresh button does; the warning goes when the reading works.
                Button("Tentar de novo") { monitor.measureNow() }
                    .font(numbers)
                    .buttonStyle(.link)
                    .accessibilityIdentifier("usage-retry-\(line.account.order)")
            }
        }
    }

    @ViewBuilder
    private func paceButton(_ line: AccountUsage? = nil) -> some View {
        if let global = monitor.minutesPerPercent, monitor.helperAvailable {
            let own = line?.account.minutesPerPercent
            let value = own ?? global
            let title = line.map { "Tempo de 1% da \(numbered($0))" } ?? "Tempo de 1% do Claude"
            let formatted = value.formatted(.number.locale(Locale(identifier: "pt_BR")))
            let suffix = line != nil && own == nil ? " (global)" : ""
            Button {
                guard let window = NSApp.keyWindow else { return }
                let alert = NSAlert()
                alert.messageText = title
                alert.informativeText = "Tempo para gastar 1% da semana. Digite minutos (120) ou horas e minutos (1h30). Zero desliga a reserva."
                let field = NSTextField(string: String(value))
                field.frame = NSRect(x: 0, y: 0, width: 140, height: 22)
                field.setAccessibilityLabel("Tempo de 1% (minutos)")
                field.setAccessibilityIdentifier("usage-pace-value")
                alert.accessoryView = field
                alert.addButton(withTitle: "Guardar")
                alert.addButton(withTitle: "Cancelar").keyEquivalent = "\u{1b}"
                alert.addButton(withTitle: line == nil ? "Usar padrão" : "Herdar global")
                LooseSheet.begin(alert, on: window, first: field) { response in
                    if response == .alertFirstButtonReturn {
                        monitor.setMinutesPerPercent(field.stringValue, account: line?.account.order)
                    } else if response == .alertThirdButtonReturn {
                        monitor.setMinutesPerPercent("padrao", account: line?.account.order)
                    }
                }
            } label: {
                Text("\(line == nil ? title : "Tempo de 1%") · \(formatted) min\(suffix)")
                    .font(numbers)
            }
            .buttonStyle(.plain)
            .foregroundStyle(UsageInk.inkResting)
            .help("Ajustar \(title.lowercased())")
            .accessibilityIdentifier("usage-pace-\(line?.account.order ?? "global")")
        }
    }

    /// ▲ and ▼: one place up or down the order of priority. The first
    /// has nowhere up to go and the last nowhere down, and each keeps the
    /// other's place, so the arrows stand in one column.
    ///
    /// Beside the line rather than part of it: the folded line is one element
    /// to the accessibility tree, and anything inside it could not be pressed.
    @ViewBuilder
    private func arrows(_ line: AccountUsage, at index: Int?, switchHere: Bool = true) -> some View {
        if monitor.helperAvailable, index == nil {
            // Nothing to switch or move, and the figures still in their column.
            Color.clear.frame(width: 28, height: 1).accessibilityHidden(true)
            Color.clear.frame(width: 24 * scale + 1, height: 1).accessibilityHidden(true)
        } else if monitor.helperAvailable, let index {
            if switchHere {
                accountSwitch(line, at: index)
            } else {
                // Its place kept, so the arrows stand in their column.
                Color.clear.frame(width: 28, height: 1).accessibilityHidden(true)
            }
            HStack(spacing: 1) {
                arrow(line, up: true, shown: index > 0)
                arrow(line, up: false, shown: index < monitor.lines.count - 1)
            }
        }
    }

    /// The account's trash: deleting it from the Keep — its logins on this Mac, its place in the order — is asked
    /// first, in a sheet on this window that names it and says what goes and where its tabs go (pedido de
    /// 04/12/2026: "era pra ter um botão para excluir com um popup de confirmação"). Unfolded only, beside the
    /// address; as faint as the arrows, red under the pointer; while the core is deleting it, nothing to press.
    @ViewBuilder
    private func removeButton(_ line: AccountUsage) -> some View {
        if monitor.helperAvailable {
            removeButton(line.account.order, label: "Excluir \(numbered(line))", help: "Excluir esta conta do Keep")
        }
    }

    private func removeButton(_ account: String, label: String, help: String) -> some View {
        let key = "remove \(account)"
        let busy = monitor.removing.contains(account)
        return Button {
            dispatch(.removeAccount(account))
        } label: {
            Image(systemName: "trash")
                .font(.system(size: 7.5 * scale, weight: .semibold))
                .frame(width: 12 * scale, height: 12 * scale)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .foregroundStyle(hoverArrow == key && !busy ? UsageInk.critical : UsageInk.inkFaint)
        .onHover { inside in
            hoverArrow = inside ? key : (hoverArrow == key ? nil : hoverArrow)
        }
        .opacity(busy ? 0.35 : 1)
        .disabled(busy)
        .help(help)
        .accessibilityLabel(label)
        .accessibilityIdentifier("usage-remove-\(account)")
    }

    /// The bar the account's switch stands beside, unfolded: the weekly one of all its models ("7d"), else the
    /// first that is not Fable's; nil without one (the switch stays by the name) or without the core.
    private func switchBar(_ line: AccountUsage) -> String? {
        guard monitor.helperAvailable else { return nil }
        let bars = (line.reading?.windows ?? []).map(\.label).filter { $0 != "Fable" }
        return bars.contains("7d") ? "7d" : bars.first
    }

    /// The account's switch, as the Jev's: off, no conversation uses it, and its use is still measured.
    private func accountSwitch(_ line: AccountUsage, at index: Int) -> some View {
            accountToggle(Binding(get: { monitor.isOn(line) }, set: { monitor.setOff(line, !$0) }))
                // A Claude account's is for the models other than Fable, which has its own beside its bar.
                .help(monitor.isOn(line)
                    ? "Ligada: as conversas\(outsideFable(line)) a usam. Desligar mantém a conta e a medição, e nenhuma conversa\(outsideFable(line)) a usa"
                    : "Desligada: nenhuma conversa\(outsideFable(line)) a usa; o consumo segue medido. Ligar a devolve à fila")
                .accessibilityLabel("Conta \(title(line)) \(index + 1)")
                .accessibilityValue(monitor.isOn(line) ? "ligada" : "desligada")
                .accessibilityIdentifier("usage-switch-\(line.account.order)")
    }

    private func accountToggle(_ on: Binding<Bool>) -> some View {
        Toggle("", isOn: on)
            .labelsHidden()
            .toggleStyle(BlueSwitch())
            .scaleEffect(0.75)
            .frame(width: 28, height: 13)
    }

    private func outsideFable(_ line: AccountUsage) -> String { line.account.engine == .claude ? " fora do Fable" : "" }

    /// The account's Fable switch: off, no conversation in Fable uses the account, and its use is still measured.
    private func fableSwitch(_ line: AccountUsage, at index: Int) -> some View {
        let on = monitor.isFableOn(line)
        return Toggle("", isOn: Binding(get: { monitor.isFableOn(line) }, set: { monitor.setOff(line, !$0, fable: true) }))
            .labelsHidden()
            .toggleStyle(BlueSwitch())
            .scaleEffect(0.75)
            .frame(width: 28, height: 13)
            .help(on
                ? "Fable ligado nesta conta: as conversas no Fable a usam. Desligar mantém a medição, e nenhuma conversa no Fable a usa"
                : "Fable desligado nesta conta: nenhuma conversa no Fable a usa; o consumo segue medido. Ligar o devolve à fila")
            .accessibilityLabel("Fable da conta \(title(line)) \(index + 1)")
            .accessibilityValue(on ? "ligado" : "desligado")
            .accessibilityIdentifier("usage-fable-switch-\(line.account.order)")
    }

    private func arrow(_ line: AccountUsage, up: Bool, shown: Bool) -> some View {
        let key = "\(up ? "up" : "down") \(line.id)"
        return Button {
            monitor.move(line, by: up ? -1 : 1)
        } label: {
            Image(systemName: up ? "chevron.up" : "chevron.down")
                .font(.system(size: 7.5 * scale, weight: .bold))
                .frame(width: 12 * scale, height: 12 * scale)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .foregroundStyle(hoverArrow == key ? UsageInk.inkResting : UsageInk.inkFaint)
        .onHover { inside in
            hoverArrow = inside ? key : (hoverArrow == key ? nil : hoverArrow)
        }
        .help(up ? "Subir na ordem de prioridade" : "Descer na ordem de prioridade")
        // By the name the tabs know the account by ("IA·2 · Claude"): every Claude account is not "Claude".
        .accessibilityLabel("\(up ? "Subir" : "Descer") \(numbered(line))")
        .accessibilityIdentifier("usage-\(up ? "up" : "down")-\(line.account.order)")
        .opacity(shown ? 1 : 0)
        .allowsHitTesting(shown)
        .accessibilityHidden(!shown)
    }

    private func bar(_ window: UsageWindow, of line: AccountUsage, now: Date) -> some View {
        let level = UsageText.level(window.percent)
        let until = UsageText.until(window.resetsAt, now: now)
        return HStack(spacing: 6) {
            Text(window.label)
                .font(numbers)
                .foregroundStyle(UsageInk.inkResting)
                .lineLimit(1)
                // The middle: an additional limit's label ends in the window
                // ("… 5h", "… 7d") that tells two of them apart.
                .truncationMode(.middle)
                .frame(width: 34 * scale, alignment: .leading)
            GeometryReader { space in
                ZStack(alignment: .leading) {
                    Capsule().fill(UsageInk.wash(0.12))
                    Capsule()
                        .fill(UsageInk.fill(level))
                        .frame(width: max(2, space.size.width * min(window.percent, 100) / 100))
                }
            }
            .frame(height: 4)
            Text(UsageText.percent(window.percent))
                .font(numbers)
                .monospacedDigit()
                .foregroundStyle(level == .normal ? UsageInk.inkResting : UsageInk.fill(level))
                .frame(width: 34 * scale, alignment: .trailing)
            Text(until ?? "")
                .font(numbers)
                .foregroundStyle(UsageInk.inkFaint)
                .lineLimit(1)
                .frame(width: 40 * scale, alignment: .trailing)
        }
        .frame(height: 16 * scale)
        .help(barHelp(window, now: now))
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(
            "\(numbered(line)) \(window.label) \(UsageText.percent(window.percent))"
                + (until.map { " reinicia em \($0)" } ?? ""))
        .accessibilityIdentifier("usage-bar-\(line.account.order)-\(window.label)")
    }

    /// Folded: the account — by its address, which is what tells two logins
    /// of one service apart — and the figures of its first two windows, each
    /// in its own colour: one amber figure must not paint its calm neighbour.
    private func compact(_ line: AccountUsage, at index: Int?) -> some View {
        // Only the 5h (when the account has it) and the weekly: Fable's window is on the unfolded account (pedido de
        // 22/12/2026; barOrder put it before the weekly and the folded row showed "5h · Fable").
        let windows = (line.reading?.windows ?? []).filter { $0.label == "5h" || $0.label == "7d" }
        let figures = windows.map { UsageText.percent($0.percent) }.joined(separator: " · ")
        // The address's own part, before the @: it is what tells the logins
        // apart, and it fits a row at any zoom. The whole address, and the
        // service, are in the tooltip.
        let name = line.account.email.map { String($0.split(separator: "@").first ?? Substring($0)) }
            ?? title(line)
        // An old reading, or one a failure kept, is not shown as new: faded, as unfolded, with its age beside it
        // (pedido de 10/12/2026).
        let now = Date()
        let stale = line.problem != nil || line.measuredAt.map { now.timeIntervalSince($0) > 15 * 60 } ?? true
        return HStack(spacing: 5) {
            HStack(spacing: 5) {
                engineMark(line)
                heading(name, line, at: index)
                    .font(numbers)
                    .lineLimit(1)
                    .truncationMode(.tail)
                Spacer(minLength: 4)
                compactFigures(windows)
                    .font(numbers)
                    .monospacedDigit()
                    .lineLimit(1)
                    .opacity(stale ? 0.55 : 1)
                    .layoutPriority(1)
            }
            .frame(height: 16 * scale)
            .help(([numbered(line)] + [line.account.email].compactMap { $0 }
                + windows.map { "\($0.title): \(UsageText.percent($0.percent))" }
                + [age(line), line.problem].compactMap { $0 })
                .joined(separator: "\n"))
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(["\(line.account.engine.title) \(name) \(figures)", age(line), line.problem]
                .compactMap { $0 }.joined(separator: ", "))
            if stale, let at = line.measuredAt {
                Text(UsageText.ago(at, now: now))
                    .font(numbers)
                    .monospacedDigit()
                    .foregroundStyle(UsageInk.inkFaint)
                    .lineLimit(1)
                    .fixedSize()
                    .accessibilityIdentifier("usage-age-\(line.account.order)")
            }
            arrows(line, at: index)
        }
        // The account's line is never cut: name, figures, switch and arrows, whole.
        .keptWhole("account \(line.account.order) folded")
    }

    /// "Medido há 3 min": the folded line's figures' age, in its tooltip and to the accessibility tree.
    private func age(_ line: AccountUsage) -> String? {
        line.measuredAt.map { "Medido \(UsageText.ago($0, now: Date()))" }
    }

    private func compactFigures(_ windows: [UsageWindow]) -> Text {
        guard !windows.isEmpty else { return Text("—").foregroundStyle(UsageInk.inkFaint) }
        var text = Text("")
        for (index, window) in windows.enumerated() {
            if index > 0 { text = text + Text(" · ").foregroundStyle(UsageInk.inkFaint) }
            let level = UsageText.level(window.percent)
            text = text + Text(UsageText.percent(window.percent))
                .foregroundStyle(level == .normal ? UsageInk.inkResting : UsageInk.fill(level))
        }
        return text
    }

    // MARK: - Skills

    private var skills: some View {
        VStack(alignment: .leading, spacing: 4) {
            Rectangle()
                .fill(UsageInk.wash(0.08))
                .frame(height: 1)
            VStack(alignment: .leading, spacing: 4) {
                Button {
                    skillsExpanded.toggle()
                } label: {
                    HStack(spacing: 4) {
                        Image(systemName: "chevron.right")
                            .font(.system(size: 8 * scale, weight: .semibold))
                            .rotationEffect(.degrees(skillsExpanded ? 90 : 0))
                            .accessibilityHidden(true)
                        Text("Skills").font(numbers)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .foregroundStyle(hoverSkills ? UsageInk.inkResting : UsageInk.inkFaint)
                .onHover { hoverSkills = $0 }
                .accessibilityValue(skillsExpanded ? "expandida" : "recolhida")
                .accessibilityIdentifier("usage-skills")
                if skillsExpanded, let automation = monitor.automation {
                    LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 8, alignment: .leading),
                                             count: 2), alignment: .leading, spacing: 4) {
                        // The Fechar abas is the Keep's own, not a skill to switch (pedido de 13/12/2026): it stays off
                        // the grid, `keep ia automacao fechar-abas` and the person's exceptions as they are.
                        ForEach(Automation.Switch.allCases.filter { $0 != .jev && $0 != .fecharAbas && automation[$0] != nil }, id: \.self) { which in
                            if let on = automation[which] { switchButton(which, on: on) }
                        }
                    }
                }
            }
            .padding(.horizontal, 17)
        }
        .padding(.top, 6)
    }

    private func switchHelp(_ which: Automation.Switch, on: Bool) -> String {
        switch which {
        case .jev:
            return on
                ? "Jev ligado: escolhe modelo, esforço e Ponytail a cada mensagem do Claude e do Codex, e responde as perguntas de decisão"
                : "Jev desligado: as mensagens e as perguntas seguem sem ele, e o consumo segue medido"
        case .ponytail:
            return on
                ? "Ponytail ligado no Claude e no Codex: entra quando o Jev decide ou quando a própria IA o chama"
                : "Ponytail desligado: nem o Jev nem as IAs o usam"
        case .prAgent:
            return on
                ? "PR Agent ligado no Claude e no Codex: revisa o PR antes do merge, pela assinatura do Claude"
                : "PR Agent desligado: as IAs não revisam com ele"
        case .impeccable:
            return on
                ? "Impeccable ligado: critica, audita e acerta as telas que a IA faz, e confere cada arquivo de tela editado"
                : "Impeccable desligado: a IA faz as telas sem ele"
        case .seguranca:
            return on
                ? "Segurança ligada no Claude e no Codex: orienta em segurança; a auditoria completa só roda quando você pede"
                : "Segurança desligada: as IAs não têm a skill de auditoria"
        case .engenharia:
            return on
                ? "Engenharia ligada no Claude e no Codex: diagnóstico com teste vermelho antes da hipótese, e TDD sem teste que passa sempre"
                : "Engenharia desligada: as IAs não têm as skills de diagnóstico e TDD"
        case .fecharAbas:
            return on
                ? "Fechar abas ligado: a aba que terminou e ficou parada 3 min fecha sozinha quando o Jev confirma que nada ficou pendente; ⇧⌘T a traz de volta no primeiro minuto"
                : "Fechar abas desligado: a aba que terminou fica aberta, e a aba geral recebe o aviso para conferir"
        }
    }

    private func switchButton(_ which: Automation.Switch, on: Bool) -> some View {
        Toggle(isOn: Binding(get: { on }, set: { _ in monitor.toggle(which) })) {
            Text(which.title)
                .font(numbers)
                .fixedSize(horizontal: false, vertical: true)
                .foregroundStyle(on ? UsageInk.inkResting : UsageInk.inkFaint)
        }
        .toggleStyle(BlueSwitch())
        .fixedSize(horizontal: false, vertical: true)
        .help(switchHelp(which, on: on))
        .accessibilityLabel(which.title)
        .accessibilityValue(on ? "ligado" : "desligado")
        .accessibilityIdentifier("automation-\(which.rawValue)")
    }

    // MARK: - the Jev's credit

    @ViewBuilder
    private func jevSwitch() -> some View {
        if let on = monitor.automation?[.jev] {
            accountToggle(Binding(get: { on }, set: { _ in monitor.toggle(.jev) }))
                .help(switchHelp(.jev, on: on))
                .accessibilityLabel("Jev OpenRouter")
                .accessibilityValue(on ? "ligado" : "desligado")
                .accessibilityIdentifier("usage-switch-jev")
            // Leave the accounts' arrows' column empty.
            Color.clear.frame(width: 24 * scale + 1, height: 1).accessibilityHidden(true)
        }
    }

    private let jevNoKey = "Sem chave. No menu + do Consumo de IA, escolha Conectar o Jev ao OpenRouter…"

    private func jevHeading(_ title: String, connected: Bool) -> some View {
        HStack(spacing: 5) {
            Text("⇄").accessibilityHidden(true)
            Text(title)
                .accessibilityIdentifier("usage-heading-jev")
                .foregroundStyle(monitor.automation?[.jev] == false ? UsageInk.inkFaint : UsageInk.inkResting)
            if !connected {
                Text("sem chave").foregroundStyle(UsageInk.inkFaint)
            }
        }
        .font(numbers)
        .lineLimit(1)
    }

    private func jevBlock(_ jev: JevLine?, now: Date) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            HStack(spacing: 5) {
                jevHeading("Jev", connected: jev != nil)
                    .help(jev.map { jevHelp($0, now: now) } ?? jevNoKey)
                Spacer(minLength: 0)
                if jev == nil { jevSwitch() }
            }
            .keptWhole("jev")
            if let jev {
                HStack(spacing: 5) {
                    Text("OpenRouter")
                        .font(numbers)
                        .foregroundStyle(UsageInk.inkResting)
                        .help(jevHelp(jev, now: now))
                        .accessibilityIdentifier("usage-provider-jev")
                    if monitor.helperAvailable {
                        removeButton("openrouter", label: "Apagar a chave do OpenRouter", help: "Desconectar o Jev deste computador")
                    }
                }
                let stale = jev.problem != nil
                    || jev.measuredAt.map { now.timeIntervalSince($0) > 15 * 60 } ?? true
                Grid(alignment: .leading, horizontalSpacing: 5, verticalSpacing: 3) {
                    GridRow {
                        jevSpending(jev, stale: stale)
                        HStack(spacing: 5) { jevSwitch() }
                            .gridCellAnchor(.trailing)
                    }
                    GridRow {
                        jevBalance(jev, stale: stale)
                        Button {
                            NSWorkspace.shared.open(openRouterCreditsURL)
                        } label: {
                            Text("Pôr Crédito")
                                .font(numbers)
                                .foregroundStyle(Color(nsColor: .linkColor))
                                .fixedSize()
                        }
                        .buttonStyle(.plain)
                        .help("Abre a página de créditos do OpenRouter")
                        .accessibilityIdentifier("usage-jev-credit")
                    }
                }
                .keptWhole("jev valores")
                if let note = jevNote(jev, now: now) {
                    Text(note)
                        .font(numbers)
                        .foregroundStyle(UsageInk.inkFaint)
                        .lineLimit(3)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
        }
    }

    private func jevCompact(_ jev: JevLine?) -> some View {
        HStack(spacing: 5) {
            jevHeading("Jev · OpenRouter", connected: jev != nil)
                .help(jev == nil ? jevNoKey : "Jev · OpenRouter")
            Spacer(minLength: 4)
            if let jev {
                let spending = jev.spendingText ?? "Gasto em 30 dias: indisponível"
                Text(jev.spent30d.map { UsageText.money($0, jev.cambio) } ?? "—")
                    .font(numbers)
                    .monospacedDigit()
                    .foregroundStyle(UsageInk.inkResting)
                    .fixedSize()
                    .help(spending)
                    .accessibilityLabel(spending)
                    .accessibilityIdentifier("usage-jev-compact-spending")
            }
            jevSwitch()
        }
        .frame(height: 16 * scale)
        .keptWhole("jev folded")
    }

    private func jevSpending(_ jev: JevLine, stale: Bool) -> some View {
        let level = UsageText.level((jev.spendingFraction ?? 0) * 100)
        return HStack(spacing: 6) {
            Text("Gasto em 30 dias").fixedSize().accessibilityHidden(true)
            GeometryReader { space in
                if let fraction = jev.spendingFraction {
                    ZStack(alignment: .leading) {
                        Capsule().fill(UsageInk.wash(0.12))
                        if fraction > 0 {
                            Capsule().fill(UsageInk.fill(level)).frame(width: max(2, space.size.width * fraction))
                        }
                    }
                }
            }
            .frame(minWidth: 8 * scale)
            .frame(height: 4)
            .accessibilityHidden(true)
            Text(jev.spent30d.map { UsageText.money($0, jev.cambio) } ?? "—")
                .monospacedDigit()
                .fixedSize()
                .accessibilityLabel(jev.spendingText ?? "Gasto em 30 dias: indisponível")
                .accessibilityIdentifier("usage-jev-spending")
        }
        .font(numbers)
        .foregroundStyle(UsageInk.inkResting)
        .opacity(stale ? 0.55 : 1)
        .help("Gasto em 30 dias do Keep desta máquina. A barra compara o valor ao teto da chave ou ao crédito comprado.")
    }

    private func jevBalance(_ jev: JevLine, stale: Bool) -> some View {
        let figure = jev.credit.map { UsageText.money($0.accountLeft, jev.cambio) }
        let level = UsageText.level(jev.credit.map { max($0.accountPercent, $0.keyPercent ?? 0) } ?? 0)
        return HStack(spacing: 6) {
            Text("Saldo")
                .foregroundStyle(UsageInk.inkResting)
                .accessibilityIdentifier("usage-jev-balance-label")
            Spacer(minLength: 0)
            Text(figure ?? "—")
                .monospacedDigit()
                .fixedSize()
                .foregroundStyle(level == .normal ? UsageInk.inkResting : UsageInk.fill(level))
                .opacity(stale ? 0.55 : 1)
                .accessibilityLabel(figure.map { "Jev saldo: restam \($0)" } ?? "Jev saldo: indisponível")
                .accessibilityIdentifier("usage-jev-balance")
        }
        .font(numbers)
    }

    private func jevNote(_ jev: JevLine, now: Date) -> String? {
        var parts: [String] = []
        if let problem = jev.problem {
            parts.append(problem)
        } else if jev.credit == nil {
            parts.append("medindo…")
        }
        if let at = jev.measuredAt, now.timeIntervalSince(at) > 15 * 60 {
            parts.append("medido \(UsageText.ago(at, now: now))")
        }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }

    /// Every spending here is the Keep's alone (its key's and its book's); the account appears only as a balance.
    private func jevHelp(_ jev: JevLine, now: Date) -> String {
        var lines = ["Jev no OpenRouter: o gasto é só o do Keep desta máquina; o saldo é o da conta"]
        // In reais, the dollars beside (the OpenRouter's own figure); in dollars only, without a PTAX yet.
        let money = { (usd: Double) in
            jev.cambio.map { "\(UsageText.money(usd, $0)) (\(UsageText.dollars(usd)))" } ?? UsageText.dollars(usd)
        }
        if let credit = jev.credit {
            if let used = credit.keyUsed {
                let scale = credit.keyLimit.map { " de \(money($0)) do teto da chave" }
                lines.append("Gasto do Keep: \(money(used))" + (scale ?? " desde que a chave do Keep foi criada"))
            }
            if let today = credit.usedToday { lines.append("Gasto do Keep hoje: \(money(today))") }
            if let month = credit.usedThisMonth { lines.append("Gasto do Keep no mês: \(money(month))") }
        }
        if let spent = jev.spent30d { lines.append("Gasto do Keep em 30 dias: \(money(spent))") }
        if let credit = jev.credit {
            lines.append("Saldo da conta: \(money(credit.accountLeft)) de \(money(credit.total)) comprados")
            if credit.keyLimit != nil { lines.append("Pode gastar ainda: \(money(credit.available))") }
        }
        if let pending = jev.pending, pending > 0 {
            lines.append("Inclui \(money(pending)) de decisões desta máquina que o OpenRouter ainda não contou")
        }
        lines.append(jev.cambio?.help ?? "Sem a PTAX ainda: valores em dólares até a primeira cotação")
        if let at = jev.measuredAt { lines.append("Medido \(UsageText.ago(at, now: now))") }
        return lines.joined(separator: "\n")
    }

    private func note(_ line: AccountUsage, now: Date) -> String? {
        var parts: [String] = []
        if line.atLimit {
            parts.append("no limite")
        } else if let reserved = line.reservedNote {
            parts.append(reserved)
        }
        if let warning = line.account.warning { parts.append(warning) }
        if let problem = line.problem {
            parts.append(problem)
        } else if line.reading == nil {
            parts.append("medindo…")
        }
        // Every reading says how old it is: one late, or kept through a failure, shows it (10/12/2026).
        if let at = line.measuredAt { parts.append("medido \(UsageText.ago(at, now: now))") }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }

    private func accountHelp(_ line: AccountUsage, now: Date) -> String {
        var lines: [String] = []
        lines.append(numbered(line))
        if let email = line.account.email { lines.append(email) }
        if let plan = line.account.plan { lines.append("Plano \(plan)") }
        if line.account.isUsed(by: usedAccount) {
            lines.append("Conta usada nesta aba")
        }
        if let at = line.measuredAt { lines.append("Medido \(UsageText.ago(at, now: now))") }
        return lines.joined(separator: "\n")
    }

    private func barHelp(_ window: UsageWindow, now: Date) -> String {
        var text = "\(window.title): \(UsageText.percent(window.percent)) usados"
        if let resets = window.resetsAt {
            text += "\nReinicia \(UsageText.moment(resets, now: now))"
        }
        return text
    }
}

/// A switch drawn here, in the sidebar's blue (`RestingTone.blue`) whether
/// or not the window is the one in use. AppKit's own greys an accent switch
/// in a window that is not key, tint and active state notwithstanding (seen
/// on 17/11/2026), and the state is what these are read for at a glance.
/// The mini switch's measure, a 35 × 16 track and a 20 × 13 knob, whatever
/// the names' size, as AppKit's kept it.
private struct BlueSwitch: ToggleStyle {
    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: 6) {
            configuration.label
            ZStack(alignment: configuration.isOn ? .trailing : .leading) {
                Capsule(style: .continuous)
                    .fill(configuration.isOn ? AnyShapeStyle(Color(nsColor: RestingTone.blue))
                        : AnyShapeStyle(UsageInk.wash(0.14)))
                Capsule(style: .continuous)
                    .fill(Color(white: 0.9))
                    .shadow(color: .black.opacity(0.25), radius: 0.5, y: 0.5)
                    .frame(width: 20, height: 13)
                    .padding(.horizontal, 1.5)
            }
            .frame(width: 35, height: 16)
            .animation(.easeOut(duration: 0.15), value: configuration.isOn)
        }
        .contentShape(Rectangle())
        .onTapGesture { configuration.isOn.toggle() }
        // Tab and Space, as AppKit's switch had (with keyboard navigation on).
        .focusable(interactions: .activate)
        .onKeyPress(.space) { configuration.isOn.toggle(); return .handled }
    }
}

/// The footer's inks: the sidebar's own (`Palette` in WorkspaceSidebar.swift,
/// private to that file), and the two warning hues it lacks. Same values, so
/// the footer's text sits with the list's.
enum UsageInk {
    private static func inkColor(dark: CGFloat, light: CGFloat) -> NSColor {
        NSColor(name: nil) { appearance in
            appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
                ? NSColor.white.withAlphaComponent(dark)
                : NSColor.black.withAlphaComponent(light)
        }
    }

    /// At rest, the Finder's two greys (`RestingTone`), as the list's.
    static let ink = RestingInk(Color(nsColor: inkColor(dark: 0.96, light: 0.92)), rest: RestingTone.text)
    static let inkResting = RestingInk(Color(nsColor: restingColor), rest: RestingTone.text)
    static let inkFaint = RestingInk(Color(nsColor: faintColor), rest: RestingTone.faint)
    /// The same two, for the controls drawn by AppKit.
    static let restingColor = inkColor(dark: 0.60, light: 0.75)
    static let faintColor = inkColor(dark: 0.38, light: 0.55)

    static func wash(_ alpha: CGFloat) -> Color {
        Color(nsColor: NSColor(name: nil) { appearance in
            appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
                ? NSColor.white.withAlphaComponent(alpha)
                : NSColor.black.withAlphaComponent(alpha)
        })
    }

    /// A state hue a step darker on a light ground, as the sidebar's are.
    private static func state(_ lightness: Double, _ chroma: Double, _ hue: Double) -> Color {
        Color(nsColor: NSColor(name: nil) { appearance in
            let dark = appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
            return oklch(dark ? lightness : lightness - 0.22, chroma, hue)
        })
    }

    /// The sidebar's "attached" green: the account the tabs are on.
    static let live = RestingInk(state(0.76, 0.14, 150), rest: RestingTone.green)
    /// The sidebar's "busy" amber.
    static let attention = RestingInk(state(0.82, 0.15, 85), rest: RestingTone.yellow)
    static let critical = RestingInk(state(0.70, 0.19, 27), rest: RestingTone.red)

    static func fill(_ level: UsageText.Level) -> RestingInk {
        switch level {
        case .normal: return inkResting
        case .attention: return attention
        case .critical: return critical
        }
    }

    /// OKLCH to sRGB, the same conversion the sidebar's palette uses.
    private static func oklch(_ lightness: Double, _ chroma: Double, _ hue: Double) -> NSColor {
        let radians = hue * .pi / 180
        let a = chroma * cos(radians)
        let b = chroma * sin(radians)
        let l = pow(lightness + 0.3963377774 * a + 0.2158037573 * b, 3)
        let m = pow(lightness - 0.1055613458 * a - 0.0638541728 * b, 3)
        let s = pow(lightness - 0.0894841775 * a - 1.2914855480 * b, 3)
        func encode(_ channel: Double) -> Double {
            let value = max(0, min(1, channel))
            return value <= 0.0031308 ? value * 12.92 : 1.055 * pow(value, 1 / 2.4) - 0.055
        }
        return NSColor(
            srgbRed: encode(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s),
            green: encode(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s),
            blue: encode(-0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s),
            alpha: 1)
    }
}
