// Blocos de diff da proposta de edição dentro do texto da nota (AIE-49).
// Complementa o modo unificado do @codemirror/merge: marca as linhas de cada
// trecho como um bloco, guarda o trecho ativo (destaque ao navegar pelo painel
// lateral), anima o aceitar e o recusar e numera os cabeçalhos. A lógica de
// aceitar e recusar continua sendo a do merge (acceptChunk e rejectChunk).
import {
  Prec,
  StateEffect,
  StateField,
  type EditorState,
  type Extension,
  type Range,
} from "@codemirror/state";
import {
  Decoration,
  EditorView,
  ViewPlugin,
  keymap,
  type DecorationSet,
} from "@codemirror/view";
import { type Chunk, acceptChunk, getChunks, rejectChunk } from "@codemirror/merge";

/** O que a ação de um trecho faz com ele. */
export type TipoResolucao = "aceitar" | "recusar";

/** Duração da animação de aceitar e recusar, em milissegundos. */
const DURACAO_RESOLUCAO_MS = 200;
/** Quanto tempo o pulso de destaque dura depois de navegar até um trecho. */
const DURACAO_PULSO_MS = 900;

/** Posição inicial (no texto novo) do trecho ativo; null = o primeiro. */
const definirAtivo = StateEffect.define<number | null>();
/** Posição inicial do trecho que pulsa depois de uma navegação. */
const definirPulso = StateEffect.define<number | null>();
/** Trecho em animação de resolução; `de` nulo vale para todos os trechos. */
const definirResolucao = StateEffect.define<{
  de: number | null;
  tipo: TipoResolucao;
} | null>();

/** Há trechos e o usuário prefere menos movimento? Sem animação, a ação é imediata. */
function atrasoDaResolucao(): number {
  try {
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) return 0;
  } catch {
    // Sem matchMedia (testes): segue com a animação.
  }
  return DURACAO_RESOLUCAO_MS;
}

/** Trechos pendentes do diff, ou lista vazia fora dele. */
function trechosDe(state: EditorState): readonly Chunk[] {
  return getChunks(state)?.chunks ?? [];
}

/** Trecho que contém a posição (início do trecho no texto novo). */
function trechoEm(
  chunks: readonly Chunk[],
  pos: number,
): Chunk | undefined {
  return chunks.find((c) => c.fromB <= pos && pos <= c.endB);
}

/**
 * Índice do trecho ativo: o que contém a posição guardada; se ele já foi
 * resolvido, o próximo a partir dela (ou o último); sem posição, o primeiro.
 */
export function indiceDoTrechoAtivo(
  chunks: readonly Chunk[],
  pos: number | null,
): number {
  if (chunks.length === 0) return -1;
  if (pos === null) return 0;
  const dentro = chunks.findIndex((c) => c.fromB <= pos && pos <= c.endB);
  if (dentro >= 0) return dentro;
  const depois = chunks.findIndex((c) => c.fromB >= pos);
  return depois >= 0 ? depois : chunks.length - 1;
}

const campoAtivo = StateField.define<number | null>({
  create: () => null,
  update(valor, tr) {
    for (const e of tr.effects) if (e.is(definirAtivo)) return e.value;
    let pos = valor === null ? null : tr.changes.mapPos(valor, -1);
    // Clicar ou mover o cursor para dentro de um trecho o torna o ativo.
    if (tr.selection) {
      const c = trechoEm(trechosDe(tr.state), tr.state.selection.main.head);
      if (c) pos = c.fromB;
    }
    return pos;
  },
});

const campoPulso = StateField.define<number | null>({
  create: () => null,
  update(valor, tr) {
    for (const e of tr.effects) if (e.is(definirPulso)) return e.value;
    return valor === null ? null : tr.changes.mapPos(valor, -1);
  },
});

