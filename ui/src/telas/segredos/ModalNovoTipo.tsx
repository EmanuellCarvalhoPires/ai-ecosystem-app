import { useId, useState, type FormEvent } from "react";
import { Plus, Trash2, X } from "lucide-react";
import { mensagemDeErro, type TipoValor } from "../../api";
import { Modal } from "../../componentes/Modal";
import { rotuloSensibilidade, validarNomeIdentificador } from "./agrupamentos";
import {
  criarTipoAgrupamento,
  type CampoTipo,
  type DefinicaoTipo,
  type Sensibilidade,
} from "./apiAgrupamentos";

const TIPOS_VALOR: readonly TipoValor[] = ["texto", "numero", "url", "email", "json", "senha"];
const SENSIBILIDADES: readonly Sensibilidade[] = ["token", "dado_pessoal", "visivel"];

export interface PropsModalNovoTipo {
  aoFechar: () => void;
  aoCriar: (tipo: DefinicaoTipo) => Promise<void> | void;
}

function criarCampoTipoVazio(): CampoTipo {
  return {
    chave: "",
    rotulo: "",
    tipo_valor: "texto",
    sensibilidade_padrao: "visivel",
    obrigatorio: false,
    descricao: "",
  };
}

export function ModalNovoTipo({ aoFechar, aoCriar }: PropsModalNovoTipo) {
  const idTitulo = useId();
  const [id, setId] = useState("");
  const [nome, setNome] = useState("");
  const [descricao, setDescricao] = useState("");
  const [campos, setCampos] = useState<CampoTipo[]>([criarCampoTipoVazio()]);
  const [erro, setErro] = useState<string | null>(null);
  const [salvando, setSalvando] = useState(false);

  function atualizarCampo(indice: number, patch: Partial<CampoTipo>) {
    setCampos((atual) =>
      atual.map((campo, idx) => (idx === indice ? { ...campo, ...patch } : campo)),
    );
  }

  function adicionarCampo() {
    setCampos((atual) => [...atual, criarCampoTipoVazio()]);
  }

  function removerCampo(indice: number) {
    setCampos((atual) => atual.filter((_, idx) => idx !== indice));
  }

  async function aoSubmeter(evento: FormEvent) {
    evento.preventDefault();
    setErro(null);

    const idLimpo = id.trim();
    const erroId = validarNomeIdentificador(idLimpo);
    if (erroId) {
      setErro(`ID do tipo inválido: ${erroId}`);
      return;
    }

    const nomeLimpo = nome.trim();
    if (nomeLimpo === "") {
      setErro("Informe o nome do tipo personalizado.");
      return;
    }

    const chavesVistas = new Set<string>();
    const camposLimpos: CampoTipo[] = [];
    for (const campo of campos) {
      const chave = campo.chave.trim();
      const erroChave = validarNomeIdentificador(chave);
      if (erroChave) {
        setErro(`Chave de campo inválida "${campo.chave}": ${erroChave}`);
        return;
      }
      const normalizada = chave.toLowerCase();
      if (chavesVistas.has(normalizada)) {
        setErro(`Campo repetido no tipo: ${chave}.`);
        return;
      }
      chavesVistas.add(normalizada);
      camposLimpos.push({
        chave,
        rotulo: campo.rotulo.trim() || chave,
        tipo_valor: campo.tipo_valor,
        sensibilidade_padrao: campo.sensibilidade_padrao,
        obrigatorio: campo.obrigatorio,
        descricao: campo.descricao.trim(),
      });
    }

    setSalvando(true);
    try {
      const criado = await criarTipoAgrupamento({
        id: idLimpo,
        nome: nomeLimpo,
        descricao: descricao.trim(),
        campos: camposLimpos,
      });
      await aoCriar(criado);
      aoFechar();
    } catch (e) {
      setErro(mensagemDeErro(e));
    } finally {
      setSalvando(false);
    }
  }

  return (
    <Modal idTitulo={idTitulo} classeModal="modal-agrupamento" aoFechar={aoFechar}>
      <div className="modal-agrupamento-cabecalho">
        <div className="grupo-titulo">
          <h2 id={idTitulo}>Novo tipo personalizado</h2>
          <p className="legenda">
            Crie um modelo reutilizável de campos padrão para novos agrupamentos.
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

      <form className="agrupamento-form" onSubmit={(e) => void aoSubmeter(e)}>
        <div className="agrupamento-form-grade">
          <label className="grupo-campo">
            <span className="rotulo">Identificador do tipo</span>
            <input
              data-foco-inicial
              className="campo mono"
              type="text"
              placeholder="EX: cliente_saas"
              value={id}
              disabled={salvando}
              onChange={(e) => setId(e.target.value)}
            />
          </label>

          <label className="grupo-campo">
            <span className="rotulo">Nome</span>
            <input
              className="campo"
              type="text"
              placeholder="EX: Cliente SaaS"
              value={nome}
              disabled={salvando}
              onChange={(e) => setNome(e.target.value)}
            />
          </label>

          <label className="grupo-campo agrupamento-form-largura-total">
            <span className="rotulo">Descrição</span>
            <input
              className="campo"
              type="text"
              placeholder="Quando usar este tipo de agrupamento"
              value={descricao}
              disabled={salvando}
              onChange={(e) => setDescricao(e.target.value)}
            />
          </label>
        </div>

        <div className="agrupamento-campos-cabecalho">
          <div>
            <h3>Campos padrão ({campos.length})</h3>
            <p className="legenda">Esses campos são preenchidos automaticamente ao escolher este tipo.</p>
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
            Nenhum campo padrão definido. O usuário poderá adicionar campos manualmente.
          </p>
        )}

        {campos.length > 0 && (
          <div className="agrupamento-campos-editor">
            {campos.map((campo, indice) => (
              <div key={indice} className="agrupamento-campo-editor">
                <div className="agrupamento-campo-editor-topo">
                  <span className="rotulo">Campo padrão {indice + 1}</span>
                  <button
                    type="button"
                    className="botao botao-discreto"
                    aria-label={`Remover campo padrão ${campo.rotulo || campo.chave || indice + 1}`}
                    disabled={salvando}
                    onClick={() => removerCampo(indice)}
                  >
                    <Trash2 className="icone-sm" strokeWidth={1.75} aria-hidden />
                    Remover
                  </button>
                </div>

                <div className="agrupamento-campo-editor-grade">
                  <label className="grupo-campo">
                    <span className="rotulo">Chave</span>
                    <input
                      className="campo mono"
                      type="text"
                      placeholder="EX: subdominio"
                      value={campo.chave}
                      disabled={salvando}
                      onChange={(e) => atualizarCampo(indice, { chave: e.target.value })}
                    />
                  </label>

                  <label className="grupo-campo">
                    <span className="rotulo">Rótulo</span>
                    <input
                      className="campo"
                      type="text"
                      placeholder="EX: Subdomínio"
                      value={campo.rotulo}
                      disabled={salvando}
                      onChange={(e) => atualizarCampo(indice, { rotulo: e.target.value })}
                    />
                  </label>

                  <label className="grupo-campo">
                    <span className="rotulo">Tipo de valor</span>
                    <select
                      className="campo"
                      value={campo.tipo_valor}
                      disabled={salvando}
                      onChange={(e) =>
                        atualizarCampo(indice, { tipo_valor: e.target.value as TipoValor })
                      }
                    >
                      {TIPOS_VALOR.map((t) => (
                        <option key={t} value={t}>
                          {t}
                        </option>
                      ))}
                    </select>
                  </label>

                  <label className="grupo-campo">
                    <span className="rotulo">Sensibilidade padrão</span>
                    <select
                      className="campo"
                      value={campo.sensibilidade_padrao}
                      disabled={salvando}
                      onChange={(e) =>
                        atualizarCampo(indice, {
                          sensibilidade_padrao: e.target.value as Sensibilidade,
                        })
                      }
                    >
                      {SENSIBILIDADES.map((s) => (
                        <option key={s} value={s}>
                          {rotuloSensibilidade(s)}
                        </option>
                      ))}
                    </select>
                  </label>
                </div>

                <label className="grupo-campo">
                  <span className="rotulo">Descrição</span>
                  <input
                    className="campo"
                    type="text"
                    placeholder="Ajuda exibida durante o preenchimento"
                    value={campo.descricao}
                    disabled={salvando}
                    onChange={(e) => atualizarCampo(indice, { descricao: e.target.value })}
                  />
                </label>

                <label className="opcao">
                  <input
                    type="checkbox"
                    checked={campo.obrigatorio}
                    disabled={salvando}
                    onChange={(e) => atualizarCampo(indice, { obrigatorio: e.target.checked })}
                  />
                  <span>Campo obrigatório</span>
                </label>
              </div>
            ))}
          </div>
        )}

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
            {salvando ? "Criando..." : "Criar tipo"}
          </button>
        </div>
      </form>
    </Modal>
  );
}
