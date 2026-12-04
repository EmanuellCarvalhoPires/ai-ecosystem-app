// Lógica pura para anexos, vínculos e seletores do modal do ticket.
import type { TipoVinculo, VinculoNota, VinculoTicket } from "../apiKanban";

/** Ordem canônica de exibição dos tipos de vínculo entre tickets no plugin. */
export const ORDEM_TIPOS_VINCULO: readonly TipoVinculo[] = [
  "relates",
  "blocks",
  "blocked_by",
  "duplicates",
  "duplicated_by",
];

const ROTULOS_VINCULO: Record<TipoVinculo, string> = {
  relates: "Relacionado a",
  blocks: "Bloqueia",
  blocked_by: "É bloqueado por",
  duplicates: "Duplica",
  duplicated_by: "É duplicado por",
};

const INVERSO_VINCULO: Record<TipoVinculo, TipoVinculo> = {
  relates: "relates",
  blocks: "blocked_by",
  blocked_by: "blocks",
  duplicates: "duplicated_by",
  duplicated_by: "duplicates",
};

/** Grupo de vínculos de um mesmo tipo na ordem do plugin. */
export interface GrupoVinculoTicket {
  tipo: TipoVinculo;
  vinculos: VinculoTicket[];
}

/** Tipo inverso gravado no ticket de destino ao criar um vínculo. */
export function tipoInverso(tipo: TipoVinculo): TipoVinculo {
  return INVERSO_VINCULO[tipo];
}

/** Rótulo em português de um tipo de vínculo entre tickets. */
export function rotuloTipoVinculo(tipo: TipoVinculo): string {
  return ROTULOS_VINCULO[tipo];
}

/** Agrupa os vínculos de ticket por tipo na ordem do plugin, omitindo tipos sem itens. */
export function agruparVinculosPorTipo(
  vinculos: readonly VinculoTicket[] | undefined | null,
): GrupoVinculoTicket[] {
  if (!vinculos || vinculos.length === 0) return [];
  const grupos: GrupoVinculoTicket[] = [];
  for (const tipo of ORDEM_TIPOS_VINCULO) {
    const itens = vinculos.filter((v) => v.type === tipo);
    if (itens.length > 0) {
      grupos.push({ tipo, vinculos: itens });
    }
  }
  return grupos;
}

const EXTENSOES_IMAGEM = new Set([
  "png",
  "jpg",
  "jpeg",
  "gif",
  "webp",
  "svg",
  "bmp",
  "avif",
]);

/** Verdadeiro quando o nome ou caminho termina com uma extensão de imagem suportada. */
export function ehImagem(nome: string): boolean {
  const ponto = nome.lastIndexOf(".");
  if (ponto < 0) return false;
  const ext = nome.slice(ponto + 1).toLowerCase();
  return EXTENSOES_IMAGEM.has(ext);
}

/** Tipo MIME correspondente à extensão de uma imagem para leitura via Blob URL. */
export function mimeDeImagem(nome: string): string {
  const ext = nome.split(".").pop()?.toLowerCase() ?? "";
  switch (ext) {
    case "jpg":
    case "jpeg":
      return "image/jpeg";
    case "gif":
      return "image/gif";
    case "webp":
      return "image/webp";
    case "svg":
      return "image/svg+xml";
    case "bmp":
      return "image/bmp";
    case "avif":
      return "image/avif";
    default:
      return "image/png";
  }
}

function pad2(n: number): string {
  return String(n).padStart(2, "0");
}

function normalizarExtensaoImagem(extensao: string): string {
  const parte = extensao.includes("/") ? extensao.split("/").pop() ?? "" : extensao;
  const limpa = parte
    .replace(/^\./, "")
    .toLowerCase()
    .replace("jpeg", "jpg")
    .replace(/[^a-z0-9]/g, "");
  return limpa || "png";
}

/** Gera nome único `image-AAAAMMDDHHMMSS.<ext>` para imagem colada da área de transferência. */
export function nomeDeImagemColada(agora: Date, extensao: string): string {
  const carimbo =
    `${agora.getFullYear()}` +
    `${pad2(agora.getMonth() + 1)}` +
    `${pad2(agora.getDate())}` +
    `${pad2(agora.getHours())}` +
    `${pad2(agora.getMinutes())}` +
    `${pad2(agora.getSeconds())}`;
  return `image-${carimbo}.${normalizarExtensaoImagem(extensao)}`;
}

