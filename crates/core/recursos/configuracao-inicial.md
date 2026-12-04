# Configuração inicial do AI Ecosystem (questionário)

<!-- Gerado pelo app AI Ecosystem (AIE-55). Não edite à mão: o app regrava este arquivo. -->

Este arquivo complementa a skill `configurar-ai-ecosystem`. Ele é usado quando o **hook de configuração inicial** do app barra os pedidos num cofre que ainda não foi configurado. Enquanto o cofre não tiver o marcador de "configurado", todo pedido é barrado: o usuário só passa quando pede a configuração (por exemplo "configurar o AI Ecosystem" ou `/configurar-ai-ecosystem`), e a partir daí a IA conduz este questionário até o fim.

## Como conduzir

1. **Antes de perguntar, detecte.** Leia o que já existe para recomendar com base no cofre real, sem perguntar o óbvio:
   - `CLAUDE.md`, `GEMINI.md` e `AGENTS.md` da raiz do cofre (existem? têm regras sobre o assunto da pergunta?).
   - As pastas da raiz e um nível abaixo (`find` com `list: "folders"`), sem `.obsidian`, `.claude`, `.git` e `node_modules`.
   - As tools disponíveis (`search` com `tools: true`, ou `tools_find`): quais módulos responderam (Kanban, moldes, Environment Keys, scripts, logs, Sticky/Foco, Notificações do app, Git Tools).
2. **Uma pergunta por vez**, na ordem abaixo. Em cada uma: a pergunta, as opções numeradas, a **recomendação** marcada com "(Recomendado)" e um motivo de uma linha baseado no que você detectou. Use o `AskUserQuestion` quando existir (a recomendada como primeira opção); sem ele, pergunte no chat e espere a resposta. Nunca junte duas perguntas na mesma mensagem.
3. **Pule o que não se aplica.** Se o usuário não usa um módulo (pergunta 6), pule as perguntas desse módulo. Se uma resposta já está clara no `CLAUDE.md`/`GEMINI.md`/`AGENTS.md` existente, mostre o que achou e pergunte só "manter assim?".
4. **Nunca peça token, senha ou chave de API.** Segredos entram só pela tela do Environment Keys no app; no chat, só placeholders como `{{secret:NOME}}`.
5. Se o usuário pedir outra coisa no meio do questionário, explique em uma linha que a configuração precisa terminar antes (o hook do app está barrando os pedidos) e volte à pergunta em que parou.
6. No fim, mostre o **resumo** de todas as respostas e peça a confirmação ("Confirmar e aplicar" recomendado, "Ajustar antes", "Cancelar"). Só depois do sim grave os arquivos (seção "Aplicar").

## Perguntas

### A. Agentes e arquivos de instruções

1. **Agentes de IA** (várias escolhas): quais agentes você usa com este cofre? Opções: Claude Code, Antigravity, Grok Build (a janela de agentes), outro. Recomendação: os que o app detectou (clientes conectados ao servidor MCP; o Grok Build aparece quando existe a pasta `.cursor` na pasta pessoal). Define quais arquivos de instruções serão gravados: `CLAUDE.md`, `GEMINI.md` e, para o Grok Build, `AGENTS.md` (veja "Aplicar").
2. **Idioma**: em que idioma a IA responde, escreve notas e comentários? Opções: português do Brasil (Recomendado se o cofre está em português), inglês, outro.
3. **CLAUDE.md, GEMINI.md e AGENTS.md**: o que fazer com os arquivos de instruções do cofre? Opções: atualizar os existentes, mexendo só nas seções deste questionário (Recomendado quando existem); criar do zero, com backup `CLAUDE.backup-AAAA-MM-DD.md` antes (Recomendado quando não existem); não mexer (o hook é desativado mesmo assim, mas nada é gravado).
4. **Arquivo dos hooks do Claude Code**: onde ficam as entradas dos hooks? Opções: `.claude/settings.local.json`, só nesta máquina, fora do git e da sincronização (Recomendado); `.claude/settings.json`, compartilhado com a equipe pelo git.
5. **Modo dos hooks de dica**: quando a IA tenta Grep, Glob ou um shell no cofre, o hook do app lembra a tool certa. Opções: avisar (Recomendado: o pedido segue e a IA recebe a dica); desligado. Os hooks de dica nunca bloqueiam.

### B. Módulos do app

6. **Módulos que você usa** (várias escolhas). Recomendação: os que responderam na detecção. Opções:
   - Busca no cofre (`search`, `find`, `get_section`, pastas indexadas fora do cofre).
   - Notas e editor (leitura e gravação de notas, propostas de edição, histórico).
   - Kanban (boards e cards com as tools `kanban_*`).
   - Moldes (Templates: notas criadas por `create_note_from_template`).
   - Environment Keys (segredos, Values e tools de API, como Jira).
   - Scripts e skills (scripts do cofre, skills geradas a partir dos fluxos, perfil "Sobre mim").
   - AI Log Manager (log de cada conversa).
   - Sticky Notes e Foco (notas adesivas e Fila de Foco).
   - Consultas (Dataview e Bases) e Canvas.
   - Git Tools e Notificações nativas do app.

