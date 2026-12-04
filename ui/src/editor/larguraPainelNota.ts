// AIE-91: largura da coluna lateral da nota (Sumário, Agrupamento, Menções, Links), redimensionável
// por uma alça na borda esquerda e lembrada no localStorage.

/** Largura padrão, igual ao token `--panel-right-width`. */
export const LARGURA_PADRAO_PAINEL_NOTA = 320;
export const LARGURA_MINIMA_PAINEL_NOTA = 240;
export const LARGURA_MAXIMA_PAINEL_NOTA = 560;
/** Passo do redimensionamento pelo teclado. */
export const PASSO_TECLADO_PAINEL_NOTA = 16;

export const CHAVE_LARGURA_PAINEL_NOTA = "ai-ecosystem.painel-nota.largura";

/** Mantém a largura entre o mínimo e o máximo; valor inválido volta ao padrão. */
export function limitarLarguraPainelNota(valor: number): number {
  if (!Number.isFinite(valor)) return LARGURA_PADRAO_PAINEL_NOTA;
  return Math.min(LARGURA_MAXIMA_PAINEL_NOTA, Math.max(LARGURA_MINIMA_PAINEL_NOTA, Math.round(valor)));
}

/** Largura salva; sem valor, ou com o armazenamento indisponível, o padrão. */
export function lerLarguraPainelNota(): number {
  try {
    const bruto = window.localStorage.getItem(CHAVE_LARGURA_PAINEL_NOTA);
    if (bruto === null) return LARGURA_PADRAO_PAINEL_NOTA;
    return limitarLarguraPainelNota(Number(bruto));
  } catch {
    return LARGURA_PADRAO_PAINEL_NOTA;
  }
}

/** Grava a largura; melhor esforço (o armazenamento pode estar bloqueado). */
export function gravarLarguraPainelNota(largura: number): void {
  try {
    window.localStorage.setItem(CHAVE_LARGURA_PAINEL_NOTA, String(limitarLarguraPainelNota(largura)));
  } catch {
    // Sem armazenamento: a largura vale só até fechar a nota.
  }
}
