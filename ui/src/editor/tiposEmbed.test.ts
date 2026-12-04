import { describe, expect, it } from "vitest";
import {
  classificarEmbed,
  extensaoDoAlvo,
  extrairCorpoNota,
  nomeDoAlvo,
  prepararMarkdownNotaEmbutida,
  rotuloTipoAnexo,
} from "./tiposEmbed";

describe("tiposEmbed", () => {
  it("classifica corretamente imagens, pdf, áudio, vídeo, notas e anexos", () => {
    expect(classificarEmbed("Anexos/foto.PNG")).toEqual({
      categoria: "imagem",
      extensao: "png",
      mime: "image/png",
    });
    expect(classificarEmbed("doc.pdf#page=2")).toEqual({
      categoria: "pdf",
      extensao: "pdf",
      mime: "application/pdf",
    });
    expect(classificarEmbed("gravacao.mp3")).toEqual({
      categoria: "audio",
      extensao: "mp3",
      mime: "audio/mpeg",
    });
    expect(classificarEmbed("demo.mp4")).toEqual({
      categoria: "video",
      extensao: "mp4",
      mime: "video/mp4",
    });
    expect(classificarEmbed("Nota.md")).toEqual({
      categoria: "nota",
      extensao: "md",
      mime: "text/markdown",
    });
    expect(classificarEmbed("relatorio.docx").categoria).toBe("documento");
    expect(classificarEmbed("dados.xlsx").categoria).toBe("planilha");
    expect(classificarEmbed("slides.pptx").categoria).toBe("apresentacao");
    expect(classificarEmbed("pacote.zip").categoria).toBe("arquivoCompactado");
    expect(classificarEmbed("config.json").categoria).toBe("codigo");
    expect(classificarEmbed("binario.dat").categoria).toBe("outro");
  });

  it("extrai extensão, nome e rótulo do alvo", () => {
    expect(extensaoDoAlvo("Pasta/arquivo.PDF#Secao")).toBe("pdf");
    expect(extensaoDoAlvo("SemExtensao")).toBe("");
    expect(nomeDoAlvo("Anexos/foto 1.png#topo")).toBe("foto 1.png");
    expect(rotuloTipoAnexo("planilha.xlsx")).toBe("XLSX");
    expect(rotuloTipoAnexo("README")).toBe("ARQUIVO");
  });

  it("extrai corpo da nota removendo frontmatter e recortando seção ou bloco", () => {
    const nota = [
      "---",
      "titulo: Teste",
      "---",
      "# Intro",
      "Texto intro.",
      "## Detalhes",
      "Linha 1.",
      "### Sub",
      "Subtexto.",
      "## Fim",
      "Texto final ^bloco1",
    ].join("\n");

    expect(extrairCorpoNota(nota, "Nota")).toEqual({
      secao: null,
      markdown: "# Intro\nTexto intro.\n## Detalhes\nLinha 1.\n### Sub\nSubtexto.\n## Fim\nTexto final ^bloco1",
    });
    expect(extrairCorpoNota(nota, "Nota#Detalhes")).toEqual({
      secao: "Detalhes",
      markdown: "## Detalhes\nLinha 1.\n### Sub\nSubtexto.",
    });
    expect(extrairCorpoNota(nota, "Nota#^bloco1")).toEqual({
      secao: "^bloco1",
      markdown: "Texto final",
    });
  });

  it("converte wikilinks e embeds aninhados fora de blocos de código", () => {
    const entrada = [
      "Veja [[Nota A|A]] e ![[foto.png|200]] e `[[nao]]`.",
      "```md",
      "[[literal]]",
      "```",
    ].join("\n");
    expect(prepararMarkdownNotaEmbutida(entrada)).toBe(
      [
        "Veja [A](wikilink:Nota%20A) e [Anexo: foto.png](wikilink:foto.png) e `[[nao]]`.",
        "```md",
        "[[literal]]",
        "```",
      ].join("\n"),
    );
  });
});
