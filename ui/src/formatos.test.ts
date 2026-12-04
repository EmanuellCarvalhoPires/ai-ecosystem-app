import { describe, expect, it } from "vitest";
import {
  descricaoAlvo,
  formatarBytes,
  formatarDuracao,
  formatarInteiro,
  formatarMomento,
  formatarTokens,
  resumirSessao,
  rotuloAcao,
  rotuloDestino,
} from "./formatos";

describe("formatarMomento", () => {
  it("formata no fuso local", () => {
    expect(formatarMomento(new Date(2026, 10, 13, 9, 5, 7).toISOString())).toBe("13/11 09:05:07");
  });
  it("devolve o texto se inválido", () => {
    expect(formatarMomento("lixo")).toBe("lixo");
  });
});

describe("formatarDuracao", () => {
  it("usa ms abaixo de 1 s", () => {
    expect(formatarDuracao(0)).toBe("0 ms");
    expect(formatarDuracao(999)).toBe("999 ms");
  });
  it("usa segundos com vírgula", () => {
    expect(formatarDuracao(1000)).toBe("1,0 s");
    expect(formatarDuracao(2300)).toBe("2,3 s");
  });
});

describe("formatarBytes", () => {
  it("formata B, KB e MB", () => {
    expect(formatarBytes(0)).toBe("0 B");
    expect(formatarBytes(1023)).toBe("1023 B");
    expect(formatarBytes(1024)).toBe("1,0 KB");
    expect(formatarBytes(2048)).toBe("2,0 KB");
    expect(formatarBytes(1048576)).toBe("1,0 MB");
    expect(formatarBytes(1572864)).toBe("1,5 MB");
  });
});

describe("resumirSessao", () => {
  it("trata null, curta e longa", () => {
    expect(resumirSessao(null)).toBe("-");
    expect(resumirSessao("abc")).toBe("abc");
    expect(resumirSessao("12345678")).toBe("12345678");
    expect(resumirSessao("123456789")).toBe("12345678…");
    expect(resumirSessao("abcdef", 3)).toBe("abc…");
  });
});

describe("rotuloDestino", () => {
  it("traduz os conhecidos e repete os outros", () => {
    expect(rotuloDestino("plugin")).toBe("Legado");
    expect(rotuloDestino("servico")).toBe("Serviço");
    expect(rotuloDestino("sombra")).toBe("Sombra");
    expect(rotuloDestino("indisponivel")).toBe("Indisponível");
    expect(rotuloDestino("politica")).toBe("Política");
    expect(rotuloDestino("porteiro")).toBe("Porteiro");
    expect(rotuloDestino("xyz")).toBe("xyz");
  });
});

describe("rotuloAcao e descricaoAlvo", () => {
  it("traduz", () => {
    expect(rotuloAcao("permitir")).toBe("Permitir");
    expect(rotuloAcao("aprovar")).toBe("Pedir aprovação");
    expect(rotuloAcao("negar")).toBe("Negar");
    expect(descricaoAlvo("app")).toBe("Conectado ao app");
    expect(descricaoAlvo("obsidian")).toBe("Registro legado");
    expect(descricaoAlvo("outro")).toBe("Outro servidor");
  });
});

describe("formatarTokens", () => {
  it("marca a estimativa como aproximada e separa milhares", () => {
    expect(formatarTokens(0)).toBe("~0 tokens");
    expect(formatarTokens(1)).toBe("~1 token");
    expect(formatarTokens(250.4)).toBe("~250 tokens");
    expect(formatarTokens(10_000)).toBe("~10.000 tokens");
  });
  it("formatarInteiro separa milhares com ponto", () => {
    expect(formatarInteiro(999)).toBe("999");
    expect(formatarInteiro(1234567)).toBe("1.234.567");
    expect(formatarInteiro(-4000)).toBe("-4.000");
  });
});
