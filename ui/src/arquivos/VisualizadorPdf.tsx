// Visualizador de .pdf: o visualizador embutido do WebView2 numa URL de Blob, com
// a alternativa "Ver só o texto". Só leitura.
import { useCallback, useState } from "react";
import { FileType } from "lucide-react";
import { pdfTexto } from "./apiArquivos";
import { nomeDoArquivo } from "./grade";
import { CabecalhoArquivo, Carregando, ErroCarga, FaixaSomenteLeitura } from "./PartesVisualizador";
import { useCarga, useUrlBlob } from "./useCarga";
import type { PropsVisualizador } from "./visualizadores";

/** Páginas do PDF como texto. */
function PaginasPdf({ caminho }: { caminho: string }) {
  const carregar = useCallback(() => pdfTexto(caminho), [caminho]);
  const { estado, tentarDeNovo } = useCarga(caminho, carregar);
  if (estado.situacao === "carregando") return <Carregando />;
  if (estado.situacao === "erro") return <ErroCarga mensagem={estado.mensagem} aoTentarDeNovo={tentarDeNovo} />;
  return (
    <div className="paginas-pdf">
      {estado.valor.map((texto, indice) => (
        <section key={indice} className="pagina-pdf">
          <h3>Página {indice + 1}</h3>
          {texto.trim() === "" ? (
            <p className="legenda">Página sem texto extraível.</p>
          ) : (
            <p className="texto-pagina-pdf">{texto}</p>
          )}
        </section>
      ))}
    </div>
  );
}

export function VisualizadorPdf({ caminho }: PropsVisualizador) {
  const { estado, tentarDeNovo } = useUrlBlob(caminho, "application/pdf");
  // Modo escolhido, junto do arquivo a que pertence (trocar de arquivo volta ao PDF).
  const [modo, setModo] = useState<{ caminho: string; soTexto: boolean }>({ caminho, soTexto: false });
  const soTexto = modo.caminho === caminho && modo.soTexto;

  return (
    <div className="visualizador-arquivo">
      <CabecalhoArquivo caminho={caminho} icone={<FileType aria-hidden />} />
      <FaixaSomenteLeitura />
      <div className="barra-visualizador">
        <button type="button" className="botao" onClick={() => setModo({ caminho, soTexto: !soTexto })}>
          {soTexto ? "Ver o PDF" : "Ver só o texto"}
        </button>
      </div>
      {soTexto ? (
        <div className="corpo-arquivo">
          <PaginasPdf caminho={caminho} />
        </div>
      ) : (
        <>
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
          {estado.situacao === "pronto" && (
            <iframe className="quadro-pdf" src={estado.valor} title={`PDF ${nomeDoArquivo(caminho)}`} />
          )}
        </>
      )}
    </div>
  );
}
