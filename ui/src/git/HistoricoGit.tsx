import { useEffect, useState } from "react";
import {
  Check,
  Copy,
  FileDiff,
  GitCommitHorizontal,
  GitMerge,
  RotateCcw,
  Tag,
} from "lucide-react";
import {
  gitCommitArquivosUi,
  gitReverterCommitUi,
  type ArquivoCommitUi,
  type CommitHistoricoUi,
  type RepositorioCadastrado,
} from "./apiGit";
import {
  abrirDiffGit,
  recarregarHistoricoGit,
  recarregarStatusGit,
  useEstadoGit,
} from "./estadoGit";
import { Modal } from "../componentes/Modal";
import { avisar } from "../telas/comum/avisos";

function formatarDataCompleta(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleString("pt-BR");
}

function classeLetraStatus(status: string): string {
  if (status === "A") return "git-letra-estado git-letra-A";
  if (status === "D") return "git-letra-estado git-letra-D";
  if (status === "R" || status === "C") return "git-letra-estado git-letra-R";
  return "git-letra-estado git-letra-M";
}

export function HistoricoGit({ repo }: { repo: RepositorioCadastrado }) {
  const git = useEstadoGit();
  const selecionado = git.commitSelecionado;
  const [arquivos, setArquivos] = useState<ArquivoCommitUi[]>([]);
  const [carregandoArquivos, setCarregandoArquivos] = useState(false);
  const [copiadoHash, setCopiadoHash] = useState(false);
  const [revertendo, setRevertendo] = useState<CommitHistoricoUi | null>(null);
  const [executandoRevert, setExecutandoRevert] = useState(false);

  // Carrega arquivos alterados do commit selecionado na Zona 3c.
  useEffect(() => {
    if (!selecionado) {
      setArquivos([]);
      return;
    }
    let cancelado = false;
    setCarregandoArquivos(true);
    void gitCommitArquivosUi(repo.id, selecionado.hash)
      .then((lista) => {
        if (!cancelado) setArquivos(lista);
      })
      .catch(() => {
        if (!cancelado) setArquivos([]);
      })
      .finally(() => {
        if (!cancelado) setCarregandoArquivos(false);
      });
    return () => {
      cancelado = true;
    };
  }, [repo.id, selecionado?.hash]);

  async function copiarHash(hash: string) {
    try {
      await navigator.clipboard.writeText(hash);
      setCopiadoHash(true);
      avisar(`Hash ${hash.slice(0, 7)} copiado.`, { tipo: "info" });
      window.setTimeout(() => setCopiadoHash(false), 1600);
    } catch {
      avisar("Não foi possível copiar o hash.", { tipo: "erro" });
    }
  }

  async function confirmarReverter() {
    if (!revertendo) return;
    setExecutandoRevert(true);
    try {
      const res = await gitReverterCommitUi(repo.id, revertendo.hash);
      avisar(`Commit revertido com sucesso (${res.novo_hash_curto}).`, { tipo: "sucesso" });
      setRevertendo(null);
      recarregarHistoricoGit();
      await recarregarStatusGit(repo.id);
    } catch (e) {
      avisar(typeof e === "string" ? e : "Falha ao reverter o commit.", { tipo: "erro" });
    } finally {
      setExecutandoRevert(false);
    }
  }

  const totalAdd = arquivos.reduce((s, a) => s + (a.adicionadas ?? 0), 0);
  const totalDel = arquivos.reduce((s, a) => s + (a.removidas ?? 0), 0);
  const ehMerge = (selecionado?.pais.length ?? 0) > 1;

  return (
    <div className="git-tela">
      <header className="git-cabecalho">
        <div className="git-cabecalho-info">
          <h2 className="git-cabecalho-titulo">Histórico</h2>
          <span className="git-cabecalho-meta">
            {`${repo.nome} · ${repo.branch}${selecionado ? ` · ${selecionado.hash_curto}` : ""}`}
          </span>
        </div>
        <div className="git-acoes-cab">
          <button
            type="button"
            className="botao"
            disabled={!selecionado}
            onClick={() => selecionado && void copiarHash(selecionado.hash)}
          >
            {copiadoHash ? (
              <Check size={14} strokeWidth={1.75} aria-hidden />
            ) : (
              <Copy size={14} strokeWidth={1.75} aria-hidden />
            )}
            {copiadoHash ? "Copiado" : "Copiar hash"}
          </button>
          <button
            type="button"
            className="botao"
            disabled={!selecionado || ehMerge}
            title={
              !selecionado
                ? "Selecione um commit no painel esquerdo"
                : ehMerge
                  ? "Reverter commit de merge não está disponível por botão."
                  : "Cria um novo commit desfazendo as mudanças deste commit"
            }
            onClick={() => selecionado && setRevertendo(selecionado)}
          >
            <RotateCcw size={14} strokeWidth={1.75} aria-hidden />
            Reverter commit
          </button>
        </div>
      </header>

      <div className="git-corpo-principal">
        <div className="git-coluna-leitura">
          {!selecionado ? (
            <div className="git-vazio">
              <GitCommitHorizontal size={28} strokeWidth={1.75} aria-hidden />
              <h3>Nenhum commit selecionado</h3>
              <p>Escolha um commit no painel esquerdo para ver os detalhes e os arquivos alterados.</p>
            </div>
          ) : (
            <>
              <section className="git-cartao">
                <div>
                  <h3 className="git-cartao-titulo" style={{ fontSize: "16px" }}>
                    {selecionado.assunto || "(sem mensagem)"}
                  </h3>
                  {selecionado.corpo && <p className="git-commit-corpo">{selecionado.corpo}</p>}
                </div>

                {selecionado.refs.length > 0 && (
                  <div className="git-commit-refs">
                    {selecionado.refs.map((r) => (
                      <span key={r} className="git-etiqueta-ref">
                        <Tag size={10} strokeWidth={1.75} aria-hidden />
                        {r}
                      </span>
                    ))}
                  </div>
                )}

                <div className="git-commit-metadados-grade">
                  <div>
                    <span className="git-meta-rotulo">Autor</span>
                    <span>{selecionado.autor}</span>
                  </div>
                  <div>
                    <span className="git-meta-rotulo">Data</span>
                    <span>{formatarDataCompleta(selecionado.data)}</span>
                  </div>
                  <div>
                    <span className="git-meta-rotulo">Código (hash)</span>
                    <span className="git-mono">{selecionado.hash}</span>
                  </div>
                  {selecionado.pais.length > 0 && (
                    <div>
                      <span className="git-meta-rotulo">Veio de (pai)</span>
                      <span className="git-mono">
                        {selecionado.pais.map((p) => p.slice(0, 7)).join(", ")}
                      </span>
                    </div>
                  )}
                </div>

                {ehMerge && (
                  <div className="git-aviso git-aviso-info">
                    <GitMerge size={14} strokeWidth={1.75} aria-hidden />
                    <span>
                      Commit de merge com {selecionado.pais.length} pais. Os arquivos abaixo mostram as diferenças em relação ao primeiro pai ({selecionado.pais[0].slice(0, 7)}).
                    </span>
                  </div>
                )}
              </section>

              <section className="git-cartao">
                <div className="git-seletor-linha" style={{ justifyContent: "space-between" }}>
                  <h3 className="git-cartao-titulo">
                    Arquivos alterados ({arquivos.length})
                  </h3>
                  <span
                    className="git-mono"
                    style={{ fontSize: "12px", fontVariantNumeric: "tabular-nums" }}
                  >
                    <span className="git-letra-A">+{totalAdd}</span>{" "}
                    <span className="git-letra-D">−{totalDel}</span>
                  </span>
                </div>

                {carregandoArquivos ? (
                  <div className="git-esqueleto" />
                ) : arquivos.length === 0 ? (
                  <p className="git-campo-ajuda">Nenhum arquivo alterado neste commit.</p>
                ) : (
                  <div className="git-lista-arquivos-commit">
                    {arquivos.map((arq) => (
                      <button
                        key={`${arq.status}-${arq.caminho}`}
                        type="button"
                        className="git-linha-arquivo"
                        onClick={() => {
                          const pai = selecionado.pais[0] ?? `${selecionado.hash}~1`;
                          abrirDiffGit({
                            caminho: arq.caminho,
                            modo: "entre_commits",
                            base: pai,
                            head: selecionado.hash,
                          });
                        }}
                      >
                        <span className={classeLetraStatus(arq.status)}>{arq.status}</span>
                        <span className="git-linha-nome">
                          {arq.origem ? `${arq.origem} → ${arq.caminho}` : arq.caminho}
                        </span>
                        <span
                          className="git-mono"
                          style={{ fontSize: "11px", fontVariantNumeric: "tabular-nums" }}
                        >
                          {arq.binario ? (
                            "binário"
                          ) : (
                            <>
                              <span className="git-letra-A">+{arq.adicionadas ?? 0}</span>{" "}
                              <span className="git-letra-D">−{arq.removidas ?? 0}</span>
                            </>
                          )}
                        </span>
                        <FileDiff size={13} strokeWidth={1.75} aria-hidden />
                      </button>
                    ))}
                  </div>
                )}
              </section>
            </>
          )}
        </div>
      </div>

      {revertendo && (
        <Modal
          rotulo="Reverter este commit"
          papel="alertdialog"
          classeModal="git-modal"
          aoFechar={() => {
            if (!executandoRevert) setRevertendo(null);
          }}
        >
          <p className="descricao">
            Reverter o commit <strong className="git-mono">{revertendo.hash_curto}</strong> ({revertendo.assunto})?
            Isso cria um <strong>commit novo</strong> desfazendo as alterações dele — nada é apagado do histórico.
          </p>
          <div className="linha-botoes">
            <button
              type="button"
              className="botao"
              disabled={executandoRevert}
              onClick={() => setRevertendo(null)}
            >
              Cancelar
            </button>
            <button
              type="button"
              className="botao botao-primario"
              disabled={executandoRevert}
              onClick={() => void confirmarReverter()}
            >
              {executandoRevert ? "Revertendo..." : "Criar commit de reversão"}
            </button>
          </div>
        </Modal>
      )}
    </div>
  );
}
