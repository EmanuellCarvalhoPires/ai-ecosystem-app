// Menu suspenso da barra de edição. O menu é desenhado num portal em
// `document.body` (position: fixed) para não ser cortado pelo overflow-x da barra.
import { Fragment, useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { createPortal } from "react-dom";
import { ChevronDown, type LucideIcon } from "lucide-react";
import { indicePorInicial, proximoIndice, type TeclaMenu } from "./navegacaoMenu";
import { posicionarMenu } from "./posicionar";

/** Um item do menu. */
export interface ItemMenu {
  id: string;
  rotulo: string;
  icone?: LucideIcon;
  /** Texto do atalho de teclado, mostrado à direita (ex.: "Ctrl+B"). */
  atalho?: string;
  desabilitado?: boolean;
  /** Desenha uma linha separadora acima do item. */
  separadorAntes?: boolean;
}

/**
 * Coloca um elemento `position: fixed` junto da âncora (abaixo, ou acima se não
 * couber), sem sair da janela. Mexe só em `left`/`top` do elemento.
 */
export function posicionarJuntoDaAncora(popup: HTMLElement, ancora: HTMLElement): void {
  const caixa = ancora.getBoundingClientRect();
  const { x, y } = posicionarMenu(
    { x: caixa.left, y: caixa.top, largura: caixa.width, altura: caixa.height },
    { largura: popup.offsetWidth, altura: popup.offsetHeight },
    { largura: window.innerWidth, altura: window.innerHeight },
  );
  popup.style.left = `${x}px`;
  popup.style.top = `${y}px`;
}

/**
 * Estado e comportamento comuns dos popups ancorados (menu e paleta): aberto ou
 * fechado, posição junto da âncora e fechamento por clique fora, rolagem ou
 * redimensionamento da janela. Quem usa liga `ancoraRef` ao elemento âncora e
 * `montarPopup` ao `ref` do popup (função estável: posiciona uma vez ao montar).
 */
export function usePopupAncorado() {
  const [aberto, setAberto] = useState(false);
  const ancoraRef = useRef<HTMLElement | null>(null);
  const popupRef = useRef<HTMLDivElement | null>(null);

  const montarPopup = useCallback((elemento: HTMLDivElement | null) => {
    popupRef.current = elemento;
    if (elemento && ancoraRef.current) posicionarJuntoDaAncora(elemento, ancoraRef.current);
  }, []);

  useEffect(() => {
    if (!aberto) return;
    const aoPressionar = (evento: MouseEvent) => {
      const alvo = evento.target;
      if (!(alvo instanceof Node)) return;
      if (popupRef.current?.contains(alvo) || ancoraRef.current?.contains(alvo)) return;
      setAberto(false);
    };
    const aoRolar = (evento: Event) => {
      // Rolar o conteúdo do próprio popup não o fecha.
      if (evento.target instanceof Node && popupRef.current?.contains(evento.target)) return;
      setAberto(false);
    };
    const aoRedimensionar = () => setAberto(false);
    document.addEventListener("mousedown", aoPressionar, true);
    window.addEventListener("scroll", aoRolar, true);
    window.addEventListener("resize", aoRedimensionar);
    return () => {
      document.removeEventListener("mousedown", aoPressionar, true);
      window.removeEventListener("scroll", aoRolar, true);
      window.removeEventListener("resize", aoRedimensionar);
    };
  }, [aberto]);

  return { aberto, setAberto, ancoraRef, popupRef, montarPopup };
}

/** Botão da barra que abre um menu de itens. */
export function MenuSuspenso({
  rotulo,
  icone: Icone,
  itens,
  aoEscolher,
  desabilitado,
  titulo,
}: {
  rotulo: string;
  icone: LucideIcon;
  itens: ItemMenu[];
  aoEscolher: (id: string) => void;
  desabilitado?: boolean;
  titulo?: string;
}) {
  const { aberto, setAberto, ancoraRef, popupRef, montarPopup } = usePopupAncorado();
  const botaoRef = useRef<HTMLButtonElement | null>(null);
  const itensRef = useRef<(HTMLButtonElement | null)[]>([]);

  const desabilitados = useMemo(() => {
    const conjunto = new Set<number>();
    itens.forEach((item, indice) => {
      if (item.desabilitado) conjunto.add(indice);
    });
    return conjunto;
  }, [itens]);

  // Ao abrir, o foco vai ao primeiro item habilitado.
  useEffect(() => {
    if (!aberto) return;
    const primeiro = proximoIndice(-1, itens.length, "Home", desabilitados);
    if (primeiro >= 0) itensRef.current[primeiro]?.focus({ preventScroll: true });
    else popupRef.current?.focus({ preventScroll: true });
    // Só reage à abertura; mudanças de itens com o menu aberto não movem o foco.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [aberto]);

  function fechar(devolverFoco: boolean) {
    setAberto(false);
    if (devolverFoco) botaoRef.current?.focus();
  }

  function escolher(indice: number) {
    const item = itens[indice];
    if (!item || item.desabilitado) return;
    setAberto(false);
    aoEscolher(item.id);
  }

  function aoTeclarBotao(evento: KeyboardEvent<HTMLButtonElement>) {
    if (evento.key === "ArrowDown" && !aberto) {
      evento.preventDefault();
      setAberto(true);
    }
  }

  function aoTeclarMenu(evento: KeyboardEvent<HTMLDivElement>) {
    const { key } = evento;
    if (key === "Escape") {
      evento.preventDefault();
      evento.stopPropagation();
      fechar(true);
    } else if (key === "Tab") {
      fechar(false);
    } else if (key === "ArrowDown" || key === "ArrowUp" || key === "Home" || key === "End") {
      evento.preventDefault();
      const atual = itensRef.current.findIndex((el) => el !== null && el === document.activeElement);
      const proximo = proximoIndice(atual, itens.length, key as TeclaMenu, desabilitados);
      if (proximo >= 0) itensRef.current[proximo]?.focus({ preventScroll: true });
    } else if (key.length === 1 && key !== " " && !evento.ctrlKey && !evento.metaKey && !evento.altKey) {
      const atual = itensRef.current.findIndex((el) => el !== null && el === document.activeElement);
      const achado = indicePorInicial(
        itens.map((item) => item.rotulo),
        key,
        atual,
      );
      if (achado >= 0 && !desabilitados.has(achado)) {
        evento.preventDefault();
        itensRef.current[achado]?.focus({ preventScroll: true });
      }
    }
    // Enter e Espaço escolhem pelo clique nativo do botão do item.
  }

  return (
    <>
      <button
        ref={(elemento) => {
          botaoRef.current = elemento;
          ancoraRef.current = elemento;
        }}
        type="button"
        className="botao-edicao botao-menu"
        aria-label={rotulo}
        title={titulo ?? rotulo}
        aria-haspopup="menu"
        aria-expanded={aberto}
        disabled={desabilitado}
        onMouseDown={(e) => e.preventDefault()}
        onClick={() => setAberto((atual) => !atual)}
        onKeyDown={aoTeclarBotao}
      >
        <Icone aria-hidden />
        <ChevronDown className="botao-menu-seta" aria-hidden />
      </button>
      {aberto &&
        createPortal(
          <div
            ref={montarPopup}
            className="menu-suspenso"
            role="menu"
            aria-label={rotulo}
            tabIndex={-1}
            onKeyDown={aoTeclarMenu}
          >
            {itens.map((item, indice) => {
              const IconeItem = item.icone;
              return (
                <Fragment key={item.id}>
                  {item.separadorAntes && indice > 0 && (
                    <div className="menu-suspenso-separador" role="separator" />
                  )}
                  <button
                    ref={(elemento) => {
                      itensRef.current[indice] = elemento;
                    }}
                    type="button"
                    role="menuitem"
                    tabIndex={-1}
                    className="menu-suspenso-item"
                    aria-disabled={item.desabilitado ? true : undefined}
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={() => escolher(indice)}
                  >
                    {IconeItem ? <IconeItem aria-hidden /> : <span className="menu-suspenso-sem-icone" />}
                    <span className="menu-suspenso-rotulo">{item.rotulo}</span>
                    {item.atalho && <span className="menu-suspenso-atalho">{item.atalho}</span>}
                  </button>
                </Fragment>
              );
            })}
          </div>,
          document.body,
        )}
    </>
  );
}
