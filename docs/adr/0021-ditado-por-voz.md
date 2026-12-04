# 0021 - Ditado por voz (AIE-67)

## Contexto

Pedido: ditar em todos os campos de texto do app (tickets do Kanban, notas e demais campos), com duas opções: transcrição com o Handy (IA) e transcrição sem IA.

O Handy (https://github.com/cjpais/Handy, MIT, app Tauri) não tem servidor, API nem biblioteca. O que o README documenta para outros programas é a linha de comando de uma instância (`--toggle-transcription`, `--toggle-post-process`, `--cancel`, `--start-hidden`), que usa o mecanismo de instância única: com o Handy aberto, a segunda execução repassa o argumento e sai; com o Handy fechado, `--toggle-transcription` o abre e já grava. O Handy cola o texto transcrito no campo que está com o foco no sistema (e não cola em programas abertos como administrador).

## Decisão

- O app não grava nem transcreve áudio. O AI Ecosystem só localiza o `handy.exe` e dispara `--toggle-transcription` (iniciar/parar) e `--cancel`. O texto chega ao campo porque o Handy cola no foco, que é o campo do app. Tudo local; nada passa pela rede nem pelo app.
- Localização do `handy.exe`: caminho escolhido em Configurações; depois `%LOCALAPPDATA%\Handy`, `%LOCALAPPDATA%\Programs\Handy`, `Program Files\Handy`, `Program Files (x86)\Handy` e as pastas do `PATH`. Sem o Handy, o botão avisa como instalar (handy.computer ou `winget install cjpais.Handy`); o app não baixa nem instala nada.
- Opção sem IA: o ditado nativo do Windows (Win+H), acionado por `SendInput`. O app não instala modelo; o reconhecimento e a privacidade seguem as configurações de voz do Windows. O reconhecimento de fala do navegador (Web Speech) não é usado: o WebView2 do Tauri não o oferece de forma confiável.
- Cobertura "em todo canto": um único componente global (`DitadoGlobal`) acompanha o foco e mostra o chip acima de qualquer `<textarea>`, `<input>` de texto/busca/e-mail/URL/telefone ou área editável (CodeMirror), no app e nas janelas flutuantes. Fora: senha, somente leitura, desabilitado e tudo dentro de `[data-sem-ditado]`.
- Atalhos com um campo em foco: F9 (Handy), Shift+F9 (sem IA), Esc cancela. Trocar de campo com a gravação em andamento a cancela.
- Preferências em `ditado.json` na pasta de dados (`botoes_visiveis`, `handy_caminho`).

## Limites conhecidos

- O app não sabe quando o Handy termina de transcrever: o estado "gravando" da interface é o do último comando enviado. Se o Handy for parado pelo atalho dele, o botão continua em "Parar" até o próximo clique.
- Não foi possível validar a ponta a ponta com o Handy real neste ambiente (o Handy não estava instalado).
