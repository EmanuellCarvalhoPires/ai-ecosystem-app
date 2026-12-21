# Issue Tracker — AI Ecosystem App

Issues, especificações e tickets deste repositório vivem no quadro Kanban do projeto dentro do Cofre:

- **Quadro:** `Projetos/AI Ecosystem - App/AI Ecosystem - App - Kanban.md`
- **Acesso:** exclusivamente via tools MCP `kanban_*` do servidor `environment-variables` / `AI-Ecosystem` (`kanban_list_boards`, `kanban_get_board`, `kanban_get_column`, `kanban_get_ticket`, `kanban_create_ticket`, `kanban_update_ticket`, `kanban_add_comment`, `kanban_manage_checklist`).
- **Colunas (na ordem do fluxo):** `Backlog` → `Melhorias` / `Correção` → `Selecionado p/ Des.` → `Em Andamento` → `Concluído`.

## Operações padrão

- **Criar spec ou ticket:** `kanban_create_ticket` em `Projetos/AI Ecosystem - App/AI Ecosystem - App - Kanban.md`, usando a coluna combinada (`Selecionado p/ Des.` ou `Backlog`), `labels` conforme `docs/agents/triage-labels.md` (ex.: `ready-for-agent`) e restrições imutáveis no campo `context_rules`.
- **Arestas de bloqueio:** o Kanban não tem relação nativa de bloqueio entre cards; declare bloqueios na seção `## Blocked by` do corpo do ticket usando a chave e o título completos do ticket bloqueador (ex.: `- AIE-240: Título do ticket`).
- **Parent / Sub-tickets:** referencie o ticket-mãe (spec) na seção `## Parent` do corpo dos tickets filhos; nunca feche nem edite o ticket-mãe ao criar filhos.
- **Execução:** siga sempre a skill `trabalhar-com-kanban` (ler por completo inclusive `context_rules`, mover para `Em Andamento` ao iniciar, comentar `O que foi implementado:` e mover para `Concluído` ao terminar).
