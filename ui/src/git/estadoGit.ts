// Módulo Git Workspace: armazém reativo, ciclo de vida de eventos Tauri com contagem
// de referências, mutações multi-etapa com invariantes de atualização e normalização de erros.
import {
  adaptadorGitTauri,
  EVENTO_GIT_AMBIENTE,
  EVENTO_GIT_CONFLITO,
  EVENTO_GIT_STATUS,
  EVENTO_GIT_SYNC_RODADA,
  type AcaoTrecho,
  type AdaptadorGit,
  type AmbienteGit,
  type CommitHistoricoUi,
  type EventoConflitoGit,
  type EventoStatusMudou,
  type EventoSyncRodada,
  type ModoDiffUi,
  type PedidoClonarRepositorio,
  type PedidoInitRepositorio,
  type RepositorioCadastrado,
  type StatusPainelGit,
} from "./apiGit";
import { criarArmazem, escutarEventoTauri, useArmazem, type Armazem } from "../estado/armazem";
import { avisar, type OpcoesAviso } from "../telas/comum/avisos";
import { mensagemDeErro } from "../transporte/ipc";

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

export type NotificadorGit = (texto: string, opcoes?: OpcoesAviso) => unknown;

export interface OpcoesWorkspaceGit {
  adaptador?: AdaptadorGit;
  notificar?: NotificadorGit;
  persistirRepoAtivo?: boolean;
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

function gravarRepoAtivoSalvo(id: string | null): void {
  try {
    if (id) localStorage.setItem(CHAVE_REPO_ATIVO, id);
    else localStorage.removeItem(CHAVE_REPO_ATIVO);
  } catch {
    // Sem armazenamento local disponível.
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

function criarEstadoInicial(ativoId: string | null): EstadoGlobalGit {
  return {
    ambiente: null,
    repositorios: [],
    ativoId,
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
}

function normalizarErro(erro: unknown): Error {
  return erro instanceof Error ? erro : new Error(mensagemDeErro(erro));
}

function textoTrechoAcao(acao: AcaoTrecho): string {
  if (acao === "preparar") return "Trecho preparado (stage).";
  if (acao === "despreparar") return "Trecho removido dos preparados.";
  return "Trecho desfeito na cópia de trabalho.";
}

/** Cria uma instância isolada do módulo Git Workspace com adaptador de transporte injetável. */
export function criarWorkspaceGit(opcoes: OpcoesWorkspaceGit = {}) {
  let adaptador: AdaptadorGit = opcoes.adaptador ?? adaptadorGitTauri;
  const notificar: NotificadorGit = opcoes.notificar ?? avisar;
  const persistirRepoAtivo = opcoes.persistirRepoAtivo ?? true;

  const armazem: Armazem<EstadoGlobalGit> = criarArmazem<EstadoGlobalGit>(
    criarEstadoInicial(persistirRepoAtivo ? lerRepoAtivoSalvo() : null),
  );

  let refsMonitor = 0;
  let geracaoMonitor = 0;
  let pararListeners: Array<() => void> = [];

  function ler(): EstadoGlobalGit {
    return armazem.ler();
  }

  function atualizar(parcial: Partial<EstadoGlobalGit>): void {
    armazem.definir((atual) => ({ ...atual, ...parcial }));
  }

  function definirAdaptador(novo?: AdaptadorGit): void {
    adaptador = novo ?? adaptadorGitTauri;
  }

  function avisarProtegidos(caminhos: string[], contexto: "commit" | "preparar"): void {
    if (caminhos.length === 0) return;
    const texto =
      contexto === "commit"
        ? `Credenciais mantidas fora do commit: ${caminhos.join(", ")}`
        : `${caminhos.length} arquivo(s) de credencial ficaram fora do Preparar tudo: ${caminhos.join(", ")}`;
    notificar(texto, { tipo: "aviso", duracaoMs: 6000 });
  }

  async function executarComErroNormalizado<T>(fn: () => Promise<T>): Promise<T> {
    try {
      return await fn();
    } catch (erro) {
      throw normalizarErro(erro);
    }
  }

  function definirSubvisao(subvisao: SubvisaoGit): void {
    atualizar({ subvisao });
  }

  function definirSecaoGerenciar(secaoGerenciar: SecaoGerenciarGit): void {
    atualizar({ secaoGerenciar });
  }

  function definirCommitSelecionado(commitSelecionado: CommitHistoricoUi | null): void {
    atualizar({ commitSelecionado });
  }

  function recarregarHistorico(): void {
    armazem.definir((s) => ({ ...s, versaoHistorico: s.versaoHistorico + 1 }));
  }

  function definirModalAdicionar(modalAdicionarAberto: boolean): void {
    atualizar({ modalAdicionarAberto });
  }

  function selecionarArquivo(sel: ArquivoSelecionadoGit | null): void {
    armazem.definir((s) => ({
      ...s,
      arquivoSelecionado: sel,
      alvoDiff: sel
        ? { caminho: sel.caminho, modo: sel.staged ? "staged" : "worktree" }
        : s.alvoDiff,
    }));
  }

  function abrirDiff(alvo: AlvoDiffGit): void {
    atualizar({ alvoDiff: alvo, subvisao: "diff" });
  }

  function abrirCommitNoHistorico(hash: string): void {
    atualizar({ commitDestacado: hash, subvisao: "historico" });
  }

  function definirSincronizando(sincronizandoId: string | null): void {
    atualizar({ sincronizandoId });
  }

  async function recarregarStatus(id?: string | null): Promise<void> {
    const alvo = id === undefined ? ler().ativoId : id;
    if (!alvo) {
      atualizar({ status: null, carregandoStatus: false });
      return;
    }
    atualizar({ carregandoStatus: true, erroStatus: null });
    try {
      const st = await adaptador.statusUi(alvo);
      if (ler().ativoId === alvo) {
        atualizar({ status: st, carregandoStatus: false, erroStatus: null });
      }
    } catch (e) {
      if (ler().ativoId === alvo) {
        atualizar({
          carregandoStatus: false,
          erroStatus: mensagemDeErro(e),
        });
      }
    }
  }

  async function selecionarRepositorio(id: string | null): Promise<void> {
    if (persistirRepoAtivo) gravarRepoAtivoSalvo(id);
    atualizar({ ativoId: id, arquivoSelecionado: null, erroStatus: null });
    if (id) {
      await recarregarStatus(id);
    } else {
      atualizar({ status: null });
    }
  }

  async function recarregarRepositorios(preferirId?: string | null): Promise<void> {
    try {
      const lista = await adaptador.listarRepositorios();
      let proximoAtivo = preferirId === undefined ? ler().ativoId : preferirId;
      if (!proximoAtivo || !lista.some((r) => r.id === proximoAtivo)) {
        proximoAtivo = lista[0]?.id ?? null;
      }
      if (persistirRepoAtivo) gravarRepoAtivoSalvo(proximoAtivo);
      atualizar({ repositorios: lista, ativoId: proximoAtivo });
      if (proximoAtivo) {
        await recarregarStatus(proximoAtivo);
      } else {
        atualizar({ status: null });
      }
    } catch (e) {
      atualizar({ erroStatus: mensagemDeErro(e) });
    }
  }

  async function instalarGitSeAusente(): Promise<void> {
    const atual = ler().ambiente;
    atualizar({
      ambiente: {
        ...(atual ?? {
          disponivel: false,
          versao: null,
          mensagem: null,
        }),
        instalando: true,
        progresso: atual?.progresso ?? 0,
        etapa: "Baixando o Git...",
        mensagem: "Baixando o Git...",
      },
    });
    try {
      const amb = await adaptador.instalarSeAusente();
      atualizar({ ambiente: amb });
    } catch (e) {
      atualizar({
        ambiente: {
          disponivel: false,
          versao: null,
          instalando: false,
          mensagem: mensagemDeErro(e),
        },
      });
    }
  }

  function iniciarMonitor(): () => void {
    refsMonitor++;
    if (refsMonitor === 1) {
      const geracao = ++geracaoMonitor;
      pararListeners = [
        escutarEventoTauri<AmbienteGit>(EVENTO_GIT_AMBIENTE, (amb) => {
          atualizar({ ambiente: amb });
        }),
        escutarEventoTauri<EventoStatusMudou>(EVENTO_GIT_STATUS, (ev) => {
          const ativoId = ler().ativoId;
          void recarregarRepositorios(ativoId);
          if (ev.repositorio_id === ativoId) {
            void recarregarStatus(ev.repositorio_id);
          }
        }),
        escutarEventoTauri<EventoSyncRodada>(EVENTO_GIT_SYNC_RODADA, (ev) => {
          const atual = ler();
          armazem.definir((s) => ({
            ...s,
            ultimoSync: { ...s.ultimoSync, [ev.repositorio_id]: ev },
            versaoRodadas: s.versaoRodadas + 1,
          }));
          const repo = atual.repositorios.find((r) => r.id === ev.repositorio_id);
          const nome = repo?.nome ?? "Repositório";
          if (ev.resultado === "ok") {
            notificar(`Sync concluído em ${nome}${ev.commit ? ` (${ev.commit})` : ""}.`, {
              tipo: "sucesso",
            });
          } else if (ev.resultado === "falhou") {
            notificar(`Sync falhou em ${nome}: ${ev.erro ?? "erro desconhecido"}`, {
              tipo: "erro",
              duracaoMs: 7000,
            });
          }
        }),
        escutarEventoTauri<EventoConflitoGit>(EVENTO_GIT_CONFLITO, (ev) => {
          notificar(
            `Conflito no pull em ${ev.nome_repositorio} (${ev.arquivos.length} arquivo(s)). O sync foi pausado.`,
            { tipo: "aviso", duracaoMs: 8000 },
          );
          void recarregarRepositorios(ler().ativoId);
        }),
      ];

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
          const amb = await adaptador.verificarAmbiente();
          if (geracao !== geracaoMonitor) return;
          atualizar({ ambiente: amb });
        } catch (e) {
          if (geracao !== geracaoMonitor) return;
          atualizar({
            ambiente: {
              disponivel: false,
              versao: null,
              mensagem: mensagemDeErro(e),
              instalando: false,
            },
          });
        }
        if (geracao !== geracaoMonitor) return;
        await recarregarRepositorios();
      })();
    }

    let encerrado = false;
    return () => {
      if (encerrado) return;
      encerrado = true;
      refsMonitor = Math.max(0, refsMonitor - 1);
      if (refsMonitor === 0) {
        geracaoMonitor++;
        const fns = pararListeners;
        pararListeners = [];
        for (const fn of fns) fn();
      }
    };
  }

  // --- Mutações do Git Workspace (invariantes de atualização + avisos + erros normalizados) ---

  async function preparar(
    repositorioId: string,
    caminhos: string[],
    todos: boolean,
    incluirProtegidos = false,
  ) {
    return executarComErroNormalizado(async () => {
      const res = await adaptador.preparar(repositorioId, caminhos, todos, incluirProtegidos);
      avisarProtegidos(res.protegidos_ignorados, "preparar");
      await recarregarStatus(repositorioId);
      return res;
    });
  }

  async function despreparar(repositorioId: string, caminhos: string[], todos: boolean) {
    return executarComErroNormalizado(async () => {
      const total = await adaptador.despreparar(repositorioId, caminhos, todos);
      await recarregarStatus(repositorioId);
      return total;
    });
  }

  async function descartar(repositorioId: string, caminhos: string[]) {
    return executarComErroNormalizado(async () => {
      const total = await adaptador.descartar(repositorioId, caminhos);
      const alvo = caminhos.length === 1 ? caminhos[0] : `${caminhos.length} arquivo(s)`;
      notificar(`Alterações descartadas em ${alvo}.`, { tipo: "info" });
      await recarregarStatus(repositorioId);
      return total;
    });
  }

  async function aplicarTrecho(repositorioId: string, patch: string, acao: AcaoTrecho) {
    return executarComErroNormalizado(async () => {
      await adaptador.trecho(repositorioId, patch, acao);
      notificar(textoTrechoAcao(acao), { tipo: "sucesso" });
      await recarregarStatus(repositorioId);
    });
  }

  async function commitar(
    repositorioId: string,
    mensagem: string,
    opcoesCommit?: { sincronizar?: boolean },
  ) {
    const sincronizar = Boolean(opcoesCommit?.sincronizar);
    if (sincronizar) definirSincronizando(repositorioId);
    try {
      return await executarComErroNormalizado(async () => {
        const res = await adaptador.commitUi(repositorioId, mensagem);
        notificar(`Commit criado: ${res.hash_curto} (${res.arquivos} arquivo(s)).`, {
          tipo: "sucesso",
        });
        avisarProtegidos(res.protegidos_ignorados, "commit");
        recarregarHistorico();
        if (sincronizar) {
          try {
            const respSync = await adaptador.syncAgora(repositorioId);
            avisarProtegidos(respSync.protegidos_ignorados, "preparar");
          } finally {
            await recarregarRepositorios(repositorioId);
          }
        } else {
          await recarregarStatus(repositorioId);
        }
        return res;
      });
    } finally {
      if (sincronizar) definirSincronizando(null);
    }
  }

  async function puxar(repositorioId: string) {
    return executarComErroNormalizado(async () => {
      const res = await adaptador.pullUi(repositorioId);
      await recarregarStatus(repositorioId);
      if (res.ok) {
        notificar(res.mensagem, { tipo: "sucesso" });
      }
      return res;
    });
  }

  async function enviar(repositorioId: string, configurarUpstream = false) {
    return executarComErroNormalizado(async () => {
      const res = await adaptador.pushUi(repositorioId, configurarUpstream);
      await recarregarStatus(repositorioId);
      if (res.ok) {
        notificar(res.mensagem, { tipo: "sucesso" });
      }
      return res;
    });
  }

  async function reverterCommit(repositorioId: string, hash: string) {
    return executarComErroNormalizado(async () => {
      const res = await adaptador.reverterCommitUi(repositorioId, hash);
      notificar(`Commit revertido com sucesso (${res.novo_hash_curto}).`, { tipo: "sucesso" });
      recarregarHistorico();
      await recarregarStatus(repositorioId);
      return res;
    });
  }

  async function sincronizarAgora(repositorioId: string) {
    definirSincronizando(repositorioId);
    try {
      return await executarComErroNormalizado(async () => {
        const resp = await adaptador.syncAgora(repositorioId);
        await recarregarRepositorios(repositorioId);
        if (resp.rodada.resultado === "sem_mudancas") {
          notificar("Tudo já está sincronizado (sem mudanças).", { tipo: "info" });
        }
        avisarProtegidos(resp.protegidos_ignorados, "preparar");
        return resp;
      });
    } finally {
      definirSincronizando(null);
    }
  }

  async function validarRemotoSync(repositorioId: string) {
    return executarComErroNormalizado(() => adaptador.syncValidarRemoto(repositorioId));
  }

  async function prepararConfirmacaoSync(repositorioId: string) {
    return executarComErroNormalizado(() => adaptador.syncTextoConfirmacao(repositorioId));
  }

  async function ligarSync(repositorioId: string, confirmacao?: string) {
    return executarComErroNormalizado(async () => {
      const atualizado = await adaptador.syncLigar(repositorioId, confirmacao);
      notificar(`Sync automático ligado para "${atualizado.nome}".`, { tipo: "sucesso" });
      await recarregarRepositorios(atualizado.id);
      return atualizado;
    });
  }

  async function desligarSync(repositorioId: string) {
    return executarComErroNormalizado(async () => {
      const atualizado = await adaptador.syncDesligar(repositorioId);
      notificar(`Sync automático desligado para "${atualizado.nome}".`, { tipo: "info" });
      await recarregarRepositorios(atualizado.id);
      return atualizado;
    });
  }

  async function retomarSync(repositorioId: string) {
    return executarComErroNormalizado(async () => {
      const atualizado = await adaptador.syncRetomar(repositorioId);
      notificar(`Sync retomado para "${atualizado.nome}".`, { tipo: "sucesso" });
      await recarregarRepositorios(atualizado.id);
      return atualizado;
    });
  }

  async function salvarRepositorio(repo: RepositorioCadastrado, mensagemAviso?: string) {
    return executarComErroNormalizado(async () => {
      const salvo = await adaptador.salvarRepositorio(repo);
      notificar(mensagemAviso ?? `Configurações de "${salvo.nome}" salvas.`, { tipo: "sucesso" });
      await recarregarRepositorios(salvo.id);
      return salvo;
    });
  }

  async function conferirAcesso(repo: RepositorioCadastrado) {
    return executarComErroNormalizado(async () => {
      const res = await adaptador.conferirAcesso(repo);
      if (res.ok) {
        await recarregarRepositorios(repo.id);
      }
      return res;
    });
  }

  async function removerRepositorio(id: string, nome: string) {
    return executarComErroNormalizado(async () => {
      const ok = await adaptador.removerRepositorio(id);
      notificar(`Repositório "${nome}" descadastrado (arquivos mantidos no disco).`, {
        tipo: "info",
      });
      await recarregarRepositorios(null);
      return ok;
    });
  }

  async function iniciarRepositorio(pedido: PedidoInitRepositorio) {
    return executarComErroNormalizado(async () => {
      const salvo = await adaptador.iniciarRepositorio(pedido);
      notificar(
        pedido.url_remoto
          ? `Repositório "${salvo.nome}" iniciado com remoto confirmado e .gitignore de proteção.`
          : `Repositório "${salvo.nome}" iniciado com .gitignore de proteção.`,
        { tipo: "sucesso" },
      );
      await recarregarRepositorios(salvo.id);
      return salvo;
    });
  }

  async function clonarRepositorio(pedido: PedidoClonarRepositorio) {
    return executarComErroNormalizado(async () => {
      const salvo = await adaptador.clonarRepositorio(pedido);
      notificar(`Repositório "${salvo.nome}" clonado e cadastrado.`, { tipo: "sucesso" });
      await recarregarRepositorios(salvo.id);
      return salvo;
    });
  }

  async function apagarRepositorio(repositorioId: string, confirmacaoNome: string) {
    return executarComErroNormalizado(async () => {
      const res = await adaptador.repositorioApagar(repositorioId, confirmacaoNome);
      notificar(
        res.enviou_para_lixeira
          ? "Pasta .git enviada para a Lixeira e repositório descadastrado. Seus arquivos foram preservados."
          : "Pasta .git removida e repositório descadastrado. Seus arquivos foram preservados.",
        { tipo: "sucesso", duracaoMs: 7000 },
      );
      await recarregarRepositorios(null);
      return res;
    });
  }

  async function trocarBranch(
    repositorioId: string,
    branch: string,
    remota: boolean,
    guardarEmStash: boolean,
  ) {
    return executarComErroNormalizado(async () => {
      const res = await adaptador.branchTrocar(repositorioId, branch, remota, guardarEmStash);
      notificar(
        res.stash_criado
          ? `Trocado para a branch ${res.branch}. Alterações guardadas em stash.`
          : `Trocado para a branch ${res.branch}.`,
        { tipo: "sucesso" },
      );
      await recarregarRepositorios(repositorioId);
      return res;
    });
  }

  async function criarBranch(
    repositorioId: string,
    nome: string,
    base: string | null,
    trocar: boolean,
  ) {
    return executarComErroNormalizado(async () => {
      const criada = await adaptador.branchCriar(repositorioId, nome, base, trocar);
      notificar(`Branch ${criada} criada.`, { tipo: "sucesso" });
      if (trocar) {
        await recarregarRepositorios(repositorioId);
      } else {
        await recarregarStatus(repositorioId);
      }
      return criada;
    });
  }

  async function apagarBranchLocal(repositorioId: string, nome: string, forcar = false) {
    return executarComErroNormalizado(async () => {
      await adaptador.branchApagarLocal(repositorioId, nome, forcar);
      notificar(`Branch local ${nome} apagada.`, { tipo: "sucesso" });
      await recarregarStatus(repositorioId);
    });
  }

  async function abrirPrRemota(params: {
    repositorioId: string;
    origem: string;
    destino: string;
    titulo: string;
    descricao?: string | null;
  }) {
    return executarComErroNormalizado(async () => {
      const res = await adaptador.branchAbrirPrRemota(params);
      notificar(
        `PR #${res.numero} aberto (${res.origem} -> ${res.destino}). Faça o merge no provedor para apagar a branch remota.`,
        { tipo: "sucesso", duracaoMs: 7000 },
      );
      if (res.url) {
        void adaptador.provedorAbrirUrl(res.url).catch(() => undefined);
      }
      return res;
    });
  }

  async function aplicarStash(repositorioId: string, referencia: string, remover: boolean) {
    return executarComErroNormalizado(async () => {
      const msg = await adaptador.stashAplicar(repositorioId, referencia, remover);
      notificar(msg, { tipo: "sucesso" });
      await recarregarStatus(repositorioId);
      return msg;
    });
  }

  async function descartarStash(repositorioId: string, referencia: string) {
    return executarComErroNormalizado(async () => {
      await adaptador.stashDescartar(repositorioId, referencia);
      notificar(`Stash ${referencia} descartado.`, { tipo: "sucesso" });
    });
  }

  async function adicionarRemoto(repositorioId: string, nome: string, url: string) {
    return executarComErroNormalizado(async () => {
      await adaptador.remotoAdicionar(repositorioId, nome, url);
      notificar("Remoto adicionado.", { tipo: "sucesso" });
    });
  }

  async function editarRemoto(repositorioId: string, nome: string, url: string) {
    return executarComErroNormalizado(async () => {
      await adaptador.remotoEditar(repositorioId, nome, url);
      notificar("URL do remoto atualizada.", { tipo: "sucesso" });
    });
  }

  async function removerRemoto(repositorioId: string, nome: string) {
    return executarComErroNormalizado(async () => {
      await adaptador.remotoRemover(repositorioId, nome);
      notificar(`Remoto ${nome} removido.`, { tipo: "sucesso" });
    });
  }

  async function salvarGitignore(repositorioId: string, conteudo: string) {
    return executarComErroNormalizado(async () => {
      await adaptador.gitignoreSalvar(repositorioId, conteudo);
      notificar(".gitignore salvo.", { tipo: "sucesso" });
      await recarregarStatus(repositorioId);
    });
  }

  async function adicionarGitignore(repositorioId: string, caminhoRelativo: string) {
    return executarComErroNormalizado(async () => {
      const res = await adaptador.gitignoreAdicionar(repositorioId, caminhoRelativo);
      if (res.ja_existia) {
        notificar(`"${caminhoRelativo}" já está no .gitignore.`, { tipo: "info" });
      } else if (res.ja_rastreado) {
        notificar(
          `"${caminhoRelativo}" adicionado ao .gitignore, mas o arquivo já está rastreado no Git (o histórico existente não é removido sozinho).`,
          { tipo: "aviso", duracaoMs: 7000 },
        );
      } else {
        notificar(`"${caminhoRelativo}" adicionado ao .gitignore.`, { tipo: "sucesso" });
      }
      await recarregarStatus(repositorioId);
      return res;
    });
  }

  // Consultas delegadas ao adaptador (mantêm normalização uniforme de erro)
  const inspecionarPasta = (pasta: string) =>
    executarComErroNormalizado(() => adaptador.inspecionarPasta(pasta));
  const validarUrlRemoto = (url: string, secret?: string | null) =>
    executarComErroNormalizado(() => adaptador.validarUrlRemoto(url, secret));
  const listarSecrets = () => executarComErroNormalizado(() => adaptador.secretsDisponiveis());
  const listarRodadasSync = (repositorioId: string, limite = 100) =>
    executarComErroNormalizado(() => adaptador.syncRodadasListar(repositorioId, limite));
  const carregarLog = (
    repositorioId: string,
    opcoesLog?: { skip?: number; limite?: number; busca?: string; autor?: string; caminho?: string },
  ) => executarComErroNormalizado(() => adaptador.logUi(repositorioId, opcoesLog));
  const carregarArquivosCommit = (repositorioId: string, hash: string) =>
    executarComErroNormalizado(() => adaptador.commitArquivosUi(repositorioId, hash));
  const carregarDiffArquivo = (repositorioId: string, caminho: string, staged: boolean) =>
    executarComErroNormalizado(() => adaptador.diffArquivoUi(repositorioId, caminho, staged));
  const carregarDiffCompleto = (
    repositorioId: string,
    caminho: string,
    modo: ModoDiffUi,
    opcoesDiff?: { base?: string | null; head?: string | null; ignorarEspacos?: boolean },
  ) => executarComErroNormalizado(() => adaptador.diffCompletoUi(repositorioId, caminho, modo, opcoesDiff));
  const listarBranches = (repositorioId: string) =>
    executarComErroNormalizado(() => adaptador.branchesListar(repositorioId));
  const calcularPrRemota = (repositorioId: string, branch: string) =>
    executarComErroNormalizado(() => adaptador.branchCalcularPrRemota(repositorioId, branch));
  const listarStashes = (repositorioId: string) =>
    executarComErroNormalizado(() => adaptador.stashesListar(repositorioId));
  const listarRemotos = (repositorioId: string) =>
    executarComErroNormalizado(() => adaptador.remotosListar(repositorioId));
  const lerGitignore = (repositorioId: string) =>
    executarComErroNormalizado(() => adaptador.gitignoreLer(repositorioId));
  const obterLinksProvedor = (repositorioId: string, arquivoAtual?: string | null) =>
    executarComErroNormalizado(() => adaptador.provedorLinks(repositorioId, arquivoAtual));
  const abrirUrlProvedor = (url: string) =>
    executarComErroNormalizado(() => adaptador.provedorAbrirUrl(url));

  return {
    armazem,
    definirAdaptador,
    ler,
    atualizar,
    definirSubvisao,
    definirSecaoGerenciar,
    definirCommitSelecionado,
    recarregarHistorico,
    definirModalAdicionar,
    selecionarArquivo,
    abrirDiff,
    abrirCommitNoHistorico,
    definirSincronizando,
    selecionarRepositorio,
    recarregarStatus,
    recarregarRepositorios,
    instalarGitSeAusente,
    iniciarMonitor,
    preparar,
    despreparar,
    descartar,
    aplicarTrecho,
    commitar,
    puxar,
    enviar,
    reverterCommit,
    sincronizarAgora,
    validarRemotoSync,
    prepararConfirmacaoSync,
    ligarSync,
    desligarSync,
    retomarSync,
    salvarRepositorio,
    conferirAcesso,
    removerRepositorio,
    iniciarRepositorio,
    clonarRepositorio,
    apagarRepositorio,
    trocarBranch,
    criarBranch,
    apagarBranchLocal,
    abrirPrRemota,
    aplicarStash,
    descartarStash,
    adicionarRemoto,
    editarRemoto,
    removerRemoto,
    salvarGitignore,
    adicionarGitignore,
    inspecionarPasta,
    validarUrlRemoto,
    listarSecrets,
    listarRodadasSync,
    carregarLog,
    carregarArquivosCommit,
    carregarDiffArquivo,
    carregarDiffCompleto,
    listarBranches,
    calcularPrRemota,
    listarStashes,
    listarRemotos,
    lerGitignore,
    obterLinksProvedor,
    abrirUrlProvedor,
  };
}

export type WorkspaceGit = ReturnType<typeof criarWorkspaceGit>;

const workspacePadrao = criarWorkspaceGit();

export const definirAdaptadorGit = workspacePadrao.definirAdaptador;
export const lerEstadoGit = workspacePadrao.ler;
export function useEstadoGit(): EstadoGlobalGit {
  return useArmazem(workspacePadrao.armazem);
}

export const definirSubvisaoGit = workspacePadrao.definirSubvisao;
export const definirSecaoGerenciarGit = workspacePadrao.definirSecaoGerenciar;
export const definirCommitSelecionadoGit = workspacePadrao.definirCommitSelecionado;
export const recarregarHistoricoGit = workspacePadrao.recarregarHistorico;
export const definirModalAdicionarGit = workspacePadrao.definirModalAdicionar;
export const selecionarArquivoGit = workspacePadrao.selecionarArquivo;
export const abrirDiffGit = workspacePadrao.abrirDiff;
export const abrirCommitNoHistoricoGit = workspacePadrao.abrirCommitNoHistorico;
export const definirSincronizandoGit = workspacePadrao.definirSincronizando;
export const selecionarRepositorioGit = workspacePadrao.selecionarRepositorio;
export const recarregarStatusGit = workspacePadrao.recarregarStatus;
export const instalarGitSeAusente = workspacePadrao.instalarGitSeAusente;
export const recarregarRepositoriosGit = workspacePadrao.recarregarRepositorios;
export const iniciarMonitorGit = workspacePadrao.iniciarMonitor;

export const prepararGit = workspacePadrao.preparar;
export const desprepararGit = workspacePadrao.despreparar;
export const descartarGit = workspacePadrao.descartar;
export const aplicarTrechoGit = workspacePadrao.aplicarTrecho;
export const commitarGit = workspacePadrao.commitar;
export const puxarGit = workspacePadrao.puxar;
export const enviarGit = workspacePadrao.enviar;
export const reverterCommitGit = workspacePadrao.reverterCommit;
export const sincronizarAgoraGit = workspacePadrao.sincronizarAgora;
export const validarRemotoSyncGit = workspacePadrao.validarRemotoSync;
export const prepararConfirmacaoSyncGit = workspacePadrao.prepararConfirmacaoSync;
export const ligarSyncGit = workspacePadrao.ligarSync;
export const desligarSyncGit = workspacePadrao.desligarSync;
export const retomarSyncGit = workspacePadrao.retomarSync;
export const salvarRepositorioGit = workspacePadrao.salvarRepositorio;
export const conferirAcessoGit = workspacePadrao.conferirAcesso;
export const removerRepositorioGit = workspacePadrao.removerRepositorio;
export const iniciarRepositorioGit = workspacePadrao.iniciarRepositorio;
export const clonarRepositorioGit = workspacePadrao.clonarRepositorio;
export const apagarRepositorioGit = workspacePadrao.apagarRepositorio;
export const trocarBranchGit = workspacePadrao.trocarBranch;
export const criarBranchGit = workspacePadrao.criarBranch;
export const apagarBranchLocalGit = workspacePadrao.apagarBranchLocal;
export const abrirPrRemotaGit = workspacePadrao.abrirPrRemota;
export const aplicarStashGit = workspacePadrao.aplicarStash;
export const descartarStashGit = workspacePadrao.descartarStash;
export const adicionarRemotoGit = workspacePadrao.adicionarRemoto;
export const editarRemotoGit = workspacePadrao.editarRemoto;
export const removerRemotoGit = workspacePadrao.removerRemoto;
export const salvarGitignoreGit = workspacePadrao.salvarGitignore;
export const adicionarGitignoreGit = workspacePadrao.adicionarGitignore;
export const inspecionarPastaGit = workspacePadrao.inspecionarPasta;
export const validarUrlRemotoGit = workspacePadrao.validarUrlRemoto;
export const listarSecretsGit = workspacePadrao.listarSecrets;
export const listarRodadasSyncGit = workspacePadrao.listarRodadasSync;
export const carregarLogGit = workspacePadrao.carregarLog;
export const carregarArquivosCommitGit = workspacePadrao.carregarArquivosCommit;
export const carregarDiffArquivoGit = workspacePadrao.carregarDiffArquivo;
export const carregarDiffCompletoGit = workspacePadrao.carregarDiffCompleto;
export const listarBranchesGit = workspacePadrao.listarBranches;
export const calcularPrRemotaGit = workspacePadrao.calcularPrRemota;
export const listarStashesGit = workspacePadrao.listarStashes;
export const listarRemotosGit = workspacePadrao.listarRemotos;
export const lerGitignoreGit = workspacePadrao.lerGitignore;
export const obterLinksProvedorGit = workspacePadrao.obterLinksProvedor;
export const abrirUrlProvedorGit = workspacePadrao.abrirUrlProvedor;
