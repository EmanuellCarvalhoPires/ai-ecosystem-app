// Ações do Kanban com histórico de desfazer e refazer (AIE-51).
//
// Cada função chama o comando do app como antes e, se deu certo, registra no
// histórico do contexto ativo (o quadro visível) como a ação do usuário se desfaz
// e se refaz. Só o que o usuário faz pela interface entra aqui; as mudanças da IA
// por MCP não passam por estas funções.
import { historicoApp } from "../../historico/historicoAcoes";
import {
  kanbanArquivarTicket,
  kanbanAtualizarTicket,
  kanbanChecklist,
  kanbanColunaConcluida,
  kanbanAnexar,
  kanbanLerAnexo,
  kanbanMoverCard,
  kanbanMoverColuna,
  kanbanRemoverAnexo,
  kanbanRestaurarTicket,
  type AcaoChecklist,
  type Anexo,
  type ItemChecklist,
  type PatchTicket,
  type Quadro,
  type Ticket,
} from "./apiKanban";
import { encontrarAnexoAdicionado } from "./ticket/descricaoImagens";

/** Identificador do contexto de histórico de um quadro Kanban. */
export function contextoDoQuadro(caminho: string): string {
  return `kanban:${caminho}`;
}

/** Patch inverso que devolve os campos alterados em `patch` ao valor que tinham em `antes`. */
export function inversoPatchTicket(antes: Ticket, patch: PatchTicket): PatchTicket {
  const inverso: PatchTicket = {};
  if (patch.titulo !== undefined && antes.title !== undefined) inverso.titulo = antes.title;
  if (patch.status !== undefined) inverso.status = antes.status;
  if (patch.descricao !== undefined) inverso.descricao = antes.description ?? "";
  if (patch.etiquetas !== undefined) inverso.etiquetas = [...(antes.labels ?? [])];
  if (patch.membros !== undefined) inverso.membros = [...(antes.members ?? [])];
  if (patch.prazo !== undefined) inverso.prazo = antes.dates?.due ?? "";
  if (patch.concluido !== undefined) inverso.concluido = Boolean(antes.dates?.completed);
  if (patch.assignee !== undefined) inverso.assignee = antes.assignee ?? "";
  if (patch.datas !== undefined) inverso.datas = { ...(antes.dates ?? {}) };
  if (patch.capa !== undefined) inverso.capa = antes.coverColor ?? "";
  if (patch.agentModel !== undefined) inverso.agentModel = antes.agentModel ?? "";
  if (patch.agentEffort !== undefined) inverso.agentEffort = antes.agentEffort ?? "";
  if (patch.contextoRegras !== undefined) inverso.contextoRegras = antes.contextRules ?? "";
  if (patch.camposPersonalizados !== undefined) {
    inverso.camposPersonalizados = { ...(antes.customFields ?? {}) };
  }
  return inverso;
}

/** Rótulo legível de um `PatchTicket` para os avisos de desfazer e refazer. */
export function rotuloPatchTicket(patch: PatchTicket, concluidoAntes = false): string {
  if (patch.status !== undefined) return "mudar status";
  if (patch.descricao !== undefined) return "editar descrição";
  if (patch.concluido !== undefined) return concluidoAntes ? "reabrir card" : "concluir card";
  if (patch.titulo !== undefined) return "editar título";
  if (patch.etiquetas !== undefined) return "alterar etiquetas";
  if (patch.membros !== undefined) return "alterar membros";
  if (patch.datas !== undefined || patch.prazo !== undefined) return "alterar datas";
  if (patch.capa !== undefined) return "alterar capa";
  if (patch.camposPersonalizados !== undefined) return "editar campos personalizados";
  if (patch.agentModel !== undefined || patch.agentEffort !== undefined) return "alterar agente do ticket";
  if (patch.assignee !== undefined) return "alterar responsável";
  if (patch.contextoRegras !== undefined) return "editar contexto e regras";
  return "editar ticket";
}

