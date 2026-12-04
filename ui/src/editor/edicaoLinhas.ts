import {
  EditorSelection,
  type ChangeSpec,
  type EditorState,
  type Line,
  type Transaction,
} from "@codemirror/state";

/** Comando de edição no formato de um StateCommand do CodeMirror. */
export type Comando = (alvo: {
  state: EditorState;
  dispatch: (tr: Transaction) => void;
}) => boolean;

/** Linhas tocadas pela seleção, sem repetição e sem a linha em que a seleção só encosta. */
function linhasTocadas(state: EditorState): Line[] {
  const vistas = new Set<number>();
  const linhas: Line[] = [];
  for (const faixa of state.selection.ranges) {
    const primeira = state.doc.lineAt(faixa.from);
    let ultima = state.doc.lineAt(faixa.to);
    if (!faixa.empty && ultima.number > primeira.number && faixa.to === ultima.from) {
      ultima = state.doc.line(ultima.number - 1);
    }
    for (let n = primeira.number; n <= ultima.number; n++) {
      if (!vistas.has(n)) {
        vistas.add(n);
        linhas.push(state.doc.line(n));
      }
    }
  }
  return linhas;
}

const REGEX_ITEM = /^(\s*)([-*+]|\d+[.)]) /;
const REGEX_LISTA = /^(\s*)[-*+] (?!\[[ xX]\] )/;
const REGEX_TAREFA = /^(\s*)[-*+] \[[ xX]\] /;
const REGEX_NUMERADO = /^(\s*)(\d+)([.)]) /;

/** Despacha uma lista de mudanças; a seleção acompanha o texto (cursor após o que foi inserido). */
function aplicar(
  state: EditorState,
  dispatch: (tr: Transaction) => void,
  mudancas: ChangeSpec[],
): boolean {
  if (mudancas.length === 0) return true;
  const conjunto = state.changes(mudancas);
  dispatch(
    state.update({
      changes: conjunto,
      selection: state.selection.map(conjunto, 1),
      scrollIntoView: true,
      userEvent: "input",
    }),
  );
  return true;
}

/** Acrescenta 2 espaços no começo das linhas tocadas. */
export const indentarLista: Comando = ({ state, dispatch }) => {
  const linhas = linhasTocadas(state);
  const mudancas: ChangeSpec[] = [];
  for (const linha of linhas) {
    // Linhas vazias não ganham espaços (evita espaço sobrando), salvo se for a única.
    if (linha.text === "" && linhas.length > 1) continue;
    mudancas.push({ from: linha.from, insert: "  " });
  }
  return aplicar(state, dispatch, mudancas);
};

/** Remove até 2 espaços (ou 1 tab) do começo das linhas tocadas. */
export const desindentarLista: Comando = ({ state, dispatch }) => {
  const mudancas: ChangeSpec[] = [];
  for (const linha of linhasTocadas(state)) {
    const achado = /^(\t| {1,2})/.exec(linha.text);
    if (!achado) continue;
    mudancas.push({ from: linha.from, to: linha.from + achado[0].length });
  }
  if (mudancas.length === 0) return true;
  dispatch(state.update({ changes: mudancas, scrollIntoView: true, userEvent: "delete" }));
  return true;
};

/** Largura do recuo, contando cada tab como 4 colunas. */
function larguraRecuo(recuo: string): number {
  let largura = 0;
  for (const c of recuo) largura += c === "\t" ? 4 : 1;
  return largura;
}

/** Expande, a partir do cursor, o bloco contíguo de itens (e de filhas por recuo). */
function blocoDoCursor(state: EditorState, linha: Line): Line[] | null {
  const pertence = (l: Line): boolean =>
    REGEX_ITEM.test(l.text) || (l.text.trim() !== "" && /^\s/.test(l.text));
  if (!REGEX_NUMERADO.test(linha.text) && !(pertence(linha) && /^\s/.test(linha.text))) {
    return null;
  }
  let ini = linha.number;
  while (ini > 1 && pertence(state.doc.line(ini - 1))) ini--;
  let fim = linha.number;
  while (fim < state.doc.lines && pertence(state.doc.line(fim + 1))) fim++;
  const linhas: Line[] = [];
  for (let n = ini; n <= fim; n++) linhas.push(state.doc.line(n));
  return linhas;
}

