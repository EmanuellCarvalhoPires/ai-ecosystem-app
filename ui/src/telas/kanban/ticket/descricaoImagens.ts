import type { Anexo, Ticket } from "../apiKanban";
import { converterWikilinksParaMarkdown } from "./ticketModal";
import { ehImagem } from "./vinculos";

/** Prefixo interno usado para renderizar embeds Obsidian de imagem via Markdown padrão. */
export const PREFIXO_IMAGEM_COFRE = "aie-cofre://";

/** Alvo de imagem já classificado e normalizado para carregamento seguro. */
export type AlvoImagemDecodificado =
  | { tipo: "externa"; alvo: string; larguraPx: number | null }
  | { tipo: "cofre"; alvo: string; larguraPx: number | null }
  | { tipo: "invalida"; alvo: ""; larguraPx: null };

/** Referência de imagem encontrada no Markdown da descrição para preview ao vivo. */
export interface ReferenciaImagemDescricao {
  chave: string;
  alt: string;
  srcBruto: string;
  alvo: string;
  tipo: "externa" | "cofre";
  larguraPx: number | null;
}

const REGEX_EMBED_OBSIDIAN = /!\[\[([^\]\n]+)\]\]/g;
const REGEX_IMAGEM_MARKDOWN =
  /!\[([^\]\n]*)\]\((<[^>\n]+>|[^()\s\n]+(?:\([^()\s\n]*\)[^()\s\n]*)*)(?:\s+["'][^"'\n]*["'])?\)/g;

/** Extrai apenas arquivos de imagem colados na área de transferência (files ou items). */
export function extrairImagensColadas(
  clipboard: Pick<DataTransfer, "files" | "items"> | null | undefined,
): File[] {
  if (!clipboard) return [];

  const deFiles = Array.from(clipboard.files ?? []).filter(
    (arquivo) =>
      arquivo.type.toLowerCase().startsWith("image/") || ehImagem(arquivo.name),
  );
  if (deFiles.length > 0) return deFiles;

  const deItems: File[] = [];
  for (const item of Array.from(clipboard.items ?? [])) {
    if (item.kind !== "file") continue;
    if (!item.type.toLowerCase().startsWith("image/")) continue;
    const arquivo = item.getAsFile?.();
    if (arquivo) deItems.push(arquivo);
  }
  return deItems;
}

/** Localiza o anexo recém-gravado comparando a lista anterior com o ticket retornado. */
export function encontrarAnexoAdicionado(
  anexosAntes: readonly Anexo[],
  ticketDepois: Pick<Ticket, "attachments">,
): Anexo | null {
  const caminhosAntes = new Set(anexosAntes.map((a) => a.path));
  const novos = (ticketDepois.attachments ?? []).filter(
    (a) => !caminhosAntes.has(a.path),
  );
  if (novos.length > 0) {
    return novos[novos.length - 1];
  }
  const lista = ticketDepois.attachments ?? [];
  return lista.length > 0 ? lista[lista.length - 1] : null;
}

/** Formata a sintaxe Markdown de imagem protegendo caminhos com espaços ou parênteses. */
export function formatarReferenciaImagem(
  anexo: Pick<Anexo, "name" | "path">,
): string {
  const alt = (anexo.name || "imagem").replace(/[[\]]/g, "").trim() || "imagem";
  const caminho = anexo.path.replace(/\\/g, "/").trim();
  const destino = /[\s()<>]/.test(caminho) ? `<${caminho}>` : caminho;
  return `![${alt}](${destino})`;
}

/** Insere texto no intervalo de seleção informado e devolve o novo cursor ao final da inserção. */
export function inserirTextoNoCursor(
  textoAtual: string,
  inicio: number,
  fim: number,
  insercao: string,
): { texto: string; cursor: number } {
  const inicioSeguro = Math.max(0, Math.min(inicio, textoAtual.length));
  const fimSeguro = Math.max(inicioSeguro, Math.min(fim, textoAtual.length));
  const texto =
    textoAtual.slice(0, inicioSeguro) +
    insercao +
    textoAtual.slice(fimSeguro);
  return {
    texto,
    cursor: inicioSeguro + insercao.length,
  };
}

