// AIE-62: regras puras do Markdown dos comentários do ticket.

const PROTOCOLO_PERMITIDO = /^(https?:|mailto:|wikilink:|#|\/)/i;

/**
 * Sanitização das URLs dos links do comentário: só http(s), mailto, wikilink, âncora e caminho
 * relativo. Qualquer outro protocolo (javascript:, data:, file:, vbscript:...) vira vazio.
 */
export function transformarUrlComentario(url: string): string {
  // Caracteres de controle e espaços no começo são usados para disfarçar o protocolo.
  // eslint-disable-next-line no-control-regex
  const limpa = url.replace(/[\u0000-\u001f\u007f\s]+/g, "");
  if (!limpa) return "";
  if (PROTOCOLO_PERMITIDO.test(limpa)) return url.trim();
  if (!limpa.includes(":")) return url.trim();
  return "";
}
