import type { Card, Quadro } from "../apiKanban";

/** Opções de filtro por prazo disponíveis no popover "Filtrar". */
export type FiltroPrazo = "atrasado" | "hoje" | "semana" | "sem_data";

/** Estado completo dos filtros do board (espelho de `BoardFilter` do plugin). */
export interface FiltroBoard {
  consulta: string;
  etiquetas: Set<string>;
  membros: Set<string>;
  prazos: Set<FiltroPrazo>;
  somenteNaoConcluidos: boolean;
}

/** Situação de prazo calculada no fuso horário local. */
export type SituacaoPrazo = "none" | "complete" | "overdue" | "today" | "tomorrow" | "upcoming";

/** Cria um estado de filtro vazio. */
export function criarFiltroVazio(): FiltroBoard {
  return {
    consulta: "",
    etiquetas: new Set(),
    membros: new Set(),
    prazos: new Set(),
    somenteNaoConcluidos: false,
  };
}

/** Passa para minúsculas e remove diacríticos para que "acao" case com "Ação". */
export function normalizarTexto(texto: string): string {
  return texto.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase();
}

/** Interpreta "YYYY-MM-DD" como meia-noite no horário local (nunca UTC). */
export function interpretarDataLocal(ymd: string | undefined | null): Date | null {
  if (!ymd) return null;
  const m = String(ymd).trim().match(/^(\d{4})-(\d{2})-(\d{2})/);
  if (!m) return null;
  const data = new Date(Number(m[1]), Number(m[2]) - 1, Number(m[3]));
  return Number.isNaN(data.getTime()) ? null : data;
}

function inicioDoDia(d: Date): Date {
  return new Date(d.getFullYear(), d.getMonth(), d.getDate());
}

/** Dias inteiros entre `agora` e `ymd` (negativo = atrasado). */
export function diasDesdeHoje(ymd: string, agora: Date = new Date()): number | null {
  const data = interpretarDataLocal(ymd);
  if (!data) return null;
  return Math.round((inicioDoDia(data).getTime() - inicioDoDia(agora).getTime()) / 86_400_000);
}

/** Classifica a situação de prazo do ticket com base no dia local. */
export function situacaoPrazo(
  prazo: string | undefined,
  concluido: boolean,
  agora: Date = new Date(),
): SituacaoPrazo {
  if (!prazo) return "none";
  if (concluido) return "complete";
  const dias = diasDesdeHoje(prazo, agora);
  if (dias === null) return "none";
  if (dias < 0) return "overdue";
  if (dias === 0) return "today";
  if (dias === 1) return "tomorrow";
  return "upcoming";
}

/** Rótulo em português para a situação do prazo (ou vazio quando sem destaque). */
export function rotuloSituacaoPrazo(situacao: SituacaoPrazo): string {
  switch (situacao) {
    case "overdue":
      return "Atrasado";
    case "today":
      return "Vence hoje";
    case "tomorrow":
      return "Vence amanhã";
    case "complete":
      return "Concluído";
    default:
      return "";
  }
}

/** Data curta legível ("5 de nov."); inclui o ano apenas quando difere do atual. */
export function formatarDataCurta(ymd: string | undefined, agora: Date = new Date()): string {
  const data = interpretarDataLocal(ymd);
  if (!data) return ymd || "";
  const opcoes: Intl.DateTimeFormatOptions = { day: "numeric", month: "short" };
  if (data.getFullYear() !== agora.getFullYear()) opcoes.year = "numeric";
  return data.toLocaleDateString("pt-BR", opcoes);
}

/** Quantidade de filtros ativos do popover (a busca de texto não entra nesta contagem). */
export function contarFiltrosAtivos(filtro: FiltroBoard): number {
  return (
    filtro.etiquetas.size +
    filtro.membros.size +
    filtro.prazos.size +
    (filtro.somenteNaoConcluidos ? 1 : 0)
  );
}

/** Indica se há busca textual ou algum filtro do popover ativo. */
export function estaFiltrando(filtro: FiltroBoard): boolean {
  return contarFiltrosAtivos(filtro) > 0 || normalizarTexto(filtro.consulta).trim().length > 0;
}

/** Verifica se um card satisfaz todos os critérios ativos do filtro. */
export function cardPassaNoFiltro(
  card: Card,
  filtro: FiltroBoard,
  agora: Date = new Date(),
): boolean {
  const ticket = card.ticketData;

  const consulta = normalizarTexto(filtro.consulta).trim();
  if (consulta) {
    const palheiro = normalizarTexto(
      [
        ticket?.title || card.title,
        card.title,
        card.key || ticket?.key || "",
        ...(ticket?.labels ?? []),
        ...(ticket?.members ?? []),
      ].join(" "),
    );
    if (!consulta.split(/\s+/).every((palavra) => palheiro.includes(palavra))) {
      return false;
    }
  }

  if (filtro.somenteNaoConcluidos && ticket?.dates?.completed) {
    return false;
  }

  if (filtro.etiquetas.size > 0) {
    const etiquetas = ticket?.labels ?? [];
    if (!etiquetas.some((etiqueta) => filtro.etiquetas.has(etiqueta))) {
      return false;
    }
  }

  if (filtro.membros.size > 0) {
    const membros = ticket?.members ?? [];
    if (!membros.some((membro) => filtro.membros.has(membro))) {
      return false;
    }
  }

  if (filtro.prazos.size > 0) {
    const prazo = ticket?.dates?.due;
    const concluido = Boolean(ticket?.dates?.completed);
    let passou = false;
    if (!prazo) {
      passou = filtro.prazos.has("sem_data");
    } else {
      const dias = diasDesdeHoje(prazo, agora);
      if (filtro.prazos.has("atrasado") && situacaoPrazo(prazo, concluido, agora) === "overdue") {
        passou = true;
      }
      if (filtro.prazos.has("hoje") && dias === 0) {
        passou = true;
      }
      if (filtro.prazos.has("semana") && dias !== null && dias >= 0 && dias <= 7) {
        passou = true;
      }
    }
    if (!passou) return false;
  }

  return true;
}

/** Coleta todas as etiquetas configuradas e usadas nos cards do quadro, em ordem alfabética. */
export function coletarEtiquetasDoQuadro(
  quadro: Quadro,
  coresEtiquetas: Record<string, string>,
): string[] {
  const conjunto = new Set<string>(Object.keys(coresEtiquetas));
  for (const col of quadro.columns) {
    for (const card of col.cards) {
      for (const etiqueta of card.ticketData?.labels ?? []) {
        conjunto.add(etiqueta);
      }
    }
  }
  return Array.from(conjunto).sort((a, b) => a.localeCompare(b));
}

/** Coleta todos os membros atribuídos aos cards do quadro, em ordem alfabética. */
export function coletarMembrosDoQuadro(quadro: Quadro): string[] {
  const conjunto = new Set<string>();
  for (const col of quadro.columns) {
    for (const card of col.cards) {
      for (const membro of card.ticketData?.members ?? []) {
        conjunto.add(membro);
      }
    }
  }
  return Array.from(conjunto).sort((a, b) => a.localeCompare(b));
}
