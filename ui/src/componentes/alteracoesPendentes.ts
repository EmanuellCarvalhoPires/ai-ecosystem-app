import { useSyncExternalStore } from "react";

/**
 * Registro das alterações não salvas de cada tela com formulários (hoje só Configurações).
 * Os formulários marcam aqui quando ficam sujos; o menu de seções consulta antes de trocar.
 */
const pendentes = new Map<string, boolean>();
const inscritos = new Set<() => void>();
function avisar(): void {
  for (const cb of [...inscritos]) cb();
}

/** Marca ou desmarca as alterações pendentes da tela. */
export function marcarAlteracoes(tela: string, sujo: boolean): void {
  if ((pendentes.get(tela) ?? false) === sujo) return;
  if (sujo) pendentes.set(tela, true);
  else pendentes.delete(tela);
  avisar();
}

/** Há alterações não salvas na tela? */
export function haAlteracoesPendentes(tela: string): boolean {
  return pendentes.get(tela) ?? false;
}

/** Inscreve um aviso de mudança; devolve a função que cancela. */
export function inscreverAlteracoes(cb: () => void): () => void {
  inscritos.add(cb);
  return () => {
    inscritos.delete(cb);
  };
}

/** Estado das alterações pendentes da tela, atualizado quando algum formulário muda. */
export function useAlteracoesPendentes(tela: string): boolean {
  return useSyncExternalStore(inscreverAlteracoes, () => haAlteracoesPendentes(tela));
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
