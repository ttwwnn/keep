/// Where the keyboard has been in one window, for going back and forward the way a browser does (⌥⌘[ and ⌥⌘]).
///
/// Not the picker's recents. Those are tabs ordered by when each was last entered, and entering one moves it to the
/// front; this is the path itself, with a place on it: going back walks it without rewriting it, and a visit made
/// from somewhere back along it cuts off what lay ahead, as a link followed from a page you went back to does.
///
/// A place is a pane of a tab (`Session.Place`). Places that are gone — a tab or a pane closed — stay on the path and
/// are stepped over, as is the place you are already in. Pure, so the cases the Windows app runs
/// (apps/windows/src/focusHistory.cases.json) run here too (tools/navegacao-test.sh).
struct FocusHistory<Place: Equatable> {
    private(set) var places: [Place] = []
    /// The place the window is at, on the path; -1 before the first visit.
    private(set) var index = -1
    /// How many places are kept: the oldest goes first.
    let limit: Int

    init(limit: Int = 100) { self.limit = max(1, limit) }

    /// The keyboard arrived somewhere. The place it already was at is no visit; going back and arriving at the place
    /// the path says is next is none either, which is how a step taken by `step` records nothing.
    mutating func visit(_ place: Place) {
        if places.indices.contains(index), places[index] == place { return }
        places.removeSubrange((index + 1)...)
        places.append(place)
        if places.count > limit { places.removeFirst(places.count - limit) }
        index = places.count - 1
    }

    /// One step back (-1) or forward (1) from where the window is, over what is gone and over `shown`: the place to go
    /// to, or nil when there is nowhere to go (and nothing changes).
    mutating func step(_ by: Int, from shown: Place?, alive: (Place) -> Bool) -> Place? {
        var at = index + by
        while places.indices.contains(at) {
            let place = places[at]
            if place != shown, alive(place) {
                index = at
                return place
            }
            at += by
        }
        return nil
    }
}
