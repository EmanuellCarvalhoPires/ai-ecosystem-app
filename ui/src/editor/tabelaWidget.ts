import { redo, undo } from "@codemirror/commands";
import { EditorView, WidgetType } from "@codemirror/view";
import { criarIconeGrade, criarIconeMais } from "./iconesWidget";
import {
  acrescentarColuna,
  alinhamentoDaCelula,
  converterSimples,
  linhaVazia,
  normalizarCelula,
  substituirCelula,
} from "./tabelaMarkdown";
import type { Segmento, TabelaAnalisada } from "./tabelaMarkdown";

/*
 * Widget da tabela renderizada do live preview. A tabela fica sempre
 * renderizada (como no Obsidian): clicar numa célula a edita no lugar, mostrando
 * só o Markdown dessa célula; arrastar de uma célula a outra seleciona um
 * retângulo de células (Delete limpa, Ctrl+C/Ctrl+X copiam). Cada digitação vai
 * direto ao documento, trocando apenas a linha da tabela que mudou.
 */

/** Seletor do wikilink que o handler de clique de wikilinks.ts abre. */
export const SELETOR_WIKILINK = ".cm-aie-wikilink[data-alvo]";

/** Altura estimada de uma linha da tabela renderizada, em px. */
const ALTURA_LINHA_TABELA = 32;

const CLASSE_WIDGET = "cm-aie-tabela-widget";
const CLASSE_EDICAO = "cm-aie-tabela-celula-edicao";
const CLASSE_SELECAO = "cm-aie-tabela-sel";

interface Posicao {
  l: number;
  c: number;
}

interface Faixa {
  de: Posicao;
  ate: Posicao;
}

interface Estado {
  widget: TabelaWidget;
  view: EditorView;
  elementoTabela: HTMLTableElement;
  edicao: HTMLTableCellElement | null;
  selecao: Faixa | null;
  /** Célula onde o botão do mouse foi apertado (arraste em andamento). */
  ancora: HTMLTableCellElement | null;
  /** O arraste dentro da célula em edição é do navegador; senão, nosso. */
  arrasteManual: boolean;
}

const estados = new WeakMap<HTMLElement, Estado>();

/** true enquanto o widget grava no documento: a célula em edição não é reescrita. */
let emitindo = false;

/* ---------- Renderização ---------- */

/** Diz se o destino de um link pode virar `href` (só esquemas seguros). */
function destinoSeguro(destino: string): boolean {
  return /^(https?:\/\/|mailto:)/i.test(destino);
}

/** Cria o elemento de um segmento do inline simples (só createElement e textContent). */
function elementoDoSegmento(segmento: Segmento): Node {
  switch (segmento.tipo) {
    case "texto":
      return document.createTextNode(segmento.texto);
    case "negrito":
    case "italico":
    case "codigo":
    case "tachado": {
      const nome = { negrito: "strong", italico: "em", codigo: "code", tachado: "s" }[segmento.tipo];
      const elemento = document.createElement(nome);
      elemento.textContent = segmento.texto;
      return elemento;
    }
    case "link": {
      const destino = segmento.destino ?? "";
      if (!destinoSeguro(destino)) return document.createTextNode(segmento.texto);
      const ancora = document.createElement("a");
      ancora.className = "cm-aie-tabela-link";
      ancora.href = destino;
      ancora.title = destino;
      ancora.rel = "noopener noreferrer";
      ancora.textContent = segmento.texto;
      return ancora;
    }
    case "wikilink": {
      // Mesmo contrato do live preview: o handler de wikilinks.ts procura
      // ".cm-aie-wikilink[data-alvo]" no mousedown e chama aoAbrirLink.
      const vinculo = document.createElement("span");
      vinculo.className = "cm-aie-wikilink";
      vinculo.setAttribute("data-alvo", segmento.destino ?? segmento.texto);
      vinculo.textContent = segmento.texto;
      return vinculo;
    }
  }
}

/** Pinta o inline simples do texto bruto na célula (fora da edição). */
function pintar(celula: HTMLTableCellElement, bruto: string): void {
  celula.dataset.bruto = bruto;
  celula.replaceChildren();
  for (const segmento of converterSimples(bruto)) celula.appendChild(elementoDoSegmento(segmento));
}

