import AppKit

/// The person's keys for the palette's commands (`atalhos.json`, docs/atalhos.md): read when the app starts and again
/// whenever the file changes, and written when a key is chosen in the palette (⌘↩ on a command's row).
///
/// What is in force is `current`; what reading it found wrong is said in the palette. A file that does not read
/// changes nothing: the keys stay as they were, and the palette says why.
@MainActor
final class ShortcutsFile {
    static let shared = ShortcutsFile()

    private(set) var current = Shortcuts()
    /// Why the file was not read, when it was not: the keys in force are the ones from before.
    private(set) var unreadable: String?
    /// Called after `current` or `unreadable` changes.
    var onChange: [() -> Void] = []
    /// A key press the palette is waiting for, choosing a command's key: taken before the menus, the terminal and
    /// these keys themselves. Returns whether it took it.
    var recorder: ((NSEvent) -> Bool)?

    /// `$XDG_CONFIG_HOME/keep/atalhos.json`, or `~/.config/keep/atalhos.json`: where the core keeps `hosts.json`.
    let url: URL = {
        let base = ProcessInfo.processInfo.environment["XDG_CONFIG_HOME"].flatMap { $0.isEmpty ? nil : $0 }
            .map { URL(fileURLWithPath: $0, isDirectory: true) }
            ?? FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(".config", isDirectory: true)
        return base.appendingPathComponent("keep/atalhos.json")
    }()

    /// What the file looked like when it was last read, so the two-second look reads nothing that has not changed.
    private var seen: [FileAttributeKey: AnyHashable] = [:]
    private var timer: Timer?

    private init() {}

    /// Read it, and look at it again every two seconds.
    func start() {
        guard timer == nil else { return }
        read()
        timer = Timer.scheduledTimer(withTimeInterval: 2, repeats: true) { _ in
            MainActor.assumeIsolated { ShortcutsFile.shared.readIfChanged() }
        }
    }

    private func stamp() -> [FileAttributeKey: AnyHashable] {
        let attributes = (try? FileManager.default.attributesOfItem(atPath: url.path)) ?? [:]
        var stamp: [FileAttributeKey: AnyHashable] = [:]
        for key in [FileAttributeKey.modificationDate, .size, .systemFileNumber] {
            if let value = attributes[key] as? AnyHashable { stamp[key] = value }
        }
        return stamp
    }

    private func readIfChanged() {
        guard stamp() != seen else { return }
        read()
    }

    private func read() {
        seen = stamp()
        let before = (current, unreadable)
        do {
            var next = Shortcuts.reading(try object())
            next.lua = current.lua
            current = next
            unreadable = nil
        } catch {
            unreadable = "atalhos.json was not read (\(error.localizedDescription)): the keys are the ones from before"
        }
        if current != before.0 || unreadable != before.1 {
            Trace.log("shortcuts", "read \(url.path): \(current.problems.count) problem(s), unreadable: \(unreadable ?? "no")")
            onChange.forEach { $0() }
        }
    }

    private struct NotAnObject: LocalizedError {
        var errorDescription: String? { "it is not a JSON object" }
    }

    /// The file's object; empty when there is no file, which is no choice made.
    private func object() throws -> [String: Any] {
        guard FileManager.default.fileExists(atPath: url.path) else { return [:] }
        let data = try Data(contentsOf: url)
        if data.allSatisfy({ $0 == 0x20 || $0 == 0x0A || $0 == 0x0D || $0 == 0x09 }) { return [:] }
        guard let object = try JSONSerialization.jsonObject(with: data) as? [String: Any] else { throw NotAnObject() }
        return object
    }

    /// config.lua's keys (`LuaConfigWatcher`), "" for none: under the file's. What is wrong in them the core has said
    /// already (`keep lua conferir`), in the footer.
    func adoptLua(_ keys: [String: String]) {
        let layer = Shortcuts.reading(keys).chosen
        guard layer != current.lua else { return }
        current.lua = layer
        Trace.log("shortcuts", "config.lua: \(layer.count) key(s)")
        onChange.forEach { $0() }
    }

