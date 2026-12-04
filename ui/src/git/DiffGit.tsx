import { useEffect, useMemo, useRef, useState } from "react";
import {
  ArrowDown,
  ArrowLeft,
  ArrowUp,
  Check,
  Columns2,
  FileDiff,
  Lock,
  Minus,
  Plus,
  RotateCcw,
  Rows2,
} from "lucide-react";
import {
  gitDiffCompletoUi,
  gitPreparar,
  gitTrecho,
  type DiffCompletoUi,
  type LinhaDiff,
  type ModoDiffUi,
  type RepositorioCadastrado,
  type TrechoDiff,
} from "./apiGit";
import { abrirDiffGit, definirSubvisaoGit, recarregarStatusGit, useEstadoGit } from "./estadoGit";
import { Modal } from "../componentes/Modal";
import { avisar } from "../telas/comum/avisos";

interface ParLadoALado {
  esquerda: LinhaDiff | null;
  direita: LinhaDiff | null;
}

/** Alinha linhas removidas e adicionadas em pares lado a lado para um trecho (hunk). */
function parearLadoALado(linhas: LinhaDiff[]): ParLadoALado[] {
  const pares: ParLadoALado[] = [];
  let i = 0;
  while (i < linhas.length) {
    const l = linhas[i];
    if (l.tipo === "contexto" || l.tipo === "info") {
      pares.push({ esquerda: l, direita: l });
      i++;
      continue;
    }
    const removidas: LinhaDiff[] = [];
    const adicionadas: LinhaDiff[] = [];
    while (i < linhas.length && linhas[i].tipo === "removida") {
      removidas.push(linhas[i]);
      i++;
    }
    while (i < linhas.length && linhas[i].tipo === "adicionada") {
      adicionadas.push(linhas[i]);
      i++;
    }
    const max = Math.max(removidas.length, adicionadas.length);
    for (let k = 0; k < max; k++) {
      pares.push({
        esquerda: removidas[k] ?? null,
        direita: adicionadas[k] ?? null,
      });
    }
  }
  return pares;
}

