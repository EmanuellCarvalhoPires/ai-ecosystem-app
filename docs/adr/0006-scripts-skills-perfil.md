# ADR 0006 - Scripts, Skills e Perfil Sobre mim (`ai-ecosystem-scripts`)

Data: 15/11/2026. Marco: M6.

## Contexto

Com o Vault Search (M2), o Environment Keys (M3), os plugins filhos Telegram e Git Tools (M4) e o Log Manager (M5) portados, falta retirar do plugin **AI Ecosystem** (`obsidian-ai-ecosystem`, módulo `src/runner`) e dos scripts Python de sessão do cofre três responsabilidades ligadas ao ciclo diário de uso dos agentes:

1. **Política e execução de scripts do cofre** (`ecosystem_list_scripts` e `ecosystem_run_script`), além da aposentadoria do plugin **AI Scripts** (`ai-scripts`).
2. **Sincronização das skills geradas** a partir de notas de fluxo com `skill: true` e `skill_descricao` para `<cofre>\.claude\skills` e `<cofre>\.agents\skills` (oráculo: `scripts/sincronizar_skills.py`).
3. **Montagem e injeção do perfil "Sobre mim"** no início de cada sessão do Claude Code e do Antigravity a partir das notas ligadas a `[[MOC - Sobre mim]]` (oráculo: `scripts/hook_perfil_sobre_mim.py`).

## Decisão

- **Módulo nativo `ai-ecosystem-scripts` (`crates/scripts`, biblioteca `ai_ecosystem_scripts`)**:
  - `ModuloScripts` implementa `ModuloNativo` (`FabricaScripts` / `AlcaScripts`), assumindo as tools `ecosystem_list_scripts` e `ecosystem_run_script` (`tools_assumidas() == true`).
  - Três rotas de operação:
    - `plugin`: o plugin no Obsidian responde às chamadas; o observador de notas fica desligado.
    - `sombra`: apenas `ecosystem_list_scripts` é executado em paralelo e comparado com a resposta do plugin (`comparar_na_sombra(tool) == (tool == "ecosystem_list_scripts")`), evitando dupla execução de scripts com efeitos colaterais em `ecosystem_run_script`.
    - `servico`: o app responde às duas tools, inicia o `ObservadorScripts` para regenerar skills automaticamente quando notas `.md` mudam no cofre e oculta do catálogo federado todas as tools do módulo `ai-scripts` (`modulos_do_plugin_ocultos() -> ["ai-scripts"]`: `run_ai_script`, `list_ai_scripts`, `get_script_schema` e `script_<nome>`). Chamadas a `ecosystem_run_script` passando `script_id` retornam erro explícito orientando usar `path`.
- **Importação somente leitura do plugin e restrições ligadas por padrão (`importacao`, `politica`)**:
  - `ConfigScripts::default()` inicia com `restricoes_ligadas: true`, mesmo que o plugin legado esteja com `restrictionsDisabled: true`.
  - Enquanto `importou_do_plugin` for `false`, `importacao::efetiva` lê `<cofre>\.obsidian\plugins\ai-ecosystem\data.json` (chave `scripts`) em memória e de forma estritamente somente leitura, preenchendo apenas `pastas_permitidas` (`allowedFolders`), `timeout_maximo_segundos` (`maxTimeoutSeconds`, limitado a `1..=3600`) e `interpretadores` (`interpreterPaths` para `python`, `node`, `bash` e `powershell`), nunca importando `restrictionsDisabled`.
