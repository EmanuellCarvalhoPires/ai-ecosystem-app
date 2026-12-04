# ADR 0010 - Temas, trechos CSS e casca da interface (M10)

Data: 16/11/2026.

## Contexto

O marco M10 troca a interface por uma casca no estilo do Obsidian e permite trocar a aparência do app. A aparência precisa mudar sem recompilar, sem dar a um tema o poder de rodar código e sem que um arquivo ruim deixe o app inutilizável.

## Decisão

- Os temas instalados ficam em `%APPDATA%\AI Ecosystem\temas\<id>\`, um por pasta, com `manifest.json` (nome, autor, versão, modos e descrição) e `theme.css`. O id é o nome do tema sem acentos, em minúsculas e com hífens.
- Os trechos CSS soltos ficam em `trechos\`. A escolha do usuário (tema ativo, modo sistema/claro/escuro e trechos ligados) fica em `aparencia.json`.
- Quatro temas vêm embutidos no app (`areia`, `salvia`, `azul-suave` e `lavanda`) e não podem ser removidos. A Areia é o padrão e vale para qualquer escolha que aponte para um tema que sumiu. Um tema instalado não pode usar o nome de um tema incluído.
- Um tema só redefine variáveis CSS, nos blocos `:root`, `[data-theme="light"]` e `[data-theme="dark"]`. O app recusa `@import`, `url(...)` que aponte para a internet (`http:`, `https:`, `ftp:` ou `//`) e `</style`. `url(data:...)` e caminhos locais continuam valendo.
- Limites de tamanho: 512 KB para o `theme.css` de um tema e 128 KB para um trecho. Pasta de tema inválida não derruba a lista: aparece como ignorada, com o motivo.
- O editor visual só grava variáveis de uma lista fechada, com o valor conferido (cores hexadecimais, raios em pixels, fontes e sombras com caracteres limitados), e salva o resultado como um tema instalado.
- Os temas do Obsidian não são compatíveis: eles dependem das classes e dos seletores internos do Obsidian, que o app não tem.
- A casca mostra só os módulos que existem no app. A janela mantém a moldura nativa do Windows.

## Consequências

- Instalar, remover e trocar de tema é copiar ou apagar uma pasta; não exige reiniciar o app.
- Um tema não executa código nem busca arquivos na internet, só muda cores, fontes, raios, sombras e traço dos ícones.
- Os valores da Areia precisam continuar iguais aos de `ui/src/estilos/tokens.css`; um teste do núcleo confere.
- Tema do Obsidian precisa ser refeito como tema do AI Ecosystem (ou recriado no editor visual).
