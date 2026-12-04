// Inicia uma janela flutuante: sem a casca, com o fundo transparente e o tema do app aplicado.
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import type { JanelaFlutuante } from "./entradaJanela";
import { ROTULO_FOCO } from "./entradaJanela";
import { JanelaFoco } from "./JanelaFoco";
import { JanelaNota } from "./JanelaNota";
import { rotuloAtual } from "./usarJanela";

export function iniciarJanelaFlutuante(janela: JanelaFlutuante, raiz: HTMLElement): void {
  // Transparência e rolagem: ver `html.fl-janela` em estilos/janelas-flutuantes.css.
  document.documentElement.classList.add("fl-janela");
  const rotulo = rotuloAtual();
  createRoot(raiz).render(
    <StrictMode>
      {janela.tipo === "foco" ? (
        <JanelaFoco rotulo={rotulo ?? ROTULO_FOCO} />
      ) : (
        <div className="fl-raiz">
          <JanelaNota notaId={janela.notaId} rotuloUrl={janela.rotulo} rotuloJanela={rotulo} />
        </div>
      )}
    </StrictMode>,
  );
}
