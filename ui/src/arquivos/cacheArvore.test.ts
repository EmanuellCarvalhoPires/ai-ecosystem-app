import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { definirAdaptadorEventosTauri } from "../estado/armazem";
import type { EntradaArvore, MudancaCofre } from "../navegacao/apiNavegacao";
import { consumirNotaInicial, semearNotaInicial, type NotaLida } from "../editor/apiNotas";

const mocks = vi.hoisted(() => ({
  cofreArvore: vi.fn(),
  cofreArvoreDelta: vi.fn(),
  kanbanQuadros: vi.fn(),
  graphifyStatusArvore: vi.fn(),
}));

vi.mock("../navegacao/apiNavegacao", async (importOriginal) => {
  const original = await importOriginal<typeof import("../navegacao/apiNavegacao")>();
  return {
    ...original,
    cofreArvore: mocks.cofreArvore,
    cofreArvoreDelta: mocks.cofreArvoreDelta,
  };
});

vi.mock("../telas/kanban/apiKanban", () => ({
  kanbanQuadros: mocks.kanbanQuadros,
}));

vi.mock("../telas/graphify/apiGraphify", async (importOriginal) => {
  const original = await importOriginal<typeof import("../telas/graphify/apiGraphify")>();
  return {
    ...original,
    graphifyStatusArvore: mocks.graphifyStatusArvore,
  };
});

import {
  aplicarDeltaArvore,
  CHAVE_CACHE_ARVORE,
  criarEntradaOtimistaNota,
  criarEntradaOtimistaPasta,
  inserirEntradaNaLista,
  inserirEntradaOtimista,
  lerSnapshotArvore,
  removerEntradaDaLista,
  removerEntradaOtimista,
  renomearEntradaNaLista,
  renomearEntradaOtimista,
  resetarCacheArvoreParaTestes,
  salvarSnapshotArvore,
  sincronizarCacheArvore,
} from "./cacheArvore";

function arquivo(caminho: string, tamanho = 10, mtime_ms = 100): EntradaArvore {
  const seg = caminho.slice(caminho.lastIndexOf("/") + 1);
  const ponto = seg.lastIndexOf(".");
  return {
    caminho,
    nome: ponto > 0 ? seg.slice(0, ponto) : seg,
    extensao: ponto > 0 ? seg.slice(ponto + 1).toLowerCase() : "",
    eh_pasta: false,
    tamanho,
    mtime_ms,
  };
}

function pasta(caminho: string): EntradaArvore {
  return {
    caminho,
    nome: caminho.slice(caminho.lastIndexOf("/") + 1),
    extensao: "",
    eh_pasta: true,
    tamanho: 0,
    mtime_ms: 0,
  };
}

function criarStorageMemoria(): Storage {
  const mapa = new Map<string, string>();
  return {
    get length() {
      return mapa.size;
    },
    clear() {
      mapa.clear();
    },
    getItem(chave: string) {
      return mapa.get(chave) ?? null;
    },
    key(indice: number) {
      return [...mapa.keys()][indice] ?? null;
    },
    removeItem(chave: string) {
      mapa.delete(chave);
    },
    setItem(chave: string, valor: string) {
      mapa.set(chave, valor);
    },
  };
}

