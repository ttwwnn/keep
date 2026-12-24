import SwiftUI
import AppKit

/// The stack of every visited tab's content, all mounted, exactly one
/// visible.
///
/// Mounting is hydration: the first time a tab is presented, its host is
/// built and its surfaces — each a renderer plus a `keep` client process —
/// are borrowed from the pool. From then on the tab's cost of appearing is
/// two `isHidden` flips. Nothing here ever touches a window.
///
/// Mounted is not the same as hydrated. A tab out of sight for long enough
/// has its surfaces let go of (`Hibernation`): the host stays mounted, with
/// its place in the strip, the menu and the search, and gets its surfaces
/// back the next time it is presented — the same path as the first time.
@MainActor
final class TabContentContainer: NSView {
    /// Which window this container is in. Carried so the surfaces it mounts
    /// are borrowed in this window's name and not another's.
    var windowID: WindowID = .first

    private(set) var hosts: [TabID: TabHostView] = [:]
    private(set) var visibleTab: TabID?

    /// When each tab was last put on screen here, on a clock shared by every
    /// window, so that "least recently used" can be asked across them.
    private(set) var shownAt: [TabID: UInt64] = [:]

    /// A pane is being carried. Nothing is let go of meanwhile: the drag can
    /// spring tabs open and land on any of them.
    private(set) var isCarrying = false

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        Hibernation.shared.register(self)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("not supported") }

    /// A pane took the keyboard. Wired by the controller into an intent, so
    /// which pane has focus stays a model fact rather than something the UI
    /// is asked for later.
    var onPaneFocus: ((TabID, UInt32) -> Void)?
    /// The person has the tab in front, and it waits: since when, and whether its last message asks something.
    var onWaitRead: ((TabID, UInt64, Bool) -> Void)?
    /// A pane's program renamed itself.
    var onPaneTitle: ((TabID, UInt32, String) -> Void)?
    var onPaneDrop: ((TabID, UInt32, UInt32, Intent.DropSide) -> Void)?
    var onPaneDetach: ((TabID, UInt32) -> Void)?
    /// A floating pane was moved, sized, put away, shown again or put back in the split from its own bar.
    var onFloatPlace: ((TabID, UInt32, PaneFloat) -> Void)?
    /// Where the pointer is while a pane is being carried, in window
    /// coordinates, and nil when it is put down. The controller answers this
    /// by springing open whatever tab is hovered.
    var onCarryOver: ((NSPoint?) -> Void)?
    /// Which tab the pointer is over in the strip, asked of the controller
    /// because the strip is not this view's to know about.
    var tabUnderPointer: ((NSPoint) -> TabID?)?

    /// What is being carried, shown under the pointer while it is.
    private var card: PaneCard?

    /// Host for a tab, made on first use. Added hidden: presentation order
    /// is the switch pipeline's business.
    func host(for tab: SessionSnapshot.ActiveTab) -> TabHostView {
        if let existing = hosts[tab.id] { return existing }
        let host = TabHostView(id: tab.id, window: windowID)
        host.onPaneFocus = { [weak self] id, pane in self?.onPaneFocus?(id, pane) }
        host.onWaitRead = { [weak self] id, since, asks in self?.onWaitRead?(id, since, asks) }
        host.onPaneTitle = { [weak self] id, pane, title in
            self?.onPaneTitle?(id, pane, title)
        }
        host.onPaneCarry = { [weak self] id, pane, event in
            self?.carry(from: id, pane: pane, beginning: event)
        }
        host.onFloatPlace = { [weak self] id, pane, float in self?.onFloatPlace?(id, pane, float) }
        host.frame = bounds
        host.autoresizingMask = [.width, .height]
        host.isHidden = true
        addSubview(host)
        hosts[tab.id] = host
        Trace.log("mount", "\(tab.id) hosts=\(hosts.count)")
        return host
    }

    // MARK: - carrying a pane between tabs

    /// Run a pane's drag to its end.
    ///
    /// The drag is tracked here rather than by the view that started it,
    /// because springing a tab open mid-drag hides that view — and a view
    /// that is hidden has no business still steering. A nested event loop
    /// belongs to the window, so it survives whatever happens underneath.
    private func carry(from source: TabID, pane: UInt32, beginning event: NSEvent) {
        guard let window else { return }
        let start = event.locationInWindow
        var carrying = false
        isCarrying = true
        defer {
            isCarrying = false
            Hibernation.shared.shown()
        }
        window.trackEvents(
            matching: [.leftMouseDragged, .leftMouseUp],
            timeout: .infinity,
            mode: .eventTracking
        ) { [weak self] event, stop in
            guard let self, let event else {
                stop.pointee = true
                return
            }
            switch event.type {
            case .leftMouseDragged:
                // A press on the handle is not yet a move. Until the pointer
                // has gone somewhere, nothing is picked up and nothing is
                // painted — otherwise a click on the dots would flash a card
                // and a landing strip at somebody who only clicked.
                let travelled = hypot(
                    event.locationInWindow.x - start.x, event.locationInWindow.y - start.y)
                if !carrying {
                    guard travelled > 4 else { return }
                    carrying = true
                    self.card = PaneCard(workspace: source.workspace, pane: pane)
                }
                self.card?.follow(window.convertPoint(toScreen: event.locationInWindow))
                self.carried(source: source, pane: pane, to: event.locationInWindow)
            case .leftMouseUp:
                if carrying {
                    self.dropped(source: source, pane: pane, at: event.locationInWindow)
                }
                self.card?.close()
                self.card = nil
                stop.pointee = true
            default:
                break
            }
        }
    }

    private func carried(source: TabID, pane: UInt32, to windowPoint: NSPoint) {
        onCarryOver?(windowPoint)
        let point = convert(windowPoint, from: nil)
        for host in hosts.values where host.id != visibleTab { host.hideLanding() }
        guard bounds.contains(point), let id = visibleTab, let host = hosts[id] else {
            hosts[visibleTab ?? source]?.hideLanding()
            return
        }
        // Only a pane of the tab you can see is a place to land, and a pane
        // cannot land on itself — but once the drag has crossed into another
        // tab, every pane there is somewhere it could go.
        host.showLanding(at: host.convert(point, from: self), carrying: id == source ? pane : nil)
    }

    private func dropped(source: TabID, pane: UInt32, at windowPoint: NSPoint) {
        onCarryOver?(nil)
        let point = convert(windowPoint, from: nil)
        for host in hosts.values { host.hideLanding() }

        // Where the pointer actually is, in screen terms: `point` only says it
        // is outside this view, which is equally true of the tab strip above
        // it and of somebody else's screen.
        let leftTheWindow = window.map { !$0.frame.contains(NSEvent.mouseLocation) } ?? false

        guard bounds.contains(point) else {
            // Let go over a tab in the strip: put the pane in that tab, beside
            // what is already there. Anywhere else outside is a tab of its own.
            if let over = tabUnderPointer?(windowPoint), over != source,
               let host = hosts[over], let anchor = host.anchorPane {
                onPaneDrop?(source, pane, anchor, .right)
            } else if leftTheWindow {
                // Dropped on another window. The tracking loop belongs to the
                // window the press started in, so there is no way from here to
                // hand the pane to the window under the pointer — and making a
                // new tab in *this* window instead is the worst answer: the
                // pane vanishes from where it was dropped and reappears
                // somewhere nobody was looking. Until a drop can cross, a drag
                // that leaves is a drag that did not happen.
                Trace.log("pane", "drag left the window; nothing moved")
            } else {
                onPaneDetach?(source, pane)
            }
            return
        }
        guard let id = visibleTab, let host = hosts[id] else { return }
        guard let (target, side) = host.showLanding(
            at: host.convert(point, from: self), carrying: id == source ? pane : nil)
        else { return }
        host.hideLanding()
        onPaneDrop?(source, pane, target, side)
    }

    func hide(_ id: TabID) {
        hosts[id]?.isHidden = true
    }

    func markVisible(_ id: TabID) {
        visibleTab = id
        shownAt[id] = Hibernation.shared.tick()
        Hibernation.shared.shown()
        TabRestore.wake(workspace: id.workspace, tab: id.root)
    }

    /// Let go of a hidden tab's surfaces, keeping the host where it is.
    /// Never the one on screen.
    func hibernate(_ id: TabID) {
        guard id != visibleTab, let host = hosts[id] else { return }
        host.hibernate()
    }

    /// A tab the daemon no longer has. The surfaces' lifetime is the pool's
    /// business; this only takes the host out of the hierarchy.
    func unmount(_ id: TabID) {
        guard let host = hosts.removeValue(forKey: id) else { return }
        host.removeFromSuperview()
        shownAt[id] = nil
        if visibleTab == id { visibleTab = nil }
        Trace.log("mount", "unmounted \(id) hosts=\(hosts.count)")
    }
}

