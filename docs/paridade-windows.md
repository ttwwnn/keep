# Paridade do Keep no Windows com o Mac

Meta (13/10/2026): tudo o que existe no app do Mac existe no app do Windows,
com a mesma aparência. Este arquivo é a lista viva. Cada fatia marca o que fez;
o que não puder ser feito diz por quê.

Estados: `[x]` feito e testado, `[~]` feito sem poder testar no Windows de
verdade (só compilado no CI), `[ ]` por fazer, `[-]` não se aplica.

## Aparência (feito em 13/10/2026)

- [x] Textos x1,25, tintas, barra lateral, fileira de abas, zoom, bateria, RAM,
  rodapé, barra de status, cartões e menus.
- [x] Cursor em barra. Atalhos: barra lateral, workspace seguinte/anterior,
  selecionar tudo, limpar a tela, tela cheia, configurações.

## Fatia `palette` (seletor, paleta, busca)

Um cartão só (ui/Picker.tsx), como o PickerView do Mac, com quatro perguntas:
Ir para (Ctrl+Shift+P), Comandos (Ctrl+Shift+Alt+P), Buscar neste painel
(Ctrl+F) e Buscar em tudo (Ctrl+Shift+F). A barra de busca do xterm ficou em
Ctrl+Alt+F e no menu do painel ("Procurar na tela").

Conferida no Mac pelo roteiro do app (`src/e2ePalette.ts`, cinco passos contra
um keepd de verdade) e à mão, nos temas escuro e claro, com a prévia, as ações,
a busca e as listas de temas e de fontes; as teclas no WebView2 e o Explorer
não foram vistos no Windows de verdade.

- [x] Ir para: recentes primeiro (a 1ª linha é a última aba de OUTRO
  workspace), cabeçalhos "terminais" e "abrir em", linha rica, busca em colunas
  com as letras acesas, ↑↓ / Ctrl+J / Ctrl+N / Ctrl+P, duplo clique escolhe,
  Ctrl+D fecha a aba da linha (com a pergunta e a nota das worktrees), rodapé
  "Abrir / Ações Ctrl+K". Ctrl+K abre as ações (no Mac é ⌘K; o ⌃K de subir da
  lista do Mac colide com ele aqui, e subir fica em ↑ e Ctrl+P).
- [~] Pastas do zoxide (ou, sem zoxide, as pastas das abas e a pasta pessoal)
  que criam workspace. Testado no Mac; no Windows só compilado (a janela do
  `zoxide` escondida é `#[cfg(windows)]`).
- [x] Prévia colorida da tela (PreviewVt do keepd) no seletor e na busca: um
  xterm só para olhar, na grade que o keepd guarda; na busca, o painel do
  resultado com a linha achada e o trecho em destaque.
- [~] Painel de ações (Ctrl+K e botão direito): ir, nova aba, mostrar no
  Explorer, copiar o caminho, fechar; ações de pasta, de linha da busca e de
  comando. Testado no Mac; "Mostrar no Explorer" no Windows só compilado.
- [x] Ações de tema e de fonte, como no Mac (`PickerActions.swift`, `.theme` e `.fontFamily`): Ctrl+K (⌘K no
  Mac) ou o botão direito numa linha das listas abre o painel com "Vestir este tema" / "Usar esta fonte no
  terminal" (Enter) e "Copiar o nome" (Ctrl+Shift+C, que também funciona sem o painel); Esc fecha só o painel.
  Subir na lista fica em ↑ e Ctrl+P, como no seletor. Teste do vitest e passo do roteiro no CI do Windows.
- [x] Paleta de comandos: os 17 do Mac em 3 grupos, com as teclas desenhadas e
  os destrutivos em vermelho, mais Configurações, Tela cheia e Colar imagem. O
  botão redondo da fileira de abas virou "Comandos" (a engrenagem é um comando
  e segue em Ctrl+,). Ligados a funções das outras fatias em
  `palette/bindings.ts`: "Alternar abas verticais" (`toggleVerticalTabs`),
  "Remover este workspace da janela" (`putAway`), "Usar o tema do Keep"
  (`clearTheme`) e "Redefinir o tamanho do texto" (`resetText`, que também
  desfaz o zoom e a fonte).
- [x] "Mudar o tema…" e "Mudar a fonte…" põem a lista da fatia `appearance`
  (`ThemePicker`, `FontPicker`) no lugar do cartão da paleta: a seta veste ao
  vivo, Enter usa e fecha tudo, Esc volta à paleta (um passo para trás, como
  no Mac) e desfaz o que se viu.
- [x] "Nova janela" na paleta: ligada pela fatia `windows` com `registerCommand` (windowSync.ts), com a tecla
  Ctrl+Shift+Alt+N desenhada.
- [x] Busca no painel (Ctrl+F, pelo keepd) e em tudo (Ctrl+Shift+F): escopo,
  contador "3 de 47", prévia, ida à aba, ao painel e à linha exata (contada do
  fim, como o Mac), com a linha marcada por instantes nas cores de busca do
  tema em uso (`Palette.search`, legíveis em qualquer fundo). Numa aba
  adormecida (hibernação) espera o terminal por `viewWhenAwake` antes de ir à
  linha.

- [x] Botão zzz ao lado do × da aba (`keep restauro adormecer --agora W --aba N`) e título riscado da aba adormecida
  na barra lateral e na faixa de abas (`keep restauro adormecidas`, a cada 5 s), como no Mac (0.3.16). O comando `ia` do
  Tauri recusava `restauro adormecer` e `acordar` ("pedido que o app não faz"): a hibernação das 12 h nunca tinha rodado
  no Windows. Provado no Windows de verdade pelo passo do zzz do roteiro (`e2e.ts`).

## Fatia `appearance` (temas, fontes, janela)

- [x] Catálogo de temas do Ghostty embutido: 805 de mbadolato/iTerm2-Color-Schemes
  (MIT; licença e créditos em `apps/windows/src/themes/`), gerados por
  `apps/windows/tools/gerar-temas.mjs` e lidos sob demanda. A escolha vale para
  o terminal e para a janela (fundo do tema = ground; barra lateral x0,72 no
  escuro e x0,955 no claro; cartões x0,78 e x0,94; escuro ou claro pela
  luminância), é salva no `state.json` (`theme`; aceita o par `dark:X,light:Y`
  do Ghostty) e vale ao vivo em todos os terminais. "Usar o do Keep" limpa a
  escolha.
- [x] Listas de temas e de fontes (`ui/ThemePicker.tsx`, `ui/FontPicker.tsx`,
  sobre `ui/CatalogPicker.tsx`): busca fuzzy, amostra na linha (o tema com as
  próprias cores; a fonte com `0O l1I {}[] =>`), setas, Ctrl+N/P/J/K,
  PageUp/PageDown, Enter usa, Esc volta ao que estava, a janela veste o que a
  seleção toca. Ligadas nas Configurações; a fatia `palette` abre cada uma com
  `overlay.value = "themes"` ou `"fonts"` e chama `applyTheme`/`clearTheme`/
  `applyFont`/`resetText` de `appearance.ts` nos comandos "Mudar o tema…",
  "Mudar a fonte…", "Usar o tema do Keep" e "Redefinir o tamanho do texto".
- [~] Fontes monoespaçadas: o comando `installed_fonts` (src-tauri `fonts.rs`)
  lê o registro (HKLM e HKCU) mais as pastas de fontes, nomeia cada família
  pela tabela `name` do próprio arquivo (testado no Mac, com fontes reais), e a
  página fica com as que o canvas mede de largura fixa (i, l, ., m, W). O
  código do registro compila para o alvo Windows (`cargo check --target
  x86_64-pc-windows-msvc` de `fonts.rs` isolado) mas só roda no Windows; o
  passo de ponta a ponta de `src/e2eAppearance.ts` confere no CI que o comando
  lista famílias e que a página reconhece uma monoespaçada conhecida.
  Fallback Nerd Font: "Symbols Nerd Font Mono" (MIT) embutida em WOFF2 e
  acrescentada à pilha antes do monospace; os ícones foram vistos na WebView
  do Mac, não na WebView2.
- [x] Cursor: forma (barra, bloco, sublinhado), piscar (padrão sim, como o Mac) e
  oco sem foco; histórico em linhas (padrão 10000, até 100000); tudo ao vivo.
- [x] Título da janela = aba ativa e o workspace (`windowTitle.ts`).
- [~] Modo 2031 (`CSI ? 2031 h` avisa claro/escuro com `CSI ? 997 ; 1|2 n` na
  hora e a cada troca do fundo) e `CSI ? 996 n`; OSC 10/11/12 seguem o tema.
  Visto com um shell de verdade e o keepd no Mac; que o ConPTY deixe passar
  `?2031h` até a página e o relatório de volta até o programa, só o CI do
  Windows mostra.
- [x] Cores da busca da aba (FindBar) derivadas do tema, legíveis no claro e no
  escuro (`Palette.search`, a fatia `palette` pode usar nas outras buscas).
- [~] Opacidade e desfoque de fundo (fatia `glass`; opt-in, desligado por padrão). Configurações > Fundo
  translúcido (só no Windows; o Mac lê o `background-opacity` do Ghostty do usuário): opacidade de 50 a 100% (100% é
  o app de sempre) e desfoque Nenhum/Mica/Acrílico, só o que o build oferece (Mica a partir do 22621, Acrílico a
  partir do 17763; o texto do pedido dizia 1803, mas o window-vibrancy só aplica a partir do 1809). Guardado no
  estado (`glass`, compartilhado por todas as janelas pelo mesmo canal dos outros campos; estado antigo sem o campo
  lê como opaco). Decisões:
  - `transparent` só vale na criação da janela. Fixá-lo sempre em `true` mudaria a janela de quem nunca ligou a
    opção (o tao passa a usar o blur-behind do DWM e uma superfície própria) sem que eu possa ver o resultado; então
    a janela principal é criada em `glass::open_main` (a configuração tem `create: false`) e só sai transparente se o
    estado pede opacidade menor que 100% (`wants_translucency`, testado). Ligar a opção num app em andamento mostra
    "Reiniciar o Keep" (`restart_app`: o app novo espera o PID do antigo sair antes de montar o
    single-instance; o keepd e as abas não são do app e continuam). As janelas seguintes (`windows::build`) saem
    como a primeira.
  - O material (Mica, Acrílico) é aplicado em tempo de execução com `set_effects` nas janelas transparentes
    (`glass_apply`; limpa o anterior antes; MicaDark/MicaLight pela cor do fundo, sem `set_theme`, que mexeria no
    `prefers-color-scheme`). Quem nunca pediu material não chama nada do DWM.
  - Na página (`html.glass`, `styles-glass.css`, só com alfa < 1): o corpo e o `#app` ficam transparentes, a barra
    lateral, a barra de título, a barra de IA e o estado vazio pintam `--recessed-glass`/`--ground-glass` (o
    `--ground` de sempre com o alfa), o xterm ganha `allowTransparency` e o tema com `background` em rgba (só o
    fundo padrão; as células que um programa pinta ficam sólidas, como no Ghostty) e o que o terminal não cobre
    (2 px de cada lado, sobra de célula) é pintado por uma `box-shadow` do `.xterm-screen`, para o fundo nunca ser
    pintado duas vezes. Texto, cartões (`--overlay`) e campos não ficam translúcidos. Com um seletor, a paleta, o
    seletor de tema ou de fonte abertos a janela fica opaca (o `holdOpaque` do Mac); as Configurações não seguram,
    para ver a barra mexer o fundo.
  - Acrílico no Windows 10 pode travar ao arrastar ou redimensionar: a opção avisa.
  Provado aqui: vitest (`glass.test.ts`: normalização e migração, material por build, alfa, rgba do tema e das
  superfícies), `cargo test` (`glass::tests`), `cargo check` e `cargo check --target x86_64-pc-windows-msvc`.
  Só o CI do Windows prova: o roteiro (`e2eGlass.ts`) confere o padrão opaco, o pedido numa janela opaca, a classe e as
  cores no webview, a janela rápida transparente e os materiais pedidos e retirados sem erro. Não visto por nenhum
  olho: o desfoque real, a sombra e os cantos de uma janela transparente sem moldura, o redimensionar e o arrastar
  com Acrílico, o botão "Reiniciar o Keep" de ponta a ponta no Windows.

## Fatia `tabs`

Conferida no Mac e no Windows do CI (roteiro do app, `src/e2eTabs.ts`, com eventos de ponteiro da própria
página, e testes do vitest); o mouse real, os cursores e a dica nativa do workspace não foram exercitados no
Windows. A janela do CI deixa 286 px para a lista da barra lateral: o roteiro mostra a linha (`reveal`) antes de
puxá-la, como uma pessoa faz, e o log do app traz o que a página via em cada arrasto (elemento sob o ponteiro,
caixa da linha, rolagem da lista, estado do movimento, fim do arrasto por `pointerup`, `blur` ou Esc).

- [x] Reordenar abas por arrasto, na fileira (a aba segue o ponteiro e as outras abrem a lacuna) e na barra
  lateral (cópia na mão, linha apagada no lugar de pouso, lacuna que acompanha), com a ordem no estado
  (`tabOrder`, validada contra o que o keepd lista e esquecida se o keepd for outro).
- [x] Mover aba (com os painéis) para outro workspace arrastando na barra lateral (`api.moveTab`): o terminal é
  religado, não refeito, e o nome, o lugar, o painel com o teclado e o estado do Claude vão junto. Soltar
  no cabeçalho põe no fim; soltar sobre uma aba põe antes dela.
- [ ] Arquivo (do painel Arquivos ou do Explorer) solto sobre o nome de outra aba na barra lateral: o caminho
  vai colado para a conversa daquela aba, sem trocar a aba na tela; a adormecida acorda e recebe quando a caixa
  do Claude volta (macOS 0.3.68, `DroppedFiles.deliver`; pedido de 23/11/2026).
- [x] Arrastar o cabeçalho do workspace reordena a lista, com a mesma lacuna.
- [x] Lista mais longa que a janela: com o ponteiro a menos de 36 px da borda de cima ou de baixo a lista rola
  sozinha, mais depressa quanto mais perto (no máximo 14 px por quadro, também além da borda), o pouso é
  refeito a cada rolagem mesmo com o ponteiro parado, e soltar faz o que estava mostrado (`drag.ts`
  `scrollStep`/`autoScroll`, `ui/tabDrag.ts`). Antes, a velocidade crescia sem limite além da borda e a soltura
  refazia a conta com a lista já rolada: a aba voltava sem mudar de lugar.
- [x] Alça do painel (44x14, três pontos, só com mais de um painel): cartão com o texto do painel, pouso nos
  quatro lados e na troca (`api.rearrange`), soltar numa aba da fileira junta o painel a ela, soltar fora o
  destaca em aba nova, 0,45 s sobre uma aba a abre (a mola). Trocar dois painéis mantém o layout e troca
  os lugares (também entre abas); o herdeiro assume o nome e o lugar da aba.
- [x] Divisor arrastável (razão em memória, 50/50 no início, mínimo de 12 colunas e 4 linhas, duplo clique volta
  ao meio) e selo "cols × rows" enquanto o painel muda de tamanho.
- [x] Foco por geometria (Alt+setas) e redimensionamento (Alt+Shift+setas, 20 px) só em abas com painéis; nas
  outras as setas são do programa. Documentados no menu do painel.
- [x] Abas verticais: `toggleVerticalTabs` (store.ts), no estado, e no menu de contexto da fileira. O registro
  do comando na paleta fica com a fatia `palette` (não há `commands.ts` neste ramo).
- [x] Marca de painéis na aba (na fileira e na barra lateral) e dica do workspace (nome real, o que roda ou
  "N abas · estado").
- [x] Renomear sem fixar o título atual (só grava o que mudou), um só campo de nome por vez, clique lento no
  nome da aba ou do workspace em frente (meio segundo, uma tecla ou outro clique cancelam), F2 pergunta o
  nome quando nada mostra as abas; o herdeiro herda o nome ao fechar a raiz.
- [x] Workspace padrão com o nome do usuário quando o keepd está vazio (campo `user` em `startup`).
- [x] Hibernação: no máximo 6 abas com terminal (a em frente nunca; seleção, teclado ou composição seguram a
  aba); a rolagem é guardada e o keepd repinta a tela. O que rola para fora da tela enquanto a aba dorme
  não entra na rolagem local (o keepd tem; a busca em tudo acha). Como no Mac, uma aba ocupada também
  dorme. As adormecidas seguem lidas pela tela do keepd (`preview`); quem agir sobre o terminal de uma aba
  que acabou de abrir deve esperar por `viewWhenAwake` (store.ts), por exemplo ir à linha de um resultado.
- [x] Workspaces guardados: "Remover da barra lateral" no menu do workspace (`putAway`, lista `hidden` no
  estado), o Ir para (`select`) devolve; só vale enquanto o workspace roda. O comando "Remover este
  workspace da janela" fica para o registro de comandos da paleta.

## Fatia `terminal`

- [x] Caminhos de arquivo clicáveis (`paths.ts`, `links.ts`, `links.rs`): `C:\x\y.txt`, UNC, `\\wsl$`, `.\rel`,
  `..\rel`, `/mnt/c/...`, `~/x`, relativos ao cwd do painel, `:linha` e `:linha:coluna` (e `(linha,coluna)`),
  quebrados em linhas pelo ajuste, com espaço escapado ou entre aspas, e com espaço solto num caminho com raiz (o
  `[file] ~/x/Nome com espaço.pptx` do Claude Code; no Mac desde a 0.3.70). Só vira link o que o sistema confirma
  (`find_paths`: 2 s no máximo, sem nomes de dispositivo). 26 testes; visto no app com eventos de mouse reais.
- [x] Endereços web (`urls.ts`, em `packages/ui` desde a 0.3.208, com as linhas da tela em `lines.ts`, para o Android ler igual): https, http, ftp, mailto, `www.` e `file:` (que vira caminho), pontuação do fim
  da frase fora, link quebrado em até três linhas pela linha que vai até a borda, e o OSC 8 atrás do texto.
  17 testes; visto no app.
- [x] Clique simples (500 ms depois do duplo clique, sem arrasto, painel já com o foco) ou Ctrl+clique abrem;
  sublinhado sempre sob o ponteiro; botão direito: sobre o caminho Abrir / Mostrar no Explorer / Copiar o
  caminho, sobre o endereço Abrir link / Copiar link, e nada disso onde não há nada sob o ponteiro.
- [~] O que o Windows faz com o clique: `open_path`, `reveal_path` e `open_url` (o plugin opener: ShellExecute e
  `SHOpenFolderAndSelectItems`) compilam para o Windows (`cargo check --target x86_64-pc-windows-msvc`) e não
  rodaram nele; executáveis e scripts são mostrados no Explorer em vez de executados (o Mac faz o mesmo), e
  `open_url` recusa o que não é http, https, mailto ou ftp (o Mac entrega `vscode://` e `tel:` ao sistema no
  ⌘-clique; aqui não: texto de programa não inicia programa). Diferença do Mac: com o mouse tomado pelo programa (Claude Code em
  tela cheia) o Mac deixa o endereço para ele (62be02e), que o abre porque o terminal se diz ghostty; aqui o
  terminal se diz `TERM_PROGRAM=keep`, então o clique simples continua abrindo. Não visto com o Claude Code no
  Windows.
- [ ] Imagem colada (`[Image #N]`, OSC 8 para o arquivo): no Mac (0.3.5) o clique simples a abre mesmo com o
  mouse tomado, retendo o clique do programa (o Claude Code só a mostraria no Finder); na caixa de texto, antes do envio,
  abre a cópia que o Keep guardou ao colar (0.3.6). O Claude Code 2.1 não põe mais arquivo por trás do `[Image #N]`:
  desde a 0.3.350 o Mac abre a imagem N gravada da transcrição pelo leitor do painel (a mais nova quando o número se
  repete). Não visto no Windows.