describe("funções puras de cacheArvore", () => {
  it("aplicarDeltaArvore atualiza, cria ancestrais e remove arquivos e pastas com descendentes", () => {
    const iniciais: EntradaArvore[] = [
      pasta("Notas"),
      arquivo("Notas/a.md", 10, 1),
      pasta("Velha"),
      arquivo("Velha/x.md", 5, 1),
      pasta("Velha2"),
      arquivo("Velha2/fica.md", 5, 1),
    ];

    const resultado = aplicarDeltaArvore(iniciais, {
      atualizadas: [
        arquivo("Notas/a.md", 42, 2),
        arquivo("Projetos/App/novo.md", 15, 3),
      ],
      removidas: ["/Velha\\"],
    });

    const caminhos = resultado.map((e) => e.caminho).sort();
    expect(caminhos).toEqual([
      "Notas",
      "Notas/a.md",
      "Projetos",
      "Projetos/App",
      "Projetos/App/novo.md",
      "Velha2",
      "Velha2/fica.md",
    ]);
    expect(resultado.find((e) => e.caminho === "Notas/a.md")?.tamanho).toBe(42);
  });

  it("inserirEntradaNaLista adiciona entrada, cria ancestrais e substitui existente", () => {
    const lista1 = inserirEntradaNaLista([], criarEntradaOtimistaNota("A/B/Sem título.md", 0, 10));
    expect(lista1.map((e) => e.caminho).sort()).toEqual(["A", "A/B", "A/B/Sem título.md"]);

    const lista2 = inserirEntradaNaLista(lista1, criarEntradaOtimistaNota("A/B/Sem título.md", 99, 20));
    expect(lista2).toHaveLength(3);
    expect(lista2.find((e) => e.caminho === "A/B/Sem título.md")?.tamanho).toBe(99);
  });

  it("removerEntradaDaLista remove arquivo ou pasta com descendentes sem tocar em irmãs", () => {
    const base = [
      pasta("P"),
      arquivo("P/a.md"),
      pasta("P/Sub"),
      arquivo("P/Sub/b.md"),
      pasta("P2"),
      arquivo("P2/c.md"),
    ];

    const semArquivo = removerEntradaDaLista(base, "P/a.md", false);
    expect(semArquivo.map((e) => e.caminho)).not.toContain("P/a.md");
    expect(semArquivo.map((e) => e.caminho)).toContain("P/Sub/b.md");

    const semPasta = removerEntradaDaLista(base, "P", true);
    expect(semPasta.map((e) => e.caminho).sort()).toEqual(["P2", "P2/c.md"]);
  });

  it("renomearEntradaNaLista renomeia arquivo e pasta com descendentes", () => {
    const base = [
      pasta("Origem"),
      arquivo("Origem/nota.md"),
      pasta("Origem/Sub"),
      arquivo("Origem/Sub/filha.md"),
      arquivo("fora.md"),
    ];

    const movidoArquivo = renomearEntradaNaLista(base, "Origem/nota.md", "Destino/Nova/renomeada.md", false);
    expect(movidoArquivo.map((e) => e.caminho)).toContain("Destino");
    expect(movidoArquivo.map((e) => e.caminho)).toContain("Destino/Nova");
    expect(movidoArquivo.find((e) => e.caminho === "Destino/Nova/renomeada.md")?.nome).toBe("renomeada");
    expect(movidoArquivo.map((e) => e.caminho)).not.toContain("Origem/nota.md");

    const movidaPasta = renomearEntradaNaLista(base, "Origem", "Arquivo/Movida", true);
    expect(movidaPasta.map((e) => e.caminho).sort()).toEqual([
      "Arquivo",
      "Arquivo/Movida",
      "Arquivo/Movida/Sub",
      "Arquivo/Movida/Sub/filha.md",
      "Arquivo/Movida/nota.md",
      "fora.md",
    ]);
  });

  it("persiste e lê snapshot por pastaCofre, isolando cofres diferentes e ignorando erros", () => {
    const storage = criarStorageMemoria();
    const entradas = [pasta("Notas"), arquivo("Notas/a.md")];

    salvarSnapshotArvore("C:\\CofreA", entradas, storage);
    expect(lerSnapshotArvore("C:\\CofreA", storage)).toEqual(entradas);
    expect(lerSnapshotArvore("C:\\CofreB", storage)).toBeNull();
    expect(lerSnapshotArvore(null, storage)).toBeNull();

    storage.setItem(CHAVE_CACHE_ARVORE, "{json-invalido");
    expect(lerSnapshotArvore("C:\\CofreA", storage)).toBeNull();

    const storageQuebrado = {
      ...storage,
      setItem() {
        throw new Error("QuotaExceededError");
      },
    } as Storage;
    expect(() => salvarSnapshotArvore("C:\\CofreA", entradas, storageQuebrado)).not.toThrow();
  });
});

