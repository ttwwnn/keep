# Keep no Android

O app do Android é só cliente, como o app de iPhone do Rex: não roda keepd no celular. Ele anexa ao keepd dos
computadores e servidores da pessoa pelo túnel de `docs/remoto.md` (o `ssh` até o `keep ponte` de lá, que liga ao
socket do keepd) e mostra os mesmos workspaces, abas e painéis, com a tela e o histórico que o keepd guarda.

```text
app (Android) ── russh ══ uma conexão SSH por computador ══ sshd ── keep ponte ── socket unix ── keepd
  chave no Keystore          um canal por lista e por aba          (o computador, como o usuário)
```

## Caminho: Tauri Mobile, com o núcleo Rust dentro do app

Escolhido o caminho (a), o do app do Windows (Tauri 2, Preact, xterm.js) levado ao Android, e não o app nativo em
Kotlin (b):

- **O protocolo não é reescrito.** O `keep-proto` compila para `aarch64-linux-android` com uma linha a mais (o
  `SO_PEERCRED` do Linux vale também no Android). No caminho (b), os quadros do protocolo (a lista com os painéis
  flutuantes, o anexo, a repintura) teriam uma segunda cópia em Kotlin, que a próxima mudança do keepd esqueceria.
- **O cliente SSH é novo nos dois caminhos.** No Android não há o programa `ssh` que o cliente `keep` chama. Em Rust,
  o `russh` (só Rust, criptografia do `ring`) aceita uma assinatura feita fora dele (`auth::Signer`), e a chave fica no
  Keystore do Android; em Kotlin seria o `sshj`, com o mesmo trabalho.
- **O terminal é o mesmo do Windows.** O xterm.js já desenha as abas no app do Windows, e o desenho do anexo é o
  dele (`sessions.rs`: um canal por aba, um byte dizendo o que vem). O caminho (b) pediria o emulador do Termux, que
  roda um processo local e precisaria ser desmontado para falar com um computador.
- **Cascas nativas separadas.** O Windows tem janelas, terminal rápido e integrações locais. O Android tem ciclo de
  vida, Keystore, câmera e notificações próprios. A primeira versão também tinha uma página separada. O plano
  abaixo substitui a parte duplicada por uma interface compartilhada sem trocar o transporte nem o pareamento.
- **O risco que fica:** o teclado do Android numa WebView (a composição do Gboard) sobre o xterm.js. Desde a 0.3.150 o
  campo do terminal pede ao teclado que não sugira nem componha palavras; a barra de teclas e a caixa de composição da
  fatia 2 cobrem o que o teclado virtual não manda bem.

## Plano para o Keep inteiro no celular

Extrair por fatia o front-end Preact e xterm.js de `apps/windows/src` para `packages/ui`. Windows e Android empacotam
essa mesma interface no Tauri. Cada componente migra com estilos, casos e testes, sem manter uma segunda versão no
Android. O macOS segue com Swift e libghostty. É a referência para as superfícies que o Windows ainda não tem e
continua usando o mesmo núcleo. A matriz [Paridade Android](paridade-android.md) indica o estado de cada superfície.

| Camada | Responsabilidade |
| --- | --- |
| Interface compartilhada | Workspaces, abas, painéis, terminal, paleta, folhas, rodapé e preferências. A seleção, o tamanho à vista e o estado das folhas pertencem à interface. |
| Ponte Windows | Usa os comandos Tauri de hoje, com o keepd local ou um host nomeado. Janelas, atalhos globais e integração com o sistema continuam na casca nativa. |
| Ponte Android | Usa a conexão russh autenticada e o `keep ponte` existentes. Começa com lista e anexo e estende os pedidos tipados do `keep-proto` conforme cada fatia precisa. A casca acrescenta Voltar, teclado, câmera, arquivos, clipboard sensível e avisos. |
| Computador pareado | É dono das sessões, dos processos, das credenciais, das contas de IA e da automação Lua. Faz as operações que precisam do sistema dele e devolve o resultado, não as credenciais. |

A ponte adapta tipos e eventos de cada casca na fronteira, incluindo a repintura após reconexão. Identidade de
workspace, painel e preferências remotas é por computador e sessão do daemon. O mesmo id num outro computador ou
depois de um reinício não herda comandos pendentes nem nomes. *List5* tem a árvore e os quadros de painel.
`keep ls --json` acrescenta os rótulos e os estados enriquecidos que a lista e os avisos do Android já usam.
As operações que já existem no protocolo seguem pelo mesmo canal. Para e-mail, senhas, IA e Lua, reutilizar as
operações do núcleo no computador, com argumentos tipados e segredos pela entrada privada. Não criar um comando
genérico de shell nem abrir uma porta HTTP para a página. Se faltar uma operação num host antigo, o controle
afetado explica como atualizar. Listar e anexar continuam funcionando.

Em largura de celular, o terminal ocupa a coluna toda, a barra lateral vira gaveta e as folhas ficam embaixo.
Controles de toque têm alvos de pelo menos 44 px e não dependem de hover. A área visível do WebView, os recuos do
sistema e o teclado determinam o tamanho do terminal. Esconder o painel vota 0×0. No tablet ou desktop, voltar à
barra persistente e aos painéis lado a lado quando houver largura. Largura decide o arranjo e tipo de ponteiro
decide o tamanho dos alvos, inclusive com teclado e mouse conectados ao celular. As folhas mantêm o rascunho e
permitem voltar ao terminal para copiar, quando o fluxo não usa uma tela protegida do sistema. O APK inclui a
página e funciona sem hospedagem web.

| Fatia | Entrega verificável |
| --- | --- |
| A · Base | Moldura, barra lateral e área de terminal compartilhadas. No celular, gaveta com workspaces recolhíveis e terminal com teclado, barra de teclas e composição já existentes. No tablet e no desktop, disposição do Windows. |
| N · Avisos Android | PR separado logo após A. Avisar só quando uma aba precisar do usuário ou a aba geral concluir o trabalho inteiro. |
| B · Trabalho nas abas | Criar, mover, renomear, fechar e reabrir workspaces, abas e painéis. Divisões, flutuantes, busca, paleta, histórico de foco, modo de cópia por toque e arquivos da conversa. |
| C · Folhas e servidores | E-mail, Senha, servidores, QR e ajustes em folhas reutilizadas. Arquivos por seletor, câmera ou compartilhamento. Operações do cofre no host e proteção de tela nos formulários sensíveis. |
| D · Rodapé | RAM e consumo do host, contas e modelos, Jev e Skills, avisos, notificação e abertura da aba. Hibernação e lixeira continuam sob as regras do host. |
| E · Personalização | Configuração Lua e seus erros, atalhos físicos, temas, fontes, pinça e equivalentes móveis da janela rápida e de múltiplas vistas. |

Se uma fatia crescer, dividi-la em PRs menores até cobrir todas as superfícies da matriz. Não retirar uma
capacidade do escopo por tamanho. Registrar o motivo técnico e o equivalente móvel de cada mecanismo nativo.

Cada PR atualiza a matriz com o que foi visto. Exercitar a mudança com um teste que falha quando a regra é
removida, as suítes dos dois consumidores da interface, o roteiro do emulador e o APK assinado num aparelho real
com dados de teste. A prova física é a tela do Keep sem conteúdo sensível e o log da versão e do comportamento.
Preservar a correção de pareamento do PR #175. Usar a versão livre
de `main`, atualizar o APK dos Downloads e instalar o Keep no Mac se o núcleo mudar.

## Segurança

- **Nenhuma porta nova e nenhum segredo do Keep.** O app entra pelo sshd que já existe (no Mac, o Login Remoto), e o
  keepd de lá só atende o usuário que o SSH autenticou (`peer_is_owner`), como para o cliente `keep`. A exceção é o
  controle pelo computador, que só a pessoa liga (abaixo).
- **O controle pelo computador só abre pela Tailscale.** Ligado pela pessoa na Acessibilidade do Android, o celular
  escuta uma porta só no endereço dele da Tailscale (100.64.0.0/10), nunca na rede local, e só nos dados móveis ou
  num Wi-Fi que ela marcou como privado no app; num Wi-Fi fora da lista, ou de nome que o Android não disse, fica
  fechado. Cada pedido traz a prova HMAC-SHA256 de uma chave de 32 bytes que nasceu no celular, foi ao computador pela
  conexão SSH já pareada e ficou no Keystore (`keep-controle`, só para assinar) e, no computador, num arquivo só do
  dono. Uma notificação avisa enquanto o computador lê a tela ou age, com "Desligar"; com as notificações bloqueadas,
  ele não abre nem atende.
- **A chave do celular nasce e fica no Keystore.** ECDSA P-256 gerada no Android Keystore (no StrongBox quando o
  aparelho tem), nunca exportada (o app só pede a ele que assine) e nunca em log. O backup do Android fica desligado
  para o app inteiro (`allowBackup=false` e regras de extração sem nada).
- **O app abre com a digital** (0.3.383). Ao abrir, e ao voltar depois de 1 minuto fora, o Keep pede a digital ou o
  PIN do celular (`Trava.kt`): atrás dele há um terminal no computador, e um celular roubado pode estar destravado. Até
  lá, uma cobertura tapa a página, fica com os toques, as teclas e o foco, e tira a página dos serviços de
  acessibilidade; os avisos seguem saindo. Recusada, espera o botão «Desbloquear». Num celular sem bloqueio de tela, ou
  antes do Android 11, não há o que pedir. O assistente (o fone, o atalho) não passa por aqui.
- **Permitir o uso de uma senha pede a digital outra vez** (0.3.383). O controle pelo computador toca na tela deste
  celular: o programa que pediu a senha poderia tocar em "Permitir" sozinho. Por isso o sim, da notificação ou da
  folha, só segue com a digital ou o PIN dados para aquele pedido, com o comando escrito nele; a de abrir o app não
  vale. Negar não pede nada.
- **O que outro app compartilha é só o documento dele** (0.3.383). Um endereço `file:` ou do próprio FileProvider do
  Keep é recusado: qualquer app pode escrevê-lo, e só o Keep leria o que há nele.
- **A chave do computador é conferida em toda conexão.** O código de parear traz a chave pública inteira do host; o
  app só segue se o sshd mostrar exatamente ela. No pareamento, o app mostra a impressão digital (SHA256) para a
  pessoa conferir com a da folha **Parear o celular** no Mac ou a do `keep host parear` no terminal, e só guarda o host depois do toque dela. Uma
  chave diferente numa conexão é recusada com o aviso; não há "aceitar assim mesmo".
- **O pareamento abre uma porta de uma vez só.** Ver abaixo: uma chave temporária, restrita a um comando, que vence
  em 10 minutos e some no primeiro uso.
- **A chave do celular entra restrita.** Na `authorized_keys` ela vai com `restrict` (sem terminal, sem encaminhar
  portas, agente ou X11): a ponte não precisa de nada disso.
- **A senha de um computador que só aceita senha fica selada.** Um sshd sem chaves (`PubkeyAuthentication no`) pede a
  senha da conta: o app a guarda cifrada por uma chave AES-256-GCM que nasce no Keystore (`keep-senhas`) e nunca sai
  dele, e só a abre para entrar. Recusada uma vez (ela mudou lá), não é tentada de novo até a pessoa dar outra: a
  lista, as abas e os avisos perguntam a cada poucos segundos, e um sshd com PAM bloqueia a conta depois de algumas
  falhas (o `faillock`), como o `fail2ban` e as penalidades do sshd barram o endereço. Pelo mesmo motivo, o login
  pergunta antes o que o servidor aceita, e a chave do aparelho só vai a um que aceite chaves. A guardada que o
  aparelho não abre mais (a chave do Keystore apagada) é pedida de novo, como a recusada.
- **Tela protegida.** A tela de parear (que mostra o código) e o terminal enquanto ele pede uma senha (a linha do
  cursor termina em `password:`, `senha:`, `passphrase` e parecidos) ligam o `FLAG_SECURE`: nada de captura de
  tela nem de gravação. A miniatura do app na lista de recentes não é tirada.
- **Sem telemetria e sem terceiros.** Nenhuma biblioteca de análise ou de relatório de falha; a rede só vai aos
  computadores pareados. O QR é lido pelo ZXing, no aparelho, sem o Google Play Services; os avisos saem do próprio
  aparelho, sem serviço de push.
- **Avisos sem o conteúdo da aba.** A notificação diz o nome da aba, o computador e o tipo de novidade, nunca o que a
  aba escreve nem o que ela disse no `keep estado`; na tela bloqueada, só que uma aba tem novidade, a não ser que a
  pessoa deixe o Android mostrar mais. O toque só abre uma aba quando o intent traz o segredo desta instalação (nas
  preferências do app, fora do backup): a atividade principal é a do lançador, e qualquer app pode abri-la.

## Parear (`keep host parear`)

No computador que o celular vai alcançar, o botão **Parear o celular** no Mac usa o mesmo núcleo de
`keep host parear`. O comando também pode ser rodado num terminal fora de uma aba do Keep.

- Confere que o sshd responde na porta (no Mac, o Login Remoto, em Ajustes do Sistema > Geral > Compartilhamento) e
  lê a chave do host (`/etc/ssh/ssh_host_ed25519_key.pub`; ECDSA, quando não há ed25519).
- Gera uma chave ed25519 temporária (`ssh-keygen`) e a põe na `authorized_keys` com
  `restrict,command="<keep> host aceitar-aparelho …",expiry-time="…"`: quem entra com ela só roda aquele comando, e
  só por 10 minutos.
- Mostra um QR na folha do Mac ou no terminal com o texto `keep-parear:1?…` (`keep_proto::pareamento`): o nome do computador, o usuário,
  a porta, os endereços (Tailscale primeiro, depois os da rede local), a chave do host, o caminho do `keep` de lá e a
  semente da chave temporária. Campos desconhecidos são ignorados, para o formato crescer.
- O app lê o QR (ou o texto colado), confere a chave do host, entra com a chave temporária e manda a chave pública
  dele na entrada padrão. O `aceitar-aparelho` confere a linha (uma só, um tipo conhecido, o blob do mesmo tipo, sem
  opções), troca a linha temporária pela do aparelho e avisa o `parear`, que diz a impressão digital do aparelho e
  sai. Fechar a folha, Ctrl+C ou os 10 minutos tiram a linha temporária.
- Um sshd que só aceita senha recusa a chave temporária e não oferece chave nenhuma: o app pede a senha da conta, entra
  com ela (`password`, ou `keyboard-interactive` com uma pergunta, como o PAM pede) e roda
  `keep host aceitar-aparelho --pela-senha <chave temporária pública>`, que acha o pareamento pela chave temporária e
  faz o mesmo que ela faria, com a linha do aparelho na `authorized_keys` (o registro dos aparelhos, e a chave que vale
  se o sshd passar a aceitar chaves). Daí em diante, o app tenta a chave e, recusada, a senha guardada; com a senha
  recusada, a lista do computador pede a nova.

## Como funciona

- Uma conexão SSH por computador e um canal por pergunta (a lista) e por aba aberta (o anexo), como o cliente `keep`
  faz com o `ControlMaster`. Cada canal roda a linha de sempre (`sh -c 'PATH=…' keep ponte --subir`, com o caminho
  do `keep` que o código trouxe) e lê o protocolo depois da marca da ponte.
- **Tamanho.** A aba se ajusta ao menor espectador que olha, como sempre. Enquanto a aba está na tela do celular, ele
  vota com o tamanho dele quando a ponte deixa (abaixo, "O tamanho da aba"); com o app em segundo plano ou em outra
  tela, manda 0×0 e não vota, e a aba volta ao tamanho do computador.
- **Reconexão.** Conexão morta é notada em uns 15 s (keepalive a cada 5 s, 3 tentativas), ou na hora em que a rede do
  aparelho muda (Wi-Fi para dados móveis: a página ouve o `change` de `navigator.connection` e o `online`, e o núcleo
  larga as conexões velhas em vez de esperar o keepalive delas). O app tenta os endereços do computador na ordem, de
  1 s a 10 s entre as tentativas, e pede a mesma aba com o último tamanho. O keepd responde a todo anexo com a tela e
  o histórico, e o terminal do app é refeito a partir deles. As teclas digitadas durante a queda não vão a lugar
  nenhum, como no cliente `keep`; uma faixa sobre o terminal diz que a conexão caiu e por quê.
- **Sem caminho até o computador.** Enquanto a primeira resposta não chega, a tela do computador diz "Conectando a
  …" (cada endereço tem 5 s antes do próximo). Quando nenhum endereço responde, o computador tem um do Tailscale e o
  celular não iria até ele pelo Tailscale (o endereço de saída que o sistema escolhe, perguntado a um soquete UDP sem
  mandar nada, não é do 100.64.0.0/10), a falha começa por "o Tailscale deste celular está desligado: ligue-o para
  chegar a … fora da rede dele". Rede móvel com NAT na mesma faixa só deixa a dica de fora.
- **O Tailscale abre e fecha com o app** (`Tailscale.kt`). Aberto o app, ou de volta à frente, o Tailscale do celular
  que estiver desligado é ligado. Fechado o app (fora dos recentes, ou com a atividade terminada), ele é desligado
  sempre, também o que já estava ligado antes de o Keep abrir. Minimizar, trocar de app e apagar a tela não são fechar:
  ele segue ligado, com os avisos e o controle pelo computador. **Com o Keep fechado, o Mac não alcança o celular**: o
  `keep celular` só volta quando a pessoa abre o Keep. Sem o Tailscale instalado, nada acontece; com ele deslogado ou
  sem a permissão de VPN, é ele quem avisa a pessoa. Não há opção nos ajustes.
  - O pedido é um broadcast ao `IPNReceiver` do app oficial (`CONNECT_VPN` e `DISCONNECT_VPN`), que sai antes de o
    processo acabar.
  - Enquanto ele sobe (até 20 s da abertura), nenhuma falta de conexão é dita: o núcleo tenta os outros endereços do
    computador e, assim que o caminho do Tailscale existe, todos (`conecta`, em `nucleo/src/conexao.rs`). Nesses 20 s
    o app pede de novo se o vê cair (fechado e reaberto em seguida, o desligar do fechamento ainda corre) e mais uma
    vez se ele não subiu em 8 s.
  - O fechamento é visto por `FechadoServico`, um serviço sem notificação, também com os avisos desligados. Com os
    avisos e o controle desligados, o Android encerra esse serviço cerca de 1 min depois de o app sair da frente, e
    nada avisa o app de que saiu dos recentes: aí quem vê é um alarme, a cada 15 min com o celular acordado (o Android
    o espaça mais num app pouco usado), e o Tailscale desliga com esse atraso. Parado à força nos ajustes do Android,
    o app não desliga nada.
