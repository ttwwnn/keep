# Keep em servidores remotos

O cliente `keep` anexa ao keepd de outro computador (um servidor Linux, um Mac mini) por um túnel de stream sobre o
`ssh`, com as mesmas sessões persistentes de sempre. O Keep não abre porta nem tem login próprio: quem autentica é o
SSH, e o keepd de lá só atende o usuário que o SSH autenticou.

```text
keep srv:projeto ── par de sockets ── ssh ══ conexão compartilhada ══ sshd ── keep ponte ── socket unix ── keepd
  (este computador)                    (ControlMaster)                           (o servidor, como o usuário)
```

## Segurança

- **Nenhuma porta nova e nenhum segredo do Keep.** O transporte é `ssh <host> keep ponte`: chaves, agente,
  `~/.ssh/config`, `ProxyJump` e Tailscale SSH valem como valem para o `ssh` da pessoa. Quem tem o login SSH no
  servidor já tem os shells de lá; o Keep não amplia esse acesso.
- **O keepd confere o par.** Toda conexão aceita passa por `SO_PEERCRED` (Linux) ou `getpeereid` (macOS) e só segue
  se for do usuário dono do daemon, ou do root, que já alcança tudo o que o daemon guarda
  (`keep_proto::net::peer_is_owner`). Vale para todo cliente, local ou pela ponte; o socket segue 0600, numa pasta
  só do usuário.
- **O ssh do túnel é contido.** Sem terminal (`-T`), sem encaminhar agente nem X11 (`-a -x`), sem caractere de escape
  (`-e none`: um `~.` no fluxo é dado), sem os encaminhamentos nem o `RemoteCommand` que o `~/.ssh/config` dá ao host
  (`ClearAllForwardings`, `RemoteCommand=none`).
- **O destino nunca vira opção.** Só letras, dígitos e `._@%+-`, nunca começando com `-`, e sempre depois de `--`.
  As palavras da linha remota vão entre aspas para o `sh` de lá.
- **A conexão compartilhada é do usuário.** Os sockets do `ControlMaster` ficam em `/tmp/keep-ssh-<uid>`, pasta 0700
  conferida (dono e permissão); se ela não for só do usuário, cada sessão abre a própria conexão.

## Como funciona

- `keep ponte [--subir]` roda no servidor, chamado pelo `ssh`: liga a entrada e a saída padrão ao socket do keepd
  de lá, depois de escrever a marca `\0keep-ponte 1\n`. O cliente descarta o que vier antes da marca (o ruído dos
  arquivos de início do shell de lá) e lê o protocolo de sempre depois dela. `--subir` inicia o keepd se ele não
  estiver rodando, como o `keep` faz aqui. `--cede=<s>` (a ponte da aba do app do Android, no macOS) passa
  ao keepd o tamanho do celular só enquanto nenhuma janela do Mac mostra a aba, e diz ao app a grade a desenhar:
  docs/android.md, "O tamanho da aba".
- Aqui, a ponte é uma ponta de um par de sockets unix cuja outra ponta é a entrada e a saída do `ssh`: o cliente
  conversa com ela como conversa com o socket local, e o anexo, a lista e o seletor não mudam.
- Cada conexão ao daemon (uma lista, um anexo) é uma sessão a mais sobre a mesma conexão SSH (`ControlMaster=auto`,
  `ControlPersist` de 10 minutos depois da última): custa um canal, não um aperto de mão. Conexão morta é notada em
  uns 15 s (`ServerAliveInterval=5`, 3 tentativas); host que não responde é largado em 20 s.
- A linha remota é `sh -c 'PATH="$HOME/.local/bin:$PATH"; export PATH; exec "$0" "$@"' keep ponte`: o `keep` vem de
  `~/.local/bin` (onde ele fica sem root) ou do PATH. `KEEP_REMOTO_KEEP` dá o caminho completo quando ele está em
  outro lugar; `KEEP_SSH` troca o programa `ssh`.
- Códigos que o cliente traduz: 255 (o `ssh` não chegou), 126 e 127 (não há um `keep` que rode lá), 4 (o keepd de
  lá não está rodando, quando nada pediu para subi-lo).

