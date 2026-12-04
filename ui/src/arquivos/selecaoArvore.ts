// Funções puras de seleção múltipla e ações em lote na árvore de arquivos.
import { destinoDeMover, pastaDe, type LinhaArvore, type NoArvore } from "./arvore";

/** Estado da seleção múltipla na árvore: itens selecionados, âncora de intervalo e item em foco. */
export interface EstadoSelecao {
  selecionados: ReadonlySet<string>;
  ancora: string | null;
  foco: string | null;
}

export const SELECAO_VAZIA: EstadoSelecao = {
  selecionados: new Set(),
  ancora: null,
  foco: null,
};

/** Seleciona apenas um item, definindo-o também como âncora e foco. */
export function selecionarUnico(caminho: string): EstadoSelecao {
  return {
    selecionados: new Set([caminho]),
    ancora: caminho,
    foco: caminho,
  };
}

/** Alterna um item na seleção (Ctrl+clique / Cmd+clique). */
export function alternarSelecao(estado: EstadoSelecao, caminho: string): EstadoSelecao {
  const proximo = new Set(estado.selecionados);
  if (proximo.has(caminho)) proximo.delete(caminho);
  else proximo.add(caminho);
  return {
    selecionados: proximo,
    ancora: caminho,
    foco: caminho,
  };
}

/**
 * Seleciona o intervalo contínuo entre a âncora e o destino nas linhas visíveis (Shift+clique).
 * Quando `acrescentar` é true (Ctrl+Shift+clique), une o intervalo à seleção atual.
 */
export function selecionarIntervalo(
  estado: EstadoSelecao,
  linhas: readonly LinhaArvore[],
  destino: string,
  acrescentar = false,
): EstadoSelecao {
  const indiceDestino = linhas.findIndex((l) => l.no.caminho === destino);
  if (indiceDestino === -1) return selecionarUnico(destino);

  const ancoraBase = estado.ancora ?? estado.foco ?? destino;
  const indiceAncora = linhas.findIndex((l) => l.no.caminho === ancoraBase);
  const inicio = indiceAncora === -1 ? indiceDestino : Math.min(indiceAncora, indiceDestino);
  const fim = indiceAncora === -1 ? indiceDestino : Math.max(indiceAncora, indiceDestino);

  const proximo = acrescentar ? new Set(estado.selecionados) : new Set<string>();
  for (let i = inicio; i <= fim; i++) {
    proximo.add(linhas[i].no.caminho);
  }
  return {
    selecionados: proximo,
    ancora: indiceAncora === -1 ? destino : ancoraBase,
    foco: destino,
  };
}

/** Atualiza a seleção ao abrir o menu de contexto com o botão direito sobre `caminho`. */
export function selecaoParaMenuContexto(estado: EstadoSelecao, caminho: string): EstadoSelecao {
  if (estado.selecionados.has(caminho)) {
    return { ...estado, foco: caminho };
  }
  return selecionarUnico(caminho);
}

/** Remove da seleção caminhos que deixaram de existir na árvore. */
export function podarSelecao(estado: EstadoSelecao, nos: ReadonlyMap<string, NoArvore>): EstadoSelecao {
  let mudou = false;
  const proximo = new Set<string>();
  for (const caminho of estado.selecionados) {
    if (nos.has(caminho)) proximo.add(caminho);
    else mudou = true;
  }
  const ancora = estado.ancora !== null && nos.has(estado.ancora) ? estado.ancora : null;
  const foco = estado.foco !== null && nos.has(estado.foco) ? estado.foco : null;
  if (!mudou && ancora === estado.ancora && foco === estado.foco) return estado;
  return { selecionados: proximo, ancora, foco };
}

/**
 * Remove itens filhos quando uma pasta ancestral já está selecionada, evitando
 * mover ou excluir o mesmo conteúdo duas vezes em operações em lote.
 */
export function filtrarRaizesSelecionadas(nos: readonly NoArvore[]): NoArvore[] {
  const pastas = nos.filter((n) => n.ehPasta).map((n) => n.caminho);
  return nos.filter((no) => !pastas.some((pasta) => pasta !== no.caminho && no.caminho.startsWith(`${pasta}/`)));
}

/**
 * Verifica se mover o conjunto `origens` para `pastaDestino` é válido:
 * nenhuma origem pode ser a própria pasta de destino nem ancestral dela, e ao
 * menos um item precisa estar fora de `pastaDestino`.
 */
export function destinoLoteValido(origens: readonly NoArvore[], pastaDestino: string): boolean {
  if (origens.length === 0) return false;
  const raizes = filtrarRaizesSelecionadas(origens);
  let algumMove = false;
  for (const no of raizes) {
    if (pastaDestino === no.caminho || pastaDestino.startsWith(`${no.caminho}/`)) {
      return false;
    }
    if (pastaDe(no.caminho) !== pastaDestino) {
      if (destinoDeMover(no.caminho, pastaDestino) === null) return false;
      algumMove = true;
    }
  }
  return algumMove;
}
