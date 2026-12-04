/**
 * Extensão CodeMirror 6 de Blame na margem esquerda (AIE-232, decisão v2):
 * - Na margem compacta (108 px): apenas iniciais no avatar e data curta (ex.: EM · 02/12),
 *   barra lateral colorida por idade, e "+++" para linhas ainda sem commit.
 * - Nome completo, hash e mensagem do commit ficam apenas no popover ao clicar.
 * - Liga/desliga por compartimento; nunca aparece no modo leitura.
 */
import { Compartment, RangeSet, StateEffect, StateField, type Extension } from "@codemirror/state";
import { EditorView, GutterMarker, gutter } from "@codemirror/view";
import type { LinhaBlameEditor } from "../git/apiGit";

export const compartimentoBlameGit = new Compartment();

export const efeitoDefinirBlameGit = StateEffect.define<LinhaBlameEditor[]>();

function faixaIdade(dias: number, naoCommitada: boolean): string {
  if (naoCommitada) return "nova";
  if (dias <= 7) return "recente";
  if (dias <= 30) return "media";
  if (dias <= 180) return "antiga";
  return "muito-antiga";
}

class MarcadorBlame extends GutterMarker {
  readonly info: LinhaBlameEditor;

  constructor(info: LinhaBlameEditor) {
    super();
    this.info = info;
  }

  eq(outro: GutterMarker): boolean {
    return (
      outro instanceof MarcadorBlame &&
      outro.info.hash === this.info.hash &&
      outro.info.linha === this.info.linha &&
      outro.info.nao_commitada === this.info.nao_commitada
    );
  }

  toDOM(): HTMLElement {
    const el = document.createElement("div");
    const faixa = faixaIdade(this.info.idade_dias, this.info.nao_commitada);
    el.className = `cm-git-blame-item cm-git-blame-idade-${faixa}`;
    el.title = this.info.nao_commitada
      ? "Alteração local ainda sem commit — clique para detalhes"
      : `${this.info.autor} · ${this.info.data_curta} — clique para detalhes`;

    const barra = document.createElement("span");
    barra.className = "cm-git-blame-barra";
    el.appendChild(barra);

    if (this.info.nao_commitada) {
      const txt = document.createElement("span");
      txt.className = "cm-git-blame-pendente";
      txt.textContent = "+++";
      el.appendChild(txt);
    } else {
      const avatar = document.createElement("span");
      avatar.className = "cm-git-blame-avatar";
      avatar.textContent = this.info.iniciais;
      el.appendChild(avatar);

      const data = document.createElement("span");
      data.className = "cm-git-blame-data";
      data.textContent = `· ${this.info.data_curta}`;
      el.appendChild(data);
    }

    return el;
  }
}

export const campoBlameGit = StateField.define<LinhaBlameEditor[]>({
  create: () => [],
  update(valor, tr) {
    for (const ef of tr.effects) {
      if (ef.is(efeitoDefinirBlameGit)) {
        return ef.value;
      }
    }
    return valor;
  },
});

export function atualizarBlameGit(visao: EditorView, linhas: LinhaBlameEditor[]): void {
  visao.dispatch({ effects: efeitoDefinirBlameGit.of(linhas) });
}

export function extensaoGitBlame(
  ativo: boolean,
  aoClicarBlame: (info: LinhaBlameEditor, x: number, y: number) => void,
): Extension {
  if (!ativo) return [];
  return gutter({
    class: "cm-git-blame-gutter",
    markers(visao) {
      const linhas = visao.state.field(campoBlameGit, false);
      if (!linhas || linhas.length === 0) return RangeSet.empty;
      const doc = visao.state.doc;
      const itens: Array<{ pos: number; marker: MarcadorBlame }> = [];
      for (const l of linhas) {
        if (l.linha < 1 || l.linha > doc.lines) continue;
        itens.push({ pos: doc.line(l.linha).from, marker: new MarcadorBlame(l) });
      }
      itens.sort((a, b) => a.pos - b.pos);
      return RangeSet.of(itens.map((i) => i.marker.range(i.pos)));
    },
    domEventHandlers: {
      mousedown(visao, linha, evento) {
        const linhas = visao.state.field(campoBlameGit, false);
        if (!linhas || linhas.length === 0) return false;
        const num = visao.state.doc.lineAt(linha.from).number;
        const info = linhas.find((l) => l.linha === num);
        if (!info) return false;
        const mouse = evento as MouseEvent;
        aoClicarBlame(info, mouse.clientX, mouse.clientY);
        return true;
      },
    },
  });
}
