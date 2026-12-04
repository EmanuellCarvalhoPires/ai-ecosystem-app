/*
 * Validadores puros (sem DOM) das marcações HTML inline que o plugin
 * editing-toolbar escreve nas notas: <u>, <sup>, <sub>, <mark style="background:...">,
 * <font color="...">, <center> e <p align="...">.
 *
 * Lista FECHADA: qualquer outra tag, atributo extra ou valor fora do formato é
 * rejeitado (null) e o texto continua como texto. As cores são dados do usuário e
 * só chegam ao DOM (por `style` inline) depois de passar por `validarCor`, e o
 * estilo gerado só usa as propriedades `color` e `background-color`.
 */

/** Tags reconhecidas. */
export type TagHtml = "u" | "sup" | "sub" | "mark" | "font" | "center" | "p";

/** Alinhamentos aceitos em `<p align="...">` (e o implícito de `<center>`). */
export type AlinhamentoHtml = "left" | "right" | "center" | "justify";

/** Resultado da análise de uma tag de abertura válida. */
export interface AberturaHtml {
  tag: TagHtml;
  /** Estilo inline já validado (`color:...` ou `background-color:...`), ou null. */
  estilo: string | null;
  /** Alinhamento da linha (`center` e `p`), ou null. */
  alinhamento: AlinhamentoHtml | null;
  /** Tamanho, em caracteres, do texto da tag de abertura. */
  tamanhoTexto: number;
}

/** Tamanho máximo do texto de uma tag de abertura. */
export const TAMANHO_MAXIMO_ABERTURA = 120;

/** Tamanho máximo de um valor de cor. */
const TAMANHO_MAXIMO_COR = 40;

const TAGS: readonly TagHtml[] = ["u", "sup", "sub", "mark", "font", "center", "p"];

const ALINHAMENTOS: readonly AlinhamentoHtml[] = ["left", "right", "center", "justify"];

/** Padrão de validação: "#" + 3, 4, 6 ou 8 dígitos hexadecimais. */
const REGEX_HEX = /^#(?:[0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})$/i;

/** Componente numérico de rgb()/rgba(): inteiro ou decimal, opcionalmente com %. */
const NUMERO = String.raw`(?:\d+(?:\.\d+)?|\.\d+)%?`;

/**
 * Padrão de validação de rgb()/rgba(): 3 ou 4 componentes separados por vírgulas,
 * ou 3 separados por espaços com o alfa opcional depois de "/".
 */
const REGEX_RGB = new RegExp(
  String.raw`^rgba?\(\s*${NUMERO}(?:` +
    String.raw`\s*,\s*${NUMERO}\s*,\s*${NUMERO}(?:\s*,\s*${NUMERO})?` +
    String.raw`|\s+${NUMERO}\s+${NUMERO}(?:\s*\/\s*${NUMERO})?` +
    String.raw`)\s*\)$`,
  "i",
);

/**
 * Valida uma cor: `#` + 3, 4, 6 ou 8 dígitos hex, ou `rgb(...)`/`rgba(...)` só com
 * números. Devolve o valor normalizado (sem espaços nas bordas, em minúsculas) ou
 * null. Nomes de cor, `url(`, `var(`, `expression`, `;`, aspas, `\` e comentários
 * não passam (os padrões só aceitam dígitos, ".", "%", ",", "/" e espaços).
 */
export function validarCor(valor: string): string | null {
  const cor = valor.trim();
  if (cor.length === 0 || cor.length > TAMANHO_MAXIMO_COR) return null;
  if (REGEX_HEX.test(cor) || REGEX_RGB.test(cor)) return cor.toLowerCase();
  return null;
}

/** Valida o valor de `align`; só os quatro alinhamentos (sem diferenciar maiúsculas). */
export function validarAlinhamento(valor: string): AlinhamentoHtml | null {
  const alinhamento = valor.trim().toLowerCase();
  return ALINHAMENTOS.find((a) => a === alinhamento) ?? null;
}

/** Estilo inline da cor da fonte (`color:<cor>`), ou null se a cor é inválida. */
export function estiloDeCorFonte(cor: string): string | null {
  const valida = validarCor(cor);
  return valida === null ? null : `color:${valida}`;
}

/** Estilo inline da cor de fundo (`background-color:<cor>`), ou null se a cor é inválida. */
export function estiloDeFundo(cor: string): string | null {
  const valida = validarCor(cor);
  return valida === null ? null : `background-color:${valida}`;
}

