import AppKit
import UniformTypeIdentifiers

/// What happens to the text under a ⌘-click: a web address or mail link goes
/// to the browser or the mail app, a file path opens in whatever the Mac
/// opens that kind of file with, and a folder opens in the Finder.
///
/// Paths arrive as they were printed, so they may be `~/x`, relative to the
/// shell's directory, or carry the `:line` or `:line:col` that tools append.
enum LinkOpener {
    /// The file or folder a printed path stands for, or nil when nothing
    /// there exists. The path is tried whole first (a file may really be
    /// called `a:1`), then without a trailing `:line[:col]`.
    ///
    /// A relative path is tried against the `others` (where Claude Code works) and then `directory` (the shell's):
    /// Claude changes folder inside its own Bash tool without the shell ever printing a prompt, and names files
    /// from where it is, so a name both folders have is the one in its folder.
    static func resolve(_ text: String, from directory: String?, others: [String] = []) -> URL? {
        var candidates = [text]
        var trimmed = text
        for _ in 0..<2 {
            guard let colon = trimmed.lastIndex(of: ":"),
                !trimmed[trimmed.index(after: colon)...].isEmpty,
                trimmed[trimmed.index(after: colon)...].allSatisfy(\.isNumber)
            else { break }
            trimmed = String(trimmed[..<colon])
            candidates.append(trimmed)
        }
        for candidate in candidates {
            let expanded = (candidate as NSString).expandingTildeInPath
            let bases = expanded.hasPrefix("/") ? [""] : (others + [directory].compactMap { $0 })
            for base in bases {
                let path = ((base.isEmpty ? expanded : (base as NSString).appendingPathComponent(expanded)) as NSString)
                    .standardizingPath
                if FileManager.default.fileExists(atPath: path), spelledAsIs(path) {
                    return URL(fileURLWithPath: path)
                }
            }
        }
        return candidates.lazy.compactMap { scratchFile(named: $0) }.first
    }

    /// Whether the folder has an entry spelled as the path's last part. The Mac's disk takes `Jev` for `jev`, and a
    /// word of a sentence is not the program of that name in some folder: the click on the "Jev: …" line of Claude
    /// Code opened the Finder on `~/.local/bin`, a folder of the session, at its `jev` (pedido de 13/12/2026).
    private static func spelledAsIs(_ path: String) -> Bool {
        let name = (path as NSString).lastPathComponent
        guard name != "/" else { return true }
        let parent = (path as NSString).deletingLastPathComponent
        return (try? FileManager.default.contentsOfDirectory(atPath: parent))?.contains(name) ?? true
    }

    /// Where Claude Code keeps the files it writes for a session, one folder
    /// per project and session. Under test it is pointed elsewhere.
    private static let scratchRoot = ProcessInfo.processInfo.environment["KEEP_SCRATCH_ROOT"]
        ?? "/private/tmp/claude-\(getuid())"

    /// A bare file name that Claude Code printed for a file it made in a
    /// scratchpad (`pergunta-nova.mp3`): it is not in the tab's folder, but
    /// in the session's `scratchpad` or one folder below it. Any session's
    /// will do, the newest file wins. Nil for anything with a slash or
    /// without an extension, so a plain word never names a file.
    static func scratchFile(named name: String) -> URL? {
        guard !name.isEmpty, !name.contains("/"), !name.hasPrefix("~"),
            !(name as NSString).pathExtension.isEmpty
        else { return nil }
        let fm = FileManager.default
        func children(_ dir: String) -> [String] {
            ((try? fm.contentsOfDirectory(atPath: dir)) ?? []).map { (dir as NSString).appendingPathComponent($0) }
        }
        var best: (path: String, date: Date)?
        for project in children(scratchRoot) {
            for session in children(project) {
                let pad = (session as NSString).appendingPathComponent("scratchpad")
                for dir in [pad] + children(pad) {
                    let path = (dir as NSString).appendingPathComponent(name)
                    var isDirectory: ObjCBool = false
                    guard fm.fileExists(atPath: path, isDirectory: &isDirectory), !isDirectory.boolValue,
                        let date = (try? fm.attributesOfItem(atPath: path))?[.modificationDate] as? Date
                    else { continue }
                    if best == nil || date > best!.date { best = (path, date) }
                }
            }
        }
        return best.map { URL(fileURLWithPath: $0.path) }
    }

