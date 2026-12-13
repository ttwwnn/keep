import AppKit
import GhosttyKit

/// Native unified chrome with a ClearMic-style flat leading panel.
///
/// The tracking separator keeps the toolbar boundary aligned with the split
/// while the custom, content-owned sidebar resizes or collapses. The tab
/// strip is NOT a toolbar item — toolbar sizing pushed a flexible custom view
/// into the overflow menu — it is plain content, constrained into the chrome
/// row by the window controller. No private view hierarchy is hunted, moved,
/// or constrained anywhere in this file: the ~230 lines that relocated
/// AppKit's NSTabBar died with native tabbing.
final class KeepWindow: NSWindow, NSToolbarDelegate {
    private static let toolbarIdentifier = NSToolbar.Identifier("keep-main-toolbar")
    private static let toggleSidebarAccessoryIdentifier = NSUserInterfaceItemIdentifier(
        "keep-toggle-sidebar"
    )

    /// The sidebar toggle is chrome, but what it toggles is model state —
    /// the active tab's sidebar. The controller wires this to an intent.
    var onToggleSidebar: (() -> Void)?

    private weak var chromeBackdropView: NSView?
    /// Kept so the toggle can be re-tinted when the terminal's colours move
    /// under it, the same as everything else in this row.
    private weak var sidebarToggleHost: CenteringHost?
    private var sidebarToggleZoomObserver: NSObjectProtocol?
    private weak var sidebarBackdropView: FloatingPanelBackdrop?
    /// The files panel at the right, a step behind the terminal as the sidebar is: painted as it is.
    weak var filesBackdropView: FloatingPanelBackdrop?
    private var terminalBackgroundObserver: NSObjectProtocol?

    // The last appearance actually applied, so becomeMain and repeated
    // notifications reapply nothing. Reapplying invalidates the shadow and
    // pokes the WindowServer — visible against a transparent, blurred window.
    private var appliedAppearance: (color: NSColor?, opacity: Double, blur: Int16)?
    /// How many overlays are asking the window to stop being see-through.
    ///
    /// Counted rather than flagged: two of them could be up at once, and the
    /// first one to close must not hand the transparency back while the
    /// second is still relying on it.
    private var opaqueHolds = 0

    /// Stop being see-through while something floats over the window.
    ///
    /// A material blurs what is behind it *within* the window, and where the
    /// window is see-through what is behind it is the desktop — which is how
    /// the picker's card came to be wearing a wallpaper. For as long as the
    /// overlay is up the window is opaque, so the blur has nothing in it but
    /// terminal. The cost is the five per cent of desktop the terminal shows
    /// through itself, gone for the length of a keystroke.
    ///
    /// It does not help Liquid Glass, which was the reason this was written:
    /// `NSGlassEffectView` samples what the window server has *behind* the
    /// window, and an opaque window does not change what is behind it.
    func holdOpaque(_ hold: Bool) {
        let before = opaqueHolds
        opaqueHolds = max(0, opaqueHolds + (hold ? 1 : -1))
        guard (before == 0) != (opaqueHolds == 0) else { return }
        // The appearance is applied only when it changes, and from its own
        // point of view nothing has: the change is in what we are allowed to
        // do with it.
        appliedAppearance = nil
        applyTerminalAppearance()
    }

    deinit {
        if let terminalBackgroundObserver {
            NotificationCenter.default.removeObserver(terminalBackgroundObserver)
        }
    }

    override func becomeKey() {
        super.becomeKey()
        // The sidebar darkens while the window is in use, as the Finder's does.
        appliedAppearance = nil
        applyTerminalAppearance()
        Trace.log("focus", "becomeKey responder=\(Trace.describe(firstResponder))")
        (firstResponder as? TerminalSurfaceView)?.noteFocus()
    }

    override func resignKey() {
        super.resignKey()
        appliedAppearance = nil
        applyTerminalAppearance()
        Trace.log("focus", "resignKey")
        // The responder does not change when a window stops being key, so
        // nothing else would tell the terminal it no longer has the keyboard.
        (firstResponder as? TerminalSurfaceView)?.noteFocus()
    }

    override func makeFirstResponder(_ responder: NSResponder?) -> Bool {
        let ok = super.makeFirstResponder(responder)
        Trace.log("responder", "→ \(Trace.describe(responder)) ok=\(ok)")
        return ok
    }

    func installUnifiedToolbar(chromeBackdrop: NSView, sidebarBackdrop: FloatingPanelBackdrop) {
        chromeBackdropView = chromeBackdrop
        sidebarBackdropView = sidebarBackdrop

        let toolbar = NSToolbar(identifier: Self.toolbarIdentifier)
        toolbar.delegate = self
        toolbar.displayMode = .iconOnly
        toolbar.allowsUserCustomization = false
        toolbar.autosavesConfiguration = false

        toolbarStyle = .unified
        titleVisibility = .hidden
        titlebarAppearsTransparent = true
        titlebarSeparatorStyle = .none
        self.toolbar = toolbar
        installSidebarToggleAccessory()

        applyTerminalAppearance()
        terminalBackgroundObserver = NotificationCenter.default.addObserver(
            forName: GhosttyApp.backgroundDidChange,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            self?.applyTerminalAppearance()
        }
    }

    /// The screens changed: the toggle's reach follows the widest sidebar now possible.
    func screensChanged() {
        sidebarToggleHost?.invalidateIntrinsicContentSize()
    }

    /// The sidebar's trailing edge moved; the toggle rides it.
    func trackSidebarEdge(_ edge: CGFloat) {
        sidebarToggleHost?.followSidebar(to: edge)
    }

    /// The flat split item deliberately does not have AppKit's `.sidebar`
    /// behavior, so `NSSplitViewController.toggleSidebar` would be a no-op.
    @objc func toggleSidebar(_ sender: Any?) {
        onToggleSidebar?()
    }

