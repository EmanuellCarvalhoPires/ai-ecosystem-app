import { useCallback, useEffect, useState } from "react";
import { AlertTriangle, Globe, Pencil, Plus, RefreshCw, Trash2, X } from "lucide-react";
import type { RemotoGerenciarUi, RepositorioCadastrado } from "../apiGit";
import {
  adicionarRemotoGit,
  editarRemotoGit,
  listarRemotosGit,
  removerRemotoGit,
} from "../estadoGit";
import { Modal } from "../../componentes/Modal";
import { mensagemDeErro } from "../../transporte/ipc";

export function SecaoRemotos({
  repo,
  aoMudarRemotos,
  aoErro,
}: {
  repo: RepositorioCadastrado;
  aoMudarRemotos: () => void;
  aoErro: (mensagem: string | null) => void;
}) {
  const [remotos, setRemotos] = useState<RemotoGerenciarUi[]>([]);
  const [carregandoRemotos, setCarregandoRemotos] = useState(false);
  const [novoRemotoNome, setNovoRemotoNome] = useState("");
  const [novoRemotoUrl, setNovoRemotoUrl] = useState("");
  const [editandoRemoto, setEditandoRemoto] = useState<{ nome: string; url: string } | null>(null);
  const [modalRemoverRemoto, setModalRemoverRemoto] = useState<RemotoGerenciarUi | null>(null);

  const carregarRemotos = useCallback(async () => {
    setCarregandoRemotos(true);
    try {
      const res = await listarRemotosGit(repo.id);
      setRemotos(res);
    } catch (e) {
      aoErro(mensagemDeErro(e));
    } finally {
      setCarregandoRemotos(false);
    }
  }, [repo.id, aoErro]);

  useEffect(() => {
    void carregarRemotos();
  }, [carregarRemotos]);

  async function adicionarRemoto() {
    if (!novoRemotoNome.trim() || !novoRemotoUrl.trim()) return;
    aoErro(null);
    try {
      await adicionarRemotoGit(repo.id, novoRemotoNome.trim(), novoRemotoUrl.trim());
      setNovoRemotoNome("");
      setNovoRemotoUrl("");
      await carregarRemotos();
      aoMudarRemotos();
    } catch (e) {
      aoErro(mensagemDeErro(e));
    }
  }

  async function salvarEdicaoRemoto() {
    if (!editandoRemoto || !editandoRemoto.url.trim()) return;
    aoErro(null);
    try {
      await editarRemotoGit(repo.id, editandoRemoto.nome, editandoRemoto.url.trim());
      setEditandoRemoto(null);
      await carregarRemotos();
      aoMudarRemotos();
    } catch (e) {
      aoErro(mensagemDeErro(e));
    }
  }

  async function confirmarRemoverRemoto() {
    if (!modalRemoverRemoto) return;
    aoErro(null);
    try {
      await removerRemotoGit(repo.id, modalRemoverRemoto.nome);
      setModalRemoverRemoto(null);
      await carregarRemotos();
      aoMudarRemotos();
    } catch (e) {
      aoErro(mensagemDeErro(e));
    }
  }

  return (
    <>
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
    </>
  );
}
