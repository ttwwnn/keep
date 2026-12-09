import Foundation

/// The rules around Codex's input box. Claude Code draws a rule (`─`, colour 7 of the palette in its `dark-ansi`
/// theme) on the row above its input box and on the row below it; Codex draws none, and fills the box with a grey
/// of its own instead (which the client takes off on the way to the surface: crates/keep-proto/src/ground.rs). Codex
/// leaves a blank row above its prompt and one below, inside the box: Keep draws Claude's rules there, over the
/// terminal (`TerminalSurfaceView.updateCodexRules`), never in the stream — Codex is sent nothing and covers no text
/// with them. Same reading on Windows (apps/windows/src/codexRules.ts); tools/codex-rules-test checks this one.
enum CodexRules {
    /// The most rows Codex keeps under its box: the status line (up to three rows when it wraps) and the hints.
    static let footerRows = 4

    /// Where the rules go on a screen of `height` rows with the cursor on row `cursor`, whose rows `row` reads (as the
    /// screen shows them, top to bottom from 0): the blank row above Codex's prompt (`›`, not a numbered choice) and the
    /// blank row below its last line, when the box holds the cursor and is at the foot of the screen with only Codex's
    /// footer under it. Nil otherwise: no box, a message of the person's up in the conversation (it starts with `›`
    /// too, but has the conversation under it, or the shell's prompt and the cursor once Codex is gone), a picker, a
    /// shell. Read from the cursor's row, each row once: a shell or Claude Code costs one.
    static func rows(height: Int, cursor: Int?, row: (Int) -> String) -> (above: Int, below: Int)? {
        var read: [Int: String] = [:]
        func text(_ i: Int) -> String {
            if let line = read[i] { return line }
            let line = row(i)
            read[i] = line
            return line
        }
        func blank(_ i: Int) -> Bool { text(i).allSatisfy { $0 == " " || $0 == "\u{a0}" } }
        func prompt(_ i: Int) -> Bool {
            text(i).hasPrefix("›") && text(i).range(of: #"^›\s*\d+[.)]\s+"#, options: .regularExpression) == nil
        }
        // A draft longer than a row goes on, indented two cells.
        func draft(_ i: Int) -> Bool { text(i).hasPrefix("  ") && !blank(i) }
        // The person types in the box: the cursor is on its prompt or on a draft's next rows.
        guard let cursor, cursor >= 0, cursor < height else { return nil }
        var top = cursor
        while !prompt(top) {
            guard top > 0, draft(top) else { return nil }
            top -= 1
        }
        guard top > 0, blank(top - 1) else { return nil }
        var last = cursor
        while last + 1 < height, draft(last + 1) { last += 1 }
        let below = last + 1
        guard below < height, blank(below) else { return nil }
        let under = (below + 1)..<height
        guard under.count <= footerRows + 1, under.contains(where: { !blank($0) }) else { return nil }
        return (top - 1, below)
    }

    /// Whether two looks in a row, `last` and then `found`, found the same: the box in the same place, or no box. What
    /// is drawn changes only then. A look taken while Codex is in the middle of redrawing (its footer for a moment right
    /// under the prompt, taken for a draft) neither moves the rules nor takes them away: they stay, and the rows are
    /// looked at again.
    static func agreed(_ found: (above: Int, below: Int)?, _ last: (above: Int, below: Int)?) -> Bool {
        switch (found, last) {
        case (nil, nil): true
        case let (found?, last?): found == last
        default: false
        }
    }
}
