// Lógica pura compartilhada pelos componentes do modal do ticket.
import type { Atividade, Comentario, DatasTicket } from "../apiKanban";
import { ETIQUETAS_PADRAO, corDoAvatar } from "../paletas";

export { corDoAvatar };

/** Situação de prazo usada no selo de datas do modal. */
export type SituacaoData = "concluido" | "atrasado" | "hoje" | "amanha" | "nenhuma";

/** Entrada de comentário preservando o índice 0-based original para edição/exclusão. */
export interface ComentarioIndexado {
  comentario: Comentario;
  indiceOriginal: number;
  ms: number;
}

const ATIVIDADE_COMENTARIO = /^(comentou|commented)\b/i;
const MS_POR_DIA = 86_400_000;
const MS_POR_MINUTO = 60_000;

function inicioDoDia(data: Date): Date {
  return new Date(data.getFullYear(), data.getMonth(), data.getDate());
}

/** Interpreta "YYYY-MM-DD" (ou início de ISO) como meia-noite no fuso local. */
export function interpretarDataLocal(iso: string | undefined | null): Date | null {
  if (!iso) return null;
  const m = String(iso).trim().match(/^(\d{4})-(\d{2})-(\d{2})/);
  if (!m) return null;
  const ano = Number(m[1]);
  const mes = Number(m[2]) - 1;
  const dia = Number(m[3]);
  const data = new Date(ano, mes, dia);
  if (Number.isNaN(data.getTime())) return null;
  if (data.getFullYear() !== ano || data.getMonth() !== mes || data.getDate() !== dia) {
    return null;
  }
  return data;
}

function diasEntreDatasLocais(alvo: Date, referencia: Date): number {
  return Math.round(
    (inicioDoDia(alvo).getTime() - inicioDoDia(referencia).getTime()) / MS_POR_DIA,
  );
}

/**
 * Formata uma data "YYYY-MM-DD" em forma curta pt-BR ("5 de nov.").
 * Inclui o ano apenas quando difere do ano de `hoje`.
 */
export function formatarDataCurta(iso: string | undefined | null, hoje: Date = new Date()): string {
  if (!iso) return "";
  const data = interpretarDataLocal(iso);
  if (!data) return iso;
  const opcoes: Intl.DateTimeFormatOptions = { day: "numeric", month: "short" };
  if (data.getFullYear() !== hoje.getFullYear()) opcoes.year = "numeric";
  return data.toLocaleDateString("pt-BR", opcoes);
}

/** Classifica a situação da data do ticket ("concluido", "atrasado", "hoje", "amanha" ou "nenhuma"). */
export function situacaoDaData(
  datas: DatasTicket | undefined | null,
  hoje: Date = new Date(),
): SituacaoData {
  if (datas?.completed) return "concluido";
  const due = datas?.due;
  if (!due) return "nenhuma";
  const data = interpretarDataLocal(due);
  if (!data) return "nenhuma";
  const dias = diasEntreDatasLocais(data, hoje);
  if (dias < 0) return "atrasado";
  if (dias === 0) return "hoje";
  if (dias === 1) return "amanha";
  return "nenhuma";
}

/** Texto exibido no selo de situação de prazo, ou string vazia quando não há destaque. */
export function rotuloSituacaoData(situacao: SituacaoData): string {
  switch (situacao) {
    case "concluido":
      return "Concluído";
    case "atrasado":
      return "Atrasado";
    case "hoje":
      return "Vence hoje";
    case "amanha":
      return "Vence amanhã";
    case "nenhuma":
      return "";
  }
}

/** Classe CSS modificadora equivalente à do plugin para `.ai-kanban-date-status`. */
export function classeSituacaoData(situacao: SituacaoData): string {
  switch (situacao) {
    case "concluido":
      return "is-complete";
    case "atrasado":
      return "is-overdue";
    case "hoje":
      return "is-today";
    case "amanha":
      return "is-tomorrow";
    case "nenhuma":
      return "";
  }
}

/**
 * Interpreta timestamp armazenado em notas de ticket:
 * "dd/MM/yyyy, HH:mm:ss", "dd/MM/yyyy HH:mm", "dd/MM/yyyy" ou ISO.
 */