    private func applyTerminalAppearance() {
        let ghostty = GhosttyApp.shared
        let next = (
            color: ghostty.terminalBackground,
            opacity: ghostty.terminalBackgroundOpacity,
            blur: ghostty.terminalBackgroundBlur
        )
        if let applied = appliedAppearance,
            applied.color?.isEqual(next.color) ?? (next.color == nil),
            applied.opacity == next.opacity,
            applied.blur == next.blur
        {
            return
        }
        appliedAppearance = next
        // The chrome answers to the ground it sits on, not to the system: a
        // dark terminal in a light macOS keeps a dark sidebar, and a light
        // theme in a dark one a light sidebar. Everything that asks an
        // appearance for its colour — the sidebar's inks, Claude Code's
        // colours on its rows, the selection's glass, a sheet — then asks the
        // question the tab strip has always asked of the terminal's colour.
        // Left to the system, the two halves of the window answered it
        // differently: black ink on the dark sidebar of a light macOS.
        appearance = next.color.map {
            NSAppearance(named: GhosttyApp.isDark($0) ? .darkAqua : .aqua)
        } ?? nil
        sidebarToggleHost?.retint()

        let isTransparent = next.opacity < 1 && opaqueHolds == 0
        if isTransparent {
            // The renderer already draws the configured background colour at
            // `background-opacity`. Keep the host window effectively clear so
            // that alpha reaches the WindowServer instead of being composited
            // over a second opaque copy of the terminal colour.
            isOpaque = false
            backgroundColor = NSColor.white.withAlphaComponent(0.001)

            // The Metal surface starts below the toolbar. Continue the exact
            // same colour and alpha through that clear strip so the titlebar
            // does not reveal an un-tinted desktop behind it.
            if let terminalBackground = next.color {
                let tint = terminalBackground
                    .withAlphaComponent(CGFloat(next.opacity))
                    .cgColor
                chromeBackdropView?.layer?.backgroundColor = tint
                // The sidebar sits a step behind the terminal rather than
                // level with it. The chrome row above the content keeps the
                // content's own colour, because it is the content's row.
                // The card's margin is the window's: the same tint, the card cut out of it.
                sidebarBackdropView?.paint(
                    card: Self.recessed(terminalBackground, inUse: isKeyWindow)
                        .withAlphaComponent(CGFloat(next.opacity)).cgColor,
                    floor: tint,
                    dark: GhosttyApp.isDark(terminalBackground))
                chromeBackdropView?.isHidden = false
                sidebarBackdropView?.isHidden = false
            } else {
                chromeBackdropView?.isHidden = true
                sidebarBackdropView?.isHidden = true
            }

            // The same libghostty hook Ghostty's own macOS host uses: reads
            // `background-blur` from the app config and applies WindowServer
            // blur to this NSWindow.
            if let app = ghostty.app {
                ghostty_set_window_background_blur(
                    app,
                    Unmanaged.passUnretained(self).toOpaque()
                )
            }
        } else {
            isOpaque = true
            chromeBackdropView?.isHidden = true
            if let terminalBackground = next.color {
                backgroundColor = terminalBackground.withAlphaComponent(1)
                // Opaque or not, the sidebar is a step behind: the window's
                // own colour paints the content, and the sidebar paints over
                // it with the recessed one.
                sidebarBackdropView?.paint(
                    card: Self.recessed(terminalBackground, inUse: isKeyWindow).cgColor,
                    floor: nil,
                    dark: GhosttyApp.isDark(terminalBackground))
                sidebarBackdropView?.isHidden = false
            } else {
                sidebarBackdropView?.isHidden = true
            }
        }

        if let sidebar = sidebarBackdropView {
            filesBackdropView?.paint(like: sidebar)
        } else {
            filesBackdropView?.isHidden = true
        }

        Trace.log(
            "chrome",
            "appearance opacity=\(next.opacity) sidebar=\(sidebarBackdropView?.isHidden == false ? "recessed" : "hidden")")
        invalidateShadow()
    }

    /// A panel's colour: the terminal's, a step further back.
    ///
    /// Taken toward black rather than toward grey, so a terminal with a warm
    /// or cool background keeps its cast instead of washing out — the sidebar
    /// should read as the same room with less light in it, not as a different
    /// surface stuck to the side.
    ///
    /// A smaller step on a light ground. The same quarter of the light taken
    /// off white is a mid-grey slab beside a white terminal; a shade under
    /// it is what a sidebar looks like on a light Mac.
    ///
    /// On a dark ground, the Finder's two tones (pedido de 12/11/2026, measured on its sidebar): #131313 while the
    /// window is in use, #2d2d2d while it is not.
    private static func recessed(_ color: NSColor, inUse: Bool) -> NSColor {
        guard let rgb = color.usingColorSpace(.sRGB) else { return color }
        if GhosttyApp.isDark(color) {
            let v: CGFloat = (inUse ? 0x13 : 0x2d) / 255
            return NSColor(srgbRed: v, green: v, blue: v, alpha: rgb.alphaComponent)
        }
        let factor: CGFloat = 0.955
        return NSColor(
            srgbRed: rgb.redComponent * factor,
            green: rgb.greenComponent * factor,
            blue: rgb.blueComponent * factor,
            alpha: rgb.alphaComponent)
    }

    /// The tracking separator follows the split divider all the way to x = 0
    /// when the sidebar collapses, which would push any toolbar item before
    /// it into the overflow menu. A leading titlebar accessory is laid out
    /// independently, so the toggle stays available in both states.
    private func installSidebarToggleAccessory() {
        let button = NSButton(
            image: NSImage(
                systemSymbolName: "sidebar.left",
                accessibilityDescription: "Toggle Sidebar"
            ) ?? NSImage(),
            target: self,
            action: #selector(toggleSidebar(_:))
        )
        button.isBordered = false
        button.controlSize = .small
        button.imagePosition = .imageOnly
        button.imageScaling = .scaleNone
        // Larger than the system's small control draws it, and moving with the zoom.
        let setGlyph = {
            button.image = button.image?.withSymbolConfiguration(NSImage.SymbolConfiguration(
                pointSize: 15 * GhosttyApp.shared.iconScale, weight: .regular))
        }
        setGlyph()
        sidebarToggleZoomObserver = NotificationCenter.default.addObserver(
            forName: GhosttyApp.textSizeDidChange, object: nil, queue: .main
        ) { _ in MainActor.assumeIsolated { setGlyph() } }
        button.toolTip = "Toggle Sidebar (⌘B)"
        // The height of a tab's capsule, so the controls in the chrome are one
        // family. It used to be 28 because that is where the titlebar centred
        // the old bezelled button, and shrinking it moved the control down by
        // the difference — the host below keeps it centred now, so the size is
        // free to be chosen rather than inherited.
        let side: CGFloat = 26
        button.frame = NSRect(x: 0, y: 0, width: side, height: side)

        // The zoom stands beside it, in the same accessory: the toggle rides
        // the sidebar's edge, and the zoom rides the toggle.
        let zoom = ZoomControl()

        // The same ground the row's buttons stand on, so the controls
        // in the chrome are made of one thing.
        let accessory = NSTitlebarAccessoryViewController()
        accessory.identifier = Self.toggleSidebarAccessoryIdentifier
        accessory.layoutAttribute = .left
        if Glass.isAvailable {
            // Adaptive, not bare glass: Tahoe glass draws its own depth, and
            // over a light titlebar that depth is a coin with a drop shadow.
            // Dark keeps the glass; light gets a flat circle.
            let glass = AdaptiveLozengeView(
                cornerRadius: side / 2,
                lightFill: NSColor.black.withAlphaComponent(0.06))
            // The titlebar stretches an accessory view to its full height,
            // which a bezelled button tolerated and a glass capsule does not:
            // it became a tall rounded slab. So the accessory is a host that
            // stretches, holding a fixed circle it keeps centred.
            // Untinted at rest, like the row's buttons: glass refracts
            // darker than a dark bar, which is the quiet state this wants.
            glass.addSubview(button)
            // The host answers the pointer as well as centring: at rest this
            // is untinted glass and a dim glyph, and under the pointer it
            // lights, which is what the buttons at the far end of the
            // row does. Two controls in one chrome that behave differently
            // read as two kinds of thing, and only one of them as a control.
            let host = CenteringHost(
                child: glass, control: button, size: side, leading: 4, zoom: zoom)
            sidebarToggleHost = host
            accessory.view = host
        } else {
            // A bordered button carries its own ground and its own states.
            // Nothing here is glass to light up, so nothing is asked to.
            button.contentTintColor = .secondaryLabelColor
            button.bezelStyle = .circular
            button.isBordered = true
            button.setFrameSize(NSSize(width: 28, height: 28))
            // Hosted all the same, for the zoom to have somewhere to stand.
            // Handed no control, the host leaves the button's colours alone.
            let host = CenteringHost(child: button, size: 28, leading: 4, zoom: zoom)
            sidebarToggleHost = host
            accessory.view = host
        }
        addTitlebarAccessoryViewController(accessory)
    }

