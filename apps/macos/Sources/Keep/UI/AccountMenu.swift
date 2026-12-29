import AppKit
import SwiftUI

/// A small glyph that opens a menu: the chevron beside a tab's title, in the
/// strip and in the sidebar, and the usage footer's "+".
///
/// AppKit, and one of them for all three places. The strip is AppKit; in the
/// sidebar a SwiftUI menu button inside a tab's row would be a button inside
/// a button, which hands its clicks to whichever of the two SwiftUI prefers
/// (the tab's × has the same reason to sit over the row). And a view is what
/// can tell the titlebar that a press on it is not the start of a window
/// drag.
///
/// Quiet at rest, lit under the pointer and while its menu is open, and
/// hidden when whoever holds it does not want it — with its menu open it
/// stays, wherever the pointer went meanwhile. The menu is built when it
/// opens, out of what is true then: a cell of the strip shows whichever tab
/// has its place in the row, and the order of the accounts moves while the
/// menu is shut.
@MainActor
final class MenuGlyphButton: NSView {
    /// The menu, asked for at the moment it opens.
    var menuProvider: (() -> NSMenu?)?
    /// Told just before the menu comes up: whatever is being typed nearby is
    /// settled first, as a click elsewhere would.
    var onWillOpen: (() -> Void)?
    var onDidClose: (() -> Void)?
    var restingColor: NSColor = .secondaryLabelColor {
        didSet { if restingColor != oldValue { tint() } }
    }
    var litColor: NSColor = .labelColor {
        didSet { if litColor != oldValue { tint() } }
    }
    /// Whether whoever holds it wants it seen.
    var wanted = true {
        didSet { if wanted != oldValue { reveal() } }
    }
    private(set) var isOpen = false
    private var hovered = false
    private let glyph = NSImageView()
    private var symbol: String
    private var pointSize: CGFloat
    private var weight: NSFont.Weight
    /// Where it stands after the last change, so that a state asked for
    /// twice does not fade twice.
    private var showing = true

    init(symbol: String, pointSize: CGFloat = 9, weight: NSFont.Weight = .semibold) {
        self.symbol = symbol
        self.pointSize = pointSize
        self.weight = weight
        super.init(frame: NSRect(x: 0, y: 0, width: 14, height: 16))
        wantsLayer = true
        glyph.imageScaling = .scaleNone
        glyph.imageAlignment = .alignCenter
        glyph.frame = bounds
        glyph.autoresizingMask = [.width, .height]
        // The button is the element; the picture on it is not a second one.
        glyph.setAccessibilityElement(false)
        addSubview(glyph)
        setGlyph()
        setAccessibilityElement(true)
        setAccessibilityRole(.menuButton)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("not supported") }

    func setSymbol(_ symbol: String, pointSize: CGFloat, weight: NSFont.Weight) {
        guard symbol != self.symbol || pointSize != self.pointSize || weight != self.weight else { return }
        self.symbol = symbol
        self.pointSize = pointSize
        self.weight = weight
        setGlyph()
    }

    /// Whether it is there to be seen, pointed at and pressed.
    var isShowing: Bool { wanted || isOpen }

    private func setGlyph() {
        glyph.image = NSImage(systemSymbolName: symbol, accessibilityDescription: nil)?
            .withSymbolConfiguration(.init(pointSize: pointSize, weight: weight))
        tint()
    }

    private func tint() {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        glyph.contentTintColor = hovered || isOpen ? litColor : restingColor
        CATransaction.commit()
    }

    /// In and out over a sixth of a second, which is the chrome's time for a
    /// control arriving; nothing else about it moves.
    private func reveal() {
        let show = isShowing
        guard show != showing else { return }
        showing = show
        if show { isHidden = false }
        NSAnimationContext.runAnimationGroup({ context in
            context.duration = 0.15
            context.timingFunction = CAMediaTimingFunction(name: .easeOut)
            animator().alphaValue = show ? 1 : 0
        }, completionHandler: { [weak self] in
            MainActor.assumeIsolated {
                guard let self, !self.showing else { return }
                self.isHidden = true
            }
        })
    }

    // MARK: - the pointer

    /// A press here opens the menu and is nothing else — not a click on the
    /// tab under it, not the start of a drag of the window.
    override var mouseDownCanMoveWindow: Bool { false }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    override func mouseDown(with event: NSEvent) {
        guard isShowing else {
            super.mouseDown(with: event)
            return
        }
        open()
    }

    /// Put the menu up under the glyph, and wait for it to go.
    func open() {
        guard !isOpen, window != nil, let menu = menuProvider?() else { return }
        onWillOpen?()
        isOpen = true
        tint()
        reveal()
        Trace.log("ia", "menu open \(accessibilityIdentifier())")
        // Hanging from the glyph, its edge a little left of it: a pull-down.
        let origin = NSPoint(x: -4, y: isFlipped ? bounds.maxY + 3 : bounds.minY - 3)
        menu.popUp(positioning: nil, at: origin, in: self)
        isOpen = false
        Trace.log("ia", "menu closed \(accessibilityIdentifier())")
        recheckHover()
        tint()
        reveal()
        onDidClose?()
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        for area in trackingAreas { removeTrackingArea(area) }
        addTrackingArea(NSTrackingArea(
            rect: .zero,
            options: [.mouseEnteredAndExited, .activeAlways, .inVisibleRect],
            owner: self))
        recheckHover()
    }

