import AppKit
import SwiftUI

/// A visual continuation of the terminal behind chrome. It must never take
/// clicks away from the native titlebar controls or window drag.
class TerminalTintBackdropView: NSView {
    override func hitTest(_ point: NSPoint) -> NSView? { nil }
}

/// A side panel drawn as the Finder draws its sidebar on macOS 26: a card with
/// rounded corners, held off the window's edges, the room's own colour in the
/// margin around it.
final class FloatingPanelBackdrop: TerminalTintBackdropView {
    /// The margin between the card and the window's edges, and the card's corner: the two the Finder uses.
    static let inset: CGFloat = 8
    static let radius: CGFloat = 18
    private let card = CALayer()
    /// The margin: the window's colour, the card cut out of it so the two never stack.
    private let floor = CAShapeLayer()

    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        floor.fillRule = .evenOdd
        card.cornerCurve = .continuous
        card.borderWidth = 1
        layer?.addSublayer(floor)
        layer?.addSublayer(card)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("not supported") }

    /// `floor` nil where the window already paints the margin (an opaque window); `dark` picks the rim.
    func paint(card color: CGColor?, floor floorColor: CGColor?, dark: Bool) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        card.backgroundColor = color
        card.borderColor = (dark ? NSColor.white.withAlphaComponent(0.08) : NSColor.black.withAlphaComponent(0.07)).cgColor
        floor.fillColor = floorColor
        CATransaction.commit()
    }

    func paint(like other: FloatingPanelBackdrop) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        card.backgroundColor = other.card.backgroundColor
        card.borderColor = other.card.borderColor
        floor.fillColor = other.floor.fillColor
        CATransaction.commit()
        isHidden = other.isHidden
    }

    var cardColor: CGColor? { card.backgroundColor }

    /// The margin's cut-out is a path drawn at the layer's scale, which a sublayer added by hand keeps at 1x.
    override func viewDidChangeBackingProperties() {
        super.viewDidChangeBackingProperties()
        let scale = window?.backingScaleFactor ?? 2
        floor.contentsScale = scale
        card.contentsScale = scale
    }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        place()
    }

    override func layout() {
        super.layout()
        place()
    }

    private func place() {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        let inner = bounds.insetBy(dx: Self.inset, dy: Self.inset)
        card.frame = inner.width > 0 && inner.height > 0 ? inner : .zero
        // No larger than half the card: Core Graphics refuses a rounded rect whose corners overlap.
        let radius = max(0, min(Self.radius, inner.width / 2, inner.height / 2))
        card.cornerRadius = radius
        floor.frame = bounds
        let path = CGMutablePath()
        path.addRect(bounds)
        if card.frame != .zero {
            path.addRoundedRect(in: inner, cornerWidth: radius, cornerHeight: radius)
        }
        floor.path = path
        CATransaction.commit()
    }
}

/// The window's split, with a divider that still drags but draws nothing.
///
/// The sidebar's recessed backdrop already marks where it ends. On macOS 27
/// the default divider became a light rule down the full height of the
/// window, titlebar included — a second boundary on top of the first.
final class SeamlessSplitView: NSSplitView {
    override var dividerStyle: NSSplitView.DividerStyle {
        get { .thin }
        set {}
    }
    override var dividerColor: NSColor { .clear }
}

/// The split's controller, whose divider cannot be grabbed: the sidebar is as wide as its rows need
/// (`SidebarHost.holdWidth`, pedido de 10/12/2026), and is only shown or hidden.
final class SeamlessSplitViewController: NSSplitViewController {
    override func splitView(
        _ splitView: NSSplitView, effectiveRect proposedEffectiveRect: NSRect, forDrawnRect drawnRect: NSRect,
        ofDividerAt dividerIndex: Int
    ) -> NSRect {
        .zero
    }
}