    // MARK: - toolbar

    /// No items at all.
    ///
    /// The toolbar earns its place by giving the titlebar its unified height
    /// and letting content run under it; it holds nothing. A tracking
    /// separator used to live here to keep the toolbar's boundary on the
    /// split divider, back when the tab bar was a toolbar item — all it does
    /// now is draw a vertical line down the left of the tab strip, which is a
    /// boundary this chrome does not want.
    func toolbarDefaultItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] {
        []
    }

    func toolbarAllowedItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] {
        toolbarDefaultItemIdentifiers(toolbar)
    }

    func toolbar(
        _ toolbar: NSToolbar,
        itemForItemIdentifier itemIdentifier: NSToolbarItem.Identifier,
        willBeInsertedIntoToolbar flag: Bool
    ) -> NSToolbarItem? {
        nil
    }
}


/// Keeps one fixed-size child centred while itself being stretched.
///
/// The titlebar sizes an accessory view to the whole of its height, and a
/// control that is a shape — a circle of glass, say — has to stay that shape
/// rather than being stretched into a slab.
///
/// And the zoom beside it, on its left, while the sidebar is open: the two
/// ride the sidebar's edge together, so they can never be laid over one
/// another.
private final class CenteringHost: NSView {
    private let child: NSView
    /// The control inside the child, whose glyph brightens under the pointer.
    private weak var control: NSButton?
    private let side: CGFloat
    private let leading: CGFloat
    private var hovered = false
    /// Its own pointer and its own colours; placed from here.
    private let zoom: ZoomControl?
    /// Between the zoom and the toggle: the gap the row's circles keep.
    private static let zoomGap: CGFloat = 6

    /// How far the button can be asked to travel.
    ///
    /// The sidebar stops widening at a third of its screen
    /// (`MainWindowController.sidebarMaximum`), and the button rides its edge,
    /// so the host has to be at least that long, on the widest screen, to carry
    /// it there. Being longer costs nothing: everything but the button itself
    /// is passed straight through to the row underneath, which is the only
    /// reason a strip of titlebar this wide can belong to a control this small.
    /// Asked again when the screens change (`screensChanged`): a wider monitor plugged in later widens it too.
    /// Where the traffic lights end, in the window: the zoom starts here.
    static let trafficLightsEnd: CGFloat = 84
    private static var reach: CGFloat {
        NSScreen.screens.map { MainWindowController.sidebarMaximum(on: $0) }.max().map { $0 + 60 } ?? 380
    }
    /// Between the button and the divider it sits against — the same twelve
    /// points a tab's capsule keeps from the buttons at the far end.
    private static let dividerGap: CGFloat = 12

    /// Where the sidebar ends, in the window's coordinates. Zero until told,
    /// and zero whenever the sidebar is collapsed, which is the same thing:
    /// nothing to ride, so the button stays home.
    private var sidebarEdge: CGFloat = 0

    init(
        child: NSView, control: NSButton? = nil, size: CGFloat, leading: CGFloat,
        zoom: ZoomControl? = nil
    ) {
        self.child = child
        self.control = control
        self.side = size
        self.leading = leading
        self.zoom = zoom
        super.init(frame: NSRect(x: 0, y: 0, width: Self.reach, height: size))
        addSubview(child)
        if let zoom {
            // Out of sight until there is a sidebar for it to stand over.
            zoom.isHidden = true
            addSubview(zoom)
        }
        retint()
    }

    /// Follow the sidebar's trailing edge, and stop where the sidebar stops.
    ///
    /// Collapsing does not take the button with it: it rides the edge inward
    /// until the edge passes its home beside the traffic lights, and then it
    /// stays there while the sidebar goes on without it.
    func followSidebar(to edge: CGFloat) {
        guard edge != sidebarEdge else { return }
        sidebarEdge = edge
        needsLayout = true
    }

    override var intrinsicContentSize: NSSize {
        NSSize(width: Self.reach, height: NSView.noIntrinsicMetric)
    }

    /// Everything but the button, and the zoom where it is showing, belongs
    /// to whatever is underneath.
    ///
    /// This view is as long as the sidebar can be wide, and for most of that
    /// length it is empty titlebar lying over the tab row. A press there is
    /// the row's — a tab to be chosen or carried — and it would never reach
    /// it if this view answered for the whole of itself.
    ///
    /// Answering nothing is not enough: AppKit's own box around this view takes every point this view turns down,
    /// and the press dies in the titlebar — the key, the envelope and the QR of the sidebar's top row, and the start
    /// of the tab row, never heard a click. So what lies underneath answers, by name.
    override func hitTest(_ point: NSPoint) -> NSView? {
        let local = convert(point, from: superview)
        let onZoom = zoom.map { !$0.isHidden && $0.frame.contains(local) } ?? false
        if onZoom || childFrame.contains(local) { return super.hitTest(point) }
        guard let content = window?.contentView, let frame = content.superview else { return nil }
        return content.hitTest(frame.convert(point, from: superview))
    }

    /// Where the child sits. Worked out rather than read back, so that the
    /// pointer is tracked over the same circle the eye sees whether or not a
    /// layout pass has happened yet.
    private var childFrame: NSRect {
        NSRect(
            x: childX,
            y: ((bounds.height - side) / 2).rounded(),
            width: side,
            height: side)
    }

    /// Home is `leading` — hard against the traffic lights, where the button
    /// has always been and where a collapsed sidebar leaves it. Past that it
    /// is wherever the sidebar's edge has got to, measured in this view's own
    /// coordinates so that no one has to know where the titlebar put it.
    private var childX: CGFloat {
        guard window != nil, sidebarEdge > 0 else { return leading }
        let originInWindow = convert(NSPoint.zero, to: nil).x
        return max(leading, sidebarEdge - Self.dividerGap - side - originInWindow)
    }

    /// Where the zoom goes, and whether with its percentage: all of it where
    /// the sidebar has the room, the two buttons alone where it has room for
    /// those, and none of it while the sidebar is shut — it is the sidebar's,
    /// and a shut sidebar leaves this row to the tabs. Never nearer the
    /// traffic lights than the toggle's own home.
    ///
    /// Right after the traffic lights (pedido de 12/11/2026), the battery and the time after it
    /// (`SidebarHost.topRow`), and the key right of the time; the same rule there picks the same width.
    private var zoomPlace: (frame: NSRect, compact: Bool)? {
        guard window != nil, sidebarEdge > 0 else { return nil }
        let end = childX - Self.zoomGap
        let start = max(leading, Self.trafficLightsEnd - convert(NSPoint.zero, to: nil).x)
        for compact in [false, true] {
            let width = ZoomControl.width(compact: compact)
            guard start + width <= end else { continue }
            let frame = NSRect(
                x: start,
                y: ((bounds.height - ZoomControl.height) / 2).rounded(),
                width: width,
                height: ZoomControl.height)
            return (frame, compact)
        }
        return nil
    }

    private func placeZoom() {
        guard let zoom else { return }
        let place = zoomPlace
        if let place {
            zoom.compact = place.compact
            if zoom.frame != place.frame { zoom.frame = place.frame }
        }
        if zoom.isHidden != (place == nil) { zoom.isHidden = place == nil }
    }

