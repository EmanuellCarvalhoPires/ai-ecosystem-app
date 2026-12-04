# ADR 0007 - AI Kanban e AI Templates nativos

Data: 16/11/2026. Marco: M7.

## Contexto

No AI Ecosystem (`C:\Users\Pessoa\Documents\ai-ecosystem-app`), quando o usuário fechava o Obsidian, as tools dos plugins `ai-kanban` (19 tools `kanban_*`) e `ai-templates` (5 tools fixas e moldes `template:<id>`) deixavam de responder. Além disso, os plugins operavam pelo runtime do Obsidian sem um escritor único em disco com releitura automática caso o usuário alterasse a mesma nota em paralelo.

O marco M7 migra a lógica de leitura, análise, renderização, validação e escrita desses dois módulos para crates Rust nativos dentro do app desktop Tauri, mantendo os plugins TypeScript no Obsidian ativos exclusivamente como interface visual (tela).

## Decisão

1. **Dois crates e rotas completas:** criados `crates/kanban` (`ai-ecosystem-kanban`, módulo `ai-kanban`, 19 tools) e `crates/templates` (`ai-ecosystem-templates`, módulo `ai-templates`, 5 tools fixas + `template:<id>` dinâmicos). Ambos suportam as rotas `plugin`, `sombra` e `servico` em `crates/core/src/rotas.rs` (`MODULOS_PORTADOS`), com `tools_assumidas() == true` e schemas exportados do código real dos plugins para `src/tools.json` embutido, sem ocultar o plugin no catálogo (`oculta_tools_do_plugin() == false`).
2. **Configuração em camadas:** a cada chamada, os módulos leem `data.json` do plugin correspondente no cofre (`.obsidian/plugins/ai-kanban/data.json` e `.obsidian/plugins/ai-templates/data.json`, sempre em modo somente leitura, usando padrões se ausente) e aplicam por cima as sobreposições de `ConfigKanban` e `ConfigTemplates` armazenadas em `config.json` (`crates/core/src/config.rs`), editáveis pela tela `Configurações` (`ui/src/telas/Configuracoes.tsx` + comandos Tauri em `src-tauri/src/lib.rs`).
3. **Chaves de quadro sem estado:** o dono de cada chave Kanban é descoberto varrendo os quadros do cofre (chave explícita no frontmatter ou derivada do nome quando o quadro possui tickets daquela chave); `boardKeys` em `data.json` atua apenas como dica de desempate e nunca é gravado pelo app.
4. **YAML com emissor próprio:** criado `crates/core/src/yaml.rs`, lendo com `serde_yaml` (`0.9`) e emitindo YAML com formatação compatível com o pacote `yaml` 2.x usado pelos plugins (indentação de listas, aspas, dobra em 80 colunas e blocos escalares), validado por oráculo Node com igualdade semântica obrigatória e medição byte a byte.
5. **Escrita segura com releitura e correções de concorrência no Windows:** criada a camada `crates/core/src/escrita.rs` (`ler_versionado`, `gravar_se_inalterado`, `atualizar_com_releitura`) sobre `ai_ecosystem_core::pastas::gravar_atomico`.
   - Para eliminar o erro intermitente `PermissionDenied` (`os error 5`) em NTFS no Windows ao substituir arquivos recém-criados (causado por interação de `fs::hard_link` + `remove_file` com antivírus/indexador), a criação exclusiva (`esperado == None`) passou a usar Win32 `MoveFileExW(src, dst, 0)` em `#[cfg(windows)]` (`escrita.rs`), e `gravar_atomico` (`pastas.rs`) ganhou retentativas curtas (`PAUSAS_RENAME_MS`) quando `PermissionDenied && !destino.is_dir()`.
   - Em `crates/templates/src/notas.rs`, `CriadorDeNotas::consultar_entrada` e `garantir_pasta` fazem retentativas curtas (`PAUSAS_ENTRADA_MS`) em `PermissionDenied` transitório e só classificam uma entrada como arquivo (`TipoEntrada::Arquivo`) quando `metadata`/`symlink_metadata` confirma `!meta.is_dir()`.
   - Operações que alteram dois arquivos (como vínculos entre tickets em `crates/kanban/src/vinculos.rs`) gravam um arquivo por vez com releitura, sem transação distribuída.
