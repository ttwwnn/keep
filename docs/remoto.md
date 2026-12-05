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
keep ver --host srv projeto 1           # ver, enviar e esperar rodam lá (README, controle)
keep host [ls] [--json] | keep host rm srv
```

- `srv` é um host nomeado ou um destino do `ssh`: `usuario@host` ou um `Host` do `~/.ssh/config` (porta, chave,
  `ProxyJump` e Tailscale ficam lá). Um workspace deste computador com o nome exato `srv:projeto` continua sendo
  deste computador. O nome dado com `keep host add` vale antes de um `Host` do `~/.ssh/config` com o mesmo nome.
- Com `--host`, `ls`, `ver`, `enviar` e `esperar` rodam lá e saem com os códigos de lá, ou com 5 quando o `ssh` não
  chega ou não acha um `keep` lá (com `--json`, `erro` é `sem-conexao` ou `sem-keep`).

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
3. **`keep cp [-r]`, `keep encaminhar -L/-R` e `keep abrir`:** cópia como fluxo tar atômico (grava ao lado e
   renomeia); encaminhamento pela conexão compartilhada (`ssh -O forward`), refeito depois de uma queda; `keep abrir
   URL|ARQUIVO` rodado no servidor (ou `BROWSER="keep abrir"`) abre no Mac por uma sequência na saída da aba que o
   cliente anexado intercepta, com o `localhost` dos retornos de OAuth encaminhado antes de abrir.
4. **Os apps:** o seletor (⌘P) e a barra lateral listam os hosts com um selo, e o estado da conexão aparece na aba.

## Fora destas fatias

- **Guarda do TERM para o `ssh` comum** (a do Rex: um `Include` no `~/.ssh/config` com `SetEnv TERM=xterm-256color`
  para os hosts sem a descrição): as abas do Keep só se dizem `xterm-ghostty` quando a descrição está instalada neste
  computador (neste Mac, hoje, dizem `xterm-256color`, e o `ssh` comum já leva esse), e a guarda pede mexer no
  `~/.ssh/config` da pessoa. Fica para quando houver o caso.

- **Cliente no Windows:** a biblioteca padrão do Rust não tem par de sockets no Windows e o OpenSSH do Windows não
  tem `ControlMaster`; `keep ls --host` diz isso e sai com 2 (`docs/paridade-windows.md`).
- **Servidor Windows:** a linha remota é `sh`, e o keepd do Windows atende num pipe nomeado.
