import AppKit
import Foundation

/// Talks to keepd over its unix socket.
///
/// Mirrors `crates/keep-proto`: frames are `[tag: u8][len: u32 be][payload]`.
/// Kept deliberately small — the app only needs to enumerate and kill
/// workspaces. Terminal I/O never comes through here; a surface runs the
/// `keep` client as its child process instead.
enum Daemon {
    struct Tab: Identifiable, Hashable {
        var id: UInt32
        var cols: UInt16
        var rows: UInt16
        var clients: UInt32
        var finished: Bool
        /// What the program inside called itself (OSC 0/2). Often empty.
        var title: String
        /// A command is running, as opposed to a shell waiting at a prompt.
        var busy: Bool
        /// The tab this one is a pane of (0 = standalone), and where it sits.
        var splitOf: UInt32
        var splitDir: UInt8
        /// Where the tab's foreground process is working. Empty when the
        /// daemon could not read it, and always empty from a daemon that
        /// predates the field.
        var cwd: String = ""
        /// When a byte last went either way. Nil from a daemon too old to
        /// say, which the picker shows as no time at all rather than as now.
        var lastActive: Date?
        /// What is holding the terminal — `claude`, `nvim`, `zsh`. Empty from
        /// a daemon too old to say.
        var command: String = ""
        /// The tab's shell process. Zero from a daemon too old to say. Stable
        /// for the tab's life, unlike the process in front of it.
        var shellPid: UInt32 = 0
        /// What the tab said about itself (`keep estado`, or the mark a
        /// program writes): a level — 0 none, 1 stopped, 2 at work, 3
        /// waiting on someone, 4 done —, its text, and since when. From a
        /// daemon too old to say, nothing.
        var state: UInt8 = 0
        var stateText: String = ""
        var stateSince: Date?
        /// Whether the pane floats over its tab, and where (`keep_proto::Float`). From a daemon too old to say,
        /// in the split.
        var float = PaneFloat()

        /// Shells retitle constantly and usually with the host and path,
        /// which says nothing useful in a list of tabs from one machine.
        var label: String {
            let trimmed = title.trimmingCharacters(in: .whitespaces)
            guard !trimmed.isEmpty else { return "Tab \(id)" }
            if let tail = trimmed.split(separator: ":").last, trimmed.contains("@") {
                return String(tail)
            }
            return trimmed
        }
    }

    struct Workspace: Identifiable, Hashable {
        var name: String
        var tabs: [Tab]
        var id: String { name }

        var clients: UInt32 { tabs.reduce(0) { $0 + $1.clients } }
        var liveTabs: [Tab] { tabs.filter { !$0.finished } }

        /// Tabs that anchor a window; panes hang off one of these.
        var rootTabs: [Tab] { liveTabs.filter { $0.splitOf == 0 } }

        /// The panes belonging to a root, in creation order, following chains
        /// (a pane split from a pane still lands in the root's window).
        func panes(of root: UInt32) -> [Tab] {
            var owner: [UInt32: UInt32] = [:]
            for t in liveTabs { owner[t.id] = t.splitOf }
            func rootOf(_ id: UInt32) -> UInt32 {
                var cur = id
                var hops = 0
                while let up = owner[cur], up != 0, hops < 64 {
                    cur = up
                    hops += 1
                }
                return cur
            }
            return liveTabs.filter { $0.splitOf != 0 && rootOf($0.id) == root }
        }
        /// Any tab actually running something.
        var busy: Bool { liveTabs.contains { $0.busy } }

        /// What the session is doing matters more than who is watching it, so
        /// running wins over attached.
        var stateLabel: String {
            if liveTabs.isEmpty { return "empty" }
            if busy { return "running" }
            return clients > 0 ? "attached" : "idle"
        }
    }

    enum Failure: Error, LocalizedError {
        case cannotConnect(String)
        case protocolError(String)

        var errorDescription: String? {
            switch self {
            case .cannotConnect(let p): return "cannot reach the keep daemon at \(p)"
            case .protocolError(let m): return "protocol error: \(m)"
            }
        }
    }

    private static let tagList: UInt8 = 0x01
    private static let tagList2: UInt8 = 0x0d
    private static let tagList3: UInt8 = 0x0e
    private static let tagList4: UInt8 = 0x0f
    private static let tagAttach: UInt8 = 0x02
    private static let tagInput: UInt8 = 0x14
    private static let tagNewTab: UInt8 = 0x03
    private static let tagKill: UInt8 = 0x06
    private static let tagCloseTab: UInt8 = 0x07
    private static let tagPreview: UInt8 = 0x08
    private static let tagPreviewVt: UInt8 = 0x0b
    private static let tagMoveTab: UInt8 = 0x0c
    private static let tagSearch: UInt8 = 0x09
    private static let tagSessions: UInt8 = 0x81
    private static let tagSessions2: UInt8 = 0x9b
    private static let tagSessions3: UInt8 = 0x9c
    private static let tagSessions4: UInt8 = 0x9d
    private static let tagError: UInt8 = 0x84
    private static let tagOk: UInt8 = 0x85
    private static let tagAttached: UInt8 = 0x87
    private static let tagTabCreated: UInt8 = 0x88
    private static let tagPreviewText: UInt8 = 0x89
    private static let tagRearrange: UInt8 = 0x0a
    private static let tagSearchHits: UInt8 = 0x9a
    private static let tagCloseLater: UInt8 = 0x21
    private static let tagReopen: UInt8 = 0x22
    private static let tagEndClosed: UInt8 = 0x23
    private static let tagReopened: UInt8 = 0xa1
    private static let tagClosedEnded: UInt8 = 0xa2
    private static let tagList5: UInt8 = 0x31
    private static let tagSetFloat: UInt8 = 0x32
    private static let tagSessions5: UInt8 = 0xb1

