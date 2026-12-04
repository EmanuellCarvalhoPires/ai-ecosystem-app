import { EditorSelection, type EditorState, type Transaction } from "@codemirror/state";

/** Comando de edição no formato de um StateCommand do CodeMirror. */
export type Comando = (alvo: {
  state: EditorState;
  dispatch: (tr: Transaction) => void;
}) => boolean;

/** Quebra o texto em linhas, aceitando "\r\n". */
function linhasDe(texto: string): string[] {
  return texto.replace(/\r\n/g, "\n").split("\n");
}

const vazia = (linha: string): boolean => linha.trim() === "";

// ---------------------------------------------------------------------------
// Texto
// ---------------------------------------------------------------------------

const TAGS_HTML = /<\/?(?:u|sup|sub|center|p|font|mark)(?:\s[^>]*)?>/gi;

/** Remove a marcação Markdown e as tags HTML da lista fechada, mantendo o texto. */
export function textoPuro(texto: string): string {
  return linhasDe(texto)
    .map((original) => {
      let linha = original;
      linha = linha.replace(/^(\s*>\s?)+/, "");
      linha = linha.replace(/^\s{0,3}#{1,6}\s+/, "");
      linha = linha.replace(/^(\s*)(?:[-*+]|\d+[.)])\s+(?:\[[ xX]\]\s+)?/, "$1");
      linha = linha.replace(/!\[\[[^\]]*\]\]/g, "");
      linha = linha.replace(/!\[[^\]]*\]\([^)]*\)/g, "");
      linha = linha.replace(/\[\[[^\]|]*\|([^\]]*)\]\]/g, "$1");
      linha = linha.replace(/\[\[([^\]]*)\]\]/g, "$1");
      linha = linha.replace(/\[([^\]]*)\]\([^)]*\)/g, "$1");
      linha = linha.replace(TAGS_HTML, "");
      linha = linha.replace(/`([^`]*)`/g, "$1");
      linha = linha.replace(/\*\*\*([^*]+)\*\*\*/g, "$1");
      linha = linha.replace(/\*\*([^*]+)\*\*/g, "$1");
      linha = linha.replace(/\*([^*]+)\*/g, "$1");
      linha = linha.replace(/(^|[^\w])__([^_]+)__(?!\w)/g, "$1$2");
      linha = linha.replace(/(^|[^\w])_([^_]+)_(?!\w)/g, "$1$2");
      linha = linha.replace(/~~([^~]+)~~/g, "$1");
      linha = linha.replace(/==([^=]+)==/g, "$1");
      return linha;
    })
    .join("\n");
}

/** Converte entre caracteres de largura inteira (U+FF01..U+FF5E, U+3000) e ASCII. */
export function converterLargura(texto: string, para: "inteira" | "meia"): string {
  let resultado = "";
  for (const c of texto) {
    const codigo = c.codePointAt(0) ?? 0;
    if (para === "inteira") {
      if (codigo === 0x20) resultado += "　";
      else if (codigo >= 0x21 && codigo <= 0x7e) resultado += String.fromCodePoint(codigo + 0xfee0);
      else resultado += c;
    } else if (codigo === 0x3000) {
      resultado += " ";
    } else if (codigo >= 0xff01 && codigo <= 0xff5e) {
      resultado += String.fromCodePoint(codigo - 0xfee0);
    } else {
      resultado += c;
    }
  }
  return resultado;
}

// ---------------------------------------------------------------------------
// Linhas
// ---------------------------------------------------------------------------

/** Põe uma linha em branco entre linhas não vazias consecutivas. */
export function inserirLinhasEmBranco(texto: string): string {
  const linhas = linhasDe(texto);
  const saida: string[] = [];
  linhas.forEach((linha, i) => {
    saida.push(linha);
    const proxima = linhas[i + 1];
    if (proxima !== undefined && !vazia(linha) && !vazia(proxima)) saida.push("");
  });
  return saida.join("\n");
}

/** Remove todas as linhas em branco. */
export function removerLinhasEmBranco(texto: string): string {
  return linhasDe(texto)
    .filter((l) => !vazia(l))
    .join("\n");
}

/** Quebra cada linha no separador (separador vazio devolve o texto como veio). */
export function dividirLinhas(texto: string, separador: string): string {
  const linhas = linhasDe(texto);
  if (separador === "") return linhas.join("\n");
  return linhas.flatMap((l) => l.split(separador)).join("\n");
}

/** Junta todas as linhas não vazias com o separador. */
export function mesclarLinhas(texto: string, separador: string): string {
  return linhasDe(texto)
    .filter((l) => !vazia(l))
    .join(separador);
}

/** Mantém só a primeira ocorrência de cada linha, na ordem original (linhas vazias ficam). */
export function removerLinhasDuplicadas(texto: string): string {
  const vistas = new Set<string>();
  return linhasDe(texto)
    .filter((linha) => {
      if (vazia(linha)) return true;
      if (vistas.has(linha)) return false;
      vistas.add(linha);
      return true;
    })
    .join("\n");
}

// ---------------------------------------------------------------------------
// Processamento
// ---------------------------------------------------------------------------

/** Põe prefixo e sufixo em cada linha não vazia. */
export function adicionarPrefixoSufixo(texto: string, prefixo: string, sufixo: string): string {
  return linhasDe(texto)
    .map((l) => (vazia(l) ? l : prefixo + l + sufixo))
    .join("\n");
}

/** Numera as linhas não vazias; `formato` contém `{n}` (ex.: "{n}. "). */
export function numerarLinhas(
  texto: string,
  opcoes: { inicio: number; passo: number; formato: string },
): string {
  let n = opcoes.inicio;
  return linhasDe(texto)
    .map((l) => {
      if (vazia(l)) return l;
      const rotulo = opcoes.formato.split("{n}").join(String(n));
      n += opcoes.passo;
      return rotulo + l;
    })
    .join("\n");
}

/** Remove espaços e tabs do fim de cada linha. */
export function removerEspacosNoFimDasLinhas(texto: string): string {
  return linhasDe(texto)
    .map((l) => l.replace(/[ \t]+$/, ""))
    .join("\n");
}

/** Reduz espaços/tabs seguidos a um só, preservando o recuo do começo da linha. */
export function reduzirEspacosExtras(texto: string): string {
  return linhasDe(texto)
    .map((l) => {
      const recuo = /^[ \t]*/.exec(l)?.[0] ?? "";
      return recuo + l.slice(recuo.length).replace(/[ \t]{2,}/g, " ");
    })
    .join("\n");
}

/** Remove espaços, tabs e quebras de linha. */
export function removerTodosOsEspacos(texto: string): string {
  return texto.replace(/\s+/g, "");
}

// ---------------------------------------------------------------------------
// Avançadas
// ---------------------------------------------------------------------------

function celulaDeTabela(valor: string): string {
  return valor.trim().replace(/\|/g, "\\|");
}

function montarLinhaTabela(celulas: string[], colunas: number): string {
  const completas = Array.from({ length: colunas }, (_, i) => celulas[i] ?? "");
  return "| " + completas.join(" | ") + " |";
}

/** Cada linha vira uma linha de tabela (colunas por TAB ou vírgula; 1ª linha é o cabeçalho). */
export function listaParaTabela(texto: string): string {
  const linhas = linhasDe(texto)
    .filter((l) => !vazia(l))
    .map((l) => l.replace(/^\s*[-*+] /, ""));
  if (linhas.length === 0) return "";
  const separador = linhas.some((l) => l.includes("\t")) ? "\t" : ",";
  const matriz = linhas.map((l) => l.split(separador).map(celulaDeTabela));
  const colunas = Math.max(...matriz.map((m) => m.length));
  const saida = [montarLinhaTabela(matriz[0], colunas)];
  saida.push("| " + Array.from({ length: colunas }, () => "---").join(" | ") + " |");
  for (const celulas of matriz.slice(1)) saida.push(montarLinhaTabela(celulas, colunas));
  return saida.join("\n");
}

/** Cada linha de dado da tabela vira "- c1, c2"; a linha separadora é ignorada. */
export function tabelaParaLista(texto: string): string {
  const saida: string[] = [];
  for (const linha of linhasDe(texto)) {
    if (vazia(linha)) continue;
    if (/^[\s|:-]+$/.test(linha) && linha.includes("-")) continue;
    let miolo = linha.trim();
    if (miolo.startsWith("|")) miolo = miolo.slice(1);
    if (miolo.endsWith("|") && !miolo.endsWith("\\|")) miolo = miolo.slice(0, -1);
    const celulas = miolo
      .split(/(?<!\\)\|/)
      .map((c) => c.trim().replace(/\\\|/g, "|"));
    saida.push("- " + celulas.join(", "));
  }
  return saida.join("\n");
}

/** Devolve, uma por linha, cada trecho entre `inicio` e o próximo `fim`, sem repetir. */
export function extrairEntre(texto: string, inicio: string, fim: string): string {
  if (inicio === "" || fim === "") return texto;
  const achados: string[] = [];
  let pos = 0;
  while (pos < texto.length) {
    const a = texto.indexOf(inicio, pos);
    if (a < 0) break;
    const comeco = a + inicio.length;
    const b = texto.indexOf(fim, comeco);
    if (b < 0) break;
    const trecho = texto.slice(comeco, b);
    if (!achados.includes(trecho)) achados.push(trecho);
    pos = b + fim.length;
  }
  return achados.join("\n");
}

// ---------------------------------------------------------------------------
// Adaptador e catálogo
// ---------------------------------------------------------------------------

/**
 * Cria um Comando que troca cada faixa NÃO vazia da seleção pelo resultado da
 * ferramenta. Sem nenhuma faixa selecionada devolve false; se nada mudar, não despacha.
 */
export function aplicarFerramenta(transformar: (texto: string) => string): Comando {
  return ({ state, dispatch }) => {
    if (state.selection.ranges.every((f) => f.empty)) return false;
    let mudou = false;
    const transacao = state.changeByRange((faixa) => {
      if (faixa.empty) return { range: faixa };
      const original = state.sliceDoc(faixa.from, faixa.to);
      const novo = transformar(original);
      if (novo === original) return { range: faixa };
      mudou = true;
      return {
        changes: { from: faixa.from, to: faixa.to, insert: novo },
        range: EditorSelection.range(faixa.from, faixa.from + novo.length),
      };
    });
    if (!mudou) return true;
    dispatch(state.update(transacao, { scrollIntoView: true, userEvent: "input" }));
    return true;
  };
}

export interface FerramentaTexto {
  id: string;
  rotulo: string;
  grupo: "Texto" | "Linhas" | "Processamento" | "Avançado";
  parametros?: { nome: string; rotulo: string; padrao: string }[];
  executar: (texto: string, valores: Record<string, string>) => string;
}

/** Lê um número de um valor de texto, com valor de reserva. */
function numeroOu(valor: string | undefined, reserva: number): number {
  if (valor === undefined || valor.trim() === "") return reserva;
  const n = Number(valor);
  return Number.isFinite(n) ? n : reserva;
}

export const catalogoTextTools: FerramentaTexto[] = [
  {
    id: "textoPuro",
    rotulo: "Obter texto puro",
    grupo: "Texto",
    executar: (t) => textoPuro(t),
  },
  {
    id: "larguraInteira",
    rotulo: "Converter para largura inteira",
    grupo: "Texto",
    executar: (t) => converterLargura(t, "inteira"),
  },
  {
    id: "larguraMeia",
    rotulo: "Converter para meia largura",
    grupo: "Texto",
    executar: (t) => converterLargura(t, "meia"),
  },
  {
    id: "inserirLinhasEmBranco",
    rotulo: "Inserir linhas em branco",
    grupo: "Linhas",
    executar: (t) => inserirLinhasEmBranco(t),
  },
  {
    id: "removerLinhasEmBranco",
    rotulo: "Remover linhas em branco",
    grupo: "Linhas",
    executar: (t) => removerLinhasEmBranco(t),
  },
  {
    id: "dividirLinhas",
    rotulo: "Dividir linhas",
    grupo: "Linhas",
    parametros: [{ nome: "separador", rotulo: "Separador", padrao: "," }],
    executar: (t, v) => dividirLinhas(t, v.separador ?? ","),
  },
  {
    id: "mesclarLinhas",
    rotulo: "Mesclar linhas",
    grupo: "Linhas",
    parametros: [{ nome: "separador", rotulo: "Separador", padrao: " " }],
    executar: (t, v) => mesclarLinhas(t, v.separador ?? " "),
  },
  {
    id: "removerLinhasDuplicadas",
    rotulo: "Remover linhas duplicadas",
    grupo: "Linhas",
    executar: (t) => removerLinhasDuplicadas(t),
  },
  {
    id: "prefixoSufixo",
    rotulo: "Adicionar prefixo e sufixo",
    grupo: "Processamento",
    parametros: [
      { nome: "prefixo", rotulo: "Prefixo", padrao: "" },
      { nome: "sufixo", rotulo: "Sufixo", padrao: "" },
    ],
    executar: (t, v) => adicionarPrefixoSufixo(t, v.prefixo ?? "", v.sufixo ?? ""),
  },
  {
    id: "numerarLinhas",
    rotulo: "Numerar linhas (personalizado)",
    grupo: "Processamento",
    parametros: [
      { nome: "inicio", rotulo: "Número inicial", padrao: "1" },
      { nome: "passo", rotulo: "Passo", padrao: "1" },
      { nome: "formato", rotulo: "Formato ({n} é o número)", padrao: "{n}. " },
    ],
    executar: (t, v) =>
      numerarLinhas(t, {
        inicio: numeroOu(v.inicio, 1),
        passo: numeroOu(v.passo, 1),
        formato: v.formato ?? "{n}. ",
      }),
  },
  {
    id: "removerEspacosNoFim",
    rotulo: "Remover espaços no fim das linhas",
    grupo: "Processamento",
    executar: (t) => removerEspacosNoFimDasLinhas(t),
  },
  {
    id: "reduzirEspacos",
    rotulo: "Reduzir espaços extras",
    grupo: "Processamento",
    executar: (t) => reduzirEspacosExtras(t),
  },
  {
    id: "removerTodosEspacos",
    rotulo: "Remover todos os espaços",
    grupo: "Processamento",
    executar: (t) => removerTodosOsEspacos(t),
  },
  {
    id: "listaParaTabela",
    rotulo: "Converter lista em tabela",
    grupo: "Avançado",
    executar: (t) => listaParaTabela(t),
  },
  {
    id: "tabelaParaLista",
    rotulo: "Converter tabela em lista",
    grupo: "Avançado",
    executar: (t) => tabelaParaLista(t),
  },
  {
    id: "extrairEntre",
    rotulo: "Extrair entre textos",
    grupo: "Avançado",
    parametros: [
      { nome: "inicio", rotulo: "Texto inicial", padrao: "" },
      { nome: "fim", rotulo: "Texto final", padrao: "" },
    ],
    executar: (t, v) => extrairEntre(t, v.inicio ?? "", v.fim ?? ""),
  },
];
