import CoreGraphics
import Foundation

/// A pane floating over its tab (`keep_proto::Float`), or not: shown over the split, put away as a capsule at the
/// tab's foot, and where, in ten-thousandths of the tab — a share, so it fits whatever window shows it. A pane in
/// the split keeps the frame it last floated in, for the next time.
struct PaneFloat: Hashable {
    enum Mode: UInt8 {
        case none = 0
        case shown = 1
        case minimized = 2
    }

    var mode: Mode = .none
    var x: UInt16 = 0
    var y: UInt16 = 0
    var w: UInt16 = 0
    var h: UInt16 = 0

    /// The whole of the tab, either way (`FLOAT_SCALE`).
    static let scale: Double = 10_000
    /// The least a floating pane may be, either way, of the tab (`FLOAT_MIN`).
    static let least: Double = 1_000

    var floats: Bool { mode != .none }
    /// Never floated: the daemon puts it at its first place (`Float::FIRST`).
    var isUnset: Bool { w == 0 && h == 0 }

    /// The same pane with another mode, its frame kept.
    func with(_ mode: Mode) -> PaneFloat {
        var copy = self
        copy.mode = mode
        return copy
    }

    /// Where it sits in a tab of `size`, top-left origin (flipped): what a view lays out.
    func rect(in size: CGSize) -> CGRect {
        let across = Double(size.width) / Self.scale
        let down = Double(size.height) / Self.scale
        let left = (Double(x) * across).rounded()
        let top = (Double(y) * down).rounded()
        let width = (Double(w) * across).rounded()
        let height = (Double(h) * down).rounded()
        return CGRect(x: left, y: top, width: width, height: height)
    }

    /// A frame dragged or sized in a tab of `size`, top-left origin, kept inside the tab and no smaller than the
    /// least, as the daemon keeps it (`Float::fitted`).
    static func frame(_ rect: CGRect, in size: CGSize, mode: Mode) -> PaneFloat {
        guard size.width > 0, size.height > 0 else { return PaneFloat(mode: mode) }
        func share(_ v: CGFloat, of whole: CGFloat) -> Double { Double(v / whole) * scale }
        let w = min(max(share(rect.width, of: size.width), least), scale)
        let h = min(max(share(rect.height, of: size.height), least), scale)
        let x = min(max(share(rect.minX, of: size.width), 0), scale - w)
        let y = min(max(share(rect.minY, of: size.height), 0), scale - h)
        return PaneFloat(
            mode: mode, x: UInt16(x.rounded()), y: UInt16(y.rounded()),
            w: UInt16(w.rounded()), h: UInt16(h.rounded()))
    }

    /// The same, moved to where `rect` sits in a tab of `size` (top-left origin) and not sized: its size as kept, not
    /// as a round trip through whole points would give it back.
    func moved(to rect: CGRect, in size: CGSize) -> PaneFloat {
        let at = Self.frame(rect, in: size, mode: mode)
        let most = UInt16(Self.scale)
        return PaneFloat(mode: mode, x: min(at.x, most - min(w, most)), y: min(at.y, most - min(h, most)), w: w, h: h)
    }

    /// `rect` in whole points, each edge to the nearest: `integral` rounds outward, and a pane moved by a fraction of
    /// a point (a trackpad, a Retina screen) would grow by a point at every move.
    static func whole(_ rect: CGRect) -> CGRect {
        func near(_ v: CGFloat) -> CGFloat { (v + 0.5).rounded(.down) }
        let left = near(rect.minX), bottom = near(rect.minY)
        return CGRect(x: left, y: bottom, width: near(rect.maxX) - left, height: near(rect.maxY) - bottom)
    }
}

/// What a tab shows: its split, and what floats over it.
///
/// The daemon keeps a floating pane's place in the arrangement, so that putting it back is putting it where it was.
/// The split is drawn as if the floating panes had closed, by the daemon's own rule (`rehome` in keepd): the first
/// pane split off one that left takes its place, and the others hang off that heir; a root that floats has its heir
/// drawn as the root.
struct PaneLayout: Hashable {
    /// The split's root and its panes, parents before the panes split off them, as `PaneTree.build` replays them.
    let root: UInt32
    let panes: [PaneState]
    /// Shown over the split, in daemon order.
    let floating: [UInt32]
    /// Put away as capsules at the tab's foot, in daemon order.
    let minimized: [UInt32]

    var tree: PaneTree { PaneTree.build(root: root, panes: panes) }
    /// Every pane in the split, as the tree has them.
    var split: [UInt32] { tree.leaves }

    init(root: UInt32, panes: [PaneState], floats: [UInt32: PaneFloat]) {
        typealias Entry = (id: UInt32, of: UInt32, dir: UInt8)
        let all: [Entry] = [(root, 0, 0)] + panes.map { ($0.tab, $0.splitOf, $0.splitDir) }
        var away = Set(all.map(\.id).filter { floats[$0]?.floats == true })
        // Something stays in the split: the daemon sees to it (`ground`); a list that says otherwise keeps the root.
        if away.count == all.count { away.remove(root) }
        var departed: [UInt32: (of: UInt32, dir: UInt8)] = [:]
        for e in all where away.contains(e.id) { departed[e.id] = (e.of, e.dir) }
        var entries = all.filter { !away.contains($0.id) }

        /// The first pane split off `gone` takes its place; the others hang off it. The heir, if there was one.
        func inherit(_ gone: UInt32, _ parent: UInt32, _ dir: UInt8) -> UInt32? {
            guard let at = entries.firstIndex(where: { $0.of == gone }) else { return nil }
            let heir = entries[at].id
            entries[at].of = parent
            entries[at].dir = dir
            for i in entries.indices where entries[i].of == gone && entries[i].id != heir {
                entries[i].of = heir
            }
            return heir
        }
        // Each departed slot resolved through the others, up to the first pane still in the split.
        var promoted: [UInt32: UInt32] = [:]
        for id in departed.keys.sorted() {
            let own = departed[id]!
            var (parent, dir, top) = (own.of, own.dir, id)
            var hops = departed.count
            while let up = departed[parent], hops > 0 {
                hops -= 1
                top = parent
                (parent, dir) = (up.of, up.dir)
            }
            if parent != 0 {
                _ = inherit(id, parent, dir)
            } else if let heir = promoted[top] {
                _ = inherit(id, heir, own.dir)
            } else if let heir = inherit(id, 0, 0) {
                promoted[top] = heir
            }
        }

        let top = entries.first(where: { $0.of == 0 })?.id ?? root
        // Parents first, as the daemon settles its list: a pane is split off something already there.
        var placed: Set<UInt32> = [top]
        var rest = entries.filter { $0.id != top }
        var ordered: [PaneState] = []
        while !rest.isEmpty {
            let at = rest.firstIndex { e in placed.contains(e.of) || !rest.contains(where: { $0.id == e.of }) } ?? 0
            let e = rest.remove(at: at)
            placed.insert(e.id)
            ordered.append(PaneState(tab: e.id, splitOf: e.of, splitDir: e.dir))
        }
        self.root = top
        self.panes = ordered
        floating = all.map(\.id).filter { away.contains($0) && floats[$0]?.mode == .shown }
        minimized = all.map(\.id).filter { away.contains($0) && floats[$0]?.mode == .minimized }
    }

    /// The pane ⌥⌘M acts on: the focused one if it floats; else the first shown over the split, put away; else the
    /// last put away, shown again. Nil when nothing floats.
    func minimizeTarget(focused: UInt32) -> UInt32? {
        if floating.contains(focused) || minimized.contains(focused) { return focused }
        return floating.first ?? minimized.last
    }
}
