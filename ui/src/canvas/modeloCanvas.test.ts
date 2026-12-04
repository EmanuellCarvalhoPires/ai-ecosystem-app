import { describe, expect, it } from "vitest";
import { analisarArquivoCanvas, serializarCanvas } from "./formatoCanvas";
import { FIXTURE_A, FIXTURE_B, FIXTURE_C } from "./fixturesCanvas";
import {
  ZOOM_MAXIMO,
  ZOOM_MINIMO,
  aplicarNoArquivo,
  aplicarZoom,
  caminhoDaLigacao,
  canvasDoArquivo,
  corDoNo,
  enquadrar,
  garantirNoVisivel,
  ladoMaisProximo,
  ordemDeDesenho,
  ordenarNosParaNavegacao,
  proximoNoNaDirecao,
  telaParaCanvas,
} from "./modeloCanvas";
import type { NoCanvas } from "./modeloCanvas";

/** Nó de teste com o mínimo preenchido. */
function no(id: string, x: number, y: number, largura = 100, altura = 50, tipo = "text"): NoCanvas {
  return {
    id,
    tipo,
    x,
    y,
    largura,
    altura,
    cor: null,
    texto: null,
    arquivo: null,
    subcaminho: null,
    url: null,
    rotulo: null,
    recolhido: false,
    alinhamento: null,
    forma: null,
  };
}

