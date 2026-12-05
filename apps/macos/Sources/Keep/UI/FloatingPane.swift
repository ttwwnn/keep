import AppKit

/// A pane floating over its tab: a bar to move it by — its title, put it away, put it back in the split — over the
/// terminal, a thin frame all round to size it by, a rim and a shadow.
///
/// Where it sits is the daemon's (`PaneFloat`): this view only says where it was let go, and the host puts it where
/// the daemon then says. Nothing here is coloured: the bar wears the terminal's own ground, and the title, being
/// terminal content, the terminal's face.
@MainActor
final class FloatingPaneView: NSView {
    let pane: UInt32
    let surface: TerminalSurfaceView
    static let barHeight: CGFloat = 22
    /// The frame round the terminal, which is also where a press sizes the pane.
    static let edge: CGFloat = 5

    var title: String {
        get { label.stringValue }
        set {
            guard label.stringValue != newValue else { return }
            label.stringValue = newValue
            label.toolTip = newValue
            setAccessibilityLabel("Painel flutuante: \(newValue)")
        }
    }

    /// The pane with the keyboard: its title in full ink, the others resting.
    var isFocused = false {
        didSet { label.textColor = NSColor.white.withAlphaComponent(isFocused ? 0.92 : 0.55) }
    }

    /// Being moved or sized now: the host leaves it where the pointer has it.
    private(set) var isTracking = false
    /// Where it is, in the host's coordinates, while it moves (`final` false) and when it is let go (true).
    var onPlace: ((NSRect, Bool) -> Void)?
    var onMinimize: (() -> Void)?
    var onDock: (() -> Void)?

