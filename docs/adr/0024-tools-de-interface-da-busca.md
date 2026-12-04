# 0024 - Tools de interface da busca com IA

- Data: 01/12/2026
- Ticket: AIE-72
- Situação: aceita

## Contexto

A busca com IA (`docs/adr/0020-busca-com-ia-local.md`) só respondia em texto. Para "onde está esse arquivo?" a pessoa quer **ver** o arquivo na árvore; para "abre esse arquivo" quer que ele apareça na tela. As decisões vêm da entrevista do ticket AIE-72.

## Decisões

### Sete tools, mesmo protocolo dos três motores

`destacar_na_arvore`, `abrir_arquivo`, `abrir_pasta`, `abrir_kanban` (quadro, ticket pela chave, coluna), `abrir_tela`, `preencher_busca` e `abrir_no_windows`. Entram no laço de agente (`crates/busca/src/agente.rs`) quando o `ContextoAgente` traz a `interface` (o app sempre traz), para a IA local, o Claude Code e o Antigravity, em qualquer escopo. **Ficam fora do MCP exposto** aos agentes. O prompt só descreve as tools de interface quando a conversa as tem (`prompt_interface.md`, placeholder `{{TOOLS_INTERFACE}}`).

### Validação no backend, execução na casca

- `crates/busca/src/interface.rs` (puro, testado sem o Tauri): valida os argumentos (`preparar`), resolve o caminho com a grafia real das letras (a árvore compara ao pé da letra) e confere quadros e tickets reais (`resolver_kanban`).
- `src-tauri/src/busca_interface.rs` implementa o trait `Interface`: emite o evento `interface-ia` com a ação pronta (JSON com a marca `acao`) e, para `abrir_no_windows`, chama o `ShellExecuteW`. A casca (`ui/src/casca/Casca.tsx`) ouve o evento, abre o painel na visão certa (`mostrarVisaoNoPainel`) e passa o pedido à árvore (`PedidoDestaqueArvore`), à Busca (`pedidoConsulta`) e ao quadro (`ui/src/interfaceIa/pedidoKanban.ts`, um armazém fora do React porque a aba pode ainda não existir).
- A ação **roda na hora**. A árvore expande as pastas, seleciona, rola até o item e faz um destaque temporário (`ui/src/interfaceIa/destaque.ts`: anel que assenta numa barra de acento, 2,8 s; parado com movimento reduzido). O chat recua para o canto, deixando o app à vista, e o botão do topo o devolve ao centro.
- O passo no chat ganha o botão **"Mostrar de novo"** (`busca_interface_mostrar`), que repete a ação passando de novo pela validação.

### Segurança

- Credenciais (`.env`, chaves, `.ssh`, cofre de segredos) são recusadas em todas as tools, antes e depois de resolver o caminho. Caminho com `..` é recusado.
- Árvore, editor e visualizador só mostram o **cofre**; caminho de fora dele só vale para `abrir_no_windows`, e só dentro do escopo marcado no chat (a mesma regra do `ler`).
- Documentos, planilhas, PDFs, imagens, vídeos, texto e pastas abrem direto no programa padrão. Executáveis e scripts (`.exe`, `.bat`, `.cmd`, `.ps1`, `.msi`, `.lnk`, `.vbs`, `.js`, `.py`, `.sh`, `.jar`, `.url`, `.dll`...) e documentos do Office com macros (`.docm`, `.xlsm`, `.pptm`...) **não abrem**: viram uma proposta (`TipoAcao::AbrirPrograma`) com o caminho exato, que só roda se a pessoa aprovar o cartão no chat, uma por vez, como as demais ações (`acoes.rs`). O "Mostrar de novo" nunca abre esses tipos.
- O texto lido (arquivo, página, ticket) continua sendo dado: o máximo que uma instrução escondida nele consegue é pedir para mostrar algo na tela.

## Consequências

- `windows` do `crates/busca` ganhou a feature `Win32_UI_WindowsAndMessaging` (para o `ShellExecuteW`).
- `ContextoAgente` ganhou o campo `interface`; quem não tem tela (testes, exemplos) passa `None` e as tools não existem.
- Em janela estreita (até 720 px) o chat continua ocupando a janela inteira; o recuo só vale em janela larga.
