import { describe, expect, it } from "vitest";
import { CORES_AVATAR, CORES_CAPA, ETIQUETAS_PADRAO } from "./paletas";

const fs = (
  globalThis as unknown as {
    process: { getBuiltinModule: (id: string) => { readFileSync: (alvo: URL, enc: "utf8") => string } };
  }
).process.getBuiltinModule("node:fs");

const CSS_TOKENS = fs.readFileSync(new URL("../../estilos/tokens.css", import.meta.url), "utf8");
const CSS_KANBAN = fs.readFileSync(new URL("../../estilos/kanban.css", import.meta.url), "utf8");
const TSX_CARD = fs.readFileSync(new URL("./board/CardKanban.tsx", import.meta.url), "utf8");

type Rgb = [number, number, number];

function hexParaRgb(hex: string): Rgb {
  const limpo = hex.trim().replace(/^#/, "");
  const expandido =
    limpo.length === 3
      ? limpo
          .split("")
          .map((c) => c + c)
          .join("")
      : limpo;
  return [
    Number.parseInt(expandido.slice(0, 2), 16),
    Number.parseInt(expandido.slice(2, 4), 16),
    Number.parseInt(expandido.slice(4, 6), 16),
  ];
}

function misturarSrgb(a: Rgb, pesoA: number, b: Rgb): Rgb {
  const pesoB = 1 - pesoA;
  return [
    a[0] * pesoA + b[0] * pesoB,
    a[1] * pesoA + b[1] * pesoB,
    a[2] * pesoA + b[2] * pesoB,
  ];
}

function luminanciaRelativa([r, g, b]: Rgb): number {
  const linear = [r, g, b].map((canal) => {
    const s = canal / 255;
    return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
  });
  return 0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2];
}

function razaoContraste(a: Rgb, b: Rgb): number {
  const l1 = luminanciaRelativa(a);
  const l2 = luminanciaRelativa(b);
  const claro = Math.max(l1, l2);
  const escuro = Math.min(l1, l2);
  return (claro + 0.05) / (escuro + 0.05);
}

