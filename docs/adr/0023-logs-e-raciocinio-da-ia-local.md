# 0023 - Logs e raciocínio da IA local

- Data: 29/11/2026
- Ticket: AIE-71
- Situação: aceita

## Contexto

A IA local (busca com IA, `docs/adr/0020-busca-com-ia-local.md`) respondia sem deixar rastro: o app descartava o `<think>` do modelo e a conversa só existia na tela do chat. O usuário quer um registro de tudo o que ela faz (mensagens, arquivos gerados, tools usadas com consulta e resposta, e o raciocínio em texto), no mesmo lugar dos logs do Claude Code e do Antigravity. As decisões vêm da entrevista do ticket AIE-71 e do desenho aprovado em `Projetos/AI Ecosystem - App/Design/Pencil/AIE-71 Logs da IA local.pen`.

## Decisões

### Dois arquivos por conversa

- **JSONL** em `<dados>/busca/logs/<id>.jsonl`, com o detalhe: `pergunta`, `chamada_modelo` (raciocínio, tokens, limite da chamada, justificativa), `ferramenta` (consulta e resposta **completas**), `arquivo`, `resposta` e `erro`. Ao lado, `<id>.meta.json`: o resumo que a lista de logs lê sem abrir o JSONL.
- **Nota** em `Knowledge/Logs` do cofre (a pasta dos logs do Claude Code), com as tags `log` e `ia-local` (e `sessao/ativo` ou `sessao/arquivado`), o frontmatter `sessao: <id>` e as seções Mensagens, Ferramentas usadas (tabela resumida), Arquivos gerados e Raciocínio. A nota nunca é montada à mão: sai de `renderizar_nota` (`crates/busca/src/log_ia.rs`) a cada passo, e o `sessao_nota_log` já a acha pelo `sessao`.
- O log é gravado **a cada passo** (pergunta, chamada ao modelo, tool, arquivo, resposta). O agente emite eventos pelo callback `registro` do `ContextoAgente`; o `Registrador` mascara e grava.
- Uma conversa do chat é um log; cada pergunta nova é um turno do mesmo log.

### Máscara antes de gravar

Todo texto passa por `mascarar_contando` (a máscara de `passos.rs`: redator do cofre de segredos com os valores de segredos e de grupos do Environment Keys quando destravado, mais os padrões de token, Bearer, `NOME=valor` e campos JSON sensíveis) **antes** de ir para o JSONL e para a nota. O resumo conta quantos valores foram trocados ("valores protegidos"). O valor vira `***` ou `[REDACTED]`; o app não reconstrói a referência `{{grupo.campo}}`.

### Falha de gravação nunca derruba a resposta

`Registrador` guarda as linhas que não conseguiu gravar e o erro (só em memória). A resposta da busca sai normal com `log.erro_gravacao`; o chat mostra o erro com "Tentar de novo" (`ia_local_log_regravar`), que grava o que ficou pendente sem duplicar. A lista de logs sobrepõe o erro pendente (selo "sem log"). O erro nunca é gravado em disco.

### Retenção até apagar

Não há limpeza automática nem "apagar todos". O botão "Apagar log" do painel Resumo da execução (com confirmação, desabilitado enquanto a pergunta roda) remove o JSONL e o resumo e manda a nota para `.trash` do cofre.

### Raciocínio por pergunta

- Configurações > Busca com IA, card "Raciocínio da IA local": Desligado (padrão de hoje, servidor com `--reasoning-budget 0`) ou 500, 1.500, 3.000, 6.000 tokens **por pergunta**; 1.500 é o sugerido.
- **Cota** (`raciocinio::CotaPergunta`): recomeça a cada pergunta e é dividida entre as chamadas ao modelo. Cada chamada leva metade do que sobra fora da reserva; a reserva é um quarto da cota (mínimo 64 tokens) e fica para o resumo final. Abaixo de 64 tokens a chamada segue sem raciocinar ("cota esgotada").
- **Como o corte funciona**: com o raciocínio ligado o servidor sobe sem o limite zero e o app lê a resposta em partes (`stream`), conta os `reasoning_content` e fecha a conexão quando a chamada passa do limite; refaz a chamada sem raciocinar. Se o pedido com raciocínio for recusado, a chamada segue pelo caminho de sempre. O raciocínio **nunca** entra na resposta que a pessoa lê: vai só para o log. Trocar entre Desligado e ligado reinicia o servidor na próxima pergunta.
- **Teste de velocidade** (`LlamaServidor::testar`, uma vez, ~10 s): mede tokens por segundo (`timings.predicted_per_second`) e se o modelo devolve o raciocínio separado ou entre `<think>`. O resultado fica no `config.json` com o modelo medido; a medição de outro modelo não vale. O custo de cada opção é `tokens / velocidade` ("até +40 s").
- **Sem GPU identificada** (`tem_gpu_util` falso): só Desligado, com explicação; o backend recusa o limite. **Modelo que não expõe raciocínio** (ex.: Gemma 4): as opções de tokens ficam bloqueadas; o log guarda só as justificativas curtas que o agente escreve no campo `motivo` do JSON de cada chamada e mostra "Este modelo não expõe raciocínio".

### Telas

- Logs de Sessão: filtro "IA local" (com contagem), selo da lista (brain com o limite, circle-slash sem exposição, triangle-alert sem log), ícone próprio da IA local (`ui/src/componentes/IconeIaLocal.tsx`, do SVG aprovado; `AgentBadge` o usa para a origem `ia-local`), conversa com as seções Raciocínio (oculto na resposta), Ferramentas usadas e Arquivos gerados, visões Markdown e Bruto.
- Painel direito "Resumo da execução" (`PainelResumoExecucao.tsx`) para as três origens. Na IA local mostra motor, raciocínio configurado e usado e valores protegidos, com "Apagar log". No Claude Code e no Antigravity (o app só lê esses logs) avisa que raciocínio e valores protegidos não se aplicam e oferece "Abrir pasta do log" e "Copiar caminho". O painel entra no lugar do painel de notas quando o módulo ativo é Logs de Sessão (atributo `data-modulo` do `aside` e regra de CSS), com o painel direito aberto pelo botão da barra de abas.

## O que ainda não foi verificado

- Teste com o modelo real: o corte do raciocínio, a gramática JSON junto do raciocínio e a leitura de `reasoning_content` dependem da versão do llama.cpp fixada e do molde de cada modelo; os testes automáticos usam um servidor falso.
- Conferência visual das telas contra o `.pen`.
