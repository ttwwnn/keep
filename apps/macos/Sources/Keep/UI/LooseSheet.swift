import AppKit

/// A question that floats over its window rather than hanging from it (pedido de 05/12/2026: "os modais do keep deve
/// ser possível clicar e arrastar para o lado pra eu conseguir ler o que está por trás e deve ser possível eu clicar
/// no chat para ir copiando e colando lá").
///
/// The alert is the one it always was — its words, its fields, its buttons, Return on the default one and Escape on
/// the one that cancels — and its panel is shown as a child of the window instead of as its sheet. The window behind
/// takes clicks, selections and the keyboard as ever; the panel stays above it, moves with it, and a click back on
/// one of its fields finds what was typed there. It moves by its background, as an alert of its own does, and by the
/// grip at its top; let go with any of it off the screen, it comes back in (`SheetPlacement.clamp`). Where it was
/// left is kept for the window while the window lasts, and the next question there opens in the same place.
///
/// One at a time per window, as sheets were: a second one waits for the first to be answered (`begin`), and the asks
/// that dropped a second while a sheet was up drop it still (`busy`). A window closed with one up answers it as
/// Escape would, so a password typed there is let go of and a clipboard request is refused.
@MainActor
final class LooseSheet: NSObject {
    private static var shown: [LooseSheet] = []
    private static var waiting: [LooseSheet] = []
    /// Where the last one was left on each window, while the window lasts.
    private static let spots = NSMapTable<NSWindow, NSValue>.weakToStrongObjects()

    private let alert: NSAlert
    private weak var parent: NSWindow?
    private let first: NSResponder?
    private let then: ((NSApplication.ModalResponse) -> Void)?
    private var finished = false
    /// Waiting for the button to come up before bringing it back on screen.
    private var settling = false
    /// Being brought back: the moves of the animation are not a person's.
    private var returning = false

    private init(
        alert: NSAlert, parent: NSWindow, first: NSResponder?, then: ((NSApplication.ModalResponse) -> Void)?
    ) {
        self.alert = alert
        self.parent = parent
        self.first = first
        self.then = then
    }

    /// Show `alert` over `window`, the keyboard on `first` (or on the alert's own choice), and hand `then` the button
    /// that answered it, as `beginSheetModal` did. With one already up on the window, it waits its turn.
    static func begin(
        _ alert: NSAlert, on window: NSWindow, first: NSResponder? = nil,
        then: ((NSApplication.ModalResponse) -> Void)? = nil
    ) {
        let sheet = LooseSheet(alert: alert, parent: window, first: first, then: then)
        guard !isOpen(on: window) else {
            waiting.append(sheet)
            return
        }
        sheet.show()
    }

    /// Whether a question is up over `window`.
    static func isOpen(on window: NSWindow?) -> Bool {
        guard let window else { return false }
        return shown.contains { $0.parent === window }
    }

    /// For the asks that drop a second question while one is up: true, with a beep, when one is. The one up keeps
    /// where it is and does not take the keyboard: the person may be typing elsewhere.
    static func busy(on window: NSWindow) -> Bool {
        guard isOpen(on: window) else { return false }
        NSSound.beep()
        return true
    }

    /// F6: from a window with a question up, the keyboard to the question — to the field it was in — and from the
    /// question back to the window, to the terminal it left. Tab goes round inside the question, and in the terminal
    /// Tab is the shell's. False when there is no question to go to, and the key is the terminal's.
    static func switchKeyboard(from window: NSWindow?) -> Bool {
        if let sheet = shown.first(where: { $0.alert.window === window }), let parent = sheet.parent {
            parent.makeKeyAndOrderFront(nil)
            return true
        }
        guard let sheet = shown.last(where: { $0.parent === window }) else { return false }
        sheet.alert.window.makeKeyAndOrderFront(nil)
        return true
    }

    /// End `alert` with `code`, as a button of its own does: loose, by this; a sheet or a modal alert, as AppKit ends
    /// those.
    static func end(_ alert: NSAlert, _ code: NSApplication.ModalResponse) {
        if let sheet = shown.first(where: { $0.alert === alert }) {
            sheet.finish(code)
        } else if let turn = waiting.firstIndex(where: { $0.alert === alert }) {
            // Never shown: it leaves the line, answered as asked.
            waiting.remove(at: turn).then?(code)
        } else if let parent = alert.window.sheetParent {
            parent.endSheet(alert.window, returnCode: code)
        } else {
            NSApp.stopModal(withCode: code)
        }
    }

