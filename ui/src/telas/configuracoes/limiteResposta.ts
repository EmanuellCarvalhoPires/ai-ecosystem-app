import { formatarInteiro, formatarTokens } from "../../formatos";

/** Bytes por token na estimativa (a mesma heurística do núcleo, em `uso.rs`). */
export const BYTES_POR_TOKEN = 4;

/** Resultado da validação do campo de limite de resposta. */
export type ValidacaoLimite = { ok: true; valor: number } | { ok: false; erro: string };

/**
 * Valida o texto digitado no campo de limite de resposta: só números inteiros (aceita pontos
 * de milhar) e no mínimo `minimo` caracteres. O núcleo repete a mesma validação ao gravar.
 */
export function validarLimiteResposta(texto: string, minimo: number): ValidacaoLimite {
  const limpo = texto.trim().replace(/\./g, "");
  if (limpo.length === 0) return { ok: false, erro: "Informe o limite em caracteres." };
  if (!/^\d+$/.test(limpo)) return { ok: false, erro: "Use só números inteiros, sem letras ou vírgula." };
  const valor = Number(limpo);
  if (!Number.isSafeInteger(valor)) return { ok: false, erro: "Número grande demais." };
  if (valor < minimo) {
    return { ok: false, erro: `Use pelo menos ${formatarInteiro(minimo)} caracteres.` };
  }
  return { ok: true, valor };
}

/** Frase de ajuda com o equivalente aproximado em tokens de uma página de resposta. */
export function equivalenteEmTokens(limite: number): string {
  return `Cada página tem até ${formatarInteiro(limite)} caracteres (${formatarTokens(limite / BYTES_POR_TOKEN)}).`;
}
