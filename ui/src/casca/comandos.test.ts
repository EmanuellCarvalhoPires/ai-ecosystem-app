import { afterEach, describe, expect, it, vi } from "vitest";
import {
  CHAVE_RECENTES_COMANDOS,
  executarComando,
  filtrarComandos,
  lerRecentes,
  listarComandos,
  registrarComandos,
  registrarUso,
  type Comando,
} from "./comandos";

/** Monta um comando que não faz nada. */
function cmd(id: string, rotulo: string, executar: () => void = () => {}): Comando {
  return { id, rotulo, executar };
}

const cancelamentos: (() => void)[] = [];

afterEach(() => {
  while (cancelamentos.length > 0) cancelamentos.pop()?.();
});

describe("grupos e sinônimos", () => {
  it("ordena por grupo e deixa os sem grupo por último", () => {
    cancelamentos.push(
      registrarComandos([
        cmd("x", "Alfa"),
        { ...cmd("b", "Beta"), grupo: "Aparência" },
        { ...cmd("a", "Zeta"), grupo: "Arquivo" },
        { ...cmd("c", "Aba"), grupo: "Aparência" },
      ]),
    );
    expect(listarComandos().map((c) => c.id)).toEqual(["c", "b", "a", "x"]);
  });

  it("acha o comando pelo sinônimo", () => {
    const escuro: Comando = { ...cmd("escuro", "Usar o modo escuro"), sinonimos: ["tema"] };
    const outro = cmd("abrir", "Abrir nota");
    expect(filtrarComandos([escuro, outro], "tema", []).map((c) => c.id)).toEqual(["escuro"]);
  });
});

describe("comandos", () => {
  it("registra e lista em ordem alfabética", () => {
    cancelamentos.push(registrarComandos([cmd("z", "Zebra"), cmd("a", "Ábaco"), cmd("m", "Mesa")]));
    expect(listarComandos().map((c) => c.rotulo)).toEqual(["Ábaco", "Mesa", "Zebra"]);
    expect(CHAVE_RECENTES_COMANDOS).toBe("aie2.comandos.recentes");
  });

  it("cancelar remove só a própria lista", () => {
    const cancelarA = registrarComandos([cmd("a", "A")]);
    cancelamentos.push(registrarComandos([cmd("b", "B")]));
    cancelarA();
    expect(listarComandos().map((c) => c.id)).toEqual(["b"]);
    expect(executarComando("a")).toBe(false);
  });

  it("id repetido vale o último", () => {
    const primeiro = vi.fn();
    const segundo = vi.fn();
    cancelamentos.push(registrarComandos([cmd("x", "Primeiro", primeiro)]));
    cancelamentos.push(registrarComandos([cmd("x", "Segundo", segundo)]));
    expect(listarComandos()).toHaveLength(1);
    expect(executarComando("x")).toBe(true);
    expect(segundo).toHaveBeenCalledTimes(1);
    expect(primeiro).not.toHaveBeenCalled();
  });

  it("filtra com consulta pela pontuação", () => {
    const lista = [
      cmd("a", "Abrir nota"),
      cmd("b", "Nova nota"),
      cmd("c", "Mostrar tags"),
      cmd("d", "Buscar no cofre"),
    ];
    // "n" e "t": só "Abrir nota" (9 pontos) e "Nova nota" (4 pontos) têm as duas em ordem.
    const r = filtrarComandos(lista, "nt", []).map((c) => c.id);
    expect(r).toEqual(["a", "b"]);
    expect(filtrarComandos(lista, "zzz", [])).toEqual([]);
  });

  it("sem consulta mostra os recentes primeiro", () => {
    const lista = [cmd("a", "A"), cmd("b", "B"), cmd("c", "C"), cmd("d", "D")];
    const r = filtrarComandos(lista, "", ["c", "inexistente", "a"]).map((x) => x.id);
    expect(r).toEqual(["c", "a", "b", "d"]);
    expect(filtrarComandos(lista, "  ", []).map((x) => x.id)).toEqual(["a", "b", "c", "d"]);
  });

  it("registrar uso limita em dez", () => {
    let recentes: string[] = [];
    for (let i = 0; i < 12; i++) recentes = registrarUso(recentes, `c${i}`);
    expect(recentes).toHaveLength(10);
    expect(recentes[0]).toBe("c11");
    recentes = registrarUso(recentes, "c5");
    expect(recentes[0]).toBe("c5");
    expect(recentes.filter((r) => r === "c5")).toHaveLength(1);
    expect(lerRecentes(JSON.stringify(recentes))).toEqual(recentes);
    expect(lerRecentes(null)).toEqual([]);
    expect(lerRecentes("lixo")).toEqual([]);
    expect(lerRecentes('{"a":1}')).toEqual([]);
  });
});