    /// The file a ⌘-click meant when the runtime handed over only part of
    /// its path. Two ways that happens, both seen in Claude Code:
    ///   - a path longer than the row is broken across rows by the program
    ///     itself, the rest indented on the next one, so to the terminal they
    ///     are two words on two lines;
    ///   - a file dropped into the tab arrives with its spaces escaped
    ///     (`Captura\ de\ Tela.png`), and the runtime stops at the backslash.
    /// So the word around what was found is taken whole, escaped spaces and
    /// all, joined with the row above when it starts its row and with the row
    /// below when it ends it, and the longest piece that names a file wins.
    /// `lines` is the screen, `row` roughly where the pointer was on it.
    static func recover(
        _ text: String, in lines: [String], near row: Int?, from directory: String?, others: [String] = []
    ) -> URL? {
        for hit in hits(of: text, in: lines, near: row) {
            for candidate in candidates(lines, hit.line, hit.start, hit.end) {
                if let url = resolve(candidate, from: directory, others: others) { return url }
            }
        }
        for hit in hits(of: text, in: lines, near: row) {
            let folders = foldersNamed(in: lines, near: hit.line)
            guard !folders.isEmpty else { continue }
            for candidate in candidates(lines, hit.line, hit.start, hit.end) {
                if let url = file(named: candidate, in: folders) { return url }
            }
        }
        return nil
    }

    /// How far from the click a folder the screen names still counts: a
    /// list under its heading, not a path from another command.
    private static let folderReach = 20

    /// The folders the rows around `row` name (`~/Downloads`, `/tmp/x`), the
    /// nearest first, each once: the heading of a list of bare names says
    /// where they are ("PDFs (em ~/Downloads)").
    static func foldersNamed(in lines: [String], near row: Int) -> [String] {
        // Checked before the range is made: an empty screen would make one that ends before it starts.
        guard lines.indices.contains(row) else { return [] }
        let reach = max(0, row - folderReach)...min(lines.count - 1, row + folderReach)
        var found: [String] = []
        for index in reach.sorted(by: { abs($0 - row) != abs($1 - row) ? abs($0 - row) < abs($1 - row) : $0 < $1 }) {
            for word in lines[index].split(whereSeparator: \.isWhitespace) {
                let folder = String(word).trimmingCharacters(in: wrapping)
                guard folder.hasPrefix("/") || folder.hasPrefix("~/") else { continue }
                let path = (folder as NSString).expandingTildeInPath
                if !found.contains(path) { found.append(path) }
            }
        }
        return found
    }

    /// A bare file name in one of `folders`, the first that has it. Nil for
    /// anything with a slash or without an extension, as for a scratchpad name.
    static func file(named name: String, in folders: [String]) -> URL? {
        guard !name.isEmpty, !name.contains("/"), !name.hasPrefix("~"),
            !(name as NSString).pathExtension.isEmpty
        else { return nil }
        for folder in folders {
            let path = (folder as NSString).appendingPathComponent(name)
            var isDirectory: ObjCBool = false
            if FileManager.default.fileExists(atPath: path, isDirectory: &isDirectory), !isDirectory.boolValue {
                return URL(fileURLWithPath: (path as NSString).standardizingPath)
            }
        }
        return nil
    }

