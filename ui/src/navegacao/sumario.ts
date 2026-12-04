// Funções puras da navegação dentro de uma nota: sumário pelos títulos da
// árvore sintática, linha de um título ou de um bloco e separação do alvo de
// um wikilink em nota e destino.
import type { Text } from "@codemirror/state";
import type { Tree } from "@lezer/common";
import type { DestinoNota } from "../editor/registroEditores";

/** Título da nota no sumário; `linha` conta a partir de 1. */
export interface ItemSumario {
  nivel: number;
  texto: string;
  linha: number;
}

/** Nome do nó de título ATX ("ATXHeading1" a "ATXHeading6"). */
const TITULO_ATX = /^ATXHeading([1-6])$/;
/** Nome do nó de título Setext ("SetextHeading1" ou "SetextHeading2"). */
const TITULO_SETEXT = /^SetextHeading([12])$/;

/** Texto de um título ATX: sem os "#" iniciais nem o fecho de "#" precedido de espaço. */
function textoAtx(trecho: string): string {
  return trecho
    .trimStart()
    .replace(/^#+/, "")
    .replace(/[ \t]+#+[ \t]*$/, "")
    .trim();
}

/** Títulos da nota, na ordem do texto, lidos da árvore sintática. */
export function itensDoSumario(doc: Text, arvore: Tree): ItemSumario[] {
  const itens: ItemSumario[] = [];
  arvore.iterate({
    enter(no) {
      const atx = TITULO_ATX.exec(no.name);
      const setext = atx ? null : TITULO_SETEXT.exec(no.name);
      if (!atx && !setext) return undefined;
      const linha = doc.lineAt(no.from);
      // O título ATX ocupa uma linha; o Setext tem o texto na primeira linha do nó.
      const trecho = doc.sliceString(no.from, Math.min(linha.to, no.to));
      const texto = atx ? textoAtx(trecho) : trecho.trim();
      if (texto !== "") {
        itens.push({ nivel: Number((atx ?? setext)?.[1]), texto, linha: linha.number });
      }
      // Não há títulos dentro de títulos.
      return false;
    },
  });
  return itens;
}

/** Linha do título: primeiro o igual exato, depois sem diferenciar maiúsculas. */
export function linhaDoTitulo(itens: ItemSumario[], titulo: string): number | null {
  const procurado = titulo.trim();
  const exato = itens.find((item) => item.texto.trim() === procurado);
  if (exato) return exato.linha;
  const minusculo = procurado.toLowerCase();
  const parecido = itens.find((item) => item.texto.trim().toLowerCase() === minusculo);
  return parecido ? parecido.linha : null;
}

/**
 * Linha do bloco "^id": a linha que termina com " ^id" (espaços finais valem)
 * ou, se o marcador está sozinho numa linha, a linha não vazia anterior.
 */
export function linhaDoBloco(doc: Text, id: string): number | null {
  const marcador = `^${id}`;
  for (let numero = 1; numero <= doc.lines; numero++) {
    const texto = doc.line(numero).text;
    if (texto.trim() === marcador) {
      for (let anterior = numero - 1; anterior >= 1; anterior--) {
        if (doc.line(anterior).text.trim() !== "") return anterior;
      }
      // Sem linha anterior com texto: o próprio marcador é o destino.
      return numero;
    }
    if (texto.trimEnd().endsWith(` ${marcador}`)) return numero;
  }
  return null;
}

/**
 * Linha (a partir de 1) do destino no documento: a linha pedida limitada ao
 * documento, a do título (a árvore só é pedida nesse caso) ou a do bloco.
 */
export function linhaDoDestino(
  doc: Text,
  arvore: () => Tree,
  destino: DestinoNota,
): number | null {
  if (destino.linha !== undefined) {
    if (!Number.isFinite(destino.linha)) return null;
    return Math.min(Math.max(1, Math.floor(destino.linha)), doc.lines);
  }
  if (destino.titulo !== undefined) return linhaDoTitulo(itensDoSumario(doc, arvore()), destino.titulo);
  if (destino.bloco !== undefined) return linhaDoBloco(doc, destino.bloco);
  return null;
}

/**
 * Separa o alvo de um wikilink em nota (antes do primeiro "#") e destino (o que
 * vem depois do último "#": "^id" é bloco, o resto é título). Sem "#" ou com o
 * destino vazio, o destino é null.
 */
export function separarAlvo(alvo: string): { nota: string; destino: DestinoNota | null } {
  const primeiro = alvo.indexOf("#");
  if (primeiro === -1) return { nota: alvo.trim(), destino: null };
  const nota = alvo.slice(0, primeiro).trim();
  const resto = alvo.slice(alvo.lastIndexOf("#") + 1);
  if (resto.startsWith("^")) {
    const bloco = resto.slice(1).trim();
    return { nota, destino: bloco === "" ? null : { bloco } };
  }
  const titulo = resto.trim();
  return { nota, destino: titulo === "" ? null : { titulo } };
}
