/*
 * Classificação de embeds (![[...]]) por extensão, extração de seção/bloco de
 * notas Markdown e preparação segura do Markdown para renderização embutida.
 */
import { extrairFrontmatter } from "./frontmatter";

export type CategoriaEmbed =
  | "imagem"
  | "pdf"
  | "audio"
  | "video"
  | "nota"
  | "documento"
  | "planilha"
  | "apresentacao"
  | "arquivoCompactado"
  | "codigo"
  | "outro";

export interface ClassificacaoEmbed {
  categoria: CategoriaEmbed;
  extensao: string;
  mime: string | null;
}

const MIMES_IMAGEM: Record<string, string> = {
  png: "image/png",
  jpg: "image/jpeg",
  jpeg: "image/jpeg",
  gif: "image/gif",
  webp: "image/webp",
  svg: "image/svg+xml",
  bmp: "image/bmp",
  avif: "image/avif",
};

const MIMES_AUDIO: Record<string, string> = {
  mp3: "audio/mpeg",
  wav: "audio/wav",
  ogg: "audio/ogg",
  m4a: "audio/mp4",
  flac: "audio/flac",
  aac: "audio/aac",
  opus: "audio/opus",
  weba: "audio/webm",
};

const MIMES_VIDEO: Record<string, string> = {
  mp4: "video/mp4",
  webm: "video/webm",
  mov: "video/quicktime",
  mkv: "video/x-matroska",
  ogv: "video/ogg",
  avi: "video/x-msvideo",
  m4v: "video/mp4",
};

const EXTENSOES_DOCUMENTO: ReadonlySet<string> = new Set(["doc", "docx", "odt", "rtf", "txt"]);
const EXTENSOES_PLANILHA: ReadonlySet<string> = new Set(["xls", "xlsx", "csv", "ods", "tsv"]);
const EXTENSOES_APRESENTACAO: ReadonlySet<string> = new Set(["ppt", "pptx", "odp"]);
const EXTENSOES_COMPACTADOS: ReadonlySet<string> = new Set(["zip", "rar", "7z", "tar", "gz"]);
const EXTENSOES_CODIGO: ReadonlySet<string> = new Set([
  "json",
  "js",
  "ts",
  "tsx",
  "jsx",
  "py",
  "rs",
  "html",
  "css",
  "xml",
  "yaml",
  "yml",
  "toml",
  "sql",
  "sh",
  "ps1",
  "canvas",
  "base",
]);

/** Extrai a extensão em minúsculas (sem ponto) de um caminho ou alvo de wikilink. */
export function extensaoDoAlvo(caminhoOuAlvo: string): string {
  const semSecao = caminhoOuAlvo.split("#")[0].split("?")[0].trim();
  const segmento = semSecao.slice(Math.max(semSecao.lastIndexOf("/"), semSecao.lastIndexOf("\\")) + 1);
  const ponto = segmento.lastIndexOf(".");
  if (ponto <= 0 || ponto === segmento.length - 1) return "";
  return segmento.slice(ponto + 1).toLowerCase();
}

/** Nome do arquivo (último segmento) sem seção nem consulta. */
export function nomeDoAlvo(caminhoOuAlvo: string): string {
  const semSecao = caminhoOuAlvo.split("#")[0].split("?")[0].trim();
  return semSecao.slice(Math.max(semSecao.lastIndexOf("/"), semSecao.lastIndexOf("\\")) + 1);
}

/** Classifica um embed pela extensão, indicando categoria e MIME quando aplicável. */
export function classificarEmbed(caminhoOuAlvo: string): ClassificacaoEmbed {
  const extensao = extensaoDoAlvo(caminhoOuAlvo);
  if (extensao in MIMES_IMAGEM) {
    return { categoria: "imagem", extensao, mime: MIMES_IMAGEM[extensao] };
  }
  if (extensao === "pdf") {
    return { categoria: "pdf", extensao, mime: "application/pdf" };
  }
  if (extensao in MIMES_AUDIO) {
    return { categoria: "audio", extensao, mime: MIMES_AUDIO[extensao] };
  }
  if (extensao in MIMES_VIDEO) {
    return { categoria: "video", extensao, mime: MIMES_VIDEO[extensao] };
  }
  if (extensao === "md") {
    return { categoria: "nota", extensao, mime: "text/markdown" };
  }
  if (EXTENSOES_DOCUMENTO.has(extensao)) {
    return { categoria: "documento", extensao, mime: null };
  }
  if (EXTENSOES_PLANILHA.has(extensao)) {
    return { categoria: "planilha", extensao, mime: null };
  }
  if (EXTENSOES_APRESENTACAO.has(extensao)) {
    return { categoria: "apresentacao", extensao, mime: null };
  }
  if (EXTENSOES_COMPACTADOS.has(extensao)) {
    return { categoria: "arquivoCompactado", extensao, mime: null };
  }
  if (EXTENSOES_CODIGO.has(extensao)) {
    return { categoria: "codigo", extensao, mime: null };
  }
  return { categoria: "outro", extensao, mime: null };
}