/// One tab's pane arrangement, as a tree of nested split views.
///
/// One `NSSplitView` has one orientation, so a flat list of panes forces the
/// whole tab to share whichever direction the first split used — splitting
/// right and then down would silently give you two side-by-side panes. The
/// arrangement is a tree (see `PaneTree`), and it is built as one: each split
/// node becomes its own `NSSplitView` holding two children, which are either
/// surfaces or further splits.
@MainActor
final class TabHostView: NSView {
    let id: TabID
    /// The window this host hangs in, for borrowing surfaces.
    let windowID: WindowID
    private var tree: PaneTree?
    /// The split and what floats over it, as last applied (`PaneLayout`).
    private var layoutShown: PaneLayout?
    /// Where each floating pane sits and what it is called, as last applied.
    private var floats: [UInt32: PaneFloat] = [:]
    private var floatTitles: [UInt32: String] = [:]
    private var focusedPane: UInt32?
    private var splitViews: [NSSplitView] = []
    private var surfaces: [UInt32: TerminalSurfaceView] = [:]
    /// The split's own view: the one surface, or the outermost split view.
    private var splitContent: NSView?
    /// The floating panes, shown or put away (hidden, so their surfaces draw nothing and do not size the tab).
    private var floatViews: [UInt32: FloatingPaneView] = [:]
    /// The capsules of the panes put away, at the tab's foot.
    private var capsules: CapsuleRow?
    /// A floating pane was moved, sized, put away, shown again or put back from its own bar or capsule.
    var onFloatPlace: ((TabID, UInt32, PaneFloat) -> Void)?
    /// The surfaces were let go of. `tree` is kept: it says what to build
    /// again, and where a pane dropped on this tab should hang.
    private(set) var isHibernated = false
    /// Where each divider stood when the surfaces were let go of, as the
    /// near side's share of its split, outermost first: put back when the
    /// same arrangement is built again, rather than halving every split.
    private var restingDividers: [CGFloat] = []
    /// Somebody picked a pane up. The drag itself belongs to the container:
    /// it can cross into another tab, and this view is hidden the moment it
    /// does.
    var onPaneCarry: ((TabID, UInt32, NSEvent) -> Void)?

