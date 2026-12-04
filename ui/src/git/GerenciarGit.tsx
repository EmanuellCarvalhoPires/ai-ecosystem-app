import { useCallback, useEffect, useMemo, useState } from "react";
import {
  AlertCircle,
  AlertTriangle,
  Archive,
  ArrowDown,
  ArrowRight,
  ArrowUp,
  ChevronDown,
  ChevronRight,
  ExternalLink,
  FileCode2,
  FileText,
  GitBranch,
  GitPullRequest,
  Globe,
  History,
  Lock,
  Pencil,
  Plus,
  RefreshCw,
  Save,
  Trash2,
  X,
} from "lucide-react";
import {
  gitBranchAbrirPrRemota,
  gitBranchApagarLocal,
  gitBranchCalcularPrRemota,
  gitBranchCriar,
  gitBranchesListar,
  gitBranchTrocar,
  gitGitignoreAdicionar,
  gitGitignoreLer,
  gitGitignoreSalvar,
  gitProvedorAbrirUrl,
  gitProvedorLinks,
  gitRemotoAdicionar,
  gitRemotoEditar,
  gitRemotoRemover,
  gitRemotosListar,
  gitRepositorioApagar,
  gitStashAplicar,
  gitStashDescartar,
  gitStashesListar,
  type BranchGerenciarUi,
  type DestinoGitflowPr,
  type EstadoGitignoreUi,
  type ItemStashUi,
  type LinksProvedorUi,
  type ListaBranchesUi,
  type ListaStashesUi,
  type RemotoGerenciarUi,
  type RepositorioCadastrado,
} from "./apiGit";
import {
  recarregarRepositoriosGit,
  recarregarStatusGit,
  useEstadoGit,
  type SecaoGerenciarGit,
} from "./estadoGit";
import { Modal } from "../componentes/Modal";
import { avisar } from "../telas/comum/avisos";

type FiltroBranch = "locais" | "remotas";

const TITULOS_SECAO: Record<SecaoGerenciarGit, string> = {
  branches: "Branches",
  stashes: "Stashes",
  remotos: "Remotos",
  gitignore: ".gitignore",
  perigo: "Zona de perigo",
};

function nomePastaRepo(repo: RepositorioCadastrado): string {
  const partes = repo.pasta.replace(/\\/g, "/").replace(/\/+$/, "").split("/");
  return partes[partes.length - 1] || repo.nome;
}

