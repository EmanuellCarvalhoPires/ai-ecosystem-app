// Janela "Adicionar variável" (AIE-70): cadastra um campo novo no agrupamento escolhido, pelo mesmo
// backend da tela Agrupamentos (editar_agrupamento). Os campos que já existem seguem sem valor no
// pedido, então o backend preserva os valores deles. O valor novo vai direto para o cofre.
import { useId, useState, type FormEvent } from "react";
import { Plus } from "lucide-react";
import { mensagemDeErro } from "../../api";
import { Campo } from "../../componentes/Campo";
import { Modal } from "../../componentes/Modal";
import {
  editarAgrupamento,
  type AgrupamentoResumo,
  type AlteracaoCampoAgrupamento,
  type Sensibilidade,
  type TipoValor,
} from "../../telas/segredos/apiAgrupamentos";
import {
  TIPOS_DE_VALOR,
  apoioSensibilidade,
  rascunhoVazio,
  referenciaDoCampo,
  sugerirChave,
  validarVariavel,
  type RascunhoVariavel,
} from "../../editor/variaveisNota";

const SENSIBILIDADES: ReadonlyArray<{ id: Sensibilidade; rotulo: string }> = [
  { id: "visivel", rotulo: "Visível" },
  { id: "dado_pessoal", rotulo: "Dado pessoal" },
  { id: "token", rotulo: "Token" },
];

/** Monta a alteração do agrupamento: campos atuais sem valor (preservados) mais o novo. */
export function alteracaoComNovoCampo(grupo: AgrupamentoResumo, r: RascunhoVariavel): AlteracaoCampoAgrupamento[] {
  const atuais: AlteracaoCampoAgrupamento[] = grupo.campos.map((c) => ({
    chave: c.chave,
    rotulo: c.rotulo,
    tipo_valor: c.tipo_valor,
    sensibilidade: c.sensibilidade,
    valor: null,
    descricao: c.descricao,
  }));
  return [
    ...atuais,
    {
      chave: r.chave.trim(),
      rotulo: r.rotulo.trim(),
      tipo_valor: r.tipo,
      sensibilidade: r.sensibilidade,
      valor: r.valor,
      descricao: r.descricao.trim(),
    },
  ];
}

