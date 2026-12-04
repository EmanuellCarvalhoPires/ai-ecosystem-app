// Visualizador unificado do arquivo único `.graphify` (Relatório, Grafo graph.html, Wiki e Arquivos).
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import {
  AlertTriangle,
  BookOpen,
  Check,
  ChevronDown,
  ChevronUp,
  CircleDot,
  Copy,
  Ellipsis,
  ExternalLink,
  FileCode,
  FileText,
  FolderGit2,
  FolderOpen,
  Info,
  Network,
  RefreshCw,
} from "lucide-react";
import { escolherPasta, mensagemDeErro } from "../../api";
import type { PropsVisualizador } from "../../arquivos/visualizadores";
import { LogoGraphify } from "../../componentes/LogoGraphify";
import { ScreenHeader } from "../../componentes/ScreenHeader";
import { MenuContexto, type ItemMenu } from "../../casca/MenuContexto";
import { avisar } from "../comum/avisos";
import {
  contagensArtefatosGraphify,
  extrairResumoExtracaoRelatorio,
  filtrarArtefatosGraphify,
  formatarDataExecucao,
  formatarNumero,
  graphifyAbrirArtefatoSistema,
  graphifyAbrirPastaSaida,
  graphifyAtualizar,
  graphifyLer,
  graphifyLerArtefato,
  graphifyLerWikiArtigo,
  graphifyReapontar,
  aoMudarGraphify,
  lerVisaoResumida,
  prepararHtmlGrafoParaTema,
  resumirPerguntaGraphify,
  textoVisaoResumida,
  type ConteudoArtefatoGraphify,
  type EstadoGraphifyDto,
  type FiltroArtefatosGraphify,
  type SituacaoArtefato,
} from "./apiGraphify";

type SubAba = "relatorio" | "grafo" | "wiki" | "arquivos";

const LIMITE_MARKDOWN_CARD = 60_000;

function formatarBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1).replace(".", ",")} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1).replace(".", ",")} MB`;
}

function classeSituacao(s: SituacaoArtefato): string {
  if (s === "novo") return "graphify-selo graphify-selo-ok";
  if (s === "atualizado") return "graphify-selo graphify-selo-aviso";
  return "graphify-selo graphify-selo-neutro";
}

function rotuloSituacao(s: SituacaoArtefato): string {
  if (s === "novo") return "Novo";
  if (s === "atualizado") return "Atualizado";
  return "Inalterado";
}

function lerTemaEscuroDocumento(): boolean {
  return document.documentElement.getAttribute("data-theme") === "dark";
}

function lerPaletaAtivaDocumento() {
  const est = getComputedStyle(document.documentElement);
  const prop = (nome: string) => est.getPropertyValue(nome).trim() || undefined;
  return {
    bg: prop("--bg"),
    panel: prop("--sidebar"),
    border: prop("--border"),
    text: prop("--text"),
    textMuted: prop("--text-muted"),
  };
}

function TextoPergunta({ pergunta }: { pergunta: string }) {
  const partes = pergunta.split(/(`[^`]+`)/g);
  return (
    <span className="graphify-pergunta-texto">
      {partes.map((parte, idx) =>
        parte.startsWith("`") && parte.endsWith("`") && parte.length > 2 ? (
          <code key={idx}>{parte.slice(1, -1)}</code>
        ) : (
          <span key={idx}>{parte}</span>
        ),
      )}
    </span>
  );
}

