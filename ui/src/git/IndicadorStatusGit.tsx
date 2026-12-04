import { useEffect } from "react";
import { AlertTriangle, ArrowDown, ArrowUp, GitBranch, LoaderCircle, RefreshCw } from "lucide-react";
import { iniciarMonitorGit, useEstadoGit } from "./estadoGit";

/** Indicador Git na barra de status (zona 8): branch, mudanças, à frente/atrás e estado do sync. */
export function IndicadorStatusGit({ aoAbrirGit }: { aoAbrirGit: () => void }) {
  const git = useEstadoGit();

  useEffect(() => {
    iniciarMonitorGit();
  }, []);

  if (git.ambiente && !git.ambiente.disponivel) {
    const baixando = Boolean(git.ambiente.instalando);
    return (
      <button
        type="button"
        className={`barra-status-botao linha-status git-status-indicador${baixando ? "" : " git-status-erro"}`}
        title={
          baixando
            ? (git.ambiente.mensagem ?? "Baixando o Git...")
            : "Git não encontrado neste computador. Clique para baixar."
        }
        onClick={aoAbrirGit}
      >
        {baixando ? (
          <LoaderCircle size={13} strokeWidth={1.75} className="git-girando" aria-hidden />
        ) : (
          <GitBranch size={13} strokeWidth={1.75} aria-hidden />
        )}
        <span>{baixando ? "Baixando Git" : "Git ausente"}</span>
      </button>
    );
  }

  const repoAtivo = git.repositorios.find((r) => r.id === git.ativoId) ?? null;
  if (!repoAtivo) {
    return (
      <button
        type="button"
        className="barra-status-botao linha-status git-status-indicador"
        title="Nenhum repositório Git cadastrado. Clique para abrir o controle de versão."
        onClick={aoAbrirGit}
      >
        <GitBranch size={13} strokeWidth={1.75} aria-hidden />
        <span>Git</span>
      </button>
    );
  }

  const st = git.status;
  const mudancas = st ? st.preparados.length + st.alteracoes.length : 0;
  const conflitos = st ? st.em_conflito.length : 0;
  const sincronizando = git.sincronizandoId === repoAtivo.id;
  const pausadoConflito = repoAtivo.sync.pausado_por === "conflito" || conflitos > 0;
  const ultimoSync = git.ultimoSync[repoAtivo.id];
  const syncFalhou = ultimoSync?.resultado === "falhou";

  const classeExtra = pausadoConflito
    ? " git-status-conflito"
    : syncFalhou
      ? " git-status-erro"
      : "";

  const textoSync = sincronizando
    ? "Sincronizando..."
    : pausadoConflito
      ? "Conflito"
      : syncFalhou
        ? "Sync falhou"
        : repoAtivo.sync.ativo
          ? "Sync ativo"
          : "";

  const resumoDica = [
    `Repositório: ${repoAtivo.nome}`,
    `Branch: ${st?.branch ?? repoAtivo.branch}`,
    mudancas > 0 ? `${mudancas} alteração(ões) pendente(s)` : "Sem alterações pendentes",
    conflitos > 0 ? `${conflitos} arquivo(s) em conflito` : null,
    textoSync ? `Sync: ${textoSync}` : "Sync automático desligado",
  ]
    .filter(Boolean)
    .join(" · ");

  return (
    <button
      type="button"
      className={`barra-status-botao linha-status git-status-indicador${classeExtra}`}
      title={`${resumoDica}. Clique para abrir o painel Git.`}
      onClick={aoAbrirGit}
    >
      {pausadoConflito ? (
        <AlertTriangle size={13} strokeWidth={1.75} aria-hidden />
      ) : sincronizando ? (
        <RefreshCw size={13} strokeWidth={1.75} aria-hidden />
      ) : (
        <GitBranch size={13} strokeWidth={1.75} aria-hidden />
      )}
      <span>{st?.branch ?? repoAtivo.branch}</span>
      {conflitos > 0 ? (
        <span>· {conflitos} conflito(s)</span>
      ) : mudancas > 0 ? (
        <span>· {mudancas}</span>
      ) : null}
      {st && st.ahead > 0 && (
        <span className="git-status-indicador" title={`${st.ahead} commit(s) à frente do remoto`}>
          <ArrowUp size={11} strokeWidth={1.75} aria-hidden />
          {st.ahead}
        </span>
      )}
      {st && st.behind > 0 && (
        <span className="git-status-indicador" title={`${st.behind} commit(s) atrás do remoto`}>
          <ArrowDown size={11} strokeWidth={1.75} aria-hidden />
          {st.behind}
        </span>
      )}
      {textoSync && <span>· {textoSync}</span>}
    </button>
  );
}
