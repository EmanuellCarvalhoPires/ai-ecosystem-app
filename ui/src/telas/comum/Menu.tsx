import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type KeyboardEvent as ReactKeyboardEvent,
} from "react";
import { createPortal } from "react-dom";
import { Check, type LucideIcon } from "lucide-react";

/** Item clicável de um menu suspenso. */
export interface ItemMenuAcao {
  tipo?: "item";
  id: string;
  rotulo: string;
  icone?: LucideIcon;
  marcado?: boolean;
  desabilitado?: boolean;
  perigo?: boolean;
  /** Mantém o menu aberto depois de clicar (útil para filtros com múltiplas marcações). */
  manterAberto?: boolean;
  aoClicar: () => void;
}

/** Rótulo de grupo não clicável dentro do menu. */
export interface ItemMenuRotulo {
  tipo: "rotulo";
  id: string;
  rotulo: string;
}

/** Separador horizontal entre seções do menu. */
export interface ItemMenuSeparador {
  tipo: "separador";
  id: string;
}

export type ItemMenu = ItemMenuAcao | ItemMenuRotulo | ItemMenuSeparador;

export interface PropsMenu {
  aberto: boolean;
  itens: readonly ItemMenu[];
  /** Elemento âncora para abrir logo abaixo dele (`showMenuBelow`). */
  ancora?: HTMLElement | null;
  /** Coordenadas na janela para menu de contexto (clique direito). */
  posicao?: { x: number; y: number } | null;
  rotuloAcessivel?: string;
  aoFechar: () => void;
}

const MARGEM_BORDA_PX = 8;

/**
 * Menu suspenso acessível: suporta ícones, itens marcados, rótulos, separadores,
 * itens de perigo, fechamento por Escape/clique fora e navegação por setas.
 */
export function Menu({
  aberto,
  itens,
  ancora = null,
  posicao = null,
  rotuloAcessivel = "Menu de ações",
  aoFechar,
}: PropsMenu) {
  const menuRef = useRef<HTMLDivElement>(null);
  const aoFecharRef = useRef(aoFechar);
  aoFecharRef.current = aoFechar;

  const [coords, setCoords] = useState<{ left: number; top: number }>(() => {
    if (posicao) return { left: posicao.x, top: posicao.y };
    if (ancora) {
      const rect = ancora.getBoundingClientRect();
      return { left: rect.left, top: rect.bottom + 2 };
    }
    return { left: MARGEM_BORDA_PX, top: MARGEM_BORDA_PX };
  });

  const calcularPosicao = useCallback(() => {
    const el = menuRef.current;
    let x = MARGEM_BORDA_PX;
    let y = MARGEM_BORDA_PX;

    if (posicao) {
      x = posicao.x;
      y = posicao.y;
    } else if (ancora) {
      const rect = ancora.getBoundingClientRect();
      x = rect.left;
      y = rect.bottom + 2;
    }

    if (el) {
      const largura = el.offsetWidth;
      const altura = el.offsetHeight;
      const maxX = Math.max(MARGEM_BORDA_PX, window.innerWidth - largura - MARGEM_BORDA_PX);
      const maxY = Math.max(MARGEM_BORDA_PX, window.innerHeight - altura - MARGEM_BORDA_PX);
      x = Math.min(Math.max(MARGEM_BORDA_PX, x), maxX);
      y = Math.min(Math.max(MARGEM_BORDA_PX, y), maxY);
    }

    setCoords({ left: x, top: y });
  }, [ancora, posicao]);

  useLayoutEffect(() => {
    if (!aberto) return;
    calcularPosicao();
  }, [aberto, calcularPosicao, itens]);

  useEffect(() => {
    if (!aberto) return;
    const container = menuRef.current;
    const primeiro = container?.querySelector<HTMLButtonElement>("button:not(:disabled)");
    (primeiro ?? container)?.focus();

    function aoClicarFora(e: PointerEvent) {
      const alvo = e.target as Node | null;
      if (!alvo) return;
      if (menuRef.current?.contains(alvo)) return;
      if (ancora && !posicao && ancora.contains(alvo)) return;
      aoFecharRef.current();
    }

    function aoTeclarDocumento(e: KeyboardEvent) {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        aoFecharRef.current();
        if (ancora && ancora.isConnected) {
          ancora.focus();
        }
      }
    }

    function aoRedimensionar() {
      aoFecharRef.current();
    }

    document.addEventListener("pointerdown", aoClicarFora, true);
    document.addEventListener("keydown", aoTeclarDocumento, true);
    window.addEventListener("resize", aoRedimensionar);
    return () => {
      document.removeEventListener("pointerdown", aoClicarFora, true);
      document.removeEventListener("keydown", aoTeclarDocumento, true);
      window.removeEventListener("resize", aoRedimensionar);
    };
  }, [aberto, ancora, posicao]);

  if (!aberto) return null;

  function aoTeclarNoMenu(e: ReactKeyboardEvent<HTMLDivElement>) {
    const container = menuRef.current;
    if (!container) return;
    const botoes = Array.from(
      container.querySelectorAll<HTMLButtonElement>("button:not(:disabled)"),
    );
    if (botoes.length === 0) return;

    const atual = botoes.indexOf(document.activeElement as HTMLButtonElement);
    let proximo: number | null = null;
    if (e.key === "ArrowDown") {
      proximo = atual < 0 ? 0 : (atual + 1) % botoes.length;
    } else if (e.key === "ArrowUp") {
      proximo = atual <= 0 ? botoes.length - 1 : atual - 1;
    } else if (e.key === "Home") {
      proximo = 0;
    } else if (e.key === "End") {
      proximo = botoes.length - 1;
    }

    if (proximo !== null) {
      e.preventDefault();
      e.stopPropagation();
      botoes[proximo]?.focus();
    }
  }

  const estilo: CSSProperties = {
    left: `${coords.left}px`,
    top: `${coords.top}px`,
  };

  return createPortal(
    <div
      ref={menuRef}
      className="menu-suspenso"
      role="menu"
      aria-label={rotuloAcessivel}
      tabIndex={-1}
      style={estilo}
      onKeyDown={aoTeclarNoMenu}
      onClick={(e) => e.stopPropagation()}
    >
      {itens.map((item) => {
        if (item.tipo === "separador") {
          return <div key={item.id} className="menu-suspenso-separador" role="separator" />;
        }
        if (item.tipo === "rotulo") {
          return (
            <div key={item.id} className="menu-suspenso-rotulo" role="presentation">
              {item.rotulo}
            </div>
          );
        }
        const Icone = item.icone;
        const temMarcacao = item.marcado !== undefined;
        const classes = ["menu-suspenso-item"];
        if (item.perigo) classes.push("is-perigo");
        if (item.marcado) classes.push("is-marcado");

        return (
          <button
            key={item.id}
            type="button"
            className={classes.join(" ")}
            role={temMarcacao ? "menuitemcheckbox" : "menuitem"}
            aria-checked={temMarcacao ? item.marcado : undefined}
            disabled={item.desabilitado}
            onClick={() => {
              if (item.desabilitado) return;
              item.aoClicar();
              if (!item.manterAberto) {
                aoFechar();
              }
            }}
          >
            <span className="menu-suspenso-icone" aria-hidden>
              {temMarcacao ? (
                item.marcado ? <Check size={14} strokeWidth={2} /> : null
              ) : Icone ? (
                <Icone size={14} strokeWidth={1.75} />
              ) : null}
            </span>
            <span className="menu-suspenso-texto">{item.rotulo}</span>
          </button>
        );
      })}
    </div>,
    document.body,
  );
}
