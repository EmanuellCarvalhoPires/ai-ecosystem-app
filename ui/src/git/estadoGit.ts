import { useSyncExternalStore } from "react";
import {
  aoAmbienteGit,
  aoConflitoGit,
  aoMudarStatusGit,
  aoRodarSyncGit,
  gitInstalarSeAusente,
  gitListarRepositorios,
  gitStatusUi,
  gitVerificarAmbiente,
  type AmbienteGit,
  type EventoSyncRodada,
  type RepositorioCadastrado,
  type StatusPainelGit,
} from "./apiGit";
import { avisar } from "../telas/comum/avisos";

import type { CommitHistoricoUi, ModoDiffUi } from "./apiGit";

export type SubvisaoGit = "controle" | "historico" | "diff" | "gerenciar" | "config" | "sync";
export type SecaoGerenciarGit = "branches" | "stashes" | "remotos" | "gitignore" | "perigo";

export interface ArquivoSelecionadoGit {
  caminho: string;
  staged: boolean;
}

export interface AlvoDiffGit {
  caminho: string;
  modo: ModoDiffUi;
  base?: string | null;
  head?: string | null;
}

export interface EstadoGlobalGit {
  ambiente: AmbienteGit | null;
  repositorios: RepositorioCadastrado[];
  ativoId: string | null;
  status: StatusPainelGit | null;
  carregandoStatus: boolean;
  erroStatus: string | null;
  subvisao: SubvisaoGit;
  secaoGerenciar: SecaoGerenciarGit;
  arquivoSelecionado: ArquivoSelecionadoGit | null;
  alvoDiff: AlvoDiffGit | null;
  commitDestacado: string | null;
  commitSelecionado: CommitHistoricoUi | null;
  versaoHistorico: number;
  modalAdicionarAberto: boolean;
  sincronizandoId: string | null;
  ultimoSync: Record<string, EventoSyncRodada>;
  versaoRodadas: number;
}

const CHAVE_REPO_ATIVO = "aie.git.repoAtivo";
const CHAVE_MODO_ARVORE_PREFIXO = "aie.git.modoArvore.";

function lerRepoAtivoSalvo(): string | null {
  try {
    return localStorage.getItem(CHAVE_REPO_ATIVO);
  } catch {
    return null;
  }
}

export function lerModoArvore(repoId: string | null): boolean {
  if (!repoId) return false;
  try {
    return localStorage.getItem(`${CHAVE_MODO_ARVORE_PREFIXO}${repoId}`) === "1";
  } catch {
    return false;
  }
}

export function salvarModoArvore(repoId: string | null, arvore: boolean): void {
  if (!repoId) return;
  try {
    localStorage.setItem(`${CHAVE_MODO_ARVORE_PREFIXO}${repoId}`, arvore ? "1" : "0");
  } catch {
    // Sem armazenamento local disponível.
  }
}

let estado: EstadoGlobalGit = {
  ambiente: null,
  repositorios: [],
  ativoId: lerRepoAtivoSalvo(),
  status: null,
  carregandoStatus: false,
  erroStatus: null,
  subvisao: "controle",
  secaoGerenciar: "branches",
  arquivoSelecionado: null,
  alvoDiff: null,
  commitDestacado: null,
  commitSelecionado: null,
  versaoHistorico: 0,
  modalAdicionarAberto: false,
  sincronizandoId: null,
  ultimoSync: {},
  versaoRodadas: 0,
};

const ouvintes = new Set<() => void>();
let iniciado = false;

function atualizar(parcial: Partial<EstadoGlobalGit>) {
  estado = { ...estado, ...parcial };
  for (const fn of [...ouvintes]) fn();
}

export function lerEstadoGit(): EstadoGlobalGit {
  return estado;
}

export function useEstadoGit(): EstadoGlobalGit {
  return useSyncExternalStore(
    (fn) => {
      ouvintes.add(fn);
      return () => ouvintes.delete(fn);
    },
    lerEstadoGit,
    lerEstadoGit,
  );
}

export function definirSubvisaoGit(subvisao: SubvisaoGit) {
  atualizar({ subvisao });
}

export function definirSecaoGerenciarGit(secaoGerenciar: SecaoGerenciarGit) {
  atualizar({ secaoGerenciar });
}

export function definirCommitSelecionadoGit(commitSelecionado: CommitHistoricoUi | null) {
  atualizar({ commitSelecionado });
}

export function recarregarHistoricoGit() {
  atualizar({ versaoHistorico: estado.versaoHistorico + 1 });
}

export function definirModalAdicionarGit(aberto: boolean) {
  atualizar({ modalAdicionarAberto: aberto });
}

export function selecionarArquivoGit(sel: ArquivoSelecionadoGit | null) {
  atualizar({
    arquivoSelecionado: sel,
    alvoDiff: sel
      ? { caminho: sel.caminho, modo: sel.staged ? "staged" : "worktree" }
      : estado.alvoDiff,
  });
}

export function abrirDiffGit(alvo: AlvoDiffGit) {
  atualizar({ alvoDiff: alvo, subvisao: "diff" });
}

export function abrirCommitNoHistoricoGit(hash: string) {
  atualizar({ commitDestacado: hash, subvisao: "historico" });
}

