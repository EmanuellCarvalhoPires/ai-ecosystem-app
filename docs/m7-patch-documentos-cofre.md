# Patch dos documentos do cofre — Marco M7

> **Nota:** este arquivo contém apenas o texto sugerido (**Antes** e **Depois**) para o usuário revisar e aplicar manualmente no cofre real `C:\Users\Pessoa\Documents\Cofre`. Nenhum arquivo do cofre foi modificado.

---

## 1. `C:\Users\Pessoa\Documents\Cofre\Projetos\AI Ecosystem - App\Plano de Desenvolvimento - AI Ecosystem 2.0.md`

### Antes (linhas 642–662, seção `## 10. Registro da implementação (preencher durante o trabalho)`)

```markdown
## 10. Registro da implementação (preencher durante o trabalho)

Diários de execução: `Planos\plano-m0-fundacao-execucao.md` e `Planos\plano-m1-porteiro-execucao.md`.

- Resultado da verificação das premissas da seção 4:
  - Transporte e autenticação do plugin: **confirmados** em 13/11 no código do plugin (Streamable HTTP em `POST /mcp`, só JSON, `Bearer` por cliente com SHA-256 no `data.json`; Claude Code registra em `~\.claude.json` com `type: http`, Antigravity em `~\.gemini\config\mcp_config.json` com `serverUrl`). O porteiro do M1 reproduz os dois.
  - Catálogo: **confirmado**. Cada módulo tem um `tools.db` (SQLite) em `<cofre>\.obsidian\plugins\<modulo>\`; o M1 lê esses bancos só para leitura.
  - Identificação da sessão: **não confirmada** para o Claude Code. O porteiro usa o `Mcp-Session-Id` que ele emite e, se vier, o cabeçalho `x-claude-code-session-id`. O agente vem do token próprio do app (`aie2_`, um por agente); o `clientInfo.name` só é repassado ao plugin.
  - Hooks do Antigravity: **confirmados** (detalhe na seção 4). Ainda falta o teste real: nomes dos argumentos de `grep_search` e `find_by_name`, se o `reason` de um `allow` chega ao modelo e o `cmd /c` com o caminho do executável entre aspas.
  - Cofre do Environment Keys e empacotamento dos plugins TypeScript: a verificar no M3 e no M4.
- Desvios do plano e motivo:
  - M0: `argon2` com a feature `std` (E0), porque o código do plano usava `OsRng`, que exige `getrandom`; sem dependência nova. A regra `.passo span` do `base.css` deixa o caminho do passo 1 menor e o número do passo pendente atenuado (só visual). Sem remoto no GitHub, então o CI do passo 7 não rodou.
  - M1: D1, o hook avisa em qualquer pasta, não só no cofre. Etapa 6 redespachada do zero depois de a sessão do Maestro cair no limite de uso. Na Etapa 7, nova tentativa quando o plugin dá 404 numa sessão guardada e lista de reserva também em erro HTTP. D2, o hook do Antigravity entrou no M1 (Etapas 14 a 17 do plano do M1), só em tools de leitura e no `PreInvocation`, porque `"decision": "allow"` em `run_command` aprovaria comandos de shell sem o usuário ver.
- Medições e resultados dos testes:
  - M0: 52 testes Rust e 13 do Vitest; app vivo após 8 s sem `servico.json` com pasta de dados vazia. Revisão aprovada sem erros.
  - M1 (Etapas 1 a 13, antes do Antigravity): 203 testes Rust (core 180, hook 19, app 4) e 21 do Vitest; fmt, clippy e build com código 0; fumaça do hook e do app ok. Revisão única aprovada sem erros; o ciclo de correção 1 (R1, `travar` recusa as aprovações pendentes) levou a 205 testes Rust e o travar caiu de 3,0 s para 1 ms.
  - M1 com o Antigravity (Etapas 14 a 17, 13/11): 224 testes Rust (core 189, hook 31, app 4) e 21 do Vitest, tudo com código 0; fumaça do hook do Antigravity ok (`allow` só em `grep_search`/`find_by_name`, nada em `run_command`, aviso de app fechado uma vez por conversa). Segunda revisão única aprovada sem erros. M1 concluído no working tree, sem commit.
- Pendências para o usuário:
  - Commit do M1 (o working tree tem tudo desde o commit `99e5158` do M0) e criação do repositório remoto, quando quiser.
  - Pela tela Configurações: apontar o Claude Code e o Antigravity para o app e instalar o hook dos dois; depois testar no Antigravity uma busca com `grep_search` dentro e fora do cofre e uma conversa com o app fechado.
  - Usar sempre tokens separados por agente (o app já emite um por agente; nunca copiar um token de um agente para o outro).
```

### Depois

