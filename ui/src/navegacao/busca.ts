// Lógica pura da busca no cofre: agrupa os resultados por nota e marca, num
// trecho, as palavras da consulta (como segmentos, nunca como HTML).
import type { ResultadoBusca } from "./apiNavegacao";

/** Resultados de uma mesma nota, na ordem em que vieram. */
export interface GrupoBusca {
  caminho: string;
  nome: string;
  /** Pasta da nota ("" na raiz do cofre). */
  pasta: string;
  trechos: ResultadoBusca[];
}

/** Pedaço de um texto, com a marca de que casou com a consulta. */
export interface Segmento {
  texto: string;
  destacado: boolean;
}

/** Agrupa os resultados por nota, na ordem do primeiro aparecimento. */
export function agruparResultados(lista: ResultadoBusca[]): GrupoBusca[] {
  const grupos: GrupoBusca[] = [];
  const porCaminho = new Map<string, GrupoBusca>();
  for (const resultado of lista) {
    let grupo = porCaminho.get(resultado.caminho);
    if (grupo === undefined) {
      const corte = resultado.caminho.lastIndexOf("/");
      grupo = {
        caminho: resultado.caminho,
        nome: resultado.nome,
        pasta: corte === -1 ? "" : resultado.caminho.slice(0, corte),
        trechos: [],
      };
      porCaminho.set(resultado.caminho, grupo);
      grupos.push(grupo);
    }
    grupo.trechos.push(resultado);
  }
  return grupos;
}

/** Texto sem acentos e em minúsculas, para comparar. */
function normalizar(texto: string): string {
  return texto.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase();
}

/**
 * Divide o texto em segmentos, destacando onde aparecem as palavras da
 * consulta (separadas por espaço), sem diferenciar maiúsculas nem acentos.
 * Trechos que se tocam ou se sobrepõem viram um só.
 */
export function destacar(texto: string, consulta: string): Segmento[] {
  const palavras = consulta
    .split(/\s+/)
    .map(normalizar)
    .filter((p) => p.length > 0);
  if (palavras.length === 0 || texto.length === 0) return [{ texto, destacado: false }];

  // Texto normalizado, com o início e o fim (no original) de cada unidade dele.
  let normal = "";
  const inicios: number[] = [];
  const fins: number[] = [];
  let posicao = 0;
  for (const letra of texto) {
    const parte = normalizar(letra);
    for (let i = 0; i < parte.length; i += 1) {
      inicios.push(posicao);
      fins.push(posicao + letra.length);
    }
    normal += parte;
    posicao += letra.length;
  }

  // Faixas [inicio, fim) do texto original que casam com alguma palavra.
  const faixas: [number, number][] = [];
  for (const palavra of palavras) {
    let achado = normal.indexOf(palavra);
    while (achado !== -1) {
      faixas.push([inicios[achado] ?? 0, fins[achado + palavra.length - 1] ?? texto.length]);
      achado = normal.indexOf(palavra, achado + 1);
    }
  }
  if (faixas.length === 0) return [{ texto, destacado: false }];

  faixas.sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  const juntas: [number, number][] = [];
  for (const faixa of faixas) {
    const ultima = juntas[juntas.length - 1];
    if (ultima !== undefined && faixa[0] <= ultima[1]) ultima[1] = Math.max(ultima[1], faixa[1]);
    else juntas.push([faixa[0], faixa[1]]);
  }

  const segmentos: Segmento[] = [];
  let atual = 0;
  for (const [inicio, fim] of juntas) {
    if (inicio > atual) segmentos.push({ texto: texto.slice(atual, inicio), destacado: false });
    segmentos.push({ texto: texto.slice(inicio, fim), destacado: true });
    atual = fim;
  }
  if (atual < texto.length) segmentos.push({ texto: texto.slice(atual), destacado: false });
  return segmentos;
}
