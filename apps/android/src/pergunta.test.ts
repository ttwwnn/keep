import { describe, expect, it } from "vitest";
import { ALCANCE, type Pergunta, RECENTE, Vista, declaradaLida, escolhe, faltaAltura, perguntaNaTela } from "./pergunta";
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
    expect(perguntaNaTela(tela)).toMatchObject({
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
    expect(perguntaNaTela(confianca)).toMatchObject({
      titulo: "Quick safety check: Is this a project you created or one you trust?",
      opcoes: [{ texto: "No, exit" }, { texto: "Yes, I trust this folder" }],
      ponteiro: 0,
    });
  });

  it("a dica que quebrou na tela estreita, com um pedaço em cada linha", () => {
    // The Claude Code 2.1.340's trust in the folder, on the phone with the font of 23 px (27 columns), as the emulator's
    // test saw it: the hint's "cancel" alone on the last line.
    const confianca = linhas(
      [
        " this folder first.",
        " Claude Code'll be able to",
        " read, edit, and execute",
        " files here.",
        " Security guide",
        "",
        " ❯ No, exit",
        "   Yes, I trust this folder",
        "",
        " Enter to confirm · Esc to",
        " cancel",
      ].join("\n"),
    );
    expect(perguntaNaTela(confianca)).toMatchObject({ opcoes: [{ texto: "No, exit" }, { texto: "Yes, I trust this folder" }], ponteiro: 0 });
    // Wrapped before the first hint: the head of it, over the last line, is not an option.
    const outra = linhas("Do you want to proceed?\n❯ 1. Yes\n  2. No\n\nEnter to\nconfirm · Esc to cancel");
    expect(perguntaNaTela(outra)).toMatchObject({ titulo: "Do you want to proceed?", opcoes: [{ texto: "Yes" }, { texto: "No" }] });
    // A line under a whole hint is not its piece: the question was answered.
    expect(perguntaNaTela(linhas("Do you want to proceed?\n❯ 1. Yes\n  2. No\n\nEnter to confirm · Esc to cancel\ncancel"))).toBeNull();
  });

  it("a confiança na pasta numa tela baixa, com a pasta embaixo da dica", () => {
    // The Claude Code 2.1.348's, read in tmux (16/12/2026): short of rows, it leaves the folder's lines out of the top
    // and draws the folder under the hint. No option had a button on the phone, with the keyboard up or in the sheet.
    const baixa = (ponteiro: number) =>
      linhas(
        [
          " Files here can run code and",
          " change settings without asking.",
          " Security guide",
          "",
          ponteiro === 0 ? " ❯ No, exit" : "   No, exit",
          ponteiro === 1 ? " ❯ Yes, I trust this folder" : "   Yes, I trust this folder",
          "",
          " enter to confirm · esc to cancel",
          " Folder: /Users/ana",
          "",
        ].join("\n"),
      );
    const inteira = [{ texto: "No, exit" }, { texto: "Yes, I trust this folder" }];
    const p = perguntaNaTela(baixa(0), [], 35);
    expect(p).toMatchObject({ titulo: "Folder: /Users/ana", opcoes: inteira, ponteiro: 0 });
    // The arrow moves the pointer, and the question is the same one.
    expect(perguntaNaTela(baixa(1), [], 35)).toEqual({ ...p, ponteiro: 1 });
    // In 24 columns the hint wraps, and "folder" goes to another line; in a repository, its lines touch the options.
    const estreita = linhas(
      " Trust the whole repos…\n [+34 chars] …nfia/repo\n ❯ No, exit\n   Yes, I trust this\n   folder\n enter to confirm · esc\n to cancel\n Folder: /Us…fia/arvore\n",
    );
    expect(perguntaNaTela(estreita, [], 24)).toMatchObject({ titulo: "Folder: /Us…fia/arvore", opcoes: inteira, ponteiro: 0 });
    // Answered, with the shell's prompt under it: no question.
    expect(perguntaNaTela([...baixa(0).slice(0, -1), "$ "], [], 35)).toBeNull();
    // Under 10 rows only the option under the pointer is drawn: none to choose from, and the screen is what is short.
    const curta = linhas(" Security guide\n\n ❯ No, exit\n\n enter to confirm · esc to cancel\n Folder: /Users/ana\n");
    expect(perguntaNaTela(curta, [], 35)).toBeNull();
    expect(faltaAltura(curta)).toBe(true);
    expect(faltaAltura(linhas("● Pronto.\n\n────────\n❯ \n────────\n  ⏵⏵ bypass permissions on"))).toBe(false);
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

  it("a opção sem número que quebrou na tela estreita é uma opção só, pela largura da tela", () => {
    // The Claude Code 2.1.340's trust in the folder in 24 and 27 columns (a tab on the Galaxy with the font of 22 px),
    // read in tmux: "folder" did not fit at the end of the line over it, and the last column stays empty.
    const estreita = (fim: string[]) => linhas([" Security guide", "", " ❯ No, exit", "   Yes, I trust this", "   folder", "", ...fim].join("\n"));
    const em24 = estreita([" Enter to confirm · Esc", " to cancel"]);
    const em27 = estreita([" Enter to confirm · Esc to", " cancel"]);
    const inteira = [{ texto: "No, exit" }, { texto: "Yes, I trust this folder" }];
    expect(perguntaNaTela(em24, [], 24)).toMatchObject({ opcoes: inteira, ponteiro: 0 });
    expect(perguntaNaTela(em27, [], 27)).toMatchObject({ opcoes: inteira, ponteiro: 0 });
    // With the pointer on the option that wrapped, and in three lines; the option under a long last line is another
    // one, with its capital, also where its first word would not fit at the end of that line.
    const naDeBaixo = linhas(" ❯ Yes, I trust\n   this folder\n   No, exit\n\n Enter to confirm");
    expect(perguntaNaTela(naDeBaixo, [], 16)).toMatchObject({ opcoes: [{ texto: "Yes, I trust this folder" }, { texto: "No, exit" }], ponteiro: 0 });
    const tres = linhas(" ❯ No\n   Yes, I\n   trust this\n   folder\n\n Enter to confirm");
    expect(perguntaNaTela(tres, [], 12)).toMatchObject({ opcoes: [{ texto: "No" }, { texto: "Yes, I trust this folder" }] });
    // A line whose first word fits at the end of the line over it is another option: in 28 columns "folder" would be on
    // the line of "Yes, I trust this" (27 letters, the last column empty), in 27 it would not.
    const separadas = linhas(" ❯ No, exit\n   Yes, I trust this\n   folder\n\n Enter to confirm");
    expect(perguntaNaTela(separadas, [], 28)?.opcoes).toHaveLength(3);
    expect(perguntaNaTela(separadas, [], 27)?.opcoes).toHaveLength(2);
    expect(perguntaNaTela(linhas(" ❯ No, exit\n   maybe later\n\n Enter to confirm"), [], 24)?.opcoes).toHaveLength(2);
    // Without the width, as before: each line an option.
    expect(perguntaNaTela(em24)?.opcoes).toHaveLength(3);
  });

  it("as telas de verdade que o keep do computador lê: o pedido com a contagem, e a permissão que mostra um arquivo", () => {
    // A permission of the Claude Code 2.1.332 in a session with no one there (crates/keep-restauro/src/geral.rs): the
    // countdown over the question changes every second, and the question stays the same one.
    const pedido = (falta: string) =>
      linhas(
        `│ rm a\n⚠ Claude Code will automatically block this request in ${falta}, to avoid holding up an unattended session\nDo you want to proceed?\n❯ 1. Yes\n2. No\nEsc to cancel · Tab to amend`,
      );
    const p = perguntaNaTela(pedido("1:53"));
    expect(p).toMatchObject({ titulo: "Do you want to proceed?", opcoes: [{ texto: "Yes" }, { texto: "No" }], ponteiro: 0 });
    const v = new Vista();
    expect(v.muda(p, 0)).toBe(true);
    for (const falta of ["1:38", "0:54", "0:08", "0:00"]) expect(v.muda(perguntaNaTela(pedido(falta)), 1000)).toBe(false);
    // On a narrow tab the countdown's line wraps, at another word as the time gets shorter: the same question.
    const estreita = (aviso: string) => linhas(`│ rm a\n${aviso}\nDo you want to proceed?\n❯ 1. Yes\n2. No\nEsc to cancel · Tab to amend`);
    const larga = perguntaNaTela(estreita("⚠ Claude Code will automatically block this request in 10:00, to avoid\nholding up an unattended session"));
    const curta = perguntaNaTela(estreita("⚠ Claude Code will automatically block this request in 9:59, to avoid holding\nup an unattended session"));
    expect(curta).toEqual(larga);
    // Two permissions alike for two commands, one right after the other: two questions. Answered the first, the
    // second takes a tap after its moment.
    const outroComando = perguntaNaTela(linhas(pedido("1:53").join("\n").replace("rm a", "rm b")));
    expect(outroComando).toMatchObject({ titulo: p?.titulo, opcoes: p?.opcoes, ponteiro: 0 });
    expect(outroComando?.contexto).not.toBe(p?.contexto);
    v.respondeu();
    expect(v.muda(outroComando, 2000)).toBe(true);
    expect(v.responde(outroComando!, 0, 2000 + RECENTE)).toBe(true);
    // A permission to create a file that has the trust question's lines in it (crates/keep-ia/src/confiar.rs): two
    // pointers on the screen, and the question is the permission's.
    const regua = "─".repeat(40);
    const permissao = linhas(
      `${regua}\n Create file x.txt\n Quick safety check: Is this a project you created or one you trust?\n ❯ Yes, I trust this folder\n   No, exit\n Do you want to create x.txt?\n ❯ 1. Yes\n   2. No\n\n Enter to confirm · Esc to cancel\n`,
    );
    expect(perguntaNaTela(permissao)).toMatchObject({
      titulo: "Do you want to create x.txt?",
      opcoes: [{ texto: "Yes" }, { texto: "No" }],
      ponteiro: 0,
    });
  });

  it("as letras acima do título: o comando, também acima de uma descrição comprida e da contagem, e nada acima da régua", () => {
    const regua = "─".repeat(40);
    const pedido = (conversa: string, comando: string) =>
      linhas(
        [
          conversa,
          regua,
          " Bash command",
          "",
          `   ${comando}`,
          "   Run the whole test suite of the project again, with the coverage report and the slow tests too",
          "",
          " ⚠ Claude Code will automatically block this request in 1:53, to avoid holding up an unattended session",
          " Do you want to proceed?",
          " ❯ 1. Yes",
          "   2. No",
          "",
          " Esc to cancel · Tab to amend",
        ].join("\n"),
      );
    const a = perguntaNaTela(pedido("● Rodo os testes de a.", "npm test -- a"));
    expect(a?.contexto).toBe(
      "Bash command npm test a Run the whole test suite of the project again with the coverage report and the slow tests too Claude Code will automatically block this request in to avoid holding up an unattended session",
    );
    // Two commands with the same long description and the countdown under them: two questions.
    expect(perguntaNaTela(pedido("● Rodo os testes de a.", "npm test -- b"))?.contexto).not.toBe(a?.contexto);
    // The conversation over the dialog's rule goes on (another agent's line), and the question is the same one.
    expect(perguntaNaTela(pedido("● Agora leio os arquivos de b.", "npm test -- a"))).toEqual(a);
    // A rule right over the options is not their title.
    expect(perguntaNaTela(linhas(`● Antes.\n${regua}\n ❯ 1. Yes\n   2. No\n\n Esc to cancel`))).toMatchObject({ titulo: "", contexto: "" });
  });

  it("sem números: só as linhas alinhadas ao ponteiro, nem o título colado nelas nem a moldura", () => {
    const colado = linhas(
      " Quick safety check: Is this a project you created or one you trust?\n ❯ No, exit\n   Yes, I trust this folder\n\n Enter to confirm · Esc to cancel",
    );
    expect(perguntaNaTela(colado)).toMatchObject({
      titulo: "Quick safety check: Is this a project you created or one you trust?",
      opcoes: [{ texto: "No, exit" }, { texto: "Yes, I trust this folder" }],
      ponteiro: 0,
    });
    const moldura = linhas("╭──────────────╮\n│ Pick one:    │\n│ ❯ Red        │\n│   Blue       │\n╰──────────────╯\nEnter to confirm");
    expect(perguntaNaTela(moldura)).toMatchObject({ titulo: "Pick one:", opcoes: [{ texto: "Red" }, { texto: "Blue" }], ponteiro: 0 });
  });

  it("a mesma pergunta com a tela mais curta, também com o topo dela no histórico; nenhuma numa tela em branco", () => {
    // What the terminal holds, oldest first: the shell's lines before the Claude, then its permission at the bottom.
    const tudo = linhas(
      [
        "$ cd projeto",
        "$ claude",
        "● Vou apagar a pasta build.",
        "",
        " Bash command",
        "",
        "   rm -rf build",
        "   Remove build dir",
        "",
        " Do you want to proceed?",
        " ❯ 1. Yes",
        "   2. No, and tell Claude what to do differently (esc)",
        "",
        " Esc to cancel",
      ].join("\n"),
    );
    // A screen of `altura` lines with the cursor on the last one; what went over its top is the history.
    const comAltura = (altura: number) => {
      const naTela = Math.min(tudo.length, altura - 1);
      return perguntaNaTela([...tudo.slice(tudo.length - naTela), ""], tudo.slice(0, tudo.length - naTela).slice(-ALCANCE));
    };
    const alta = comAltura(40);
    expect(alta).toMatchObject({ titulo: "Do you want to proceed?", ponteiro: 0 });
    expect(alta?.contexto).toContain("rm rf build");
    // The buttons under the screen take lines of it, and the keyboard more: the lines over the question, then its
    // title and first option, scroll into the history, and the question is the same.
    for (const altura of [12, 8, 4, 3]) expect(comAltura(altura)).toEqual(alta);
    // A blank screen shows no question, also with one at the end of the history.
    expect(perguntaNaTela(["", "", ""], tudo)).toBeNull();
  });

  it("a dica de duas linhas", () => {
    expect(perguntaNaTela(linhas("Do you want to proceed?\n❯ 1. Yes\n  2. No\n\nEnter to confirm\nEsc to cancel"))).toMatchObject({
      opcoes: [{ texto: "Yes" }, { texto: "No" }],
    });
  });

  it("o Codex, com o ponteiro dele", () => {
    const tela = linhas(
      "  Would you like to run the following command?\n\n  $ make test\n\n› 1. Yes, proceed (y)\n  2. Yes, and don't ask again for this command (a)\n  3. No, and tell Codex what to do differently (esc)\n\n  Press enter to confirm or esc to cancel",
    );
    expect(perguntaNaTela(tela)).toMatchObject({ ponteiro: 0, opcoes: [{ texto: "Yes, proceed (y)" }, {}, {}] });
    // The Codex's dialogs that the computer's app already reads (apps/windows/src/claude.test.ts).
    expect(perguntaNaTela(linhas("Would you like to run this command?\n› 1. Yes\n  2. No\nenter continue · esc back"))).toMatchObject({
      titulo: "Would you like to run this command?",
      opcoes: [{ texto: "Yes" }, { texto: "No" }],
      ponteiro: 0,
    });
    expect(perguntaNaTela(linhas("Escolha uma opção\n» 1. Continuar\n  2. Parar\nenter to submit · esc to interrupt"))).toMatchObject({
      titulo: "Escolha uma opção",
      ponteiro: 0,
    });
    expect(perguntaNaTela(linhas("Old dialog\n› 1. Yes\n  2. No\nEnter to submit\n• Cancelled.\n» "))).toBeNull();
  });

  it("sem pergunta: a caixa livre, uma lista na conversa, o texto citado sem ponteiro, uma lista fora de ordem", () => {
    expect(perguntaNaTela(linhas("● Pronto.\n\n────────\n❯ \n────────\n  ⏵⏵ bypass permissions on"))).toBeNull();
    expect(perguntaNaTela(linhas("● Os passos:\n  1. compilar\n  2. testar\n\n❯ \n"))).toBeNull();
    expect(perguntaNaTela(linhas("Do you want to proceed?\n  1. Yes\n  2. No\n\nEsc to cancel"))).toBeNull();
    expect(perguntaNaTela(linhas("Do you want to proceed?\n❯ 1. Yes\n  3. No\n\nEsc to cancel"))).toBeNull();
    // Answered, with what came after it under it: no longer a question. Also with only the shell's prompt under it, as
    // the Claude may leave it on the screen when it ends: an Enter there would run the shell's line.
    expect(perguntaNaTela(linhas("Do you want to proceed?\n❯ 1. Yes\n  2. No\n\nEsc to cancel\nescolheu:\n$ "))).toBeNull();
    expect(perguntaNaTela(linhas("Do you want to proceed?\n❯ 1. Yes\n  2. No\n\nEsc to cancel\n$ "))).toBeNull();
    // A question that scrolled up out of the bottom is no longer the screen's.
    expect(perguntaNaTela(linhas(`Do you want to proceed?\n❯ 1. Yes\n  2. No\n\nEsc to cancel\n${"saída\n".repeat(30)}`))).toBeNull();
  });
});

