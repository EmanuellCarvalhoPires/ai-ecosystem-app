import { describe, expect, it } from "vitest";
import type { EstadoRaciocinio } from "./apiBusca";
import {
  acaoDoCard,
  avisoAoMedir,
  avisoAoSalvar,
  avisoDoCard,
  custoMaximoSegundos,
  descricaoDoNivel,
  ehIlimitado,
  formatarTempoExtra,
  formatarTokens,
  LIMITE_ILIMITADO,
  maximoDoSlider,
  nivelMarcado,
  opcoesBloqueadas,
  percentualSlider,
  situacaoDoRaciocinio,
  sliderParaTokens,
  textoBalao,
  textoCusto,
  textoVelocidadeMedida,
  tituloDoNivel,
  tokensParaSlider,
} from "./estadoRaciocinio";

function estado(parcial: Partial<EstadoRaciocinio> = {}): EstadoRaciocinio {
  return {
    limite: 1500,
    limite_efetivo: 1500,
    tem_gpu: true,
    gpu_nome: "Radeon RX 9070",
    medicao: { tokens_por_segundo: 40, medido_em: "2026-11-29T15:00:00Z", modelo_id: "qwen3.5-9b", expoe_raciocinio: true },
    medindo: false,
    modelo_nome: "Qwen3.5 9B",
    niveis: [500, 1500, 3000, 6000],
    sugerido: 1500,
    ...parcial,
  };
}

describe("situacao do card", () => {
  it("escolhe a situacao na ordem certa", () => {
    expect(situacaoDoRaciocinio(estado(), false, null)).toBe("pronto");
    expect(situacaoDoRaciocinio(estado({ medicao: null }), false, null)).toBe("nao_medido");
    expect(situacaoDoRaciocinio(estado(), true, null)).toBe("medindo");
    expect(situacaoDoRaciocinio(estado({ medindo: true }), false, null)).toBe("medindo");
    expect(situacaoDoRaciocinio(estado({ tem_gpu: false }), true, null)).toBe("sem_gpu");
    expect(situacaoDoRaciocinio(estado({ medicao: null }), false, "o motor local está desligado")).toBe("erro_teste");
    expect(
      situacaoDoRaciocinio(
        estado({ medicao: { tokens_por_segundo: 40, medido_em: "2026-11-29T15:00:00Z", modelo_id: "gemma", expoe_raciocinio: false } }),
        false,
        null,
      ),
    ).toBe("nao_expoe");
  });

  it("so sem GPU ou sem exposicao bloqueia as opcoes", () => {
    expect(opcoesBloqueadas("sem_gpu")).toBe(true);
    expect(opcoesBloqueadas("nao_expoe")).toBe(true);
    for (const s of ["pronto", "nao_medido", "medindo", "erro_teste"] as const) expect(opcoesBloqueadas(s)).toBe(false);
  });

  it("a opcao marcada e o limite que vale de verdade", () => {
    expect(nivelMarcado(estado({ limite: 3000, limite_efetivo: 0 }))).toBe(0);
    expect(nivelMarcado(estado())).toBe(1500);
  });
});

describe("custo de cada opcao", () => {
  it("reproduz os tempos do desenho a 40 tokens por segundo", () => {
    expect(formatarTempoExtra(500 / 40)).toBe("+12 s");
    expect(formatarTempoExtra(1500 / 40)).toBe("+40 s");
    expect(formatarTempoExtra(3000 / 40)).toBe("+1 min 15 s");
    expect(formatarTempoExtra(6000 / 40)).toBe("+2 min 30 s");
    expect(formatarTempoExtra(120)).toBe("+2 min");
  });

  it("calcula o maximo e trata velocidade invalida", () => {
    expect(custoMaximoSegundos(1500, 40)).toBe(37.5);
    expect(custoMaximoSegundos(0, 40)).toBeNull();
    expect(custoMaximoSegundos(500, null)).toBeNull();
    expect(custoMaximoSegundos(500, 0)).toBeNull();
    expect(custoMaximoSegundos(500, Number.NaN)).toBeNull();
  });

  it("escreve o texto ao lado de cada opcao por situacao", () => {
    expect(textoCusto("pronto", 0, 40)).toBe("Sem espera extra");
    expect(textoCusto("pronto", 500, 40)).toBe("até +12 s");
    expect(textoCusto("pronto", 500, null)).toBe("sem estimativa");
    expect(textoCusto("nao_medido", 1500, null)).toBe("não medido");
    expect(textoCusto("medindo", 1500, null)).toBe("medindo...");
    expect(textoCusto("erro_teste", 1500, null)).toBe("sem estimativa");
    expect(textoCusto("sem_gpu", 1500, null)).toBe("indisponível");
    expect(textoCusto("nao_expoe", 6000, 40)).toBe("indisponível");
    expect(textoCusto("sem_gpu", 0, null)).toBe("Sem espera extra");
  });
});

