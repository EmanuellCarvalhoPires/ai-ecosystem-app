import { useCallback, useEffect, useMemo, useState } from "react";
import { Eye, Layers, Lock, Pencil, Plus, ShieldCheck, Trash2 } from "lucide-react";
import { EsqueletoLinhas } from "./PecasEnvironmentKeys";
import "../../estilos/segredos.css";
import { mensagemDeErro } from "../../api";
import { confirmar } from "../../componentes/DialogoConfirmacao";
import { formatarMomento } from "../../formatos";
import { ModalAgrupamento } from "./ModalAgrupamento";
import { ModalNovoTipo } from "./ModalNovoTipo";
import {
  contarAgrupamentosPorTipo,
  filtrarAgrupamentos,
  motivoBloqueioExclusaoTipo,
  rotuloSensibilidade,
} from "./agrupamentos";
import {
  listarAgrupamentos,
  listarTiposAgrupamento,
  removerAgrupamento,
  removerTipoAgrupamento,
  type AgrupamentoResumo,
  type CampoResumo,
  type DefinicaoTipo,
  type Sensibilidade,
} from "./apiAgrupamentos";

const MASCARA_PROTEGIDA = "••••••••";
const OPCOES_SENSIBILIDADE: readonly Sensibilidade[] = ["token", "dado_pessoal", "visivel"];

export interface PropsSecaoAgrupamentos {
  aoMudar?: () => Promise<void> | void;
}

function IconeSensibilidade({ sensibilidade }: { sensibilidade: Sensibilidade }) {
  switch (sensibilidade) {
    case "token":
      return <Lock className="icone-sm" strokeWidth={1.75} aria-hidden />;
    case "dado_pessoal":
      return <ShieldCheck className="icone-sm" strokeWidth={1.75} aria-hidden />;
    case "visivel":
      return <Eye className="icone-sm" strokeWidth={1.75} aria-hidden />;
  }
}

function renderizarValorCampo(campo: CampoResumo) {
  if (campo.sensibilidade === "visivel") {
    if (!campo.preenchido || campo.valor_visivel === null) {
      return <span className="legenda">Não preenchido</span>;
    }
    return <code className="mono">{campo.valor_visivel}</code>;
  }

  if (!campo.preenchido) {
    return <span className="legenda">Não preenchido</span>;
  }

  return (
    <span className="mono agrupamento-campo-mascara" aria-label="Valor protegido">
      {MASCARA_PROTEGIDA}
    </span>
  );
}

