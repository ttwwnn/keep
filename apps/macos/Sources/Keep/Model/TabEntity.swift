import Foundation

/// Layer 4: one entity per daemon root tab.
///
/// Owns what is *this tab's own business* — its label, whether it is busy,
/// its pane arrangement, and which pane holds the keyboard — and nothing
/// about how any of it is drawn. The sidebar is deliberately NOT here: it is
/// one state for the whole app, because furniture that rearranges itself as
/// you move between tabs reads as a glitch rather than as memory.
@MainActor
final class TabEntity {
    let id: TabID

    private(set) var title: String = ""
    private(set) var busy: Bool = false
    /// The title of every pane here that is busy, root included. Plural
    /// because a tab can have three things running in it, and knowing about
    /// one of them is knowing the wrong amount.
    private(set) var busyTitles: [String] = []
    private(set) var panes: [PaneState] = []
    /// The panes, root included, that float over the tab or kept the frame they last floated in.
    private(set) var floats: [UInt32: PaneFloat] = [:]
    /// What the floating panes are called, for their bar and their capsule.
    private(set) var floatTitles: [UInt32: String] = [:]
    /// What the split shows and what floats over it.
    var layout: PaneLayout { PaneLayout(root: id.root, panes: panes, floats: floats) }
    private(set) var focusedPane: UInt32
    /// Where the tab is working, from the daemon. The root's, not a pane's:
    /// a tab is one place in the picker, and the root is the one that opened
    /// it. Empty when the daemon does not know or is too old to say.
    private(set) var cwd: String = ""
    /// When anything last happened here, across the whole tab. The newest of
    /// root and panes: a build finishing in the pane beside the one you typed
    /// in is still this tab having been active.
    private(set) var lastActive: Date?
    /// What is holding the terminal. The root's, like `cwd` — a tab is one
    /// row in the picker, and the root is the pane it opened as.
    private(set) var command: String = ""
    /// The root's shell process, from the daemon; zero when it cannot say.
    /// Not part of what "changed" means: it is set once and stays.
    private(set) var shellPid: UInt32 = 0
    /// What the tab said about itself (`keep estado`): the most pressing of
    /// root and panes. Nil when none has said anything.
    private(set) var said: TabSaid?

    init(id: TabID) {
        self.id = id
        self.focusedPane = id.root
    }

    /// Apply one daemon poll. Returns true when anything observable changed,
    /// so a quiet poll publishes nothing.
    @discardableResult
    func apply(root: Daemon.Tab, panes daemonPanes: [Daemon.Tab]) -> Bool {
        let newTitle = root.label
        let newBusy = root.busy || daemonPanes.contains { $0.busy }
        // Whose titles to show while something runs: the ones it is running
        // in. Reading the root's would name a shell sitting at a prompt
        // whenever the work is happening in a pane beside it.
        var newBusyTitles: [String] = root.busy ? [root.label] : []
        newBusyTitles += daemonPanes.filter(\.busy).map(\.label)
        let newPanes = daemonPanes.map {
            PaneState(tab: $0.id, splitOf: $0.splitOf, splitDir: $0.splitDir)
        }
        let newCwd = root.cwd
        let newLastActive = ([root] + daemonPanes).compactMap(\.lastActive).max()
        // `lastActive` is deliberately not in `changed`: a tab producing
        // output moves it on every poll, and republishing the whole tab twice
        // a second for a clock nothing is drawing is a lot of nothing. The
        // picker reads it when it builds its list, which is the only place it
        // is shown.
        let newCommand = root.command
        let newSaid = ([root] + daemonPanes).compactMap(TabSaid.init).max { $0.urgency < $1.urgency }
        var newFloats: [UInt32: PaneFloat] = [:]
        var newFloatTitles: [UInt32: String] = [:]
        for tab in [root] + daemonPanes where tab.float != PaneFloat() {
            newFloats[tab.id] = tab.float
            if tab.float.floats { newFloatTitles[tab.id] = tab.label }
        }
        let changed = newTitle != title || newBusy != busy || newPanes != panes
            || newBusyTitles != busyTitles || newCwd != cwd || newCommand != command || newSaid != said
            || newFloats != floats || newFloatTitles != floatTitles
        floats = newFloats
        floatTitles = newFloatTitles
        title = newTitle
        busy = newBusy
        busyTitles = newBusyTitles
        panes = newPanes
        cwd = newCwd
        lastActive = newLastActive
        command = newCommand
        said = newSaid
        shellPid = root.shellPid
        // A focused pane that died falls back to the root.
        if focusedPane != id.root && !newPanes.contains(where: { $0.tab == focusedPane }) {
            focusedPane = id.root
        }
        return changed
    }

    /// Whether a pane id belongs to this tab at all.
    func owns(pane: UInt32) -> Bool {
        pane == id.root || panes.contains { $0.tab == pane }
    }

    /// Remember which pane has the keyboard — but only a pane of this tab.
    /// Focus arrives from views, and a view can be handed the responder by
    /// AppKit while it belongs to a tab nobody is looking at; remembering
    /// that would aim the next split or close at another tab's work.
    /// Adopt a title straight from the surface showing it.
    ///
    /// Returns whether it changed anything, so a repaint that says the same
    /// thing does not publish a snapshot to every window.
    func noteTitle(_ newTitle: String) -> Bool {
        guard newTitle != title else { return false }
        title = newTitle
        return true
    }

    func noteFocus(pane: UInt32) {
        guard owns(pane: pane) else { return }
        focusedPane = pane
    }
}

/// What a tab said about itself (`keep estado`, docs: README "Controle"):
/// a level and a text, written by whatever runs in it and shown as text.
struct TabSaid: Hashable {
    let level: UInt8
    let text: String
    let since: Date?

    init?(_ tab: Daemon.Tab) {
        guard (1...4).contains(tab.state) else { return nil }
        level = tab.state
        text = tab.stateText
        since = tab.stateSince
    }

    /// The colour the tab takes, as an AI's turn gives it: at work, waiting on
    /// you, over. Stopped colours nothing; its text still shows.
    var activity: ClaudeActivity? {
        switch level {
        case 2: return .working
        case 3: return .waitingForYou
        case 4: return .done
        default: return nil
        }
    }

    /// When it was said, in the daemon's milliseconds.
    var sinceMs: UInt64 { UInt64(((since?.timeIntervalSince1970 ?? 0) * 1000).rounded()) }

    /// Which of a tab's panes speaks for it: one waiting on you first.
    var urgency: Int { [0, 1, 3, 4, 2][Int(level)] }

    /// The level in words, for the row's tooltip.
    var levelName: String { ["", "parado", "trabalhando", "bloqueado", "concluído"][Int(level)] }

    /// The line the sidebar and the tooltip show.
    var line: String { text.isEmpty ? levelName : "\(text) (\(levelName))" }
}