    private let clip = NSView()
    private let bar = FloatBar()
    private let label = NSTextField(labelWithString: "")
    private lazy var minimizeButton = barButton("minus", tip: "Guardar no canto (⌥⌘M)", action: #selector(minimize))
    private lazy var dockButton = barButton(
        "rectangle.split.2x1", tip: "Voltar para a divisão (⌥⌘↩)", action: #selector(dock))

    init(pane: UInt32, surface: TerminalSurfaceView) {
        self.pane = pane
        self.surface = surface
        super.init(frame: .zero)
        wantsLayer = true
        layer?.shadowColor = NSColor.black.cgColor
        layer?.shadowOpacity = 0.45
        layer?.shadowRadius = 14
        layer?.shadowOffset = CGSize(width: 0, height: -4)

        let ground = GhosttyApp.shared.terminalBackground ?? .black
        clip.wantsLayer = true
        clip.layer?.backgroundColor = ground.blended(withFraction: 0.07, of: .white)?.cgColor ?? ground.cgColor
        clip.layer?.cornerRadius = 8
        clip.layer?.cornerCurve = .continuous
        clip.layer?.masksToBounds = true
        clip.layer?.borderWidth = 1
        clip.layer?.borderColor = NSColor.white.withAlphaComponent(0.16).cgColor
        addSubview(clip)

        label.font = GhosttyApp.shared.terminalFont(size: 11)
        label.textColor = NSColor.white.withAlphaComponent(0.55)
        label.lineBreakMode = .byTruncatingTail
        label.cell?.truncatesLastVisibleLine = true
        bar.addSubview(label)
        bar.addSubview(minimizeButton)
        bar.addSubview(dockButton)
        bar.onDrag = { [weak self] event in self?.track(from: event, sizing: []) }
        clip.addSubview(bar)
        // Placed by hand here (`arrange`). Coming out of a split view it is sized by the layout engine, which, with
        // nothing here to say how big it is, makes it nothing on its next pass: the pane's terminal would be told to
        // shrink to a cell and its screen reflowed a character to a row.
        surface.translatesAutoresizingMaskIntoConstraints = true
        surface.autoresizingMask = []
        clip.addSubview(surface)
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        setAccessibilityIdentifier("floating-pane")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("not supported") }

    private func barButton(_ symbol: String, tip: String, action: Selector) -> NSButton {
        let image = NSImage(systemSymbolName: symbol, accessibilityDescription: tip) ?? NSImage()
        let button = NSButton(image: image, target: self, action: action)
        button.isBordered = false
        button.imagePosition = .imageOnly
        button.contentTintColor = NSColor.white.withAlphaComponent(0.55)
        button.toolTip = tip
        button.setAccessibilityLabel(tip)
        return button
    }

    @objc private func minimize() { onMinimize?() }
    @objc private func dock() { onDock?() }

    /// Its size is set from outside (the host places it, a drag sizes it), and setting a frame lays nothing out: the
    /// bar and the terminal follow at once, or the terminal stays the size it had — none, the first time — and a
    /// click in the middle of the pane reaches nothing.
    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        arrange()
    }

    override func layout() {
        super.layout()
        arrange()
    }

    private func arrange() {
        // Not at no size: the terminal would be told to shrink to a cell, its program would redraw for that, and
        // what it had on screen would be reflowed a character to a row.
        guard bounds.width > 0, bounds.height > 0 else { return }
        clip.frame = bounds
        let edge = Self.edge
        let barHeight = Self.barHeight
        bar.frame = NSRect(x: 0, y: bounds.height - barHeight, width: bounds.width, height: barHeight)
        surface.frame = NSRect(
            x: edge, y: edge, width: max(0, bounds.width - 2 * edge),
            height: max(0, bounds.height - barHeight - edge))
        let button: CGFloat = 20
        dockButton.frame = NSRect(x: bar.bounds.width - edge - button, y: 1, width: button, height: barHeight - 2)
        minimizeButton.frame = dockButton.frame.offsetBy(dx: -button - 2, dy: 0)
        label.frame = NSRect(
            x: edge + 6, y: (barHeight - 15) / 2, width: max(0, minimizeButton.frame.minX - edge - 10), height: 15)
    }

    // MARK: - sizing and moving

    /// The sides of the pane a press takes hold of.
    struct Sides: OptionSet {
        let rawValue: Int
        static let minX = Sides(rawValue: 1)
        static let maxX = Sides(rawValue: 2)
        static let minY = Sides(rawValue: 4)
        static let maxY = Sides(rawValue: 8)
    }

    /// Which sides a press at `point` (in this view) takes hold of; empty inside the frame.
    private func sides(at point: NSPoint) -> Sides {
        let e = Self.edge
        var sides: Sides = []
        if point.x < e { sides.insert(.minX) }
        if point.x > bounds.width - e { sides.insert(.maxX) }
        if point.y < e { sides.insert(.minY) }
        // The top's edge is the bar's own top strip: the rest of the bar moves the pane.
        if point.y > bounds.height - 3 { sides.insert(.maxY) }
        return sides
    }

    override func hitTest(_ point: NSPoint) -> NSView? {
        guard !isHidden, frame.contains(point) else { return nil }
        let local = convert(point, from: superview)
        return sides(at: local).isEmpty ? super.hitTest(point) : self
    }

    override func mouseDown(with event: NSEvent) {
        let sides = sides(at: convert(event.locationInWindow, from: nil))
        guard !sides.isEmpty else { return super.mouseDown(with: event) }
        track(from: event, sizing: sides)
    }

    override func resetCursorRects() {
        let e = Self.edge
        let w = bounds.width, h = bounds.height
        addCursorRect(NSRect(x: 0, y: e, width: e, height: max(0, h - 2 * e)), cursor: .resizeLeftRight)
        addCursorRect(NSRect(x: w - e, y: e, width: e, height: max(0, h - 2 * e)), cursor: .resizeLeftRight)
        addCursorRect(NSRect(x: e, y: 0, width: max(0, w - 2 * e), height: e), cursor: .resizeUpDown)
        addCursorRect(NSRect(x: e, y: h - 3, width: max(0, w - 2 * e), height: 3), cursor: .resizeUpDown)
        for (corner, position) in [
            (NSRect(x: 0, y: 0, width: e, height: e), "bottomLeft"),
            (NSRect(x: w - e, y: 0, width: e, height: e), "bottomRight"),
            (NSRect(x: 0, y: h - e, width: e, height: e), "topLeft"),
            (NSRect(x: w - e, y: h - e, width: e, height: e), "topRight"),
        ] {
            addCursorRect(corner, cursor: Self.cornerCursor(position))
        }
    }

    private static func cornerCursor(_ position: String) -> NSCursor {
        if #available(macOS 15.0, *) {
            let at: NSCursor.FrameResizePosition = switch position {
            case "bottomLeft": .bottomLeft
            case "bottomRight": .bottomRight
            case "topLeft": .topLeft
            default: .topRight
            }
            return NSCursor.frameResize(position: at, directions: .all)
        }
        return .crosshair
    }

