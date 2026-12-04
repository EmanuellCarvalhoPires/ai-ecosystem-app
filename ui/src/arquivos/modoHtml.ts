// Modo de exibição do html (código, lado a lado ou prévia): a última escolha do usuário
// vale para todo html aberto depois. Funções puras; o localStorage fica no chamador.

/** Modos de exibição do html. */
export type ModoHtml = "codigo" | "lado" | "previa";

/** Chave do localStorage com o último modo de html escolhido. */
export const CHAVE_MODO_HTML = "ai-ecosystem.modo-html";

/** Modo usado quando nada foi escolhido ainda. */
export const MODO_HTML_PADRAO: ModoHtml = "lado";

/** Lê o modo salvo; valor ausente ou desconhecido volta ao padrão. */
export function lerModoHtml(bruto: string | null): ModoHtml {
  return bruto === "codigo" || bruto === "lado" || bruto === "previa" ? bruto : MODO_HTML_PADRAO;
}
