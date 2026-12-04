import {
  useEffect,
  useRef,
  useState,
  type PointerEvent,
  type RefObject,
  type WheelEvent,
} from "react";
import {
  calcularPolegar,
  deslocamentoDaRoda,
  rolagemDaPagina,
  rolagemDoArraste,
  type MedidasRolagem,
} from "./rolagem";

export interface PropsBarraRolagem {
  /** Área que rola. A barra nativa dela fica escondida no CSS. */
  alvoRef: RefObject<HTMLElement | null>;
  eixo: "x" | "y";
}

/**
 * Barra de rolagem discreta do quadro (AIE-66). Fica por cima da área, sem ocupar espaço, e só
 * aparece com o mouse na faixa dela ou durante o arraste (CSS na seção AIE-66 de kanban.css).
 * É só um apoio para o mouse: roda, toque e teclado continuam na rolagem nativa da área.
 *
 * Existe porque a barra nativa do Chromium não aceita transição, e o esmaecimento é parte do pedido.
 */
export function BarraRolagem({ alvoRef, eixo }: PropsBarraRolagem) {
  const trilhoRef = useRef<HTMLDivElement>(null);
  const polegarRef = useRef<HTMLDivElement>(null);
  const arrasteRef = useRef<{ ponteiro: number; inicio: number; rolagem: number } | null>(null);
  const [arrastando, setArrastando] = useState(false);
  const horizontal = eixo === "x";

  function medir(alvo: HTMLElement, trilho: HTMLElement): MedidasRolagem {
    return horizontal
      ? { visivel: alvo.clientWidth, total: alvo.scrollWidth, trilho: trilho.clientWidth }
      : { visivel: alvo.clientHeight, total: alvo.scrollHeight, trilho: trilho.clientHeight };
  }

  function lerRolagem(alvo: HTMLElement): number {
    return horizontal ? alvo.scrollLeft : alvo.scrollTop;
  }

  function rolarPara(alvo: HTMLElement, valor: number) {
    if (horizontal) alvo.scrollLeft = valor;
    else alvo.scrollTop = valor;
  }

  // O polegar é posicionado direto no DOM: a rolagem não deve renderizar o quadro de novo.
  useEffect(() => {
    const alvo = alvoRef.current;
    const trilho = trilhoRef.current;
    const polegar = polegarRef.current;
    if (!alvo || !trilho || !polegar) return;

    const atualizar = () => {
      const medidas: MedidasRolagem =
        eixo === "x"
          ? { visivel: alvo.clientWidth, total: alvo.scrollWidth, trilho: trilho.clientWidth }
          : { visivel: alvo.clientHeight, total: alvo.scrollHeight, trilho: trilho.clientHeight };
      const calculado = calcularPolegar(medidas, eixo === "x" ? alvo.scrollLeft : alvo.scrollTop);
      trilho.dataset.rolavel = String(calculado !== null);
      if (!calculado) return;
      if (eixo === "x") {
        polegar.style.width = `${calculado.tamanho}px`;
        polegar.style.transform = `translateX(${calculado.posicao}px)`;
      } else {
        polegar.style.height = `${calculado.tamanho}px`;
        polegar.style.transform = `translateY(${calculado.posicao}px)`;
      }
    };

    let quadroAgendado = 0;
    const agendar = () => {
      if (quadroAgendado) return;
      quadroAgendado = window.requestAnimationFrame(() => {
        quadroAgendado = 0;
        atualizar();
      });
    };

    // O tamanho do conteúdo muda sem a área mudar: observa a área, os filhos e o que entra ou sai.
    const tamanhos = new ResizeObserver(agendar);
    const observarTamanhos = () => {
      tamanhos.observe(alvo);
      for (const filho of alvo.children) tamanhos.observe(filho);
    };
    const mudancas = new MutationObserver(() => {
      observarTamanhos();
      agendar();
    });

    observarTamanhos();
    mudancas.observe(alvo, {
      childList: true,
      subtree: true,
      characterData: true,
      attributes: true,
      attributeFilter: ["class", "style", "hidden"],
    });
    alvo.addEventListener("scroll", atualizar, { passive: true });
    atualizar();

    return () => {
      alvo.removeEventListener("scroll", atualizar);
      tamanhos.disconnect();
      mudancas.disconnect();
      if (quadroAgendado) window.cancelAnimationFrame(quadroAgendado);
    };
  }, [alvoRef, eixo]);

  function aoPressionar(e: PointerEvent<HTMLDivElement>) {
    const alvo = alvoRef.current;
    const trilho = trilhoRef.current;
    if (!alvo || !trilho || e.button !== 0) return;
    const ponto = horizontal ? e.clientX : e.clientY;

    if (e.target !== polegarRef.current) {
      const caixa = trilho.getBoundingClientRect();
      const noTrilho = ponto - (horizontal ? caixa.left : caixa.top);
      rolarPara(alvo, rolagemDaPagina(medir(alvo, trilho), lerRolagem(alvo), noTrilho));
      return;
    }

    // A captura mantém o arraste mesmo com o ponteiro fora da faixa ou da janela.
    trilho.setPointerCapture(e.pointerId);
    arrasteRef.current = { ponteiro: e.pointerId, inicio: ponto, rolagem: lerRolagem(alvo) };
    setArrastando(true);
  }

  function aoMover(e: PointerEvent<HTMLDivElement>) {
    const alvo = alvoRef.current;
    const trilho = trilhoRef.current;
    const arraste = arrasteRef.current;
    if (!alvo || !trilho || !arraste || arraste.ponteiro !== e.pointerId) return;
    const deslocamento = (horizontal ? e.clientX : e.clientY) - arraste.inicio;
    rolarPara(alvo, rolagemDoArraste(medir(alvo, trilho), arraste.rolagem, deslocamento));
  }

  function aoSoltar(e: PointerEvent<HTMLDivElement>) {
    if (arrasteRef.current?.ponteiro !== e.pointerId) return;
    arrasteRef.current = null;
    setArrastando(false);
  }

  // A barra fica por cima da área: sem isto, a roda do mouse sobre a faixa não rolaria nada.
  function aoGirarRoda(e: WheelEvent<HTMLDivElement>) {
    const alvo = alvoRef.current;
    if (!alvo) return;
    const visivel = horizontal ? alvo.clientWidth : alvo.clientHeight;
    const passo = deslocamentoDaRoda(eixo, e, visivel);
    if (passo !== 0) rolarPara(alvo, lerRolagem(alvo) + passo);
  }

  return (
    <div
      ref={trilhoRef}
      className={`ai-kanban-rolagem is-eixo-${eixo} ${arrastando ? "is-arrastando" : ""}`}
      aria-hidden="true"
      // Como na barra nativa, clicar nela não tira o foco do campo em edição.
      onMouseDown={(e) => e.preventDefault()}
      onClick={(e) => e.stopPropagation()}
      onPointerDown={aoPressionar}
      onPointerMove={aoMover}
      onPointerUp={aoSoltar}
      onPointerCancel={aoSoltar}
      onLostPointerCapture={aoSoltar}
      onWheel={aoGirarRoda}
    >
      <div ref={polegarRef} className="ai-kanban-rolagem-polegar" />
    </div>
  );
}