describe("as perguntas de verdade de hoje", () => {
  it("a confiança na pasta do Claude Code 2.1.339 e as permissões do Codex 0.173, como o keepd as mostra", () => {
    // Read with `keep ver` from a tab of 80 columns: a fresh Claude Code in a folder it was never in, and the Codex's
    // /permissions (tools/android-e2e.mjs answers both, the real programs, in the emulator).
    const confianca = [
      "sh-3.2$ claude",
      "",
      "─".repeat(80),
      " Accessing workspace:",
      "",
      " /Users/ana/www/vendas",
      "",
      " Quick safety check: Is this a project you created or one you trust? (Like your",
      " own code, a well-known open source project, or work from your team). If not,",
      " take a moment to review what's in this folder first.",
      "",
      " Claude Code'll be able to read, edit, and execute files here.",
      "",
      " Security guide",
      "",
      " ❯ No, exit",
      "   Yes, I trust this folder",
      "",
      " Enter to confirm · Esc to cancel",
      "",
    ];
    const claude = perguntaNaTela(confianca);
    expect(claude).toMatchObject({ opcoes: [{ texto: "No, exit" }, { texto: "Yes, I trust this folder" }], ponteiro: 0 });
    expect(claude?.contexto).toContain("Quick safety check");
    const permissoes = [
      "  /permissions - choose what Codex is allowed to do",
      "  /model - choose what model and reasoning effort to use",
      "  /review - review any changes and find issues",
      "",
      "",
      "  Update Model Permissions",
      "",
      "",
      "› 1. Ask for approval  Read and edit workspace files and run commands, with",
      "                       approval required for internet access or edits outside",
      "                       the workspace",
      "  2. Approve for me    Only ask for actions detected as potentially unsafe",
      "  3. Full Access       Use with caution: Codex can edit files outside this",
      "                       workspace and access the internet without approval",
      "  4. Read Only         Read workspace files, with approval required for edits or",
      "                       internet access",
      "",
      "  enter select · esc back",
      "",
    ];
    expect(perguntaNaTela(permissoes)).toEqual({
      titulo: "Update Model Permissions",
      contexto: expect.any(String),
      opcoes: [
        { texto: "Ask for approval  Read and edit workspace files and run commands, with approval required for internet access or edits outside the workspace" },
        { texto: "Approve for me    Only ask for actions detected as potentially unsafe" },
        { texto: "Full Access       Use with caution: Codex can edit files outside this workspace and access the internet without approval" },
        { texto: "Read Only         Read workspace files, with approval required for edits or internet access" },
      ],
      ponteiro: 0,
    });
  });
});

