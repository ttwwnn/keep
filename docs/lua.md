# Configuração e automação em Lua

Um arquivo `config.lua`, escrito pela pessoa, que diz ao Keep os atalhos, o tema e a fonte; que abre workspaces e abas
prontos ao subir; e que reage a eventos (aba nova, comando que terminou, estado que mudou, host que conectou) chamando
as mesmas funções da CLI de controle. É o `init.lua` do Rex, com a segurança antes de tudo. Três fatias, cada uma um PR:
(1) ler e conferir o arquivo e o `keep.config`; (2) layouts e eventos; (3) os apps.

## Onde fica

`KEEP_CONFIG`, se dado (o caminho do próprio arquivo); senão `config.lua` em `$XDG_CONFIG_HOME/keep/`, ou em
`~/.config/keep/` (macOS e Linux) ou `%APPDATA%\keep\` (Windows). É a pasta do `atalhos.json` (docs/atalhos.md).
`require "nome"` carrega `nome.lua` da mesma pasta (`require "a.b"`: `a/b.lua`).

## Decisões

- **Lua 5.4 pelo [mlua](https://github.com/mlua-rs/mlua), com o Lua embutido** (`lua54` + `vendored`): o Lua compila das
  fontes junto com o `keep`, com o compilador C que o projeto já usa (o do Xcode, o MSVC, o zig da compilação para
  Linux), e nada precisa estar instalado na máquina. O Rex usa Lua 5.1; um arquivo dele roda quase igual aqui (`unpack`
  virou `table.unpack`; não há `setfenv` nem `loadstring`). O Luau traria um sandbox pronto, mas é C++ e pesa mais que o
  dobro; os intérpretes em Rust puro ainda não cobrem a linguagem inteira.
- **O Lua roda num processo à parte, nunca no keepd nem dentro de um app.** Quem roda é o próprio `keep` (`keep lua …`):
  um erro do arquivo, um laço sem fim ou uma queda encerram aquele processo e mais nada. O keepd e as abas não notam, e o
  app continua com a última configuração que deu certo.
- **O que a API expõe é dado, não poder.** Na fatia 1, o arquivo só preenche `keep.config`, que o `keep` confere e
  entrega em JSON. Na fatia 2, o que mexe nas abas passa pelas mesmas funções da CLI de controle e da `keep api`, com as
  validações delas: o texto vai ao programa da aba como de um teclado, e nada roda no computador além disso.

## Segurança

- **Bibliotecas:** só `string`, `table`, `math`, `utf8` e a base, esta sem `dofile`, `loadfile`, `load`,
  `collectgarbage` e `warn`, e `string` sem `dump`. Não há `io`, `os`, `package`, `debug` nem `coroutine`: nada abre
  arquivo, conexão ou processo, nem lê o ambiente. `print` escreve na saída de erro.
- **`require` só da pasta da configuração:** o nome é de letras, dígitos e `_`, com `.` entre pastas (nada de `..` nem
  caminho absoluto); o módulo é lido como o próprio arquivo (abaixo), sempre como texto (bytecode é recusado: com ele se
  sai da máquina virtual), roda uma vez, e o que volta a pedir a si mesmo é erro.
- **Limites, por execução:** 32 MiB de memória, 20 milhões de instruções (o arquivo inteiro, ou cada chamada de uma
  função de evento) e um relógio de 5 s que encerra o processo. O limite das instruções diz onde um laço sem fim
  estava; o relógio para o resto: o que roda em C (uma busca de padrão) não conta instruções, e um laço que pega o erro
  com `pcall` e tenta de novo passa do limite sem parar. O Lua sai otimizado também no build de depuração
  (`Cargo.toml`), para que as instruções acabem bem antes do relógio: 20 milhões levam cerca de 0,2 s.
- **O arquivo só vale se for do usuário e ninguém mais o gravar:** um arquivo comum, do usuário (ou do root, como o que um
  nix põe no lugar), sem escrita para o grupo e os outros, numa pasta igual (`chmod go-w`). No Windows: dono o usuário
  (ou Administradores, ou o sistema), e Todos, Usuários autenticados e Usuários sem escrita na lista de acesso. O texto é
  lido do mesmo arquivo aberto que foi conferido, até 1 MiB. Cada `require` passa pela mesma conferência. O que não
  passa não é lido, e o motivo é dito.
- **Erro nunca derruba:** erro de Lua (sintaxe, chamada a `nil`, limite) invalida o arquivo inteiro, e quem lê fica com o
  que tinha. Uma entrada errada em `keep.config` (campo desconhecido, tipo errado, comando que não existe, tecla mal
  escrita ou reservada) é dita com o caminho dela e fica de fora; o resto vale.

## Fatia 1: `keep.config` e `keep lua conferir`

```lua
-- ~/.config/keep/config.lua
keep.config.tema = "Catppuccin Mocha"              -- ou { escuro = "Catppuccin Mocha", claro = "Catppuccin Latte" }
-- ou só "JetBrains Mono"; o tamanho é o número que os apps dão à fonte do terminal (o padrão do Keep é 16,25), de 6 a 48
keep.config.fonte = { familia = "JetBrains Mono", tamanho = 14 }
keep.config.atalhos.splitRight = "cmd+e"           -- comandos e teclas de docs/atalhos.md
keep.config.atalhos.closePane = false              -- sem tecla

