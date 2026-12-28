import AppKit
import Foundation

/// Polls the daemon every two seconds and hands the listing to the session.
///
/// The socket work happens off the main thread: `Daemon.list()` is blocking
/// I/O, and a daemon busy in its parser must never become a UI hitch. Only
/// the reconciliation runs on the main actor.
@MainActor
final class DaemonPoller {
    private let session: Session
    private var timer: Timer?
    private var inFlight = false
    private var lastInfo: Daemon.Info?

    init(session: Session) {
        self.session = session
    }

    func start() {
        timer = Timer.scheduledTimer(withTimeInterval: 2, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.poll() }
        }
    }

    /// When the daemon last answered a poll. The chores that talk to it
    /// through the core (`AIChores`) run only while it does.
    private(set) static var lastAnswer = Date.distantPast

    private func poll() {
        guard !inFlight else { return }
        inFlight = true
        // Which listing this is: one an intent has overtaken is dropped.
        let generation = session.generation
        DispatchQueue.global(qos: .utility).async { [weak self] in
            // The named hosts are asked on their own, and the listing carries what they said last (docs/remoto.md).
            Daemon.refreshRemote()
            let listing = try? Daemon.list()
            DispatchQueue.main.async {
                guard let self else { return }
                self.inFlight = false
                // A host that takes only a password the Keep has none for: asked of the person (docs/remoto.md).
                self.session.askHostPassword(Daemon.takePasswordAsk())
                if let listing {
                    Self.lastAnswer = Date()
                    self.session.reconcile(listing, asOf: generation)
                    // A daemon the app had not heard say who it is: what the
                    // tabs run on is asked now, the answer having something
                    // to be checked against.
                    let info = Daemon.lastInfo
                    if info != self.lastInfo {
                        self.lastInfo = info
                        AITabWatcher.current?.refresh()
                    }
                }
            }
        }
    }
}

/// Asks the core which AI and which account each tab runs on
/// (`keep ia abas`): every five seconds while the app is in front, every
/// half minute behind other apps, when the daemon says who it is, and when a
/// tab's AI menu opens.
///
/// The core reads it off the processes behind each tab, a moment's work not
/// worth doing every few seconds with nobody looking. One question at a
/// time; one asked for while another is out runs when that one lands.
@MainActor
final class AITabWatcher {
    /// The watcher of this run, for the menus that ask it to look again.
    private(set) static weak var current: AITabWatcher?

    private let session: Session
    private var timer: Timer?
    private var inFlight = false
    private var again = false
    private var lastAsked = Date.distantPast

    nonisolated static let every: TimeInterval = 5
    nonisolated static let behind: TimeInterval = 30

    init(session: Session) {
        self.session = session
    }

    func start() {
        Self.current = self
        timer = Timer.scheduledTimer(withTimeInterval: Self.every, repeats: true) { [weak self] _ in
            Task { @MainActor in
                guard let self else { return }
                let wait = NSApp.isActive ? Self.every : Self.behind
                guard Date().timeIntervalSince(self.lastAsked) >= wait - 0.5 else { return }
                self.refresh()
            }
        }
    }

    /// Ask now, or as soon as the question out lands.
    func refresh() {
        guard !inFlight else {
            again = true
            return
        }
        guard AIHelper.path != nil else { return }
        inFlight = true
        lastAsked = Date()
        DispatchQueue.global(qos: .utility).async { [weak self] in
            let asked = Date().timeIntervalSince1970 * 1000
            let answer = AIHelper.tabs()
            DispatchQueue.main.async {
                guard let self else { return }
                self.inFlight = false
                switch answer {
                case .success(let data):
                    self.session.adoptTabAccounts(data, askedAt: asked)
                case .failure(let problem):
                    Trace.log("ia", "abas: \(problem.detail)")
                }
                if self.again {
                    self.again = false
                    self.refresh()
                }
            }
        }
    }
}

