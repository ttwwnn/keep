// The questions the Mac shows as buttons (Model/WrittenQuestions.swift), read from a message as the general tab writes it.
import Foundation

var failed = 0
func check(_ ok: Bool, _ what: String) { if !ok { failed += 1; print("FALHOU: \(what)") } }

let message = """
O relatório ficou pronto.

- Item de relatório sem marca
- Outro item

1. **Testes de deploy:** fica com 3 processos ou volta para 6?
   - **Manter 3 (recomendado):** cerca de 2 GB a menos.
   - **Voltar a 6:** deploys rápidos de novo.
2. **Imagens:** o que fazer?
   - **Desligar (recomendado):** sem moldura vazia.
   - **Deixar:** como está.
"""
let q = WrittenQuestion.of(message)
check(q.count == 2, "duas perguntas, e a lista do relatório fica de fora (\(q.count))")
check(q.first?.number == 1 && q.first?.title == "Testes de deploy", "número e título")
check(q.first?.text == "fica com 3 processos ou volta para 6?", "o texto da pergunta")
check(q.first?.options.map(\.name) == ["Manter 3", "Voltar a 6"], "os nomes, sem a marca")
check(q.first?.options.first?.recommended == true && q.first?.options.last?.recommended == false, "a recomendada")
check(q.first?.options.first?.effect == "cerca de 2 GB a menos.", "o efeito")
check(WrittenQuestion.answer(q, chosen: [0: 1, 1: 0]) == "Pergunta 1, Testes de deploy: Voltar a 6\nPergunta 2, Imagens: Desligar",
      "a resposta que vai à aba")
check(WrittenQuestion.answer(q, chosen: [0: 1], written: "  outra coisa ") == "Pergunta 1, Testes de deploy: Voltar a 6\noutra coisa",
      "o texto escrito vai depois das opções")
check(WrittenQuestion.answer(q, chosen: [:], written: "só isto") == "só isto", "o texto escrito vai sozinho")
check(WrittenQuestion.of("Pronto.\n\n- um\n- dois").isEmpty, "lista sem recomendada não é pergunta")
print(failed == 0 ? "ok" : "\(failed) falha(s)")
exit(failed == 0 ? 0 : 1)
