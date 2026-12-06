import { describe, expect, it } from "vitest";
import { RECENTE, Vista, perguntaNaTela, teclasDaEscolha } from "./pergunta";
import { seta } from "./teclas";

const linhas = (t: string) => t.split("\n");
const normal = (s: "A" | "B") => seta(s, false);

describe("a pergunta no pé da tela", () => {
  it("a permissão do Claude, numerada, com o ponteiro na primeira", () => {
    const tela = linhas(
      [
        "● Vou apagar a pasta build.",
        "",
        " Bash command",
        "",
        "   rm -rf build",
        "   Remove build dir",
        "",
        " Do you want to proceed?",
        " ❯ 1. Yes",
        "   2. Yes, and don't ask again for rm commands in /projeto",
        "   3. No, and tell Claude what to do differently (esc)",
        "",
        " Esc to cancel",
        "",
      ].join("\n"),
    );
    expect(perguntaNaTela(tela)).toEqual({
      titulo: "Do you want to proceed?",
      opcoes: [
        { texto: "Yes" },
        { texto: "Yes, and don't ask again for rm commands in /projeto" },
        { texto: "No, and tell Claude what to do differently (esc)" },
      ],
      ponteiro: 0,
    });
  });

  it("dentro da moldura, e a confiança na pasta, sem números, com o ponteiro em No", () => {
    const moldura = linhas(
      [
        "╭──────────────────────────────╮",
        "│ Do you want to create x.txt? │",
        "│ ❯ 1. Yes                     │",
        "│   2. No                      │",
        "╰──────────────────────────────╯",
        "  Enter to confirm · Esc to cancel",
      ].join("\n"),
    );
    expect(perguntaNaTela(moldura)).toMatchObject({ titulo: "Do you want to create x.txt?", ponteiro: 0 });
    const confianca = linhas(
      " Quick safety check: Is this a project you created or one you trust?\n\n ❯ No, exit\n   Yes, I trust this folder\n\n Enter to confirm · Esc to cancel",
    );
    expect(perguntaNaTela(confianca)).toEqual({
      titulo: "Quick safety check: Is this a project you created or one you trust?",
      opcoes: [{ texto: "No, exit" }, { texto: "Yes, I trust this folder" }],
      ponteiro: 0,
    });
  });

  it("a opção comprida que quebrou na tela estreita vai inteira no botão", () => {
    const tela = linhas(
      [
        " Do you want to proceed?",
        " ❯ 1. Yes",
        "   2. Yes, and don't ask again for rm",
        "      commands in /projeto",
        "   3. No, and tell Claude what to do",
        "      differently (esc)",
        "",
        " Esc to cancel",
      ].join("\n"),
    );
    expect(perguntaNaTela(tela)?.opcoes).toEqual([
      { texto: "Yes" },
      { texto: "Yes, and don't ask again for rm commands in /projeto" },
      { texto: "No, and tell Claude what to do differently (esc)" },
    ]);
  });

  it("as telas de verdade que o keep do computador lê: o pedido com a contagem, e a permissão que mostra um arquivo", () => {
    // A permission of the Claude Code 2.1.332 in a session with no one there (crates/keep-restauro/src/geral.rs): the
    // countdown over the question changes every second, and the question stays the same one.
    const pedido = (falta: string) =>
      linhas(
        `│ rm a\n⚠ Claude Code will automatically block this request in ${falta}, to avoid holding up an unattended session\nDo you want to proceed?\n❯ 1. Yes\n2. No\nEsc to cancel · Tab to amend`,
      );
    const p = perguntaNaTela(pedido("1:53"));
    expect(p).toEqual({ titulo: "Do you want to proceed?", opcoes: [{ texto: "Yes" }, { texto: "No" }], ponteiro: 0 });
    const v = new Vista();
    expect(v.muda(p, 0)).toBe(true);
    for (const falta of ["1:38", "0:54", "0:08", "0:00"]) expect(v.muda(perguntaNaTela(pedido(falta)), 1000)).toBe(false);
    // A permission to create a file that has the trust question's lines in it (crates/keep-ia/src/confiar.rs): two
    // pointers on the screen, and the question is the permission's.
    const regua = "─".repeat(40);
    const permissao = linhas(
      `${regua}\n Create file x.txt\n Quick safety check: Is this a project you created or one you trust?\n ❯ Yes, I trust this folder\n   No, exit\n Do you want to create x.txt?\n ❯ 1. Yes\n   2. No\n\n Enter to confirm · Esc to cancel\n`,
    );
    expect(perguntaNaTela(permissao)).toEqual({
      titulo: "Do you want to create x.txt?",
      opcoes: [{ texto: "Yes" }, { texto: "No" }],
      ponteiro: 0,
    });
  });

  it("o Codex, com o ponteiro dele", () => {
    const tela = linhas(
      "  Would you like to run the following command?\n\n  $ make test\n\n› 1. Yes, proceed (y)\n  2. Yes, and don't ask again for this command (a)\n  3. No, and tell Codex what to do differently (esc)\n\n  Press enter to confirm or esc to cancel",
    );
    expect(perguntaNaTela(tela)).toMatchObject({ ponteiro: 0, opcoes: [{ texto: "Yes, proceed (y)" }, {}, {}] });
  });

  it("sem pergunta: a caixa livre, uma lista na conversa, o texto citado sem ponteiro, uma lista fora de ordem", () => {
    expect(perguntaNaTela(linhas("● Pronto.\n\n────────\n❯ \n────────\n  ⏵⏵ bypass permissions on"))).toBeNull();
    expect(perguntaNaTela(linhas("● Os passos:\n  1. compilar\n  2. testar\n\n❯ \n"))).toBeNull();
    expect(perguntaNaTela(linhas("Do you want to proceed?\n  1. Yes\n  2. No\n\nEsc to cancel"))).toBeNull();
    expect(perguntaNaTela(linhas("Do you want to proceed?\n❯ 1. Yes\n  3. No\n\nEsc to cancel"))).toBeNull();
    // Answered, with what came after it under it: no longer a question.
    expect(perguntaNaTela(linhas("Do you want to proceed?\n❯ 1. Yes\n  2. No\n\nEsc to cancel\nescolheu:\n$ "))).toBeNull();
    // A question that scrolled up out of the bottom is no longer the screen's.
    expect(perguntaNaTela(linhas(`Do you want to proceed?\n❯ 1. Yes\n  2. No\n\nEsc to cancel\n${"saída\n".repeat(30)}`))).toBeNull();
  });
});

