// Funções puras dos visualizadores de arquivo: letras de coluna, largura da
// grade, alinhamento numérico, agrupamento de blocos do docx, tipo MIME de imagem e nome do arquivo.
import type { BlocoDocx, ParagrafoDocx } from "./apiArquivos";

/** Letra da coluna de planilha: 0 => "A", 25 => "Z", 26 => "AA". */
export function letraDaColuna(indice0: number): string {
  let resto = Math.max(0, Math.floor(indice0)) + 1;
  let letras = "";
  while (resto > 0) {
    const digito = (resto - 1) % 26;
    letras = String.fromCharCode(65 + digito) + letras;
    resto = Math.floor((resto - 1) / 26);
  }
  return letras;
}

/** Letras das primeiras `quantidade` colunas. */
export function cabecalhosColunas(quantidade: number): string[] {
  const total = Math.max(0, Math.floor(quantidade));
  return Array.from({ length: total }, (_, indice) => letraDaColuna(indice));
}

/** Maior quantidade de células entre as linhas. */
export function larguraDaGrade(linhas: string[][]): number {
  let largura = 0;
  for (const linha of linhas) {
    if (linha.length > largura) largura = linha.length;
  }
  return largura;
}

const REGEX_NUMERO_FORMATADO =
  /^[+-]?(?:R\$\s*)?(?:\d+|\d{1,3}(?:[.,]\d{3})+)(?:[.,]\d+)?%?$|^\((?:R\$\s*)?(?:\d+|\d{1,3}(?:[.,]\d{3})+)(?:[.,]\d+)?\)$/;

const REGEX_DATA_OU_HORA =
  /^\d{1,2}\/\d{1,2}\/\d{2,4}(?:\s+\d{1,2}:\d{2}(?::\d{2})?)?$|^\d{4}-\d{2}-\d{2}$|^\d{1,2}:\d{2}(?::\d{2})?(?:\s*(?:AM|PM))?$/i;

/**
 * Indica se o texto de uma célula representa número, moeda, percentual, data ou hora
 * (usado quando a planilha não informa explicitamente a lista de colunas numéricas).
 */
export function ehValorNumerico(valor: string): boolean {
  const aparado = valor.trim();
  if (aparado === "") return false;
  // Evita tratar códigos com zeros à esquerda (ex.: "00123") como número.
  if (/^0\d+$/.test(aparado)) return false;
  return REGEX_NUMERO_FORMATADO.test(aparado) || REGEX_DATA_OU_HORA.test(aparado);
}

/** Indica se a célula `(indiceLinha, indiceColuna)` deve ser alinhada à direita. */
export function celulaEhNumerica(
  valor: string,
  indiceLinha: number,
  indiceColuna: number,
  numericas?: number[][],
  ehCabecalho = false,
): boolean {
  if (ehCabecalho) return false;
  if (numericas !== undefined) {
    return numericas[indiceLinha]?.includes(indiceColuna) ?? false;
  }
  return ehValorNumerico(valor);
}

/** Item de lista do docx já organizado em árvore por nível de recuo. */
export interface ItemListaDocxArvore {
  paragrafo: ParagrafoDocx;
  sublistas: ListaDocxAgrupada[];
}

/** Lista ordenada ou com marcadores pronta para renderizar. */
export interface ListaDocxAgrupada {
  ordenada: boolean;
  nivel: number;
  itens: ItemListaDocxArvore[];
}

/** Bloco do docx após agrupar parágrafos consecutivos de lista. */
export type BlocoDocxAgrupado =
  | { tipo: "paragrafo"; paragrafo: ParagrafoDocx }
  | { tipo: "lista"; lista: ListaDocxAgrupada }
  | { tipo: "tabela"; linhas: Extract<BlocoDocx, { tipo: "tabela" }>["linhas"] };

