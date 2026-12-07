import { useCallback, useEffect, useRef, useState } from "react";
import {
  AlertCircle,
  Check,
  Clock,
  Download,
  FilePen,
  History,
  Radio,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
  SlidersHorizontal,
  X,
} from "lucide-react";
import {
  aprovacoesDecididas,
  aprovacoesPendentes,
  decidirAprovacao,
  EVENTO_APROVACAO,
  EVENTO_PROGRESSO_DEPENDENCIA,
  instalarDependencia,
  listarDependencias,
  mensagemDeErro,
  type AprovacaoDecidida,
  type EstadoDependencia,
  type EventoProgressoDependencia,
  type PedidoAprovacao,
} from "../api";
import { useEventoTauri } from "../estado/armazem";
import { usePrazoAprovacao } from "../componentes/PrazoAprovacao";
import { propostasListar, type Proposta } from "../editor/apiNotas";
import { ResumoPedidoAprovacao } from "../componentes/ResumoPedidoAprovacao";
import {
  avisarMudancaDeAprovacoes,
  descreverPedido,
  extrairContextoArgumentos,
} from "../componentes/pedidoAprovacao";
import { ScreenHeader, type VisaoScreenHeader } from "../componentes/ScreenHeader";
import { formatarMomento, resumirSessao } from "../formatos";
import {
  atualizarModuloOpcional,
  baixarEInstalarAtualizacaoApp,
  EVENTO_ATUALIZACOES_MUDARAM,
  formatarMegabytes,
  obterEstadoAtualizacoesOficiais,
  type AtualizacaoModuloDisponivel,
  type EstadoAtualizacoesOficiais,
  type ProgressoDownloadAtualizacao,
} from "./configuracoes/atualizacaoOficial";
import "../estilos/aprovacoes.css";

const INTERVALO_MS = 3000;
const LIMITE_DECIDIDAS_LATERAL = 6;

type VisaoAprovacoes = "pendentes" | "edicoes" | "historico";

const ROTULOS_DECISAO: Record<AprovacaoDecidida["decisao"], string> = {
  aprovado: "Aprovado",
  recusado: "Recusado",
  expirado: "Expirado",
};

const ICONES_DECISAO = {
  aprovado: Check,
  recusado: X,
  expirado: Clock,
} as const;

