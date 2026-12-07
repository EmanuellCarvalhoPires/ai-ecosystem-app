import { criarArmazem, useArmazem } from "../estado/armazem";
import { confirmar } from "./DialogoConfirmacao";

/**
 * Registro das alterações não salvas de cada tela com formulários (hoje só Configurações).
 * Os formulários marcam aqui quando ficam sujos; o menu de seções consulta antes de trocar.
 */
const armazem = criarArmazem<ReadonlySet<string>>(new Set());

/** Marca ou desmarca as alterações pendentes da tela. */
export function marcarAlteracoes(tela: string, sujo: boolean): void {
  armazem.definir((atual) => {
    if (atual.has(tela) === sujo) return atual;
    const proximo = new Set(atual);
    if (sujo) proximo.add(tela);
    else proximo.delete(tela);
    return proximo;
  });
}

/** Há alterações não salvas na tela? */
export function haAlteracoesPendentes(tela: string): boolean {
  return armazem.ler().has(tela);
}

/** Inscreve um aviso de mudança; devolve a função que cancela. */
export function inscreverAlteracoes(cb: () => void): () => void {
  return armazem.assinar(cb);
}

/** Estado das alterações pendentes da tela, atualizado quando algum formulário muda. */
export function useAlteracoesPendentes(tela: string): boolean {
  return useArmazem(armazem, (atual) => atual.has(tela));
}

/** Texto do aviso ao sair de uma seção com alterações não salvas. */
export const AVISO_DESCARTAR = {
  titulo: "Descartar alterações?",
  mensagem: "Esta seção tem alterações que ainda não foram salvas. Se você sair agora, elas serão perdidas.",
  rotuloConfirmar: "Descartar e sair",
  rotuloCancelar: "Continuar editando",
} as const;

/**
 * Decide se pode sair da tela: sem alterações pendentes, sim; com elas, pergunta por `confirmador`.
 * O confirmador é injetado para a lógica funcionar sem DOM (nos testes) e sem importar o diálogo aqui.
 */
export async function podeSairDaTela(
  tela: string,
  confirmador: (opcoes: { titulo: string; mensagem: string; rotuloConfirmar: string; rotuloCancelar: string; perigosa: boolean }) => Promise<boolean>,
): Promise<boolean> {
  if (!haAlteracoesPendentes(tela)) return true;
  return confirmador({ ...AVISO_DESCARTAR, perigosa: true });
}

/** Pergunta ao usuário (com o diálogo do app) se pode sair da seção com alterações não salvas. */
export function confirmarSaidaDaTela(tela: string): Promise<boolean> {
  return podeSairDaTela(tela, confirmar);
}
