import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  EVENTO_GIT_AMBIENTE,
  EVENTO_GIT_CONFLITO,
  EVENTO_GIT_STATUS,
  EVENTO_GIT_SYNC_RODADA,
  type AdaptadorGit,
  type AmbienteGit,
  type RepositorioCadastrado,
  type StatusPainelGit,
} from "./apiGit";
import { criarWorkspaceGit } from "./estadoGit";
import { classeLetraStatus, formatarDataCurta } from "./formatosGit";
import {
  definirAdaptadorEventosTauri,
  type AdaptadorEventosTauri,
  type OuvinteEventoTauri,
} from "../estado/armazem";
import type { OpcoesAviso } from "../telas/comum/avisos";

function criarRepoExemplo(parcial: Partial<RepositorioCadastrado> = {}): RepositorioCadastrado {
  return {
    id: "repo-1",
    nome: "Cofre",
    pasta: "C:\\Cofre",
    limitar_a_pasta: false,
    remoto: "origin",
    provedor: "github",
    secret: null,
    branch: "main",
    estrategia_pull: "merge",
    preparar_tudo_se_vazio: true,
    sync: {
      ativo: false,
      modo: "intervalo",
      minutos: 5,
      pull_ao_abrir: false,
      fazer_pull: true,
      fazer_push: true,
    },
    filtros: { modo: "excluir", globs: [] },
    modelo_mensagem: "Sync {{repositorio}} — {{data}}",
    submodulos: false,
    ...parcial,
  };
}

function criarStatusExemplo(parcial: Partial<StatusPainelGit> = {}): StatusPainelGit {
  return {
    repositorio_id: "repo-1",
    nome: "Cofre",
    branch: "main",
    upstream: "origin/main",
    ahead: 0,
    behind: 0,
    limpo: true,
    limitacao_pasta: null,
    preparados: [],
    alteracoes: [],
    em_conflito: [],
    tem_protegidos_pendentes: false,
    ...parcial,
  };
}

function criarHubEventosFalso(atrasarListen = false) {
  const ouvintes = new Map<string, Set<OuvinteEventoTauri<unknown>>>();
  let registros = 0;
  let cancelamentos = 0;
  const pendentes: Array<() => void> = [];

  const adaptador: AdaptadorEventosTauri = <T>(
    evento: string,
    aoReceber: OuvinteEventoTauri<T>,
  ) => {
    registros++;
    const conjunto = ouvintes.get(evento) ?? new Set<OuvinteEventoTauri<unknown>>();
    const wrapped = aoReceber as OuvinteEventoTauri<unknown>;
    conjunto.add(wrapped);
    ouvintes.set(evento, conjunto);

    const unlisten = () => {
      if (conjunto.delete(wrapped)) {
        cancelamentos++;
      }
      if (conjunto.size === 0) {
        ouvintes.delete(evento);
      }
    };

    if (!atrasarListen) {
      return Promise.resolve(unlisten);
    }
    return new Promise((resolve) => {
      pendentes.push(() => resolve(unlisten));
    });
  };

  return {
    adaptador,
    emitir(evento: string, payload: unknown) {
      for (const fn of [...(ouvintes.get(evento) ?? [])]) {
        fn(payload);
      }
    },
    resolverPendentes() {
      while (pendentes.length > 0) {
        pendentes.shift()?.();
      }
    },
    totalAtivos() {
      let total = 0;
      for (const s of ouvintes.values()) total += s.size;
      return total;
    },
    eventosRegistrados() {
      return [...ouvintes.keys()].sort();
    },
    get registros() {
      return registros;
    },
    get cancelamentos() {
      return cancelamentos;
    },
  };
}

