/*
 * Pincel de formatação (puro, sem DOM): lê a formatação do trecho selecionado e a
 * reaplica sobre outra seleção. Só LIGA marcações; nunca remove nenhuma.
 */
import { ChangeSet, type EditorState, type Transaction } from "@codemirror/state";
import { alternarEnvolver, alternarTitulo } from "./formatacao";
import {
  alinhar,
  alternarSobrescrito,
  alternarSubscrito,
  alternarSublinhado,
  aplicarCorFonte,
  aplicarCorFundo,
  inserirCallout,
  tagQueCerca,
  type Alinhamento,
  type Comando,
} from "./formatacaoAvancada";
import { analisarAbertura, nomeDoFechamento } from "./htmlSeguro";

/** Formatação lida de um trecho. */
export interface FormatoCopiado {
  negrito: boolean;
  italico: boolean;
  tachado: boolean;
  destaque: boolean;
  codigo: boolean;
  sublinhado: boolean;
  sobrescrito: boolean;
  subscrito: boolean;
  corFonte: string | null;
  corFundo: string | null;
  alinhamento: Alinhamento | null;
  titulo: 0 | 1 | 2 | 3 | 4 | 5 | 6;
  callout: string | null;
}

/** Formato sem nenhuma formatação. */
export const formatoVazio: FormatoCopiado = {
  negrito: false,
  italico: false,
  tachado: false,
  destaque: false,
  codigo: false,
  sublinhado: false,
  sobrescrito: false,
  subscrito: false,
  corFonte: null,
  corFundo: null,
  alinhamento: null,
  titulo: 0,
  callout: null,
};

/** Conta asteriscos seguidos a partir de `pos`, andando para a frente. */
function asteriscosAdiante(texto: string, pos: number): number {
  let n = 0;
  while (texto[pos + n] === "*") n++;
  return n;
}

/** Conta asteriscos seguidos logo antes de `pos`, andando para trás. */
function asteriscosAtras(texto: string, pos: number): number {
  let n = 0;
  while (pos - n - 1 >= 0 && texto[pos - n - 1] === "*") n++;
  return n;
}

/** Diz se o trecho [de, ate] está cercado pela marca, por fora ou por dentro (como `alternarEnvolver`). */
function temMarca(texto: string, de: number, ate: number, marca: string): boolean {
  const m = marca.length;
  const trecho = texto.slice(de, ate);
  if (marca === "*") {
    const fora = Math.min(asteriscosAtras(texto, de), asteriscosAdiante(texto, ate)) % 2 === 1;
    if (fora) return true;
    if (trecho.length < 2) return false;
    const inicio = asteriscosAdiante(trecho, 0);
    if (inicio >= trecho.length) return false;
    return Math.min(inicio, asteriscosAtras(trecho, trecho.length)) % 2 === 1;
  }
  if (de - m >= 0 && texto.slice(de - m, de) === marca && texto.slice(ate, ate + m) === marca) {
    return true;
  }
  return trecho.length >= 2 * m && trecho.startsWith(marca) && trecho.endsWith(marca);
}

/** Valor de uma cor a partir do estilo validado (`color:X` ou `background-color:X`). */
function corDoEstilo(estilo: string | null): string | null {
  if (estilo === null) return null;
  const separador = estilo.indexOf(":");
  return separador < 0 ? null : estilo.slice(separador + 1);
}

/** Formatação das marcações em linha de um trecho [de, ate]. */
function lerTrecho(texto: string, de: number, ate: number): FormatoCopiado {
  return {
    ...formatoVazio,
    negrito: temMarca(texto, de, ate, "**"),
    italico: temMarca(texto, de, ate, "*"),
    tachado: temMarca(texto, de, ate, "~~"),
    destaque: temMarca(texto, de, ate, "=="),
    codigo: temMarca(texto, de, ate, "`"),
    sublinhado: tagQueCerca(texto, de, ate, "u") !== null,
    sobrescrito: tagQueCerca(texto, de, ate, "sup") !== null,
    subscrito: tagQueCerca(texto, de, ate, "sub") !== null,
    corFonte: corDoEstilo(tagQueCerca(texto, de, ate, "font")?.estilo ?? null),
    corFundo: corDoEstilo(tagQueCerca(texto, de, ate, "mark")?.estilo ?? null),
  };
}

/** Junta dois formatos: o que um tem, o resultado tem. */
function unir(a: FormatoCopiado, b: FormatoCopiado): FormatoCopiado {
  return {
    ...a,
    negrito: a.negrito || b.negrito,
    italico: a.italico || b.italico,
    tachado: a.tachado || b.tachado,
    destaque: a.destaque || b.destaque,
    codigo: a.codigo || b.codigo,
    sublinhado: a.sublinhado || b.sublinhado,
    sobrescrito: a.sobrescrito || b.sobrescrito,
    subscrito: a.subscrito || b.subscrito,
    corFonte: a.corFonte ?? b.corFonte,
    corFundo: a.corFundo ?? b.corFundo,
  };
}