    /// Untinted glass at rest, which refracts darker than the bar and reads
    /// as a well rather than a lamp; tinted only under the pointer. The same
    /// two states, from the same palette, as the row's buttons.
    func retint() {
        let palette = TabStripView.Palette.current
        if let adaptive = child as? AdaptiveLozengeView {
            adaptive.set(
                cornerRadius: side / 2,
                tint: hovered ? palette.glassTint : nil,
                lightFill: NSColor.black.withAlphaComponent(hovered ? 0.12 : 0.06))
        } else {
            Glass.tint(child, hovered ? palette.glassTint : nil)
        }
        control?.contentTintColor = hovered ? palette.text : palette.dimText
        zoom?.retint()
    }

    /// The circle, not the whole accessory. The titlebar stretches this view
    /// to its full height, and lighting the button up for a pointer passing
    /// well above or below it would be answering for something it is not.
    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        for area in trackingAreas { removeTrackingArea(area) }
        addTrackingArea(NSTrackingArea(
            rect: childFrame,
            options: [.mouseEnteredAndExited, .activeAlways],
            owner: self))
        // A control resized or reordered out from under a stationary pointer
        // is never sent `mouseExited`; asking where the mouse is settles it.
        let inside = window.map { window in
            childFrame.contains(convert(window.mouseLocationOutsideOfEventStream, from: nil))
        } ?? false
        if inside != hovered {
            hovered = inside
            retint()
        }
    }

    override func mouseEntered(with event: NSEvent) {
        guard !hovered else { return }
        hovered = true
        retint()
    }

    override func mouseExited(with event: NSEvent) {
        guard hovered else { return }
        hovered = false
        retint()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("not supported") }

    override func layout() {
        super.layout()
        placeZoom()
        let place = childFrame
        guard child.frame != place else { return }
        child.frame = place
        // The button moved, so the circle the pointer is watched over moved
        // with it. Nothing else invalidates it: this view's own frame never
        // changed.
        updateTrackingAreas()
        Trace.log("chrome", "toggle at \(Int(convert(place.origin, to: nil).x))")
    }
}

// MARK: - asking before ending things

extension MainWindowController {
    /// A sheet on this window: its own question, not every window's, and not
    /// a modal loop that would stop the poller while it waits.
    ///
    /// The ending is the first button, marked destructive, and AppKit keeps
    /// return off such a button: a return typed into the terminal as the
    /// question comes up — it waits for the worktrees to be found — ends
    /// nothing. "Cancelar" answers Escape by name: the button AppKit gives
    /// Escape of its own accord is one titled "Cancel", and without it no key
    /// answered the question at all. A no hands the keyboard back to the
    /// terminal the click took it from. A second question while one is up is
    /// dropped: the first is still waiting for its answer, and two sheets
    /// cannot stack.
    func confirm(_ question: Confirmation, then: @escaping () -> Void) {
        let alert = NSAlert()
        alert.messageText = question.title
        alert.alertStyle = .warning
        // What it goes on to do ends something, and says so.
        alert.addButton(withTitle: question.action).hasDestructiveAction = true
        alert.addButton(withTitle: "Cancelar").keyEquivalent = "\u{1b}"
        alert.say(question.detail, on: window)
        let answer: (NSApplication.ModalResponse) -> Void = { [weak self] response in
            if response == .alertFirstButtonReturn {
                then()
            } else {
                self?.focusActiveTerminal()
            }
        }
        guard let window else {
            answer(alert.runModal())
            return
        }
        guard !LooseSheet.busy(on: window) else { return }
        LooseSheet.begin(alert, on: window, then: answer)
    }

    /// The same sheet, for going on with something that was refused as it
    /// stood: the way on is the first button, and it stops something under
    /// way, as an ending does.
    func ask(_ question: Confirmation, then: @escaping () -> Void) {
        confirm(question, then: then)
    }

    /// Something asked for could not be done: a sheet saying what and why,
    /// on this window only.
    func present(problem: String, detail: String) {
        let alert = NSAlert()
        alert.messageText = problem
        alert.say(detail, on: window)
        guard let window else {
            alert.runModal()
            return
        }
        guard !LooseSheet.busy(on: window) else { return }
        LooseSheet.begin(alert, on: window)
    }

    var isAsking: Bool {
        window?.attachedSheet != nil || LooseSheet.isOpen(on: window)
    }

    /// The passwords for the AI (pedidos de 04/12/2026): the ones kept, by name, each with Editar and Apagar; what
    /// the password is for (required) and the password, in a field that shows dots. "Guardar" is the default button
    /// (Return), live only with a name and a password — editing, the name alone, an empty password keeping the one
    /// kept; "Cancelar" answers Escape. Apagar ends the sheet with that name.
    func askPassword(kept: [AIHelper.KeptPassword], note: String?, name: String?, then: @escaping (PasswordAnswer) -> Void) {
        let alert = NSAlert()
        alert.messageText = "Senhas para a IA"
        alert.informativeText = (note.map { $0 + "\n\n" } ?? "")
            + "A IA usa estas senhas pelo Keep, sem que passem pelo chat nem apareçam na tela. "
            + "Cada uma fica no Chaveiro deste Mac com o nome que diz de que é, até você apagá-la."
        let form = PasswordForm(kept: kept)
        if let name { form.name.stringValue = name }
        let first: NSTextField = name == nil ? form.name : form.password
        alert.accessoryView = form
        form.save = alert.addButton(withTitle: "Guardar")
        alert.addButton(withTitle: "Cancelar").keyEquivalent = "\u{1b}"
        form.refresh()
        form.onDelete = { [weak alert] in
            guard let alert else { return }
            LooseSheet.end(alert, .abort)
        }
        // The sheet puts the keyboard on its button: the name takes it once the sheet is up — the password, when the
        // name is given.
        alert.layout()
        alert.window.initialFirstResponder = first
        let answer: (NSApplication.ModalResponse) -> Void = { [weak self] response in
            if let name = form.deleting {
                then(.delete(name))
            } else if response == .alertFirstButtonReturn, let save = form.answer {
                then(save)
            }
            form.password.stringValue = ""
            self?.focusActiveTerminal()
        }
        guard let window else {
            answer(alert.runModal())
            return
        }
        guard !LooseSheet.busy(on: window) else { return }
        LooseSheet.begin(alert, on: window, first: first, then: answer)
    }

    /// A tab's AI asks to run a command with a kept password (`keep ia senha usar`, pedido de 13/12/2026): allowed once,
    /// for 15 minutes in that tab, or refused. Return allows nothing: the allowing buttons take a click, and Escape
    /// refuses. The Dock icon calls the person until the app is in front.
    func askPasswordUse(tab: String?, name: String, command: String, then: @escaping (String) -> Void) -> () -> Void {
        let alert = NSAlert()
        alert.messageText = "Usar a senha “\(name)”?"
        alert.informativeText = (tab.map { "A aba “\($0)” quer rodar:" } ?? "Um programa fora das abas do Keep quer rodar:")
            + "\n\n\(command)\n\nO Keep entrega a senha só a este comando, e a IA não a vê. Sem resposta em 2 minutos, "
            + "fica negado."
        alert.addButton(withTitle: "Permitir uma vez").keyEquivalent = ""
        if tab != nil { alert.addButton(withTitle: "Permitir 15 min nesta aba") }
        alert.addButton(withTitle: "Negar").keyEquivalent = "\u{1b}"
        let answer: (NSApplication.ModalResponse) -> Void = { [weak self] response in
            switch response {
            case .alertFirstButtonReturn: then("uma")
            case .alertSecondButtonReturn where tab != nil: then("15min")
            default: then("negar")
            }
            self?.focusActiveTerminal()
        }
        _ = NSApp.requestUserAttention(.criticalRequest)
        guard let window else {
            answer(alert.runModal())
            return {}
        }
        LooseSheet.begin(alert, on: window, then: answer)
        return { [weak alert] in
            if let alert { LooseSheet.end(alert, .abort) }
        }
    }

