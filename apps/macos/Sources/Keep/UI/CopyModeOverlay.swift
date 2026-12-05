import AppKit

/// What copy mode draws over the live terminal (`CopyMode`): the selection, the mode's cursor, and in the pane's
/// top right corner a small indicator that says the mode — and the search being typed, or a count.
///
/// Over, not instead of: the terminal keeps drawing itself, colours and all, and the rows here are the ones it has
/// on screen (`top`). Never in the way of the pointer. No hue: the selection and the cursor are the ink of the
/// terminal's own ground, lightened in the dark and darkened in the light.
@MainActor
final class CopyModeOverlay: NSView {
    struct Geometry {
        /// A cell, in points.
        let cell: CGSize
        /// Where the first cell starts, in points from the top left: the window's padding.
        let origin: CGPoint
    }

    var geometry: Geometry?
    var mode: CopyMode? {
        didSet {
            needsDisplay = true
            indicator.stringValue = mode?.status ?? ""
            indicator.setAccessibilityLabel("Modo de cópia: \(mode?.status ?? "")")
            arrange()
        }
    }

    private let plate = NSView()
    private let indicator = NSTextField(labelWithString: "")

    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        plate.wantsLayer = true
        plate.layer?.cornerRadius = 9
        plate.layer?.cornerCurve = .continuous
        plate.layer?.borderWidth = 1
        indicator.font = GhosttyApp.shared.terminalFont(size: 11)
        indicator.setAccessibilityIdentifier("copy-mode-indicator")
        plate.addSubview(indicator)
        addSubview(plate)
        applyInk()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("not supported") }

    override var isFlipped: Bool { true }
    override func hitTest(_ point: NSPoint) -> NSView? { nil }

    /// Light on a dark ground, dark on a light one: the terminal's ground decides.
    private var dark: Bool {
        let ground = (GhosttyApp.shared.terminalBackground ?? .black).usingColorSpace(.sRGB) ?? .black
        return ground.brightnessComponent < 0.55
    }

    private func applyInk() {
        let ink: NSColor = dark ? .white : .black
        let ground = GhosttyApp.shared.terminalBackground ?? .black
        plate.layer?.backgroundColor = (ground.blended(withFraction: 0.14, of: ink) ?? ground).cgColor
        plate.layer?.borderColor = ink.withAlphaComponent(0.22).cgColor
        indicator.textColor = ink.withAlphaComponent(0.85)
    }

    /// Sized with the terminal it is over (autoresizing), which lays nothing out: the indicator follows at once.
    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        arrange()
    }

    override func layout() {
        super.layout()
        arrange()
    }

    private func arrange() {
        let size = indicator.intrinsicContentSize
        let width = min(ceil(size.width) + 16, max(40, bounds.width - 16))
        plate.frame = NSRect(x: bounds.width - width - 8, y: 6, width: width, height: 18)
        indicator.frame = NSRect(x: 8, y: (18 - size.height) / 2, width: width - 16, height: size.height)
    }

    override func draw(_ dirtyRect: NSRect) {
        guard let mode, let geometry else { return }
        let cell = geometry.cell
        let ink: NSColor = dark ? .white : .black
        func rect(row: Int, from: Int, to: Int) -> NSRect {
            NSRect(
                x: geometry.origin.x + CGFloat(from) * cell.width,
                y: geometry.origin.y + CGFloat(row - mode.top) * cell.height,
                width: CGFloat(to - from + 1) * cell.width, height: cell.height)
        }
        let shown = mode.top..<(mode.top + mode.height)
        ink.withAlphaComponent(dark ? 0.26 : 0.18).setFill()
        for span in mode.highlighted() where shown.contains(span.row) {
            rect(row: span.row, from: span.from, to: span.to).fill(using: .sourceOver)
        }
        guard shown.contains(mode.cursor.row) else { return }
        let wide = mode.cell(mode.cursor.row, mode.cursor.col + 1).isEmpty && mode.cursor.col + 1 < mode.columns
        let box = rect(row: mode.cursor.row, from: mode.cursor.col, to: mode.cursor.col + (wide ? 1 : 0))
        ink.withAlphaComponent(0.35).setFill()
        box.fill(using: .sourceOver)
        ink.withAlphaComponent(0.9).setStroke()
        let outline = NSBezierPath(rect: box.insetBy(dx: 0.75, dy: 0.75))
        outline.lineWidth = 1.5
        outline.stroke()
    }
}