export function definirSincronizandoGit(repoId: string | null) {
  atualizar({ sincronizandoId: repoId });
}

export async function selecionarRepositorioGit(id: string | null) {
  try {
    if (id) localStorage.setItem(CHAVE_REPO_ATIVO, id);
    else localStorage.removeItem(CHAVE_REPO_ATIVO);
  } catch {
    // Ignora falha de localStorage.
  }
  atualizar({ ativoId: id, arquivoSelecionado: null, erroStatus: null });
  if (id) {
    await recarregarStatusGit(id);
  } else {
    atualizar({ status: null });
  }
}

export async function recarregarStatusGit(id?: string | null) {
  const alvo = id ?? estado.ativoId;
  if (!alvo) {
    atualizar({ status: null, carregandoStatus: false });
    return;
  }
  atualizar({ carregandoStatus: true, erroStatus: null });
  try {
    const st = await gitStatusUi(alvo);
    if (estado.ativoId === alvo) {
      atualizar({ status: st, carregandoStatus: false, erroStatus: null });
    }
  } catch (e) {
    if (estado.ativoId === alvo) {
      atualizar({
        carregandoStatus: false,
        erroStatus: typeof e === "string" ? e : e instanceof Error ? e.message : "Erro ao ler o status do Git.",
      });
    }
  }
}

export async function instalarGitSeAusente() {
  atualizar({
    ambiente: {
      ...(estado.ambiente ?? {
        disponivel: false,
        versao: null,
        mensagem: null,
      }),
      instalando: true,
      progresso: estado.ambiente?.progresso ?? 0,
      etapa: "Baixando o Git...",
      mensagem: "Baixando o Git...",
    },
  });
  try {
    const amb = await gitInstalarSeAusente();
    atualizar({ ambiente: amb });
  } catch (e) {
    atualizar({
      ambiente: {
        disponivel: false,
        versao: null,
        instalando: false,
        mensagem:
          typeof e === "string"
            ? e
            : e instanceof Error
              ? e.message
              : "Não foi possível baixar o Git.",
      },
    });
  }
}

export async function recarregarRepositoriosGit(preferirId?: string | null) {
  try {
    const lista = await gitListarRepositorios();
    let proximoAtivo = preferirId ?? estado.ativoId;
    if (!proximoAtivo || !lista.some((r) => r.id === proximoAtivo)) {
      proximoAtivo = lista[0]?.id ?? null;
    }
    try {
      if (proximoAtivo) localStorage.setItem(CHAVE_REPO_ATIVO, proximoAtivo);
      else localStorage.removeItem(CHAVE_REPO_ATIVO);
    } catch {
      // Ignora falha de localStorage.
    }
    atualizar({ repositorios: lista, ativoId: proximoAtivo });
    if (proximoAtivo) {
      await recarregarStatusGit(proximoAtivo);
    } else {
      atualizar({ status: null });
    }
  } catch (e) {
    atualizar({
      erroStatus: typeof e === "string" ? e : e instanceof Error ? e.message : "Falha ao listar repositórios.",
    });
  }
}

export function iniciarMonitorGit() {
  if (iniciado) return;
  iniciado = true;

  void (async () => {
    atualizar({
      ambiente: {
        disponivel: false,
        versao: null,
        mensagem: "Procurando o Git neste computador...",
        instalando: true,
        progresso: 0,
        etapa: "Procurando o Git...",
      },
    });
    try {
      const amb = await gitVerificarAmbiente();
      atualizar({ ambiente: amb });
    } catch {
      atualizar({
        ambiente: {
          disponivel: false,
          versao: null,
          mensagem: "Não foi possível verificar a instalação do Git.",
          instalando: false,
        },
      });
    }
    await recarregarRepositoriosGit();
  })();

  void aoAmbienteGit((amb) => {
    atualizar({ ambiente: amb });
  });

  void aoMudarStatusGit((ev) => {
    void recarregarRepositoriosGit(estado.ativoId);
    if (ev.repositorio_id === estado.ativoId) {
      void recarregarStatusGit(ev.repositorio_id);
    }
  });

  void aoRodarSyncGit((ev) => {
    atualizar({
      ultimoSync: { ...estado.ultimoSync, [ev.repositorio_id]: ev },
      versaoRodadas: estado.versaoRodadas + 1,
    });
    const repo = estado.repositorios.find((r) => r.id === ev.repositorio_id);
    const nome = repo?.nome ?? "Repositório";
    if (ev.resultado === "ok") {
      avisar(`Sync concluído em ${nome}${ev.commit ? ` (${ev.commit})` : ""}.`, { tipo: "sucesso" });
    } else if (ev.resultado === "falhou") {
      avisar(`Sync falhou em ${nome}: ${ev.erro ?? "erro desconhecido"}`, { tipo: "erro", duracaoMs: 7000 });
    }
  });

  void aoConflitoGit((ev) => {
    avisar(
      `Conflito no pull em ${ev.nome_repositorio} (${ev.arquivos.length} arquivo(s)). O sync foi pausado.`,
      { tipo: "aviso", duracaoMs: 8000 },
    );
    void recarregarRepositoriosGit(estado.ativoId);
  });
}