    /// The pieces to try for a hit on `lines[line]` between `start` and
    /// `end`, longest first.
    private static func candidates(_ lines: [String], _ line: Int, _ start: Int, _ end: Int) -> [String] {
        let chars = Array(lines[line])
        let (low, high) = word(chars, start, end)
        let middle = String(chars[low..<high])
        var before: [String] = []
        var index = line
        // Up the screen while the word starts its row and the row above
        // ends in one; past the first, only rows that are that word alone.
        if chars[..<low].allSatisfy(\.isWhitespace) {
            while index > 0, before.count < 3 {
                index -= 1
                let above = Array(lines[index].trimmingTrailingWhitespace)
                guard !above.isEmpty else { break }
                let (l, h) = word(above, above.count - 1, above.count)
                before.insert(String(above[l..<h]), at: 0)
                guard above[..<l].allSatisfy(\.isWhitespace) else { break }
            }
        }
        var after: [String] = []
        index = line
        if chars[high...].allSatisfy(\.isWhitespace) {
            while index < lines.count - 1, after.count < 3 {
                index += 1
                let below = Array(lines[index])
                guard let first = below.firstIndex(where: { !$0.isWhitespace }) else { break }
                let (l, h) = word(below, first, first + 1)
                after.append(String(below[l..<h]))
                guard below[h...].allSatisfy(\.isWhitespace) else { break }
            }
        }
        // A path with plain blanks in it, longer than any word, before the word alone.
        var found = spaced(chars, low, high)
        for b in (0...before.count).reversed() {
            for a in (0...after.count).reversed() {
                let joined = before.suffix(b).joined() + middle + after.prefix(a).joined()
                for piece in [unescaped(joined), joined] {
                    for trimmed in [piece, piece.trimmingCharacters(in: wrapping)]
                    where !trimmed.isEmpty && !found.contains(trimmed) {
                        found.append(trimmed)
                    }
                }
            }
        }
        return found
    }

    /// How many words a path with plain blanks in it may span on each side of the hit.
    private static let spacedReach = 8

    /// The pieces of a path with plain blanks in it, as Claude Code prints a
    /// file it sends (`[file] ~/Documents/Planilha em 5 minutos.pptx (1.5MB)`):
    /// to the runtime and to `word` the blank ends the path, and the piece
    /// left names nothing (24/11/2026). From a word on the row that starts a
    /// path (`/`, `~/`) at or before the hit, through the hit, to a word
    /// after it — always more than one word —, longest first. Only a piece
    /// that names something on disk is opened, so prose around a path costs
    /// a look, never a wrong file.
    private static func spaced(_ chars: [Character], _ low: Int, _ high: Int) -> [String] {
        var words: [(Int, Int)] = []
        var index = 0
        while index < chars.count {
            if chars[index].isWhitespace { index += 1; continue }
            let (l, h) = word(chars, index, index + 1)
            words.append((l, h))
            index = max(h, index + 1)
        }
        guard let at = words.firstIndex(where: { $0.0 <= low && high <= $0.1 }) else { return [] }
        var found: [String] = []
        for first in stride(from: at, through: max(0, at - spacedReach), by: -1) {
            let opening = String(chars[words[first].0..<words[first].1]).drop { "`'\"(<[{".contains($0) }
            guard opening.hasPrefix("/") || opening.hasPrefix("~/") else { continue }
            let from = words[first].1 - opening.count
            for last in stride(from: min(words.count - 1, at + spacedReach), through: at, by: -1) where last > first {
                let piece = String(chars[from..<words[last].1])
                for trimmed in [piece, piece.trimmingCharacters(in: wrapping)] where !found.contains(trimmed) {
                    found.append(trimmed)
                }
            }
        }
        return found.sorted { $0.count > $1.count }
    }

    /// The run of text around `start..<end` that a shell would read as one
    /// word: no blanks in it, except a blank a backslash escapes.
    private static func word(_ chars: [Character], _ start: Int, _ end: Int) -> (Int, Int) {
        var low = start
        while low > 0, !chars[low - 1].isWhitespace || (low >= 2 && chars[low - 2] == "\\") {
            low -= 1
        }
        var high = end
        while high < chars.count, !chars[high].isWhitespace || (high > 0 && chars[high - 1] == "\\") {
            high += 1
        }
        return (low, high)
    }

    /// What a word dropped into a shell stands for: `\x` is `x`.
    private static func unescaped(_ text: String) -> String {
        var out = ""
        var escaping = false
        for char in text {
            if escaping { out.append(char); escaping = false }
            else if char == "\\" { escaping = true }
            else { out.append(char) }
        }
        return out
    }

    /// Quotes, brackets and the sentence's own punctuation around a path.
    private static let wrapping = CharacterSet(charactersIn: "`'\"()<>[]{}.,;:!?")

    /// A test build is not to open anything on the machine it runs on: with
    /// this set, what would have been opened is appended to that file instead.
    private static let logPath = ProcessInfo.processInfo.environment["KEEP_LINK_LOG"]