- [x] OSC 52 (`osc52.ts`): escrita permitida só no `c` (`s` e `p` descartados); leitura pergunta primeiro
  ("Permitir a leitura da área de transferência?", com prévia) e responde `ESC ] 52 ; c ; base64 ESC \`. 12
  testes; visto no app.
- [x] Colar (`paste.ts`): sem o bracketed paste, qualquer quebra de linha pergunta ("Colar isto?", prévia de 400
  caracteres; o Mac só conta `\n`, aqui `\r` também); com ele, só um `ESC [ 201 ~` dentro do texto pergunta;
  os controles viram espaço. Testes e visto no app.
- [~] Colar arquivo copiado no Explorer (`clipboard.rs`, `clipboardFiles.ts`; o Mac cola só o texto, que para um
  arquivo copiado no Finder é o nome: aqui é um acréscimo, pedido pelo dono): o comando `clipboard_files` lê o
  `CF_HDROP` (abre a área de transferência com até dez tentativas de 15 ms, trava o bloco global, lê o cabeçalho
  `DROPFILES` e a lista de caminhos em UTF-16, fecha sempre) e devolve os caminhos; vazio fora do Windows. O Ctrl+V
  dentro do terminal continua sendo o evento `paste` do navegador (o teclado o deixa passar); o ouvinte do
  `TermView` lê o texto na hora, pergunta ao app pelos arquivos e, se há, digita os caminhos como o "soltar
  arquivos" faz (`dropText`, escape do shell da aba, um espaço no fim) e NÃO cola o texto; senão cola o texto como
  antes (bracketed paste, confirmação de várias linhas). O mesmo vale para o "Colar" do menu, para o Ctrl+V fora
  do terminal e para o painel da janela rápida (`TermView.pasteFromSystem`). Testes: parser do `DROPFILES` em
  buffers sintéticos (8 testes Rust: vários caminhos, fora do plano básico, deslocamento do cabeçalho, lista sem
  o NUL final, bloco ilegível, forma ANSI recusada) e a decisão e o escape (vitest). O código `#[cfg(windows)]`
  compila para `x86_64-pc-windows-msvc`; no CI do Windows (rodada de 14/10) rodou de verdade: com um arquivo na
  área de transferência, `clipboard_files` o devolveu e o colar digitou `"C:\Users\runneradmin\AppData\Local\Temp\keep e2e
  clip.txt" ` no PowerShell. A conferência do passo (`e2eClip.ts`) falhou
  naquela rodada por uma quebra de linha da tela estreita, corrigida depois sem nova rodada (o limite era duas):
  o colar de texto depois do arquivo, e o passo dos grafemas (que ficou sem prompt por causa dessa falha), não
  foram vistos no Windows. Não coberto: o evento de colar
  do WebView2 com arquivos no Ctrl+V real (o passo chama `pasteFromSystem`, não o evento); arquivos copiados na
  forma ANSI (Windows 9x) caem no texto.
- [~] Soltar arquivos (`drop.ts`): o painel sob o ponteiro se realça e os caminhos são digitados como o shell
  do painel os lê (PowerShell: entre aspas, ou aspas simples se há `$`, crase ou `'`; WSL: o caminho Linux,
  `/mnt/c/...`, escapado como o Mac; outros: aspas duplas se há espaço). Lógica testada; o arrasto do sistema
  não se exercita daqui (o realce e o drop reais ficam para o Windows).
- [~] Teclado Kitty (`kitty.ts`, `kittyKeys.ts`): o programa liga o protocolo (`CSI > flags u`, pilha de oito por
  tela, `CSI < n u`, `CSI = flags ; modo u`, `CSI ? u` respondida) e as teclas saem como ele pediu: Shift+Enter,
  Ctrl+Enter, Esc, Ctrl+Shift+letra, setas e F-teclas com modificadores, eventos, alternativas, todas as
  teclas e texto associado; é o codificador do Ghostty (os seus testes, menos os de CapsLock e NumLock, que o
  Mac nunca informa) e as duas escolhas do Mac, Shift+Tab sempre `ESC [ Z` e Alt+Backspace sempre `ESC DEL`.
  O texto digitado, o AltGr, a composição e as teclas mortas ficam com o xterm.js; sem o protocolo nada muda e
  Shift+Enter segue mandando `ESC CR`. Visto no app (Mac) com uma sonda que liga as flags 5 (as do Claude
  Code) e 31: todas as teclas acima, o `CSI = n ; 1 u` do repaint devolvendo as flags a um app reaberto. No
  Windows resta o que só um ConPTY mostra: lendo o OpenConsole (`main`), a saída do programa vai ao terminal
  como foi escrita e uma sequência de teclas que ele não conhece chega ao programa como texto; não rodou. O
  passo "teclado Kitty" do roteiro do CI (`e2e/sonda-teclado.mjs`) confere nos dois sentidos, com um Node de
  verdade no ConPTY; se ele falhar, o ConPTY não deixa passar `CSI > u` ou `CSI ? u`.
- [~] Cortar (Ctrl+X) na caixa de prompt do Claude com várias linhas e na seleção que o próprio programa copiou
  (`cut.ts`): o CutSelection do Mac, testado com as oito gravações reais da caixa (`tools/cut-test`); a tecla
  no app não foi exercitada.
- [x] Título OSC imediato: `onTitleChange` pede a lista ao keepd em 120 ms (`refreshSoon`), em vez de esperar o
  giro do segundo; visto no app em 0,3 s, e o roteiro do CI mede.
- [~] Grafemas Unicode (modo 2027) (`graphemes.ts`, dependência `@xterm/addon-unicode-graphemes` 0.4.0 fixa): o
  addon é carregado, mas a regra "15-graphemes" só fica ativa enquanto o programa mantém `CSI ? 2027 h` (o
  addon, ao carregar, a ativa para sempre; o código a devolve ao "11"). `CSI ? 2027 l` e o reset completo (`ESC c`)
  voltam ao "11"; a repintura do keepd diz o modo antes das linhas, então a grade reanexada concorda. O
  `CSI ? 2027 $ p` (DECRQM) é respondido com `CSI ? 2027 ; 1 $ y` (ligado) ou `; 2 $ y` (desligado). Testado
  contra o terminal real do xterm.js (13 testes: ligar, desligar, junto de outros modos, reset, DECRQM, largura
  de família com ZWJ, tom de pele, bandeira e acento) e contra a grade do keepd (teste novo em
  `crates/keep-vt/src/handover.rs`, com a libghostty-vt: as mesmas sequências nas duas pontas). Com o modo ligado
  os dois concordam em família ZWJ (2 colunas), tom de pele, bandeira, acento e coração com seletor; com o
  modo desligado concordam em tudo isso menos a bandeira (a grade dá 4 colunas, o xterm 2: o Unicode 11 trata o
  indicador regional como estreito). Diferença que fica, e que já existia: as tabelas do xterm são mais velhas
  que as da grade: emoji do Unicode 12 e 13 (U+1F90C) são largos na grade e estreitos no xterm com o modo
  desligado, e os do Unicode 14 em diante (U+1F979) são estreitos no xterm nos dois modos (largos na grade),
  o que desalinha o cursor depois deles. A história de uma aba posta para dormir (`serialize.ts`) é reescrita
  com a regra "11": clusters de um programa com 2027 voltam com a largura sem agrupar. O passo "grafemas" do
  roteiro do CI confere que o modo ligado por um programa atravessa o ConPTY até a página; não foi visto
  passar (veja o colar acima), então não se sabe se o ConPTY deixa `CSI ? 2027 h` chegar.
- [~] Responder sozinho "Confiar nesta pasta?" do Claude Code (`trust.ts`): a seta até o "Yes, I trust this
  folder" e, quando o próximo olhar a encontra lá, Enter; nunca Enter no "No, exit". Só onde o núcleo abona a
  pasta (`keep ia pode-confiar`, docs/ia.md): fora das pastas da pessoa, uma com gancho ou `.mcp.json` fica para
  ela, e a baixada ou temporária, sempre. O rodapé com ou sem maiúscula. O layout antigo e o numerado; o marcador `~/.local/state/keep/trust/<pid do shell>` do vigia do shell evita a seta dupla. Visto
  no app (Mac) com um `claude` de mentira que desenha a pergunta; o Windows (o marcador com `\`) e o Claude
  Code de verdade não.
- [x] Verificação no roteiro do CI (`e2eTerminal.ts`): o protocolo pelo PTY (acima), o título que o programa
  põe chegar à aba e os caminhos que o sistema confirma (pasta, arquivo, ausente, nomes de dispositivo). Os
  três passaram no Mac com o roteiro inteiro; no Windows quem diz é o CI.

## Fatia `ai`

- [~] Integração de shell (função `claude` e `codex` no PowerShell das abas): troca a quente, armazém por
  aba. Feita pelo keepd (`crates/keepd/src/ai.ps1`, `shellhook.rs`); testada com um `pwsh` 7 de verdade e
  programas de mentira (argumentos, pipe, código de saída, falha segura, subcomandos, função da pessoa),
  e conferida para o Windows com `cargo check --target x86_64-pc-windows-msvc`; não rodou num Windows nem
  no PowerShell 5.1. Cmd e Git Bash ficam de fora (rodam no login global) e o WSL é invisível ao crate
  (docs/ia.md). O `--` digitado sem aspas é consumido pelo PowerShell antes de qualquer função (`claude --
  texto` chega como `claude texto`).
- [~] O dono da conversa (Claude Code 2.1.339, docs/ia.md "Troca a quente"): a troca, a restauração e a aba que
  acorda passam a conversa para a conta da aba antes do `--resume` (código comum), e o `claude --resume <id>`
  digitado numa aba do Windows também (0.3.220: o `ai.ps1` diz a conversa ao `keep ia preparar --conversa`).
  Testado com o `pwsh` 7.7.1 de verdade e um `keep` de mentira (`shellhook.rs`) e com o `keep ia preparar` contra
  um transcrito (`dono_da_conversa`); não rodou num Windows.
- [~] A subida presa a uma pasta (`keep ia confinar --`, o `_keep_ia` da função do Mac): LIGADA, porque a
  contenção passou no CI do Windows (`CONFINEMENT_ENFORCED = true`; fatia `confine`). Um `confinar` de mentira e
  o `pwsh` testam a rota (nunca solta quando o keep recusa, o `claude.exe` ou o `claude.cmd` e não o
  `claude.ps1`, `agents`/`attach` presos, o resto direto); desligar é trocar `{ $true }` por `{ $false }` na
  linha `__KeepConfining` de `ai.ps1`, com o `CONFINEMENT_ENFORCED`.
- [~] Restauro depois de reiniciar, com as conversas (`keep restauro`), sem o retrato apagado cedo: o app
  deixou de recriar abas em JS; `restaurar --fase=abas` antes de mostrar o vazio (espera até 1 min por um
  keepd lento), `manter` a cada 30 s, nomes das abas pelo `names.json`, trava do crate que agora trava no
  Windows. Visto no app com um keepd de teste no Mac (keepd morto e app aberto sobre keepd morto); o que é
  só do Windows (`LockFileEx`, subida das conversas no PowerShell) compila e não rodou (docs/restauro.md).
- [~] `keep continuar` a cada 15 s, com o ocioso do sistema pelo `GetLastInputInfo`.
- [~] A conversa parada há 12 h fora de vista sai da memória e volta ao mostrar a aba (`keep restauro adormecer`
  a cada minuto pela janela mais antiga, poupando a aba em frente de cada janela (com a memória apertada, o núcleo
  hiberna também as paradas há 10 min); `acordar` quando a aba em frente
  muda; `iaChores.ts`). O nome que o núcleo tira do `names.json` ao acordar sai também da janela
  (`droppedNames`), se ela o tem como estava. Testado no vitest e no núcleo; não visto no Windows de verdade.
- [~] Responder "confiar nesta pasta?" sozinho: feito na fatia `terminal` (`trust.ts`; ver lá).
- [~] Gancho da conta da aba no Claude (`UserPromptSubmit` -> `keep ia conta-da-aba --gancho` no
  `settings.json`, acrescentado depois dos ganchos da pessoa, sem mexer em mais nada, sem repetir): o plano
  é puro e testado (formatos, idempotência, ganchos alheios intactos); o efeito dentro do Claude Code no
  Windows (Git Bash ou cmd rodando o comando) não foi visto.
- [-] Gancho do Keep no Codex: o Mac também não instala nenhum (o `hooks.json` do Codex é do Jev) e a
  conta de uma aba do Codex não muda enquanto ele roda.
- [x] Rótulo "(IA·1→2)" até o Claude responder na conta nova (a `provada` do `keep ia abas`) e o nome da
  aba preservado na troca de conta.
- [~] `keep nova` no Windows: `--nome` vale (pelo `names.json`), o `canonicalize` sem o prefixo `\\?\`, e o
  `keep` no PATH de toda aba (e em `KEEP_IA_BIN`).
- [~] Links `claude-cli://` numa aba do Keep, opt-in (Configurações, "Links do Claude Code", ou `keep links
  instalar | remover | conferir`): o Keep se registra em HKCU no lugar do Claude Code e põe
  `disableDeepLinkRegistration` no `settings.json` dele (o Claude Code refaz o registro em toda sessão, não olha
  `TERM_PROGRAM`, e o `wt.exe` do PATH não é desviável sem mexer no PATH de um processo dele), o que havia antes é
  guardado e devolvido por `remover` e pelo desinstalador, o instalador não registra nada. O lançamento
  `Keep.exe --open-uri` repassa o link ao núcleo (`keep links abrir`), que o confere (esquema, ação, só `q`, `cwd` e
  `repo`, limites, `cwd` de unidade existente, sem rede, sem `..`) e abre a aba como o `keep nova`, com o texto só
  em `--prefill-b64`; a política de confirmação é a do Mac (nenhuma: o texto só é pré-preenchido). Provado
  fora do Windows: o leitor do link com links maliciosos, o editor do `settings.json`, o registro sobre um registro
  na memória e o link de verdade num daemon de teste (Unix). Provado no CI do Windows (14/10/2026, dois passos
  novos no `e2e/run.ps1`): o registro real em HKCU, o lançamento `Keep.exe --open-uri` com o app aberto abrindo a
  aba num workspace visível (o e2e achou que o `keep nova` sem workspace caía no `quick`; corrigido), o
  `ShellExecute` pelo sistema (como um navegador), os links recusados, desligar devolvendo registro e
  `settings.json`, a atualização por cima mantendo o registro e o desinstalador desfazendo. Não visto: o conteúdo
  da aba no PowerShell do Windows (a linha `claude --deep-link-origin …` com a função `claude`), e navegador
  nenhum de verdade. `install-plugin` e `repo` sem `cwd` (que o Claude Code resolve por um índice de clones que o
  Keep não tem) ficam de fora; o `<instalação>\bin` no PATH do usuário também (a aba já o tem). Detalhes e o que o
  Claude Code faz: docs/restauro.md.
- [x] Robustez do `state.json`: cópias rotativas (`.bak1` a `.bak5`, uma a cada 10 min), recuperação da
  última boa, o arquivo ilegível guardado em `.ilegivel` e o aviso na janela; fsync antes do rename; nada é
  gravado por cima de um arquivo que não deu para ler ao abrir.
- [ ] `arquivos_abertos` no Windows (id da thread do Codex pelos arquivos abertos): o Restart Manager ou o
  `NtQuerySystemInformation` dariam o dado, mas desde o Codex 0.159 os locks são do daemon dele, não da tela
  (o ganho é pouco) e nada disso se prova daqui; fica como está, dito em `processos.rs`.
- [~] Liga/desliga da conta Jev no **Consumo de IA** e botões de Ponytail, PR Agent, Impeccable,
  Segurança e Engenharia na seção **Skills** (docs/ia.md, "Botões do Jev, do Ponytail, do PR-Agent e das
  skills"): `keep ia automacao`, o mesmo núcleo do Mac; os arquivos de cada um na assinatura do olhar de 2 s
  (o do PR-Agent é o `pr-agent.exe` de `~/.local/bin`, e o `SKILL.md` de cada skill do Keep em cada IA); cada
  linha encolhe os nomes na lateral estreita. Testado no vitest (`readAutomation`) e, no Mac, pelo
  `tools/automation-switch-test.sh`; no Windows só compilado. O `pr-agent.sh` da skill roda no Git Bash.
- [~] 0.3.102: a chavinha do Fable de cada conta do Claude ao lado da barra do Fable, na coluna da chavinha da conta
  (`FableColumn` em `UsageFooter.tsx`; as outras barras do bloco guardam a coluna vazia), com `keep ia ordem
  ligar|desligar <chave> --fable`; a chavinha da conta passa a valer para o resto, e a linha "✳ Fable Opus Sonnet
  Haiku" sai (docs/ia.md, "Fable de cada conta"). Testado no Mac pelo `tools/usage-footer-test.sh`; no Windows só
  compilado.
- [~] 0.3.103: no rodapé aberto, a chavinha da conta vai da linha do nome para a da barra semanal de todos os modelos
  (`SwitchColumn` e `switchBar` em `UsageFooter.tsx`; sem barra, e dobrado, segue ao lado do nome). `keep ia modelos
  --aba` é do núcleo comum. Testado no Mac pelo `tools/usage-footer-test.sh`; no Windows só compilado.
- [~] 0.3.112: a lixeira de cada conta, depois das setas (`RemoveButton` em `UsageFooter.tsx`; as colunas que guardam o
  lugar das setas ganham o terceiro espaço), pergunta antes com o texto do núcleo (`keep ia contas excluir --seco`,
  `removalQuestion` em `ia.ts`) e só exclui no sim (`removeAccount` em `iaStore.ts`; "Cancelar" é o botão do Enter).
  O prazo do comando no backend é de 300 s (`deadline`). Testado pelo vitest e pelo `cargo test` do núcleo; no
  Windows só compilado.
- [~] 0.3.116: a lixeira sai das setas e fica ao lado do e-mail, só no rodapé aberto (sem e-mail, ao lado do nome); no
  dobrado não aparece. As colunas que guardam o lugar das setas voltam a dois espaços. No Windows só compilado.
- [~] Senhas para a IA (0.3.114; com nomes e no topo da janela desde a 0.3.117): a chave ao lado da bateria, na fileira
  do topo da barra lateral (com ela escondida, na barra de título, depois do botão que a mostra), abre o cartão das
  senhas (`ui/Passwords.tsx`): as guardadas pelo nome, com Editar e Apagar, "De que é esta senha" e a senha num campo
  `type=password`; "Guardar" só com os dois (editando, o nome basta). A senha vai ao núcleo pela entrada padrão
  (`ia_save_password`, `save_password` em `src-tauri/src/ia.rs`), nunca na linha de comando; a página só pode pedir
  `senha listar` e `senha apagar` pelo comando `ia` (`deadline`). O núcleo guarda cada uma no Gerenciador de
  Credenciais, `Keep: senha para a IA (<nome>)` (`jev::credencial_windows`, com o `apaga` novo). A hora à direita
  da bateria, com a chave à direita dela, veio na 0.3.187 (seção "Botão Senha no Windows"). Provado aqui:
  vitest (`passwords.test.ts`, com sabotagem), `cargo test` do `ia.rs` (os prazos e a senha pela entrada padrão, com
  sabotagem) e `cargo check --target x86_64-pc-windows-msvc` do núcleo (o do app para no `tauri-winres`, sem o compilador
  de recursos do Windows neste Mac). Não visto no Windows: o cartão, a
  chave e o Gerenciador de Credenciais de verdade (o cofre de teste do roteiro veio na 0.3.187).
- [~] E-mail para a IA (0.3.138): o envelope ao lado da chave (`EmailKey`, `ui/Email.tsx`), no topo da barra lateral
  ou na barra de título com ela escondida, abre o cartão das contas de envio: cada uma com a chavinha, "Usar como
  padrão", "Testar", "Editar" e "Apagar" e a regra embaixo, os últimos envios e o formulário (o provedor, escolhido pelo
  domínio do endereço; servidor, porta, segurança, usuário, a senha de aplicativo num campo `type=password`, os
  permitidos, "Permitir qualquer destinatário" e os limites). A conta, com a senha, vai ao núcleo em JSON pela entrada
  padrão (`ia_save_email`, `save_email` em `src-tauri/src/ia.rs`); a página só pede `email contas`, `apagar`, `padrao`,
  `ligar`, `desligar` e `testar` pelo comando `ia` (`deadline`), nunca `guardar` nem `enviar`. O `run` tira
  `KEEP_WORKSPACE` e `CLAUDECODE` do que passa ao núcleo, como o app do macOS: de uma aba, o núcleo recusa mudar as
  contas, e o app aberto de uma aba continua mudando. O núcleo guarda a senha no
  Gerenciador de Credenciais (`Keep: e-mail para a IA (<nome>)`, pelo cofre da Senha) e envia pelo `lettre` com o TLS do
  sistema (SChannel). Provado aqui: vitest (`email.test.ts`, com sabotagem), `cargo test` do `ia.rs` (os prazos e a conta
  pela entrada padrão, com sabotagem) e `cargo check --target x86_64-pc-windows-msvc` do núcleo. Não visto no Windows: o
  cartão, o envelope, o Gerenciador de Credenciais e o envio pelo SChannel de verdade (os testes de envio do núcleo,
  contra o servidor SMTP falso, rodam só no macOS); no SChannel, a falha de certificado no TLS direto pode sair com o
  motivo `conexao` em vez de `tls` (o erro dele vem como `io::Error`).
- [~] 0.3.127: o "x" dos avisos amarelos do rodapé ("Dispensar aviso"; `Dismissable` em `UsageFooter.tsx`, `.usage-dismiss`
  em `styles.css`): a frase passageira sai na hora (`dismissNotice`), e o aviso da troca de conta sem pedido sai até o
  núcleo dizer outro episódio (`aviso_ate`; `warningSaid`/`warningShown` em `ia.ts`, `dismissAccountWarning` em
  `iaStore.ts`, a marca em `keep.ia.avisoDispensado` no `localStorage`). Testado pelo vitest (com duas sabotagens); no
  Windows só compilado. Como antes, só a janela mais antiga pergunta ao núcleo, e é só nela que o aviso aparece.
- [~] 0.3.130: as chavinhas das contas e do Fable mostram o último clique até a palavra do núcleo ser lida
  (`switchTurned`/`switchAnswered`/`switchRead` em `ia.ts`; em `iaStore.ts`, as voltas numa fila `turns`, como a
  `orderQueue` do Mac, e `applyLines` com o instante em que a leitura foi pedida). O `look(true)` pedido com outro em
  curso fica devido (`lookOwed`) em vez de se perder, como o `lookAgain` do Mac. Testado pelo vitest (com duas
  sabotagens); no Windows só compilado. Fica de fora a regra do Mac de que uma leitura pedida antes de outra já
  adotada não passa por cima dela (`figuresAsOf`): o `adopt` do Windows segue adotando o que chega por último.

## Fatia `confine`

Restringir a IA de um workspace a uma pasta. Opt-in: sem pasta escolhida, nada
muda. A escolha fica em `%USERPROFILE%\.config\keep\confinement.json` (o
formato do Mac) e quem prende é o `keep ia confinar -- <programa>`.

- [x] Botão de pasta no cabeçalho do workspace (aberta: livre; cheia: presa),
  menu do botão ("A IA só acessa …", "Trocar a pasta…", "Liberar a IA") e itens
  do menu do cabeçalho ("Restringir a IA a uma pasta…", "Liberar a IA (hoje:
  …)"), com o diálogo de pasta do sistema. Vale para as sessões iniciadas
  depois, e o tooltip diz, bem como diz que o Git Bash não roda preso. Recusa a
  raiz de uma unidade e a pasta do usuário. Testado (vitest, `confinement.rs`)
  e visto na tela do app.
- [x] A contenção: token restrito (`CreateRestrictedToken`) com permissões só na
  pasta, no git dela e no mínimo de que a IA precisa, mais os atributos (sem
  listar) das pastas no caminho até elas, privilégios apagados, Job que mata
  junto, prova do token antes de subir (o de fora é negado, a pasta funciona) e
  falha fechada (`crates/keep-ia/src/confinar_win*`). Conferida no CI do
  Windows (workflow Núcleo), com o token elevado do CI e com o de quem não
  está elevado (`keep ia confinar --como-comum`, o do UAC ligado): o autoteste
  (`keep ia confinar --autoteste`), o teste `o_programa_preso_so_toca_na_pasta_dele`,
  o programa preso dentro de um ConPTY de verdade, com a saída, a entrada
  digitada e o código de saída (`crates/keep/tests/confinar_pty.rs`), e o
  roteiro `tools/confine-test.ps1`: `cmd`, `pwsh`,
  `powershell`, `git`, `node` (com o `localhost`) e o Claude Code, que só
  leem, listam e gravam o que a pasta permite. `keep ia confinar --diagnostico`
  mostra o que o Windows aceita do token. `CONFINEMENT_ENFORCED`
  (confinement.ts) tira o botão e os itens do menu.
- [x] As negações de `.claude` do macOS: só para ler o que toda sessão do Claude
  executa ou toma como instrução (a configuração, `CLAUDE.md`, skills, plugins,
  agentes, comandos, ganchos, regras, estilos, o que a configuração cita e o que
  o `CLAUDE.md` importa), `contas\` e os transcritos de outro projeto fechados, e
  `.claude` sem renomear, numa ACE que nega, no SID das negações que todo token
  preso leva (`sid_nega`). O que falta nasce antes, para levar a negação.
  Conferido no CI: o autoteste, numa `.claude` de prova, e o roteiro, na
  `.claude` do executor com o Claude Code preso. Os limites (a negação é do
  objeto: um arquivo trocado por renomeação a perde até a subida seguinte) estão
  em docs/ia.md.
- [x] O Claude preso sem o Git Bash, que não roda preso: o runtime do MSYS2 cria
  um canal de sinais com nome e uma DACL só do usuário e do sistema, e o token
  restrito não leva nenhum dos dois (`couldn't create signal pipe`, erro 5),
  com ou sem outro bash aberto. O Claude Code usa o Git Bash para a ferramenta
  Bash; preso, o Keep a nega por um arquivo de configuração (`--settings`, em
  `%LOCALAPPDATA%\Keep\confine`) e liga a ferramenta PowerShell
  (`CLAUDE_CODE_USE_POWERSHELL_TOOL=1`). Conferido no CI: o Claude preso lista
  `PowerShell` e não lista `Bash`.
- [~] O Claude Code logado, de verdade, preso: o CI não tem login. Conferido até
  a lista de ferramentas e o pedido de login; não conferido o PowerShell dele
  rodando comandos, os ganchos e a linha de status (que ele roda pelo Git Bash
  quando existe) e a gravação de `.claude.json` (o arquivo temporário e a
  trava ficam na casa, que a IA não pode gravar). O Gerenciador de Credenciais
  não funciona preso (conferido no CI: não vê as credenciais do usuário e não
  grava, "Credentials cannot be saved from this logon session"): o Claude Code
  só guarda o login nele quando uma opção do servidor está ligada, e cai para
  o arquivo `.credentials.json` da `.claude`, que a IA alcança; com a opção
  ligada, preso ele não vê o login do usuário e pede outro. O Codex só tem o
  encaixe (`--no-daemon`): sem Codex no CI.
- [~] Encaixe nas funções `claude` e `codex` do PowerShell (fatia `ai`): LIGADO
  (`__KeepConfining` em `crates/keepd/src/ai.ps1`, com o `CONFINEMENT_ENFORCED`). As duas sobem por
  `keep ia confinar -- <programa> …` em toda aba do Keep, como o `_keep_ia` do Mac, sem cair para a subida
  solta quando o keep recusa; sem pasta para o workspace o `confinar` roda o programa como sempre. Testada
  com um `pwsh` 7 e um `confinar` de mentira (docs/ia.md) e, no CI, com o `keep ia confinar` de verdade;
  digitar `claude` numa aba do Windows com a pasta presa não foi visto. Um `claude.ps1` sozinho (sem `.exe`
  nem `.cmd` ao lado), o Cmd e o Git Bash rodam sem prender.
- [ ] O que o Windows não deixa fechar sem administrador: pastas de rede (o
  servidor confere o usuário, não o token), o que o Windows deixa qualquer um
  ler (`C:\Windows`, `Arquivos de Programas`, o que `Usuários` lê em outras
  unidades, `C:\Users\Public`) ou gravar (`C:\ProgramData`, `C:\Windows\Temp`),
  o registro do sistema, a área de trabalho (o programa preso pode mandar
  teclas a outras janelas), o WSL. Programas instalados só para o usuário
  (nvm, cargo, pyenv, Python do usuário) ficam de fora, como o `~/.nvm` no Mac;
  o Gerenciador de Credenciais do Git também. Um arquivo movido (não copiado)
  de fora para dentro da pasta presa leva a permissão que tinha, e a IA não o
  abre. As permissões dadas (as pastas, e os atributos das pastas do caminho)
  ficam quando a pasta é trocada ou liberada. Uma alternativa mais fechada,
  que não tem esses limites nem o do Git Bash, é um usuário dedicado do
  Windows para a IA (como o sandbox do Claude Code), que pede administrador
  uma vez.

## Fatia `quick` (janela rápida)

O terminal que desce do topo da tela com um atalho global (o ⌃` do Mac). A janela é a metade passageira: o
shell é uma aba do workspace `quick` do keepd, que sobrevive à janela, ao app e ao login, e que nenhuma outra
parte da janela lista. Código: `src-tauri/src/quick.rs` (atalho, janela, deslize), com `quick/geometry.rs` (as
medidas e as curvas) e `quick/shortcut.rs` (o atalho e a tecla do layout) à parte para serem testados sem janela;
`src/quick/` (a página do painel, o teclado dele, o que a janela principal mostra), `src/quickWorkspace.ts` (o
filtro) e `capabilities/quick.json`.

Conferida no Mac pelo roteiro do app (`src/e2eQuick.ts`, sete passos contra um keepd de verdade: atalho,
geometria, workspace oculto, shell vivo, volta ao mesmo shell, troca do atalho) e à mão, com um atalho de teste
apertado por tecla de verdade pelo HID: a entrada, a saída, o clique fora, o shell que acaba, o tema e o zoom
lidos do estado, a paleta, as Configurações, o atalho recusado e a sugestão. O que é só do Windows foi
compilado (`cargo check --target x86_64-pc-windows-msvc`) e não rodou num Windows; o CI confere o que a janela
real pode dizer de si (o atalho entregue e a geometria; o foco não: uma máquina sem ninguém na frente pode não
dá-lo).

- [x] O workspace `quick` é invisível para o resto: sai de `api.list` e `api.search` (`quickWorkspace.ts`), e
  portanto da barra lateral, do Ir para, da paleta, da busca em tudo, da ordem e do restauro (um keepd só com ele
  conta como vazio para o `restoreIfEmpty`, pelo código: não exercitado); o retrato do core já o ignorava (`RAPIDO`). Visto no Mac: a barra lateral
  sem ele, `keep ls` com ele, `state.json` sem uma palavra sobre ele.
- [~] Atalho global Ctrl+` (`tauri-plugin-global-shortcut`, `RegisterHotKey`). No Windows o atalho é registrado
  pela tecla que o layout em uso dá àquele lugar do teclado (`MapVirtualKeyW` por scancode, depois a tabela do
  `global-hotkey`, que é a do layout US), para que a tecla à esquerda do 1 seja a mesma em US, ABNT2, alemão e
  AZERTY, e uma letra seja a do lugar, não a que digita (como o `kVK_ANSI_Grave` do Mac). A conta é pura e
  testada com layouts de mentira; a chamada ao sistema e o que ela devolve num ABNT2 de verdade não foram vistos
  (a suposição é que o thread tem o layout em uso).
- [x] Configurável em Configurações, Janela rápida: Alterar (aperta o novo), Usar o padrão, Abrir agora. Fica em
  `quick.json` ao lado do `state.json` (só o que a pessoa escolheu). Recusa Esc e um atalho sem Ctrl, Alt ou Win
  (a não ser tecla de função); o novo é tomado antes de soltar o antigo, então um recusado deixa tudo como estava.
- [x] Atalho recusado pelo sistema (outro programa o tem): aviso ao abrir o app, o motivo nas Configurações e um
  atalho livre para pôr no lugar (Ctrl+Shift+`, Ctrl+Alt+`, Ctrl+Shift+K, Ctrl+Alt+Espaço: o que se pode tomar
  agora, provado tomando e devolvendo), com um botão que o usa. Visto no Mac com um atalho que ele não registra.
- [x] Segunda janela `quick`, feita na primeira vez e reaproveitada: sem moldura, sempre no topo, fora da barra de
  tarefas, na largura do monitor onde está o ponteiro e 42% da altura útil, pendurada no topo da área útil (as
  medidas de `QuickTerminal.swift`, testadas em Rust com monitores de coordenada negativa e ponteiro entre
  monitores). Desliza de cima em 0,18 s (ease-out) e sai em 0,15 s (ease-in), as curvas do Core Animation, e um
  deslize novo vira de onde a janela está. Some ao perder o foco que teve; fechá-la (Alt+F4) só a esconde, para
  reaproveitá-la (isso não foi exercitado: no Mac de desenvolvimento nada fecha uma janela sem moldura). Esc é do
  programa, como no Mac. A primeira vez espera a página desenhar (até 3 s) para não entrar em branco.
- [~] No Windows: a sombra do sistema como borda (`shadow`), sem o arredondamento nem o filete do DWM
  (`DWMWA_WINDOW_CORNER_PREFERENCE`, `DWMWA_BORDER_COLOR`), e a janela vai para a área de trabalho virtual em uso
  (`IVirtualDesktopManager`, o `canJoinAllSpaces` do Mac). A janela sem moldura com sombra é, no Windows, maior que
  o painel (a borda invisível do quadro: 8 px nos lados e embaixo, 1 em cima no Windows 11, a escala do monitor), então
  o que se posiciona é a parte desenhada (`Margins`, medida na própria janela pela diferença entre a posição interna
  e a externa) e o roteiro compara essa parte com o lugar pedido. Só compilado. O foco é pedido de novo até quatro vezes
  se o sistema demora a dá-lo (o Windows só dá o teclado a quem recebeu a última entrada).
- [~] Os cantos de baixo arredondados em 10 px e o fundo translúcido do painel do Mac (fatia `glass`). A janela
  rápida é sempre transparente no Windows (`glass::made_transparent_for_corners`; no Mac `transparent` pede API
  privada, e lá o painel segue como estava) e a página redonda só os dois cantos de baixo
  (`html.quick-round .quick-shell`, `styles-glass.css`), o de cima rente à tela como o painel do Mac. Escolha:
  o DWM do Windows 11 só arredonda os quatro cantos (`DWMWCP_ROUND`), e os de cima deixariam um vão na borda da
  tela; esconder esses dois pondo a janela para fora da tela mudaria a geometria que a fatia `quick` provou no CI
  (largura do monitor, 42% da altura, deslize de 0,18 s); então o arredondamento do sistema continua desligado
  (`soften_the_frame`) e vale o CSS no 10 e no 11, igual. Preço: a sombra é a do retângulo da janela e deixa um
  quadradinho nos cantos redondos. O fundo translúcido do painel segue a opção da janela principal (mesmo alfa, mesmo
  material, lidos do estado a cada entrada); desligada, o painel é opaco, só com os cantos. Compilado no Windows pelo
  CI e pelo roteiro (`e2eGlass.ts` confere que a janela rápida é transparente; o passo de geometria da fatia
  `quick` continua exigindo o painel no lugar certo); a aparência dos cantos e da sombra não foi vista.
- [x] A página `?quick=1` (a mesma página, `main.tsx`) mostra só o primeiro terminal vivo do workspace, sem barra
  lateral nem fileira de abas, nas margens do painel do Mac (8 nos lados, 6 em cima, 8 embaixo). Se o shell
  acaba, abre outra aba, inclusive quando o keepd devolve o número da que morreu. Tema, fonte, zoom e cursor são os
  da janela principal, lidos do `state.json` a cada entrada por `quick_look`, que só lê (não faz as recuperações,
  os avisos nem o travamento do `load_state`) e que nada grava: o estado é da janela principal. Teclado (a tecla
  que não é da janela é de `terminalKey`: Kitty, Ctrl+C numa seleção, Ctrl+X, Shift+Enter), menu de contexto,
  arquivos soltos e a pergunta da colagem de várias linhas são os de uma aba. Vistos no painel: as teclas da
  janela engolidas sem deixar caractere no shell, Ctrl+Shift+L, o menu de contexto (Limpar a tela, e o teclado
  volta ao terminal). Não exercitados nele: copiar e colar (a área de transferência é da pessoa), soltar
  arquivos e a pergunta da colagem de várias linhas; são o código das abas, ligado à página do painel.
- [x] "Janela rápida" na paleta, com o atalho em uso desenhado, ligada por `registerCommand` (`quick/main.ts`).
- [x] Ciclo de vida: a janela é do mesmo processo (o single-instance não vê um segundo app); fechar a janela
  principal sai do app, como no Mac, e leva a rápida junto; sem isso a rápida escondida contaria ao Tauri como
  janela aberta e deixaria um processo sem nada à vista (`on_run_event`); sair deixa o keepd.
- [ ] No Mac, o `work_area` do tao não desconta a barra de menus, e o painel de desenvolvimento a cobre; no
  Windows é o `rcWork`, que desconta a barra de tarefas.
- Para quem for ver no Windows: o `app.log` (`%LOCALAPPDATA%\Keep\app.log`) diz, com `janela rápida:`, se o atalho
  foi registrado, quanto a página levou a ficar pronta e se a janela recebeu o foco ao entrar; com a variável
  `KEEP_QUICK_TRACE=1` ele também registra cada passo do deslize e cada ganho e perda de foco. O VS Code usa
  Ctrl+` para o terminal dele, e o atalho global o toma enquanto o Keep estiver aberto: quem usa os dois escolhe
  outro nas Configurações.

## Fatia `windows` (várias janelas)

Cada janela é uma página (um webview) com o seu próprio estado, como cada `MainWindowController` do Mac sobre a
mesma `Session`; o que as páginas têm de combinar vive uma vez só no app (`src-tauri/src/windows.rs`), e o modelo
puro (quem lista o quê, guardar, ir para, as órfãs, a marca, o arrasto) está em `src/windowModel.ts` e
`src/windowState.ts`, com testes. Com uma janela só nada mudou: o roteiro do app (`src/e2e.ts`, 51 passos contra
um keepd de verdade) passa igual, e `state.json` de uma janela só é lido sem perder nada.

Conferido no Mac pelo roteiro (`src/e2eWindows.ts`: a janela que o próprio roteiro abre responde a ele por eventos)
e à mão (abrir, ir para, fechar, sair e reabrir com duas janelas). O que só o Windows real mostra está marcado.

- [x] Nova janela: Ctrl+Shift+Alt+N (o ⇧⌘N do Mac, cuja tecla no Windows já é "Novo workspace", com o Alt que a
  paleta também leva), "Nova janela" na paleta e no menu da fileira de abas. Nasce vazia, do tamanho da de origem,
  24 px abaixo e ao lado (maximizada se a origem estiver), com a barra lateral (largura, abas verticais) da primeira
  janela. O que o app pôs é devolvido a quem pediu (o roteiro confere): um gerenciador de janelas que maximiza toda
  janela nova (o do Mac de desenvolvimento) fala depois disso.
- [x] Lista de workspaces por janela: a ordem é da janela (`order`, que também lembra o lugar do que foi guardado);
  os guardados (`hidden`) são de todas, como o put-away.json do Mac. A janela mais antiga toma o que ninguém lista
  (criado pela linha de comando, ou enquanto o app não rodava: `placeOrphans`). Ir para adota o workspace na janela
  (no fim da lista, ou onde ela o lembrava) e o tira dos guardados; "Remover da barra lateral" (e "Remover este
  workspace da janela") só tira da lista desta janela se outra o lista, e guarda de verdade se for a última.
- [x] O que é do app e o que é da janela: de todas, os nomes dados, a ordem das abas, a última aba de cada
  workspace, os guardados, o daemon, o zoom, a aparência, o tema, a fonte e o cursor; de cada janela, a lista, o que
  está recolhido, as abas verticais, a barra lateral e a aba em frente. Uma janela diz tudo ao app numa mensagem
  (`window_sync`: o que mudou no que é de todos, o que lista e mostra, a ficha própria) e o app diz a todas numa
  (`keep://sync`, na ordem em que as mudanças foram feitas, inclusive a de quem as fez): um workspace guardado pela
  última janela que o listava sai da lista dela e entra nos guardados de uma vez, e a janela mais antiga nunca o vê
  como "de ninguém". A lista das janelas leva uma versão que só cresce.
- [x] `state.json` (versão 2): `shared`, mais `windows.<rótulo>` (`main`, `w1`, `w2`…, o mesmo espaço que o Mac chama
  de slot e reaproveita: a janela nova herda a ficha da que fechou). Tudo é lido, mudado e gravado de uma vez no
  Rust, sob uma trava, com as cópias rotativas, a recuperação e o aviso da fatia `ai`. O formato de antes (um objeto
  só) vira o `shared` e a ficha de `main`. A janela rápida lê o estado em uma peça só (`windows::look`) e continua
  sem gravar nada.
- [x] A marca da aba que outra janela mostra: duas janelas sobrepostas depois do título, na fileira e na barra
  lateral (o `macwindow.on.rectangle` do Mac), com o texto "Aberta em outra janela".
- [x] A mesma aba em duas janelas são dois visualizadores no keepd (o roteiro vê `clients` = 2). O terminal fora de
  vista numa janela diz ao keepd 0×0 ("não estou olhando") só quando há mais de uma janela: com uma, ele segue
  dizendo o seu tamanho, como sempre fez. A aba adormecida (hibernação) larga a ligação, como antes.
- [~] Arrancar a aba da fileira: puxar 40 px para cima ou para baixo da faixa dela pendura uma cópia no ponteiro e
  fecha o vão; solta, abre uma janela do tamanho da origem com a aba debaixo do ponteiro (o mesmo lugar da fileira)
  ou a entrega à janela que está debaixo dele (a mais à frente das que o contêm: `window_under`, por geometria e
  pela ordem em que as janelas estiveram à frente); a janela de origem segue para a aba vizinha se era a que a
  mostrava, e a aba continua no workspace. Conferido no Mac com os eventos de ponteiro da própria página e testado
  por testes (geometria, janela sob um ponto); o ponteiro de verdade fora da janela no WebView2 e a ordem real das
  janelas no Windows não foram vistos.
- [x] Fechar uma janela com outras abertas põe de lado (guardados) o que só ela listava, sem passar para outra
  janela (`Session.removeWindow` do Mac: o pedido da fatia dizia que passa para a primeira, mas o código do Mac
  guarda; seguimos o código) e esquece a ficha dela. Fechar a última é sair: não guarda nada e a ficha fica. Sair
  com várias abertas também não guarda nada (o app sabe que está saindo).
- [~] Abrir as janelas da última vez: a janela mais antiga as abre depois de o daemon ter as abas e de saber o que
  foi das antigas (o número da aba em frente de cada uma é levado ao novo, ou esquecido), com a lista, a aba e o
  quadro (posição, tamanho, maximizada), e só em monitor que existe (senão o sistema escolhe o lugar). Visto no Mac
  reabrindo o app com duas janelas; o quadro de uma janela maximizada e o monitor que some só no Windows real.
- [x] As rodadas do núcleo que mudam alguma coisa (restauro, `continuar`, os nomes, `sincronizar`, índice de
  worktrees, renovar logins) são da janela mais antiga; as que só leem (uso, abas) rodam em cada janela.
- [x] Quando uma janela cria, fecha ou move uma aba, as outras perguntam ao daemon na hora (`keep://refresh`) em
  vez de esperar a rodada do segundo.
- [x] Capabilities: `windows: ["main", "w*"]` (o Tauri aceita padrão); as janelas se criam em código a partir da
  configuração da primeira (sem moldura no Windows, a barra de título do Mac), com o filtro do plugin de estado de
  janela só para `main`.
- [x] Um workspace feito numa janela que não é a mais antiga não aparece também na mais antiga: com várias janelas,
  ela só toma o que ninguém lista depois de 1 s sem ninguém o listar (`ORPHAN_GRACE_MS`, `settledOrphans` em
  windowModel.ts); antes, se perguntasse ao daemon no pulso de 200 ms em que a outra ainda não tinha dito que o
  lista, tomava-o também. Com uma janela só, toma na hora, como antes. Passo do roteiro no CI do Windows (a mais
  antiga pergunta ao daemon a cada 40 ms enquanto a outra cria o workspace); sem a carência, o passo falha.
- [ ] Não testado: o roteiro das janelas passa no CI do Windows, mas o ponteiro de verdade
  fora da janela no WebView2, vários monitores, a janela mais antiga fechando e passando a vez (só raciocinado e coberto
  pelos testes do Rust), a janela rápida com várias janelas abertas. No Mac de desenvolvimento um gerenciador de janelas
  maximiza toda janela nova, e o roteiro das janelas só olha onde o app as pôs. Passos de outras fatias (janela rápida:
  atalho global) falharam de vez em quando neste Mac com outras sessões usando a tela e o atalho.
- [-] Tela cheia por janela no estado: o Mac também só guarda o quadro; a janela volta no quadro, não em tela cheia.
- [~] Janela rápida global (Ctrl+`), com o workspace `quick` oculto: feita na fatia `quick`, acima.

## Do Mac 0.3.50 a 0.3.56 (painel de arquivos, barras arredondadas, seleção com Shift)

Feito em 18/11/2026 sem um Windows: provado pelo vitest, pelo `cargo test` do app (no Mac) e pelo `cargo check
--target x86_64-pc-windows-msvc` do `chat_files.rs` isolado (o do app inteiro para no `llvm-rc` do ícone, que esta
máquina não tem). Nada disto foi visto na WebView2 nem com um Claude Code de verdade no Windows.

- [~] Painel de Arquivos da conversa (`ChatFilesPanel.swift`): botão "Arquivos" na ponta direita da barra do Claude
  (`ui/AiStatusBar.tsx`, só para o Claude, aceso com o painel aberto), painel à direita do terminal
  (`ui/FilesPanel.tsx`) com "Gerados", "Enviados" e "Downloads", cada um uma tabela de Nome (sem a extensão), Tipo,
  Modificado (dd/MM HH:mm) e Tamanho; o clique no título ordena (uma ordem para as três, a mais nova primeiro até o
  primeiro clique) e o segundo inverte a seta; duplo clique abre como o clique num caminho do terminal (`openFound`:
  o que rodaria é mostrado no Explorer), menu de contexto Abrir / Mostrar no Explorer / Copiar caminho. Borda
  esquerda arrastável (a margem entre o terminal e o cartão): no máximo 1/3 da tela, abaixo de 120 px fecha
  guardando a largura de antes, largura lembrada (`localStorage`, a mesma em todas as janelas), padrão 360. Mostra a
  conversa do painel em frente e só ao lado de um Claude Code; relido a cada 2 s com o painel aberto.
  A regra das listas é a do `ChatFilesReader` do Mac, em Rust (`src-tauri/src/chat_files.rs`, comando `chat_files`,
  um leitor por transcrito, os 16 últimos guardados): o transcrito (`transcript_path` e `session_id` do arquivo de
  status que a barra já lê) é lido só no que cresceu; "Gerados" = entregue por SendUserFile, ou citado numa resposta
  (pelo caminho, ou pelo nome quando único entre os candidatos) e escrito pela conversa (Write, NotebookEdit) ou
  criado desde o início dela; "Enviados" = caminhos no texto humano (`origin.kind == "human"`, sem
  `isCompactSummary`, sem começar com "<"), imagens coladas em base64 gravadas em
  `%LOCALAPPDATA%\Keep\conversas\<sessão>` (apagadas 30 dias depois do último uso) e `~\.claude\uploads\<sessão>`;
  "Downloads" = a pasta Downloads que o Windows diz (`SHGetKnownFolderPath`), sem ocultos nem arquivos de sistema.
  O que muda do Mac: caminhos `C:\…`, `C:/…`, `\\servidor\…`, `file:///C:/…`, `~\…` e os do Git Bash e do WSL
  (`/c/…`, `/mnt/c/…`, que é como o Bash do Claude Code no Windows escreve) entram; a barra invertida só escapa um
  espaço; nomes comparados sem caixa; os comandos do PowerShell do Claude Code contam como os do Bash; nada que esteja
  em outra máquina da rede é consultado (o Windows entregaria o login da pessoa ao servidor), e o transcrito também
  não. Testes: os casos de `tools/chat-files-test/main.swift` em `chat_files::tests` (16 testes, a criação antiga
  posta pelo `FileTimes::set_created`, que só existe no Mac e no Windows), mais caminhos do Windows, data ISO,
  sessão como nome e não caminho; ordem, textos e largura em `chatFiles.test.ts`. Sabotagens conferidas: tirar a
  exigência de citação dos Gerados e aceitar origem não humana nos Enviados derrubam os testes.
- [~] Arrastar uma linha do painel para a conversa digita o caminho como um arquivo solto (`typeDropped` em
  `input.ts`, o mesmo do arrasto do Explorer, com o painel sob o ponteiro aceso). Pelo ponteiro, não pelo arrasto do
  HTML, que o WebView2 entrega ao soltar de arquivos da janela (`drag.ts`).
- [ ] Arrastar uma linha do painel para fora (Explorer, outros apps) como cópia: pede um `DoDragDrop` do OLE com um
  `CF_HDROP`, que o Tauri não tem; o plugin `tauri-plugin-drag` (ou código nativo novo em `src-tauri`) daria. Fica
  para quando se aceitar o plugin nativo.
- [~] Nome solto de arquivo na tela abre pela pasta citada perto dele (`LinkOpener.foldersNamed(in:near:)` e
  `file(named:in:)`): `foldersNamed` e `inFolders` em `paths.ts`, as pastas das 20 linhas em volta, a mais perto
  primeiro, tentadas depois da pasta do shell (`links.ts`, no sublinhado, no clique e no menu). Testes em
  `paths.test.ts`, com sabotagem da ordem, do alcance e das grafias.
- [~] Barras arredondadas como as do Finder (`FloatingPanelBackdrop`): a barra lateral e o painel de Arquivos são
  cartões de cantos de 18 px, a 8 px das bordas da janela, aro de 1 px (branco 8% no escuro, preto 7% no claro,
  `--panel-rim` em `theme.ts`), a margem na cor da janela, o conteúdo cortado pelos cantos. A margem é a sombra do
  cartão cortada pela barra, para o fundo translúcido (fatia `glass`) não pintar duas vezes. A margem da barra arrasta
  a janela.
- [~] A barra lateral nunca esconde os ícones da fileira do topo (`SidebarHost.holdWidth`): a largura mínima é a da
  fileira medida (zoom, bateria quando aparece, botão de recolher) mais o recuo e o cartão, refeita quando o zoom ou a
  bateria a mudam (`sidebarFloor` em `state.ts`, testado). O Windows não tem a hora na fileira.
- [ ] A barra lateral tem a menor largura que não corta nada (0.3.273, pedido de 10/12/2026): a da maior linha à vista
  (nome do workspace, linha da aba com número e marcas, linhas do rodapé), até 1/3 da tela, e só passando disso a
  linha se corta com reticências. Refeita quando uma aba abre, fecha ou muda de nome; a janela não muda de tamanho.
  Sem arrastar e sem largura lembrada: só se mostra ou se esconde. Mac: `SidebarHost.holdWidth` fixa o mínimo e o
  máximo do item no valor medido, `keptWhole` em cada linha de aba, o divisor sem área de arrasto;
  `tools/sidebar-width-test.sh`. Windows: ainda arrasta e lembra a largura.
- [x] Rodapé do Jev: o bloco aberto traz **Jev** e, na linha seguinte, **OpenRouter** com a lixeira.
  O gasto de 30 dias por extenso aparece com barra, valor e chavinha. **Saldo** vem antes do valor, alinhado à direita
  com o gasto, e **Pôr Crédito** fica na coluna da chavinha. Dobrado, fica só uma linha com **Jev · OpenRouter**, a figura de 30 dias e a chavinha.
- [~] Shift+← / Shift+→ no prompt do Claude Code marcam texto: no xterm.js a tecla ia ao Claude Code, que só move o
  cursor. Agora, dentro da caixa do prompt, a seta vai sem o Shift e a seleção do terminal é desenhada do começo da
  marca até o cursor, depois que o cursor do programa chega lá (`markByArrow` em `input.ts`; `arrowStep` e `markSpan`
  em `cut.ts`, testados com os casos do Mac e com sabotagem). Ctrl+C e Ctrl+X agem sobre ela; Backspace e Delete a
  tiram (pelas teclas do `keysToCut`); qualquer outra tecla ou um clique a soltam. Fora da caixa, a tecla segue ao
  programa (o PSReadLine tem a sua seleção). Digitar por cima da marca não a substitui (o Windows não tem o
  `eraseSelectionBeforeTyping` do Mac).
- [~] No tema escuro, a aba escolhida e o workspace em uso na barra lateral têm fundo sólido #222222, em foco e fora
  dele, sem vidro nem contorno (`capsule(chosen:)` e `rowBackground`); o workspace ganhou a moldura atrás do
  cabeçalho. O tema claro não muda.
- [~] Com a barra lateral à vista, a fileira do topo mostra só a aba em uso; oculta, todas (`stripTabs` em
  `tabOrder.ts`, testado). A aba sozinha ainda se arranca para outra janela; mudar a ordem fica na barra lateral. Os
  passos do roteiro que mexem nas outras abas da fileira (`e2eTabs.ts`, `e2eWindows.ts`) escondem a barra lateral
  enquanto rodam (`withFullRow`); não rodaram depois da mudança.

## Aba geral de cada workspace (0.3.71)

- [x] A aba geral (`keep geral`, docs/restauro.md) vem do núcleo, que roda com o `keep continuar` que o app já pede.
  O app pergunta qual é a cada 5 s (`readGeneral` em `iaChores.ts`) e a põe primeiro (`generalFirst` em
  `tabOrder.ts`, testado). Desde a 0.3.73 o cabeçalho do workspace é a aba geral, na mesma linha, como no Mac: o
  clique entra nela, a cápsula de escolhida (ou a cor de "espera você") vai ao cabeçalho, e ela não se repete
  embaixo (`WorkspaceGroup` em `Sidebar.tsx`, `styles.css`). Sem símbolo. Na 0.3.74 o nome leva a cor e a mão da
  aba geral, e o workspace criado (`createWorkspace` em `store.ts`) chama `keep geral iniciar`: a primeira aba já é a
  geral, no Claude. Não visto no app do Windows.
- [x] 0.3.75: a aba cujo turno acabou fora de vista fica com a cápsula verde-limão das mensagens da pessoa (#a3e635),
  letra preta, até ser aberta (Mac: `ClaudeActivity.doneUnseen` e `unseenDone` na `Session`; Windows: `unseenDone` em
  `store.ts`, `unseen` em `tabLook.ts`); vale também para o nome do workspace, que é a aba geral. Não visto no app do
  Windows.
- [x] 0.3.76: no cabeçalho do workspace, sob o ponteiro, o zzz (hibernar o workspace: a aba geral e as de baixo, com
  aviso; `sleepWorkspace` em `iaChores.ts`) e o × (o `closeWorkspace` de sempre, com o aviso dele). O workspace novo já
  nasce desenhado com a aba geral, sem a aba que aparecia e sumia da lista. Não visto no app do Windows.
- [x] 0.3.77: o zzz e o × do cabeçalho do workspace ficam sempre à mostra, na tinta da pasta e do + (mais clara sob o
  ponteiro), sem o círculo; o zzz apertado pulsa até o núcleo responder, como o da aba. Não visto no app do Windows.
- [x] 0.3.78: aba do Claude com workflow ou agente listado rodando sob a caixa (`◯ nome ███░░ 5/7`) fica na cor de
  espera mesmo quando o turno terminou com texto, sem a linha "Waiting for … to finish" (`readActivity` em
  `claude.ts`). Não visto no app do Windows.
- [x] 0.3.79: no cabeçalho do workspace, um ponto por aba de baixo em atividade, na cor do título dela (ou da marca ✳/◆),
  com borda preta fina; sobre a cápsula verde-limão e a laranja, botões e nome do programa em tinta escura
  (`Sidebar.tsx`, `styles.css`). Não visto no app do Windows.
- [x] 0.3.82: o cabeçalho do workspace só fica verde-limão quando a aba geral terminou fora de vista e nenhuma aba de
  baixo está em atividade (trabalhando, esperando workflow ou esperando a pessoa; hibernada ou encerrada conta como
  terminada); até lá, fica como aba terminada comum, com os pontos das ativas. A regra é uma só nos dois lados
  (`ClaudeActivity.holdsHeader` em `Snapshots.swift`, aplicada em `generalTab(of:)` do `WorkspaceSidebar.swift`;
  `holdsHeader` em `claude.ts`, aplicada pelo `held` do `tabLook` em `Sidebar.tsx`), testada em
  `tools/tab-colours-test.sh` (com duas sabotagens) e em `claude.test.ts`. A rodada do adormecer passa a cada
  minuto nos dois apps, e o rodapé mostra o aviso de troca de conta sem pedido (`aviso` do `keep ia sincronizar`).
  Não visto no app do Windows.
- [x] 0.3.84: o cabeçalho do workspace, que é a aba geral, mostra a conta dela ("(IA·1)") e a seta do menu de IA e conta,
  como a linha da aba: à mostra com a aba geral escolhida ou sob o ponteiro (`Sidebar.tsx`, `styles.css`). Não visto no
  app do Windows.
- [x] 0.3.85: chavinha por conta no rodapé (antes das setas): desligada, nenhuma conversa usa a conta e o consumo segue medido
  (`setAccountOff` em `iaStore.ts`, `off` em `ia.ts`, testado). Não visto no app do Windows.
- [x] 0.3.91: o botão do Jev no bloco "Jev · OpenRouter", na coluna das chavinhas das contas (`JevSwitch`), e o símbolo
  do serviço (`✳` Claude, `◆` Codex) em cada conta (`EngineMark`), em `UsageFooter.tsx`. Compilado e no vitest; não
  visto no app do Windows.
- [x] 0.3.94: os valores do OpenRouter em reais pela PTAX do dia, com spread de 2% e IOF de 3,5% (`money`, `cambioHelp`
  em `ia.ts`; o câmbio vem do núcleo, `keep_ia::ptax`), no rodapé, nas dicas e na barra do Claude. Testado no
  vitest; não visto no app do Windows.
- [x] 0.3.93: o workspace recolhido com uma aba dele na tela fica marcado como a aba escolhida (`shownHere`, classe
  `shown-here` em `Sidebar.tsx`); aberto, a marca volta para a aba. Compilado; não visto no app do Windows.
- [x] 0.3.92: a barra lateral não estreita a ponto de cortar o nome de um workspace ou a linha de uma conta do rodapé
  (`wholeRowsWidth` em `Sidebar.tsx`: cópia da linha com cada parte inteira, `.measure-whole`), até a largura máxima.
  Compilado; não visto no app do Windows.
- [~] 0.3.105 e 0.3.106, feitos na 0.3.109 sem um Windows (vitest, `cargo test` do app no Mac):
  - o painel de Arquivos nas conversas do Codex: o botão "Arquivos" da barra aparece também no Codex
    (`AiStatusBar.tsx`); a conversa é achada pelo nome que o Codex 0.173 escreve na linha de status depois da pasta
    (`readCodexModel`, `thread` em `aiStatus.ts`) e pelo `session_index.jsonl` dele (`chat_files::codex_source`,
    comando `codex_chat`, perguntado de novo a cada 5 s enquanto a conversa não tem nome); o rollout é lido pelo
    mesmo leitor (`take_codex`: `UserMessage`, `AgentMessage` com os links Markdown, `FileChange`,
    `CommandExecution`). Não visto no app do Windows.
  - as mensagens da pessoa numa conversa do Codex na cor 8 do tema (verde-limão no Keep Escuro): o filtro passou
    para `keep-proto` (`ground.rs`), e a sessão do app o aplica ao que a aba escreve (`sessions.rs`, `tint`), com
    o fundo do tema que a página dá ao anexar (`groundOf` em `theme.ts`). Não visto no app do Windows.
  - 0.3.110: o clique num nome de arquivo solto que o Codex imprime (`relatorio.pdf`, sem pasta) abre o arquivo: as
    pastas dos arquivos da conversa (`Reader::folders`, comando `codex_folders`; no Mac,
    `ChatFilesReader.codexFolders`) somam-se às que a tela nomeia perto do clique (`folders` do `LinkEnv`, em
    `links.ts`), perguntadas de novo a cada 10 s enquanto a aba mostra o nome da conversa. O nome da conversa passou
    a seguir com o modelo quando o rodapé sai da tela (`kept.thread`). Não visto no app do Windows.
- [~] 0.3.115: o app segura o computador acordado enquanto roda (no Mac, `beginActivity(.userInitiated)` em
  `main.swift`; no Windows, 0.3.116, `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED)` no `setup` de
  `lib.rs`). docs/restauro.md, "Com a tela bloqueada ou a tampa fechada". A tampa fechada no Windows segue a opção de
  energia "Ao fechar a tampa". No Windows só compilado.
- [~] CLI de controle (`keep ls --json`, `ver`, `enviar`, `esperar`, `estado`; README, "Controle pela linha de
  comando"): o CLI e o daemon são o núcleo, os mesmos nos dois sistemas. O app do Windows lê o estado de cada aba
  pelo `List4` (`daemon.rs`), pinta a aba como a vez de uma IA (`saidActivity` em `claude.ts`, aplicado em
  `tabActivity` de `store.ts`, testado no vitest) e mostra o texto ao lado do título na barra lateral (`tab-said`) e na
  dica da aba. Compilado e no vitest; não visto no app do Windows. Fica de fora no Windows: o `keep estado` pela
  sequência no terminal (OSC 7501), o caminho de quem não alcança o daemon. Lá o `keep estado` chega pelo pipe; a IA
  presa a uma pasta roda com token restrito (`confinar_win.rs`), que provavelmente não abre o pipe (não conferido), e
  nesse caso o estado dela não chega. A sequência não foi feita lá porque o ConPTY só repassa uma OSC desconhecida
  conforme a versão dele, e não há um Windows para conferir; por isso o teste dela
  (`a_program_says_its_state_and_its_exit_through_the_terminal` em `crates/keepd/tests/state.rs`) é só do unix.
- [~] O código de saída de cada comando no zsh (`crates/keepd/src/zsh.rs`, `integracao.zsh`; README, "Controle pela
  linha de comando"): o daemon abre o zsh da aba com um `ZDOTDIR` dele que anuncia `OSC 133;D` a cada comando, e o
  `keep esperar` passa a dizer o código sem ajuda do comando. Só do unix (macOS e Linux). Fica de fora no Windows: o
  gancho de prompt do PowerShell (`powershell_hook` em `workspace.rs`) não anuncia o código. Não foi feito porque o
  `$?` e o `$LASTEXITCODE` do PowerShell pedem cuidado (comando nativo ou cmdlet, Ctrl+C, linha vazia) e não há
  PowerShell neste Mac nem um Windows para testar o prompt de toda aba; lá o `keep esperar` segue dizendo o fim do
  comando sem o código.

## Desfazer o fechamento de aba e notificações (0.3.119)

Pedido de 04/12/2026. O núcleo é o mesmo nos dois apps: o keepd guarda a aba fechada por 1 minuto, fora de toda lista
e com o shell rodando (`ClientMsg::CloseLater`, `Reopen`, `EndClosed`; `crates/keepd/tests/reopen.rs`), e a rodada de
memória do keep-restauro encerra primeiro as abas seguradas quando a memória aperta (`tests/memoria_fechadas.rs`).
Feito no Windows sem um Windows: vitest, `tsc` e `cargo check`/`cargo test` do app no Mac.

- [~] Fechar aba ou painel de forma reversível (`closeHeld` em `store.ts`, com a pergunta dizendo o prazo), e
  Ctrl+Shift+Alt+T ou "Reabrir a aba fechada" na paleta (`reopenClosedTab`): a aba volta com o mesmo número, no lugar
  de onde saiu, e a janela devolve o que esqueceu com ela — o nome, o lugar na fileira (`tabOrder`) e o lugar e o nome
  do workspace que saiu com a última aba. O painel reaberto volta ao lugar dele e recebe o teclado. Keepd de antes do
  "reabrir": fecha de vez, como antes. O que a janela guarda é da janela que fechou: reaberta por outra janela, a aba
  volta no lugar que o keepd guarda, sem o nome que a janela tinha dado (no Mac, os nomes não se perdem: o app inteiro
  é um processo só). Testado no vitest (o atalho em `logic.test.ts`, a paleta em `palette.test.ts`);
  não visto no Windows de verdade.
- [~] A Lixeira das worktrees espera o prazo (`trashWhenEnded`, `expire`): a lista é feita na pergunta, a ida espera
  o keepd encerrar a aba, e a aba reaberta fica com elas. Diferença do Mac: se a janela que fechou a aba fechar antes
  do prazo, a lista se perde, e é a varredura das órfãs que leva a worktree depois (20 min de carência); o Mac encerra
  na saída o fechamento seguro que tem worktrees e as move, e a saída espera.
- [~] Notificações (`notify.ts` decide o que é notícia, igual ao `TabEvent` do Mac; `notifyStore.ts` manda, com o
  `tauri-plugin-notification` 2.8): fim do turno e pergunta do Claude ou do Codex, a aba que diz que concluiu ou que
  está bloqueada (`keep estado`), comando de mais de 30 s que termina. Só a janela mais antiga manda (todas leem as
  mesmas abas); nada sai da aba que uma janela em frente mostra (`isFocused` de cada janela pelo rótulo). Título = nome
  da aba, corpo = o que aconteceu, nunca o texto da conversa; um número por aba (`idOf`), então a nova toma o lugar da
  velha, e a mesma notícia da mesma aba em menos de 20 s não se repete. O clique (`onAction`, `tap`) abre a aba na
  janela que a mostra ou na que mandou. Interruptor nas Configurações (`NotifySettings`), no menu da IA da aba e na
  paleta, guardado no estado comum das janelas (`notify`). Limites do Windows: o toast só sai com o app instalado (no
  `tauri dev`, com o nome e o ícone do PowerShell), e o clique só é avisado enquanto o toast está na tela (na Central
  de Ações o Windows só abre o app). Testado no vitest (`notify.test.ts`, 12 testes, duas sabotagens vistas cair); não
  visto no Windows de verdade.
- [ ] O passo do roteiro de ponta a ponta que fecha a aba com worktree (`e2e.ts`) passou a esperar o minuto de reabrir
  antes de conferir a Lixeira; não rodou no Windows.

## Keep em servidores remotos, fatia 1 (0.3.122)

Pedido de 04/12/2026 (desenho em `docs/remoto.md`): o cliente `keep` anexa ao keepd de outro computador por um túnel
sobre o `ssh`. Feito no cliente do macOS e do Linux, com o servidor Linux ou macOS.

- [ ] `keep <host>:<workspace>`, `keep <host>:` e `keep ls --host` no cliente do Windows. O túnel é um par de sockets
  unix (o cliente fala com uma ponta como fala com o socket local, e a outra é a entrada e a saída do `ssh`) sobre uma
  conexão compartilhada (`ControlMaster`), e nenhum dos dois existe lá: a biblioteca padrão do Rust não cria par de
  sockets no Windows, e o OpenSSH do Windows não tem `ControlMaster`. No Windows, `keep ls --host` diz isso e sai com
  2, e `keep host:ws` segue abrindo um workspace local com esse nome, como antes. O caminho para fazer: um tipo de
  conexão sobre os pipes anônimos do `ssh.exe`, um login por conexão; não feito por não haver um Windows para testar.
- [-] Servidor Windows (o keepd do Windows alcançado por SSH): fora das quatro fatias, porque a linha remota é `sh` e o
  keepd do Windows atende num pipe nomeado.
- [-] O keepd conferir o usuário do par (`peer_is_owner`): só unix; no Windows o descritor de segurança do pipe já o
  fecha às outras contas.
- [-] O socket fora do `/run/user` e o keepd em sessão própria (`setsid`): só Linux e unix; no Windows o keepd já nasce
  fora do console e do job de quem o inicia (`spawn_daemon`).

## Keep em servidores remotos, fatia 2 (0.3.123)

Reconexão automática do anexo, hosts nomeados (`keep host add|rm|ls`, em `~/.config/keep/hosts.json`), `keep host
instalar` e `ver`, `enviar` e `esperar` com `--host` (`docs/remoto.md`). Feito no cliente do macOS e do Linux.

- [ ] Tudo isso no cliente do Windows, pelos motivos da fatia 1 (o túnel e a conexão compartilhada); lá `keep host`
  segue sendo o nome de um workspace, e os comandos com `--host` dizem que o Windows ainda não alcança outro computador.

## Modo de cópia e painéis flutuantes (0.3.124)

Pedido de 04/12/2026, no estilo do Rex. O núcleo é o mesmo nos dois apps: o keepd guarda, por painel, se ele flutua
sobre a aba, onde (frações da aba, `keep_proto::Float`) e se está guardado na cápsula (`ClientMsg::SetFloat`, lido
pela `List5`), sem mexer no lugar dele na divisão; a regra da divisão sem os flutuantes é a do próprio keepd ao fechar
um painel (`rehome`), e nenhuma aba flutua inteira (`ground`). O estado vai junto ao mover a aba, ao fechar e reabrir
(⇧⌘T) e na restauração depois de reiniciar (`AbaGuardada::flutuante`). O modelo do modo de cópia é o mesmo nos dois
(`CopyMode.swift` e `copyMode.ts`), conferido pelos mesmos casos (`apps/windows/src/copyMode.cases.json`). Feito no
Windows sem um Windows: vitest, `tsc` e `cargo check` do app no Mac.

- [~] Painel flutuante: Ctrl+Alt+Enter (o ⌥⌘↩ do Mac) e "Flutuar este painel, ou devolvê-lo à divisão" na paleta
  (`toggleFloat` em `store.ts`); a camada sobre a aba com a barra (título na fonte do terminal, guardar, voltar à
  divisão) e as bordas e cantos para redimensionar (`FloatingPane` em `ui/TerminalArea.tsx`, arrasto por `trackDrag`);
  onde é solto vai ao keepd como fração da aba (`floatFrame` em `layout.ts`). A divisão sem os flutuantes é
  `grounded` em `layout.ts`, o `PaneLayout` do Mac. Testado no vitest (`floatLayout.test.ts`, com sabotagem); não
  visto no Windows de verdade.
- [~] Guardar o painel flutuante: Ctrl+Shift+Alt+M (o ⌥⌘M do Mac; Ctrl+Alt+M daria um caractere com o AltGr de alguns
  teclados, como o µ do alemão) e "Guardar o painel flutuante, ou mostrá-lo de novo" na paleta; a cápsula no canto
  inferior direito da aba o mostra de novo (`Capsules`). Guardado, o painel segue montado no tamanho dele, fora de
  vista, como uma aba fora de vista. Não visto no Windows de verdade.
- [~] Modo de cópia: Ctrl+Shift+Alt+C (o ⇧⌘C do Mac; Ctrl+Shift+C já é copiar) e "Modo de cópia" na paleta. As linhas
  vêm do buffer do xterm.js (`readRows` em `copyModeView.ts`: a linha só ASCII inteira, a outra célula por célula, onde
  moram as larguras), a seleção e o cursor são desenhados por cima do terminal vivo, e o terminal rola até o cursor
  (`scrollToLine`). Ctrl com letra é do modo enquanto ele está ligado (Ctrl+V é o bloco, Ctrl+F a página), e as outras
  combinações seguem da janela. Testado no vitest (`copyMode.test.ts`, os casos comuns com o Mac, três sabotagens
  vistas cair); a tecla e o desenho na WebView2 não foram vistos.
- Limites, nos dois apps: a busca do modo de cópia acha o texto dentro de uma linha da tela (não através de uma
  quebra); com saída chegando enquanto o modo está ligado, o desenho pode deslizar em relação ao texto (o texto copiado
  é o das linhas lidas ao entrar); o keepd de antes da 0.3.124 não guarda painéis flutuantes, e o app avisa que o
  flutuante só vale depois de o computador reiniciar.

## Keep em servidores remotos, fatia 3 (0.3.125)

`keep cp`, `keep encaminhar` e `keep abrir` (`docs/remoto.md`). Feitos no cliente do macOS e do Linux; o app do Mac
abre o que `keep abrir` pede numa aba local, porque as superfícies dele anexam pelo mesmo cliente.

- [ ] `keep cp`, `keep encaminhar` e `keep abrir` no cliente do Windows: dependem do túnel e da conexão compartilhada
  da fatia 1, que ficaram de fora lá.
- [ ] O app do Windows abrir o que uma aba pede (a marca `OSC 7502`): o app lê a saída das abas pelo próprio núcleo
  (`daemon.rs`), não pelo cliente `keep`; não feito por não haver um Windows para testar o navegador e o Explorer.

## Keep em servidores remotos, fatia 4: os apps (0.3.128)

Os workspaces dos hosts nomeados no seletor e na barra lateral, com o selo de um servidor, e o estado da conexão na
aba (`docs/remoto.md`, "Nos apps"). O núcleo é o mesmo nos dois: `keep host servir` atende o keepd de um host num
endereço local, e o app pergunta a ele pelo prefixo `host:` do workspace.

- [x] Mac: `Daemon.swift` (endereço por workspace, retrato de cada host em segundo plano, `sem conexão com <host>`),
  o selo `server.rack` no seletor e no cabeçalho da barra lateral, o `.keep-attach` com `host:workspace`. Testado no
  KeepDev por `tools/remoto-app-test.sh` (o workspace de lá listado com o selo, aberto pelo ⌘P e anexado lá, e a aba
  dizendo quando o host não responde).
- [~] Windows: `daemon.rs` (o mesmo encaminhamento e o mesmo retrato), o anexo de `sessions.rs` pelo `keep host
  servir`, e o selo (`Glyph` `server`) no seletor e no cabeçalho da barra lateral; o `keep host servir` do Windows
  abre um `ssh.exe` por conexão, sem `ControlMaster`. Compilado (`cargo check --target x86_64-pc-windows-msvc` do
  núcleo, `cargo test` do app no Mac, `tsc` e vitest); não visto num Windows de verdade.
- [ ] Windows: a aba remota que cai não é refeita sozinha (o revezador é do unix), e o Ctrl+Shift+Alt+T só reabre abas
  deste computador (a página não diz ao núcleo de onde veio a aba fechada).

## Configuração em Lua, fatia 1: `keep.config` e `keep lua conferir` (0.3.131)

Pedido de 05/12/2026 (desenho em `docs/lua.md`). Tudo no núcleo (`crates/keep/src/lua.rs`), o mesmo `keep` nos três
sistemas; os apps passam a aplicar o arquivo na fatia 3.

- [x] macOS e Linux: `~/.config/keep/config.lua`, o Lua fechado (sem `io`, `os`, `package`, `debug`, `coroutine` nem os
  carregadores; `require` só da pasta, só texto), os limites de memória e de instruções, o relógio de 5 s, a conferência
  de dono e de permissão do arquivo e da pasta (`chmod go-w`), e os atalhos lidos e recusados como nos dois apps, pelos
  casos de `apps/windows/src/atalhos.cases.json`. Testado no Mac (`cargo test -p keep`: os testes do módulo e os do
  binário em `tests/lua.rs`, com sabotagens). O Linux roda o mesmo código do unix, e o Lua em C compila pelo zig do
  `tools/build-linux.sh`, que não rodou nesta entrega (o Mac não tem o zig).
- [~] Windows: `%APPDATA%\keep\config.lua`, e a conferência de dono (o usuário, Administradores ou o sistema) e da lista
  de acesso (Todos, Usuários autenticados e Usuários sem escrita) por `GetNamedSecurityInfoW` e
  `GetEffectiveRightsFromAclW` (`so_do_usuario` em `lua.rs`), no lugar do `chmod`. O Lua em C compila pelo `cc` com o
  MSVC, como o mlua faz no Windows. Compilado no Mac (`cargo check --target x86_64-pc-windows-msvc` do
  núcleo, com o Lua tomado como biblioteca só para a verificação: o Mac não tem o MSVC); não rodado num Windows de verdade.

## Configuração em Lua, fatia 2: layouts, eventos e `keep lua rodar` (0.3.133)

Pedido de 05/12/2026 (desenho em `docs/lua.md`). Tudo no núcleo (`crates/keep/src/lua/`), o mesmo `keep` nos três
sistemas: `keep.layout`, `keep.ao` e os métodos da `keep api` chamados do Lua, que o `keep lua rodar` executa. A API
ganhou o `saidas` de cada aba no `ls` e o `estado` de outra aba (`workspace` e `aba`).

- [x] Mac e Linux: os layouts feitos uma vez por keepd, os eventos (`aba_nova`, `comando_terminou`, `estado_mudou`,
  `host_conectou`, `host_caiu`), os limites por chamada e a trava ao lado do arquivo. Testado no Mac por `cargo test -p
  keep` (os módulos, com uma API de mentira que conta as chamadas) e por `tools/lua-test.sh` (keepd próprio, abas de zsh
  de verdade), com sabotagens.
- [~] Windows: o mesmo código, compilado para o Windows (`cargo check --target x86_64-pc-windows-msvc`); a trava é a do
  `std` (`LockFileEx` lá), e a pasta passa pela mesma conferência de dono do arquivo. Não rodado num Windows de verdade.
- [ ] Windows: `comando_terminou` não acontece numa aba de PowerShell, cujo prompt não anuncia o fim do comando (o
  registro do `OSC 133;D`, acima). Os outros eventos são os mesmos.
- [ ] Quem sobe o `keep lua rodar`: ainda a pessoa (numa aba, ou num serviço do sistema). Os dois apps passam a subi-lo
  e a mostrar o que ele diz na fatia 3.

## Controle completo, API que descreve a si mesma e skill para agentes (0.3.132)

Pedido de 05/12/2026. Tudo é do núcleo — o cliente `keep`, o keepd e o keep-ia —, o mesmo nos dois sistemas (README,
"Controle pela linha de comando"): `keep rodar`, `keep dividir`, `keep quem`, `keep aba nova|renomear|mover|fechar`
e `keep api listar|descrever|chamar|llms`, todos descritos por uma só tabela (`crates/keep/src/api.rs`), e a skill
`keep` para o Claude Code e o Codex (`crates/keep-ia/skills/keep`). Testado no Mac por `tools/controle-test.sh`, com
daemon próprio, shells de verdade (sh e zsh) e as sabotagens que derrubam cada parte.

- [x] Mac e Linux: os comandos, a API e a skill. O keepd responde a versão (`ClientMsg::Version`, que um keepd de antes
  recusa: `keep quem` diz `versao: null` até o próximo reinício) e passa a pôr a pasta do `keep` no fim do PATH de
  cada aba, como já fazia no Windows (o `KEEP_IA_BIN` continua só do Windows, porque o app do Mac lê essa variável do
  próprio ambiente e um KeepDev aberto de uma aba passaria a usar o `keep` de produção).
- [~] Windows: os mesmos comandos e a mesma skill, compilados para o Windows (`cargo check --target
  x86_64-pc-windows-msvc`); não vistos num Windows de verdade. Os dois apps gravam a skill ao ler o rodapé (`keep ia
  automacao`, que ambos chamam), desenham os painéis pelo `split_of`/`split_dir` do keepd (o painel criado ou movido
  por fora aparece na janela da aba) e releem os nomes do `names.json` (o Windows adota nomes de fora, `planNames`).
- [ ] Windows: `keep rodar --esperar` sai com 0 e `codigo: null`, porque o prompt do PowerShell não anuncia o código
  (o registro do `OSC 133;D`, acima).
- [x] O `--host` dos comandos novos: feito na 0.3.134 (abaixo).
- [x] Botão da skill no rodapé: feito na 0.3.148 (abaixo).
- [ ] OSC 7577 (o "Program Resume Protocol" do Rex): um programa declara, com um código de autenticação por aba
  (SHA-256 sobre um token que o terminal dá ao PTY), como ser reaberto depois de o terminal reiniciar. Não é pequeno —
  uma lista nova no protocolo, o token por aba, regras de confiança, a integração com o keep-restauro e o ConPTY no
  Windows —, o Keep já retoma pastas e conversas pelo keep-restauro, e nenhum programa deste Mac emite a sequência.

## `--host` no resto do controle (0.3.134)

Pedido de 05/12/2026, continuação da 0.3.132. Tudo é do cliente `keep`, o mesmo nos dois sistemas (`docs/remoto.md`):
`rodar`, `dividir`, `quem`, `aba`, `api` e `estado` (com `--workspace` e `--aba`) aceitam `--host` como `ls`, `ver`,
`enviar` e `esperar`, e rodam no `keep` do servidor depois de ele dizer a versão (`keep --version`); um que não os
conheça (antes da 0.3.132, ou da 0.3.133 para `estado`) não recebe o comando (código 5, `keep-antigo`). A entrada de
`keep api chamar` é lida neste computador e vai pela entrada padrão do `ssh`. Testado no Mac por
`crates/keep/tests/remoto.rs`, com o ssh do teste e, por `tools/remoto-test.sh`, com um sshd de verdade.

- [x] Mac e Linux.
- [~] Windows: compilado (`cargo check --target x86_64-pc-windows-msvc`), não visto num Windows de verdade. Sem o
  `ControlMaster` no OpenSSH de lá, a pergunta da versão é uma conexão a mais (com senha, são duas perguntas).

## Conta de destino só com folga (0.3.135)

Pedido de 05/12/2026: a aba saía da conta acima do teto para uma em 100%. A regra é do núcleo (`keep ia sincronizar`,
`uso::Linha::folga_para`, `quente::conta_da_ordem`, `trocar::destino`, `restaurar::escolha_ao_subir`), a mesma nos dois
sistemas, sobre o mesmo estado (`uso.json` e `ia-prioridade.json` na pasta do Keep de cada sistema, `caminhos::estado`).
O aviso de "nenhuma conta com folga" chega ao rodapé pelo `aviso` e pelo `aviso_ate` que os dois apps já mostram
(`UsageMonitor.warnOfAccounts` no Mac, `warningSaid` em `iaStore.ts`), e à aba geral pelas novidades (`conta`).

- [x] Mac e Windows: sem mudança nos apps.

## Sair do Claude para hibernar e fechar a aba (0.3.137)

Pedido de 05/12/2026: "o keep fica mandando /exit mas isso não funciona para hibernar nem para fechar a aba". A
hibernação, o `keep geral fechar` e a troca que reabre a conversa saem do Claude por `trocar::sai_do_claude`, no núcleo
comum aos dois apps (`docs/ia.md`, "Sair do Claude").

- [x] Mac e Linux: antes de sair, a recusa do que a saída pararia (o rodapé, os comandos que o Claude deixou rodando e
  as tarefas agendadas só da sessão, que só o transcrito mostra), sem nada digitado; depois, o SIGTERM ao processo do
  Claude da aba, e o SIGKILL só se ele não sair em 20 s com o transcrito parado.
- [~] Windows: a mesma recusa (o rodapé, os processos filhos e o transcrito); a saída continua pelo `/exit` digitado,
  que agora sai da caixa pelo Backspace quando não pega. Sem sinal: no Windows não há SIGTERM entre processos (o Node
  encerra na hora quem recebe um `kill` de fora, como o SIGKILL); o Ctrl+Break do `GenerateConsoleCtrlEvent` só alcança
  processos do mesmo console de quem o manda, e o efeito dele no Claude do Windows não foi visto; o `taskkill` sem `/f`
  só pede o fechamento de janelas, que o Claude no ConPTY não tem. Compilado (`cargo check --target
  x86_64-pc-windows-msvc`), não visto num Windows de verdade.
- [~] 0.3.139: um `/exit` por tentativa, e nenhum outro enquanto o último segue sem efeito na tela (recusa
  `exit-sem-efeito`, sem digitar); no Mac ele só vale quando o keepd não diz o processo do Claude. No Windows, onde o
  `/exit` é a saída de sempre, a regra é a mesma, no núcleo comum; não visto num Windows de verdade.

## Navegação e teclado (0.3.141)

Pedido de 05/12/2026, no estilo do Rex: voltar e avançar por onde o teclado esteve, inserir um caminho, trocar a tecla
de um comando pela paleta (`docs/atalhos.md`) e os efeitos de cursor. No Mac, tudo, testado por `tools/atalhos-test.sh`
(o modelo e os shaders, com sabotagens) e `tools/navegacao-app-test.sh` (o KeepDev). No Windows, feito sem um Windows:
vitest, `tsc` e `cargo test` do app no Mac.

- [~] Histórico de foco: Ctrl+Alt+[ e Ctrl+Alt+] (os ⌥⌘[ e ⌥⌘] do Mac) e "Voltar ao painel, aba ou workspace de antes"
  e "Avançar…" na paleta, apagados quando não há para onde ir. Um histórico por janela, de até 100 lugares
  (`focusHistory.ts`): cada mudança do workspace, da aba ou do painel em frente é uma visita (um `effect` em
  `store.ts`); o passo vai ao lugar num `batch`, e a visita ao lugar em que já se está não conta, então voltar e
  avançar não entram no histórico. O que fechou é pulado. Os casos comuns com o Mac (`focusHistory.cases.json`) rodam
  no vitest; não visto no Windows de verdade.
- [~] O AltGr escreve, em toda combinação da janela e da janela rápida: o Windows o manda como Ctrl+Alt, e a tecla que
  com ele dá um caractere diferente do que o teclado tem nela (`navigator.keyboard`) é texto, não atalho
  (`typedWithAltGr` em `keys.ts`). Por isso o Ctrl+Alt+[ ou ] não volta nem avança onde a tecla escreve com o AltGr: o ]
  no alemão (~), os dois no espanhol e no italiano ([ e ]), o ] no ABNT2 (ª); ali o comando fica na paleta, ou numa
  tecla escolhida, e a paleta recusa gravar uma tecla que o AltGr escreve. Fica atalho a tecla morta com o AltGr (o ~
  dos teclados nórdicos), que o navegador não diz qual caractere compõe, e o Shift com o AltGr numa tecla que não é
  letra (o teclado não diz o caractere com o Shift). Testado no vitest com os teclados alemão, espanhol e ABNT2 de
  mentira; não visto no Windows de verdade.
- [~] Inserir caminho: Ctrl+Shift+Alt+I (o ⌃⌘I do Mac) e "Inserir um caminho…" na paleta. Numa aba deste computador,
  o seletor de arquivos do sistema, aberto na pasta da aba e com vários de uma vez, e os caminhos digitados como os de
  arquivos soltos ali (`dropText`: PowerShell, cmd e WSL cada um do seu jeito). Numa aba de um host (`host:workspace`),
  cujo disco o seletor daqui não vê, um campo pede o caminho de lá, começando pela pasta da aba, e ele é digitado
  escapado para o shell POSIX, com um espaço depois. Só arquivos: o seletor do Windows não escolhe arquivo e pasta na
  mesma janela. Testado no vitest (a decisão entre seletor e campo, o texto digitado); o seletor não foi visto.
- [~] A tecla de cada comando, pela paleta e pelo `atalhos.json`: com a linha de um comando marcada, Ctrl+Enter (ou o
  chip "Tecla" no canto) grava a próxima tecla apertada; Backspace volta ao padrão e Esc desiste; a tecla recusada diz o
  motivo, e a de outro comando avisa antes, e Enter a passa, deixando o outro sem tecla. A linha mostra a tecla em
  vigor, e os menus que citam a de um comando (dividir, colar imagem, nova janela) também. O `atalhos.json`
  (`%APPDATA%\keep\`, ou `$XDG_CONFIG_HOME\keep\`) é lido ao abrir e, mudando, em até 2 s (`atalhos_read`, pelo carimbo,
  como o `names.json`), e gravado inteiro num movimento (`atalhos_write`), com as outras entradas como estavam; a
  entrada que não vale fica de fora com aviso na paleta, e um arquivo que não se lê não apaga nada. Os padrões e as
  listas de recusa são os do `atalhos.cases.json`, que o app importa; as regras do terminal e da tecla Windows estão em
  `atalhos.ts`. A tecla gravada vence, e o padrão de um comando com outra tecla (ou nenhuma) deixa de valer. A camada
  do `config.lua` tem um lugar só para entrar (`luaLayer` em `atalhosStore.ts`), vazia enquanto o app não lê o
  `config.lua`. Fora: a janela rápida (o atalho dela é global, escolhido nas Configurações), e dentro dela as teclas
  trocadas não valem (lá só as do terminal). No Mac de desenvolvimento o app lê o `~/.config/keep/atalhos.json` do app
  do Mac com as regras do Windows: as teclas com cmd que o Mac grava ficam de fora, com aviso. Testado no vitest (todos
  os casos de leitura; as recusas, as aceitas e os desenhos do Windows; cada padrão, apertado, é o comando dele no
  teclado do Windows e no do Mac; o arquivo, a precedência e a escolha na paleta) e no `cargo test` do app (a pasta e
  a gravação); não visto no Windows de verdade.
- [ ] Efeitos de cursor (Warp, Sweep, Comet, Blaze, Tapered, Rainbow, Gradient, Frozen): no Mac são shaders do Ghostty
  (`custom-shader`); o xterm.js 6 com o addon WebGL não tem gancho de shader, nem para o cursor. Um efeito pediria uma
  camada WebGL própria sobre cada terminal, seguindo o cursor pela API interna do xterm.js (`_core`), sem aproveitar os
  shaders do Mac: não é pouco código. Não há "Efeito do cursor…" no Windows.

## Servidor que só entra com senha (0.3.142)

Rede e servidores, primeira fatia (pedido de 05/12/2026, "o que falta do Rex"): um host que só entra com senha
aparece nos apps, com uma senha do Keep ligada a ele (`docs/remoto.md`, "Servidor que só entra com senha"). O núcleo é
o mesmo nos dois: `keep host senha`, `keep host testar` e o `keep` como `SSH_ASKPASS` do `ssh`, que lê a senha do cofre
de senhas da IA (Chaveiro no Mac, Gerenciador de Credenciais no Windows).

- [x] Mac: quando um host deixa de responder, `Daemon.swift` pergunta o porquê ao `keep host testar`, e a `Session`
  abre a folha de senhas numa janela sem folha aberta, com o nome no campo e o teclado na senha; guardada, ela é
  ligada ao host (`keep host senha`), que é perguntado de novo na hora. A espera entre perguntas a um host fora cresce
  (5 s até um minuto; dez minutos para um que não entra). O `keep host servir` sobe com o ambiente do núcleo
  (`KeepCLI.environment`), para ler a senha do mesmo cofre. Provado no KeepDev por `tools/remoto-app-test.sh` (a
  folha abre sozinha, a senha é ligada ao host e os workspaces de lá aparecem) e, pela linha de comando, por
  `tools/remoto-test.sh` com o sshd deste Mac; um servidor real com PAM não foi visto.
- [~] Windows: o mesmo em `daemon.rs` (`host_reason`, `pausa`, `take_password_asks`, `religar`), os comandos
  `host_password_asks` e `link_host_password` (`lib.rs`) e o cartão de senhas aberto pelo servidor
  (`ui/Passwords.tsx`, com a fila em `passwords.ts`). Compilado e testado no Mac (`cargo test` do app, com sabotagem;
  vitest de `passwords.test.ts`, com sabotagem); não visto num Windows de verdade. Não se sabe se o `ssh.exe` do
  Windows (o OpenSSH portado, que lê senhas do console do seu jeito) chama o `SSH_ASKPASS` como o do Mac: depende de
  um Windows de verdade.
- [ ] Cliente Linux: não guarda senhas (`keep ia senha` só existe no macOS e no Windows), então lá um servidor que só
  entra com senha segue pedindo-a no terminal.

## Servidor FreeBSD e servidor Windows (0.3.143)

Rede e servidores, segunda fatia: o servidor em mais sistemas (`docs/remoto.md`, "Servidor FreeBSD" e "Servidor
Windows"). Os dois apps e os dois clientes falam com esses servidores pelo mesmo `keep`, então a paridade é a do núcleo.

- [~] Servidor FreeBSD 14 (x86_64 e aarch64): `tools/build-freebsd.sh` compila o `keep` e o `keepd` a partir de um Mac
  (Zig 0.16 como compilador de C e linker); o keepd lê a pasta e o nome do programa de cada aba pelo `sysctl`
  (`tab.rs`), e `keep host instalar` reconhece o `uname -sm` de lá e diz qual `dist/` passar. Compilado e conferido
  como executável do FreeBSD (`file`); não rodado num FreeBSD de verdade.
- [~] Servidor Windows: o `keep ponte` agora existe no Windows (o pipe nomeado do keepd no lugar do socket), e um host
  `keep host add … --windows` recebe a linha para o shell do OpenSSH de lá (`.local\bin\keep.exe ponte --subir`, sem
  `sh` e sem aspas; palavras que o `cmd` ou o PowerShell leriam a seu modo são recusadas antes de conectar).
  `cargo check` do `keep` para Windows feito no Mac; a linha provada pelo `tests/remoto.rs` com o ssh de teste. Não
  visto num Windows de verdade: se o OpenSSH de lá começa a sessão na pasta do usuário, se o PowerShell lê
  `.local\bin\keep.exe` como caminho, se a ponte passa bytes sem mudança pelo canal e se o keepd sai do Job da
  sessão (`CREATE_BREAKAWAY_FROM_JOB`) para seguir depois da conexão.
- [ ] `keep host instalar` e `keep cp` com um servidor Windows: os dois mandam `sh` e `tar` para lá; recusam e dizem
  o que fazer (copiar a pasta `bin`; `scp` ou `sftp`).
- [ ] O cliente `keep` do Windows anexando a um servidor (qualquer um): segue como na seção do remoto acima, sem par de
  sockets nem `ControlMaster`.

## Configuração em Lua, fatia 3: nos apps (0.3.145)

Pedido de 05/12/2026 (desenho em `docs/lua.md`, "Fatia 3"). O mesmo comportamento nos dois apps: o arquivo lido pelo
`keep lua conferir --json` ao subir e a cada mudança dele ou de um módulo, tema, fonte e atalhos aplicados, o problema
numa linha do rodapé com ×, e o `keep lua rodar --com-o-app` subido depois da restauração e de novo com espera
crescente. No núcleo: `"modulos"` no `conferir`, o `rodar` relendo o arquivo quando um módulo muda e saindo quando a
entrada padrão fecha, e o tamanho da fonte de 6 a 48, o que os apps aceitam.

- [x] Mac: `LuaConfigWatcher` (vigia, tema e fonte pelo `GhosttyApp.adopt`, atalhos entre os do app e os do
  `atalhos.json`, o rodapé e o `rodar`). Testado por `tools/lua-config-test.sh` (12 sabotagens), `tools/atalhos-test.sh`
  e `tools/lua-app-test.sh` (KeepDev com daemon próprio: tema, fonte, ×, erro com linha, layout feito, função que erra,
  relógio que derruba e sobe de novo, e o `rodar` saindo com o app morto por `kill -9`).
- [~] Windows: `src-tauri/src/lua.rs` (vigia, `rodar` com `CREATE_NO_WINDOW` e espera crescente) e `luaStore.ts` (a janela
  líder aplica tema e fonte pelo `update`, toda janela põe os atalhos no `luaLayer` e mostra a linha; o × vale para
  todas). Testado no Mac pelo `cargo test` do `src-tauri` (núcleo falso: módulo criado relê, o `rodar` sobe, diz o
  problema, sobe de novo depois de parar e para sem trabalho) e pelo `vitest` do modelo. Não visto num Windows de
  verdade: se o Windows fecha a entrada do `rodar` quando o app cai (o pipe anônimo do `std`, que não é herdável) e
  se a data de gravação muda a cada salvamento de editor (a marca é tamanho e data, sem o número do arquivo).
- [ ] O tamanho da fonte não é o mesmo número nos dois: no Mac é o tamanho em pontos que o zoom também muda (e um
  `tamanho` no arquivo desfaz o zoom); no Windows é a base que o zoom multiplica.

## App do Android, fatia 1: parear e conectar (0.3.146)

Pedido de 05/12/2026. O app do Android é um terceiro cliente, só do Mac e do Linux como computadores (o desenho, a
segurança e o que ele ainda não faz estão em `docs/android.md`). No Mac e no Windows entram só os comandos do
computador que o celular alcança.

- [x] Mac e Linux: `keep host parear` (o QR e o código, a chave de uso único no `authorized_keys`, a impressão
  digital do computador) e `keep host aceitar-aparelho`, testados por `tools/android-test.sh` contra o sshd local,
  com o núcleo do app pareando, listando, anexando e reconectando de verdade.
- [ ] Windows como computador do celular: a ponte do Windows existe desde a 0.3.143, mas `keep host parear` e
  `aceitar-aparelho` são do Unix (a `authorized_keys`, as permissões e a trava de lá) e o app manda a linha do `sh`.
  No Windows, `keep host parear` diz que o celular pareia com um Mac ou um Linux.
- [x] Android: a fatia 1 no emulador (API 35, arm64-v8a), por `tools/android-e2e.sh`.
- [ ] Android num aparelho real: ver `docs/android.md`.

## Parear dois computadores por código (0.3.147)

Rede e servidores, sétima fatia (`docs/remoto.md`, "Parear dois computadores por código"): `keep host adicionar`, o
outro lado do `keep host parear` da 0.3.146, e `keep host parear --encaminhar`.

- [x] Mac e Linux: `keep host adicionar` (o código colado ou na entrada, a impressão digital confirmada, a chave de
  uso único pelo `ssh` do sistema, a chave do Keep e o `known_hosts` do Keep em `~/.config/keep/ssh/`) e o host
  pareado em todo `ssh` do Keep (ponte, `--host`, `cp`, `encaminhar`, `abrir`). Testado por `tools/parear-test.sh`
  com um sshd de teste neste Mac nos dois papéis; não visto entre dois computadores de verdade.
- [ ] Windows: `keep host adicionar` diz que ainda não. A chave de uso único e a do Keep são arquivos que o OpenSSH do
  Windows só usa com a permissão (ACL) só do usuário, que o Keep ainda não ajusta, e o cliente do Windows não anexa a
  servidores (seção do remoto). Lá vale `keep host add`.
- [ ] Apps: nem o do Mac nem o do Windows têm um botão para parear; os dois usam o host pareado como qualquer host
  nomeado.

## Skill nativa do Keep no Claude e no Codex

No Mac e no Windows, a skill `keep` não tem chavinha. O núcleo a instala ou atualiza nas duas IAs já
configuradas em cada leitura de `keep ia automacao`, mesmo com a marca antiga de desligamento.
`keep ia automacao keep ligar|desligar` só retorna o estado, por compatibilidade. O olhar dos dois
apps ainda acompanha o `SKILL.md` para que o núcleo restaure a skill se ela sumir.

- [x] Mac: `tools/automation-switch-test.sh` cobre a ausência do identificador antigo de acessibilidade,
  a restauração nas duas IAs e as cinco chavinhas restantes em duas colunas.
- [x] Windows: vitest verifica a lista e que o JSON não cria a chavinha. O roteiro ponta a ponta
  verifica a ausência da chavinha, a restauração nas duas IAs e a grade.

## Perguntas que se movem e não prendem a janela (0.3.149)

Pedido de 05/12/2026: "os modais do keep deve ser possivel clicar e arrastar para o lado pra eu conseguir ler o que
esta por tras e deve ser possivel eu clicar no chat para ir copiando e colando la". Um componente só em cada app: no
Mac, `LooseSheet` mostra o `NSAlert` de sempre como painel filho da janela, não como folha; no Windows,
`ui/movable.ts` faz o mesmo com os cartões. A regra de onde o cartão volta quando é solto é uma só
(`SheetPlacement.swift`, `sheetPlace.ts`), com os casos comuns de `sheetPlace.cases.json`: dentro da sala que tem
(a tela no Mac, a janela no Windows), movido o mínimo; maior que ela, a borda da esquerda e o topo ficam dentro, onde
está o título que o pega de novo.

- [x] Mac: todas as perguntas da janela (fechar aba, painel ou workspace, as senhas, o e-mail, o workspace novo, o
  caminho numa aba remota, as perguntas da área de transferência, os erros). Arrastam pelo fundo e pela alça do topo;
  com uma aberta, o terminal atrás aceita clique, seleção, ⌘C e as teclas, e o campo guarda o que foi digitado. Esc e
  Return são as teclas dos botões, como antes; clicar fora não fecha. Uma por janela: a segunda espera a vez (como as
  folhas na fila do AppKit), e as que antes eram descartadas com uma folha aberta seguem descartadas, com um bipe.
  Fechar a janela com uma aberta a responde como Esc (a senha digitada é esquecida, o pedido da área de transferência
  é recusado). F6 leva o teclado à pergunta e volta ao terminal. A posição fica guardada por janela enquanto ela
  existe. Testado por `tools/sheet-place-test.sh` (a regra, com 5 sabotagens) e `tools/sheet-app-test.sh` (KeepDev:
  abre, arrasta, solta fora da tela, duplo clique no terminal, ⌘C, clique de volta no campo, ⌘V, F6 nos dois
  sentidos, Esc, Return, e a pergunta da colagem de várias linhas, que Esc recusa e Return aceita).
- [-] Mac: o seletor de arquivos do ⌃⌘I segue como folha. É o do sistema, desenhado por outro processo (macOS 26),
  e não vira painel filho da janela.
- [~] Windows: a pergunta (`DialogView`), as senhas, o e-mail e as Configurações. O fundo do cartão deixa os cliques
  passarem ao terminal; o cartão é pego pela alça e pelo título (`useMovable`), fica dentro da janela ao ser solto e
  quando ela diminui, e abre onde o último do mesmo tipo ficou (as perguntas juntas, as Configurações à parte), o que
  dura enquanto a janela existe, porque cada janela é uma página. Com uma pergunta aberta, as teclas da janela valem no
  terminal (copiar, colar, os atalhos), e uma segunda pergunta espera a vez (`ask`), em vez de tomar o lugar da
  primeira e deixá-la sem resposta. As Configurações não fecham mais com um clique fora (só Pronto e Esc); o seletor e
  a paleta, sim. F6 vai ao cartão aberto, ao campo em que estava, e volta ao terminal. `aria-modal` saiu: o cartão não
  prende mais nada. Testado no vitest (a regra pelos casos comuns, sabotada, a posição guardada e a fila das
  perguntas, sabotada) e no `tsc`; não visto num Windows de verdade, nem o arrasto com o ponteiro no WebView2.

## App do Android, fatia 2: uso no celular (0.3.150)

Pedido de 05/12/2026: a fatia 2 de `docs/android.md`, menos a caixa de composição com anexo, que é a 2b. Só no app do
Android; nada muda no Mac, no Linux nem no Windows.

- [x] Android: a barra de teclas configurável, o joystick, Ctrl e Alt para a tecla seguinte, copiar e colar pela área
  de transferência do Android, a pinça na fonte, o tema claro e o teclado sem sugestões no terminal, no emulador (API
  35, arm64-v8a), por `tools/android-e2e.sh`.
- [ ] Android num aparelho real: os teclados de verdade (o Gboard compõe a palavra antes de entregá-la, e o Ctrl da
  barra vale para uma tecla só), a pinça com dedos e a prévia da área de transferência escondida; ver
  `docs/android.md`.

## Gasto do OpenRouter só do Keep (0.3.151)

Pedido de 05/12/2026: "a barra de gasto do openrouter deve ser somente o gasto com o keep". No bloco "Jev ·
OpenRouter", o contador "gasto" é o da chave do Keep (`keyUsed`, com o `pending` do livro), com barra sobre o teto da
chave ou, sem teto, sobre o crédito comprado; o "saldo" é o da conta, sem barra. A dica deixa de citar o gasto da
conta. O núcleo não muda (docs/ia.md, "Jev").

- [x] Mac: `JevCredit.keepPercent` e `counters` (`AIUsage.swift`), `creditBar` sem barra no saldo e `jevHelp`
  (`UsageFooter.swift`); testado pelo `tools/usage-test.sh` (com o núcleo de verdade e sabotagens) e pelo
  `tools/usage-footer-test.sh` (193/193 sobre o main da 0.3.154: o gasto da chave, nunca o da conta, com e sem teto,
  e o saldo abaixo dele).
- [~] Windows: `keepPercent`, `nearStop`, `shareText`, `creditRows` e `jevHelp` (`ia.ts`), `CreditBar` sem barra no
  saldo (`UsageFooter.tsx`, `.usage-track-none`); testado no vitest, com sabotagem; não visto num Windows de verdade.

## Pasta do socket do keepd (0.3.152)

O keepd cria, só do dono (0700), as pastas que faltam ao socket que o `KEEP_SOCKET` dá, e atende. Antes ele as criava
sob a umask fechada do bind (0177): saíam 0600, pastas em que nem o dono entra, o bind falhava e o keepd não subia. O
caminho padrão do socket fica em pastas que já existem, e só um `KEEP_SOCKET` noutra pasta caía nisso; caía o
`tools/android-e2e.sh`, quando o app ainda numa aba religava o keepd depois de a pasta do teste sumir (agora o roteiro
para o app e o sshd antes do keepd).

- [x] Mac e Linux: `crates/keepd/tests/socket.rs` sobe o binário com o socket duas pastas abaixo de uma que não
  existe (com sabotagem: a umask 0177 de volta faz o teste cair).
- [x] Windows: nada muda; o keepd de lá atende num pipe nomeado, sem pasta.

## Contexto limpo nas abas gerais (0.3.153)

Pedido de 05/12/2026: a aba que terminou e cujo contexto não tem relação direta com a próxima tarefa não é
reaproveitada; a aba geral confere que está resolvida e sem pendência, fecha-a e abre uma nova com o pedido completo.
Só o papel e o lembrete da aba geral mudam (`keep_ia::geral`, `docs/restauro.md`).

- [x] Mac e Windows: o texto é do núcleo e chega pelo mesmo gancho nos dois; testado em `cargo test -p keep-ia --lib
  geral` (com sabotagem: a frase antiga de volta faz o teste cair).

## Sem aviso quando nenhuma conta tem folga (0.3.154)

Pedido de 05/12/2026: o aviso "1 aba ficou na conta em que está: nenhuma conta do Claude ligada tem folga agora…"
nunca deve aparecer. A aba continua sem se mover (pendência `todas-no-limite`), mas o núcleo não põe mais esse texto
no `aviso` do rodapé nem a novidade na aba geral (`keep_ia::sincronizar`, `docs/ia.md`).

- [x] Mac e Windows: os dois mostram o `aviso` que o núcleo devolve, sem texto próprio; testado em
  `a_aba_que_segue_a_ordem_so_sai_da_conta_acima_do_teto_para_uma_com_folga` (com sabotagem: o aviso de volta faz o
  teste cair).

## App do Android, fatia 2b: caixa de composição com anexo (0.3.156)

Pedido de 05/12/2026: o resto da fatia 2 de `docs/android.md`, "caixa de composição com anexo via keep cp". Compor, na
barra, abre uma caixa de texto com o teclado do Android inteiro; Enviar cola o texto na aba e aperta Enter. Anexar
arquivo escolhe um arquivo no seletor do Android e o manda ao computador da aba como o `keep cp` manda (um fluxo tar
posto no lugar só quando chega inteiro, em `~/.cache/keep/anexos` ou `$KEEP_ANEXOS`), e o caminho de lá entra no
texto. Os roteiros do `keep cp` do outro lado saem de `crates/keep/src/remoto.rs` para `keep_proto::copia`, os mesmos
para o `keep cp` e para o app; o `keep cp` não muda.

- [x] Android: a caixa, o rascunho por aba e o envio de um arquivo do Downloads, no emulador (API 35, arm64-v8a), por
  `tools/android-e2e.sh` (o arquivo comparado byte a byte no computador) e, no APK assinado, por `--release`; o envio
  contra um sshd de verdade em `tools/android-test.sh` (com sabotagem: o fluxo cortado ao meio faz o teste cair).
- [x] Mac e Linux: o `keep cp` com os roteiros no lugar novo, pela suíte do `keep` (`tests/remoto.rs`).
- [ ] Android num aparelho real: o seletor de arquivos de cada fabricante, o ditado e fotos grandes por dados móveis;
  ver `docs/android.md`.
- [x] Windows: nada muda.

## App do Android, fatia 3a: estado das abas e avisos (0.3.157)

Pedido de 05/12/2026: a fatia 3 de `docs/android.md`, "estado por aba, notificação de serviço em primeiro plano, toque
abre a aba". A lista do computador vem do `keep ls --json` de lá (a IA de cada aba lida pelo `keep` de lá, como no
app do computador) e se atualiza sozinha; o ponto laranja é a aba que espera você. "Avisos das abas" liga um serviço
em primeiro plano que pergunta a cada 15 s e notifica com as regras do `TabEvent` do Mac: "Terminou o turno.",
"Espera você.", "O comando terminou." e "Concluído.", com o nome da aba e nunca o que ela escreve; tocar abre a aba. O
botão de aprovar fica para a 3b.

- [x] Android: no emulador (API 35, arm64-v8a), por `tools/android-e2e.sh` e, no APK assinado, por `--release`: a
  permissão pedida, o serviço de pé, o `keep estado --nivel bloqueado` do computador como notificação, o toque que abre
  a aba, o app tirado dos recentes (nada mais notificado) e reaberto (os avisos de volta sozinhos) e o serviço que
  para ao desligar; as regras em testes de unidade do núcleo e a lista de lá contra um sshd de
  verdade em `tools/android-test.sh` (com sabotagem de cada regra: o teste dela cai).
- [ ] Android num aparelho real: o aviso com a tela apagada por horas e a economia de bateria de cada fabricante; ver
  `docs/android.md`.
- [x] Mac e Windows: nada muda (o `keep ls --json` que o app lê é o de sempre).

## Conta desligada não é usada por caminho nenhum (0.3.158)

Pedido de 05/12/2026: "mesmo com a IA3 desligada ela estava sendo usada". A aba geral de um workspace passou abas para
o GPT desligado no rodapé por `keep ia trocar --para=gpt:principal --por=menu`, e elas ficaram nele por horas, sem aviso.
A regra é uma função do núcleo (`uso::Linha::usavel`), a mesma nos dois sistemas: a troca, a escolha pela ordem, a subida
do Claude no armazém da aba, a restauração e o acordar, a sincronização (`docs/ia.md`, "Chaves e ordem").

- [x] Mac e Windows, núcleo: recusa `desligada` na troca (`trocar`, antes de tocar na aba) e no `preparar`; a ordem nunca
  escolhe a desligada; a conversa do Claude presa nela volta seguindo a ordem e a do Codex não volta; a aba que fica
  numa conta desligada tem o aviso no rodapé e na aba geral; o `--por` do app não vale de dentro de uma aba. Testado em
  `cargo test -p keep-ia` (unidade e ponta a ponta com a IA falsa) e `cargo test -p keep-restauro`, cada caminho com
  sabotagem.
- [x] Mac: o menu da aba não oferece a conta que o núcleo diz `desligada` no `keep ia uso`, e "Seguir a ordem" não
  aponta para ela (`AIChoices`, `AccountUsage.desligada`); a porta das abas é o `keep ia rodar` (o `codex` e o Claude no
  login global numa conta desligada saem com 1). Testado em `tools/usage-test.sh` (com `--sabotage`), no
  `o_keep_ia_rodar_nao_sobe_a_ia_numa_conta_desligada` e na janela, em 06/12/2026, por `tools/account-menu-test.sh`
  (48/48; com o KeepDev sabotado, o menu oferecendo a desligada, as duas checagens novas caem).
- [~] Windows: o mesmo menu (`menuRows` em `ia.ts`, testado no vitest com sabotagem), e o "Agora" de "Seguir a ordem"
  olha só o Claude, como o Mac e o núcleo (antes apontava o GPT livre, para onde a aba não vai sozinha); a porta é o
  `keep ia confinar` do `ai.ps1` (`rodar::conta_desligada`), e o `ai.ps1` não sobe o Claude quando o `preparar` diz
  `desligada`. O `ai.ps1` foi testado com um `pwsh` de verdade e o núcleo de mentira; o `keep ia confinar` do Windows só
  foi compilado (`cargo check --target x86_64-pc-windows-msvc`), não rodou num Windows.

## App do Android, fatia 3b: as opções de uma pergunta da IA como botões (0.3.159)

Pedido de 05/12/2026: o "botão de aprovar" da fatia 3 de `docs/android.md`. Uma pergunta do Claude ou do Codex no pé
da aba (as opções numa lista, uma sob o ponteiro, e a dica embaixo, como o `keep` do computador lê) mostra as opções
como botões sobre a barra de teclas; o toque leva o ponteiro até a opção, uma seta por vez, cada uma depois que a tela
mostra a anterior, e só aperta Enter com o ponteiro na opção. Só na aba aberta, onde o terminal mostra o que se
aprova: a notificação abre a aba e não aprova nada sozinha.

- [x] Android: no emulador (API 35, arm64-v8a), por `tools/android-e2e.sh` e, no APK assinado, por `--release`: uma
  pergunta desenhada como a do Claude por um script na aba, sob uma tela cheia cujo topo sobe para o histórico quando
  os botões aparecem, que a desenha de novo a cada seta, os botões Yes e No sobre a barra, e No, tocado, mandando a
  seta para baixo e, com o ponteiro em No, o Enter (`^[[B`), com os botões fora
  depois; a leitura da pergunta (as telas de verdade que o `keep` do computador lê, a opção quebrada na tela estreita
  e o que não é pergunta), as guardas do toque (o toque duplo, a pergunta já respondida e a aba anexada de novo) e a
  escolha pela tela (o Enter só com o ponteiro na opção) em testes de unidade da página, com sabotagem de cada regra:
  o teste dela cai.
- [ ] Android num aparelho real, e com o Claude e o Codex de verdade numa aba; ver `docs/android.md`.
- [x] Mac e Windows: nada muda.

## PR-Agent só quando o Jev julga importante, nunca no Brokerfy (0.3.161)

Pedido de 06/12/2026 (docs/ia.md, "Botões do Jev, do Ponytail, do PR-Agent e das skills"): a revisão do PR-Agent só
quando o Jev julga o pedido importante ou o usuário pede, e nunca no Brokerfy.

- [x] Mac e Windows: a skill é a mesma do núcleo nos dois (`SKILL.md` e `pr-agent.sh`, que no Windows roda no Git
  Bash); o `pr-agent.sh` dispensa a revisão no Brokerfy pelo workspace, pela pasta e pelo PR. Testado em
  `cargo test -p keep-ia --lib script::` (`no_brokerfy_a_revisao_nem_roda`), com sabotagem: o teste cai.
- [~] A decisão do Jev por mensagem é do gancho da skill `jev` (kit-mac, `ganchos.py`), como a do Ponytail, testada
  no `test_ganchos.py` com sabotagem da exceção do Brokerfy. Onde esse gancho não roda, a descrição da skill a deixa
  só para o pedido do usuário.

## App do Android, fatia 3c: o processo acaba com a atividade (0.3.163)

Achado no teste de ponta a ponta da 3b: tirado dos recentes e aberto de novo, o app às vezes abria sem a lista dos
computadores e sem os avisos. A desmontagem nativa do Tauri, quando a atividade acaba, cai sozinha na maioria das
vezes (`pthread_mutex_lock called on a destroyed mutex`, no `logcat`), e a abertura seguinte começa do zero; quando o
processo sobrevive, o Tauri não refaz a atividade nele, e a página aberta de novo não fala com o Rust. Agora a
atividade que acaba (tirada dos recentes, ou encerrada pelo Android) termina o processo antes dessa desmontagem. E
nenhuma mudança de configuração a refaz: o manifesto declarava só a rotação, o teclado, o idioma e o tema, e mudar o
tamanho da fonte ou da tela, ou as cores do papel de parede, refazia a atividade no mesmo processo; agora declara
todas.

- [x] Android: no emulador (API 35, arm64-v8a), por `tools/android-e2e.sh` e, no APK assinado, por `--release`: a
  fonte do Android maior e de volta, com o app na frente, não refaz a atividade, e a lista fica na tela no mesmo
  processo (com o APK da 0.3.159, o teste cai nesse passo); o app sai da frente pelo voltar da tela inicial com o
  mesmo processo e o serviço de pé; tirado dos recentes, termina o processo sem cair (nenhuma linha fatal dele no
  `logcat`), e aberto de novo tem a lista e os avisos de volta (sabotado, a atividade sem terminar o processo, o
  teste cai nesse passo).
- [x] Android no Samsung SM-S931B: ao mudar a fonte durante o pareamento na 0.3.159, o Android recriou a
  atividade no mesmo processo e perdeu a tela do código. Na 0.3.163, a mesma prova preservou a tela e o processo.
  O roteiro do APK assinado verifica isso na tela de pareamento e segue até listar as abas.
- [x] Mac e Windows: nada muda.

## Reserva de ritmo das contas do Claude (0.3.164)

O núcleo comum calcula a reserva semanal até o primeiro reset de uma conta ligada do Claude. Aberturas por pedido ou
passagem e retomadas automáticas usam a fila. O GPT principal, se ligado e com folga, é o último recurso. Abas em
curso e escolhas manuais não são interrompidas pelo ritmo. Sem destino, não há aviso no rodapé. Ver
[Reserva de ritmo](ia.md#reserva-de-ritmo-do-claude).

- [x] Núcleo comum: o cálculo, o limiar de 88% a 90%, a medição velha e o GPT desligado têm testes. O teste do
  cálculo cai se a reserva arredondar sempre para cima ou tomar o reset da própria candidata.
- [~] Mac: o KeepDev compilou e `tools/usage-test.sh` confirmou que o app grava e relê os ritmos com o núcleo real.
  O teste visual do rodapé foi preparado, mas não foi executado com a tela bloqueada.
- [~] Windows: os mesmos controles de ritmo global e por conta no rodapé. A página passou no `tsc` e no vitest,
  e o núcleo compilou para Windows. Não exercitado na WebView2 de um Windows.

## Botão Parear o celular (0.3.166)

No topo da janela, ao lado do envelope, inclusive com a barra lateral recolhida. A folha usa o mesmo componente
movível e não bloqueante das outras perguntas (ver `docs/remoto.md`).

- [x] Mac: QR, código selecionável, validade, impressão digital e **Gerar outro**. O mesmo núcleo do terminal
  entrega o código só à folha. Fechar ou renovar retira a chave temporária, e a folha se fecha ao vencer ou parear.
  O comando recusa pedidos de uma aba ou do Claude Code.
- [~] Windows: o botão e a folha informativa usam os controles acessíveis do app. Ainda não gera QR nem aceita
  o pareamento local. A troca de chaves depende da trava e permissões Unix na `authorized_keys`, e o Android
  chama a ponte do computador por `sh`. A implementação no Windows exige o equivalente com ACLs e comandos
  próprios do OpenSSH de lá.

## Skills recolhíveis no rodapé (0.3.167)

Abaixo de Memória RAM e Consumo de IA, **Skills** tem uma divisória e um cabeçalho acionável pelo teclado.
Começa recolhida e, ao expandir, mostra uma chavinha por linha. O Jev passa para a lista, mas os valores do
OpenRouter e os avisos continuam no Consumo de IA. As chavinhas usam os mesmos comandos do núcleo.

- Mac: o estado usa as preferências do app, como o recolhimento do Consumo de IA. O teste de interface é
  `tools/automation-switch-test.sh`, com reabertura do KeepDev.
- Windows: usa o armazenamento local do WebView, como o Consumo de IA. O teste em `iaStore.test.ts` reprova
  sem a gravação da preferência e cobre a reabertura nos dois estados. A interface não foi inspecionada em
  um Windows real.


## Jev é conta de IA (0.3.168)

No Mac e no Windows, a chavinha do Jev sai de **Skills** e fica no **Consumo de IA**, na coluna das contas
em ambos os modos. O Jev instalado aparece mesmo sem chave. Uma chave sem Jev
instalado mantém a leitura sem chavinha. Desligar esmaece o nome e não para a medição. A fila de contas e
`keep ia automacao` não mudam.

- Mac: `tools/automation-switch-test.sh` confere a posição, a instalação sem chave, o arquivo do liga/desliga e
  a mudança externa. `tools/usage-footer-test.sh` confere a coluna e os valores com chave.
- Windows: teste de unidade da lista de Skills e cenário e2e do rodapé sem chave, nos dois modos, com o
  comando real. Não inspecionado em um Windows real.


## Gasto de 30 dias, crédito e Skills em duas colunas (0.3.170)

No Mac e no Windows, o `spent30d` aparece só no rodapé, sem inventar um valor se o núcleo não o manda.
**Skills** tem duas colunas iguais, preenchidas da esquerda para a direita com as instaladas.
A lixeira do Jev pede confirmação, apaga só a credencial local e volta a oferecer **Conectar** no **+**.
O núcleo recusa pedidos vindos de uma aba ou IA.

Desde a 0.3.177, no rodapé aberto, **Jev** ocupa a primeira linha. **OpenRouter** e a lixeira ficam na
segunda, no padrão do e-mail das outras contas. Seguem **Gasto em 30 dias**, por extenso, com barra, valor
e chavinha, e a linha **Saldo**, valor, **Pôr Crédito**. Os valores coincidem pela borda direita mesmo com
a fonte ampliada e o botão fica na coluna da chavinha. No rodapé dobrado, **Jev · OpenRouter**
ocupa só uma linha, com o valor do gasto e a chavinha. Não há lixeira, barra, saldo nem botão de crédito ali.

- Mac: `tools/usage-footer-test.sh` confere o valor, a ordem e a geometria dos dois modos pela acessibilidade.
- Windows: os mesmos modos são verificados pelo cenário ponta a ponta em `apps/windows/src/e2e.ts`.

## Tempo de 1% na reserva semanal do Claude (0.3.175)

O núcleo, o CLI e os rodapés do Mac e do Windows usam minutos por 1% da semana (120 min por padrão).
O mesmo campo aceita horas e minutos. O núcleo converte os valores antigos de `ritmo` e guarda os valores novos
em `tempo1pct`, global e por conta. A ordem de escolha e as abas em curso seguem as mesmas regras.
Veja `docs/ia.md`.

- Mac e Windows, núcleo e CLI: `cargo test -p keep-ia` e o teste com o núcleo de verdade em `tools/usage-test.sh`.
- Rodapé do Mac: `tools/usage-footer-test.sh`. Rodapé do Windows: `iaStore.test.ts` e compilação do front-end.
  O rodapé do Windows não foi exercitado no WebView2.

## Verificação final na Engenharia (0.3.176)

No Mac e no Windows, **Skills → Engenharia** instala também `verification-before-completion` no Claude Code
e no Codex. O núcleo instala, atualiza e remove os arquivos junto com os das outras skills do pacote. O padrão
continua desligado em instalações novas. Os dois apps acompanham os novos `SKILL.md` na mesma leitura de estado.
O plugin de compactação e o Superpowers completo ficaram de fora nos dois sistemas. [Avaliação](avaliacao-skills-06-12.md)

- Núcleo comum. O teste confirma o padrão desligado e a instalação e remoção nos dois agentes. Sem o registro
  da skill no pacote, o teste falha porque faltam o `SKILL.md` e a licença.
- Mac. O teste de modelo `tools/usage-test.sh` confere que o rodapé acompanha a skill nos dois agentes.
  O teste de interface do KeepDev não pôde ser concluído sem acesso à Acessibilidade nesta sessão.
- Windows. A mudança na assinatura dos arquivos foi testada no backend Tauri no Mac. A interface passou no
  vitest e na compilação local. Sem execução em um Windows real.

## Base responsiva do Android (0.3.178)

- Windows e Android usam a moldura, a estrutura da barra lateral e a área de terminal de `packages/ui`. No
  Windows o estado, as ações e o comportamento da janela permanecem locais.
- Android alterna a barra persistente e a gaveta sem encerrar a sessão e lembra quais workspaces estão recolhidos.
  O teclado e a barra de teclas preservam a área segura da tela. Veja [Paridade Android](paridade-android.md).
- Mac: sem mudança no app Swift ou no protocolo.

## Conta nova do Claude com o Fable desligado (0.3.184)

Toda conta do Claude que entra no Keep, por qualquer caminho, chega com a chavinha do Fable desligada; as que já
estavam ficam como estavam. Tudo no núcleo (`contas::estreias`, ver `docs/ia.md`, "Conta nova do Claude"): os dois
apps mostram o `fableOff` que ele dá, e o Android herda do computador. Nenhuma mudança nos apps.

- Núcleo comum: `cargo test -p keep-ia` cobre a conta nova pelo login (global e pasta fixa), pela adoção, pelo
  `/login` na aba e pela volta depois da exclusão, a conta antiga intocada, o Fable ligado que um login de novo não
  desliga e o GPT sem marca. Cada teste novo cai com a marca tirada de `estreias`.
- Mac e Windows: a leitura do `fableOff` na chavinha já é coberta (`tools/usage-footer-test.sh`, `iaStore.test.ts`);
  não rodei os testes de interface para esta mudança, que não toca nos apps.

## Teste web local na Engenharia (0.3.186)

No Mac e no Windows, **Skills → Engenharia** instala também `teste-web-local` no Claude Code e no Codex, com os
outros arquivos do pacote; o padrão continua desligado em instalações novas, e onde a Engenharia já está ligada o
núcleo grava a skill na leitura do estado. Os dois apps acompanham o `SKILL.md` novo na assinatura dos arquivos.
[Avaliação](avaliacao-skills-segunda-rodada.md)

- Núcleo comum: o teste da Engenharia confere o padrão desligado e a instalação e remoção nos dois agentes; sem o
  registro da skill no pacote, ele falha porque faltam o `SKILL.md` e a licença.
- Mac: `tools/usage-test.sh` confere que o rodapé acompanha a skill nos dois agentes.
- Windows: a assinatura dos arquivos foi testada no backend Tauri no Mac. Sem execução em um Windows real.

## Botão Senha no Windows: a hora, o cofre de teste e o roteiro (0.3.187)

Pedido de 07/12/2026: o botão Senha do app do Windows com paridade ao do Mac (a chave à direita da hora, com nome e
senha, do #126 e seguintes). O cartão, a chave, o envio da senha pela entrada padrão e o Gerenciador de Credenciais já
existiam (0.3.114, 0.3.117, 0.3.142, 0.3.149); faltavam a hora, um cofre de teste e o roteiro de ponta a ponta. O
desenho, as teclas (Enter guarda, Esc fecha, F6 vai e volta) e os nomes acessíveis ("Senha para a IA", "De que é esta
senha", "Editar “nome”", "Apagar “nome”") são os do Mac.

- [~] A hora à direita da bateria (`ui/Battery.tsx`: `clockText`, "HH:mm" de 24 horas, que vira com o minuto,
  `untilNextMinute`), e a chave à direita dela, como no `BatteryIndicator` do Mac. Com a barra lateral escondida, a
  bateria e a hora vão para a barra de título, antes da chave (no Mac, na fileira de abas); antes, ali só ficava a
  chave. A bateria e a hora aparecem em tela cheia, quando a barra de tarefas some, como no Mac com a barra de menus
  fora da vista. Provado no vitest (`battery.test.ts`, sabotado: sem o zero à esquerda e sem o acerto do minuto, cai);
  a hora na tela não foi vista: o WebView do Mac não tem `navigator.getBattery`, e sem bateria nada aparece.
- [~] O cofre de teste no Windows (`senha::cofre`): com `KEEP_IA_TESTE_CHAVEIRO`, as senhas (e as do e-mail, que usam o
  mesmo cofre) vão para uma pasta, um arquivo por item, com o nome do item escapado (`%3A` no lugar do ":"), para dois
  itens nunca caírem no mesmo arquivo. Numa casa de teste (`KEEP_IA_HOME`) sem ele, o núcleo recusa, como o Chaveiro
  no macOS (`credencial::security`): um teste esquecido ali não grava no cofre da pessoa. Sai o `shortcut` de
  `senha.rs`. Provado no `cargo test -p keep-ia` do Mac (`cofre_de_teste`, com duas sabotagens: o ":" fora do escape e
  a trava da casa de teste) e no `cargo check -p keep-ia --target x86_64-pc-windows-msvc --all-targets`.
- [~] O roteiro de ponta a ponta (`src/e2ePasswords.ts`, cinco passos, nas rodadas com `KEEP_E2E_IA`): a chave na barra
  lateral e na barra de título, com o nome, a dica e a bateria logo antes quando ela aparece; o cartão com o teclado no
  nome e Guardar só com o nome e a senha, num campo mascarado; Enter guarda, fecha, devolve o teclado ao terminal e não
  deixa a senha na página; a linha com a data, Editar (renomeia com a senha vazia, que o núcleo lê do cofre para mudar
  de nome) e Apagar (diz e tira); Esc fecha. O `e2e/ia-falso.mjs` passa a repassar ao `keep` de verdade a entrada
  padrão do `guardar` (antes ela não chegava). Rodado no Mac em 07/12/2026 (0.3.190), no app aberto como pelo
  `tools/dev-isolado.sh`, contra o núcleo e um keepd de verdade, com o `security` de mentira dos testes: os cinco passos
  passam, e com o cofre recusando o Enter cai dizendo o aviso do cartão. No Windows, fica para quando o CI voltar.
- [x] O app do Windows volta a abrir no Mac (0.3.190). O `tauri.macos.conf.json` troca a lista de janelas inteira e não
  dizia `"create": false`: o Tauri fazia a `main` antes do `setup`, e o `glass::open_main` parava o app na partida com
  "a webview with label `main` already exists". O `dev-isolado.sh` e o roteiro no Mac caíam assim desde a janela
  transparente. Provado no `glass.rs` (`no_configuration_makes_the_first_window_itself`, que lê as três
  configurações; sabotado: sem o `create` no Mac, cai) e no roteiro acima.
- [ ] A IA presa à pasta do workspace no Windows não usa as senhas. O token restrito não alcança o Gerenciador de
  Credenciais (o CI já tinha visto isso com o login do Claude Code: "Credentials cannot be saved from this logon
  session"), e o cano do keepd só aceita o usuário inteiro. Agora o `keep ia senha usar` preso diz isso
  (`confinar_win::preso`), em vez de "a senha sumiu do cofre", que faria a IA pedir à pessoa que a guardasse de novo.
  O caminho: o `keep ia confinar`, que fica fora da prisão enquanto a IA roda, entregaria a senha ao `usar` por um
  cano só da pasta dela. No Mac a IA presa lê o Chaveiro. O mesmo vale para o envio de e-mail pela IA presa (`keep ia
  email enviar`), que lê a senha do mesmo cofre.
- Não visto num Windows de verdade: a chave, o cartão, a hora, o Gerenciador de Credenciais (CredWrite e CredRead, que
  cifram com o DPAPI do usuário), o cofre de teste e o recado à IA presa.

## Trabalho nas abas pelo celular e `keep workspace renomear` (0.3.188)

Fatia B, parte 1, do plano do Android (`docs/android.md`, "Trabalho nas abas"): a folha de ações do app do Android
cria, renomeia, divide, flutua, guarda, solta, junta, move, fecha e reabre abas, painéis e workspaces no computador,
pela API do `keep` de lá e por mensagens do protocolo. No núcleo, `keep workspace renomear W NOME` (método
`workspace.renomear`) grava no `names.json` o nome que os apps mostram, e o `keep ls --json` diz esses nomes em
`workspaces`; `keep … --host` só o manda a um `keep` de lá a partir da 0.3.188.

- [x] Núcleo comum: `cargo test -p keep-restauro` (o nome entra, troca e sai, e o resto do arquivo fica; sabotado o
  tirar, o teste cai), `cargo test -p keep` (a linha de comando, a tabela da API e a versão mínima remota) e
  `tools/controle-test.sh` (renomear, achar pelo nome dado, o nome próprio que tira o dado, as recusas; sabotada a
  regra do nome próprio, o roteiro cai).
- [x] Mac e Windows: os dois apps releem o `names.json` e mostram o nome dado; nada muda neles. Não rodei os testes de
  interface para esta mudança.

## Painéis, paleta e busca no celular, e o lado de cada painel no `keep ls --json` (0.3.191)

Fatia B, parte 2, do plano do Android: a aba aberta no celular mostra os painéis como o computador os desenha, e a
paleta acha comandos, abas e pastas, busca neste painel e em todas as abas, e volta e avança pelo histórico de foco. A
árvore de painéis do app do Windows (`buildTree`, `grounded`, `floatFrame` e a aritmética das divisórias) foi para
`packages/ui/panes.ts`; o `layout.ts`, o `splits.ts` e o `api.ts` do Windows a reexportam, e o Android a usa. O
`keep ls --json` diz o lado de cada painel (`direcao`: `direita` ou `abaixo`).

- [x] Núcleo comum: `cargo test -p keep` (o lado no JSON de um painel e nada numa aba) e `tools/controle-test.sh` (o
  painel dividido abaixo diz `abaixo`).
- [x] Windows: nada muda no que o app faz; `tsc` e os testes da página (os de `floatLayout`, `logic` e `splits` rodam
  sobre a árvore compartilhada; os de `focusHistory`, `palette` e `reveal`, sobre o histórico de foco e a busca, que
  também foram para `packages/ui`). Não rodei o roteiro da WebView2.
- [x] Mac: nada muda.

## Modo de cópia por toque e arquivos da conversa no celular, e `keep aba arquivos` (0.3.192)

Fatia B, parte 3, do plano do Android: o modo de cópia sobre o painel do celular, com o dedo e as teclas do modo, e
os arquivos da conversa do Claude Code de uma aba. O modelo e a vista do modo de cópia saíram do app do Windows para
`packages/ui` (`copyMode.ts`, `copyModeView.ts`): o Windows os reexporta e diz o que é dele (a área de transferência
do sistema; um clique ou o teclado indo embora saem do modo). O leitor dos arquivos da conversa saiu do app do
Windows para o núcleo (`crates/keep-conversa`), que o Windows usa no lugar e o `keep aba arquivos W A` (método
`aba.arquivos`) usa no computador, para o celular.

- [x] Núcleo comum: `cargo test -p keep-conversa` (as regras do leitor, os testes que eram do Windows) e
  `tools/controle-test.sh` (uma aba sem conversa, uma que não existe); o núcleo do Android contra um sshd, com um
  Claude falso numa aba, a statusLine e a transcrição dele.
- [x] Windows: nada muda no que o app faz; `tsc` e os testes da página (os do modo de cópia, sobre o modelo
  compartilhado, com os casos comuns com o Mac). O crate do app compilou no Mac com o leitor do núcleo. Não rodei o
  roteiro da WebView2.
- [x] Mac: nada muda (o leitor dele é o `ChatFiles.swift`, com os mesmos casos).

## Senhas e e-mail da IA no celular (0.3.193)

Fatia C, parte 1, do plano do Android: as folhas de senhas e de contas de e-mail da IA do computador, no celular,
pelo `keep ia senha|email` de lá. A lógica das duas folhas do app do Windows (o que o núcleo lista, o que Guardar pode
pedir, o preenchimento pelo provedor do endereço) saiu para `packages/ui` (`passwords.ts`, `email.ts`), com a resposta
do núcleo (`CoreAnswer`, em `core.ts`); o `passwords.ts`, o `email.ts` e o `api.ts` do Windows a reexportam.

- [x] Núcleo comum: nada muda; o núcleo do Android contra um sshd guarda, lista e apaga uma senha e lê as contas de
  e-mail num `keep ia` com casa e Chaveiro de teste, e recusa o que o celular não pede.
- [x] Windows: nada muda no que o app faz; `tsc` e os testes da página (os de senhas e de e-mail, sobre a lógica
  compartilhada). Não rodei o roteiro da WebView2.
- [x] Mac: nada muda.

## Aparelhos pareados, revogação e servidores pelo celular (0.3.194)

Fatia C, parte 2, do plano do Android. O núcleo ganhou `keep host aparelhos [--json]` (os aparelhos pareados com o
computador, pelo nome e pela impressão digital da chave, lidos das linhas `keep-aparelho:` do `authorized_keys`) e
`keep host revogar <impressão> [--json]` (tira só a linha daquela chave); `keep host add` e `rm` passaram a responder
em JSON com `--json`. O `authorized_keys` pode vir de `KEEP_AUTHORIZED_KEYS` (os testes; o `parear` também o lê).

- [x] Núcleo comum: `cargo test -p keep` (as linhas dos aparelhos, dois de mesmo nome, e revogar tira só a chave
  dada); o núcleo do Android contra um sshd revoga outro aparelho e nomeia e tira um servidor.
- [ ] Windows: `aparelhos` e `revogar` respondem que o celular pareia com um Mac ou um Linux (o Windows não é pareado
  pelo celular; ver acima). Nada muda no app.
- [ ] Mac: os comandos valem no terminal; o app do Mac não tem a lista dos aparelhos (a folha Parear o celular só
  mostra o QR). Fica para quando o Mac tiver a folha de ajustes do computador.

## Arquivos do celular e do computador no app do Android (0.3.195)

Fatia C, parte 3, do plano do Android: vários arquivos de uma vez, a foto da câmera e o "Compartilhar" de outro app
na caixa de composição, e um arquivo da conversa trazido ao celular para abrir ou compartilhar. Tudo é do app do
Android (o seletor, a câmera e as intenções do sistema); no computador, só o `sh` e o `cat` de sempre leem o arquivo.

- [x] Núcleo comum: nada muda.
- [x] Windows: nada muda (o arrastar e soltar e o colar arquivo já anexam no app do Windows).
- [x] Mac: nada muda.

## Parear outro aparelho pelo celular (0.3.196)

Fatia C, parte 4, do plano do Android: a folha Aparelhos e servidores do celular mostra o QR de uso único que o
computador gera para outro aparelho, como a folha "Parear o celular" do Mac (`keep host parear --pela-janela`). O
núcleo comum só ganhou `KEEP_CHAVE_DO_HOST`, a chave de host do sshd de teste, para os testes.

- [x] Núcleo comum: `cargo test -p keep`; o núcleo do Android contra um sshd gera o código, outro aparelho pareia com
  ele, e um código largado sai do `authorized_keys`.
- [ ] Windows: o app do Windows não gera o QR (o Windows não é pareado pelo celular; ver acima). Nada muda.
- [x] Mac: nada muda (a folha "Parear o celular" já faz isso).

## Rodapé do computador no celular (0.3.197)

Fatia D, parte 1, do plano do Android: a memória RAM do host e o consumo de IA das contas, só leitura, sob a lista do
computador. O que dizia o uso no Windows (os tipos das contas, `percentText`, `untilText`, `level`, `numberedName`)
mudou para `packages/ui/usage.ts`, que o `ia.ts` do Windows reexporta; o medidor de RAM do Windows usa o mesmo
`gigabytes`.

- [x] Núcleo comum: nada muda (`keep restauro memoria` e `keep ia uso --cache` já respondiam em JSON).
- [x] Windows: os mesmos textos e limites; `npx vitest run` e `tsc` passam com o módulo compartilhado.
- [x] Mac: nada muda.

## Interruptores do rodapé no celular (0.3.198)

Fatia D, parte 2, do plano do Android: ligar e desligar cada conta (e o Fable dela), subir e descer na ordem, ligar e
desligar as skills e ver o saldo do Jev, no rodapé do computador no celular. A leitura do Jev, dos interruptores e dos
modelos (`readJev`, `readAutomation`, `readModels` e o que dizem o saldo) mudou do `ia.ts` do Windows para
`packages/ui/usage.ts`, que o Windows reexporta.

- [x] Núcleo comum: nada muda (os comandos já existiam e respondem em JSON).
- [x] Windows: os mesmos textos e regras; `npx vitest run` e `tsc` passam com o módulo compartilhado.
- [x] Mac: nada muda.

## IA da aba no celular (0.3.201)

Fatia D, parte 3, do plano do Android: a conta da aba, a troca confirmada e o adormecer e acordar da conversa, na folha
de ações da aba no celular. A ordem (`FOLLOW_ORDER`, `keyOf`, `accountKeys`, `numberOf`) e a leitura da troca
(`readSwitch`, `refusalText`) mudaram do `ia.ts` do Windows para `packages/ui/usage.ts`, que o Windows reexporta.

- [x] Núcleo comum: nada muda (`keep ia abas`, `keep ia trocar` e `keep restauro` já respondiam em JSON).
- [x] Windows: as mesmas regras; `npx vitest run` e `tsc` passam com o módulo compartilhado.
- [x] Mac: nada muda.

## Aparência no celular (0.3.204)

Fatia E, parte 1, do plano do Android: a tela Aparência com o tema do terminal do catálogo e o tamanho do texto. O
catálogo dos temas (`themes/catalog.json` e o leitor `themes/ghostty.ts`) mudou de `apps/windows/src` para
`packages/ui/themes`, e o tema que o xterm.js veste (`xtermColors`) saiu da paleta do Windows para lá.

- [x] Núcleo comum: nada muda.
- [x] Windows: o mesmo catálogo e as mesmas cores; `npx vitest run` e `tsc` passam.
- [x] Mac: nada muda (o Mac lê os temas do Ghostty).

## Atalhos de teclado e config.lua no celular (0.3.205)

Fatia E, parte 2, do plano do Android: as teclas padrão dos comandos num teclado físico ligado ao celular e o sinal
de `config.lua` inválido no rodapé. A tabela dos atalhos (`atalhos.cases.json`) mudou de `apps/windows/src` para
`packages/ui`, de onde o Windows, o núcleo (`include_str!` em `crates/keep/src/lua/atalhos.rs`), o roteiro do Mac
(`tools/atalhos-test.sh`) e o Android a leem.

- [x] Núcleo comum: só o caminho da tabela; `cargo test -p keep` passa com ela no lugar novo.
- [x] Windows: as mesmas teclas; `npx vitest run` e `tsc` passam.
- [x] Mac: `tools/atalhos-test.sh` lê a tabela no lugar novo.

## Atalhos do ícone no celular (0.3.206)

Fatia E, parte 3, do plano do Android: o equivalente móvel do painel rápido, nos atalhos do ícone do Keep (as abas
abertas por último). Tudo é do app do Android (o `ShortcutManager` do sistema).

- [x] Núcleo comum: nada muda.
- [x] Windows: nada muda (o painel rápido do Windows segue com o atalho global).
- [x] Mac: nada muda (o terminal rápido do Mac segue).

## Caminhos tocáveis no celular (0.3.214)

Fatia B do plano do Android: um toque num caminho que a aba escreveu, de um arquivo que existe no computador, abre a
folha dele no celular. O leitor dos caminhos (`paths.ts`) mudou de `apps/windows/src` para `packages/ui`, com as
pastas nomeadas perto (`foldersNear`, antes no `links.ts` do Windows); a conferência no sistema de arquivos
(`find_paths`) mudou do app do Windows para o núcleo (`crates/keep-conversa`), que o Windows usa no lugar e o método
novo `caminhos` da API (`keep caminhos CAMINHO...`) usa para o celular, pelo SSH.

- [x] Núcleo comum: `keep caminhos`, com a casa para o `~`; `cargo test -p keep -p keep-conversa` passa.
- [x] Windows: os mesmos links de caminho, pelo núcleo; `npx vitest run` e `tsc` passam.
- [x] Mac: nada muda (o `LinkOpener` do Mac pergunta ao sistema de arquivos no lugar).

## Sem caminho até o computador, no celular (0.3.215)

O app do Android diz "Conectando a …" enquanto tenta os endereços e, quando nenhum responde e o celular não iria ao
endereço do Tailscale pelo Tailscale, começa a falha por "o Tailscale deste celular está desligado". Tudo é do
núcleo do Android (`conexao.rs`), que faz a conexão SSH dele mesmo.

- [x] Núcleo comum: nada muda.
- [ ] Windows e Mac: o `keep <host>:<nome>` passa pelo ssh do sistema e mostra o erro dele, sem a dica do Tailscale.
  Lacuna sem fatia: lá o Tailscale costuma ficar ligado com o computador.

## Sugestão do teclado no terminal, no celular (0.3.216)

No app do Android, a sugestão do Gboard tocada sobre o terminal troca a palavra na aba em vez de colar de novo tudo o
que foi digitado desde o último Enter. A falha é do xterm.js (`CompositionHelper._handleAnyTextareaChanges`, que manda
o campo inteiro quando a mudança fora de composição não é um acréscimo no fim, e perde a que chega depois da olhada);
o app troca essa peça pela diferença do fim do campo (`apps/android/src/teclado.ts`). Desde a 0.3.253, também a
sugestão composta sobre a palavra já escrita, que o xterm.js manda errada (só o que passa do fim antigo do campo): o
app manda a diferença a cada mudança do campo, e o xterm.js não vê os eventos do teclado.

- [x] Núcleo comum: nada muda.
- [ ] Windows: o mesmo xterm.js, sem a troca. Lacuna sem fatia: o teclado de toque do Windows com sugestões passaria
  pelo mesmo caminho, e nenhum caso foi relatado.
- [x] Mac: nada muda (o terminal do Mac não é o xterm.js).

## Contexto na barra da conversa (0.3.217)

A barra embaixo da conversa do Claude Code mostra, depois do esforço, o tamanho do contexto que cada resposta relê
("contexto 73 mil": entrada, cache gravado e cache lido do último pedido, `context_window.current_usage` da
statusLine) e acrescenta "cache vencido", em laranja, quando o `prompt_cache.expires_at` já passou: a próxima resposta
grava o contexto inteiro de novo, bem mais caro que relê-lo. A dica do rótulo lembra o `/compact` e o `/clear`. Sem
pedido ainda (conversa nova) ou no Codex, o rótulo não aparece.

- [x] Núcleo comum: nada muda (a statusLine já gravava o JSON inteiro).
- [x] Mac: `ClaudeStatus.swift` e `ClaudeStatusBar.swift` (`claude-context`); `tools/status-test.sh --sabotage` e
  `tools/status-bar-test.sh` conferem.
- [x] Windows: `aiStatus.ts` e `ui/AiStatusBar.tsx` (`data-chip="context"`); `npx vitest run` e `tsc` passam.
- [ ] Android: o celular não tem a barra da conversa. Lacuna sem fatia.

## Conversa do Codex com o daemon nas worktrees (0.3.218)

Com o Codex 0.159 ou mais novo, a tela é cliente do daemon, e o travamento da thread fica com ele: o núcleo não
achava a conversa do Codex numa aba, ela nunca era vista fechar, e as worktrees dela ficavam para sempre. Agora ele
pergunta ao daemon as conversas carregadas e fica com a única de cima na pasta da tela, se ela é a única tela do Codex
nessa pasta; na varredura das órfãs, conversa carregada conta como viva.

- [x] Núcleo comum: `codex_daemon::carregadas`, `worktrees/abas.rs` (`thread_pelo_daemon`) e `worktrees/orfas.rs`
  (`rodando`); `cargo test -p keep-ia`, com sabotagem.
- [x] Mac: nada muda no app.
- [ ] Windows: o cliente do daemon do Codex é só unix (no Windows, só a tela), e a conversa do Codex com o daemon segue
  sem ser achada lá. Lacuna sem fatia.
- [x] Android: nada muda (quem fecha a aba e varre as worktrees é o computador).

## Ordem dos workspaces pelo celular e `keep workspace mover` (0.3.224)

A lista do app do Android vem na ordem da barra lateral do Mac, a mesma pela qual a fila da memória abre (quem está
acima abre primeiro), e o celular a muda lá, não numa cópia sua: arrastando o workspace pela alça do cabeçalho, ou por
Subir e Descer na lista. No núcleo, `keep workspace mover W [--antes OUTRO]` (método `workspace.mover`) põe o workspace
no `windows.json` do app do Mac, sob a trava do estado, com cada workspace na sua janela; o `keep ls --json` lista os
workspaces nessa ordem e diz `ordemDoApp`. O app do Mac relê o arquivo a cada 2 s e não grava por cima do que outro
escreveu antes de ler.

- [x] Núcleo comum: `cargo test -p keep-restauro` (a fila segue o `windows.json` mudado; duas janelas; sem o arquivo, a
  ordem do keepd e a recusa), `cargo test -p keep` (a linha de comando e a tabela da API) e `tools/controle-test.sh`
  (sem o app, recusa; com ele, `ls`, o arquivo, a fila de `keep restauro fila` e o método da API seguem o movido; outro
  keepd que não o do app é recusado sem tocar no arquivo do app).
- [x] Mac: `WindowStateStore` (`readIfChanged`, gravação condicionada ao carimbo lido) e `Session` (adota a ordem de
  fora); `tools/state-test.sh` (sabotada a condição, o teste cai) e `tools/workspace-order-test.sh` (no KeepDev, o
  movido de fora aparece na barra sem ser sobrescrito, e o Move Up da barra chega ao `windows.json` e ao `keep ls`;
  sabotada a adoção, 6 das 10 conferências caem).
- [ ] Windows: o `keep workspace mover` só grava a barra do app do Mac. O app do Windows guarda a ordem da barra no
  `state.json` dele; num computador Windows, a lista do celular vem na ordem do keepd e não se move daqui. Lacuna sem
  fatia.
- [x] Android: a lista na ordem do computador, o arrasto (`arrasto.ts`, sobre o `drag.ts` e o `reorder.ts` do Windows,
  agora em `packages/ui`) e Subir e Descer pelo `workspace.mover`; a ordem dos workspaces guardada no aparelho saiu.
  `tools/android-test.sh` e `tools/android-e2e.sh` (a lista segue o `windows.json` escrito ao contrário; o arrasto
  pela alça e o Subir na lista chegam ao arquivo e ao `keep ls` de lá; o movido no computador volta à lista).

## O chat do Codex nas cores do Claude (0.3.235)

docs/ia.md, "O chat do Codex nas cores do Claude".

- [x] Núcleo comum: `tui.theme = "ansi"` no `config.toml` do Codex na primeira subida numa aba (`keep ia rodar` no Mac,
  `keep ia confinar` no Windows; `cargo test -p keep-ia codex_tema`, com sabotagem) e os fundos da mensagem e da caixa
  (`keep-proto/src/ground.rs`, `cargo test -p keep-proto ground`, com sabotagem).
- [x] Mac: as linhas da caixa (`CodexRules.swift`, com a regra das duas leituras e sem linhas fora de vista;
  `tools/codex-rules-test.sh`, com sabotagem) e, na partida do app, a espera do cliente pelo fundo do tema resolvido
  (`ground-pending`, `ground` ao lado de `showing`; `tools/hibernate-logic-test.sh` e `cargo test -p keep-proto
  ground`, com sabotagem); captura lado a lado num Keep isolado, antes e depois, também com o app relançado sobre abas
  já abertas.
- [~] Windows: as linhas (`codexRules.ts`, com a mesma regra das duas leituras; vitest, com sabotagem) e os fundos
  pela sessão do app (`sessions.rs`, o mesmo filtro). A espera da partida não faz falta: a página resolve o tema antes
  de anexar as abas. Nos dois, o fundo do filtro é o da anexação. Não visto num Windows de verdade.


## Os pontos do cabeçalho pela palavra do próprio Claude (0.3.249)

Um workspace mostrava 4 pontos ao lado do nome quando só 2 abas tinham trabalho (pedido de 08/12/2026). O Mac lia o
turno só pela tela, e uma tela que ele não consegue ler deixa a última leitura de pé. O núcleo já lia primeiro o
`status` que o próprio Claude grava em `~/.claude/sessions/<pid>.json` (`estado_da_ia` em
`crates/keep/src/controle.rs`), e é ele que o `keep ls` e o celular mostram.

- [x] Mac: a mesma ordem. `busy` trabalha; `shell` é o azul do turno que acabou com trabalho rodando; `idle` acabou;
  `waiting` espera a pessoa. A tela fica para o resto: um diálogo à vista é sempre da pessoa, e a espera de um workflow
  continua azul com o Claude ocupado. A regra fica em `ClaudeActivity.turn` (`Snapshots.swift`), testada em
  `tools/claude-activity-test.sh`. O arquivo só vale se for do processo vivo: o `pid` vem do `keep ia abas`, e a hora
  de início tem de bater (`ClaudeSessionTurn` em `ClaudeStatus.swift`, testado em `tools/status-test.sh`). O "pode
  digitar" da barra continua pela tela.
- [x] Android: nada a mudar, porque já mostra o `ia.estado` do núcleo.
- [ ] Windows: o turno ainda vem só da tela (`readActivity` em `claude.ts`).

## O número da aba no título (0.3.252)

O Claude cita a aba pelo número dela (`keep geral abas`, `keep ver --aba N`, `keep enviar W N`), que não aparecia em
lugar nenhum (pedido de 09/12/2026). Agora ele vem entre o símbolo da IA e o título, só desenhado: o nome guardado, o
`keep renomear`, o título do programa e as buscas seguem sem ele. Quando falta espaço, é o título que se corta.

- [x] Mac: `Session.numberedTitle`, na fileira de abas, na barra lateral e no seletor; `tools/tab-number-test.sh`, com
  sabotagem.
- [x] Android: `comNumero` (`estado.ts`), na lista, no título da tela, na paleta e nas folhas; vitest.
- [x] A aba geral vai sem número (0.3.272, pedido de 10/12/2026): ela é o workspace, e o cabeçalho diz só o nome dele.
  Mac e Android; o Windows segue sem número em nenhuma.
- [ ] Windows: não mostra o número. Lacuna sem fatia.
