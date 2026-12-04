// Funções puras de formatação para os 4 botões de cópia do rodapé "AI Ecosystem".
import type { Ticket } from "../apiKanban";

/** Converte um título em slug ASCII minúsculo, sem acentos, até 40 caracteres e sem hífens nas pontas. */
export function slugDoTitulo(titulo: string): string {
  return titulo
    .toLowerCase()
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-|-$/g, "")
    .slice(0, 40)
    .replace(/-+$/g, "");
}

/** Monta o nome de branch sugerido ("feature/<chave>-<slug>", usando "kb" quando não houver chave). */
export function nomeDeBranchSugerido(
  chave: string | undefined | null,
  titulo: string,
): string {
  const prefixo = (chave || "kb").trim().toLowerCase() || "kb";
  const slug = slugDoTitulo(titulo);
  return `feature/${prefixo}-${slug}`;
}

/** Formata o resumo do ticket para compartilhamento rápido. */
export function resumoParaCompartilhar(
  ticket: Pick<Ticket, "key" | "title" | "fileTitle" | "status" | "description">,
  chaveFallback?: string,
  tituloFallback?: string,
): string {
  const chave = (ticket.key || chaveFallback || "").trim();
  const titulo = ticket.title || tituloFallback || ticket.fileTitle;
  const prefixoChave = chave ? `[${chave}] ` : "";
  const corpo = ticket.description ? `\n\n${ticket.description}` : "";
  return `*${prefixoChave}${titulo}*\nLista: ${ticket.status}${corpo}`;
}
