// Cache reativo persistente da árvore de arquivos do cofre.
//
// Mantém as entradas em memória e num snapshot em `localStorage` vinculado a `pastaCofre`,
// permitindo abrir/voltar para a seção Arquivos em 0 ms. Atualiza de forma incremental via
// `cofre-mudou` (`cofreArvoreDelta`) e mantém Kanban e Graphify totalmente desacoplados em
// segundo plano, sem nunca bloquear a exibição da árvore.
import { useEffect, useSyncExternalStore } from "react";
import { mensagemDeErro } from "../api";
import { escutarEventoTauri } from "../estado/armazem";
import {
  cofreArvore,
  cofreArvoreDelta,
  EVENTO_COFRE,
  type DeltaArvore,
  type EntradaArvore,
  type MudancaCofre,
} from "../navegacao/apiNavegacao";
import {
  EVENTO_GRAPHIFY_MUDOU,
  graphifyStatusArvore,
  type ResumoGraphifyArvore,
} from "../telas/graphify/apiGraphify";
import { kanbanQuadros } from "../telas/kanban/apiKanban";
import { normalizarCaminho } from "../telas/kanban/quadrosConhecidos";
import { ancestrais } from "./arvore";

/** Chave versionada do snapshot da árvore no localStorage. */
export const CHAVE_CACHE_ARVORE = "ai-ecosystem:cache-arvore:v1";

/** Debounce curto para agrupar caminhos de `cofre-mudou` numa só chamada de delta. */
const ATRASO_DELTA_MS = 150;
/** Debounce curto para `mudanca.tudo = true`. */
const ATRASO_RECARGA_TOTAL_MS = 250;

interface SnapshotArvore {
  versao: 1;
  pastaCofre: string;
  entradas: EntradaArvore[];
}

export interface EstadoCacheArvore {
  pastaCofre: string | null;
  entradas: EntradaArvore[] | null;
  quadros: ReadonlySet<string>;
  resumosGraphify: ReadonlyMap<string, ResumoGraphifyArvore>;
  erroCarga: string | null;
}

// ---------------------------------------------------------------------------
// Funções puras (testáveis sem DOM/IPC)
// ---------------------------------------------------------------------------

function normalizarCaminhoEntrada(caminho: string): string {
  return caminho.replace(/\\/g, "/").replace(/^\/+|\/+$/g, "");
}

function ultimoSegmento(caminho: string): string {
  const indice = caminho.lastIndexOf("/");
  return indice === -1 ? caminho : caminho.slice(indice + 1);
}

function nomeEExtensao(caminho: string): { nome: string; extensao: string } {
  const arquivo = ultimoSegmento(caminho);
  const ponto = arquivo.lastIndexOf(".");
  if (ponto > 0) {
    return {
      nome: arquivo.slice(0, ponto),
      extensao: arquivo.slice(ponto + 1).toLowerCase(),
    };
  }
  return { nome: arquivo, extensao: "" };
}

/** Cria uma entrada otimista de pasta para o cache da árvore. */
export function criarEntradaOtimistaPasta(caminho: string): EntradaArvore {
  const norm = normalizarCaminhoEntrada(caminho);
  return {
    caminho: norm,
    nome: ultimoSegmento(norm),
    extensao: "",
    eh_pasta: true,
    tamanho: 0,
    mtime_ms: 0,
  };
}

/** Cria uma entrada otimista de arquivo genérico para o cache da árvore. */
export function criarEntradaOtimistaArquivo(
  caminho: string,
  tamanho = 0,
  mtimeMs = Date.now(),
): EntradaArvore {
  const norm = normalizarCaminhoEntrada(caminho);
  const { nome, extensao } = nomeEExtensao(norm);
  return {
    caminho: norm,
    nome,
    extensao,
    eh_pasta: false,
    tamanho,
    mtime_ms: mtimeMs,
  };
}

/** Cria uma entrada otimista de nota Markdown para o cache da árvore. */
export function criarEntradaOtimistaNota(
  caminho: string,
  tamanho = 0,
  mtimeMs = Date.now(),
): EntradaArvore {
  return criarEntradaOtimistaArquivo(caminho, tamanho, mtimeMs);
}