export function TelaGraphify({ caminho, ativo, aoAbrirNota }: PropsVisualizador) {
  const [estado, setEstado] = useState<EstadoGraphifyDto | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const [carregando, setCarregando] = useState(true);
  const [atualizando, setAtualizando] = useState(false);
  const [subAba, setSubAba] = useState<SubAba>("relatorio");
  const [filtroArtefatos, setFiltroArtefatos] = useState<FiltroArtefatosGraphify>("todos");
  const [artefatoSelecionado, setArtefatoSelecionado] = useState<string | null>(null);
  const [previewArtefato, setPreviewArtefato] = useState<ConteudoArtefatoGraphify | null>(null);
  const [carregandoPreview, setCarregandoPreview] = useState(false);
  const [modoMdArtefato, setModoMdArtefato] = useState<"render" | "codigo">("render");
  const [modoMdWiki, setModoMdWiki] = useState<"render" | "codigo">("render");
  const [htmlGrafo, setHtmlGrafo] = useState<string | null>(null);
  const [carregandoGrafo, setCarregandoGrafo] = useState(false);
  const [wikiSelecionado, setWikiSelecionado] = useState<string | null>(null);
  const [wikiConteudo, setWikiConteudo] = useState<string>("");
  const [wikiFiltro, setWikiFiltro] = useState("");
  const [perguntaCopiada, setPerguntaCopiada] = useState<number | null>(null);
  const [perguntasExpandidas, setPerguntasExpandidas] = useState<Record<number, boolean>>({});
  const [relatorioBrutoAberto, setRelatorioBrutoAberto] = useState(false);
  const [temaEscuro, setTemaEscuro] = useState<boolean>(lerTemaEscuroDocumento);
  const [menuMais, setMenuMais] = useState<{ x: number; y: number } | null>(null);
  const botaoMaisRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    setTemaEscuro(lerTemaEscuroDocumento());
    const obs = new MutationObserver(() => {
      setTemaEscuro(lerTemaEscuroDocumento());
    });
    obs.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ["data-theme"],
    });
    return () => obs.disconnect();
  }, []);

  const carregar = useCallback(async () => {
    setCarregando(true);
    setErro(null);
    try {
      const dados = await graphifyLer(caminho);
      setEstado(dados);
      setArtefatoSelecionado((atual) => {
        if (atual && dados.arquivos.some((a) => a.caminho_relativo === atual)) return atual;
        return dados.arquivos.find((a) => !a.eh_pasta)?.caminho_relativo ?? null;
      });
      setWikiSelecionado((atual) => {
        if (atual && dados.wiki_artigos.some((w) => w.caminho_relativo === atual)) return atual;
        return dados.wiki_artigos[0]?.caminho_relativo ?? null;
      });
    } catch (e) {
      setErro(mensagemDeErro(e));
    } finally {
      setCarregando(false);
    }
  }, [caminho]);

  useEffect(() => {
    setHtmlGrafo(null);
    void carregar();
  }, [carregar]);

  useEffect(() => {
    let ativoOuvinte = true;
    let parar: (() => void) | null = null;
    void aoMudarGraphify((caminhos) => {
      if (!ativoOuvinte) return;
      const normalizado = caminho.replace(/\\/g, "/");
      if (caminhos.some((c) => c.replace(/\\/g, "/") === normalizado)) {
        setHtmlGrafo(null);
        void carregar();
      }
    })
      .then((fn) => {
        parar = fn;
      })
      .catch(() => undefined);
    return () => {
      ativoOuvinte = false;
      parar?.();
    };
  }, [caminho, carregar]);

  const carregarHtmlGrafo = useCallback(async () => {
    if (!estado?.tem_graph_html) return;
    setCarregandoGrafo(true);
    try {
      const res = await graphifyLerArtefato(caminho, "graph.html");
      setHtmlGrafo(res.conteudo);
    } catch (e) {
      avisar(mensagemDeErro(e), { tipo: "erro" });
    } finally {
      setCarregandoGrafo(false);
    }
  }, [caminho, estado?.tem_graph_html]);

  useEffect(() => {
    if (ativo && subAba === "grafo" && estado?.tem_graph_html && htmlGrafo === null) {
      void carregarHtmlGrafo();
    }
  }, [ativo, subAba, estado?.tem_graph_html, htmlGrafo, carregarHtmlGrafo]);

  useEffect(() => {
    if (subAba !== "arquivos" || !artefatoSelecionado) return;
    const item = estado?.arquivos.find((a) => a.caminho_relativo === artefatoSelecionado);
    if (!item || item.eh_pasta) {
      setPreviewArtefato(null);
      return;
    }
    let ativoPreview = true;
    setCarregandoPreview(true);
    graphifyLerArtefato(caminho, artefatoSelecionado)
      .then((res) => {
        if (ativoPreview) setPreviewArtefato(res);
      })
      .catch(() => {
        if (ativoPreview) setPreviewArtefato(null);
      })
      .finally(() => {
        if (ativoPreview) setCarregandoPreview(false);
      });
    return () => {
      ativoPreview = false;
    };
  }, [caminho, subAba, artefatoSelecionado, estado?.arquivos]);

  useEffect(() => {
    if (subAba !== "wiki" || !wikiSelecionado) return;
    let ativoWiki = true;
    graphifyLerWikiArtigo(caminho, wikiSelecionado)
      .then((texto) => {
        if (ativoWiki) setWikiConteudo(texto);
      })
      .catch((e) => {
        if (ativoWiki) setWikiConteudo(mensagemDeErro(e));
      });
    return () => {
      ativoWiki = false;
    };
  }, [caminho, subAba, wikiSelecionado]);

  async function executarAtualizacao(comWiki = false) {
    setAtualizando(true);
    try {
      const novo = await graphifyAtualizar(caminho, comWiki);
      setEstado(novo);
      setHtmlGrafo(null);
      avisar("Grafo atualizado com sucesso.", { tipo: "sucesso" });
    } catch (e) {
      avisar(mensagemDeErro(e), { tipo: "erro" });
    } finally {
      setAtualizando(false);
    }
  }

  const reapontarRepositorio = useCallback(async () => {
    try {
      const pasta = await escolherPasta();
      if (!pasta) return;
      const novo = await graphifyReapontar(caminho, pasta);
      setEstado(novo);
      setHtmlGrafo(null);
      avisar("Repositório vinculado atualizado.", { tipo: "sucesso" });
    } catch (e) {
      avisar(mensagemDeErro(e), { tipo: "erro" });
    }
  }, [caminho]);

  function copiarPergunta(indice: number, pergunta: string) {
    navigator.clipboard
      .writeText(pergunta)
      .then(() => {
        setPerguntaCopiada(indice);
        window.setTimeout(() => {
          setPerguntaCopiada((atual) => (atual === indice ? null : atual));
        }, 1600);
      })
      .catch((e) => avisar(mensagemDeErro(e), { tipo: "erro" }));
  }

  const infoRelatorio = useMemo(
    () => extrairResumoExtracaoRelatorio(estado?.relatorio_markdown ?? ""),
    [estado?.relatorio_markdown],
  );

  const htmlGrafoTema = useMemo(() => {
    if (htmlGrafo === null) return null;
    return prepararHtmlGrafoParaTema(htmlGrafo, temaEscuro, lerPaletaAtivaDocumento());
  }, [htmlGrafo, temaEscuro]);

  const visaoResumida = useMemo(
    () => (htmlGrafo === null ? null : lerVisaoResumida(htmlGrafo)),
    [htmlGrafo],
  );

  const contagens = useMemo(
    () => contagensArtefatosGraphify(estado?.arquivos ?? []),
    [estado?.arquivos],
  );

  const artefatosFiltrados = useMemo(
    () => filtrarArtefatosGraphify(estado?.arquivos ?? [], filtroArtefatos),
    [estado?.arquivos, filtroArtefatos],
  );

  const artigosWikiFiltrados = useMemo(() => {
    const lista = estado?.wiki_artigos ?? [];
    const termo = wikiFiltro.trim().toLowerCase();
    if (!termo) return lista;
    return lista.filter(
      (a) =>
        a.titulo.toLowerCase().includes(termo) ||
        a.caminho_relativo.toLowerCase().includes(termo),
    );
  }, [estado?.wiki_artigos, wikiFiltro]);

  const itensMenuMais: ItemMenu[] = useMemo(() => {
    const lista: ItemMenu[] = [];
    if (estado?.tem_graph_html) {
      lista.push({
        id: "abrir-navegador",
        rotulo: "Abrir graph.html no navegador",
        icone: ExternalLink,
        acao: () => void graphifyAbrirArtefatoSistema(caminho, "graph.html"),
      });
    }
    lista.push(
      {
        id: "abrir-explorer",
        rotulo: "Abrir graphify-out no Explorer",
        icone: FolderOpen,
        acao: () => void graphifyAbrirPastaSaida(caminho),
      },
      {
        id: "reapontar",
        rotulo: "Reapontar repositório…",
        icone: FolderGit2,
        acao: () => void reapontarRepositorio(),
      },
    );
    if (estado?.nota_projeto) {
      const nota = estado.nota_projeto;
      lista.push({
        id: "abrir-nota",
        rotulo: "Abrir nota do projeto",
        icone: FileText,
        acao: () => aoAbrirNota(nota),
      });
    }
    return lista;
  }, [estado?.tem_graph_html, estado?.nota_projeto, caminho, aoAbrirNota, reapontarRepositorio]);

  if (carregando && estado === null) {
    return (
      <div className="graphify-tela">
        <div className="graphify-estado-centro">
          <RefreshCw strokeWidth={1.75} aria-hidden />
          <p>Carregando informações do Graphify…</p>
        </div>
      </div>
    );
  }

  if (erro !== null && estado === null) {
    return (
      <div className="graphify-tela">
        <div className="graphify-estado-centro">
          <AlertTriangle strokeWidth={1.75} aria-hidden />
          <h2>Não foi possível abrir o grafo</h2>
          <p className="legenda">{erro}</p>
          <button
            type="button"
            className="botao botao-primario"
            onClick={() => void carregar()}
          >
            Tentar de novo
          </button>
        </div>
      </div>
    );
  }

  const dados = estado!;
  const seloHeader = dados.desconectado ? (
    <span className="graphify-selo graphify-selo-erro">
      <span className="graphify-selo-ponto" aria-hidden />
      Desconectado
    </span>
  ) : dados.desatualizado ? (
    <span className="graphify-selo graphify-selo-aviso">
      <span className="graphify-selo-ponto" aria-hidden />
      Desatualizado
    </span>
  ) : (
    <span className="graphify-selo graphify-selo-ok">
      <span className="graphify-selo-ponto" aria-hidden />
      Atualizado
    </span>
  );

  const metaHeader = [
    dados.projeto_caminho,
    formatarDataExecucao(dados.ultima_execucao),
    dados.graphify_versao ? `graphify ${dados.graphify_versao}` : null,
  ]
    .filter(Boolean)
    .join(" · ");

  const totalTokens = dados.tokens_entrada + dados.tokens_saida;
  const relatorioMarkdownLimitado =
    dados.relatorio_markdown.length > LIMITE_MARKDOWN_CARD
      ? `${dados.relatorio_markdown.slice(0, LIMITE_MARKDOWN_CARD)}\n\n…`
      : dados.relatorio_markdown;

  return (
    <div className="graphify-tela">
      <ScreenHeader
        titulo={dados.nome_arquivo}
        icone={<LogoGraphify tamanho={20} />}
        selo={seloHeader}
        meta={metaHeader}
        acoes={
          <>
            <button
              type="button"
              className="botao botao-primario"
              disabled={atualizando || dados.desconectado}
              onClick={() => void executarAtualizacao(false)}
            >
              <RefreshCw strokeWidth={1.75} aria-hidden className="icone-sm" />
              {atualizando ? "Atualizando…" : "Atualizar grafo"}
            </button>
            <button
              ref={botaoMaisRef}
              type="button"
              className="botao"
              aria-label="Mais ações do grafo"
              title="Mais ações"
              onClick={() => {
                const rect = botaoMaisRef.current?.getBoundingClientRect();
                setMenuMais(rect ? { x: rect.right - 210, y: rect.bottom + 6 } : { x: 400, y: 120 });
              }}
            >
              <Ellipsis strokeWidth={1.75} aria-hidden className="icone-sm" />
            </button>
          </>
        }
      />

      {atualizando && (
        <div className="graphify-faixa-progresso" role="status">
          <span>Atualizando grafo no repositório… (AST → Comunidades → Relatório → HTML)</span>
        </div>
      )}

      {!atualizando && dados.desatualizado && !dados.desconectado && (
        <div className="graphify-faixa-aviso">
          <span className="graphify-faixa-aviso-texto">
            <AlertTriangle strokeWidth={1.75} aria-hidden className="icone-sm" />
            Arquivos do repositório mudaram após a última geração (.needs_update).
          </span>
          <button
            type="button"
            className="botao graphify-botao-compacto"
            onClick={() => void executarAtualizacao(false)}
          >
            Atualizar grafo agora
          </button>
        </div>
      )}

      <div className="graphify-barra-subabas">
        <div className="graphify-segmentado" role="tablist" aria-label="Visões do Graphify">
          <button
            type="button"
            role="tab"
            className="graphify-subaba"
            aria-selected={subAba === "relatorio"}
            onClick={() => setSubAba("relatorio")}
          >
            <FileText strokeWidth={1.75} aria-hidden className="icone-sm" />
            Relatório
          </button>
          <button
            type="button"
            role="tab"
            className="graphify-subaba"
            aria-selected={subAba === "grafo"}
            disabled={!dados.tem_graph_html}
            onClick={() => setSubAba("grafo")}
          >
            <Network strokeWidth={1.75} aria-hidden className="icone-sm" />
            Grafo
          </button>
          <button
            type="button"
            role="tab"
            className="graphify-subaba"
            aria-selected={subAba === "wiki"}
            onClick={() => setSubAba("wiki")}
          >
            <BookOpen strokeWidth={1.75} aria-hidden className="icone-sm" />
            Wiki
          </button>
          <button
            type="button"
            role="tab"
            className="graphify-subaba"
            aria-selected={subAba === "arquivos"}
            onClick={() => setSubAba("arquivos")}
          >
            <FolderGit2 strokeWidth={1.75} aria-hidden className="icone-sm" />
            {`Arquivos (${contagens.todos})`}
          </button>
        </div>

        <span className="graphify-meta-direita">
          {`${formatarNumero(dados.nos)} nós · ${formatarNumero(dados.arestas)} arestas · ${formatarNumero(dados.comunidades)} comunidades`}
        </span>
      </div>

      <div className="graphify-corpo">
        {dados.desconectado ? (
          <div className="graphify-estado-centro">
            <AlertTriangle strokeWidth={1.75} aria-hidden />
            <h2>Repositório não encontrado</h2>
            <p className="legenda">{dados.erro_mensagem}</p>
            <button
              type="button"
              className="botao botao-primario"
              onClick={() => void reapontarRepositorio()}
            >
              Reapontar repositório…
            </button>
          </div>
        ) : dados.vazio ? (
          <div className="graphify-estado-centro">
            <Network strokeWidth={1.75} aria-hidden />
            <h2>Nenhum grafo gerado ainda</h2>
            <p className="legenda">
              Execute a extração inicial para gerar graph.json, GRAPH_REPORT.md e graph.html em{" "}
              <code>{dados.projeto_caminho}</code>.
            </p>
            <button
              type="button"
              className="botao botao-primario"
              disabled={atualizando}
              onClick={() => void executarAtualizacao(false)}
            >
              Gerar grafo inicial
            </button>
          </div>
        ) : subAba === "relatorio" ? (
          <div className="graphify-leitura">
            <div className="graphify-grade-metricas">
              <div className="graphify-card-metrica">
                <span className="graphify-card-metrica-rotulo">Nós</span>
                <strong className="graphify-card-metrica-valor">{formatarNumero(dados.nos)}</strong>
                <span className="graphify-card-metrica-detalhe">Conceitos e símbolos</span>
              </div>
              <div className="graphify-card-metrica">
                <span className="graphify-card-metrica-rotulo">Arestas</span>
                <strong className="graphify-card-metrica-valor">
                  {formatarNumero(dados.arestas)}
                </strong>
                <span className="graphify-card-metrica-detalhe">Relações mapeadas</span>
              </div>
              <div className="graphify-card-metrica">
                <span className="graphify-card-metrica-rotulo">Comunidades</span>
                <strong className="graphify-card-metrica-valor">
                  {formatarNumero(dados.comunidades)}
                </strong>
                <span className="graphify-card-metrica-detalhe">Subsistemas Leiden</span>
              </div>
              <div className="graphify-card-metrica">
                <span className="graphify-card-metrica-rotulo">
                  {totalTokens > 0 ? "Tokens (cost.json)" : "Cobertura"}
                </span>
                <strong className="graphify-card-metrica-valor">
                  {totalTokens > 0
                    ? formatarNumero(totalTokens)
                    : infoRelatorio.extraidoPct?.replace(" EXTRACTED", "") ?? "AST"}
                </strong>
                <span className="graphify-card-metrica-detalhe">
                  {totalTokens > 0
                    ? `${formatarNumero(dados.tokens_entrada)} in / ${formatarNumero(dados.tokens_saida)} out`
                    : infoRelatorio.arquivos !== null
                      ? `${formatarNumero(infoRelatorio.arquivos)} arquivos · AST local`
                      : "0 tokens (AST local)"}
                </span>
              </div>
            </div>

            {dados.god_nodes.length > 0 && (
              <section className="graphify-card">
                <div className="graphify-card-cabecalho">
                  <h2 className="graphify-card-titulo">God Nodes</h2>
                  <span className="graphify-card-subtitulo">Conceitos mais conectados</span>
                </div>
                <div className="graphify-lista-unida">
                  {dados.god_nodes.map((node, idx) => (
                    <div key={`${node.nome}-${idx}`} className="graphify-linha-compacta">
                      <span className="graphify-linha-god-esq">
                        <span className="graphify-linha-god-idx">{idx + 1}.</span>
                        <CircleDot strokeWidth={1.75} aria-hidden className="icone-sm" />
                        <span className="graphify-item-nome">{node.nome}</span>
                      </span>
                      {node.detalhe && (
                        <span className="graphify-linha-god-dir">{node.detalhe}</span>
                      )}
                    </div>
                  ))}
                </div>
              </section>
            )}

            {dados.conexoes_surpreendentes.length > 0 && (
              <section className="graphify-card">
                <div className="graphify-card-cabecalho">
                  <h2 className="graphify-card-titulo">Conexões Surpreendentes</h2>
                  <span className="graphify-card-subtitulo">
                    Pontes entre comunidades distintas
                  </span>
                </div>
                <div className="graphify-lista-unida">
                  {dados.conexoes_surpreendentes.map((con, idx) => (
                    <div key={`${con.titulo}-${idx}`} className="graphify-linha-bloco">
                      <div className="graphify-item-principal">
                        <span className="graphify-conexao-titulo">{con.titulo}</span>
                        {con.detalhe && <span className="graphify-item-detalhe">{con.detalhe}</span>}
                      </div>
                      <span
                        className={
                          con.confianca === "EXTRACTED"
                            ? "graphify-selo graphify-selo-ok"
                            : "graphify-selo graphify-selo-aviso"
                        }
                      >
                        {con.confianca}
                      </span>
                    </div>
                  ))}
                </div>
              </section>
            )}

            {dados.perguntas_sugeridas.length > 0 && (
              <section className="graphify-card">
                <div className="graphify-card-cabecalho">
                  <h2 className="graphify-card-titulo">Perguntas Sugeridas</h2>
                  <span className="graphify-card-subtitulo">
                    Prontas para usar com um agente e MCP graphify
                  </span>
                </div>
                <div className="graphify-lista-unida">
                  {dados.perguntas_sugeridas.map((pergunta, idx) => {
                    const expandida = Boolean(perguntasExpandidas[idx]);
                    const { resumo, expandivel } = resumirPerguntaGraphify(pergunta);
                    return (
                      <div key={idx} className="graphify-linha-bloco">
                        <div className="graphify-item-principal">
                          <TextoPergunta pergunta={expandida ? pergunta : resumo} />
                          {expandivel && (
                            <button
                              type="button"
                              className="graphify-botao-texto"
                              onClick={() =>
                                setPerguntasExpandidas((atual) => ({
                                  ...atual,
                                  [idx]: !atual[idx],
                                }))
                              }
                            >
                              {expandida ? "Recolher lista" : "Ver lista completa"}
                            </button>
                          )}
                        </div>
                        <button
                          type="button"
                          className="botao graphify-botao-compacto"
                          onClick={() => copiarPergunta(idx, pergunta)}
                        >
                          {perguntaCopiada === idx ? (
                            <Check strokeWidth={1.75} aria-hidden className="icone-sm" />
                          ) : (
                            <Copy strokeWidth={1.75} aria-hidden className="icone-sm" />
                          )}
                          {perguntaCopiada === idx ? "Copiada" : "Copiar"}
                        </button>
                      </div>
                    );
                  })}
                </div>
              </section>
            )}

            {dados.relatorio_markdown && (
              <section className="graphify-card">
                <div className="graphify-card-cabecalho">
                  <div>
                    <h2 className="graphify-card-titulo">Relatório completo (GRAPH_REPORT.md)</h2>
                    <span className="graphify-card-subtitulo">
                      {`${formatarNumero(infoRelatorio.ciclos)} ciclos · ${formatarNumero(infoRelatorio.hiperarestas)} hiperarestas · ${formatarBytes(dados.relatorio_markdown.length)}`}
                    </span>
                  </div>
                  <div className="graphify-grafo-barra-acoes">
                    <button
                      type="button"
                      className="botao graphify-botao-compacto"
                      onClick={() => setRelatorioBrutoAberto((v) => !v)}
                    >
                      {relatorioBrutoAberto ? (
                        <ChevronUp strokeWidth={1.75} aria-hidden className="icone-sm" />
                      ) : (
                        <ChevronDown strokeWidth={1.75} aria-hidden className="icone-sm" />
                      )}
                      {relatorioBrutoAberto ? "Ocultar" : "Ler completo"}
                    </button>
                    <button
                      type="button"
                      className="botao graphify-botao-compacto"
                      onClick={() => {
                        setArtefatoSelecionado("GRAPH_REPORT.md");
                        setSubAba("arquivos");
                      }}
                    >
                      Ver nos arquivos
                    </button>
                  </div>
                </div>
                {relatorioBrutoAberto && (
                  <div className="graphify-markdown">
                    <ReactMarkdown remarkPlugins={[remarkGfm]}>
                      {relatorioMarkdownLimitado}
                    </ReactMarkdown>
                  </div>
                )}
              </section>
            )}
          </div>
        ) : subAba === "grafo" ? (
          <div className="graphify-grafo-area">
            <div className="graphify-grafo-barra">
              <span className="graphify-meta-direita">
                <code>graphify-out/graph.html</code>
                <span className="graphify-selo graphify-selo-ok">
                  <span className="graphify-selo-ponto" aria-hidden />
                  Ao vivo
                </span>
              </span>
              <div className="graphify-grafo-barra-acoes">
                <button
                  type="button"
                  className="botao graphify-botao-compacto"
                  disabled={carregandoGrafo}
                  onClick={() => void carregarHtmlGrafo()}
                >
                  <RefreshCw strokeWidth={1.75} aria-hidden className="icone-sm" />
                  {carregandoGrafo ? "Recarregando…" : "Recarregar"}
                </button>
                <button
                  type="button"
                  className="botao graphify-botao-compacto"
                  onClick={() => void graphifyAbrirArtefatoSistema(caminho, "graph.html")}
                >
                  <ExternalLink strokeWidth={1.75} aria-hidden className="icone-sm" />
                  Abrir no navegador
                </button>
              </div>
            </div>
            {visaoResumida !== null && (
              <div className="graphify-faixa-info" role="note">
                <Info strokeWidth={1.75} aria-hidden className="icone-sm" />
                <span>
                  <strong>Visão resumida.</strong> {textoVisaoResumida(visaoResumida, dados.nos)}
                </span>
              </div>
            )}
            {htmlGrafoTema !== null ? (
              <iframe
                className="graphify-iframe"
                title={`Grafo interativo ${dados.nome_arquivo}`}
                sandbox="allow-scripts"
                srcDoc={htmlGrafoTema}
              />
            ) : (
              <div className="graphify-estado-centro">
                <RefreshCw strokeWidth={1.75} aria-hidden />
                <p>Carregando visualização interativa do graph.html…</p>
              </div>
            )}
          </div>
        ) : subAba === "wiki" ? (
          !dados.tem_wiki ? (
            <div className="graphify-estado-centro">
              <BookOpen strokeWidth={1.75} aria-hidden />
              <h2>Wiki por comunidades ainda não gerada</h2>
              <p className="legenda">
                Execute o Graphify com a opção <code>--wiki</code> para gerar artigos navegáveis em{" "}
                <code>graphify-out/wiki/</code>.
              </p>
              <button
                type="button"
                className="botao botao-primario"
                disabled={atualizando}
                onClick={() => void executarAtualizacao(true)}
              >
                Gerar Wiki agora
              </button>
            </div>
          ) : (
            <div className="graphify-split">
              <div className="graphify-split-lista">
                <div className="graphify-filtros">
                  <input
                    type="text"
                    className="campo"
                    aria-label="Filtrar artigos da Wiki"
                    placeholder="Filtrar artigos…"
                    value={wikiFiltro}
                    onChange={(e) => setWikiFiltro(e.target.value)}
                  />
                </div>
                <div className="graphify-artefatos-scroll">
                  {artigosWikiFiltrados.map((artigo) => (
                    <button
                      key={artigo.caminho_relativo}
                      type="button"
                      className="graphify-artefato-btn"
                      aria-selected={wikiSelecionado === artigo.caminho_relativo}
                      onClick={() => setWikiSelecionado(artigo.caminho_relativo)}
                    >
                      <BookOpen strokeWidth={1.75} aria-hidden className="icone-sm" />
                      <div className="graphify-artefato-info">
                        <span className="graphify-artefato-nome">{artigo.titulo}</span>
                        <span className="graphify-artefato-tam">{artigo.caminho_relativo}</span>
                      </div>
                    </button>
                  ))}
                </div>
              </div>
              <div className="graphify-preview">
                <div className="graphify-preview-cabecalho">
                  <span className="graphify-item-nome">
                    {wikiSelecionado ? `graphify-out/wiki/${wikiSelecionado}` : "Wiki"}
                  </span>
                  {wikiSelecionado && (
                    <div className="graphify-grafo-barra-acoes">
                      <button
                        type="button"
                        className="botao graphify-botao-compacto"
                        onClick={() =>
                          setModoMdWiki((m) => (m === "render" ? "codigo" : "render"))
                        }
                      >
                        {modoMdWiki === "render" ? "Ver código" : "Visualizar"}
                      </button>
                      <button
                        type="button"
                        className="botao graphify-botao-compacto"
                        onClick={() =>
                          void graphifyAbrirArtefatoSistema(caminho, `wiki/${wikiSelecionado}`)
                        }
                      >
                        <ExternalLink strokeWidth={1.75} aria-hidden className="icone-sm" />
                        Abrir no sistema
                      </button>
                    </div>
                  )}
                </div>
                <div className="graphify-preview-corpo">
                  {modoMdWiki === "render" ? (
                    <div className="graphify-markdown">
                      <ReactMarkdown remarkPlugins={[remarkGfm]}>{wikiConteudo}</ReactMarkdown>
                    </div>
                  ) : (
                    <pre className="graphify-codigo">{wikiConteudo}</pre>
                  )}
                </div>
              </div>
            </div>
          )
        ) : (
          <div className="graphify-split">
            <div className="graphify-split-lista">
              <div className="graphify-filtros">
                <button
                  type="button"
                  className="graphify-chip"
                  aria-pressed={filtroArtefatos === "todos"}
                  onClick={() => setFiltroArtefatos("todos")}
                >
                  {`Todos (${contagens.todos})`}
                </button>
                <button
                  type="button"
                  className="graphify-chip"
                  aria-pressed={filtroArtefatos === "novo"}
                  onClick={() => setFiltroArtefatos("novo")}
                >
                  {`Novos (${contagens.novo})`}
                </button>
                <button
                  type="button"
                  className="graphify-chip"
                  aria-pressed={filtroArtefatos === "atualizado"}
                  onClick={() => setFiltroArtefatos("atualizado")}
                >
                  {`Atualizados (${contagens.atualizado})`}
                </button>
                <button
                  type="button"
                  className="graphify-chip"
                  aria-pressed={filtroArtefatos === "inalterado"}
                  onClick={() => setFiltroArtefatos("inalterado")}
                >
                  {`Inalterados (${contagens.inalterado})`}
                </button>
              </div>
              <div className="graphify-artefatos-scroll">
                {artefatosFiltrados.map((item) => (
                  <button
                    key={item.caminho_relativo}
                    type="button"
                    className="graphify-artefato-btn"
                    aria-selected={artefatoSelecionado === item.caminho_relativo}
                    onClick={() => setArtefatoSelecionado(item.caminho_relativo)}
                  >
                    <FileCode strokeWidth={1.75} aria-hidden className="icone-sm" />
                    <div className="graphify-artefato-info">
                      <span className="graphify-artefato-nome">{item.nome}</span>
                      <span className="graphify-artefato-tam">
                        {item.eh_pasta ? "Pasta" : formatarBytes(item.tamanho)}
                      </span>
                    </div>
                    <span className={classeSituacao(item.situacao)}>
                      {rotuloSituacao(item.situacao)}
                    </span>
                  </button>
                ))}
              </div>
            </div>

            <div className="graphify-preview">
              <div className="graphify-preview-cabecalho">
                <span className="graphify-item-nome">
                  {artefatoSelecionado ? `graphify-out/${artefatoSelecionado}` : "Selecione um arquivo"}
                </span>
                {artefatoSelecionado && (
                  <div className="graphify-grafo-barra-acoes">
                    {previewArtefato?.extensao === "md" && (
                      <button
                        type="button"
                        className="botao graphify-botao-compacto"
                        onClick={() =>
                          setModoMdArtefato((m) => (m === "render" ? "codigo" : "render"))
                        }
                      >
                        {modoMdArtefato === "render" ? "Ver código" : "Visualizar"}
                      </button>
                    )}
                    <button
                      type="button"
                      className="botao graphify-botao-compacto"
                      onClick={() => void graphifyAbrirPastaSaida(caminho)}
                    >
                      <FolderOpen strokeWidth={1.75} aria-hidden className="icone-sm" />
                      Abrir pasta
                    </button>
                    <button
                      type="button"
                      className="botao graphify-botao-compacto"
                      onClick={() =>
                        void graphifyAbrirArtefatoSistema(caminho, artefatoSelecionado)
                      }
                    >
                      <ExternalLink strokeWidth={1.75} aria-hidden className="icone-sm" />
                      Abrir no sistema
                    </button>
                  </div>
                )}
              </div>
              <div
                className={
                  previewArtefato &&
                  (previewArtefato.extensao === "html" || previewArtefato.extensao === "htm")
                    ? "graphify-preview-corpo graphify-preview-corpo-iframe"
                    : "graphify-preview-corpo"
                }
              >
                {carregandoPreview ? (
                  <p className="legenda">Carregando prévia…</p>
                ) : previewArtefato === null ? (
                  <div className="graphify-estado-centro">
                    <FolderGit2 strokeWidth={1.75} aria-hidden />
                    <p className="legenda">Selecione um arquivo gerado para visualizar o conteúdo.</p>
                  </div>
                ) : previewArtefato.extensao === "html" || previewArtefato.extensao === "htm" ? (
                  <iframe
                    className="graphify-iframe"
                    title={`Prévia ${previewArtefato.nome}`}
                    sandbox="allow-scripts"
                    srcDoc={prepararHtmlGrafoParaTema(
                      previewArtefato.conteudo,
                      temaEscuro,
                      lerPaletaAtivaDocumento(),
                    )}
                  />
                ) : previewArtefato.extensao === "md" && modoMdArtefato === "render" ? (
                  <div className="graphify-markdown">
                    <ReactMarkdown remarkPlugins={[remarkGfm]}>
                      {previewArtefato.conteudo.length > LIMITE_MARKDOWN_CARD
                        ? `${previewArtefato.conteudo.slice(0, LIMITE_MARKDOWN_CARD)}\n\n…`
                        : previewArtefato.conteudo}
                    </ReactMarkdown>
                  </div>
                ) : (
                  <>
                    {previewArtefato.truncado && (
                      <p className="legenda">
                        Prévia limitada aos primeiros 512 KB. Use “Abrir no sistema” para ver o arquivo completo.
                      </p>
                    )}
                    <pre className="graphify-codigo">{previewArtefato.conteudo}</pre>
                  </>
                )}
              </div>
            </div>
          </div>
        )}
      </div>

      {menuMais !== null && (
        <MenuContexto
          x={menuMais.x}
          y={menuMais.y}
          itens={itensMenuMais}
          aoFechar={() => setMenuMais(null)}
        />
      )}
    </div>
  );
}