describe("store reativo de cacheArvore", () => {
  const ouvintesEvento = new Map<string, (payload: unknown) => void>();

  beforeEach(() => {
    vi.useFakeTimers();
    ouvintesEvento.clear();
    mocks.cofreArvore.mockReset();
    mocks.cofreArvoreDelta.mockReset();
    mocks.kanbanQuadros.mockReset();
    mocks.graphifyStatusArvore.mockReset();

    definirAdaptadorEventosTauri(async (evento, aoReceber) => {
      ouvintesEvento.set(evento, aoReceber as (payload: unknown) => void);
      return () => {
        ouvintesEvento.delete(evento);
      };
    });
    try {
      localStorage.clear();
    } catch {
      // Ambiente Node sem localStorage.
    }
    resetarCacheArvoreParaTestes();
  });

  afterEach(() => {
    resetarCacheArvoreParaTestes();
    definirAdaptadorEventosTauri();
    vi.useRealTimers();
  });

  it("não bloqueia a árvore esperando kanbanQuadros ou graphifyStatusArvore e aplica delta no cofre-mudou", async () => {
    mocks.cofreArvore.mockResolvedValue([arquivo("Inicial.md")]);
    // Kanban e Graphify nunca resolvem — a árvore ainda precisa carregar imediatamente.
    mocks.kanbanQuadros.mockReturnValue(new Promise(() => undefined));
    mocks.graphifyStatusArvore.mockReturnValue(new Promise(() => undefined));

    sincronizarCacheArvore("C:\\CofreTeste");
    await vi.advanceTimersByTimeAsync(0);

    expect(mocks.cofreArvore).toHaveBeenCalledTimes(1);

    // Mutação otimista imediata
    inserirEntradaOtimista(criarEntradaOtimistaNota("Nova.md"));
    renomearEntradaOtimista("Nova.md", "Renomeada.md", false);
    removerEntradaOtimista("Renomeada.md", false);

    // Evento incremental `cofre-mudou` usa `cofreArvoreDelta` em vez de recarregar a árvore inteira
    mocks.cofreArvoreDelta.mockResolvedValue({
      atualizadas: [criarEntradaOtimistaPasta("Sub"), criarEntradaOtimistaNota("Sub/Criada.md")],
      removidas: [],
    });

    const emitirCofre = ouvintesEvento.get("cofre-mudou");
    expect(emitirCofre).toBeDefined();
    emitirCofre?.({ caminhos: ["Sub/Criada.md"], tudo: false } satisfies MudancaCofre);

    await vi.advanceTimersByTimeAsync(200);
    expect(mocks.cofreArvoreDelta).toHaveBeenCalledWith(["Sub/Criada.md"]);
    expect(mocks.cofreArvore).toHaveBeenCalledTimes(1);
  });

  it("isola o estado quando pastaCofre muda", async () => {
    mocks.cofreArvore.mockResolvedValueOnce([arquivo("DoCofreA.md")]).mockResolvedValueOnce([arquivo("DoCofreB.md")]);
    mocks.kanbanQuadros.mockResolvedValue({ quadros: [] });
    mocks.graphifyStatusArvore.mockResolvedValue([]);

    sincronizarCacheArvore("C:\\CofreA");
    await vi.advanceTimersByTimeAsync(0);
    expect(mocks.cofreArvore).toHaveBeenCalledTimes(1);

    // Re-sincronizar o mesmo cofre não dispara recarga extra
    sincronizarCacheArvore("C:\\CofreA");
    await vi.advanceTimersByTimeAsync(0);
    expect(mocks.cofreArvore).toHaveBeenCalledTimes(1);

    // Trocar de cofre dispara nova carga
    sincronizarCacheArvore("C:\\CofreB");
    await vi.advanceTimersByTimeAsync(0);
    expect(mocks.cofreArvore).toHaveBeenCalledTimes(2);
  });
});

describe("mini-cache efêmero de nota recém-criada", () => {
  it("consome a nota uma única vez e ignora caminhos diferentes", () => {
    const nota: NotaLida = {
      caminho: "Sem título.md",
      texto: "",
      fim_de_linha: "lf",
      bom: false,
      versao: "v1",
      tamanho: 0,
      mtime_ms: 123,
      somente_leitura: false,
      motivo_somente_leitura: null,
    };

    semearNotaInicial(nota);
    expect(consumirNotaInicial("Outra.md")).toBeNull();
    expect(consumirNotaInicial("Sem título.md")).toEqual(nota);
    expect(consumirNotaInicial("Sem título.md")).toBeNull();
  });
});
