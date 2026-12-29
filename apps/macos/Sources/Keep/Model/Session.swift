import Foundation

/// What the UI implements: it receives immutable snapshots and shows errors.
/// It never reaches back into the model except by dispatching intents.
@MainActor
protocol SessionRendering: AnyObject {
    func render(_ snapshot: SessionSnapshot)
    func present(error: String)
    /// Put the keyboard back in the active tab's focused pane.
    ///
    /// Asking to enter a workspace you are already in changes no state, so
    /// the snapshot is identical and nothing renders — but the click that
    /// asked has just left the keyboard in the sidebar. The request is real
    /// even when the answer to it is "you are already there".
    func focusActiveTerminal()
    /// Ask before ending something, on this window; `then` runs only on yes.
    /// A no puts the keyboard back where it was.
    func confirm(_ question: Confirmation, then: @escaping () -> Void)
    /// Ask before going on with something that was refused as it stood —
    /// a tab busy when its account was to change; `then` runs only on yes.
    /// Escape is the no.
    func ask(_ question: Confirmation, then: @escaping () -> Void)
    /// Say that something asked for could not be done, and why.
    func present(problem: String, detail: String)
    /// Ask for a password the AI is to use (the "Senha" key at the top of the window): what it is for, and the
    /// password in a field that hides what is typed. `kept` lists the ones kept, by name, to edit or delete; `note`
    /// says what was just done, or why it is asked; `name`, what it is for when that is known (a server's), with the
    /// keyboard on the password. `then` gets what was asked, never on Cancelar.
    func askPassword(kept: [AIHelper.KeptPassword], note: String?, name: String?, then: @escaping (PasswordAnswer) -> Void)
    /// A tab's AI asks to run `command` with the kept password `name` (`PasswordApproval`): `then` gets "uma", "15min"
    /// (only with a `tab`) or "negar"; what is handed back ends the question unanswered.
    func askPasswordUse(tab: String?, name: String, command: String, then: @escaping (String) -> Void) -> () -> Void
    /// The e-mail accounts the AI sends by (the envelope at the top of the window): the ones kept, each with its
    /// switch, Testar, Usar como padrão, Editar and Apagar, the last attempts, and the form of an account. `note` says
    /// what was just done; `draft`, a form to bring back as it was (one Guardar did not keep). `act` does what the
    /// sheet does in place — a switch, the default, a test — and hands back what to say; `then` gets what ends the
    /// sheet, never on Cancelar.
    func askEmail(
        book: AIHelper.EmailBook, note: String?, draft: (AIHelper.EmailDraft, editing: String?)?,
        act: @escaping (EmailAction, @escaping (Result<String, AIHelper.Problem>) -> Void) -> Void,
        then: @escaping (EmailAnswer) -> Void)
    func askPairing()
    /// Whether a sheet is up on this window: a question nobody asked for just now (a server's password) waits for it.
    var isAsking: Bool { get }
    /// ⇧⌘T with no closed tab left to bring back.
    func nothingToReopen()
    /// A key asked for something there is nothing to do it on — ⌥⌘↩ on the one pane of a split, ⌥⌘M with nothing
    /// floating: a beep, from the window.
    func refuse()
}

/// What ends the e-mail sheet.
enum EmailAnswer {
    /// Keep the account; `editing` is the name of the one edited, and an empty password keeps the one kept.
    case save(AIHelper.EmailDraft, editing: String?)
    case delete(String)
}

/// What the e-mail sheet does while it stays up.
enum EmailAction {
    case turn(String, on: Bool)
    case makeDefault(String)
    case test(String)

    var verb: String {
        switch self {
        case .turn(_, let on): on ? "ligar" : "desligar"
        case .makeDefault: "padrao"
        case .test: "testar"
        }
    }
}

/// What the passwords sheet asks for.
enum PasswordAnswer {
    /// Keep `password` as `name`; `editing` is the name of the one edited, and an empty password keeps its value.
    case save(name: String, editing: String?, password: String)
    case delete(String)
}

/// A question worth a yes before work ends: closing a tab, a pane or a
/// workspace ends the programs in it, and there is no undo for that.
struct Confirmation {
    let title: String
    let detail: String
    let action: String
}

/// Layer 5's root, and the single writer of all selection state.
///
/// Which workspace is active, which tab, which pane has focus, what a tab's
/// sidebar looks like — every one of those facts has exactly one copy, here,
/// and changes only inside `dispatch`. The UI learns them by being handed a
/// snapshot. That is the whole cure for the era when the same facts lived in
/// a Store, a WindowManager and N per-window sidebars, and disagreed.
@MainActor
final class Session {
    /// Every workspace the daemon has. Shared: what exists is one fact.
    private var workspaces: [WorkspaceEntity] = []
    private let sidebarStore = SidebarStateStore()
    private let tabOrderStore = TabOrderStore()
    private let nameStore = NameStore()
    /// Windows whose question about closing is on its way: the worktrees
    /// that go with the tabs are being looked up first.
    private var asking: Set<WindowID> = []
    /// Claude Code's permission mode in each tab that runs it, as last read
    /// off its screen. Absent: manual, not Claude Code, or not read yet.
    private var claudeModes: [TabID: ClaudeMode] = [:]
    /// Where Claude Code's turn stands in each tab that runs it, as last read
    /// off its screen. Absent: not Claude Code, or not read yet.
    private var claudeActivities: [TabID: ClaudeActivity] = [:]
    /// Tabs whose turn ended while no window showed them, until one does: drawn `.doneUnseen`.
    /// Kept across launches with the daemon the ids belong to (24/12/2026: a Keep opened again forgot which had ended).
    private var unseenDone: Set<TabID> = [] {
        didSet {
            guard unseenDone != oldValue, let daemonStart else { return }
            let kept = UnseenDone(daemonStart: daemonStart, tabs: unseenDone)
            UserDefaults.standard.set(try? JSONEncoder().encode(kept), forKey: Self.unseenDoneKey)
        }
    }
    private static let unseenDoneKey = "unseenDone"
    private struct UnseenDone: Codable {
        let daemonStart: Date
        let tabs: Set<TabID>
    }
    /// The waits the tabs declared (`keep estado --nivel bloqueado`) that ask nothing and the person has read, by when
    /// each was said: the hand comes down until the tab says another (24/12/2026: "não tem pergunta lá, e eu já abri a
    /// aba"). Kept across launches, or an update would raise them all again.
    private var readWaits = UserDefaults.standard.dictionary(forKey: Session.readWaitsKey) as? [String: Int] ?? [:]
    private static let readWaitsKey = "readWaits"
    /// The model, effort and agents of each Claude Code tab, for the bar
    /// under its conversation.
    private var claudeStatuses: [TabID: ClaudeStatus] = [:]
    /// When each tab's Claude Code started waiting on an answer.
    private var waitingSince: [TabID: Date] = [:]
    /// The account each tab's AI runs on, as the core last said.
    private let aiAccounts = AITabAccounts()
    /// Whether there is a `keep` to ask (the one inside the app): the
    /// chevrons that change a tab's account are there only when there is.
    private var aiHelperPresent = AIHelper.path != nil
    /// Tabs whose account the core is changing now: a second choice made
    /// meanwhile — a double click — is dropped rather than sent after it.
    private var switching: [TabID: String] = [:]
    /// Windows a login is being opened from, for the same reason.
    private var signingIn: Set<WindowID> = []
    /// Windows whose question about deleting an account is on its way: the core is asked what it would do first.
    private var askingToRemove: Set<WindowID> = []
    /// Hosts the person was asked a password for (`askHostPassword`), and has not given one: not asked again this run.
    private var hostPasswordsAsked: Set<String> = []
    /// Hosts whose password is to be asked, waiting for a window with no sheet up.
    private var hostAsks: [Daemon.PasswordAsk] = []

    /// Tabs closed so that ⇧⌘T can bring them back — the daemon holds them for `Daemon.closedHold`, out of sight and
    /// still running — the latest last. What it takes to put one back as it was, and the worktrees its question
    /// listed, which go to the Trash only once the hold has run out: a tab brought back still has its work.
    private struct Closed {
        let id: Int
        let workspace: String
        let tabs: [UInt32]
        let window: WindowID
        /// Where the workspace sat in that window's list, should it leave the list with its last tab.
        let place: Int?
        /// A root pane closed with panes left hands its name to the heir; back as the root, it takes it back.
        let renamed: (from: TabID, to: TabID)?
        var trash: Worktrees.Listing?
    }
    private var closedTabs: [Closed] = []
    private var closedSerial = 0
    /// What a close did: failed, ended the tabs for good, or left them held for ⇧⌘T (the `Closed` it noted).
    private enum Ending { case failed, ended, held(Int) }

    /// Told what happened in a tab that the person may want to hear about out of sight (`Notifier`).
    var onTabEvent: ((TabEvent, String) -> Void)?
    /// A command running in front of each tab's shell: since when, and whether the tab's AI was seen meanwhile —
    /// whose turns are news of their own, and whose leaving is no command finishing.
    private var commandRuns: [TabID: (since: Date, ai: Bool)] = [:]
    /// What each tab last said about itself (`keep estado`); nil before the first look, which is no news.
    private var saidBefore: [TabID: (activity: ClaudeActivity, since: Date?)]?

    /// What each window is pointed at, and who to hand its snapshot to.
    ///
    /// Keyed rather than singular, and still written only here. `windowOrder`
    /// is creation order, so "the first window" is a real thing — it is where
    /// something with nowhere else to go lands.
    private var views: [WindowID: WindowView] = [:]
    private var renderers: [WindowID: WeakRenderer] = [:]
    private var lastSnapshots: [WindowID: SessionSnapshot] = [:]
    private var windowOrder: [WindowID] = []
    /// Where the keyboard has been in each window, for ⌥⌘[ and ⌥⌘]. Written in `publish`, the one place every
    /// change of tab and pane passes, so a visit cannot be missed by one of the many ways of making it.
    private var focusHistories: [WindowID: FocusHistory<FocusPlace>] = [:]

    /// A place the keyboard can be: a pane of a tab.
    struct FocusPlace: Equatable {
        let tab: TabID
        let pane: UInt32
    }

    /// What each window carries, in its order, together with the workspaces
    /// it carried that are not running right now because the daemon holding
    /// them went away — a reboot, a crash. Written down with the window (see
    /// `placement`), so a workspace that comes back lands in the window, and
    /// at the place in it, where it was, even if the app went down too while
    /// the tabs were being put back.
    private var remembered: [WindowID: [String]] = [:]
    /// The workspaces somebody took out of sight — removed from the last
    /// window showing them, or left behind by a window that closed — which
    /// stay out of every sidebar, running and a ⌘P away, until somebody goes
    /// to one. Every other running workspace is in some window: see
    /// `placeOrphans`.
    private let putAwayStore = PutAwayStore()
    /// The daemon the stored tab names and tab order were last checked
    /// against. Tab ids are the daemon's, and a daemon started afresh counts
    /// from one again.
    private var daemonStart: Date?
    private let sleepingTabs = SleepingTabs()
    /// The general tab of each workspace (`keep geral`): first in its list, and drawn apart.
    private let generalTabs = SleepingTabs(file: "geral.json")
    private var general: Set<TabID> = []
    /// Tabs whose conversation left memory (their panes' numbers too).
    private var asleep: Set<TabID> = []
    /// Tabs whose zzz was pressed, until the core answers.
    private var sleepingNow: Set<TabID> = []
    /// The tabs the person paused (`pausadas.json`, written by `keep pausar`): roots, whose panes go with them.
    private let pausedTabs = SleepingTabs(file: "pausadas.json")
    private var paused: Set<TabID> = []
    /// Tabs whose pause or resume was pressed, until the core answers.
    private var pausingNow: Set<TabID> = []
    /// Moved on each time an intent changes the daemon and lists it again. A
    /// poll that set out before that carries a listing from before it, and
    /// applying it would put back what was just closed, or take away from a
    /// window what was just made in it.
    private(set) var generation = 0
    /// Set when the app is quitting: the windows closing on the way out put
    /// nothing away.
    private var quitting = false
    /// Told when what a window carries or shows has changed, so it can be
    /// written down within a moment rather than only when a window closes or
    /// the app quits — a crash or a power cut used to take the arrangement.
    var onArrangementChange: (() -> Void)?
    private var lastArrangement: [Arrangement] = []
    /// What each window carries, in the order somebody else wrote it down —
    /// `keep workspace mover`, which the phone asks for — or nil when nobody
    /// did since this app last wrote it (`WindowStateStore.readIfChanged`).
    var windowOrdersWrittenElsewhere: (() -> [WindowID: [String]]?)?

    private struct Arrangement: Equatable {
        let window: WindowID
        let workspaces: [String]
        let showing: [String]
        let tab: TabID?
    }

    /// The quick terminal's workspace. It is the panel's, not a window's:
    /// the panel keeps it out of the windows so that its size and the tab it
    /// shows are its own, and nothing here puts it in a sidebar.
    static let quickWorkspace = "quick"

    /// Tabs in the order they were last entered, newest first. The daemon
    /// records no such thing — and it should not, since this is about where
    /// *you* have been, not about the work. Shared: where you have been is
    /// one history, whichever window you were in.
    private var recentTabs: [TabID] = []
    private var destinations: [String] = []

    private struct WeakRenderer {
        weak var value: SessionRendering?
    }

    // MARK: - the windows

    /// A window is now showing. `carrying` is the list it starts with — empty
    /// for one somebody just opened, and everything there is for the first,
    /// which would otherwise come up blank in front of a person whose
    /// workspaces all still exist.
    func addWindow(_ id: WindowID, renderer: SessionRendering, carrying: [String]) {
        renderers[id] = WeakRenderer(value: renderer)
        // Pruned to what is running, as the first window's list is: a name
        // listed but not running is waiting for its workspace — kept in
        // `remembered` — and a window listing it would count as having it the
        // moment it came back, leaving every other window that had it without.
        let live = Set(workspaces.map(\.name))
        if views[id] == nil { views[id] = WindowView(workspaces: carrying.filter(live.contains)) }
        if !carrying.isEmpty { remembered[id] = carrying }
        if !windowOrder.contains(id) { windowOrder.append(id) }
        publish()
    }

    /// What this window is carrying and showing, for whoever writes it down —
    /// with the workspaces it carried that are not running now, in their
    /// places, so that a crash before they come back does not forget them.
    /// Read-only: `Session` remains the only writer of a `WindowView`.
    func placement(of id: WindowID) -> (workspaces: [String], showing: [String], tab: TabID?)? {
        guard let view = views[id] else { return nil }
        return (arrangement(of: id), view.workspaces, view.tab)
    }

    func removeWindow(_ id: WindowID) {
        // A window closed while others stay open leaves what only it carried
        // put away, running and a ⌘P away — not pushed into another window.
        // The last window closing is the app quitting, and puts nothing away.
        if !quitting, windowOrder.count > 1, let view = views[id] {
            let elsewhere = Set(views.filter { $0.key != id }.flatMap(\.value.workspaces))
            for name in view.workspaces where !elsewhere.contains(name) {
                putAwayStore.insert(name)
            }
        }
        views[id] = nil
        remembered[id] = nil
        renderers[id] = nil
        lastSnapshots[id] = nil
        focusHistories[id] = nil
        windowOrder.removeAll { $0 == id }
    }

    private func renderer(_ id: WindowID) -> SessionRendering? { renderers[id]?.value }

    private func workspace(for window: WindowID) -> WorkspaceEntity? {
        guard let name = views[window]?.workspace else { return nil }
        return workspaces.first { $0.name == name }
    }

    /// The tab this window is showing.
    private func shownTab(in window: WindowID) -> TabEntity? {
        guard let id = views[window]?.tab else { return nil }
        return workspaces.first { $0.name == id.workspace }?
            .tabs.first { $0.id == id }
    }

    /// Which pane holds the keyboard in this window, falling back to the seed
    /// the tab carries — so a window showing a tab for the first time lands on
    /// the pane it was last used in rather than always on the root.
    private func focusedPane(of tab: TabEntity, in window: WindowID) -> UInt32 {
        guard let pane = views[window]?.focusedPane[tab.id], tab.owns(pane: pane)
        else { return tab.focusedPane }
        return pane
    }

