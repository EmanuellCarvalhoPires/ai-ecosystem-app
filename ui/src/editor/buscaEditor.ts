import { StateEffect, StateField, type EditorState, type Extension, type Range } from "@codemirror/state";
import { Decoration, EditorView, type DecorationSet } from "@codemirror/view";

/** Intervalo de uma ocorrência encontrada no documento. */
export interface OcorrenciaBusca {
  from: number;
  to: number;
}

/** Parâmetros da busca no texto do editor. */
export interface ConsultaBusca {
  termo: string;
  diferenciarCaixa: boolean;
}

/** Estado completo da busca mantido no CodeMirror. */
export interface EstadoBusca {
  termo: string;
  diferenciarCaixa: boolean;
  ocorrencias: OcorrenciaBusca[];
  /** Índice da ocorrência ativa (0..ocorrencias.length - 1), ou -1 sem resultados. */
  indiceAtivo: number;
}

/** Limite máximo de ocorrências destacadas para manter o editor responsivo em arquivos grandes. */
const LIMITE_OCORRENCIAS = 10_000;

const ESTADO_VAZIO: EstadoBusca = {
  termo: "",
  diferenciarCaixa: false,
  ocorrencias: [],
  indiceAtivo: -1,
};

/** Escapa caracteres especiais de expressão regular. */
function escaparRegex(texto: string): string {
  return texto.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

/** Encontra todas as ocorrências literais não sobrepostas do termo no texto. */
export function encontrarOcorrencias(
  texto: string,
  termo: string,
  diferenciarCaixa: boolean,
): OcorrenciaBusca[] {
  if (termo === "") return [];
  const regex = new RegExp(escaparRegex(termo), diferenciarCaixa ? "g" : "gi");
  const ocorrencias: OcorrenciaBusca[] = [];
  let resultado: RegExpExecArray | null;
  while ((resultado = regex.exec(texto)) !== null) {
    ocorrencias.push({
      from: resultado.index,
      to: resultado.index + resultado[0].length,
    });
    if (ocorrencias.length >= LIMITE_OCORRENCIAS) break;
  }
  return ocorrencias;
}

/** Escolhe a primeira ocorrência na posição do cursor ou logo após ela (volta ao início se passar do fim). */
export function indiceInicialParaPosicao(
  ocorrencias: readonly OcorrenciaBusca[],
  posCursor: number,
): number {
  if (ocorrencias.length === 0) return -1;
  const achado = ocorrencias.findIndex((o) => o.to >= posCursor);
  return achado >= 0 ? achado : 0;
}

/** Efeito para definir ou atualizar o termo e a opção de caixa da busca. */
export const efeitoDefinirBusca = StateEffect.define<ConsultaBusca>();

/** Efeito para navegar para um índice específico de ocorrência (com wrap circular). */
export const efeitoNavegarBusca = StateEffect.define<number>();

/** Efeito para limpar o termo e remover os destaques da busca. */
export const efeitoLimparBusca = StateEffect.define<null>();

/** Constrói o conjunto de decorações do CodeMirror a partir do estado da busca. */
export function decorarBusca(estado: EstadoBusca): DecorationSet {
  if (estado.ocorrencias.length === 0) return Decoration.none;
  const marcas: Range<Decoration>[] = estado.ocorrencias.map((ocorrencia, indice) => {
    const classe =
      indice === estado.indiceAtivo
        ? "cm-aie-busca-match cm-aie-busca-match-ativa"
        : "cm-aie-busca-match";
    return Decoration.mark({ class: classe }).range(ocorrencia.from, ocorrencia.to);
  });
  return Decoration.set(marcas, true);
}

/** Campo de estado do CodeMirror 6 com as ocorrências e destaques da busca in-file. */
export const campoBusca = StateField.define<EstadoBusca>({
  create: () => ESTADO_VAZIO,
  update(valor, tr) {
    let proximo = valor;
    let mudouTexto = false;

    if (tr.docChanged && proximo.termo !== "") {
      const ocorrencias = encontrarOcorrencias(
        tr.newDoc.toString(),
        proximo.termo,
        proximo.diferenciarCaixa,
      );
      const indiceAtivo =
        ocorrencias.length === 0
          ? -1
          : Math.min(Math.max(0, proximo.indiceAtivo), ocorrencias.length - 1);
      proximo = { ...proximo, ocorrencias, indiceAtivo };
      mudouTexto = true;
    }

    for (const efeito of tr.effects) {
      if (efeito.is(efeitoLimparBusca)) {
        proximo = { ...ESTADO_VAZIO, diferenciarCaixa: proximo.diferenciarCaixa };
      } else if (efeito.is(efeitoDefinirBusca)) {
        const { termo, diferenciarCaixa } = efeito.value;
        if (termo === "") {
          proximo = { termo: "", diferenciarCaixa, ocorrencias: [], indiceAtivo: -1 };
        } else if (
          mudouTexto ||
          termo !== proximo.termo ||
          diferenciarCaixa !== proximo.diferenciarCaixa
        ) {
          const ocorrencias = encontrarOcorrencias(
            tr.newDoc.toString(),
            termo,
            diferenciarCaixa,
          );
          const indiceAtivo = indiceInicialParaPosicao(
            ocorrencias,
            tr.newSelection.main.head,
          );
          proximo = { termo, diferenciarCaixa, ocorrencias, indiceAtivo };
        }
      } else if (efeito.is(efeitoNavegarBusca)) {
        const total = proximo.ocorrencias.length;
        if (total === 0) {
          proximo = { ...proximo, indiceAtivo: -1 };
        } else {
          const indiceNormalizado = ((efeito.value % total) + total) % total;
          proximo = { ...proximo, indiceAtivo: indiceNormalizado };
        }
      }
    }

    return proximo;
  },
  provide: (campo) => EditorView.decorations.from(campo, decorarBusca),
});

/** Extensão CodeMirror 6 que habilita o destaque de busca in-file. */
export function extensaoBuscaEditor(): Extension {
  return campoBusca;
}

/** Lê o estado atual da busca no estado do editor. */
export function obterEstadoBusca(state: EditorState): EstadoBusca {
  return state.field(campoBusca, false) ?? ESTADO_VAZIO;
}

/** Atualiza a busca no editor e centraliza a ocorrência ativa na janela de rolagem. */
export function definirBuscaEditor(view: EditorView, consulta: ConsultaBusca): EstadoBusca {
  view.dispatch({ effects: efeitoDefinirBusca.of(consulta) });
  const estado = obterEstadoBusca(view.state);
  const ativa = estado.indiceAtivo >= 0 ? estado.ocorrencias[estado.indiceAtivo] : undefined;
  if (ativa) {
    view.dispatch({ effects: EditorView.scrollIntoView(ativa.from, { y: "center" }) });
  }
  return estado;
}

/** Navega para a próxima ocorrência (`+1`) ou anterior (`-1`) com rolagem centralizada. */
export function irParaOcorrencia(view: EditorView, delta: 1 | -1): EstadoBusca {
  const atual = obterEstadoBusca(view.state);
  const total = atual.ocorrencias.length;
  if (total === 0) return atual;
  const base = atual.indiceAtivo >= 0 ? atual.indiceAtivo : delta > 0 ? -1 : 0;
  const proximoIndice = (((base + delta) % total) + total) % total;
  const alvo = atual.ocorrencias[proximoIndice];
  view.dispatch({
    effects: [
      efeitoNavegarBusca.of(proximoIndice),
      EditorView.scrollIntoView(alvo.from, { y: "center" }),
    ],
  });
  return obterEstadoBusca(view.state);
}

/** Avança para a próxima ocorrência da busca. */
export function proximaOcorrencia(view: EditorView): EstadoBusca {
  return irParaOcorrencia(view, 1);
}

/** Volta para a ocorrência anterior da busca. */
export function ocorrenciaAnterior(view: EditorView): EstadoBusca {
  return irParaOcorrencia(view, -1);
}

/** Limpa o termo e remove os destaques de busca do editor. */
export function limparBuscaEditor(view: EditorView): void {
  view.dispatch({ effects: efeitoLimparBusca.of(null) });
}
