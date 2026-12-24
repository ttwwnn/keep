# As abas de volta depois de reiniciar o computador

O keepd guarda os shells de todas as abas; quando o computador reinicia, ele
morre com eles. O Keep traz as abas de volta sozinho (crate `keep-restauro`,
`keep restauro …`):

- os mesmos workspaces, cada aba na pasta em que estava;
- o painel ao lado da aba de que ele era painel, do mesmo lado;
- o nome que a pessoa deu à aba no app;
- na aba que tinha o Claude Code ou o Codex, a mesma conversa, retomada direto
  (sem cartão a aceitar), com as opções com que o programa rodava (`--model`,
  `--effort`…; o `--model` com versão, na versão que a conversa usava, trocada
  no `/model`), a conta da aba e, num workspace com a IA presa a uma pasta, a
  mesma restrição.

O programa que rodava num terminal comum (um editor, um servidor) não é
repetido: a aba volta no shell, na pasta dele.

## Como

- **Retrato.** Enquanto o keepd vive, o app grava a cada 30 s o retrato das
  abas (`keep restauro manter`): workspace, aba, pasta, painel, tamanho, nome e,
  na aba com IA, a conversa, a conta e as opções. Fica em
  `<pasta de estado do app>/restauro/retrato.json` (no macOS,
  `~/Library/Application Support/Keep/restauro`).
- **Keepd novo.** O retrato do keepd anterior vai para `anterior.json` — salvo
  se a restauração dele não acabou: aí o `anterior.json` que ela usava fica, e
  um segundo reinício no meio não troca as abas que faltavam pelo pouco que já
  tinha voltado. Uma lista vazia não apaga um retrato com abas do mesmo keepd.
- **Restauração**, em duas fases:
  1. `keep restauro restaurar --fase=abas` — o app espera por ela ao abrir com
     um keepd vazio, antes de pôr qualquer coisa na tela (e então não cria o
     workspace padrão): recria as abas, a aba-mãe antes dos painéis dela, e
     devolve os nomes ao `names.json`.
  2. `keep restauro manter` — em segundo plano: retoma as conversas, uma de
     cada vez (cada uma espera a anterior subir, até 25 s, para várias não
     brigarem por memória), responde por ela a pergunta "confiar nesta
     pasta?" e grava o retrato novo.
- **Uma vez por keepd.** O que foi feito vai para `restaurado.json` antes de
  cada passo: uma rodada que caiu no meio continua de onde parou, nada é criado
  duas vezes, e a aba que voltou e a pessoa fechou não volta de novo. A
  conversa que já roda numa aba do keepd novo não ganha outra aba.

## Com a tela bloqueada ou a tampa fechada

O app do Mac segura, enquanto roda, uma atividade `.userInitiated`
(`AppDelegate.awake`): o macOS não põe o Mac para dormir por ociosidade nem
faz o App Nap esticar as rodadas de 15 s (fila, retomada, hibernação) com a
tela bloqueada. A tela ainda apaga. A tampa fechada sem monitor externo põe o
Mac para dormir de qualquer jeito; só o `sudo pmset -a disablesleep 1` (uma
vez, vale para a máquina inteira, desfaz-se com `0`) o mantém acordado.

## Comandos

    keep restauro retrato [--print]          grava o retrato (--print: só mostra, em JSON)
    keep restauro restaurar [--fase=abas] [--seco]
    keep restauro manter                     restaura o que faltar e grava o retrato
    keep restauro importar --de PASTA [--disponivel ID]… [--seco]
    keep restauro importado --pid N --inicio MS [--keepd-atual PID:MS]

`KEEP_RESTAURO_ESTADO` troca a pasta (o app passa a da pasta de estado dele:
um app de testes, com daemon próprio, nunca lê o retrato da pessoa).

## As abas de outro computador (`importar`)

Quem leva o Keep para um computador novo traz a pasta do Keep de lá: `origem.json` (`{"home", "keepd"}`) e
`restauro/retrato.json`. `importar --de <pasta>` grava esse retrato como o `anterior.json` daqui, e o
`restaurado.json` do keepd daqui volta a "não feito": o Keep aberto recria as abas em até 30 s (`manter`); sem
Keep aberto, na primeira abertura. O que já estava aqui fica.

- As pastas trocam o HOME de lá pelo daqui; a que não existe aqui abre no HOME.
- A conversa do Claude volta se o transcrito dela está aqui ou vai estar (`--disponivel <id>`, para o que vem
  junto e ainda vai ser copiado); a que já roda aqui não ganha outra aba; a do Codex e a sem transcrito voltam
  como shell.
- O keepd do retrato nunca é o daqui (o nascimento muda) e o retrato fica mais velho que o daqui: um reinício
  antes da restauração volta às abas deste computador.
- Com a restauração do keepd daqui no meio, nada se grava (`"motivo": "restaurando"`). O `anterior.json` e o
  `restaurado.json` de antes ficam ao lado, com `.antes-de-importar-<ms>`.
- `--seco`: só diz o que faria. A resposta traz `keepdSintetico`, que `importado --pid --inicio` acompanha:
  `pendente`, `restaurando`, `feito` (com `criadas` e `conversas`), `keepd-mudou` (reiniciou antes; com
  `--keepd-atual`, o keepd daqui na hora de importar) ou `perdido` (outro `anterior.json` tomou o lugar).

Teste: `cargo test -p keep-restauro importar` (casa falsa).

## No Windows

O app do Windows roda os mesmos comandos, nos mesmos relógios do Mac, e não recria aba nenhuma por conta
própria (antes ele guardava um retrato no `state.json` e abria as abas em JavaScript, sem as conversas):

- ao abrir, e quando o keepd volta depois de uma ausência (a janela espera até 1 min por um keepd lento,
  em vez de tomar a lista vazia por verdade), um keepd sem abas é perguntado, uma vez por keepd, por
  `restaurar --fase=abas`, antes de a janela mostrar o vazio ou podar a ordem da barra lateral e os nomes;
  o aviso "Restaurado após reinício" fica;
- logo ao abrir e a cada 30 s, `manter` (as conversas, uma de cada vez, e o retrato novo), e a cada 15 s
  `continuar`; cada um roda sozinho, um de cada vez, enquanto o keepd responde;
- o estado é `%APPDATA%\Keep\restauro` (ou `restauro` dentro de `KEEP_STATE_DIR`, num app de testes): o
  app passa `KEEP_STATE_DIR` e `KEEP_RESTAURO_ESTADO` a cada chamada, e o keep que roda dentro de uma aba
  chega ao mesmo lugar sem variável nenhuma;
- o que o app guarda por número de aba (a ordem em que as abas estão na barra e na faixa, a última de cada
  workspace, a que está à frente) é de um keepd só: o `restaurar --fase=abas` diz as `criadas` (o número
  que cada aba refeita tinha no keepd do retrato e o que tem agora) e o app leva esses três para os números
  novos, em vez de zerá-los; o que era de uma aba que não voltou vai com ela. Os workspaces guardados
  (`hidden`) valem por nome e seguem guardados: a poda dos que não rodam só acontece depois do restauro. O
  workspace padrão com o nome da pessoa só nasce se nada voltou;
- a identidade do keepd, para o app saber que o daemon é outro, é `<pid>-<início em ms>` com o início que
  ele mesmo diz (`List3`), e os nomes que a pessoa deu às abas valem para um keepd só, porque os números
  das abas recomeçam em 1: ao mudar o keepd o app esquece os nomes do anterior, e os das abas que voltam
  chegam de volta pelo `names.json`;
- os nomes: o `names.json` é o do Mac (`{"daemonStart": <segundos>, "tabs": {"<workspace>␟<aba>": nome},
  "workspaces": {…}}`), na pasta do Keep (`%APPDATA%\Keep`, ou `KEEP_STATE_DIR`). O app grava nele os nomes que a pessoa dá e adota os que o
  núcleo põe (as abas que o restauro refez, `keep nova --nome`), a cada 2 s; no Windows, onde o pipe não
  tem nascimento, o `daemonStart` é o início que o próprio keepd diz. A troca do nome pelo núcleo e a do
  app passam pela mesma trava, `.state.lock` (`LockFileEx` no Windows, `flock` no Mac);