describe("o toque que responde", () => {
  const q = { titulo: "Do you want to proceed?", contexto: "", opcoes: [{ texto: "Yes" }, { texto: "No" }], ponteiro: 0 };
  const outra = { ...q, titulo: "Do you want to create x.txt?" };

  it("só a pergunta que os botões mostram, há um momento na tela, e uma vez só depois do Enter", () => {
    const v = new Vista();
    // The first screen read is new, also with no question on it.
    expect(v.muda(null, 0)).toBe(true);
    expect(v.muda(q, 1000)).toBe(true);
    expect(v.muda(q, 1100)).toBe(false);
    // Drawn a moment ago: the second tap of a double tap meant for the question before it.
    expect(v.responde(q, 1, 1000 + RECENTE - 1)).toBe(false);
    // Not the question the buttons show, or an option it does not have.
    expect(v.responde(outra, 1, 1000 + RECENTE)).toBe(false);
    expect(v.responde(q, 2, 1000 + RECENTE)).toBe(false);
    expect(v.responde(q, 1, 1000 + RECENTE)).toBe(true);
    // Until the Enter goes (a key with no tab to go to), it can be tapped again.
    expect(v.responde(q, 1, 1000 + RECENTE)).toBe(true);
    // The Enter went, and the screen has not changed yet (a slow connection): a second tap sends nothing.
    v.respondeu();
    expect(v.responde(q, 0, 5000)).toBe(false);
  });

  it("o ponteiro movido, pela pessoa ou pelas setas, é a mesma pergunta: o toque não espera de novo, e a respondida fica", () => {
    const v = new Vista();
    v.muda(q, 0);
    // The person took the pointer to No with the bar's arrow, right before the tap.
    expect(v.muda({ ...q, ponteiro: 1 }, RECENTE)).toBe(false);
    expect(v.responde({ ...q, ponteiro: 1 }, 0, RECENTE + 10)).toBe(true);
    v.respondeu();
    // The screen drawn again with the pointer moved (the last arrow's, late, on a slow connection): still answered.
    expect(v.muda(q, RECENTE + 20)).toBe(false);
    expect(v.responde(q, 1, 5000)).toBe(false);
  });

  it("uma pergunta nova, a mesma de novo depois de sair da tela, ou a aba anexada de novo: o toque depois do seu momento", () => {
    const v = new Vista();
    v.muda(q, 0);
    expect(v.responde(q, 0, RECENTE)).toBe(true);
    v.respondeu();
    // Answered, and right away the next question: a tap at once does not answer it.
    expect(v.muda(outra, RECENTE + 100)).toBe(true);
    expect(v.responde(outra, 0, RECENTE + 200)).toBe(false);
    expect(v.responde(outra, 0, 2 * RECENTE + 100)).toBe(true);
    // The same question as the first, again, after the screen showed none: answered as a new one.
    v.muda(null, 3000);
    v.muda(q, 3100);
    expect(v.responde(q, 1, 3100 + RECENTE)).toBe(true);
    v.respondeu();
    // The tab attached again after a drop, the screen drawn from the start: the Enter may not have got there.
    v.esquece();
    expect(v.muda(q, 4000)).toBe(true);
    expect(v.responde(q, 1, 4000 + RECENTE)).toBe(true);
    // And drawn again with no question on it, the buttons go.
    v.esquece();
    expect(v.muda(null, 5000)).toBe(true);
  });
});

