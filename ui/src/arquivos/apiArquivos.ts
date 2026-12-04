// Cliente dos comandos de leitura de documentos (src-tauri/src/arquivos.rs): docx, xlsx, pdf e csv.
import { invoke } from "@tauri-apps/api/core";

/** Imagem embutida num .docx, codificada em base64. */
export interface ImagemDocx {
  tipo_mime: string;
  dados: string;
  largura?: number;
  altura?: number;
  descricao?: string;
}

/** Trecho de texto ou imagem dentro de um parágrafo de .docx. */
export interface TrechoDocx {
  texto: string;
  negrito?: boolean;
  italico?: boolean;
  codigo?: boolean;
  sublinhado?: boolean;
  tachado?: boolean;
  sobrescrito?: boolean;
  subscrito?: boolean;
  link?: string;
  imagem?: ImagemDocx;
}

/** Metadados de lista de um parágrafo de .docx. */
export interface ItemListaDocx {
  ordenada: boolean;
  nivel: number;
}

/** Parágrafo estruturado de um .docx. */
export interface ParagrafoDocx {
  trechos: TrechoDocx[];
  titulo?: number;
  variante?: string;
  lista?: ItemListaDocx;
  alinhamento?: string;
}

/** Célula de uma tabela de .docx. */
export interface CelulaDocx {
  paragrafos: ParagrafoDocx[];
  colspan: number;
  rowspan: number;
  oculta: boolean;
}

/** Linha de uma tabela de .docx. */
export interface LinhaDocx {
  cabecalho: boolean;
  celulas: CelulaDocx[];
}

/** Bloco do corpo de um .docx: parágrafo ou tabela. */
export type BlocoDocx =
  | ({ tipo: "paragrafo" } & ParagrafoDocx)
  | { tipo: "tabela"; linhas: LinhaDocx[] };

/** Documento .docx pronto para exibição. */
export interface DocumentoExibicao {
  blocos: BlocoDocx[];
  avisos: string[];
}

/** Uma aba de planilha; `truncada` avisa que linhas ou colunas foram cortadas. */
export interface AbaPlanilha {
  nome: string;
  linhas: string[][];
  numericas?: number[][];
  linhas_congeladas?: number;
  truncada: boolean;
}

/** Tabela lida de um csv; `truncada` avisa que linhas ou colunas foram cortadas. */
export interface TabelaCsv {
  delimitador: string;
  linhas: string[][];
  truncada: boolean;
}

/** Documento estruturado de um .docx do cofre. */
export function documentoDocx(caminho: string): Promise<DocumentoExibicao> {
  return invoke<DocumentoExibicao>("documento_docx", { caminho });
}

/** Abas de um .xlsx do cofre. */
export function planilhaXlsx(caminho: string): Promise<AbaPlanilha[]> {
  return invoke<AbaPlanilha[]>("planilha_xlsx", { caminho });
}

/** Texto de cada página de um .pdf do cofre. */
export function pdfTexto(caminho: string): Promise<string[]> {
  return invoke<string[]>("pdf_texto", { caminho });
}

/** Tabela de um .csv do cofre. */
export function tabelaCsv(caminho: string): Promise<TabelaCsv> {
  return invoke<TabelaCsv>("tabela_csv", { caminho });
}

/** Tabela de um texto delimitado que ainda não foi gravado. */
export function tabelaCsvTexto(texto: string): Promise<TabelaCsv> {
  return invoke<TabelaCsv>("tabela_csv_texto", { conteudo: texto });
}
