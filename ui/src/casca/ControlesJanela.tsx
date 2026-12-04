import { getCurrentWindow } from "@tauri-apps/api/window";
import { Copy, Minus, Square, X } from "lucide-react";
import { useEffect, useState } from "react";

/**
 * Botões de minimizar, maximizar/restaurar e fechar, no estilo do app (a janela
 * não tem barra de título nativa). Fora do app Tauri, não faz nada.
 */
export function ControlesJanela() {
  const [maximizada, setMaximizada] = useState(false);

  useEffect(() => {
    let vivo = true;
    let parar: (() => void) | null = null;
    try {
      const janela = getCurrentWindow();
      const atualizar = () => {
        janela
          .isMaximized()
          .then((valor) => {
            if (vivo) setMaximizada(valor);
          })
          .catch(() => undefined);
      };
      atualizar();
      janela
        .onResized(atualizar)
        .then((fn) => {
          if (vivo) parar = fn;
          else fn();
        })
        .catch(() => undefined);
    } catch {
      // fora do app Tauri
    }
    return () => {
      vivo = false;
      parar?.();
    };
  }, []);

  function executar(acao: "minimize" | "toggleMaximize" | "close") {
    try {
      void getCurrentWindow()[acao]().catch(() => undefined);
    } catch {
      // fora do app Tauri
    }
  }

  return (
    <div className="controles-janela" role="group" aria-label="Controles da janela">
      <button
        type="button"
        className="controle-janela"
        aria-label="Minimizar"
        title="Minimizar"
        onClick={() => executar("minimize")}
      >
        <Minus size={14} strokeWidth={1.75} aria-hidden="true" />
      </button>
      <button
        type="button"
        className="controle-janela"
        aria-label={maximizada ? "Restaurar" : "Maximizar"}
        title={maximizada ? "Restaurar" : "Maximizar"}
        onClick={() => executar("toggleMaximize")}
      >
        {maximizada ? (
          <Copy size={13} strokeWidth={1.75} aria-hidden="true" />
        ) : (
          <Square size={12} strokeWidth={1.75} aria-hidden="true" />
        )}
      </button>
      <button
        type="button"
        className="controle-janela controle-janela-fechar"
        aria-label="Fechar"
        title="Fechar"
        onClick={() => executar("close")}
      >
        <X size={15} strokeWidth={1.75} aria-hidden="true" />
      </button>
    </div>
  );
}
