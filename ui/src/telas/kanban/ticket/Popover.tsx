import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
} from "react";
import { createPortal } from "react-dom";
import { X } from "lucide-react";
import { SELETOR_FOCAVEL, destinoDoTab } from "../../../componentes/modalFoco";

export interface PropsPopover {
  titulo: string;
  largura?: number;
  aoFechar: () => void;
  /** Quando verdadeiro, outro diálogo interno (ex.: seletor) está acima e controla o Esc/Tab. */
  suspenderTeclado?: boolean;
  /** Quando verdadeiro, oculta o popover sem desmontar (mantendo estado e restaurando foco ao reexibir). */
  oculto?: boolean;
  children: ReactNode;
}

const MARGEM_VIEWPORT = 12;
const FOLGA_ANCORA = 4;

/**
 * Popover ancorado no botão que o abriu (componente Popover do Design System):
 * caixa `surface` com borda `border`, `radius-lg`, `shadow-pop`, largura padrão 320px,
 * foco gerenciado e Esc isolado.
 */
export function Popover({
  titulo,
  largura = 320,
  aoFechar,
  suspenderTeclado = false,
  oculto = false,
  children,
}: PropsPopover) {
  const cardRef = useRef<HTMLDivElement>(null);
  const bodyRef = useRef<HTMLDivElement>(null);
  const closeBtnRef = useRef<HTMLButtonElement>(null);
  const abridorRef = useRef<HTMLElement | null>(
    typeof document !== "undefined" && document.activeElement instanceof HTMLElement
      ? document.activeElement
      : null,
  );
  const estavaOcultoRef = useRef(oculto);
  const focoAntesDeOcultarRef = useRef<HTMLElement | null>(null);
  const aoFecharRef = useRef(aoFechar);
  aoFecharRef.current = aoFechar;

  const [posicao, setPosicao] = useState<{ left: number; top: number; visivel: boolean }>({
    left: MARGEM_VIEWPORT,
    top: MARGEM_VIEWPORT,
    visivel: false,
  });

  const focarDentro = useCallback((preferido?: HTMLElement | null) => {
    const card = cardRef.current;
    if (!card || !card.isConnected) return;
    if (preferido && preferido.isConnected && card.contains(preferido)) {
      preferido.focus({ preventScroll: true });
      return;
    }
    const primeiro = bodyRef.current?.querySelector<HTMLElement>(
      "input:not([disabled]), select:not([disabled]), textarea:not([disabled]), button:not([disabled])",
    );
    (primeiro ?? closeBtnRef.current)?.focus({ preventScroll: true });
  }, []);

  const reposicionar = useCallback(() => {
    if (oculto) return;
    const card = cardRef.current;
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const larguraReal = Math.min(card?.offsetWidth || largura, vw - MARGEM_VIEWPORT * 2);
    const alturaReal = card?.offsetHeight || 260;

    const ancora = abridorRef.current;
    const ancoraValida =
      ancora &&
      ancora.isConnected &&
      ancora !== document.body &&
      ancora.getBoundingClientRect().width > 0;

    let left: number;
    let top: number;

    if (ancoraValida) {
      const rect = ancora.getBoundingClientRect();
      // Alinha à borda esquerda do botão; se estourar à direita, alinha pela borda direita.
      left = rect.left;
      if (left + larguraReal > vw - MARGEM_VIEWPORT) {
        left = rect.right - larguraReal;
      }
      left = Math.max(MARGEM_VIEWPORT, Math.min(left, vw - larguraReal - MARGEM_VIEWPORT));

      // Abre logo abaixo do botão; se não couber abaixo, abre acima.
      const cabeAbaixo = rect.bottom + FOLGA_ANCORA + alturaReal <= vh - MARGEM_VIEWPORT;
      const cabeAcima = rect.top - FOLGA_ANCORA - alturaReal >= MARGEM_VIEWPORT;
      if (cabeAbaixo) {
        top = rect.bottom + FOLGA_ANCORA;
      } else if (cabeAcima) {
        top = rect.top - FOLGA_ANCORA - alturaReal;
      } else {
        top = Math.max(MARGEM_VIEWPORT, vh - alturaReal - MARGEM_VIEWPORT);
      }
    } else {
      left = Math.max(MARGEM_VIEWPORT, Math.round((vw - larguraReal) / 2));
      top = Math.max(MARGEM_VIEWPORT, Math.round((vh - alturaReal) / 2));
    }

    setPosicao({ left: Math.round(left), top: Math.round(top), visivel: true });
  }, [largura, oculto]);

  useLayoutEffect(() => {
    if (oculto) return;
    reposicionar();
    window.addEventListener("resize", reposicionar);
    return () => window.removeEventListener("resize", reposicionar);
  }, [reposicionar, oculto]);

  useEffect(() => {
    const card = cardRef.current;
    if (!card || oculto || typeof ResizeObserver === "undefined") return;
    const obs = new ResizeObserver(() => reposicionar());
    obs.observe(card);
    return () => obs.disconnect();
  }, [reposicionar, oculto]);

  useEffect(() => {
    const alvo = abridorRef.current;
    const frame = window.requestAnimationFrame(() => {
      const card = cardRef.current;
      if (!card || oculto || card.contains(document.activeElement)) return;
      focarDentro();
    });

    return () => {
      window.cancelAnimationFrame(frame);
      if (alvo && alvo.isConnected) alvo.focus({ preventScroll: true });
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Preserva o último foco dentro do popover ao ocultar e restaura ao reexibir.
  useEffect(() => {
    if (oculto && !estavaOcultoRef.current) {
      const ativo = document.activeElement;
      if (ativo instanceof HTMLElement && cardRef.current?.contains(ativo)) {
        focoAntesDeOcultarRef.current = ativo;
      }
    } else if (!oculto && estavaOcultoRef.current) {
      const preferido = focoAntesDeOcultarRef.current;
      focoAntesDeOcultarRef.current = null;
      const frame = window.requestAnimationFrame(() => {
        if (!cardRef.current?.contains(document.activeElement)) {
          focarDentro(preferido);
        }
      });
      estavaOcultoRef.current = oculto;
      return () => window.cancelAnimationFrame(frame);
    }
    estavaOcultoRef.current = oculto;
  }, [oculto, focarDentro]);

  useEffect(() => {
    function aoTeclar(e: KeyboardEvent) {
      if (oculto || suspenderTeclado) return;
      if (document.querySelector(".fundo-modal, .menu-suspenso")) return;

      if (e.key === "Escape" && !e.defaultPrevented && !e.isComposing) {
        e.preventDefault();
        e.stopPropagation();
        aoFecharRef.current();
        return;
      }

      if (e.key === "Tab" && !e.ctrlKey && !e.altKey && !e.metaKey && cardRef.current) {
        const focaveis = Array.from(
          cardRef.current.querySelectorAll<HTMLElement>(SELETOR_FOCAVEL),
        ).filter((el) => !el.hasAttribute("hidden") && el.getClientRects().length > 0);
        const atual = focaveis.indexOf(document.activeElement as HTMLElement);
        const destino = destinoDoTab(focaveis.length, atual, e.shiftKey);
        if (destino !== null) {
          e.preventDefault();
          e.stopPropagation();
          (focaveis[destino] ?? closeBtnRef.current)?.focus();
        }
      }
    }

    window.addEventListener("keydown", aoTeclar, true);
    return () => window.removeEventListener("keydown", aoTeclar, true);
  }, [oculto, suspenderTeclado]);

  const estiloCard: CSSProperties = {
    width: `min(${largura}px, calc(100vw - ${MARGEM_VIEWPORT * 2}px))`,
    left: `${posicao.left}px`,
    top: `${posicao.top}px`,
    visibility: posicao.visivel ? "visible" : "hidden",
  };

  const conteudo = (
    <div
      className="ai-kanban-popover-overlay"
      hidden={oculto}
      onMouseDown={(e) => {
        e.stopPropagation();
        if (!oculto && e.target === e.currentTarget) aoFechar();
      }}
      onClick={(e) => e.stopPropagation()}
    >
      <div
        ref={cardRef}
        className="ai-kanban-popover-card"
        hidden={oculto}
        role="dialog"
        aria-modal="true"
        aria-hidden={oculto || undefined}
        aria-label={titulo}
        style={estiloCard}
        onMouseDown={(e) => e.stopPropagation()}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="ai-kanban-popover-header">
          <span className="ai-kanban-popover-title">{titulo}</span>
          <button
            ref={closeBtnRef}
            type="button"
            className="ai-kanban-popover-close"
            aria-label="Fechar"
            title="Fechar"
            onClick={(e) => {
              e.stopPropagation();
              aoFechar();
            }}
          >
            <X size={14} strokeWidth={1.75} aria-hidden />
          </button>
        </div>

        <div ref={bodyRef} className="ai-kanban-popover-body">
          {children}
        </div>
      </div>
    </div>
  );

  return typeof document !== "undefined" ? createPortal(conteudo, document.body) : conteudo;
}