if keep.sistema == "windows" then                  -- "macos", "windows", "linux"
  keep.config.atalhos.splitRight = "ctrl+shift+e"
end
```

- Os atalhos seguem docs/atalhos.md: os comandos da paleta, a tecla em texto e as mesmas recusas dos apps (do terminal,
  do sistema, do Keep, desligada), lidos do mesmo `atalhos.cases.json` que os testes dos apps rodam. A tecla padrão do
  próprio comando é sempre aceita. Um comando que só existe no outro sistema é dito; uma tecla dada a dois comandos no
  arquivo deixa os dois de fora.
- Precedência, como em docs/atalhos.md: o padrão do app, depois o `config.lua`, depois o `atalhos.json` (o que se grava
  pela paleta). Tema e fonte (fatia 3): o `config.lua` vale ao subir e a cada vez que o arquivo muda; o que se escolhe na
  paleta passa por cima até a próxima mudança do arquivo.
- `keep lua conferir [ARQUIVO] [--json]` roda o arquivo e diz o resultado: `certo`, os problemas, e o que os apps vão
  tomar dele. Sai com 0 (certo, ou não há arquivo), 1 (algum problema) ou 2 (opção errada). Com `--json`, para os apps:

```json
{ "ok": false, "arquivo": "/Users/voce/.config/keep/config.lua", "existe": true,
  "config": { "tema": "Nord", "fonte": { "familia": "Menlo" }, "atalhos": { "splitRight": "cmd+e" } },
  "layouts": [{ "workspace": "api", "abas": 2 }], "eventos": { "comando_terminou": 1 },
  "problemas": ["keep.config.fonte.tamanho: é um número de 6 a 48"] }
```

  `config` é nulo quando o arquivo não rodou até o fim; sem arquivo, `existe` é `false` e `config` é `{}`. `layouts` e
  `eventos` (fatia 2) dizem o que o arquivo registrou; o `conferir` não faz layout nem roda função de evento.

## Fatia 2: layouts e eventos

```lua
keep.layout("api", {                               -- ao subir, se o workspace "api" não existir
  pasta = "~/code/api",                            -- a de cada aba que não disser outra; relativa, a partir de ~
  abas = {
    { nome = "servidor", rodar = "npm run dev" },
    { nome = "testes", rodar = "npm test -- --watch", dividir = { direita = { rodar = "git status" } } },
  },
})

