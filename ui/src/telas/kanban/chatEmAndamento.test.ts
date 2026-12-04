import { describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(() => Promise.resolve(() => undefined)) }));
vi.mock("./apiKanban", () => ({ kanbanChatListarEmAndamento: vi.fn(() => Promise.resolve([])) }));

import { criarRegistroChatEmAndamento } from "./chatEmAndamento";

describe("registro de chat em andamento (AIE-82)", () => {
  it("marca e desmarca um ticket e avisa os assinantes só quando muda", () => {
    const registro = criarRegistroChatEmAndamento();
    const ouvinte = vi.fn();
    registro.assinar(ouvinte);

    expect(registro.marcar("t/a.md", true)).toBe(true);
    expect(registro.tem("t/a.md")).toBe(true);
    expect(registro.marcar("t/a.md", true)).toBe(false);
    expect(ouvinte).toHaveBeenCalledTimes(1);

    expect(registro.marcar("t/a.md", false)).toBe(true);
    expect(registro.tem("t/a.md")).toBe(false);
    expect(ouvinte).toHaveBeenCalledTimes(2);
  });

  it("entrega um novo conjunto a cada mudança e mantém o anterior intacto", () => {
    const registro = criarRegistroChatEmAndamento();
    const antes = registro.obter();
    registro.marcar("t/a.md", true);
    expect(registro.obter()).not.toBe(antes);
    expect(antes.size).toBe(0);
  });

  it("troca todo o conjunto pela leitura inicial do backend sem avisar à toa", () => {
    const registro = criarRegistroChatEmAndamento();
    const ouvinte = vi.fn();
    registro.assinar(ouvinte);
    registro.definirTodos(["t/a.md", "t/b.md"]);
    expect(ouvinte).toHaveBeenCalledTimes(1);
    registro.definirTodos(["t/b.md", "t/a.md"]);
    expect(ouvinte).toHaveBeenCalledTimes(1);
    registro.definirTodos([]);
    expect(registro.tem("t/a.md")).toBe(false);
    expect(ouvinte).toHaveBeenCalledTimes(2);
  });

  it("deixa de avisar quem cancelou a assinatura", () => {
    const registro = criarRegistroChatEmAndamento();
    const ouvinte = vi.fn();
    const sair = registro.assinar(ouvinte);
    sair();
    registro.marcar("t/a.md", true);
    expect(ouvinte).not.toHaveBeenCalled();
  });
});
