// Regras da chave do quadro Kanban (prefixo dos tickets, como BOAR em BOAR-12), iguais às do
// backend (`crates/kanban/src/chaves.rs`): 1 a 5 letras de A a Z.

export const TAMANHO_MAXIMO_CHAVE = 5;

/** Chave usada quando o nome não tem letras (a mesma do backend). */
export const CHAVE_PADRAO = "KB";

export type ValidacaoChave = { ok: true; chave: string } | { ok: false; mensagem: string };

/** Confere o formato da chave e devolve a versão em maiúsculas. */
export function validarFormatoChave(bruto: string): ValidacaoChave {
  const texto = bruto.trim();
  if (!texto) return { ok: false, mensagem: "Informe uma chave." };
  if (!/^[A-Za-z]+$/.test(texto)) {
    return { ok: false, mensagem: "Use apenas letras de A a Z, sem números, espaços ou símbolos." };
  }
  if (texto.length > TAMANHO_MAXIMO_CHAVE) {
    return { ok: false, mensagem: `A chave pode ter no máximo ${TAMANHO_MAXIMO_CHAVE} letras.` };
  }
  return { ok: true, chave: texto.toUpperCase() };
}

/** Só as letras A-Z do texto, sem acentos, em maiúsculas. */
function letras(texto: string): string {
  return texto
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .replace(/[^A-Za-z]/g, "")
    .toUpperCase();
}

/**
 * Sugere a chave a partir do nome do quadro: as 3 primeiras letras da primeira palavra (ou até 4
 * letras, se ela for a única); com várias palavras curtas, as iniciais. Nunca vazia.
 */
export function sugerirChave(nome: string): string {
  const palavras = nome
    .split(/[\s\-_]+/)
    .map(letras)
    .filter((p) => p !== "");
  if (palavras.length === 0) return CHAVE_PADRAO;
  if (palavras.length === 1) return palavras[0].slice(0, 4);
  if (palavras[0].length >= 3) return palavras[0].slice(0, 3);
  return palavras
    .map((p) => p[0])
    .join("")
    .slice(0, 4);
}
