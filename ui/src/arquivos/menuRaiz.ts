// Menu de contexto da área vazia da árvore de arquivos (AIE-85): as opções de
// criação da pasta, aplicadas à raiz do cofre.
import { FilePlus, FolderPlus, LayoutDashboard, SquareKanban } from "lucide-react";
import type { ItemMenu } from "../casca/MenuContexto";

/** Ações de criação que o menu da raiz dispara. */
export interface AcoesMenuRaiz {
  novaNota: () => void;
  novaPasta: () => void;
  novoKanban: () => void;
  novoCanvas: () => void;
}

/** Itens do menu da raiz, na mesma ordem e com os mesmos rótulos do menu de uma pasta. */
export function itensMenuRaiz(acoes: AcoesMenuRaiz): ItemMenu[] {
  return [
    { id: "nova-nota", rotulo: "Nova nota aqui", icone: FilePlus, acao: acoes.novaNota },
    { id: "nova-pasta", rotulo: "Nova pasta aqui", icone: FolderPlus, acao: acoes.novaPasta },
    { id: "novo-kanban", rotulo: "Criar Board Kanban", icone: SquareKanban, acao: acoes.novoKanban },
    { id: "novo-canvas", rotulo: "Criar Canvas", icone: LayoutDashboard, acao: acoes.novoCanvas },
  ];
}

/** O clique direito caiu na área vazia (e não numa linha): alvo e elemento com o ouvinte são o mesmo. */
export function cliqueNaAreaVazia(alvo: EventTarget | null, ouvinte: EventTarget | null): boolean {
  return alvo !== null && alvo === ouvinte;
}
