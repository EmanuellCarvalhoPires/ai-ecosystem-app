/*
 * Comandos de formatação avançados do editor de notas (equivalentes aos do plugin
 * editing-toolbar): sublinhado, sobrescrito, subscrito, matemática, bloco de código,
 * embed, link completo, callout, cores da fonte e do fundo, alinhamento e limpeza de
 * formatação. São funções puras sobre o EditorState (sem DOM): cada comando só
 * insere ou remove marcas no trecho selecionado, nunca reescreve o resto da nota.
 */
import {
  EditorSelection,
  type ChangeSpec,
  type EditorState,
  type Line,
  type Text,
  type Transaction,
  type TransactionSpec,
} from "@codemirror/state";
import { alternarEnvolver } from "./formatacao";
import {
  analisarAbertura,
  nomeDoFechamento,
  validarCor,
  type AberturaHtml,
  type TagHtml,
} from "./htmlSeguro";

/** Comando de edição no formato de um StateCommand do CodeMirror (igual ao de formatacao.ts). */
export type Comando = (alvo: {
  state: EditorState;
  dispatch: (tr: Transaction) => void;
}) => boolean;

/** Despacha uma transação de edição com as opções padrão dos comandos de formatação. */
function despachar(
  state: EditorState,
  dispatch: (tr: Transaction) => void,
  especificacao: TransactionSpec,
): void {
  dispatch(state.update(especificacao, { scrollIntoView: true, userEvent: "input" }));
}

/** Tamanho máximo, em caracteres, de uma tag de abertura (mesmo limite de htmlSeguro). */
const LIMITE_ABERTURA = 120;

/** Tamanho máximo de procura por uma tag de fechamento logo depois do trecho. */
const LIMITE_FECHAMENTO = 40;

// ---------------------------------------------------------------------------
// Detecção de pares de tags (por fora e por dentro do trecho)
// ---------------------------------------------------------------------------

/** Resultado da análise de um texto que começa com uma abertura e termina com o fechamento dela. */
interface ParCompleto {
  abertura: AberturaHtml;
  tamanhoFechamento: number;
}

/**
 * Diz se o texto inteiro é `<tag ...>` ... `</tag>` com a abertura e o fechamento
 * formando UM par (o primeiro fechamento da mesma tag que zera a profundidade é o
 * último trecho do texto). `tag` null aceita qualquer tag da lista fechada.
 */
function parCompleto(texto: string, tag: TagHtml | null): ParCompleto | null {
  if (!texto.startsWith("<")) return null;
  const fimAbertura = texto.indexOf(">");
  if (fimAbertura < 0) return null;
  const abertura = analisarAbertura(texto.slice(0, fimAbertura + 1));
  if (!abertura || (tag !== null && abertura.tag !== tag)) return null;
  const fechamento = /<\/[a-z]+[ \t]*>$/i.exec(texto);
  if (!fechamento || fechamento.index < fimAbertura + 1) return null;
  if (nomeDoFechamento(fechamento[0]) !== abertura.tag) return null;

  // O par só vale se a profundidade da mesma tag zera exatamente no último fechamento.
  const regex = /<(\/?)([a-z]+)[^<>]*>/gi;
  let profundidade = 0;
  let achado: RegExpExecArray | null;
  while ((achado = regex.exec(texto)) !== null) {
    if (achado[2].toLowerCase() !== abertura.tag) continue;
    profundidade += achado[1] === "/" ? -1 : 1;
    if (profundidade === 0 && achado.index + achado[0].length < texto.length) return null;
    if (profundidade < 0) return null;
  }
  return profundidade === 0 ? { abertura, tamanhoFechamento: fechamento[0].length } : null;
}

/** Par de tags que cerca o trecho por fora: posições absolutas da abertura e do fechamento. */
interface ParPorFora {
  aberturaDe: number;
  aberturaAte: number;
  fechamentoDe: number;
  fechamentoAte: number;
  abertura: AberturaHtml;
}

