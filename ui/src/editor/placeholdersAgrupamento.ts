// Referências do Environment Keys no editor CodeMirror (AIE-53): menu em níveis ao digitar "{{"
// (tipo, depois nome ou grupo e campo, depois filtro) e destaque em chip das referências.
// A lógica fica em placeholdersNucleo; aqui só a ligação com o CodeMirror. Nenhum valor é lido ou
// exibido: só nomes, rótulos, tipos, sensibilidade e descrições.
import {
  startCompletion,
  type Completion,
  type CompletionContext,
  type CompletionResult,
  type CompletionSource,
} from "@codemirror/autocomplete";
import {
  RangeSetBuilder,
  StateEffect,
  type Extension,
} from "@codemirror/state";
import {
  Decoration,
  ViewPlugin,
  type DecorationSet,
  type EditorView,
  type ViewUpdate,
} from "@codemirror/view";
import {
  criarIconePlaceholder,
  PREFIXO_TIPO_COMPLETION,
} from "./iconesPlaceholder";
import {
  contextoDoPlaceholder,
  criarLeitorPlaceholders,
  encontrarEClassificarPlaceholders,
  sugerirOpcoesPlaceholder,
  textoDeAplicacaoPlaceholder,
  type ApiPlaceholders,
  type ContextoPlaceholder,
  type IconePlaceholder,
} from "./placeholdersNucleo";

export {
  apiPlaceholdersReal,
  contextoDoPlaceholder,
  encontrarEClassificarPlaceholders,
  FILTROS_PLACEHOLDER,
  sugerirOpcoesPlaceholder,
  textoDeAplicacaoPlaceholder,
  TIPOS_REFERENCIA,
  type ApiPlaceholders,
  type ContextoPlaceholder,
  type DadosPlaceholders,
  type EstadoPlaceholder,
  type ModoPlaceholder,
  type OpcaoPlaceholder,
  type PlaceholderClassificado,
} from "./placeholdersNucleo";

/** Cria a função que aplica uma opção, fechando a referência com "}}" quando falta. */
function aplicador(
  ctx: ContextoPlaceholder,
  valor: string,
): NonNullable<Completion["apply"]> {
  return (visao, _completion, de, ate) => {
    const linha = visao.state.doc.lineAt(ate);
    const depois = linha.text.slice(ate - linha.from);
    const { inserir, deslocamento, reabrir } = textoDeAplicacaoPlaceholder(
      ctx.modo,
      valor,
      depois,
    );
    visao.dispatch({
      changes: { from: de, to: ate, insert: inserir },
      selection: { anchor: de + deslocamento },
      userEvent: "input.complete",
    });
    // Tipo e grupo levam ao próximo nível: abre as sugestões dele logo em seguida.
    if (reabrir) startCompletion(visao);
  };
}

/** Fonte de autocompletar: tipos após "{{", nomes ou grupos após "tipo:", campos e filtros. */
export function fontePlaceholders(
  api: ApiPlaceholders,
  ttlMs = 5000,
): CompletionSource {
  const leitor = criarLeitorPlaceholders(api, ttlMs);
  return async (
    contexto: CompletionContext,
  ): Promise<CompletionResult | null> => {
    const linha = contexto.state.doc.lineAt(contexto.pos);
    const antes = linha.text.slice(0, contexto.pos - linha.from);
    const ctx = contextoDoPlaceholder(antes);
    if (!ctx) return null;
    // O primeiro nível (tipos) não depende do cofre: aparece mesmo com os segredos travados.
    const dados =
      ctx.modo === "tipo"
        ? { segredos: [], valores: [], agrupamentos: [] }
        : await leitor.obter();
    if (contexto.aborted || dados === null) return null;
    const opcoes = sugerirOpcoesPlaceholder(ctx, dados);
    if (opcoes.length === 0) return null;
    return {
      from: linha.from + ctx.inicioSubstituicao,
      options: opcoes.map((o) => ({
        label: o.rotulo,
        displayLabel: o.titulo,
        detail: o.detalhe,
        info: o.info === "" ? undefined : o.info,
        type: `${PREFIXO_TIPO_COMPLETION}${o.icone}`,
        apply: aplicador(ctx, o.rotulo),
      })),
      filter: false,
    };
  };
}