export function DiffGit({ repo }: { repo: RepositorioCadastrado }) {
  const git = useEstadoGit();
  const alvo = git.alvoDiff;
  const [layout, setLayout] = useState<"lado" | "unificado">("lado");
  const [ignorarEspacos, setIgnorarEspacos] = useState(false);
  const [dados, setDados] = useState<DiffCompletoUi | null>(null);
  const [carregando, setCarregando] = useState(false);
  const [erro, setErro] = useState<string | null>(null);
  const [ocupado, setOcupado] = useState(false);
  const [desfazendoTrecho, setDesfazendoTrecho] = useState<TrechoDiff | null>(null);
  const [trechoFocado, setTrechoFocado] = useState(0);
  const refsTrechos = useRef<Array<HTMLElement | null>>([]);

  useEffect(() => {
    if (!alvo) {
      setDados(null);
      return;
    }
    let cancelado = false;
    setCarregando(true);
    setErro(null);
    void gitDiffCompletoUi(repo.id, alvo.caminho, alvo.modo, {
      base: alvo.base,
      head: alvo.head,
      ignorarEspacos,
    })
      .then((res) => {
        if (!cancelado) {
          setDados(res);
          setTrechoFocado(0);
        }
      })
      .catch((e) => {
        if (!cancelado) {
          setErro(typeof e === "string" ? e : "Não foi possível carregar o diff.");
        }
      })
      .finally(() => {
        if (!cancelado) setCarregando(false);
      });
    return () => {
      cancelado = true;
    };
  }, [repo.id, alvo?.caminho, alvo?.modo, alvo?.base, alvo?.head, ignorarEspacos, git.status]);

  // Atalhos Alt+↓ / Alt+↑ para navegar entre trechos.
  useEffect(() => {
    function aoTeclar(ev: KeyboardEvent) {
      if (!ev.altKey || !dados || dados.trechos.length === 0) return;
      if (ev.key === "ArrowDown") {
        ev.preventDefault();
        const prox = (trechoFocado + 1) % dados.trechos.length;
        setTrechoFocado(prox);
        refsTrechos.current[prox]?.scrollIntoView({ behavior: "smooth", block: "nearest" });
      } else if (ev.key === "ArrowUp") {
        ev.preventDefault();
        const ant = (trechoFocado - 1 + dados.trechos.length) % dados.trechos.length;
        setTrechoFocado(ant);
        refsTrechos.current[ant]?.scrollIntoView({ behavior: "smooth", block: "nearest" });
      }
    }
    window.addEventListener("keydown", aoTeclar);
    return () => window.removeEventListener("keydown", aoTeclar);
  }, [dados, trechoFocado]);

  const paresPorTrecho = useMemo(
    () => (dados?.trechos ?? []).map((t) => parearLadoALado(t.linhas)),
    [dados?.trechos],
  );

  async function executarAcaoTrecho(trecho: TrechoDiff, acao: "preparar" | "despreparar" | "desfazer") {
    setOcupado(true);
    try {
      await gitTrecho(repo.id, trecho.patch, acao);
      const msg =
        acao === "preparar"
          ? "Trecho preparado (stage)."
          : acao === "despreparar"
            ? "Trecho removido dos preparados."
            : "Trecho desfeito na cópia de trabalho.";
      avisar(msg, { tipo: "sucesso" });
      setDesfazendoTrecho(null);
      await recarregarStatusGit(repo.id);
    } catch (e) {
      avisar(typeof e === "string" ? e : "Falha ao aplicar ação no trecho.", { tipo: "erro" });
    } finally {
      setOcupado(false);
    }
  }

  async function prepararArquivoInteiro() {
    if (!alvo) return;
    setOcupado(true);
    try {
      await gitPreparar(repo.id, [alvo.caminho], false, false);
      avisar(`Arquivo ${alvo.caminho} preparado.`, { tipo: "sucesso" });
      await recarregarStatusGit(repo.id);
    } catch (e) {
      avisar(typeof e === "string" ? e : "Falha ao preparar o arquivo.", { tipo: "erro" });
    } finally {
      setOcupado(false);
    }
  }

  function irParaTrecho(delta: 1 | -1) {
    if (!dados || dados.trechos.length === 0) return;
    const prox = (trechoFocado + delta + dados.trechos.length) % dados.trechos.length;
    setTrechoFocado(prox);
    refsTrechos.current[prox]?.scrollIntoView({ behavior: "smooth", block: "nearest" });
  }

  if (!alvo) {
    return (
      <div className="git-diff-tela">
        <header className="git-cabecalho">
          <div style={{ display: "flex", alignItems: "center", gap: "var(--space-2)", minWidth: 0 }}>
            <button
              type="button"
              className="git-btn-icone"
              title="Voltar para Controle de versão"
              aria-label="Voltar para Controle de versão"
              onClick={() => definirSubvisaoGit("controle")}
            >
              <ArrowLeft size={15} strokeWidth={1.75} aria-hidden />
            </button>
            <div className="git-cabecalho-info">
              <h2 className="git-cabecalho-titulo">Diff</h2>
              <span className="git-cabecalho-meta">{`${repo.nome} · ${repo.branch}`}</span>
            </div>
          </div>
        </header>
        <div className="git-diff-corpo">
          <div className="git-vazio">
            <FileDiff size={28} strokeWidth={1.75} aria-hidden />
            <h3>Nenhum arquivo selecionado</h3>
            <p>
              Escolha um arquivo alterado no painel esquerdo ou um arquivo de um commit na aba Histórico para ver o diff lado a lado.
            </p>
          </div>
        </div>
      </div>
    );
  }

  const podeEditarTrecho = alvo.modo === "worktree" || alvo.modo === "staged";
  const rotuloModo =
    alvo.modo === "worktree"
      ? "Cópia de trabalho"
      : alvo.modo === "staged"
        ? "Preparados"
        : "Entre commits";

  return (
    <div className="git-diff-tela">
      {/* Cabeçalho do diff (Zona 5, 56px) */}
      <header className="git-cabecalho">
        <div style={{ display: "flex", alignItems: "center", gap: "var(--space-2)", minWidth: 0 }}>
          <button
            type="button"
            className="git-btn-icone"
            title="Voltar para Controle de versão"
            aria-label="Voltar para Controle de versão"
            onClick={() => definirSubvisaoGit("controle")}
          >
            <ArrowLeft size={15} strokeWidth={1.75} aria-hidden />
          </button>
          <div className="git-cabecalho-info">
            <div style={{ display: "flex", alignItems: "center", gap: "var(--space-2)", minWidth: 0 }}>
              <h2 className="git-cabecalho-titulo git-mono" title={alvo.caminho}>
                {alvo.caminho}
              </h2>
              {dados?.protegido && (
                <span className="git-selo git-selo-alerta">
                  <Lock size={11} strokeWidth={1.75} aria-hidden /> Credencial
                </span>
              )}
              {dados?.eh_novo && <span className="git-selo git-selo-ok">Novo</span>}
              {dados?.eh_apagado && <span className="git-selo git-selo-erro">Apagado</span>}
            </div>
            <span className="git-cabecalho-meta">
              {rotuloModo}
              {alvo.modo === "entre_commits"
                ? ` · ${dados?.rotulo_antes ?? alvo.base} → ${dados?.rotulo_depois ?? alvo.head}`
                : ""}
            </span>
          </div>
        </div>

        <div className="git-acoes-cab">
          {alvo.modo !== "entre_commits" && (
            <select
              className="git-seletor-mini"
              aria-label="O que comparar"
              value={alvo.modo}
              onChange={(e) =>
                abrirDiffGit({
                  caminho: alvo.caminho,
                  modo: e.target.value as ModoDiffUi,
                })
              }
            >
              <option value="worktree">Cópia de trabalho</option>
              <option value="staged">Preparados</option>
            </select>
          )}

          <div className="git-abas-seg" role="group" aria-label="Formato do diff">
            <button
              type="button"
              className={`git-aba-seg${layout === "lado" ? " git-aba-seg-ativa" : ""}`}
              onClick={() => setLayout("lado")}
              title="Diff lado a lado"
            >
              <Columns2 size={13} strokeWidth={1.75} aria-hidden /> Lado a lado
            </button>
            <button
              type="button"
              className={`git-aba-seg${layout === "unificado" ? " git-aba-seg-ativa" : ""}`}
              onClick={() => setLayout("unificado")}
              title="Diff unificado"
            >
              <Rows2 size={13} strokeWidth={1.75} aria-hidden /> Unificado
            </button>
          </div>

          <label className="git-check-inline">
            <input
              type="checkbox"
              checked={ignorarEspacos}
              onChange={(e) => setIgnorarEspacos(e.target.checked)}
            />
            Ignorar espaços
          </label>

          {dados && dados.trechos.length > 1 && (
            <div className="git-grupo-botoes">
              <button
                type="button"
                className="git-btn-icone"
                title="Trecho anterior (Alt+↑)"
                onClick={() => irParaTrecho(-1)}
              >
                <ArrowUp size={14} strokeWidth={1.75} aria-hidden />
              </button>
              <button
                type="button"
                className="git-btn-icone"
                title="Próximo trecho (Alt+↓)"
                onClick={() => irParaTrecho(1)}
              >
                <ArrowDown size={14} strokeWidth={1.75} aria-hidden />
              </button>
            </div>
          )}

          {alvo.modo === "worktree" && !dados?.sem_diferencas && (
            <button
              type="button"
              className="botao botao-primario"
              disabled={ocupado || dados?.protegido}
              title={
                dados?.protegido
                  ? "Arquivos de credencial exigem confirmação no painel esquerdo"
                  : "Preparar o arquivo inteiro"
              }
              onClick={() => void prepararArquivoInteiro()}
            >
              <Check size={14} strokeWidth={1.75} aria-hidden />
              Preparar arquivo
            </button>
          )}
        </div>
      </header>

      {alvo.modo === "entre_commits" && (
        <div className="git-aviso git-aviso-info" style={{ margin: "var(--space-2) var(--space-4) 0" }}>
          <span>
            Comparando entre commits ({dados?.rotulo_antes ?? alvo.base} → {dados?.rotulo_depois ?? alvo.head}).
            Preparar e desfazer trecho ficam desabilitados em comparações históricas.
          </span>
        </div>
      )}

      {/* Conteúdo do diff */}
      <div className="git-diff-corpo">
        {carregando ? (
          <div style={{ padding: "var(--space-4)", display: "flex", flexDirection: "column", gap: "var(--space-2)" }}>
            <div className="git-esqueleto" />
            <div className="git-esqueleto" />
            <div className="git-esqueleto" />
          </div>
        ) : erro ? (
          <div className="git-vazio">
            <p>{erro}</p>
          </div>
        ) : !dados || dados.sem_diferencas ? (
          <div className="git-vazio">
            <FileDiff size={24} strokeWidth={1.75} aria-hidden />
            <h3>Sem diferenças</h3>
            <p>Não há alterações neste arquivo para o modo selecionado.</p>
          </div>
        ) : dados.eh_binario ? (
          <div className="git-vazio">
            <FileDiff size={24} strokeWidth={1.75} aria-hidden />
            <h3>Arquivo binário</h3>
            <p>Não é possível exibir diff linha a linha para arquivos binários.</p>
          </div>
        ) : (
          <div className="git-diff-container">
            {layout === "lado" && (
              <div className="git-diff-colunas-cab">
                <span>{dados.rotulo_antes}</span>
                <span>{dados.rotulo_depois}</span>
              </div>
            )}

            {dados.trechos.map((trecho, idx) => (
              <section
                key={trecho.indice}
                ref={(el) => {
                  refsTrechos.current[idx] = el;
                }}
                className="git-hunk-bloco"
              >
                <div className="git-hunk-cab">
                  <span className="git-mono">
                    {trecho.cabecalho}
                  </span>
                  {podeEditarTrecho && (
                    <div className="git-grupo-botoes">
                      {alvo.modo === "worktree" ? (
                        <>
                          <button
                            type="button"
                            className="botao git-btn-compacto"
                            disabled={ocupado}
                            onClick={() => void executarAcaoTrecho(trecho, "preparar")}
                          >
                            <Plus size={13} strokeWidth={1.75} aria-hidden />
                            Preparar trecho
                          </button>
                          <button
                            type="button"
                            className="botao botao-perigo git-btn-compacto"
                            disabled={ocupado}
                            onClick={() => setDesfazendoTrecho(trecho)}
                          >
                            <RotateCcw size={13} strokeWidth={1.75} aria-hidden />
                            Desfazer trecho
                          </button>
                        </>
                      ) : (
                        <button
                          type="button"
                          className="botao git-btn-compacto"
                          disabled={ocupado}
                          onClick={() => void executarAcaoTrecho(trecho, "despreparar")}
                        >
                          <Minus size={13} strokeWidth={1.75} aria-hidden />
                          Despreparar trecho
                        </button>
                      )}
                    </div>
                  )}
                </div>

                {layout === "lado" ? (
                  <div className="git-diff-grade-lado">
                    {(paresPorTrecho[idx] ?? []).map((par, pIdx) => (
                      <div key={pIdx} className="git-diff-par">
                        <div
                          className={`git-diff-celula${
                            par.esquerda?.tipo === "removida"
                              ? " git-diff-del"
                              : !par.esquerda
                                ? " git-diff-vazia"
                                : ""
                          }`}
                        >
                          <span className="git-diff-num">{par.esquerda?.linha_antiga ?? ""}</span>
                          <span className="git-diff-sinal">
                            {par.esquerda?.tipo === "removida" ? "−" : " "}
                          </span>
                          <span className="git-diff-txt">{par.esquerda?.texto ?? ""}</span>
                        </div>
                        <div
                          className={`git-diff-celula${
                            par.direita?.tipo === "adicionada"
                              ? " git-diff-add"
                              : !par.direita
                                ? " git-diff-vazia"
                                : ""
                          }`}
                        >
                          <span className="git-diff-num">{par.direita?.linha_nova ?? ""}</span>
                          <span className="git-diff-sinal">
                            {par.direita?.tipo === "adicionada" ? "+" : " "}
                          </span>
                          <span className="git-diff-txt">{par.direita?.texto ?? ""}</span>
                        </div>
                      </div>
                    ))}
                  </div>
                ) : (
                  <div className="git-diff-unificado">
                    {trecho.linhas.map((l, lIdx) => (
                      <div
                        key={lIdx}
                        className={`git-diff-linha-uni${
                          l.tipo === "adicionada"
                            ? " git-diff-add"
                            : l.tipo === "removida"
                              ? " git-diff-del"
                              : ""
                        }`}
                      >
                        <span className="git-diff-num">{l.linha_antiga ?? ""}</span>
                        <span className="git-diff-num">{l.linha_nova ?? ""}</span>
                        <span className="git-diff-sinal">
                          {l.tipo === "adicionada" ? "+" : l.tipo === "removida" ? "−" : " "}
                        </span>
                        <span className="git-diff-txt">{l.texto}</span>
                      </div>
                    ))}
                  </div>
                )}
              </section>
            ))}
          </div>
        )}
      </div>

      {/* Modal de confirmação de Desfazer trecho */}
      {desfazendoTrecho && (
        <Modal
          rotulo="Desfazer trecho"
          papel="alertdialog"
          classeModal="git-modal"
          aoFechar={() => {
            if (!ocupado) setDesfazendoTrecho(null);
          }}
        >
          <p className="descricao">
            Desfazer apenas este trecho em <strong className="git-mono">{alvo.caminho}</strong>?
            Esta ação reverte estas linhas na cópia de trabalho e não pode ser desfeita pelo Git.
          </p>
          <pre className="git-previa-modal-trecho">
            {desfazendoTrecho.linhas
              .map((l) => `${l.tipo === "adicionada" ? "+" : l.tipo === "removida" ? "-" : " "}${l.texto}`)
              .join("\n")}
          </pre>
          <div className="linha-botoes">
            <button
              type="button"
              className="botao"
              disabled={ocupado}
              onClick={() => setDesfazendoTrecho(null)}
            >
              Cancelar
            </button>
            <button
              type="button"
              className="botao botao-perigo"
              disabled={ocupado}
              onClick={() => void executarAcaoTrecho(desfazendoTrecho, "desfazer")}
            >
              {ocupado ? "Desfazendo..." : "Desfazer trecho"}
            </button>
          </div>
        </Modal>
      )}
    </div>
  );
}
