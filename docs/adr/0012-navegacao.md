# ADR 0012 - Navegação do cofre

Data: 16/11/2026.

Status: aceito.

## Contexto

No M12 o app ganha a navegação do cofre: árvore de arquivos, busca, tags, menções, grafo, favoritos e histórico. O Obsidian continua aberto só para o Obsidian Sync, então toda operação precisa preservar o que o usuário não pediu para mudar e nunca gravar em `.obsidian`.

## Decisão

1. A alça `AlcaBusca` (crate `index`) expõe o índice do Vault Search aberto ao app. Os comandos leem o índice com `AlcaBusca::ler` e `AlcaBusca::buscar`, sempre em `spawn_blocking`; com o app travado devolvem o erro "O índice do cofre não está aberto. Destrave o app.". O observador do índice avisa cada mudança e o app emite o evento `cofre-mudou` (`MudancaCofre { caminhos, tudo }`). O aviso só emite o evento: não traz a janela para a frente.
2. Comandos de navegação em `src-tauri\src\navegacao.rs`: `cofre_arvore`, `cofre_buscar`, `cofre_tags`, `cofre_notas_da_tag`, `nota_mencoes`, `nota_links_saida`, `nota_cabecalhos` e `cofre_grafo`. O cliente TypeScript fica em `ui\src\navegacao\apiNavegacao.ts`.
3. Renomear e mover (`arquivo_renomear`) atualizam os links das outras notas: só o trecho do link muda, o resto do arquivo fica byte a byte igual. Cada nota é gravada com `gravar_se_inalterado`; se mudou no disco no meio da operação, nada é gravado nela e o conflito vai no relatório (`notas_com_conflito`, `notas_com_erro`). O histórico e os favoritos acompanham o novo caminho.
4. Excluir (`arquivo_excluir`) move para `.trash` no cofre, sem sobrescrever o que já estiver lá (sufixo numérico), e tira o item dos favoritos.
5. Histórico de versões dos arquivos salvos pelo app, na pasta `historico` da pasta de dados: uma versão a cada 5 minutos no máximo, guardada por 7 dias, até 50 versões por arquivo. É de melhor esforço: erro de histórico nunca impede o salvamento. Restaurar guarda antes o conteúdo atual e grava só se o arquivo não mudou desde a leitura.
6. Favoritos em `favoritos.json` na pasta de dados do app (até 500, sem repetidos). Na primeira leitura, sem `favoritos.json`, o app importa uma única vez o `.obsidian\bookmarks.json` do cofre (só leitura; nunca grava em `.obsidian`).
7. A nota diária usa o molde `nota_diaria`: abre a nota do dia se já existir; senão cria pelo molde. O caminho vem da prévia do molde.
8. Na interface, as linhas contam a partir de 1 (ocorrências, links e resultados de busca). Os cabeçalhos mantêm a linha a partir de 0 do parser.

## Consequências

- Os comandos que leem o índice só funcionam com o app destravado.
- O histórico cobre só o que o app salva; edições feitas fora dele (Obsidian, Sync) não entram.
- Se `favoritos.json` existir, mudanças posteriores no `bookmarks.json` do Obsidian não são importadas.
- Uma nota que muda no disco durante o renomear fica com os links antigos e aparece no relatório para o usuário resolver.
