/**
 * Extensão CodeMirror 6 de marcas Git na margem esquerda (AIE-232):
 * - Formas distintas por tipo (adicionada, alterada, removida).
 * - Clique na marca abre o popover de prévia do trecho com Preparar, Desfazer e navegação.
 * - Comandos irParaProximoTrecho / irParaTrechoAnterior.
 */
import { RangeSet, StateEffect, StateField, type Extension } from "@codemirror/state";
import { EditorView, GutterMarker, gutter } from "@codemirror/view";
import type { MarcaLinhaEditor, TipoMarcaLinha, TrechoDiff } from "../git/apiGit";

export interface EstadoMarcasGit {
  marcas: MarcaLinhaEditor[];
  trechos: TrechoDiff[];
}

export const efeitoDefinirMarcasGit = StateEffect.define<EstadoMarcasGit>();

class MarcadorGit extends GutterMarker {
  readonly tipo: TipoMarcaLinha;
  readonly indiceTrecho: number;

  constructor(tipo: TipoMarcaLinha, indiceTrecho: number) {
    super();
    this.tipo = tipo;
    this.indiceTrecho = indiceTrecho;
  }

  eq(outro: GutterMarker): boolean {
    return (
      outro instanceof MarcadorGit &&
      outro.tipo === this.tipo &&
      outro.indiceTrecho === this.indiceTrecho
    );
  }

  toDOM(): HTMLElement {
    const el = document.createElement("span");
    el.className = `cm-git-marca cm-git-marca-${this.tipo}`;
    el.dataset.trecho = String(this.indiceTrecho);
    el.title =
      this.tipo === "adicionada"
        ? "Linha adicionada — clique para ver o trecho"
        : this.tipo === "alterada"
          ? "Linha alterada — clique para ver o trecho"
          : "Linha(s) removida(s) aqui — clique para ver o trecho";
    return el;
  }
}

export const campoMarcasGit = StateField.define<EstadoMarcasGit>({
  create: () => ({ marcas: [], trechos: [] }),
  update(valor, tr) {
    for (const ef of tr.effects) {
      if (ef.is(efeitoDefinirMarcasGit)) {
        return ef.value;
      }
    }
    return valor;
  },
});

/** Atualiza as marcas e trechos do editor sem travar a digitação. */
export function atualizarMarcasGit(visao: EditorView, dados: EstadoMarcasGit): void {
  visao.dispatch({ effects: efeitoDefinirMarcasGit.of(dados) });
}

/** Navega o cursor para o próximo trecho (ou anterior com direcao = -1). */
export function navegarTrechoGit(visao: EditorView, direcao: 1 | -1): TrechoDiff | null {
  const { trechos } = visao.state.field(campoMarcasGit, false) ?? { trechos: [] };
  if (trechos.length === 0) return null;

  const linhaAtual = visao.state.doc.lineAt(visao.state.selection.main.head).number;
  let alvo: TrechoDiff;
  if (direcao === 1) {
    alvo = trechos.find((t) => Math.max(1, t.inicio_novo) > linhaAtual) ?? trechos[0];
  } else {
    const anteriores = trechos.filter((t) => Math.max(1, t.inicio_novo) < linhaAtual);
    alvo = anteriores[anteriores.length - 1] ?? trechos[trechos.length - 1];
  }

  const linhaNum = Math.min(Math.max(1, alvo.inicio_novo), visao.state.doc.lines);
  const pos = visao.state.doc.line(linhaNum).from;
  visao.dispatch({
    selection: { anchor: pos },
    effects: EditorView.scrollIntoView(pos, { y: "center" }),
  });
  return alvo;
}

/** Cria a extensão de gutter das marcas Git no CodeMirror 6. */
export function extensaoGitMarcas(
  aoClicarTrecho: (trecho: TrechoDiff, x: number, y: number) => void,
): Extension {
  const margem = gutter({
    class: "cm-git-gutter",
    markers(visao) {
      const estado = visao.state.field(campoMarcasGit, false);
      if (!estado || estado.marcas.length === 0) return RangeSet.empty;
      const doc = visao.state.doc;
      const lista: Array<{ pos: number; marker: MarcadorGit }> = [];
      const vistos = new Set<number>();
      for (const m of estado.marcas) {
        if (m.linha < 1 || m.linha > doc.lines || vistos.has(m.linha)) continue;
        vistos.add(m.linha);
        const pos = doc.line(m.linha).from;
        lista.push({ pos, marker: new MarcadorGit(m.tipo, m.indice_trecho) });
      }
      lista.sort((a, b) => a.pos - b.pos);
      return RangeSet.of(lista.map((i) => i.marker.range(i.pos)));
    },
    domEventHandlers: {
      mousedown(visao, linha, evento) {
        const estado = visao.state.field(campoMarcasGit, false);
        if (!estado || estado.marcas.length === 0) return false;
        const num = visao.state.doc.lineAt(linha.from).number;
        const marca = estado.marcas.find((m) => m.linha === num);
        if (!marca) return false;
        const trecho = estado.trechos.find((t) => t.indice === marca.indice_trecho);
        if (!trecho) return false;
        const mouse = evento as MouseEvent;
        aoClicarTrecho(trecho, mouse.clientX, mouse.clientY);
        return true;
      },
    },
  });

  return [campoMarcasGit, margem];
}
