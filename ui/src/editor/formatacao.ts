import {
  EditorSelection,
  type ChangeSpec,
  type EditorState,
  type Line,
  type Transaction,
} from "@codemirror/state";
import type { EditorView, KeyBinding } from "@codemirror/view";
import { gerarTabela } from "./tabelaMarkdown";

/** Comando de edição no formato de um StateCommand do CodeMirror. */
export type Comando = (alvo: {
  state: EditorState;
  dispatch: (tr: Transaction) => void;
}) => boolean;

/** Conta quantos asteriscos seguidos há a partir de `pos`, andando para a frente. */
function asteriscosAdiante(texto: string, pos: number): number {
  let n = 0;
  while (texto[pos + n] === "*") n++;
  return n;
}

/** Conta quantos asteriscos seguidos há logo antes de `pos`, andando para trás. */
function asteriscosAtras(texto: string, pos: number): number {
  let n = 0;
  while (pos - n - 1 >= 0 && texto[pos - n - 1] === "*") n++;
  return n;
}

/**
 * Diz se há um envoltório da marca logo FORA do trecho [de, ate].
 * Para o itálico, só conta se as sequências de asteriscos das pontas forem ímpares
 * (assim "**a**" não conta como itálico, mas "***a***" conta).
 */
function envolvidoPorFora(texto: string, de: number, ate: number, marca: string): boolean {
  if (marca === "*") {
    const antes = asteriscosAtras(texto, de);
    const depois = asteriscosAdiante(texto, ate);
    return Math.min(antes, depois) % 2 === 1;
  }
  const m = marca.length;
  return (
    de - m >= 0 &&
    texto.slice(de - m, de) === marca &&
    texto.slice(ate, ate + m) === marca
  );
}

/** Diz se o próprio trecho selecionado já começa e termina com a marca. */
function envolvidoPorDentro(trecho: string, marca: string): boolean {
  const m = marca.length;
  if (trecho.length < 2 * m) return false;
  if (marca === "*") {
    const inicio = asteriscosAdiante(trecho, 0);
    const fim = asteriscosAtras(trecho, trecho.length);
    // Os asteriscos das pontas não podem cobrir o trecho inteiro.
    if (inicio >= trecho.length) return false;
    return Math.min(inicio, fim) % 2 === 1;
  }
  return trecho.startsWith(marca) && trecho.endsWith(marca);
}

/** Liga ou desliga a marca (negrito, itálico, tachado, destaque, código) em cada faixa. */
export function alternarEnvolver(marca: string): Comando {
  const m = marca.length;
  return ({ state, dispatch }) => {
    const texto = state.doc.toString();
    const transacao = state.changeByRange((faixa) => {
      const de = faixa.from;
      const ate = faixa.to;
      if (faixa.empty) {
        if (envolvidoPorFora(texto, de, ate, marca)) {
          return {
            changes: [
              { from: de - m, to: de },
              { from: ate, to: ate + m },
            ],
            range: EditorSelection.cursor(de - m),
          };
        }
        return {
          changes: { from: de, insert: marca + marca },
          range: EditorSelection.cursor(de + m),
        };
      }
      if (envolvidoPorFora(texto, de, ate, marca)) {
        return {
          changes: [
            { from: de - m, to: de },
            { from: ate, to: ate + m },
          ],
          range: EditorSelection.range(de - m, ate - m),
        };
      }
      if (envolvidoPorDentro(texto.slice(de, ate), marca)) {
        return {
          changes: [
            { from: de, to: de + m },
            { from: ate - m, to: ate },
          ],
          range: EditorSelection.range(de, ate - 2 * m),
        };
      }
      return {
        changes: [
          { from: de, insert: marca },
          { from: ate, insert: marca },
        ],
        range: EditorSelection.range(de + m, ate + m),
      };
    });
    dispatch(state.update(transacao, { scrollIntoView: true, userEvent: "input" }));
    return true;
  };
}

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

/** Aplica uma lista de mudanças como uma única transação. */
function aplicarMudancas(
  state: EditorState,
  dispatch: (tr: Transaction) => void,
  mudancas: ChangeSpec[],
): boolean {
  dispatch(state.update({ changes: mudancas, scrollIntoView: true, userEvent: "input" }));
  return true;
}

/** Define, alterna ou remove o título (#) nas linhas tocadas pela seleção. */
export function alternarTitulo(nivel: 0 | 1 | 2 | 3 | 4 | 5 | 6): Comando {
  return ({ state, dispatch }) => {
    const mudancas: ChangeSpec[] = [];
    for (const linha of linhasTocadas(state)) {
      const achado = /^#{1,6} /.exec(linha.text);
      const existente = achado ? achado[0].length - 1 : 0;
      const novo = nivel > 0 && existente !== nivel ? "#".repeat(nivel) + " " : "";
      if (!achado && novo === "") continue;
      mudancas.push({
        from: linha.from,
        to: linha.from + (achado ? achado[0].length : 0),
        insert: novo,
      });
    }
    return aplicarMudancas(state, dispatch, mudancas);
  };
}