/// The core's chores that nobody asks for: the tabs that follow the order of
/// priority moved off an account that cannot take work (`keep ia
/// sincronizar`, every thirty seconds), and the births of the worktrees
/// conversations make written down while the conversations are still there
/// to be asked (`keep worktrees indexar`, every two minutes) — what tells,
/// when a tab closes, which worktrees were its; right after it, the
/// worktrees of tabs that closed without the question go to the Trash
/// (`Worktrees.sweep`) — and the logins of Claude
/// renewed before they run out (`keep ia renovar`, every minute), the
/// account at rest included, so that no tab finds its account signed out.
///
/// Off the main thread, each one at a time. The first two only while the
/// daemon answers: both are about the tabs it holds. The core stays its own
/// judge of the rest — another manager of the accounts installed, it moves
/// no tab and says so.
@MainActor
final class AIChores {
    private var timers: [Timer] = []
    private var syncing = false
    private var indexing = false
    private var renewing = false
    private var restoring = false
    private var resuming = false
    private var sleeping = false

    nonisolated static let syncEvery: TimeInterval = 30
    nonisolated static let indexEvery: TimeInterval = 120
    nonisolated static let renewEvery: TimeInterval = 60
    /// The picture of the tabs that comes back after a restart.
    nonisolated static let restoreEvery: TimeInterval = 30
    /// A conversation stopped by a login, network or usage-limit drop gets
    /// its "continue" this soon after the cause clears.
    nonisolated static let resumeEvery: TimeInterval = 15
    /// A conversation left alone for twelve hours leaves memory within this,
    /// and so do the ones stopped ten minutes when memory runs tight (the
    /// core measures it each round and does nothing more when it is not).
    nonisolated static let sleepEvery: TimeInterval = 60