- **Política, descoberta de interpretadores, segredos e execução (`declarados`, `politica`, `interpretador`, `executor`, `saida`, `servico`)**:
  - Com `restricoes_ligadas: true`, `politica::validar` recusa código inline (`inline-refused`), variáveis de ambiente perigosas (`PATH`, `PATHEXT`, `NODE_OPTIONS`, `PYTHONPATH`, etc. — `env-key-refused`), caminhos ou `cwd` absolutos ou que escapem do cofre por `..` ou link simbólico (`path-not-allowed`, `cwd-not-allowed`), extensões incompatíveis com a linguagem (`extension-mismatch`) e scripts fora de `pastas_permitidas` e não declarados por notas `#mcp/script` (`declarados::coletar_declarados`).
  - Marcadores `{{secret:NOME}}` (e `{{basic:...}}` / `{{bearer:...}}`) em `env` e `args` exigem o cofre de segredos disponível e destravado (`secrets-unavailable`, `secrets-locked`), são resolvidos em memória via `CofreSegredos::ambiente_com_segredos` sob o módulo `ai-ecosystem-scripts` e nunca são expostos: toda saída (`stdout` e `stderr`) passa pelo redator do cofre e por `redigir_externo`.
  - `interpretador::resolver` prioriza sobrescrita configurada, ambientes virtuais `.venv`/`venv` no `cwd` ou no cofre para Python (deixando stubs de `WindowsApps` apenas como última reserva após `py -3`), Git Bash para Bash e `pwsh`/`powershell.exe` para PowerShell.
  - `executor::executar` roda sem shell e com `CREATE_NO_WINDOW` no Windows, aplica timeout matando a árvore de processos (`taskkill /PID <pid> /T /F` via `GuardaProcesso`), limita cada canal em 2 MiB mantendo a cauda de 1 MiB e salva saídas acima de `max_chars` (padrão `4000`) em `%TEMP%\ai-ecosystem-runs\`.
- **Sincronizador de skills (`skills`, `frontmatter`, `notas`, `observador`)**:
  - `skills::planejar` varre as notas do cofre (ignorando `.obsidian`, `.trash`, `.git`, `scratch`, `Legado`, `node_modules`, `.claude`, `.agents` e `MCPs/{Tools,Requests}`), filtra `skill: true` com `skill_descricao` e gera o conteúdo idêntico byte a byte ao de `scripts/sincronizar_skills.py`.
  - `skills::sincronizar` atualiza `<cofre>\.claude\skills\<nome>\SKILL.md` e `<cofre>\.agents\skills\<nome>\SKILL.md` com gravação atômica e arquivo de marca `.gerado-pelo-cofre`, removendo pastas órfãs que possuam a marca quando a nota deixa de ter `skill: true`.
  - Sincroniza tanto pelo `ObservadorScripts` (`notify` com debounce padrão de 3 s na rota `servico`) quanto pelo hook de início de sessão (em qualquer rota, quando `skills_automaticas` está ativo).
  - **Desvios deliberados em relação ao script Python:**
    1. **Proteção de pastas manuais:** uma pasta de skill já existente **sem** o arquivo `.gerado-pelo-cofre` **nunca é sobrescrita nem removida**, sendo registrada em `RelatorioSkills::erros`.
    2. **Nome de skill duplicado vira erro:** se duas notas gerarem o mesmo slug de skill, a segunda é ignorada e o conflito é registrado em `erros` em vez de sobrescrever silenciosamente.
    3. **Texto do aviso preservado:** o cabeçalho `> Skill gerada da nota [[...]] do cofre por scripts/sincronizar_skills.py.` foi mantido idêntico byte a byte ao do Python para não reescrever todas as skills existentes na virada; trocá-lo depois é uma mudança de uma linha em `skills::gerar`.
- **Perfil "Sobre mim" e hook de início de sessão (`perfil`, `crates/hook`, `crates/core::integracao`)**:
  - `perfil::montar_perfil` reproduz a lógica exata de `scripts/hook_perfil_sobre_mim.py`: busca notas com `[[MOC - Sobre mim]]` no frontmatter em `<cofre>\Sobre mim` (ou no cofre todo como reserva), exclui `"Logins e Senhas"` e `"Contatos Telefônicos"`, ordena `"Perfil para o Claude"` primeiro e depois por nome da nota, e trunca em `30_000` caracteres.
  - O binário `ai-ecosystem-hook` (`crates/hook`, timeout failsafe de 8 s, nunca bloqueia e sempre sai com código `0`) ganha o evento `inicio`:
    - `ai-ecosystem-hook claude inicio`: sincroniza skills (se `skills_automaticas`) e imprime `{"hookSpecificOutput":{"hookEventName":"SessionStart","additionalContext":"..."}}`.
    - `ai-ecosystem-hook antigravity inicio`: lê `workspacePaths` do JSON no stdin, confere via `workspace_e_do_cofre` (aceitando caminhos Windows e URIs `file:///` com `%XX`) se algum workspace é o cofre ou subpasta dele e, somente nesse caso, sincroniza skills e devolve `{"injectSteps":[{"systemMessage":{"systemMessage":"..."}}]}` (ou `{}` fora do cofre).
  - Em `crates/core::integracao`, `instalar_hook_inicio_claude` atualiza `<cofre>\.claude\settings.local.json` (com backup prévio), removendo os dois comandos Python (`sincronizar_skills.py` e `hook_perfil_sobre_mim.py`) do `SessionStart`, preservando o grupo `ai-ecosystem-hook.mjs ai-ecosystem resumo` e adicionando `"<exe>" claude inicio`; `instalar_hook_inicio_antigravity` grava `"<exe>" antigravity inicio` em `SessionStart` dentro da chave `"ai-ecosystem"` de `~\.gemini\config\hooks.json`.

