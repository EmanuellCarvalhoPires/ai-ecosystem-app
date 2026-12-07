import { useId, useState } from "react";
import { Check, Copy, FilePlus2, FileText, Minus, TriangleAlert } from "lucide-react";
import {
  gerarDocumentacao,
  inserirMarcadoresDocumentacao,
  mensagemDeErro,
  previaInserirMarcadoresDocumentacao,
  type PreviaInsercaoMarcadores,
  type ResultadoArquivo,
} from "../../api";
import { Retorno, useRetorno } from "../../componentes/Retorno";
import {
  MARCADORES_CATALOGO,
  classificarSituacaoDocumentacao,
  ehSemMarcadores,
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
  const [carregandoPrevia, setCarregandoPrevia] = useState<string | null>(null);
  const [previa, setPrevia] = useState<PreviaInsercaoMarcadores | null>(null);
  const [inserindo, setInserindo] = useState(false);
  const retorno = useRetorno();
  const tituloModalId = useId();

  async function gerar() {
    retorno.limpar();
    setGerando(true);
    try {
      const lista = await gerarDocumentacao();
      setResultados(lista);
      const resumo = resumoDaGeracao(lista);
      const temProblema = lista.some((r) => classificarSituacaoDocumentacao(r.situacao) === "problema");
      const algumOk = lista.some((r) => classificarSituacaoDocumentacao(r.situacao) !== "problema");
      if (algumOk && !temProblema) {
        retorno.mostrarSucesso(resumo);
      } else if (algumOk) {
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

  async function abrirPreviaInsercao(caminho: string) {
    retorno.limpar();
    setCarregandoPrevia(caminho);
    try {
      const dados = await previaInserirMarcadoresDocumentacao(caminho);
      setPrevia(dados);
    } catch (e) {
      retorno.mostrarErro(mensagemDeErro(e));
    } finally {
      setCarregandoPrevia(null);
    }
  }

  async function confirmarInsercao() {
    if (previa === null || inserindo) return;
    setInserindo(true);
    retorno.limpar();
    try {
      const atualizado = await inserirMarcadoresDocumentacao(previa.caminho);
      setResultados((atual) =>
        atual.map((item) => (item.caminho === previa.caminho || item.caminho === atualizado.caminho ? atualizado : item)),
      );
      setPrevia(null);
      retorno.mostrarSucesso(
        `Marcadores e catálogo inseridos em ${nomeDoCaminho(atualizado.caminho)}.`,
      );
    } catch (e) {
      retorno.mostrarErro(mensagemDeErro(e));
    } finally {
      setInserindo(false);
    }
  }

  const ocupado = gerando || carregandoPrevia !== null || inserindo;

  return (
    <section className="secao-config" id="cfg-documentacao">
      <p className="descricao">
        Mantém as instruções das IAs com a lista de tools sempre atual. Rode depois de instalar um módulo. O app grava
        o bloco entre dois marcadores nos arquivos CLAUDE.md, GEMINI.md e Referência - AI Ecosystem do cofre; arquivos
        sem os marcadores não são alterados sem a sua confirmação.
      </p>
      <div className="cartao cartao-agente">
        <h3>Marcadores do bloco</h3>
        <p className="legenda">
          O bloco fica entre estas duas linhas. Se um arquivo ainda não as tiver, você pode inseri-las com prévia e
          confirmação no resultado abaixo, ou copiar manualmente:
        </p>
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
        <button className="botao botao-primario" type="button" disabled={ocupado} onClick={() => void gerar()}>
          <FileText className="icone-sm" strokeWidth={1.75} aria-hidden />
          {gerando ? "Gerando..." : "Gerar catálogo"}
        </button>
      </div>
      <Retorno retorno={retorno} />
      {resultados.length > 0 && (
        <div className="cartao cartao-agente">
          <h3>Resultado da geração</h3>
          <p className="legenda" role="status" aria-live="polite">
            {resumoDaGeracao(resultados)}
          </p>
          <ul className="lista-simples lista-resultados" aria-label="Resultado por arquivo">
            {resultados.map((r) => {
              const situacao = classificarSituacaoDocumentacao(r.situacao);
              const { icone: Icone, classe } = ICONE_SITUACAO[situacao];
              const podeInserir = ehSemMarcadores(r.situacao);
              const carregandoEste = carregandoPrevia === r.caminho;
              return (
                <li
                  key={r.caminho}
                  className={situacao === "problema" ? "resultado-arquivo-problema" : undefined}
                >
                  <div className="resultado-arquivo-detalhe">
                    <strong title={r.caminho}>{nomeDoCaminho(r.caminho)}</strong>
                    <span className={classe}>
                      <Icone className="icone-sm" strokeWidth={1.75} aria-hidden />
                      {podeInserir ? "Sem marcadores no arquivo" : r.situacao}
                    </span>
                  </div>
                  {podeInserir && (
                    <button
                      className="botao"
                      type="button"
                      disabled={ocupado}
                      onClick={() => void abrirPreviaInsercao(r.caminho)}
                    >
                      <FilePlus2 className="icone-sm" strokeWidth={1.75} aria-hidden />
                      {carregandoEste ? "Preparando prévia..." : "Inserir marcadores"}
                    </button>
                  )}
                </li>
              );
            })}
          </ul>
        </div>
      )}
      {previa !== null && (
        <div className="fundo-modal fundo-modal-dialogo">
          <div
            className="modal modal-previa"
            role="dialog"
            aria-modal="true"
            aria-labelledby={tituloModalId}
          >
            <h2 id={tituloModalId}>Inserir marcadores em {nomeDoCaminho(previa.caminho)}</h2>
            <p className="legenda">
              O conteúdo existente do arquivo será preservado (fim de linha{" "}
              <span className="mono">{previa.fim_de_linha}</span>) e o bloco abaixo será acrescentado ao final:
            </p>
            <p className="legenda mono">{previa.caminho}</p>
            {previa.contexto_final.trim() !== "" && (
              <div className="grupo-campo">
                <span className="rotulo">Final atual do arquivo</span>
                <pre className="bloco-args mono" aria-label="Final atual do arquivo">
                  {previa.contexto_final}
                </pre>
              </div>
            )}
            <div className="grupo-campo">
              <span className="rotulo">Bloco que será inserido</span>
              <pre className="bloco-args mono" aria-label="Prévia do bloco a ser inserido">
                {previa.trecho_adicionado}
              </pre>
            </div>
            <div className="linha-botoes">
              <button
                className="botao botao-primario"
                type="button"
                disabled={inserindo}
                onClick={() => void confirmarInsercao()}
              >
                <FilePlus2 className="icone-sm" strokeWidth={1.75} aria-hidden />
                {inserindo ? "Inserindo..." : "Confirmar e inserir"}
              </button>
              <button
                className="botao"
                type="button"
                disabled={inserindo}
                onClick={() => setPrevia(null)}
              >
                Cancelar
              </button>
            </div>
          </div>
        </div>
      )}
    </section>
  );
}
