# ADR 0013 - Consultas, Bases e canvas

Data: 17/11/2026.

Status: aceito.

## Contexto

O cofre usa três recursos do Obsidian que o app ainda não mostrava: consultas Dataview (76 blocos em 69 notas), Bases (1 arquivo `.base`) e Canvas (10 arquivos `.canvas`). O Obsidian continua aberto só para o Obsidian Sync, então o app nunca pode reescrever o que o usuário não alterou: um canvas ou uma base aberta e salva sem mudanças precisa continuar byte a byte igual.

## Decisão

1. Motor próprio e parcial em Rust no crate `crates\consultas` (`ai-ecosystem-consultas`): analisador (léxico, sintaxe e erros com linha e coluna) e avaliador sobre o `IndiceCofre`, sem JavaScript. Entram `LIST` e `TABLE` (com `WITHOUT ID`), `FROM`, `WHERE`, `SORT`, `GROUP BY`, `FLATTEN` e `LIMIT`, as expressões com `==`, `!=`, `&&`, `||`, `!`, aritmética, comparações, campos, índices, listas, funções e métodos de uso comum (`contains`, `file.hasTag`, `file.inFolder` etc.). Ficam fora `TASK`, `CALENDAR`, DataviewJS, blocos inline (`` `= ...` ``), consultas sobre tarefas e funções raras; o que não é suportado devolve um erro com mensagem e posição, nunca um resultado errado em silêncio.
2. O resultado é tipado (`ResultadoConsulta`: lista, tabela ou erro, e `ValorSaida` com `tipo` e `valor`), pronto para a interface renderizar links, datas, listas e objetos sem reinterpretar texto. Resultados passam de 2.000 linhas (5.000 nas bases) cortados, com aviso.
3. Bases (`.base`, YAML) suportam só a visão em tabela, com filtros de texto (as mesmas expressões do motor) e mapas `and`, `or` e `not` aninháveis, colunas por `order`, rótulos por `properties`, `sort` estável e `limit`. Todo o resto vira aviso e a base continua aparecendo: visões de outro tipo (aparecem como tabela), fórmulas (a coluna fica vazia), `groupBy`, `summaries` e demais chaves desconhecidas, filtros ilegíveis (contam como verdadeiros).
4. O canvas é editado na própria interface (JSON Canvas): as chaves desconhecidas de cada nó e aresta e o leiaute de cada item (posição, tamanho, cor) são preservados, e o arquivo só é regravado quando o usuário altera algo.
5. Arquivos de texto que não são Markdown (`EXTENSOES_TEXTO`: `canvas` e `base`) passam por `arquivo_texto.rs` no crate `notas`, com a mesma fidelidade das notas: UTF-8, BOM e fim de linha preservados, limite de 2 MB, fim de linha misto só para leitura, versão por SHA-256 do texto exato e gravação por `gravar_se_inalterado` com resultado de conflito. A lógica é a mesma de `nota.rs` (funções internas que recebem o caminho já resolvido); muda só a validação do caminho e da extensão.
6. A leitura binária (`arquivo_ler_binario`, para imagens e PDFs dentro de um canvas) devolve os bytes crus por `tauri::ipc::Response`, sem passar por JSON, e recusa arquivos acima de 50 MB.
7. Os comandos `consulta_executar` e `base_executar` exigem o app destravado e o índice pronto; todo o trabalho de disco e de índice roda em `spawn_blocking`, e a trava do índice nunca atravessa um `.await`. Os comandos de arquivo de texto e de binário só precisam da pasta do cofre configurada, como os de nota.

## Consequências

- Consultas e bases com recursos fora do subconjunto mostram erro ou aviso em vez de resultado completo; a lista de recursos suportados cresce conforme o uso real do cofre pedir.
- A data de criação (`file.ctime`) vem do sistema de arquivos, então pode diferir da do Obsidian depois de uma sincronização.
- Fórmulas das Bases ainda não são calculadas.
- Cada filtro de uma base é avaliado por arquivo do cofre; cofres muito grandes podem demorar na primeira execução.
- Qualquer outra extensão de texto (por exemplo `.txt`) exige acrescentar o nome a `EXTENSOES_TEXTO`, de propósito.
