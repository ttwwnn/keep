// What is news for a notification (TabEvent in Model/Snapshots.swift, extracted and compiled on its own by
// tools/notify-test.sh): a turn that ended, a question that came up, what a tab said about itself, and the same news
// about the same tab only once in a while.
import Foundation

var failures = 0, cases = 0
func check(_ ok: Bool, _ name: String, _ detail: @autoclosure () -> String = "") {
    cases += 1
    if ok { print("ok    \(name)") } else { failures += 1; print("FAIL  \(name) \(detail())") }
}

let a = TabID(workspace: "w", root: 1)
let b = TabID(workspace: "w", root: 2)
let c = TabID(workspace: "v", root: 1)

func kinds(_ events: [TabEvent]) -> [String] { events.map { "\($0.tab) \($0.kind)" } }

// Turns.
check(TabEvent.turns(from: [a: .working], to: [a: .done]) == [TabEvent(tab: a, kind: .turnEnded)],
      "a turn at work that is over: news")
check(TabEvent.turns(from: [a: .waitingForWorkflow], to: [a: .done]) == [TabEvent(tab: a, kind: .turnEnded)],
      "a turn waiting on its workflow that is over: news")
check(TabEvent.turns(from: [a: .working], to: [a: .waitingForYou]) == [TabEvent(tab: a, kind: .waitingForYou)],
      "a question that came up: news")
check(TabEvent.turns(from: [a: .done], to: [a: .waitingForYou]) == [TabEvent(tab: a, kind: .waitingForYou)],
      "a question after a finished turn: news")
check(TabEvent.turns(from: [:], to: [a: .done, b: .waitingForYou]).isEmpty,
      "tabs read for the first time (the app starting): nothing", "\(kinds(TabEvent.turns(from: [:], to: [a: .done])))")
check(TabEvent.turns(from: [a: .done], to: [a: .done]).isEmpty, "the same turn read twice: nothing")
check(TabEvent.turns(from: [a: .waitingForYou], to: [a: .waitingForYou]).isEmpty, "the same question read twice: nothing")
check(TabEvent.turns(from: [a: .waitingForYou], to: [a: .done]).isEmpty,
      "a question answered or put away straight to over: the person was there")
check(TabEvent.turns(from: [a: .done], to: [a: .working]).isEmpty, "a turn starting: nothing")
check(TabEvent.turns(from: [a: .working], to: [a: .waitingForWorkflow]).isEmpty,
      "a turn handing work off: not over yet")
check(kinds(TabEvent.turns(from: [a: .working, b: .working, c: .working], to: [a: .done, b: .waitingForYou, c: .done]))
      == ["v/1 turnEnded", "w/1 turnEnded", "w/2 waitingForYou"],
      "several at once, in a steady order")

// What the tabs said about themselves.
let t0 = Date(timeIntervalSince1970: 1_000)
let t1 = Date(timeIntervalSince1970: 2_000)
check(TabEvent.said(from: [:], to: [a: (.done, t0)]) == [TabEvent(tab: a, kind: .finished)],
      "a tab that says it is done: news, with nothing said before")
check(TabEvent.said(from: [a: (.working, t0)], to: [a: (.waitingForYou, t1)]) == [TabEvent(tab: a, kind: .waitingForYou)],
      "a tab that says it is blocked: news")
check(TabEvent.said(from: [a: (.done, t0)], to: [a: (.done, t0)]).isEmpty, "the same done read twice: nothing")
check(TabEvent.said(from: [a: (.done, t0)], to: [a: (.done, t1)]) == [TabEvent(tab: a, kind: .finished)],
      "done said again, later: news again")
check(TabEvent.said(from: [:], to: [a: (.working, t0)]).isEmpty, "a tab that says it works: nothing")

// The same news about the same tab once in a while.
var gate = TabEvent.Gate()
let done = TabEvent(tab: a, kind: .turnEnded)
check(gate.admits(done, at: t0), "the first: said")
check(!gate.admits(done, at: t0.addingTimeInterval(5)), "the same moments later: dropped")
check(gate.admits(TabEvent(tab: a, kind: .waitingForYou), at: t0.addingTimeInterval(6)), "other news of the tab: said")
check(gate.admits(TabEvent(tab: b, kind: .turnEnded), at: t0.addingTimeInterval(6)), "the same news of another tab: said")
check(gate.admits(done, at: t0.addingTimeInterval(6 + TabEvent.Gate.quiet)), "the same after the quiet: said")

print("\(cases - failures)/\(cases) passed")
exit(failures == 0 ? 0 : 1)
