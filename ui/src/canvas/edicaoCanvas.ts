// Operações de edição do canvas. Todas são puras e imutáveis: devolvem um novo
// Canvas (ou o mesmo, quando nada muda) e mantêm as referências dos nós e das
// ligações que não mudaram. Coordenadas e tamanhos saem sempre inteiros.
import { limitesDe } from "./modeloCanvas";
import type { Canvas, Lado, LigacaoCanvas, NoCanvas, Retangulo } from "./modeloCanvas";

/** Largura mínima de um nó. */
export const LARGURA_MINIMA = 50;
/** Altura mínima de um nó. */
export const ALTURA_MINIMA = 30;
/** Folga entre o retângulo dos nós e a borda de um grupo novo. */
const FOLGA_GRUPO = 20;

/** Id novo: 16 caracteres hexadecimais minúsculos, como os do Obsidian. */
export function novoId(aleatorio: () => number = Math.random): string {
  let id = "";
  for (let i = 0; i < 16; i++) {
    const digito = Math.min(15, Math.max(0, Math.floor(aleatorio() * 16)));
    id += digito.toString(16);
  }
  return id;
}

/** Indica se o nó está inteiramente dentro do retângulo. */
function dentroDe(no: NoCanvas, r: Retangulo): boolean {
  return (
    no.x >= r.x &&
    no.y >= r.y &&
    no.x + no.largura <= r.x + r.largura &&
    no.y + no.altura <= r.y + r.altura
  );
}

/** Nós (exceto o próprio grupo) inteiramente dentro do retângulo do grupo. */
export function filhosDoGrupo(c: Canvas, idGrupo: string): string[] {
  const grupo = c.nos.find((n) => n.id === idGrupo);
  if (!grupo) return [];
  return c.nos.filter((n) => n.id !== idGrupo && dentroDe(n, grupo)).map((n) => n.id);
}

/**
 * Move os nós; cada grupo movido leva junto os filhos que tinha antes do
 * movimento. Nenhum nó anda duas vezes.
 */
export function moverNos(c: Canvas, ids: string[], dx: number, dy: number): Canvas {
  if (dx === 0 && dy === 0) return c;
  const mover = new Set<string>();
  for (const id of ids) {
    const no = c.nos.find((n) => n.id === id);
    if (!no) continue;
    mover.add(id);
    if (no.tipo === "group") for (const filho of filhosDoGrupo(c, id)) mover.add(filho);
  }
  if (mover.size === 0) return c;
  return {
    ...c,
    nos: c.nos.map((n) =>
      mover.has(n.id) ? { ...n, x: Math.round(n.x + dx), y: Math.round(n.y + dy) } : n,
    ),
  };
}

/** Alça de redimensionar: lados e cantos pelos pontos cardeais. */
export type Alca = "n" | "s" | "e" | "w" | "ne" | "nw" | "se" | "sw";

/**
 * Redimensiona o nó pela alça. Alças oeste e norte mudam x e y mantendo a
 * borda oposta; o tamanho nunca fica abaixo de 50 x 30.
 */
export function redimensionarNo(c: Canvas, id: string, alca: Alca, dx: number, dy: number): Canvas {
  const no = c.nos.find((n) => n.id === id);
  if (!no) return c;
  let x1 = Math.round(no.x);
  let y1 = Math.round(no.y);
  let x2 = Math.round(no.x + no.largura);
  let y2 = Math.round(no.y + no.altura);
  if (alca.includes("e")) x2 = Math.round(x2 + dx);
  if (alca.includes("w")) x1 = Math.round(x1 + dx);
  if (alca.includes("s")) y2 = Math.round(y2 + dy);
  if (alca.includes("n")) y1 = Math.round(y1 + dy);
  if (x2 - x1 < LARGURA_MINIMA) {
    if (alca.includes("w")) x1 = x2 - LARGURA_MINIMA;
    else x2 = x1 + LARGURA_MINIMA;
  }
  if (y2 - y1 < ALTURA_MINIMA) {
    if (alca.includes("n")) y1 = y2 - ALTURA_MINIMA;
    else y2 = y1 + ALTURA_MINIMA;
  }
  const novo = { x: x1, y: y1, largura: x2 - x1, altura: y2 - y1 };
  if (
    novo.x === no.x &&
    novo.y === no.y &&
    novo.largura === no.largura &&
    novo.altura === no.altura
  ) {
    return c;
  }
  return { ...c, nos: c.nos.map((n) => (n.id === id ? { ...n, ...novo } : n)) };
}

