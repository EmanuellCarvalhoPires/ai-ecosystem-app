# ADR 0002 - Paridade do parser de notas com o MetadataCache do Obsidian

Data: 13/11/2026. Marco: M2.

## Contexto

O app não roda dentro do Obsidian, então não tem o MetadataCache. O parser do crate ai-ecosystem-index (`parser::analisar_nota`) e o resolvedor de links (`links::ResolvedorLinks`) fazem esse papel: frontmatter, tags, links, embeds, links do frontmatter, cabeçalhos, blocos `^id`, `resolvedLinks` e `unresolvedLinks`. Para saber se eles batem com o Obsidian, o teste de oráculo (`crates/index/tests/oraculo.rs`) compara o resultado do parser, nota a nota, com um dump só de leitura do MetadataCache do cofre real, gerado pelo CLI do Obsidian. O dump e o relatório ficam só na pasta temporária (`%TEMP%\ai-ecosystem-oraculo\`), fora do repositório, porque têm conteúdo de notas.

As regras abaixo vieram das diferenças do oráculo e de sondas com textos inventados, rodadas no parser do próprio Obsidian (`app.metadataCache.computeMetadataAsync`, que analisa um texto em memória sem gravar nada).

## Decisão

O parser segue estas regras:

- Linhas contadas a partir de 0 no arquivo inteiro, inclusive o frontmatter; BOM e "\r" no fim da linha são ignorados.
- Frontmatter só quando a primeira linha é "---", até a próxima linha "---"; YAML inválido ou que não é mapa fica sem frontmatter.
- O YAML do frontmatter termina com quebra de linha, então o bloco "chave: |" guarda o "\n" final como o Obsidian.
- Cerca de ``` ou ~~~ abre com até 3 colunas de recuo relativo ao conteúdo do item de lista em que está (ou depois dos ">" da citação), inclusive na própria linha do marcador ("- ```").
- A cerca só fecha com a linha de fechamento, com recuo relativo de 0 a 3 colunas; linha menos recuada ou sem ">" fica dentro do código (o Obsidian não fecha a cerca quando o item de lista ou a citação acabam).
- Código indentado (4 colunas ou mais além do conteúdo da lista, sem parágrafo aberto) é ignorado; linha recuada que continua um parágrafo é texto.
- Blocos HTML dos tipos 1 a 7 do CommonMark são ignorados inteiros (tags, links, cabeçalhos, blocos) até a linha em branco ou o texto que os fecha; o tipo 7 (tag qualquer sozinha na linha) não interrompe parágrafo.
- Tags HTML inline (abertura, fechamento e comentário `<!-- -->`) são excluídas de tags e links; o texto entre elas conta.
- Comentário %% não exclui tags nem links. Só o bloco de comentário (linha que começa com "%%" e não fecha na mesma linha, até a linha com o próximo "%%") esconde cabeçalhos e blocos `^id`.
- Matemática $$...$$ (em uma ou várias linhas) e $...$ inline excluem tags, links e cabeçalhos; o "$" inline abre antes de não espaço e fecha depois de não espaço e não antes de dígito ("$5 e $6" não é matemática).
- Cabeçalho ATX: linha com até 3 espaços, 1 a 6 "#", espaço ou tab e texto ("- # Título" e "> # Título" não são cabeçalhos); a sequência final de "#" sai quando vem depois de espaço.
- A linha é lida da esquerda para a direita e o que começa primeiro vale: wikilink que abre antes de uma crase é link ("[[a `b]]"), código que abre antes do wikilink o esconde.
- Wikilink: "[[]]" não é link; "[[ ]]" é link com destino vazio, que resolve para a própria nota; sem nada antes do primeiro "|" o destino é o texto inteiro aparado ("[[ |x]]" tem destino "|x"); "\|" de tabela tira a barra do destino.
- Link Markdown com ":" no destino não é registrado (URL, "C:\...", "arquivo.ts:20", "nota.md#a:b"), a não ser que o destino comece com "./" ou "../".
- Destino do link Markdown decodificado como o `decodeURI`: os reservados (;/?:@&=+$,#) ficam como %XX e %XX inválido (sem dois hexadecimais ou UTF-8 quebrado) descarta o link.
- Link Markdown vale mesmo com crase ou algo com cara de tag HTML no destino ("[t](a-<b>.md)").
- Tag começa num início de trecho de texto: começo da linha, depois de espaço, logo depois de código inline, matemática, HTML, link, wikilink ou escape ("\$#tag", "\\#tag").
- Tag também começa depois de delimitador de ênfase que fecha adiante na mesma linha ("**#tag**", "_#tag_", "==#tag==", "~~#tag~~", "[#tag]"); "[[#" sem fechar não conta.
- O "_" no fim da tag sai quando fecha uma ênfase "_" aberta antes, no começo de palavra ("_texto #tag_" dá "#tag"; "#tag_" sozinho fica com o "_").
- Tag não pode ser só dígitos e para na pontuação ASCII, em espaço e nos blocos Unicode U+2000 a U+206F e U+2E00 a U+2E7F; "\#" não é tag.
- Bloco `^id` só no fim da linha, sozinho ou depois de espaço, com letras, dígitos e "-".
- Resolução: caminho exato (sem diferenciar maiúsculas, com ou sem ".md"), senão nome do arquivo com o caminho do link batendo pelo fim; empate prefere a pasta da origem, depois o caminho mais curto, depois a ordem alfabética.
- Link relativo ("./" ou "../") é juntado à pasta da origem, ".." acima da raiz é ignorado e o resultado segue a busca normal (exato ou pelo fim do caminho); "/" no começo é a raiz; ".." no meio de caminho que não começa com "./" ou "../" não é resolvido.
- Link não resolvido entra em `unresolvedLinks` com o caminho antes do primeiro "#", aparado e sem o ".md" final.

## Resultado do oráculo

Rodada mais recente, com o dump gerado em 2026-11-13T17:38:32.642Z (2.239 notas Markdown no dump; 2.226 comparadas e 13 puladas). As puladas são notas do dump que já não existem no disco ou mudaram (mtime ou tamanho diferentes) depois do dump, porque o cofre continuou sendo editado. O limite é de 12 notas com diferença por categoria (0,5%).

| Categoria | Comparadas | Com diferença | Puladas | Data do dump |
| --- | --- | --- | --- | --- |
| frontmatter | 2226 | 0 | 13 | 13/11/2026 |
| tags | 2226 | 0 | 13 | 13/11/2026 |
| links | 2226 | 0 | 13 | 13/11/2026 |
| embeds | 2226 | 0 | 13 | 13/11/2026 |
| links_frontmatter | 2226 | 0 | 13 | 13/11/2026 |
| cabecalhos | 2226 | 0 | 13 | 13/11/2026 |
| blocos | 2226 | 0 | 13 | 13/11/2026 |
| resolvidos | 2226 | 0 | 13 | 13/11/2026 |
| nao_resolvidos | 2226 | 0 | 13 | 13/11/2026 |

Na primeira rodada, antes das correções, as notas com diferença eram: frontmatter 1, tags 4, links 57, embeds 0, links_frontmatter 0, cabecalhos 0, blocos 0, resolvidos 20 e nao_resolvidos 173. A tolerância do teste é de 0,5% das notas comparadas em cada categoria (12 notas com este cofre), com mais de 1.000 notas comparadas.

## Diferenças que ficaram

Nenhuma no cofre. As sondas com textos inventados mostraram estes padrões em que o parser ainda difere do Obsidian; nenhum aparece hoje nas notas do cofre:

- Cabeçalho setext (linha de texto seguida de "===" ou "---"): o Obsidian registra como cabeçalho de nível 1 ou 2; o parser não. Ficou de fora porque separar isso de tabela, lista e linha horizontal com segurança pede o modelo completo de parágrafos.
- Código inline que atravessa linhas do mesmo parágrafo (crases que abrem numa linha e fecham na seguinte): o Obsidian exclui o que está entre elas; o parser lê cada linha sozinha.
- Tag HTML inline que atravessa linhas (atributos na linha seguinte): o Obsidian exclui; o parser não.
- Pareamento de "_" no fim da tag: o parser usa uma regra simples (há "_" de abertura no começo de palavra antes da tag); em linhas com vários "_" o Obsidian às vezes tira o "_" final quando o parser não tira.
- Delimitador antes da tag: o parser só confere se o mesmo delimitador aparece adiante na linha, sem as regras completas de flanqueamento do CommonMark.
- Listas: o modelo é simplificado (não distingue "2." que não pode interromper parágrafo nem listas dentro de citação além de zerar a pilha quando o nível de ">" muda).
- Bloco de comentário %%: cercas e HTML dentro dele seguem as regras normais; o comportamento do Obsidian nesse caso não foi conferido.
- Campos não comparados pelo oráculo: `exibicao` (o Obsidian apara o apelido e, sem apelido, repete o texto do link) e a `chave` dos links do frontmatter.

## Diferenças conhecidas do motor e das tools em relação ao plugin

Estas diferenças vêm do porte do AI Vault Search e das tools do núcleo. O modo sombra do porteiro compara cada resposta do app com a do plugin e registra as diferenças no Inspector.

- Empates de ordenação: o app desempata pelo caminho da nota; o plugin, pela ordem interna do `getMarkdownFiles` do Obsidian. O comparador do sombra ignora a troca de posição entre itens de mesma pontuação (decisão do usuário em 13/11/2026). Ainda pode haver diferença quando o empate cai na fronteira de uma página (limite/offset).
- Ordem alfabética: `comparar_locale` reproduz a colação ICU (conferida com o `localeCompare` do Node em 91 nomes), mas trata "æ"/"ae" e "ß"/"ss" como iguais (no ICU diferem só no terceiro nível). O sombra não ignora.
- BM25: o índice conta notas ignoradas e de pastas excluídas nas frequências de termos, então a pontuação bruta pode diferir um pouco do plugin quando há pastas excluídas (as notas excluídas nunca aparecem nos resultados). O sombra não ignora.
- Pastas ocultas (`.trash`, `.obsidian`): o índice não as conhece, e pedi-las dá "Pasta não encontrada" em vez de "Pasta excluída". O sombra não ignora.
- Consulta devolvida pela busca: termos e prop vazios são omitidos e prop sai sempre como lista; o plugin ecoa o que recebeu. O sombra não ignora.
- Definição das tools: o catálogo do núcleo não guarda annotations, tags nem aprovacao do plugin. O sombra não compara esse dado.
- Ampliação para pastas de projeto: dispara quando o cofre não acha nada, mesmo com tag ou pasta no pedido. O comparador do sombra ignora (marca "ampliei a busca").
- `get_section` paginado: seções longas são cortadas com a dica "Seção longa: ..."; o sombra ignora. Não se aplica a PDF; em docx o número da última linha é índice de parágrafo.
- Argumentos numéricos: texto numérico ("3") é convertido como o `Number()` do JS. `linha_inicio` e `linha_fim` fracionários leem o mesmo conteúdo, mas a consulta devolvida mostra o valor arredondado para baixo (o plugin mostra 2.5). `profundidade` fracionária entre 0 e 1 usa o padrão 10 no app. O sombra não ignora.
- PDF: o texto extraído pelo lopdf difere do pdf.js em quebras de linha e espaços. `get_section` de PDF aparece como diferença no modo sombra (o comparador não ignora).

## Como repetir

Com o Obsidian aberto no cofre, gerar o dump (só lê o cofre; grava em `%TEMP%\ai-ecosystem-oraculo\metadatacache.json`):

```powershell
obsidian eval vault=Cofre "code=eval(window.require('fs').readFileSync('C:/Users/Pessoa/Documents/ai-ecosystem-app/crates/index/tests/oraculo/dump-metadatacache.js','utf8'))"
obsidian eval vault=Cofre "code=window.__aieOraculo"
```

Rodar o oráculo (o caminho do dump pode vir em `AIE_ORACULO_DUMP`; o relatório com exemplos vai para `%TEMP%\ai-ecosystem-oraculo\relatorio.txt` e o stdout mostra só as contagens):

```powershell
Set-Location "C:\Users\Pessoa\Documents\ai-ecosystem-app"
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
cargo test -p ai-ecosystem-index --test oraculo -- --ignored --nocapture
```

Notas alteradas depois do dump (mtime ou tamanho diferentes) são contadas como puladas; com muitas puladas, gere o dump de novo.
