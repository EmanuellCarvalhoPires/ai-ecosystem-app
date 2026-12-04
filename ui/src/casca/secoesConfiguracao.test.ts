import { describe, expect, it } from "vitest";
import { SECOES_CONFIGURACAO } from "./modulos";
import {
  GRUPOS_CONFIGURACAO,
  ID_APARENCIA,
  ITENS_MENU_CONFIGURACAO,
  filtrarMenu,
  grupoDoItem,
  itemDoMenu,
  proximoIndiceMenu,
} from "./secoesConfiguracao";

describe("menu de seções de Configurações", () => {
  it("todas as seções da tela aparecem no menu, e só elas (mais a Aparência)", () => {
    const idsDoMenu = ITENS_MENU_CONFIGURACAO.map((i) => i.id).filter((id) => id !== ID_APARENCIA);
    expect([...idsDoMenu].sort()).toEqual(SECOES_CONFIGURACAO.map((s) => s.id).sort());
    expect(ITENS_MENU_CONFIGURACAO.some((i) => i.id === ID_APARENCIA && i.abreEmAba)).toBe(true);
  });

  it("os rótulos do menu batem com os de SECOES_CONFIGURACAO", () => {
    for (const secao of SECOES_CONFIGURACAO) {
      expect(itemDoMenu(secao.id)?.rotulo).toBe(secao.rotulo);
    }
  });

  it("não há id repetido e todo item tem ícone e descrição", () => {
    const ids = ITENS_MENU_CONFIGURACAO.map((i) => i.id);
    expect(new Set(ids).size).toBe(ids.length);
    for (const item of ITENS_MENU_CONFIGURACAO) {
      expect(item.icone).toBeDefined();
      expect(item.descricao.length).toBeGreaterThan(10);
    }
  });

  it("agrupa como pedido: agentes e serviços, módulos, segurança e geral", () => {
    expect(GRUPOS_CONFIGURACAO.map((g) => g.rotulo)).toEqual(["Agentes e serviços", "Módulos", "Segurança", "Geral"]);
    expect(grupoDoItem("cfg-politicas")?.rotulo).toBe("Segurança");
    expect(grupoDoItem("cfg-kanban")?.rotulo).toBe("Módulos");
    expect(grupoDoItem(ID_APARENCIA)?.rotulo).toBe("Geral");
    expect(grupoDoItem("nao-existe")).toBeUndefined();
  });

  it("filtro ignora acentos e maiúsculas e olha as palavras-chave", () => {
    expect(filtrarMenu("")).toHaveLength(GRUPOS_CONFIGURACAO.length);
    const senha = filtrarMenu("SENHA").flatMap((g) => g.itens.map((i) => i.id));
    expect(senha).toContain("cfg-seguranca");
    const indice = filtrarMenu("indice").flatMap((g) => g.itens.map((i) => i.id));
    expect(indice).toContain("cfg-indice");
    expect(filtrarMenu("zzzz-nada")).toEqual([]);
  });
});

describe("navegação por setas no menu", () => {
  it("seta para baixo e para cima dão a volta", () => {
    expect(proximoIndiceMenu(4, 0, "ArrowDown")).toBe(1);
    expect(proximoIndiceMenu(4, 3, "ArrowDown")).toBe(0);
    expect(proximoIndiceMenu(4, 0, "ArrowUp")).toBe(3);
    expect(proximoIndiceMenu(4, 2, "ArrowUp")).toBe(1);
  });

  it("sem item focado, as setas vão ao primeiro e ao último", () => {
    expect(proximoIndiceMenu(4, -1, "ArrowDown")).toBe(0);
    expect(proximoIndiceMenu(4, -1, "ArrowUp")).toBe(3);
  });

  it("Home e End vão às pontas; outras teclas são ignoradas", () => {
    expect(proximoIndiceMenu(4, 2, "Home")).toBe(0);
    expect(proximoIndiceMenu(4, 1, "End")).toBe(3);
    expect(proximoIndiceMenu(4, 1, "Enter")).toBeNull();
    expect(proximoIndiceMenu(0, 0, "ArrowDown")).toBeNull();
  });
});