    /// The e-mail accounts for the AI (pedido de 05/12/2026): the ones kept, each with its switch, the default,
    /// Testar, Editar and Apagar, and under them the last attempts; then the form of an account, filled in for the
    /// services the core knows by the address's domain. Guardar (Return) says what is missing instead of ending the
    /// sheet; "Cancelar" answers Escape; Apagar ends it with that name. The switch, the default and Testar are done
    /// with the sheet up, and it says how they went.
    func askEmail(
        book: AIHelper.EmailBook, note: String?, draft: (AIHelper.EmailDraft, editing: String?)?,
        act: @escaping (EmailAction, @escaping (Result<String, AIHelper.Problem>) -> Void) -> Void,
        then: @escaping (EmailAnswer) -> Void
    ) {
        let alert = NSAlert()
        alert.messageText = "E-mail para a IA"
        alert.informativeText = (note.map { $0 + "\n\n" } ?? "")
            + "A IA envia por estas contas sem pedir a você, só para quem cada uma permite e dentro dos limites dela. "
            + "A senha (a de aplicativo do provedor) fica no Chaveiro deste Mac."
        let form = EmailForm(book: book, draft: draft, act: act)
        alert.accessoryView = form
        let save = alert.addButton(withTitle: "Guardar")
        alert.addButton(withTitle: "Cancelar").keyEquivalent = "\u{1b}"
        // Guardar checks the form first: what is missing is said, and the sheet stays.
        save.target = form
        save.action = #selector(EmailForm.savePressed)
        form.end = { [weak alert] code in
            guard let alert else { return }
            LooseSheet.end(alert, code)
        }
        alert.layout()
        alert.window.initialFirstResponder = form.name
        let answer: (NSApplication.ModalResponse) -> Void = { [weak self] response in
            if let name = form.deleting {
                then(.delete(name))
            } else if response == .alertFirstButtonReturn, let save = form.answer {
                then(save)
            }
            form.forgetPassword()
            self?.focusActiveTerminal()
        }
        guard let window else {
            answer(alert.runModal())
            return
        }
        guard !LooseSheet.busy(on: window) else { return }
        LooseSheet.begin(alert, on: window, first: form.name, then: answer)
    }
}

/// The passwords sheet's body: the ones kept, what the password is for, the password.
// shortcut: sem rolagem; com mais de uma dúzia de senhas a folha passa da tela. Pôr a lista numa NSScrollView quando
// alguém guardar tantas.
@MainActor
private final class PasswordForm: NSView {
    let name = NSTextField()
    let password = NSSecureTextField()
    weak var save: NSButton?
    var onDelete: (() -> Void)?
    /// The name whose Apagar ended the sheet.
    private(set) var deleting: String?
    /// The name of the one being edited.
    private var editing: String?
    private let kept: [AIHelper.KeptPassword]
    private var observers: [NSObjectProtocol] = []
    private static let width: CGFloat = 320

    init(kept: [AIHelper.KeptPassword]) {
        self.kept = kept
        super.init(frame: .zero)
        let stack = NSStackView()
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 6
        stack.translatesAutoresizingMaskIntoConstraints = false
        addSubview(stack)
        if !kept.isEmpty {
            stack.addArrangedSubview(Self.label("Guardadas", secondary: true))
            for index in kept.indices { stack.addArrangedSubview(row(index)) }
            stack.setCustomSpacing(14, after: stack.arrangedSubviews[stack.arrangedSubviews.count - 1])
        }
        name.placeholderString = "serviço, servidor ou conta"
        name.setAccessibilityLabel("De que é esta senha")
        password.placeholderString = "Senha"
        password.setAccessibilityLabel("Senha para a IA")
        stack.addArrangedSubview(Self.label("De que é esta senha", secondary: false))
        for field in [name, password] {
            field.translatesAutoresizingMaskIntoConstraints = false
            field.widthAnchor.constraint(equalToConstant: Self.width).isActive = true
            stack.addArrangedSubview(field)
            observers.append(NotificationCenter.default.addObserver(
                forName: NSControl.textDidChangeNotification, object: field, queue: .main
            ) { [weak self] _ in MainActor.assumeIsolated { self?.refresh() } })
        }
        NSLayoutConstraint.activate([
            stack.leadingAnchor.constraint(equalTo: leadingAnchor),
            stack.trailingAnchor.constraint(equalTo: trailingAnchor),
            stack.topAnchor.constraint(equalTo: topAnchor),
            stack.bottomAnchor.constraint(equalTo: bottomAnchor),
        ])
        setFrameSize(fittingSize)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("not supported") }

    deinit {
        for observer in observers { NotificationCenter.default.removeObserver(observer) }
    }

    /// What Guardar would ask for, or nil while it cannot be pressed.
    var answer: PasswordAnswer? {
        let typed = name.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !typed.isEmpty, editing != nil || !password.stringValue.isEmpty else { return nil }
        return .save(name: typed, editing: editing, password: password.stringValue)
    }

    func refresh() {
        save?.isEnabled = answer != nil
    }

    /// A kept one: its name, since when, Editar and Apagar.
    private func row(_ index: Int) -> NSView {
        let item = kept[index]
        let title = Self.label(item.name, secondary: false)
        title.lineBreakMode = .byTruncatingTail
        title.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let since = Self.label(item.since.isEmpty ? "" : "desde \(item.since)", secondary: true)
        let spacer = NSView()
        spacer.setContentHuggingPriority(NSLayoutConstraint.Priority(1), for: .horizontal)
        var views: [NSView] = [title, since, spacer]
        for (verb, action) in [("Editar", #selector(editPressed(_:))), ("Apagar", #selector(deletePressed(_:)))] {
            let button = NSButton(title: verb, target: self, action: action)
            button.controlSize = .small
            button.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
            button.tag = index
            button.setAccessibilityLabel("\(verb) “\(item.name)”")
            views.append(button)
        }
        let row = NSStackView(views: views)
        row.orientation = .horizontal
        row.spacing = 6
        row.translatesAutoresizingMaskIntoConstraints = false
        row.widthAnchor.constraint(equalToConstant: Self.width).isActive = true
        return row
    }

    /// The name goes to the field, to be changed or kept; the password field, empty, keeps the one kept.
    @objc private func editPressed(_ sender: NSButton) {
        let item = kept[sender.tag]
        editing = item.name
        name.stringValue = item.name
        password.stringValue = ""
        password.placeholderString = "Nova senha (vazia mantém a atual)"
        window?.makeFirstResponder(password)
        refresh()
    }

    @objc private func deletePressed(_ sender: NSButton) {
        deleting = kept[sender.tag].name
        onDelete?()
    }

    private static func label(_ text: String, secondary: Bool) -> NSTextField {
        let label = NSTextField(labelWithString: text)
        label.font = .systemFont(ofSize: secondary ? NSFont.smallSystemFontSize : NSFont.systemFontSize)
        label.textColor = secondary ? .secondaryLabelColor : .labelColor
        return label
    }
}

/// The e-mail sheet's body: the accounts kept and the last attempts, a line saying how the last thing done went, and
/// the form of an account.
// shortcut: sem rolagem, como a das senhas; com mais de umas oito contas a folha passa da tela. Pôr a lista numa
// NSScrollView quando alguém cadastrar tantas.
@MainActor
private final class EmailForm: NSView {
    /// Ends the sheet with this answer (Guardar, once the form is whole; Apagar).
    var end: ((NSApplication.ModalResponse) -> Void)?
    /// The name whose Apagar ended the sheet.
    private(set) var deleting: String?
    /// The name of the one being edited.
    private var editing: String?
    private let book: AIHelper.EmailBook
    private let act: (EmailAction, @escaping (Result<String, AIHelper.Problem>) -> Void) -> Void

