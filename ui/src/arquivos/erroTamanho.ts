/** Trecho fixo da mensagem que o backend devolve para arquivo grande demais (arquivos.rs). */
const TRECHO_LIMITE = "mais de 50 MB";

/** Diz se a mensagem de erro indica que o arquivo passou do limite de tamanho. */
export function erroDeTamanho(mensagem: string): boolean {
  return mensagem.includes(TRECHO_LIMITE);
}
