import { describe, expect, it } from "vitest";
import { nomeDeBranchSugerido, resumoParaCompartilhar, slugDoTitulo } from "./rodape";

describe("rodape", () => {
  it("nome de branch sugerido", () => {
    expect(nomeDeBranchSugerido("AIE-1", "Dashboard de armazenamento do cofre")).toBe(
      "feature/aie-1-dashboard-de-armazenamento-do-cofre",
    );
    expect(nomeDeBranchSugerido(undefined, "Dashboard de armazenamento do cofre")).toBe(
      "feature/kb-dashboard-de-armazenamento-do-cofre",
    );
    expect(nomeDeBranchSugerido(null, "Ação rápida!")).toBe("feature/kb-acao-rapida");

    const tituloLongo =
      "Implementar integração completa com múltiplas instâncias e validação de prefixos";
    const slug = slugDoTitulo(tituloLongo);
    expect(slug.length).toBeLessThanOrEqual(40);
    expect(slug.endsWith("-")).toBe(false);
    expect(nomeDeBranchSugerido("PROJ-99", tituloLongo)).toBe(`feature/proj-99-${slug}`);
  });

  it("resumo para compartilhar", () => {
    expect(
      resumoParaCompartilhar({
        key: "LIS-24",
        title: "Fazer X",
        fileTitle: "LIS-24 Fazer X",
        status: "Pendente",
        description: "Texto",
      }),
    ).toBe("*[LIS-24] Fazer X*\nLista: Pendente\n\nTexto");

    expect(
      resumoParaCompartilhar({
        key: "LIS-24",
        title: "Fazer X",
        fileTitle: "LIS-24 Fazer X",
        status: "Pendente",
        description: "",
      }),
    ).toBe("*[LIS-24] Fazer X*\nLista: Pendente");

    expect(
      resumoParaCompartilhar({
        title: "Sem chave",
        fileTitle: "Sem chave",
        status: "Backlog",
        description: "",
      }),
    ).toBe("*Sem chave*\nLista: Backlog");
  });
});