    let name = NSTextField()
    private let address = NSTextField()
    private let display = NSTextField()
    private let server = NSTextField()
    private let port = NSTextField()
    private let security = NSPopUpButton()
    private let user = NSTextField()
    private let password = NSSecureTextField()
    private let allowed = NSTextField()
    private let anyone = NSButton(checkboxWithTitle: "Permitir qualquer destinatário", target: nil, action: nil)
    private let perHour = NSTextField()
    private let perDay = NSTextField()
    private let sizeMB = NSTextField()
    private let provider = NSPopUpButton()
    private let hint = NSTextField(wrappingLabelWithString: "")
    private let heading = NSTextField(labelWithString: "Nova conta")
    /// How the last thing done went, or what Guardar misses.
    private let status = NSTextField(wrappingLabelWithString: "")
    /// Each row's default button, in the accounts' order.
    private var defaultButtons: [NSButton] = []
    /// The service the person picked in the menu: the address then fills nothing in.
    private var pickedByHand = false
    private var observers: [NSObjectProtocol] = []
    private static let width: CGFloat = 470
    private static let other = "Outro servidor"

    init(
        book: AIHelper.EmailBook, draft: (AIHelper.EmailDraft, editing: String?)?,
        act: @escaping (EmailAction, @escaping (Result<String, AIHelper.Problem>) -> Void) -> Void
    ) {
        self.book = book
        self.act = act
        super.init(frame: .zero)
        let stack = NSStackView()
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 6
        stack.translatesAutoresizingMaskIntoConstraints = false
        addSubview(stack)
        if !book.accounts.isEmpty {
            stack.addArrangedSubview(Self.label("Contas", secondary: true))
            for index in book.accounts.indices { stack.addArrangedSubview(row(index)) }
            stack.setCustomSpacing(12, after: stack.arrangedSubviews[stack.arrangedSubviews.count - 1])
        }
        if !book.sent.isEmpty {
            stack.addArrangedSubview(Self.label("Últimos envios", secondary: true))
            for sent in book.sent { stack.addArrangedSubview(Self.line(Self.describe(sent))) }
            stack.setCustomSpacing(12, after: stack.arrangedSubviews[stack.arrangedSubviews.count - 1])
        }
        status.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
        status.maximumNumberOfLines = 3
        status.lineBreakMode = .byTruncatingTail
        status.setAccessibilityIdentifier("email-situacao")
        Self.fix(status, lines: 3)
        stack.addArrangedSubview(status)
        heading.font = .boldSystemFont(ofSize: NSFont.systemFontSize)
        stack.addArrangedSubview(heading)
        stack.addArrangedSubview(fields())
        hint.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
        hint.textColor = .secondaryLabelColor
        hint.maximumNumberOfLines = 3
        hint.lineBreakMode = .byTruncatingTail
        Self.fix(hint, lines: 3)
        stack.addArrangedSubview(hint)
        NSLayoutConstraint.activate([
            stack.leadingAnchor.constraint(equalTo: leadingAnchor),
            stack.trailingAnchor.constraint(equalTo: trailingAnchor),
            stack.topAnchor.constraint(equalTo: topAnchor),
            stack.bottomAnchor.constraint(equalTo: bottomAnchor),
            stack.widthAnchor.constraint(equalToConstant: Self.width),
        ])
        if let draft {
            fill(draft.0)
            editing = draft.editing
            pickedByHand = true
            if let name = draft.editing { heading.stringValue = "Editar “\(name)”" }
        } else {
            fill(AIHelper.EmailDraft())
        }
        choose(providerFor: server.stringValue)
        setFrameSize(fittingSize)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("not supported") }

    deinit {
        for observer in observers { NotificationCenter.default.removeObserver(observer) }
    }

    // MARK: - the form

    /// The fields, each after what it is: a grid of two columns.
    private func fields() -> NSView {
        provider.addItems(withTitles: book.providers.map(\.name) + [Self.other])
        provider.target = self
        provider.action = #selector(providerPicked)
        provider.setAccessibilityLabel("Provedor")
        security.addItems(withTitles: ["STARTTLS", "TLS"])
        security.target = self
        security.action = #selector(securityPicked)
        security.setAccessibilityLabel("Segurança")
        let texts: [(NSTextField, String, String, CGFloat)] = [
            (name, "Nome da conta", "Trabalho, Pessoal…", 300),
            (address, "Endereço do remetente", "voce@example.com", 300),
            (display, "Nome de exibição", "como o destinatário vê (opcional)", 300),
            (server, "Servidor SMTP", "smtp.example.com", 180),
            (port, "Porta", "587", 52),
            (user, "Usuário", "o mesmo do remetente", 300),
            (password, "Senha de aplicativo", "a senha de app do provedor", 300),
            (allowed, "Pode escrever para", "a@example.com, @example.org (além do próprio)", 300),
            (perHour, "Por hora", "30", 44),
            (perDay, "Por dia", "100", 52),
            (sizeMB, "MB por mensagem", "10", 40),
        ]
        for (field, label, placeholder, width) in texts {
            field.placeholderString = placeholder
            field.setAccessibilityLabel(label)
            field.translatesAutoresizingMaskIntoConstraints = false
            field.widthAnchor.constraint(equalToConstant: width).isActive = true
            observers.append(NotificationCenter.default.addObserver(
                forName: NSControl.textDidChangeNotification, object: field, queue: .main
            ) { [weak self, weak field] _ in
                MainActor.assumeIsolated {
                    guard let self, let field else { return }
                    self.edited(field)
                }
            })
        }
        anyone.setAccessibilityLabel("Permitir qualquer destinatário")
        let serverRow = NSStackView(views: [server, Self.label("Porta", secondary: true), port, security])
        serverRow.spacing = 6
        let limits = NSStackView(views: [
            perHour, Self.label("por hora", secondary: true), perDay, Self.label("por dia", secondary: true),
            sizeMB, Self.label("MB por mensagem", secondary: true),
        ])
        limits.spacing = 4
        let grid = NSGridView(views: [
            [Self.label("Provedor", secondary: false), provider],
            [Self.label("Nome da conta", secondary: false), name],
            [Self.label("Remetente", secondary: false), address],
            [Self.label("Nome de exibição", secondary: false), display],
            [Self.label("Servidor", secondary: false), serverRow],
            [Self.label("Usuário", secondary: false), user],
            [Self.label("Senha", secondary: false), password],
            [Self.label("Pode escrever para", secondary: false), allowed],
            [NSGridCell.emptyContentView, anyone],
            [Self.label("Limites", secondary: false), limits],
        ])
        grid.rowSpacing = 6
        grid.columnSpacing = 8
        grid.column(at: 0).xPlacement = .trailing
        grid.rowAlignment = .firstBaseline
        return grid
    }

