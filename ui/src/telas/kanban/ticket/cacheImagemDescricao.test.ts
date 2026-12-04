import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  VALIDADE_SEM_USO_MS,
  adquirirImagemDescricao,
  chaveImagemDescricao,
  limparCacheImagensDescricao,
  urlImagemEmCache,
} from "./cacheImagemDescricao";

let contador = 0;

beforeEach(() => {
  vi.useFakeTimers();
  contador = 0;
  vi.stubGlobal("URL", {
    createObjectURL: vi.fn(() => `blob:img-${++contador}`),
    revokeObjectURL: vi.fn(),
  });
});

afterEach(() => {
  limparCacheImagensDescricao();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe("cache de imagens da descrição (AIE-65)", () => {
  it("remontar o componente reaproveita a leitura e a URL", async () => {
    const carregar = vi.fn(async () => new Blob(["x"]));
    const chave = chaveImagemDescricao("T.md", "a.png");

    const primeira = adquirirImagemDescricao(chave, carregar);
    expect(await primeira.promessa).toBe("blob:img-1");
    primeira.liberar(); // desmontou

    expect(urlImagemEmCache(chave)).toBe("blob:img-1"); // a remontagem já nasce com a URL
    const segunda = adquirirImagemDescricao(chave, carregar);
    expect(await segunda.promessa).toBe("blob:img-1");
    expect(carregar).toHaveBeenCalledTimes(1);
    expect(URL.createObjectURL).toHaveBeenCalledTimes(1);
  });

  it("libera a URL só depois de um tempo sem uso", async () => {
    const chave = chaveImagemDescricao("T.md", "a.png");
    const concessao = adquirirImagemDescricao(chave, async () => new Blob(["x"]));
    await concessao.promessa;
    concessao.liberar();

    vi.advanceTimersByTime(VALIDADE_SEM_USO_MS - 1);
    expect(URL.revokeObjectURL).not.toHaveBeenCalled();
    vi.advanceTimersByTime(2);
    expect(URL.revokeObjectURL).toHaveBeenCalledWith("blob:img-1");
    expect(urlImagemEmCache(chave)).toBeNull();
  });

  it("não libera enquanto alguém ainda usa", async () => {
    const chave = chaveImagemDescricao("T.md", "a.png");
    const a = adquirirImagemDescricao(chave, async () => new Blob(["x"]));
    const b = adquirirImagemDescricao(chave, async () => new Blob(["x"]));
    await a.promessa;
    a.liberar();
    vi.advanceTimersByTime(VALIDADE_SEM_USO_MS * 2);
    expect(URL.revokeObjectURL).not.toHaveBeenCalled();
    b.liberar();
  });

  it("uma leitura que falhou não fica guardada", async () => {
    const chave = chaveImagemDescricao("T.md", "a.png");
    const carregar = vi
      .fn<() => Promise<Blob>>()
      .mockRejectedValueOnce(new Error("sumiu"))
      .mockResolvedValueOnce(new Blob(["x"]));
    const falha = adquirirImagemDescricao(chave, carregar);
    await expect(falha.promessa).rejects.toThrow("sumiu");
    falha.liberar();
    const nova = adquirirImagemDescricao(chave, carregar);
    expect(await nova.promessa).toBe("blob:img-1");
  });
});
