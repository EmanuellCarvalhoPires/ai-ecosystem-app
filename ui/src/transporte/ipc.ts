// Seam enxuto de transporte IPC com o backend Tauri: adaptador injetável para testes,
// normalização uniforme de erros e guarda leve opcional de formato de resposta.
import { invoke } from "@tauri-apps/api/core";

export type AdaptadorIpc = <T>(
  comando: string,
  argumentos?: Record<string, unknown>,
) => Promise<T>;

export interface OpcoesComando<T> {
  validar?: (valor: unknown) => valor is T;
  mensagemFormatoInvalido?: string;
}

const adaptadorIpcPadrao: AdaptadorIpc = <T>(
  comando: string,
  argumentos?: Record<string, unknown>,
) => (argumentos === undefined ? invoke<T>(comando) : invoke<T>(comando, argumentos));

let adaptadorIpcAtual: AdaptadorIpc = adaptadorIpcPadrao;

/**
 * Substitui o adaptador de chamadas IPC (para testes de módulos de estado em Node sem `vi.mock`).
 * Sem argumento, restaura o `invoke` oficial do Tauri.
 */
export function definirAdaptadorIpc(adaptador?: AdaptadorIpc): void {
  adaptadorIpcAtual = adaptador ?? adaptadorIpcPadrao;
}

/** Texto do erro para mostrar ao usuário. */
export function mensagemDeErro(erro: unknown): string {
  if (typeof erro === "string") return erro;
  if (erro instanceof Error) return erro.message;
  return "Algo deu errado. Tente de novo.";
}

/**
 * Executa um comando IPC normalizando erros com `mensagemDeErro` e validando o formato
 * da resposta quando `opcoes.validar` for informado (proteção contra payloads malformados).
 */
export async function chamarComando<T = void>(
  comando: string,
  argumentos?: Record<string, unknown>,
  opcoes?: OpcoesComando<T>,
): Promise<T> {
  let resultado: unknown;
  try {
    resultado = await adaptadorIpcAtual<unknown>(comando, argumentos);
  } catch (erro: unknown) {
    throw erro instanceof Error ? erro : new Error(mensagemDeErro(erro));
  }

  if (opcoes?.validar && !opcoes.validar(resultado)) {
    throw new Error(
      opcoes.mensagemFormatoInvalido ?? `Resposta inválida do comando ${comando}.`,
    );
  }

  return resultado as T;
}
