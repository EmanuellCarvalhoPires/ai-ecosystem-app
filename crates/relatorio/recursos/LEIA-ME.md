# Relatório de uso do AI Ecosystem

Este zip foi gerado pelo app AI Ecosystem no computador de uma pessoa, pelo botão "Exportar relatório". Ele serve para medir o quanto o app ajuda no dia a dia e onde ele precisa melhorar. Nada dele foi enviado pela rede: a pessoa escolheu onde salvar e decide com quem compartilhar.

Arquivos:

| Arquivo | O que tem |
| --- | --- |
| `manifesto.json` | Quem gerou, quando, versão do esquema, período e o que foi incluído. |
| `LEIA-ME.md` | Este dicionário de campos. |
| `INSTRUCOES-PARA-IA.md` | Como uma IA deve juntar os zips de várias pessoas num relatório. |
| `METODO-DAS-ESTIMATIVAS.md` | Como os tokens e a economia estimada foram calculados, e os limites. |
| `dados/resumo.json` | Totais prontos por agente, por tool e por módulo do app. |
| `dados/pedidos.jsonl` | Um pedido (turno de conversa com a IA) por linha. |
| `dados/uso_tools_diario.jsonl` | Chamadas às tools do AI Ecosystem por dia, agente e tool. |
| `dados/erros_tools.jsonl` | Mensagens de erro das tools, agrupadas por dia e texto. |
| `dados/uso_app_diario.jsonl` | Uso da interface do app por dia (módulos abertos, tempo ativo). |
| `dados/bugs.jsonl` | Bugs reportados pela pessoa. |
| `bugs/<id>/<arquivo>` | Prints e anexos de cada bug, como a pessoa enviou. |

Os arquivos `.jsonl` têm um objeto JSON por linha. Todos seguem a versão de esquema indicada em `manifesto.json` (`versao_esquema`). Datas e horas vêm em RFC 3339 (UTC, com `Z`); os campos `dia` vêm em `aaaa-mm-dd` no fuso do computador da pessoa.

## Mascaramento

Antes de entrar no zip, os textos de pedidos, trechos de resposta, mensagens de erro, títulos e textos de bugs passam por um mascaramento que troca:

- segredos, tokens e chaves (formatos como `sk-`, `ghp_`, `ATATT`, JWT, `Bearer`, `Basic`, chaves PEM, AWS, Slack, Telegram, pares como `senha=...`, `token: ...`, `api_key=...` e sequências longas com cara de token) por `[REDACTED]` ou `[SEGREDO]`;
- URLs (inclusive as com usuário e senha) por `[URL]`;
- e-mails por `[EMAIL]`;
- o nome de usuário em caminhos (`C:\Users\<nome>`, `/home/<nome>`) por `[usuario]`.

Valores guardados no cofre de segredos do app também são trocados quando o cofre estava destravado na exportação. Nada do cofre de segredos é copiado para o relatório. **Prints e anexos dos bugs vão como a pessoa enviou, sem mascaramento.**

Se `manifesto.json` tiver `incluiu_conversas: false`, os campos `texto_pedido` e `trecho_resposta` vêm vazios (`null`).

## manifesto.json

| Campo | Significado |
| --- | --- |
| `versao_esquema` | Versão do formato destes arquivos. Muda quando um campo muda de sentido. |
| `gerado_em` | Momento da exportação. |
| `versao_app` | Versão do app que gerou o zip. |
| `pessoa` | Nome informado pela pessoa no aviso da primeira abertura. |
| `periodo.de`, `periodo.ate` | Primeiro e último dia com dados. |
| `coleta.ligada` | Se a coleta estava ligada na hora da exportação. |
| `coleta.desde` | Desde quando as conversas entram no relatório. |
| `coleta.periodos_desligada` | Intervalos em que a coleta ficou desligada (nada desses intervalos entra). |
| `incluiu_conversas` | Se o texto dos pedidos e o trecho das respostas foram incluídos. |
| `contagens` | Quantas linhas cada arquivo de dados tem. |

## dados/pedidos.jsonl