## Reconexão

- O anexo passa por um revezador (`conecta_refazendo`) que guarda o pedido de anexo, o último tamanho do terminal e a
  aba que o keepd deu. Quando a conexão cai com a aba aberta e o cliente ainda ali, ele mostra uma linha dizendo que
  caiu, refaz a conexão (1 s, 2 s, 4 s… até 10 s entre tentativas) e pede a mesma aba de novo. O keepd responde a
  todo anexo com a tela inteira, e o cliente a pinta como pinta um ressincronismo: a tela volta como está lá.
- As teclas digitadas durante a queda não vão a lugar nenhum: mandadas depois, fariam o que ninguém quer mais. O
  `Ctrl+\` desanexa a qualquer momento, também durante a queda.
- As tentativas não pedem senha a ninguém nem escrevem na tela: com chave, agente ou uma senha do Keep ligada ao
  host (`keep host senha`, abaixo), a volta é sozinha; com outra senha, a linha de queda fica até o `Ctrl+\`, e
  `keep srv:projeto` reconecta pedindo a senha.
- Uma aba que acabou enquanto a conexão estava fora volta como erro ("no tab N"), e o cliente sai.
- O lado de lá da conexão velha só sai quando o sshd nota a queda; até lá ele conta como mais um espectador da aba,
  com o tamanho que tinha. `ClientAliveInterval` no `sshd_config` do servidor encurta isso.

## O socket sobrevive ao logout

- No Linux, o socket deixou de ficar em `$XDG_RUNTIME_DIR` (`/run/user/<uid>`): o systemd apaga essa pasta quando
  termina o último login do usuário, e um servidor acessado por SSH termina um login a cada saída. O keepd seguia
  rodando sem que ninguém o alcançasse, e o cliente seguinte abria outro. Agora o socket fica em `$TMPDIR` ou
  `/tmp` (`keep-<usuário>.sock`); um keepd de antes, com o socket ainda no `$XDG_RUNTIME_DIR`, é achado lá enquanto
  o arquivo existir.
- No macOS, uma sessão SSH sem `TMPDIR` usa a pasta temporária do usuário (`confstr(_CS_DARWIN_USER_TEMP_DIR)`, a
  mesma que o launchd dá aos apps): o Mac mini acessado por SSH responde com o keepd que o app dele usa.
- O keepd abre a própria sessão (`setsid`): o terminal que o iniciou, ao fechar (uma janela, um `ssh -t` que caiu),
  não o derruba mais com todas as abas.
- Distribuição com `KillUserProcesses=yes` no logind mata os processos no logout: lá, `loginctl enable-linger`.

## Usar

```sh
keep host add srv ana@srv.exemplo.com   # dá um nome ao host (~/.config/keep/hosts.json)
keep host adicionar '<código>'          # ou pareia com o código do keep host parear de lá (abaixo)
keep host instalar srv                  # keep e keepd em ~/.local/bin de lá, sem root
keep srv:projeto                        # anexa a "projeto" em srv (cria se precisar); Ctrl+\ desanexa
keep srv:                               # escolhe entre os workspaces de srv
keep ls --host srv [--json]             # a lista de srv, como o keep ls diz lá
keep ver --host srv projeto 1           # todo o controle roda lá (README, controle)
keep host [ls] [--json] | keep host rm srv
keep cp [-r] relatorio.pdf srv:docs/    # para lá ou de lá (srv:docs/a.txt .), inteiro ou nada
keep encaminhar -L 8080:localhost:3000 srv   # -L e -R do ssh, refeitos depois de uma queda
keep abrir https://… | keep abrir a.pdf      # numa aba de lá: abre no Mac que olha a aba
```

- `srv` é um host nomeado ou um destino do `ssh`: `usuario@host` ou um `Host` do `~/.ssh/config` (porta, chave,
  `ProxyJump` e Tailscale ficam lá). Um workspace deste computador com o nome exato `srv:projeto` continua sendo
  deste computador. O nome dado com `keep host add` vale antes de um `Host` do `~/.ssh/config` com o mesmo nome.
- Com `--host`, `ls`, `ver`, `enviar`, `esperar`, `rodar`, `dividir`, `quem`, `aba`, `api` e `estado` rodam lá e
  saem com os códigos de lá, ou com 5 quando o `ssh` não chega ou não acha um `keep` lá (com `--json`, `erro` é
  `sem-conexao` ou `sem-keep`). De `rodar` em diante, os comandos que um `keep` de antes leria como nome de workspace
  (e abriria um com esse nome) só vão depois de o `keep` de lá dizer a versão (`keep --version`, que todo `keep`
  responde; um de antes da 0.3.132 diz `0.0.1`), e só a um que os conheça: 0.3.132, ou 0.3.133 para `estado`, que de
  lá só marca a aba dada por `--workspace` e `--aba` (uma sessão do `ssh` não é aba). Um antigo não recebe o comando,
  e o erro é `keep-antigo`. O `--host` vale até o `--` (o que vem depois é do comando de `rodar`). A entrada de `keep api chamar` (JSON, `@arquivo` ou `-`) é lida neste computador
  e vai pela entrada padrão do `ssh`: o arquivo é daqui, e nada grande vira palavra da linha de comando de lá.

### Copiar (`keep cp`)

- Um lado é `host:caminho` (caminho relativo à pasta pessoal de lá; `~/` também vale), o outro é deste computador; um
  nome daqui com `:` vai como `./nome`. `-r` para pastas.
- O que chega é desempacotado numa pasta ao lado do destino (`.keep-cp.*`, no mesmo disco) e renomeado para o lugar
  só quando os dois lados dizem que a cópia foi inteira: nunca aparece cópia pela metade. Um arquivo que já existe
  lá é trocado de uma vez; uma pasta que já existe não é trocada (a cópia é recusada), para nada do que está nela se
  perder.
- O fluxo é o `tar` de cada lado (`--no-xattrs` onde o tar o aceita, sem os `._` do macOS); o `tar` que desempacota
  aqui recusa `..` e caminhos absolutos, como sempre recusa.

### Encaminhar (`keep encaminhar`)

- `keep encaminhar -L [ender:]porta:host:porta [-R …]… srv` é o `ssh -N -L/-R` mantido de pé: uma conexão só dele
  (fora da compartilhada, para viver o tempo dele), refeita de 1 s a 10 s depois de cada queda, até o Ctrl+C.

### Abrir (`keep abrir`)

- Numa aba do Keep, `keep abrir URL|ARQUIVO` escreve no terminal da aba a marca `ESC ] 7502 ; open=<base64> ST`, que
  o keepd passa adiante; o cliente anexado à aba abre do lado de cá (o Mac, num `keep srv:projeto`). Fora de uma
  aba, abre ali mesmo. `BROWSER="keep abrir"` manda o navegador dos programas de lá pelo mesmo caminho.
- Só se abre `http` e `https` e arquivos. Antes de abrir uma URL de uma aba de outro computador, as portas de
  `localhost` que ela nomeia, nela ou no `redirect_uri` decodificado, são encaminhadas para lá pela conexão
  compartilhada (`ssh -O forward`): o retorno de um login OAuth no navegador do Mac chega ao programa que o espera
  no servidor.
- Um arquivo de lá é copiado para `$TMPDIR/keep-abrir` e marcado como baixado (`com.apple.quarantine`), então o
  macOS o trata como algo que veio de fora: um app ou script passa pelas perguntas do Gatekeeper.
- Abre só o cliente cuja superfície está à vista (uma janela mantém um cliente para cada aba que já mostrou). Os
  apps do Mac anexam pelo mesmo cliente, então o `keep abrir` numa aba local abre no Mac também.

### Nos apps

- Os workspaces de um host nomeado aparecem no seletor (⌘P, Ctrl+Shift+P) e, escolhidos, na barra lateral, com o
  nome `host:workspace` e o selo de um servidor (no Mac, o símbolo `server.rack`; no Windows, o mesmo desenho), que
  diz na dica de que host é. Digitar `host:nome` no seletor cria o workspace lá.
- Para os apps, um host é mais um keepd: `keep host servir <nome>` atende o keepd do host num endereço local (no Mac e
  no Linux, `/tmp/keep-ssh-<uid>/host-<nome>.sock`, 0600, conferindo o usuário de cada conexão; no Windows, um pipe
  do usuário), e cada pergunta do app sobre `host:workspace` vai para lá com o nome `workspace`. O app sobe o `keep
  host servir` quando precisa; ele sai sozinho depois de 10 minutos sem conexão. Ninguém responde ao `ssh` dele: o
  host entra por chave, agente ou uma senha do Keep ligada a ele (a seção seguinte).
- O app pergunta a cada host em segundo plano, a cada volta da consulta, e a lista que ele usa leva o último retrato
  de cada um: uma mudança feita aqui, que relista na hora, não tira da janela as abas de lá. Um host que não responde
  é perguntado de novo depois de 5 s, 10 s, 20 s… até um minuto; um que não consegue entrar (a senha, a chave do
  host), a cada dez minutos, porque cada tentativa seria um login falho lá.
- Enquanto um host não responde, as abas dele dizem `sem conexão com <host>` no estado da aba (a cor e o texto de uma
  aba esperando alguém, ao lado do título e na dica), e as ações sobre elas falham na hora em vez de esperar a rede.
  Quando ele volta, o estado de lá volta.
- No Mac, a superfície de uma aba remota anexa pelo cliente `keep` (o `.keep-attach` leva `host:workspace`), com a
  reconexão de sempre e sem o guardar da aba quando a superfície some (o revezador vive no cliente). No Windows, o
  anexo vai pelo `keep host servir`, sem reconexão: a aba que cai fecha, e o seletor a abre de novo.
- As abas de lá não carregam processos daqui (o pid do shell vai zerado), e a Lixeira das worktrees não olha para
  elas. O ⇧⌘T reabre a última aba fechada no computador dela; a busca em tudo é só deste computador.

### Servidor que só entra com senha

- `keep host senha <nome> <senha do Keep>` liga ao host uma das senhas que o Keep guarda (o botão Senha, a chave no
  topo da janela, ou `keep ia senha guardar`); `--nenhuma` desliga. O `hosts.json` guarda só o nome dela.
- Quando não há ninguém para responder (os apps, `keep host servir`, a reconexão, `keep host testar`), o `ssh` pede a
  senha ao próprio `keep` (`SSH_ASKPASS` com `SSH_ASKPASS_REQUIRE=force`, OpenSSH 8.4 ou mais novo), que a lê do
  Chaveiro (no Windows, do Gerenciador de Credenciais) e a escreve no cano que o `ssh` lê: nunca na linha de comando
  nem num log. O ambiente do `ssh` leva o nome dela, não o valor.
- O `keep` só responde à pergunta da senha deste host, como o `ssh` a faz (`user@host's password:`, ou `(user@host)
  Password:` no keyboard-interactive), com o usuário e o host que `ssh -G` dá ao destino. A senha de um `ProxyJump` no
  caminho, a frase de uma chave, um código de verificação, uma senha nova e a chave de um host que o `ssh` não conhece
  ficam sem resposta: a chave do host precisa ser aceita antes, num `ssh` da pessoa.
- Uma tentativa por conexão (`NumberOfPasswordPrompts=1`) e duas por senha: recusada duas vezes, o `ssh` volta a não
  perguntar (`BatchMode`) até a senha ser ligada de novo, ou guardada de novo noutro minuto. Cada tentativa errada é
  um login falho lá, e servidores fecham a porta a um endereço que insiste (o fail2ban; o `PerSourcePenalties` do
  próprio OpenSSH, ligado desde o 9.8, depois de uns três). Um askpass que só recusasse não bastaria: o login falha lá
  do mesmo jeito (o OpenSSH 10 o registra como `Failed none`).
- `keep host testar <nome> [--json]` diz se o Keep de lá responde e, se não, por quê: `senha` (o servidor só entra com
  senha e não há uma ligada, ou a ligada não entrou), `chave-do-host`, `sem-keep` ou `sem-conexao`.
- Nos apps: quando um host deixa de responder, o app pergunta o porquê ao `keep host testar`; se é a senha, abre a
  folha de senhas (no Windows, o cartão) dizendo de que servidor é, com o nome do host (ou o da senha recusada) no
  campo e o teclado na senha. Guardada, ela é ligada ao host, que é perguntado de novo na hora. Um Cancelar vale até o
  app abrir de novo.
- A senha ligada a um host é uma das senhas da IA: as abas também a veem pelo nome e podem usá-la (`keep ia senha
  usar`). Uma senha que a IA não deve ter não se guarda no Keep.
- Provado com o OpenSSH 10.3 deste Mac: contra um sshd do teste sem PAM, que recusa toda senha
  (`tools/remoto-test.sh`: o `ssh` pede ao `keep` e manda a senha uma vez; recusada duas vezes, não manda mais, e o
  sshd não fecha a porta), e contra um servidor SSH de rascunho que aceita a senha (o `keep host testar` entra, e o
  `keep host servir` lista e cria lá). Não provado: um servidor real com PAM, o `ssh.exe` do Windows com o
  `SSH_ASKPASS`, e um cliente Linux, que não guarda senhas (`keep ia senha` só existe no macOS e no Windows).

### Instalar no servidor (sem root)

`keep host instalar srv [--de PASTA]` põe o `keep` e o `keepd` em `~/.local/bin` de lá. Sem `--de`, vão os deste
computador, quando o de lá roda o mesmo sistema no mesmo processador (`uname -sm`: um Mac mini a partir deste Mac);
um servidor Linux pede os do `tools/build-linux.sh` (`--de dist/linux-x86_64`, ou `aarch64`), e um FreeBSD os do
`tools/build-freebsd.sh` (`--de dist/freebsd-x86_64`, ou `aarch64`). Cada arquivo é
gravado ao lado e renomeado por cima, então um `keep` rodando lá segue rodando. Depois, o instalador confere que a
ponte responde. O keepd que já rodava lá segue o antigo até ser reiniciado.

### Servidor FreeBSD

`tools/build-freebsd.sh` compila o `keep` e o `keepd` para o FreeBSD 14 (x86_64 e aarch64) a partir de um Mac, com o
Zig 0.16 e o libghostty-vt do commit fixado (`vendor/build-vt.sh`), em `dist/freebsd-<arch>`; então
`keep host instalar srv --de dist/freebsd-x86_64`. Lá, sem `/proc` montado, o keepd lê a pasta e o nome do programa
de cada aba pelo `sysctl` (`kern.proc.cwd` e `kern.proc.pid`, como o `procstat`), e o socket vai em `$TMPDIR` ou
`/tmp`, como no Linux.

### Servidor Windows

O keepd do Windows atende num pipe nomeado, e o `keep ponte` de lá liga a entrada e a saída do OpenSSH a ele: anexar,
listar, os comandos com `--host` e os apps vão pela ponte, como num Linux.

1. No Windows, num PowerShell de administrador, o servidor do OpenSSH:
   `Add-WindowsCapability -Online -Name OpenSSH.Server~~~~0.0.1.0`, `Start-Service sshd` e
   `Set-Service sshd -StartupType Automatic`.
2. A chave pública deste computador em `%USERPROFILE%\.ssh\authorized_keys` (num usuário administrador, em
   `C:\ProgramData\ssh\administrators_authorized_keys`).
3. O conteúdo da pasta `bin` do Keep para Windows instalado, a do lado do executável do app (o `keep.exe`, o
   `keepd.exe` e o ConPTY que vai com eles), copiado para `%USERPROFILE%\.local\bin`.
4. Aqui: `keep host add win ana@pc-windows --windows`; daí `keep win:projeto`, `keep ls --host win` e os apps.

Com um host `--windows`, a linha remota é `.local\bin\keep.exe ponte --subir`, a partir da pasta do usuário, onde o
OpenSSH começa a sessão: um caminho que o `cmd` (o shell padrão do OpenSSH de lá) e o PowerShell leem igual.
`KEEP_REMOTO_KEEP` deste lado dá outro caminho, sem espaços. As palavras de um comando (`keep enviar --host win …`)
só vão com letras, dígitos e `._:/\=+-@`, porque cada shell de lá lê aspas, `%`, `^`, `&` e `$` a seu modo; as
outras são recusadas antes de conectar. `keep host instalar` e `keep cp` pedem um `sh` lá e dizem isso. O keepd sobe
na primeira ponte, fora do Job da sessão quando o Windows deixa (`CREATE_BREAKAWAY_FROM_JOB`); se não deixar, sai
quando a conexão acaba.

### Parear dois computadores por código

Para alcançar um computador sem mexer no `~/.ssh` de nenhum dos dois (desenho em `docs/tailscale.md`):

1. Lá, no computador a alcançar, com o SSH ligado e fora de uma aba do Keep: `keep host parear --encaminhar`. Mostra o código
   `keep-parear:1?…`, a impressão digital do computador e a linha pronta para o outro; vale uma vez, por 10 minutos.
2. Aqui: `keep host adicionar '<código>'` (ou `keep host adicionar -`, com o código na entrada). Mostra a impressão
   digital e pergunta se é a mesma que lá; `--sim` dispensa a pergunta, `--nome` dá outro nome ao host.
3. Daí em diante: `keep <nome>:projeto`, `keep ls --host <nome>`, os apps.

- Aqui, o Keep entra com uma chave própria (`~/.config/keep/ssh/id_ed25519`, feita na primeira vez, nunca a sua) e
  só aceita a chave de host do código, guardada no `known_hosts` do Keep (na mesma pasta) pelo nome do host, que vale
  em qualquer endereço dele. O host guarda a porta e o caminho do `keep` de lá. O `~/.ssh` não é lido nem gravado.
- Lá, a chave daqui entra na `authorized_keys` como `restrict` (a ponte e os comandos, sem terminal nem
  encaminhamento), ou `restrict,port-forwarding` com `--encaminhar`, de que o `keep encaminhar` e o `localhost` do
  `keep abrir` precisam.
- O código traz os endereços do computador, o da tailnet primeiro, e fica o primeiro que responde com a chave do
  código; um endereço onde responde outra chave é pulado. O código usado, vencido ou cancelado não entra.
- Revogar: lá, apagar a linha `keep-aparelho:<nome daqui>` da `authorized_keys`; aqui, `keep host rm <nome>` tira o
  host e a chave de host dele.
- Provado por `tools/parear-test.sh`, com um sshd de teste neste Mac nos dois papéis. Não provado entre dois
  computadores de verdade, nem pela tailnet. Só no Mac e no Linux: no Windows, `keep host adicionar` diz que ainda
  não (`docs/paridade-windows.md`).

### Parear o celular pela janela

No Mac, clique no botão **Parear o celular**, ao lado do envelope no topo, ou use **File > Parear o celular…**.
A folha é arrastável e não bloqueia o terminal. Ela mostra o QR, o mesmo código de texto do `keep host parear`, a
impressão digital do computador e a hora em que vence. Se o Login Remoto não responder, a folha avisa e permite tentar de novo com **Gerar outro**. No celular,
escaneie o QR ou cole o código e confira a impressão digital antes de confirmar.

O código serve uma vez e vence em dez minutos. Ao parear ou vencer, a folha fecha sozinha. Fechar ou clicar em
**Gerar outro** invalida o código anterior. O código passa por um pipe privado até a folha, sem entrar no terminal,
nos logs ou no registro de eventos. O comando recusa pedidos de dentro de uma aba do Keep ou do Claude Code, como
o cadastro de e-mail. O terminal externo continua aceito no Mac e no Linux.

No Windows, o botão abre uma folha que explica a limitação. A geração e o aceite ainda dependem das permissões
Unix e de comandos SSH para `sh` (ver [paridade](paridade-windows.md)).

## TERM e terminfo

- O keepd de lá chama o terminal de `xterm-ghostty` só se a descrição estiver instalada lá; sem ela, de
  `xterm-256color` (`term_name` em `crates/keepd/src/workspace.rs`), e nada quebra num servidor sem a entrada.
- `keep host instalar` instala a descrição lá (`infocmp -x xterm-ghostty | tic -x -`, em `~/.terminfo`) quando este
  computador a tem e o de lá não; daí os programas de lá têm o teclado e as cores completos.

## Fatias

1. **Este desenho, o transporte por SSH, anexar e listar** (0.3.122): `keep <host>:<workspace>`, `keep <host>:`,
   `keep ls --host`, a ponte, o par conferido, o socket fora do `/run/user` e o keepd em sessão própria.
2. **Reconexão e hosts nomeados** (0.3.123): o anexo que se refaz sozinho depois de uma queda, com a tela restaurada
   pelo repintar do keepd; `keep host add|rm|ls`; `keep host instalar` (binários pelo sistema e processador,
   terminfo); `ver`, `enviar` e `esperar` com `--host`.
3. **`keep cp [-r]`, `keep encaminhar -L/-R` e `keep abrir`** (0.3.125): cópia como fluxo tar que aparece inteira ou
   não aparece; encaminhamento por uma conexão própria, refeita depois de cada queda; `keep abrir URL|ARQUIVO` rodado
   numa aba (ou `BROWSER="keep abrir"`) abre onde a aba está à vista, com o `localhost` dos retornos de OAuth
   encaminhado antes.
4. **Os apps** (0.3.128): o seletor (⌘P) e a barra lateral listam os workspaces dos hosts nomeados com o selo de um
   servidor, e a aba de um host fora do ar diz `sem conexão com <host>`; `keep host servir`.
5. **Servidor que só entra com senha** (0.3.142): `keep host senha` e `keep host testar`, o `keep` como askpass do
   `ssh`, a folha de senhas aberta pelo servidor nos apps, e a espera crescente entre as perguntas a um host fora.
6. **Servidor FreeBSD e servidor Windows** (0.3.143): `tools/build-freebsd.sh`, o keepd lendo as abas pelo `sysctl`,
   `keep host instalar` sabendo do FreeBSD; a ponte no Windows e `keep host add … --windows`, com a linha para o
   shell de lá.
7. **Parear dois computadores por código** (0.3.147): `keep host adicionar` sobre o `keep host parear` do app do
   Android (0.3.146), e `keep host parear --encaminhar`.

## Fora destas fatias

- **Tailscale embutido:** não é viável hoje (`docs/tailscale.md`); o Keep usa o Tailscale do sistema, pelo sshd no
  endereço da tailnet ou pelo Tailscale SSH, sem mudança. O pareamento por código veio na fatia 7.
- **Parear pelos apps:** o pareamento entre computadores é pela linha de comando; nem o app do Mac nem o do Windows
  têm um botão para ele.
- **Guarda do TERM para o `ssh` comum** (a do Rex: um `Include` no `~/.ssh/config` com `SetEnv TERM=xterm-256color`
  para os hosts sem a descrição): as abas do Keep só se dizem `xterm-ghostty` quando a descrição está instalada neste
  computador (neste Mac, hoje, dizem `xterm-256color`, e o `ssh` comum já leva esse), e a guarda pede mexer no
  `~/.ssh/config` da pessoa. Fica para quando houver o caso.

- **Cliente `keep` no Windows anexando a `host:workspace`, `ponte` e `abrir`:** a biblioteca padrão do Rust não tem
  par de sockets no Windows e o OpenSSH de lá não tem `ControlMaster`. Lá valem `keep host`, `keep host servir`
  (uma conexão ssh por pergunta), `cp`, `encaminhar` e o `--host` dos comandos de controle
  (`docs/paridade-windows.md`).
- **`keep host instalar` e `keep cp` num servidor Windows:** os dois mandam scripts de `sh` e um fluxo `tar`. Lá, a
  instalação é copiar a pasta `bin` (acima), e a cópia, o `scp` ou o `sftp` do OpenSSH.
