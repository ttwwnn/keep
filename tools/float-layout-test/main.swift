// What a tab with floating panes shows (apps/macos/Sources/Keep/Model/PaneLayout.swift, compiled on its own with
// PaneState and PaneTree taken out of Model/Snapshots.swift by tools/float-layout-test.sh). What is asked:
//   - the split is the tab's arrangement with the floating panes taken out by the daemon's rule: the first pane
//     split off one that left takes its place, the rest hang off it, a chain of them resolved through;
//   - a root that floats has its heir drawn as the root, and the tab never floats whole;
//   - which panes are shown and which put away, and which one ⌥⌘M acts on;
//   - a frame dragged anywhere comes back inside the tab and no smaller than the least.
import Foundation

var failures = 0, cases = 0
func check(_ ok: Bool, _ name: String, _ detail: @autoclosure () -> String = "") {
    cases += 1
    if ok { print("ok    \(name)") } else { failures += 1; print("FAIL  \(name) \(detail())") }
}

func pane(_ tab: UInt32, _ of: UInt32, _ dir: UInt8) -> PaneState { PaneState(tab: tab, splitOf: of, splitDir: dir) }
let shown = PaneFloat(mode: .shown, x: 1_000, y: 1_000, w: 5_000, h: 5_000)
let away = PaneFloat(mode: .minimized, x: 1_000, y: 1_000, w: 5_000, h: 5_000)
let resting = PaneFloat(mode: .none, x: 1_000, y: 1_000, w: 5_000, h: 5_000)

// Nothing floats: the arrangement as it is, a frame kept in the split included.
let plain = [pane(2, 1, 1), pane(3, 2, 2)]
let l0 = PaneLayout(root: 1, panes: plain, floats: [2: resting])
check(l0.root == 1 && l0.panes == plain && l0.floating.isEmpty && l0.minimized.isEmpty, "nothing floats", "\(l0)")
check(l0.tree == PaneTree.build(root: 1, panes: plain), "the same tree as without floats")

// A pane with a pane of its own floats: that one takes its place, on its side.
let l1 = PaneLayout(root: 1, panes: plain, floats: [2: shown])
check(l1.root == 1 && l1.panes == [pane(3, 1, 1)], "the heir takes the floating pane's place", "\(l1.panes)")
check(l1.floating == [2] && l1.minimized.isEmpty, "the pane is shown over the split")
check(l1.split == [1, 3], "the split holds what stayed", "\(l1.split)")

// The root floats: its heir is drawn as the root, with what hung off it.
let l2 = PaneLayout(root: 1, panes: [pane(2, 1, 1), pane(3, 2, 2), pane(4, 1, 2)], floats: [1: shown])
check(l2.root == 2, "the root's heir is the split's root", "\(l2.root)")
check(Set(l2.panes) == Set([pane(3, 2, 2), pane(4, 2, 2)]), "the root's other panes hang off the heir", "\(l2.panes)")
check(l2.floating == [1], "the root floats")

// A chain floats at once: resolved through, up to the first pane still there.
let chain = [pane(2, 1, 1), pane(3, 2, 2), pane(4, 3, 1)]
let l3 = PaneLayout(root: 1, panes: chain, floats: [2: shown, 3: away])
check(l3.root == 1 && l3.panes == [pane(4, 1, 1)], "a chain of floating panes is resolved through", "\(l3.panes)")
check(l3.floating == [2] && l3.minimized == [3], "shown and put away told apart")

// Two siblings of a floating pane: the oldest is the heir, the other hangs off it with its own side.
let l4 = PaneLayout(root: 1, panes: [pane(2, 1, 1), pane(3, 2, 2), pane(4, 2, 1)], floats: [2: shown])
check(l4.panes == [pane(3, 1, 1), pane(4, 3, 1)], "the oldest pane is the heir", "\(l4.panes)")

