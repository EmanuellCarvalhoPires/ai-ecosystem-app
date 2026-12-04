// Lógica pura da tela Kanban: índice de soltura, linhas da visão Lista, filtro, progresso, datas e card.
import type { Card, Coluna, ItemChecklist, Quadro } from "./apiKanban";

/** Linha da visão Lista: um card de uma coluna. */
export interface LinhaLista {
  idCard: string;
  coluna: string;
  chave: string | null;
  titulo: string;
  etiquetas: string[];
  prazo: string | null;
  concluido: boolean;
  notePath: string | null;
}

/** Se um card está marcado como concluído (pelo ticket, pela linha Markdown `- [x]` ou pela coluna concluída). */
export function cardConcluido(card: Card, colunaConcluida?: boolean): boolean {
  if (card.ticketData?.dates?.completed !== undefined) {
    return Boolean(card.ticketData.dates.completed);
  }
  if (/^[-*]\s+\[[xX]\]\s+/.test(card.rawText.trim())) {
    return true;
  }
  return Boolean(colunaConcluida);
}

/** Formata uma data `AAAA-MM-DD` (ou ISO) em `DD/MM/AAAA`. Devolve o próprio texto se não casar. */
export function formatarPrazoCurto(prazo: string | null | undefined): string {
  if (!prazo) return "";
  const m = /^(\d{4})-(\d{2})-(\d{2})/.exec(prazo.trim());
  if (!m) return prazo;
  return `${m[3]}/${m[2]}/${m[1]}`;
}

/** Valida um prazo `AAAA-MM-DD` (ou vazio). Devolve mensagem de erro ou `null` quando válido. */
export function validarPrazo(valor: string): string | null {
  const limpo = valor.trim();
  if (limpo === "") return null;
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(limpo);
  if (!m) return "Informe uma data válida (AAAA-MM-DD).";
  const ano = Number(m[1]);
  const mes = Number(m[2]);
  const dia = Number(m[3]);
  if (ano < 1970 || ano > 2100) {
    return "O ano do prazo precisa ficar entre 1970 e 2100.";
  }
  if (mes < 1 || mes > 12 || dia < 1 || dia > 31) {
    return "Informe uma data válida.";
  }
  return null;
}

/** Wikilink Obsidian para copiar um card/ticket (`[[nota|título]]` ou título simples). */
export function wikilinkDoCard(card: Card): string {
  const titulo = (card.ticketData?.title ?? card.title).trim();
  const nota = (card.notePath ?? card.ticketData?.fileTitle ?? "").replace(/\.md$/i, "").trim();
  if (!card.isTicket || !nota) return titulo;
  const limpo = titulo.replace(/\[/g, "(").replace(/\]/g, ")").replace(/\|/g, "/");
  if (!limpo || limpo === nota) return `[[${nota}]]`;
  return `[[${nota}|${limpo}]]`;
}

/** Link `obsidian://open` para uma coluna de um quadro Kanban. */
export function linkDeColuna(caminhoQuadro: string, nomeColuna: string): string {
  const semExt = caminhoQuadro.replace(/\.md$/i, "");
  return `[[${semExt}#${nomeColuna}|${nomeColuna}]]`;
}

/** Contagem exibida no cabeçalho da coluna: total sem filtro, ou `visiveis de total` com filtro ativo. */
export function textoContagemColuna(coluna: Coluna, visiveis: ReadonlySet<string>, filtrando: boolean): string {
  const total = coluna.cards.length;
  if (!filtrando) return String(total);
  const qtd = coluna.cards.filter((c) => visiveis.has(c.id)).length;
  return `${qtd} de ${total}`;
}

/**
 * Índice que o backend recebe ao mover um card. `indiceSoltura` é a posição na
 * lista da coluna de destino ANTES de tirar o card; na mesma coluna, soltar
 * abaixo da posição original desconta o próprio card.
 */
export function indiceDestinoAposRemocao(
  colunaOrigem: string,
  indiceOrigem: number,
  colunaDestino: string,
  indiceSoltura: number,
): number {
  if (colunaOrigem === colunaDestino && indiceSoltura > indiceOrigem) return indiceSoltura - 1;
  return indiceSoltura;
}

/** Uma linha por card das colunas, na ordem do quadro; usa os dados do ticket quando há. */
export function linhasDaLista(quadro: Quadro): LinhaLista[] {
  const linhas: LinhaLista[] = [];
  for (const coluna of quadro.columns) {
    for (const card of coluna.cards) {
      const ticket = card.ticketData;
      linhas.push({
        idCard: card.id,
        coluna: coluna.name,
        chave: ticket?.key ?? card.key ?? null,
        titulo: ticket?.title ?? card.title,
        etiquetas: ticket?.labels ?? [],
        prazo: ticket?.dates?.due ?? null,
        concluido: cardConcluido(card, coluna.done),
        notePath: card.notePath ?? null,
      });
    }
  }
  return linhas;
}

