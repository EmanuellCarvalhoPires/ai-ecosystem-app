import { Fragment, useEffect, useMemo, useState } from "react";
import {
  BookOpen,
  Check,
  ChevronLeft,
  ChevronRight,
  Copy,
  Database,
  GitBranch,
  Headset,
  Kanban,
  ListFilter,
  Package,
  RefreshCw,
  Search,
  Shield,
  Zap,
  type LucideIcon,
} from "lucide-react";
import {
  type CampoInstanciaResumo,
  type InstanciaResumo,
  type PacoteApiResumo,
  type RequestApiResumo,
  type ToolApiResumo,
} from "../api";
import { cacheCatalogo, useCatalogoApi } from "./segredos/catalogoCache";

export type TipoCatalogo = "instancias" | "tools" | "requests";

const TITULOS_CATALOGO: Readonly<Record<TipoCatalogo, string>> = {
  instancias: "Instâncias",
  tools: "Catálogo de API",
  requests: "Requests HTTP",
};

const DESCRICOES_CATALOGO: Readonly<Record<TipoCatalogo, string>> = {
  instancias:
    "Contas e serviços mapeados nas notas do cofre (URL, e-mail e tags). Campos sensíveis ficam sempre ocultos.",
  tools:
    "Operações prontas que os agentes chamam pelo nome, agrupadas por pacote. Somente leitura; valores secretos nunca aparecem.",
  requests:
    "Modelos de chamada HTTP dos pacotes instalados, com método, caminho e parâmetros.",
};

/** Retorna as classes semânticas (contraste WCAG 2.2 AA nos temas claro e escuro) para badges de método HTTP. */
export function classeMetodoHttp(metodo: string | null | undefined): string {
  switch ((metodo ?? "").trim().toUpperCase()) {
    case "GET":
      return "env-metodo-badge env-metodo-get";
    case "POST":
      return "env-metodo-badge env-metodo-post";
    case "PUT":
      return "env-metodo-badge env-metodo-put";
    case "PATCH":
      return "env-metodo-badge env-metodo-patch";
    case "DELETE":
      return "env-metodo-badge env-metodo-delete";
    default:
      return "env-metodo-badge env-metodo-outro";
  }
}

/** Esqueleto da lista enquanto o catálogo carrega pela primeira vez. */
function EsqueletoCatalogo({ tipo }: { tipo: TipoCatalogo }) {
  const linhas = tipo === "instancias" ? 6 : 8;
  return (
    <div className="env-esqueleto" role="status">
      <span className="so-leitor">Carregando o catálogo de API</span>
      {tipo === "tools" && (
        <div className="env-esqueleto-grade" aria-hidden>
          {Array.from({ length: 6 }, (_, i) => (
            <span key={i} className="env-esqueleto-bloco env-esqueleto-card" />
          ))}
        </div>
      )}
      <div className="env-esqueleto-filtros" aria-hidden>
        <span className="env-esqueleto-bloco env-esqueleto-campo" />
        <span className="env-esqueleto-bloco env-esqueleto-campo" />
      </div>
      <div className="env-esqueleto-tabela" aria-hidden>
        {Array.from({ length: linhas }, (_, i) => (
          <div key={i} className="env-esqueleto-linha">
            <span className="env-esqueleto-bloco env-esqueleto-texto-largo" />
            <span className="env-esqueleto-bloco env-esqueleto-texto" />
            <span className="env-esqueleto-bloco env-esqueleto-texto-curto" />
          </div>
        ))}
      </div>
    </div>
  );
}

export const OPCOES_PAGINA_CATALOGO = [25, 50, 100] as const;

const TERMOS_ATLASSIAN = [
  "jira",
  "confluence",
  "bitbucket",
  "jsm",
  "assets",
  "csm",
  "scim",
  "admin",
  "atlassian",
  "automation",
] as const;

const ALIAS_PREFIXOS_PACOTE: Readonly<Record<string, readonly string[]>> = {
  "jira-v3": ["jira v3", "jira cloud"],
  "jira cloud": ["jira v3", "jira cloud"],
  jsw: ["jsw", "jira software"],
  "jira software": ["jsw", "jira software"],
  jsm: ["jsm", "jsm ops", "forms", "jira service management"],
  "jsm-ops": ["jsm", "jsm ops", "forms", "jira service management"],
  forms: ["jsm", "jsm ops", "forms", "jira service management"],
  "jira service management": ["jsm", "jsm ops", "forms", "jira service management"],
  "jsm-assets": ["assets", "jsm assets"],
  "jsm assets": ["assets", "jsm assets"],
  "confluence-v1": ["confluence", "confluence v1", "confluence v2"],
  "confluence-v2": ["confluence", "confluence v1", "confluence v2"],
  confluence: ["confluence", "confluence v1", "confluence v2"],
  automation: ["automation", "automation for jira"],
  "automation for jira": ["automation", "automation for jira"],
};

export interface CardPacoteApi {
  chave: string;
  nome: string;
  familia: "Atlassian" | "Outros";
  referenciaIcone: Pick<PacoteApiResumo, "nome" | "id" | "service_tag">;
  totalTools: number;
  totalRequests: number;
  requestsSemTool: number;
  podeFiltrarTools: boolean;
}

