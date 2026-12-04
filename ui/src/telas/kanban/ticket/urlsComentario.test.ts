import { describe, expect, it } from "vitest";
import { transformarUrlComentario } from "./urlsComentario";

describe("transformarUrlComentario (AIE-62)", () => {
  it("mantém http, https, mailto, wikilink, âncora e caminho relativo", () => {
    expect(transformarUrlComentario("https://exemplo.com/a?b=1")).toBe("https://exemplo.com/a?b=1");
    expect(transformarUrlComentario("http://exemplo.com")).toBe("http://exemplo.com");
    expect(transformarUrlComentario("mailto:a@b.com")).toBe("mailto:a@b.com");
    expect(transformarUrlComentario("wikilink:Nota")).toBe("wikilink:Nota");
    expect(transformarUrlComentario("#secao")).toBe("#secao");
    expect(transformarUrlComentario("pasta/nota.md")).toBe("pasta/nota.md");
  });

  it("descarta protocolos perigosos, inclusive disfarçados", () => {
    expect(transformarUrlComentario("javascript:alert(1)")).toBe("");
    expect(transformarUrlComentario("JaVaScRiPt:alert(1)")).toBe("");
    expect(transformarUrlComentario("  javascript:alert(1)")).toBe("");
    expect(transformarUrlComentario("java\tscript:alert(1)")).toBe("");
    expect(transformarUrlComentario("data:text/html,<b>x</b>")).toBe("");
    expect(transformarUrlComentario("vbscript:x")).toBe("");
    expect(transformarUrlComentario("file:///C:/segredo.txt")).toBe("");
  });

  it("devolve vazio para URL vazia", () => {
    expect(transformarUrlComentario("   ")).toBe("");
  });
});