    /// Put a workspace in this window's list, if it is not there already.
    private func adopt(_ name: String, into window: WindowID) {
        guard var view = views[window], !view.workspaces.contains(name) else { return }
        view.workspaces.append(name)
        views[window] = view
    }

    // MARK: - lifecycle

    /// Write anything the debounce still owes. Called on quit: a sidebar the
    /// person collapsed a moment before quitting must survive it.
    func flush() {
        sidebarStore.flush()
    }

    /// The app is quitting: what closes from here on is not being put away.
    func prepareToQuit() {
        quitting = true
        settleClosedTabs()
    }

    /// Bring the app up. `carrying` is what the first window had last time,
    /// or nil when nothing was written down for it: a first run, or the app
    /// last closed by closing its window. Either way it ends up holding
    /// everything nobody put away — see `windowsReady`, which finishes the
    /// layout once every window of this run exists.
    func start(
        firstWindow: WindowID,
        renderer: SessionRendering,
        carrying: [String]? = nil,
        showing: TabID? = nil
    ) {
        renderers[firstWindow] = WeakRenderer(value: renderer)
        if !windowOrder.contains(firstWindow) { windowOrder.append(firstWindow) }
        if views[firstWindow] == nil { views[firstWindow] = WindowView() }
        if let carrying, !carrying.isEmpty { remembered[firstWindow] = carrying }
        do {
            try Daemon.ensureRunning()
        } catch {
            renderer.present(error: error.localizedDescription)
            return
        }
        checkDaemon()
        refreshFromDaemon()

        // A fresh daemon (the computer restarted) first gets back the tabs the
        // last one had — workspaces, folders, panes and names; the
        // conversations in them follow in the background (`AIChores`).
        if workspaces.allSatisfy({ $0.tabs.isEmpty }) {
            TabRestore.tabs()
            refreshFromDaemon()
        }
        // Something must be on screen; a fresh daemon with nothing to bring
        // back gets a default workspace named after the user.
        if workspaces.allSatisfy({ $0.tabs.isEmpty }) {
            _ = try? Daemon.newTab(in: NSUserName())
            refreshFromDaemon()
        }
        // The first window carries what it carried, pruned to what the daemon
        // still has; the rest — everything, when nothing was written down — is
        // placed by `windowsReady`, once the other windows have taken theirs.
        let live = workspaces.map(\.name)
        views[firstWindow]?.workspaces = carrying.map { remembered in
            remembered.filter(live.contains)
        } ?? []
        // The tab it was left on, if that tab is still there. Chosen here
        // rather than switched to afterwards: a second activation would build
        // a surface, and a client, for a tab nobody asked to see.
        let carried = views[firstWindow]?.workspaces ?? []
        let remembered = showing.flatMap { id in
            carried.contains(id.workspace)
                ? workspaces.first { $0.name == id.workspace }?.tabs.first { $0.id == id }?.id
                : nil
        }
        if let remembered { activate(remembered, in: firstWindow) }
        publish()
    }

    /// Every window of this run exists and carries what it carried: give
    /// whatever is running that no window carries and nobody put away a row
    /// — made while the app was not running, the tabs a reboot took and put
    /// back while it was down, or everything, for a window that remembered
    /// nothing — and a tab to every window still showing none.
    ///
    /// After the windows, not in `start`: done with only the first window up,
    /// it took what the others were about to carry, and every relaunch put
    /// their workspaces in the first window's sidebar too.
    func windowsReady() {
        placeOrphans()
        for id in windowOrder where views[id] != nil && views[id]?.tab == nil {
            if let workspace = fallbackWorkspace(for: id) {
                activate(workspace.lastTabID ?? workspace.tabs.first?.id, in: id)
            }
        }
        publish()
    }

    /// Where a window with nothing to show goes: the first workspace it
    /// carries that has a tab; failing that, the first one running that is
    /// neither put away nor the quick terminal's.
    private func fallbackWorkspace(for window: WindowID) -> WorkspaceEntity? {
        let carried = views[window]?.workspaces ?? []
        return carried.lazy.compactMap { name in
            self.workspaces.first { $0.name == name && !$0.tabs.isEmpty }
        }.first ?? workspaces.first {
            !$0.tabs.isEmpty && $0.name != Self.quickWorkspace && !putAwayStore.contains($0.name)
        }
    }

    /// One daemon poll, delivered by the poller. Reconciliation only: it can
    /// prune and relabel, repair a dead active tab, and give a workspace that
    /// arrived with no window a row in one — it cannot mount, present, or
    /// switch to something new.
    ///
    /// `placing` is false when an intent re-lists after doing something: the
    /// workspace it made is about to be put in the window that asked, and
    /// taking it for another window first would show it in two.
    func reconcile(_ listing: [Daemon.Workspace], placing: Bool = true, asOf: Int? = nil) {
        // A poll that set out before an intent changed the daemon.
        if let asOf, asOf != generation { return }
        var changed = false
        // Somebody else may have named tabs — the script that puts tabs back
        // after a reboot gives them the names they had before. Read before
        // the daemon is checked: names written for a daemon that has just
        // started must not be forgotten as the last one's.
        if nameStore.reloadIfChanged(daemonStart: Daemon.startedAt ?? daemonStart) {
            refreshOpenLists()
            changed = true
        }
        // A workspace moved in a window's list from outside: the window shows
        // it there, as though it had been dragged here, and the memory's queue
        // already opens by it.
        if let orders = windowOrdersWrittenElsewhere?(), adoptOrders(orders) {
            changed = true
        }
        let newDaemon = checkDaemon()
        changed = changed || newDaemon
        // What the core said about the tabs' accounts is about one daemon,
        // and whether it can be asked to change one can change between polls.
        if aiAccounts.daemon(Daemon.startedAt ?? daemonStart) { changed = true }
        if let now = sleepingTabs.refresh() {
            asleep = now
            changed = true
        }
        if let now = generalTabs.refresh() {
            general = now
            changed = true
        }
        if let now = pausedTabs.refresh() {
            paused = now
            changed = true
        }
        let helper = AIHelper.path != nil
        if helper != aiHelperPresent {
            aiHelperPresent = helper
            changed = true
        }

        // Workspaces gone from the daemon take their entities with them.
        let liveNames = Set(listing.map(\.name))
        let vanished = workspaces.map(\.name).filter { !liveNames.contains($0) }
        for name in vanished {
            SurfacePool.shared.discardAll(workspace: name)
            workspaces.removeAll { $0.name == name }
            changed = true
        }
        if !vanished.isEmpty, !newDaemon {
            // Gone while the daemon stayed the same: somebody ended them.
            // Nothing to keep a place for. Gone with the daemon, they are
            // what a restore puts back, and keep their places meanwhile. Gone
            // with a closed tab the daemon still holds, they may come back
            // with it: forgotten when the hold runs out (`expire`).
            forget(vanished.filter { name in !closedTabs.contains { $0.workspace == name } })
        }

        for daemon in listing {
            let entity: WorkspaceEntity
            if let existing = workspaces.first(where: { $0.name == daemon.name }) {
                entity = existing
            } else {
                entity = WorkspaceEntity(name: daemon.name)
                entity.arrangement = { [weak self] ids in
                    guard let self else { return ids }
                    return Self.generalFirst(
                        self.tabOrderStore.arrange(ids, in: daemon.name), in: daemon.name, general: self.general)
                }
                workspaces.append(entity)
                changed = true
            }
            let result = entity.reconcile(with: daemon)
            changed = changed || result.changed

            // Any surface whose tab the daemon no longer has, root or pane
            // alike. Keying this off dead *roots* left a pane that died on
            // its own holding a renderer and a client process forever.
            let live = Set(daemon.liveTabs.map(\.id))
            for tab in SurfacePool.shared.tabs(in: daemon.name) where !live.contains(tab) {
                SurfacePool.shared.discard(workspace: daemon.name, tab: tab)
            }
        }
        noteCommands()
        // Nothing sorts `workspaces` any more: the order somebody arranged is
        // per window now, and it is the window's own list.
        let alive = Set(workspaces.map(\.name))
        for id in windowOrder {
            guard var view = views[id] else { continue }
            let before = view

            // A workspace the daemon no longer has leaves every list holding
            // it, and takes the window pointed at it with it.
            view.workspaces.removeAll { !alive.contains($0) }
            if let name = view.workspace, !alive.contains(name) {
                view.workspace = view.workspaces.first
                view.tab = nil
            }
            if let tab = view.tab,
               !workspaces.contains(where: { $0.name == tab.workspace
                   && $0.tabs.contains { $0.id == tab } }) {
                view.tab = workspaces.first { $0.name == view.workspace }?.tabs.first?.id
            }
            // Panes are remembered per tab; without this the map keeps one
            // entry for every tab the window ever showed, for as long as the
            // app runs.
            view.focusedPane = view.focusedPane.filter { entry in
                workspaces.contains { $0.name == entry.key.workspace
                    && $0.tabs.contains { $0.id == entry.key } }
            }
            if view != before {
                views[id] = view
                changed = true
            }
        }
        putAwayStore.noteRunning(alive)
        if placing, placeOrphans() { changed = true }

        if changed {
            let busy = workspaces.compactMap { space -> String? in
                let titles = space.tabs.flatMap(\.busyTitles)
                guard !titles.isEmpty else { return nil }
                return "\(space.name)=\(titles.joined(separator: "|"))"
            }
            Trace.log(
                "sidebar",
                "order \(workspaces.map(\.name).joined(separator: " "))"
                    + (busy.isEmpty ? "" : " busy \(busy.joined(separator: ", "))"))
            publish()
        }
    }

    /// Give every running workspace that no window carries a row in one —
    /// unless somebody put it out of sight, or it is the quick terminal's.
    ///
    /// This is what keeps a workspace from running where no sidebar shows it.
    /// The first window carries what the daemon had when the app started and
    /// a new one carries nothing, while the daemon grows workspaces the app
    /// did not make: a login script putting back the tabs a reboot took, the
    /// command-line client, anything made while the app was not running.
    /// Each lands in the window that carried it before, at its place there,
    /// or at the end of the first window, which is where something with
    /// nowhere else to go lands.
    ///
    /// Not while an intent re-lists (`placing`): the workspace an intent made
    /// is about to be put in the window that asked, and taking it for another
    /// first would show it in two.
    @discardableResult
    private func placeOrphans() -> Bool {
        var carried = Set(views.values.flatMap(\.workspaces))
        var placed = false
        let open = windowOrder.filter { views[$0] != nil }
        for workspace in workspaces where !workspace.tabs.isEmpty {
            let name = workspace.name
            guard !carried.contains(name), name != Self.quickWorkspace,
                  !putAwayStore.contains(name)
            else { continue }
            // Every window that had it — a tab torn off into a second window
            // leaves its workspace in both — or else the first.
            var homes = open.filter { remembered[$0]?.contains(name) == true }
            if homes.isEmpty, let first = open.first { homes = [first] }
            for window in homes {
                let list = views[window]?.workspaces ?? []
                views[window]?.workspaces = Self.inserting(name, into: list, by: remembered[window])
                Trace.log("window", "\(window) takes \(name), which was in no window")
            }
            if !homes.isEmpty {
                carried.insert(name)
                placed = true
            }
        }
        return placed
    }

    /// Each window's list in the order written elsewhere, which also gives
    /// the places of what it carries and does not show now. True if a list a
    /// window shows changed.
    private func adoptOrders(_ orders: [WindowID: [String]]) -> Bool {
        var changed = false
        for (id, order) in orders where views[id] != nil {
            remembered[id] = order
            let arranged = WindowStateStore.arranged(views[id]?.workspaces ?? [], by: order)
            guard arranged != views[id]?.workspaces else { continue }
            views[id]?.workspaces = arranged
            changed = true
        }
        return changed
    }

    /// What a window carries, with what it carried and does not show right
    /// now put back where it was: workspaces the daemon lost and is getting
    /// back, and ones running that no window has taken yet. What went to
    /// another window, was put away or was ended leaves the list.
    private func arrangement(of id: WindowID) -> [String] {
        var list = views[id]?.workspaces ?? []
        // Taken by another window means shown in it: a name another window
        // lists that is not running is waiting there too, not taken — a window
        // restored at launch lists what it had before the daemon has it.
        let live = Set(workspaces.map(\.name))
        let elsewhere = Set(views.filter { $0.key != id }.flatMap(\.value.workspaces)).intersection(live)
        for name in remembered[id] ?? []
        where !list.contains(name) && !elsewhere.contains(name)
            && !putAwayStore.contains(name) && name != Self.quickWorkspace {
            list = Self.inserting(name, into: list, by: remembered[id])
        }
        return list
    }

    /// Workspaces somebody ended: no window keeps a place for them, and none
    /// is put away — one made later under the same name is a new one.
    private func forget(_ names: [String]) {
        for id in Array(remembered.keys) {
            remembered[id]?.removeAll { names.contains($0) }
        }
        for name in names { putAwayStore.remove(name) }
    }

    /// `name` put into `list` where `order` had it — just after the last
    /// workspace `order` put before it that the list holds, or first if the
    /// list holds none of those — and at the end when `order` never had it.
    static func inserting(_ name: String, into list: [String], by order: [String]?) -> [String] {
        var list = list
        guard let order, let rank = order.firstIndex(of: name) else {
            list.append(name)
            return list
        }
        let before = Set(order[..<rank])
        let at = list.lastIndex(where: { before.contains($0) }).map { $0 + 1 } ?? 0
        list.insert(name, at: at)
        return list
    }

    /// Check the stored tab names and tab order against the daemon that is
    /// running, and forget them if they were kept for another. True if the
    /// daemon is not the one they were last checked against.
    @discardableResult
    private func checkDaemon() -> Bool {
        guard let start = Daemon.startedAt else { return false }
        if let known = daemonStart, abs(known.timeIntervalSince(start)) < 0.001 { return false }
        daemonStart = start
        nameStore.validate(daemonStart: start)
        tabOrderStore.validate(daemonStart: start)
        putAwayStore.validate(daemonStart: start)
        let kept = UserDefaults.standard.data(forKey: Self.unseenDoneKey)
            .flatMap { try? JSONDecoder().decode(UnseenDone.self, from: $0) }
        unseenDone = kept.flatMap { abs($0.daemonStart.timeIntervalSince(start)) < 0.001 ? $0.tabs : nil } ?? []
        return true
    }

    // MARK: - intents

