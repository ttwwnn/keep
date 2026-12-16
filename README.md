# Keep

Terminal com **workspaces que sobrevivem à janela**, para **macOS** e **Windows**, e um app de **Android** que abre
as mesmas abas no celular.

Fechar a janela — ou o app inteiro — não fecha nada: os shells continuam rodando num
daemon, e ao reabrir cada aba está onde ficou, com a tela como estava. Um workspace é
um projeto; um workspace tem abas; abas podem ser divididas em painéis.

> Projeto de [ttwwnn](https://github.com/ttwwnn), derivado de
> [luhw-dev/keep](https://github.com/luhw-dev/keep) (licença MIT). Este repositório
> segue o próprio caminho: as mudanças entram aqui, não como PR no projeto original.

## Como funciona

```
┌─ daemon (keepd) ───────────────────────────────┐
│  dono dos terminais; sobrevive a todo cliente  │
│  libghostty-vt guarda a tela de cada aba       │
└────────────────────────────────────────────────┘
          ▲  socket unix (macOS/Linux) · pipe nomeado (Windows)
   ┌──────┴──────────────┬──────────────────────┐
   │ app do macOS        │ app do Windows       │  keep (cliente de
   │ Swift + libghostty  │ Tauri + xterm.js     │  terminal, qualquer SO)
   └─────────────────────┴──────────────────────┘
```

O núcleo é o mesmo nas duas plataformas (Rust, em `crates/`):

| Crate | O que faz |
|---|---|
| `keepd` | o daemon: abre os terminais (PTY no Unix, ConPTY no Windows), guarda a tela de cada aba, atende os clientes |
| `keep-proto` | o protocolo entre daemon e clientes, e o transporte (socket unix ou pipe nomeado) |
| `keep-vt` | ligação segura com o [libghostty-vt](https://libghostty.tip.ghostty.org/) |
| `keep` | cliente de linha de comando: anexa a um workspace de dentro de qualquer terminal |
| `keep-ia` | contas de IA, consumo, IA de cada aba e lixeira de worktrees (`keep ia …`, `keep worktrees …`) |

Cada plataforma tem o seu app nativo por cima (`apps/macos`, `apps/windows`).

## Windows

**Instalar:** baixe `Keep_<versão>_x64-setup.exe` em
[Releases](https://github.com/ttwwnn/keep/releases) e rode. Instala só para o seu usuário
(sem administrador), com o daemon, o cliente `keep` e o console do Windows Terminal
(ConPTY da Microsoft) junto.

- O shell padrão é o PowerShell 7 se estiver instalado, senão o Windows PowerShell; dá
  para trocar nas configurações (PowerShell, Prompt de Comando, Git Bash, WSL).
- Depois de reiniciar o computador, o Keep reabre os workspaces e as abas nas mesmas
  pastas.
- Arrastar arquivos do Explorer para o terminal cola os caminhos.
- Estado do Claude Code e do Codex na aba: trabalhando, esperando você (laranja), em
  segundo plano (azul) ou concluído (cinza).

| Atalho | Ação |
|---|---|
| Ctrl+Shift+T | nova aba |
| Ctrl+Shift+N | novo workspace |
| Ctrl+Tab / Ctrl+Shift+Tab | próxima / anterior aba |
| Ctrl+1 … Ctrl+9 | ir para a aba |
| Ctrl+Shift+P | ir para qualquer workspace ou aba |
| Ctrl+Shift+F | buscar em todas as abas |
| Ctrl+F | buscar na aba |
| Ctrl+Shift+D / Ctrl+Shift+E | dividir à direita / abaixo |
| Ctrl+Alt+Enter | o painel flutua sobre a aba; de novo, volta à divisão |
| Ctrl+Shift+Alt+M | guarda o painel flutuante numa cápsula no canto; de novo, o mostra |
| Ctrl+Shift+Alt+C | modo de cópia: selecionar pelo teclado, como no vim |
| Ctrl+Alt+[ / Ctrl+Alt+] | voltar / avançar por onde o teclado passou (painéis, abas, workspaces) |
| Ctrl+Shift+Alt+I | inserir o caminho de um arquivo |
| Ctrl+= / Ctrl+− / Ctrl+0 | zoom |
| F2 | renomear |
| Ctrl+Shift+Alt+T | reabrir a última aba fechada (até 1 min depois; repetido, as anteriores) |
| Ctrl+C / Ctrl+V | copiar a seleção / colar |
| Shift+Enter | nova linha no Claude Code |

Fechar aba ou workspace sempre pede confirmação (não há atalho para fechar). A aba fechada fica
guardada no daemon por 1 minuto, com o shell rodando fora de vista: Ctrl+Shift+Alt+T (ou "Reabrir a aba
fechada" na paleta) a traz de volta no mesmo lugar, com o nome e o painel de onde saiu. Passado o minuto, ou ao
fechar o workspace, ela é encerrada de verdade; `keep kill` e `keep geral fechar` encerram na hora.

## macOS

O app nativo (`apps/macos`, Swift/AppKit com o libghostty completo: Metal, as fontes e
temas do Ghostty) tem barra lateral de workspaces, abas na barra de título, divisões,
seletor (⌘P), comandos (⌘⇧P), zoom, cores de estado do Claude Code e do Codex, e a IA no
Keep (abaixo). ⇧⌘T (File > Reopen Closed Tab) reabre a última aba fechada, até 1 minuto
depois, como no Windows. ⌥⌘↩ põe o painel para flutuar, ⌥⌘M o guarda numa cápsula e ⇧⌘C é
o modo de cópia; ⌥⌘[ e ⌥⌘] voltam e avançam por onde o teclado passou e ⌃⌘I insere um caminho
(abaixo).

## Painéis flutuantes e modo de cópia (macOS e Windows)

**Painel flutuante.** ⌥⌘↩ no Mac, Ctrl+Alt+Enter no Windows (ou o comando na paleta): o painel com o
teclado sai da divisão e flutua sobre a aba, numa camada própria, com uma barra para movê-lo e bordas
para redimensioná-lo. ⌥⌘M (Ctrl+Shift+Alt+M) o guarda numa cápsula no canto inferior da aba; o clique
na cápsula, ou o mesmo atalho, o mostra de novo. Repetir ⌥⌘↩ devolve o painel à divisão, no lugar de
onde saiu. O último painel que fica na divisão não flutua. Quem guarda o estado é o keepd: fechar e
reabrir o app, mover a aba para outro workspace, ⇧⌘T e a restauração depois de reiniciar o computador
trazem o painel flutuando onde estava (`keep ls --json` diz `flutua`).

**Modo de cópia.** ⇧⌘C no Mac, Ctrl+Shift+Alt+C no Windows: um cursor sobre o texto do painel — o
histórico e a tela — que anda com as teclas do vim, e um indicador discreto no canto do painel.
`h j k l`, `w b e` (e `W B E`), `0 ^ $`, `gg G` (e `5G`), Ctrl+U / Ctrl+D (meia tela), Ctrl+B / Ctrl+F,
`H M L`, `f t F T` com `;` e `,`, `/` e `?` para buscar com `n` e `N`, e contagens (`3w`, `12j`). `v`
seleciona por caractere, `V` por linha, Ctrl+V em bloco; `o` troca as pontas. `y` (ou Enter, ou ⌘C)
copia e sai; sem seleção, copia a linha. Esc, `q` ou um clique saem. Enquanto o modo está ligado,
nenhuma tecla chega ao programa; desligado, nada muda (Shift+setas e a seleção com o mouse seguem como
eram).

Compilar:

```sh
./vendor/fetch.sh                    # libghostty-vt
cargo build --release -p keep -p keepd
cd apps/macos && xcodebuild -project Keep.xcodeproj -scheme Keep -configuration Release \
  -derivedDataPath build build
```

O Xcode não copia `keep` e `keepd` para dentro do app: copie `target/release/keep` e
`target/release/keepd` para `Keep.app/Contents/Resources/` e assine. No Mac do autor isso
é feito pelo instalador do kit (`instalar-keep-app.sh`), que compila do ramo `main`.

## Navegação e teclado (macOS e Windows)

**Voltar e avançar.** ⌥⌘[ e ⌥⌘] no Mac, Ctrl+Alt+[ e Ctrl+Alt+] no Windows (ou os comandos na paleta): o
teclado volta ao painel, à aba ou ao workspace em que estava antes e avança de novo, como num navegador, cada
janela com o seu caminho. O que fechou é pulado. Não é o ⌘P, que lista as abas pela última vez em que se entrou
nelas.

**Inserir caminho.** ⌃⌘I no Mac, Ctrl+Shift+Alt+I no Windows: o seletor de arquivos do sistema, aberto na pasta da
aba, e os caminhos escolhidos entram onde está o cursor, escapados para o shell, como ao soltar arquivos no
terminal. Numa aba de outro computador (SSH), cujo disco o seletor não vê, um campo pede o caminho de lá, começando
pela pasta da aba.

**A tecla de cada comando.** Na paleta de comandos, com a linha de um comando marcada, ⌘↩ (Ctrl+Enter no Windows)
grava a próxima tecla apertada; ⌫ (Backspace) volta ao padrão e Esc desiste. A tecla de outro comando pede
confirmação (↩ a passa, e o outro fica sem tecla); as do sistema e as do programa do terminal são recusadas, com o
motivo. O que se grava fica no `atalhos.json` (`~/.config/keep/` no Mac, `%APPDATA%\keep\` no Windows), que também
se edita à mão e é lido de novo quando muda; o formato e a lista dos comandos estão em
[`docs/atalhos.md`](docs/atalhos.md).

**Perguntas que não prendem a janela.** As perguntas do Keep (fechar uma aba, a folha das senhas, a do e-mail, o
workspace novo, a colagem de várias linhas; no Windows, também as Configurações) ficam por cima do terminal sem
travá-lo. Pegas pelo topo (a alça ou o título), vão para o lado; soltas fora da tela (no Windows, fora da janela),
voltam inteiras para dentro, e a próxima abre onde a última ficou, enquanto a janela existir. Com uma aberta, o
terminal atrás aceita clique, seleção e cópia; o clique de volta no campo acha o que estava digitado, e ⌘V (Ctrl+V)
cola ali. F6 leva o teclado à pergunta aberta e de volta ao terminal. Esc e Return seguem como antes, e clicar fora
não fecha a pergunta.

**Efeitos de cursor (só no Mac).** "Cursor effect…" na paleta: Warp, Sweep, Comet, Blaze, Tapered, Rainbow, Gradient
ou Frozen, um rastro curto quando o cursor salta, só no painel com o teclado. Desligados por padrão; "None" volta ao
cursor de sempre. São shaders do libghostty; o terminal do Windows (xterm.js) não tem onde pô-los.

## Notificações (macOS e Windows)

Quando uma aba do Claude ou do Codex termina o turno ou passa a esperar você, quando uma aba diz que
concluiu ou está bloqueada (`keep estado`) e quando um comando de mais de 30 s termina, o Keep manda uma
notificação do sistema com o nome da aba e o que aconteceu (nunca o texto da conversa), só se nenhuma
janela do Keep em frente mostra aquela aba. O clique abre a aba. Ligadas por padrão; o interruptor fica no
menu do app (Mac), nas Configurações (Windows), no menu da IA de cada aba e na paleta de comandos.

## IA no Keep (macOS e Windows)

Para quem usa o Claude Code e o Codex dentro do Keep, sem nada além do próprio Keep:

- **Consumo de IA**, no rodapé da barra lateral: cada conta do Claude e do GPT, na ordem de
  prioridade, com o gasto das janelas de 5 h e da semana (e as por modelo), quando recomeçam
  e o aviso de login com problema. As setas mudam a ordem; o "+" entra em outra conta (o login
  do Claude Code ou do Codex, numa aba, guardado num lugar só do Keep); ↻ mede agora. Cada aviso
  amarelo tem um "x" que o dispensa até a situação mudar.
- **IA de cada aba**: o menu ao lado do título da aba diz em que IA e conta ela roda e troca —
  de conta (a mesma conversa continua) ou de motor (Claude ↔ Codex, com o contexto da conversa
  num arquivo privado). Se a aba estiver trabalhando, o Keep pergunta antes de interromper.
  "Seguir a ordem de prioridade" deixa o Keep levar a aba para a primeira conta disponível
  quando a dela chega ao limite.
- **Lixeira de worktrees**: ao fechar uma aba, as worktrees git que a conversa dela criou vão
  para a Lixeira (com os commits guardados), depois de você confirmar e de passar o minuto em que a
  aba ainda pode ser reaberta.
- **Senhas e e-mail para a IA**: a chave do topo da janela guarda senhas que a IA usa sem que
  passem pelo chat; o envelope ao lado cadastra contas de e-mail para ela enviar sozinha, só para
  quem cada conta permite e dentro dos limites que você define na folha, com TLS conferido e um
  registro sem o corpo das mensagens. A senha fica no Chaveiro ou no Gerenciador de Credenciais.

O Keep lê os logins que o Claude Code e o Codex já guardam (Chaveiro no macOS, arquivos no
Windows), nunca os copia nem renova, e mede o consumo nos mesmos endereços que eles usam. O
desenho completo está em [`docs/ia.md`](docs/ia.md).

## Linux

O daemon e o cliente rodam no Linux e no FreeBSD 14 (`tools/build-linux.sh` e `tools/build-freebsd.sh` compilam a
partir de um Mac).
Lá o cliente `keep` é o produto, como o tmux:

```sh
keep              # escolher um workspace, ou digitar um nome para criar
keep projeto      # anexar a "projeto", criando se precisar
keep ls           # listar
keep kill nome    # encerrar um workspace
```

Dentro de um workspace, `Ctrl+\` desanexa e deixa tudo rodando.

## Outro computador, por SSH (cliente no macOS e no Linux, apps no Mac e no Windows)

O `keep` anexa ao Keep de um servidor Linux, FreeBSD ou Windows, ou de um Mac mini, por um túnel sobre o `ssh`: nenhuma porta nova,
nenhum login além do SSH, e o daemon de lá só atende o próprio usuário. O desenho, a segurança e as próximas fatias
(reconexão, hosts nomeados, `cp`, `encaminhar`, `abrir`, os apps) estão em [`docs/remoto.md`](docs/remoto.md).

```sh
keep host add srv ana@srv.exemplo.com   # um nome para o host (ou use user@host, ou um Host do ~/.ssh/config)
keep host instalar srv                  # keep e keepd em ~/.local/bin de lá, sem root (Linux: --de dist/linux-<arch>)
keep host add win ana@pc --windows      # um servidor Windows (OpenSSH; guia em docs/remoto.md)
keep srv:projeto                        # anexar a "projeto" em srv; a conexão que cai é refeita sozinha
keep srv:                               # escolher entre os workspaces de srv
keep ls --host srv [--json]             # a lista de srv; o resto do controle também aceita --host
keep cp [-r] a.pdf srv:docs/            # para lá ou de lá; a cópia aparece inteira ou não aparece
keep encaminhar -L 8080:localhost:3000 srv   # -L/-R do ssh, refeitos depois de uma queda
keep abrir https://…                    # numa aba de lá: abre no Mac (BROWSER="keep abrir"; OAuth incluído)
keep host senha srv "senha do srv"      # um servidor que só entra com senha: a do Keep (botão Senha), pelo askpass
keep host testar srv [--json]           # se o Keep de lá responde e, se não, por quê
```

Nos apps (Mac e Windows), os workspaces dos hosts nomeados entram pelo seletor (⌘P, Ctrl+Shift+P) como
`host:workspace`, com o selo de um servidor no seletor e na barra lateral; enquanto um host não responde, as abas
dele dizem `sem conexão com <host>`. O app fala com o host por um `keep host servir` que ele mesmo sobe; o host
entra por chave, agente ou uma senha do Keep, que o app pede na folha de senhas quando o servidor só entra com senha
(nunca pela linha de comando nem num log).

Para parear dois computadores sem mexer no `~/.ssh` de nenhum: lá, `keep host parear --encaminhar`; aqui,
`keep host adicionar '<código>'`, conferindo a impressão digital que os dois mostram (`docs/remoto.md`).

## Android: as abas dos seus computadores no celular

O app do Android abre no celular as abas que rodam nos seus computadores e servidores, com a mesma tela e o mesmo
histórico: não roda terminal próprio, entra pelo SSH que o computador já tem (nenhuma porta nova) com uma chave que
nasce e fica no Keystore do celular. O desenho, a segurança e o que ainda falta estão em
[`docs/android.md`](docs/android.md).

**Instalar:** baixe `Keep-<versão>.apk` em [Releases](https://github.com/ttwwnn/keep/releases), confira o SHA-256
publicado ao lado (`shasum -a 256 Keep-<versão>.apk`) e abra o arquivo no celular; o Android pede para permitir
instalar apps vindos do navegador ou do gerenciador de arquivos. Android 7 ou mais novo, de 64 bits.

**Parear um computador:**

1. No computador, deixe o SSH ligado (no Mac: Ajustes do Sistema > Geral > Compartilhamento > Login Remoto) e
   clique no ícone de QR ao lado do envelope no Keep do Mac. No Linux, rode `keep host parear` fora de uma aba do Keep.
2. No app, toque em **Parear um computador** e escaneie o QR, ou cole o código escrito embaixo dele.
3. Confira se a impressão digital que o app mostra é a mesma que a folha ou o terminal mostra em "Este computador" e toque em
   **É a mesma: parear**.

O código vale uma vez, por 10 minutos. Com o Tailscale ligado nos dois, o celular alcança o computador de qualquer
rede; sem ele, só na mesma rede local. A aba aberta volta sozinha, com a tela como estava, quando a rede cai ou
troca (Wi-Fi para dados móveis).

Numa aba, a barra sobre o teclado traz Compor, Esc, Tab, Ctrl, Alt, as setas, `|`, `~`, `/`, um joystick de setas,
Colar e Copiar; as teclas se trocam em **Teclas da barra**, na tela inicial. Dois dedos no terminal mudam o tamanho da
letra, e o tema segue o claro ou o escuro do Android. No terminal, o teclado do Android não sugere nem compõe palavras:
cada tecla chega como foi digitada.

**Compor** abre uma caixa para escrever um prompt longo com o teclado do Android inteiro (sugestões, ditado); Enviar o
cola na aba e aperta Enter. **Anexar arquivo**, na caixa, manda uma foto ou um arquivo do celular ao computador, como o
`keep cp` manda (para `~/.cache/keep/anexos`), e põe o caminho de lá no texto.

A lista de um computador mostra, e atualiza sozinha, o que cada aba faz: laranja quando espera você (uma pergunta do
Claude ou do Codex, ou `keep estado --nivel bloqueado`), âmbar trabalhando, e embaixo do nome o que ela disse ou o pé
do turno. **Avisos das abas**, na tela inicial, liga as notificações com o app fora da tela, só quando a pessoa tem de
agir ou recebe o que pediu: "Espera você." (da aba geral, que responde as perguntas das outras, ou de um workspace sem
ela) e "Entregou o que você pediu." (`keep estado "<link ou caminho>" --nivel concluido`), com o nome da aba e nunca
o que ela escreve; tocar abre a aba. Ligados, um aviso fixo mostra que o Keep acompanha as abas, e o celular gasta mais
bateria; tirar o app dos recentes os desliga até ele abrir de novo.

Uma pergunta do Claude ou do Codex no pé da aba (uma permissão, a confiança na pasta) mostra as opções dela como
botões sobre a barra de teclas: o terminal acima mostra o que ela pede, e o toque escolhe a opção como o teclado
escolheria.

O **⋯** de cada aba, de cada workspace e do topo da aba aberta (ou o toque longo numa linha) abre as ações, feitas
no computador pelo Keep de lá: aba nova, renomear, dividir à direita ou abaixo, flutuar, guardar e voltar à divisão,
soltar um painel numa aba só dele ou juntá-lo a outro, mover para outro workspace, fechar (com **Reabrir** por um
minuto) e subir ou descer na lista. **Novo workspace** e **Reabrir a aba fechada** ficam no fim da lista. Uma aba
com painéis mostra, no celular, uma faixa deles sobre o terminal; com largura (tablet, celular deitado), a divisão
inteira, com o painel flutuante por cima e os guardados em cápsulas. A lupa no topo abre a paleta: comandos, as abas
e as pastas do computador, **Buscar neste painel** e **Buscar em todas as abas** (a linha achada abre a aba rolada até
ela), **Modo de cópia** (o dedo põe o cursor, as teclas do modo escolhem e copiam), **Arquivos da conversa** (os que o
Claude Code fez e os que você mandou, com o caminho na aba) e voltar e avançar pelos lugares em que o teclado esteve.

## Controle pela linha de comando (macOS, Windows e Linux)

Para um script, ou uma IA em outra aba, ver e dirigir as abas sem abri-las, no estilo do
`capture`/`send`/`wait`/`split`/`run --wait`/`whoami` do rex. Nenhum destes comandos sobe o daemon; todos aceitam
`--json`. A referência completa, gerada pelo próprio `keep`, é `keep api llms`.

```sh
keep ls --json                          # cada aba: workspace, aba, nome, tamanho, estado
                                        # (idle/running/exited), pasta, o estado próprio
                                        # dela e o do Claude/Codex, quando houver, e o
                                        # painel flutuante (flutua: modo e quadro)
keep ls --json --seguir                 # uma linha de novo a cada mudança no que os avisos
                                        # do celular leem (com as abas gerais), e a cada
                                        # 4 min sem mudança; sai quando o leitor vai embora
keep ver W A [--vt] [--linhas N]        # a tela e o histórico, em texto puro
keep enviar W A --texto 'make test' --tecla enter
                                        # digita na ordem dada; o texto para uma IA vai com o
                                        # Enter, e nas outras abas, Enter só se pedido
keep esperar W A [--tempo S] [--ate TEXTO]
                                        # até o comando terminar, ou o texto aparecer na tela
keep rodar W A --esperar [--tempo S] -- make test
                                        # digita no prompt, espera e sai com o código do comando
keep dividir W A [--direita|--abaixo]   # um painel novo; imprime o número dele
keep aba nova W [--pasta P] [--nome N]  # uma aba nova, sem anexar; imprime o número dela
keep aba renomear W A NOME              # o nome no app (vazio: volta o título)
keep aba mover W A --para W2            # a aba (ou o painel, com os seus) para outro workspace
keep aba mover W A --junto B [--abaixo] # o painel para junto de outro (--solta: aba só dele)
keep aba fechar W A                     # como o app fecha: reabre-se em 1 minuto (⇧⌘T)
keep workspace renomear W NOME          # o nome que os apps mostram (vazio: volta o dele)
keep workspace mover W [--antes OUTRO]  # o lugar na barra do Mac, a ordem da fila da memória
                                        # (sem --antes: por último)
keep aba arquivos W A                   # os arquivos da conversa do Claude Code ou do Codex da aba
keep caminhos CAMINHO...                # quais existem aqui (/ no fim: pasta); o app do Android pergunta
keep pastas                             # as pastas do zoxide daqui, as mais visitadas primeiro; idem
keep quem                               # versão, daemon, socket, usuário, computador, e a aba
                                        # em que o comando roda
keep estado 'deploy em produção' [--nivel parado|trabalhando|bloqueado|concluido]
keep estado --limpar                    # rodados DENTRO de uma aba: o que ela está fazendo
keep estado 'falhou' --workspace W --aba A
                                        # o de outra aba, de onde for
keep api listar | descrever M | chamar M '<json>' | llms
```

- O alvo `W A` é o workspace e a aba: o número dela (o de `keep ls`) ou o nome (o dado no app,
  ou o título). Nome que sirva a mais de uma é recusado, nunca adivinhado.
- Códigos de saída: 0 feito; 1 falhou ou o tempo acabou; 2 entrada inválida; 3 workspace ou aba
  não achados, ou ambíguos; 4 o daemon não está rodando. `keep rodar --esperar` sai com o código
  do comando.
- `enviar`: o `--texto` não aceita caracteres de controle (quebra de linha, Esc): o que aperta
  tecla é só `--tecla` (`keep api descrever enviar` lista as teclas). Até 64 KiB por vez. Nada é
  executado no computador: os bytes vão para o programa da aba, como de um teclado.
- `esperar`: sem `--ate`, espera o comando da aba terminar (o shell de volta ao prompt) e diz o
  código de saída quando o shell o anuncia (`OSC 133;D`, a integração de shell do Ghostty, do
  iTerm2, do VS Code) ou quando a própria aba acaba; um código diferente de 0 sai com 1. Com
  `--ate`, espera o texto estar na tela. `--tempo` padrão: 300 s.
- `rodar`: digita uma linha no prompt do shell da aba e aperta Enter; uma aba rodando outro
  programa (um editor, um Claude) é recusada com o erro `ocupada`, porque a linha viraria entrada
  dele. Com `--esperar`, espera como o `esperar` e sai com o código do comando (0 a 255); sem
  código anunciado (bash, fish, PowerShell), sai com 0 e `codigo: null`.
- `dividir` e `aba`: o painel novo abre na pasta do dividido. Os nomes são os do app (o
  `names.json` da pasta dele, que os dois apps releem): `aba nova --nome`, `aba renomear` e o nome
  que acompanha `aba mover --para`; `workspace renomear` dá ao workspace o nome que os apps mostram,
  e o `keep ls --json` o diz em `workspaces` (o workspace guarda o nome dele, que os comandos usam).
  `workspace mover` põe o workspace logo antes de outro, ou por último, na barra lateral do app do
  Mac (o `windows.json` dele), a ordem pela qual a fila da memória abre: quem está acima abre
  primeiro. Com duas janelas, cada workspace fica na sua. O app relê em segundos; o `keep ls
  --json` lista os workspaces nessa ordem, e `ordemDoApp` diz se ela é a do app do Mac (sem ele,
  é a do keepd, e o `workspace mover` falha com `sem-app`). `aba mover --junto`/`--solta` segue a regra de arrastar um
  painel no app: os painéis que pendiam do que sai ficam no lugar dele. `aba fechar` é o fechar
  do app, reversível por 1 minuto.
- `quem`: com `--json`, `versao`, `usuario`, `uid`, `host`, `socket`, `daemon` (`pid`,
  `inicioMs`, `versao`; `null` num keepd de antes da 0.3.132, até o próximo reinício) e `aqui`
  (a aba em que o comando roda).
- Em outro computador: `--host H` (um host nomeado, `user@host` ou um `Host` do `~/.ssh/config`)
  roda `ls`, `ver`, `enviar`, `esperar`, `rodar`, `dividir`, `quem`, `aba`, `api` e `estado` no
  `keep` de lá, por ssh, e a resposta é a dele. De `rodar` em diante, o comando só vai a um
  `keep` de lá que o conheça (0.3.132; `estado`, que de lá só marca a aba dada por `--workspace`
  e `--aba`, 0.3.133): antes, ele diz a versão (`keep --version`), e um mais antigo, que leria
  `dividir` como nome de workspace e o abriria, não recebe nada (código 5, erro `keep-antigo`).
  A entrada de `keep api chamar` (JSON, `@arquivo` ou `-`) é lida aqui e vai pela entrada padrão
  do ssh. Também sai com 5 quando o ssh não chega (`sem-conexao`) ou não acha um `keep` lá
  (`sem-keep`).
- O zsh de uma aba anuncia o código sozinho, sem mexer nos seus arquivos: o daemon abre o zsh com
  `ZDOTDIR` numa pasta dele, ao lado do socket, cujo `.zshenv` devolve o seu `ZDOTDIR`, lê o seu
  `.zshenv` e anuncia o fim de cada comando (uma linha vazia não conta); daí o zsh lê o seu
  `.zprofile`, `.zshrc` e `.zlogin` de onde sempre leu. Pasta que não seja só do usuário não é
  usada, e o zsh sobe como antes. Bash, fish e o PowerShell do Windows não anunciam.
- `estado`: o app pinta a aba e a linha dela na barra lateral como pinta uma conversa do Claude
  ou do Codex (trabalhando; bloqueado em laranja, como uma pergunta; concluído em cinza) e mostra
  o texto ao lado do título e na dica. Trabalhando e bloqueado valem enquanto um comando roda na
  aba e somem uns segundos depois de o shell voltar ao prompt; parado e concluído ficam até
  serem trocados ou limpos. O texto é limpo de controles e cortado em 200 caracteres.
- Como o estado chega: `keep estado` acha a própria aba pelos processos (o shell dela é um
  ancestral) e avisa o daemon pelo socket. Sem o socket (a IA presa a uma pasta não o alcança),
  escreve no terminal da aba a sequência `ESC ] 7501 ; state=<idle|working|blocked|done|clear>
  [:msg=<base64>] ESC \`, que o daemon lê da saída da aba; qualquer programa pode escrevê-la
  (até 4 KiB; o resto é ignorado).
- O `keep` nas abas: o daemon põe a pasta dele no fim do PATH de cada aba (no Windows, também
  `KEEP_IA_BIN`). No Mac isso vale com o keepd novo, depois do próximo reinício; antes, o `keep`
  fica em `/Applications/Keep.app/Contents/Resources/keep`.

### A API que descreve a si mesma

Cada comando acima é um método, descrito numa só tabela do código (`crates/keep/src/api.rs`):
o que faz, a linha de comando, o esquema JSON da entrada e da saída, um exemplo e as notas. Dela
saem a leitura da linha de comando, a conferência da entrada, a parte de controle do `keep help`
e os textos abaixo; num build de depuração, cada resposta é conferida contra o esquema de saída.

```sh
keep api listar [--json]                # os métodos (com --json: os esquemas e exemplos)
keep api descrever rodar [--json]       # entrada e saída (JSON Schema), exemplo e notas
keep api chamar ver '{"workspace": "keep", "aba": 1, "linhas": 20}'
keep api chamar enviar @pedido.json     # ou - para ler da entrada padrão
keep api llms                           # o guia inteiro em Markdown, para uma IA ler
```

- `chamar` responde o mesmo que o `--json` do comando: indentado num terminal, numa linha para
  um programa. A entrada (até 256 KiB) é conferida contra o esquema antes de qualquer pedido ao
  daemon: campo desconhecido, tipo errado, texto longo demais ou valor fora da lista é recusado
  com o código 2 (`erro: uso`); método que não existe, `erro: metodo`.
- Nenhum texto da entrada é executado no computador: nomes são nomes, e o que vai para uma aba
  são teclas para o programa dela.

### A skill para agentes

O Keep grava no Claude Code e no Codex a skill `keep` (`~/.claude/skills/keep` e
`~/.codex/skills/keep`, a partir de `crates/keep-ia/skills/keep`), que ensina uma IA a dirigir
o Keep por estes comandos: achar o `keep`, ler `keep quem` e `keep api llms`, trabalhar numa
aba própria, dar prazo às esperas e não mexer nas abas dos outros. É nativa, sem botão para
desligar. Ao ler o estado do rodapé (`keep ia automacao`), os apps gravam a skill onde falta,
ignoram a marca antiga de desligamento e atualizam a cópia do Keep. Os comandos antigos
`keep ia automacao keep ligar|desligar` ainda respondem, mas não mudam a configuração.
Uma skill `keep` da pessoa não é tocada. Não leva segredo nenhum.

## Configuração em Lua (macOS, Windows e Linux)

Um `config.lua` em `~/.config/keep/` (no Windows, `%APPDATA%\keep\`) diz o tema, a fonte e os atalhos (os comandos e as
teclas de [`docs/atalhos.md`](docs/atalhos.md)), os workspaces prontos ao subir e o que fazer quando algo acontece nas
abas. Os dois apps leem o arquivo ao subir e a cada vez que ele muda, aplicam tema, fonte e atalhos, dizem o que
está errado numa linha do rodapé da barra lateral e mantêm o `keep lua rodar` rodando. O desenho e a segurança estão
em [`docs/lua.md`](docs/lua.md).

```lua
keep.config.tema = "Catppuccin Mocha"                -- ou { escuro = "…", claro = "…" }
keep.config.fonte = { familia = "JetBrains Mono", tamanho = 14 }
keep.config.atalhos.splitRight = "cmd+e"             -- false: sem tecla

keep.layout("api", { pasta = "~/code/api", abas = {  -- feito uma vez, se o workspace não existir
  { nome = "servidor", rodar = "npm run dev" },
  { nome = "testes", rodar = "npm test", dividir = { direita = { rodar = "git status" } } },
} })

keep.ao("comando_terminou", function(ev)             -- e aba_nova, estado_mudou, host_conectou, host_caiu
  if ev.codigo ~= 0 then
    keep.estado{ workspace = ev.workspace, aba = ev.aba, texto = "falhou com " .. ev.codigo, nivel = "parado" }
  end
end)
```

`keep lua conferir [ARQUIVO] [--json]` roda o arquivo num Lua que não alcança nada fora dele (sem arquivos, rede nem
processos; `require` só da mesma pasta; limites de memória, instruções e tempo) e diz o que há de errado e o que os
apps vão tomar dele. O arquivo só é lido se for do usuário e ninguém mais puder gravá-lo. `keep lua rodar [ARQUIVO]`
faz os layouts e chama as funções de `keep.ao`, que mexem nas abas pelos métodos da `keep api` (`keep.rodar{…}`,
`keep.estado{…}`, `keep.chamar(método, {…})`); roda até o arquivo sumir, e lê de novo o que for salvo nele ou num
módulo. Com `--com-o-app`, como os apps o sobem, sai quando a entrada padrão fecha.

## Compilar o app do Windows

Requisitos: Rust (MSVC), Node 22, Zig 0.16.0, Visual Studio Build Tools.

```sh
./vendor/build-vt.sh x86_64-windows-msvc vendor/libghostty-vt-windows-x86_64   # no Git Bash
cargo build --release -p keep -p keepd
mkdir -p apps/windows/src-tauri/resources/bin
cp target/release/keep.exe target/release/keepd.exe apps/windows/src-tauri/resources/bin/
# conpty.dll e OpenConsole.exe: pacote NuGet Microsoft.Windows.Console.ConPTY (ver CI)
cd apps/windows && npm ci && npx tauri build
```

O CI (`.github/workflows/windows-app.yml`) faz exatamente isso, instala o resultado num
Windows de verdade, abre o app e confere o roteiro de ponta a ponta.

## Testes

```sh
cargo test --workspace          # núcleo: macOS, Linux e Windows no CI
cd apps/windows && npm test     # lógica da interface do Windows
tools/android-test.sh           # o núcleo do app do Android contra um sshd de verdade, e a página dele
tools/android-e2e.sh            # o app do Android no emulador, de ponta a ponta (docs/android.md)
tools/android-e2e.sh --release  # o mesmo para o APK assinado
tools/parear-test.sh            # dois computadores pareados por código, por um sshd de teste
```

O libghostty-vt não tem ABI estável: a versão é fixada pelo commit do Ghostty
(`GHOSTTY_COMMIT` no CI) e o `keep-vt` confere os tamanhos das structs C nos testes.

As notas de projeto originais (inglês) estão em [`docs/README-upstream.md`](docs/README-upstream.md),
[`DESIGN.md`](DESIGN.md) e [`PRODUCT.md`](PRODUCT.md).

## Licença

MIT — ver [LICENSE](LICENSE).
