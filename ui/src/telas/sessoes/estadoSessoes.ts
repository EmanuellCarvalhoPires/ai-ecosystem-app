// Estado compartilhado da tela Logs de Sessão entre o painel esquerdo (lista e filtros)
// e a área central (cabeçalho, ações e linha do tempo da sessão selecionada).
import { criarArmazem, useArmazem } from "../../estado/armazem";
import { mensagemDeErro } from "../../transporte/ipc";
import {
  iaLocalLogsListar,
  resumoDoLogIaLocal,
  sessoesListar,
  type DetalheSessao,
  type ResumoSessao,
} from "./apiSessoes";
import type { DetalheIaLocal, MetaLogIaLocal } from "./iaLocal";
import {
  FILTRO_SESSOES_VAZIO,
  juntarListas,
  PASSO_LISTA_SESSOES,
  TETO_LISTA_SESSOES,
  type FiltroSessoes,
} from "./sessoes";

/** Intervalo da atualização automática da lista enquanto a aba está visível. */
const INTERVALO_ATUALIZACAO_MS = 30_000;

/** Sessão aberta na área central, compartilhada com o painel "Resumo da execução". */
export interface DetalheEscolhida {
  /** Chave (`agente:id`) da sessão a que o detalhe pertence. */
  chave: string;
  /** Claude Code ou Antigravity. */
  sessao: DetalheSessao | null;
  /** IA local. */
  ia: DetalheIaLocal | null;
}

export interface EstadoSessoes {
  lista: ResumoSessao[] | null;
  erroLista: string | null;
  atualizando: boolean;
  agoraMs: number;
  limite: number;
  filtro: FiltroSessoes;
  escolhida: string | null;
  detalhe: DetalheEscolhida | null;
}

/** Chave estável de uma sessão (o mesmo id pode existir em agentes diferentes). */
export function chaveDaSessao(sessao: ResumoSessao): string {
  return `${sessao.agente}:${sessao.id}`;
}

const armazem = criarArmazem<EstadoSessoes>({
  lista: null,
  erroLista: null,
  atualizando: false,
  agoraMs: Date.now(),
  limite: PASSO_LISTA_SESSOES,
  filtro: FILTRO_SESSOES_VAZIO,
  escolhida: null,
  detalhe: null,
});

let contadorLista = 0;
let observadoresAuto = 0;
let temporizadorAuto: ReturnType<typeof setInterval> | null = null;

function atualizarEstado(parcial: Partial<EstadoSessoes>) {
  armazem.definir((atual) => ({ ...atual, ...parcial }));
}

/** Carrega a lista de sessões do backend descartando respostas antigas. */
export function carregarListaSessoes(limiteNovo?: number): void {
  const limiteUsado = limiteNovo ?? armazem.ler().limite;
  const numero = ++contadorLista;
  atualizarEstado({ atualizando: true, ...(limiteNovo !== undefined ? { limite: limiteNovo } : {}) });
  // Os logs da IA local entram na mesma lista; se a leitura deles falhar, a lista segue sem eles.
  Promise.all([sessoesListar(limiteUsado), iaLocalLogsListar().catch(() => [] as MetaLogIaLocal[])])
    .then(([sessoes, logsIa]) => {
      if (numero !== contadorLista) return;
      atualizarEstado({
        lista: juntarListas(sessoes, logsIa.map(resumoDoLogIaLocal)),
        agoraMs: Date.now(),
        erroLista: null,
        atualizando: false,
      });
    })
    .catch((e: unknown) => {
      if (numero !== contadorLista) return;
      atualizarEstado({
        erroLista: mensagemDeErro(e),
        atualizando: false,
      });
    });
}

/** Pede mais sessões até o teto permitido. */
export function carregarMaisSessoes(): void {
  const atual = armazem.ler().limite;
  const proximo = Math.min(atual + PASSO_LISTA_SESSOES, TETO_LISTA_SESSOES);
  if (proximo === atual) return;
  carregarListaSessoes(proximo);
}

/** Atualiza os filtros da lista de sessões. */
export function definirFiltroSessoes(filtro: FiltroSessoes): void {
  atualizarEstado({ filtro });
}

/** Seleciona a sessão pela chave estável (`agente:id`). */
export function escolherSessao(chave: string | null): void {
  if (chave === armazem.ler().escolhida) return;
  atualizarEstado({ escolhida: chave, detalhe: null });
}

/** Publica o detalhe da sessão aberta na área central para o painel "Resumo da execução". */
export function publicarDetalheSessao(detalhe: DetalheEscolhida | null): void {
  atualizarEstado({ detalhe });
}

/** Inicia o carregamento e a atualização periódica enquanto houver ao menos um assinante ativo. */
export function iniciarAtualizacaoSessoes(): () => void {
  observadoresAuto += 1;
  if (observadoresAuto === 1) {
    if (!armazem.ler().atualizando) carregarListaSessoes();
    temporizadorAuto = setInterval(() => {
      if (document.visibilityState === "visible") carregarListaSessoes();
    }, INTERVALO_ATUALIZACAO_MS);
  }
  return () => {
    observadoresAuto = Math.max(0, observadoresAuto - 1);
    if (observadoresAuto === 0 && temporizadorAuto !== null) {
      clearInterval(temporizadorAuto);
      temporizadorAuto = null;
    }
  };
}

/** Assina o estado compartilhado dos Logs de Sessão. */
export function useEstadoSessoes(): EstadoSessoes {
  return useArmazem(armazem);
}