    /// How long the daemon holds a closed tab for ⇧⌘T, out of sight and still running (`CLOSED_HOLD` in keepd).
    /// `KEEP_REABRIR_S` shortens it for the tests, in the daemon and here alike.
    static var closedHold: TimeInterval {
        guard let secs = ProcessInfo.processInfo.environment["KEEP_REABRIR_S"].flatMap(Double.init), secs > 0
        else { return 60 }
        return secs
    }

    static var socketPath: String {
        if let override = ProcessInfo.processInfo.environment["KEEP_SOCKET"] {
            return override
        }
        let base = ProcessInfo.processInfo.environment["XDG_RUNTIME_DIR"]
            ?? ProcessInfo.processInfo.environment["TMPDIR"]
            ?? "/tmp"
        let who = ProcessInfo.processInfo.environment["USER"] ?? "default"
        return (base as NSString).appendingPathComponent("keep-\(who).sock")
    }

    /// When the running daemon started, as the birth of its socket says.
    ///
    /// Tab ids are the daemon's and start over when it does; anything the app
    /// keeps against an id needs to know which daemon it was kept under.
    static var startedAt: Date? {
        (try? FileManager.default.attributesOfItem(atPath: socketPath))?[.creationDate] as? Date
    }

    /// Start keepd if nothing is listening yet.
    ///
    /// The daemon is not a child of this app: it has to outlive every client,
    /// including the window that happened to launch it.
    static func ensureRunning() throws {
        try KeepStateFile.validateConnection(socket: socketPath, directory: stateDirectory())
        if let fd = try? connect() {
            close(fd)
            return
        }
        let candidates = [
            ProcessInfo.processInfo.environment["KEEPD_BIN"],
            Bundle.main.bundleURL.appendingPathComponent("Contents/Resources/keepd").path,
            "/usr/local/bin/keepd",
        ].compactMap { $0 }

        guard let exe = candidates.first(where: { FileManager.default.isExecutableFile(atPath: $0) })
        else { throw Failure.cannotConnect(socketPath) }

        let proc = Process()
        proc.executableURL = URL(fileURLWithPath: exe)
        proc.standardOutput = FileHandle.nullDevice
        proc.standardError = FileHandle.nullDevice
        try proc.run()

        let deadline = Date().addingTimeInterval(5)
        while Date() < deadline {
            if let fd = try? connect() {
                close(fd)
                return
            }
            Thread.sleep(forTimeInterval: 0.05)
        }
        throw Failure.cannotConnect(socketPath)
    }

    /// Every workspace and its tabs.
    ///
    /// Asked twice over, the fuller question first, the same way
    /// `colouredPreview` asks for a preview: a daemon that predates `cwd` and
    /// `lastActive` closes on the tag it does not know, and a list without
    /// them is better than no list. The daemon outlives every client, so the
    /// app will meet one older than itself whenever it is rebuilt — and that
    /// is exactly when nobody wants to be told to restart it and lose their
    /// sessions.
    ///
    /// The third question comes first, for the daemon's own identity that
    /// travels with it (`lastInfo`); a daemon that refuses it is not asked it
    /// again for the rest of its life.
    static func list() throws -> [Workspace] {
        try localList() + remoteWorkspaces()
    }

    /// This computer's daemon alone.
    private static func localList() throws -> [Workspace] {
        let born = startedAt
        // The fifth first, with each pane's float; then the fourth, with each tab's state; the same refusal rule.
        for level in [5, 4, 3] where !refused(level, born) {
            do {
                let (info, listing) = try askForList(level: level)
                remember(info)
                return listing
            } catch Failure.protocolError {
                refuse(level, born)
            } catch {
                // Not reached at all: the older questions will say why.
                break
            }
        }
        let answer: (listing: [Workspace], peer: UInt32?)
        do {
            answer = try askForList(tag: tagList2)
        } catch {
            answer = try askForList(tag: tagList)
        }
        remember(answer.peer.map { Info(pid: $0, startedMs: nil) })
        return answer.listing
    }

    /// Which daemon answered: its process, and — from one that knows the
    /// third question — when it started, in unix milliseconds. The same two
    /// figures `keep ia abas` says it read, which is how an answer about the
    /// tabs is known to be about these tabs. An older daemon does not say
    /// either; its process is the one at the other end of the socket.
    struct Info: Equatable {
        let pid: UInt32
        let startedMs: UInt64?
    }

    /// The daemon behind the last list, or nil before one answered.
    static var lastInfo: Info? {
        infoLock.lock()
        defer { infoLock.unlock() }
        return info
    }

    private static let infoLock = NSLock()
    nonisolated(unsafe) private static var info: Info?
    /// The daemon, by the birth of its socket, that refused the third
    /// question, and the fourth.
    nonisolated(unsafe) private static var refusedBy: [Int: Date] = [:]

    private static func remember(_ answer: Info?) {
        infoLock.lock()
        info = answer
        infoLock.unlock()
    }

    private static func refused(_ level: Int, _ born: Date?) -> Bool {
        infoLock.lock()
        defer { infoLock.unlock() }
        guard let born, let refused = refusedBy[level] else { return false }
        return abs(born.timeIntervalSince(refused)) < 0.001
    }

    private static func refuse(_ level: Int, _ born: Date?) {
        infoLock.lock()
        refusedBy[level] = born
        infoLock.unlock()
    }

    /// The third, the fourth or the fifth question: the daemon's identity, then the list.
    private static func askForList(level: Int, at path: String? = nil) throws -> (Info, [Workspace]) {
        let sock = try path.map { try connect($0, remote: true) } ?? connect()
        defer { close(sock) }
        try send(sock, tag: level == 5 ? tagList5 : level == 4 ? tagList4 : tagList3, payload: Data())
        let (tag, payload) = try recv(sock)
        switch tag {
        case tagSessions3 where level == 3, tagSessions4 where level == 4, tagSessions5 where level == 5:
            var r = Reader(payload)
            let info = Info(pid: try r.u32(), startedMs: try r.u64())
            return (info, try decodeWorkspaces(&r, level: level))
        case tagError:
            var r = Reader(payload)
            throw Failure.protocolError(try r.string())
        default:
            throw Failure.protocolError("unexpected reply tag \(tag)")
        }
    }

