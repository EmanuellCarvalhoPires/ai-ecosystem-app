import { StateField } from "@codemirror/state";
import type { Extension } from "@codemirror/state";
import { Decoration, EditorView, WidgetType } from "@codemirror/view";
import type { DecorationSet } from "@codemirror/view";

/*
 * Encaixe do painel de propriedades no topo do texto da nota (como no
 * Obsidian): um widget de bloco antes da primeira linha, cujo DOM é um
 * elemento fornecido pelo componente. O React desenha o painel dentro dele
 * (portal), e o painel rola junto com a nota, na mesma coluna do texto.
 */
class SlotWidget extends WidgetType {
  private observador: ResizeObserver | null = null;
  private quadroMedicao: number | null = null;
  private ultimaAltura = 0;

  constructor(readonly slot: HTMLElement) {
    super();
  }

  eq(outro: SlotWidget): boolean {
    return outro.slot === this.slot;
  }

  get estimatedHeight(): number {
    const altura = this.slot.offsetHeight;
    if (altura > 0) this.ultimaAltura = altura;
    return this.ultimaAltura;
  }

  toDOM(view: EditorView): HTMLElement {
    // O painel muda de altura (recolher, adicionar propriedade): o editor
    // precisa medir de novo para posicionar o texto abaixo.
    if (typeof ResizeObserver !== "undefined") {
      this.observador?.disconnect();
      this.observador = new ResizeObserver(() => view.requestMeasure());
      this.observador.observe(this.slot);
    }
    if (typeof requestAnimationFrame !== "undefined") {
      if (this.quadroMedicao !== null && typeof cancelAnimationFrame !== "undefined") {
        cancelAnimationFrame(this.quadroMedicao);
      }
      this.quadroMedicao = requestAnimationFrame(() => {
        this.quadroMedicao = null;
        view.requestMeasure();
      });
    }
    return this.slot;
  }

  destroy(): void {
    this.observador?.disconnect();
    this.observador = null;
    if (this.quadroMedicao !== null && typeof cancelAnimationFrame !== "undefined") {
      cancelAnimationFrame(this.quadroMedicao);
      this.quadroMedicao = null;
    }
  }

  /** Mouse e teclado do painel são dele: o editor não mexe na seleção. */
  ignoreEvent(): boolean {
    return true;
  }
}

/** Extensão que põe `slot` como bloco antes da primeira linha do documento. */
export function extensaoSlotPropriedades(slot: HTMLElement): Extension {
  const decoracoes: DecorationSet = Decoration.set([
    Decoration.widget({ widget: new SlotWidget(slot), block: true, side: -1 }).range(0),
  ]);
  return StateField.define<DecorationSet>({
    create: () => decoracoes,
    update: (valor) => valor,
    provide: (campo) => EditorView.decorations.from(campo),
  });
}