function criarCelula(
  nome: "th" | "td",
  bruto: string,
  tabela: TabelaAnalisada,
  coluna: number,
): HTMLTableCellElement {
  const celula = document.createElement(nome);
  aplicarAlinhamento(celula, tabela, coluna);
  pintar(celula, bruto);
  return celula;
}

function aplicarAlinhamento(celula: HTMLElement, tabela: TabelaAnalisada, coluna: number): void {
  // Só os valores fixos left/center/right chegam aqui.
  celula.style.textAlign = alinhamentoDaCelula(tabela, coluna) ?? "";
}

function brutoDa(tabela: TabelaAnalisada, l: number, c: number): string {
  return (l === 0 ? tabela.cabecalho[c] : tabela.linhas[l - 1]?.[c]) ?? "";
}

/* ---------- Células e posições ---------- */

function todasAsCelulas(estado: Estado): HTMLTableCellElement[][] {
  return Array.from(estado.elementoTabela.rows).map((linha) => Array.from(linha.cells));
}

function celulaEm(estado: Estado, l: number, c: number): HTMLTableCellElement | null {
  return estado.elementoTabela.rows[l]?.cells[c] ?? null;
}

function posicaoDa(celula: HTMLTableCellElement): Posicao {
  const linha = celula.parentElement as HTMLTableRowElement;
  return { l: linha.rowIndex, c: celula.cellIndex };
}

function celulaDoAlvo(estado: Estado, alvo: EventTarget | null): HTMLTableCellElement | null {
  if (!(alvo instanceof Element)) return null;
  const celula = alvo.closest("td, th");
  return celula instanceof HTMLTableCellElement && estado.elementoTabela.contains(celula) ? celula : null;
}

function editavel(view: EditorView): boolean {
  return view.state.facet(EditorView.editable) && !view.state.readOnly;
}

/* ---------- Gravação no documento ---------- */

interface Alteracao extends Posicao {
  texto: string;
}

/**
 * Grava as células no documento, trocando só as linhas da tabela que mudaram
 * (tudo numa transação). Devolve false se o documento já não bate com o widget.
 */
function aplicar(estado: Estado, alteracoes: Alteracao[]): boolean {
  const { view, widget } = estado;
  const { tabela } = widget;
  const doc = view.state.doc;
  if (widget.de > doc.length) return false;
  const primeira = doc.lineAt(widget.de);
  const porLinha = new Map<number, Alteracao[]>();
  for (const alteracao of alteracoes) {
    if (normalizarCelula(alteracao.texto).trim() === brutoDa(tabela, alteracao.l, alteracao.c)) continue;
    const lista = porLinha.get(alteracao.l) ?? [];
    lista.push(alteracao);
    porLinha.set(alteracao.l, lista);
  }
  const mudancas: { from: number; to: number; insert: string }[] = [];
  for (const [l, lista] of porLinha) {
    const numero = primeira.number + (l === 0 ? 0 : l + 1);
    if (numero > doc.lines) return false;
    const linha = doc.line(numero);
    let texto = linha.text;
    for (const alteracao of lista) texto = substituirCelula(texto, alteracao.c, alteracao.texto, tabela.colunas);
    if (texto !== linha.text) mudancas.push({ from: linha.from, to: linha.to, insert: texto });
  }
  if (mudancas.length === 0) return true;
  emitindo = true;
  try {
    view.dispatch({ changes: mudancas, userEvent: "input.tabela" });
  } finally {
    emitindo = false;
  }
  view.requestMeasure();
  return true;
}

/** Acrescenta uma linha vazia no fim da tabela e devolve o índice da nova linha. */
function adicionarLinha(estado: Estado): number | null {
  const { view, widget } = estado;
  const doc = view.state.doc;
  if (widget.de > doc.length) return null;
  const numero = doc.lineAt(widget.de).number + 1 + widget.tabela.linhas.length;
  if (numero > doc.lines) return null;
  const ultima = doc.line(numero);
  view.dispatch({
    changes: { from: ultima.to, insert: `\n${linhaVazia(widget.tabela.colunas)}` },
    userEvent: "input.tabela",
  });
  return widget.tabela.linhas.length + 1;
}

/**
 * Acrescenta uma coluna no fim de todas as linhas da tabela (numa transação) e
 * devolve o índice da nova coluna.
 */