/** `kanbanAtualizarTicket` com registro de desfazer e refazer no histórico ativo. */
export async function atualizarTicketComHistorico(
  antes: Ticket,
  caminhoQuadro: string,
  patch: PatchTicket,
  rotulo: string = rotuloPatchTicket(patch, Boolean(antes.dates?.completed)),
): Promise<Ticket> {
  const salvo = await kanbanAtualizarTicket(antes.filePath, caminhoQuadro, patch);
  const inverso = inversoPatchTicket(antes, patch);
  historicoApp.registrarNoAtivo({
    rotulo,
    desfazer: async () => void (await kanbanAtualizarTicket(antes.filePath, caminhoQuadro, inverso)),
    refazer: async () => void (await kanbanAtualizarTicket(antes.filePath, caminhoQuadro, patch)),
  });
  return salvo;
}

/** Move um card e registra o movimento. O índice é a posição final na coluna. */
export async function moverCardComHistorico(
  quadro: string,
  idCard: string,
  origem: { coluna: string; indice: number },
  destino: { coluna: string; indice: number },
): Promise<Quadro> {
  const atualizado = await kanbanMoverCard(quadro, idCard, destino.coluna, destino.indice);
  historicoApp.registrarNoAtivo({
    rotulo: "mover card",
    desfazer: async () => void (await kanbanMoverCard(quadro, idCard, origem.coluna, origem.indice)),
    refazer: async () => void (await kanbanMoverCard(quadro, idCard, destino.coluna, destino.indice)),
  });
  return atualizado;
}

/** Move uma coluna e registra o movimento. */
export async function moverColunaComHistorico(
  quadro: string,
  nome: string,
  indiceOrigem: number,
  indiceDestino: number,
): Promise<Quadro> {
  const atualizado = await kanbanMoverColuna(quadro, nome, indiceDestino);
  historicoApp.registrarNoAtivo({
    rotulo: "mover coluna",
    desfazer: async () => void (await kanbanMoverColuna(quadro, nome, indiceOrigem)),
    refazer: async () => void (await kanbanMoverColuna(quadro, nome, indiceDestino)),
  });
  return atualizado;
}

/** Marca ou desmarca uma coluna como concluída e registra a mudança. */
export async function colunaConcluidaComHistorico(
  quadro: string,
  coluna: string,
  concluida: boolean,
): Promise<Quadro> {
  const atualizado = await kanbanColunaConcluida(quadro, coluna, concluida);
  historicoApp.registrarNoAtivo({
    rotulo: "alterar coluna concluída",
    desfazer: async () => void (await kanbanColunaConcluida(quadro, coluna, !concluida)),
    refazer: async () => void (await kanbanColunaConcluida(quadro, coluna, concluida)),
  });
  return atualizado;
}

/** Arquiva um ticket e registra a ação. */
export async function arquivarTicketComHistorico(quadro: string, ticket: string): Promise<Quadro> {
  const atualizado = await kanbanArquivarTicket(quadro, ticket);
  historicoApp.registrarNoAtivo({
    rotulo: "arquivar card",
    desfazer: async () => void (await kanbanRestaurarTicket(quadro, ticket)),
    refazer: async () => void (await kanbanArquivarTicket(quadro, ticket)),
  });
  return atualizado;
}

/** Restaura um ticket arquivado e registra a ação. */
export async function restaurarTicketComHistorico(quadro: string, ticket: string): Promise<Quadro> {
  const atualizado = await kanbanRestaurarTicket(quadro, ticket);
  historicoApp.registrarNoAtivo({
    rotulo: "restaurar card",
    desfazer: async () => void (await kanbanArquivarTicket(quadro, ticket)),
    refazer: async () => void (await kanbanRestaurarTicket(quadro, ticket)),
  });
  return atualizado;
}

/**
 * Leva o checklist ao estado `alvo`. `atual` é o estado em que ele está agora:
 * a API só sabe limpar, adicionar e alternar, então a lista é refeita do zero.
 */
export async function restaurarChecklist(
  ticket: string,
  atual: readonly ItemChecklist[],
  alvo: readonly ItemChecklist[],
): Promise<void> {
  if (atual.length > 0) await kanbanChecklist(ticket, "limpar", "0");
  for (const item of alvo) await kanbanChecklist(ticket, "adicionar", item.text);
  for (let i = 0; i < alvo.length; i++) {
    if (alvo[i].completed) await kanbanChecklist(ticket, "alternar", String(i));
  }
}

const ROTULOS_CHECKLIST: Record<AcaoChecklist, string> = {
  adicionar: "adicionar item do checklist",
  alternar: "marcar item do checklist",
  remover: "remover item do checklist",
  renomear: "renomear item do checklist",
  limpar: "excluir checklist",
};

