// Saída do app pela bandeja: o lado Rust avisa a interface, que salva as notas
// abertas e então confirma a saída ou a cancela (src-tauri/src/lib.rs).
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

/** Nome do evento que pede para salvar as notas antes de o app sair. */
export const EVENTO_SALVAR_ANTES_DE_SAIR = "salvar-antes-de-sair";

/** Aviso mostrado quando a saída é cancelada por haver nota sem salvar. */
export const AVISO_SAIDA_CANCELADA =
  "Não saí porque há notas com alterações que não foram salvas. Resolva e tente sair de novo.";

/** O que fazer depois de tentar salvar todas as notas. */
export type DecisaoSaida = { acao: "sair" } | { acao: "avisar"; mensagem: string };

/** Sai se todas as notas ficaram salvas; senão, avisa e fica. */
export function decidirSaida(salvouTudo: boolean): DecisaoSaida {
  return salvouTudo ? { acao: "sair" } : { acao: "avisar", mensagem: AVISO_SAIDA_CANCELADA };
}

/** Escuta o pedido de saída; devolve a função que cancela a escuta. */
export function aoPedirSaida(callback: () => void): Promise<UnlistenFn> {
  return listen(EVENTO_SALVAR_ANTES_DE_SAIR, () => callback());
}

/** Confirma a saída: o app trava e fecha. */
export function sairDoApp(): Promise<void> {
  return invoke<void>("sair_do_app");
}

/** Cancela a saída pedida: desarma o prazo e traz a janela para a frente. */
export function cancelarSaida(): Promise<void> {
  return invoke<void>("cancelar_saida");
}
