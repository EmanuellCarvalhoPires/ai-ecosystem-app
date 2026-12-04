/** Contraste mínimo WCAG AA para texto normal. */
export const CONTRASTE_MINIMO = 4.5;

/** Aceita "#rgb" ou "#rrggbb" e devolve "#rrggbb" minúsculo; senão null. */
export function normalizarHex(valor: string): string | null {
  const texto = valor.trim().toLowerCase();
  if (/^#[0-9a-f]{6}$/.test(texto)) return texto;
  if (/^#[0-9a-f]{3}$/.test(texto)) {
    return "#" + texto[1] + texto[1] + texto[2] + texto[2] + texto[3] + texto[3];
  }
  return null;
}

/** Luminância relativa segundo a WCAG 2.1. */
export function luminancia(hex: string): number {
  const normal = normalizarHex(hex);
  if (normal === null) throw new Error(`Cor inválida: ${hex}`);
  const canais = [1, 3, 5].map((i) => {
    const c = parseInt(normal.slice(i, i + 2), 16) / 255;
    return c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
  });
  return 0.2126 * canais[0] + 0.7152 * canais[1] + 0.0722 * canais[2];
}

/** Razão de contraste entre duas cores (sem arredondar). */
export function contraste(a: string, b: string): number {
  const la = luminancia(a);
  const lb = luminancia(b);
  return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
}

/** Uma casa decimal com vírgula e ":1", ex.: "12,8:1". */
export function formatarContraste(valor: number): string {
  return `${valor.toFixed(1).replace(".", ",")}:1`;
}
