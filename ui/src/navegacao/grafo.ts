// Funções puras do grafo do cofre: preparo dos dados para a simulação de forças,
// geometria da vista (zoom, deslocamento, acerto de nós), escolha dos rótulos,
// filtro, grupos e opções salvas. Sem DOM nem React.
import type { SimulationLinkDatum, SimulationNodeDatum } from "d3-force";
import type { Grafo, NoGrafo } from "./apiNavegacao";

/** Nó na simulação: os dados do cofre mais a posição que o d3-force preenche. */
export interface NoSimulado extends SimulationNodeDatum {
  id: string;
  rotulo: string;
  tipo: NoGrafo["tipo"];
  grau: number;
}

/** Aresta na simulação; `source` e `target` começam como ids e o d3-force os troca pelos nós. */
export interface ArestaSimulada extends SimulationLinkDatum<NoSimulado> {
  de: string;
  para: string;
}

/** Vista do grafo: deslocamento da tela (x, y) e escala (k). */
export interface Transformacao {
  x: number;
  y: number;
  k: number;
}

/** Escala mínima e máxima da vista. */
const ESCALA_MINIMA = 0.1;
const ESCALA_MAXIMA = 4;
/** Folga, em pixels, ao redor do raio do nó para acertar o clique. */
const FOLGA_ACERTO_PX = 2;
/** Raio máximo de um nó (antes do multiplicador de tamanho). */
const RAIO_MAXIMO = 12;

/** Limita a escala ao intervalo permitido. */
function limitarEscala(k: number): number {
  return Math.min(ESCALA_MAXIMA, Math.max(ESCALA_MINIMA, k));
}

/** Cópias dos nós e das arestas do grafo prontas para a simulação; a entrada não muda. */
export function prepararGrafo(grafo: Grafo): { nos: NoSimulado[]; arestas: ArestaSimulada[] } {
  const nos: NoSimulado[] = grafo.nos.map((no) => ({
    id: no.id,
    rotulo: no.rotulo,
    tipo: no.tipo,
    grau: no.grau,
  }));
  const arestas: ArestaSimulada[] = grafo.arestas.map((aresta) => ({
    de: aresta.de,
    para: aresta.para,
    source: aresta.de,
    target: aresta.para,
  }));
  return { nos, arestas };
}

/**
 * Raio do nó: cresce com o grau, no máximo 12, vezes o multiplicador de
 * tamanho (padrão 1, que mantém o comportamento original).
 */
export function raioDoNo(grau: number, multiplicador = 1): number {
  return Math.min(RAIO_MAXIMO, 3 + Math.sqrt(Math.max(0, grau)) * 1.5) * multiplicador;
}

/** Ids ligados ao nó por uma aresta, em qualquer sentido (varre todas as arestas). */
export function vizinhosDe(arestas: { de: string; para: string }[], id: string): Set<string> {
  const vizinhos = new Set<string>();
  for (const aresta of arestas) {
    if (aresta.de === id) vizinhos.add(aresta.para);
    else if (aresta.para === id) vizinhos.add(aresta.de);
  }
  return vizinhos;
}

/**
 * Mapa de adjacência: id do nó para o conjunto dos ids ligados a ele, nos dois
 * sentidos. Construído uma vez por grafo carregado; o hover consulta o mapa
 * em vez de varrer as arestas. Laços (aresta de um nó para ele mesmo) não
 * contam como vizinhança.
 */
export function construirAdjacencia(arestas: { de: string; para: string }[]): Map<string, Set<string>> {
  const adjacencia = new Map<string, Set<string>>();
  const ligar = (a: string, b: string) => {
    let conjunto = adjacencia.get(a);
    if (conjunto === undefined) {
      conjunto = new Set<string>();
      adjacencia.set(a, conjunto);
    }
    conjunto.add(b);
  };
  for (const aresta of arestas) {
    if (aresta.de === aresta.para) continue;
    ligar(aresta.de, aresta.para);
    ligar(aresta.para, aresta.de);
  }
  return adjacencia;
}

/** Converte um ponto da tela para as coordenadas do mundo. */
export function paraMundo(ponto: { x: number; y: number }, t: Transformacao): { x: number; y: number } {
  return { x: (ponto.x - t.x) / t.k, y: (ponto.y - t.y) / t.k };
}

