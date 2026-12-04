// Modal do histórico de um arquivo: lista as versões guardadas, mostra o
// conteúdo da escolhida e a restaura depois de uma confirmação.
import { useEffect, useRef, useState } from "react";
import { History } from "lucide-react";
import { mensagemDeErro } from "../api";
import { Modal } from "../componentes/Modal";
import { nomeDoArquivo } from "../casca/modulos";
import { salvarAntesDeFechar } from "../editor/registroEditores";
import { historicoLer, historicoListar, historicoRestaurar, type VersaoHistorico } from "./apiNavegacao";

/** Tempo que a mensagem de sucesso fica à vista antes de o modal fechar. */
const ATRASO_FECHAR_MS = 1200;

/** Data e hora locais de uma versão. */
function dataDaVersao(versao: VersaoHistorico): string {
  return new Date(versao.momento_ms).toLocaleString("pt-BR");
}

/** Tamanho em bytes, KB ou MB. */
function formatarTamanho(bytes: number): string {
  const numero = (valor: number) => valor.toLocaleString("pt-BR", { maximumFractionDigits: 1 });
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${numero(bytes / 1024)} KB`;
  return `${numero(bytes / (1024 * 1024))} MB`;
}

/** Histórico de um arquivo, com visualização e restauração de versões. */
export function ModalHistorico({
  caminho,
  aoFechar,
}: {
  /** Caminho do arquivo, relativo ao cofre. */
  caminho: string;
  aoFechar: () => void;
}) {
  // Versões da mais nova para a mais antiga; null enquanto carrega.
  const [versoes, setVersoes] = useState<VersaoHistorico[] | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const [escolhida, setEscolhida] = useState<VersaoHistorico | null>(null);
  const [conteudo, setConteudo] = useState<string | null>(null);
  const [lendo, setLendo] = useState(false);
  const [confirmando, setConfirmando] = useState(false);
  const [restaurando, setRestaurando] = useState(false);
  const [aviso, setAviso] = useState<string | null>(null);
  const [restaurada, setRestaurada] = useState(false);
  const pedidoLeitura = useRef(0);
  const temporizador = useRef<number | null>(null);

  // Lista as versões ao abrir.
  useEffect(() => {
    let vivo = true;
    historicoListar(caminho)
      .then((lista) => {
        if (vivo) setVersoes(lista);
      })
      .catch((e: unknown) => {
        if (vivo) setErro(mensagemDeErro(e));
      });
    return () => {
      vivo = false;
    };
  }, [caminho]);

  // Cancela leituras e o fechamento agendado ao desmontar.
  useEffect(() => {
    return () => {
      pedidoLeitura.current += 1;
      if (temporizador.current !== null) window.clearTimeout(temporizador.current);
    };
  }, []);

  function escolher(versao: VersaoHistorico) {
    const meu = ++pedidoLeitura.current;
    setEscolhida(versao);
    setConteudo(null);
    setLendo(true);
    setAviso(null);
    setErro(null);
    historicoLer(caminho, versao.id)
      .then((texto) => {
        if (meu !== pedidoLeitura.current) return;
        setConteudo(texto);
        setLendo(false);
      })
      .catch((e: unknown) => {
        if (meu !== pedidoLeitura.current) return;
        setErro(mensagemDeErro(e));
        setLendo(false);
      });
  }

  async function restaurar() {
    if (escolhida === null) return;
    setConfirmando(false);
    setRestaurando(true);
    setAviso(null);
    setErro(null);
    try {
      // O que está no editor vai para o disco (e para o histórico) antes da troca.
      const salvo = await salvarAntesDeFechar(caminho);
      if (!salvo) {
        setErro("Não foi possível salvar a nota antes de restaurar. Nada foi alterado.");
        setRestaurando(false);
        return;
      }
      const resultado = await historicoRestaurar(caminho, escolhida.id);
      if (resultado.resultado === "gravado") {
        setAviso("Versão restaurada.");
        setRestaurada(true);
        temporizador.current = window.setTimeout(aoFechar, ATRASO_FECHAR_MS);
      } else {
        setAviso("A nota mudou durante a restauração. Tente de novo.");
        setRestaurando(false);
      }
    } catch (e) {
      setErro(mensagemDeErro(e));
      setRestaurando(false);
    }
  }

  // Durante a restauração, nada fecha a janela.
  function fecharSeLivre() {
    if (!restaurando) aoFechar();
  }

  return (
    <>
      <Modal rotulo="Histórico do arquivo" aoFechar={fecharSeLivre} fecharNoFundo classeModal="modal-historico">
          <h2>Histórico de {nomeDoArquivo(caminho)}</h2>
          <div className="historico-lista">
            {versoes === null ? (
              erro === null && (
                <p className="legenda" role="status">
                  Carregando o histórico...
                </p>
              )
            ) : versoes.length === 0 ? (
              <p className="legenda">
                Nenhuma versão guardada ainda. O app guarda uma versão a cada 5 minutos de edição.
              </p>
            ) : (
              <ul className="lista-painel" aria-label="Versões guardadas">
                {versoes.map((versao) => (
                  <li key={versao.id}>
                    <button
                      type="button"
                      className="item-painel"
                      aria-current={escolhida?.id === versao.id ? "true" : undefined}
                      disabled={restaurando}
                      onClick={() => escolher(versao)}
                    >
                      <History aria-hidden />
                      <span>
                        {dataDaVersao(versao)} ({formatarTamanho(versao.tamanho)})
                      </span>
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </div>
          <div className="historico-detalhe">
            {escolhida === null ? (
              <p className="legenda">Escolha uma versão para ver o conteúdo.</p>
            ) : lendo ? (
              <p className="legenda" role="status">
                Carregando a versão...
              </p>
            ) : (
              conteudo !== null && <pre className="historico-previa">{conteudo}</pre>
            )}
            {erro !== null && (
              <p className="legenda erro" role="alert">
                {erro}
              </p>
            )}
            {aviso !== null && (
              <p className="legenda" role="status">
                {aviso}
              </p>
            )}
            <div className="linha-botoes">
              <button
                type="button"
                className="botao botao-primario"
                disabled={escolhida === null || conteudo === null || restaurando || restaurada}
                onClick={() => setConfirmando(true)}
              >
                Restaurar esta versão
              </button>
              <button type="button" className="botao" disabled={restaurando} onClick={aoFechar}>
                Fechar
              </button>
            </div>
          </div>
      </Modal>
      {confirmando && escolhida !== null && (
        <Modal
          papel="alertdialog"
          nivel="dialogo"
          rotulo="Confirmar a restauração"
          aoFechar={() => {
            if (!restaurando) setConfirmando(false);
          }}
        >
            <p className="descricao">
              Restaurar a versão de {dataDaVersao(escolhida)}? A versão atual fica guardada no histórico.
            </p>
            <div className="linha-botoes">
              <button type="button" className="botao" data-foco-inicial onClick={() => setConfirmando(false)}>
                Cancelar
              </button>
              <button type="button" className="botao botao-primario" onClick={() => void restaurar()}>
                Restaurar
              </button>
            </div>
        </Modal>
      )}
    </>
  );
}
