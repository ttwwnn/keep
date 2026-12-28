import Foundation

/// What the bar under an AI conversation shows: the model and the effort it
/// is running with, and how many agents it has going.
///
/// For Claude Code, the model and the effort come from its own status line,
/// which calls `~/.local/bin/keep-statusline` with them as JSON; the script
/// saves that under the number of the tab's shell (`<dir>/<pid>.json`). The
/// agents are counted off the screen, where Claude Code lists them under the
/// prompt. For Codex, all of it is read off the screen (`CodexStatusReader`).
struct ClaudeStatus: Hashable {
    /// `claude`, `codex` or `gemini`: which program the bar speaks to.
    var program: String = "claude"
    /// The id the program goes by (`claude-opus-5-6`, `gpt-6-astra`).
    var modelID: String
    /// How it is called on screen (`Opus 5.6`, `GPT-6-Astra`).
    var modelName: String
    /// `low`, `medium`, `high`, `xhigh`, `max` (and `ultra` in Codex); nil
    /// when the program did not say (a model without an effort setting).
    var effort: String?
    /// Nil where the program does not list its agents (Codex): the bar then
    /// says nothing about them.
    var agents: Int?
    /// Whether a command can be typed into the prompt now: the turn is over
    /// and nothing — a dialog, in Codex also a draft — is in the way.
    var canType: Bool
    /// The prompt holds text being written. Claude Code can set it aside
    /// (Ctrl+S) while a command runs and gives it back after, so a draft does
    /// not keep its bar shut; Codex has no such thing.
    var hasDraft: Bool = false
    /// Codex's name for the conversation, off its status line: what finds its files (`ChatFilesReader.codexSource`).
    var thread: String? = nil
    /// The tokens Claude Code sends again with each answer (its last request: input, cache read, cache written),
    /// off its status line; nil before the first answer, and in Codex.
    var context: Int? = nil
    /// The prompt cache had run out (`prompt_cache.expires_at` gone by): the next answer writes the whole context
    /// into it again, which costs far more than reading it.
    var cacheCold: Bool = false
}

/// Where Claude Code says its turn stands: the `status` it keeps in `~/.claude/sessions/<pid>.json` (`busy`, `idle`,
/// `waiting`, `shell`), for the process the core tied to the tab (`keep ia abas`). The core believes the same file
/// the same way (`sessoes::sessao_claude`, crates/keep-ia): only while it is that process's, by when it started.
enum ClaudeSessionTurn {
    static var directory: String {
        (NSHomeDirectory() as NSString).appendingPathComponent(".claude/sessions")
    }

    /// The status of the Claude Code running as `pid`; nil without a file of its own, or with the file of an
    /// earlier process that had the same number.
    static func status(pid: UInt32) -> String? {
        guard pid > 0, let started = processStart(pid),
              let data = FileManager.default.contents(
                  atPath: (directory as NSString).appendingPathComponent("\(pid).json"))
        else { return nil }
        return status(parse: data, pid: pid, started: started)
    }

    /// What a session file says, when it is the file of process `pid`, started at `started` (seconds since 1970).
    static func status(parse data: Data, pid: UInt32, started: TimeInterval) -> String? {
        guard let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let status = json["status"] as? String, !status.isEmpty
        else { return nil }
        if let said = (json["pid"] as? NSNumber)?.uint32Value, said != pid { return nil }
        if let text = json["procStart"] as? String {
            // `Wed Dec  9 10:17:40 2026`: in UTC on macOS, in local time should a version write it so.
            let normal = text.split(whereSeparator: \.isWhitespace).joined(separator: " ")
            let read = [TimeZone(identifier: "UTC"), TimeZone.current].compactMap { zone -> TimeInterval? in
                let format = DateFormatter()
                format.locale = Locale(identifier: "en_US_POSIX")
                format.timeZone = zone
                format.dateFormat = "EEE MMM d HH:mm:ss yyyy"
                return format.date(from: normal)?.timeIntervalSince1970
            }
            guard read.isEmpty || read.contains(where: { abs($0 - started.rounded(.down)) <= 2 }) else { return nil }
        }
        return status
    }

