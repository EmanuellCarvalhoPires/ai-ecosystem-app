---
name: trabalhar-com-kanban
description: "Use sempre que for trabalhar com o Kanban do AI Ecosystem: executar um ticket, uma coluna ou um board inteiro, ou qualquer pedido que cite tickets, cards, colunas ou as tools kanban_*. Orienta a mover o card para Em Andamento ao iniciar e para Concluído ao terminar, ler o campo Contexto e Regras, comentar o que foi implementado e perguntar ao final se o usuário quer gerar o instalador, o executável ou refazer a build."
---

# Trabalhar com o Kanban

Esta skill vale para qualquer trabalho em tickets do Kanban do AI Ecosystem (um ticket, uma coluna ou o board inteiro). Siga os passos na ordem. As tools são as `kanban_*` do servidor MCP do AI Ecosystem; se estiverem adiadas, carregue-as antes (por exemplo com `ToolSearch select:mcp__AI-Ecosystem__kanban_get_ticket,mcp__AI-Ecosystem__kanban_update_ticket,mcp__AI-Ecosystem__kanban_add_comment`).

## 1. Ler o ticket por completo

- Ticket único: `kanban_get_ticket` com o caminho ou a chave do ticket.
- Coluna: `kanban_get_column`. Board: `kanban_get_board`. Em ambos, siga rigorosamente a ordem dos cards (campo `position`, de 1 em diante, do topo para a base) e, no board, a ordem das colunas. Depois leia cada ticket com `kanban_get_ticket`.
- Leia a descrição, o checklist, os comentários anteriores, as notas e os logs vinculados e as skills ativadas no ticket. Se o ticket pede skills (campo `skills`), carregue cada uma antes de executar.
- Leia o campo **Contexto e Regras** (`context_rules`) e siga tudo o que ele diz: são decisões, restrições e regras da demanda. Se o usuário tomar uma nova decisão no chat durante o trabalho, registre-a nesse campo com `kanban_update_ticket` (parâmetro `context_rules` com o texto completo, que substitui o atual).
- Se a nota "Contexto e Regras" do projeto for indicada na resposta (`contexto_regras_nota`), leia-a quando for relevante.

## 2. Mover para "Em Andamento" ao iniciar

Antes de mexer em qualquer coisa, mova o ticket com `kanban_update_ticket` (`ticket_path`, `board_path` e `status`). Use a coluna "Em Andamento"; se o board tiver outro nome para a etapa de execução (por exemplo "Em Desenvolvimento", "Fazendo" ou "In Progress"), use o nome correspondente ou mais semelhante, conferindo as colunas reais do board. Em coluna ou board, mova cada ticket só quando começar a executá-lo, não todos de uma vez.

## 3. Executar a demanda

Implemente o que o ticket pede, respeitando o Contexto e Regras, o CLAUDE.md (ou GEMINI.md) do projeto e as demais regras da sessão. Marque os itens do checklist com `kanban_manage_checklist` quando fizer sentido. Não faça commit nem push, a menos que o usuário peça.

## 4. Comentar o que foi implementado

Ao terminar um ticket, antes de movê-lo, registre um comentário breve com `kanban_add_comment`, neste formato exato, uma linha curta por implementação ou correção:

```
O que foi implementado:
- Descrição de uma linha de cada implementação ou correção
- Descrição de uma linha de cada implementação ou correção
```

Sem introdução, sem rodapé e sem detalhes longos. Se algo ficou pendente ou não foi verificado, acrescente a linha "Pendências:" no fim, também curta.

## 5. Mover para "Concluído"

Depois do comentário, mova o ticket com `kanban_update_ticket` para "Concluído" (ou o status de nome correspondente ou semelhante do board, como "Done", "Finalizado" ou "Entregue"). Se o trabalho não puder ser concluído (bloqueio, dúvida, falha), não mova para a conclusão: deixe em "Em Andamento", comente o motivo e avise o usuário.

## 6. Perguntar sobre instalador, executável ou build

Quando terminar a demanda de um ticket, de uma coluna ou de um board inteiro, pergunte ao usuário, antes de encerrar, se ele quer gerar o instalador, gerar o executável ou refazer a build. Adapte a pergunta ao que foi desenvolvido e ao projeto:

- App desktop (Tauri, Electron e semelhantes): "Quer que eu gere o instalador ou refaça a build do app?"
- Site ou aplicação web: "Quer que eu refaça a build e publique ou atualize o deploy?"
- Biblioteca, script ou plugin: "Quer que eu empacote ou gere a versão para distribuição?"
- Sem artefato a gerar (nota, documento, configuração): pergunte o próximo passo que fizer sentido, por exemplo revisar ou publicar, ou dispense a pergunta se nada se aplica.

Em coluna ou board, faça a pergunta uma vez, depois de concluir todos os tickets, e não a cada ticket. Não gere nada sem o sim do usuário. Descubra como gerar a build pelo CLAUDE.md (ou GEMINI.md) e pelos scripts do projeto, sem inventar comandos.
