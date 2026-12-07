import { useCallback, useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  ArrowDown,
  ArrowRight,
  ArrowUp,
  GitBranch,
  GitPullRequest,
  Lock,
  RefreshCw,
  Trash2,
  X,
} from "lucide-react";
import type {
  BranchGerenciarUi,
  DestinoGitflowPr,
  ListaBranchesUi,
  RepositorioCadastrado,
} from "../apiGit";
import {
  abrirPrRemotaGit,
  apagarBranchLocalGit,
  calcularPrRemotaGit,
  criarBranchGit,
  listarBranchesGit,
  trocarBranchGit,
} from "../estadoGit";
import { formatarDataCurta } from "../formatosGit";
import { Modal } from "../../componentes/Modal";
import { mensagemDeErro } from "../../transporte/ipc";

type FiltroBranch = "locais" | "remotas";

export function SecaoBranches({
  repo,
  formAberto,
  aoFecharForm,
  aoErro,
}: {
  repo: RepositorioCadastrado;
  formAberto: boolean;
  aoFecharForm: () => void;
  aoErro: (mensagem: string | null) => void;
}) {
  const [branches, setBranches] = useState<ListaBranchesUi | null>(null);
  const [filtroBranch, setFiltroBranch] = useState<FiltroBranch>("locais");
  const [buscaBranch, setBuscaBranch] = useState("");
  const [carregandoBranches, setCarregandoBranches] = useState(false);

  const [novaBranchNome, setNovaBranchNome] = useState("");
  const [novaBranchBase, setNovaBranchBase] = useState("");
  const [novaBranchTrocar, setNovaBranchTrocar] = useState(true);
  const [confirmaJiraBranch, setConfirmaJiraBranch] = useState(false);
  const [criandoBranch, setCriandoBranch] = useState(false);

  const [modalTrocaBranch, setModalTrocaBranch] = useState<BranchGerenciarUi | null>(null);
  const [trocandoBranch, setTrocandoBranch] = useState(false);

  const [modalApagarLocal, setModalApagarLocal] = useState<BranchGerenciarUi | null>(null);
  const [forcarApagarLocal, setForcarApagarLocal] = useState(false);
  const [apagandoLocal, setApagandoLocal] = useState(false);

  const [modalPrRemota, setModalPrRemota] = useState<DestinoGitflowPr | null>(null);
  const [prDestino, setPrDestino] = useState("");
  const [prTitulo, setPrTitulo] = useState("");
  const [prDescricao, setPrDescricao] = useState("");
  const [abrindoPr, setAbrindoPr] = useState(false);

  const carregarBranches = useCallback(async () => {
    setCarregandoBranches(true);
    try {
      const res = await listarBranchesGit(repo.id);
      setBranches(res);
    } catch (e) {
      aoErro(mensagemDeErro(e));
    } finally {
      setCarregandoBranches(false);
    }
  }, [repo.id, aoErro]);

  useEffect(() => {
    void carregarBranches();
  }, [carregarBranches]);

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
    aoErro(null);
    setTrocandoBranch(true);
    try {
      await trocarBranchGit(repo.id, b.nome, b.remota, guardarEmStash);
      setModalTrocaBranch(null);
      await carregarBranches();
    } catch (e) {
      aoErro(mensagemDeErro(e));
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
    aoErro(null);
    setCriandoBranch(true);
    try {
      await criarBranchGit(
        repo.id,
        novaBranchNome.trim(),
        novaBranchBase.trim() || null,
        novaBranchTrocar,
      );
      setNovaBranchNome("");
      setNovaBranchBase("");
      setConfirmaJiraBranch(false);
      aoFecharForm();
      await carregarBranches();
    } catch (e) {
      aoErro(mensagemDeErro(e));
    } finally {
      setCriandoBranch(false);
    }
  }

  async function confirmarApagarBranchLocal() {
    if (!modalApagarLocal) return;
    aoErro(null);
    setApagandoLocal(true);
    try {
      await apagarBranchLocalGit(repo.id, modalApagarLocal.nome, forcarApagarLocal);
      setModalApagarLocal(null);
      setForcarApagarLocal(false);
      await carregarBranches();
    } catch (e) {
      aoErro(mensagemDeErro(e));
    } finally {
      setApagandoLocal(false);
    }
  }

  async function iniciarModalPrRemota(b: BranchGerenciarUi) {
    aoErro(null);
    try {
      const calc = await calcularPrRemotaGit(repo.id, b.nome);
      setModalPrRemota(calc);
      setPrDestino(calc.destino);
      setPrTitulo(calc.titulo_sugerido);
      setPrDescricao("");
    } catch (e) {
      aoErro(mensagemDeErro(e));
    }
  }

  async function confirmarAbrirPrRemota() {
    if (!modalPrRemota) return;
    aoErro(null);
    setAbrindoPr(true);
    try {
      await abrirPrRemotaGit({
        repositorioId: repo.id,
        origem: modalPrRemota.origem,
        destino: prDestino,
        titulo: prTitulo,
        descricao: prDescricao.trim() || null,
      });
      setModalPrRemota(null);
    } catch (e) {
      aoErro(mensagemDeErro(e));
    } finally {
      setAbrindoPr(false);
    }
  }

  return (
    <>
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

        {formAberto && (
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
                  aoFecharForm();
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
                    {b.data_iso ? ` · ${formatarDataCurta(b.data_iso, { comHora: true })}` : ""}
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
    </>
  );
}
