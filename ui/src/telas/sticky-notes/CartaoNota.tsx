// Cartão de uma nota no mural: título (abre a nota), menu ⋯, prévia Markdown, progresso das
// tarefas e rodapé com a hora da edição e o selo "Na área de trabalho".
import { Clock, PictureInPicture2 } from "lucide-react";
import type { EstadoJanela, NotaAdesiva } from "./apiSticky";
import { arquivarNota, destacarNota, mudarCorNota, pedirExclusao } from "./acoesSticky";
import { abrirNotaSticky } from "./estadoSticky";
import { itensMenuCartao, MenuAcoes } from "./MenuNota";
import { corpoSemTitulo, dataCompletaLocal, resumoTarefas, textoEditada } from "./notasLogica";
import { PreviaMarkdown } from "./PreviaMarkdown";
import { classeDaCor } from "./SeletorCor";

export function CartaoNota({
  nota,
  indice,
  janela,
  agoraMs,
}: {
  nota: NotaAdesiva;
  indice: number;
  janela: EstadoJanela | undefined;
  agoraMs: number;
}) {
  const previa = corpoSemTitulo(nota.corpo);
  const tarefas = resumoTarefas(nota.corpo);
  const percentual = tarefas.total === 0 ? 0 : Math.round((tarefas.feitas / tarefas.total) * 100);

  return (
    <article className={`sn-nota ${classeDaCor(nota.cor)}`} style={{ ["--i" as string]: indice }}>
      <div className="sn-nota-cab">
        <h2 className="sn-nota-titulo">
          <button type="button" className="sn-nota-abrir" onClick={() => abrirNotaSticky(nota.id)}>
            {nota.titulo}
          </button>
        </h2>
        <MenuAcoes
          rotuloBotao={`Mais ações de ${nota.titulo}`}
          rotuloMenu={`Ações da nota ${nota.titulo}`}
          classeBotao="sn-btn-icone sn-nota-mais"
          itens={itensMenuCartao(nota, janela, {
            aoAbrir: () => abrirNotaSticky(nota.id),
            aoDestacar: () => void destacarNota(nota.id),
            aoCor: (cor) => void mudarCorNota(nota.id, cor),
            aoArquivar: () => void arquivarNota(nota.id, !nota.arquivada),
            aoExcluir: () => pedirExclusao(nota),
          })}
        />
      </div>
      {previa.trim() !== "" && <PreviaMarkdown markdown={previa} />}
      {tarefas.total > 0 && (
        <div className="sn-nota-progresso">
          <span className="legenda">
            {tarefas.feitas} de {tarefas.total}
          </span>
          <div
            className="sn-progresso"
            role="progressbar"
            aria-valuemin={0}
            aria-valuemax={tarefas.total}
            aria-valuenow={tarefas.feitas}
            aria-label="Tarefas feitas"
            style={{ ["--p" as string]: `${percentual}%` }}
          >
            <span />
          </div>
        </div>
      )}
      <div className="sn-nota-pe">
        <span className="sn-nota-data">
          <Clock className="icone-sm" strokeWidth={1.75} aria-hidden />
          <time dateTime={nota.atualizada_em} title={dataCompletaLocal(nota.atualizada_em)}>
            {textoEditada(nota.atualizada_em, agoraMs)}
          </time>
        </span>
        {janela && (
          <span className="sn-selo">
            <PictureInPicture2 className="icone-sm" strokeWidth={1.75} aria-hidden />
            Na área de trabalho
          </span>
        )}
      </div>
    </article>
  );
}
