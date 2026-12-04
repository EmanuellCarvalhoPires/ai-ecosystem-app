import { describe, expect, it } from "vitest";
import { extrairFrontmatter } from "./frontmatter";

describe("extrairFrontmatter", () => {
  it("extrai o frontmatter com quebra LF", () => {
    const texto = "---\ntitulo: A\ntags: [b]\n---\ncorpo";
    const bloco = extrairFrontmatter(texto);
    expect(bloco).not.toBeNull();
    expect(bloco?.yaml).toBe("titulo: A\ntags: [b]");
    expect(texto.slice(bloco?.fim)).toBe("corpo");
  });

  it("extrai o frontmatter com quebra CRLF", () => {
    const texto = "---\r\ntitulo: A\r\ntags: [b]\r\n---\r\ncorpo";
    const bloco = extrairFrontmatter(texto);
    expect(bloco?.yaml).toBe("titulo: A\r\ntags: [b]");
    expect(texto.slice(bloco?.fim)).toBe("corpo");
  });

  it("sem frontmatter devolve null", () => {
    expect(extrairFrontmatter("# Título\ncorpo")).toBeNull();
    expect(extrairFrontmatter("")).toBeNull();
    expect(extrairFrontmatter("\n---\na: 1\n---\n")).toBeNull();
  });

  it("sem fechamento devolve null", () => {
    expect(extrairFrontmatter("---\na: 1\nb: 2\n")).toBeNull();
    expect(extrairFrontmatter("---\n")).toBeNull();
    expect(extrairFrontmatter("---")).toBeNull();
  });

  it("fechamento com espaços no fim vale", () => {
    const texto = "---  \na: 1\n---\t \ncorpo";
    const bloco = extrairFrontmatter(texto);
    expect(bloco?.yaml).toBe("a: 1");
    expect(texto.slice(bloco?.fim)).toBe("corpo");
  });

  it("traços no meio do texto não valem como fechamento", () => {
    expect(extrairFrontmatter("---\na: 1\nb---\n----\nc: 2\n")).toBeNull();
    const texto = "---\na: b---\n----\n---\nfim";
    const bloco = extrairFrontmatter(texto);
    expect(bloco?.yaml).toBe("a: b---\n----");
    expect(texto.slice(bloco?.fim)).toBe("fim");
  });

  it("frontmatter vazio devolve yaml vazio", () => {
    const texto = "---\n---\ncorpo";
    const bloco = extrairFrontmatter(texto);
    expect(bloco?.yaml).toBe("");
    expect(bloco?.fim).toBe(8);
    expect(texto.slice(bloco?.fim)).toBe("corpo");
  });

  it("fechamento sem quebra no fim do texto", () => {
    const texto = "---\na: 1\n---";
    const bloco = extrairFrontmatter(texto);
    expect(bloco?.yaml).toBe("a: 1");
    expect(bloco?.fim).toBe(texto.length);
  });
});