function montarArvoreDeLista(paragrafos: ParagrafoDocx[]): ListaDocxAgrupada[] {
  const raizes: ListaDocxAgrupada[] = [];
  const pilha: ListaDocxAgrupada[] = [];

  for (const p of paragrafos) {
    const info = p.lista ?? { ordenada: false, nivel: 0 };
    while (pilha.length > 0 && pilha[pilha.length - 1].nivel > info.nivel) {
      pilha.pop();
    }
    if (
      pilha.length > 0 &&
      pilha[pilha.length - 1].nivel === info.nivel &&
      pilha[pilha.length - 1].ordenada !== info.ordenada
    ) {
      pilha.pop();
    }
    let listaAtual = pilha[pilha.length - 1];
    if (!listaAtual || listaAtual.nivel < info.nivel) {
      const nova: ListaDocxAgrupada = {
        ordenada: info.ordenada,
        nivel: info.nivel,
        itens: [],
      };
      if (!listaAtual) {
        raizes.push(nova);
      } else {
        let ultimoItem = listaAtual.itens[listaAtual.itens.length - 1];
        if (!ultimoItem) {
          ultimoItem = { paragrafo: { trechos: [] }, sublistas: [] };
          listaAtual.itens.push(ultimoItem);
        }
        ultimoItem.sublistas.push(nova);
      }
      pilha.push(nova);
      listaAtual = nova;
    }
    listaAtual.itens.push({ paragrafo: p, sublistas: [] });
  }
  return raizes;
}

/** Agrupa parágrafos consecutivos de lista em blocos `lista`, mantendo a ordem do documento. */
export function agruparBlocosDocx(blocos: BlocoDocx[]): BlocoDocxAgrupado[] {
  const saida: BlocoDocxAgrupado[] = [];
  let bufferLista: ParagrafoDocx[] = [];

  const fecharLista = () => {
    if (bufferLista.length === 0) return;
    for (const lista of montarArvoreDeLista(bufferLista)) {
      saida.push({ tipo: "lista", lista });
    }
    bufferLista = [];
  };

  for (const bloco of blocos) {
    if (bloco.tipo === "tabela") {
      fecharLista();
      saida.push({ tipo: "tabela", linhas: bloco.linhas });
      continue;
    }
    if (bloco.lista !== undefined) {
      bufferLista.push(bloco);
    } else {
      fecharLista();
      saida.push({ tipo: "paragrafo", paragrafo: bloco });
    }
  }
  fecharLista();
  return saida;
}

const TIPOS_IMAGEM: Record<string, string> = {
  png: "image/png",
  jpg: "image/jpeg",
  jpeg: "image/jpeg",
  gif: "image/gif",
  webp: "image/webp",
  svg: "image/svg+xml",
  bmp: "image/bmp",
};

/** Nível de título (1 a 6) de um parágrafo de docx: pelo `titulo`, `nivel` ou pelo estilo "Heading N"/"Título N"; senão null. */
export function nivelDoTitulo(paragrafo: {
  titulo?: number | null;
  estilo?: string | null;
  nivel?: number | null;
}): number | null {
  const direto = paragrafo.titulo ?? paragrafo.nivel;
  if (typeof direto === "number" && Number.isInteger(direto) && direto >= 1 && direto <= 6) return direto;
  const casamento = /^(?:heading|t[ií]tulo)\s*([1-6])$/i.exec((paragrafo.estilo ?? "").trim());
  return casamento ? Number(casamento[1]) : null;
}

/** Último segmento do caminho, com a extensão. */
export function nomeDoArquivo(caminho: string): string {
  return caminho.slice(caminho.lastIndexOf("/") + 1);
}

/** Tipo MIME da imagem pela extensão (sem diferenciar maiúsculas); desconhecida => null. */
export function tipoMimeImagem(caminho: string): string | null {
  const nome = nomeDoArquivo(caminho);
  const ponto = nome.lastIndexOf(".");
  if (ponto < 0) return null;
  return TIPOS_IMAGEM[nome.slice(ponto + 1).toLowerCase()] ?? null;
}
