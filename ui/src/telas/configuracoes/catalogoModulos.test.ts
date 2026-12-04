import { describe, expect, it } from "vitest";
import { situacaoCatalogo } from "./catalogoModulos";

const sticky = { id: "sticky-foco-ditado", versao: "0.1.0" };
const grafo = { id: "grafo-codigo", versao: "0.1.0" };

describe("situacaoCatalogo", () => {
  it("pede instalar quando o módulo ainda não está na lista local", () => {
    expect(situacaoCatalogo(sticky, [])).toBe("instalar");
    expect(situacaoCatalogo(sticky, [grafo])).toBe("instalar");
  });

  it("marca como instalado quando o id e a versão coincidem", () => {
    expect(situacaoCatalogo(sticky, [sticky, grafo])).toBe("instalado");
  });

  it("pede atualizar quando o id existe com outra versão", () => {
    expect(situacaoCatalogo({ id: sticky.id, versao: "0.2.0" }, [sticky])).toBe("atualizar");
    expect(situacaoCatalogo({ id: sticky.id, versao: "0.0.9" }, [sticky])).toBe("atualizar");
  });
});
