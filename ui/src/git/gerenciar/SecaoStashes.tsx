import { useCallback, useEffect, useState } from "react";
import {
  AlertTriangle,
  Archive,
  ChevronDown,
  ChevronRight,
  FileCode2,
  RefreshCw,
  Trash2,
  X,
} from "lucide-react";
import type { ItemStashUi, ListaStashesUi, RepositorioCadastrado } from "../apiGit";
import { aplicarStashGit, descartarStashGit, listarStashesGit } from "../estadoGit";
import { formatarDataCurta } from "../formatosGit";
import { Modal } from "../../componentes/Modal";
import { mensagemDeErro } from "../../transporte/ipc";

export function SecaoStashes({
  repo,
  aoErro,
}: {
  repo: RepositorioCadastrado;
  aoErro: (mensagem: string | null) => void;
}) {
  const [stashes, setStashes] = useState<ListaStashesUi | null>(null);
  const [carregandoStashes, setCarregandoStashes] = useState(false);
  const [stashesExpandidos, setStashesExpandidos] = useState<Record<string, boolean>>({});
  const [modalDescartarStash, setModalDescartarStash] = useState<ItemStashUi | null>(null);
  const [executandoStash, setExecutandoStash] = useState<string | null>(null);

  const carregarStashes = useCallback(async () => {
    setCarregandoStashes(true);
    try {
      const res = await listarStashesGit(repo.id);
      setStashes(res);
    } catch (e) {
      aoErro(mensagemDeErro(e));
    } finally {
      setCarregandoStashes(false);
    }
  }, [repo.id, aoErro]);

  useEffect(() => {
    void carregarStashes();
  }, [carregarStashes]);

  async function aplicarStash(item: ItemStashUi, remover: boolean) {
    aoErro(null);
    setExecutandoStash(item.referencia);
    try {
      await aplicarStashGit(repo.id, item.referencia, remover);
      await carregarStashes();
    } catch (e) {
      aoErro(mensagemDeErro(e));
    } finally {
      setExecutandoStash(null);
    }
  }

  async function confirmarDescartarStash() {
    if (!modalDescartarStash) return;
    aoErro(null);
    setExecutandoStash(modalDescartarStash.referencia);
    try {
      await descartarStashGit(repo.id, modalDescartarStash.referencia);
      setModalDescartarStash(null);
      await carregarStashes();
    } catch (e) {
      aoErro(mensagemDeErro(e));
    } finally {
      setExecutandoStash(null);
    }
  }

  return (
    <>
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
                          {s.data_iso ? ` · ${formatarDataCurta(s.data_iso, { comHora: true })}` : ""}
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
    </>
  );
}
