# IA no Keep: contas, consumo, IA por aba e lixeira de worktrees

Recursos que o Keep tem por conta própria, no macOS e no Windows, sem ferramenta externa. O
núcleo mora em `crates/keep-ia` (Rust) e é o mesmo para os dois apps:

- o app do macOS (Swift) chama o `keep` que vai dentro do app (`Contents/Resources/keep ia …` e
  `keep worktrees …`), que responde em JSON;
- o app do Windows (Tauri) chama as mesmas funções direto, pelo backend.

Os arquivos em disco seguem o formato que o kit-mac do autor já usava (`~/.claude/contas`,
`~/.codex-contas`), de modo que quem tinha o kit continua com as mesmas contas, a mesma ordem e
os mesmos logins; quem não tem começa do zero.

## Contas

### Claude

Uma conta do Claude é um **armazém de credenciais** do Claude Code:

| Armazém | Onde o Claude Code guarda o login | Quem usa |
|---|---|---|
| global | macOS: item do Chaveiro `Claude Code-credentials` (conta `$USER`); demais: `~/.claude/.credentials.json` | sem variável |
| fixa | pasta `~/.claude/contas/fixas/<id>`; macOS: item `Claude Code-credentials-<sha256(pasta NFC)[:8]>`; demais: `<pasta>/.credentials.json` | o dono da conta: só a renovação do Keep |
| aba | pasta `~/.claude/contas/abas/<shell>-<nascimento do shell>`, guardada como a fixa | o Claude de uma aba: `CLAUDE_SECURESTORAGE_CONFIG_DIR=<pasta>` |

- A variável `CLAUDE_SECURESTORAGE_CONFIG_DIR` muda **só** onde fica o login (lido no binário
  2.1.296, funções `Lw()`/`j$()`): histórico, memória e configurações continuam em `~/.claude`. As
  travas do CLI para um armazém moram na pasta dele (`<pasta>/.oauth_refresh.lock` ao renovar,
  `<pasta>/.storage-write.lock` ao gravar; `~/.claude` para o global).
- Um dono por conta: o armazém que guarda a credencial inteira dela (a pasta fixa; sem o kit, o
  global quando é dela). Cada dono tem o seu próprio login (aprovação no navegador). O Keep **nunca
  copia refresh token** de um armazém para outro: ele gira a cada renovação, e duas cópias da mesma
  família terminam com uma delas morta e a aba em "Not logged in". O que vai para os armazéns das
  abas é só o token de ACESSO (ver "Troca a quente").
- O Keep **renova** o login de cada armazém que cuida, no próprio armazém, antes de ele vencer e
  também na conta parada (ver "Renovação"): é o que deixa uma aba passar para qualquer conta sem
  login novo. O gerente externo (kit) renova o global; o Keep então renova só as pastas fixas.
- Dono de um armazém: `GET https://api.anthropic.com/api/oauth/profile` com o token dele
  (`User-Agent: claude-cli/<versão> (external, cli)`), em cache pela impressão do token. Nunca o
  `~/.claude.json`, que o CLI regrava com a conta do próprio token de qualquer aba.
- Metadados de uma pasta fixa criada pelo Keep: `<pasta>/keep.json`
  `{"versao":1,"apelido","email","uuid","criadaEm"}`. Pastas criadas pelo kit (`fixas/<uuid8>`)
  valem do mesmo jeito. `"aba": true` marca uma pasta fixa que virou o armazém de uma aba: ela deixa
  de ser conta e de ser renovada.
- Cofre do kit (`~/.claude/contas/<apelido>.json`): lido, nunca escrito — dá o apelido de cada
  dono e um token para medir o consumo de conta que não tenha armazém legível.
- Contas com o mesmo dono (global e fixa da mesma pessoa, ou dois apelidos do cofre) são uma conta só.
- O global que só o Chaveiro trancado deixa ilegível (como uma sessão SSH o vê, a do app do Android) não diz de quem é:
  não entra como conta a mais. O app do Mac, que o lê, o junta à conta dona.
- O login que só o Chaveiro deixa ilegível traz o aviso em palavras simples (`credencial::AVISO_TRANCADO`): "O cofre
  de senhas do Mac (Chaveiro) está trancado, então o Keep não consegue ler o login desta conta. Destranque o Mac na
  tela dele (senha de entrada) e toque em Tentar de novo." (com o `securityd` sem responder, `AVISO_SEM_RESPOSTA`).
  Quem vale é a medição: a rodada grava esse aviso no `problem` da conta, com a leitura de antes e a idade dela, e o
  `keep ia uso` tira o aviso que ele mesmo leu na sessão de quem pergunta (a do SSH do celular vê o Chaveiro
  trancado com o Mac destrancado). O Mac e o celular mostram o mesmo, inteiro ao abrir a conta, com **Tentar de
  novo**: no Mac, o Medir agora; no celular, `keep ia uso --cache --reler` marca o pedido no `uso.json`
  (`relerPedido`), e o app do Mac, que vê o arquivo mudar, mede na hora, na sessão dele. O aviso sai sozinho na
  primeira medição que lê o login (a rodada do Mac, a cada minuto, mede de novo a conta com problema). O Keep nunca
  pede nem digita a senha do Chaveiro.

### GPT (Codex)

- `gpt:principal` = `~/.codex` (o `auth.json` do Codex).
- `gpt:<apelido>` = `~/.codex-contas/<apelido>`, usada com `CODEX_HOME=<pasta>`. Histórico,
  configuração e ganchos (`hooks.json`) do principal são ligados para dentro dela (link simbólico; junção
  no Windows).
- Dono: `chatgpt_account_id`/e-mail das declarações do `id_token`.

### Chaves e ordem

- Para a pessoa, uma conta é a posição dela na lista do rodapé "Consumo de IA": `IA-n`, contando de
  1, Claude e GPT juntos, na ordem efetiva (pedido de 13/10/2026: nada de "principal" ou "reserva").
  Todo texto do núcleo para quem usa (`feito`, `detalhe`, o que a aba do login imprime) diz assim; as
  chaves abaixo ficam só por dentro e no JSON.

- Chave de conta: `claude:<apelido>`, `gpt:<apelido>`. Especial: `claude:ordem` = seguir a ordem.
- Ordem de prioridade: `~/.claude/contas/.ordem`, uma chave por linha (`#` e linhas vazias
  ignoradas). Contas que não estão no arquivo entram no fim (Claude: a global primeiro, depois por
  apelido; GPT: principal, depois por apelido; Claude antes de GPT).
- Cada mudança da ordem fica registrada (pedido de 25/11/2026: uma regravação da fila pode subir uma conta, ou dar a
  ela um teto, e levar as abas para outra conta sem que se saiba quem mexeu): `<estado>/ordem.log`, uma linha
  JSON por mudança, com `quando`, `por` (`setas do rodapé`, `keep ia ordem`, `login de conta nova`, `menu` ou
  `arquivo editado por fora`), `antes` e `depois` (as linhas da fila) e, num `keep ia ordem` de fora do app, `pai` (o
  programa que o chamou). O que muda por fora é visto na leitura seguinte da fila, contra a última versão conhecida
  (`<estado>/ordem-vista.json`); só comentários mudando não é mudança.
- Conta desligada: a chavinha de cada conta no rodapé (`keep ia ordem desligar|ligar <chave>`, guardada em
  `<estado>/contas-desligadas.json`, fora da fila) desliga a conta só para as conversas: ela fica com o login, a
  configuração e a medição em tempo real, mas conta como cheia e reservada para toda escolha de conta (aba nova, troca
  no limite, restauração, fila). As abas nela saem para a primeira livre da fila, inclusive as presas nela, que passam
  a seguir a ordem. O núcleo diz `off` na conta; o rodapé, "desligada: nenhuma conversa a usa". Numa conta do Claude
  ela vale para as conversas fora do Fable: o Fable tem a chavinha dele (abaixo).
- Nenhum caminho a contorna (pedido de 05/12/2026: "mesmo com a IA3 desligada ela estava sendo usada"; a aba geral de
  um workspace passava abas para o GPT desligado por `keep ia trocar --para=gpt:principal`, e a troca subia o Codex
  nele). A regra é uma função só, `uso::Linha::usavel` (`uso::usavel` para quem tem só a conta), e todo caminho que
  põe uma conversa numa conta, ou a deixa nela, pergunta a ela: com o modelo da conversa dito, vale a chavinha dele (a
  do Fable para a conversa no Fable, a geral para as outras); com o modelo acompanhando a conta (a escolha da pessoa,
  a aba presa, a que volta), a conta desligada por inteiro: a geral desligada e, numa do Claude com a barra do Fable,
  a do Fable também. Desligada por inteiro, a conta:
  - não é oferecida no menu da aba (os dois apps leem `desligada` no `keep ia uso`), e a escolha dela por qualquer
    pedido é recusada com o motivo `desligada` e o porquê ("A IA·3 está desligada no rodapé…"): o menu, `keep ia
    trocar --para=` (também com `--interromper`, para a aba hibernada e na troca a quente), a sincronização, o login
    que esperava a troca, `keep ia preparar --escolha=`, `KEEP_IA_ESCOLHA`;
  - não recebe a aba que segue a ordem, nem como último recurso "para a aba não ficar sem IA"
    (`quente::conta_da_ordem`, `trocar::destino`): sem nenhuma ligada, `sem-conta`;
  - não recebe a conversa que volta (restauração, acordar, importação, `keep restauro`): a do Claude presa nela, ou
    levada a ela no menu enquanto dormia, volta seguindo a ordem, e a do Codex não volta (a aba fica no shell; a
    hibernada segue hibernada, e a recusa diz por quê). A aba presa nela em que o Claude sobe de novo passa a seguir a
    ordem, e o `escolhaPor` diz "…, com a IA·n desligada";
  - não abre conversa pelo que se digita numa aba (a porta das abas, `rodar::conta_desligada`, no `keep ia rodar` do
    Mac e no `keep ia confinar` do `ai.ps1` do Windows): o `codex` (sem `CODEX_HOME`, o principal) e o Claude que
    subiria no login global, ou numa pasta de login posta à mão, numa conta desligada saem com 1 e o porquê; o que não
    abre conversa (`codex login`, `claude mcp`, `--version`) roda. O Claude no armazém da aba fica com a conta que o
    Keep escolheu;
  - a aba que já estava nela sai pela sincronização (abaixo, "Seguir a ordem"), e a que não tem para onde ir, ou ainda
    não pode trocar, fica com o aviso no rodapé e na aba geral.
