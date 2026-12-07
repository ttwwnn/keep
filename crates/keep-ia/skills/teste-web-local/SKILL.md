---
name: teste-web-local
description: Teste uma interface web local no navegador quando o resultado depender do estado renderizado ou da interação, como em regressões de formulário, navegação ou atualização dinâmica.
license: Apache-2.0
---

# Teste web local

Prove sem navegador o que é do servidor. Em Laravel com Livewire ou Filament, validação, ações e estado do componente se testam com `Livewire::test()` e os auxiliares de teste do Filament. Deixe o navegador para o que só existe nele: Alpine e JavaScript, CSS, foco, upload e navegação.

Use a suíte ou o navegador de teste que o projeto já tem. Rode sem janela, salvo quando o caso exigir. Use um perfil isolado, nunca o navegador da pessoa com as sessões dela, e só dados fictícios, nunca os de produção.

Se precisar subir um servidor, use uma porta livre: outra worktree pode ter um servidor aberto, e a porta ocupada serviria o código de outra aba. Confira que quem responde é o servidor que você subiu. Encerre só os processos que abriu, com os filhos.

Inspecione a página renderizada. Aguarde um sinal de prontidão da própria interface, como o botão ficar habilitado ou a lista aparecer, e não pausas fixas nem o fim do tráfego de rede. Use seletores por papel e nome, ou os identificadores estáveis do projeto. Reproduza a interação e verifique o que a pessoa deve ver ou conseguir fazer.

Use erros do console ou capturas locais só quando ajudarem a diagnosticar ou comprovar o caso. No Tauri, uma prova no navegador não comprova a WebView, o sistema nem o IPC: prove no app real ou, no Windows e no Linux, pelo `tauri-driver`. Diga qual camada foi testada.

<!-- keep ia automacao engenharia: adaptada de anthropics/skills (Apache-2.0), skills/webapp-testing, commit c82f95bc9d46711013adb11f692bcd915f559ce0. -->
