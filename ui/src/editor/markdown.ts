import { insertNewlineContinueMarkup, markdown, markdownLanguage } from "@codemirror/lang-markdown";
import type { KeyBinding } from "@codemirror/view";
import type { Extension } from "@codemirror/state";
import { tags } from "@lezer/highlight";
import { GFM, parser } from "@lezer/markdown";
import type {
  BlockContext,
  InlineContext,
  Line,
  MarkdownConfig,
  MarkdownParser,
} from "@lezer/markdown";
import { extrairFrontmatter } from "./frontmatter";
import { TAMANHO_MAXIMO_ABERTURA, analisarAbertura, ehTagDeLinha, nomeDoFechamento } from "./htmlSeguro";
import type { AberturaHtml } from "./htmlSeguro";

// Códigos de caractere usados pelos parsers.
const COLCHETE_ABRE = 91; // [
const COLCHETE_FECHA = 93; // ]
const EXCLAMACAO = 33; // !
const BARRA_VERTICAL = 124; // |
const NUMERAL = 35; // #
const IGUAL = 61; // =
const PORCENTO = 37; // %
const MENOR = 60; // <
const ESPACO = 32;
const TAB = 9;
const LF = 10;
const CR = 13;

/** Resultado da leitura de um wikilink ou embed. */
interface LeituraLink {
  alvoDe: number;
  alvoAte: number;
  /** Posição do "|" (-1 se não há alias/opção). */
  barra: number;
  /** Posição do primeiro "]" de fechamento. */
  fechaDe: number;
}

/**
 * Lê o conteúdo de "[[...]]" a partir de `inicio` (logo depois do "[["):
 * mesma linha, não vazio, sem "[" nem "]" dentro. Devolve null se inválido.
 */
function lerConteudoLink(cx: InlineContext, inicio: number): LeituraLink | null {
  let barra = -1;
  let i = inicio;
  for (;; i++) {
    const c = cx.char(i);
    if (c === -1 || c === LF || c === CR || c === COLCHETE_ABRE) return null;
    if (c === COLCHETE_FECHA) break;
    if (c === BARRA_VERTICAL && barra < 0) barra = i;
  }
  if (cx.char(i + 1) !== COLCHETE_FECHA) return null;
  if (i === inicio) return null;
  const alvoAte = barra >= 0 ? barra : i;
  // Alvo vazio (ex.: "[[|apelido]]") não vale.
  if (alvoAte === inicio) return null;
  return { alvoDe: inicio, alvoAte, barra, fechaDe: i };
}

/** Parser inline de wikilink: [[Nota]], [[Nota#Seção|apelido]]. */
function analisarWikilink(cx: InlineContext, proximo: number, pos: number): number {
  if (proximo !== COLCHETE_ABRE || cx.char(pos + 1) !== COLCHETE_ABRE) return -1;
  const leitura = lerConteudoLink(cx, pos + 2);
  if (!leitura) return -1;
  const { alvoDe, alvoAte, barra, fechaDe } = leitura;
  const filhos = [
    cx.elt("WikilinkMarca", pos, pos + 2),
    cx.elt("WikilinkAlvo", alvoDe, alvoAte),
  ];
  // Alias vazio ("[[a|]]") não gera marca nem nó de alias.
  if (barra >= 0 && fechaDe > barra + 1) {
    filhos.push(cx.elt("WikilinkMarca", barra, barra + 1));
    filhos.push(cx.elt("WikilinkAlias", barra + 1, fechaDe));
  }
  filhos.push(cx.elt("WikilinkMarca", fechaDe, fechaDe + 2));
  return cx.addElement(cx.elt("Wikilink", pos, fechaDe + 2, filhos));
}

/** Parser inline de embed: ![[arquivo]], ![[img.png|200]]. */
function analisarEmbed(cx: InlineContext, proximo: number, pos: number): number {
  if (
    proximo !== EXCLAMACAO ||
    cx.char(pos + 1) !== COLCHETE_ABRE ||
    cx.char(pos + 2) !== COLCHETE_ABRE
  ) {
    return -1;
  }
  const leitura = lerConteudoLink(cx, pos + 3);
  if (!leitura) return -1;
  const { alvoDe, alvoAte, fechaDe } = leitura;
  return cx.addElement(
    cx.elt("Embed", pos, fechaDe + 2, [
      cx.elt("EmbedMarca", pos, pos + 3),
      cx.elt("EmbedAlvo", alvoDe, alvoAte),
      cx.elt("EmbedMarca", fechaDe, fechaDe + 2),
    ]),
  );
}