    private static func askForList(tag question: UInt8) throws -> (listing: [Workspace], peer: UInt32?) {
        let sock = try connect()
        defer { close(sock) }
        // Asked before the question: the daemon hangs up once it has
        // answered, and a connection it has left no longer names it — the
        // answers of `keep ia abas` were then never believed.
        let daemon = peer(sock)
        try send(sock, tag: question, payload: Data())

        let (tag, payload) = try recv(sock)
        var r = Reader(payload)
        switch tag {
        case tagSessions:
            return (try decodeWorkspaces(&r, level: 1), daemon)
        case tagSessions2:
            return (try decodeWorkspaces(&r, level: 2), daemon)
        case tagError:
            throw Failure.protocolError(try r.string())
        default:
            throw Failure.protocolError("unexpected reply tag \(tag)")
        }
    }

    /// The process at the other end of a connection to the socket — the
    /// daemon — as the kernel says it.
    private static func peer(_ fd: Int32) -> UInt32? {
        var pid: pid_t = 0
        var size = socklen_t(MemoryLayout<pid_t>.size)
        guard getsockopt(fd, SOL_LOCAL, LOCAL_PEERPID, &pid, &size) == 0, pid > 0 else { return nil }
        return UInt32(pid)
    }

    /// Open a new tab in a workspace, creating the workspace if needed.
    /// Returns the new tab's id.
    @discardableResult
    static func newTab(
        in workspace: String,
        cwd: String = "",
        cols: UInt16 = 80,
        rows: UInt16 = 24,
        splitOf: UInt32 = 0,
        splitDir: UInt8 = 0
    ) throws -> UInt32 {
        let (sock, workspace) = try connect(for: workspace)
        defer { close(sock) }
        var w = Writer()
        w.string(workspace)
        w.string(cwd)          // empty: inherit the daemon's
        w.u16(cols)
        w.u16(rows)
        w.u32(splitOf)
        w.data.append(splitDir)
        try send(sock, tag: tagNewTab, payload: w.data)

        let (tag, payload) = try recv(sock)
        var r = Reader(payload)
        switch tag {
        case tagTabCreated: return try r.u32()
        case tagError: throw Failure.protocolError(try r.string())
        default: throw Failure.protocolError("unexpected reply tag \(tag)")
        }
    }

    /// Type into a tab no surface of this app is attached to.
    ///
    /// For a tab whose surface was hibernated (`SurfacePool.hibernate`): the
    /// shell goes on in the daemon, and the app may still have a word to say
    /// to it. Attaches as the `keep` client does, but as a viewer of zero by
    /// zero — "not looking", which the daemon leaves out when it sizes the
    /// tab, so nothing is resized for a keystroke — writes the bytes, and
    /// hangs up. Blocking, a few seconds at most: call it off the main thread.
    static func sendInput(_ bytes: [UInt8], workspace: String, tab: UInt32) throws {
        let (sock, workspace) = try connect(for: workspace)
        defer { close(sock) }
        var limit = timeval(tv_sec: 2, tv_usec: 0)
        setsockopt(sock, SOL_SOCKET, SO_RCVTIMEO, &limit, socklen_t(MemoryLayout<timeval>.size))

        var w = Writer()
        w.string(workspace)
        w.u32(tab)
        w.u16(0)
        w.u16(0)
        try send(sock, tag: tagAttach, payload: w.data)

        let (tag, payload) = try recv(sock)
        if tag == tagError {
            var r = Reader(payload)
            throw Failure.protocolError(try r.string())
        }
        guard tag == tagAttached else {
            throw Failure.protocolError("unexpected reply tag \(tag)")
        }
        // The screen it is handed on attaching is read out of the way, so
        // that nothing is left unread when this side closes.
        _ = try recv(sock)

        try send(sock, tag: tagInput, payload: Data(bytes))
        // Hung up from this side, the daemon reads the input before it reads
        // the end. Its answer — the end of the connection — is waited for a
        // moment, reading what it streams meanwhile, and no longer: a program
        // that never stops drawing would keep the stream going for good.
        shutdown(sock, SHUT_WR)
        let deadline = Date().addingTimeInterval(2)
        var scrap = [UInt8](repeating: 0, count: 4096)
        while Date() < deadline, read(sock, &scrap, scrap.count) > 0 {}
    }

    static func closeTab(_ tab: UInt32, in workspace: String) throws {
        let asked = workspace
        let (sock, workspace) = try connect(for: workspace)
        defer { close(sock) }
        var w = Writer()
        w.string(workspace)
        w.u32(tab)
        try send(sock, tag: tagCloseTab, payload: w.data)

        let (tag, payload) = try recv(sock)
        if tag == tagError {
            var r = Reader(payload)
            throw Failure.protocolError(try r.string())
        }
        noteClose("\(workspace)/\(tab): fechou a aba", in: asked)
    }

    /// Close tabs so that ⇧⌘T can bring them back for a while (`ClientMsg::CloseLater`): a tab's root and its
    /// panes as one, or a lone pane. False when the daemon predates holding — it hangs up on a message it does not
    /// know, and nothing was closed: the caller closes for good instead, as before.
    static func closeLater(_ tabs: [UInt32], in workspace: String) throws -> Bool {
        let asked = workspace
        let (sock, workspace) = try connect(for: workspace)
        defer { close(sock) }
        var w = Writer()
        w.string(workspace)
        w.u32(UInt32(tabs.count))
        for tab in tabs { w.u32(tab) }
        try send(sock, tag: tagCloseLater, payload: w.data)
        guard let (tag, payload) = try? recv(sock) else { return false }
        if tag == tagError {
            var r = Reader(payload)
            throw Failure.protocolError(try r.string())
        }
        noteClose("\(workspace)/[\(tabs.map(String.init).joined(separator: ", "))]: fechou (o ⇧⌘T a traz de volta)", in: asked)
        return true
    }

