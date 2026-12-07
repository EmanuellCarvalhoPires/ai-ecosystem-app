import { confirmarSaidaDaTela } from "../componentes/alteracoesPendentes";
import { criarArmazem, useArmazem } from "../estado/armazem";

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

// Cópia em memória das escolhas: vale quando o localStorage falha ao ler ou gravar.
let gravacaoFalhou = false;

function lerDoArmazenamento(): Record<string, string> {
  if (gravacaoFalhou) return {};
  try {
    return lerSecoes(localStorage.getItem(CHAVE_SECOES));
  } catch {
    return {};
  }
}

const armazem = criarArmazem<Record<string, string>>(lerDoArmazenamento());

/** Seção ativa da tela (a primeira de `ids` se nada válido estiver salvo). */
export function secaoAtiva(tela: TelaComSecoes, ids: readonly string[]): string {
  return secaoValida(ids, armazem.ler()[tela]);
}

/** Grava a seção ativa da tela e avisa os inscritos. */
export function definirSecao(tela: TelaComSecoes, id: string): void {
  const proximo = { ...armazem.ler(), [tela]: id };
  try {
    localStorage.setItem(CHAVE_SECOES, JSON.stringify(proximo));
  } catch {
    // Sem armazenamento: a cópia em memória vale até recarregar e os inscritos são avisados.
    gravacaoFalhou = true;
  }
  armazem.definir(() => proximo);
}

/** Inscreve um aviso de mudança de seção; devolve a função que cancela. */
export function inscrever(cb: () => void): () => void {
  return armazem.assinar(cb);
}

/** Seção ativa da tela, atualizada quando `definirSecao` é chamada. */
export function useSecaoAtiva(tela: TelaComSecoes, ids: readonly string[]): string {
  return useArmazem(armazem, (secoes) => secaoValida(ids, secoes[tela]));
}

/**
 * Troca a seção de Configurações. Com alterações não salvas na seção atual, pede confirmação antes
 * (o diálogo do app, não `window.confirm`). Devolve `false` se o usuário preferiu continuar editando.
 */
export async function irParaSecaoConfiguracao(id: string, secaoAtual: string): Promise<boolean> {
  if (id === secaoAtual) return true;
  if (!(await confirmarSaidaDaTela("configuracoes"))) return false;
  definirSecao("configuracoes", id);
  return true;
}
