import { describe, expect, it } from "vitest";
import { lerModoHtml } from "./modoHtml";

describe("modoHtml", () => {
  it("devolve o modo salvo quando é válido", () => {
    expect(lerModoHtml("previa")).toBe("previa");
    expect(lerModoHtml("codigo")).toBe("codigo");
    expect(lerModoHtml("lado")).toBe("lado");
  });

  it("volta ao lado a lado quando não há valor ou ele é inválido", () => {
    expect(lerModoHtml(null)).toBe("lado");
    expect(lerModoHtml("")).toBe("lado");
    expect(lerModoHtml("qualquer")).toBe("lado");
  });
});
