// Variáveis de agrupamento no editor (AIE-70): cada `{{Grupo.campo}}` (ou `{{group:Grupo:campo}}`)
// aparece como um chip inline "Grupo · campo", e a prévia visual troca os chips pelos valores só
// na tela, com a edição pausada. O texto da nota nunca muda: chips e prévia são decoração.
// O chip é atômico: o cursor não entra nele e Backspace apaga a referência inteira.
import { syntaxTree } from "@codemirror/language";
import {
  Compartment,
  EditorState,
  Facet,
  RangeSetBuilder,
  StateEffect,
  StateField,
  type Extension,
} from "@codemirror/state";
import {
  Decoration,
  EditorView,
  ViewPlugin,
  WidgetType,
  type DecorationSet,
  type ViewUpdate,
} from "@codemirror/view";
import { extrairFrontmatter } from "./frontmatter";
import { criarIconeDeNos, type NoSvg } from "./iconesPlaceholder";
import { criarLeitorPlaceholders, type ApiPlaceholders } from "./placeholdersNucleo";
import {
  encontrarReferenciasDeGrupo,
  estadoDoChip,
  rotuloDoChip,
  type EstadoChip,
  type ReferenciaGrupo,
} from "./variaveisNota";

/** Valores da prévia por referência exata (texto bruto). `null` = prévia desligada. */
export type ValoresPrevia = ReadonlyMap<string, string>;

const NOS_FOLDER_KEY: NoSvg[] = [
  [
    "path",
    {
      d: "M13 20H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H20a2 2 0 0 1 2 2v1.36",
    },
  ],
  ["path", { d: "M19 12v6" }],
  ["path", { d: "M19 14h2" }],
  ["circle", { cx: "19", cy: "20", r: "2" }],
];

const NOS_ALERTA: NoSvg[] = [
  ["path", { d: "m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3" }],
  ["path", { d: "M12 9v4" }],
  ["path", { d: "M12 17h.01" }],
];

/** Efeito que liga (com os valores) ou desliga (`null`) a prévia visual. */
export const efeitoPrevia = StateEffect.define<ValoresPrevia | null>();

/** Estado da prévia: valores por referência, ou null. */
export const campoPrevia = StateField.define<ValoresPrevia | null>({
  create: () => null,
  update(valor, tr) {
    for (const e of tr.effects) if (e.is(efeitoPrevia)) return e.value;
    return valor;
  },
});

/** Liga os chips só no modo de leitura (preview); no modo fonte o texto aparece como está. */
const chipsLigados = Facet.define<boolean, boolean>({
  combine: (valores) => valores.some(Boolean),
});

const compartimentoChips = new Compartment();

/** Efeito interno: os dados dos agrupamentos mudaram, refaça os chips. */
const efeitoAtualizarChips = StateEffect.define<null>();

class ChipVariavelWidget extends WidgetType {
  constructor(
    readonly r: ReferenciaGrupo,
    readonly estado: EstadoChip,
    readonly dica: string,
    readonly selecionado: boolean,
    readonly valorPrevia: string | null,
  ) {
    super();
  }

  eq(outro: ChipVariavelWidget): boolean {
    return (
      outro.r.inicio === this.r.inicio &&
      outro.r.bruto === this.r.bruto &&
      outro.estado === this.estado &&
      outro.dica === this.dica &&
      outro.selecionado === this.selecionado &&
      outro.valorPrevia === this.valorPrevia
    );
  }

  toDOM(view: EditorView): HTMLElement {
    const el = document.createElement("span");
    const classes = ["cm-aie-chip-var", `cm-aie-chip-var-${this.estado}`];
    if (this.selecionado) classes.push("cm-aie-chip-var-selecionado");
    if (this.valorPrevia !== null) classes.push("cm-aie-chip-var-previa");
    el.className = classes.join(" ");
    el.title = this.valorPrevia !== null ? `Prévia de ${this.r.grupo}.${this.r.campo}` : this.dica;
    el.setAttribute("data-referencia", this.r.bruto);
    if (this.valorPrevia !== null) {
      el.textContent = this.valorPrevia;
      return el;
    }
    const icone = criarIconeDeNos(this.estado === "sem-valor" ? NOS_ALERTA : NOS_FOLDER_KEY, 14);
    icone.classList.add("cm-aie-chip-var-icone");
    el.appendChild(icone);
    const rotulo = document.createElement("span");
    rotulo.className = "cm-aie-chip-var-rotulo";
    rotulo.textContent = rotuloDoChip(this.r);
    el.appendChild(rotulo);
    // Clicar no chip o seleciona inteiro: Backspace ou Delete apagam a referência toda.
    const inicio = this.r.inicio;
    const fim = this.r.fim;
    el.addEventListener("mousedown", (e) => {
      if (e.button !== 0) return;
      e.preventDefault();
      view.dispatch({ selection: { anchor: inicio, head: fim }, userEvent: "select" });
      view.focus();
    });
    return el;
  }

  ignoreEvent(): boolean {
    return true;
  }
}