/** Procura, logo antes e logo depois de [de, ate], a abertura e o fechamento da tag. */
function parPorFora(texto: string, de: number, ate: number, tag: TagHtml): ParPorFora | null {
  if (de <= 0 || texto[de - 1] !== ">") return null;
  const inicio = texto.lastIndexOf("<", de - 1);
  if (inicio < 0 || de - inicio > LIMITE_ABERTURA) return null;
  const abertura = analisarAbertura(texto.slice(inicio, de));
  if (!abertura || abertura.tag !== tag) return null;
  const fechamento = /^<\/[a-z]+[ \t]*>/i.exec(texto.slice(ate, ate + LIMITE_FECHAMENTO));
  if (!fechamento || nomeDoFechamento(fechamento[0]) !== tag) return null;
  return {
    aberturaDe: inicio,
    aberturaAte: de,
    fechamentoDe: ate,
    fechamentoAte: ate + fechamento[0].length,
    abertura,
  };
}

/**
 * Devolve a abertura da tag que cerca o trecho [de, ate] (por fora ou por dentro),
 * ou null. Usada pelo pincel para descobrir a cor e as marcações do trecho.
 */
export function tagQueCerca(
  texto: string,
  de: number,
  ate: number,
  tag: TagHtml,
): AberturaHtml | null {
  const fora = parPorFora(texto, de, ate, tag);
  if (fora) return fora.abertura;
  const dentro = parCompleto(texto.slice(de, ate), tag);
  return dentro ? dentro.abertura : null;
}

// ---------------------------------------------------------------------------
// Sublinhado, sobrescrito e subscrito (<u>, <sup>, <sub>)
// ---------------------------------------------------------------------------

/**
 * Liga ou desliga `<tag>...</tag>` em cada faixa, com o mesmo comportamento de
 * `alternarEnvolver`: cercado por fora remove; seleção que já começa e termina com
 * as tags remove; senão envolve. Faixa vazia insere o par com o cursor no meio e,
 * dentro de um par vazio, remove o par.
 */
export function alternarTagHtml(tag: "u" | "sup" | "sub"): Comando {
  const abre = `<${tag}>`;
  const fecha = `</${tag}>`;
  return ({ state, dispatch }) => {
    const texto = state.doc.toString();
    const porFora = (de: number, ate: number): boolean =>
      de - abre.length >= 0 &&
      texto.slice(de - abre.length, de) === abre &&
      texto.slice(ate, ate + fecha.length) === fecha;
    const transacao = state.changeByRange((faixa) => {
      const de = faixa.from;
      const ate = faixa.to;
      if (porFora(de, ate)) {
        return {
          changes: [
            { from: de - abre.length, to: de },
            { from: ate, to: ate + fecha.length },
          ],
          range: faixa.empty
            ? EditorSelection.cursor(de - abre.length)
            : EditorSelection.range(de - abre.length, ate - abre.length),
        };
      }
      if (faixa.empty) {
        return {
          changes: { from: de, insert: abre + fecha },
          range: EditorSelection.cursor(de + abre.length),
        };
      }
      const trecho = texto.slice(de, ate);
      if (
        trecho.length >= abre.length + fecha.length &&
        trecho.startsWith(abre) &&
        trecho.endsWith(fecha)
      ) {
        return {
          changes: [
            { from: de, to: de + abre.length },
            { from: ate - fecha.length, to: ate },
          ],
          range: EditorSelection.range(de, ate - abre.length - fecha.length),
        };
      }
      return {
        changes: [
          { from: de, insert: abre },
          { from: ate, insert: fecha },
        ],
        range: EditorSelection.range(de + abre.length, ate + abre.length),
      };
    });
    despachar(state, dispatch, transacao);
    return true;
  };
}

/** Sublinhado: `<u>x</u>`. */
export const alternarSublinhado: Comando = alternarTagHtml("u");

/** Sobrescrito: `<sup>x</sup>`. */
export const alternarSobrescrito: Comando = alternarTagHtml("sup");

/** Subscrito: `<sub>x</sub>`. */
export const alternarSubscrito: Comando = alternarTagHtml("sub");

// ---------------------------------------------------------------------------
// Blocos em linhas próprias (matemática, código, callout)
// ---------------------------------------------------------------------------

