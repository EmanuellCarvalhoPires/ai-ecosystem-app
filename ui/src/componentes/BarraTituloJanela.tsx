import type { ReactNode } from "react";
import { ControlesJanela } from "../casca/ControlesJanela";

/**
 * Barra de título das telas de entrada (a janela não tem moldura): área de arrastar, nome do app,
 * texto opcional e os botões de minimizar, maximizar e fechar.
 */
export function BarraTituloJanela({ children }: { children?: ReactNode }) {
  return (
    <header className="barra-titulo barra-titulo-janela" data-tauri-drag-region>
      <strong data-tauri-drag-region>AI Ecosystem</strong>
      {children}
      <span className="espaco" data-tauri-drag-region />
      <ControlesJanela />
    </header>
  );
}