```markdown
## 10. Registro da implementação (preencher durante o trabalho)

Diários de execução: `Planos\plano-m0-fundacao-execucao.md`, `Planos\plano-m1-porteiro-execucao.md`, e no repositório do app os documentos do M7 (`docs/adr/0007-kanban-e-templates.md`, `docs/m7-relatorio-oraculos.md`, `docs/m7-checklist-de-virada.md`).

- Resultado da verificação das premissas da seção 4:
  - Transporte e autenticação do plugin: **confirmados** em 13/11 no código do plugin (Streamable HTTP em `POST /mcp`, só JSON, `Bearer` por cliente com SHA-256 no `data.json`; Claude Code registra em `~\.claude.json` com `type: http`, Antigravity em `~\.gemini\config\mcp_config.json` com `serverUrl`). O porteiro do M1 reproduz os dois.
  - Catálogo: **confirmado**. Cada módulo tem um `tools.db` (SQLite) em `<cofre>\.obsidian\plugins\<modulo>\`; o M1 lê esses bancos só para leitura. No M7, constatou-se que `ai-templates\tools.db` guarda apenas as 25 entradas `template:*`; as 5 tools fixas foram exportadas diretamente de `templates-module.ts` (`buildTools`) para `crates/templates/src/tools.json`.
  - Identificação da sessão: **não confirmada** para o Claude Code. O porteiro usa o `Mcp-Session-Id` que ele emite e, se vier, o cabeçalho `x-claude-code-session-id`. O agente vem do token próprio do app (`aie2_`, um por agente); o `clientInfo.name` só é repassado ao plugin.
  - Hooks do Antigravity: **confirmados** (detalhe na seção 4). Ainda falta o teste real: nomes dos argumentos de `grep_search` e `find_by_name`, se o `reason` de um `allow` chega ao modelo e o `cmd /c` com o caminho do executável entre aspas.
  - Cofre do Environment Keys e empacotamento dos plugins TypeScript: confirmados nos marcos anteriores; no M7, a ponte `ExecutorTools` via `ai-vault` conectou as tools Jira de leitura do `ai-kanban`.
  - M7 (Kanban e Templates, 15–16/11):
    - **Confirmado:** `serde_yaml` + emissor próprio (`crates/core/src/yaml.rs`) atinge 81/81 semânticos contra o pacote `yaml` 2.x (apenas 1 diferença byte a byte em caso sintético por ordenação V8 da chave numérica `"123"`).
    - **Confirmado:** parsers, operações e tools de leitura do `ai-kanban` atingem paridade total contra o cofre real (`18` quadros, `52` tickets, `6` operações de escrita, `143` chamadas de leitura, `19/19` tools batendo com `tools.db`).
    - **Confirmado:** motor Liquid em Rust (`liquid-core` 0.26.11), carregamento de moldes e criação de notas do `ai-templates` atingem paridade total nos `25` moldes reais (`diferentes=0`, `renders_diferentes=0`, `variaveis_diferentes=0`, `5` tools fixas + `25` `template:*`).
    - **Desvio no TS identificado:** `obsidian-ai-templates/src/engine/filters/date.ts:29` usa `yield this.liquid.evalValue(...)` em `renderSync`, caindo em `YYYY-MM-DD`; o Rust respeita o formato da tag `{% now %}` e o runner Node do oráculo contorna via `evalValueSync`.
    - **Fora do plugin:** `quick capture` citado na Fase 1 não existe no `obsidian-ai-kanban` (pertence a plugin de terceiros Kanban Quick Capture) e ficou fora do M7.
- Desvios do plano e motivo:
  - M0: `argon2` com a feature `std` (E0), porque o código do plano usava `OsRng`, que exige `getrandom`; sem dependência nova. A regra `.passo span` do `base.css` deixa o caminho do passo 1 menor e o número do passo pendente atenuado (só visual). Sem remoto no GitHub, então o CI do passo 7 não rodou.
  - M1: D1, o hook avisa em qualquer pasta, não só no cofre. Etapa 6 redespachada do zero depois de a sessão do Maestro cair no limite de uso. Na Etapa 7, nova tentativa quando o plugin dá 404 numa sessão guardada e lista de reserva também em erro HTTP. D2, o hook do Antigravity entrou no M1 (Etapas 14 a 17 do plano do M1), só em tools de leitura e no `PreInvocation`, porque `"decision": "allow"` em `run_command` aprovaria comandos de shell sem o usuário ver.
  - M7 (concluído no working tree):
    - **Concorrência no Windows:** em `crates/core/src/escrita.rs`, a criação exclusiva de arquivo novo (`esperado == None`) passou a usar Win32 `MoveFileExW(src, dst, 0)` em `#[cfg(windows)]` (eliminando `os error 5` de `hard_link` + `remove_file` sob scan NTFS/Defender); `crates/core/src/pastas.rs` (`gravar_atomico`) ganhou retentativas curtas para `PermissionDenied` (`!destino.is_dir()`); e `crates/templates/src/notas.rs` (`consultar_entrada`/`garantir_pasta`) passou a retentar `PermissionDenied` transitório e só tratar entrada como arquivo quando confirmado `!meta.is_dir()`.
    - **Sombra:** `kanban_get_ticket` ficou fora da comparação automática (`comparar_na_sombra == false`) porque gera novos IDs de checklist/comentário a cada leitura; coberto pelo oráculo real.
    - **Catálogo dinâmico e aprovações em `ai-templates`:** `Porteiro` carrega nativas em `definir_nativos` (novos `template:<id>` criados via `create_template` aparecem no catálogo do `Porteiro` ao destravar); e `ToolCatalogo` não tem campo `aprovacao`, deixando moldes `overwrite` sujeitos às regras de `politicas.json`.
    - **Estado na UI e testes:** `ModuloTemplates::estado()` devolve contagem numérica em `"problemas"` e `src-tauri/src/lib.rs` preenche `{ nota, mensagem }` via `CarregadorDeMoldes` para a tela Configurações; `crates/kanban/tests/edicao_simultanea.rs` exercita `ferramentas::executar` sobre `ServicoKanban` por `ModuloKanban` encapsular `CofreNotas`; e literais `Config` em testes de `logs` e `scripts` foram atualizados para compilar `--workspace`.