export function interpretarTimestamp(bruto: string | undefined | null): Date | null {
  if (!bruto) return null;
  const s = String(bruto).trim();
  const br = s.match(/^(\d{1,2})\/(\d{1,2})\/(\d{4}),?\s+(\d{1,2}):(\d{2})(?::(\d{2}))?/);
  if (br) {
    const d = new Date(
      Number(br[3]),
      Number(br[2]) - 1,
      Number(br[1]),
      Number(br[4]),
      Number(br[5]),
      Number(br[6] || 0),
    );
    return Number.isNaN(d.getTime()) ? null : d;
  }
  const brDia = s.match(/^(\d{1,2})\/(\d{1,2})\/(\d{4})$/);
  if (brDia) {
    const d = new Date(Number(brDia[3]), Number(brDia[2]) - 1, Number(brDia[1]));
    return Number.isNaN(d.getTime()) ? null : d;
  }
  if (/^\d{4}-\d{2}-\d{2}/.test(s)) {
    const d = new Date(s);
    return Number.isNaN(d.getTime()) ? null : d;
  }
  return null;
}

/** Converte timestamp em milissegundos para ordenação (0 quando desconhecido). */
export function timestampEmMs(bruto: string | undefined | null): number {
  return interpretarTimestamp(bruto)?.getTime() ?? 0;
}