describe("modeloCanvas", () => {
  it("lê nós e ligações das fixtures", () => {
    const a = canvasDoArquivo(analisarArquivoCanvas(FIXTURE_A));
    expect(a.noInicial).toBe("7df2e1ab1a53104e");
    expect(a.ligacoes).toEqual([]);
    expect(a.nos.map((n) => n.tipo)).toEqual(["group", "text", "text"]);
    expect(a.nos[0]).toMatchObject({
      x: -600,
      y: -340,
      largura: 1200,
      altura: 675,
      rotulo: "Interface de visualização dos Logs",
      cor: null,
    });
    expect(a.nos[2]).toMatchObject({ texto: "Preview do Log", alinhamento: "center" });

    const b = canvasDoArquivo(analisarArquivoCanvas(FIXTURE_B));
    expect(b.noInicial).toBeNull();
    expect(b.nos[0].cor).toBe("1");
    expect(b.nos[1].texto).toBe("QUAL O OBJETIVO QUE EU QUERO ATINGIR COM ESSE APP?\n");
    expect(b.ligacoes[0]).toEqual({
      id: "1f13dbc8822aaf43",
      de: "15cefd3d00aaa8cf",
      ladoDe: "bottom",
      para: "e4b7fda5825068f7",
      ladoPara: "top",
      flutuanteDe: false,
      flutuantePara: false,
      pontaDe: "none",
      pontaPara: "arrow",
      cor: null,
      rotulo: "entregue por",
    });

    const c = canvasDoArquivo(analisarArquivoCanvas(FIXTURE_C));
    expect(c.nos[2]).toMatchObject({ tipo: "file", arquivo: "Anexos/Pasted image 20261025115407.png" });
    expect(c.ligacoes[0]).toMatchObject({ cor: "4", rotulo: "PR para a main", ladoDe: "right" });
  });

  it("aplicar sem mudanças devolve o mesmo texto", () => {
    for (const texto of [FIXTURE_A, FIXTURE_B, FIXTURE_C]) {
      const arquivo = analisarArquivoCanvas(texto);
      const novo = aplicarNoArquivo(arquivo, canvasDoArquivo(arquivo));
      expect(serializarCanvas(novo)).toBe(texto);
    }
  });

  it("mover um nó muda só x e y no arquivo", () => {
    const arquivo = analisarArquivoCanvas(FIXTURE_A);
    const canvas = canvasDoArquivo(arquivo);
    canvas.nos[1] = { ...canvas.nos[1], x: -500, y: -300 };
    const saida = serializarCanvas(aplicarNoArquivo(arquivo, canvas));
    const antes = FIXTURE_A.split("\n");
    const depois = saida.split("\n");
    expect(depois.length).toBe(antes.length);
    expect(depois.filter((linha, i) => linha !== antes[i])).toEqual([
      "\t\t\t\"x\":-500,",
      "\t\t\t\"y\":-300,",
    ]);
    // O arquivo lido não foi alterado.
    expect(serializarCanvas(arquivo)).toBe(FIXTURE_A);
  });

  it("remover a cor apaga a chave", () => {
    const arquivo = analisarArquivoCanvas(FIXTURE_C);
    const canvas = canvasDoArquivo(arquivo);
    canvas.nos[1] = { ...canvas.nos[1], cor: null };
    canvas.ligacoes[0] = { ...canvas.ligacoes[0], cor: null };
    const novo = aplicarNoArquivo(arquivo, canvas);
    expect("color" in novo.nos[1].dados).toBe(false);
    expect("color" in novo.ligacoes[0].dados).toBe(false);
    const saida = serializarCanvas(novo);
    expect(saida).toContain(
      "\t\t{\"id\":\"831142005458bac7\",\"type\":\"text\",\"text\":\"develop\",\"x\":10,\"y\":12300,\"width\":250,\"height\":60},\n",
    );
    expect(saida).toContain(
      "\t\t{\"id\":\"c4c952c6729e88b2\",\"fromNode\":\"831142005458bac7\",\"fromSide\":\"right\",\"toNode\":\"c38ff43e52a717d1\",\"toSide\":\"bottom\",\"label\":\"PR para a main\"}\n",
    );
    expect(saida).not.toContain("fromEnd");
    expect(saida).not.toContain("toEnd");
  });

  it("nó novo entra no estilo predominante e com chaves na ordem", () => {
    const c = analisarArquivoCanvas(FIXTURE_C);
    const canvasC = canvasDoArquivo(c);
    canvasC.nos.push({ ...no("n1", 5, 6, 70, 80), texto: "Oi", cor: "2" });
    canvasC.ligacoes.push({
      id: "l9",
      de: "n1",
      ladoDe: "left",
      para: "831142005458bac7",
      ladoPara: "right",
      flutuanteDe: false,
      flutuantePara: false,
      pontaDe: "none",
      pontaPara: "arrow",
      cor: null,
      rotulo: "x",
    });
    const novoC = aplicarNoArquivo(c, canvasC);
    expect(novoC.nos[3].estilo).toBe("linha");
    expect(Object.keys(novoC.nos[3].dados)).toEqual(["id", "type", "text", "x", "y", "width", "height", "color"]);
    expect(Object.keys(novoC.ligacoes[1].dados)).toEqual(["id", "fromNode", "fromSide", "toNode", "toSide", "label"]);
    const saidaC = serializarCanvas(novoC);
    expect(saidaC).toContain(
      ",\n\t\t{\"id\":\"n1\",\"type\":\"text\",\"text\":\"Oi\",\"x\":5,\"y\":6,\"width\":70,\"height\":80,\"color\":\"2\"}\n\t],",
    );

    const a = analisarArquivoCanvas(FIXTURE_A);
    const canvasA = canvasDoArquivo(a);
    canvasA.nos.push({ ...no("n2", 0, 0, 10, 10, "file"), arquivo: "Notas/X.md" });
    const novoA = aplicarNoArquivo(a, canvasA);
    expect(novoA.nos[3].estilo).toBe("bloco");
    expect(serializarCanvas(novoA)).toContain(
      "\t\t{\n\t\t\t\"id\":\"n2\",\n\t\t\t\"type\":\"file\",\n\t\t\t\"file\":\"Notas/X.md\",\n\t\t\t\"x\":0,\n\t\t\t\"y\":0,\n\t\t\t\"width\":10,\n\t\t\t\"height\":10\n\t\t}\n\t],",
    );

    // Remover do modelo remove do arquivo; a ordem segue o modelo.
    const canvasMenos = canvasDoArquivo(a);
    canvasMenos.nos = [canvasMenos.nos[2], canvasMenos.nos[0]];
    const menos = aplicarNoArquivo(a, canvasMenos);
    expect(menos.nos.map((i) => i.dados.id)).toEqual(["5b07f659042697d3", "7df2e1ab1a53104e"]);
  });

  it("lado mais próximo segue a posição", () => {
    const centro = no("a", 0, 0);
    expect(ladoMaisProximo(centro, no("b", 300, 10))).toBe("right");
    expect(ladoMaisProximo(centro, no("b", -300, 10))).toBe("left");
    expect(ladoMaisProximo(centro, no("b", 10, 300))).toBe("bottom");
    expect(ladoMaisProximo(centro, no("b", 10, -300))).toBe("top");
  });

  it("caminho da ligação é uma curva cúbica", () => {
    const nos = new Map<string, NoCanvas>([
      ["a", no("a", 0, 0, 100, 50)],
      ["b", no("b", 400, 0, 100, 50)],
    ]);
    const ligacao = {
      id: "l",
      de: "a",
      ladoDe: "right" as const,
      para: "b",
      ladoPara: "left" as const,
      flutuanteDe: false,
      flutuantePara: false,
      pontaDe: "none" as const,
      pontaPara: "arrow" as const,
      cor: null,
      rotulo: null,
    };
    const caminho = caminhoDaLigacao(ligacao, nos);
    expect(caminho).not.toBeNull();
    // Distância 300 => afastamento 150.
    expect(caminho!.d).toBe("M 100 25 C 250 25, 250 25, 400 25");
    expect(caminho!.inicio).toEqual({ x: 100, y: 25 });
    expect(caminho!.fim).toEqual({ x: 400, y: 25 });
    expect(caminho!.meio).toEqual({ x: 250, y: 25 });
    expect(caminho!.anguloFim).toBeCloseTo(0);
    expect(Math.abs(caminho!.anguloInicio)).toBeCloseTo(Math.PI);
    // Sem lados: escolhe pelos centros.
    const semLados = caminhoDaLigacao({ ...ligacao, ladoDe: null, ladoPara: null }, nos);
    expect(semLados!.d.startsWith("M 100 25 C")).toBe(true);
    // Nó ausente => null.
    expect(caminhoDaLigacao({ ...ligacao, para: "x" }, nos)).toBeNull();
  });

  it("enquadrar centraliza e limita o zoom", () => {
    const v = enquadrar({ x: 0, y: 0, largura: 1000, altura: 500 }, 600, 400);
    expect(v.zoom).toBeCloseTo(0.52);
    expect(v.x).toBeCloseTo(300 - 500 * 0.52);
    expect(v.y).toBeCloseTo(200 - 250 * 0.52);
    const pequeno = enquadrar({ x: 10, y: 10, largura: 20, altura: 20 }, 600, 400);
    expect(pequeno.zoom).toBe(1);
    expect(pequeno.x).toBe(280);
    expect(pequeno.y).toBe(180);
    const enorme = enquadrar({ x: 0, y: 0, largura: 1e6, altura: 1e6 }, 600, 400);
    expect(enorme.zoom).toBe(ZOOM_MINIMO);
  });

  it("zoom no ponto mantém o ponto parado", () => {
    const v = { x: 30, y: -20, zoom: 0.8 };
    const antes = telaParaCanvas(v, 200, 150);
    const depois = aplicarZoom(v, 1.1, 200, 150);
    expect(depois.zoom).toBeCloseTo(0.88);
    const p = telaParaCanvas(depois, 200, 150);
    expect(p.x).toBeCloseTo(antes.x);
    expect(p.y).toBeCloseTo(antes.y);
    expect(aplicarZoom(v, 100, 0, 0).zoom).toBe(ZOOM_MAXIMO);
    expect(aplicarZoom(v, 0.001, 0, 0).zoom).toBe(ZOOM_MINIMO);
  });

  it("cor numerada vira variável e hexadecimal é validado", () => {
    expect(corDoNo("3")).toEqual({ variavel: "var(--canvas-cor-3)" });
    expect(corDoNo("4")).toEqual({ variavel: "var(--canvas-cor-4)" });
    expect(corDoNo("#a1B2c3")).toEqual({ hex: "#a1B2c3" });
    expect(corDoNo("#abc")).toEqual({ hex: "#abc" });
    expect(corDoNo("#abcd")).toBeNull();
    expect(corDoNo("7")).toBeNull();
    expect(corDoNo("red; background: url(x)")).toBeNull();
    expect(corDoNo(null)).toBeNull();
  });

  it("grupos são desenhados primeiro", () => {
    const nos = [
      no("t1", 0, 0),
      no("g-pequeno", 0, 0, 100, 100, "group"),
      no("t2", 0, 0),
      no("g-grande", 0, 0, 1000, 1000, "group"),
    ];
    expect(ordemDeDesenho(nos).map((n) => n.id)).toEqual(["g-grande", "g-pequeno", "t1", "t2"]);
  });

  it("enquadrar com margem inferior desconta a barra e chega a 2% em canvas grande", () => {
    expect(ZOOM_MINIMO).toBe(0.02);
    const v = enquadrar({ x: 0, y: 0, largura: 400, altura: 600 }, 800, 500, 40, 100);
    // Altura útil: 500 - 40 - 100 = 360 => zoom = 360 / 600 = 0.6.
    expect(v.zoom).toBeCloseTo(0.6);
    // Borda inferior do retângulo fica em 500 - 100 = 400.
    expect(600 * v.zoom + v.y).toBeCloseTo(400);

    const muitoAlto = enquadrar({ x: 0, y: 0, largura: 1000, altura: 20000 }, 1000, 800, 48, 88);
    expect(muitoAlto.zoom).toBeCloseTo(0.0332);
  });

  it("navegação por teclado ordena nós e escolhe o vizinho na direção", () => {
    const nos = [
      no("c", 300, 200),
      no("b", 300, 0),
      no("a", 0, 0),
      no("d", 0, 200),
    ];
    expect(ordenarNosParaNavegacao(nos).map((n) => n.id)).toEqual(["a", "b", "d", "c"]);
    expect(proximoNoNaDirecao([], null, "right")).toBeNull();
    expect(proximoNoNaDirecao(nos, null, "right")).toBe("a");
    expect(proximoNoNaDirecao(nos, "a", "right")).toBe("b");
    expect(proximoNoNaDirecao(nos, "a", "down")).toBe("d");
    expect(proximoNoNaDirecao(nos, "c", "up")).toBe("b");
    expect(proximoNoNaDirecao(nos, "c", "left")).toBe("d");
    // Sem candidato à esquerda de "a", mantém "a".
    expect(proximoNoNaDirecao(nos, "a", "left")).toBe("a");
  });

  it("garantirNoVisivel só move a vista quando o nó sai da área útil", () => {
    const n = no("n", 500, 400, 100, 50);
    const visivel = garantirNoVisivel({ x: 0, y: 0, zoom: 1 }, no("v", 100, 100, 100, 50), 800, 600);
    expect(visivel).toEqual({ x: 0, y: 0, zoom: 1 });

    const ajustada = garantirNoVisivel({ x: 0, y: 0, zoom: 1 }, n, 400, 400, 40, 80);
    // Direito = 400 - 40 = 360 => sx2 (600) precisa recuar 240.
    // Inferior = 400 - 80 = 320 => sy2 (450) precisa recuar 130.
    expect(ajustada.x).toBe(-240);
    expect(ajustada.y).toBe(-130);
  });
});