/** Dá nome único a imagens genéricas (`image.png` ou vazias) coladas da área de transferência. */
export function nomeArquivoParaAnexar(
  nomeAtual: string,
  tipoMime: string,
  indice: number,
  agora: Date = new Date(),
): string {
  const nome = nomeAtual || "";
  if (!nome || /^image\.\w+$/i.test(nome)) {
    const ext = tipoMime.split("/")[1] || nome.split(".").pop() || "png";
    const base = nomeDeImagemColada(agora, ext);
    if (indice <= 0) return base;
    const ponto = base.lastIndexOf(".");
    return `${base.slice(0, ponto)}-${indice + 1}${base.slice(ponto)}`;
  }
  return nome;
}

// ---------------------------------------------------------------------------
// Formatação dos seletores (fiel a picker-format.ts do plugin)
// ---------------------------------------------------------------------------

const MS_DIA = 86_400_000;
const LOG_DATA_NO_NOME = /(\d{2})-(\d{2})-(\d{4}) - (\d{2})h(\d{2})/;
const LOG_PREFIXO = /^\d{2}-\d{2}-\d{4} - \d{2}h\d{2} - /;
const LOG_SUFIXO = / - \d{2}-\d{2}-\d{4} - \d{2}h\d{2}$/;

function meiaNoiteLocal(epoch: number): number {
  const d = new Date(epoch);
  return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
}

/** Chave do dia calendário local no formato `yyyy-MM-dd`. */
export function chaveDoDia(epoch: number): string {
  const d = new Date(epoch);
  return `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}`;
}

/** Diferença em dias calendário locais entre `agora` e `epoch` (0 = hoje, 1 = ontem). */
export function diferencaDias(epoch: number, agora: number): number {
  return Math.round((meiaNoiteLocal(agora) - meiaNoiteLocal(epoch)) / MS_DIA);
}

/** "Hoje", "Ontem" ou a data por extenso ("sábado, 7 de novembro", com ano quando diferente). */
export function rotuloDoDia(
  epoch: number,
  agora: number = Date.now(),
  rotulos: { hoje: string; ontem: string } = { hoje: "Hoje", ontem: "Ontem" },
): string {
  const diff = diferencaDias(epoch, agora);
  if (diff === 0) return rotulos.hoje;
  if (diff === 1) return rotulos.ontem;
  const mesmoAno = new Date(epoch).getFullYear() === new Date(agora).getFullYear();
  return new Date(epoch).toLocaleDateString("pt-BR", {
    weekday: "long",
    day: "numeric",
    month: "long",
    ...(mesmoAno ? {} : { year: "numeric" }),
  });
}

