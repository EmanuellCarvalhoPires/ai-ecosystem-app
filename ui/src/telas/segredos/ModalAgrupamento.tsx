import { useId, useRef, useState, type FormEvent } from "react";
import { ChevronDown, ChevronRight, FileCode, Plus, Trash2, X } from "lucide-react";
import { mensagemDeErro, type TipoValor } from "../../api";
import { Modal } from "../../componentes/Modal";
import {
  MODELO_JSON_CREDENCIAL_API,
  camposIniciaisDoTipo,
  montarPayloadCriacao,
  montarPayloadEdicao,
  validarFormularioAgrupamento,
  validarJsonCredencial,
  validarNomeIdentificador,
  type RascunhoAgrupamento,
  type RascunhoCampo,
} from "./agrupamentos";
import {
  criarAgrupamento,
  editarAgrupamento,
  type AgrupamentoResumo,
  type DefinicaoTipo,
  type Sensibilidade,
} from "./apiAgrupamentos";

const TIPOS_VALOR: readonly TipoValor[] = ["texto", "numero", "url", "email", "json", "senha"];
const SENSIBILIDADES: readonly Sensibilidade[] = ["visivel", "dado_pessoal", "token"];

export interface PropsModalAgrupamento {
  tipos: DefinicaoTipo[];
  agrupamento?: AgrupamentoResumo | null;
  aoFechar: () => void;
  aoSalvar: (salvo: AgrupamentoResumo, editado: boolean) => Promise<void> | void;
}

interface CampoComUid {
  uid: string;
  dados: RascunhoCampo;
}

function rotuloCurtoSensibilidade(s: Sensibilidade): string {
  switch (s) {
    case "visivel":
      return "Visível";
    case "dado_pessoal":
      return "Dado pessoal";
    case "token":
      return "Token";
  }
}

function criarCampoEmBranco(): RascunhoCampo {
  return {
    chave: "",
    rotulo: "",
    tipo_valor: "texto",
    sensibilidade: "visivel",
    valor: "",
    descricao: "",
    obrigatorio: false,
    preenchidoNoCofre: false,
    editado: false,
  };
}

function campoEhInvalidoParaExpansao(
  campo: RascunhoCampo,
  modoEdicao: boolean,
  validarObrigatorio: boolean,
): boolean {
  if (validarNomeIdentificador(campo.chave.trim()) !== null) {
    return true;
  }
  const ehSensivel = campo.sensibilidade === "token" || campo.sensibilidade === "dado_pessoal";
  const preservado =
    modoEdicao &&
    ehSensivel &&
    Boolean(campo.preenchidoNoCofre) &&
    (campo.editado === false || (campo.editado === undefined && campo.valor === ""));

  if (validarObrigatorio && campo.obrigatorio && !preservado && campo.valor.trim() === "") {
    return true;
  }
  if (!preservado && campo.tipo_valor === "json" && campo.valor.trim() !== "") {
    return validarJsonCredencial(campo.valor) !== null;
  }
  return false;
}

function rascunhoInicial(
  tipos: DefinicaoTipo[],
  agrupamento?: AgrupamentoResumo | null,
): RascunhoAgrupamento {
  if (agrupamento) {
    const tipo = tipos.find((t) => t.id === agrupamento.tipo_id);
    return {
      nome: agrupamento.nome,
      tipo_id: agrupamento.tipo_id,
      descricao: agrupamento.descricao,
      campos: agrupamento.campos.map((campo) => {
        const definicaoCampo = tipo?.campos.find((c) => c.chave === campo.chave);
        const ehSensivel =
          campo.sensibilidade === "token" || campo.sensibilidade === "dado_pessoal";
        return {
          chave: campo.chave,
          rotulo: campo.rotulo,
          tipo_valor: campo.tipo_valor,
          sensibilidade: campo.sensibilidade,
          valor: ehSensivel ? "" : (campo.valor_visivel ?? ""),
          descricao: campo.descricao,
          obrigatorio: definicaoCampo?.obrigatorio ?? false,
          preenchidoNoCofre: campo.preenchido,
          editado: false,
        };
      }),
    };
  }

  const tipoPadrao = tipos[0];
  return {
    nome: "",
    tipo_id: tipoPadrao?.id ?? "",
    descricao: "",
    campos: tipoPadrao ? camposIniciaisDoTipo(tipoPadrao) : [],
  };
}

