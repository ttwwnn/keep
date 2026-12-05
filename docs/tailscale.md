# Tailscale e pareamento por código

Conclusão (avaliada em 05/12/2026): um Tailscale embutido no keepd não é viável hoje. O Keep usa o Tailscale do
sistema (o endereço da tailnet, o MagicDNS e, onde existe, o Tailscale SSH) e pareia um computador com outro por um
código que passa pelo SSH que já existe: nenhuma porta nova, nenhum segredo do Keep, e quem entra é conferido em toda
conexão.

## Por que não embutir

Há três caminhos para o keepd servir numa tailnet sem o app do Tailscale:

- **tailscale-rs** (crate `tailscale`, da própria Tailscale, em prévia desde abril de 2026). O README diz "This
  software is unstable and insecure" e pede para não usá-lo em produção: criptografia não auditada, sem garantia de
  compatibilidade. Não roda em BSD e ainda não identifica o par de uma conexão (a busca de pares está em "Coming
  Soon"), então o keepd não saberia quem conectou.
- **libtailscale** (biblioteca C oficial): é o `tsnet` do Go compilado como biblioteca, com um runtime do Go inteiro
  dentro do keepd, o processo que segura todas as abas, e Go com cgo na compilação de cada alvo.
- **Sidecar do `tsnet`** (o que o Rex faz, mas fora do keepd): um programa em Go ao lado do keepd que entra na tailnet
  em espaço de usuário e pergunta ao `tsnet` quem conectou (`WhoIs`) antes de ligar a pessoa ao keepd. É o único
  tecnicamente viável, mas traz o Go à compilação de cada alvo, um binário a mais para assinar e uma cópia do
  Tailscale que só se atualiza quando o Keep sai de novo.

Os três fariam do Keep um nó da tailnet (chave e estado próprios, aprovado por chave de autenticação ou login no
navegador), escutando numa porta nova, com uma camada de autenticação do Keep (usuário da tailnet ligado a usuário do
sistema) onde o SSH já tem uma. O ganho é só dispensar o app do Tailscale, que quem tem a tailnet já tem.

Refazer a avaliação quando o tailscale-rs sair da prévia sem o aviso de inseguro, identificar o par (o `WhoIs`) e
rodar no FreeBSD. O sidecar só vale se alguém precisar do Keep numa tailnet sem poder instalar o Tailscale, e então
com uma revisão de segurança própria, porque seria a porta de entrada do Keep.

Fontes: [anúncio do tailscale-rs](https://tailscale.com/blog/tailscale-rs-rust-tsnet-library-preview),
[crate `tailscale`](https://docs.rs/crate/tailscale/latest), [libtailscale](https://github.com/tailscale/libtailscale),
[Tailscale SSH](https://tailscale.com/docs/features/tailscale-ssh).

## O que o Keep usa do Tailscale do sistema

- **O sshd do sistema no endereço 100.x** funciona como em qualquer endereço (`docs/remoto.md`): o sshd confere a
  chave, e o keepd confere o dono do outro lado do socket (`peer_is_owner`).
- **O Tailscale SSH** (só no Linux e no tailscaled de código aberto do macOS; não no Windows nem no FreeBSD) atende a
  porta 22 do 100.x com uma chave de host própria, distribuída pela tailnet, e decide cada conexão pela política
  (`accept`, ou `check` com `checkPeriod`, que pode ser `always`). A sessão vira um usuário do servidor e a
  `authorized_keys` não é lida: a ponte do Keep funciona por ele sem mudança (`keep srv:projeto`), e quem entra é quem
  a política deixa.

## Pareamento por código

O mesmo código serve ao app do Android (0.3.146) e ao `keep host adicionar` (0.3.147; o uso em `docs/remoto.md`):

1. **`keep host parear`**, no computador a alcançar, põe na `authorized_keys` uma chave ed25519 de uso único, restrita
   (`restrict,command="keep host aceitar-aparelho …"`) e vencida em 10 minutos, e mostra um QR e o texto
   `keep-parear:1?…` com o nome, o usuário, a porta, os endereços (o da tailnet primeiro), a chave do host, o caminho
   do `keep` de lá e a semente da chave de uso único.
2. **`keep host adicionar`**, no outro computador, lê o texto (colado ou de `-`, a entrada padrão: um computador não lê
   o QR), mostra a impressão digital da chave do host e só segue com a confirmação; entra com a chave de uso único e
   com um `known_hosts` que só tem a chave do código (`StrictHostKeyChecking=yes`), troca a linha de uso único pela
   chave do Keep deste computador (ed25519 em `~/.config/keep/ssh/`, nunca a pessoal) e grava o host em `hosts.json`
   com a porta e o caminho do `keep` de lá; a chave do host fica no `known_hosts` do Keep, pelo nome do host
   (`HostKeyAlias`). O `~/.ssh` não é tocado. Para o `ssh` do sistema, o código traz também a metade pública da chave
   de uso único (`tk`): o arquivo de chave privada do OpenSSH leva as duas.
3. **Em toda conexão**, o `ssh` confere a chave do host contra a do código, o sshd confere a chave do Keep e o keepd
   confere o uid. Revogar é apagar a linha `keep-aparelho:` da `authorized_keys`.

A chave entra com `restrict` (sem terminal, encaminhamento nem agente), o que basta à ponte. O `keep encaminhar` e o
`localhost` do `keep abrir` precisam de encaminhamento de porta: `keep host parear --encaminhar` grava
`restrict,port-forwarding`.