/** Cartão de um pedido esperando decisão, com hierarquia segura em portas de mão única. */
function CartaoPedido({
  pedido,
  enviando,
  aoDecidir,
}: {
  pedido: PedidoAprovacao;
  enviando: boolean;
  aoDecidir: (aprovado: boolean) => void;
}) {
  const restante = usePrazoAprovacao(pedido.criado_em);
  const idTitulo = `pedido-${pedido.id}`;
  const rotuloPedido = `${pedido.tool} de ${pedido.agente}`;
  const descricao = descreverPedido(pedido.tool);
  const expirado = restante <= 0;
  const desabilitado = enviando || expirado;

  return (
    <article className={`cartao-pedido-v2 cartao-risco-${descricao.risco}`} aria-labelledby={idTitulo}>
      <ResumoPedidoAprovacao pedido={pedido} idTitulo={idTitulo} Titulo="h3" restante={restante} />

      {expirado ? (
        <div className="pedido-aviso-expirado" role="status">
          <Clock className="icone-sm" strokeWidth={1.75} aria-hidden />
          O prazo acabou: a chamada foi recusada automaticamente.
        </div>
      ) : (
        <div className="pedido-rodape">
          {descricao.risco === "destrutivo" || descricao.risco === "indefinido" ? (
            <>
              <div className="pedido-rodape-esquerda">
                <span className="pedido-dica-politica">
                  <SlidersHorizontal className="icone-sm" strokeWidth={1.75} aria-hidden />
                  {descricao.risco === "destrutivo"
                    ? "Porta de mão única · revise antes de aprovar"
                    : "Efeito não classificado · confira os detalhes técnicos"}
                </span>
              </div>
              <div className="pedido-rodape-direita">
                <button
                  className="botao"
                  type="button"
                  disabled={desabilitado}
                  aria-label={`Aprovar uma vez ${rotuloPedido}`}
                  onClick={() => aoDecidir(true)}
                >
                  <Check className="icone-sm" strokeWidth={1.75} aria-hidden />
                  Aprovar uma vez
                </button>
                <button
                  className="botao botao-perigo-primario"
                  type="button"
                  disabled={desabilitado}
                  aria-label={`Recusar ${rotuloPedido}`}
                  onClick={() => aoDecidir(false)}
                >
                  <X className="icone-sm" strokeWidth={1.75} aria-hidden />
                  {descricao.risco === "destrutivo" ? "Recusar (Recomendado)" : "Recusar"}
                </button>
              </div>
            </>
          ) : descricao.risco === "externo" ? (
            <>
              <div className="pedido-rodape-esquerda">
                <button
                  className="botao botao-recusar-contorno"
                  type="button"
                  disabled={desabilitado}
                  aria-label={`Recusar ${rotuloPedido}`}
                  onClick={() => aoDecidir(false)}
                >
                  <X className="icone-sm" strokeWidth={1.75} aria-hidden />
                  Recusar
                </button>
              </div>
              <div className="pedido-rodape-direita">
                <button
                  className="botao botao-primario"
                  type="button"
                  disabled={desabilitado}
                  aria-label={`Aprovar ${rotuloPedido}`}
                  onClick={() => aoDecidir(true)}
                >
                  <Check className="icone-sm" strokeWidth={1.75} aria-hidden />
                  Aprovar
                </button>
              </div>
            </>
          ) : (
            <>
              <div className="pedido-rodape-esquerda">
                <button
                  className="botao"
                  type="button"
                  disabled={desabilitado}
                  aria-label={`Recusar ${rotuloPedido}`}
                  onClick={() => aoDecidir(false)}
                >
                  <X className="icone-sm" strokeWidth={1.75} aria-hidden />
                  Recusar
                </button>
              </div>
              <div className="pedido-rodape-direita">
                <button
                  className="botao botao-primario"
                  type="button"
                  disabled={desabilitado}
                  aria-label={`Aprovar ${rotuloPedido}`}
                  onClick={() => aoDecidir(true)}
                >
                  <Check className="icone-sm" strokeWidth={1.75} aria-hidden />
                  Aprovar
                </button>
              </div>
            </>
          )}
        </div>
      )}
    </article>
  );
}

/** Nome da nota sem a pasta e sem ".md". */
function nomeCurtoDaNota(caminho: string): string {
  const ultimo = caminho.split("/").pop() ?? caminho;
  return ultimo.toLowerCase().endsWith(".md") ? ultimo.slice(0, -3) : ultimo;
}

/** Badge semântica WCAG AA para o resultado de uma decisão. */
function SeloDecisao({ decisao }: { decisao: AprovacaoDecidida["decisao"] }) {
  const Icone = ICONES_DECISAO[decisao];
  return (
    <span className={`tag-decisao-pill tag-decisao-pill-${decisao}`}>
      {Icone && <Icone className="icone-sm" strokeWidth={1.75} aria-hidden />}
      {ROTULOS_DECISAO[decisao] ?? decisao}
    </span>
  );
}

/**
 * Tela Aprovações: fila de pedidos esperando decisão, edições propostas por agentes
 * (AIE-57) e histórico das decisões de hoje.
 */