/**
 * Ícone Lucide antes do rótulo das opções de referência (as demais opções, como os wikilinks,
 * ficam sem ícone). Use em `autocompletion({ addToOptions })`.
 */
export const opcaoIconeReferencia = {
  position: 20,
  render(completion: Completion): Node | null {
    const tipo = completion.type ?? "";
    if (!tipo.startsWith(PREFIXO_TIPO_COMPLETION)) return null;
    const icone = criarIconePlaceholder(
      tipo.slice(PREFIXO_TIPO_COMPLETION.length) as IconePlaceholder,
    );
    icone.classList.add("cm-aie-ref-icone");
    return icone;
  },
};

/** Efeito interno: os dados mudaram, refaça o destaque. */
const efeitoAtualizarDestaque = StateEffect.define<null>();

/** Destaque em chip das referências: válida, inválida ou neutra (cofre travado). */
export function extensaoDestaquePlaceholders(
  api: ApiPlaceholders,
  ttlMs = 5000,
): Extension {
  const leitor = criarLeitorPlaceholders(api, ttlMs);
  return ViewPlugin.fromClass(
    class {
      decoracoes: DecorationSet;
      destruido = false;
      temporizador: ReturnType<typeof setInterval> | null = null;

      constructor(readonly visao: EditorView) {
        this.decoracoes = this.construir(visao);
        this.recarregar();
        // Enquanto os dados estiverem indisponíveis (cofre travado), tenta de novo a cada
        // validade do cache, para o chip sair do neutro quando o cofre for destravado sem edição.
        this.temporizador = setInterval(
          () => {
            if (leitor.atual() === null) this.recarregar();
          },
          Math.max(1, Math.floor(ttlMs / 2)),
        );
      }

      update(update: ViewUpdate) {
        const efeito = update.transactions.some((t) =>
          t.effects.some((e) => e.is(efeitoAtualizarDestaque)),
        );
        if (update.docChanged || update.viewportChanged || efeito) {
          this.decoracoes = this.construir(update.view);
        }
        if (update.docChanged && leitor.vencido()) this.recarregar();
      }

      destroy() {
        this.destruido = true;
        if (this.temporizador !== null) clearInterval(this.temporizador);
        this.temporizador = null;
      }

      /** Consulta os dados e, se o resultado mudou, pede nova pintura. */
      recarregar() {
        const antes = leitor.atual();
        void leitor.obter().then((depois) => {
          if (this.destruido || depois === antes) return;
          this.visao.dispatch({ effects: efeitoAtualizarDestaque.of(null) });
        });
      }

      construir(visao: EditorView): DecorationSet {
        const construtor = new RangeSetBuilder<Decoration>();
        const dados = leitor.atual();
        let ultimoFim = -1;
        for (const faixa of visao.visibleRanges) {
          const de = visao.state.doc.lineAt(faixa.from).from;
          const ate = visao.state.doc.lineAt(faixa.to).to;
          const texto = visao.state.doc.sliceString(de, ate);
          for (const p of encontrarEClassificarPlaceholders(texto, dados)) {
            const inicio = de + p.inicio;
            const fim = de + p.fim;
            if (inicio < ultimoFim) continue;
            construtor.add(
              inicio,
              fim,
              Decoration.mark({
                class: `cm-aie-placeholder cm-aie-placeholder-${p.estado}`,
                attributes: { title: p.motivo },
              }),
            );
            ultimoFim = fim;
          }
        }
        return construtor.finish();
      }
    },
    {
      decorations: (plugin) => plugin.decoracoes,
      eventHandlers: {
        // Ao ganhar foco, confere de novo (respeitando a validade do cache).
        focus() {
          this.recarregar();
        },
      },
    },
  );
}
