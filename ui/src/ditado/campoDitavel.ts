// Lógica pura do ditado por voz (AIE-67): quais elementos aceitam ditado e onde fica o chip
// de botões. Os tipos são estruturais para testar sem DOM.

/** O que `ehCampoDitavel` precisa saber de um elemento. */
export interface ElementoCampo {
  tagName: string;
  type?: string;
  readOnly?: boolean;
  disabled?: boolean;
  isContentEditable?: boolean;
  /** `closest` do DOM; usado para respeitar `data-sem-ditado` e o próprio chip. */
  closest?: (seletor: string) => unknown;
}

/** Tipos de `<input>` em que faz sentido ditar texto. */
const TIPOS_TEXTO: ReadonlySet<string> = new Set(["", "text", "search", "url", "email", "tel"]);

/** Seletor das áreas em que o ditado nunca aparece (opt-out por atributo e o próprio chip). */
export const SELETOR_SEM_DITADO = "[data-sem-ditado], .ditado-chip";

/**
 * Diz se o elemento é um campo de texto editável: `<textarea>`, `<input>` de texto (nunca senha)
 * ou área editável (CodeMirror e afins). Campos somente leitura, desabilitados ou dentro de
 * `data-sem-ditado` ficam de fora.
 */
export function ehCampoDitavel(el: ElementoCampo | null | undefined): boolean {
  if (!el) return false;
  if (el.disabled || el.readOnly) return false;
  if (el.closest?.(SELETOR_SEM_DITADO)) return false;
  const tag = el.tagName.toUpperCase();
  if (tag === "TEXTAREA") return true;
  if (tag === "INPUT") return TIPOS_TEXTO.has((el.type ?? "").toLowerCase());
  return el.isContentEditable === true;
}

export interface Retangulo {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

export interface Tamanho {
  largura: number;
  altura: number;
}

export interface PosicaoChip {
  left: number;
  top: number;
}

const FOLGA_PX = 4;

/**
 * Posição do chip: acima do canto superior direito do campo (fora do texto). Sem espaço em
 * cima, vai para dentro do campo, no canto superior direito. Sempre dentro da janela.
 */
export function posicionarChip(campo: Retangulo, chip: Tamanho, janela: Tamanho): PosicaoChip {
  const acima = campo.top - chip.altura - FOLGA_PX;
  const top = acima >= FOLGA_PX ? acima : campo.top + FOLGA_PX;
  const maxLeft = Math.max(FOLGA_PX, janela.largura - chip.largura - FOLGA_PX);
  const left = Math.min(Math.max(FOLGA_PX, campo.right - chip.largura), maxLeft);
  const maxTop = Math.max(FOLGA_PX, janela.altura - chip.altura - FOLGA_PX);
  return { left, top: Math.min(Math.max(FOLGA_PX, top), maxTop) };
}

/** Diz se o campo está (ao menos em parte) à vista na janela. */
export function campoVisivel(campo: Retangulo, janela: Tamanho): boolean {
  const largura = campo.right - campo.left;
  const altura = campo.bottom - campo.top;
  if (largura <= 0 || altura <= 0) return false;
  return campo.bottom > 0 && campo.right > 0 && campo.top < janela.altura && campo.left < janela.largura;
}

/** Modo de ditado em andamento. */
export type ModoDitado = "handy" | "sistema";

/** O que fazer ao clicar num botão do chip, dado o modo que está gravando agora. */
export type DecisaoClique =
  | { tipo: "iniciar"; modo: ModoDitado }
  | { tipo: "parar"; modo: ModoDitado }
  | { tipo: "trocar"; de: ModoDitado; para: ModoDitado };

/** Clique em `modo` com `gravando` em andamento: inicia, para ou troca de um modo para o outro. */
export function decidirClique(gravando: ModoDitado | null, modo: ModoDitado): DecisaoClique {
  if (gravando === null) return { tipo: "iniciar", modo };
  if (gravando === modo) return { tipo: "parar", modo };
  return { tipo: "trocar", de: gravando, para: modo };
}