/** Rótulo legível da categoria/extensão para o card de anexo. */
export function rotuloTipoAnexo(caminhoOuAlvo: string): string {
  const { extensao } = classificarEmbed(caminhoOuAlvo);
  return extensao ? extensao.toUpperCase() : "ARQUIVO";
}

export interface CorpoNotaExtraido {
  /** Subtítulo quando o embed aponta para `#Seção` ou `#^bloco`. */
  secao: string | null;
  /** Markdown limpo (sem frontmatter). */
  markdown: string;
}

/**
 * Extrai o conteúdo Markdown de uma nota (sem frontmatter). Quando `alvo`
 * inclui `#Seção` ou `#^bloco`, recorta apenas aquela seção ou bloco.
 */
export function extrairCorpoNota(texto: string, alvo: string): CorpoNotaExtraido {
  const fm = extrairFrontmatter(texto);
  const corpo = (fm ? texto.slice(fm.fim) : texto).trim();
  const cerquilha = alvo.indexOf("#");
  if (cerquilha < 0) return { secao: null, markdown: corpo };

  const destino = alvo.slice(alvo.lastIndexOf("#") + 1).trim();
  if (!destino) return { secao: null, markdown: corpo };

  const linhas = corpo.split(/\r?\n/);

  if (destino.startsWith("^")) {
    const id = destino.slice(1).trim();
    if (!id) return { secao: null, markdown: corpo };
    const marcador = `^${id}`;
    for (let i = 0; i < linhas.length; i++) {
      const atual = linhas[i];
      if (atual.trim() === marcador) {
        let anterior = i - 1;
        while (anterior >= 0 && linhas[anterior].trim() === "") anterior--;
        return {
          secao: marcador,
          markdown: anterior >= 0 ? linhas[anterior] : marcador,
        };
      }
      if (atual.trimEnd().endsWith(` ${marcador}`)) {
        const limpa = atual.trimEnd().slice(0, -(marcador.length + 1));
        return { secao: marcador, markdown: limpa };
      }
    }
    return { secao: marcador, markdown: corpo };
  }

  const procurado = destino.toLowerCase();
  let inicio = -1;
  let nivelInicio = 0;
  let cercaAtiva = false;

  for (let i = 0; i < linhas.length; i++) {
    const linha = linhas[i];
    if (/^\s*(`{3,}|~{3,})/.test(linha)) {
      cercaAtiva = !cercaAtiva;
      continue;
    }
    if (cercaAtiva) continue;

    const cabecalho = /^\s*(#{1,6})\s+(.+?)\s*#*\s*$/.exec(linha);
    if (!cabecalho) continue;
    const nivel = cabecalho[1].length;
    const titulo = cabecalho[2].trim();

    if (inicio < 0) {
      if (titulo.toLowerCase() === procurado) {
        inicio = i;
        nivelInicio = nivel;
      }
    } else if (nivel <= nivelInicio) {
      return {
        secao: destino,
        markdown: linhas.slice(inicio, i).join("\n").trim(),
      };
    }
  }

  if (inicio >= 0) {
    return {
      secao: destino,
      markdown: linhas.slice(inicio).join("\n").trim(),
    };
  }
  return { secao: destino, markdown: corpo };
}

/**
 * Converte wikilinks (`[[...]]`) e embeds aninhados (`![[...]]`) para links
 * Markdown `wikilink:...`, preservando trechos dentro de código cercado ou inline.
 * Embeds aninhados não são expandidos para evitar recursão infinita.
 */
export function prepararMarkdownNotaEmbutida(markdown: string): string {
  const linhas = markdown.split(/\r?\n/);
  const saida: string[] = [];
  let cercaAtiva = false;

  for (const linha of linhas) {
    if (/^\s*(`{3,}|~{3,})/.test(linha)) {
      cercaAtiva = !cercaAtiva;
      saida.push(linha);
      continue;
    }
    if (cercaAtiva) {
      saida.push(linha);
      continue;
    }
    saida.push(converterWikilinksNaLinha(linha));
  }
  return saida.join("\n");
}

function converterWikilinksNaLinha(linha: string): string {
  // Divide em trechos fora e dentro de crases inline para não alterar código.
  const partes = linha.split(/(`+[^`]*`+)/g);
  return partes
    .map((parte, indice) => {
      if (indice % 2 === 1) return parte;
      return parte.replace(/(!?)\[\[([^[\]\n]+?)\]\]/g, (_m, excl, miolo: string) => {
        const barra = miolo.indexOf("|");
        const alvo = (barra >= 0 ? miolo.slice(0, barra) : miolo).trim();
        const rotuloBruto = barra >= 0 ? miolo.slice(barra + 1).trim() : "";
        const rotulo =
          rotuloBruto && !/^\d{2,4}(?:x\d{2,4})?$/.test(rotuloBruto)
            ? rotuloBruto
            : excl
              ? nomeDoAlvo(alvo) || alvo
              : alvo;
        const prefixo = excl ? "Anexo: " : "";
        return `[${prefixo}${rotulo}](wikilink:${encodeURIComponent(alvo)})`;
      });
    })
    .join("");
}