const CARACTERE_ETIQUETA = /[\p{L}\p{N}_\-/]/u;

/** Parser inline de etiqueta: #tag, #pasta/sub. */
function analisarEtiqueta(cx: InlineContext, proximo: number, pos: number): number {
  if (proximo !== NUMERAL) return -1;
  // Antes do início do texto inline, char() devolve NaN (charCodeAt fora do
  // intervalo); por isso o início é testado pela posição.
  if (pos > cx.offset) {
    const anterior = cx.char(pos - 1);
    if (anterior !== ESPACO && anterior !== TAB && anterior !== LF && anterior !== CR) {
      return -1;
    }
  }
  const resto = cx.slice(pos + 1, cx.end);
  let corpo = "";
  for (const caractere of resto) {
    if (!CARACTERE_ETIQUETA.test(caractere)) break;
    corpo += caractere;
  }
  // Uma "/" final não faz parte da etiqueta.
  corpo = corpo.replace(/\/+$/, "");
  if (corpo.length === 0 || !/\P{N}/u.test(corpo)) return -1;
  const fim = pos + 1 + corpo.length;
  return cx.addElement(cx.elt("Etiqueta", pos, fim));
}

/**
 * Cria um parser inline para um marcador duplo (== ou %%) que envolve
 * conteúdo não vazio, com fechamento no restante do texto inline.
 */
function criarParserDuplo(
  caractere: number,
  nome: string,
  nomeMarca: string,
  semEspacoNasBordas: boolean,
): (cx: InlineContext, proximo: number, pos: number) => number {
  const marca = String.fromCharCode(caractere).repeat(2);
  return (cx, proximo, pos) => {
    if (proximo !== caractere || cx.char(pos + 1) !== caractere) return -1;
    if (cx.char(pos - 1) === caractere) return -1;
    const resto = cx.slice(pos + 2, cx.end);
    const indice = resto.indexOf(marca);
    if (indice <= 0) return -1;
    const conteudo = resto.slice(0, indice);
    if (semEspacoNasBordas && (/^\s/.test(conteudo) || /\s$/.test(conteudo))) return -1;
    const fechaDe = pos + 2 + indice;
    return cx.addElement(
      cx.elt(nome, pos, fechaDe + 2, [
        cx.elt(nomeMarca, pos, pos + 2),
        cx.elt(nomeMarca, fechaDe, fechaDe + 2),
      ]),
    );
  };
}

/**
 * Parser de bloco de frontmatter: "---" na primeira linha do texto até o
 * próximo "---". Sem fechamento, não consome nada (o "---" segue como régua).
 */
function analisarFrontmatter(cx: BlockContext, line: Line): boolean {
  if (cx.lineStart !== 0 || cx.depth !== 1 || line.text.trimEnd() !== "---") return false;

  // Olha o texto adiante sem consumir linhas: nextLine() não tem volta, e o
  // "---" precisa continuar disponível para a régua se não houver fechamento.
  // `input` é interno do Lezer (não está nas declarações de tipo).
  const entrada = (cx as unknown as { input?: { length: number; read(de: number, ate: number): string } }).input;
  if (!entrada) return false;
  const bloco = extrairFrontmatter(entrada.read(0, entrada.length));
  if (!bloco) return false;

  // Posição do fim da linha de fechamento (sem a quebra de linha).
  let fimFechamento = bloco.fim;
  const texto = entrada.read(0, bloco.fim);
  if (texto.endsWith("\n")) fimFechamento -= 1;
  if (texto.endsWith("\r\n")) fimFechamento -= 1;

  // Avança até a linha de fechamento.
  while (cx.lineStart + line.text.length < fimFechamento) {
    if (!cx.nextLine()) break;
  }
  const fim = cx.lineStart + line.text.length;
  cx.addElement(cx.elt("Frontmatter", 0, fim));
  cx.nextLine();
  return true;
}

