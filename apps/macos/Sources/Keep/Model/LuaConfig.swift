import Foundation

/// The person's `config.lua` as the core read it (`keep lua conferir --json`, docs/lua.md): what the app takes from it
/// — the theme, the font, the shortcuts —, what is wrong in it, whether it has work for `keep lua rodar`, and the files
/// to look at to know it must be read again.
///
/// Foundation only, so a test can be built out of this file alone (tools/lua-config-test.sh).
struct LuaReading: Equatable {
    /// The file the core read: `KEEP_CONFIG`, or `config.lua` in `~/.config/keep`.
    var file: String
    var exists: Bool
    /// Whether the file ran to its end. When it did not, nothing of it is taken: the app keeps what it had, and so
    /// does `keep lua rodar`.
    var ran: Bool
    /// The theme as Ghostty names it: one name, or `dark:…,light:…`.
    var theme: String?
    var fontFamily: String?
    var fontSize: Double?
    /// Each command's key, by the command's name in docs/atalhos.md; "" for no key.
    var shortcuts: [String: String]
    /// A layout or a function for an event: something for `keep lua rodar` to do.
    var automates: Bool
    /// The modules it asked `require` for, found or not.
    var modules: [String]
    var problems: [String]

    /// The answer of `keep lua conferir --json`; nil for anything else.
    static func parse(_ data: Data) -> LuaReading? {
        guard let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let file = object["arquivo"] as? String,
              let exists = object["existe"] as? Bool
        else { return nil }
        let config = object["config"] as? [String: Any]
        var reading = LuaReading(
            file: file, exists: exists, ran: config != nil, theme: nil, fontFamily: nil, fontSize: nil,
            shortcuts: [:], automates: false,
            modules: object["modulos"] as? [String] ?? [],
            problems: object["problemas"] as? [String] ?? [])
        if let name = config?["tema"] as? String {
            reading.theme = name
        } else if let pair = config?["tema"] as? [String: Any],
                  let dark = pair["escuro"] as? String, let light = pair["claro"] as? String {
            reading.theme = "dark:\(dark),light:\(light)"
        }
        if let font = config?["fonte"] as? [String: Any] {
            reading.fontFamily = font["familia"] as? String
            reading.fontSize = (font["tamanho"] as? NSNumber)?.doubleValue
        }
        reading.shortcuts = config?["atalhos"] as? [String: String] ?? [:]
        let layouts = (object["layouts"] as? [Any])?.count ?? 0
        let events = (object["eventos"] as? [String: Any])?.count ?? 0
        reading.automates = layouts + events > 0
        return reading
    }

    /// The theme names a theme setting needs, to be looked for on this Mac: the one, or both halves of a pair.
    static func themeNames(_ theme: String) -> [String] {
        guard theme.hasPrefix("dark:"), let comma = theme.range(of: ",light:") else { return [theme] }
        let dark = String(theme[theme.index(theme.startIndex, offsetBy: 5)..<comma.lowerBound])
        let light = String(theme[comma.upperBound...])
        return [dark, light]
    }

    /// The one line the sidebar shows of what is wrong: the first thing, with the file it is in, and how many more. Nil
    /// when nothing is.
    static func line(_ problems: [String], file: String) -> String? {
        guard let first = problems.first else { return nil }
        let said = named(first, file: file)
        return problems.count == 1 ? said : "\(said) (e mais \(problems.count - 1))"
    }

    /// A problem with the file it is in: a Lua error names it already (`config.lua:3: …`), an entry of `keep.config`
    /// does not, and the runner's clock names it by its whole path, of which the name is enough.
    static func named(_ problem: String, file: String) -> String {
        let name = (file as NSString).lastPathComponent
        if problem.hasPrefix(file + ":") { return name + problem.dropFirst(file.count) }
        let first = problem.prefix { $0 != ":" && $0 != " " }
        return first.hasSuffix(".lua") ? problem : "\(name): \(problem)"
    }

    /// What `keep lua rodar` says of the file on its error output, one problem a line, after its name; nil for any
    /// other line — what the file's own `print` writes goes there too.
    static func runnerProblem(_ line: String) -> String? {
        let mark = "keep lua rodar: "
        guard line.hasPrefix(mark) else { return nil }
        let problem = line.dropFirst(mark.count).trimmingCharacters(in: .whitespaces)
        return problem.isEmpty ? nil : problem
    }
}

/// The terminal's appearance as `config.lua` sets it: what the app's own choices (`TerminalPrefs`) have of it.
struct TerminalLook: Codable, Equatable {
    var theme: String?
    var fontFamily: String?
    var fontSize: Double?

    /// The look the app takes, and what of it is now the file's (kept by the app for the next reading). A field the file
    /// names is the file's. One it named the last time and names no more goes back to unset — the person's own Ghostty —,
    /// unless the palette changed it since: then it stays the palette's. One the file names wrong (`kept`: a theme or a
    /// font this Mac does not have) stays as it is, and so does what the file had given it.
    static func merge(current: TerminalLook, applied: TerminalLook, file: TerminalLook,
                      kept: Set<PartialKeyPath<TerminalLook>> = []) -> (next: TerminalLook, applied: TerminalLook) {
        var next = current
        var now = applied
        func field<T: Equatable>(_ path: WritableKeyPath<TerminalLook, T?>) {
            guard !kept.contains(path) else { return }
            if let value = file[keyPath: path] {
                next[keyPath: path] = value
                now[keyPath: path] = value
            } else if let before = applied[keyPath: path] {
                if current[keyPath: path] == before { next[keyPath: path] = nil }
                now[keyPath: path] = nil
            }
        }
        field(\.theme)
        field(\.fontFamily)
        field(\.fontSize)
        return (next, now)
    }
}

/// The files that make the config, each as a mark — its size, when it changed and which file it is —, nil for one not
/// there: other marks are a file saved, made or removed, and the file is read again.
enum LuaFiles {
    static func marks(_ paths: [String]) -> [String?] {
        paths.map { path in
            guard let attributes = try? FileManager.default.attributesOfItem(atPath: path) else { return nil }
            let size = (attributes[.size] as? NSNumber)?.int64Value ?? -1
            let changed = (attributes[.modificationDate] as? Date)?.timeIntervalSince1970 ?? 0
            let inode = (attributes[.systemFileNumber] as? NSNumber)?.int64Value ?? 0
            return "\(size)|\(changed)|\(inode)"
        }
    }
}

/// How long to wait before `keep lua rodar` is started again after it stopped on a problem — its clock, a lock it
/// could not take —: longer each time it stops, and back to the shortest once one has run a minute.
struct RunnerBackoff: Equatable {
    static let delays: [TimeInterval] = [1, 2, 5, 10, 30, 60]
    /// Running this long, a runner that stops is a new streak.
    static let settled: TimeInterval = 60

    private(set) var stops = 0

    /// The wait before the next start, for a runner that stopped after running `ran` seconds.
    mutating func stopped(after ran: TimeInterval) -> TimeInterval {
        if ran >= Self.settled { stops = 0 }
        let delay = Self.delays[min(stops, Self.delays.count - 1)]
        stops += 1
        return delay
    }
}