function garantirAncestraisNoMapa(mapa: Map<string, EntradaArvore>, caminho: string): void {
  for (const ancestral of ancestrais(caminho)) {
    if (ancestral !== "" && !mapa.has(ancestral)) {
      mapa.set(ancestral, criarEntradaOtimistaPasta(ancestral));
    }
  }
}

/** Aplica um delta incremental do backend sobre a lista atual de entradas. */
export function aplicarDeltaArvore(
  entradas: readonly EntradaArvore[],
  delta: DeltaArvore,
): EntradaArvore[] {
  const mapa = new Map<string, EntradaArvore>();
  for (const entrada of entradas) {
    mapa.set(entrada.caminho, entrada);
  }

  for (const bruto of delta.removidas) {
    const caminho = normalizarCaminhoEntrada(bruto);
    if (caminho === "") continue;
    mapa.delete(caminho);
    const prefixo = `${caminho}/`;
    for (const chave of [...mapa.keys()]) {
      if (chave.startsWith(prefixo)) mapa.delete(chave);
    }
  }

  for (const entrada of delta.atualizadas) {
    const norm = normalizarCaminhoEntrada(entrada.caminho);
    if (norm === "") continue;
    garantirAncestraisNoMapa(mapa, norm);
    mapa.set(norm, entrada.caminho === norm ? entrada : { ...entrada, caminho: norm });
  }

  return [...mapa.values()];
}

/** Insere (ou substitui) uma entrada otimista na lista e garante as pastas ancestrais. */
export function inserirEntradaNaLista(
  entradas: readonly EntradaArvore[],
  entrada: EntradaArvore,
): EntradaArvore[] {
  const norm = normalizarCaminhoEntrada(entrada.caminho);
  if (norm === "") return [...entradas];
  const mapa = new Map<string, EntradaArvore>();
  for (const item of entradas) {
    mapa.set(item.caminho, item);
  }
  garantirAncestraisNoMapa(mapa, norm);
  mapa.set(norm, entrada.caminho === norm ? entrada : { ...entrada, caminho: norm });
  return [...mapa.values()];
}

/** Remove uma entrada (e seus descendentes, se pasta) da lista. */
export function removerEntradaDaLista(
  entradas: readonly EntradaArvore[],
  caminho: string,
  ehPasta: boolean,
): EntradaArvore[] {
  const norm = normalizarCaminhoEntrada(caminho);
  if (norm === "") return [...entradas];
  const prefixo = `${norm}/`;
  return entradas.filter(
    (item) => item.caminho !== norm && !(ehPasta && item.caminho.startsWith(prefixo)),
  );
}

/** Renomeia ou move uma entrada (e seus descendentes, se pasta) garantindo os ancestrais do destino. */
export function renomearEntradaNaLista(
  entradas: readonly EntradaArvore[],
  de: string,
  para: string,
  ehPasta: boolean,
): EntradaArvore[] {
  const deNorm = normalizarCaminhoEntrada(de);
  const paraNorm = normalizarCaminhoEntrada(para);
  if (deNorm === "" || paraNorm === "" || deNorm === paraNorm) return [...entradas];

  const prefixoDe = `${deNorm}/`;
  const mapa = new Map<string, EntradaArvore>();

  for (const item of entradas) {
    if (item.caminho === deNorm) {
      if (item.eh_pasta || ehPasta) {
        mapa.set(paraNorm, {
          ...item,
          caminho: paraNorm,
          nome: ultimoSegmento(paraNorm),
          extensao: "",
          eh_pasta: true,
        });
      } else {
        const { nome, extensao } = nomeEExtensao(paraNorm);
        mapa.set(paraNorm, {
          ...item,
          caminho: paraNorm,
          nome,
          extensao,
          eh_pasta: false,
        });
      }
    } else if (ehPasta && item.caminho.startsWith(prefixoDe)) {
      const novoCaminho = `${paraNorm}${item.caminho.slice(deNorm.length)}`;
      if (item.eh_pasta) {
        mapa.set(novoCaminho, {
          ...item,
          caminho: novoCaminho,
          nome: ultimoSegmento(novoCaminho),
        });
      } else {
        const { nome, extensao } = nomeEExtensao(novoCaminho);
        mapa.set(novoCaminho, {
          ...item,
          caminho: novoCaminho,
          nome,
          extensao,
        });
      }
    } else {
      mapa.set(item.caminho, item);
    }
  }

  garantirAncestraisNoMapa(mapa, paraNorm);
  return [...mapa.values()];
}