| Campo | Significado |
| --- | --- |
| `agente` | `claude` (Claude Code) ou `antigravity`. |
| `sessao` | Id da conversa no agente. |
| `indice` | Posição do pedido na conversa (0, 1, 2...). |
| `tipo` | `pedido` (feito pela pessoa) ou `subagente` (tarefa que a IA passou a um subagente; sem texto). |
| `sessao_pai` | Conversa de origem, quando esta é de subagente, fork ou conversa lateral. |
| `projeto` | Nome da pasta em que a conversa rodou (só o último trecho do caminho). |
| `inicio`, `fim` | Primeira e última linha do log que pertencem ao pedido. |
| `duracao_s` | `fim - inicio`, em segundos: quanto tempo a IA trabalhou no pedido. |
| `modelo` | Modelo usado na última resposta. |
| `texto_pedido` | O que a pessoa pediu, mascarado e cortado em 2.000 caracteres. |
| `trecho_resposta` | Começo da última resposta de texto da IA, mascarado e cortado em 400 caracteres. |
| `tokens_informados` | `true` quando o log do agente trouxe o uso de tokens deste pedido. Quando `false`, os campos de tokens vêm `null`: o agente não informou e o app não inventa número. |
| `tokens_entrada` | Tokens de entrada cobrados sem cache (soma das respostas do pedido). |
| `tokens_saida` | Tokens gerados pelo modelo. |
| `tokens_cache_criacao` | Tokens de entrada gravados em cache (Claude). No Antigravity vem 0. |
| `tokens_cache_leitura` | Tokens de entrada lidos do cache. |
| `respostas_modelo` | Quantas respostas distintas do modelo (chamadas de API) o pedido teve. |
| `tools_detalhadas` | `true` quando o log trouxe as chamadas de tools. Logs antigos do Antigravity (só banco `.db`) não trazem: os campos de tools vêm `null`. |
| `tools_total` | Chamadas de tools no pedido (todas, não só as do AI Ecosystem). |
| `tools_ai_ecosystem` | Chamadas às tools do AI Ecosystem. |
| `tools_erros` | Chamadas de tools que terminaram em erro. |
| `buscas` | Chamadas de busca (search, find, Grep, Glob e equivalentes). |
| `tools_nomes` | Quantas vezes cada tool foi chamada (só os nomes; nunca os argumentos). |
| `economia_bytes_estimada` | **Estimativa.** Bytes que as leituras parciais do AI Ecosystem pouparam. `null` quando não deu para estimar (veja `METODO-DAS-ESTIMATIVAS.md`). |
| `economia_tokens_estimada` | **Estimativa.** `economia_bytes_estimada` convertida em tokens. `null` quando não deu para estimar; nunca é zero por falta de dado. |
| `chamadas_com_economia` | Quantas chamadas do pedido entraram na estimativa. |

## dados/uso_tools_diario.jsonl

Vem do registro de cada chamada às tools do AI Ecosystem (o mesmo do Inspector). Os totais por dia ficam guardados além dos 90 dias do Inspector.

| Campo | Significado |
| --- | --- |
| `dia` | Dia da chamada. |
| `agente` | Agente que chamou (vazio quando desconhecido). |
| `tool` | Nome da tool. |
| `destino` | Quem respondeu (`servico`, `plugin`, `sombra` ou o módulo). |
| `chamadas`, `erros` | Total de chamadas e de chamadas com erro. |
| `duracao_media_ms`, `duracao_max_ms` | Tempo de resposta médio e o maior. |
| `bytes_resposta` | Soma do tamanho das respostas. |
| `tokens_resposta_estimados` | **Estimativa.** `bytes_resposta / 4`, o peso aproximado das respostas no contexto da IA. |

## dados/erros_tools.jsonl

| Campo | Significado |
| --- | --- |
| `dia`, `agente`, `tool` | Como acima. |
| `mensagem` | Mensagem de erro mascarada (até 300 caracteres). |
| `total` | Quantas vezes essa mensagem apareceu no dia. |

## dados/uso_app_diario.jsonl

| Campo | Significado |
| --- | --- |
| `dia` | Dia. |
| `tipo` | `app` (abertura do app), `modulo` (vezes em que um módulo ficou ativo: aberto ou trazido para a frente), `aba` (o mesmo para abas de nota, quadro ou arquivo), `tempo_ativo` (minutos com a janela visível e em foco, contados de 5 em 5) ou `bug` (bug enviado). |
| `chave` | O módulo, o tipo de aba ou `minutos`. Nunca o nome de uma nota ou arquivo. |
| `total` | Quantidade no dia. |

## dados/bugs.jsonl

| Campo | Significado |
| --- | --- |
| `id` | Identificador do bug; também é o nome da pasta em `bugs/`. |
| `titulo`, `texto` | O que a pessoa escreveu, mascarado. Prints aparecem no texto como `![nome](arquivos/nome)`; o arquivo está em `bugs/<id>/<nome>`. |
| `criado_em` | Quando o bug foi enviado. |
| `versao_app` | Versão do app na hora. |
| `arquivos` | Lista de `{nome, tipo, tamanho}`; `tipo` é `print` (colado no texto) ou `anexo`. |

## dados/resumo.json

Totais calculados a partir dos arquivos acima, para leitura rápida: por agente (pedidos, tokens reais quando informados, economia estimada, tools, erros, buscas, duração), as tools mais usadas, o uso dos módulos do app e o número de bugs. Quando um total depende de tokens que o agente não informou, ele vem `null` com uma observação.