/// The rows, observable. Exists so `render` can update the list WITHOUT
/// replacing the hosting controller's rootView — a rootView swap rebuilds
/// the whole view tree, and the rebuilt outline view grabs the keyboard from
/// the terminal every time it happens.
@MainActor
final class SidebarRows: ObservableObject {
    @Published var rows: [SessionSnapshot.SidebarRow] = []
    /// Moves when the footer's account list does: the tabs' "(IA·n)" is read
    /// from it, so the list is drawn again.
    @Published var accountListRevision = 0
    /// Whether the window is the one in use (key). Out of use, the states are
    /// drawn in the resting tones (see `Palette.Resting`).
    @Published var inUse = true
    /// What the rows that must stay whole need: not published, the host reads it.
    let widths = SidebarWidths()
}

/// The sidebar's width each row that must never be cut needs (pedido de 27/11/2026): a workspace's name, a tab's
/// row (pedido de 10/12/2026) and an AI account's line in the footer, measured as SwiftUI lays them out, in the font
/// and zoom of the moment. The sidebar is as wide as the widest of them (`SidebarHost.holdWidth`), up to a third of
/// the screen; past that, the row is cut.
final class SidebarWidths {
    /// Per row: its whole width, and what lies between it and the sidebar's edges.
    private var rows: [String: (whole: CGFloat, around: CGFloat)] = [:]
    private var pending = false
    var changed: (() -> Void)?
    /// The sidebar's width now: a row is measured against the width it is laid out in.
    var sidebarWidth: () -> CGFloat = { 0 }

    /// The widest the sidebar must be for every row to be whole; nil before any row is measured.
    var widest: CGFloat? { rows.values.map { $0.whole + $0.around }.max() }

    /// The row `key` is `ideal` wide whole and was given `given` in the sidebar as it is now. SwiftUI also sizes the
    /// stack it is in by offering it less than the sidebar gives, so what lies around the row is the least seen: it
    /// does not change, and the row's real place is the widest it is offered.
    func note(_ key: String, ideal: CGFloat, given: CGFloat) {
        let around = sidebarWidth() - given
        guard around >= 0 else { return }
        let old = rows[key]
        let row = (whole: ideal, around: min(old?.around ?? around, around))
        rows[key] = row
        guard old.map({ abs(($0.whole + $0.around) - (row.whole + row.around)) > 0.5 }) ?? true else { return }
        Trace.log("sidebar", "linha \(key): precisa \(Int((row.whole + row.around).rounded())) (inteira \(Int(ideal)), em volta \(Int(row.around)))")
        announce()
    }

    func forget(_ key: String) {
        guard rows.removeValue(forKey: key) != nil else { return }
        announce()
    }

    /// Once a turn, after the layout that measured: the host sets its minimum outside SwiftUI's layout.
    private func announce() {
        guard !pending else { return }
        pending = true
        DispatchQueue.main.async { [weak self] in
            self?.pending = false
            self?.changed?()
        }
    }
}

private struct SidebarWidthsKey: EnvironmentKey {
    static let defaultValue: SidebarWidths? = nil
}

extension EnvironmentValues {
    var sidebarWidths: SidebarWidths? {
        get { self[SidebarWidthsKey.self] }
        set { self[SidebarWidthsKey.self] = newValue }
    }
}

/// Lays its one row out as it would anyway, and tells the sidebar how much wider the row would be with every text in
/// it whole: its ideal width, less the width it got.
private struct WholeRow: Layout {
    let key: String
    let widths: SidebarWidths?

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        subviews.first?.sizeThatFits(proposal) ?? .zero
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        guard let row = subviews.first else { return }
        row.place(at: bounds.origin, proposal: ProposedViewSize(bounds.size))
        let ideal = row.sizeThatFits(.unspecified).width
        // SwiftUI also places the row to size it: with no width, with none at all and at its ideal one. The width the
        // sidebar gives is the only other.
        guard let given = proposal.width, given > 0, abs(given - ideal) > 0.5 else { return }
        widths?.note(key, ideal: ideal, given: given)
    }
}

private struct KeptWhole: ViewModifier {
    let key: String
    @Environment(\.sidebarWidths) private var widths

    func body(content: Content) -> some View {
        WholeRow(key: key, widths: widths) { content }
            .onDisappear { widths?.forget(key) }
    }
}

