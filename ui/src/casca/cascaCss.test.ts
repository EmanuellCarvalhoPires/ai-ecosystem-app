import { describe, expect, it } from "vitest";

async function lerCss(caminhoRelativo: string): Promise<string> {
  const moduloFs = "node:fs";
  const { readFileSync } = (await import(/* @vite-ignore */ moduloFs)) as {
    readFileSync: (caminho: URL, codificacao: "utf8") => string;
  };
  return readFileSync(new URL(caminhoRelativo, import.meta.url), "utf8");
}

function extrairBloco(css: string, seletorRegex: RegExp): string {
  const match = css.match(seletorRegex);
  expect(match).not.toBeNull();
  return match?.[0] ?? "";
}

describe("regras CSS da casca e navegação", () => {
  it("A4: evita sobreposição na trilha da BarraNavegacao com truncamento", async () => {
    const cascaCss = await lerCss("../estilos/casca.css");
    const trilhaParte = extrairBloco(cascaCss, /\.trilha-parte\s*\{[^}]*\}/);
    expect(trilhaParte).toContain("overflow: hidden");

    const trilhaSeparador = extrairBloco(cascaCss, /\.trilha-separador\s*\{[^}]*\}/);
    expect(trilhaSeparador).toContain("flex-shrink: 0");

    const trilhaPasta = extrairBloco(cascaCss, /\.trilha-pasta\s*\{[^}]*\}/);
    expect(trilhaPasta).toContain("overflow: hidden");
    expect(trilhaPasta).toContain("text-overflow: ellipsis");
    expect(trilhaPasta).toContain("white-space: nowrap");
  });

  it("A9: define container-type no painel esquerdo e oculta a data da nota diária abaixo de 236px", async () => {
    const cascaCss = await lerCss("../estilos/casca.css");
    const navegacaoCss = await lerCss("../estilos/navegacao.css");
    const painelEsquerdo = extrairBloco(cascaCss, /\n\.painel-esquerdo\s*\{[^}]*\}/);
    expect(painelEsquerdo).toContain("container-type: inline-size");

    const regraContainer = extrairBloco(
      navegacaoCss,
      /@container\s*\(\s*max-width:\s*235px\s*\)\s*\{[\s\S]*?\.visao-nota-diaria-data\s*\{[^}]*\}[\s\S]*?\}/,
    );
    expect(regraContainer).toContain("display: none");
  });

  it("A12: substitui literal de padding em .vazio-abas-atalho e fixa .busca-campo no topo", async () => {
    const cascaCss = await lerCss("../estilos/casca.css");
    const navegacaoCss = await lerCss("../estilos/navegacao.css");
    const vazioAtalho = extrairBloco(cascaCss, /\.vazio-abas-atalho\s*\{[^}]*\}/);
    expect(vazioAtalho).not.toMatch(/padding:[^;]*\b[1-9]\d*px\b/);
    expect(vazioAtalho).toContain("var(--space-1)");

    const buscaSticky = extrairBloco(
      navegacaoCss,
      /\.busca-painel\s*>\s*\.busca-campo,\s*\.tags-painel\s*>\s*\.busca-campo\s*\{[^}]*\}/,
    );
    expect(buscaSticky).toContain("position: sticky");
    expect(buscaSticky).toContain("top: 0");
    expect(buscaSticky).toContain("background: var(--sidebar)");
  });
});
