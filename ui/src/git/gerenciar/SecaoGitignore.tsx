import { useCallback, useEffect, useState, type MutableRefObject } from "react";
import { Plus } from "lucide-react";
import type { EstadoGitignoreUi, RepositorioCadastrado } from "../apiGit";
import {
  adicionarGitignoreGit,
  lerGitignoreGit,
  salvarGitignoreGit,
} from "../estadoGit";
import { mensagemDeErro } from "../../transporte/ipc";

export function SecaoGitignore({
  repo,
  arquivoAtualRel,
  salvarRef,
  aoMudarEstadoSalvar,
  aoErro,
}: {
  repo: RepositorioCadastrado;
  arquivoAtualRel: string | null;
  salvarRef: MutableRefObject<(() => Promise<void>) | null>;
  aoMudarEstadoSalvar: (estado: { sujo: boolean; salvando: boolean }) => void;
  aoErro: (mensagem: string | null) => void;
}) {
  const [gitignore, setGitignore] = useState<EstadoGitignoreUi | null>(null);
  const [gitignoreTexto, setGitignoreTexto] = useState("");
  const [gitignoreSujo, setGitignoreSujo] = useState(false);
  const [salvandoGitignore, setSalvandoGitignore] = useState(false);
  const [caminhoParaIgnorar, setCaminhoParaIgnorar] = useState("");

  useEffect(() => {
    aoMudarEstadoSalvar({ sujo: gitignoreSujo, salvando: salvandoGitignore });
  }, [gitignoreSujo, salvandoGitignore, aoMudarEstadoSalvar]);

  const carregarGitignore = useCallback(async () => {
    try {
      const res = await lerGitignoreGit(repo.id);
      setGitignore(res);
      setGitignoreTexto(res.conteudo);
      setGitignoreSujo(false);
    } catch (e) {
      aoErro(mensagemDeErro(e));
    }
  }, [repo.id, aoErro]);

  useEffect(() => {
    void carregarGitignore();
  }, [carregarGitignore]);

  const salvarGitignore = useCallback(async () => {
    aoErro(null);
    setSalvandoGitignore(true);
    try {
      await salvarGitignoreGit(repo.id, gitignoreTexto);
      setGitignoreSujo(false);
      await carregarGitignore();
    } catch (e) {
      aoErro(mensagemDeErro(e));
    } finally {
      setSalvandoGitignore(false);
    }
  }, [repo.id, gitignoreTexto, aoErro, carregarGitignore]);

  useEffect(() => {
    salvarRef.current = salvarGitignore;
    return () => {
      salvarRef.current = null;
    };
  }, [salvarRef, salvarGitignore]);

  async function adicionarCaminhoGitignore(caminho: string) {
    if (!caminho.trim()) return;
    aoErro(null);
    try {
      const res = await adicionarGitignoreGit(repo.id, caminho.trim());
      setGitignoreTexto(res.conteudo);
      setGitignoreSujo(false);
      setCaminhoParaIgnorar("");
    } catch (e) {
      aoErro(mensagemDeErro(e));
    }
  }

  return (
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
  );
}
