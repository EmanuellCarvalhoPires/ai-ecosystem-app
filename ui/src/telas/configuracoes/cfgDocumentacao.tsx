import { useState } from "react";
import { Check, Copy, FileText, Minus, TriangleAlert } from "lucide-react";
import { gerarDocumentacao, mensagemDeErro, type ResultadoArquivo } from "../../api";
import { Retorno, useRetorno } from "../../componentes/Retorno";
import {
  MARCADORES_CATALOGO,
  classificarSituacaoDocumentacao,
  nomeDoCaminho,
  resumoDaGeracao,
  type SituacaoDocumentacao,
} from "../valoresConfig";

const ICONE_SITUACAO: Record<SituacaoDocumentacao, { icone: typeof Check; classe: string }> = {
  atualizado: { icone: Check, classe: "selo-situacao selo-situacao-ok" },
  "sem-mudanca": { icone: Minus, classe: "selo-situacao" },
  problema: { icone: TriangleAlert, classe: "selo-situacao selo-situacao-alerta" },
};

export function SecaoDocumentacao() {
  const [resultados, setResultados] = useState<ResultadoArquivo[]>([]);
  const [gerando, setGerando] = useState(false);
  const retorno = useRetorno();

  async function gerar() {
    retorno.limpar();
    setGerando(true);
    try {
      const lista = await gerarDocumentacao();
      setResultados(lista);
      const resumo = resumoDaGeracao(lista);
      if (lista.some((r) => classificarSituacaoDocumentacao(r.situacao) === "atualizado")) {
        retorno.mostrarSucesso(resumo);
      } else {
        retorno.mostrarErro(resumo);
      }
    } catch (e) {
      retorno.mostrarErro(mensagemDeErro(e));
    } finally {
      setGerando(false);
    }
  }

  async function copiarMarcadores() {
    try {
      await navigator.clipboard.writeText(MARCADORES_CATALOGO);
      retorno.mostrarSucesso("Marcadores copiados. Cole-os no arquivo, no lugar onde o bloco deve ficar.");
    } catch {
      retorno.mostrarErro("Não foi possível copiar. Selecione o texto dos marcadores e copie com Ctrl+C.");
    }
  }

  return (
    <section className="secao-config" id="cfg-documentacao">
      <p className="descricao">
        Mantém as instruções das IAs com a lista de tools sempre atual. Rode depois de instalar um módulo ou de mudar as
        rotas. O app grava o bloco entre dois marcadores nos arquivos CLAUDE.md, GEMINI.md e Referência - AI Ecosystem
        do cofre; arquivos sem os marcadores não são alterados.
      </p>
      <div className="cartao cartao-agente">
        <h3>Marcadores do bloco</h3>
        <p className="legenda">O bloco fica entre estas duas linhas, que precisam existir no arquivo:</p>
        <pre className="bloco-args mono" aria-label="Marcadores do bloco do catálogo">
          {MARCADORES_CATALOGO}
        </pre>
        <div className="linha-botoes">
          <button className="botao" type="button" onClick={() => void copiarMarcadores()}>
            <Copy className="icone-sm" strokeWidth={1.75} aria-hidden />
            Copiar marcadores
          </button>
        </div>
      </div>
      <div className="linha-botoes">
        <button className="botao botao-primario" type="button" disabled={gerando} onClick={() => void gerar()}>
          <FileText className="icone-sm" strokeWidth={1.75} aria-hidden />
          {gerando ? "Gerando..." : "Gerar catálogo"}
        </button>
      </div>
      <Retorno retorno={retorno} />
      {resultados.length > 0 && (
        <ul className="lista-simples lista-resultados" aria-label="Resultado por arquivo">
          {resultados.map((r) => {
            const { icone: Icone, classe } = ICONE_SITUACAO[classificarSituacaoDocumentacao(r.situacao)];
            return (
              <li key={r.caminho}>
                <strong title={r.caminho}>{nomeDoCaminho(r.caminho)}</strong>
                <span className={classe}>
                  <Icone className="icone-sm" strokeWidth={1.75} aria-hidden />
                  {r.situacao}
                </span>
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
}
