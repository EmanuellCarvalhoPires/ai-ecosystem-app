import { useEffect, useState, type KeyboardEvent } from "react";
import {
  AlertCircle,
  AlertTriangle,
  ArrowDown,
  ArrowUp,
  CheckCircle2,
  FileDiff,
  GitBranch,
  LoaderCircle,
  Lock,
  Plus,
  X,
} from "lucide-react";
import {
  gitCommitUi,
  gitDiffArquivoUi,
  gitPullUi,
  gitPushUi,
  gitSyncAgora,
  type PreviaDiffArquivo,
} from "./apiGit";
import { ConfigRepositorio } from "./ConfigRepositorio";
import { DiffGit } from "./DiffGit";
import { GerenciarGit } from "./GerenciarGit";
import {
  abrirDiffGit,
  definirModalAdicionarGit,
  definirSincronizandoGit,
  definirSubvisaoGit,
  iniciarMonitorGit,
  instalarGitSeAusente,
  recarregarRepositoriosGit,
  recarregarStatusGit,
  selecionarArquivoGit,
  useEstadoGit,
} from "./estadoGit";
import { HistoricoGit } from "./HistoricoGit";
import { ModalAdicionarRepositorio } from "./ModalAdicionarRepositorio";
import { PainelSync } from "./PainelSync";
import { avisar } from "../telas/comum/avisos";

function classeLetra(codigo: string): string {
  if (codigo === "!") return "git-letra-estado git-letra-conflito";
  if (codigo === "M") return "git-letra-estado git-letra-M";
  if (codigo === "A" || codigo === "U") return "git-letra-estado git-letra-A";
  if (codigo === "D") return "git-letra-estado git-letra-D";
  if (codigo === "R") return "git-letra-estado git-letra-R";
  return "git-letra-estado";
}

