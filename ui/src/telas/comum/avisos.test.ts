import { afterEach, describe, expect, it, vi } from "vitest";
import { avisar, DURACAO_PADRAO_AVISO_MS, inscrever, lerAvisos, limparAvisos, remover } from "./avisos";

afterEach(() => {
  limparAvisos();
  vi.useRealTimers();
});

describe("avisos: fila, duração e remoção", () => {
  it("enfileira avisos na ordem, notifica inscritos e permite desinscrever", () => {
    const ouvinte = vi.fn();
    const parar = inscrever(ouvinte);

    const id1 = avisar("Quadro salvo");
    const id2 = avisar("Ticket criado", { tipo: "sucesso" });

    expect(id1).not.toBe(id2);
    expect(lerAvisos().map((a) => a.texto)).toEqual(["Quadro salvo", "Ticket criado"]);
    expect(lerAvisos()[1]?.tipo).toBe("sucesso");
    expect(ouvinte).toHaveBeenCalledTimes(2);

    parar();
    avisar("Terceiro");
    expect(ouvinte).toHaveBeenCalledTimes(2);
  });

  it("remove automaticamente após a duração padrão de 4000 ms", () => {
    vi.useFakeTimers();
    avisar("Temporário");
    expect(lerAvisos()).toHaveLength(1);
    expect(lerAvisos()[0]?.duracaoMs).toBe(DURACAO_PADRAO_AVISO_MS);
    expect(DURACAO_PADRAO_AVISO_MS).toBe(4000);

    vi.advanceTimersByTime(3999);
    expect(lerAvisos()).toHaveLength(1);

    vi.advanceTimersByTime(1);
    expect(lerAvisos()).toHaveLength(0);
  });

  it("mantém aviso fixo quando duracaoMs é 0", () => {
    vi.useFakeTimers();
    const id = avisar("Aguardando sincronização", { duracaoMs: 0 });

    vi.advanceTimersByTime(60_000);
    expect(lerAvisos()).toHaveLength(1);
    expect(lerAvisos()[0]?.id).toBe(id);

    remover(id);
    expect(lerAvisos()).toHaveLength(0);
  });

  it("atualiza aviso de progresso pelo id e agenda fechamento ao concluir", () => {
    vi.useFakeTimers();
    const id = avisar("Enviando anexo...", { tipo: "progresso", progresso: 25 });
    expect(lerAvisos()).toHaveLength(1);
    expect(lerAvisos()[0]).toMatchObject({
      id,
      texto: "Enviando anexo...",
      tipo: "progresso",
      duracaoMs: 0,
      progresso: 25,
    });

    vi.advanceTimersByTime(10_000);
    expect(lerAvisos()).toHaveLength(1);

    avisar("Enviando anexo... 80%", { id, progresso: 80 });
    expect(lerAvisos()).toHaveLength(1);
    expect(lerAvisos()[0]).toMatchObject({ id, texto: "Enviando anexo... 80%", progresso: 80 });

    avisar("Anexo enviado.", { id, tipo: "sucesso", duracaoMs: 2000, progresso: 100 });
    expect(lerAvisos()).toHaveLength(1);
    expect(lerAvisos()[0]?.tipo).toBe("sucesso");

    vi.advanceTimersByTime(2000);
    expect(lerAvisos()).toHaveLength(0);
  });

  it("ignora remoção de id inexistente sem notificar", () => {
    const ouvinte = vi.fn();
    inscrever(ouvinte);
    remover("nao-existe");
    expect(ouvinte).not.toHaveBeenCalled();
  });
});
