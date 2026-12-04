/**
 * Extensão CodeMirror 6 de resolução de conflitos Git (AIE-232, decisão v2):
 * - Destaque visual de Meu (<<<<<<<), Base (||||||| diff3) e Recebido (======= .. >>>>>>>).
 * - Botões por bloco e em massa: Manter o meu, Manter o recebido, Manter os dois, Usar a base.
 * - Decisão v2: "Manter os dois" coloca o MEU primeiro e depois o RECEBIDO, explícito no tooltip.
 * - Toda edição usa transação padrão do CodeMirror (Ctrl+Z desfaz e o salvamento preserva BOM/CRLF).
 */
import { RangeSetBuilder, type Extension, type Text } from "@codemirror/state";
import {
  Decoration,
  EditorView,
  ViewPlugin,
  WidgetType,
  type DecorationSet,
  type ViewUpdate,
} from "@codemirror/view";

export type EscolhaConflito = "meu" | "recebido" | "ambos" | "base";

export interface BlocoConflito {
  /** Índice 0-based do bloco no documento. */
  indice: number;
  /** Número da linha (1-based) de `<<<<<<<`. */
  linhaInicio: number;
  /** Número da linha (1-based) de `|||||||` (se diff3). */
  linhaBase: number | null;
  /** Número da linha (1-based) de `=======`. */
  linhaSeparador: number;
  /** Número da linha (1-based) de `>>>>>>>`. */
  linhaFim: number;
  /** Offset de caractere inicial do bloco no documento. */
  de: number;
  /** Offset de caractere final do bloco no documento (inclui o fim da linha `>>>>>>>`). */
  ate: number;
  rotuloMeu: string;
  rotuloRecebido: string;
  textoMeu: string;
  textoBase: string | null;
  textoRecebido: string;
}

/** Analisa todos os blocos de conflito Git (padrão ou diff3) num documento de texto. */
export function detectarBlocosConflitoTexto(texto: string): BlocoConflito[] {
  const linhas = texto.split("\n");
  const offsets: number[] = [];
  let cursor = 0;
  for (const l of linhas) {
    offsets.push(cursor);
    cursor += l.length + 1;
  }

  const blocos: BlocoConflito[] = [];
  let i = 0;
  while (i < linhas.length) {
    if (!linhas[i].startsWith("<<<<<<<")) {
      i++;
      continue;
    }
    const ini = i;
    const rotuloMeu = linhas[i].slice(7).trim() || "HEAD (meu)";
    let baseIdx: number | null = null;
    let sepIdx: number | null = null;
    let fimIdx: number | null = null;

    for (let j = i + 1; j < linhas.length; j++) {
      const l = linhas[j];
      if (l.startsWith("|||||||") && sepIdx === null && baseIdx === null) {
        baseIdx = j;
      } else if (l.startsWith("=======") && sepIdx === null) {
        sepIdx = j;
      } else if (l.startsWith(">>>>>>>") && sepIdx !== null) {
        fimIdx = j;
        break;
      } else if (l.startsWith("<<<<<<<")) {
        // Bloco malformado: reinicia a partir deste novo marcador.
        break;
      }
    }

    if (sepIdx !== null && fimIdx !== null) {
      const fimMeu = baseIdx ?? sepIdx;
      const textoMeu = linhas.slice(ini + 1, fimMeu).join("\n");
      const textoBase = baseIdx !== null ? linhas.slice(baseIdx + 1, sepIdx).join("\n") : null;
      const textoRecebido = linhas.slice(sepIdx + 1, fimIdx).join("\n");
      const rotuloRecebido = linhas[fimIdx].slice(7).trim() || "Recebido";
      const de = offsets[ini];
      const ate = offsets[fimIdx] + linhas[fimIdx].length;

      blocos.push({
        indice: blocos.length,
        linhaInicio: ini + 1,
        linhaBase: baseIdx !== null ? baseIdx + 1 : null,
        linhaSeparador: sepIdx + 1,
        linhaFim: fimIdx + 1,
        de,
        ate,
        rotuloMeu,
        rotuloRecebido,
        textoMeu,
        textoBase,
        textoRecebido,
      });
      i = fimIdx + 1;
    } else {
      i++;
    }
  }

  return blocos;
}

/** Detecta conflitos diretamente num `Text` do CodeMirror. */
export function detectarBlocosConflitoDoc(doc: Text): BlocoConflito[] {
  return detectarBlocosConflitoTexto(doc.toString());
}

/**
 * Calcula o texto resultante da resolução de um bloco de conflito.
 * Decisão v2: `"ambos"` coloca o MEU primeiro e o RECEBIDO logo abaixo.
 */
export function textoResolvidoDoBloco(bloco: BlocoConflito, escolha: EscolhaConflito): string {
  switch (escolha) {
    case "meu":
      return bloco.textoMeu;
    case "recebido":
      return bloco.textoRecebido;
    case "base":
      return bloco.textoBase ?? bloco.textoMeu;
    case "ambos":
      if (bloco.textoMeu.length === 0) return bloco.textoRecebido;
      if (bloco.textoRecebido.length === 0) return bloco.textoMeu;
      return `${bloco.textoMeu}\n${bloco.textoRecebido}`;
  }
}

/** Resolve um único bloco de conflito no EditorView (entra no histórico Ctrl+Z). */
export function resolverBlocoConflito(
  visao: EditorView,
  bloco: BlocoConflito,
  escolha: EscolhaConflito,
): void {
  const insercao = textoResolvidoDoBloco(bloco, escolha);
  visao.dispatch({
    changes: { from: bloco.de, to: bloco.ate, insert: insercao },
  });
}

