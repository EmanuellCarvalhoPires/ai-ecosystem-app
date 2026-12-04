import { beforeEach, describe, expect, it } from "vitest";
import { pastasParaMostrar } from "../arquivos/arvore";
import { ehToolDeInterface, lerAcaoInterface, proximoNumeroDePedido, TOOLS_DE_INTERFACE, VISOES_DO_PAINEL } from "./apiInterface";
import { quadrosDoDestaque } from "./destaque";
import {
  assinarPedidoKanban,
  consumirPedidoKanban,
  lerPedidoKanban,
  pedidoEhDoQuadro,
  pedirKanban,
  reiniciarPedidosKanban,
} from "./pedidoKanban";

describe("lerAcaoInterface", () => {
  it("aceita cada ação que o backend emite", () => {
    expect(lerAcaoInterface({ acao: "destacar", caminho: "A/b.md", eh_pasta: false })).toEqual({
      acao: "destacar",
      caminho: "A/b.md",
      eh_pasta: false,
    });
    expect(lerAcaoInterface({ acao: "destacar", caminho: "A", eh_pasta: true })).toMatchObject({ eh_pasta: true });
    expect(lerAcaoInterface({ acao: "abrir_arquivo", caminho: "A/b.pdf" })).toEqual({ acao: "abrir_arquivo", caminho: "A/b.pdf" });
    expect(lerAcaoInterface({ acao: "abrir_pasta", caminho: "A" })).toEqual({ acao: "abrir_pasta", caminho: "A" });
    expect(lerAcaoInterface({ acao: "abrir_kanban", quadro: "Q.md", ticket: "Cards/T.md", coluna: null })).toEqual({
      acao: "abrir_kanban",
      quadro: "Q.md",
      ticket: "Cards/T.md",
      coluna: null,
    });
    expect(lerAcaoInterface({ acao: "abrir_tela", tela: "stickynotes" })).toEqual({ acao: "abrir_tela", tela: "stickynotes" });
    expect(lerAcaoInterface({ acao: "preencher_busca", texto: "contrato" })).toEqual({ acao: "preencher_busca", texto: "contrato" });
  });

  it("recusa forma errada, campo vazio e tela desconhecida", () => {
    for (const ruim of [
      null,
      "texto",
      42,
      {},
      { acao: "formatar" },
      { acao: "destacar" },
      { acao: "destacar", caminho: "  " },
      { acao: "abrir_arquivo", caminho: 3 },
      { acao: "abrir_kanban", ticket: "x" },
      { acao: "abrir_tela", tela: "foguete" },
      { acao: "preencher_busca", texto: "" },
    ]) {
      expect(lerAcaoInterface(ruim)).toBeNull();
    }
  });

  it("as visões do painel são telas conhecidas", () => {
    for (const visao of VISOES_DO_PAINEL) {
      expect(lerAcaoInterface({ acao: "abrir_tela", tela: visao })).not.toBeNull();
    }
  });
});

describe("tools de interface", () => {
  it("reconhece só as sete tools", () => {
    expect(TOOLS_DE_INTERFACE).toHaveLength(7);
    expect(ehToolDeInterface("abrir_no_windows")).toBe(true);
    expect(ehToolDeInterface("ler")).toBe(false);
  });

  it("o número de pedido só cresce", () => {
    const a = proximoNumeroDePedido();
    const b = proximoNumeroDePedido();
    expect(b).toBeGreaterThan(a);
  });
});

describe("pastasParaMostrar", () => {
  it("expande as pastas de cima e, se pedido, a própria pasta", () => {
    expect(pastasParaMostrar("A/B/c.md", false)).toEqual(["A", "A/B"]);
    expect(pastasParaMostrar("A/B", false)).toEqual(["A"]);
    expect(pastasParaMostrar("A/B", true)).toEqual(["A", "A/B"]);
    expect(pastasParaMostrar("c.md", false)).toEqual([]);
    expect(pastasParaMostrar("A", true)).toEqual(["A"]);
  });
});

describe("quadrosDoDestaque", () => {
  it("termina transparente e acompanha o movimento reduzido", () => {
    const normal = quadrosDoDestaque({ reduzido: false, comFundo: true });
    const reduzido = quadrosDoDestaque({ reduzido: true, comFundo: true });
    expect(normal.at(-1)).toMatchObject({ backgroundColor: "transparent", offset: 1 });
    expect(reduzido.at(-1)).toMatchObject({ backgroundColor: "transparent", offset: 1 });
    // O anel que se abre só existe com movimento: com movimento reduzido o destaque fica parado.
    expect(String(normal[0].boxShadow)).toContain("6px");
    expect(String(reduzido[0].boxShadow)).not.toContain("6px");
    // O destaque tem forma (barra e anel), não só cor.
    expect(String(normal[1].boxShadow)).toContain("inset 3px 0 0 var(--accent)");
  });

  it("sem fundo (coluna do Kanban), não mexe na cor de fundo do elemento", () => {
    for (const quadro of quadrosDoDestaque({ reduzido: false, comFundo: false })) {
      expect(quadro).not.toHaveProperty("backgroundColor");
    }
  });
});

describe("pedido do Kanban", () => {
  beforeEach(() => reiniciarPedidosKanban());

  it("guarda o pedido, avisa quem espera e some depois de consumido", () => {
    let avisos = 0;
    const parar = assinarPedidoKanban(() => (avisos += 1));
    expect(lerPedidoKanban()).toBeNull();
    pedirKanban({ quadro: "Projetos/App/Kanban.md", ticket: "Cards/AIE-72.md", coluna: "Em Andamento" });
    const pedido = lerPedidoKanban();
    expect(pedido).toMatchObject({ ticket: "Cards/AIE-72.md", coluna: "Em Andamento", n: 1 });
    expect(avisos).toBe(1);
    // Consumir um número velho não apaga o pedido atual.
    consumirPedidoKanban(99);
    expect(lerPedidoKanban()).not.toBeNull();
    consumirPedidoKanban(1);
    expect(lerPedidoKanban()).toBeNull();
    expect(avisos).toBe(2);
    parar();
    pedirKanban({ quadro: "Q.md", ticket: null, coluna: null });
    expect(avisos).toBe(2);
  });

  it("pedido repetido ganha número novo e o quadro é comparado sem barras nem caixa", () => {
    pedirKanban({ quadro: "A/Q.md", ticket: null, coluna: null });
    pedirKanban({ quadro: "A/Q.md", ticket: null, coluna: null });
    const pedido = lerPedidoKanban();
    expect(pedido?.n).toBe(2);
    expect(pedidoEhDoQuadro(pedido, "a\\q.md")).toBe(true);
    expect(pedidoEhDoQuadro(pedido, "outro.md")).toBe(false);
    expect(pedidoEhDoQuadro(null, "a/q.md")).toBe(false);
  });
});