    override func mouseEntered(with event: NSEvent) {
        guard !hovered else { return }
        hovered = true
        tint()
    }

    override func mouseExited(with event: NSEvent) {
        guard hovered else { return }
        hovered = false
        tint()
    }

    /// Where the pointer is, asked rather than remembered: a menu takes the
    /// pointer's events for as long as it is up, and a view moved under a
    /// still pointer is never told it left.
    private func recheckHover() {
        let inside = window.map {
            bounds.contains(convert($0.mouseLocationOutsideOfEventStream, from: nil))
        } ?? false
        guard inside != hovered else { return }
        hovered = inside
        tint()
    }

    // MARK: - accessibility

    override func isAccessibilityElement() -> Bool { isShowing }

    /// Opened on the next turn of the run loop, not inside the request: the
    /// menu holds the main thread for as long as it is up, and whoever asked
    /// through the accessibility tree would be kept waiting for an answer
    /// until somebody chose something.
    override func accessibilityPerformPress() -> Bool {
        openSoon()
        return true
    }

    override func accessibilityPerformShowMenu() -> Bool {
        openSoon()
        return true
    }

    private func openSoon() {
        DispatchQueue.main.async { [weak self] in self?.open() }
    }
}

/// `MenuGlyphButton` in a SwiftUI view: the sidebar's chevron, the footer's
/// "+".
struct MenuGlyph: NSViewRepresentable {
    let symbol: String
    var pointSize: CGFloat = 9
    var weight: NSFont.Weight = .semibold
    let label: String
    let identifier: String
    var help: String?
    var visible = true
    let resting: NSColor
    let lit: NSColor
    let menu: () -> NSMenu?
    var onWillOpen: (() -> Void)?

    func makeNSView(context: Context) -> MenuGlyphButton {
        MenuGlyphButton(symbol: symbol, pointSize: pointSize, weight: weight)
    }

    /// Hands things over and nothing else. This runs inside SwiftUI's update
    /// of the sidebar, and anything done to the keyboard from in here is the
    /// keyboard taken from the terminal (see `SidebarRows`).
    func updateNSView(_ view: MenuGlyphButton, context: Context) {
        view.setSymbol(symbol, pointSize: pointSize, weight: weight)
        if view.accessibilityLabel() != label { view.setAccessibilityLabel(label) }
        if view.accessibilityIdentifier() != identifier { view.setAccessibilityIdentifier(identifier) }
        if view.toolTip != help { view.toolTip = help }
        view.restingColor = resting
        view.litColor = lit
        view.wanted = visible
        view.menuProvider = menu
        view.onWillOpen = onWillOpen
    }
}

/// The menus the glyphs open.
@MainActor
enum AccountMenu {
    /// The menu's key for the Decepticon launcher, handled in `Session` like
    /// the Gemini's but without an AI account behind it.
    static let decepticonKey = "decepticon"