const campoResolucao = StateField.define<{
  de: number | null;
  tipo: TipoResolucao;
} | null>({
  create: () => null,
  update(valor, tr) {
    for (const e of tr.effects) if (e.is(definirResolucao)) return e.value;
    return valor;
  },
});

/** Índice do trecho ativo no estado (−1 se não há trechos). */
export function indiceAtivo(state: EditorState): number {
  const pos = state.field(campoAtivo, false) ?? null;
  return indiceDoTrechoAtivo(trechosDe(state), pos);
}

/** Classes das linhas novas de cada trecho, para desenhar o bloco do diff. */
function construirBlocos(state: EditorState): DecorationSet {
  const chunks = trechosDe(state);
  if (chunks.length === 0) return Decoration.none;
  const ativo = indiceAtivo(state);
  const pulso = state.field(campoPulso, false) ?? null;
  const resolucao = state.field(campoResolucao, false) ?? null;
  const doc = state.doc;
  const marcas: Range<Decoration>[] = [];
  chunks.forEach((chunk, i) => {
    if (chunk.fromB >= chunk.toB) return; // só remoção: sem linhas novas
    const primeira = doc.lineAt(Math.min(chunk.fromB, doc.length));
    const ultima = doc.lineAt(Math.min(Math.max(chunk.fromB, chunk.endB), doc.length));
    const resolvendo =
      resolucao !== null && (resolucao.de === null || resolucao.de === chunk.fromB);
    for (let n = primeira.number; n <= ultima.number; n++) {
      const linha = doc.line(n);
      let classe = "cm-aie-bloco";
      if (n === ultima.number) classe += " cm-aie-bloco-fim";
      if (i === ativo) classe += " cm-aie-bloco-ativo";
      if (pulso === chunk.fromB) classe += " cm-aie-bloco-pulso";
      if (resolvendo && resolucao) classe += ` cm-aie-resolvendo-${resolucao.tipo}`;
      marcas.push(Decoration.line({ class: classe }).range(linha.from));
    }
  });
  return Decoration.set(marcas, true);
}

const campoBlocos = StateField.define<DecorationSet>({
  create: (state) => construirBlocos(state),
  update: (_antigo, tr) => construirBlocos(tr.state),
  provide: (campo) => EditorView.decorations.from(campo),
});

/** Dados lidos do DOM de cada bloco de texto removido (o cabeçalho do bloco). */
interface DadosWidget {
  el: HTMLElement;
  numero: number;
  total: number;
  ativo: boolean;
  puro: boolean;
  pulso: boolean;
  resolvendo: TipoResolucao | null;
}

/** Numera os cabeçalhos e propaga o estado do trecho para o DOM dos widgets do merge. */
const sincronizarWidgets = ViewPlugin.fromClass(
  class {
    constructor(view: EditorView) {
      this.agendar(view);
    }

    update(update: { view: EditorView }) {
      this.agendar(update.view);
    }

    agendar(view: EditorView) {
      view.requestMeasure({
        key: this,
        read: (v): DadosWidget[] => {
          const chunks = trechosDe(v.state);
          if (chunks.length === 0) return [];
          const ativo = indiceAtivo(v.state);
          const pulso = v.state.field(campoPulso, false) ?? null;
          const resolucao = v.state.field(campoResolucao, false) ?? null;
          const dados: DadosWidget[] = [];
          v.dom.querySelectorAll<HTMLElement>(".cm-deletedChunk").forEach((el) => {
            let pos: number;
            try {
              pos = v.posAtDOM(el);
            } catch {
              return;
            }
            const indice = chunks.findIndex((c) => c.fromB <= pos && pos <= c.endB);
            if (indice < 0) return;
            const chunk = chunks[indice];
            dados.push({
              el,
              numero: indice + 1,
              total: chunks.length,
              ativo: indice === ativo,
              puro: chunk.fromB >= chunk.toB,
              pulso: pulso === chunk.fromB,
              resolvendo:
                resolucao !== null && (resolucao.de === null || resolucao.de === chunk.fromB)
                  ? resolucao.tipo
                  : null,
            });
          });
          return dados;
        },
        write: (dados) => {
          for (const d of dados) {
            const botoes = d.el.querySelector<HTMLElement>(".cm-chunkButtons");
            if (botoes) {
              botoes.dataset.n = String(d.numero);
              botoes.dataset.total = String(d.total);
            }
            alternarAtributo(d.el, "ativo", d.ativo ? "true" : null);
            alternarAtributo(d.el, "puro", d.puro ? "true" : null);
            alternarAtributo(d.el, "pulso", d.pulso ? "true" : null);
            alternarAtributo(d.el, "resolvendo", d.resolvendo);
          }
        },
      });
    }
  },
);