- **Rolagem do histórico.** Um dedo para cima ou para baixo no terminal rola o histórico, acompanhando o dedo pixel a
  pixel entre as linhas; solto com velocidade, o histórico segue deslizando e para sozinho em cerca de um segundo, como
  uma lista do Android, e assenta na linha mais próxima. Um toque durante o deslize o para. Num programa de tela cheia
  (o Claude Code, o Codex, o `less`), o dedo vira a roda do mouse, que o programa recebe e com que redesenha a tela:
  um passo da roda por linha que o dedo andou (o Claude Code e o Codex movem uma linha por passo), juntados num envio
  por quadro, e o deslize depois de soltar manda os passos também. Até 0.3.209 o dedo andava três linhas para um
  passo (o xterm.js conta uma roda pequena em pixels como um terço de linha) e o programa parava com o dedo.
- **O tamanho da aba.** A janela do Mac nunca muda. Enquanto ela mostra a aba, o celular que abre a mesma aba desenha
  a grade do Mac na letra da aba, a mesma de quando o Mac não a mostra (a da Aparência, até a pinça), com cada linha do
  Mac seguindo nas linhas do celular como um texto, nada para o lado, sem faixa preta (`apps/android/src/reflui.ts`):
  a palavra fica inteira, as linhas seguintes recuam até onde o texto da linha começa (até 6 letras), uma linha em
  branco guarda a altura dela, e a régua ou moldura (só traços de caixa) fica numa linha, cortada no lado, sem se
  partir. Só o desenho flui: o programa continua desenhando para a largura do Mac. Um programa de tela cheia (a tela
  alternativa, como a do vim) fica na grade, com o que não cabe um dedo para o lado; o que fica abaixo, um dedo para
  baixo. O texto escolhido, as alças e o toque num caminho acham a letra onde ela está desenhada. Ao abrir e com o teclado, a tela
  mostra a linha do cursor, onde estão o prompt e as linhas novas, e a acompanha até um dedo mover a tela. Dois dedos
  diminuem a letra até as
  linhas caberem na largura do celular, sem rolagem para o lado (abaixo de 8 px quando precisa), e a aumentam de novo.
  Cada aba guarda a letra em que os dedos a deixaram e volta assim ao ser aberta de novo; a pinça numa aba não muda as
  outras. Até a 0.3.275 a aba do Mac abria com a fonte em que as linhas cabiam, e uma janela de 96 colunas ficava
  miúda no celular; da 0.3.270 à 0.3.275 a letra da aba era uma na grade do Mac e outra na largura do celular; até
  a 0.3.269 a pinça mudava a letra de todas as abas; na 0.3.269 a letra ampliada quebrava as linhas do Mac na largura
  do celular, e as réguas e molduras saíam em pedaços; da 0.3.276 à 0.3.282 as linhas do Mac ficavam inteiras, com o
  resto para o lado, e o que passava da borda do celular sumia da vista. Com o Mac parado ou em
  uso, tanto faz: a janela que mostra a aba fica com o tamanho dela, sem vaivém.
  Com a aba escondida no Mac (outra aba na frente, a janela fechada) ou sem o Mac nela, a aba tem a largura do
  celular; mostrada de novo no Mac, volta na hora ao tamanho dele. A janela de outro computador ligado à aba também
  fica com o tamanho dela.
  A aba tem um tamanho só (o do PTY), e os programas de tela cheia (o Claude Code, o Codex) desenham para ele: o
  celular não pode mudar a grade do PTY sem estreitar o Mac, e uma segunda grade só do celular pediria um segundo
  programa.
  Quem cuida disso é a ponte da aba do celular (`keep ponte --cede`, só no macOS; esta regra é do `keep` 0.3.266 ou
  mais novo). Os clientes da aba se anotam ao lado do socket do keepd: o do app do Mac, com o arquivo que diz se a aba
  está na tela; o de outro computador. Um `keep` que não se anotou (num terminal deste Mac) conta como janela na tela.
  A ponte só passa ao keepd o tamanho do celular quando nenhuma janela daqui mostra a aba, e diz ao app a grade a
  desenhar (`Fit`). Desde a 0.3.333, a aba que o celular deixa com o teclado aberto volta a ter 30 linhas: na altura
  que o teclado deixava, o Claude desenha só parte do que pergunta, e quem responde pela lista não a veria. Com uma
  ponte que não cuida disso (um `keep` antes da 0.3.257, outro sistema), o núcleo pergunta
  pelos clientes da aba a cada 3 s e, com o computador olhando, não diz o tamanho do celular.
  Na 0.3.261 a 0.3.265, o celular sempre ficava com a largura dele, e a janela do Mac na mesma aba estreitava junto.
  Na 0.3.257 a 0.3.260, o tamanho ia a quem foi tocado por último: o Mac parado por 15 s, a aba ia ao celular e a
  janela estreitava; com uma tecla no Mac, voltava. Até a 0.3.256, a fonte não descia de 8 px: as linhas passavam da
  lateral, a tela andava para o lado e uma faixa preta (o fundo do xterm.js) aparecia ao lado delas. Até 0.3.210, a
  aba ia à largura do celular com a mesma aba aberta no Mac.
- **Links da web.** Um toque num link que o programa desenha atrás do texto (OSC 8, como os do Claude Code) abre o
  endereço no navegador do Android, na tarefa dele, sem pergunta; só http e https. A página do app nunca sai de
  `tauri.localhost`: o `on_navigation` do plugin `aparelho` recusa qualquer outra navegação dela e entrega ao
  navegador a que vai para a web. Antes (até 0.3.206), o xterm.js perguntava num diálogo e abria o endereço na
  própria WebView, no lugar do Keep.
  Desde a 0.3.208, também o endereço escrito como texto puro (o que o `gh` imprime de um PR, por exemplo): o mesmo
  leitor do computador (`packages/ui/urls.ts`, com as linhas da tela de `packages/ui/lines.ts`) o remonta das linhas
  em que o programa o quebrou, e o toque em qualquer uma delas abre o endereço inteiro. Só os da web: um `file:` é
  um arquivo do computador.
- **Caminhos tocáveis.** Um toque num caminho que a aba escreveu (absoluto, com `~`, relativo à pasta da aba, com o
  `:linha` dos compiladores, quebrado em duas linhas), de um arquivo ou pasta que existe no computador, abre a folha
  dos arquivos da conversa nele: Abrir no celular e Compartilhar (o arquivo vem do computador), Pôr o caminho na aba e
  Copiar o caminho; Voltar mostra os arquivos da conversa. As grafias do caminho saem do leitor dos apps do
  computador (`packages/ui/paths.ts`, que era do Windows), e o `keep caminhos` de lá diz qual existe (o método
  `caminhos` da API, no `keep` 0.3.214 ou mais novo, com a casa de lá para o `~`). Um caminho que não existe é só
  texto, e um endereço da web segue para o navegador. Só conta o toque no texto do terminal: o que fica por cima
  dele no painel (a caixa de composição, os botões da pergunta, a busca) não toca o caminho que está atrás.
  O arquivo com espaços no nome vale quebrado em várias linhas, e pelo toque em qualquer palavra dele (0.3.388,
  `grafiasComEspacos`): até então, só inteiro numa linha e pela primeira palavra. O texto de outro tipo (`.md`, `.json`,
  `.log`, código) vai ao celular como texto simples, que algum app dele abre.
- **Barra de teclas.** Sobre o teclado, numa aba, o clipe (Anexar arquivo), uma linha de teclas que rola para o lado e
  o **Enviar**, o avião de papel fixo na ponta direita, que aperta Enter na aba, em qualquer aba (com Alt aceso, Alt e
  Enter, como em toda tecla). As teclas são, de começo, `Esc Tab Ctrl Alt ← ↑ ↓ → | ~ / Joy Colar Copiar Compor`, trocadas em "Teclas da barra", na tela inicial
  (nomes: Compor, Esc, Tab, Ctrl, Alt, as setas, Home, End, PgUp, PgDn, Del, F1 a F12, Joy, Colar e Copiar; o resto vai
  como está escrito). Numa aba de IA não há Compor: a caixa de texto dela está sempre sob as teclas (abaixo). O clipe fica fora da rolagem, sempre à vista: abre o seletor do Android, manda o arquivo como o
  Anexar da caixa de composição (abaixo) e escreve o caminho de lá na linha, onde está o cursor, entre aspas do shell
  quando precisa. Numa pergunta, num pedido de senha, no modo de cópia ou com a conexão caída, o caminho vai para o
  texto do Compor. Até a 0.3.256, só o Compor anexava, e com a fonte do Android em 1.15 a barra cortava as teclas
  depois de Alt. Uma
  tecla da barra não tira o foco do terminal, e o teclado do Android fica aberto. Ctrl e Alt ficam acesos até a tecla
  seguinte, da barra ou do teclado: Ctrl faz da letra o caractere de controle, Alt põe um ESC antes. As setas vão como o
  terminal pede (`ESC [` ou, no modo de aplicação, `ESC O`; com Ctrl ou Alt, `ESC [1;m`). O joystick manda setas
  enquanto o dedo fica longe do meio dele, mais rápido quanto mais longe.
- **Copiar e colar.** Colar põe na aba o que está na área de transferência do Android (como uma colagem, que o shell
  não roda antes do Enter). Uma imagem copiada (um print, uma foto copiada da galeria) vai como arquivo, como o clipe a
  manda, e o caminho dela entra na linha; até a 0.3.256, Colar punha o endereço `content://` dela como texto. Copiar,
  com algo escolhido no terminal, copia isso; sem nada, mostra o texto da aba (o histórico inteiro) para escolher com as
  alças do Android, ou copiar tudo; o voltar fecha esse texto e fica na aba. O que o app copia vai marcado como
  sensível, e a prévia do Android não o mostra.
- **Caixa de texto da IA** (0.3.324). Numa aba com o Claude ou o Codex à vista e a caixa dele na tela, sob as teclas
  fica um campo de texto do próprio Android (`CaixaFixa`, em `compor.tsx`), com o clipe e o Enviar ao lado, como no
  WhatsApp: tocar, segurar, escolher parte ou tudo, escrever por cima, apagar, colar e o menu são os do sistema, com o
  teclado aberto, e o que se escolhe ali é só o que está ali. O Enter quebra a linha; a caixa cresce com o texto até um
  terço do que sobra sobre o teclado e depois rola.
  - **Enviar** cola o texto inteiro na caixa do programa, espera vê-lo nela e só então aperta Enter. O que já estava
    naquela caixa (digitado no computador, ou devolvido por um gancho) nunca vai junto: no Claude, o Ctrl+S dele o
    guarda e o devolve depois do envio; no Codex, que não tem isso, a mensagem fica e a caixa diz por quê. Sem conexão,
    com uma pergunta na tela ou sem resposta do computador, o texto também fica. Vazia, o Enviar aperta Enter na aba.
  - **O que segue direto na aba.** Uma pergunta do programa (os botões, as setas, o Esc, "Type something else"), uma
    janela dele (`/model`), um pedido de senha e o terminal comum não passam pela caixa: ela sai e o teclado volta a ser
    da aba. `/` ou `!`, como primeira letra, também vai direto, para a lista de comandos acompanhar o que se digita, e a
    caixa volta quando o comando acaba. Nenhum botão a esconde (desde a 0.3.330). Com algo escrito, ela não some sozinha.
  - **O rascunho** é de cada aba e fica no aparelho (os 50 últimos, no armazenamento do app, que não vai ao backup):
    volta com a troca de aba, com o app encerrado e sem conexão.
  - A caixa do programa é lida da tela (`caixaDaIa.ts`: entre as réguas do Claude, depois do `›` do Codex; a sugestão
    esmaecida não é texto). Com o teclado aberto numa tela baixa, a aba fica com ao menos dez linhas, e as de cima
    saem da vista: com menos, o Claude deixa de desenhar a caixa.
  - **Uma caixa só** (0.3.327). Com a caixa do celular à mostra, a do programa sai do desenho da aba: a moldura (com o
    nome da conversa), a fileira do esforço, o `❯` ou o `›` e as linhas vazias em volta. O espaço delas volta para a
    conversa, que termina sobre as teclas: no tamanho do celular, a aba ganha tantas linhas quantas saem. Só o desenho
    muda: o programa continua com a caixa dele, e, com a aba à vista no computador, o tamanho dela é o de lá. Fica à
    vista o que não é a caixa: perguntas, menus, a fila, os avisos sobre ela e o que houver escrito embaixo. Ela aparece
    com texto nela enquanto a do celular tem outro, escrito aqui; e sempre que a do celular não está à mostra. Ela
    também não entra em Selecionar tudo, no Copiar nem na rolagem com texto escolhido.
  - **O que está na caixa do programa aparece no campo** (0.3.330), mesmo que a pessoa não o tenha escrito: o que se
    digitou no computador, uma mensagem de outra aba ou um pedido que um gancho devolveu. Vem depois de meio segundo
    parado, com o campo vazio, e segue o de lá até a pessoa mexer nele. O Enviar manda: como está, é só o Enter de lá;
    com mais texto no fim, vai o que falta; mexido no meio, troca o de lá. Apagado no campo, um segundo depois sai de lá;
    enviado no computador, sai do campo. Do texto mais alto que a caixa, e do que o Claude mostra como
    `[Pasted text #1]`, o campo mostra o que está à vista (o fim, depois de "…"), e o Enviar manda inteiro. Ele não é
    guardado no aparelho, para não voltar depois de enviado.
- **Caixa de composição.** Numa aba sem IA, Compor abre sobre ela uma caixa de texto com o teclado do Android
  inteiro (sugestões, ditado e emoji, que o campo do terminal desliga), para textos longos. Enviar cola o texto na aba, como uma colagem, e
  aperta Enter; o branco do fim não vai. Um programa que não recebe colagem (o `sh`, o `dash`: não ligam o bracketed
  paste) receberia um texto de várias linhas linha a linha, cada uma rodando na hora: a caixa avisa e só o manda num
  segundo toque, em Enviar assim mesmo. O voltar fecha a caixa e devolve o terminal; o que estava escrito fica guardado
  por aba, no aparelho. **Anexar arquivo** abre o seletor do Android (o app não pede para ler o
  armazenamento) e manda o arquivo ao computador da aba como o `keep cp` manda: pela mesma conexão SSH, num canal só
  dele, um fluxo tar que o `tar` de lá desempacota ao lado de onde o arquivo vai e que só é posto no lugar quando chegou
  inteiro. Vai para `~/.cache/keep/anexos` (ou `$KEEP_ANEXOS`), pasta só do dono (0700), arquivo 0600, com a hora do
  envio antes do nome e só letras, dígitos, `.`, `_` e `-` nele; um arquivo de mesmo nome é trocado. O caminho de lá
  entra no texto, onde estava o cursor; com a caixa fechada no meio do envio, no fim do que ficou escrito. Até 100 MB
  por arquivo. Um envio que passa 60 s sem andar (a rede congelou) é largado, e a conexão com ele: as abas daquele
  computador voltam por uma nova. A cópia que o app faz do arquivo escolhido (o seletor só empresta o documento) é
  apagada depois do envio, dê certo ou não (também com o computador esquecido no meio, ou com a cópia que falhou), e a
  que sobrar de um app fechado no meio de um envio, quando ele abre de novo.
- **O que foi e o que não foi.** Sobre a barra de teclas, uma faixa diz o arquivo a caminho, o que não foi e por quê
  (a mensagem do computador ou do Android, inteira), e o que outro app compartilhou com o Keep, com Anexar, que o manda
  à aba aberta. Uma falha fica até o × e aparece também na lista do computador e na tela inicial, aonde quer que a
  pessoa tenha ido; o compartilhado espera ali que se abra uma aba. A pasta de anexos é criada pelo próprio envio
  quando não existe.
- **O Enter quebra a linha, e o botão envia** (0.3.315). Digitando direto numa aba em que a lista do computador acha o Claude ou o
  Codex (`ia.programa`), o Enter digitado, no teclado do Android ou num ligado ao celular, vai como ESC CR, que os dois
  leem como linha nova (o Shift+Enter do computador), e quem envia é o Enviar da barra. Com uma pergunta deles na tela
  (a dos botões, abaixo), e numa aba sem IA (o shell, o vim), o Enter segue Enter. A colagem, o Compor e as respostas
  por botão não mudam. A lista se lê a cada 5 s: logo depois de a IA abrir ou fechar, vale o que ela dizia antes.
- **Teclado sem sugestões.** O campo do terminal tem `autocomplete="off"`, que o Chromium passa ao Android como
  `TYPE_TEXT_FLAG_NO_SUGGESTIONS` (o xterm.js não o põe): o teclado não sugere nem compõe palavras sobre o terminal e
  entrega cada tecla como foi digitada. Composta, a palavra chegou trocada ao shell no emulador: uma letra de uma
  palavra anterior entrou na seguinte. O Gboard sugere mesmo assim, e a sugestão tocada chega à aba como a troca da
  palavra (`teclado.ts`): o que o teclado muda no campo, seja como for (escrito, apagado ou composto de novo por cima
  da palavra), vai à aba na hora como a diferença, um DEL por letra que sai (um emoji é uma letra só) e depois o texto
  novo, e o xterm.js não vê os eventos do teclado. Até a 0.3.252 ele cuidava das composições e, na sugestão que o
  Gboard compõe sobre a palavra já escrita, mandava só o que passava do fim antigo do campo: "hello" no lugar de
  "helo" virava "heloo", e "você" no lugar de "voce" não mudava nada. O campo fica com o que está escrito antes do
  cursor da aba: o Backspace tira dele a última letra, e uma tecla da barra, uma seta, o Enter ou a resposta a uma
  pergunta o esvaziam, para o teclado não trocar o que já não está lá. As teclas de um teclado ligado ao celular, que o
  xterm.js manda ele mesmo, não entram no campo.
