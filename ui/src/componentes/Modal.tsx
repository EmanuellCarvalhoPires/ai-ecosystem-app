import { useEffect, useRef, type CSSProperties, type MouseEvent, type ReactNode } from "react";
import { SELETOR_FOCAVEL, atalhoGlobalBloqueado, destinoDoTab } from "./modalFoco";

/** Propriedades do modal genérico. */
export interface PropsModal {
  children: ReactNode;
  /** Chamado ao apertar Esc (se `aoEsc` não for passado) e ao clicar no fundo (se `fecharNoFundo`). */
  aoFechar: () => void;
  /** Substitui o que Esc faz (ex.: só focar um botão, ou recusar em vez de fechar). */
  aoEsc?: () => void;
  /** Id do título (`aria-labelledby`). Use este ou `rotulo`. */
  idTitulo?: string;
  /** Nome acessível quando não há título visível. */
  rotulo?: string;
  /** Id do texto que descreve o modal (`aria-describedby`). */
  idDescricao?: string;
  /** `alertdialog` para confirmações que exigem resposta. */
  papel?: "dialog" | "alertdialog";
  /** Clicar no fundo escuro fecha (padrão: não; só para janelas de busca e consulta). */
  fecharNoFundo?: boolean;
  /** Ancora a janela no alto da tela (busca e paleta). */
  topo?: boolean;
  /** `dialogo` fica acima de outros modais (confirmações). */
  nivel?: "modal" | "dialogo";
  /** Classes extras da janela (ex.: `modal-busca-nota`). */
  classeModal?: string;
  /** Estilos inline extras aplicados na janela `.modal` (ex.: largura customizada). */
  estiloModal?: CSSProperties;
  /** Janelas de busca: deixa Ctrl+O e Ctrl+P trocarem uma pela outra. */
  permitirPaletas?: boolean;
  /** Seletor do elemento que recebe o foco ao abrir (padrão: `[data-foco-inicial]`, depois o primeiro focável). */
  focoInicial?: string;
  /** Devolve o foco a quem o tinha ao fechar (padrão: sim). */
  devolverFoco?: boolean;
}

/** Pilha dos modais abertos: só o do topo reage ao teclado. */
const pilha: symbol[] = [];

function focaveisDe(raiz: HTMLElement): HTMLElement[] {
  return Array.from(raiz.querySelectorAll<HTMLElement>(SELETOR_FOCAVEL)).filter(
    (el) => !el.hasAttribute("hidden") && el.getClientRects().length > 0,
  );
}

/**
 * Janela modal acessível: `role="dialog"` com `aria-modal`, foco inicial, foco preso, Esc fecha,
 * devolve o foco ao fechar e impede que Tab e os atalhos da casca (Ctrl+W, Ctrl+Tab...) ajam por trás.
 * Todos os modais do app usam este componente.
 */
export function Modal({
  children,
  aoFechar,
  aoEsc,
  idTitulo,
  rotulo,
  idDescricao,
  papel = "dialog",
  fecharNoFundo = false,
  topo = false,
  nivel = "modal",
  classeModal,
  estiloModal,
  permitirPaletas = false,
  focoInicial = "[data-foco-inicial]",
  devolverFoco = true,
}: PropsModal) {
  const raiz = useRef<HTMLDivElement>(null);
  const pressionouNoFundo = useRef(false);
  // Os callbacks mudam a cada render; o efeito de teclado fica estável e lê sempre o último.
  const aoFecharRef = useRef(aoFechar);
  const aoEscRef = useRef(aoEsc);
  aoFecharRef.current = aoFechar;
  aoEscRef.current = aoEsc;

  useEffect(() => {
    const id = Symbol("modal");
    pilha.push(id);
    const anterior = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const janela = raiz.current;

    if (janela) {
      const preferido = focoInicial ? janela.querySelector<HTMLElement>(focoInicial) : null;
      if (preferido) {
        preferido.focus();
      } else if (!janela.contains(document.activeElement)) {
        (focaveisDe(janela)[0] ?? janela).focus();
      }
    }

    function aoTeclar(e: KeyboardEvent) {
      if (pilha[pilha.length - 1] !== id) return;
      if (atalhoGlobalBloqueado(e, permitirPaletas)) {
        e.preventDefault();
        e.stopPropagation();
        return;
      }
      if (e.key === "Escape") {
        if (e.isComposing) return;
        e.preventDefault();
        e.stopPropagation();
        (aoEscRef.current ?? aoFecharRef.current)();
        return;
      }
      if (e.key !== "Tab" || e.ctrlKey || e.altKey || e.metaKey || !raiz.current) return;
      const focaveis = focaveisDe(raiz.current);
      const atual = focaveis.indexOf(document.activeElement as HTMLElement);
      const destino = destinoDoTab(focaveis.length, atual, e.shiftKey);
      if (destino === null) return;
      e.preventDefault();
      (focaveis[destino] ?? raiz.current).focus();
    }

    document.addEventListener("keydown", aoTeclar, true);
    return () => {
      document.removeEventListener("keydown", aoTeclar, true);
      const posicao = pilha.indexOf(id);
      if (posicao >= 0) pilha.splice(posicao, 1);
      if (devolverFoco && anterior && anterior.isConnected) anterior.focus();
    };
  }, [permitirPaletas, focoInicial, devolverFoco]);

  function aoPressionarFundo(e: MouseEvent<HTMLDivElement>) {
    pressionouNoFundo.current = e.target === e.currentTarget;
  }

  function aoClicarFundo(e: MouseEvent<HTMLDivElement>) {
    // Selecionar texto num campo e soltar fora não conta como clique no fundo.
    if (fecharNoFundo && pressionouNoFundo.current && e.target === e.currentTarget) aoFechar();
    pressionouNoFundo.current = false;
  }

  const classesFundo = ["fundo-modal"];
  if (topo) classesFundo.push("fundo-modal-topo");
  if (nivel === "dialogo") classesFundo.push("fundo-modal-dialogo");

  return (
    <div className={classesFundo.join(" ")} onMouseDown={aoPressionarFundo} onClick={aoClicarFundo}>
      <div
        ref={raiz}
        className={classeModal ? `modal ${classeModal}` : "modal"}
        style={estiloModal}
        role={papel}
        aria-modal="true"
        aria-labelledby={idTitulo}
        aria-label={idTitulo ? undefined : rotulo}
        aria-describedby={idDescricao}
        tabIndex={-1}
      >
        {children}
      </div>
    </div>
  );
}