function obterStoragePadrao(): Storage | null {
  try {
    return typeof localStorage !== "undefined" ? localStorage : null;
  } catch {
    return null;
  }
}

/** Lê o snapshot persistido em `localStorage` se pertencer ao mesmo `pastaCofre`. */
export function lerSnapshotArvore(
  pastaCofre: string | null,
  storage: Storage | null = obterStoragePadrao(),
): EntradaArvore[] | null {
  if (!pastaCofre || !storage) return null;
  try {
    const bruto = storage.getItem(CHAVE_CACHE_ARVORE);
    if (!bruto) return null;
    const dados = JSON.parse(bruto) as Partial<SnapshotArvore> | null;
    if (
      !dados ||
      dados.versao !== 1 ||
      dados.pastaCofre !== pastaCofre ||
      !Array.isArray(dados.entradas)
    ) {
      return null;
    }
    return dados.entradas;
  } catch {
    return null;
  }
}

/** Persiste o snapshot da árvore em `localStorage` para o `pastaCofre` atual. */
export function salvarSnapshotArvore(
  pastaCofre: string | null,
  entradas: readonly EntradaArvore[],
  storage: Storage | null = obterStoragePadrao(),
): void {
  if (!pastaCofre || !storage) return;
  try {
    const snapshot: SnapshotArvore = {
      versao: 1,
      pastaCofre,
      entradas: [...entradas],
    };
    storage.setItem(CHAVE_CACHE_ARVORE, JSON.stringify(snapshot));
  } catch {
    // Quota excedida ou armazenamento indisponível: segue só em memória.
  }
}

// ---------------------------------------------------------------------------
// Store reativo global (sobrevive à desmontagem de ArvoreArquivos)
// ---------------------------------------------------------------------------

const ESTADO_VAZIO: EstadoCacheArvore = {
  pastaCofre: null,
  entradas: null,
  quadros: new Set(),
  resumosGraphify: new Map(),
  erroCarga: null,
};

let estadoAtual: EstadoCacheArvore = ESTADO_VAZIO;
const ouvintes = new Set<() => void>();
let geracaoCofre = 0;
let inicializadoParaCofre: string | null | undefined = undefined;
let escutasAtivas: (() => void)[] | null = null;
let caminhosPendentes = new Set<string>();
let timerDelta: number | undefined;
let timerRecargaTotal: number | undefined;
let recargaTotalPendenteVisibilidade = false;
let listenerVisibilidadeAtivo = false;

function notificarOuvintes(): void {
  for (const aviso of [...ouvintes]) aviso();
}

function atualizarEstado(alterar: (atual: EstadoCacheArvore) => EstadoCacheArvore): void {
  const proximo = alterar(estadoAtual);
  if (proximo === estadoAtual) return;
  estadoAtual = proximo;
  notificarOuvintes();
}

function persistirEntradasAtuais(): void {
  if (estadoAtual.entradas !== null) {
    salvarSnapshotArvore(estadoAtual.pastaCofre, estadoAtual.entradas);
  }
}

/** Recarrega somente `cofreArvore()` em background, sem esperar Kanban ou Graphify. */
export async function forcarRecargaArvore(): Promise<void> {
  const geracao = geracaoCofre;
  try {
    const lista = await cofreArvore();
    if (geracao !== geracaoCofre) return;
    atualizarEstado((atual) => ({
      ...atual,
      entradas: lista,
      erroCarga: null,
    }));
    salvarSnapshotArvore(estadoAtual.pastaCofre, lista);
  } catch (e) {
    if (geracao !== geracaoCofre) return;
    atualizarEstado((atual) => ({
      ...atual,
      erroCarga: mensagemDeErro(e),
    }));
  }
}

/** Recarrega a lista de quadros Kanban em segundo plano (independente da árvore). */
export async function recarregarQuadrosArvore(): Promise<void> {
  const geracao = geracaoCofre;
  const listaQuadros = await kanbanQuadros().catch(() => null);
  if (geracao !== geracaoCofre || listaQuadros === null) return;
  const conjunto = new Set(listaQuadros.quadros.map((q) => normalizarCaminho(q.filePath)));
  atualizarEstado((atual) => ({
    ...atual,
    quadros: conjunto,
  }));
}