/** Converte um ponto do mundo para as coordenadas da tela. */
export function paraTela(ponto: { x: number; y: number }, t: Transformacao): { x: number; y: number } {
  return { x: ponto.x * t.k + t.x, y: ponto.y * t.k + t.y };
}

/** Nó mais próximo cujo raio (mais 2 px) contém o ponto da tela; null se nenhum. */
export function noEm(
  nos: NoSimulado[],
  ponto: { x: number; y: number },
  t: Transformacao,
  multiplicador = 1,
): NoSimulado | null {
  const mundo = paraMundo(ponto, t);
  let melhor: NoSimulado | null = null;
  let menorDistancia = Infinity;
  for (const no of nos) {
    if (no.x === undefined || no.y === undefined) continue;
    const distancia = Math.hypot(no.x - mundo.x, no.y - mundo.y);
    if (distancia <= raioDoNo(no.grau, multiplicador) + FOLGA_ACERTO_PX && distancia < menorDistancia) {
      melhor = no;
      menorDistancia = distancia;
    }
  }
  return melhor;
}

/** Vista que enquadra todos os nós, centralizada, com escala entre 0.1 e 4. */
export function ajustarAoConteudo(
  nos: NoSimulado[],
  largura: number,
  altura: number,
  margem = 40,
): Transformacao {
  let minX = Infinity;
  let maxX = -Infinity;
  let minY = Infinity;
  let maxY = -Infinity;
  for (const no of nos) {
    if (no.x === undefined || no.y === undefined) continue;
    minX = Math.min(minX, no.x);
    maxX = Math.max(maxX, no.x);
    minY = Math.min(minY, no.y);
    maxY = Math.max(maxY, no.y);
  }
  if (!Number.isFinite(minX)) return { x: largura / 2, y: altura / 2, k: 1 };
  const larguraConteudo = maxX - minX;
  const alturaConteudo = maxY - minY;
  const escalaX = larguraConteudo > 0 ? Math.max(1, largura - 2 * margem) / larguraConteudo : Infinity;
  const escalaY = alturaConteudo > 0 ? Math.max(1, altura - 2 * margem) / alturaConteudo : Infinity;
  const k = limitarEscala(Math.min(escalaX, escalaY));
  const centroX = (minX + maxX) / 2;
  const centroY = (minY + maxY) / 2;
  return { x: largura / 2 - centroX * k, y: altura / 2 - centroY * k, k };
}

/** Aproxima (fator > 1) ou afasta mantendo parado o ponto da tela; a escala fica entre 0.1 e 4. */
export function zoomEm(
  t: Transformacao,
  ponto: { x: number; y: number },
  fator: number,
): Transformacao {
  const k = limitarEscala(t.k * fator);
  const razao = k / t.k;
  return { x: ponto.x - (ponto.x - t.x) * razao, y: ponto.y - (ponto.y - t.y) * razao, k };
}

/** Centraliza a vista em um nó mantendo a escala atual (ou ao menos 1x). */
export function centralizarNoNo(
  no: { x?: number; y?: number },
  largura: number,
  altura: number,
  kAtual = 1,
): Transformacao {
  const k = limitarEscala(Math.max(1, kAtual));
  const x = no.x ?? 0;
  const y = no.y ?? 0;
  return { x: largura / 2 - x * k, y: altura / 2 - y * k, k };
}

/** Ordena os nós para a lista acessível: maior grau primeiro e, em empate, ordem alfabética do rótulo. */
export function ordenarNosParaLista(nos: readonly NoSimulado[]): NoSimulado[] {
  return [...nos].sort((a, b) => b.grau - a.grau || a.rotulo.localeCompare(b.rotulo, "pt-BR"));
}

