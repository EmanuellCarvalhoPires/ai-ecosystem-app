# ADR 0028 - Arquitetura em dois repositórios, catálogo de módulos opcionais e hook de entrevista por módulo

Data: 02/12/2026. Origem: revisão de módulos pré-GitHub e entrevista `grill-me` de 02/12/2026. Complementa o ADR 0009 (Git nativo no Core; plugins do Obsidian descontinuados) e o ADR 0018 (hook bloqueador de configuração inicial).

## Contexto

O AI Ecosystem App cresceu para 16 áreas/módulos no mesmo workspace. Antes de publicar o código no GitHub, o usuário revisou quais módulos fazem parte integral do produto (Core) e quais devem ser opcionais e instaláveis à parte pelo próprio app, respeitando o público corporativo não-técnico (Constituição v1.3.0) e a descontinuação definitiva de todos os plugins do Obsidian (ADR 0009).

Além disso, módulos opcionais que oferecem tools de IA dependem de regras e preferências no cofre (como o app inteiro depende da configuração inicial do ADR 0018). Sem uma entrevista obrigatória no momento da instalação do módulo, os agentes trabalham com as tools novas sem alinhamento.

## Decisão

### 1. Separação em dois repositórios

1. **Repositório 1 — App Principal (`ai-ecosystem-app`, Core):** contém apenas os módulos integrais mais o **Catálogo e Gerenciador de Módulos Opcionais**:
   - `001` Núcleo e Servidor MCP (sem ponte legada do Obsidian)
   - `002` Casca, Navegação e Design System
   - `003` Cofre de Notas
   - `004` Busca e Índice
   - `006` Segredos e Environment Keys
   - `007` Documentos e Variáveis
   - `008` Kanban
   - `009` Logs, Sessões de IA e Relatório de Uso
   - `011` Agentes, Hooks, Skills e Scripts
   - `015` Qualidade, Distribuição e Operação
   - **Git Nativo** (ADR 0009 — permanece integral no Core)

2. **Repositório 2 — Módulos Opcionais (`ai-ecosystem-modulos`):** repositório dedicado com índice `catalogo.json` na raiz, um `sdk/` compartilhado e **uma pasta individual por módulo**:
   - `moldes/` — Moldes (Templates)
   - `sticky-foco-ditado/` — Sticky Notes, Fila de Foco e Ditado por voz
   - `grafo-codigo/` — Grafo de Código e `code_search` (Graphify)
   - `busca-ia-local/` — Busca com IA Local (`llama-server`, GGUF, motores alternativos e `interfaceIa`)

### 2. Remoções definitivas do app

- **014. Plugins Externos (legado Obsidian) e Telegram:** remover `crates/core/src/plugin.rs`, rotas `plugin` e `sombra`, tela `Diferencas.tsx`, `modulos.json` legado de repasse à porta 27150, opção "voltar ao plugin" e qualquer referência a Telegram AI Gateway.
- **013. Forge Preview:** garantir remoção completa de qualquer resíduo (já retirado no AIE-153).

### 3. Empacotamento, execução e fronteira de segurança dos módulos opcionais

- **Execução:** cada módulo opcional é distribuído como um pacote `.zip` pré-compilado pelo CI do Repositório 2 para Windows contendo:
  - `modulo.json` (manifesto: id, versão, compatibilidade com o Core, capacidades pedidas, tools MCP, pontos de extensão de UI, metadados da skill de entrevista);
  - executável Rust próprio (processo filho falando JSON-RPC 2.0 sobre `stdio` com o Core);
  - bundle JS/CSS de UI (usando apenas variáveis CSS do Design System Areia e ícones Lucide);
  - `skill/` (skill de entrevista de configuração, obrigatória para todo módulo que expõe tools de IA).
- **Fronteira de segurança (Princípios I e III):** os módulos opcionais acessam recursos do app **exclusivamente pela API interna do Core via JSON-RPC**, limitados às capacidades declaradas em `modulo.json` (cofre via escrita atômica, busca, logs, janelas, slots de UI, chamadas via Core). **Nenhum módulo acessa `segredos.enc` nem recebe valores reais de segredos**; toda resolução de placeholder, política, aprovação e auditoria (`uso.sqlite`/Inspector) continua dentro do Core.