- a trava entre processos do crate (`.restaurar.lock`, `.retrato.lock`, `.continuar.lock`) usa o
  bloqueio de arquivo da biblioteca padrão nos dois sistemas; no Windows ela não travava nada;
- o "pessoa longe do teclado" do `continuar` é o `GetLastInputInfo` (o `ioreg` do Mac), e sem leitura vale 0
  (a pessoa está por perto);
- depois da restauração a varredura de worktrees órfãs respeita o `restaurado.json` (a conversa devida
  não é órfã) porque o app e o núcleo olham a mesma pasta.

O que ainda depende do Windows de verdade: o `GetLastInputInfo`, o `LockFileEx` e a subida das conversas no
PowerShell compilam (`cargo check --target x86_64-pc-windows-msvc`) mas só rodam no CI; o que foi visto
rodando é o mesmo fluxo no app com um keepd de teste no Mac (keepd morto: as abas e o nome voltam com o
aviso; app aberto sobre um keepd morto: o mesmo).

## Testes

- `cargo test -p keep-restauro` — as regras (ordem da árvore, escolha da
  origem, giro do retrato) e, com dois daemons do próprio teste e a IA falsa
  do keep-ia (`cargo build -p keep-ia --examples`), o reinício inteiro.
- `tools/restauro-test.sh [--sabotage]` — o app de verdade (KeepDev) abrindo
  num keepd novo: as abas voltam antes do workspace padrão, e o retrato gira.

# Conversa nova numa aba, e os links `claude-cli://`

