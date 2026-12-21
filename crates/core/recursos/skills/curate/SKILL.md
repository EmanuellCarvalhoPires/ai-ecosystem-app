---
name: curate
description: "Pede ao Curador do AI Ecosystem a prévia (dry-run) da consolidação das Skills aprendidas criadas pelo agente em skills guarda-chuva (umbrella-building), sem mudar nada até o usuário aplicar no app. Use quando o usuário disser /curate, 'consolida as skills', 'junta as skills parecidas' ou 'organiza as skills aprendidas'."
---

# /curate — prévia da consolidação de Skills aprendidas

O **Curador** do app AI Ecosystem cuida do ciclo de vida das Skills aprendidas. A Fase 1 (sem LLM) roda sozinha: marca como obsoleta a skill do agente parada há 14 dias e arquiva em `.archive/` (recuperável) a obsoleta parada há 30. A **Fase 2**, que este comando pede, agrupa skills estreitas que tratam do mesmo assunto numa skill guarda-chuva.

## Como pedir

Chame a tool do índice do app com `tools_run`:

```json
{"id": "skill_curate", "args": {}}
```

- Sem argumentos: consolida as skills globais (Cofre).
- `repo`: caminho absoluto de um Repositório, para consolidar as skills dele.

A tool só gera a **prévia** (dry-run): o app manda o inventário para uma CLI oficial (Claude Code ou Antigravity, pela fila de contas da aba Worker & Contas), valida o JSON e guarda o plano. Nenhuma skill muda. Responda ao usuário em uma linha ("Pedi ao Curador a prévia da consolidação; ela aparece no sino e em Aprendizado > Skills & Curador, onde você aplica ou descarta.") e siga a conversa.

## O que o Curador respeita

- Só entram skills criadas pelo agente ou adotadas pelo usuário. Skills manuais, as do `/learn`, as fixadas e as travadas ficam de fora.
- Toda skill absorvida exige `absorbed_into` (a guarda-chuva que a absorve); sem isso, ela não é arquivada.
- O pacote das absorvidas vai para dentro da guarda-chuva: o SKILL.md original em `references/<absorvida>.md` e as pastas `references/`, `templates/`, `scripts/` e `assets/` em `<pasta>/<absorvida>/`.
- Aplicar é sempre do usuário, no app. Tudo entra no Registro de mutações e a rodada inteira pode ser desfeita em **Aprendizado > Histórico & Rollback**.
- Se todas as contas da fila falharem, o sino avisa e nada muda.

## Regras

- Não consolide skills por conta própria com `skill_manage`: use esta tool e deixe o usuário aplicar.
- Não repita `skill_curate` enquanto uma prévia estiver em andamento.