/** Onde e o que escrever para colocar um bloco em linhas próprias. */
interface Colocacao {
  de: number;
  ate: number;
  insert: string;
  /** Posição (no documento original, no ponto de partida da mudança) em que o bloco começa. */
  inicioBloco: number;
  /** Posição em que o bloco termina (sem os "\n" de separação). */
  fimBloco: number;
  /** Texto que estava selecionado (sem o "\n" final, se a seleção terminava em início de linha). */
  textoSelecionado: string;
}

/**
 * Calcula a substituição de [de, ate] por um bloco que ocupa linhas próprias.
 *
 * Linha em branco ANTES se a linha de cima tem texto (ou se há texto antes da seleção
 * na mesma linha); linha em branco DEPOIS se a linha de baixo tem texto (só quando
 * `brancoDepois`; texto depois da seleção na mesma linha sempre desce para outra linha).
 * Espaços em volta que só enchem a linha da seleção são absorvidos.
 */
function colocarEmLinhasProprias(
  doc: Text,
  de: number,
  ate: number,
  montar: (texto: string) => string,
  brancoDepois: boolean,
): Colocacao {
  // Seleção de linhas inteiras costuma terminar no início da linha seguinte.
  if (ate > de && doc.sliceString(ate - 1, ate) === "\n") ate -= 1;
  const textoSelecionado = doc.sliceString(de, ate);
  const bloco = montar(textoSelecionado);

  const linhaInicial = doc.lineAt(de);
  const linhaFinal = doc.lineAt(ate);
  const antes = doc.sliceString(linhaInicial.from, de);
  const depois = doc.sliceString(ate, linhaFinal.to);

  let inicio = de;
  let prefixo = "";
  if (antes.trim() !== "") {
    prefixo = "\n\n";
  } else {
    inicio = linhaInicial.from;
    if (linhaInicial.number > 1 && doc.line(linhaInicial.number - 1).text.trim() !== "") {
      prefixo = "\n";
    }
  }

  let fim = ate;
  let sufixo = "";
  if (depois.trim() !== "") {
    sufixo = brancoDepois ? "\n\n" : "\n";
  } else {
    fim = linhaFinal.to;
    if (
      brancoDepois &&
      linhaFinal.number < doc.lines &&
      doc.line(linhaFinal.number + 1).text.trim() !== ""
    ) {
      sufixo = "\n";
    }
  }

  return {
    de: inicio,
    ate: fim,
    insert: prefixo + bloco + sufixo,
    inicioBloco: inicio + prefixo.length,
    fimBloco: inicio + prefixo.length + bloco.length,
    textoSelecionado,
  };
}

/**
 * Se o texto é um bloco cercado (primeira e última linhas são as cercas), devolve o
 * miolo; senão null.
 */
function miolo(
  texto: string,
  ehAbertura: (linha: string) => boolean,
  ehFechamento: (linha: string) => boolean,
): string | null {
  const linhas = texto.split("\n");
  if (linhas.length < 2) return null;
  if (!ehAbertura(linhas[0].trim()) || !ehFechamento(linhas[linhas.length - 1].trim())) {
    return null;
  }
  return linhas.slice(1, -1).join("\n");
}

/**
 * Comando genérico de bloco cercado: com seleção que já é um bloco, remove a cerca;
 * com seleção, cerca o texto; sem seleção, insere a cerca com o cursor na linha do meio.
 */
function blocoCercado(
  abertura: string,
  fechamento: string,
  ehAbertura: (linha: string) => boolean,
  ehFechamento: (linha: string) => boolean,
  brancoDepois: boolean,
): Comando {
  return ({ state, dispatch }) => {
    const doc = state.doc;
    const transacao = state.changeByRange((faixa) => {
      if (!faixa.empty) {
        const bruto = doc.sliceString(faixa.from, faixa.to);
        const util = bruto.replace(/[ \t\r\n]+$/, "");
        const interno = miolo(util, ehAbertura, ehFechamento);
        if (interno !== null) {
          return {
            changes: { from: faixa.from, to: faixa.from + util.length, insert: interno },
            range: EditorSelection.range(faixa.from, faixa.from + interno.length),
          };
        }
      }
      const colocacao = colocarEmLinhasProprias(
        doc,
        faixa.from,
        faixa.to,
        (texto) => `${abertura}\n${texto}\n${fechamento}`,
        brancoDepois,
      );
      return {
        changes: { from: colocacao.de, to: colocacao.ate, insert: colocacao.insert },
        range: faixa.empty
          ? EditorSelection.cursor(colocacao.inicioBloco + abertura.length + 1)
          : EditorSelection.range(colocacao.inicioBloco, colocacao.fimBloco),
      };
    });
    despachar(state, dispatch, transacao);
    return true;
  };
}

