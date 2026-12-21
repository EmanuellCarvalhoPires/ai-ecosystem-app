---
name: learn
description: "Transforma a conversa atual, uma pasta local, uma URL ou anotações numa Skill aprendida do AI Ecosystem: skill enxuta (só SKILL.md) ou base de conhecimento com references/, gravada pela tool skill_manage no escopo global (Cofre) ou do Repositório. Use quando o usuário disser /learn, 'aprende isso', 'vira skill', 'guarda esse procedimento como skill' ou pedir para capturar um processo para reaproveitar em outras sessões e em outros agentes (Claude Code, Antigravity e Codex)."
---

# /learn — capturar uma Skill aprendida

Uma **Skill aprendida** é um procedimento reaproveitável, mantido pelo app AI Ecosystem e espelhado para Claude Code, Antigravity e Codex. Ela guarda **lições e passos**, nunca a história de um incidente.

As tools ficam no índice do app: chame `tools_run` com `{"id": "skill_manage", "args": {...}}` e `{"id": "skill_usage_status", "args": {...}}` (o schema completo sai em `search {"tool": "skill_manage"}`).

## 1. Entender a fonte

- **Conversa atual**: extraia o que funcionou (comandos, ordem dos passos, armadilhas e como evitá-las). Ignore tentativas que falharam, a não ser que virem uma regra ("não faça X porque Y").
- **Pasta local**: leia só os arquivos que explicam o processo (README, scripts, configurações). Não copie segredos nem Arquivos sensíveis (`.env`, chaves, credenciais).
- **URL**: leia a página e resuma o procedimento com as suas palavras; guarde o link em `references/` quando precisar dele.
- **Anotações do usuário**: organize em passos e regras.

Se a fonte não deixar claro o objetivo da skill, pergunte uma vez antes de gravar.

## 2. Escolher o formato e o escopo

- **Skill enxuta** (padrão): só `SKILL.md`, até umas 150 linhas.
- **Base de conhecimento**: `SKILL.md` curto com o roteiro e o índice, e o detalhe em `references/` (no máximo uns 10 arquivos), modelos em `templates/`, scripts em `scripts/` e imagens em `assets/`.
- **Escopo**: `global` (vale em qualquer pasta, guardada no Cofre em `Knowledge/Skills Aprendidas/`) ou `repo` (só de um Repositório, em `<repo>/.agents/skills/` espelhada em `<repo>/.claude/skills/`; envie `repo` com o caminho absoluto). Procedimento de um projeto específico vai em `repo`.

## 3. Conferir se já existe

Rode `skill_usage_status` (com `repo` quando for o caso) e veja se já há uma skill parecida. Se houver, prefira melhorar a existente a criar outra.

## 4. Gravar com `skill_manage`

- **Nome**: minúsculas, números e hífens (ex.: `publicar-release`).
- **Descrição**: no máximo **60 caracteres**, dizendo quando usar (ex.: "Publica release do app com tag e changelog"). Acima disso a tool recusa.
- **Criar**: `{"action": "create", "scope": "global", "name": "...", "description": "...", "content": "<corpo do SKILL.md em Markdown>", "provenance": "learn"}`. Sempre envie `"provenance": "learn"`: a skill nasceu de um pedido do usuário e fica fora da poda automática do Curador (que só arquiva skills criadas pelo agente).
- **Editar algo que já existe**: primeiro `{"action": "read", "name": "...", "path": "SKILL.md"}` (a leitura prévia é obrigatória), depois `patch` (`old_text` único + `new_text`, ou `description`), `write_file` (`path` em `references/`, `templates/`, `scripts/` ou `assets/` + `content`) ou `remove_file`.
- **Aposentar**: `read` e depois `archive` (vai para `.archive/`, recuperável).

## 5. Regras de conteúdo

- Escreva **lições no imperativo** ("Rode X antes de Y"), não narrativa ("ontem o PR #12 quebrou..."). Sem datas, números de PR ou relatos de incidente: o linter avisa.
- Corpo do `SKILL.md` abaixo de 24 mil caracteres; o resto vai para `references/`.
- Nada de segredos, tokens ou dados pessoais: o app redige o que reconhecer, mas não confie nisso.
- Nunca mexa em skills manuais (as que o usuário criou à mão): o app não as sobrescreve nem remove, e a tool recusa nomes que colidem com elas.

## 6. Fechar

Diga ao usuário em uma linha o nome, o escopo e onde a skill ficou, e repasse os avisos do linter que a tool devolveu. Toda mudança fica no Registro de mutações do app e pode ser desfeita lá.
