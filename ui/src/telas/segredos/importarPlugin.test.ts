import { describe, expect, it } from "vitest";
import { mensagemImportacaoPlugin } from "./importarPlugin";

describe("mensagemImportacaoPlugin", () => {
  it("resume quantidades sem listar valores", () => {
    expect(
      mensagemImportacaoPlugin({
        segredos_importados: 2,
        valores_importados: 1,
        ignorados: [],
      }),
    ).toBe("Importação concluída: 2 credenciais e 1 value.");
  });

  it("usa o singular e cita os nomes que já existiam", () => {
    expect(
      mensagemImportacaoPlugin({
        segredos_importados: 1,
        valores_importados: 0,
        ignorados: ["JIRA_TOKEN"],
      }),
    ).toBe(
      "Importação concluída: 1 credencial e 0 values. Já existiam e foram mantidos: JIRA_TOKEN.",
    );
  });
});
