import { useSyncExternalStore } from "react";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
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

export function criarRegistroChatEmAndamento(): RegistroChatEmAndamento {
  let atual: ReadonlySet<string> = new Set();
  const ouvintes = new Set<() => void>();

  function publicar(proximo: ReadonlySet<string>) {
    atual = proximo;
    for (const ouvinte of Array.from(ouvintes)) ouvinte();
  }

  return {
    marcar(ticketCaminho, ativo) {
      if (!ticketCaminho || atual.has(ticketCaminho) === ativo) return false;
      const proximo = new Set(atual);
      if (ativo) proximo.add(ticketCaminho);
      else proximo.delete(ticketCaminho);
      publicar(proximo);
      return true;
    },
    definirTodos(ticketsCaminho) {
      const proximo = new Set(ticketsCaminho);
      const igual = proximo.size === atual.size && Array.from(proximo).every((t) => atual.has(t));
      if (!igual) publicar(proximo);
    },
    tem: (ticketCaminho) => atual.has(ticketCaminho),
    obter: () => atual,
    assinar(ouvinte) {
      ouvintes.add(ouvinte);
      return () => {
        ouvintes.delete(ouvinte);
      };
    },
  };
}

const registro = criarRegistroChatEmAndamento();

interface MudancaChat {
  ticket_caminho: string;
  em_andamento: boolean;
}

let escutando = 0;
let desescutar: UnlistenFn | null = null;
let cancelouEscuta = false;

/** Liga o evento do backend e lê o que já estava rodando; desliga com o último assinante. */
function iniciarEscuta() {
  escutando += 1;
  if (escutando > 1) return;
  cancelouEscuta = false;
  listen<MudancaChat>("kanban-chat-mudou", (e) => {
    registro.marcar(e.payload.ticket_caminho, e.payload.em_andamento);
  })
    .then((fn) => {
      if (cancelouEscuta || escutando === 0) fn();
      else desescutar = fn;
    })
    .catch(() => undefined);
  kanbanChatListarEmAndamento()
    .then((lista) => {
      if (escutando > 0) registro.definirTodos(lista);
    })
    .catch(() => undefined);
}

function pararEscuta() {
  escutando = Math.max(0, escutando - 1);
  if (escutando > 0) return;
  cancelouEscuta = true;
  desescutar?.();
  desescutar = null;
}

function assinar(ouvinte: () => void): () => void {
  const sair = registro.assinar(ouvinte);
  iniciarEscuta();
  return () => {
    sair();
    pararEscuta();
  };
}

/** Marca ou desmarca o ticket na hora (a IA começou ou terminou de responder). */
export function marcarChatEmAndamento(ticketCaminho: string, ativo: boolean): void {
  registro.marcar(ticketCaminho, ativo);
}

/** `true` enquanto a pergunta do chat lateral deste ticket estiver rodando em segundo plano. */
export function useChatEmAndamento(ticketCaminho: string): boolean {
  return useSyncExternalStore(
    assinar,
    () => registro.obter().has(ticketCaminho),
    () => false,
  );
}
