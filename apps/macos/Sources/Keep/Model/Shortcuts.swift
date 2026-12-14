import Foundation

/// A key and the modifiers held with it, as the shortcuts file spells it (docs/atalhos.md): `shift+cmd+d`.
///
/// Pure, and the same grammar the Windows app and the core read: the three run the cases in
/// packages/ui/atalhos.cases.json (here, tools/atalhos-test.sh).
struct Chord: Hashable {
    /// In the order they are written.
    enum Modifier: String, CaseIterable { case ctrl, alt, shift, cmd }

    enum Problem: String, Error {
        case noKey = "sem-tecla"
        case modifier = "modificador"
        case repeated = "repetido"
        case key = "tecla"

        /// In the palette's words.
        var said: String {
            switch self {
            case .noKey: return "has no key"
            case .modifier: return "names a modifier there is not"
            case .repeated: return "names a modifier twice"
            case .key: return "names a key there is not"
            }
        }
    }

    let modifiers: Set<Modifier>
    /// `a`, `[`, `enter`, `f5`, `plus`.
    let key: String

    init(_ modifiers: Set<Modifier>, _ key: String) {
        self.modifiers = modifiers
        self.key = key
    }

    static let named: Set<String> = Set(
        ["enter", "tab", "esc", "space", "backspace", "delete", "up", "down", "left", "right", "home", "end",
         "pageup", "pagedown", "plus"] + (1...12).map { "f\($0)" })
    static let typed: Set<String> = Set(
        "abcdefghijklmnopqrstuvwxyz0123456789".map(String.init) + ["[", "]", ";", "'", ",", ".", "/", "\\", "-", "=", "`"])
    private static let keyAliases = ["return": "enter", "escape": "esc"]
    private static let modifierAliases = ["opt": "alt", "option": "alt"]

    /// The chord a text names; nil for no key at all (`""`, the command left without one).
    static func parse(_ text: String) throws -> Chord? {
        let whole = text.trimmingCharacters(in: .whitespaces).lowercased()
        if whole.isEmpty { return nil }
        var parts = whole.split(separator: "+", omittingEmptySubsequences: false).map {
            $0.trimmingCharacters(in: .whitespaces)
        }
        // `cmd++`: the key is the plus.
        if parts.count >= 2, parts[parts.count - 1].isEmpty, parts[parts.count - 2].isEmpty {
            parts.removeLast(2)
            parts.append("plus")
        }
        let last = parts.removeLast()
        let lastAsModifier = modifierAliases[last] ?? last
        if last.isEmpty || Modifier(rawValue: lastAsModifier) != nil { throw Problem.noKey }
        var modifiers = Set<Modifier>()
        for part in parts {
            guard let modifier = Modifier(rawValue: modifierAliases[part] ?? part) else { throw Problem.modifier }
            guard modifiers.insert(modifier).inserted else { throw Problem.repeated }
        }
        let key = keyAliases[last] ?? last
        guard named.contains(key) || typed.contains(key) else { throw Problem.key }
        return Chord(modifiers, key)
    }

    /// As it is written to the file: lower case, the modifiers in `ctrl+alt+shift+cmd` order.
    var text: String {
        (Modifier.allCases.filter(modifiers.contains).map(\.rawValue) + [key]).joined(separator: "+")
    }

    /// As the Mac draws it: ⌃⌥⇧⌘, then the key.
    var caps: [String] {
        let marks: [Modifier: String] = [.ctrl: "⌃", .alt: "⌥", .shift: "⇧", .cmd: "⌘"]
        return Modifier.allCases.filter(modifiers.contains).compactMap { marks[$0] } + [Self.cap(key)]
    }

    private static func cap(_ key: String) -> String {
        switch key {
        case "enter": return "↩"
        case "tab": return "⇥"
        case "esc": return "⎋"
        case "space": return "Space"
        case "backspace": return "⌫"
        case "delete": return "⌦"
        case "up": return "↑"
        case "down": return "↓"
        case "left": return "←"
        case "right": return "→"
        case "home": return "↖"
        case "end": return "↘"
        case "pageup": return "⇞"
        case "pagedown": return "⇟"
        case "plus": return "+"
        case "-": return "−"
        default: return key.uppercased()
        }
    }

