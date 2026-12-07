import { describe, expect, it } from "vitest";
import type { EntradaArvore } from "../navegacao/apiNavegacao";
import {
  visivelNaArvore,
  ancestrais,
  caminhoAbsoluto,
  caminhoRenomeado,
  destinoDeMover,
  erroDeNome,
  filtrarPastasDestino,
  LIMITE_EXPANDIDAS,
  comPastaExpandida,
  lerExpandidas,
  linhasVisiveis,
  montarArvore,
  nomeLivre,
  pastaDe,
  renomearNoConjunto,
  serializarExpandidas,
  type NoArvore,
} from "./arvore";

/** Entrada de arquivo a partir do caminho. */
function arquivo(caminho: string): EntradaArvore {
  const segmento = caminho.split("/").pop() ?? caminho;
  const ponto = segmento.lastIndexOf(".");
  const nome = ponto > 0 ? segmento.slice(0, ponto) : segmento;
  const extensao = ponto > 0 ? segmento.slice(ponto + 1).toLowerCase() : "";
  return { caminho, nome, extensao, eh_pasta: false, tamanho: 1, mtime_ms: 0 };
}

/** Entrada de pasta a partir do caminho. */
function pasta(caminho: string): EntradaArvore {
  const nome = caminho.split("/").pop() ?? caminho;
  return { caminho, nome, extensao: "", eh_pasta: true, tamanho: 0, mtime_ms: 0 };
}

/** Rótulos de um nível da árvore. */
function rotulos(nos: NoArvore[]): string[] {
  return nos.map((n) => n.rotulo);
}