`keep nova` abre uma conversa numa aba nova (no lugar do
`claude-nova-aba` do kit-mac): é o caminho para uma sessão abrir outra, e o
Terminal do macOS só a pessoa abre. A aba nasce do keepd, com o ambiente limpo
dele, na pasta pedida. Pedidos e passagens seguem a [reserva de ritmo](ia.md#reserva-de-ritmo-do-claude).
Se nenhuma conta estiver apta, não abre uma aba. Os argumentos específicos e os links continuam na função
`claude` do shell. Na pasta dada, a pergunta de confiança do Claude é respondida sim já na abertura (decisão
de 10/12/2026), salvo numa pasta baixada ou temporária (docs/ia.md, `pode-confiar`).

    keep nova --workspace W --pasta P --passagem ARQUIVO     lê o arquivo inteiro e segue
    keep nova --workspace W --pasta P --pedido "texto"       o texto vai para ~/.claude/handoffs/abas/
    keep nova [--workspace W] --pasta P --argumentos -- ARG…  claude ARG… (sem workspace: o da última aba usada)
        [--nome "rótulo"] [--sem-enter] [--para=CONTA]
    keep nova --listar

`keep links instalar | conferir` monta `~/Applications/Ghostty.app`, por onde o
Claude Code abre os links `claude-cli://` (ele escolhe o terminal pelo
`TERM_PROGRAM`, e o Keep diz `ghostty`): o executável é uma cópia do `keep`, que,
chamado com o nome "Ghostty", abre o link com `keep nova --argumentos` (com o Keep
fechado, abre o Keep e tenta de novo; log em `~/Library/Logs/desvio-deep-link.log`).
O app o monta, ou o põe em dia, a cada abertura (só o app de produção; um app de
testes nunca); com o Ghostty de verdade em `/Applications`, não. Substitui o
desvio que o kit-mac montava (lançador em C + script).

Testes: `cargo test -p keep-restauro` (o `tests/nova.rs` abre conversas de
verdade num daemon do próprio teste, com a IA falsa como `claude`).

## No Windows

`keep nova` é o mesmo comando (`keep.exe`) e já mostra a aba no app:

- a aba abre no keepd, na pasta pedida — sem o prefixo `\\?\` que o `canonicalize` do Windows poria na
  pasta e no arquivo do texto digitado —, e a linha é escrita na sintaxe do PowerShell da aba;
- `--nome` vale: o nome vai para o `names.json` (acima) e o app o adota em até 2 s;
- o `keep` está no fim do PATH de toda aba que o keepd abre (e em `KEEP_IA_BIN`): uma sessão do Claude
  numa aba chama `keep nova` sem caminho. Fora de uma aba o `keep` não está no PATH: o instalador não
  mexe nele (editar o PATH do usuário num instalador NSIS é o tipo de coisa que não se prova daqui);
- os links `claude-cli://` abrem em aba do Keep no Windows **se a pessoa ligar** (Configurações, "Links do Claude
  Code", ou `keep links instalar`). Desligados, o Claude Code segue como sempre (abaixo).

## Os links `claude-cli://` no Windows

O que o Claude Code 2.1.296 faz lá (lido no executável, que traz o JavaScript em texto):

- registra o protocolo em `HKCU\Software\Classes\claude-cli` (`reg add`: `(Padrão)` = `URL:claude-cli`, `URL Protocol`
  vazio, `shell\open\command` = `"<claude.exe>" --handle-uri "%1"`) e, **em toda sessão**, lê o comando com `reg query`
  e o refaz se não contiver o caminho do `claude.exe` dele — a não ser que o `settings.json` tenha
  `"disableDeepLinkRegistration": "disable"`;
- o `claude --handle-uri <link>` só aceita exatamente esses dois argumentos ("extra arguments indicate argument
  injection via the URL"). Ele lê o link (`claude-cli://open?q=<texto>&cwd=<pasta>&repo=<dono/nome>`; também
  `install-plugin?plugin=…&marketplace=…`), acha a pasta (`cwd`, ou o clone local de `repo`) e abre o terminal que
  achar: o `wt.exe` do PATH (`wt.exe -d <pasta> -- <claude.exe> <args>`, com `;` escapado), senão `pwsh.exe`, senão
  `powershell.exe` (`-NoExit -Command & '<claude.exe>' …`), senão `cmd.exe /d /v:off /s /k`. Não olha `TERM_PROGRAM`
  nem `deepLinkTerminal` no Windows, de modo que não há como fazê-lo escolher o Keep pelo ambiente, como se faz no Mac
  com o `Ghostty.app`;
- o que ele passa ao `claude` no terminal: `--deep-link-origin`, `--deep-link-repo=<repo>`,
  `--deep-link-last-fetch=<ms>`, `--deep-link-cwd-b64=<base64 de URL da pasta>` e `--prefill-b64=<base64 de URL do
  texto>`. O texto só é **pré-preenchido** na caixa de entrada, nunca enviado, e vai em base64 justamente para nenhum
  shell o interpretar;
- as regras dele para o link (`u1o` e `cFr` no executável): `cwd` absoluta, sem UNC, sem `..`, sem controle nem
  caractere invisível, até 4096 caracteres; `q` até 5000 caracteres, sem controle além de quebra de linha e tabulação;
  `repo` no formato `dono/nome`.

O desvio escolhido é o menos invasivo que existe: o Keep se registra **no lugar do Claude Code** e abre a aba ele
mesmo.

- **Ligar** (`keep links instalar [--app Keep.exe]`; o item das Configurações chama o mesmo comando) faz duas coisas,
  as duas em HKCU (nunca HKLM, sem administrador) e as duas desfeitas por `keep links remover`:
  1. `HKCU\Software\Classes\claude-cli` passa a abrir `"<Keep.exe>" --open-uri "%1"`;
  2. o `settings.json` do Claude Code (`CLAUDE_CONFIG_DIR` ou `~/.claude`) ganha `"disableDeepLinkRegistration":
     "disable"`, editado no texto, sem mexer em mais nada (`membro_json.rs`), para o Claude Code não refazer o
     registro na próxima sessão.
  O que havia antes de cada um vai para `links-windows.json` (na pasta de estado do Keep, `%APPDATA%\Keep\ia`) **antes**
  de qualquer gravação. **Desligar** devolve exatamente isso, mas só o que ainda é do Keep: se o Claude Code ou outro
  programa reescreveu o comando, ou a pessoa mudou a chave do `settings.json`, aquilo já não é do Keep e fica como
  está. Quem já tinha `disable` no `settings.json` o mantém ao desligar. O instalador **não registra nada**; o
  desinstalador roda `keep links remover`, para nenhum link apontar para um programa que não existe mais. Uma
  atualização do app (o instalador por cima) não desfaz o registro, porque o caminho do `Keep.exe` não muda.
  `keep links conferir [--json]` diz o que está e o que falta (o Claude Code pode desfazer o primeiro item se o
  segundo faltar; o item das Configurações avisa e o ligar de novo refaz).
- **Abrir** (`Keep.exe --open-uri "<link>"`): o app (o que o link iniciou, ou o que já estava aberto, pelo
  single-instance) só repassa o link inteiro, como um único argumento e sem shell, a `keep links abrir --esperar 90
  <link>`, que o confere (`deeplink.rs`: esquema, ação, parâmetros, os limites acima, mais estritos no `cwd`: só
  unidade `C:\`, sem rede nem caracteres que o Windows não aceita num nome, e a pasta tem de existir, ser pasta e não
  passar por um caminho de rede) e abre a aba com o mesmo código do `keep nova`: workspace da aba usada por último,
  na pasta do link, digitando `claude --deep-link-origin [--deep-link-repo=…] [--deep-link-cwd-b64=…]
  [--prefill-b64=…]` (a função `claude` do PowerShell da aba vale). Um lançamento com qualquer outro formato
  (argumento a mais, outro esquema) é ignorado no app e recusado no núcleo. O app avisa numa caixa se não deu.
  Com o Keep ainda subindo (o link foi o que o abriu), o núcleo espera o daemon por até 90 s.
- **Política (igual à do Mac)**: sem pergunta de confirmação, porque o efeito de um link é uma aba com um texto
  pré-preenchido que a pessoa lê e manda ou apaga (e que o Claude Code marca com `--deep-link-origin`); a pasta vai
  direto ao keepd, nunca a um shell; link sem `cwd`, ou com uma pasta que não existe, abre na pasta pessoal (como o
  `Ghostty.app`), sem avisar o Claude de pasta nenhuma. Um `repo` sem `cwd` não é procurado em disco (o Claude Code
  guarda os clones que conhece; o Keep não tem esse índice): vai ao `claude` em `--deep-link-repo` e a aba abre na
  pasta pessoal. A ação `install-plugin` é recusada (instalar plugin não é papel do Keep).
- Log: `%APPDATA%\Keep\ia\links.log` (sem o texto do pedido).
- Efeito a saber: enquanto o item estiver ligado o Claude Code não refaz o registro do protocolo, e os links do
  claude.ai deixam de abrir o Windows Terminal; quem prefere o Windows Terminal desliga o item.

Testes: `cargo test -p keep-restauro` (o `deeplink.rs`, com links maliciosos; o `protocolo.rs`, sobre um registro na
memória; o `membro_json.rs`; e `tests/deeplink.rs`, o link de verdade num daemon do próprio teste, com o texto cheio
de metacaracteres de shell chegando só em base64). O registro de verdade (`windows-sys`) compila para o alvo
`x86_64-pc-windows-msvc` e é exercido pelo roteiro `apps/windows/e2e/run.ps1` no CI do Windows (ligar, lançar o link
como o registro lança, recusar os maliciosos, desligar, ligar, atualizar por cima e desinstalar).

# A conversa que parou numa queda continua sozinha

Quando o login cai, a rede some ou o limite de uso estoura no meio de um
trabalho, o Claude Code grava uma fala de erro e a conversa PARA ali, mesmo
depois de a causa passar. O app roda `keep continuar` a cada 15 s: a conversa
cuja última fala é esse erro recebe "continue: …; siga exatamente de onde
parou." quando a causa volta. No limite, se a troca de conta parou o trabalho
em segundo plano da conversa na última hora (`trocar::fundo_parado`), o
"continue" diz o que parou, para ela não esperar por ele; a conversa que não
parou no limite (a troca a tirou de uma conta esgotada ou desligada) recebe
só esse aviso, uma vez, parada e com a caixa vazia (pedido de 10/12/2026: o
shell e as tarefas agendadas só da sessão pararam, para ela refazer). A mesma rodada
responde sim à pergunta de confiança na pasta da aba que ficou nela sem
ninguém para responder, onde o núcleo abona a pasta (docs/ia.md, `pode-confiar`),
e responde a pergunta de como retomar uma conversa grande, que o Claude Code de
dezembro de 2026 faz ao retomar ("This session is 2h 19m old and 360.2k tokens":
"Resume from summary (instant, recommended)" / "Resume full session as-is" /
"Don't ask again"; uma aba ficou nela depois de mudar de conta em 10/12/2026),
e a versão de 12/12/2026 ("Resume this conversation? This conversation has been
inactive for 9h 45m and is 293.6k tokens long. Resuming it will use about 5% of
your 5-hour usage limit.": "1. Resume" / "2. Start a new conversation", "esc to
resume"; outra aba ficou nela depois de mudar de conta): só com o ponteiro na
primeira opção, onde ela abre, e a tela igual depois de uma olhada
(`confiar::responder_retomadas`); quem mexeu no ponteiro decide. As duas são
reconhecidas pelo que as define, não por uma frase (`confiar::retomada`): o
rodapé "enter to confirm" no pé da tela, um ponteiro só e as opções numeradas,
com uma "Resume…" e a do resumo ou a que recomeça, também na aba estreita, com
as frases, as opções e o rodapé quebrados. A troca de conta que devolve um
rascunho à caixa responde a mesma pergunta na hora, e o vigia de quem sobe o
Claude (`keep ia confiar`: a troca, a restauração, o acordar) a responde quando
ela vem ao subir, também depois da confiança na pasta.

Retomar pelo resumo: a decisão de 10/12/2026 («retomar pelo resumo perde
detalhes»), em `confiar::retomar_inteira`:

- Inteira ("Resume full session as-is": a seta para baixo, o ponteiro conferido
  e o Enter) quando a conversa cabe com folga na janela de contexto do modelo,
  até 80% dela, e a conta da aba tem cota para relê-la. Os tokens vêm da
  pergunta; a janela, da última statusLine da aba (`context_window_size`, a do
  Claude que levava a conversa, se é dela, pelo `session_id`; a de outra
  conversa que rodou antes no shell não vale; sem ela, 200 mil); a cota, da
  medição da conta em que a aba roda (folga, `uso::Folga::Tem`, e fora da
  reserva do ritmo).
- Pelo resumo em todo o resto: a conversa que passa de 80% da janela seria
  compactada logo pelo próprio Claude (um resumo do mesmo jeito, e sem espaço
  para o trabalho que vem); a conta sem cota, no fim da janela ou na reserva,
  gastaria nela a releitura inteira sem o cache (o cache é de cada conta, e a
  troca sempre o perde); sem saber os tokens, vale a recomendação do Claude.
- Por quê: o resumo é mais barato, mas perde detalhes de que o trabalho em curso
  depende; a releitura sem o cache custa uma vez, e as falas seguintes voltam a
  usar o cache. Com cota e espaço na janela, o detalhe vale mais.
- Nunca o "Don't ask again", que deixaria todas as retomadas sem a pergunta.
- Na versão de 12/12/2026 não há resumo: o "Resume" (o Enter) quando a conta da
  aba tem cota para reler a conversa, com o que a pergunta diz que isso gasta
  ("about 5% of your 5-hour usage limit", que tem de caber antes do fim da
  janela, `uso::Linha::cabe`). A conta sabida sem essa cota (cheia, na reserva,
  ou sem espaço para o gasto dito) deixa a pergunta esperar, sem tecla: a
  rodada seguinte responde quando a conta tiver folga, ou depois que a troca a
  quente levar a aba para uma que tenha. Sem medição recente, o "Resume", para a
  aba não ficar parada. Nunca o "Start a new conversation", que perde a conversa.
- Uma retomada por vez em todo o Mac (`keep_ia::vez`, pedido de 12/12/2026: dez
  conversas grandes retomadas juntas esvaziaram a janela de 5 h de uma conta Pro
  em dez minutos). O "Resume", o "continue" do `keep continuar` e o aviso do
  trabalho em segundo plano parado tomam a vez: a próxima espera 2 min, e só vem
  se o custo dela couber na janela de 5 h da conta, somadas as retomadas que a
  medição ainda não viu. O custo é o que a pergunta disse (que ensina o da conta,
  em pontos por mil tokens) ou o tamanho da conversa (a última resposta no
  transcrito) vezes esse preço. A fila de retorno não acorda outra conversa
  enquanto a vez está tomada: as demais ficam hibernadas.
- A parada no limite de um turno que só o aviso de uma tarefa em segundo plano
  abriu (`origin.kind` "task-notification") não recebe "continue": não há pedido
  pendente.

- Quem diz que parou é o transcrito (última fala da conversa principal, depois
  da abertura do processo); a sessão estacionada em segundo plano conta pela
  sessão `bg`.
- A porta de cada causa: login, a credencial da aba com acesso válido (aba
  presa a uma conta fica de fora: o login dela volta pelo menu); rede, a API
  responde; limite, a conta da aba tem folga e o Claude já pede por ela: depois
  de uma troca a quente, o cache de login dele (32 s desde a gravação do
  armazém da aba). Antes disso o "continue" sairia pela conta anterior, voltaria
  no limite e gastaria uma das tentativas, com 2 min até a próxima (29/10/2026).
  A parada da própria conta em que a aba está espera, antes, o recomeço que o
  serviço disse da janela recusada: a medição pode ter até 5 min e ainda dizer
  folga. Sem armazém de aba (o login global, que muda de conta por fora), só
  quando esse recomeço é o medido da conta de agora.
- O limite é a recusa de uma janela da conta como o serviço a gravou junto da
  fala de erro (`quotaLimits`, docs/ia.md "Seguir a ordem"), ou, nas versões
  que não a gravam, a frase "You've hit your … limit".
- A tela só confirma que é seguro: caixa vazia (ou já com a mensagem, faltando
  o Enter), nada rodando, nenhuma tarefa do rodapé selecionada, o erro à vista.
  Trabalhando, quem diz é a sessão do Claude (`status: "busy"`): o 2.1.312+ não
  escreve mais "esc to interrupt", e um Claude que pensava havia 14 min, com a
  parada ainda como última fala principal, recebia o "continue" na caixa, sem
  Enter, dobrado na rodada seguinte (uma aba em 06/11/2026).
  Vista desviada (modo transcrito, painel de agentes, diálogo do limite,
  conversa rolada) volta à conversa só com a pessoa longe do teclado há 2 min.
- No máximo 3 vezes seguidas sem a conversa andar, 2 min entre elas; a mensagem
  tem de chegar ao transcrito para contar.
- Estado e registro em `continuar.json` e `continuar.log`, na pasta do restauro.

```
keep continuar             varre e destrava (o app)
keep continuar --seco      diz o que faria
keep continuar --status    o que vê em cada conversa e as três portas
```

Teste: `cargo build -p keep-restauro --examples && cargo test -p keep-restauro
--test continuar` (daemon do teste, Claude parado de mentira em quatro abas).
Era o `cc-continuar` do kit-mac até 13/10/2026.

Sessão `busy` com o turno parado: o Claude Code deixa a sessão `busy` enquanto um workflow ou um shell roda em
segundo plano, mesmo com o turno já parado no erro. Aí quem decide é a tela (`turno_parado_na_tela`): caixa à vista,
sem "esc to interrupt" e sem a linha do spinner ("✶ Imagining… (36m 2s") logo acima da caixa é turno parado, e o
"continue" vai. O mesmo critério vale para o aviso de erro à aba geral e para o `keep geral mandar`.

# A conversa parada há 12 h sai da memória, e a aba fica

Cada Claude Code aberto pesa de 200 a 600 MB, e as abas esquecidas há um dia
somam gigabytes num Mac de 8 GB. Desde 21/10/2026 é o padrão do Keep: a
conversa parada há mais de 12 h é fechada, a aba segue no Keep com o shell, e
a conversa volta quando a aba é mostrada. Com a memória apertada, a parada há
10 min também (abaixo, "A memória do computador").

- **Adormecer** (`keep restauro adormecer`, o app 20 s depois de abrir e a cada
  minuto): sai do Claude a aba que está fora de vista em todas as
  janelas (o app passa as que mostra em `--vista W/N`) e não foi mostrada nos
  últimos 5 min (`vistas.json`: a ponte do celular marca nele, a cada 2 min, a
  aba que está na tela dele), livre (caixa vazia,
  nada rodando, nenhuma pergunta na tela, nada em segundo plano), que não é a
  aba geral, e cuja
  última fala (da pessoa ou do Claude) no transcrito tem mais de 12 h. O
  tráfego da aba e a data do arquivo não servem: o app redesenha a aba e o
  Remote Control grava no transcrito sem conversa nenhuma.
- **Sair**: no macOS e no Linux, pelo SIGTERM ao processo do Claude da aba,
  que encerra como o `/exit` (grava a conversa, imprime o `--resume`, mantém a
  worktree) sem nada digitado na caixa e sem pergunta; o SIGKILL só se ele não
  sair em 20 s, com o transcrito parado. No Windows, pelo `/exit` digitado, que
  sai da caixa se não pegar. Detalhes e medições em `docs/ia.md`, "Sair do
  Claude".
- **Nada em segundo plano**: a saída para o que roda nele, então a conversa não
  adormece com o que o rodapé conta ("2 shells"), com comando que o Claude
  deixou rodando (filhos dele pelo `shell-snapshots`) ou com tarefa agendada só
  da sessão (`CronCreate`, o `/loop`), que nem a sessão nem o rodapé mostram e
  sai do transcrito (`em segundo plano: 1 tarefa agendada`).
- **Antes de sair**, a conversa, a conta e as opções vão para
  `adormecidas.json` (por keepd, na pasta do restauro). Se a saída falha, a
  aba sai da lista e segue como estava.
- **Rascunho de feedback na fila** (`<config>/feedback/drafts/<id>.json` da
  conversa, `queued`, de até 30 dias): a conversa não adormece (`a conversa
  tem rascunho de feedback na fila`). No `/exit` o Claude Code (2.1.330)
  pergunta por ele, e só sai enviando (Enter) ou descartando (Esc) o
  rascunho; o SIGTERM não pergunta, e o rascunho fica na fila, mas enviar ou
  descartar segue sendo da pessoa. No `/exit` do Windows, se a pergunta
  aparece mesmo assim, ele para ao vê-la, sem responder.
- **O nome**: sem o Claude a aba perderia o título da conversa. A que não tem
  nome dado pela pessoa recebe o título como nome (`names.json`), e o nome sai
  quando ela acorda, se ninguém o trocou. O nome que a pessoa deu nunca muda.
- **Acordar** (`keep restauro acordar --workspace W --aba N`, o app ao mostrar
  a aba): a conversa volta na mesma aba, como a restauração a retoma (os
  parâmetros, a conta, a pasta presa). Não volta se a conversa já roda em
  outro lugar ou se a aba roda outra coisa: a pessoa tomou a aba. Uma aba
  posta na tela durante a rodada é acordada no fim dela.
  No celular, quem acorda é a ponte da aba no Mac (`keep ponte --cede`), quando a aba aparece na tela dele: aberta, ou
  de volta depois de a tela apagar (16/12/2026: só o botão da folha da IA acordava, e a aba aberta ficava no prompt).
  Enquanto a conversa não volta, a aba segue em `adormecidas.json`: fora dela, passaria por um shell parado, e a
  limpeza das abas a fecharia no meio do acordar (também em 16/12/2026).
  A acordada não volta a dormir antes da mensagem que a acordou (a aba geral acorda uma aba para mandar um pedido;
  sem isto, a rodada das 12 h a hibernava de novo antes de o pedido entrar): sem fala nenhuma depois do
  acordar, a rodada a deixa (`acordada há N min, à espera da mensagem que a acordou`) por até 30 min; e a parada dela
  conta do acordar, não da última fala de dias atrás (`acordadas.json`, por keepd). O zzz da pessoa vale sempre.
  A retomada automática do Claude segue a [reserva de ritmo](ia.md#reserva-de-ritmo-do-claude), inclusive depois de
  um reinício. Sem Claude com folga, o GPT ligado e com folga pode retomar pelo contexto local; sem ele, a reserva
  cede e vale a primeira conta ligada do Claude disponível. A conta escolhida à mão enquanto a
  aba espera, ou a em que ela estava presa, vale ao acordar se estiver ligada; no limite, a conversa espera ele voltar
  (`AGUARDA_CONTA`), sem ir sozinha para outra (pedido de 13/12/2026: a escolha manual é soberana). Desligada, ou sem
  escolha, a conversa volta sozinha pela ordem (pedido de 10/12/2026: enquanto houver cota numa conta ligada, nada
  fica parado). Sem nenhuma conta ligada com cota, a conversa
  continua guardada, marcada em `adormecidas.json` (`espera_conta`), e a fila de memória (abaixo, "A memória do
  computador") a recolhe e a acorda quando houver; a restaurada depois de um reinício, também.
- **Reinício**: o retrato leva a aba adormecida com a conversa (`adormecida`)
  e a restauração a recria adormecida, sem subir a conversa; ela acorda do
  mesmo jeito. A varredura de worktrees não a toma por órfã (o shell da aba
  segue com a conversa no histórico).
- **Agora** (`keep restauro adormecer --agora W [--aba N]`, o zzz ao lado do
  × da aba na barra lateral, que aparece sob o ponteiro): o mesmo para a aba
  N, sem esperar as 12 h, esteja ela à vista ou não. O que impede (trabalho,
  pergunta, caixa digitada) continua valendo, e a recusa vem em palavras
  (`trabalhando num turno`, `rodando um comando`, `esperando uma resposta sua`,
  `com uma pergunta aberta`), que o app mostra; aba sem Claude diz `o Keep não
  achou o Claude nesta aba`. Sem `--aba`, as abas livres de W, poupando as
  `--vista`. Com `--volta` (pedido de 11/12/2026), a hibernada entra na fila de memória e volta sozinha quando couber,
  como a que a memória hibernou: é o que a aba geral usa para abrir lugar (ela hibernava sem fila, e as abas não
  voltavam nem com memória sobrando). Sem `--volta`, ela só volta quando alguém a mostrar ou mandar algo.
- **Quais estão adormecidas**: o app do Mac lê `adormecidas.json` e o do Windows
  pergunta (`keep restauro adormecidas`, a cada 5 s); ambos riscam o título da
  aba, na barra lateral e na faixa de abas. Vale só para o keepd em uso.
- **Só o Claude**: o Codex fica de pé. A conversa que nunca falou (sem transcrito, como a aba geral recém-aberta)
  também fica: não haveria o que retomar.
- **O workspace espera a pessoa** (pedido de 16/12/2026): a aba geral é o workspace, e só hiberna quando a pessoa manda,
  pelo zzz; nem as 12 h nem a memória a tiram, mesmo sem outra aba viva (`geral: só hiberna quando você manda`).
  Hibernada sozinha, a pergunta que ela fez (`keep estado --nivel bloqueado`, que acaba com o Claude) sumia do celular
  antes da resposta. As outras abas hibernam sozinhas, também a que declarou que espera a pessoa, menos as que atendem o
  dia todo (`abas_fora`, abaixo; `atende o dia todo: só hiberna quando você manda`).
- **A aba geral não sai sozinha do Claude** (pedido de 06/12/2026): ao acordar e na restauração, ela volta numa conta
  do Claude ligada que ainda tenha cota, qualquer que seja o resto: acima do teto da semanal, sem a reserva de ritmo
  ou no último 1%. Sem medição, a conta não conta como esgotada. O Codex só a recebe com todas as contas do Claude
  ligadas no fim da cota; a troca pelo menu da aba continua valendo.

```
keep restauro adormecer [--seco] [--agora W [--aba N]] [--vista W/N]…
keep restauro adormecidas
keep restauro acordar --workspace W --aba N
```

`KEEP_ADORMECER_PARADA_S` troca as 12 h, e `KEEP_ADORMECER_APERTO_S` os 10 min da memória apertada (os testes).

# A memória do computador

Pedido de 25/11/2026: cada conversa do Claude viva pesa centenas de MB, e as abas que a aba geral abre, somadas às
da pessoa, podem levar o swap ao limite, os comandos a levar segundos e o sistema a derrubar serviços. O Keep mede a
memória e não a deixa estourar (`keep_restauro::memoria`):

- **A leitura**: no macOS, o nível de pressão do kernel (`kern.memorystatus_vm_pressure_level`: 1 normal, 2 alerta,
  4 crítica), a memória disponível (livre, inativa, purgeável e especulativa, de `host_statistics64`, a mesma fonte do
  medidor "Memória RAM" do app) e o swap (`vm.swapusage`, só mostrado); no Windows, `GlobalMemoryStatusEx` (a física
  disponível).
- **Apertada**: pressão crítica, ou menos de 1,5 GB disponíveis (sobra 1,5 GB, pedidos de 25/11 e de 21/12/2026; a
  pressão em alerta e os 15% da RAM deixaram de segurar em 21/12, quando seguravam a fila com 4,4 GB disponíveis). O swap usado não conta desde 27/11/2026: no macOS ele não volta a baixar
  sozinho, e a fila esperava por ele para sempre; a pressão do kernel já o leva em conta.
- **Lugar para mais uma conversa** (09/12/2026, no lugar do teto fixo de (RAM − 3 GB) / 450 MB, que segurava a fila
  com 12 conversas de 180 MB, 2,8 GB disponíveis e a pressão normal): com a memória folgada, abre se a disponível,
  menos o peso de uma conversa, ficar acima do mínimo. O peso é medido: o RSS médio do Claude e do Codex vivos nas
  abas e metade dele de folga, para os filhos dela e para crescer (450 MB sem nenhuma medida, e fora do macOS).
  `keep restauro memoria` mostra o `peso` e o `cabeMaisUma`.
- **Usada e livre**: o rodapé mostra a RAM em uso (`usado`: memória de apps, fixa e comprimida, a "Memória usada" do
  Monitor de Atividade), e a fila decide pela disponível. As duas não somam o total (os arquivos em cache ativos não
  entram em nenhuma), por isso o `resumo` diz as duas, na unidade do rodapé: "5,1 GB / 8,0 GB em uso, 1,4 GB livres,
  15 conversas vivas" (10/12/2026: o rodapé dizia 5,1 GB em uso e o resumo só 1,4 GB livres, e os números pareciam
  não bater). O rodapé diz a idade da leitura ("lida agora"); no Mac ela é feita a cada 3 s, ao desenhar a barra.
  Debaixo da barra, o rodapé do Mac mostra o que a fila mede (`keep restauro memoria`, a cada 10 s): "1,5 GB livres ·
  pressão em alerta · swap 1,8 de 2,0 GB" e, com pedidos esperando, quantos e o que segura o próximo (`fila` e
  `falta` no JSON): "2 na fila: pressão de memória em alerta" (pedido de 11/12/2026: a barra parecia ter RAM de sobra
  enquanto a fila via pouca).
- **Hibernar pela memória**: apertada, a rodada do adormecer (o app, a cada
  minuto) tira do Claude as paradas há 10 min (turno encerrado, sem pergunta na tela, sem trabalho em segundo plano,
  fora de vista no Mac e no celular), a parada há mais tempo primeiro, uma por vez, medindo de novo entre elas,
  até aliviar; a aba geral, nunca. As guardas de sempre valem (rascunho de feedback, worktree, conversa sem fala, a recém-acordada). A
  resposta traz `memoria` (`aperto`, o que ainda `falta` e o `resumo`), e cada aba diz `adormecida pela memória (…)`.
- **De volta pela fila** (pedido de 27/11/2026): a conversa que saiu pela memória (a rodada ou o `abrir_vaga`) não
  tinha terminado, até onde o Keep sabe. Ela entra na fila, no lugar dela na barra lateral (`… ; volta pela fila de memória)`) e, quando chega
  a vez dela, com a mesma medida dos pedidos novos, acorda na mesma aba (`acordadas-pela-fila.json`), e a aba geral
  fica sabendo. Uma volta só: a que a fila acordou e ninguém falou com ela desde então terminou, e não volta de
  novo. Sai da fila calada a que acordou antes por outro caminho (a pessoa a mostrou, ou dorme de novo pelo zzz) e a
  de um keepd que se foi. As 12 h e o zzz não põem ninguém na fila. A que não voltou por falta de conta com cota
  entra também, e espera sem segurar as outras nem hibernar ninguém.
- **Segurar abas novas** (`keep nova`): sem lugar para mais uma (memória apertada, ou sem disponível para o peso dela),
  as paradas hibernam primeiro (`abrir_vaga`, poupando as abas que o app mostrou nos últimos 5 min, de
  `vistas.json`: a rodada grava as que o app mostra, e o acordar, cada aba mostrada), mas só quando hibernar abre o
  lugar: com a disponível abaixo do mínimo, contado o peso das conversas pedidas. A pressão sozinha não baixa na hora, e a
  fila hibernava uma conversa por minuto sem abrir nada (27/11/2026). Se ainda faltar, o pedido vai
  para a fila (`fila.json`), antes das abas que hibernaram para ele, e `keep nova` responde "na fila: memória cheia
  (U / T em uso, X livres, N conversas vivas)", com o motivo e a posição. O texto do pedido vai já para o arquivo que a aba vai
  ler e a pasta é conferida na hora. Se não houver uma conta apta quando for abrir, o pedido já na fila
  continua guardado sem impedir a abertura de outros pedidos aptos.
- **O workspace novo não espera** (`keep geral iniciar`, pedido de 04/12/2026): a pessoa acabou de criá-lo, e ele
  entra no Claude já, na conta da vez da fila de prioridade. Sem lugar, as paradas hibernam antes, como para uma aba
  nova, e o Claude sobe de qualquer jeito (`fila.log`: "sobe sem esperar a memória").
- **A ordem da fila é a da barra lateral** (pedido de 04/12/2026: quem está acima tem prioridade): o workspace de cima
  primeiro e, dentro dele, a aba de cima (a geral antes, como o app a desenha; o painel conta como a aba dele); a aba
  nova entra no fim do workspace dela; no mesmo lugar, quem chegou antes. O pedido de `keep nova` passa à frente do
  que espera abaixo dele e fica atrás do que espera acima. A ordem vem do app (macOS: `windows.json` e
  `tab-order.json`; Windows: `state.json`, `order` de cada janela e `tabOrder`), relida a cada rodada; a das abas só
  vale para o keepd em que foi guardada, e o que o app não guardou segue a ordem do keepd, depois.
- **A fila anda** a cada 15 s (`keep continuar`, que os dois apps rodam): pela ordem, um pedido por rodada, quando
  couber mais uma, o de cima na barra primeiro (a conversa que acabou de subir ainda não aparece na medição: a seguinte espera a rodada seguinte)
  (hibernando paradas no máximo uma vez por minuto). Enquanto espera memória, a fila mede de novo a cada 3 s, a
  leitura nova do medidor do rodapé, até perto da rodada seguinte: a memória que uma aba fechada ou uma conversa
  hibernada liberou abre o pedido em segundos (pedido de 10/12/2026). A leitura é sempre a de agora, nunca a do
  rodapé; o que segura é a pressão do kernel em alerta ou crítica, ou a disponível abaixo de 1,5 GB mais o peso de uma
  conversa, e o rodapé mostra a usada: "6,4 GB / 8,0 GB" com a pressão em alerta ainda segura a fila. A aba geral do
  workspace fica sabendo, pelas novidades, de cada
  pedido que abriu ("abriu da fila de memória o pedido das HH:MM («nome»)") e do que saiu sem abrir (o workspace
  fechou, a pasta sumiu). Sem prazo: o pedido barrado espera a memória o tempo que for e abre na primeira rodada em
  que ela baixa o bastante. Pedir de novo só põe o pedido duas vezes na fila: o papel da aba geral diz que "na fila" é
  esperar.
- **Acordar é sempre permitido**: a aba que a pessoa mostra acorda mesmo com a memória cheia; a rodada seguinte
  reequilibra hibernando outra parada.
- **A aba geral automática** (a rodada que abre uma para o workspace) também espera, sem fila: a rodada seguinte tenta.

```
keep restauro memoria    a leitura, as conversas vivas, o peso de uma, o aperto, se cabe mais uma, o que segura a fila e quantos esperam
keep restauro fila       os pedidos de aba nova e as abas hibernadas pela memória que esperam memória
```

`KEEP_MEMORIA_TESTE` (só nos testes) é um arquivo com a leitura (`{"totalMb", "disponivelMb", "swapUsadoMb",
"swapTotalMb", "pressao"}`), ou uma lista delas, lidas uma por vez (a última fica).

Testes: `cargo test -p keep-restauro --lib memoria` (os gatilhos, o peso medido, a leitura do sistema e a de teste) e
`cargo build -p keep-ia --examples && cargo test -p keep-restauro --test memoria` (daemon do teste, IA falsa em quatro
abas: folgada, nada; apertada, a parada há mais tempo primeiro, até aliviar; a geral, nunca; a recém-acordada fica
até a mensagem e dorme depois dela; `keep nova` sem memória vai para a fila, que abre quando há memória e avisa a aba
geral; sem disponível para o peso de mais uma, o mesmo) e `--test fila_acorda` (a hibernada pela memória entra na fila, não acorda
antes de caber, acorda pela ordem, volta uma vez só; as 12 h e o zzz ficam de fora; a pressão sozinha não hiberna
para abrir lugar; o swap não segura a fila).

Testes: `cargo build -p keep-ia --examples && cargo test -p keep-restauro
--test adormecer` (daemon do teste, IA falsa em quatro abas: só a parada,
livre e fora de vista adormece; o retrato a leva; acordar a retoma; o reinício
a mantém adormecida; a presa numa conta desligada acorda na primeira ligada com cota, a presa numa conta no limite espera ele voltar, e a sem nenhuma
volta pela fila quando há; a parada com o menu que engole o Enter sai pelo sinal; com rascunho de feedback na fila
ou tarefa agendada ela fica, sem nada digitado; a worktree da dica curta volta ao acordar) e
`tools/adormecer-test.sh` (o KeepDev de verdade: a aba
fora de vista adormece, a da frente não, mostrar a aba a acorda, e o zzz da
aba, clicado com o mouse, a adormece sem esperar as 12 h e sem entrar nela) e,
no Windows, o passo do zzz do roteiro do app (`apps/windows/src/e2e.ts`).

# Pausar uma aba e um workspace

Pedido de 12/12/2026: um botão em cada aba para parar o que ela faz na hora, como se a IA e a internet dela fossem
desligadas, e retomar depois sem perder nada (`keep_restauro::pausa`, `keep_ia::pausa`).

- **Pausar** (`keep pausar W N`; no Mac, o botão de pausa da linha da aba na barra lateral e o menu dela; no celular,
  o botão da barra de cima da aba): se a IA da aba está num turno (o Claude pela sessão dele, o Codex pela tela), o
  Keep aperta Esc (o pedido em voo cai limpo) e espera até 3 s o prompt; depois para pelo SIGSTOP o shell da aba, o
  dos painéis dela e tudo o que desce deles, os pais antes dos filhos (o shell parado não vê o Claude parar e não toma
  o terminal de volta). Parado, nada gasta nem abre turno: nem o aviso de uma tarefa em segundo plano que termina, nem
  uma tarefa agendada, nem o "continue" do Keep. Uma troca de conta em curso na aba termina antes (até 30 s).
- **O workspace** (`keep pausar W`; o botão de pausa do cabeçalho do workspace, o menu dele, e no celular a folha do
  workspace e o botão da aba geral): todas as abas dele, a aba geral por último. `keep retomar W` solta só o que a
  pausa do workspace parou: a aba pausada uma a uma segue pausada.
- **Retomar** (`keep retomar W N`, o mesmo botão): SIGCONT, os filhos antes dos pais; a aba que hibernou durante a
  pausa acorda; a conversa cujo turno a pausa cortou recebe, quando volta à caixa (até 2 min),
  "continue: a pessoa tinha pausado esta aba no meio do trabalho e acabou de retomá-la; siga exatamente de onde parou.".
- **A aba pede a própria pausa** (o Claude dela roda `keep pausar`): o comando segue num processo solto da aba (sessão
  própria), porque o Esc mataria o comando, e a aba parada nunca o deixaria responder.
- **Intocável**: o `keep continuar`, a troca automática de conta (`keep ia sincronizar`), as respostas automáticas à
  confiança e à retomada, a rodada da aba geral (novidades, "[Keep] Pedem sua ação", fechar sozinha), o `keep geral
  mandar`/`responder`, o acordar ao mostrar a aba e a fila de memória deixam a pausada como está. A memória pode
  hibernar a pausada, que volta só no retomar. A troca de conta pedida pela pessoa e o fechar valem: o Keep solta o que
  estava parado antes do sinal de saída, e a rodada do `keep continuar` (a cada 15 s) para de novo o Claude que a
  troca reabriu, fora de uma troca em curso, e solta o que estava parado na aba que a pessoa fechou.
- **Reinício**: o retrato leva a pausa; a aba volta hibernada e pausada, sem subir a conversa nem "continue", até o
  retomar. A aba sem IA não leva a pausa (o programa dela não volta).
- **Aparência**: no Mac, a aba pausada não tem a cor de turno nem a de espera (nunca o laranja) e não dá aviso; o botão
  dela fica à vista, em verde-azulado; o cabeçalho mostra ▶ quando todas as abas do workspace estão pausadas. O
  `keep ls --json` diz `"pausada": {"por": "aba"|"workspace", "desdeMs"}` e `ia.estado: "pausada"`, e o celular
  pinta o ponto e diz "pausada por você" por ele; o workspace todo pausado diz "pausado". O `keep geral abas` diz
  "pausada pela pessoa".
- **Não para**: o processo que o Claude soltou da aba (`setsid`, `nohup`, um daemon como o emulador do Android) não
  desce do shell dela. O que a pessoa parou com Ctrl+Z antes fica parado no retomar. No Windows a pausa não existe.
- Registro em `pausadas.json` (por keepd, no formato do `adormecidas.json`) e `pausa.log`, na pasta do restauro.

```
keep pausar W [N]     pausa a aba N de W (sem N, o workspace inteiro)
keep retomar W [N]    retoma
```

# A aba geral de cada workspace

Pedido de 24/11/2026: a aba do topo de cada workspace, com o nome dele, conduz as demais. A pessoa fala com ela e
pode também falar direto com qualquer outra; o que ela pede nas outras chega à aba geral, e é a aba geral quem abre
abas novas e fecha as resolvidas. Mora em `keep_restauro::geral` (a rodada e os comandos) e `keep_ia::geral` (os
arquivos e o que o gancho entrega).

- **Qual é**: a rodada anda com o `keep continuar`, que os dois apps já pedem a cada 15 s. A guardada vale pelo número
  no mesmo keepd (um `/clear` troca a conversa e a aba segue geral), e pela conversa depois de um reinício (a
  restauração tem 15 min para trazê-la antes de outra ser aberta). Nesses 15 min ela fica guardada mesmo antes de o
  workspace e as conversas dele voltarem: em 06/12/2026 a rodada de logo depois do reinício a largava, a restauração
  não a reconhecia como geral e o workspace ficava com a geral duplicada. Na primeira vez, a que a pessoa já usava assim é
  adotada: a aba chamada "Geral", com conversa (a de mesmo nome do workspace não: pode ser uma conversa de trabalho
  sobre ele). Sem nenhuma, a rodada abre uma
  (`keep nova`, na pasta de casa) assim que uma conversa do workspace está viva há 5 min (um workspace que um
  roteiro abre e fecha em instantes não ganha uma): o workspace só com conversas
  adormecidas fica sem, porque não há o que coordenar e um Claude parado em cada um pesaria na memória. A aba
  adotada ou aberta recebe o nome do workspace. Fechada, outra é aberta (uma tentativa a cada 10 min).
- **Workspace novo**: criado pela pessoa no app, a primeira aba dele já é a aba geral, com o Claude subindo nela
  (`keep geral iniciar`, que os dois apps chamam ao criar); outras abas só pelo + ou pela IA da aba geral.
- **No app**: `geral.json` (o formato de `adormecidas.json`), lido pelo Mac e perguntado pelo Windows
  (`keep geral`, a cada 5 s). Na barra lateral, o cabeçalho do workspace é a aba geral, na mesma linha: o clique no
  nome entra nela, ele ganha a cápsula de aba escolhida (ou a cor de "espera você") e ela não se repete embaixo.
  Sem símbolo (24/11/2026: os quatro quadrados "parecem Windows", a casa também não agradou).
  No cabeçalho, sempre à mostra e na tinta da pasta e do +, o zzz e o × da aba geral, que valem para o workspace:
  hibernar (`keep restauro adormecer --agora W`, sem aba) e fechar (o fechar o workspace do botão direito) levam a aba
  geral e as de baixo, cada um depois de um aviso que diz isso.
- **O que ela sabe**: a cada rodada, o último pedido da pessoa em cada outra aba de conversa viva e a resposta com
  que ela terminou (parada há 10 min, sem a pessoa voltar a ela) vão a `geral-eventos.jsonl`. O gancho
  `UserPromptSubmit` do Keep (`keep ia conta-da-aba --gancho`, já instalado nos dois sistemas) entrega à aba geral, a
  cada mensagem, o que chegou desde a anterior, e na primeira mensagem da conversa o papel dela, com os comandos.
  Num aviso automático (tarefa em segundo plano, mensagem de outra sessão) vão só as novidades, sem o lembrete.
- **Fechar as resolvidas**: a aba aberta depois da aba geral, ao terminar, vai à aba geral: a rodada digita na caixa
  dela, parada e vazia, com a pessoa há 20 s sem teclado nem mouse, "[Keep] Terminaram e esperam sua conferência: aba N «nome»…" (adormecida, ela é acordada
  antes). A aba geral confere e fecha a que ficou sem pendências; a que só espera terceiro fica ou hiberna. As abas
  que já existiam quando a aba geral chegou só entram nas novidades.
- **Fechar sozinha a que terminou sem pendência** (pedido de 10/12/2026: a pessoa não precisa mais mandar a aba geral
  fechar, que podia estar ocupada, parada ou travada): a aba aberta depois da aba geral que terminou e ficou parada
  3 min vai ao Jev, uma vez por resposta (`keep_ia::jev::decidir`, pela chave que o rodapé já lê, só por provedor sem
  retenção, com o custo no livro do rodapé). Ele lê o começo do pedido, o fim do relatório e o dos três
  anteriores (a resposta a uma simples pergunta não repete as pendências da tarefa de antes) e responde se algo ficou
  pendente (pergunta ou decisão da pessoa, espera de merge, deploy, CI, revisão ou resposta, promessa da aba de voltar,
  falha) e como a tarefa ficou. Só com a certeza dele nas duas (0,5, a da skill) de que nada ficou pendente, a aba
  fecha pelo mesmo fechamento do ⌘W (`CloseLater`: o keepd a segura um minuto, e o ⇧⌘T a traz de volta com o Claude
  vivo; as worktrees vão à Lixeira pela varredura das órfãs). A aba geral recebe a novidade ("fechou sozinha", com o
  relatório e o motivo do Jev), o `geral.log` ganha "fechei a aba N por ter terminado sem pendência (Jev: …)", e ela não
  vai à aba geral como "terminou". Com pendência, com o Jev em dúvida, sem chave ou fora do ar, fica, e o aviso de
  sempre chega aos 10 min. Nunca fecham: a aba geral, a que trabalha, espera a pessoa (pergunta, permissão), tem menu
  ou texto na caixa, tem comando, shell ou tarefa agendada em segundo plano ou rascunho de feedback, é painel ou tem
  painéis, está à mostra (uma janela ou o celular ligados a ela) ou esteve nos últimos 3 min, foi aberta há menos de
  3 min, a que a pessoa trouxe de volta depois de fechada sozinha, e as dos workspaces de fora (em
  `fechar-abas.json`, na pasta de estado da IA: `{"workspaces_fora": ["<nome no Keep ou no app>"]}`, para o workspace
  cuja regra é só fechar quando a pessoa pede) e as abas de fora (`"abas_fora": ["<nome da aba>"]`, no mesmo arquivo,
  desde 22/12/2026), para a que atende o dia todo, como um assistente ligado a mensagens: além de não fechar, ela não
  hiberna sozinha (acordar custava uns 15 s a cada mensagem) nem vai à aba geral como "terminou" a cada resposta; a pergunta e o erro dela vão, e as respostas seguem nas novidades. O shell comum também fecha sozinho (correção de 10/12/2026): sem nada
  rodando há 3 min, ninguém olhando, sem painéis, sem conversa hibernada nele, fora a aba geral e os workspaces de
  fora; vira "fechei a aba N, um shell sem nada rodando". Desligado o Fechar abas (`keep ia automacao fechar-abas desligar`), nada fecha
  sozinho; desligado o Jev, só o shell parado. Nenhuma das duas fecha a última aba de um workspace (11/12/2026): o
  workspace só some a pedido da pessoa. A geral que fechou
  antes não duplica: a aba some da lista e a rodada não a vê mais.
- **Quem fechou** (11/12/2026): o keepd anota cada fechamento no log ao lado do socket (`keep-<usuário>.abas.log`, no
  `$TMPDIR`): a aba fechada, o workspace encerrado, a aba movida a outro e o shell que acabou sozinho. Para o que foi
  pedido, anota também quem pediu: o processo e a cadeia acima dele (`Keep ← launchd` é o app do Mac; `keep … ← zsh ←
  sshd-session ← sshd`, o celular ou outro computador; `keep … ← zsh ← … ← keepd`, uma aba). Passado de 1 MB, recomeça e
  guarda o anterior em `.abas.log.1`. Quem pede também anota (`keep_proto::registro::pedido`, "anotado por quem
  pediu"): o `keep` e o keep-ia depois de o keepd dizer que fez, e o app do Mac com a tecla ou o clique que levou ao
  fechamento ("sem tecla nem clique: o próprio app" quando foi ele sozinho). Assim vale desde a instalação, e não só
  com o keepd que sobe no reinício do Mac. Teste: `cargo test -p keep-restauro --test
  fechar_sozinha` (o Jev falso numa porta local).
- **Contexto limpo** (pedido de 05/12/2026): a aba que terminou não recebe a tarefa seguinte quando o contexto dela não
  tem relação direta com essa tarefa; a aba geral a fecha (resolvida e sem pendência) e abre uma nova com o pedido
  completo. A regra mora no papel e no lembrete da aba geral (`keep_ia::geral`).
- **Confirmar o envio**: a rodada mantém os 20 s sem atividade do teclado ou mouse e preserva a caixa com
  rascunho. O núcleo lê as linhas da caixa e o marcador de colagem. Espera até 3 s pela mensagem (8 s se a IA já
  trabalha), e confere o Enter por até 1 s (3 s se trabalha). Só repete o Enter uma vez se a mesma mensagem
  continua na caixa. Se ela não entrar, apaga só o que reconhece como seu, registra o motivo em `continuar.log`
  e conserva o aviso para a rodada seguinte.
- **Perguntas pela aba geral**: a aba que espera a pessoa (uma pergunta, uma permissão: a sessão do Claude diz
  `waiting`) tem a pergunta da tela levada às novidades e avisada à aba geral na hora, uma vez por pedido (a contagem
  regressiva do Claude Code não conta como pergunta nova); ela a repete à pessoa, que
  trabalha com os workspaces recolhidos, e responde na aba (`keep geral responder`).
- **Espera declarada** (pedido de 15/12/2026): a aba que escreve as perguntas numa mensagem e diz esperar a pessoa
  (`keep estado "<a pergunta>" --nivel bloqueado`), sem diálogo na tela. `keep geral espera` dá ao celular o que ela
  disse, a última mensagem inteira e o que impede de responder agora (a caixa do Claude fora da vista, o limite de uso); `keep geral
  responder --espera D --texto T` digita a resposta, com as quebras de linha, só se a espera ainda é a declarada em D.
  O papel e o lembrete mandam a geral dizer a pergunta no estado e escrever todas, inteiras, na última mensagem, com as
  opções numa lista que o celular mostra como botões. Uma pergunta do próprio Claude na tela (AskUserQuestion) a deixaria
  sem cuidar das outras abas até a pessoa responder. Quem
  tira a espera é o gancho da mensagem da pessoa (`keep ia conta-da-aba --gancho`): nem o aviso automático, nem o que
  o próprio Keep digita ("[Keep] …", "continue: …") a tiram. O Codex, sem esse gancho, a tira quando troca o estado.
- **Erros**: a aba parada num erro da API (rede, servidor, limite, o que for) que o `keep continuar` não curou em
  2 min vai à aba geral, que a retoma.
- **Só o Claude**: as novidades vêm do transcrito do Claude; o Codex não entra.

```
keep geral                                         as gerais deste keepd (para o app)
keep geral rodada [--seco]                         a rodada (o --seco só diz o que faria)
keep geral abas --workspace W                      número (o do título da aba), nome, programa e situação de cada aba de W
keep geral mandar --workspace W --aba N --texto T  digita T na aba parada, e Enter (o rascunho da caixa volta depois)
keep geral fechar --workspace W --aba N            sai do Claude e fecha a aba (nunca a geral, a ocupada ou a com rascunho de feedback)
keep geral iniciar --workspace W --aba N           a única aba do workspace novo vira a geral, já no Claude
                                                   (sem memória, hiberna as paradas e sobe do mesmo jeito)
keep geral responder --workspace W --aba N (--opcao K | --texto T)   responde a pergunta em que a aba espera
keep geral espera --workspace W --aba N            o que a aba declarou que espera da pessoa, com a última mensagem inteira
keep geral responder --workspace W --aba N --espera D --texto T      responde a espera declarada em D
```

O que a rodada fez vai a `geral.log`, ao lado das adormecidas. Testes: `cargo test -p keep-ia --lib geral` (o papel
uma vez, depois só as novidades, só na aba geral do workspace) e `cargo test -p keep-restauro --lib geral` (achar a
guardada, adotar a da pessoa, o último pedido e a resposta depois dele, o veredito do Jev e as abas de fora).
