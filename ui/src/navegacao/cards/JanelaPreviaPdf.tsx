// Modal de prévia visual em PDF (AIE-70): exibe o PDF gerado em memória no visualizador embutido
// do WebView2 sem gravar nada em disco e revoga a URL do Blob ao fechar.
import { useEffect, useId, useMemo } from "react";
import { FileText, X } from "lucide-react";
import { Modal } from "../../componentes/Modal";
import { frasePrevia } from "../../editor/variaveisNota";

export function JanelaPreviaPdf({
  nomeNota,
  bytes,
  trocadas,
  mantidas,
  aoFechar,
}: {
  nomeNota: string;
  bytes: number[];
  trocadas: number;
  mantidas: number;
  aoFechar: () => void;
}) {
  const idTitulo = useId();
  const url = useMemo(() => {
    const blob = new Blob([new Uint8Array(bytes)], { type: "application/pdf" });
    return URL.createObjectURL(blob);
  }, [bytes]);

  useEffect(() => () => URL.revokeObjectURL(url), [url]);

  const total = trocadas + mantidas;
  const subtitulo =
    total > 0
      ? `${frasePrevia(trocadas, mantidas)} Nada foi gravado no disco.`
      : "Prévia visual em PDF. Nada foi gravado no disco.";

  return (
    <Modal idTitulo={idTitulo} aoFechar={aoFechar} classeModal="modal-previa-pdf">
      <div className="previa-pdf-cabecalho">
        <div className="modal-painel-nota-topo">
          <h2 id={idTitulo} className="titulo-com-icone">
            <FileText className="icone-md" strokeWidth={1.75} aria-hidden />
            Prévia em PDF — {nomeNota}
          </h2>
          <p className="descricao">{subtitulo}</p>
        </div>
        <button type="button" className="botao" data-foco-inicial onClick={aoFechar}>
          <X className="icone-sm" strokeWidth={1.75} aria-hidden />
          Fechar
        </button>
      </div>
      <iframe className="previa-pdf-quadro" src={url} title={`Prévia em PDF de ${nomeNota}`} />
    </Modal>
  );
}
