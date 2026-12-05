# Modos do servidor (Linux e FreeBSD)

Num servidor, o keepd roda de um de três jeitos. Nos três, cada usuário só alcança os próprios workspaces. Quem
garante isso é o sistema operacional (processos de usuários diferentes, sockets que só o dono abre), não uma lista de
permissões do Keep.

| Modo | Quem sobe o keepd | Quando | Quem liga |
|---|---|---|---|
| Pessoal (padrão) | o `keep`, ou o `keep ponte --subir` do ssh | no primeiro uso | ninguém |
| Login | o gerenciador da sessão do usuário | no login | o usuário |
| Compartilhado | o serviço `keepd --sistema`, um keepd por usuário | no primeiro uso de cada um | o administrador |

## A separação por usuário (vale para os três)

- **Um keepd por usuário, rodando como ele.** As abas de um usuário são filhas de um processo dele: um defeito no
  keepd não dá a ninguém as teclas ou a tela de outro, porque o kernel separa os processos.
- **Um socket por usuário, só dele.** No pessoal e no login, `keep-<usuário>.sock` em `$TMPDIR` ou `/tmp`, modo 0600.
  No compartilhado, `/run/keep/u/<uid>/keep.sock` (FreeBSD: `/var/run/keep/u/<uid>/keep.sock`), numa pasta do
  usuário com modo 0700, dentro de `u/`, do root, com modo 0711 (atravessa, não lista).
- **O SO diz quem conectou.** O keepd só atende o próprio usuário ou o root (`SO_PEERCRED` no Linux, `getpeereid` no
  FreeBSD e no macOS: `peer_is_owner`), e o cliente só fala com um keepd do próprio usuário (`net::connect`), então
  ninguém se passa pelo keepd de outro num `/tmp` compartilhado.
- **Pelo ssh**, a sessão é do usuário que o sshd autenticou, e o `keep ponte` dela só alcança o keepd desse usuário.

## Compartilhado

O serviço `keepd --sistema [--grupo keep]` roda como root e só faz isto:

1. Escuta em `/run/keep/sistema.sock` (FreeBSD: `/var/run/keep/sistema.sock`), modo 0660, grupo `keep`: só os
   membros do grupo conectam. O socket nasce 0600 e só depois é aberto ao grupo.
2. A cada conexão, lê o uid de quem conectou pelo kernel, nunca pelo que o cliente diz (o serviço não lê nada da
   conexão), e recusa o root e quem não é do grupo.
3. Se o keepd desse uid não responde, sobe um: cria `u/<uid>/` (dono o usuário, 0700; uma que já exista com outro
   dono, outro modo ou que seja um link é recusada, não consertada) e, no processo filho, os grupos do usuário,
   `setgid` e `setuid` (e confere que voltar a root falha), o ambiente refeito do `passwd` (`HOME`, `USER`, `LOGNAME`,
   `SHELL`, um `PATH` padrão e `LANG`), `umask 022`, a pasta pessoal como pasta de trabalho, e o keepd de sempre com
   `KEEP_SOCKET` na pasta do usuário. O keepd abre a própria sessão (`setsid`), como em qualquer modo.
4. Responde `pronto` (ou `erro <motivo>`) e fecha. O cliente conecta então ao socket do próprio usuário, onde vale a
   conferência de sempre.

O código que roda como root não lê nem escreve nada das abas: aceita a conexão, lê o uid e sobe um processo. O
cliente (`keep`, `keep ponte --subir`, e por eles os apps via ssh) usa o compartilhado quando `sistema.sock` existe,
o usuário pode escrever nele (é do grupo) e `KEEP_SOCKET` não foi dado; o root e quem não é do grupo seguem no
pessoal. O cliente só acredita num `sistema.sock` do root, e só num keepd do próprio usuário.

Diferenças em relação a um login: o keepd subido pelo serviço não passa pelo PAM, então as abas não têm
`XDG_RUNTIME_DIR`, os limites do `pam_limits`, o cgroup da sessão, tíquetes do Kerberos nem o agente do ssh de quem
conectou. Quem precisa disso usa o modo login. Um keepd pessoal que já rodava antes de o serviço ser ligado segue
rodando, com as abas dele; `KEEP_SOCKET=/tmp/keep-<usuário>.sock keep` o alcança.

Ligar: `tools/servidor/keep-sistema.service` (systemd) ou `tools/servidor/keep_sistema` (rc.d do FreeBSD), com o
`keep` e o `keepd` em `/usr/local/bin`, e o grupo `keep` (`groupadd keep`; FreeBSD: `pw groupadd keep`) com os
usuários que podem usar. Parar ou reiniciar o serviço não derruba os keepds dos usuários.

O teste é `tools/servidor-test.sh`, num contêiner Debian (o docker do OrbStack) com o build do
`tools/build-linux.sh`: o socket do serviço e as pastas com dono e modo certos; o keepd de cada um rodando como ele,
com todos os uids dele, o ambiente dele e sem grupo do root; a aba rodando como o usuário; um usuário não vê nem
alcança o keepd de outro; quem não é do grupo e o root seguem no pessoal; uma pasta que o serviço não fez é recusada.
Não provado: num FreeBSD de verdade (o mesmo código, com `getpeereid` e `/var/run`), e com o systemd e o rc.d
ligando o serviço.

## Login

- **Linux com systemd:** `tools/servidor/keepd.service` em `~/.config/systemd/user/` e
  `systemctl --user enable --now keepd`. O keepd sobe no login, com o ambiente da sessão, e sai com o último logout;
  com `loginctl enable-linger <usuário>`, sobe no boot e fica.
- **FreeBSD** (sem gerenciador de sessão por usuário): no `~/.profile` (sh) e no `~/.login` (csh), a linha
  `~/.local/bin/keep ls >/dev/null 2>&1`, que sobe o keepd se ele não está de pé.

O login e o compartilhado são alternativas: com o serviço ligado, um usuário do grupo vai pelo compartilhado.
