import AppKit
import Foundation

/// What this app has been told about the terminal's appearance.
///
/// Written into a config file of Keep's own, loaded *after* the person's
/// Ghostty config, so it wins where it says anything and stands aside where
/// it does not. Their own config is never edited: it is read by the Ghostty
/// they also run, and a terminal that rewrites the file behind another
/// program's back is a terminal you cannot keep two of.
///
/// Empty by default, which is the whole design — a fresh Keep looks exactly
/// like their Ghostty, and only what they change here stops matching it. The
/// one thing a fresh Keep brings of its own is a theme for a Ghostty config
/// that names none (`KeepThemes`), worn under theirs.
struct TerminalPrefs: Codable, Equatable {
    /// A Ghostty theme name, as it appears in the themes directory.
    var theme: String?
    var fontFamily: String?
    var fontSize: Double?
    /// "light" or "dark" to hold Keep to one, whatever the system is doing;
    /// nil to follow it. Which half of a `dark:…,light:…` theme the
    /// terminal wears, and so what the chrome around it wears too.
    ///
    /// Not a config line: it is not the terminal's setting but the app's,
    /// and it reaches libghostty the way the system's own does — as the
    /// scheme the app is in.
    var appearance: String?
    /// One of `CursorEffect`'s names, drawn where the cursor jumps; nil for none, which is how Keep starts.
    var cursorEffect: String?

    /// The appearance these ask the app to be in: nil for the system's.
    var nsAppearance: NSAppearance? {
        switch appearance {
        case "light": return NSAppearance(named: .aqua)
        case "dark": return NSAppearance(named: .darkAqua)
        default: return nil
        }
    }

    static let none = TerminalPrefs()

    private static var file: URL {
        stateDirectory().appendingPathComponent("terminal.json")
    }

    static func load() -> TerminalPrefs {
        guard let data = try? Data(contentsOf: file),
              let prefs = try? JSONDecoder().decode(TerminalPrefs.self, from: data)
        else { return .none }
        return prefs
    }

    func save() {
        let file = Self.file
        try? FileManager.default.createDirectory(
            at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try? JSONEncoder().encode(self).write(to: file, options: .atomic)
    }

    /// The lines that go into Keep's own config file. Nothing for what has
    /// not been chosen: an unset field must leave the person's own setting
    /// alone, and a `theme =` with nothing after it is not "unset", it is a
    /// theme called nothing.
    var configLines: [String] {
        var lines: [String] = []
        if let theme, !theme.isEmpty { lines.append("theme = \(theme)") }
        if let fontFamily, !fontFamily.isEmpty {
            // `font-family` is a *list*, not a scalar: naming one appends a
            // fallback rather than replacing the primary, so ours landed
            // behind theirs and the terminal went on using their face. An
            // empty value resets the list, which is the documented way to
            // replace instead of add.
            lines.append("font-family = ")
            lines.append("font-family = \(fontFamily)")
        }
        if let fontSize, fontSize > 0 {
            lines.append("font-size = \(String(format: "%g", fontSize))")
        }
        return lines
    }
}

/// The themes on this machine.
///
/// Ghostty ships four hundred and sixty-odd of them and this app already
/// knows how to read one — following `theme = …` to the file that holds the
/// colours is how the picker's preview has always been coloured. So the
/// catalogue is not a list Keep maintains; it is a directory listing.
///
/// Which also decides how it fails: no Ghostty installed and no themes of
/// your own means no list, and the command that opens it says so rather than
/// offering an empty one.
enum ThemeCatalog {
    /// Where themes live, nearest first: yours beat the ones that shipped.
    static var directories: [String] {
        let home = NSHomeDirectory()
        return [
            (home as NSString).appendingPathComponent(".config/ghostty/themes"),
            (home as NSString).appendingPathComponent(
                "Library/Application Support/com.mitchellh.ghostty/themes"),
            "/Applications/Ghostty.app/Contents/Resources/ghostty/themes",
        ]
    }

