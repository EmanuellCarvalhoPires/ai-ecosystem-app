import { describe, expect, it } from "vitest";
import type { LinhaArvore, NoArvore } from "./arvore";
import {
  SELECAO_VAZIA,
  alternarSelecao,
  destinoLoteValido,
  filtrarRaizesSelecionadas,
  podarSelecao,
  selecaoParaMenuContexto,
  selecionarIntervalo,
  selecionarUnico,
} from "./selecaoArvore";

function arquivo(caminho: string): NoArvore {
  const nome = caminho.split("/").pop() ?? caminho;
  return { caminho, rotulo: nome.replace(/\.md$/, ""), ehPasta: false, extensao: "md", filhos: [] };
}

function pasta(caminho: string, filhos: NoArvore[] = []): NoArvore {
  const nome = caminho.split("/").pop() ?? caminho;
  return { caminho, rotulo: nome, ehPasta: true, extensao: "", filhos };
}

describe("selecaoArvore", () => {
  const p = pasta("Notas");
  const n1 = arquivo("Notas/a.md");
  const n2 = arquivo("Notas/b.md");
  const n3 = arquivo("Notas/c.md");
  const n4 = arquivo("d.md");
  const linhas: LinhaArvore[] = [
    { no: p, nivel: 0 },
    { no: n1, nivel: 1 },
    { no: n2, nivel: 1 },
    { no: n3, nivel: 1 },
    { no: n4, nivel: 0 },
  ];

  it("seleciona um item e alterna itens com Ctrl+clique", () => {
    let estado = selecionarUnico("Notas/a.md");
    expect([...estado.selecionados]).toEqual(["Notas/a.md"]);
    expect(estado.ancora).toBe("Notas/a.md");

    estado = alternarSelecao(estado, "Notas/c.md");
    expect([...estado.selecionados]).toEqual(["Notas/a.md", "Notas/c.md"]);
    expect(estado.ancora).toBe("Notas/c.md");

    estado = alternarSelecao(estado, "Notas/a.md");
    expect([...estado.selecionados]).toEqual(["Notas/c.md"]);
    expect(estado.foco).toBe("Notas/a.md");
  });

  it("seleciona intervalo contínuo entre âncora e destino com Shift+clique", () => {
    const inicial = selecionarUnico("Notas/a.md");
    const intervalo = selecionarIntervalo(inicial, linhas, "Notas/c.md");
    expect([...intervalo.selecionados]).toEqual(["Notas/a.md", "Notas/b.md", "Notas/c.md"]);
    expect(intervalo.ancora).toBe("Notas/a.md");
    expect(intervalo.foco).toBe("Notas/c.md");

    // Novo Shift+clique para cima ajusta o intervalo preservando a mesma âncora.
    const invertido = selecionarIntervalo(intervalo, linhas, "Notas");
    expect([...invertido.selecionados]).toEqual(["Notas", "Notas/a.md"]);
    expect(invertido.ancora).toBe("Notas/a.md");

    // Ctrl+Shift+clique acrescenta o intervalo entre a âncora ("d.md") e o destino ("Notas/b.md").
    const somado = selecionarIntervalo(selecionarUnico("d.md"), linhas, "Notas/b.md", true);
    expect(new Set(somado.selecionados)).toEqual(new Set(["Notas/b.md", "Notas/c.md", "d.md"]));
  });

  it("preserva seleção múltipla no clique direito dentro dela e substitui fora dela", () => {
    const multi = alternarSelecao(selecionarUnico("Notas/a.md"), "Notas/b.md");
    const dentro = selecaoParaMenuContexto(multi, "Notas/b.md");
    expect([...dentro.selecionados]).toEqual(["Notas/a.md", "Notas/b.md"]);

    const fora = selecaoParaMenuContexto(multi, "d.md");
    expect([...fora.selecionados]).toEqual(["d.md"]);
  });

  it("poda caminhos que saíram da árvore e filtra raízes de pastas selecionadas", () => {
    const nos = new Map<string, NoArvore>([
      ["Notas", p],
      ["Notas/a.md", n1],
      ["d.md", n4],
    ]);
    const podado = podarSelecao(
      {
        selecionados: new Set(["Notas/a.md", "Notas/removida.md"]),
        ancora: "Notas/removida.md",
        foco: "Notas/a.md",
      },
      nos,
    );
    expect([...podado.selecionados]).toEqual(["Notas/a.md"]);
    expect(podado.ancora).toBeNull();
    expect(podado.foco).toBe("Notas/a.md");
    expect(podarSelecao(SELECAO_VAZIA, nos)).toBe(SELECAO_VAZIA);

    const raizes = filtrarRaizesSelecionadas([p, n1, n2, n4]);
    expect(raizes.map((n) => n.caminho)).toEqual(["Notas", "d.md"]);
  });

  it("valida destino em lote recusando mover pasta para si ou seus descendentes", () => {
    expect(destinoLoteValido([n1, n4], "")).toBe(true);
    expect(destinoLoteValido([p, n4], "")).toBe(false);
    expect(destinoLoteValido([n1, n2], "Notas")).toBe(false);
    expect(destinoLoteValido([p, n4], "Notas")).toBe(false);
    expect(destinoLoteValido([p, n4], "Notas/Sub")).toBe(false);
    expect(destinoLoteValido([p, n1], "Arquivo")).toBe(true);
  });
});