    /// Follow the pointer until it is let go: the whole pane with no sides held, those sides otherwise. Inside the
    /// tab always, and never smaller than a tenth of it (`FLOAT_MIN`) nor than its bar and a few rows.
    private func track(from event: NSEvent, sizing sides: Sides) {
        guard let window, let host = superview else { return }
        let start = event.locationInWindow
        let origin = frame
        let bounds = host.bounds
        let least = NSSize(
            width: max(bounds.width * PaneFloat.least / PaneFloat.scale, 160),
            height: max(bounds.height * PaneFloat.least / PaneFloat.scale, Self.barHeight + 48))
        isTracking = true
        defer { isTracking = false }
        window.trackEvents(matching: [.leftMouseDragged, .leftMouseUp], timeout: .infinity, mode: .eventTracking) {
            [weak self] event, stop in
            guard let self, let event else {
                stop.pointee = true
                return
            }
            let dx = event.locationInWindow.x - start.x
            let dy = event.locationInWindow.y - start.y
            var next = origin
            if sides.isEmpty {
                next.origin.x = min(max(bounds.minX, origin.minX + dx), bounds.maxX - origin.width)
                next.origin.y = min(max(bounds.minY, origin.minY + dy), bounds.maxY - origin.height)
            } else {
                if sides.contains(.minX) {
                    let left = min(max(bounds.minX, origin.minX + dx), origin.maxX - least.width)
                    next.origin.x = left
                    next.size.width = origin.maxX - left
                }
                if sides.contains(.maxX) {
                    next.size.width = min(max(least.width, origin.width + dx), bounds.maxX - origin.minX)
                }
                if sides.contains(.minY) {
                    let bottom = min(max(bounds.minY, origin.minY + dy), origin.maxY - least.height)
                    next.origin.y = bottom
                    next.size.height = origin.maxY - bottom
                }
                if sides.contains(.maxY) {
                    next.size.height = min(max(least.height, origin.height + dy), bounds.maxY - origin.minY)
                }
            }
            self.frame = PaneFloat.whole(next)
            let done = event.type == .leftMouseUp
            self.onPlace?(self.frame, done)
            if done {
                self.window?.invalidateCursorRects(for: self)
                stop.pointee = true
            }
        }
    }
}

/// The floating pane's bar: what a press on it moves.
@MainActor
private final class FloatBar: NSView {
    var onDrag: ((NSEvent) -> Void)?
    override func mouseDown(with event: NSEvent) { onDrag?(event) }
    override var mouseDownCanMoveWindow: Bool { false }
}

/// The panes put away, as capsules at the tab's foot — each its title, in the terminal's face — and a click on one
/// shows it again.
@MainActor
final class CapsuleRow: NSView {
    var onOpen: ((UInt32) -> Void)?
    var titles: [UInt32: String] {
        didSet {
            for (pane, button) in buttons { button.label = titles[pane] ?? "Painel \(pane)" }
            needsLayout = true
        }
    }
    private var buttons: [UInt32: CapsuleButton] = [:]
    private let stack = NSStackView()

    init(panes: [UInt32], titles: [UInt32: String]) {
        self.titles = titles
        super.init(frame: .zero)
        stack.orientation = .horizontal
        stack.spacing = 6
        stack.translatesAutoresizingMaskIntoConstraints = false
        addSubview(stack)
        NSLayoutConstraint.activate([
            stack.leadingAnchor.constraint(equalTo: leadingAnchor),
            stack.trailingAnchor.constraint(equalTo: trailingAnchor),
            stack.topAnchor.constraint(equalTo: topAnchor),
            stack.bottomAnchor.constraint(equalTo: bottomAnchor),
        ])
        for pane in panes {
            let button = CapsuleButton(label: titles[pane] ?? "Painel \(pane)")
            button.onPress = { [weak self] in self?.onOpen?(pane) }
            button.setAccessibilityIdentifier("float-capsule-\(pane)")
            buttons[pane] = button
            stack.addArrangedSubview(button)
        }
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        setAccessibilityLabel("Painéis guardados")
        setAccessibilityIdentifier("float-capsules")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("not supported") }

    override var fittingSize: NSSize { stack.fittingSize }
}

/// One pane put away: its title in a capsule; pressed, it is shown again.
@MainActor
private final class CapsuleButton: NSButton {
    var onPress: (() -> Void)?
    var label: String {
        didSet { apply() }
    }

    init(label: String) {
        self.label = label
        super.init(frame: .zero)
        isBordered = false
        wantsLayer = true
        layer?.cornerRadius = 11
        layer?.cornerCurve = .continuous
        layer?.borderWidth = 1
        layer?.borderColor = NSColor.white.withAlphaComponent(0.18).cgColor
        let ground = GhosttyApp.shared.terminalBackground ?? .black
        layer?.backgroundColor = (ground.blended(withFraction: 0.12, of: .white) ?? ground).cgColor
        layer?.shadowColor = NSColor.black.cgColor
        layer?.shadowOpacity = 0.35
        layer?.shadowRadius = 6
        target = self
        action = #selector(pressed)
        apply()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("not supported") }

    @objc private func pressed() { onPress?() }

    private func apply() {
        let shown = label.count > 28 ? String(label.prefix(27)) + "…" : label
        attributedTitle = NSAttributedString(string: shown, attributes: [
            .font: GhosttyApp.shared.terminalFont(size: 11),
            .foregroundColor: NSColor.white.withAlphaComponent(0.85),
        ])
        toolTip = "Mostrar \(label) (⌥⌘M)"
        setAccessibilityLabel("Mostrar o painel \(label)")
        invalidateIntrinsicContentSize()
    }

    override var intrinsicContentSize: NSSize {
        let text = attributedTitle.size()
        return NSSize(width: ceil(text.width) + 24, height: 22)
    }
}