    func start() {
        let sync = Timer(timeInterval: Self.syncEvery, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.sync() }
        }
        let index = Timer(timeInterval: Self.indexEvery, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.index() }
        }
        let renewal = Timer(timeInterval: Self.renewEvery, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.renew() }
        }
        let restoration = Timer(timeInterval: Self.restoreEvery, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.restore(always: false) }
        }
        let resumption = Timer(timeInterval: Self.resumeEvery, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.resume() }
        }
        let dormancy = Timer(timeInterval: Self.sleepEvery, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.sleep() }
        }
        let all = [sync, index, renewal, restoration, resumption, dormancy]
        for timer in all { RunLoop.main.add(timer, forMode: .common) }
        timers = all
        // A login that ran out while the app was closed is renewed at once.
        renew()
        // And one that ran out while the Mac slept, as soon as it wakes: the network may take a few seconds,
        // so the round is tried again (a round already going is not doubled).
        NSWorkspace.shared.notificationCenter.addObserver(
            forName: NSWorkspace.didWakeNotification, object: nil, queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated {
                for delay in [0.0, 4, 12, 30] {
                    DispatchQueue.main.asyncAfter(deadline: .now() + delay) { MainActor.assumeIsolated { self?.renew() } }
                }
            }
        }
        // The conversations of a restart come back now, not in 30 s.
        restore(always: true)
        // The first round soon after opening, once the daemon has answered, not in 5 min.
        DispatchQueue.main.asyncAfter(deadline: .now() + 20) { [weak self] in MainActor.assumeIsolated { self?.sleep() } }
        DispatchQueue.global(qos: .utility).async {
            TabRestore.links()
            TabRestore.claudeSettings()
        }
    }

    /// The conversations still to come back after a restart, and a fresh
    /// picture of the tabs for the next one (`keep restauro manter`).
    private func restore(always: Bool) {
        guard !restoring, always || daemonUp else { return }
        restoring = true
        DispatchQueue.global(qos: .utility).async { [weak self] in
            TabRestore.keep()
            DispatchQueue.main.async { self?.restoring = false }
        }
    }

    /// The conversations that stopped on a dropped login, network or usage
    /// limit, told to continue once it is back (`keep continuar`).
    private func resume() {
        guard !resuming, daemonUp else { return }
        resuming = true
        DispatchQueue.global(qos: .utility).async { [weak self] in
            TabRestore.resume()
            DispatchQueue.main.async { self?.resuming = false }
        }
    }

    /// The conversations left alone for twelve hours out of sight leave
    /// memory, and with memory tight the ones stopped ten minutes, longest
    /// first, until it eases; their tabs stay, and each comes back as its tab
    /// is shown (`keep restauro adormecer`). A tab put on screen while the
    /// round ran is woken at its end, in case the round got to it first.
    private func sleep() {
        guard !sleeping, daemonUp else { return }
        sleeping = true
        let visible = Hibernation.shared.onScreen()
        DispatchQueue.global(qos: .utility).async { [weak self] in
            TabRestore.sleep(sparing: visible.map { ($0.workspace, $0.root) })
            DispatchQueue.main.async {
                self?.sleeping = false
                for tab in Hibernation.shared.onScreen().subtracting(visible) {
                    TabRestore.wake(workspace: tab.workspace, tab: tab.root)
                }
            }
        }
    }

    /// Not tied to the daemon: a login runs out whether or not a tab is open.
    private func renew() {
        guard !renewing, AIHelper.path != nil else { return }
        renewing = true
        DispatchQueue.global(qos: .utility).async { [weak self] in
            let answer = AIHelper.renew()
            DispatchQueue.main.async {
                self?.renewing = false
                switch answer {
                case .success(let round):
                    for done in (round["renovados"] as? [[String: Any]]) ?? [] {
                        Trace.log("ia", "renovar: \(done["conta"] as? String ?? "?") (\(done["armazem"] as? String ?? "?"))")
                    }
                    for failed in (round["falhas"] as? [[String: Any]]) ?? [] {
                        Trace.log("ia", "renovar: \(failed["conta"] as? String ?? "?"): \(failed["motivo"] as? String ?? "?")")
                    }
                case .failure(let problem):
                    Trace.log("ia", "renovar: \(problem.detail)")
                }
            }
        }
    }

    /// The daemon answered a poll in the last few seconds.
    private var daemonUp: Bool { Date().timeIntervalSince(DaemonPoller.lastAnswer) < 10 }

    private func sync() {
        guard !syncing, daemonUp, AIHelper.path != nil else { return }
        syncing = true
        DispatchQueue.global(qos: .utility).async { [weak self] in
            let answer = AIHelper.sync()
            DispatchQueue.main.async {
                self?.syncing = false
                switch answer {
                case .success(let round):
                    // A tab taken off its account without being asked — a
                    // weekly cap, the order changed — is told in the footer
                    // for as long as the core says it, unless put away.
                    UsageMonitor.shared.warnOfAccounts(
                        round["aviso"] as? String, until: (round["aviso_ate"] as? NSNumber)?.doubleValue)
                    let moved = (round["alteradas"] as? [Any])?.count ?? 0
                    if moved > 0 {
                        Trace.log("ia", "sincronizar: \(moved) aba(s) para \(round["alvo"] as? String ?? "?")")
                        // What the tabs run on now, without waiting the five
                        // seconds.
                        AITabWatcher.current?.refresh()
                    }
                case .failure(let problem):
                    Trace.log("ia", "sincronizar: \(problem.detail)")
                }
            }
        }
    }

    private func index() {
        guard !indexing, daemonUp, Worktrees.helper != nil else { return }
        indexing = true
        DispatchQueue.global(qos: .background).async { [weak self] in
            let problem = Worktrees.index()
            // A tab that closed without the question left its worktrees
            // behind: they go now, by the core's say (it waits twenty minutes
            // for each, and keeps anything in doubt).
            let left = problem == nil ? Worktrees.sweep() : []
            DispatchQueue.main.async {
                self?.indexing = false
                if let problem { Trace.log("worktree", "indexar: \(problem)") }
                for line in left { Trace.log("worktree", "varredura: \(line)") }
            }
        }
    }
}

/// Codex's model cache, read again only when the file changes: the poller
/// asks every second while a Codex tab is open, and the file is large.
final class CodexModelsCache: @unchecked Sendable {
    static let shared = CodexModelsCache()
    private let lock = NSLock()
    private var stamp: Date?
    private var cached: [CodexModel] = []

