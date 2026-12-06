import CoreGraphics

/// Where a question floating over its window sits (pedido de 05/12/2026: "os modais do keep deve ser possível clicar e
/// arrastar para o lado pra eu conseguir ler o que está por trás"). Let go anywhere, it comes back into the room it
/// has — the screen — moved the least; bigger than the room, its left edge and its top stay in, where the header is
/// taken to move it again. The Windows app's cards keep to the same rule (`sheetPlace.ts`), and the two run the same
/// cases (`apps/windows/src/sheetPlace.cases.json`, tools/sheet-place-test.sh).
enum SheetPlacement {
    /// A span of `length` from `start`, between `low` and `high`: moved the least to lie inside; longer than the room,
    /// the end it is held by (`keepHigh`: the high one) stays in.
    static func fit(_ start: CGFloat, length: CGFloat, low: CGFloat, high: CGFloat, keepHigh: Bool) -> CGFloat {
        guard length <= high - low else { return keepHigh ? high - length : low }
        return min(max(start, low), high - length)
    }

    /// `frame` inside `room`, in AppKit's space, where y grows up: the top is the high edge.
    static func clamp(_ frame: CGRect, within room: CGRect) -> CGRect {
        var inside = frame
        inside.origin.x = fit(frame.minX, length: frame.width, low: room.minX, high: room.maxX, keepHigh: false)
        inside.origin.y = fit(frame.minY, length: frame.height, low: room.minY, high: room.maxY, keepHigh: true)
        return inside
    }

    /// Where one was left, kept for its window: its middle across from the window's left edge, its top down from the
    /// window's top. The next question there, wider or narrower, opens with its middle and its top in the same place,
    /// and a window moved or resized carries the place with it.
    struct Spot: Equatable {
        var middle: CGFloat
        var top: CGFloat

        init(middle: CGFloat, top: CGFloat) {
            self.middle = middle
            self.top = top
        }

        /// Where `frame` is over `window`.
        init(of frame: CGRect, over window: CGRect) {
            middle = frame.midX - window.minX
            top = window.maxY - frame.maxY
        }

        /// A frame of `size` at this spot over `window`, on whole points.
        func frame(_ size: CGSize, over window: CGRect) -> CGRect {
            CGRect(
                x: (window.minX + middle - size.width / 2).rounded(),
                y: (window.maxY - top - size.height).rounded(),
                width: size.width, height: size.height)
        }
    }
}