    /// The app to play an audio file in when the Mac's own choice for it is
    /// the Music app, which here starts and quits at once without playing
    /// anything: QuickTime Player plays it. Nil for any other file, and for
    /// audio the person has pointed at another app.
    static func audioPlayer(for url: URL) -> URL? {
        guard url.isFileURL, UTType(filenameExtension: url.pathExtension)?.conforms(to: .audio) == true,
            let chosen = NSWorkspace.shared.urlForApplication(toOpen: url),
            Bundle(url: chosen)?.bundleIdentifier == "com.apple.Music"
        else { return nil }
        return NSWorkspace.shared.urlForApplication(withBundleIdentifier: "com.apple.QuickTimePlayerX")
    }

    /// Extensions that run, install or load something when they are opened (the Terminal runs a `.command`, the Script
    /// Editor a `.scpt`, an `.inetloc` or a `.webloc` goes to any address, …).
    private static let activeExtensions: Set<String> = [
        "app", "command", "tool", "terminal", "workflow", "action", "scpt", "scptd", "applescript", "jar", "pkg", "mpkg",
        "dmg", "webloc", "inetloc", "fileloc", "sh", "bash", "zsh", "csh", "ksh", "py", "rb", "pl",
        "dylib", "bundle", "plugin", "kext", "prefpane", "saver", "service", "workflow", "wflow", "shortcut",
        "mobileconfig", "configprofile", "ovpn", "rdp", "vncloc", "afploc", "ftploc", "scriptsuite",
    ]

    /// Whether opening this file would run it (or install, mount or load it) rather than show it: an application, a
    /// script or anything with the execute bit, a disk image, a configuration profile. A click on its name in a
    /// program's output is not a decision to run it — the terminal's output is anybody's — so it is shown in the
    /// Finder instead, where opening it is the person's own act.
    static func runsWhenOpened(_ url: URL) -> Bool {
        guard url.isFileURL else { return false }
        let ext = url.pathExtension.lowercased()
        if activeExtensions.contains(ext) { return true }
        var isDirectory: ObjCBool = false
        guard FileManager.default.fileExists(atPath: url.path, isDirectory: &isDirectory) else { return false }
        if isDirectory.boolValue {
            // A folder is shown. A package that is an application (`Contents/MacOS`) is run.
            return (try? url.resourceValues(forKeys: [.isApplicationKey]).isApplication) == true
        }
        return FileManager.default.isExecutableFile(atPath: url.path)
    }

    private static func hand(_ url: URL) -> Bool {
        if runsWhenOpened(url) {
            Trace.log("link", "not opened, it would run: \(url.path)")
            return reveal(url)
        }
        guard let logPath else {
            if let player = audioPlayer(for: url) {
                NSWorkspace.shared.open([url], withApplicationAt: player, configuration: NSWorkspace.OpenConfiguration())
                return true
            }
            return NSWorkspace.shared.open(url)
        }
        let line = (url.isFileURL ? url.path : url.absoluteString) + "\n"
        if let handle = FileHandle(forWritingAtPath: logPath) {
            handle.seekToEndOfFile()
            handle.write(Data(line.utf8))
            try? handle.close()
        } else {
            try? line.write(toFile: logPath, atomically: false, encoding: .utf8)
        }
        return true
    }

    /// The file or folder the word under the pointer stands for, pieced back
    /// together from the screen as for a click, or nil when it names nothing.
    static func file(
        for word: String, from directory: String?, others: [String] = [], screen: [String], near row: Int?
    ) -> URL? {
        recover(word, in: screen, near: row, from: directory, others: others)
            ?? resolve(word, from: directory, others: others)
    }

    /// The word at a cell of the screen, as a shell would read it (blanks
    /// escaped by a backslash stay inside it), or nil on a blank or off the
    /// screen.
    static func wordAt(_ lines: [String], row: Int, column: Int) -> String? {
        guard lines.indices.contains(row) else { return nil }
        let chars = Array(lines[row])
        guard chars.indices.contains(column),
            !chars[column].isWhitespace || (column > 0 && chars[column - 1] == "\\")
        else { return nil }
        let (low, high) = word(chars, column, column + 1)
        return String(chars[low..<high])
    }

