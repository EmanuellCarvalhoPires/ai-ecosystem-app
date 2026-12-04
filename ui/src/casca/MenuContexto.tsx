// Menu de contexto (clique direito) desenhado num portal em `document.body`,
// em posição fixa junto do ponteiro, sem sair da janela.
import { Fragment, useEffect, useLayoutEffect, useRef, type KeyboardEvent } from "react";
import { createPortal } from "react-dom";
import type { LucideIcon } from "lucide-react";
import { posicionarMenu } from "../editor/barra/posicionar";

/** Um item do menu de contexto. */
export interface ItemMenu {
  id: string;
  rotulo: string;
  icone?: LucideIcon;
  /** Texto do atalho de teclado, mostrado à direita (ex.: "F2"). */
  atalho?: string;
  /** Ação destrutiva: o item aparece na cor de perigo. */
  perigo?: boolean;
  desabilitado?: boolean;
  /** Desenha uma linha separadora acima do item. */
  separadorAntes?: boolean;
  acao: () => void;
}

/** Índice do próximo item habilitado no sentido dado, em ciclo; -1 se não há. */
function proximoHabilitado(itens: ItemMenu[], atual: number, passo: 1 | -1): number {
  const total = itens.length;
  for (let i = 1; i <= total; i++) {
    const indice = (((atual + passo * i) % total) + total) % total;
    if (!itens[indice]?.desabilitado) return indice;
  }
  return -1;
}

/** Menu de contexto aberto no ponto (x, y) da janela. */
export function MenuContexto({
  x,
  y,
  itens,
  aoFechar,
}: {
  x: number;
  y: number;
  itens: ItemMenu[];
  aoFechar: () => void;
}) {
  const menuRef = useRef<HTMLDivElement | null>(null);
  const itensRef = useRef<(HTMLButtonElement | null)[]>([]);

  // Depois de montar: mede o menu, posiciona sem sair da janela e foca o
  // primeiro item habilitado. Ao desmontar, devolve o foco a quem o tinha.
  useLayoutEffect(() => {
    const menu = menuRef.current;
    const anterior = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    if (menu) {
      const caixa = menu.getBoundingClientRect();
      const posicao = posicionarMenu(
        { x, y, largura: 0, altura: 0 },
        { largura: caixa.width, altura: caixa.height },
        { largura: window.innerWidth, altura: window.innerHeight },
      );
      menu.style.left = `${posicao.x}px`;
      menu.style.top = `${posicao.y}px`;
      menu.style.visibility = "visible";
    }
    const itensAtuais = itensRef.current;
    const primeiro = proximoHabilitado(itens, -1, 1);
    if (primeiro >= 0) itensAtuais[primeiro]?.focus({ preventScroll: true });
    else menu?.focus({ preventScroll: true });
    return () => {
      const foco = document.activeElement;
      const focoNoMenu = foco === document.body || (menu !== null && foco !== null && menu.contains(foco));
      if (focoNoMenu && anterior?.isConnected) anterior.focus({ preventScroll: true });
    };
    // Só reage à abertura e ao ponto; os itens não reposicionam o menu.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [x, y]);

  // Clique fora do menu e perda de foco da janela fecham o menu.
  useEffect(() => {
    function aoPressionar(evento: MouseEvent) {
      const alvo = evento.target;
      if (alvo instanceof Node && menuRef.current?.contains(alvo)) return;
      aoFechar();
    }
    function aoPerderFoco() {
      aoFechar();
    }
    document.addEventListener("mousedown", aoPressionar, true);
    window.addEventListener("blur", aoPerderFoco);
    return () => {
      document.removeEventListener("mousedown", aoPressionar, true);
      window.removeEventListener("blur", aoPerderFoco);
    };
  }, [aoFechar]);

  /** Fecha o menu e então executa a ação do item. */
  function executar(indice: number) {
    const item = itens[indice];
    if (!item || item.desabilitado) return;
    aoFechar();
    item.acao();
  }

  function aoTeclar(evento: KeyboardEvent<HTMLDivElement>) {
    const atual = itensRef.current.findIndex((el) => el !== null && el === document.activeElement);
    if (evento.key === "ArrowDown" || evento.key === "ArrowUp") {
      evento.preventDefault();
      const proximo = proximoHabilitado(itens, atual, evento.key === "ArrowDown" ? 1 : -1);
      if (proximo >= 0) itensRef.current[proximo]?.focus({ preventScroll: true });
    } else if (evento.key === "Enter") {
      evento.preventDefault();
      if (atual >= 0) executar(atual);
    } else if (evento.key === "Escape") {
      evento.preventDefault();
      evento.stopPropagation();
      aoFechar();
    } else if (evento.key === "Tab") {
      evento.preventDefault();
      aoFechar();
    }
  }

  return createPortal(
    <div
      ref={menuRef}
      className="menu-contexto"
      role="menu"
      tabIndex={-1}
      style={{ left: x, top: y, visibility: "hidden" }}
      onKeyDown={aoTeclar}
      onContextMenu={(e) => e.preventDefault()}
    >
      {itens.map((item, indice) => {
        const Icone = item.icone;
        const classes = item.perigo ? "menu-contexto-item menu-contexto-perigo" : "menu-contexto-item";
        return (
          <Fragment key={item.id}>
            {item.separadorAntes && indice > 0 && <div className="menu-contexto-separador" role="separator" />}
            <button
              ref={(elemento) => {
                itensRef.current[indice] = elemento;
              }}
              type="button"
              role="menuitem"
              tabIndex={-1}
              className={classes}
              aria-disabled={item.desabilitado ? true : undefined}
              onClick={() => executar(indice)}
            >
              {Icone ? <Icone aria-hidden /> : <span className="menu-contexto-sem-icone" />}
              <span className="menu-contexto-rotulo">{item.rotulo}</span>
              {item.atalho && <span className="menu-contexto-atalho">{item.atalho}</span>}
            </button>
          </Fragment>
        );
      })}
    </div>,
    document.body,
  );
}
