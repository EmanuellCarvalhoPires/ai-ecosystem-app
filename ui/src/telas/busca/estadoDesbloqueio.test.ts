import { describe, expect, it } from "vitest";
import type { PedidoDesbloqueio } from "./apiBusca";
import {
  erroDoDesbloqueio,
  juntarPedidosDesbloqueio,
  podeDesbloquear,
  semPedidoDesbloqueio,
} from "./estadoDesbloqueio";

const pedido = (id: string): PedidoDesbloqueio => ({ id, id_conversa: "c1", tool: "jira_get_issue" });

describe("estadoDesbloqueio", () => {
  it("junta pedidos sem repetir o mesmo id", () => {
    const a = [pedido("1")];
    expect(juntarPedidosDesbloqueio(a, [pedido("1")])).toBe(a);
    expect(juntarPedidosDesbloqueio(a, [pedido("2"), pedido("2")]).map((p) => p.id)).toEqual(["1", "2"]);
  });

  it("tira só o pedido resolvido", () => {
    const lista = [pedido("1"), pedido("2")];
    expect(semPedidoDesbloqueio(lista, "1").map((p) => p.id)).toEqual(["2"]);
    expect(semPedidoDesbloqueio(lista, "9")).toBe(lista);
  });

  it("só deixa desbloquear com senha e sem tentativa em andamento", () => {
    expect(podeDesbloquear("", false)).toBe(false);
    expect(podeDesbloquear("abc", true)).toBe(false);
    expect(podeDesbloquear("abc", false)).toBe(true);
  });

  it("mostra a mensagem do app ou uma padrão", () => {
    expect(erroDoDesbloqueio("Senha incorreta.")).toBe("Senha incorreta.");
    expect(erroDoDesbloqueio("  ")).toMatch(/Tente de novo/);
  });
});