describe("textos", () => {
  it("formata tokens e titulos", () => {
    expect(formatarTokens(1500)).toBe("1.500");
    expect(tituloDoNivel(500)).toBe("500 tokens por pergunta");
  });

  it("avisa ao salvar e ao medir", () => {
    expect(avisoAoSalvar(1500)).toBe("Raciocínio de 1.500 tokens por pergunta salvo. Vale a partir da próxima pergunta.");
    expect(avisoAoSalvar(0)).toContain("desligado");
    expect(avisoAoMedir(estado())).toBe("Velocidade medida: 40 tokens por segundo.");
    expect(avisoAoMedir(estado({ medicao: { tokens_por_segundo: 22.4, medido_em: "x", modelo_id: "g", expoe_raciocinio: false } }))).toContain(
      "não expõe raciocínio",
    );
  });

  it("escreve a velocidade medida", () => {
    expect(textoVelocidadeMedida(estado({ medicao: null }))).toBeNull();
    expect(textoVelocidadeMedida(estado())).toMatch(/^Velocidade medida: 40 tokens por segundo, em /);
  });

  it("explica cada situacao e oferece a acao certa", () => {
    expect(avisoDoCard("pronto", estado(), null)).toBeNull();
    expect(avisoDoCard("sem_gpu", estado({ tem_gpu: false }), null)).toContain("Motor local");
    expect(avisoDoCard("nao_expoe", estado({ modelo_nome: "Gemma 4 12B" }), null)).toContain("Gemma 4 12B não expõe o raciocínio");
    expect(avisoDoCard("erro_teste", estado(), "o motor local está desligado")).toContain("o motor local está desligado");
    expect(acaoDoCard("nao_medido")).toEqual({ rotulo: "Medir velocidade", tipo: "medir" });
    expect(acaoDoCard("pronto")).toEqual({ rotulo: "Medir de novo", tipo: "medir" });
    expect(acaoDoCard("sem_gpu")).toEqual({ rotulo: "Abrir Motor local", tipo: "motor" });
    expect(acaoDoCard("nao_expoe")?.rotulo).toBe("Testar de novo");
    expect(acaoDoCard("medindo")).toBeNull();
  });
});

describe("range slider e modo completo", () => {
  it("mapeia corretamente entre tokens e posicao do slider", () => {
    const e = estado();
    expect(maximoDoSlider(e)).toBe(6100);
    expect(tokensParaSlider(0, e)).toBe(0);
    expect(tokensParaSlider(2300, e)).toBe(2300);
    expect(tokensParaSlider(LIMITE_ILIMITADO, e)).toBe(6100);
    expect(sliderParaTokens(0, e)).toBe(0);
    expect(sliderParaTokens(2300, e)).toBe(2300);
    expect(sliderParaTokens(6000, e)).toBe(6000);
    expect(sliderParaTokens(6100, e)).toBe(LIMITE_ILIMITADO);
    expect(ehIlimitado(LIMITE_ILIMITADO)).toBe(true);
    expect(ehIlimitado(6000)).toBe(false);
    expect(percentualSlider(0, 6100)).toBe(0);
    expect(percentualSlider(6100, 6100)).toBe(100);
  });

  it("formata balao, titulo, descricao, custo e aviso no modo completo", () => {
    expect(textoBalao(0)).toBe("Desligado");
    expect(textoBalao(1500)).toBe("1.500");
    expect(textoBalao(LIMITE_ILIMITADO)).toBe("Completo");
    expect(tituloDoNivel(0)).toBe("Desligado");
    expect(tituloDoNivel(LIMITE_ILIMITADO)).toBe("Raciocínio completo");
    expect(descricaoDoNivel(LIMITE_ILIMITADO)).toContain("sem limitar");
    expect(custoMaximoSegundos(LIMITE_ILIMITADO, 40)).toBeNull();
    expect(textoCusto("pronto", LIMITE_ILIMITADO, 40)).toBe("Sem limite");
    expect(textoCusto("sem_gpu", LIMITE_ILIMITADO, null)).toBe("indisponível");
    expect(avisoAoSalvar(LIMITE_ILIMITADO)).toContain("completo");
  });
});