/** Matemática inline: `$x$`. */
export const alternarMatematicaInline: Comando = alternarEnvolver("$");

/**
 * Bloco de matemática `$$...$$` em linhas próprias. Repetir sobre um bloco `$$...$$`
 * selecionado o remove.
 */
export const inserirBlocoMatematico: Comando = blocoCercado(
  "$$",
  "$$",
  (linha) => linha === "$$",
  (linha) => linha === "$$",
  false,
);

/**
 * Bloco de código cercado por três crases, com a linguagem opcional na abertura.
 * Se a seleção é exatamente um bloco cercado, remove a cerca.
 */
export function inserirBlocoDeCodigo(linguagem = ""): Comando {
  return blocoCercado(
    "```" + linguagem,
    "```",
    (linha) => /^```[^`]*$/.test(linha),
    (linha) => linha === "```",
    true,
  );
}

/** Embed: `![[]]` com o cursor no meio, ou `![[texto]]` com a seleção. */
export const inserirEmbed: Comando = ({ state, dispatch }) => {
  const transacao = state.changeByRange((faixa) => {
    if (faixa.empty) {
      return {
        changes: { from: faixa.from, insert: "![[]]" },
        range: EditorSelection.cursor(faixa.from + 3),
      };
    }
    const texto = state.sliceDoc(faixa.from, faixa.to);
    return {
      changes: { from: faixa.from, to: faixa.to, insert: `![[${texto}]]` },
      range: EditorSelection.range(faixa.from + 3, faixa.from + 3 + texto.length),
    };
  });
  despachar(state, dispatch, transacao);
  return true;
};

/**
 * Escreve `[texto](url)` ou `[texto](url "titulo")` no lugar da seleção, com o cursor
 * depois do link. Título vazio fica sem aspas; aspas duplas dentro do título viram
 * `\"`. A URL fica como veio (sem validar o esquema).
 */
export function inserirLinkCompleto(dados: {
  texto: string;
  url: string;
  titulo: string;
}): Comando {
  const titulo = dados.titulo === "" ? "" : ` "${dados.titulo.replace(/"/g, '\\"')}"`;
  const link = `[${dados.texto}](${dados.url}${titulo})`;
  return ({ state, dispatch }) => {
    const transacao = state.changeByRange((faixa) => ({
      changes: { from: faixa.from, to: faixa.to, insert: link },
      range: EditorSelection.cursor(faixa.from + link.length),
    }));
    despachar(state, dispatch, transacao);
    return true;
  };
}

// ---------------------------------------------------------------------------
// Callout
// ---------------------------------------------------------------------------

/** Tipos de callout aceitos (os do plugin editing-toolbar). */
export const TIPOS_CALLOUT: readonly string[] = [
  "note",
  "abstract",
  "summary",
  "tldr",
  "info",
  "todo",
  "important",
  "tip",
  "hint",
  "success",
  "check",
  "done",
  "question",
  "help",
  "faq",
  "warning",
  "caution",
  "attention",
  "failure",
  "fail",
  "missing",
  "danger",
  "error",
  "bug",
  "example",
  "quote",
  "cite",
];

/** Dados do modal de callout. */
export interface DadosCallout {
  tipo: string;
  colapso: "nenhum" | "aberto" | "fechado";
  titulo: string;
  conteudo: string;
}

/**
 * Monta o texto de um callout: `> [!tipo]` + (`+` aberto, `-` fechado) + ` título` e
 * cada linha do conteúdo como `> linha` (linha vazia vira `>`). Tipo desconhecido
 * vira `note`.
 */
