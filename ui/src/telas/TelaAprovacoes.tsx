import { useCallback, useEffect, useRef, useState } from "react";
import { Check, Clock, Download, FilePen, X } from "lucide-react";
import {
  aoMudarProgressoDependencia,
  aoPedirAprovacao,
  aprovacoesDecididas,
  aprovacoesPendentes,
  decidirAprovacao,
  instalarDependencia,
  listarDependencias,
  mensagemDeErro,
  type AprovacaoDecidida,
  type EstadoDependencia,
  type PedidoAprovacao,
} from "../api";
import { PrazoAprovacao, usePrazoAprovacao } from "../componentes/PrazoAprovacao";
import { propostasListar, type Proposta } from "../editor/apiNotas";
import { ResumoPedidoAprovacao } from "../componentes/ResumoPedidoAprovacao";
import { avisarMudancaDeAprovacoes, descreverPedido } from "../componentes/pedidoAprovacao";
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
import { LayoutModulo } from "./comum/LayoutModulo";

const INTERVALO_MS = 3000;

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

/** Cartão de um pedido esperando decisão, com prazo, efeito e botões que dizem qual pedido decidem. */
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
  // Ação de risco: o botão seguro (Recusar) ganha o destaque, como no modal.
  const { risco } = descreverPedido(pedido.tool);
  const cuidado = risco === "destrutivo" || risco === "externo" || risco === "indefinido";
  return (
    <article className="cartao-pedido" aria-labelledby={idTitulo}>
      <ResumoPedidoAprovacao pedido={pedido} idTitulo={idTitulo} Titulo="h3" />
      <PrazoAprovacao restante={restante} />
      <div className="linha-botoes linha-botoes-fim">
        <button
          className={cuidado ? "botao botao-primario" : "botao"}
          type="button"
          disabled={enviando || restante <= 0}
          aria-label={`Recusar ${rotuloPedido}`}
          onClick={() => aoDecidir(false)}
        >
          <X className="icone-sm" strokeWidth={1.75} aria-hidden />
          Recusar
        </button>
        <button
          className={cuidado ? "botao" : "botao botao-primario"}
          type="button"
          disabled={enviando || restante <= 0}
          aria-label={`Aprovar ${rotuloPedido}`}
          onClick={() => aoDecidir(true)}
        >
          <Check className="icone-sm" strokeWidth={1.75} aria-hidden />
          Aprovar
        </button>
      </div>
    </article>
  );
}

/** Nome da nota sem a pasta e sem ".md". */
function nomeCurtoDaNota(caminho: string): string {
  const ultimo = caminho.split("/").pop() ?? caminho;
  return ultimo.toLowerCase().endsWith(".md") ? ultimo.slice(0, -3) : ultimo;
}

/**
 * Tela Aprovações: pedidos esperando decisão, edições propostas por agentes
 * (AIE-57) e a tabela das decididas hoje.
 */
