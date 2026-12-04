import { describe, expect, it } from "vitest";
import { lerRgb } from "./barraTitulo";

describe("lerRgb", () => {
  it("lê rgb e rgba", () => {
    expect(lerRgb("rgb(24, 26, 31)")).toEqual([24, 26, 31]);
    expect(lerRgb("rgba(10, 20, 30, 0.5)")).toEqual([10, 20, 30]);
  });

  it("recusa formatos que não são rgb", () => {
    expect(lerRgb("color(srgb 0.1 0.2 0.3)")).toBeNull();
    expect(lerRgb("")).toBeNull();
  });
});
