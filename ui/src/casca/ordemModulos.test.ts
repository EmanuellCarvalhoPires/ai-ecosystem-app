import { describe, expect, it } from "vitest";
import { IDS_MODULOS, MODULOS } from "./modulos";
import {
  aplicarOrdem,
  deslocamentosDoArraste,
  destinoDoArraste,
  ID_NOTAS,
  moverItem,
  ordemParaSalvar,
  ordemPersonalizada,
  posicionarNovoAntes,
  posicionarNovoDepois,
} from "./ordemModulos";

const PADRAO = ["notas", "status", "grafo", "inspector", "segredos"] as const;

describe("posicionarNovoDepois", () => {
  const TOPO = ["notas", "busca-ia", "status", "grafo"] as const;

  it("põe a Busca com IA logo depois de Notas numa ordem salva antiga", () => {
    const salva = ["grafo", "notas", "status"];
    const aplicada = aplicarOrdem(TOPO, salva);
    expect(aplicada).toEqual(["grafo", "notas", "status", "busca-ia"]);
    expect(posicionarNovoDepois(aplicada, salva, "busca-ia", "notas")).toEqual(["grafo", "notas", "busca-ia", "status"]);
  });

  it("com Notas por último, o novo fica no fim", () => {
    const salva = ["status", "grafo", "notas"];
    expect(posicionarNovoDepois(aplicarOrdem(TOPO, salva), salva, "busca-ia", "notas")).toEqual([
      "status",
      "grafo",
      "notas",
      "busca-ia",
    ]);
  });

  it("respeita a ordem salva que já conhece o novo e a ordem padrão", () => {
    const salva = ["status", "busca-ia", "notas", "grafo"];
    expect(posicionarNovoDepois(aplicarOrdem(TOPO, salva), salva, "busca-ia", "notas")).toEqual(salva);
    expect(posicionarNovoDepois([...TOPO], [], "busca-ia", "notas")).toEqual([...TOPO]);
  });

  it("sem a referência no grupo, devolve a lista igual", () => {
    expect(posicionarNovoDepois(["busca-ia", "status"], ["status"], "busca-ia", "notas")).toEqual(["busca-ia", "status"]);
  });
});

describe("posicionarNovoAntes", () => {
  const BASE = ["relatorio", "aprovacoes", "configuracoes"] as const;

  it("põe o módulo novo antes da referência numa ordem salva antiga", () => {
    const salva = ["configuracoes", "aprovacoes"];
    const aplicada = aplicarOrdem(BASE, salva);
    expect(aplicada).toEqual(["configuracoes", "aprovacoes", "relatorio"]);
    expect(posicionarNovoAntes(aplicada, salva, "relatorio", "aprovacoes")).toEqual([
      "configuracoes",
      "relatorio",
      "aprovacoes",
    ]);
  });

  it("respeita a ordem salva que já conhece o módulo e a ordem padrão", () => {
    const salva = ["aprovacoes", "configuracoes", "relatorio"];
    expect(posicionarNovoAntes(aplicarOrdem(BASE, salva), salva, "relatorio", "aprovacoes")).toEqual(salva);
    expect(posicionarNovoAntes([...BASE], [], "relatorio", "aprovacoes")).toEqual([...BASE]);
  });
});

describe("aplicarOrdem", () => {
  it("sem ordem salva, mantém a ordem padrão", () => {
    expect(aplicarOrdem(PADRAO, [])).toEqual([...PADRAO]);
  });

  it("aplica a ordem salva", () => {
    expect(aplicarOrdem(PADRAO, ["segredos", "notas", "inspector", "grafo", "status"])).toEqual([
      "segredos",
      "notas",
      "inspector",
      "grafo",
      "status",
    ]);
  });

  it("módulos novos, ausentes da ordem salva, entram no fim na ordem padrão", () => {
    expect(aplicarOrdem(PADRAO, ["grafo", "status"])).toEqual(["grafo", "status", "notas", "inspector", "segredos"]);
  });

  it("ids salvos que não existem mais são ignorados", () => {
    expect(aplicarOrdem(PADRAO, ["removido", "grafo", "outro-removido", "notas"])).toEqual([
      "grafo",
      "notas",
      "status",
      "inspector",
      "segredos",
    ]);
  });

  it("ignora ids repetidos na ordem salva", () => {
    expect(aplicarOrdem(PADRAO, ["grafo", "grafo", "status"])).toEqual(["grafo", "status", "notas", "inspector", "segredos"]);
  });

  it("filtra por grupo: ids de outro grupo não entram", () => {
    const base = ["aprovacoes", "configuracoes"] as const;
    expect(aplicarOrdem(base, ["status", "configuracoes", "grafo", "aprovacoes"])).toEqual(["configuracoes", "aprovacoes"]);
  });

  it("não altera as listas de entrada", () => {
    const salva = ["grafo"];
    aplicarOrdem(PADRAO, salva);
    expect(salva).toEqual(["grafo"]);
    expect(PADRAO).toEqual(["notas", "status", "grafo", "inspector", "segredos"]);
  });
});