export function ModalAgrupamento({
  tipos,
  agrupamento = null,
  aoFechar,
  aoSalvar,
}: PropsModalAgrupamento) {
  const modoEdicao = agrupamento !== null;
  const idTitulo = useId();
  const proximoUid = useRef(0);

  function gerarUid(): string {
    proximoUid.current += 1;
    return `campo-${proximoUid.current}`;
  }

  const inicial = rascunhoInicial(tipos, agrupamento);
  const [nome, setNome] = useState(inicial.nome);
  const [tipoId, setTipoId] = useState(inicial.tipo_id);
  const [descricao, setDescricao] = useState(inicial.descricao);
  const [camposComUid, setCamposComUid] = useState<CampoComUid[]>(() =>
    inicial.campos.map((dados) => ({ uid: gerarUid(), dados })),
  );
  const [expandidos, setExpandidos] = useState<Record<string, boolean>>(() => {
    const mapa: Record<string, boolean> = {};
    for (const item of camposComUid) {
      mapa[item.uid] = campoEhInvalidoParaExpansao(item.dados, modoEdicao, false);
    }
    return mapa;
  });
  const [erro, setErro] = useState<string | null>(null);
  const [salvando, setSalvando] = useState(false);

  const tiposPredefinidos = tipos.filter((t) => t.predefinido);
  const tiposPersonalizados = tipos.filter((t) => !t.predefinido);
  const campos = camposComUid.map((c) => c.dados);

  function aoTrocarTipo(novoTipoId: string) {
    setTipoId(novoTipoId);
    setErro(null);
    if (!modoEdicao) {
      const tipo = tipos.find((t) => t.id === novoTipoId);
      const novos = (tipo ? camposIniciaisDoTipo(tipo) : []).map((dados) => ({
        uid: gerarUid(),
        dados,
      }));
      const mapa: Record<string, boolean> = {};
      for (const item of novos) {
        // Campos do tipo predefinido iniciam compactos; inválidos/em branco iniciam expandidos.
        mapa[item.uid] = campoEhInvalidoParaExpansao(item.dados, false, false);
      }
      setCamposComUid(novos);
      setExpandidos(mapa);
    }
  }

  function atualizarCampo(indice: number, patch: Partial<RascunhoCampo>) {
    setCamposComUid((atual) =>
      atual.map((item, idx) =>
        idx === indice ? { ...item, dados: { ...item.dados, ...patch } } : item,
      ),
    );
  }

  function adicionarCampo() {
    const uid = gerarUid();
    setCamposComUid((atual) => [...atual, { uid, dados: criarCampoEmBranco() }]);
    setExpandidos((atual) => ({ ...atual, [uid]: true }));
  }

  function removerCampo(indice: number) {
    const alvo = camposComUid[indice];
    setCamposComUid((atual) => atual.filter((_, idx) => idx !== indice));
    if (alvo) {
      setExpandidos((atual) => {
        const proximo = { ...atual };
        delete proximo[alvo.uid];
        return proximo;
      });
    }
  }

  function alternarDetalhes(uid: string) {
    setExpandidos((atual) => ({ ...atual, [uid]: !atual[uid] }));
  }

  function inserirModeloJson(indice: number) {
    atualizarCampo(indice, {
      valor: MODELO_JSON_CREDENCIAL_API,
      editado: true,
    });
  }

  async function aoSubmeter(evento: FormEvent) {
    evento.preventDefault();
    setErro(null);

    const rascunho: RascunhoAgrupamento = {
      nome,
      tipo_id: tipoId,
      descricao,
      campos,
    };

    const erroValidacao = validarFormularioAgrupamento(rascunho, modoEdicao);
    if (erroValidacao) {
      setErro(erroValidacao);
      setExpandidos((atual) => {
        const proximo = { ...atual };
        for (const item of camposComUid) {
          if (campoEhInvalidoParaExpansao(item.dados, modoEdicao, true)) {
            proximo[item.uid] = true;
          }
        }
        return proximo;
      });
      return;
    }

    setSalvando(true);
    try {
      const salvo =
        modoEdicao && agrupamento
          ? await editarAgrupamento(agrupamento.id, montarPayloadEdicao(rascunho))
          : await criarAgrupamento(montarPayloadCriacao(rascunho));
      await aoSalvar(salvo, modoEdicao);
      aoFechar();
    } catch (e) {
      setErro(mensagemDeErro(e));
    } finally {
      setSalvando(false);
    }
  }

  return (
    <Modal
      idTitulo={idTitulo}
      classeModal="modal-agrupamento modal-agrupamento-compacto"
      aoFechar={aoFechar}
    >
      <div className="modal-agrupamento-cabecalho">
        <div className="grupo-titulo">
          <h2 id={idTitulo}>
            {modoEdicao ? `Editar agrupamento: ${agrupamento.nome}` : "Novo agrupamento"}
          </h2>
          <p className="legenda">
            Reúna credenciais, dados cadastrais ou configurações relacionadas sob o mesmo nome.
          </p>
        </div>
        <button
          type="button"
          className="botao botao-icone botao-discreto"
          aria-label="Fechar janela"
          onClick={aoFechar}
        >
          <X className="icone-md" strokeWidth={1.75} aria-hidden />
        </button>
      </div>

      <form className="agrupamento-form agrupamento-form-flex" onSubmit={(e) => void aoSubmeter(e)}>
        <div className="agrupamento-form-corpo">
          <div className="agrupamento-form-grade agrupamento-form-grade-compacta">
            <label className="grupo-campo">
              <span className="rotulo">Nome identificador</span>
              <input
                data-foco-inicial
                className="campo mono"
                type="text"
                placeholder="EX: Jira_Acme"
                value={nome}
                disabled={salvando}
                onChange={(e) => setNome(e.target.value)}
              />
            </label>

            <label className="grupo-campo">
              <span className="rotulo">Tipo de agrupamento</span>
              <select
                className="campo"
                value={tipoId}
                disabled={salvando}
                onChange={(e) => aoTrocarTipo(e.target.value)}
              >
                {tipos.length === 0 && <option value="">Nenhum tipo disponível</option>}
                {tipoId !== "" && !tipos.some((t) => t.id === tipoId) && (
                  <option value={tipoId} disabled>
                    {tipoId} (tipo removido — escolha outro)
                  </option>
                )}
                {tiposPredefinidos.length > 0 && (
                  <optgroup label="Predefinidos">
                    {tiposPredefinidos.map((t) => (
                      <option key={t.id} value={t.id}>
                        {t.nome}
                      </option>
                    ))}
                  </optgroup>
                )}
                {tiposPersonalizados.length > 0 && (
                  <optgroup label="Personalizados">
                    {tiposPersonalizados.map((t) => (
                      <option key={t.id} value={t.id}>
                        {t.nome}
                      </option>
                    ))}
                  </optgroup>
                )}
              </select>
            </label>

            <label className="grupo-campo agrupamento-form-largura-total">
              <span className="rotulo">Descrição</span>
              <input
                className="campo"
                type="text"
                placeholder="Finalidade ou contexto deste agrupamento"
                value={descricao}
                disabled={salvando}
                onChange={(e) => setDescricao(e.target.value)}
              />
            </label>
          </div>

          <div className="agrupamento-campos-cabecalho">
            <div>
              <h3>Campos ({campos.length})</h3>
              <p className="legenda">
                Defina chave, sensibilidade e valor; abra Detalhes para tipo e descrição.
              </p>
            </div>
            <button
              type="button"
              className="botao"
              disabled={salvando}
              onClick={adicionarCampo}
            >
              <Plus className="icone-sm" strokeWidth={1.75} aria-hidden />
              Adicionar campo
            </button>
          </div>

          {campos.length === 0 && (
            <p className="legenda">
              Nenhum campo adicionado. Use &quot;Adicionar campo&quot; para incluir itens neste
              agrupamento.
            </p>
          )}

          {camposComUid.length > 0 && (
            <div className="agrupamento-campos-editor">
              {camposComUid.map(({ uid, dados: campo }, indice) => {
                const ehSensivel =
                  campo.sensibilidade === "token" || campo.sensibilidade === "dado_pessoal";
                const manterPreservado =
                  modoEdicao && ehSensivel && Boolean(campo.preenchidoNoCofre);
                const mostrarValidacaoJson =
                  campo.tipo_valor === "json" &&
                  (campo.valor.trim() !== "" ||
                    (Boolean(campo.obrigatorio) && !manterPreservado && Boolean(campo.editado)));
                const erroJson = mostrarValidacaoJson ? validarJsonCredencial(campo.valor) : null;
                const estaExpandido = Boolean(expandidos[uid]) || erroJson !== null;
                const placeholderValor = manterPreservado
                  ? "Em branco mantém o valor atual"
                  : campo.tipo_valor === "json"
                    ? "Cole o objeto JSON ENV-1 ou abra Detalhes"
                    : "Valor do campo";
                const nomeExibicao = campo.rotulo || campo.chave || `campo ${indice + 1}`;

                return (
                  <div
                    key={uid}
                    className={
                      estaExpandido
                        ? "agrupamento-campo-editor agrupamento-campo-compacto agrupamento-campo-expandido"
                        : "agrupamento-campo-editor agrupamento-campo-compacto"
                    }
                  >
                    <div className="agrupamento-campo-faixa-principal">
                      <span
                        className="agrupamento-campo-indice"
                        title={
                          campo.obrigatorio
                            ? `Campo ${indice + 1} (obrigatório)`
                            : `Campo ${indice + 1}`
                        }
                      >
                        #{indice + 1}
                        {campo.obrigatorio ? "*" : ""}
                      </span>

                      <label className="agrupamento-mini-campo">
                        <span className="agrupamento-mini-rotulo">Chave</span>
                        <input
                          className="campo mono"
                          type="text"
                          placeholder="api_token"
                          aria-label={`Chave do campo ${indice + 1}`}
                          value={campo.chave}
                          disabled={salvando || (manterPreservado && !campo.editado)}
                          title={
                            manterPreservado && !campo.editado
                              ? "Informe um novo valor para renomear a chave de um campo protegido"
                              : undefined
                          }
                          onChange={(e) => atualizarCampo(indice, { chave: e.target.value })}
                        />
                      </label>

                      <label className="agrupamento-mini-campo">
                        <span className="agrupamento-mini-rotulo">Rótulo</span>
                        <input
                          className="campo"
                          type="text"
                          placeholder="Token da API"
                          aria-label={`Rótulo do campo ${indice + 1}`}
                          value={campo.rotulo}
                          disabled={salvando}
                          onChange={(e) => atualizarCampo(indice, { rotulo: e.target.value })}
                        />
                      </label>

                      <label className="agrupamento-mini-campo agrupamento-mini-sens">
                        <span className="agrupamento-mini-rotulo">Sensibilidade</span>
                        <select
                          className="campo"
                          aria-label={`Sensibilidade de ${nomeExibicao}`}
                          value={campo.sensibilidade}
                          disabled={salvando}
                          onChange={(e) =>
                            atualizarCampo(indice, {
                              sensibilidade: e.target.value as Sensibilidade,
                            })
                          }
                        >
                          {SENSIBILIDADES.map((s) => (
                            <option key={s} value={s}>
                              {rotuloCurtoSensibilidade(s)}
                            </option>
                          ))}
                        </select>
                      </label>

                      <div className="agrupamento-campo-acoes-compactas">
                        <button
                          type="button"
                          className="botao botao-discreto agrupamento-campo-toggle"
                          aria-expanded={estaExpandido}
                          aria-label={`Detalhes de ${nomeExibicao}`}
                          disabled={salvando}
                          onClick={() => alternarDetalhes(uid)}
                        >
                          {estaExpandido ? (
                            <ChevronDown className="icone-sm" strokeWidth={1.75} aria-hidden />
                          ) : (
                            <ChevronRight className="icone-sm" strokeWidth={1.75} aria-hidden />
                          )}
                          Detalhes
                        </button>
                        <button
                          type="button"
                          className="botao botao-icone botao-discreto agrupamento-campo-remover"
                          aria-label={`Remover campo ${nomeExibicao}`}
                          title="Remover campo"
                          disabled={salvando}
                          onClick={() => removerCampo(indice)}
                        >
                          <Trash2 className="icone-sm" strokeWidth={1.75} aria-hidden />
                        </button>
                      </div>
                    </div>

                    {!(campo.tipo_valor === "json" && estaExpandido) && (
                      <label className="agrupamento-campo-valor-linha">
                        <span className="agrupamento-valor-rotulo">
                          Valor{campo.obrigatorio && !manterPreservado ? " *" : ""}
                        </span>
                        <input
                          className={
                            campo.tipo_valor === "json" ? "campo mono" : "campo"
                          }
                          type={
                            campo.tipo_valor === "senha" || campo.sensibilidade === "token"
                              ? "password"
                              : "text"
                          }
                          autoComplete="off"
                          aria-label={`Valor de ${nomeExibicao}`}
                          placeholder={placeholderValor}
                          value={campo.valor}
                          disabled={salvando}
                          onChange={(e) => {
                            const proximoValor = e.target.value;
                            atualizarCampo(indice, {
                              valor: proximoValor,
                              editado: manterPreservado ? proximoValor !== "" : true,
                            });
                          }}
                        />
                      </label>
                    )}

                    {estaExpandido && (
                      <div className="agrupamento-campo-detalhes">
                        <div className="agrupamento-campo-detalhes-grade">
                          <label className="agrupamento-mini-campo">
                            <span className="agrupamento-mini-rotulo">Tipo de valor</span>
                            <select
                              className="campo"
                              value={campo.tipo_valor}
                              disabled={salvando}
                              onChange={(e) =>
                                atualizarCampo(indice, {
                                  tipo_valor: e.target.value as TipoValor,
                                })
                              }
                            >
                              {TIPOS_VALOR.map((t) => (
                                <option key={t} value={t}>
                                  {t}
                                </option>
                              ))}
                            </select>
                          </label>

                          <label className="agrupamento-mini-campo">
                            <span className="agrupamento-mini-rotulo">Descrição do campo</span>
                            <input
                              className="campo"
                              type="text"
                              placeholder="Explicação breve sobre este campo"
                              value={campo.descricao}
                              disabled={salvando}
                              onChange={(e) =>
                                atualizarCampo(indice, { descricao: e.target.value })
                              }
                            />
                          </label>
                        </div>

                        {campo.tipo_valor === "json" && (
                          <div className="grupo-campo">
                            <div className="agrupamento-json-barra">
                              <span className="agrupamento-mini-rotulo">
                                Valor (JSON ENV-1)
                                {manterPreservado ? " — em branco mantém o atual" : ""}
                              </span>
                              <button
                                type="button"
                                className="botao agrupamento-botao-json"
                                disabled={salvando}
                                onClick={() => inserirModeloJson(indice)}
                              >
                                <FileCode className="icone-sm" strokeWidth={1.75} aria-hidden />
                                Inserir modelo JSON (n8n)
                              </button>
                            </div>
                            <textarea
                              className="campo campo-json-mono"
                              aria-label={`Valor JSON de ${nomeExibicao}`}
                              aria-invalid={erroJson !== null}
                              placeholder={placeholderValor}
                              value={campo.valor}
                              disabled={salvando}
                              onChange={(e) => {
                                const proximoValor = e.target.value;
                                atualizarCampo(indice, {
                                  valor: proximoValor,
                                  editado: manterPreservado ? proximoValor !== "" : true,
                                });
                              }}
                            />
                            {erroJson && (
                              <p className="erro-campo" role="alert">
                                {erroJson}
                              </p>
                            )}
                          </div>
                        )}
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          )}
        </div>

        <div className="agrupamento-form-rodape">
          {erro && (
            <p className="erro" role="alert">
              {erro}
            </p>
          )}

          <div className="linha-botoes linha-botoes-fim">
            <button type="button" className="botao" disabled={salvando} onClick={aoFechar}>
              Cancelar
            </button>
            <button type="submit" className="botao botao-primario" disabled={salvando}>
              {salvando
                ? "Salvando..."
                : modoEdicao
                  ? "Salvar alterações"
                  : "Salvar agrupamento"}
            </button>
          </div>
        </div>
      </form>
    </Modal>
  );
}
