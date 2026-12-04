import { useCallback, useEffect, useState } from "react";
import { Lock, RefreshCw, ShieldCheck } from "lucide-react";
import {
  lerEstado,
  mensagemDeErro,
  travarSegredos,
  type EstadoServico,
} from "../api";
import { gitVerificarAmbiente, type AmbienteGit } from "../git/apiGit";
import { BotaoCopiar } from "../componentes/BotaoCopiar";
import { confirmar } from "../componentes/DialogoConfirmacao";
import { ModalDestravarSegredos } from "../componentes/ModalDestravarSegredos";
import { ScreenHeader } from "../componentes/ScreenHeader";
import { formatarMomento } from "../formatos";

/** Intervalo da atualização leve do estado enquanto a tela está aberta. */
const INTERVALO_ATUALIZACAO_MS = 15_000;

/** Mensagem do diálogo de "Travar segredos": diz o efeito antes de agir. */
export const MENSAGEM_TRAVAR =
  "O cofre de segredos do Environment Keys é fechado e a chave sai da memória. O restante do app, as notas e as tools que não usam segredos continuam funcionando normalmente.";

export function Status({
  estado,
  aoTravar,
}: {
  estado: EstadoServico;
  aoTravar: (estado: EstadoServico) => void;
}) {
  const [atual, setAtual] = useState(estado);
  const [atualizadoEm, setAtualizadoEm] = useState(() => new Date().toISOString());
  const [erro, setErro] = useState<string | null>(null);
  const [enviando, setEnviando] = useState(false);
  const [modalDestravar, setModalDestravar] = useState(false);
  const [ambienteGit, setAmbienteGit] = useState<AmbienteGit | null>(null);

  useEffect(() => {
    gitVerificarAmbiente()
      .then((res) => setAmbienteGit(res))
      .catch(() => setAmbienteGit(null));
  }, []);

  // O estado vindo da casca (evento de travar/destravar) tem prioridade.
  useEffect(() => {
    setAtual(estado);
    setAtualizadoEm(new Date().toISOString());
  }, [estado]);

  const atualizar = useCallback(() => {
    lerEstado()
      .then((novo) => {
        setAtual(novo);
        setAtualizadoEm(new Date().toISOString());
      })
      .catch(() => undefined);
  }, []);

  // Atualização leve: a cada 15 s (só com a janela visível) e ao voltar o foco para a janela.
  useEffect(() => {
    const id = window.setInterval(() => {
      if (document.visibilityState === "visible") atualizar();
    }, INTERVALO_ATUALIZACAO_MS);
    window.addEventListener("focus", atualizar);
    return () => {
      window.clearInterval(id);
      window.removeEventListener("focus", atualizar);
    };
  }, [atualizar]);

  async function aoTravarSegredos() {
    const confirmado = await confirmar({
      titulo: "Travar segredos?",
      mensagem: MENSAGEM_TRAVAR,
      rotuloConfirmar: "Travar segredos",
      perigosa: true,
    });
    if (!confirmado) return;
    setErro(null);
    setEnviando(true);
    try {
      aoTravar(await travarSegredos());
    } catch (e) {
      setErro(mensagemDeErro(e));
    } finally {
      setEnviando(false);
    }
  }

  const url = atual.porta === null ? null : `http://127.0.0.1:${atual.porta}/mcp`;
  const pasta = atual.pasta_cofre;
  const segredosLiberados = atual.segredos_destravados;

  return (
    <div className="tela-estrutura-fixa">
      <ScreenHeader
        titulo="Status"
        meta={`Atualizado em ${formatarMomento(atualizadoEm)}`}
        acoes={
          <>
            <button className="botao" type="button" onClick={atualizar}>
              <RefreshCw className="icone-sm" strokeWidth={1.75} aria-hidden />
              Atualizar
            </button>
            {segredosLiberados ? (
              <button
                className="botao"
                type="button"
                disabled={enviando}
                onClick={() => void aoTravarSegredos()}
              >
                <Lock className="icone-sm" strokeWidth={1.75} aria-hidden />
                {enviando ? "Travando..." : "Travar segredos"}
              </button>
            ) : (
              <button
                className="botao botao-primario"
                type="button"
                onClick={() => setModalDestravar(true)}
              >
                <ShieldCheck className="icone-sm" strokeWidth={1.75} aria-hidden />
                Liberar segredos
              </button>
            )}
          </>
        }
      />

      <div className="tela-estrutura-corpo-grade">
        <div className="status-grade">
          <div className="cartao status-cartao">
            <span className={atual.porta === null ? "ponto ponto-alerta" : "ponto ponto-ok"} />
            <span className="linha-info-texto">
              <strong>Serviço ativo em 127.0.0.1:{atual.porta ?? "?"}</strong>
              <span className="legenda">Atende os agentes só neste computador. Feche a janela e ele continua na bandeja.</span>
            </span>
          </div>
          <div className="cartao status-cartao">
            <span className={segredosLiberados ? "ponto ponto-ok" : "ponto ponto-alerta"} />
            <span className="linha-info-texto">
              <strong>
                {segredosLiberados ? "Segredos do Environment Keys liberados" : "Segredos do Environment Keys travados"}
              </strong>
              <span className="legenda">
                {segredosLiberados
                  ? "Credenciais e placeholders {{secret:...}} estão disponíveis para suas requisições."
                  : "O cofre de notas está aberto; libere os segredos quando precisar usar credenciais de API."}
              </span>
            </span>
          </div>
          <div className="cartao status-cartao">
            <span className={pasta === null ? "ponto ponto-alerta" : "ponto ponto-ok"} />
            <span className="linha-info-texto">
              <strong>Cofre</strong>
              <span className="mono valor-status" title={pasta ?? undefined}>
                {pasta ?? "não definido"}
              </span>
            </span>
            {pasta !== null && <BotaoCopiar texto={pasta} rotulo="o caminho do cofre" />}
          </div>
          <div className="cartao status-cartao">
            <span className={url === null ? "ponto ponto-alerta" : "ponto ponto-ok"} />
            <span className="linha-info-texto">
              <strong>Endereço do porteiro MCP</strong>
              <span className="mono valor-status">{url ?? "indisponível"}</span>
              <span className="legenda">É o endereço que os agentes usam para chamar as tools.</span>
            </span>
            {url !== null && <BotaoCopiar texto={url} rotulo="o endereço do porteiro MCP" />}
          </div>
          <div className="cartao status-cartao">
            <span
              className={
                ambienteGit === null || ambienteGit.instalando
                  ? "ponto"
                  : ambienteGit.disponivel
                    ? "ponto ponto-ok"
                    : "ponto ponto-alerta"
              }
            />
            <span className="linha-info-texto">
              <strong>
                Módulo Git nativo ({ambienteGit === null ? "verificando..." : ambienteGit.disponivel ? "ativo" : ambienteGit.instalando ? "baixando o Git..." : "Git não encontrado"})
              </strong>
              <span className="legenda">
                {ambienteGit === null
                  ? "Conferindo a instalação local do Git..."
                  : ambienteGit.disponivel
                    ? `Roda nativamente no app (29 tools git_* e controle de versão, sem Obsidian). ${ambienteGit.versao ?? ""}${ambienteGit.caminho ? ` · ${ambienteGit.caminho}` : ""}`
                    : (ambienteGit.mensagem ?? "O aplicativo baixa o Git sozinho se ele não estiver instalado.")}
              </span>
            </span>
          </div>
        </div>
        {erro && (
          <p className="erro status-erro" role="alert">
            {erro}
          </p>
        )}
      </div>

      {modalDestravar && (
        <ModalDestravarSegredos
          aoDestravar={(novo) => {
            aoTravar(novo);
            setAtual(novo);
          }}
          aoFechar={() => setModalDestravar(false)}
        />
      )}
    </div>
  );
}
