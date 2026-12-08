# Paridade do Keep no Android

Base em `0.3.167`. **Já** significa implementado na base indicada, com os testes e limites descritos em
[Android](android.md#testes). Não equivale a confirmação em aparelho real. A, N e B–E são as fatias do
[plano](android.md#plano-para-o-keep-inteiro-no-celular). **Nativo** indica mecanismo que não roda no Android e
como preservar a função. Lacunas de Windows e Mac seguem em [Paridade Windows](paridade-windows.md).

A base responsiva (0.3.178) extrai a moldura, a estrutura da barra lateral e o espaço do terminal. A lista muda
de posição sem reiniciar a aba. Recolher ou expandir um workspace é uma preferência do aparelho, independente
para cada computador e workspace. A faixa de abas completa, a árvore de painéis e os controles do Windows entram
nas fatias de cada superfície. Dividir as fatias sempre que necessário para que nenhuma capacidade fique sem destino.

Desde a 0.3.185, a aba geral identificada pelo anfitrião é o próprio cabeçalho, com estado e abertura pelo título.
A seta controla apenas a lista de outras abas. Títulos, terminal e folhas Android usam Cascadia Mono embarcada.
O valor da entrelinha e os critérios de ajuste da grade estão em [Android](android.md#fatias). O roteiro de
depuração no emulador conferiu a fonte, a entrelinha e a grade na 0.3.186.

Desde a 0.3.188 (fatia B, parte 1), a folha de ações cria, renomeia, divide, flutua, guarda, solta, junta, move,
fecha e reabre abas, painéis e workspaces no computador, e a lista mostra cada aba com os painéis dela embaixo. O
`keep` ganhou `keep workspace renomear`. O que a fatia B ainda deve, por parte, está nas linhas abaixo.

Na parte 3 (0.3.192), o modo de cópia por toque e os arquivos da conversa do Claude Code; com ela, a fatia B termina,
e o que sobrou dela está nas linhas abaixo com o motivo.

Na parte 2 (0.3.191), a aba aberta mostra os painéis como o computador: a faixa no celular, a divisão inteira com
divisórias móveis na largura, o flutuante por cima (movido e redimensionado pelo dedo) e as cápsulas ao pé. A árvore
de painéis é a de `packages/ui/panes.ts`, a mesma do Windows.

## Inventário do front-end Windows

Caminhos relativos a `apps/windows/src`. A coluna de entrega separa o que já existe do que falta ligar à interface
compartilhada.

| Superfície | Arquivos | Android |
| --- | --- | --- |
| Inicialização e ponte | `main.tsx`, `api.ts`, `ui/App.tsx`, `store.ts`, `state.ts`, `serialize.ts` | **Já** inicialização, lista e anexo remotos. **A** moldura, estado de seleção e ponte. **B–E** mutações e integrações por capacidade. |
| Barra lateral, título e terminal | `ui/Sidebar.tsx`, `ui/TitleBar.tsx`, `ui/TerminalArea.tsx`, `ui/Glyph.tsx`, `ui/icons.tsx`, `ui/common.tsx`, `ui/tabLook.ts`, `styles.css`, `styles-tabs.css`, `styles-terminal.css`, `tooltips.ts` | **Já** lista viva, ponto e texto de estado, terminal com reconexão. **A** gaveta, workspaces recolhíveis com estado salvo, terminal em tela cheia e barra persistente com espaço. **Já** (0.3.188) ações de aba, painel e workspace numa folha (⋯ e toque longo), painéis sob a aba deles. **B** faixa de abas completa e indicadores de pendências no cabeçalho recolhido. |
| Sessão, nomes e arranjos | `layout.ts`, `names.ts`, `naming.ts`, `tabOrder.ts`, `drag.ts`, `reorder.ts`, `putAway.ts`, `focusHistory.ts`, `splits.ts`, `paneActions.ts`, `paneMoves.ts`, `ui/PaneCarry.tsx`, `ui/divider.ts`, `ui/tabDrag.ts`, `ui/paneIcons.tsx` | **Já** rótulos do host e abertura individual de painéis. **Já** (0.3.188) criar, renomear (aba e workspace, no `names.json` de lá), dividir, flutuar, guardar numa cápsula e voltar à divisão, soltar e juntar painéis, mover para outro workspace, fechar e reabrir (aba, painel e workspace inteiro), e a ordem da lista por subir e descer, guardada no aparelho. **Já** (0.3.191) divisões e flutuantes desenhados na aba, divisórias e flutuantes movidos pelo dedo, cápsulas. **Já** (0.3.191) histórico de foco (voltar e avançar na paleta; `packages/ui/focusHistory.ts`). **B** arrastar abas e painéis para mover e juntar. **Nativo** o arrasto do mouse vira toque nas ações da folha. |
| Terminal e entrada | `terminals.ts`, `input.ts`, `keys.ts`, `kitty.ts`, `kittyKeys.ts`, `graphemes.ts`, `osc52.ts`, `paste.ts`, `clipboardFiles.ts`, `drop.ts`, `cut.ts`, `trust.ts`, `text.ts` | **Já** teclas, joystick, clipboard sensível, composição com rascunho e respostas assistidas. **A** tamanho visível, foco e anexo seguros. **B** seleção, teclado de programas, Unicode, opção de confiança, OSC 52 e confirmação de colagem. **C** caminho de arquivo, foto, anexo e compartilhamento pelos seletores Android. |
| Seletor, comandos e busca | `commands.ts`, `pickers.ts`, `recent.ts`, `palette/actions.ts`, `palette/bindings.ts`, `palette/caps.ts`, `palette/glyphs.ts`, `palette/hits.ts`, `palette/items.ts`, `palette/letters.ts`, `palette/overlay.ts`, `palette/preview.ts`, `palette/reveal.ts`, `palette/run.ts`, `palette/source.ts`, `ui/Picker.tsx`, `ui/PickerActions.tsx`, `ui/PickerPreview.tsx`, `ui/KeyCaps.tsx`, `styles-palette.css` | **Já** (0.3.191) paleta com os comandos, as abas (recentes primeiro) e as pastas das abas do host; busca no painel (`@xterm/addon-search`) e em todos os workspaces (`ClientMsg::Search`), com ida à linha e a marca (`packages/ui/hits.ts` e `reveal.ts`, os do Windows). **B** prévia VT da aba ao lado da lista. **E** editar atalhos físicos na paleta. **Nativo** as pastas do zoxide do host pedem um comando de shell lá: ficam as que as abas usam. |
| Modo de cópia | `copyMode.ts`, `copyModeView.ts`, `copyMode.cases.json` | **Já** seleção no histórico em texto. **Já** (0.3.192) o modo de cópia do computador (`packages/ui/copyMode.ts` e `copyModeView.ts`) sobre o painel: o dedo põe o cursor, as teclas do modo no lugar da barra, as do vim num teclado ligado, Copiar para a área de transferência sensível, sem digitar na sessão. **Nativo** arrastar para escolher: o toque põe o cursor e as teclas escolhem. |
| Arquivos e links | `chatFiles.ts`, `ui/FilesPanel.tsx`, `paths.ts`, `links.ts`, `urls.ts`, `deepLinks.ts`, `ui/LinksSettings.tsx` | **Já** enviar um arquivo do celular inteiro ao host. **Já** (0.3.192) os arquivos da conversa do Claude Code (`keep aba arquivos`, o leitor do painel do Windows no núcleo: `crates/keep-conversa`), com o caminho na aba ou copiado. **B** os da conversa do Codex (o nome dela vem da linha de status na tela) e os links verificados. **C** abrir ou compartilhar cópia, múltiplos arquivos, fotos, integração de URL e retorno OAuth respeitando as permissões da conexão. |
| Perguntas, acesso e ajustes | `ui/Overlays.tsx`, `ui/movable.ts`, `sheetPlace.ts`, `sheetPlace.cases.json`, `passwords.ts`, `email.ts`, `ui/Passwords.tsx`, `ui/Email.tsx`, `ui/PairingKey.tsx`, `confinement.ts`, `confinementStore.ts`, `ui/ConfineButton.tsx`, `styles-confine.css` | **Já** escanear ou colar código, conferir impressão digital, esquecer par. **Já** (0.3.193) as senhas e as contas de e-mail da IA do host, em folhas (`packages/ui/passwords.ts` e `email.ts`, os do Windows), pelo `keep ia` de lá, com a senha só pela entrada padrão e a tela fora das capturas. **Já** (0.3.194) os servidores do host, nomeados e tirados. **C** shell e diagnóstico de login com senha no host, confinamento do workspace no host. Parear com o Windows exige suporte equivalente a `authorized_keys` e à ponte de comando no OpenSSH de lá. |
| IA de cada aba | `aiStatus.ts`, `claude.ts`, `claudeHooks.ts`, `claudeSettings.ts`, `iaHooks.ts`, `ui/AiStatusBar.tsx`, `ui/AccountMenu.tsx` | **Já** status e botões sobre perguntas ativas do Claude/Codex. **Já** (0.3.201) a conta em que a conversa roda e a troca, confirmada (e de novo antes de interromper uma aba que trabalha). **D** estado detalhado, modelo, conta, ganchos, troca e retomada no host, sem mostrar conta desligada como destino. |
| Rodapé, alertas e recursos | `ia.ts`, `iaStore.ts`, `notify.ts`, `notifyStore.ts`, `ui/UsageFooter.tsx`, `ui/MemoryMeter.tsx`, `ui/Battery.tsx`, `ui/NotifySettings.tsx` | **Já** avisos das abas e toque que abre a sessão. **N** avisos do Android só por pedido de ação ou conclusão da geral. **Já** (0.3.197) a RAM do host e o consumo das contas, só leitura (`packages/ui/usage.ts`, o mesmo do Windows). **Já** (0.3.198) ligar e desligar contas e o Fable, a ordem, as skills e o saldo do Jev. **D** reserva, login, medição por modelo, Jev/OpenRouter e Skills recolhíveis, avisos dispensáveis e controles de notificações. |
| Persistência das sessões | `hibernation.ts`, `sleepWatch.ts`, `iaChores.ts`, `restauro.ts`, `worktrees.ts` | **Já** sessão continua ao sair e reconecta. **Já** (0.3.188) fechar de forma reversível, por um minuto, com Reabrir. **Já** (0.3.201) adormecer e acordar a conversa de uma aba pelas regras do host. **D** aba geral, restauro a cargo do host e lixeira com confirmação e prazo. Manter computador acordado é função do host. |
| Aparência | `appearance.ts`, `catalog.ts`, `color.ts`, `theme.ts`, `themes.ts`, `fonts.ts`, `fonts/*`, `themes/*`, `zoom.ts`, `schemeReport.ts`, `ui/AppearanceSettings.tsx`, `ui/CatalogPicker.tsx`, `ui/FontPicker.tsx`, `ui/ThemePicker.tsx`, `styles-appearance.css` | **Já** tema do sistema e fonte por pinça. **E** catálogo, prévia, fonte, zoom, cursores comuns, histórico, contraste e relato de tema ao terminal. |
| Atalhos e Lua | `atalhos.ts`, `atalhosStore.ts`, `atalhos.cases.json`, `focusHistory.cases.json`, `luaConfig.ts`, `luaStore.ts` | **E** atalhos físicos, preferências e erros Lua, aplicar aparência e ler estado do runner do host. Nenhum segundo runner executando os mesmos layouts e eventos. |
| Janelas e painel rápido | `windowModel.ts`, `windowPeers.ts`, `windowState.ts`, `windowSync.ts`, `windowTitle.ts`, `ui/windowMark.tsx`, `styles-windows.css`, `quick/api.ts`, `quick/boot.tsx`, `quick/chord.ts`, `quick/keys.ts`, `quick/look.ts`, `quick/main.ts`, `quick/shortcut.ts`, `quick/tab.ts`, `quickWorkspace.ts`, `ui/QuickSettings.tsx`, `styles-quick.css` | **E** vistas lembradas por dispositivo, painel rápido no app, ações de tela cheia e equivalentes para destacar abas. **Nativo** posição de janelas Windows e atalho global de outra aplicação. |
| Materiais de janela | `glass.ts`, `glassStore.ts`, `ui/GlassSettings.tsx`, `styles-glass.css` | **E** aparência adaptada ao terminal e contraste. **Nativo** Mica/Acrílico do DWM não existem no Android. |
| Provas | `*.test.ts`, `**/*.test.ts`, `e2e.ts`, `e2eAppearance.ts`, `e2eClip.ts`, `e2eGlass.ts`, `e2ePalette.ts`, `e2eQuick.ts`, `e2eTabs.ts`, `e2eTerminal.ts`, `e2eWindows.ts` | **A, N, B–E** mover os testes com a lógica, manter o roteiro Windows da WebView2 e usar `tools/android-e2e.sh` e o aparelho real para as interações móveis. |

## Superfícies do macOS

Referências Swift em `apps/macos/Sources/Keep`. Uma função disponível no Mac e ausente no Windows entra na
interface compartilhada quando portátil, mesmo que precise nascer ali. A tabela inclui os demais arquivos
versionados de `apps/macos` na linha de recursos e build.

| Tela ou fluxo | Referência | Android |
| --- | --- | --- |
| Janela principal, tela cheia, abas e barra lateral | `main.swift`, `KeepWindow`, `MainWindowController`, `TabStripView`, `SidebarHost`, `WorkspaceSidebar`, `SidebarStateStore` | **A** layout adaptativo, navegação, recolhimento persistente e cabeçalho que abre a aba geral. **Já** (0.3.188) ações e ordem. **B** indicadores agregados de atividade nas áreas recolhidas e remoção da vista sem encerrar a sessão. |
| Terminal, divisões e flutuantes | `TabContentContainer`, `SurfaceView`, `FloatingPane`, `PaneLayout`, `Session`, `DaemonPoller`, `Snapshots`, `TabEntity`, `WorkspaceEntity` | **Já** terminal, reconexão e tamanho 0×0 fora de vista. **Já** (0.3.188) dividir, flutuar, guardar e restaurar pelo keepd de lá. **Já** (0.3.191) painéis desenhados juntos na aba, foco entre eles pelo toque e pela faixa, divisórias e flutuantes redimensionados. |
| Seletor, paleta e busca | `PickerView`, `PickerActions`, `Command`, `FocusHistory`, `Zoxide` | **Já** (0.3.191) busca, ações por toque ou teclado, histórico de foco e as pastas das abas do host. **Nativo** o zoxide do host (ver acima). |
| Seleção, copiar/colar e histórico | `CopyModeOverlay`, `CopyMode`, `CutSelection`, `TerminalText`, `SurfaceView` | **Já** copiar pelo histórico, colar e compor. **B** seleção na superfície, mover cursor e copiar trecho, corte no prompt e aviso de paste. |
| Painel Arquivos e links no terminal | `ChatFilesPanel`, `DroppedFiles`, `ChatFiles`, `LinkOpener` | **B** arquivos da conversa e links, inclusive em imagens coladas e caminhos do Codex. **Já** (0.3.195) anexar do dispositivo (vários de uma vez, a câmera, o que outro app compartilha) e abrir ou compartilhar no celular um arquivo da conversa. **C** entregar arquivo a outra aba. O Finder vira seletor ou ação de compartilhar. |
| Folhas soltas, confirmações e preferências | `LooseSheet`, `SheetPlacement`, `main.swift`, `KeepWindow` | **C** folhas não bloqueantes para copiar e retornar ao campo, confirmação de ações destrutivas e ajustes acessíveis. |
| E-mail, Senha, servidores, QR e confinamento | `main.swift`, `PairingSheet`, `Session`, `Daemon`, `KeepCLI`, `WorkspaceConfinement` | **Já** cliente de pareamento. **Já** (0.3.193) cofre e e-mail do host. **Já** (0.3.194) aparelhos pareados e revogação (`keep host aparelhos`, `revogar`), e os servidores do host (`keep host ls`, `add`, `rm`). **Já** (0.3.196) o QR de uso único gerado pelo host para parear outro aparelho (`keep host parear --pela-janela`). **C** configurar confinamento (o host ainda não tem comando para gravar a escolha; só os apps gravam o `confinement.json`). |
| Conta e status da aba | `AccountMenu`, `ClaudeStatusBar`, `AIChoice`, `ClaudeStatus` | **Já** estado e resposta às perguntas na sessão. **Já** (0.3.201) a conta da aba e a troca com confirmação. **D** motor, modelo, ritmo e avisos da aba. |
| Rodapé, RAM, energia, avisos e skills | `UsageFooter`, `MemoryMeter`, `BatteryIndicator`, `AIUsage`, `Notifier`, `Keeper` | **Já** avisos e abertura de aba. **N** gatilhos específicos do Android. **Já** (0.3.197) consumo e RAM do host (`keep ia uso --cache`, `keep restauro memoria`). **D** bateria/relógio disponíveis no dispositivo, login, ordem, saldo, habilidades, chaves e mensagens de estado. |
| Hibernação, restauro e worktrees | `Hibernation`, `HibernationPolicy`, `Worktrees` | **Já** (0.3.201) adormecer e acordar pelo host (`keep restauro adormecer|acordar`), que diz por que não adormeceu. **D** worktrees, avisar quando há trabalho em andamento e respeitar o minuto de reabertura antes da lixeira. |
| Temas, fonte, zoom, Lua e teclas | `GhosttyApp`, `ZoomControl`, `TerminalPrefs`, `TerminalZoom`, `ShortcutsFile`, `Shortcuts`, `LuaConfigWatcher`, `LuaConfig` | **Já** claro/escuro e pinça. **E** temas, fonte, atalhos, sinal de configuração inválida e controles do runner remoto. |
| Terminal rápido, várias janelas e vidro | `QuickTerminal`, `KeepWindow`, `Glass`, `CursorEffect`, `SurfacePool` | **E** vista rápida e vistas independentes quando houver espaço. **Nativo** atalhos globais, Liquid Glass, shaders de cursor e superfície Metal pertencem ao AppKit/libghostty. No Android há estilo equivalente sem o material, o cursor do xterm e navegação dentro do app. |
| Diagnóstico, recursos e build | `Trace`, `ARCHITECTURE.md`, `Keep.xcodeproj/**`, `project.yml`, `Sources/Keep/Assets.xcassets/**` | **A–E** documentação, diagnóstico de regressões sem texto do terminal, recursos visuais e APK testado por fatia. **Nativo** Xcode, xcassets e rastreamento AppKit compilam ou inspecionam o Mac. Android usa Tauri, Gradle, os recursos Android e logcat. |

## Limites das plataformas

- O Android não é servidor Keep nem executa PTYs locais. As ações sobre processos, cofre, restauro, confinamento
  e Lua acontecem no computador autenticado. Uma alteração da configuração de um host não afeta outro.
- A entrega usa APK de 64 bits para ARM. Outras arquiteturas pedem builds, dependências e dispositivos próprios
  de validação. O comportamento em computador é testado no Keep do Windows com o mesmo front-end.
- Sem permissão para notificar ou com a execução de fundo suspensa pelo sistema, não há aviso confiável em tempo
  real. A próxima abertura lê o estado atual. Não há serviço de push nem leitura de segredos pela notificação.
