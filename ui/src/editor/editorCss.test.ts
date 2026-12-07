import { describe, expect, it } from "vitest";

async function lerCssEditor(): Promise<string> {
  const moduloFs = "node:fs";
  const { readFileSync } = (await import(/* @vite-ignore */ moduloFs)) as {
    readFileSync: (caminho: URL, codificacao: "utf8") => string;
  };
  return readFileSync(new URL("../estilos/editor.css", import.meta.url), "utf8");
}

function extrairBloco(css: string, seletor: string): string {
  const indice = css.indexOf(seletor);
  if (indice < 0) return "";
  const inicio = css.indexOf("{", indice);
  const fim = css.indexOf("}", inicio);
  return inicio >= 0 && fim > inicio ? css.slice(inicio + 1, fim) : "";
}

describe("editor.css", () => {
  it("define .cm-gutters com fundo transparente, sem borda direita clara e cor do tema", async () => {
    const cssEditor = await lerCssEditor();
    const bloco = extrairBloco(cssEditor, ".cm-editor.cm-editor .cm-gutters");
    expect(bloco).not.toBe("");
    expect(bloco).toMatch(/background\s*:\s*(transparent|var\(--bg\))/);
    expect(bloco).toMatch(/border-right\s*:\s*none/);
    expect(bloco).toMatch(/color\s*:\s*var\(--text-muted\)/);
  });

  it("define .barra-mais-item:disabled sem opacidade reduzida e com token --disabled-text", async () => {
    const cssEditor = await lerCssEditor();
    const bloco = extrairBloco(cssEditor, ".barra-mais-item:disabled");
    expect(bloco).not.toBe("");
    expect(bloco).toMatch(/color\s*:\s*var\(--disabled-text\)/);
    expect(bloco).toMatch(/opacity\s*:\s*1\b/);
    expect(bloco).not.toMatch(/opacity\s*:\s*0\.45/);
  });
});