- Fable de cada conta (02/12/2026, pedido: "os botões dos modelos devem ser só 2, um do fable o outro do resto, ao
  lado da barra de limite de cada conta"): a chavinha ao lado da barra do Fable de cada conta do Claude (`keep ia
  ordem desligar|ligar <chave> --fable`, guardada em `<estado>/contas-sem-fable.json`) faz o mesmo para as conversas
  no Fable: a conta segue medida, e nenhuma conversa no Fable a usa. A geral desligada e a do Fable ligada: a conta só
  recebe conversas no Fable, e o rodapé diz "só o Fable" nela. O modelo de cada aba é o da statusLine dela
  (`model.id`); a sincronização leva a aba que segue a ordem, no Fable, para a primeira conta livre com o Fable
  ligado, e as outras para a primeira com a geral ligada. A aba presa numa conta (escolhida no menu) só sai dela com
  a conta desligada por inteiro: a geral e a do Fable desligadas, ou a geral desligada numa conta sem barra do Fable
  (`sincronizar::presa_sai`), e passa a seguir a ordem. Nem o teto da semanal, nem a conta esgotada ou no limite a
  tiram (pedido de 13/12/2026, no lugar do de 10/12/2026: a escolha manual é soberana): ela espera o limite voltar,
  com o menu do limite fechado pelo Esc, e só a pessoa a move. Com uma das duas ligada ela fica, qualquer que seja o modelo da conversa: a conta foi
  escolha da pessoa, e o modelo é que acompanha a conta, trocado pelo Jev na mensagem seguinte (`keep ia modelos
  --aba`); antes (0.3.102 e 0.3.103) a aba posta à mão numa conta só com o Fable voltava sozinha para outra enquanto
  a conversa estava no Opus. O núcleo diz `fableOff` na conta. A conta sem barra do Fable (o serviço não a mede) não
  mostra a chavinha.
- Conta nova do Claude entra com o Fable desligado (06/12/2026, pedido: "sempre que adicionarmos uma nova conta do
  claude o fable deve ficar desligado por padrão"). A marca é a da chavinha (a chave da conta em
  `<estado>/contas-sem-fable.json`), gravada num lugar só, `contas::estreias`, que roda em toda leitura das contas
  (`contas::listar`): nova é a conta do Claude cuja identidade (o uuid do dono e o e-mail) não está em
  `<estado>/contas-conhecidas.json`; na mesma leitura ela ganha a marca e passa a conhecida. Todo caminho passa por
  ali, sem nada nos apps: o "+" do rodapé e o `keep ia entrar` (`keep ia login claude`, no login global ou numa pasta
  fixa), o `/login` dentro de uma aba (`quente`), o login feito fora do Keep, a pasta fixa ou o slot do kit que
  aparece e a conta excluída pela lixeira que volta (a exclusão a tira das conhecidas, `contas::esquecer`). A conta
  segue ligada nos outros modelos; o Fable se liga na chavinha, e um login de novo na mesma conta (renovação, `/login`,
  o "+", o login próprio pedido no menu da aba) não o desliga, porque ela já é conhecida. Os dois apps, e o Android
  pelo computador, mostram o `fableOff` do núcleo: a chavinha já aparece desligada quando a conta chega ao rodapé.
  Antes nada gravava a marca numa conta nova: a IA·1 entrou às 18h26 de 06/12/2026 pelo "+" ("login de conta nova"
  no `ordem.log`) com o Fable ligado.
- Conta antiga: a ausência da marca segue sendo o Fable ligado, sem migração. Sem `contas-conhecidas.json` (a
  primeira leitura desta versão, ou a primeira vez que o Keep lê as contas de uma máquina), as contas que já estão
  aqui entram nele como antigas, sem marca; uma sem dono sabido adia esse começo enquanto ainda puder ser identificada
  (numa leitura que não perguntou o dono à rede, viva, com um token que ainda vale, ou ilegível com o Chaveiro
  trancado), para não ficar de fora e parecer nova quando o dono aparecer; a que ninguém identifica mais (parada de
  token vencido, ou ilegível com o Chaveiro aberto) não segura o começo, e nada espera para sempre: ela fica conhecida
  pelo lugar do login (o global, a pasta fixa, o slot do kit), e a conta que aparecer ali com dono sabido é ela,
  antiga (a renovação ou o login de novo não a marcam). Na dúvida o Keep não mexe: um login de outra conta nesse
  mesmo lugar, antes de ela ser identificada, também passa por antiga. Conta sem dono sabido não é marcada: espera ser identificada. O mesmo
  e-mail é a mesma conta, como no login (`login_claude`). As conhecidas são gravadas antes da marca, para uma falha
  entre as duas nunca desligar de novo o Fable que a pessoa ligou. A fila (`.ordem`) não guarda a marca: editá-la, restaurá-la de uma cópia ou pôr
  nela a chave de uma conta não muda o Fable de nenhuma. O GPT não tem Fable: nada muda nele. Teste: `cargo test -p
  keep-ia` (`contas::testes::a_conta_do_claude_que_aparece_depois…`, `…sem_a_lista_das_conhecidas…`,
  `…sem_dono_sabido…`, os do login em `login.rs`, o `/login` na aba em `quente::testes` e a volta da conta excluída em
  `excluir::testes`).
- As duas chavinhas mostram o último clique até a palavra do núcleo ser lida (`SwitchHold`, Keep 0.3.130): um clique
  por vez vai ao núcleo, na ordem; a resposta de um clique anterior não desfaz o posterior; e, respondidas todas, a
  chavinha só passa a mostrar o que as linhas dizem quando chega uma leitura pedida depois da última resposta. Recusa
  solta na hora. Antes, desligar e religar o Fable depressa fazia a chavinha dizer "desligado" por segundos com o
  Fable ligado no núcleo (visto em 05/12/2026 no `tools/usage-footer-test.sh`).
- A conversa que vai rodar o Fable na conta nova não troca a quente: é reaberta (`quente::vai_ao_fable`, 0.3.106).
  O Claude Code guarda no processo uma trava de que o modelo exige créditos (`accountCreditLatches`, lido no
  2.1.335), ligada por uma resposta de limite ou de plano, e só a desfaz num login dele (`/login`, `/logout`) ou
  num processo novo; a troca a quente muda a credencial por baixo e a trava fica. Em 02/12/2026 a aba nascida numa
  conta no limite e levada a uma conta Max só com o Fable parava em "Fable 5.2 now requires usage credits"
  (`consent_unanswered`), sem enviar o pedido. Vale para a conversa já no Fable e para a conta de destino só com o
  Fable ligado; as outras trocas seguem a quente.
- A trava ligada sem troca nenhuma (a conta bateu o limite, o limite voltou, e depois a conversa foi ao Fable) é
  desfeita pela sincronização (0.3.107): a conversa do Claude no Fable cuja última fala é a parada nos créditos
  (`apiError` `consent_unanswered` ou `model_requires_usage_credits`, `sessoes::pediu_creditos`), deste processo,
  numa conta com o Fable ligado e a barra do Fable abaixo de 100%, é reaberta na mesma conta (`Pedido.reabrir`,
  uma por rodada, sem esperar o cache; recusada, tenta de novo em um minuto). Reaberta, a parada passa a ser de
  antes do processo e não conta mais; o `keep continuar` manda então o "continue" (`Tipo::Creditos`, com a porta
  na reabertura; a conversa reaberta não mostra mais a parada, então a tela segura dela dispensa o erro à vista,
  0.3.108). Com o Fable da conta no limite ou desligado, a parada é de verdade e nada reabre.
- A parada no limite: o `keep continuar` confere a folga da conta pelo modelo da conversa (`disponivel_para`,
  0.3.111). Antes ele olhava só a chavinha geral, e a conversa no Fable parada numa conta só com o Fable ligado
  nunca recebia o "continue", porque a conta parecia cheia para sempre.
- Onde ficam (0.3.103, pedido: "a chave de ligar todos os modelos deve estar alinhada com o consumo de todos os
  modelos e não no nome da conta"): no rodapé aberto, a chavinha geral fica na linha da barra semanal de todos os
  modelos (a `7d`; sem ela, a primeira que não é a do Fable), e a do Fable na da barra do Fable, na mesma coluna; as
  setas de ordem seguem na linha do nome. Sem barra, e no rodapé dobrado, a geral fica ao lado do nome.
- Teto da semanal: depois da chave, na mesma linha, `teto7d=<0 a 100>` (ex.: `claude:x teto7d=80`).
  Com a janela 7d no teto ou acima (e antes do recomeço dela), a conta conta como cheia: aba nova,
  aba aberta que segue a ordem, troca no limite e restauração vão para a próxima da fila, e o
  resto da semana fica para quem divide a conta. A aba aberta que segue a ordem só sai dela para
  uma conta com folga: sem nenhuma, fica, trabalhando (0.3.135; antes ia para a primeira que roda
  sem passar do teto, mesmo no limite). Pedido novo e retomada automática nunca escolhem uma conta acima do teto. O
  núcleo dá o teto em `weeklyCap` (`null` sem teto); o rodapé e o menu dizem "reservada: passou do
  teto de 80% da semana". Reordenar ou acrescentar conta regrava o teto junto. Linha sem teto vale
  como antes.
- O teto não tira a aba presa (pedido de 13/12/2026, no lugar do de 0.3.111): ela fica na conta escolhida à mão. A que
  segue a ordem sai acima dele, e o rodapé e a aba geral recebem o aviso "passou do teto" (`sincronizar::rodada`,
  `uso::Linha::acima_do_teto`). O teto é da semanal, uma só para todos os modelos: vale com
  a conversa no Fable ou fora dele, com as chavinhas como estiverem. Para onde ela vai (`sincronizar::destino`): a
  primeira conta com folga para o modelo da conversa; e a conversa no Fable sem nenhuma vai à primeira com folga fora
  dele, e o Jev troca o modelo na mensagem seguinte (antes ela ficava na conta acima do teto quando só essa tinha o
  Fable ligado). A conversa fora do Fable nunca vai sozinha a uma conta só com o Fable. Sem nenhuma conta com folga, a
  aba fica onde está ("todas-no-limite"), sem aviso (ver "Seguir a ordem"). A escolha da conta pelo
  menu não é recusada: acima do teto, a rodada seguinte a tira de novo, para uma conta com folga, com o aviso. Para
  usar a conta além do teto, suba ou tire o `teto7d`.
- Folga (`uso::Linha::folga_para`, 0.3.135): tem folga a conta sem aviso no login, ligada para o modelo da conversa,
  abaixo do teto, sem `limitReached` e sem janela no fim (5h, 7d e, na conversa no Fable, a barra dele) antes do
  recomeço, medida há no máximo 15 min. No fim é a partir de 99%: o serviço dá o gasto em inteiros, e em 05/12/2026 a
  semanal medida em 99% já recusava as abas ("You've hit your weekly limit"). Sem medição, ou com ela mais velha (um
  HTTP 429 do serviço segura a leitura por até uma hora), não se sabe: a conta não recebe aba, nem a aba sai dela por
  isso. Disponível (`disponivel` no `keep ia uso`, e o `keep continuar`) = não se sabe cheia: sem medição, o benefício
  da dúvida.

### Reserva de ritmo do Claude

**Desligada a pedido em 13/12/2026**: nenhuma decisão a usa (escolha de conta, troca, fila, `keep nova`, `keep ia
uso`), como com o Tempo de 1% em zero, e o rodapé não mostra mais o **Tempo de 1%**. A conta, o `.ordem`
(`tempo1pct=`) e o `keep ia ordem tempo-1pct` seguem como estão; religa-se na constante `RESERVA_DE_RITMO`
(`crates/keep-ia/src/uso.rs`) e nos botões do rodapé (`showsPace` no Mac, `SHOWS_PACE` no Windows). O texto abaixo
descreve a reserva ligada.

O **Tempo de 1%** é a duração, em minutos, para gastar um ponto percentual da janela semanal do Claude.
O padrão é **120 min**, equivalente a 0,5 ponto por hora. O Keep divide os minutos restantes até o primeiro reset
semanal conhecido de uma conta ligada do Claude por esse tempo. O mesmo horizonte vale para todas, inclusive a
própria candidata se o reset dela vier primeiro. Contas desligadas por inteiro, outras janelas, resets passados e
o GPT não entram no cálculo. Uma leitura ausente ou com mais de 15 min não dá folga nem fornece um reset.

A reserva é arredondada ao inteiro mais próximo. Se faltam 20,4 h, são 1.224 min ÷ 120 = 10,2, que reserva
10 pontos. A conta recebe trabalho novo só se sobram mais de 10 pontos e o teto `teto7d` permite.
A 88% de uso ainda há folga, a 90% não.

- `keep nova --pedido` e `--passagem` escolhem a primeira conta do Claude apta da fila. Sem nenhuma, tentam
  `gpt:principal` somente se estiver ligada e com folga medida. Sem ele, a reserva cede (09/12/2026): a primeira
  conta ligada do Claude com folga medida e, sem ela, a primeira ligada sem leitura recente que não esteja no
  limite. A conversa no Fable, sem nenhuma conta com ele, vai do mesmo jeito a uma ligada fora dele; e, por último, o
  `gpt:principal` ligado sem leitura recente (10/12/2026). A conversa só espera ("aguardando a escolha de uma conta")
  sem nenhuma: desligadas, acima do teto que a pessoa pôs, ou no limite (99% ou mais: o serviço já recusa ali).
  `--argumentos` continua sendo uma chamada explícita ao Claude, incluindo os links `claude-cli://`.
- Ao voltar da hibernação ou do restauro, o Claude segue a mesma seleção. Se for para o GPT, o Codex recebe o
  contexto local da conversa, sem perder o transcrito do Claude. Sem destino (nenhuma conta ligada com cota), a
  conversa fica guardada e entra na fila de memória, que a acorda quando houver (10/12/2026). A retomada
  de uma conversa do próprio Codex continua na conta dele. Uma conta fixada pela pessoa ignora a reserva, mas
  respeita os limites e chavinhas em vigor: desligada, no limite ou fora do Keep, a conversa segue a ordem sozinha
  (`restaurar::destino`). A conversa aberta com `--model fable` que volta numa conta sem o Fable sobe no modelo que o
  substitui.
- O ritmo não interrompe nem promove uma aba em curso por ela ter atingido a reserva. Também não há aviso no rodapé
  quando todas estão sem folga. A aba que precisa sair da conta dela (desligada no rodapé, cheia ou acima do teto) e
  não acha conta fora da reserva vai à primeira ligada com folga dentro dela, antes do GPT. Uma conta ligada escolhida à mão pelo menu, `keep nova --para=CONTA` ou
  `keep ia trocar --para=CONTA` não passa pelo filtro de ritmo.
- No rodapé, edite o **Tempo de 1%** global ou, com o rodapé expandido, o de cada conta do Claude. Aceita
  minutos inteiros de 1 a 43.200 (30 dias) ou uma duração como `2h` ou `1h30`. Use `0` para desligar a
  reserva no escopo escolhido. **Usar padrão** restaura 120 min e **Herdar global** retira o ajuste individual.
  A leitura recente continua necessária para a escolha automática.
- No CLI, `keep ia ordem` mostra `tempo1pct` e `tempos1pct` em minutos.
  `keep ia ordem tempo-1pct 120` ajusta o global e `keep ia ordem tempo-1pct 1h30 claude:reserva` ajusta a
  conta. `padrao` restaura o padrão global ou a herança. Um valor inválido é recusado pelo CLI e não é gravado.
- Em `~/.claude/contas/.ordem`, escreva `tempo1pct=120` numa linha global ou
  `claude:reserva teto7d=80 tempo1pct=90` na linha da conta. Um valor inválido no arquivo usa o padrão
  (120 min no global ou herança na conta) sem impedir a sincronização. O formato antigo `ritmo=0.5` é lido como
  `60 ÷ ritmo`, arredondado ao minuto inteiro mais próximo entre 1 e 43.200. O `ritmo=0` continua desligado.
  Se ambos estão presentes, vale `tempo1pct`. O Keep grava só o formato novo na primeira regravação da ordem.

### Gerente externo

Se o kit do autor estiver instalado e ligado (`~/.claude/contas/.ativa`, `~/.local/bin/claude-melhor-conta`
e o agente de renovação dele, `~/Library/LaunchAgents/br.ttwwnn.kit.claude-conectado.plist`), quem troca a conta do armazém global é ele: no Keep, `claude:ordem` passa a ser a conta que ele pôs
no global (`.ativa`) para quem abre o Claude pelo shell. Os pedidos e retomadas do Keep usam a reserva de ritmo.
A renovação dos armazéns próprios também só troca para uma conta com folga e deixa a aba em curso que atingiu a
reserva onde ela está. O dono de uma conta é a pasta fixa dela (o global só por último: ele muda de
dono), o global não é renovado pelo Keep, e `sincronizar` não faz nada (o kit tem a própria). Sem o
kit, o Keep faz tudo. Um kit pela metade (cofre e scripts, sem o agente) não conta: até a 0.3.2 o Keep se
calava e ninguém renovava o login global, que caía na tela de login (um MacBook, 20/10/2026).

## Renovação

Nenhuma conta cai, nem a parada: o que o kit faz com o global (`claude-conectado`), para todo armazém do Keep.
`keep ia renovar [--agora] --json`; o app chama a cada 60 s, e logo ao abrir.

- Armazéns: as pastas fixas (menos as que viraram armazém de aba), sempre; o global só sem gerente
  externo. Nunca o cofre do kit, nunca cópia de um armazém para outro: o login renovado volta para o
  mesmo lugar de onde saiu.
- Quando: o acesso vence em menos de 60 min (o Claude Code só tenta nos 5 min finais, quando várias
  abas cruzam o limiar juntas e uma derruba a outra); o acesso já venceu (nenhuma aba renova um
  dono: cada uma tem só o acesso); ou o refresh não gira há mais de 7 dias (a conta parada: o
  refresh vive umas quatro semanas e morreria em silêncio). O nascimento de um refresh é o do acesso
  que veio com ele (`expiresAt` − 8 h). `--agora` renova todos.
- Depois de renovar, a rodada espalha o acesso de cada dono pelos armazéns das abas da conta dele e
  apaga os das abas que acabaram (ver "Troca a quente"). O dono do acesso novo é o do antigo: ele
  fica sabido sem perguntar à rede.
- Como: `POST https://platform.claude.com/v1/oauth/token` com `grant_type=refresh_token`, o
  `client_id` do Claude Code, os escopos do login e `User-Agent: claude-cli/<versão> (external,
  cli)` (sem ele, o Cloudflare responde 403/1010). Sob a trava de renovação do próprio Claude Code
  para aquele armazém (`<pasta>/.oauth_refresh.lock`, um diretório, velha após 60 s, tocada a cada
  2 s enquanto o Keep a segura): nenhuma renovação nossa corre junto com a de um Claude que use o
  mesmo armazém. A credencial é relida sob a trava; se o CLI já renovou, nada a fazer.
- Gravação: compare-and-swap sob a trava de escrita do CLI (`<pasta>/.storage-write.lock`, velha
  após 15 s): relê, e desiste se o refresh do armazém mudou enquanto o pedido estava no ar. Só a
  chave `claudeAiOauth` muda (acesso, refresh, `expiresAt`, `refreshTokenExpiresAt`, `scopes`); o
  resto do JSON fica (`mcpOAuth`…). No macOS, `security -i` com `add-generic-password -U … -X <hex>`
  pela entrada padrão (o token não aparece no `ps`), como o CLI grava; conferido lendo de volta.
- Recusa, no critério do CLI: `morto` (invalid_grant em 400/401) marca o armazém — a conta passa a
  dizer "recusado" no rodapé, nenhuma aba sobe nela (`precisa-login`) e ele não é tentado de novo
  até a credencial mudar (um login novo apaga a marca); `espera` (`account_on_hold`) tenta de novo
  em 1 h; o resto (sem rede, 429, 5xx, Cloudflare) tenta no próximo tique.
- Estado, sem token: `<estado>/renovar.json` (por armazém: impressão sha256[:12] do refresh,
  quando girou, a marca de morto e a espera); registro em `<estado>/renovar.log`. Uma rodada por
  vez (`<estado>/renovar.trava`).
- Resposta: `{"estado": "feito"|"em-andamento", "renovados": [{"conta", "armazem"}], "falhas":
  [{"conta", "armazem", "motivo"}], "abas": {"trocadas": [{"chave", "conta"}], "atualizadas": n,
  "apagadas": [chave], "falhas": [{"chave", "motivo"}]}}`. `armazem` é `global` ou `fixa`; `conta`,
  a chave dela. Em `abas`, um problema aparece uma vez, quando surge (fica no registro do armazém até
  passar).

## Troca a quente

Pedido de 12/10/2026: "pra trocar entre contas do claude não é pra colocar exit, é só trocar". Trocar
a conta do Claude de uma aba é regravar o armazém de login dele; o mesmo processo, na mesma conversa,
passa a falar pela conta nova. A conexão persistente do Chrome acompanha por uma reconexão local,
assim que o cache de login venceu e a aba ficou livre.

- Cada Claude que o Keep abre roda no armazém da aba (`CLAUDE_SECURESTORAGE_CONFIG_DIR=
  ~/.claude/contas/abas/<shell>-<nascimento>`), que tem o `claudeAiOauth` da conta da aba com
  `refreshToken: null` (e sem `refreshTokenExpiresAt`): só o acesso. O Claude Code relê o armazém a
  cada uso (no macOS, o item do Chaveiro com cache de 30 s, `j0t`; no Windows, o `.credentials.json`
  da pasta, relido quando muda) e, sem refresh, nunca tenta renovar nem grava o login. Provado em
  12/10/2026 com o Claude Code 2.1.296: a conta mudou em até 30 s, sem /exit, e um acesso inválido no
  armazém, regravado com um válido, deixou a mesma sessão voltar.
- A conversa tem dono desde o Claude Code 2.1.339 (pedido de 08/12/2026: a aba trocada de conta parava em "This
  session belongs to another account" até alguém responder). O transcrito guarda a linha `session-owner` (conta,
  organização, `via: "login"`), e vale a última. Retomada noutra conta, a conversa para na pergunta ("Exit Claude
  Code", "Change login", "Copy to your current account and continue" e depois "Continue"/"Go Back", com "Go Back"
  marcado; a cópia é outra conversa, de outro id), e o `--fork-session` não a evita. Com o Claude aberto, o dono fica
  na memória dele: depois de o armazém mudar de conta, o pedido não sai ("so nothing was sent"). Por isso
  (`dono_da_conversa`, 0.3.219):
  - toda retomada que o Keep faz no armazém de uma aba (a troca, a restauração, a aba hibernada que acorda e o
    `claude --resume <id>` digitado na aba: no Mac pelo `keep ia rodar`, no Windows pelo `keep ia preparar
    --conversa=<id>` que a função do PowerShell pede, 0.3.220) acrescenta ao transcrito, antes de subir, a linha
    de dono da conta do armazém (conta e organização do login dele; sem elas, as do perfil): a conversa volta na
    conta, no mesmo id, sem pergunta. Só de uma conta do Claude que o Keep tem e de um login; a de outro dono fica,
    e a pergunta é da pessoa. O `--continue` e a lista do `--resume` sem id não passam por aqui;
  - a troca de conta do Claude aberto com a conversa gravada noutra conta não é a quente (`quente::REABRIR`): sai
    pelo sinal e volta na mesma conversa, já passada para a conta nova; trabalhando, a aba espera ficar livre
    (`ocupada`, e a sincronização tenta de novo). O Claude ainda sem conversa troca a quente, e a conversa nasce na
    conta nova. A rodada de `espalhar` também não muda a conta de um armazém com um Claude assim;
  - provado com o Claude Code de verdade entre duas contas: `tools/dono-da-conversa-test.py` (a pergunta sem o Keep;
    pelo `keep ia rodar`, nenhuma, e o pedido sai pela conta nova). Teste: `cargo test -p keep-ia dono` (o Claude
    falso com `FALSA_DONO=1` faz o mesmo que o 2.1.339).
- A ponte do Chrome já conectada conserva a autenticação anterior até reconectar. Toda mudança
  de dono, manual ou pela ordem, marca `chrome_pendente_desde` no armazém da aba. A rodada de
  `renovar` aguarda pelo menos 32 s e envia `/mcp reconnect claude-in-chrome` quando a mesma aba
  está livre, sem diálogo nem rascunho, com vínculo exato ao processo. A aba é achada pelo shell (ela pode ter
  mudado de área depois da troca), e a sessão ociosa com um shell em segundo plano (`status: "shell"`) conta como
  livre. A extensão só atende o Claude da conta em que ela está entrada (Claude Code 2.1.319: o relay é por conta,
  `/chrome/<conta>`, e o pareamento local recusa com `account_mismatch`; um mesmo Claude não separa a conta do Chrome
  da conta da aba): depois da troca, a ponte só acha uma extensão entrada na conta nova (um perfil do Chrome por
  conta), e volta à de antes quando a aba volta para a conta dela. É um comando local:
  não inicia uma resposta do modelo, não sai do Claude e não muda a conversa ou o login global.
  Renovar o token da mesma conta não marca reconexão. Se o Claude já reiniciou depois da troca,
  a pendência é descartada; uma nova troca não é apagada pela conclusão da anterior.
  `keep ia reconectar-chrome --json` processa as mesmas pendências para diagnóstico.
- `keep ia preparar --ws=<W> --shell=<pid> [--escolha=<chave>] [--conversa=<id>]` cria (ou atualiza) o armazém da aba
  do shell e devolve a pasta; com `--conversa`, passa essa conversa para a conta do armazém (o dono da conversa,
  acima), e o que não passou vem em `conversaNaoPassou`. O shell é o dado ou o ancestral dele cujo pai é o keepd (um script na
  aba acha a aba). Sem escolha, fica a que a aba já tinha, senão seguir a ordem. Quem chama: a função
  `claude` do shell (numa aba do Keep, sem a variável já posta: no Mac pelo `keep ia rodar`, e
  no Windows a que o keepd põe no PowerShell de cada aba; ver "A função `claude` do shell" abaixo), a
  troca que sobe o Claude numa aba (`trocar`, linha com `CLAUDE_SECURESTORAGE_CONFIG_DIR=<pasta>`) e a
  restauração depois de reiniciar (`keep restauro`).
- Estado: `~/.claude/contas/abas/estado.json` (`{"versao":1,"abas":{<chave>:{"pasta","conta","dono",
  "escolha","escolhaPor","escolhaQuando","ws","aba","shell","nascimento","legada","em","falha"}}}`), sob a trava
  `estado.trava`. A conta e a escolha de uma aba de armazém próprio vêm daqui (o ambiente do
  processo diz só as de quando ele subiu).
- De onde veio a escolha (pedido de 25/11/2026: abas presas numa conta sem que se soubesse quem as prendeu): a cada
  mudança dela, `escolhaPor` e `escolhaQuando` (hora local, `AAAA-MM-DD HH:MM:SS`); uma gravação com a mesma escolha
  mantém os dois. `escolhaPor`: `menu da aba` e `seta do cabeçalho do workspace` (o app, por `--por=menu|cabecalho`
  no `keep ia trocar`); `keep ia trocar, da aba <W>#<N>` (chamado de dentro de uma aba, pela IA dela) ou `keep ia
  trocar, chamado por <programa> (pid <n>)`, e de dentro de uma aba o `--por` não vale (05/12/2026: a aba geral de
  um workspace passava `--por=menu`, e as trocas dela ficavam registradas como do menu); `sincronização da ordem de
  prioridade`; `login da conta (a troca para
  ela esperava por ele)`; `login feito na aba`; `acordar da aba hibernada (keep restauro)`; `restauração das abas
  (keep restauro)`; `subida do Claude na aba (keep ia rodar)` ou `(keep ia preparar)`. Só o pedido de uma conta
  (o menu, a seta, `keep ia trocar --para=claude:<apelido>`), o login feito na aba e a volta de uma aba que já
  estava presa fixam uma conta: nenhuma rotina prende numa conta quem segue a ordem.
- De onde vem o acesso: o dono da conta, com o acesso em dia (sem o kit, o global quando é dela; as
  pastas fixas dela; com o kit, o global por último). Dono com o acesso vencido: uma rodada da
  renovação antes; se ela não traz o acesso novo (sem rede, o servidor recusando agora, outra rodada
  em curso), o armazém nasce com o acesso que o dono tem, e a renovação o alimenta quando puder. Só
  a conta sem dono que rode (sem refresh, ou com o refresh recusado) dá `precisa-login`: um Claude
  fora do armazém da aba não troca mais de conta sem sair (10/11/2026: a restauração sem rede subiu
  conversas no login global e na pasta do dono, e a aba presa na IA·2 a 100% não saía dela). Seguir a ordem = a primeira do Claude disponível da fila (pela última medição);
  nenhuma disponível: com o kit, a conta que ele pôs no login global (`.ativa`), e sem ele a primeira
  que roda. O app mostra a mesma regra (`AIChoices.followed`), nunca a conta do login global.
- A gravação num armazém de aba muda só a chave `claudeAiOauth` (os `mcpOAuth` que o Claude da aba
  guardou ficam), sob as duas travas do CLI daquela pasta.
- Renovação (`renovar`, a cada minuto): cada armazém de aba recebe o acesso atual do dono da conta
  dele; com o kit, quem segue a ordem passa para a conta de seguir a ordem (acima). Sem o kit, a conta de quem segue
  a ordem só muda pela sincronização (as regras dela). O armazém de uma aba cujo shell acabou (pid e
  nascimento) e em que nenhum processo roda mais (uma conversa em segundo plano segura o dela) é
  apagado: o item e a pasta; pastas soltas em `abas/` também.
- Login feito dentro de uma aba (`/login`): cai no armazém dela, com refresh. Ele é a escolha da aba;
  a credencial inteira MUDA para uma pasta fixa nova quando a conta não tem outro dono (conta nova
  entra no fim da ordem), e o refresh a mais é descartado quando tem. O armazém fica só com o acesso.
- Abas de antes: um Claude numa pasta fixa só dele (nenhum outro processo raiz com a mesma variável)
  tem a pasta convertida na troca: marcada `"aba": true`, registrada como `fixa-<nome>` (legada), e
  o login inteiro sai dela — muda para uma pasta fixa nova se ela era a única dona da conta (com o
  kit, o global não conta como outra dona: ele muda de conta quando o kit quer). Pasta
  fixa usada por mais de um Claude: `pasta-compartilhada`. Claude no login global (sem variável):
  `claude-global` — com o kit, a conta dele muda com a ordem global, junto com as outras abas no
  global; sem ele, nada a muda. Nos dois casos o Keep não sai do Claude: a recusa diz à pessoa que
  saia dele (`/exit`) e retome a conversa na aba (`claude --resume <id>`, com o id), e o Claude
  volta no armazém da aba, onde a conta troca sem sair.
- Quem desligar o app por mais de umas 8 h deixa as abas sem acesso válido: a primeira rodada da
  renovação ao abrir renova os donos e espalha, e cada aba volta no pedido seguinte.

### O Remote Control só pelo comando da pessoa (`remote_control.rs`)

Pedido de 07/12/2026: "retire do keep o remote control do claude e do gpt, só devem entrar se o usuário colocar o
comando". O Keep nunca o liga sozinho; ele entra quando a pessoa digita `/remote-control` na conversa (ou roda `claude
remote-control`, `claude --remote-control`, `codex remote-control`).

- Todo Claude que o Keep sobe leva `remoteControlAtStartup: false` no `--settings` (`linha`): a aba nova, o `keep nova`,
  o link `claude-cli://`, a restauração, a aba que acorda, a troca de conta que reabre a conversa e o `claude` (ou
  `claude agents`) digitado numa aba, pela função do shell (`rodar` no Mac e no Linux, `confinar` pelo `ai.ps1` no
  Windows). Vale por cima do "Enable Remote Control for all sessions" do `/config`. Fora de uma aba do Keep a linha
  segue como veio.
- O Claude Code religa, ao retomar uma conversa, a ponte gravada no transcrito (a última linha `bridge-session`), com a
  chave desligada na linha ou no projeto. Antes de toda retomada que o Keep faz (e do `claude --resume <id>` ou
  `claude --continue` digitado numa aba), a conversa que não está aberta noutro processo e tem a ponte de pé ganha no
  transcrito a linha que o próprio Claude grava no "Disconnect this session" (`bridgeSessionId` vazio, `sem_ponte`).
  O `--resume` sem id (a lista) e o `--from-pr` escolhem a conversa dentro do Claude: essa pode voltar com a ponte.
- Ligado pela pessoa numa conversa aberta, o Keep não o tira: a troca a quente segue no mesmo processo. A conversa que o
  Keep reabre volta sem ele. Nem o `--remote-control` (ou `--rc`) da linha de antes segue para a próxima subida.
- Provado no Claude 2.1.339: com a chave desligada na linha, a conversa nova sobe sem a ponte e o `/remote-control`
  digitado a liga; a retomada religa a ponte gravada mesmo com a chave desligada; depois da linha do "Disconnect" ela
  volta sem a ponte. O Claude lê só o último `--settings`: o do Keep leva junto o que a pessoa passava, e no Windows vai
  num arquivo do estado (um argumento com aspas não passa por um atalho `.cmd` do npm), com a regra sem a Bash do
  Claude preso junto.
- O Codex só abre o Remote Control pelo `codex remote-control start`, que guarda a escolha no daemon dele; o Keep nunca
  o roda nem o desliga.
- Teste: `cargo test -p keep-ia remote_control` e `cargo build -p keep -p keep-ia --examples && cargo test -p
  keep-restauro --test remote_control` (a IA falsa liga e religa a ponte como o 2.1.339, `rc=ligado` na linha da
  subida).

### Contas sem Remote Control (`remote_control.rs`)

Pedido de 28/11/2026: uma conta que nunca abre o Remote Control, sem mexer nas outras. O Claude Code só o desliga por
máquina (`disableRemoteControl`), e as abas de várias contas dividem a máquina e o `settings.json`.