### 4. Catálogo e distribuição (Princípio II — Local primeiro)

- O app possui uma tela de **Catálogo de Módulos** que consulta o `catalogo.json` do GitHub Releases do Repositório 2 **apenas sob demanda** (quando o usuário abre o Catálogo ou clica em "Verificar atualizações"). Não há chamadas de rede em segundo plano ao abrir o app.
- Instalação, atualização e desinstalação acontecem sempre por clique explícito do usuário, com verificação obrigatória de tamanho e **SHA-256** antes de ativar o pacote em `%APPDATA%\AI Ecosystem\modulos\<id>\`.
- O Catálogo também aceita instalar um pacote `.zip` local (para testes e ambientes sem acesso externo).

### 5. Skill de entrevista e hook bloqueador por módulo com tools de IA

- **Regra obrigatória:** todo módulo opcional que expõe tools de IA **deve** incluir uma skill de entrevista (`configurar-modulo-<id>`) para configurar com o usuário como os agentes devem usar as tools daquele módulo.
- **Bloqueio duplo ao instalar:** ao instalar o módulo, o Core grava a skill no cofre e ativa a pendência de configuração do módulo (`<cofre>/.claude/ai-ecosystem-app/modulos/<id>-configurado.json` ausente = pendente):
  1. **Hook bloqueador de prompt** (mesmo mecanismo do ADR 0018, em `ai-ecosystem-hook` para Claude Code `UserPromptSubmit` e Antigravity `PreInvocation`, com falha aberta em erro/timeout de 5 s ou fora do cofre): bloqueia qualquer prompt no cofre até a entrevista do módulo ser concluída;
  2. **Recusa no servidor MCP:** chamadas às tools MCP daquele módulo retornam erro orientado enquanto o marcador não existir.
- **Conclusão e desinstalação:** ao terminar a entrevista, a IA executa `ai-ecosystem-hook modulo concluir <id>`, que grava o marcador, libera o hook e habilita as tools. Ao desinstalar o módulo pelo Catálogo, o app remove automaticamente a skill, a pendência e o bloqueio.
- **Emenda à Constituição (v1.4.0):** amplia a exceção do Princípio V (que antes citava apenas o AIE-55) para cobrir também a entrevista inicial de cada módulo opcional com tools de IA.

### 6. Ordem de execução

Executar primeiro a limpeza e a extração **localmente** (remover legado `014`/Obsidian, construir o SDK + Catálogo + hook por módulo no Core, extrair os 4 módulos um a um para a pasta local do 2º repositório) e só criar/subir os dois repositórios no GitHub quando o Core e os módulos estiverem limpos e passando nos testes.

## Alternativas descartadas

- **Git nativo como módulo opcional:** descartado pelo usuário; o Git nativo (ADR 0009) permanece integral no Core.
- **Bibliotecas dinâmicas (`.dll`) em Rust:** descartado pela fragilidade de ABI e risco de um panic em módulo derrubar o processo do Core.
- **Consulta automática de atualizações ao abrir o app:** descartado para preservar rigorosamente o Princípio II (zero tráfego de rede sem ação do usuário).
- **Acesso direto dos módulos ao disco/banco sem passar pelo Core:** descartado para preservar os Princípios I (Zero-knowledge) e III (escrita atômica e escritor único).

## Consequências

- O Core fica significativamente menor e livre de código legado da transição do Obsidian (`plugin.rs`, `sombra`, `Diferencas.tsx`).
- Acoplamentos existentes precisam ser extraídos durante a migração: `core/ditado.rs` (vai para `sticky-foco-ditado`), registro estático de `code_search`/`code_node`/`code_path` em `EXPOSTAS_PADRAO` e dicas no `hook` (passam a ser dinâmicos via manifesto do módulo `grafo-codigo`), e `ui/src/interfaceIa` + leitura de logs `ia-local` (passam a usar a API de extensões do Core).
- Novos módulos futuros seguem automaticamente o mesmo SDK, Catálogo, isolamento de processo e entrevista obrigatória.
