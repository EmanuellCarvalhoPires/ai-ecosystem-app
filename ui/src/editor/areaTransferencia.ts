import { EditorSelection } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";

/** Área de transferência injetável (a real usa o navegador; os testes usam uma em memória). */
export interface AreaDeTransferencia {
  lerTexto(): Promise<string>;
  escreverTexto(texto: string): Promise<void>;
}

function clipboardDisponivel(): Clipboard {
  const clip = typeof navigator === "undefined" ? undefined : navigator.clipboard;
  if (!clip) {
    throw new Error("A área de transferência não está disponível neste ambiente.");
  }
  return clip;
}

/** Área de transferência real, baseada em `navigator.clipboard`. */
export const areaReal: AreaDeTransferencia = {
  lerTexto: () => clipboardDisponivel().readText(),
  escreverTexto: (texto) => clipboardDisponivel().writeText(texto),
};

/** Trecho que cortar/copiar atua: faixas não vazias, ou a linha inteira do cursor. */
interface Trecho {
  de: number;
  ate: number;
  /** Faixa a apagar ao cortar. */
  apagarDe: number;
  apagarAte: number;
}

function trechosDaSelecao(visao: EditorView): { texto: string; trechos: Trecho[] } | null {
  const { state } = visao;
  if (state.doc.length === 0) return null;
  const naoVazias = state.selection.ranges.filter((f) => !f.empty);
  if (naoVazias.length > 0) {
    const trechos = naoVazias.map((f) => ({
      de: f.from,
      ate: f.to,
      apagarDe: f.from,
      apagarAte: f.to,
    }));
    return { texto: trechos.map((t) => state.sliceDoc(t.de, t.ate)).join("\n"), trechos };
  }
  const vistas = new Set<number>();
  const trechos: Trecho[] = [];
  let texto = "";
  for (const faixa of state.selection.ranges) {
    const linha = state.doc.lineAt(faixa.head);
    if (vistas.has(linha.number)) continue;
    vistas.add(linha.number);
    texto += linha.text + "\n";
    const ehUltima = linha.number === state.doc.lines;
    trechos.push({
      de: linha.from,
      ate: linha.to,
      // A última linha não tem "\n" depois: leva o "\n" anterior para não sobrar linha vazia.
      apagarDe: ehUltima && linha.number > 1 ? linha.from - 1 : linha.from,
      apagarAte: ehUltima ? linha.to : linha.to + 1,
    });
  }
  return { texto, trechos };
}

/** Copia a seleção (ou a linha do cursor, com o "\n") para a área de transferência. */
export async function copiarSelecao(
  visao: EditorView,
  area: AreaDeTransferencia,
): Promise<boolean> {
  const alvo = trechosDaSelecao(visao);
  if (!alvo) return false;
  try {
    await area.escreverTexto(alvo.texto);
    return true;
  } catch {
    return false;
  }
}

/** Corta a seleção (ou a linha do cursor): copia e apaga o trecho. */
export async function cortarSelecao(
  visao: EditorView,
  area: AreaDeTransferencia,
): Promise<boolean> {
  const alvo = trechosDaSelecao(visao);
  if (!alvo) return false;
  try {
    await area.escreverTexto(alvo.texto);
  } catch {
    return false;
  }
  visao.dispatch(
    visao.state.update({
      changes: alvo.trechos.map((t) => ({ from: t.apagarDe, to: t.apagarAte })),
      scrollIntoView: true,
      userEvent: "delete.cut",
    }),
  );
  visao.focus();
  return true;
}

/** Cola o texto da área de transferência no lugar de cada faixa da seleção. */
export async function colarNaSelecao(
  visao: EditorView,
  area: AreaDeTransferencia,
): Promise<boolean> {
  let texto: string;
  try {
    texto = await area.lerTexto();
  } catch {
    return false;
  }
  texto = texto.replace(/\r\n/g, "\n");
  if (texto === "") return false;
  const { state } = visao;
  const transacao = state.changeByRange((faixa) => ({
    changes: { from: faixa.from, to: faixa.to, insert: texto },
    range: EditorSelection.cursor(faixa.from + texto.length),
  }));
  visao.dispatch(state.update(transacao, { scrollIntoView: true, userEvent: "input.paste" }));
  visao.focus();
  return true;
}
