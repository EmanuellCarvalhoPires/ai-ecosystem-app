# 0018 - Hook de configuração inicial (bloqueador)

Situação: aceita (AIE-55, 27/11/2026).

## Contexto

O app depende de regras no `CLAUDE.md` e no `GEMINI.md` do cofre (busca pelas tools do app, moldes, segredos por placeholder, logs, Kanban etc.). Num cofre novo essas regras não existem, e a IA trabalha sem elas até alguém lembrar de rodar a skill `configurar-ai-ecosystem`. O usuário pediu um hook que **obrigue** a configuração na primeira inicialização do app num cofre.

A regra 7 do `CLAUDE.md` do repositório diz que hooks só avisam. Este ADR registra a única exceção.

## Decisão

- **Marcador:** `<cofre>/.claude/ai-ecosystem-app/configurado.json`. Com ele, o hook libera tudo e o app remove o hook a cada início.
- **Instalação automática:** ao iniciar com um cofre configurado (e logo depois de configurar o app), `configuracao_inicial::preparar` grava o questionário em `<cofre>/.claude/skills/configurar-ai-ecosystem/configuracao-inicial.md` e registra o hook se o marcador não existir. Não duplica entradas; com o marcador, só remove.
- **Claude Code:** `UserPromptSubmit` no `.claude/settings.local.json` do cofre, comando `ai-ecosystem-hook claude configuracao`. Sem marcador, o pedido recebe `{"decision": "block", "reason": ...}` (o prompt é descartado e o usuário lê a razão). O pedido que fala em configurar (`/configurar-ai-ecosystem`, "configurar", "configuração", "setup") passa com `additionalContext` mandando a IA seguir a skill e o questionário, e grava `configuracao-em-andamento.json`; daí em diante as respostas passam, sempre com o lembrete.
- **Antigravity:** `PreInvocation` numa chave própria (`ai-ecosystem-configuracao-inicial`) do `~/.gemini/config/hooks.json`, comando `ai-ecosystem-hook antigravity configuracao`, só quando um `workspacePaths` é o cofre. Bloqueio real: `injectSteps` com `errorMessage` e `"terminationBehavior": "terminate"` (o modelo não é chamado). Liberado, injeta o lembrete como `systemMessage` só na primeira invocação do turno (`invocationNum` ≤ 1). A chave é separada porque `instalar_hook_antigravity` regrava a chave `ai-ecosystem` inteira. Só é instalado se a pasta `~/.gemini` existir.
- **Fim:** a IA roda `ai-ecosystem-hook configuracao concluir`, que grava o marcador, apaga o andamento e remove os dois hooks (com backup). `configuracao ativar` apaga o marcador e reinstala; `configuracao situacao` mostra o estado.
- **Falha aberta:** entrada inválida, app sem configuração, `cwd` fora do cofre, pânico ou 5 s sem decisão: o hook libera o pedido.
- **Questionário:** embutido no app (`crates/core/recursos/configuracao-inicial.md`) e gravado ao lado do `SKILL.md`. O `SKILL.md` em si é do plugin `obsidian-ai-ecosystem` (que o regrava a cada início do Obsidian), por isso o texto longo fica num arquivo que o plugin não toca e o hook aponta direto para ele.

## Consequências

- Um cofre já configurado antes desta versão é barrado uma vez, até a IA concluir o questionário (ou até alguém gravar o marcador).
- O pedido que destrava é detectado por palavra-chave; um pedido qualquer que contenha "configurar" também destrava, mas a IA recebe a ordem de conduzir o questionário antes de atender qualquer outra coisa.
- Nenhuma permissão do Claude Code é alterada: só a entrada do hook.
