// Proposta de edição em diff: mostra a diferença entre o texto atual da nota e
// o texto proposto por uma IA, com Aceitar e Recusar por trecho e no total.
// O que depende de EditorView não é testável em ambiente node; só o resumo e
// os auxiliares puros têm teste.
import { Compartment, Text, type EditorState } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import {
  Chunk,
  acceptChunk,
  getChunks,
  getOriginalDoc,
  rejectChunk,
  unifiedMergeView,
} from "@codemirror/merge";
import { calcularAlteracaoMinima } from "./propriedades";
import {
  criarBotaoDoMerge,
  extensaoBlocosProposta,
  indiceAtivo,
} from "./propostaBlocos";

export {
  irParaTrecho,
  irParaVizinho,
  resolverTodosAnimado,
  resolverTrecho,
} from "./propostaBlocos";

/** Compartimento que liga e desliga o diff sem recriar o editor. */
export const compartimentoProposta = new Compartment();

/** Limite de segurança para os laços de aceitar/recusar tudo. */
const LIMITE_TRECHOS = 10000;

/** Números mostrados no banner da proposta. */
export interface ResumoProposta {
  trechos: number;
  linhasAdicionadas: number;
  linhasRemovidas: number;
}

/** Quantidade de linhas de um trecho de texto (0 se vazio; ignora a quebra final). */
export function linhasDoTrecho(trecho: string): number {
  if (trecho === "") return 0;
  const partes = trecho.split("\n").length;
  return trecho.endsWith("\n") ? partes - 1 : partes;
}

/** Conta trechos e linhas alteradas entre o texto base e o proposto. */
export function resumoDaProposta(
  base: string,
  proposto: string,
): ResumoProposta {
  const a = Text.of(base.split("\n"));
  const b = Text.of(proposto.split("\n"));
  const chunks = Chunk.build(a, b);
  let linhasAdicionadas = 0;
  let linhasRemovidas = 0;
  for (const chunk of chunks) {
    linhasRemovidas += linhasDoTrecho(
      a.sliceString(chunk.fromA, Math.min(chunk.toA, a.length)),
    );
    linhasAdicionadas += linhasDoTrecho(
      b.sliceString(chunk.fromB, Math.min(chunk.toB, b.length)),
    );
  }
  return { trechos: chunks.length, linhasAdicionadas, linhasRemovidas };
}

/** Um trecho da proposta, como o painel lateral o mostra. */
export interface InfoTrecho {
  /** Posição do trecho na lista (0 = primeiro). */
  indice: number;
  /** Posição inicial do trecho no texto novo (para o aceitar e o recusar). */
  de: number;
  /** Número da linha em que o trecho começa no texto da nota. */
  linha: number;
  linhasAdicionadas: number;
  linhasRemovidas: number;
  tipo: "troca" | "adicao" | "remocao";
  /** Primeira linha com texto do trecho, sem os marcadores do markdown. */
  previa: string;
}

const LIMITE_PREVIA = 90;

/** Primeira linha com texto, sem marcadores de título, lista ou citação. */
export function previaDoTrecho(texto: string): string {
  for (const bruta of texto.split("\n")) {
    const limpa = bruta
      .replace(/^[\s>#*+-]+(\[[ xX]\]\s+)?/, "")
      .replace(/^\d+[.)]\s+/, "")
      .replace(/[*_`]+/g, "")
      .trim();
    if (limpa !== "") {
      return limpa.length > LIMITE_PREVIA
        ? `${limpa.slice(0, LIMITE_PREVIA - 1).trimEnd()}…`
        : limpa;
    }
  }
  return "";
}

/** Trechos pendentes do diff e o índice do ativo, para o painel lateral; null fora do diff. */
export function listarTrechos(
  state: EditorState,
): { trechos: InfoTrecho[]; ativo: number } | null {
  const info = getChunks(state);
  if (info === null) return null;
  const original = getOriginalDoc(state);
  const doc = state.doc;
  const trechos = info.chunks.map((chunk, indice): InfoTrecho => {
    const removido = original.sliceString(
      Math.min(chunk.fromA, original.length),
      Math.min(chunk.toA, original.length),
    );
    const adicionado = doc.sliceString(
      Math.min(chunk.fromB, doc.length),
      Math.min(chunk.toB, doc.length),
    );
    const linhasRemovidas = linhasDoTrecho(removido);
    const linhasAdicionadas = linhasDoTrecho(adicionado);
    return {
      indice,
      de: chunk.fromB,
      linha: doc.lineAt(Math.min(chunk.fromB, doc.length)).number,
      linhasAdicionadas,
      linhasRemovidas,
      tipo:
        linhasRemovidas === 0 ? "adicao" : linhasAdicionadas === 0 ? "remocao" : "troca",
      previa: previaDoTrecho(adicionado) || previaDoTrecho(removido),
    };
  });
  return { trechos, ativo: indiceAtivo(state) };
}

/**
 * Abre a proposta: troca o documento pelo texto proposto numa transação mínima
 * (entra no histórico, então Ctrl+Z desfaz) e liga o diff contra o texto de
 * antes. Devolve o texto-base, ou null se a proposta não muda nada.
 */
export function iniciarProposta(
  visao: EditorView,
  textoProposto: string,
): { base: string } | null {
  const base = visao.state.doc.toString();
  const alteracao = calcularAlteracaoMinima(base, textoProposto);
  if (!alteracao) return null;
  visao.dispatch({
    changes: alteracao,
    effects: compartimentoProposta.reconfigure(
      [
        unifiedMergeView({
          original: base,
          mergeControls: criarBotaoDoMerge,
          highlightChanges: true,
          gutter: false,
          syntaxHighlightDeletions: false,
        }),
        extensaoBlocosProposta,
      ],
    ),
    userEvent: "input.proposta",
  });
  return { base };
}

/** O diff está configurado no editor. */
export function emDiff(state: EditorState): boolean {
  return getChunks(state) !== null;
}

/** O diff está configurado e não restam trechos pendentes. */
export function diffResolvido(state: EditorState): boolean {
  const info = getChunks(state);
  return info !== null && info.chunks.length === 0;
}

/** Desliga o diff, mantendo o texto atual do documento. */
export function encerrarProposta(visao: EditorView): void {
  visao.dispatch({ effects: compartimentoProposta.reconfigure([]) });
}

/** Aceita todos os trechos pendentes e encerra o diff. */
export function aceitarTudo(visao: EditorView): void {
  for (let i = 0; i < LIMITE_TRECHOS; i++) {
    const info = getChunks(visao.state);
    if (!info || info.chunks.length === 0) break;
    if (!acceptChunk(visao, info.chunks[0].fromB)) break;
  }
  encerrarProposta(visao);
}

/** Recusa todos os trechos pendentes (volta ao texto base) e encerra o diff. */
export function recusarTudo(visao: EditorView): void {
  for (let i = 0; i < LIMITE_TRECHOS; i++) {
    const info = getChunks(visao.state);
    if (!info || info.chunks.length === 0) break;
    if (!rejectChunk(visao, info.chunks[0].fromB)) break;
  }
  encerrarProposta(visao);
}