    /// The paint that says where a carried pane would land.
    private lazy var landing: NSView = {
        let view = LandingView(frame: .zero)
        view.wantsLayer = true
        view.layer?.cornerRadius = 4
        view.layer?.cornerCurve = .continuous
        view.isHidden = true
        addSubview(view)
        return view
    }()

    /// A pane surface took the keyboard; forwarded up with this tab's identity
    /// so a report from a hidden tab cannot be mistaken for the active one's.
    var onPaneFocus: ((TabID, UInt32) -> Void)?
    /// The wait the person has in front of them: since when, and whether it asks something (`AnswerBar.read`).
    var onWaitRead: ((TabID, UInt64, Bool) -> Void)?
    /// Carried up with this tab's identity for the same reason focus is: a
    /// hidden tab renaming itself must not be taken for the active one.
    var onPaneTitle: ((TabID, UInt32, String) -> Void)?

    /// Which way to look for a neighbouring pane.
    enum Direction { case left, right, up, down }

    /// Give the keyboard to the pane beside the one that has it.
    ///
    /// Answered from where the panes are on screen rather than from where
    /// they sit in the tree. The two are not the same question: a pane is the
    /// left child of some split, but what is *to the left of it* may be two
    /// levels up the tree and one across, and the answer changes as splits
    /// nest. Geometry is asked the question that was actually asked.
    @discardableResult
    func moveFocus(_ direction: Direction) -> Bool {
        guard let from = focusedPane, let next = pane(beside: from, going: direction),
              let view = surfaces[next]
        else { return false }
        // Becoming first responder is what tells the model, through the
        // surface's own `onFocusGained` — so nothing is announced twice.
        window?.makeFirstResponder(view)
        return true
    }

    /// Move the divider the focused pane sits against.
    ///
    /// A pane can be inside several splits at once — that is what nesting
    /// them means — and only one of those has a divider that runs the way
    /// this asks. So the tree is walked outward from the pane until a split
    /// facing the right way is found, and it is that one's divider that
    /// moves. Nothing is asked of the daemon: how a tab is divided on screen
    /// is the window's business, and the daemon holds the shells.
    @discardableResult
    func resizeSplit(_ direction: Direction, by amount: CGFloat) -> Bool {
        guard let pane = focusedPane, let view = surfaces[pane] else { return false }
        let wantsVertical = direction == .left || direction == .right
        var node: NSView = view
        while let parent = node.superview {
            defer { node = parent }
            guard let split = parent as? NSSplitView,
                  split.isVertical == wantsVertical,
                  split.arrangedSubviews.count == 2
            else { continue }
            let total = split.isVertical ? split.bounds.width : split.bounds.height
            guard total > 0 else { return false }
            // The divider's position is the near side's extent: the width of
            // the left pane, or the height of the top one.
            let near = split.arrangedSubviews[0]
            let position = split.isVertical ? near.frame.width : near.frame.height
            let step = (direction == .right || direction == .down) ? amount : -amount
            split.setPosition(min(max(0, position + step), total), ofDividerAt: 0)
            return true
        }
        return false
    }

    private func pane(beside origin: UInt32, going direction: Direction) -> UInt32? {
        guard let from = surfaces[origin] else { return nil }
        let source = from.convert(from.bounds, to: self)
        var best: (pane: UInt32, gap: CGFloat, offset: CGFloat)?
        // A pane put away is nowhere on screen to be beside.
        let away = Set(layoutShown?.minimized ?? [])
        for (id, view) in surfaces where id != origin && !away.contains(id) {
            let frame = view.convert(view.bounds, to: self)
            let gap: CGFloat
            let alongside: Bool
            // AppKit's y grows upward, so "down" is toward smaller y.
            switch direction {
            case .left:
                gap = source.minX - frame.maxX
                alongside = frame.minY < source.maxY && frame.maxY > source.minY
            case .right:
                gap = frame.minX - source.maxX
                alongside = frame.minY < source.maxY && frame.maxY > source.minY
            case .down:
                gap = source.minY - frame.maxY
                alongside = frame.minX < source.maxX && frame.maxX > source.minX
            case .up:
                gap = frame.minY - source.maxY
                alongside = frame.minX < source.maxX && frame.maxX > source.minX
            }
            // A divider is a point or two wide, so touching counts as beside.
            guard alongside, gap >= -1 else { continue }
            let offset = abs(frame.midX - source.midX) + abs(frame.midY - source.midY)
            let better = best.map { gap < $0.gap || (gap == $0.gap && offset < $0.offset) } ?? true
            if better { best = (id, gap, offset) }
        }
        return best?.pane
    }

    init(id: TabID, window: WindowID) {
        self.id = id
        self.windowID = window
        super.init(frame: .zero)
        addAnswerBar()
    }

    private var answerBar: NSHostingController<AnswerBar>?
    /// The wait whose questions the bar has now (`AnswerBar.since`).
    private var asking: UInt64?

    /// Esc: the questions on screen go, until the tab waits on others. False with none up, and the key is the program's.
    func dismissAnswers() -> Bool {
        guard let asking, let bar = answerBar, bar.view.frame.height > 0 else { return false }
        bar.rootView.dismissed = asking
        UserDefaults.standard.set(String(asking), forKey: AnswerBar.dismissedKey(id))
        self.asking = nil
        needsLayout = true
        return true
    }