## Consequências e limites

- A abertura de sessão do Claude Code e do Antigravity deixa de invocar dois processos Python no `SessionStart`, rodando um único binário nativo em milissegundos, com paridade das skills (`20/20` planejadas e com marca `.gerado-pelo-cofre`; no Windows, `Path.write_text` do Python grava `\r\n` em disco enquanto `skills::gerar` produz `\n`, sendo o conteúdo textual idêntico em `20/20`) e paridade exata do texto do perfil (`9442` caracteres / `9702` bytes).
- Os scripts Python do cofre (`scripts/*.py`, como `contexto_tickets.py`, `log_desenvolvimento.py`, `sincronizar_skills.py` e `hook_perfil_sobre_mim.py`) permanecem no cofre e continuam podendo ser executados via `ecosystem_run_script` ou como reserva.
- **Testes reais (`crates/scripts/tests/reais.rs`)**: 8 testes marcados com `#[ignore]`, estritamente somente leitura no cofre real, imprimindo apenas contagens, nomes de skills e booleanos; rodam com `cargo test -p ai-ecosystem-scripts --test reais -- --ignored --nocapture`.

## Como usar

1. Compile o app (incluindo `ai-ecosystem-hook.exe`). Abra **Configurações > Scripts** para revisar a configuração importada do plugin (`pastas_permitidas`, `timeout_maximo_segundos`, `restricoes_ligadas`), os interpretadores detectados, o botão **Sincronizar skills agora** e instale o hook de início do Claude Code e do Antigravity.
2. Em **Configurações > Rotas**, coloque `ai-ecosystem-scripts` em `sombra` durante o período de validação e acompanhe no **Inspector** se há diferenças em `ecosystem_list_scripts`.
3. Mude a rota de `ai-ecosystem-scripts` para `servico` e **desligue o plugin AI Scripts no Obsidian**.

## Como voltar atrás

Volte a rota de `ai-ecosystem-scripts` para `plugin` (ou `sombra`) em **Configurações > Rotas** e religue o plugin **AI Scripts** no Obsidian. Para restaurar os comandos Python no `SessionStart` de `<cofre>\.claude\settings.local.json` ou remover o hook de início de `~\.gemini\config\hooks.json`, use o botão **Remover** em **Configurações > Scripts** ou restaure a cópia correspondente em `<pasta_dados>\backups\`. O `data.json` do plugin no cofre e os scripts Python em `scripts\` nunca são alterados pelo app.