6. **Autor das ações da IA no Kanban:** histórico e comentários usam `autor_da_ia`: agentes `claude-code` viram `"Claude"`, `antigravity`/Gemini viram `"Gemini"`, outro nome vira o próprio nome e vazio vira `"IA"` (porte de `aiAuthorFor`).
7. **Sombra seletiva:** comparam-se automaticamente em rota `sombra` apenas tools de leitura determinísticas (`kanban_list_boards`, `kanban_get_board`, `kanban_get_column`, `list_templates`, `get_template_schema`). `kanban_get_ticket` retorna `comparar_na_sombra == false` porque gera novos IDs de checklist e comentário na leitura; sua paridade é garantida pelo oráculo `oraculo_tools_leitura_cofre_real`.
8. **Escopo das tools e plugins como tela:** as 19 tools do `ai-kanban` (incluindo `remove: true` em `kanban_link_tickets`/`kanban_link_note`/`kanban_link_kanban`/`kanban_link_log`, que aciona `desvincular_*`/`unlink*`, e `restore: true` em `kanban_archive_ticket`, que aciona `restaurar_ticket`/`restoreTicket`) e as 5 tools + `template:<id>` do `ai-templates` rodam no app. Funções exclusivas da interface visual no Obsidian (editar/remover comentário na tela, renomear item inline, trocar chave do quadro, limpar dados de quadro apagado, starter pack dos moldes, modais) permanecem nos plugins.
9. **Textos literais em português e erros do TS:** mensagens de erro, validações, rótulos de histórico e instruções à IA (`instrucao_skills`, `instrucao_logs`) reproduzem literalmente os textos dos plugins TypeScript.
10. **Ponte `ExecutorTools` entre módulos:** `crates/core/src/compartilhado.rs` define `ExecutorTools`, implementado em `crates/vault/src/servico.rs` (`AdaptadorExecutor` sobre `Weak<ServicoSegredos>`). `ModuloKanban` consome `ctx.servicos.executor()` para executar `jira_get_issue` em `kanban_add_jira_ticket` e `kanban_refresh_jira_ticket` com respeito ao travamento do cofre (`vault_locked`) e redação de segredos.

## Consequências e limites

- **Paridade medida pelos oráculos reais (`docs/m7-relatorio-oraculos.md`):**
  - YAML: `81/81` casos sem diferença semântica (`1` diferença byte a byte apenas em `chaves_especiais` por o motor V8 do Node colocar a chave numérica `"123"` antes das demais em objetos JS).
  - Kanban: `18` quadros e `52` tickets com `0` diferenças de análise e `0` diferenças em bytes; `6` operações de escrita (`diferentes=0`); `143` chamadas de tools de leitura (`tools_diferentes=0`); `19/19` tools batendo com `tools.db`.
  - Templates: `25` moldes (`comparacoes=51`, `diferentes=0`), renderização/variáveis do motor (`renders_diferentes=0`, `variaveis_diferentes=0`), criação de notas (`25/25`, `diferentes=0`), `tools_fixas=5`, `templates_db=25`, `templates_modulo=25`.
- **Limitações e desvios observados:**
  - **Bug de `{% now %}` no TypeScript (`obsidian-ai-templates/src/engine/filters/date.ts:29`):** em `renderSync`, `yield this.liquid.evalValue(...)` devolve `Promise` e cai em `YYYY-MM-DD`. O motor Rust (`crates/templates/src/filtros.rs`) respeita o formato pedido; os runners Node do oráculo contornam o bug no TS via `evalValueSync` (`ts_now_bug_contornado=3` em `oraculo_motor`, `2` em `oraculo_notas`).
  - **Mensagens internas do `liquid`:** `liquid-core` (`0.26.11`) emite textos internos diferentes do LiquidJS para erros de sintaxe/renderização, mantendo categoria, linha/coluna e o prefixo literal de limite em `ErroMolde`.
  - **UI de problemas de moldes (`src-tauri/src/lib.rs`):** `ModuloTemplates::estado()` expõe `"problemas"` como contagem; `montar_estado_templates` lê `CarregadorDeMoldes` para preencher `{ nota, mensagem }` esperados por `Configurações`.
  - **Teste de edição simultânea (`crates/kanban/tests/edicao_simultanea.rs`):** exercita `ferramentas::executar` diretamente sobre `ServicoKanban` com `CofreNotas::com_gancho_de_teste`, pois `ModuloKanban` instancia `CofreNotas` internamente sem gancho público de injeção.
- **Pendências fora deste marco:**
  - **`template_id` no processo filho do Telegram:** exige ponte `templates/renderizar` no protocolo host-filho e atualização no repositório `obsidian-telegram-ai-gateway`.
  - **Quick capture no Kanban:** não existe no código do `obsidian-ai-kanban` (pertence ao plugin de terceiros Kanban Quick Capture); ficou fora do M7.
  - **Recarga ao vivo de `template:<id>` no `Porteiro`:** `ModuloTemplates::tools()` relê a pasta de moldes a cada chamada, mas `Porteiro::definir_nativos` registra tools nativas só ao destravar (`Porteiro::buscar_tool` recarrega apenas bancos `tools.db` do disco). Moldes criados por `create_template` entram no catálogo federado do `Porteiro` ao reabrir/destravar.
  - **Aprovação obrigatória por tool para moldes `overwrite`:** `ToolCatalogo` (`crates/core/src/catalogo.rs`) não possui campo `aprovacao` e `Porteiro` avalia aprovações apenas por `politicas.json`; moldes `overwrite` ficam com `efeito: "cofre"` e dependem de política configurada pelo usuário.

## Como usar

Seguir o passo a passo em [`docs/m7-checklist-de-virada.md`](../m7-checklist-de-virada.md): confirmar app destravado e telas em **Configurações**, mudar `ai-kanban` e `ai-templates` para `sombra` durante uma semana conferindo o **Inspector**, e então virar para `servico`, mantendo os dois plugins ligados no Obsidian apenas como tela.