export function montarCallout(dados: DadosCallout): string {
  const candidato = dados.tipo.trim().toLowerCase();
  const tipo = TIPOS_CALLOUT.includes(candidato) ? candidato : "note";
  const sinal = dados.colapso === "aberto" ? "+" : dados.colapso === "fechado" ? "-" : "";
  const titulo = dados.titulo.replace(/\s*[\r\n]+\s*/g, " ").trim();
  const linhas = [`> [!${tipo}]${sinal}${titulo === "" ? "" : ` ${titulo}`}`];
  if (dados.conteudo !== "") {
    for (const linha of dados.conteudo.split(/\r?\n/)) {
      linhas.push(linha === "" ? ">" : `> ${linha}`);
    }
  }
  return linhas.join("\n");
}

/**
 * Substitui a seleção por um callout em linhas próprias (linha em branco antes e
 * depois se a vizinha tem texto). Conteúdo vazio com seleção usa a seleção como
 * conteúdo. O cursor termina depois do callout.
 */
export function inserirCallout(dados: DadosCallout): Comando {
  return ({ state, dispatch }) => {
    const transacao = state.changeByRange((faixa) => {
      const colocacao = colocarEmLinhasProprias(
        state.doc,
        faixa.from,
        faixa.to,
        (texto) =>
          montarCallout({
            ...dados,
            conteudo: dados.conteudo.trim() === "" ? texto : dados.conteudo,
          }),
        true,
      );
      return {
        changes: { from: colocacao.de, to: colocacao.ate, insert: colocacao.insert },
        range: EditorSelection.cursor(colocacao.fimBloco),
      };
    });
    despachar(state, dispatch, transacao);
    return true;
  };
}

// ---------------------------------------------------------------------------
// Cores da fonte e do fundo
// ---------------------------------------------------------------------------

/** Converte um componente de rgb() (número ou porcentagem) em dois dígitos hex. */
function componenteParaHex(componente: string): string | null {
  const achado = /^(\d+(?:\.\d+)?|\.\d+)(%?)$/.exec(componente);
  if (!achado) return null;
  const valor = Number(achado[1]) * (achado[2] === "%" ? 2.55 : 1);
  const limitado = Math.min(255, Math.max(0, Math.round(valor)));
  return limitado.toString(16).padStart(2, "0");
}

/**
 * Converte `rgb(r, g, b)` (3 componentes, com vírgulas ou espaços) em `#rrggbb`.
 * Devolve null para qualquer outra coisa (inclusive `rgba(...)` e rgb com alfa).
 */
export function rgbParaHex(cor: string): string | null {
  const texto = cor.trim();
  const achado =
    /^rgb\(\s*([^,\s()/]+)\s*,\s*([^,\s()/]+)\s*,\s*([^,\s()/]+)\s*\)$/i.exec(texto) ??
    /^rgb\(\s*([^,\s()/]+)\s+([^,\s()/]+)\s+([^,\s()/]+)\s*\)$/i.exec(texto);
  if (!achado) return null;
  const partes = [achado[1], achado[2], achado[3]].map(componenteParaHex);
  if (partes.some((p) => p === null)) return null;
  return `#${partes.join("")}`;
}

/** Trecho de uma linha, sem espaços nas pontas, em posições absolutas. */
interface Segmento {
  de: number;
  ate: number;
}

/**
 * Divide as faixas NÃO vazias da seleção em trechos por linha, sem espaços nas pontas.
 * Linhas vazias (ou só com espaços) ficam de fora; o primeiro e o último trecho
 * respeitam o início e o fim da seleção.
 */
function segmentosPorLinha(state: EditorState): Segmento[] {
  const texto = state.doc;
  const segmentos: Segmento[] = [];
  for (const faixa of state.selection.ranges) {
    if (faixa.empty) continue;
    const primeira = texto.lineAt(faixa.from).number;
    const ultima = texto.lineAt(faixa.to).number;
    for (let n = primeira; n <= ultima; n++) {
      const linha = texto.line(n);
      let de = Math.max(faixa.from, linha.from);
      let ate = Math.min(faixa.to, linha.to);
      const conteudo = texto.sliceString(de, ate);
      de += conteudo.length - conteudo.trimStart().length;
      ate -= conteudo.length - conteudo.trimEnd().length;
      if (de < ate) segmentos.push({ de, ate });
    }
  }
  return segmentos;
}

