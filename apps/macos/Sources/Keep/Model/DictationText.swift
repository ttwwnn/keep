import Foundation

/// What voice dictation (`Dictation`) has typed into a tab, and what each new hearing changes there (pedido de
/// 14/12/2026).
///
/// The recognizer keeps guessing at the utterance being heard, each guess the whole utterance so far; a guess it
/// calls final will not change again. Only what the last guess typed is ever erased, and only as far as it differs
/// from the new one: what the person had written before, and every finished utterance, stay. Never a line break:
/// the person reads the text and presses Return.
///
/// Pure: tools/dictation-test.sh runs it.
struct DictationText {
    /// Delete `erase` characters before the cursor, then type `type`.
    struct Edit: Equatable {
        var erase: Int
        var type: String
    }

    /// Off after this long without hearing anything.
    static let silenceLimit: TimeInterval = 60

    /// Typed for the utterance being heard; it may still change.
    private(set) var partial = ""
    /// An utterance was finished, so the next one starts after a space.
    private var spaceBefore = false
    /// When something was last heard (or dictation began).
    private var lastHeard: TimeInterval
    /// What this recognition task heard up to the last utterance it finished. A task may go on guessing at the whole
    /// of what it heard, or start each utterance afresh; a guess that repeats this much is only the rest.
    private var settledInTask = ""

    init(at now: TimeInterval) {
        lastHeard = now
    }

    /// A recognition task begins: what it guesses owes nothing to the one before.
    mutating func newTask() {
        settledInTask = ""
    }

    /// The recognizer's latest guess at the utterance being heard.
    mutating func hear(_ text: String, final: Bool, at now: TimeInterval) -> Edit {
        lastHeard = now
        let whole = text
        let text = !settledInTask.isEmpty && text.hasPrefix(settledInTask) ? String(text.dropFirst(settledInTask.count)) : text
        // Typed, never run: a line break or a tab said aloud is a space.
        var next = String(text.precomposedStringWithCanonicalMapping.map { $0.isNewline || $0 == "\t" ? " " : $0 })
            .filter { !$0.unicodeScalars.contains { CharacterSet.controlCharacters.contains($0) } }
        if spaceBefore, !next.isEmpty, next.first != " " { next = " " + next }
        let common = zip(partial, next).prefix { $0 == $1 }.count
        let edit = Edit(erase: partial.count - common, type: String(next.dropFirst(common)))
        if final {
            settledInTask = whole
            if !next.trimmingCharacters(in: .whitespaces).isEmpty { spaceBefore = true }
            partial = ""
        } else {
            partial = next
        }
        return edit
    }

    /// Whether it has heard nothing for the whole limit.
    func silent(at now: TimeInterval) -> Bool {
        now - lastHeard >= Self.silenceLimit
    }
}