/** Lê o alinhamento de linha inteira (`<center>` ou `<p align>` cercando a linha), ou null. */
function alinhamentoDaLinha(texto: string): Alinhamento | null {
  const aparado = texto.trim();
  if (!aparado.startsWith("<")) return null;
  const fimAbertura = aparado.indexOf(">");
  if (fimAbertura < 0) return null;
  const abertura = analisarAbertura(aparado.slice(0, fimAbertura + 1));
  if (!abertura || abertura.alinhamento === null) return null;
  const fechamento = /<\/[a-z]+[ \t]*>$/i.exec(aparado);
  if (!fechamento || fechamento.index <= fimAbertura) return null;
  return nomeDoFechamento(fechamento[0]) === abertura.tag ? abertura.alinhamento : null;
}

/**
 * Lê a formatação da primeira faixa não vazia da seleção (por fora e por dentro do
 * trecho, como `alternarEnvolver` decide) e da linha dela (título, alinhamento,
 * callout). Sem formatação devolve um formato todo falso; null só se não há seleção
 * não vazia.
 */
export function lerFormato(state: EditorState): FormatoCopiado | null {
  const faixa = state.selection.ranges.find((f) => !f.empty);
  if (!faixa) return null;
  const texto = state.doc.toString();
  const linha = state.doc.lineAt(faixa.from);

  let formato = lerTrecho(texto, faixa.from, faixa.to);
  if (faixa.to > linha.to) {
    // Faixa de várias linhas: as cores e marcas costumam estar por linha; lê também a primeira.
    const primeiro = state.sliceDoc(faixa.from, linha.to);
    const folga = primeiro.length - primeiro.trimStart().length;
    const de = faixa.from + folga;
    const ate = linha.to - (primeiro.length - primeiro.trimEnd().length);
    if (de < ate) formato = unir(formato, lerTrecho(texto, de, ate));
  }

  const titulo = /^(#{1,6})\s/.exec(linha.text);
  const callout = /^>\s*\[!([\w-]+)\]/.exec(linha.text);
  return {
    ...formato,
    alinhamento: alinhamentoDaLinha(linha.text),
    titulo: titulo ? (titulo[1].length as FormatoCopiado["titulo"]) : 0,
    callout: callout ? callout[1].toLowerCase() : null,
  };
}

/**
 * Reaplica um formato sobre a seleção atual. Só LIGA o que está ligado no formato e
 * ainda não existe no trecho (nunca remove), na ordem: cor da fonte, cor do fundo,
 * sublinhado, sobrescrito, subscrito, código, destaque, tachado, itálico, negrito,
 * alinhamento e, por fim, título ou callout nas linhas. Tudo vira UMA transação
 * (um único desfazer). Seleção vazia devolve false.
 *
 * Cabeçalhos e callouts não recebem alinhamento (o HTML quebraria o bloco); por isso
 * o alinhamento é pulado quando o formato tem título ou callout, e o título é pulado
 * quando o formato tem callout.
 */
export function aplicarFormato(formato: FormatoCopiado): Comando {
  return ({ state, dispatch }) => {
    if (!state.selection.ranges.some((f) => !f.empty)) return false;

    let atual = state;
    let mudancas = ChangeSet.empty(state.doc.length);
    const executar = (comando: Comando): void => {
      comando({
        state: atual,
        dispatch: (tr: Transaction) => {
          mudancas = mudancas.compose(tr.changes);
          atual = tr.state;
        },
      });
    };
    // O que o trecho já tem é lido UMA vez, antes de qualquer mudança: as marcas
    // aplicadas aqui separariam as marcas antigas do trecho e confundiriam uma releitura.
    const existente = lerFormato(state) ?? formatoVazio;

    if (formato.corFonte !== null && existente.corFonte === null) {
      executar(aplicarCorFonte(formato.corFonte));
    }
    if (formato.corFundo !== null && existente.corFundo === null) {
      executar(aplicarCorFundo(formato.corFundo));
    }
    if (formato.sublinhado && !existente.sublinhado) executar(alternarSublinhado);
    if (formato.sobrescrito && !existente.sobrescrito) executar(alternarSobrescrito);
    if (formato.subscrito && !existente.subscrito) executar(alternarSubscrito);
    if (formato.codigo && !existente.codigo) executar(alternarEnvolver("`"));
    if (formato.destaque && !existente.destaque) executar(alternarEnvolver("=="));
    if (formato.tachado && !existente.tachado) executar(alternarEnvolver("~~"));
    if (formato.italico && !existente.italico) executar(alternarEnvolver("*"));
    if (formato.negrito && !existente.negrito) executar(alternarEnvolver("**"));

    const comBloco = formato.titulo > 0 || formato.callout !== null;
    if (formato.alinhamento !== null && !comBloco && existente.alinhamento === null) {
      executar(alinhar(formato.alinhamento));
    }
    if (formato.callout !== null) {
      if (existente.callout === null) {
        executar(
          inserirCallout({ tipo: formato.callout, colapso: "nenhum", titulo: "", conteudo: "" }),
        );
      }
    } else if (formato.titulo > 0 && existente.titulo === 0) {
      executar(alternarTitulo(formato.titulo));
    }

    if (mudancas.empty) return true;
    dispatch(
      state.update({
        changes: mudancas,
        selection: atual.selection,
        scrollIntoView: true,
        userEvent: "input",
      }),
    );
    return true;
  };
}