    /// Every mutation enters here, and now says which window asked.
    ///
    /// The window rides as an envelope rather than as a case on `Intent`:
    /// what was asked and who asked it are different questions, and putting
    /// the second inside the first would have taught every view below the UI
    /// that windows exist — which is the one thing the layering forbids.
    func dispatch(_ intent: Intent, from window: WindowID) {
        Trace.log("intent", "\(window) \(intent)")
        switch intent {
        case .activateWorkspace(let name):
            guard let workspace = workspaces.first(where: { $0.name == name }) else { return }
            if workspace.tabs.isEmpty {
                // Entering an empty workspace means opening a tab in it.
                dispatch(.newTab(in: name), from: window)
            } else {
                activate(workspace.lastTabID ?? workspace.tabs.first?.id, in: window)
                publish()
                renderer(window)?.focusActiveTerminal()
            }

        case .activateTab(let id):
            activate(id, in: window)
            publish()
            renderer(window)?.focusActiveTerminal()

        case .showAnotherTab(let id):
            // Only if this window was the one showing it. Every other window
            // is entitled to go on showing that tab, and a window that was
            // already somewhere else must not be moved for somebody else's
            // gesture.
            guard views[window]?.tab == id, let tabs = workspace(for: window)?.tabs
            else { return }
            guard let at = tabs.firstIndex(where: { $0.id == id }) else { return }
            // The one after, or the one before at the end of the row — the
            // neighbour, the same one a closed tab would fall back to.
            let neighbour = at + 1 < tabs.count ? tabs[at + 1] : (at > 0 ? tabs[at - 1] : nil)
            activate(neighbour?.id, in: window)
            publish()
            renderer(window)?.focusActiveTerminal()

        case .activateTabIndex(let index):
            guard let tabs = workspace(for: window)?.tabs, !tabs.isEmpty else { return }
            let resolved = index == -1 ? tabs.count - 1 : index
            guard tabs.indices.contains(resolved) else { return }
            activate(tabs[resolved].id, in: window)
            publish()

        case .nextTab, .previousTab:
            guard let workspace = workspace(for: window), workspace.tabs.count > 1,
                  let current = workspace.tabs.firstIndex(where: { $0.id == views[window]?.tab })
            else { return }
            let step = { if case .nextTab = intent { return 1 } else { return -1 } }()
            let next = (current + step + workspace.tabs.count) % workspace.tabs.count
            activate(workspace.tabs[next].id, in: window)
            publish()

        case .nextWorkspace, .previousWorkspace:
            // In the order the sidebar shows them — this window's carried
            // list, which is the order somebody arranged — so stepping
            // through them by keyboard lands where the eye expects.
            guard let view = views[window], view.workspaces.count > 1,
                  let current = view.workspaces.firstIndex(where: { $0 == view.workspace })
            else { return }
            let step = { if case .nextWorkspace = intent { return 1 } else { return -1 } }()
            let next = (current + step + view.workspaces.count) % view.workspaces.count
            // Through the intent rather than around it: entering an empty
            // workspace has to open a tab in it, and that rule lives there.
            dispatch(.activateWorkspace(view.workspaces[next]), from: window)

        case .focusBack, .focusForward:
            // Over what closed since, and over where the keyboard already is. Arriving records nothing: the path
            // says that place is the one it is at (`FocusHistory.visit`).
            let here = shownTab(in: window).map { FocusPlace(tab: $0.id, pane: focusedPane(of: $0, in: window)) }
            let step = { if case .focusBack = intent { return -1 } else { return 1 } }()
            guard let place = focusHistories[window]?.step(step, from: here, alive: { [workspaces] place in
                guard let tab = workspaces.first(where: { $0.name == place.tab.workspace })?
                    .tabs.first(where: { $0.id == place.tab }), tab.owns(pane: place.pane)
                else { return false }
                // A floating pane put away holds no keyboard until it is shown again (⌥⌘M).
                return tab.floats[place.pane]?.mode != .minimized
            }), let tab = workspaces.first(where: { $0.name == place.tab.workspace })?
                .tabs.first(where: { $0.id == place.tab })
            else {
                Trace.log("history", "\(step < 0 ? "back" : "forward"): nowhere to go")
                renderer(window)?.refuse()
                return
            }
            Trace.log("history", "\(step < 0 ? "back" : "forward") to \(place.tab)/\(place.pane)")
            activate(place.tab, in: window)
            views[window]?.focusedPane[place.tab] = place.pane
            tab.noteFocus(pane: place.pane)
            publish()
            renderer(window)?.focusActiveTerminal()

        case .newTab(let name):
            // A window carrying no workspaces has nowhere to put a tab, and
            // silently doing nothing makes an empty window a dead end. Ask
            // where first — the picker is the door every workspace is behind.
            guard let name = name ?? views[window]?.workspace else {
                dispatch(.togglePicker, from: window)
                return
            }
            do {
                let id = try Daemon.newTab(in: name, cwd: directory(of: name))
                refreshFromDaemon()
                activate(TabID(workspace: name, root: id), in: window)
                publish()
            } catch {
                renderer(window)?.present(error: error.localizedDescription)
            }

        case .newWorkspace(let raw):
            let name = raw.trimmingCharacters(in: .whitespaces)
            guard !name.isEmpty else { return }
            let isNew = !workspaces.contains { $0.name == name }
            dispatch(.newTab(in: name), from: window)
            // A workspace made now enters Claude at once: its first tab is its general tab (`keep geral iniciar`),
            // and others open only from the + or from that tab's AI.
            if isNew, let first = views[window]?.tab, first.workspace == name {
                // Drawn as the general tab at once: listed under the header until the core said so, it flashed in
                // and out of the list (24/11/2026).
                general.insert(first)
                publish()
                DispatchQueue.global(qos: .userInitiated).async { TabRestore.startGeneral(workspace: name, tab: first.root) }
            }

        case .closeTab(let id):
            guard let id = id ?? views[window]?.tab else { return }
            askToEnd(worktreeTargets(of: [id]), Confirmation(
                title: "Fechar a aba “\(tabName(id))”?",
                detail: Self.endingLater("nela"),
                action: "Fechar Aba"
            ), about: "desta aba", from: window) { [weak self] in self?.close(tab: id, from: window) ?? .failed }

        case .closePane(let pane):
            guard let tab = shownTab(in: window) else { return }
            let alone = tab.panes.isEmpty
            // The daemon tab this ends: the tab itself when it has no
            // splits, else the one pane — whose conversation, if it has one,
            // ends with it as surely as a tab's does.
            let requested = pane ?? tab.focusedPane
            let ending = tab.owns(pane: requested) ? requested : tab.id.root
            let asked = tab.id
            askToEnd([Worktrees.Target(workspace: tab.id.workspace, tabs: [ending])], Confirmation(
                title: alone ? "Fechar a aba “\(tabName(tab.id))”?" : "Fechar este painel?",
                detail: alone ? Self.endingLater("nela") : Self.endingLater("nele", "o"),
                action: alone ? "Fechar Aba" : "Fechar Painel"
            ), about: alone ? "desta aba" : "deste painel", from: window) { [weak self] in
                // The pane the question named, in the tab it named — not
                // whichever has the focus when yes is clicked.
                guard let self, self.shownTab(in: window)?.id == asked else { return .failed }
                return self.close(pane: ending, from: window)
            }

        case .reopenClosedTab:
            reopenClosedTab(in: window)

        case .removeWorkspace(let name):
            guard var view = views[window], view.workspaces.contains(name) else { return }
            view.workspaces.removeAll { $0 == name }
            // Out of the last window showing it: put away, so that it stays out
            // of sight — across a relaunch and a reboot too — until somebody
            // goes to it.
            if !views.contains(where: { $0.key != window && $0.value.workspaces.contains(name) }) {
                putAwayStore.insert(name)
            }
            // Standing in the one being put away: step to a neighbour rather
            // than leaving the window pointed at something it no longer lists.
            if view.workspace == name {
                view.workspace = view.workspaces.first
                view.tab = nil
            }
            views[window] = view
            if let next = views[window]?.workspace,
               let entity = workspaces.first(where: { $0.name == next }) {
                activate(entity.lastTabID ?? entity.tabs.first?.id, in: window)
            }
            publish()

        case .killWorkspace(let name):
            let tabs = workspaces.first { $0.name == name }?.tabs.map(\.id) ?? []
            askToEnd(worktreeTargets(of: tabs), Confirmation(
                title: "Fechar o workspace “\(nameStore.workspace(name) ?? name)”?",
                detail: "Todas as abas dele serão encerradas, em todas as janelas.",
                action: "Fechar Workspace"
            ), about: "deste workspace", from: window) { [weak self] in
                self?.kill(workspace: name, from: window) == true ? .ended : .failed
            }

        case .split(let direction):
            guard let workspace = workspace(for: window), let tab = shownTab(in: window) else { return }
            do {
                // Split off a pane of THIS tab or off nothing. Focus is
                // reported by views, and views are moved, rebuilt and handed
                // the responder by AppKit for reasons of its own — so the id
                // that arrives is a claim, and a claim about another tab must
                // not decide where new work is put. The root is the honest
                // fallback: it is the one pane a tab always has.
                let target = tab.owns(pane: tab.focusedPane) ? tab.focusedPane : tab.id.root
                let pane = try Daemon.newTab(
                    in: workspace.name,
                    // A pane splits off the work in front of you, so it opens
                    // where that work is rather than at home.
                    cwd: SurfacePool.shared
                        .currentDirectory(workspace: workspace.name, tab: target) ?? "",
                    splitOf: target,
                    splitDir: direction)
                // Re-list first: a tab only accepts focus on a pane it owns,
                // and it does not own this one until the daemon has been
                // asked again. Noting it earlier is a note that gets refused,
                // which leaves focus on the root — and then every further
                // split hangs off the root instead of off the pane you are in.
                refreshFromDaemon()
                if let tab = shownTab(in: window) {
                    tab.noteFocus(pane: pane)
                    views[window]?.focusedPane[tab.id] = pane
                }
                publish()
            } catch {
                renderer(window)?.present(error: error.localizedDescription)
            }

        case .toggleFloat(let requested):
            guard let tab = shownTab(in: window) else { return }
            let focused = focusedPane(of: tab, in: window)
            let pane = requested.flatMap { tab.owns(pane: $0) ? $0 : nil } ?? focused
            let now = tab.floats[pane] ?? PaneFloat()
            Trace.log("float", "toggle \(tab.id)/\(pane) (focused \(focused)): \(now.mode)")
            // Something stays in the split: a pane that is the whole of it does not float.
            guard now.floats || tab.layout.split.count > 1 else {
                renderer(window)?.refuse()
                return
            }
            setFloat(now.with(now.floats ? .none : .shown), of: pane, in: tab, focusing: pane, for: window)

        case .toggleMinimizeFloat:
            guard let tab = shownTab(in: window) else { return }
            let layout = tab.layout
            let focused = focusedPane(of: tab, in: window)
            guard let pane = layout.minimizeTarget(focused: focused), let now = tab.floats[pane] else {
                renderer(window)?.refuse()
                return
            }
            let putAway = now.mode != .minimized
            // Put away, the keyboard goes back to the split; shown again, it goes to the pane.
            let next = putAway ? (pane == focused ? layout.root : focused) : pane
            setFloat(now.with(putAway ? .minimized : .shown), of: pane, in: tab, focusing: next, for: window)

        case .placeFloat(let id, let pane, let float):
            guard views[window]?.tab == id, let tab = shownTab(in: window), tab.owns(pane: pane) else { return }
            setFloat(float, of: pane, in: tab, focusing: float.mode == .minimized ? nil : pane, for: window)

        case .noteWaitRead(let id, let since, let asks):
            noteWaitRead(id, since: since, asks: asks)

        case .focusPane(let tab, let pane):
            // Only the tab on screen can report focus. A hidden tab's surface
            // taking the responder is AppKit tidying up, not the person
            // moving — and acting on it would aim the next split at a pane in
            // another tab, which is where the new pane would then appear.
            guard views[window]?.tab == tab, let entity = shownTab(in: window),
                  entity.owns(pane: pane)
            else {
                Trace.log("focus", "pane \(tab)/\(pane) not taken")
                return
            }
            Trace.log("focus", "pane \(tab)/\(pane)")
            views[window]?.focusedPane[tab] = pane
            entity.noteFocus(pane: pane)
            publish()

        case .notePaneTitle(let id, let pane, let title):
            // A tab wears its root pane's title — that is the rule the
            // daemon's listing follows too, and the two must not disagree
            // between polls. A split's other panes rename nothing.
            guard pane == id.root,
                  let workspace = workspaces.first(where: { $0.name == id.workspace }),
                  let tab = workspace.tabs.first(where: { $0.id == id }),
                  tab.noteTitle(title)
            else { return }
            refreshOpenLists()
            publish()

        case .renameTab(let id, let name):
            nameStore.setTab(id, to: Self.chosenName(name))
            // A conversation running in the tab is called what the tab is.
            if let chosen = Self.chosenName(name), claudeTabs().contains(id) {
                pendingClaudeNames[id] = chosen
                sendPendingClaudeNames(claudeActivities)
            }
            refreshOpenLists()
            publish()
            // Wherever the name was typed, the keyboard goes back to the work.
            renderer(window)?.focusActiveTerminal()

        case .confineWorkspace(let workspace, let folder):
            WorkspaceConfinement.set(folder, for: workspace)
            publish()

        case .sleepWorkspace(let name):
            let ids = workspaces.first { $0.name == name }?.tabs.map(\.id) ?? []
            guard !ids.isEmpty, sleepingNow.isDisjoint(with: ids) else { return }
            let label = nameStore.workspace(name) ?? name
            renderer(window)?.confirm(Confirmation(
                title: "Hibernar o workspace “\(label)”?",
                detail: ids.count == 1
                    ? "A conversa da aba geral sai da memória e para. Ela volta quando você abrir o workspace."
                    : "A aba geral e as outras \(ids.count - 1) abas dele saem da memória: as conversas param e cada "
                        + "uma volta quando você abrir a aba. As que estiverem trabalhando ou esperando você ficam como estão.",
                action: "Hibernar Workspace"
            )) { [weak self] in
                guard let self else { return }
                self.sleepingNow.formUnion(ids)
                self.publish()
                DispatchQueue.global(qos: .userInitiated).async { [weak self] in
                    let refusal = TabRestore.sleepNow(workspace: name, tab: nil)
                    DispatchQueue.main.async {
                        guard let self else { return }
                        self.sleepingNow.subtract(ids)
                        if let now = self.sleepingTabs.refresh() { self.asleep = now }
                        self.publish()
                        if let refusal {
                            let said = refusal.trimmingCharacters(in: CharacterSet(charactersIn: ". "))
                            self.renderer(window)?.present(error: "Não deu para hibernar o workspace “\(label)”: \(said).")
                        }
                    }
                }
            }

        case .sleepTab(let id):
            guard !sleepingNow.contains(id) else { return }
            sleepingNow.insert(id)
            publish()
            let title = tabName(id)
            DispatchQueue.global(qos: .userInitiated).async { [weak self] in
                let refusal = TabRestore.sleepNow(workspace: id.workspace, tab: id.root)
                DispatchQueue.main.async {
                    guard let self else { return }
                    self.sleepingNow.remove(id)
                    // The file the sidebar reads has changed: see it now, not at the next poll.
                    if let now = self.sleepingTabs.refresh() { self.asleep = now }
                    self.publish()
                    // A button that does nothing says nothing: say why it did not.
                    if let refusal {
                        let said = refusal.trimmingCharacters(in: CharacterSet(charactersIn: ". "))
                        self.renderer(window)?.present(
                            error: "Não deu para hibernar a aba “\(title)”: \(said).")
                    }
                }
            }

        case .pauseTab(let id):
            guard !pausingNow.contains(id) else { return }
            let resume = paused.contains(id)
            pausingNow.insert(id)
            publish()
            let title = tabName(id)
            DispatchQueue.global(qos: .userInitiated).async { [weak self] in
                let refusal = TabRestore.pause(workspace: id.workspace, tab: id.root, resume: resume)
                DispatchQueue.main.async {
                    guard let self else { return }
                    self.pausingNow.remove(id)
                    if let now = self.pausedTabs.refresh() { self.paused = now }
                    self.publish()
                    if let refusal {
                        let said = refusal.trimmingCharacters(in: CharacterSet(charactersIn: ". "))
                        self.renderer(window)?.present(
                            error: "Não deu para \(resume ? "retomar" : "pausar") a aba “\(title)”: \(said).")
                    }
                }
            }

        case .pauseWorkspace(let name):
            let ids = Set(workspaces.first { $0.name == name }?.tabs.map(\.id) ?? [])
            guard !ids.isEmpty, pausingNow.isDisjoint(with: ids) else { return }
            // All paused: the press resumes what the workspace's pause stopped; otherwise it pauses them all.
            let resume = ids.isSubset(of: paused)
            let label = nameStore.workspace(name) ?? name
            pausingNow.formUnion(ids)
            publish()
            DispatchQueue.global(qos: .userInitiated).async { [weak self] in
                let refusal = TabRestore.pause(workspace: name, tab: nil, resume: resume)
                DispatchQueue.main.async {
                    guard let self else { return }
                    self.pausingNow.subtract(ids)
                    if let now = self.pausedTabs.refresh() { self.paused = now }
                    self.publish()
                    if let refusal {
                        let said = refusal.trimmingCharacters(in: CharacterSet(charactersIn: ". "))
                        self.renderer(window)?.present(
                            error: "Não deu para \(resume ? "retomar" : "pausar") o workspace “\(label)”: \(said).")
                    }
                }
            }

        case .renameWorkspace(let workspace, let name):
            nameStore.setWorkspace(workspace, to: Self.chosenName(name))
            refreshOpenLists()
            publish()
            renderer(window)?.focusActiveTerminal()

        case .setSidebar(let geometry):
            let state = sidebarStore.state(for: window).withGeometry(of: geometry)
            sidebarStore.save(state, for: window)
            publish()

        case .moveTab(let id, let to, let before):
            let newRoot: UInt32
            do {
                newRoot = try Daemon.moveTab(id.root, from: id.workspace, to: to)
            } catch {
                renderer(window)?.present(error: error.localizedDescription)
                return
            }
            // The old filing goes with the tab: surfaces keyed by the old
            // name would otherwise hold clients on ids the daemon reissued.
            SurfacePool.shared.discard(workspace: id.workspace, tab: id.root)
            // And so does the name somebody gave it.
            nameStore.moveTab(from: id, to: TabID(workspace: to, root: newRoot))
            claudeModes[TabID(workspace: to, root: newRoot)] = claudeModes.removeValue(forKey: id)
            claudeActivities[TabID(workspace: to, root: newRoot)] = claudeActivities.removeValue(forKey: id)
            waitingSince[TabID(workspace: to, root: newRoot)] = waitingSince.removeValue(forKey: id)
            refreshFromDaemon()
            // Land where it was dropped, not where the daemon appended it.
            if let target = workspaces.first(where: { $0.name == to }) {
                var order = target.tabs.map(\.id.root).filter { $0 != newRoot }
                let at = before.flatMap { order.firstIndex(of: $0) } ?? order.count
                order.insert(newRoot, at: at)
                tabOrderStore.save(order, in: to)
                target.reorder(order)
            }
            // The window that carried it follows it; a window that was merely
            // showing it has lost it, and reconcile will hand that window a
            // neighbour the way it does when a tab dies.
            if views[window]?.tab == id {
                activate(TabID(workspace: to, root: newRoot), in: window)
            }
            publish()

        case .toggleDisclosure(let name):
            var state = sidebarStore.state(for: window)
            if state.folded.remove(name) == nil { state.folded.insert(name) }
            sidebarStore.save(state, for: window)
            publish()

        case .toggleVerticalTabs:
            var state = sidebarStore.state(for: window)
            state.verticalTabs.toggle()
            sidebarStore.save(state, for: window)
            publish()

        case .togglePicker:
            guard views[window]?.picker?.mode != .goTo else {
                dispatch(.closePicker, from: window)
                return
            }
            // Built before the assignment, not inside it. `views[window]?...`
            // begins modifying `views`, and the list now reads `views` to
            // find out where this window is — two accesses to one property at
            // once, which Swift stops dead at runtime and says nothing about
            // at build time.
            let items = Trace.time("picker", "items") { pickerItems(for: window) }
            views[window]?.picker = PickerModel(
                mode: .goTo, matches: [:], scopeLabel: nil, query: "",
                items: items, previewOf: nil, previewText: "")
            Trace.time("picker", "publish") { publish() }
            // zoxide is a process launch; the list opens on what is already
            // known and grows a moment later rather than waiting for it.
            loadDestinations(for: window)

        case .togglePalette(let catalog):
            guard views[window]?.picker?.mode != .palette(catalog) else {
                dispatch(.closePicker, from: window)
                return
            }
            let commands = Trace.time("palette", "items \(catalog)") {
                Self.paletteItems(catalog)
            }
            views[window]?.picker = PickerModel(
                mode: .palette(catalog), matches: [:], scopeLabel: nil, query: "",
                items: commands, previewOf: nil, previewText: "")
            Trace.time("palette", "publish") { publish() }

        case .toggleSearch(let global):
            let wanted = PickerModel.Mode.search(global: global)
            guard views[window]?.picker?.mode != wanted else {
                dispatch(.closePicker, from: window)
                return
            }
            let label: String
            if global {
                label = "everywhere"
            } else if let tab = shownTab(in: window) {
                let title = displayTitle(of: tab)
                label = "\(tab.id.workspace) › "
                    + Self.numberedTitle(
                        title.isEmpty ? "tab \(tab.id.root)" : title, of: tab.id, general: general.contains(tab.id))
            } else {
                label = "this pane"
            }
            views[window]?.picker = PickerModel(
                mode: wanted, matches: [:], scopeLabel: label, query: "",
                items: [], previewOf: nil, previewText: "")
            publish()

        case .setPickerQuery(let query):
            guard var open = views[window]?.picker else { return }
            open.query = query
            views[window]?.picker = open
            guard case .search(let global) = open.mode else { return }
            views[window]!.searchGeneration += 1
            let generation = views[window]!.searchGeneration
            guard !query.isEmpty else {
                views[window]?.picker?.items = []
                publish()
                return
            }
            // Blocking socket work, off the main thread, and only the newest
            // answer is kept: typing produces a question per keystroke and
            // they do not come back in order.
            // The pane you are in, unless the search is global.
            let scope: (workspace: String, tab: UInt32)? = global
                ? nil
                : shownTab(in: window).map { ($0.id.workspace, focusedPane(of: $0, in: window)) }
            DispatchQueue.global(qos: .userInitiated).async {
                let hits = (try? Daemon.search(query, scope: scope)) ?? []
                DispatchQueue.main.async { [weak self] in
                    guard let self, self.views[window]?.searchGeneration == generation,
                          case .search = self.views[window]?.picker?.mode
                    else { return }
                    var items: [PickerModel.Item] = []
                    var matches: [String: PickerModel.Match] = [:]
                    for hit in hits {
                        // The daemon searches panes, and reports the pane's own
                        // id. Only a root id names a tab, so a hit inside a
                        // split has to be resolved back to the tab holding it
                        // — without this the row is inert, because activating
                        // an id that is nobody's tab does nothing.
                        let tab = self.tab(holding: hit.tab, in: hit.workspace)
                            ?? TabID(workspace: hit.workspace, root: hit.tab)
                        let item = PickerModel.Item(
                            kind: .hit(tab, pane: hit.tab, line: hit.line, fromEnd: hit.fromEnd),
                            workspace: hit.workspace,
                            context: "",
                            title: hit.text.isEmpty ? " " : hit.text,
                            detail: "\(hit.line + 1)",
                            command: "",
                            path: "",
                            busy: false,
                            lastActive: nil
                        )
                        items.append(item)
                        let start = Int(hit.matchStart)
                        matches[item.id] = PickerModel.Match(
                            range: start..<(start + Int(hit.matchLength)),
                            before: hit.before,
                            after: hit.after,
                            group: "\(hit.workspace) › tab \(hit.tab)"
                        )
                    }
                    self.views[window]?.picker?.items = items
                    self.views[window]?.picker?.matches = matches
                    self.publish()
                }
            }

        case .movePane(let pane, let target, let side):
            guard let workspace = workspace(for: window), pane != target,
                  let source = workspace.tabs.first(where: { $0.owns(pane: pane) }),
                  let destination = workspace.tabs.first(where: { $0.owns(pane: target) })
            else { return }
            // A pane's place is its parent and the direction it sits in. To
            // land on the right or below, the newcomer simply hangs off the
            // pane it was dropped on — panes are always the second half of
            // the split they make. To land on the left or above, the two
            // change roles instead: the newcomer takes the other's place and
            // the other becomes its pane. Both are the same thing said from
            // opposite ends, which is why the daemon takes them together.
            let mine = place(of: pane, in: source)
            let theirs = place(of: target, in: destination)
            var moves = vacating(pane, in: source)
            switch side {
            case .right:
                moves.append(Daemon.Move(tab: pane, splitOf: target, splitDir: 1))
            case .bottom:
                moves.append(Daemon.Move(tab: pane, splitOf: target, splitDir: 2))
            case .left:
                moves.append(
                    Daemon.Move(tab: pane, splitOf: theirs.parent, splitDir: theirs.dir))
                moves.append(Daemon.Move(tab: target, splitOf: pane, splitDir: 1))
            case .top:
                moves.append(
                    Daemon.Move(tab: pane, splitOf: theirs.parent, splitDir: theirs.dir))
                moves.append(Daemon.Move(tab: target, splitOf: pane, splitDir: 2))
            case .onto:
                moves.append(
                    Daemon.Move(tab: pane, splitOf: theirs.parent, splitDir: theirs.dir))
                moves.append(Daemon.Move(tab: target, splitOf: mine.parent, splitDir: mine.dir))
            }
            rearrange(moves, in: workspace.name, focusing: pane, for: window)

        case .detachPane(let pane):
            guard let workspace = workspace(for: window),
                  let source = workspace.tabs.first(where: { $0.owns(pane: pane) }),
                  !source.panes.isEmpty
            else { return }
            var moves = vacating(pane, in: source)
            moves.append(Daemon.Move(tab: pane, splitOf: 0, splitDir: 0))
            rearrange(moves, in: workspace.name, focusing: pane, for: window)

        case .reorderTabs(let ids, let name):
            let target = name.flatMap { n in workspaces.first { $0.name == n } }
                ?? workspace(for: window)
            guard let workspace = target, !ids.isEmpty else { return }
            tabOrderStore.save(ids, in: workspace.name)
            workspace.reorder(ids)
            publish()

        case .reorderWorkspaces(let from, let to):
            // The list this window carries is its order — there is nothing
            // else to record, and nothing for another window to disagree with.
            guard var names = views[window]?.workspaces else { return }
            names.move(fromOffsets: from, toOffset: to)
            views[window]?.workspaces = names
            publish()

        case .closePicker:
            views[window]?.picker = nil
            publish()
            renderer(window)?.focusActiveTerminal()

        case .previewPickerItem(let id):
            guard var open = views[window]?.picker else { return }
            // Already the one being shown. A list rebuilt under an unchanged
            // selection — which is what a tab renaming itself does — is not a
            // new question, and answering it again blanks the preview and
            // asks the daemon for a screen it has already handed over.
            guard open.previewOf != id else { return }
            open.previewOf = id
            open.previewText = ""
            views[window]?.picker = open
            publish()
            guard let id, let item = open.items.first(where: { $0.id == id }) else { return }
            // Not on this keystroke. Holding ↓ through a list walks a row per
            // frame, and each row asked the daemon for a screen and then laid
            // one out — work for a row nobody stopped on. A short wait spends
            // it only on the row that was actually arrived at.
            previewGeneration += 1
            let generation = previewGeneration
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.06) { [weak self] in
                guard let self, self.previewGeneration == generation,
                      self.views[window]?.picker?.previewOf == id
                else { return }
                switch item.kind {
                case .running(let tab):
                    self.loadPreview(of: tab, pane: tab.root, for: id, in: window)
                // The pane that matched, not the tab's root: previewing the
                // root of a split shows something the search never looked at.
                case .hit(let tab, let pane, _, _):
                    self.loadPreview(of: tab, pane: pane, for: id, in: window)
                case .destination, .command, .theme, .fontFamily, .cursorEffect: break
                }
            }

        case .choosePickerItem(let id):
            guard let item = views[window]?.picker?.items.first(where: { $0.id == id }) else { return }
            views[window]?.picker = nil
            switch item.kind {
            case .running(let tab):
                dispatch(.activateTab(tab), from: window)
            case .destination(let path):
                openWorkspace(at: path, in: window)
            case .hit(let tab, let pane, _, let fromEnd):
                // Land on the tab, then on the pane inside it, then on the
                // line. The pane is mounted by the publish above, so the
                // scroll is asked for after it, not before.
                activate(tab, in: window)
                workspaces.first { $0.name == tab.workspace }?
                    .tabs.first { $0.id == tab }?
                    .noteFocus(pane: pane)
                publish()
                renderer(window)?.focusActiveTerminal()
                Trace.log("scroll", "hit \(tab.workspace)/\(pane) back \(fromEnd)")
                SurfacePool.shared.existing(window: window, workspace: tab.workspace, tab: pane)?
                    .scrollBack(lines: Int(fromEnd))
            case .command, .theme, .fontFamily, .cursorEffect:
                // Run by the layer that can: a window is opened by AppKit and
                // a theme is worn by libghostty, and neither is anything this
                // one holds.
                break
            }

        case .chooseAccount(let id, let key, let label, let origin):
            guard let tab = workspaces.first(where: { $0.name == id.workspace })?
                .tabs.first(where: { $0.id == id })
            else { return }
            if key == AIHelper.Service.gemini.rawValue {
                signIn(.gemini, beside: id, from: window)
                return
            }
            if key == AccountMenu.decepticonKey {
                openDecepticon(beside: id, from: window)
                return
            }
            // What it is on already is no change, whichever menu said it.
            guard key != aiAccount(of: tab) else { return }
            switchAccount(id, to: key, label: label, interrupting: false, origin: origin, from: window)

        case .signIn(let service):
            signIn(service, from: window)

        case .removeAccount(let key):
            askToRemoveAccount(key, from: window)

        case .askPassword:
            askPassword(from: window)

        case .askEmail:
            askEmail(from: window)

        case .askPairing:
            renderer(window)?.askPairing()

        case .dismissPickerItem(let id):
            guard let item = views[window]?.picker?.items.first(where: { $0.id == id }),
                  case .running(let tab) = item.kind
            else { return }
            // Only the root: `dismiss` closes no panes.
            askToEnd([Worktrees.Target(workspace: tab.workspace, tabs: [tab.root])], Confirmation(
                title: "Fechar a aba “\(tabName(tab))”?",
                detail: Self.endingLater("nela"),
                action: "Fechar Aba"
            ), about: "desta aba", from: window) { [weak self] in
                self?.dismiss(tab: tab, from: window) ?? .failed
            }
        }
    }

    // MARK: - a tab's AI and account

    /// The account a tab's AI was put on: what the core said, what it has
    /// just been told to do, or — for an AI it has not described yet — the
    /// one such an AI starts on.
    private func aiAccount(of tab: TabEntity) -> String? {
        aiAccounts.account(
            workspace: tab.id.workspace, tab: tab.id.root,
            program: AIProgramKind(command: aiProgram(of: tab)))
    }

    /// The account a tab's AI runs on now, when the core could tell.
    private func aiRunning(of tab: TabEntity) -> String? {
        aiAccounts.running(
            workspace: tab.id.workspace, tab: tab.id.root,
            program: AIProgramKind(command: aiProgram(of: tab)))
    }

    /// What `keep ia abas` answered, asked for at `askedAt` (unix ms): taken
    /// when it is about the daemon the app is using, and shown when it
    /// changes what a tab says.
    func adoptTabAccounts(_ answer: Data, askedAt: Double) {
        let daemon = Daemon.lastInfo
        guard aiAccounts.adopt(
            answer, askedAt: askedAt, daemonPid: daemon?.pid, daemonStartedMs: daemon?.startedMs)
        else { return }
        publish()
    }

    /// Ask the core to put a tab's AI on another account, off the main
    /// thread — it may be seconds at it: it waits for the program to leave
    /// and comes back with the conversation on the new one.
    ///
    /// A tab at work is not interrupted without a yes: the core says it is
    /// busy, the question goes up on this window, and a yes asks again,
    /// allowed to interrupt. Anything else it refuses is said, in its words.
    /// A yes is remembered for the tab until the core describes the tab
    /// again, so the menu and the sidebar say it at once.
    private func switchAccount(
        _ id: TabID, to key: String, label: String, interrupting: Bool, origin: AIHelper.ChoiceOrigin,
        from window: WindowID
    ) {
        guard switching[id] == nil else {
            Trace.log("ia", "\(id) is being switched already; \(key) dropped")
            return
        }
        let title = tabName(id)
        switching[id] = title
        publish()
        Trace.log("ia", "switching \(id) to \(key)\(interrupting ? ", interrupting it" : "")")
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            let answer = AIHelper.switchAccount(
                workspace: id.workspace, tab: id.root, to: key, interrupt: interrupting, origin: origin)
            DispatchQueue.main.async {
                guard let self else { return }
                self.switching.removeValue(forKey: id)
                switch answer {
                case .success(let done):
                    Trace.log("ia", "\(id) on \(key): \(done)")
                    self.nameStore.preserveTab(id, title: title)
                    self.refreshOpenLists()
                    self.aiAccounts.note(workspace: id.workspace, tab: id.root, key: key)
                    self.publish()
                    // What the tab runs on now — the account following the
                    // order took it to — asked at once rather than in five
                    // seconds.
                    AITabWatcher.current?.refresh()
                case .failure(let problem) where problem.reason == "ocupada" && !interrupting:
                    Trace.log("ia", "\(id) is busy: asking")
                    self.renderer(window)?.ask(Confirmation(
                        title: "A aba “\(self.tabName(id))” está ocupada",
                        detail: problem.detail
                            + "\n\nPassar agora para \(label) interrompe o que ela está fazendo.",
                        action: "Interromper e trocar agora"
                    )) { [weak self] in
                        self?.switchAccount(id, to: key, label: label, interrupting: true, origin: origin, from: window)
                    }
                case .failure(let problem) where problem.reason == "precisa-login":
                    self.nameStore.preserveTab(id, title: title)
                    // Not a failure: the core is waiting on a login of the
                    // account's own, in a tab it opened, and switches this
                    // one when that is through. That tab is where the person
                    // goes next, so it is the one shown.
                    let login = problem.login.map {
                        TabID(workspace: $0.workspace ?? id.workspace, root: $0.tab)
                    }
                    Trace.log("ia", "\(id) waits for a login to \(key)\(login.map { " in \($0)" } ?? "")")
                    if let login {
                        self.refreshFromDaemon()
                        self.activate(login, in: window)
                        self.publish()
                        self.renderer(window)?.focusActiveTerminal()
                    }
                    self.renderer(window)?.present(
                        problem: "Falta aprovar \(label) no navegador", detail: problem.detail)
                case .failure(let problem):
                    Trace.log("ia", "\(id) not switched (\(problem.reason ?? "?")): \(problem.detail)")
                    self.renderer(window)?.present(
                        problem: "Não deu para trocar a IA da aba", detail: problem.detail)
                }
            }
        }
    }

    /// Ask the core for a login to another account (or for the Jev's key on
    /// OpenRouter), in a new tab of this window's workspace, and go to that
    /// tab when it is there.
    private func signIn(_ service: AIHelper.Service, beside tab: TabID? = nil, from window: WindowID) {
        guard !signingIn.contains(window) else { return }
        let workspace = tab?.workspace ?? views[window]?.workspace ?? views[window]?.workspaces.first ?? NSUserName()
        signingIn.insert(window)
        Trace.log("ia", "sign in to \(service.rawValue) in \(workspace)")
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            let answer = AIHelper.signIn(service, workspace: workspace, beside: tab?.root)
            DispatchQueue.main.async {
                guard let self else { return }
                self.signingIn.remove(window)
                switch answer {
                case .success(let opened):
                    Trace.log("ia", "login in \(opened.workspace)/\(opened.tab)")
                    self.refreshFromDaemon()
                    self.activate(TabID(workspace: opened.workspace, root: opened.tab), in: window)
                    self.publish()
                    self.renderer(window)?.focusActiveTerminal()
                case .failure(let problem):
                    Trace.log("ia", "no login (\(problem.reason ?? "?")): \(problem.detail)")
                    self.renderer(window)?.present(
                        problem: service == .gemini ? "Não deu para abrir o Gemini" : "Não deu para abrir o login",
                        detail: problem.detail)
                }
            }
        }
    }

    /// Opens a new tab in this window's workspace running the Decepticon — an
    /// outside pentest tool, not an AI account — in the folder of the tab its
    /// menu was on, and goes to it. The tool must be installed and its Docker
    /// running; until then the tab shows the shell's "command not found".
    private func openDecepticon(beside tab: TabID, from window: WindowID) {
        let workspace = tab.workspace
        let cwd = SurfacePool.shared.currentDirectory(workspace: workspace, tab: tab.root)
            ?? directory(of: workspace)
        Trace.log("ia", "open decepticon in \(workspace)")
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            do {
                let id = try Daemon.newTab(in: workspace, cwd: cwd)
                // decepticon-keep sobe o Decepticon pela conta de IA da aba de onde foi aberto (pedido de 29/12/2026).
                try Daemon.sendInput(Array("decepticon-keep\n".utf8), workspace: workspace, tab: id)
                DispatchQueue.main.async {
                    guard let self else { return }
                    self.refreshFromDaemon()
                    self.activate(TabID(workspace: workspace, root: id), in: window)
                    self.publish()
                    self.renderer(window)?.focusActiveTerminal()
                }
            } catch {
                Trace.log("ia", "no decepticon tab: \(error)")
            }
        }
    }

    /// Ask before deleting an AI account (the footer's trash): the core says what it would do — which account,
    /// what leaves this Mac, where its tabs go, and whether it is the last of its service — in the words of the
    /// sheet, and only a yes to it deletes the account. The deleting is the footer's, which says how it went.
    private func askToRemoveAccount(_ key: String, from window: WindowID) {
        guard !askingToRemove.contains(window) else { return }
        askingToRemove.insert(window)
        Trace.log("ia", "conta: \(key) excluir? (perguntando ao keep ia)")
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            let plan = AIHelper.removalPlan(key)
            DispatchQueue.main.async {
                guard let self else { return }
                self.askingToRemove.remove(window)
                switch plan {
                case .success(let plan):
                    self.renderer(window)?.confirm(
                        Confirmation(title: plan.title, detail: plan.detail, action: plan.action)
                    ) {
                        UsageMonitor.shared.remove(plan.key, last: plan.last)
                    }
                case .failure(let problem):
                    Trace.log("ia", "conta: \(key) não pode sair (\(problem.reason ?? "?")): \(problem.detail)")
                    self.renderer(window)?.present(problem: "Não dá para excluir a conta", detail: problem.detail)
                }
            }
        }
    }

    /// The "Senha" key at the top of the window (pedidos de 04/12/2026): the person keeps passwords, each named for
    /// what it is for, for the AI to use without them going through the chat; the core keeps each in the Keychain and
    /// tells the Claude of every tab their names and how to use them (`keep ia senha`). The sheet lists the ones kept,
    /// to edit or delete; after a delete it comes back, saying so.
    /// `host`: the sheet asks for the password of a named host (`askHostPassword`), the field holding `name`; kept, it
    /// is linked to the host.
    private func askPassword(from window: WindowID, note: String? = nil, name: String? = nil, host: String? = nil) {
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            let kept = AIHelper.passwords()
            DispatchQueue.main.async {
                switch kept {
                case .failure(let problem):
                    self?.renderer(window)?.present(problem: "Não deu para ler as senhas guardadas", detail: problem.detail)
                case .success(let kept):
                    self?.renderer(window)?.askPassword(kept: kept, note: note, name: name) { answer in
                        self?.answered(answer, from: window, host: host)
                    }
                }
            }
        }
    }

    /// A named host whose server takes only a password, and the Keep has none for it or the one linked was refused
    /// (docs/remoto.md): the passwords sheet, saying so, with the host's name — or the refused one's — in the field.
    /// Kept, the password is linked to the host (`keep host senha`), and the next look at the host signs in with it.
    /// Asked once a run, until one is given, on a window with no sheet up: while every one has, it waits for the next
    /// call (the poller makes one every tick, with or without a new ask).
    func askHostPassword(_ new: Daemon.PasswordAsk?) {
        if let new, !hostPasswordsAsked.contains(new.host), !hostAsks.contains(where: { $0.host == new.host }) {
            hostAsks.append(new)
        }
        guard let ask = hostAsks.first,
              let window = windowOrder.first(where: { renderer($0)?.isAsking == false }) else { return }
        hostAsks.removeFirst()
        hostPasswordsAsked.insert(ask.host)
        let note = ask.linked.map {
            "\(ask.host) recusou a senha “\($0)”. Guarde a certa com o mesmo nome para o Keep tentar de novo."
        } ?? "O servidor \(ask.host) só entra com senha. Guarde-a aqui: o Keep a entrega ao ssh ao entrar lá, sem "
            + "linha de comando nem log."
        Trace.log("remoto", "senha: \(ask.host) pede")
        askPassword(from: window, note: note, name: ask.linked ?? ask.host, host: ask.host)
    }

    /// A tab's `keep ia senha usar` waits for the person (`PasswordApproval`): on the first window, with the tab's name
    /// as its row shows it, the password's and the very command that will run. Nil with no window to ask on.
    func askPasswordUse(
        name: String, command: String, tab: (workspace: String, pane: UInt32)?, then: @escaping (String) -> Void
    ) -> (() -> Void)? {
        guard let renderer = windowOrder.lazy.compactMap({ self.renderer($0) }).first else { return nil }
        let shown = tab.map { t in self.tab(holding: t.pane, in: t.workspace).map { self.tabName($0) } ?? "\(t.workspace) \(t.pane)" }
        return renderer.askPasswordUse(tab: shown, name: name, command: command, then: then)
    }

    private func answered(_ answer: PasswordAnswer, from window: WindowID, host: String? = nil) {
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            var done: Result<Void, AIHelper.Problem>
            switch answer {
            case .save(let name, let editing, let password):
                done = AIHelper.savePassword(password, name: name, editing: editing)
                if let host, case .success = done {
                    done = Daemon.linkPassword(name, to: host).mapError { AIHelper.Problem(reason: nil, detail: $0.description) }
                    Trace.log("remoto", "senha: \(host) ligada \((try? done.get()) != nil ? "feito" : "falhou")")
                }
            case .delete(let name):
                done = AIHelper.deletePassword(named: name)
            }
            let deleted: String? = if case .delete(let name) = answer { name } else { nil }
            Trace.log("ia", "senha: \(deleted == nil ? "guardar" : "apagar") \((try? done.get()) != nil ? "feito" : "falhou")")
            DispatchQueue.main.async {
                switch done {
                case .failure(let problem):
                    self?.renderer(window)?.present(
                        problem: deleted == nil ? "Não deu para guardar a senha" : "Não deu para apagar a senha",
                        detail: problem.detail)
                case .success:
                    if let host, deleted == nil { self?.hostPasswordsAsked.remove(host) }
                    if let deleted { self?.askPassword(from: window, note: "“\(deleted)” foi apagada.") }
                }
            }
        }
    }

    /// The envelope at the top of the window (pedido de 05/12/2026): e-mail accounts the person keeps for the AI to
    /// send by without asking; the core keeps each password in the Keychain, checks every message against who the
    /// account may write to and how much, and tells the Claude of every tab their names (`keep ia email`). The sheet
    /// comes back after a save or a delete, saying so; a save refused comes back with the form as it was.
    private func askEmail(from window: WindowID, note: String? = nil, draft: (AIHelper.EmailDraft, editing: String?)? = nil) {
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            let book = AIHelper.emailBook()
            DispatchQueue.main.async {
                switch book {
                case .failure(let problem):
                    self?.renderer(window)?.present(problem: "Não deu para ler as contas de e-mail", detail: problem.detail)
                case .success(let book):
                    self?.renderer(window)?.askEmail(
                        book: book, note: note, draft: draft,
                        act: { action, done in Self.act(action, done: done) },
                        then: { answer in self?.answered(answer, from: window) })
                }
            }
        }
    }

    private static func act(_ action: EmailAction, done: @escaping (Result<String, AIHelper.Problem>) -> Void) {
        DispatchQueue.global(qos: .userInitiated).async {
            let result: Result<String, AIHelper.Problem> = switch action {
            case .turn(let name, let on):
                AIHelper.turnEmail(named: name, on: on).map { "“\(name)” \(on ? "ligada" : "desligada")." }
            case .makeDefault(let name):
                AIHelper.makeDefaultEmail(named: name).map { "“\(name)” é a conta padrão." }
            case .test(let name):
                AIHelper.testEmail(named: name)
            }
            Trace.log("ia", "email: \(action.verb) \((try? result.get()) != nil ? "feito" : "falhou")")
            DispatchQueue.main.async { done(result) }
        }
    }

    private func answered(_ answer: EmailAnswer, from window: WindowID) {
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            switch answer {
            case .save(let draft, let editing):
                let done = AIHelper.saveEmail(draft, editing: editing)
                Trace.log("ia", "email: guardar \((try? done.get()) != nil ? "feito" : "falhou")")
                DispatchQueue.main.async {
                    switch done {
                    case .success:
                        self?.askEmail(from: window, note: "“\(draft.name)” guardada.")
                    case .failure(let problem):
                        self?.askEmail(from: window, note: "Não guardei: \(problem.detail)", draft: (draft, editing))
                    }
                }
            case .delete(let name):
                let done = AIHelper.deleteEmail(named: name)
                Trace.log("ia", "email: apagar \((try? done.get()) != nil ? "feito" : "falhou")")
                DispatchQueue.main.async {
                    switch done {
                    case .success:
                        self?.askEmail(from: window, note: "“\(name)” foi apagada, e a senha dela saiu do Chaveiro.")
                    case .failure(let problem):
                        self?.renderer(window)?.present(problem: "Não deu para apagar a conta", detail: problem.detail)
                    }
                }
            }
        }
    }

    // MARK: - ending things, once confirmed

    /// Ask before ending tabs, saying which worktrees go to the Trash with
    /// them — and, on yes, end them and send those.
    ///
    /// The worktrees are found before the question, because they can only be
    /// found while the conversations in the tabs are still running (see
    /// `Worktrees`); the question waits for that, up to the helper's few
    /// seconds. A second close asked of the same window meanwhile is dropped,
    /// as the sheet would drop it. `end` reports whether the tabs did close:
    /// nothing moves for a close that failed.
    private func askToEnd(
        _ targets: [Worktrees.Target], _ question: Confirmation, about subject: String,
        from window: WindowID, end: @escaping () -> Ending
    ) {
        // A tab of another computer has its worktrees there: none of this one's goes to the Trash with it.
        let targets = targets.filter { Daemon.remote($0.workspace) == nil }
        guard Worktrees.helper != nil, !targets.isEmpty else {
            renderer(window)?.confirm(question) { _ = end() }
            return
        }
        guard !asking.contains(window) else { return }
        asking.insert(window)
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            let answer = Worktrees.list(targets)
            DispatchQueue.main.async {
                guard let self else { return }
                self.asking.remove(window)
                let asked = Confirmation(
                    title: question.title,
                    detail: question.detail + Worktrees.note(for: answer, about: subject),
                    action: question.action)
                self.renderer(window)?.confirm(asked) { [weak self] in
                    let ending = end()
                    guard let self, case .listing(let listing) = answer, !(listing.lixeira ?? []).isEmpty
                    else { return }
                    switch ending {
                    case .failed: return
                    case .ended: self.trash(listing, from: window)
                    // Held for ⇧⌘T: the worktrees go when the hold runs out, and stay if the tab comes back.
                    case .held(let id):
                        if let at = self.closedTabs.firstIndex(where: { $0.id == id }) {
                            self.closedTabs[at].trash = listing
                        } else {
                            self.trash(listing, from: window)
                        }
                    }
                }
            }
        }
    }

    /// Each tab with its panes: every daemon tab closing it ends.
    private func worktreeTargets(of tabs: [TabID]) -> [Worktrees.Target] {
        tabs.map { id in
            let panes = workspaces.first { $0.name == id.workspace }?
                .tabs.first { $0.id == id }?.panes.map(\.tab) ?? []
            return Worktrees.Target(workspace: id.workspace, tabs: [id.root] + panes)
        }
    }

    /// Moves to the Trash still under way. The app waits for them before
    /// quitting (`onTrashDone`): quitting mid-move would leave a folder half
    /// dealt with and nobody told.
    private var trashing = 0
    var isTrashing: Bool { trashing > 0 }
    var onTrashDone: (() -> Void)?

    /// The move itself, off the main thread; what did not go is said — in
    /// the window that asked, or any window still open.
    private func trash(_ listing: Worktrees.Listing, from window: WindowID) {
        trashing += 1
        DispatchQueue.global(qos: .utility).async { [weak self] in
            let problems = Worktrees.trash(listing)
            // Finder writes "Put Back" down for a trashed item a moment after
            // the move; a process that quits at once loses it for all but the
            // first. The wait is here, off the main thread, so a quit asked
            // meanwhile waits for it too.
            Thread.sleep(forTimeInterval: 2)
            DispatchQueue.main.async {
                guard let self else { return }
                self.trashing -= 1
                if !problems.isEmpty {
                    let text = "Nem todas as worktrees foram para a lixeira:\n"
                        + problems.map { "• " + $0 }.joined(separator: "\n")
                    Trace.log("worktree", text)
                    let shown = self.renderer(window)
                        ?? self.windowOrder.lazy.compactMap { self.renderer($0) }.first
                    shown?.present(error: text)
                }
                if self.trashing == 0, let done = self.onTrashDone {
                    self.onTrashDone = nil
                    done()
                }
            }
        }
    }

    /// A tab's name as its row shows it, for a question about it.
    private func tabName(_ id: TabID) -> String {
        let tab = workspaces.first { $0.name == id.workspace }?.tabs.first { $0.id == id }
        let title = nameStore.tab(id) ?? switching[id] ?? tab?.title ?? ""
        return Self.plainTitle(title, fallback: "tab \(id.root)")
    }

    /// What the question says will happen to what runs in it: ended, after the minute ⇧⌘T has to bring it back.
    private static func endingLater(_ inIt: String, _ it: String = "a") -> String {
        "O que estiver rodando \(inIt) será encerrado em \(Int(Daemon.closedHold)) s; até lá, ⇧⌘T \(it) traz de volta."
    }

    @discardableResult
    private func close(tab id: TabID, from window: WindowID) -> Ending {
        do {
            let panes = workspaces.first { $0.name == id.workspace }?
                .tabs.first { $0.id == id }?.panes ?? []
            let group = [id.root] + panes.map(\.tab)
            let held = try Daemon.closeLater(group, in: id.workspace)
            if !held {
                // A daemon from before ⇧⌘T: closed for good, as it always was.
                // The panes first: they are daemon tabs of their own.
                for pane in panes {
                    try? Daemon.closeTab(pane.tab, in: id.workspace)
                }
                try Daemon.closeTab(id.root, in: id.workspace)
            }
            for tab in group {
                SurfacePool.shared.discard(workspace: id.workspace, tab: tab)
            }
            // Noted before the listing: where the workspace sat in this window is gone after it.
            let ending: Ending = held ? .held(hold(group, in: id.workspace, from: window)) : .ended
            refreshFromDaemon()
            publish()
            return ending
        } catch {
            renderer(window)?.present(error: error.localizedDescription)
            return .failed
        }
    }

    @discardableResult
    private func close(pane: UInt32?, from window: WindowID) -> Ending {
        // Closing the *focused* pane, which for a tab with no splits is
        // the tab itself. A root closed while panes remain is not a hole:
        // the daemon promotes an orphaned pane to stand on its own, so
        // what survives is the rest of the arrangement.
        guard let workspace = workspace(for: window), let tab = shownTab(in: window) else { return .failed }
        let requested = pane ?? tab.focusedPane
        let target = tab.owns(pane: requested) ? requested : tab.id.root
        // Closing is idempotent on purpose. Pressing ⌘W faster than the
        // daemon is re-listed asks twice for the same pane, and the second
        // ask is not a failure worth an alert — it is the person being
        // quicker than the round trip.
        // A root closed with panes left behind: the first of them stands
        // in — the daemon's rule — and carries the tab's name on.
        var renamed: (from: TabID, to: TabID)?
        if target == tab.id.root,
           let heir = tab.panes.first(where: { $0.splitOf == tab.id.root }) {
            let to = TabID(workspace: tab.id.workspace, root: heir.tab)
            nameStore.moveTab(from: tab.id, to: to)
            renamed = (tab.id, to)
        }
        let ending: Ending
        switch try? Daemon.closeLater([target], in: workspace.name) {
        case true?:
            ending = .held(hold([target], in: workspace.name, from: window, renamed: renamed))
        case false?:
            // A daemon from before ⇧⌘T: for good, as it always was.
            ending = (try? Daemon.closeTab(target, in: workspace.name)) != nil ? .ended : .failed
        case nil:
            ending = .failed
        }
        SurfacePool.shared.discard(workspace: workspace.name, tab: target)
        refreshFromDaemon()
        publish()
        renderer(window)?.focusActiveTerminal()
        return ending
    }

    @discardableResult
    private func kill(workspace name: String, from window: WindowID) -> Bool {
        var killed = true
        do {
            try Daemon.kill(name)
        } catch {
            renderer(window)?.present(error: error.localizedDescription)
            killed = false
        }
        forget([name])
        SurfacePool.shared.discardAll(workspace: name)
        refreshFromDaemon()
        if workspace(for: window) == nil || workspace(for: window)?.tabs.isEmpty == true {
            views[window]?.workspace = fallbackWorkspace(for: window)?.name
            if let workspace = workspace(for: window) {
                activate(workspace.lastTabID ?? workspace.tabs.first?.id, in: window)
            }
        }
        publish()
        return killed
    }

    @discardableResult
    private func dismiss(tab: TabID, from window: WindowID) -> Ending {
        let ending: Ending
        switch try? Daemon.closeLater([tab.root], in: tab.workspace) {
        case true?: ending = .held(hold([tab.root], in: tab.workspace, from: window))
        case false?: ending = (try? Daemon.closeTab(tab.root, in: tab.workspace)) != nil ? .ended : .failed
        case nil: ending = .failed
        }
        SurfacePool.shared.discard(workspace: tab.workspace, tab: tab.root)
        refreshFromDaemon()
        let items = pickerItems(for: window)
        views[window]?.picker?.items = items
        publish()
        return ending
    }

    // MARK: - closed tabs held for ⇧⌘T

    /// A close the daemon holds: noted, and seen through once the hold runs out (`expire`).
    private func hold(
        _ tabs: [UInt32], in workspace: String, from window: WindowID, renamed: (from: TabID, to: TabID)? = nil
    ) -> Int {
        closedSerial += 1
        let id = closedSerial
        closedTabs.append(Closed(
            id: id, workspace: workspace, tabs: tabs, window: window,
            place: views[window]?.workspaces.firstIndex(of: workspace), renamed: renamed))
        // A moment past the daemon's own hold, so that its shells have ended when the Trash is asked.
        DispatchQueue.main.asyncAfter(deadline: .now() + Daemon.closedHold + 1) { [weak self] in
            self?.expire(id)
        }
        return id
    }

    /// The hold ran out and the daemon ended the tabs: their worktrees go now, and a workspace that left with them is
    /// forgotten as one somebody ended.
    private func expire(_ id: Int) {
        guard let at = closedTabs.firstIndex(where: { $0.id == id }) else { return }
        let closed = closedTabs.remove(at: at)
        if let listing = closed.trash { trash(listing, from: closed.window) }
        if !workspaces.contains(where: { $0.name == closed.workspace }),
           !closedTabs.contains(where: { $0.workspace == closed.workspace }) {
            forget([closed.workspace])
        }
    }

    /// ⇧⌘T: the tabs closed last that the daemon still holds come back where they were — the same numbers, so the
    /// same names and the same place in the row — and to the front of this window. Their worktrees stay. Nothing
    /// held: a beep, from the window.
    private func reopenClosedTab(in window: WindowID) {
        let back: (workspace: String, tabs: [UInt32])?
        do {
            back = try Daemon.reopen(on: closedTabs.last?.workspace)
        } catch {
            renderer(window)?.present(error: error.localizedDescription)
            return
        }
        guard let back, let first = back.tabs.first else {
            renderer(window)?.nothingToReopen()
            return
        }
        // The daemon's latest held close is this app's latest of that workspace; the same tabs, when it numbered them
        // the same.
        let at = closedTabs.lastIndex { $0.workspace == back.workspace && Set($0.tabs) == Set(back.tabs) }
            ?? closedTabs.lastIndex { $0.workspace == back.workspace }
        let closed = at.map { closedTabs.remove(at: $0) }
        if let renamed = closed?.renamed, back.tabs.contains(renamed.from.root) {
            nameStore.moveTab(from: renamed.to, to: renamed.from)
        }
        // A workspace that left this window's list with its last tab goes back where it sat.
        if let closed, closed.window == window, let place = closed.place,
           var view = views[window], !view.workspaces.contains(back.workspace) {
            view.workspaces.insert(back.workspace, at: min(place, view.workspaces.count))
            views[window] = view
        }
        refreshFromDaemon()
        guard let tab = workspaces.first(where: { $0.name == back.workspace })?
            .tabs.first(where: { $0.id.root == first || $0.owns(pane: first) })
        else {
            publish()
            return
        }
        activate(tab.id, in: window)
        if tab.id.root != first {
            // A pane came back: the keyboard goes to it.
            tab.noteFocus(pane: first)
            views[window]?.focusedPane[tab.id] = first
        }
        publish()
        renderer(window)?.focusActiveTerminal()
    }

    /// The app is quitting: nobody can bring a held tab back through it now, so the ones whose worktrees wait for the
    /// Trash end here and send them, and quitting waits for that (`isTrashing`). The rest the daemon ends on its own.
    func settleClosedTabs() {
        for closed in closedTabs {
            guard let listing = closed.trash else { continue }
            _ = try? Daemon.endClosed(closed.tabs, in: closed.workspace)
            trash(listing, from: closed.window)
        }
        closedTabs.removeAll { $0.trash != nil }
    }

    // MARK: - news for the notifications

    /// News for the notifications from the daemon's listing: what the tabs said about themselves (`keep estado`), and
    /// the commands that ran a while in front of a tab's shell and have finished. A tab whose AI was seen while its
    /// command ran is left out: its turns are the news, and its leaving is no command finishing.
    private func noteCommands() {
        let tabs = workspaces.flatMap(\.tabs)
        var saidNow: [TabID: (activity: ClaudeActivity, since: Date?)] = [:]
        for tab in tabs {
            if let said = tab.said, let activity = said.activity { saidNow[tab.id] = (activity, said.since) }
        }
        // What a tab said is the news of its command too: one notification, not two.
        var told: Set<TabID> = []
        if let before = saidBefore {
            for event in TabEvent.said(from: before, to: saidNow) {
                told.insert(event.tab)
                onTabEvent?(event, tabName(event.tab))
            }
        }
        saidBefore = saidNow
        let now = Date()
        let ai = Set(aiTabs().map(\.0)).union(claudeActivities.keys)
        var running: [TabID: (since: Date, ai: Bool)] = [:]
        for tab in tabs {
            let was = commandRuns[tab.id]
            if tab.busy {
                running[tab.id] = (was?.since ?? now, (was?.ai ?? false) || ai.contains(tab.id))
            } else if let was, !was.ai, !ai.contains(tab.id), !told.contains(tab.id),
                      now.timeIntervalSince(was.since) >= TabEvent.longCommand {
                onTabEvent?(TabEvent(tab: tab.id, kind: .commandEnded), tabName(tab.id))
            }
        }
        commandRuns = running
    }

    /// The tab a window shows, for the notifications: news of a tab the person is looking at is no news.
    func shownTab(of window: WindowID) -> TabID? { views[window]?.tab }

    // MARK: - internals

    /// THE switch. Workspace clicks, strip clicks, ⌘1–9 and empty-workspace
    /// entry all funnel here; there is exactly one switch path in the program.
    /// Where a new tab in `workspace` should start: the directory of the pane
    /// you are in there, if there is one to ask.
    ///
    /// Empty when nothing can be asked — a workspace with no tab open yet, or
    /// a shell that has not reached a prompt. The daemon reads that as "your
    /// home", which is the right thing to fall back to.
    private func directory(of workspace: String) -> String {
        guard let entity = workspaces.first(where: { $0.name == workspace }),
              let tab = entity.lastTab
        else { return "" }
        let pane = tab.owns(pane: tab.focusedPane) ? tab.focusedPane : tab.id.root
        return SurfacePool.shared
            .currentDirectory(workspace: workspace, tab: pane) ?? ""
    }

    /// Float a pane, put it away, move it or put it back, as the daemon keeps it, and the keyboard to `next`. A
    /// daemon from before floating panes is said so in words; its refusal — the last pane of a split — is a beep.
    private func setFloat(
        _ float: PaneFloat, of pane: UInt32, in tab: TabEntity, focusing next: UInt32?, for window: WindowID
    ) {
        do {
            guard try Daemon.setFloat(float, of: pane, in: tab.id.workspace) else {
                renderer(window)?.present(
                    problem: "O painel flutuante precisa do keepd novo",
                    detail: "O keepd que está rodando é de antes dele; o novo começa a valer no próximo reinício do Mac.")
                return
            }
        } catch {
            Trace.log("float", "\(tab.id)/\(pane): \(error.localizedDescription)")
            renderer(window)?.refuse()
            return
        }
        refreshFromDaemon()
        if let next, let tab = shownTab(in: window), tab.owns(pane: next) {
            tab.noteFocus(pane: next)
            views[window]?.focusedPane[tab.id] = next
        }
        publish()
        renderer(window)?.focusActiveTerminal()
    }

    /// The moves that let a pane leave without taking anything with it.
    ///
    /// Panes record what they were split from, so the ones hanging off the
    /// one being dragged would travel with it — the whole subtree, when what
    /// was picked up was a single pane. They stay: the first takes the
    /// departing pane's place and the others hang off it, which is what
    /// closing that pane would have done.
    private func vacating(_ pane: UInt32, in tab: TabEntity) -> [Daemon.Move] {
        let children = tab.panes.filter { $0.splitOf == pane }
        guard let heir = children.first else { return [] }
        let mine = place(of: pane, in: tab)
        var moves = [Daemon.Move(tab: heir.tab, splitOf: mine.parent, splitDir: mine.dir)]
        for other in children.dropFirst() {
            moves.append(
                Daemon.Move(tab: other.tab, splitOf: heir.tab, splitDir: other.splitDir))
        }
        return moves
    }

    /// Where a pane sits: what it hangs off and how.
    private func place(of pane: UInt32, in tab: TabEntity) -> (parent: UInt32, dir: UInt8) {
        guard let state = tab.panes.first(where: { $0.tab == pane }) else { return (0, 0) }
        return (state.splitOf, state.splitDir)
    }

    /// Ask the daemon to move panes, then believe the daemon rather than
    /// guessing what it did: the arrangement is its fact, and a rejected move
    /// must leave the app showing what is actually there.
    private func rearrange(
        _ moves: [Daemon.Move], in workspace: String, focusing pane: UInt32,
        for window: WindowID
    ) {
        do {
            try Daemon.rearrange(moves, in: workspace)
        } catch {
            renderer(window)?.present(error: error.localizedDescription)
        }
        refreshFromDaemon()
        if let entity = workspaces.first(where: { $0.name == workspace }),
           let holder = entity.tabs.first(where: { $0.owns(pane: pane) }) {
            activate(holder.id, in: window)
            holder.noteFocus(pane: pane)
        }
        publish()
        renderer(window)?.focusActiveTerminal()
    }

    /// The tab a pane belongs to, which is the only thing that can be
    /// activated: panes are addressed by the daemon, tabs by the shell.
    private func tab(holding pane: UInt32, in workspace: String) -> TabID? {
        workspaces.first { $0.name == workspace }?
            .tabs.first { $0.owns(pane: pane) }?
            .id
    }

    /// THE switch, now with an address.
    ///
    /// Workspace and tab are written together, here and nowhere else, so the
    /// two cannot come to disagree — the same invariant this enforced for the
    /// app-wide pair it replaces. Entering a workspace also puts it in the
    /// window's list: the list is the record of where this window has been.
    private func activate(_ id: TabID?, in window: WindowID) {
        // Entered: what ended out of sight has been seen.
        if let id { unseenDone.remove(id) }
        guard let id, let workspace = workspaces.first(where: { $0.name == id.workspace }),
              workspace.tabs.contains(where: { $0.id == id }), views[window] != nil
        else { return }
        adopt(id.workspace, into: window)
        views[window]?.workspace = id.workspace
        views[window]?.tab = id
        workspace.remember(id)
        recentTabs.removeAll { $0 == id }
        recentTabs.insert(id, at: 0)
    }

    /// Everything running, most recently visited first, then the places to
    /// start something new.
    /// Everything running, most recently visited first, then the places to
    /// start something new — with two things settled for the window that is
    /// asking.
    ///
    /// The tab it is already showing is left out: the list is places to go,
    /// and the place you are is not one of them. And the first row is the
    /// last tab you were in **somewhere else**, so that ⌘P and return is the
    /// way back to whatever you were doing before this — the gesture ⌘-tab
    /// makes between apps, and the one this list is for. Without it the row
    /// under the cursor was the next tab of the workspace already in front of
    /// you, and the most common move of all took aiming.
    private func pickerItems(for window: WindowID) -> [PickerModel.Item] {
        var picked: [(tab: TabEntity, workspace: WorkspaceEntity)] = []
        var seen = Set<TabID>()
        let here = views[window]?.tab
        if let here { seen.insert(here) }
        func append(_ tab: TabEntity, in workspace: WorkspaceEntity) {
            guard seen.insert(tab.id).inserted else { return }
            picked.append((tab, workspace))
        }
        // Where you have been, then whatever you have not visited yet.
        for id in recentTabs {
            if let workspace = workspaces.first(where: { $0.name == id.workspace }),
               let tab = workspace.tabs.first(where: { $0.id == id }) {
                append(tab, in: workspace)
            }
        }
        // The tail, most recently active first. `recentTabs` only knows the
        // tabs this window has visited, so without this the rest arrive in
        // the order the daemon happens to list them — which at a cold launch,
        // when `recentTabs` is empty, is the whole list.
        let unvisited = workspaces
            .flatMap { workspace in workspace.tabs.map { (tab: $0, workspace: workspace) } }
            .filter { !seen.contains($0.tab.id) }
            .sorted { ($0.tab.lastActive ?? .distantPast) > ($1.tab.lastActive ?? .distantPast) }
        for entry in unvisited { append(entry.tab, in: entry.workspace) }

        // What tells one row from another, decided across the whole list
        // rather than per row: a position is only worth showing when there is
        // a sibling to be told apart from.
        var rowsPerWorkspace: [String: Int] = [:]
        for entry in picked { rowsPerWorkspace[entry.workspace.name, default: 0] += 1 }

        var running = picked.map { entry -> PickerModel.Item in
            let name = entry.workspace.name
            let alone = rowsPerWorkspace[name] == 1
            return PickerModel.Item(
                kind: .running(entry.tab.id),
                workspace: name,
                context: context(for: entry.tab, in: entry.workspace, alone: alone),
                title: Self.plainTitle(displayTitle(of: entry.tab), fallback: "tab \(entry.tab.id.root)"),
                detail: entry.tab.panes.isEmpty ? "" : "\(entry.tab.panes.count + 1) panes",
                command: aiProgram(of: entry.tab),
                path: entry.tab.cwd,
                busy: entry.tab.busy,
                lastActive: entry.tab.lastActive,
                general: general.contains(entry.tab.id)
            )
        }
        // Two tabs of one workspace in the same directory come out with the
        // same context, which is a column that has stopped doing its job.
        // Number those, and only those.
        //
        // Counted per workspace, not across the list: two workspaces are
        // already told apart by the name the context starts with, and a
        // shared key would have a workspace literally called `proj 2`
        // colliding with the second tab of `proj` and both coming out
        // numbered again.
        func key(_ item: PickerModel.Item) -> String { "\(item.workspace)\u{0}\(item.context)" }
        var contexts: [String: Int] = [:]
        for item in running { contexts[key(item), default: 0] += 1 }
        running = running.map { item in
            guard (contexts[key(item)] ?? 0) > 1,
                  case .running(let id) = item.kind,
                  let workspace = workspaces.first(where: { $0.name == item.workspace }),
                  let position = workspace.tabs.firstIndex(where: { $0.id == id })
            else { return item }
            // The tab's own position rather than a running count, so the
            // number means the same thing it means everywhere else — ⌘1 to
            // ⌘9 — and does not change when the list is reordered under it.
            return PickerModel.Item(
                kind: item.kind,
                workspace: item.workspace,
                context: "\(item.context) \(position + 1)",
                title: item.title,
                detail: item.detail,
                command: item.command,
                path: item.path,
                busy: item.busy,
                lastActive: item.lastActive,
                general: item.general
            )
        }
        // The most recent one from another workspace, brought to the front.
        // Only moved, not filtered: the tabs of the workspace you are in are
        // still in the list, right behind it.
        if let elsewhere = running.firstIndex(where: { item in
            guard case .running(let id) = item.kind else { return false }
            return id.workspace != here?.workspace
        }) {
            // Two statements: `insert(remove(at:))` takes the array twice at
            // once, which Swift's exclusivity check stops at runtime, and a
            // build says nothing about it.
            let first = running.remove(at: elsewhere)
            running.insert(first, at: 0)
        }

        let existing = Set(workspaces.map(\.name))
        let new = destinations.compactMap { path -> PickerModel.Item? in
            let short = abbreviate(path)
            let name = (short as NSString).lastPathComponent
            // A directory whose workspace already exists is reachable above.
            guard !existing.contains(name) else { return nil }
            return PickerModel.Item(
                kind: .destination(path: path),
                workspace: "",
                context: "",
                title: name,
                // The whole path, still, even though the row now draws it as
                // one line: this is also what the query is matched against,
                // and a folder findable by `www/acaua` yesterday should not
                // have become findable only by `acaua`.
                detail: short,
                command: "",
                path: path,
                busy: false,
                lastActive: nil
            )
        }
        return running + new
    }

    /// Rebuild the rows of any "go to" list that happens to be open.
    ///
    /// A picker's items are a snapshot taken when it opened — which is right
    /// for a search, whose rows are an answer to a question already asked,
    /// and wrong for this one, whose rows are a list of what is running. A
    /// tab that renames itself while you are looking at the list should
    /// rename itself in the list.
    ///
    /// Only the flat list, and only while it is up: a catalog of themes does
    /// not change because a terminal did something.
    private func refreshOpenLists() {
        // The windows first, then the work. `pickerItems` reads `views` to
        // find out where a window is, and reading it inside a
        // `views[window]?...` assignment is two accesses to one property at
        // once — which Swift stops dead at runtime and says nothing about at
        // build time.
        let open = views.compactMap { window, view in
            view.picker?.mode == .goTo ? window : nil
        }
        for window in open {
            let items = pickerItems(for: window)
            views[window]?.picker?.items = items
        }
    }

    /// What the palette lists, for each of its three questions.
    ///
    /// Built here rather than in the view for the reason every other list is:
    /// deciding what is in a list is the model's business, and the view's is
    /// drawing it. Static because none of it depends on this session — the
    /// commands are a constant, and the themes and faces are what is
    /// installed on the machine.
    private static func paletteItems(_ catalog: PickerModel.Catalog) -> [PickerModel.Item] {
        func item(
            kind: PickerModel.Item.Kind, context: String, title: String, detail: String = ""
        ) -> PickerModel.Item {
            PickerModel.Item(
                kind: kind, workspace: "", context: context, title: title,
                detail: detail, command: "", path: "", busy: false, lastActive: nil)
        }
        switch catalog {
        case .root:
            return Command.allCases.map {
                item(kind: .command($0), context: $0.group, title: $0.title)
            }
        case .themes:
            let worn = GhosttyApp.prefs.theme
            return ThemeCatalog.names.map {
                item(
                    kind: .theme($0), context: "", title: $0,
                    detail: $0 == worn ? "worn" : "")
            }
        case .fonts:
            let worn = GhosttyApp.prefs.fontFamily
            return FontCatalog.monospaced.map {
                item(
                    kind: .fontFamily($0), context: "", title: $0,
                    detail: $0 == worn ? "worn" : "")
            }
        case .cursorEffects:
            // None first: it is where Keep starts, and the way back.
            let worn = GhosttyApp.prefs.cursorEffect ?? ""
            let none = item(
                kind: .cursorEffect(""), context: "", title: "None",
                detail: worn.isEmpty ? "worn · the cursor as the terminal draws it" : "the cursor as the terminal draws it")
            return [none] + CursorEffect.allCases.map {
                item(
                    kind: .cursorEffect($0.rawValue), context: "", title: $0.title,
                    detail: $0.rawValue == worn ? "worn · \($0.detail)" : $0.detail)
            }
        }
    }

    /// What a tab is called: the name somebody gave it, or else whatever its
    /// program last called it. The program's own title is left alone
    /// underneath — where a workspace is and what is running are read from
    /// it — so clearing the name hands the tab straight back to it.
    private func displayTitle(of tab: TabEntity) -> String {
        nameStore.tab(tab.id) ?? switching[tab.id] ?? tab.title
    }

    /// A typed name as it is kept: trimmed, and nothing at all when nothing
    /// is left, which is how a name is taken back.
    private static func chosenName(_ name: String?) -> String? {
        guard let trimmed = name?.trimmingCharacters(in: .whitespacesAndNewlines),
              !trimmed.isEmpty
        else { return nil }
        return trimmed
    }

    // MARK: - Claude Code's mode

    /// The tabs worth reading Claude Code's mode off — the ones that look like
    /// they are running it. Everything else would only ever answer "none".
    func claudeTabs() -> [TabID] {
        workspaces.flatMap(\.tabs).filter { aiProgram(of: $0) == "claude" }.map(\.id)
    }

    func aiTabs() -> [(TabID, String)] {
        workspaces.flatMap(\.tabs).compactMap { tab in
            let program = aiProgram(of: tab)
            return ["claude", "codex", "gemini"].contains(program) ? (tab.id, program) : nil
        }
    }

    /// The folders the Claude Code in a tab works in, for a relative file name it printed (`LinkOpener`). Empty
    /// for a pane that is not the tab's first, or where no status line file has been left.
    func claudeWorkingDirectories(workspace: String, tab: UInt32) -> [String] {
        // The status file outlives Claude Code: only while it runs in the tab are its folders the tab's.
        guard let entity = workspaces.first(where: { $0.name == workspace })?.tabs.first(where: { $0.id.root == tab })
        else { return [] }
        switch aiProgram(of: entity) {
        case "claude": return ClaudeStatusReader.workingDirectories(shellPid: entity.shellPid)
        // Codex leaves no such file: the folders of the files its conversation made, for a name it printed.
        case "codex": return claudeStatuses[entity.id]?.thread.map { ChatFilesReader.codexFolders(thread: $0) } ?? []
        default: return []
        }
    }

    /// What Claude Code's status line last said for a tab (its transcript, its folders…), while it runs there.
    func claudeStatusFile(workspace: String, tab: UInt32) -> Data? {
        guard let entity = workspaces.first(where: { $0.name == workspace })?.tabs.first(where: { $0.id.root == tab }),
            claudeTabs().contains(entity.id), entity.shellPid > 0
        else { return nil }
        return FileManager.default.contents(
            atPath: (ClaudeStatusReader.directory as NSString).appendingPathComponent("\(entity.shellPid).json"))
    }

    /// The Claude Code process of each tab, as the core tied it (`keep ia abas`): what names the file of its turn.
    func claudePids() -> [TabID: UInt32] {
        var out: [TabID: UInt32] = [:]
        for id in claudeTabs() {
            if let pid = aiAccounts.claudePid(workspace: id.workspace, tab: id.root) { out[id] = pid }
        }
        return out
    }

    /// The shell process of each AI tab, which names the file Claude Code's
    /// status line leaves for it. Absent where the daemon cannot say.
    func aiShellPids() -> [TabID: UInt32] {
        var out: [TabID: UInt32] = [:]
        for tab in workspaces.flatMap(\.tabs) where tab.shellPid > 0 { out[tab.id] = tab.shellPid }
        return out
    }

    /// What the screens and the status line files said about each Claude Code
    /// tab. A tab missing from `statuses` could not be read this time and
    /// keeps what it had; tabs that stopped running one lose it.
    func noteClaudeStatuses(_ statuses: [TabID: ClaudeStatus]) {
        var next = claudeStatuses
        for (id, status) in statuses { next[id] = status }
        let running = Set(aiTabs().map { $0.0 })
        next = next.filter { running.contains($0.key) }
        guard next != claudeStatuses else { return }
        claudeStatuses = next
        publish()
    }

    /// Whether a tab is doing something, as opposed to having something open.
    ///
    /// The daemon's `busy` is a program running in front of the shell, which
    /// for Claude Code is always: it is running from the moment it opens,
    /// its turn over or not. So where the screen has said how the turn
    /// stands, that is what is asked — at work while a turn runs or waits on
    /// work it handed off, idle once it is over or waiting on you. Where it
    /// has not, the daemon's answer stands, as it always has.
    private func isAtWork(_ tab: TabEntity) -> Bool {
        switch ClaudeActivity.shown(said: saidActivity(tab.id), turn: claudeActivities[tab.id]) {
        case .working, .waitingForWorkflow: return true
        case .done, .doneUnseen, .waitingForYou: return false
        case nil: return tab.busy
        }
    }

    /// Names to put on the conversation of a tab, waiting for its turn to be
    /// over (`ClaudeSessionName`).
    private var pendingClaudeNames: [TabID: String] = [:]
    /// The tabs running Claude Code at the last look; nil before the first, so
    /// the conversations already open when Keep starts are not renamed.
    private var knownClaudeTabs: Set<TabID>?

    private func sendPendingClaudeNames(_ activities: [TabID: ClaudeActivity]) {
        let running = Set(claudeTabs())
        pendingClaudeNames = pendingClaudeNames.filter { running.contains($0.key) }
        // O turno acabou, com ou sem tarefa em segundo plano (agentes, shells): /rename é comando local.
        for (id, name) in pendingClaudeNames where activities[id] == .done || activities[id] == .waitingForWorkflow {
            pendingClaudeNames[id] = nil
            ClaudeSessionName.apply(name, to: id)
        }
    }

    /// What the screens said. `.some(nil)` is a footer naming no mode —
    /// manual — and clears the colour; a tab missing from `modes` could not
    /// be read this time, and keeps what it had.
    func noteClaudeModes(_ modes: [TabID: ClaudeMode?], activities: [TabID: ClaudeActivity] = [:]) {
        var next = claudeModes
        for (id, mode) in modes { next[id] = mode }
        var nextActivities = claudeActivities
        for (id, activity) in activities { nextActivities[id] = activity }
        // Claude Code opened in a tab that already has a name of its own.
        let nowClaude = Set(claudeTabs())
        if let known = knownClaudeTabs {
            for id in nowClaude.subtracting(known) {
                if let name = nameStore.tab(id) { pendingClaudeNames[id] = name }
            }
        }
        knownClaudeTabs = nowClaude
        sendPendingClaudeNames(nextActivities)
        // Tabs that are gone, or have stopped running Claude Code, lose it.
        let running = Set(claudeTabs())
        next = next.filter { running.contains($0.key) }
        let runningAI = Set(aiTabs().map { $0.0 })
        // A paused tab tells no turn (and so no notice): what its frozen screen shows is from before the pause.
        nextActivities = nextActivities.filter { runningAI.contains($0.key) && !paused.contains($0.key) }
        guard next != claudeModes || nextActivities != claudeActivities else { return }
        // When each tab began waiting on you, kept for as long as it waits:
        // the moment is what the badge breathes from, and a poll that finds
        // it still waiting must not make it new again.
        var since = waitingSince.filter { nextActivities[$0.key] == .waitingForYou }
        for (id, activity) in nextActivities where activity == .waitingForYou && since[id] == nil {
            since[id] = Date()
        }
        waitingSince = since
        for event in TabEvent.turns(from: claudeActivities, to: nextActivities) {
            onTabEvent?(event, tabName(event.tab))
        }
        // A turn that ends out of sight is news until the tab is entered; one that ends on screen is seen.
        let shown = Set(views.values.compactMap(\.tab))
        for (id, activity) in nextActivities where activity == .done
            && claudeActivities[id] != nil && claudeActivities[id] != .done && !shown.contains(id) {
            unseenDone.insert(id)
        }
        // One not read yet, just after launch, keeps its mark.
        unseenDone = unseenDone.filter { nextActivities[$0] == nil || nextActivities[$0] == .done }
        claudeModes = next
        claudeActivities = nextActivities
        publish()
    }

    /// A tab's title with the busy marks its program put there taken off.
    ///
    /// Programs that title themselves also spin: Claude Code writes `✳` and
    /// a rotating `◐◑◒◓` at the head of every title it sets. The row already
    /// says whether the tab is busy, with a mark of its own that means the
    /// same thing — so leaving these in prints it twice and puts punctuation
    /// where the eye is looking for a word. The sidebar drops the same `✳`
    /// for the same reason.
    static func plainTitle(_ title: String, fallback: String) -> String {
        let trimmed = title
            .drop { Self.spinnerMarks.contains($0) || $0.isWhitespace }
            .trimmingCharacters(in: .whitespaces)
        return trimmed.isEmpty ? fallback : trimmed
    }

    /// A title as a row draws it: the tab's number, the one `keep geral abas` and `keep enviar W N` know it by, between
    /// the AI's mark and the rest. Drawn only: no name, search or title a program set carries it. The workspace's
    /// general tab goes without: it is the workspace, and is called by its name (pedido de 10/12/2026).
    static func numberedTitle(_ title: String, of tab: TabID, general: Bool) -> String {
        guard !general else { return title }
        let plain = title.drop { Self.spinnerMarks.contains($0) || "◆✦".contains($0) || $0.isWhitespace }
        // A tab with no title is already called by its number: "Tab 4".
        guard plain.lowercased() != "tab \(tab.root)" else { return title }
        return "\(title[..<plain.startIndex])\(tab.root) \(plain)"
    }

    /// The marks Claude Code writes at the head of every title it sets: its
    /// own `✳`, and the frames of its spinner.
    private static let spinnerMarks: Set<Character> = ["✳", "◐", "◑", "◒", "◓", "✻", "✽"]

    /// What is running in the tab, with a guess for when the daemon cannot say.
    ///
    /// The daemon reads the name from the foreground process, which is the
    /// true answer — but it only reaches a client whose daemon is new enough
    /// to send it, and the daemon outlives the app by design. Until one is
    /// restarted the field is empty, and the row would go back to saying
    /// nothing about what it is.
    ///
    /// So: the marks above are Claude Code's signature — the sidebar already
    /// singles out `✳` as its doing — and a title wearing one is worth
    /// naming. A guess, and only ever used in place of silence: the moment
    /// the daemon answers, its answer wins.
    private static func program(of tab: TabEntity, core: String? = nil) -> String {
        let wearsClaudeMarks = tab.title.first.map(spinnerMarks.contains) == true
        if !tab.command.isEmpty {
            // An older daemon names the shell of a tab whose AI has a child of
            // its own in front (an MCP server, a php it ran), and a title
            // that has not been set yet names nothing: Claude Code's marks
            // and what the core found inside the tab say what it is.
            let name = tab.command.hasPrefix("-") ? String(tab.command.dropFirst()) : tab.command
            // Google's Antigravity CLI, by the name the app calls it everywhere else.
            if name == "antigravity" || name == "agy" { return "gemini" }
            if AIProgramKind.shells.contains(name) {
                if wearsClaudeMarks { return "claude" }
                if let core { return core }
            } else if core == "claude", isVersionNumber(name) {
                return "claude"
            }
            // Claude Code's own installer keeps each release as a file named
            // after its version, and the process is called what the file is:
            // `2.1.281`, which names nothing. Behind a title wearing its
            // marks, a bare version number is Claude Code.
            if wearsClaudeMarks, isVersionNumber(tab.command) { return "claude" }
            return tab.command
        }
        return wearsClaudeMarks ? "claude" : (core ?? "")
    }

    /// `program(of:)` with what the core found in the tab to settle it.
    /// The conversation of this tab, or of a pane of it, is out of memory.
    /// The workspace's general tab first, whatever order the rest is in: it
    /// runs the others, and is where the person looks first.
    static func generalFirst(_ ids: [UInt32], in workspace: String, general: Set<TabID>) -> [UInt32] {
        let first = ids.filter { general.contains(TabID(workspace: workspace, root: $0)) }
        return first + ids.filter { !first.contains($0) }
    }

    /// The turn as the rows draw it: an ended one nobody has entered since is `.doneUnseen`.
    /// What the tab said about itself (`keep estado`) comes first: it is said on purpose (`ClaudeActivity.shown`).
    private func shownActivity(_ id: TabID) -> ClaudeActivity? {
        // Paused, it is not at work nor waiting on anyone: no colour of a turn, and never the wait's.
        if paused.contains(id) { return nil }
        let turn = claudeActivities[id]
        return ClaudeActivity.shown(
            said: saidActivity(id), turn: turn == .done && unseenDone.contains(id) ? .doneUnseen : turn)
    }

    private func said(_ id: TabID) -> TabSaid? {
        workspaces.first { $0.name == id.workspace }?.tabs.first { $0.id == id }?.said
    }

    /// What the tab said, as its colour: a wait that asks nothing says no more once read.
    private func saidActivity(_ id: TabID) -> ClaudeActivity? {
        guard let said = said(id) else { return nil }
        return said.level == 3 && readWaits[Self.waitKey(id)] == Int(said.sinceMs) ? nil : said.activity
    }

    private static func waitKey(_ id: TabID) -> String { "\(id.workspace)/\(id.root)" }

    /// The person has the tab in front and it waits. With nothing asked the hand comes down; a question found later in
    /// the same wait raises it again.
    private func noteWaitRead(_ id: TabID, since: UInt64, asks: Bool) {
        // The state is said before the message is written: until the turn is over, the message read is the last one's.
        guard said(id)?.sinceMs == since, claudeActivities[id] != .working else { return }
        let key = Self.waitKey(id)
        let now = asks ? nil : Int(since)
        guard readWaits[key] != now else { return }
        readWaits[key] = now
        UserDefaults.standard.set(readWaits, forKey: Self.readWaitsKey)
        publish()
    }

    /// Since when the tab waits on you: an AI's question, or a state saying so.
    private func wantsYouSince(_ id: TabID) -> Date? {
        if let said = said(id), saidActivity(id) != nil { return said.level == 3 ? said.since ?? waitingSince[id] : nil }
        return waitingSince[id]
    }

    private func isAsleep(_ tab: TabEntity) -> Bool {
        asleep.contains(tab.id) || tab.panes.contains { asleep.contains(TabID(workspace: tab.id.workspace, root: $0.tab)) }
    }

    private func aiProgram(of tab: TabEntity) -> String {
        Self.program(of: tab, core: aiAccounts.agent(workspace: tab.id.workspace, tab: tab.id.root))
    }

    private static func isVersionNumber(_ name: String) -> Bool {
        let parts = name.split(separator: ".", omittingEmptySubsequences: false)
        return parts.count >= 2 && parts.allSatisfy { !$0.isEmpty && $0.allSatisfy(\.isNumber) }
    }

    /// The left column of a terminal row: which workspace, and where in it.
    ///
    /// The tab's directory relative to the workspace's own is the shortest
    /// true thing that separates siblings — `acmecorp/api` rather than
    /// `~/www/acmecorp/api`, and short enough to sit in a column. When the
    /// tab is at the workspace's root, or the daemon could not say where it
    /// is, the position stands in instead, but only where there is a sibling
    /// to be told apart from.
    private func context(
        for tab: TabEntity, in workspace: WorkspaceEntity, alone: Bool
    ) -> String {
        let name = workspace.name
        if let tail = relativePlace(of: tab.cwd, in: workspace) { return "\(name)/\(tail)" }
        guard !alone, let position = workspace.tabs.firstIndex(where: { $0.id == tab.id })
        else { return name }
        return "\(name) \(position + 1)"
    }

    /// The part of `cwd` below the workspace's own directory, or nil when it
    /// is not below it, is the directory itself, or is unknown.
    ///
    /// A tab that wandered outside its workspace keeps its last component
    /// rather than a path nobody can read in a column: `acmecorp` with a tab
    /// in `~/other/thing` reads `acmecorp/thing`, which is at least where it
    /// is, and the preview says the rest.
    private func relativePlace(of cwd: String, in workspace: WorkspaceEntity) -> String? {
        guard !cwd.isEmpty else { return nil }
        let path = (cwd as NSString).standardizingPath
        let root = (workspace.place as NSString).standardizingPath
        // A tail is only worth showing if it is a name. At the filesystem
        // root `lastPathComponent` is "/", which would read as a column with
        // a stray slash in it and say nothing about which tab this is.
        func named(_ tail: String) -> String? {
            tail.isEmpty || tail == "/" ? nil : tail
        }
        guard !workspace.place.isEmpty else {
            // No remembered directory to measure against: the tab's own last
            // component is the only thing on offer, and it says nothing when
            // it merely repeats the workspace's name.
            let tail = (path as NSString).lastPathComponent
            return tail == workspace.name ? nil : named(tail)
        }
        guard path != root else { return nil }
        // The slash matters: without it a root of `~/www/proj` would claim
        // `~/www/project-two` as one of its own.
        guard path.hasPrefix(root + "/") else {
            return named((path as NSString).lastPathComponent)
        }
        return named(String(path.dropFirst(root.count + 1)))
    }

    private func abbreviate(_ path: String) -> String {
        let home = NSHomeDirectory()
        return path.hasPrefix(home) ? "~" + path.dropFirst(home.count) : path
    }

    private func loadDestinations(for window: WindowID) {
        DispatchQueue.global(qos: .userInitiated).async {
            let paths = Zoxide.directories()
            DispatchQueue.main.async { [weak self] in
                guard let self, self.views[window]?.picker != nil else { return }
                self.destinations = paths
                let items = self.pickerItems(for: window)
                self.views[window]?.picker?.items = items
                self.publish()
            }
        }
    }

    /// Which preview request is the current one, so the ones the arrow keys
    /// left behind can be dropped rather than answered.
    private var previewGeneration = 0

    private func loadPreview(of tab: TabID, pane: UInt32, for item: String, in window: WindowID) {
        DispatchQueue.global(qos: .userInitiated).async {
            let text = (try? Daemon.colouredPreview(workspace: tab.workspace, tab: pane)) ?? ""
            DispatchQueue.main.async { [weak self] in
                guard let self, self.views[window]?.picker?.previewOf == item else { return }
                self.views[window]?.picker?.previewText = text
                self.publish()
            }
        }
    }

    /// Open a workspace named after a directory, with its first tab there.
    private func openWorkspace(at path: String, in window: WindowID) {
        let name = (path as NSString).lastPathComponent
        if workspaces.first(where: { $0.name == name })?.tabs.isEmpty == false {
            dispatch(.activateWorkspace(name), from: window)
            return
        }
        do {
            let id = try Daemon.newTab(in: name, cwd: path)
            refreshFromDaemon()
            activate(TabID(workspace: name, root: id), in: window)
            publish()
            renderer(window)?.focusActiveTerminal()
        } catch {
            renderer(window)?.present(error: error.localizedDescription)
        }
    }

    /// Re-list and reconcile after any mutation the daemon took part in.
    private func refreshFromDaemon() {
        generation += 1
        guard let listing = try? Daemon.list() else { return }
        reconcile(listing, placing: false)
    }

    /// Every window is offered a snapshot; only the ones whose own has
    /// changed are handed it.
    ///
    /// Rebuilt for all of them on every publish rather than working out which
    /// windows an intent could have touched — the per-window diff below is
    /// what keeps "unchanged values are silent" true, and it is exact, where
    /// that reasoning would only be careful. A selection change in one window
    /// leaves every other window's snapshot identical, so the others stay
    /// quiet on their own.
    /// The footer's list changed in a way the sidebar shows: its order, or
    /// which Claude account the tabs following it share. The tabs are named
    /// by their account's place in that list ("(IA·2)").
    func noteAccountListChanged() {
        accountListRevision += 1
        publish()
    }

    private var accountListRevision = 0

    private func publish() {
        for id in windowOrder {
            if let tab = shownTab(in: id) {
                focusHistories[id, default: FocusHistory()]
                    .visit(FocusPlace(tab: tab.id, pane: focusedPane(of: tab, in: id)))
            }
            guard let renderer = renderer(id) else { continue }
            let snapshot = makeSnapshot(for: id)
            guard snapshot != lastSnapshots[id] else { continue }
            lastSnapshots[id] = snapshot
            renderer.render(snapshot)
        }
        // What each window carries, kept with the places of what is not
        // running now; and nothing a window carries counts as put away.
        for id in windowOrder where views[id] != nil {
            remembered[id] = arrangement(of: id)
        }
        putAwayStore.remove(views.values.flatMap(\.workspaces))
        let arrangement = windowOrder.map { id in
            Arrangement(
                window: id, workspaces: remembered[id] ?? [],
                showing: views[id]?.workspaces ?? [], tab: views[id]?.tab)
        }
        if arrangement != lastArrangement {
            lastArrangement = arrangement
            onArrangementChange?()
        }
    }

    private func makeSnapshot(for window: WindowID) -> SessionSnapshot {
        let view = views[window] ?? WindowView()
        let sidebar = sidebarStore.state(for: window)
        // The workspaces this window carries, in its order — not everything
        // the daemon has. Anything missing is still a ⌘P away.
        let confinements = WorkspaceConfinement.all()
        let rows = view.workspaces.compactMap { name -> SessionSnapshot.SidebarRow? in
            guard let workspace = workspaces.first(where: { $0.name == name }) else { return nil }
            return SessionSnapshot.SidebarRow(
                name: workspace.name,
                title: nameStore.workspace(workspace.name) ?? workspace.name,
                subtitle: workspace.subtitle,
                tabs: workspace.tabs.count,
                running: workspace.tabs.flatMap(\.busyTitles),
                place: workspace.place,
                dot: workspace.dot,
                needsYou: workspace.tabs.filter { shownActivity($0.id) == .waitingForYou }.count,
                needsYouSince: workspace.tabs.compactMap { wantsYouSince($0.id) }.max(),
                isActive: workspace.name == view.workspace,
                tabRows: workspace.tabs.map { tab in
                    SessionSnapshot.SidebarTab(
                        id: tab.id,
                        title: Self.plainTitle(displayTitle(of: tab), fallback: "tab \(tab.id.root)"),
                        command: aiProgram(of: tab),
                        busy: isAtWork(tab),
                        isActive: tab.id == view.tab,
                        isElsewhere: views.contains {
                            $0.key != window && $0.value.tab == tab.id
                        },
                        claudeMode: claudeModes[tab.id],
                        claudeActivity: shownActivity(tab.id),
                        wantsYouSince: wantsYouSince(tab.id),
                        account: aiAccount(of: tab),
                        offersAccounts: aiHelperPresent,
                        said: tab.said?.line,
                        asleep: isAsleep(tab),
                        general: general.contains(tab.id),
                        canSleep: aiProgram(of: tab) == "claude",
                        sleeping: sleepingNow.contains(tab.id),
                        paused: paused.contains(tab.id),
                        pausing: pausingNow.contains(tab.id),
                        usageAccount: aiAccounts.confirmedAccount(
                            workspace: tab.id.workspace, tab: tab.id.root,
                            program: AIProgramKind(command: aiProgram(of: tab))),
                        runningAccount: aiRunning(of: tab),
                        provenAccount: aiAccounts.proven(
                            workspace: tab.id.workspace, tab: tab.id.root,
                            program: AIProgramKind(command: aiProgram(of: tab)))
                    )
                },
                expanded: !sidebar.folded.contains(workspace.name),
                confinedTo: confinements[workspace.name]
            )
        }
        let strip = (workspace(for: window)?.tabs ?? []).map { tab in
            SessionSnapshot.StripItem(
                id: tab.id,
                title: displayTitle(of: tab),
                busy: tab.busy,
                hasPanes: !tab.panes.isEmpty,
                isActive: tab.id == view.tab,
                isElsewhere: views.contains { $0.key != window && $0.value.tab == tab.id },
                claudeMode: claudeModes[tab.id],
                claudeActivity: shownActivity(tab.id),
                wantsYouSince: wantsYouSince(tab.id),
                command: aiProgram(of: tab),
                account: aiAccount(of: tab),
                offersAccounts: aiHelperPresent,
                runningAccount: aiRunning(of: tab),
                said: tab.said?.line,
                asleep: isAsleep(tab),
                general: general.contains(tab.id)
            )
        }
        let active = shownTab(in: window).map { tab in
            SessionSnapshot.ActiveTab(
                id: tab.id,
                title: displayTitle(of: tab),
                panes: tab.panes,
                focusedPane: focusedPane(of: tab, in: window),
                floats: tab.floats,
                floatTitles: tab.floatTitles,
                status: claudeStatuses[tab.id]
            )
        }
        let universe = Set(workspaces.flatMap { $0.tabs.map(\.id) })
        return SessionSnapshot(
            sidebar: sidebar, picker: view.picker,
            rows: rows, strip: strip, active: active, universe: universe,
            accountListRevision: accountListRevision)
    }
}