function alternarAtributo(el: HTMLElement, nome: string, valor: string | null) {
  if (valor === null) {
    if (nome in el.dataset) delete el.dataset[nome];
  } else if (el.dataset[nome] !== valor) {
    el.dataset[nome] = valor;
  }
}

/** Visões com uma resolução em andamento: ignoram cliques repetidos. */
const emResolucao = new WeakSet<EditorView>();

function viva(visao: EditorView): boolean {
  return visao.dom.isConnected;
}

/**
 * Anima e depois aplica a decisão de um trecho (ou de todos, com `de` nulo,
 * pela função `aplicar`). Sem animação (movimento reduzido), aplica na hora.
 */
function resolverAnimado(
  visao: EditorView,
  tipo: TipoResolucao,
  de: number | null,
  aplicar: () => void,
): void {
  if (emResolucao.has(visao)) return;
  const atraso = atrasoDaResolucao();
  if (atraso === 0) {
    aplicar();
    return;
  }
  emResolucao.add(visao);
  visao.dispatch({ effects: definirResolucao.of({ de, tipo }) });
  window.setTimeout(() => {
    emResolucao.delete(visao);
    if (!viva(visao)) return;
    aplicar();
    try {
      visao.dispatch({ effects: definirResolucao.of(null) });
    } catch {
      // O diff foi encerrado e o editor já não aceita o efeito.
    }
  }, atraso);
}

/** Aceita ou recusa o trecho que começa em `de` (posição no texto novo), com animação. */
export function resolverTrecho(
  visao: EditorView,
  tipo: TipoResolucao,
  de: number,
): void {
  resolverAnimado(visao, tipo, de, () => {
    if (tipo === "aceitar") acceptChunk(visao, de);
    else rejectChunk(visao, de);
  });
}

/** Anima a decisão de todos os trechos e depois chama `aplicar` (aceitar ou recusar tudo). */
export function resolverTodosAnimado(
  visao: EditorView,
  tipo: TipoResolucao,
  aplicar: () => void,
): void {
  resolverAnimado(visao, tipo, null, aplicar);
}

/** Leva o editor ao trecho `indice`, o torna ativo e faz o bloco pulsar. */
export function irParaTrecho(visao: EditorView, indice: number): void {
  const chunk = trechosDe(visao.state)[indice];
  if (!chunk) return;
  const pos = Math.min(chunk.fromB, visao.state.doc.length);
  // O cursor não se move: levá-lo ao trecho mostraria o markdown cru da linha no live preview.
  visao.dispatch({
    effects: [
      definirAtivo.of(chunk.fromB),
      definirPulso.of(chunk.fromB),
      EditorView.scrollIntoView(pos, { y: "center" }),
    ],
  });
  window.setTimeout(() => {
    if (!viva(visao)) return;
    try {
      visao.dispatch({ effects: definirPulso.of(null) });
    } catch {
      // Diff encerrado.
    }
  }, DURACAO_PULSO_MS);
}

/** Vai ao trecho seguinte (+1) ou anterior (-1) ao ativo, dando a volta nas pontas. */
export function irParaVizinho(visao: EditorView, passo: 1 | -1): boolean {
  const total = trechosDe(visao.state).length;
  if (total === 0) return false;
  const atual = indiceAtivo(visao.state);
  irParaTrecho(visao, (atual + passo + total) % total);
  return true;
}

