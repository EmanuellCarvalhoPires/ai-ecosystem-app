import { describe, expect, it, vi } from "vitest";
import { lerResumoCatalogo, type CatalogoApiResumo } from "../../api";
import { criarCacheCatalogo, type FontesCatalogo } from "./catalogoCache";

function resumo(tools: number): CatalogoApiResumo {
  return {
    pacotes: [],
    instancias: [],
    tools: Array.from({ length: tools }, (_, i) => ({
      id: `tool_${i}`,
      titulo: `Tool ${i}`,
      categoria: "Teste",
      efeito: "leitura",
      grava: false,
      descricao: "",
      parametros: [],
    })) as unknown as CatalogoApiResumo["tools"],
    requests: [],
    avisos: [],
  };
}

function fontes(parcial: Partial<FontesCatalogo> = {}): FontesCatalogo {
  return {
    ler: vi.fn(async () => resumo(1)),
    desatualizado: vi.fn(async () => false),
    recarregar: vi.fn(async () => resumo(2)),
    ...parcial,
  };
}

describe("cache do catálogo de API", () => {
  it("primeira carga mostra carregando e depois os dados", async () => {
    const f = fontes();
    const cache = criarCacheCatalogo(f);
    const promessa = cache.garantir();
    expect(cache.estado().carregando).toBe(true);
    await promessa;
    expect(cache.estado().carregando).toBe(false);
    expect(cache.estado().dados?.tools).toHaveLength(1);
    expect(f.ler).toHaveBeenCalledTimes(1);
  });

  it("chamadas simultâneas compartilham a mesma busca", async () => {
    const f = fontes();
    const cache = criarCacheCatalogo(f);
    await Promise.all([cache.garantir(), cache.garantir(), cache.garantir()]);
    expect(f.ler).toHaveBeenCalledTimes(1);
  });

  it("com cache, só confere se está desatualizado e não relê", async () => {
    const f = fontes();
    const cache = criarCacheCatalogo(f);
    await cache.garantir();
    await cache.garantir();
    expect(f.ler).toHaveBeenCalledTimes(1);
    expect(f.desatualizado).toHaveBeenCalledTimes(1);
    expect(f.recarregar).not.toHaveBeenCalled();
    expect(cache.estado().atualizando).toBe(false);
  });

  it("desatualizado recarrega em segundo plano sem esconder o cache", async () => {
    const f = fontes({ desatualizado: vi.fn(async () => true) });
    const cache = criarCacheCatalogo(f);
    await cache.garantir();
    const promessa = cache.garantir();
    await Promise.resolve();
    await Promise.resolve();
    expect(cache.estado().atualizando).toBe(true);
    expect(cache.estado().dados?.tools).toHaveLength(1);
    await promessa;
    expect(cache.estado().atualizando).toBe(false);
    expect(cache.estado().dados?.tools).toHaveLength(2);
  });

  it("erro na recarga mantém os dados antigos", async () => {
    const f = fontes({ recarregar: vi.fn(async () => Promise.reject(new Error("falhou"))) });
    const cache = criarCacheCatalogo(f);
    await cache.garantir();
    await cache.recarregar();
    expect(cache.estado().erro).toContain("falhou");
    expect(cache.estado().dados?.tools).toHaveLength(1);
  });

  it("limpar esquece os dados e avisa os ouvintes", async () => {
    const cache = criarCacheCatalogo(fontes());
    const ouvinte = vi.fn();
    const parar = cache.assinar(ouvinte);
    await cache.garantir();
    cache.limpar();
    expect(cache.estado().dados).toBeNull();
    expect(ouvinte).toHaveBeenCalled();
    parar();
  });

  it("lerResumoCatalogo aceita objeto ou texto JSON e completa listas ausentes", () => {
    expect(lerResumoCatalogo('{"tools":[],"requests":[],"instancias":[]}').avisos).toEqual([]);
    expect(lerResumoCatalogo({ avisos: ["a"] }).tools).toEqual([]);
    expect(lerResumoCatalogo({ avisos: ["a"] }).avisos).toEqual(["a"]);
  });
});
