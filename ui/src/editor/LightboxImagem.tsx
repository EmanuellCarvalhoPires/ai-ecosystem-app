// Lightbox de imagem embutida no editor de notas: amplia a imagem sobre a janela,
// com zoom, legenda, fechamento por Esc/clique fora e restauração de foco.
import { useEffect, useRef, useState } from "react";
import { RotateCcw, X, ZoomIn, ZoomOut } from "lucide-react";

export interface EstadoLightboxEditor {
  src: string;
  nome: string;
  legenda?: string | null;
  abridor: HTMLElement | null;
}

const ZOOM_MINIMO = 50;
const ZOOM_MAXIMO = 300;
const PASSO_ZOOM = 25;

export function LightboxImagem({
  estado,
  aoFechar,
}: {
  estado: EstadoLightboxEditor;
  aoFechar: () => void;
}) {
  const [zoomPct, setZoomPct] = useState<number | null>(null);
  const fecharRef = useRef<HTMLButtonElement>(null);
  const imagemRef = useRef<HTMLImageElement>(null);
  const aoFecharRef = useRef(aoFechar);
  aoFecharRef.current = aoFechar;

  useEffect(() => {
    fecharRef.current?.focus();
    function aoTeclar(evento: KeyboardEvent) {
      if (evento.key === "Escape") {
        evento.preventDefault();
        evento.stopPropagation();
        aoFecharRef.current();
      } else if (evento.key === "+" || evento.key === "=") {
        evento.preventDefault();
        setZoomPct((z) => Math.min(ZOOM_MAXIMO, (z ?? 100) + PASSO_ZOOM));
      } else if (evento.key === "-") {
        evento.preventDefault();
        setZoomPct((z) => Math.max(ZOOM_MINIMO, (z ?? 100) - PASSO_ZOOM));
      } else if (evento.key === "0") {
        evento.preventDefault();
        setZoomPct(null);
      }
    }
    window.addEventListener("keydown", aoTeclar, true);
    return () => {
      window.removeEventListener("keydown", aoTeclar, true);
      if (estado.abridor && estado.abridor.isConnected) {
        estado.abridor.focus();
      }
    };
  }, [estado.abridor]);

  const ajustar = zoomPct === null;

  return (
    <div
      className="editor-lightbox"
      role="dialog"
      aria-modal="true"
      aria-label={estado.nome}
      onClick={(evento) => {
        if (evento.target === evento.currentTarget) aoFechar();
      }}
    >
      <div className="editor-lightbox-barra" role="toolbar" aria-label="Controles da imagem">
        <button
          type="button"
          className="editor-lightbox-botao"
          aria-label="Diminuir zoom"
          title="Diminuir zoom (-)"
          onClick={() => setZoomPct((z) => Math.max(ZOOM_MINIMO, (z ?? 100) - PASSO_ZOOM))}
        >
          <ZoomOut aria-hidden strokeWidth={1.75} />
        </button>
        <span className="editor-lightbox-zoom" aria-live="polite">
          {ajustar ? "Ajustada" : `${zoomPct}%`}
        </span>
        <button
          type="button"
          className="editor-lightbox-botao"
          aria-label="Aumentar zoom"
          title="Aumentar zoom (+)"
          onClick={() => setZoomPct((z) => Math.min(ZOOM_MAXIMO, (z ?? 100) + PASSO_ZOOM))}
        >
          <ZoomIn aria-hidden strokeWidth={1.75} />
        </button>
        <button
          type="button"
          className="editor-lightbox-botao"
          aria-label="Ajustar à tela"
          title="Ajustar à tela (0)"
          disabled={ajustar}
          onClick={() => setZoomPct(null)}
        >
          <RotateCcw aria-hidden strokeWidth={1.75} />
        </button>
        <button
          ref={fecharRef}
          type="button"
          className="editor-lightbox-botao editor-lightbox-fechar"
          aria-label="Fechar"
          title="Fechar (Esc)"
          onClick={aoFechar}
        >
          <X aria-hidden strokeWidth={1.75} />
        </button>
      </div>

      <div
        className="editor-lightbox-palco"
        onClick={(evento) => {
          if (evento.target === evento.currentTarget) aoFechar();
        }}
      >
        <img
          ref={imagemRef}
          className={ajustar ? "editor-lightbox-img" : "editor-lightbox-img editor-lightbox-img-zoom"}
          src={estado.src}
          alt={estado.legenda ?? estado.nome}
          style={!ajustar ? { width: `${zoomPct}%` } : undefined}
        />
      </div>

      <div className="editor-lightbox-legenda">
        {estado.legenda ? `${estado.legenda} · ${estado.nome}` : estado.nome}
      </div>
    </div>
  );
}