/** Data/hora completa legível para tooltip ("5 de nov. de 2026, 17:41"). */
export function formatarTimestampCompleto(bruto: string): string {
  const d = interpretarTimestamp(bruto);
  if (!d) return bruto;
  return d.toLocaleString("pt-BR", {
    day: "numeric",
    month: "short",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

/**
 * Tempo relativo em português:
 * "agora mesmo", "há N minutos", "há N horas", "ontem às HH:mm", "5 de nov., 17:41".
 */
export function tempoRelativo(timestamp: string, agora: Date = new Date()): string {
  const d = interpretarTimestamp(timestamp);
  if (!d) return timestamp;

  const diffMin = Math.floor((agora.getTime() - d.getTime()) / MS_POR_MINUTO);
  const hora = d.toLocaleTimeString("pt-BR", { hour: "2-digit", minute: "2-digit" });

  if (diffMin < 1 && diffMin > -1) return "agora mesmo";
  if (diffMin >= 1 && diffMin < 60) {
    return diffMin === 1 ? "há 1 minuto" : `há ${diffMin} minutos`;
  }

  const diffDias = diasEntreDatasLocais(d, agora);
  if (diffDias === 0 && diffMin >= 60) {
    const horas = Math.floor(diffMin / 60);
    return horas === 1 ? "há 1 hora" : `há ${horas} horas`;
  }
  if (diffDias === -1) return `ontem às ${hora}`;

  const opcoes: Intl.DateTimeFormatOptions = { day: "numeric", month: "short" };
  if (d.getFullYear() !== agora.getFullYear()) opcoes.year = "numeric";
  return `${d.toLocaleDateString("pt-BR", opcoes)}, ${hora}`;
}

/** Primeira letra das duas primeiras palavras em maiúsculas, padrão "U". */
export function iniciaisDoNome(nome: string): string {
  const limpo = (nome || "").trim();
  const base = limpo || "U";
  return base
    .split(/\s+/)
    .map((parte) => parte[0])
    .slice(0, 2)
    .join("")
    .toUpperCase();
}

/** Resolve a cor de uma etiqueta pela configuração do plugin, depois pela paleta padrão, ou token de destaque. */
export function corDaEtiqueta(
  etiqueta: string,
  coresEtiquetas: Record<string, string>,
): string {
  const configurada = coresEtiquetas[etiqueta];
  if (configurada) return configurada;
  const padrao = ETIQUETAS_PADRAO.find(
    (item) => item.nome.toLowerCase() === etiqueta.toLowerCase(),
  );
  return padrao?.cor ?? "var(--kanban-color-accent)";
}

/** Ordena os comentários do mais novo para o mais antigo mantendo o índice original. */
export function comentariosMaisNovosPrimeiro(
  comentarios: readonly Comentario[],
): ComentarioIndexado[] {
  const lista: ComentarioIndexado[] = [];
  for (let i = comentarios.length - 1; i >= 0; i--) {
    lista.push({
      comentario: comentarios[i],
      indiceOriginal: i,
      ms: timestampEmMs(comentarios[i].timestamp),
    });
  }
  return lista.sort((a, b) => b.ms - a.ms);
}

/** Filtra entradas de atividade que começam com "comentou"/"commented" e ordena da mais nova à mais antiga. */
export function filtrarEOrdenarAtividade(atividades: readonly Atividade[]): Atividade[] {
  return atividades
    .filter((a) => !ATIVIDADE_COMENTARIO.test((a.action || "").trim()))
    .map((item, ordem) => ({ item, ordem, ms: timestampEmMs(item.timestamp) }))
    .sort((a, b) => b.ms - a.ms || a.ordem - b.ordem)
    .map((entrada) => entrada.item);
}

/** Converte um valor de campo personalizado em texto legível sem exibir `[object Object]`. */
export function valorCampoParaTexto(valor: unknown): string {
  if (valor === undefined || valor === null) return "";
  if (typeof valor === "string") return valor;
  if (typeof valor === "number" || typeof valor === "boolean" || typeof valor === "bigint") {
    return String(valor);
  }
  return "";
}

/**
 * Converte wikilinks `[[nota|texto]]` e `[[nota]]` em links Markdown `[texto](wikilink:nota)`
 * preservando blocos de código cercados e trechos inline entre crases.
 */
export function converterWikilinksParaMarkdown(markdown: string): string {
  if (!markdown.includes("[[")) return markdown;

  const linhas = markdown.split("\n");
  let cercaAtiva: string | null = null;
  const resultado: string[] = [];

  for (const linha of linhas) {
    const trimmed = linha.trimStart();
    const matchCerca = trimmed.match(/^(```+|~~~+)/);
    if (matchCerca) {
      const marcador = matchCerca[1][0];
      const tamanho = matchCerca[1].length;
      if (cercaAtiva === null) {
        cercaAtiva = `${marcador}:${tamanho}`;
      } else {
        const [tipoAtual, tamAtual] = cercaAtiva.split(":");
        if (tipoAtual === marcador && tamanho >= Number(tamAtual) && trimmed.slice(tamanho).trim() === "") {
          cercaAtiva = null;
        }
      }
      resultado.push(linha);
      continue;
    }

    if (cercaAtiva !== null) {
      resultado.push(linha);
      continue;
    }

    resultado.push(substituirWikilinksNaLinha(linha));
  }

  return resultado.join("\n");
}

function substituirWikilinksNaLinha(linha: string): string {
  let out = "";
  let i = 0;

  while (i < linha.length) {
    // Preserva trechos de código inline (`...` ou ``...``)
    if (linha[i] === "`") {
      let ticks = 0;
      while (i + ticks < linha.length && linha[i + ticks] === "`") ticks++;
      const fechamento = linha.indexOf("`".repeat(ticks), i + ticks);
      if (fechamento !== -1) {
        out += linha.slice(i, fechamento + ticks);
        i = fechamento + ticks;
        continue;
      }
      out += linha.slice(i, i + ticks);
      i += ticks;
      continue;
    }

    // Não altera embeds ![[...]] aqui; trata apenas [[...]]
    if (linha[i] === "[" && linha[i + 1] === "[" && linha[i - 1] !== "!") {
      const fim = linha.indexOf("]]", i + 2);
      if (fim !== -1) {
        const interno = linha.slice(i + 2, fim);
        if (!interno.includes("\n") && interno.trim().length > 0) {
          const idxPipe = interno.indexOf("|");
          const alvo = (idxPipe >= 0 ? interno.slice(0, idxPipe) : interno).trim();
          const rotuloBruto = idxPipe >= 0 ? interno.slice(idxPipe + 1).trim() : "";
          const rotulo =
            rotuloBruto ||
            alvo
              .split("#")[0]
              .split("/")
              .pop()
              ?.replace(/\.md$/i, "") ||
            alvo;
          const rotuloEscapado = rotulo.replace(/\]/g, "\\]");
          out += `[${rotuloEscapado}](wikilink:${encodeURIComponent(alvo)})`;
          i = fim + 2;
          continue;
        }
      }
    }

    out += linha[i];
    i++;
  }

  return out;
}