export function JanelaAdicionarVariavel({
  grupo,
  podeInserir,
  aoCriada,
  aoFechar,
}: {
  grupo: AgrupamentoResumo;
  /** Há um editor aberto para inserir a referência. */
  podeInserir: boolean;
  /** Chamado com a referência criada e se deve ser inserida na nota. */
  aoCriada: (referencia: string, inserir: boolean) => void;
  aoFechar: () => void;
}) {
  const idTitulo = useId();
  const idChave = useId();
  const idRotulo = useId();
  const idTipo = useId();
  const idValor = useId();
  const idDescricao = useId();
  const idInserir = useId();
  const [r, setR] = useState<RascunhoVariavel>(rascunhoVazio);
  const [chaveEditada, setChaveEditada] = useState(false);
  const [tentou, setTentou] = useState(false);
  const [inserir, setInserir] = useState(podeInserir);
  const [salvando, setSalvando] = useState(false);
  const [erroGeral, setErroGeral] = useState<string | null>(null);

  const erros = validarVariavel(r, grupo);
  const referencia = r.chave.trim() === "" ? "" : referenciaDoCampo(grupo.nome, r.chave.trim());

  function mudar(parcial: Partial<RascunhoVariavel>) {
    setErroGeral(null);
    setR((atual) => ({ ...atual, ...parcial }));
  }

  function aoMudarRotulo(rotulo: string) {
    mudar({ rotulo, ...(chaveEditada ? {} : { chave: sugerirChave(rotulo) }) });
  }

  async function aoEnviar(e: FormEvent) {
    e.preventDefault();
    setTentou(true);
    if (Object.keys(erros).length > 0) return;
    setSalvando(true);
    try {
      await editarAgrupamento(grupo.id, { campos: alteracaoComNovoCampo(grupo, r) });
      aoCriada(referenciaDoCampo(grupo.nome, r.chave.trim()), inserir && podeInserir);
    } catch (erro) {
      setErroGeral(mensagemDeErro(erro));
      setSalvando(false);
    }
  }

  return (
    <Modal idTitulo={idTitulo} aoFechar={salvando ? () => undefined : aoFechar} classeModal="modal-painel-nota modal-adicionar-variavel">
      <form className="modal-painel-nota-form" onSubmit={(e) => void aoEnviar(e)} noValidate>
        <div className="modal-painel-nota-topo">
          <h2 id={idTitulo} className="titulo-com-icone">
            <Plus className="icone-md" strokeWidth={1.75} aria-hidden />
            Adicionar variável
          </h2>
          <p className="descricao">Novo campo no agrupamento {grupo.nome}</p>
        </div>

        <Campo id={idRotulo} rotulo="Rótulo" erro={tentou ? erros.rotulo : undefined}>
          {(c) => (
            <input
              {...c}
              className="campo"
              type="text"
              data-foco-inicial
              autoComplete="off"
              placeholder="E-mail do financeiro"
              value={r.rotulo}
              disabled={salvando}
              onChange={(e) => aoMudarRotulo(e.target.value)}
            />
          )}
        </Campo>

        <Campo
          id={idChave}
          rotulo="Chave"
          ajuda="Letras minúsculas, números e _. A chave forma a referência usada na nota."
          erro={tentou ? erros.chave : undefined}
        >
          {(c) => (
            <input
              {...c}
              className="campo mono"
              type="text"
              autoComplete="off"
              spellCheck={false}
              placeholder="email_financeiro"
              value={r.chave}
              disabled={salvando}
              onChange={(e) => {
                setChaveEditada(true);
                mudar({ chave: e.target.value });
              }}
            />
          )}
        </Campo>

        <div className="grupo-campo">
          <span className="rotulo">Referência</span>
          <code className="mono modal-adicionar-variavel-referencia" aria-live="polite">
            {referencia === "" ? "—" : referencia}
          </code>
        </div>

        <div className="modal-painel-nota-duas-colunas">
          <Campo id={idTipo} rotulo="Tipo">
            {(c) => (
              <select
                {...c}
                className="campo"
                value={r.tipo}
                disabled={salvando}
                onChange={(e) => mudar({ tipo: e.target.value as TipoValor })}
              >
                {TIPOS_DE_VALOR.map((t) => (
                  <option key={t.id} value={t.id}>
                    {t.rotulo}
                  </option>
                ))}
              </select>
            )}
          </Campo>
          <fieldset className="grupo-campo modal-painel-nota-sensibilidade" disabled={salvando}>
            <legend className="rotulo">Sensibilidade</legend>
            <div className="modal-painel-nota-segmentos" role="radiogroup" aria-label="Sensibilidade">
              {SENSIBILIDADES.map((s) => (
                <label key={s.id} className="modal-painel-nota-segmento" data-marcado={r.sensibilidade === s.id ? "true" : undefined}>
                  <input
                    type="radio"
                    name={`${idTipo}-sens`}
                    value={s.id}
                    checked={r.sensibilidade === s.id}
                    onChange={() => mudar({ sensibilidade: s.id })}
                  />
                  {s.rotulo}
                </label>
              ))}
            </div>
          </fieldset>
        </div>
        <p className="legenda">{apoioSensibilidade(r.sensibilidade)}</p>

        <Campo
          id={idValor}
          rotulo="Valor"
          ajuda="Guardado só no cofre. Nunca vai para a IA."
          erro={tentou ? erros.valor : undefined}
        >
          {(c) => (
            <input
              {...c}
              className={r.tipo === "json" ? "campo mono" : "campo"}
              type={r.sensibilidade === "visivel" && r.tipo !== "senha" ? "text" : "password"}
              autoComplete="off"
              value={r.valor}
              disabled={salvando}
              onChange={(e) => mudar({ valor: e.target.value })}
            />
          )}
        </Campo>

        <Campo id={idDescricao} rotulo="Descrição (opcional)">
          {(c) => (
            <input
              {...c}
              className="campo"
              type="text"
              autoComplete="off"
              placeholder="Para que serve este campo"
              value={r.descricao}
              disabled={salvando}
              onChange={(e) => mudar({ descricao: e.target.value })}
            />
          )}
        </Campo>

        <label className="opcao" htmlFor={idInserir}>
          <input
            id={idInserir}
            type="checkbox"
            checked={inserir && podeInserir}
            disabled={!podeInserir || salvando}
            onChange={(e) => setInserir(e.target.checked)}
          />
          Inserir a referência na nota ao salvar
        </label>

        {erroGeral !== null ? (
          <p className="erro-campo" role="alert">
            {erroGeral}
          </p>
        ) : null}

        <div className="linha-botoes modal-painel-nota-rodape">
          <button type="button" className="botao" disabled={salvando} onClick={aoFechar}>
            Cancelar
          </button>
          <button type="submit" className="botao botao-primario" disabled={salvando}>
            {salvando ? "Adicionando..." : "Adicionar variável"}
          </button>
        </div>
      </form>
    </Modal>
  );
}
