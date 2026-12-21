# AI Ecosystem App

App desktop que abre e indexa o cofre de notas e expõe tools aos agentes de IA.

## Language

### Proteção e segredos

**Arquivo sensível**:
Qualquer arquivo ou pasta de credenciais, chaves privadas ou cofre cifrado (como `.env*`, `segredos.enc`, `.ssh`, `*.pem`, `*.key` ou `plugins/*/data.json`) que fica fora de toda busca, índice, leitura por **Módulos opcionais** e stage automático do Git.
_Avoid_: Arquivo bloqueado, credencial (quando se fala do arquivo no disco)

### Arquitetura do app

**Módulo nativo**:
Um módulo integral compilado dentro do app principal que implementa `ModuloNativo` e responde diretamente às suas tools no servidor MCP.
_Avoid_: Plugin interno, serviço nativo

**Módulo opcional**:
Um pacote `.zip` instalável pelo Catálogo (executável Rust em processo filho JSON-RPC sobre `stdio`, manifesto `modulo.json` e skill de entrevista obrigatória quando expõe tools de IA) que conversa com o Core apenas pelas capacidades declaradas, sem acesso direto a segredos.
_Avoid_: Plugin, extensão, add-on

### Busca de contexto sobre código

**Repositório**:
Uma pasta de código-fonte. Pode ou não ter um **Grafo de código**, e pode ou não pertencer a um **Projeto**.
_Avoid_: Projeto (quando se fala só do código), code base

**Projeto**:
A pasta de um trabalho no cofre, que pode reunir a **Documentação Speckit** e apontar para um **Repositório**.
_Avoid_: Repositório

**Grafo de código**:
O mapa de símbolos e das relações entre eles que o Graphify gera para um **Repositório**.
_Avoid_: Graph, índice

**Documentação Speckit**:
As notas de especificação, plano, contratos e tarefas de um **Projeto**, organizadas por módulo.
_Avoid_: Docs, documentação (sozinho)

**Vínculo do projeto**:
O arquivo `.graphify` na pasta do **Projeto** que diz a qual **Repositório** ele pertence. É o que liga um **Projeto** ao seu **Repositório** e ao **Grafo de código**.
_Avoid_: Ponte, link

**Módulo**:
Uma parte do produto descrita na **Documentação Speckit** de um **Projeto**, com especificação, plano, dados e contratos e tarefas próprios, e ligada a arquivos do **Repositório**.
_Avoid_: Feature, componente

**Arquivo candidato**:
Um arquivo do **Repositório** apontado como provável de ser necessário para um pedido de implementação, com motivo e grau de confiança. Pode vir do **Grafo de código** ou ser citado na **Documentação Speckit**. Não garante que a lista está completa.
_Avoid_: Arquivo certo, arquivo necessário

**Confiança**:
O grau de certeza de um **Arquivo candidato**: **alta**, **média** ou **baixa**. Não é uma probabilidade.
_Avoid_: Pontuação, score

**Duvidoso**:
Um **Arquivo candidato** de confiança **baixa**. Não entra no grupo **editar**: vai para uma lista à parte, de uma linha por arquivo.
_Avoid_: Palpite

**Grupo de candidatos**:
O papel esperado de um **Arquivo candidato** no pedido: **editar**, **ler como referência** ou **teste**.
_Avoid_: Categoria, tipo

### Aprendizado e memória

**Aprendizado**:
O **Módulo nativo** do Core que mantém a **Memória curada**, o **Recall episódico**, as **Skills aprendidas**, o **Revisor em segundo plano**, o **Curador** e o **Registro de mutações**, compartilhados entre Antigravity, Claude Code, Codex e Grok Build, sem agente nem LLM local (ADRs 0031 a 0033).
_Avoid_: Módulo opcional de memória, agente de aprendizado

**Memória curada**:
Conjunto enxuto e limitado por orçamento de fatos declarativos duráveis sobre o usuário, o ambiente global e cada **Projeto**, mantido como fonte única da verdade entre todos os agentes.
_Avoid_: Auto memory, notas soltas, contexto bruto

**Snapshot congelado**:
Cópia fixa da **Memória curada** injetada uma única vez no início de uma sessão para preservar o cache de prompt; alterações feitas durante a sessão só entram em vigor na próxima.
_Avoid_: Contexto dinâmico, memória ao vivo

**Recall episódico**:
Busca sob demanda sobre o histórico estruturado de sessões passadas de todos os agentes para recuperar decisões e detalhes que não cabem na **Memória curada**.
_Avoid_: Resumo de chat, memória de longo prazo

**Skill aprendida**:
Procedimento reutilizável por classe de tarefa, estruturado em regras diretas e referências temáticas opcionais, gerado ou refinado a partir da experiência real e sincronizado entre os agentes instalados.
_Avoid_: Prompt salvo, log de incidente, macro

**Revisor em segundo plano**:
Processo assíncrono que avalia sessões com atividade acumulada ou encerradas para propor e aplicar atualizações na **Memória curada** e em **Skills aprendidas** sem bloquear a conversa ativa.
_Avoid_: Agente local, daemon de IA, cron de resumo

**Curador**:
Rotina de manutenção do ciclo de vida das **Skills aprendidas** que transita skills sem uso para obsoletas ou arquivadas de forma recuperável e, sob demanda, consolida skills estreitas em skills guarda-chuva.
_Avoid_: Faxineiro, limpador automático

**Registro de mutações**:
Histórico somente-adição de cada criação, edição, arquivamento ou remoção em **Memória curada** ou **Skills aprendidas**, guardando o estado anterior para desfazer em um clique.
_Avoid_: Log de texto, backup manual

### Captura de página

**Captura de página**:
Imagem gerada pela renderização isolada de uma URL web por um **Módulo nativo**, entregue aos agentes de IA sem capturar o monitor ou janelas do usuário.
_Avoid_: Print, screenshot de tela, foto da tela