    /// Every theme name, once each, in the order a list of names should be
    /// read in. Cached: this is a directory of four hundred entries and the
    /// palette asks for it on every keystroke.
    static var names: [String] {
        if let cached = cachedNames { return cached }
        var seen = Set<String>()
        var found: [String] = []
        for directory in directories {
            let entries = (try? FileManager.default.contentsOfDirectory(atPath: directory)) ?? []
            for name in entries where !name.hasPrefix(".") {
                guard seen.insert(name).inserted else { continue }
                found.append(name)
            }
        }
        // Case-insensitive, or `Zenburn` sorts above `ayu` and the list looks
        // like two lists.
        found.sort { $0.localizedCaseInsensitiveCompare($1) == .orderedAscending }
        cachedNames = found
        return found
    }

    private static var cachedNames: [String]?

    static func path(of theme: String) -> String? {
        directories
            .map { ($0 as NSString).appendingPathComponent(theme) }
            .first { FileManager.default.fileExists(atPath: $0) }
    }

    /// A theme's own colours, for showing it before it is chosen.
    ///
    /// The sixteen named slots, the background and the foreground — which is
    /// all a swatch or a sample needs, and all most theme files set. Cached
    /// per name because the list draws these as it scrolls.
    struct Colors: Equatable {
        var background: NSColor
        var foreground: NSColor
        /// Slots 0–15, the ones a theme actually names.
        var ansi: [NSColor]
    }

    static func colors(of theme: String) -> Colors? {
        if let cached = cache[theme] { return cached }
        guard let path = path(of: theme),
              let text = try? String(contentsOfFile: path, encoding: .utf8)
        else { return nil }
        var ansi = [NSColor](repeating: .clear, count: 16)
        var filled = Set<Int>()
        var background: NSColor?
        var foreground: NSColor?
        for line in text.split(separator: "\n") {
            let trimmed = line.trimmingCharacters(in: .whitespaces)
            guard !trimmed.hasPrefix("#"), let equals = trimmed.firstIndex(of: "=") else {
                continue
            }
            let key = trimmed[..<equals].trimmingCharacters(in: .whitespaces)
            let value = trimmed[trimmed.index(after: equals)...]
                .trimmingCharacters(in: .whitespaces)
                .trimmingCharacters(in: CharacterSet(charactersIn: "\"'"))
            switch key {
            case "background": background = color(from: value)
            case "foreground": foreground = color(from: value)
            case "palette":
                guard let split = value.firstIndex(of: "="),
                      let slot = Int(value[..<split].trimmingCharacters(in: .whitespaces)),
                      (0...15).contains(slot),
                      let parsed = color(from: String(value[value.index(after: split)...]))
                else { break }
                ansi[slot] = parsed
                filled.insert(slot)
            default: break
            }
        }
        guard let background, let foreground, filled.count >= 8 else { return nil }
        // A theme that named only half its slots leaves the rest as whatever
        // a terminal would have used anyway, rather than as clear.
        for slot in 0..<16 where !filled.contains(slot) {
            ansi[slot] = fallback(at: slot)
        }
        let resolved = Colors(background: background, foreground: foreground, ansi: ansi)
        cache[theme] = resolved
        return resolved
    }

    private static var cache: [String: Colors] = [:]

    private static func color(from text: String) -> NSColor? {
        let hex = text.trimmingCharacters(in: CharacterSet(charactersIn: "#")).lowercased()
        guard hex.count == 6, let value = Int(hex, radix: 16) else { return nil }
        return NSColor(
            srgbRed: CGFloat((value >> 16) & 0xff) / 255,
            green: CGFloat((value >> 8) & 0xff) / 255,
            blue: CGFloat(value & 0xff) / 255,
            alpha: 1)
    }

