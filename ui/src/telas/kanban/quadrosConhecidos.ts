// Saber se uma nota do cofre é um quadro Kanban, sem pesar na abertura de notas.
import { kanbanQuadros } from "./apiKanban";

/** Validade do cache da lista de quadros. */
export const VALIDADE_CACHE_MS = 30_000;
/** Validade do cache depois de uma falha, para não insistir a cada nota aberta. */
export const VALIDADE_FALHA_MS = 5_000;
/** Tempo máximo de espera pela lista quando o cache está vazio ou vencido. */
export const LIMITE_ESPERA_MS = 1_500;

/** Forma comparável de um caminho: barras normais, sem "./" ou "/" inicial, sem diferenciar maiúsculas. */
export function normalizarCaminho(caminho: string): string {
  return caminho
    .replace(/\\/g, "/")
    .replace(/\/{2,}/g, "/")
    .replace(/^(\.\/)+/, "")
    .replace(/^\//, "")
    .toLowerCase();
}

/** Se o caminho está entre os caminhos de quadros (comparação tolerante). */
export function caminhoEhQuadro(caminho: string, quadros: readonly string[]): boolean {
  const alvo = normalizarCaminho(caminho);
  return quadros.some((q) => normalizarCaminho(q) === alvo);
}

/** Dependências injetáveis, para testar sem relógio nem backend. */
export interface OpcoesQuadros {
  /** Busca os caminhos dos quadros do cofre. */
  buscar: () => Promise<string[]>;
  agora?: () => number;
  validadeMs?: number;
  validadeFalhaMs?: number;
  limiteEsperaMs?: number;
}

export interface QuadrosConhecidos {
  /** Resposta imediata se o cache está válido; null se vazio ou vencido. */
  consultarEmCache: (caminho: string) => boolean | null;
  /** Se a nota é um quadro; false em qualquer erro ou se a espera passar do limite. */
  ehQuadro: (caminho: string) => Promise<boolean>;
  /** Descarta o cache. */
  invalidar: () => void;
}

/** Cria o verificador de quadros, com cache de validade curta e uma única chamada em andamento. */
export function criarQuadrosConhecidos(opcoes: OpcoesQuadros): QuadrosConhecidos {
  const agora = opcoes.agora ?? Date.now;
  const validade = opcoes.validadeMs ?? VALIDADE_CACHE_MS;
  const validadeFalha = opcoes.validadeFalhaMs ?? VALIDADE_FALHA_MS;
  const limite = opcoes.limiteEsperaMs ?? LIMITE_ESPERA_MS;

  let caminhos: string[] = [];
  let venceEm = 0;
  let emAndamento: Promise<void> | null = null;
  let geracao = 0;

  function cacheValido(): boolean {
    return agora() < venceEm;
  }

  function carregar(): Promise<void> {
    if (emAndamento) return emAndamento;
    const minha = geracao;
    const chamada = (async () => {
      let lista: string[];
      let validadeAplicada: number;
      try {
        lista = await opcoes.buscar();
        validadeAplicada = validade;
      } catch {
        lista = [];
        validadeAplicada = validadeFalha;
      }
      if (minha === geracao) {
        caminhos = lista;
        venceEm = agora() + validadeAplicada;
      }
    })().finally(() => {
      if (emAndamento === chamada) emAndamento = null;
    });
    emAndamento = chamada;
    return chamada;
  }

  function esperarComLimite(): Promise<void> {
    return new Promise<void>((resolver) => {
      const relogio = setTimeout(resolver, limite);
      carregar().then(
        () => {
          clearTimeout(relogio);
          resolver();
        },
        () => {
          clearTimeout(relogio);
          resolver();
        },
      );
    });
  }

  return {
    consultarEmCache(caminho) {
      return cacheValido() ? caminhoEhQuadro(caminho, caminhos) : null;
    },
    async ehQuadro(caminho) {
      try {
        if (!cacheValido()) await esperarComLimite();
        return cacheValido() && caminhoEhQuadro(caminho, caminhos);
      } catch {
        return false;
      }
    },
    invalidar() {
      geracao++;
      venceEm = 0;
      caminhos = [];
      emAndamento = null;
    },
  };
}

const padrao = criarQuadrosConhecidos({
  buscar: async () => (await kanbanQuadros()).quadros.map((q) => q.filePath),
});

/** Resposta imediata do cache compartilhado; null se vazio ou vencido. */
export function quadroEmCache(caminho: string): boolean | null {
  return padrao.consultarEmCache(caminho);
}

/** Se a nota do cofre é um quadro Kanban (cache de 30 s, espera de até 1,5 s, false em erro). */
export function ehQuadro(caminho: string): Promise<boolean> {
  return padrao.ehQuadro(caminho);
}

/** Descarta o cache compartilhado (ex.: depois de criar um quadro). */
export function invalidarQuadros(): void {
  padrao.invalidar();
}
