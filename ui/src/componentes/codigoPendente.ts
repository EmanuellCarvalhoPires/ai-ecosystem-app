import { codigoRecuperacaoPendente, confirmarCodigoRecuperacao, type EstadoServico } from "../api";

/**
 * O backend mantém o código de recuperação pendente de forma idempotente até a confirmação
 * explícita. Mesmo assim deduplicamos leituras simultâneas (ex.: dupla montagem do StrictMode)
 * para evitar chamadas repetidas enquanto a primeira ainda está em voo.
 */
let leitura: Promise<string | null> | null = null;

export function lerCodigoPendente(): Promise<string | null> {
  if (leitura === null) {
    const atual: Promise<string | null> = codigoRecuperacaoPendente()
      .catch(() => null)
      .then((codigo) => {
        if (codigo === null && leitura === atual) leitura = null;
        return codigo;
      });
    leitura = atual;
  }
  return leitura;
}

/** Confirma no backend que o usuário guardou o código e limpa o cache local. */
export async function confirmarCodigoPendente(): Promise<EstadoServico> {
  const estado = await confirmarCodigoRecuperacao();
  leitura = null;
  return estado;
}

/** Esquece apenas a leitura guardada em memória (usado em testes ou limpeza local). */
export function descartarCodigoPendente(): void {
  leitura = null;
}
