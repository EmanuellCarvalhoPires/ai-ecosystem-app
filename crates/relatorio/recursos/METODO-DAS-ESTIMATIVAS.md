# Método dos tokens e das estimativas

Este arquivo explica de onde vem cada número de tokens do relatório. Há dois tipos de número e eles nunca se misturam:

- **Medido:** o que o próprio agente gravou no log da conversa. Campos `tokens_*` de `dados/pedidos.jsonl`.
- **Estimado:** uma conta do app, com uma premissa declarada. Campos com `estimad` no nome. Todo número estimado deve ser apresentado como estimativa.

## Tokens medidos (gasto real)

- **Claude Code:** cada resposta do modelo grava `message.usage` com `input_tokens`, `output_tokens`, `cache_creation_input_tokens` e `cache_read_input_tokens`. O log repete a mesma resposta em várias linhas (uma por bloco de conteúdo, com o mesmo `message.id`); o app conta cada `message.id` uma vez só, com o último valor gravado. Forks e conversas laterais copiam respostas da conversa de origem: uma resposta já contada noutra conversa não é somada de novo. Subagentes têm log próprio e entram como pedidos `tipo: subagente`.
- **Antigravity:** as linhas `PLANNER_RESPONSE` (e `CHECKPOINT`) do `transcript_full.jsonl` trazem `input_tokens`, `output_tokens` e `cache_read_tokens`; o app conta uma vez por `step_index`. Conversas que só existem no banco `.db` do Antigravity não trazem tokens num formato que o app leia: nelas `tokens_informados` é `false` e os campos de tokens vêm `null`.
- O total de entrada processada de um pedido é `tokens_entrada + tokens_cache_criacao + tokens_cache_leitura`. Tokens lidos do cache costumam custar bem menos que os de entrada sem cache; o relatório não converte em dinheiro.

## Economia estimada das leituras parciais

**O que é comparado com o quê.** Quando a IA usa a tool `get_section` do AI Ecosystem para ler só um trecho de um arquivo (uma seção, um intervalo de linhas ou uma página), o app compara:

- o tamanho em bytes do arquivo inteiro no disco, na hora da coleta (o que a IA leria sem a tool, com uma leitura comum do arquivo todo), com
- o tamanho em bytes da resposta que a tool devolveu.

A diferença (`arquivo - resposta`, nunca negativa) é a `economia_bytes_estimada`. Em tokens: `economia_bytes_estimada / 4`, arredondado para cima.

**Razão bytes por token.** 4 bytes por token, a heurística usual para texto e JSON com os tokenizadores dos modelos atuais (cerca de 4 caracteres por token em inglês). Em português, letras acentuadas ocupam 2 bytes em UTF-8, então a conta tende a superestimar um pouco os tokens. O tokenizador real de cada modelo não está disponível no app.

**Quando não dá para estimar (`null`, nunca zero):**

- o pedido não usou `get_section`;
- o arquivo pedido não foi achado (nome sem caminho, pasta indexada sem caminho absoluto, arquivo apagado ou movido depois);
- o arquivo não é texto (PDF, docx, planilha: o tamanho em disco não é o tamanho do texto);
- a chamada pediu o esquema de uma tool, não um arquivo;
- o agente é o Antigravity (o app ainda não liga a chamada à resposta no log dele).

**Limites do método:**

- É uma estimativa otimista: supõe que, sem a tool, a IA leria o arquivo inteiro. Às vezes ela leria só um pedaço (com limite de linhas) ou nem leria.
- O arquivo é medido na hora da coleta, não na hora da conversa; se ele cresceu ou encolheu, a conta muda.
- Não conta o efeito das outras tools (busca, listas, notas recentes), porque não há uma alternativa única e mensurável para comparar.
- Não conta o custo de a IA chamar mais tools: a economia é só do que deixou de entrar no contexto naquela leitura.

## Tokens estimados das respostas das tools

Em `dados/uso_tools_diario.jsonl`, `tokens_resposta_estimados = bytes_resposta / 4`: o peso aproximado que as respostas das tools do AI Ecosystem colocaram no contexto da IA. É estimativa pela mesma razão de 4 bytes por token.