extension View {
    /// A row the sidebar never gets too narrow for: every text in it whole (`SidebarWidths`). `key` names the row
    /// among the others.
    func keptWhole(_ key: String) -> some View { modifier(KeptWhole(key: key)) }
}

/// The full-height sidebar host.
///
/// A default split item would get AppKit's Tahoe sidebar glass; this one owns
/// its backdrop, a card inset and rounded as the Finder's sidebar is but in the
/// terminal's own colours, while the hosted SwiftUI list starts below the
/// traffic lights.
@MainActor
final class SidebarHost: NSViewController {
    let backdropView = FloatingPanelBackdrop()
    private var listTop: NSLayoutConstraint!
    /// The battery and the time, in the sidebar's top row while the menu bar
    /// that carries the system's is out of sight (full screen, or hidden).
    private let battery = BatteryIndicator()
    /// The key right of the time, always: the passwords for the AI (`PasswordKey`); the envelope right of it, the
    /// e-mail accounts the AI sends by.
    private let key = PasswordKey()
    private let mail = PasswordKey.mail()
    private let pairing = PasswordKey.pairing()
    private let microphone = PasswordKey.microphone()
    private var observers: [NSObjectProtocol] = []
    private let hosting: NSHostingController<WorkspaceSidebar>
    private let model = SidebarRows()
    private var lastMinimumSaid = ""

    init(dispatch: @escaping (Intent) -> Void) {
        hosting = NSHostingController(rootView: WorkspaceSidebar(model: model, dispatch: dispatch))
        super.init(nibName: nil, bundle: nil)
        key.onPress = { dispatch(.askPassword) }
        mail.onPress = { dispatch(.askEmail) }
        pairing.onPress = { dispatch(.askPairing) }
        // A row measured short, or with room again: the minimum is set again, in the next layout.
        model.widths.changed = { [weak self] in self?.view.needsLayout = true }
        model.widths.sidebarWidth = { [weak self] in self?.view.bounds.width ?? 0 }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("not supported") }

    /// Equality-guarded: a quiet poll re-renders nothing.
    func render(_ newRows: [SessionSnapshot.SidebarRow], accountListRevision: Int) {
        if accountListRevision != model.accountListRevision { model.accountListRevision = accountListRevision }
        guard newRows != model.rows else { return }
        model.rows = newRows
    }