    /// Give a command a key (nil: none, its own default: back to it), taking it from the command that had it, and
    /// write it down at once. The file is read again first, so what someone wrote into it since is kept.
    func choose(_ chord: Chord?, for command: Command) throws {
        var object = try object()
        if let chord, let other = current.command(answering: chord), other != command {
            object = Shortcuts.writing(object, other, nil)
        }
        object = Shortcuts.writing(object, command, chord)
        let data = try JSONSerialization.data(withJSONObject: object, options: [.prettyPrinted, .sortedKeys])
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try data.write(to: url, options: .atomic)
        Trace.log("shortcuts", "\(command.id) = \(chord?.text ?? "none")")
        read()
    }

    /// The command a key press asks for that the menus will not do themselves: a key chosen instead of the app's
    /// own (the menu item carries it too, but libghostty may answer a key before the menus are asked), or the key
    /// of a command that has no menu item.
    func command(for event: NSEvent, menuCommands: Set<Command>) -> Command? {
        for chord in Chord.meant(by: event) {
            guard let command = current.command(answering: chord) else { continue }
            if chord != Shortcuts.defaultChord(command) || !menuCommands.contains(command) { return command }
        }
        return nil
    }
}

extension Chord {
    /// The keys a press may mean: as typed, the key's own character with the modifiers held (⇧⌘D is `shift+cmd+d`),
    /// and, when what it types is a plus, also `cmd+plus` — ⌘+ is ⇧⌘= on most layouts.
    static func meant(by event: NSEvent) -> [Chord] {
        let flags = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        var modifiers = Set<Modifier>()
        if flags.contains(.control) { modifiers.insert(.ctrl) }
        if flags.contains(.option) { modifiers.insert(.alt) }
        if flags.contains(.shift) { modifiers.insert(.shift) }
        if flags.contains(.command) { modifiers.insert(.cmd) }
        if let name = keyNames[event.keyCode] { return [Chord(modifiers, name)] }
        var meant: [Chord] = []
        if let own = event.characters(byApplyingModifiers: [])?.lowercased(), own.count == 1 {
            if own == "+" { meant.append(Chord(modifiers, "plus")) } else if typed.contains(own) {
                meant.append(Chord(modifiers, own))
            }
        }
        if modifiers.contains(.shift), event.charactersIgnoringModifiers == "+" {
            meant.append(Chord(modifiers.subtracting([.shift]), "plus"))
        }
        return meant
    }

    /// The keys that are named rather than typed, by the Mac's key code: the same key whatever the layout.
    private static let keyNames: [UInt16: String] = [
        36: "enter", 76: "enter", 48: "tab", 53: "esc", 49: "space", 51: "backspace", 117: "delete",
        123: "left", 124: "right", 125: "down", 126: "up", 115: "home", 119: "end", 116: "pageup", 121: "pagedown",
        122: "f1", 120: "f2", 99: "f3", 118: "f4", 96: "f5", 97: "f6", 98: "f7", 100: "f8", 101: "f9", 109: "f10",
        103: "f11", 111: "f12",
    ]

    /// As a menu item carries it.
    var menuKey: (key: String, modifiers: NSEvent.ModifierFlags) {
        var flags: NSEvent.ModifierFlags = []
        if modifiers.contains(.ctrl) { flags.insert(.control) }
        if modifiers.contains(.alt) { flags.insert(.option) }
        if modifiers.contains(.shift) { flags.insert(.shift) }
        if modifiers.contains(.cmd) { flags.insert(.command) }
        let function: [String: Int] = [
            "up": NSUpArrowFunctionKey, "down": NSDownArrowFunctionKey, "left": NSLeftArrowFunctionKey,
            "right": NSRightArrowFunctionKey, "home": NSHomeFunctionKey, "end": NSEndFunctionKey,
            "pageup": NSPageUpFunctionKey, "pagedown": NSPageDownFunctionKey, "delete": NSDeleteFunctionKey,
        ]
        let key: String
        switch self.key {
        case "enter": key = "\r"
        case "tab": key = "\t"
        case "esc": key = "\u{1b}"
        case "space": key = " "
        case "backspace": key = "\u{8}"
        case "plus": key = "+"
        default:
            if let code = function[self.key] {
                key = String(Character(UnicodeScalar(UInt16(code))!))
            } else if self.key.count > 1, self.key.hasPrefix("f"), let n = Int(self.key.dropFirst()) {
                key = String(Character(UnicodeScalar(UInt16(NSF1FunctionKey + n - 1))!))
            } else {
                key = self.key
            }
        }
        return (key, flags)
    }
}
