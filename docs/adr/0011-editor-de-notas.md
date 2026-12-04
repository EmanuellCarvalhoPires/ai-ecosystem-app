# ADR 0011 - Editor de notas

Data: 16/11/2026.

Status: aceito.

## Contexto

Na Fase 2 o app vira o editor de notas. O Obsidian fica aberto só para o Obsidian Sync, então o app nunca pode reescrever o que o usuário não alterou: o arquivo em disco precisa continuar byte a byte igual fora das mudanças pedidas.

## Decisão

1. O crate `crates\notas` reúne leitura e gravação seguras de notas, propriedades de frontmatter, índice de nomes e propostas de edição, mais o módulo nativo `ai-ecosystem-notas`.
2. A tool MCP `propor_edicao_nota` (efeito cofre, exposição índice) não grava nada: registra uma proposta em memória (até 50, uma por nota, texto de até 1.000.000 bytes, perdida ao fechar o app). O diff aparece no editor e só a aceitação do usuário altera a nota; quem grava é o salvamento automático.
3. Módulos que existem só no app têm rota fixa `servico` (`MODULOS_SO_NO_APP` em `rotas.rs`).
4. Fidelidade de arquivo: UTF-8, BOM e fim de linha são preservados. O editor usa `\n` e o CRLF é restaurado ao salvar. Fim de linha misto, UTF-8 inválido e arquivos acima de 2 MB não abrem para edição. A versão da nota é o SHA-256 do texto exato em disco, e a gravação usa `gravar_se_inalterado`, com resultado de conflito.
5. Salvamento automático 1,5 s depois da última digitação e ao fechar a aba, trocar de aba ou perder o foco. Com a aba ativa, a versão em disco é conferida a cada 2 s. Em conflito aparece um banner com 3 saídas.
6. Caminho seguro: só arquivos `.md` dentro do cofre, sem `..`, sem pastas ou arquivos ocultos e sem sair do cofre por link simbólico.
7. As propriedades editam só as linhas da chave (o resto do arquivo fica byte a byte igual). Os tipos vêm do valor; objetos são só para leitura.
8. Abrir nota sem árvore: Ctrl+O, wikilink, recentes e Nova nota. A árvore de arquivos é do M12.
9. Os links usam o caminho mais curto possível, com o `ResolvedorLinks` do crate `index`. Link não resolvido cria a nota na raiz.
10. A proposta aparece em diff com `@codemirror/merge` no modo unificado, entra no histórico (Ctrl+Z desfaz) e pausa o salvamento automático.
11. Edição parcial (AIE-45): `propor_edicao_nota` aceita, no lugar de `texto`, só o delta: `edits` (lista de `{target, replacement}`; cada alvo precisa ser único na nota, senão nada é proposto e o erro diz qual item falhou), `line_start`/`line_end`/`line_text` (troca de intervalo de linhas, contadas a partir de 1) e `frontmatter` (`{set, remove, rename}`, aplicado com as mesmas funções do painel de propriedades, que preservam comentários YAML e validam o resultado). O patch é aplicado em memória (`crates\notas\src\patch.rs`) na ordem intervalo, edits e frontmatter e gera a mesma proposta de texto completo, então o diff do editor não muda. Uma edição parcial se soma à proposta pendente da mesma nota quando ela foi feita sobre a versão atual do disco; `texto` continua substituindo a proposta. Como a tool fica só no catálogo indexado (exposição índice, fora do tools/list enxuto do AIE-43), os parâmetros antigos seguem em português e os novos usam nomes curtos em inglês, seguindo o padrão do AIE-43 (`alvo`/`substituicao` são aceitos como aliases dentro de `edits`).

## Consequências

- As propostas somem ao fechar o app.
- Neste marco não há leitura renderizada, realce de código, widget de tabelas nem imagens.
- O seletor de rota em Configurações pode mostrar erro para um módulo só no app; o ajuste fica para o M14.