// Parents before the panes split off them, whatever order the heirs came out in.
let l5 = PaneLayout(root: 1, panes: [pane(5, 1, 1), pane(2, 5, 2), pane(3, 2, 1)], floats: [5: shown])
check(l5.panes.first?.tab == 2 && l5.tree.leaves.sorted() == [1, 2, 3], "parents first", "\(l5.panes)")

// Never the whole tab: a list that says so keeps the root in the split.
let l6 = PaneLayout(root: 1, panes: [pane(2, 1, 1)], floats: [1: shown, 2: away])
check(l6.root == 1 && l6.panes.isEmpty && l6.minimized == [2] && l6.floating.isEmpty, "the tab never floats whole",
      "\(l6)")

// Which pane ⌥⌘M acts on.
let l7 = PaneLayout(root: 1, panes: [pane(2, 1, 1), pane(3, 1, 2), pane(4, 1, 1)], floats: [2: away, 3: shown, 4: away])
check(l7.minimizeTarget(focused: 3) == 3, "the focused floating pane")
check(l7.minimizeTarget(focused: 1) == 3, "else the first shown")
check(PaneLayout(root: 1, panes: [pane(2, 1, 1), pane(4, 1, 1)], floats: [2: away, 4: away]).minimizeTarget(focused: 1) == 4,
      "else the last put away")
check(l0.minimizeTarget(focused: 1) == nil, "nothing floats: nothing to act on")

// Frames.
let size = CGSize(width: 1000, height: 500)
let f1 = PaneFloat.frame(CGRect(x: 100, y: 50, width: 500, height: 250), in: size, mode: .shown)
check(f1 == PaneFloat(mode: .shown, x: 1_000, y: 1_000, w: 5_000, h: 5_000), "a frame as a share of the tab", "\(f1)")
check(f1.rect(in: size) == CGRect(x: 100, y: 50, width: 500, height: 250), "and back")
let f2 = PaneFloat.frame(CGRect(x: 900, y: -40, width: 400, height: 10), in: size, mode: .shown)
check(f2.x == 6_000 && f2.y == 0 && f2.w == 4_000 && f2.h == 1_000, "dragged out of the tab: kept inside, at least the least",
      "\(f2)")
check(PaneFloat.frame(.zero, in: .zero, mode: .minimized) == PaneFloat(mode: .minimized), "no tab to measure: unset")

// Dragged by a fraction of a point (a trackpad, a Retina screen): each edge to the nearest point, so a move keeps
// the size to the point; `integral` would grow it by one at every move.
let half = PaneFloat.whole(CGRect(x: 100.5, y: 50.5, width: 500, height: 250))
check(half.size == CGSize(width: 500, height: 250), "moved by half a point, the size stays", "\(half)")
check(PaneFloat.whole(CGRect(x: 10.4, y: 0, width: 100.2, height: 20)) == CGRect(x: 10, y: 0, width: 101, height: 20),
      "sized: each edge to the nearest point")
// Moved, not sized: where it went, and the size as the daemon keeps it — in a tab whose points do not divide into
// ten-thousandths, where a round trip through whole points would not give it back.
let odd = CGSize(width: 955, height: 708)
let kept = PaneFloat(mode: .shown, x: 1_500, y: 1_200, w: 7_000, h: 7_200)
let went = kept.rect(in: odd).offsetBy(dx: -90, dy: 70)
let m1 = kept.moved(to: went, in: odd)
check(m1 == PaneFloat(mode: .shown, x: 555, y: 2_189, w: 7_000, h: 7_200), "moved: where it went, the size as kept",
      "\(m1)")
check(PaneFloat.frame(went, in: odd, mode: .shown).w != 7_000, "where a round trip would not keep it")
check(shown.with(.none) == resting && resting.with(.minimized) == away, "the mode changes, the frame stays")
check(PaneFloat().isUnset && !shown.isUnset, "unset is no size")

print("\(cases - failures)/\(cases) ok")
exit(failures == 0 ? 0 : 1)
