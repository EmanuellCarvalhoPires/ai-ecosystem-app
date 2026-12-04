import { useSyncExternalStore } from "react";

/** Telas que mostram uma seção por vez, escolhida no painel esquerdo. */
export type TelaComSecoes = "configuracoes" | "segredos";

/** Chave do localStorage com a seção ativa de cada tela. */
export const CHAVE_SECOES = "aie2.secoes";

/** Lê o texto salvo: objeto JSON cujos valores são texto; qualquer outra coisa vira {}. */
export function lerSecoes(texto: string | null): Record<string, string> {
  if (texto === null) return {};
  let valor: unknown;
  try {
    valor = JSON.parse(texto);
  } catch {
    return {};
  }
  if (typeof valor !== "object" || valor === null || Array.isArray(valor)) return {};
  const resultado: Record<string, string> = {};
  for (const [chave, item] of Object.entries(valor)) {
    if (typeof item === "string") resultado[chave] = item;
  }
  return resultado;
}

/** A seção salva se ela existe na lista; senão, a primeira. */
export function secaoValida(ids: readonly string[], salvo: string | undefined): string {
  if (salvo !== undefined && ids.includes(salvo)) return salvo;
  return ids[0] ?? "";
}

const inscritos = new Set<() => void>();

// Cópia em memória das escolhas: vale quando o localStorage falha ao ler ou gravar.
let memoria: Record<string, string> = {};
let gravacaoFalhou = false;

function lerDoArmazenamento(): Record<string, string> {
  if (gravacaoFalhou) return memoria;
  try {
    return lerSecoes(localStorage.getItem(CHAVE_SECOES));
  } catch {
    return memoria;
  }
}

/** Seção ativa da tela (a primeira de `ids` se nada válido estiver salvo). */
export function secaoAtiva(tela: TelaComSecoes, ids: readonly string[]): string {
  return secaoValida(ids, lerDoArmazenamento()[tela]);
}

/** Grava a seção ativa da tela e avisa os inscritos. */
export function definirSecao(tela: TelaComSecoes, id: string): void {
  const atual = { ...lerDoArmazenamento(), [tela]: id };
  memoria = atual;
  try {
    localStorage.setItem(CHAVE_SECOES, JSON.stringify(atual));
  } catch {
    // Sem armazenamento: a cópia em memória vale até recarregar e os inscritos são avisados.
    gravacaoFalhou = true;
  }
  for (const cb of [...inscritos]) cb();
}

/** Inscreve um aviso de mudança de seção; devolve a função que cancela. */
export function inscrever(cb: () => void): () => void {
  inscritos.add(cb);
  return () => {
    inscritos.delete(cb);
  };
}

/** Seção ativa da tela, atualizada quando `definirSecao` é chamada. */
export function useSecaoAtiva(tela: TelaComSecoes, ids: readonly string[]): string {
  return useSyncExternalStore(inscrever, () => secaoAtiva(tela, ids));
}
