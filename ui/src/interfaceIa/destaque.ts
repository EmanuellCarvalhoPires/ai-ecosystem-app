// Destaque temporário do que a IA mostrou (AIE-72): um anel que chega e assenta numa barra de
// acento à esquerda, e some. Sem cor sozinha: a barra e o anel marcam a forma. Com movimento
// reduzido, o destaque fica parado e só some no fim. Feito com a Web Animations API para poder
// repetir no mesmo elemento ("Mostrar de novo") sem estado nem classe a limpar.

/** Quanto tempo o destaque dura. */
export const DURACAO_DESTAQUE_MS = 2800;

const BARRA = "inset 3px 0 0 var(--accent)";
const ANEL = "0 0 0 1px var(--accent)";
const ANEL_ABERTO = "0 0 0 6px color-mix(in srgb, var(--accent) 30%, transparent)";
const SEM_SOMBRA = "inset 3px 0 0 transparent, 0 0 0 1px transparent";
const FUNDO = "var(--accent-soft)";

export interface OpcoesDestaque {
  /** Movimento reduzido: sem o anel que se abre. */
  reduzido: boolean;
  /** Pinta o fundo do elemento (a linha da árvore); uma coluna do Kanban já tem fundo próprio. */
  comFundo: boolean;
}

/** Quadros da animação do destaque. */
export function quadrosDoDestaque({ reduzido, comFundo }: OpcoesDestaque): Keyframe[] {
  const fundo = (cor: string): Keyframe => (comFundo ? { backgroundColor: cor } : {});
  if (reduzido) {
    return [
      { ...fundo(FUNDO), boxShadow: `${BARRA}, ${ANEL}`, offset: 0 },
      { ...fundo(FUNDO), boxShadow: `${BARRA}, ${ANEL}`, offset: 0.8 },
      { ...fundo("transparent"), boxShadow: SEM_SOMBRA, offset: 1 },
    ];
  }
  return [
    { ...fundo(FUNDO), boxShadow: `${BARRA}, ${ANEL_ABERTO}`, offset: 0 },
    { ...fundo(FUNDO), boxShadow: `${BARRA}, ${ANEL}`, offset: 0.12 },
    { ...fundo(FUNDO), boxShadow: `${BARRA}, ${ANEL}`, offset: 0.78 },
    { ...fundo("transparent"), boxShadow: SEM_SOMBRA, offset: 1 },
  ];
}

function movimentoReduzido(): boolean {
  return typeof window !== "undefined" && window.matchMedia?.("(prefers-reduced-motion: reduce)").matches === true;
}

/** Destaca o elemento por alguns segundos. Sem Web Animations (ambiente de teste), não faz nada. */
export function destacarElemento(elemento: HTMLElement, comFundo = true): void {
  if (typeof elemento.animate !== "function") return;
  elemento.animate(quadrosDoDestaque({ reduzido: movimentoReduzido(), comFundo }), {
    duration: DURACAO_DESTAQUE_MS,
    easing: "cubic-bezier(0.16, 1, 0.3, 1)",
  });
}

/** Rola até o elemento, no centro, sem animação com movimento reduzido. */
export function rolarAteElemento(elemento: HTMLElement, eixo: "vertical" | "horizontal" = "vertical"): void {
  elemento.scrollIntoView({
    block: eixo === "vertical" ? "center" : "nearest",
    inline: eixo === "horizontal" ? "center" : "nearest",
    behavior: movimentoReduzido() ? "auto" : "smooth",
  });
}