/** Nome de tag da lista, em minúsculas, ou null. */
function tagDaLista(nome: string): TagHtml | null {
  const minusculo = nome.toLowerCase();
  return TAGS.find((t) => t === minusculo) ?? null;
}

/** Abertura: "<" + nome + resto até o ">" final. */
const REGEX_ABERTURA = /^<([a-z]+)([^<>]*)>$/i;

/** Um atributo com valor entre aspas duplas ou simples, a partir do início do texto. */
const REGEX_ATRIBUTO = /^([a-z][a-z-]*)\s*=\s*(?:"([^"]*)"|'([^']*)')/i;

/**
 * Lê os atributos do resto da tag (depois do nome). Cada atributo precisa de
 * espaço antes e de valor entre aspas; nome repetido ou qualquer sobra invalida.
 */
function lerAtributos(resto: string): Map<string, string> | null {
  const atributos = new Map<string, string>();
  let i = 0;
  for (;;) {
    const inicio = i;
    while (i < resto.length && (resto[i] === " " || resto[i] === "\t")) i++;
    if (i >= resto.length) return atributos;
    // Atributo colado ao anterior (ou ao nome da tag) não vale.
    if (i === inicio) return null;
    const casamento = REGEX_ATRIBUTO.exec(resto.slice(i));
    if (!casamento) return null;
    const nome = casamento[1].toLowerCase();
    if (atributos.has(nome)) return null;
    atributos.set(nome, casamento[2] ?? casamento[3] ?? "");
    i += casamento[0].length;
  }
}

/**
 * Lê o `style` de `<mark>`: UMA declaração `background:<cor>` ou
 * `background-color:<cor>`, com um ";" final opcional.
 */
function estiloDoMark(estilo: string): string | null {
  const declaracao = estilo.trim().replace(/;\s*$/, "");
  const casamento = /^background(?:-color)?\s*:\s*([\s\S]*)$/i.exec(declaracao);
  if (!casamento) return null;
  return estiloDeFundo(casamento[1]);
}

/**
 * Analisa o texto de UMA tag de abertura (ex.: `<font color="#ff0000">`).
 * Devolve null se a tag ou os atributos não são da lista fechada, se há atributo
 * extra ou repetido, se um valor falha na validação, se as aspas não fecham, se há
 * quebra de linha ou se o texto passa de TAMANHO_MAXIMO_ABERTURA caracteres.
 */
export function analisarAbertura(texto: string): AberturaHtml | null {
  if (texto.length > TAMANHO_MAXIMO_ABERTURA || /[\r\n]/.test(texto)) return null;
  const casamento = REGEX_ABERTURA.exec(texto);
  if (!casamento) return null;
  const tag = tagDaLista(casamento[1]);
  if (!tag) return null;
  const atributos = lerAtributos(casamento[2]);
  if (!atributos) return null;
  const base = { tag, tamanhoTexto: texto.length };

  switch (tag) {
    case "u":
    case "sup":
    case "sub":
      return atributos.size === 0 ? { ...base, estilo: null, alinhamento: null } : null;
    case "center":
      return atributos.size === 0 ? { ...base, estilo: null, alinhamento: "center" } : null;
    case "font": {
      const cor = atributos.get("color");
      if (atributos.size !== 1 || cor === undefined) return null;
      const estilo = estiloDeCorFonte(cor);
      return estilo === null ? null : { ...base, estilo, alinhamento: null };
    }
    case "mark": {
      const estiloBruto = atributos.get("style");
      if (atributos.size !== 1 || estiloBruto === undefined) return null;
      const estilo = estiloDoMark(estiloBruto);
      return estilo === null ? null : { ...base, estilo, alinhamento: null };
    }
    case "p": {
      const valor = atributos.get("align");
      if (atributos.size !== 1 || valor === undefined) return null;
      const alinhamento = validarAlinhamento(valor);
      return alinhamento === null ? null : { ...base, estilo: null, alinhamento };
    }
  }
}

/** Nome da tag de um fechamento da lista (`</u>`, `</FONT >`...), ou null. */
export function nomeDoFechamento(texto: string): TagHtml | null {
  const casamento = /^<\/([a-z]+)[ \t]*>$/i.exec(texto);
  return casamento ? tagDaLista(casamento[1]) : null;
}

/** Diz se a tag é de linha inteira (alinhamento), e não inline. */
export function ehTagDeLinha(tag: TagHtml): tag is "center" | "p" {
  return tag === "center" || tag === "p";
}
