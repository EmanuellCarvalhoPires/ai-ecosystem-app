import { invoke } from "@tauri-apps/api/core";

export type Rgb = [number, number, number];

/** Lê "rgb(r, g, b)" ou "rgba(r, g, b, a)" (como o navegador devolve a cor calculada). */
export function lerRgb(cor: string): Rgb | null {
  const m = /^rgba?\(\s*(\d+(?:\.\d+)?)[\s,]+(\d+(?:\.\d+)?)[\s,]+(\d+(?:\.\d+)?)/i.exec(cor.trim());
  if (m === null) return null;
  const parte = (v: string): number => Math.max(0, Math.min(255, Math.round(Number(v))));
  return [parte(m[1]), parte(m[2]), parte(m[3])];
}

/** Cor calculada de uma variável CSS do tema, já em RGB. */
function corDaVariavel(variavel: string): Rgb | null {
  const no = document.createElement("div");
  no.style.display = "none";
  no.style.backgroundColor = `var(${variavel})`;
  document.body.appendChild(no);
  const calculada = getComputedStyle(no).backgroundColor;
  no.remove();
  return lerRgb(calculada);
}

/**
 * Pinta a barra de título nativa do Windows com as cores do tema ativo
 * (fundo da barra lateral, texto e borda). Nunca lança: fora do app Tauri ou
 * em sistemas sem suporte, a barra só continua como está.
 */
export function sincronizarBarraDeTitulo(): void {
  try {
    const fundo = corDaVariavel("--sidebar");
    const texto = corDaVariavel("--text");
    const borda = corDaVariavel("--border");
    if (fundo === null || texto === null || borda === null) return;
    void invoke("definir_cores_barra_titulo", { fundo, texto, borda }).catch(() => undefined);
  } catch {
    // sem DOM ou sem o app Tauri: nada a fazer
  }
}
