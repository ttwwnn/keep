---
name: keep
description: Skill nativa do Keep para dirigir o terminal pela linha de comando — lista as abas e workspaces, lê a tela de outra aba, digita nela, espera um comando terminar, roda um comando numa aba e pega o código de saída, divide painéis, abre, renomeia, move e fecha abas, e marca o estado da própria aba. Use quando o usuário pedir para olhar, acompanhar ou mandar algo para outra aba ou workspace do Keep, para rodar um comando numa aba à parte e esperar o resultado, ou quando esta conversa roda dentro do Keep (variável KEEP_WORKSPACE) e precisa de outra aba.
---

<!-- Skill nativa instalada e atualizada pelo Keep (keep ia automacao keep), sem chave de desligamento. -->

# Keep

O Keep é um terminal cujos shells moram num daemon (o `keepd`), organizados em workspaces e abas; uma aba pode ser
dividida em painéis, cada um com número próprio. O comando `keep` vê e dirige essas abas sem abri-las.

## Antes do primeiro uso

1. Ache o `keep`: `KEEP="${KEEP_IA_BIN:-$(command -v keep || echo /Applications/Keep.app/Contents/Resources/keep)}"`.
   No Windows ele está no PATH das abas do Keep.
2. `"$KEEP" quem --json`: a versão, o daemon e a aba em que você está (`aqui`). O erro `sem-keepd` (saída 4) diz que
   o Keep não está rodando: não o suba você.
3. `"$KEEP" api llms`: o guia completo, gerado pelo próprio `keep` instalado (métodos, campos, limites, erros). Onde
   ele e esta página divergirem, vale ele.

## Comandos

W é o workspace e A a aba ou painel (o número de `keep ls --json`, ou o nome). Todos aceitam `--json`.

- `keep ls --json`: todas as abas, com estado (`idle`, `running`, `exited`), pasta, comando e a IA que roda nelas.
- `keep ver W A [--linhas N]`: a tela da aba, em texto.
- `keep enviar W A --texto "..." --tecla enter`: digita, na ordem dada; Enter só com `--tecla enter`, menos numa aba com uma IA: ali o texto é uma mensagem e vai com o Enter.
- `keep esperar W A [--tempo S] [--ate TEXTO]`: espera o comando acabar (e dá o código de saída) ou o texto aparecer.
- `keep rodar W A --esperar [--tempo S] -- COMANDO`: digita o comando no prompt, espera e sai com o código dele.
- `keep dividir W A [--abaixo]`: um painel novo ao lado (ou abaixo); devolve o número dele.
- `keep aba nova W [--pasta P] [--nome N]`, `keep aba renomear W A NOME`, `keep aba mover W A --para W2`
  (ou `--junto B [--abaixo]`, ou `--solta`), `keep aba fechar W A`.
- `keep estado "texto" --nivel trabalhando|bloqueado|concluido|parado`, `keep estado --limpar`: o estado da sua aba
  (o de outra, só se o usuário pedir: `--workspace W --aba A`). O link ou o arquivo que o usuário pediu, entregue:
  `keep estado "<link ou caminho>" --nivel concluido`, o único fim que avisa o celular dele, e só na aba geral (ou num
  workspace sem ela): a aba comum diz o link ou o caminho na resposta, e a geral o entrega.
- `keep api listar`, `keep api descrever <método>`, `keep api chamar <método> '<json>'`: o mesmo em JSON, com o
  esquema de entrada e de saída de cada método.

Saída: 0 feito; 1 falhou ou o tempo acabou; 2 entrada inválida; 3 aba ou workspace não achados, ou ambíguos; 4 o Keep
não está rodando. Com `--json`, o erro vem em `erro` e `mensagem`.

## Regras

- Olhe antes de agir: `ls --json` e `ver` dizem o que roda na aba. Não digite em aba alheia sem que o usuário peça;
  uma aba com `ia` preenchido é de outro agente.
- Trabalhe numa aba sua: `dividir` a partir da sua (`quem` → `aqui`) ou `aba nova`, rode lá e feche com `aba fechar`
  o que você abriu ao terminar. Não feche, mova nem renomeie abas que você não abriu sem pedido.
- `rodar` só digita no prompt do shell (aba `idle`) e recusa aba ocupada (`ocupada`); para responder a um programa
  interativo, use `enviar` e confira com `ver`.
- Dê prazo: `--tempo` em `esperar` e em `rodar --esperar` (padrão 300 s). Espera mais longa vai em segundo plano.
- O código de saída só vem quando o shell o anuncia (o zsh das abas do Keep o faz); `codigo: null` não garante
  sucesso: confira a tela com `ver`.
- Nunca mande senha, token ou outro segredo por `enviar` ou `rodar`: o texto fica na tela e no histórico da aba.
- Abas de outro computador: o mesmo comando com `--host H` (um host de `keep host ls`, `user@host` ou um `Host` do
  `~/.ssh/config`; `estado` com `--workspace` e `--aba`); quem responde é o `keep` de lá. Saída 5 diz que o ssh não
  chegou, ou que o `keep` de lá falta ou é antigo demais (`keep-antigo`): não insista, diga ao usuário.