keep.ao("comando_terminou", function(ev)           -- ev.workspace, ev.aba, ev.nome, ev.codigo
  if ev.codigo ~= 0 then
    keep.estado{ workspace = ev.workspace, aba = ev.aba, texto = "falhou com " .. ev.codigo, nivel = "parado" }
  end
end)
```

- `keep.layout(workspace, {...})`: o workspace que não existe é feito pelos métodos da API, aba por aba (`aba.nova`,
  `rodar`, `dividir`); um painel (`dividir = { direita = {…} }` ou `{ abaixo = {…} }`) leva `rodar` e outro `dividir`,
  até 8 divisões por aba. O que já existe (aberto antes, ou trazido de volta pela restauração) não é tocado. Cada layout
  é feito uma vez por vida do keepd: o `keep lua rodar` que sobe de novo não reabre o que a pessoa fechou, e um keepd
  novo (o computador reiniciou) é outra vez.
- Eventos, com `keep.ao(evento, função)` (várias por evento, na ordem do arquivo): `aba_nova` (`workspace`, `aba`,
  `nome`, `painelDe`), `comando_terminou` (os mesmos e `codigo`), `estado_mudou` (os mesmos, `nivel`, nulo quando o
  estado foi limpo, e `texto`), `host_conectou` e `host_caiu` (`host`). Uma função que erra é dita, e as outras seguem.
- Funções: os métodos da `keep api`, com os mesmos nomes e a mesma entrada, numa tabela (`keep api descrever <método>`
  diz cada um): `keep.ls()`, `keep.ver{…}`, `keep.enviar{…}`, `keep.esperar{…}`, `keep.rodar{…}`, `keep.dividir{…}`,
  `keep.aba.nova{…}` (e `renomear`, `mover`, `fechar`), `keep.estado{…}` (com `workspace` e `aba`, a aba a marcar;
  numa aba de volta ao prompt, `trabalhando` e `bloqueado` somem em 2 s, e `parado` e `concluido` ficam),
  `keep.quem()` e `keep.chamar(método, {…})`. Cada uma devolve a resposta e o código de saída
  (`local r, codigo = keep.rodar{…, esperar = true}`); o que dá errado é um erro de Lua, com a linha da chamada, que
  `pcall` pega. Só valem dentro de uma função de `keep.ao`: o arquivo também roda no `keep lua conferir`, a cada
  mudança, e ali nada mexe nas abas.
- Quem roda: `keep lua rodar [ARQUIVO]`, um por arquivo, com a trava `.config.lua.rodar` na mesma pasta (que guarda
  também os layouts feitos). Lê a lista do keepd a cada segundo e compara com a anterior: as abas novas, o contador de
  fins de comando de cada aba (dois comandos com o mesmo código são dois eventos) e o estado. Os hosts nomeados são
  perguntados a cada 10 s, só quando há função para eles, pelo endereço do `keep host servir` que os apps mantêm: um
  host que ninguém usa aqui não responde. O arquivo roda de novo quando muda; um que não roda deixa valendo o anterior;
  o que some encerra o `rodar` (saída 0).
- Limites por chamada: as 20 milhões de instruções e o relógio de 5 s valem para cada função de evento (e para o arquivo
  ao ser lido), contando o tempo do Lua e não o que ele espera de um método como `keep.esperar`. Passou do relógio, o
  processo sai com o motivo dito, e quem o subiu o sobe de novo; a memória (32 MiB) é a do Lua inteiro.

## Fatia 3: nos apps

- O app roda `keep lua conferir --json` ao subir e de novo quando o arquivo, ou um módulo que ele pediu ao `require`
  (feito ou não; o `conferir` os lista em `"modulos"`), é gravado, criado ou apagado: olha as marcas deles (tamanho,
  data, e no Mac o arquivo em si) a cada 2 s no Mac e a cada 1 s no Windows. Um arquivo que não roda não muda nada
  além do aviso.
- Tema, fonte e atalhos: o que o arquivo diz vale como a escolha da paleta (`terminal.json` no Mac, o estado do app no
  Windows), por cima dela até a próxima mudança do arquivo. O que o arquivo deixa de dizer volta ao que era sem ele, a
  não ser que a paleta tenha mudado depois: o app guarda o que veio do arquivo em `lua.json`, na pasta dele. Um tema
  ou uma fonte que a máquina não tem é dito e não muda nada. O tamanho é o da fonte do terminal (no Mac, o mesmo
  número que o zoom muda; no Windows, a base que o zoom multiplica). Os atalhos entram entre os do app e os do
  `atalhos.json` (docs/atalhos.md).
- O que está errado aparece no rodapé da barra lateral, numa linha amarela: o primeiro problema, com o arquivo e a
  linha (`config.lua:3: …`; o que é de `keep.config` vem com o nome do arquivo na frente) e "(e mais N)". O que uma
  função de `keep.ao` erra também, pelo que o `keep lua rodar` diz na saída de erro. O × tira a linha até aparecer
  outro problema; nunca há janela modal. O Keep não tem barra de status por janela, e o rodapé some com a barra
  lateral recolhida.
- O app sobe `keep lua rodar --com-o-app` depois de trazer de volta os workspaces (a restauração), para que um layout
  não faça o que ela traria, e só quando o arquivo tem layout ou `keep.ao`. Saiu com problema (o relógio, a trava),
  sobe de novo depois de 1, 2, 5, 10, 30 e 60 s, e volta a 1 s depois de um minuto rodando; saiu com 0 (o arquivo
  sumiu), sobe quando o arquivo voltar. `--com-o-app` faz o `rodar` sair quando a entrada padrão fecha: o app segura a
  outra ponta, e o sistema a fecha quando o app sai, mesmo caindo. O que é só notícia (outro `rodar` com a trava, sem
  keepd, o arquivo que sumiu) vai na saída padrão, que o app não mostra.
- Um app de teste (KeepDev no Mac, `KEEP_STATE_DIR` no Windows) só lê um `config.lua` quando `KEEP_CONFIG` diz qual: o
  da pessoa nunca roda no daemon de um teste nem disputa a trava do `rodar` dela.
- Testes: `tools/lua-config-test.sh` (modelo do Mac, com sabotagens), `tools/lua-app-test.sh` (KeepDev de ponta a
  ponta), `tools/atalhos-test.sh` (a camada dos atalhos no Mac), `src/luaConfig.test.ts` e `src-tauri/src/lua.rs`
  (Windows, com um núcleo falso) e `crates/keep/tests/lua.rs` (`--com-o-app` e os módulos).
