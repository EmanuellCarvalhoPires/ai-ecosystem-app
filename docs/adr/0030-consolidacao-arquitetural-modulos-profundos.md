# ADR 0030 - Consolidação arquitetural em módulos profundos (proteção, host de módulos opcionais e aposentadoria de rotas legadas)

Data: 05/12/2026. Situação: **implementada** (todos os 9 candidatos #1–#9 implementados em `ai-ecosystem-app` em 05/12/2026; nota: `ditado.rs` e `graphify.rs` permanecem ativos no Core até que o repositório irmão `ai-ecosystem-modulos` forneça seus executáveis nesta máquina). Origem: revisão arquitetural `/improve-codebase-architecture` sobre o repositório `ai-ecosystem-app` (v0.2.1) e rodadas de decisão (*grilling*) dos 9 candidatos de aprofundamento. Complementa os ADRs 0003, 0009, 0011, 0014, 0028 e 0029.

## Contexto

Após a extração inicial dos módulos opcionais (ADR 0028), a entrada do Git nativo (ADR 0009) e do Grok Build como terceiro agente (ADR 0029), a revisão da base identificou três decisões estruturais com alto custo de reversão e impacto direto no Princípio I (Zero-knowledge) e na fronteira de módulos opcionais, além de seis aprofundamentos táticos coordenados.

## Decisões estruturais

### 1. Módulo único de proteção de credenciais e redação em `crates/core`
- Unificar a guarda de **Arquivo sensível** (`.env*`, `segredos.enc`, `.ssh`, `.gnupg`, `.aws`, `.azure`, `.kube`, `.docker`, `.password-store`, `.credentials*`, `.deploy-target`, `<config_dir>/plugins/*/data.json` e extensões de chave) em um único módulo profundo em `crates/core`, aplicado obrigatoriamente em `index`, `git`, `vault` e `modulos_opcionais`. `data.json` fora de `plugins/` não é bloqueado.
- Unificar a redação de segredos em `crates/core` usando apenas `regex` puro (removendo `fancy_regex` de `crates/logs` e a dependência de `crates/relatorio` e `src-tauri/construcao.rs` sobre `crates/logs`), na ordem fixa: **(1) proteger placeholders `{{...}}` → (2) redigir valores reais do cofre → (3) aplicar regexes de padrões conhecidos → (4) restaurar placeholders**.
- Padronizar a marca de substituição em `[REDIGIDO]` para busca, logs e build, aceitando marca parametrizável na interface para `crates/relatorio` preservar `[SEGREDO]` (conforme o `LEIA-ME` do `.zip` exportado) e mantendo em `crates/relatorio` apenas o mascaramento de PII (URLs, e-mails, caminhos de usuário, frases).
- Eliminar o `static RwLock` global (`core::redacao::REDATOR`) em favor da injeção do adapter de valores do cofre no seam do módulo de proteção (via `ServicosCompartilhados` em produção e injeção direta nos testes em paralelo, eliminando `TRINCO`).

### 2. `HostModulos` persistente com 9 capacidades e seam único de UI
- Substituir o spawn-por-chamada em `crates/core/src/modulos_opcionais.rs` por um `HostModulos` profundo com sessões persistentes por módulo instalado (respeitando `inicio: "abertura" | "demanda"`, reinício automático em queda e encerramento limpo no shutdown/desinstalação/atualização).
- Trocar o timeout fixo de 8 s (`ESPERA_LINHA`) por timeout configurável por chamada, com suporte a notificações JSON-RPC assíncronas (progresso/eventos) e cancelamento para operações longas (ex.: IA local, atualização de grafo).
- Ligar todas as 9 capacidades declaradas no `modulo-sdk` via adapters injetados no Core, roteando `core/mcp_chamar_tool` pelo `Porteiro` real (políticas, aprovação, Inspector e resolução de segredos com resposta redigida).
- Remover os ~41 comandos pass-through em `src-tauri` (`moldes.rs`, `busca.rs`, `sticky_notes.rs`, `busca_interface.rs`), os módulos mortos (`src-tauri/src/busca_ecossistema.rs` e `ui/src/casca/carregadorModuloUi.ts`), concluir a extração restante de `ditado.rs`/`graphify.rs` e a limpeza de `EXPOSTAS_PADRAO`, mantendo um único seam `modulo_ui_comando` + evento `modulos-mudaram` consumido por um Armazém de Módulos Opcionais reativo na UI.

### 3. Aposentadoria definitiva de `Rotas`, `Destino`, `Sombra` e `AlvoMcp::Obsidian`
- Remover `crates/core/src/rotas.rs`, `crates/logs/src/sombra.rs`, os 5 métodos legados de `ModuloNativo` (`tools_assumidas`, `oculta_tools_do_plugin`, `modulos_do_plugin_ocultos`, `rota_mudou`, `comparar_na_sombra`), os comandos/consultas de `diferencas` e `rotas`, os guardas no-op (`verificar_rota`), os tipos `"plugin" | "sombra"` da UI, `AlvoMcp::Obsidian`, `apontar_para_obsidian`, `ler_tokens_plugin` e `PORTA_PLUGIN_PADRAO`.
- Garantir retrocompatibilidade silenciosa em disco para quem atualiza da v0.2.x: `config.json` ignora `porta_plugin` se presente, `modulos.json` deixa de ser lido/gravado e a tabela `diferencas` de bancos `uso.sqlite` existentes não é tocada (apenas não é mais criada nem consultada).

## Alternativas descartadas

- **Manter marcas separadas `[REDIGIDO]` / `[REDACTED]`:** rejeitado; os plugins do Obsidian que impunham `[REDACTED]` em logs foram descontinuados (ADRs 0009/0028) e a Constituição VI padroniza PT-BR.
- **Timeout fixo maior (60 s) ou polling manual em `HostModulos`:** rejeitado; inferência local e atualização de grafo precisam de cancelamento e feedback de progresso sem falhar arbitrariamente.
- **Migração destrutiva de `modulos.json`/`uso.sqlite` no upgrade:** rejeitada por adicionar risco sem benefício prático; ignorar silenciosamente mantém upgrade seguro.
- **Manter `apontar_para_obsidian` como rollback:** rejeitado por contradizer os ADRs 0009 e 0028 (plugins do Obsidian definitivamente fora de uso).

## Consequências e demais aprofundamentos acordados na mesma revisão

Além das três decisões estruturais acima, a revisão fechou o plano para seis aprofundamentos coordenados (sem necessidade de ADR próprio por serem refatorações internas reversíveis):

| # | Aprofundamento | Escopo acordado |
|---|---|---|
| 4 | **Sessão de Documento (`ui/src/editor/salvamento.ts`)** | Módulo independente de React/CodeMirror cobrindo `EditorNota`, `EditorTexto` e `TelaCanvas` (deixando `sticky-notes` de fora pelo ADR 0028), com adapter de armazenamento + timers injetáveis e testes comportamentais em Vitest Node (*replace, don't layer*). |
| 5 | **Agentes, Hooks e Sessões (`core`, `hook`, `logs`)** | Descritor único em `core::agentes`, adapter de protocolo stdin/stdout por agente em `crates/hook`, remoção do código TOML morto em `integracao.rs`, e unificação de Claude/Antigravity/Grok sob `FontesSessoes` (sem `*_grok` nem `eh_grok`). |
| 6 | **Git Nativo (`CoordenadorGit` + Git Workspace)** | Mover `EstadoGit`, fábrica de `ExecutorGit` e agendador de sync de `src-tauri/src/git.rs` para `CoordenadorGit` em `crates/git`; transformar `apiGit.ts` em adapter privado sob um módulo Git Workspace com erro único, teardown dos 4 listeners e decomposição de `GerenciarGit.tsx`. |
| 7 | **Chat Lateral (`core::chat_lateral`)** | Mover as 1.122 linhas de orquestração de `src-tauri/src/chat_lateral.rs` para `crates/core::chat_lateral` (estado de instância sem `OnceLock`, reuso de frontmatter, correção do `try_lock()`, adapter `ExecutorCli` injetável). |
| 8 | **Armazém Reativo e Seam IPC (`ui/src/estado`, `ui/src/transporte`)** | Promover `armazem.ts` para o Core com `useArmazem` + `useEventoTauri` (re-export temporário em `sticky-notes/`) e criar seam IPC enxuto (`chamarComando`, erro único, guarda leve para `ui/comando`, adapter fake em Vitest) sem biblioteca pesada de schema. |
| 9 | **Casca e Invariantes (`lib.rs`, `kanban.rs`, `Casca.tsx`)** | Mover validadores de config para `core::config`, puxar ~550 linhas de helpers/anexos/Jira para `crates/kanban`, agrupar `Alca*` em `AlcasModulos`, fatiar `lib.rs` em adapters por domínio, aprofundar `estadoCasca`, extrair `AgregadorSino` e consolidar `EdicaoTicket`/`CamposTicket`. |
