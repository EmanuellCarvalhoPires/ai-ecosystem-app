// Visualizador de .xlsx: grade da aba ativa e as abas no rodapé. Só leitura.
import { useCallback, useState } from "react";
import { Sheet } from "lucide-react";
import { planilhaXlsx } from "./apiArquivos";
import { GradeTabela } from "./GradeTabela";
import { larguraDaGrade } from "./grade";
import { CabecalhoArquivo, Carregando, ErroCarga, FaixaSomenteLeitura } from "./PartesVisualizador";
import { useCarga } from "./useCarga";
import type { PropsVisualizador } from "./visualizadores";

export function VisualizadorPlanilha({ caminho }: PropsVisualizador) {
  const carregar = useCallback(() => planilhaXlsx(caminho), [caminho]);
  const { estado, tentarDeNovo } = useCarga(caminho, carregar);
  // Aba escolhida por nome, junto do arquivo a que pertence (trocar de arquivo volta à primeira).
  const [escolha, setEscolha] = useState<{ caminho: string; nome: string } | null>(null);

  const abas = estado.situacao === "pronto" ? estado.valor : [];
  const nomeEscolhido = escolha !== null && escolha.caminho === caminho ? escolha.nome : null;
  const abaAtiva = abas.find((aba) => aba.nome === nomeEscolhido) ?? abas[0];
  const qtdLinhas = abaAtiva?.linhas.length ?? 0;
  const qtdColunas = abaAtiva ? larguraDaGrade(abaAtiva.linhas) : 0;

  return (
    <div className="visualizador-arquivo">
      <CabecalhoArquivo caminho={caminho} icone={<Sheet aria-hidden />} somenteLeitura />
      <FaixaSomenteLeitura />
      <div className="corpo-arquivo">
        {estado.situacao === "carregando" && <Carregando />}
        {estado.situacao === "erro" && <ErroCarga mensagem={estado.mensagem} aoTentarDeNovo={tentarDeNovo} />}
        {estado.situacao === "pronto" && abaAtiva === undefined && (
          <p className="legenda">A planilha não tem abas com dados.</p>
        )}
        {abaAtiva !== undefined && (
          <>
            {abaAtiva.truncada && <p className="aviso">Mostrando só as primeiras 5.000 linhas e 200 colunas.</p>}
            {abaAtiva.linhas.length === 0 ? (
              <p className="legenda">Esta aba não tem dados.</p>
            ) : (
              <GradeTabela
                linhas={abaAtiva.linhas}
                numericas={abaAtiva.numericas}
                linhasCongeladas={abaAtiva.linhas_congeladas}
                rotulo={`Células da aba ${abaAtiva.nome}`}
              />
            )}
          </>
        )}
      </div>
      {abas.length > 0 && (
        <nav className="abas-planilha" aria-label="Abas da planilha">
          {abas.map((aba) => (
            <button
              key={aba.nome}
              type="button"
              className="botao"
              aria-pressed={aba === abaAtiva}
              onClick={() => setEscolha({ caminho, nome: aba.nome })}
            >
              {aba.nome}
            </button>
          ))}
          {abaAtiva !== undefined && qtdLinhas > 0 && (
            <span className="legenda abas-planilha-resumo">
              {qtdLinhas === 1 ? "1 linha" : `${qtdLinhas} linhas`} ·{" "}
              {qtdColunas === 1 ? "1 coluna" : `${qtdColunas} colunas`}
            </span>
          )}
        </nav>
      )}
    </div>
  );
}