/** Próximo nó ao navegar por teclado (ArrowDown/ArrowRight avançam, ArrowUp/ArrowLeft voltam, Home/End vão às pontas). */
export function proximoNoNaLista(
  nosOrdenados: readonly NoSimulado[],
  selecionadoId: string | null,
  tecla: string,
): NoSimulado | null {
  if (nosOrdenados.length === 0) return null;
  const indiceAtual = selecionadoId === null ? -1 : nosOrdenados.findIndex((n) => n.id === selecionadoId);
  if (tecla === "Home") return nosOrdenados[0] ?? null;
  if (tecla === "End") return nosOrdenados[nosOrdenados.length - 1] ?? null;
  if (tecla === "ArrowDown" || tecla === "ArrowRight") {
    const proximo = indiceAtual < 0 ? 0 : (indiceAtual + 1) % nosOrdenados.length;
    return nosOrdenados[proximo] ?? null;
  }
  if (tecla === "ArrowUp" || tecla === "ArrowLeft") {
    const anterior = indiceAtual <= 0 ? nosOrdenados.length - 1 : indiceAtual - 1;
    return nosOrdenados[anterior] ?? null;
  }
  return null;
}

// ---------------------------------------------------------------------------
// Texto: filtro e grupos
// ---------------------------------------------------------------------------

/** Texto sem acentos e em minúsculas, para comparar sem diferenciar nenhum dos dois. */
export function normalizarTexto(texto: string): string {
  return texto.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
}

/**
 * Ids dos nós que casam com a consulta (por rótulo ou por caminho, sem
 * diferenciar acentos nem maiúsculas). Consulta vazia devolve null: nenhum
 * filtro, todos os nós valem.
 */
export function filtrarNosPorTexto(
  nos: { id: string; rotulo: string }[],
  consulta: string,
): Set<string> | null {
  const termo = normalizarTexto(consulta.trim());
  if (termo === "") return null;
  const casados = new Set<string>();
  for (const no of nos) {
    if (normalizarTexto(no.rotulo).includes(termo) || normalizarTexto(no.id).includes(termo)) {
      casados.add(no.id);
    }
  }
  return casados;
}

/** Nomes das variáveis CSS que um grupo pode usar como cor. */
export const CORES_GRUPO = ["--accent", "--info", "--success", "--warning", "--danger"] as const;

/** Cor de um grupo: o nome de uma das variáveis do tema. */
export type CorGrupo = (typeof CORES_GRUPO)[number];

/** Grupo do grafo: consulta sobre o caminho do nó e a cor dos nós que casam. */
export interface GrupoGrafo {
  consulta: string;
  cor: CorGrupo;
}

/** Máximo de grupos. */
export const MAXIMO_GRUPOS = 8;

/** Primeiro grupo cuja consulta casa com o caminho do nó (sem acentos nem maiúsculas); null se nenhum. */
export function grupoDoNo(no: { id: string }, grupos: readonly GrupoGrafo[]): GrupoGrafo | null {
  const caminho = normalizarTexto(no.id);
  for (const grupo of grupos) {
    const termo = normalizarTexto(grupo.consulta.trim());
    if (termo !== "" && caminho.includes(termo)) return grupo;
  }
  return null;
}

// ---------------------------------------------------------------------------
// Opções salvas
// ---------------------------------------------------------------------------

/** Todas as opções da tela do grafo, guardadas no localStorage. */
export interface OpcoesGrafoSalvas {
  /** Vão ao backend (cofreGrafo). */
  tags: boolean;
  anexos: boolean;
  /** Ligado: não inclui os links que não resolvem para nenhum arquivo. */
  apenasExistentes: boolean;
  orfas: boolean;
  /** Grafo local em torno da última nota aberta, com a profundidade de 1 a 5. */
  local: boolean;
  profundidade: number;
  /** Só do cliente: busca por rótulo ou caminho e grupos de cor. */
  busca: string;
  grupos: GrupoGrafo[];
  /** Tela. */
  setas: boolean;
  /** 0 a 1: com valor baixo os rótulos aparecem com pouco zoom. */
  limiteTexto: number;
  /** Multiplicador do raio dos nós, 0.5 a 3. */
  tamanhoNos: number;
  /** Espessura das arestas em pixels, 0.5 a 4. */
  grossuraLinks: number;
  /** Forças: centrípeta 0 a 1, repulsão (intensidade) 0 a 200, links 0 a 2 (1 = padrão do d3), distância 10 a 200. */
  forcaCentro: number;
  forcaRepulsao: number;
  forcaLinks: number;
  distanciaLinks: number;
}

