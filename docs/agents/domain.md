# Domain Docs

Como as skills de engenharia devem consumir a documentação de domínio deste repositório antes de explorar ou propor mudanças.

## Antes de explorar, leia

- **`GLOSSARY.md`** na raiz deste repositório (`ai-ecosystem-app`) **e** o **`GLOSSARY.md`** na pasta do projeto no Cofre (`Projetos/AI Ecosystem - App/GLOSSARY.md`).
- **`docs/adr/`** na raiz deste repositório (`0001`–`0030`) **e** **`docs/adr/`** na pasta do projeto no Cofre (`Projetos/AI Ecosystem - App/docs/adr/`, `0031+`) que toquem a área em que você vai trabalhar.

Se algum arquivo não existir, prossiga silenciosamente sem interromper. O `/domain-modeling` (via `/grill-with-docs` ou `/improve-codebase-architecture`) cria e atualiza esses arquivos sob demanda.

## Layout

**Single-context** (com documentação complementar na pasta do projeto no Cofre):

- Vocabulário do código e módulos do app: `GLOSSARY.md` (raiz do repo) e `Projetos/AI Ecosystem - App/GLOSSARY.md` (Cofre).
- Decisões arquiteturais: `docs/adr/` (raiz do repo) e `Projetos/AI Ecosystem - App/docs/adr/` (Cofre).

## Regras de uso

- Use sempre o vocabulário canônico do `GLOSSARY.md` (em português do Brasil), evitando sinônimos listados em `_Avoid_`.
- Se uma proposta contradisser um ADR existente, sinalize explicitamente antes de seguir:
  > _Contradiz o ADR-XXXX (...), mas vale reabrir porque…_