    /// The tabs closed last that the daemon still holds, brought back where they were: their workspace and their
    /// ids, the root first. Nil when none is held, or the daemon predates holding.
    /// Asked of the daemon `workspace` is on (the latest closed here), this computer's when nil.
    static func reopen(on workspace: String? = nil) throws -> (workspace: String, tabs: [UInt32])? {
        let host = workspace.flatMap(remote)?.host
        let sock = try host.map { try connect(to: $0) } ?? connect()
        defer { close(sock) }
        try send(sock, tag: tagReopen, payload: Data())
        guard let (tag, payload) = try? recv(sock) else { return nil }
        var r = Reader(payload)
        switch tag {
        case tagReopened:
            let workspace = try r.string()
            let count = try r.u32()
            var tabs: [UInt32] = []
            for _ in 0..<min(count, 4096) { tabs.append(try r.u32()) }
            return (host.map { "\($0):\(workspace)" } ?? workspace, tabs)
        case tagError: return nil
        default: throw Failure.protocolError("unexpected reply tag \(tag)")
        }
    }

    /// End held tabs now: the groups holding any of `tabs` in `workspace`, every one of `workspace` when `tabs` is
    /// empty, every one held when `workspace` is empty too. How many groups ended.
    @discardableResult
    static func endClosed(_ tabs: [UInt32] = [], in workspace: String = "") throws -> Int {
        let (sock, workspace) = workspace.isEmpty ? (try connect(), workspace) : try connect(for: workspace)
        defer { close(sock) }
        var w = Writer()
        w.string(workspace)
        w.u32(UInt32(tabs.count))
        for tab in tabs { w.u32(tab) }
        try send(sock, tag: tagEndClosed, payload: w.data)
        guard let (tag, payload) = try? recv(sock) else { return 0 }
        var r = Reader(payload)
        return tag == tagClosedEnded ? Int(try r.u32()) : 0
    }

    /// Float a pane over its tab, put it away as a capsule, move it, or put it back in the split
    /// (`ClientMsg::SetFloat`). False when the daemon predates floating panes: it hangs up on the message and
    /// nothing changed. Throws the daemon's refusal — the last pane of a tab left in its split never floats.
    static func setFloat(_ float: PaneFloat, of tab: UInt32, in workspace: String) throws -> Bool {
        let (sock, workspace) = try connect(for: workspace)
        defer { close(sock) }
        var w = Writer()
        w.string(workspace)
        w.u32(tab)
        w.u8(float.mode.rawValue)
        w.u16(float.x)
        w.u16(float.y)
        w.u16(float.w)
        w.u16(float.h)
        try send(sock, tag: tagSetFloat, payload: w.data)
        guard let (tag, payload) = try? recv(sock) else { return false }
        if tag == tagError {
            var r = Reader(payload)
            throw Failure.protocolError(try r.string())
        }
        return true
    }

    /// Where one pane should end up.
    struct Move {
        let tab: UInt32
        let splitOf: UInt32
        let splitDir: UInt8
    }

    /// Put panes somewhere else in the arrangement, all of them or none.
    static func rearrange(_ moves: [Move], in workspace: String) throws {
        guard !moves.isEmpty else { return }
        let (sock, workspace) = try connect(for: workspace)
        defer { close(sock) }
        var w = Writer()
        w.string(workspace)
        w.u32(UInt32(moves.count))
        for move in moves {
            w.u32(move.tab)
            w.u32(move.splitOf)
            w.u8(move.splitDir)
        }
        try send(sock, tag: tagRearrange, payload: w.data)

        let (tag, payload) = try recv(sock)
        if tag == tagError {
            var r = Reader(payload)
            throw Failure.protocolError(try r.string())
        }
    }

    /// A tab's screen as plain text, without attaching to it.
    ///
    /// The daemon holds every tab's grid, so showing what a tab is doing
    /// costs a snapshot rather than a client — including for tabs of a
    /// workspace this app has never opened.
    /// The screen a preview shows, with its colours still on it.
    ///
    /// Falls back to the plain one, which every daemon has answered since
    /// before this existed: an older daemon reading a tag it does not know
    /// closes the connection, and a preview that arrives without colour is
    /// better than a preview that does not arrive.
    static func colouredPreview(workspace: String, tab: UInt32) throws -> String {
        do {
            return try preview(workspace: workspace, tab: tab, tag: tagPreviewVt)
        } catch {
            return try preview(workspace: workspace, tab: tab)
        }
    }

    static func preview(
        workspace: String, tab: UInt32, tag: UInt8 = tagPreview
    ) throws -> String {
        let (sock, workspace) = try connect(for: workspace)
        defer { close(sock) }
        var w = Writer()
        w.string(workspace)
        w.u32(tab)
        try send(sock, tag: tag, payload: w.data)

        let (tag, payload) = try recv(sock)
        var r = Reader(payload)
        switch tag {
        case tagPreviewText: return try r.string()
        case tagError: throw Failure.protocolError(try r.string())
        default: throw Failure.protocolError("unexpected reply tag \(tag)")
        }
    }

    /// Move a tab — panes and all — to another workspace. The shells carry
    /// on untouched; the reply is the tab's id in its new home.
    static func moveTab(_ tab: UInt32, from workspace: String, to: String) throws -> UInt32 {
        // A tab moves within one daemon: from a computer to another it would be another shell.
        guard remote(workspace)?.host == remote(to)?.host else {
            throw Failure.protocolError("uma aba não muda de computador")
        }
        let to = remote(to)?.name ?? to
        let asked = workspace
        let (sock, workspace) = try connect(for: workspace)
        defer { close(sock) }
        var w = Writer()
        w.string(workspace)
        w.u32(tab)
        w.string(to)
        try send(sock, tag: tagMoveTab, payload: w.data)

        let (tag, payload) = try recv(sock)
        var r = Reader(payload)
        switch tag {
        case tagTabCreated:
            noteClose("\(workspace)/\(tab): moveu para \(to)", in: asked)
            return try r.u32()
        case tagError: throw Failure.protocolError(try r.string())
        default: throw Failure.protocolError("unexpected reply tag \(tag)")
        }
    }

