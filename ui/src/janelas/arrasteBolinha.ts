// Começo do arraste da bolinha. Quando o usuário agarra a pílula com o card aberto, a janela ainda
// tem o tamanho do card (328 px de largura, com a pílula no canto direito). Arrastá-la assim, e
// encolhê-la no meio do arraste (o card fecha e a interface pede o tamanho da bolinha), fazia a
// pílula saltar: o Windows repõe a janela sob o cursor a cada movimento do mouse, brigando com a
// posição do encolhimento. Por isso a janela volta ao tamanho da bolinha (180x56) ANTES de o
// arraste nativo começar.

export interface PassosArraste {
  /** Volta a janela ao tamanho da bolinha (a pílula fica no mesmo ponto da tela). */
  reduzir: () => Promise<unknown>;
  /** Começa o arraste nativo da janela. */
  arrastar: () => Promise<unknown>;
  /** O botão do mouse continua apertado? Sem isso o arraste nativo grudaria no cursor. */
  aindaApertado: () => boolean;
}

/**
 * Reduz a janela e só então começa o arraste. Falha ao reduzir não impede o arraste; se o usuário
 * soltou o botão enquanto a janela encolhia, não arrasta (o arraste nativo, iniciado com o botão
 * solto, segue o cursor até o próximo clique).
 */
export async function iniciarArraste(passos: PassosArraste): Promise<boolean> {
  try {
    await passos.reduzir();
  } catch {
    // Segue para o arraste mesmo assim: o card fechado não deve impedir de mover a bolinha.
  }
  if (!passos.aindaApertado()) return false;
  try {
    await passos.arrastar();
  } catch {
    return false;
  }
  return true;
}