    // The panes are added after the bar and drew over it (21/12/2026: no buttons seen): the bar goes back on top.
    override func didAddSubview(_ subview: NSView) {
        super.didAddSubview(subview)
        if let bar = answerBar?.view, subview !== bar { addSubview(bar, positioned: .above, relativeTo: nil) }
    }

    /// The questions the tab waits on, as buttons between the chat and the AI's input box, as wide as the chat
    /// (pedidos de 21 e 22/12/2026), read only while it is on screen. It floats over the chat's last lines: the box
    /// and what is typed in it stay in sight.
    private func addAnswerBar() {
        let bar = NSHostingController(rootView: AnswerBar(id: id, isShown: { [weak self] in
            guard let self else { return false }
            return !self.isHidden && self.window?.isVisible == true
        }, changed: { [weak self] since in
            self?.asking = since
            self?.needsLayout = true
        }, read: { [weak self] since, asks in
            // On screen behind another app is not read by anyone yet.
            guard let self, !self.isHidden, self.window?.isKeyWindow == true else { return }
            self.onWaitRead?(self.id, since, asks)
        }, type: { [weak self] edit in
            guard let self, let pane = self.focusedPane.flatMap({ self.surfaces[$0] }) ?? self.surfaces.values.first
            else { return }
            pane.typeDictation(edit)
            // The keyboard back on the terminal: Enter there sends.
            pane.window?.makeFirstResponder(pane)
        }, dismissed: UserDefaults.standard.string(forKey: AnswerBar.dismissedKey(id)).flatMap { UInt64($0) }))
        // Never hidden, so its reading keeps running: with nothing to ask it is a line of no height. Its frame is
        // the tab's to set.
        bar.sizingOptions = []
        bar.view.frame = .zero
        addSubview(bar.view)
        answerBar = bar
    }

    /// Over the focused pane, its foot on the top of the AI's box (or 150 points up, with no box to find).
    private func placeAnswerBar() {
        guard let bar = answerBar else { return }
        let pane = focusedPane.flatMap { surfaces[$0] } ?? surfaces.values.first
        guard let pane, !pane.isHidden else { bar.view.frame.size.height = 0; return }
        let area = pane.convert(pane.bounds, to: self)
        let width = max(0, area.width - 24)
        // No height offered: the bar fills what it is offered, and with it all its background covered the whole chat
        // (24/12/2026: "uma máscara preta por trás da caixa de pergunta").
        let fit = bar.sizeThatFits(in: CGSize(width: width, height: 0))
        guard fit.height > 1 else { bar.view.frame = NSRect(x: area.minX, y: area.minY, width: width, height: 0); return }
        let foot = pane.inputBoxTop().map { area.minY + $0 } ?? (area.minY + 150)
        // Whole rows of the chat, so no line shows cut in half above it.
        let row = max(1, pane.cellHeight ?? 1)
        let height = min((fit.height / row).rounded(.up) * row, max(0, area.maxY - foot - 8))
        bar.view.frame = NSRect(x: area.minX + 12, y: foot, width: width, height: height)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("not supported") }

    override func layout() {
        super.layout()
        splitContent?.frame = bounds
        placeFloats()
        placeAnswerBar()
    }

    /// Rebuild the arrangement when its shape changed. Surfaces come from the
    /// pool, so re-parenting one costs nothing: its renderer and its client
    /// process are untouched by moving between split views.
    ///
    /// Returns whether it rebuilt. A rebuild takes the focused surface out of
    /// the responder chain, and AppKit answers that by handing the keyboard
    /// to something of its own choosing — so the caller has to put it back.
    ///
    /// A floating pane that only moved, or a title that changed, moves a view and rebuilds nothing.
    @discardableResult
    func apply(
        root: UInt32, panes: [PaneState], floats: [UInt32: PaneFloat] = [:], titles: [UInt32: String] = [:]
    ) -> Bool {
        let next = PaneLayout(root: root, panes: panes, floats: floats)
        self.floats = floats
        floatTitles = titles
        let sameShape = next.tree == tree && next.floating == layoutShown?.floating
            && next.minimized == layoutShown?.minimized
        guard !sameShape || isHibernated else {
            for (pane, view) in floatViews { view.title = titles[pane] ?? view.title }
            capsules?.titles = titles
            placeFloats()
            return false
        }
        let dividers = isHibernated && sameShape ? restingDividers : []
        rebuild(next, dividers: dividers)
        return true
    }

    /// Build the surfaces of this tab again while it is out of sight: a
    /// kept pane's client asked for one (`Keeper.wake`) — its program is
    /// drawing an image, which only a surface can keep. As showing the tab
    /// would, from the arrangement kept; the clients take the panes over.
    func wake() {
        guard isHibernated, let layoutShown else { return }
        Trace.log("hibernate", "\(id) woken: a kept pane asked for a surface")
        rebuild(layoutShown, dividers: restingDividers)
        for surface in surfaces.values { surface.takeSizeOutOfSight() }
    }