    /// Shows a file in the Finder, selected in its folder. Under test the
    /// request is appended to the log, as an opening is.
    @discardableResult
    static func reveal(_ url: URL) -> Bool {
        guard let logPath else {
            NSWorkspace.shared.activateFileViewerSelecting([url])
            return true
        }
        let line = "reveal " + url.path + "\n"
        if let handle = FileHandle(forWritingAtPath: logPath) {
            handle.seekToEndOfFile()
            handle.write(Data(line.utf8))
            try? handle.close()
        } else {
            try? line.write(toFile: logPath, atomically: false, encoding: .utf8)
        }
        return true
    }

    /// The file a link stands for: one that is there, of any kind (a picture
    /// pasted as `[Image #N]`, a PDF, a sheet, a folder). Nil for a web
    /// address or a file no longer there.
    static func file(behind link: String) -> URL? {
        guard let url = URL(string: link), url.isFileURL,
            FileManager.default.fileExists(atPath: url.path)
        else { return nil }
        return url
    }

    /// The numbers of the `[Image #N]` on the screen.
    static func imageNumbers(in lines: [String]) -> Set<Int> {
        var found = Set<Int>()
        for line in lines {
            for match in line.matches(of: #/\[Image #(\d+)\]/#) {
                if let n = Int(match.1) { found.insert(n) }
            }
        }
        return found
    }

    /// The N of the `[Image #N]` a column of a row falls on, or nil.
    /// The number of a picture Claude Code shows without one (`[Image]`, `[Image sent to Claude]`) under `column` of
    /// `rows[row]`: the nearest `[Image #N]` of the few rows above, the text the picture came with.
    static func unnumberedImage(in rows: [String], row: Int, at column: Int) -> Int? {
        guard rows.indices.contains(row) else { return nil }
        let text = rows[row]
        guard text.matches(of: #/\[Image(?: [^\]#][^\]]*)?\]/#).contains(where: {
            (text.distance(from: text.startIndex, to: $0.range.lowerBound)..<text.distance(from: text.startIndex, to: $0.range.upperBound)).contains(column)
        }) else { return nil }
        for above in stride(from: row - 1, through: max(0, row - 6), by: -1) {
            if let last = rows[above].matches(of: #/\[Image #(\d+)\]/#).last { return Int(last.1) }
        }
        return nil
    }

    static func imageNumber(in row: String, at column: Int) -> Int? {
        let chars = Array(row)
        guard chars.indices.contains(column) else { return nil }
        let text = String(chars)
        for match in text.matches(of: #/\[Image #(\d+)\]/#) {
            let start = text.distance(from: text.startIndex, to: match.range.lowerBound)
            let end = text.distance(from: text.startIndex, to: match.range.upperBound)
            if (start..<end).contains(column) { return Int(match.1) }
        }
        return nil
    }

    /// A copy of the clipboard's image, written where it can be opened, or
    /// nil when the clipboard holds none. Claude Code writes its own only
    /// when the message is sent: until then the `[Image #N]` in the box
    /// being typed has no file behind it.
    static func savePastedImage(from pasteboard: NSPasteboard) -> URL? {
        let data = pasteboard.data(forType: .png)
            ?? pasteboard.data(forType: .tiff).flatMap {
                NSBitmapImageRep(data: $0)?.representation(using: .png, properties: [:])
            }
        guard let data else { return nil }
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("keep-coladas")
        let url = folder.appendingPathComponent(UUID().uuidString + ".png")
        do {
            try FileManager.default.createDirectory(
                at: folder, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
            // A picture may hold a password manager or a token: kept for an hour, enough to be opened, then gone.
            let cutoff = Date().addingTimeInterval(-3600)
            for old in (try? FileManager.default.contentsOfDirectory(
                at: folder, includingPropertiesForKeys: [.contentModificationDateKey])) ?? []
            {
                if let when = try? old.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate,
                    when < cutoff
                {
                    try? FileManager.default.removeItem(at: old)
                }
            }
            try data.write(to: url, options: [.atomic])
            try FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: url.path)
        } catch {
            Trace.log("link", "could not keep the pasted picture: \(error)")
            return nil
        }
        return url
    }