/*
 * HTML inline do plugin editing-toolbar (<u>, <sup>, <sub>, <mark style>, <font color>,
 * <center>, <p align>).
 *
 * Árvore padrão do @lezer/markdown: no meio do parágrafo cada tag vira um HTMLTag
 * solto ("a <u>b</u> c" = Paragraph > HTMLTag "<u>", HTMLTag "</u>"), sem nó que
 * ligue abertura e fechamento; e uma linha que COMEÇA com <center> ou <p ...> vira
 * HTMLBlock (bloco HTML, que nem passa pelo parser inline e ainda engole as linhas
 * seguintes até uma linha vazia).
 *
 * Abordagem escolhida (lista FECHADA, validada por htmlSeguro.ts):
 * - Parser INLINE próprio em "<", antes do HTMLTag padrão: só para u, sup, sub, mark
 *   e font. Na MESMA linha precisa haver uma abertura válida e o fechamento da mesma
 *   tag (o primeiro; se a mesma tag abre de novo antes dele, não casa). Cria
 *   HtmlFormatacao > HtmlAbre, <miolo>, HtmlFecha; o miolo é analisado de novo pelo
 *   parser inline completo (cx.parser.parseInline), então negrito, links, wikilinks
 *   etc. continuam funcionando dentro dele.
 * - Parser de BLOCO próprio, antes do HTMLBlock padrão: só para center e p align, numa
 *   linha inteira da forma <abertura>miolo</fechamento> (espaços no fim são aceitos e
 *   ficam fora do nó). Gera Paragraph > HtmlFormatacao com os mesmos filhos e só
 *   consome essa linha. center e p são tags de bloco: no meio de uma linha não viram
 *   nó (ficam como o Lezer trata hoje).
 * Tudo o que não casa continua exatamente como antes (HTMLTag ou HTMLBlock).
 */

/** Uma formatação HTML reconhecida num texto de uma linha (posições relativas ao texto). */
interface LeituraHtml {
  abertura: AberturaHtml;
  /** Fim da tag de abertura (início do miolo). */
  fimAbre: number;
  /** Início e fim da tag de fechamento. */
  fechaDe: number;
  fechaAte: number;
}

/**
 * Lê, no início de `texto` (uma única linha, começando no "<"), uma abertura válida
 * seguida do fechamento correspondente com miolo não vazio. Devolve null se não casa.
 */
function lerFormatacaoHtml(texto: string): LeituraHtml | null {
  const fimAbre = texto.indexOf(">") + 1;
  if (fimAbre <= 0 || fimAbre > TAMANHO_MAXIMO_ABERTURA) return null;
  const abertura = analisarAbertura(texto.slice(0, fimAbre));
  if (!abertura) return null;
  const resto = texto.slice(fimAbre);
  // A tag vem da lista fechada (letras apenas): seguro montar a expressão.
  const fechamento = new RegExp(`</${abertura.tag}[ \\t]*>`, "i").exec(resto);
  if (!fechamento || fechamento.index === 0) return null;
  if (nomeDoFechamento(fechamento[0]) !== abertura.tag) return null;
  // Sem aninhar a mesma tag: a abertura interna, se houver, é que pode casar.
  const miolo = resto.slice(0, fechamento.index);
  if (new RegExp(`<${abertura.tag}[\\s>]`, "i").test(miolo)) return null;
  const fechaDe = fimAbre + fechamento.index;
  return { abertura, fimAbre, fechaDe, fechaAte: fechaDe + fechamento[0].length };
}

/** Elemento HtmlFormatacao que começa em `inicio` (posição no documento). */
function elementoHtml(
  cx: InlineContext | BlockContext,
  texto: string,
  inicio: number,
  leitura: LeituraHtml,
) {
  const mioloDe = inicio + leitura.fimAbre;
  const fechaDe = inicio + leitura.fechaDe;
  const fim = inicio + leitura.fechaAte;
  const miolo = cx.parser.parseInline(texto.slice(leitura.fimAbre, leitura.fechaDe), mioloDe);
  return cx.elt("HtmlFormatacao", inicio, fim, [
    cx.elt("HtmlAbre", inicio, mioloDe),
    ...miolo,
    cx.elt("HtmlFecha", fechaDe, fim),
  ]);
}

/** Parser inline das tags u, sup, sub, mark e font. */
function analisarHtmlInline(cx: InlineContext, proximo: number, pos: number): number {
  if (proximo !== MENOR) return -1;
  let fimDaLinha = pos;
  while (fimDaLinha < cx.end) {
    const c = cx.char(fimDaLinha);
    if (c === LF || c === CR) break;
    fimDaLinha++;
  }
  const texto = cx.slice(pos, fimDaLinha);
  const leitura = lerFormatacaoHtml(texto);
  if (!leitura || ehTagDeLinha(leitura.abertura.tag)) return -1;
  return cx.addElement(elementoHtml(cx, texto, pos, leitura));
}

