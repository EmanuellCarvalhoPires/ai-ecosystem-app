import { describe, expect, it } from "vitest";
import {
  aplicarLote,
  instaladorPronto,
  LIMITE_LINHAS_TELA,
  motivoDesativado,
  rotuloSituacao,
  type EstadoConstrucao,
  type RegistroConstrucao,
} from "./construcao";

function registro(parcial: Partial<RegistroConstrucao> = {}): RegistroConstrucao {
  return {
    situacao: "concluido",
    repositorio: "C:\\repo",
    iniciado_em: "2026-12-01T10:00:00-03:00",
    terminado_em: "2026-12-01T10:05:00-03:00",
    mensagem: "Instalador pronto.",
    ultimas_linhas: [],
    instalador: "C:\\repo\\target\\release\\bundle\\nsis\\App_0.1.0_x64-setup.exe",
    versao: "0.1.0",
    ...parcial,
  };
}

function estado(parcial: Partial<EstadoConstrucao> = {}): EstadoConstrucao {
  return {
    comando: "npm run tauri build",
    repositorio: "C:\\repo",
    repositorio_valido: true,
    motivo_invalido: null,
    sugestao: null,
    rodando: false,
    registro: null,
    linhas: [],
    linhas_total: 0,
    ...parcial,
  };
}

describe("aplicarLote", () => {
  it("acrescenta as linhas novas e atualiza o total", () => {
    const r = aplicarLote({ linhas: ["a"], total: 1 }, { total: 3, linhas: ["b", "c"] });
    expect(r).toEqual({ linhas: ["a", "b", "c"], total: 3 });
  });

  it("ignora um lote que a tela já viu", () => {
    const atual = { linhas: ["a", "b"], total: 2 };
    expect(aplicarLote(atual, { total: 2, linhas: ["a", "b"] })).toBe(atual);
    expect(aplicarLote(atual, { total: 1, linhas: ["a"] })).toBe(atual);
  });

  it("só entra a parte que falta quando o lote se sobrepõe ao que já veio no estado", () => {
    const r = aplicarLote({ linhas: ["a", "b"], total: 2 }, { total: 4, linhas: ["b", "c", "d"] });
    expect(r.linhas).toEqual(["a", "b", "c", "d"]);
    expect(r.total).toBe(4);
  });

  it("guarda só as últimas linhas", () => {
    const muitas = Array.from({ length: LIMITE_LINHAS_TELA }, (_, i) => String(i));
    const r = aplicarLote({ linhas: muitas, total: muitas.length }, { total: muitas.length + 2, linhas: ["x", "y"] });
    expect(r.linhas).toHaveLength(LIMITE_LINHAS_TELA);
    expect(r.linhas.at(-1)).toBe("y");
    expect(r.linhas[0]).toBe("2");
  });
});

describe("motivoDesativado", () => {
  it("explica quando não há repositório configurado", () => {
    expect(motivoDesativado(estado({ repositorio: null, repositorio_valido: false }))).toMatch(
      /Escolha a pasta do repositório/,
    );
  });

  it("mostra o motivo da validação quando a pasta não serve", () => {
    expect(
      motivoDesativado(estado({ repositorio_valido: false, motivo_invalido: "falta o Cargo.toml" })),
    ).toBe("falta o Cargo.toml");
  });

  it("bloqueia um segundo build", () => {
    expect(motivoDesativado(estado({ rodando: true }))).toMatch(/em andamento/);
  });

  it("libera com repositório válido e nenhum build rodando", () => {
    expect(motivoDesativado(estado())).toBeNull();
  });
});

describe("instaladorPronto", () => {
  it("só vale para build concluído com instalador", () => {
    expect(instaladorPronto(estado({ registro: registro() }))?.versao).toBe("0.1.0");
    expect(instaladorPronto(estado({ registro: registro({ situacao: "erro" }) }))).toBeNull();
    expect(instaladorPronto(estado({ registro: registro({ instalador: null }) }))).toBeNull();
    expect(instaladorPronto(estado())).toBeNull();
  });
});

describe("rotuloSituacao", () => {
  it("dá um rótulo para cada situação", () => {
    expect(rotuloSituacao("concluido")).toBe("Instalador pronto");
    expect(rotuloSituacao("interrompido")).toMatch(/interrompido/);
  });
});