/** Recarrega o status Graphify em segundo plano (independente da árvore). */
export async function recarregarGraphifyArvore(): Promise<void> {
  const geracao = geracaoCofre;
  const listaGraphify = await graphifyStatusArvore().catch(() => null);
  if (geracao !== geracaoCofre || listaGraphify === null) return;
  const mapa = new Map(listaGraphify.map((g) => [normalizarCaminho(g.caminho), g]));
  atualizarEstado((atual) => ({
    ...atual,
    resumosGraphify: mapa,
  }));
}

async function processarDeltaPendente(): Promise<void> {
  const caminhos = [...caminhosPendentes];
  caminhosPendentes = new Set();
  if (caminhos.length === 0) return;

  const geracao = geracaoCofre;
  const mudouMd = caminhos.some((c) => c.toLowerCase().endsWith(".md"));
  const mudouGraphify = caminhos.some((c) => c.toLowerCase().endsWith(".graphify"));

  if (estadoAtual.entradas === null) {
    await forcarRecargaArvore();
  } else {
    try {
      const delta = await cofreArvoreDelta(caminhos);
      if (geracao !== geracaoCofre) return;
      atualizarEstado((atual) => {
        if (atual.entradas === null) return atual;
        return {
          ...atual,
          entradas: aplicarDeltaArvore(atual.entradas, delta),
          erroCarga: null,
        };
      });
      persistirEntradasAtuais();
    } catch {
      if (geracao === geracaoCofre) {
        await forcarRecargaArvore();
      }
    }
  }

  if (geracao !== geracaoCofre) return;
  if (mudouMd) void recarregarQuadrosArvore();
  if (mudouGraphify) void recarregarGraphifyArvore();
}

function aoReceberMudancaCofre(mudanca: MudancaCofre): void {
  if (mudanca.tudo || mudanca.caminhos.length === 0) {
    if (typeof window !== "undefined") window.clearTimeout(timerRecargaTotal);
    caminhosPendentes.clear();
    const executar = () => {
      if (typeof document !== "undefined" && document.hidden) {
        recargaTotalPendenteVisibilidade = true;
        return;
      }
      void forcarRecargaArvore();
      void recarregarQuadrosArvore();
    };
    if (typeof window !== "undefined") {
      timerRecargaTotal = window.setTimeout(executar, ATRASO_RECARGA_TOTAL_MS);
    } else {
      executar();
    }
    return;
  }

  for (const caminho of mudanca.caminhos) {
    if (caminho) caminhosPendentes.add(caminho);
  }
  if (typeof window !== "undefined") {
    window.clearTimeout(timerDelta);
    timerDelta = window.setTimeout(() => {
      void processarDeltaPendente();
    }, ATRASO_DELTA_MS);
  } else {
    void processarDeltaPendente();
  }
}

function garantirListenersGlobais(): void {
  if (escutasAtivas !== null) return;
  const pararCofre = escutarEventoTauri<MudancaCofre>(EVENTO_COFRE, aoReceberMudancaCofre);
  const pararGraphify = escutarEventoTauri(EVENTO_GRAPHIFY_MUDOU, () => {
    void recarregarGraphifyArvore();
  });
  escutasAtivas = [pararCofre, pararGraphify];

  if (!listenerVisibilidadeAtivo && typeof document !== "undefined") {
    listenerVisibilidadeAtivo = true;
    document.addEventListener("visibilitychange", () => {
      if (!document.hidden && recargaTotalPendenteVisibilidade) {
        recargaTotalPendenteVisibilidade = false;
        void forcarRecargaArvore();
        void recarregarQuadrosArvore();
      }
    });
  }
}

/**
 * Garante que o cache da árvore está alinhado ao `pastaCofre` atual, com listeners globais ativos.
 * Se o cofre já está carregado em memória, devolve instantaneamente sem limpar o estado.
 */