/** Posições de código (bloco, código em linha) e do frontmatter, onde a referência fica como texto. */
function dentroDeCodigo(estado: EditorState, pos: number): boolean {
  for (let no = syntaxTree(estado).resolveInner(pos, 1); no.parent !== null; no = no.parent) {
    if (/Code/.test(no.name)) return true;
  }
  return false;
}

function fimDoFrontmatter(estado: EditorState): number {
  const bloco = extrairFrontmatter(estado.doc.sliceString(0, Math.min(estado.doc.length, 8000)));
  return bloco === null ? 0 : bloco.fim;
}

function construir(
  visao: EditorView,
  agrupamentos: Parameters<typeof estadoDoChip>[1],
): { visiveis: DecorationSet } {
  const estado = visao.state;
  const construtor = new RangeSetBuilder<Decoration>();
  const previa = estado.field(campoPrevia, false) ?? null;
  const ligado = estado.facet(chipsLigados) || previa !== null;
  if (!ligado) return { visiveis: Decoration.none };
  const frontmatter = fimDoFrontmatter(estado);
  const sel = estado.selection.main;
  let ultimoFim = -1;
  for (const faixa of visao.visibleRanges) {
    const de = estado.doc.lineAt(faixa.from).from;
    const ate = estado.doc.lineAt(faixa.to).to;
    const texto = estado.doc.sliceString(de, ate);
    for (const r of encontrarReferenciasDeGrupo(texto)) {
      const inicio = de + r.inicio;
      const fim = de + r.fim;
      if (inicio < ultimoFim || inicio < frontmatter) continue;
      if (dentroDeCodigo(estado, inicio)) continue;
      const absoluta: ReferenciaGrupo = { ...r, inicio, fim };
      const { estado: est, dica } = estadoDoChip(absoluta, agrupamentos);
      const valor = previa?.get(r.bruto) ?? null;
      const selecionado = !sel.empty && sel.from <= inicio && sel.to >= fim;
      construtor.add(
        inicio,
        fim,
        Decoration.replace({
          widget: new ChipVariavelWidget(absoluta, est, dica, selecionado, valor),
        }),
      );
      ultimoFim = fim;
    }
  }
  return { visiveis: construtor.finish() };
}

/**
 * Extensão dos chips e da prévia. `api` entrega os agrupamentos (só nomes, rótulos e sensibilidade,
 * nunca valores). `ligado` diz se os chips valem agora (modo de leitura).
 */
export function extensaoChipsVariaveis(api: ApiPlaceholders, ligado: boolean, ttlMs = 5000): Extension {
  const leitor = criarLeitorPlaceholders(api, ttlMs);
  const plugin = ViewPlugin.fromClass(
    class {
      decoracoes: DecorationSet;
      destruido = false;
      temporizador: ReturnType<typeof setInterval> | null = null;

      constructor(readonly visao: EditorView) {
        this.decoracoes = construir(visao, leitor.atual()?.agrupamentos ?? null).visiveis;
        this.recarregar();
        this.temporizador = setInterval(
          () => {
            if (leitor.atual() === null) this.recarregar();
          },
          Math.max(1, Math.floor(ttlMs / 2)),
        );
      }

      update(update: ViewUpdate) {
        const mudou =
          update.docChanged ||
          update.viewportChanged ||
          update.selectionSet ||
          update.transactions.some(
            (t) => t.reconfigured || t.effects.some((e) => e.is(efeitoAtualizarChips) || e.is(efeitoPrevia)),
          );
        if (mudou) this.decoracoes = construir(update.view, leitor.atual()?.agrupamentos ?? null).visiveis;
        if (update.docChanged && leitor.vencido()) this.recarregar();
      }

      destroy() {
        this.destruido = true;
        if (this.temporizador !== null) clearInterval(this.temporizador);
        this.temporizador = null;
      }

      recarregar() {
        const antes = leitor.atual();
        void leitor.obter().then((depois) => {
          if (this.destruido || depois === antes) return;
          this.visao.dispatch({ effects: efeitoAtualizarChips.of(null) });
        });
      }
    },
    {
      decorations: (p) => p.decoracoes,
      provide: (p) =>
        EditorView.atomicRanges.of((visao) => visao.plugin(p)?.decoracoes ?? Decoration.none),
      eventHandlers: {
        focus() {
          this.recarregar();
        },
      },
    },
  );
  return [
    campoPrevia,
    // Prévia ativa: o texto não pode ser editado, só lido e selecionado.
    EditorState.readOnly.from(campoPrevia, (v) => v !== null),
    EditorView.editorAttributes.from(campoPrevia, (v): Record<string, string> =>
      v !== null ? { class: "cm-aie-previa-ativa" } : {},
    ),
    compartimentoChips.of(chipsLigados.of(ligado)),
    plugin,
  ];
}

/** Liga ou desliga os chips (modo de leitura ou modo fonte). */
export function definirChipsLigados(visao: EditorView, ligado: boolean): void {
  visao.dispatch({ effects: compartimentoChips.reconfigure(chipsLigados.of(ligado)) });
}

/** Liga a prévia com os valores (só na tela) ou a desliga com `null`. */
export function definirPrevia(visao: EditorView, valores: ValoresPrevia | null): void {
  visao.dispatch({ effects: efeitoPrevia.of(valores) });
}