/** Nó novo com todos os campos opcionais vazios, centralizado no ponto. */
function noNovo(
  id: string,
  tipo: string,
  x: number,
  y: number,
  largura: number,
  altura: number,
): NoCanvas {
  return {
    id,
    tipo,
    x: Math.round(x - largura / 2),
    y: Math.round(y - altura / 2),
    largura,
    altura,
    cor: null,
    texto: null,
    arquivo: null,
    subcaminho: null,
    url: null,
    rotulo: null,
    recolhido: false,
    alinhamento: null,
    forma: null,
  };
}

/**
 * Ponto livre perto de (x, y) para inserir um nó de `largura` x `altura` sem
 * cair exatamente sobre outro nó que já esteja ali.
 */
export function posicaoLivre(
  c: Canvas,
  x: number,
  y: number,
  largura: number,
  altura: number,
): { x: number; y: number } {
  const passo = 36;
  for (let tentativa = 0; tentativa < 16; tentativa++) {
    const cx = Math.round(x + tentativa * passo);
    const cy = Math.round(y + tentativa * passo);
    const left = Math.round(cx - largura / 2);
    const top = Math.round(cy - altura / 2);
    const sobreposto = c.nos.some(
      (n) =>
        n.tipo !== "group" &&
        left < n.x + n.largura &&
        left + largura > n.x &&
        top < n.y + n.altura &&
        top + altura > n.y,
    );
    if (!sobreposto) return { x: cx, y: cy };
  }
  return { x: Math.round(x), y: Math.round(y) };
}

/** Cartão de texto vazio de 250 x 60 com o centro no ponto (x, y). */
export function criarNoTexto(c: Canvas, x: number, y: number, id: string): Canvas {
  const no: NoCanvas = { ...noNovo(id, "text", x, y, 250, 60), texto: "" };
  return { ...c, nos: [...c.nos, no] };
}

/** Nó de arquivo de 400 x 400 com o centro no ponto (x, y). */
export function criarNoArquivo(c: Canvas, x: number, y: number, caminho: string, id: string): Canvas {
  const no: NoCanvas = { ...noNovo(id, "file", x, y, 400, 400), arquivo: caminho };
  return { ...c, nos: [...c.nos, no] };
}

/**
 * Grupo "Grupo" em volta dos nós, com folga de 20. Entra no início da lista
 * para ficar atrás dos outros. Sem nós válidos, devolve null.
 */
export function criarGrupo(c: Canvas, ids: string[], id: string): Canvas | null {
  const escolhidos = new Set(ids);
  const limites = limitesDe(c.nos.filter((n) => escolhidos.has(n.id)));
  if (limites === null) return null;
  const x1 = Math.round(limites.x - FOLGA_GRUPO);
  const y1 = Math.round(limites.y - FOLGA_GRUPO);
  const x2 = Math.round(limites.x + limites.largura + FOLGA_GRUPO);
  const y2 = Math.round(limites.y + limites.altura + FOLGA_GRUPO);
  const grupo: NoCanvas = {
    ...noNovo(id, "group", 0, 0, x2 - x1, y2 - y1),
    x: x1,
    y: y1,
    rotulo: "Grupo",
  };
  return { ...c, nos: [grupo, ...c.nos] };
}

