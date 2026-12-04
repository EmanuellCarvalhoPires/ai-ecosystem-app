import type { EditorView } from "@codemirror/view";
import { describe, expect, it } from "vitest";
import type { AnexoCriado } from "./apiNotas";
import {
  anexarArquivoNoEditor,
  textoDoAnexo,
  type DependenciasAnexar,
} from "./anexar";

/** Editor falso: só a seleção principal e o registro dos dispatches. */
function editorFalso(from: number, to: number) {
  const despachos: unknown[] = [];
  const visao = {
    state: { selection: { main: { from, to } } },
    dispatch: (especificacao: unknown) => {
      despachos.push(especificacao);
    },
  } as unknown as EditorView;
  return { visao, despachos };
}

const ANEXO_IMAGEM: AnexoCriado = {
  caminho: "Anexos/foto 1.png",
  nome: "foto 1.png",
  tamanho: 10,
  eh_midia: true,
};

describe("anexar arquivo", () => {
  it("texto do anexo de imagem é um embed", () => {
    expect(textoDoAnexo({ nome: "foto.png", eh_midia: true })).toBe(
      "![[foto.png]]",
    );
    expect(textoDoAnexo(ANEXO_IMAGEM)).toBe("![[foto 1.png]]");
  });

  it("texto do anexo comum é um link", () => {
    expect(textoDoAnexo({ nome: "planilha.xlsx", eh_midia: false })).toBe(
      "[[planilha.xlsx]]",
    );
  });

  it("nome com colchete usa o caminho completo", () => {
    expect(
      textoDoAnexo({
        nome: "a [1].png",
        eh_midia: true,
        caminho: "Anexos/a [1].png",
      }),
    ).toBe("![[Anexos/a [1].png]]");
    expect(
      textoDoAnexo({
        nome: "nota#2.txt",
        eh_midia: false,
        caminho: "Anexos/nota#2.txt",
      }),
    ).toBe("[[Anexos/nota#2.txt]]");
  });

  it("anexar insere o texto no cursor", async () => {
    const { visao, despachos } = editorFalso(4, 9);
    const origens: string[] = [];
    const deps: DependenciasAnexar = {
      escolherArquivo: async () => "C:\\Fotos\\foto.png",
      anexar: async (origem) => {
        origens.push(origem);
        return ANEXO_IMAGEM;
      },
    };

    const resultado = await anexarArquivoNoEditor(visao, deps);

    expect(resultado).toBe("anexado");
    expect(origens).toEqual(["C:\\Fotos\\foto.png"]);
    expect(despachos).toEqual([
      {
        changes: { from: 4, to: 9, insert: "![[foto 1.png]]" },
        selection: { anchor: 4 + "![[foto 1.png]]".length },
        userEvent: "input.anexo",
        scrollIntoView: true,
      },
    ]);
  });

  it("anexar cancelado não insere nada", async () => {
    const { visao, despachos } = editorFalso(0, 0);
    let chamouAnexar = false;
    const deps: DependenciasAnexar = {
      escolherArquivo: async () => null,
      anexar: async () => {
        chamouAnexar = true;
        return ANEXO_IMAGEM;
      },
    };

    const resultado = await anexarArquivoNoEditor(visao, deps);

    expect(resultado).toBe("cancelado");
    expect(chamouAnexar).toBe(false);
    expect(despachos).toEqual([]);
  });

  it("erro da api sobe e não insere", async () => {
    const { visao, despachos } = editorFalso(2, 2);
    const deps: DependenciasAnexar = {
      escolherArquivo: async () => "C:\\Docs\\grande.zip",
      anexar: async () => {
        throw new Error("O arquivo tem 250,0 MB; o limite para anexos é 200 MB.");
      },
    };

    await expect(anexarArquivoNoEditor(visao, deps)).rejects.toThrow(
      "limite para anexos",
    );
    expect(despachos).toEqual([]);
  });
});
