import { describe, expect, it } from "vitest";
import {
  caminhoCurto,
  dividirTextoEmLinks,
  dominioDaUrl,
  ehLinkSolto,
  ehUrlExterna,
  normalizarUrlSolta,
  urlExternaEm,
} from "./urls";

describe("links externos (AIE-41)", () => {
  it("só http, https e mailto são externos", () => {
    expect(ehUrlExterna("https://a.com")).toBe(true);
    expect(ehUrlExterna("HTTP://a.com")).toBe(true);
    expect(ehUrlExterna("mailto:a@b.com")).toBe(true);
    expect(ehUrlExterna("javascript:alert(1)")).toBe(false);
    expect(ehUrlExterna("file:///c:/x")).toBe(false);
    expect(ehUrlExterna("Nota.md")).toBe(false);
    expect(ehUrlExterna(undefined)).toBe(false);
  });

  it("normaliza URL solta, www e e-mail", () => {
    expect(normalizarUrlSolta("https://x.com/a")).toBe("https://x.com/a");
    expect(normalizarUrlSolta("www.x.com")).toBe("https://www.x.com");
    expect(normalizarUrlSolta("a@b.com")).toBe("mailto:a@b.com");
    expect(normalizarUrlSolta("texto")).toBeNull();
  });

  it("domínio e caminho curto", () => {
    expect(dominioDaUrl("https://www.GitHub.com/a/b?c")).toBe("github.com");
    expect(dominioDaUrl("http://u:p@x.com:8080/y")).toBe("x.com");
    expect(caminhoCurto("https://x.com/browse/AIE-41?foco=1")).toBe("/browse/AIE-41");
    expect(caminhoCurto("https://x.com/")).toBe("");
    expect(caminhoCurto(`https://x.com/${"a".repeat(80)}`, 10)).toHaveLength(10);
  });

  it("divide texto em trechos e links, sem a pontuação final", () => {
    expect(dividirTextoEmLinks("veja https://a.com/x. e www.b.com, ok")).toEqual([
      { tipo: "texto", texto: "veja " },
      { tipo: "link", texto: "https://a.com/x", url: "https://a.com/x" },
      { tipo: "texto", texto: ". e " },
      { tipo: "link", texto: "www.b.com", url: "https://www.b.com" },
      { tipo: "texto", texto: ", ok" },
    ]);
    expect(dividirTextoEmLinks("(https://a.com/wiki/X_(y))")).toEqual([
      { tipo: "texto", texto: "(" },
      { tipo: "link", texto: "https://a.com/wiki/X_(y)", url: "https://a.com/wiki/X_(y)" },
      { tipo: "texto", texto: ")" },
    ]);
    expect(dividirTextoEmLinks("sem links\naqui")).toEqual([{ tipo: "texto", texto: "sem links\naqui" }]);
  });

  it("acha a URL sob a coluna no texto bruto", () => {
    const linha = "a [site](https://x.com) e https://y.com fim";
    expect(urlExternaEm(linha, 4)).toBe("https://x.com");
    expect(urlExternaEm(linha, 30)).toBe("https://y.com");
    expect(urlExternaEm(linha, 0)).toBeNull();
    expect(urlExternaEm("[n](Nota.md)", 2)).toBeNull();
  });

  it("reconhece a URL solta do autolink do GFM", () => {
    expect(ehLinkSolto("https://a.com", "https://a.com")).toBe(true);
    expect(ehLinkSolto("http://www.a.com", "www.a.com")).toBe(true);
    expect(ehLinkSolto("mailto:a@b.com", "a@b.com")).toBe(true);
    expect(ehLinkSolto("https://a.com", "site")).toBe(false);
  });
});