export interface ResultadoPaginacao<T> {
  itens: T[];
  pagina: number;
  totalPaginas: number;
  totalItens: number;
  inicio: number;
  fim: number;
}

function normalizar(texto: string): string {
  return texto.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase();
}

function normalizarChave(texto: string): string {
  return normalizar(texto).replace(/\s+/g, " ").trim();
}

/** Texto de busca que casa com qualquer campo; vazio casa com tudo. */
export function casa(busca: string, ...campos: Array<string | null | undefined>): boolean {
  const termo = normalizar(busca.trim());
  if (!termo) return true;
  return campos.some((c) => normalizar(c ?? "").includes(termo));
}

/** Formata o valor de um campo de instância garantindo que campos marcados como ocultos nunca exponham texto. */
export function formatarCampoInstancia(campo: CampoInstanciaResumo): string {
  if (campo.oculto) {
    return "(oculto: use um placeholder de segredo)";
  }
  return campo.valor.trim() || "—";
}

export function filtrarInstancias(
  lista: InstanciaResumo[],
  busca: string,
  tagFiltro = "",
): InstanciaResumo[] {
  return lista.filter((i) => {
    if (tagFiltro && !i.tags.includes(tagFiltro)) {
      return false;
    }
    const nomesCampos = i.campos.map((c) => `${c.nome} ${c.oculto ? "" : c.valor}`).join(" ");
    return casa(busca, i.nome, i.caminho, i.id, i.tags.join(" "), nomesCampos);
  });
}

export function filtrarTools(
  lista: ToolApiResumo[],
  busca: string,
  categoriaFiltro = "",
  efeitoFiltro: "" | "leitura" | "grava" = "",
): ToolApiResumo[] {
  return lista.filter((t) => {
    if (categoriaFiltro && t.categoria !== categoriaFiltro) {
      return false;
    }
    if (efeitoFiltro === "grava" && !t.grava) {
      return false;
    }
    if (efeitoFiltro === "leitura" && t.grava) {
      return false;
    }
    return casa(
      busca,
      t.id,
      t.titulo,
      t.categoria,
      t.descricao,
      t.metodo,
      t.path,
      t.service_tag,
      t.parametros.join(" "),
    );
  });
}

export function filtrarRequests(
  lista: RequestApiResumo[],
  busca: string,
  metodoFiltro = "",
  categoriaFiltro = "",
): RequestApiResumo[] {
  return lista.filter((r) => {
    if (metodoFiltro && r.metodo.toUpperCase() !== metodoFiltro.toUpperCase()) {
      return false;
    }
    if (categoriaFiltro && (r.categoria ?? "") !== categoriaFiltro) {
      return false;
    }
    return casa(
      busca,
      r.id,
      r.titulo,
      r.path,
      r.metodo,
      r.categoria,
      r.descricao,
      (r.tools_vinculadas ?? []).join(" "),
    );
  });
}

/** Classifica se um pacote pertence à família Atlassian conforme nome, id ou service_tag. */
export function ehPacoteAtlassian(
  pacote: Pick<PacoteApiResumo, "nome" | "id" | "service_tag">,
): boolean {
  const texto = normalizar(`${pacote.nome} ${pacote.id} ${pacote.service_tag ?? ""}`);
  return TERMOS_ATLASSIAN.some((termo) => texto.includes(termo));
}

/** Escolhe o ícone Lucide semântico para um pacote de API. */
export function iconeDoPacote(
  pacote: Pick<PacoteApiResumo, "nome" | "id" | "service_tag">,
): LucideIcon {
  const texto = normalizar(`${pacote.nome} ${pacote.id} ${pacote.service_tag ?? ""}`);
  if (texto.includes("bitbucket")) return GitBranch;
  if (texto.includes("confluence")) return BookOpen;
  if (texto.includes("assets")) return Database;
  if (texto.includes("automation")) return Zap;
  if (
    texto.includes("jsm") ||
    texto.includes("service management") ||
    texto.includes("csm") ||
    texto.includes("forms")
  ) {
    return Headset;
  }
  if (texto.includes("admin") || texto.includes("scim")) return Shield;
  if (texto.includes("jira") || texto.includes("jsw") || texto.includes("trello")) return Kanban;
  return Package;
}

/** Formata a contagem exibida no card do pacote, evitando "0 tools" enganoso quando há requests. */
export function formatarContagemPacote(
  totalTools: number,
  totalRequests: number,
  requestsSemTool: number,
): string {
  if (totalTools > 0) {
    const textoTools = `${totalTools} ${totalTools === 1 ? "tool" : "tools"}`;
    if (requestsSemTool > 0) {
      const textoReq = `${requestsSemTool} ${requestsSemTool === 1 ? "request" : "requests"}`;
      return `${textoTools} · ${textoReq}`;
    }
    return textoTools;
  }
  if (totalRequests > 0) {
    return `${totalRequests} ${totalRequests === 1 ? "request" : "requests"}`;
  }
  return "0 tools";
}

function extrairPrefixoRequest(req: RequestApiResumo): string {
  const fonte = req.titulo.trim() || req.id.trim();
  const idx = fonte.indexOf(" - ");
  if (idx <= 0) return "";
  return normalizarChave(fonte.slice(0, idx));
}

/**
 * Consolida pacotes de mesmo nome (ex.: múltiplas versões do Confluence ou subpacotes do JSM)
 * em cards agrupados por família (`Atlassian` e `Outros`) com contagem real de tools e requests.
 */