    override func loadView() {
        let container = NSView()
        backdropView.wantsLayer = true
        backdropView.translatesAutoresizingMaskIntoConstraints = false

        addChild(hosting)
        let content = hosting.view
        content.translatesAutoresizingMaskIntoConstraints = false
        // Cut to the card's bottom corners, so rows scrolled past the bottom stay inside it; the top is the
        // titlebar's, inside the card already. The hosting view's layer is flipped: max-Y is its bottom.
        content.wantsLayer = true
        content.layer?.cornerRadius = FloatingPanelBackdrop.radius
        content.layer?.maskedCorners = [.layerMinXMaxYCorner, .layerMaxXMaxYCorner]
        content.layer?.cornerCurve = .continuous
        content.layer?.masksToBounds = true

        container.addSubview(backdropView)
        container.addSubview(content)
        // Measured off the window rather than taken from the safe-area guide.
        // The guide gives this container nothing — the list began at the very
        // top of the sidebar and its first row sat behind the traffic lights
        // — and the titlebar is the only thing that knows how tall it is.
        listTop = content.topAnchor.constraint(equalTo: container.topAnchor, constant: 52)
        NSLayoutConstraint.activate([
            backdropView.leadingAnchor.constraint(equalTo: container.leadingAnchor),
            backdropView.trailingAnchor.constraint(equalTo: container.trailingAnchor),
            backdropView.topAnchor.constraint(equalTo: container.topAnchor),
            backdropView.bottomAnchor.constraint(equalTo: container.bottomAnchor),
            // Inside the card, so the rows' pills and the footer stay off its rim.
            content.leadingAnchor.constraint(equalTo: container.leadingAnchor, constant: FloatingPanelBackdrop.inset),
            content.trailingAnchor.constraint(equalTo: container.trailingAnchor, constant: -FloatingPanelBackdrop.inset),
            listTop,
            content.bottomAnchor.constraint(equalTo: container.bottomAnchor, constant: -FloatingPanelBackdrop.inset),
        ])
        battery.isHidden = true
        container.addSubview(battery)
        key.isHidden = true
        container.addSubview(key)
        mail.isHidden = true
        container.addSubview(mail)
        pairing.isHidden = true
        container.addSubview(pairing)
        microphone.isHidden = true
        container.addSubview(microphone)
        view = container
        // Whether the menu bar is out of sight changes with full screen, the
        // screen, the space and the system's setting: ask again at each.
        let center = NotificationCenter.default
        let again: (Notification) -> Void = { [weak self] _ in
            MainActor.assumeIsolated { self?.view.needsLayout = true }
        }
        for name in [NSApplication.didChangeScreenParametersNotification,
                     NSWindow.didEnterFullScreenNotification, NSWindow.didExitFullScreenNotification,
                     NSWindow.didChangeScreenNotification, NSWindow.willEnterFullScreenNotification,
                     NSWindow.willExitFullScreenNotification] {
            observers.append(center.addObserver(forName: name, object: nil, queue: .main, using: again))
        }
        observers.append(NSWorkspace.shared.notificationCenter.addObserver(
            forName: NSWorkspace.activeSpaceDidChangeNotification, object: nil, queue: .main, using: again))
        let keyChanged: (Notification) -> Void = { [weak self] note in
            MainActor.assumeIsolated {
                guard let self, let window = self.view.window,
                      (note.object as? NSWindow) === window else { return }
                self.syncInUse()
            }
        }
        for name in [NSWindow.didBecomeKeyNotification, NSWindow.didResignKeyNotification] {
            observers.append(center.addObserver(forName: name, object: nil, queue: .main, using: keyChanged))
        }
    }

    private func syncInUse() {
        let now = view.window?.isKeyWindow ?? true
        if model.inUse != now { model.inUse = now }
    }

    /// The row the battery stands in, in full screen: the tab row's height.
    private static let batteryRow: CGFloat = 34
    /// Past the traffic lights, which come down over the row when the pointer
    /// reaches the top.
    private static let trafficLightsEnd: CGFloat = 84

    /// Between the time and the key.
    private static let keyGap: CGFloat = 8

    /// Where the battery and the keys go: between the zoom, right after the traffic lights (see
    /// `CenteringHost.zoomPlace`), and the sidebar toggle, centred on a row `rowHeight` tall at the top — the battery
    /// with the time where it shows (`showsBattery`), the key and the envelope always, right of the time or where the
    /// battery would be. None where there is no room between the two.
    private func topRow(rowHeight: CGFloat, showsBattery: Bool) -> (battery: NSRect?, key: NSRect?) {
        let toggle = max(4, view.bounds.width - 12 - 26)
        // The zoom right after the traffic lights (CenteringHost.zoomPlace, the same rule), the battery after it.
        let zoomStart = Self.trafficLightsEnd
        let zoomRight = [false, true]
            .map { zoomStart + ZoomControl.width(compact: $0) }
            .first { $0 <= toggle - 6 }
        let cell = showsBattery && battery.isPresent ? NSSize(width: battery.fittingWidth, height: battery.fittingHeight) : nil
        let width = (cell.map { $0.width + Self.keyGap } ?? 0) + PasswordKey.clusterWidth
        var left = (zoomRight ?? zoomStart) + 10
        if left + width > toggle - 10 {
            // No room between the two. In full screen the traffic lights are
            // away, and the row's own corner takes them instead.
            guard view.window?.styleMask.contains(.fullScreen) == true else { return (nil, nil) }
            left = 12
        }
        let top = view.bounds.height - rowHeight
        let batteryFrame = cell.map {
            NSRect(x: left, y: top + ((rowHeight - $0.height) / 2).rounded(), width: $0.width, height: $0.height)
        }
        let keyFrame = NSRect(
            x: batteryFrame.map { $0.maxX + Self.keyGap } ?? left,
            y: top + ((rowHeight - PasswordKey.side) / 2).rounded(),
            width: PasswordKey.side, height: PasswordKey.side)
        return (batteryFrame, keyFrame)
    }

