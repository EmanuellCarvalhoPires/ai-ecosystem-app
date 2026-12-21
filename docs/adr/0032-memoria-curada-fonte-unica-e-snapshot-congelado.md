# 0032 — Memória curada no Cofre como Fonte Única da Verdade e Snapshot congelado no SessionStart

Decidimos adotar a **Memória curada** armazenada em Markdown no Cofre como **fonte única da verdade** entre Antigravity, Claude Code, Codex e Grok Build, organizada em três níveis com orçamento configurável de caracteres: `Knowledge/Memoria/USER.md` (~1.500 chars), `Knowledge/Memoria/MEMORY.md` (~2.200 chars) e `Projetos/<Projeto>/MEMORY.md` (~2.200 chars, com fallback sob demanda em `Knowledge/Memoria/Repos/<slug>.md` para qualquer **Repositório** sem **Projeto** cadastrado). O hook `SessionStart` injeta esses arquivos uma única vez como **Snapshot congelado**, substituindo a injeção legada de 30.000 chars da pasta `Sobre mim` (migrando apenas `Perfil para o Claude/` e `Sobre mim.md`, sem tocar em `Anotações Pessoais/` nem `Dados Pessoais/`).

## Considered Options

- **Manter a injeção antiga de `Sobre mim` (30k chars) somada à nova memória:** descartado pelo desperdício de janela de contexto e sobreposição com `USER.md`.
- **Coexistir com Auto Memory do Claude Code e `~/.codex/memories/`:** descartado porque gera memórias divergentes entre harnesses e contradições no contexto.
- **Injetar memória atualizada a cada turno no `PreInvocation`:** descartado porque invalida o *prompt prefix cache* em toda chamada de modelo.

## Consequences

- Alterações na **Memória curada** durante uma sessão são persistidas imediatamente no disco, mas só aparecem no prompt a partir da próxima sessão (ou compactação), mantendo o cache de prompt estável.
- O app oferece um controle explícito (botão/toggle com backup prévio) para desativar o Auto Memory nativo do Claude Code (`autoMemoryEnabled: false`) e orientar o Codex via `AGENTS.md`, sem alterar configurações dos agentes silenciosamente.
- Mutações autônomas são gravadas direto com notificação no sino e **Registro de mutações** para rollback em 1 clique; exclusões/remoções destrutivas originadas do **Revisor em segundo plano** vão obrigatoriamente para aprovação na `TelaAprovacoes`.