export function sincronizarCacheArvore(pastaCofre: string | null): void {
  garantirListenersGlobais();

  if (inicializadoParaCofre === pastaCofre) {
    // Mesmo cofre já sincronizado; se ainda não há entradas em memória (ex.: erro anterior), tenta de novo.
    if (estadoAtual.entradas === null) {
      const snapshot = lerSnapshotArvore(pastaCofre);
      if (snapshot !== null) {
        atualizarEstado((atual) => ({ ...atual, entradas: snapshot }));
      }
      void forcarRecargaArvore();
    }
    return;
  }

  inicializadoParaCofre = pastaCofre;
  geracaoCofre += 1;
  caminhosPendentes.clear();
  if (typeof window !== "undefined") {
    window.clearTimeout(timerDelta);
    window.clearTimeout(timerRecargaTotal);
  }
  recargaTotalPendenteVisibilidade = false;

  const snapshot = lerSnapshotArvore(pastaCofre);
  atualizarEstado(() => ({
    pastaCofre,
    entradas: snapshot,
    quadros: new Set(),
    resumosGraphify: new Map(),
    erroCarga: null,
  }));

  // Cargas totalmente desacopladas em segundo plano.
  void forcarRecargaArvore();
  void recarregarQuadrosArvore();
  void recarregarGraphifyArvore();
}

/** Insere uma entrada otimista imediatamente no cache da árvore e atualiza o snapshot. */
export function inserirEntradaOtimista(entrada: EntradaArvore): void {
  atualizarEstado((atual) => {
    const base = atual.entradas ?? [];
    return {
      ...atual,
      entradas: inserirEntradaNaLista(base, entrada),
    };
  });
  persistirEntradasAtuais();
}

/** Remove uma entrada otimista imediatamente do cache da árvore e atualiza o snapshot. */
export function removerEntradaOtimista(caminho: string, ehPasta: boolean): void {
  atualizarEstado((atual) => {
    if (atual.entradas === null) return atual;
    return {
      ...atual,
      entradas: removerEntradaDaLista(atual.entradas, caminho, ehPasta),
    };
  });
  persistirEntradasAtuais();
}

/** Renomeia ou move uma entrada otimista imediatamente no cache da árvore e atualiza o snapshot. */
export function renomearEntradaOtimista(de: string, para: string, ehPasta: boolean): void {
  atualizarEstado((atual) => {
    if (atual.entradas === null) return atual;
    return {
      ...atual,
      entradas: renomearEntradaNaLista(atual.entradas, de, para, ehPasta),
    };
  });
  persistirEntradasAtuais();
}

function assinar(aviso: () => void): () => void {
  ouvintes.add(aviso);
  return () => {
    ouvintes.delete(aviso);
  };
}

function lerEstado(): EstadoCacheArvore {
  return estadoAtual;
}

/**
 * Hook React que entrega o estado da árvore imediatamente do cache (memória ou snapshot)
 * e mantém sincronização incremental em segundo plano.
 */
export function useCacheArvore(pastaCofre: string | null): EstadoCacheArvore {
  // Hidratação síncrona do snapshot no primeiro render para evitar qualquer frame vazio.
  if (inicializadoParaCofre !== pastaCofre && estadoAtual.pastaCofre !== pastaCofre) {
    const snapshot = lerSnapshotArvore(pastaCofre);
    estadoAtual = {
      pastaCofre,
      entradas: snapshot,
      quadros: new Set(),
      resumosGraphify: new Map(),
      erroCarga: null,
    };
  }

  const estado = useSyncExternalStore(assinar, lerEstado, lerEstado);

  useEffect(() => {
    sincronizarCacheArvore(pastaCofre);
  }, [pastaCofre]);

  return estado;
}

/** Restaura o estado interno do módulo (uso exclusivo em testes unitários). */
export function resetarCacheArvoreParaTestes(): void {
  if (escutasAtivas !== null) {
    for (const parar of escutasAtivas) parar();
    escutasAtivas = null;
  }
  if (typeof window !== "undefined") {
    window.clearTimeout(timerDelta);
    window.clearTimeout(timerRecargaTotal);
  }
  caminhosPendentes.clear();
  recargaTotalPendenteVisibilidade = false;
  inicializadoParaCofre = undefined;
  geracaoCofre += 1;
  estadoAtual = ESTADO_VAZIO;
  notificarOuvintes();
}