export function SecaoAgrupamentos({ aoMudar }: PropsSecaoAgrupamentos) {
  const [agrupamentos, setAgrupamentos] = useState<AgrupamentoResumo[]>([]);
  const [tipos, setTipos] = useState<DefinicaoTipo[]>([]);
  const [carregando, setCarregando] = useState(true);
  const [erro, setErro] = useState<string | null>(null);
  const [sucesso, setSucesso] = useState<string | null>(null);

  const [busca, setBusca] = useState("");
  const [filtroTipo, setFiltroTipo] = useState("");
  const [filtroSensibilidade, setFiltroSensibilidade] = useState<"" | Sensibilidade>("");

  const [modalAgrupamentoAberto, setModalAgrupamentoAberto] = useState(false);
  const [agrupamentoEditando, setAgrupamentoEditando] = useState<AgrupamentoResumo | null>(null);
  const [modalNovoTipoAberto, setModalNovoTipoAberto] = useState(false);

  const carregar = useCallback(async () => {
    setCarregando(true);
    try {
      const [listaAgrupamentos, listaTipos] = await Promise.all([
        listarAgrupamentos(),
        listarTiposAgrupamento(),
      ]);
      setAgrupamentos(listaAgrupamentos);
      setTipos(listaTipos);
      setErro(null);
    } catch (e) {
      setErro(mensagemDeErro(e));
    } finally {
      setCarregando(false);
    }
  }, []);

  useEffect(() => {
    void carregar();
  }, [carregar]);

  const mapaTipos = useMemo(() => {
    const mapa = new Map<string, DefinicaoTipo>();
    for (const t of tipos) {
      mapa.set(t.id, t);
    }
    return mapa;
  }, [tipos]);

  const contagemPorTipo = useMemo(
    () => contarAgrupamentosPorTipo(agrupamentos),
    [agrupamentos],
  );

  const agrupamentosFiltrados = useMemo(
    () => filtrarAgrupamentos(agrupamentos, busca, filtroTipo, filtroSensibilidade),
    [agrupamentos, busca, filtroTipo, filtroSensibilidade],
  );

  function abrirCriacao() {
    setSucesso(null);
    setErro(null);
    setAgrupamentoEditando(null);
    setModalAgrupamentoAberto(true);
  }

  function abrirEdicao(agrupamento: AgrupamentoResumo) {
    setSucesso(null);
    setErro(null);
    setAgrupamentoEditando(agrupamento);
    setModalAgrupamentoAberto(true);
  }

  async function aoSalvarAgrupamento(salvo: AgrupamentoResumo, editado: boolean) {
    await carregar();
    await aoMudar?.();
    setSucesso(
      editado
        ? `Agrupamento "${salvo.nome}" atualizado.`
        : `Agrupamento "${salvo.nome}" criado.`,
    );
  }

  async function excluirAgrupamento(agrupamento: AgrupamentoResumo) {
    const confirmado = await confirmar({
      titulo: "Excluir agrupamento",
      mensagem: `Excluir o agrupamento "${agrupamento.nome}" e todos os seus campos do cofre? Esta ação não pode ser desfeita.`,
      rotuloConfirmar: "Excluir agrupamento",
      perigosa: true,
    });
    if (!confirmado) return;

    setErro(null);
    setSucesso(null);
    try {
      await removerAgrupamento(agrupamento.id);
      await carregar();
      await aoMudar?.();
      setSucesso(`Agrupamento "${agrupamento.nome}" excluído.`);
    } catch (e) {
      setErro(mensagemDeErro(e));
    }
  }

  async function aoCriarTipo(criado: DefinicaoTipo) {
    await carregar();
    await aoMudar?.();
    setSucesso(`Tipo "${criado.nome}" criado.`);
  }

  async function excluirTipo(tipo: DefinicaoTipo) {
    if (tipo.predefinido) return;
    const emUso = contagemPorTipo.get(tipo.id.toLowerCase()) ?? 0;
    const motivo = motivoBloqueioExclusaoTipo(tipo, emUso);
    if (motivo) {
      setErro(motivo);
      setSucesso(null);
      return;
    }
    const confirmado = await confirmar({
      titulo: "Excluir tipo personalizado",
      mensagem: `Excluir o tipo "${tipo.nome}" (${tipo.id})? Esta ação não pode ser desfeita.`,
      rotuloConfirmar: "Excluir tipo",
      perigosa: true,
    });
    if (!confirmado) return;

    setErro(null);
    setSucesso(null);
    try {
      await removerTipoAgrupamento(tipo.id);
      await carregar();
      await aoMudar?.();
      setSucesso(`Tipo "${tipo.nome}" excluído.`);
    } catch (e) {
      setErro(mensagemDeErro(e));
    }
  }

  return (
    <section className="secao" id="seg-agrupamentos">
      <div className="agrupamentos-barra">
        <div>
          <h2>Agrupamentos</h2>
          <p className="legenda">
            Conjuntos tipados de credenciais, dados pessoais e configurações no cofre.
          </p>
        </div>
        <div className="linha-botoes">
          <button
            type="button"
            className="botao"
            onClick={() => {
              setSucesso(null);
              setErro(null);
              setModalNovoTipoAberto(true);
            }}
          >
            <Layers className="icone-sm" strokeWidth={1.75} aria-hidden />
            Novo tipo
          </button>
          <button type="button" className="botao botao-primario" onClick={abrirCriacao}>
            <Plus className="icone-sm" strokeWidth={1.75} aria-hidden />
            Novo agrupamento
          </button>
        </div>
      </div>

      {erro && (
        <p className="erro" role="alert">
          {erro}
        </p>
      )}
      <p className="texto-sucesso texto-sucesso-linha" role="status">
        {sucesso}
      </p>

      {agrupamentos.length > 0 && (
      <div className="agrupamentos-filtros">
        <label className="grupo-campo">
          <span className="rotulo">Buscar agrupamento</span>
          <input
            className="campo"
            type="search"
            autoComplete="off"
            placeholder="Filtrar por nome, descrição, campo ou valor visível"
            value={busca}
            onChange={(e) => setBusca(e.target.value)}
          />
        </label>

        <label className="grupo-campo">
          <span className="rotulo">Tipo</span>
          <select
            className="campo"
            value={filtroTipo}
            onChange={(e) => setFiltroTipo(e.target.value)}
          >
            <option value="">Todos os tipos</option>
            {tipos.map((t) => (
              <option key={t.id} value={t.id}>
                {t.nome}
              </option>
            ))}
          </select>
        </label>

        <label className="grupo-campo">
          <span className="rotulo">Sensibilidade</span>
          <select
            className="campo"
            value={filtroSensibilidade}
            onChange={(e) => setFiltroSensibilidade(e.target.value as "" | Sensibilidade)}
          >
            <option value="">Todas</option>
            {OPCOES_SENSIBILIDADE.map((s) => (
              <option key={s} value={s}>
                {rotuloSensibilidade(s)}
              </option>
            ))}
          </select>
        </label>

        {(busca.trim() !== "" || filtroTipo !== "" || filtroSensibilidade !== "") && (
          <button
            type="button"
            className="botao"
            onClick={() => {
              setBusca("");
              setFiltroTipo("");
              setFiltroSensibilidade("");
            }}
          >
            Limpar filtros
          </button>
        )}
      </div>
      )}

      {carregando && agrupamentos.length === 0 && <EsqueletoLinhas linhas={3} />}

      {!carregando && agrupamentos.length === 0 && (
        <div className="env-vazio">
          <Layers className="icone-lg" strokeWidth={1.75} aria-hidden />
          <strong>Nenhum agrupamento no cofre ainda</strong>
          <p className="legenda">
            Um agrupamento junta os dados de uma empresa, pessoa ou API num só lugar. Escolha um
            dos tipos abaixo ou crie o seu.
          </p>
          <button type="button" className="botao" onClick={abrirCriacao}>
            <Plus className="icone-sm" strokeWidth={1.75} aria-hidden />
            Criar o primeiro agrupamento
          </button>
        </div>
      )}

      {agrupamentos.length > 0 && agrupamentosFiltrados.length === 0 && (
        <p className="legenda">Nenhum agrupamento corresponde aos filtros selecionados.</p>
      )}

      {agrupamentosFiltrados.length > 0 && (
        <div className="agrupamentos-lista">
          {agrupamentosFiltrados.map((agrupamento) => {
            const tipo = mapaTipos.get(agrupamento.tipo_id);
            return (
              <article key={agrupamento.id} className="agrupamento-cartao">
                <div className="agrupamento-cartao-topo">
                  <div className="agrupamento-cartao-identidade">
                    <div className="agrupamento-cartao-titulo">
                      <strong className="mono">{agrupamento.nome}</strong>
                      <span className="tag">{tipo?.nome ?? agrupamento.tipo_id}</span>
                    </div>
                    {agrupamento.descricao && (
                      <p className="legenda">{agrupamento.descricao}</p>
                    )}
                    <p className="legenda">
                      Atualizado em {formatarMomento(agrupamento.atualizado_em)}
                    </p>
                  </div>

                  <div className="linha-botoes">
                    <button
                      type="button"
                      className="botao"
                      aria-label={`Editar o agrupamento ${agrupamento.nome}`}
                      onClick={() => abrirEdicao(agrupamento)}
                    >
                      <Pencil className="icone-sm" strokeWidth={1.75} aria-hidden />
                      Editar
                    </button>
                    <button
                      type="button"
                      className="botao"
                      aria-label={`Excluir o agrupamento ${agrupamento.nome}`}
                      onClick={() => void excluirAgrupamento(agrupamento)}
                    >
                      <Trash2 className="icone-sm" strokeWidth={1.75} aria-hidden />
                      Excluir
                    </button>
                  </div>
                </div>

                {agrupamento.campos.length > 0 && (
                  <div className="agrupamento-campos">
                    {agrupamento.campos.map((campo) => (
                      <div key={campo.chave} className="agrupamento-campo-linha">
                        <div className="agrupamento-campo-meta">
                          <div className="agrupamento-campo-cabecalho">
                            <span className="rotulo">{campo.rotulo || campo.chave}</span>
                            <span className="legenda mono">{campo.chave}</span>
                            <span className="tag">{campo.tipo_valor}</span>
                            <span
                              className={`selo-sensibilidade selo-sensibilidade-${campo.sensibilidade}`}
                            >
                              <IconeSensibilidade sensibilidade={campo.sensibilidade} />
                              {rotuloSensibilidade(campo.sensibilidade)}
                            </span>
                          </div>
                          {campo.descricao && <span className="legenda">{campo.descricao}</span>}
                        </div>

                        <div className="agrupamento-campo-valor">
                          {renderizarValorCampo(campo)}
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </article>
            );
          })}
        </div>
      )}

      <div className="secao">
        <h3>Tipos de agrupamento</h3>
        {tipos.length === 0 && !carregando && (
          <p className="legenda">Nenhum tipo de agrupamento disponível.</p>
        )}

        {tipos.length > 0 && (
          <div className="tipos-agrupamento-lista">
            {tipos.map((tipo) => {
              const emUso = contagemPorTipo.get(tipo.id.toLowerCase()) ?? 0;
              const motivoBloqueio = motivoBloqueioExclusaoTipo(tipo, emUso);
              const bloqueadoPorUso = !tipo.predefinido && emUso > 0;
              const idMotivo = `tipo-motivo-exclusao-${tipo.id}`;
              return (
                <div key={tipo.id} className="tipo-agrupamento-cartao">
                  <div className="tipo-agrupamento-topo">
                    <div className="agrupamento-cartao-identidade">
                      <div className="agrupamento-cartao-titulo">
                        <strong>{tipo.nome}</strong>
                        <span className="tag mono">{tipo.id}</span>
                        {tipo.predefinido && <span className="tag">Predefinido</span>}
                        {emUso > 0 && (
                          <span className="tag">
                            {emUso === 1 ? "1 agrupamento" : `${emUso} agrupamentos`}
                          </span>
                        )}
                      </div>
                      {tipo.descricao && <p className="legenda">{tipo.descricao}</p>}
                    </div>

                    {!tipo.predefinido && (
                      <button
                        type="button"
                        className="botao"
                        disabled={bloqueadoPorUso}
                        title={motivoBloqueio ?? undefined}
                        aria-label={
                          bloqueadoPorUso
                            ? `Excluir o tipo ${tipo.nome} — indisponível: ${motivoBloqueio}`
                            : `Excluir o tipo ${tipo.nome}`
                        }
                        aria-describedby={bloqueadoPorUso ? idMotivo : undefined}
                        onClick={() => void excluirTipo(tipo)}
                      >
                        <Trash2 className="icone-sm" strokeWidth={1.75} aria-hidden />
                        Excluir
                      </button>
                    )}
                  </div>

                  {bloqueadoPorUso && motivoBloqueio && (
                    <p id={idMotivo} className="legenda">
                      {motivoBloqueio}
                    </p>
                  )}

                  {tipo.campos.length > 0 ? (
                    <div className="tipo-agrupamento-campos-tags">
                      {tipo.campos.map((campo) => (
                        <span key={campo.chave} className="tag mono">
                          {campo.chave}
                        </span>
                      ))}
                    </div>
                  ) : (
                    <p className="legenda">Sem campos fixos.</p>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </div>

      {modalAgrupamentoAberto && (
        <ModalAgrupamento
          tipos={tipos}
          agrupamento={agrupamentoEditando}
          aoFechar={() => {
            setModalAgrupamentoAberto(false);
            setAgrupamentoEditando(null);
          }}
          aoSalvar={aoSalvarAgrupamento}
        />
      )}

      {modalNovoTipoAberto && (
        <ModalNovoTipo
          aoFechar={() => setModalNovoTipoAberto(false)}
          aoCriar={aoCriarTipo}
        />
      )}
    </section>
  );
}
