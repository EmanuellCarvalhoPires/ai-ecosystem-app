import { confirmarSaidaDaTela } from "../componentes/confirmarDescarte";
import { definirSecao } from "./secoesTela";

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
