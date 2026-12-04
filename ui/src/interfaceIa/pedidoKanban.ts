// Pedido da IA para abrir um quadro, ticket ou coluna do Kanban (AIE-72). Fica num armazém fora do
// React porque a aba do quadro pode ainda não existir quando o pedido chega (a casca abre a aba e
// o quadro carrega depois): a tela do quadro lê o pedido quando estiver pronta e o consome.
import { normalizarCaminho } from "../telas/kanban/quadrosConhecidos";

export interface PedidoKanban {
  /** Caminho do quadro, relativo ao cofre. */
  quadro: string;
  /** Caminho da nota do ticket a abrir, se a IA pediu um. */
  ticket: string | null;
  /** Nome da coluna a mostrar, se a IA pediu uma. */
  coluna: string | null;
  /** Número do pedido; cada pedido novo (mesmo igual ao anterior) ganha um. */
  n: number;
}

let atual: PedidoKanban | null = null;
let contador = 0;
const ouvintes = new Set<() => void>();

function avisar(): void {
  for (const f of ouvintes) f();
}

/** Guarda um pedido novo e avisa quem espera. */
export function pedirKanban(pedido: Omit<PedidoKanban, "n">): void {
  contador += 1;
  atual = { ...pedido, n: contador };
  avisar();
}

export function lerPedidoKanban(): PedidoKanban | null {
  return atual;
}

export function assinarPedidoKanban(ouvinte: () => void): () => void {
  ouvintes.add(ouvinte);
  return () => {
    ouvintes.delete(ouvinte);
  };
}

/** O pedido foi atendido: ele não vale mais (reabrir a aba depois não repete). */
export function consumirPedidoKanban(n: number): void {
  if (atual !== null && atual.n === n) {
    atual = null;
    avisar();
  }
}

/** O pedido é para o quadro desta tela? */
export function pedidoEhDoQuadro(pedido: PedidoKanban | null, caminhoQuadro: string): pedido is PedidoKanban {
  return pedido !== null && normalizarCaminho(pedido.quadro) === normalizarCaminho(caminhoQuadro);
}

/** Só para os testes: limpa o armazém. */
export function reiniciarPedidosKanban(): void {
  atual = null;
  contador = 0;
  ouvintes.clear();
}