function adicionarColuna(estado: Estado): number | null {
  const { view, widget } = estado;
  const doc = view.state.doc;
  if (widget.de > doc.length) return null;
  const primeira = doc.lineAt(widget.de).number;
  const total = widget.tabela.linhas.length + 2;
  if (primeira + total - 1 > doc.lines) return null;
  const linhas = Array.from({ length: total }, (_, i) => doc.line(primeira + i));
  const novas = acrescentarColuna(
    linhas.map((l) => l.text),
    widget.tabela.colunas,
  );
  view.dispatch({
    changes: linhas.map((l, i) => ({ from: l.from, to: l.to, insert: novas[i] })),
    userEvent: "input.tabela",
  });
  return widget.tabela.colunas;
}

/** Botão "+" (ícone Lucide) que acrescenta uma linha ou uma coluna. */
function criarBotaoAcrescentar(classe: string, rotulo: string, aoClicar: () => void): HTMLButtonElement {
  const botao = document.createElement("button");
  botao.type = "button";
  botao.className = `cm-aie-tabela-add ${classe}`;
  botao.title = rotulo;
  botao.setAttribute("aria-label", rotulo);
  botao.appendChild(criarIconeMais());
  botao.addEventListener("click", (evento) => {
    evento.preventDefault();
    aoClicar();
  });
  return botao;
}

/* ---------- Edição de uma célula ---------- */

function cursorNaCelula(celula: HTMLElement, noFim: boolean): void {
  const selecao = celula.ownerDocument.getSelection();
  if (!selecao) return;
  const faixa = celula.ownerDocument.createRange();
  faixa.selectNodeContents(celula);
  faixa.collapse(!noFim);
  selecao.removeAllRanges();
  selecao.addRange(faixa);
}

interface PosicaoDoPonto {
  offsetNode: Node;
  offset: number;
}

/** Ponto de texto sob (x, y), pelas duas APIs que os navegadores oferecem. */
function pontoDeTexto(doc: Document, x: number, y: number): PosicaoDoPonto | null {
  const comPosicao = doc as Document & {
    caretPositionFromPoint?: (x: number, y: number) => PosicaoDoPonto | null;
  };
  if (comPosicao.caretPositionFromPoint) return comPosicao.caretPositionFromPoint(x, y);
  const faixa = doc.caretRangeFromPoint?.(x, y);
  return faixa ? { offsetNode: faixa.startContainer, offset: faixa.startOffset } : null;
}

function cursorNoPonto(celula: HTMLElement, x: number, y: number): void {
  const doc = celula.ownerDocument;
  const ponto = pontoDeTexto(doc, x, y);
  const selecao = doc.getSelection();
  if (!selecao) return;
  if (!ponto || !celula.contains(ponto.offsetNode)) {
    cursorNaCelula(celula, true);
    return;
  }
  const faixa = doc.createRange();
  faixa.setStart(ponto.offsetNode, ponto.offset);
  faixa.collapse(true);
  selecao.removeAllRanges();
  selecao.addRange(faixa);
}

/** Posição do cursor dentro do texto da célula, ou null se há texto selecionado. */
function deslocamentoDoCursor(celula: HTMLElement): number | null {
  const selecao = celula.ownerDocument.getSelection();
  if (!selecao || selecao.rangeCount === 0 || !selecao.isCollapsed) return null;
  if (!selecao.focusNode || !celula.contains(selecao.focusNode)) return null;
  const faixa = celula.ownerDocument.createRange();
  faixa.selectNodeContents(celula);
  faixa.setEnd(selecao.focusNode, selecao.focusOffset);
  return faixa.toString().length;
}

function entrarEdicao(estado: Estado, celula: HTMLTableCellElement): boolean {
  if (estado.edicao === celula) return true;
  if (!editavel(estado.view)) return false;
  sairEdicao(estado);
  limparSelecao(estado);
  estado.edicao = celula;
  celula.classList.add(CLASSE_EDICAO);
  try {
    celula.contentEditable = "plaintext-only";
  } catch {
    celula.contentEditable = "true";
  }
  celula.textContent = celula.dataset.bruto ?? "";
  celula.focus({ preventScroll: true });
  return true;
}

