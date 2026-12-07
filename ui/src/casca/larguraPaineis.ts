import { LARGURA_MINIMA } from "./estadoCasca";

/** Largura da barra de módulos (`--ribbon-width`). */
export const LARGURA_BARRA_MODULOS = 48;
/** Piso da área central: abaixo disso as abas e a nota ficam inutilizáveis. */
export const LARGURA_MINIMA_CENTRAL = 360;
/** Largura da janela até a qual o painel direito fica sempre recolhido. */
export const LARGURA_LIMITE_PAINEL_DIREITO = 860;

/** Larguras, em px, que os painéis laterais realmente ocupam; 0 = escondido por falta de espaço. */
export interface LarguraPaineis {
  esquerda: number;
  direita: number;
}

/**
 * Larguras efetivas dos painéis laterais numa janela de `larguraJanela` px: a
 * área central nunca fica com menos de LARGURA_MINIMA_CENTRAL, e em janelas
 * com largura <= LARGURA_LIMITE_PAINEL_DIREITO (860 px) o painel direito é
 * recolhido para 0. Sem espaço, o painel direito encolhe até o mínimo e depois
 * some; só então o esquerdo encolhe. Um painel fechado (largura pedida 0) ocupa 0.
 */
export function larguraEfetivaPaineis(pedida: LarguraPaineis, larguraJanela: number): LarguraPaineis {
  const orcamento = larguraJanela - LARGURA_BARRA_MODULOS - LARGURA_MINIMA_CENTRAL;
  let esquerda = pedida.esquerda;
  let direita = larguraJanela > LARGURA_LIMITE_PAINEL_DIREITO ? pedida.direita : 0;
  if (esquerda + direita <= orcamento) return { esquerda, direita };
  if (direita > 0) {
    const sobra = orcamento - esquerda;
    direita = sobra >= LARGURA_MINIMA ? Math.min(direita, sobra) : 0;
  }
  if (esquerda + direita > orcamento && esquerda > 0) {
    esquerda = Math.max(LARGURA_MINIMA, Math.min(esquerda, orcamento - direita));
  }
  return { esquerda, direita };
}