function criarAdaptadorGitFalso(overrides: Partial<AdaptadorGit> = {}) {
  const chamadas: string[] = [];
  const repo = criarRepoExemplo();
  const status = criarStatusExemplo();

  const base: AdaptadorGit = {
    verificarAmbiente: vi.fn(async () => {
      chamadas.push("verificarAmbiente");
      return { disponivel: true, versao: "2.45.0", mensagem: null };
    }),
    instalarSeAusente: vi.fn(async () => {
      chamadas.push("instalarSeAusente");
      return { disponivel: true, versao: "2.45.0", mensagem: null };
    }),
    listarRepositorios: vi.fn(async () => {
      chamadas.push("listarRepositorios");
      return [repo];
    }),
    salvarRepositorio: vi.fn(async (r) => {
      chamadas.push("salvarRepositorio");
      return r;
    }),
    removerRepositorio: vi.fn(async () => {
      chamadas.push("removerRepositorio");
      return true;
    }),
    inspecionarPasta: vi.fn(async (pasta) => {
      chamadas.push("inspecionarPasta");
      return {
        pasta,
        eh_repositorio: true,
        raiz_repositorio: pasta,
        eh_subpasta: false,
        nome_sugerido: "Cofre",
        branch: "main",
        remoto: "origin",
        url_remoto: "https://github.com/acme/cofre.git",
        provedor: "github" as const,
      };
    }),
    iniciarRepositorio: vi.fn(async () => {
      chamadas.push("iniciarRepositorio");
      return repo;
    }),
    validarUrlRemoto: vi.fn(async () => {
      chamadas.push("validarUrlRemoto");
      return { ok: true, credencial_usada: "GCM", mensagem: "OK", branches_remotas: ["main"] };
    }),
    clonarRepositorio: vi.fn(async () => {
      chamadas.push("clonarRepositorio");
      return repo;
    }),
    conferirAcesso: vi.fn(async () => {
      chamadas.push("conferirAcesso");
      return { ok: true, credencial_usada: "GCM", mensagem: "OK", branches_remotas: ["main"] };
    }),
    statusUi: vi.fn(async () => {
      chamadas.push("statusUi");
      return status;
    }),
    diffArquivoUi: vi.fn(async (_id, caminho) => {
      chamadas.push("diffArquivoUi");
      return { caminho, protegido: false, diff: "", truncado: false };
    }),
    preparar: vi.fn(async () => {
      chamadas.push("preparar");
      return { preparados: 1, protegidos_ignorados: [] };
    }),
    despreparar: vi.fn(async () => {
      chamadas.push("despreparar");
      return 1;
    }),
    descartar: vi.fn(async () => {
      chamadas.push("descartar");
      return 1;
    }),
    commitUi: vi.fn(async (_id, mensagem) => {
      chamadas.push("commitUi");
      return {
        hash: "abcdef123456",
        hash_curto: "abcdef1",
        mensagem,
        arquivos: 2,
        protegidos_ignorados: [],
      };
    }),
    pullUi: vi.fn(async () => {
      chamadas.push("pullUi");
      return { ok: true, conflitos: [], mensagem: "Atualizado", resumo: "1 commit" };
    }),
    pushUi: vi.fn(async () => {
      chamadas.push("pushUi");
      return { ok: true, precisa_upstream: false, mensagem: "Enviado", resumo: "1 commit" };
    }),
    syncAgora: vi.fn(async (repositorioId) => {
      chamadas.push("syncAgora");
      return {
        rodada: {
          id: "r1",
          repositorio_id: repositorioId,
          inicio: "2026-12-05T10:00:00Z",
          fim: "2026-12-05T10:00:01Z",
          gatilho: "manual" as const,
          resultado: "ok" as const,
          commit: "abcdef1",
          arquivos: 1,
          erro: null,
          stash_mantido: false,
        },
        conflitos: [],
        protegidos_ignorados: [],
        pausado_por_conflito: false,
      };
    }),
    syncTextoConfirmacao: vi.fn(async () => "Confirmar sync"),
    syncValidarRemoto: vi.fn(async () => ({
      ok: true,
      credencial_usada: "GCM",
      mensagem: "OK",
      branches_remotas: ["main"],
    })),
    syncLigar: vi.fn(async () => {
      chamadas.push("syncLigar");
      return { ...repo, sync: { ...repo.sync, ativo: true } };
    }),
    syncDesligar: vi.fn(async () => {
      chamadas.push("syncDesligar");
      return { ...repo, sync: { ...repo.sync, ativo: false } };
    }),
    syncRetomar: vi.fn(async () => {
      chamadas.push("syncRetomar");
      return repo;
    }),
    syncRodadasListar: vi.fn(async () => []),
    secretsDisponiveis: vi.fn(async () => ["GITHUB_TOKEN"]),
    logUi: vi.fn(async () => ({ commits: [], tem_mais: false, skip: 0, limite: 20 })),
    commitArquivosUi: vi.fn(async () => []),
    reverterCommitUi: vi.fn(async () => {
      chamadas.push("reverterCommitUi");
      return { novo_hash: "111222333", novo_hash_curto: "1112223", mensagem: "Revert" };
    }),
    diffCompletoUi: vi.fn(async (_id, caminho, modo) => ({
      caminho,
      modo,
      rotulo_antes: "A",
      rotulo_depois: "B",
      texto_antes: "",
      texto_depois: "",
      trechos: [],
      eh_binario: false,
      eh_novo: false,
      eh_apagado: false,
      protegido: false,
      truncado: false,
      sem_diferencas: true,
    })),
    trecho: vi.fn(async () => {
      chamadas.push("trecho");
    }),
    branchesListar: vi.fn(async () => ({
      atual: "main",
      eh_projeto_jira: false,
      nome_projeto_jira: null,
      tem_alteracoes_locais: false,
      locais: [],
      remotas: [],
    })),
    branchTrocar: vi.fn(async (_id, branch) => {
      chamadas.push("branchTrocar");
      return { branch, stash_criado: false };
    }),
    branchCriar: vi.fn(async (_id, nome) => {
      chamadas.push("branchCriar");
      return nome;
    }),
    branchApagarLocal: vi.fn(async () => {
      chamadas.push("branchApagarLocal");
    }),
    branchCalcularPrRemota: vi.fn(async (_id, branch) => ({
      origem: branch,
      destino: "develop",
      destinos_possiveis: ["develop"],
      provedor: "github",
      nome_provedor: "GitHub",
      pode_abrir_pr: true,
      motivo_indisponivel: null,
      titulo_sugerido: branch,
    })),
    branchAbrirPrRemota: vi.fn(async (params) => {
      chamadas.push("branchAbrirPrRemota");
      return {
        numero: 42,
        url: "https://github.com/acme/cofre/pull/42",
        origem: params.origem,
        destino: params.destino,
        provedor: "github" as const,
        fechar_origem_ativo: true,
      };
    }),
    stashesListar: vi.fn(async () => ({ stashes: [], tem_stash_sync_pendente: false })),
    stashAplicar: vi.fn(async () => {
      chamadas.push("stashAplicar");
      return "Stash aplicado";
    }),
    stashDescartar: vi.fn(async () => {
      chamadas.push("stashDescartar");
    }),
    remotosListar: vi.fn(async () => []),
    remotoAdicionar: vi.fn(async () => {
      chamadas.push("remotoAdicionar");
    }),
    remotoEditar: vi.fn(async () => {
      chamadas.push("remotoEditar");
    }),
    remotoRemover: vi.fn(async () => {
      chamadas.push("remotoRemover");
    }),
    gitignoreLer: vi.fn(async () => ({ existe: true, caminho: ".gitignore", conteudo: "" })),
    gitignoreSalvar: vi.fn(async () => {
      chamadas.push("gitignoreSalvar");
    }),
    gitignoreAdicionar: vi.fn(async () => {
      chamadas.push("gitignoreAdicionar");
      return { adicionado: true, ja_existia: false, ja_rastreado: false, conteudo: "dist/\n" };
    }),
    provedorLinks: vi.fn(async () => ({
      provedor: "github",
      nome_provedor: "GitHub",
      url_repositorio: "https://github.com/acme/cofre",
      url_branch: null,
      url_commits: null,
      url_prs: null,
      url_arquivo: null,
      url_historico_arquivo: null,
    })),
    provedorAbrirUrl: vi.fn(async () => {
      chamadas.push("provedorAbrirUrl");
    }),
    repositorioApagar: vi.fn(async () => {
      chamadas.push("repositorioApagar");
      return { pasta: "C:\\Cofre", enviou_para_lixeira: true, descadastrado: true };
    }),
    ...overrides,
  };

  return { adaptador: base, chamadas };
}

