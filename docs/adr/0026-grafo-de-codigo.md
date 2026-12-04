# 0026 - Grafo de código: camada fina sobre o Graphify (AIE-211)

Data: 01/12/2026. Situação: aceita. Substituída em parte pela [0027](0027-code-search-texto-como-motor-e-porta-unica-do-grafo.md): o MCP `graphify` deixa de ser mantido e as tools `code_search`, `code_node` e `code_path` passam a ser a porta de consulta do grafo.

## Contexto

O Graphify gera o grafo de conhecimento do repositório em `graphify-out/` (`graph.json`, `GRAPH_REPORT.md`, `graph.html`) e o MCP `graphify` responde consultas sobre ele. No teste com este repositório (19.286 nós, 54.985 arestas), apareceram cinco problemas que regra escrita não resolve:

1. Sem `project_path`, o MCP parte do cofre e responde "graph.json not found".
2. O grafo só reflete o commit do build; mudanças posteriores (commitadas ou não) não aparecem, e nada avisa.
3. O grafo não liga a interface (`invoke("x")` no TypeScript) aos comandos Tauri (`#[tauri::command] fn x` no Rust), que é o caminho mais importante deste app.
4. Os nós centrais e as travessias são poluídos por bibliotecas externas (`react`, `lucide-react`, `vitest`), por referências sem arquivo (um `T` genérico liga tudo que o usa) e pelo `.specify/`.
5. Com dois servidores MCP de tools parecidas, o agente erra a escolha, e o uso do `graphify` não aparece no Inspector.

## Decisão

Crate `crates/codigo` (`ai-ecosystem-codigo`), módulo nativo só do app (`MODULOS_SO_NO_APP`, rota fixa `servico`), com quatro tools no catálogo indexado (`tools_run`, categoria `codigo`, registradas no Inspector, classificadas como Busca no porteiro):

| Tool | Efeito | O que faz |
| --- | --- | --- |
| `code_impact` | leitura | Travessia reversa (calls, imports, references, implements...) a partir de um símbolo, `arquivo::símbolo`, id ou arquivo; atravessa as pontes Tauri; separa os testes; busca o nome no código real para mostrar usos que o grafo não ligou; avisa se o arquivo do alvo mudou depois do grafo. |
| `code_graph_status` | leitura | Acha o grafo e compara o commit do build com o HEAD, lista os arquivos de código mudados depois do grafo e o `.needs_update`; mostra a última atualização pedida. |
| `code_tauri_links` | leitura | Pares `invoke` ↔ `#[tauri::command]` lidos do código atual, com os soltos dos dois lados. |
| `code_graph_update` | externo | Atualiza o grafo em segundo plano, com tempo-limite, uma vez por repositório; grava só em `graphify-out/`. |

Regras:

- **Camada fina:** o módulo lê o `graph.json` e chama a CLI do Graphify; nunca reimplementa extração, clusterização nem o `graph.html`. O MCP `graphify` continua para consultas abertas de estrutura.
- **Localização:** sem `path`, usa o único repositório com `graphify-out/graph.json` entre os arquivos `.graphify` do cofre (AIE-210) e as Pastas de Projeto; com `path`, aceita caminho dentro do repositório (sobe até o grafo), nome do projeto ou o `.graphify`. Ambiguidade devolve a lista.
- **Ruído:** fica fora das análises por padrão (`include_noise` inclui) e nunca é atravessado: nós `ref_*`, de `package.json`/`Cargo.toml`, sem arquivo, com caminho fora do repositório e de `.specify/`.
- **Pontes Tauri:** lidas do código-fonte a cada chamada (não dependem do grafo estar em dia). O atributo só conta no começo da linha, para não pegar citações em comentários e textos.
- **Atualização:** só a pedido (tool), nunca automática. O `graphify update .` do repositório inteiro trava no resolvedor de chamadas cruzadas (medido: 15 min sem terminar com ~1.000 arquivos Rust + TS). O modo padrão (`changed`) pega os arquivos de código mudados depois do grafo pelo git, agrupa por bloco (`crates/<nome>`, `src-tauri`, `ui/src/<pasta>`, até 40 arquivos) e roda o script embutido `atualizar_por_blocos.py` com o Python do Graphify (`graphify-out/.graphify_python`): para cada bloco, `graphify.watch._rebuild_code(changed_paths=...)`, que reextrai só esses arquivos, resolve contra os nós já gravados e reagrupa reaproveitando as comunidades e os nomes (medido: ~13 s para 2 arquivos sem agrupar, ~65 s para um bloco com agrupamento). `mode: "full"` mantém o `graphify update .` para repositórios pequenos. Dependemos de uma função interna do Graphify (`_rebuild_code`); se ela mudar, o script falha com a mensagem do Python no `code_graph_status`, e o modo `full` continua disponível.
- **Cache:** o grafo é relido quando o arquivo muda (cache por data e tamanho).

## Consequências

- O agente usa uma porta só (`tools_run`) para impacto de mudança, sem configurar caminho.
- `code_impact` responde em ~0,5 s no grafo deste repositório (a primeira leitura do `graph.json` de 20 MB entra no tempo; as seguintes usam o cache).
- A busca de usos no código acha homônimos: a resposta diz isso e pede conferência.
- Conferência à mão: `cargo run -p ai-ecosystem-codigo --example consultar -- <repositório> <tool> '<args JSON>'`.