/** Tipo de cor: fonte usa `<font>`, fundo usa `<mark>`. */
type TipoCor = "fonte" | "fundo";

const TAG_DA_COR: Record<TipoCor, "font" | "mark"> = { fonte: "font", fundo: "mark" };

/** Aplica ou troca a cor de cada trecho da seleção, linha por linha. */
function aplicarCor(tipo: TipoCor, cor: string): Comando {
  return ({ state, dispatch }) => {
    const valida = validarCor(cor);
    if (valida === null) return false;
    const tag = TAG_DA_COR[tipo];
    const abertura =
      tipo === "fonte"
        ? `<font color="${rgbParaHex(valida) ?? valida}">`
        : `<mark style="background:${valida}">`;
    const fechamento = `</${tag}>`;

    const segmentos = segmentosPorLinha(state);
    if (segmentos.length === 0) return false;
    const texto = state.doc.toString();
    const mudancas: ChangeSpec[] = [];
    for (const { de, ate } of segmentos) {
      const fora = parPorFora(texto, de, ate, tag);
      if (fora) {
        mudancas.push({ from: fora.aberturaDe, to: fora.aberturaAte, insert: abertura });
        continue;
      }
      const dentro = parCompleto(texto.slice(de, ate), tag);
      if (dentro) {
        mudancas.push({ from: de, to: de + dentro.abertura.tamanhoTexto, insert: abertura });
        continue;
      }
      mudancas.push({ from: de, insert: abertura }, { from: ate, insert: fechamento });
    }
    despachar(state, dispatch, { changes: mudancas });
    return true;
  };
}

/**
 * Cor da fonte: `<font color="#rrggbb">x</font>` linha por linha. `rgb(r, g, b)` vira
 * `#rrggbb`; cor inválida devolve false sem alterar nada; sem seleção não faz nada.
 */
export function aplicarCorFonte(cor: string): Comando {
  return aplicarCor("fonte", cor);
}

/**
 * Cor de fundo: `<mark style="background:COR">x</mark>` linha por linha. Cor inválida
 * devolve false sem alterar nada; sem seleção não faz nada.
 */
export function aplicarCorFundo(cor: string): Comando {
  return aplicarCor("fundo", cor);
}

/** Remove as tags `font` ou `mark` que cercam a seleção (por fora ou por dentro). */
export function removerCor(tipo: TipoCor): Comando {
  const tag = TAG_DA_COR[tipo];
  return ({ state, dispatch }) => {
    const segmentos = segmentosPorLinha(state);
    if (segmentos.length === 0) return false;
    const texto = state.doc.toString();
    const mudancas: ChangeSpec[] = [];
    for (const { de, ate } of segmentos) {
      const fora = parPorFora(texto, de, ate, tag);
      if (fora) {
        mudancas.push(
          { from: fora.aberturaDe, to: fora.aberturaAte },
          { from: fora.fechamentoDe, to: fora.fechamentoAte },
        );
      }
      const dentro = parCompleto(texto.slice(de, ate), tag);
      if (dentro) {
        mudancas.push(
          { from: de, to: de + dentro.abertura.tamanhoTexto },
          { from: ate - dentro.tamanhoFechamento, to: ate },
        );
      }
    }
    if (mudancas.length === 0) return false;
    despachar(state, dispatch, { changes: mudancas });
    return true;
  };
}

// ---------------------------------------------------------------------------
// Alinhamento
// ---------------------------------------------------------------------------

/** Alinhamentos que a barra oferece. */
export type Alinhamento = "left" | "center" | "right" | "justify";

