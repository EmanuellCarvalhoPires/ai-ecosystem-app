// Modelo do canvas usado pela interface (nós, ligações e nó inicial) e a
// geometria da tela: limites, lados, curvas das ligações, enquadramento e zoom.
import { estiloPredominante, novoItem } from "./formatoCanvas";
import type { ArquivoCanvas, ItemCanvas } from "./formatoCanvas";

export type Lado = "top" | "right" | "bottom" | "left";
export type Ponta = "none" | "arrow";

/** Nó do canvas, já lido e com os tipos garantidos. */
export interface NoCanvas {
  id: string;
  tipo: string;
  x: number;
  y: number;
  largura: number;
  altura: number;
  cor: string | null;
  texto: string | null;
  arquivo: string | null;
  subcaminho: string | null;
  url: string | null;
  rotulo: string | null;
  recolhido: boolean;
  alinhamento: "left" | "center" | "right" | null;
  forma: string | null;
}

/** Ligação entre dois nós. */
export interface LigacaoCanvas {
  id: string;
  de: string;
  ladoDe: Lado | null;
  para: string;
  ladoPara: Lado | null;
  flutuanteDe: boolean;
  flutuantePara: boolean;
  pontaDe: Ponta;
  pontaPara: Ponta;
  cor: string | null;
  rotulo: string | null;
}

export interface Canvas {
  nos: NoCanvas[];
  ligacoes: LigacaoCanvas[];
  noInicial: string | null;
}

// ---- Leitura ----

function ehObjeto(valor: unknown): valor is Record<string, unknown> {
  return typeof valor === "object" && valor !== null && !Array.isArray(valor);
}

function texto(valor: unknown): string | null {
  return typeof valor === "string" ? valor : null;
}

function numero(valor: unknown): number {
  return typeof valor === "number" && Number.isFinite(valor) ? valor : 0;
}

function lado(valor: unknown): Lado | null {
  return valor === "top" || valor === "right" || valor === "bottom" || valor === "left" ? valor : null;
}

function ponta(valor: unknown, padrao: Ponta): Ponta {
  return valor === "none" || valor === "arrow" ? valor : padrao;
}

function alinhamento(valor: unknown): NoCanvas["alinhamento"] {
  return valor === "left" || valor === "center" || valor === "right" ? valor : null;
}

/** Nó a partir dos dados de um item com id. */
function lerNo(dados: Record<string, unknown>, id: string): NoCanvas {
  const estilo = ehObjeto(dados.styleAttributes) ? dados.styleAttributes : {};
  return {
    id,
    tipo: texto(dados.type) ?? "",
    x: numero(dados.x),
    y: numero(dados.y),
    largura: numero(dados.width),
    altura: numero(dados.height),
    cor: texto(dados.color),
    texto: texto(dados.text),
    arquivo: texto(dados.file),
    subcaminho: texto(dados.subpath),
    url: texto(dados.url),
    rotulo: texto(dados.label),
    recolhido: dados.collapsed === true,
    alinhamento: alinhamento(estilo.textAlign),
    forma: texto(estilo.shape),
  };
}

/** Ligação a partir dos dados de um item com id (padrão: fromEnd none, toEnd arrow). */
function lerLigacao(dados: Record<string, unknown>, id: string): LigacaoCanvas {
  return {
    id,
    de: texto(dados.fromNode) ?? "",
    ladoDe: lado(dados.fromSide),
    para: texto(dados.toNode) ?? "",
    ladoPara: lado(dados.toSide),
    flutuanteDe: dados.fromFloating === true,
    flutuantePara: dados.toFloating === true,
    pontaDe: ponta(dados.fromEnd, "none"),
    pontaPara: ponta(dados.toEnd, "arrow"),
    cor: texto(dados.color),
    rotulo: texto(dados.label),
  };
}

/** Id do item, ou null se ele não tiver um id de texto. */
function idDoItem(item: ItemCanvas): string | null {
  return texto(item.dados.id);
}

