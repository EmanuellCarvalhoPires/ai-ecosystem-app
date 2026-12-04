import { Fragment, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import ReactMarkdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import {
  AlertCircle,
  CheckCircle2,
  Eye,
  FileText,
  FolderOutput,
  LayoutTemplate,
  Plus,
  RotateCcw,
  Trash2,
} from "lucide-react";
import "../../estilos/templates.css";
import { mensagemDeErro } from "../../api";
import { confirmar } from "../../componentes/DialogoConfirmacao";
import { ScreenHeader } from "../../componentes/ScreenHeader";
import { mensagemPreviaPtBr } from "./previaPtBr";
import { moldeCriarNota, moldePrevia, moldeSchema } from "./apiMoldes";
import type { NotaCriada, ResultadoPreview } from "./apiMoldes";
import {
  carregarListaMoldes,
  registrarConfirmacaoTrocaMolde,
  useEstadoTemplates,
} from "./estadoTemplates";
import {
  camposFaltando,
  formularioMoldeModificado,
  mensagemCamposObrigatoriosPrevia,
  montarDados,
  rotuloCampoMolde,
  separarFrontmatterPrevia,
  valoresIniciais,
  type EspecDeCampo,
  type SchemaDeMolde,
  type ValorCampo,
} from "./formularioMolde";

/** Atraso entre a última mudança do formulário e a prévia. */
const ATRASO_PREVIA_MS = 300;

type ModoPrevia = "visualizacao" | "markdown";

const COMPONENTES_MARKDOWN_PREVIA: Components = {
  table: ({ children }) => (
    <div className="templates-previa-tabela-wrap">
      <table>{children}</table>
    </div>
  ),
  a: ({ href, children }) => {
    const segura = href && /^(https?:|mailto:|#|\/)/i.test(href.trim());
    return segura ? (
      <a href={href} target="_blank" rel="noreferrer">
        {children}
      </a>
    ) : (
      <span>{children}</span>
    );
  },
};

/** Campo do formulário, de acordo com o tipo declarado no schema. */
function CampoFormulario({
  campo,
  valor,
  aoMudar,
}: {
  campo: EspecDeCampo;
  valor: ValorCampo | undefined;
  aoMudar: (v: ValorCampo) => void;
}) {
  const id = `molde-campo-${campo.name}`;
  const texto = typeof valor === "string" ? valor : "";
  const rotulo = rotuloCampoMolde(campo.name);
  const mostrarChaveTecnica = rotulo.toLowerCase() !== campo.name.toLowerCase();

  if (campo.type === "boolean") {
    return (
      <div className="templates-campo-grupo">
        <label className="templates-boolean-faixa" htmlFor={id}>
          <input
            id={id}
            type="checkbox"
            checked={valor === true}
            onChange={(e) => aoMudar(e.target.checked)}
          />
          <span className="templates-boolean-corpo">
            <span className="templates-campo-cabecalho">
              <span className="templates-campo-titulos">
                <span className="templates-campo-rotulo">{rotulo}</span>
                {mostrarChaveTecnica && (
                  <code className="templates-campo-chave mono">{campo.name}</code>
                )}
              </span>
              <span
                className={
                  campo.required
                    ? "templates-selo templates-selo-obrigatorio"
                    : "templates-selo templates-selo-opcional"
                }
              >
                {campo.required ? "Obrigatório" : "Opcional"}
              </span>
            </span>
            {campo.description && <span className="templates-campo-ajuda">{campo.description}</span>}
          </span>
        </label>
      </div>
    );
  }

  let controle: ReactNode;
  switch (campo.type) {
    case "date":
      controle = (
        <input
          id={id}
          className="campo templates-input"
          type="date"
          value={texto}
          onChange={(e) => aoMudar(e.target.value)}
        />
      );
      break;
    case "number":
      controle = (
        <input
          id={id}
          className="campo templates-input"
          type="text"
          inputMode="decimal"
          value={texto}
          onChange={(e) => aoMudar(e.target.value)}
        />
      );
      break;
    case "image":
      controle = (
        <input
          id={id}
          className="campo templates-input"
          type="text"
          placeholder="Caminho do arquivo"
          value={texto}
          onChange={(e) => aoMudar(e.target.value)}
        />
      );
      break;
    case "list":
      controle = (
        <textarea
          id={id}
          className="campo templates-textarea"
          placeholder="Um item por linha"
          value={texto}
          onChange={(e) => aoMudar(e.target.value)}
        />
      );
      break;
    case "object":
      controle = (
        <textarea
          id={id}
          className="campo templates-textarea mono"
          placeholder="{ }"
          value={texto}
          onChange={(e) => aoMudar(e.target.value)}
        />
      );
      break;
    case "table":
      controle = (
        <TabelaCampo
          campo={campo}
          rotulo={rotulo}
          linhas={Array.isArray(valor) ? valor : []}
          aoMudar={aoMudar}
        />
      );
      break;
    default:
      controle = (
        <input
          id={id}
          className="campo templates-input"
          type="text"
          value={texto}
          onChange={(e) => aoMudar(e.target.value)}
        />
      );
  }

  return (
    <div className="templates-campo-grupo">
      <div className="templates-campo-cabecalho">
        <span className="templates-campo-titulos">
          <label
            className="templates-campo-rotulo"
            htmlFor={campo.type === "table" ? undefined : id}
          >
            {rotulo}
          </label>
          {mostrarChaveTecnica && <code className="templates-campo-chave mono">{campo.name}</code>}
        </span>
        <span
          className={
            campo.required
              ? "templates-selo templates-selo-obrigatorio"
              : "templates-selo templates-selo-opcional"
          }
        >
          {campo.required ? "Obrigatório" : "Opcional"}
        </span>
      </div>
      {campo.description && <span className="templates-campo-ajuda">{campo.description}</span>}
      {controle}
    </div>
  );
}

/** Tabela editável de um campo `table`. */
function TabelaCampo({
  campo,
  rotulo,
  linhas,
  aoMudar,
}: {
  campo: EspecDeCampo;
  rotulo: string;
  linhas: string[][];
  aoMudar: (v: ValorCampo) => void;
}) {
  const colunas = campo.columns ?? [];

  function mudarCelula(linha: number, coluna: number, texto: string) {
    aoMudar(linhas.map((l, i) => (i === linha ? l.map((c, j) => (j === coluna ? texto : c)) : l)));
  }

  return (
    <div className="templates-tabela-bloco">
      <div className="templates-tabela-wrap">
        <table className="tabela tabela-campo" aria-label={rotulo}>
          <thead>
            <tr>
              {colunas.map((c) => (
                <th key={c}>{c}</th>
              ))}
              <th className="templates-tabela-acao-col" aria-label="Ações" />
            </tr>
          </thead>
          <tbody>
            {linhas.map((linha, i) => (
              <tr key={i}>
                {colunas.map((c, j) => (
                  <td key={c}>
                    <input
                      className="campo"
                      type="text"
                      aria-label={`${rotulo}, linha ${i + 1}, ${c}`}
                      value={linha[j] ?? ""}
                      onChange={(e) => mudarCelula(i, j, e.target.value)}
                    />
                  </td>
                ))}
                <td className="templates-tabela-acao-col">
                  <button
                    type="button"
                    className="botao-icone-modulo"
                    aria-label={`Remover a linha ${i + 1} de ${rotulo}`}
                    onClick={() => aoMudar(linhas.filter((_, k) => k !== i))}
                  >
                    <Trash2 className="icone-sm" strokeWidth={1.75} aria-hidden />
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <button
        type="button"
        className="botao templates-botao-linha"
        onClick={() => aoMudar([...linhas, colunas.map(() => "")])}
      >
        <Plus className="icone-sm" strokeWidth={1.75} aria-hidden /> Adicionar linha
      </button>
    </div>
  );
}

/**
 * Tela Templates (zona 5 + zona 6): a lista de moldes ocupa a zona 3c no painel esquerdo;
 * o corpo exibe o formulário à esquerda e a prévia ao vivo fixa à direita quando ativa.
 */
export function TelaTemplates({ aoAbrirNota }: { aoAbrirNota: (caminho: string) => void }) {
  const { lista, atualizando, erroLista, idEscolhido } = useEstadoTemplates();
  const [schema, setSchema] = useState<SchemaDeMolde | null>(null);
  const [erroSchema, setErroSchema] = useState<string | null>(null);
  const [valores, setValores] = useState<Record<string, ValorCampo>>({});
  const [previa, setPrevia] = useState<ResultadoPreview | null>(null);
  const [erroPrevia, setErroPrevia] = useState<string | null>(null);
  const [mostrarPrevia, setMostrarPrevia] = useState(true);
  const [modoPrevia, setModoPrevia] = useState<ModoPrevia>("visualizacao");
  const [criando, setCriando] = useState(false);
  const [criada, setCriada] = useState<NotaCriada | null>(null);
  const [erroCriar, setErroCriar] = useState<string | null>(null);
  const contadorPrevia = useRef(0);

  // Garante que a lista seja carregada mesmo se o painel esquerdo estiver fechado.
  useEffect(() => {
    if (lista === null && !atualizando && erroLista === null) {
      carregarListaMoldes();
    }
  }, [lista, atualizando, erroLista]);

  // Carrega o schema do molde escolhido e zera o formulário.
  useEffect(() => {
    setSchema(null);
    setErroSchema(null);
    setPrevia(null);
    setErroPrevia(null);
    setCriada(null);
    setErroCriar(null);
    if (idEscolhido === null) return;
    let ativo = true;
    moldeSchema(idEscolhido)
      .then((s) => {
        if (!ativo) return;
        setSchema(s);
        setValores(valoresIniciais(s));
      })
      .catch((e: unknown) => {
        if (ativo) setErroSchema(mensagemDeErro(e));
      });
    return () => {
      ativo = false;
    };
  }, [idEscolhido]);

  const faltando = useMemo(() => (schema ? camposFaltando(schema, valores) : []), [schema, valores]);
  const faltandoRotulos = useMemo(() => faltando.map(rotuloCampoMolde), [faltando]);
  const modificado = useMemo(() => formularioMoldeModificado(schema, valores), [schema, valores]);
  const { propriedades, corpo } = useMemo(
    () => separarFrontmatterPrevia(previa?.markdown ?? ""),
    [previa?.markdown],
  );

  // Registra confirmação de descarte ao trocar de molde pelo painel esquerdo.
  useEffect(() => {
    registrarConfirmacaoTrocaMolde(async () => {
      if (!modificado) return true;
      return confirmar({
        titulo: "Trocar de molde",
        mensagem:
          "Você já preencheu campos neste molde.\nDeseja descartar o texto digitado e abrir outro molde?",
        rotuloConfirmar: "Trocar de molde",
        perigosa: true,
      });
    });
    return () => registrarConfirmacaoTrocaMolde(null);
  }, [modificado]);

  // Prévia ao vivo, com atraso, descartando respostas antigas.
  useEffect(() => {
    if (schema === null) return;
    const numero = ++contadorPrevia.current;
    const montado = montarDados(schema, valores);
    if ("erro" in montado) {
      setPrevia(null);
      setErroPrevia(montado.erro);
      return;
    }
    if (faltando.length > 0) {
      setPrevia(null);
      setErroPrevia(null);
      return;
    }
    const temporizador = window.setTimeout(() => {
      moldePrevia(schema.id, montado.dados)
        .then((r) => {
          if (numero !== contadorPrevia.current) return;
          setPrevia(r);
          setErroPrevia(null);
        })
        .catch((e: unknown) => {
          if (numero !== contadorPrevia.current) return;
          setErroPrevia(mensagemPreviaPtBr(mensagemDeErro(e)));
        });
    }, ATRASO_PREVIA_MS);
    return () => window.clearTimeout(temporizador);
  }, [schema, valores, faltando]);

  function mudarCampo(nome: string, valor: ValorCampo) {
    setValores((v) => ({ ...v, [nome]: valor }));
    setCriada(null);
    setErroCriar(null);
  }

  async function limpar() {
    if (schema === null) return;
    if (modificado) {
      const confirmado = await confirmar({
        titulo: "Limpar formulário",
        mensagem:
          "Descartar o que foi preenchido neste molde e voltar aos valores iniciais?",
        rotuloConfirmar: "Limpar campos",
        perigosa: true,
      });
      if (!confirmado) return;
    }
    setValores(valoresIniciais(schema));
    setCriada(null);
    setErroCriar(null);
  }

  function criar() {
    if (schema === null || criando) return;
    const montado = montarDados(schema, valores);
    if ("erro" in montado) {
      setErroCriar(montado.erro);
      return;
    }
    setCriando(true);
    setErroCriar(null);
    setCriada(null);
    moldeCriarNota(schema.id, montado.dados)
      .then((nota) => {
        setCriada(nota);
        aoAbrirNota(nota.file_path);
      })
      .catch((e: unknown) => setErroCriar(mensagemDeErro(e)))
      .finally(() => setCriando(false));
  }

  return (
    <div className="tela-estrutura-fixa">
      <ScreenHeader
        titulo={schema ? schema.id : "Templates"}
        meta={
          schema
            ? schema.description || schema.targetPath || "Preencha os campos do molde"
            : "Escolha um molde na lista à esquerda"
        }
        acoes={
          schema ? (
            <>
              <button
                type="button"
                className="botao"
                aria-pressed={mostrarPrevia}
                onClick={() => setMostrarPrevia((v) => !v)}
              >
                <Eye className="icone-sm" strokeWidth={1.75} aria-hidden />
                {mostrarPrevia ? "Ocultar prévia" : "Pré-visualizar"}
              </button>
              <button type="button" className="botao" onClick={() => void limpar()}>
                <RotateCcw className="icone-sm" strokeWidth={1.75} aria-hidden />
                Limpar
              </button>
              <button
                type="button"
                className="botao botao-primario"
                disabled={faltando.length > 0 || criando}
                onClick={criar}
              >
                {criando ? "Criando..." : "Criar nota"}
              </button>
            </>
          ) : undefined
        }
      />

      {idEscolhido === null || erroSchema || schema === null ? (
        <div className="tela-estrutura-corpo-leitura">
          {idEscolhido === null ? (
            <div className="estado-vazio-tela">
              <LayoutTemplate className="icone-lg" strokeWidth={1.75} aria-hidden />
              <p className="legenda">Escolha um molde na lista.</p>
            </div>
          ) : erroSchema ? (
            <p className="erro" role="alert">
              {erroSchema}
            </p>
          ) : (
            <p className="legenda" role="status">
              Carregando o molde...
            </p>
          )}
        </div>
      ) : (
        <div
          className="tela-estrutura-corpo-grade templates-corpo"
          data-previa={mostrarPrevia ? "ativa" : "oculta"}
        >
          <div className="templates-grade">
            <form
              className="formulario-molde cartao"
              onSubmit={(e) => {
                e.preventDefault();
                if (faltando.length === 0) criar();
              }}
            >
              {schema.targetPath && (
                <div className="templates-destino-banner">
                  <FolderOutput className="templates-destino-icone" size={16} strokeWidth={1.75} aria-hidden />
                  <div className="templates-destino-texto">
                    <span className="templates-destino-rotulo">Destino padrão</span>
                    <code className="mono templates-destino-caminho">{schema.targetPath}</code>
                  </div>
                </div>
              )}

              <div className="templates-campos-lista">
                {schema.fields.map((campo) => (
                  <CampoFormulario
                    key={campo.name}
                    campo={campo}
                    valor={valores[campo.name]}
                    aoMudar={(v) => mudarCampo(campo.name, v)}
                  />
                ))}
              </div>

              <div className="templates-status-barra">
                {faltandoRotulos.length > 0 ? (
                  <div className="templates-status-linha templates-status-pendente" role="status">
                    <AlertCircle className="templates-status-icone" size={15} strokeWidth={1.75} aria-hidden />
                    <span>
                      {faltandoRotulos.length === 1
                        ? `Falta 1 campo obrigatório: ${faltandoRotulos[0]}.`
                        : `Faltam ${faltandoRotulos.length} campos obrigatórios: ${faltandoRotulos.join(", ")}.`}
                    </span>
                  </div>
                ) : (
                  <div className="templates-status-linha templates-status-pronto" role="status">
                    <CheckCircle2 className="templates-status-icone" size={15} strokeWidth={1.75} aria-hidden />
                    <span>Pronto para criar</span>
                  </div>
                )}

                {criada && (
                  <p className="templates-retorno-criada" role="status">
                    <CheckCircle2 className="icone-sm" strokeWidth={1.75} aria-hidden />
                    <span>
                      Nota criada em <code className="mono">{criada.file_path}</code>
                      {criada.renamed ? " (renomeada)" : ""}.
                    </span>
                  </p>
                )}

                {erroCriar && (
                  <p className="erro" role="alert">
                    {erroCriar}
                  </p>
                )}
              </div>
            </form>

            {mostrarPrevia && (
              <section className="cartao templates-previa-cartao" aria-label="Prévia do molde">
                <div className="templates-previa-topo">
                  <h2>Prévia</h2>
                  <div className="screen-header-segmentado" role="tablist" aria-label="Formato da prévia">
                    <button
                      type="button"
                      role="tab"
                      aria-selected={modoPrevia === "visualizacao"}
                      className="screen-header-segmento"
                      onClick={() => setModoPrevia("visualizacao")}
                    >
                      Visualização
                    </button>
                    <button
                      type="button"
                      role="tab"
                      aria-selected={modoPrevia === "markdown"}
                      className="screen-header-segmento"
                      onClick={() => setModoPrevia("markdown")}
                    >
                      Markdown
                    </button>
                  </div>
                </div>

                <div className="templates-previa-corpo">
                  {previa?.target_path && (
                    <div className="templates-previa-destino">
                      <FileText size={14} strokeWidth={1.75} aria-hidden />
                      <span className="templates-previa-destino-rotulo">Destino:</span>
                      <code className="mono">{previa.target_path}</code>
                    </div>
                  )}

                  {erroPrevia && (
                    <p className="erro previa-erro" role="alert">
                      {erroPrevia}
                    </p>
                  )}

                  {!erroPrevia && faltando.length > 0 && (
                    <div className="templates-previa-vazia" role="status" aria-live="polite">
                      {mensagemCamposObrigatoriosPrevia(faltandoRotulos)}
                    </div>
                  )}

                  {previa?.warnings.map((w, i) => (
                    <p key={i} className="templates-previa-aviso">
                      {w}
                    </p>
                  ))}

                  {previa &&
                    (modoPrevia === "visualizacao" ? (
                      <>
                        {propriedades.length > 0 && (
                          <dl className="templates-previa-props" aria-label="Propriedades da nota">
                            {propriedades.map((prop, idx) => (
                              <Fragment key={`${prop.chave}-${idx}`}>
                                <dt>{prop.chave}</dt>
                                <dd>{prop.valor}</dd>
                              </Fragment>
                            ))}
                          </dl>
                        )}
                        <div className="templates-previa-markdown">
                          <ReactMarkdown
                            remarkPlugins={[remarkGfm]}
                            components={COMPONENTES_MARKDOWN_PREVIA}
                          >
                            {corpo || (propriedades.length === 0 ? previa.markdown : "")}
                          </ReactMarkdown>
                        </div>
                      </>
                    ) : (
                      <pre className="previa-molde templates-previa-bruto">{previa.markdown}</pre>
                    ))}
                </div>
              </section>
            )}
          </div>
        </div>
      )}
    </div>
  );
}
