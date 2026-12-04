import { describe, expect, it } from "vitest";
import type { Grafo } from "./apiNavegacao";
import {
  ajustarAoConteudo,
  centralizarNoNo,
  construirAdjacencia,
  escolherRotulos,
  filtrarNosPorTexto,
  grupoDoNo,
  lerOpcoesGrafoSalvas,
  noEm,
  OPCOES_PADRAO_GRAFO,
  ordenarNosParaLista,
  PADROES_FORCAS,
  padraoForcasAtivo,
  paraMundo,
  paraTela,
  prepararGrafo,
  proximoNoNaLista,
  raioDoNo,
  valoresDoPadraoForcas,
  vizinhosDe,
  zoomEm,
  type NoSimulado,
  type RotuloEscolhido,
} from "./grafo";

function no(id: string, x: number, y: number, grau = 0): NoSimulado {
  return { id, rotulo: id, tipo: "nota", grau, x, y };
}

describe("grafo", () => {
  it("raio do nó cresce com o grau e tem limite", () => {
    expect(raioDoNo(0)).toBe(3);
    expect(raioDoNo(4)).toBeGreaterThan(raioDoNo(1));
    expect(raioDoNo(1)).toBeGreaterThan(raioDoNo(0));
    expect(raioDoNo(1_000_000)).toBe(12);
  });

  it("vizinhos em qualquer sentido", () => {
    const arestas = [
      { de: "a", para: "b" },
      { de: "c", para: "a" },
      { de: "d", para: "e" },
    ];
    expect(vizinhosDe(arestas, "a")).toEqual(new Set(["b", "c"]));
    expect(vizinhosDe(arestas, "e")).toEqual(new Set(["d"]));
    expect(vizinhosDe(arestas, "z").size).toBe(0);
  });

  it("acha o nó sob o ponto", () => {
    const nos = [no("a", 0, 0), no("b", 100, 0), no("c", 103, 0)];
    const t = { x: 10, y: 20, k: 2 };
    // O nó "b" está em (210, 20) na tela.
    expect(noEm(nos, paraTela({ x: 100, y: 0 }, t), t)?.id).toBe("b");
    // Entre "b" e "c", vence o mais próximo.
    expect(noEm(nos, paraTela({ x: 102, y: 0 }, t), t)?.id).toBe("c");
    expect(paraMundo(paraTela({ x: 7, y: -3 }, t), t)).toEqual({ x: 7, y: -3 });
  });

  it("não acha nó longe do ponto", () => {
    const nos = [no("a", 0, 0)];
    const t = { x: 0, y: 0, k: 1 };
    expect(noEm(nos, { x: 50, y: 50 }, t)).toBeNull();
    expect(noEm([], { x: 0, y: 0 }, t)).toBeNull();
    // Fora do raio (3) mais a folga (2).
    expect(noEm(nos, { x: 5.5, y: 0 }, t)).toBeNull();
  });

  it("ajusta ao conteúdo centralizando", () => {
    const nos = [no("a", -100, -50), no("b", 100, 50)];
    const t = ajustarAoConteudo(nos, 480, 280);
    // (480 - 80) / 200 = 2 e (280 - 80) / 100 = 2.
    expect(t.k).toBeCloseTo(2);
    // O centro do conteúdo (0, 0) cai no centro da área.
    expect(paraTela({ x: 0, y: 0 }, t)).toEqual({ x: 240, y: 140 });
    expect(ajustarAoConteudo([], 800, 600)).toEqual({ x: 400, y: 300, k: 1 });
    // Um só nó: escala limitada a 4.
    expect(ajustarAoConteudo([no("a", 10, 10)], 800, 600).k).toBe(4);
    // Conteúdo enorme: escala limitada a 0.1.
    expect(ajustarAoConteudo([no("a", 0, 0), no("b", 1_000_000, 0)], 800, 600).k).toBe(0.1);
  });

  it("zoom mantém o ponto parado e respeita os limites", () => {
    const t = { x: 30, y: 40, k: 1 };
    const ponto = { x: 200, y: 150 };
    const antes = paraMundo(ponto, t);
    const novo = zoomEm(t, ponto, 2);
    expect(novo.k).toBe(2);
    const depois = paraMundo(ponto, novo);
    expect(depois.x).toBeCloseTo(antes.x);
    expect(depois.y).toBeCloseTo(antes.y);
    expect(zoomEm(t, ponto, 1000).k).toBe(4);
    expect(zoomEm(t, ponto, 0.0001).k).toBe(0.1);
  });

  it("prepara o grafo sem alterar a entrada", () => {
    const grafo: Grafo = {
      nos: [
        { id: "a.md", rotulo: "a", tipo: "nota", grau: 1 },
        { id: "b.md", rotulo: "b", tipo: "nota", grau: 1 },
      ],
      arestas: [{ de: "a.md", para: "b.md" }],
      truncado: false,
    };
    const copia = JSON.parse(JSON.stringify(grafo)) as Grafo;
    const { nos, arestas } = prepararGrafo(grafo);
    expect(nos).toHaveLength(2);
    expect(arestas[0]).toMatchObject({ de: "a.md", para: "b.md", source: "a.md", target: "b.md" });
    nos[0]!.x = 5;
    arestas[0]!.source = nos[0]!;
    expect(grafo).toEqual(copia);
    expect(nos[0]).not.toBe(grafo.nos[0]);
  });
});