/** Modelo do canvas a partir do arquivo; itens sem id ficam de fora. */
export function canvasDoArquivo(a: ArquivoCanvas): Canvas {
  const nos: NoCanvas[] = [];
  for (const item of a.nos) {
    const id = idDoItem(item);
    if (id !== null) nos.push(lerNo(item.dados, id));
  }
  const ligacoes: LigacaoCanvas[] = [];
  for (const item of a.ligacoes) {
    const id = idDoItem(item);
    if (id !== null) ligacoes.push(lerLigacao(item.dados, id));
  }
  const metadata = a.outros.metadata;
  const noInicial = ehObjeto(metadata) ? texto(metadata.startNode) : null;
  return { nos, ligacoes, noInicial };
}

// ---- Escrita no arquivo ----

/** Grava a chave ou, com null, apaga. */
function gravar(dados: Record<string, unknown>, chave: string, valor: unknown): void {
  if (valor === null) delete dados[chave];
  else dados[chave] = valor;
}

/** Grava uma chave de styleAttributes, copiando o objeto para não mexer no lido. */
function gravarEstilo(dados: Record<string, unknown>, chave: string, valor: string | null): void {
  const atual = ehObjeto(dados.styleAttributes) ? dados.styleAttributes : null;
  if (atual === null && valor === null) return;
  const copia: Record<string, unknown> = { ...(atual ?? {}) };
  if (valor === null) delete copia[chave];
  else copia[chave] = valor;
  dados.styleAttributes = copia;
}

/** Dados do nó atualizados só nas chaves que o modelo representa e que mudaram. */
function atualizarNo(dadosLidos: Record<string, unknown>, no: NoCanvas): Record<string, unknown> {
  const dados = { ...dadosLidos };
  const lido = lerNo(dadosLidos, no.id);
  if (no.x !== lido.x) dados.x = no.x;
  if (no.y !== lido.y) dados.y = no.y;
  if (no.largura !== lido.largura) dados.width = no.largura;
  if (no.altura !== lido.altura) dados.height = no.altura;
  if (no.cor !== lido.cor) gravar(dados, "color", no.cor);
  if (no.texto !== lido.texto) gravar(dados, "text", no.texto);
  if (no.arquivo !== lido.arquivo) gravar(dados, "file", no.arquivo);
  if (no.subcaminho !== lido.subcaminho) gravar(dados, "subpath", no.subcaminho);
  if (no.url !== lido.url) gravar(dados, "url", no.url);
  if (no.rotulo !== lido.rotulo) gravar(dados, "label", no.rotulo);
  if (no.recolhido !== lido.recolhido) dados.collapsed = no.recolhido;
  if (no.alinhamento !== lido.alinhamento) gravarEstilo(dados, "textAlign", no.alinhamento);
  if (no.forma !== lido.forma) gravarEstilo(dados, "shape", no.forma);
  return dados;
}

/** Dados da ligação atualizados só nas chaves que o modelo representa e que mudaram. */
function atualizarLigacao(
  dadosLidos: Record<string, unknown>,
  l: LigacaoCanvas,
): Record<string, unknown> {
  const dados = { ...dadosLidos };
  const lida = lerLigacao(dadosLidos, l.id);
  if (l.de !== lida.de) dados.fromNode = l.de;
  if (l.ladoDe !== lida.ladoDe) gravar(dados, "fromSide", l.ladoDe);
  if (l.para !== lida.para) dados.toNode = l.para;
  if (l.ladoPara !== lida.ladoPara) gravar(dados, "toSide", l.ladoPara);
  if (l.flutuanteDe !== lida.flutuanteDe) dados.fromFloating = l.flutuanteDe;
  if (l.flutuantePara !== lida.flutuantePara) dados.toFloating = l.flutuantePara;
  if (l.pontaDe !== lida.pontaDe) dados.fromEnd = l.pontaDe;
  if (l.pontaPara !== lida.pontaPara) dados.toEnd = l.pontaPara;
  if (l.cor !== lida.cor) gravar(dados, "color", l.cor);
  if (l.rotulo !== lida.rotulo) gravar(dados, "label", l.rotulo);
  return dados;
}

