// As três fixtures são trechos reais do cofre, literais em fixturesCanvas.ts (sem ler disco).
import { describe, expect, it } from "vitest";
import {
  ErroCanvas,
  analisarArquivoCanvas,
  estiloPredominante,
  novoItem,
  serializarCanvas,
} from "./formatoCanvas";
import { FIXTURE_A, FIXTURE_B, FIXTURE_C } from "./fixturesCanvas";

describe("formatoCanvas", () => {
  it("ida e volta sem mudança devolve o mesmo texto", () => {
    for (const texto of [FIXTURE_A, FIXTURE_B, FIXTURE_C]) {
      const arquivo = analisarArquivoCanvas(texto);
      expect(arquivo.modo).toBe("obsidian");
      expect(arquivo.indentacao).toBe("\t");
      expect(arquivo.finalComQuebra).toBe(false);
      expect(serializarCanvas(arquivo)).toBe(texto);
    }
    const a = analisarArquivoCanvas(FIXTURE_A);
    expect(a.chavesTopo).toEqual(["nodes", "edges", "metadata"]);
    expect(a.nos.map((n) => n.estilo)).toEqual(["linha", "bloco", "bloco"]);
    expect(a.ligacoes).toEqual([]);
  });

  it("item alterado é reescrito no mesmo estilo e os outros ficam iguais", () => {
    const arquivo = analisarArquivoCanvas(FIXTURE_A);
    arquivo.nos[1].dados.x = -570;
    const saida = serializarCanvas(arquivo);
    const antes = FIXTURE_A.split("\n");
    const depois = saida.split("\n");
    expect(depois.length).toBe(antes.length);
    const diferentes = depois.filter((linha, i) => linha !== antes[i]);
    expect(diferentes).toEqual(["\t\t\t\"x\":-570,"]);
  });

  it("item em linha alterado continua em uma linha", () => {
    const arquivo = analisarArquivoCanvas(FIXTURE_C);
    arquivo.nos[1].dados.y = 12340;
    const saida = serializarCanvas(arquivo);
    const antes = FIXTURE_C.split("\n");
    const depois = saida.split("\n");
    expect(depois.length).toBe(antes.length);
    const diferentes = depois.filter((linha, i) => linha !== antes[i]);
    expect(diferentes).toEqual([
      "\t\t{\"id\":\"831142005458bac7\",\"type\":\"text\",\"text\":\"develop\",\"x\":10,\"y\":12340,\"width\":250,\"height\":60,\"color\":\"5\"},",
    ]);
  });

  it("chave desconhecida e ordem sobrevivem", () => {
    const arquivo = analisarArquivoCanvas(FIXTURE_B);
    arquivo.nos[0].dados.zzz = 1;
    const saida = serializarCanvas(arquivo);
    expect(saida).toContain("\t\t\t\"label\":\"8. Erros a evitar na implementação (uso real de 22/10 a 11/11)\",\n\t\t\t\"zzz\":1\n\t\t},");
    const relido = analisarArquivoCanvas(saida);
    expect(Object.keys(relido.nos[0].dados)).toEqual([
      "id",
      "type",
      "styleAttributes",
      "x",
      "y",
      "width",
      "height",
      "color",
      "label",
      "zzz",
    ]);
    // A ligação do Advanced Canvas mantém as chaves dela, na ordem.
    expect(Object.keys(relido.ligacoes[0].dados)).toEqual([
      "id",
      "styleAttributes",
      "toFloating",
      "fromFloating",
      "fromNode",
      "fromSide",
      "toNode",
      "toSide",
      "label",
    ]);
    // Sem a chave nova, volta ao texto original.
    delete relido.nos[0].dados.zzz;
    expect(serializarCanvas(relido)).toBe(FIXTURE_B);
  });

  it("item novo usa o estilo predominante", () => {
    const c = analisarArquivoCanvas(FIXTURE_C);
    expect(estiloPredominante(c.nos)).toBe("linha");
    c.nos.push(novoItem({ id: "novo", type: "text", text: "x", x: 0, y: 0, width: 10, height: 10 }, estiloPredominante(c.nos)));
    expect(serializarCanvas(c)).toContain(
      ",\n\t\t{\"id\":\"novo\",\"type\":\"text\",\"text\":\"x\",\"x\":0,\"y\":0,\"width\":10,\"height\":10}\n\t],",
    );

    const a = analisarArquivoCanvas(FIXTURE_A);
    expect(estiloPredominante(a.nos)).toBe("bloco");
    a.ligacoes.push(novoItem({ id: "l1", fromNode: "a", toNode: "b" }, estiloPredominante(a.nos)));
    expect(serializarCanvas(a)).toContain(
      "\t\"edges\":[\n\t\t{\n\t\t\t\"id\":\"l1\",\n\t\t\t\"fromNode\":\"a\",\n\t\t\t\"toNode\":\"b\"\n\t\t}\n\t],",
    );
    expect(estiloPredominante([])).toBe("bloco");
  });

  it("lista vazia sai como colchetes juntos", () => {
    const b = analisarArquivoCanvas(FIXTURE_B);
    b.ligacoes = [];
    const saida = serializarCanvas(b);
    expect(saida).toContain("\n\t],\n\t\"edges\":[],\n\t\"metadata\":{");
    expect(analisarArquivoCanvas(saida).modo).toBe("obsidian");
  });

  it("json com espaços vira modo genérico", () => {
    const objeto = JSON.parse(FIXTURE_C) as unknown;
    const texto = JSON.stringify(objeto, null, 2);
    const arquivo = analisarArquivoCanvas(texto);
    expect(arquivo.modo).toBe("generico");
    expect(arquivo.indentacao).toBe("  ");
    expect(serializarCanvas(arquivo)).toBe(texto);
    arquivo.nos[0].dados.x = 5;
    const saida = serializarCanvas(arquivo);
    expect(saida).toContain("\n      \"x\": 5,\n");
    expect(saida.split("\n").length).toBe(texto.split("\n").length);
  });

  it("json inválido lança ErroCanvas", () => {
    expect(() => analisarArquivoCanvas("{\"nodes\":[")).toThrow(ErroCanvas);
    expect(() => analisarArquivoCanvas("{\"nodes\":[")).toThrow(/O arquivo não é um JSON válido: erro na linha \d+, coluna \d+\./);
    expect(() => analisarArquivoCanvas("[]")).toThrow("O canvas precisa ser um objeto JSON.");
    expect(() => analisarArquivoCanvas("{\"nodes\":{}}")).toThrow(ErroCanvas);
    const vazio = analisarArquivoCanvas("{}");
    expect(vazio.nos).toEqual([]);
    expect(vazio.ligacoes).toEqual([]);
  });

  it("quebra final é preservada", () => {
    const texto = FIXTURE_A + "\n";
    const arquivo = analisarArquivoCanvas(texto);
    expect(arquivo.modo).toBe("obsidian");
    expect(arquivo.finalComQuebra).toBe(true);
    expect(serializarCanvas(arquivo)).toBe(texto);
    arquivo.nos[0].dados.x = -601;
    expect(serializarCanvas(arquivo).endsWith("\n\t}\n}\n")).toBe(true);
  });
});
