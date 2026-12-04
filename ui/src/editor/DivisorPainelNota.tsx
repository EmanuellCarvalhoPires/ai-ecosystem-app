import { useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import {
  LARGURA_MAXIMA_PAINEL_NOTA,
  LARGURA_MINIMA_PAINEL_NOTA,
  LARGURA_PADRAO_PAINEL_NOTA,
  PASSO_TECLADO_PAINEL_NOTA,
  limitarLarguraPainelNota,
} from "./larguraPainelNota";

/**
 * Alça na borda esquerda da coluna lateral da nota (AIE-91): arrasta com o mouse, setas esquerda e
 * direita ajustam, Home e End vão ao mínimo e ao máximo, duplo clique volta ao padrão.
 */
export function DivisorPainelNota({
  largura,
  aoMudar,
  aoConfirmar,
}: {
  largura: number;
  /** Chamado a cada passo do arrasto, para a coluna acompanhar o ponteiro. */
  aoMudar: (px: number) => void;
  /** Chamado quando a largura é definitiva (soltou o mouse, tecla, duplo clique). */
  aoConfirmar: (px: number) => void;
}) {
  const inicio = useRef<{ x: number; largura: number; atual: number } | null>(null);
  const [arrastando, setArrastando] = useState(false);

  function aoPressionar(evento: PointerEvent<HTMLDivElement>) {
    if (evento.button !== 0) return;
    evento.preventDefault();
    evento.currentTarget.setPointerCapture(evento.pointerId);
    inicio.current = { x: evento.clientX, largura, atual: largura };
    setArrastando(true);
  }

  function aoMover(evento: PointerEvent<HTMLDivElement>) {
    const ini = inicio.current;
    if (ini === null) return;
    // A coluna fica à direita: arrastar para a esquerda a alarga.
    const nova = limitarLarguraPainelNota(ini.largura - (evento.clientX - ini.x));
    ini.atual = nova;
    aoMudar(nova);
  }

  function aoSoltar(evento: PointerEvent<HTMLDivElement>) {
    const ini = inicio.current;
    if (ini === null) return;
    if (evento.currentTarget.hasPointerCapture(evento.pointerId)) {
      evento.currentTarget.releasePointerCapture(evento.pointerId);
    }
    inicio.current = null;
    setArrastando(false);
    aoConfirmar(ini.atual);
  }

  function definir(px: number) {
    const nova = limitarLarguraPainelNota(px);
    aoMudar(nova);
    aoConfirmar(nova);
  }

  function aoTeclar(evento: KeyboardEvent<HTMLDivElement>) {
    switch (evento.key) {
      case "ArrowLeft":
        evento.preventDefault();
        definir(largura + PASSO_TECLADO_PAINEL_NOTA);
        break;
      case "ArrowRight":
        evento.preventDefault();
        definir(largura - PASSO_TECLADO_PAINEL_NOTA);
        break;
      case "Home":
        evento.preventDefault();
        definir(LARGURA_MINIMA_PAINEL_NOTA);
        break;
      case "End":
        evento.preventDefault();
        definir(LARGURA_MAXIMA_PAINEL_NOTA);
        break;
      default:
    }
  }

  return (
    <div
      className={arrastando ? "divisor-painel-nota divisor-painel-nota-ativo" : "divisor-painel-nota"}
      role="separator"
      aria-orientation="vertical"
      aria-label="Redimensionar a coluna lateral da nota"
      aria-valuenow={largura}
      aria-valuemin={LARGURA_MINIMA_PAINEL_NOTA}
      aria-valuemax={LARGURA_MAXIMA_PAINEL_NOTA}
      title="Arraste para redimensionar; duplo clique restaura o padrão"
      tabIndex={0}
      onPointerDown={aoPressionar}
      onPointerMove={aoMover}
      onPointerUp={aoSoltar}
      onPointerCancel={aoSoltar}
      onDoubleClick={() => definir(LARGURA_PADRAO_PAINEL_NOTA)}
      onKeyDown={aoTeclar}
    />
  );
}