    private func rebuild(_ next: PaneLayout, dividers: [CGFloat]) {
        layoutShown = next
        tree = next.tree
        isHibernated = false
        restingDividers = []

        splitViews.removeAll()
        surfaces.removeAll()
        floatViews.removeAll()
        capsules = nil
        for view in subviews { view.removeFromSuperview() }

        let content = build(next.tree)
        content.frame = bounds
        content.autoresizingMask = [.width, .height]
        addSubview(content)
        splitContent = content

        // Over the split, in daemon order; the ones put away hidden, so their surfaces draw nothing and do not
        // size the tab (a hidden viewer does not vote), with a capsule each at the tab's foot.
        for pane in next.floating + next.minimized {
            // Placed once it is in the window (`placeFloats`, below): a frame given before AppKit has it is undone.
            // Until then it lays nothing out, and its terminal keeps the size it had, never none.
            let view = FloatingPaneView(pane: pane, surface: surface(made: pane))
            view.title = floatTitles[pane] ?? "Painel \(pane)"
            view.isHidden = next.minimized.contains(pane)
            view.onPlace = { [weak self] rect, final in self?.floatMoved(pane, to: rect, final: final) }
            view.onMinimize = { [weak self] in self?.put(pane, .minimized) }
            view.onDock = { [weak self] in self?.put(pane, .none) }
            addSubview(view)
            floatViews[pane] = view
        }
        if !next.minimized.isEmpty {
            let row = CapsuleRow(panes: next.minimized, titles: floatTitles)
            row.onOpen = { [weak self] pane in self?.put(pane, .shown) }
            addSubview(row)
            capsules = row
        }

        // Outermost first, laying out between levels: a nested split has no
        // size of its own until its parent has given it one, and halving zero
        // is how a pane ends up with no height at all.
        layoutSubtreeIfNeeded()
        for (index, split) in splitViews.enumerated() {
            if dividers.indices.contains(index) {
                place(split, at: dividers[index])
            } else {
                equalize(split)
            }
            split.layoutSubtreeIfNeeded()
        }
        placeFloats()
        applyResting()
    }

    // MARK: - floating panes

    /// Every floating pane where its float says, in this tab's size, and the capsules at the foot.
    private func placeFloats() {
        for (pane, view) in floatViews where !view.isTracking && floats[pane] != nil {
            let frame = floatFrame(pane, in: bounds.size)
            if view.frame != frame { view.frame = frame }
        }
        let size = bounds.size
        if let capsules {
            let fit = capsules.fittingSize
            capsules.frame = NSRect(
                x: max(0, size.width - fit.width - 10), y: 10, width: min(fit.width, size.width), height: fit.height)
        }
        traceFloatHits()
    }

    /// For the tests: which view a click in the middle of each floating pane reaches, asked of the window as a
    /// click is.
    private func traceFloatHits() {
        guard Trace.enabled, let window, let content = window.contentView?.superview else { return }
        for (pane, view) in floatViews where !view.isHidden {
            let middle = view.convert(NSPoint(x: view.bounds.midX, y: view.bounds.midY), to: nil)
            let hit = content.hitTest(middle)
            let surface = (hit as? TerminalSurfaceView).map { "surface \($0.tab)" }
            Trace.log("float", "hit \(id)/\(pane) middle → \(surface ?? hit.map { String(describing: type(of: $0)) } ?? "nil") frame=\(view.frame) surface=\(view.surface.frame)")
        }
    }

    /// Where a floating pane sits in a tab of `size`: the float counts from the top, the view from the bottom.
    private func floatFrame(_ pane: UInt32, in size: CGSize) -> NSRect {
        guard let float = floats[pane] else { return .zero }
        let rect = float.rect(in: size)
        return NSRect(x: rect.minX, y: size.height - rect.maxY, width: rect.width, height: rect.height)
    }

    /// A floating pane dragged or sized: where it is now, as the daemon keeps it, said once it is let go.
    private func floatMoved(_ pane: UInt32, to rect: NSRect, final: Bool) {
        guard final, let now = floats[pane] else { return }
        let size = bounds.size
        let flipped = CGRect(x: rect.minX, y: size.height - rect.maxY, width: rect.width, height: rect.height)
        let next = rect.size == floatFrame(pane, in: size).size
            ? now.moved(to: flipped, in: size)
            : PaneFloat.frame(flipped, in: size, mode: now.mode)
        floats[pane] = next
        onFloatPlace?(id, pane, next)
    }

    /// A floating pane put away, shown again or put back in the split from its bar or its capsule.
    private func put(_ pane: UInt32, _ mode: PaneFloat.Mode) {
        guard let now = floats[pane] else { return }
        onFloatPlace?(id, pane, now.with(mode))
    }

    /// The floating panes on screen, front to back: for the tests and the keyboard.
    var floatingPanes: [UInt32] { layoutShown?.floating ?? [] }
    var minimizedPanes: [UInt32] { layoutShown?.minimized ?? [] }

    // MARK: - hibernating

    /// Whether this tab has surfaces to let go of.
    var isHydrated: Bool { !surfaces.isEmpty }

    /// Whether letting go of this tab's surfaces would lose something that
    /// the daemon cannot give back: a selection, a composition under way, or
    /// the keyboard itself.
    var holdsUnsavedState: Bool {
        if surfaces.values.contains(where: \.holdsUnsavedState) { return true }
        if isTakingOver { return true }
        guard let responder = window?.firstResponder else { return false }
        return surfaces.values.contains { $0 === responder }
    }

    /// Whether a pane of this tab is still being taken over from the client
    /// that kept it (`TerminalSurfaceView.isTakingOver`): the tab is not
    /// let go of again until it has been.
    var isTakingOver: Bool {
        surfaces.values.contains(where: \.isTakingOver)
    }

