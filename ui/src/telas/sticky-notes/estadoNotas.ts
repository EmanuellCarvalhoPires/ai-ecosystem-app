// Estado compartilhado das notas adesivas: lista, carregamento e erro.
// Usado pela janela principal e reaproveitável pelas janelas flutuantes (`useNotas`).
// Atualiza sozinho com `sticky-mudou` e, quando o arquivo muda fora do app, com `cofre-mudou`.
import { useCallback } from "react";
import { criarArmazem, escutarEventoTauri, useArmazem } from "../../estado/armazem";
import { EVENTO_COFRE, type MudancaCofre } from "../../navegacao/apiNavegacao";
import { mensagemDeErro } from "../../transporte/ipc";
import {
  EVENTO_STICKY_MUDOU,
  stickyConfigLer,
  stickyListar,
  type MudancaSticky,
  type NotaAdesiva,
} from "./apiSticky";
import { aplicarMudancaNota, mudancaAfetaPasta } from "./notasLogica";

/** Espera, em ms, para juntar várias mudanças do cofre numa só recarga. */
const ESPERA_RECARGA_MS = 250;

export interface EstadoNotas {
  notas: readonly NotaAdesiva[];
  /** Pasta das notas no cofre (da configuração); null até ser lida. */
  pasta: string | null;
  carregando: boolean;
  /** A primeira leitura já terminou (com sucesso ou erro). */
  carregada: boolean;
  erro: string | null;
}

const INICIAL: EstadoNotas = { notas: [], pasta: null, carregando: false, carregada: false, erro: null };

let sequencia = 0;

async function carregar(): Promise<void> {
  const minha = ++sequencia;
  armazem.definir((e) => ({ ...e, carregando: true }));
  try {
    const [notas, pasta] = await Promise.all([
      stickyListar(),
      stickyConfigLer()
        .then((c) => c.pasta)
        .catch(() => null),
    ]);
    if (minha !== sequencia) return;
    armazem.definir((e) => ({ ...e, notas, pasta: pasta ?? e.pasta, carregando: false, carregada: true, erro: null }));
  } catch (e) {
    if (minha !== sequencia) return;
    armazem.definir((atual) => ({ ...atual, carregando: false, carregada: true, erro: mensagemDeErro(e) }));
  }
}

const armazem = criarArmazem<EstadoNotas>(INICIAL, (definir) => {
  void carregar();
  let temporizador: ReturnType<typeof setTimeout> | undefined;
  const pararSticky = escutarEventoTauri<MudancaSticky>(EVENTO_STICKY_MUDOU, (m) => {
    definir((e) => ({ ...e, notas: aplicarMudancaNota(e.notas, m), erro: null }));
  });
  const pararCofre = escutarEventoTauri<MudancaCofre>(EVENTO_COFRE, (m) => {
    const pasta = armazem.ler().pasta;
    if (pasta !== null && !mudancaAfetaPasta(m, pasta)) return;
    clearTimeout(temporizador);
    temporizador = setTimeout(() => void carregar(), ESPERA_RECARGA_MS);
  });
  return () => {
    clearTimeout(temporizador);
    pararSticky();
    pararCofre();
  };
});

/** Recarrega a lista de notas do disco (botão "Tentar de novo"). */
export function recarregarNotas(): Promise<void> {
  return carregar();
}

/** Lista de notas ao vivo, com carregamento e erro. */
export function useNotas(): EstadoNotas & { recarregar: () => Promise<void> } {
  const estado = useArmazem(armazem);
  const recarregar = useCallback(() => carregar(), []);
  return { ...estado, recarregar };
}