## Como voltar atrás

Trocar as rotas de `ai-kanban` e `ai-templates` de volta para `plugin` em **Configurações**. Como o app não altera `data.json` nem desliga os plugins no Obsidian, os plugins voltam a responder imediatamente sem perda de configuração.

## Adendo de 16/11/2026: formato e idioma de datas

### Decisão

O formato de data e o idioma passam a ser configuráveis no módulo AI Templates, em **Configurações > Moldes**, sem reiniciar o app (o módulo relê o `config.json` a cada chamada, como os demais campos de `ConfigTemplates`):

- `formato_data_padrao` (opcional; ausente vale `YYYY-MM-DD`): formato usado por `{% now %}` e pelo filtro `date_fmt` quando o molde **não informa formato** (argumento ausente ou texto vazio). Um formato explícito sempre vence o padrão. Texto vazio ou só espaços é recusado na validação.
- `idioma_datas` (opcional; ausente vale `pt-BR`): idioma dos nomes de mês e de dia da semana. Valores aceitos: `pt-BR` e `en` (comparação exata). Outro valor é recusado na validação e, se chegar ao módulo por edição manual do `config.json`, o módulo mantém `pt-BR`.
- Os idiomas ficam numa tabela extensível (`IdiomaData` e `IDIOMAS` em `crates/templates/src/filtros.rs`): nomes de mês, abreviações, nomes de dia, abreviações e marcadores de manhã e tarde. Acrescentar um idioma é criar uma constante nova e incluí-la em `IDIOMAS` (a interface tem a lista espelhada em `ui/src/formatoData.ts`).
- A validação existe no Rust (`validar_config_templates`, em `src-tauri/src/lib.rs`) e no TypeScript (`validarConfigTemplates`), com as mesmas mensagens.

### Tokens suportados

O formatador (`formatar_data_com_idioma`) segue o estilo do moment.js e é **sensível a maiúsculas**:

| Token | Saída | Token | Saída |
| --- | --- | --- | --- |
| `YYYY` | ano com 4 dígitos | `HH` / `H` | hora de 0 a 23, com e sem zero à esquerda |
| `YY` | ano com 2 dígitos | `hh` / `h` | hora de 1 a 12 (12 na meia-noite e no meio-dia) |
| `MMMM` / `MMM` | nome / abreviação do mês no idioma | `mm` / `m` | minuto, com e sem zero à esquerda |
| `MM` / `M` | mês, com e sem zero à esquerda | `ss` / `s` | segundo, com e sem zero à esquerda |
| `DD` / `D` | dia, com e sem zero à esquerda | `A` | `AM` ou `PM`, como no marcador do idioma |
| `dddd` / `ddd` | nome / abreviação do dia da semana no idioma | `a` | `am` ou `pm` (minúsculas) |

O formato é lido da esquerda para a direita, escolhendo sempre o maior token possível na posição (`MMMMM` vira o mês por extenso mais `M`), e o que já foi escrito nunca é reprocessado (o `a` de "sábado" ou o `s` de "terça-feira" não viram tokens). Letras que não formam token (por exemplo `y`, `d` sozinho e `d` duplo) saem como estão.

### Escape de texto literal

Texto entre colchetes sai literal: `DD/MM/YYYY [às] HH:mm` produz `16/11/2026 às 14:05`, e `dddd, D [de] MMMM [de] YYYY` produz `segunda-feira, 16 de novembro de 2026`. Um `[` sem `]` correspondente sai como o próprio caractere. **Atenção:** como `s`, `a`, `A`, `D`, `M`, `H`, `h` e `m` agora são tokens, qualquer palavra solta num formato (como o "às" ou o "de") precisa ir entre colchetes.

### `today` e `now_iso`

As variáveis embutidas `today` (`YYYY-MM-DD`) e `now_iso` (`toISOString`) **nunca** mudam: não usam o formato padrão nem o idioma configurados, porque entram em frontmatter e em consultas.

### Paridade com o plugin

Com a configuração padrão (campos ausentes), a saída de todo molde existente fica idêntica. Os 25 moldes reais do cofre usam só quatro formatos (`YYYY-MM-DD`, `DD/MM/YYYY`, `DD/MM/YYYY - HH:mm` e `DD-MM-YYYY`), todos feitos apenas dos tokens `YYYY`, `MM`, `DD`, `HH` e `mm` mais pontuação, sem nenhuma letra que vire token novo; o teste `formatos_reais_dos_moldes_seguem_identicos_ao_formatador_antigo` compara o novo formatador com o antigo (substituições em cadeia) e os oráculos contra o plugin (`cargo test -p ai-ecosystem-templates -- --ignored`) seguem com `diferentes=0` e `renders_diferentes=0`. O defeito do plugin TypeScript que ignora o formato de `{% now %}` e devolve sempre `YYYY-MM-DD` continua sendo uma divergência declarada: o Rust respeita o formato pedido.