describe("a escolha pela tela", () => {
  const p = { titulo: "t", contexto: "", opcoes: [{ texto: "a" }, { texto: "b" }, { texto: "c" }], ponteiro: 0 };
  const ja = () => Promise.resolve();
  /** A screen that moves the pointer as the arrows come, as the Claude does, up to `ultima` (the last option there
   *  really is), and around to the other end with `volta`; `anda` false, a connection that lost them; `pisca`, erased
   *  for a moment before it is drawn again. The Enter takes the question away. */
  function tela(inicio: Pergunta, { anda = true, ultima = inicio.opcoes.length - 1, volta = false, pisca = false } = {}) {
    let atual: Pergunta | null = inicio;
    let apagada = false;
    const teclas: string[] = [];
    return {
      teclas,
      ve: () => {
        if (!apagada) return atual;
        apagada = false;
        return null;
      },
      troca: (outra: Pergunta | null) => (atual = outra),
      manda: (t: string) => {
        teclas.push(t);
        if (atual && anda) {
          const n = atual.ponteiro + (t.endsWith("B") ? 1 : t.endsWith("A") ? -1 : 0);
          atual = { ...atual, ponteiro: n > ultima ? (volta ? 0 : ultima) : n < 0 ? (volta ? ultima : 0) : n };
          apagada = pisca;
          if (t === "\r") atual = null;
        }
        return true;
      },
    };
  }

  it("uma seta por vez, cada uma depois que a tela a mostra, e o Enter com o ponteiro na opção", async () => {
    const abaixo = tela(p);
    expect(await escolhe(p, 2, abaixo.ve, abaixo.manda, normal, ja)).toBe(true);
    expect(abaixo.teclas).toEqual(["\x1b[B", "\x1b[B", "\r"]);
    const deCima = { ...p, ponteiro: 2 };
    const acima = tela(deCima);
    expect(await escolhe(deCima, 0, acima.ve, acima.manda, normal, ja)).toBe(true);
    expect(acima.teclas).toEqual(["\x1b[A", "\x1b[A", "\r"]);
    const nela = tela(p);
    expect(await escolhe(p, 0, nela.ve, nela.manda, normal, ja)).toBe(true);
    expect(nela.teclas).toEqual(["\r"]);
    // Erased for a moment at each arrow, before it is drawn again with the pointer moved: the choosing waits for it.
    const piscando = tela(p, { pisca: true });
    expect(await escolhe(p, 2, piscando.ve, piscando.manda, normal, ja)).toBe(true);
    expect(piscando.teclas).toEqual(["\x1b[B", "\x1b[B", "\r"]);
    // In the application cursor mode, its arrows.
    const aplicacao = tela(p);
    expect(await escolhe(p, 1, aplicacao.ve, aplicacao.manda, (s) => seta(s, true), ja)).toBe(true);
    expect(aplicacao.teclas).toEqual(["\x1bOB", "\r"]);
  });

  it("sem Enter quando a tela não mostra a seta, quando a pergunta muda, sem a aba, ou quando o ponteiro não chega", async () => {
    // A connection that lost the arrow: the pointer does not move.
    const parada = tela(p, { anda: false });
    expect(await escolhe(p, 1, parada.ve, parada.manda, normal, ja)).toBe(false);
    expect(parada.teclas).toEqual(["\x1b[B"]);
    // The question gone after the first arrow (answered on the computer), and not back.
    const foi = tela(p);
    const mandaESome = (t: string) => {
      foi.manda(t);
      foi.troca(null);
      return true;
    };
    expect(await escolhe(p, 2, foi.ve, mandaESome, normal, ja)).toBe(false);
    expect(foi.teclas).toEqual(["\x1b[B"]);
    // Another question on the screen after the first arrow.
    const mudou = tela(p);
    const manda = (t: string) => {
      mudou.manda(t);
      mudou.troca({ ...p, titulo: "outra", ponteiro: 1 });
      return true;
    };
    expect(await escolhe(p, 2, mudou.ve, manda, normal, ja)).toBe(false);
    expect(mudou.teclas).toEqual(["\x1b[B"]);
    // One alike, for another command, in its place after the first arrow (the first one ended by its countdown): the
    // pointer that moved is that one's, and it gets no Enter.
    const parecida = tela(p);
    const mandaEParece = (t: string) => {
      parecida.manda(t);
      parecida.troca({ ...p, contexto: "rm b", ponteiro: 1 });
      return true;
    };
    expect(await escolhe(p, 1, parecida.ve, mandaEParece, normal, ja)).toBe(false);
    expect(parecida.teclas).toEqual(["\x1b[B"]);
    // No tab to write to: not even the Enter of an option the pointer is on.
    const semAba = tela(p);
    expect(await escolhe(p, 1, semAba.ve, () => false, normal, ja)).toBe(false);
    expect(await escolhe(p, 0, semAba.ve, () => false, normal, ja)).toBe(false);
    // A line read as an option that is not one (an option without a number that wrapped): the pointer never gets
    // there, and nothing is chosen, nor the option next to it.
    const quebrada = { titulo: "t", contexto: "", opcoes: [{ texto: "No, exit" }, { texto: "Yes, I trust" }, { texto: "this folder" }], ponteiro: 0 };
    const naTela = tela(quebrada, { ultima: 1 });
    expect(await escolhe(quebrada, 2, naTela.ve, naTela.manda, normal, ja)).toBe(false);
    expect(naTela.teclas).not.toContain("\r");
    // Also where the pointer goes around from the last option to the first: it passes over the others, and stops.
    const daVolta = tela(quebrada, { ultima: 1, volta: true });
    expect(await escolhe(quebrada, 2, daVolta.ve, daVolta.manda, normal, ja)).toBe(false);
    expect(daVolta.teclas).not.toContain("\r");
  });

  it("de longe, pela lista: a tela lida e as teclas mandadas pelo computador, cada uma esperada", async () => {
    // As the list answers: the screen read by the daemon's preview, the keys by `keep enviar`, by their names; each
    // answer comes later, and the next key only once the one before is done.
    const longe = tela(p);
    let emCurso = 0;
    const devagar = <T,>(f: () => T) => {
      emCurso++;
      return new Promise<T>((ok) => setTimeout(() => (emCurso--, ok(f())), 5));
    };
    const nomes: string[] = [];
    const manda = (t: string) => {
      if (emCurso > 0) throw new Error("uma tecla antes da anterior acabar");
      nomes.push(t);
      return devagar(() => longe.manda(t === "baixo" ? "\x1b[B" : t === "cima" ? "\x1b[A" : t));
    };
    const pelaLista = (s: "A" | "B") => (s === "B" ? "baixo" : "cima");
    expect(await escolhe(p, 2, () => devagar(longe.ve), manda, pelaLista, ja)).toBe(true);
    expect(nomes).toEqual(["baixo", "baixo", "\r"]);
    // A key the computer did not take: no Enter after it.
    const recusada = tela(p);
    expect(await escolhe(p, 1, () => devagar(recusada.ve), () => devagar(() => false), pelaLista, ja)).toBe(false);
  });
});

describe("a espera que a aba só declarou", () => {
  const lida = { espera: { texto: "com ou sem?", desde: 7 }, mensagem: "1. Com ou sem?", impede: null };

  it("respondida no computador, ou com a aba trabalhando, fica à vista e recusa o envio", () => {
    const aberta = declaradaLida(null, lida);
    expect(aberta).toEqual({ texto: "com ou sem?", desde: 7, mensagem: "1. Com ou sem?", recusa: null });
    // A reading that failed keeps what is there; a tab that never declared one has none.
    expect(declaradaLida(aberta, null)).toBe(aberta);
    expect(declaradaLida(null, { ...lida, espera: null })).toBeNull();
    expect(declaradaLida(aberta, { ...lida, impede: "a aba trabalha" })?.recusa).toContain("a aba trabalha");
    expect(declaradaLida(aberta, { ...lida, espera: null, mensagem: "Feito." })).toMatchObject({
      mensagem: "1. Com ou sem?", recusa: expect.stringContaining("já foi respondida"),
    });
    // Another one, declared since: that one.
    expect(declaradaLida(aberta, { ...lida, espera: { texto: "agora outra?", desde: 9 } })).toMatchObject({ desde: 9, recusa: null });
  });
});
