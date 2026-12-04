// Lógica pura das tags: monta a árvore pelo "/" e filtra por texto.
import type { TagContagem } from "./apiNavegacao";

/** Nó da árvore de tags. */
export interface NoTag {
  /** Último trecho da tag (sem "#" nem o caminho dos pais). */
  nome: string;
  /** Tag completa, com "/" entre os níveis. */
  tag: string;
  total: number;
  filhos: NoTag[];
}

/** Ordem alfabética em português, sem diferenciar maiúsculas. */
function comparar(a: NoTag, b: NoTag): number {
  return a.nome.localeCompare(b.nome, "pt-BR", { sensitivity: "accent" });
}

/**
 * Aninha as tags pelo "/". Um pai que não veio na lista é criado com o total
 * do maior filho. Cada nível sai em ordem alfabética.
 */
export function aninharTags(lista: TagContagem[]): NoTag[] {
  const raiz: NoTag[] = [];
  const porTag = new Map<string, NoTag>();
  const listadas = new Set<string>();

  for (const item of lista) {
    const partes = item.tag.split("/").filter((p) => p.length > 0);
    if (partes.length === 0) continue;
    let nivel = raiz;
    let caminho = "";
    for (const parte of partes) {
      caminho = caminho === "" ? parte : `${caminho}/${parte}`;
      let no = porTag.get(caminho);
      if (no === undefined) {
        no = { nome: parte, tag: caminho, total: 0, filhos: [] };
        porTag.set(caminho, no);
        nivel.push(no);
      }
      nivel = no.filhos;
    }
    const folha = porTag.get(partes.join("/"));
    if (folha !== undefined) {
      folha.total = item.total;
      listadas.add(folha.tag);
    }
  }

  function acertar(nos: NoTag[]): void {
    nos.sort(comparar);
    for (const no of nos) {
      acertar(no.filhos);
      if (!listadas.has(no.tag)) {
        no.total = no.filhos.reduce((maior, filho) => Math.max(maior, filho.total), 0);
      }
    }
  }
  acertar(raiz);
  return raiz;
}

/**
 * Mantém os nós cuja tag completa contém o filtro (sem diferenciar maiúsculas)
 * e os ancestrais deles. Filtro vazio devolve a árvore inteira.
 */
export function filtrarTags(raiz: NoTag[], filtro: string): NoTag[] {
  const busca = filtro.trim().toLowerCase();
  if (busca === "") return raiz;

  function filtrar(nos: NoTag[]): NoTag[] {
    const mantidos: NoTag[] = [];
    for (const no of nos) {
      const filhos = filtrar(no.filhos);
      if (no.tag.toLowerCase().includes(busca) || filhos.length > 0) {
        mantidos.push({ ...no, filhos });
      }
    }
    return mantidos;
  }
  return filtrar(raiz);
}
