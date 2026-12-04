import { describe, expect, it } from "vitest";
// O código-fonte do Rust como texto: o contrato é conferido sem rodar o Rust.
import janelasRust from "../../../src-tauri/src/sticky_notes.rs?raw";
import {
  ALTURA_BOLINHA,
  ALTURA_JANELA_BOLINHA,
  ESPACO_CARD_BOLINHA,
  LARGURA_BOLINHA,
  LARGURA_CARD,
  LARGURA_JANELA_BOLINHA,
  MARGEM_BOLINHA,
  tamanhoComCardAberto,
  tamanhoSoBolinha,
} from "./geometriaFoco";

describe("geometria do widget de Foco", () => {
  it("a pílula é de 172x48 px e a janela da bolinha, de 180x56 (margem de 4 px)", () => {
    expect([LARGURA_BOLINHA, ALTURA_BOLINHA, MARGEM_BOLINHA]).toEqual([172, 48, 4]);
    expect([LARGURA_JANELA_BOLINHA, ALTURA_JANELA_BOLINHA]).toEqual([180, 56]);
    expect(tamanhoSoBolinha()).toEqual({ largura: 180, altura: 56 });
  });

  it("a janela com o card cobre o card, o espaço de 8 px e a pílula", () => {
    const t = tamanhoComCardAberto(190);
    expect(t.largura).toBe(LARGURA_CARD + 8);
    expect(t.altura).toBe(4 + 48 + 8 + 190 + 4);
  });

  it("arredonda a altura do card para cima", () => {
    expect(tamanhoComCardAberto(190.2).altura).toBe(4 + 48 + 8 + 191 + 4);
  });

  it("o card abre sob a pílula: a ordem de cima para baixo é margem, pílula, espaço e card", () => {
    const t = tamanhoComCardAberto(200);
    const topoPilula = MARGEM_BOLINHA;
    const topoCard = topoPilula + ALTURA_BOLINHA + ESPACO_CARD_BOLINHA;
    expect(topoCard + 200 + MARGEM_BOLINHA).toBe(t.altura);
  });

  it("o card (328 px de janela) é mais largo que a pílula: cresce para a esquerda", () => {
    expect(tamanhoComCardAberto(100).largura).toBeGreaterThan(LARGURA_JANELA_BOLINHA);
  });
});

describe("contrato do tamanho da bolinha com o Rust", () => {
  it("TAMANHO_BOLINHA de crates/sticky/src/janelas.rs é o mesmo tamanho da janela da pílula", () => {
    const m = /pub const TAMANHO_BOLINHA: \(f64, f64\) = \((\d+(?:\.\d+)?), (\d+(?:\.\d+)?)\);/.exec(janelasRust);
    expect(m, "TAMANHO_BOLINHA não encontrado em janelas.rs").not.toBeNull();
    expect([Number(m?.[1]), Number(m?.[2])]).toEqual([LARGURA_JANELA_BOLINHA, ALTURA_JANELA_BOLINHA]);
  });
});
