// What a tab said about itself (`keep estado`), as the app reads it: the colour
// each level gives the tab, which pane speaks for a split tab, and the line the
// sidebar shows. Built by tools/tab-said-test.sh with `TabSaid` taken out of
// Model/TabEntity.swift.
import Foundation

var failed = 0
func check(_ what: String, _ got: some Equatable, _ wanted: some Equatable) {
    if "\(got)" == "\(wanted)" {
        print("  ok    \(what)")
    } else {
        print("  FAIL  \(what): wanted \(wanted), got \(got)")
        failed += 1
    }
}

func tab(_ state: UInt8, _ text: String = "") -> Daemon.Tab { Daemon.Tab(state: state, stateText: text, stateSince: nil) }

check("nothing said is no state", TabSaid(tab(0)) == nil, true)
check("a level the app does not know is no state", TabSaid(tab(9, "x")) == nil, true)
check("stopped colours nothing", String(describing: TabSaid(tab(1))!.activity), "nil")
check("at work", TabSaid(tab(2))!.activity!, ClaudeActivity.working)
check("blocked waits on you", TabSaid(tab(3))!.activity!, ClaudeActivity.waitingForYou)
check("done is over", TabSaid(tab(4))!.activity!, ClaudeActivity.done)
let panes = [tab(4, "feito"), tab(2, "testes"), tab(3, "confirmar"), tab(1, "parado")].compactMap(TabSaid.init)
check("a pane waiting on you speaks for the tab", panes.max { $0.urgency < $1.urgency }!.text, "confirmar")
let quieter = [tab(4, "feito"), tab(2, "testes"), tab(1, "parado")].compactMap(TabSaid.init)
check("then one at work", quieter.max { $0.urgency < $1.urgency }!.text, "testes")
check("the line says the text and the level", TabSaid(tab(3, "deploy"))!.line, "deploy (bloqueado)")
check("or the level alone", TabSaid(tab(4))!.line, "concluído")
exit(failed == 0 ? 0 : 1)