- Medições e resultados dos testes:
  - M0: 52 testes Rust e 13 do Vitest; app vivo após 8 s sem `servico.json` com pasta de dados vazia. Revisão aprovada sem erros.
  - M1 (Etapas 1 a 13, antes do Antigravity): 203 testes Rust (core 180, hook 19, app 4) e 21 do Vitest; fmt, clippy e build com código 0; fumaça do hook e do app ok. Revisão única aprovada sem erros; o ciclo de correção 1 (R1, `travar` recusa as aprovações pendentes) levou a 205 testes Rust e o travar caiu de 3,0 s para 1 ms.
  - M1 com o Antigravity (Etapas 14 a 17, 13/11): 224 testes Rust (core 189, hook 31, app 4) e 21 do Vitest, tudo com código 0; fumaça do hook do Antigravity ok (`allow` só em `grep_search`/`find_by_name`, nada em `run_command`, aviso de app fechado uma vez por conversa). Segunda revisão única aprovada sem erros.
  - **M7 (working tree em 16/11):**
    - `cargo test --workspace`: **1581 passed; 0 failed; 28 ignored** (`app`: 23, `core`: 320 + 2 ign, `hook`: 47, `index`: 516 + 1 ign, `kanban`: 119 + 4 ign, `logs`: 118 + 5 ign, `plugins`: 83 + 2 ign, `scripts`: 105 + 8 ign, `templates`: 83 + 4 ign, `vault`: 167 + 2 ign).
    - `cargo test -p ai-ecosystem-templates --test concorrencia` (10 execuções seguidas, 20 rodadas concorrentes cada): **10/10 ok**.
    - Oráculos reais (`--ignored --nocapture`):
      - YAML (`core`): `oraculo_yaml_parsear` `total=81 diferencas=0`; `oraculo_yaml_emitir` `total=81 semanticamente_diferentes=0 bytes_diferentes=1` (apenas ordem V8 da chave `"123"`).
      - Kanban: `oraculo_parsers_cofre_real` `quadros=18 tickets=52 parse_diferentes=0 bytes_diferentes_quadro=0 bytes_diferentes_ticket=0`; `oraculo_operacoes` `ok=6 diferentes=0`; `oraculo_tools_leitura_cofre_real` `tools_comparadas=143 tools_diferentes=0`; `ids_batem_com_tools_db_real` `19/19` ok.
      - Templates: `oraculo_moldes_reais` `moldes=25 comparacoes=51 diferentes=0`; `oraculo_motor_moldes_reais` `arquivos_lidos=25 moldes=25 renders_diferentes=0 variaveis_diferentes=0 ts_now_bug_contornado=3`; `oraculo_notas_moldes_reais` `moldes=25 diferentes=0 ts_now_bug_contornado=2` (revalidado após correção de concorrência em `notas.rs`); `ids_batem_com_tools_db_real` `tools_fixas=5 templates_db=25 templates_modulo=25`.
    - Interface (`npm.cmd run lint`, `npm.cmd test`, `npm.cmd run build`): ESLint 0 erros, **50 passed** em 2 arquivos Vitest (`formatos.test.ts` 8, `validacao.test.ts` 42), Vite build ok.
    - `cargo clippy --workspace --all-targets -- -D warnings` e `cargo fmt --all -- --check`: código 0.