export function TelaAprovacoes({ aoRevisarProposta }: { aoRevisarProposta?: (caminho: string) => void } = {}) {
  const [pendentes, setPendentes] = useState<PedidoAprovacao[]>([]);
  const [propostas, setPropostas] = useState<Proposta[]>([]);
  const [dependencias, setDependencias] = useState<EstadoDependencia[]>([]);
  const [instalandoDep, setInstalandoDep] = useState<Record<string, string>>({});
  const [atualizacoes, setAtualizacoes] = useState<EstadoAtualizacoesOficiais>(() =>
    obterEstadoAtualizacoesOficiais(),
  );
  const [confirmandoUpdateApp, setConfirmandoUpdateApp] = useState(false);
  const [instalandoUpdateApp, setInstalandoUpdateApp] = useState(false);
  const [progressoUpdateApp, setProgressoUpdateApp] = useState<ProgressoDownloadAtualizacao | null>(null);
  const [atualizandoModuloId, setAtualizandoModuloId] = useState<string | null>(null);
  const [decididas, setDecididas] = useState<AprovacaoDecidida[]>([]);
  const [erro, setErro] = useState<string | null>(null);
  const [enviando, setEnviando] = useState<string | null>(null);
  const [confirmacao, setConfirmacao] = useState<string | null>(null);
  const montado = useRef(true);

  useEffect(() => {
    montado.current = true;
    return () => {
      montado.current = false;
    };
  }, []);

  const recarregar = useCallback(async () => {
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
    }
  }, []);

  useEffect(() => {
    void recarregar();
    const id = setInterval(() => void recarregar(), INTERVALO_MS);
    return () => clearInterval(id);
  }, [recarregar]);

  // Um pedido novo aparece na hora, sem esperar o próximo ciclo.
  useEffect(() => {
    let ativo = true;
    let parar: (() => void) | null = null;
    aoPedirAprovacao(() => {
      if (ativo) void recarregar();
    })
      .then((p) => {
        if (ativo) {
          parar = p;
        } else {
          p();
        }
      })
      .catch(() => undefined);
    return () => {
      ativo = false;
      parar?.();
    };
  }, [recarregar]);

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
      await recarregar();
    }
  }

  useEffect(() => {
    void listarDependencias()
      .then(setDependencias)
      .catch(() => setDependencias([]));
    let parar: (() => void) | null = null;
    void aoMudarProgressoDependencia((ev) => {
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
    }).then((fn) => {
      parar = fn;
    });
    return () => {
      parar?.();
    };
  }, []);

  useEffect(() => {
    const aoMudar = () => setAtualizacoes(obterEstadoAtualizacoesOficiais());
    window.addEventListener(EVENTO_ATUALIZACOES_MUDARAM, aoMudar);
    return () => window.removeEventListener(EVENTO_ATUALIZACOES_MUDARAM, aoMudar);
  }, []);

  async function instalarUpdateApp() {
    setErro(null);
    setInstalandoUpdateApp(true);
    setProgressoUpdateApp({ baixadoBytes: 0, totalBytes: null, percentual: 0 });
    try {
      await baixarEInstalarAtualizacaoApp((p) => setProgressoUpdateApp(p));
    } catch (e) {
      setInstalandoUpdateApp(false);
      setConfirmandoUpdateApp(false);
      setProgressoUpdateApp(null);
      setErro(mensagemDeErro(e));
    }
  }

  async function instalarUpdateModulo(mod: AtualizacaoModuloDisponivel) {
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

  const principal = (
    <>
      {erro && (
        <p className="erro" role="alert">
          {erro}
        </p>
      )}
      <p className="texto-sucesso texto-sucesso-linha" role="status">
        {confirmacao}
      </p>

      {(atualizacoes.app || atualizacoes.modulos.length > 0) && (
        <section className="secao-aprovacoes" aria-labelledby="titulo-atualizacoes">
          <h2 id="titulo-atualizacoes">Atualizações disponíveis</h2>
          <div className="lista-aprovacoes">
            {atualizacoes.app && (
              <article className="cartao-pedido">
                <h3>AI Ecosystem {atualizacoes.app.versao}</h3>
                {atualizacoes.app.notas && (
                  <pre className="legenda" style={{ whiteSpace: "pre-wrap", fontFamily: "inherit" }}>
                    {atualizacoes.app.notas}
                  </pre>
                )}
                {instalandoUpdateApp && progressoUpdateApp && (
                  <p className="legenda" role="status">
                    Baixando:{" "}
                    {progressoUpdateApp.percentual !== null ? `${progressoUpdateApp.percentual}% · ` : ""}
                    {formatarMegabytes(progressoUpdateApp.baixadoBytes)}
                    {progressoUpdateApp.totalBytes ? ` de ${formatarMegabytes(progressoUpdateApp.totalBytes)}` : ""}
                  </p>
                )}
                {confirmandoUpdateApp ? (
                  <div className="linha-botoes linha-botoes-fim">
                    <button
                      className="botao"
                      type="button"
                      disabled={instalandoUpdateApp}
                      onClick={() => setConfirmandoUpdateApp(false)}
                    >
                      Cancelar
                    </button>
                    <button
                      className="botao botao-primario"
                      type="button"
                      disabled={instalandoUpdateApp}
                      onClick={() => void instalarUpdateApp()}
                    >
                      <Download className="icone-sm" strokeWidth={1.75} aria-hidden />
                      {instalandoUpdateApp
                        ? "Baixando e instalando..."
                        : "Salvar notas abertas, fechar e reiniciar atualizado"}
                    </button>
                  </div>
                ) : (
                  <div className="linha-botoes linha-botoes-fim">
                    <button
                      className="botao botao-primario"
                      type="button"
                      disabled={instalandoUpdateApp}
                      onClick={() => setConfirmandoUpdateApp(true)}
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
                    onClick={() => void instalarUpdateModulo(mod)}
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
        <section className="secao-aprovacoes" aria-labelledby="titulo-dependencias">
          <h2 id="titulo-dependencias">Dependências ausentes</h2>
          <div className="lista-aprovacoes">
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

      <section className="secao-aprovacoes" aria-labelledby="titulo-esperando">
        <h2 id="titulo-esperando">Esperando por você</h2>
        {pendentes.length === 0 ? (
          <p className="legenda">Nenhum pedido esperando.</p>
        ) : (
          <div className="lista-aprovacoes">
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

      <section className="secao-aprovacoes" aria-labelledby="titulo-propostas">
        <h2 id="titulo-propostas">Edições propostas</h2>
        {propostas.length === 0 ? (
          <p className="legenda">Nenhuma edição proposta esperando revisão.</p>
        ) : (
          <div className="lista-aprovacoes">
            {propostas.map((proposta) => {
              const idTitulo = `proposta-${proposta.id}`;
              const nome = nomeCurtoDaNota(proposta.caminho);
              return (
                <article key={proposta.id} className="cartao-pedido" aria-labelledby={idTitulo}>
                  <h3 id={idTitulo}>
                    <FilePen className="icone-sm" strokeWidth={1.75} aria-hidden /> {nome}
                  </h3>
                  <p className="legenda mono" title={proposta.caminho}>
                    {proposta.caminho}
                  </p>
                  <p className="legenda">
                    Proposta por {proposta.origem} em {formatarMomento(proposta.criada_em)}
                  </p>
                  {proposta.motivo && <p>{proposta.motivo}</p>}
                  {aoRevisarProposta && (
                    <div className="linha-botoes linha-botoes-fim">
                      <button
                        className="botao botao-primario"
                        type="button"
                        aria-label={`Revisar a edição proposta para ${nome}`}
                        onClick={() => aoRevisarProposta(proposta.caminho)}
                      >
                        <FilePen className="icone-sm" strokeWidth={1.75} aria-hidden />
                        Revisar edição
                      </button>
                    </div>
                  )}
                </article>
              );
            })}
          </div>
        )}
      </section>

      <section className="secao-aprovacoes" aria-labelledby="titulo-decididas">
        <h2 id="titulo-decididas">Decididas hoje</h2>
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
                {decididas.map((d) => {
                  const Icone = ICONES_DECISAO[d.decisao];
                  return (
                    <tr key={`${d.pedido.id}-${d.decidido_em}`}>
                      <td>{formatarMomento(d.decidido_em)}</td>
                      <td>{d.pedido.agente}</td>
                      <td className="mono">{d.pedido.tool}</td>
                      <td className="mono">{d.pedido.projeto ?? "-"}</td>
                      <td className="mono" title={d.pedido.sessao}>
                        {resumirSessao(d.pedido.sessao)}
                      </td>
                      <td>
                        <span className={`tag tag-decisao tag-decisao-${d.decisao}`}>
                          {Icone && <Icone className="icone-sm" strokeWidth={1.75} aria-hidden />}
                          {ROTULOS_DECISAO[d.decisao] ?? d.decisao}
                        </span>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
      </section>
    </>
  );

  return <LayoutModulo titulo="Aprovações" principal={principal} />;
}