describe("o toque que responde", () => {
  const q = { titulo: "Do you want to proceed?", opcoes: [{ texto: "Yes" }, { texto: "No" }], ponteiro: 0 };
  const outra = { ...q, titulo: "Do you want to create x.txt?" };

  it("só a pergunta que os botões mostram, há um momento na tela, e uma vez só", () => {
    const v = new Vista();
    expect(v.muda(null, 0)).toBe(false);
    expect(v.muda(q, 1000)).toBe(true);
    expect(v.muda(q, 1100)).toBe(false);
    // Drawn a moment ago: the second tap of a double tap meant for the question before it.
    expect(v.responde(q, 1, 1000 + RECENTE - 1)).toBe(false);
    // Not the question the buttons show, or an option it does not have.
    expect(v.responde(outra, 1, 1000 + RECENTE)).toBe(false);
    expect(v.responde(q, 2, 1000 + RECENTE)).toBe(false);
    expect(v.responde(q, 1, 1000 + RECENTE)).toBe(true);
    // Answered, with the screen not changed yet (a slow connection): a second tap sends nothing.
    expect(v.responde(q, 0, 5000)).toBe(false);
  });

  it("uma pergunta nova, ou a mesma de novo depois de sair da tela, recebe o toque depois do seu momento", () => {
    const v = new Vista();
    v.muda(q, 0);
    expect(v.responde(q, 0, RECENTE)).toBe(true);
    // Answered, and right away the next question: a tap at once does not answer it.
    expect(v.muda(outra, RECENTE + 100)).toBe(true);
    expect(v.responde(outra, 0, RECENTE + 200)).toBe(false);
    expect(v.responde(outra, 0, 2 * RECENTE + 100)).toBe(true);
    // The same question as the first, again, after the screen showed none: answered as a new one.
    v.muda(null, 3000);
    v.muda(q, 3100);
    expect(v.responde(q, 1, 3100 + RECENTE)).toBe(true);
  });
});

describe("as teclas que escolhem", () => {
  const p = { titulo: "", opcoes: [{ texto: "a" }, { texto: "b" }, { texto: "c" }], ponteiro: 0 };
  it("o ponteiro levado à opção, uma seta por vez, e o Enter", () => {
    expect(teclasDaEscolha(p, 0, normal)).toEqual(["\r"]);
    expect(teclasDaEscolha(p, 2, normal)).toEqual(["\x1b[B", "\x1b[B", "\r"]);
    expect(teclasDaEscolha({ ...p, ponteiro: 2 }, 1, normal)).toEqual(["\x1b[A", "\r"]);
    expect(teclasDaEscolha(p, 1, (s) => seta(s, true))).toEqual(["\x1bOB", "\r"]);
  });
});
