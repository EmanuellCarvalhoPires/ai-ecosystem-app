// Conversa da busca com IA guardada só em memória (AIE-61): sobrevive a fechar e abrir o chat
// (por exemplo, ao abrir uma nota citada), some ao fechar o app. Uma resposta que chega com o
// chat fechado também entra aqui.
import type { Escopo, Motor } from "./apiBusca";
import type { Turno } from "./MensagensBusca";
import { novoIdConversa } from "./estadoBusca";

export interface ConversaBusca {
  id: string;
  turnos: Turno[];
  /** Escolhas da pessoa nesta conversa; nulo usa o padrão das Configurações. */
  motor: Motor | null;
  escopo: Escopo | null;
  rascunho: string;
}

let atual: ConversaBusca = { id: novoIdConversa(), turnos: [], motor: null, escopo: null, rascunho: "" };
const ouvintes = new Set<() => void>();

export function lerConversa(): ConversaBusca {
  return atual;
}

export function assinarConversa(ouvinte: () => void): () => void {
  ouvintes.add(ouvinte);
  return () => ouvintes.delete(ouvinte);
}

export function mudarConversa(mudar: (c: ConversaBusca) => ConversaBusca): void {
  atual = mudar(atual);
  for (const o of ouvintes) o();
}

/** Atualiza um turno pelo id (sem efeito se a conversa já foi trocada). */
export function mudarTurno(id: string, mudar: (t: Turno) => Turno): void {
  mudarConversa((c) => ({ ...c, turnos: c.turnos.map((t) => (t.id === id ? mudar(t) : t)) }));
}

/** Começa uma conversa nova, mantendo o motor e o escopo escolhidos. */
export function novaConversa(): void {
  mudarConversa((c) => ({ ...c, id: novoIdConversa(), turnos: [], rascunho: "" }));
}