/** Valores padrão das opções. */
export const OPCOES_PADRAO_GRAFO: OpcoesGrafoSalvas = {
  tags: false,
  anexos: false,
  apenasExistentes: true,
  orfas: true,
  local: false,
  profundidade: 2,
  busca: "",
  grupos: [],
  setas: false,
  limiteTexto: 0.3,
  tamanhoNos: 1,
  grossuraLinks: 1,
  forcaCentro: 0.25,
  forcaRepulsao: 40,
  forcaLinks: 1,
  distanciaLinks: 50,
};

/** Identificador de um padrão de forças (preset) do grafo. */
export type IdPadraoForcas = "equilibrado" | "espacado" | "compacto" | "aglomerados";

/** Valores das quatro forças de um padrão predefinido. */
export type ValoresForcasGrafo = Pick<
  OpcoesGrafoSalvas,
  "forcaCentro" | "forcaRepulsao" | "forcaLinks" | "distanciaLinks"
>;

/** Padrão de forças predefinido para o grafo. */
export interface PadraoForcas extends ValoresForcasGrafo {
  id: IdPadraoForcas;
  rotulo: string;
  descricao: string;
}

/** Padrões de forças disponíveis no painel do grafo. */
export const PADROES_FORCAS: readonly PadraoForcas[] = [
  {
    id: "equilibrado",
    rotulo: "Equilibrado",
    descricao: "Padrão equilibrado para cofres médios",
    forcaCentro: 0.25,
    forcaRepulsao: 40,
    forcaLinks: 1,
    distanciaLinks: 50,
  },
  {
    id: "espacado",
    rotulo: "Espaçado",
    descricao: "Ligações longas e pouca repulsão, como no Obsidian",
    forcaCentro: 0.5,
    forcaRepulsao: 10,
    forcaLinks: 1,
    distanciaLinks: 200,
  },
  {
    id: "compacto",
    rotulo: "Compacto",
    descricao: "Aproxima os nós do centro para visão geral rápida",
    forcaCentro: 0.6,
    forcaRepulsao: 25,
    forcaLinks: 1.2,
    distanciaLinks: 30,
  },
  {
    id: "aglomerados",
    rotulo: "Aglomerados",
    descricao: "Destaca grupos fortemente conectados",
    forcaCentro: 0.15,
    forcaRepulsao: 80,
    forcaLinks: 1.5,
    distanciaLinks: 40,
  },
];

/** Devolve os valores de forças do padrão pedido. */
export function valoresDoPadraoForcas(id: IdPadraoForcas): ValoresForcasGrafo {
  const achado = PADROES_FORCAS.find((p) => p.id === id) ?? PADROES_FORCAS[0]!;
  return {
    forcaCentro: achado.forcaCentro,
    forcaRepulsao: achado.forcaRepulsao,
    forcaLinks: achado.forcaLinks,
    distanciaLinks: achado.distanciaLinks,
  };
}

/** Identifica qual padrão de forças corresponde às opções atuais, ou null se personalizado. */
export function padraoForcasAtivo(opcoes: ValoresForcasGrafo): IdPadraoForcas | null {
  for (const padrao of PADROES_FORCAS) {
    if (
      Math.abs(opcoes.forcaCentro - padrao.forcaCentro) < 1e-6 &&
      Math.abs(opcoes.forcaRepulsao - padrao.forcaRepulsao) < 1e-6 &&
      Math.abs(opcoes.forcaLinks - padrao.forcaLinks) < 1e-6 &&
      Math.abs(opcoes.distanciaLinks - padrao.distanciaLinks) < 1e-6
    ) {
      return padrao.id;
    }
  }
  return null;
}

/** Tamanho máximo do texto da busca e da consulta de um grupo. */
const TAMANHO_MAXIMO_CONSULTA = 200;

function booleanoOu(valor: unknown, padrao: boolean): boolean {
  return typeof valor === "boolean" ? valor : padrao;
}

function numeroEm(valor: unknown, minimo: number, maximo: number, padrao: number): number {
  return typeof valor === "number" && Number.isFinite(valor) && valor >= minimo && valor <= maximo
    ? valor
    : padrao;
}