    private static func fallback(at slot: Int) -> NSColor {
        let xterm: [(Int, Int, Int)] = [
            (0, 0, 0), (205, 49, 49), (13, 188, 121), (229, 229, 16),
            (36, 114, 200), (188, 63, 188), (17, 168, 205), (229, 229, 229),
            (102, 102, 102), (241, 76, 76), (35, 209, 139), (245, 245, 67),
            (59, 142, 234), (214, 112, 214), (41, 184, 219), (255, 255, 255),
        ]
        let (r, g, b) = xterm[min(max(slot, 0), 15)]
        return NSColor(
            srgbRed: CGFloat(r) / 255, green: CGFloat(g) / 255, blue: CGFloat(b) / 255,
            alpha: 1)
    }
}

/// Keep's own theme, the one a fresh Keep wears: "Keep Escuro" is Ghostty's
/// own default ground and ink, and "Keep Claro" a white ground with GitHub
/// Light's palette, for Claude Code's light theme — each the half of the
/// system's appearance it is named for, as `dark:…,light:…`. The Windows app
/// has the two built in (apps/windows/src/theme.ts); here they are theme
/// files, written where the person's own themes live when they are not there,
/// and never over a file of the same name. Until 0.3.2 only kit-mac put them
/// there, and a Mac without the kit had no light half (20/10/2026).
///
/// Worn under everything else: a theme in the person's Ghostty config, or one
/// chosen here, still wins (`GhosttyApp.makeConfig`).
enum KeepThemes {
    static let pair = "dark:Keep Escuro,light:Keep Claro"

    static let files: [(name: String, text: String)] = [
        ("Keep Escuro", """
            # Keep Escuro — fundo #242626 e letra #fafafa, como a imagem de 12/11/2026; a barra
            # lateral fica em #131313 com a janela em uso e #2d2d2d fora dela, como a do Finder.
            # Com o tema dark-ansi do Claude Code: o texto secundário (palette 7) também #fafafa
            # e o fundo das mensagens da pessoa (palette 8) em #a3e635 (verde limão); o minimum-contrast
            # troca a letra para preto onde a #fafafa não se lê sobre ele (17/11/2026).
            # Metade escura do tema do Keep (terminal.json).
            background = #242626
            foreground = #fafafa
            minimum-contrast = 2
            palette = 7=#fafafa
            palette = 8=#a3e635
            palette = 15=#fafafa

            """),
        ("Keep Claro", """
            # Keep Claro — fundo branco, como o tema claro do Claude Code pressupõe, e a
            # paleta do GitHub Light, feita para ler em branco (o "amarelo" é um marrom
            # escuro de propósito). Metade clara do tema do Keep (terminal.json).
            background = #ffffff
            foreground = #1f2328
            selection-background = #b4d5ff
            selection-foreground = #1f2328
            palette = 0=#24292f
            palette = 1=#cf222e
            palette = 2=#116329
            palette = 3=#4d2d00
            palette = 4=#0969da
            palette = 5=#8250df
            palette = 6=#1b7c83
            palette = 7=#6e7781
            palette = 8=#57606a
            palette = 9=#a40e26
            palette = 10=#1a7f37
            palette = 11=#633c01
            palette = 12=#218bff
            palette = 13=#a475f9
            palette = 14=#3192aa
            palette = 15=#8c959f

            """),
    ]

    /// Where they go: the first of the theme directories, the person's own,
    /// which libghostty also reads.
    static var directory: String { ThemeCatalog.directories[0] }

