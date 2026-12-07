// Armazém reativo único que consolida todas as contagens do sino de Aprovações
// (aprovações pendentes, propostas de edição por agentes e atualizações disponíveis),
// com adaptadores injetáveis para testes comportamentais em Node.
import { aprovacoesPendentes, EVENTO_APROVACAO, lerPreferenciasSistema } from "../api";
import { EVENTO_APROVACOES_MUDARAM } from "../componentes/pedidoAprovacao";
import { EVENTO_PROPOSTA, EVENTO_PROPOSTAS_MUDARAM, propostasListar } from "../editor/apiNotas";
import { criarArmazem, escutarEventoTauri, useArmazem, type Armazem } from "../estado/armazem";
import {
  EVENTO_ATUALIZACOES_MUDARAM,
  totalAtualizacoesDisponiveis,
  verificarAtualizacoesOficiais,
} from "../telas/configuracoes/atualizacaoOficial";

/** Intervalo da consulta periódica de aprovações e propostas pendentes. */
export const INTERVALO_SINO_MS = 30_000;
/** Atraso após a abertura do app para checar atualizações oficiais em segundo plano. */
export const ATRASO_VERIFICAR_ATUALIZACOES_MS = 4_000;

export interface EstadoSino {
  aprovacoes: number;
  propostas: number;
  atualizacoes: number;
  /** Soma mostrada no selo do sino. */
  total: number;
  /** Indica quando há propostas ou atualizações que destacam o sino. */
  alerta: boolean;
}

export interface AdaptadoresSino {
  listarAprovacoes?: () => Promise<readonly unknown[]>;
  listarPropostas?: () => Promise<readonly unknown[]>;
  contarAtualizacoes?: () => number;
  lerPreferenciasSistema?: () => Promise<{ verificar_atualizacoes_ao_abrir: boolean }>;
  verificarAtualizacoes?: () => Promise<unknown>;
  escutarEventoTauri?: <T = unknown>(evento: string, aoReceber: (payload: T) => void) => () => void;
  escutarEventoJanela?: (evento: string, ouvinte: () => void) => () => void;
  intervaloMs?: number;
  atrasoAtualizacaoMs?: number;
  agendarIntervalo?: (fn: () => void, ms: number) => ReturnType<typeof setInterval>;
  cancelarIntervalo?: (id: ReturnType<typeof setInterval>) => void;
  agendarTimeout?: (fn: () => void, ms: number) => ReturnType<typeof setTimeout>;
  cancelarTimeout?: (id: ReturnType<typeof setTimeout>) => void;
}

export interface AgregadorSino {
  armazem: Armazem<EstadoSino>;
  atualizarAprovacoes: () => Promise<void>;
  atualizarPropostas: () => Promise<void>;
  atualizarContagemAtualizacoes: () => void;
}

function montarEstado(aprovacoes: number, propostas: number, atualizacoes: number): EstadoSino {
  return {
    aprovacoes,
    propostas,
    atualizacoes,
    total: aprovacoes + propostas + atualizacoes,
    alerta: propostas > 0 || atualizacoes > 0,
  };
}

function escutarJanelaPadrao(evento: string, ouvinte: () => void): () => void {
  if (typeof window === "undefined") return () => undefined;
  window.addEventListener(evento, ouvinte);
  return () => window.removeEventListener(evento, ouvinte);
}

