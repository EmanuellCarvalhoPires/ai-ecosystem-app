/** Contas da barra de rolagem discreta do quadro (AIE-66). Funções puras, sem DOM. */

/** Menor comprimento do polegar, em px, para ele continuar fácil de pegar. */
export const POLEGAR_MINIMO = 24;

export interface MedidasRolagem {
  /** Tamanho da área visível (clientWidth ou clientHeight). */
  visivel: number;
  /** Tamanho total do conteúdo (scrollWidth ou scrollHeight). */
  total: number;
  /** Comprimento do trilho da barra. */
  trilho: number;
}

export interface Polegar {
  tamanho: number;
  posicao: number;
}

function limitar(valor: number, minimo: number, maximo: number): number {
  return Math.min(Math.max(valor, minimo), maximo);
}

/** Tamanho e posição do polegar; `null` quando não há o que rolar. */
export function calcularPolegar(medidas: MedidasRolagem, rolagem: number): Polegar | null {
  const { visivel, total, trilho } = medidas;
  const sobra = total - visivel;
  // 1px de folga: o arredondamento do zoom do Windows não conta como conteúdo escondido.
  if (visivel <= 0 || trilho <= 0 || sobra <= 1) return null;
  const tamanho = limitar((trilho * visivel) / total, Math.min(POLEGAR_MINIMO, trilho), trilho);
  const posicao = (trilho - tamanho) * limitar(rolagem / sobra, 0, 1);
  return { tamanho, posicao };
}

/** Nova rolagem quando o polegar é arrastado `deslocamento` px a partir de `rolagemInicial`. */
export function rolagemDoArraste(
  medidas: MedidasRolagem,
  rolagemInicial: number,
  deslocamento: number,
): number {
  const polegar = calcularPolegar(medidas, rolagemInicial);
  if (!polegar) return rolagemInicial;
  const sobra = medidas.total - medidas.visivel;
  const curso = medidas.trilho - polegar.tamanho;
  if (curso <= 0) return rolagemInicial;
  return limitar(rolagemInicial + (deslocamento * sobra) / curso, 0, sobra);
}

/** Clique no trilho, fora do polegar: avança ou volta quase uma página na direção do clique. */
export function rolagemDaPagina(
  medidas: MedidasRolagem,
  rolagem: number,
  pontoNoTrilho: number,
): number {
  const polegar = calcularPolegar(medidas, rolagem);
  if (!polegar) return rolagem;
  const sentido = pontoNoTrilho < polegar.posicao ? -1 : 1;
  return limitar(rolagem + sentido * medidas.visivel * 0.9, 0, medidas.total - medidas.visivel);
}

export interface GiroDaRoda {
  deltaX: number;
  deltaY: number;
  /** 0 = pixels, 1 = linhas, 2 = páginas (WheelEvent.deltaMode). */
  deltaMode: number;
  shiftKey: boolean;
}

/**
 * Quanto a roda do mouse, girada sobre a barra, deve rolar no eixo dela. Segue o que a própria área
 * faz: na horizontal vale o giro lateral (ou Shift com a roda comum); na vertical, o giro comum.
 */
export function deslocamentoDaRoda(eixo: "x" | "y", giro: GiroDaRoda, visivel: number): number {
  const escala = giro.deltaMode === 1 ? 16 : giro.deltaMode === 2 ? visivel : 1;
  if (eixo === "y") return giro.shiftKey ? 0 : giro.deltaY * escala;
  return (giro.deltaX || (giro.shiftKey ? giro.deltaY : 0)) * escala;
}
