# ADR 0001 - Índice do Vault Search: BM25 próprio em vez de tantivy

Data: 13/11/2026. Marco: M2.

## Contexto

O plano geral previa um índice tantivy para o Vault Search. O plugin atual (obsidian-ai-vault-search) ordena os resultados com um BM25 próprio, com pesos por campo (título 3, tags 1,5, up 1, corpo 1, seções prioritárias 1,5 e linhas invalidadas à parte), busca por prefixo e sinônimos. O modo sombra do M2 compara as respostas do plugin e do app.

## Decisão

Portar o BM25 do plugin para Rust (crate ai-ecosystem-index), em memória, e gravar as notas analisadas e os campos do índice em SQLite (indice-cofre.sqlite, na pasta de dados do app), para abrir sem reler o cofre. O tantivy não entra.

## Consequências

- Mesma ordem de resultados do plugin: o modo sombra pode zerar as diferenças.
- Sem dependência nova pesada; o cofre (cerca de 2.300 notas, 27 MB) cabe em memória.
- Se o cofre crescer muito, rever a decisão (tantivy ou índice em disco).