function extrairBlocoTema(css: string, seletor: string): string {
  const semComentarios = css.replace(/\/\*[\s\S]*?\*\//g, "");
  const escapado = seletor.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const m = semComentarios.match(new RegExp(`${escapado}\\s*\\{([^}]*)\\}`));
  if (!m) throw new Error(`Bloco não encontrado: ${seletor}`);
  return m[1];
}

function extrairVarHex(bloco: string, nome: string): string {
  const m = bloco.match(new RegExp(`${nome}\\s*:\\s*(#[0-9a-fA-F]{3,6})`));
  if (!m) throw new Error(`Variável ${nome} não encontrada no bloco do tema`);
  return m[1];
}

function extrairPesoColorMix(bloco: string, propriedade: "background" | "color"): number {
  const m = bloco.match(
    new RegExp(
      `${propriedade}\\s*:\\s*color-mix\\(in srgb,\\s*var\\(--cor-etiqueta,\\s*var\\(--accent\\)\\)\\s*(\\d+(?:\\.\\d+)?)%`,
    ),
  );
  if (!m) throw new Error(`color-mix de ${propriedade} não encontrado em .ai-kanban-card-label`);
  return Number.parseFloat(m[1]) / 100;
}

describe("A2 — contraste WCAG 2.2 AA das etiquetas do Kanban", () => {
  const blocoClaro = extrairBlocoTema(CSS_TOKENS, '[data-theme="light"]');
  const blocoEscuro = extrairBlocoTema(CSS_TOKENS, '[data-theme="dark"]');

  const regraClaro = extrairBlocoTema(CSS_KANBAN, ".ai-kanban-card-label");
  const regraEscuro = extrairBlocoTema(CSS_KANBAN, '[data-theme="dark"] .ai-kanban-card-label');

  const pesoFundoClaro = extrairPesoColorMix(regraClaro, "background");
  const pesoTextoClaro = extrairPesoColorMix(regraClaro, "color");
  const pesoFundoEscuro = extrairPesoColorMix(regraEscuro, "background");
  const pesoTextoEscuro = extrairPesoColorMix(regraEscuro, "color");

  const todasCoresPaletas: Array<{ origem: string; hex: string }> = [
    ...ETIQUETAS_PADRAO.map((e) => ({ origem: `etiqueta:${e.nome}`, hex: e.cor })),
    ...CORES_CAPA.map((cor, i) => ({ origem: `capa:${i}`, hex: cor })),
    ...CORES_AVATAR.map((cor, i) => ({ origem: `avatar:${i}`, hex: cor })),
  ];

  it("usa peso de 45% para a cor da etiqueta no texto nos temas claro e escuro", () => {
    expect(pesoTextoClaro).toBeLessThanOrEqual(0.45);
    expect(pesoTextoEscuro).toBeLessThanOrEqual(0.45);
  });

  it("mantém razão de contraste >= 4.5:1 para todas as cores de paletas.ts no tema claro", () => {
    const surface = hexParaRgb(extrairVarHex(blocoClaro, "--surface"));
    const text = hexParaRgb(extrairVarHex(blocoClaro, "--text"));
    const accent = extrairVarHex(blocoClaro, "--accent");

    const amostras = [...todasCoresPaletas, { origem: "fallback:--accent", hex: accent }];
    for (const { origem, hex } of amostras) {
      const cor = hexParaRgb(hex);
      const fundo = misturarSrgb(cor, pesoFundoClaro, surface);
      const texto = misturarSrgb(cor, pesoTextoClaro, text);
      const contraste = razaoContraste(texto, fundo);
      expect(contraste, `Tema claro falhou para ${origem} (${hex})`).toBeGreaterThanOrEqual(4.5);
    }
  });

  it("mantém razão de contraste >= 4.5:1 para todas as cores de paletas.ts no tema escuro", () => {
    const surface = hexParaRgb(extrairVarHex(blocoEscuro, "--surface"));
    const text = hexParaRgb(extrairVarHex(blocoEscuro, "--text"));
    const accent = extrairVarHex(blocoEscuro, "--accent");

    const amostras = [...todasCoresPaletas, { origem: "fallback:--accent", hex: accent }];
    for (const { origem, hex } of amostras) {
      const cor = hexParaRgb(hex);
      const fundo = misturarSrgb(cor, pesoFundoEscuro, surface);
      const texto = misturarSrgb(cor, pesoTextoEscuro, text);
      const contraste = razaoContraste(texto, fundo);
      expect(contraste, `Tema escuro falhou para ${origem} (${hex})`).toBeGreaterThanOrEqual(4.5);
    }
  });
});

describe("A12 — regressão de tokens, transições de layout e strokeWidth no Kanban", () => {
  it("não usa transition em propriedades de layout (width, height, grid-template-rows) em kanban.css", () => {
    const transicoes = CSS_KANBAN.match(/transition\s*:[^;]+;/g) ?? [];
    const invalidas = transicoes.filter((t) => /\b(width|height|grid-template-rows)\b/.test(t));
    expect(invalidas).toEqual([]);
  });

  it("substitui literais de espaçamento (4/8/12/16/24/32px) por tokens --space-* em kanban.css", () => {
    const reProp =
      /^\s*(?:padding|margin|gap|row-gap|column-gap)(?:-(?:top|right|bottom|left|inline|block|inline-start|inline-end|block-start|block-end))?\s*:\s*(.+)$/;
    const reLiteral = /(?<![0-9.-])(4|8|12|16|24|32)px\b/;

    const ofensores: string[] = [];
    const linhas = CSS_KANBAN.split(/\r?\n/);
    linhas.forEach((linha, idx) => {
      const m = linha.match(reProp);
      if (m && reLiteral.test(m[1])) {
        ofensores.push(`L${idx + 1}: ${linha.trim()}`);
      }
    });
    expect(ofensores).toEqual([]);
  });

  it("usa strokeWidth={1.75} em todos os ícones de CardKanban.tsx", () => {
    const ocorrencias = Array.from(TSX_CARD.matchAll(/strokeWidth=\{([^}]+)\}/g)).map((m) =>
      m[1].trim(),
    );
    expect(ocorrencias.length).toBeGreaterThan(0);
    for (const valor of ocorrencias) {
      expect(valor).toBe("1.75");
    }
  });
});