/** Linhas tocadas pela seleção, sem repetição e sem a linha em que a seleção só encosta. */
function linhasTocadas(state: EditorState): Line[] {
  const vistas = new Set<number>();
  const linhas: Line[] = [];
  for (const faixa of state.selection.ranges) {
    const primeira = state.doc.lineAt(faixa.from);
    let ultima = state.doc.lineAt(faixa.to);
    if (!faixa.empty && ultima.number > primeira.number && faixa.to === ultima.from) {
      ultima = state.doc.line(ultima.number - 1);
    }
    for (let n = primeira.number; n <= ultima.number; n++) {
      if (!vistas.has(n)) {
        vistas.add(n);
        linhas.push(state.doc.line(n));
      }
    }
  }
  return linhas;
}

/** Linhas de cabeçalho, lista ou citação: o HTML em volta quebraria a marcação do bloco. */
const REGEX_LINHA_DE_BLOCO = /^\s*(?:#{1,6}(?:\s|$)|>|[-*+]\s|\d+[.)]\s)/;

/** Abertura e fechamento de um alinhamento. */
function tagsDoAlinhamento(valor: Alinhamento): { abertura: string; fechamento: string } {
  return valor === "center"
    ? { abertura: "<center>", fechamento: "</center>" }
    : { abertura: `<p align="${valor}">`, fechamento: "</p>" };
}

/** Alinhamento que cerca a linha inteira (ignorando espaços nas pontas), em posições relativas à linha. */
interface AlinhamentoDaLinha {
  valor: Alinhamento;
  inicio: number;
  tamanhoAbertura: number;
  fim: number;
  tamanhoFechamento: number;
}

/** Lê o alinhamento que cerca a linha inteira, ou null. */
function alinhamentoDaLinha(texto: string): AlinhamentoDaLinha | null {
  const inicio = texto.length - texto.trimStart().length;
  const fim = texto.trimEnd().length;
  const par = parCompleto(texto.slice(inicio, fim), null);
  if (!par || par.abertura.alinhamento === null) return null;
  return {
    valor: par.abertura.alinhamento,
    inicio,
    tamanhoAbertura: par.abertura.tamanhoTexto,
    fim,
    tamanhoFechamento: par.tamanhoFechamento,
  };
}

/**
 * Alinha as linhas tocadas pela seleção: cada linha não vazia vira `<center>linha</center>`
 * (center) ou `<p align="...">linha</p>`. Um novo alinhamento SUBSTITUI o antigo e
 * repetir o mesmo em todas as linhas remove (toggle). Cabeçalhos, listas e citações
 * são ignorados; se não sobrar nenhuma linha para alinhar, devolve false.
 */
export function alinhar(valor: Alinhamento): Comando {
  const { abertura, fechamento } = tagsDoAlinhamento(valor);
  return ({ state, dispatch }) => {
    const alvo = linhasTocadas(state).filter(
      (l) => l.text.trim() !== "" && !REGEX_LINHA_DE_BLOCO.test(l.text),
    );
    if (alvo.length === 0) return false;
    const lidas = alvo.map((linha) => ({ linha, atual: alinhamentoDaLinha(linha.text) }));
    const remover = lidas.every((l) => l.atual !== null && l.atual.valor === valor);

    const mudancas: ChangeSpec[] = [];
    for (const { linha, atual } of lidas) {
      if (atual) {
        const aberturaDe = linha.from + atual.inicio;
        const fechamentoDe = linha.from + atual.fim - atual.tamanhoFechamento;
        if (remover) {
          mudancas.push(
            { from: aberturaDe, to: aberturaDe + atual.tamanhoAbertura },
            { from: fechamentoDe, to: linha.from + atual.fim },
          );
        } else if (atual.valor !== valor) {
          mudancas.push(
            { from: aberturaDe, to: aberturaDe + atual.tamanhoAbertura, insert: abertura },
            { from: fechamentoDe, to: linha.from + atual.fim, insert: fechamento },
          );
        }
        continue;
      }
      const inicio = linha.text.length - linha.text.trimStart().length;
      const fim = linha.text.trimEnd().length;
      mudancas.push(
        { from: linha.from + inicio, insert: abertura },
        { from: linha.from + fim, insert: fechamento },
      );
    }
    if (mudancas.length === 0) return true;
    despachar(state, dispatch, { changes: mudancas });
    return true;
  };
}

// ---------------------------------------------------------------------------
// Limpar formatação
// ---------------------------------------------------------------------------

/** Tags da lista fechada que a limpeza remove (abertura e fechamento); outras tags ficam. */
const REGEX_TAGS_LIMPEZA = /<\/?(?:u|sup|sub|center|p|font|mark)(?:\s[^<>]*)?>/gi;

/** Primeira linha de um callout: `> [!tipo]`, com sinal e título opcionais. */
const REGEX_CALLOUT = /^>\s*\[![\w-]+\][+-]?/;

/** Limpa a formatação inline de UMA linha (a ordem das regras importa). */
function limparLinha(linha: string): string {
  let l = linha;
  l = l.replace(/^>[ ]?/, "");
  l = l.replace(/^#{1,6}\s/, "");
  l = l.replace(/^\s*[-*+] \[[ xX]\] /, "");
  l = l.replace(/^\s*[-*+] /, "");
  l = l.replace(/^\s*\d+[.)] /, "");
  l = l.replace(REGEX_TAGS_LIMPEZA, "");
  // Embeds (![[x]]) e imagens (![t](u)) não são formatação de texto: ficam.
  l = l.replace(/(?<!!)\[\[([^\]|]*)\|([^\]]*)\]\]/g, "$2");
  l = l.replace(/(?<!!)\[\[([^\]]*)\]\]/g, "$1");
  l = l.replace(/(?<!!)\[([^\]]*)\]\(([^)]*)\)/g, "$1");
  l = l.replace(/(?<!`)(`+)(?!`)([^`\n]+?)(?<!`)\1(?!`)/g, "$2");
  l = l.replace(/(?<![\w_])_(?=\S)(.+?)(?<=\S)_(?![\w_])/g, "$1");
  l = l.replace(/==(?=\S)(.+?)(?<=\S)==/g, "$1");
  l = l.replace(/\*\*\*(?=\S)(.+?)(?<=\S)\*\*\*/g, "$1");
  l = l.replace(/\*\*(?=\S)(.+?)(?<=\S)\*\*/g, "$1");
  l = l.replace(/(?<!\*)\*(?=[^\s*])(.+?)(?<=[^\s*])\*(?!\*)/g, "$1");
  l = l.replace(/~~(?=\S)(.+?)(?<=\S)~~/g, "$1");
  return l;
}