    /// When process `pid` started (seconds since 1970); nil when there is no such process.
    static func processStart(_ pid: UInt32) -> TimeInterval? {
        var info = kinfo_proc()
        var size = MemoryLayout<kinfo_proc>.stride
        var name: [Int32] = [CTL_KERN, KERN_PROC, KERN_PROC_PID, Int32(bitPattern: pid)]
        guard sysctl(&name, 4, &info, &size, nil, 0) == 0, size > 0, info.kp_proc.p_pid == Int32(bitPattern: pid)
        else { return nil }
        let start = info.kp_proc.p_starttime
        return TimeInterval(start.tv_sec) + TimeInterval(start.tv_usec) / 1_000_000
    }
}

enum ClaudeStatusReader {
    /// Where the status line command leaves its files.
    static var directory: String {
        ProcessInfo.processInfo.environment["KEEP_STATUS_DIR"]
            ?? (NSHomeDirectory() as NSString).appendingPathComponent(".local/state/keep/claude")
    }

    /// What a status file says: the model, the effort, the context and when the prompt cache runs out (seconds
    /// since 1970).
    typealias File = (modelID: String, modelName: String, effort: String?, context: Int?, cacheExpires: Double?)

    /// What the tab whose shell is `shellPid` last reported, or nil when it
    /// has not (Claude Code not started yet, an old version, or the status
    /// line not set up).
    static func read(shellPid: UInt32) -> File? {
        guard shellPid > 0 else { return nil }
        let path = (directory as NSString).appendingPathComponent("\(shellPid).json")
        guard let data = FileManager.default.contents(atPath: path) else { return nil }
        return parse(data)
    }

    /// The folders Claude Code says it works in (its status line input: where it is now, where it was started,
    /// the ones added), for the tab whose shell is `shellPid`: a relative file name it printed is from one of them,
    /// not from where the shell last printed a prompt.
    static func workingDirectories(shellPid: UInt32) -> [String] {
        guard shellPid > 0,
            let data = FileManager.default.contents(atPath: (directory as NSString).appendingPathComponent("\(shellPid).json"))
        else { return [] }
        return workingDirectories(parse: data)
    }

    static func workingDirectories(parse data: Data) -> [String] {
        guard let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { return [] }
        let workspace = json["workspace"] as? [String: Any]
        let all = [workspace?["current_dir"], json["cwd"], workspace?["project_dir"]].compactMap { $0 as? String }
            + ((workspace?["added_dirs"] as? [String]) ?? [])
        var seen = Set<String>()
        return all.filter { $0.hasPrefix("/") && seen.insert($0).inserted }
    }

    static func parse(_ data: Data) -> File? {
        guard let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
            let model = json["model"] as? [String: Any]
        else { return nil }
        let id = (model["id"] as? String) ?? ""
        let display = (model["display_name"] as? String) ?? id
        guard !id.isEmpty || !display.isEmpty else { return nil }
        let effort = (json["effort"] as? [String: Any])?["level"] as? String
        let usage = (json["context_window"] as? [String: Any])?["current_usage"] as? [String: Any]
        let context = usage.map { u in
            ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens"]
                .reduce(0) { $0 + ((u[$1] as? NSNumber)?.intValue ?? 0) }
        }
        let expires = ((json["prompt_cache"] as? [String: Any])?["expires_at"] as? NSNumber)?.doubleValue
        return (withoutWindow(id), withoutWindow(display), effort, context.flatMap { $0 > 0 ? $0 : nil }, expires)
    }