    /// Why this key cannot be a command's on the Mac, in the order docs/atalhos.md gives; nil when it can.
    var refusal: Refusal? {
        if modifiers.contains(.cmd), key == "w" || key == "z" { return .off }
        if Self.system.contains(text) { return .system }
        if Self.fixed.contains(text) { return .keep }
        if !modifiers.contains(.cmd) { return .terminal }
        return nil
    }

    enum Refusal: String {
        case off = "desligada"
        case system = "sistema"
        case keep
        case terminal

        /// In the palette's words, after the key.
        var said: String {
            switch self {
            case .off: return "is off on purpose, as ⌘W and ⌘Z are"
            case .system: return "belongs to macOS"
            case .keep: return "is one of Keep's own"
            case .terminal: return "without ⌘ is the program's in the terminal"
            }
        }
    }

    /// The macOS's own, whole (docs/atalhos.md).
    static let system: Set<String> = [
        "cmd+q", "cmd+tab", "shift+cmd+tab", "cmd+`", "shift+cmd+`", "cmd+space", "alt+cmd+space", "ctrl+cmd+space",
        "cmd+h", "alt+cmd+h", "cmd+m", "shift+cmd+q", "alt+shift+cmd+q", "ctrl+cmd+q", "alt+cmd+esc", "shift+cmd+3",
        "shift+cmd+4", "shift+cmd+5", "ctrl+shift+cmd+3", "ctrl+shift+cmd+4", "alt+cmd+d", "ctrl+cmd+f", "shift+cmd+/",
    ]

    /// Keep's, which no command takes: the picker and the palette, finding, the clipboard, ⌘K, ⌘↩ (which chooses a
    /// key in the palette), the tabs by number, the zoom's ends, the tabs and workspaces in turn, the quick terminal,
    /// and libghostty's moves between and within panes.
    static let fixed: Set<String> = Set([
        "cmd+p", "shift+cmd+p", "cmd+f", "shift+cmd+f", "cmd+c", "cmd+v", "cmd+x", "cmd+a", "shift+cmd+v", "cmd+k",
        "cmd+enter",
        "cmd+=", "ctrl+tab", "ctrl+shift+tab", "ctrl+alt+tab", "ctrl+alt+shift+tab", "ctrl+`",
        "alt+cmd+left", "alt+cmd+right", "alt+cmd+up", "alt+cmd+down",
        "ctrl+cmd+left", "ctrl+cmd+right", "ctrl+cmd+up", "ctrl+cmd+down",
        "cmd+up", "cmd+down", "cmd+home", "cmd+end", "cmd+pageup", "cmd+pagedown",
    ] + (0...9).map { "cmd+\($0)" })
}

extension Command {
    /// Its name in the shortcuts file, the same on both apps: the case's name.
    var id: String { String(describing: self) }

    init?(id: String) {
        guard let found = Command.allCases.first(where: { $0.id == id }) else { return nil }
        self = found
    }
}

/// The key each of the palette's commands answers to: its own, unless the person chose another, or none.
///
/// What is chosen comes from `atalhos.json` (docs/atalhos.md; `ShortcutsFile` reads and writes it). Pure: the
/// defaults, the reading and the writing are checked against packages/ui/atalhos.cases.json.
struct Shortcuts: Equatable {
    /// The app's own keys, as the file spells them. "" is none: closing never had one (see `swallowUnwantedKeys`).
    static let defaults: [Command: String] = [
        .toggleSidebar: "cmd+b",
        .toggleVerticalTabs: "",
        .splitRight: "cmd+d",
        .splitDown: "shift+cmd+d",
        .toggleFloat: "alt+cmd+enter",
        .minimizeFloat: "alt+cmd+m",
        .copyMode: "shift+cmd+c",
        .closePane: "",
        .newWindow: "shift+cmd+n",
        .focusBack: "alt+cmd+[",
        .focusForward: "alt+cmd+]",
        .insertPath: "ctrl+cmd+i",
        .dictation: "shift+cmd+space",
        .newTab: "cmd+t",
        .newWorkspace: "cmd+n",
        .closeTab: "",
        .reopenClosedTab: "shift+cmd+t",
        .removeWorkspace: "",
        .killWorkspace: "",
        .toggleNotifications: "",
        .chooseTheme: "",
        .chooseFont: "",
        .cursorEffect: "",
        .fontBigger: "cmd+plus",
        .fontSmaller: "cmd+-",
        .fontReset: "",
        .clearTheme: "",
    ]

