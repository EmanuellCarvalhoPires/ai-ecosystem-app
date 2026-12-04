# 0029 - Grok Build (janela de agentes) como terceiro agente

Data: 02/12/2026. Situação: aceita.

## Contexto

O pedido era deixar o Grok Build com as mesmas integrações do Claude Code e do Antigravity: MCP, hooks, logs de sessão, relatório de uso, skills, questionário inicial e interface. A primeira versão do código tratava o Grok Build como uma CLI (`grok`, `~/.grok`, `config.toml`), mas o Grok Build instalado nesta máquina (3.32.25) é outro produto: uma janela de agentes derivada do Cursor (`%LOCALAPPDATA%\Programs\cursor\Cursor.exe`, pasta de dados `~/.cursor`). O `bin\grok-build.cmd` só abre a janela; não existe modo sem janela (`-p`).

Tudo abaixo foi conferido no código do programa instalado e numa conversa real capturada com um hook temporário (removido depois), não em documentação:

- **MCP:** `~/.cursor/mcp.json` (`mcpServers`, com `url` e `headers`). O modelo não vê as tools pelo nome `mcp__...`: ele chama a tool `CallMcpTool` (`server`, `tool_name`, `tool_args`) depois de descobri-las com `GetDynamicTools`. O `.claude.json` não é carregado como lista de servidores (só um contador de importação), então não há registro duplicado.
- **Hooks:** arquivo do usuário `~/.cursor/hooks.json` (`{"version":1,"hooks":{"<evento>":[{"command","matcher","timeout"}]}}`). Os hooks de projeto (`.cursor/hooks.json`, `.claude/settings*.json`) só rodam com o workspace confiável; os do usuário rodam sempre. O Grok Build também roda os hooks do Claude Code (`~/.claude/settings.json` sempre, os de projeto com confiança), traduzindo os eventos (`PreToolUse`→`preToolUse`, `Bash`→`Shell`).
- **Shell dos hooks no Windows:** PowerShell 5.1 (`powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -c "... | <comando>"`). Um caminho entre aspas seguido de argumentos é erro de sintaxe; o comando precisa do operador `&`.
- **Entrada dos hooks:** todo evento traz `conversation_id`, `hook_event_name`, `cursor_version`, `workspace_roots` (forma `/C:/Users/...`), `model` e `transcript_path` (nulo no começo). O `stop` traz `input_tokens`, `output_tokens`, `cache_read_tokens` e `cache_write_tokens`. As variáveis `CURSOR_VERSION` e `CURSOR_PROJECT_DIR` estão no ambiente do hook.
- **Transcript:** `~/.cursor/projects/<pasta codificada>/agent-transcripts/<id>/<id>.jsonl`, uma linha por mensagem (`role` `user`/`assistant`, blocos `text` e `tool_use`) e `{"type":"turn_ended"}` no fim do turno. Não tem id, data por linha, tokens nem resultado das ferramentas; a data vem do `<timestamp>` do pedido. A pasta codificada troca por `-` tudo que não é letra ou número (`c-Users-Pessoa-Documents-Cofre`).
- **Skills e regras:** lê `~/.cursor|.agents|.codex|.claude|.grok/skills` e usa o `CLAUDE.md` da raiz do projeto como regra.

## Decisão

O Grok Build entra como terceiro agente, só pela janela de agentes:

| Área | Como fica |
| --- | --- |
| MCP | Entrada `ai-ecosystem` em `~/.cursor/mcp.json`, com backup e gravação atômica, preservando o resto. O código TOML da versão anterior fica no repositório, sem uso. |
| Hooks | `~/.cursor/hooks.json` com `sessionStart` (`inicio`), `preToolUse` só para `Shell\|Grep\|Glob` (`pretool`), `postToolUseFailure` (`falha`), `beforeSubmitPrompt` (`configuracao`), `stop` e `sessionEnd` (`log`). Comando `& "<exe>" grok <subcomando>`. Respostas no formato do Grok Build (`additional_context`, `continue`/`user_message`); nenhum hook decide `permission`. |
| Hooks do Claude dentro do Grok | O executável do hook sai calado quando `claude <evento>` é disparado pelo Grok Build (pela entrada com `cursor_version` ou pelo ambiente `CURSOR_VERSION` + `CURSOR_PROJECT_DIR`), para não dar dica duas vezes nem com os nomes de tool errados. |
| Logs | Agente `grok` nas notas (tag `grok`). Leitor próprio do transcript; sincroniza todas as conversas na subida do módulo e a conversa do `stop`/`sessionEnd` pelo spool. A pasta do workspace vem do hook ou, sem ele, da pasta codificada conferida no disco. |
| Uso de tokens | O hook guarda o que o `stop` informa em `<dados>/logs/uso-grok/<conversa>.jsonl` (sem o prompt); a coleta do relatório junta ao pedido que começou antes de cada `stop`. |
| Sessões | Origem "Grok Build" na lista, no filtro, na contagem e no Resumo da execução; transcript e caminho do log pelo app. |
| Skills | `~/.cursor/skills` só quando não há o Claude Code (o Grok Build já lê `~/.claude/skills`). |
| Questionário | Pergunta dos agentes inclui o Grok Build; `AGENTS.md` só quando o Claude Code não foi escolhido (o `CLAUDE.md` já vale no Grok Build); aviso de Workspace Trust para os hooks de projeto. |
| Interface | Token `--cor-agente-grok`, família `grok` no AgentBadge (monograma "G": o programa não traz o logo em SVG e não copiamos arquivos de marca), autor "Grok Build" no Kanban pelo nome do cliente MCP. |

Fica de fora: motores de CLI (chat lateral do ticket, Busca com IA, botão Agents do Kanban) e animações de atividade por motor, porque o Grok Build não tem modo sem janela.

## Consequências

- O hook de configuração do Grok Build continua instalado depois do questionário, mas deixa de agir quando o marcador `configurado.json` existe.
- Sem os hooks do Grok instalados, as conversas só entram nos logs na próxima subida do módulo de logs (não há observador na pasta `~/.cursor/projects`).
- Subagentes e forks do Grok Build não aparecem: nenhuma conversa real mostrou como eles ficam gravados.
- Os hooks do Claude Code com caminho entre aspas (`"...exe" claude inicio`) falham no PowerShell do Grok Build; os escritos para `node` rodam. O silêncio do executável cobre os dois casos.
- O limite de 20 KB de saída das tools MCP vale para a CLI do Grok; na janela não foi medido.