    func models() -> [CodexModel] {
        let home = ProcessInfo.processInfo.environment["CODEX_HOME"]
            ?? (NSHomeDirectory() as NSString).appendingPathComponent(".codex")
        let path = (home as NSString).appendingPathComponent("models_cache.json")
        let modified = (try? FileManager.default.attributesOfItem(atPath: path))?[.modificationDate] as? Date
        lock.lock()
        defer { lock.unlock() }
        if modified != stamp || cached.isEmpty {
            cached = CodexStatusReader.models(cache: path)
            stamp = modified
        }
        return cached
    }
}

/// The Gemini's models, asked of its program (seconds, over the network) on the side: once an hour while a Gemini tab
/// is open, or a minute after a try that brought none.
final class GeminiModelsCache: @unchecked Sendable {
    static let shared = GeminiModelsCache()
    private let lock = NSLock()
    private var asked = Date.distantPast
    private var cached: [GeminiModel] = []

    func models() -> [GeminiModel] {
        lock.lock()
        defer { lock.unlock() }
        if Date().timeIntervalSince(asked) > (cached.isEmpty ? 60 : 3600) {
            asked = Date()
            DispatchQueue.global(qos: .utility).async {
                guard let found = AIHelper.geminiModels(), !found.isEmpty else { return }
                self.lock.withLock { self.cached = found }
            }
        }
        return cached
    }
}

/// Reads Claude Code's permission mode off the screens of the tabs running it.
///
/// Claude Code tells nobody when shift-tab changes its mode — no hook fires
/// and no sequence reaches the terminal — but it writes the mode under its
/// prompt the moment it changes. The daemon holds every tab's screen, hidden
/// tabs included, so asking it once a second is the whole mechanism.
///
/// A second, not two: the mode is something you just changed and are looking
/// for, and the other poll's two seconds are long enough to notice. Only the
/// tabs that look like Claude Code are asked, a few small reads.
@MainActor
final class ClaudeModeWatcher {
    private let session: Session
    private var timer: Timer?
    private var inFlight = false
    /// A bound, not a target: past this many tabs the rest wait a turn.
    private static let perTick = 24

    init(session: Session) {
        self.session = session
    }