    static func defaultChord(_ command: Command) -> Chord? {
        (try? Chord.parse(defaults[command] ?? "")) ?? nil
    }

    /// What the file chose, by command: a key, or nil for none.
    private(set) var chosen: [Command: Chord?] = [:]
    /// What reading the file found wrong, in words: said in the palette.
    private(set) var problems: [String] = []

    /// config.lua's keys (`keep.config.atalhos`, docs/lua.md), under the file's: what `reading` makes of them, so a key
    /// config.lua gives one command is taken from the command it was the default of.
    var lua: [Command: Chord?] = [:]

    init() {}

    func chord(for command: Command) -> Chord? {
        if let entry = chosen[command] { return entry }
        // shortcut: a command whose default the file gave away loses config.lua's key too; tell the file's own
        // choices from what it took away if that ever matters.
        if let entry = lua[command] {
            // A key the file gave another command is that one's.
            return entry.flatMap { key in chosen.values.contains { $0 == key } ? nil : key }
        }
        return Self.defaultChord(command)
    }

    /// The command that answers to a key now.
    func command(answering chord: Chord) -> Command? {
        Command.allCases.first { self.chord(for: $0) == chord }
    }

    /// What a key cannot be for a command, if anything: its own default always can.
    static func refusal(of chord: Chord, for command: Command) -> Chord.Refusal? {
        chord == defaultChord(command) ? nil : chord.refusal
    }

    /// The file's object, read. What cannot be used is left out and said; a key two commands were given goes to the
    /// first, in the palette's order, and a key the file gives one command is taken from the command it was the
    /// default of.
    static func reading(_ object: [String: Any]) -> Shortcuts {
        var read = Shortcuts()
        var taken: [Chord: Command] = [:]
        let entries = object.keys.sorted().compactMap { id -> (Command, Any)? in
            guard let command = Command(id: id), let value = object[id] else {
                read.problems.append("“\(id)” is no command of Keep's on the Mac")
                return nil
            }
            return (command, value)
        }
        for command in Command.allCases {
            guard let value = entries.first(where: { $0.0 == command })?.1 else { continue }
            let chord: Chord?
            if let flag = value as? Bool, flag == false, CFGetTypeID(value as CFTypeRef) == CFBooleanGetTypeID() {
                chord = nil
            } else if let text = value as? String {
                do {
                    chord = try Chord.parse(text)
                } catch {
                    read.problems.append("“\(command.id)”: “\(text)” \((error as? Chord.Problem)?.said ?? "does not read")")
                    continue
                }
            } else {
                read.problems.append("“\(command.id)”: the value is not a key")
                continue
            }
            if let chord {
                if let why = refusal(of: chord, for: command) {
                    read.problems.append("“\(command.id)”: \(chord.caps.joined()) \(why.said)")
                    continue
                }
                if let other = taken[chord] {
                    read.problems.append("“\(command.id)”: \(chord.caps.joined()) is “\(other.id)”'s already")
                    continue
                }
                taken[chord] = command
            }
            read.chosen[command] = .some(chord)
        }
        // A key chosen in the file is no longer the default of the command it was the default of.
        for command in Command.allCases where read.chosen[command] == nil {
            if let own = defaultChord(command), taken[own] != nil { read.chosen[command] = .some(nil) }
        }
        return read
    }

    /// The file's object with one command's key changed: the entry gone when the key is its default again. Every
    /// other entry stays as it was, the ones this app cannot use included — they are the person's to fix. A key the
    /// command may not have changes nothing.
    static func writing(_ object: [String: Any], _ command: Command, _ chord: Chord?) -> [String: Any] {
        if let chord, refusal(of: chord, for: command) != nil { return object }
        var object = object
        object[command.id] = chord == defaultChord(command) ? nil : (chord?.text ?? "")
        return object
    }
}
