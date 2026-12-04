import { useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  Archive,
  ChevronDown,
  ChevronRight,
  FileCode2,
  Folder,
  FolderGit2,
  FolderTree,
  GitBranch,
  GitCommitHorizontal,
  GitMerge,
  Globe,
  History,
  List,
  Lock,
  Minus,
  Plus,
  RefreshCw,
  RotateCcw,
  Search,
  SlidersHorizontal,
  Tag,
} from "lucide-react";
import {
  gitDescartar,
  gitDespreparar,
  gitLogUi,
  gitPreparar,
  type CommitHistoricoUi,
  type ItemMudancaUi,
} from "./apiGit";
import {
  definirCommitSelecionadoGit,
  definirModalAdicionarGit,
  definirSecaoGerenciarGit,
  definirSubvisaoGit,
  lerModoArvore,
  recarregarStatusGit,
  salvarModoArvore,
  selecionarArquivoGit,
  selecionarRepositorioGit,
  useEstadoGit,
  type SecaoGerenciarGit,
  type SubvisaoGit,
} from "./estadoGit";
import { Modal } from "../componentes/Modal";
import { avisar } from "../telas/comum/avisos";

const CHAVE_OPCOES_LISTA = "aie.git.historico.opcoesLista";

interface OpcoesListaHistorico {
  mostrarAutor: boolean;
  mostrarData: boolean;
  mostrarHash: boolean;
  mostrarEtiquetas: boolean;
}

function lerOpcoesLista(): OpcoesListaHistorico {
  try {
    const raw = localStorage.getItem(CHAVE_OPCOES_LISTA);
    if (raw) {
      const parsed = JSON.parse(raw) as Partial<OpcoesListaHistorico>;
      return {
        mostrarAutor: parsed.mostrarAutor ?? true,
        mostrarData: parsed.mostrarData ?? true,
        mostrarHash: parsed.mostrarHash ?? true,
        mostrarEtiquetas: parsed.mostrarEtiquetas ?? true,
      };
    }
  } catch {
    // Usa padrões.
  }
  return {
    mostrarAutor: true,
    mostrarData: true,
    mostrarHash: true,
    mostrarEtiquetas: true,
  };
}

function formatarDataCurta(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleDateString("pt-BR", { day: "2-digit", month: "2-digit", year: "2-digit" });
}

function dividirCaminho(caminho: string): { nome: string; pasta: string } {
  const idx = caminho.lastIndexOf("/");
  if (idx < 0) return { nome: caminho, pasta: "" };
  return { nome: caminho.slice(idx + 1), pasta: caminho.slice(0, idx) };
}

function classeLetra(codigo: string): string {
  if (codigo === "!") return "git-letra-estado git-letra-conflito";
  if (codigo === "M") return "git-letra-estado git-letra-M";
  if (codigo === "A" || codigo === "U") return "git-letra-estado git-letra-A";
  if (codigo === "D") return "git-letra-estado git-letra-D";
  if (codigo === "R") return "git-letra-estado git-letra-R";
  return "git-letra-estado";
}

function agruparPorPasta(itens: ItemMudancaUi[]): Array<{ pasta: string; itens: ItemMudancaUi[] }> {
  const mapa = new Map<string, ItemMudancaUi[]>();
  for (const item of itens) {
    const { pasta } = dividirCaminho(item.caminho);
    const chave = pasta || "(raiz)";
    const lista = mapa.get(chave) ?? [];
    lista.push(item);
    mapa.set(chave, lista);
  }
  return [...mapa.entries()]
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([pasta, lista]) => ({ pasta, itens: lista }));
}

const VISOES_PAINEL: Array<{ id: SubvisaoGit; rotulo: string; icone: typeof GitBranch }> = [
  { id: "controle", rotulo: "Alterações", icone: GitBranch },
  { id: "historico", rotulo: "Histórico", icone: History },
  { id: "gerenciar", rotulo: "Gerenciar", icone: FolderGit2 },
  { id: "sync", rotulo: "Sync", icone: RefreshCw },
  { id: "config", rotulo: "Config", icone: SlidersHorizontal },
];

