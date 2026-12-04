import { describe, expect, it } from "vitest";
import type { ItemSumario } from "../navegacao/sumario";
import {
  assinarSumario,
  esquecerSumario,
  obterEditor,
  pedirDestino,
  publicarSumario,
  registrarEditor,
  retirarDestinoPendente,
  salvarAntesDeFechar,
  salvarTodos,
  sumarioAtual,
  type ControleEditor,
  type DestinoNota,
} from "./registroEditores";
import type { Situacao } from "./salvamento";

function controle(resultado: boolean, situacao: Situacao = "limpo") {
  const c = {
    chamadas: 0,
    salvarAgora() {
      c.chamadas++;
      return Promise.resolve(resultado);
    },
    situacao: () => situacao,
    focar() {},
    irPara: () => true,
  };
  return c satisfies ControleEditor;
}

describe("registroEditores", () => {
  it("registrar e obter um editor", () => {
    const c = controle(true, "sujo");
    const cancelar = registrarEditor("a.md", c);
    expect(obterEditor("a.md")).toBe(c);
    expect(obterEditor("a.md")?.situacao()).toBe("sujo");
    expect(obterEditor("b.md")).toBeUndefined();
    cancelar();
    expect(obterEditor("a.md")).toBeUndefined();
  });

  it("cancelar o registro remove só o controle que registrou", () => {
    const primeiro = controle(true);
    const segundo = controle(true);
    const cancelarPrimeiro = registrarEditor("c.md", primeiro);
    const cancelarSegundo = registrarEditor("c.md", segundo);
    cancelarPrimeiro();
    expect(obterEditor("c.md")).toBe(segundo);
    cancelarSegundo();
    expect(obterEditor("c.md")).toBeUndefined();
  });

  it("salvar antes de fechar sem editor devolve true", async () => {
    await expect(salvarAntesDeFechar("nao-aberta.md")).resolves.toBe(true);
  });

  it("salvar antes de fechar devolve o resultado do editor", async () => {
    const falha = controle(false);
    const cancelar = registrarEditor("d.md", falha);
    await expect(salvarAntesDeFechar("d.md")).resolves.toBe(false);
    expect(falha.chamadas).toBe(1);
    cancelar();
    const sucesso = controle(true);
    const cancelar2 = registrarEditor("d.md", sucesso);
    await expect(salvarAntesDeFechar("d.md")).resolves.toBe(true);
    cancelar2();
  });

  it("salvar todos chama todos e devolve false se algum falhar", async () => {
    const a = controle(true);
    const b = controle(false);
    const c = controle(true);
    const cancelamentos = [
      registrarEditor("e1.md", a),
      registrarEditor("e2.md", b),
      registrarEditor("e3.md", c),
    ];
    await expect(salvarTodos()).resolves.toBe(false);
    expect([a.chamadas, b.chamadas, c.chamadas]).toEqual([1, 1, 1]);
    cancelamentos[1]();
    await expect(salvarTodos()).resolves.toBe(true);
    for (const cancelar of cancelamentos) cancelar();
  });

  it("pedir destino sem editor deixa pendente uma vez", () => {
    pedirDestino("f.md", { linha: 3 });
    pedirDestino("f.md", { titulo: "Seção" });
    expect(retirarDestinoPendente("f.md")).toEqual({ titulo: "Seção" });
    expect(retirarDestinoPendente("f.md")).toBeUndefined();
    expect(retirarDestinoPendente("outra.md")).toBeUndefined();
  });

  it("pedir destino com editor chama ir para", () => {
    const recebidos: DestinoNota[] = [];
    const c = { ...controle(true), irPara: (destino: DestinoNota) => recebidos.push(destino) > 0 };
    const cancelar = registrarEditor("g.md", c);
    pedirDestino("g.md", { bloco: "abc" });
    expect(recebidos).toEqual([{ bloco: "abc" }]);
    expect(retirarDestinoPendente("g.md")).toBeUndefined();
    cancelar();
  });

  it("assinar sumário recebe o atual e os próximos", () => {
    const primeiro: ItemSumario[] = [{ nivel: 1, texto: "Um", linha: 1 }];
    const segundo: ItemSumario[] = [...primeiro, { nivel: 2, texto: "Dois", linha: 5 }];
    publicarSumario("h.md", primeiro);
    const recebidos: ItemSumario[][] = [];
    const cancelar = assinarSumario("h.md", (itens) => recebidos.push(itens));
    expect(recebidos).toEqual([primeiro]);
    publicarSumario("h.md", segundo);
    publicarSumario("outra.md", []);
    expect(recebidos).toEqual([primeiro, segundo]);
    expect(sumarioAtual("h.md")).toBe(segundo);
    cancelar();
    esquecerSumario("h.md");
    expect(sumarioAtual("h.md")).toEqual([]);
  });

  it("cancelar a assinatura para de receber", () => {
    const recebidos: ItemSumario[][] = [];
    const cancelar = assinarSumario("i.md", (itens) => recebidos.push(itens));
    expect(recebidos).toEqual([]);
    publicarSumario("i.md", [{ nivel: 1, texto: "Um", linha: 1 }]);
    cancelar();
    publicarSumario("i.md", []);
    expect(recebidos).toEqual([[{ nivel: 1, texto: "Um", linha: 1 }]]);
    esquecerSumario("i.md");
  });
});