    struct Hit: Hashable {
        var workspace: String
        var tab: UInt32
        var line: UInt32
        /// How many lines the tab's history holds. `line` counts from the
        /// oldest, which is the end a terminal trims; distance from the
        /// newest is the part two terminals agree on.
        var total: UInt32
        var text: String
        /// How far back the line sits from the newest one.
        var fromEnd: UInt32 { total > line ? total - 1 - line : 0 }
        /// Byte range of the match inside `text`.
        var matchStart: UInt32
        var matchLength: UInt32
        var before: [String]
        var after: [String]
    }

    /// Lines of history matching `query`. `scope` of nil searches every tab
    /// the daemon has; naming one searches only that pane.
    static func search(
        _ query: String, limit: UInt32 = 200, scope: (workspace: String, tab: UInt32)? = nil
    ) throws -> [Hit] {
        let host = scope.flatMap { remote($0.workspace) }?.host
        let (sock, scoped) = try scope.map { try connect(for: $0.workspace) } ?? (connect(), "")
        defer { close(sock) }
        var w = Writer()
        w.string(query)
        w.u32(limit)
        w.string(scoped)
        w.u32(scope?.tab ?? 0)
        try send(sock, tag: tagSearch, payload: w.data)

        let (tag, payload) = try recv(sock)
        var r = Reader(payload)
        switch tag {
        case tagSearchHits:
            let count = try r.u32()
            var hits: [Hit] = []
            hits.reserveCapacity(Int(min(count, 4096)))
            for _ in 0..<count {
                let workspace = try r.string()
                let tab = try r.u32()
                let line = try r.u32()
                let total = try r.u32()
                let text = try r.string()
                let matchStart = try r.u32()
                let matchLength = try r.u32()
                var before: [String] = []
                for _ in 0..<(try r.u32()) { before.append(try r.string()) }
                var after: [String] = []
                for _ in 0..<(try r.u32()) { after.append(try r.string()) }
                hits.append(Hit(
                    workspace: host.map { "\($0):\(workspace)" } ?? workspace, tab: tab, line: line, total: total, text: text,
                    matchStart: matchStart, matchLength: matchLength,
                    before: before, after: after))
            }
            return hits
        case tagError: throw Failure.protocolError(try r.string())
        default: throw Failure.protocolError("unexpected reply tag \(tag)")
        }
    }

    static func kill(_ name: String) throws {
        let asked = name
        let (sock, name) = try connect(for: name)
        defer { close(sock) }
        var w = Writer()
        w.string(name)
        try send(sock, tag: tagKill, payload: w.data)

        let (tag, payload) = try recv(sock)
        if tag == tagError {
            var r = Reader(payload)
            throw Failure.protocolError(try r.string())
        }
        guard tag == tagOk else {
            throw Failure.protocolError("unexpected reply tag \(tag)")
        }
        noteClose("\(name): fechou o workspace", in: asked)
    }

    /// A close the app asked of its own daemon, in the daemon's log beside the socket (`keep_proto::registro`), with
    /// what the person did: the daemon from before 0.3.281 writes nothing down, and only the app knows the key or the
    /// click (pedido de 11/12/2026: workspaces sumiam sem que se soubesse por quem).
    private static func noteClose(_ what: String, in workspace: String) {
        guard remote(workspace) == nil else { return }
        let log = (socketPath as NSString).deletingPathExtension + ".abas.log"
        let fd = open(log, O_WRONLY | O_APPEND | O_CREAT | O_NOFOLLOW, 0o600)
        guard fd >= 0 else { return }
        defer { close(fd) }
        let said = "\(what); pedido pelo app do Mac, pid \(getpid()) (\(personAction()))"
        let line = "\(Int(Date().timeIntervalSince1970)) " + String(said.map { $0.isNewline ? " " : $0 }) + "\n"
        _ = line.utf8CString.withUnsafeBufferPointer { write(fd, $0.baseAddress, $0.count - 1) }
    }

    /// The key or click that led here; none when the app closed on its own (a timer, the daemon's list).
    private static func personAction() -> String {
        guard Thread.isMainThread else { return "fora da thread principal" }
        guard let event = NSApp.currentEvent else { return "sem tecla nem clique: o próprio app" }
        switch event.type {
        case .keyDown:
            let f = event.modifierFlags
            let mods = (f.contains(.control) ? "⌃" : "") + (f.contains(.option) ? "⌥" : "")
                + (f.contains(.shift) ? "⇧" : "") + (f.contains(.command) ? "⌘" : "")
            return "tecla \(mods)\((event.charactersIgnoringModifiers ?? "").uppercased())"
        case .leftMouseDown, .leftMouseUp: return "clique"
        case .rightMouseDown, .rightMouseUp: return "clique direito"
        default: return "evento \(event.type.rawValue), não de tecla nem clique"
        }
    }

    // MARK: - socket

