// Where a question floating over its window goes when let go (apps/macos/Sources/Keep/Model/SheetPlacement.swift,
// compiled on its own by tools/sheet-place-test.sh), through the cases the Windows app's sheetPlace.test.ts runs too
// (apps/windows/src/sheetPlace.cases.json), and then what only the Mac keeps: the place left, over its window.
import CoreGraphics
import Foundation

var failures = 0, cases = 0
func check(_ ok: Bool, _ name: String, _ detail: @autoclosure () -> String = "") {
    cases += 1
    if ok { print("ok    \(name)") } else { failures += 1; print("FAIL  \(name) \(detail())") }
}

let path = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "apps/windows/src/sheetPlace.cases.json"
guard let data = FileManager.default.contents(atPath: path),
      let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
      let list = root["cases"] as? [[String: Any]]
else {
    print("FAIL  could not read \(path)")
    exit(1)
}

/// A rect of the cases, y growing down, turned over into AppKit's space, y growing up (about the line y = 0).
func upright(_ r: [Double]) -> CGRect {
    CGRect(x: r[0], y: -(r[1] + r[3]), width: r[2], height: r[3])
}

for item in list {
    guard let name = item["name"] as? String,
          let room = item["room"] as? [Double], let frame = item["frame"] as? [Double], let at = item["at"] as? [Double]
    else {
        check(false, "a case that reads", "\(item)")
        continue
    }
    let placed = SheetPlacement.clamp(upright(frame), within: upright(room))
    // Back to y growing down: the top of the frame placed.
    let got = [Double(placed.minX), Double(-placed.maxY)]
    check(got == at && placed.size == upright(frame).size, name, "at \(got), wanted \(at), size \(placed.size)")
}

// The place left, over its window: the same place back, for the same size and for another.
let window = CGRect(x: 200, y: 100, width: 1200, height: 800)
let left = CGRect(x: 900, y: 450, width: 300, height: 200)
let spot = SheetPlacement.Spot(of: left, over: window)
check(spot == SheetPlacement.Spot(middle: 850, top: 250), "the place is the middle across and the top down", "\(spot)")
check(spot.frame(left.size, over: window) == left, "the same size opens where it was left",
      "\(spot.frame(left.size, over: window))")
let wider = spot.frame(CGSize(width: 500, height: 100), over: window)
check(wider.midX == left.midX && wider.maxY == left.maxY, "a wider one opens with the same middle and the same top",
      "\(wider)")
let moved = spot.frame(left.size, over: window.offsetBy(dx: -150, dy: 60))
check(moved == left.offsetBy(dx: -150, dy: 60), "a window moved carries the place with it", "\(moved)")

print("\n\(cases - failures)/\(cases) passed")
exit(failures == 0 ? 0 : 1)