- **Pinça e tema.** Dois dedos no terminal mudam a fonte, de 8 a 32 px, guardada para aquela aba (acima, "O tamanho
  da aba"): a aba se refaz com mais ou menos colunas, no máximo uma vez a cada 150 ms enquanto os dedos andam, e a
  página nunca é ampliada. A letra da aba vale esteja ela à vista no Mac ou não. A fonte da Aparência é a das abas
  sem pinça, e mudá-la (A−, A+, Padrão) vale para todas, também as pinçadas. O tema segue o
  do Android, na hora, com a aba aberta: escuro, a paleta do Keep Escuro dos outros apps (a do Ghostty, com a letra
  `#fafafa`, as mensagens da pessoa, cor 8 do Claude Code, em verde-limão `#a3e635`, e a letra escurecida sobre ele);
  claro, o Keep Claro (fundo branco e a paleta do GitHub Light). Até a 0.3.266, o escuro era a paleta do xterm.js, e
  as mensagens da pessoa saíam cinza. O cursor é um traço, como no Mac, até um programa pedir outro. A janela, antes de
  a página aparecer, já tem o fundo do tema.
- **Lista viva.** A lista de um computador vem do `keep ls --json` de lá, numa execução só pela conexão SSH (o `keep`
  de lá lê a IA de cada aba pela sessão do Claude e, na falta dela, pela tela, como o app do computador), e se pede de
  novo a cada 5 s enquanto está na tela. Os nomes são os dados no app do computador. O ponto de cada aba tem a cor
  que o Mac dá à aba (`tinta` em `apps/android/src/estado.ts`, como o `dotInk` e o `titleInk` de
  `WorkspaceSidebar.swift`): laranja quando ela espera você (`keep estado --nivel bloqueado`, ou o Claude ou o Codex
  com uma pergunta aberta); no turno, a cor do modo do Claude (`ia.modo` do `keep ls --json`, lido do rodapé da caixa
  como o Mac lê, ou, quando a tela não o mostra, do último que a conversa gravou: o vermelho do bypass, o roxo do
  accept edits, o verde-azulado do plan, o amarelo do auto), senão a
  marca do programa (o laranja do Claude, o verde-azulado do Codex, o âmbar de outro comando); azul cheio quando o
  turno do Claude acabou com trabalho deixado rodando (shells, monitores, agentes, que o trazem de volta ao terminar);
  cinza com o turno encerrado; verde com alguém olhando, um anel azul-acinzentado parada, vazio quando acabou; o que
  a aba disse vem antes da IA dela, menos o «trabalhando» e o «concluído» enquanto o turno roda ou deixou trabalho
  rodando, como no computador. O **nome** da aba vai na mesma cor quando o título dela tem cor
  própria no Mac (esperando você, trabalho deixado rodando, o modo do Claude no turno) e, só aqui, na pausada; o nome
  do workspace, na cor da aba geral; sem cor própria (parada, turno encerrado, programa sem modo), no cinza da lista. O
  estado não aparece em palavra: o cabeçalho traz, como o Mac, um pontinho por outra aba no trabalho, na cor dela, e um
  laranja por outra aba que espera você. Embaixo do nome, o que a aba disse (`keep estado`), senão o nome da pasta
  (a pessoal é `~`; ao leitor de tela, o caminho inteiro). Com um só computador pareado, o cabeçalho da aba não diz o
  nome dele, nem repete o do workspace quando é o da aba. Ao leitor
  de tela o estado segue dito: no cabeçalho, o que chama mais alto de todas as abas (alguma esperando você, senão
  alguma trabalhando, senão trabalho deixado rodando, senão o fim da geral); na aba, no ponto dela ("trabalhando",
  "espera você", "em segundo plano: 1 shell, 1 monitor", "turno encerrado"). O trabalho deixado vem do `keep ls
  --json` (`ia.segundoPlano`, desde a 0.3.243): quando a sessão do Claude anota `shell`, o `keep` de lá lê o que o
  rodapé da caixa conta. Ele segura o workspace como trabalho em andamento, também para o aviso de que terminou.
- **Avisos.** "Avisos das abas", na tela inicial, pede a permissão de notificar (Android 13 e mais novos) e liga um
  serviço em primeiro plano (`specialUse`), com um aviso dele: sem o serviço, com a tela apagada, o Android congela o
  app e fecha as conexões dele. Desde a 0.3.340 a categoria desse aviso nasce desligada (pedido de
  16/12: "não quero mais receber essa notificação"): o Android exige o aviso para o serviço, não que ele apareça, e o
  serviço segue. A categoria antiga, de importância mínima, que o Android subia para baixa e mostrava, é apagada.
  Como o Android pode subir também a nova ao primeiro aviso do serviço, desde a 0.3.341 a tela inicial confere a
  categoria e, se ela não estiver desligada, mostra "Esconder o aviso fixo", que abre o ajuste dela: desligada pela
  pessoa, o Android não a sobe mais (pedido de 17/12: "essa notificação inútil eu não quero mais vê-la"). Desde a
  0.3.342 o app abre esse ajuste sozinho, uma vez, 3 s depois de ligar o serviço com o app na frente, se o aviso
  aparece, e a categoria se chama "Aviso fixo (pode desligar)" (pedido de 18/12: "não quero atraso, faça da melhor
  forma": sem o serviço em primeiro plano, os avisos atrasariam até uns 10 min com o celular parado). Desde a 0.3.244 o app não pergunta: cada computador pareado diz o que muda. O app deixa
  rodando lá, por computador, um `keep ls --json --seguir`, que escreve uma linha (a lista, com as abas gerais) quando
  muda o que os avisos leem (o lugar e o estado de cada aba, o código de saída, o nível do que ela disse, o turno da
  IA; as abas gerais; o daemon) e fica assim por mais uma olhada de 3 s, e a mesma linha de novo a cada 4 min sem
  mudança. Entre uma linha e outra o processador do celular dorme: a linha que chega o acorda, e ele fica acordado
  5 s para lê-la e avisar. Um computador que ficou 10 min calado é seguido de novo do começo; a conexão que caiu é
  refeita em 2 a 16 s. Como os relógios do app não andam com o celular dormindo, um alarme do Android (permitido no
  Doze, que o espaça para 9 min ou mais) acorda o celular a cada 10 min por 30 s, para refazer o que caiu com a rede.
  Um computador com `keep` de antes da 0.3.244 recusa o `--seguir` sem dizer nada e é perguntado como antes, a cada
  15 s (`keep ls --json` e `keep geral`), com o processador acordado enquanto responde; a cada 40 perguntas o app tenta
  o `--seguir` de novo. O `--seguir` que acaba com um código depois de dizer algo (um erro lá) é refeito como a conexão
  que caiu. Cada computador no seu passo: um fora do alcance, cujos endereços levam segundos cada, não atrasa os
  outros, e o que mudou enquanto ele estava fora é novidade quando volta. O celular só toca quando a pessoa tem de
  agir ou recebe o que pediu; o resto vai à aba geral do workspace, lá. Só dois gatilhos enviam avisos de abas:
  - **Espera você.** Pergunta ou autorização do Claude ou do Codex, ou pendência declarada com
    `keep estado --nivel bloqueado`, na aba geral do workspace (o que ela não resolveu e mandou à pessoa) ou numa
    aba de workspace sem aba geral. A pergunta de outra aba vai à aba geral, que responde, e não ao celular. Só a
    espera que dura 90 s avisa: a que o Jev, a geral ou o próprio Keep resolvem antes não chega. Enquanto uma conta
    esse prazo, o app fica acordado e olha de novo ao fim dele, sem esperar a linha seguinte do computador.
  - **Entregou o que você pediu.** A aba geral (ou uma aba de workspace sem ela) confirma
    `keep estado "<link ou caminho>" --nivel concluido`, com um link (`https://…`) ou um arquivo (`/…`, `~/…`,
    `C:\…`) no texto, ao fim do turno. O arquivo ou o link de outra aba vai à geral, que entrega à pessoa o que ela
    pediu: o anfitrião inclui essa instrução no contexto da conversa da aba geral. O fim sem link nem arquivo
    («Workspace concluído») não avisa.

  O "Espera você." sai da gaveta sozinho quando a pergunta é respondida no computador ou a aba some (0.3.326); a
  entrega fica até a pessoa tocar nela ou tirá-la.
  Turno ou comando encerrado, progresso, erro rotineiro e troca de estado sem ação não geram aviso.
  Ociosidade da aba geral sozinha não é confirmação de sucesso. A notificação do serviço não é aviso de aba.
  A primeira olhada não avisa nada. A mesma novidade da mesma aba não se repete em 20 s, e a aba na tela,
  com o app na frente, não avisa. Uma
  notificação por aba, trocada pela seguinte; tocada, abre a aba (com o app aberto, por cima do que estiver na tela, e
  o voltar devolve). Um computador fora do alcance não avisa nada até voltar. Tirar o app dos recentes para o serviço
  e os avisos até o app abrir de novo, quando voltam sozinhos (a chave fica ligada); sair pelo voltar não os para;
  desligar a chave para os dois. A aba aberta que fica 1 min fora da tela (o app atrás de outro, a gaveta por cima)
  solta a conexão dela, para o que ela escreve não manter o celular e o rádio acordados; de volta à tela, ela se
  anexa de novo e a tela vem inteira.
- **O processo acaba com a atividade.** Tirado dos recentes, ou encerrado pelo Android, o app termina o próprio
  processo antes da desmontagem nativa do Tauri: o Tauri não refaz a atividade no mesmo processo (a página aberta
  depois não falaria com o Rust, e o app abriria sem a lista e sem os avisos), e essa desmontagem cai sozinha (um
  mutex usado depois de destruído). A abertura seguinte começa do zero. Nenhuma mudança de configuração refaz a
  atividade (o tema, a rotação, o tamanho da fonte ou da tela, as cores do papel de parede): todas estão no
  manifesto, e a página só se ajusta.
- **Preferências guardadas na hora.** A chave dos avisos, as teclas da barra, a fonte da Aparência e a de cada aba, o
  tema e, por computador, a ordem da lista e os workspaces recolhidos ficam num arquivo do app que o núcleo grava
  antes de responder à página (`preferencias.json`, posto no lugar do anterior inteiro); a página os lê no
  `localStorage` e, ao abrir, põe nele os do arquivo. O Chromium grava o `localStorage` no disco segundos depois de
  uma mudança, e o processo acaba com a atividade: até a 0.3.218, o que se mudou logo antes de tirar o app dos
  recentes se perdia. O app que vem de uma versão sem o arquivo passa a ele o que o `localStorage` tinha.
- **Perguntas da IA.** Com uma pergunta do Claude ou do Codex no pé da aba (uma permissão, a confiança na pasta, uma
  escolha: opções numa lista, uma delas sob o ponteiro `❯` ou `›`, e a dica "Esc to cancel" ou "Enter to confirm" na
  última linha da tela, ou nas duas últimas quando a tela estreita a quebrou, como o `keep` do computador lê), as
  opções viram botões sobre a barra de teclas; a da vez, em
  negrito e contornada, e uma comprida, que a tela estreita quebrou em duas linhas, inteira. Sem números, as opções
  são as linhas alinhadas à do ponteiro: um título colado nelas ou a moldura em volta não vira botão. Uma opção sem
  número que a tela estreita quebrou também vai inteira num botão só (0.3.247, achado no Galaxy com o texto em 22 px:
  "Yes, I trust this folder" virava dois): a linha de baixo é dela quando a primeira palavra não caberia no fim da de
  cima (o Claude deixa vazia a última coluna) e não começa com maiúscula, como começa uma opção. O terminal acima
  mostra o que a pergunta pede: o botão só poupa o teclado.
  - Tocado, ele faz o que uma pessoa faria com as teclas, olhando a tela: leva o ponteiro até a opção, uma seta por
    vez, cada uma depois que a tela mostra a anterior, e só aperta Enter com o ponteiro na opção. Uma linha lida como
    opção sem ser uma (uma opção sem número que a tela quebrou) nunca recebe o Enter, nem a opção ao lado dela; uma
    seta que a tela não mostra em 2 s (a conexão caiu) para a escolha sem Enter.
  - Antes, a pergunta é lida de novo, e não é respondida a que mudou ou sumiu desde que os botões apareceram, a
    desenhada há menos de meio segundo (o segundo toque de um toque duplo, que era para a anterior), nem a já
    respondida cuja tela ainda não mudou (numa conexão lenta, o segundo toque não manda as teclas de novo). A aba
    anexada de novo depois de uma queda mostra a pergunta como nova: um Enter que se perdeu na queda não prende os
    botões.
  - Uma pergunta com qualquer linha embaixo da dica já foi respondida e não vira botão: a saída que veio depois, ou o
    prompt do shell sob uma pergunta que o Claude deixou na tela ao sair (um Enter ali rodaria a linha do shell).
  - A pergunta é a mesma enquanto o título, as opções e as letras acima do título até a régua do diálogo (o comando
    ou o arquivo pedido, e a descrição) não mudam: uma igual para outro comando, logo depois, é outra pergunta, também
    com a mesma descrição, e a escolha que estava no meio para sem Enter. A contagem regressiva do Claude sobre a
    pergunta não a muda, nem quebrada em outra palavra na tela estreita, nem a conversa que segue acima da régua. O
    ponteiro movido, pela pessoa ou pelas setas, é a mesma pergunta: o toque logo depois vale, e a respondida fica.
  - Os botões, ao aparecer, cobrem o alto da tela sem mudar a grade: o terminal mostra o fundo, com as opções e a
    dica, acima deles. Com menos linhas, o Claude Code 2.1.340 refaz a pergunta com menos opções à vista, e os botões
    sumiam e voltavam sem parar, com o toque caindo no terminal.
  - A pergunta é lida na tela e no histórico logo acima dela: o teclado, ao abrir, encolhe o terminal, o topo da tela
    sobe para o histórico sem nada escrito, e a pergunta continua a mesma, também com o título e a primeira opção já
    fora da tela. A dica tem de estar na tela: numa tela em branco não há pergunta, nem a
    que ficou no fim do histórico.
  - A tela que encolhe guarda o que está abaixo do cursor, como a tmux: o topo sobe para o histórico, e o cursor vai
    junto com a linha em que estava. O xterm.js, sozinho, apaga as linhas abaixo do cursor, e o Claude Code 2.1.340
    deixa o cursor na opção sob o ponteiro: a dica sumia quando o teclado abria sobre uma pergunta.
- **Senha pedida pela IA** (0.3.300). Quando a IA de uma aba roda `keep ia senha usar` no computador, o pedido que a
  janela do Mac mostra chega também ao celular, pela linha do `keep ls --json --seguir` (`senhas`): uma notificação
  com a aba, o nome da senha e o comando inteiro, e os botões "Permitir uma vez", "Permitir 15 min nesta aba" (só para
  uma aba) e "Negar"; com o app aberto, a mesma pergunta numa folha sobre a lista. Na tela travada, a notificação só diz
  que há um pedido de senha, sem os botões: o Android pede o desbloqueio antes. A resposta vai assinada pela chave do
  aparelho sobre o pedido inteiro (`keep ia senha decidir`, docs/ia.md); vale a primeira, daqui ou do Mac, e a outra
  some (a janela do Mac fecha; a notificação e a folha saem quando o pedido sai da lista). Sem resposta em 2 minutos,
  fica negado. A senha nunca vem ao celular: só o pedido e a decisão viajam.
- **Controle pelo computador** (0.3.306). O computador pareado que a pessoa escolher lê a tela do celular, a captura,
  toca, desliza, digita e abre apps, como uma pessoa faria, pela Tailscale e sem a depuração do Android: o Claude do
  Mac usa o celular pelo `keep celular`.
  - **Ligar.** Na tela inicial, "Controle pelo computador": a chave do controle mostra o que falta e, a cada toque, faz
    o passo seguinte. O computador escolhido recebe uma chave nova (`keep celular guardar`, pela conexão SSH, de um
    Keep 0.3.306 ou mais novo; o que tinha a anterior perde o controle); o Android pede as notificações e a
    localização precisa ("Durante o uso do app": ele só diz o nome do Wi-Fi assim, e o serviço de Acessibilidade ligado
    conta como uso); por último a pessoa liga "Keep: controle pelo computador" na Acessibilidade, onde o Android diz o
    que ele permite. Num app instalado fora de uma loja, o Android 13 e os seguintes podem chamar isso de
    configuração restrita: nos ajustes do Keep, ⋮ e "Permitir configurações restritas". Os Wi-Fi privados se marcam
    na mesma tela ("Marcar … como privado"), e se tiram dela.
  - **No computador.** `keep celular tela` (a tela em texto: cada janela, e nela cada coisa com nome ou que um toque
    aciona, com o tipo, o estado e o ponto para tocar), `keep celular captura [ARQUIVO.png]`, `tocar X Y`,
    `segurar X Y [MS]`, `deslizar X1 Y1 X2 Y2 [MS]`, `digitar [--trocar] TEXTO` (no campo com o foco), `tecla
    voltar|inicio|recentes|notificacoes|ajustes|enter`, `abrir APP` (pelo nome do lançador ou pelo pacote) e
    `estado`. Cada pedido lê as janelas de novo, sem o que o Android guardou da leitura anterior (Android 13 e mais
    novos, 0.3.327). Saída 4: o celular não respondeu (controle desligado, Wi-Fi fora da lista, Tailscale desligada).
  - **O canal.** Uma conexão TCP por pedido, uma linha JSON em cada sentido: o celular manda um desafio aleatório,
    o computador o pedido com `HMAC-SHA256(chave, "keep-controle/1\n" + desafio + "\n" + pedido)`, e o celular
    responde. Prova errada espera 1 s. Só endereços da Tailscale são atendidos (no APK de depuração, também o do
    próprio aparelho, que só o `adb forward` alcança, para o emulador).
  - **O mínimo.** O serviço lê o conteúdo das janelas, faz gestos e capturas, e mais nada: sem teclas físicas, sem
    exploração por toque, sem digital. Não lê nada sozinho, não grava nada (nem pedido, nem tela, nem texto) e se
    declara `isAccessibilityTool="false"`. Com o celular travado, só lê: o PIN nunca é digitado de lá. O app sai por
    APK no GitHub, fora da Google Play, e o serviço é o mesmo de qualquer APK.
  - **O aviso** (0.3.326). Aberto e sem uso, o controle não põe nada na gaveta: a tela "Controle pelo computador" do app
    diz que ele está aberto, e para quem. Quando o computador lê a tela (`tela`, `captura`) ou age (`tocar`,
    `segurar`, `deslizar`, `digitar`, `tecla`, `abrir`), um aviso sem som, vibração nem pop-up diz que o celular está em
    uso, com "Desligar". Ele é posto uma vez: os pedidos seguintes só adiam a saída dele, 1 min depois do último, e não o
    refazem nem o levam ao topo. O `estado` não põe, não refaz nem prolonga o aviso, e o pedido recusado com o celular
    travado ou a tela apagada também não. O canal que fecha o tira na hora. Com as notificações do app ou as deste aviso
    bloqueadas, o controle não abre; bloqueadas com ele aberto, nenhum pedido lê nem toca.
  - **A depuração do Android** (0.3.379). `keep celular depuracao` liga a depuração USB e, por 2 minutos, a sem fio: o
    tempo de o computador já pareado se conectar pelo adb, também com o celular travado (depois de um reinício, por
    exemplo). Só num Wi-Fi privado, com o app aberto e depois de a pessoa dar ao app, pelo adb, a permissão que ele não
    consegue sozinho: `adb shell pm grant br.ttwwnn.keep android.permission.WRITE_SECURE_SETTINGS`
    (`pm revoke` a tira). Sem ela, o pedido é recusado. Com ela, a depuração USB fica
    ligada enquanto o controle está (0.3.381; `Depuracao.kt`), também com o app fechado: quem o tira do alcance é o
    Tailscale, que fecha com o app. Um **computador** na outra ponta do cabo a desliga na hora, e a sem fio também, antes
    de ele poder ser autorizado na tela; carregador não é computador. Ela volta na próxima abertura do app ou no próximo
    pedido, com o cabo fora. Desligado o controle, as duas se desligam; as Opções do desenvolvedor ficam.
  - **Celular roubado** (0.3.381). `keep celular trancar` trava a tela e desliga a depuração, com o celular travado ou não
    e também sem as notificações.
  - **Desligar.** A chave da tela, o "Desligar" da notificação ou a própria Acessibilidade do Android: o canal fecha
    na hora e o serviço sai da Acessibilidade até a pessoa ligá-lo de novo lá. A chave fica no Keystore e vale de
    novo quando a pessoa religar; "Mandar uma chave nova" troca a do computador.
- **Assistente do celular** (0.3.348; sem tela desde a 0.3.349). O Keep pode ser o assistente digital do Android, e o
  botão do assistente do celular ou do fone Bluetooth leva o que a pessoa fala a um comando do computador pareado, e
  toca no fone o que ele responde. Nada aparece na tela.
  - **Ligar.** No celular: Ajustes > Aplicativos > Aplicativos padrão > Aplicativo de assistente digital > Keep. O
    botão de voz de um fone Bluetooth (o AT+BVRA do HFP) chama o assistente do celular; um fone que tem o próprio
    assistente (Alexa, por exemplo) troca isso no app dele. Na primeira vez, o Android pede o microfone, e o acesso
    aos aparelhos por perto (para responder ao botão do fone). Com outro app que atende o botão do fone, o Android
    pode perguntar qual usar: Keep, "Sempre".
  - **Sem fone** (0.3.382). Segure o ícone do Keep e toque em «Falar com a B-ia», ou arraste-o para a tela inicial. O
    Keep não precisa ser o assistente padrão para isso, e o celular tem de estar destravado.
  - **No computador.** `keep ia assistente` (docs/ia.md) roda o comando posto em `~/.config/keep/assistente` com o
    pedido na entrada e devolve as respostas dele, uma linha JSON por resposta (`{"texto": "...", "voz": true}`, com
    `"audio"` quando a resposta já vem falada), na hora em que ele as escreve, por até 5 minutos. O celular tenta os
    computadores na ordem em que foram pareados: o que não responde, não tem o assistente configurado ou tem um Keep
    sem ele passa o pedido ao seguinte; o primeiro que o roda fica com ele.
  - **Ouvir.** O botão só ouve, também com o celular travado: em português (o reconhecimento de voz do Android), pelo
    microfone do fone quando há um ligado, e manda ao computador o que entendeu, sem toque nenhum. Ao apertar, o
    microfone do fone liga; um segundo depois do toque (ou quando ele abre, no máximo em 3 s), a voz da Bia diz «Oi. Tô
    te ouvindo.», e já ouve no fim dela. Chamada pelo botão de volume
    (o Button Mapper, `flar2.homebutton`; pedido de 23/12, 0.3.386), ela não diz a frase: só um bipe curto. A frase é uma gravação guardada no APK
    (`res/raw/`, sem ida ao computador), como as outras fixas do celular e as das falhas do computador, todas na voz
    dela e sem silêncio no fim, que atrasava o microfone. Desde a 0.3.390 (Android 13 ou mais novo), quem
    abre o microfone é o Keep (`Microfone`), uma vez só por fala, e o som vai ao reconhecedor numa sessão contínua:
    aberto pelo reconhecedor, ele fechava e reabria a cada pausa curta, com um som a cada vez e a perda do que se dizia no meio.
    O reconhecedor que não ouve o som dado volta a abrir o microfone ele mesmo, volta a volta. Nos dois casos os sons
    dele ficam mudos: o volume de mídia fica em zero enquanto o celular ouve. A fala acaba com 3 s sem palavra nova nem voz
    (a voz sozinha, que pode ser barulho, segura por mais 6 s no máximo), ou em 5 minutos (`Fala`, com teste); o que foi
    ouvido vai, mesmo que o reconhecedor diga que não entendeu o fim. Sem palavra nenhuma, ele espera 10 s;
    sem reconhecimento de voz, ou quando ele não entendeu, o celular diz isso. Com a tela apagada, ela
    acende o bastante para o Android deixar o Keep usar o microfone (só um app na frente o usa), mostrando a tela
    travada, e mais nada. Nada que outro app passa ao assistente é enviado: só o que a pessoa disse.
  - **Responder.** Cada resposta toca no fone assim que chega, também com a tela apagada ou travada: o áudio que o
    comando mandou com ela (a voz da assistente dele), ou, sem áudio, a voz do celular (TextToSpeech em português),
    se a resposta tem `voz: true`. As de `voz: false` sem áudio (links, listas) não tocam. Como o som de um assistente:
    a música abaixa. Desde a 0.3.392 (pedido de 24/12), tudo o que ela diz no celular sai no dobro da velocidade, no mesmo tom
    (`Voz.VELOCIDADE`); o áudio do WhatsApp não passa por aqui e segue na velocidade normal. Um serviço em primeiro plano ouve, espera o computador com o processador acordado e toca; o aviso
    dele só diz o que faz, nunca o que foi pedido ou respondido. Sem computador, sem configuração, com o comando que
    falhou ou passou do prazo, o celular diz o que houve.
  - **Conversa seguida** (pedido de 23/12, 0.3.387). Tocada a última resposta de um pedido, o celular volta a ouvir
    sozinho, sem som nenhum, e assim até a pessoa se calar: 6 s sem nada dito (10 até a 0.3.390), ele encerra sem falar nada.
    O comando do computador também a encerra (0.3.391): a resposta `{"texto": "[fim]", "voz": false}` não toca, e o celular
    não volta a ouvir depois das outras. Depois de uma falha, também não volta. A conversa começada com o celular destravado segue se a tela travar
    no meio; a começada com ele travado continua a exigir o fone.
  - **Parar.** Segurar de novo o botão de volume que a chama (0.3.391), dispensar o aviso, ou tocar no «Parar» dele (o Android não deixa dispensá-lo na tela travada, nem antes
    do Android 14), fecha o microfone na hora, descarta o que foi ouvido e cala a fala. O pedido já enviado segue no
    computador e a resposta dele toca, sem voltar a ouvir.
  - **Interromper falando** (0.3.392, pedido de 24/12; Android 13 ou mais novo). O microfone abre por baixo de cada
    resposta, antes de ela tocar, e quem fala por cima a cala em cerca de um segundo; o que disse vai como pedido novo. Sem
    interrupção, a mesma escuta segue no fim da resposta. A voz dela não conta como a da pessoa: a resposta sai como som de
    chamada (no fone Bluetooth, ou no viva-voz sem fone nenhum), que o Android tira do microfone, e o que sobra é comparado com o texto
    da resposta (`Eco`, com teste): só valem duas palavras que não são dela (três no viva-voz), ou uma como «espera» e
    «chega». O microfone não abre por baixo numa ligação, com o celular travado sem fone, nem com um fone sem microfone:
    aí a resposta toca como antes, e a escuta vem depois dela. Enquanto o computador trabalha, ele fica fechado.
  - **Interromper pelo botão.** Um novo toque no botão do fone durante a resposta a cala e ouve de novo; o pedido anterior segue, e as
    respostas dele que faltam tocam quando a pessoa termina de falar, nunca por cima dela.
  - **Tailscale.** Desligado com o app fechado, ele é ligado para a conversa e desligado no fim dela, salvo se o app foi aberto
    nesse meio-tempo. O Android mantém uma VPN só: ligá-lo, na conversa ou ao abrir o Keep, desliga outra que esteja ligada,
    e a pessoa a religa depois. A "VPN sempre ativada" do Tailscale tem de ficar desligada nos ajustes do Android: com ela, ele
    recusa qualquer outra VPN, mesmo com o Tailscale desligado.
  - **Por dentro.** `Assistente.kt`, no processo do app, sem a página e sem o Tauri: a atividade do papel
    `android.app.role.ASSISTANT` (no AOSP, basta uma atividade exportada de `ACTION_ASSIST`; não há
    VoiceInteractionService), de `VOICE_COMMAND` e de `VOICE_SEARCH_HANDS_FREE` (nunca `WEB_SEARCH`), que não desenha
    nada: pede as permissões na primeira vez e, já na frente, passa ao serviço (de microfone) e acaba. O pedido vai
    pelo núcleo (`nucleo/src/assistente.rs`), chamado pelo JNI (`src/assistente.rs`) com os computadores do
    `computadores.json` e a chave do Keystore (`Chaves.kt`). Até a 0.3.348, o assistente tinha um processo próprio
    (`:assistente`) e uma tela; no S25, o computador recusou a chave dele, e ele passou para o processo do app.
- **Responder sem abrir a aba** (desde a 0.3.240). Na lista do computador, a aba que espera você (uma pergunta do
  Claude ou do Codex, ou `keep estado --nivel bloqueado`) tem "Responder" ao lado do ⋯ (desde a 0.3.330, só se há uma
  IA nela: o alerta de um script pinta a linha e não pede resposta), e a notificação "Espera
  você." traz o mesmo botão. Ele abre uma folha por cima da lista: a tela da aba, desenhada como a prévia da paleta
  (o keepd de lá a repinta, com as cores; mais alta e com a letra maior que na paleta, e arrastada para o lado quando
  é mais larga que o celular, para que um comando comprido seja lido até o fim), e, embaixo, as opções da pergunta
  como botões, lidas nesse mesmo retrato: o que se aprova é o que se vê.
  - Tocado, um botão escolhe como os botões sobre a barra de teclas (uma seta por vez, cada uma depois que a tela a
    mostra, e o Enter só com o ponteiro na opção), e as teclas vão pelo `keep enviar` de lá, que entra na aba com o
    tamanho dela: o celular não anexa à aba, que não muda de tamanho.
  - A tela é lida de novo a cada 2 s e antes de cada toque: a pergunta que mudou desde que os botões apareceram não é
    respondida, nem a desenhada há menos de meio segundo. Respondida, a folha fecha; "Abrir a aba" leva à aba, para o
    que a folha não responde.
  - **A confiança na pasta numa tela baixa** (desde a 0.3.333). Sem linhas para a pergunta inteira, o Claude Code 2.1.348
    escreve a pasta embaixo da dica ("Folder: …"): ela faz parte da pergunta, dá o título aos botões, e não a encerra
    como qualquer outra linha ali. Com menos de 10 linhas, ele desenha só a opção do ponteiro: na aba aberta, o teclado
    se recolhe e as opções vêm; na folha, uma linha diz que a tela está baixa e manda abrir a aba.
  - **A espera só declarada** (desde a 0.3.328): a aba que disse esperar você sem pergunta na tela (a aba geral que
    escreveu as perguntas numa mensagem e deu `keep estado --nivel bloqueado`) abre a folha só com as perguntas dessa
    mensagem e as opções, sem o texto em volta (0.3.388, pedido de 23/12; também fica a pergunta numerada que não tem
    opções), e a caixa de texto da IA (a mesma `CaixaFixa`, com um rascunho só da folha). Sem perguntas com opções, a
    folha traz o que a aba disse que espera e a última mensagem do Claude inteira, em texto que rola e se copia. Desde a 0.3.330, cada opção das perguntas dessa mensagem é um botão
    (`perguntasEscritas.ts`: uma lista em que uma opção se diz recomendada), e nada precisa ser escrito: com uma
    pergunta, o toque responde; com mais, toca-se uma opção em cada e o Enviar manda todas ("Pergunta 2, Cor: Azul"), com o que
    se tiver escrito. O mesmo "Responder" aparece dentro da aba, sobre a barra de teclas. Enviar leva o texto à conversa, com as quebras de linha, e aperta Enter,
    sem anexar o celular. A leitura e o envio são do computador (`keep geral espera` e `keep geral responder --espera`,
    em `docs/restauro.md`), que só digita se a espera ainda é a mesma e a caixa do Claude está à vista (trabalhando, ele
    põe a resposta na fila); respondida no computador, a folha diz isso e o texto fica na caixa. Sem conversa do Claude na aba
    (um script, o Codex), a folha mostra o que ela disse e a tela dela, e quem responde abre a aba. Com um `keep` de
    antes da 0.3.328 no computador, a folha fica como era.
  - O "Responder" e o laranja saem quando você manda mensagem à aba, do celular ou do computador: o gancho do Keep no
    Claude tira a espera declarada, sem depender de a aba trocar o estado (`docs/restauro.md`, "Espera declarada").
  - A notificação continua sem o conteúdo da aba, e nada se aprova nela: o "Responder" só abre a folha (com o
    segredo desta instalação, como o toque no aviso) e tira o aviso da gaveta.
- **Trabalho nas abas.** O ⋯ de cada aba e painel da lista, o de cada workspace e o do topo da aba aberta (ou o
  toque longo numa linha) abrem uma folha de ações, por cima de tudo; o voltar a fecha. Tudo é feito no computador:
  pela API do `keep` de lá (`keep api chamar` com a entrada em JSON pela entrada padrão, conferida lá contra o esquema
  do método; o app só chama `aba.nova`, `aba.renomear`, `aba.mover`, `aba.fechar`, `dividir` e `workspace.renomear`,
  e pergunta antes a versão do `keep` de lá, porque um anterior à API leria `api` como o nome de um workspace), ou por
  uma mensagem do protocolo pela ponte, para o que a API não diz: reabrir, flutuar e fechar um workspace inteiro. Nenhuma
  linha de comando nasce do que a página manda.
  - Aba nova (na pasta da aba na tela, se for daquele workspace, senão na da primeira que diz uma), renomear (vazio
    volta ao título; um painel dá nome à aba dele, como no computador), dividir à direita ou abaixo (o painel novo abre
    na tela), flutuar sobre a aba, guardar numa cápsula, mostrar e voltar à divisão (o último painel da divisão não
    flutua: o keepd recusa, e a folha nem oferece), soltar um painel numa aba só dele, juntá-lo a outro painel do mesmo
    workspace (à direita ou abaixo; nunca aos que saíram dele) e mover a aba, com os painéis dela, para outro workspace
    ou um novo (a tela vai junto, com o número novo).
  - Fechar pede confirmação e fecha como o computador fecha: a aba sai da lista e o que roda nela termina daqui a um
    minuto; até lá, **Reabrir** (no aviso que aparece embaixo, ou no fim da lista) a traz de volta como estava, com os
    mesmos números. Fechar o workspace fecha todas as abas dele num grupo só, e Reabrir traz o workspace inteiro. A
    tela de uma aba fechada sai sozinha, de volta à lista. Reabrir traz a última fechada no computador, também a que
    o Mac fechou, como o ⇧⌘T de lá.
  - **Hibernar o workspace** (desde a 0.3.334), na folha dele, logo abaixo de Pausar: o zzz da barra lateral do Mac
    (`keep restauro adormecer --agora W`), sem a pergunta de lá. A aba geral e as abas dele saem da memória, cada uma
    volta quando é aberta, e a que trabalha ou espera você fica; sem nenhuma que hiberne, a folha diz o porquê do
    computador. Na folha da aba, "Hibernar a conversa" (antes "Adormecer a conversa") faz o mesmo para ela.
  - Renomear o workspace grava o nome que os apps de lá mostram (`keep workspace renomear`, no `names.json` de lá); o
    workspace guarda o nome dele, que os comandos usam. **Novo workspace**, no fim da lista, pede o nome e a pasta da
    primeira aba (vazia: a pasta pessoal de lá).
  - A ordem dos workspaces é a da barra lateral do Mac, a mesma pela qual a fila da memória de lá abre (quem está acima
    abre primeiro): a lista vem nela (`keep ls --json`, com `ordemDoApp`) e acompanha o Mac a cada leitura. Arrastar o
    workspace pela alça do cabeçalho, ou Subir e Descer na lista na folha dele, o move lá (`keep workspace mover`, no
    `windows.json` do app do Mac), nunca numa cópia do celular; a lista mostra a mudança na hora e a confirma pela
    resposta do computador. Com duas janelas no Mac, cada workspace fica na sua. Num computador sem o app do Mac
    (Linux, Windows, ou com um `keep` de antes da 0.3.224), a lista vem na ordem do keepd de lá e não se move daqui.
  - Arrastar uma aba ou um painel pela alça da linha dele faz o que a folha faz, sem fechar a lista (`arrasto.ts`, sobre
    o `drag.ts` comum): sobre outro workspace, o cabeçalho ou uma linha dele, Mover para ele (a tela vai junto); sobre
    outra aba do mesmo workspace, ou o cabeçalho que tem a aba geral, Juntar ao lado dela, à direita pela metade
    direita da linha e abaixo pela esquerda; no resto da lista, o painel sai da divisão para uma aba só dele, como
    Soltar. Na linha de destino, a metade em que a aba cai (a direita ou a de baixo) fica tingida, como o app do
    Windows pinta o pouso; o workspace de destino acende o cabeçalho, e embaixo da cópia da linha o app diz o que
    soltar ali faz, sempre inteiro na tela (a cópia levada para a esquerda, para juntar abaixo, passa da borda, e o
    texto fica; 0.3.247); sobre a própria aba, os painéis dela, uma aba que acabou ou fora da lista, soltar não muda nada.
    A alça fica fora do leitor de tela, que segue pela folha.
  - Subir e descer as abas de um workspace fica neste celular, por computador, sobre a ordem do keepd, pelo número
    delas, que vale só para o keepd que o deu (um reinício de lá esquece essa ordem).
  - Na lista, cada aba vem com os painéis dela embaixo, cada um sob o painel de onde saiu, e o painel flutuante diz
    "flutua" ou "guardado". Os painéis da aba geral vêm logo abaixo do cabeçalho.
  - O título de cada aba vem com o número dela (0.3.252), o mesmo do `keep ver --aba N` e o que o Claude cita: na
    lista, no título da tela, na paleta e nas folhas. É só desenhado: o nome, o Renomear e a busca da paleta seguem
    sem ele. A aba geral vai sem número (0.3.272): ela é o workspace, e o cabeçalho e o título da tela dizem só o nome
    dele.
- **Os painéis da aba.** A aba aberta mostra os painéis dela como o computador os desenha (`packages/ui/panes.ts`,
  a mesma árvore do app do Windows, porto do `PaneTree` do Mac): o `keep ls --json` de lá diz de que lado cada painel
  saiu (`direcao`; de um `keep` mais antigo, à direita). No celular, uma faixa sobre o terminal lista os painéis da aba
  (os flutuantes e os guardados marcados), e o toque passa o teclado ao escolhido; embaixo fica um painel da divisão
  (o que tem o teclado, ou aquele em que ele esteve por último), e os flutuantes ficam por cima dele, como na largura
  (desde a 0.3.238; antes, só o painel com o teclado, e os flutuantes apenas na faixa). Com largura
  (tablet, celular deitado ou dobrável aberto), a divisão aparece inteira, lado a lado ou um sobre o outro, cada painel
  um terminal anexado ao mesmo tempo, no tamanho dele; a divisória se move com o dedo (a fração fica nesta tela,
  enquanto a aba está aberta, como no computador). O painel flutuante fica por cima, na fração da aba que o keepd
  guarda: a barra dele o move, o canto o redimensiona (o keepd guarda o quadro ao soltar), e os botões o guardam numa
  cápsula ou o devolvem à divisão; a cápsula, ao pé da aba, o mostra de novo. O painel com o teclado é o único com a
  barra de teclas, os botões das perguntas, a caixa de composição e o texto para copiar; os outros ficam mais calmos.
- **Paleta e busca.** A lupa no topo (da lista, ou da aba aberta) abre a paleta, por cima de tudo: o que se digita
  acha, sem acento nem caixa, os comandos (os da aba na tela só com uma nela: buscar neste painel, dividir, flutuar,
  guardar, voltar à divisão, renomear, aba nova, fechar; e buscar em todas as abas, reabrir, novo workspace, voltar e
  avançar e as teclas da barra), as abas do computador (as visitadas por último primeiro) e as pastas em que as abas
  dele trabalham (uma aba nova lá). Desde a 0.3.239, também as pastas que o zoxide de lá conhece (`keep pastas`, o
  leitor do seletor do Windows, em `crates/keep-conversa`; as mais visitadas primeiro), cada uma aberta como o
  computador a abre: um workspace com o nome dela, nela (a que tem o nome de um workspace de lá fica de fora, como
  lá). E a aba em que a paleta está (a primeira que o texto acha, ou a das setas de um teclado ligado) mostra a sua
  tela embaixo do campo, com as cores, como a prévia ao lado da lista do computador: o keepd de lá a manda como
  repintaria um terminal (`ClientMsg::PreviewVt`, pela ponte), um terminal que só se olha a desenha na grade da aba, e
  a última linha escrita fica à vista (`packages/ui/preview.ts`, que era do Windows). **Buscar em todas as abas** pergunta ao keepd de lá (`ClientMsg::Search`, pela
  ponte) pela tela e pelo histórico de cada aba, quando o dedo para de digitar; cada linha achada, com o trecho
  marcado, abre a aba dela, rolada até a linha e com a linha marcada por um instante (a mesma localização do app do
  Windows, contada a partir da linha mais nova: `packages/ui/hits.ts` e `reveal.ts`). **Buscar neste painel** (também
  a tecla "Buscar" da barra) põe uma barra de busca sobre o painel com o teclado: o que se digita é marcado na tela e
  no histórico, ↓ e Enter vão ao seguinte, ↑ ao anterior, e o voltar a fecha.
- **Modo de cópia por toque.** "Modo de cópia" na paleta, ou a tecla "Seleção" da barra: o modo de cópia do
  computador (o do vim, `packages/ui/copyMode.ts`, provado pelos casos comuns com o Mac) sobre o painel com o teclado,
  com um cursor e a seleção desenhados por cima do terminal. Um toque no terminal põe o cursor na célula que tocou; no
  lugar da barra de teclas, as teclas do modo: as setas, palavra seguinte e anterior, começo e fim da linha, uma tela
  acima e abaixo, Seleção, Linhas e Bloco, Copiar (o trecho vai para a área de transferência do Android, marcado como
  sensível) e Sair. Um teclado ligado ao celular usa as teclas do vim direto. Nenhuma tecla chega ao programa da aba
  enquanto o modo está ligado, e o voltar do Android sai dele. O teclado do Android sai enquanto o modo está ligado e
  volta na saída, se estava na tela (desde a 0.3.267). O que a aba escreve enquanto há texto escolhido espera e entra
  na saída: o texto fica onde foi escolhido.
  - **Escolher como no WhatsApp** (desde a 0.3.271; da 0.3.237 à 0.3.270, o dedo segurado escolhia letra a letra a
    partir de onde parou, sem alças, com as teclas do vim no lugar da barra): o dedo parado no texto por meio segundo
    escolhe a palavra sob ele (o que fica entre espaços e `()[]{}',"`, como no clique duplo do xterm.js: um caminho ou
    um endereço inteiros, sem o ponto que fecha a frase), com uma alça em cada ponta e, sobre o trecho, uma barra com
    Copiar e Selecionar tudo (o histórico inteiro); sem uma ponta do trecho à vista, a barra fica no alto do que está à
    vista (na grade do Mac, a parte para onde a tela foi rolada). Movido sem soltar, o dedo estende o trecho a partir da
    palavra; cada alça arrastada leva a sua ponta, e o dedo fica um pouco abaixo da letra, para não a esconder. Perto da
    borda de cima ou de baixo do que está à vista (uma linha, ao menos 24 px; na grade do Mac, a parte à vista) ou além
    dela, a tela rola enquanto o dedo fica lá, como no WhatsApp: uma linha a cada 80 ms ao entrar na borda, mais
    quanto mais perto dela e além dela, até seis; a grade do Mac rola primeiro, depois o histórico, e o trecho cresce
    junto. Solto o dedo, para. O que a aba escreve enquanto há texto escolhido espera o texto ser largado, também a
    tela inteira que volta quando o computador não acompanhou o celular no meio de uma resposta longa: a seleção fica,
    e a tela não volta ao fim. Um toque fora do trecho, o voltar, uma tecla da barra ou uma colagem largam o texto; a
    tela fica onde estava.
  - **A conversa inteira da IA** (0.3.324): o Claude desenha na tela alternativa, que não tem histórico, e até a 0.3.322
    o dedo na borda não rolava nada. Agora a borda (e o dedo que arrasta com texto escolhido) gira a roda do mouse, que o
    programa já entende, e cada tela que ele desenha é juntada às linhas já conhecidas pelo trecho que as duas têm em
    comum (`costura.ts`): o trecho cresce para cima e para baixo pelo que saiu da tela, e o Copiar o traz inteiro, sem
    linha repetida nem faltando. O que o programa põe por cima da conversa (a mensagem presa no alto, "Jump to bottom",
    o aviso sobre a caixa) não entra: a linha coberta é lida quando aparece descoberta, e o dedo não a alcança antes.
    Uma tela que não encaixa na anterior não é juntada. Selecionar tudo, na barra do trecho, pega as linhas conhecidas.
    A barra de teclas continua no lugar (o Copiar dela copia o trecho; Seleção troca para as teclas do modo); o teclado
    sai enquanto há texto escolhido e volta depois, se estava na tela (o toque longo do Chromium tira o foco do campo de
    qualquer jeito, pela lógica de foco do mouse sobre o que está sob o dedo). O dedo que se move antes do meio segundo
    rola o histórico, como sempre, e o toque rápido num caminho ainda abre a folha dele. O toque longo é também o menu
    de contexto do Android, que o app recusa no terminal: até a 0.3.266, o xterm.js respondia a ele pondo o campo dele
    sob o dedo e selecionando-o, e o teclado abria por cima do modo de cópia, com a seleção do próprio Android. O foco e
    o mouse que o xterm.js relata sozinho a um programa que os pediu (o Claude Code liga os dois) não são digitação e
    não largam o texto: até a 0.3.275, o toque longo do Chromium move o foco e o mouse, e a palavra sumia uns 150 ms
    depois de aparecer.
- **Arquivos da conversa.** "Arquivos da conversa", na paleta ou na folha de uma aba em que roda um Claude Code ou
  (desde a 0.3.209) um Codex: o `keep` de lá lê a transcrição da conversa (a do Codex, achada pelo nome que a linha de
  status dele dá à conversa, como os apps a acham: `keep_ia::tela::conversa_do_codex` e `keep_conversa::codex_source`) (`keep aba arquivos`, o mesmo leitor do painel de arquivos dos apps,
  agora no núcleo: `crates/keep-conversa`) e diz os arquivos que a conversa fez para a pessoa, os que a pessoa mandou
  e os Downloads do computador, com o tamanho e a data. Tocado, um arquivo oferece pôr o caminho dele na aba (como
  soltar o arquivo no terminal do computador; entre aspas quando o shell leria algo nele) ou copiá-lo; uma imagem
  vem do computador e aparece na folha (0.3.350). Um toque no `[Image #N]` que o Claude Code escreve na aba (sem
  arquivo por trás desde o 2.1) abre a folha na imagem de número N da conversa, a mais nova quando o número se repete
  (o Claude Code recomeça do 1 ao retomar a conversa: o leitor grava "Imagem 1", "Imagem 1 (2)"…). Desde a 0.3.359, o
  toque vale também no rótulo quebrado entre duas linhas, no que vem sem número (`[Image]`, `[Image sent to Claude]`: o
  `[Image #N]` mais perto nas seis linhas de cima, como no Mac) e na moldura que o Claude Code 2.1.354 desenha embaixo
  do rótulo; a aba diz que está buscando a imagem, e diz quando não a acha. Desde a 0.3.406, a moldura mostra a imagem,
  como no computador: o xterm.js pula o protocolo de imagens do Kitty, e a página lê a miniatura do que chega à aba e a
  desenha nas células dela (`apps/android/src/miniaturas.ts`), junto do texto quando ele rola ou flui; a mais larga que
  o celular aparece menor, inteira. Só o que o programa manda: numa aba sem miniaturas no computador (um Codex, um
  `keepd` anterior à 0.3.360), segue o rótulo. A imagem mandada com a IA trabalhando fica na transcrição num anexo (`queued_command`), que o leitor do
  computador passou a ler na mesma versão.
- **Voltar e avançar** (na paleta): pelos lugares em que o teclado esteve, abas e painéis, como num navegador e como
  o ⌥⌘[ e o ⌥⌘] do Mac (`packages/ui/focusHistory.ts`, a mesma regra, provada pelos casos comuns com o Mac); o que
  fechou é pulado. O voltar do Android segue sendo o das telas.
- **Renomear um computador**, na tela dele, acima de Esquecer, dá a ele outro nome só neste celular: na lista, nos
  títulos e nos avisos, e mostra com que usuário e endereço o celular entra. O nome do computador, os endereços, a chave do host e a senha selada ficam como estavam, o
  computador fica no mesmo lugar da lista e pareá-lo de novo mantém o nome dado. Vazio, volta o nome dele (0.3.254).
- **Esquecer um computador** apaga o registro dele no celular. A chave do celular continua no `authorized_keys` de lá
  até a linha que termina em `keep-aparelho:<nome do aparelho>` sair; o app diz isso ao esquecer.
- **Código.** `apps/android/src-tauri/nucleo` (parear, conectar, listar, anexar, reconectar, enviar arquivos, as
  novidades das abas em `vigia.rs` e o trabalho nas abas em `trabalho.rs`; sem Tauri, testado no Mac),
  `apps/android/src-tauri/src` (os comandos da página, o vigia dos avisos, e o Keystore e as notificações pelo plugin
  Kotlin `AparelhoPlugin`, com o serviço em `VigiaServico`) e `apps/android/src` (a página: Preact e xterm.js; as
  ações em `operacoes.ts` e `trabalho.tsx`).

## Fatias

1. **Parear e conectar**: `keep host parear` e `aceitar-aparelho`; o app lê o QR, guarda a chave no Keystore e confere
   a do host; lista workspaces e abas; abre uma aba com a tela viva, o teclado e a reconexão.
2. **Uso no celular**: barra de teclas configurável (Esc, Tab, Ctrl, Alt, setas, |, ~, /), joystick de setas, copiar
   e colar, zoom por pinça, tema claro e escuro (0.3.150); e, na 2b, a caixa de composição para prompts longos, com
   anexo (foto ou arquivo enviado como o `keep cp` envia, e o caminho posto no texto) (0.3.156).
3. **Estado e avisos**: o estado de cada aba na lista (Claude ou Codex trabalhando, esperando você, concluído; `keep
   estado`) e a notificação do Android quando uma aba termina ou espera por você, com o app em segundo plano (serviço
   em primeiro plano); tocar abre a aba (3a, 0.3.157). Na 3b, as opções de uma pergunta do Claude ou do Codex como
   botões sobre a barra (0.3.159). Na 3c, o processo acaba com a atividade, e o app aberto de novo depois de tirado
   dos recentes não fica sem a lista e sem os avisos; nenhuma mudança de configuração (a fonte, o tamanho da tela)
   refaz a atividade (0.3.163).
4. **Base responsiva** (0.3.178): Windows e Android usam a moldura, a barra lateral e a área do terminal de
   `packages/ui`. No celular, a lista vira gaveta sobre a aba já aberta. Pode alternar de aba dentro da gaveta.
   Toque no nome do workspace para recolher ou expandir suas abas. O aparelho lembra a escolha por computador e
   workspace, inclusive ao reabrir o app. Recolher não fecha a aba que estiver rodando.
   Enquanto ela cobre o terminal, a sessão fica anexada, mas o celular não vota no tamanho da aba. Ao alargar a
   tela, a barra fica ao lado do terminal. Pareamento, atalhos da barra, composição e avisos continuam na casca
   Android.
5. **Aba geral e leitura no celular** (0.3.185). O cabeçalho abre a aba principal indicada por `keep geral`,
   sem repeti-la na lista. A seta recolhe só as outras abas, sem mudar a sessão selecionada. O cabeçalho mostra
   o estado do workspace inteiro desde a 0.3.285 (até ela, o da geral: "turno encerrado" com outras abas no
   trabalho). Se o anfitrião não indicar uma aba geral válida, o título continua recolhendo a lista e todas as
   abas permanecem acessíveis.

   No macOS o cabeçalho usa a fonte do Ghostty e os títulos comuns usam a fonte de interface do sistema.
   O Windows usa Segoe UI nos títulos comuns e Cascadia Mono como primeira opção do cabeçalho e do terminal.
   No Android, desde a 0.3.267, as fontes são as do próprio celular: a de interface (`system-ui`) no cabeçalho, nos
   títulos, na lista e nas folhas, e a monoespaçada (`monospace`) no xterm, na prévia da aba e no texto para copiar.
   Até a 0.3.266, a Cascadia Mono, embarcada no APK, servia a todos.
   O fator de altura das linhas é **1,38** no xterm e **1,45** no restante da interface. O xterm mede a fonte
   carregada antes de abrir a sessão. A pinça altera o tamanho da fonte, e o ajuste da grade envia ao PTY as
   novas linhas e colunas, descontado o espaço da barra de rolagem. O roteiro de depuração no emulador, que confere
   a fonte carregada, a entrelinha e a grade do PTY antes e depois da pinça, passou inteiro na 0.3.186.
6. **Trabalho nas abas, parte 1** (0.3.188): criar, renomear, dividir, flutuar, guardar, soltar, juntar, mover,
   fechar e reabrir abas, painéis e workspaces, e a ordem da lista neste celular (acima, "Trabalho nas abas"). O
   `keep` ganhou `keep workspace renomear` e os nomes dos workspaces no `keep ls --json`. Ficam para as próximas partes
   da fatia B: os painéis desenhados lado a lado e por cima da aba, a busca, a paleta, o histórico de foco, o modo de
   cópia por toque e os arquivos da conversa.
7. **Trabalho nas abas, parte 2** (0.3.191): os painéis da aba desenhados como no computador (acima, "Os painéis
   da aba"): a faixa de painéis no celular, a divisão inteira na largura, o flutuante por cima e a cápsula ao pé. A
   árvore de painéis do app do Windows foi para `packages/ui/panes.ts`, usada pelos dois. O `keep ls --json` diz o
   lado de cada painel (`direcao`). E a paleta, a busca neste painel e em todas as abas, e o voltar e avançar pelo
   histórico de foco (acima, "Paleta e busca"). Ficam para a parte 3: o modo de cópia por toque e os arquivos da
   conversa.
8. **Trabalho nas abas, parte 3** (0.3.192): o modo de cópia por toque e os arquivos da conversa (acima). O modo de
   cópia do app do Windows (o modelo e a vista) foi para `packages/ui`, e o leitor dos arquivos da conversa, do app do
   Windows para o núcleo (`crates/keep-conversa`), usado pelo Windows e por `keep aba arquivos`. A fatia B termina
   aqui; o que ficou de fora está na matriz e abaixo.
9. **Folhas, parte 1** (0.3.193): **Senhas para a IA** e **E-mail para a IA**, pela paleta, as do computador. O app
   pergunta ao `keep ia senha|email` de lá pela mesma conexão, como os apps do computador perguntam ao deles: uma
   pergunta de uma lista curta (listar, guardar, apagar; e, no e-mail, ligar, desligar, padrão e testar), as palavras
   entre aspas, e a senha só pela entrada padrão, nunca numa palavra; o que a IA faz com elas (`senha usar`,
   `email enviar`) o celular não pede. Apagar pede confirmação, e a tela fica fora das capturas enquanto a folha está
   aberta (a proteção agora é contada: a folha, o código de parear e o pedido de senha de uma aba não a desligam um
   pelo outro). A lógica das duas folhas do app do Windows foi para `packages/ui` (`passwords.ts`, `email.ts`, e a
   resposta do núcleo em `core.ts`).
10. **Folhas, parte 2** (0.3.194): **Aparelhos e servidores**, pela paleta, os do computador. Os aparelhos pareados com
   ele (`keep host aparelhos`: o nome e a impressão digital da chave de cada um, lidos das linhas que o pareamento
   escreveu no `authorized_keys`), este marcado; outro se revoga com confirmação (`keep host revogar <impressão>`: sai
   só a linha da chave dele, mesmo com outro aparelho de mesmo nome). E os servidores que o computador alcança por ssh
   (`keep host ls`, `add`, `rm`, que agora respondem em JSON). Os testes usam o `authorized_keys` e o `hosts.json` deles
   (`KEEP_AUTHORIZED_KEYS`, `XDG_CONFIG_HOME` no sshd de teste), nunca os seus.
11. **Folhas, parte 3** (0.3.195): **arquivos do celular e do computador**. Na caixa de composição, Anexar arquivos
   escolhe vários de uma vez, e Câmera tira a foto ali mesmo (pelo app de câmera do celular; a permissão é pedida na
   primeira vez). Um arquivo que outro app compartilha com o Keep ("Compartilhar") espera a caixa de uma aba, que o
   anexa com um toque (Anexar o recebido). E um arquivo da conversa (a folha Arquivos da conversa) vem ao celular para
   abrir no app que a pessoa escolher, ou para compartilhar: o celular o lê lá por um script fixo, com o caminho entre
   aspas e o mesmo limite de 100 MB do envio.
   Os Downloads, os Documentos e a Mesa do Mac o macOS não deixa o SSH ler; o script então pede o arquivo ao app do
   Keep, que lê essas pastas (`keep ia arquivo`: o servidor que o app mantém, o de `keep ia senha aprovar`, copia o
   arquivo na pasta temporária só para quem veio pelo SSH, e a cópia sai e é apagada). Com o app fechado, ou outra
   pasta que o Mac não deixa ler, a mensagem diz que o Mac recusou a leitura (permissão), sem falar de tamanho
   (0.3.311). A lista dos Downloads da folha vem do mesmo jeito: o SSH não lista a pasta, e o app dá os nomes
   (`{"downloads": true}`, também só pelo SSH), cada um visto pelo SSH (0.3.313), os mais novos primeiro (0.3.314).
   O Acesso Total ao Disco do sshd fica como a pessoa o deixou.
12. **Folhas, parte 4** (0.3.196): **Parear outro aparelho**, na folha Aparelhos e servidores, como a folha "Parear o
   celular" do Mac. O computador gera o código de uso único (`keep host parear --pela-janela`, pelo sshd e pelos
   endereços que este celular usa, sem permissão de encaminhar portas), e o celular o mostra em QR e em texto, com a
   validade e a impressão digital do computador, fora das capturas de tela. O código vale enquanto a folha o mostra:
   Gerar outro retira o anterior antes de pedir o novo, e fechar a folha (ou perder a conexão) o retira lá. Quando o
   outro aparelho o usa, a folha diz "Pareado" e a lista já traz o aparelho novo. Os testes leem a chave de host do
   sshd de teste por `KEEP_CHAVE_DO_HOST`, como o `authorized_keys` por `KEEP_AUTHORIZED_KEYS`.
13. **Rodapé, parte 1** (0.3.197): sob a lista do computador, o **rodapé** como o dos apps do computador: a memória
   RAM em uso lá (`keep restauro memoria`: o usado de quanto, âmbar de 75%, vermelho de 90%, e o aperto que o núcleo
   vê) e o **consumo de IA** de cada conta (`keep ia uso --cache`: IA·N, o plano, as janelas de 5 horas e da semana com
   o quanto e quando reiniciam, desligada, no limite). Só leitura, relido a cada 30 s com a lista na tela, e a memória
   a cada 5 s; o celular nunca pede uma medição nova. O usado é o `usado` do núcleo (0.3.218), a soma do medidor do app
   do Mac (memória de apps, fixa e comprimida): o total menos a disponível, que o celular mostrava antes, conta as
   páginas inativas como livres, e no macOS ele quase não se move enquanto a barra do Mac sobe ou desce. As regras de dizer o uso são as do Windows, agora em `packages/ui/usage.ts`.
   Desde 10/12/2026 o consumo é relido a cada 10 s (o `--cache` não vai à rede), e cada leitura diz a idade: a
   RAM "lida agora" ou "lida há 12 s" ao lado do título, cada conta "medido há 3 min" (a hora da medição no
   computador). A leitura que falha mantém a anterior, com a idade crescendo, e diz o motivo ("sem leitura nova: …").
14. **Rodapé, parte 2** (0.3.198): os **interruptores** do rodapé, como os do computador. Cada conta se liga e desliga
   (`keep ia ordem ligar|desligar`), a do Claude também no Fable (`--fable`), e sobe ou desce na ordem (`keep ia ordem
   mover`); as skills (Jev, Ponytail, PR Agent, Impeccable, Segurança, Engenharia, as instaladas lá) se ligam e
   desligam (`keep ia automacao`); e o saldo do Jev aparece como lá foi medido (`keep ia jev --cache`). O núcleo do app
   só deixa passar essas formas, com a chave da conta e o nome da skill conferidos; o que o computador recusa, o rodapé
   diz.
15. **IA da aba** (0.3.201): na folha de ações de uma aba com IA, a conta em que a conversa roda (`keep ia abas`:
   IA·N, ou seguindo a ordem de prioridade) e a troca para outra conta ligada ou para a ordem (`keep ia trocar`),
   sempre perguntada antes; se a aba está trabalhando, o celular pergunta de novo antes de interromper. A conversa
   também adormece e acorda (`keep restauro adormecer --agora`, `acordar`) pelas regras do computador, que diz por que
   não adormeceu (sem Claude na aba, trabalhando); a que dorme acorda sozinha quando a aba aparece na tela (`keep`
   0.3.332 ou mais novo no computador, sem APK novo) e, enquanto está nela, não adormece sozinha
   (0.3.335), e a aba geral, nunca (0.3.336, `docs/restauro.md`). O núcleo do app só deixa passar essas formas, com o workspace, o
   número da aba e a chave da conta conferidos.
16. **Personalização, parte 1** (0.3.204): a tela **Aparência** (na tela inicial e na paleta). O tema do terminal sai
   do catálogo dos computadores (os temas do Ghostty, os mesmos do app do Windows, agora em `packages/ui/themes`),
   com busca por palavras sem caixa nem acento, ou fica o claro ou o escuro do celular; o tamanho do texto muda por
   A−, A+ e Padrão, além da pinça. A escolha fica no celular e chega na hora aos terminais abertos.
17. **Personalização, parte 2** (0.3.205): um **teclado físico** ligado ao celular usa as teclas padrão do app do
   Windows para os comandos que a paleta do celular tem (dividir, flutuar, guardar, modo de cópia, voltar e avançar,
   nova aba, novo workspace, reabrir, Aparência, texto maior e menor), lidas da mesma tabela que o Mac, o núcleo e o
   Windows seguem (`packages/ui/atalhos.cases.json`); Ctrl+Shift+Alt+P abre a paleta e F2 renomeia. E o rodapé diz o
   que há de errado no `config.lua` do computador, nas palavras do `keep lua conferir`.
18. **Personalização, parte 3** (0.3.206): a **vista rápida** do celular. Um toque longo no ícone do Keep mostra as
   abas abertas por último (até quatro, a última primeiro), e cada atalho leva direto à sua aba, pelo mesmo caminho
   da notificação (com o segredo desta instalação, que nenhum outro app tem). Duas vistas do Keep ao mesmo tempo
   ficam de fora: o Android divide a tela entre apps, e o app é uma atividade só, com uma WebView.
19. **Preferências guardadas na hora** (0.3.236): a chave dos avisos, as teclas da barra, a fonte, o tema e a ordem
   e os workspaces recolhidos de cada computador vão para um arquivo que o núcleo grava antes de responder (acima,
   "Preferências guardadas na hora"), e a página os recoloca no `localStorage` ao abrir: tirar o app dos recentes logo
   depois de mudar algo não perde mais a mudança.
20. **Arrastar para escolher** (0.3.237): o dedo segurado no terminal liga o modo de cópia e escolhe, movido, o
   trecho até onde está, com a tela rolando na borda (acima, "Arrastar para escolher"). As funções do arrasto ficam no
   modo de cópia comum (`packages/ui/copyModeView.ts`: `holdAt`, `dragTo`, `rollHeld`).
21. **Flutuantes no celular** (0.3.238): na tela estreita, os painéis flutuantes ficam por cima de um painel da
   divisão, onde o keepd os guarda, com a barra que os move, o canto que os redimensiona e os botões (acima, "Os
   painéis da aba"). A busca no painel e o modo de cópia já eram desenhados por cima do terminal desde as partes 2 e 3
   da fatia B.
22. **Paleta: prévia e pastas do zoxide** (0.3.239): a aba em que a paleta está mostra a tela dela, com as cores
   (acima, "Paleta e busca"), e as pastas que o zoxide do computador conhece abrem um workspace nelas, pelo
   `keep pastas`, método novo da API (o leitor do zoxide do app do Windows, movido para `crates/keep-conversa`).
23. **Responder sem abrir a aba** (0.3.240): "Responder" na linha da aba que espera e na notificação abre uma folha
   com a tela da aba e as opções da pergunta, lidas no mesmo retrato (acima, "Responder sem abrir a aba"); as teclas
   vão pelo `keep enviar` de lá, sem anexar o celular à aba.
24. **As perguntas de verdade** (só o teste): o roteiro do emulador abre na aba o Claude Code e o Codex deste Mac, com o
   ambiente limpo e uma configuração do teste, e responde às perguntas deles pelos botões (abaixo, "Testes").
25. **Um APK para todo celular** (0.3.241): a biblioteca do app também para `armeabi-v7a` e `x86_64`, e a de 64 bits
   alinhada a 16 KB, no arquivo e no zip (abaixo, "Compilar e instalar"), conferidas pelo `tools/android-abis.sh`.
   Desde a 0.3.262, só `arm64-v8a` (item 34).
26. **Servidor que só aceita senha** (0.3.242): o pareamento pela senha da conta (acima, "Parear") e a senha selada
   pelo Keystore (acima, "Segurança"), com a nova pedida na lista quando a guardada é recusada ou não abre.
27. **O trabalho que o turno deixou rodando** (0.3.243): o `keep ls --json` diz, no `ia`, o que o rodapé do Claude
   conta quando o turno acabou com shells, monitores ou agentes rodando (`segundoPlano`), e a lista mostra a aba em
   azul, "em segundo plano", como o Mac (acima, "Lista viva").
28. **Avisos sem consulta** (0.3.244): o `keep ls --json --seguir` do computador diz o que muda, o celular dorme entre
   as linhas (sem a trava permanente do processador), um alarme refaz o que caiu, e a aba aberta fora da tela solta a
   conexão (acima, "Avisos").
29. **Arrastar abas e painéis** (0.3.245): a alça de cada linha leva a aba ou o painel a outro workspace, para junto
   de outra aba do mesmo workspace ou para fora da divisão, pelo `aba.mover` da API, como a folha (acima, "Trabalho
   nas abas").
30. **A sugestão do Gboard composta sobre a palavra** (0.3.253) troca a palavra na aba (acima, "Teclado sem
   sugestões").
31. **Pinça e nome do computador** (0.3.254): a pinça muda a fonte também na aba que o computador mostra, sem ampliar
   a página nem redimensionar a aba a cada quadro (acima, "Pinça e tema" e "O tamanho da aba"); e cada computador pode
   ter outro nome neste celular (acima, "Renomear um computador").
32. **Anexo pela barra e a aba na largura do celular** (0.3.257): o clipe na barra de teclas, a imagem colada como
   arquivo, a faixa com o motivo de cada envio que falha (acima, "Barra de teclas", "Copiar e colar" e "O que foi e o
   que não foi"); a aba no tamanho do celular com o Mac parado, e a do Mac, quando ele está em uso, desenhada inteira
   na largura do celular, sem faixa preta (acima, "O tamanho da aba"); com a fonte do Android maior que 1, o
   terminal mede a letra no tamanho que a página a desenha, e as letras não se sobrepõem.
33. **O celular sempre cabe** (0.3.261): enquanto o celular olha a aba, ela tem a largura dele, também com o Mac em
   uso e com a janela do Mac na mesma aba; a aba volta ao tamanho do Mac quando o celular sai dela, apaga a tela ou
   vai para trás (acima, "O tamanho da aba"). A mudança é do `keep` do Mac: vale com ele atualizado, com o mesmo app.
34. **Só `arm64-v8a`** (0.3.262): o APK deixa de levar `armeabi-v7a` (celulares antigos de 32 bits) e `x86_64` (o
   emulador dos PCs com Intel ou AMD); os testes rodam no emulador `arm64-v8a` dos Macs com Apple Silicon.
35. **A janela do Mac nunca muda** (0.3.266): no lugar do item 33, a aba que uma janela do Mac mostra fica com o
   tamanho dela, e o celular a desenha inteira na largura dele (acima, "O tamanho da aba"). A mudança é do `keep` do
   Mac: vale com ele atualizado, com o mesmo app.
36. **O terminal como o do Mac** (0.3.267): o toque longo abre o modo de cópia sem o teclado nem a seleção do
   Android, e o teclado sai enquanto o modo está ligado (acima, "Modo de cópia por toque"); o cursor é um traço; as
   fontes são as do celular; e o tema escuro tem a paleta do Keep Escuro, com as mensagens da pessoa em verde-limão
   (acima, "Pinça e tema" e "Fatias", item 5).
37. **A pinça igual em todas as abas** (0.3.269): na aba que uma janela do Mac mostra, a letra ampliada quebrava as
   linhas do Mac na largura do celular em vez de passar da borda direita, sem mudar a janela do Mac. Desfeito no
   item 38.
38. **A letra de cada aba** (0.3.270): a pinça muda só a aba em que foi feita, e a aba volta com a letra em que ficou
   (na grade do Mac, a do que cabe até os dedos a aumentarem); ampliada, a aba do Mac mantém as linhas inteiras, com o
   resto para o lado, no lugar da quebra do item 37, que partia as réguas e molduras (acima, "O tamanho da aba" e
   "Pinça e tema").
39. **A aba do Mac legível no celular** (0.3.276): a aba que uma janela do Mac mostra abre no celular com a letra da
   aba, a mesma de quando o Mac não a mostra, com as linhas inteiras e o resto para o lado, no lugar da fonte em que a
   grade do Mac inteira cabia; a pinça a leva até lá. Cada aba tem uma letra só (acima, "O tamanho da aba"). O
   toque longo numa aba do Claude Code deixa o texto escolhido: o foco e o mouse que o xterm.js relata ao programa
   não o largam mais; e a barra com Copiar fica na parte da grade à vista, também depois do Selecionar tudo (acima,
   "Escolher como no WhatsApp").
40. **O rodapé como o do Mac, e a borda que rola** (0.3.279): sob a lista, o consumo de IA dobrado como no rodapé do
   Mac, uma linha por conta, na ordem de lá: o lugar e o nome do login ("1 · ana", o nome do serviço sem e-mail), a
   sessão e a semana ("0% · 63%", o Fable antes da semana, com as cores de nível), a chave e as setas; o Jev/OpenRouter
   igual, com o gasto de 30 dias. A seta do "Consumo de IA" abre o resto de cada conta: o e-mail, o aviso, a idade da
   medição, as barras e a chave do Fable. As chaves das Skills, numa grade de duas colunas de mesma largura. A conta a
   mais que só o celular via (o login global que a sessão SSH do celular lê com o Chaveiro trancado, sem dizer de quem
   é) não aparece mais, como no Mac, que o lê e o junta à conta dona (`docs/ia.md`). E o dedo que escolhe texto rola
   a tela na borda do que está à vista (acima, "Escolher como no WhatsApp").
41. **A aba do Mac na largura do celular** (0.3.283): a aba que uma janela do Mac mostra, maior que o celular na letra
   da aba, tem cada linha seguindo nas linhas do celular, legível e sem nada para o lado, no lugar do resto para o
   lado da 0.3.276, que cortava o texto na borda; as réguas e molduras ficam numa linha, cortadas, e a tela cheia de
   um programa fica na grade. A janela do Mac não muda (acima, "O tamanho da aba"). E o aviso do Chaveiro em palavras
   simples, inteiro ao abrir a conta, com **Tentar de novo**, que pede ao Mac que releia os logins na sessão dele; o
   celular mostra o que o Mac mediu, não o Chaveiro que a sessão SSH dele vê trancado (`docs/ia.md`). A prova no
   Galaxy fica para quando ele voltar ao cabo; a do emulador passou.
42. **O workspace inteiro na lista** (0.3.285): o cabeçalho de cada workspace dizia só o estado da aba geral
   ("turno encerrado" com outras abas trabalhando); agora diz o de todas, na ordem do que chama mais alto (espera
   você, trabalhando, em segundo plano, terminou), com um pontinho por aba no trabalho, como o Mac. Cada aba, no
   cabeçalho e na lista, tem a cor que o Mac lhe dá, com o modo do Claude que o `keep ls --json` passou a dizer
   (`ia.modo`, lido do rodapé da caixa pela regra do Mac, `keep_ia::tela::modo_no_rodape`).
43. **O programa da aba como o Mac o nomeia** (0.3.287): o processo do Claude Code se chama pela versão dele
   (`2.1.345`), e a aba do Claude no turno, sem modo lido, saía no âmbar de um comando qualquer; agora a cor vem da IA
   que o núcleo achou na aba (`ia.programa`), como o `Session.program` do Mac: o laranja do Claude.
44. **O nome do workspace inteiro** (0.3.288): no Galaxy, com a letra dele, os pontinhos e o estado cortavam o nome
   numa letra só. Como no Mac (`keptWhole`), o nome fica inteiro (até 65% do cabeçalho); quem cede o lugar são os
   pontinhos (o que não cabe sai inteiro, nunca pela metade) e depois o fim do estado, com reticências.
45. **A tela cheia do Claude flui** (0.3.292): desde a 2.1.346 o Claude Code desenha na tela alternativa, e a aba à
   vista no Mac ficava na grade dele, cortada na lateral do celular (a regra do vim e do less). A tela cheia do Claude
   e do Codex (`ia.programa`) é texto e flui nas linhas do celular, como a tela normal; a de outro programa segue na
   grade. Enquanto as linhas fluem, o toque e a roda que o programa recebe vão à célula sob o dedo como ela está
   desenhada, não onde a grade a teria. O campo escondido em que o xterm.js recebe o teclado fica na margem esquerda:
   na coluna do cursor, no fim de uma linha longa, ele empurrava a tela para o lado.
46. **Sem dividir nem juntar no celular** (0.3.292, pedido de 13/12): duas abas se juntaram quando o usuário só queria
   mudar a ordem delas. A folha, a paleta e o atalho do teclado não dividem nem juntam, e a aba arrastada sobre outra
   do mesmo workspace só muda de lugar na lista: antes dela pela metade de cima da linha, depois pela de baixo, e para
   o topo pelo cabeçalho da aba geral. Os painéis feitos no computador seguem à vista, e um painel arrastado nas linhas
   do workspace sai da divisão (Soltar). Tudo atrás de `PAINEIS_NO_APK` (operacoes.ts), desligada; religar ali.
47. **O que se digita é o que o dedo escolhe** (0.3.295, pedido de 13/12): segurado o texto, o teclado sumia e a
   seleção era a da tela, cujo Selecionar tudo pegava tudo. O campo do teclado já guarda o que se digita (teclado.ts):
   com texto nele, o toque longo o põe sob o dedo com tudo escolhido, e o menu é o do Android (Recortar, Copiar, Colar,
   Selecionar tudo), com o teclado aberto. O que sai do campo sai da aba, e o Backspace de um teclado ligado ou do adb
   sobre o escolhido o tira inteiro. Sem texto digitado, o toque longo segue no modo de cópia da tela.
48. **Quanto falta para reiniciar** (0.3.296, pedido de 13/12): aberta, cada janela da conta diz, ao lado da
   porcentagem, quanto falta para reiniciar ("41min", "4h10", "1d13h"), como o rodapé do Mac; antes só o leitor de tela
   o dizia.
49. **O Responder sob o nome** (0.3.299, achado na prova do Galaxy de 13/12): o Responder do workspace que espera
   ficava na linha do nome e o cortava nas três primeiras letras. Agora vai para uma linha própria, sob o cabeçalho, à
   direita, e o nome fica com a largura do cabeçalho, como o item 44 pede.
50. **O nome inteiro, sem teto** (0.3.302, achado na prova do Galaxy de 14/12): o nome do workspace podia ocupar no
   máximo 65% do cabeçalho, e um nome de três palavras com o estado ao lado saía cortado. Agora ele ocupa o que
   precisar; os pontinhos e o estado cedem o lugar, e só um nome mais largo que o cabeçalho inteiro é cortado.
51. **O Fable na linha dele** (0.3.302, pedido de 14/12): aberta a conta, o interruptor do Fable fica no fim da linha
   de consumo do Fable, como no Mac, e as outras linhas guardam o lugar dele para as barras terem um comprimento. A
   conta sem a linha do Fable não mostra o interruptor.
52. **O nome da conta inteiro** (0.3.305, pedido de 14/12): na conta dobrada do rodapé, a idade de uma leitura velha
   («há 39 min») ficava ao lado dos números e tomava o lugar do nome, que saía «1 ·…». Agora ela vai numa linha
   pequena sob o nome, que fica com o espaço inteiro. O Mac não tinha o defeito: a barra lateral nunca fica mais
   estreita que a linha da conta (`keptWhole`).
53. **O nome da conta inteiro também no Galaxy** (0.3.308, prova de 14/12): sem a idade, o nome ainda encolhia
   primeiro, e o Galaxy cortava no meio o nome da conta 1. Agora o nome fica com a largura dele; onde não cabe ao lado
   dos números, os números, o interruptor e as setas descem juntos para uma segunda linha, à direita. Só um nome mais
   largo que a linha inteira é cortado.
54. **A resposta da notificação de senha não se perde na volta do segundo plano** (0.3.309, prova no Galaxy de 14/12):
   tocado o «Negar» da notificação com o app em segundo plano, a página voltava pedindo tudo de uma vez, o sshd do
   computador recusava o canal além do seu `MaxSessions` (10, se não mudado) e a resposta caía com «sem conexão
   (Failed to open channel (ConnectFailed))». Recusado, nada rodou lá: o núcleo pede o canal de novo por cerca de 2 s
   (`abre_canal`), enquanto os outros acabam.
55. **O celular só toca quando a pessoa tem de agir ou recebe o que pediu** (0.3.310, pedido de 14/12): a pergunta ou
   a pendência de uma aba comum vai à aba geral, que responde, e não avisa mais o celular; só a da aba geral (ou a de
   um workspace sem ela) avisa. «O workspace terminou.» deu lugar a «Entregou o que você pediu.»: só o fim que traz
   um link ou um arquivo no texto do `keep estado --nivel concluido` avisa. As senhas seguem avisando.
56. **Os nomes na cor do estado** (0.3.317, pedido de 15/12): a lista dizia o estado em palavras («trabalhando»,
   «terminou») com os nomes em cinza; agora, como na barra lateral do Mac, o nome do workspace vai na cor da aba geral
   e o da aba na dela, e a palavra saiu (acima, "Lista viva"). A aba que espera você e não é a geral entra nos
   pontinhos do cabeçalho, em laranja. E o modo do Claude, que dá a cor, chegava vazio ao celular na aba estreita ou
   baixa: na largura do celular, o nome da sessão toma a régua de cima da caixa do prompt, que o `keep` não
   reconhecia; com o teclado aberto, o Claude Code nem desenha o rodapé, e vale o modo que a conversa gravou
   (`keep_ia::sessoes::modo_claude`). Essa parte é do `keep` do computador: vale quando ele for atualizado.
   Na 0.3.336 ele passou a ir também com o turno encerrado e shells rodando, na aba que disse que trabalha
   (`keep estado`): o nome dela ficava cinza no celular, e colorido no Mac.
57. **A chave na barra, a lixeira e a linha única** (0.3.321, pedido de 15/12): três acertos para a conta do rodapé
   ficar como no Mac. Aberta a conta, a chave dela sai da linha do nome e vai para a coluna das chaves, ao lado da
   barra de todos os modelos (a semana, "7d"; sem ela, a primeira que não é do Fable); a do Fable segue ao lado da barra
   do Fable, e as outras barras guardam o lugar vazio. Fechada, ou sem barras, a chave fica na linha do nome. Aberta,
   a conta ganha a lixeira, cinza como as setas, ao lado do e-mail (sem e-mail, ao lado do nome): antes de excluir, uma
   folha pergunta com o texto do núcleo, o mesmo do Mac (`keep ia contas excluir --seco`: a conta, o que sai do
   computador, para onde vão as abas dela); só o sim exclui (`keep ia contas excluir`, com `--ultima` quando é a
   última do serviço), e enquanto exclui nada se aperta. O núcleo do app só deixa passar essas três formas, com a
   chave da conta conferida. A linha do nome é sempre uma, aberta ou fechada, também com a idade da leitura sob o
   nome: falta espaço, o nome é cortado com reticências, e os números, a chave e as setas ficam inteiros (o item 53
   descia o resto para uma segunda linha). O nome inteiro segue no texto da página, para o leitor de tela. E a
   exclusão pelo celular funciona no Mac: na sessão do SSH o Chaveiro aparece trancado com o Mac destrancado, e o
   núcleo recusava excluir uma conta do Claude assim; agora o `keep ia contas excluir` que vê o Chaveiro trancado pede
   ao servidor que o app mantém (o mesmo dos Downloads, só para quem veio pelo SSH) que rode o mesmo comando na sessão
   do app. Essa parte é do `keep` e do app do computador: vale quando eles forem atualizados.
58. **Só a entrega da aba geral e a espera que dura avisam** (0.3.322, pedido de 15/12): com a regra do item 55, o
   celular ainda tocava «Entregou o que você pediu.» a cada relatório que uma aba deixava em arquivo para a aba geral,
   de novo a cada vez que ela o declarava. Agora só a geral entrega, como só ela espera a pessoa (ou qualquer aba, num
   workspace sem geral), e a espera só avisa depois de 90 s de pé. A instrução da geral e a skill do `keep` dizem que
   quem entrega à pessoa é ela: essa parte é do `keep` do computador.
59. **A caixa de texto da IA e a seleção que rola a conversa** (0.3.324, pedido de 15/12): o item 47 punha o campo
   oculto do terminal sob o dedo, e valia só enquanto o app lembrava do que fora digitado; um toque na tela, uma seta,
   a colagem ou a aba anexada de novo o esvaziavam, e o toque longo voltava a escolher a tela, sem teclado. E, na tela
   cheia do Claude, a seleção não rolava. O que se escreve para a IA passou a um campo de verdade do Android, sob as
   teclas, e a seleção da conversa rola pela roda que o programa entende, com as telas juntadas (acima, "Caixa de texto
   da IA" e "A conversa inteira da IA").
60. **O Tailscale abre e fecha com o app** (0.3.325, pedido de 15/12): abrir o Keep liga o Tailscale do celular, e
   fechá-lo o desliga; minimizar, não (acima, "Como funciona"). Com o Keep fechado, o Mac não alcança o celular.
61. **O aviso do controle só com o celular em uso** (0.3.326, pedido de 15/12): o aviso fixo de que o controle estava
   aberto ficava o tempo todo na gaveta e era refeito a cada pedido, até o de estado. Agora só há aviso enquanto o
   computador lê a tela ou age, e ele some 1 min depois (acima, "Controle pelo computador"). O "Espera você." de uma aba
   sai sozinho quando a pergunta é respondida no computador.
62. **Uma caixa de texto só** (0.3.327, pedido de 15/12): com a caixa nova sob as teclas, a do Claude e a do Codex
   saem do desenho do celular, e a conversa fica com o espaço (acima, "Caixa de texto da IA"). Na tela do computador
   saíram o código `SHA256:…` da chave dele (que segue no pareamento e na lista de aparelhos) e o `usuário@endereço` do
   cabeçalho; a pasta da aba aparece pelo nome; o Compor foi para o fim da barra, com o nome do que faz; e Renomear e
   Esquecer têm a largura dos outros botões.
63. **A espera só declarada** (0.3.328, pedido de 15/12): o "Responder" de uma aba que escreveu as perguntas numa
   mensagem e declarou a espera abria uma folha sem pergunta e sem onde responder. Agora ela traz o que a aba disse que
   espera, a última mensagem inteira e a caixa de texto, e a espera sai quando a pessoa manda mensagem (acima,
   "Responder sem abrir a aba").
64. **Sem Esconder caixa, e o Responder só com IA** (0.3.330, pedido de 16/12): a barra de uma aba de IA não tem mais o
   botão que escondia a caixa de texto, e a aba sem IA que se diz à espera (um painel com um alerta) não oferece
   "Responder", que abria uma folha sem pergunta. O que está na caixa da IA aparece no campo do celular, e o que o Keep
   digita numa IA vai sempre com o Enter (`docs/ia.md`, "Envio confirmado na caixa de uma IA"). As
   perguntas que a aba geral escreve numa mensagem têm as opções em botões, na folha do "Responder", que abre também de
   dentro da aba. Na tela do computador, as Skills vêm dobradas, e as setas das contas ficam mais juntas, com mais lugar para os nomes.
65. **O app se atualiza** (0.3.337, pedido de 16/12): na primeira tela, a dos computadores, "Atualizar o Keep" diz a
   versão instalada e a mais nova dos Releases do GitHub (`android-v…`), baixa o APK, confere o SHA-256 que o GitHub dá
   para ele e o entrega ao instalador do Android, que pede a confirmação da pessoa e, na primeira vez, a permissão de
   instalar apps vindos do Keep. O Android recusa um APK de outra chave de assinatura. Desde a 0.3.385 (pedido de
   23/12), sozinho, sem pergunta (Android 12 ou mais novo): procura a cada 15 min e instala com a tela apagada, fora do
   uso do assistente e do controle; se os avisos estavam ligados, o app volta a abrir por trás do bloqueio
   (`Atualizacao.kt`). Cada versão é tentada uma vez; a que o Android recusar fica para o botão.
66. **A rolagem sem lugar** (0.3.338, pedido de 16/12): a roda do dedo que chegava ao terminal já fora da tela ia à aba
   como `\x1b[<64;NaN;NaNM`, e o resto, "aN;NaNM", ficava escrito na caixa da IA. Esse relato não sai mais do celular.
67. **As cores do turno como no Mac** (0.3.343, pedido de 18/12): vermelho (a cor do modo) é só o Claude gastando tokens.
   A aba que só tem um shell rodando fica azul também quando disse "trabalhando" ou quando o rodapé do Claude, cortado
   na aba estreita do celular, não mostra o "1 shell": o `keep` de lá conta o status `shell` da sessão como trabalho em
   segundo plano ("tarefa"). O turno que acabou com a aba fora da vista fica verde-limão, tinta preta, até ela ser
   aberta no celular; a geral só depois que nenhuma outra do workspace trabalha ou espera (estado.ts, marcaNaoVistas).
68. **O comando que a aba deixa para você** (0.3.344, pedido de 18/12): a aba que espera a pessoa para um comando que só
   ela pode rodar (o que pede a senha) escreve-o numa linha «! comando». A folha que responde mostra-o inteiro, com o
   botão «Rodar no terminal»: ele abre uma aba à parte no workspace, digita o comando com o Enter e a abre, para a pessoa
   digitar a senha ali, sem que ela passe pela IA; a aba que esperava fica sabendo onde acompanhá-lo (`keep ver`).
   Copiado do celular, o comando quebrado pela tela chegava ao servidor com um pedaço repetido (comando.ts).

## Compilar e instalar

- Requisitos: JDK 17, Android SDK (plataforma 36, build-tools 35), NDK 27, `rustup target add aarch64-linux-android`,
  Node 22.
- `tools/android-build.sh` compila o APK com a biblioteca do app só para `arm64-v8a` (todo celular Android recente e o
  emulador dos Macs com Apple Silicon), com a versão do Keep (`apps/windows/package.json`), e o assina com a chave que
  fica só no Mac do autor, fora do repositório: `~/.local/share/keep-android/assinatura.jks`, a senha no Chaveiro. Sai
  em `dist/Keep-<versão>.apk`, com o `.sha256` ao lado. `--debug` faz o APK dos testes, assinado com a chave de
  depuração e com o inspetor da WebView aberto; esse nunca é publicado. Até a 0.3.261, o APK levava também
  `armeabi-v7a` e `x86_64`.
- Páginas de 16 KB: o Android 15 e os seguintes podem rodar com páginas de memória de 16 KB, onde uma biblioteca
  alinhada a 4 KB não carrega. A de 64 bits sai alinhada a 16 KB (`apps/android/src-tauri/build.rs`; o NDK 27 ainda
  alinha a 4 KB), e o `zipalign -P 16` a põe no zip numa divisa de 16 KB, porque o Android a lê do APK como está.
  Até a 0.3.240, a de `arm64-v8a` saía a 4 KB.
- `tools/android-abis.sh <apk> <abi>...` lê a biblioteca de cada ABI como o Android vai carregá-la: a classe e a
  máquina certas, os 16 KB nos 64 bits e no zip, e só as bibliotecas do NDK como dependências. O `android-build.sh` o
  roda em todo APK que faz.
- Instalar: pelo "Atualizar o Keep" do app (item 65), ou baixar `Keep-<versão>.apk` dos Releases, conferir o SHA-256 publicado junto e abrir no celular (o
  Android pede para permitir a instalação vinda do navegador ou do gerenciador de arquivos). Um APK novo instala por
  cima do anterior enquanto a chave de assinatura for a mesma.

## Testes

- `tools/android-test.sh`: o núcleo contra um sshd de verdade, só dele, em 127.0.0.1, com o `keep` e o `keepd` deste
  repositório num daemon de teste (nada do usuário é tocado): o pareamento pelo `keep host parear` de verdade e o
  `authorized_keys` que sobra; o código usado uma segunda vez é recusado; a lista e uma aba, com o que se digita rodando
  lá; a rede cortada e a rede congelada (com a troca de rede avisada), e a aba de volta com a tela; a chave do
  computador trocada, recusada antes de qualquer assinatura do aparelho; a chave do aparelho tirada do computador; o
  computador sem o Keep; o computador cujo sshd só aceita senha (um servidor russh do teste, pela senha e pelo pedido
  do PAM): sem a senha, o pareamento diz que ela falta, a errada é recusada e a certa pareia, guardada só selada, e
  entra a cada conexão sem oferecer a chave do aparelho; a guardada que não abre é pedida de novo, sem tentativa lá;
  trocada lá, ela é recusada uma vez e não é tentada de novo (nem pela lista, nem por uma aba) até a nova, que só
  fica depois de entrar; um arquivo do celular que chega inteiro (3 MB), só do dono, trocado por outro de mesmo nome, e
  um acima do limite recusado sem deixar nada lá; o envio parado, largado pelo vigia; e o arquivo que lá não cabe (uma
  pasta onde ele iria), que volta logo, com o que o computador disse, em vez de esperar espaço num canal já fechado;
  e a lista do `keep ls --json` de lá: sem o daemon de lá, dito (e nenhum daemon subido), e, com ele, o `keep estado`
  de uma aba que vira a novidade "Concluído" no vigia; e o trabalho nas abas, conferido na lista de lá a cada passo:
  uma aba nova na pasta dada e com nome, renomeada, um painel dividido, flutuado, guardado no quadro que tinha e de
  volta à divisão (e a aba sozinha que o keepd não deixa flutuar), solto e juntado a outra aba, a aba nomeada movida
  a outro workspace com o nome, fechada com o painel e reaberta com os mesmos números, o workspace renomeado, fechado
  inteiro e reaberto, e um método que o app não chama, recusado sem ir ao computador; a versão do `keep` de lá
  perguntada uma vez por conexão; a busca em todas as abas, que acha a linha que uma aba escreveu, com o trecho, e
  nada para um texto que nenhuma tem; a prévia de uma aba, com a cor em que ela escreveu e a grade dela (e vazia para
  uma que não existe); e as pastas do zoxide de lá (`keep pastas`, num banco do zoxide só do teste), as mais visitadas
  primeiro. As regras do vigia têm testes de unidade (a primeira olhada, o
  turno, a pergunta, a tela que não sabe dizer, o silêncio de 20 s, o prazo da espera, o que a aba disse, o comando
  longo, a aba na tela). Depois, a página: o TypeScript e os testes dela (os quadros do canal da aba, a detecção de pedido de senha, os erros da senha (conhecidos pelas palavras que o núcleo diz), as teclas
  da barra e o que cada uma manda, a fonte da pinça, o nome do arquivo lá e onde o caminho entra no texto, também com a
  caixa fechada no meio do envio, quando a caixa avisa que o texto iria linha a linha, o ponto e a linha de cada aba
  na lista (também a do turno que acabou com trabalho deixado rodando), e a pergunta no pé da tela: a permissão do Claude, a mesma pergunta com a tela mais curta (o topo dela no
  histórico) e nenhuma numa tela em branco, as letras acima do título (o comando acima de uma descrição comprida e da
  contagem, e nada acima da régua do diálogo), a moldura, a confiança na pasta sem números (também
  com o título colado nas opções, e numa moldura), a dica de duas linhas, o Codex, a opção quebrada na tela estreita (também sem número,
  pela largura da tela, com as telas do Claude Code 2.1.340 em 24, 27 e 28 colunas),
  as telas de verdade que o `keep` do computador lê (o pedido com a contagem regressiva, que não muda a pergunta, e a
  permissão que mostra um arquivo com outro ponteiro, com a contagem quebrada em outra palavra e duas permissões iguais
  para dois comandos), os diálogos do Codex que o app do computador já lê e as perguntas de hoje como o `keep ver` as
  mostra (a confiança na pasta do Claude Code 2.1.339 e as permissões do Codex 0.173); o que não
  é pergunta, como uma lista da conversa, o texto citado sem ponteiro e a pergunta já respondida (também com só o
  prompt do shell embaixo); as guardas do toque (o toque
  duplo, a pergunta já respondida, o ponteiro movido, que não a muda, e a aba anexada de novo) e a escolha pela tela: o Enter só com o ponteiro na opção,
  a seta que a tela não mostra, a pergunta que muda ou some (também para uma igual, de outro comando), a tela apagada
  no meio do desenho, e a linha lida como opção sem ser uma, também com o ponteiro que dá a volta; e a escolha de
  longe, pela lista, com a tela lida e as teclas mandadas pelo computador, cada uma esperada antes da seguinte, e sem
  Enter depois de uma tecla que ele não aceitou); a conversa da IA juntada das telas que ela desenha ao rolar, a caixa
  dela lida da tela, e o rascunho que volta com o app aberto de novo.
- `tools/android-e2e-controle.sh`: o controle pelo computador no emulador, com o APK de depuração (o canal no
  loopback do emulador, alcançado pelo `adb forward`): pareado com um computador de teste, a chave mandada pelo app e
  guardada lá só para o dono; o serviço ligado e fechado no Wi-Fi fora da lista, sem aviso; aberto no Wi-Fi marcado
  privado, ainda sem aviso, também com o `estado` pedido; o `keep celular` lendo a tela, capturando, apertando início,
  abrindo o Keep pelo nome e tocando (e um toque fora da tela recusado), com um aviso só, de importância baixa, que os
  pedidos seguintes não refazem, o `estado` não prolonga e sai 1 min depois do último; um pedido com outra chave
  recusado; aberto nos dados móveis; fechado com o Wi-Fi tirado da lista, e o aviso fora na hora; nenhuma leitura com o
  aviso bloqueado nos ajustes do Android; e aberto dito na tela do app e desligado por ela, fora da Acessibilidade, sem
  aviso e sem resposta. As regras puras têm teste de JVM (`ControleTest`, com o vetor da prova comum ao `keep
  celular`) e a tela, de vitest.
- `tools/android-e2e-tailscale.sh`: o Tailscale com o app no emulador, com um Tailscale de mentira
  (`tools/tailscale-de-mentira`: uma VPN com endereço na faixa dele, que demora a subir e a cair): sem ele, o app abre
  e pareia; de volta à frente, liga; atrás de outro app e com a tela apagada, segue ligado; fora dos recentes, desliga,
  com os avisos desligados, com eles ligados e já sem processo (pela ronda); fechado e reaberto em seguida, termina
  ligado; e, com ele ainda subindo, nenhum erro aparece e a lista vem sozinha. A espera do núcleo tem teste de unidade.
- `tools/android-e2e.sh`: o app no emulador, de ponta a ponta, como uma pessoa o usa:
  - as teclas da barra e o texto maior, mudados logo antes de o processo acabar (morto na hora, como acaba quando o app
    sai dos recentes, só que antes: assim o `localStorage` sozinho perde a mudança sempre), lidos de novo no app aberto
    outra vez;
  - o código do `keep host parear` colado, a impressão digital conferida na tela e a lista;
  - a aba com o teclado da página e o do Android (o app aberto em modo de toque: a primeira tecla física tira o
    Android dele, e o foco fica no terminal, não vai para a seta de voltar, que o espaço seguinte apertaria), e o
    campo do terminal sem sugestões do teclado (o `inputType` que o `dumpsys input_method` mostra);
  - as sugestões do teclado sobre o terminal, apagadas e escritas ou compostas sobre a palavra, no fim e no meio da
    linha, com acento e logo depois do Enter;
  - a proteção de tela ligada no código e no pedido de senha, e desligada depois;
  - o Wi-Fi desligado e o modo avião, com a aba de volta e a tela como era;
  - a rolagem num programa de tela cheia que pega a roda (`tools/android-e2e-tela-cheia.py`, pelo mouse como o Claude
    Code e pelas setas como o Codex): cada arremesso do dedo manda ao programa ao menos um passo por linha que o dedo
    andou, e outros depois de soltar (o deslize); a medida diz quanto o programa levou para mexer a tela;
  - o tamanho da aba no computador: com o cliente `keep` anexado à aba geral num terminal de 120×40, como a janela do
    app do Mac, com o arquivo que diz se a aba está na tela (`tools/android-e2e-cliente.py`), o celular abre a mesma
    aba e a desenha nos 120×40, que não mudam, na letra da Aparência: uma linha de 100 colunas segue nas linhas do
    celular, nada para o lado, e uma régua de 100 traços fica numa linha, cortada; a palavra segurada fica escolhida
    sobre as linhas em que ela flui; um dedo mostra o que fica abaixo; dois dedos levam a letra ao que cabe, guardada só
    para aquela aba, e aberta de novo ela fica no que cabe; os dedos aumentam a letra de novo, a linha flui de novo, e
    aberta de novo a aba volta ampliada; a tela alternativa (a de um programa de tela cheia) fica na grade, com o resto
    para o lado, e de volta ao prompt as linhas fluem. Numa tela de 360 dp com a fonte do Android em 1.15, as linhas do
    Mac seguem nas do celular, sem faixa preta, também com o app atrás e de novo na frente. Com a aba escondida no Mac, ela
    vai à largura do celular, e uma linha de 60 colunas quebra nela, inteira; mostrada de novo, os 120×40 voltam em até
    1,5 s. Sozinho, o celular dá o tamanho dele à aba, e o computador que volta a olhar retoma o seu;
  - a barra: Alt e Ctrl tocados na barra e a letra seguinte vinda do teclado do Android, e a seta, conferidos pelo
    que o `cat -v` lá recebe (`^[x^A^[[D`); o Ctrl-D da barra fecha o `cat`; o joystick para a esquerda leva o
    cursor para trás na linha; Colar põe na linha o que estava na área de transferência, Copiar mostra o texto da
    aba e Copiar tudo o copia, e o voltar fecha esse texto; dois dedos mudam a fonte, com ao menos 120 ms entre um
    tamanho e outro mandados ao computador enquanto andam; o tema troca com o do Android,
    com a aba aberta, e no escuro a cor 8 é verde-limão com a letra escura e o cursor é um traço; a monoespaçada do
    celular no terminal e a fonte de interface dele nos títulos; e as teclas escritas em "Teclas da barra" são as da
    aba;
  - o link da web: um link OSC 8 tocado e um `location.href` da página para a web abrem no navegador do Android (o
    `START` com `ACTION_VIEW` no log do sistema), e a página continua em `tauri.localhost`, com o terminal; um
    endereço em texto puro quebrado em mais de uma linha, tocado na segunda, abre inteiro (lido na barra do
    navegador);
  - o caminho tocado: o caminho de um arquivo que existe, escrito pelo shell, tocado, abre a folha dele com as quatro
    ações; o de um que não existe, tocado, não abre nada;
  - o dedo segurado no terminal e arrastado: o trecho entre os dois pontos de uma linha que o shell escreveu, e Copiar
    o leva à área de transferência; arrastado além do topo, a tela rola com ele, e o trecho vem do histórico até onde
    foi segurado; e o toque longo do próprio Android (`adb shell input swipe` parado), que abre o modo de cópia sem o
    teclado nem a seleção do campo do xterm, e o teclado de antes volta na saída;
  - o clipe da barra: com a pasta de anexos ausente no computador, o arquivo escolhido no seletor vai, o `cmp` de lá o
    acha igual ao original e o caminho está na linha; com um arquivo no lugar da pasta, a faixa sobre a barra diz que
    não foi e por quê, até o ×; e uma imagem posta na área de transferência como um app a copia (o endereço dela na
    galeria, emprestado; `tools/CopiaImagem.java`, pelo `app_process` do shell do emulador), colada com Colar, vai como
    arquivo, igual ao original;
  - a caixa de composição: o teclado do Android escreve nela, o voltar a fecha e devolve o terminal, e o rascunho volta
    quando ela abre de novo; Anexar arquivo escolhe no seletor do Android um arquivo do Downloads do emulador, e o `cp`
    que a caixa manda à aba o copia inteiro no computador (comparado byte a byte); no `sh` do Mac, que não recebe
    colagem, Enviar mostra o aviso e as duas linhas só rodam no segundo toque;
  - a pergunta: um script na aba desenha uma como o Claude desenha (duas opções numeradas, o ponteiro na primeira e a
    dica embaixo), sob uma tela cheia de linhas diferentes cujo topo sobe para o histórico quando os botões
    aparecem (o comando dele digitado de novo, sobre a linha apagada com Ctrl-U, enquanto não começa: logo depois da
    caixa de composição, o teclado do Android recomeça com o terminal e pode perder o que se digita), lê as teclas
    cruas até o Enter e a desenha de novo a cada seta, com o ponteiro movido; as opções
    aparecem como botões, e No manda a seta para baixo e, com o ponteiro em No na tela, o Enter (`^[[B` no arquivo
    que o script escreve); respondida, os botões somem;
  - as perguntas de verdade: o Claude Code e o Codex deste Mac na aba, cada um aberto por um script do teste com o
    ambiente limpo (`env -i`: nada da conta de quem roda o teste) e uma pasta, uma casa e uma configuração do teste. A
    confiança na pasta do Claude vira os botões "No, exit" e "Yes, I trust this folder", e "No, exit", tocado, o
    fecha sem confiar nela (conferido no `.claude.json` dele); as permissões do Codex (`/permissions`, com uma chave
    que não é chave) viram os botões, e "Approve for me" leva o ponteiro uma opção abaixo e a escolhe. O computador vê
    cada um esperando você e, depois, fora da aba. Nenhum gasta token; sem um deles no Mac, o teste avisa e segue;
  - o trabalho nas abas, cada passo conferido no `keep ls --json` do computador: na folha do topo da aba, Dividir à
    direita faz o painel e o abre, Renomear dá o nome à aba dele (o título mostra), o painel flutua, se guarda e volta
    à divisão, e Mover o leva a um workspace novo com a tela junto; na lista, o workspace renomeado mostra o nome,
    fechado sai e o Reabrir do aviso o traz com a aba na tela; Fechar a aba na tela volta à lista; Novo workspace o
    faz na pasta dada, e Nova aba faz a segunda na pasta da primeira;
  - a ordem dos workspaces: a lista segue a barra do Mac de teste (o `windows.json` do `KEEP_STATE_DIR` do teste),
    arrastar um workspace pela alça e Subir na lista o movem lá (o `windows.json` e o `keep ls --json` do computador
    conferidos), e a ordem mudada no computador (`keep workspace mover`) volta à lista;
  - arrastar abas e painéis: a segunda aba do workspace novo, levada pela alça à metade direita da linha da primeira,
    vira painel à direita dela; levada ao cabeçalho do workspace, sai da divisão; e levada a outro workspace, vai para
    ele, cada passo conferido no `keep ls --json` de lá (o `painelDe`, a `direcao` e o workspace), e a dica sob a linha,
    antes de soltar;
  - responder pela lista: o script da pergunta numa aba em que o celular não está, que diz esperar você; o
    "Responder" da linha dela abre a folha com a tela da aba e as opções, sem o celular anexar à aba (o computador não
    o vê nela), e No chega à aba como a seta e o Enter (`^[[B`), pelo `keep enviar` de lá; respondida, a folha fecha;
  - os painéis da aba: a faixa mostra os dois painéis, e o toque passa o teclado (o computador vê o celular anexado
    ao escolhido); no celular, o flutuante por cima do painel da divisão, na fração que o keepd guarda, cada um
    anexado, o toque ao lado dele passa o teclado ao de baixo e o toque na barra dele o traz de volta, guardado ele
    devolve o teclado ao de baixo, e o guardado escolhido na faixa fica por cima enquanto tem o teclado; na largura, os dois lado a lado, anexados ao mesmo tempo, o flutuante por cima na fração que o
    keepd guarda, guardado numa cápsula ao pé, mostrado de novo pela cápsula e de volta à divisão;
  - a paleta: a pasta que o zoxide de lá conhece (num banco só do teste, nunca o seu) abre o workspace com o nome
    dela, nela; a aba que a paleta vai abrir mostra a tela dela, com a linha verde que ela escreveu à vista; a aba
    achada pelo nome se abre, Voltar e Avançar vão pelos lugares, e a linha achada em todas as abas abre a aba nela;
  - o voltar do Android, o backup desligado, e o leitor de QR, que abre e fecha sem erro;
  - a fonte do Android maior e de volta, com o app na frente numa lista: a atividade não é refeita (nada dela no
    registro de eventos do Android), a lista fica na tela, e o processo é o mesmo;
  - os avisos: ligados, o pedido de permissão do Android (permitido como uma pessoa permite) e o serviço em primeiro
    plano de pé; com o app atrás pelo voltar da tela inicial (o mesmo processo e o serviço de pé, sem acabar a
    atividade), o `keep estado --nivel bloqueado` dado no computador vira, na aba do teste (com um comando rodando
    nela: no prompt, o keepd apaga o estado em segundos), a
    notificação "Espera você." com o nome da aba e sem o texto que ela disse; tocada, ela abre a aba; com o app atrás
    pelo Home e a pergunta numa aba nova que diz esperar você, o "Responder" da notificação abre a folha da pergunta
    sobre a lista, Yes chega à aba como o Enter, e a notificação sai da gaveta; com o app atrás pelo Home, o
    `keep ia senha usar` dado no computador (num pacote como o do app do Mac, com um app de teste que sobe o
    `keep ia senha aprovar` e nunca responde) vira a notificação com o nome da senha e o comando, sem a senha nem os
    15 min (o pedido vem de fora das abas), e "Permitir uma vez" deixa o comando rodar e manda fechar a janela do Mac;
    com o app na frente, o mesmo pedido na folha do app, negado lá: o comando não roda, e a notificação sai; com a tela apagada e o Android em
    repouso (`deviceidle force-idle`), a aba que passa a esperar vira notificação pelo `keep ls --json --seguir` de
    lá, sem trava do processador mais velha que a ronda e com o alarme da ronda marcado; a aba aberta que fica 1 min
    fora da tela solta a conexão (o computador deixa de contar o celular entre os que a veem) e, de volta, se anexa
    com o que ela escreveu nesse meio-tempo; o app tirado dos
    recentes (a mesma remoção da tarefa que a tela de recentes pede ao Android) termina o processo, sem cair (nenhuma
    linha fatal dele no `logcat`), para o serviço, e o `keep estado` dado depois não vira notificação; aberto de novo, os avisos voltam sozinhos, com a chave ligada; desligados, o serviço
    para;
  - o computador que só aceita senha: o servidor russh dos testes (`nucleo/examples/so_senha.rs`), com uma chave de
    host e uma `authorized_keys` próprias e o mesmo daemon, pareado pelo código dele: o app pede a senha, pareia, lista
    o workspace do teste, guarda a senha só selada (conferida no arquivo dos computadores do app) e, aberto de novo,
    entra com ela;
  - o nome do computador neste celular: renomeado, o nome novo está no título e na lista do app aberto de novo, na
    mesma ordem, o computador entra como antes (com a senha guardada), e no arquivo dos computadores só o nome mudou;
    vazio, o arquivo volta a ser o que era.

  Usa um AVD próprio (`keep-e2e`) sem janela, com a partição de dados esparsa (o emulador da API 35 a quer com 6 GB e se
  recusa a criá-la com menos de 7,4 GB livres; feita pelo `mke2fs` do Android, ocupa só o que ele grava). Num Mac sem
  memória folgada, o System UI do emulador às vezes para de responder: o teste toca em "Wait", como uma pessoa faria, e
  digita o código em pedaços, esperando o campo tê-lo inteiro. Com `KEEP_E2E_TELA=<arquivo.png>`, guarda a tela do
  emulador quando cai. Com `--release`, o mesmo caminho para o APK assinado, que não tem inspetor: a tela é lida pela
  acessibilidade do Android; o que se digita na aba, o Ctrl e a seta da barra, o Enter e o Enviar numa aba com um
  Claude de mentira, e o que a caixa de composição manda,
  aparecem num arquivo que ela escreve no computador. Só aqui, com o Claude Code deste Mac (sem conta, numa conversa
  feita pelo teste), a caixa de texto da IA: tocada a tela antes, o texto escolhido inteiro e apagado, parte dele
  trocada, o Enviar com texto do computador na caixa do Claude, o texto dela no campo (enviado como está, continuado,
  trocado, mais alto que a caixa, apagado aqui e enviado lá), um comando com barra, a seleção levada às duas bordas
  com o copiado conferido linha a linha, a caixa do Claude fora da tela com o teclado aberto e fechado e na grade do
  computador, e o rascunho sem conexão e com o app encerrado (`KEEP_E2E_SO=caixa` para ali); e,
  antes dela, as duas esperas respondidas pela lista, numa aba de teste com esse Claude e o gancho do Keep
  (`KEEP_E2E_SO=espera` para ali): a só declarada, com só as perguntas na folha e a resposta de duas linhas na
  conversa, o Responder fora sem ninguém trocar o estado, e a respondida no computador com a folha aberta, que não
  envia; e a pergunta na tela, com as opções; e o teste confere que o APK não é de depuração e que nada nele
  liga o inspetor da WebView (`setWebContentsDebuggingEnabled`, que o Wry só chama compilado para depuração). Numa
  imagem de usuário, confere também que o inspetor não abre; numa userdebug, como a do emulador, a WebView o abre para
  todo app, e isso não diz nada do APK.

## O que o app ainda não faz

Lista viva; cada fatia tira daqui o que fez.

- Tailscale: ligar e desligar com o app foram vistos só no emulador, com um Tailscale de mentira.
- Avisos vistos só no emulador (Android 15): o aviso com a tela apagada por horas, a economia de bateria de cada
  fabricante e o aviso na tela bloqueada não foram vistos num aparelho real.