    /// Let go of every surface of the tab, and with them their renderers.
    /// Their `keep` clients keep the panes meanwhile (`Keeper`), and the
    /// shells are the daemon's and are not touched; `apply` builds the
    /// surfaces again from the pool, whose clients take the panes over.
    func hibernate() {
        guard !surfaces.isEmpty else { return }
        let panes = Array(surfaces.keys)
        restingDividers = splitViews.map(share(of:))
        splitViews.removeAll()
        surfaces.removeAll()
        floatViews.removeAll()
        capsules = nil
        splitContent = nil
        for view in subviews { view.removeFromSuperview() }
        isHibernated = true
        for pane in panes {
            // Its program still renames itself, kept by its client: told up
            // with this tab's identity, as the surface's own titles are.
            SurfacePool.shared.hibernate(
                window: windowID, workspace: id.workspace, tab: pane, shownIn: window,
                onTitle: { [weak self] title in
                    guard let self else { return }
                    self.onPaneTitle?(self.id, pane, title)
                },
                onWake: { [weak self] in self?.wake() })
        }
    }

    /// A pane's surface, borrowed from the pool and wired to this tab: focus, title and its handle report up with
    /// this tab's identity; a floating pane's title also goes to its bar.
    private func surface(made tab: UInt32) -> TerminalSurfaceView {
        let surface = SurfacePool.shared.surface(
            window: windowID, workspace: id.workspace, tab: tab)
        // As the pool makes it, which is what a split view sizes: a pane back from floating was placed by hand there
        // (`FloatingPaneView`), and kept so a split would leave it the size it floated at.
        surface.translatesAutoresizingMaskIntoConstraints = false
        surface.onFocusGained = { [weak self] in
            guard let self else { return }
            self.onPaneFocus?(self.id, tab)
        }
        surface.onTitle = { [weak self] title in
            guard let self else { return }
            self.floatViews[tab]?.title = title
            self.onPaneTitle?(self.id, tab, title)
        }
        surface.onGripEvent = { [weak self] event, phase in
            guard let self, phase == .began else { return }
            self.onPaneCarry?(self.id, tab, event)
        }
        surfaces[tab] = surface
        return surface
    }

    private func build(_ node: PaneTree) -> NSView {
        switch node {
        case .leaf(let tab):
            return surface(made: tab)

        case .split(let vertical, let first, let second):
            let split = NSSplitView()
            split.dividerStyle = .thin
            split.isVertical = vertical
            // For the tests, which move a divider through the accessibility
            // tree (tools/axsplit.swift) and tell it from the sidebar's.
            split.setAccessibilityIdentifier("pane-split")
            // Recorded before its children, so `splitViews` runs outermost
            // first — the order the equalizing pass needs.
            splitViews.append(split)
            split.addArrangedSubview(build(first))
            split.addArrangedSubview(build(second))
            return split
        }
    }

    private func equalize(_ split: NSSplitView) {
        place(split, at: 0.5)
    }

    /// Put a split's divider at a share of its length.
    private func place(_ split: NSSplitView, at share: CGFloat) {
        let total = split.isVertical ? split.bounds.width : split.bounds.height
        guard total > 0, split.arrangedSubviews.count == 2 else { return }
        split.setPosition((total * share).rounded(), ofDividerAt: 0)
    }

    /// Where a split's divider stands, as a share of its length.
    private func share(of split: NSSplitView) -> CGFloat {
        let total = split.isVertical ? split.bounds.width : split.bounds.height
        guard total > 0, let near = split.arrangedSubviews.first else { return 0.5 }
        return (split.isVertical ? near.frame.width : near.frame.height) / total
    }

    /// Mark the pane holding the keyboard.
    func setFocusedPane(_ tab: UInt32) {
        guard focusedPane != tab else { return }
        focusedPane = tab
        applyResting()
    }

    /// Step every pane but the one you are in back a little.
    ///
    /// A lone pane is never dimmed: with nothing to tell it apart from, dim
    /// would only mean the window is not in front, which the window says for
    /// itself.
    private func applyResting() {
        let many = surfaces.count > 1
        let split = tree?.leaves ?? []
        for (pane, surface) in surfaces {
            surface.isResting = many && pane != focusedPane
            // Nowhere to go, no handle: a lone pane cannot be rearranged, and
            // taking it out of a tab it is the whole of does nothing. A
            // floating pane is moved by its bar, not carried into the split.
            surface.isDraggable = split.count > 1 && split.contains(pane)
        }
        for (pane, view) in floatViews { view.isFocused = pane == focusedPane }
    }

    // MARK: - carrying a pane

    /// Paint where a pane would land, and say where that is.
    ///
    /// `carrying` names the pane being moved when it belongs to this tab, so
    /// it is not offered as its own destination. Dragging in from another tab
    /// passes nil: every pane here is somewhere it could go.
    @discardableResult
    func showLanding(at point: NSPoint, carrying pane: UInt32?) -> (UInt32, Intent.DropSide)? {
        addSubview(landing, positioned: .above, relativeTo: nil)
        guard let (target, side) = drop(at: point, carrying: pane),
              let other = surfaces.first(where: { $0.value === target })?.key
        else {
            landing.isHidden = true
            return nil
        }
        landing.layer?.backgroundColor = NSColor.controlAccentColor
            .withAlphaComponent(0.28).cgColor
        landing.frame = paint(side, over: target)
        landing.isHidden = false
        return (other, side)
    }

    func hideLanding() {
        landing.isHidden = true
    }