function sairEdicao(estado: Estado): void {
  const celula = estado.edicao;
  if (!celula) return;
  estado.edicao = null;
  celula.classList.remove(CLASSE_EDICAO);
  celula.removeAttribute("contenteditable");
  pintar(celula, celula.dataset.bruto ?? "");
}

function editarCelula(estado: Estado, l: number, c: number, noFim: boolean): boolean {
  const celula = celulaEm(estado, l, c);
  if (!celula || !entrarEdicao(estado, celula)) return false;
  cursorNaCelula(celula, noFim);
  return true;
}

/** Texto da célula em edição vai para o documento. */
function gravarEdicao(estado: Estado): void {
  const celula = estado.edicao;
  if (!celula) return;
  const { l, c } = posicaoDa(celula);
  const texto = celula.textContent ?? "";
  if (!aplicar(estado, [{ l, c, texto }])) return;
  celula.dataset.bruto = normalizarCelula(texto).trim();
}

/** Tira o foco da tabela e devolve o cursor ao texto, antes ou depois dela. */
function sairParaEditor(estado: Estado, depois: boolean): void {
  const { view, widget } = estado;
  sairEdicao(estado);
  limparSelecao(estado);
  const doc = view.state.doc;
  const ultimaLinha = Math.min(doc.lines, doc.lineAt(widget.de).number + 1 + widget.tabela.linhas.length);
  const fimDaTabela = doc.line(ultimaLinha).to;
  if (depois) {
    if (fimDaTabela >= doc.length) {
      view.dispatch({ changes: { from: doc.length, insert: "\n" }, selection: { anchor: doc.length + 1 } });
    } else {
      view.dispatch({ selection: { anchor: fimDaTabela + 1 }, scrollIntoView: true });
    }
  } else if (widget.de === 0) {
    view.dispatch({ changes: { from: 0, insert: "\n" }, selection: { anchor: 0 } });
  } else {
    view.dispatch({ selection: { anchor: widget.de - 1 }, scrollIntoView: true });
  }
  view.focus();
}

/** Vai para a célula vizinha (delta de linha/coluna), saindo da tabela nas bordas. */
function vizinha(estado: Estado, de: Posicao, dl: number, dc: number, noFim: boolean): void {
  const { tabela } = estado.widget;
  const totalLinhas = tabela.linhas.length + 1;
  let l = de.l + dl;
  let c = de.c + dc;
  if (c < 0) {
    c = tabela.colunas - 1;
    l -= 1;
  } else if (c >= tabela.colunas) {
    c = 0;
    l += 1;
  }
  if (l < 0) {
    sairParaEditor(estado, false);
    return;
  }
  if (l >= totalLinhas) {
    sairParaEditor(estado, true);
    return;
  }
  editarCelula(estado, l, c, noFim);
}

/** Enter/Tab na última linha: cria uma linha nova e edita a célula dela. */
function irOuCriarLinha(estado: Estado, de: Posicao, dl: number, dc: number): void {
  const { tabela } = estado.widget;
  const ultimaLinha = tabela.linhas.length;
  const passaDoFim =
    (dl > 0 && de.l >= ultimaLinha) || (dc > 0 && de.l >= ultimaLinha && de.c >= tabela.colunas - 1);
  if (!passaDoFim || !editavel(estado.view)) {
    vizinha(estado, de, dl, dc, false);
    return;
  }
  const nova = adicionarLinha(estado);
  if (nova === null) return;
  const { de: inicio } = estado.widget;
  focarCelula(estado.view, inicio, nova, dl > 0 ? de.c : 0);
}

/** Procura o widget da tabela que começa em `de` e põe a célula (l, c) em edição. */
export function focarCelula(view: EditorView, de: number, l: number, c: number, noFim = false): boolean {
  for (const elemento of Array.from(view.dom.querySelectorAll<HTMLElement>(`.${CLASSE_WIDGET}`))) {
    const estado = estados.get(elemento);
    if (estado?.widget.de === de) return editarCelula(estado, l, c, noFim);
  }
  return false;
}

/* ---------- Seleção de células ---------- */

function limparSelecao(estado: Estado): void {
  if (!estado.selecao) return;
  estado.selecao = null;
  for (const linha of todasAsCelulas(estado)) {
    for (const celula of linha) {
      celula.classList.remove(
        CLASSE_SELECAO,
        `${CLASSE_SELECAO}-topo`,
        `${CLASSE_SELECAO}-base`,
        `${CLASSE_SELECAO}-esq`,
        `${CLASSE_SELECAO}-dir`,
      );
    }
  }
}