    /// A tab's AI and account: following the order of priority, or one
    /// account of it (`AIChoices`). The same menu in the strip and in the
    /// sidebar.
    ///
    /// Built from what the footer knows now — the order, and which accounts
    /// can take work — read once, here, rather than watched: the sidebar
    /// must not redraw whenever a reading comes in. `choose` is handed the
    /// key and what the menu called it, a turn after the menu has gone,
    /// since what it sets off may put a sheet up.
    static func make(
        tab: TabID, account: String?, running: String? = nil, command: String,
        choose: @escaping (_ key: String, _ label: String) -> Void
    ) -> NSMenu {
        let program = AIProgramKind(command: command)
        let rows = AIChoices.rows(
            lines: UsageMonitor.shared.lines, current: account, running: running, program: program)
        // What the tabs run on is asked again now, for the next time a menu
        // opens: this one is built from what is known, and does not wait.
        AITabWatcher.current?.refresh()
        let menu = NSMenu(title: "IA da aba")
        // Said here, item by item: left to AppKit, an item with a target
        // would be enabled whatever the tab is running.
        menu.autoenablesItems = false
        for row in rows {
            guard row.kind != .separator else {
                menu.addItem(.separator())
                continue
            }
            let item = NSMenuItem(title: row.title, action: nil, keyEquivalent: "")
            item.isEnabled = row.enabled
            switch row.mark {
            case .on: item.state = .on
            case .mixed: item.state = .mixed
            case .none: item.state = .off
            }
            item.toolTip = row.help
            if let key = row.key, row.enabled {
                let choice = Choice(
                    tab: tab, key: key, label: row.label, current: account, choose: choose)
                // The item holds its action: a menu item's target is weak,
                // and nothing else keeps this one.
                item.representedObject = choice
                item.target = choice
                item.action = #selector(Choice.chosen(_:))
            }
            menu.addItem(item)
        }
        // Beside the tab and never in its place: no conversation moves to the Gemini.
        menu.addItem(.separator())
        let gemini = NSMenuItem(
            title: "Abrir o Gemini em outra aba", action: #selector(Choice.chosen(_:)), keyEquivalent: "")
        let open = Choice(
            tab: tab, key: AIHelper.Service.gemini.rawValue, label: "Gemini", current: account, choose: choose)
        gemini.representedObject = open
        gemini.target = open
        gemini.isEnabled = !UsageMonitor.shared.lines.contains { $0.account.engine == .gemini && $0.desligada == true }
        gemini.toolTip = "O programa de código do Google (Antigravity CLI), na pasta desta aba. "
            + "Na primeira vez, ele pede o login da conta do Google."
        menu.addItem(gemini)
        // An outside tool, not an AI account: it opens in a tab of its own, running `decepticon`.
        let decepticon = NSMenuItem(
            title: "Abrir o Decepticon em outra aba", action: #selector(Choice.chosen(_:)), keyEquivalent: "")
        let openDecepticon = Choice(
            tab: tab, key: decepticonKey, label: "Decepticon", current: account, choose: choose)
        decepticon.representedObject = openDecepticon
        decepticon.target = openDecepticon
        decepticon.toolTip = "O agente de teste de invasão (Decepticon), na pasta desta aba. "
            + "Precisa estar instalado e com o Docker ligado."
        menu.addItem(decepticon)
        // The Keep's notifications, on or off for every tab: here because this is the menu of a tab's AI, whose
        // turns are most of what they say (also in the app menu and the palette).
        menu.addItem(.separator())
        let notify = NSMenuItem(
            title: "Notificar quando a IA terminar ou esperar você", action: #selector(Notify.toggle(_:)),
            keyEquivalent: "")
        notify.target = Notify.shared
        notify.state = Notifier.shared.isOn ? .on : .off
        notify.toolTip = "Uma notificação do sistema com o nome da aba, quando ela não está à vista: "
            + "fim do turno, pergunta à espera, comando longo que terminou. Vale para todas as abas."
        menu.addItem(notify)
        Trace.log("ia", "menu for \(tab): on \(account ?? "no AI"), running \(command.isEmpty ? "?" : command)")
        return menu
    }

    /// The notifications' switch, as a menu item's target.
    @MainActor
    final class Notify: NSObject {
        static let shared = Notify()
        @objc func toggle(_ sender: NSMenuItem) { Notifier.shared.isOn.toggle() }
    }

    /// The footer's "+": a login to another account of either service.
    /// The footer's "+": a login to another account of either AI, and, apart
    /// from them, the Jev's connection to OpenRouter — "Reconectar" once it
    /// has a key, which a new connection replaces.
    static func signIn(jevConnected: Bool, _ open: @escaping (AIHelper.Service) -> Void) -> NSMenu {
        let menu = NSMenu(title: "Entrar em outra conta")
        menu.autoenablesItems = false
        let entries: [(AIHelper.Service, String)?] = [
            (.claude, "Entrar em outra conta do Claude…"),
            (.gpt, "Entrar em outra conta do GPT…"),
            (.gemini, "Abrir o Gemini…"),
            nil,
            (.openrouter, jevConnected ? "Reconectar o Jev ao OpenRouter…" : "Conectar o Jev ao OpenRouter…"),
        ]
        for entry in entries {
            guard let (service, title) = entry else {
                menu.addItem(.separator())
                continue
            }
            let action = SignIn(service: service, open: open)
            let item = NSMenuItem(title: title, action: #selector(SignIn.chosen(_:)), keyEquivalent: "")
            item.representedObject = action
            item.target = action
            menu.addItem(item)
        }
        return menu
    }

    private final class Choice: NSObject {
        let tab: TabID
        let key: String
        let label: String
        let current: String?
        let choose: (String, String) -> Void

        init(
            tab: TabID, key: String, label: String, current: String?,
            choose: @escaping (String, String) -> Void
        ) {
            self.tab = tab
            self.key = key
            self.label = label
            self.current = current
            self.choose = choose
        }

        /// What the tab is on already is no change: nothing is asked.
        @objc func chosen(_ sender: NSMenuItem) {
            guard key != current else {
                Trace.log("ia", "\(tab) is on \(key) already")
                return
            }
            Trace.log("ia", "chose \(key) for \(tab)")
            let (choose, key, label) = (self.choose, self.key, self.label)
            DispatchQueue.main.async { choose(key, label) }
        }
    }

    private final class SignIn: NSObject {
        let service: AIHelper.Service
        let open: (AIHelper.Service) -> Void

        init(service: AIHelper.Service, open: @escaping (AIHelper.Service) -> Void) {
            self.service = service
            self.open = open
        }

        @objc func chosen(_ sender: NSMenuItem) {
            Trace.log("ia", "sign in to \(service.rawValue)")
            let (open, service) = (self.open, self.service)
            DispatchQueue.main.async { open(service) }
        }
    }
}