export function TelaGit() {
  const git = useEstadoGit();
  const [mensagem, setMensagem] = useState("");
  const [commitando, setCommitando] = useState(false);
  const [estadoBotaoCommit, setEstadoBotaoCommit] = useState<"normal" | "ok">("normal");
  const [sincronizando, setSincronizando] = useState(false);
  const [puxando, setPuxando] = useState(false);
  const [enviando, setEnviando] = useState(false);
  const [erroAcao, setErroAcao] = useState<string | null>(null);
  const [precisaUpstream, setPrecisaUpstream] = useState(false);
  const [previaDiff, setPreviaDiff] = useState<PreviaDiffArquivo | null>(null);
  const [carregandoDiff, setCarregandoDiff] = useState(false);

  useEffect(() => {
    iniciarMonitorGit();
  }, []);

  const repoAtivo = git.repositorios.find((r) => r.id === git.ativoId) ?? null;

  useEffect(() => {
    if (!repoAtivo || !git.arquivoSelecionado) {
      setPreviaDiff(null);
      return;
    }
    let cancelado = false;
    setCarregandoDiff(true);
    void gitDiffArquivoUi(
      repoAtivo.id,
      git.arquivoSelecionado.caminho,
      git.arquivoSelecionado.staged,
    )
      .then((res) => {
        if (!cancelado) setPreviaDiff(res);
      })
      .catch(() => {
        if (!cancelado) setPreviaDiff(null);
      })
      .finally(() => {
        if (!cancelado) setCarregandoDiff(false);
      });
    return () => {
      cancelado = true;
    };
  }, [repoAtivo?.id, git.arquivoSelecionado?.caminho, git.arquivoSelecionado?.staged, git.status]);

  async function fazerCommit(eSync = false) {
    if (!repoAtivo) return;
    setErroAcao(null);
    setPrecisaUpstream(false);
    setCommitando(true);
    if (eSync) {
      setSincronizando(true);
      definirSincronizandoGit(repoAtivo.id);
    }
    try {
      const res = await gitCommitUi(repoAtivo.id, mensagem);
      setMensagem("");
      setEstadoBotaoCommit("ok");
      setTimeout(() => setEstadoBotaoCommit("normal"), 1800);
      avisar(`Commit criado: ${res.hash_curto} (${res.arquivos} arquivo(s)).`, { tipo: "sucesso" });
      if (res.protegidos_ignorados.length > 0) {
        avisar(
          `Credenciais mantidas fora do commit: ${res.protegidos_ignorados.join(", ")}`,
          { tipo: "aviso", duracaoMs: 6000 },
        );
      }
      if (eSync) {
        await gitSyncAgora(repoAtivo.id);
      }
      await recarregarStatusGit(repoAtivo.id);
    } catch (e) {
      setErroAcao(typeof e === "string" ? e : "Não foi possível criar o commit.");
    } finally {
      setCommitando(false);
      if (eSync) {
        setSincronizando(false);
        definirSincronizandoGit(null);
      }
    }
  }

  async function fazerPull() {
    if (!repoAtivo) return;
    setErroAcao(null);
    setPuxando(true);
    try {
      const res = await gitPullUi(repoAtivo.id);
      await recarregarStatusGit(repoAtivo.id);
      if (res.ok) {
        avisar(res.mensagem, { tipo: "sucesso" });
      } else {
        setErroAcao(res.mensagem);
      }
    } catch (e) {
      setErroAcao(typeof e === "string" ? e : "Falha ao trazer alterações (pull).");
    } finally {
      setPuxando(false);
    }
  }

  async function fazerPush(comUpstream = false) {
    if (!repoAtivo) return;
    setErroAcao(null);
    setPrecisaUpstream(false);
    setEnviando(true);
    try {
      const res = await gitPushUi(repoAtivo.id, comUpstream);
      await recarregarStatusGit(repoAtivo.id);
      if (res.ok) {
        avisar(res.mensagem, { tipo: "sucesso" });
      } else if (res.precisa_upstream) {
        setPrecisaUpstream(true);
        setErroAcao(res.mensagem);
      } else {
        setErroAcao(res.mensagem);
      }
    } catch (e) {
      setErroAcao(typeof e === "string" ? e : "Falha ao enviar alterações (push).");
    } finally {
      setEnviando(false);
    }
  }

  function aoTeclarMensagem(ev: KeyboardEvent<HTMLTextAreaElement>) {
    if ((ev.ctrlKey || ev.metaKey) && ev.key === "Enter") {
      ev.preventDefault();
      if (!commitando && !temConflito) {
        void fazerCommit(false);
      }
    }
  }

  const st = git.status;
  const temConflito = (st?.em_conflito.length ?? 0) > 0;
  const totalPreparados = st?.preparados.length ?? 0;
  const totalAlteracoes = st?.alteracoes.length ?? 0;
  const podeCommitar =
    !commitando &&
    !temConflito &&
    (totalPreparados > 0 || (Boolean(repoAtivo?.preparar_tudo_se_vazio) && totalAlteracoes > 0));

  const modalAdicionar = git.modalAdicionarAberto && (
    <ModalAdicionarRepositorio
      aoFechar={() => definirModalAdicionarGit(false)}
      aoCadastrar={(salvo) => {
        definirModalAdicionarGit(false);
        void recarregarRepositoriosGit(salvo.id);
      }}
    />
  );

  // Estado: Git não instalado / baixando
  if (git.ambiente && !git.ambiente.disponivel) {
    return (
      <div className="git-tela">
        <header className="git-cabecalho">
          <div className="git-cabecalho-info">
            <h1 className="git-cabecalho-titulo">Controle de versão</h1>
          </div>
        </header>
        <div className="git-corpo-dividido">
          <div className="git-corpo-principal">
            <div className="git-vazio">
              {git.ambiente.instalando ? (
                <LoaderCircle size={28} strokeWidth={1.75} className="git-girando" aria-hidden />
              ) : (
                <AlertTriangle size={28} strokeWidth={1.75} aria-hidden />
              )}
              <h3>
                {git.ambiente.instalando
                  ? "Preparando o Git neste computador"
                  : "Git não encontrado neste computador"}
              </h3>
              <p>
                {git.ambiente.mensagem ??
                  (git.ambiente.instalando
                    ? "O aplicativo está baixando o Git para usar o controle de versão sem instalação manual."
                    : "O aplicativo não achou o Git e não conseguiu baixá-lo sozinho.")}
              </p>
              {git.ambiente.instalando ? (
                <div
                  className="git-barra-progresso"
                  role="progressbar"
                  aria-valuemin={0}
                  aria-valuemax={100}
                  aria-valuenow={git.ambiente.progresso ?? 0}
                >
                  <span style={{ width: `${git.ambiente.progresso ?? 0}%` }} />
                </div>
              ) : (
                <div className="git-vazio-acoes">
                  <button
                    type="button"
                    className="botao botao-primario"
                    onClick={() => void instalarGitSeAusente()}
                  >
                    Baixar o Git agora
                  </button>
                  <a
                    className="botao"
                    href="https://git-scm.com/download/win"
                    target="_blank"
                    rel="noreferrer"
                  >
                    Site do Git
                  </a>
                </div>
              )}
            </div>
          </div>
        </div>
        {modalAdicionar}
      </div>
    );
  }

  // Estado: Sem repositório cadastrado
  if (!repoAtivo) {
    return (
      <div className="git-tela">
        <header className="git-cabecalho">
          <div className="git-cabecalho-info">
            <h1 className="git-cabecalho-titulo">Controle de versão</h1>
          </div>
        </header>
        <div className="git-corpo-dividido">
          <div className="git-corpo-principal">
            <div className="git-vazio">
              <GitBranch size={28} strokeWidth={1.75} aria-hidden />
              <h3>Nenhum repositório cadastrado</h3>
              <p>
                Adicione o seu cofre ou outras pastas do computador para acompanhar alterações, criar commits e ligar o sync automático.
              </p>
              <button
                type="button"
                className="botao botao-primario"
                onClick={() => definirModalAdicionarGit(true)}
              >
                <Plus size={14} strokeWidth={1.75} aria-hidden />
                Adicionar repositório
              </button>
            </div>
          </div>
        </div>
        {modalAdicionar}
      </div>
    );
  }

  // Subvisões delegadas (cada componente renderiza seu próprio ScreenHeader 56px + corpo)
  if (git.subvisao !== "controle") {
    return (
      <div className="git-tela">
        {git.subvisao === "historico" && <HistoricoGit repo={repoAtivo} />}
        {git.subvisao === "diff" && <DiffGit repo={repoAtivo} />}
        {git.subvisao === "gerenciar" && <GerenciarGit repo={repoAtivo} />}
        {git.subvisao === "config" && <ConfigRepositorio repo={repoAtivo} />}
        {git.subvisao === "sync" && <PainelSync repo={repoAtivo} />}
        {modalAdicionar}
      </div>
    );
  }

  const branchAtual = st?.branch ?? repoAtivo.branch;
  const ahead = st?.ahead ?? 0;
  const behind = st?.behind ?? 0;
  const syncTexto =
    repoAtivo.sync.pausado_por === "conflito"
      ? "Sync pausado (conflito)"
      : repoAtivo.sync.ativo
        ? `Sync ${repoAtivo.sync.minutos} min`
        : "Sync desligado";

  return (
    <div className="git-tela">
      {/* ScreenHeader (Zona 5) */}
      <header className="git-cabecalho">
        <div className="git-cabecalho-info">
          <h1 className="git-cabecalho-titulo">Controle de versão</h1>
          <span className="git-cabecalho-meta">
            {repoAtivo.nome} · <span className="git-mono">{branchAtual}</span> · ↑ {ahead} ↓ {behind} · {syncTexto}
          </span>
        </div>

        <div className="git-acoes-cab">
          <button
            type="button"
            className="botao"
            title="Trazer alterações do remoto (pull)"
            disabled={puxando}
            onClick={() => void fazerPull()}
          >
            <ArrowDown size={14} strokeWidth={1.75} aria-hidden />
            {puxando ? "Trazendo..." : "Trazer"}
            {behind > 0 ? ` (${behind})` : ""}
          </button>
          <button
            type="button"
            className="botao"
            title="Enviar commits locais para o remoto (push)"
            disabled={enviando}
            onClick={() => void fazerPush(false)}
          >
            <ArrowUp size={14} strokeWidth={1.75} aria-hidden />
            {enviando ? "Enviando..." : "Enviar"}
            {ahead > 0 ? ` (${ahead})` : ""}
          </button>
        </div>
      </header>

      {/* Corpo + Prévia de Diff (Zona 7) */}
      <div className="git-corpo-dividido">
        <div className="git-corpo-principal">
          <div className="git-coluna-leitura">
            {git.erroStatus && (
              <div className="git-aviso git-aviso-erro" role="alert">
                <AlertCircle size={15} strokeWidth={1.75} aria-hidden />
                <span>{git.erroStatus}</span>
              </div>
            )}

            {erroAcao && (
              <div className="git-aviso git-aviso-erro" role="alert">
                <AlertCircle size={15} strokeWidth={1.75} aria-hidden />
                <div style={{ flex: 1, display: "flex", flexDirection: "column", gap: "var(--space-2)" }}>
                  <span>{erroAcao}</span>
                  {precisaUpstream && (
                    <div>
                      <button
                        type="button"
                        className="botao botao-primario"
                        disabled={enviando}
                        onClick={() => void fazerPush(true)}
                      >
                        Enviar e criar vínculo (upstream)
                      </button>
                    </div>
                  )}
                </div>
              </div>
            )}

            {temConflito && (
              <div className="git-aviso git-aviso-erro">
                <AlertTriangle size={16} strokeWidth={1.75} aria-hidden />
                <div>
                  <strong>{st!.em_conflito.length} arquivo(s) em conflito</strong>
                  <div className="git-campo-ajuda">
                    Resolva os marcadores de conflito nos arquivos listados em Em conflito no painel esquerdo e prepare-os antes de commitar.
                  </div>
                </div>
              </div>
            )}

            {st?.tem_protegidos_pendentes && (
              <div className="git-aviso git-aviso-alerta">
                <Lock size={15} strokeWidth={1.75} aria-hidden />
                <span>
                  Há arquivo(s) de credencial entre as alterações. Eles ficam marcados com cadeado e fora de "Preparar tudo" por segurança.
                </span>
              </div>
            )}

            {st?.limitacao_pasta && (
              <div className="git-aviso git-aviso-info">
                <span>
                  Limitado à pasta <strong className="git-mono">{st.limitacao_pasta}</strong> para status, stage e descarte. Pull e push continuam no repositório inteiro.
                </span>
              </div>
            )}

            {git.carregandoStatus && !st ? (
              <div className="git-cartao">
                <div className="git-esqueleto" />
                <div className="git-esqueleto" />
              </div>
            ) : st && st.limpo ? (
              <div className="git-cartao">
                <div className="git-vazio" style={{ padding: "var(--space-6) var(--space-4)" }}>
                  <CheckCircle2 size={24} strokeWidth={1.75} aria-hidden />
                  <h3>Nada para commitar</h3>
                  <p>
                    A branch <span className="git-mono">{branchAtual}</span> está limpa.
                    {ahead > 0 ? ` Você tem ${ahead} commit(s) aguardando envio (push).` : ""}
                  </p>
                </div>
              </div>
            ) : (
              <section className="git-cartao">
                <h2 className="git-cartao-titulo">Criar commit</h2>
                <div className="git-campo">
                  <label htmlFor="git-msg-commit">Mensagem do commit</label>
                  <textarea
                    id="git-msg-commit"
                    placeholder={repoAtivo.modelo_mensagem}
                    value={mensagem}
                    onChange={(e) => setMensagem(e.target.value)}
                    onKeyDown={aoTeclarMensagem}
                  />
                  <span className="git-campo-ajuda">
                    Se deixar vazio, usa o modelo do repositório. Atalho: Ctrl+Enter.
                  </span>
                </div>

                <div className="git-campo-ajuda">
                  {totalPreparados > 0
                    ? `${totalPreparados} arquivo(s) preparado(s) para este commit.`
                    : repoAtivo.preparar_tudo_se_vazio
                      ? `Nada em Preparados: ao commitar, ${totalAlteracoes} alteração(ões) não sensíveis serão preparadas automaticamente.`
                      : "Prepare ao menos um arquivo no painel esquerdo para habilitar o commit."}
                </div>

                <div className="git-acoes-cab">
                  <button
                    type="button"
                    className="botao botao-primario"
                    disabled={!podeCommitar}
                    title="Criar commit (Ctrl+Enter)"
                    onClick={() => void fazerCommit(false)}
                  >
                    {commitando
                      ? "Criando commit..."
                      : estadoBotaoCommit === "ok"
                        ? "Commit criado"
                        : "Commit"}
                  </button>
                  <button
                    type="button"
                    className="botao"
                    disabled={!podeCommitar || sincronizando}
                    onClick={() => void fazerCommit(true)}
                  >
                    {sincronizando ? "Sincronizando..." : "Commit e sincronizar"}
                  </button>
                </div>
              </section>
            )}

            {/* Card compacto: Preparados para este commit */}
            {st && st.preparados.length > 0 && (
              <section className="git-cartao">
                <div className="git-seletor-linha" style={{ justifyContent: "space-between" }}>
                  <h2 className="git-cartao-titulo">
                    Preparados para este commit
                    <span className="git-contagem">{st.preparados.length}</span>
                  </h2>
                </div>
                <div className="git-lista-arquivos-commit">
                  {st.preparados.map((item) => {
                    const ativo =
                      git.arquivoSelecionado?.caminho === item.caminho &&
                      git.arquivoSelecionado?.staged;
                    return (
                      <button
                        key={`prep-${item.caminho}`}
                        type="button"
                        className={`git-linha-arquivo${ativo ? " git-linha-arquivo-ativa" : ""}`}
                        onClick={() => selecionarArquivoGit({ caminho: item.caminho, staged: true })}
                      >
                        <span className={classeLetra(item.codigo)}>{item.codigo}</span>
                        <span className="git-linha-nome">{item.caminho}</span>
                        <FileDiff size={13} strokeWidth={1.75} aria-hidden />
                      </button>
                    );
                  })}
                </div>
              </section>
            )}

            {/* Faixa/card enxuto de status do Sync */}
            <section className="git-cartao">
              <div className="git-seletor-linha" style={{ justifyContent: "space-between", flexWrap: "wrap" }}>
                <div>
                  <h2 className="git-cartao-titulo">
                    Sync automático{" "}
                    <span
                      className={
                        repoAtivo.sync.pausado_por === "conflito"
                          ? "git-selo git-selo-erro"
                          : repoAtivo.sync.ativo
                            ? "git-selo git-selo-ok"
                            : "git-selo"
                      }
                    >
                      {repoAtivo.sync.pausado_por === "conflito"
                        ? "Pausado por conflito"
                        : repoAtivo.sync.ativo
                          ? "Ativo"
                          : "Desligado"}
                    </span>
                  </h2>
                  <p className="git-cartao-desc">
                    {repoAtivo.sync.ativo
                      ? repoAtivo.sync.modo === "intervalo"
                        ? `A cada ${repoAtivo.sync.minutos} minuto(s) · Estratégia ${repoAtivo.estrategia_pull}.`
                        : `${repoAtivo.sync.minutos} minuto(s) após editar · Estratégia ${repoAtivo.estrategia_pull}.`
                      : "Ligue o sync automático para salvar e enviar alterações periodicamente."}
                  </p>
                </div>
                <button
                  type="button"
                  className="botao git-btn-compacto"
                  onClick={() => definirSubvisaoGit("sync")}
                >
                  Gerenciar sync
                </button>
              </div>
            </section>
          </div>
        </div>

        {/* Zona 7: prévia rápida do diff do arquivo selecionado (320px) */}
        {git.arquivoSelecionado && (
          <aside className="git-previa-diff" aria-label="Prévia do diff">
            <div className="git-previa-diff-cab">
              <span title={git.arquivoSelecionado.caminho}>
                {git.arquivoSelecionado.caminho} ({git.arquivoSelecionado.staged ? "preparado" : "alteração"})
              </span>
              <button
                type="button"
                className="git-btn-icone"
                aria-label="Fechar prévia do diff"
                onClick={() => selecionarArquivoGit(null)}
              >
                <X size={14} strokeWidth={1.75} aria-hidden />
              </button>
            </div>
            <pre className="git-previa-diff-conteudo">
              {carregandoDiff
                ? "Carregando prévia..."
                : previaDiff
                  ? previaDiff.diff.split("\n").map((linha, idx) => {
                      const ehAdd = linha.startsWith("+") && !linha.startsWith("+++");
                      const ehDel = linha.startsWith("-") && !linha.startsWith("---");
                      const ehHunk = linha.startsWith("@@");
                      const cls = ehAdd
                        ? "git-diff-add"
                        : ehDel
                          ? "git-diff-del"
                          : ehHunk
                            ? "git-diff-hunk"
                            : undefined;
                      return (
                        <div key={idx} className={cls}>
                          {ehAdd || ehDel ? (
                            <>
                              <span className="git-diff-sinal">{linha[0]}</span>
                              {linha.slice(1)}
                            </>
                          ) : (
                            linha || " "
                          )}
                        </div>
                      );
                    })
                  : "Sem diferenças para exibir."}
            </pre>
            <div className="git-previa-diff-rodape">
              <button
                type="button"
                className="botao git-btn-compacto"
                onClick={() =>
                  abrirDiffGit({
                    caminho: git.arquivoSelecionado!.caminho,
                    modo: git.arquivoSelecionado!.staged ? "staged" : "worktree",
                  })
                }
              >
                <FileDiff size={13} strokeWidth={1.75} aria-hidden />
                Abrir diff completo
              </button>
            </div>
          </aside>
        )}
      </div>

      {modalAdicionar}
    </div>
  );
}