    override func viewDidLayout() {
        super.viewDidLayout()
        guard let window = view.window else { return }
        syncInUse()
        // The titlebar's height, asked of the window: its frame less the part
        // it says is content. Plus a little, so the first row is under the
        // traffic lights rather than against them.
        let titlebar = window.frame.height - window.contentLayoutRect.height
        // Full screen has no titlebar and no traffic lights in the way, until
        // the pointer pulls them down over everything anyway: the list starts
        // at the top, level with the tab row beside it.
        let fullScreen = window.styleMask.contains(.fullScreen)
        let bar = titlebar > 1 ? titlebar : 52
        // In a window the titlebar's own row holds them; in full screen they get
        // a row of their own, as tall as the tab row beside it.
        let menuBarHidden = BatteryIndicator.menuBarHidden(for: window)
        let row = topRow(rowHeight: fullScreen ? Self.batteryRow : bar, showsBattery: menuBarHidden)
        if battery.isHidden != (row.battery == nil) { battery.isHidden = row.battery == nil }
        if let frame = row.battery, battery.frame != frame { battery.frame = frame }
        for (index, control) in [key, mail, pairing, microphone].enumerated() {
            if control.isHidden != (row.key == nil) { control.isHidden = row.key == nil }
            if let frame = row.key?.offsetBy(dx: CGFloat(index) * PasswordKey.step, dy: 0),
               control.frame != frame { control.frame = frame }
        }
        // Never above the card's top edge.
        let wanted = max(FloatingPanelBackdrop.inset + 4, fullScreen
            ? (row.key == nil ? 4 : Self.batteryRow + 4)
            : bar + 4)
        if abs(listTop.constant - wanted) > 0.5 {
            listTop.constant = wanted
        }
        holdWidth(showsBattery: menuBarHidden && battery.isPresent)
    }

    /// The sidebar is the least wide that cuts nothing (pedido de 10/12/2026): its top row (pedido de 17/11/2026: the
    /// traffic lights, the whole zoom, the battery and the time where they show, the key, and the toggle, by the room
    /// rules of `topRow`), and its workspaces' names, tabs and the footer's account lines, whole (`SidebarWidths`), up
    /// to a third of the screen. Held as both the least and the most the split may give it: nobody drags it, and the
    /// terminal beside it gives or takes the difference, never the window.
    private func holdWidth(showsBattery: Bool) {
        guard let item = (parent as? NSSplitViewController)?.splitViewItem(for: self) else { return }
        let zoomEnd = Self.trafficLightsEnd + ZoomControl.width(compact: false)
        let cluster = (showsBattery ? battery.fittingWidth + Self.keyGap : 0) + PasswordKey.clusterWidth
        let topRow = max(200, ceil(zoomEnd + 10 + cluster + 10 + 26 + 12))
        let rows = model.widths.widest.map { ceil($0) } ?? 0
        let widest = MainWindowController.sidebarMaximum(on: view.window?.screen)
        let width = max(topRow, min(rows, widest))
        // What the sidebar tests read: the width held ("mínimo", the word they have always read), and how short the
        // shortest row still is (0 or less: all whole).
        let said = "mínimo \(Int(width)) (topo \(Int(topRow)), linhas \(Int(rows))), largura \(Int(view.bounds.width)), "
            + "falta \(Int(rows - view.bounds.width))"
        if said != lastMinimumSaid {
            lastMinimumSaid = said
            Trace.log("sidebar", said)
        }
        guard item.minimumThickness != width || item.maximumThickness != width else { return }
        // Widening, the most first; narrowing, the least first: the least never above the most.
        if width > item.maximumThickness || item.maximumThickness == NSSplitViewItem.unspecifiedDimension {
            item.maximumThickness = width
            item.minimumThickness = width
        } else {
            item.minimumThickness = width
            item.maximumThickness = width
        }
    }
}
