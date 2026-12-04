# ADR 0014 - Telas dos módulos e arquivos do cofre

Data: 17/11/2026.

Status: aceito.

## Contexto

O M14 fecha a Fase 2: as telas dos módulos que já rodam no app (Kanban, Templates, Sessões de IA e Aprovações), a reorganização de Configurações e Segredos e a visualização e edição dos outros tipos de arquivo do cofre. O Obsidian continua aberto para o Obsidian Sync e os plugins ainda podem estar ativos, então o app não pode disputar a escrita com eles.

## Decisão

1. Escritor único no Kanban: a tela só grava quando a rota do módulo `ai-kanban` é `servico`. Nas rotas `plugin` e `sombra` ela é somente leitura e mostra aviso. O backend recusa toda gravação fora de `servico`; esconder o botão não basta.
2. Mover card por um comando só, `kanban_mover_card(quadro, id_card, coluna_destino, indice_destino)`. Ticket que muda de coluna passa por `ServicoKanban::editar_ticket` (atualiza o status da nota e registra a atividade) e depois é reposicionado; card simples é movido por `quadro::mover_card`. `indice_destino` é a posição na coluna de destino depois de tirar o card da origem.
3. `LayoutModulo` de três colunas (lista lateral, área principal e painel de detalhe opcional), reutilizado em Templates, Sessões de IA e Aprovações.
4. Templates pelo `ServicoMoldes::criar_nota` (regra de colisão do molde), sem verificação de rota, porque criar arquivo novo não disputa dono. A prévia usa `ServicoMoldes::preview` a cada mudança, com atraso de 300 ms.
5. Sessões de IA são só leitura: a lista lê só um prefixo de 64 KB de cada transcript; "em andamento" é sessão modificada nos últimos 5 minutos; a lista cobre 30 dias e no máximo 300 sessões; "ocultas" são as não interativas; a nota de log é achada pelo frontmatter `sessao` no índice do cofre.
6. Aprovações decididas ficam só em memória no `Aprovacoes` do núcleo (no máximo 200, com o resultado `aprovado`, `recusado` ou `expirado`, registrado no fim de `pedir`) e somem ao fechar o app.
7. Configurações e Segredos mostram uma seção por vez, escolhida no painel esquerdo; a seção ativa fica no armazém `aie2.secoes` do `localStorage`, e as outras não montam. A troca de senha e do código de recuperação saem de Segredos e vão para a seção Segurança e senha.
8. Arquivos:
   - `EXTENSOES_TEXTO` passa a `canvas`, `base`, `txt`, `csv`, `json`, `jsonl`, `html` e `htm`, com a mesma fidelidade das notas (BOM, fim de linha, versão, conflito).
   - Limites: 2 MB para texto; 50 MB para docx, xlsx e pdf; 5.000 linhas e 200 colunas por aba de xlsx e por csv, com aviso de corte.
   - Os comandos novos (`documento_docx`, `planilha_xlsx`, `pdf_texto`, `tabela_csv`, `tabela_csv_texto`) só leem, passam por `resolver_arquivo_no_cofre` e conferem extensão e tamanho antes de ler.
   - PDF abre pelo visualizador embutido do WebView2 numa URL de Blob, com a alternativa "Ver só o texto".
   - HTML tem prévia em `iframe` com `sandbox=""` (sem scripts) por `srcdoc`.
   - CSV abre no editor, com as vistas Grade e Texto.
   - Dependências novas na interface: só `@codemirror/lang-json` e `@codemirror/lang-html`.

Fora do escopo: Git e Telegram (voltam no M14.1 com os módulos opcionais), as telas de privacidade (Fase 3), as visões Calendário e Linha do tempo do Kanban e a edição de docx e xlsx (Fase 4).

## Consequências

- O Kanban do app e o do plugin nunca gravam ao mesmo tempo; para editar no app é preciso mudar a rota do módulo.
- Aprovações decididas não sobrevivem ao fechamento do app.
- Planilhas e tabelas grandes aparecem cortadas, com aviso.
- O PDF depende do visualizador do WebView2; sem ele, resta a leitura do texto.
- Esta ADR amplia a lista de extensões de texto da ADR 0013.