function selecionarFaixa(estado: Estado, a: Posicao, b: Posicao): void {
  limparSelecao(estado);
  const l1 = Math.min(a.l, b.l);
  const l2 = Math.max(a.l, b.l);
  const c1 = Math.min(a.c, b.c);
  const c2 = Math.max(a.c, b.c);
  estado.selecao = { de: { l: l1, c: c1 }, ate: { l: l2, c: c2 } };
  todasAsCelulas(estado).forEach((linha, l) => {
    linha.forEach((celula, c) => {
      if (l < l1 || l > l2 || c < c1 || c > c2) return;
      celula.classList.add(CLASSE_SELECAO);
      if (l === l1) celula.classList.add(`${CLASSE_SELECAO}-topo`);
      if (l === l2) celula.classList.add(`${CLASSE_SELECAO}-base`);
      if (c === c1) celula.classList.add(`${CLASSE_SELECAO}-esq`);
      if (c === c2) celula.classList.add(`${CLASSE_SELECAO}-dir`);
    });
  });
}

/** Passa a selecionar o retângulo de células `a`..`b` e tira o cursor das células. */
function iniciarFaixa(estado: Estado, envoltorio: HTMLElement, a: Posicao, b: Posicao): void {
  sairEdicao(estado);
  selecionarFaixa(estado, a, b);
  envoltorio.ownerDocument.getSelection()?.removeAllRanges();
  envoltorio.focus({ preventScroll: true });
}

function celulasDaSelecao(estado: Estado): Posicao[] {
  const faixa = estado.selecao;
  if (!faixa) return [];
  const lista: Posicao[] = [];
  for (let l = faixa.de.l; l <= faixa.ate.l; l++) {
    for (let c = faixa.de.c; c <= faixa.ate.c; c++) lista.push({ l, c });
  }
  return lista;
}

function textoDaSelecao(estado: Estado): string {
  const faixa = estado.selecao;
  if (!faixa) return "";
  const linhas: string[] = [];
  for (let l = faixa.de.l; l <= faixa.ate.l; l++) {
    const colunas: string[] = [];
    for (let c = faixa.de.c; c <= faixa.ate.c; c++) colunas.push(celulaEm(estado, l, c)?.textContent ?? "");
    linhas.push(colunas.join("\t"));
  }
  return linhas.join("\n");
}

function limparCelulasSelecionadas(estado: Estado): void {
  aplicar(
    estado,
    celulasDaSelecao(estado).map((posicao) => ({ ...posicao, texto: "" })),
  );
}

/** A faixa selecionada cobre todas as células, do cabeçalho à última linha. */
function selecaoEhTabelaInteira(estado: Estado): boolean {
  const faixa = estado.selecao;
  if (!faixa) return false;
  const { tabela } = estado.widget;
  return (
    faixa.de.l === 0 &&
    faixa.de.c === 0 &&
    faixa.ate.l === tabela.linhas.length &&
    faixa.ate.c === tabela.colunas - 1
  );
}

/** Remove a tabela inteira do documento (uma transação, que o desfazer devolve). */
function excluirTabela(estado: Estado): void {
  const { view, widget } = estado;
  const doc = view.state.doc;
  if (widget.de > doc.length) return;
  const primeira = doc.lineAt(widget.de);
  const ultima = doc.line(Math.min(doc.lines, primeira.number + 1 + widget.tabela.linhas.length));
  let de = primeira.from;
  let ate = ultima.to;
  // Leva junto uma quebra de linha, para não sobrar uma linha vazia no lugar.
  if (ate < doc.length) ate += 1;
  else if (de > 0) de -= 1;
  const tamanhoFinal = doc.length - (ate - de);
  view.dispatch({
    changes: { from: de, to: ate },
    selection: { anchor: Math.min(de, tamanhoFinal) },
    userEvent: "delete.tabela",
    scrollIntoView: true,
  });
  view.focus();
}