/** Cria uma instância isolada do agregador reativo do sino (inicia no primeiro assinante). */
export function criarAgregadorSino(adaptadores: AdaptadoresSino = {}): AgregadorSino {
  const listarAprovacoes = adaptadores.listarAprovacoes ?? aprovacoesPendentes;
  const listarPropostas = adaptadores.listarPropostas ?? (() => propostasListar());
  const contarAtualizacoes = adaptadores.contarAtualizacoes ?? totalAtualizacoesDisponiveis;
  const lerPreferencias = adaptadores.lerPreferenciasSistema ?? lerPreferenciasSistema;
  const verificarAtualizacoes =
    adaptadores.verificarAtualizacoes ?? (() => verificarAtualizacoesOficiais({ silencioso: true }));
  const escutarTauri = adaptadores.escutarEventoTauri ?? escutarEventoTauri;
  const escutarJanela = adaptadores.escutarEventoJanela ?? escutarJanelaPadrao;
  const intervaloMs = adaptadores.intervaloMs ?? INTERVALO_SINO_MS;
  const atrasoAtualizacaoMs = adaptadores.atrasoAtualizacaoMs ?? ATRASO_VERIFICAR_ATUALIZACOES_MS;
  const agendarIntervalo = adaptadores.agendarIntervalo ?? setInterval;
  const cancelarIntervalo = adaptadores.cancelarIntervalo ?? clearInterval;
  const agendarTimeout = adaptadores.agendarTimeout ?? setTimeout;
  const cancelarTimeout = adaptadores.cancelarTimeout ?? clearTimeout;

  let sessaoAtiva = false;
  let geracao = 0;

  function atualizarCampo(chave: "aprovacoes" | "propostas" | "atualizacoes", valor: number): void {
    armazem.definir((atual) => {
      if (atual[chave] === valor) return atual;
      const proximo = { ...atual, [chave]: valor };
      return montarEstado(proximo.aprovacoes, proximo.propostas, proximo.atualizacoes);
    });
  }

  async function atualizarAprovacoes(): Promise<void> {
    const minhaGeracao = geracao;
    try {
      const lista = await listarAprovacoes();
      if (sessaoAtiva && minhaGeracao === geracao) atualizarCampo("aprovacoes", lista.length);
    } catch {
      // Falha silenciosa na sondagem periódica.
    }
  }

  async function atualizarPropostas(): Promise<void> {
    const minhaGeracao = geracao;
    try {
      const lista = await listarPropostas();
      if (sessaoAtiva && minhaGeracao === geracao) atualizarCampo("propostas", lista.length);
    } catch {
      // Falha silenciosa na sondagem periódica.
    }
  }

  function atualizarContagemAtualizacoes(): void {
    atualizarCampo("atualizacoes", contarAtualizacoes());
  }

  const armazem = criarArmazem<EstadoSino>(montarEstado(0, 0, contarAtualizacoes()), () => {
    sessaoAtiva = true;
    const minhaGeracao = ++geracao;

    atualizarContagemAtualizacoes();
    void atualizarAprovacoes();
    void atualizarPropostas();

    const intervalo = agendarIntervalo(() => {
      void atualizarAprovacoes();
      void atualizarPropostas();
    }, intervaloMs);

    const timerAtualizacao = agendarTimeout(() => {
      void lerPreferencias()
        .then((prefs) => {
          if (sessaoAtiva && minhaGeracao === geracao && prefs.verificar_atualizacoes_ao_abrir) {
            return verificarAtualizacoes();
          }
          return undefined;
        })
        .catch(() => undefined);
    }, atrasoAtualizacaoMs);

    const limpezas = [
      escutarJanela(EVENTO_APROVACOES_MUDARAM, () => void atualizarAprovacoes()),
      escutarJanela(EVENTO_PROPOSTAS_MUDARAM, () => void atualizarPropostas()),
      escutarJanela(EVENTO_ATUALIZACOES_MUDARAM, atualizarContagemAtualizacoes),
      escutarTauri(EVENTO_APROVACAO, () => void atualizarAprovacoes()),
      escutarTauri(EVENTO_PROPOSTA, () => void atualizarPropostas()),
    ];

    return () => {
      sessaoAtiva = false;
      geracao++;
      cancelarIntervalo(intervalo);
      cancelarTimeout(timerAtualizacao);
      for (const limpar of limpezas) limpar();
    };
  });

  return {
    armazem,
    atualizarAprovacoes,
    atualizarPropostas,
    atualizarContagemAtualizacoes,
  };
}

const agregadorPadrao = criarAgregadorSino();

/** Armazém compartilhado com as contagens do sino da casca. */
export const armazemSino = agregadorPadrao.armazem;

/** Estado reativo do sino (aprovações, propostas, atualizações, total e alerta). */
export function useAgregadorSino(): EstadoSino {
  return useArmazem(armazemSino);
}
