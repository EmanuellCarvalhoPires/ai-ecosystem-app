// Estado compartilhado das notas adesivas: lista, carregamento e erro.
// Usado pela janela principal e reaproveitável pelas janelas flutuantes (`useNotas`).
// Atualiza sozinho com `sticky-mudou` e, quando o arquivo muda fora do app, com `cofre-mudou`.
import { useCallback, useSyncExternalStore } from "react";
import { mensagemDeErro } from "../../api";
import { aoMudarCofre } from "../../navegacao/apiNavegacao";
import { aoMudarSticky, stickyConfigLer, stickyListar, type NotaAdesiva } from "./apiSticky";
import { criarArmazem, encerrarEscuta } from "./armazem";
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
    if (!Array.isArray(notas)) {
      throw new Error("O módulo Sticky Notes retornou uma resposta inválida. Atualize-o no Catálogo de módulos.");
    }
    armazem.definir((e) => ({ ...e, notas, pasta: pasta ?? e.pasta, carregando: false, carregada: true, erro: null }));
  } catch (e) {
    if (minha !== sequencia) return;
    armazem.definir((atual) => ({ ...atual, carregando: false, carregada: true, erro: mensagemDeErro(e) }));
  }
}

const armazem = criarArmazem<EstadoNotas>(INICIAL, (definir) => {
  void carregar();
  let temporizador: number | undefined;
  const pararSticky = encerrarEscuta(
    aoMudarSticky((m) => {
      definir((e) => ({ ...e, notas: aplicarMudancaNota(e.notas, m), erro: null }));
    }),
  );
  const pararCofre = encerrarEscuta(
    aoMudarCofre((m) => {
      const pasta = armazem.ler().pasta;
      if (pasta !== null && !mudancaAfetaPasta(m, pasta)) return;
      window.clearTimeout(temporizador);
      temporizador = window.setTimeout(() => void carregar(), ESPERA_RECARGA_MS);
    }),
  );
  return () => {
    window.clearTimeout(temporizador);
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
  const estado = useSyncExternalStore(armazem.assinar, armazem.ler);
  const recarregar = useCallback(() => carregar(), []);
  return { ...estado, recarregar };
}
