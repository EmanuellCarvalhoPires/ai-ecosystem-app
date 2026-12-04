import { describe, expect, it } from "vitest";
import { proximaAba } from "./BarraAbas";

describe("proximaAba", () => {
  it("anda com as setas em ciclo", () => {
    expect(proximaAba(3, 0, "ArrowRight")).toBe(1);
    expect(proximaAba(3, 2, "ArrowRight")).toBe(0);
    expect(proximaAba(3, 0, "ArrowLeft")).toBe(2);
  });

  it("Home e End vão às pontas", () => {
    expect(proximaAba(4, 2, "Home")).toBe(0);
    expect(proximaAba(4, 1, "End")).toBe(3);
  });

  it("ignora outras teclas e a lista vazia", () => {
    expect(proximaAba(3, 1, "a")).toBeNull();
    expect(proximaAba(0, 0, "ArrowRight")).toBeNull();
  });
});