describe("arvore", () => {
  it("monta a árvore com pastas antes dos arquivos", () => {
    const raiz = montarArvore([
      arquivo("z.md"),
      arquivo("Projetos/Plano.md"),
      pasta("Anexos"),
      arquivo("Projetos/Sub/Item.md"),
      arquivo("a.md"),
    ]);
    expect(rotulos(raiz)).toEqual(["Anexos", "Projetos", "a", "z"]);
    const projetos = raiz[1];
    expect(projetos.ehPasta).toBe(true);
    expect(projetos.caminho).toBe("Projetos");
    expect(rotulos(projetos.filhos)).toEqual(["Sub", "Plano"]);
    expect(projetos.filhos[0].caminho).toBe("Projetos/Sub");
    expect(rotulos(projetos.filhos[0].filhos)).toEqual(["Item"]);
    expect(raiz[0].filhos).toEqual([]);
  });

  it("ordena com números naturais e sem diferenciar maiúsculas", () => {
    const raiz = montarArvore([arquivo("nota 10.md"), arquivo("Nota 2.md"), arquivo("nota 1.md"), arquivo("beta.md"), arquivo("Alfa.md")]);
    expect(rotulos(raiz)).toEqual(["Alfa", "beta", "nota 1", "Nota 2", "nota 10"]);
  });

  it("rótulo da nota não tem extensão e o dos outros arquivos tem", () => {
    const raiz = montarArvore([arquivo("Nota.md"), arquivo("foto.PNG"), arquivo("Quadro.canvas"), arquivo("LEIAME")]);
    expect(rotulos(raiz)).toEqual(["foto.png", "LEIAME", "Nota", "Quadro.canvas"]);
    const nota = raiz.find((n) => n.caminho === "Nota.md");
    expect(nota?.extensao).toBe("md");
    expect(raiz.find((n) => n.caminho === "foto.PNG")?.extensao).toBe("png");
  });

  it("linhas visíveis seguem as pastas expandidas", () => {
    const raiz = montarArvore([arquivo("A/B/c.md"), arquivo("A/d.md"), arquivo("e.md")]);
    expect(linhasVisiveis(raiz, new Set()).map((l) => l.no.caminho)).toEqual(["A", "e.md"]);
    const abertas = linhasVisiveis(raiz, new Set(["A", "A/B"]));
    expect(abertas.map((l) => [l.no.caminho, l.nivel])).toEqual([
      ["A", 0],
      ["A/B", 1],
      ["A/B/c.md", 2],
      ["A/d.md", 1],
      ["e.md", 0],
    ]);
    // Pasta interna expandida não aparece se a externa está recolhida.
    expect(linhasVisiveis(raiz, new Set(["A/B"])).map((l) => l.no.caminho)).toEqual(["A", "e.md"]);
  });

  it("visivelNaArvore exige todas as pastas que contêm o item abertas", () => {
    expect(visivelNaArvore("c.md", new Set())).toBe(true);
    expect(visivelNaArvore("a/b/c.md", new Set(["a", "a/b"]))).toBe(true);
    expect(visivelNaArvore("a/b/c.md", new Set(["a"]))).toBe(false);
    expect(visivelNaArvore("a/b/c.md", new Set(["a/b"]))).toBe(false);
  });

  it("ancestrais de um caminho", () => {
    expect(ancestrais("a/b/c.md")).toEqual(["a", "a/b"]);
    expect(ancestrais("c.md")).toEqual([]);
    expect(pastaDe("a/b/c.md")).toBe("a/b");
    expect(pastaDe("c.md")).toBe("");
  });

  it("destino de mover recusa a mesma pasta e a própria pasta", () => {
    expect(destinoDeMover("a/b.md", "a")).toBeNull();
    expect(destinoDeMover("a", "a")).toBeNull();
    expect(destinoDeMover("a", "a/sub")).toBeNull();
    expect(destinoDeMover("a", "ab")).toBe("ab/a");
    expect(destinoDeMover("a/b.md", "c/d")).toBe("c/d/b.md");
  });

  it("destino de mover para a raiz", () => {
    expect(destinoDeMover("a/b.md", "")).toBe("b.md");
    expect(destinoDeMover("b.md", "")).toBeNull();
    expect(destinoDeMover("a/sub", "")).toBe("sub");
  });

  it("erros de nome", () => {
    expect(erroDeNome("")).toBe("O nome não pode ficar vazio.");
    expect(erroDeNome("   ")).toBe("O nome não pode ficar vazio.");
    for (const nome of ["a/b", "a\\b", "a:b", "a*b", "a?b", 'a"b', "a<b", "a>b", "a|b"]) {
      expect(erroDeNome(nome)).toBe('O nome não pode ter / \\ : * ? " < > |.');
    }
    expect(erroDeNome(".oculto")).toBe("O nome não pode começar com ponto.");
    expect(erroDeNome("nome ")).toBe("O nome não pode terminar em espaço ou ponto.");
    expect(erroDeNome("nome.")).toBe("O nome não pode terminar em espaço ou ponto.");
    expect(erroDeNome("Plano de ação")).toBeNull();
  });

  it("caminho renomeado mantém a extensão", () => {
    expect(caminhoRenomeado("a/Velha.md", "Nova", false)).toBe("a/Nova.md");
    expect(caminhoRenomeado("a/Velha.md", "Nova.md", false)).toBe("a/Nova.md");
    expect(caminhoRenomeado("Velha.md", "Nova", false)).toBe("Nova.md");
    expect(caminhoRenomeado("a/foto.png", "retrato", false)).toBe("a/retrato.png");
    expect(caminhoRenomeado("a/foto.png", "retrato.PNG", false)).toBe("a/retrato.PNG");
    expect(caminhoRenomeado("a/LEIAME", "LEIA", false)).toBe("a/LEIA");
    expect(caminhoRenomeado("a/b", "c", true)).toBe("a/c");
    expect(caminhoRenomeado("pasta.v1", "pasta", true)).toBe("pasta");
  });

  it("nome livre numera quando já existe", () => {
    expect(nomeLivre("Sem título", ".md", new Set())).toBe("Sem título.md");
    expect(nomeLivre("Sem título", ".md", new Set(["Sem título.md"]))).toBe("Sem título 1.md");
    expect(nomeLivre("Sem título", ".md", new Set(["sem título.md", "Sem título 1.md"]))).toBe("Sem título 2.md");
    expect(nomeLivre("Nova pasta", "", new Set(["Nova pasta"]))).toBe("Nova pasta 1");
  });

  it("renomear no conjunto troca o prefixo da pasta", () => {
    const conjunto = new Set(["A", "A/B", "AB", "C", "X"]);
    expect(renomearNoConjunto(conjunto, "A", "X", true)).toEqual(["X", "X/B", "AB", "C"]);
    expect(renomearNoConjunto(["a.md", "a.md.d"], "a.md", "b.md", false)).toEqual(["b.md", "a.md.d"]);
  });

  it("expande a pasta e as que a contêm", () => {
    const texto = comPastaExpandida('["X"]', "A/B/C");
    expect(lerExpandidas(texto)).toEqual(new Set(["X", "A", "A/B", "A/B/C"]));
    expect(lerExpandidas(comPastaExpandida(null, "P"))).toEqual(new Set(["P"]));
  });

  it("expandidas lidas e gravadas com limite", () => {
    expect(lerExpandidas(null)).toEqual(new Set());
    expect(lerExpandidas("lixo")).toEqual(new Set());
    expect(lerExpandidas('{"a":1}')).toEqual(new Set());
    expect(lerExpandidas('["a", 3, "", "a", "b/c"]')).toEqual(new Set(["a", "b/c"]));
    const muitas = Array.from({ length: LIMITE_EXPANDIDAS + 20 }, (_, i) => `p${i}`);
    expect(LIMITE_EXPANDIDAS).toBe(500);
    expect(lerExpandidas(JSON.stringify(muitas)).size).toBe(LIMITE_EXPANDIDAS);
    const texto = serializarExpandidas(new Set(muitas));
    expect(JSON.parse(texto)).toHaveLength(LIMITE_EXPANDIDAS);
    expect(lerExpandidas(serializarExpandidas(new Set(["a", "b"])))).toEqual(new Set(["a", "b"]));
  });

  it("monta caminho absoluto normalizado no Windows e no POSIX", () => {
    expect(caminhoAbsoluto("C:\\Users\\Pessoa\\Documents\\Cofre", "Projetos/Nota.md")).toBe(
      "C:\\Users\\Pessoa\\Documents\\Cofre\\Projetos\\Nota.md",
    );
    expect(caminhoAbsoluto("C:/Users/Cofre/", "/Pasta/sub/item.png")).toBe(
      "C:\\Users\\Cofre\\Pasta\\sub\\item.png",
    );
    expect(caminhoAbsoluto("C:\\", "Nota.md")).toBe("C:\\Nota.md");
    expect(caminhoAbsoluto("\\\\servidor\\cofre\\", "Pasta/Nota.md")).toBe("\\\\servidor\\cofre\\Pasta\\Nota.md");
    expect(caminhoAbsoluto("/tmp/cofre/", "Pasta/Nota.md")).toBe("/tmp/cofre/Pasta/Nota.md");
    expect(caminhoAbsoluto("C:\\Cofre\\", "")).toBe("C:\\Cofre");
  });
  it("mover um arquivo não expande a pasta destino e preserva as demais expandidas (AIE-42)", () => {
    const expandidas = new Set(["a", "a/sub", "z"]);
    const destino = destinoDeMover("a/sub/nota.md", "b/c");
    expect(destino).toBe("b/c/nota.md");
    const depois = new Set(renomearNoConjunto(expandidas, "a/sub/nota.md", destino as string, false));
    expect([...depois].sort()).toEqual(["a", "a/sub", "z"]);
    expect(depois.has("b")).toBe(false);
    expect(depois.has("b/c")).toBe(false);
    // O destino fica oculto: a árvore não o revela, então a seleção não o segue.
    expect(visivelNaArvore(destino as string, depois)).toBe(false);
  });

  it("mover uma pasta expandida leva só o estado dela e dos filhos, sem abrir o destino", () => {
    const expandidas = new Set(["a", "a/sub", "z"]);
    const depois = new Set(renomearNoConjunto(expandidas, "a", "z/a", true));
    expect([...depois].sort()).toEqual(["z", "z/a", "z/a/sub"]);
    expect(visivelNaArvore("z/a/x.md", depois)).toBe(true);
    expect(visivelNaArvore("q/x.md", depois)).toBe(false);
  });

  it("filtrarPastasDestino prioriza a raiz sem filtro e pastas filtradas antes da raiz com filtro", () => {
    const pastas = ["Anexos", "Cofre/Notas", "Projetos", "Projetos/RaizLocal"];

    expect(filtrarPastasDestino(pastas, "")).toEqual(["", "Anexos", "Cofre/Notas", "Projetos", "Projetos/RaizLocal"]);
    expect(filtrarPastasDestino(pastas, "   ")).toEqual([
      "",
      "Anexos",
      "Cofre/Notas",
      "Projetos",
      "Projetos/RaizLocal",
    ]);

    expect(filtrarPastasDestino(pastas, "proj")).toEqual(["Projetos", "Projetos/RaizLocal"]);
    expect(filtrarPastasDestino(pastas, "  ANEX ")).toEqual(["Anexos"]);

    // Quando o termo casa com "(raiz do cofre)" e também com pastas, pastas vêm antes da raiz.
    expect(filtrarPastasDestino(pastas, "raiz")).toEqual(["Projetos/RaizLocal", ""]);
    expect(filtrarPastasDestino(pastas, "COFRE")).toEqual(["Cofre/Notas", ""]);

    // Quando o termo casa só com "(raiz do cofre)", devolve apenas a raiz.
    expect(filtrarPastasDestino(["Anexos", "Projetos"], "raiz")).toEqual([""]);

    // Sem correspondência em nenhuma pasta nem na raiz, devolve vazio.
    expect(filtrarPastasDestino(pastas, "inexistente")).toEqual([]);
  });
});