    /// Which pane is under the point, and which of its sides was aimed at.
    ///
    /// Nil when the point is over the pane being carried, or over nothing:
    /// dropping a pane on itself is not a move, and neither is dropping it on
    /// a divider.
    private func drop(
        at point: NSPoint, carrying pane: UInt32?
    ) -> (TerminalSurfaceView, Intent.DropSide)? {
        // Only the split is a place to land: what floats is moved by its bar.
        let split = Set(tree?.leaves ?? [])
        for (id, surface) in surfaces where id != pane && split.contains(id) {
            let local = surface.convert(point, from: self)
            guard surface.bounds.contains(local) else { continue }
            let edge: CGFloat = 0.3
            let x = local.x / max(1, surface.bounds.width)
            let y = local.y / max(1, surface.bounds.height)
            let side: Intent.DropSide
            if x < edge {
                side = .left
            } else if x > 1 - edge {
                side = .right
            } else if y < edge {
                // Not flipped: the origin is the bottom.
                side = .bottom
            } else if y > 1 - edge {
                side = .top
            } else {
                side = .onto
            }
            return (surface, side)
        }
        return nil
    }

    /// The half of the target the pane would take, or all of it for a trade.
    private func paint(_ side: Intent.DropSide, over target: NSView) -> NSRect {
        let frame = convert(target.bounds, from: target)
        switch side {
        case .onto: return frame.insetBy(dx: 2, dy: 2)
        case .left: return NSRect(
            x: frame.minX, y: frame.minY, width: frame.width / 2, height: frame.height)
        case .right: return NSRect(
            x: frame.midX, y: frame.minY, width: frame.width / 2, height: frame.height)
        case .top: return NSRect(
            x: frame.minX, y: frame.midY, width: frame.width, height: frame.height / 2)
        case .bottom: return NSRect(
            x: frame.minX, y: frame.minY, width: frame.width, height: frame.height / 2)
        }
    }

    /// A pane to hang something off when a drop names the tab and not a
    /// place in it: the one with the keyboard, or the root.
    var anchorPane: UInt32? {
        // The panes of the split, drawn or not (asleep): a drop on the tab in
        // the strip lands here whether or not anything is drawn, and never on
        // what floats.
        let panes = tree?.leaves ?? []
        if let focusedPane, panes.contains(focusedPane) { return focusedPane }
        return panes.contains(id.root) ? id.root : panes.first
    }

    func surface(for tab: UInt32) -> TerminalSurfaceView? {
        surfaces[tab]
    }

    var paneSurfaces: [TerminalSurfaceView] { Array(surfaces.values) }
}

/// The landing paint never takes a click: it sits over terminals.
private final class LandingView: NSView {
    override func hitTest(_ point: NSPoint) -> NSView? { nil }
}

/// The pane you are carrying, as a card under the pointer.
///
/// It shows the pane's text rather than a picture of it. A terminal is drawn
/// by Metal, and a Metal layer cannot be read back into an image — the only
/// way to photograph one is to photograph the screen, which would put this
/// app behind a screen-recording prompt for the sake of a drag. The daemon
/// already holds every tab's text, so the card asks it.
@MainActor
final class PaneCard {
    private let window: NSWindow
    private static let size = NSSize(width: 300, height: 190)

    init(workspace: String, pane: UInt32) {
        let background = GhosttyApp.shared.terminalBackground ?? .black
        let text = (try? Daemon.preview(workspace: workspace, tab: pane)) ?? ""
        // The screen, not the history: a card is a reminder of what you
        // picked up, and the last lines are what you were looking at.
        let lines = text.split(separator: "\n", omittingEmptySubsequences: false).suffix(26)

        let body = NSTextField(labelWithString: lines.joined(separator: "\n"))
        body.font = GhosttyApp.shared.terminalFont(size: 7)
        body.textColor = NSColor.white.withAlphaComponent(0.75)
        body.maximumNumberOfLines = 0
        body.lineBreakMode = .byClipping
        body.translatesAutoresizingMaskIntoConstraints = false

        let card = NSView(frame: NSRect(origin: .zero, size: Self.size))
        card.wantsLayer = true
        card.layer?.backgroundColor = background.cgColor
        card.layer?.cornerRadius = 8
        card.layer?.cornerCurve = .continuous
        card.layer?.borderWidth = 1
        card.layer?.borderColor = NSColor.white.withAlphaComponent(0.18).cgColor
        card.layer?.masksToBounds = true
        card.addSubview(body)
        NSLayoutConstraint.activate([
            body.leadingAnchor.constraint(equalTo: card.leadingAnchor, constant: 8),
            body.trailingAnchor.constraint(lessThanOrEqualTo: card.trailingAnchor, constant: -8),
            body.topAnchor.constraint(equalTo: card.topAnchor, constant: 8),
        ])

        window = NSWindow(
            contentRect: NSRect(origin: .zero, size: Self.size),
            styleMask: [.borderless],
            backing: .buffered,
            defer: false)
        window.contentView = card
        window.isOpaque = false
        window.backgroundColor = .clear
        window.hasShadow = true
        window.level = .floating
        // It follows the pointer; it must never be in the way of it.
        window.ignoresMouseEvents = true
        window.alphaValue = 0.92
        window.orderFront(nil)
    }

    /// Held below and right of the pointer, out from under it, the way a
    /// dragged thing hangs off the hand carrying it.
    func follow(_ screenPoint: NSPoint) {
        window.setFrameOrigin(NSPoint(
            x: (screenPoint.x - 24).rounded(),
            y: (screenPoint.y - Self.size.height + 16).rounded()))
    }