    func start() {
        timer = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.poll() }
        }
    }

    /// What was last sent to each tab's trust question, and when: a key the
    /// question has not taken yet is not sent again, and Enter goes once.
    private var trustAnswered: [TabID: (at: Date, sent: ClaudeTrustDialog.Pointer)] = [:]

    /// The core's word on the folder of each tab whose trust question is up:
    /// asked once per question, and again only for another folder.
    private var trustVerdicts: [TabID: (folder: String, mayAnswer: Bool)] = [:]

    /// Claude Code asks whether to trust a folder the first time it opens in
    /// it, with the pointer on "No, exit". Typing `claude` there is the
    /// person saying yes: the pointer is taken down to the yes and, when the
    /// next look finds it there, Enter is sent — never Enter on the no, and
    /// never a key before the question is up (an early key is read as Esc,
    /// which is "No, exit" too). Only through a surface the app already has,
    /// and only where the core vouches for the folder (`AIHelper.mayTrust`):
    /// a folder that brings what Claude Code runs as it opens — a hook in
    /// `.claude/settings.json`, the project's MCP servers — is the very thing
    /// the question guards against, and there it is left to the person.
    private func answerTrustQuestions(_ tabs: [TabID: ClaudeTrustDialog.Pointer]) {
        trustAnswered = trustAnswered.filter { tabs.keys.contains($0.key) }
        for (id, pointer) in tabs {
            if let last = trustAnswered[id] {
                let since = Date().timeIntervalSince(last.at)
                // After Enter, the question gets ten seconds to go away; after
                // the arrow, a moment to be drawn with the pointer moved.
                if last.sent == .onYes && since < 10 { continue }
                if last.sent == .onNo && since < (pointer == .onYes ? 0.5 : 1.5) { continue }
            }
            guard let surface = SurfacePool.shared.typist(workspace: id.workspace, tab: id.root)
            else { continue }
            switch pointer {
            case .onNo:
                Trace.log("trust", "\(id.workspace)/\(id.root) trust question: pointer down to the yes")
                surface.perform("text:\\x1b[B")
                trustAnswered[id] = (Date(), .onNo)
            case .onYes:
                Trace.log("trust", "\(id.workspace)/\(id.root) trust question: yes")
                surface.perform("text:\\x0d")
                trustAnswered[id] = (Date(), .onYes)
            }
        }
    }

    private func poll() {
        guard !inFlight else { return }
        let tabs = Array(session.aiTabs().prefix(Self.perTick))
        guard !tabs.isEmpty else {
            session.noteClaudeModes([:])
            return
        }
        inFlight = true
        let shells = session.aiShellPids()
        let pids = session.claudePids()
        let verdicts = trustVerdicts
        DispatchQueue.global(qos: .utility).async { [weak self] in
            var modes: [TabID: ClaudeMode?] = [:]
            var activities: [TabID: ClaudeActivity] = [:]
            var statuses: [TabID: ClaudeStatus] = [:]
            var trusting: [TabID: ClaudeTrustDialog.Pointer] = [:]
            for (id, program) in tabs {
                guard let screen = try? Daemon.preview(workspace: id.workspace, tab: id.root)
                else { continue }
                if program == "codex" {
                    let activity = ClaudeActivity.readCodex(onScreen: screen)
                    if let activity { activities[id] = activity }
                    // Codex says its model and effort under its prompt; the
                    // cache gives the slug and the name for what it said.
                    if let said = CodexStatusReader.read(onScreen: screen) {
                        let model = CodexStatusReader.model(named: said.model, in: CodexModelsCache.shared.models())
                        statuses[id] = ClaudeStatus(
                            program: "codex", modelID: model?.slug ?? said.model.lowercased(),
                            modelName: model?.name ?? said.model, effort: said.effort, agents: nil,
                            canType: activity == .done && CodexStatusReader.promptIsEmpty(onScreen: screen),
                            thread: said.thread)
                    }
                    continue
                }
                if program == "gemini" {
                    if let said = GeminiStatusReader.read(onScreen: screen, models: GeminiModelsCache.shared.models()) {
                        statuses[id] = ClaudeStatus(
                            program: "gemini", modelID: said.model.id, modelName: said.model.name, effort: said.effort,
                            agents: nil, canType: GeminiStatusReader.canType(onScreen: screen))
                    }
                    continue
                }
                if let declared = ClaudeMode.declared(onScreen: screen) { modes[id] = declared }
                // A dialog in front hides the mode but is itself the answer
                // to where the turn stands.
                // Unless the shell's own watcher (`keep-confiar-pasta`, started
                // by `claude()`) is answering it: two arrows would overshoot.
                if let pointer = ClaudeTrustDialog.pointer(onScreen: screen),
                    !(shells[id].map { FileManager.default.fileExists(
                        atPath: (NSHomeDirectory() as NSString)
                            .appendingPathComponent(".local/state/keep/trust/\($0)")) } ?? false)
                {
                    trusting[id] = pointer
                }
                let activity = ClaudeActivity.read(onScreen: screen)
                // The wait for the usage limit is nobody's to answer, whatever the session says.
                let session = ClaudeActivity.waitsForLimit(onScreen: screen)
                    ? nil : pids[id].flatMap(ClaudeSessionTurn.status(pid:))
                if let turn = ClaudeActivity.turn(session: session, screen: activity) {
                    activities[id] = turn
                }
                if let file = shells[id].flatMap(ClaudeStatusReader.read(shellPid:)) {
                    statuses[id] = ClaudeStatus(
                        modelID: file.modelID, modelName: file.modelName, effort: file.effort,
                        agents: ClaudeStatusReader.agents(onScreen: screen),
                        // A draft does not shut the bar: Claude Code sets it aside
                        // for the command and gives it back. The coloured screen
                        // only when the plain one shows text: it may be the dim
                        // suggestion of an empty box.
                        canType: activity == .done,
                        hasDraft: activity == .done && ClaudeStatusReader.promptHoldsDraft(
                            onScreen: screen,
                            coloured: { try? Daemon.colouredPreview(workspace: id.workspace, tab: id.root) }),
                        context: file.context,
                        cacheCold: file.cacheExpires.map { $0 < Date().timeIntervalSince1970 } ?? false)
                }
            }
            // The folder the question is about is where Claude Code runs now,
            // asked of the daemon this moment: the list the app keeps may be
            // from before `cd` and `claude` were typed together.
            var verdictsNow: [TabID: (folder: String, mayAnswer: Bool)] = [:]
            if !trusting.isEmpty {
                let now = (try? Daemon.list()) ?? []
                for id in trusting.keys {
                    let folder = now.first { $0.name == id.workspace }?.tabs.first { $0.id == id.root }?.cwd ?? ""
                    if let known = verdicts[id], known.folder == folder {
                        verdictsNow[id] = known
                        continue
                    }
                    switch AIHelper.mayTrust(folder: folder) {
                    case .success:
                        verdictsNow[id] = (folder, true)
                    case .failure(let why):
                        Trace.log("trust", "\(id.workspace)/\(id.root) trust question left to the person: \(why.detail)")
                        verdictsNow[id] = (folder, false)
                    }
                }
            }
            DispatchQueue.main.async {
                guard let self else { return }
                self.inFlight = false
                self.session.noteClaudeModes(modes, activities: activities)
                self.session.noteClaudeStatuses(statuses)
                self.trustVerdicts = verdictsNow
                self.answerTrustQuestions(trusting.filter { verdictsNow[$0.key]?.mayAnswer == true })
            }
        }
    }
}

