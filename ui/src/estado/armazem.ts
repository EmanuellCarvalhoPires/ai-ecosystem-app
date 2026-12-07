// Armazém reativo compartilhado entre componentes e janelas, com ciclo de vida preguiçoso
// (inicia no primeiro assinante e encerra no último) e seam injetável para eventos do Tauri.
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { useEffect, useRef, useSyncExternalStore } from "react";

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
  iniciar: (definir: (alterar: (atual: T) => T) => void) => () => void = () => () => undefined,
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

/** Assina um armazém reativo no React (com seletor opcional para evitar renderizações extras). */
export function useArmazem<T>(armazem: Armazem<T>): T;
export function useArmazem<T, S>(armazem: Armazem<T>, seletor: (estado: T) => S): S;
export function useArmazem<T, S = T>(armazem: Armazem<T>, seletor?: (estado: T) => S): T | S {
  const ler: () => T | S = seletor ? () => seletor(armazem.ler()) : armazem.ler;
  return useSyncExternalStore(armazem.assinar, ler, ler);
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

export type OuvinteEventoTauri<T> = (payload: T) => void;

export type AdaptadorEventosTauri = <T>(
  evento: string,
  aoReceber: OuvinteEventoTauri<T>,
) => Promise<UnlistenFn>;

const adaptadorEventosPadrao: AdaptadorEventosTauri = <T>(
  evento: string,
  aoReceber: OuvinteEventoTauri<T>,
) => listen<T>(evento, (e) => aoReceber(e.payload));

let adaptadorEventosAtual: AdaptadorEventosTauri = adaptadorEventosPadrao;

/**
 * Substitui o adaptador de eventos Tauri (para testes em Node sem `vi.mock`).
 * Sem argumento, restaura o `listen` oficial do Tauri.
 */
export function definirAdaptadorEventosTauri(adaptador?: AdaptadorEventosTauri): void {
  adaptadorEventosAtual = adaptador ?? adaptadorEventosPadrao;
}

/**
 * Escuta um evento Tauri e devolve uma função síncrona de limpeza que ignora
 * entregas tardias e cancela o registro mesmo se `listen()` resolver após o desmonte.
 */
export function escutarEventoTauri<T = unknown>(
  evento: string,
  aoReceber: OuvinteEventoTauri<T>,
): () => void {
  let ativa = true;
  let escuta: Promise<UnlistenFn>;
  try {
    escuta = adaptadorEventosAtual<T>(evento, (payload) => {
      if (ativa) aoReceber(payload);
    });
  } catch {
    return () => {
      ativa = false;
    };
  }
  const encerrar = encerrarEscuta(escuta);
  return () => {
    ativa = false;
    encerrar();
  };
}

/** Hook React que assina um evento Tauri enquanto `ativo` for verdadeiro e limpa no desmonte. */
export function useEventoTauri<T = unknown>(
  evento: string,
  aoReceber: OuvinteEventoTauri<T>,
  ativo = true,
): void {
  const aoReceberRef = useRef(aoReceber);
  aoReceberRef.current = aoReceber;

  useEffect(() => {
    if (!ativo) return;
    return escutarEventoTauri<T>(evento, (payload) => {
      aoReceberRef.current(payload);
    });
  }, [evento, ativo]);
}