export function montarCardsPacotes(
  pacotes: readonly PacoteApiResumo[],
  tools: readonly ToolApiResumo[],
  requests: readonly RequestApiResumo[],
  categoriasTools: readonly string[],
): CardPacoteApi[] {
  const categoriaPorToolId = new Map<string, string>();
  for (const t of tools) {
    if (t.categoria) {
      categoriaPorToolId.set(t.id, normalizarChave(t.categoria));
    }
  }

  interface GrupoAcumulado {
    chave: string;
    nome: string;
    itens: PacoteApiResumo[];
    chavesDiretas: Set<string>;
    prefixosAceitos: Set<string>;
    totalTools: number;
    totalRequests: number;
    requestsSemTool: number;
  }

  const ordem: string[] = [];
  const grupos = new Map<string, GrupoAcumulado>();

  for (const p of pacotes) {
    const nome = p.nome.trim() || p.app.trim() || p.pasta?.trim() || p.id.trim() || p.arquivo;
    const chave = normalizarChave(nome);
    let grupo = grupos.get(chave);
    if (!grupo) {
      grupo = {
        chave,
        nome,
        itens: [],
        chavesDiretas: new Set(),
        prefixosAceitos: new Set(),
        totalTools: 0,
        totalRequests: 0,
        requestsSemTool: 0,
      };
      grupos.set(chave, grupo);
      ordem.push(chave);
    }

    grupo.itens.push(p);
    grupo.totalTools += p.total_tools;

    const candidatos = [
      p.nome,
      p.app,
      p.pasta ?? "",
      p.id,
      p.tag.split("/").pop() ?? "",
    ];
    for (const candidato of candidatos) {
      const limpo = normalizarChave(candidato);
      if (!limpo) continue;
      grupo.chavesDiretas.add(limpo);
      grupo.prefixosAceitos.add(limpo);
      const aliases = ALIAS_PREFIXOS_PACOTE[limpo];
      if (aliases) {
        for (const alias of aliases) {
          grupo.prefixosAceitos.add(alias);
        }
      }
    }
  }

  const categoriasToolsNorm = new Set(categoriasTools.map(normalizarChave));
  const listaGrupos = ordem.map((c) => grupos.get(c)!);

  for (const req of requests) {
    let destino: GrupoAcumulado | undefined;

    for (const toolId of req.tools_vinculadas ?? []) {
      const catTool = categoriaPorToolId.get(toolId);
      if (catTool) {
        destino = grupos.get(catTool);
        if (destino) break;
      }
    }

    if (!destino && req.categoria) {
      const catReq = normalizarChave(req.categoria);
      destino = listaGrupos.find((g) => g.chavesDiretas.has(catReq));
    }

    if (!destino) {
      const prefixo = extrairPrefixoRequest(req);
      if (prefixo) {
        destino = listaGrupos.find((g) => g.prefixosAceitos.has(prefixo));
      }
    }

    if (destino) {
      destino.totalRequests += 1;
      if ((req.tools_vinculadas ?? []).length === 0) {
        destino.requestsSemTool += 1;
      }
    }
  }

  return listaGrupos.map((g) => {
    const referencia = g.itens[0];
    const ehAtlassian = g.itens.some((item) => ehPacoteAtlassian(item));
    return {
      chave: g.chave,
      nome: g.nome,
      familia: ehAtlassian ? "Atlassian" : "Outros",
      referenciaIcone: referencia,
      totalTools: g.totalTools,
      totalRequests: g.totalRequests,
      requestsSemTool: g.requestsSemTool,
      podeFiltrarTools: categoriasToolsNorm.has(g.chave) && g.totalTools > 0,
    };
  });
}

/** Fatia uma lista para a página atual garantindo índices válidos e intervalo humano 1-based. */
export function paginarLista<T>(
  lista: readonly T[],
  paginaSolicitada: number,
  porPagina: number,
): ResultadoPaginacao<T> {
  const totalItens = lista.length;
  const tamanho = Math.max(1, porPagina);
  const totalPaginas = Math.max(1, Math.ceil(totalItens / tamanho));
  const pagina = Math.min(Math.max(1, paginaSolicitada), totalPaginas);
  if (totalItens === 0) {
    return { itens: [], pagina: 1, totalPaginas: 1, totalItens: 0, inicio: 0, fim: 0 };
  }
  const inicioIndice = (pagina - 1) * tamanho;
  const fimIndice = Math.min(inicioIndice + tamanho, totalItens);
  return {
    itens: lista.slice(inicioIndice, fimIndice),
    pagina,
    totalPaginas,
    totalItens,
    inicio: inicioIndice + 1,
    fim: fimIndice,
  };
}