/**
 * Remove a formatação de um texto (função pura). Callout: tira a primeira linha e o
 * `> ` das demais. Senão, linha a linha: títulos, citações, tarefas, marcadores de
 * lista, linhas `---`/`***` (removidas), tags da lista fechada (u, sup, sub, center,
 * p, font, mark), wikilinks, links, crases, `_x_`, `==x==`, negrito, itálico e
 * tachado. Matemática (`$x$`) e qualquer outra tag HTML ficam.
 */
export function limparFormatacaoTexto(texto: string): string {
  const linhas = texto.split("\n");
  if (REGEX_CALLOUT.test(linhas[0])) {
    return linhas
      .slice(1)
      .map((l) => l.replace(/^>[ ]?/, ""))
      .join("\n");
  }
  return linhas
    .filter((l) => !/^\s*(?:---|\*\*\*)\s*$/.test(l))
    .map(limparLinha)
    .join("\n");
}

/**
 * Limpa a formatação do texto selecionado. Só age com seleção não vazia (sem seleção
 * devolve false); só escreve se o resultado difere do trecho.
 */
export const limparFormatacao: Comando = ({ state, dispatch }) => {
  if (state.selection.ranges.every((f) => f.empty)) return false;
  const transacao = state.changeByRange((faixa) => {
    if (faixa.empty) return { range: faixa };
    const original = state.sliceDoc(faixa.from, faixa.to);
    const limpo = limparFormatacaoTexto(original);
    if (limpo === original) return { range: faixa };
    return {
      changes: { from: faixa.from, to: faixa.to, insert: limpo },
      range: EditorSelection.range(faixa.from, faixa.from + limpo.length),
    };
  });
  if (transacao.changes.empty) return true;
  despachar(state, dispatch, transacao);
  return true;
};
