// Visualizador de imagens (png, jpg, gif, webp, svg, bmp): sempre como <img> numa
// URL de Blob (o SVG nunca entra no DOM, para não executar scripts). Só leitura.
import { useState, type KeyboardEvent, type WheelEvent } from "react";
import { Image, ZoomIn, ZoomOut } from "lucide-react";
import { nomeDoArquivo, tipoMimeImagem } from "./grade";
import { CabecalhoArquivo, Carregando, ErroCarga } from "./PartesVisualizador";
import { useUrlBlob } from "./useCarga";
import type { PropsVisualizador } from "./visualizadores";

const ZOOM_MINIMO_PCT = 25;
const ZOOM_MAXIMO_PCT = 400;
const PASSO_ZOOM_PCT = 25;

/** Imagem já carregada, com o zoom e o tamanho natural; a chave por URL zera o estado ao trocar de arquivo. */
function ImagemCarregada({ url, nome }: { url: string; nome: string }) {
  const [ajustar, setAjustar] = useState(true);
  const [zoomPct, setZoomPct] = useState(100);
  const [natural, setNatural] = useState<{ largura: number; altura: number } | null>(null);

  function mudarZoom(novo: number) {
    const limitado = Math.max(ZOOM_MINIMO_PCT, Math.min(ZOOM_MAXIMO_PCT, novo));
    setAjustar(false);
    setZoomPct(limitado);
  }

  function aoTeclar(e: KeyboardEvent<HTMLDivElement>) {
    if (e.key === "+" || e.key === "=") {
      e.preventDefault();
      mudarZoom(zoomPct + PASSO_ZOOM_PCT);
    } else if (e.key === "-") {
      e.preventDefault();
      mudarZoom(zoomPct - PASSO_ZOOM_PCT);
    } else if (e.key === "0") {
      e.preventDefault();
      setAjustar(false);
      setZoomPct(100);
    }
  }

  function aoRolar(e: WheelEvent<HTMLDivElement>) {
    if (!e.ctrlKey) return;
    e.preventDefault();
    mudarZoom(zoomPct + (e.deltaY < 0 ? PASSO_ZOOM_PCT : -PASSO_ZOOM_PCT));
  }

  const larguraExibida =
    !ajustar && natural !== null ? Math.round((natural.largura * zoomPct) / 100) : undefined;

  return (
    <>
      <div className="barra-visualizador" role="toolbar" aria-label="Zoom da imagem">
        <button
          type="button"
          className="botao"
          aria-label="Diminuir zoom"
          title="Diminuir zoom (-)"
          onClick={() => mudarZoom(zoomPct - PASSO_ZOOM_PCT)}
        >
          <ZoomOut aria-hidden className="icone-sm" />
        </button>
        <span className="legenda imagem-zoom-pct" aria-live="polite">
          {ajustar ? "Ajustada" : `${zoomPct}%`}
        </span>
        <button
          type="button"
          className="botao"
          aria-label="Aumentar zoom"
          title="Aumentar zoom (+)"
          onClick={() => mudarZoom(zoomPct + PASSO_ZOOM_PCT)}
        >
          <ZoomIn aria-hidden className="icone-sm" />
        </button>
        <button type="button" className="botao" aria-pressed={ajustar} onClick={() => setAjustar(true)}>
          Ajustar à tela
        </button>
        <button
          type="button"
          className="botao"
          aria-pressed={!ajustar && zoomPct === 100}
          onClick={() => {
            setAjustar(false);
            setZoomPct(100);
          }}
        >
          Tamanho real
        </button>
        {natural !== null && (
          <span className="legenda">
            {natural.largura} x {natural.altura}
          </span>
        )}
      </div>
      <div
        className="corpo-arquivo corpo-imagem"
        tabIndex={0}
        aria-label={`Imagem ${nome}; use + e - para ajustar o zoom e as setas para rolar`}
        onKeyDown={aoTeclar}
        onWheel={aoRolar}
      >
        <img
          className={ajustar ? "imagem-arquivo imagem-ajustada" : "imagem-arquivo"}
          src={url}
          alt={nome}
          style={larguraExibida !== undefined ? { width: `${larguraExibida}px` } : undefined}
          onLoad={(evento) =>
            setNatural({
              largura: evento.currentTarget.naturalWidth,
              altura: evento.currentTarget.naturalHeight,
            })
          }
        />
      </div>
    </>
  );
}

export function VisualizadorImagem({ caminho }: PropsVisualizador) {
  const { estado, tentarDeNovo } = useUrlBlob(caminho, tipoMimeImagem(caminho));
  const nome = nomeDoArquivo(caminho);

  return (
    <div className="visualizador-arquivo">
      <CabecalhoArquivo caminho={caminho} icone={<Image aria-hidden />} somenteLeitura />
      {estado.situacao === "carregando" && (
        <div className="corpo-arquivo">
          <Carregando />
        </div>
      )}
      {estado.situacao === "erro" && (
        <div className="corpo-arquivo">
          <ErroCarga mensagem={estado.mensagem} aoTentarDeNovo={tentarDeNovo} />
        </div>
      )}
      {estado.situacao === "pronto" && <ImagemCarregada key={estado.valor} url={estado.valor} nome={nome} />}
    </div>
  );
}
