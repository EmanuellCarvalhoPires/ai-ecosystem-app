import { useState } from "react";
import { AlertTriangle, Trash2, X } from "lucide-react";
import type { RepositorioCadastrado } from "../apiGit";
import { apagarRepositorioGit } from "../estadoGit";
import { Modal } from "../../componentes/Modal";
import { mensagemDeErro } from "../../transporte/ipc";

function nomePastaRepo(repo: RepositorioCadastrado): string {
  const partes = repo.pasta.replace(/\\/g, "/").replace(/\/+$/, "").split("/");
  return partes[partes.length - 1] || repo.nome;
}

export function SecaoZonaPerigo({
  repo,
  aoErro,
}: {
  repo: RepositorioCadastrado;
  aoErro: (mensagem: string | null) => void;
}) {
  const [modalApagarRepo, setModalApagarRepo] = useState(false);
  const [confirmacaoApagarRepo, setConfirmacaoApagarRepo] = useState("");
  const [apagandoRepo, setApagandoRepo] = useState(false);

  const nomeEsperadoApagar = nomePastaRepo(repo);
  const confirmacaoValida =
    confirmacaoApagarRepo.trim() === nomeEsperadoApagar ||
    confirmacaoApagarRepo.trim() === repo.nome.trim();

  async function confirmarApagarRepositorio() {
    if (!confirmacaoValida) return;
    aoErro(null);
    setApagandoRepo(true);
    try {
      await apagarRepositorioGit(repo.id, confirmacaoApagarRepo.trim());
      setModalApagarRepo(false);
      setConfirmacaoApagarRepo("");
    } catch (e) {
      aoErro(mensagemDeErro(e));
    } finally {
      setApagandoRepo(false);
    }
  }

  return (
    <>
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
    </>
  );
}