function teclaDaFaixa(estado: Estado, evento: KeyboardEvent): void {
  const comando = evento.ctrlKey || evento.metaKey;
  const tecla = evento.key.toLowerCase();
  if (comando && (tecla === "c" || tecla === "x")) {
    evento.preventDefault();
    const texto = textoDaSelecao(estado);
    void navigator.clipboard?.writeText(texto).catch(() => undefined);
    if (tecla === "x" && editavel(estado.view)) limparCelulasSelecionadas(estado);
    return;
  }
  if (comando && tecla === "z") {
    evento.preventDefault();
    if (evento.shiftKey) redo(estado.view);
    else undo(estado.view);
    return;
  }
  if (comando && tecla === "y") {
    evento.preventDefault();
    redo(estado.view);
    return;
  }
  // Com a tabela inteira selecionada, "apagar para trás" remove a tabela; Delete só limpa as células.
  if (tecla === "backspace" && selecaoEhTabelaInteira(estado)) {
    evento.preventDefault();
    if (editavel(estado.view)) excluirTabela(estado);
    return;
  }
  if (tecla === "delete" || tecla === "backspace") {
    evento.preventDefault();
    if (editavel(estado.view)) limparCelulasSelecionadas(estado);
    return;
  }
  if (tecla === "escape") {
    evento.preventDefault();
    limparSelecao(estado);
    estado.view.focus();
    return;
  }
  if (tecla === "enter" || tecla === "f2") {
    evento.preventDefault();
    const inicio = estado.selecao?.de;
    if (inicio) editarCelula(estado, inicio.l, inicio.c, true);
  }
}

/* ---------- Teclado na célula em edição ---------- */

function teclaDaEdicao(estado: Estado, celula: HTMLTableCellElement, evento: KeyboardEvent): void {
  if (evento.isComposing) return;
  const comando = evento.ctrlKey || evento.metaKey;
  const tecla = evento.key;
  const de = posicaoDa(celula);

  if (comando && tecla.toLowerCase() === "z") {
    evento.preventDefault();
    if (evento.shiftKey) redo(estado.view);
    else undo(estado.view);
    return;
  }
  if (comando && tecla.toLowerCase() === "y") {
    evento.preventDefault();
    redo(estado.view);
    return;
  }
  if (comando || evento.altKey) return;

  switch (tecla) {
    case "Enter":
      evento.preventDefault();
      if (evento.shiftKey) vizinha(estado, de, -1, 0, false);
      else irOuCriarLinha(estado, de, 1, 0);
      return;
    case "Tab":
      evento.preventDefault();
      if (evento.shiftKey) vizinha(estado, de, 0, -1, true);
      else irOuCriarLinha(estado, de, 0, 1);
      return;
    case "Escape":
      evento.preventDefault();
      sairEdicao(estado);
      estado.view.focus();
      return;
    default:
      break;
  }

  if (evento.shiftKey) return;
  const deslocamento = deslocamentoDoCursor(celula);
  if (deslocamento === null) return;
  const tamanho = (celula.textContent ?? "").length;
  if (tecla === "ArrowUp" && deslocamento === 0) {
    evento.preventDefault();
    vizinha(estado, de, -1, 0, false);
  } else if (tecla === "ArrowDown" && deslocamento === tamanho) {
    evento.preventDefault();
    vizinha(estado, de, 1, 0, false);
  } else if (tecla === "ArrowLeft" && deslocamento === 0) {
    evento.preventDefault();
    vizinha(estado, de, 0, -1, true);
  } else if (tecla === "ArrowRight" && deslocamento === tamanho) {
    evento.preventDefault();
    vizinha(estado, de, 0, 1, false);
  }
}

/* ---------- Widget ---------- */

/**
 * Tabela Markdown renderizada como <table> (bloco que substitui o texto bruto).
 *
 * Os ouvintes ficam no DOM do próprio widget e somem com ele. O mousedown em
 * wikilink não é tratado aqui: o handler de wikilinks.ts (EditorView.domEventHandlers)
 * abre a nota. O clique em <a> tem o padrão cancelado: navegar mudaria a página
 * do próprio webview do app.
 */
export class TabelaWidget extends WidgetType {
  constructor(
    readonly textoBruto: string,
    readonly de: number,
    readonly tabela: TabelaAnalisada,
  ) {
    super();
  }

  eq(outro: TabelaWidget): boolean {
    return outro.textoBruto === this.textoBruto && outro.de === this.de;
  }

