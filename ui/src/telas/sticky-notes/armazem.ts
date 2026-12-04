// Armazém de estado compartilhado entre componentes (e janelas) do módulo Sticky Notes e Foco.
// Liga as escutas de eventos só enquanto alguém usa o estado e as desliga ao sair o último.
import type { UnlistenFn } from "@tauri-apps/api/event";

export interface Armazem<T> {
  ler: () => T;
  definir: (alterar: (atual: T) => T) => void;
  assinar: (aviso: () => void) => () => void;
}

/**
 * Cria um armazém com `inicial`. `iniciar` roda quando entra o primeiro assinante
 * (carrega os dados e escuta eventos) e devolve a função que desfaz tudo.
 */
export function criarArmazem<T>(
  inicial: T,
  iniciar: (definir: (alterar: (atual: T) => T) => void) => () => void,
): Armazem<T> {
  let estado = inicial;
  const ouvintes = new Set<() => void>();
  let parar: (() => void) | null = null;

  function definir(alterar: (atual: T) => T) {
    const novo = alterar(estado);
    if (novo === estado) return;
    estado = novo;
    for (const aviso of [...ouvintes]) aviso();
  }

  return {
    ler: () => estado,
    definir,
    assinar(aviso) {
      ouvintes.add(aviso);
      if (ouvintes.size === 1) parar = iniciar(definir);
      return () => {
        ouvintes.delete(aviso);
        if (ouvintes.size === 0) {
          parar?.();
          parar = null;
        }
      };
    },
  };
}

/** Transforma a promessa de uma escuta de evento na função que a encerra (mesmo se resolver tarde). */
export function encerrarEscuta(escuta: Promise<UnlistenFn>): () => void {
  let ativa = true;
  let desfazer: UnlistenFn | null = null;
  escuta
    .then((fn) => {
      if (ativa) desfazer = fn;
      else fn();
    })
    .catch(() => undefined);
  return () => {
    ativa = false;
    desfazer?.();
    desfazer = null;
  };
}
