// Grade só de leitura no estilo de planilha: letras de coluna, números de linha e alinhamento numérico.
import { cabecalhosColunas, celulaEhNumerica, larguraDaGrade } from "./grade";

/** Tabela de células de texto, com a linha de letras e a coluna de números. */
export function GradeTabela({
  linhas,
  numericas,
  linhasCongeladas = 0,
  primeiraLinhaCabecalho,
  rotulo,
}: {
  linhas: string[][];
  numericas?: number[][];
  linhasCongeladas?: number;
  primeiraLinhaCabecalho?: boolean;
  rotulo?: string;
}) {
  const largura = larguraDaGrade(linhas);
  const letras = cabecalhosColunas(largura);
  return (
    <div className="grade-rolagem" tabIndex={0} aria-label={rotulo ?? "Grade da planilha"}>
      <table className="grade">
        <thead>
          <tr>
            <th scope="col" aria-label="Linha" />
            {letras.map((letra) => (
              <th key={letra} scope="col">
                {letra}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {linhas.map((linha, indiceLinha) => {
            const ehCabecalho =
              (primeiraLinhaCabecalho === true && indiceLinha === 0) || indiceLinha < linhasCongeladas;
            return (
              <tr key={indiceLinha} className={ehCabecalho ? "grade-cabecalho" : undefined}>
                <th scope="row">{indiceLinha + 1}</th>
                {letras.map((letra, indiceColuna) => {
                  const valor = linha[indiceColuna] ?? "";
                  const numerica = celulaEhNumerica(
                    valor,
                    indiceLinha,
                    indiceColuna,
                    numericas,
                    ehCabecalho,
                  );
                  return (
                    <td key={letra} className={numerica ? "n grade-numerica" : undefined}>
                      {valor}
                    </td>
                  );
                })}
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}
