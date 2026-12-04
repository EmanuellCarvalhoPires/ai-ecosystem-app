// Entrada das janelas flutuantes de Sticky Notes e Foco: lê a URL (`index.html?janela=...`) e diz
// qual janela desenhar. Sem DOM nem Tauri, para testar. Contrato: docs/adr/0016-sticky-notes-e-foco.md.

/** Janela flutuante pedida pela URL. */
export type JanelaFlutuante =
  | { tipo: "foco" }
  | {
      tipo: "nota";
      /** Id da nota (nome do arquivo sem .md), quando a URL o traz. */
      notaId: string | null;
      /** Rótulo `sticky-<slug>` quando a URL usa essa forma. */
      rotulo: string | null;
    };

export const ROTULO_FOCO = "foco";
const PREFIXO_NOTA = "sticky-";

/**
 * Interpreta a query da URL. Aceita `?janela=foco`, `?janela=sticky&id=<id>` (forma do ADR) e
 * `?janela=sticky-<slug>` (o rótulo da janela; o id vem de `&id=` ou do estado das janelas).
 * Devolve `null` quando a URL não pede uma janela flutuante (a casca normal do app).
 */
export function interpretarJanela(busca: string): JanelaFlutuante | null {
  const params = new URLSearchParams(busca);
  const janela = params.get("janela");
  if (janela === null) return null;
  if (janela === ROTULO_FOCO) return { tipo: "foco" };
  const id = params.get("id");
  const notaId = id !== null && id !== "" ? id : null;
  if (janela === "sticky") return { tipo: "nota", notaId, rotulo: null };
  if (janela.startsWith(PREFIXO_NOTA) && janela.length > PREFIXO_NOTA.length) {
    return { tipo: "nota", notaId, rotulo: janela };
  }
  return null;
}