/** `kanbanChecklist` com registro no histórico (`antes` é o ticket antes da ação). */
export async function checklistComHistorico(
  antes: Ticket,
  acao: AcaoChecklist,
  item: string,
  texto?: string,
): Promise<Ticket> {
  const caminho = antes.filePath;
  const itensAntes = (antes.checklists ?? []).map((i) => ({ ...i }));
  const atualizado = await kanbanChecklist(caminho, acao, item, texto);
  const itensDepois = (atualizado.checklists ?? []).map((i) => ({ ...i }));
  const rotulo = ROTULOS_CHECKLIST[acao];

  if (acao === "alternar") {
    const repetir = async () => void (await kanbanChecklist(caminho, "alternar", item));
    historicoApp.registrarNoAtivo({ rotulo, desfazer: repetir, refazer: repetir });
  } else if (acao === "adicionar") {
    historicoApp.registrarNoAtivo({
      rotulo,
      desfazer: async () => void (await kanbanChecklist(caminho, "remover", String(itensAntes.length))),
      refazer: async () => void (await kanbanChecklist(caminho, "adicionar", item)),
    });
  } else if (acao === "renomear") {
    const textoAntes = itensAntes[Number(item)]?.text ?? "";
    historicoApp.registrarNoAtivo({
      rotulo,
      desfazer: async () => void (await kanbanChecklist(caminho, "renomear", item, textoAntes)),
      refazer: async () => void (await kanbanChecklist(caminho, "renomear", item, texto)),
    });
  } else {
    historicoApp.registrarNoAtivo({
      rotulo,
      desfazer: () => restaurarChecklist(caminho, itensDepois, itensAntes),
      refazer: () => restaurarChecklist(caminho, itensAntes, itensDepois),
    });
  }
  return atualizado;
}

/**
 * `kanbanAnexar` com registro no histórico (AIE-91): desfazer apaga o anexo criado; refazer anexa o
 * mesmo arquivo de novo. `anexosAntes` é a lista de anexos do ticket antes desta chamada.
 */
export async function anexarComHistorico(
  caminhoTicket: string,
  caminhoQuadro: string,
  arquivo: File,
  anexosAntes: readonly Anexo[],
): Promise<Ticket> {
  const salvo = await kanbanAnexar(caminhoTicket, caminhoQuadro, arquivo);
  let caminhoAnexo = encontrarAnexoAdicionado(anexosAntes, salvo)?.path ?? null;
  if (caminhoAnexo !== null) {
    historicoApp.registrarNoAtivo({
      rotulo: "anexar arquivo",
      desfazer: async () => {
        if (caminhoAnexo !== null) await kanbanRemoverAnexo(caminhoTicket, caminhoAnexo);
      },
      refazer: async () => {
        const depois = await kanbanAnexar(caminhoTicket, caminhoQuadro, arquivo);
        caminhoAnexo = encontrarAnexoAdicionado(salvo.attachments ?? [], depois)?.path ?? null;
      },
    });
  }
  return salvo;
}

/**
 * `kanbanRemoverAnexo` com registro no histórico (AIE-91): guarda o conteúdo antes de apagar para
 * que desfazer recrie o anexo e refazer o apague de novo. Se não der para ler o arquivo, remove sem
 * registrar (não há o que restaurar).
 */
export async function removerAnexoComHistorico(
  caminhoTicket: string,
  caminhoQuadro: string,
  anexo: Anexo,
): Promise<Ticket> {
  const bytes = await kanbanLerAnexo(anexo.path).catch(() => null);
  const antes = await kanbanRemoverAnexo(caminhoTicket, anexo.path);
  if (bytes !== null) {
    const arquivo = new File([bytes], anexo.name);
    let caminhoAtual = anexo.path;
    historicoApp.registrarNoAtivo({
      rotulo: "remover anexo",
      desfazer: async () => {
        const depois = await kanbanAnexar(caminhoTicket, caminhoQuadro, arquivo);
        caminhoAtual = encontrarAnexoAdicionado(antes.attachments ?? [], depois)?.path ?? caminhoAtual;
      },
      refazer: async () => void (await kanbanRemoverAnexo(caminhoTicket, caminhoAtual)),
    });
  }
  return antes;
}