/** Linha inteira <center>...</center> ou <p align="...">...</p>, ou null. */
function lerLinhaHtml(line: Line): { texto: string; leitura: LeituraHtml } | null {
  if (line.next !== MENOR || line.indent - line.baseIndent >= 4) return null;
  const texto = line.text.slice(line.pos).replace(/[ \t]+$/, "");
  const leitura = lerFormatacaoHtml(texto);
  if (!leitura || !ehTagDeLinha(leitura.abertura.tag)) return null;
  if (leitura.fechaAte !== texto.length) return null;
  return { texto, leitura };
}

/** Parser de bloco da linha de alinhamento (center / p align). */
function analisarLinhaHtml(cx: BlockContext, line: Line): boolean {
  const linhaHtml = lerLinhaHtml(line);
  if (!linhaHtml) return false;
  const inicio = cx.lineStart + line.pos;
  const formatacao = elementoHtml(cx, linhaHtml.texto, inicio, linhaHtml.leitura);
  cx.addElement(cx.elt("Paragraph", inicio, formatacao.to, [formatacao]));
  cx.nextLine();
  return true;
}

/** Extensões do parser Markdown para a sintaxe do Obsidian. */
export const extensoesObsidian: MarkdownConfig[] = [
  {
    defineNodes: [
      { name: "Wikilink" },
      { name: "WikilinkMarca", style: tags.processingInstruction },
      { name: "WikilinkAlvo", style: tags.link },
      { name: "WikilinkAlias", style: tags.link },
      { name: "Embed" },
      { name: "EmbedMarca", style: tags.processingInstruction },
      { name: "EmbedAlvo", style: tags.link },
      { name: "Etiqueta", style: tags.labelName },
      { name: "Destaque" },
      { name: "DestaqueMarca", style: tags.processingInstruction },
      { name: "Comentario", style: tags.comment },
      { name: "ComentarioMarca", style: tags.processingInstruction },
      { name: "Frontmatter", block: true, style: tags.meta },
      { name: "HtmlFormatacao" },
      // Sem estilo de realce: a aparência das tags vem das regras do preview.
      { name: "HtmlAbre" },
      { name: "HtmlFecha" },
    ],
    parseInline: [
      { name: "Wikilink", parse: analisarWikilink, before: "Link" },
      { name: "Embed", parse: analisarEmbed, before: "Image" },
      { name: "Etiqueta", parse: analisarEtiqueta },
      {
        name: "Destaque",
        parse: criarParserDuplo(IGUAL, "Destaque", "DestaqueMarca", true),
      },
      {
        name: "Comentario",
        parse: criarParserDuplo(PORCENTO, "Comentario", "ComentarioMarca", false),
      },
      { name: "HtmlFormatacao", parse: analisarHtmlInline, before: "HTMLTag" },
    ],
    parseBlock: [
      { name: "Frontmatter", parse: analisarFrontmatter, before: "LinkReference" },
      {
        name: "HtmlLinha",
        parse: analisarLinhaHtml,
        // A linha também encerra um parágrafo em andamento (como o HTMLBlock faria).
        endLeaf: (_cx, line) => lerLinhaHtml(line) !== null,
        before: "HTMLBlock",
      },
    ],
  },
];

/** Parser Markdown (GFM + Obsidian) para testes e análise sem editor. */
export function criarParser(): MarkdownParser {
  return parser.configure([GFM, ...extensoesObsidian]);
}

/** Extensão de linguagem Markdown para o editor (sem o keymap do Markdown). */
/**
 * Enter continua listas numeradas, com marcadores e de tarefas (e citações): no fim de um item cria
 * o próximo ("1." vira "2."), em item vazio sai da lista. Fora de lista devolve false e o Enter
 * comum segue. Separado de `extensaoMarkdown` porque a extensão roda com `addKeymap: false`.
 */
export const mapaEnterLista: KeyBinding[] = [{ key: "Enter", run: insertNewlineContinueMarkup }];

export function extensaoMarkdown(): Extension {
  return markdown({
    base: markdownLanguage,
    extensions: extensoesObsidian,
    addKeymap: false,
  });
}