    func close() {
        window.orderOut(nil)
    }
}

/// The written questions of a tab that waits for the person, each option a button: one question answers on the click,
/// several on «Responder» once each has its choice. What is sent is what the phone sends (`WrittenQuestion.answer`).
struct AnswerBar: View {
    let id: TabID
    let isShown: () -> Bool
    /// The questions came or went (the wait they are of, nil with none): the tab places the bar again.
    let changed: (UInt64?) -> Void
    /// The wait as just read: since when, and whether it asks something.
    let read: (UInt64, Bool) -> Void
    /// Writes into the AI's box, as dictation does: backspaces over what the bar wrote before, then the new answer.
    let type: (DictationText.Edit) -> Void
    /// The wait the person sent away with Esc: gone for good, a Keep opened again included.
    var dismissed: UInt64?
    nonisolated static func dismissedKey(_ id: TabID) -> String { "dismissedAnswers.\(id.workspace)/\(id.root)" }
    @State private var since: UInt64?
    @State private var questions: [WrittenQuestion] = []
    @State private var chosen: [Int: Int] = [:]
    /// What the bar wrote in the box, to take back when the choice changes.
    @State private var typed = ""

    var body: some View {
        Group {
            if !questions.isEmpty, since != dismissed {
                // The frame is whole rows tall: the panel sits on its foot, on the AI's box, and the rest is the
                // terminal's own background, so no line shows cut in half above it (22/12/2026: "tá cobrindo uma parte
                // dos textos").
                panel
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottom)
                    .background(Color(nsColor: GhosttyApp.shared.terminalBackground ?? .windowBackgroundColor))
                    .clipped()
            }
        }
        .task(id: id) {
            while !Task.isCancelled {
                if isShown() {
                    let read = await Task.detached(priority: .utility) { [id] in AnswerBar.read(id) }.value
                    let asked = read.flatMap { $0.questions.isEmpty ? nil : $0 }
                    if asked?.since != since { chosen = [:]; typed = "" }
                    since = asked?.since
                    questions = asked?.questions ?? []
                    changed(since)
                    if let read { self.read(read.since, asked != nil) }
                }
                try? await Task.sleep(for: .seconds(4))
            }
        }
    }

    /// The chat's own letters (pedido de 22/12/2026: "as letras devem ter o mesmo tamanho das letras do chat").
    private var chat: Font { Font(GhosttyApp.shared.terminalFont()) }

    private var panel: some View {
        VStack(alignment: .leading, spacing: 8) {
            ForEach(Array(questions.enumerated()), id: \.offset) { index, q in
                VStack(alignment: .leading, spacing: 5) {
                    Text([q.title, q.text].filter { !$0.isEmpty }.joined(separator: ": "))
                        .font(chat.bold())
                        .fixedSize(horizontal: false, vertical: true)
                    ForEach(Array(q.options.enumerated()), id: \.offset) { choice, option in
                        let picked = chosen[index] == choice
                        Button { pick(index, choice) } label: {
                            // Name and effect on one line, as the message writes them: the bar stays short.
                            (Text(option.name + (option.recommended ? " (recomendado)" : ""))
                                .font(chat.bold())
                                + Text(option.effect.isEmpty ? "" : "  \(option.effect)")
                                .font(chat)
                                .foregroundColor(picked ? .primary : .secondary))
                                .lineLimit(2)
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .padding(.horizontal, 10)
                                .padding(.vertical, 5)
                                .background(
                                    RoundedRectangle(cornerRadius: 6, style: .continuous)
                                        .fill(picked ? Color.blue.opacity(0.55) : Color.primary.opacity(0.07))
                                )
                                .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel("\(option.name)\(option.recommended ? ", recomendado" : ""). \(option.effect)")
                        .accessibilityAddTraits(picked ? .isSelected : [])
                    }
                }
            }
            Text(chosen.isEmpty ? "Escolha e envie com Enter na caixa do Claude. Esc fecha." : "Enter na caixa do Claude envia; dá para completar o texto lá. Esc fecha.")
                .font(chat)
                .foregroundStyle(.secondary)
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 10)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color(nsColor: GhosttyApp.shared.terminalBackground ?? .windowBackgroundColor),
                    in: RoundedRectangle(cornerRadius: 8, style: .continuous))
        .overlay { RoundedRectangle(cornerRadius: 8, style: .continuous).stroke(Color(nsColor: .systemOrange), lineWidth: 2) }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Perguntas desta aba")
    }

    /// A click picks, in blue, and writes the answer in the AI's box; nothing is sent until Enter there (pedido de
    /// 22/12/2026: a click by mistake had answered). Another click changes what was written.
    private func pick(_ question: Int, _ choice: Int) {
        chosen[question] = choice
        // One line: a newline typed in the box would send it.
        let text = WrittenQuestion.answer(questions, chosen: chosen).replacingOccurrences(of: "\n", with: "; ")
        type(DictationText.Edit(erase: typed.count, type: text))
        typed = text
    }

    /// The declared wait and its questions, none when it wrote none; nil when the tab does not wait.
    nonisolated static func read(_ id: TabID) -> (since: UInt64, questions: [WrittenQuestion])? {
        guard let answer = TabRestore.waiting(workspace: id.workspace, tab: id.root),
              let wait = answer["espera"] as? [String: Any],
              let since = (wait["desde"] as? NSNumber)?.uint64Value,
              let message = answer["mensagem"] as? String
        else { return nil }
        return (since, WrittenQuestion.of(message))
    }
}
