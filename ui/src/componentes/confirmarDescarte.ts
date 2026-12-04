import { podeSairDaTela } from "./alteracoesPendentes";
import { confirmar } from "./DialogoConfirmacao";

/** Pergunta ao usuário (com o diálogo do app) se pode sair da seção com alterações não salvas. */
export function confirmarSaidaDaTela(tela: string): Promise<boolean> {
  return podeSairDaTela(tela, confirmar);
}