### C. Busca

7. **Regra de busca**: como a IA deve buscar no cofre? Opções: sempre as tools do AI Ecosystem primeiro (`search` para conteúdo, `find` para nomes, `get_section` para ler trechos), e o terminal só se o app estiver fora do ar (Recomendado); preferir as tools, mas liberar Grep/Glob; sem regra.
8. **Pastas fora do cofre**: quer indexar pastas do computador (por exemplo os repositórios de código) para a busca com `scope: "indexed"`? Opções: não por enquanto (Recomendado se não há projetos de código); sim, e diga quais (Recomendado se há uma pasta de projetos ao lado do cofre). Lembre que a lista é editada na tela de configurações do app.
9. **Mapa do cofre**: gravar no `CLAUDE.md`/`GEMINI.md`/`AGENTS.md` uma seção "Mapa do cofre" (uma linha por pasta) e mantê-la em dia quando a estrutura mudar? Opções: sim (Recomendado); não.
10. **Pastas para os módulos**: sugerir e criar as pastas que os módulos vão usar e ainda não existem (por exemplo `Templates/AI/`, `Knowledge/Logs/`, `Projetos/`)? Opções: sim, mostrar a lista antes de criar (Recomendado); não. Nada é criado sem a aprovação da lista.

### D. Regras de cada módulo (só dos escolhidos na pergunta 6)

11. **Kanban**: quando a IA trabalhar num card, ela move o card para "Em Andamento" no início, comenta o que fez e move para "Concluído" no fim? Opções: sim (Recomendado); só comentar; não mexer nos cards sem pedido.
12. **Moldes**: notas que têm molde (lembretes, resumos, notas de projeto...) só podem ser criadas pelo molde (`create_note_from_template`), nunca montadas à mão? Opções: sim, obrigatório (Recomendado); preferencial. Pergunte também a pasta dos moldes se não for detectada (`Templates/AI/` recomendado).
13. **APIs e segredos (Environment Keys)**: para chamar uma API, a IA procura a tool específica (`search` com `tools: true`) e usa só placeholders `{{secret:NOME}}`, `{{basic:NOME}}` ou `{{bearer:NOME}}`; `http_request` só sem tool específica? Opções: sim (Recomendado); outra regra.
14. **Scripts e skills**: os scripts do cofre rodam só pelas tools do app (`ecosystem_run_script` e similares), nunca pelo terminal? E as notas de fluxo com `skill: true` viram skills automaticamente no início de cada sessão? Opções: sim para os dois (Recomendado); só os scripts pelas tools; nenhum.
15. **Perfil "Sobre mim"**: injetar no início de cada sessão o resumo das notas do perfil do usuário (pasta ou MOC "Sobre mim")? Opções: sim (Recomendado se a pasta existe); não.
16. **Log das conversas**: gravar um log de cada conversa no cofre? Opções: sim, no modo serviço (Recomendado), na pasta `Knowledge/Logs/` ou na que você indicar; modo sombra (grava só na pasta de dados do app, para conferir antes); não gravar. A IA nunca monta o log à mão.
17. **Sticky Notes e Foco**: a IA pode criar notas adesivas e tarefas na Fila de Foco quando você pedir? Opções: sim, só a pedido (Recomendado); também por iniciativa própria ao encerrar uma tarefa; não.

### E. Fluxos e segurança

18. **Fluxos automatizados**: você tem (ou quer ter) notas que descrevem processos para a IA executar? Opções: sim, ligados a um MOC e com a tag `#automacao`, executando direto os de efeito `leitura`/`cofre` e perguntando antes dos de efeito `externo` (Recomendado); não uso.
19. **Desenvolvimento de código**: quando a IA mexer em código, quais regras valem? Opções: commit e push só quando você pedir, sem criar branch ou repositório por conta própria (Recomendado); commit local liberado ao concluir, push só a pedido; sem regra.
20. **Ações fora do cofre**: antes de criar ou editar tickets, enviar mensagens ou chamar APIs que gravam, a IA pede confirmação? Opções: sempre (Recomendado); só para ações irreversíveis.
21. **Notificações no app**: avisar pelo app (`app_notificar`) quando a IA concluir um desenvolvimento ou precisar de você, e pedir confirmações pela fila nativa de Aprovações (`app_pedir_aprovacao`)? Opções: sim (Recomendado); não.

### F. Busca com IA e assistentes de IA no computador

Explique estas duas perguntas com palavras simples, como para alguém que nunca mexeu com programação nem com IA. Não use siglas sem explicar.