/** Dados de um nó novo, com as chaves na ordem do Obsidian. */
function dadosDeNoNovo(no: NoCanvas): Record<string, unknown> {
  const dados: Record<string, unknown> = { id: no.id, type: no.tipo };
  if (no.texto !== null) dados.text = no.texto;
  if (no.arquivo !== null) dados.file = no.arquivo;
  if (no.subcaminho !== null) dados.subpath = no.subcaminho;
  if (no.url !== null) dados.url = no.url;
  dados.x = no.x;
  dados.y = no.y;
  dados.width = no.largura;
  dados.height = no.altura;
  if (no.cor !== null) dados.color = no.cor;
  if (no.rotulo !== null) dados.label = no.rotulo;
  if (no.recolhido) dados.collapsed = true;
  if (no.alinhamento !== null || no.forma !== null) {
    const estilo: Record<string, unknown> = {};
    if (no.alinhamento !== null) estilo.textAlign = no.alinhamento;
    if (no.forma !== null) estilo.shape = no.forma;
    dados.styleAttributes = estilo;
  }
  return dados;
}

/** Dados de uma ligação nova, com as chaves na ordem do Obsidian. */
function dadosDeLigacaoNova(l: LigacaoCanvas): Record<string, unknown> {
  const dados: Record<string, unknown> = { id: l.id, fromNode: l.de };
  if (l.ladoDe !== null) dados.fromSide = l.ladoDe;
  dados.toNode = l.para;
  if (l.ladoPara !== null) dados.toSide = l.ladoPara;
  if (l.cor !== null) dados.color = l.cor;
  if (l.rotulo !== null) dados.label = l.rotulo;
  if (l.pontaDe !== "none") dados.fromEnd = l.pontaDe;
  if (l.pontaPara !== "arrow") dados.toEnd = l.pontaPara;
  if (l.flutuanteDe) dados.fromFloating = true;
  if (l.flutuantePara) dados.toFloating = true;
  return dados;
}

/**
 * Itens do arquivo na ordem do modelo: os existentes atualizados, os novos no
 * estilo predominante; itens sem id continuam na posição em que estavam.
 */
function mesclarItens<T extends { id: string }>(
  itens: ItemCanvas[],
  modelo: T[],
  atualizar: (dados: Record<string, unknown>, m: T) => Record<string, unknown>,
  criar: (m: T) => Record<string, unknown>,
): ItemCanvas[] {
  const porId = new Map<string, ItemCanvas[]>();
  const semId: [number, ItemCanvas][] = [];
  itens.forEach((item, indice) => {
    const id = idDoItem(item);
    if (id === null) {
      semId.push([indice, item]);
      return;
    }
    const lista = porId.get(id);
    if (lista) lista.push(item);
    else porId.set(id, [item]);
  });
  const estilo = estiloPredominante(itens);
  const resultado: ItemCanvas[] = modelo.map((m) => {
    const existente = porId.get(m.id)?.shift();
    if (existente) return { ...existente, dados: atualizar(existente.dados, m) };
    return novoItem(criar(m), estilo);
  });
  for (const [indice, item] of semId) {
    resultado.splice(Math.min(indice, resultado.length), 0, item);
  }
  return resultado;
}

/** Novo arquivo com o modelo aplicado, mexendo só no que mudou. */
export function aplicarNoArquivo(a: ArquivoCanvas, c: Canvas): ArquivoCanvas {
  return {
    ...a,
    chavesTopo: [...a.chavesTopo],
    outros: { ...a.outros },
    nos: mesclarItens(a.nos, c.nos, atualizarNo, dadosDeNoNovo),
    ligacoes: mesclarItens(a.ligacoes, c.ligacoes, atualizarLigacao, dadosDeLigacaoNova),
  };
}

