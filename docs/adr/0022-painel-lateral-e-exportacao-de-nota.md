# 0022 - Painel lateral com cards, variáveis no editor e exportação de nota (AIE-70)

## Contexto

Pedido: escrever uma nota com variáveis de agrupamento (`{{Grupo.campo}}`) e exportá-la com os valores no lugar, em PDF, DOCX e outros formatos, dentro de um arquivo com senha, para que a IA consiga gerar o documento sem nunca ver os valores. Também: um painel lateral direito em toda nota aberta, com cards extensíveis (Agrupamento, Sumário, Menções), e as variáveis como chips no editor.

O motor de substituição de modelos do M17 (`fill_document`, docx/xlsx com placeholders partidos em runs) está planejado em `Planos/plano-m17-substituicao.md`, mas não existe no código. A exportação da nota não depende dele: o texto da nota já é Markdown, então as referências são trocadas no próprio texto (`sintaxe.rs` do M16) e o Markdown resultante vira o arquivo de saída. O motor do M17 continua pendente e independente.

## Decisão

- **Onde a troca acontece.** Só no backend (`crates/vault/src/exportacao.rs`), com o cofre aberto. `substituir_referencias` troca as referências dos tipos de dado escolhidos (visível, dado pessoal e token; token desmarcado por padrão) e mantém as demais como referência. Qualquer referência inválida (grupo ou campo inexistente, filtro desconhecido, campo escolhido sem valor) cancela a exportação inteira antes de gravar. Respostas e erros trazem só caminhos, contagens e chaves; `PedidoExportacao` e `ItemPrevia` mascaram texto, senha e valor no `Debug`. A prévia visual é a única exceção planejada: os valores dos tipos escolhidos descem para a tela (`previa_referencias_nota`) e viram decoração do CodeMirror, nunca texto da nota.
- **Crate novo `crates/documentos`** (`ai-ecosystem-documentos`), sem dependência do cofre: recebe Markdown já preenchido e devolve os bytes. Markdown em blocos com `pulldown-cmark` (frontmatter e wikilinks tratados antes; HTML solto vira texto escapado), e um escritor por formato:
  - **MD**: o texto como está. **TXT**: texto puro com títulos, listas e tabelas legíveis. **HTML**: arquivo único com estilo embutido, tudo escapado, `javascript:` e outros esquemas viram texto.
  - **DOCX**: pacote OPC escrito direto com `zip` (já usado no projeto): estilos de título, listas, citação, código, tabelas e hiperlinks. Sem dependência nova de Word.
  - **PDF**: gerado localmente. Escolhida a crate `pdf-writer` (Typst, MIT/Apache, só escreve objetos PDF) com diagramação própria (quebra de linha, listas, tabelas, código, links), `ttf-parser` para medir os glifos e `subsetter` para embutir só os glifos usados. As fontes (Arial, com Segoe UI e Calibri de reserva, e Consolas no código) vêm da pasta de fontes do Windows em tempo de execução, não do binário. Se nenhuma for achada, o PDF falha com mensagem clara e os demais formatos seguem. Alternativas descartadas: `printpdf` (o caminho HTML puxa um motor de layout inteiro), `genpdf` (exige arquivos de fonte próprios) e imprimir pelo WebView (sem API estável no Tauri 2 e depende de janela visível).
  - **7z com senha**: `sevenz-rust2` 0.27 com os recursos `aes256` e `compress` (Rust puro, Apache-2.0). AES-256 com a chave derivada de SHA-256 (o formato do 7-Zip), cabeçalho cifrado (nem o nome do arquivo aparece sem a senha), LZMA2. Alternativas descartadas: `zip` com `aes-crypto` (o pedido é `.7z`) e chamar o `7z.exe` (dependência externa e senha na linha de comando). O teste abre o arquivo com a senha certa e falha com a errada.
- **Senha.** Aleatória (16 caracteres de um alfabeto de 64 símbolos sem os ambíguos, `getrandom`) ou digitada (mínimo de 12). O app não a guarda: ela só existe na memória do diálogo e na conclusão. Com senha aleatória o botão Exportar só libera depois de copiar a senha (botão Copiar ou Ctrl+C sobre ela). Nome do arquivo sem sobrescrever: se já existir, sai `nome (2).ext`.
- **Chips no editor** (`ui/src/editor/chipsVariaveis.ts`). `{{Grupo.campo}}` e `{{group:Grupo:campo}}` aparecem como chip "Grupo · campo" (ícone `folder-key`), por `Decoration.replace` com `atomicRanges`: o cursor não entra no chip e Backspace apaga a referência inteira; o cursor fica depois do chip ao confirmar o autocompletar. Estados: normal, hover, selecionado, sem valor (aviso) e prévia. Só no modo de leitura; no modo fonte o texto aparece como está. Código e frontmatter não viram chip. O texto do arquivo não muda.
- **Prévia visual**: troca os chips pelos valores só na tela, com a edição pausada (`EditorState.readOnly`), e termina ao trocar de nota, travar o cofre ou clicar em "Encerrar prévia".
- **Painel lateral**: o painel direito da casca (que já existia, com abas) vira uma coluna de cards (`CardRecolhivel`): Agrupamento, Sumário, Menções e Links de saída (recolhido). Novos cards entram com o mesmo molde. Largura 320 px (`--panel-right-width`) e aberto por padrão; o botão de alternar que já existia na barra de abas continua.
- **Sintaxe copiada**: `{{Grupo.campo}}`, como decidido no ticket; o backend e o chip entendem também `{{group:Grupo:campo}}` (AIE-53).

## Limites conhecidos

- PDF depende de uma fonte TrueType instalada no Windows. Emojis e símbolos fora da fonte saem como `?`. Sem hifenização.
- DOCX e PDF não trazem imagens (as imagens embutidas da nota são omitidas), nem notas de rodapé, nem destaque de sintaxe nos blocos de código.
- Não foi aberto o DOCX no Word nem o PDF em outros leitores além do PyMuPDF; a validade do pacote foi conferida por XML bem formado e pela leitura do PDF.
- O motor de substituição do M17 (modelos DOCX/XLSX/JSON e a tool `fill_document`) segue pendente.