    /// Opens a file already found, the same way a click does.
    @discardableResult
    static func open(_ url: URL) -> Bool { hand(url) }

    /// A word under a ⌘-click the runtime saw no link in: opened only when
    /// the screen around it names a file, and silently left alone otherwise.
    @discardableResult
    static func openRecovered(
        _ word: String, from directory: String?, others: [String] = [], screen: [String], near row: Int?
    ) -> Bool {
        guard let file = recover(word, in: screen, near: row, from: directory, others: others) else { return false }
        return hand(file)
    }

    /// What the runtime found under a click, opened: an address goes to the
    /// app for it, anything else is a path looked for as above.
    ///
    /// An address the runtime read off the screen may be only the part of it
    /// on the clicked row, Claude Code having carried the rest onto the next
    /// one, so it is pieced back together from the screen first (`columns`
    /// says how wide a full row is). One the program put behind its text
    /// (OSC 8) arrives `whole` and is opened as it is.
    @discardableResult
    static func open(
        _ text: String, from directory: String?, others: [String] = [], screen: [String] = [], near row: Int? = nil,
        columns: Int = 0, whole: Bool = false
    ) -> Bool {
        let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return false }
        // A scheme of more than one letter is an address; `C:\` is not.
        if let url = URL(string: text), let scheme = url.scheme, scheme.count > 1 {
            if url.isFileURL {
                return open(url.path, from: directory, others: others)
            }
            // Only the schemes a person means by a link in a terminal: any other (smb://, vnc://, ssh://, an app's own)
            // would be handed to whatever app is registered for it, with an address the program chose and a text it
            // could make say anything.
            guard openableSchemes.contains(scheme.lowercased()) else {
                Trace.log("link", "scheme not opened: \(scheme)")
                NSSound.beep()
                return false
            }
            if !whole, let longer = webAddress(around: text, in: screen, near: row, columns: columns) {
                return hand(longer)
            }
            return hand(url)
        }
        guard let file = recover(text, in: screen, near: row, from: directory, others: others)
            ?? resolve(text, from: directory, others: others)
        else {
            Trace.log("link", "no such file: \(text)")
            return false
        }
        return hand(file)
    }

    /// The schemes that open from the terminal. `claude-cli` is Claude Code's own (its links open a conversation).
    static let openableSchemes: Set<String> = ["http", "https", "mailto", "ftp", "claude-cli"]

    // MARK: - web addresses

    /// Whether a plain click may open what the runtime found: a path, a web
    /// or mail address. A program can put any address behind its text, and a
    /// click meant to put the cursor somewhere should not start an app; that
    /// takes ⌘-click, or the right button's "Abrir link".
    ///
    /// An address is left alone when the program has the mouse: the click is
    /// the program's then, and one that takes the mouse and draws links opens
    /// them itself — Claude Code in full screen opens any link on a plain
    /// click in a terminal that calls itself ghostty, as this one does, and
    /// opening it here too opened it twice. A bare path it does not open, so
    /// that stays this app's.
    static func plainClickMayOpen(_ text: String, programHasMouse: Bool) -> Bool {
        guard let url = URL(string: text), let scheme = url.scheme?.lowercased(), scheme.count > 1
        else { return true }
        return !programHasMouse && ["http", "https", "mailto", "ftp", "file"].contains(scheme)
    }

    /// Where a web address starts inside a word. Only these: a word read off
    /// the screen as `Nota:` would otherwise pass for one.
    private static let addressStarts = ["https://", "http://", "ftp://", "mailto:", "www."]

    /// The web address a word holds, or nil when it holds none: from where
    /// the address starts to where the sentence takes over again — a full
    /// stop, a comma, a closing quote, or the bracket of a markdown link.
    static func webAddress(in word: String) -> URL? {
        let lowered = word.lowercased()
        guard let start = addressStarts.compactMap({ lowered.range(of: $0)?.lowerBound }).min()
        else { return nil }
        var text = String(word[start...])
        let trailing = CharacterSet(charactersIn: "`'\".,;:!?>]}*")
        while let last = text.unicodeScalars.last {
            if trailing.contains(last) {
                text.removeLast()
            } else if last == ")",
                text.filter({ $0 == ")" }).count > text.filter({ $0 == "(" }).count {
                text.removeLast()
            } else {
                break
            }
        }
        if text.lowercased().hasPrefix("www.") { text = "https://" + text }
        guard let url = URL(string: text), let scheme = url.scheme?.lowercased() else { return nil }
        if scheme == "mailto" { return text.count > "mailto:".count ? url : nil }
        guard let host = url.host, host.contains(".") || host == "localhost" else { return nil }
        return url
    }

    /// The web address around a word on the screen, joined across rows when
    /// the program broke it there: Claude Code fills a row to its right edge
    /// with an address too long for it and goes on, indented, on the next.
    /// A row only continues on the next one when it is full — reaches within
    /// a few columns of `columns` — so an address that merely ends a row
    /// keeps clear of the sentence below it. `row` is roughly where the
    /// pointer was; nil when no hit of the word holds an address.
    static func webAddress(
        around text: String, in lines: [String], near row: Int?, columns: Int
    ) -> URL? {
        for hit in hits(of: text, in: lines, near: row) {
            let chars = Array(lines[hit.line])
            let (low, high) = word(chars, hit.start, hit.end)
            var joined = String(chars[low..<high])
            var index = hit.line
            if chars[..<low].allSatisfy(\.isWhitespace) {
                while index > 0, hit.line - index < 3 {
                    let above = Array(lines[index - 1].trimmingTrailingWhitespace)
                    guard isFull(above, columns), !above.isEmpty else { break }
                    let (l, h) = word(above, above.count - 1, above.count)
                    joined = String(above[l..<h]) + joined
                    index -= 1
                    guard above[..<l].allSatisfy(\.isWhitespace) else { break }
                }
            }
            index = hit.line
            var ending = Array(lines[index].trimmingTrailingWhitespace)
            if high >= ending.count {
                while index < lines.count - 1, index - hit.line < 3, isFull(ending, columns) {
                    let below = Array(lines[index + 1])
                    guard let first = below.firstIndex(where: { !$0.isWhitespace }) else { break }
                    let (l, h) = word(below, first, first + 1)
                    joined += String(below[l..<h])
                    index += 1
                    ending = Array(lines[index].trimmingTrailingWhitespace)
                    guard h >= ending.count else { break }
                }
            }
            if let url = webAddress(in: joined) { return url }
        }
        return nil
    }

    /// Whether a row reaches the right edge, but for the margin a program
    /// keeps there (Claude Code keeps two columns). Not one column more: an
    /// address that merely ends a column short of that, with the sentence
    /// going on below, took the next row's first word as its own
    /// (`…#L120` + `e`, 84 columns, 14/10/2026).
    private static func isFull(_ row: [Character], _ columns: Int) -> Bool {
        columns > 0 && row.count >= columns - 2
    }

    /// Where `text` stands on the screen, the hits nearest `row` first.
    private static func hits(of text: String, in lines: [String], near row: Int?)
        -> [(line: Int, start: Int, end: Int)]
    {
        guard !text.isEmpty else { return [] }
        var hits: [(line: Int, start: Int, end: Int)] = []
        let wanted = Array(text)
        for (index, line) in lines.enumerated() {
            let chars = Array(line)
            guard chars.count >= wanted.count else { continue }
            for start in 0...(chars.count - wanted.count)
            where chars[start..<(start + wanted.count)].elementsEqual(wanted) {
                hits.append((index, start, start + wanted.count))
            }
        }
        guard let row else { return hits }
        return hits.enumerated().sorted {
            let a = abs($0.element.line - row), b = abs($1.element.line - row)
            return a != b ? a < b : $0.offset < $1.offset
        }.map(\.element)
    }

    /// A word under a click the runtime saw no link in, opened in the
    /// browser when the screen around it holds a web address.
    @discardableResult
    static func openRecoveredAddress(
        _ word: String, screen: [String], near row: Int?, columns: Int
    ) -> Bool {
        guard let url = webAddress(around: word, in: screen, near: row, columns: columns)
        else { return false }
        return hand(url)
    }
}

extension String {
    fileprivate var trimmingTrailingWhitespace: String {
        var chars = Substring(self)
        while let last = chars.last, last.isWhitespace { chars = chars.dropLast() }
        return String(chars)
    }
}