/** Hora local em formato `HH:mm` (24h). */
export function formatarHora(epoch: number): string {
  const d = new Date(epoch);
  return `${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
}

/** Grupo diário de itens já ordenados cronologicamente, preservando a ordem relativa. */
export interface GrupoPorDia<T> {
  chave: string;
  epoch: number;
  itens: T[];
}

/** Agrupa itens (já ordenados) por dia local, mantendo a ordem. */
export function agruparPorDia<T>(
  itens: readonly T[],
  obterData: (item: T) => number,
): GrupoPorDia<T>[] {
  const grupos: GrupoPorDia<T>[] = [];
  for (const item of itens) {
    const epoch = obterData(item);
    const chave = chaveDoDia(epoch);
    const ultimo = grupos[grupos.length - 1];
    if (ultimo && ultimo.chave === chave) {
      ultimo.itens.push(item);
    } else {
      grupos.push({ chave, epoch, itens: [item] });
    }
  }
  return grupos;
}

/** Remove `dd-MM-yyyy - HHhmm - ` do início ou ` - dd-MM-yyyy - HHhmm` do fim do nome de um log. */
export function limparTituloDeLog(nome: string): string {
  const titulo = nome.replace(LOG_PREFIXO, "").replace(LOG_SUFIXO, "").trim();
  return titulo || nome;
}

/** Extrai o timestamp de um nome de log que contenha `dd-MM-yyyy - HHhmm`, ou `undefined`. */
export function dataDoNomeDoLog(nome: string): number | undefined {
  const m = LOG_DATA_NO_NOME.exec(nome);
  if (!m) return undefined;
  return new Date(
    Number(m[3]),
    Number(m[2]) - 1,
    Number(m[1]),
    Number(m[4]),
    Number(m[5]),
  ).getTime();
}

export type AgenteLog = "claude" | "gemini" | "antigravity" | "outro";

/** Identifica o agente de um log a partir das suas tags (`claude`, `antigravity`, `gemini` ou `outro`). */
export function agenteDasTags(tags: readonly string[]): AgenteLog {
  const norm = tags.map((t) => t.trim().replace(/^#/, "").toLowerCase());
  if (norm.some((t) => t === "claude" || t.startsWith("claude/"))) return "claude";
  if (norm.some((t) => t === "antigravity" || t.startsWith("antigravity/"))) return "antigravity";
  if (norm.some((t) => t === "gemini" || t.startsWith("gemini/"))) return "gemini";
  return "outro";
}

/** Pasta de um caminho relativo no cofre (`a/b/Nota.md` -> `a/b`, `Nota.md` -> `""`). */
export function pastaDe(caminho: string): string {
  const i = caminho.lastIndexOf("/");
  return i < 0 ? "" : caminho.slice(0, i);
}

/** Extrai nome sem `.md` e pasta de um vínculo de nota, quadro ou log. */
export function descreverVinculoNota(vinculo: Pick<VinculoNota, "link" | "path">): {
  nome: string;
  pasta: string;
} {
  const completo = (vinculo.path || vinculo.link).replace(/\.md$/i, "");
  const barra = completo.lastIndexOf("/");
  return {
    nome: barra >= 0 ? completo.slice(barra + 1) : completo,
    pasta: barra >= 0 ? completo.slice(0, barra) : "",
  };
}

/** Data curta de modificação de uma nota para o seletor (relativa na última semana, senão `dd/MM/yyyy`). */
export function formatarDataNota(epoch: number, agora: number = Date.now()): string {
  if (!epoch) return "";
  const rtf = new Intl.RelativeTimeFormat("pt-BR", { numeric: "auto" });
  const diff = diferencaDias(epoch, agora);
  if (diff < 0) {
    return new Date(epoch).toLocaleDateString("pt-BR", {
      day: "2-digit",
      month: "2-digit",
      year: "numeric",
    });
  }
  if (diff === 0) {
    const minutos = Math.max(0, Math.floor((agora - epoch) / 60_000));
    if (minutos < 60) return minutos < 1 ? rtf.format(0, "second") : rtf.format(-minutos, "minute");
    return rtf.format(-Math.floor(minutos / 60), "hour");
  }
  if (diff < 7) return rtf.format(-diff, "day");
  return new Date(epoch).toLocaleDateString("pt-BR", {
    day: "2-digit",
    month: "2-digit",
    year: "numeric",
  });
}

function dobrarSemAcentos(texto: string): { dobrado: string; mapa: number[] } {
  let dobrado = "";
  const mapa: number[] = [];
  for (let i = 0; i < texto.length; i++) {
    const sem = texto[i]
      .normalize("NFD")
      .replace(/[\u0300-\u036f]/g, "")
      .toLowerCase();
    for (let j = 0; j < sem.length; j++) {
      dobrado += sem[j];
      mapa.push(i);
    }
  }
  return { dobrado, mapa };
}

/** Segmentos de um texto destacando todas as ocorrências dos termos da consulta (sem acentos). */
export function dividirDestaqueConsulta(
  texto: string,
  consulta: string,
): Array<{ texto: string; destaque: boolean }> {
  const termos = consulta
    .trim()
    .split(/\s+/)
    .map((t) =>
      t
        .normalize("NFD")
        .replace(/[\u0300-\u036f]/g, "")
        .toLowerCase(),
    )
    .filter(Boolean);

  if (termos.length === 0 || !texto) {
    return texto ? [{ texto, destaque: false }] : [];
  }

  const { dobrado, mapa } = dobrarSemAcentos(texto);
  const intervalos: Array<[number, number]> = [];

  for (const termo of termos) {
    let pos = 0;
    while (pos < dobrado.length) {
      const idx = dobrado.indexOf(termo, pos);
      if (idx < 0) break;
      const inicio = mapa[idx];
      const fim = mapa[idx + termo.length - 1] + 1;
      intervalos.push([inicio, fim]);
      pos = idx + termo.length;
    }
  }

  if (intervalos.length === 0) {
    return [{ texto, destaque: false }];
  }

  intervalos.sort((a, b) => a[0] - b[0]);
  const mesclados: Array<[number, number]> = [];
  for (const [ini, fim] of intervalos) {
    const ultimo = mesclados[mesclados.length - 1];
    if (ultimo && ini <= ultimo[1]) {
      ultimo[1] = Math.max(ultimo[1], fim);
    } else {
      mesclados.push([ini, fim]);
    }
  }

  const partes: Array<{ texto: string; destaque: boolean }> = [];
  let cursor = 0;
  for (const [ini, fim] of mesclados) {
    if (ini > cursor) partes.push({ texto: texto.slice(cursor, ini), destaque: false });
    partes.push({ texto: texto.slice(ini, fim), destaque: true });
    cursor = fim;
  }
  if (cursor < texto.length) {
    partes.push({ texto: texto.slice(cursor), destaque: false });
  }
  return partes;
}
