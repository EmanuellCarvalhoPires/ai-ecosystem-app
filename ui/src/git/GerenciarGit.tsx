import { useCallback, useEffect, useRef, useState } from "react";
import {
  AlertCircle,
  ExternalLink,
  FileText,
  GitBranch,
  GitPullRequest,
  Globe,
  History,
  Plus,
  Save,
  X,
} from "lucide-react";
import type { LinksProvedorUi, RepositorioCadastrado } from "./apiGit";
import {
  abrirUrlProvedorGit,
  obterLinksProvedorGit,
  useEstadoGit,
  type SecaoGerenciarGit,
} from "./estadoGit";
import { SecaoBranches } from "./gerenciar/SecaoBranches";
import { SecaoGitignore } from "./gerenciar/SecaoGitignore";
import { SecaoRemotos } from "./gerenciar/SecaoRemotos";
import { SecaoStashes } from "./gerenciar/SecaoStashes";
import { SecaoZonaPerigo } from "./gerenciar/SecaoZonaPerigo";
import { mensagemDeErro } from "../transporte/ipc";

const TITULOS_SECAO: Record<SecaoGerenciarGit, string> = {
  branches: "Branches",
  stashes: "Stashes",
  remotos: "Remotos",
  gitignore: ".gitignore",
  perigo: "Zona de perigo",
};

export function GerenciarGit({ repo }: { repo: RepositorioCadastrado }) {
  const git = useEstadoGit();
  const aba = git.secaoGerenciar;
  const [erro, setErro] = useState<string | null>(null);
  const [formNovaBranchAberto, setFormNovaBranchAberto] = useState(false);
  const [gitignoreEstado, setGitignoreEstado] = useState({ sujo: false, salvando: false });
  const salvarGitignoreRef = useRef<(() => Promise<void>) | null>(null);

  const [linksProvedor, setLinksProvedor] = useState<LinksProvedorUi | null>(null);
  const [menuProvedorAberto, setMenuProvedorAberto] = useState(false);

  const arquivoAtualRel = git.arquivoSelecionado?.caminho ?? null;

  const carregarLinks = useCallback(async () => {
    try {
      const res = await obterLinksProvedorGit(repo.id, arquivoAtualRel);
      setLinksProvedor(res);
    } catch {
      setLinksProvedor(null);
    }
  }, [repo.id, arquivoAtualRel]);

  useEffect(() => {
    setErro(null);
    setFormNovaBranchAberto(false);
    setMenuProvedorAberto(false);
  }, [repo.id]);

  useEffect(() => {
    setErro(null);
  }, [aba]);

  useEffect(() => {
    void carregarLinks();
  }, [carregarLinks]);

  async function abrirUrlProvedor(url: string | null | undefined) {
    if (!url) return;
    setMenuProvedorAberto(false);
    try {
      await abrirUrlProvedorGit(url);
    } catch (e) {
      setErro(mensagemDeErro(e));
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
              disabled={gitignoreEstado.salvando || !gitignoreEstado.sujo}
              onClick={() => void salvarGitignoreRef.current?.()}
            >
              <Save size={14} strokeWidth={1.75} aria-hidden />
              {gitignoreEstado.salvando ? "Salvando..." : "Salvar .gitignore"}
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

          {aba === "branches" && (
            <SecaoBranches
              repo={repo}
              formAberto={formNovaBranchAberto}
              aoFecharForm={() => setFormNovaBranchAberto(false)}
              aoErro={setErro}
            />
          )}

          {aba === "stashes" && <SecaoStashes repo={repo} aoErro={setErro} />}

          {aba === "remotos" && (
            <SecaoRemotos
              repo={repo}
              aoMudarRemotos={() => void carregarLinks()}
              aoErro={setErro}
            />
          )}

          {aba === "gitignore" && (
            <SecaoGitignore
              repo={repo}
              arquivoAtualRel={arquivoAtualRel}
              salvarRef={salvarGitignoreRef}
              aoMudarEstadoSalvar={setGitignoreEstado}
              aoErro={setErro}
            />
          )}

          {aba === "perigo" && <SecaoZonaPerigo repo={repo} aoErro={setErro} />}
        </div>
      </div>
    </div>
  );
}