/** Aceita ou recusa o trecho ativo (atalhos Alt+A e Alt+R). */
function resolverAtivo(visao: EditorView, tipo: TipoResolucao): boolean {
  const chunks = trechosDe(visao.state);
  const indice = indiceAtivo(visao.state);
  if (indice < 0) return false;
  resolverTrecho(visao, tipo, chunks[indice].fromB);
  return true;
}

const atalhos = Prec.high(
  keymap.of([
    { key: "Alt-n", run: (v) => irParaVizinho(v, 1), preventDefault: true },
    { key: "Alt-p", run: (v) => irParaVizinho(v, -1), preventDefault: true },
    { key: "Alt-a", run: (v) => resolverAtivo(v, "aceitar"), preventDefault: true },
    { key: "Alt-r", run: (v) => resolverAtivo(v, "recusar"), preventDefault: true },
  ]),
);

/** Extensões dos blocos; entram no compartimento da proposta, junto do merge. */
export const extensaoBlocosProposta: Extension = [
  campoAtivo,
  campoPulso,
  campoResolucao,
  campoBlocos,
  sincronizarWidgets,
  atalhos,
];

const NS_SVG = "http://www.w3.org/2000/svg";

/** Ícone Lucide (traço 1.75) em SVG puro, para os botões dentro do CodeMirror. */
function criarIcone(caminhos: string[]): SVGElement {
  const svg = document.createElementNS(NS_SVG, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("fill", "none");
  svg.setAttribute("stroke", "currentColor");
  svg.setAttribute("stroke-width", "1.75");
  svg.setAttribute("stroke-linecap", "round");
  svg.setAttribute("stroke-linejoin", "round");
  svg.setAttribute("aria-hidden", "true");
  svg.setAttribute("class", "cm-aie-merge-icone");
  for (const d of caminhos) {
    const p = document.createElementNS(NS_SVG, "path");
    p.setAttribute("d", d);
    svg.appendChild(p);
  }
  return svg;
}

/**
 * Botões do merge no estilo do app: Recusar e Aceitar com ícone, acionáveis
 * por mouse e por teclado. A decisão passa por `resolverTrecho`, com animação.
 */
export function criarBotaoDoMerge(tipo: "reject" | "accept"): HTMLElement {
  const aceitar = tipo === "accept";
  const botao = document.createElement("button");
  botao.type = "button";
  botao.className = aceitar
    ? "botao botao-primario cm-aie-merge-botao cm-aie-merge-aceitar"
    : "botao cm-aie-merge-botao cm-aie-merge-recusar";
  botao.title = aceitar ? "Aceitar este trecho (Alt+A)" : "Recusar este trecho (Alt+R)";
  botao.append(
    criarIcone(aceitar ? ["M20 6 9 17l-5-5"] : ["M18 6 6 18", "m6 6 12 12"]),
    document.createTextNode(aceitar ? "Aceitar" : "Recusar"),
  );
  const executar = (e: Event) => {
    e.preventDefault();
    const widget = botao.closest<HTMLElement>(".cm-deletedChunk");
    const visao = EditorView.findFromDOM(botao.closest<HTMLElement>(".cm-editor") ?? botao);
    if (!widget || !visao) return;
    let pos: number;
    try {
      pos = visao.posAtDOM(widget);
    } catch {
      return;
    }
    const chunk = trechoEm(trechosDe(visao.state), pos);
    if (!chunk) return;
    resolverTrecho(visao, aceitar ? "aceitar" : "recusar", chunk.fromB);
  };
  // O CodeMirror espera a ação em mousedown; o clique sem mouse (Enter ou Espaço) chega com detail 0.
  botao.onmousedown = executar;
  botao.onclick = (e) => {
    if (e.detail === 0) executar(e);
  };
  return botao;
}