function formatarDataCurta(iso: string): string {
  if (!iso) return "";
  const dt = new Date(iso);
  if (Number.isNaN(dt.getTime())) return iso.slice(0, 16);
  return dt.toLocaleString("pt-BR", {
    day: "2-digit",
    month: "2-digit",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function GerenciarGit({ repo }: { repo: RepositorioCadastrado }) {
  const git = useEstadoGit();
  const aba = git.secaoGerenciar;
  const [erro, setErro] = useState<string | null>(null);

  // Branches
  const [branches, setBranches] = useState<ListaBranchesUi | null>(null);
  const [filtroBranch, setFiltroBranch] = useState<FiltroBranch>("locais");
  const [buscaBranch, setBuscaBranch] = useState("");
  const [carregandoBranches, setCarregandoBranches] = useState(false);
  const [formNovaBranchAberto, setFormNovaBranchAberto] = useState(false);
  const [novaBranchNome, setNovaBranchNome] = useState("");
  const [novaBranchBase, setNovaBranchBase] = useState("");
  const [novaBranchTrocar, setNovaBranchTrocar] = useState(true);
  const [confirmaJiraBranch, setConfirmaJiraBranch] = useState(false);
  const [criandoBranch, setCriandoBranch] = useState(false);

  // Modal trocar branch com alterações locais
  const [modalTrocaBranch, setModalTrocaBranch] = useState<BranchGerenciarUi | null>(null);
  const [trocandoBranch, setTrocandoBranch] = useState(false);

  // Modal apagar branch local
  const [modalApagarLocal, setModalApagarLocal] = useState<BranchGerenciarUi | null>(null);
  const [forcarApagarLocal, setForcarApagarLocal] = useState(false);
  const [apagandoLocal, setApagandoLocal] = useState(false);

  // Modal abrir PR para apagar remota (decisão v2)
  const [modalPrRemota, setModalPrRemota] = useState<DestinoGitflowPr | null>(null);
  const [prDestino, setPrDestino] = useState("");
  const [prTitulo, setPrTitulo] = useState("");
  const [prDescricao, setPrDescricao] = useState("");
  const [abrindoPr, setAbrindoPr] = useState(false);

  // Stashes (decisão v2)
  const [stashes, setStashes] = useState<ListaStashesUi | null>(null);
  const [carregandoStashes, setCarregandoStashes] = useState(false);
  const [stashesExpandidos, setStashesExpandidos] = useState<Record<string, boolean>>({});
  const [modalDescartarStash, setModalDescartarStash] = useState<ItemStashUi | null>(null);
  const [executandoStash, setExecutandoStash] = useState<string | null>(null);

  // Remotos
  const [remotos, setRemotos] = useState<RemotoGerenciarUi[]>([]);
  const [carregandoRemotos, setCarregandoRemotos] = useState(false);
  const [novoRemotoNome, setNovoRemotoNome] = useState("");
  const [novoRemotoUrl, setNovoRemotoUrl] = useState("");
  const [editandoRemoto, setEditandoRemoto] = useState<{ nome: string; url: string } | null>(null);
  const [modalRemoverRemoto, setModalRemoverRemoto] = useState<RemotoGerenciarUi | null>(null);

  // .gitignore
  const [gitignore, setGitignore] = useState<EstadoGitignoreUi | null>(null);
  const [gitignoreTexto, setGitignoreTexto] = useState("");
  const [gitignoreSujo, setGitignoreSujo] = useState(false);
  const [salvandoGitignore, setSalvandoGitignore] = useState(false);
  const [caminhoParaIgnorar, setCaminhoParaIgnorar] = useState("");

  // Abrir no provedor
  const [linksProvedor, setLinksProvedor] = useState<LinksProvedorUi | null>(null);
  const [menuProvedorAberto, setMenuProvedorAberto] = useState(false);

  // Apagar repositório
  const [modalApagarRepo, setModalApagarRepo] = useState(false);
  const [confirmacaoApagarRepo, setConfirmacaoApagarRepo] = useState("");
  const [apagandoRepo, setApagandoRepo] = useState(false);

  const arquivoAtualRel = git.arquivoSelecionado?.caminho ?? null;

  const carregarBranches = useCallback(async () => {
    setCarregandoBranches(true);
    try {
      const res = await gitBranchesListar(repo.id);
      setBranches(res);
    } catch (e) {
      setErro(typeof e === "string" ? e : "Falha ao listar branches.");
    } finally {
      setCarregandoBranches(false);
    }
  }, [repo.id]);

  const carregarStashes = useCallback(async () => {
    setCarregandoStashes(true);
    try {
      const res = await gitStashesListar(repo.id);
      setStashes(res);
    } catch (e) {
      setErro(typeof e === "string" ? e : "Falha ao listar stashes.");
    } finally {
      setCarregandoStashes(false);
    }
  }, [repo.id]);

  const carregarRemotos = useCallback(async () => {
    setCarregandoRemotos(true);
    try {
      const res = await gitRemotosListar(repo.id);
      setRemotos(res);
    } catch (e) {
      setErro(typeof e === "string" ? e : "Falha ao listar remotos.");
    } finally {
      setCarregandoRemotos(false);
    }
  }, [repo.id]);

  const carregarGitignore = useCallback(async () => {
    try {
      const res = await gitGitignoreLer(repo.id);
      setGitignore(res);
      setGitignoreTexto(res.conteudo);
      setGitignoreSujo(false);
    } catch (e) {
      setErro(typeof e === "string" ? e : "Falha ao ler .gitignore.");
    }
  }, [repo.id]);

  const carregarLinks = useCallback(async () => {
    try {
      const res = await gitProvedorLinks(repo.id, arquivoAtualRel);
      setLinksProvedor(res);
    } catch {
      setLinksProvedor(null);
    }
  }, [repo.id, arquivoAtualRel]);

  useEffect(() => {
    setErro(null);
    void carregarBranches();
    void carregarStashes();
    void carregarRemotos();
    void carregarGitignore();
  }, [carregarBranches, carregarStashes, carregarRemotos, carregarGitignore]);

  useEffect(() => {
    void carregarLinks();
  }, [carregarLinks]);

  const listaBranchesFiltrada = useMemo(() => {
    const origem = filtroBranch === "locais" ? (branches?.locais ?? []) : (branches?.remotas ?? []);
    const q = buscaBranch.trim().toLowerCase();
    if (!q) return origem;
    return origem.filter(
      (b) =>
        b.nome.toLowerCase().includes(q) ||
        b.ultimo_commit.toLowerCase().includes(q),
    );
  }, [branches, filtroBranch, buscaBranch]);

  async function executarTrocaBranch(b: BranchGerenciarUi, guardarEmStash: boolean) {
    setErro(null);
    setTrocandoBranch(true);
    try {
      const res = await gitBranchTrocar(repo.id, b.nome, b.remota, guardarEmStash);
      setModalTrocaBranch(null);
      avisar(
        res.stash_criado
          ? `Trocado para a branch ${res.branch}. Alterações guardadas em stash.`
          : `Trocado para a branch ${res.branch}.`,
        { tipo: "sucesso" },
      );
      await Promise.all([carregarBranches(), carregarStashes(), recarregarStatusGit(repo.id)]);
    } catch (e) {
      setErro(typeof e === "string" ? e : "Não foi possível trocar de branch.");
    } finally {
      setTrocandoBranch(false);
    }
  }

  function solicitarTrocaBranch(b: BranchGerenciarUi) {
    if (b.atual) return;
    if (branches?.tem_alteracoes_locais) {
      setModalTrocaBranch(b);
    } else {
      void executarTrocaBranch(b, false);
    }
  }

  async function criarNovaBranch() {
    if (!novaBranchNome.trim()) return;
    if (branches?.eh_projeto_jira && !confirmaJiraBranch) return;
    setErro(null);
    setCriandoBranch(true);
    try {
      const criada = await gitBranchCriar(
        repo.id,
        novaBranchNome.trim(),
        novaBranchBase.trim() || null,
        novaBranchTrocar,
      );
      setNovaBranchNome("");
      setNovaBranchBase("");
      setConfirmaJiraBranch(false);
      setFormNovaBranchAberto(false);
      avisar(`Branch ${criada} criada.`, { tipo: "sucesso" });
      await Promise.all([carregarBranches(), recarregarStatusGit(repo.id)]);
    } catch (e) {
      setErro(typeof e === "string" ? e : "Não foi possível criar a branch.");
    } finally {
      setCriandoBranch(false);
    }
  }

  async function confirmarApagarBranchLocal() {
    if (!modalApagarLocal) return;
    setErro(null);
    setApagandoLocal(true);
    try {
      await gitBranchApagarLocal(repo.id, modalApagarLocal.nome, forcarApagarLocal);
      avisar(`Branch local ${modalApagarLocal.nome} apagada.`, { tipo: "sucesso" });
      setModalApagarLocal(null);
      setForcarApagarLocal(false);
      await Promise.all([carregarBranches(), recarregarStatusGit(repo.id)]);
    } catch (e) {
      setErro(typeof e === "string" ? e : "Não foi possível apagar a branch local.");
    } finally {
      setApagandoLocal(false);
    }
  }

  async function iniciarModalPrRemota(b: BranchGerenciarUi) {
    setErro(null);
    try {
      const calc = await gitBranchCalcularPrRemota(repo.id, b.nome);
      setModalPrRemota(calc);
      setPrDestino(calc.destino);
      setPrTitulo(calc.titulo_sugerido);
      setPrDescricao("");
    } catch (e) {
      setErro(typeof e === "string" ? e : "Não foi possível preparar o PR para apagar a branch remota.");
    }
  }

  async function confirmarAbrirPrRemota() {
    if (!modalPrRemota) return;
    setErro(null);
    setAbrindoPr(true);
    try {
      const res = await gitBranchAbrirPrRemota({
        repositorioId: repo.id,
        origem: modalPrRemota.origem,
        destino: prDestino,
        titulo: prTitulo,
        descricao: prDescricao.trim() || null,
      });
      setModalPrRemota(null);
      avisar(
        `PR #${res.numero} aberto (${res.origem} -> ${res.destino}). Faça o merge no provedor para apagar a branch remota.`,
        { tipo: "sucesso", duracaoMs: 7000 },
      );
      if (res.url) {
        void gitProvedorAbrirUrl(res.url);
      }
    } catch (e) {
      setErro(typeof e === "string" ? e : "Falha ao abrir PR no provedor.");
    } finally {
      setAbrindoPr(false);
    }
  }

  async function aplicarStash(item: ItemStashUi, remover: boolean) {
    setErro(null);
    setExecutandoStash(item.referencia);
    try {
      const msg = await gitStashAplicar(repo.id, item.referencia, remover);
      avisar(msg, { tipo: "sucesso" });
      await Promise.all([carregarStashes(), recarregarStatusGit(repo.id)]);
    } catch (e) {
      setErro(typeof e === "string" ? e : "Falha ao aplicar stash.");
    } finally {
      setExecutandoStash(null);
    }
  }

  async function confirmarDescartarStash() {
    if (!modalDescartarStash) return;
    setErro(null);
    setExecutandoStash(modalDescartarStash.referencia);
    try {
      await gitStashDescartar(repo.id, modalDescartarStash.referencia);
      avisar(`Stash ${modalDescartarStash.referencia} descartado.`, { tipo: "sucesso" });
      setModalDescartarStash(null);
      await carregarStashes();
    } catch (e) {
      setErro(typeof e === "string" ? e : "Falha ao descartar stash.");
    } finally {
      setExecutandoStash(null);
    }
  }

  async function adicionarRemoto() {
    if (!novoRemotoNome.trim() || !novoRemotoUrl.trim()) return;
    setErro(null);
    try {
      await gitRemotoAdicionar(repo.id, novoRemotoNome.trim(), novoRemotoUrl.trim());
      setNovoRemotoNome("");
      setNovoRemotoUrl("");
      avisar("Remoto adicionado.", { tipo: "sucesso" });
      await Promise.all([carregarRemotos(), carregarLinks()]);
    } catch (e) {
      setErro(typeof e === "string" ? e : "Não foi possível adicionar o remoto.");
    }
  }

  async function salvarEdicaoRemoto() {
    if (!editandoRemoto || !editandoRemoto.url.trim()) return;
    setErro(null);
    try {
      await gitRemotoEditar(repo.id, editandoRemoto.nome, editandoRemoto.url.trim());
      setEditandoRemoto(null);
      avisar("URL do remoto atualizada.", { tipo: "sucesso" });
      await Promise.all([carregarRemotos(), carregarLinks()]);
    } catch (e) {
      setErro(typeof e === "string" ? e : "Não foi possível atualizar o remoto.");
    }
  }

  async function confirmarRemoverRemoto() {
    if (!modalRemoverRemoto) return;
    setErro(null);
    try {
      await gitRemotoRemover(repo.id, modalRemoverRemoto.nome);
      setModalRemoverRemoto(null);
      avisar(`Remoto ${modalRemoverRemoto.nome} removido.`, { tipo: "sucesso" });
      await Promise.all([carregarRemotos(), carregarLinks()]);
    } catch (e) {
      setErro(typeof e === "string" ? e : "Não foi possível remover o remoto.");
    }
  }

  async function salvarGitignore() {
    setErro(null);
    setSalvandoGitignore(true);
    try {
      await gitGitignoreSalvar(repo.id, gitignoreTexto);
      setGitignoreSujo(false);
      avisar(".gitignore salvo.", { tipo: "sucesso" });
      await Promise.all([carregarGitignore(), recarregarStatusGit(repo.id)]);
    } catch (e) {
      setErro(typeof e === "string" ? e : "Falha ao salvar .gitignore.");
    } finally {
      setSalvandoGitignore(false);
    }
  }

  async function adicionarCaminhoGitignore(caminho: string) {
    if (!caminho.trim()) return;
    setErro(null);
    try {
      const res = await gitGitignoreAdicionar(repo.id, caminho.trim());
      setGitignoreTexto(res.conteudo);
      setGitignoreSujo(false);
      setCaminhoParaIgnorar("");
      if (res.ja_existia) {
        avisar(`"${caminho}" já está no .gitignore.`, { tipo: "info" });
      } else if (res.ja_rastreado) {
        avisar(
          `"${caminho}" adicionado ao .gitignore, mas o arquivo já está rastreado no Git (o histórico existente não é removido sozinho).`,
          { tipo: "aviso", duracaoMs: 7000 },
        );
      } else {
        avisar(`"${caminho}" adicionado ao .gitignore.`, { tipo: "sucesso" });
      }
      await recarregarStatusGit(repo.id);
    } catch (e) {
      setErro(typeof e === "string" ? e : "Não foi possível adicionar ao .gitignore.");
    }
  }

  async function abrirUrlProvedor(url: string | null | undefined) {
    if (!url) return;
    setMenuProvedorAberto(false);
    try {
      await gitProvedorAbrirUrl(url);
    } catch (e) {
      setErro(typeof e === "string" ? e : "Não foi possível abrir o navegador.");
    }
  }

  const nomeEsperadoApagar = nomePastaRepo(repo);
  const confirmacaoValida =
    confirmacaoApagarRepo.trim() === nomeEsperadoApagar ||
    confirmacaoApagarRepo.trim() === repo.nome.trim();

  async function confirmarApagarRepositorio() {
    if (!confirmacaoValida) return;
    setErro(null);
    setApagandoRepo(true);
    try {
      const res = await gitRepositorioApagar(repo.id, confirmacaoApagarRepo.trim());
      setModalApagarRepo(false);
      setConfirmacaoApagarRepo("");
      avisar(
        res.enviou_para_lixeira
          ? "Pasta .git enviada para a Lixeira e repositório descadastrado. Seus arquivos foram preservados."
          : "Pasta .git removida e repositório descadastrado. Seus arquivos foram preservados.",
        { tipo: "sucesso", duracaoMs: 7000 },
      );
      await recarregarRepositoriosGit(null);
    } catch (e) {
      setErro(typeof e === "string" ? e : "Não foi possível apagar o repositório.");
    } finally {
      setApagandoRepo(false);
    }
  }

  return (
    <div className="git-tela">
      <header className="git-cabecalho">
        <div className="git-cabecalho-info">
          <h2 className="git-cabecalho-titulo">{TITULOS_SECAO[aba]}</h2>
          <span className="git-cabecalho-meta">{`${repo.nome} · ${repo.branch}`}</span>
        </div>

        <div className="git-acoes-cab">
          <div style={{ position: "relative" }}>
            <button
              type="button"
              className="botao"
              disabled={!linksProvedor?.url_repositorio}
              title={
                linksProvedor?.nome_provedor
                  ? `Abrir no ${linksProvedor.nome_provedor}`
                  : "Configure um remoto do GitHub ou Bitbucket para abrir no navegador"
              }
              onClick={() => setMenuProvedorAberto((v) => !v)}
            >
              <ExternalLink size={14} strokeWidth={1.75} aria-hidden />
              {linksProvedor?.nome_provedor ? `Abrir no ${linksProvedor.nome_provedor}` : "Abrir no provedor"}
            </button>

            {menuProvedorAberto && linksProvedor?.url_repositorio && (
              <div className="git-popover-menu" role="menu" aria-label="Links do provedor">
                <div className="git-popover-titulo">{linksProvedor.nome_provedor}</div>
                <button
                  type="button"
                  className="git-popover-acao"
                  role="menuitem"
                  onClick={() => void abrirUrlProvedor(linksProvedor.url_repositorio)}
                >
                  <Globe size={14} strokeWidth={1.75} aria-hidden />
                  Página do repositório
                </button>
                <button
                  type="button"
                  className="git-popover-acao"
                  role="menuitem"
                  onClick={() => void abrirUrlProvedor(linksProvedor.url_branch)}
                >
                  <GitBranch size={14} strokeWidth={1.75} aria-hidden />
                  Branch atual
                </button>
                <button
                  type="button"
                  className="git-popover-acao"
                  role="menuitem"
                  onClick={() => void abrirUrlProvedor(linksProvedor.url_commits)}
                >
                  <History size={14} strokeWidth={1.75} aria-hidden />
                  Commits
                </button>
                <button
                  type="button"
                  className="git-popover-acao"
                  role="menuitem"
                  onClick={() => void abrirUrlProvedor(linksProvedor.url_prs)}
                >
                  <GitPullRequest size={14} strokeWidth={1.75} aria-hidden />
                  Pull Requests
                </button>
                {linksProvedor.url_arquivo && (
                  <>
                    <div className="git-popover-titulo" style={{ marginTop: "var(--space-1)" }}>
                      Arquivo selecionado
                    </div>
                    <button
                      type="button"
                      className="git-popover-acao"
                      role="menuitem"
                      onClick={() => void abrirUrlProvedor(linksProvedor.url_arquivo)}
                    >
                      <FileText size={14} strokeWidth={1.75} aria-hidden />
                      Ver arquivo no {linksProvedor.nome_provedor}
                    </button>
                    <button
                      type="button"
                      className="git-popover-acao"
                      role="menuitem"
                      onClick={() => void abrirUrlProvedor(linksProvedor.url_historico_arquivo)}
                    >
                      <History size={14} strokeWidth={1.75} aria-hidden />
                      Histórico do arquivo
                    </button>
                  </>
                )}
              </div>
            )}
          </div>

          {aba === "branches" && (
            <button
              type="button"
              className="botao botao-primario"
              onClick={() => setFormNovaBranchAberto((v) => !v)}
            >
              <Plus size={14} strokeWidth={1.75} aria-hidden />
              Nova branch
            </button>
          )}

          {aba === "gitignore" && (
            <button
              type="button"
              className="botao botao-primario"
              disabled={salvandoGitignore || !gitignoreSujo}
              onClick={() => void salvarGitignore()}
            >
              <Save size={14} strokeWidth={1.75} aria-hidden />
              {salvandoGitignore ? "Salvando..." : "Salvar .gitignore"}
            </button>
          )}
        </div>
      </header>

      <div className="git-corpo-principal">
        <div className="git-coluna-leitura">
          {erro && (
            <div className="git-aviso git-aviso-erro" role="alert">
              <AlertCircle size={15} strokeWidth={1.75} aria-hidden />
              <span style={{ flex: 1 }}>{erro}</span>
              <button
                type="button"
                className="git-btn-icone"
                aria-label="Fechar aviso de erro"
                onClick={() => setErro(null)}
              >
                <X size={14} strokeWidth={1.75} aria-hidden />
              </button>
            </div>
          )}

      {/* =================================================================== */}
      {/* SEÇÃO: BRANCHES                                                     */}
      {/* =================================================================== */}
      {aba === "branches" && (
        <section className="git-cartao">
          <div className="git-gerenciar-cab-secao">
            <div>
              <h3 className="git-cartao-titulo">Branches</h3>
              <p className="git-cartao-desc">
                Troque, crie ou apague branches locais. Para apagar uma branch remota, abra um Pull Request pelo gitflow.
              </p>
            </div>
            <div className="git-acoes-cab">
              <button
                type="button"
                className="botao"
                onClick={() => void carregarBranches()}
                disabled={carregandoBranches}
                title="Atualizar branches"
              >
                <RefreshCw size={14} strokeWidth={1.75} aria-hidden />
              </button>
            </div>
          </div>

          {formNovaBranchAberto && (
            <div className="git-gerenciar-subcartao">
              <h4 className="git-cartao-titulo" style={{ fontSize: 13 }}>Criar nova branch local</h4>
              {branches?.eh_projeto_jira && (
                <div className="git-aviso git-aviso-alerta" role="alert">
                  <AlertTriangle size={15} strokeWidth={1.75} aria-hidden />
                  <div style={{ display: "flex", flexDirection: "column", gap: "var(--space-2)" }}>
                    <span>
                      Este repositório pertence ao projeto Jira <strong>{branches.nome_projeto_jira}</strong>.
                      No fluxo com Jira, quem cria branches é o Jira Automation ao mover o ticket.
                    </span>
                    <label className="git-check-linha">
                      <input
                        type="checkbox"
                        checked={confirmaJiraBranch}
                        onChange={(e) => setConfirmaJiraBranch(e.target.checked)}
                      />
                      <span>Entendi e quero criar uma branch local manualmente mesmo assim</span>
                    </label>
                  </div>
                </div>
              )}

              <div className="git-gerenciar-form-grade">
                <div className="git-campo">
                  <label htmlFor="git-nova-branch-nome">Nome da branch</label>
                  <input
                    id="git-nova-branch-nome"
                    type="text"
                    placeholder="ex.: feature/minha-alteracao"
                    value={novaBranchNome}
                    onChange={(e) => setNovaBranchNome(e.target.value)}
                  />
                </div>
                <div className="git-campo">
                  <label htmlFor="git-nova-branch-base">Base (opcional)</label>
                  <select
                    id="git-nova-branch-base"
                    value={novaBranchBase}
                    onChange={(e) => setNovaBranchBase(e.target.value)}
                  >
                    <option value="">Branch atual ({branches?.atual ?? "HEAD"})</option>
                    {(branches?.locais ?? []).map((b) => (
                      <option key={b.nome} value={b.nome}>
                        {b.nome}
                      </option>
                    ))}
                  </select>
                </div>
              </div>

              <label className="git-check-linha">
                <input
                  type="checkbox"
                  checked={novaBranchTrocar}
                  onChange={(e) => setNovaBranchTrocar(e.target.checked)}
                />
                <span>Trocar para a nova branch após criar</span>
              </label>

              <div className="git-acoes-cab">
                <button
                  type="button"
                  className="botao botao-primario"
                  disabled={
                    criandoBranch ||
                    !novaBranchNome.trim() ||
                    (Boolean(branches?.eh_projeto_jira) && !confirmaJiraBranch)
                  }
                  onClick={() => void criarNovaBranch()}
                >
                  {criandoBranch ? "Criando..." : "Criar branch"}
                </button>
                <button
                  type="button"
                  className="botao"
                  onClick={() => {
                    setFormNovaBranchAberto(false);
                    setConfirmaJiraBranch(false);
                  }}
                >
                  Cancelar
                </button>
              </div>
            </div>
          )}

          <div className="git-gerenciar-filtros">
            <div className="git-abas-seg" role="tablist" aria-label="Filtro de branches">
              <button
                type="button"
                role="tab"
                aria-selected={filtroBranch === "locais"}
                className={`git-aba-seg${filtroBranch === "locais" ? " git-aba-seg-ativa" : ""}`}
                onClick={() => setFiltroBranch("locais")}
              >
                Locais ({branches?.locais.length ?? 0})
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={filtroBranch === "remotas"}
                className={`git-aba-seg${filtroBranch === "remotas" ? " git-aba-seg-ativa" : ""}`}
                onClick={() => setFiltroBranch("remotas")}
              >
                Remotas ({branches?.remotas.length ?? 0})
              </button>
            </div>
            <input
              type="search"
              className="git-gerenciar-busca"
              placeholder="Filtrar branch..."
              value={buscaBranch}
              onChange={(e) => setBuscaBranch(e.target.value)}
            />
          </div>

          {carregandoBranches && !branches ? (
            <div className="git-esqueleto" />
          ) : listaBranchesFiltrada.length === 0 ? (
            <div className="git-vazio" style={{ padding: "var(--space-5) var(--space-4)" }}>
              <GitBranch size={22} strokeWidth={1.75} aria-hidden />
              <p>Nenhuma branch encontrada.</p>
            </div>
          ) : (
            <div className="git-gerenciar-lista">
              {listaBranchesFiltrada.map((b) => (
                <div key={b.nome} className="git-gerenciar-linha">
                  <div className="git-gerenciar-linha-info">
                    <div className="git-gerenciar-linha-topo">
                      <GitBranch size={14} strokeWidth={1.75} aria-hidden />
                      <strong className="git-mono">{b.nome}</strong>
                      {b.atual && <span className="git-selo git-selo-ok">Atual</span>}
                      {b.mesclada && <span className="git-selo">Mesclada</span>}
                      {!b.remota && b.sem_remota && <span className="git-selo">Sem remota</span>}
                      {b.a_frente > 0 && (
                        <span className="git-selo" title={`${b.a_frente} commit(s) à frente`}>
                          <ArrowUp size={11} strokeWidth={1.75} aria-hidden /> {b.a_frente}
                        </span>
                      )}
                      {b.atras > 0 && (
                        <span className="git-selo" title={`${b.atras} commit(s) atrás`}>
                          <ArrowDown size={11} strokeWidth={1.75} aria-hidden /> {b.atras}
                        </span>
                      )}
                    </div>
                    <div className="git-campo-ajuda">
                      <span className="git-mono">{b.hash_curto}</span>
                      {b.ultimo_commit ? ` · ${b.ultimo_commit}` : ""}
                      {b.data_iso ? ` · ${formatarDataCurta(b.data_iso)}` : ""}
                    </div>
                  </div>
                  <div className="git-acoes-cab">
                    {!b.atual && (
                      <button
                        type="button"
                        className="botao git-btn-compacto"
                        onClick={() => solicitarTrocaBranch(b)}
                      >
                        Trocar
                      </button>
                    )}
                    {!b.remota && !b.atual && (
                      <button
                        type="button"
                        className="botao git-btn-compacto"
                        onClick={() => {
                          setModalApagarLocal(b);
                          setForcarApagarLocal(false);
                        }}
                      >
                        <Trash2 size={13} strokeWidth={1.75} aria-hidden />
                        Apagar
                      </button>
                    )}
                    {(b.remota || (!b.sem_remota && !b.atual)) && (
                      <button
                        type="button"
                        className="botao git-btn-compacto"
                        title="Abrir Pull Request pelo gitflow com fechar branch de origem ligado"
                        onClick={() => void iniciarModalPrRemota(b)}
                      >
                        <GitPullRequest size={13} strokeWidth={1.75} aria-hidden />
                        Apagar remota
                      </button>
                    )}
                  </div>
                </div>
              ))}
            </div>
          )}
        </section>
      )}

      {/* =================================================================== */}
      {/* SEÇÃO: STASHES (decisão v2)                                         */}
      {/* =================================================================== */}
      {aba === "stashes" && (
        <section className="git-cartao">
          <div className="git-gerenciar-cab-secao">
            <div>
              <h3 className="git-cartao-titulo">Stashes</h3>
              <p className="git-cartao-desc">
                Alterações guardadas temporariamente (manualmente ou pelo sync automático).
              </p>
            </div>
            <button
              type="button"
              className="botao"
              onClick={() => void carregarStashes()}
              disabled={carregandoStashes}
              title="Atualizar stashes"
            >
              <RefreshCw size={14} strokeWidth={1.75} aria-hidden />
            </button>
          </div>

          {stashes?.tem_stash_sync_pendente && (
            <div className="git-aviso git-aviso-alerta" role="alert">
              <AlertTriangle size={15} strokeWidth={1.75} aria-hidden />
              <span>
                Há alterações guardadas pelo sync automático que não puderam ser devolvidas automaticamente.
                Revise a lista abaixo e aplique ou descarte quando estiver seguro.
              </span>
            </div>
          )}

          {carregandoStashes && !stashes ? (
            <div className="git-esqueleto" />
          ) : !stashes || stashes.stashes.length === 0 ? (
            <div className="git-vazio" style={{ padding: "var(--space-6) var(--space-4)" }}>
              <Archive size={24} strokeWidth={1.75} aria-hidden />
              <h4>Nenhum stash guardado</h4>
              <p>Quando você ou o sync automático guardar alterações temporárias, elas aparecerão aqui.</p>
            </div>
          ) : (
            <div className="git-gerenciar-lista">
              {stashes.stashes.map((s) => {
                const aberto = Boolean(stashesExpandidos[s.referencia]);
                const ocupado = executandoStash === s.referencia;
                return (
                  <div key={s.referencia} className="git-gerenciar-stash-card">
                    <div className="git-gerenciar-linha" style={{ border: 0, padding: 0 }}>
                      <div className="git-gerenciar-linha-info">
                        <div className="git-gerenciar-linha-topo">
                          <button
                            type="button"
                            className="git-btn-icone"
                            aria-label={aberto ? "Recolher arquivos do stash" : "Ver arquivos do stash"}
                            onClick={() =>
                              setStashesExpandidos((prev) => ({
                                ...prev,
                                [s.referencia]: !prev[s.referencia],
                              }))
                            }
                          >
                            {aberto ? (
                              <ChevronDown size={14} strokeWidth={1.75} aria-hidden />
                            ) : (
                              <ChevronRight size={14} strokeWidth={1.75} aria-hidden />
                            )}
                          </button>
                          <strong className="git-mono">{s.referencia}</strong>
                          <span className={s.eh_sync_auto ? "git-selo git-selo-aviso" : "git-selo"}>
                            {s.origem}
                          </span>
                          {s.branch && (
                            <span className="git-selo git-mono">{s.branch}</span>
                          )}
                          <span className="git-campo-ajuda">
                            {s.arquivos_count} arquivo(s)
                            {s.data_iso ? ` · ${formatarDataCurta(s.data_iso)}` : ""}
                          </span>
                        </div>
                        <div className="git-campo-ajuda" style={{ paddingLeft: "var(--space-6)" }}>
                          {s.mensagem || "(sem mensagem)"}
                        </div>
                      </div>
                      <div className="git-acoes-cab">
                        <button
                          type="button"
                          className="botao git-btn-compacto"
                          disabled={ocupado}
                          onClick={() => void aplicarStash(s, false)}
                        >
                          Aplicar
                        </button>
                        <button
                          type="button"
                          className="botao git-btn-compacto"
                          disabled={ocupado}
                          onClick={() => void aplicarStash(s, true)}
                        >
                          Aplicar e remover
                        </button>
                        <button
                          type="button"
                          className="botao git-btn-compacto"
                          disabled={ocupado}
                          onClick={() => setModalDescartarStash(s)}
                        >
                          <Trash2 size={13} strokeWidth={1.75} aria-hidden />
                          Descartar
                        </button>
                      </div>
                    </div>

                    {aberto && (
                      <div className="git-gerenciar-stash-arquivos">
                        {s.arquivos.length === 0 ? (
                          <span className="git-campo-ajuda">Nenhum arquivo listado neste stash.</span>
                        ) : (
                          s.arquivos.map((arq) => (
                            <div key={arq} className="git-gerenciar-stash-arq git-mono">
                              <FileCode2 size={12} strokeWidth={1.75} aria-hidden />
                              <span>{arq}</span>
                            </div>
                          ))
                        )}
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          )}
        </section>
      )}

      {/* =================================================================== */}
      {/* SEÇÃO: REMOTOS                                                      */}
      {/* =================================================================== */}
      {aba === "remotos" && (
        <section className="git-cartao">
          <div className="git-gerenciar-cab-secao">
            <div>
              <h3 className="git-cartao-titulo">Remotos</h3>
              <p className="git-cartao-desc">
                Endereços remotos configurados neste repositório (tokens nunca são exibidos).
              </p>
            </div>
            <button
              type="button"
              className="botao"
              onClick={() => void carregarRemotos()}
              disabled={carregandoRemotos}
              title="Atualizar remotos"
            >
              <RefreshCw size={14} strokeWidth={1.75} aria-hidden />
            </button>
          </div>

          {remotos.length === 0 ? (
            <div className="git-vazio" style={{ padding: "var(--space-5) var(--space-4)" }}>
              <Globe size={22} strokeWidth={1.75} aria-hidden />
              <p>Nenhum remoto configurado.</p>
            </div>
          ) : (
            <div className="git-gerenciar-lista">
              {remotos.map((r) => (
                <div key={r.nome} className="git-gerenciar-linha">
                  <div className="git-gerenciar-linha-info">
                    <div className="git-gerenciar-linha-topo">
                      <strong className="git-mono">{r.nome}</strong>
                      {r.eh_padrao_sync && <span className="git-selo git-selo-ok">Padrão do sync</span>}
                    </div>
                    {editandoRemoto?.nome === r.nome ? (
                      <div className="git-acoes-cab" style={{ marginTop: "var(--space-2)" }}>
                        <input
                          type="text"
                          style={{ flex: 1 }}
                          value={editandoRemoto.url}
                          onChange={(e) =>
                            setEditandoRemoto({ nome: r.nome, url: e.target.value })
                          }
                        />
                        <button
                          type="button"
                          className="botao botao-primario git-btn-compacto"
                          onClick={() => void salvarEdicaoRemoto()}
                        >
                          Salvar
                        </button>
                        <button
                          type="button"
                          className="botao git-btn-compacto"
                          onClick={() => setEditandoRemoto(null)}
                        >
                          Cancelar
                        </button>
                      </div>
                    ) : (
                      <div className="git-campo-ajuda git-mono">{r.url_fetch}</div>
                    )}
                  </div>
                  {editandoRemoto?.nome !== r.nome && (
                    <div className="git-acoes-cab">
                      <button
                        type="button"
                        className="botao git-btn-compacto"
                        onClick={() => setEditandoRemoto({ nome: r.nome, url: r.url_fetch })}
                      >
                        <Pencil size={13} strokeWidth={1.75} aria-hidden />
                        Editar URL
                      </button>
                      <button
                        type="button"
                        className="botao git-btn-compacto"
                        onClick={() => setModalRemoverRemoto(r)}
                      >
                        <Trash2 size={13} strokeWidth={1.75} aria-hidden />
                        Remover
                      </button>
                    </div>
                  )}
                </div>
              ))}
            </div>
          )}

          <div className="git-gerenciar-subcartao">
            <h4 className="git-cartao-titulo" style={{ fontSize: 13 }}>Adicionar remoto</h4>
            <div className="git-gerenciar-form-grade">
              <div className="git-campo">
                <label htmlFor="git-remoto-nome">Nome</label>
                <input
                  id="git-remoto-nome"
                  type="text"
                  placeholder="ex.: origin ou upstream"
                  value={novoRemotoNome}
                  onChange={(e) => setNovoRemotoNome(e.target.value)}
                />
              </div>
              <div className="git-campo">
                <label htmlFor="git-remoto-url">URL</label>
                <input
                  id="git-remoto-url"
                  type="text"
                  placeholder="https://github.com/dono/repositorio.git"
                  value={novoRemotoUrl}
                  onChange={(e) => setNovoRemotoUrl(e.target.value)}
                />
              </div>
            </div>
            <div className="git-acoes-cab">
              <button
                type="button"
                className="botao botao-primario"
                disabled={!novoRemotoNome.trim() || !novoRemotoUrl.trim()}
                onClick={() => void adicionarRemoto()}
              >
                <Plus size={14} strokeWidth={1.75} aria-hidden />
                Adicionar remoto
              </button>
            </div>
          </div>
        </section>
      )}

      {/* =================================================================== */}
      {/* SEÇÃO: .gitignore                                                   */}
      {/* =================================================================== */}
      {aba === "gitignore" && (
        <section className="git-cartao">
          <div className="git-gerenciar-cab-secao">
            <div>
              <h3 className="git-cartao-titulo">.gitignore</h3>
              <p className="git-cartao-desc">
                Arquivos e pastas ignorados pelo Git neste repositório.
                {gitignore && !gitignore.existe ? " (Será criado ao salvar.)" : ""}
              </p>
            </div>
            {arquivoAtualRel && (
              <div className="git-acoes-cab">
                <button
                  type="button"
                  className="botao"
                  onClick={() => void adicionarCaminhoGitignore(arquivoAtualRel)}
                >
                  <Plus size={14} strokeWidth={1.75} aria-hidden />
                  Adicionar arquivo atual
                </button>
              </div>
            )}
          </div>

          <div className="git-gerenciar-add-linha">
            <input
              type="text"
              placeholder="Adicionar caminho ou padrão (ex.: *.tmp, pasta/local.md)"
              value={caminhoParaIgnorar}
              onChange={(e) => setCaminhoParaIgnorar(e.target.value)}
            />
            <button
              type="button"
              className="botao"
              disabled={!caminhoParaIgnorar.trim()}
              onClick={() => void adicionarCaminhoGitignore(caminhoParaIgnorar)}
            >
              Adicionar
            </button>
          </div>

          <textarea
            className="git-gerenciar-textarea-mono"
            rows={12}
            value={gitignoreTexto}
            onChange={(e) => {
              setGitignoreTexto(e.target.value);
              setGitignoreSujo(true);
            }}
            placeholder="# Um padrão por linha, ex.:\nnode_modules/\n*.log\n.env\n"
          />
        </section>
      )}

      {/* =================================================================== */}
      {/* ZONA DE PERIGO: APAGAR REPOSITÓRIO                                  */}
      {/* =================================================================== */}
      {aba === "perigo" && (
        <section className="git-cartao git-cartao-perigo">
          <div className="git-gerenciar-cab-secao">
            <div>
              <h3 className="git-cartao-titulo git-texto-perigo">Apagar repositório</h3>
              <p className="git-cartao-desc">
                Remove apenas a pasta <span className="git-mono">.git</span> (enviando para a Lixeira quando possível) e descadastra este repositório do app.
                Todos os seus arquivos e notas permanecem intactos na pasta.
              </p>
            </div>
            <button
              type="button"
              className="botao botao-perigo"
              onClick={() => {
                setConfirmacaoApagarRepo("");
                setModalApagarRepo(true);
              }}
            >
              <Trash2 size={14} strokeWidth={1.75} aria-hidden />
              Apagar repositório
            </button>
          </div>
        </section>
      )}
        </div>
      </div>

      {/* =================================================================== */}
      {/* MODAL: TROCAR DE BRANCH COM ALTERAÇÕES LOCAIS                       */}
      {/* =================================================================== */}
      {modalTrocaBranch && (
        <Modal
          rotulo="Trocar de branch"
          papel="dialog"
          classeModal="git-modal"
          aoFechar={() => {
            if (!trocandoBranch) setModalTrocaBranch(null);
          }}
        >
          <div className="git-modal-cab">
            <h3>Alterações locais pendentes</h3>
            <button
              type="button"
              className="git-btn-icone"
              aria-label="Fechar"
              disabled={trocandoBranch}
              onClick={() => setModalTrocaBranch(null)}
            >
              <X size={16} strokeWidth={1.75} aria-hidden />
            </button>
          </div>
          <div className="git-modal-corpo">
            <p>
              Você tem alterações locais não commitadas. Como deseja trocar para{" "}
              <strong className="git-mono">{modalTrocaBranch.nome}</strong>?
            </p>
          </div>
          <div className="git-modal-rodape">
            <button
              type="button"
              className="botao"
              disabled={trocandoBranch}
              onClick={() => setModalTrocaBranch(null)}
            >
              Cancelar
            </button>
            <button
              type="button"
              className="botao"
              disabled={trocandoBranch}
              onClick={() => void executarTrocaBranch(modalTrocaBranch, false)}
            >
              Trocar sem stash
            </button>
            <button
              type="button"
              className="botao botao-primario"
              disabled={trocandoBranch}
              onClick={() => void executarTrocaBranch(modalTrocaBranch, true)}
            >
              {trocandoBranch ? "Trocando..." : "Guardar em stash e trocar"}
            </button>
          </div>
        </Modal>
      )}

      {/* =================================================================== */}
      {/* MODAL: APAGAR BRANCH LOCAL                                          */}
      {/* =================================================================== */}
      {modalApagarLocal && (
        <Modal
          rotulo="Apagar branch local"
          papel="alertdialog"
          classeModal="git-modal"
          aoFechar={() => {
            if (!apagandoLocal) setModalApagarLocal(null);
          }}
        >
          <div className="git-modal-cab">
            <h3>Apagar branch local</h3>
            <button
              type="button"
              className="git-btn-icone"
              aria-label="Fechar"
              disabled={apagandoLocal}
              onClick={() => setModalApagarLocal(null)}
            >
              <X size={16} strokeWidth={1.75} aria-hidden />
            </button>
          </div>
          <div className="git-modal-corpo">
            <p>
              Deseja apagar apenas a branch local <strong className="git-mono">{modalApagarLocal.nome}</strong>?
              A branch remota não será alterada por esta ação.
            </p>
            {!modalApagarLocal.mesclada && (
              <label className="git-check-linha">
                <input
                  type="checkbox"
                  checked={forcarApagarLocal}
                  onChange={(e) => setForcarApagarLocal(e.target.checked)}
                />
                <span>Forçar exclusão mesmo sem estar mesclada (-D)</span>
              </label>
            )}
          </div>
          <div className="git-modal-rodape">
            <button
              type="button"
              className="botao"
              disabled={apagandoLocal}
              onClick={() => setModalApagarLocal(null)}
            >
              Cancelar
            </button>
            <button
              type="button"
              className="botao botao-perigo"
              disabled={apagandoLocal}
              onClick={() => void confirmarApagarBranchLocal()}
            >
              {apagandoLocal ? "Apagando..." : "Apagar branch local"}
            </button>
          </div>
        </Modal>
      )}

      {/* =================================================================== */}
      {/* MODAL: ABRIR PR PARA APAGAR A BRANCH REMOTA (decisão v2)            */}
      {/* =================================================================== */}
      {modalPrRemota && (
        <Modal
          rotulo="Abrir PR para apagar a branch remota"
          papel="dialog"
          classeModal="git-modal"
          aoFechar={() => {
            if (!abrindoPr) setModalPrRemota(null);
          }}
        >
          <div className="git-modal-cab">
            <h3>Abrir PR para apagar a branch remota</h3>
            <button
              type="button"
              className="git-btn-icone"
              aria-label="Fechar"
              disabled={abrindoPr}
              onClick={() => setModalPrRemota(null)}
            >
              <X size={16} strokeWidth={1.75} aria-hidden />
            </button>
          </div>
          <div className="git-modal-corpo">
            <div className="git-gerenciar-rota-pr">
              <span className="git-selo git-mono">{modalPrRemota.origem}</span>
              <ArrowRight size={14} strokeWidth={1.75} aria-hidden />
              <select
                aria-label="Branch de destino do PR"
                value={prDestino}
                onChange={(e) => setPrDestino(e.target.value)}
              >
                {modalPrRemota.destinos_possiveis.map((d) => (
                  <option key={d} value={d}>
                    {d}
                  </option>
                ))}
              </select>
            </div>

            {!modalPrRemota.pode_abrir_pr && modalPrRemota.motivo_indisponivel && (
              <div className="git-aviso git-aviso-alerta">
                <AlertTriangle size={15} strokeWidth={1.75} aria-hidden />
                <span>{modalPrRemota.motivo_indisponivel}</span>
              </div>
            )}

            <div className="git-campo">
              <label htmlFor="git-pr-titulo">Título do Pull Request</label>
              <input
                id="git-pr-titulo"
                type="text"
                value={prTitulo}
                onChange={(e) => setPrTitulo(e.target.value)}
              />
            </div>

            <div className="git-campo">
              <label htmlFor="git-pr-desc">Descrição (opcional)</label>
              <textarea
                id="git-pr-desc"
                rows={3}
                value={prDescricao}
                onChange={(e) => setPrDescricao(e.target.value)}
                placeholder="Contexto para revisão antes do merge..."
              />
            </div>

            <label className="git-check-linha git-check-travada">
              <input type="checkbox" checked disabled readOnly />
              <Lock size={13} strokeWidth={1.75} aria-hidden />
              <span>Fechar a branch de origem</span>
            </label>

            <div className="git-aviso git-aviso-info">
              <span>
                A branch remota é apagada quando você fizer o merge no GitHub/Bitbucket. O app não faz o merge.
              </span>
            </div>
          </div>
          <div className="git-modal-rodape">
            <button
              type="button"
              className="botao"
              disabled={abrindoPr}
              onClick={() => setModalPrRemota(null)}
            >
              Cancelar
            </button>
            <button
              type="button"
              className="botao botao-primario"
              disabled={abrindoPr || !modalPrRemota.pode_abrir_pr || !prDestino}
              onClick={() => void confirmarAbrirPrRemota()}
            >
              <GitPullRequest size={14} strokeWidth={1.75} aria-hidden />
              {abrindoPr ? "Abrindo PR..." : "Abrir PR"}
            </button>
          </div>
        </Modal>
      )}

      {/* =================================================================== */}
      {/* MODAL: DESCARTAR STASH (decisão v2)                                 */}
      {/* =================================================================== */}
      {modalDescartarStash && (
        <Modal
          rotulo="Descartar stash"
          papel="alertdialog"
          classeModal="git-modal"
          aoFechar={() => {
            if (executandoStash !== modalDescartarStash.referencia) setModalDescartarStash(null);
          }}
        >
          <div className="git-modal-cab">
            <h3>Descartar stash</h3>
            <button
              type="button"
              className="git-btn-icone"
              aria-label="Fechar"
              disabled={executandoStash === modalDescartarStash.referencia}
              onClick={() => setModalDescartarStash(null)}
            >
              <X size={16} strokeWidth={1.75} aria-hidden />
            </button>
          </div>
          <div className="git-modal-corpo">
            <p>
              Tem certeza de que deseja descartar <strong className="git-mono">{modalDescartarStash.referencia}</strong>{" "}
              ({modalDescartarStash.arquivos_count} arquivo(s))? Esta ação não pode ser desfeita.
            </p>
          </div>
          <div className="git-modal-rodape">
            <button
              type="button"
              className="botao"
              disabled={executandoStash === modalDescartarStash.referencia}
              onClick={() => setModalDescartarStash(null)}
            >
              Cancelar
            </button>
            <button
              type="button"
              className="botao botao-perigo"
              disabled={executandoStash === modalDescartarStash.referencia}
              onClick={() => void confirmarDescartarStash()}
            >
              Descartar stash
            </button>
          </div>
        </Modal>
      )}

      {/* =================================================================== */}
      {/* MODAL: REMOVER REMOTO                                               */}
      {/* =================================================================== */}
      {modalRemoverRemoto && (
        <Modal
          rotulo="Remover remoto"
          papel="alertdialog"
          classeModal="git-modal"
          aoFechar={() => setModalRemoverRemoto(null)}
        >
          <div className="git-modal-cab">
            <h3>Remover remoto</h3>
            <button
              type="button"
              className="git-btn-icone"
              aria-label="Fechar"
              onClick={() => setModalRemoverRemoto(null)}
            >
              <X size={16} strokeWidth={1.75} aria-hidden />
            </button>
          </div>
          <div className="git-modal-corpo">
            <p>
              Deseja remover o remoto <strong className="git-mono">{modalRemoverRemoto.nome}</strong>?
            </p>
            {modalRemoverRemoto.eh_padrao_sync && (
              <div className="git-aviso git-aviso-alerta">
                <AlertTriangle size={15} strokeWidth={1.75} aria-hidden />
                <span>
                  Este é o remoto padrão usado pelo sync automático. Se removê-lo, pull e push deixarão de funcionar até você configurar outro remoto.
                </span>
              </div>
            )}
          </div>
          <div className="git-modal-rodape">
            <button
              type="button"
              className="botao"
              onClick={() => setModalRemoverRemoto(null)}
            >
              Cancelar
            </button>
            <button
              type="button"
              className="botao botao-perigo"
              onClick={() => void confirmarRemoverRemoto()}
            >
              Remover remoto
            </button>
          </div>
        </Modal>
      )}

      {/* =================================================================== */}
      {/* MODAL: APAGAR REPOSITÓRIO (digitar nome exato)                      */}
      {/* =================================================================== */}
      {modalApagarRepo && (
        <Modal
          rotulo="Apagar repositório"
          papel="alertdialog"
          classeModal="git-modal"
          aoFechar={() => {
            if (!apagandoRepo) setModalApagarRepo(false);
          }}
        >
          <div className="git-modal-cab">
            <h3 className="git-texto-perigo">Apagar repositório</h3>
            <button
              type="button"
              className="git-btn-icone"
              aria-label="Fechar"
              disabled={apagandoRepo}
              onClick={() => setModalApagarRepo(false)}
            >
              <X size={16} strokeWidth={1.75} aria-hidden />
            </button>
          </div>
          <div className="git-modal-corpo">
            <div className="git-aviso git-aviso-erro">
              <AlertTriangle size={15} strokeWidth={1.75} aria-hidden />
              <span>
                Apenas a pasta <strong className="git-mono">.git</strong> será removida (para a Lixeira quando possível) e o repositório será descadastrado do app.
                Seus arquivos de trabalho em <span className="git-mono">{repo.pasta}</span> não serão apagados.
              </span>
            </div>
            <div className="git-campo">
              <label htmlFor="git-confirma-apagar-repo">
                Digite <strong className="git-mono">{nomeEsperadoApagar}</strong> para confirmar:
              </label>
              <input
                id="git-confirma-apagar-repo"
                type="text"
                autoComplete="off"
                placeholder={nomeEsperadoApagar}
                value={confirmacaoApagarRepo}
                onChange={(e) => setConfirmacaoApagarRepo(e.target.value)}
              />
            </div>
          </div>
          <div className="git-modal-rodape">
            <button
              type="button"
              className="botao"
              disabled={apagandoRepo}
              onClick={() => setModalApagarRepo(false)}
            >
              Cancelar
            </button>
            <button
              type="button"
              className="botao botao-perigo"
              disabled={!confirmacaoValida || apagandoRepo}
              onClick={() => void confirmarApagarRepositorio()}
            >
              <Trash2 size={14} strokeWidth={1.75} aria-hidden />
              {apagandoRepo ? "Apagando..." : "Apagar repositório"}
            </button>
          </div>
        </Modal>
      )}
    </div>
  );
}