  get estimatedHeight(): number {
    return (this.tabela.linhas.length + 1) * ALTURA_LINHA_TABELA;
  }

  toDOM(view: EditorView): HTMLElement {
    const { tabela } = this;
    const envoltorio = document.createElement("div");
    envoltorio.className = CLASSE_WIDGET;
    envoltorio.tabIndex = -1;
    const elementoTabela = document.createElement("table");
    elementoTabela.className = "cm-aie-tabela-render";

    const cabeca = document.createElement("thead");
    const linhaCabeca = document.createElement("tr");
    tabela.cabecalho.forEach((texto, coluna) => {
      linhaCabeca.appendChild(criarCelula("th", texto, tabela, coluna));
    });
    cabeca.appendChild(linhaCabeca);
    elementoTabela.appendChild(cabeca);

    const corpo = document.createElement("tbody");
    for (const linha of tabela.linhas) {
      const elementoLinha = document.createElement("tr");
      linha.forEach((texto, coluna) => {
        elementoLinha.appendChild(criarCelula("td", texto, tabela, coluna));
      });
      corpo.appendChild(elementoLinha);
    }
    elementoTabela.appendChild(corpo);
    // Tabela e botões de acrescentar ficam numa grade: coluna à direita, linha embaixo.
    const conjunto = document.createElement("div");
    conjunto.className = "cm-aie-tabela-conj";
    conjunto.appendChild(elementoTabela);
    envoltorio.appendChild(conjunto);

    // Canto superior esquerdo: um clique seleciona a tabela inteira.
    const canto = document.createElement("button");
    canto.type = "button";
    canto.className = "cm-aie-tabela-canto";
    canto.title = "Selecionar a tabela";
    canto.setAttribute("aria-label", "Selecionar a tabela");
    canto.appendChild(criarIconeGrade());
    envoltorio.appendChild(canto);

    const estado: Estado = {
      widget: this,
      view,
      elementoTabela,
      edicao: null,
      selecao: null,
      ancora: null,
      arrasteManual: false,
    };
    estados.set(envoltorio, estado);
    ligarOuvintes(envoltorio, estado);
    canto.addEventListener("click", (evento) => {
      evento.preventDefault();
      const ultima = estado.widget.tabela.linhas.length;
      iniciarFaixa(estado, envoltorio, { l: 0, c: 0 }, { l: ultima, c: estado.widget.tabela.colunas - 1 });
    });
    if (editavel(view)) {
      conjunto.appendChild(
        criarBotaoAcrescentar("cm-aie-tabela-add-coluna", "Adicionar coluna", () => {
          const nova = adicionarColuna(estado);
          if (nova !== null) focarCelula(estado.view, estado.widget.de, 0, nova);
        }),
      );
      conjunto.appendChild(
        criarBotaoAcrescentar("cm-aie-tabela-add-linha", "Adicionar linha", () => {
          const nova = adicionarLinha(estado);
          if (nova !== null) focarCelula(estado.view, estado.widget.de, nova, 0);
        }),
      );
    }
    return envoltorio;
  }

  /**
   * O documento mudou (digitação na própria tabela, desfazer, edição fora dela):
   * reaproveita o DOM, mantendo a célula em edição e o cursor. Se o formato da
   * tabela mudou, devolve false e o editor recria o widget.
   */
  updateDOM(dom: HTMLElement, view: EditorView): boolean {
    const estado = estados.get(dom);
    if (!estado) return false;
    const antiga = estado.widget.tabela;
    if (antiga.colunas !== this.tabela.colunas || antiga.linhas.length !== this.tabela.linhas.length) {
      return false;
    }
    estado.widget = this;
    estado.view = view;
    todasAsCelulas(estado).forEach((linha, l) => {
      linha.forEach((celula, c) => {
        aplicarAlinhamento(celula, this.tabela, c);
        const bruto = brutoDa(this.tabela, l, c);
        if (celula === estado.edicao) {
          const atual = normalizarCelula(celula.textContent ?? "").trim();
          if (!emitindo && atual !== bruto) celula.textContent = bruto;
          celula.dataset.bruto = bruto;
        } else if (celula.dataset.bruto !== bruto) {
          pintar(celula, bruto);
        }
      });
    });
    return true;
  }