describe("ordemPersonalizada e restaurar o padrão", () => {
  it("ordem vazia ou igual ao padrão não é personalizada", () => {
    expect(ordemPersonalizada([], PADRAO)).toBe(false);
    expect(ordemPersonalizada([...PADRAO], PADRAO)).toBe(false);
  });

  it("ordem salva só com ids desconhecidos não é personalizada", () => {
    expect(ordemPersonalizada(["removido"], PADRAO)).toBe(false);
  });

  it("detecta a ordem diferente do padrão em qualquer grupo", () => {
    expect(ordemPersonalizada(["grafo", "status"], PADRAO)).toBe(true);
    expect(ordemPersonalizada(["b", "a"], ["x"], ["a", "b"])).toBe(true);
  });

  it("restaurar o padrão é salvar a lista vazia e volta à ordem original", () => {
    const restaurada: string[] = [];
    expect(aplicarOrdem(PADRAO, restaurada)).toEqual([...PADRAO]);
    expect(ordemPersonalizada(restaurada, PADRAO)).toBe(false);
  });
});

describe("moverItem e ordemParaSalvar", () => {
  it("move para a frente e para trás", () => {
    expect(moverItem(["a", "b", "c", "d"], 0, 2)).toEqual(["b", "c", "a", "d"]);
    expect(moverItem(["a", "b", "c", "d"], 3, 1)).toEqual(["a", "d", "b", "c"]);
  });

  it("fora do intervalo ou sem mudança devolve cópia igual", () => {
    const lista = ["a", "b"];
    expect(moverItem(lista, 0, 0)).toEqual(["a", "b"]);
    expect(moverItem(lista, 0, 5)).toEqual(["a", "b"]);
    expect(moverItem(lista, -1, 1)).toEqual(["a", "b"]);
    expect(moverItem(lista, 0, 0)).not.toBe(lista);
  });

  it("junta os grupos na ordem recebida", () => {
    expect(ordemParaSalvar(["b", "a"], ["d", "c"])).toEqual(["b", "a", "d", "c"]);
  });
});

describe("arraste", () => {
  const topos = [0, 40, 80, 120];
  const centros = [17, 57, 97, 137];

  it("destino é o item de centro mais próximo", () => {
    expect(destinoDoArraste(centros, 20)).toBe(0);
    expect(destinoDoArraste(centros, 80)).toBe(2);
    expect(destinoDoArraste(centros, 500)).toBe(3);
    expect(destinoDoArraste(centros, -500)).toBe(0);
    expect(destinoDoArraste([], 10)).toBe(0);
  });

  it("arrastar para baixo faz os itens do caminho subirem um lugar", () => {
    expect(deslocamentosDoArraste(topos, 0, 2)).toEqual([0, -40, -40, 0]);
  });

  it("arrastar para cima faz os itens do caminho descerem um lugar", () => {
    expect(deslocamentosDoArraste(topos, 3, 1)).toEqual([0, 40, 40, 0]);
  });

  it("sem mudar de lugar, nada se desloca", () => {
    expect(deslocamentosDoArraste(topos, 2, 2)).toEqual([0, 0, 0, 0]);
  });
});

describe("integração com o registro de módulos", () => {
  it("ordem salva com todos os ids reordena a barra sem perder módulos", () => {
    const topo = MODULOS.filter((m) => m.naBarra && m.posicao === "topo").map((m) => m.id);
    const grupo = [ID_NOTAS, ...topo];
    const invertida = [...grupo].reverse();
    const aplicada = aplicarOrdem(grupo, invertida);
    expect(aplicada).toEqual(invertida);
    expect(new Set(aplicada).size).toBe(grupo.length);
    expect(IDS_MODULOS).toContain("status");
  });
});
