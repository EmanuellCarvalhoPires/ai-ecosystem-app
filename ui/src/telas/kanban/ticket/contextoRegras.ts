/**
 * Legenda do campo "Contexto e Regras" (AIE-56). O texto é o mesmo gravado na nota do ticket e devolvido
 * pelas tools de Kanban (`LEGENDA_CONTEXTO_REGRAS` em `crates/kanban/src/ticket.rs`).
 */
export const LEGENDA_CONTEXTO_REGRAS =
  "Decisões, restrições e regras desta demanda. A IA deve segui-las ao executar o ticket e pode acrescentar aqui as decisões que o usuário tomar no chat. Ao concluir o ticket, este texto é registrado na nota Contexto e Regras do projeto.";

/** Texto como é gravado: sem espaços nas pontas. */
export function normalizarContexto(texto: string | undefined | null): string {
  return (texto ?? "").trim();
}

/** Indica se o rascunho difere do texto salvo, ignorando espaços nas pontas. */
export function contextoAlterado(salvo: string | undefined, rascunho: string | null): boolean {
  if (rascunho === null) return false;
  return normalizarContexto(rascunho) !== normalizarContexto(salvo);
}
