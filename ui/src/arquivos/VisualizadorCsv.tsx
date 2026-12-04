// Visualizador de .csv: grade só de leitura com a primeira linha como cabeçalho.
import { useCallback } from "react";
import { Table } from "lucide-react";
import { tabelaCsv } from "./apiArquivos";
import { GradeTabela } from "./GradeTabela";
import { CabecalhoArquivo, Carregando, ErroCarga } from "./PartesVisualizador";
import { useCarga } from "./useCarga";
import type { PropsVisualizador } from "./visualizadores";

/** Descrição do separador lido do arquivo. */
export function descricaoDelimitador(delimitador: string): string {
  if (delimitador === ";") return "Separado por ponto e vírgula";
  if (delimitador === "\t") return "Separado por tabulação";
  return "Separado por vírgula";
}

export function VisualizadorCsv({ caminho }: PropsVisualizador) {
  const carregar = useCallback(() => tabelaCsv(caminho), [caminho]);
  const { estado, tentarDeNovo } = useCarga(caminho, carregar);

  return (
    <div className="visualizador-arquivo">
      <CabecalhoArquivo caminho={caminho} icone={<Table aria-hidden />} />
      <div className="corpo-arquivo">
        {estado.situacao === "carregando" && <Carregando />}
        {estado.situacao === "erro" && <ErroCarga mensagem={estado.mensagem} aoTentarDeNovo={tentarDeNovo} />}
        {estado.situacao === "pronto" && (
          <>
            <p className="legenda">{descricaoDelimitador(estado.valor.delimitador)}</p>
            {estado.valor.truncada && <p className="aviso">Mostrando só as primeiras 5.000 linhas e 200 colunas.</p>}
            <GradeTabela linhas={estado.valor.linhas} primeiraLinhaCabecalho />
          </>
        )}
      </div>
    </div>
  );
}
