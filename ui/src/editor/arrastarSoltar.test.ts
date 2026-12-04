import { EditorState } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { describe, expect, it } from "vitest";
import type { EntradaArvore } from "../navegacao/apiNavegacao";
import {
  processarSolturaNoEditor,
  textoDoAnexoSolto,
  textoDoArquivoDaArvore,
  type DependenciasArrastarSoltar,
} from "./arrastarSoltar";

function editorFalso(docTexto: string, cursor = 0) {
  let state = EditorState.create({ doc: docTexto, selection: { anchor: cursor } });
  let focado = false;
  const visao = {
    get state() {
      return state;
    },
    dispatch: (trSpec: Parameters<EditorState["update"]>[0]) => {
      state = state.update(trSpec).state;
    },
    focus: () => {
      focado = true;
    },
  } as unknown as EditorView;
  return {
    visao,
    texto: () => state.doc.toString(),
    cursor: () => state.selection.main.head,
    focado: () => focado,
  };
}

const ARVORE_EXEMPLO: EntradaArvore[] = [
  { caminho: "Notas", nome: "Notas", extensao: "", eh_pasta: true, tamanho: 0, mtime_ms: 0 },
  { caminho: "Notas/Guia.md", nome: "Guia.md", extensao: "md", eh_pasta: false, tamanho: 100, mtime_ms: 0 },
  { caminho: "Anexos/planilha.xlsx", nome: "planilha.xlsx", extensao: "xlsx", eh_pasta: false, tamanho: 2048, mtime_ms: 0 },
  { caminho: "PastaA/Duplicada.md", nome: "Duplicada.md", extensao: "md", eh_pasta: false, tamanho: 50, mtime_ms: 0 },
  { caminho: "PastaB/Duplicada.md", nome: "Duplicada.md", extensao: "md", eh_pasta: false, tamanho: 50, mtime_ms: 0 },
];

describe("arrastarSoltar", () => {
  it("formata anexo solto do Explorer sempre como embed ![[...]]", () => {
    expect(textoDoAnexoSolto({ nome: "foto.png", caminho: "Anexos/foto.png" })).toBe("![[foto.png]]");
    expect(textoDoAnexoSolto({ nome: "relatorio.docx", caminho: "Anexos/relatorio.docx" })).toBe(
      "![[relatorio.docx]]",
    );
    expect(textoDoAnexoSolto({ nome: "a [1].pdf", caminho: "Anexos/a [1].pdf" })).toBe(
      "![[Anexos/a [1].pdf]]",
    );
  });

  it("formata arquivo da árvore lateral respeitando tipo, Shift e unicidade", () => {
    expect(textoDoArquivoDaArvore("Notas/Guia.md", false, ARVORE_EXEMPLO)).toBe("[[Guia]]");
    expect(textoDoArquivoDaArvore("Notas/Guia.md", true, ARVORE_EXEMPLO)).toBe("![[Guia]]");
    expect(textoDoArquivoDaArvore("Anexos/planilha.xlsx", false, ARVORE_EXEMPLO)).toBe(
      "![[planilha.xlsx]]",
    );
    expect(textoDoArquivoDaArvore("PastaB/Duplicada.md", false, ARVORE_EXEMPLO)).toBe(
      "[[PastaB/Duplicada]]",
    );
  });

  it("soltar arquivo do Explorer copia via anexarBytes e insere ![[arquivo]] no ponto exato", async () => {
    const editor = editorFalso("Inicio  Fim", 7);
    const enviados: string[] = [];
    const avisos: string[] = [];
    const deps: DependenciasArrastarSoltar = {
      somenteLeitura: () => false,
      anexarBytes: async (arquivo) => {
        enviados.push(arquivo.name);
        return { caminho: `Anexos/${arquivo.name}`, nome: arquivo.name, tamanho: 12, eh_midia: false };
      },
      listarArvore: async () => ARVORE_EXEMPLO,
      aoAvisar: (m) => avisos.push(m),
    };

    const arquivo = new File(["conteudo"], "contrato.docx", {
      type: "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    });

    const resultado = await processarSolturaNoEditor(
      editor.visao,
      7,
      { arquivos: [arquivo], textoPlano: "", shiftPressionado: false },
      deps,
    );

    expect(resultado).toBe("anexado");
    expect(enviados).toEqual(["contrato.docx"]);
    expect(avisos).toEqual([]);
    expect(editor.texto()).toBe("Inicio ![[contrato.docx]] Fim");
    expect(editor.focado()).toBe(true);
  });

  it("soltar arquivo da árvore lateral não duplica e insere link/embed conforme o tipo", async () => {
    const editor = editorFalso("Antes  Depois", 6);
    let chamouAnexar = false;
    const deps: DependenciasArrastarSoltar = {
      somenteLeitura: () => false,
      anexarBytes: async () => {
        chamouAnexar = true;
        throw new Error("não deveria anexar");
      },
      listarArvore: async () => ARVORE_EXEMPLO,
      aoAvisar: () => undefined,
    };

    const r1 = await processarSolturaNoEditor(
      editor.visao,
      6,
      { arquivos: [], textoPlano: "Notas/Guia.md", shiftPressionado: false },
      deps,
    );
    expect(r1).toBe("inserido-cofre");
    expect(chamouAnexar).toBe(false);
    expect(editor.texto()).toBe("Antes [[Guia]] Depois");

    const editor2 = editorFalso("Linha\n", 6);
    const r2 = await processarSolturaNoEditor(
      editor2.visao,
      6,
      { arquivos: [], textoPlano: "Anexos/planilha.xlsx", shiftPressionado: false },
      deps,
    );
    expect(r2).toBe("inserido-cofre");
    expect(chamouAnexar).toBe(false);
    expect(editor2.texto()).toBe("Linha\n![[planilha.xlsx]]");
  });

  it("nota somente leitura recusa soltura com aviso", async () => {
    const editor = editorFalso("Texto", 0);
    const avisos: string[] = [];
    const deps: DependenciasArrastarSoltar = {
      somenteLeitura: () => true,
      anexarBytes: async () => {
        throw new Error("não deveria anexar");
      },
      listarArvore: async () => ARVORE_EXEMPLO,
      aoAvisar: (m) => avisos.push(m),
    };

    const resultado = await processarSolturaNoEditor(
      editor.visao,
      0,
      { arquivos: [new File(["x"], "a.png")], textoPlano: "", shiftPressionado: false },
      deps,
    );
    expect(resultado).toBe("somente-leitura");
    expect(avisos).toHaveLength(1);
    expect(editor.texto()).toBe("Texto");
  });
});
