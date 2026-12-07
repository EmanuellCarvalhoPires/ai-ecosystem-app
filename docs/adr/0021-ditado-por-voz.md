# 0021 - Ditado por voz (AIE-67; emendado por AIE-84 e AIE-145)

## Contexto

Pedido inicial (AIE-67): oferecer ditado por voz no app (tickets do Kanban, notas e demais áreas de texto), com suporte ao Handy (IA local) e ao ditado nativo do Windows (sem IA).

O Handy (https://github.com/cjpais/Handy, MIT, app Tauri) não tem servidor, API nem biblioteca. O que o README documenta para outros programas é a linha de comando de uma instância (`--toggle-transcription`, `--toggle-post-process`, `--cancel`, `--start-hidden`), que usa o mecanismo de instância única: com o Handy aberto, a segunda execução repassa o argumento e sai; com o Handy fechado, `--toggle-transcription` o abre e já grava. O Handy cola o texto transcrito no campo que está com o foco no sistema (e não cola em programas abertos como administrador).

## Decisão

- O app não grava nem transcreve áudio. O AI Ecosystem só localiza o `handy.exe` e dispara `--toggle-transcription` (iniciar/parar) e `--cancel`. O texto chega ao campo porque o Handy cola no foco, que é o campo do app. Tudo local; nada passa pela rede nem pelo app.
- Localização do `handy.exe`: caminho escolhido em Configurações; depois `%LOCALAPPDATA%\Handy`, `%LOCALAPPDATA%\Programs\Handy`, `Program Files\Handy`, `Program Files (x86)\Handy` e as pastas do `PATH`. Sem o Handy, a tela de Configurações avisa como instalar (`handy.computer` ou `winget install cjpais.Handy`); o app não baixa nem instala nada.
- Alternativa sem IA: o ditado nativo do Windows (Win+H), acionado por `SendInput`. O app não instala modelo; o reconhecimento e a privacidade seguem as configurações de voz do Windows. O reconhecimento de fala do navegador (Web Speech) não é usado: o WebView2 do Tauri não o oferece de forma confiável.
- **Modo automático por campo de texto longo/livre (decisão definitiva — AIE-84 e AIE-145):** em vez de um chip global de dois botões ("Handy" / "Sem IA") acompanhando qualquer `<input>` via `DitadoGlobal`, cada campo de texto longo ou livre exibe um **botão único de microfone** (`BotaoDitado` / `ComDitado`). O app escolhe automaticamente o motor: usa o Handy se encontrado no computador; caso contrário, aciona o ditado padrão do Windows (`Win+H`). Campos curtos/estruturados não exibem microfone.
- **Atalhos (AIE-145):** `F9` e `Shift+F9` foram removidos da lista de atalhos (sem tratador global). Apenas `Esc` cancela uma gravação em andamento disparada pelo `BotaoDitado`. Clicar em outro `BotaoDitado` enquanto há gravação em andamento cancela a anterior antes de iniciar a nova.
- **Limpeza (AIE-145):** o utilitário legado de detecção global (`campoDitavel.ts`: `ehCampoDitavel`, `posicionarChip`, `campoVisivel`, `decidirClique`) e o atributo `[data-sem-ditado]` foram removidos por não terem mais uso.
- Preferências em `ditado.json` na pasta de dados (`botoes_visiveis`, `handy_caminho`), editáveis em Configurações > Ditado por voz (`cfg-ditado`).

## Limites conhecidos

- O app não sabe quando o Handy termina de transcrever: o estado "gravando" da interface é o do último comando enviado. Se o Handy for parado pelo atalho dele, o botão continua em estado de gravação até o próximo clique ou `Esc`.
- Não foi possível validar a ponta a ponta com o Handy real neste ambiente (o Handy não estava instalado).
