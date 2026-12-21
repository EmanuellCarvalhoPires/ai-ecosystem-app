---
name: refine
description: "Pede ao Revisor em segundo plano do AI Ecosystem que revise agora a sessão atual (ou outra) e aplique aprendizados duráveis na Memória curada e nas Skills aprendidas, sem bloquear a conversa. Use quando o usuário disser /refine, 'revisa essa sessão', 'aprende com essa conversa' ou 'atualiza a memória com o que fizemos'."
---

# /refine — revisar a sessão em segundo plano

O **Revisor em segundo plano** do app AI Ecosystem lê um resumo compacto da sessão, compara com a Memória curada e as Skills aprendidas atuais e aplica só aprendizados duráveis. Quem roda é o app, numa CLI oficial (Claude Code ou Antigravity) sem tools de escrita: a conversa atual não espera.

## Como pedir

Chame a tool do índice do app com `tools_run`:

```json
{"id": "session_refine", "args": {}}
```

- Sem argumentos: revisa a sessão mais recente do agente que chamou.
- `session_id`: revisa uma sessão específica (o id do transcript).
- `agent`: `claude`, `antigravity`, `codex` ou `grok`, quando a sessão é de outro agente.

A resposta diz qual sessão entrou na fila. Responda ao usuário em uma linha ("Pedi ao Revisor para revisar esta sessão; o resultado aparece no sino do app.") e siga a conversa.

## O que acontece depois

- Adições e correções seguras são aplicadas sozinhas e ficam no Registro de mutações, com aviso no sino e desfazer em **Aprendizado > Histórico & Rollback**.
- Remoções e exclusões vão para a fila de **Aprovações** do app; nada é apagado sem o sim do usuário.
- Erros momentâneos (timeout, limite de uso) e afirmações negativas ("X não existe") nunca viram memória.
- Se todas as contas da fila estiverem sem cota, a sessão fica na fila e o sino avisa.

## Regras

- Não grave memória nem skill por conta própria para "adiantar" o Revisor: use `memory_mutate` ou `skill_manage` só quando o usuário pedir algo explícito.
- Não repita `session_refine` na mesma sessão sem nova atividade relevante.