function textoOu(valor: unknown, padrao: string): string {
  return typeof valor === "string" && valor.length <= TAMANHO_MAXIMO_CONSULTA ? valor : padrao;
}

/** Lê a lista de grupos descartando os itens inválidos; no máximo 8. */
function lerGrupos(valor: unknown): GrupoGrafo[] {
  if (!Array.isArray(valor)) return [];
  const grupos: GrupoGrafo[] = [];
  for (const item of valor) {
    if (grupos.length >= MAXIMO_GRUPOS) break;
    if (typeof item !== "object" || item === null) continue;
    const { consulta, cor } = item as Record<string, unknown>;
    if (typeof consulta !== "string" || consulta.length > TAMANHO_MAXIMO_CONSULTA) continue;
    if (!(CORES_GRUPO as readonly unknown[]).includes(cor)) continue;
    grupos.push({ consulta, cor: cor as CorGrupo });
  }
  return grupos;
}

/**
 * Lê as opções salvas (texto JSON do localStorage) e mescla com os padrões.
 * Aceita o formato antigo (`naoResolvidos` e `filtro` no lugar de
 * `apenasExistentes` e `busca`). Texto ausente, inválido, campo desconhecido
 * ou fora do intervalo voltam ao padrão.
 */
export function lerOpcoesGrafoSalvas(texto: string | null): OpcoesGrafoSalvas {
  const padrao = OPCOES_PADRAO_GRAFO;
  if (texto === null) return padrao;
  let valor: unknown;
  try {
    valor = JSON.parse(texto);
  } catch {
    return padrao;
  }
  if (typeof valor !== "object" || valor === null || Array.isArray(valor)) return padrao;
  const o = valor as Record<string, unknown>;
  const apenasExistentes =
    typeof o.apenasExistentes === "boolean"
      ? o.apenasExistentes
      : typeof o.naoResolvidos === "boolean"
        ? !o.naoResolvidos
        : padrao.apenasExistentes;
  const profundidade =
    typeof o.profundidade === "number" && Number.isInteger(o.profundidade) && o.profundidade >= 1 && o.profundidade <= 5
      ? o.profundidade
      : padrao.profundidade;
  return {
    tags: booleanoOu(o.tags, padrao.tags),
    anexos: booleanoOu(o.anexos, padrao.anexos),
    apenasExistentes,
    orfas: booleanoOu(o.orfas, padrao.orfas),
    local: booleanoOu(o.local, padrao.local),
    profundidade,
    busca: textoOu(o.busca, textoOu(o.filtro, padrao.busca)),
    grupos: lerGrupos(o.grupos),
    setas: booleanoOu(o.setas, padrao.setas),
    limiteTexto: numeroEm(o.limiteTexto, 0, 1, padrao.limiteTexto),
    tamanhoNos: numeroEm(o.tamanhoNos, 0.5, 3, padrao.tamanhoNos),
    grossuraLinks: numeroEm(o.grossuraLinks, 0.5, 4, padrao.grossuraLinks),
    forcaCentro: numeroEm(o.forcaCentro, 0, 1, padrao.forcaCentro),
    forcaRepulsao: numeroEm(o.forcaRepulsao, 0, 200, padrao.forcaRepulsao),
    forcaLinks: numeroEm(o.forcaLinks, 0, 2, padrao.forcaLinks),
    distanciaLinks: numeroEm(o.distanciaLinks, 10, 200, padrao.distanciaLinks),
  };
}

// ---------------------------------------------------------------------------
// Rótulos
// ---------------------------------------------------------------------------

/** Máximo de rótulos sem hover e com hover. */
export const MAXIMO_ROTULOS = 80;
export const MAXIMO_ROTULOS_HOVER = 50;
/** Máximo de vizinhos do nó sob o mouse que recebem rótulo. */
export const MAXIMO_VIZINHOS_ROTULADOS = 12;
/** Quantos candidatos, por prioridade, são examinados contra a sobreposição. */
const MAXIMO_CANDIDATOS = 600;
/** Lado das células da grade espacial da anti-sobreposição, em pixels. */
const CELULA_GRADE_PX = 64;
/** Folga entre rótulos, em pixels. */
const FOLGA_ROTULOS_PX = 2;
/** Folga, fora da área, em que um nó ainda conta como visível. */
const MARGEM_AREA_PX = 20;
/** Tamanho máximo do texto de um rótulo (o resto vira reticências). */
const CARACTERES_MAXIMOS_ROTULO = 32;
/** Grau a partir do qual a prioridade do nó por grau é a máxima. */
const GRAU_DE_REFERENCIA = 63;