- A lista é da pessoa, fora do código: `<estado>/contas-sem-remote-control.json` (`keep ia remote-control` mostra,
  `keep ia remote-control desligar|ligar <chave>` muda; guarda as chaves, o dono e o e-mail de cada conta). Um arquivo
  que não se lê vale como todas as contas na lista: na dúvida, sem ponte.
- A trava é `"disableRemoteControl":true` no `--settings` de cada Claude que sobe numa conta da lista: pela
  função do shell (`rodar`, também fora de uma aba do Keep, pelo dono do login global), pela troca que sobe o Claude e
  pela restauração e o acordar. O `claude agents` a leva para as sessões que despacha. Um token que o Keep ainda não
  conhece é perguntado ao servidor (`do_login`); um login que ninguém sabe de quem é leva a trava. Um `--settings` que a
  pessoa já passava entra junto; um que não se lê impede a subida.
  `claude remote-control` (ou `rc`) é recusado. A trava não segue nos parâmetros da aba: a próxima subida pode ser
  noutra conta.
- Provado no Claude 2.1.332: com a trava, o `/remote-control` digitado é recusado e nada se conecta sozinho; o conteúdo
  do `--settings` é o da subida (regravar o arquivo, com ou sem mudança no `settings.json`, não muda nada num Claude
  aberto); e a chave não derruba uma ponte já aberta. Por isso a troca a quente para uma conta da lista só vale para
  um Claude que subiu com a trava (`remote_control::travado`, pela linha do processo). Nos outros a troca reabre a
  conversa: sai do Claude (abaixo, em Sair do Claude) e volta com `--resume`, os mesmos parâmetros e a trava, só com a aba parada (sem turno,
  pergunta, rascunho ou trabalho em segundo plano); enquanto não dá, ela fica na conta em que está. Com a lista
  ilegível, um Claude sem a trava não troca de conta.
- Um Claude com a trava troca a quente para qualquer conta, e fica sem o Remote Control até ser reaberto.
- A conversa reaberta conta, para o `keep continuar`, desde a abertura de antes (`aberta_desde`): a parada no limite
  recebe o "continue" como receberia na troca a quente.
- O que está numa conta da lista sem a trava (subiu antes de a conta entrar nela, ou ganhou a conta por um `/login`) é
  reaberto pela `sincronizar`, uma aba por rodada, parada há 2 min e com o cache da conversa vencido; a aba geral por
  último. Reaberta ou recusada, ela não é tentada de novo por 1 h.
- No Windows o comando recusa: a linha do PowerShell de cada aba não passa pela trava.

### Quem sobe o Claude no armazém da aba: a função `claude` do shell

O armazém só vale para o Claude que sobe com `CLAUDE_SECURESTORAGE_CONFIG_DIR` apontando para ele, e
quem faz isso, quando se digita `claude` numa aba, é uma função do shell da aba que chama `keep ia
preparar` antes. Sem ela o Claude roda no login global, a troca a quente é recusada (`claude-global`)
e o Claude fica de fora da renovação do armazém.

