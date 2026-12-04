# ADR 0005 - Log Manager (`ai-log-manager`)

Data: 15/11/2026. Marco: M5.

## Contexto

Com o Vault Search (M2), o Environment Keys (M3) e os plugins filhos Telegram e Git Tools (M4) em operação, falta portar o **AI Log Manager** (`obsidian-ai-log-manager`, TypeScript v0.4.0), responsável por criar e atualizar automaticamente uma nota Markdown de log por conversa do Claude Code e do Antigravity no cofre do Obsidian. Diferentemente dos demais módulos, o fluxo essencial do Log Manager independe de chamadas MCP dos agentes: o trabalho é reativo (hooks de encerramento de turno/sessão e observação de arquivos em segundo plano). O comportamento consolidado em `obsidian-ai-log-manager` permanece como oráculo de formato, redação, título, entidades e adoção de notas.

## Decisão

- **Módulo nativo `ai-log-manager` sem tools (`crates/logs`, biblioteca `ai_ecosystem_logs`)**:
  - `ModuloLogs` implementa `ModuloNativo` (`FabricaLogs` / `AlcaLogs`), com `tools()` retornando lista vazia; chamadas eventuais via `chamar()` retornam erro explícito informando que os logs são gerados automaticamente.
  - Em `ModuloLogs::oculta_tools_do_plugin()`, retorna `true`. O `Porteiro` (`sincronizar_ocultacao`) oculta as tools `logs_*` do catálogo federado **somente quando a rota está em `servico`**, e volta a exibi-las em `plugin` e `sombra`.
- **Três rotas de operação**:
  - `plugin`: o módulo não inicia thread de trabalho nem observador; o Obsidian segue responsável.
  - `sombra`: grava notas espelho apenas em `<pasta_dados>\logs-sombra` usando `logs\checkpoints-sombra.json` (sem importar o `checkpoints.json` do plugin). Após gerar/atualizar uma nota, `sombra::comparar_com_cofre` compara as seções `## dd/MM/yyyy - HH:mm` em comum (`título`, `**Solicitação:**` e `**Resposta:**`, unificando `**Resposta (continuação):**`) com a nota correspondente no cofre (localizada via `adocao::procurar_por_sessao`) e registra divergências no `RegistroUso` / Inspector (texto redigido e truncado em 2000 caracteres).
  - `servico`: escritor único no cofre (`pasta_cofre`), usando `logs\checkpoints.json`. Apenas na primeira abertura em `servico` (quando `logs\checkpoints.json` ainda não existe), importa `.obsidian/plugins/ai-log-manager/checkpoints.json` em modo somente leitura, sem alterar o arquivo original do plugin. Nos checkpoints reais do plugin, validou-se que `nota_log` já é caminho relativo à raiz do cofre com extensão `.md` e separador `/`, sem barra inicial (`20/20` na amostra).
- **Hooks do Claude Code e `spool` sem prompt**:
  - A integração em `crates/core` (`integracao`) instala apenas os hooks `Stop` e `SessionEnd` em `~\.claude\settings.json` executando `"<exe>" claude log` (`ai-ecosystem-hook`, `crates/hook`), com backup prévio e remoção do hook antigo do plugin (`ai-log-manager-hook`).
  - O subcomando `claude log` tem timeout failsafe de 2s, nunca copia o campo `prompt` e grava um `EventoSpool` JSON atômico (`<pasta_dados>\logs\spool\<15 dígitos>-<3 bytes hex>.json`, via `crates/core::spool` e `pastas::gravar_atomico`), saindo com código `0`. Entradas ilegíveis ou com mais de 3 dias são descartadas no consumo.
- **Antigravity sem hook (observação de arquivos)**:
  - O leitor do Antigravity (`antigravity_sync`, `antigravity_transcript`, `antigravity_banco`, `antigravity`) varre `~\.gemini\{antigravity,antigravity-cli,antigravity-ide}`: usa `conversation_summaries.db` (somente leitura) para pular conversas aninhadas e obter título/workspaces, dá preferência a `brain\<id>\.system_generated\logs\transcript_full.jsonl` e usa `conversations\<id>.db` (somente leitura com `rusqlite` e protobuf próprio em `protobuf.rs`) como reserva de passos e de metadados de workspace (`ler_workspace_do_blob`).
- **Observador e thread de trabalho (`ObservadorLogs` e `Motor`)**:
  - O `ObservadorLogs` (`notify`) monitora recursivamente `~\.claude\projects` e `brain`, e não recursivamente `conversations` e `logs\spool`, coalescendo eventos por `debounce_segundos` (padrão `4` s) com retentativa a cada 10 s para pastas ainda ausentes.
  - A thread `ai-logs-trabalho` consome `Reconciliar`, `Spool`, `Transcript`, `Antigravity` e verifica a cada 60 s se há turnos incompletos parados há mais de 5 minutos (`INTERVALO_TURNO_PARADO`). A reconciliação inicial percorre apenas transcripts alterados nos últimos `reconciliar_ultimos_dias` (padrão `7` dias).