    /// `remote`: a host's, through `keep host servir`; a question there waits 15 s at most, so that a network gone
    /// quiet does not hold whoever asked.
    private static func connect(_ path: String = socketPath, remote: Bool = false) throws -> Int32 {
        let fd = socket(AF_UNIX, SOCK_STREAM, 0)
        guard fd >= 0 else { throw Failure.cannotConnect(path) }

        var addr = sockaddr_un()
        addr.sun_family = sa_family_t(AF_UNIX)
        let bytes = Array(path.utf8)
        guard bytes.count < MemoryLayout.size(ofValue: addr.sun_path) else {
            close(fd)
            throw Failure.cannotConnect(path)
        }
        withUnsafeMutablePointer(to: &addr.sun_path) { raw in
            raw.withMemoryRebound(to: CChar.self, capacity: bytes.count + 1) { dst in
                for (i, b) in bytes.enumerated() { dst[i] = CChar(bitPattern: b) }
                dst[bytes.count] = 0
            }
        }

        let size = socklen_t(MemoryLayout<sockaddr_un>.size)
        let ok = withUnsafePointer(to: &addr) { raw in
            raw.withMemoryRebound(to: sockaddr.self, capacity: 1) { sa in
                Darwin.connect(fd, sa, size)
            }
        }
        guard ok == 0 else {
            close(fd)
            throw Failure.cannotConnect(path)
        }
        if remote {
            var limit = timeval(tv_sec: 15, tv_usec: 0)
            setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &limit, socklen_t(MemoryLayout<timeval>.size))
            setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &limit, socklen_t(MemoryLayout<timeval>.size))
        }
        return fd
    }

    // MARK: - other computers (docs/remoto.md)

    /// The daemon `workspace` is on and its name there: a named host's, through `keep host servir`, for
    /// `host:workspace`; this computer's for anything else. A host the last listing could not reach is not waited on.
    private static func connect(for workspace: String) throws -> (Int32, String) {
        guard let (host, name) = remote(workspace) else { return (try connect(), workspace) }
        return (try connect(to: host), name)
    }

    private static func connect(to host: String) throws -> Int32 {
        hostLock.lock()
        let offline = offlineHosts.contains(host)
        hostLock.unlock()
        if offline { throw Failure.cannotConnect(hostSocket(host)) }
        return try serving(host)
    }

    /// A connection to `keep host servir <host>`, started when nothing answers yet (it ends by itself when idle).
    private static func serving(_ host: String) throws -> Int32 {
        let path = hostSocket(host)
        if let fd = try? connect(path, remote: true) { return fd }
        let proc = Process()
        proc.executableURL = URL(fileURLWithPath: KeepCLI.bundledPath)
        proc.arguments = ["host", "servir", host]
        // The core's own environment: a password linked to the host is read from the Keychain the sheet keeps it in.
        let environment = KeepCLI.environment(ProcessInfo.processInfo.environment)
        KeepCLI.prepare(environment)
        proc.environment = environment
        proc.standardInput = FileHandle.nullDevice
        proc.standardOutput = FileHandle.nullDevice
        proc.standardError = FileHandle.nullDevice
        try proc.run()
        let deadline = Date().addingTimeInterval(5)
        while Date() < deadline {
            if let fd = try? connect(path, remote: true) { return fd }
            Thread.sleep(forTimeInterval: 0.05)
        }
        throw Failure.cannotConnect(path)
    }

    /// `host:workspace` of a named host: the host and the workspace there. Nil for a workspace of this computer —
    /// one whose name only looks like that, with no host of that name, included.
    static func remote(_ workspace: String) -> (host: String, name: String)? {
        guard let colon = workspace.firstIndex(of: ":") else { return nil }
        let host = String(workspace[..<colon])
        guard hostNames.contains(host) else { return nil }
        return (host, String(workspace[workspace.index(after: colon)...]))
    }

    /// Where `keep host servir` answers for a host: `keep_proto::host_address`.
    static func hostSocket(_ host: String) -> String {
        "/tmp/keep-ssh-\(geteuid())/host-\(host).sock"
    }

    /// The named hosts (`keep host add`, in `~/.config/keep/hosts.json`), read again when the file changes. A name
    /// that is not one ssh would take as one is left out, as `keep` leaves it.
    static var hostNames: [String] {
        hostLock.lock()
        defer { hostLock.unlock() }
        let stamp = (try? FileManager.default.attributesOfItem(atPath: hostsFile))?[.modificationDate] as? Date
        if stamp != hostsStamp {
            hostsStamp = stamp
            let hosts = (try? Data(contentsOf: URL(fileURLWithPath: hostsFile)))
                .flatMap { try? JSONSerialization.jsonObject(with: $0) as? [String: Any] }?["hosts"] as? [[String: Any]]
            let valid = CharacterSet.alphanumerics.union(CharacterSet(charactersIn: "._@%+-"))
            cachedHostNames = (hosts ?? []).compactMap { $0["nome"] as? String }.filter {
                !$0.isEmpty && !$0.hasPrefix("-") && $0.unicodeScalars.allSatisfy { $0.isASCII && valid.contains($0) }
            }
        }
        return cachedHostNames
    }

    private static var hostsFile: String {
        let env = ProcessInfo.processInfo.environment
        let base = env["XDG_CONFIG_HOME"].flatMap { $0.isEmpty ? nil : $0 }
            ?? (NSHomeDirectory() as NSString).appendingPathComponent(".config")
        return (base as NSString).appendingPathComponent("keep/hosts.json")
    }

    private static let hostLock = NSLock()
    nonisolated(unsafe) private static var hostsStamp: Date?
    nonisolated(unsafe) private static var cachedHostNames: [String] = []
    /// Each host's last listing, its workspaces named `host:workspace`.
    nonisolated(unsafe) private static var remoteListings: [String: [Workspace]] = [:]
    nonisolated(unsafe) private static var offlineHosts: Set<String> = []
    nonisolated(unsafe) private static var refreshing: Set<String> = []
    /// When each host that does not answer is asked again, and how long it waited last (`pause(after:signIn:)`).
    nonisolated(unsafe) private static var nextLook: [String: (at: Date, wait: TimeInterval)] = [:]
    /// Hosts that do not answer because they cannot sign in (`keep host testar`: a password, or a host key).
    nonisolated(unsafe) private static var cannotSignIn: Set<String> = []
    /// Hosts whose password was just linked (`linkPassword`): asked again at once, and why it fails asked again too.
    nonisolated(unsafe) private static var recheck: Set<String> = []

    /// How long a host that did not answer waits before it is asked again: from 5 s, doubling to a minute; ten minutes
    /// when it cannot sign in, for each look is then a failed login there — servers shut out an address that keeps
    /// failing (fail2ban; OpenSSH's own PerSourcePenalties, since 9.8, after about three in a row), the person's own
    /// ssh with it. A password linked asks at once.
    static func pause(after last: TimeInterval?, signIn: Bool) -> TimeInterval {
        signIn ? 600 : min((last ?? 2.5) * 2, 60)
    }

    /// Ask each named host for its listing, off the caller's thread, one question per host at a time (the poller
    /// calls this every tick), a host that does not answer only once its wait is over. It keeps its last listing and
    /// is marked unreachable.
    static func refreshRemote() {
        let names = hostNames
        let now = Date()
        hostLock.lock()
        for gone in remoteListings.keys where !names.contains(gone) {
            remoteListings[gone] = nil
            offlineHosts.remove(gone)
        }
        let due = names.filter { !refreshing.contains($0) && (nextLook[$0].map { $0.at <= now } ?? true) }
        refreshing.formUnion(due)
        hostLock.unlock()
        for host in due {
            DispatchQueue.global(qos: .utility).async {
                let listing = try? listHost(host)
                hostLock.lock()
                let stopped = listing == nil && (!offlineHosts.contains(host) || recheck.contains(host))
                recheck.remove(host)
                if let listing {
                    remoteListings[host] = listing
                    offlineHosts.remove(host)
                    nextLook[host] = nil
                    cannotSignIn.remove(host)
                } else {
                    offlineHosts.insert(host)
                }
                hostLock.unlock()
                // Why, asked once as it stops answering: a server that takes only a password is a question for the
                // person (`Session.askHostPassword`).
                let why = stopped ? reason(host) : nil
                hostLock.lock()
                if let why {
                    if why.signIn { cannotSignIn.insert(host) } else { cannotSignIn.remove(host) }
                    if let ask = why.ask, !passwordAsks.contains(ask) { passwordAsks.append(ask) }
                }
                if listing == nil, !recheck.contains(host) {
                    let delay = pause(after: nextLook[host]?.wait, signIn: cannotSignIn.contains(host))
                    nextLook[host] = (Date().addingTimeInterval(delay), delay)
                }
                refreshing.remove(host)
                hostLock.unlock()
            }
        }
    }

    /// A named host whose server takes only a password, and the Keep has none for it or the one linked was refused
    /// (docs/remoto.md): the session asks the person for it, on the passwords sheet.
    struct PasswordAsk: Equatable {
        let host: String
        /// The password of the Keep's linked to the host, when one is.
        let linked: String?
    }

    nonisolated(unsafe) private static var passwordAsks: [PasswordAsk] = []

    /// The next host to ask a password for, handed over once.
    static func takePasswordAsk() -> PasswordAsk? {
        hostLock.lock()
        defer { hostLock.unlock() }
        return passwordAsks.isEmpty ? nil : passwordAsks.removeFirst()
    }

    /// What the core says of a host that stopped answering (`keep host testar`): whether it cannot sign in, and a
    /// question for the person when the way in is a password.
    private static func reason(_ host: String) -> (signIn: Bool, ask: PasswordAsk?)? {
        let asked = KeepCLI.run(KeepCLI.bundledPath, ["host", "testar", host, "--json"], within: 45, name: "keep host testar")
        guard case .success(let output) = asked,
              let answer = (try? JSONSerialization.jsonObject(with: output.data)) as? [String: Any],
              let error = answer["erro"] as? String
        else { return nil }
        let ask = error == "senha" ? PasswordAsk(host: host, linked: answer["senha"] as? String) : nil
        return (["senha", "chave-do-host"].contains(error), ask)
    }

    /// Link the Keep's password `name` to `host` (`keep host senha`): ssh signs in to it with that one from then on,
    /// and the host is asked again at once.
    static func linkPassword(_ name: String, to host: String) -> Result<Void, KeepCLI.Failure> {
        let linked = KeepCLI.run(KeepCLI.bundledPath, ["host", "senha", host, name, "--json"], within: 10, name: "keep host senha")
        switch linked {
        case .success(let output) where output.status == 0:
            hostLock.lock()
            recheck.insert(host)
            nextLook[host] = nil
            hostLock.unlock()
            return .success(())
        case .success(let output):
            return .failure(KeepCLI.Failure("o keep host senha saiu com \(output.status)", status: output.status))
        case .failure(let failure):
            return .failure(failure)
        }
    }

    /// A host's workspaces, named `host:workspace`. Its processes are another computer's: no tab of it carries a
    /// process this app could look up here.
    private static func listHost(_ host: String) throws -> [Workspace] {
        close(try serving(host))
        var listing: [Workspace] = []
        for level in [5, 4] {
            do {
                listing = try askForList(level: level, at: hostSocket(host)).1
                break
            } catch Failure.protocolError where level == 5 {
                continue
            }
        }
        return listing.map { workspace in
            var workspace = workspace
            workspace.name = "\(host):\(workspace.name)"
            workspace.tabs = workspace.tabs.map { tab in
                var tab = tab
                tab.shellPid = 0
                return tab
            }
            return workspace
        }
    }

    /// Every host's last listing. The tabs of one the last question did not reach say so on themselves, in the
    /// words and the colour of a tab that is waiting on someone (`keep estado`): `sem conexão com <host>`.
    private static func remoteWorkspaces() -> [Workspace] {
        hostLock.lock()
        defer { hostLock.unlock() }
        return remoteListings.keys.sorted().flatMap { host -> [Workspace] in
            let listing = remoteListings[host] ?? []
            guard offlineHosts.contains(host) else { return listing }
            return listing.map { workspace in
                var workspace = workspace
                workspace.tabs = workspace.tabs.map { tab in
                    var tab = tab
                    tab.state = 3
                    tab.stateText = "sem conexão com \(host)"
                    return tab
                }
                return workspace
            }
        }
    }

    private static func send(_ fd: Int32, tag: UInt8, payload: Data) throws {
        var frame = Data([tag])
        frame.append(contentsOf: withUnsafeBytes(of: UInt32(payload.count).bigEndian) { Array($0) })
        frame.append(payload)
        try frame.withUnsafeBytes { buf in
            var sent = 0
            while sent < buf.count {
                let n = write(fd, buf.baseAddress!.advanced(by: sent), buf.count - sent)
                guard n > 0 else { throw Failure.protocolError("short write") }
                sent += n
            }
        }
    }

    private static func recv(_ fd: Int32) throws -> (UInt8, Data) {
        let head = try readExactly(fd, 5)
        let tag = head[0]
        let len = head.subdata(in: 1..<5).withUnsafeBytes {
            UInt32(bigEndian: $0.loadUnaligned(as: UInt32.self))
        }
        guard len <= 16 * 1024 * 1024 else { throw Failure.protocolError("frame too large") }
        let payload = len == 0 ? Data() : try readExactly(fd, Int(len))
        return (tag, payload)
    }

    private static func readExactly(_ fd: Int32, _ count: Int) throws -> Data {
        var out = Data(capacity: count)
        var buf = [UInt8](repeating: 0, count: count)
        var got = 0
        while got < count {
            let n = read(fd, &buf[got], count - got)
            guard n > 0 else { throw Failure.protocolError("truncated frame") }
            got += n
        }
        out.append(contentsOf: buf)
        return out
    }

    /// The three layouts differ only by fields at the tail of each tab, so
    /// they are read by one function: tab records sit back to back with no
    /// length of their own, and a decoder that reads the wrong number of them
    /// finds the next tab's id inside the middle of this one.
    private static func decodeWorkspaces(
        _ r: inout Reader, level: Int
    ) throws -> [Workspace] {
        let count = try r.u32()
        var out: [Workspace] = []
        out.reserveCapacity(Int(min(count, 4096)))
        for _ in 0..<count {
            let name = try r.string()
            let tabCount = try r.u32()
            var tabs: [Tab] = []
            tabs.reserveCapacity(Int(min(tabCount, 4096)))
            for _ in 0..<tabCount {
                var tab = Tab(
                    id: try r.u32(),
                    cols: try r.u16(),
                    rows: try r.u16(),
                    clients: try r.u32(),
                    finished: try r.u8() != 0,
                    title: try r.string(),
                    busy: try r.u8() != 0,
                    splitOf: try r.u32(),
                    splitDir: try r.u8()
                )
                if level >= 2 {
                    tab.cwd = try r.string()
                    let stamp = try r.u64()
                    // Zero is the daemon saying it does not know, which is not
                    // the same as 1970.
                    tab.lastActive = stamp == 0
                        ? nil : Date(timeIntervalSince1970: Double(stamp) / 1000)
                    tab.command = try r.string()
                }
                if level >= 3 {
                    // The shell's process is kept: it names the tab for the
                    // status line's files and never changes. The one holding
                    // the terminal is read past — the core's `keep ia abas`
                    // is what reads processes, and a figure that changes with
                    // every command run would have the sidebar redrawn for
                    // nothing.
                    tab.shellPid = try r.u32()
                    _ = try r.u32()
                }
                if level >= 4 {
                    tab.state = try r.u8()
                    tab.stateText = try r.string()
                    let since = try r.u64()
                    tab.stateSince = since == 0 ? nil : Date(timeIntervalSince1970: Double(since) / 1000)
                    // The exit code and how many were announced: `keep esperar`'s, not the app's.
                    _ = try r.u32()
                    _ = try r.u32()
                }
                if level >= 5 {
                    let mode = PaneFloat.Mode(rawValue: try r.u8()) ?? .none
                    tab.float = PaneFloat(mode: mode, x: try r.u16(), y: try r.u16(), w: try r.u16(), h: try r.u16())
                }
                tabs.append(tab)
            }
            out.append(Workspace(name: name, tabs: tabs))
        }
        return out
    }
}

