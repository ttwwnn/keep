# Atalhos do Keep

Todo comando da paleta pode ter uma tecla, e a pessoa escolhe qual. Na paleta (⇧⌘P no Mac, Ctrl+Shift+Alt+P no
Windows), com a linha de um comando marcada, ⌘↩ (Ctrl+Enter no Windows) grava a próxima tecla apertada para ele; ⌫
(Backspace) ali volta ao padrão e Esc desiste. O que foi gravado fica num arquivo, que também pode ser escrito à mão.

## O arquivo

- `atalhos.json`, em `$XDG_CONFIG_HOME/keep/` ou, sem essa variável, `~/.config/keep/` (macOS e Linux); no Windows,
  `%APPDATA%\keep\` (ou `$XDG_CONFIG_HOME\keep\`, quando definida). É a pasta do `hosts.json` e do `config.lua`.
- O app lê o arquivo ao subir e de novo quando ele muda (em até 2 s). Um arquivo que não se lê não apaga nada: o app
  segue com o que tinha e diz o motivo na paleta.
- Um objeto JSON: a chave é o comando, o valor é a tecla, ou `""` (ou `false`) para deixar o comando sem tecla.
  Só entra o que difere do padrão; "voltar ao padrão" apaga a entrada.

```json
{
  "splitRight": "cmd+e",
  "focusBack": "ctrl+cmd+[",
  "closePane": ""
}
```

- Precedência: o padrão do app, depois `keep.config.atalhos` do `config.lua`, depois este arquivo (o que se grava pela
  paleta vence). Os apps só passam a ler o `config.lua` na fatia 3 dele; até lá valem o padrão e este arquivo, e o
  `keep lua conferir` já confere a tabela.

## A tecla, em texto

- Partes separadas por `+`, sem diferença de maiúsculas, espaços em volta ignorados.
- Modificadores, cada um uma vez, em qualquer ordem: `cmd`, `ctrl`, `alt` (também `opt` e `option`), `shift`.
- Depois deles, uma tecla: `a`–`z`, `0`–`9`, `[ ] ; ' , . / \ - = \``, `plus` (ou o `+` final: `cmd++`), `enter`
  (`return`), `tab`, `esc` (`escape`), `space`, `backspace`, `delete`, `up`, `down`, `left`, `right`, `home`, `end`,
  `pageup`, `pagedown`, `f1`–`f12`.
- O app grava em minúsculas, na ordem `ctrl+alt+shift+cmd+tecla`: `shift+cmd+d`, `ctrl+alt+[`.
- No Mac a tecla é o caractere que ela escreve no teclado em uso, como nos menus; no Windows é o lugar dela no teclado,
  pelo nome do teclado americano (`[` é a tecla ao lado do P), como todos os atalhos do app do Windows.
- Leitura inválida diz qual o problema: `sem-tecla` (só modificadores), `modificador` (uma parte antes da tecla que
  não é modificador), `repetido` (o mesmo modificador duas vezes), `tecla` (tecla que não está na lista).

## O que não se toma

A paleta recusa, dizendo o motivo, e o arquivo ignora (com aviso) uma tecla que:

- **é do programa do terminal.** No Mac todo atalho leva o ⌘: sem ele a tecla vai ao programa (⌃C, ⌃D, ⌥B, F5). No
  Windows todo atalho leva o Ctrl, e o Ctrl sozinho só com F1–F12: Ctrl com letra, símbolo, seta ou espaço é do
  programa (Ctrl+C, Ctrl+Z, Ctrl+[, que é o Esc).
- **é do sistema**: no Mac ⌘Q, ⌘Tab, ⌘\`, ⌘Espaço, ⌘H, ⌘M, as capturas de tela (⇧⌘3, ⇧⌘4, ⇧⌘5), ⌃⌘Q, ⌥⌘Esc, ⌃⌘F,
  ⌥⌘D, ⇧⌘/; no Windows a tecla Windows (`cmd`), Alt+F4, Alt+Tab, Ctrl+Esc, Ctrl+Shift+Esc, Ctrl+Alt+Del, Alt+Espaço.
- **é do Keep e não muda**: no Mac ⌘P, ⇧⌘P, ⌘F, ⇧⌘F, ⌘C, ⌘V, ⌘X, ⌘A, ⇧⌘V, ⌘K, ⌘↩ (o que grava a tecla na paleta),
  ⌘0–⌘9, ⌘=, ⌃Tab e as variantes,
  ⌃\`, ⌥⌘ e ⌃⌘ com as setas (ir ao painel ao lado e mudar o tamanho dele), ⌘↑, ⌘↓, ⌘Home, ⌘End, ⌘PageUp, ⌘PageDown;
  no Windows Ctrl+Shift+P, Ctrl+Shift+Alt+P, Ctrl+F, Ctrl+Shift+F, Ctrl+Alt+F, Ctrl+Shift+C, Ctrl+V, Ctrl+Shift+A,
  Ctrl+Shift+L, Ctrl+Tab, Ctrl+Shift+Tab, Ctrl+0–Ctrl+9, Ctrl+Alt+PageUp, Ctrl+Alt+PageDown, Ctrl+\`, F2, Alt e
  Alt+Shift com as setas.
- **está desligada de propósito** (só no Mac): ⌘W e ⌘Z, com qualquer outro modificador.

Uma tecla que já é de outro comando é aceita depois de um aviso: Enter na paleta a passa para este comando, e o outro
fica sem tecla (`""` no arquivo); Esc desiste.

## Os comandos

A lista completa, com a tecla padrão de cada um em cada sistema, está em `packages/ui/atalhos.cases.json`
(`comandos`), junto dos casos de leitura, das recusas e de como cada tecla é desenhada. Os três leitores (o app do Mac,
o do Windows e o `keep lua conferir`) rodam esses casos nos testes.

| Comando | Mac | Windows |
|---|---|---|
| `toggleSidebar` | ⌘B | Ctrl+Shift+B |
| `toggleVerticalTabs` | — | — |
| `splitRight` | ⌘D | Ctrl+Shift+D |
| `splitDown` | ⇧⌘D | Ctrl+Shift+E |
| `toggleFloat` | ⌥⌘↩ | Ctrl+Alt+Enter |
| `minimizeFloat` | ⌥⌘M | Ctrl+Shift+Alt+M |
| `copyMode` | ⇧⌘C | Ctrl+Shift+Alt+C |
| `closePane` | — | — |
| `newWindow` | ⇧⌘N | Ctrl+Shift+Alt+N |
| `focusBack` | ⌥⌘[ | Ctrl+Alt+[ |
| `focusForward` | ⌥⌘] | Ctrl+Alt+] |
| `insertPath` | ⌃⌘I | Ctrl+Shift+Alt+I |
| `dictation` | ⇧⌘Space | (não há) |
| `settings` | (não há) | Ctrl+, |
| `toggleNotifications` | — | — |
| `fullscreen` | (não há) | F11 |
| `newTab` | ⌘T | Ctrl+Shift+T |
| `newWorkspace` | ⌘N | Ctrl+Shift+N |
| `closeTab` | — | — |
| `reopenClosedTab` | ⇧⌘T | Ctrl+Shift+Alt+T |
| `removeWorkspace` | — | — |
| `killWorkspace` | — | — |
| `pasteImage` | (não há) | Ctrl+Shift+V |
| `chooseTheme` | — | — |
| `chooseFont` | — | — |
| `cursorEffect` | — | (não há) |
| `fontBigger` | ⌘+ | Ctrl+= |
| `fontSmaller` | ⌘− | Ctrl+− |
| `fontReset` | — | — |
| `clearTheme` | — | — |

A janela rápida do Windows (`quickWindow`) não entra: o atalho dela é global, escolhido nas Configurações, e o sistema
o recusa quando outro programa já o tem.

## Ditado por voz (`dictation`, só no Mac)

- Liga e desliga pelo microfone na ponta direita da caixa de texto do Claude, na linha do `❯`, por ⇧⌘Espaço ou pela
  paleta. Desligado, o botão só existe na aba (ou painel) em foco com a caixa na tela: num shell, numa pergunta, num
  menu, no modo de cópia ou com o histórico rolado ele some, e o atalho e a paleta continuam valendo em qualquer aba.
  Ocupa as duas células que o Claude deixa livres ali, acompanha a caixa e o tamanho da letra, e some se a linha chegar
  até ele. Onde ele fica é provado por `tools/cut-test.sh --sabotage`.
- O que a pessoa fala, em português do Brasil, aparece digitado na aba em foco enquanto ela fala: o palpite do
  reconhecedor troca o anterior, a frase terminada fica, e o que já estava escrito antes nunca é apagado. Nunca aperta
  Enter (quebra de linha ditada vira espaço): a pessoa revisa e envia. Só o texto vai à aba; o áudio não é gravado nem
  enviado ao chat.
- Só neste Mac e sem gastar tokens (regra do usuário, 14/12/2026): framework Speech com `requiresOnDeviceRecognition`,
  sem nenhuma chamada a IA, API, OpenRouter, Jev ou nuvem, nem para pontuar ou corrigir. Enquanto a pessoa fala nada vai
  ao Claude da aba: o texto só aparece na caixa, e os tokens só se gastam quando ela aperta Enter. Sem o idioma
  instalado (Ajustes do Sistema › Teclado › Ditado), o app avisa e não liga; não há serviço pago nem de nuvem.
- O macOS pede Microfone e Reconhecimento de Fala no primeiro uso; negados, o app diz onde liberar.
- Enquanto ouve, o microfone fica vermelho e pulsando, também sem a caixa na tela: aparece então na ponta direita da
  linha do cursor (ou da linha mais próxima com espaço), e o clique nele desliga. Desliga sozinho com qualquer tecla na
  aba, quando a aba perde o teclado e depois de 60 s de silêncio. A lógica do texto é provada por
  `tools/dictation-test.sh --sabotage`.
