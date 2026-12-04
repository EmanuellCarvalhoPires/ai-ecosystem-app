import { describe, expect, it } from "vitest";

describe("importação do CodeMirror", () => {
  it("importa os pacotes do CodeMirror em ambiente node", async () => {
    const modulos = [
      await import("@codemirror/state"),
      await import("@codemirror/view"),
      await import("@codemirror/commands"),
      await import("@codemirror/language"),
      await import("@codemirror/lang-markdown"),
      await import("@codemirror/autocomplete"),
      await import("@codemirror/merge"),
      await import("@lezer/markdown"),
      await import("@lezer/highlight"),
      await import("@lezer/common"),
    ];
    expect(modulos).toHaveLength(10);
    for (const modulo of modulos) {
      expect(Object.keys(modulo).length).toBeGreaterThan(0);
    }
  });
});