const SECOES_GERENCIAR: Array<{ id: SecaoGerenciarGit; rotulo: string; icone: typeof GitBranch }> = [
  { id: "branches", rotulo: "Branches", icone: GitBranch },
  { id: "stashes", rotulo: "Stashes", icone: Archive },
  { id: "remotos", rotulo: "Remotos", icone: Globe },
  { id: "gitignore", rotulo: ".gitignore", icone: FileCode2 },
];

/**
 * Painel esquerdo (zona 3) do módulo Git — Redesign Areia v3:
 * - Zona 3a: seletor de repositório + botão `+`.
 * - Zona 3b: seletor de 5 visões (Alterações, Histórico, Gerenciar, Sync, Config).
 * - Zona 3c: lista contextual conforme a subvisão ativa.
 */
export function PainelEsquerdoGit() {
  const git = useEstadoGit();
  const [modoArvore, setModoArvore] = useState<boolean>(() => lerModoArvore(git.ativoId));
  const [abertos, setAbertos] = useState({ conflito: true, preparados: true, alteracoes: true });
  const [descartando, setDescartando] = useState<ItemMudancaUi | null>(null);
  const [confirmandoProtegido, setConfirmandoProtegido] = useState<string | null>(null);
  const [ocupado, setOcupado] = useState(false);

  // Estado da lista de commits quando subvisão === "historico"
  const [commits, setCommits] = useState<CommitHistoricoUi[]>([]);
  const [temMaisCommits, setTemMaisCommits] = useState(false);
  const [carregandoCommits, setCarregandoCommits] = useState(false);
  const [carregandoMaisCommits, setCarregandoMaisCommits] = useState(false);
  const [erroCommits, setErroCommits] = useState<string | null>(null);
  const [buscaCommits, setBuscaCommits] = useState("");
  const [buscaCommitsDebounced, setBuscaCommitsDebounced] = useState("");
  const [opcoesLista, setOpcoesLista] = useState<OpcoesListaHistorico>(lerOpcoesLista);
  const [mostrarMenuOpcoes, setMostrarMenuOpcoes] = useState(false);

  const repoAtivo = git.repositorios.find((r) => r.id === git.ativoId) ?? null;
  const st = git.status;
  const visaoAtiva: SubvisaoGit = git.subvisao === "diff" ? "controle" : git.subvisao;

  const gruposPreparados = useMemo(() => agruparPorPasta(st?.preparados ?? []), [st?.preparados]);
  const gruposAlteracoes = useMemo(() => agruparPorPasta(st?.alteracoes ?? []), [st?.alteracoes]);

  // Debounce da busca no histórico
  useEffect(() => {
    const id = window.setTimeout(() => setBuscaCommitsDebounced(buscaCommits.trim()), 250);
    return () => window.clearTimeout(id);
  }, [buscaCommits]);

  // Carga do histórico de commits quando na visão Histórico
  useEffect(() => {
    if (git.subvisao !== "historico" || !repoAtivo) {
      return;
    }
    let cancelado = false;
    setCarregandoCommits(true);
    setErroCommits(null);
    void gitLogUi(repoAtivo.id, {
      skip: 0,
      limite: 20,
      busca: buscaCommitsDebounced || undefined,
    })
      .then((pag) => {
        if (cancelado) return;
        setCommits(pag.commits);
        setTemMaisCommits(pag.tem_mais);
        const alvo = git.commitDestacado
          ? pag.commits.find((c) => c.hash.startsWith(git.commitDestacado!)) ?? pag.commits[0] ?? null
          : pag.commits[0] ?? null;
        definirCommitSelecionadoGit(alvo);
      })
      .catch((e) => {
        if (!cancelado) {
          setErroCommits(typeof e === "string" ? e : "Não foi possível carregar o histórico de commits.");
        }
      })
      .finally(() => {
        if (!cancelado) setCarregandoCommits(false);
      });
    return () => {
      cancelado = true;
    };
  }, [git.subvisao, repoAtivo?.id, buscaCommitsDebounced, git.commitDestacado, git.versaoHistorico]);

  function alternarModoArvore(valor: boolean) {
    setModoArvore(valor);
    salvarModoArvore(git.ativoId, valor);
  }

  function atualizarOpcaoLista(chave: keyof OpcoesListaHistorico) {
    setOpcoesLista((atual) => {
      const novo = { ...atual, [chave]: !atual[chave] };
      try {
        localStorage.setItem(CHAVE_OPCOES_LISTA, JSON.stringify(novo));
      } catch {
        // Ignora falha de localStorage.
      }
      return novo;
    });
  }

  async function carregarMaisCommits() {
    if (!repoAtivo) return;
    setCarregandoMaisCommits(true);
    try {
      const pag = await gitLogUi(repoAtivo.id, {
        skip: commits.length,
        limite: 20,
        busca: buscaCommitsDebounced || undefined,
      });
      setCommits((atuais) => [...atuais, ...pag.commits]);
      setTemMaisCommits(pag.tem_mais);
    } catch (e) {
      avisar(typeof e === "string" ? e : "Não foi possível carregar mais commits.", { tipo: "erro" });
    } finally {
      setCarregandoMaisCommits(false);
    }
  }

  async function preparar(caminhos: string[], todos: boolean, incluirProtegidos = false) {
    if (!git.ativoId) return;
    setOcupado(true);
    try {
      const res = await gitPreparar(git.ativoId, caminhos, todos, incluirProtegidos);
      if (res.protegidos_ignorados.length > 0) {
        avisar(
          `${res.protegidos_ignorados.length} arquivo(s) de credencial ficaram fora do Preparar tudo: ${res.protegidos_ignorados.join(", ")}`,
          { tipo: "aviso", duracaoMs: 6000 },
        );
      }
      await recarregarStatusGit(git.ativoId);
    } catch (e) {
      avisar(typeof e === "string" ? e : "Falha ao preparar arquivo.", { tipo: "erro" });
    } finally {
      setOcupado(false);
    }
  }

  async function despreparar(caminhos: string[], todos: boolean) {
    if (!git.ativoId) return;
    setOcupado(true);
    try {
      await gitDespreparar(git.ativoId, caminhos, todos);
      await recarregarStatusGit(git.ativoId);
    } catch (e) {
      avisar(typeof e === "string" ? e : "Falha ao despreparar arquivo.", { tipo: "erro" });
    } finally {
      setOcupado(false);
    }
  }

  async function confirmarDescarte() {
    if (!git.ativoId || !descartando) return;
    setOcupado(true);
    try {
      await gitDescartar(git.ativoId, [descartando.caminho]);
      avisar(`Alterações descartadas em ${descartando.caminho}.`, { tipo: "info" });
      setDescartando(null);
      await recarregarStatusGit(git.ativoId);
    } catch (e) {
      avisar(typeof e === "string" ? e : "Falha ao descartar alterações.", { tipo: "erro" });
    } finally {
      setOcupado(false);
    }
  }

  function renderLinha(item: ItemMudancaUi, staged: boolean, conflito: boolean) {
    const { nome, pasta } = dividirCaminho(item.caminho);
    const selecionada =
      git.arquivoSelecionado?.caminho === item.caminho &&
      git.arquivoSelecionado?.staged === staged;
    return (
      <div
        key={`${staged ? "s" : "u"}-${item.caminho}`}
        className={`git-linha-arquivo${selecionada ? " git-linha-arquivo-ativa" : ""}`}
        onClick={() => selecionarArquivoGit({ caminho: item.caminho, staged })}
        title={
          item.protegido
            ? `${item.caminho} — Arquivo de credencial (fora do Preparar tudo)`
            : item.caminho
        }
      >
        <span className={classeLetra(item.codigo)}>{item.codigo}</span>
        {item.protegido && (
          <Lock
            size={12}
            strokeWidth={1.75}
            className="git-cadeado"
            aria-label="Arquivo de credencial protegido"
          />
        )}
        <span className="git-linha-nome">
          {nome}
          {!modoArvore && pasta && <span className="git-linha-pasta">{pasta}</span>}
        </span>
        <span className="git-acoes-hover" onClick={(e) => e.stopPropagation()}>
          {staged ? (
            <button
              type="button"
              className="git-btn-icone"
              title="Despreparar (unstage)"
              disabled={ocupado}
              onClick={() => void despreparar([item.caminho], false)}
            >
              <Minus size={13} strokeWidth={1.75} aria-hidden />
            </button>
          ) : (
            <>
              {!conflito && (
                <button
                  type="button"
                  className="git-btn-icone"
                  title="Descartar alterações (irreversível)"
                  disabled={ocupado}
                  onClick={() => setDescartando(item)}
                >
                  <RotateCcw size={13} strokeWidth={1.75} aria-hidden />
                </button>
              )}
              <button
                type="button"
                className="git-btn-icone"
                title={item.protegido ? "Preparar credencial (pede confirmação)" : "Preparar (stage)"}
                disabled={ocupado}
                onClick={() => {
                  if (item.protegido) {
                    setConfirmandoProtegido(item.caminho);
                  } else {
                    void preparar([item.caminho], false, false);
                  }
                }}
              >
                <Plus size={13} strokeWidth={1.75} aria-hidden />
              </button>
            </>
          )}
        </span>
      </div>
    );
  }

  return (
    <div className="git-painel-esq">
      {/* Zona 3a: Seletor de repositório + botão + */}
      <div className="git-painel-3a">
        <select
          className="git-seletor-repo"
          aria-label="Repositório ativo"
          value={git.ativoId ?? ""}
          onChange={(e) => {
            const id = e.target.value || null;
            void selecionarRepositorioGit(id);
            setModoArvore(lerModoArvore(id));
          }}
        >
          {git.repositorios.length === 0 ? (
            <option value="">Sem repositório</option>
          ) : (
            git.repositorios.map((r) => (
              <option key={r.id} value={r.id}>
                {r.nome}
              </option>
            ))
          )}
        </select>
        <button
          type="button"
          className="git-btn-icone"
          title="Adicionar repositório"
          aria-label="Adicionar repositório"
          onClick={() => definirModalAdicionarGit(true)}
        >
          <Plus size={14} strokeWidth={1.75} aria-hidden />
        </button>
      </div>

      {/* Zona 3b: Navegação entre as 5 visões do módulo Git */}
      <nav className="git-painel-3b" aria-label="Visões do módulo Git">
        {VISOES_PAINEL.map((visao) => {
          const Icone = visao.icone;
          const ativa = visaoAtiva === visao.id;
          return (
            <button
              key={visao.id}
              type="button"
              className={`git-visao-btn${ativa ? " git-visao-btn-ativa" : ""}`}
              title={visao.rotulo}
              aria-label={visao.rotulo}
              aria-current={ativa ? "page" : undefined}
              onClick={() => definirSubvisaoGit(visao.id)}
            >
              <Icone size={14} strokeWidth={1.75} aria-hidden />
              {ativa && <span>{visao.rotulo}</span>}
            </button>
          );
        })}
      </nav>

      {/* Zona 3c: Conteúdo contextual */}
      {git.subvisao === "historico" ? (
        <>
          {repoAtivo && (
            <div className="git-historico-barra">
              <div className="git-campo-busca">
                <Search size={13} strokeWidth={1.75} aria-hidden />
                <input
                  type="search"
                  placeholder="Buscar commits..."
                  value={buscaCommits}
                  onChange={(e) => setBuscaCommits(e.target.value)}
                  aria-label="Buscar commits"
                />
              </div>
              <div style={{ position: "relative" }}>
                <button
                  type="button"
                  className="git-btn-icone"
                  title="Colunas visíveis"
                  aria-label="Colunas visíveis"
                  aria-expanded={mostrarMenuOpcoes}
                  onClick={() => setMostrarMenuOpcoes((v) => !v)}
                >
                  <SlidersHorizontal size={14} strokeWidth={1.75} aria-hidden />
                </button>
                {mostrarMenuOpcoes && (
                  <div className="git-popover-menu" role="menu">
                    <div className="git-popover-titulo">Colunas visíveis</div>
                    <label className="git-popover-check">
                      <input
                        type="checkbox"
                        checked={opcoesLista.mostrarAutor}
                        onChange={() => atualizarOpcaoLista("mostrarAutor")}
                      />
                      Autor
                    </label>
                    <label className="git-popover-check">
                      <input
                        type="checkbox"
                        checked={opcoesLista.mostrarData}
                        onChange={() => atualizarOpcaoLista("mostrarData")}
                      />
                      Data
                    </label>
                    <label className="git-popover-check">
                      <input
                        type="checkbox"
                        checked={opcoesLista.mostrarHash}
                        onChange={() => atualizarOpcaoLista("mostrarHash")}
                      />
                      Código (hash)
                    </label>
                    <label className="git-popover-check">
                      <input
                        type="checkbox"
                        checked={opcoesLista.mostrarEtiquetas}
                        onChange={() => atualizarOpcaoLista("mostrarEtiquetas")}
                      />
                      Branches e tags
                    </label>
                  </div>
                )}
              </div>
            </div>
          )}

          <div className="git-lista-scroll">
            {!repoAtivo ? (
              <div className="git-vazio">
                <p>Adicione um repositório para ver o histórico.</p>
              </div>
            ) : carregandoCommits ? (
              <>
                <div className="git-esqueleto" />
                <div className="git-esqueleto" />
                <div className="git-esqueleto" />
              </>
            ) : erroCommits ? (
              <div className="git-vazio">
                <p>{erroCommits}</p>
              </div>
            ) : commits.length === 0 ? (
              <div className="git-vazio">
                <GitCommitHorizontal size={22} strokeWidth={1.75} aria-hidden />
                <p>{buscaCommitsDebounced ? "Nenhum commit encontrado." : "Nenhum commit neste repositório."}</p>
                {buscaCommitsDebounced && (
                  <button type="button" className="botao git-btn-compacto" onClick={() => setBuscaCommits("")}>
                    Limpar busca
                  </button>
                )}
              </div>
            ) : (
              <>
                {commits.map((c) => {
                  const ativo = git.commitSelecionado?.hash === c.hash;
                  return (
                    <button
                      key={c.hash}
                      type="button"
                      className={`git-commit-item${ativo ? " git-commit-item-ativo" : ""}`}
                      onClick={() => definirCommitSelecionadoGit(c)}
                    >
                      <div className="git-commit-linha-topo">
                        <span className="git-commit-assunto">{c.assunto || "(sem mensagem)"}</span>
                        {opcoesLista.mostrarHash && (
                          <span className="git-mono git-commit-hash">{c.hash_curto}</span>
                        )}
                      </div>
                      {(opcoesLista.mostrarAutor || opcoesLista.mostrarData) && (
                        <div className="git-commit-meta">
                          {opcoesLista.mostrarAutor && <span>{c.autor}</span>}
                          {opcoesLista.mostrarAutor && opcoesLista.mostrarData && <span>·</span>}
                          {opcoesLista.mostrarData && <span>{formatarDataCurta(c.data)}</span>}
                          {c.pais.length > 1 && (
                            <span className="git-selo" title="Commit de merge">
                              <GitMerge size={11} strokeWidth={1.75} aria-hidden /> merge
                            </span>
                          )}
                        </div>
                      )}
                      {opcoesLista.mostrarEtiquetas && c.refs.length > 0 && (
                        <div className="git-commit-refs">
                          {c.refs.slice(0, 3).map((r) => (
                            <span key={r} className="git-etiqueta-ref">
                              <Tag size={10} strokeWidth={1.75} aria-hidden />
                              {r}
                            </span>
                          ))}
                        </div>
                      )}
                    </button>
                  );
                })}
                <div className="git-paginacao-rodape">
                  {temMaisCommits ? (
                    <button
                      type="button"
                      className="botao git-btn-compacto"
                      disabled={carregandoMaisCommits}
                      onClick={() => void carregarMaisCommits()}
                    >
                      {carregandoMaisCommits ? "Carregando..." : "Carregar mais"}
                    </button>
                  ) : (
                    <span className="git-campo-ajuda">Fim do histórico ({commits.length} commit(s)).</span>
                  )}
                </div>
              </>
            )}
          </div>
        </>
      ) : git.subvisao === "gerenciar" ? (
        <div className="git-lista-scroll">
          <nav className="git-menu-gerenciar" aria-label="Seções de gerenciamento">
            {SECOES_GERENCIAR.map((secao) => {
              const Icone = secao.icone;
              const ativa = git.secaoGerenciar === secao.id;
              return (
                <button
                  key={secao.id}
                  type="button"
                  className={`git-menu-item${ativa ? " git-menu-item-ativo" : ""}`}
                  aria-current={ativa ? "page" : undefined}
                  onClick={() => definirSecaoGerenciarGit(secao.id)}
                >
                  <Icone size={14} strokeWidth={1.75} aria-hidden />
                  <span>{secao.rotulo}</span>
                </button>
              );
            })}
            <div className="git-menu-sep" role="separator" />
            <button
              type="button"
              className={`git-menu-item git-menu-item-perigo${
                git.secaoGerenciar === "perigo" ? " git-menu-item-ativo" : ""
              }`}
              aria-current={git.secaoGerenciar === "perigo" ? "page" : undefined}
              onClick={() => definirSecaoGerenciarGit("perigo")}
            >
              <AlertTriangle size={14} strokeWidth={1.75} aria-hidden />
              <span>Zona de perigo</span>
            </button>
          </nav>
        </div>
      ) : git.subvisao === "config" || git.subvisao === "sync" ? (
        <div className="git-lista-scroll">
          {git.repositorios.length === 0 ? (
            <div className="git-vazio">
              <p>Nenhum repositório cadastrado.</p>
              <button
                type="button"
                className="botao botao-primario"
                onClick={() => definirModalAdicionarGit(true)}
              >
                <Plus size={14} strokeWidth={1.75} aria-hidden />
                Adicionar repositório
              </button>
            </div>
          ) : (
            git.repositorios.map((repo) => {
              const ativo = repo.id === git.ativoId;
              const pausado = repo.sync.pausado_por === "conflito";
              const pontoClasse = pausado
                ? "ponto ponto-alerta"
                : repo.sync.ativo
                  ? "ponto ponto-ok"
                  : "ponto";
              const textoSelo = pausado
                ? "Pausado (conflito)"
                : repo.sync.ativo
                  ? `Sync ${repo.sync.minutos} min`
                  : "Sync desligado";
              return (
                <button
                  key={repo.id}
                  type="button"
                  className={`git-repo-item${ativo ? " git-repo-item-ativo" : ""}`}
                  onClick={() => {
                    void selecionarRepositorioGit(repo.id);
                    setModoArvore(lerModoArvore(repo.id));
                  }}
                >
                  <span className="git-repo-item-nome">{repo.nome}</span>
                  <span className="git-repo-item-meta">
                    <span className={pontoClasse} />
                    <span>{textoSelo}</span>
                    <span className="git-mono">· {repo.branch}</span>
                  </span>
                </button>
              );
            })
          )}
        </div>
      ) : (
        /* Visões Controle de versão e Diff */
        <div className="git-lista-scroll">
          {repoAtivo && (
            <div className="git-barra-mini">
              <span className="git-mono" title="Branch atual">
                {st?.branch ?? repoAtivo.branch}
              </span>
              <div className="git-grupo-botoes">
                <button
                  type="button"
                  className="git-btn-icone"
                  title="Modo lista"
                  aria-pressed={!modoArvore}
                  onClick={() => alternarModoArvore(false)}
                >
                  <List size={14} strokeWidth={1.75} aria-hidden />
                </button>
                <button
                  type="button"
                  className="git-btn-icone"
                  title="Modo árvore"
                  aria-pressed={modoArvore}
                  onClick={() => alternarModoArvore(true)}
                >
                  <FolderTree size={14} strokeWidth={1.75} aria-hidden />
                </button>
                <button
                  type="button"
                  className="git-btn-icone"
                  title="Atualizar status"
                  onClick={() => void recarregarStatusGit(git.ativoId)}
                >
                  <RefreshCw size={13} strokeWidth={1.75} aria-hidden />
                </button>
              </div>
            </div>
          )}

          {git.carregandoStatus && !st ? (
            <>
              <div className="git-esqueleto" />
              <div className="git-esqueleto" />
              <div className="git-esqueleto" />
            </>
          ) : !repoAtivo ? (
            <div className="git-vazio">
              <p>Adicione um repositório para acompanhar as alterações.</p>
            </div>
          ) : st ? (
            <>
              {/* EM CONFLITO */}
              {st.em_conflito.length > 0 && (
                <div>
                  <div className="git-secao-cab git-secao-cab-conflito">
                    <button
                      type="button"
                      className="git-secao-titulo"
                      onClick={() => setAbertos((a) => ({ ...a, conflito: !a.conflito }))}
                    >
                      {abertos.conflito ? (
                        <ChevronDown size={13} strokeWidth={1.75} aria-hidden />
                      ) : (
                        <ChevronRight size={13} strokeWidth={1.75} aria-hidden />
                      )}
                      Em conflito
                      <span className="git-contagem">{st.em_conflito.length}</span>
                    </button>
                  </div>
                  {abertos.conflito && st.em_conflito.map((i) => renderLinha(i, false, true))}
                </div>
              )}

              {/* PREPARADOS */}
              <div>
                <div className="git-secao-cab">
                  <button
                    type="button"
                    className="git-secao-titulo"
                    onClick={() => setAbertos((a) => ({ ...a, preparados: !a.preparados }))}
                  >
                    {abertos.preparados ? (
                      <ChevronDown size={13} strokeWidth={1.75} aria-hidden />
                    ) : (
                      <ChevronRight size={13} strokeWidth={1.75} aria-hidden />
                    )}
                    Preparados
                    <span className="git-contagem">{st.preparados.length}</span>
                  </button>
                  {st.preparados.length > 0 && (
                    <button
                      type="button"
                      className="git-btn-icone"
                      title="Despreparar todos (unstage all)"
                      disabled={ocupado}
                      onClick={() => void despreparar([], true)}
                    >
                      <Minus size={13} strokeWidth={1.75} aria-hidden />
                    </button>
                  )}
                </div>
                {abertos.preparados &&
                  (modoArvore
                    ? gruposPreparados.map((g) => (
                        <div key={`p-${g.pasta}`}>
                          <div className="git-pasta-arvore">
                            <Folder size={12} strokeWidth={1.75} aria-hidden />
                            <span>{g.pasta}</span>
                          </div>
                          {g.itens.map((i) => renderLinha(i, true, false))}
                        </div>
                      ))
                    : st.preparados.map((i) => renderLinha(i, true, false)))}
              </div>

              {/* ALTERAÇÕES */}
              <div>
                <div className="git-secao-cab">
                  <button
                    type="button"
                    className="git-secao-titulo"
                    onClick={() => setAbertos((a) => ({ ...a, alteracoes: !a.alteracoes }))}
                  >
                    {abertos.alteracoes ? (
                      <ChevronDown size={13} strokeWidth={1.75} aria-hidden />
                    ) : (
                      <ChevronRight size={13} strokeWidth={1.75} aria-hidden />
                    )}
                    Alterações
                    <span className="git-contagem">{st.alteracoes.length}</span>
                  </button>
                  {st.alteracoes.length > 0 && (
                    <button
                      type="button"
                      className="git-btn-icone"
                      title="Preparar todos (stage all — ignora credenciais)"
                      disabled={ocupado}
                      onClick={() => void preparar([], true, false)}
                    >
                      <Plus size={13} strokeWidth={1.75} aria-hidden />
                    </button>
                  )}
                </div>
                {abertos.alteracoes &&
                  (modoArvore
                    ? gruposAlteracoes.map((g) => (
                        <div key={`a-${g.pasta}`}>
                          <div className="git-pasta-arvore">
                            <Folder size={12} strokeWidth={1.75} aria-hidden />
                            <span>{g.pasta}</span>
                          </div>
                          {g.itens.map((i) => renderLinha(i, false, false))}
                        </div>
                      ))
                    : st.alteracoes.map((i) => renderLinha(i, false, false)))}
              </div>
            </>
          ) : null}
        </div>
      )}

      {/* Modal de confirmação de descarte (irreversível) */}
      {descartando && (
        <Modal
          rotulo="Confirmar descarte"
          papel="alertdialog"
          nivel="dialogo"
          classeModal="git-modal"
          aoFechar={() => {
            if (!ocupado) setDescartando(null);
          }}
        >
          <h3 className="git-cartao-titulo">Descartar alterações?</h3>
          <p className="git-cartao-desc">
            As alterações em <strong className="git-mono">{descartando.caminho}</strong> serão perdidas permanentemente.
            {!descartando.rastreado && " Como o arquivo ainda não foi versionado, ele será apagado do disco."}
          </p>
          <div className="git-modal-rodape">
            <button type="button" className="botao" onClick={() => setDescartando(null)} disabled={ocupado}>
              Cancelar
            </button>
            <button
              type="button"
              className="botao botao-perigo"
              onClick={() => void confirmarDescarte()}
              disabled={ocupado}
            >
              Descartar alterações
            </button>
          </div>
        </Modal>
      )}

      {/* Modal de confirmação para preparar arquivo de credencial */}
      {confirmandoProtegido && (
        <Modal
          rotulo="Arquivo de credencial"
          papel="alertdialog"
          nivel="dialogo"
          classeModal="git-modal"
          aoFechar={() => {
            if (!ocupado) setConfirmandoProtegido(null);
          }}
        >
          <h3 className="git-cartao-titulo">Preparar arquivo de credencial?</h3>
          <p className="git-cartao-desc">
            O arquivo <strong className="git-mono">{confirmandoProtegido}</strong> parece conter credenciais ou segredos e fica protegido por padrão. Tem certeza de que deseja prepará-lo para o commit?
          </p>
          <div className="git-modal-rodape">
            <button
              type="button"
              className="botao"
              onClick={() => setConfirmandoProtegido(null)}
              disabled={ocupado}
            >
              Cancelar
            </button>
            <button
              type="button"
              className="botao botao-perigo"
              disabled={ocupado}
              onClick={() => {
                const alvo = confirmandoProtegido;
                setConfirmandoProtegido(null);
                void preparar([alvo], false, true);
              }}
            >
              Preparar mesmo assim
            </button>
          </div>
        </Modal>
      )}
    </div>
  );
}