- macOS: `keep ia rodar -- <programa> [argumentos…]` faz o que é do Keep, e o shell só o chama (o
  Keep não instala shell nenhum; a pessoa põe no `~/.zshrc`, com as preferências dela na linha:
  `claude() { /Applications/Keep.app/Contents/Resources/keep ia rodar -- claude "$@"; }`, e o mesmo
  para `codex`). Fora de uma aba do Keep, roda o programa como rodaria. Numa aba:
  - o Claude que abre conversa sobe no armazém da aba (`preparar`, com o shell = o processo pai e
    `--escolha=<KEEP_IA_ESCOLHA>`), salvo com `CLAUDE_SECURESTORAGE_CONFIG_DIR` já posto; recusa ou
    falha: uma linha ("Keep: não deu para preparar o login desta aba (<motivo>); o Claude sobe como
    antes.") e o Claude sobe no login global;
  - "confiar nesta pasta?" é respondido sim (`keep ia confiar <shell>`, solto em segundo plano) onde o núcleo
    abona a pasta (`keep ia pode-confiar`, abaixo); fora dela a pergunta fica para a pessoa. A pergunta é o
    bloco no pé da tela, depois da última régua: termina no rodapé dela ("enter to confirm", com ou sem
    maiúscula: o Claude Code de dezembro de 2026 o escreve em minúsculas), tem o cabeçalho e no máximo 16
    linhas. O que o shell mostrava antes (um `/exit` na mesma aba,
    o comando que subiu o Claude) fica acima da régua e não conta. A pergunta impressa numa conversa fica acima
    da caixa de entrada e também não conta. A mesma regra vale no app do Mac (`ClaudeTrustDialog`) e no do
    Windows (`trust.ts`). A aba que ficou na pergunta sem ninguém para responder (a do `keep nova`, que só
    digita a linha; a de um `keep ia confiar` que desistiu em 40 s) a rodada do `keep continuar` responde
    (`confiar::responder_paradas`), com a mesma regra; o `keep nova` solta o `keep ia confiar` com
    `--pasta-dada=<pasta>`, onde o sim vale;
  - o programa sobe pelo `confinar` (preso à pasta do workspace quando há uma; ver "O que a IA presa
    alcança", abaixo);
  - o que não abre conversa (`claude mcp|update|auth|doctor|plugin…`, `--version`, `--help`) roda
    direto; `claude agents|attach|rc|remote-control` e o `codex` passam só pelo `confinar`.
- Imagens na conversa (as miniaturas do Claude Code, pelo protocolo do kitty): o keepd guarda a transmissão de cada uma
  e a repete a quem se liga à aba, então reabrir o app as traz de volta (`crates/keep-vt/src/images.rs`; até 6 MB por
  aba, as mais antigas saem primeiro). O keepd que faz isso põe `KEEP_IMAGES=1` nas abas. Sem ela (um keepd anterior,
  até o reinício do computador), o `keep ia rodar` sobe o Claude com `CLAUDE_CODE_IMAGE_THUMBNAILS=0`, a não ser
  que a pessoa tenha posto a variável: a imagem sumiria ao reabrir o app e ficaria só a moldura. Uma imagem posta no
  cursor, sem os marcadores Unicode (`icat`), só volta quando o programa a desenha de novo.
- Windows: o keepd põe as funções no PowerShell de cada aba (5.1 ou 7) antes do primeiro prompt
  (`crates/keepd/src/ai.ps1`, montado por `shellhook.rs`, junto do gancho do prompt):
  - `claude`, numa aba do Keep sem armazém posto (`KEEP_WORKSPACE` sim, `CLAUDE_SECURESTORAGE_CONFIG_DIR`
    não), pergunta `keep ia preparar --ws=<W> --shell=<pid do PowerShell> [--escolha=<KEEP_IA_ESCOLHA>]
    [--conversa=<id>] --json` e, com a pasta na resposta, roda o Claude de verdade com a variável posta só naquela
    subida (tirada ao sair, também no Ctrl+C); a conversa é a do `--resume <id>` (`-r <id>`, `--resume=<id>`), e
    o `conversaNaoPassou` da resposta vira uma linha amarela;
  - o `keep` é o `KEEP_IA_BIN`, que o keepd põe em toda aba (a pasta do próprio keepd; um valor já posto
    vale), e a pasta dele vai para o fim do PATH da aba, para `keep nova`, `keep ls` e os outros;
  - falha segura: se o keep recusa ou não responde, uma linha avisa ("Keep: não deu para preparar o login
    desta aba (…); o Claude sobe como antes.") e o Claude sobe como subiria;
  - o que não abre conversa passa direto, sem perguntar nada: `-v`, `--version`, `-h`, `--help`,
    `agents`, `attach`, `rc`, `remote-control`, `auth`, `auto-mode`, `config`, `daemon`, `doctor`,
    `gateway`, `help`, `import`, `install`, `kill`, `logs`, `mcp`, `plugin`, `plugins`, `project`,
    `respawn`, `rm`, `setup-token`, `stop`, `ultrareview`, `update`, `upgrade` (a lista da função do
    Mac); um Claude aberto de dentro de outro herda o armazém da aba e também passa direto;
  - argumentos (os vazios também), entrada em pipe e código de saída chegam ao programa e voltam como
    chegariam sem a função, com a ressalva do próprio PowerShell: o `--` digitado sem aspas é consumido
    por ele antes da função (`claude -- texto` chega como `claude texto`; entre aspas, `claude '--' texto`,
    chega inteiro); o programa é o que o PowerShell acharia sem ela (o primeiro `claude` do PATH,
    programa ou script: o `claude.exe` da instalação nativa ou o `claude.cmd` do npm);
  - `codex` passa pela mesma porta, sem nada a preparar;
  - o encaixe do `keep ia confinar` (o `_keep_ia` da função do Mac) está LIGADO: a contenção da IA a
    uma pasta passou no CI do Windows (`CONFINEMENT_ENFORCED = true` em `confinement.ts`;
    `confinar_win::ENCAIXE_POWERSHELL`) e a função chama o `confinar` (a linha `function global:__KeepConfining
    { $true }` de `ai.ps1`; desligar é trocá-la por `{ $false }`, junto com o `CONFINEMENT_ENFORCED`).
    `claude` e `codex` numa aba do Keep sobem por `keep ia confinar -- <programa> <argumentos>`: com uma
    pasta escolhida para o workspace a IA sobe presa a ela, e sem pasta o `confinar` roda o programa como
    sempre. `claude agents`, `attach`, `rc` e `remote-control` (sem armazém) e um Claude aberto de dentro de
    outro também passam por ele, e o que não abre conversa (a lista acima, menos esses quatro) segue direto.
    A função não cai para a subida solta quando o keep recusa (a pasta sumiu, `claude agents` num workspace
    preso): vale o que o keep disse, com o código de saída dele. O programa entregue ao keep é um arquivo que
    ele sabe iniciar (o `claude.exe` ou o `claude.cmd` do npm), e nunca o `claude.ps1` que o PowerShell
    preferiria; um `claude.ps1` sozinho, sem `.exe` nem `.cmd` ao lado, roda direto, sem prender. Sem
    `KEEP_IA_BIN` (fora do Keep, ou um caminho que não é um arquivo), a subida é direta. Testado com um `pwsh`
    7 de verdade e um `confinar` de mentira; o `confinar` de verdade, no CI do Windows (fatia `confine`);
  - função ou alias de mesmo nome que a pessoa já tenha no perfil nunca é trocado;
  - a resposta do keep é lida em UTF-8, qualquer que seja a página de código do console: uma pasta de
    usuário com acento (`C:\Users\José`) não vira outra.
- Cmd e Git Bash não têm esse gancho (um `claude` digitado ali roda no login global), e o WSL é um Linux
  que o crate não enxerga por dentro (o `keep ia` vê só o `wsl.exe`); o PowerShell é o shell das abas do
  Windows.
- O que a função do Mac tem e a do Windows não: o `--effort max` e o `--allow-dangerously-skip-permissions`
  (preferências do autor, do kit), o `claude-flags-retomada`, a resposta de "confiar nesta pasta?"
  (`keep ia confiar`, fatia `terminal`).

### O que a IA presa alcança (macOS)

O perfil do `sandbox-exec` (`confinar::perfil`) nega `/Users` e `/Volumes` e devolve a pasta presa, o git de
uma worktree de verdade dela, `~/.claude`, `~/.claude.json` (e o temporário com que o CLI o grava),
`~/.codex`, `~/.local/state`, os caches e o Chaveiro; para ler, os programas e a configuração do git. Os
programas instalados fora de `/Users` que a pessoa pode trocar (`/Applications`, `/Library`, `/opt`,
`/usr/local`: o Keep.app, o Homebrew) ficam só para ler: trocado pela IA presa, o `keep` do app ou o `python3`
de um gancho rodaria na sessão seguinte, fora do sandbox. De `~/.claude`, que o Claude preso lê e grava ao
abrir, sai depois:

- só para ler: `settings.json`, `settings.local.json`, `CLAUDE.md`, `skills/`, `plugins/`, `agents/`,
  `commands/`, `hooks/`, `rules/` e `output-styles/` — o que toda sessão do Claude, presa ou não, executa ou toma
  como instrução —, também no destino quando `~/.claude` é um link; o que o `CLAUDE.md` importa (`@…`, até cinco
  níveis, exista ou não, de qualquer extensão); e os caminhos que essa configuração cita, dentro ou fora da casa,
  com as pastas acima deles: o script
  da linha de status, o de um gancho e, quando é um script numa subpasta de `~/.claude` que não é de estado do
  CLI, os vizinhos dele; uma pasta de programas (o valor de um `…PATH` do `env`) fica inteira, quando está dentro
  do que a IA presa grava na casa. Ficam de fora os alvos de redirecionamento de saída, `/dev` e os dados que o
  gancho só lê ou grava (`.json`, `.jsonl`, `.log`, `.csv`, `.lock`, o `~/.claude.json`), que muitas vezes são o
  próprio estado do CLI; um `.md` ou `.txt` citado fica só para ler, porque um gancho que o põe na conversa faz
  dele instrução. É uma leitura do texto da configuração (as palavras do shell e os caminhos soltos, como os de um
  `bash -c "…"`): um script chamado por outro, um arquivo que um gancho lê por conta própria ou um caminho dado por
  variável não são seguidos. Gravar, trocar por renomeação, apagar ou criar link para eles é recusado;
- fechado: `contas/` (o cofre do kit, os armazéns das contas e das outras abas), menos o armazém da própria
  aba (`CLAUDE_SECURESTORAGE_CONFIG_DIR`, uma pasta de `contas/abas` ou `contas/fixas` que não seja link), onde
  o CLI põe as travas do login;
- dos transcritos e da memória (`projects/`), só a pasta que o Claude Code dá à pasta presa e às subpastas
  dela (o caminho em NFC com tudo que não é letra ou algarismo ASCII trocado por `-`; pasta de outro nome que
  comece igual seguido de `-`, como `app-velho` ao lado de `app`, entra junto; presa a uma pasta rasa, como
  `~/Projetos`, a IA alcança os transcritos de todos os projetos abaixo dela, como já alcança os arquivos deles).
  A lista de `projects/` fica fechada, e uma pasta de transcritos que é link não é seguida: a IA presa poderia
  trocar a dela por um link e alargar a subida seguinte; sem ela, o Claude preso conversa, mas não guarda a
  conversa. `projects/` nasce antes da subida, numa casa que ainda não a tem;
- a própria `~/.claude` não se renomeia (levá-la inteira para `~/.cache`, mexer lá e devolver passaria por cima
  de tudo), o que não impede criar nada dentro dela.

Provado com o Claude Code 2.1.319 de verdade, uma negação por vez: login, conversa nova e retomada, no `-p` e
no terminal (com a pergunta de confiança). Os ganchos globais que gravam log em `hooks/` já ignoram a falha. Um
script que a configuração global cita e que fica dentro da pasta presa continua da IA presa, como o resto da
pasta: ao prender uma pasta, os ganchos globais que rodam um script dela passam a rodar o que a IA deixar ali.

#### A configuração própria do Claude preso

O Claude preso no armazém de login da aba sobe com uma configuração própria (`CLAUDE_CONFIG_DIR` =
`~/.claude/presas/<nome>`, uma por pasta presa: o nome que o Claude Code dá aos transcritos dela, até 80
caracteres, e um hash do caminho; `confinar::config_da_presa`). O Keep a monta antes de subir, de fora do sandbox:

- um link para cada item que toda sessão lê ao abrir (os dez acima), que seguem só para ler: a configuração da
  pessoa vale presa e não se troca por ela;
- um link para a pasta dos transcritos do projeto (e da subpasta em que o programa começa), que fica onde o Keep e
  o Claude sem sandbox a acham: a retomada e a lista das conversas não mudam, e as conversas presas de antes
  continuam lá;
- o `.claude.json`, refeito a cada subida do `~/.claude.json` da pessoa (as preferências, a conta, os servidores
  MCP; dos projetos, só os da pasta presa e, dos de cima dela, a raiz do repositório), com o que o Claude preso
  gravou nos dele por cima;
- a `.pasta`, com a pasta presa, que o Keep lê para saber de quem são as sessões gravadas ali (o estado de cada
  aba, a restauração, as worktrees: `caminhos::pastas_de_sessoes`); uma sessão dali só vale de um processo que sobe
  com essa configuração (o `CLAUDE_CONFIG_DIR` do ambiente dele, que nenhuma IA presa troca no de outro), com o
  `cwd` dentro da pasta presa (`caminhos::sessao_da_presa`).

O perfil então fecha, para ler e para gravar, o estado do CLI na `~/.claude` de verdade, que o Claude preso não
usa mais: `shell-snapshots/` e `session-env/` (o retrato do shell e o ambiente que cada sessão relê a cada comando
Bash), `sessions/` (com o canal de mensagens e a chave de cada sessão), `history.jsonl`, `file-history/`,
`todos/`, `plans/`, `uploads/`, `paste-cache/`, `ide/`, as outras configurações próprias e o `~/.claude.json`, onde
um servidor MCP gravado subiria em toda sessão. Da configuração própria, a IA presa grava tudo, menos a `.pasta` e a
própria pasta. As pastas das ferramentas da pessoa em `~/.claude` (as que os ganchos dela usam) continuam como
estavam. Em qualquer modo, o perfil nega conectar ao canal de mensagens entre as sessões do Claude Code
(`/tmp/cc-socks/`), por onde a IA presa mandaria pedidos a uma sessão sem sandbox, e fecha `presas/`: o Keep monta
as configurações próprias de fora do sandbox e lê as sessões delas, e uma IA presa que plantasse ali um link (para
a própria `~/.claude`) ou uma `.pasta` faria a montagem apagar o que é da pessoa ou forjaria sessões. A montagem só
segue pastas de verdade (um link em `presas/`, na configuração própria, em `projects/` ou no temporário do
`.claude.json` sai antes), e o Keep lê dali só arquivos comuns e pequenos.

Sem o armazém da aba (sem conta no Keep), o Claude usa o login global, que mora no item do Chaveiro da pasta de
configuração: noutra pasta ele pediria outro login, e a IA presa fica na `~/.claude` de sempre, ainda alcançando o
`~/.claude.json`, `shell-snapshots/`, `session-env/` e, para ler, o histórico e as sessões. Com um
`CLAUDE_CONFIG_DIR` da pessoa, fica o dela.

Provado com o Claude Code 2.1.322 de verdade no armazém de uma aba: login, conversa nova e retomada no `-p` e no
terminal, na pasta e numa subpasta; a sessão nasce na configuração própria e o transcrito na pasta de verdade.
Presa, a IA não lê `~/.claude/sessions`, `~/.claude.json` nem `history.jsonl`, não cria em `shell-snapshots/`, lê e
não grava a configuração da pessoa pelos links, grava na própria, não troca a `.pasta`, não lê transcrito de outro
projeto, não lista `contas/` e não conecta ao canal de mensagens. Ainda ao alcance dela: o Chaveiro (os itens do
Claude confiam no `security`), a rede e as pastas das ferramentas da pessoa em `~/.claude`. No Windows, a
configuração própria ainda não existe.

### O que a IA presa alcança (Windows)

O plano do token restrito (`confinar_win::plano`) tira de `.claude` o mesmo que o perfil do macOS, com negações na
DACL de cada item, num SID só delas (`sid_nega`) que todo token preso leva: o `SetEntriesInAcl` funde a permissão e
a negação de um mesmo SID, e a permissão de `.claude` voltaria a ser dada, percorrendo a pasta, a cada subida. A
negação explícita vence a permissão herdada de `.claude`, e a permissão explícita (o armazém da aba, a pasta dos
transcritos do projeto preso) vence a negação herdada de `contas\` e de `projects\`; por isso uma permissão ou
uma negação só conta como dada se for explícita (`sistema::concedido`). Toda negação é obrigatória: sem ela, a IA
não sobe. O `CLAUDE_CONFIG_DIR` da pessoa não é concedido, como no macOS: as negações de `.claude` não valeriam nele.

A permissão fica gravada no caminho depois que a IA sai, então nunca vai a um SID que toda IA presa leva quando o
caminho é de uma pasta só ou de uma aba só: as pastas dos transcritos do projeto vão ao SID da pasta presa, e as
pastas das variáveis (o armazém da aba, o `CODEX_HOME` de uma conta extra) a um SID do próprio caminho
(`sid_do_caminho`), que só o token da subida que as usa leva. A permissão que uma versão antiga
deu ao SID base nessas pastas (os armazéns das abas e das contas fixas, os `CODEX_HOME` de `~\.codex-contas`, e o
`CLAUDE_CONFIG_DIR` da pessoa, que ela concedia) é revogada na subida seguinte.

- só para ler: os dez itens do macOS (as pastas, com o que nascer nelas); o que o `CLAUDE.md` importa; e o que a
  configuração cita e cai numa área que a IA grava (`.claude`, `.codex`, `.local\state`, `.cache`, a área privada
  do Keep e as pastas das variáveis), lido também nas formas do Windows (`C:\`, `~\`, `%USERPROFILE%\`,
  `$env:USERPROFILE\`, o `/c/…` do Git Bash e o `PATH` separado por `;`). A pasta de um script numa subpasta de
  `.claude` que não é de estado do CLI e uma pasta de programas vão inteiras; as pastas acima, dentro da área, não
  se apagam nem se renomeiam. Fora das áreas o token já não grava, e a permissão dos arquivos do usuário fica como
  está;
- fechado (sem ler nem listar; atravessar continua): `contas\` e `projects\`, menos o armazém da aba e as pastas
  dos transcritos da pasta presa e da subpasta em que o programa começa; e `presas\`, as configurações próprias do
  macOS, que o Keep lê;
- `.claude` não se apaga nem se renomeia, e criar dentro dela continua.

A negação mora no próprio item, e o que não existe não tem onde pô-la: antes da subida, o Keep cria o que falta
(`settings.json` e `settings.local.json` com `{}`, o `CLAUDE.md` vazio, as pastas vazias, `contas\` e
`projects\`), o script citado que falta e o `.md` ou `.txt` importado que falta, vazios. O que falta e não é
nenhum desses (um cache) fica de fora: criá-lo poria um arquivo onde um programa espera outra coisa. Os
transcritos de uma subpasta que o Claude abre depois e os de um caminho que passa de 200 caracteres (o CLI
acrescenta um hash) não têm pasta: o Claude preso conversa sem guardá-los.

Limites que o macOS não tem, por a negação ser do objeto e não do caminho: um programa do usuário que troca um
desses arquivos por outro (grava um temporário e renomeia por cima) leva a negação junto, e até a IA subir de novo
o arquivo novo fica gravável pela IA presa que estiver rodando; uma pasta movida para dentro de `.claude` leva a
permissão que tinha; e as negações ficam depois que a configuração deixa de citar o caminho (valem só para a IA
presa). Fechar isso pede o mesmo `CLAUDE_CONFIG_DIR` próprio do macOS.

No CI do Windows, o autoteste (`keep ia confinar --autoteste`) dá as negações numa `.claude` de prova e confere
que o preso lê e não grava nem apaga o que é só para ler, não cria na pasta só para ler (e o que já estava nela
herda a negação), não lê nem lista o cofre, grava no que o cofre libera, não grava no que só herdou a permissão e
não leva para outro lugar a pasta que só não se apaga, onde continua criando; e que a pasta de uma variável só vale
para a subida que a usa, com a permissão antiga do SID base revogada. O roteiro `tools/confine-test.ps1`,
com o Claude Code de verdade preso, confere a `.claude` do executor: lê e não grava a configuração, não cria nas
skills, não lista `contas\` nem `projects\`. Não visto: o Claude Code logado de verdade, preso no Windows.

### O gancho da conta da aba

`keep ia conta-da-aba --gancho` (acima, em "Respostas") é um `UserPromptSubmit` do Claude Code. No Windows
o app o acrescenta ao abrir (`claudeHooks.ts`, `iaHooks.ts`), depois da statusLine, que escreve o mesmo
arquivo. No Mac, desde a 0.3.2, o app roda `keep ia ajustar-claude` uma vez por abertura (só o app da
pessoa, `dev.luhw.keep`: o KeepDev não), que faz o mesmo com o `keep` de dentro dele: a statusLine
`<keep> ia statusline` e o gancho `<keep> ia conta-da-aba --gancho`, o caminho como está ou entre aspas
simples quando tem espaço ou acento (um caminho com aspas simples não é gravado). Antes disso o autor os
tinha à mão, e um Mac novo ficava sem a barra do Claude e sem o gancho (20/10/2026). As regras são as
mesmas nos dois sistemas (`crates/keep-ia/src/ajustar_claude.rs` no Mac):

- `"hooks": {"UserPromptSubmit": [{"hooks": [{"type": "command", "command": "\"C:/…/keep.exe\" ia
  conta-da-aba --gancho", "timeout": 10}]}]}`, no Windows com o caminho entre aspas e em barras normais,
  como a statusLine: o Claude Code roda o comando pelo Git Bash, ou pelo cmd na falta dele;
- uma statusLine que já roda este `keep` fica; outra é da pessoa e não é tocada;
- no Mac, a statusLine ou o gancho de um Keep que mudou de lugar (o `keep` de dentro de um `.app` que não
  existe mais) passa para o caminho de agora, e nada é gravado quando o app roda de uma cópia temporária do
  macOS (App Translocation: o Keep aberto direto da pasta de downloads), cujo caminho some quando ele fecha;
- os ganchos que a pessoa já tem ficam como estão, byte a byte: o grupo novo entra depois do último, no
  recuo e nas quebras de linha do arquivo, e o resultado é conferido (o arquivo relido tem de ser o
  mesmo mais o gancho; senão nada é gravado). O mesmo comando é "já é o do Keep"; um gancho com
  `ia conta-da-aba --gancho` de outro lugar é da pessoa e não é tocado; arquivo que não é JSON, ou
  `hooks` de outro formato, também não;
- só onde a pasta do Claude Code existe (ele ainda não rodou aqui: nada é criado), e gravado só por cima
  do texto que foi lido (compare-and-swap, como a statusLine), com a permissão que o arquivo tinha;
- a resposta do Mac: `{"ok": true, "statusLine": {"feito": …}, "gancho": {"feito": …}}`, com `gravada`/`gravado`,
  `ja-e-do-keep`, `outra`/`outro` (e o `comando` que está lá), `sem-pasta`, `mudou` (fica para a próxima
  abertura) ou `nao-tocado` (e o `porque`); o app só registra no rastro quando algo foi feito ou recusado;
- o Codex não ganha gancho do Keep: o Mac também não instala nenhum no `hooks.json` dele (o que há ali é
  do Jev), e a conta de uma aba do Codex não muda enquanto ele roda (não há troca a quente).

## Consumo

- Claude: `GET https://api.anthropic.com/api/oauth/usage` (`anthropic-beta: oauth-2025-04-20`).
- GPT: `GET https://chatgpt.com/backend-api/wham/usage` (`ChatGPT-Account-Id`).
- Uma medição por conta a cada 5 min; "Medir agora" força (no mínimo 15 s entre forçadas); 429
  respeita `Retry-After`. As leituras (sem token) ficam em `<estado>/uso.json`.
- O "Medir agora" que encontra outra rodada medindo (a da sincronização, um `keep ia uso` num terminal) espera ela
  terminar, até 30 s, e mede depois dela; antes devolvia o que havia, e o rodapé seguia com o número de antes. O app
  do Mac pergunta ao núcleo a cada clique (o limite de 15 s é só o do núcleo) e diz "medindo…" até a resposta; se ela
  falha, diz o motivo.
- Cada leitura diz a idade no rodapé ("medido agora", "medido há 40 s", "medido há 3 min"; a linha dobrada, na dica
  e para o leitor de tela), e a uma conta sem leitura nova o motivo vem junto (o 429 e até quando). Dobrada, a leitura
  velha (mais de 15 min) ou mantida por uma falha fica esmaecida, como aberta, com a idade ao lado dos números ("há
  1h") e o motivo na dica: nunca o número velho como se fosse novo. O app do Mac vigia
  o `uso.json`: o que qualquer rodada grava aparece em até 2 s, sem esperar a rodada do app, de minuto em minuto
  (pedido de 10/12/2026: "a atualização do uso da IA está com delay").

## Jev (crédito do OpenRouter)

A conta **⇄ Jev · OpenRouter** aparece no **Consumo de IA** do Mac e do Windows quando o Jev está
instalado, mesmo sem chave. Se houver uma chave sem a instalação do Jev, o rodapé ainda mostra o consumo,
sem chavinha. A conta não entra na ordem de prioridade e não pode ser escolhida numa aba.

- Com chave, a chavinha fica à direita do valor do gasto, na coluna das outras contas, com o rodapé
  aberto ou dobrado. Sem chave, fica ao lado do nome.
  Desligado, o nome fica esmaecido e os ganchos deixam de usar o Jev. Com chave, o consumo segue medido
  por `keep ia jev [--agora] [--cache]`.

- Chave: no macOS, o item `openrouter-api-key` do Chaveiro (`security find-generic-password -w`, o mesmo
  que a skill usa); no Windows, a credencial genérica `openrouter-api-key` do Gerenciador de Credenciais;
  nos outros, `<estado>/openrouter.key` (só do dono). Fora do macOS, `OPENROUTER_API_KEY` vale antes.
  Sem chave, `jev: null` e a leitura guardada some. Se o Jev estiver instalado, a linha indica "sem chave"
  e a dica aponta para **+ → Conectar o Jev ao OpenRouter…**. A chave nunca vai para o cache. Com o Chaveiro trancado, o Keep não chama o `security` (abriria um pedido de senha): fica a
  leitura guardada, com o `problem` "Chaveiro trancado: o saldo volta quando ele destrancar", e a leitura volta
  sozinha quando ele destrancar.
- Mede: `GET https://openrouter.ai/api/v1/credits` (o que a conta comprou e gastou) e `/api/v1/key` (teto e
  gasto da chave do Jev). O que o Jev ainda pode gastar é o menor dos dois saldos.
- Aberto, o bloco mostra **Jev** na primeira linha e **OpenRouter** com a lixeira na segunda, como a linha
  de e-mail das contas. A terceira linha traz **Gasto em 30 dias** por extenso, a barra, o valor e a chavinha,
  nessa ordem. O gasto usa `spent30d`, não o total da chave nem o consumo da conta. A barra compara esse
  gasto ao teto da chave, ou ao crédito comprado quando não há teto. Sem histórico, mostra um traço sem barra.
  Na linha seguinte, **Saldo** precede o crédito restante na conta (`total - used`). Os valores de saldo e gasto
  ficam alinhados pela borda direita, inclusive com fonte ampliada. **Pôr Crédito** fica à direita do saldo,
  na coluna da chavinha da linha de gasto.
  Ele abre os créditos do OpenRouter e permanece disponível com chave mesmo sem leitura do saldo.
- Dobrado, **Jev · OpenRouter**, o valor de 30 dias e a chavinha cabem em uma linha, sem lixeira, barra,
  saldo nem **Pôr Crédito**. Sem chave, em ambos os modos, só ficam o nome, **sem chave** e a chavinha do Jev
  instalado.
- A dica separa o gasto da chave do Keep desde a criação, hoje e no mês, do gasto de 30 dias do livro e do
  saldo da conta. Quando a chave tem teto, a dica também mostra quanto o Jev ainda pode gastar. A mesma chave
  em dois computadores soma o consumo de ambos na medição da chave.
- Conectar: o "+" do rodapé oferece "Conectar o Jev ao OpenRouter…" ("Reconectar…" quando já há chave):
  `keep ia entrar openrouter --ws=<W>` abre uma aba com `keep ia login openrouter`, o login do OpenRouter
  no navegador (OAuth PKCE: `https://openrouter.ai/auth` com volta em `http://localhost:<porta>/callback`,
  `POST /api/v1/auth/keys` troca o código pela chave). A chave "Jev (Keep)" é conferida (`/api/v1/key`),
  guardada no lugar acima e lida de volta; o saldo é medido na hora (o rodapé vê o `jev.json` mudar) e a
  aba se fecha. Sem limite de crédito na autorização, a chave usa todo o crédito da conta.
- Desconectar: a lixeira ao lado de **OpenRouter**, no bloco aberto, pede a confirmação
  (`keep ia jev desconectar --seco --json`). Só **Apagar chave** executa `--confirmar`. O núcleo remove a
  credencial local (serviço `openrouter-api-key` da conta do usuário no Chaveiro ou no Gerenciador de
  Credenciais, ou `<estado>/openrouter.key`) e a leitura guardada. Não apaga o livro nem mexe na conta ou
  na chave no servidor. A linha volta a indicar **sem chave** se o Jev está instalado, e o **+** volta a
  oferecer **Conectar**. O comando recusa uma aba ou uma IA e não remove `OPENROUTER_API_KEY` do ambiente.
- Uma leitura por minuto (duas consultas de metadados, que o OpenRouter não cobra); "Medir agora" a cada
  15 s; 429 respeita `Retry-After`. Leitura guardada em `<estado>/jev.json`.
- Tempo real: o OpenRouter leva uns dois minutos para contar uma decisão (2 min 20 s medidos em
  05/10/2026). A skill `jev` anota cada chamada paga em `~/.claude/jev/chamadas.jsonl`, uma linha JSON
  por chamada: `{"quando": <segundos desde 1970>, "custo_usd": <dólares, o "usage.cost" da resposta>,
  "chave": <12 primeiros dígitos hexadecimais do SHA-256 da chave, sem o fim de linha>}`. O núcleo soma
  ao saldo as chamadas da chave dele que a leitura ainda não contou (`pending`) e, a cada leitura nova,
  casa o que a chave gastou desde a anterior com as chamadas mais antigas do livro (1% de folga para o
  arredondamento; a sobra que não cobre uma chamada inteira fica para a leitura seguinte). Chamada não
  contada em 10 min sai da soma; chave nova começa o livro do zero. Os dois apps vigiam o livro no
  olhar de 2 s e pedem `--cache`: uma decisão aparece no rodapé em uns 2 s, sem ir à rede.
- Gasto de 30 dias (`spent30d`): o que o Jev gasta no OpenRouter pelo Keep DESTA máquina em 30 dias, sem os
  outros programas da mesma conta (pedido de 23/11/2026): a soma do `custo_usd` das decisões do livro
  (`chamadas.jsonl`, todas as chaves desta máquina) nos últimos 30 dias. Com o livro mais curto que 30 dias, na
  proporção; com menos de um dia, não há valor. O gasto aparece apenas no rodapé da barra lateral.
  O botão "Pôr Crédito" fica no bloco aberto e abre `https://openrouter.ai/settings/credits`.
- Os valores do Jev têm duas casas decimais: o número na tela muda quando o gasto acumulado das decisões
  completa um centavo (uma decisão custa de US$ 0,00002 a US$ 0,0002).
- Resposta: `{"jev": {"credit": {"total", "used", "keyLimit", "keyUsed", "usedToday", "usedThisMonth"},
  "measuredAt", "problem", "pending", "spent30d", "cambio"}}`, em dólares; `credit` já inclui `pending`, que só
  aparece quando há chamada à espera do OpenRouter.
- **Em reais** (pedido de 27/11/2026): o rodapé e as dicas mostram os valores do OpenRouter em
  reais, "R$ 1.234,56", sempre com duas casas.
  - A conta é R$ = US$ × PTAX × 1,02 (spread) × 1,035 (IOF). O `cambio` traz `data`, `ptax`, `spread`, `iof` e
    `fator` (reais por dólar), e os apps multiplicam por ele (`UsageText.money` no Mac, `money` no Windows).
  - A PTAX é a de venda do boletim de fechamento do Banco Central (API Olinda, `CotacaoDolarPeriodo` dos últimos 10
    dias, o fechamento mais recente). Fica em `ptax.json`, no estado do Keep (`keep_ia::ptax`).
  - A busca é uma vez por dia. Ela acontece quando o guardado é mais velho que o fechamento que já deve estar
    publicado: o do dia útil a partir das 13h de Brasília, ou o do dia útil anterior.
  - Enquanto o boletim não vem (sem rede, feriado, Banco Central atrasado), há no máximo uma tentativa por hora, e
    a cotação velha segue valendo, com a data dela na dica.
  - Com o Keep fechado, a busca acontece na primeira leitura do Jev depois de abrir.
  - Sem cotação nenhuma, os valores ficam em US$, e a dica diz que falta a PTAX. Com a PTAX, a dica mostra também o
    valor em US$.
  - `KEEP_IA_PTAX_URL` (só `http://127.0.0.1`) troca o endereço do Banco Central nos testes.
- Teste: `KEEP_IA_OPENROUTER_URL` e `KEEP_IA_OPENROUTER_AUTH_URL` (só `http://127.0.0.1`),
  `KEEP_IA_SECURITY` e `KEEP_IA_TESTE_CHAVEIRO` (uma pasta no lugar do cofre, em todo sistema),
  `KEEP_IA_NAVEGADOR` (o programa que recebe o endereço do login) e `KEEP_IA_LOGIN_PRAZO` (segundos). O
  app do macOS aponta os endereços para uma porta sem ouvinte quando lê uma casa falsa.

## IA de cada aba

- O daemon diz o processo da frente de cada aba (`List3`): vínculo `exato`. Daemon antigo, sem
  `List3`: os shells filhos do keepd casados com as abas pelo título da conversa do Claude, pelo
  tamanho do terminal, pelo programa e pela pasta, só onde o par é único: vínculo `provavel`. O
  `KEEP_WORKSPACE` do ambiente do shell desempata (primeiro com ele, depois sem: uma aba movida de
  workspace leva no shell o nome do antigo). O título igual ao de uma conversa do shell vale mais que o
  programa que o daemon antigo diz: ele diz `zsh` de uma aba em que o Claude roda com um filho na
  frente (um servidor MCP, um php), e nesse caso a IA da aba é o Claude ou Codex que segura o
  terminal dentro do shell. Digitar
  numa aba vai sempre pelo daemon (a aba certa); o vínculo só diz de que processo ler a conta e a
  conversa, e o id da conversa vem, de preferência, da própria tela ao sair do programa.
- Conta da aba = ambiente do processo (`KEEP_IA_ESCOLHA`, ou o `CLAUDE_KIT_CONTA` do kit;
  `CLAUDE_SECURESTORAGE_CONFIG_DIR`; `CODEX_HOME`). O Keep põe `KEEP_IA_ESCOLHA=<chave>` na linha que
  sobe a IA, para lembrar a escolha ("seguir a ordem" ou uma conta) em qualquer conta e motor. Sem
  marca: Claude no global = seguir a ordem; numa pasta própria = presa nessa conta; Codex = preso na
  conta dele. Claude no armazém de uma aba: a escolha e a conta são as do estado dele (mudam com o
  processo vivo).
- Conversa da aba: Claude por `~/.claude/sessions/<pid>.json` (conferido pelo `procStart`, que diz
  também se ele está `busy`/`waiting`); Codex pela linha de comando (`resume <id>`) e pelo daemon dele
  (`app-server-control.sock`, só leitura e `turn/interrupt`; no Windows, só a tela).
- Os parâmetros com que a pessoa abriu a IA (modelo, esforço, permissões…) seguem para a próxima vez
  que ela subir na aba; a conversa, o texto inicial e os modos de rodar (`--print`, `--bg`…) não.

### Sair do Claude

A hibernação, o `keep geral fechar` e a troca que reabre a conversa saem do Claude da aba pela mesma porta,
`trocar::sai_do_claude`. Pedido de 05/12/2026: "o keep fica mandando /exit mas isso não funciona para hibernar
nem para fechar a aba".

- **Antes de sair, o que pararia trabalho é recusa** (`ocupada`), sem nada digitado: o que o rodapé conta
  ("2 shells"), os comandos que o Claude deixou rodando (as tarefas do Bash e os monitores, filhos dele que sobem
  pelo retrato do shell, `shell-snapshots`) e as tarefas agendadas só da sessão (`CronCreate`, o `/loop`), que
  não têm processo nem aparecem no rodapé ou na sessão: saem do transcrito, desde o nascimento do processo
  (`sessoes::trabalho_de_fundo`). Só a troca com `--interromper` sai mesmo assim, e o trabalho para.
- **Com rascunho de feedback na fila da conversa, a troca de conta sai mesmo assim, e nunca o envia** (pedido de
  10/12/2026: «descartar sem enviar nada à Anthropic, ou trocar sem perguntar»; a aba ficava presa na conta
  esgotada): o SIGTERM sai sem a pergunta dele, e ele fica na fila; no `/exit` digitado, o Esc o descarta, e o Enter,
  que o enviaria, nunca. Fora da troca (a hibernação, a aba geral fechando uma aba), a saída segue recusada
  (`rascunho-de-feedback`), nem com `--interromper`: o `/exit` pergunta por ele, e enviar ou descartar é da pessoa.
- **No macOS e no Linux, a saída é o SIGTERM ao processo do Claude da frente** (o pid que o keepd diz, com a
  sessão anotada). É o mesmo encerramento do `/exit` (grava a conversa, devolve o terminal, imprime o `--resume`,
  mantém a worktree), sem nada digitado na caixa, sem pergunta de saída e sem como a conversa ir para segundo plano
  com outro id. Sem sair em 20 s, o SIGKILL, só com o transcrito parado há 3 s e o processo ainda o mesmo.
- **O `/exit` digitado ficou para o Windows**, que não tem o sinal, e para o keepd antigo, que não diz o processo
  da frente. Ele não deixa mais o `/exit` na caixa: o que não pegou sai pelo Backspace. É um `/exit` por tentativa,
  e nenhum outro enquanto o último segue sem efeito na tela (`tela::exit_sem_efeito`: o último pedido enviado é o
  `/exit`, sem nada escrito depois): a tentativa seguinte é a recusa `exit-sem-efeito`, sem digitar. Um pedido
  depois dele, e o `/exit` volta a valer, uma vez.

Medido no Claude Code 2.1.337 numa aba de rascunho (05/12/2026):

| Caso | `/exit` digitado | SIGTERM |
| --- | --- | --- |
| Aba parada, logo depois de um turno | sai em 1,2 s | sai em 1,5 s, código 143, mesma conversa |
| Digitado enquanto o Claude ainda sobe | o texto fica na caixa com o menu aberto, o Enter se perde | sai |
| Texto e Enter no mesmo pacote | o Enter vira linha nova dentro da caixa | sai |
| Com `--worktree` | pergunta se mantém a worktree | sai em 1,4 s, worktree mantida, dica `claude … -w "X" -r <id>` |
| Tarefa agendada só da sessão | para na pergunta "Background work is running" | a tarefa morre sem aviso |
| Tarefa do Bash em segundo plano | para na mesma pergunta | o comando morre sem aviso |

Os dois últimos são a razão da recusa prévia. Antes da 0.3.137, a rodada de memória digitava o `/exit` a
cada minuto numa aba de trabalho com tarefa agendada, que nunca saía: 72 vezes nessa conversa até a 0.3.137 entrar, e nenhuma
depois. O Claude perguntava pela tarefa, e o Keep fechava a pergunta (Esc): na tela, uma linha `❯ /exit` atrás da
outra. A aba mostrava também "✔ Update installed · Restart to update" (o 2.1.336 rodando com o 2.1.337 instalado),
mas não era isso: num 2.1.336 nesse estado, parado, o `/exit` digitado saiu em 2 s, e o sinal em 2,2 s. O fechar
direto da aba (o CloseTab do keepd) também encerra o Claude de forma limpa, pelo SIGHUP, mas mataria o mesmo
trabalho; o `keep geral fechar` sai pelo sinal depois das recusas e só então fecha a aba.

A dica de retomada do 2.1.337 traz as opções com que o Claude subiu entre o `claude` e o `--resume`, e numa
worktree estreita usa a forma curta (`-w "X" -r <id>`): `tela::id_na_tela` e `tela::worktree_ao_retomar` leem as
duas formas, contando as linhas de baixo a partir da última com texto. Numa aba alta com a conversa curta, a dica fica
no alto da tela, acima de linhas em branco: medido com o Claude de verdade numa aba de 40 linhas, as 30 de baixo
estavam em branco, e a conversa da worktree acordava fora dela.

### Trocar

`trocar` (aba, para): de uma conta do Claude para outra com o Claude aberto, a troca a quente (acima):
nada sai, nada é digitado, vale com a aba trabalhando — salvo com a conversa gravada noutra conta, que sai e volta
nela (o dono da conversa, acima). A troca pedida (o rodapé, o menu, `keep ia trocar`) vale sempre como
`--interromper` (pedido de 10/12/2026: «se eu quiser trocar, tem que trocar e ponto final»): o turno, a pergunta
aberta e o trabalho em segundo plano param (no Unix o Claude sai pelo sinal mesmo sem parar no Esc), e o
`keep continuar` diz à conversa o que parou. Nada a segura (só o texto na caixa que o Keep não consegue ler, que a
saída perderia):

- O texto digitado e não enviado na caixa (também o que a pessoa teclou durante o turno interrompido) é lido da tela
  (`tela::texto_da_caixa`: a linha que a caixa quebrou sozinha volta a ser uma, e a quebra que a pessoa deu fica; o
  Claude Code 2.1.341 quebra no espaço e parte a palavra maior que a caixa, de largura igual às colunas − 4) e
  guardado em `<estado>/rascunhos/<ms>-<workspace>-<aba>.txt` (só o dono lê) antes de a aba sair da IA. A caixa
  esvazia pelo Backspace antes do `/quit` do Codex e do `/exit` digitado (que iriam para o fim do texto, e o Enter o
  enviaria); o sinal do Claude não digita nada. Com a IA nova de pé, a pergunta de como retomar a conversa grande
  respondida (docs/restauro.md, "Retomar pelo resumo") e a caixa vazia à vista (também com a IA já trabalhando no
  contexto da conversa anterior: a caixa aceita texto durante o turno), o texto volta colado nela (colagem
  delimitada; o Claude Code 2.1.341 mostra a colagem de 4 linhas ou mais, ou comprida, como "[Pasted text #1 +N
  lines]", e colar de novo a abre no texto). Voltou idêntico, com as mesmas quebras: o arquivo sai, e o resultado
  diz "o texto que estava na caixa voltou para ela". Voltou de outro jeito (numa linha só, sem a colagem delimitada;
  ou o marcador da colagem, que não mostra o texto): o resultado diz que voltou e onde está o original. Não voltou,
  ou a troca falhou depois de guardá-lo: o resultado diz onde ele está. O arquivo é gravado antes de qualquer tecla,
  e a caixa esvazia pelo que ela mostra a cada vez (o Esc pode ter devolvido a ela a última mensagem enviada). Sem
  conseguir gravar o arquivo, a aba fica como estava.
- A conversa da aba aberta noutro processo (outra aba, outro terminal): a aba retoma uma cópia dela
  (`claude --resume <id> --fork-session`: outro id, o histórico inteiro), e o processo de lá segue com a dele, sem
  nada tirado de quem o usa ("retomou uma cópia da conversa na IA·N …; a original segue aberta no processo P").

Na sincronização, o texto digitado e a conversa aberta noutro processo seguram a aba (a pessoa pode estar
escrevendo, e o que ela teclasse depois da saída iria ao shell); ela confere a tela (trabalhando,
diálogo, trabalho em segundo plano = `ocupada`, a não ser com `--interromper`; a sessão `status: "shell"` é o turno
encerrado com um shell em segundo plano, que o rodapé conta, e não turno em curso; o rascunho de feedback na fila
não segura a troca, e nunca é enviado: Sair do Claude, abaixo), sai do programa
(o Claude como em Sair do Claude, abaixo; o Codex pelo `/quit`), espera o shell, e digita a linha do shell da aba (zsh/bash/fish, PowerShell, cmd)
com o ambiente da conta (para o Claude, o armazém da aba) e a retomada
(`claude --resume <id>` / `codex resume <id>`). Se a pasta da aba sumiu (uma worktree apagada), a
linha entra antes na pasta em que a conversa do Claude começou (ou na casa): a IA não sobe numa pasta
que não existe. Mudar de motor abre conversa nova no outro, com o
contexto visível da anterior num arquivo privado. Conta fixa sem login = `precisa-login`: a conversa
não sai, abre-se a aba do login, e a troca acontece sozinha quando ele termina. O Claude que sobe na aba
tem a pergunta de confiança na pasta respondida como no `keep ia confiar` (a casa nunca fica gravada como
confiável, e o app só responde numa aba desenhada).

A aba parada no limite da conta em que está, ou numa conta esgotada pela leitura (`uso::no_limite`), parada por
outra aba há pouco ou desligada no rodapé, que a `sincronizar` precisa tirar dela, sai mesmo com trabalho em
segundo plano (pedidos de 09/12 e 10/12/2026: a aba não faz mais nada naquela conta): o trabalho para com a saída do
Claude, sem Esc nenhum (o Esc numa aba parada devolvia à caixa a última mensagem da pessoa), a espera de 5 min por
ele não a segura, e a aba geral recebe "bateu o limite" ("estava numa conta esgotada", "estava numa conta desligada
no rodapé") "e retomou a conversa na IA·N; o trabalho em segundo plano dela (…) parou na saída do Claude". Acima do
teto da semanal, não: a conta ainda serve, e o trabalho termina nela. A própria conversa sabe pelo "continue" do
`keep continuar`, que leva o que parou (`<estado>/fundo-parado/<conversa>`, gravado pela troca e apagado quando o
"continue" entra); a que não parou no limite não recebe o "continue", e o `keep continuar` lhe manda só o aviso,
uma vez, com a conversa parada e a caixa vazia: o trabalho em segundo plano parou, e as tarefas agendadas só da
sessão também, para ela refazer o que ainda for preciso.

O menu do limite ("What do you want to do?", "1. Stop and wait for limit to reset", "2. Wait here…", "3. Switch to
usage credits") fecha pelo Esc (`tela::dialogo_limite`), nunca pela opção 3, que ligaria os créditos de uso. O
Claude Code de dezembro de 2026 desenha o rodapé das perguntas em minúsculas ("enter to confirm · esc to cancel"), e
a troca, que só o reconhecia em maiúsculas, recusava a aba nele como "pergunta aberta" (10/12/2026: cinco abas
presas na conta esgotada); o `keep continuar`, o app do Mac e o do Windows liam o mesmo rodapé.

O resumo chega pronto na primeira mensagem: `keep ia iniciar-com-contexto` lê o cartão local e passa
seu conteúdo diretamente como argumento da IA, sem inserir mensagens no comando do shell. O arquivo
continua disponível para consulta; a IA não precisa gastar uma chamada para abri-lo. Comandos locais
como `/effort`, análises internas e atualizações intermediárias do Codex ficam fora do resumo.
A orientação é continuar somente trabalho autorizado pendente; uma tarefa concluída recebe uma
confirmação curta, sem repetir testes, consultas ao Git ou pesquisas por causa da troca.
No macOS e no Windows, o nome exibido da aba fica preservado durante a troca e salvo quando ela é aceita,
inclusive quando depende de login. Um nome escolhido pela pessoa durante a troca tem prioridade (no
Windows, "aba 3", o nome de quando não há título, não é nome a guardar).

### Entrar em outra conta

Aba nova rodando `keep ia login claude|gpt`: cria o armazém (pasta fixa nova, ou `CODEX_HOME` novo),
roda o login do Claude Code/Codex nele e, quando o login aparece, grava o `keep.json`, põe a conta no
fim da ordem e diz que terminou. A aba existe só para o login: quando ele dá certo, ela se fecha
sozinha 4 s depois (`--fechar-aba=<ws>:<n>`, que o Keep acrescenta ao abri-la); se falha, fica aberta
com o motivo.

### Excluir uma conta

Pedido de 04/12/2026: "quero que seja possível retirar uma conta de IA do Keep, era pra ter um botão para excluir com
um popup de confirmação". Cada conta do rodapé aberto tem uma lixeira ao lado do e-mail (sem e-mail, ao lado do
nome); no rodapé dobrado não há lixeira (pedido de 04/12/2026, Keep 0.3.116). O clique pergunta ao núcleo o que a
exclusão faria (`keep ia contas excluir <chave> --seco`), que devolve a pergunta pronta (`pergunta`: `titulo`,
`detalhe`, `acao`), igual no Mac e no Windows: a conta pelo número e e-mail, o que sai deste computador, as abas nela
e para onde vão, e, na última conta de um serviço, o aviso de que as conversas dele ficam sem conta. Só o "Excluir
Conta" exclui (`keep ia contas excluir <chave> [--ultima]`); a resposta diz o que foi feito numa frase (`feito`), que o
rodapé mostra. O módulo é `excluir.rs`.

- A última conta do Claude (ou do GPT) só sai com `--ultima`, que o app manda quando a pergunta foi a dela; sem ele a
  recusa é `ultima-conta`. Com o kit cuidando das contas do Claude (gerente externo), a conta do Claude não sai
  (`gerente-externo`); com o Chaveiro trancado, também não (`chaveiro`).
- Primeiro as abas. A escolha guardada que nomeia a conta passa a seguir a ordem: a do armazém da aba
  (`quente::soltar_escolha`, com "conta excluída" como origem) e a da conversa hibernada (`adormecidas.json`; no GPT,
  a outra conta do GPT). A aba aberta nela troca como no menu: a do Claude para a primeira conta ligada que roda, a
  quente; a do Codex para a primeira outra conta do GPT ligada no rodapé, na mesma conversa (sem nenhuma, fica). A que
  não troca agora (trabalhando, com um diálogo na frente) fica em `pendentes`: a do Claude, a sincronização da ordem
  leva na rodada seguinte; a do Codex, a pessoa troca pelo menu dela. A aba que roda o Claude direto num login da
  conta (sem armazém de aba) não troca sem sair dele, e a pergunta diz isso.
- Depois os logins, sob a trava das rodadas da renovação (`renovar::trava_da_rodada`) e as travas do Claude Code em
  cada armazém: o login global perde só a chave `claudeAiOauth`, como no `/logout` do Claude Code (lido no 2.1.336),
  e o resto dele (o `mcpOAuth` dos servidores MCP) fica; no macOS, o item do Chaveiro e a cópia em
  `~/.claude/.credentials.json`. A pasta fixa sai inteira, com o login dela; o slot do cofre do kit sai; no GPT, só o
  `auth.json` do `CODEX_HOME` (a configuração, o histórico de comandos e os bancos do Codex ficam, e as conversas
  moram no `~/.codex/sessions`). Um armazém sem a chave `claudeAiOauth` não é conta: a exclusão do login global não
  deixa uma conta "global" com aviso no lugar (o login recusado pelo servidor tem a chave, com o refresh zerado, e
  segue pedindo login).
- Por fim a fila (as linhas dela saem; as outras ficam, com o teto) e as chavinhas desligadas dela. Um armazém que não
  sai deixa a conta na fila e a recusa diz qual (`erro`, com `apagados`).
- Sem outra conta do Claude que rode, o acesso da conta excluída sai também dos armazéns das abas
  (`quente::esquecer_dono`, em `semAcesso`): o Claude delas fica sem login até outra conta entrar.
- Nunca as conversas, nem o que é de outra conta.

### Senha para a IA

Pedidos de 04/12/2026: "um botão para eu abrir um modal para escrever uma senha, para a IA usar a senha sem eu precisar
colocar a senha no chat"; depois, que cada senha diga de que é e que o botão fique no topo da janela, ao lado do
relógio. A chave do topo (no macOS, à direita da hora, ou de onde a bateria e a hora ficariam com a barra de menus à
vista; com a barra lateral fechada, na fileira de abas; no Windows, à direita da hora e da bateria em tela cheia, ou de
onde elas ficariam, na barra lateral ou na barra de título com ela escondida) abre a folha das senhas: as guardadas, só pelo nome, cada uma com Editar e Apagar, e os
campos "De que é esta senha" (obrigatório) e a senha, que mostra pontos. "Guardar" (o Return) só vale com o nome e a
senha; ao editar, uma senha vazia mantém a guardada (renomear). O app manda a senha ao núcleo pela entrada padrão
(`keep ia senha guardar --nome=…`), nunca pela linha de comando, e o núcleo guarda cada uma num item próprio do
Chaveiro do macOS ou do Gerenciador de Credenciais do Windows, `Keep: senha para a IA (<nome>)`, como grava os logins
(`security -i`, fora do `ps`). Ao lado, em `~/.claude/contas/.senha.json`, só os nomes e desde quando: `~/.claude` e o
Chaveiro são o que a IA presa à pasta do workspace alcança. O módulo é `senha.rs`.

No Windows, a IA presa à pasta do workspace não alcança o Gerenciador de Credenciais (token restrito): o `keep ia
senha usar` preso diz isso, em vez de dizer que a senha sumiu (`docs/paridade-windows.md`, "Botão Senha no Windows").
Nos testes, `KEEP_IA_TESTE_CHAVEIRO` põe o cofre numa pasta, um arquivo por item, como o `security` de mentira do
macOS; numa casa de teste sem ele, o núcleo recusa nos dois sistemas.

A folha das senhas e a do e-mail (no Windows, os cartões) não prendem a janela (0.3.149): vão para o lado pegas pelo
topo, e com elas abertas o terminal aceita clique, seleção e cópia, para colar no campo o que está na tela; F6 vai e
volta entre os dois. O campo da senha segue mascarado e a senha continua fora do registro do app.

- O gancho do Claude (`conta-da-aba --gancho`) conta, uma vez por conversa e de novo quando o conjunto muda (senha
  nova, trocada, renomeada ou apagada), os nomes guardados e como usá-los, com o caminho do `keep` (fora do PATH das
  abas): `keep ia senha usar --nome <nome> -- <comando>` roda o comando com a senha desse nome na entrada padrão (o
  `sudo -S` lê dali) e em `KEEP_SENHA`, e devolve a saída e o código dele, com a senha trocada por `********`. A saída
  só aparece no fim. Sem `--nome`, vale a única guardada; com várias, erra dizendo os nomes.
- Cada uso pede a aprovação da pessoa numa pergunta da janela do Keep (pedido de 13/12/2026: as regras do Claude só
  aceitam a senha de um gerenciador em que a pessoa aprova cada uso): a aba, o nome da senha e o comando como vai
  rodar, com "Permitir uma vez", "Permitir 15 min nesta aba" e "Negar" (Return não permite; Escape nega). A senha só
  sai do Chaveiro depois do sim. Negado, sem resposta em 120 s, com o app fechado ou com outro programa no lugar dele,
  o comando não roda e o `usar` sai com erro. Quem pergunta é o `keep ia senha aprovar`, que o app sobe ao abrir e que
  sai com ele: atende em `~/.claude/contas/.senha.sock`, acha a aba pelo pid de quem conecta (não pelo que o pedido
  diz) e guarda os 15 min, por aba (o shell dela) e por senha, só na memória; o `usar` confere que quem atende é filho
  do app do Keep de onde ele veio. Cada decisão vai, sem a senha, para `senha-usos.log` no estado do Keep, com a origem
  da resposta (`mac` ou `celular`). Por ora só no Mac: no Windows o `usar` diz que a aprovação ainda não existe lá e
  não roda.
- O celular pareado responde ao mesmo pedido (fase 2, 13/12/2026): o `keep ls --json` que o app do Android acompanha
  pelo SSH traz os pedidos esperando (`senhas`: id, aba, nome da senha, comando), lidos do `aprovar` depois de conferir
  que quem atende é o app; o celular avisa com os três botões e manda a decisão por `keep ia senha decidir <pedido>
  <uma|15min|negar> <assinatura>`. A assinatura é da chave do aparelho (a do Keystore, a mesma que entra no
  `authorized_keys` com `keep-aparelho:`) sobre o pedido inteiro e a decisão (`keep_proto::senha`); o `aprovar` só a
  aceita de um aparelho pareado agora, para um pedido ainda esperando. O id do pedido é aleatório e de uso único: vale a
  primeira resposta, do Mac ou do celular, e a outra janela fecha (a do Mac pelo `fechar`; a notificação do celular
  quando o pedido sai da lista). Repetida, vencida ou de um pedido já respondido, a decisão não vale. Só a decisão viaja:
  a senha continua saindo do Chaveiro do Mac depois do sim.
- Os nomes valem sem diferença de maiúsculas (`--nome github` acha "GitHub"); guardar com um nome que já existe troca a
  senha dele e mantém a grafia guardada. Nome vazio, com mais de 80 letras, aspas duplas, barra invertida ou quebra de
  linha é recusado (a linha do `security -i` leva o nome entre aspas).
- A senha única de antes dos nomes (0.3.114: o item `Keep: senha para a IA` e `{"desde": …}` no índice) aparece como
  "Senha sem nome" e passa a um item com esse nome na primeira vez que se guarda, apaga ou usa uma senha: o item novo é
  gravado e conferido antes do índice mudar, e o velho só sai depois.

```
keep ia senha [listar]                         {"senhas": [{"nome": "GitHub", "desde": "04/12 17:30"}]}
keep ia senha guardar --nome N [--editar V]    a senha pela entrada padrão; com --editar, V passa a N
keep ia senha usar [--nome N] -- CMD…          CMD com a senha N na entrada e em $KEEP_SENHA; a saída mascarada
keep ia senha apagar [--nome N]                (ou `esquecer`)
keep ia senha aprovar                          só o app o sobe: a pergunta de cada `usar`
keep ia senha decidir <pedido> <decisão> <assinatura>  a resposta do celular pareado, assinada pela chave dele
```

### E-mail para a IA

Pedido de 05/12/2026: "Quero que no keep seja possível cadastrar um email para a IA usar para enviar quando precisar,
sem que o usuário precise ficar intervindo". O envelope à direita da chave da Senha (nos mesmos lugares dela, no macOS
e no Windows) abre a folha das contas de envio: as cadastradas, cada uma com a chavinha (ligada ou desligada), "Usar
como padrão", "Testar", "Editar" e "Apagar", e embaixo do nome a regra dela (o remetente, para quem pode escrever, os
limites e o que usou na última hora); os cinco últimos envios do registro; e o formulário de uma conta: o provedor
(Gmail/Google Workspace, Outlook/Microsoft 365, iCloud, Yahoo ou outro servidor; o domínio do endereço escolhe sozinho
e preenche servidor, porta e segurança, com a dica de senha de app de cada um), o nome da conta (o rótulo que a IA usa),
o remetente e o nome de exibição, o servidor SMTP, a porta e a segurança (STARTTLS ou TLS), o usuário (vazio, o próprio
endereço), a senha de aplicativo (um campo que mostra pontos; ao editar, vazia mantém a guardada), "Pode escrever
para" (endereços e domínios), "Permitir qualquer destinatário" (desligado de partida) e os limites (30 por hora, 100
por dia e 10 MB por mensagem, de partida). "Guardar" (o Return) diz o que falta em vez de fechar; o núcleo confere o
resto e, se recusar, a folha volta com o formulário como estava e o motivo. "Testar" manda uma mensagem ao próprio
endereço da conta com a folha aberta, mesmo desligada, e diz o que o servidor respondeu. O app manda a conta inteira, a
senha junto, em JSON pela entrada padrão (`keep ia email guardar`), nunca pela linha de comando; a senha vai a um item
próprio do Chaveiro do macOS ou do Gerenciador de Credenciais do Windows, `Keep: e-mail para a IA (<nome>)` (pelo
`security -i`, fora do `ps`), e o resto, sem segredo, a `~/.claude/keep/emails/contas.json` (0600), que a IA presa
alcança. O cliente SMTP é o `lettre` (só a montagem da mensagem e o transporte síncrono, com o TLS do sistema que o
`ureq` já usava: nada de OpenSSL nem de `tokio`). O módulo é `email.rs`.

Quem autoriza é a pessoa, na folha; quem confere é o núcleo, a cada envio, e o modelo não tem como pular a conferência
pelo comando:

- Destinatários: o próprio endereço da conta e os da lista (o endereço exato, ou o domínio exato, sem subdomínios), ou
  qualquer um com a chavinha da folha. Um só destinatário fora, no Para ou no Cc, recusa a mensagem inteira antes de
  qualquer conexão (`"motivo": "destinatario"`, os de fora em `recusados`), com o texto que diz que quem libera é a
  pessoa, na folha, e que não se pede no chat.
- Limites de cada conta: o que saiu para o servidor na última hora e nas últimas 24 h, enviado ou não (um laço que erra
  o login também para), contado em `limites.json` sob trava; a recusa (`"limite"`) diz a hora da próxima vaga. Tamanho:
  o corpo e os anexos até o limite da conta (de 1 a 50 MB); até 50 destinatários por mensagem.
- Cabeçalhos: CR, LF e qualquer outro controle no assunto, nos nomes e nos endereços são recusados (`"cabecalho"`,
  `"endereco"`); endereços só em ASCII (domínio com acento, em punycode) e que o `lettre` leia como endereço.
- TLS obrigatório: STARTTLS (sem ele oferecido, nem o login é tentado) ou TLS desde o primeiro byte, conferido de novo
  antes do login; o certificado pelo sistema (Security.framework, SChannel), nunca "aceitar qualquer um"; 30 s para
  conectar e para cada resposta. O EHLO diz `[127.0.0.1]`, não o nome do computador.
- Anexos: arquivos comuns que o processo lê (o `keep` roda com o acesso da IA que o chamou, presa quando ela está
  presa), pelo caminho sem links. Recusados os lugares de segredo — o Chaveiro, `~/.ssh`, `~/.gnupg`, os logins das
  nuvens (`.aws`, `.azure`, `gcloud`, `gh`, `.kube`, `.docker`), `~/.claude/contas`, `~/.claude/presas`,
  `~/.claude/keep`, `~/.claude.json`, `~/.codex/auth.json`, `.netrc`, `.npmrc`, `.git-credentials` e afins, o
  Gerenciador de Credenciais e as chaves do Windows —, `.env*`, `credentials*`, `auth.json`, chaves e cofres (`id_rsa`,
  `.p12`, `.kdbx`, …) e qualquer arquivo com uma chave privada dentro (`PRIVATE KEY-----`), com o nome que tiver.
- Registro sem o corpo: cada tentativa vira uma linha de `~/.claude/keep/emails/enviados.jsonl` (0600; passado de
  5 MB, vira `enviados.1.jsonl`): quando, a conta, Para e Cc, o assunto, o tamanho, quantos anexos (sem os nomes), o
  resultado (`enviado`; `recusado`, pelo Keep; `falhou`, no caminho ou no servidor), o motivo, o id da mensagem e quem o
  servidor aceitou e recusou.
- A senha mora só no cofre do sistema e na memória do processo que envia; o texto do servidor e do TLS passa por
  máscara (a senha pura e em base64, como o AUTH a manda) antes de ir à resposta ou ao registro. `--senha` na linha de
  comando é recusado.
- Conta desligada não envia (só o "Testar" da folha) e sai do aviso; apagar tira o item do cofre.
- Mudar as contas é da folha: de dentro de uma aba do Keep (`KEEP_WORKSPACE`) ou de um comando do Claude Code
  (`CLAUDECODE`), o `guardar`, o `ligar`, o `padrao` e o `apagar` recusam (`"motivo": "pessoa"`), e a IA barrada pela
  regra não a afrouxa com um `guardar --editar` (a senha guardada ficaria). Dali valem `contas`, `enviados`, `enviar`,
  `testar` e `desligar`. O app chama o núcleo sem essas duas variáveis, de onde quer que tenha sido aberto.

O gancho do Claude (`conta-da-aba --gancho`) conta, uma vez por conversa e de novo quando o conjunto muda, as contas
ligadas (nome e remetente, a padrão marcada), como enviar e a regra, com o caminho do `keep`:

```
keep ia email [contas]                          as contas (nunca a senha), com a regra, os limites e o uso; os
                                                provedores; os cinco últimos envios
keep ia email enviar [--conta N] --para A[,B] [--cc C] [--assunto S] [--anexo CAMINHO]… [--html]
                                                o corpo pela entrada padrão (texto puro; HTML só com --html)
keep ia email enviados [--n N]                  as últimas tentativas, a mais nova primeiro
keep ia email guardar [--editar V]              a conta em JSON pela entrada padrão, com "senha" (o da folha)
keep ia email apagar|padrao|ligar --conta N     os da folha também: de uma aba ou do Claude Code, recusam
keep ia email desligar --conta N
keep ia email testar --conta N                  uma mensagem ao próprio endereço da conta
```

O `enviar` responde `{"ok": true, "enviado": true, "conta", "id", "tamanho", "aceitos", "recusados", "servidor"}`;
recusado ou falho, `"enviado": false` com `motivo` (`destinatario`, `limite`, `tamanho`, `anexo`, `cabecalho`,
`endereco`, `desligada`, `conta`, `senha`, `tls`, `conexao`, `login`, `servidor`, `uso`) e `detalhe`. Um destinatário
recusado pelo servidor fica em `recusados` e os outros recebem. Sem `--conta`, vale a padrão (ou a única).

O que isto não segura nem provou:

- O núcleo confere o caminho do `keep ia email`; uma IA com shell livre, rodando como a pessoa, alcança o Chaveiro e os
  arquivos do Keep como alcança os da Senha, e pode tirar as variáveis da aba antes de chamar o `guardar`. A regra e os
  limites valem para quem envia pelo Keep, não contra uma IA decidida a contorná-los.
- Sem OAuth (XOAUTH2): o Outlook.com e o Microsoft 365 sem SMTP AUTH liberado pelo administrador não entram; Gmail,
  iCloud e Yahoo, só com senha de app. Sem Cco, Responder-para e endereços com acento (SMTPUTF8). O Codex não recebe o
  aviso do gancho (como a Senha).
- Provado contra o servidor SMTP falso de `tools/email-test/smtp-falso.py` (só em 127.0.0.1, com uma autoridade de teste
  que só a casa de teste conhece, `KEEP_IA_TESTE_EMAIL_CA`): STARTTLS, TLS direto, servidor sem STARTTLS, certificado
  de outro, login recusado, servidor mudo, destinatário recusado. Não provado contra um provedor de verdade.

### Seguir a ordem

"Seguir a ordem de prioridade" no menu manda sempre `claude:ordem`; o núcleo escolhe a primeira conta
do Claude com folga da fila em que uma aba pode rodar (ver "Folga" acima), e a aba leva a marca de que segue a
ordem; com o Claude aberto e nenhuma conta com folga, a aba fica na conta em que está (`quente::conta_da_ordem`).
`sincronizar` (o app chama a cada 30 s): a aba que segue a ordem e está numa conta que não pode trabalhar (no
limite, login recusado, parada na tela de limite, acima do teto, desligada) vai para a primeira do Claude com folga
da fila, descendo por ela — com o Claude aberto num armazém de aba, a quente e mesmo trabalhando (com a conversa
gravada noutra conta, reaberta quando a aba fica livre); sem ele, quando está livre;
com o Claude aberto no login global, nunca (`claude-global`) —; a que está numa conta abaixo dela, e que ainda
trabalha, sobe para ela depois de 2 min sem uso e com o cache da conversa vencido (última fala há 1 h: o cache é de cada
conta, e subir antes relê a conversa inteira sem ele, até US$ 7 numa conversa grande; medido em 28/11/2026). Com a fila
reordenada há menos de 1 h, só os 2 min: foi a pessoa que pediu. Com o kit, a sincronização não faz nada, e a renovação leva as abas
de armazém próprio que seguem a ordem para a conta da `.ativa`. No máximo 3 abas por rodada; uma aba que recusou espera 30 s (5 min se for trabalho em
segundo plano). Uma janela cheia cujo recomeço já passou não conta.

O Claude Pro só recebe aba nova (pedido de 18/12/2026, 0.3.345): nem a sincronização (a aba que sai no limite, a que
sobe na fila) nem o restauro (a conversa que acorda, seguindo a ordem) levam uma conversa em curso para ele
(`contas::para_conversa_em_curso`). A aba que nasceu nele trabalha nele até o limite e então sai, sem voltar; sem outra
conta com folga, espera a janela onde está. A escolha à mão da pessoa vale como sempre.

Sem nenhuma conta com folga (pedido de 05/12/2026, 0.3.135: as abas saíam da conta acima do teto para uma em 100% e
paravam no limite da semana), a aba não se move: a que trabalha continua, a parada no limite espera a janela, e o
`keep continuar` a retoma. Ela aparece só em `pendentes` (`todas-no-limite`): nem o rodapé dos apps nem a aba geral
dizem nada (pedido de 05/12/2026, 0.3.154: o aviso de que a aba ficou era desnecessário). O GPT entra na fila só depois
de todas do Claude, onde quer que esteja nela, e só ligado e com folga; mas a aba não vai sozinha para ele: a troca de
motor abre outra conversa, só com um resumo da anterior (o contexto em arquivo privado), e a volta ao Claude abre outra
ainda, sem retomar a de antes. A pessoa o escolhe no menu da aba, e a pendência leva `detalhe: "só o GPT tem folga"`.

A aba numa conta desligada por inteiro é diferente (pedido de 05/12/2026: "mesmo com a IA3 desligada ela estava
sendo usada"; as abas do Codex postas no GPT desligado ficaram nele por horas, em `todas-no-limite`, sem nada dizer):
ela sai assim que houver uma conta ligada com folga e ela puder trocar, e enquanto fica (sem para onde ir, trabalhando
sem troca a quente, no login global) o rodapé dos dois apps diz no `aviso` "A aba W#N segue na IA·3, desligada no
rodapé: sai sozinha…" (ou "3 abas seguem…", por conta), antes do aviso das trocas sem pedido, e a aba geral recebe a
novidade (`conta`) de cada aba quando ela entra no conjunto. Havendo conta ligada com folga para onde ir, o aviso só
diz a verdade (pedido de 10/12/2026): nada de "assim que houver uma" nem "ligue outra conta", e sim o que segura cada
aba (a recusa da rodada ou a espera de antes, "trabalhando", "com uma pergunta aberta") e para onde o Keep a leva
("A aba W#N (trabalhando) segue na IA·1, desligada no rodapé: o Keep a leva para a IA·2 assim que ela puder trocar.").
O aviso fica enquanto elas estiverem lá, com o bloqueio de cada rodada; o `aviso_ate` dele é o episódio (o conjunto
de abas e contas), e o "x" o dispensa até o conjunto mudar. Cada troca chega à aba geral uma vez: o trabalho em segundo
plano parado e a troca sem pedido vão no mesmo evento.

Nunca sem consentimento (pedido de 25/11/2026):

- **Chaveiro trancado**: com o Chaveiro trancado, ou o `securityd` fora do ar (ele reinicia sob falta de memória e
  volta com o Chaveiro de login trancado), o login de cada conta não se lê e ela parece sem acesso. A sincronização
  não move aba nenhuma (`"estado": "chaveiro-trancado"`, com o motivo em `detalhe`): a aba fica na conta dela, e a
  rodada seguinte olha de novo. O estado vem do `SecKeychainGetStatus` (sem janela, como no #64), do Chaveiro padrão e
  do `login.keychain-db`; o Keep nunca o destranca. E nenhum `security` do Keep roda com o Chaveiro trancado, esteja a
  tela travada ou não (cada chamada abriria um pedido de senha, em série), nem com o `securityd` sem responder (a
  consulta tem 3 s): o `security` esperaria até o prazo e morreria no meio do pedido (`credencial::chaveiro_trancado`).
  `KEEP_IA_TESTE_CHAVEIRO_TRAVA` aponta um Chaveiro descartável de verdade no lugar do da pessoa (os testes).
- **Aviso da troca sem pedido**: a aba que sai de uma conta que ainda trabalha, porque ela passou do teto da semanal
  ou porque a fila foi reordenada nas últimas 24 h (a volta à primeira conta depois de um limite não conta), é
  avisada à pessoa com o motivo e como desfazer: no rodapé dos dois apps, por uma hora (`aviso` na resposta de
  `sincronizar`), e à aba geral do workspace, pelas novidades (`conta`): "1 aba saiu da IA·1 para a IA·3 sem pedido
  seu: a IA·1 passou do teto de 80% da semana que a fila de prioridade dá a ela (a fila de prioridade mudou por
  último: arquivo editado por fora, em 03/11 09:00). Para desfazer: tire ou suba o teto7d da IA·1 em
  ~/.claude/contas/.ordem; as abas voltam sozinhas para ela em até 2 min."
- **O "x" dos avisos amarelos do rodapé** (pedido de 04/12/2026, Keep 0.3.127): o aviso acima e a frase passageira de
  uma recusa ("Não deu para mudar a ordem: …") têm um "x" à direita da primeira linha ("Dispensar aviso"), apagado em
  repouso e nítido com o ponteiro sobre o aviso. A frase passageira sai na hora. O aviso da troca sai e não volta nas
  rodadas seguintes do mesmo episódio: cada troca sem pedido faz um aviso com outro `aviso_ate`, e é por ele que o app
  lembra o dispensado (no Mac, `usageFooterDismissedWarning` nos defaults do app; no Windows,
  `keep.ia.avisoDispensado` no `localStorage`, ao lado das linhas do rodapé), também depois de reabrir. Outra troca
  (outra conta, outro motivo, ou a mesma frase depois de resolvida) mostra o aviso de novo. Dispensar só esconde a
  frase: as abas ficam onde o núcleo as pôs, e o núcleo não é chamado. Guarda-se o instante, nunca a frase. As linhas
  de cada conta ("sem login próprio", "acesso vencido", "medido há…") não são avisos amarelos: ficam em cinza na conta,
  sem "x".

Quem parou no limite (o que bloqueia uma conta por 5 min, ou até a janela recusada recomeçar, ou até uma medição
mais nova; e, quando o serviço ou a frase do limite diz o recomeço, a deixa esgotada até ele):

- O transcrito manda, quando ele existe: a última fala da conversa principal (depois da abertura do processo) é a
  de erro, `"error": "rate_limit"`, com o que o serviço disse em `quotaLimits` (`status: "rejected"`, a janela da
  conta recusada, `five_hour` ou `seven_day`, e `resetsAt`, quando ela recomeça; Claude Code 2.1.318) ou, nas
  versões que não gravam isso, com a frase de sessão, semana ou uso. A frase da tela muda de uma versão para
  outra; o limite de um modelo só (`seven_day_opus`, o do Fable) não tira a conta da fila e fica de fora, como
  antes. A conversa que andou depois da parada (o "continue", a resposta da conta nova) não está parada: a frase
  antiga, ainda à vista, não conta. A parada num limite que o transcrito não diz se é da conta (a frase genérica
  "You've hit your limit" das versões antigas, que só o diálogo do limite confirma; um formato novo) fica com a
  tela, como antes. E o diálogo do limite ou a espera dele no rodapé ("continuing automatically"), que só ficam à
  vista enquanto o Claude espera, valem mesmo com o fim do transcrito sem a parada.
- A culpa: a parada cuja janela já recomeçou acabou, e não é de nenhuma. A de quando a conta da aba já valia no
  Claude (`quente::conta_vale_em`: um cache de login, 32 s, depois da última gravação do armazém com o Claude
  aberto; desde a abertura, se a gravação veio antes) é dela. Logo depois da troca a quente, o pedido pode ter
  saído pela conta de antes: decide o recomeço dito, se casa com o medido no `uso` de uma conta só (a mesma regra
  da `provada`); sem casar, nenhuma leva a culpa e a medição seguinte diz. A aba que parou na conta de antes da
  troca já saiu dela: fica onde está, e o `keep continuar` a retoma.
- Uma parada culpa uma vez só (lembrada por 12 h, em `ia-prioridade.json`): a mesma, ainda no fim do transcrito ou à
  vista, não culpa a conta nova depois de uma troca, nem bloqueia de novo a mesma conta quando o bloqueio vence; daí
  em diante, quem diz é a medição, a não ser que o serviço tenha dito a janela recusada e o recomeço
  (`quotaLimits`): aí a conta fica esgotada até esse recomeço (pedido de 10/12/2026: leitura e mensagem divergentes,
  a medição dava folga e as abas voltavam a ela). A recusa fica no `uso.json` da conta (`recusa`: a janela, `5h` ou
  `7d`, e o recomeço), a medição não a desfaz, e toda leitura dela até lá sai com a janela em 100%, o recomeço dito
  e `limitReached`: no rodapé ("no limite") e em `keep ia uso`, como na fila. Sem o que o serviço disse (o Claude
  que não grava `quotaLimits`, ou a parada só na tela), vale o que a frase do limite diz (pedido de 10/12/2026: a
  conta ficava bloqueada só 5 min): `tela::recomeco_dito` lê "resets 5pm", "resets 5:30pm", "resets Dec 14 at 7am
  (America/Sao_Paulo)" e "resets in 2 hours", contados de quando a frase foi dita (a do transcrito pelo carimbo da
  fala; a da tela, da última vez que a tela da aba mudou, e uma vez só: a frase julgada não culpa de novo quando a
  tela muda em volta dela): a hora sem data é a próxima depois disso (na tela, a que passou há menos de uma hora é a
  de hoje: a frase ficou à vista depois do recomeço, que já veio; e a que passou há mais, sem o nome da janela, não
  vale; a janela de 5 h que daria mais de 5 h é de uma frase velha, e não vale), e "Jan 3" dito em dezembro é do ano
  seguinte. A janela é a que a frase nomeia ("session limit" = 5 h; "weekly" = 7 dias); sem nome, a que recomeça em
  até 5 h é a de 5 h. A hora vale no fuso do computador, que é o que o Claude Code mostra; o fuso entre parênteses
  não é lido.
- Sem o transcrito, quem diz é a tela, como antes, com a mesma regra. A tela conta as 12 últimas linhas até o fim
  da conversa: numa conversa curta numa aba alta, o aviso fica no alto, acima de linhas em branco.

## Lixeira de worktrees

Ao fechar uma aba, as worktrees git que a conversa dela criou vão para a Lixeira (Lixeira do Windows),
com os commits guardados em `refs/keep-lixeira/<id>` e a pasta inteira como o git a guardaria
(alterações rastreadas, apagados e arquivos novos não ignorados, num índice à parte, sem mexer na pasta
nem no índice dela) em `refs/keep-lixeira/<id>-sujo`. A Lixeira guarda a pasta por 3 dias; depois o
próprio Keep a apaga de vez (`keep worktrees purgar`, logo depois da varredura), e o que vale são os
`refs/keep-lixeira`. A purga só apaga o que o Keep mandou e ainda é ele: o destino exato no
`lixeira.log`, o número da pasta no volume (`ino`; no Windows, o índice do NTFS) e o nascimento dela,
gravados na hora da ida, e o `.git` de worktree (`gitdir:`). Item que voltou ("Colocar de volta"), item
da pessoa com o mesmo nome, pasta mexida, linha de antes desta versão ou fora da Lixeira: fica. Cada
purga é uma linha no `lixeira.log` (`"evento": "purga"`); nenhuma configuração do Finder é tocada.
Dono de uma worktree = a única sessão (Claude
ou Codex) que tinha, no nascimento dela, uma chamada executora em andamento que cita o nome dela.
Nunca: a principal, travada, em uso por outra aba viva, dono duvidoso. O app pergunta antes, lista no
diálogo e move (macOS: `FileManager.trashItem`, que grava o "Colocar de volta").

Fechar uma aba é reversível por 1 minuto (0.3.119; `ClientMsg::CloseLater` no keepd, ⇧⌘T no Mac, Ctrl+Shift+Alt+T no
Windows): a lista do diálogo é feita na hora da pergunta, com a conversa ainda rodando, mas a ida à Lixeira espera o
prazo acabar e o keepd encerrar a aba (o app guarda a lista com o fechamento e move 1 s depois do prazo). A aba
reaberta antes disso fica com as worktrees, e a lista dela é descartada. Ao sair do app do Mac, o fechamento ainda
seguro que tem worktrees para a Lixeira é encerrado na hora e as move (a saída espera, como as outras idas); no
Windows, a lista fica com a janela que fechou a aba, e se ela fechar antes do prazo é a varredura das órfãs (abaixo)
que leva a worktree. O `indexar` não toma a conversa de uma aba segura por encerrada: o shell dela segue vivo.

A aba que acaba sem o diálogo — o shell sai (`exit`, Ctrl-D), o workspace acaba por outro caminho, o
computador reinicia e ela não volta — também leva as worktrees dela: o `indexar` anota as conversas
cujas abas fecharam (`encerradas`, por 30 dias), e logo depois dele o app pergunta `keep worktrees
orfas` e move o que vier em `lixeira` pelos mesmos três passos (preparar, mover, concluir), sem
diálogo. Órfã = dona decidida (não provisória) que rodou numa aba do Keep e não tem mais aba (nem ela,
nem a conversa em que ela seguiu, `continuedInSessionId`), não roda em lugar nenhum (sessão do Claude
viva, thread aberta num Codex, o id na linha de comando de qualquer processo — o cartão de retomada) e
não é devida pela restauração das abas (`keep restauro`: enquanto ela não acaba neste keepd, toda
conversa dos retratos; depois, a de cada aba recriada que segue aberta). Na dúvida, fica: conversa que
nunca passou por uma aba (Terminal, editor, `claude -p` agendado), transcrito mexido há menos de 20 min,
keepd sem `List3` ou de pé há menos de 20 min, worktree principal, travada, com submódulos, já na
Lixeira, com processo dentro ou com outra conversa viva trabalhando nela. Só vai depois de órfã por 20
min seguidos (a carência recomeça se a conversa voltar). Registro cuja pasta já sumiu sai sozinho
(`esquecer`: só aquele registro, com a HEAD guardada; nunca `git worktree prune`; pasta em disco que
pode estar desmontado fica). Depois de renomear a pasta dos projetos (mesmo só na caixa), o `indexar`
refaz as chaves das decisões pelo caminho canônico, e nenhuma decisão se perde.

A conversa do Codex numa aba é a do travamento da thread que a tela segura ou a do `resume <id>` da linha de
comando. Desde o 0.159 a tela é só cliente do daemon do Codex (salvo a confinada, com `--no-daemon`), e quem segura
o travamento é ele: aí vale a única conversa de cima que o daemon tem carregada (`thread/loaded/list`,
`thread/read`) na pasta da tela, se ela é a única tela do Codex nessa pasta; na dúvida, nenhuma. Sem isso, a
conversa do Codex nunca entrava no histórico das abas, nunca era vista fechar, e as worktrees dela ficavam para
sempre ("a conversa dona não foi vista fechar numa aba do Keep"). Conversa carregada no daemon (aberta numa tela, ou
num turno que seguiu depois do `/quit`) conta como viva na varredura, e o subagente carregado segura a de cima.

## Botões do Jev, do Ponytail, do PR-Agent e das skills

No Mac e no Windows, **Skills** começa recolhida abaixo do **Consumo de IA**. Ao expandir, aparece uma
grade com duas colunas iguais alinhadas à esquerda, na ordem Ponytail, PR Agent, Impeccable,
Segurança e Engenharia. Só aparecem as instaladas, da esquerda para a direita, sem truncar os nomes.
O cabeçalho funciona pelo teclado, anuncia se a seção está expandida ou recolhida e o app lembra a escolha
ao reabrir. O Jev fica em **Consumo de IA**, fora de **Skills**.

Os dois grupos usam `keep ia automacao [jev|ponytail|pr-agent|impeccable|seguranca|engenharia|fechar-abas
ligar|desligar]`. O JSON de `keep ia automacao --json` continua trazendo `jev`.

- Fechar abas (`fechar-abas`, desde 10/12/2026): o Keep fecha sozinho a aba que terminou sem pendência, quando o Jev
  confirma pelo relatório final (`docs/restauro.md`, "A aba geral de cada workspace"). Vem ligado e, por ser do
  próprio Keep, não tem chave na tela desde 13/12/2026 (nem no Mac, nem no Windows, nem no celular): só o comando, que
  grava `ligado` em `<estado>/fechar-abas.json` sem tocar nas exceções da pessoa (`workspaces_fora` e `abas_fora`); um arquivo que
  não se lê não é regravado.

- Jev: os ganchos da skill `jev` nada fazem enquanto existir `~/.claude/jev/desligado` (o mesmo arquivo de
  `jev auto desligar`). Desligar grava o arquivo; ligar o apaga. Instalado = existe `~/.claude/jev` ou
  `~/.claude/skills/jev/ganchos.py`.
- Ponytail: o plugin `ponytail@ponytail` (github.com/DietrichGebert/ponytail) no Claude
  (`enabledPlugins` do `~/.claude/settings.json`, mudado pelo próprio `claude plugin enable|disable`) e no
  Codex (a linha `enabled` de `[plugins."ponytail@ponytail"]` no `~/.codex/config.toml`; a seção sem ela
  vale ligada). O botão muda as duas IAs juntas; mostra ligado o que o Claude tem (ou, sem ele, o Codex).
  Com o modo padrão `off` do plugin, ele não liga sozinho: entra quando o Jev decide (a cada mensagem, as
  regras vão como contexto do pedido) ou quando a própria IA chama a skill. Desligado, nenhum dos dois o usa.
- PR-Agent: a skill `pr-agent` (`crates/keep-ia/skills/pr-agent`, dentro do `keep`), que o botão grava em
  `~/.claude/skills/pr-agent` e em `~/.codex/skills/pr-agent` (as contas extras do GPT ligam a pasta `skills`
  do `~/.codex`) e apaga ao desligar. Ela revisa um PR ou o ramo atual pelo PR-Agent
  (github.com/the-pr-agent/pr-agent, com o provider `claude-code/` do fork privado
  github.com/ttwwnn/pr-agent-claude), que chama o modelo por `claude -p --safe-mode`, na assinatura de quem roda:
  sem chave de API, sem token do GitHub e sem publicar nada no PR. O `pr-agent.sh` da skill monta o diff (o
  ramo contra a base, com o que não foi commitado, ou o do PR pelo `gh`), roda `claude-opus-5-5` com esforço
  `medium`, até 100 mil tokens de entrada e respostas em português, e imprime o Markdown e a cobertura (os
  arquivos fora do orçamento). A IA avalia cada apontamento pelo mérito. A revisão não roda em todo merge
  (06/12/2026, pedido: "coloque o jev pra escolher nos demais, mas so é pro jev usar quando for realmente importante,
  preciso de agilidade"): a cada mensagem, na mesma consulta do perfil, o gancho da skill `jev` pergunta ao Jev se o
  pedido é importante (dinheiro, segurança, contas, e-mail, migrations, dados de pacientes, mudança grande ou de alto
  risco); só com 0,7 ou mais vai, como contexto daquele pedido, "PR-AGENT: o Jev julgou este pedido importante", e
  depois de um "sim" na conversa um "não" é avisado uma vez. A descrição da skill a reserva para essa linha ou para o
  pedido do usuário. Nunca no Brokerfy, que tem o PR-Agent próprio no servidor: no workspace `Brokerfy` (o
  `KEEP_WORKSPACE`) ou numa pasta `777leads` ou `Brokerfy` o Jev nem é perguntado, e o `pr-agent.sh` sai com 0 e
  "Revisão dispensada", também por um PR desses repositórios. A chavinha continua global. Instalado = há o `pr-agent` (`KEEP_IA_PR_AGENT_BIN`, o PATH ou `~/.local/bin`, onde o põe
  `uv tool install --python 3.12 'pr-agent @ git+https://github.com/ttwwnn/pr-agent-claude@main'`; instalado
  em outro lugar do PATH, o botão aparece na leitura seguinte, porque o olhar de 2 s vigia só essa pasta) ou a
  skill está numa IA. Ligado = a skill do Keep em alguma IA. A skill é do Keep pela marca
  `keep ia automacao pr-agent` no `SKILL.md`: uma `pr-agent` da pessoa não é tocada, e ligar com ela numa IA é
  recusado sem gravar em nenhuma. A cópia que outra versão do Keep gravou é regravada na leitura do estado, só
  quando difere.
- Impeccable: o plugin `impeccable@impeccable` (github.com/pbakaus/impeccable, Apache-2.0; instalado por
  `/plugin marketplace add pbakaus/impeccable` e `claude plugin install impeccable@impeccable`), ligado e desligado
  como o Ponytail, nas IAs que o têm. Ele sucede o `frontend-design` da Anthropic: 24 comandos de design
  (`critique`, `audit`, `polish`, `harden`…) e um gancho que confere cada arquivo de tela editado por 62 regras, sem
  IA. Blade entra por `detector.extensions` na configuração do projeto. O Hallmark (github.com/nutlope/hallmark) ficou
  de fora: é para página nova (temas e fotos), proíbe-se em tela existente e disputaria o pedido com o Impeccable.
- Segurança: a skill `security-audit` (github.com/cloudflare/security-audit-skill, MIT, commit c1c8a8c, sem os testes
  dos validadores), em `crates/keep-ia/skills/security-audit`. Por padrão só orienta; a auditoria completa (6 fases,
  agentes que caçam e outros que tentam derrubar cada achado, `findings.json` validado pelo Node) só roda quando a
  pessoa pede, e executa código do projeto só num sandbox do sistema.
- Engenharia: as skills `diagnosing-bugs` e `tdd` (github.com/mattpocock/skills, MIT, commit fe3b143), em
  `crates/keep-ia/skills/`. O `tdd` foi adaptado: a IA escolhe as costuras e as escreve antes dos testes, sem pedir
  confirmação, e as referências às skills que não vieram saíram. O resto do repositório ficou de fora: depende de
  fluxo de issues e de entrevistas (`grill-me`, `to-spec`, `triage`) ou repete o que já há (`/code-review`, PR-Agent).
  A Engenharia também inclui `verification-before-completion`, adaptada do Superpowers (MIT). Ela pede evidência
  no estado final antes de declarar sucesso e indica o que não foi verificado. Em instalações novas, a Engenharia
  continua desligada. Onde já está ligada, o núcleo acrescenta a skill ao ler o estado, sem instalar o Superpowers
  nem acionar o Jev. [Avaliação das candidatas](avaliacao-skills-06-12.md)
  Desde a 0.3.186, a Engenharia traz também `teste-web-local`, adaptada do `webapp-testing` da Anthropic
  (Apache-2.0, sem o script do servidor): o que é do servidor se prova sem navegador (`Livewire::test()` e os
  auxiliares do Filament), e o resto num navegador sem janela, com perfil isolado, dados fictícios, porta livre
  conferida (outra worktree pode ocupá-la) e só os processos abertos encerrados; no Tauri, diz que camada provou.
  As demais candidatas da segunda rodada ficaram de fora. [Segunda rodada](avaliacao-skills-segunda-rodada.md)
- Keep: a skill nativa `keep` (`crates/keep-ia/skills/keep`) ensina a IA a dirigir as abas do Keep.
  Não tem chavinha. Quando os apps leem `keep ia automacao`, o núcleo instala ou atualiza a skill no Claude
  e no Codex já configurados. A marca antiga `skill-keep-desligada` é ignorada, portanto a skill volta
  mesmo se estava desligada antes da atualização. `keep ia automacao keep ligar|desligar` permanece aceito
  por compatibilidade, apenas retorna o estado e não liga nem desliga. O campo `keep` no JSON informa
  a instalação em cada IA. Uma skill `keep` da pessoa não é sobrescrita.
- Segurança e Engenharia são pacotes como o do PR-Agent (`Pacote` em `automacao.rs`): sem programa a instalar,
  aparecem onde houver o Claude Code ou o Codex. Cada `SKILL.md` leva a marca `keep ia automacao <botão>`; uma skill
  da pessoa com o mesmo nome barra o ligar do pacote inteiro e fica. Ligado = alguma skill do pacote numa IA; na
  leitura do estado, a que falta no pacote ligado é gravada, e a de outra versão é regravada.
- O que não está instalado vem com `"instalado": false` e não ganha botão. Os apps vigiam esses arquivos no
  olhar de 2 s (o "desligado" do Jev, o `settings.json`, o `config.toml`, o `SKILL.md` de cada skill do Keep em
  cada IA e o `~/.local/bin/pr-agent`): um botão mudado no terminal aparece em segundos. Recusa (o `claude` que não mudou o
  arquivo, por exemplo) aparece no rodapé, e o botão volta ao que a IA tem.
- Resposta: `{"jev": {"instalado", "ligado"}, "ponytail": {"instalado", "ligado", "claude": bool|null,
  "codex": bool|null}, "pr-agent" | "impeccable" | "seguranca" | "engenharia" | "keep": {o mesmo}}`
  (`null` = a IA nunca rodou aqui, e `keep` é informativo).
- Teste: `cargo test -p keep-ia automacao` (casa falsa, `claude` e `pr-agent` falsos por `KEEP_IA_CLAUDE_BIN` e
  `KEEP_IA_PR_AGENT_BIN`; o `pr-agent.sh` rodado com git de verdade e `gh` falso) e
  `tools/automation-switch-test.sh` (o app, pela acessibilidade).

## Modelos do Claude que a máquina deixa usar (`keep ia modelos`)

Sem chavinha própria desde 02/12/2026: saem das chavinhas das contas (a do Fable de cada conta e a geral, que vale
para o resto). `keep ia modelos` só diz o estado (`crates/keep-ia/src/modelos.rs`).

- A verdade é a lista `availableModels` do `settings.json` do Claude Code (o mesmo da statusLine). Ele a lê também
  do arquivo da pessoa, a quente: o seletor do `/model` mostra só os ligados, e um `--model` ou um `model` do arquivo
  fora dela caem no padrão (provado no Claude Code 2.1.334). Sem a lista, todos ligados.
- `modelos::ajustar` grava nela o Fable quando alguma conta do Claude o tem ligado, e Opus, Sonnet e Haiku quando
  alguma tem a geral ligada; com tudo ligado, ou nada (o Keep não barra o que não roda em conta nenhuma), a lista sai.
  Os nomes da pessoa que não são de família alguma ficam. Roda a cada chavinha de conta mudada (`keep ia ordem
  ligar|desligar`) e a cada `keep ia sincronizar` (uma conta que entra ou sai). O resto do arquivo fica byte a byte,
  e a gravação é só por cima do texto lido, como no `ajustar-claude`. Uma lista que não é de nomes não é tocada. Sem
  conta do Claude no Keep, a lista é da pessoa.
- Da 0.3.100 (as quatro chavinhas globais) para cá: na primeira vez, sem `<estado>/contas-sem-fable.json`, o Fable
  fora da lista vira o Fable desligado em todas as contas do Claude.
- `keep ia modelos --aba` dá o estado para a conversa da aba em que roda: a lista com as chavinhas da conta dela (a
  do armazém da aba, `CLAUDE_SECURESTORAGE_CONFIG_DIR`, ou a do login global). A lista vale para a máquina inteira, e
  com uma conta só com o Fable ligado e outra com a geral ligada ela tem os quatro: em 02/12/2026 o Jev pôs o Opus
  numa aba cuja conta só tinha o Fable. O Jev e o gancho `sem-fable` do kit escolhem por ele; um keep sem o `--aba`
  devolve o da máquina.
- O que a lista não alcança: o "Default (recommended)" do seletor segue o padrão do Claude Code (o Opus), ligado ou
  não; só a política gerenciada da empresa o restringe. Por isso o Claude que abre conversa sobe com `--model` de um
  ligado quando o de partida (`--model`, `ANTHROPIC_MODEL`, o `model` do arquivo ou o Opus) está desligado: no Mac
  pelo `keep ia rodar`, no Windows pelo `keep ia confinar` do `ai.ps1`. O substituto é o mais perto ligado: Opus →
  Fable, Sonnet, Haiku; Sonnet → Opus, Fable, Haiku; Fable → Opus, Sonnet, Haiku; Haiku → Sonnet, Opus, Fable; o da
  família do `model` da pessoa vai com o nome dela (`opus[1m]`).
- A barra do Claude no Keep oferece só os ligados. A conversa aberta num modelo que sai da lista segue nele até a
  próxima troca (a do Jev, a cada mensagem, ou a da pessoa).
- O Jev (fora do Keep) lê a mesma lista no `settings.json` e escolhe só entre os ligados.
- `keep ia modelos --gemini`: os modelos que o Gemini oferece à conta (`agy models`), com os esforços de cada um
  (`{"modelos": [{"id", "nome", "esforcos"}]}`). É o que a barra sob a aba dele, no Mac, oferece; a troca é o
  `/model <id>-<esforço>` do próprio programa, só naquela conversa (o padrão que ele grava é devolvido).
- Resposta: `{"modelos": [{"familia", "nome", "ligado"}]}`, na ordem de antes (Fable, Opus, Sonnet, Haiku); `null` sem
  a pasta do Claude Code. O `keep ia automacao` traz o mesmo `modelos`, e os apps o releem quando o `settings.json`
  muda.
- Teste: `cargo test -p keep-ia modelos ajustar_claude uso` e `tools/usage-footer-test.sh` (a chavinha do Fable ao
  lado da barra, pela acessibilidade, com o núcleo de verdade numa casa falsa).

## Abas para quem automatiza a IA de fora (`keep ia aba`)

O Jev (que escolhe modelo e esforço a cada mensagem e os digita na aba) e qualquer outra automação leem e digitam nas
abas pelo próprio Keep, sem falar o protocolo do daemon nem calcular onde fica o socket:

- `lista`: as abas com os campos do protocolo (`TabInfo`: `ws`, `id`, `title`, `cols`, `rows`, `clients`, `finished`,
  `busy`, `splitOf`, `splitDir`, `cwd`, `lastActive`, `command`, `shellPid`, `pid`), o socket, se o daemon disse os
  processos (`exato`) e quem é ele (`daemon`: `pid`, `inicioMs`);
- `tela --ws --aba [--cores]`: a tela em texto (com `--cores`, com o SGR: a sugestão esmaecida do Claude e do Codex só
  se distingue do digitado por ele);
- `digitar --ws --aba`: os bytes da entrada chegam ao programa da aba como digitados (`\r` é Enter). Entra com o
  tamanho que a aba já tem e recusa a aba que acabou;
- `nova --ws [--pasta] [--colunas --linhas]`: uma aba nova com o shell do daemon (80×24 sem tamanho);
- `socket`: o socket que vale no ambiente de quem chama (`KEEP_SOCKET`, senão `XDG_RUNTIME_DIR` ou `TMPDIR` +
  `keep-$USER.sock`): quem lida com uma IA de outro processo roda com o ambiente dela.

Nunca sobe daemon: sem o Keep no ar, `sem-keepd`. Aba que não existe ou acabou: `sem-aba`. Teste:
`cargo test -p keep-ia aba::testes` (daemon do próprio teste).

## Assistente do celular (`keep ia assistente`)

O botão do assistente do celular ou do fone Bluetooth (docs/android.md, "Assistente do celular") chega aqui:

- `keep ia assistente`, com o pedido pela entrada padrão (até 64 KiB), roda o comando de `~/.config/keep/assistente` com
  o pedido na entrada dele e repassa o que ele escreve: uma resposta por linha, `{"texto": "...", "voz": true|false}`,
  na hora em que chega. Com `"audio": "<base64>"` (desde a 0.3.349), a resposta já vem falada: o celular toca esse
  áudio (ogg/opus, mp3, m4a, wav: o que o Android toca) no lugar da voz dele; até 16 MiB por linha. Sem áudio, `voz`
  verdadeiro é falado pela voz do celular, e `voz` falso (ou ausente) não toca. Linha que não é um objeto com `texto`
  fica de fora, e um `audio` que não é base64 também; o erro padrão do comando passa como está.
- A configuração é um arquivo de texto: a primeira linha que não está vazia nem começa com `#` é o comando, rodado pelo
  `/bin/sh -c` (no Windows, `cmd /C`), num grupo de processos próprio, com `~/.local/bin`, `/opt/homebrew/bin` e
  `/usr/local/bin` à frente do PATH (o do SSH é o mínimo do sistema). Exemplo:

  ```
  # o assistente do botão do fone
  meu-assistente --responder
  ```

- O comando tem 5 minutos: depois, o grupo dele recebe SIGTERM e, 2 s depois, SIGKILL. Acabado o comando, espera-se
  2 s pelo resto do que um filho dele ainda escreve.
- Saída 0: o comando acabou bem. 1: ele falhou (o código vai no erro padrão). 2: uso errado ou pedido vazio. 3: sem
  configuração (o celular tenta o computador pareado seguinte). 4: passou do prazo.

## Linha de comando (JSON, sempre `"versao": 1`; saída 0 = ok, 1 = recusado, 2 = uso errado)

```
keep ia contas --json
keep ia contas excluir <chave> [--seco] [--ultima] --json
keep ia uso [--agora] [--conta=<chave>] --json
keep ia ordem [mover <chave> cima|baixo [--por=setas|menu] | ligar|desligar <chave> [--fable] | tempo-1pct <minutos|padrao> [claude:<conta>]] --json
keep ia abas --json
keep ia trocar --ws=<W> --aba=<N> --para=<chave> [--interromper] [--por=menu|cabecalho] --json
keep ia preparar --ws=<W> --shell=<pid> [--escolha=claude:ordem|claude:<apelido>] [--conversa=<id>] --json
keep ia rodar -- <programa> [argumentos…]      (não é JSON: vira o programa)
keep ia aba lista | socket
keep ia aba tela --ws=<W> --aba=<N> [--cores]
keep ia aba digitar --ws=<W> --aba=<N>          (os bytes na entrada)
keep ia aba nova --ws=<W> [--pasta=<P>] [--colunas=<c> --linhas=<l>]
keep ia entrar claude|gpt|openrouter|gemini --ws=<W> [--aba=<N>] --json
keep ia login claude|gpt [--apelido=<A>] [--depois=<W>:<N>:<chave>]     (interativo, roda na aba)
keep ia sincronizar --json
keep ia renovar [--agora] --json
keep ia automacao [jev|ponytail|pr-agent ligar|desligar] --json
keep ia modelos [--aba | --gemini] --json
keep ia ajustar-claude [--keep=<caminho>]      (Mac; o caminho padrão é o deste keep)
keep ia pode-confiar --pasta=<P> --json
keep ia senha [listar | guardar --nome N [--editar V] | usar [--nome N] -- CMD… | apagar [--nome N]]
keep ia email [contas | enviados | guardar [--editar V] | apagar|padrao|ligar|desligar|testar --conta N]
keep ia email enviar [--conta N] --para A[,B] [--cc C] [--assunto S] [--anexo CAMINHO]… [--html]   (corpo na entrada)
keep worktrees listar [--prazo SEG] <workspace>:<root>[,<painel>…]…
keep worktrees preparar <caminho>
keep worktrees concluir <caminho> <destino>
keep worktrees indexar [--json]
keep worktrees orfas [--json] [--so-ler]
keep worktrees esquecer <caminho> [--nasceu NS]
keep worktrees purgar [--json]
```

### Respostas

Toda resposta é um objeto JSON numa linha, com `"versao": 1` e `"ok"`. Recusa: `"ok": false`,
`"motivo"` e `"detalhe"` (português, para mostrar a quem usa). Datas em segundos unix (número).

- `contas` → `{"contas": [Conta], "ordem": [chave], "gerenteExterno": bool}`. Conta (nomes do
  `AIAccountSummary` do app do macOS): `engine` (`claude`|`codex`), `key` (identidade), `alias`,
  `aliases`, `email`, `plan`, `isActive`, `isPreferred`, `warning`, `orderKey`, `hasToken`, `roda`
  (há um armazém em que uma aba pode rodar nela), `armazens`.
- `uso` → `{"linhas": [Linha], "ordem": [chave], "gerenteExterno": bool, "medidoEm": s}`. Linha
  (`AccountUsage`): `account` (Conta), `reading` (`{"windows": [{"label", "title", "percent",
  "resetsAt"}], "limitReached"}` ou `null`), `measuredAt`, `problem`, `disponivel` (a conta pode
  receber trabalho agora, pela mesma regra das abas), `reservada` (a 7d passou do teto da fila) e
  `desligada` (desligada por inteiro no rodapé, `uso::Linha::usavel`: o menu da aba não a oferece).
  Programas que rodam o Claude fora das abas seguem a `ordem` pulando as linhas com
  `disponivel: false`. `--cache` responde sem rede; `--agora` é o "Medir agora"; `--conta=<chave>`
  mede só essa.
- `ordem [mover …]` → `{"ordem": [chave]}`.
- `ordem ligar|desligar <chave>` → `{"desligadas": [chave]}`; com `--fable`, `{"semFable": [chave]}`.
- `abas` → `{"keepd": {"pid", "inicioMs"}, "ia": [{"workspace", "aba", "agente"
  (`claude`|`codex`), "conta" (a escolha: `claude:ordem` ou a chave da conta), "atual" (a chave da
  conta em que ela roda agora, ou `null`), "vinculo" (`exato`), "pid", "conversa" (id ou `null`),
  "provada" (só no Claude, e só quando se prova: a conta em que ele respondeu por último, pelos
  recomeços dos `rate_limits` da statusLine casados com os medidos no `uso`)}]}`. Logo depois de
  uma troca a quente, `provada` ainda é a conta antiga: o Claude relê o armazém a cada 30 s e só
  usa o token novo na resposta seguinte; a lateral do app (no Mac e no Windows) diz "(IA·1→2)" até lá.
  `keepd.inicioMs` é o `started_ms` do `List3`: o app ignora a resposta de outro daemon.
- `conta-da-aba [--gancho]` (texto, não JSON): a conta do Claude desta aba ("IA·2 (e-mail)"), lida do
  armazém da aba (`CLAUDE_SECURESTORAGE_CONFIG_DIR`), não do `~/.claude.json` — esse é o login global e
  não acompanha a troca a quente. Com `--gancho` é o `UserPromptSubmit` do Claude Code
  (`~/.claude/settings.json`): devolve o aviso como `additionalContext` quando a conta da aba não é a
  global, ou quando mudou desde o último aviso na conversa (`<estado>/avisos-de-conta/<sessão>`). Num aviso
  automático (tarefa em segundo plano, mensagem de outra sessão), só quando mudou. Em toda aba do Keep
  (`KEEP_WORKSPACE`), de qualquer workspace, leva também as regras curtas de economia de testes e revisões
  (`economia.rs`, pedido de 14/12/2026) e de respostas (pedido de 15/12/2026: mensagem que é só pergunta recebe só a
  resposta; tarefa executada, uma mensagem no fim com o resultado e as pendências; fora do `claude -p`, cuja saída é de
  outro programa): uma vez por conversa e de novo quando o transcript ganha um `compact_boundary` ou o texto muda de uma
  versão do Keep para outra (`<estado>/avisos-de-economia/<sessão>` guarda até onde o transcript foi lido e o resumo do
  texto entregue). A de economia tem tetos desde 16/12/2026 (teste lento, como o emulador: uma volta por PR, e a segunda
  só por defeito do que se entrega) e volta num lembrete de uma linha em cada pedido e aviso de tarefa.
- `trocar` → `{"feito": texto}` (a quente: "passou para a IA-2 sem sair do Claude"). Recusas:
  `ocupada` (o app pergunta "Interromper e trocar agora" e repete com `--interromper`),
  `precisa-login` (com `ws_login` e `aba_login`: a aba do login, aberta pelo Keep; a troca acontece
  sozinha quando ele termina), `claude-global`, `pasta-compartilhada`, `armazem-desconhecido`,
  `em-uso`, `segundo-plano`, `outro-programa`, `tela-inesperada`, `sem-conta`,
  `contexto-indisponivel`, `inicio-falhou`, `desligada` (a conta pedida, ou a que a sincronização decidiu, está
  desligada por inteiro no rodapé: nada é tocado na aba), `erro`.
- `preparar` → `{"chave", "pasta", "conta", "escolha"}`. Recusas: `uso`, `sem-conta`,
  `precisa-login`, `ocupada`, `erro` — quem chama sobe o Claude como antes, sem a variável —, e `desligada` (a
  `--escolha=` numa conta desligada por inteiro): aí quem chama não sobe o Claude (o `keep ia rodar` sai com 1, e o
  `ai.ps1` não o roda), nem no login global no lugar dela.
- `entrar` → `{"ws", "aba"}`: a aba nova, rodando `keep ia login …`; com `gemini`, o Antigravity CLI (`agy`), na pasta
  da aba `--aba`. É recusado num workspace com a IA presa a uma pasta, e com a conta desligada no rodapé. A conta dele
  (`gemini:principal`, do `agy login --status`) está em `linhas` e em `ordem` como as outras: lugar, chavinha, exclusão
  (`agy logout`) e consumo (`agy usage --json`, só os modelos do Google). Mas nenhuma conversa vai a ele sozinha, e
  `trocar` e `keep nova --para=` o recusam (`outro-programa`): ele só abre por escolha da pessoa, na aba dele.
- `sincronizar` → `{"estado": "feito"|"gerente-externo"|"em-andamento"|"sem-keepd"|"chaveiro-trancado", "alvo":
  chave|null, "alteradas": [{"ws", "aba", "feito"}], "pendentes": [{"ws", "aba", "motivo", "detalhe"?}], "aviso":
  texto|null, "aviso_ate": número|null}`. `aviso`: as abas que seguem numa conta desligada no rodapé (enquanto
  estiverem nela) e as que trocaram de conta sem pedido na última hora, com o motivo e como desfazer (o rodapé o mostra
  enquanto vier, salvo se dispensado no "x"). `aviso_ate`: quando ele deixa de valer (segundos desde 1970; no das
  abas numa conta desligada, só o episódio); muda a cada troca sem pedido nova e a cada mudança do conjunto das abas
  numa conta desligada, e marca o episódio que o "x" dispensou.
- `renovar` → `{"estado": "feito"|"em-andamento", "renovados": [{"conta", "armazem"}], "falhas":
  [{"conta", "armazem", "motivo"}], "abas": {…}}` (ver "Renovação").
- `pode-confiar` → `{}` quando o Keep pode responder sozinho "sim" à pergunta de confiança do Claude Code
  nessa pasta. Decisão da pessoa (10/12/2026): nas pastas dela (a casa, o que está em `~/Projetos` e
  `~/Documents`, com as worktrees que nascem dentro do projeto, e a pasta dada ao `keep nova --pasta`), sempre;
  numa baixada ou temporária (`~/Downloads`, `/tmp`, `/var/tmp`, `/var/folders`, a temporária do processo; no
  Windows, `%TEMP%`), onde fica o clone de terceiros, nunca: recusa `baixada-ou-temporaria`. Noutra, recusa
  `config-executavel`, com o arquivo e a chave no `detalhe`, quando ela, ou uma acima dela
  (até a casa, que fica de fora; fora da casa, até a raiz), traz o que o Claude Code executa ao abrir: um
  `.mcp.json`, ou um `.claude/settings.json`/`settings.local.json` com chave fora das inertes (`$schema`, `model`,
  `outputStyle`, `language`, `includeCoAuthoredBy`, `cleanupPeriodDays`, `alwaysThinkingEnabled`, `effortLevel`,
  `spinnerTipsEnabled`, `respectGitignore`, `disableAllHooks`; `permissions` só quando restringe: `deny`, `ask`,
  `allow` vazio, `defaultMode` `default` ou `plan`) ou que não dá para ler. A casa é reconhecida também pelo
  destino real. É a pergunta do `keep ia confiar` e dos apps, com a pasta do Claude que pergunta (o `cwd` da aba,
  lido do keepd quando a pergunta aparece). Uma pasta assim, fora das da pessoa, pede a resposta dela uma vez,
  como no Terminal.
- `worktrees orfas` → `{"lixeira": [item do listar], "registros": [item: a pasta já sumiu], "aguardando":
  [{"caminho", "motivo"}], "mantidas": [{"caminho", "motivo"}], "avisos": [texto], "ocupado"?}`. Grava
  desde quando cada uma é órfã (`--so-ler`: não grava nada). `ocupado`: outra rodada em curso.
- `worktrees esquecer` → como o `concluir` (`ok`, `registro_removido`, `ref`, `motivo`), para um
  registro cuja pasta já não existe.
- `worktrees purgar` → `{"purgadas": [{"destino", "caminho", "id", "ref", "ref_sujo"}], "ignoradas":
  [{"destino", "motivo"}], "avisos": [texto], "ocupado"?}`.

### Quem chama o quê

| Quando | Comando |
|---|---|
| a cada 60 s, com o rodapé aberto (o período de 5 min é do núcleo) | `keep ia uso --json` |
| "Medir agora" | `keep ia uso --agora --json` |
| um arquivo de login mudou (vigia barato, sem rede) | `keep ia uso --cache --json` |
| a cada 5 s com a janela à frente, e ao abrir o menu de uma aba | `keep ia abas --json` |
| a cada 30 s | `keep ia sincronizar --json` |
| a cada 60 s, e ao abrir (mesmo sem o daemon) | `keep ia renovar --json` |
| a cada 2 min | `keep worktrees indexar --json` e, logo depois, `keep worktrees orfas --json` (com `preparar`/`concluir` ou `esquecer` para o que vier) e `keep worktrees purgar --json` |
| setas, "+", menu da aba, fechar aba | `ordem mover`, `entrar`, `trocar`, `worktrees listar/preparar/concluir` |
| ao abrir, e quando o Jev, os plugins ou a skill do PR-Agent mudam (vigia barato, sem rede) | `keep ia automacao --json` |
| botões "Jev", "Ponytail" e "PR-Agent" | `keep ia automacao jev\|ponytail\|pr-agent ligar\|desligar --json` |
| chavinha de cada conta, e a do Fable ao lado da barra dele | `keep ia ordem ligar\|desligar <chave> [--fable] --json` |
| lixeira de cada conta: a pergunta, e o sim a ela | `keep ia contas excluir <chave> --seco --json`, depois `keep ia contas excluir <chave> [--ultima] --json` |
| ao abrir, e quando o keepd volta de uma ausência, se ele não tem abas | `keep restauro restaurar --fase=abas` (a janela espera; docs/restauro.md) |
| logo ao abrir, e a cada 30 s | `keep restauro manter` |
| uma vez por abertura (Mac, só o app da pessoa) | `keep links instalar` e `keep ia ajustar-claude` |
| a pergunta de confiança do Claude Code na tela de uma aba (uma vez por pergunta) | `keep ia pode-confiar --pasta=<P> --json` |
| a cada 15 s | `keep continuar` |
| a chave do topo: a folha, Guardar e Apagar | `keep ia senha listar --json`, `keep ia senha guardar --nome=N [--editar=V] --json` (a senha na entrada), `keep ia senha apagar --nome=N --json` |
| o envelope do topo: a folha, e Guardar (a conta e a senha na entrada) | `keep ia email contas --json`, `keep ia email guardar [--editar=V] --json` |
| chavinha, "Usar como padrão", "Testar" e "Apagar" de cada conta de e-mail | `keep ia email ligar\|desligar\|padrao\|testar\|apagar --conta=N --json` |

O app passa `KEEP_SOCKET` (o daemon dele). Um app de teste que lê uma casa falsa passa
`KEEP_IA_HOME` e `KEEP_IA_ESTADO` apontando para ela: o núcleo nunca toca na casa real nesse caso. O app
passa também `KEEP_STATE_DIR` e `KEEP_RESTAURO_ESTADO` (a pasta dele, `%APPDATA%\Keep` no Windows, e a
`restauro` dentro dela), para os retratos das abas e os nomes dados a elas ficarem onde o app os lê; um app
de testes, com daemon próprio, nunca lê os da pessoa.

Variáveis para teste: `KEEP_IA_HOME` (casa falsa), `KEEP_IA_ESTADO` (estado), `KEEP_IA_SECURITY`
(o `security` do macOS), `KEEP_IA_TESTE_ARMAZEM=arquivo` (no macOS, os logins em arquivo, como no
Windows), `KEEP_IA_CLAUDE_URL`/`KEEP_IA_CODEX_URL`/`KEEP_IA_PERFIL_URL`/`KEEP_IA_TOKEN_URL` (só
`http://127.0.0.1`), `KEEP_IA_CLAUDE_BIN`, `KEEP_IA_CODEX_BIN`, `KEEP_IA_KEEP_BIN` (o `keep` que uma aba nova roda), `KEEP_SOCKET`,
`KEEP_IA_TESTE_EMAIL_CA` (uma autoridade de certificado a mais para o SMTP, só com `KEEP_IA_HOME`).
Teste de ponta a ponta: `trocar::ponta_a_ponta`, com um daemon do próprio teste e a IA falsa de
`examples/ia_falsa.rs` (`cargo build -p keep-ia --examples`); o Claude falso relê o armazém a cada
pedido e responde `Feito: <pedido>, conta=<token>`, que é como a troca a quente aparece na tela. Os
armazéns das abas: `quente::testes`, no Chaveiro de mentira e no arquivo.

## O chat do Codex nas cores do Claude (0.3.235)

Pedido de 06/12/2026: "a coloração no chat do GPT está diferente da que está no Claude e a linha que divide a caixa onde
eu digito não está aparecendo lá também". Comparação feita no Keep Escuro, num Keep isolado (daemon, socket e estado
próprios), com um Claude Code 2.1.340 no tema `dark-ansi` e um Codex 0.173 lado a lado, na mesma conversa (texto,
lista, tabela, link, código, diff, um erro de comando e uma pergunta de permissão). O Claude pinta quase tudo com a
paleta do terminal; o Codex, com cores próprias calculadas do fundo do terminal (que ele pergunta por OSC 11) e com o
tema de sintaxe Catppuccin Mocha. Antes, lado a lado: `docs/capturas/codex-tema-antes-amostra.png` e
`docs/capturas/codex-tema-antes-permissao.png`.
Depois (09/12/2026, Keep 0.3.245 instalado, que já traz a mudança; mesmos pedidos):
`docs/capturas/codex-tema-depois-amostra-claude.png` e `docs/capturas/codex-tema-depois-amostra-codex.png`; na
pergunta de permissão do Codex, as linhas saem com a caixa (`docs/capturas/codex-tema-depois-permissao-codex.png`).

| Parte | Claude Code (`dark-ansi`) | Codex antes | Codex agora |
|---|---|---|---|
| Fundo da mensagem da pessoa | cor 8 (verde-limão), letra escurecida pelo `minimum-contrast` | `#474848` (16% de branco sobre o fundo) | cor 8, igual (o filtro de 0.3.106 não agia nas abas restauradas na partida do app: abaixo) |
| Caixa de digitação | sem fundo; `─` na cor 7 na linha de cima e na de baixo | fundo `#3e4040` (12% de branco), sem linhas | sem fundo; as duas linhas, na cor 7, desenhadas pelo Keep nas linhas vazias que o Codex deixa acima e abaixo do `›` |
| Painel da pergunta de permissão | sem fundo, régua azul acima; opção com `❯` e letra na cor 12 | fundo `#3e4040`; opção com fundo `#63a8f8` | sem fundo; opção igual ao antes |
| Código | paleta: palavra-chave na cor 12, número na cor 2 | Catppuccin (`#cba6f7`, `#cdd6f4`, `#fab387`…) | paleta (`tui.theme = "ansi"`): palavra-chave e `=` na cor 5, número na cor 3 |
| Diff | `-` vermelho (cor 1), `+` verde (cor 2) | `#f38ba8` / `#a6e3a1`, marcas `#9399b2` | vermelho e verde da paleta |
| Lista, cabeçalho de tabela, link do Markdown | marcador `-` na letra padrão; tabela com bordas; link na cor 12 | marcador `#94e2d5`, cabeçalho `#f9e2af`, link `#89b4fa` sublinhado | marcador `•` na letra padrão; cabeçalho em negrito na cor 3, sem bordas; link `#63a8f8` sublinhado |
| Linha de status | cor 7 | modelo `#f6e2b7`, pasta `#abdfa7`, separadores `#a4a5a5` | modelo na cor 3, pasta na cor 2; separadores e dicas seguem `#a4a5a5` |
| Prompt `›` / `❯` | letra padrão | `›` negrito; na caixa, a cor de destaque do Codex | igual ao antes |
| Seleção com o mouse | a do terminal | a do terminal | igual |

O que mudou:

- Tema de sintaxe (`codex_tema.rs`): na primeira subida do Codex numa aba (`keep ia rodar` no Mac, `keep ia confinar`
  no Windows), o Keep escreve `theme = "ansi"` na seção `[tui]` do `~/.codex/config.toml` (a opção oficial
  `tui.theme`), só se a pessoa não escolheu tema (o `/theme` do Codex grava a escolha ali), e uma vez só: a marca
  `codex-tema-ansi` na pasta do Keep impede que volte a escrever depois que a pessoa apagar a linha. As contas do GPT
  leem o mesmo arquivo (link).
- Fundos (`keep-proto/src/ground.rs`): quem entrega os bytes da aba à tela (o cliente `keep` no Mac, a sessão do app no
  Windows) troca o fundo da mensagem da pessoa pela cor 8 e o da caixa pelo fundo padrão do terminal (`49`). Só nas duas
  cores exatas que o Codex calcula do fundo do tema; o resto passa como veio.
- Na partida do app do Mac, o cliente espera o fundo do tema resolvido. O par `dark:Keep Escuro,light:Keep Claro` só é
  resolvido uns 200 ms depois de as primeiras superfícies nascerem, e o arquivo de anexação das abas restauradas levava
  o fundo do Keep Claro (`#ffffff`, visto no registro da sonda): com ele, o filtro de 0.3.106 ficava desligado, e era por
  isso que a mensagem da pessoa no Codex seguia cinza. Agora o app marca `ground-pending=1` enquanto não conhece o fundo
  e grava `ground` (`rrggbb`) ao lado do arquivo `showing` da superfície quando o conhece; o cliente espera esse arquivo,
  no máximo 1 s, antes de escrever a primeira tela. Fora da partida, o fundo vai no arquivo de anexação, como antes, e
  vale enquanto a aba estiver anexada (no Windows também: a página resolve o tema antes de anexar as abas).
- Linhas da caixa (`CodexRules.swift` no Mac, `codexRules.ts` no Windows): o app lê as linhas da tela a partir da do
  cursor e acha a caixa do Codex: o cursor sobre o `›` (não uma opção numerada) ou sobre as linhas do rascunho abaixo
  dele (recuadas dois espaços), uma linha vazia acima do `›`, uma linha vazia abaixo do rascunho e, sob ela, só o rodapé
  do Codex (até 4 linhas, com texto). Desenha uma linha no meio de cada linha vazia, da largura do terminal, na cor 7 do
  tema e na espessura do `─` (o sublinhado da fonte, em pixels inteiros), sob o véu que escurece o painel sem o teclado.
  Nada entra no fluxo do Codex. A leitura é de linha em linha, como a tela as mostra: o texto da tela inteira junta as
  linhas que o terminal quebrou, e num painel estreito uma linha refeita acima da caixa deslocava as linhas desenhadas. A
  mensagem da pessoa no alto da conversa também começa com `›`, mas não tem o cursor (e tem a conversa embaixo): sem
  linhas, também depois que o Codex sai. Sem caixa (uma pergunta no lugar dela, um menu), rolado para o histórico ou em
  modo de cópia, as linhas somem; o Claude e o shell não as ganham, e custam a leitura de uma linha só, a do cursor. No
  Mac, as linhas são uma camada do próprio Keep dentro da camada em que o libghostty desenha o terminal, por baixo das
  subvistas (o véu, o tamanho do painel, a alça). A leitura vem um instante depois do quadro, e não com ele: uma leitura
  feita no meio de um redesenho do Codex achou a caixa duas linhas acima, sobre o "Worked for" e a linha de status
  (visto na sonda). Por isso as linhas só mudam de lugar, ou somem, quando duas leituras seguidas concordam
  (`CodexRules.agreed` no Mac, `rulesAgreed` no Windows); até lá ficam onde estão. Rolado para o histórico ou em modo de
  cópia, não há caixa a procurar, e elas somem de vez. No Mac, fora de vista (outra aba, janela coberta, tela
  bloqueada), os quadros do Keep param e a tela não é lida: as linhas saem, para não ficarem sobre uma tela que mudou, e
  a primeira leitura na volta as repõe, junto com o quadro que mostra o painel, se a caixa segue no mesmo lugar. No
  Windows, fora de vista, elas se escondem com o terminal e, na volta, seguem a caixa a partir das leituras depois do
  primeiro quadro do xterm.js.

O que fica diferente, e por quê:

- O `›` e o `•` do Codex, a tabela sem bordas e o texto esmaecido ("Worked for", as dicas e os separadores da linha de
  status, que ele mistura a 60% da letra sobre o fundo): são desenho e cores próprias do Codex, sem opção que os troque.
  Trocá-los no fluxo pediria reconhecer cada um pelo texto, o que já atingiria o que a IA escreve.
- O código: o tema `ansi` escolhe a cor da paleta de cada palavra pelas regras do bat, que não são as do Claude (`const`
  sai na cor 5, e não na 12). As cores são da mesma paleta; a escolha é do Codex.
- O link do Markdown e a opção escolhida numa pergunta: com o tema `ansi`, o Codex pinta o link em `#63a8f8`, e a opção
  escolhida leva esse azul de fundo com a letra escura, em qualquer tema; o Claude marca a opção com `❯` e a letra na
  cor 12. É uma cor RGB fora da paleta, e trocá-la no fluxo pegaria essa cor em qualquer programa da aba.
- A letra da mensagem da pessoa: o Claude escreve o texto dela sem cor, e o `minimum-contrast` o escurece sobre o
  verde-limão; o Codex escreve na letra padrão, que o `minimum-contrast` também escurece. Fica igual no Mac; no Windows,
  o `minimumContrastRatio` de 4,5 do Keep Escuro faz o mesmo.
- No fundo claro (Keep Claro), os fundos da mensagem e da caixa ficam como o Codex os pinta (`ground.rs`, só fundos
  escuros).
- Num tema em que a cor 8 é cinza (o padrão do Ghostty, fundo `#282c34`, cor 8 `#666666`), a mensagem da pessoa fica
  cinza nas duas IAs: é a cor 8 do tema, e não a do Codex. A conta dos 16% e 12% vale também para fundo que não é cinza:
  sobre `#282c34`, o Codex 0.173 pintou a caixa em `48;2;65;69;76`, o valor de `ground::codex` (teste de 09/12/2026).
- Com o tema trocado enquanto o Codex roda, o fundo do filtro segue o da anexação: o Codex calcula as cores dele do
  fundo que pergunta ao terminal ao abrir, e um Codex aberto antes da troca segue com elas.

## Envio confirmado na caixa de uma IA

`keep enviar W A --texto T`, no Claude Code ou no Codex, com `--tecla enter` ou sem, usa a mesma confirmação de
`keep geral mandar`, do aviso da aba geral, do Responder do celular e de `keep continuar` (`keep geral responder --texto`
digita no campo de um diálogo e fica fora). O que o Keep digita não fica na caixa esperando alguém apertar Enter (0.3.330,
pedido de 16/12/2026):

- O rascunho que já estava na caixa do Claude é guardado (Ctrl+S) e volta depois do envio. No Codex, que não tem isso, o
  envio é recusado ("a caixa já tem texto").
- O Keep espera até 30 s para ver o texto na caixa e aperta Enter; repete, até dez vezes, enquanto o texto estiver nela.
  Texto a mais (a pessoa digitou junto) vai também, depois de 3 s parado.
- Numa aba baixa, como a do celular, o texto mais alto que a caixa tira dela a régua de baixo e depois o começo, com o ❯
  ("─── ↑ 2 more ─"): o fim à vista basta, e o Enter manda o texto inteiro. Até a 0.3.329 essa mensagem era recusada.
- Sem a caixa à vista (uma pergunta, um pedido de permissão, o menu do limite), nada é digitado e nenhum Enter sai. Só o
  `keep enviar` de um texto sozinho o digita nela, sem Enter, como resposta à pergunta.
- Se a caixa passa a mostrar outro texto sem a mensagem (o Claude devolve à caixa o pedido que um gancho bloqueou, como o
  do Jev), o envio conta e esse texto fica.
- Se desistir, limpa apenas o texto reconhecido como seu e registra o motivo em `continuar.log`.

Enquanto um gancho do Claude examina o pedido que acabou de sair da caixa (a linha do turno diz "running
UserPromptSubmit hooks"), a caixa fica vazia por uns segundos, mas não está livre: se o gancho bloquear o pedido, ele
volta a ela. O Keep espera o gancho terminar (até 30 s) antes de digitar, e o pedido devolvido conta como rascunho da
pessoa. Antes de 0.3.213, o aviso da aba geral entrava nesse vão e se misturava ao pedido que
o Jev segurava; nenhum dos dois era enviado. O aviso não digitado fica para a rodada seguinte.

Em um shell ou com outras sequências de teclas, `keep enviar` continua executando a sequência pedida.