- **Um único log por sessão, forks e subagentes**:
  - Sessões existentes são adotadas por busca de `sessao` no frontmatter (`adocao::procurar_por_sessao`).
  - Forks novos (identificados por `pai_do_fork` em `ids_sessao`) viram subnotas em `Forks/` vinculadas à nota raiz; forks antigos que já tinham `nota_log` registrada fora de `Forks/` continuam no mesmo arquivo.
  - Subagentes concluídos (`finished == true` em `agent-*.meta.json`) geram subnotas em `Subagentes/` via `subnotas::sincronizar_subagentes`.
- **Filtro de sessões não interativas (`classificar::eh_nao_interativa`)**:
  - Avaliado nesta ordem: (1) `sessions\*.json` com `kind` informado diferente de `"interactive"` → ignora; (2) `entrypoint` começando por `"sdk"` → ignora; (3) `turnOrigin` igual a `"sdk"` ou `"scheduled"` → ignora; (4) `turnOrigin` igual a `"human"` ou `entrypoint` igual a `"claude-desktop"` → interativa; (5) `promptSource` igual a `"sdk"` → ignora; (6) valores ausentes ou desconhecidos → interativa.
  - **Descoberta nos dados reais:** o Claude Desktop real emite `"entrypoint": "claude-desktop"`, `"promptSource": "sdk"` e `"turnOrigin": "human"` em sessões humanas (185/200 transcripts recentes e 393/558 notas em `Knowledge/Logs`); a precedência do item (4) sobre o item (5) garante que sessões interativas do Claude Desktop sejam registradas normalmente enquanto `sdk-cli`, `turnOrigin: "sdk"` e sessões `scheduled` são ignoradas.
- **Ligação com projetos e entidades sem tools**:
  - `RastreadorProjetos` lê notas `dev/projeto` do cofre (cache de 10 s), ligando sessões pelo `cwd` (`**Clone local:**`, cofre ou `pastas_acompanhadas`) e, na criação da nota, pelo primeiro projeto citado no texto (`primeiro_projeto_no_texto`). `entidades::extrair` extrai `tickets_citados` (filtrados por `[[Prefixos de Projetos Jira]]` em cache de 60 s), `prs_citados` e `projetos_citados`. Todo texto passa pelo `redator` local e externo antes da gravação atômica.
- **Configuração e interface**:
  - `config.json` ganha a chave `logs` (`ConfigLogs`: `modo` `ativo`/`observar`, `observar_arquivos`, `debounce_segundos`, `pastas_acompanhadas`, `raiz_projetos`, `pasta_logs_projeto`, `pasta_claude`, `reconciliar_ultimos_dias`).
  - A aba **Logs** em Configurações (`SecaoLogs`) exibe estado, contagens, pasta de saída, situação dos hooks do Claude Code (Instalar/Remover), botão **Reconciliar agora** e edição de `ConfigLogs`.

## Consequências e limites

- O módulo não depende de Node nem do Obsidian para gravar logs; `rusqlite` e `notify` rodam nativamente no processo do app.
- Em `servico`, nenhum agente precisa chamar tools `logs_*` para criar ou atualizar notas de sessão.
- **Fora do escopo do M5:** registro manual de decisões/fatos via tool (`logs_add_fact` / `logs_set` / `logs_rename` / `logs_link_project`), remoção automática do plugin no Obsidian e remoção do hook de log antes de a rota `servico` estar validada.
- **Testes reais (`crates/logs/tests/reais.rs`)**: todos marcados com `#[ignore]` e estritamente somente leitura no cofre real, `~\.claude` e `~\.gemini`, gravando apenas em pastas temporárias (`tempfile`) e imprimindo só contagens, hashes e booleanos; rodam com `cargo test -p ai-ecosystem-logs --test reais -- --ignored --nocapture`.

## Como usar

1. Compile o app (incluindo `ai-ecosystem-hook.exe`). Em **Configurações > Logs**, instale os hooks do Claude Code (`Stop` e `SessionEnd`), revise `pastas_acompanhadas` e demais parâmetros de `ConfigLogs`.
2. Para validar paridade sem tocar no cofre, coloque `ai-log-manager` em `sombra` em **Configurações > Rotas**, mantendo o plugin ligado no Obsidian; o app grava em `<pasta_dados>\logs-sombra` e aponta diferenças no Inspector.
3. Para assumir a escrita definitiva, mude a rota de `ai-log-manager` para `servico` e **desligue o plugin AI Log Manager no Obsidian**, para não haver dois escritores concorrentes no cofre nem conflito de `checkpoints.json`.

## Como voltar atrás

Volte a rota de `ai-log-manager` para `plugin` (ou `sombra`) e religue o plugin `AI Log Manager` no Obsidian. Caso queira restaurar os hooks anteriores em `~\.claude\settings.json`, remova os hooks do app pela aba **Logs** ou restaure a cópia de `backups\`. O `checkpoints.json` original do plugin no cofre nunca é alterado pelo app; os arquivos do app ficam isolados em `<pasta_dados>\logs\` (`checkpoints.json`, `checkpoints-sombra.json`, `spool\`) e `<pasta_dados>\logs-sombra\` e podem ser apagados sem afetar o cofre.