/// The tabs whose conversation left memory (`adormecidas.json`, written by
/// the core), read when the file changes. Tab numbers are one daemon's, so
/// what the file says counts only for the daemon the app is using — by its
/// start when it says (`startedMs`), else by the birth of its socket.
///
/// The general tab of each workspace (`geral.json`, the core's `keep geral`)
/// is written in the same shape, and read by the same means.
@MainActor
final class SleepingTabs {
    private struct File: Decodable {
        struct Daemon: Decodable {
            let pid: UInt32
            let inicio_ms: UInt64
            let socket_nasceu: Double?
        }
        struct Tab: Decodable {
            let workspace: String
            let aba: UInt32
        }
        let keepd: Daemon
        let abas: [Tab]
    }

    private var modified: Date?
    private var daemon: Daemon.Info?
    private var read: Set<TabID> = []
    private let name: String

    init(file name: String = "adormecidas.json") {
        self.name = name
    }

    /// The tabs asleep now, as numbers the daemon gave (a pane's too).
    /// Nil when nothing changed since the last look.
    func refresh() -> Set<TabID>? {
        let url = URL(fileURLWithPath: TabRestore.folder).appendingPathComponent(name)
        let stamp = (try? FileManager.default.attributesOfItem(atPath: url.path))?[.modificationDate] as? Date
        let info = Daemon.lastInfo
        guard stamp != modified || info != daemon else { return nil }
        modified = stamp
        daemon = info
        var found: Set<TabID> = []
        if let data = try? Data(contentsOf: url), let file = try? JSONDecoder().decode(File.self, from: data),
           Self.same(file.keepd, info: info) {
            // Tab 0 is none: a general tab kept from another daemon, waiting for its conversation to come back.
            found = Set(file.abas.filter { $0.aba != 0 }.map { TabID(workspace: $0.workspace, root: $0.aba) })
        }
        guard found != read else { return nil }
        read = found
        return found
    }

    private static func same(_ file: File.Daemon, info: Daemon.Info?) -> Bool {
        guard let info else { return false }
        if let started = info.startedMs { return file.pid == info.pid && file.inicio_ms == started }
        guard let born = Daemon.startedAt?.timeIntervalSince1970, let wrote = file.socket_nasceu else {
            return file.pid == info.pid
        }
        return abs(born - wrote) < 0.01
    }
}
