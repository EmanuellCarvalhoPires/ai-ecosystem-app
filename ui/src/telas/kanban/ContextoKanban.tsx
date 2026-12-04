import { createContext, useContext, type ReactNode } from "react";
import type { DestinoNota } from "../../editor/registroEditores";
import type { ConfigKanbanTela, Quadro } from "./apiKanban";
import type { EstadoAnimacaoCard, EstadoColunaAgente } from "./identidadeAgente";

/** Estado e ações compartilhados dentro de uma aba de quadro Kanban. */
export interface ValorContextoKanban {
  quadro: Quadro;
  config: ConfigKanbanTela;
  editavel: boolean;
  caminho: string;
  aplicarQuadro: (q: Quadro) => void;
  recarregar: () => Promise<void>;
  abrirTicket: (caminhoTicket: string) => void;
  fecharTicket: () => void;
  ticketAberto: string | null;
  abrirCampo: (nome: string) => void;
  abrirImportarJira: (coluna: string) => void;
  aoAbrirNota: (caminho: string, destino?: DestinoNota, novaAba?: boolean) => void;
  aoAbrirNotaNoEditor: (caminho: string, destino?: DestinoNota, novaAba?: boolean) => void;
  animacoesKanbanAtivas?: boolean;
  colunaAgenteAtiva?: EstadoColunaAgente | null;
  cardsAgenteAtivo?: ReadonlyMap<string, EstadoAnimacaoCard>;
  aoAcionarAgenteColuna?: (coluna: string, agente: string) => void;
}

const ContextoKanban = createContext<ValorContextoKanban | null>(null);

/** Provedor do contexto de um quadro Kanban aberto. */
export function ProvedorKanban({
  valor,
  children,
}: {
  valor: ValorContextoKanban;
  children: ReactNode;
}) {
  return <ContextoKanban.Provider value={valor}>{children}</ContextoKanban.Provider>;
}

/** Lê o contexto do quadro Kanban atual; exige estar dentro de `ProvedorKanban`. */
export function useKanban(): ValorContextoKanban {
  const ctx = useContext(ContextoKanban);
  if (ctx === null) {
    throw new Error("useKanban precisa ser usado dentro de ProvedorKanban.");
  }
  return ctx;
}
