import type { EventoToolMcp } from "../../api";
import { familiaDoAgente, nomeDaFamiliaAgente } from "../../componentes/AgentBadge";
import type { Quadro } from "./apiKanban";
import { normalizarCaminho } from "./quadrosConhecidos";

/**
 * Modos de realce de um card. `trabalhando` (AIE-48) é o estado contínuo enquanto o agente
 * ainda atua no ticket; `concluido` é o selo curto de quando o trabalho termina.
 */
export type ModoAnimacaoCard =
  | "movendo"
  | "comentando"
  | "editando"
  | "destaque"
  | "trabalhando"
  | "concluido";

/** Quantas animações contínuas o card recebe: as demais ficam só com a borda estática. */
export type IntensidadeAnimacao = "completa" | "leve";

export interface EstadoAnimacaoCard {
  agente: string;
  modo: ModoAnimacaoCard;
  rotulo?: string;
  /** Padrão `completa`; `leve` corta as animações contínuas (limite de cards animados). */
  intensidade?: IntensidadeAnimacao;
}

export interface EstadoColunaAgente {
  coluna: string;
  agente: string;
  rotulo: string;
}

/** Variável CSS de cor da família de agente para bordas e realces visuais. */
export function corCssDoAgente(agente: string | null | undefined): string {
  switch (familiaDoAgente(agente)) {
    case "claude":
      return "var(--cor-agente-claude)";
    case "gemini":
      return "var(--cor-agente-gemini)";
    case "antigravity":
      return "var(--cor-agente-antigravity)";
    case "grok":
      return "var(--cor-agente-grok)";
    case "ia-local":
    case "outro":
      return "var(--cor-agente-outro)";
  }
}

/** Nome curto de exibição do agente, preservando identificador desconhecido quando útil. */
export function nomeExibicaoAgente(agente: string | null | undefined): string {
  return nomeDaFamiliaAgente(agente);
}

/** Indica se um autor no histórico ou nos comentários representa um agente de IA (e não um membro humano). */
export function ehAutorAgente(
  autor: string | null | undefined,
  assignee?: string | null,
): boolean {
  const limpo = (autor ?? "").trim().toLowerCase();
  if (!limpo) return false;
  if (assignee && limpo === assignee.trim().toLowerCase()) return true;
  if (familiaDoAgente(limpo) !== "outro") return true;
  return (
    limpo === "ia" ||
    limpo === "subagente" ||
    limpo.includes("opus") ||
    limpo.includes("sonnet") ||
    limpo.includes("haiku")
  );
}

function nomeArquivoSemExtensao(caminho: string): string {
  const norm = normalizarCaminho(caminho);
  const ultimo = norm.split("/").pop() ?? norm;
  return ultimo.endsWith(".md") ? ultimo.slice(0, -3) : ultimo;
}

/** Classifica qual animação visual de card corresponde à tool MCP chamada. */
export function modoAnimacaoParaTool(tool: string): ModoAnimacaoCard | null {
  switch (tool) {
    case "kanban_add_comment":
      return "comentando";
    case "kanban_update_ticket":
    case "kanban_manage_checklist":
    case "kanban_set_ticket_skills":
    case "kanban_attach_file":
    case "kanban_link_tickets":
    case "kanban_link_note":
    case "kanban_link_kanban":
    case "kanban_link_log":
    case "kanban_refresh_jira_ticket":
    case "kanban_archive_ticket":
      return "editando";
    case "kanban_get_ticket":
      return "destaque";
    default:
      return null;
  }
}

/** Rótulo curto para o chip de ação exibido sobre o card durante a execução do agente. */
export function rotuloAcaoCard(agente: string, modo: ModoAnimacaoCard): string {
  const nome = nomeExibicaoAgente(agente);
  switch (modo) {
    case "comentando":
      return `${nome} comentando...`;
    case "editando":
      return `${nome} editando...`;
    case "movendo":
      return `Movido por ${nome}`;
    case "destaque":
      return `${nome} atuando`;
    case "trabalhando":
      return `${nome} trabalhando`;
    case "concluido":
      return `${nome} concluiu`;
  }
}

/** Localiza o `card.id` no quadro aberto a partir de caminho, título ou chave recebidos no evento MCP. */
export function localizarCardDoEvento(
  evento: EventoToolMcp,
  quadro: Quadro | null,
): { cardId: string; coluna: string } | null {
  if (!quadro || !evento.caminhoTicket) return null;
  const alvoNorm = normalizarCaminho(evento.caminhoTicket);
  const alvoBase = nomeArquivoSemExtensao(evento.caminhoTicket);

  for (const col of quadro.columns) {
    for (const card of col.cards) {
      const td = card.ticketData;
      const candidatos = [
        td?.filePath,
        td?.fileTitle,
        td?.key,
        card.notePath,
        card.key,
        card.id,
        card.title,
      ].filter((v): v is string => Boolean(v && v.trim()));

      for (const cand of candidatos) {
        const candNorm = normalizarCaminho(cand);
        const candBase = nomeArquivoSemExtensao(cand);
        if (candNorm === alvoNorm || candBase === alvoBase) {
          return { cardId: card.id, coluna: col.name };
        }
      }
    }
  }
  return null;
}

/** Verifica se o evento MCP do Kanban pertence ao quadro atualmente aberto na tela. */
export function eventoPertenceAoQuadro(
  evento: EventoToolMcp,
  caminhoQuadro: string,
  quadro: Quadro | null,
): boolean {
  if (evento.categoria !== "kanban") return false;
  if (evento.caminhoQuadro) {
    const qEvento = normalizarCaminho(evento.caminhoQuadro);
    const qAberto = normalizarCaminho(caminhoQuadro);
    if (qEvento === qAberto || nomeArquivoSemExtensao(qEvento) === nomeArquivoSemExtensao(qAberto)) {
      return true;
    }
  }
  return localizarCardDoEvento(evento, quadro) !== null;
}