/** Renumera os itens "N. " ou "N) " em sequência, nível a nível. */
export const renumerarListaOrdenada: Comando = ({ state, dispatch }) => {
  const haSelecao = state.selection.ranges.some((f) => !f.empty);
  let linhas: Line[] | null;
  if (haSelecao) {
    linhas = linhasTocadas(state).sort((a, b) => a.number - b.number);
  } else {
    linhas = blocoDoCursor(state, state.doc.lineAt(state.selection.main.head));
  }
  if (!linhas) return true;

  const pilha: { recuo: number; proximo: number }[] = [];
  const mudancas: ChangeSpec[] = [];
  for (const linha of linhas) {
    if (linha.text.trim() === "") continue;
    const numerado = REGEX_NUMERADO.exec(linha.text);
    const recuoTexto = /^\s*/.exec(linha.text)?.[0] ?? "";
    const largura = larguraRecuo(recuoTexto);
    if (!numerado) {
      // Linha filha (recuada) só fecha as sublistas mais fundas; sem recuo quebra o bloco.
      if (largura === 0) pilha.length = 0;
      while (pilha.length > 0 && pilha[pilha.length - 1].recuo > largura) pilha.pop();
      continue;
    }
    while (pilha.length > 0 && pilha[pilha.length - 1].recuo > largura) pilha.pop();
    let nivel = pilha[pilha.length - 1];
    if (!nivel || nivel.recuo < largura) {
      nivel = { recuo: largura, proximo: Number(numerado[2]) };
      pilha.push(nivel);
    }
    const alvo = String(nivel.proximo);
    nivel.proximo++;
    if (alvo !== numerado[2]) {
      const de = linha.from + numerado[1].length;
      mudancas.push({ from: de, to: de + numerado[2].length, insert: alvo });
    }
  }
  if (mudancas.length === 0) return true;
  dispatch(state.update({ changes: mudancas, scrollIntoView: true, userEvent: "input" }));
  return true;
};

/** Cicla as linhas tocadas entre lista, tarefa e texto simples. */
export const ciclarListaEChecklist: Comando = ({ state, dispatch }) => {
  const linhas = linhasTocadas(state).filter((l) => l.text.trim() !== "");
  if (linhas.length === 0) return true;
  const mudancas: ChangeSpec[] = [];

  if (linhas.every((l) => REGEX_LISTA.test(l.text) && /^\s*- /.test(l.text))) {
    for (const linha of linhas) {
      const achado = REGEX_LISTA.exec(linha.text);
      if (!achado) continue;
      mudancas.push({
        from: linha.from,
        to: linha.from + achado[0].length,
        insert: achado[1] + "- [ ] ",
      });
    }
  } else if (linhas.every((l) => REGEX_TAREFA.test(l.text))) {
    for (const linha of linhas) {
      const achado = REGEX_TAREFA.exec(linha.text);
      if (!achado) continue;
      mudancas.push({ from: linha.from, to: linha.from + achado[0].length, insert: achado[1] });
    }
  } else {
    for (const linha of linhas) {
      const existente =
        REGEX_TAREFA.exec(linha.text) ??
        REGEX_LISTA.exec(linha.text) ??
        /^(\s*)\d+[.)] /.exec(linha.text);
      const recuo = existente ? existente[1] : (/^\s*/.exec(linha.text)?.[0] ?? "");
      const fim = existente ? existente[0].length : recuo.length;
      mudancas.push({ from: linha.from, to: linha.from + fim, insert: recuo + "- " });
    }
  }
  dispatch(state.update({ changes: mudancas, scrollIntoView: true, userEvent: "input" }));
  return true;
};

/** Move o bloco de linhas tocadas uma linha para baixo ou para cima. */
function trocarLinhas(direcao: 1 | -1): Comando {
  return ({ state, dispatch }) => {
    const linhas = linhasTocadas(state);
    if (linhas.length === 0) return true;
    const primeira = linhas.reduce((a, b) => (b.number < a.number ? b : a));
    const ultima = linhas.reduce((a, b) => (b.number > a.number ? b : a));
    const vizinha =
      direcao === 1
        ? ultima.number < state.doc.lines
          ? state.doc.line(ultima.number + 1)
          : null
        : primeira.number > 1
          ? state.doc.line(primeira.number - 1)
          : null;
    if (!vizinha) return true;

    const bloco = state.sliceDoc(primeira.from, ultima.to);
    const deslocamento = direcao === 1 ? vizinha.length + 1 : -(vizinha.length + 1);
    const mudanca =
      direcao === 1
        ? { from: primeira.from, to: vizinha.to, insert: vizinha.text + "\n" + bloco }
        : { from: vizinha.from, to: ultima.to, insert: bloco + "\n" + vizinha.text };

    const limitar = (pos: number): number => Math.min(Math.max(pos, primeira.from), ultima.to);
    const faixas = state.selection.ranges.map((f) =>
      EditorSelection.range(limitar(f.anchor) + deslocamento, limitar(f.head) + deslocamento),
    );
    dispatch(
      state.update({
        changes: mudanca,
        selection: EditorSelection.create(faixas, state.selection.mainIndex),
        scrollIntoView: true,
        userEvent: "move.line",
      }),
    );
    return true;
  };
}

export const trocarLinhaParaBaixo: Comando = trocarLinhas(1);
export const trocarLinhaParaCima: Comando = trocarLinhas(-1);