export function TelaAprovacoes({ aoRevisarProposta }: { aoRevisarProposta?: (caminho: string) => void } = {}) {
  const [visao, setVisao] = useState<VisaoAprovacoes>("pendentes");
  const [pendentes, setPendentes] = useState<PedidoAprovacao[]>([]);
  const [propostas, setPropostas] = useState<Proposta[]>([]);
  const [dependencias, setDependencias] = useState<EstadoDependencia[]>([]);
  const [instalandoDep, setInstalandoDep] = useState<Record<string, string>>({});
  const [atualizacoes, setAtualizacoes] = useState<EstadoAtualizacoesOficiais>(() =>
    obterEstadoAtualizacoesOficiais(),
  );
  const [confirmandoAtualizacaoApp, setConfirmandoAtualizacaoApp] = useState(false);
  const [instalandoAtualizacaoApp, setInstalandoAtualizacaoApp] = useState(false);
  const [progressoAtualizacaoApp, setProgressoAtualizacaoApp] = useState<ProgressoDownloadAtualizacao | null>(null);
  const [atualizandoModuloId, setAtualizandoModuloId] = useState<string | null>(null);
  const [decididas, setDecididas] = useState<AprovacaoDecidida[]>([]);
  const [erro, setErro] = useState<string | null>(null);
  const [atualizando, setAtualizando] = useState(false);
  const [enviando, setEnviando] = useState<string | null>(null);
  const [confirmacao, setConfirmacao] = useState<string | null>(null);
  const montado = useRef(true);

  useEffect(() => {
    montado.current = true;
    return () => {
      montado.current = false;
    };
  }, []);

  const recarregar = useCallback(async (silencioso = true) => {
    if (!silencioso && montado.current) setAtualizando(true);
    try {
      const [lista, hoje, propostasAbertas] = await Promise.all([
        aprovacoesPendentes(),
        aprovacoesDecididas(),
        propostasListar().catch(() => [] as Proposta[]),
      ]);
      if (!montado.current) return;
      setPendentes(lista);
      setPropostas(propostasAbertas);
      setDecididas(hoje);
      setErro(null);
    } catch (e) {
      if (montado.current) setErro(mensagemDeErro(e));
    } finally {
      if (!silencioso && montado.current) setAtualizando(false);
    }
  }, []);

  useEffect(() => {
    void recarregar(true);
    const id = setInterval(() => void recarregar(true), INTERVALO_MS);
    return () => clearInterval(id);
  }, [recarregar]);

  // Um pedido novo aparece na hora, sem esperar o próximo ciclo.
  useEventoTauri(EVENTO_APROVACAO, () => {
    void recarregar(true);
  });

  async function decidir(pedido: PedidoAprovacao, aprovado: boolean) {
    setEnviando(pedido.id);
    setConfirmacao(null);
    try {
      const esperava = await decidirAprovacao(pedido.id, aprovado);
      if (montado.current) {
        setErro(null);
        setConfirmacao(
          !esperava
            ? "Este pedido já tinha sido decidido ou o prazo acabou. Nada foi enviado."
            : aprovado
              ? `Aprovado: ${pedido.tool}. O agente já pode continuar.`
              : `Recusado: ${pedido.tool}. O agente foi avisado.`,
        );
      }
    } catch (e) {
      if (montado.current) setErro(`Não consegui enviar a decisão: ${mensagemDeErro(e)}`);
    } finally {
      if (montado.current) setEnviando(null);
      avisarMudancaDeAprovacoes();
      await recarregar(true);
    }
  }

  useEffect(() => {
    void listarDependencias()
      .then(setDependencias)
      .catch(() => setDependencias([]));
  }, []);

  useEventoTauri<EventoProgressoDependencia>(EVENTO_PROGRESSO_DEPENDENCIA, (ev) => {
    setInstalandoDep((atual) => {
      if (ev.concluido) {
        const prox = { ...atual };
        delete prox[ev.id];
        return prox;
      }
      return { ...atual, [ev.id]: ev.etapa };
    });
    if (ev.concluido) {
      void listarDependencias()
        .then(setDependencias)
        .catch(() => undefined);
    }
  });

  useEffect(() => {
    const aoMudar = () => setAtualizacoes(obterEstadoAtualizacoesOficiais());
    window.addEventListener(EVENTO_ATUALIZACOES_MUDARAM, aoMudar);
    return () => window.removeEventListener(EVENTO_ATUALIZACOES_MUDARAM, aoMudar);
  }, []);

  async function instalarAtualizacaoApp() {
    setErro(null);
    setInstalandoAtualizacaoApp(true);
    setProgressoAtualizacaoApp({ baixadoBytes: 0, totalBytes: null, percentual: 0 });
    try {
      await baixarEInstalarAtualizacaoApp((p) => setProgressoAtualizacaoApp(p));
    } catch (e) {
      setInstalandoAtualizacaoApp(false);
      setConfirmandoAtualizacaoApp(false);
      setProgressoAtualizacaoApp(null);
      setErro(mensagemDeErro(e));
    }
  }

  async function instalarAtualizacaoModulo(mod: AtualizacaoModuloDisponivel) {
    setErro(null);
    setAtualizandoModuloId(mod.id);
    try {
      await atualizarModuloOpcional(mod);
      setConfirmacao(`Módulo ${mod.nome} atualizado para a versão ${mod.versao_nova}.`);
    } catch (e) {
      setErro(mensagemDeErro(e));
    } finally {
      setAtualizandoModuloId(null);
    }
  }

  async function instalarDep(dep: EstadoDependencia) {
    setErro(null);
    setInstalandoDep((atual) => ({ ...atual, [dep.id]: `Instalando ${dep.nome}...` }));
    try {
      await instalarDependencia(dep.id);
      setConfirmacao(`${dep.nome} instalado e pronto para uso.`);
      setDependencias(await listarDependencias());
    } catch (e) {
      setErro(mensagemDeErro(e));
    } finally {
      setInstalandoDep((atual) => {
        const prox = { ...atual };
        delete prox[dep.id];
        return prox;
      });
    }
  }

  const dependenciasAusentes = dependencias.filter((d) => !d.disponivel);
  const visoes: readonly VisaoScreenHeader[] = [
    { id: "pendentes", rotulo: `Pendentes (${pendentes.length})` },
    { id: "edicoes", rotulo: `Edições (${propostas.length})` },
    { id: "historico", rotulo: `Histórico (${decididas.length})` },
  ];

  const blocoPropostas = (
    <section className="aprovacoes-painel" aria-labelledby="titulo-propostas">
      <div className="aprovacoes-painel-cabecalho">
        <h2 id="titulo-propostas" className="aprovacoes-painel-titulo">
          <FilePen className="icone-sm" strokeWidth={1.75} aria-hidden />
          Edições propostas
        </h2>
        <span
          className={
            propostas.length > 0
              ? "aprovacoes-badge-contagem"
              : "aprovacoes-badge-contagem aprovacoes-badge-contagem-neutro"
          }
        >
          {propostas.length === 1 ? "1 pendente" : `${propostas.length} pendentes`}
        </span>
      </div>
      {propostas.length === 0 ? (
        <p className="legenda">Nenhuma edição proposta esperando revisão.</p>
      ) : (
        <div className="aprovacoes-decididas-lista">
          {propostas.map((proposta) => {
            const idTitulo = `proposta-${proposta.id}`;
            const nome = nomeCurtoDaNota(proposta.caminho);
            return (
              <article key={proposta.id} className="aprovacoes-proposta-item" aria-labelledby={idTitulo}>
                <h3 id={idTitulo} className="aprovacoes-proposta-nome">
                  {nome}
                </h3>
                <p className="legenda mono" title={proposta.caminho}>
                  {proposta.caminho}
                </p>
                {proposta.motivo && <p className="aprovacoes-proposta-motivo">{proposta.motivo}</p>}
                <p className="legenda tabular-nums">
                  Proposta por {proposta.origem} · {formatarMomento(proposta.criada_em)}
                </p>
                {aoRevisarProposta && (
                  <button
                    className="botao botao-revisar-proposta"
                    type="button"
                    aria-label={`Revisar a edição proposta para ${nome}`}
                    onClick={() => aoRevisarProposta(proposta.caminho)}
                  >
                    <FilePen className="icone-sm" strokeWidth={1.75} aria-hidden />
                    Revisar diff na nota
                  </button>
                )}
              </article>
            );
          })}
        </div>
      )}
    </section>
  );

  const blocoDecididasLateral = (
    <section className="aprovacoes-painel" aria-labelledby="titulo-decididas">
      <div className="aprovacoes-painel-cabecalho">
        <h2 id="titulo-decididas" className="aprovacoes-painel-titulo">
          <History className="icone-sm" strokeWidth={1.75} aria-hidden />
          Decididas hoje
        </h2>
        {decididas.length > LIMITE_DECIDIDAS_LATERAL && (
          <button
            type="button"
            className="botao botao-discreto"
            onClick={() => setVisao("historico")}
          >
            Ver todas ({decididas.length})
          </button>
        )}
      </div>
      {decididas.length === 0 ? (
        <p className="legenda">Nenhuma decisão registrada hoje.</p>
      ) : (
        <div className="aprovacoes-decididas-lista">
          {decididas.slice(0, LIMITE_DECIDIDAS_LATERAL).map((d) => {
            const ctx = extrairContextoArgumentos(d.pedido.resumo_args);
            const origem = ctx.host ?? d.pedido.projeto ?? "Cofre";
            return (
              <div key={`${d.pedido.id}-${d.decidido_em}`} className="aprovacoes-decidida-item">
                <div className="aprovacoes-decidida-info">
                  <span className="aprovacoes-decidida-tool mono" title={d.pedido.tool}>
                    {d.pedido.tool}
                  </span>
                  <span className="aprovacoes-decidida-meta">
                    {formatarMomento(d.decidido_em)} · {origem} · {d.pedido.agente}
                  </span>
                </div>
                <SeloDecisao decisao={d.decisao} />
              </div>
            );
          })}
        </div>
      )}
    </section>
  );

  const tabelaHistoricoCompleta = (
    <section className="aprovacoes-painel" aria-labelledby="titulo-historico-completo">
      <div className="aprovacoes-painel-cabecalho">
        <h2 id="titulo-historico-completo" className="aprovacoes-painel-titulo">
          <History className="icone-sm" strokeWidth={1.75} aria-hidden />
          Decididas hoje ({decididas.length})
        </h2>
      </div>
      {decididas.length === 0 ? (
        <p className="legenda">Nenhuma decisão hoje.</p>
      ) : (
        <div className="tabela-rolagem">
          <table className="tabela">
            <thead>
              <tr>
                <th>Hora</th>
                <th>Agente</th>
                <th>Tool</th>
                <th>Projeto</th>
                <th>Sessão</th>
                <th>Decisão</th>
              </tr>
            </thead>
            <tbody>
              {decididas.map((d) => (
                <tr key={`${d.pedido.id}-${d.decidido_em}`}>
                  <td className="tabular-nums">{formatarMomento(d.decidido_em)}</td>
                  <td>{d.pedido.agente}</td>
                  <td className="mono">{d.pedido.tool}</td>
                  <td className="mono">{d.pedido.projeto ?? "-"}</td>
                  <td className="mono" title={d.pedido.sessao}>
                    {resumirSessao(d.pedido.sessao)}
                  </td>
                  <td>
                    <SeloDecisao decisao={d.decisao} />
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </section>
  );

  const blocoAtualizacoesEDependencias = (
    <>
      {(atualizacoes.app || atualizacoes.modulos.length > 0) && (
        <section className="aprovacoes-coluna-principal" aria-labelledby="titulo-atualizacoes">
          <h2 id="titulo-atualizacoes" className="aprovacoes-secao-titulo">
            Atualizações disponíveis
          </h2>
          <div className="aprovacoes-lista">
            {atualizacoes.app && (
              <article className="cartao-pedido">
                <h3>AI Ecosystem {atualizacoes.app.versao}</h3>
                {atualizacoes.app.notas && <p className="legenda texto-quebra-linhas">{atualizacoes.app.notas}</p>}
                {instalandoAtualizacaoApp && progressoAtualizacaoApp && (
                  <p className="legenda tabular-nums" role="status">
                    Baixando:{" "}
                    {progressoAtualizacaoApp.percentual !== null ? `${progressoAtualizacaoApp.percentual}% · ` : ""}
                    {formatarMegabytes(progressoAtualizacaoApp.baixadoBytes)}
                    {progressoAtualizacaoApp.totalBytes
                      ? ` de ${formatarMegabytes(progressoAtualizacaoApp.totalBytes)}`
                      : ""}
                  </p>
                )}
                {confirmandoAtualizacaoApp ? (
                  <div className="linha-botoes linha-botoes-fim">
                    <button
                      className="botao"
                      type="button"
                      disabled={instalandoAtualizacaoApp}
                      onClick={() => setConfirmandoAtualizacaoApp(false)}
                    >
                      Cancelar
                    </button>
                    <button
                      className="botao botao-primario"
                      type="button"
                      disabled={instalandoAtualizacaoApp}
                      onClick={() => void instalarAtualizacaoApp()}
                    >
                      <Download className="icone-sm" strokeWidth={1.75} aria-hidden />
                      {instalandoAtualizacaoApp
                        ? "Baixando e instalando..."
                        : "Salvar notas abertas, fechar e reiniciar atualizado"}
                    </button>
                  </div>
                ) : (
                  <div className="linha-botoes linha-botoes-fim">
                    <button
                      className="botao botao-primario"
                      type="button"
                      disabled={instalandoAtualizacaoApp}
                      onClick={() => setConfirmandoAtualizacaoApp(true)}
                    >
                      <Download className="icone-sm" strokeWidth={1.75} aria-hidden />
                      Atualizar agora
                    </button>
                  </div>
                )}
              </article>
            )}

            {atualizacoes.modulos.map((mod) => (
              <article key={mod.id} className="cartao-pedido">
                <h3>
                  {mod.nome} ({mod.versao_atual} → {mod.versao_nova})
                </h3>
                <p className="legenda">Nova versão do módulo opcional disponível no catálogo oficial.</p>
                <div className="linha-botoes linha-botoes-fim">
                  <button
                    className="botao botao-primario"
                    type="button"
                    disabled={atualizandoModuloId !== null}
                    onClick={() => void instalarAtualizacaoModulo(mod)}
                  >
                    <Download className="icone-sm" strokeWidth={1.75} aria-hidden />
                    {atualizandoModuloId === mod.id ? "Atualizando..." : `Atualizar ${mod.nome}`}
                  </button>
                </div>
              </article>
            ))}
          </div>
        </section>
      )}

      {dependenciasAusentes.length > 0 && (
        <section className="aprovacoes-coluna-principal" aria-labelledby="titulo-dependencias">
          <h2 id="titulo-dependencias" className="aprovacoes-secao-titulo">
            Dependências ausentes
          </h2>
          <div className="aprovacoes-lista">
            {dependenciasAusentes.map((dep) => {
              const etapa = instalandoDep[dep.id];
              return (
                <article key={dep.id} className="cartao-pedido">
                  <h3>{dep.nome}</h3>
                  <p className="legenda">{dep.motivo}</p>
                  {etapa && (
                    <p className="legenda" role="status">
                      {etapa}
                    </p>
                  )}
                  {dep.erro && !etapa && (
                    <p className="erro" role="alert">
                      {dep.erro}
                    </p>
                  )}
                  {dep.instalavel_no_app && (
                    <div className="linha-botoes linha-botoes-fim">
                      <button
                        className="botao botao-primario"
                        type="button"
                        disabled={Boolean(etapa)}
                        onClick={() => void instalarDep(dep)}
                      >
                        <Download className="icone-sm" strokeWidth={1.75} aria-hidden />
                        {etapa ? "Instalando..." : `Instalar ${dep.nome}`}
                      </button>
                    </div>
                  )}
                </article>
              );
            })}
          </div>
        </section>
      )}
    </>
  );

  return (
    <div className="layout-modulo">
      <div className="layout-modulo-grade">
        <main className="layout-modulo-principal">
          <ScreenHeader
            titulo="Aprovações"
            icone={
              <span className="aprovacoes-header-icone">
                <ShieldAlert className="icone-md" strokeWidth={1.75} aria-hidden />
              </span>
            }
            selo={
              pendentes.length > 0 ? (
                <span className="aprovacoes-selo-pendentes">
                  <Clock className="icone-sm" strokeWidth={1.75} aria-hidden />
                  {pendentes.length === 1 ? "1 pendente" : `${pendentes.length} pendentes`}
                </span>
              ) : (
                <span className="aprovacoes-selo-pendentes aprovacoes-selo-pendentes-ok">
                  <Check className="icone-sm" strokeWidth={1.75} aria-hidden />
                  Tudo em dia
                </span>
              )
            }
            visoes={visoes}
            visaoAtiva={visao}
            aoMudarVisao={(id) => setVisao(id as VisaoAprovacoes)}
            acoes={
              <button
                type="button"
                className="botao aprovacoes-botao-atualizar"
                aria-label="Atualizar fila de aprovações"
                title="Atualizar agora"
                disabled={atualizando}
                onClick={() => void recarregar(false)}
              >
                <RefreshCw
                  className={atualizando ? "icone-sm aprovacoes-girando" : "icone-sm"}
                  strokeWidth={1.75}
                  aria-hidden
                />
              </button>
            }
          />

          <div className="layout-modulo-corpo">
            {erro && (
              <div className="aprovacoes-banner-erro" role="alert">
                <span className="aprovacoes-banner-erro-texto">
                  <AlertCircle className="icone-sm" strokeWidth={1.75} aria-hidden />
                  {erro}
                </span>
                <button type="button" className="botao" onClick={() => void recarregar(false)}>
                  Tentar novamente
                </button>
              </div>
            )}

            <div role="status" aria-live="polite">
              {confirmacao && (
                <p className="aprovacoes-banner-status">
                  <Check className="icone-sm" strokeWidth={1.75} aria-hidden />
                  {confirmacao}
                </p>
              )}
            </div>

            {visao === "pendentes" && (
              <div className="aprovacoes-grade">
                <div className="aprovacoes-coluna-principal">
                  <section className="aprovacoes-coluna-principal" aria-labelledby="titulo-esperando">
                    <div className="aprovacoes-secao-topo">
                      <div className="aprovacoes-secao-titulos">
                        <h2 id="titulo-esperando" className="aprovacoes-secao-titulo">
                          Esperando sua decisão
                        </h2>
                        <p className="legenda tabular-nums">
                          {pendentes.length > 0
                            ? `Mostrando ${pendentes.length} ${pendentes.length === 1 ? "pedido" : "pedidos"} · Sem resposta em 2 min, a chamada é recusada automaticamente.`
                            : "Sem resposta em 2 min, qualquer chamada pendente é recusada automaticamente."}
                        </p>
                      </div>
                      <span className="aprovacoes-selo-tempo-real">
                        <Radio className="icone-sm" strokeWidth={1.75} aria-hidden />
                        Tempo real
                      </span>
                    </div>

                    {pendentes.length === 0 ? (
                      <div className="aprovacoes-vazio">
                        <span className="aprovacoes-vazio-icone">
                          <ShieldCheck className="icone-md" strokeWidth={1.75} aria-hidden />
                        </span>
                        <p className="aprovacoes-vazio-titulo">Nenhum pedido esperando decisão</p>
                        <p className="legenda">
                          Quando um agente solicitar permissão para uma ação sensível, ela aparecerá aqui em tempo real.
                        </p>
                      </div>
                    ) : (
                      <div className="aprovacoes-lista">
                        {pendentes.map((pedido) => (
                          <CartaoPedido
                            key={pedido.id}
                            pedido={pedido}
                            enviando={enviando === pedido.id}
                            aoDecidir={(aprovado) => void decidir(pedido, aprovado)}
                          />
                        ))}
                      </div>
                    )}
                  </section>

                  {blocoAtualizacoesEDependencias}
                </div>

                <aside className="aprovacoes-coluna-lateral" aria-label="Resumo lateral de edições e decisões">
                  {blocoPropostas}
                  {blocoDecididasLateral}
                </aside>
              </div>
            )}

            {visao === "edicoes" && <div className="aprovacoes-coluna-principal">{blocoPropostas}</div>}

            {visao === "historico" && <div className="aprovacoes-coluna-principal">{tabelaHistoricoCompleta}</div>}
          </div>
        </main>
      </div>
    </div>
  );
}