22. **IA de busca no seu computador**: pergunte assim: "Quer instalar a IA de busca que roda no seu próprio computador? Ela responde perguntas como 'onde está o contrato da Initech?' procurando nas suas notas e pastas, e mostra de onde tirou cada resposta. Ela funciona sem internet e sem mandar seus arquivos para fora; o download tem de 1,3 a 5,7 GB e o app escolhe o tamanho certo para o seu computador." Opções: sim, instalar o tamanho sugerido para este computador (Recomendado); sim, mas quero escolher o tamanho na tela do app; agora não (dá para instalar depois pelo botão de Busca com IA, na barra de ícones à esquerda). Se a resposta for a primeira, na etapa "Aplicar" rode `"<caminho>\ai-ecosystem-hook.exe" configuracao instalar-busca sugerido`; o app aberto começa o download sozinho e mostra o progresso no botão de Busca com IA. Se for a segunda, diga onde escolher (botão de Busca com IA ou Configurações > Busca com IA). Nunca baixe o modelo por conta própria pelo terminal.
23. **Assistentes de IA de linha de comando (CLI)**: antes de perguntar, explique: "Uma CLI é um programa sem janela que o app usa por trás, como um ajudante invisível. Com a CLI do Claude (Claude Code) ou a do Antigravity (da Google, que usa o Gemini), a busca do app pode pedir a resposta para essas IAs mais fortes da sua conta, em vez da IA pequena do computador. Você continua vendo e aprovando tudo pelo app; elas não mexem em nada sozinhas. Elas usam a sua conta e o seu plano nessas empresas, e o texto da busca vai para elas." Depois pergunte quais instalar. Opções: as duas; só a do Claude (Claude Code); só a do Antigravity; nenhuma por enquanto. Recomendação: as que o usuário já tem conta (detecte com `claude --version` e `agy --version`; uma CLI já instalada não precisa ser instalada de novo, diga isso). Para instalar, mostre o comando ou a página oficial de cada uma (Claude Code: instalador oficial da Anthropic em claude.ai; Antigravity: instalador oficial da Google em antigravity.google), explique em uma linha o que ele faz e **só rode com o sim explícito**; o login de cada uma é feito pela própria pessoa, no navegador. Diga também que, no app, dá para guardar mais de uma chave do Claude Code (gerada com `claude setup-token`) em Configurações > Busca com IA, cifrada no Environment Keys, e trocar a chave em uso à mão; a IA nunca pede nem vê essas chaves.

## Aplicar

Depois do "Confirmar e aplicar":

1. **CLAUDE.md** (se Claude Code foi escolhido e a pergunta 3 não foi "não mexer") e **GEMINI.md** (se Antigravity foi escolhido): grave uma seção por assunto respondido, curta e no idioma da pergunta 2, no estilo de um arquivo enxuto (ele é lido a cada chamada, inclusive pelos subagentes). Em arquivo existente, mude só as seções destes assuntos e preserve o resto, inclusive os blocos entre marcadores (`<!-- ai-ecosystem... -->`). Em arquivo novo, siga o esqueleto da skill `configurar-ai-ecosystem` (seção "CLAUDE.md do cofre"). O `GEMINI.md` leva as mesmas regras, com o título `# GEMINI.md — <cofre>`.
   - **AGENTS.md** (se Grok Build foi escolhido): o Grok Build já lê o `CLAUDE.md` da raiz como regra do projeto, então só grave o `AGENTS.md` quando o Claude Code **não** foi escolhido (assim as regras não entram duas vezes). Ele leva as mesmas regras, com o título `# AGENTS.md — <cofre>`, e uma linha a mais: no Grok Build as tools do app são chamadas pela tool `CallMcpTool` (`server` com o identificador do servidor `ai-ecosystem`, `tool_name` com o nome da tool); onde as regras falam em `ToolSearch` ou em `mcp__<servidor>__<tool>`, vale o `CallMcpTool`.
   - **Grok Build e os hooks**: os hooks do app para o Grok Build ficam em `~/.cursor/hooks.json` (pasta pessoal) e são instalados na tela Configurações > Agentes do app; valem em qualquer pasta, sem confiar no workspace. Os hooks de projeto (`.claude/settings*.json` e `.cursor/hooks.json` do cofre) só rodam no Grok Build depois que a pessoa confia na pasta (Workspace Trust, no aviso que o Grok Build mostra ao abrir o cofre): diga isso em uma linha se o Grok Build foi escolhido.
2. Crie as pastas aprovadas na pergunta 10, se houver. Se a pergunta 22 pediu a instalação do tamanho sugerido, rode `"<caminho>\ai-ecosystem-hook.exe" configuracao instalar-busca sugerido` (o mesmo executável do passo 3) e avise que o download segue em segundo plano no app. Instale as CLIs aprovadas na pergunta 23, uma por vez, cada uma com o sim da pessoa.
3. **Desative o hook**: rode, uma única vez, o comando que o hook informou no contexto (`"<caminho>\ai-ecosystem-hook.exe" configuracao concluir`). Ele grava o marcador `.claude/ai-ecosystem-app/configurado.json` no cofre e remove o hook de configuração do Claude Code e do Antigravity. No Grok Build o hook de configuração fica instalado, mas deixa de agir assim que o marcador existe. Os únicos usos do terminal permitidos nesta skill são esse, o `configuracao instalar-busca` do passo 2 e os instaladores oficiais das CLIs aprovados na pergunta 23.
4. Termine dizendo o que ficou configurado e que os pedidos voltaram a funcionar. Configurações que vivem no app (pastas indexadas, modo dos logs, perfil, skills automáticas) são ajustadas na tela de configurações do app: diga ao usuário onde, se ele escolheu algo diferente do padrão.