/** Liga dois nós diferentes e existentes; pontas none (início) e arrow (fim). */
export function ligar(
  c: Canvas,
  de: string,
  ladoDe: Lado,
  para: string,
  ladoPara: Lado,
  id: string,
): Canvas {
  if (de === para) return c;
  if (!c.nos.some((n) => n.id === de) || !c.nos.some((n) => n.id === para)) return c;
  const ligacao: LigacaoCanvas = {
    id,
    de,
    ladoDe,
    para,
    ladoPara,
    flutuanteDe: false,
    flutuantePara: false,
    pontaDe: "none",
    pontaPara: "arrow",
    cor: null,
    rotulo: null,
  };
  return { ...c, ligacoes: [...c.ligacoes, ligacao] };
}

/** Cor ("1" a "6", hexadecimal ou null) para os nós e ligações dos ids. */
export function definirCor(c: Canvas, ids: string[], cor: string | null): Canvas {
  const alvo = new Set(ids);
  let mudou = false;
  const nos = c.nos.map((n) => {
    if (!alvo.has(n.id) || n.cor === cor) return n;
    mudou = true;
    return { ...n, cor };
  });
  const ligacoes = c.ligacoes.map((l) => {
    if (!alvo.has(l.id) || l.cor === cor) return l;
    mudou = true;
    return { ...l, cor };
  });
  return mudou ? { ...c, nos, ligacoes } : c;
}

/**
 * Exclui os nós e as ligações dos ids, e também as ligações que tocam um nó
 * excluído. Se o nó inicial sair, ele vira null.
 */
export function excluir(c: Canvas, ids: string[]): Canvas {
  const alvo = new Set(ids);
  const nos = c.nos.filter((n) => !alvo.has(n.id));
  const removidos = new Set(c.nos.filter((n) => alvo.has(n.id)).map((n) => n.id));
  const ligacoes = c.ligacoes.filter(
    (l) => !alvo.has(l.id) && !removidos.has(l.de) && !removidos.has(l.para),
  );
  if (nos.length === c.nos.length && ligacoes.length === c.ligacoes.length) return c;
  const noInicial = c.noInicial !== null && removidos.has(c.noInicial) ? null : c.noInicial;
  return { nos, ligacoes, noInicial };
}

/** Troca o texto do nó. */
export function editarTexto(c: Canvas, id: string, texto: string): Canvas {
  const no = c.nos.find((n) => n.id === id);
  if (!no || no.texto === texto) return c;
  return { ...c, nos: c.nos.map((n) => (n.id === id ? { ...n, texto } : n)) };
}

/** Troca o rótulo de um nó de grupo ou de uma ligação; texto vazio vira null. */
export function editarRotulo(c: Canvas, id: string, rotulo: string | null): Canvas {
  const valor = rotulo === "" ? null : rotulo;
  const no = c.nos.find((n) => n.id === id);
  if (no) {
    if (no.tipo !== "group" || no.rotulo === valor) return c;
    return { ...c, nos: c.nos.map((n) => (n.id === id ? { ...n, rotulo: valor } : n)) };
  }
  const ligacao = c.ligacoes.find((l) => l.id === id);
  if (!ligacao || ligacao.rotulo === valor) return c;
  return { ...c, ligacoes: c.ligacoes.map((l) => (l.id === id ? { ...l, rotulo: valor } : l)) };
}

/** Ids dos nós inteiramente dentro do retângulo (aceita largura e altura negativas). */
export function idsNoRetangulo(c: Canvas, r: Retangulo): string[] {
  const normal: Retangulo = {
    x: Math.min(r.x, r.x + r.largura),
    y: Math.min(r.y, r.y + r.altura),
    largura: Math.abs(r.largura),
    altura: Math.abs(r.altura),
  };
  return c.nos.filter((n) => dentroDe(n, normal)).map((n) => n.id);
}
