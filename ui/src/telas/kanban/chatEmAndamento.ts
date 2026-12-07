import { useSyncExternalStore } from "react";
import { criarArmazem, escutarEventoTauri } from "../../estado/armazem";
import { kanbanChatListarEmAndamento } from "./apiKanban";

/**
 * AIE-82: tickets cuja pergunta do chat lateral ainda está rodando. A execução vive no backend e
 * continua com a tela do ticket fechada; este registro (em memória do módulo, fora de qualquer
 * componente) deixa o card do quadro e o ticket reaberto saberem disso na hora.
 */
export interface RegistroChatEmAndamento {
  /** Marca ou desmarca um ticket; devolve `true` se algo mudou. */
  marcar: (ticketCaminho: string, ativo: boolean) => boolean;
  /** Troca todo o conjunto (leitura inicial feita no backend). */
  definirTodos: (ticketsCaminho: readonly string[]) => void;
  tem: (ticketCaminho: string) => boolean;
  /** Conjunto imutável: um novo objeto a cada mudança (serve de snapshot do React). */
  obter: () => ReadonlySet<string>;
  assinar: (ouvinte: () => void) => () => void;
}

export function criarRegistroChatEmAndamento(
  iniciar?: (definir: (alterar: (atual: ReadonlySet<string>) => ReadonlySet<string>) => void) => () => void,
): RegistroChatEmAndamento {
  const armazem = criarArmazem<ReadonlySet<string>>(new Set(), iniciar);

  return {
    marcar(ticketCaminho, ativo) {
      if (!ticketCaminho || armazem.ler().has(ticketCaminho) === ativo) return false;
      armazem.definir((atual) => {
        const proximo = new Set(atual);
        if (ativo) proximo.add(ticketCaminho);
        else proximo.delete(ticketCaminho);
        return proximo;
      });
      return true;
    },
    definirTodos(ticketsCaminho) {
      armazem.definir((atual) => {
        const proximo = new Set(ticketsCaminho);
        const igual = proximo.size === atual.size && Array.from(proximo).every((t) => atual.has(t));
        return igual ? atual : proximo;
      });
    },
    tem: (ticketCaminho) => armazem.ler().has(ticketCaminho),
    obter: () => armazem.ler(),
    assinar: (ouvinte) => armazem.assinar(ouvinte),
  };
}

interface MudancaChat {
  ticket_caminho: string;
  em_andamento: boolean;
}

const registro = criarRegistroChatEmAndamento(() => {
  let ativo = true;
  const pararEvento = escutarEventoTauri<MudancaChat>("kanban-chat-mudou", (e) => {
    registro.marcar(e.ticket_caminho, e.em_andamento);
  });
  kanbanChatListarEmAndamento()
    .then((lista) => {
      if (ativo) registro.definirTodos(lista);
    })
    .catch(() => undefined);
  return () => {
    ativo = false;
    pararEvento();
  };
});

/** Marca ou desmarca o ticket na hora (a IA começou ou terminou de responder). */
export function marcarChatEmAndamento(ticketCaminho: string, ativo: boolean): void {
  registro.marcar(ticketCaminho, ativo);
}

/** `true` enquanto a pergunta do chat lateral deste ticket estiver rodando em segundo plano. */
export function useChatEmAndamento(ticketCaminho: string): boolean {
  return useSyncExternalStore(
    registro.assinar,
    () => registro.tem(ticketCaminho),
    () => false,
  );
}