/** Retângulos dos rótulos escolhidos, para conferir a sobreposição. */
function retangulos(rotulos: RotuloEscolhido[]) {
  return rotulos.map((r) => ({
    esquerda: r.x - r.largura / 2,
    direita: r.x + r.largura / 2,
    topo: r.y,
    base: r.y + r.altura,
  }));
}

const VISTA = { x: 0, y: 0, k: 1 };
const medir50 = () => 50;

describe("grafo: adjacência, rótulos, filtros e opções", () => {
  it("adjacência liga os dois sentidos", () => {
    const adjacencia = construirAdjacencia([
      { de: "a", para: "b" },
      { de: "c", para: "a" },
      { de: "x", para: "x" },
    ]);
    expect(adjacencia.get("a")).toEqual(new Set(["b", "c"]));
    expect(adjacencia.get("b")).toEqual(new Set(["a"]));
    expect(adjacencia.get("c")).toEqual(new Set(["a"]));
    // Laço não conta como vizinhança.
    expect(adjacencia.has("x")).toBe(false);
  });

  it("rótulos do hover limitam os vizinhos", () => {
    const hub = no("hub", 1000, 1000, 100);
    const vizinhos: NoSimulado[] = [];
    for (let i = 0; i < 40; i++) {
      const angulo = (i / 40) * Math.PI * 2;
      vizinhos.push(no(`n${i}`, 1000 + 600 * Math.cos(angulo), 1000 + 600 * Math.sin(angulo), i + 1));
    }
    const outros = [no("o1", 100, 100, 99), no("o2", 1900, 1900, 98)];
    const rotulos = escolherRotulos({
      nos: [hub, ...vizinhos, ...outros],
      t: VISTA,
      largura: 2000,
      altura: 2000,
      limiteVisibilidade: 0,
      hover: "hub",
      vizinhos: new Set(vizinhos.map((n) => n.id)),
      medir: medir50,
    });
    // O nó sob o mouse e só os 12 vizinhos de maior grau (n39 a n28); os outros nós não ganham rótulo.
    expect(rotulos).toHaveLength(13);
    expect(rotulos[0]?.id).toBe("hub");
    const esperados = new Set(Array.from({ length: 12 }, (_, i) => `n${39 - i}`));
    expect(new Set(rotulos.slice(1).map((r) => r.id))).toEqual(esperados);
  });

  it("rótulos não se sobrepõem", () => {
    const nos: NoSimulado[] = [];
    for (let i = 0; i < 100; i++) nos.push(no(`n${i}`, 500 + (i % 10) * 15, 500 + Math.floor(i / 10) * 15, 5));
    const rotulos = escolherRotulos({
      nos,
      t: VISTA,
      largura: 2000,
      altura: 2000,
      limiteVisibilidade: 0,
      hover: null,
      vizinhos: new Set(),
      medir: medir50,
    });
    expect(rotulos.length).toBeGreaterThan(0);
    expect(rotulos.length).toBeLessThan(100);
    const r = retangulos(rotulos);
    for (let i = 0; i < r.length; i++) {
      for (let j = i + 1; j < r.length; j++) {
        const a = r[i]!;
        const b = r[j]!;
        const sobrepoe = a.esquerda < b.direita && a.direita > b.esquerda && a.topo < b.base && a.base > b.topo;
        expect(sobrepoe).toBe(false);
      }
    }
  });

  it("rótulos respeitam o limite máximo", () => {
    const nos: NoSimulado[] = [];
    for (let i = 0; i < 300; i++) nos.push(no(`n${i}`, 100 + (i % 20) * 120, 100 + Math.floor(i / 20) * 120, 3));
    const rotulos = escolherRotulos({
      nos,
      t: VISTA,
      largura: 3000,
      altura: 3000,
      limiteVisibilidade: 0,
      hover: null,
      vizinhos: new Set(),
      medir: medir50,
    });
    expect(rotulos).toHaveLength(80);
  });

  it("limite de visibilidade esconde rótulos com pouco zoom", () => {
    const folhas = [no("a", 100, 100, 1), no("b", 400, 100, 1), no("c", 700, 100, 1)];
    const base = { largura: 2000, altura: 2000, hover: null, vizinhos: new Set<string>(), medir: medir50 };
    // Limite alto: com pouco zoom nenhum rótulo; com muito zoom aparecem.
    expect(
      escolherRotulos({ ...base, nos: folhas, t: { x: 0, y: 0, k: 0.5 }, limiteVisibilidade: 0.8 }),
    ).toHaveLength(0);
    expect(
      escolherRotulos({ ...base, nos: folhas, t: { x: 0, y: 0, k: 4 }, limiteVisibilidade: 0.8 }).length,
    ).toBeGreaterThan(0);
    // Limite zero: aparecem já com pouco zoom.
    expect(
      escolherRotulos({ ...base, nos: folhas, t: { x: 0, y: 0, k: 0.5 }, limiteVisibilidade: 0 }),
    ).toHaveLength(3);
    // Nó de grau maior aparece antes do de grau menor.
    const misto = [no("hub", 100, 100, 63), no("folha", 600, 600, 0)];
    const ids = escolherRotulos({ ...base, nos: misto, t: { x: 0, y: 0, k: 1 }, limiteVisibilidade: 0.5 }).map(
      (r) => r.id,
    );
    expect(ids).toEqual(["hub"]);
  });

  it("filtro de texto ignora acentos e maiúsculas", () => {
    const nos = [
      { id: "Projetos/Memória Claude.md", rotulo: "Memória Claude" },
      { id: "Diário/2026-01-01.md", rotulo: "2026-01-01" },
      { id: "Outra.md", rotulo: "Outra" },
    ];
    expect(filtrarNosPorTexto(nos, "MEMORIA")).toEqual(new Set(["Projetos/Memória Claude.md"]));
    expect(filtrarNosPorTexto(nos, "diario/")).toEqual(new Set(["Diário/2026-01-01.md"]));
    expect(filtrarNosPorTexto(nos, "  ")).toBeNull();
    expect(filtrarNosPorTexto(nos, "inexistente")).toEqual(new Set());
  });

  it("grupo da primeira consulta que casa", () => {
    const grupos = [
      { consulta: "", cor: "--danger" as const },
      { consulta: "DIARIO", cor: "--info" as const },
      { consulta: "dia", cor: "--success" as const },
    ];
    expect(grupoDoNo({ id: "Diário/2026.md" }, grupos)).toBe(grupos[1]);
    expect(grupoDoNo({ id: "Media/x.md" }, grupos)).toBe(grupos[2]);
    expect(grupoDoNo({ id: "Outro/x.md" }, grupos)).toBeNull();
    expect(grupoDoNo({ id: "qualquer.md" }, [])).toBeNull();
  });

  it("tamanho do nó respeita o multiplicador", () => {
    expect(raioDoNo(4, 1)).toBe(raioDoNo(4));
    expect(raioDoNo(4, 2)).toBeCloseTo(raioDoNo(4) * 2);
    expect(raioDoNo(0, 0.5)).toBeCloseTo(1.5);
    expect(raioDoNo(1_000_000, 3)).toBe(36);
    // O acerto do clique acompanha o tamanho: a 8 px só o nó ampliado é atingido.
    const nos = [no("a", 0, 0, 0)];
    expect(noEm(nos, { x: 8, y: 0 }, VISTA)).toBeNull();
    expect(noEm(nos, { x: 8, y: 0 }, VISTA, 3)?.id).toBe("a");
  });

  it("opções salvas antigas são aceitas e as inválidas voltam ao padrão", () => {
    // Formato antigo: naoResolvidos e filtro viram apenasExistentes e busca.
    const antigo = JSON.stringify({
      anexos: true,
      tags: false,
      orfas: false,
      naoResolvidos: true,
      filtro: "Projetos",
      local: true,
      profundidade: 3,
    });
    expect(lerOpcoesGrafoSalvas(antigo)).toEqual({
      ...OPCOES_PADRAO_GRAFO,
      anexos: true,
      orfas: false,
      apenasExistentes: false,
      busca: "Projetos",
      local: true,
      profundidade: 3,
    });
    // Valores inválidos ou fora do intervalo voltam ao padrão; campos desconhecidos são ignorados.
    const invalido = JSON.stringify({
      tags: "sim",
      profundidade: 99,
      limiteTexto: 5,
      tamanhoNos: 0,
      distanciaLinks: 1000,
      setas: 1,
      desconhecido: true,
      grupos: [{ consulta: "a", cor: "--vermelho" }, { consulta: "b", cor: "--info" }, 42],
    });
    expect(lerOpcoesGrafoSalvas(invalido)).toEqual({
      ...OPCOES_PADRAO_GRAFO,
      grupos: [{ consulta: "b", cor: "--info" }],
    });
    expect(lerOpcoesGrafoSalvas(null)).toEqual(OPCOES_PADRAO_GRAFO);
    expect(lerOpcoesGrafoSalvas("{quebrado")).toEqual(OPCOES_PADRAO_GRAFO);
    expect(lerOpcoesGrafoSalvas("[]")).toEqual(OPCOES_PADRAO_GRAFO);
    // Ida e volta do formato novo.
    const nova = { ...OPCOES_PADRAO_GRAFO, setas: true, forcaCentro: 0.7, grupos: [{ consulta: "x", cor: "--danger" as const }] };
    expect(lerOpcoesGrafoSalvas(JSON.stringify(nova))).toEqual(nova);
  });

  it("centraliza no nó e navega na lista ordenada por teclado", () => {
    const t = centralizarNoNo({ x: 50, y: -20 }, 800, 600, 0.5);
    expect(t.k).toBe(1);
    expect(paraTela({ x: 50, y: -20 }, t)).toEqual({ x: 400, y: 300 });

    const lista = ordenarNosParaLista([no("z", 0, 0, 2), no("a", 0, 0, 2), no("hub", 0, 0, 10)]);
    expect(lista.map((n) => n.id)).toEqual(["hub", "a", "z"]);

    expect(proximoNoNaLista(lista, null, "ArrowDown")?.id).toBe("hub");
    expect(proximoNoNaLista(lista, "hub", "ArrowDown")?.id).toBe("a");
    expect(proximoNoNaLista(lista, "z", "ArrowDown")?.id).toBe("hub");
    expect(proximoNoNaLista(lista, "hub", "ArrowUp")?.id).toBe("z");
    expect(proximoNoNaLista(lista, "a", "Home")?.id).toBe("hub");
    expect(proximoNoNaLista(lista, "hub", "End")?.id).toBe("z");
    expect(proximoNoNaLista([], null, "ArrowDown")).toBeNull();
  });

  it("identifica e aplica padrões de forças (presets)", () => {
    expect(PADROES_FORCAS.length).toBeGreaterThanOrEqual(4);
    expect(padraoForcasAtivo(OPCOES_PADRAO_GRAFO)).toBe("equilibrado");
    const espacado = valoresDoPadraoForcas("espacado");
    expect(padraoForcasAtivo(espacado)).toBe("espacado");
    expect(padraoForcasAtivo({ ...espacado, forcaRepulsao: 99 })).toBeNull();
  });
});