// ---- Geometria ----

export interface Retangulo {
  x: number;
  y: number;
  largura: number;
  altura: number;
}

/** Translação em px de tela e escala. */
export interface Vista {
  x: number;
  y: number;
  zoom: number;
}

export interface Ponto {
  x: number;
  y: number;
}

export const ZOOM_MINIMO = 0.02;
export const ZOOM_MAXIMO = 2;

function limitar(valor: number, minimo: number, maximo: number): number {
  return Math.min(maximo, Math.max(minimo, valor));
}

/** Retângulo que contém todos os nós, ou null sem nós. */
export function limitesDe(nos: NoCanvas[]): Retangulo | null {
  if (nos.length === 0) return null;
  let x1 = Infinity;
  let y1 = Infinity;
  let x2 = -Infinity;
  let y2 = -Infinity;
  for (const no of nos) {
    x1 = Math.min(x1, no.x);
    y1 = Math.min(y1, no.y);
    x2 = Math.max(x2, no.x + no.largura);
    y2 = Math.max(y2, no.y + no.altura);
  }
  return { x: x1, y: y1, largura: x2 - x1, altura: y2 - y1 };
}

function centro(no: NoCanvas): Ponto {
  return { x: no.x + no.largura / 2, y: no.y + no.altura / 2 };
}

/** Meio do lado do nó. */
export function pontoDoLado(no: NoCanvas, l: Lado): Ponto {
  switch (l) {
    case "top":
      return { x: no.x + no.largura / 2, y: no.y };
    case "right":
      return { x: no.x + no.largura, y: no.y + no.altura / 2 };
    case "bottom":
      return { x: no.x + no.largura / 2, y: no.y + no.altura };
    case "left":
      return { x: no.x, y: no.y + no.altura / 2 };
  }
}

/** Lado de `de` voltado para `para`, pelo vetor entre os centros. */
export function ladoMaisProximo(de: NoCanvas, para: NoCanvas): Lado {
  const a = centro(de);
  const b = centro(para);
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  if (Math.abs(dx) >= Math.abs(dy)) return dx >= 0 ? "right" : "left";
  return dy >= 0 ? "bottom" : "top";
}

/** Direção normal (para fora do nó) de cada lado. */
const NORMAL: Record<Lado, Ponto> = {
  top: { x: 0, y: -1 },
  right: { x: 1, y: 0 },
  bottom: { x: 0, y: 1 },
  left: { x: -1, y: 0 },
};

export interface CaminhoLigacao {
  /** Atributo d do <path>. */
  d: string;
  inicio: Ponto;
  fim: Ponto;
  /** Direção (radianos) da curva chegando ao fim, para a seta do fim. */
  anguloFim: number;
  /** Direção (radianos) apontando para o nó de origem, para a seta do início. */
  anguloInicio: number;
  /** Ponto da curva em t = 0,5. */
  meio: Ponto;
}

