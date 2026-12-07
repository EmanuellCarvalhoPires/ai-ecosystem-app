import { describe, expect, it } from "vitest";
import { contarMudancas, diffLinhas, recortarDiff, rotuloCopiaAcao, textoNovoDoDiff, textoParaCopiarAcao } from "./diffBusca";

describe("diffLinhas", () => {
  it("texto igual: tudo igual", () => {
    expect(diffLinhas("a\nb", "a\nb").every((l) => l.tipo === "igual")).toBe(true);
  });

  it("criação (texto atual vazio): tudo adicionado", () => {
    const d = diffLinhas("", "um\ndois");
    expect(d).toEqual([
      { tipo: "adicionada", texto: "um" },
      { tipo: "adicionada", texto: "dois" },
    ]);
  });

  it("troca de uma linha no meio", () => {
    const d = diffLinhas("a\nb\nc", "a\nB\nc");
    expect(d.map((l) => `${l.tipo[0]}:${l.texto}`)).toEqual(["i:a", "r:b", "a:B", "i:c"]);
    expect(contarMudancas(d)).toEqual({ adicionadas: 1, removidas: 1 });
  });

  it("acréscimo no fim e remoção no começo", () => {
    expect(diffLinhas("a", "a\nb").map((l) => l.tipo)).toEqual(["igual", "adicionada"]);
    expect(diffLinhas("x\na", "a").map((l) => l.tipo)).toEqual(["removida", "igual"]);
  });

  it("aceita fim de linha do Windows", () => {
    expect(diffLinhas("a\r\nb", "a\nb").every((l) => l.tipo === "igual")).toBe(true);
  });

  it("textos enormes caem em 'tudo saiu, tudo entrou' sem travar", () => {
    const a = Array.from({ length: 700 }, (_, i) => `a${i}`).join("\n");
    const b = Array.from({ length: 700 }, (_, i) => `b${i}`).join("\n");
    const d = diffLinhas(a, b);
    expect(contarMudancas(d)).toEqual({ adicionadas: 700, removidas: 700 });
  });
});

describe("recortarDiff", () => {
  it("mantém o contexto em volta da mudança e resume o resto", () => {
    const antigo = Array.from({ length: 20 }, (_, i) => `l${i}`).join("\n");
    const novo = antigo.replace("l10", "L10");
    const trechos = recortarDiff(diffLinhas(antigo, novo), 2);
    const separadores = trechos.filter((t) => t.separador === true);
    expect(separadores).toHaveLength(2);
    expect(separadores[0]).toEqual({ separador: true, ocultas: 8 });
    // 2 de contexto antes, a remoção, a adição e 2 depois.
    expect(trechos.filter((t) => t.separador !== true)).toHaveLength(6);
  });

  it("sem mudança, só um separador", () => {
    expect(recortarDiff(diffLinhas("a\nb", "a\nb"))).toEqual([{ separador: true, ocultas: 2 }]);
  });
});

describe("textoParaCopiarAcao (AIE-172)", () => {
  it("copia só o conteúdo proposto na criação, sem rótulos Adicionada:/+", () => {
    const conteudo = "# Relatório\n- Cópia 1\n- Cópia 2\n- Cópia 3";
    const texto = textoParaCopiarAcao({
      tipo: "criar_arquivo",
      caminho: "Relatorio.md",
      conteudo,
      comando: null,
    });
    expect(texto).toBe(conteudo);
    expect(texto).not.toContain("Adicionada:");
  });

  it("copia só o conteúdo proposto na edição, sem rótulos Adicionada:/Removida:", () => {
    const conteudo = "linha 1\nlinha 2 alterada\nlinha 3";
    const texto = textoParaCopiarAcao({
      tipo: "editar_arquivo",
      caminho: "nota.md",
      conteudo,
      comando: null,
    });
    expect(texto).toBe(conteudo);
    expect(texto).not.toContain("Adicionada:");
    expect(texto).not.toContain("Removida:");
  });

  it("copia o comando exato em executar_comando e o caminho em apagar", () => {
    expect(
      textoParaCopiarAcao({
        tipo: "executar_comando",
        caminho: null,
        conteudo: null,
        comando: "cp a.txt b.txt && cp c.txt d.txt",
      }),
    ).toBe("cp a.txt b.txt && cp c.txt d.txt");

    expect(
      textoParaCopiarAcao({
        tipo: "apagar",
        caminho: "C:\\Cofre\\antiga.md",
        conteudo: null,
        comando: null,
      }),
    ).toBe("C:\\Cofre\\antiga.md");

    expect(
      textoParaCopiarAcao({
        tipo: "abrir_programa",
        caminho: "C:\\Tools\\script.ps1",
        conteudo: null,
        comando: null,
      }),
    ).toBe("C:\\Tools\\script.ps1");
  });

  it("retorna null quando não há conteúdo nem comando/caminho copiável", () => {
    expect(textoParaCopiarAcao({ tipo: "criar_arquivo", caminho: null, conteudo: "", comando: null })).toBeNull();
    expect(textoParaCopiarAcao({ tipo: "executar_comando", caminho: null, conteudo: null, comando: "" })).toBeNull();
    expect(textoParaCopiarAcao({ tipo: "apagar", caminho: null, conteudo: null, comando: null })).toBeNull();
    expect(textoParaCopiarAcao({ tipo: "abrir_programa", caminho: null, conteudo: null, comando: null })).toBeNull();
  });

  it("retorna rótulos acessíveis coerentes por tipo de ação", () => {
    expect(rotuloCopiaAcao("criar_arquivo")).toBe("o conteúdo proposto");
    expect(rotuloCopiaAcao("editar_arquivo")).toBe("o conteúdo proposto");
    expect(rotuloCopiaAcao("executar_comando")).toBe("o comando");
    expect(rotuloCopiaAcao("apagar")).toBe("o caminho");
    expect(rotuloCopiaAcao("abrir_programa")).toBe("o caminho");
  });
});

describe("textoNovoDoDiff (AIE-172)", () => {
  it("reconstrói o texto proposto ignorando linhas removidas e separadores", () => {
    const trechos = recortarDiff(diffLinhas("a\nb\nc\nd\ne\nf\ng", "a\nb\nc\nD\ne\nf\ng"), 1);
    expect(textoNovoDoDiff(trechos)).toBe("c\nD\ne");
  });
});