/** Percorre o Markdown ignorando blocos cercados e código inline, aplicando a transformação por trecho. */
function transformarForaDeCodigo(
  markdown: string,
  transformarTrecho: (trecho: string) => string,
): string {
  const linhas = markdown.replace(/\r\n/g, "\n").split("\n");
  let cerca: { simbolo: string; tamanho: number } | null = null;

  const resultado = linhas.map((linha) => {
    const trimmed = linha.trimStart();
    const mCerca = trimmed.match(/^(```+|~~~+)/);
    if (mCerca) {
      const simbolo = mCerca[1][0];
      const tamanho = mCerca[1].length;
      if (cerca === null) {
        cerca = { simbolo, tamanho };
      } else if (
        cerca.simbolo === simbolo &&
        tamanho >= cerca.tamanho &&
        trimmed.slice(tamanho).trim() === ""
      ) {
        cerca = null;
      }
      return linha;
    }

    if (cerca !== null) return linha;
    return substituirForaCodigoInline(linha, transformarTrecho);
  });

  return resultado.join("\n");
}

function substituirForaCodigoInline(
  linha: string,
  transformar: (trecho: string) => string,
): string {
  let saida = "";
  let i = 0;
  let inicioTexto = 0;

  while (i < linha.length) {
    if (linha[i] !== "`") {
      i += 1;
      continue;
    }
    let tam = 0;
    while (i + tam < linha.length && linha[i + tam] === "`") tam += 1;
    const fechamento = linha.indexOf("`".repeat(tam), i + tam);
    if (fechamento < 0) {
      i += tam;
      continue;
    }
    if (i > inicioTexto) {
      saida += transformar(linha.slice(inicioTexto, i));
    }
    saida += linha.slice(i, fechamento + tam);
    i = fechamento + tam;
    inicioTexto = i;
  }

  if (inicioTexto < linha.length) {
    saida += transformar(linha.slice(inicioTexto));
  }
  return saida;
}

function interpretarEmbedObsidian(interno: string): {
  alvo: string;
  alt: string;
  larguraPx: number | null;
} | null {
  const idxPipe = interno.indexOf("|");
  const alvoBruto = (idxPipe >= 0 ? interno.slice(0, idxPipe) : interno).trim();
  const extra = idxPipe >= 0 ? interno.slice(idxPipe + 1).trim() : "";
  const alvoSemSecao = alvoBruto.split("#")[0].trim();
  if (!alvoSemSecao || !ehImagem(alvoSemSecao)) return null;

  const nomeFallback = alvoSemSecao.split(/[\\/]/).pop() ?? alvoSemSecao;
  const ehLargura = /^\d+(?:x\d+)?$/i.test(extra);
  const alt = (extra && !ehLargura ? extra : nomeFallback).replace(/[[\]]/g, "");
  const larguraPx = ehLargura ? Number(extra.split(/x/i)[0]) : null;
  return { alvo: alvoSemSecao, alt, larguraPx };
}

/**
 * Prepara o Markdown da descrição do ticket para renderização:
 * converte wikilinks `[[...]]` e embeds Obsidian de imagem `![[...]]`,
 * preservando blocos e spans de código.
 */
export function prepararMarkdownDescricao(markdown: string): string {
  const comWikilinks = converterWikilinksParaMarkdown(markdown);
  if (!comWikilinks.includes("![[")) return comWikilinks;

  return transformarForaDeCodigo(comWikilinks, (trecho) =>
    trecho.replace(REGEX_EMBED_OBSIDIAN, (completo, interno: string) => {
      const embed = interpretarEmbedObsidian(interno);
      if (!embed) return completo;
      const largura = embed.larguraPx ? `#w=${embed.larguraPx}` : "";
      return `![${embed.alt}](${PREFIXO_IMAGEM_COFRE}${encodeURIComponent(embed.alvo)}${largura})`;
    }),
  );
}

function decodificarUriSeguro(valor: string): string {
  try {
    return decodeURIComponent(valor);
  } catch {
    return valor;
  }
}

function resolverCaminhoNosAnexos(
  caminhoBruto: string,
  anexos: readonly Anexo[],
): string {
  const normalizado = caminhoBruto
    .replace(/\\/g, "/")
    .replace(/^\.\//, "")
    .replace(/^\/+/, "")
    .trim();
  if (!normalizado) return "";

  const porCaminho = anexos.find(
    (a) => a.path.replace(/\\/g, "/") === normalizado,
  );
  if (porCaminho) return porCaminho.path;

  if (!normalizado.includes("/")) {
    const porNome = anexos.find(
      (a) => a.name.toLowerCase() === normalizado.toLowerCase(),
    );
    if (porNome) return porNome.path;
  }

  return normalizado;
}

/** Classifica o `src` de uma imagem da descrição como URL externa ou caminho do cofre. */
export function decodificarAlvoImagem(
  src: string | undefined,
  anexos: readonly Anexo[] = [],
): AlvoImagemDecodificado {
  const limpa = src?.trim() ?? "";
  if (!limpa) return { tipo: "invalida", alvo: "", larguraPx: null };

  if (limpa.startsWith(PREFIXO_IMAGEM_COFRE)) {
    const semPrefixo = limpa.slice(PREFIXO_IMAGEM_COFRE.length);
    const [brutoAlvo, fragmento] = semPrefixo.split("#");
    const alvoDecodificado = decodificarUriSeguro(brutoAlvo);
    const larguraMatch = fragmento?.match(/^w=(\d+)$/);
    const alvo = resolverCaminhoNosAnexos(alvoDecodificado, anexos);
    if (!alvo) return { tipo: "invalida", alvo: "", larguraPx: null };
    return {
      tipo: "cofre",
      alvo,
      larguraPx: larguraMatch ? Number(larguraMatch[1]) : null,
    };
  }

  if (/^https?:\/\//i.test(limpa)) {
    return { tipo: "externa", alvo: limpa, larguraPx: null };
  }

  if (!limpa.includes(":")) {
    const alvo = resolverCaminhoNosAnexos(decodificarUriSeguro(limpa), anexos);
    if (!alvo) return { tipo: "invalida", alvo: "", larguraPx: null };
    return { tipo: "cofre", alvo, larguraPx: null };
  }

  return { tipo: "invalida", alvo: "", larguraPx: null };
}

/**
 * Extrai as referências de imagem presentes no rascunho/descrição (Markdown padrão e `![[...]]`)
 * para exibir o preview ao vivo dentro do campo de edição.
 */
export function extrairImagensDaDescricao(
  markdown: string,
  anexos: readonly Anexo[] = [],
): ReferenciaImagemDescricao[] {
  if (!markdown.trim()) return [];
  const encontradas: ReferenciaImagemDescricao[] = [];
  const vistas = new Set<string>();

  function adicionar(
    alt: string,
    srcBruto: string,
    decodificado: AlvoImagemDecodificado,
  ) {
    if (decodificado.tipo === "invalida") return;
    if (vistas.has(decodificado.alvo)) return;
    vistas.add(decodificado.alvo);
    const nomeFallback =
      decodificado.alvo.split(/[\\/]/).pop() ?? decodificado.alvo;
    encontradas.push({
      chave: `${decodificado.tipo}:${decodificado.alvo}`,
      alt: alt.trim() || nomeFallback,
      srcBruto,
      alvo: decodificado.alvo,
      tipo: decodificado.tipo,
      larguraPx: decodificado.larguraPx,
    });
  }

  transformarForaDeCodigo(markdown, (trecho) => {
    for (const m of trecho.matchAll(REGEX_EMBED_OBSIDIAN)) {
      const embed = interpretarEmbedObsidian(m[1]);
      if (!embed) continue;
      const alvo = resolverCaminhoNosAnexos(embed.alvo, anexos);
      if (!alvo) continue;
      adicionar(embed.alt, m[0], {
        tipo: "cofre",
        alvo,
        larguraPx: embed.larguraPx,
      });
    }

    for (const m of trecho.matchAll(REGEX_IMAGEM_MARKDOWN)) {
      const alt = m[1] ?? "";
      const bruto = m[2] ?? "";
      const dest =
        bruto.startsWith("<") && bruto.endsWith(">")
          ? bruto.slice(1, -1)
          : bruto;
      const decodificado = decodificarAlvoImagem(dest, anexos);
      if (decodificado.tipo === "cofre" && !ehImagem(decodificado.alvo)) {
        continue;
      }
      adicionar(alt, dest, decodificado);
    }

    return trecho;
  });

  return encontradas;
}
