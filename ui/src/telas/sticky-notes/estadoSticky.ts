// Estado de interface do módulo Sticky Notes e Foco na janela principal: o que o corpo mostra
// (mural, nota aberta ou Fila de Foco), busca, filtro de cor, "Arquivadas" e as janelas
// flutuantes abertas. O painel esquerdo e o corpo leem o mesmo estado.
import { useSyncExternalStore } from "react";
import { mensagemDeErro } from "../../api";
import { avisar } from "../comum/avisos";
import {
  aoMudarJanelas,
  janelasFlutuantesListar,
  stickyCriar,
  type CorNota,
  type EstadoJanela,
} from "./apiSticky";
import { criarArmazem, encerrarEscuta } from "./armazem";
import { alternarCorNoFiltro, lerFiltroGuardado } from "./notasLogica";

export type VisaoSticky = "mural" | "nota" | "foco";

export interface EstadoSticky {
  visao: VisaoSticky;
  /** Nota aberta (id = nome do arquivo) quando a visão é "nota". */
  notaId: string | null;
  busca: string;
  /** Cores marcadas no filtro; vazio mostra todas. */
  cores: readonly CorNota[];
  arquivadasAbertas: boolean;
  /** Cada aumento pede o foco no título da nota aberta (nota recém-criada). */
  pedidoFocoTitulo: number;
}

export const CHAVE_FILTRO_COR = "aie2:sticky-notes:filtro-cor";

function lerCoresGuardadas(): CorNota[] {
  try {
    return lerFiltroGuardado(localStorage.getItem(CHAVE_FILTRO_COR));
  } catch {
    return [];
  }
}

function guardarCores(cores: readonly CorNota[]) {
  try {
    localStorage.setItem(CHAVE_FILTRO_COR, JSON.stringify(cores));
  } catch {
    // Sem armazenamento: o filtro vale só nesta sessão.
  }
}

const armazemUi = criarArmazem<EstadoSticky>(
  {
    visao: "mural",
    notaId: null,
    busca: "",
    cores: lerCoresGuardadas(),
    arquivadasAbertas: false,
    pedidoFocoTitulo: 0,
  },
  () => () => undefined,
);

/** Estado de interface do módulo (visão, busca, filtro, nota aberta). */
export function useSticky(): EstadoSticky {
  return useSyncExternalStore(armazemUi.assinar, armazemUi.ler);
}

export function lerSticky(): EstadoSticky {
  return armazemUi.ler();
}

export function abrirMural(): void {
  armazemUi.definir((e) => ({ ...e, visao: "mural", notaId: null }));
}

export function abrirNotaSticky(id: string, focarTitulo = false): void {
  armazemUi.definir((e) => ({
    ...e,
    visao: "nota",
    notaId: id,
    pedidoFocoTitulo: focarTitulo ? e.pedidoFocoTitulo + 1 : e.pedidoFocoTitulo,
  }));
}

export function abrirFilaDeFoco(): void {
  armazemUi.definir((e) => ({ ...e, visao: "foco", notaId: null }));
}

export function definirBusca(busca: string): void {
  armazemUi.definir((e) => (e.busca === busca ? e : { ...e, busca }));
}

export function alternarCor(cor: CorNota): void {
  armazemUi.definir((e) => {
    const cores = alternarCorNoFiltro(e.cores, cor);
    guardarCores(cores);
    return { ...e, cores };
  });
}

export function limparFiltroCor(): void {
  armazemUi.definir((e) => {
    if (e.cores.length === 0) return e;
    guardarCores([]);
    return { ...e, cores: [] };
  });
}

export function alternarArquivadas(): void {
  armazemUi.definir((e) => ({ ...e, arquivadasAbertas: !e.arquivadasAbertas }));
}

/** Cria uma nota vazia e a abre com o cursor no título; erro vira aviso na tela. */
export async function criarNotaSticky(cor?: CorNota): Promise<void> {
  try {
    const nota = await stickyCriar(cor);
    armazemUi.definir((e) => ({ ...e, busca: "", cores: [] }));
    abrirNotaSticky(nota.id, true);
  } catch (e) {
    avisar(`Não consegui criar a nota. ${mensagemDeErro(e)}`, { tipo: "erro", duracaoMs: 8000 });
  }
}

// ---- Janelas flutuantes ----

export interface EstadoJanelas {
  janelas: readonly EstadoJanela[];
  carregada: boolean;
}

const armazemJanelas = criarArmazem<EstadoJanelas>({ janelas: [], carregada: false }, (definir) => {
  janelasFlutuantesListar()
    .then((janelas) => definir(() => ({ janelas, carregada: true })))
    .catch(() => definir((e) => ({ ...e, carregada: true })));
  return encerrarEscuta(aoMudarJanelas((janelas) => definir(() => ({ janelas, carregada: true }))));
});

/** Janelas flutuantes (notas e o widget de Foco) ao vivo. */
export function useJanelas(): EstadoJanelas {
  return useSyncExternalStore(armazemJanelas.assinar, armazemJanelas.ler);
}

/** Janela aberta de uma nota, se houver. */
export function janelaDaNota(janelas: readonly EstadoJanela[], notaId: string): EstadoJanela | undefined {
  return janelas.find((j) => j.tipo === "nota" && j.nota_id === notaId && j.aberta);
}

/** O widget de Foco está aberto numa janela. */
export function widgetFocoAberto(janelas: readonly EstadoJanela[]): boolean {
  return janelas.some((j) => j.tipo === "foco" && j.aberta);
}