    /// What the form holds.
    private var draft: AIHelper.EmailDraft {
        let typed = { (field: NSTextField) in field.stringValue.trimmingCharacters(in: .whitespacesAndNewlines) }
        let sender = typed(self.address)
        return AIHelper.EmailDraft(
            name: typed(name), address: sender, display: typed(display), server: typed(server),
            port: Int(typed(port)) ?? 0, security: security.indexOfSelectedItem == 1 ? "tls" : "starttls",
            user: typed(user).isEmpty ? sender : typed(user), password: password.stringValue,
            allowed: typed(allowed), anyone: anyone.state == .on, perHour: Int(typed(perHour)) ?? 0,
            perDay: Int(typed(perDay)) ?? 0, sizeMB: Int(typed(sizeMB)) ?? 0)
    }

    /// What Guardar still needs, said as the sheet says it; the core checks the rest (the address, the server).
    private var missing: String? {
        let draft = draft
        if draft.name.isEmpty { return "Dê um nome à conta: é por ele que a IA a escolhe." }
        if draft.address.isEmpty { return "Diga o endereço do remetente." }
        if draft.server.isEmpty { return "Diga o servidor SMTP (o provedor preenche sozinho)." }
        if !(1...65535).contains(draft.port) { return "Diga a porta: 587 com STARTTLS, 465 com TLS." }
        if editing == nil && draft.password.isEmpty { return "Digite a senha de aplicativo da conta." }
        if draft.perHour < 1 || draft.perDay < 1 || draft.sizeMB < 1 { return "Os limites são números a partir de 1." }
        return nil
    }

    /// What Guardar asks for, or nil while the form is not whole.
    var answer: EmailAnswer? {
        missing == nil ? .save(draft, editing: editing) : nil
    }

    @objc func savePressed() {
        if let missing {
            say(missing)
            NSSound.beep()
            return
        }
        end?(.alertFirstButtonReturn)
    }

    /// The password leaves the field once the sheet is gone.
    func forgetPassword() {
        password.stringValue = ""
    }

    private func fill(_ draft: AIHelper.EmailDraft) {
        name.stringValue = draft.name
        address.stringValue = draft.address
        display.stringValue = draft.display
        server.stringValue = draft.server
        port.stringValue = draft.port > 0 ? String(draft.port) : ""
        security.selectItem(at: draft.security == "tls" ? 1 : 0)
        user.stringValue = draft.user == draft.address ? "" : draft.user
        password.stringValue = draft.password
        allowed.stringValue = draft.allowed
        anyone.state = draft.anyone ? .on : .off
        perHour.stringValue = String(draft.perHour)
        perDay.stringValue = String(draft.perDay)
        sizeMB.stringValue = String(draft.sizeMB)
    }

    /// The address typed: the service of its domain, unless the person picked one; the server typed: no service.
    private func edited(_ field: NSTextField) {
        if field === address, !pickedByHand {
            let domain = address.stringValue.split(separator: "@").last.map { $0.lowercased() } ?? ""
            if let found = book.providers.first(where: { $0.domains.contains(domain) }) {
                apply(found)
            } else {
                provider.selectItem(withTitle: Self.other)
                hint.stringValue = ""
            }
        } else if field === server {
            choose(providerFor: server.stringValue)
        }
    }

    /// The menu on the service whose server this is, or on "Outro servidor".
    private func choose(providerFor host: String) {
        let found = book.providers.first { $0.server == host.lowercased() }
        provider.selectItem(withTitle: found?.name ?? Self.other)
        hint.stringValue = found?.hint ?? ""
    }

    private func apply(_ found: AIHelper.EmailProvider) {
        provider.selectItem(withTitle: found.name)
        server.stringValue = found.server
        port.stringValue = String(found.port)
        security.selectItem(at: found.security == "tls" ? 1 : 0)
        hint.stringValue = found.hint
    }

    @objc private func providerPicked() {
        pickedByHand = true
        if let found = book.providers.first(where: { $0.name == provider.titleOfSelectedItem }) {
            apply(found)
        } else {
            hint.stringValue = ""
        }
    }

    /// The usual port goes with the security picked, unless another was typed.
    @objc private func securityPicked() {
        let tls = security.indexOfSelectedItem == 1
        if ["", "587", "465"].contains(port.stringValue) { port.stringValue = tls ? "465" : "587" }
    }

    // MARK: - the accounts kept

