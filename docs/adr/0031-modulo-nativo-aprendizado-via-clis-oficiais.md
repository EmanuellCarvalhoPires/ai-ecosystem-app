# 0031 — Módulo nativo Aprendizado no Core com Revisor via CLIs oficiais em JSON estruturado

Decidimos implementar o motor de **Memória curada**, **Skills aprendidas**, **Revisor em segundo plano** e **Curador** como um **Módulo nativo** no Core do `ai-ecosystem-app` (`crates/aprendizado`), executando o raciocínio do **Revisor em segundo plano** e da consolidação do **Curador** exclusivamente por meio das CLIs oficiais já instaladas (`claude -p` e `agy -p`) em **passada única com saída JSON estruturada** (sem tools de escrita ou shell no subprocesso), escolhendo a conta/CLI em fila de prioridade configurável com fallback e alerta no sino de notificações do app caso todas falhem. O Rust valida orçamento, linter de forma, scan de segurança e grava atomicamente no **Registro de mutações**, enviando para a `TelaAprovacoes` apenas remoções/exclusões destrutivas vindas do background.

## Considered Options

- **Módulo opcional em `ai-ecosystem-modulos` (ADR 0028):** descartado porque o fluxo depende de acoplamento direto com `crates/hook`, `crates/logs`, `crates/scripts`, `AlcaNotificacoes`, `TelaAprovacoes` e `crates/core::clis`, tornando a fronteira JSON-RPC desnecessariamente pesada para um recurso central de uso diário entre agentes.
- **Agente/LLM local (`busca-ia-local` / `llama-server`):** descartado explicitamente pelo usuário — nenhum modelo ou agente local será usado.
- **API HTTP de nuvem paga separada:** descartada para evitar custo paralelo quando as CLIs oficiais das assinaturas já estão instaladas e integradas em `crates/core/src/clis.rs`.
- **CLI conectada ao MCP em múltiplos turnos com whitelist:** descartada em favor da passada única em JSON estruturado por menor consumo de tokens, menor latência e superfície de segurança mais rígida (o subprocesso não executa nenhuma tool de escrita).

## Consequences

- `crates/core/src/clis.rs` passa a suportar fila de prioridade com múltiplas contas/tokens: no Claude Code via `CLAUDE_CODE_OAUTH_TOKEN` por apelido no `segredos.enc`; no Antigravity via perfis/diretórios isolados ou mecanismo oficial suportado pela CLI `agy`, com fallback para a conta ativa padrão.
- Se todas as CLIs/contas da fila falharem (limite, ausência de CLI, erro de auth), o evento permanece pausado no spool sem perda e o app emite um alerta visível no sino de notificações.
- O app ganha uma tela dedicada **Aprendizado** com 4 abas: Memória, Skills & Curador, Histórico & Rollback (incluindo visão de jornada) e Worker & Contas.