function BarraPaginacao({
  paginacao,
  porPagina,
  aoMudarPagina,
  aoMudarPorPagina,
}: {
  paginacao: ResultadoPaginacao<unknown>;
  porPagina: number;
  aoMudarPagina: (novaPagina: number) => void;
  aoMudarPorPagina: (novoTamanho: number) => void;
}) {
  if (paginacao.totalItens === 0) return null;

  return (
    <div className="catalogo-paginacao" role="navigation" aria-label="Paginação">
      <span className="legenda catalogo-paginacao-info" role="status">
        Mostrando {paginacao.inicio}–{paginacao.fim} de {paginacao.totalItens} · Página{" "}
        {paginacao.pagina} de {paginacao.totalPaginas}
      </span>

      <div className="catalogo-paginacao-controles">
        <label className="catalogo-paginacao-tamanho">
          <span className="so-leitor">Itens por página</span>
          <select
            className="campo"
            aria-label="Itens por página"
            value={porPagina}
            onChange={(e) => aoMudarPorPagina(Number(e.target.value))}
          >
            {OPCOES_PAGINA_CATALOGO.map((opcao) => (
              <option key={opcao} value={opcao}>
                {opcao} por página
              </option>
            ))}
          </select>
        </label>

        <div className="linha-botoes">
          <button
            type="button"
            className="botao catalogo-botao-compacto"
            disabled={paginacao.pagina <= 1}
            onClick={() => aoMudarPagina(paginacao.pagina - 1)}
          >
            <ChevronLeft className="icone-sm" strokeWidth={1.75} aria-hidden />
            Anterior
          </button>
          <button
            type="button"
            className="botao catalogo-botao-compacto"
            disabled={paginacao.pagina >= paginacao.totalPaginas}
            onClick={() => aoMudarPagina(paginacao.pagina + 1)}
          >
            Próxima
            <ChevronRight className="icone-sm" strokeWidth={1.75} aria-hidden />
          </button>
        </div>
      </div>
    </div>
  );
}

