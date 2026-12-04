import { describe, expect, it } from "vitest";
import { familiaDoAgente, nomeDaFamiliaAgente } from "./AgentBadge";

describe("família do agente", () => {
  it("reconhece o Grok Build pelo id e pelo nome", () => {
    expect(familiaDoAgente("grok")).toBe("grok");
    expect(familiaDoAgente("Grok Build")).toBe("grok");
    expect(familiaDoAgente("grok_build")).toBe("grok");
    expect(nomeDaFamiliaAgente("grok")).toBe("Grok Build");
  });

  it("mantém as famílias que já existiam", () => {
    expect(familiaDoAgente("claude")).toBe("claude");
    expect(familiaDoAgente("antigravity")).toBe("antigravity");
    expect(familiaDoAgente("gemini-cli")).toBe("gemini");
    expect(familiaDoAgente("ia-local")).toBe("ia-local");
    expect(familiaDoAgente("x")).toBe("outro");
  });
});
