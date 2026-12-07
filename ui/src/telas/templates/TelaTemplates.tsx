import {
  Fragment,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import ReactMarkdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import {
  AlertCircle,
  CheckCircle2,
  Eye,
  EyeOff,
  FilePlus2,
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
import { extrairCampoDeErroPrevia, mensagemPreviaPtBr } from "./previaPtBr";
import { moldeCriarNota, moldePrevia, moldeSchema } from "./apiMoldes";
import type { NotaCriada, ResultadoPreview } from "./apiMoldes";
import {
  carregarListaMoldes,
  registrarConfirmacaoTrocaMolde,
  registrarContagemCamposMolde,
  useEstadoTemplates,
} from "./estadoTemplates";
import {
  formatarDestinoCalculado,
  formularioMoldeModificado,
  mensagemCamposObrigatoriosPrevia,
  montarDados,
  nomeTipoCampoPtBr,
  resumoObrigatorios,
  rotuloCampoMolde,
  rotuloRegraColisao,
  separarFrontmatterPrevia,
  tituloMolde,
  validarCamposFormulario,
  valoresIniciais,
  type EspecDeCampo,
  type SchemaDeMolde,
  type ValorCampo,
} from "./formularioMolde";

/** Atraso entre a última mudança do formulário e a prévia. */
const ATRASO_PREVIA_MS = 300;

type ModoPrevia = "visualizacao" | "markdown" | "estrutura";
type VisaoEstreita = "formulario" | "previa";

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

function focarCampo(nomeCampo: string) {
  const elemento = document.getElementById(`molde-campo-${nomeCampo}`);
  if (elemento instanceof HTMLElement) {
    elemento.scrollIntoView({ behavior: "smooth", block: "center" });
    elemento.focus();
  }
}

/** Campo do formulário, de acordo com o tipo declarado no schema. */
function CampoFormulario({
  campo,
  valor,
  erroInline,
  aoMudar,
  aoSair,
}: {
  campo: EspecDeCampo;
  valor: ValorCampo | undefined;
  erroInline?: string;
  aoMudar: (v: ValorCampo) => void;
  aoSair: () => void;
}) {
  const id = `molde-campo-${campo.name}`;
  const idErro = `${id}-erro`;
  const texto = typeof valor === "string" ? valor : "";
  const rotulo = rotuloCampoMolde(campo.name);
  const invalido = Boolean(erroInline);

  if (campo.type === "boolean") {
    return (
      <div className="templates-campo-grupo">
        <label className="templates-boolean-faixa" htmlFor={id}>
          <input
            id={id}
            type="checkbox"
            checked={valor === true}
            onChange={(e) => aoMudar(e.target.checked)}
            onBlur={aoSair}
          />
          <span className="templates-boolean-corpo">
            <span className="templates-campo-cabecalho">
              <span className="templates-campo-titulos">
                <span className="templates-campo-rotulo">{rotulo}</span>
                <code className="templates-campo-chave mono">{campo.name}</code>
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
          aria-invalid={invalido || undefined}
          aria-describedby={invalido ? idErro : undefined}
          onChange={(e) => aoMudar(e.target.value)}
          onBlur={aoSair}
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
          aria-invalid={invalido || undefined}
          aria-describedby={invalido ? idErro : undefined}
          onChange={(e) => aoMudar(e.target.value)}
          onBlur={aoSair}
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
          aria-invalid={invalido || undefined}
          aria-describedby={invalido ? idErro : undefined}
          onChange={(e) => aoMudar(e.target.value)}
          onBlur={aoSair}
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
          aria-invalid={invalido || undefined}
          aria-describedby={invalido ? idErro : undefined}
          onChange={(e) => aoMudar(e.target.value)}
          onBlur={aoSair}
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
          aria-invalid={invalido || undefined}
          aria-describedby={invalido ? idErro : undefined}
          onChange={(e) => aoMudar(e.target.value)}
          onBlur={aoSair}
        />
      );
      break;
    case "table":
      controle = (
        <TabelaCampo
          id={id}
          campo={campo}
          rotulo={rotulo}
          linhas={Array.isArray(valor) ? valor : []}
          invalido={invalido}
          aoMudar={aoMudar}
          aoSair={aoSair}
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
          aria-invalid={invalido || undefined}
          aria-describedby={invalido ? idErro : undefined}
          onChange={(e) => aoMudar(e.target.value)}
          onBlur={aoSair}
        />
      );
  }

  return (
    <div className="templates-campo-grupo" data-invalido={invalido ? "true" : undefined}>
      <div className="templates-campo-cabecalho">
        <span className="templates-campo-titulos">
          <label
            className="templates-campo-rotulo"
            htmlFor={campo.type === "table" ? undefined : id}
          >
            {rotulo}
          </label>
          <code className="templates-campo-chave mono">{campo.name}</code>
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
      {invalido && (
        <span id={idErro} className="templates-campo-erro" role="alert">
          <AlertCircle className="icone-sm" strokeWidth={1.75} aria-hidden />
          {erroInline}
        </span>
      )}
    </div>
  );
}

/** Tabela editável de um campo `table`. */
function TabelaCampo({
  id,
  campo,
  rotulo,
  linhas,
  invalido,
  aoMudar,
  aoSair,
}: {
  id: string;
  campo: EspecDeCampo;
  rotulo: string;
  linhas: string[][];
  invalido: boolean;
  aoMudar: (v: ValorCampo) => void;
  aoSair: () => void;
}) {
  const colunas = campo.columns ?? [];

  function mudarCelula(linha: number, coluna: number, texto: string) {
    aoMudar(linhas.map((l, i) => (i === linha ? l.map((c, j) => (j === coluna ? texto : c)) : l)));
  }

  return (
    <div className="templates-tabela-bloco" id={id} tabIndex={-1}>
      <div className="templates-tabela-wrap" data-invalido={invalido ? "true" : undefined}>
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
                      aria-invalid={invalido || undefined}
                      value={linha[j] ?? ""}
                      onChange={(e) => mudarCelula(i, j, e.target.value)}
                      onBlur={aoSair}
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

/** Aba Estrutura do cartão de prévia: resume campos, tipos, obrigatoriedade e notas do molde. */
function AbaEstruturaMolde({ schema }: { schema: SchemaDeMolde }) {
  const regra = rotuloRegraColisao(schema.collisionRule);
  return (
    <div className="templates-estrutura-bloco">
      <div className="templates-estrutura-resumo">
        <div>
          <span className="templates-estrutura-meta-rotulo">Identificador</span>
          <code className="mono">{schema.id}</code>
        </div>
        <div>
          <span className="templates-estrutura-meta-rotulo">Colisão</span>
          <span className={`templates-colisao-chip templates-colisao-${regra.tom}`}>
            {regra.texto}
          </span>
        </div>
        <div>
          <span className="templates-estrutura-meta-rotulo">Campos</span>
          <span className="templates-tabular">{schema.fields.length}</span>
        </div>
      </div>

      <ul className="templates-estrutura-lista" aria-label="Campos declarados no molde">
        {schema.fields.map((campo) => (
          <li key={campo.name} className="templates-estrutura-item">
            <div className="templates-estrutura-item-topo">
              <span className="templates-campo-titulos">
                <span className="templates-campo-rotulo">{rotuloCampoMolde(campo.name)}</span>
                <code className="templates-campo-chave mono">{campo.name}</code>
              </span>
              <span className="templates-estrutura-tags">
                <span className="templates-selo templates-selo-tipo">
                  {nomeTipoCampoPtBr(campo.type)}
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
            </div>
            {campo.description && <p className="templates-campo-ajuda">{campo.description}</p>}
            {campo.columns && campo.columns.length > 0 && (
              <p className="templates-estrutura-detalhe">
                Colunas: <span className="mono">{campo.columns.join(", ")}</span>
              </p>
            )}
          </li>
        ))}
      </ul>

      {schema.notes.length > 0 && (
        <div className="templates-estrutura-notas">
          <span className="templates-estrutura-meta-rotulo">Observações do molde</span>
          <ul>
            {schema.notes.map((nota, idx) => (
              <li key={idx}>{nota}</li>
            ))}
          </ul>
        </div>
      )}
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
  const [recarregarTick, setRecarregarTick] = useState(0);
  const [valores, setValores] = useState<Record<string, ValorCampo>>({});
  const [tocados, setTocados] = useState<Record<string, boolean>>({});
  const [tentouEnviar, setTentouEnviar] = useState(false);
  const [previa, setPrevia] = useState<ResultadoPreview | null>(null);
  const [erroPrevia, setErroPrevia] = useState<string | null>(null);
  const [campoErroPrevia, setCampoErroPrevia] = useState<string | null>(null);
  const [mostrarPrevia, setMostrarPrevia] = useState(true);
  const [modoPrevia, setModoPrevia] = useState<ModoPrevia>("visualizacao");
  const [visaoEstreita, setVisaoEstreita] = useState<VisaoEstreita>("formulario");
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
    setCampoErroPrevia(null);
    setTocados({});
    setTentouEnviar(false);
    setCriada(null);
    setErroCriar(null);
    setVisaoEstreita("formulario");
    if (idEscolhido === null) return;
    let ativo = true;
    moldeSchema(idEscolhido)
      .then((s) => {
        if (!ativo) return;
        setSchema(s);
        setValores(valoresIniciais(s));
        registrarContagemCamposMolde(s.id, s.fields.length);
      })
      .catch((e: unknown) => {
        if (ativo) setErroSchema(mensagemPreviaPtBr(mensagemDeErro(e)));
      });
    return () => {
      ativo = false;
    };
  }, [idEscolhido, recarregarTick]);

  const progresso = useMemo(
    () =>
      schema
        ? resumoObrigatorios(schema, valores)
        : { preenchidos: 0, total: 0, faltando: [] as string[] },
    [schema, valores],
  );
  const faltando = progresso.faltando;
  const faltandoRotulos = useMemo(() => faltando.map(rotuloCampoMolde), [faltando]);
  const errosFormato = useMemo(
    () => (schema ? validarCamposFormulario(schema, valores) : {}),
    [schema, valores],
  );
  const temErroFormato = Object.keys(errosFormato).length > 0;
  const modificado = useMemo(() => formularioMoldeModificado(schema, valores), [schema, valores]);
  const { propriedades, corpo } = useMemo(
    () => separarFrontmatterPrevia(previa?.markdown ?? ""),
    [previa?.markdown],
  );

  const destinoCalculado = useMemo(
    () => formatarDestinoCalculado(schema?.targetPath, previa?.target_path, valores),
    [schema?.targetPath, previa?.target_path, valores],
  );
  const regraColisao = useMemo(
    () => rotuloRegraColisao(schema?.collisionRule),
    [schema?.collisionRule],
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
      setErroPrevia(mensagemPreviaPtBr(montado.erro));
      setCampoErroPrevia(extrairCampoDeErroPrevia(montado.erro));
      return;
    }
    if (faltando.length > 0) {
      setPrevia(null);
      setErroPrevia(null);
      setCampoErroPrevia(null);
      return;
    }
    const temporizador = window.setTimeout(() => {
      moldePrevia(schema.id, montado.dados)
        .then((r) => {
          if (numero !== contadorPrevia.current) return;
          setPrevia(r);
          setErroPrevia(null);
          setCampoErroPrevia(null);
        })
        .catch((e: unknown) => {
          if (numero !== contadorPrevia.current) return;
          const bruto = mensagemDeErro(e);
          setErroPrevia(mensagemPreviaPtBr(bruto));
          setCampoErroPrevia(extrairCampoDeErroPrevia(bruto));
        });
    }, ATRASO_PREVIA_MS);
    return () => window.clearTimeout(temporizador);
  }, [schema, valores, faltando]);

  function mudarCampo(nome: string, valor: ValorCampo) {
    setValores((v) => ({ ...v, [nome]: valor }));
    setCriada(null);
    setErroCriar(null);
  }

  function marcarTocado(nome: string) {
    setTocados((t) => (t[nome] ? t : { ...t, [nome]: true }));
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
    setTocados({});
    setTentouEnviar(false);
    setCriada(null);
    setErroCriar(null);
  }

  const criar = useCallback(async () => {
    if (schema === null || criando) return;
    setTentouEnviar(true);
    if (faltando.length > 0) {
      focarCampo(faltando[0]);
      return;
    }
    const montado = montarDados(schema, valores);
    if ("erro" in montado) {
      setErroCriar(mensagemPreviaPtBr(montado.erro));
      const campoErro = extrairCampoDeErroPrevia(montado.erro);
      if (campoErro) focarCampo(campoErro);
      return;
    }
    const regra = schema.collisionRule?.trim().toLowerCase();
    if (regra === "overwrite" || regra === "replace") {
      const destino = destinoCalculado || previa?.target_path || schema.targetPath;
      const confirmado = await confirmar({
        titulo: "Sobrescrever nota se existir?",
        mensagem: destino
          ? `Este molde substitui notas existentes.\nSe já houver um arquivo em "${destino}", o conteúdo anterior será sobrescrito.`
          : "Este molde substitui notas existentes.\nSe já houver um arquivo no destino, o conteúdo anterior será sobrescrito.",
        rotuloConfirmar: "Criar e sobrescrever",
        perigosa: true,
      });
      if (!confirmado) return;
    }
    setCriando(true);
    setErroCriar(null);
    setCriada(null);
    try {
      const nota = await moldeCriarNota(schema.id, montado.dados);
      setCriada(nota);
      aoAbrirNota(nota.file_path);
    } catch (e: unknown) {
      setErroCriar(mensagemPreviaPtBr(mensagemDeErro(e)));
    } finally {
      setCriando(false);
    }
  }, [schema, criando, faltando, valores, destinoCalculado, previa?.target_path, aoAbrirNota]);

  function aoTeclarFormulario(e: KeyboardEvent<HTMLFormElement>) {
    if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
      e.preventDefault();
      void criar();
    }
  }

  const prontoParaCriar = faltando.length === 0 && !temErroFormato;
  const cofreSemMoldes = lista !== null && lista.templates.length === 0;

  return (
    <div className="tela-estrutura-fixa templates-tela">
      <ScreenHeader
        titulo={schema ? tituloMolde(schema.id) : "Templates"}
        selo={schema ? <code className="templates-header-chip mono">{schema.id}</code> : undefined}
        meta={
          schema
            ? schema.description || "Preencha os campos do molde"
            : cofreSemMoldes
              ? "Nenhum molde encontrado em Templates/AI/"
              : "Escolha um molde na lista à esquerda"
        }
        acoes={
          schema ? (
            <>
              <button
                type="button"
                className="botao templates-acao-previa-desktop"
                aria-pressed={mostrarPrevia}
                onClick={() => setMostrarPrevia((v) => !v)}
              >
                {mostrarPrevia ? (
                  <EyeOff className="icone-sm" strokeWidth={1.75} aria-hidden />
                ) : (
                  <Eye className="icone-sm" strokeWidth={1.75} aria-hidden />
                )}
                {mostrarPrevia ? "Ocultar prévia" : "Mostrar prévia"}
              </button>
              <button type="button" className="botao" onClick={() => void limpar()}>
                <RotateCcw className="icone-sm" strokeWidth={1.75} aria-hidden />
                Limpar
              </button>
              <button
                type="button"
                className="botao botao-primario templates-botao-criar"
                disabled={!prontoParaCriar || criando}
                onClick={() => void criar()}
              >
                <FilePlus2 className="icone-sm" strokeWidth={1.75} aria-hidden />
                <span>{criando ? "Criando..." : "Criar nota"}</span>
              </button>
            </>
          ) : undefined
        }
      />

      {idEscolhido === null || erroSchema || schema === null ? (
        <div className="tela-estrutura-corpo-leitura templates-estado-container">
          {idEscolhido === null ? (
            <div className="estado-vazio-tela templates-estado-vazio">
              <LayoutTemplate className="icone-lg" strokeWidth={1.75} aria-hidden />
              <h2>{cofreSemMoldes ? "Nenhum molde no cofre" : "Escolha um molde na lista"}</h2>
              <p className="legenda">
                {cofreSemMoldes
                  ? "Adicione arquivos Markdown na pasta Templates/AI/ do seu cofre ou clique em Novo molde no painel esquerdo."
                  : "Selecione um molde no painel à esquerda para preencher o formulário e acompanhar a prévia ao vivo."}
              </p>
            </div>
          ) : erroSchema ? (
            <div className="templates-estado-erro cartao" role="alert">
              <AlertCircle className="icone-md" strokeWidth={1.75} aria-hidden />
              <div className="templates-estado-erro-texto">
                <h2>Não foi possível carregar o molde</h2>
                <p>{erroSchema}</p>
              </div>
              <button
                type="button"
                className="botao"
                onClick={() => setRecarregarTick((t) => t + 1)}
              >
                Tentar novamente
              </button>
            </div>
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
          data-visao-estreita={visaoEstreita}
        >
          <div className="templates-estreito-abas" role="tablist" aria-label="Alternar entre formulário e prévia">
            <button
              type="button"
              role="tab"
              aria-selected={visaoEstreita === "formulario"}
              className="templates-estreito-aba"
              onClick={() => setVisaoEstreita("formulario")}
            >
              Formulário
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={visaoEstreita === "previa"}
              className="templates-estreito-aba"
              onClick={() => setVisaoEstreita("previa")}
            >
              Prévia ao vivo
            </button>
          </div>

          <div className="templates-grade">
            <form
              className="formulario-molde cartao"
              noValidate
              onKeyDown={aoTeclarFormulario}
              onSubmit={(e) => {
                e.preventDefault();
                void criar();
              }}
            >
              <div className="templates-form-scroll">
                {(destinoCalculado || schema.collisionRule) && (
                  <div className="templates-destino-banner">
                    <div className="templates-destino-esquerda">
                      <FolderOutput
                        className="icone-sm templates-destino-icone"
                        strokeWidth={1.75}
                        aria-hidden
                      />
                      <span className="templates-destino-rotulo">Destino:</span>
                      <code className="mono templates-destino-caminho">
                        {destinoCalculado || "Definido ao preencher os campos"}
                      </code>
                    </div>
                    <span className={`templates-colisao-chip templates-colisao-${regraColisao.tom}`}>
                      {regraColisao.texto}
                    </span>
                  </div>
                )}

                <div className="templates-campos-lista">
                  {schema.fields.map((campo) => {
                    const faltandoEste = faltando.includes(campo.name);
                    const erroCampo =
                      errosFormato[campo.name] ??
                      (faltandoEste && (tocados[campo.name] || tentouEnviar)
                        ? `Preencha o campo obrigatório ${rotuloCampoMolde(campo.name)}.`
                        : undefined);

                    return (
                      <CampoFormulario
                        key={campo.name}
                        campo={campo}
                        valor={valores[campo.name]}
                        erroInline={erroCampo}
                        aoMudar={(v) => mudarCampo(campo.name, v)}
                        aoSair={() => marcarTocado(campo.name)}
                      />
                    );
                  })}
                </div>
              </div>

              <div className="templates-status-barra">
                <div className="templates-status-rodape-linha">
                  {prontoParaCriar ? (
                    <div className="templates-status-pill templates-status-pronto" role="status" aria-live="polite">
                      <CheckCircle2 className="icone-sm templates-status-icone" strokeWidth={1.75} aria-hidden />
                      <span className="templates-tabular">
                        {progresso.total > 0
                          ? `Pronto para criar · ${progresso.preenchidos}/${progresso.total} obrigatórios preenchidos`
                          : "Pronto para criar"}
                      </span>
                    </div>
                  ) : (
                    <div className="templates-status-pill templates-status-pendente" role="status" aria-live="polite">
                      <AlertCircle className="icone-sm templates-status-icone" strokeWidth={1.75} aria-hidden />
                      <span className="templates-tabular">
                        {progresso.total > 0
                          ? `${progresso.preenchidos}/${progresso.total} obrigatórios preenchidos`
                          : "Corrija os campos com erro"}
                      </span>
                    </div>
                  )}
                  <span className="templates-atalho-dica mono">Ctrl+Enter para criar</span>
                </div>

                {criada && (
                  <div className="templates-retorno-criada" role="status" aria-live="polite">
                    <div className="templates-retorno-criada-texto">
                      <CheckCircle2 className="icone-sm" strokeWidth={1.75} aria-hidden />
                      <span>
                        Nota criada em <code className="mono">{criada.file_path}</code>
                        {criada.renamed ? " (renomeada)" : ""}.
                      </span>
                    </div>
                    <button
                      type="button"
                      className="botao templates-retorno-abrir"
                      onClick={() => aoAbrirNota(criada.file_path)}
                    >
                      Abrir
                    </button>
                  </div>
                )}

                {erroCriar && (
                  <p className="erro templates-erro-criar" role="alert">
                    {erroCriar}
                  </p>
                )}
              </div>
            </form>

            <section className="cartao templates-previa-cartao" aria-label="Prévia ao vivo do molde">
              <div className="templates-previa-topo">
                <div className="templates-previa-titulo">
                  <Eye className="icone-sm" strokeWidth={1.75} aria-hidden />
                  <h2>Prévia ao vivo</h2>
                </div>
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
                  <button
                    type="button"
                    role="tab"
                    aria-selected={modoPrevia === "estrutura"}
                    className="screen-header-segmento"
                    onClick={() => setModoPrevia("estrutura")}
                  >
                    Estrutura
                  </button>
                </div>
              </div>

              <div className="templates-previa-corpo">
                {modoPrevia === "estrutura" ? (
                  <AbaEstruturaMolde schema={schema} />
                ) : (
                  <>
                    {previa?.target_path && (
                      <div className="templates-previa-destino">
                        <FileText className="icone-sm" strokeWidth={1.75} aria-hidden />
                        <code className="mono">{previa.target_path}</code>
                      </div>
                    )}

                    {erroPrevia && (
                      <div className="templates-previa-erro-caixa" role="alert">
                        <div className="templates-previa-erro-texto">
                          <AlertCircle className="icone-sm" strokeWidth={1.75} aria-hidden />
                          <span>{erroPrevia}</span>
                        </div>
                        {campoErroPrevia && (
                          <button
                            type="button"
                            className="botao templates-ir-campo"
                            onClick={() => {
                              setVisaoEstreita("formulario");
                              window.setTimeout(() => focarCampo(campoErroPrevia), 0);
                            }}
                          >
                            Ir para o campo
                          </button>
                        )}
                      </div>
                    )}

                    {!erroPrevia && faltando.length > 0 && (
                      <div className="templates-previa-vazia" role="status" aria-live="polite">
                        <p>{mensagemCamposObrigatoriosPrevia(faltandoRotulos)}</p>
                        <button
                          type="button"
                          className="botao templates-ir-campo"
                          onClick={() => {
                            setVisaoEstreita("formulario");
                            window.setTimeout(() => focarCampo(faltando[0]), 0);
                          }}
                        >
                          Ir para o campo
                        </button>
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
                            <div className="templates-previa-props-caixa">
                              <span className="templates-previa-props-titulo">
                                PROPRIEDADES DA NOTA
                              </span>
                              <dl className="templates-previa-props" aria-label="Propriedades da nota">
                                {propriedades.map((prop, idx) => (
                                  <Fragment key={`${prop.chave}-${idx}`}>
                                    <dt>{prop.chave}</dt>
                                    <dd>{prop.valor}</dd>
                                  </Fragment>
                                ))}
                              </dl>
                            </div>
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
                  </>
                )}
              </div>
            </section>
          </div>
        </div>
      )}
    </div>
  );
}
