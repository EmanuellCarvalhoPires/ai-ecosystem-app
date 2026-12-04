---
name: configurar-ai-ecosystem
description: "Conduz a configuração inicial do AI Ecosystem num cofre de notas (Claude Code, Antigravity e Grok Build): detecta a estrutura e os módulos ativos, faz as perguntas uma por vez, gera ou atualiza CLAUDE.md / GEMINI.md / AGENTS.md e conclui a entrevista removendo o hook de bloqueio inicial."
---

# Configurar AI Ecosystem

Use esta skill quando o usuário pedir para configurar o AI Ecosystem no cofre (por exemplo `/configurar-ai-ecosystem`, "configurar o AI Ecosystem" ou "setup") ou quando o hook de configuração inicial barrar um pedido num cofre ainda não configurado.

## Fluxo obrigatório

1. **Leia o questionário completo do cofre** em `.claude/skills/configurar-ai-ecosystem/configuracao-inicial.md` (gravado pelo app AI Ecosystem). Ele é a fonte oficial das perguntas, da ordem, das recomendações e das etapas de aplicação.
2. **Detecte antes de perguntar:**
   - Verifique se `CLAUDE.md`, `GEMINI.md` e `AGENTS.md` existem na raiz do cofre.
   - Liste as pastas do cofre (`find` com `list: "folders"`), ignorando `.obsidian`, `.claude`, `.git` e `node_modules`.
   - Verifique as tools disponíveis no servidor MCP do AI Ecosystem (`search` com `tools: true` ou `tools_find`) para saber quais módulos estão ativos.
3. **Conduza uma pergunta por vez**, seguindo a ordem do `configuracao-inicial.md`, sempre com a opção recomendada primeiro e um motivo curto baseado no que foi detectado.
4. **Nunca peça nem grave segredos, senhas ou tokens.** Segredos entram apenas pela tela do Environment Keys no app; nas instruções e notas, use somente placeholders como `{{secret:NOME}}`.
5. **Confirme o resumo antes de gravar:** apresente o resumo de todas as escolhas e só aplique depois do sim explícito do usuário.

## Esqueleto do `CLAUDE.md` / `GEMINI.md` / `AGENTS.md`

Ao criar um arquivo de instruções do zero, mantenha o arquivo enxuto (ele é lido a cada chamada, inclusive por subagentes) com uma seção curta por tema escolhido:

- **Cabeçalho:** `# CLAUDE.md — <nome do cofre>` (ou `# GEMINI.md — <nome do cofre>` / `# AGENTS.md — <nome do cofre>`).
- **Mapa do cofre** (se aprovado): uma linha por pasta relevante, mantendo atualizado quando a estrutura mudar.
- **Uso do AI Ecosystem:** priorizar `search`, `find`, `get_section` e `tools_run` sobre busca direta no terminal; fallback para terminal apenas com o app fora do ar.
- **Regras dos módulos escolhidos:** Kanban, Moldes, Environment Keys (placeholders), Scripts/Skills, Perfil "Sobre mim", Logs, Sticky Notes/Foco, Fluxos automatizados, Desenvolvimento de código e Notificações nativas (`app_notificar` / `app_pedir_aprovacao`).
- **Para Grok Build (`AGENTS.md`):** registrar que as tools do app são chamadas via `CallMcpTool` no servidor `ai-ecosystem` e que hooks de projeto exigem Workspace Trust.

## Encerramento obrigatório

Depois de aplicar as alterações aprovadas, execute exatamente uma vez o comando de conclusão informado pelo hook:

```
"<caminho>\ai-ecosystem-hook.exe" configuracao concluir
```

Ele grava `.claude/ai-ecosystem-app/configurado.json` e remove o hook de bloqueio inicial. Avise o usuário que o cofre está configurado e os pedidos voltaram ao normal.