/** Rótulo escolhido: texto, centro horizontal e topo na tela (pixels) e tamanho do retângulo. */
export interface RotuloEscolhido {
  id: string;
  texto: string;
  x: number;
  y: number;
  largura: number;
  altura: number;
}

/** Entrada de `escolherRotulos`. */
export interface EntradaRotulos {
  /** Nós visíveis (já filtrados), com posição no mundo. */
  nos: readonly NoSimulado[];
  t: Transformacao;
  /** Tamanho da área do desenho, em pixels. */
  largura: number;
  altura: number;
  /** 0 a 1: com valor baixo os rótulos aparecem com pouco zoom. */
  limiteVisibilidade: number;
  /** Id do nó sob o mouse ou null. */
  hover: string | null;
  /** Vizinhos do nó sob o mouse. */
  vizinhos: ReadonlySet<string>;
  /** Multiplicador do raio dos nós (padrão 1). */
  tamanhoNos?: number;
  /** Tamanho da fonte em pixels (padrão 12). */
  fontePx?: number;
  /** Largura do texto em pixels (ex.: measureText); sem ele, estima pelo tamanho da fonte. */
  medir?: (texto: string) => number;
}

/**
 * Escala mínima da vista para o rótulo de um nó aparecer:
 * `limite * 4 * (1 - 0.75 * importancia)`, em que a importância vai de 0 a 1
 * com o grau (`log2(1 + grau) / 6`, limitada a 1). Com limite 0 aparece em
 * qualquer escala; com limite 1 um nó de grau 0 só com zoom 4 e um hub com 1.
 */
export function escalaMinimaDoRotulo(grau: number, limite: number): number {
  const importancia = Math.min(1, Math.log2(1 + Math.max(0, grau)) / Math.log2(1 + GRAU_DE_REFERENCIA));
  return limite * ESCALA_MAXIMA * (1 - 0.75 * importancia);
}

/** Texto do rótulo, encurtado com reticências. */
function textoDoRotulo(rotulo: string): string {
  return rotulo.length > CARACTERES_MAXIMOS_ROTULO
    ? `${rotulo.slice(0, CARACTERES_MAXIMOS_ROTULO - 1)}…`
    : rotulo;
}

/** Prioridade: maior grau primeiro; empate pelo id, para a escolha não oscilar. */
function compararPrioridade(a: NoSimulado, b: NoSimulado): number {
  return b.grau - a.grau || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0);
}

/**
 * Escolhe os rótulos a desenhar, em coordenadas da tela.
 *
 * Sem hover: nós na área cuja escala mínima (`escalaMinimaDoRotulo`) cabe na
 * escala atual, do maior para o menor grau, no máximo 80. Com hover: o nó sob
 * o mouse e, no máximo, os 12 vizinhos de maior grau (limite total 50).
 * Em ambos os casos um rótulo cujo retângulo colide com um já aceito é
 * descartado; a colisão usa uma grade espacial, então o custo não é O(n²).
 */
