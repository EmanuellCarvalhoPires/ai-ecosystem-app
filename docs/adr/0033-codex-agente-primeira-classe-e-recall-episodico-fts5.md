# 0033 — Codex como agente de primeira classe, Recall episódico FTS5 dedicado e sincronização dupla de Skills aprendidas

Decidimos promover o OpenAI Codex a agente de primeira classe no Core (`TipoAgente::Codex`, cobrindo MCP, hooks `.codex/hooks.json`, skills em `~/.agents/skills/` e leitura de transcripts em `~/.codex/sessions/**/rollout-*.jsonl`), construir um índice SQLite FTS5 dedicado sobre mensagens estruturadas dos transcripts de todos os agentes para o **Recall episódico** (`session_search`) mantendo `Knowledge/Logs/` como visão humana, e adotar escopo duplo para **Skills aprendidas**: globais em `Knowledge/Skills Aprendidas/` (espelhadas atomicamente com marca de propriedade para `~/.gemini/config/skills/`, `~/.claude/skills/` e `~/.agents/skills/`) e por **Repositório** em `<repo>/.agents/skills/` (espelhadas em `<repo>/.claude/skills/`).

## Considered Options

- **Buscar apenas nas notas Markdown de `Knowledge/Logs/` via `indice-cofre.sqlite`:** descartado porque omite chamadas de ferramenta, mensagens intermediárias e não suporta navegação em janela (`scroll` em torno de uma mensagem) nem rebaixamento preciso de sessões automáticas/subagentes.
- **Manter `~/.agents/skills/` fora do Cofre como fonte única de skills globais:** descartado para preservar todas as **Skills aprendidas** dentro do Cofre (versionáveis, legíveis no editor do app e auditáveis junto à **Memória curada**).
- **Curador rodando consolidação LLM automaticamente toda semana:** descartado em favor de Fase 1 automática sem LLM (obsoleta em 14d, arquivada em `.archive/` em 30d, apenas sobre skills criadas pelo agente) e Fase 2 de consolidação *umbrella-building* via CLI apenas sob demanda/opt-in, evitando reestruturações inesperadas.

## Consequences

- Decisões tomadas no Claude Code, Antigravity, Codex ou Grok Build ficam pesquisáveis em milissegundos em qualquer outro harness com caps rígidos por linha (2.000 chars por mensagem / 1.500 chars em saídas de tool).
- Skills manuais (sem a marca de geração do app) nunca são sobrescritas, removidas nem tocadas pelo **Curador**, salvo adoção explícita.