/** Resolve todos os blocos de conflito do documento em uma única transação (Ctrl+Z desfaz tudo). */
export function resolverTodosConflitos(visao: EditorView, escolha: EscolhaConflito): number {
  const blocos = detectarBlocosConflitoDoc(visao.state.doc);
  if (blocos.length === 0) return 0;
  const changes = blocos.map((b) => ({
    from: b.de,
    to: b.ate,
    insert: textoResolvidoDoBloco(b, escolha),
  }));
  visao.dispatch({ changes });
  return blocos.length;
}

class WidgetAcoesConflito extends WidgetType {
  readonly bloco: BlocoConflito;

  constructor(bloco: BlocoConflito) {
    super();
    this.bloco = bloco;
  }

  eq(outro: WidgetType): boolean {
    return (
      outro instanceof WidgetAcoesConflito &&
      outro.bloco.de === this.bloco.de &&
      outro.bloco.ate === this.bloco.ate &&
      outro.bloco.linhaBase === this.bloco.linhaBase
    );
  }

  toDOM(visao: EditorView): HTMLElement {
    const bar = document.createElement("div");
    bar.className = "cm-git-conflito-barra";

    const info = document.createElement("span");
    info.className = "cm-git-conflito-titulo";
    info.textContent = `Conflito #${this.bloco.indice + 1}`;
    bar.appendChild(info);

    const criarBotao = (rotulo: string, escolha: EscolhaConflito, tooltip: string) => {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "cm-git-conflito-btn";
      btn.textContent = rotulo;
      btn.title = tooltip;
      btn.addEventListener("mousedown", (e) => {
        e.preventDefault();
        resolverBlocoConflito(visao, this.bloco, escolha);
      });
      return btn;
    };

    bar.appendChild(
      criarBotao("Manter o meu", "meu", `Mantém apenas o seu trecho (${this.bloco.rotuloMeu})`),
    );
    bar.appendChild(
      criarBotao(
        "Manter o recebido",
        "recebido",
        `Mantém apenas o trecho recebido (${this.bloco.rotuloRecebido})`,
      ),
    );
    bar.appendChild(
      criarBotao(
        "Manter os dois",
        "ambos",
        "Coloca o meu trecho primeiro e o recebido logo abaixo",
      ),
    );
    if (this.bloco.textoBase !== null) {
      bar.appendChild(
        criarBotao("Usar a base", "base", "Restaura o texto comum antes das duas alterações (diff3)"),
      );
    }

    const ajuda = document.createElement("span");
    ajuda.className = "cm-git-conflito-ajuda";
    ajuda.textContent = "Manter os dois: meu primeiro, depois recebido";
    bar.appendChild(ajuda);

    return bar;
  }

  ignoreEvent(): boolean {
    return true;
  }
}

function construirDecoracoes(doc: Text): DecorationSet {
  const blocos = detectarBlocosConflitoDoc(doc);
  if (blocos.length === 0) return Decoration.none;

  const builder = new RangeSetBuilder<Decoration>();
  const decoMeu = Decoration.line({ class: "cm-git-conflito-meu" });
  const decoBase = Decoration.line({ class: "cm-git-conflito-base" });
  const decoRec = Decoration.line({ class: "cm-git-conflito-recebido" });
  const decoMarcador = Decoration.line({ class: "cm-git-conflito-marcador" });

  for (const bloco of blocos) {
    const posInicio = doc.line(bloco.linhaInicio).from;
    builder.add(
      posInicio,
      posInicio,
      Decoration.widget({
        widget: new WidgetAcoesConflito(bloco),
        block: true,
        side: -1,
      }),
    );

    for (let ln = bloco.linhaInicio; ln <= bloco.linhaFim; ln++) {
      const from = doc.line(ln).from;
      if (
        ln === bloco.linhaInicio ||
        ln === bloco.linhaBase ||
        ln === bloco.linhaSeparador ||
        ln === bloco.linhaFim
      ) {
        builder.add(from, from, decoMarcador);
      } else if (bloco.linhaBase !== null && ln > bloco.linhaBase && ln < bloco.linhaSeparador) {
        builder.add(from, from, decoBase);
      } else if (ln < bloco.linhaSeparador) {
        builder.add(from, from, decoMeu);
      } else {
        builder.add(from, from, decoRec);
      }
    }
  }

  return builder.finish();
}

/** Extensão CodeMirror 6 que destaca conflitos Git e oferece ações por bloco. */
export function extensaoGitConflitos(
  aoMudarContagem?: (qtd: number) => void,
): Extension {
  return ViewPlugin.fromClass(
    class {
      decorations: DecorationSet;
      ultimaQtd: number;

      constructor(view: EditorView) {
        this.decorations = construirDecoracoes(view.state.doc);
        this.ultimaQtd = detectarBlocosConflitoDoc(view.state.doc).length;
        aoMudarContagem?.(this.ultimaQtd);
      }

      update(update: ViewUpdate) {
        if (update.docChanged) {
          this.decorations = construirDecoracoes(update.state.doc);
          const qtd = detectarBlocosConflitoDoc(update.state.doc).length;
          if (qtd !== this.ultimaQtd) {
            this.ultimaQtd = qtd;
            aoMudarContagem?.(qtd);
          }
        }
      }
    },
    { decorations: (v) => v.decorations },
  );
}
