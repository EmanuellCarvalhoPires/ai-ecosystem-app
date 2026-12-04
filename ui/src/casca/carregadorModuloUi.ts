// Carregador dinâmico de ativos UI (`ui/entry.js` e `ui/style.css`) de módulos opcionais
// instalados em `%APPDATA%\AI Ecosystem\modulos\<id>\` (ADR 0028 / LANC-7).
import { chamarComandoModulo, lerAtivosUiModulo, type AtivosUiModulo } from "../api";

const ESTILOS_CARREGADOS = new Map<string, HTMLStyleElement>();
const MODULOS_CARREGADOS = new Map<string, { versao: string; ativos: AtivosUiModulo }>();

/**
 * Carrega e aplica o CSS e o bundle JS (se presentes no pacote `.zip`) de um módulo opcional.
 * Idempotente pela combinação `(id, versao)`: não recarrega se já estiver em dia.
 */
export async function carregarAtivosUiModulo(id: string): Promise<AtivosUiModulo> {
  const ativos = await lerAtivosUiModulo(id);
  const existente = MODULOS_CARREGADOS.get(id);
  if (existente && existente.versao === ativos.versao) {
    return existente.ativos;
  }
  descarregarAtivosUiModulo(id);
  if (ativos.css && typeof document !== "undefined") {
    const estilo = document.createElement("style");
    estilo.setAttribute("data-modulo-ui", id);
    estilo.textContent = ativos.css;
    document.head.appendChild(estilo);
    ESTILOS_CARREGADOS.set(id, estilo);
  }
  MODULOS_CARREGADOS.set(id, { versao: ativos.versao, ativos });
  return ativos;
}

/** Remove o estilo injetado e limpa o cache ao desinstalar um módulo opcional. */
export function descarregarAtivosUiModulo(id: string): void {
  const estilo = ESTILOS_CARREGADOS.get(id);
  if (estilo) {
    estilo.remove();
    ESTILOS_CARREGADOS.delete(id);
  }
  MODULOS_CARREGADOS.delete(id);
}

/** Encaminha um comando de interface para o processo filho do módulo opcional via `ui/comando`. */
export function enviarComandoUiModulo<T = unknown>(
  id: string,
  comando: string,
  argumentos: Record<string, unknown> = {},
): Promise<T> {
  return chamarComandoModulo<T>(id, comando, argumentos);
}