    /// What Keep wrote before, word for word: a file still holding it is Keep's and takes the new text; one the person
    /// edited is theirs and is left alone.
    static let previous: [String: [String]] = [
        "Keep Escuro": [
            """
            # Keep Escuro — fundo #242626 e letra #fafafa, como a imagem de 12/11/2026; a barra
            # lateral fica em #131313 com a janela em uso e #2d2d2d fora dela, como a do Finder.
            # Com o tema dark-ansi do Claude Code: o texto secundário (palette 7) também #fafafa
            # e o fundo das mensagens da pessoa (palette 8) em #6b7d00 (amarelo limão escuro: o texto #fafafa segue legível).
            # Metade escura do tema do Keep (terminal.json).
            background = #242626
            foreground = #fafafa
            palette = 7=#fafafa
            palette = 8=#6b7d00
            palette = 15=#fafafa

            """,
            """
            # Keep Escuro — o escuro de sempre: o fundo e a letra padrão do Ghostty,
            # com a paleta dele. Metade escura do tema do Keep (terminal.json).
            background = #282c34
            foreground = #ffffff

            """,
            """
            # Keep Escuro — fundo #1d2025 (o tom que a barra lateral tinha; ela agora é
            # preta) e a letra e a paleta do Ghostty. Metade escura do tema do Keep (terminal.json).
            background = #1d2025
            foreground = #ffffff

            """,
            """
            # Keep Escuro — fundo #242626 e a letra e a paleta do Ghostty; a barra lateral
            # fica em #131313 com a janela em uso e #2d2d2d fora dela, como a do Finder.
            # Metade escura do tema do Keep (terminal.json).
            background = #242626
            foreground = #ffffff

            """,
            """
            # Keep Escuro — fundo #242626 e letra #fafafa, como a imagem de 12/11/2026; a barra
            # lateral fica em #131313 com a janela em uso e #2d2d2d fora dela, como a do Finder.
            # Com o tema dark-ansi do Claude Code: o texto secundário (palette 7) também #fafafa
            # e o fundo das mensagens da pessoa (palette 8) no tom do fundo, sem faixa.
            # Metade escura do tema do Keep (terminal.json).
            background = #242626
            foreground = #fafafa
            palette = 7=#fafafa
            palette = 8=#242626
            palette = 15=#fafafa

            """,
            """
            # Keep Escuro — fundo #242626 e letra #fafafa, como a imagem de 12/11/2026; a barra
            # lateral fica em #131313 com a janela em uso e #2d2d2d fora dela, como a do Finder.
            # Com o tema dark-ansi do Claude Code: o texto secundário (palette 7) também #fafafa
            # e o fundo das mensagens da pessoa (palette 8) em #3b4141, uma cor à parte do fundo.
            # Metade escura do tema do Keep (terminal.json).
            background = #242626
            foreground = #fafafa
            palette = 7=#fafafa
            palette = 8=#3b4141
            palette = 15=#fafafa

            """,
        ],
    ]

    /// The two files, written where missing, or where they still hold what Keep wrote before.
    static func install(into directory: String = KeepThemes.directory) {
        let fm = FileManager.default
        for (name, text) in files {
            let path = (directory as NSString).appendingPathComponent(name)
            let old = try? String(contentsOfFile: path, encoding: .utf8)
            guard !fm.fileExists(atPath: path) || (old != nil && old != text && (previous[name] ?? []).contains(old!)) else { continue }
            try? fm.createDirectory(atPath: directory, withIntermediateDirectories: true)
            try? text.write(toFile: path, atomically: true, encoding: .utf8)
        }
    }

    /// The config line that makes the pair the default, when both halves are
    /// there to be found; nil when one is not, which leaves Ghostty's own.
    static func defaultLine(in directory: String = KeepThemes.directory) -> String? {
        let fm = FileManager.default
        let found = files.allSatisfy { fm.fileExists(atPath: (directory as NSString).appendingPathComponent($0.name)) }
        return found ? "theme = \(pair)" : nil
    }
}

/// The monospaced faces installed here.
///
/// Filtered by `isFixedPitch` rather than by name: a terminal set in a
/// proportional face is not a terminal, and the list is long enough without
/// every display face on the machine in it.
enum FontCatalog {
    static var monospaced: [String] {
        if let cached = cache { return cached }
        let families = NSFontManager.shared.availableFontFamilies.filter { family in
            guard let font = NSFont(name: family, size: 12) else { return false }
            return font.isFixedPitch
        }
        let sorted = families.sorted {
            $0.localizedCaseInsensitiveCompare($1) == .orderedAscending
        }
        cache = sorted
        return sorted
    }

    private static var cache: [String]?
}