    /// A kept one: its switch, its name, its address and rule, and its buttons.
    private func row(_ index: Int) -> NSView {
        let account = book.accounts[index]
        let toggle = NSSwitch()
        toggle.controlSize = .small
        toggle.state = account.on ? .on : .off
        toggle.tag = index
        toggle.target = self
        toggle.action = #selector(switched(_:))
        toggle.setAccessibilityLabel("Ligar “\(account.name)”")
        let title = Self.label(account.name, secondary: false)
        title.lineBreakMode = .byTruncatingTail
        title.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let spacer = NSView()
        spacer.setContentHuggingPriority(NSLayoutConstraint.Priority(1), for: .horizontal)
        var views: [NSView] = [toggle, title, spacer]
        let standard = smallButton(account.isDefault ? "Padrão" : "Usar como padrão", index, #selector(defaultPressed(_:)))
        standard.isEnabled = !account.isDefault
        standard.setAccessibilityLabel("Usar “\(account.name)” como padrão")
        defaultButtons.append(standard)
        views.append(standard)
        for (verb, action) in [
            ("Testar", #selector(testPressed(_:))), ("Editar", #selector(editPressed(_:))),
            ("Apagar", #selector(deletePressed(_:))),
        ] {
            let pressable = smallButton(verb, index, action)
            pressable.setAccessibilityLabel("\(verb) “\(account.name)”")
            views.append(pressable)
        }
        let top = NSStackView(views: views)
        top.orientation = .horizontal
        top.spacing = 6
        let rule = account.anyone
            ? "qualquer destinatário"
            : "para " + ([account.address] + account.allowed).joined(separator: ", ")
        let detail = Self.line(
            "\(account.address) · \(rule) · até \(account.perHour) por hora e \(account.perDay) por dia"
                + " (\(account.usedHour) na última hora)")
        let row = NSStackView(views: [top, detail])
        row.orientation = .vertical
        row.alignment = .leading
        row.spacing = 2
        row.translatesAutoresizingMaskIntoConstraints = false
        top.translatesAutoresizingMaskIntoConstraints = false
        top.widthAnchor.constraint(equalToConstant: Self.width).isActive = true
        return row
    }

    private func smallButton(_ title: String, _ index: Int, _ action: Selector) -> NSButton {
        let button = NSButton(title: title, target: self, action: action)
        button.controlSize = .small
        button.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
        button.tag = index
        return button
    }

    /// Switched in place: the core is asked, and a no puts the switch back.
    @objc private func switched(_ sender: NSSwitch) {
        let account = book.accounts[sender.tag]
        let on = sender.state == .on
        sender.isEnabled = false
        act(.turn(account.name, on: on)) { [weak self, weak sender] result in
            sender?.isEnabled = true
            switch result {
            case .success(let text):
                self?.say(text)
            case .failure(let problem):
                sender?.state = on ? .off : .on
                self?.say(problem.detail)
            }
        }
    }

    @objc private func defaultPressed(_ sender: NSButton) {
        let index = sender.tag
        act(.makeDefault(book.accounts[index].name)) { [weak self] result in
            guard let self else { return }
            switch result {
            case .success(let text):
                for (other, button) in defaultButtons.enumerated() {
                    button.title = other == index ? "Padrão" : "Usar como padrão"
                    button.isEnabled = other != index
                }
                say(text)
            case .failure(let problem):
                say(problem.detail)
            }
        }
    }

    /// A message to the account's own address: the sheet stays up and says how it went.
    @objc private func testPressed(_ sender: NSButton) {
        let account = book.accounts[sender.tag]
        sender.isEnabled = false
        say("Testando “\(account.name)”: uma mensagem para \(account.address)…")
        act(.test(account.name)) { [weak self, weak sender] result in
            sender?.isEnabled = true
            switch result {
            case .success(let text):
                self?.say(text)
            case .failure(let problem):
                self?.say("O teste de “\(account.name)” não passou: \(problem.detail)")
            }
        }
    }

    /// The account goes to the form, to be changed; the password field, empty, keeps the one kept.
    @objc private func editPressed(_ sender: NSButton) {
        let account = book.accounts[sender.tag]
        editing = account.name
        pickedByHand = true
        fill(AIHelper.EmailDraft(
            name: account.name, address: account.address, display: account.display, server: account.server,
            port: account.port, security: account.security, user: account.user, password: "",
            allowed: account.allowed.joined(separator: ", "), anyone: account.anyone, perHour: account.perHour,
            perDay: account.perDay, sizeMB: account.sizeMB))
        choose(providerFor: account.server)
        heading.stringValue = "Editar “\(account.name)”"
        password.placeholderString = "nova senha (vazia mantém a guardada)"
        say("")
        window?.makeFirstResponder(name)
    }

    @objc private func deletePressed(_ sender: NSButton) {
        deleting = book.accounts[sender.tag].name
        end?(.abort)
    }

    private func say(_ text: String) {
        status.stringValue = text
    }

    // MARK: - text

    /// "05/12 14:03 · Trabalho → a@example.com: enviado", from a line of the record.
    private static func describe(_ sent: AIHelper.EmailSent) -> String {
        let when = Array(sent.when)
        let stamp = when.count >= 16
            ? "\(String(when[8..<10]))/\(String(when[5..<7])) \(String(when[11..<16]))"
            : sent.when
        let to = sent.to.joined(separator: ", ")
        let how = sent.result == "enviado" ? "enviado" : "\(sent.result): \(sent.detail)"
        return "\(stamp) · \(sent.account) → \(to): \(how)"
    }

    /// A line of small grey text, cut at the sheet's width.
    private static func line(_ text: String) -> NSTextField {
        let line = label(text, secondary: true)
        line.lineBreakMode = .byTruncatingTail
        line.translatesAutoresizingMaskIntoConstraints = false
        line.widthAnchor.constraint(lessThanOrEqualToConstant: width).isActive = true
        line.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        return line
    }

    /// A text that changes in place keeps the room it was given: the sheet is not laid out again.
    private static func fix(_ text: NSTextField, lines: Int) {
        text.preferredMaxLayoutWidth = width
        text.translatesAutoresizingMaskIntoConstraints = false
        let font = text.font ?? .systemFont(ofSize: NSFont.smallSystemFontSize)
        NSLayoutConstraint.activate([
            text.widthAnchor.constraint(equalToConstant: width),
            text.heightAnchor.constraint(equalToConstant: ceil((font.ascender - font.descender + font.leading) * CGFloat(lines)) + 2),
        ])
    }

    private static func label(_ text: String, secondary: Bool) -> NSTextField {
        let label = NSTextField(labelWithString: text)
        label.font = .systemFont(ofSize: secondary ? NSFont.smallSystemFontSize : NSFont.systemFontSize)
        label.textColor = secondary ? .secondaryLabelColor : .labelColor
        return label
    }
}

// MARK: - a question that fits on the screen

extension NSAlert {
    /// Put `text` under the title, in no more room than the screen has.
    ///
    /// An alert grows to fit what it says, and nothing stops it: the question
    /// before closing a tab whose conversation had made twenty-seven
    /// worktrees came out 1088 points tall on a screen of 881, its buttons
    /// below the bottom edge, where no click reached them — and with the
    /// sheet up, nothing else in the window did either.
    ///
    /// So a line or a paragraph is said as it always was, and in anything
    /// longer the first paragraph — what the question is about — stays there
    /// while the rest, the list, is read in a box of its own: as tall as it
    /// is up to half the screen, as the Windows app's question is, and
    /// scrolling past that or past the foot of the screen. The box sets the
    /// alert's width, as a sheet and on its own alike, so the height measured
    /// here is the one shown; plain text gives no such promise — a sheet and
    /// an alert of its own pick different widths for the same words, and so
    /// different heights.
    ///
    /// Call it once the title and the buttons are in: they take room too.
    /// `window` is the one the alert is to hang from, under its title bar;
    /// nil for an alert in the middle of the screen.
    func say(_ text: String, on window: NSWindow?) {
        guard let cut = text.range(of: "\n\n") ?? text.range(of: "\n") else {
            informativeText = text
            return
        }
        informativeText = String(text[..<cut.lowerBound])
        let box = Self.box(saying: String(text[cut.upperBound...]))
        accessoryView = box
        let screen = (window?.screen ?? NSScreen.main)?.visibleFrame ?? .zero
        box.limit(to: screen.height / 2)
        // Laid out on its own, which is never shorter than as a sheet.
        layout()
        let over = self.window.frame.height - Self.room(below: window, on: screen)
        guard over > 0 else { return }
        box.limit(to: box.frame.height - over)
        layout()
    }

    /// From where a sheet hangs — the foot of the window's title bar — down
    /// to the bottom of the screen, a margin short; the screen, for an alert
    /// of its own.
    private static func room(below window: NSWindow?, on screen: NSRect) -> CGFloat {
        let margin: CGFloat = 16
        guard let window else { return screen.height - 2 * margin }
        let top = min(window.frame.minY + window.contentLayoutRect.maxY, screen.maxY)
        return top - screen.minY - margin
    }

    /// The words, in the alert's own type, selectable as its text is, and as
    /// tall as they are.
    private static func box(saying text: String) -> NSScrollView {
        let box = NSTextView.scrollableTextView()
        box.frame.size.width = 400
        box.drawsBackground = false
        box.hasVerticalScroller = false
        guard let view = box.documentView as? NSTextView,
              let lines = view.layoutManager, let container = view.textContainer
        else { return box }
        view.string = text
        view.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
        view.textColor = .labelColor
        view.isEditable = false
        view.drawsBackground = false
        view.textContainerInset = .zero
        container.lineFragmentPadding = 0
        view.frame.size.width = box.contentSize.width
        lines.ensureLayout(for: container)
        box.frame.size.height = ceil(lines.usedRect(for: container).height)
        return box
    }
}

private extension NSScrollView {
    /// No taller than `height`, nor shorter than a few lines; cut short, it
    /// shows an edge and a scroller to say there is more, and the words keep
    /// off the edge.
    func limit(to height: CGFloat) {
        guard height < frame.height else { return }
        borderType = .bezelBorder
        hasVerticalScroller = true
        (documentView as? NSTextView)?.textContainerInset = NSSize(width: 6, height: 4)
        frame.size.height = max(height, 60)
    }
}
