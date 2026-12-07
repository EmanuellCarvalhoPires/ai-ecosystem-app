// Lógica do card de desbloqueio do cofre de segredos no chat de busca (AIE-81), sem React.
// A senha só existe no estado do card enquanto a pessoa digita: ela nunca entra nestas listas,
// em log, comentário ou histórico da conversa, e o campo é limpo depois de cada tentativa.
export interface PedidoDesbloqueio {
  id: string;
  id_conversa: string;
  tool: string;
}

/** Junta os pedidos novos aos atuais sem repetir o mesmo id. */
export function juntarPedidosDesbloqueio(
  atuais: PedidoDesbloqueio[],
  novos: PedidoDesbloqueio[],
): PedidoDesbloqueio[] {
  const novosSemRepetir = novos.filter((n, i) => !atuais.some((a) => a.id === n.id) && novos.findIndex((x) => x.id === n.id) === i);
  return novosSemRepetir.length === 0 ? atuais : [...atuais, ...novosSemRepetir];
}

/** Tira um pedido resolvido da lista. */
export function semPedidoDesbloqueio(atuais: PedidoDesbloqueio[], id: string): PedidoDesbloqueio[] {
  return atuais.some((p) => p.id === id) ? atuais.filter((p) => p.id !== id) : atuais;
}

/** O botão "Desbloquear" só vale com a senha preenchida e sem outra tentativa em andamento. */
export function podeDesbloquear(senha: string, enviando: boolean): boolean {
  return senha.length > 0 && !enviando;
}

/** Texto do erro que aparece no próprio card quando o app recusa a senha. */
export function erroDoDesbloqueio(mensagem: string): string {
  const texto = mensagem.trim();
  return texto.length > 0 ? texto : "Não foi possível liberar o cofre. Tente de novo.";
}