    /// `contexto 73 mil`, with `, cache vencido` once the prompt cache has run out.
    static func contextLabel(_ tokens: Int, cold: Bool) -> String {
        let size = tokens < 1000 ? "\(tokens)" : "\(Int((Double(tokens) / 1000).rounded())) mil"
        return "contexto \(size)" + (cold ? ", cache vencido" : "")
    }

    /// What the context label says when the pointer rests on it.
    static func contextTip(cold: Bool) -> String {
        (cold ? "O cache venceu: a próxima resposta grava o contexto inteiro de novo, bem mais caro que relê-lo. " : "")
            + "Tokens que a conversa relê a cada resposta. Ela compacta sozinha perto do teto (autoCompactWindow); "
            + "/compact resume agora e /clear começa do zero."
    }

    /// `Opus 5.6 (1M context)` as `Opus 5.6`, `claude-opus-5-6[1m]` as `claude-opus-5-6`: from Opus 4.7 on the
    /// 1M window is the model's own, and the suffix changes nothing.
    static func withoutWindow(_ model: String) -> String {
        model.replacingOccurrences(of: " (1M context)", with: "").replacingOccurrences(of: "[1m]", with: "")
    }

    /// How many agents Claude Code has running, as it lists them under the
    /// prompt (`◯ general-purpose …` for each) or counts them when the list
    /// is folded (`· 2 local agents`).
    static func agents(onScreen text: String) -> Int {
        let lines = text.split(separator: "\n", omittingEmptySubsequences: false)
        guard let rule = lines.lastIndex(where: isRule) else { return 0 }
        let footer = lines[(rule + 1)...].map { $0.trimmingCharacters(in: .whitespaces) }
        let listed = footer.filter { $0.hasPrefix("◯") }.count
        var counted = 0
        for line in footer {
            guard let match = line.range(of: #"(\d+) local agents?"#, options: .regularExpression)
            else { continue }
            counted = max(counted, Int(line[match].prefix(while: \.isNumber)) ?? 0)
        }
        return max(listed, counted)
    }

    /// Whether the prompt box holds a draft: it is there (`❯`), and not empty,
    /// the dim suggestion of an empty box apart. `coloured` is asked for only
    /// when the plain screen shows text.
    static func promptHoldsDraft(onScreen text: String, coloured: () -> String?) -> Bool {
        guard !promptIsEmpty(onScreen: text) else { return false }
        return !(coloured().map(promptIsEmpty(onColouredScreen:)) ?? false)
    }

    /// Whether the prompt box holds nothing: `❯` and no text after it.
    static func promptIsEmpty(onScreen text: String) -> Bool {
        let lines = text.split(separator: "\n", omittingEmptySubsequences: false)
        guard let rule = lines.lastIndex(where: isRule),
            let opening = lines[..<rule].lastIndex(where: isRule),
            let first = lines[(opening + 1)..<rule].first(where: {
                !$0.trimmingCharacters(in: .whitespaces).isEmpty
            })
        else { return false }
        let line = first.trimmingCharacters(in: .whitespaces)
        return line == "❯" || line == ">"
    }

    /// The same, read from the coloured screen (`Daemon.colouredPreview`): the
    /// grey suggestion Claude Code puts in an empty box (`❯ Try "fix lint
    /// errors"`) reads as a draft once the colours are gone, so what is drawn
    /// dim is dropped first.
    static func promptIsEmpty(onColouredScreen vt: String) -> Bool {
        promptIsEmpty(onScreen: withoutDim(vt))
    }

    /// A snapshot's text with its escapes read past and its dim text (SGR 2)
    /// left out; the lines stay where they were.
    static func withoutDim(_ vt: String) -> String {
        var out = ""
        var dim = false
        // "\r\n" is one Character in Swift: seen whole, it is neither.
        var rest = Substring(vt.replacingOccurrences(of: "\r\n", with: "\n"))
        while let c = rest.first {
            rest = rest.dropFirst()
            guard c == "\u{1b}" else {
                if c == "\n" || (!dim && c != "\r") { out.append(c) }
                continue
            }
            switch rest.first {
            case "[":
                rest = rest.dropFirst()
                var body = ""
                var final: Character = " "
                while let d = rest.first {
                    rest = rest.dropFirst()
                    if ("\u{40}"..."\u{7e}").contains(d) { final = d; break }
                    body.append(d)
                }
                // `\e[>4m` and the like are not SGR.
                guard final == "m", !body.contains(where: { "<=>?".contains($0) }) else { continue }
                // `38:2::r:g:b` is one colour, not codes; `38;5;n` and
                // `38;2;r;g;b` carry numbers that are not codes either.
                let codes = body.split(separator: ";", omittingEmptySubsequences: false)
                var i = 0
                while i < codes.count {
                    if !codes[i].contains(":") {
                        switch Int(codes[i]) ?? 0 {
                        case 0, 22: dim = false
                        case 2: dim = true
                        case 38, 48, 58: i += (i + 1 < codes.count && codes[i + 1] == "5") ? 2 : 4
                        default: break
                        }
                    }
                    i += 1
                }
            case "]", "P", "_", "^":
                // OSC, DCS, APC, PM: up to the bell or the string terminator.
                rest = rest.dropFirst()
                while let d = rest.first {
                    rest = rest.dropFirst()
                    if d == "\u{07}" { break }
                    if d == "\u{1b}" {
                        if rest.first == "\\" { rest = rest.dropFirst() }
                        break
                    }
                }
            case "(", ")", "*", "+":
                rest = rest.dropFirst(2)
            default:
                rest = rest.dropFirst()
            }
        }
        return out
    }

    private static func isRule(_ line: Substring) -> Bool {
        line.trimmingCharacters(in: .whitespaces).hasPrefix(String(repeating: "─", count: 12))
    }

    /// The efforts `/effort` takes, lowest first.
    static let efforts = ["low", "medium", "high", "xhigh", "max"]

    /// The models offered for `/model`: what to show, what to type.
    static let models: [(name: String, id: String)] = [
        ("Fable 5.2", "claude-fable-5-2"),
        ("Opus 5.6", "claude-opus-5-6"),
        ("Sonnet 5.6", "claude-sonnet-5-6"),
        ("Haiku 5.5", "claude-haiku-5-5"),
    ]
}

/// Claude Code's own pickers, which `/model` and `/effort` open with no
/// argument. Both take "s" for this session only, so a pick in the bar is
/// this conversation's and no other's: `/model <id>` and `/effort <level>`
/// save the default for new sessions, which the sessions opened without
/// --model follow live (seen 12/10 on Claude Code 2.1.296).
enum ClaudePicker {
    static let modelTitle = "Select model"
    static let modelSessionOnly = "use this session only"
    static let effortSessionOnly = "s for this session only"

