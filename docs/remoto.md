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
  estiver rodando, como o `keep` faz aqui.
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
- As tentativas não pedem senha (`BatchMode`) nem escrevem na tela: com chave ou agente, a volta é sozinha; com
  senha, a linha de queda fica até o `Ctrl+\`, e `keep srv:projeto` reconecta pedindo a senha.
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
  host servir` quando precisa; ele sai sozinho depois de 10 minutos sem conexão. Sem senha (`BatchMode`): o host
  precisa entrar por chave ou agente.
- O app pergunta a cada host em segundo plano, a cada volta da consulta, e a lista que ele usa leva o último retrato
  de cada um: uma mudança feita aqui, que relista na hora, não tira da janela as abas de lá.
- Enquanto um host não responde, as abas dele dizem `sem conexão com <host>` no estado da aba (a cor e o texto de uma
  aba esperando alguém, ao lado do título e na dica), e as ações sobre elas falham na hora em vez de esperar a rede.
  Quando ele volta, o estado de lá volta.
- No Mac, a superfície de uma aba remota anexa pelo cliente `keep` (o `.keep-attach` leva `host:workspace`), com a
  reconexão de sempre e sem o guardar da aba quando a superfície some (o revezador vive no cliente). No Windows, o
  anexo vai pelo `keep host servir`, sem reconexão: a aba que cai fecha, e o seletor a abre de novo.
- As abas de lá não carregam processos daqui (o pid do shell vai zerado), e a Lixeira das worktrees não olha para
  elas. O ⇧⌘T reabre a última aba fechada no computador dela; a busca em tudo é só deste computador.

### Instalar no servidor (sem root)

`keep host instalar srv [--de PASTA]` põe o `keep` e o `keepd` em `~/.local/bin` de lá. Sem `--de`, vão os deste
computador, quando o de lá roda o mesmo sistema no mesmo processador (`uname -sm`: um Mac mini a partir deste Mac);
um servidor Linux pede os do `tools/build-linux.sh` (`--de dist/linux-x86_64`, ou `aarch64`). Cada arquivo é
gravado ao lado e renomeado por cima, então um `keep` rodando lá segue rodando. Depois, o instalador confere que a
ponte responde. O keepd que já rodava lá segue o antigo até ser reiniciado.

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

## Fora destas fatias

- **Guarda do TERM para o `ssh` comum** (a do Rex: um `Include` no `~/.ssh/config` com `SetEnv TERM=xterm-256color`
  para os hosts sem a descrição): as abas do Keep só se dizem `xterm-ghostty` quando a descrição está instalada neste
  computador (neste Mac, hoje, dizem `xterm-256color`, e o `ssh` comum já leva esse), e a guarda pede mexer no
  `~/.ssh/config` da pessoa. Fica para quando houver o caso.

- **Cliente `keep` no Windows anexando a `host:workspace`, `ponte` e `abrir`:** a biblioteca padrão do Rust não tem
  par de sockets no Windows e o OpenSSH de lá não tem `ControlMaster`. Lá valem `keep host`, `keep host servir`
  (uma conexão ssh por pergunta), `cp`, `encaminhar` e o `--host` dos comandos de controle
  (`docs/paridade-windows.md`).
- **Servidor Windows:** a linha remota é `sh`, e o keepd do Windows atende num pipe nomeado.
