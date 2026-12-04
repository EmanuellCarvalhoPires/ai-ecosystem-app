import "@fontsource/figtree/400.css";
import "@fontsource/figtree/500.css";
import "@fontsource/figtree/600.css";
import "@fontsource/figtree/700.css";
import "@fontsource/nunito-sans/400.css";
import "@fontsource/nunito-sans/500.css";
import "@fontsource/nunito-sans/600.css";
import "@fontsource/nunito-sans/700.css";
import "@fontsource/jetbrains-mono/400.css";
import "@fontsource/jetbrains-mono/500.css";
import "./estilos/tokens.css";
import "./estilos/base.css";
import "./estilos/aparencia.css";
import "./estilos/casca.css";
import "./estilos/editor.css";
import "./estilos/navegacao.css";
import "./estilos/painel-nota.css";
import "./estilos/modulos.css";
import "./estilos/kanban.css";
import "./estilos/arquivos.css";
import "./estilos/consultas.css";
import "./estilos/canvas.css";
import "./estilos/sticky-notes.css";
import "./estilos/graphify.css";
import "./estilos/git.css";
import "./estilos/janelas-flutuantes.css";
import "./estilos/modais.css";
import "./estilos/entrada.css";

import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { interpretarJanela } from "./janelas/entradaJanela";
import { aplicarModoInicial, iniciarTema } from "./tema/aplicar";

// Primeiro o tema do sistema (evita piscar o tema errado); depois o escolhido.
aplicarModoInicial();
void iniciarTema();

const raiz = document.getElementById("raiz")!;
// `index.html?janela=foco` ou `?janela=sticky&id=...`: janela flutuante de Sticky Notes e Foco,
// só com o conteúdo dela (sem a casca do app). Contrato: docs/adr/0016-sticky-notes-e-foco.md.
const flutuante = interpretarJanela(window.location.search);

if (flutuante !== null) {
  void import("./janelas/iniciarJanela").then((m) => m.iniciarJanelaFlutuante(flutuante, raiz));
} else {
  void import("./App").then(({ App }) => {
    createRoot(raiz).render(
      <StrictMode>
        <App />
      </StrictMode>,
    );
  });
}
