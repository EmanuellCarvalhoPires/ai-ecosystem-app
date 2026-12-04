import type { MapaVariaveis, ModoTema } from "../api";

export type TipoVariavel = "cor" | "fonte" | "raio" | "traco" | "outro";

export interface VariavelEditavel {
  nome: string;
  rotulo: string;
  tipo: TipoVariavel;
}

/** Cores que o editor de tema permite alterar, na ordem de exibição. */
export const CORES_EDITAVEIS: VariavelEditavel[] = [
  { nome: "bg", rotulo: "Fundo", tipo: "cor" },
  { nome: "sidebar", rotulo: "Moldura", tipo: "cor" },
  { nome: "surface", rotulo: "Objeto", tipo: "cor" },
  { nome: "border", rotulo: "Borda", tipo: "cor" },
  { nome: "text", rotulo: "Texto", tipo: "cor" },
  { nome: "text-muted", rotulo: "Texto secundário", tipo: "cor" },
  { nome: "accent", rotulo: "Destaque", tipo: "cor" },
  { nome: "accent-hover", rotulo: "Destaque ao passar o mouse", tipo: "cor" },
  { nome: "on-accent", rotulo: "Texto sobre o destaque", tipo: "cor" },
  { nome: "accent-soft", rotulo: "Destaque suave", tipo: "cor" },
  { nome: "hover", rotulo: "Fundo ao passar o mouse", tipo: "cor" },
  { nome: "success", rotulo: "Sucesso", tipo: "cor" },
  { nome: "warning", rotulo: "Atenção", tipo: "cor" },
  { nome: "danger", rotulo: "Erro", tipo: "cor" },
  { nome: "info", rotulo: "Informação", tipo: "cor" },
];

export interface ParContraste {
  frente: string;
  fundo: string;
  rotulo: string;
}

/** Pares de cores cujo contraste o editor confere. */
export const PARES_CONTRASTE: ParContraste[] = [
  { frente: "text", fundo: "bg", rotulo: "Texto sobre o fundo" },
  { frente: "text-muted", fundo: "sidebar", rotulo: "Texto secundário sobre a moldura" },
  { frente: "accent", fundo: "bg", rotulo: "Destaque sobre o fundo" },
  { frente: "accent", fundo: "accent-soft", rotulo: "Destaque sobre o destaque suave" },
  { frente: "on-accent", fundo: "accent", rotulo: "Texto sobre o botão principal" },
];

export interface OpcaoFonte {
  rotulo: string;
  valor: string;
}

export const FONTES_INTERFACE: OpcaoFonte[] = [
  { rotulo: "Figtree", valor: '"Figtree", "Segoe UI", system-ui, sans-serif' },
  { rotulo: "Nunito Sans", valor: '"Nunito Sans", "Segoe UI", system-ui, sans-serif' },
  { rotulo: "Segoe UI", valor: '"Segoe UI", system-ui, sans-serif' },
];

export const FONTES_NOTA: OpcaoFonte[] = [
  { rotulo: "Igual à interface", valor: "var(--font-sans)" },
  ...FONTES_INTERFACE,
];

/** Raios sm/md/lg a partir do raio médio (inteiro limitado a 0..16). */
export function raiosDoCanto(base: number): MapaVariaveis {
  const b = Math.min(16, Math.max(0, Math.round(base)));
  return {
    "radius-sm": Math.max(b - 2, 0) + "px",
    "radius-md": b + "px",
    "radius-lg": b + 2 + "px",
  };
}

/** Raio médio em pixels inteiros; 8 se ausente ou inválido. */
export function cantoDosRaios(comuns: MapaVariaveis): number {
  const n = Number.parseInt(comuns["radius-md"] ?? "", 10);
  return Number.isNaN(n) ? 8 : n;
}

/** Espessura do traço dos ícones; 1.75 se ausente ou inválida. */
export function tracoDosIcones(comuns: MapaVariaveis): number {
  const n = Number.parseFloat(comuns["icon-stroke"] ?? "");
  return Number.isFinite(n) ? n : 1.75;
}

/** Junta os mapas como variáveis CSS inline ("--nome"); as de modo vencem. */
export function estiloDePrevia(comuns: MapaVariaveis, modo: MapaVariaveis): Record<string, string> {
  const estilo: Record<string, string> = {};
  for (const [nome, valor] of Object.entries({ ...comuns, ...modo })) {
    estilo["--" + nome] = valor;
  }
  return estilo;
}

/** Modo efetivo do documento a partir da escolha e da preferência do sistema. */
export function resolverModo(modo: ModoTema, prefereEscuro: boolean): "light" | "dark" {
  if (modo === "claro") return "light";
  if (modo === "escuro") return "dark";
  return prefereEscuro ? "dark" : "light";
}