/** Texto em minúsculas e sem acentos, para comparar. */
function dobrar(texto: string): string {
  return texto.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
}

/** Filtra as linhas pela chave, título ou etiquetas (sem diferenciar maiúsculas nem acentos). */
export function filtrarLinhas(linhas: LinhaLista[], busca: string): LinhaLista[] {
  const alvo = dobrar(busca.trim());
  if (alvo === "") return linhas;
  return linhas.filter((linha) =>
    [linha.chave ?? "", linha.titulo, ...linha.etiquetas].some((campo) => dobrar(campo).includes(alvo)),
  );
}

/** Quantos itens do checklist estão feitos e o total. */
export function progressoChecklist(itens: ItemChecklist[]): { feitos: number; total: number } {
  return { feitos: itens.filter((item) => item.completed).length, total: itens.length };
}

/**
 * AIE-208: aplica na tela, na hora, o movimento de um card (mesma regra do backend: tira o card da
 * origem e o põe em `indiceFinal`, limitado ao tamanho da coluna). Devolve `null` se a origem ou o
 * destino não existem; o chamador então espera a resposta do backend.
 */
export function moverCardNoQuadro(
  quadro: Quadro,
  idCard: string,
  colunaDestino: string,
  indiceFinal: number,
): Quadro | null {
  const destino = colunaDestino.toLowerCase();
  const idxDestino = quadro.columns.findIndex((c) => c.name.toLowerCase() === destino);
  const idxOrigem = quadro.columns.findIndex((c) => c.cards.some((card) => card.id === idCard));
  if (idxDestino < 0 || idxOrigem < 0) return null;

  const card = quadro.columns[idxOrigem].cards.find((c) => c.id === idCard);
  if (!card) return null;
  const novoCard: Card =
    idxOrigem !== idxDestino && card.ticketData
      ? { ...card, ticketData: { ...card.ticketData, status: quadro.columns[idxDestino].name } }
      : card;

  const colunas = quadro.columns.map((coluna, idx) => {
    if (idx !== idxOrigem && idx !== idxDestino) return coluna;
    let cards = idx === idxOrigem ? coluna.cards.filter((c) => c.id !== idCard) : coluna.cards;
    if (idx === idxDestino) {
      const posicao = Math.min(Math.max(indiceFinal, 0), cards.length);
      cards = [...cards.slice(0, posicao), novoCard, ...cards.slice(posicao)];
    }
    return { ...coluna, cards };
  });
  return { ...quadro, columns: colunas };
}

function iguaisEmProfundidade(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (typeof a !== "object" || typeof b !== "object" || a === null || b === null) return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  if (Array.isArray(a) && Array.isArray(b)) {
    if (a.length !== b.length) return false;
    return a.every((item, i) => iguaisEmProfundidade(item, b[i]));
  }
  const chavesA = Object.keys(a);
  if (chavesA.length !== Object.keys(b).length) return false;
  const objB = b as Record<string, unknown>;
  return chavesA.every(
    (chave) =>
      Object.prototype.hasOwnProperty.call(objB, chave) &&
      iguaisEmProfundidade((a as Record<string, unknown>)[chave], objB[chave]),
  );
}

/**
 * AIE-208: reaproveita o que não mudou entre o quadro atual e o novo (colunas e cards iguais mantêm a
 * mesma referência; quadro todo igual devolve o atual). Evita refazer a tela inteira quando a releitura
 * do quadro, depois de uma ação, traz o que a tela já mostra.
 */
export function mesclarQuadro(atual: Quadro, novo: Quadro): Quadro {
  if (atual === novo) return atual;
  const cardsAntigos = new Map<string, Card>();
  for (const coluna of atual.columns) for (const card of coluna.cards) cardsAntigos.set(card.id, card);
  const colunasAntigas = new Map(atual.columns.map((c) => [c.id || c.name, c] as const));

  let tudoIgual = atual.columns.length === novo.columns.length;
  const colunas = novo.columns.map((coluna, idx) => {
    const cards = coluna.cards.map((card) => {
      const antigo = cardsAntigos.get(card.id);
      return antigo && iguaisEmProfundidade(antigo, card) ? antigo : card;
    });
    const antiga = colunasAntigas.get(coluna.id || coluna.name);
    const mesma =
      antiga !== undefined &&
      antiga.name === coluna.name &&
      antiga.done === coluna.done &&
      antiga.cards.length === cards.length &&
      antiga.cards.every((c, i) => c === cards[i]);
    if (!mesma || atual.columns[idx] !== antiga) tudoIgual = false;
    return mesma ? antiga : { ...coluna, cards };
  });

  if (tudoIgual && iguaisEmProfundidade({ ...atual, columns: [] }, { ...novo, columns: [] })) {
    return atual;
  }
  return { ...novo, columns: colunas };
}
