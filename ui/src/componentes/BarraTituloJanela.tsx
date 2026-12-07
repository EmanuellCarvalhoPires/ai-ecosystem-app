import type { ReactNode } from "react";
import { Lock } from "lucide-react";
import { ControlesJanela } from "../casca/ControlesJanela";

/**
 * Barra de título das telas de entrada (a janela não tem moldura): área de arrastar, selo e nome do app,
 * texto opcional e os botões de minimizar, maximizar e fechar.
 */
export function BarraTituloJanela({ children }: { children?: ReactNode }) {
  return (
    <header className="barra-titulo barra-titulo-janela" data-tauri-drag-region>
      <span className="barra-titulo-selo" aria-hidden="true" data-tauri-drag-region>
        <Lock size={11} strokeWidth={1.75} aria-hidden />
      </span>
      <strong data-tauri-drag-region>AI Ecosystem</strong>
      {children ? (
        <>
          <span className="barra-titulo-separador" aria-hidden="true" data-tauri-drag-region>
            ·
          </span>
          {children}
        </>
      ) : null}
      <span className="espaco" data-tauri-drag-region />
      <ControlesJanela />
    </header>
  );
}