/** Curva cúbica da ligação; null se algum dos nós não existe. */
export function caminhoDaLigacao(
  l: LigacaoCanvas,
  nos: Map<string, NoCanvas>,
): CaminhoLigacao | null {
  const noDe = nos.get(l.de);
  const noPara = nos.get(l.para);
  if (!noDe || !noPara) return null;
  const ladoDe = l.ladoDe === null || l.flutuanteDe ? ladoMaisProximo(noDe, noPara) : l.ladoDe;
  const ladoPara =
    l.ladoPara === null || l.flutuantePara ? ladoMaisProximo(noPara, noDe) : l.ladoPara;
  const p1 = pontoDoLado(noDe, ladoDe);
  const p2 = pontoDoLado(noPara, ladoPara);
  const distancia = Math.hypot(p2.x - p1.x, p2.y - p1.y);
  const afastamento = limitar(distancia / 2, 30, 150);
  const n1 = NORMAL[ladoDe];
  const n2 = NORMAL[ladoPara];
  const c1 = { x: p1.x + n1.x * afastamento, y: p1.y + n1.y * afastamento };
  const c2 = { x: p2.x + n2.x * afastamento, y: p2.y + n2.y * afastamento };
  const d = `M ${p1.x} ${p1.y} C ${c1.x} ${c1.y}, ${c2.x} ${c2.y}, ${p2.x} ${p2.y}`;
  const meio = {
    x: 0.125 * p1.x + 0.375 * c1.x + 0.375 * c2.x + 0.125 * p2.x,
    y: 0.125 * p1.y + 0.375 * c1.y + 0.375 * c2.y + 0.125 * p2.y,
  };
  return {
    d,
    inicio: p1,
    fim: p2,
    anguloFim: Math.atan2(p2.y - c2.y, p2.x - c2.x),
    anguloInicio: Math.atan2(p1.y - c1.y, p1.x - c1.x),
    meio,
  };
}

/** Vista que mostra o retângulo inteiro, centralizado, com zoom até 100% e folga opcional embaixo. */
export function enquadrar(
  r: Retangulo,
  larguraTela: number,
  alturaTela: number,
  margem = 40,
  margemInferior = margem,
): Vista {
  const larguraUtil = Math.max(1, larguraTela - 2 * margem);
  const alturaUtil = Math.max(1, alturaTela - margem - margemInferior);
  const zx = r.largura > 0 ? larguraUtil / r.largura : Infinity;
  const zy = r.altura > 0 ? alturaUtil / r.altura : Infinity;
  const zoom = limitar(Math.min(zx, zy), ZOOM_MINIMO, 1);
  const centroY = margem + alturaUtil / 2;
  return {
    x: larguraTela / 2 - (r.x + r.largura / 2) * zoom,
    y: centroY - (r.y + r.altura / 2) * zoom,
    zoom,
  };
}

/** Vista com o nó no centro da tela. */
export function centralizarNo(
  no: NoCanvas,
  larguraTela: number,
  alturaTela: number,
  zoom = 1,
): Vista {
  const c = centro(no);
  return { x: larguraTela / 2 - c.x * zoom, y: alturaTela / 2 - c.y * zoom, zoom };
}

/** Converte um ponto da tela (px na área) para coordenadas do canvas. */
export function telaParaCanvas(v: Vista, px: number, py: number): Ponto {
  return { x: (px - v.x) / v.zoom, y: (py - v.y) / v.zoom };
}

/** Converte um ponto do canvas para px na área. */
export function canvasParaTela(v: Vista, x: number, y: number): Ponto {
  return { x: x * v.zoom + v.x, y: y * v.zoom + v.y };
}

/** Multiplica o zoom mantendo parado o ponto de tela (px, py); zoom limitado. */
export function aplicarZoom(v: Vista, fator: number, px: number, py: number): Vista {
  const zoom = limitar(v.zoom * fator, ZOOM_MINIMO, ZOOM_MAXIMO);
  const p = telaParaCanvas(v, px, py);
  return { x: px - p.x * zoom, y: py - p.y * zoom, zoom };
}

// ---- Cores e ordem ----

const HEXADECIMAL = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i;

/** Cor "1" a "6" vira a variável do tema; hexadecimal válido vale como está; o resto é ignorado. */
export function corDoNo(cor: string | null): { variavel: string } | { hex: string } | null {
  if (cor === null) return null;
  if (/^[1-6]$/.test(cor)) return { variavel: `var(--canvas-cor-${cor})` };
  if (HEXADECIMAL.test(cor)) return { hex: cor };
  return null;
}