- Pendências para o usuário:
  - Executar a virada do M7 conforme `docs/m7-checklist-de-virada.md`: colocar `ai-kanban` e `ai-templates` em `sombra` por uma semana, conferir o Inspector, passar para `servico` e testar um dia com o Obsidian fechado (mantendo os plugins ligados no Obsidian como tela).
  - Aplicar o patch de `docs/m7-patch-documentos-cofre.md` neste arquivo e em `Referência - AI Ecosystem.md`.
  - Pendências futuras herdadas: `template_id` no filho do Telegram (`obsidian-telegram-ai-gateway`) e recarga dinâmica / aprovação por tool no `Porteiro` para novos moldes `overwrite`.
  - Commit no repositório `ai-ecosystem-app` (working tree atual sem commit) e criação de remoto, quando quiser.
```

---

## 2. `C:\Users\Pessoa\Documents\Cofre\Knowledge\Referências do Cofre\Referência - AI Ecosystem.md`

### Antes (linhas 47 e 55 da tabela de categorias)

```markdown
| `templates` ou `kind: template` | **AI Templates** | Moldes de notas em `Templates/AI/` (`create_note_from_template`, `preview_template`, moldes de logs, projetos, etc.) |
```

```markdown
| `kanban` | **AI Kanban** | Quadros estilo Trello e tickets com notas ricas, campos customizados, checklists e comentários (`kanban_list_boards`, `kanban_get_board`, `kanban_get_ticket`, `kanban_create_ticket`, `kanban_update_ticket`, `kanban_add_comment`, `kanban_manage_checklist`, `kanban_convert_card`) |
```

### Depois

```markdown
| `templates` ou `kind: template` | **AI Templates** *(também nativo no app: `ai-templates`, rotas `plugin` / `sombra` / `servico`)* | Moldes de notas em `Templates/AI/` (`list_templates`, `get_template_schema`, `create_note_from_template`, `preview_template`, `create_template`, `template:*` e moldes de logs, projetos, etc.) |
```

```markdown
| `kanban` | **AI Kanban** *(também nativo no app: `ai-kanban`, rotas `plugin` / `sombra` / `servico`)* | Quadros estilo Trello e tickets com notas ricas, campos customizados, checklists, vínculos e comentários (`kanban_list_boards`, `kanban_get_board`, `kanban_get_column`, `kanban_get_ticket`, `kanban_create_ticket`, `kanban_update_ticket`, `kanban_add_comment`, `kanban_manage_checklist`, `kanban_attach_file`, `kanban_link_*`, `kanban_set_ticket_skills`, `kanban_*_jira_ticket`, `kanban_archive_ticket`, `kanban_set_done_column`, `kanban_convert_card`) |
```

### Antes (linhas 77–86, seção `### AI Templates`, e linha 105 da tabela `## AI Ecosystem: guia de uso`)

```markdown
### AI Templates

A criação de qualquer nota ou arquivo padronizado que tenha molde em `Templates/AI/` (lembretes, resumos de tickets, comentários Jira, notas de projeto, branches, changelogs, logs de conversa...) DEVE ser feita pelo `AI Templates`:

- consulte os moldes com `list_templates` e o esquema com `get_template_schema`;
- crie com `create_note_from_template` (dados em JSON); para validar sem gravar, use `preview_template`;
- para registrar um molde novo, use `create_template`.

É proibido montar à mão uma nota que tenha molde. Se o `AI Templates` não cobrir a operação, use os scripts do cofre (`scripts/*.py`) via `run_ai_script`/`ecosystem_run_script`. Gravar direto no disco é só fallback de emergência.
```

```markdown
| Criar uma nota ou arquivo que tem molde | AI Templates | `list_templates`, `get_template_schema`, `create_note_from_template`, `preview_template`, `create_template` |
```

### Depois

```markdown
### AI Templates

A criação de qualquer nota ou arquivo padronizado que tenha molde em `Templates/AI/` (lembretes, resumos de tickets, comentários Jira, notas de projeto, branches, changelogs, logs de conversa...) DEVE ser feita pelo `AI Templates` (pelo módulo nativo `ai-templates` quando o app estiver na rota `servico`, ou pelo plugin no Obsidian nas rotas `plugin`/`sombra`):

- consulte os moldes com `list_templates` e o esquema com `get_template_schema`;
- crie com `create_note_from_template` (dados em JSON); para validar sem gravar, use `preview_template`;
- para registrar um molde novo, use `create_template`.

É proibido montar à mão uma nota que tenha molde. Se o `AI Templates` não cobrir a operação, use os scripts do cofre (`scripts/*.py`) via `run_ai_script`/`ecosystem_run_script`. Gravar direto no disco é só fallback de emergência.
```

```markdown
| Criar uma nota ou arquivo que tem molde | AI Templates *(nativo no app: `ai-templates`)* | `list_templates`, `get_template_schema`, `create_note_from_template`, `preview_template`, `create_template` |
```
