import { describe, expect, it } from "vitest";
import { avisosAtualizacao, podeAtualizar, type EstadoAtualizacao } from "./atualizacao";

function estado(parcial: Partial<EstadoAtualizacao> = {}): EstadoAtualizacao {
  return {
    versao: "0.1.0",
    exe_atual: "C:\\app\\ai-ecosystem-app.exe",
    exe_atual_gerado: null,
    exe_instalado: "C:\\app\\ai-ecosystem-app.exe",
    rodando_instalado: true,
    instalador: "C:\\build\\setup.exe",
    instalador_existe: true,
    instalador_gerado: null,
    instalador_mais_novo: false,
    instalador_sugerido: null,
    ultimo_resultado: null,
    ...parcial,
  };
}

describe("avisosAtualizacao", () => {
  it("pede o instalador quando nada foi escolhido", () => {
    const avisos = avisosAtualizacao(estado({ instalador: null, instalador_existe: false }));
    expect(avisos[0].texto).toMatch(/Escolha o instalador/);
  });

  it("avisa quando o instalador sumiu", () => {
    expect(avisosAtualizacao(estado({ instalador_existe: false }))[0].tom).toBe("erro");
  });

  it("anuncia a build mais nova", () => {
    expect(avisosAtualizacao(estado({ instalador_mais_novo: true }))[0].tom).toBe("ok");
  });

  it("avisa quando o app roda do executável direto", () => {
    const avisos = avisosAtualizacao(estado({ rodando_instalado: false }));
    expect(avisos.some((a) => a.texto.includes("executável direto"))).toBe(true);
  });

  it("avisa quando o app não está instalado", () => {
    const avisos = avisosAtualizacao(estado({ exe_instalado: null, rodando_instalado: false }));
    expect(avisos.some((a) => a.texto.includes("ainda não está instalado"))).toBe(true);
  });

  it("não mostra aviso de instalação quando roda o instalado", () => {
    expect(avisosAtualizacao(estado())).toHaveLength(1);
  });
});

describe("podeAtualizar", () => {
  it("exige instalador escolhido e existente", () => {
    expect(podeAtualizar(estado())).toBe(true);
    expect(podeAtualizar(estado({ instalador_existe: false }))).toBe(false);
    expect(podeAtualizar(estado({ instalador: null }))).toBe(false);
  });
});