export function escolherRotulos(entrada: EntradaRotulos): RotuloEscolhido[] {
  const { nos, t, largura, altura, hover, vizinhos } = entrada;
  const fonte = entrada.fontePx ?? 12;
  const medir = entrada.medir ?? ((texto: string) => texto.length * fonte * 0.55);
  const multiplicador = entrada.tamanhoNos ?? 1;
  const naArea = (x: number, y: number) =>
    x >= -MARGEM_AREA_PX && x <= largura + MARGEM_AREA_PX && y >= -MARGEM_AREA_PX && y <= altura + MARGEM_AREA_PX;

  let candidatos: NoSimulado[];
  let maximo: number;
  if (hover !== null) {
    maximo = MAXIMO_ROTULOS_HOVER;
    let noHover: NoSimulado | null = null;
    // Os melhores vizinhos, mantidos em ordem de prioridade numa lista curta.
    const melhores: NoSimulado[] = [];
    for (const no of nos) {
      if (no.x === undefined || no.y === undefined) continue;
      if (no.id === hover) {
        noHover = no;
        continue;
      }
      if (!vizinhos.has(no.id)) continue;
      if (!naArea(no.x * t.k + t.x, no.y * t.k + t.y)) continue;
      if (melhores.length === MAXIMO_VIZINHOS_ROTULADOS && compararPrioridade(no, melhores[melhores.length - 1]!) >= 0) {
        continue;
      }
      let posicao = melhores.length;
      while (posicao > 0 && compararPrioridade(no, melhores[posicao - 1]!) < 0) posicao -= 1;
      melhores.splice(posicao, 0, no);
      if (melhores.length > MAXIMO_VIZINHOS_ROTULADOS) melhores.pop();
    }
    candidatos = noHover === null ? melhores : [noHover, ...melhores];
  } else {
    maximo = MAXIMO_ROTULOS;
    candidatos = [];
    for (const no of nos) {
      if (no.x === undefined || no.y === undefined) continue;
      if (t.k < escalaMinimaDoRotulo(no.grau, entrada.limiteVisibilidade)) continue;
      if (!naArea(no.x * t.k + t.x, no.y * t.k + t.y)) continue;
      candidatos.push(no);
    }
    candidatos.sort(compararPrioridade);
    if (candidatos.length > MAXIMO_CANDIDATOS) candidatos.length = MAXIMO_CANDIDATOS;
  }

  // Grade espacial: cada célula guarda os retângulos aceitos que a tocam.
  const grade = new Map<number, { esquerda: number; direita: number; topo: number; base: number }[]>();
  const chave = (cx: number, cy: number) => cx * 100_000 + cy;
  const escolhidos: RotuloEscolhido[] = [];
  const alturaRotulo = Math.ceil(fonte * 1.25);

  for (const no of candidatos) {
    if (escolhidos.length >= maximo) break;
    if (no.x === undefined || no.y === undefined) continue;
    const texto = textoDoRotulo(no.rotulo);
    const larguraRotulo = medir(texto);
    const x = no.x * t.k + t.x;
    const y = no.y * t.k + t.y + raioDoNo(no.grau, multiplicador) * t.k + FOLGA_ROTULOS_PX;
    const retangulo = {
      esquerda: x - larguraRotulo / 2 - FOLGA_ROTULOS_PX,
      direita: x + larguraRotulo / 2 + FOLGA_ROTULOS_PX,
      topo: y - FOLGA_ROTULOS_PX,
      base: y + alturaRotulo + FOLGA_ROTULOS_PX,
    };
    const colunaInicial = Math.floor(retangulo.esquerda / CELULA_GRADE_PX);
    const colunaFinal = Math.floor(retangulo.direita / CELULA_GRADE_PX);
    const linhaInicial = Math.floor(retangulo.topo / CELULA_GRADE_PX);
    const linhaFinal = Math.floor(retangulo.base / CELULA_GRADE_PX);

    let colide = false;
    for (let cx = colunaInicial; cx <= colunaFinal && !colide; cx++) {
      for (let cy = linhaInicial; cy <= linhaFinal && !colide; cy++) {
        const aceitos = grade.get(chave(cx, cy));
        if (aceitos === undefined) continue;
        colide = aceitos.some(
          (r) =>
            retangulo.esquerda < r.direita &&
            retangulo.direita > r.esquerda &&
            retangulo.topo < r.base &&
            retangulo.base > r.topo,
        );
      }
    }
    if (colide) continue;

    for (let cx = colunaInicial; cx <= colunaFinal; cx++) {
      for (let cy = linhaInicial; cy <= linhaFinal; cy++) {
        const k = chave(cx, cy);
        const lista = grade.get(k);
        if (lista === undefined) grade.set(k, [retangulo]);
        else lista.push(retangulo);
      }
    }
    escolhidos.push({ id: no.id, texto, x, y, largura: larguraRotulo, altura: alturaRotulo });
  }
  return escolhidos;
}