// MARK: - wire helpers

private struct Writer {
    var data = Data()
    mutating func u8(_ v: UInt8) {
        data.append(v)
    }
    mutating func u16(_ v: UInt16) {
        data.append(contentsOf: withUnsafeBytes(of: v.bigEndian) { Array($0) })
    }
    mutating func u32(_ v: UInt32) {
        data.append(contentsOf: withUnsafeBytes(of: v.bigEndian) { Array($0) })
    }
    mutating func string(_ s: String) {
        let bytes = Array(s.utf8)
        u32(UInt32(bytes.count))
        data.append(contentsOf: bytes)
    }
}

private struct Reader {
    private let data: Data
    private var pos: Int
    init(_ data: Data) {
        self.data = data
        self.pos = data.startIndex
    }
    private mutating func take(_ n: Int) throws -> Data {
        guard pos + n <= data.endIndex else { throw Daemon.Failure.protocolError("truncated") }
        defer { pos += n }
        return data.subdata(in: pos..<(pos + n))
    }
    mutating func u8() throws -> UInt8 { try take(1)[0] }
    mutating func u16() throws -> UInt16 {
        try take(2).withUnsafeBytes { UInt16(bigEndian: $0.loadUnaligned(as: UInt16.self)) }
    }
    mutating func u32() throws -> UInt32 {
        try take(4).withUnsafeBytes { UInt32(bigEndian: $0.loadUnaligned(as: UInt32.self)) }
    }
    mutating func u64() throws -> UInt64 {
        try take(8).withUnsafeBytes { UInt64(bigEndian: $0.loadUnaligned(as: UInt64.self)) }
    }
    mutating func string() throws -> String {
        let n = Int(try u32())
        guard let s = String(data: try take(n), encoding: .utf8) else {
            throw Daemon.Failure.protocolError("invalid utf-8")
        }
        return s
    }
}