type TipoPrefixo = "ul" | "ol" | "tarefa" | "citacao";

const REGEX_PREFIXO: Record<TipoPrefixo, RegExp> = {
  ul: /^(\s*)[-*+] (?!\[[ xX]\] )/,
  ol: /^(\s*)\d+[.)] /,
  tarefa: /^(\s*)[-*+] \[[ xX]\] /,
  citacao: /^(\s*)> ?/,
};

/** Alterna o prefixo de lista, tarefa ou citação nas linhas tocadas pela seleção. */
export function alternarPrefixoLinha(tipo: TipoPrefixo): Comando {
  return ({ state, dispatch }) => {
    const todas = linhasTocadas(state);
    const naoVazias = todas.filter((l) => l.text.trim() !== "");
    const alvo = naoVazias.length > 0 ? naoVazias : todas;
    const regex = REGEX_PREFIXO[tipo];
    const mudancas: ChangeSpec[] = [];

    if (alvo.every((l) => regex.test(l.text))) {
      for (const linha of alvo) {
        const achado = regex.exec(linha.text);
        if (!achado) continue;
        mudancas.push({
          from: linha.from,
          to: linha.from + achado[0].length,
          insert: achado[1],
        });
      }
      return aplicarMudancas(state, dispatch, mudancas);
    }

    const ehLista = tipo !== "citacao";
    alvo.forEach((linha, indice) => {
      if (!ehLista && regex.test(linha.text)) return;
      let recuo = /^\s*/.exec(linha.text)?.[0] ?? "";
      let fim = recuo.length;
      if (ehLista) {
        const existente =
          REGEX_PREFIXO.tarefa.exec(linha.text) ??
          REGEX_PREFIXO.ul.exec(linha.text) ??
          REGEX_PREFIXO.ol.exec(linha.text);
        if (existente) {
          recuo = existente[1];
          fim = existente[0].length;
        }
      }
      const prefixo =
        tipo === "ul"
          ? "- "
          : tipo === "ol"
            ? `${indice + 1}. `
            : tipo === "tarefa"
              ? "- [ ] "
              : "> ";
      mudancas.push({ from: linha.from, to: linha.from + fim, insert: recuo + prefixo });
    });
    return aplicarMudancas(state, dispatch, mudancas);
  };
}

/** Transforma a seleção em [texto](url) e deixa a palavra "url" selecionada. */
export const inserirLink: Comando = ({ state, dispatch }) => {
  const transacao = state.changeByRange((faixa) => {
    if (faixa.empty) {
      return {
        changes: { from: faixa.from, insert: "[](url)" },
        range: EditorSelection.cursor(faixa.from + 1),
      };
    }
    const texto = state.sliceDoc(faixa.from, faixa.to);
    const inicioUrl = faixa.from + texto.length + 3;
    return {
      changes: { from: faixa.from, to: faixa.to, insert: `[${texto}](url)` },
      range: EditorSelection.range(inicioUrl, inicioUrl + 3),
    };
  });
  dispatch(state.update(transacao, { scrollIntoView: true, userEvent: "input" }));
  return true;
};

/** Transforma a seleção em [[texto]] ou insere [[]] com o cursor no meio. */
export const inserirWikilink: Comando = ({ state, dispatch }) => {
  const transacao = state.changeByRange((faixa) => {
    if (faixa.empty) {
      return {
        changes: { from: faixa.from, insert: "[[]]" },
        range: EditorSelection.cursor(faixa.from + 2),
      };
    }
    const texto = state.sliceDoc(faixa.from, faixa.to);
    return {
      changes: { from: faixa.from, to: faixa.to, insert: `[[${texto}]]` },
      range: EditorSelection.range(faixa.from + 2, faixa.from + 2 + texto.length),
    };
  });
  dispatch(state.update(transacao, { scrollIntoView: true, userEvent: "input" }));
  return true;
};

/**
 * Insere uma régua horizontal (---) cercada por linhas em branco.
 *
 * Nunca cola o "---" logo abaixo de texto: em Markdown, "texto\n---" é título
 * Setext (H2). O cursor termina na linha em branco depois da régua. As linhas
 * em branco que já existem são reaproveitadas, nunca duplicadas.
 */