/** Grupos primeiro (os maiores antes), depois os outros nós na ordem do arquivo. */
export function ordemDeDesenho(nos: NoCanvas[]): NoCanvas[] {
  const grupos = nos
    .filter((n) => n.tipo === "group")
    .map((n, indice) => ({ n, indice, area: n.largura * n.altura }))
    .sort((a, b) => b.area - a.area || a.indice - b.indice)
    .map((g) => g.n);
  return [...grupos, ...nos.filter((n) => n.tipo !== "group")];
}

// ---- Navegação por teclado ----

export type DirecaoNavegacao = "up" | "down" | "left" | "right";

/** Nós ordenados em ordem de leitura (cima para baixo, esquerda para direita). */
export function ordenarNosParaNavegacao(nos: NoCanvas[]): NoCanvas[] {
  return [...nos].sort((a, b) => a.y - b.y || a.x - b.x || a.id.localeCompare(b.id));
}

/**
 * Próximo nó na direção pedida pelo teclado. Sem nó atual, escolhe o primeiro
 * em ordem de leitura; sem candidato nessa direção, mantém o atual.
 */
export function proximoNoNaDirecao(
  nos: NoCanvas[],
  atualId: string | null,
  direcao: DirecaoNavegacao,
): string | null {
  if (nos.length === 0) return null;
  const ordenados = ordenarNosParaNavegacao(nos);
  const atual = atualId !== null ? ordenados.find((n) => n.id === atualId) : undefined;
  if (!atual) return ordenados[0].id;

  const origem = centro(atual);
  let melhorId: string | null = null;
  let melhorCusto = Infinity;

  for (const candidato of ordenados) {
    if (candidato.id === atual.id) continue;
    const c = centro(candidato);
    const dx = c.x - origem.x;
    const dy = c.y - origem.y;
    let primaria: number;
    let perpendicular: number;
    if (direcao === "right") {
      if (dx <= 0) continue;
      primaria = dx;
      perpendicular = Math.abs(dy);
    } else if (direcao === "left") {
      if (dx >= 0) continue;
      primaria = -dx;
      perpendicular = Math.abs(dy);
    } else if (direcao === "down") {
      if (dy <= 0) continue;
      primaria = dy;
      perpendicular = Math.abs(dx);
    } else {
      if (dy >= 0) continue;
      primaria = -dy;
      perpendicular = Math.abs(dx);
    }
    const custo = primaria + perpendicular * 2.5;
    if (custo < melhorCusto) {
      melhorCusto = custo;
      melhorId = candidato.id;
    }
  }

  return melhorId ?? atual.id;
}

/** Desloca a vista o mínimo necessário para manter o nó dentro da área útil. */
export function garantirNoVisivel(
  v: Vista,
  no: NoCanvas,
  larguraTela: number,
  alturaTela: number,
  margem = 48,
  margemInferior = 96,
): Vista {
  const sx1 = no.x * v.zoom + v.x;
  const sy1 = no.y * v.zoom + v.y;
  const sx2 = (no.x + no.largura) * v.zoom + v.x;
  const sy2 = (no.y + no.altura) * v.zoom + v.y;
  const limiteDireito = Math.max(margem + 1, larguraTela - margem);
  const limiteInferior = Math.max(margem + 1, alturaTela - margemInferior);

  let dx = 0;
  if (sx2 - sx1 > limiteDireito - margem) {
    dx = (larguraTela - (sx1 + sx2)) / 2;
  } else if (sx1 < margem) {
    dx = margem - sx1;
  } else if (sx2 > limiteDireito) {
    dx = limiteDireito - sx2;
  }

  let dy = 0;
  if (sy2 - sy1 > limiteInferior - margem) {
    dy = margem + (limiteInferior - margem) / 2 - (sy1 + sy2) / 2;
  } else if (sy1 < margem) {
    dy = margem - sy1;
  } else if (sy2 > limiteInferior) {
    dy = limiteInferior - sy2;
  }

  if (dx === 0 && dy === 0) return v;
  return { ...v, x: v.x + dx, y: v.y + dy };
}