    private func show() {
        guard let parent else { return finish(.abort) }
        Self.shown.append(self)
        alert.layout()
        let panel = alert.window
        // The alert's own buttons end a modal session or a sheet, and this is neither. One whose target is somebody
        // else (the e-mail form's Guardar, which checks the form first) is left to it.
        for button in alert.buttons where (button.target as AnyObject?) === alert {
            button.target = self
            button.action = #selector(pressed(_:))
        }
        panel.isReleasedWhenClosed = false
        panel.hidesOnDeactivate = false
        if let content = panel.contentView, !content.subviews.contains(where: { $0 is SheetGrip }) {
            content.addSubview(SheetGrip())
        }
        panel.setFrame(placed(panel.frame.size, over: parent), display: false)
        parent.addChildWindow(panel, ordered: .above)
        panel.makeKeyAndOrderFront(nil)
        if let first { panel.makeFirstResponder(first) }
        let center = NotificationCenter.default
        center.addObserver(self, selector: #selector(moved), name: NSWindow.didMoveNotification, object: panel)
        center.addObserver(self, selector: #selector(parentClosing), name: NSWindow.willCloseNotification, object: parent)
        Trace.log("sheet", "loose “\(alert.messageText)” at \(Self.describe(panel.frame))")
    }

    /// Where it opens: where the last one on this window was left, or where a sheet would hang — across the middle,
    /// at the foot of the title bar — inside the screen.
    private func placed(_ size: CGSize, over parent: NSWindow) -> CGRect {
        let window = parent.frame
        let spot = Self.spots.object(forKey: parent).map { SheetPlacement.Spot(middle: $0.pointValue.x, top: $0.pointValue.y) }
            ?? SheetPlacement.Spot(middle: window.width / 2, top: window.height - parent.contentLayoutRect.maxY)
        let frame = spot.frame(size, over: window)
        guard let screen = parent.screen ?? NSScreen.main else { return frame }
        return SheetPlacement.clamp(frame, within: screen.visibleFrame)
    }

    @objc private func pressed(_ sender: NSButton) {
        guard let index = alert.buttons.firstIndex(of: sender) else { return }
        finish(NSApplication.ModalResponse(rawValue: NSApplication.ModalResponse.alertFirstButtonReturn.rawValue + index))
    }

    /// Moved — by a drag, or with its window: the place is kept, and once the button is up, it is brought back
    /// inside the screen if any of it was left out.
    @objc private func moved() {
        let panel = alert.window
        guard !finished, let parent else { return }
        let spot = SheetPlacement.Spot(of: panel.frame, over: parent.frame)
        Self.spots.setObject(NSValue(point: NSPoint(x: spot.middle, y: spot.top)), forKey: parent)
        guard !settling, !returning else { return }
        settling = true
        settle()
    }

    private func settle() {
        // The window server moves a window for as long as the button is down, and a frame set meanwhile is fought.
        guard NSEvent.pressedMouseButtons & 1 == 0 else {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.05) { [weak self] in self?.settle() }
            return
        }
        settling = false
        let panel = alert.window
        guard !finished, let screen = panel.screen ?? parent?.screen ?? NSScreen.main else { return }
        let inside = SheetPlacement.clamp(panel.frame, within: screen.visibleFrame)
        Trace.log("sheet", "let go at \(Self.describe(panel.frame))\(inside == panel.frame ? "" : ", back to \(Self.describe(inside))")")
        guard inside != panel.frame else { return }
        // Synchronous: the animation has run when it returns.
        returning = true
        panel.setFrame(inside, display: true, animate: true)
        returning = false
    }

    @objc private func parentClosing() {
        let closing = parent
        let dropped = Self.waiting.filter { $0.parent === closing }
        Self.waiting.removeAll { $0.parent === closing }
        finish(.abort)
        for sheet in dropped { sheet.then?(.abort) }
    }

    private func finish(_ code: NSApplication.ModalResponse) {
        guard !finished else { return }
        finished = true
        NotificationCenter.default.removeObserver(self)
        Self.shown.removeAll { $0 === self }
        let panel = alert.window
        let hadKeyboard = panel.isKeyWindow
        parent?.removeChildWindow(panel)
        panel.orderOut(nil)
        // The keyboard back to the window the question was over, as when a sheet ends.
        if hadKeyboard { parent?.makeKey() }
        Trace.log("sheet", "answered “\(alert.messageText)” \(code.rawValue)")
        then?(code)
        // The next one waiting, unless the answer has just put another up.
        guard let parent, !Self.isOpen(on: parent),
              let next = Self.waiting.firstIndex(where: { $0.parent === parent })
        else { return }
        Self.waiting.remove(at: next).show()
    }

    private static func describe(_ frame: CGRect) -> String {
        "\(Int(frame.minX)),\(Int(frame.minY)) \(Int(frame.width))x\(Int(frame.height))"
    }
}

/// The grip at the top of a loose question: says it can be taken and moved. The drag is the window's own — the
/// background of an alert moves it — so the grip only has to be seen, and to show the hand.
private final class SheetGrip: NSView {
    private static let size = CGSize(width: 36, height: 5)

    init() {
        super.init(frame: CGRect(x: 0, y: 0, width: 64, height: 16))
        autoresizingMask = [.minXMargin, .maxXMargin, .minYMargin]
        setAccessibilityElement(false)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("not supported") }

    override func viewDidMoveToSuperview() {
        super.viewDidMoveToSuperview()
        guard let room = superview?.bounds else { return }
        setFrameOrigin(CGPoint(x: (room.width - frame.width) / 2, y: room.maxY - frame.height - 2))
    }

    override func draw(_ dirtyRect: NSRect) {
        let bar = CGRect(
            x: (bounds.width - Self.size.width) / 2, y: (bounds.height - Self.size.height) / 2,
            width: Self.size.width, height: Self.size.height)
        NSColor.tertiaryLabelColor.setFill()
        NSBezierPath(roundedRect: bar, xRadius: bar.height / 2, yRadius: bar.height / 2).fill()
    }

    override func resetCursorRects() {
        addCursorRect(bounds, cursor: .openHand)
    }
}