describe("Git Workspace (estadoGit)", () => {
  const avisos: Array<{ texto: string; opcoes?: OpcoesAviso }> = [];
  const notificar = (texto: string, opcoes?: OpcoesAviso) => {
    avisos.push({ texto, opcoes });
    return "aviso-id";
  };

  beforeEach(() => {
    avisos.length = 0;
  });

  afterEach(() => {
    definirAdaptadorEventosTauri();
  });

  it("inicia monitor com contagem de referências e cancela os 4 listeners sem vazamento", async () => {
    const hub = criarHubEventosFalso();
    definirAdaptadorEventosTauri(hub.adaptador);
    const { adaptador } = criarAdaptadorGitFalso();
    const ws = criarWorkspaceGit({ adaptador, notificar, persistirRepoAtivo: false });

    const parar1 = ws.iniciarMonitor();
    const parar2 = ws.iniciarMonitor();

    // Registra exatamente os 4 listeners apenas uma vez para múltiplos assinantes.
    expect(hub.registros).toBe(4);
    expect(hub.totalAtivos()).toBe(4);
    expect(hub.eventosRegistrados()).toEqual([
      EVENTO_GIT_AMBIENTE,
      EVENTO_GIT_CONFLITO,
      EVENTO_GIT_STATUS,
      EVENTO_GIT_SYNC_RODADA,
    ]);

    // Aguarda carga inicial.
    await vi.waitFor(() => {
      expect(ws.ler().repositorios).toHaveLength(1);
    });

    // Encerrar o primeiro consumidor mantém os 4 listeners ativos.
    parar1();
    parar1(); // Idempotente: não decrementa uma segunda vez.
    expect(hub.totalAtivos()).toBe(4);

    // Eventos ainda atualizam o estado enquanto houver 1 consumidor ativo.
    const novoAmbiente: AmbienteGit = { disponivel: true, versao: "2.46.0", mensagem: null };
    hub.emitir(EVENTO_GIT_AMBIENTE, novoAmbiente);
    expect(ws.ler().ambiente?.versao).toBe("2.46.0");

    // Encerrar o último consumidor limpa todos os 4 handles.
    parar2();
    expect(hub.cancelamentos).toBe(4);
    expect(hub.totalAtivos()).toBe(0);

    // Eventos tardios não chegam mais ao estado.
    hub.emitir(EVENTO_GIT_AMBIENTE, { disponivel: false, versao: null, mensagem: "Tardio" });
    expect(ws.ler().ambiente?.versao).toBe("2.46.0");

    // É possível reiniciar o monitor do zero após teardown completo.
    const parar3 = ws.iniciarMonitor();
    expect(hub.totalAtivos()).toBe(4);
    parar3();
    await Promise.resolve();
    expect(hub.totalAtivos()).toBe(0);
  });

  it("cancela escutas cuja promessa listen() resolve depois do teardown", async () => {
    const hub = criarHubEventosFalso(true);
    definirAdaptadorEventosTauri(hub.adaptador);
    const { adaptador } = criarAdaptadorGitFalso();
    const ws = criarWorkspaceGit({ adaptador, notificar, persistirRepoAtivo: false });

    const parar = ws.iniciarMonitor();
    expect(hub.totalAtivos()).toBe(4);
    parar();

    // Mesmo após listen() resolver tardiamente, encerrarEscuta executa o unlisten.
    hub.resolverPendentes();
    await Promise.resolve();
    await Promise.resolve();
    expect(hub.cancelamentos).toBe(4);
    expect(hub.totalAtivos()).toBe(0);
  });

  it("executa atualizações pós-mutação automaticamente (commit, stage, pull, push, branch, stash, .gitignore)", async () => {
    const { adaptador, chamadas } = criarAdaptadorGitFalso({
      pushUi: vi.fn(async () => {
        chamadas.push("pushUi");
        return {
          ok: false,
          precisa_upstream: true,
          mensagem: "Branch sem upstream configurado.",
          resumo: "",
        };
      }),
      branchTrocar: vi.fn(async (_id, branch) => {
        chamadas.push("branchTrocar");
        return { branch, stash_criado: true };
      }),
    });
    const ws = criarWorkspaceGit({ adaptador, notificar, persistirRepoAtivo: false });
    await ws.recarregarRepositorios("repo-1");
    chamadas.length = 0;

    // Preparar e despreparar recarregam status
    await ws.preparar("repo-1", ["nota.md"], false);
    await ws.despreparar("repo-1", ["nota.md"], false);
    await ws.descartar("repo-1", ["nota.md"]);
    await ws.aplicarTrecho("repo-1", "patch", "preparar");
    expect(chamadas).toEqual([
      "preparar",
      "statusUi",
      "despreparar",
      "statusUi",
      "descartar",
      "statusUi",
      "trecho",
      "statusUi",
    ]);

    // Commit + sync incrementa histórico, limpa sincronizandoId e recarrega repositórios/status
    chamadas.length = 0;
    const histAntes = ws.ler().versaoHistorico;
    await ws.commitar("repo-1", "feat: nova nota", { sincronizar: true });
    expect(ws.ler().versaoHistorico).toBe(histAntes + 1);
    expect(ws.ler().sincronizandoId).toBeNull();
    expect(chamadas).toEqual(["commitUi", "syncAgora", "listarRepositorios", "statusUi"]);

    // Pull e Push (com flag precisa_upstream preservada)
    chamadas.length = 0;
    await ws.puxar("repo-1");
    const resPush = await ws.enviar("repo-1", false);
    expect(resPush.precisa_upstream).toBe(true);
    expect(chamadas).toEqual(["pullUi", "statusUi", "pushUi", "statusUi"]);

    // Troca de branch com stash automático recarrega repositórios/status e avisa sobre stash
    chamadas.length = 0;
    await ws.trocarBranch("repo-1", "develop", false, true);
    expect(chamadas).toEqual(["branchTrocar", "listarRepositorios", "statusUi"]);
    expect(avisos.at(-1)?.texto).toContain("stash");

    // Stash, .gitignore e abrir PR
    chamadas.length = 0;
    await ws.aplicarStash("repo-1", "stash@{0}", true);
    await ws.salvarGitignore("repo-1", "*.tmp\n");
    await ws.abrirPrRemota({
      repositorioId: "repo-1",
      origem: "feature/x",
      destino: "develop",
      titulo: "PR",
    });
    expect(chamadas).toEqual([
      "stashAplicar",
      "statusUi",
      "gitignoreSalvar",
      "statusUi",
      "branchAbrirPrRemota",
      "provedorAbrirUrl",
    ]);
  });

  it("normaliza uniformemente erros Error e rejeições em string sem engolir mensagens", async () => {
    const { adaptador } = criarAdaptadorGitFalso({
      commitUi: vi.fn().mockRejectedValueOnce(new Error("Mensagem de erro em Error")),
      pullUi: vi.fn().mockRejectedValueOnce("Mensagem de erro em string"),
      statusUi: vi.fn().mockRejectedValueOnce(new Error("Status indisponível no disco")),
      listarRepositorios: vi.fn().mockRejectedValueOnce("Banco de repositórios corrompido"),
      instalarSeAusente: vi.fn().mockRejectedValueOnce(new Error("Download interrompido")),
    });
    const ws = criarWorkspaceGit({ adaptador, notificar, persistirRepoAtivo: false });

    await expect(ws.commitar("repo-1", "msg")).rejects.toThrow("Mensagem de erro em Error");
    await expect(ws.puxar("repo-1")).rejects.toThrow("Mensagem de erro em string");

    ws.atualizar({ ativoId: "repo-1" });
    await ws.recarregarStatus("repo-1");
    expect(ws.ler().erroStatus).toBe("Status indisponível no disco");

    await ws.recarregarRepositorios();
    expect(ws.ler().erroStatus).toBe("Banco de repositórios corrompido");

    await ws.instalarGitSeAusente();
    expect(ws.ler().ambiente?.mensagem).toBe("Download interrompido");
  });

  it("propaga avisos de arquivos protegidos ignorados no preparar, commit e sync", async () => {
    const { adaptador } = criarAdaptadorGitFalso({
      preparar: vi.fn(async () => ({
        preparados: 1,
        protegidos_ignorados: [".env", "segredos.enc"],
      })),
      commitUi: vi.fn(async (_id, mensagem) => ({
        hash: "1234567",
        hash_curto: "1234567",
        mensagem,
        arquivos: 1,
        protegidos_ignorados: [".env"],
      })),
      syncAgora: vi.fn(async (repositorioId) => ({
        rodada: {
          id: "r2",
          repositorio_id: repositorioId,
          inicio: "2026-12-05T10:00:00Z",
          fim: "2026-12-05T10:00:01Z",
          gatilho: "manual" as const,
          resultado: "ok" as const,
          commit: "1234567",
          arquivos: 1,
          erro: null,
          stash_mantido: false,
        },
        conflitos: [],
        protegidos_ignorados: ["chave.pem"],
        pausado_por_conflito: false,
      })),
    });

    const ws = criarWorkspaceGit({ adaptador, notificar, persistirRepoAtivo: false });

    await ws.preparar("repo-1", [], true);
    expect(avisos.some((a) => a.opcoes?.tipo === "aviso" && a.texto.includes(".env, segredos.enc"))).toBe(true);

    avisos.length = 0;
    await ws.commitar("repo-1", "commit seguro");
    expect(
      avisos.some((a) => a.opcoes?.tipo === "aviso" && a.texto.includes("Credenciais mantidas fora do commit: .env")),
    ).toBe(true);

    avisos.length = 0;
    await ws.sincronizarAgora("repo-1");
    expect(avisos.some((a) => a.opcoes?.tipo === "aviso" && a.texto.includes("chave.pem"))).toBe(true);
  });

  it("helpers compartilhados classeLetraStatus e formatarDataCurta funcionam de forma consistente", () => {
    expect(classeLetraStatus("!")).toBe("git-letra-estado git-letra-conflito");
    expect(classeLetraStatus("M")).toBe("git-letra-estado git-letra-M");
    expect(classeLetraStatus("A")).toBe("git-letra-estado git-letra-A");
    expect(classeLetraStatus("U")).toBe("git-letra-estado git-letra-A");
    expect(classeLetraStatus("D")).toBe("git-letra-estado git-letra-D");
    expect(classeLetraStatus("R")).toBe("git-letra-estado git-letra-R");
    expect(classeLetraStatus("C")).toBe("git-letra-estado git-letra-R");
    expect(classeLetraStatus("?")).toBe("git-letra-estado");
    expect(classeLetraStatus("?", "M")).toBe("git-letra-estado git-letra-M");

    expect(formatarDataCurta("")).toBe("");
    expect(formatarDataCurta("data-invalida")).toBe("data-invalida");
    expect(formatarDataCurta("2026-12-05T14:30:00Z")).toMatch(/\d{2}\/\d{2}\/\d{2}/);
    expect(formatarDataCurta("2026-12-05T14:30:00Z", { comHora: true })).toMatch(
      /\d{2}\/\d{2}\/\d{4}.*\d{2}:\d{2}/,
    );
  });
});