export const inserirRegua: Comando = ({ state, dispatch }) => {
  const doc = state.doc;
  const vazia = (texto: string): boolean => texto.trim() === "";
  const transacao = state.changeByRange((faixa) => {
    const linha = doc.lineAt(faixa.head);
    const anterior = linha.number > 1 ? doc.line(linha.number - 1) : null;
    const proxima = linha.number < doc.lines ? doc.line(linha.number + 1) : null;
    if (!vazia(linha.text)) {
      // O "\n" original depois da linha termina a linha da régua ou a em branco.
      if (!proxima) {
        return {
          changes: { from: linha.to, insert: "\n\n---\n\n" },
          range: EditorSelection.cursor(linha.to + 7),
        };
      }
      return {
        changes: { from: linha.to, insert: vazia(proxima.text) ? "\n\n---" : "\n\n---\n" },
        range: EditorSelection.cursor(linha.to + 6),
      };
    }
    // Linha em branco: só abre outra acima se a anterior tem texto.
    const prefixo = anterior && !vazia(anterior.text) ? "\n" : "";
    // Depois do "---" precisa haver uma linha em branco antes de texto.
    const sufixo = !proxima || !vazia(proxima.text) ? "\n" : "";
    return {
      changes: { from: linha.from, to: linha.to, insert: `${prefixo}---${sufixo}` },
      range: EditorSelection.cursor(linha.from + prefixo.length + 4),
    };
  });
  dispatch(state.update(transacao, { scrollIntoView: true, userEvent: "input" }));
  return true;
};

/**
 * Insere uma tabela vazia (gerarTabela) numa linha própria, com o cursor na
 * primeira célula do cabeçalho.
 *
 * Linha com texto: a tabela entra depois dela, com linha em branco antes e
 * depois (sem a linha em branco, o texto seguinte viraria linha da tabela).
 * Linha vazia: a tabela ocupa o lugar dela; abre linha em branco acima só se a
 * anterior tem texto e abaixo só se a seguinte tem texto. No fim do documento
 * sempre sobra uma linha depois da tabela, para o cursor poder sair dela.
 */
export function inserirTabela(linhas = 2, colunas = 3): Comando {
  return ({ state, dispatch }) => {
    const doc = state.doc;
    const tabela = gerarTabela(linhas, colunas);
    const vazia = (texto: string): boolean => texto.trim() === "";
    const transacao = state.changeByRange((faixa) => {
      const linha = doc.lineAt(faixa.head);
      const anterior = linha.number > 1 ? doc.line(linha.number - 1) : null;
      const proxima = linha.number < doc.lines ? doc.line(linha.number + 1) : null;
      if (!vazia(linha.text)) {
        // O "\n" original depois da linha passa a terminar a linha em branco ou a tabela.
        const sufixo = proxima && vazia(proxima.text) ? "" : "\n";
        return {
          changes: { from: linha.to, insert: `\n\n${tabela.texto}${sufixo}` },
          range: EditorSelection.cursor(linha.to + 2 + tabela.cursor),
        };
      }
      const prefixo = anterior && !vazia(anterior.text) ? "\n" : "";
      const sufixo = !proxima || !vazia(proxima.text) ? "\n" : "";
      return {
        changes: { from: linha.from, to: linha.to, insert: `${prefixo}${tabela.texto}${sufixo}` },
        range: EditorSelection.cursor(linha.from + prefixo.length + tabela.cursor),
      };
    });
    dispatch(state.update(transacao, { scrollIntoView: true, userEvent: "input" }));
    return true;
  };
}

/** Adapta um Comando para o tipo de comando de tecla do CodeMirror. */
function paraTecla(comando: Comando): (visao: EditorView) => boolean {
  return (visao) => comando({ state: visao.state, dispatch: visao.dispatch.bind(visao) });
}

/** Atalhos de formatação (Mod-e fica com o componente do editor). */
export const mapaDeAtalhos: KeyBinding[] = [
  { key: "Mod-b", run: paraTecla(alternarEnvolver("**")), preventDefault: true },
  { key: "Mod-i", run: paraTecla(alternarEnvolver("*")), preventDefault: true },
  { key: "Mod-Shift-x", run: paraTecla(alternarEnvolver("~~")), preventDefault: true },
  { key: "Mod-Shift-h", run: paraTecla(alternarEnvolver("==")), preventDefault: true },
  { key: "Mod-k", run: paraTecla(inserirLink), preventDefault: true },
  { key: "Mod-Alt-1", run: paraTecla(alternarTitulo(1)), preventDefault: true },
  { key: "Mod-Alt-2", run: paraTecla(alternarTitulo(2)), preventDefault: true },
  { key: "Mod-Alt-3", run: paraTecla(alternarTitulo(3)), preventDefault: true },
  { key: "Mod-Shift-8", run: paraTecla(alternarPrefixoLinha("ul")), preventDefault: true },
  { key: "Mod-Shift-7", run: paraTecla(alternarPrefixoLinha("ol")), preventDefault: true },
  { key: "Mod-Shift-9", run: paraTecla(alternarPrefixoLinha("tarefa")), preventDefault: true },
  { key: "Mod-Shift-.", run: paraTecla(alternarPrefixoLinha("citacao")), preventDefault: true },
];