  /**
   * false (o editor processa) só para o mousedown do botão principal sobre um
   * wikilink, que o handler de wikilinks.ts trata. Os demais eventos o editor
   * ignora: o widget cuida do próprio mouse e teclado, e nada disso deve mover
   * a seleção do editor.
   */
  ignoreEvent(evento: Event): boolean {
    if (evento.type !== "mousedown" || !(evento instanceof MouseEvent) || evento.button !== 0) {
      return true;
    }
    const alvo = evento.target;
    return !(alvo instanceof Element && alvo.closest(SELETOR_WIKILINK));
  }
}

function ligarOuvintes(envoltorio: HTMLElement, estado: Estado): void {
  const doc = envoltorio.ownerDocument;

  const aoMover = (evento: MouseEvent): void => {
    const ancora = estado.ancora;
    if (!ancora) return;
    if ((evento.buttons & 1) === 0) {
      aoSoltar();
      return;
    }
    const sobre = doc.elementFromPoint(evento.clientX, evento.clientY);
    const celula = celulaDoAlvo(estado, sobre);
    if (celula && celula !== ancora) {
      iniciarFaixa(estado, envoltorio, posicaoDa(ancora), posicaoDa(celula));
      return;
    }
    if (estado.selecao && celula) {
      selecionarFaixa(estado, posicaoDa(ancora), posicaoDa(celula));
      return;
    }
    if (estado.arrasteManual && estado.edicao === ancora && !estado.selecao) {
      const ponto = pontoDeTexto(doc, evento.clientX, evento.clientY);
      if (ponto && ancora.contains(ponto.offsetNode)) {
        doc.getSelection()?.extend(ponto.offsetNode, ponto.offset);
      }
    }
  };

  const aoSoltar = (): void => {
    estado.ancora = null;
    doc.removeEventListener("mousemove", aoMover);
    doc.removeEventListener("mouseup", aoSoltar);
  };

  envoltorio.addEventListener("mousedown", (evento) => {
    if (evento.button !== 0) return;
    const alvo = evento.target;
    if (alvo instanceof Element && alvo.closest(SELETOR_WIKILINK)) return;
    const celula = celulaDoAlvo(estado, alvo);
    if (!celula) {
      // Fora das células (margem do bloco): só devolve o foco ao editor.
      evento.preventDefault();
      sairEdicao(estado);
      limparSelecao(estado);
      estado.view.focus();
      return;
    }
    if (celula === estado.edicao) {
      // O navegador cuida do cursor e da seleção de texto dentro da célula.
      estado.arrasteManual = false;
    } else {
      evento.preventDefault();
      if (!entrarEdicao(estado, celula)) {
        // Somente leitura: sem edição, só devolve o foco ao editor.
        estado.view.focus();
        return;
      }
      cursorNoPonto(celula, evento.clientX, evento.clientY);
      estado.arrasteManual = true;
    }
    estado.ancora = celula;
    doc.addEventListener("mousemove", aoMover);
    doc.addEventListener("mouseup", aoSoltar);
  });

  envoltorio.addEventListener("click", (evento) => {
    const alvo = evento.target;
    if (alvo instanceof Element && alvo.closest("a")) evento.preventDefault();
  });

  envoltorio.addEventListener("input", (evento) => {
    if (evento.target === estado.edicao) gravarEdicao(estado);
  });

  envoltorio.addEventListener("beforeinput", (evento) => {
    // Quebra de linha não existe dentro de uma célula.
    if (evento.inputType === "insertParagraph" || evento.inputType === "insertLineBreak") {
      evento.preventDefault();
    }
  });

  envoltorio.addEventListener("keydown", (evento) => {
    const edicao = estado.edicao;
    if (edicao && evento.target === edicao) {
      teclaDaEdicao(estado, edicao, evento);
    } else if (estado.selecao && evento.target === envoltorio) {
      teclaDaFaixa(estado, evento);
    }
  });

  envoltorio.addEventListener("focusout", () => {
    // Depois que o foco assentar: se ele saiu da tabela (e não só de uma célula
    // para outra), encerra a edição e a seleção de células.
    setTimeout(() => {
      if (envoltorio.contains(doc.activeElement) || estado.ancora) return;
      sairEdicao(estado);
      limparSelecao(estado);
    }, 0);
  });
}
