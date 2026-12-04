import { describe, expect, it } from "vitest";
import {
  caminhoPrevistoDocumento,
  detectarFormatoModelo,
  formatosSaidaPara,
  nomeBaseDoModelo,
  podeGerarDocumento,
  podeValidarModelo,
  resumirValidacaoModelo,
} from "./gerarDocumento";

describe("gerarDocumento", () => {
  it("detecta os formatos de modelo suportados e recusa extensões inválidas", () => {
    expect(detectarFormatoModelo("C:\\modelos\\contrato.md")).toBe("md");
    expect(detectarFormatoModelo("/tmp/pagina.HTML")).toBe("html");
    expect(detectarFormatoModelo("modelo.htm")).toBe("html");
    expect(detectarFormatoModelo("dados.json")).toBe("json");
    expect(detectarFormatoModelo("notas.txt")).toBe("txt");
    expect(detectarFormatoModelo("planilha.xlsx")).toBe("xlsx");
    expect(detectarFormatoModelo("proposta.docx")).toBe("docx");

    expect(detectarFormatoModelo("C:\\pasta.com.ponto\\sem_ext")).toBeNull();
    expect(detectarFormatoModelo("arquivo.pdf")).toBeNull();
    expect(detectarFormatoModelo("   ")).toBeNull();
  });

  it("lista apenas os formatos de saída compatíveis com cada origem", () => {
    expect(formatosSaidaPara("md")).toEqual(["md", "docx", "pdf", "html", "txt"]);
    expect(formatosSaidaPara("html")).toEqual(["html", "pdf"]);
    expect(formatosSaidaPara("txt")).toEqual(["txt"]);
    expect(formatosSaidaPara("json")).toEqual(["json"]);
    expect(formatosSaidaPara("docx")).toEqual(["docx"]);
    expect(formatosSaidaPara("xlsx")).toEqual(["xlsx"]);
    expect(formatosSaidaPara(null)).toEqual([]);
  });

  it("extrai o nome base do modelo sem extensão", () => {
    expect(nomeBaseDoModelo("C:\\docs\\Contrato Cliente.docx")).toBe("Contrato Cliente");
    expect(nomeBaseDoModelo("/home/user/relatorio.md")).toBe("relatorio");
    expect(nomeBaseDoModelo("")).toBe("documento");
  });

  it("monta o caminho previsto respeitando proteção .7z e nome customizado", () => {
    expect(
      caminhoPrevistoDocumento({
        caminhoModelo: "C:\\modelos\\contrato.md",
        nomeArquivo: "",
        pastaDestino: "C:\\saida",
        formatoSaida: "pdf",
        proteger: true,
      }),
    ).toBe("C:\\saida\\contrato.7z");

    expect(
      caminhoPrevistoDocumento({
        caminhoModelo: "C:\\modelos\\contrato.md",
        nomeArquivo: "Contrato_Final",
        pastaDestino: "C:\\saida\\",
        formatoSaida: "pdf",
        proteger: false,
      }),
    ).toBe("C:\\saida\\Contrato_Final.pdf");

    expect(
      caminhoPrevistoDocumento({
        caminhoModelo: "modelo.html",
        nomeArquivo: "",
        pastaDestino: null,
        formatoSaida: "html",
        proteger: true,
      }),
    ).toBe("…\\modelo.7z");
  });

  it("valida pré-requisitos para validar e gerar documento", () => {
    expect(podeValidarModelo({ caminhoModelo: "", formatoOrigem: null }).pode).toBe(false);
    expect(podeValidarModelo({ caminhoModelo: "x.pdf", formatoOrigem: null }).pode).toBe(false);
    expect(podeValidarModelo({ caminhoModelo: "x.md", formatoOrigem: "md" }).pode).toBe(true);

    expect(
      podeGerarDocumento({
        caminhoModelo: "x.md",
        formatoOrigem: "md",
        formatoSaida: "pdf",
        pastaDestino: null,
        validacao: null,
      }),
    ).toEqual({ pode: false, motivo: "Escolha a pasta de destino." });

    expect(
      podeGerarDocumento({
        caminhoModelo: "x.md",
        formatoOrigem: "md",
        formatoSaida: "pdf",
        pastaDestino: "C:\\saida",
        validacao: {
          valido: false,
          formato: "",
          chaves_usadas: [],
          total_referencias: 0,
          problemas: [{ referencia: "{{X.y}}", motivo: "Não encontrado" }],
          mensagem: "1 problema",
        },
      }),
    ).toEqual({
      pode: false,
      motivo: "Corrija os problemas nas referências do modelo antes de gerar.",
    });

    expect(
      podeGerarDocumento({
        caminhoModelo: "x.md",
        formatoOrigem: "md",
        formatoSaida: "pdf",
        pastaDestino: "C:\\saida",
        validacao: {
          valido: true,
          formato: "pdf",
          chaves_usadas: ["Cliente.cnpj"],
          total_referencias: 2,
          problemas: [],
          mensagem: null,
        },
      }),
    ).toEqual({ pode: true, motivo: null });
  });

  it("resume o resultado da validação dry_run", () => {
    expect(
      resumirValidacaoModelo({
        valido: true,
        formato: "docx",
        chaves_usadas: ["Cliente.cnpj", "Cliente.razao"],
        total_referencias: 3,
        problemas: [],
        mensagem: null,
      }),
    ).toBe("Modelo válido: 3 referências encontradas (2 campos distintos).");

    expect(
      resumirValidacaoModelo({
        valido: true,
        formato: "txt",
        chaves_usadas: [],
        total_referencias: 0,
        problemas: [],
        mensagem: null,
      }),
    ).toBe("Modelo válido. Nenhuma referência de agrupamento encontrada.");

    expect(
      resumirValidacaoModelo({
        valido: false,
        formato: "",
        chaves_usadas: [],
        total_referencias: 0,
        problemas: [{ referencia: "{{secret:TOK}}", motivo: "Proibido" }],
        mensagem: null,
      }),
    ).toBe("1 problema encontrado nas referências do modelo.");
  });
});
