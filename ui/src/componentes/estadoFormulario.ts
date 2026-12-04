/** Lógica pura dos formulários de configuração: estado sujo, erros por campo e mensagens. */

/** Erros por campo: só os campos com problema aparecem. */
export type ErrosCampos<K extends string = string> = Partial<Record<K, string>>;

/** Comparação profunda de valores simples (texto, número, lista, objeto), sem depender da ordem das chaves. */
export function valoresIguais(a: unknown, b: unknown): boolean {
  if (Object.is(a, b)) return true;
  if (typeof a !== typeof b || a === null || b === null) return false;
  if (Array.isArray(a) || Array.isArray(b)) {
    if (!Array.isArray(a) || !Array.isArray(b) || a.length !== b.length) return false;
    return a.every((item, indice) => valoresIguais(item, b[indice]));
  }
  if (typeof a === "object") {
    const chavesA = Object.keys(a as Record<string, unknown>);
    const chavesB = Object.keys(b as Record<string, unknown>);
    if (chavesA.length !== chavesB.length) return false;
    return chavesA.every(
      (chave) =>
        Object.prototype.hasOwnProperty.call(b, chave) &&
        valoresIguais((a as Record<string, unknown>)[chave], (b as Record<string, unknown>)[chave]),
    );
  }
  return false;
}

/** Quantos campos têm erro. */
export function contarErros(erros: ErrosCampos): number {
  return Object.values(erros).filter((m) => typeof m === "string" && m !== "").length;
}

/** Primeiro campo com erro, na ordem em que aparecem na tela; null se não há erro. */
export function primeiroCampoComErro(erros: ErrosCampos, ordem: readonly string[]): string | null {
  for (const campo of ordem) {
    if (erros[campo]) return campo;
  }
  // Campo fora da ordem declarada: ainda assim devolve algum, para o foco não se perder.
  for (const [campo, mensagem] of Object.entries(erros)) {
    if (mensagem) return campo;
  }
  return null;
}

/** Frase-resumo para a barra de salvar quando a validação falha. */
export function resumoDeErros(erros: ErrosCampos): string | null {
  const total = contarErros(erros);
  if (total === 0) return null;
  return total === 1
    ? "Corrija o campo destacado antes de salvar."
    : `Corrija os ${total} campos destacados antes de salvar.`;
}

/** Cópia dos erros sem o campo indicado. */
export function semErroDoCampo<E extends ErrosCampos>(erros: E, campo: string): E {
  if (!(campo in erros)) return erros;
  const copia: ErrosCampos = { ...erros };
  delete copia[campo];
  return copia as E;
}

/** Mensagem padronizada de sucesso ao salvar, com a hora e, se houver, o que mais o usuário precisa saber. */
export function mensagemSalvo(agora: Date, complemento?: string): string {
  const hora = String(agora.getHours()).padStart(2, "0");
  const minuto = String(agora.getMinutes()).padStart(2, "0");
  const base = `Alterações salvas às ${hora}:${minuto}.`;
  return complemento ? `${base} ${complemento}` : base;
}

/** Complemento padrão das opções que só valem depois que o app é travado e destravado de novo. */
export const COMPLEMENTO_PROXIMO_DESTRAVAR =
  "Valem na próxima vez que você destravar o app (trave e destrave de novo para aplicar já).";

/** Ids dos textos de apoio de um campo (ajuda e erro), para o `aria-describedby`. */
export function idsDeApoio(id: string, ajuda: boolean, erro: boolean): string | undefined {
  const ids = [ajuda ? `${id}-ajuda` : null, erro ? `${id}-erro` : null].filter((x): x is string => x !== null);
  return ids.length > 0 ? ids.join(" ") : undefined;
}

/** O item (ignorando maiúsculas e espaços nas pontas) já está na lista? */
export function itemJaExiste(itens: readonly string[], valor: string): boolean {
  const chave = valor.trim().toLowerCase();
  return itens.some((item) => item.trim().toLowerCase() === chave);
}

/** Mensagem padronizada para "Atualizar" (reler o estado), com a hora. */
export function mensagemAtualizado(agora: Date): string {
  const hora = String(agora.getHours()).padStart(2, "0");
  const minuto = String(agora.getMinutes()).padStart(2, "0");
  return `Estado atualizado às ${hora}:${minuto}.`;
}