/** Consulta somente leitura de instâncias, tools de API e requests do cofre. Valores de segredo nunca chegam aqui. */
export function CatalogoApi({ tipo }: { tipo: TipoCatalogo }) {
  const { dados, carregando, atualizando, erro } = useCatalogoApi();
  const [busca, setBusca] = useState("");
  const [tagInstancia, setTagInstancia] = useState("");
  const [categoriaTool, setCategoriaTool] = useState("");
  const [efeitoTool, setEfeitoTool] = useState<"" | "leitura" | "grava">("");
  const [metodoReq, setMetodoReq] = useState("");
  const [categoriaReq, setCategoriaReq] = useState("");
  const [aberto, setAberto] = useState<string | null>(null);
  const [copiadoId, setCopiadoId] = useState<string | null>(null);
  const [pagina, setPagina] = useState(1);
  const [porPagina, setPorPagina] = useState<number>(25);

  const ocupado = carregando || atualizando;

  useEffect(() => {
    setAberto(null);
    setPagina(1);
  }, [tipo]);

  const titulo = TITULOS_CATALOGO[tipo];

  const tagsDisponiveis = useMemo(() => {
    const set = new Set<string>();
    for (const i of dados?.instancias ?? []) {
      for (const t of i.tags) set.add(t);
    }
    return [...set].sort((a, b) => a.localeCompare(b));
  }, [dados]);

  const categoriasTools = useMemo(() => {
    const set = new Set<string>();
    for (const t of dados?.tools ?? []) {
      if (t.categoria) set.add(t.categoria);
    }
    return [...set].sort((a, b) => a.localeCompare(b));
  }, [dados]);

  const metodosRequests = useMemo(() => {
    const set = new Set<string>();
    for (const r of dados?.requests ?? []) {
      if (r.metodo) set.add(r.metodo.toUpperCase());
    }
    return [...set].sort((a, b) => a.localeCompare(b));
  }, [dados]);

  const categoriasRequests = useMemo(() => {
    const set = new Set<string>();
    for (const r of dados?.requests ?? []) {
      if (r.categoria) set.add(r.categoria);
    }
    return [...set].sort((a, b) => a.localeCompare(b));
  }, [dados]);

  const instancias = useMemo(
    () => filtrarInstancias(dados?.instancias ?? [], busca, tagInstancia),
    [dados, busca, tagInstancia],
  );
  const tools = useMemo(
    () => filtrarTools(dados?.tools ?? [], busca, categoriaTool, efeitoTool),
    [dados, busca, categoriaTool, efeitoTool],
  );
  const requests = useMemo(
    () => filtrarRequests(dados?.requests ?? [], busca, metodoReq, categoriaReq),
    [dados, busca, metodoReq, categoriaReq],
  );

  const cardsPacotes = useMemo(
    () =>
      montarCardsPacotes(
        dados?.pacotes ?? [],
        dados?.tools ?? [],
        dados?.requests ?? [],
        categoriasTools,
      ),
    [dados, categoriasTools],
  );

  const gruposPacotes = useMemo(() => {
    const atlassian = cardsPacotes.filter((c) => c.familia === "Atlassian");
    const outros = cardsPacotes.filter((c) => c.familia === "Outros");
    const grupos: Array<{ titulo: "Atlassian" | "Outros"; itens: CardPacoteApi[] }> = [];
    if (atlassian.length > 0) grupos.push({ titulo: "Atlassian", itens: atlassian });
    if (outros.length > 0) grupos.push({ titulo: "Outros", itens: outros });
    return grupos;
  }, [cardsPacotes]);

  const toolsPaginadas = useMemo(
    () => paginarLista(tools, pagina, porPagina),
    [tools, pagina, porPagina],
  );
  const requestsPaginadas = useMemo(
    () => paginarLista(requests, pagina, porPagina),
    [requests, pagina, porPagina],
  );

  const total =
    tipo === "instancias"
      ? instancias.length
      : tipo === "tools"
        ? tools.length
        : requests.length;

  const temFiltroAtivo =
    busca.trim() !== "" ||
    (tipo === "instancias" && tagInstancia !== "") ||
    (tipo === "tools" && (categoriaTool !== "" || efeitoTool !== "")) ||
    (tipo === "requests" && (metodoReq !== "" || categoriaReq !== ""));

  function limparFiltros() {
    setBusca("");
    setTagInstancia("");
    setCategoriaTool("");
    setEfeitoTool("");
    setMetodoReq("");
    setCategoriaReq("");
    setPagina(1);
    setAberto(null);
  }

  function alternarFiltroPacote(nomePacote: string) {
    setCategoriaTool((atual) => (atual === nomePacote ? "" : nomePacote));
    setPagina(1);
    setAberto(null);
  }

  async function copiarTexto(id: string, texto: string) {
    try {
      await navigator.clipboard.writeText(texto);
      setCopiadoId(id);
      setTimeout(() => {
        setCopiadoId((atual) => (atual === id ? null : atual));
      }, 2000);
    } catch {
      // Sem permissão de área de transferência no ambiente de teste.
    }
  }

  return (
    <section className="secao catalogo-secao" id={`seg-${tipo}`} aria-busy={ocupado}>
      <div className="env-secao-topo">
        <div className="env-secao-titulo">
          <h2>{titulo}</h2>
          <p className="legenda">{DESCRICOES_CATALOGO[tipo]}</p>
        </div>
        <div className="env-secao-acoes">
          {atualizando && (
            <span className="env-status-fundo" role="status">
              <RefreshCw className="icone-sm env-girando" strokeWidth={1.75} aria-hidden />
              Atualizando em segundo plano
            </span>
          )}
          <button
            type="button"
            className="botao catalogo-botao-compacto"
            onClick={() => void cacheCatalogo.recarregar()}
            disabled={ocupado}
            title="Relê os pacotes .db e as notas de instância do cofre"
            aria-label={`Atualizar ${titulo.toLowerCase()} a partir do cofre`}
          >
            <RefreshCw className="icone-sm" strokeWidth={1.75} aria-hidden />
            Atualizar
          </button>
        </div>
      </div>
      {erro && (
        <div className="env-erro-caixa" role="alert">
          <p className="erro">
            Não foi possível {dados ? "atualizar" : "carregar"} o catálogo: {erro}
          </p>
          <button
            type="button"
            className="botao catalogo-botao-compacto"
            onClick={() => void cacheCatalogo.recarregar()}
            disabled={ocupado}
          >
            Tentar de novo
          </button>
        </div>
      )}
      {!dados && !erro && <EsqueletoCatalogo tipo={tipo} />}
      {dados && (
        <>
          {tipo === "tools" && cardsPacotes.length > 0 && (
            <div className="pacotes-secao" aria-label="Pacotes de API carregados">
              <div className="pacotes-cabecalho">
                <div>
                  <h3>Pacotes de API ({cardsPacotes.length})</h3>
                  <p className="legenda">Clique num pacote para ver só as ferramentas dele.</p>
                </div>
                {categoriaTool && (
                  <button
                    type="button"
                    className="botao catalogo-botao-compacto"
                    onClick={() => alternarFiltroPacote(categoriaTool)}
                  >
                    Mostrar todos os pacotes
                  </button>
                )}
              </div>

              {gruposPacotes.map((grupo) => (
                <div key={grupo.titulo} className="pacotes-familia">
                  <h4 className="pacotes-familia-titulo">{grupo.titulo}</h4>
                  <div className="pacotes-grade">
                    {grupo.itens.map((card) => {
                      const Icone = iconeDoPacote(card.referenciaIcone);
                      const ativo = categoriaTool === card.nome;
                      const contagem = formatarContagemPacote(
                        card.totalTools,
                        card.totalRequests,
                        card.requestsSemTool,
                      );
                      // O card inteiro é o filtro: sem botão "Filtrar" disputando espaço com o nome.
                      return (
                        <button
                          type="button"
                          key={card.chave}
                          className={[
                            "pacote-card",
                            card.podeFiltrarTools ? "pacote-card-clicavel" : "",
                            ativo ? "pacote-card-ativo" : "",
                          ]
                            .filter(Boolean)
                            .join(" ")}
                          aria-pressed={card.podeFiltrarTools ? ativo : undefined}
                          disabled={!card.podeFiltrarTools}
                          title={
                            card.podeFiltrarTools
                              ? ativo
                                ? `Mostrar ferramentas de todos os pacotes`
                                : `Mostrar só as ferramentas de ${card.nome}`
                              : "Este pacote só tem requests (veja a seção Requests)"
                          }
                          onClick={() => alternarFiltroPacote(card.nome)}
                        >
                          <span className="pacote-card-icone" aria-hidden>
                            <Icone className="icone-md" strokeWidth={1.75} />
                          </span>

                          <span className="pacote-card-centro">
                            <strong className="pacote-card-nome">{card.nome}</strong>
                            <span className="pacote-card-meta">{contagem}</span>
                          </span>

                          {ativo ? (
                            <Check
                              className="icone-sm pacote-card-marca"
                              strokeWidth={1.75}
                              aria-hidden
                            />
                          ) : (
                            card.podeFiltrarTools && (
                              <ListFilter
                                className="icone-sm pacote-card-marca-repouso"
                                strokeWidth={1.75}
                                aria-hidden
                              />
                            )
                          )}
                        </button>
                      );
                    })}
                  </div>
                </div>
              ))}
            </div>
          )}

          <div className="env-barra-filtros catalogo-barra-filtros">
            <label className="env-busca-caixa">
              <Search className="icone-sm env-busca-icone" strokeWidth={1.75} aria-hidden />
              <span className="so-leitor">Buscar em {titulo.toLowerCase()}</span>
              <input
                className="env-busca-input"
                type="search"
                value={busca}
                onChange={(e) => {
                  setBusca(e.target.value);
                  setPagina(1);
                  setAberto(null);
                }}
                placeholder={`Buscar em ${titulo.toLowerCase()}...`}
                autoComplete="off"
              />
            </label>

            {tipo === "instancias" && tagsDisponiveis.length > 0 && (
              <label className="catalogo-filtro-inline">
                <span className="so-leitor">Tag de serviço</span>
                <select
                  className="campo catalogo-select-compacto"
                  aria-label="Filtrar por tag de serviço"
                  value={tagInstancia}
                  onChange={(e) => {
                    setTagInstancia(e.target.value);
                    setAberto(null);
                  }}
                >
                  <option value="">Todas as tags</option>
                  {tagsDisponiveis.map((t) => (
                    <option key={t} value={t}>
                      #{t}
                    </option>
                  ))}
                </select>
              </label>
            )}

            {tipo === "tools" && categoriasTools.length > 0 && (
              <label className="catalogo-filtro-inline">
                <span className="so-leitor">Categoria ou pacote</span>
                <select
                  className="campo catalogo-select-compacto"
                  aria-label="Filtrar por categoria ou pacote"
                  value={categoriaTool}
                  onChange={(e) => {
                    setCategoriaTool(e.target.value);
                    setPagina(1);
                    setAberto(null);
                  }}
                >
                  <option value="">Todos os pacotes</option>
                  {categoriasTools.map((c) => (
                    <option key={c} value={c}>
                      {c}
                    </option>
                  ))}
                </select>
              </label>
            )}

            {tipo === "tools" && (
              <div className="env-chips" role="group" aria-label="Filtrar por efeito">
                {(
                  [
                    { id: "", rotulo: "Todos" },
                    { id: "leitura", rotulo: "Leitura" },
                    { id: "grava", rotulo: "Gravação" },
                  ] as const
                ).map((opcao) => {
                  const ativo = efeitoTool === opcao.id;
                  return (
                    <button
                      key={opcao.id || "todos"}
                      type="button"
                      className={ativo ? "env-chip env-chip-ativo" : "env-chip"}
                      aria-pressed={ativo}
                      onClick={() => {
                        setEfeitoTool(opcao.id);
                        setPagina(1);
                        setAberto(null);
                      }}
                    >
                      {opcao.rotulo}
                    </button>
                  );
                })}
              </div>
            )}

            {tipo === "requests" && metodosRequests.length > 0 && (
              <div className="env-chips" role="group" aria-label="Filtrar por método HTTP">
                <button
                  type="button"
                  className={metodoReq === "" ? "env-chip env-chip-ativo" : "env-chip"}
                  aria-pressed={metodoReq === ""}
                  onClick={() => {
                    setMetodoReq("");
                    setPagina(1);
                    setAberto(null);
                  }}
                >
                  Todos
                </button>
                {metodosRequests.map((m) => {
                  const ativo = metodoReq === m;
                  return (
                    <button
                      key={m}
                      type="button"
                      className={ativo ? "env-chip env-chip-ativo" : "env-chip"}
                      aria-pressed={ativo}
                      onClick={() => {
                        setMetodoReq(ativo ? "" : m);
                        setPagina(1);
                        setAberto(null);
                      }}
                    >
                      {m}
                    </button>
                  );
                })}
              </div>
            )}

            {tipo === "requests" && categoriasRequests.length > 0 && (
              <label className="catalogo-filtro-inline">
                <span className="so-leitor">Categoria</span>
                <select
                  className="campo catalogo-select-compacto"
                  aria-label="Filtrar por categoria"
                  value={categoriaReq}
                  onChange={(e) => {
                    setCategoriaReq(e.target.value);
                    setPagina(1);
                    setAberto(null);
                  }}
                >
                  <option value="">Todas as categorias</option>
                  {categoriasRequests.map((c) => (
                    <option key={c} value={c}>
                      {c}
                    </option>
                  ))}
                </select>
              </label>
            )}

            {temFiltroAtivo && (
              <button
                type="button"
                className="botao catalogo-botao-compacto"
                onClick={limparFiltros}
              >
                Limpar filtros
              </button>
            )}
          </div>

          <p className="legenda" role="status">
            {total} {total === 1 ? "item" : "itens"}
            {copiadoId ? ` · Copiado: ${copiadoId}` : ""}
          </p>

          {dados.avisos.length > 0 && tipo !== "instancias" && (
            <details className="caixa-info">
              <summary>
                {dados.avisos.length === 1
                  ? "1 aviso ao carregar os pacotes"
                  : `${dados.avisos.length} avisos ao carregar os pacotes`}
              </summary>
              <ul className="lista-simples">
                {dados.avisos.map((a, i) => (
                  <li key={i} className="aviso">
                    {a}
                  </li>
                ))}
              </ul>
            </details>
          )}

          {total === 0 && (
            <p className="legenda">
              {temFiltroAtivo
                ? "Nenhum item corresponde aos filtros atuais."
                : "Nenhum item encontrado no cofre."}
            </p>
          )}

          {tipo === "instancias" && total > 0 && (
            <div className="env-tabela-cartao">
              <div className="tabela-rolagem">
                <table className="tabela tabela-quebra catalogo-tabela env-tabela-unificada catalogo-tabela-instancias">
                  <caption className="so-leitor">Instâncias</caption>
                  <thead>
                    <tr>
                      <th scope="col">Nome</th>
                      <th scope="col">Identificador / Tags</th>
                      <th scope="col">Nota</th>
                      <th scope="col">Campos</th>
                    </tr>
                  </thead>
                  <tbody>
                    {instancias.map((i) => {
                      const expandida = aberto === i.caminho;
                      return (
                        <Fragment key={i.caminho}>
                          <tr className={expandida ? "catalogo-linha-aberta" : undefined}>
                            <td>
                              <strong>{i.nome}</strong>
                            </td>
                            <td>
                              <code className="mono">{i.id}</code>
                              {i.tags.length > 0 && (
                                <div className="catalogo-tags">
                                  {i.tags.map((t) => (
                                    <span key={t} className="tag">
                                      #{t}
                                    </span>
                                  ))}
                                </div>
                              )}
                            </td>
                            <td className="legenda mono">{i.caminho}</td>
                            <td>
                              <button
                                type="button"
                                className="botao catalogo-botao-compacto"
                                aria-expanded={expandida}
                                aria-label={`${expandida ? "Ocultar" : "Ver"} campos de ${i.nome}`}
                                onClick={() => setAberto(expandida ? null : i.caminho)}
                              >
                                {expandida ? "Ocultar" : `Ver (${i.campos.length})`}
                              </button>
                            </td>
                          </tr>
                          {expandida && (
                            <tr className="catalogo-linha-detalhe">
                              <td colSpan={4}>
                                <div className="catalogo-detalhe-caixa">
                                  {i.campos.length === 0 ? (
                                    <p className="legenda">
                                      Nenhum campo adicional na nota.
                                    </p>
                                  ) : (
                                    <dl className="catalogo-detalhe-grade">
                                      {i.campos.map((c) => (
                                        <div key={c.nome} className="catalogo-detalhe-item">
                                          <dt className="rotulo mono">{c.nome}</dt>
                                          <dd className={c.oculto ? "aviso" : "mono"}>
                                            {formatarCampoInstancia(c)}
                                          </dd>
                                        </div>
                                      ))}
                                    </dl>
                                  )}
                                </div>
                              </td>
                            </tr>
                          )}
                        </Fragment>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            </div>
          )}

          {tipo === "tools" && total > 0 && (
            <div className="env-tabela-cartao">
              <div className="tabela-rolagem">
                <table className="tabela tabela-quebra catalogo-tabela env-tabela-unificada catalogo-tabela-tools">
                  <caption className="so-leitor">Ferramentas de API</caption>
                  <thead>
                    <tr>
                      <th scope="col">Ferramenta</th>
                      <th scope="col">Categoria</th>
                      <th scope="col">Efeito</th>
                      <th scope="col">Parâmetros</th>
                      <th scope="col">Ações</th>
                    </tr>
                  </thead>
                  <tbody>
                    {toolsPaginadas.itens.map((t) => {
                      const obrigatorios = t.obrigatorios ?? [];
                      const expandida = aberto === t.id;
                      return (
                        <Fragment key={t.id}>
                          <tr className={expandida ? "catalogo-linha-aberta" : undefined}>
                            <td>
                              <code className="mono env-nome-segredo">{t.id}</code>
                              <div className="legenda">{t.titulo}</div>
                              {t.metodo && t.path && (
                                <div className="catalogo-endpoint-linha">
                                  <span className={classeMetodoHttp(t.metodo)}>{t.metodo.toUpperCase()}</span>
                                  <code className="legenda mono">{t.path}</code>
                                </div>
                              )}
                            </td>
                            <td>
                              <div>{t.categoria}</div>
                              {t.service_tag && <span className="tag">#{t.service_tag}</span>}
                            </td>
                            <td>
                              <span
                                className={
                                  t.grava ? "env-pill env-pill-aviso" : "env-pill env-pill-info"
                                }
                              >
                                {t.grava ? "Gravação" : "Leitura"}
                              </span>
                            </td>
                            <td className="legenda">
                              {t.parametros.length > 0
                                ? t.parametros
                                    .map((p) => (obrigatorios.includes(p) ? `${p}*` : p))
                                    .join(", ")
                                : "—"}
                            </td>
                            <td>
                              <div className="linha-botoes">
                                <button
                                  type="button"
                                  className="botao catalogo-botao-compacto"
                                  aria-expanded={expandida}
                                  aria-label={`${expandida ? "Ocultar" : "Ver"} detalhes da ferramenta ${t.id}`}
                                  onClick={() => setAberto(expandida ? null : t.id)}
                                >
                                  {expandida ? "Ocultar" : "Detalhes"}
                                </button>
                                <button
                                  type="button"
                                  className="botao catalogo-botao-compacto"
                                  aria-label={`Copiar id da ferramenta ${t.id}`}
                                  onClick={() => void copiarTexto(t.id, t.id)}
                                >
                                  {copiadoId === t.id ? (
                                    <Check className="icone-sm" strokeWidth={1.75} aria-hidden />
                                  ) : (
                                    <Copy className="icone-sm" strokeWidth={1.75} aria-hidden />
                                  )}
                                  {copiadoId === t.id ? "Copiado" : "Copiar id"}
                                </button>
                              </div>
                            </td>
                          </tr>
                          {expandida && (
                            <tr className="catalogo-linha-detalhe">
                              <td colSpan={5}>
                                <div className="catalogo-detalhe-caixa">
                                  <p>{t.descricao || "Sem descrição."}</p>
                                  <dl className="catalogo-detalhe-grade">
                                    {t.request_id && (
                                      <div className="catalogo-detalhe-item">
                                        <dt className="rotulo">Request</dt>
                                        <dd className="mono">{t.request_id}</dd>
                                      </div>
                                    )}
                                    {t.service_tag && (
                                      <div className="catalogo-detalhe-item">
                                        <dt className="rotulo">Tag de instância</dt>
                                        <dd className="mono">
                                          #{t.service_tag}
                                          {t.service_param ? ` (parâmetro: ${t.service_param})` : ""}
                                        </dd>
                                      </div>
                                    )}
                                  </dl>
                                </div>
                              </td>
                            </tr>
                          )}
                        </Fragment>
                      );
                    })}
                  </tbody>
                </table>
              </div>

              <div className="env-tabela-rodape">
                <BarraPaginacao
                  paginacao={toolsPaginadas}
                  porPagina={porPagina}
                  aoMudarPagina={(nova) => {
                    setPagina(nova);
                    setAberto(null);
                  }}
                  aoMudarPorPagina={(novoTamanho) => {
                    setPorPagina(novoTamanho);
                    setPagina(1);
                    setAberto(null);
                  }}
                />
              </div>
            </div>
          )}

          {tipo === "requests" && total > 0 && (
            <div className="env-tabela-cartao">
              <div className="tabela-rolagem">
                <table className="tabela tabela-quebra catalogo-tabela env-tabela-unificada catalogo-tabela-requests">
                  <caption className="so-leitor">Requests HTTP</caption>
                  <thead>
                    <tr>
                      <th scope="col">Request</th>
                      <th scope="col">Método</th>
                      <th scope="col">Caminho</th>
                      <th scope="col">Categoria</th>
                      <th scope="col">Detalhes</th>
                    </tr>
                  </thead>
                  <tbody>
                    {requestsPaginadas.itens.map((r) => {
                      const vinculadas = r.tools_vinculadas ?? [];
                      const expandida = aberto === r.id;
                      return (
                        <Fragment key={r.id}>
                          <tr className={expandida ? "catalogo-linha-aberta" : undefined}>
                            <td>
                              <strong className="catalogo-request-titulo">{r.titulo || r.id}</strong>
                              {r.titulo && r.titulo !== r.id && (
                                <div className="legenda mono">{r.id}</div>
                              )}
                              {vinculadas.length > 0 && (
                                <div className="legenda">
                                  Ferramentas: <code className="mono">{vinculadas.join(", ")}</code>
                                </div>
                              )}
                            </td>
                            <td>
                              <div className="catalogo-metodo-celula">
                                <span className={classeMetodoHttp(r.metodo)}>
                                  {r.metodo.toUpperCase()}
                                </span>
                                {r.grava && (
                                  <span className="legenda">Gravação</span>
                                )}
                              </div>
                            </td>
                            <td>
                              <code className="mono">{r.path}</code>
                            </td>
                            <td>{r.categoria ?? "—"}</td>
                            <td>
                              <button
                                type="button"
                                className="botao catalogo-botao-compacto"
                                aria-expanded={expandida}
                                aria-label={`${expandida ? "Ocultar" : "Ver"} modelo da request ${r.id}`}
                                onClick={() => setAberto(expandida ? null : r.id)}
                              >
                                {expandida ? "Ocultar" : "Modelo"}
                              </button>
                            </td>
                          </tr>
                          {expandida && (
                            <tr className="catalogo-linha-detalhe">
                              <td colSpan={5}>
                                <div className="catalogo-detalhe-caixa">
                                  <pre className="bloco-args mono catalogo-modelo-request">
                                    {r.descricao || "Sem descrição."}
                                  </pre>
                                </div>
                              </td>
                            </tr>
                          )}
                        </Fragment>
                      );
                    })}
                  </tbody>
                </table>
              </div>

              <div className="env-tabela-rodape">
                <BarraPaginacao
                  paginacao={requestsPaginadas}
                  porPagina={porPagina}
                  aoMudarPagina={(nova) => {
                    setPagina(nova);
                    setAberto(null);
                  }}
                  aoMudarPorPagina={(novoTamanho) => {
                    setPorPagina(novoTamanho);
                    setPagina(1);
                    setAberto(null);
                  }}
                />
              </div>
            </div>
          )}
        </>
      )}
    </section>
  );
}
