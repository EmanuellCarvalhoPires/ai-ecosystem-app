# ADR 0017: Tools MCP de Sticky Notes e Foco; Forge Preview e consultas fora do MCP

Data: 26/11/2026. Ticket: AIE-47. Situação: aceita. Nota de 01/12/2026: o Forge Preview citado aqui foi removido do app (ADR 0015).

## Contexto

A auditoria de economia de tokens do AI Ecosystem apontou três crates usados só pela interface Tauri, sem nenhuma tool MCP: `crates/consultas` (DQL do Dataview e Bases), `crates/forge-preview` e `crates/sticky`. O ticket pedia tools de DQL/Bases e uma decisão sobre sticky e forge-preview. Na revisão do ticket (comentário do usuário e entrevista de 26/11/2026) o escopo mudou:

- o usuário não quer tool de Dataview DQL nem de Bases;
- quer criar sticky notes e tarefas da Fila de Foco por tool, para uma automação que roda de manhã e avalia quais demandas e compromissos ainda estão pendentes;
- forge-preview fica fora do MCP.

## Decisão

### Módulo nativo `ai-ecosystem-sticky`

- `crates/sticky` ganha o módulo nativo `ai-ecosystem-sticky` (`modulo.rs`, `fabrica.rs`, `alca.rs`), no mesmo padrão de `ai-ecosystem-notas`: catálogo embutido em `src/tools.json`, regras em `src/ferramentas.rs` sobre `Notas` e `Foco` (as mesmas dos comandos da interface, ADR 0016) e o "agora" como parâmetro para os testes.
- Módulo só do app (`rotas::MODULOS_SO_NO_APP`): destino sempre serviço, sem plugin no Obsidian. Nome amigável "Sticky Notes e Foco" (`catalogo::nome_do_modulo`).
- As cinco tools têm `exposicao: "indice"`: entram no catálogo e são achadas por `search tools=true` (ou `tools_find`) e chamadas por `tools_run`. Não entram no `tools/list`, que continua com search, find, get_section e tools_run (AIE-43).
- No Inspector e na pílula de tools, `classificar_tool_mcp` põe `sticky_*`, `focus_task_*` e o módulo na categoria Notas (sem categoria nova na interface).
- A configuração (`Config.sticky`: pasta e duração padrão) é relida do `config.json` a cada chamada, então trocar a pasta nas Configurações vale na hora.
- Tudo roda com o app em segundo plano (o serviço MCP é do processo do app, não da janela). Quando uma tool grava, o módulo avisa a `AlcaSticky`; o app (`sticky_notes::emitir_aviso`) emite o mesmo evento dos comandos da interface, `sticky-mudou` (`{ nota }`) ou `foco-mudou` (`EstadoFoco`), e o mural, a Fila e o widget de Foco abertos recarregam. O aviso não traz a janela para a frente.

### Tools (nomes e parâmetros em inglês; descrições em português)

| Tool | Efeito | Parâmetros | Devolve |
| --- | --- | --- | --- |
| `sticky_create` | cofre | `text`* (Markdown; 1ª linha = título e nome do arquivo), `color` 0–6 | `{id, path, title, color}` |
| `sticky_list` | leitura | `query`, `color`, `archived` (`exclude` padrão \| `only` \| `include`), `include_body`, `body_max_chars` (400), `limit` (20, máx. 100), `offset` | `{total, items:[{id, title, color, updated, archived?, body?}], next_offset?}` |
| `focus_task_create` | cofre | `title`*, `duration_min` 1–1440, `time` `HH:MM`, `position` (0 = topo; padrão fim) | `{index, title, pending}` |
| `focus_task_list` | leitura | `status` (`pending` padrão \| `done` \| `all`), `date` (`today` \| `yesterday` \| `AAAA-MM-DD`, filtra as concluídas), `limit` (20, máx. 100), `offset` | `{pending?:{total, items:[{index, title, duration_min?, time?, late?}], next_offset?}, current?:{title, timer, remaining_min}, done?:{total, items:[{title, done_at, spent_min, duration_min?}], next_offset?}}` |
| `focus_task_update` | cofre | `index`*, `action`* (`complete` \| `move` \| `edit`), `expected_title`, `to` (move), `title` / `duration_min` / `time` (edit; `null` remove) | `{action, index, title, pending}` |

(* obrigatório)

- Respostas em JSON minificado, só com os campos úteis: nulos e falsos omitidos, datas curtas (`AAAA-MM-DD HH:MM`, hora local), nada de ecoar a nota ou a fila inteira. Listas paginadas com `limit` padrão 20 e `next_offset` quando há mais.
- Erros voltam como `Error: <mensagem>` com `isError`, em português, com exemplo de chamada quando falta argumento. Nada é gravado quando a validação falha.
- Sticky notes não têm horário nem lembrete no modelo (ADR 0016); compromisso com hora é tarefa de Foco com `time`. `sticky_create` usa `Notas::criar_com_corpo` (novo): nome do arquivo = título saneado, único, nunca `Fila de Foco`.
- `late: true` numa pendente: o horário do dia já chegou ou passou (`horario::chegou`).
- `focus_task_update` confere `expected_title` como os comandos da interface (`titulo_esperado`): se a fila mudou e o título no índice não bate, devolve `conflito:` e não grava. Sem `expected_title`, vale o título lido na hora. `complete` aceita qualquer índice (`Foco::concluir_indice`, novo): no índice 0 o tempo gasto vem do timer; nos outros conta 1 minuto e o timer da tarefa atual fica intacto. `edit` troca só os campos enviados.
- Remover, pular tarefa, timer e arquivar ou excluir nota ficam fora da V1 (não pedidos; a interface continua sendo o lugar deles).

Exemplo para a automação da manhã:

```json
{"id": "focus_task_list", "args": {"status": "all", "date": "yesterday", "limit": 50}}
{"id": "sticky_list", "args": {"include_body": true, "limit": 20}}
```

### Forge Preview fica fora do MCP

O Forge Preview é estritamente visual: servidor local da Custom UI com o shim do `@forge/bridge`, molduras por tipo de módulo, recarga ao buildar (ADR 0015). Nada do que ele faz tem resultado útil em texto para um agente, que já lê o `manifest.yml` e o código com `get_section`, e expor build ou servidor por tool abriria execução de `npm` sem a tela. Sem tools.

### Consultas DQL e Bases ficam fora do MCP

Por decisão do usuário (comentário no AIE-47), `crates/consultas` continua só na interface.

## Consequências

- O catálogo ganha cinco tools sem custo no `tools/list` inicial.
- A automação da manhã lê pendências e concluídas em duas chamadas pequenas e pode criar ou concluir tarefas que aparecem na hora no widget de Foco.
- Testes: `crates/sticky/tests/tools_mcp.rs` (catálogo e schema, presença no catálogo fora do `tools/list`, rota e classificação, criação, listagem com filtros e paginação, atualização, erros de validação, conflito, avisos ao app e JSON minificado) e os testes de unidade de `Notas::criar_com_corpo`.