    /// The picker's item for a model id, or nil when it has none. Claude Code 2.1.354 lists Opus 5.6, Sonnet 5.6
    /// and Haiku 5.5; the 5.5 ones stay for a conversation still on them.
    static func label(forModel id: String) -> String? {
        switch id {
        case "claude-fable-5-2": return "Fable 5.2"
        case "claude-opus-5-6": return "Opus 5.6"
        case "claude-sonnet-5-6": return "Sonnet 5.6"
        case "claude-opus-5-5": return "Opus 5.5"
        case "claude-sonnet-5-5": return "Sonnet 5.5"
        case "claude-haiku-5-5": return "Haiku 5.5"
        default: return nil
        }
    }

    /// The items of `/model`'s list, in order, and which one the pointer is
    /// on: `   ❯ 4.  Sonnet 5.5 ✔           Most efficient…` is "Sonnet 5.5",
    /// pointed. The label is what comes before the first double blank.
    static func items(onScreen text: String) -> [(label: String, pointed: Bool)] {
        guard let regex = try? NSRegularExpression(pattern: #"^\s*(❯)?\s*[↑↓]?\s*\d+\.\s+(\S.*)$"#) else { return [] }
        var out: [(String, Bool)] = []
        for raw in text.split(separator: "\n") {
            let line = String(raw)
            guard let m = regex.firstMatch(in: line, range: NSRange(line.startIndex..., in: line)),
                let rest = Range(m.range(at: 2), in: line)
            else { continue }
            let label = line[rest].trimmingCharacters(in: .whitespaces)
                .components(separatedBy: "  ").first?
                .replacingOccurrences(of: "✔", with: "").trimmingCharacters(in: .whitespaces) ?? ""
            out.append((label, m.range(at: 1).location != NSNotFound))
        }
        return out
    }

    /// Arrow presses from the pointer to `label` (+ down, − up), or nil when
    /// the list does not show it or shows no pointer.
    static func steps(to label: String, onScreen text: String) -> Int? {
        let list = items(onScreen: text)
        guard let from = list.firstIndex(where: \.pointed),
            let to = list.firstIndex(where: { $0.label == label })
        else { return nil }
        return to - from
    }

    /// Arrow presses (+ right, − left) that take `/effort`'s marker (▲) to
    /// `level`, read off the levels written under the marker's rule.
    static func effortSteps(to level: String, onScreen text: String) -> Int? {
        let lines = text.split(separator: "\n", omittingEmptySubsequences: false).map { Array($0) }
        guard let markerRow = lines.firstIndex(where: { $0.contains("▲") }),
            markerRow + 1 < lines.count,
            let marker = lines[markerRow].firstIndex(of: "▲")
        else { return nil }
        let names = lines[markerRow + 1]
        var spans: [(name: String, start: Int, end: Int)] = []
        var i = 0
        while i < names.count {
            if names[i].isLetter {
                let start = i
                while i < names.count, names[i].isLetter { i += 1 }
                spans.append((String(names[start..<i]), start, i))
            } else {
                i += 1
            }
        }
        let levels = spans.filter { ClaudeStatusReader.efforts.contains($0.name) }
        guard let target = levels.firstIndex(where: { $0.name == level }),
            let current = levels.indices.min(by: {
                abs((levels[$0].start + levels[$0].end) / 2 - marker)
                    < abs((levels[$1].start + levels[$1].end) / 2 - marker)
            })
        else { return nil }
        return target - current
    }

    /// The question Claude Code asks before switching models in a
    /// conversation with a cache ("Switch model? … the full history gets
    /// re-read"), the pointer on "1. Yes, switch to …".
    static func asksToSwitch(onScreen text: String) -> Bool {
        text.contains("Switch model?")
            && text.range(of: #"❯\s*1\.\s*Yes, switch to"#, options: .regularExpression) != nil
    }
}

/// One of the models the Gemini (Antigravity CLI) offers, with the efforts it takes (`keep ia modelos --gemini`).
struct GeminiModel: Hashable {
    let id: String
    let name: String
    let efforts: [String]

    static func decode(_ data: Data) -> [GeminiModel]? {
        let answer = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
        return (answer?["modelos"] as? [[String: Any]])?.compactMap { item in
            guard let id = item["id"] as? String, let name = item["nome"] as? String else { return nil }
            return GeminiModel(id: id, name: name, efforts: item["esforcos"] as? [String] ?? [])
        }
    }

    /// What its `/model` takes. The effort in use stays when this model has it, else high: the nearest to an xhigh
    /// it does not take.
    func argument(effort: String?) -> String {
        guard let first = efforts.first else { return id }
        return id + "-" + (effort.flatMap { efforts.contains($0) ? $0 : nil } ?? (efforts.contains("high") ? "high" : first))
    }
}

/// The Gemini's model and effort, off the line at the foot of its screen (Antigravity CLI 1.6.4):
/// `? for shortcuts      accept-edits · Gemini Neon · high`.
enum GeminiStatusReader {
    private static func footer(_ text: String) -> String? {
        text.split(separator: "\n").map { $0.trimmingCharacters(in: .whitespaces) }.last { !$0.isEmpty }
    }

    /// Nil where the line names none of `models`: a dialog in the way, or a tab too narrow for it.
    static func read(onScreen text: String, models: [GeminiModel]) -> (model: GeminiModel, effort: String?)? {
        guard let line = footer(text) else { return nil }
        let parts = line.replacingOccurrences(of: #"^.*(\s{2,}|\t)"#, with: "", options: .regularExpression)
            .components(separatedBy: " · ")
        // The Orchestrator is followed by the model it plans with, not by which of the two it is.
        if parts.contains("Orchestrator"), let model = models.first(where: { $0.name.hasPrefix("Orchestrator") }) {
            return (GeminiModel(id: "orchestrator", name: "Orchestrator", efforts: model.efforts), nil)
        }
        for (at, part) in parts.enumerated() {
            guard let model = models.first(where: { $0.name == part }) else { continue }
            let effort = at + 1 < parts.count && model.efforts.contains(parts[at + 1]) ? parts[at + 1] : nil
            return (model, effort)
        }
        return nil
    }

    /// The hint is there only with the turn over, nothing typed and no picker open.
    static func canType(onScreen text: String) -> Bool { footer(text)?.hasPrefix("? for shortcuts") == true }
}

/// One of the models Codex offers, as its cache lists them
/// (`~/.codex/models_cache.json`): the slug it goes by, the name on screen,
/// the efforts it takes and the one it starts with.
struct CodexModel: Hashable {
    let slug: String
    let name: String
    let efforts: [String]
    let defaultEffort: String?
}

/// Codex's model and effort, read off its screen: the line under its prompt
/// (`GPT-6-Astra max · ~/Developer/keep`, Codex 0.162) or, with that out of
/// sight, the last `• Model changed to gpt-6-astra max` above it.
enum CodexStatusReader {
    struct Said: Hashable {
        var model: String
        var effort: String?
        /// The conversation's name, which Codex 0.173 writes after the folder: `GPT-6-Astra xhigh · ~ · Recupere a
        /// conversa`. Nil before Codex names it.
        var thread: String? = nil
    }

    static let efforts = ["low", "medium", "high", "xhigh", "max", "ultra"]
    private static let effortPattern = "minimal|low|medium|high|xhigh|max|ultra|none"
    private static let modelPattern = #"[A-Za-z][\w.:/-]*"#

    static func read(onScreen text: String) -> Said? {
        let lines = text.split(separator: "\n", omittingEmptySubsequences: false)
            .map { $0.trimmingCharacters(in: .whitespaces) }
        let prompt = lines.lastIndex(where: isPrompt)
        if let prompt {
            for line in lines[(prompt + 1)...] {
                if var said = match(line, #"^("# + modelPattern + #")(?:\s+("# + effortPattern
                    + #"))?(?:\s+fast)?\s+·\s"#) {
                    // What comes after the folder is the conversation's name; before it, the model and what is
                    // left of the context (`gpt-5.1-codex-max xhigh · 80% left · ~/proj` names none).
                    let parts = line.components(separatedBy: " · ")
                    if let folder = parts.indices.dropFirst().first(where: { parts[$0].hasPrefix("~") || parts[$0].hasPrefix("/") }),
                        folder + 1 < parts.count
                    {
                        said.thread = parts[(folder + 1)...].joined(separator: " · ")
                    }
                    return said
                }
            }
        }
        let above = prompt.map { Array(lines[..<$0]) } ?? lines
        for line in above.reversed() {
            if let said = match(line, #"^[•●◦∙*]?\s*Model changed to\s+("# + modelPattern
                + #")(?:\s+(?:with\s+)?("# + effortPattern + #")\b)?"#) { return said }
        }
        return nil
    }

    private static func match(_ line: String, _ pattern: String) -> Said? {
        guard let regex = try? NSRegularExpression(pattern: pattern, options: [.caseInsensitive]),
            let m = regex.firstMatch(in: line, range: NSRange(line.startIndex..., in: line)),
            let modelRange = Range(m.range(at: 1), in: line)
        else { return nil }
        let model = String(line[modelRange])
        // A model's name has a digit or a hyphen in it; a word does not.
        guard model.contains(where: { $0.isNumber || $0 == "-" }) else { return nil }
        let effort = Range(m.range(at: 2), in: line).map { String(line[$0]).lowercased() }
        return Said(model: model, effort: effort)
    }

    /// Codex's prompt: `›` (or `»`), and not a numbered choice of a picker.
    static func isPrompt(_ line: String) -> Bool {
        (line.hasPrefix("›") || line.hasPrefix("»"))
            && line.range(of: #"^[❯›»]\s*\d+[.)]\s+"#, options: .regularExpression) == nil
    }

    /// The hints Codex shows, dim, in an empty prompt — in the screen's text
    /// like anything typed. A hint not listed reads as a draft, which keeps
    /// the menu shut rather than typing into somebody's text.
    private static let hints: Set<String> = [
        "ask codex to do anything", "explain this codebase", "summarize recent commits",
        "implement {feature}", "find and fix a bug in @filename", "write tests for @filename",
        "improve documentation in @filename", "run /review on my current changes",
        "use /skills to list available skills",
    ]

    /// Whether Codex's prompt holds nothing: bare, or with one of its hints.
    static func promptIsEmpty(onScreen text: String) -> Bool {
        let lines = text.split(separator: "\n", omittingEmptySubsequences: false)
            .map { $0.trimmingCharacters(in: .whitespaces) }
        guard let prompt = lines.lastIndex(where: isPrompt) else { return false }
        let typed = lines[prompt].dropFirst().trimmingCharacters(in: .whitespaces)
        return typed.isEmpty || hints.contains(typed.lowercased())
    }

    /// The models Codex offers, in its order, from its cache.
    static func models(cache: String? = nil) -> [CodexModel] {
        let path = cache ?? {
            let home = ProcessInfo.processInfo.environment["CODEX_HOME"]
                ?? (NSHomeDirectory() as NSString).appendingPathComponent(".codex")
            return (home as NSString).appendingPathComponent("models_cache.json")
        }()
        guard let data = FileManager.default.contents(atPath: path),
            let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
            let list = json["models"] as? [[String: Any]]
        else { return [] }
        return list.compactMap { m -> (Int, CodexModel)? in
            guard let slug = m["slug"] as? String, (m["visibility"] as? String) == "list" else { return nil }
            let efforts = (m["supported_reasoning_levels"] as? [Any] ?? []).compactMap { level -> String? in
                (level as? [String: Any])?["effort"] as? String ?? level as? String
            }
            let model = CodexModel(
                slug: slug, name: m["display_name"] as? String ?? slug, efforts: efforts,
                defaultEffort: m["default_reasoning_level"] as? String)
            return ((m["priority"] as? Int) ?? 1000, model)
        }.sorted { $0.0 < $1.0 }.map(\.1)
    }

    /// The model a name on screen stands for: its slug or its display name.
    static func model(named name: String, in models: [CodexModel]) -> CodexModel? {
        models.first { $0.slug.lowercased() == name.lowercased() || $0.name.lowercased() == name.lowercased() }
    }
}

/// Codex's own picker, which `/model` opens: a numbered list of models, then
/// one of reasoning levels, with Max and Ultra one step further under "More
/// reasoning…". A number key chooses at once. These read where a choice is.
enum CodexPicker {
    static let modelsTitle = "Select Model and Effort"
    static let levelsTitle = "Select Reasoning Level"
    static let advancedTitle = "Advanced Reasoning"
    static let moreReasoning = "More reasoning"

    /// How a level is called in the picker.
    static func label(ofEffort effort: String) -> String {
        switch effort {
        case "xhigh": return "Extra high"
        default: return effort.prefix(1).uppercased() + effort.dropFirst()
        }
    }

    /// The number of the choice called `label` (`2. GPT-6-Astra (current)`
    /// is GPT-6-Astra's 2), or nil when no choice on the screen is called
    /// that. The name must end where the label does: `High` is not
    /// `Extra high`, and `GPT-6-Sol` is not `GPT-6.1-Sol`.
    static func number(of label: String, onScreen text: String) -> Int? {
        let wanted = label.lowercased()
        for raw in text.split(separator: "\n") {
            var line = raw.trimmingCharacters(in: .whitespaces)
            if let first = line.first, "›>❯»".contains(first) {
                line = String(line.dropFirst()).trimmingCharacters(in: .whitespaces)
            }
            guard let dot = line.firstIndex(of: "."), let n = Int(line[..<dot]) else { continue }
            let name = line[line.index(after: dot)...].trimmingCharacters(in: .whitespaces).lowercased()
            guard name.hasPrefix(wanted) else { continue }
            let rest = name.dropFirst(wanted.count)
            if rest.isEmpty || rest.first == " " || rest.first == "(" || rest.first == "…" { return n }
        }
        return nil
    }
}

/// Claude Code's question when it opens in a folder it has not been in:
/// `Quick safety check: Is this a project you created or one you trust?`,
/// with the choices `No, exit` — the one the pointer starts on — and `Yes, I
/// trust this folder`. Keep answers it for the person, who typed `claude`
/// there: the pointer down to the yes, then Enter.
enum ClaudeTrustDialog {
    enum Pointer { case onYes, onNo }

    /// The question's lines, when it is what stands at the foot of the screen: the block after the last rule (the
    /// whole screen, with no rule), ending on its footer, with its header and a handful of lines. Claude Code draws
    /// the question under a rule, just below what the shell already showed (the command that started it; in a tab
    /// that left another Claude, the `/exit` and "Resume this session"), and that stays above it, out of it: on
    /// 10/11/2026 those lines took the whole screen past 16, and the question of a conversation resumed in the same
    /// tab went unanswered. A conversation keeps its prompt box (two rules around `❯`) and its footer at the foot:
    /// the question printed inside it (a file the model read, a `cat`) is above the last rule and is not it —
    /// answering would press Enter on whatever the conversation had up.
    static func questionLines(_ text: String) -> [String]? {
        let lines = text.split(separator: "\n").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
        let rule = String(repeating: "─", count: 12)
        let start = lines.lastIndex { $0.hasPrefix(rule) }.map { $0 + 1 } ?? 0
        let block = Array(lines[start...])
        guard block.count <= 16,
            block.last?.lowercased().contains("enter to confirm") == true,
            block.contains(where: { $0.contains("Quick safety check") || $0.contains("Do you trust the files in this folder") })
        else { return nil }
        return block
    }

    static func isTheQuestion(_ text: String) -> Bool { questionLines(text) != nil }

    /// Whether the question is on the screen, and which choice the pointer
    /// (`❯`) is on — in the question's own lines. Nil when it is not the
    /// question: the words quoted in a conversation, say, have no pointer in
    /// front of them.
    static func pointer(onScreen text: String) -> Pointer? {
        guard let block = questionLines(text) else { return nil }
        guard block.contains(where: { $0.contains("Yes, I trust this folder") }),
            block.contains(where: { $0.contains("No, exit") })
        else { return nil }
        // One pointer only: another question (a permission) showing these lines in a file brings its own too, and
        // Enter would approve what it asks.
        guard block.filter({ $0.hasPrefix("❯") }).count == 1 else { return nil }
        for t in block {
            guard t.hasPrefix("❯") else { continue }
            if t.contains("Yes, I trust this folder") { return .onYes }
            if t.contains("No, exit") { return .onNo }
        }
        return nil
    }
}
